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

use ::core::ptr;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_dsp_rtcd::{aom_highbd_subtract_block, aom_subtract_block};
use crate::aom_dsp::avg::aom_satd_c;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::aom_scale::generic::yv12config::aom_alloc_frame_buffer;
use crate::aom_scale::generic::yv12extend::aom_extend_frame_borders_c;
use crate::av1::common::av1_common_int::{av1_num_planes, set_mi_row_col, set_plane_n4};
use crate::av1::common::av1_rtcd::{av1_block_error, av1_highbd_block_error};
use crate::av1::common::blockd::{get_bit_depth_info, is_cur_buf_hbd, is_inter_mode};
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, mi_size_high, mi_size_high_log2, mi_size_wide_log2,
    tx_size_high_unit,
};
use crate::av1::common::convolve::{get_conv_params, get_conv_params_no_round};
use crate::av1::common::entropymv::av1_init_mv_probs;
use crate::av1::common::filter::av1_broadcast_interp_filter;
use crate::av1::common::idct::av1_inverse_transform_block;
use crate::av1::common::mv::clamp_fullmv;
use crate::av1::common::mvref_common::av1_ref_frame_type;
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
    cond_cost_list, get_ref_frame_flags, init_ref_map_pair, is_frame_eligible_for_ref_pruning,
    is_frame_tpl_eligible, is_one_pass_rt_params, is_stat_consumption_stage,
    ref_frame_priority_order, set_mode_info_offsets,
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
use crate::av1::encoder::ratectrl::{av1_compute_qdelta, av1_rc_pick_q_and_bounds};
use crate::av1::encoder::rd::{
    av1_compute_rd_mult, av1_compute_rd_mult_based_on_qindex, av1_fill_mv_costs,
    av1_set_error_per_bit, av1_set_sad_per_bit, av1_setup_pred_block,
};
use crate::av1::encoder::rdopt::prune_ref_by_selective_ref_frame;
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
    use crate::av1::common::blockd::is_inter_mode;
    use crate::av1::common::common_data::{
        av1_ss_size_lookup, block_size_high, block_size_wide, max_txsize_lookup,
        max_txsize_rect_lookup, mi_size_high, mi_size_high_log2, mi_size_wide, mi_size_wide_log2,
        num_pels_log2_lookup, txsize_to_bsize,
    };
    use crate::av1::common::quant_common::av1_dc_quant_QTX;
    use crate::av1::encoder::encoder::{av1_pixels_to_mi, get_true_pyr_level};
    use crate::av1::encoder::ratectrl::av1_convert_qindex_to_q;
    use crate::av1::encoder::rdopt::coded_to_superres_mi;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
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

    #[derive(Clone, Copy)]
    pub(super) struct TplRowConfig {
        pub(super) mi_cols: i32,
        pub(super) mi_width: i32,
        pub(super) tplb_cols_in_tile: i32,
        pub(super) tplb_row: i32,
        pub(super) block_mis_log2: u8,
        pub(super) tpl_stride: i32,
        pub(super) border_in_pixels: i32,
    }

    #[derive(Clone, Copy)]
    pub(super) struct TplBlockCtx {
        pub(super) up_available: bool,
        pub(super) left_available: bool,
        pub(super) mi_row_end: i32,
        pub(super) use_pred_sad: i32,
        pub(super) prune_intra_modes: i32,
        pub(super) use_ducky_encode: i32,
        pub(super) allow_compound_pred: i32,
        pub(super) prev_gop_arf_disp_order: i64,
        pub(super) skip_alike_starting_mv: i32,
        pub(super) prune_starting_mv: i32,
        pub(super) valid_refs: [bool; 7],
        pub(super) same_src_rec: [bool; 7],
        pub(super) neighbor_mvs: [[int_mv; 3]; 7],
        pub(super) has_up_right: bool,
    }

    #[derive(Clone, Copy)]
    pub(super) enum RdRefSpec {
        Intra,
        SingleSrc(i32),
        SingleRec(i32),
        CompSrc(usize, usize),
        CompRecSrc(usize, usize),
        CompSrcRec(usize, usize),
        CompRec(usize, usize),
    }

    #[derive(Clone, Copy)]
    pub(super) enum TplBlockEval {
        IntraCost {
            mode: PREDICTION_MODE,
            use_pred_sad: i32,
        },
        PruneMvSad {
            rf_u: usize,
            mv: int_mv,
        },
        MotionEst {
            rf_u: usize,
            center_mv: int_mv,
        },
        InterCost {
            rf_idx: i32,
            mv: int_mv,
            use_pred_sad: i32,
        },
        CompoundSearch {
            rf0: usize,
            rf1: usize,
            mv0: int_mv,
            mv1: int_mv,
        },
        PadD203Chroma,
        SetSingleBestMbmi {
            rf_idx: i32,
            mv: int_mv,
        },
        SetCompBestMbmi {
            r0: i32,
            r1: i32,
        },
        SetBestMvs([int_mv; 2]),
        ResetMbmiIntra,
    }

    pub(super) enum TplBlockEvalOut {
        Unit,
        Cost(i32),
        Me(u32, int_mv),
        Comp(i32, [int_mv; 2]),
    }

    pub(super) trait TplRowHost {
        fn sync_op(&mut self, write: bool, tplb_row: i32, tplb_col: i32, cols: i32) -> bool;
        fn begin_block(
            &mut self,
            mi_row: i32,
            mi_col: i32,
            mi_width: i32,
            mi_height: i32,
            bsize: BLOCK_SIZE,
            tx_size: TX_SIZE,
            border_in_pixels: i32,
        ) -> TplBlockCtx;
        fn eval_block(&mut self, op: TplBlockEval) -> TplBlockEvalOut;
        fn eval_rd_plane(
            &mut self,
            ref_spec: RdRefSpec,
            best_mode: PREDICTION_MODE,
            do_recon: i32,
            plane: i32,
        ) -> Option<(i32, i64, i64)>;
        fn finish_block(
            &mut self,
            mi_row: i32,
            mi_col: i32,
            mi_width: i32,
            mi_height: i32,
            store_idx: i32,
            stats: TplDepStats,
        );
    }

    pub(super) fn build_tpl_row_cfg(
        mi_cols: i32,
        mi_row: i32,
        bsize: BLOCK_SIZE,
        block_mis_log2: u8,
        tpl_stride: i32,
        border_in_pixels: i32,
    ) -> TplRowConfig {
        let w_log2 = i32::from(mi_size_wide_log2[bsize as usize]);
        let h_log2 = i32::from(mi_size_high_log2[bsize as usize]);
        TplRowConfig {
            mi_cols,
            mi_width: i32::from(mi_size_wide[bsize as usize]),
            tplb_cols_in_tile: (mi_cols + (1 << w_log2 >> 1)) >> w_log2,
            tplb_row: (mi_row + (1 << h_log2 >> 1)) >> h_log2,
            block_mis_log2,
            tpl_stride,
            border_in_pixels,
        }
    }

    fn eval_rd_core(
        host: &mut impl TplRowHost,
        ref_spec: RdRefSpec,
        best_mode: PREDICTION_MODE,
        do_recon: i32,
    ) -> (i32, i64, i64) {
        let (mut rate_cost, mut recon_error, mut pred_error) = (0i32, 1i64, 1i64);
        for plane in 0..MAX_MB_PLANE {
            let Some((r, re, pe)) = host.eval_rd_plane(ref_spec, best_mode, do_recon, plane) else {
                break;
            };
            rate_cost += r;
            recon_error += re;
            pred_error += pe;
        }
        (rate_cost, recon_error, pred_error)
    }

    pub(super) fn mc_flow_dispenser_row_core(
        host: &mut impl TplRowHost,
        cfg: &TplRowConfig,
        mi_row: i32,
        bsize: BLOCK_SIZE,
        tx_size: TX_SIZE,
    ) {
        c_assert!(
            i32::from(mi_size_high[bsize as usize]) == (1 << i32::from(cfg.block_mis_log2)),
            c"mi_size_high[bsize] == (1 << block_mis_log2)",
            c"upstream/aom/av1/encoder/tpl_model.c",
            1559,
            c"av1_mc_flow_dispenser_row"
        );
        c_assert!(
            i32::from(mi_size_wide[bsize as usize]) == (1 << i32::from(cfg.block_mis_log2)),
            c"mi_size_wide[bsize] == (1 << block_mis_log2)",
            c"upstream/aom/av1/encoder/tpl_model.c",
            1560,
            c"av1_mc_flow_dispenser_row"
        );
        let mi_height = i32::from(mi_size_high[bsize as usize]);
        let mut mi_col = 0i32;
        let mut tplb_col_in_tile = 0i32;
        while mi_col < cfg.mi_cols {
            if host.sync_op(false, cfg.tplb_row, tplb_col_in_tile, 0) {
                return;
            }
            let bctx = host.begin_block(
                mi_row,
                mi_col,
                cfg.mi_width,
                mi_height,
                bsize,
                tx_size,
                cfg.border_in_pixels,
            );
            let stats = mode_estimation_core(host, &bctx, mi_row, tx_size);
            let store_idx = tpl_ptr_pos(mi_row, mi_col, cfg.tpl_stride, cfg.block_mis_log2);
            host.finish_block(
                mi_row,
                mi_col,
                cfg.mi_width,
                mi_height,
                store_idx,
                clamp_tpl_dep_stats(stats),
            );
            host.sync_op(true, cfg.tplb_row, tplb_col_in_tile, cfg.tplb_cols_in_tile);
            mi_col += cfg.mi_width;
            tplb_col_in_tile += 1;
        }
    }

    fn mode_estimation_core(
        host: &mut impl TplRowHost,
        ctx: &TplBlockCtx,
        mi_row: i32,
        tx_size: TX_SIZE,
    ) -> TplDepStats {
        let mut tpl_stats = zero_tpl_dep_stats();
        let mut best_intra_cost = i32::MAX;
        let mut best_mode = DC_PRED as PREDICTION_MODE;
        let last_intra_mode = if ctx.prune_intra_modes != 0 {
            D45_PRED as PREDICTION_MODE
        } else {
            INTRA_MODE_END as PREDICTION_MODE
        };
        let mut mode = INTRA_MODE_START as PREDICTION_MODE;
        while mode < last_intra_mode {
            let intra_cost = match host.eval_block(TplBlockEval::IntraCost {
                mode,
                use_pred_sad: ctx.use_pred_sad,
            }) {
                TplBlockEvalOut::Cost(c) => c,
                _ => unreachable!(),
            };
            if intra_cost < best_intra_cost {
                best_intra_cost = intra_cost;
                best_mode = mode;
            }
            mode = mode.wrapping_add(1);
        }
        if ctx.use_pred_sad != 0 {
            best_intra_cost = match host.eval_block(TplBlockEval::IntraCost {
                mode: best_mode,
                use_pred_sad: 0,
            }) {
                TplBlockEvalOut::Cost(c) => c,
                _ => unreachable!(),
            };
        }

        let mut recon_error = 1i64;
        let mut pred_error = 1i64;
        let rate_cost;
        if ctx.use_ducky_encode != 0 {
            let (rc, re, pe) = eval_rd_core(host, RdRefSpec::Intra, best_mode, 1);
            rate_cost = rc;
            recon_error = re;
            pred_error = pe;
            tpl_stats.intra_dist = recon_error << TPL_DEP_COST_SCALE_LOG2;
            tpl_stats.intra_sse = pred_error << TPL_DEP_COST_SCALE_LOG2;
            tpl_stats.intra_rate = rate_cost;
        }

        host.eval_block(TplBlockEval::ResetMbmiIntra);

        let mut best_rf_idx = -1i32;
        let mut best_mv = [int_mv { as_int: INVALID_MV }; 2];
        let mut best_inter_cost = i32::MAX;
        let mut single_mv = [int_mv { as_int: INVALID_MV }; 7];

        for rf_idx in 0..INTER_REFS_PER_FRAME {
            let rf_u = rf_idx as usize;
            if !ctx.valid_refs[rf_u] {
                tpl_stats.mv[rf_u].as_int = INVALID_MV;
                continue;
            }
            let mut best_rfidx_mv = int_mv { as_int: 0 };
            let mut bestsme = u32::MAX;
            let mut center_mvs = [center_mv_t {
                mv: int_mv { as_int: 0 },
                sad: i32::MAX,
            }; 4];
            let mut refmv_count = 1usize;

            let neighbor_flags = [ctx.up_available, ctx.left_available, ctx.has_up_right];
            for (ni, &avail) in neighbor_flags.iter().enumerate() {
                if avail {
                    let cand_mv = ctx.neighbor_mvs[rf_u][ni];
                    let cand_entry = center_mv_t {
                        mv: cand_mv,
                        sad: 0,
                    };
                    let (cr, cc) = cand_entry.mv_row_col();
                    if !is_alike_mv(
                        MV { row: cr, col: cc },
                        &center_mvs[..refmv_count],
                        ctx.skip_alike_starting_mv,
                    ) {
                        center_mvs[refmv_count].mv = cand_mv;
                        refmv_count += 1;
                    }
                }
            }

            if ctx.prune_starting_mv != 0 && refmv_count > 1 {
                for entry in &mut center_mvs[..refmv_count] {
                    entry.sad =
                        match host.eval_block(TplBlockEval::PruneMvSad { rf_u, mv: entry.mv }) {
                            TplBlockEvalOut::Cost(s) => s,
                            _ => unreachable!(),
                        };
                }
                refmv_count =
                    prune_starting_mvs(&mut center_mvs[..refmv_count], ctx.prune_starting_mv);
            }

            for entry in &center_mvs[..refmv_count] {
                let (thissme, this_mv) = match host.eval_block(TplBlockEval::MotionEst {
                    rf_u,
                    center_mv: entry.mv,
                }) {
                    TplBlockEvalOut::Me(s, m) => (s, m),
                    _ => unreachable!(),
                };
                if thissme < bestsme {
                    bestsme = thissme;
                    best_rfidx_mv = this_mv;
                }
            }

            tpl_stats.mv[rf_u] = best_rfidx_mv;
            single_mv[rf_u] = best_rfidx_mv;
            let inter_cost = match host.eval_block(TplBlockEval::InterCost {
                rf_idx,
                mv: best_rfidx_mv,
                use_pred_sad: ctx.use_pred_sad,
            }) {
                TplBlockEvalOut::Cost(c) => c,
                _ => unreachable!(),
            };
            tpl_stats.pred_error[rf_u] = i64::from(inter_cost.max(1));
            if inter_cost < best_inter_cost
                && (ctx.prev_gop_arf_disp_order < 0 || !ctx.same_src_rec[rf_u])
            {
                best_rf_idx = rf_idx;
                best_inter_cost = inter_cost;
                best_mv[0] = best_rfidx_mv;
            }
        }

        if best_inter_cost < i32::MAX && ctx.use_pred_sad != 0 {
            c_assert!(
                best_rf_idx != -1,
                c"best_rf_idx != -1",
                c"upstream/aom/av1/encoder/tpl_model.c",
                886,
                c"mode_estimation"
            );
            best_inter_cost = match host.eval_block(TplBlockEval::InterCost {
                rf_idx: best_rf_idx,
                mv: best_mv[0],
                use_pred_sad: 0,
            }) {
                TplBlockEvalOut::Cost(c) => c,
                _ => unreachable!(),
            };
        }

        if best_rf_idx != -1 && best_inter_cost < best_intra_cost {
            best_mode = NEWMV as PREDICTION_MODE;
            host.eval_block(TplBlockEval::SetSingleBestMbmi {
                rf_idx: best_rf_idx,
                mv: best_mv[0],
            });
        }

        let end_rf = if ctx.allow_compound_pred == 0 { 0 } else { 3 };
        let mut best_cmp_rf_idx = -1i32;
        for cmp_rf_idx in 0..end_rf {
            let rf_idx0 = COMP_REF_FRAMES[cmp_rf_idx][0] as usize;
            let rf_idx1 = COMP_REF_FRAMES[cmp_rf_idx][1] as usize;
            if !ctx.valid_refs[rf_idx0] || !ctx.valid_refs[rf_idx1] {
                continue;
            }
            let (inter_cost, tmp_mv) = match host.eval_block(TplBlockEval::CompoundSearch {
                rf0: rf_idx0,
                rf1: rf_idx1,
                mv0: single_mv[rf_idx0],
                mv1: single_mv[rf_idx1],
            }) {
                TplBlockEvalOut::Comp(c, m) => (c, m),
                _ => unreachable!(),
            };
            if inter_cost < best_inter_cost
                && (ctx.prev_gop_arf_disp_order < 0
                    || (!ctx.same_src_rec[rf_idx0] && !ctx.same_src_rec[rf_idx1]))
            {
                best_cmp_rf_idx = cmp_rf_idx as i32;
                best_inter_cost = inter_cost;
                best_mv = tmp_mv;
            }
        }

        if best_cmp_rf_idx != -1 && best_inter_cost < best_intra_cost {
            best_mode = NEW_NEWMV as PREDICTION_MODE;
            host.eval_block(TplBlockEval::SetCompBestMbmi {
                r0: COMP_REF_FRAMES[best_cmp_rf_idx as usize][0],
                r1: COMP_REF_FRAMES[best_cmp_rf_idx as usize][1],
            });
        }

        if best_inter_cost < i32::MAX && is_inter_mode(best_mode) != 0 {
            host.eval_block(TplBlockEval::SetBestMvs(best_mv));
            let spec = if best_cmp_rf_idx >= 0 {
                RdRefSpec::CompSrc(
                    COMP_REF_FRAMES[best_cmp_rf_idx as usize][0] as usize,
                    COMP_REF_FRAMES[best_cmp_rf_idx as usize][1] as usize,
                )
            } else {
                RdRefSpec::SingleSrc(best_rf_idx)
            };
            let (rc, re, pe) = eval_rd_core(host, spec, best_mode, 0);
            recon_error = re;
            pred_error = pe;
            tpl_stats.srcrf_rate = rc;
        }

        best_intra_cost = best_intra_cost.max(1);
        best_inter_cost = best_intra_cost.min(best_inter_cost);
        tpl_stats.inter_cost = best_inter_cost;
        tpl_stats.intra_cost = best_intra_cost;
        tpl_stats.srcrf_dist = recon_error << TPL_DEP_COST_SCALE_LOG2;
        tpl_stats.srcrf_sse = pred_error << TPL_DEP_COST_SCALE_LOG2;

        if u32::from(best_mode) == NEW_NEWMV {
            let r0 = COMP_REF_FRAMES[best_cmp_rf_idx as usize][0] as usize;
            let r1 = COMP_REF_FRAMES[best_cmp_rf_idx as usize][1] as usize;
            let (rc0, re0, _) = eval_rd_core(host, RdRefSpec::CompRecSrc(r0, r1), best_mode, 0);
            tpl_stats.cmp_recrf_dist[0] = re0 << TPL_DEP_COST_SCALE_LOG2;
            tpl_stats.cmp_recrf_rate[0] = rc0;
            let (rc1, re1, _) = eval_rd_core(host, RdRefSpec::CompSrcRec(r0, r1), best_mode, 0);
            tpl_stats.cmp_recrf_dist[1] = re1 << TPL_DEP_COST_SCALE_LOG2;
            tpl_stats.cmp_recrf_rate[1] = rc1;
        }

        if u32::from(best_mode) == D203_PRED
            && ctx.left_available
            && mi_row + crate::av1::common::common_data::tx_size_high_unit[tx_size as usize]
                < ctx.mi_row_end
        {
            host.eval_block(TplBlockEval::PadD203Chroma);
        }

        let final_spec = if u32::from(best_mode) == NEW_NEWMV {
            RdRefSpec::CompRec(
                COMP_REF_FRAMES[best_cmp_rf_idx as usize][0] as usize,
                COMP_REF_FRAMES[best_cmp_rf_idx as usize][1] as usize,
            )
        } else if best_rf_idx >= 0 {
            RdRefSpec::SingleRec(best_rf_idx)
        } else {
            RdRefSpec::Intra
        };
        let (rc, re, pe) = eval_rd_core(host, final_spec, best_mode, 1);
        tpl_stats.recrf_dist = re << TPL_DEP_COST_SCALE_LOG2;
        tpl_stats.recrf_sse = pe << TPL_DEP_COST_SCALE_LOG2;
        tpl_stats.recrf_rate = rc;
        if is_inter_mode(best_mode) == 0 {
            tpl_stats.srcrf_dist = re << TPL_DEP_COST_SCALE_LOG2;
            tpl_stats.srcrf_rate = rc;
            tpl_stats.srcrf_sse = pe << TPL_DEP_COST_SCALE_LOG2;
        }
        finalize_tpl_mode_stats(
            &mut tpl_stats,
            best_mode,
            best_rf_idx,
            best_cmp_rf_idx,
            best_mv,
        );
        tpl_stats
    }

    pub(super) struct TplSetupCfg {
        pub(super) gf_frame_index: u8,
        pub(super) superres_mode: aom_superres_mode,
        pub(super) gf_size: i32,
        pub(super) gf_update_type: [FRAME_UPDATE_TYPE; 250],
        pub(super) gf_frame_type: [FRAME_TYPE; 250],
        pub(super) gf_refbuf_state: [REFBUF_STATE; 250],
        pub(super) gf_cur_frame_idx: [u8; 250],
        pub(super) gf_arf_src_offset: [u8; 250],
        pub(super) gf_q_val: [i32; 250],
        pub(super) gf_layer_depth: [i32; 250],
        pub(super) gf_is_frame_non_ref: [bool; 250],
        pub(super) gf_max_layer_depth: i32,
        pub(super) gf_max_layer_depth_allowed: i32,
        pub(super) gf_arf_index: i32,
        pub(super) rc_mode: aom_rc_mode,
        pub(super) bit_depth: aom_bit_depth_t,
        pub(super) lag_in_frames: i32,
        pub(super) frames_to_key: i32,
        pub(super) baseline_gf_interval: i32,
        pub(super) reduce_num_frames: bool,
        pub(super) large_scale: u32,
        pub(super) mi_rows: i32,
        pub(super) mi_cols: i32,
        pub(super) tpl_bsize_1d: u8,
        pub(super) block_mis_log2: u8,
    }

    pub(super) enum TplSetupOp<'a> {
        InitTplStats,
        ConfigureBufUpdates {
            frame_type: FRAME_TYPE,
            update_type: FRAME_UPDATE_TYPE,
            refbuf_state: REFBUF_STATE,
            write_cpi_refresh: bool,
        },
        ComputeVbrPframeQ {
            q_val: f64,
            qstep_ratio: f64,
            bit_depth: aom_bit_depth_t,
        },
        InitRefSlots {
            frame_type: FRAME_TYPE,
            ref_map_pairs: &'a mut [RefFrameMapPair; 8],
        },
        BindGopFrame {
            gf_index: i32,
            lookahead_index: i32,
            is_overlay: bool,
            process_frame_count: usize,
            fp_copy: &'a mut EncodeFrameParams,
            frame_update_type: FRAME_UPDATE_TYPE,
            is_non_ref: bool,
            layer_depth: i32,
            max_layer_depth: i32,
            ref_map_pairs: &'a mut [RefFrameMapPair; 8],
            ref_picture_map: &'a mut [i32; 8],
        },
        BindExtendFrame {
            gf_index: i32,
            frame_display_index: i32,
            process_frame_count: usize,
            leaf_frame_qindex: i32,
            fp_copy: &'a mut EncodeFrameParams,
            layer_depth: i32,
            max_layer_depth: i32,
            ref_map_pairs: &'a mut [RefFrameMapPair; 8],
            ref_picture_map: &'a mut [i32; 8],
        },
        PrepareDispenser {
            pframe_qindex: i32,
            frame_type: FRAME_TYPE,
            r0_adjust_factor: f64,
        },
        RunFrameDispenser {
            frame_idx: i32,
            gop_length: i32,
            pframe_qindex: i32,
        },
        SynthesizeFrame {
            frame_idx: i32,
            bsize: BLOCK_SIZE,
            mi_rows: i32,
            mi_cols: i32,
        },
        FinishAndRestore {
            cur_ut: FRAME_UPDATE_TYPE,
            frame_params: &'a EncodeFrameParams,
            approx_gop_eval: bool,
        },
        FrameImportance(i32),
    }

    pub(super) enum TplSetupOut {
        Unit,
        Bool(bool),
        I32(i32),
        F64(f64),
    }

    pub(super) trait TplSetupHost {
        fn read_cfg(&self) -> TplSetupCfg;
        fn setup_op(&mut self, op: TplSetupOp<'_>) -> TplSetupOut;
    }

    pub(super) fn tpl_setup_stats_core(
        host: &mut impl TplSetupHost,
        gop_eval: i32,
        frame_params: &EncodeFrameParams,
    ) -> i32 {
        let cfg = host.read_cfg();
        c_assert!(
            cfg.gf_frame_index == 0,
            c"cpi->gf_frame_index == 0",
            c"upstream/aom/av1/encoder/tpl_model.c",
            2107,
            c"av1_tpl_setup_stats"
        );
        let approx_gop_eval = gop_eval > 1;
        if cfg.superres_mode != AOM_SUPERRES_NONE {
            c_assert!(
                cfg.superres_mode != AOM_SUPERRES_AUTO,
                c"cpi->superres_mode != AOM_SUPERRES_AUTO",
                c"upstream/aom/av1/encoder/tpl_model.c",
                2117,
                c"av1_tpl_setup_stats"
            );
            host.setup_op(TplSetupOp::InitTplStats);
            return 0;
        }
        for gf_index in i32::from(cfg.gf_frame_index)..cfg.gf_size {
            let gi = gf_index as usize;
            host.setup_op(TplSetupOp::ConfigureBufUpdates {
                frame_type: cfg.gf_frame_type[gi],
                update_type: cfg.gf_update_type[gi],
                refbuf_state: cfg.gf_refbuf_state[gi],
                write_cpi_refresh: true,
            });
        }
        let mut pframe_qindex = 0i32;
        let mut leaf_frame_qindex = 0i32;
        let mut ref_frame_map_pairs = [RefFrameMapPair {
            pyr_level: 0,
            disp_order: 0,
        }; 8];
        let mut fp_copy = *frame_params;
        let mut ref_picture_map = [0i32; 8];
        for i in 0..REF_FRAMES as usize {
            ref_picture_map[i] = -(i as i32) - 1;
        }
        host.setup_op(TplSetupOp::InitRefSlots {
            frame_type: fp_copy.frame_type,
            ref_map_pairs: &mut ref_frame_map_pairs,
        });

        let mut tpl_gf_group_frames = 0i32;
        let mut gf_index = 0i32;
        let mut process_frame_count = 0usize;
        let gop_length = get_gop_length(cfg.gf_size);
        let mut gf_update_type = cfg.gf_update_type;
        let gf_layer_depth = cfg.gf_layer_depth;

        while gf_index < gop_length {
            let gi = gf_index as usize;
            let frame_update_type = gf_update_type[gi];
            let ut = u32::from(frame_update_type);
            let lookahead_index =
                i32::from(cfg.gf_cur_frame_idx[gi]) + i32::from(cfg.gf_arf_src_offset[gi]);
            fp_copy.show_frame = i32::from(ut != ARF_UPDATE && ut != INTNL_ARF_UPDATE);
            fp_copy.show_existing_frame =
                i32::from(ut == INTNL_OVERLAY_UPDATE || ut == OVERLAY_UPDATE);
            fp_copy.frame_type = cfg.gf_frame_type[gi];
            if ut == LF_UPDATE {
                pframe_qindex = cfg.gf_q_val[gi];
                leaf_frame_qindex = pframe_qindex;
                if cfg.rc_mode == AOM_VBR {
                    let q_val = av1_convert_qindex_to_q(pframe_qindex, cfg.bit_depth);
                    let qindex_ratio = (pframe_qindex as f64) / (MAXQ as f64);
                    let qstep_ratio = 1.0 - qindex_ratio * qindex_ratio * 0.5;
                    let delta_q = match host.setup_op(TplSetupOp::ComputeVbrPframeQ {
                        q_val,
                        qstep_ratio,
                        bit_depth: cfg.bit_depth,
                    }) {
                        TplSetupOut::I32(d) => d,
                        _ => unreachable!(),
                    };
                    pframe_qindex = (pframe_qindex + delta_q).clamp(120, 220);
                }
            }
            let is_overlay = ut == OVERLAY_UPDATE || ut == INTNL_OVERLAY_UPDATE;
            let ok = match host.setup_op(TplSetupOp::BindGopFrame {
                gf_index,
                lookahead_index,
                is_overlay,
                process_frame_count,
                fp_copy: &mut fp_copy,
                frame_update_type,
                is_non_ref: cfg.gf_is_frame_non_ref[gi],
                layer_depth: gf_layer_depth[gi],
                max_layer_depth: cfg.gf_max_layer_depth,
                ref_map_pairs: &mut ref_frame_map_pairs,
                ref_picture_map: &mut ref_picture_map,
            }) {
                TplSetupOut::Bool(b) => b,
                _ => unreachable!(),
            };
            if !ok {
                break;
            }
            if !is_overlay {
                process_frame_count += 1;
            }
            tpl_gf_group_frames += 1;
            gf_index += 1;
        }

        let tpl_extend = cfg.lag_in_frames - MAX_GF_INTERVAL;
        let extend_frame_length = tpl_extend.min(cfg.frames_to_key - cfg.baseline_gf_interval);
        let mut extend_frame_count = 0i32;
        let last_gi = (gop_length - 1) as usize;
        let mut frame_display_index = i32::from(cfg.gf_cur_frame_idx[last_gi])
            + i32::from(cfg.gf_arf_src_offset[last_gi])
            + 1;
        while gf_index < MAX_TPL_FRAME_IDX && extend_frame_count < extend_frame_length {
            let gi = gf_index as usize;
            fp_copy.show_frame = 1;
            fp_copy.show_existing_frame = 0;
            fp_copy.frame_type = INTER_FRAME as FRAME_TYPE;
            let ok = match host.setup_op(TplSetupOp::BindExtendFrame {
                gf_index,
                frame_display_index,
                process_frame_count,
                leaf_frame_qindex,
                fp_copy: &mut fp_copy,
                layer_depth: gf_layer_depth[gi],
                max_layer_depth: cfg.gf_max_layer_depth,
                ref_map_pairs: &mut ref_frame_map_pairs,
                ref_picture_map: &mut ref_picture_map,
            }) {
                TplSetupOut::Bool(b) => b,
                _ => unreachable!(),
            };
            if !ok {
                break;
            }
            gf_update_type[gi] = LF_UPDATE as FRAME_UPDATE_TYPE;
            process_frame_count += 1;
            tpl_gf_group_frames += 1;
            extend_frame_count += 1;
            frame_display_index += 1;
            gf_index += 1;
        }

        let reduce_num_frames = cfg.reduce_num_frames
            && u32::from(gf_update_type[usize::from(cfg.gf_frame_index)]) != KF_UPDATE
            && cfg.gf_max_layer_depth > 2;
        host.setup_op(TplSetupOp::PrepareDispenser {
            pframe_qindex,
            frame_type: frame_params.frame_type,
            r0_adjust_factor: if reduce_num_frames { 1.6 } else { 1.0 },
        });

        let start_frame_idx = i32::from(cfg.gf_frame_index);
        for frame_idx in start_frame_idx..tpl_gf_group_frames {
            let fi = frame_idx as usize;
            if skip_tpl_for_frame(
                gf_update_type[fi],
                gf_layer_depth[fi],
                frame_idx,
                gop_length,
                gop_eval,
                approx_gop_eval,
                reduce_num_frames,
            ) {
                continue;
            }
            host.setup_op(TplSetupOp::RunFrameDispenser {
                frame_idx,
                gop_length,
                pframe_qindex,
            });
        }

        let bsize = convert_length_to_bsize(i32::from(cfg.tpl_bsize_1d));
        for frame_idx in (start_frame_idx..tpl_gf_group_frames).rev() {
            let fi = frame_idx as usize;
            if skip_tpl_for_frame(
                gf_update_type[fi],
                gf_layer_depth[fi],
                frame_idx,
                gop_length,
                gop_eval,
                approx_gop_eval,
                reduce_num_frames,
            ) {
                continue;
            }
            if frame_idx != 0 {
                c_assert!(
                    i32::from(mi_size_high[bsize as usize]) == (1 << i32::from(cfg.block_mis_log2)),
                    c"mi_height == (1 << tpl_data->tpl_stats_block_mis_log2)",
                    c"upstream/aom/av1/encoder/tpl_model.c",
                    1647,
                    c"mc_flow_synthesizer"
                );
                c_assert!(
                    i32::from(mi_size_wide[bsize as usize]) == (1 << i32::from(cfg.block_mis_log2)),
                    c"mi_width == (1 << tpl_data->tpl_stats_block_mis_log2)",
                    c"upstream/aom/av1/encoder/tpl_model.c",
                    1648,
                    c"mc_flow_synthesizer"
                );
                host.setup_op(TplSetupOp::SynthesizeFrame {
                    frame_idx,
                    bsize,
                    mi_rows: cfg.mi_rows,
                    mi_cols: cfg.mi_cols,
                });
            }
        }

        let cur_ut = gf_update_type[usize::from(cfg.gf_frame_index)];
        host.setup_op(TplSetupOp::FinishAndRestore {
            cur_ut,
            frame_params,
            approx_gop_eval,
        });
        if cfg.large_scale != 0 {
            return 0;
        }
        if cfg.gf_max_layer_depth_allowed == 0 {
            return 1;
        }
        if gop_eval == 0 {
            return 0;
        }
        c_assert!(
            cfg.gf_arf_index >= 0,
            c"gf_group->arf_index >= 0",
            c"upstream/aom/av1/encoder/tpl_model.c",
            2258,
            c"av1_tpl_setup_stats"
        );
        let idx0 = cfg.gf_arf_index;
        let idx1 = (tpl_gf_group_frames - 1).min(cfg.gf_arf_index + 1);
        let b0 = match host.setup_op(TplSetupOp::FrameImportance(idx0)) {
            TplSetupOut::F64(v) => v,
            _ => unreachable!(),
        };
        let b1 = match host.setup_op(TplSetupOp::FrameImportance(idx1)) {
            TplSetupOut::F64(v) => v,
            _ => unreachable!(),
        };
        eval_gop_length(&[b0, b1], gop_eval)
    }

    pub(super) struct SbRdmultPlan {
        pub(super) num_cols: i32,
        pub(super) row_start: i32,
        pub(super) row_end: i32,
        pub(super) col_start: i32,
        pub(super) row_span: usize,
        pub(super) orig_qindex_rdmult: i32,
        pub(super) new_qindex_rdmult: i32,
        pub(super) boost_index: i32,
        pub(super) layer_depth: i32,
        pub(super) update_type: FRAME_UPDATE_TYPE,
        pub(super) frame_type: FRAME_TYPE,
    }

    #[derive(Clone, Copy)]
    pub(super) struct SbRdmultInputs {
        pub(super) superres_scale_denominator: u8,
        pub(super) superres_upscaled_width: i32,
        pub(super) mi_rows: i32,
        pub(super) base_qindex: i32,
        pub(super) y_dc_delta_q: i32,
        pub(super) frame_type: FRAME_TYPE,
        pub(super) update_type: FRAME_UPDATE_TYPE,
        pub(super) layer_depth: i32,
        pub(super) gfu_boost: i32,
        pub(super) rdmult_delta_qindex: i32,
    }

    pub(super) fn plan_tpl_rdmult_setup_sb(
        inp: &SbRdmultInputs,
        sb_size: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
    ) -> SbRdmultPlan {
        let boost_index = (inp.gfu_boost / 100).min(15);
        let layer_depth = inp.layer_depth.min(6);
        let mi_col_sr = coded_to_superres_mi(mi_col, i32::from(inp.superres_scale_denominator));
        let mi_cols_sr = av1_pixels_to_mi(inp.superres_upscaled_width);
        let sb_mi_width_sr = coded_to_superres_mi(
            i32::from(mi_size_wide[sb_size as usize]),
            i32::from(inp.superres_scale_denominator),
        );
        let num_mi_w = i32::from(mi_size_wide[BLOCK_16X16 as usize]);
        let num_mi_h = i32::from(mi_size_high[BLOCK_16X16 as usize]);
        let num_cols = (mi_cols_sr + num_mi_w - 1) / num_mi_w;
        let num_rows = (inp.mi_rows + num_mi_h - 1) / num_mi_h;
        let num_bcols = (sb_mi_width_sr + num_mi_w - 1) / num_mi_w;
        let num_brows = (i32::from(mi_size_high[sb_size as usize]) + num_mi_h - 1) / num_mi_h;
        let row_start = mi_row / num_mi_w;
        let row_end = num_rows.min(row_start + num_brows);
        let col_start = mi_col_sr / num_mi_h;
        let col_end = num_cols.min(col_start + num_bcols);
        let row_span = (col_end - col_start).max(0) as usize;
        SbRdmultPlan {
            num_cols,
            row_start,
            row_end,
            col_start,
            row_span,
            orig_qindex_rdmult: inp.base_qindex + inp.y_dc_delta_q,
            new_qindex_rdmult: inp.base_qindex + inp.rdmult_delta_qindex + inp.y_dc_delta_q,
            boost_index,
            layer_depth,
            update_type: inp.update_type,
            frame_type: inp.frame_type,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_tpl_rdmult_setup_sb(
        inp: &SbRdmultInputs,
        sb_size: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        mut sum_row: impl FnMut(usize, usize) -> (f64, f64),
        mut compute_rd: impl FnMut(i32, &SbRdmultPlan) -> i32,
        mut scale_row: impl FnMut(usize, usize, f64),
    ) {
        let plan = plan_tpl_rdmult_setup_sb(inp, sb_size, mi_row, mi_col);
        let (mut cnt, mut log_sum) = (0.0f64, 0.0f64);
        if plan.row_span > 0 {
            for row in plan.row_start..plan.row_end {
                let (ls, c) = sum_row(
                    (row * plan.num_cols + plan.col_start) as usize,
                    plan.row_span,
                );
                log_sum += ls;
                cnt += c;
            }
        }
        let orig_rd = compute_rd(plan.orig_qindex_rdmult, &plan);
        let new_rd = compute_rd(plan.new_qindex_rdmult, &plan);
        let scale_adj = compute_sb_scale_adj(log_sum, cnt, orig_rd, new_rd);
        if plan.row_span > 0 {
            for row in plan.row_start..plan.row_end {
                scale_row(
                    (row * plan.num_cols + plan.col_start) as usize,
                    plan.row_span,
                    scale_adj,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn update_ref_map_after_bind(
        ridx: i32,
        rmask: i32,
        gf_index: i32,
        true_disp: i32,
        layer_depth: i32,
        max_layer_depth: i32,
        remapped: &[i32; 8],
        ref_map_pairs: &mut [RefFrameMapPair; 8],
        ref_picture_map: &mut [i32; 8],
        out: &mut [i32; 8],
        extend_clear_far: bool,
    ) {
        if ridx < REF_FRAMES && ridx != INVALID_IDX {
            ref_map_pairs[ridx as usize].disp_order = true_disp.max(0);
            ref_map_pairs[ridx as usize].pyr_level =
                get_true_pyr_level(layer_depth, true_disp, max_layer_depth);
        }
        for i in 0..INTER_REFS_PER_FRAME as usize {
            out[i] = ref_picture_map[remapped[i] as usize];
        }
        if extend_clear_far {
            out[(ALTREF_FRAME - LAST_FRAME) as usize] = -1;
            out[(LAST3_FRAME - LAST_FRAME) as usize] = -1;
            out[(BWDREF_FRAME - LAST_FRAME) as usize] = -1;
            out[(ALTREF2_FRAME - LAST_FRAME) as usize] = -1;
        }
        if rmask != 0 {
            ref_picture_map[ridx as usize] = gf_index;
        }
    }

    pub(super) fn compute_rd_plane_geom(
        tx_size: TX_SIZE,
        ss_x: i32,
        ss_y: i32,
        mi_row: i32,
        mi_col: i32,
        dst_st: i32,
        src_st: i32,
    ) -> (i32, i32, TX_SIZE, usize, i32, isize, isize) {
        let bsize_p = av1_ss_size_lookup[txsize_to_bsize[tx_size as usize] as usize][ss_x as usize]
            [ss_y as usize];
        let bw_p = i32::from(block_size_wide[bsize_p as usize]);
        let bh_p = i32::from(block_size_high[bsize_p as usize]);
        let tx_p = max_txsize_rect_lookup[bsize_p as usize];
        let pix_num =
            1usize << usize::from(num_pels_log2_lookup[txsize_to_bsize[tx_p as usize] as usize]);
        let shift = if u32::from(tx_p) == TX_32X32 { 0 } else { 2 };
        let dst_off =
            (((mi_row * MI_SIZE * dst_st) >> ss_y) + ((mi_col * MI_SIZE) >> ss_x)) as isize;
        let src_off =
            (((mi_row * MI_SIZE * src_st) >> ss_y) + ((mi_col * MI_SIZE) >> ss_x)) as isize;
        (bw_p, bh_p, tx_p, pix_num, shift, dst_off, src_off)
    }

    pub(super) fn synthesize_frame_blocks(
        mi_rows: i32,
        mi_cols: i32,
        bsize: BLOCK_SIZE,
        base_stride: i32,
        bml: u8,
        ref_map_index: &[i32; 8],
        mut read_block: impl FnMut(i32) -> (TplDepStats, [FULLPEL_MV; 2]),
        mut ref_frame_dims: impl FnMut(i32) -> (i32, i32, i32),
        mut accum_dep: impl FnMut(i32, usize, i64, i64),
    ) {
        let mi_h = i32::from(mi_size_high[bsize as usize]);
        let mi_w = i32::from(mi_size_wide[bsize as usize]);
        let mut mi_row = 0i32;
        while mi_row < mi_rows {
            let mut mi_col = 0i32;
            while mi_col < mi_cols {
                let (src_stats, fmvs) = read_block(tpl_ptr_pos(mi_row, mi_col, base_stride, bml));
                for ref_0 in 0..2usize {
                    let rfi = i32::from(src_stats.ref_frame_index[ref_0]);
                    if rfi < 0 {
                        continue;
                    }
                    let rmi = ref_map_index[rfi as usize];
                    if rmi < 0 {
                        continue;
                    }
                    let (r_rows, r_cols, r_stride) = ref_frame_dims(rmi);
                    let plan = plan_tpl_model_update_b(
                        &src_stats,
                        fmvs[ref_0],
                        mi_row,
                        mi_col,
                        bsize,
                        ref_0,
                        r_rows,
                        r_cols,
                        r_stride,
                        bml,
                    );
                    for (idx, area) in plan.targets.into_iter().flatten() {
                        accum_dep(
                            rmi,
                            idx,
                            plan.dist_total * area / plan.pix_num,
                            plan.rate_total * area / plan.pix_num,
                        );
                    }
                }
                mi_col += mi_w;
            }
            mi_row += mi_h;
        }
    }

    pub(super) fn tpl_rdmult_setup_dims(
        superres_upscaled_width: i32,
        mi_rows: i32,
    ) -> (i32, usize) {
        let mi_cols_sr = av1_pixels_to_mi(superres_upscaled_width);
        let num_mi_w = i32::from(mi_size_wide[BLOCK_16X16 as usize]);
        let num_mi_h = i32::from(mi_size_high[BLOCK_16X16 as usize]);
        let num_cols = (mi_cols_sr + num_mi_w - 1) / num_mi_w;
        let num_rows = (mi_rows + num_mi_h - 1) / num_mi_h;
        (mi_cols_sr, (num_rows * num_cols) as usize)
    }

    pub(super) fn tpl_compute_frame_mv_entropy_core(
        stats: &[TplDepStats],
        mi_rows: i32,
        mi_cols: i32,
        tpl_stride: i32,
        right_shift: u8,
        get_mv: impl Fn(&TplDepStats) -> MV,
    ) -> f64 {
        let mut count_row = [0i32; 500];
        let mut count_col = [0i32; 500];
        let mut n = 0i32;
        let step = 1i32 << i32::from(right_shift);
        let mut row = 0i32;
        while row < mi_rows {
            let mut col = 0i32;
            while col < mi_cols {
                let cur_mv =
                    get_mv(&stats[tpl_ptr_pos(row, col, tpl_stride, right_shift) as usize]);
                let up_mv = (row - step >= 0).then(|| {
                    get_mv(&stats[tpl_ptr_pos(row - step, col, tpl_stride, right_shift) as usize])
                });
                let left_mv = (col - step >= 0).then(|| {
                    get_mv(&stats[tpl_ptr_pos(row, col - step, tpl_stride, right_shift) as usize])
                });
                let diff = compute_mv_diff_from_values(cur_mv, up_mv, left_mv);
                record_mv_entropy_sample(&mut count_row, &mut count_col, diff);
                n += 1;
                col += step;
            }
            row += step;
        }
        compute_mv_entropy_from_counts(&count_row, &count_col, n)
    }

    pub(super) fn get_q_index_from_qstep_ratio_safe(
        leaf_qindex: i32,
        qstep_ratio: f64,
        bit_depth: aom_bit_depth_t,
    ) -> i32 {
        get_q_index_from_qstep_ratio(leaf_qindex, qstep_ratio, |qi| {
            f64::from(av1_dc_quant_QTX(qi, 0, bit_depth))
        })
    }

    #[inline]
    pub(super) fn tx_size_for_bsize(bsize: BLOCK_SIZE) -> TX_SIZE {
        max_txsize_lookup[bsize as usize]
    }

    pub(super) fn alloc_tpl_buffers_safe(b: &mut TplBuffers, tpl_bsize_1d: u8) -> bool {
        let pels = (i32::from(tpl_bsize_1d) * i32::from(tpl_bsize_1d)) as usize;
        b.predictor8 = ::core::ptr::null_mut();
        b.src_diff = ::core::ptr::null_mut();
        b.coeff = ::core::ptr::null_mut();
        b.qcoeff = ::core::ptr::null_mut();
        b.dqcoeff = ::core::ptr::null_mut();
        b.predictor8 = crate::aom_mem::aom_mem::aom_memalign(32, pels * 2) as *mut u8;
        b.src_diff = crate::aom_mem::aom_mem::aom_memalign(32, pels * ::core::mem::size_of::<i16>())
            as *mut i16;
        b.coeff =
            crate::aom_mem::aom_mem::aom_memalign(32, pels * ::core::mem::size_of::<tran_low_t>())
                as *mut tran_low_t;
        b.qcoeff =
            crate::aom_mem::aom_mem::aom_memalign(32, pels * ::core::mem::size_of::<tran_low_t>())
                as *mut tran_low_t;
        b.dqcoeff =
            crate::aom_mem::aom_mem::aom_memalign(32, pels * ::core::mem::size_of::<tran_low_t>())
                as *mut tran_low_t;
        !(b.predictor8.is_null()
            || b.src_diff.is_null()
            || b.coeff.is_null()
            || b.qcoeff.is_null()
            || b.dqcoeff.is_null())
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

mod raw_host {
    use ::core::marker::PhantomData;
    use ::core::mem;
    use ::core::ptr;
    use ::core::slice;

    use crate::av1::common::common_data::{mi_size_wide, tx_size_wide_unit};
    use crate::av1::common::mv::core::{
        get_fullmv_from_mv as fullmv_of, get_mv_from_fullmv as mv_of,
    };

    use super::*;

    #[cold]
    #[inline(never)]
    fn tpl_panic(msg: &str) -> ! {
        panic!("tpl: {msg}")
    }

    #[inline(always)]
    fn plane_offset(mi_row: i32, mi_col: i32, ss_x: i32, ss_y: i32, stride: i32) -> isize {
        let r = ((mi_row * MI_SIZE) >> ss_y) as isize;
        let c = ((mi_col * MI_SIZE) >> ss_x) as isize;
        r.checked_mul(stride as isize)
            .and_then(|v| v.checked_add(c))
            .unwrap_or_else(|| tpl_panic("plane offset overflow"))
    }

    #[inline(always)]
    fn set_chroma_subsampling(planes: &mut [MACROBLOCKD_PLANE; 3], ss_x: i32, ss_y: i32) {
        for p in &mut planes[1..3] {
            (p.subsampling_x, p.subsampling_y) = (ss_x, ss_y);
        }
    }

    #[inline(always)]
    fn config_tpl_subpel(sms: &mut SUBPEL_MOTION_SEARCH_PARAMS, stop: SUBPEL_FORCE_STOP) {
        sms.forced_stop = stop;
        sms.var_params.subpel_search_type = USE_2_TAPS as SUBPEL_SEARCH_TYPE;
        sms.mv_cost_params.mv_cost_type = MV_COST_NONE as MV_COST_TYPE;
    }

    #[inline(always)]
    fn assert_subpel_in_range(ok: bool) {
        c_assert!(
            ok,
            c"av1_is_subpelmv_in_range(&ms_params.mv_limits, subpel_start_mv)",
            c"upstream/aom/av1/encoder/tpl_model.c",
            341,
            c"motion_estimation"
        );
    }

    #[inline(always)]
    fn apply_mbmi(m: &mut MB_MODE_INFO, a: MbmiPatch) {
        if let Some(v) = a.r0 {
            m.ref_frame[0] = v;
        }
        if let Some(v) = a.r1 {
            m.ref_frame[1] = v;
        }
        if let Some(v) = a.comp_idx {
            m.set_compound_idx(v);
        }
        if let Some(v) = a.mv0 {
            m.mv[0] = v;
        }
        if let Some(v) = a.mv1 {
            m.mv[1] = v;
        }
    }

    #[inline(always)]
    fn build_begin_meta(
        up: bool,
        left: bool,
        tile: &TileInfo,
        is_hbd: bool,
        use_pred_sad: i32,
        sf: &TPL_SPEED_FEATURES,
        ducky: i32,
        prev_arf_disp: i64,
        bml: u8,
        ts_stride: i32,
    ) -> BeginMeta {
        BeginMeta {
            up,
            left,
            tile_row_end: tile.mi_row_end,
            tile_col_end: tile.mi_col_end,
            is_hbd,
            use_pred_sad,
            prune_intra: sf.prune_intra_modes,
            ducky,
            allow_comp: sf.allow_compound_pred,
            prev_arf_disp,
            skip_alike: sf.skip_alike_starting_mv,
            prune_start: sf.prune_starting_mv,
            bml,
            ts_stride,
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    fn mi_grid_fill_bounds(
        mw: i32,
        mh: i32,
        mi_st: i32,
        mi_row: i32,
        mi_col: i32,
        mi_rows: i32,
        mi_cols: i32,
        right_e: i32,
        bot_e: i32,
    ) -> (usize, usize) {
        let mx = i64::from(right_e >> (3 + MI_SIZE_LOG2)) + i64::from(mw);
        let my = i64::from(bot_e >> (3 + MI_SIZE_LOG2)) + i64::from(mh);
        let w = i64::from(mw).min(mx).max(0);
        let h = i64::from(mh).min(my).max(0);
        if w > 0 && h > 0 {
            assert!(
                mi_st > 0
                    && i64::from(mi_col) + w <= i64::from(mi_st)
                    && i64::from(mi_col) + w <= i64::from(mi_cols)
                    && i64::from(mi_row) + h <= i64::from(mi_rows),
                "tpl finish_block mi_grid OOB"
            );
        }
        (w as usize, h as usize)
    }

    #[inline(always)]
    fn make_buf_2d(buf0: *mut u8, width: i32, height: i32, stride: i32) -> buf_2d {
        buf_2d {
            buf: ptr::null_mut(),
            buf0,
            width,
            height,
            stride,
        }
    }

    struct MbmiPatch {
        r0: Option<MV_REFERENCE_FRAME>,
        r1: Option<MV_REFERENCE_FRAME>,
        comp_idx: Option<u8>,
        mv0: Option<int_mv>,
        mv1: Option<int_mv>,
    }

    struct IntraArgs {
        pl: i32,
        bw: i32,
        bh: i32,
        tx: TX_SIZE,
        mode: PREDICTION_MODE,
        to_pred: bool,
        d_off: isize,
        d_st: i32,
    }

    struct InterArgs {
        plane: i32,
        r0: i32,
        is_comp: i32,
        use_rec: bool,
        rf_u: usize,
        bw: i32,
        bh: i32,
        ss_x: i32,
        ss_y: i32,
        d_off: isize,
        d_st: i32,
        to_pred: bool,
        use_td_sf: bool,
        no_round: bool,
        mv_override: Option<int_mv>,
    }

    struct RdQuantArgs {
        p_idx: usize,
        tx_p: TX_SIZE,
        bw_p: i32,
        bh_p: i32,
        d_off: isize,
        d_st: i32,
        s_off: isize,
        s_st: i32,
        pix_num: usize,
        hbd: bool,
    }

    struct RdReconArgs {
        tx_p: TX_SIZE,
        pix_num: usize,
        eob: usize,
        do_recon: bool,
        p_idx: usize,
        d_off: isize,
        d_st: i32,
    }

    struct SbRdmultMeta {
        gf_sz: i32,
        gi: i32,
        eligible: bool,
        inp: core::SbRdmultInputs,
        bd: aom_bit_depth_t,
        fq: i32,
        sc: i32,
        tn: aom_tune_metric,
        md: MODE,
    }

    /// Private row-MT boundary host for `av1_mc_flow_dispenser_row`.
    /// Only constructed via `pub(super) unsafe fn new` inside `unsafe` shims.
    pub(super) struct RawTplRowHost<'a> {
        cpi: *mut AV1_COMP,
        x: *mut MACROBLOCK,
        tpl_tmp_buffers: *mut TplBuffers,
        bsize: BLOCK_SIZE,
        tx_size: TX_SIZE,
        mi_row: i32,
        mi_col: i32,
        mi_rows: i32,
        mi_cols: i32,
        bw: i32,
        bh: i32,
        src_mb_buffer: *mut u8,
        src_stride: i32,
        src_width: i32,
        dst_buffer: *mut u8,
        dst_buffer_stride: i32,
        rec_buffer_pool: [*mut u8; 3],
        rec_stride_pool: [i32; 3],
        predictor: *mut u8,
        stats_len: usize,
        active_mi_width: i32,
        active_mi_height: i32,
        block_active: bool,
        _marker: PhantomData<&'a mut ()>,
    }

    struct BeginMeta {
        up: bool,
        left: bool,
        tile_row_end: i32,
        tile_col_end: i32,
        is_hbd: bool,
        use_pred_sad: i32,
        prune_intra: i32,
        ducky: i32,
        allow_comp: i32,
        prev_arf_disp: i64,
        skip_alike: i32,
        prune_start: i32,
        bml: u8,
        ts_stride: i32,
    }

    struct BeginRawOut {
        s_st: i32,
        s_w: i32,
        d_st: i32,
        uv_st: i32,
        sb: *mut u8,
        rb: [*mut u8; 3],
        hbd: bool,
        meta: BeginMeta,
    }

    fn build_sb_rd_meta(
        gf_sz: i32,
        gi: i32,
        eligible: bool,
        cm_meta: (u8, i32, i32, i32, i32, FRAME_TYPE),
        gf_ut_ld: (FRAME_UPDATE_TYPE, i32),
        gfu_boost: i32,
        rd_dq: i32,
        bd: aom_bit_depth_t,
        cfg: (i32, aom_tune_metric, MODE),
        sc: i32,
    ) -> Box<SbRdmultMeta> {
        Box::new(SbRdmultMeta {
            gf_sz,
            gi,
            eligible,
            inp: core::SbRdmultInputs {
                superres_scale_denominator: cm_meta.0,
                superres_upscaled_width: cm_meta.1,
                mi_rows: cm_meta.2,
                base_qindex: cm_meta.3,
                y_dc_delta_q: cm_meta.4,
                frame_type: cm_meta.5,
                update_type: gf_ut_ld.0,
                layer_depth: gf_ut_ld.1,
                gfu_boost,
                rdmult_delta_qindex: rd_dq,
            },
            bd,
            fq: cfg.0,
            sc,
            tn: cfg.1,
            md: cfg.2,
        })
    }

    enum RowPrim<'b> {
        SyncWrite(i32, i32, i32),
        SyncRead(i32, i32),
        BeginSetup(i32, i32, i32, i32, BLOCK_SIZE, i32),
        RefStatus(usize),
        PadCol(usize, isize, i32, i32, bool),
        NeighborMv(i32, usize),
        PredictIntra(IntraArgs, *const u8, i32, *mut u8, i32),
        SadOrSatd(bool, Option<(usize, isize)>, i32),
        SetMbmi(MbmiPatch),
        PruneSad(usize, FULLPEL_MV),
        MePrep(usize),
        MeFull(
            usize,
            MV,
            FULLPEL_MV,
            &'b mut [i32; 5],
            &'b mut FULLPEL_MV_STATS,
        ),
        MeSubpel(
            MV,
            MV,
            SUBPEL_FORCE_STOP,
            &'b mut [i32; 5],
            &'b mut FULLPEL_MV_STATS,
        ),
        InterCfg(usize),
        BuildInter(InterArgs, *mut u8, i32),
        CompJointMe(usize, usize, int_mv, int_mv),
        ChromaMeta,
        RdPlaneMeta(usize),
        RdQuantErr(RdQuantArgs),
        RdRateAndRecon(RdReconArgs),
        FinishBlock(i32, i32, usize, TplDepStats),
        SbRdMeta,
        SbRdSum(usize, usize),
        SbRdMult(
            i32,
            aom_bit_depth_t,
            FRAME_UPDATE_TYPE,
            i32,
            i32,
            FRAME_TYPE,
            i32,
            i32,
            aom_tune_metric,
            MODE,
        ),
        SbRdScale(usize, usize, f64),
    }

    enum RowPrimOut {
        Unit,
        Bool(bool),
        Cost(i32),
        Mv(int_mv),
        RefSt(bool, bool),
        Begin(BeginRawOut),
        MePrep(*mut u8, i32, i32, i32, i32),
        MeFull(u32, FULLPEL_MV, SUBPEL_FORCE_STOP),
        MeSubRun(u32, MV),
        InterCfg(bool, i32),
        CompMvs([int_mv; 2]),
        ChromaMeta(i32, bool),
        RdMeta(bool, i32, bool),
        RdQuant(u16, i64, i64),
        SbMeta(Box<SbRdmultMeta>),
        SbSum(f64, f64),
    }

    #[inline(always)]
    fn row_prim(h: &mut RawTplRowHost<'_>, act: RowPrim<'_>) -> RowPrimOut {
        use RowPrim::*;
        use RowPrimOut::*;
        // SAFETY: `h.cpi`, thread-local `h.x`/`h.tpl_tmp_buffers`, and bounds-checked
        // reference/plane/store indices satisfy `RawTplRowHost` invariants; shared `cpi`/`cm`/`gf`
        // are read strictly via leaf projections (zero `&*cpi`/`&*cm`/`&*gf`).
        unsafe {
            let (cpi, cm, xd) = (h.cpi, &raw mut (*h.cpi).common, &raw mut (*h.x).e_mbd);
            let td = &raw mut (*(*cpi).ppi).tpl_data;
            match act {
                SyncWrite(r, c, cols) => {
                    (*cpi).mt_info.tpl_row_mt.sync_write_ptr.expect("non-null")(
                        &raw mut (*td).tpl_mt_sync,
                        r,
                        c,
                        cols,
                    );
                    Unit
                }
                SyncRead(r, c) => {
                    let rmt = &raw const (*cpi).mt_info.tpl_row_mt;
                    (*rmt).sync_read_ptr.expect("non-null")(&raw mut (*td).tpl_mt_sync, r, c);
                    let ex = (*cpi).mt_info.num_workers > 1 && {
                        crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*rmt).mutex_));
                        let e = (*rmt).tpl_mt_exit;
                        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
                            (*rmt).mutex_,
                        ));
                        e
                    };
                    Bool(ex)
                }
                BeginSetup(mr, mc, mw, mh, bsize, bip) => {
                    let (tf, mp) = (
                        (*td).tpl_frame.offset((*td).frame_idx as isize),
                        &raw mut (*cm).mi_params,
                    );
                    av1_set_mv_col_limits(mp, &raw mut (*h.x).mv_limits, mc, mw, bip);
                    let (cb, rp) = ((*xd).cur_buf, (*tf).rec_picture);
                    if cb.is_null()
                        || rp.is_null()
                        || (*mp).mi_grid_base.is_null()
                        || (*mp).mi_alloc.is_null()
                    {
                        tpl_panic("begin_block null ptr");
                    }
                    let (rb, sb) = (
                        &raw const (*rp).c2rust_unnamed_4.c2rust_unnamed,
                        &raw const (*cb).c2rust_unnamed_4.c2rust_unnamed,
                    );
                    let hbd = is_cur_buf_hbd(xd) != 0;
                    set_chroma_subsampling(
                        &mut (*xd).plane,
                        (*cb).subsampling_x,
                        (*cb).subsampling_y,
                    );
                    set_mode_info_offsets(mp, &raw mut (*cpi).mbmi_ext_info, h.x, xd, mr, mc);
                    let tile = (*xd).tile;
                    set_mi_row_col(
                        xd,
                        &raw const tile,
                        mr,
                        mh,
                        mc,
                        mw,
                        (*mp).mi_rows,
                        (*mp).mi_cols,
                    );
                    set_plane_n4(xd, mw, mh, av1_num_planes(cm));
                    let m = &mut **(*xd).mi;
                    (m.bsize, m.motion_mode, m.ref_frame[0]) =
                        (bsize, SIMPLE_TRANSLATION as _, INTRA_FRAME as _);
                    Begin(BeginRawOut {
                        s_st: (*cb).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                        s_w: (*cb).c2rust_unnamed.c2rust_unnamed.y_width,
                        d_st: (*rp).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                        uv_st: (*rp).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
                        sb: (*sb).y_buffer,
                        rb: [(*rb).y_buffer, (*rb).u_buffer, (*rb).v_buffer],
                        hbd,
                        meta: build_begin_meta(
                            (*xd).up_available,
                            (*xd).left_available,
                            &(*xd).tile,
                            hbd,
                            (*tf).use_pred_sad,
                            &(*cpi).sf.tpl_sf,
                            (*cpi).use_ducky_encode,
                            (*td).prev_gop_arf_disp_order,
                            (*td).tpl_stats_block_mis_log2,
                            (*tf).stride,
                        ),
                    })
                }
                RefStatus(r) => {
                    let ok = !(*td).ref_frame[r].is_null() && !(*td).src_ref_frame[r].is_null();
                    RefSt(ok, ok && (*td).src_ref_frame[r] == (*td).ref_frame[r])
                }
                PadCol(pl, off, st, n, hbd) => {
                    let (st, n) = (st as isize, n as isize);
                    if hbd {
                        let d = CONVERT_TO_SHORTPTR(h.rec_buffer_pool[pl].wrapping_offset(off));
                        let p = *d.offset((n - 1) * st - 1);
                        for i in 0..n {
                            *d.offset((n + i) * st - 1) = p;
                        }
                    } else {
                        let d = h.rec_buffer_pool[pl].offset(off);
                        let p = *d.offset((n - 1) * st - 1);
                        for i in 0..n {
                            *d.offset((n + i) * st - 1) = p;
                        }
                    }
                    Unit
                }
                NeighborMv(pos, r) => {
                    let tf = (*td).tpl_frame.offset((*td).frame_idx as isize);
                    if (*tf).tpl_stats_ptr.is_null() {
                        tpl_panic("null tpl_stats_ptr");
                    }
                    Mv((*(*tf).tpl_stats_ptr.offset(pos as isize)).mv[r])
                }
                PredictIntra(a, src, ss, dst, os) => {
                    let seq = (*cm).seq_params;
                    if seq.is_null() {
                        tpl_panic("PredictIntra null seq_params");
                    }
                    av1_predict_intra_block(
                        xd,
                        (*seq).sb_size,
                        i32::from((*seq).enable_intra_edge_filter),
                        a.bw,
                        a.bh,
                        a.tx,
                        a.mode,
                        0,
                        0,
                        FILTER_INTRA_MODES as _,
                        src,
                        ss,
                        dst,
                        os,
                        0,
                        0,
                        a.pl,
                    );
                    Unit
                }
                SadOrSatd(use_sad, src_ref, p_st) => {
                    let pred = if let Some((rf_u, off)) = src_ref {
                        let rf = (*td).src_ref_frame[rf_u];
                        if rf.is_null() {
                            tpl_panic("null src_ref_frame");
                        }
                        (*rf).c2rust_unnamed_4.c2rust_unnamed.y_buffer.offset(off)
                    } else {
                        h.predictor
                    };
                    Cost(if use_sad {
                        (*(*cpi).ppi).fn_ptr[h.bsize as usize]
                            .sdf
                            .expect("non-null")(
                            h.src_mb_buffer, h.src_stride, pred, p_st
                        ) as i32
                    } else {
                        let (bd, sd, cf) = (
                            get_bit_depth_info(xd),
                            (*h.tpl_tmp_buffers).src_diff,
                            (*h.tpl_tmp_buffers).coeff,
                        );
                        (if bd.use_highbitdepth_buf != 0 {
                            *aom_highbd_subtract_block
                        } else {
                            *aom_subtract_block
                        })
                        .expect("non-null")(
                            h.bh,
                            h.bw,
                            sd,
                            h.bw as isize,
                            h.src_mb_buffer,
                            h.src_stride as isize,
                            pred,
                            p_st as isize,
                        );
                        av1_quick_txfm(0, h.tx_size, bd, sd, h.bw, cf);
                        aom_satd_c(cf, h.bw * h.bh)
                    })
                }
                SetMbmi(a) => {
                    if (*xd).mi.is_null() || (*(*xd).mi).is_null() {
                        tpl_panic("null mbmi");
                    }
                    apply_mbmi(&mut **(*xd).mi, a);
                    Unit
                }
                PruneSad(rf_u, mut fmv) => {
                    let rf = (*td).src_ref_frame[rf_u];
                    if rf.is_null() {
                        tpl_panic("null src_ref_frame");
                    }
                    let st = (*rf).c2rust_unnamed_3.c2rust_unnamed.y_stride;
                    clamp_fullmv(&raw mut fmv, &raw const (*h.x).mv_limits);
                    let p = (*rf).c2rust_unnamed_4.c2rust_unnamed.y_buffer.offset(
                        ((h.mi_row * MI_SIZE + i32::from(fmv.row)) * st
                            + h.mi_col * MI_SIZE
                            + i32::from(fmv.col)) as isize,
                    );
                    Cost((*(*cpi).ppi).fn_ptr[h.bsize as usize]
                        .sdf
                        .expect("non-null")(
                        h.src_mb_buffer, h.src_stride, p, st
                    ) as i32)
                }
                RowPrim::MePrep(rf_u) => {
                    let rf = (*td).src_ref_frame[rf_u];
                    if rf.is_null() {
                        tpl_panic("null src_ref_frame");
                    }
                    let (st, rw) = (
                        (*rf).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                        (*rf).c2rust_unnamed.c2rust_unnamed.y_width,
                    );
                    let rmb = (*rf)
                        .c2rust_unnamed_4
                        .c2rust_unnamed
                        .y_buffer
                        .offset((h.mi_row * MI_SIZE * st + h.mi_col * MI_SIZE) as isize);
                    let cfg_st = |i: usize| {
                        (*(&raw const (*cpi).mv_search_params.search_site_cfg[i])
                            .cast::<search_site_config>())
                        .stride
                    };
                    RowPrimOut::MePrep(
                        rmb,
                        st,
                        rw,
                        cfg_st(SS_CFG_SRC as usize),
                        cfg_st(SS_CFG_LOOKAHEAD as usize),
                    )
                }
                RowPrim::MeFull(slot, mut cmv, smv, cl, stats) => {
                    let (sf, mut fms, mut fmv) = (
                        &raw const (*cpi).sf.tpl_sf,
                        mem::zeroed(),
                        FULLPEL_MV { row: 0, col: 0 },
                    );
                    av1_make_default_fullpel_ms_params(
                        &raw mut fms,
                        cpi,
                        h.x,
                        h.bsize,
                        &raw mut cmv,
                        smv,
                        (&raw const (*cpi).mv_search_params.search_site_cfg[slot]).cast(),
                        (*sf).search_method,
                        0,
                    );
                    let bsme = av1_full_pixel_search(
                        smv,
                        &raw mut fms,
                        (*sf).reduce_first_step_size.min(9),
                        cond_cost_list(cpi, cl.as_mut_ptr()),
                        &raw mut fmv,
                        stats,
                        ptr::null_mut(),
                    ) as u32;
                    RowPrimOut::MeFull(bsme, fmv, (*sf).subpel_force_stop)
                }
                MeSubpel(mut cmv, sub_s, stop, cl, stats) => {
                    let mut sms: SUBPEL_MOTION_SEARCH_PARAMS = mem::zeroed();
                    av1_make_default_subpel_ms_params(
                        &raw mut sms,
                        cpi,
                        h.x,
                        h.bsize,
                        &raw mut cmv,
                        cl.as_mut_ptr(),
                    );
                    config_tpl_subpel(&mut sms, stop);
                    assert_subpel_in_range(
                        av1_is_subpelmv_in_range(&raw const sms.mv_limits, sub_s) != 0,
                    );
                    let (mut bmv, mut dist, mut sse) = (MV { row: 0, col: 0 }, 0i32, 0u32);
                    let sme = (*cpi)
                        .mv_search_params
                        .find_fractional_mv_step
                        .expect("non-null")(
                        xd,
                        cm,
                        &raw mut sms,
                        sub_s,
                        stats,
                        &raw mut bmv,
                        &raw mut dist,
                        &raw mut sse,
                        ptr::null_mut(),
                    ) as u32;
                    MeSubRun(sme, bmv)
                }
                RowPrim::InterCfg(rf_u) => {
                    let rf = (*td).src_ref_frame[rf_u];
                    if rf.is_null() {
                        tpl_panic("null src_ref_frame");
                    }
                    RowPrimOut::InterCfg(
                        u32::from((*cpi).sf.tpl_sf.subpel_force_stop) != FULL_PEL,
                        (*rf).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                    )
                }
                BuildInter(a, dst, st) => {
                    let rf = if a.use_rec {
                        (*td).ref_frame[a.rf_u]
                    } else {
                        (*td).src_ref_frame[a.rf_u]
                    };
                    if rf.is_null() {
                        tpl_panic("null inter ref");
                    }
                    let (pi, wi) = (a.plane as usize, usize::from(a.plane != 0));
                    let rb = make_buf_2d(
                        (*rf).c2rust_unnamed_4.buffers[pi],
                        (*rf).c2rust_unnamed.widths[wi],
                        (*rf).c2rust_unnamed_0.heights[wi],
                        (*rf).c2rust_unnamed_3.strides[wi],
                    );
                    let mut ip: InterPredParams = mem::zeroed();
                    let sf = if a.use_td_sf {
                        &raw const (*td).sf
                    } else {
                        (*xd).block_ref_scale_factors[0]
                    };
                    av1_init_inter_params(
                        &raw mut ip,
                        a.bw,
                        a.bh,
                        (h.mi_row * MI_SIZE) >> a.ss_y,
                        (h.mi_col * MI_SIZE) >> a.ss_x,
                        a.ss_x,
                        a.ss_y,
                        (*xd).bd,
                        is_cur_buf_hbd(xd),
                        0,
                        sf,
                        &raw const rb,
                        av1_broadcast_interp_filter(EIGHTTAP_REGULAR),
                    );
                    if a.is_comp != 0 {
                        av1_init_comp_mode(&raw mut ip);
                    }
                    ip.conv_params = if a.no_round {
                        get_conv_params_no_round(
                            a.r0,
                            a.plane,
                            (*xd).tmp_conv_dst,
                            MAX_SB_SIZE,
                            a.is_comp,
                            (*xd).bd,
                        )
                    } else {
                        get_conv_params(0, 0, (*xd).bd)
                    };
                    let mut mv = a
                        .mv_override
                        .unwrap_or_else(|| (**(*xd).mi).mv[a.r0 as usize])
                        .as_mv;
                    av1_enc_build_one_inter_predictor(dst, st, &raw mut mv, &raw mut ip);
                    Unit
                }
                CompJointMe(rf0, rf1, mv0, mv1) => {
                    if (*xd).mi.is_null() || (*(*xd).mi).is_null() {
                        tpl_panic("null mbmi");
                    }
                    let (rfp, m) = (
                        [(*td).src_ref_frame[rf0], (*td).src_ref_frame[rf1]],
                        *(*xd).mi,
                    );
                    if rfp[0].is_null() || rfp[1].is_null() {
                        tpl_panic("null comp ref");
                    }
                    ((*m).ref_frame[0], (*m).ref_frame[1], (*m).mode) = (
                        (rf0 as i32 + LAST_FRAME) as _,
                        (rf1 as i32 + LAST_FRAME) as _,
                        NEW_NEWMV as _,
                    );
                    let (rft, rmi) = (
                        av1_ref_frame_type((&raw const (*m).ref_frame).cast()) as usize,
                        usize::from((*m).ref_mv_idx()),
                    );
                    (
                        (*h.x).mbmi_ext.ref_mv_stack[rft][rmi].this_mv,
                        (*h.x).mbmi_ext.ref_mv_stack[rft][rmi].comp_mv,
                    ) = (mv0, mv1);
                    let mut ymb: [[buf_2d; 3]; 2] = mem::zeroed();
                    for i in 0..2 {
                        av1_setup_pred_block(
                            xd,
                            ymb[i].as_mut_ptr(),
                            rfp[i],
                            (*xd).block_ref_scale_factors[i],
                            (*xd).block_ref_scale_factors[i],
                            MAX_MB_PLANE,
                        );
                        for p in 0..3 {
                            (*xd).plane[p].pre[i] = ymb[i][p];
                        }
                    }
                    let (mut tmv, mut rmv) = ([mv0, mv1], 0i32);
                    av1_joint_motion_search(
                        cpi,
                        h.x,
                        h.bsize,
                        tmv.as_mut_ptr(),
                        ptr::null(),
                        0,
                        &raw mut rmv,
                        i32::from((*cpi).sf.mv_sf.disable_second_mv == 0),
                        NUM_JOINT_ME_REFINE_ITER,
                        true,
                    );
                    CompMvs(tmv)
                }
                RowPrim::ChromaMeta => RowPrimOut::ChromaMeta(
                    if (*cpi).sf.tpl_sf.use_y_only_rate_distortion != 0 {
                        1
                    } else {
                        av1_num_planes(cm)
                    },
                    is_cur_buf_hbd(xd) != 0,
                ),
                RdPlaneMeta(pi) => {
                    let cb = (*xd).cur_buf;
                    RdMeta(
                        (*cpi).sf.tpl_sf.use_y_only_rate_distortion != 0,
                        if pi == 0 {
                            (*cb).c2rust_unnamed_3.c2rust_unnamed.y_stride
                        } else {
                            (*cb).c2rust_unnamed_3.c2rust_unnamed.uv_stride
                        },
                        is_cur_buf_hbd(xd) != 0,
                    )
                }
                RdQuantErr(a) => {
                    let (bd, b) = (get_bit_depth_info(xd), &*h.tpl_tmp_buffers);
                    let (dst, src) = (
                        h.rec_buffer_pool[a.p_idx].offset(a.d_off),
                        (*(*xd).cur_buf).c2rust_unnamed_4.buffers[a.p_idx].offset(a.s_off),
                    );
                    (if bd.use_highbitdepth_buf != 0 {
                        *aom_highbd_subtract_block
                    } else {
                        *aom_subtract_block
                    })
                    .expect("non-null")(
                        a.bh_p,
                        a.bw_p,
                        b.src_diff,
                        a.bw_p as isize,
                        src,
                        a.s_st as isize,
                        dst,
                        a.d_st as isize,
                    );
                    av1_quick_txfm(0, a.tx_p, bd, b.src_diff, a.bw_p, b.coeff);
                    let so = (&raw const av1_scan_orders)
                        .cast::<[SCAN_ORDER; 16]>()
                        .offset(a.tx_p as isize)
                        .cast::<SCAN_ORDER>()
                        .offset(DCT_DCT as isize);
                    let (mut qp, mut eob, mut sse) = (mem::zeroed(), 0u16, 0i64);
                    av1_setup_quant(a.tx_p, 0, AV1_XFORM_QUANT_FP as i32, 0, &raw mut qp);
                    (if a.hbd {
                        av1_highbd_quantize_fp_facade
                    } else {
                        av1_quantize_fp_facade
                    })(
                        b.coeff,
                        a.pix_num as isize,
                        (&raw const (*h.x).plane).cast(),
                        b.qcoeff,
                        b.dqcoeff,
                        &raw mut eob,
                        so,
                        &raw mut qp,
                    );
                    let re = if a.hbd {
                        av1_highbd_block_error.expect("non-null")(
                            b.coeff,
                            b.dqcoeff,
                            a.pix_num as isize,
                            &raw mut sse,
                            (*xd).bd,
                        )
                    } else {
                        av1_block_error.expect("non-null")(
                            b.coeff,
                            b.dqcoeff,
                            a.pix_num as isize,
                            &raw mut sse,
                        )
                    };
                    RdQuant(eob, re, sse)
                }
                RdRateAndRecon(a) => {
                    let so = (&raw const av1_scan_orders)
                        .cast::<[SCAN_ORDER; 16]>()
                        .offset(a.tx_p as isize)
                        .cast::<SCAN_ORDER>()
                        .offset(DCT_DCT as isize);
                    let rate = core::rate_estimator(
                        slice::from_raw_parts((*h.tpl_tmp_buffers).qcoeff, a.pix_num),
                        slice::from_raw_parts((*so).scan, a.pix_num),
                        a.eob,
                    );
                    if a.do_recon {
                        av1_inverse_transform_block(
                            xd,
                            (*h.tpl_tmp_buffers).dqcoeff,
                            0,
                            DCT_DCT as _,
                            a.tx_p,
                            h.rec_buffer_pool[a.p_idx].offset(a.d_off),
                            a.d_st,
                            a.eob as i32,
                            0,
                        );
                    }
                    Cost(rate)
                }
                FinishBlock(mw, mh, s_idx, stats) => {
                    if (*xd).mi.is_null() {
                        tpl_panic("null xd.mi");
                    }
                    let mi_st = (*cm).mi_params.mi_stride;
                    let (w, ht) = mi_grid_fill_bounds(
                        mw,
                        mh,
                        mi_st,
                        h.mi_row,
                        h.mi_col,
                        h.mi_rows,
                        h.mi_cols,
                        (*xd).mb_to_right_edge,
                        (*xd).mb_to_bottom_edge,
                    );
                    if w > 0 {
                        let (mi, mbmi) = ((*xd).mi, *(*xd).mi);
                        for idy in 0..ht {
                            slice::from_raw_parts_mut(mi.add(idy * mi_st as usize), w).fill(mbmi);
                        }
                    }
                    let tf = (*td).tpl_frame.offset((*td).frame_idx as isize);
                    if (*tf).tpl_stats_ptr.is_null() {
                        tpl_panic("null tpl_stats_ptr");
                    }
                    (*tf).tpl_stats_ptr.add(s_idx).write(stats);
                    Unit
                }
                SbRdMeta => {
                    let (gf, gi) = (
                        &raw const (*(*cpi).ppi).gf_group,
                        i32::from((*cpi).gf_frame_index),
                    );
                    let u = gi as usize;
                    let eligible = gi < MAX_TPL_FRAME_IDX
                        && (*(*td).tpl_frame.offset(gi as isize)).is_valid != 0
                        && is_frame_tpl_eligible(gf, (*cpi).gf_frame_index) != 0
                        && u32::from((*cpi).oxcf.q_cfg.aq_mode) == NO_AQ;
                    SbMeta(build_sb_rd_meta(
                        (*gf).size,
                        gi,
                        eligible,
                        (
                            (*cm).superres_scale_denominator,
                            (*cm).superres_upscaled_width,
                            (*cm).mi_params.mi_rows,
                            (*cm).quant_params.base_qindex,
                            (*cm).quant_params.y_dc_delta_q,
                            (*cm).current_frame.frame_type,
                        ),
                        ((*gf).update_type[u], (*gf).layer_depth[u]),
                        (*(*cpi).ppi).p_rc.gfu_boost,
                        (*h.x).rdmult_delta_qindex,
                        (*(*cm).seq_params).bit_depth,
                        (
                            (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
                            (*cpi).oxcf.tune_cfg.tuning,
                            (*cpi).oxcf.mode,
                        ),
                        is_stat_consumption_stage(cpi),
                    ))
                }
                SbRdSum(off, n) => {
                    let s = slice::from_raw_parts((*cpi).tpl_rdmult_scaling_factors.add(off), n);
                    SbSum(s.iter().map(|v| v.ln()).sum(), n as f64)
                }
                SbRdMult(q, bd, ut, ld, bi, ft, fq, sc, tn, md) => {
                    Cost(av1_compute_rd_mult(q, bd, ut, ld, bi, ft, fq, sc, tn, md))
                }
                SbRdScale(off, n, adj) => {
                    core::scale_sb_rdmult_row(
                        slice::from_raw_parts((*cpi).tpl_rdmult_scaling_factors.add(off), n),
                        slice::from_raw_parts_mut(
                            (*(*cpi).ppi).tpl_sb_rdmult_scaling_factors.add(off).cast(),
                            n,
                        ),
                        adj,
                    );
                    Unit
                }
            }
        }
    }

    impl<'a> RawTplRowHost<'a> {
        #[allow(clippy::too_many_arguments)]
        fn init_row(
            cpi: *mut AV1_COMP,
            x: *mut MACROBLOCK,
            tpl_tmp_buffers: *mut TplBuffers,
            mi_row: i32,
            bsize: BLOCK_SIZE,
            tx_size: TX_SIZE,
            mi_rows: i32,
            mi_cols: i32,
            bml: u8,
            stride: i32,
            bip: i32,
            stats_len: usize,
        ) -> (Self, core::TplRowConfig) {
            let cfg = core::build_tpl_row_cfg(mi_cols, mi_row, bsize, bml, stride, bip);
            (
                Self {
                    cpi,
                    x,
                    tpl_tmp_buffers,
                    bsize,
                    tx_size,
                    mi_row,
                    mi_col: 0,
                    mi_rows,
                    mi_cols,
                    bw: 0,
                    bh: 0,
                    src_mb_buffer: ptr::null_mut(),
                    src_stride: 0,
                    src_width: 0,
                    dst_buffer: ptr::null_mut(),
                    dst_buffer_stride: 0,
                    rec_buffer_pool: [ptr::null_mut(); 3],
                    rec_stride_pool: [0; 3],
                    predictor: ptr::null_mut(),
                    stats_len,
                    active_mi_width: 0,
                    active_mi_height: 0,
                    block_active: false,
                    _marker: PhantomData,
                },
                cfg,
            )
        }

        #[allow(clippy::too_many_arguments)]
        #[inline(always)]
        fn set_begin_bufs(
            &mut self,
            s_st: i32,
            s_w: i32,
            d_st: i32,
            src_mb: *mut u8,
            dst_mb: *mut u8,
            rec_pool: [*mut u8; 3],
            rec_st: [i32; 3],
            p8: *mut u8,
            hbd: bool,
        ) {
            self.src_stride = s_st;
            self.src_width = s_w;
            self.dst_buffer_stride = d_st;
            self.src_mb_buffer = src_mb;
            self.dst_buffer = dst_mb;
            self.rec_buffer_pool = rec_pool;
            self.rec_stride_pool = rec_st;
            self.predictor = if hbd {
                ((p8 as usize) >> 1) as *mut u8
            } else {
                p8
            };
        }

        // SAFETY: caller guarantees `cpi`, `x`, and `tpl_tmp_buffers` (when non-null) are valid for `'a`;
        // `x` and `tpl_tmp_buffers` are thread-local; shared `cpi`/`ppi`/`tpl_data`/`tpl_frame`
        // are accessed only via raw leaf projections and synchronized via `tpl_mt_sync`.
        pub(super) unsafe fn new(
            cpi: *mut AV1_COMP,
            x: *mut MACROBLOCK,
            tmp: *mut TplBuffers,
            mi_row: i32,
            bsize: BLOCK_SIZE,
            tx_size: TX_SIZE,
        ) -> (Self, core::TplRowConfig) {
            let (mr, mc, bml, st, bip, sl) = if tmp.is_null() {
                (0, 0, 0, 0, 0, 0)
            } else {
                let td = &raw const (*(*cpi).ppi).tpl_data;
                let (tf, mp) = (
                    (*td).tpl_frame.offset((*td).frame_idx as isize),
                    &raw const (*cpi).common.mi_params,
                );
                (
                    (*mp).mi_rows,
                    (*mp).mi_cols,
                    (*td).tpl_stats_block_mis_log2,
                    (*tf).stride,
                    (*td).border_in_pixels,
                    ((*tf).height * (*tf).stride).max(0) as usize,
                )
            };
            Self::init_row(
                cpi, x, tmp, mi_row, bsize, tx_size, mr, mc, bml, st, bip, sl,
            )
        }

        #[inline(always)]
        fn with_x_mut<R>(
            &mut self,
            f: impl FnOnce(&mut MACROBLOCK, Option<&mut TplBuffers>) -> R,
        ) -> R {
            // SAFETY: `self.x` and optional `self.tpl_tmp_buffers` are thread-local to this row worker.
            let (x, b) = unsafe { (&mut *self.x, self.tpl_tmp_buffers.as_mut()) };
            f(x, b)
        }

        #[inline(always)]
        fn row_prim(&mut self, act: RowPrim<'_>) -> RowPrimOut {
            row_prim(self, act)
        }

        #[inline(always)]
        fn call_predict_intra(&mut self, a: IntraArgs) {
            let (src, ss, dst, os) = if a.to_pred {
                (
                    self.dst_buffer.cast_const(),
                    self.dst_buffer_stride,
                    self.predictor,
                    self.bw,
                )
            } else {
                let p = self.rec_buffer_pool[a.pl as usize].wrapping_offset(a.d_off);
                (p.cast_const(), a.d_st, p, a.d_st)
            };
            self.row_prim(RowPrim::PredictIntra(a, src, ss, dst, os));
        }

        #[inline(always)]
        fn call_build_inter(&mut self, a: InterArgs) {
            let (dst, st) = if a.to_pred {
                (self.predictor, self.bw)
            } else {
                (
                    self.rec_buffer_pool[a.plane as usize].wrapping_offset(a.d_off),
                    a.d_st,
                )
            };
            self.row_prim(RowPrim::BuildInter(a, dst, st));
        }

        pub(super) fn run_rdmult_setup_sb(
            &mut self,
            sb_size: BLOCK_SIZE,
            mi_row: i32,
            mi_col: i32,
        ) {
            let RowPrimOut::SbMeta(m) = self.row_prim(RowPrim::SbRdMeta) else {
                unreachable!()
            };
            c_assert!(
                !(m.gf_sz > 0) || m.gi < m.gf_sz,
                c"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)",
                c"upstream/aom/av1/encoder/tpl_model.c",
                2328,
                c"av1_tpl_rdmult_setup_sb"
            );
            if !m.eligible {
                return;
            }
            let this = ::core::cell::RefCell::new(self);
            core::run_tpl_rdmult_setup_sb(
                &m.inp,
                sb_size,
                mi_row,
                mi_col,
                |off, n| match this.borrow_mut().row_prim(RowPrim::SbRdSum(off, n)) {
                    RowPrimOut::SbSum(s, c) => (s, c),
                    _ => unreachable!(),
                },
                |q, p| match this.borrow_mut().row_prim(RowPrim::SbRdMult(
                    q,
                    m.bd,
                    p.update_type,
                    p.layer_depth,
                    p.boost_index,
                    p.frame_type,
                    m.fq,
                    m.sc,
                    m.tn,
                    m.md,
                )) {
                    RowPrimOut::Cost(v) => v,
                    _ => unreachable!(),
                },
                |off, n, adj| {
                    this.borrow_mut().row_prim(RowPrim::SbRdScale(off, n, adj));
                },
            );
        }

        #[inline(always)]
        fn eval_satd_or_sad(
            &mut self,
            use_sad: bool,
            src_ref: Option<(usize, isize)>,
            p_st: i32,
        ) -> i32 {
            if !use_sad {
                c_assert!(
                    self.bh >= 4 && self.bw >= 4,
                    c"rows >= 4 && cols >= 4",
                    c"upstream/aom/av1/encoder/tpl_model.c",
                    220,
                    c"tpl_subtract_block"
                );
            }
            match self.row_prim(RowPrim::SadOrSatd(use_sad, src_ref, p_st)) {
                RowPrimOut::Cost(c) => c,
                _ => unreachable!(),
            }
        }

        fn run_motion_est(&mut self, rf_u: usize, center_mv: int_mv) -> (u32, int_mv) {
            let RowPrimOut::MePrep(rmb, st, rw, s0, s1) = self.row_prim(RowPrim::MePrep(rf_u))
            else {
                unreachable!()
            };
            let (sb, s_st, s_w) = (self.src_mb_buffer, self.src_stride, self.src_width);
            self.with_x_mut(|x, _| {
                (
                    x.plane[0].src.buf,
                    x.plane[0].src.stride,
                    x.plane[0].src.width,
                ) = (sb, s_st, s_w);
                (
                    x.e_mbd.plane[0].pre[0].buf,
                    x.e_mbd.plane[0].pre[0].stride,
                    x.e_mbd.plane[0].pre[0].width,
                ) = (rmb, st, rw);
            });
            let (slot, stride_ok) = if s0 == st {
                (SS_CFG_SRC as usize, true)
            } else {
                (SS_CFG_LOOKAHEAD as usize, s1 == st)
            };
            c_assert!(
                stride_ok,
                c"search_site_cfg->stride == ref_stride",
                c"upstream/aom/av1/encoder/tpl_model.c",
                314,
                c"motion_estimation"
            );
            let cmv = center_mv_t {
                mv: center_mv,
                sad: 0,
            }
            .mv_row_col();
            let cmv_mv = MV {
                row: cmv.0,
                col: cmv.1,
            };
            let smv = fullmv_of(&cmv_mv);
            let mut cl = [0i32; 5];
            let mut stats = FULLPEL_MV_STATS {
                err_cost: 0,
                distortion: 0,
                sse: 0,
            };
            let RowPrimOut::MeFull(bsme, bfmv, stop) =
                self.row_prim(RowPrim::MeFull(slot, cmv_mv, smv, &mut cl, &mut stats))
            else {
                unreachable!()
            };
            if u32::from(stop) == FULL_PEL {
                return (
                    bsme,
                    int_mv {
                        as_mv: mv_of(&bfmv),
                    },
                );
            }
            stats.err_cost = 0;
            let sub_s = mv_of(&bfmv);
            let RowPrimOut::MeSubRun(sme, bmv) =
                self.row_prim(RowPrim::MeSubpel(cmv_mv, sub_s, stop, &mut cl, &mut stats))
            else {
                unreachable!()
            };
            (sme, int_mv { as_mv: bmv })
        }
    }

    impl core::TplRowHost for RawTplRowHost<'_> {
        fn sync_op(&mut self, write: bool, tplb_row: i32, tplb_col: i32, cols: i32) -> bool {
            if write {
                self.row_prim(RowPrim::SyncWrite(tplb_row, tplb_col, cols));
                false
            } else {
                matches!(
                    self.row_prim(RowPrim::SyncRead(tplb_row, tplb_col)),
                    RowPrimOut::Bool(true)
                )
            }
        }

        fn begin_block(
            &mut self,
            mi_row: i32,
            mi_col: i32,
            mi_width: i32,
            mi_height: i32,
            bsize: BLOCK_SIZE,
            tx_size: TX_SIZE,
            border_in_pixels: i32,
        ) -> core::TplBlockCtx {
            assert!(
                mi_row >= 0
                    && mi_col >= 0
                    && mi_row < self.mi_rows
                    && mi_col < self.mi_cols
                    && (bsize as usize) < BLOCK_SIZES_ALL as usize
                    && (tx_size as usize) < TX_SIZES_ALL as usize
                    && mi_size_wide[bsize as usize] <= mi_size_wide[self.bsize as usize]
                    && mi_size_high[bsize as usize] <= mi_size_high[self.bsize as usize]
                    && tx_size_wide_unit[tx_size as usize]
                        <= i32::from(mi_size_wide[self.bsize as usize])
                    && tx_size_high_unit[tx_size as usize]
                        <= i32::from(mi_size_high[self.bsize as usize])
                    && mi_width == i32::from(mi_size_wide[bsize as usize])
                    && mi_height == i32::from(mi_size_high[bsize as usize]),
                "tpl begin_block coords/bsize/tx_size OOB"
            );
            self.block_active = false;
            self.mi_row = mi_row;
            self.mi_col = mi_col;
            self.bw = 4 << i32::from(mi_size_wide_log2[bsize as usize]);
            self.bh = 4 << i32::from(mi_size_high_log2[bsize as usize]);
            self.active_mi_width = mi_width;
            self.active_mi_height = mi_height;
            let RowPrimOut::Begin(b) = self.row_prim(RowPrim::BeginSetup(
                mi_row,
                mi_col,
                mi_width,
                mi_height,
                bsize,
                border_in_pixels,
            )) else {
                unreachable!()
            };
            let p8 = self.with_x_mut(|_, tb| tb.expect("null tpl_tmp_buffers").predictor8);
            self.set_begin_bufs(
                b.s_st,
                b.s_w,
                b.d_st,
                b.sb.wrapping_offset((mi_row * MI_SIZE * b.s_st + mi_col * MI_SIZE) as isize),
                b.rb[0].wrapping_offset((mi_row * MI_SIZE * b.d_st + mi_col * MI_SIZE) as isize),
                b.rb,
                [b.d_st, b.uv_st, b.uv_st],
                p8,
                b.hbd,
            );
            let m = b.meta;
            if m.left && mi_row + tx_size_high_unit[tx_size as usize] < m.tile_row_end {
                let d_off = plane_offset(mi_row, mi_col, 0, 0, self.dst_buffer_stride);
                assert!(
                    self.dst_buffer_stride > 0
                        && self.bw > 0
                        && i64::from(self.bw)
                            .checked_mul(2)
                            .and_then(|v| v.checked_mul(i64::from(self.dst_buffer_stride)))
                            .is_some(),
                    "tpl pad_col invalid stride/bw"
                );
                self.row_prim(RowPrim::PadCol(
                    0,
                    d_off,
                    self.dst_buffer_stride,
                    self.bw,
                    m.is_hbd,
                ));
            }
            let (mut valid_refs, mut same_src_rec) = ([false; 7], [false; 7]);
            for r in 0..INTER_REFS_PER_FRAME as usize {
                if let RowPrimOut::RefSt(v, s) = self.row_prim(RowPrim::RefStatus(r)) {
                    valid_refs[r] = v;
                    same_src_rec[r] = s;
                }
            }
            self.block_active = true;
            let has_ur = m.up && mi_col + mi_width < m.tile_col_end;
            let mut neighbor_mvs = [[int_mv { as_int: 0 }; 3]; 7];
            for r in 0..INTER_REFS_PER_FRAME as usize {
                if valid_refs[r] {
                    let mut read_mv = |pos: i32| -> int_mv {
                        assert!(
                            pos >= 0 && (pos as usize) < self.stats_len,
                            "tpl neighbor pos OOB"
                        );
                        match self.row_prim(RowPrim::NeighborMv(pos, r)) {
                            RowPrimOut::Mv(v) => v,
                            _ => unreachable!(),
                        }
                    };
                    if m.up {
                        neighbor_mvs[r][0] = read_mv(core::tpl_ptr_pos(
                            mi_row - mi_height,
                            mi_col,
                            m.ts_stride,
                            m.bml,
                        ));
                    }
                    if m.left {
                        neighbor_mvs[r][1] = read_mv(core::tpl_ptr_pos(
                            mi_row,
                            mi_col - mi_width,
                            m.ts_stride,
                            m.bml,
                        ));
                    }
                    if has_ur {
                        neighbor_mvs[r][2] = read_mv(core::tpl_ptr_pos(
                            mi_row - mi_height,
                            mi_col + mi_width,
                            m.ts_stride,
                            m.bml,
                        ));
                    }
                }
            }
            core::TplBlockCtx {
                up_available: m.up,
                left_available: m.left,
                mi_row_end: m.tile_row_end,
                use_pred_sad: m.use_pred_sad,
                prune_intra_modes: m.prune_intra,
                use_ducky_encode: m.ducky,
                allow_compound_pred: m.allow_comp,
                prev_gop_arf_disp_order: m.prev_arf_disp,
                skip_alike_starting_mv: m.skip_alike,
                prune_starting_mv: m.prune_start,
                valid_refs,
                same_src_rec,
                neighbor_mvs,
                has_up_right: has_ur,
            }
        }

        fn eval_block(&mut self, op: core::TplBlockEval) -> core::TplBlockEvalOut {
            assert!(self.block_active, "tpl eval_block before begin_block");
            match op {
                core::TplBlockEval::IntraCost { mode, use_pred_sad } => {
                    let bw = i32::from(block_size_wide[self.bsize as usize]);
                    let bh = i32::from(block_size_high[self.bsize as usize]);
                    self.call_predict_intra(IntraArgs {
                        pl: 0,
                        bw,
                        bh,
                        tx: self.tx_size,
                        mode,
                        to_pred: true,
                        d_off: 0,
                        d_st: 0,
                    });
                    core::TplBlockEvalOut::Cost(self.eval_satd_or_sad(
                        use_pred_sad != 0,
                        None,
                        self.bw,
                    ))
                }
                core::TplBlockEval::ResetMbmiIntra => {
                    self.row_prim(RowPrim::SetMbmi(MbmiPatch {
                        r0: Some(INTRA_FRAME as MV_REFERENCE_FRAME),
                        r1: Some(NONE_FRAME as MV_REFERENCE_FRAME),
                        comp_idx: Some(1),
                        mv0: None,
                        mv1: None,
                    }));
                    core::TplBlockEvalOut::Unit
                }
                core::TplBlockEval::PruneMvSad { rf_u, mv } => {
                    assert!(rf_u < INTER_REFS_PER_FRAME as usize, "tpl ref_idx OOB");
                    let (r, c) = center_mv_t { mv, sad: 0 }.mv_row_col();
                    let fmv = fullmv_of(&MV { row: r, col: c });
                    match self.row_prim(RowPrim::PruneSad(rf_u, fmv)) {
                        RowPrimOut::Cost(cost) => core::TplBlockEvalOut::Cost(cost),
                        _ => unreachable!(),
                    }
                }
                core::TplBlockEval::MotionEst { rf_u, center_mv } => {
                    assert!(rf_u < INTER_REFS_PER_FRAME as usize, "tpl ref_idx OOB");
                    let (s, m) = self.run_motion_est(rf_u, center_mv);
                    core::TplBlockEvalOut::Me(s, m)
                }
                core::TplBlockEval::InterCost {
                    rf_idx,
                    mv,
                    use_pred_sad,
                } => {
                    assert!(
                        (0..INTER_REFS_PER_FRAME).contains(&rf_idx),
                        "tpl ref_idx OOB"
                    );
                    let rf_u = rf_idx as usize;
                    let RowPrimOut::InterCfg(subpel, st) = self.row_prim(RowPrim::InterCfg(rf_u))
                    else {
                        unreachable!()
                    };
                    let (src_ref, p_st) = if subpel {
                        self.call_build_inter(InterArgs {
                            plane: 0,
                            r0: 0,
                            is_comp: 0,
                            use_rec: false,
                            rf_u,
                            bw: self.bw,
                            bh: self.bh,
                            ss_x: 0,
                            ss_y: 0,
                            d_off: 0,
                            d_st: self.bw,
                            to_pred: true,
                            use_td_sf: true,
                            no_round: false,
                            mv_override: Some(mv),
                        });
                        (None, self.bw)
                    } else {
                        let (mr, mc) = center_mv_t { mv, sad: 0 }.mv_row_col();
                        let off = ((self.mi_row * MI_SIZE + i32::from(mr >> 3)) as isize)
                            .checked_mul(st as isize)
                            .and_then(|v| {
                                v.checked_add((self.mi_col * MI_SIZE + i32::from(mc >> 3)) as isize)
                            })
                            .unwrap_or_else(|| tpl_panic("inter ref offset overflow"));
                        (Some((rf_u, off)), st)
                    };
                    core::TplBlockEvalOut::Cost(self.eval_satd_or_sad(
                        use_pred_sad != 0,
                        src_ref,
                        p_st,
                    ))
                }
                core::TplBlockEval::SetSingleBestMbmi { rf_idx, mv } => {
                    assert!(
                        (0..INTER_REFS_PER_FRAME).contains(&rf_idx),
                        "tpl ref_idx OOB"
                    );
                    self.row_prim(RowPrim::SetMbmi(MbmiPatch {
                        r0: Some((rf_idx + LAST_FRAME) as MV_REFERENCE_FRAME),
                        r1: None,
                        comp_idx: None,
                        mv0: Some(mv),
                        mv1: None,
                    }));
                    core::TplBlockEvalOut::Unit
                }
                core::TplBlockEval::CompoundSearch { rf0, rf1, mv0, mv1 } => {
                    assert!(
                        rf0 < INTER_REFS_PER_FRAME as usize && rf1 < INTER_REFS_PER_FRAME as usize,
                        "tpl comp ref_idx OOB"
                    );
                    let RowPrimOut::CompMvs(tmv) =
                        self.row_prim(RowPrim::CompJointMe(rf0, rf1, mv0, mv1))
                    else {
                        unreachable!()
                    };
                    let rfs = [rf0, rf1];
                    for r0 in 0..2 {
                        self.call_build_inter(InterArgs {
                            plane: 0,
                            r0: r0 as i32,
                            is_comp: 1,
                            use_rec: false,
                            rf_u: rfs[r0],
                            bw: self.bw,
                            bh: self.bh,
                            ss_x: 0,
                            ss_y: 0,
                            d_off: 0,
                            d_st: self.bw,
                            to_pred: true,
                            use_td_sf: true,
                            no_round: true,
                            mv_override: Some(tmv[r0]),
                        });
                    }
                    let cost = self.eval_satd_or_sad(false, None, self.bw);
                    core::TplBlockEvalOut::Comp(cost, tmv)
                }
                core::TplBlockEval::SetCompBestMbmi { r0, r1 } => {
                    assert!(
                        (0..INTER_REFS_PER_FRAME).contains(&r0)
                            && (0..INTER_REFS_PER_FRAME).contains(&r1),
                        "tpl comp ref_idx OOB"
                    );
                    self.row_prim(RowPrim::SetMbmi(MbmiPatch {
                        r0: Some((r0 + LAST_FRAME) as MV_REFERENCE_FRAME),
                        r1: Some((r1 + LAST_FRAME) as MV_REFERENCE_FRAME),
                        comp_idx: None,
                        mv0: None,
                        mv1: None,
                    }));
                    core::TplBlockEvalOut::Unit
                }
                core::TplBlockEval::SetBestMvs(mvs) => {
                    self.row_prim(RowPrim::SetMbmi(MbmiPatch {
                        r0: None,
                        r1: None,
                        comp_idx: None,
                        mv0: Some(mvs[0]),
                        mv1: Some(mvs[1]),
                    }));
                    core::TplBlockEvalOut::Unit
                }
                core::TplBlockEval::PadD203Chroma => {
                    let RowPrimOut::ChromaMeta(np, hbd) = self.row_prim(RowPrim::ChromaMeta) else {
                        unreachable!()
                    };
                    let ss = self.with_x_mut(|x, _| {
                        let p = &x.e_mbd.plane;
                        [
                            (0, 0),
                            (p[1].subsampling_x, p[1].subsampling_y),
                            (p[2].subsampling_x, p[2].subsampling_y),
                        ]
                    });
                    for pl in 1..np.max(1) as usize {
                        let st = self.rec_stride_pool[pl];
                        let off = plane_offset(self.mi_row, self.mi_col, ss[pl].0, ss[pl].1, st);
                        let bh_uv = self.bh >> ss[pl].1;
                        self.row_prim(RowPrim::PadCol(pl, off, st, bh_uv, hbd));
                    }
                    core::TplBlockEvalOut::Unit
                }
            }
        }

        fn eval_rd_plane(
            &mut self,
            ref_spec: core::RdRefSpec,
            best_mode: PREDICTION_MODE,
            do_recon: i32,
            plane: i32,
        ) -> Option<(i32, i64, i64)> {
            assert!(self.block_active, "tpl eval_rd_plane before begin_block");
            assert!((0..MAX_MB_PLANE).contains(&plane), "tpl plane OOB");
            let ref_slots: [(bool, usize); 2] = match ref_spec {
                core::RdRefSpec::Intra => [(false, 0), (false, 0)],
                core::RdRefSpec::SingleSrc(r) => {
                    assert!((0..INTER_REFS_PER_FRAME).contains(&r), "tpl rd ref OOB");
                    [(false, r as usize), (false, 0)]
                }
                core::RdRefSpec::SingleRec(r) => {
                    assert!((0..INTER_REFS_PER_FRAME).contains(&r), "tpl rd ref OOB");
                    [(true, r as usize), (false, 0)]
                }
                core::RdRefSpec::CompSrc(a, b) => {
                    assert!(
                        a < INTER_REFS_PER_FRAME as usize && b < INTER_REFS_PER_FRAME as usize,
                        "tpl rd comp ref OOB"
                    );
                    [(false, a), (false, b)]
                }
                core::RdRefSpec::CompRecSrc(a, b) => {
                    assert!(
                        a < INTER_REFS_PER_FRAME as usize && b < INTER_REFS_PER_FRAME as usize,
                        "tpl rd comp ref OOB"
                    );
                    [(true, a), (false, b)]
                }
                core::RdRefSpec::CompSrcRec(a, b) => {
                    assert!(
                        a < INTER_REFS_PER_FRAME as usize && b < INTER_REFS_PER_FRAME as usize,
                        "tpl rd comp ref OOB"
                    );
                    [(false, a), (true, b)]
                }
                core::RdRefSpec::CompRec(a, b) => {
                    assert!(
                        a < INTER_REFS_PER_FRAME as usize && b < INTER_REFS_PER_FRAME as usize,
                        "tpl rd comp ref OOB"
                    );
                    [(true, a), (true, b)]
                }
            };
            let p_idx = plane as usize;
            let RowPrimOut::RdMeta(y_only, src_st, hbd) =
                self.row_prim(RowPrim::RdPlaneMeta(p_idx))
            else {
                unreachable!()
            };
            let (ss_x, ss_y) = self.with_x_mut(|x, _| {
                (
                    x.e_mbd.plane[p_idx].subsampling_x,
                    x.e_mbd.plane[p_idx].subsampling_y,
                )
            });
            if plane > 0 && y_only {
                return None;
            }
            let dst_st = self.rec_stride_pool[p_idx];
            let (bw_p, bh_p, tx_p, pix_num, shift, d_off, s_off) = core::compute_rd_plane_geom(
                self.tx_size,
                ss_x,
                ss_y,
                self.mi_row,
                self.mi_col,
                dst_st,
                src_st,
            );
            let is_comp = i32::from(u32::from(best_mode) == NEW_NEWMV);
            for r0 in 0..(1 + is_comp) {
                if is_inter_mode(best_mode) == 0 {
                    self.call_predict_intra(IntraArgs {
                        pl: plane,
                        bw: bw_p,
                        bh: bh_p,
                        tx: tx_p,
                        mode: best_mode,
                        to_pred: false,
                        d_off,
                        d_st: dst_st,
                    });
                } else {
                    let (use_rec, rf_u) = ref_slots[r0 as usize];
                    self.call_build_inter(InterArgs {
                        plane,
                        r0,
                        is_comp,
                        use_rec,
                        rf_u,
                        bw: bw_p,
                        bh: bh_p,
                        ss_x,
                        ss_y,
                        d_off,
                        d_st: dst_st,
                        to_pred: false,
                        use_td_sf: false,
                        no_round: true,
                        mv_override: None,
                    });
                }
            }
            c_assert!(
                bh_p >= 4 && bw_p >= 4,
                c"rows >= 4 && cols >= 4",
                c"upstream/aom/av1/encoder/tpl_model.c",
                220,
                c"tpl_subtract_block"
            );
            let RowPrimOut::RdQuant(eob, raw_re, raw_sse) =
                self.row_prim(RowPrim::RdQuantErr(RdQuantArgs {
                    p_idx,
                    tx_p,
                    bw_p,
                    bh_p,
                    d_off,
                    d_st: dst_st,
                    s_off,
                    s_st: src_st,
                    pix_num,
                    hbd,
                }))
            else {
                unreachable!()
            };
            let re = (raw_re >> shift).max(1);
            let sse = (raw_sse >> shift).max(1);
            c_assert!(
                pix_num >= usize::from(eob),
                c"(1 << num_pels_log2_lookup[txsize_to_bsize[tx_size]]) >= eob",
                c"upstream/aom/av1/encoder/tpl_model.c",
                249,
                c"rate_estimator"
            );
            let RowPrimOut::Cost(rate) = self.row_prim(RowPrim::RdRateAndRecon(RdReconArgs {
                tx_p,
                pix_num,
                eob: usize::from(eob),
                do_recon: do_recon != 0,
                p_idx,
                d_off,
                d_st: dst_st,
            })) else {
                unreachable!()
            };
            Some((rate, re, sse))
        }

        fn finish_block(
            &mut self,
            _mi_row: i32,
            _mi_col: i32,
            mi_width: i32,
            mi_height: i32,
            store_idx: i32,
            stats: TplDepStats,
        ) {
            assert!(self.block_active, "tpl finish_block before begin_block");
            assert!(
                mi_width == self.active_mi_width && mi_height == self.active_mi_height,
                "tpl finish_block dims mismatch"
            );
            let s_idx = usize::try_from(store_idx).expect("negative tpl store_idx");
            assert!(s_idx < self.stats_len, "tpl store_idx OOB");
            self.row_prim(RowPrim::FinishBlock(mi_width, mi_height, s_idx, stats));
            self.block_active = false;
        }
    }

    /// Private main-thread setup host for `av1_tpl_setup_stats` and `av1_setup_tpl_buffers`.
    /// Only constructed via `pub(super) unsafe fn new` inside `unsafe` shims.
    pub(super) struct RawTplSetupHost<'a> {
        cpi: *mut AV1_COMP,
        ppi: *mut AV1_PRIMARY,
        _marker: PhantomData<&'a mut ()>,
    }

    struct BindFrameArgs<'a> {
        is_extend: bool,
        gf_index: i32,
        disp_or_la: i32,
        is_overlay: bool,
        proc_cnt: usize,
        fp_copy: &'a EncodeFrameParams,
        ut: FRAME_UPDATE_TYPE,
        is_non_ref: bool,
        rmp: &'a mut [RefFrameMapPair; 8],
    }

    struct DispInitArgs {
        fi: i32,
        gop_len: i32,
        base_q: i32,
        rdm: i32,
        base_rdmult_ducky: Option<i32>,
        use_pred_sad: i32,
        cur_ut: FRAME_UPDATE_TYPE,
        tuning: aom_tune_metric,
        mode: MODE,
        allow_comp: bool,
    }

    enum SetupPrim<'a> {
        ReadTplMeta,
        InitTplStats,
        ConfigBufUpdates(
            FRAME_UPDATE_TYPE,
            FRAME_UPDATE_TYPE,
            bool,
            Option<RefreshFrameInfo>,
        ),
        ComputeVbrQ(f64, f64, aom_bit_depth_t),
        InitRefMap(&'a mut [RefFrameMapPair; 8]),
        BindRefSlot(usize, bool),
        ClearPrevGopArf,
        BindFrameRaw(BindFrameArgs<'a>),
        CommitBindRefMap(i32, [i32; 8]),
        PrepareDispenserFfi(bool, f64),
        DispInitFrame(DispInitArgs),
        DispRunRow(i32, i32, BLOCK_SIZE, TX_SIZE),
        DispRunMt,
        DispExtendBorders(i32),
        SynthMeta(i32),
        SynthRead(i32, i32),
        SynthDims(i32),
        SynthAccum(i32, usize, i64, i64),
        DeallocTmpAndReady(bool),
        FrameImportance(i32),
        SetupBuffersMeta(i32, i32, i32, i32, i32),
        StoreTxfmList(*mut TplTxfmStats),
        AllocFrameBuf(Option<(usize, *mut TplDepStats)>, i32, i32, i32, i32),
        MemErr(bool, &'static ::core::ffi::CStr),
        PickQ(i32, i32, i32),
        RdmultSetup(i32, i32, i32, usize, f64),
        ComputeRdMult(
            i32,
            aom_bit_depth_t,
            FRAME_UPDATE_TYPE,
            i32,
            i32,
            FRAME_TYPE,
            i32,
            aom_tune_metric,
            MODE,
        ),
    }

    enum SetupPrimOut {
        Unit,
        Bool(bool),
        I32(i32),
        F64(f64),
        TplMeta(aom_bit_depth_t, u8, u8),
        BindRaw(bool, i32, i32, i32, [i32; 8]),
        DispInit(bool, u8, i32),
        SynthMeta(i32, u8, [i32; 8]),
        SynthBlock(TplDepStats),
        Dims(i32, i32, i32),
    }

    fn init_dep_frames(
        frames: &mut [TplDepFrame],
        tpl_w: i32,
        tpl_h: i32,
        mi_rows: i32,
        mi_cols: i32,
    ) {
        for tf in frames {
            (
                tf.is_valid,
                tf.width,
                tf.height,
                tf.stride,
                tf.mi_rows,
                tf.mi_cols,
            ) = (0, tpl_w, tpl_h, tpl_w, mi_rows, mi_cols);
        }
    }

    fn build_priority_refs(
        refs: &[*const YV12_BUFFER_CONFIG; 7],
    ) -> [*const YV12_BUFFER_CONFIG; 7] {
        let mut ord = [ptr::null(); 7];
        for i in 0..7 {
            ord[i] = refs[(i32::from(ref_frame_priority_order[i]) - 1) as usize];
        }
        ord
    }

    fn setup_prim(h: &RawTplSetupHost<'_>, act: SetupPrim<'_>) -> SetupPrimOut {
        use SetupPrim::*;
        use SetupPrimOut::*;
        // SAFETY: exclusive main thread with valid `cpi`/`ppi`; raw projections on
        // `tpl_data.tpl_stats_buffer` preserve `tpl_frame` self-pointer provenance.
        unsafe {
            let (cpi, ppi) = (h.cpi, h.ppi);
            let td = &raw mut (*ppi).tpl_data;
            let tf_base = (*td).tpl_frame;
            match act {
                ReadTplMeta => {
                    if (*cpi).common.seq_params.is_null() {
                        tpl_panic("ReadTplMeta null seq_params");
                    }
                    TplMeta(
                        (*(*cpi).common.seq_params).bit_depth,
                        (*td).tpl_bsize_1d,
                        (*td).tpl_stats_block_mis_log2,
                    )
                }
                InitTplStats => {
                    av1_init_tpl_stats(td);
                    Unit
                }
                ConfigBufUpdates(ut, rbs, wr, init) => {
                    let mut rf = init.unwrap_or_else(|| mem::zeroed());
                    av1_configure_buffer_updates(cpi, &raw mut rf, ut, rbs, 0);
                    if wr {
                        (*cpi).refresh_frame = rf;
                    }
                    Unit
                }
                ComputeVbrQ(qv, qr, bd) => {
                    I32(av1_compute_qdelta(&raw mut (*cpi).rc, qv, qv * qr, bd))
                }
                InitRefMap(rmp) => {
                    if tf_base.is_null() {
                        tpl_panic("null tpl_frame");
                    }
                    init_ref_map_pair(cpi, rmp.as_mut_ptr());
                    Unit
                }
                BindRefSlot(i, is_kf) => {
                    let s = tf_base.offset(-(i as isize) - 1);
                    if is_kf {
                        ((*s).gf_picture, (*s).rec_picture, (*s).frame_display_index) =
                            (ptr::null(), ptr::null_mut(), 0);
                        return Bool(false);
                    }
                    let rb = (*cpi).common.ref_frame_map[i];
                    if rb.is_null() {
                        tpl_panic("null ref_frame_map");
                    }
                    let prev = i64::from((*rb).display_order_hint) == (*td).prev_gop_arf_disp_order;
                    ((*s).gf_picture, (*s).rec_picture) = if prev {
                        (
                            &raw const (*td).prev_gop_arf_src,
                            &raw mut (*td).prev_gop_arf_tpl_recon,
                        )
                    } else {
                        (&raw const (*rb).buf, &raw mut (*rb).buf)
                    };
                    (*s).frame_display_index = (*rb).display_order_hint;
                    Bool(prev)
                }
                ClearPrevGopArf => {
                    (*td).prev_gop_arf_disp_order = -1;
                    Unit
                }
                BindFrameRaw(a) => {
                    if tf_base.is_null() || (*ppi).lookahead.is_null() {
                        tpl_panic("BindFrame null ptr");
                    }
                    let buf =
                        av1_lookahead_peek((*ppi).lookahead, a.disp_or_la, (*cpi).compressor_stage);
                    if buf.is_null() {
                        return BindRaw(false, 0, 0, 0, [0; 8]);
                    }
                    let (tf, mut fd) = (
                        tf_base.offset(a.gf_index as isize),
                        FRAME_DIFF { sum: 0, sse: 0 },
                    );
                    let tb = if a.is_extend {
                        ptr::null()
                    } else {
                        av1_tf_info_get_filtered_buf(
                            &raw mut (*ppi).tf_info,
                            a.gf_index,
                            &raw mut fd,
                        )
                    };
                    (*tf).gf_picture = if tb.is_null() {
                        &raw const (*buf).img
                    } else {
                        tb
                    };
                    if a.is_extend || !a.is_overlay {
                        ((*tf).rec_picture, (*tf).tpl_stats_ptr) = (
                            (&raw mut (*td).tpl_rec_pool)
                                .cast::<YV12_BUFFER_CONFIG>()
                                .add(a.proc_cnt),
                            (*td).tpl_stats_pool[a.proc_cnt],
                        );
                    }
                    let tdisp = (a.disp_or_la as u32)
                        .wrapping_add((*cpi).common.current_frame.frame_number);
                    (*tf).frame_display_index = tdisp;
                    let mut rem = [0i32; 8];
                    av1_get_ref_frames(
                        a.rmp.as_mut_ptr(),
                        tdisp as i32,
                        cpi,
                        a.gf_index,
                        0,
                        rem.as_mut_ptr(),
                    );
                    let rmask = if !a.is_extend && a.is_non_ref {
                        0
                    } else {
                        av1_get_refresh_frame_flags(
                            cpi,
                            a.fp_copy,
                            a.ut,
                            a.gf_index,
                            tdisp as i32,
                            a.rmp.as_mut_ptr(),
                        )
                    };
                    BindRaw(true, (*buf).display_idx, tdisp as i32, rmask, rem)
                }
                CommitBindRefMap(gi, rmi) => {
                    (*tf_base.offset(gi as isize)).ref_map_index = rmi;
                    Unit
                }
                PrepareDispenserFfi(is_kf, r0_adj) => {
                    let cm = &raw mut (*cpi).common;
                    if (*cm).fc.is_null() || (*cm).error.is_null() {
                        tpl_panic("PrepareDispenser null fc/error");
                    }
                    av1_init_tpl_stats(td);
                    if !tpl_alloc_temp_buffers(
                        &raw mut (*cpi).td.tpl_tmp_buffers,
                        (*td).tpl_bsize_1d,
                    ) {
                        return Bool(false);
                    }
                    av1_setup_scale_factors_for_frame(
                        &raw mut (*cm).sf_identity,
                        (*cm).width,
                        (*cm).height,
                        (*cm).width,
                        (*cm).height,
                    );
                    if is_kf {
                        av1_init_mv_probs(&mut *(*cm).fc);
                    }
                    av1_fill_mv_costs(
                        &raw mut (*(*cm).fc).nmvc,
                        i32::from((*cm).features.cur_frame_force_integer_mv),
                        i32::from((*cm).features.allow_high_precision_mv),
                        (*cpi).td.mb.mv_costs,
                    );
                    (*td).r0_adjust_factor = r0_adj;
                    Bool(true)
                }
                DispInitFrame(a) => {
                    if tf_base.is_null() {
                        tpl_panic("null tpl_frame");
                    }
                    let (cm, gf, tf) = (
                        &raw mut (*cpi).common,
                        &raw mut (*ppi).gf_group,
                        tf_base.offset(a.fi as isize),
                    );
                    if (*tf).gf_picture.is_null()
                        || (*tf).rec_picture.is_null()
                        || (*cm).seq_params.is_null()
                    {
                        tpl_panic("null ptr");
                    }
                    let (this_f, ctd) = ((*tf).gf_picture, &raw mut (*cpi).td);
                    let (x, xd) = (&raw mut (*ctd).mb, &raw mut (*ctd).mb.e_mbd);
                    let rp = is_frame_eligible_for_ref_pruning(
                        gf,
                        (*cpi).sf.inter_sf.selective_ref_frame,
                        (*cpi).sf.tpl_sf.prune_ref_frames_in_tpl,
                        a.fi,
                    );
                    ((*td).frame_idx, (*td).ref_frame, (*td).src_ref_frame) =
                        (a.fi, [ptr::null(); 7], [ptr::null(); 7]);
                    av1_tile_init(&raw mut (*xd).tile, cm, 0, 0);
                    let (w, h_) = (
                        (*this_f).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                        (*this_f).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                    );
                    av1_setup_scale_factors_for_frame(&raw mut (*td).sf, w, h_, w, h_);
                    (*xd).cur_buf = this_f;
                    let mut rdisp = [0u32; 7];
                    for idx in 0..7 {
                        let rf = tf_base.offset((*tf).ref_map_index[idx] as isize);
                        ((*td).ref_frame[idx], (*td).src_ref_frame[idx], rdisp[idx]) = (
                            (*rf).rec_picture,
                            (*rf).gf_picture,
                            (*rf).frame_display_index,
                        );
                    }
                    let mut ord = build_priority_refs(&(*td).ref_frame);
                    let mut rfl = get_ref_frame_flags(
                        &raw mut (*cpi).sf,
                        is_one_pass_rt_params(cpi),
                        ord.as_mut_ptr(),
                        (*cpi).ext_flags.ref_frame_flags,
                    );
                    enforce_max_ref_frames(
                        cpi,
                        &raw mut rfl,
                        rdisp.as_mut_ptr(),
                        (*tf).frame_display_index,
                    );
                    for idx in 0..7 {
                        let refs = [(idx as i32 + 1) as _, NONE_FRAME as _];
                        if (rfl & (1 << idx)) == 0
                            || (rp != 0
                                && a.fi < a.gop_len
                                && prune_ref_by_selective_ref_frame(
                                    cpi,
                                    ptr::null(),
                                    refs.as_ptr(),
                                    rdisp.as_mut_ptr(),
                                ) != 0)
                        {
                            (*td).ref_frame[idx] = ptr::null();
                        }
                    }
                    let (mut mbmi, mut mp) = (mem::zeroed::<MB_MODE_INFO>(), ptr::null_mut());
                    mp = &raw mut mbmi;
                    ((*xd).mi, (*xd).block_ref_scale_factors) =
                        (&raw mut mp, [&raw const (*td).sf; 2]);
                    av1_set_error_per_bit(&raw mut (*x).errorperbit, a.rdm);
                    av1_set_sad_per_bit(cpi, &raw mut (*x).sadperbit, a.base_q);
                    ((*tf).is_valid, (*cm).quant_params.base_qindex) = (1, a.base_q);
                    av1_frame_init_quantizer(cpi);
                    let bd = get_bit_depth_info(xd).bit_depth as aom_bit_depth_t;
                    (*tf).base_rdmult = a.base_rdmult_ducky.unwrap_or_else(|| {
                        av1_compute_rd_mult_based_on_qindex(
                            bd, a.cur_ut, a.base_q, a.tuning, a.mode,
                        ) / 6
                    });
                    av1_init_tpl_txfm_stats(&raw mut (*ctd).tpl_txfm_stats);
                    if a.allow_comp {
                        (&raw mut (*x).mbmi_ext).write_bytes(0, 1);
                    }
                    let mi_ok = (*xd).mi == &raw mut mp;
                    ((*xd).mi, (*tf).use_pred_sad) = (ptr::null_mut(), a.use_pred_sad);
                    DispInit(mi_ok, (*td).tpl_bsize_1d, (*cm).mi_params.mi_rows)
                }
                DispRunRow(mr, mh, bsize, tx_s) => {
                    let ctd = &raw mut (*cpi).td;
                    av1_set_mv_row_limits(
                        &raw const (*cpi).common.mi_params,
                        &raw mut (*ctd).mb.mv_limits,
                        mr,
                        mh,
                        (*td).border_in_pixels,
                    );
                    av1_mc_flow_dispenser_row(
                        cpi,
                        &raw mut (*ctd).tpl_txfm_stats,
                        &raw mut (*ctd).tpl_tmp_buffers,
                        &raw mut (*ctd).mb,
                        mr,
                        bsize,
                        tx_s,
                    );
                    Unit
                }
                DispRunMt => {
                    av1_mc_flow_dispenser_mt(cpi);
                    Unit
                }
                DispExtendBorders(fi) => {
                    let np = if (*cpi).sf.tpl_sf.use_y_only_rate_distortion != 0 {
                        1
                    } else {
                        av1_num_planes(&raw const (*cpi).common)
                    };
                    aom_extend_frame_borders_c((*tf_base.offset(fi as isize)).rec_picture, np);
                    Unit
                }
                SetupPrim::SynthMeta(fi) => {
                    if tf_base.is_null() {
                        tpl_panic("null tpl_frame");
                    }
                    SetupPrimOut::SynthMeta(
                        (*tf_base).stride,
                        (*td).tpl_stats_block_mis_log2,
                        (*tf_base.offset(fi as isize)).ref_map_index,
                    )
                }
                SynthRead(fi, pos) => {
                    let tf = tf_base.offset(fi as isize);
                    if (*tf).tpl_stats_ptr.is_null()
                        || pos < 0
                        || (pos as usize) >= ((*tf).height * (*tf).stride).max(0) as usize
                    {
                        tpl_panic("SynthRead OOB");
                    }
                    SynthBlock(*(*tf).tpl_stats_ptr.offset(pos as isize))
                }
                SynthDims(rmi) => {
                    let rtf = tf_base.offset(rmi as isize);
                    Dims((*rtf).mi_rows, (*rtf).mi_cols, (*rtf).stride)
                }
                SynthAccum(rmi, idx, dd, dr) => {
                    let rtf = tf_base.offset(rmi as isize);
                    if (*rtf).tpl_stats_ptr.is_null()
                        || idx >= ((*rtf).height * (*rtf).stride).max(0) as usize
                    {
                        tpl_panic("SynthAccum OOB");
                    }
                    let d = (*rtf).tpl_stats_ptr.add(idx);
                    ((*d).mc_dep_dist, (*d).mc_dep_rate) =
                        ((*d).mc_dep_dist + dd, (*d).mc_dep_rate + dr);
                    Unit
                }
                DeallocTmpAndReady(approx) => {
                    tpl_dealloc_temp_buffers(&raw mut (*cpi).td.tpl_tmp_buffers);
                    if !approx {
                        (*td).ready = 1;
                    }
                    Unit
                }
                FrameImportance(idx) => {
                    if tf_base.is_null() {
                        tpl_panic("null tpl_frame");
                    }
                    let tf = tf_base.offset(idx as isize);
                    let len = ((*tf).height * (*tf).stride).max(0) as usize;
                    if len > 0 && (*tf).tpl_stats_ptr.is_null() {
                        tpl_panic("null tpl_stats_ptr");
                    }
                    let s = if len > 0 {
                        slice::from_raw_parts((*tf).tpl_stats_ptr, len)
                    } else {
                        &[]
                    };
                    F64(core::compute_frame_importance(
                        s,
                        (*tf).mi_rows,
                        (*tf).mi_cols,
                        (*tf).stride,
                        (*tf).base_rdmult,
                        (*td).tpl_stats_block_mis_log2,
                    ))
                }
                SetupBuffersMeta(border, tw, th, mrs, mcs) => {
                    (
                        (*td).tpl_stats_block_mis_log2,
                        (*td).tpl_bsize_1d,
                        (*td).border_in_pixels,
                    ) = (2, 16, border);
                    let base = (&raw mut (*td).tpl_stats_buffer).cast::<TplDepFrame>();
                    init_dep_frames(
                        slice::from_raw_parts_mut(
                            base,
                            (MAX_TPL_FRAME_IDX + REF_FRAMES + 1) as usize,
                        ),
                        tw,
                        th,
                        mrs,
                        mcs,
                    );
                    (*td).tpl_frame = base.offset((REF_FRAMES + 1) as isize);
                    I32((*ppi).error.setjmp)
                }
                StoreTxfmList(p) => {
                    (*td).txfm_stats_list = p;
                    Unit
                }
                AllocFrameBuf(rec_slot, w, h_, border, align) => {
                    let dst = if let Some((f, pool)) = rec_slot {
                        (*td).tpl_stats_pool[f] = pool;
                        (&raw mut (*td).tpl_rec_pool)
                            .cast::<YV12_BUFFER_CONFIG>()
                            .add(f)
                    } else {
                        &raw mut (*td).prev_gop_arf_src
                    };
                    let seq = &raw const (*ppi).seq_params;
                    let r = aom_alloc_frame_buffer(
                        dst,
                        w,
                        h_,
                        (*seq).subsampling_x,
                        (*seq).subsampling_y,
                        i32::from((*seq).use_highbitdepth),
                        border,
                        align,
                        false,
                        i32::from((*cpi).sf.tpl_sf.use_y_only_rate_distortion != 0),
                    );
                    if r == 0 && rec_slot.is_none() {
                        (*td).prev_gop_arf_disp_order = -1;
                    }
                    I32(r)
                }
                MemErr(use_ppi, msg) => {
                    aom_internal_error(
                        if use_ppi {
                            &raw mut (*ppi).error
                        } else {
                            (*cpi).common.error
                        },
                        AOM_CODEC_MEM_ERROR,
                        msg.as_ptr(),
                    );
                    Unit
                }
                PickQ(w, h_, gi) => {
                    let (mut b, mut t) = (0, 0);
                    I32(av1_rc_pick_q_and_bounds(
                        cpi, w, h_, gi, &raw mut b, &raw mut t,
                    ))
                }
                RdmultSetup(gi, mr, mc_sr, ol, r0) => {
                    let tf = tf_base.offset(gi as isize);
                    if (*tf).is_valid != 0 {
                        let sl = ((*tf).height * (*tf).stride) as usize;
                        if ol > 0 && sl > 0 {
                            core::compute_tpl_rdmult_scaling_factors(
                                slice::from_raw_parts((*tf).tpl_stats_ptr, sl),
                                mr,
                                mc_sr,
                                (*tf).stride,
                                (*tf).base_rdmult,
                                (*td).tpl_stats_block_mis_log2,
                                r0,
                                slice::from_raw_parts_mut(
                                    (*cpi).tpl_rdmult_scaling_factors.cast(),
                                    ol,
                                ),
                            );
                        }
                    }
                    Unit
                }
                ComputeRdMult(bq, bd, ut, ld, bi, ft, fq, tn, md) => I32(av1_compute_rd_mult(
                    bq,
                    bd,
                    ut,
                    ld,
                    bi,
                    ft,
                    fq,
                    is_stat_consumption_stage(cpi),
                    tn,
                    md,
                )),
            }
        }
    }

    impl<'a> RawTplSetupHost<'a> {
        // SAFETY: caller guarantees `cpi` and `ppi` are valid on the exclusive main thread for `'a`.
        pub(super) unsafe fn new(cpi: *mut AV1_COMP, ppi: *mut AV1_PRIMARY) -> Self {
            Self {
                cpi,
                ppi,
                _marker: PhantomData,
            }
        }

        fn with_cpi_gf_mut<R>(
            &self,
            f: impl FnOnce(&mut AV1_COMP, &mut GF_GROUP, &mut PRIMARY_RATE_CONTROL) -> R,
        ) -> R {
            // SAFETY: exclusive main thread; never borrows `tpl_data` so `tpl_frame` provenance is untouched.
            let (cpi, gf, p_rc) = unsafe {
                (
                    &mut *self.cpi,
                    &mut (*self.ppi).gf_group,
                    &mut (*self.ppi).p_rc,
                )
            };
            f(cpi, gf, p_rc)
        }

        fn setup_prim(&self, act: SetupPrim<'_>) -> SetupPrimOut {
            setup_prim(self, act)
        }

        pub(super) fn rdmult_setup(&self) {
            let (gi, gf_sz, sw, mr, r0) = self.with_cpi_gf_mut(|cpi, gf, _| {
                (
                    i32::from(cpi.gf_frame_index),
                    gf.size,
                    cpi.common.superres_upscaled_width,
                    cpi.common.mi_params.mi_rows,
                    cpi.rd.r0,
                )
            });
            c_assert!(
                !(gf_sz > 0) || gi < gf_sz,
                c"IMPLIES(cpi->ppi->gf_group.size > 0, tpl_idx < cpi->ppi->gf_group.size)",
                c"upstream/aom/av1/encoder/tpl_model.c",
                2277,
                c"av1_tpl_rdmult_setup"
            );
            let (mc_sr, ol) = core::tpl_rdmult_setup_dims(sw, mr);
            self.setup_prim(SetupPrim::RdmultSetup(gi, mr, mc_sr, ol, r0));
        }

        pub(super) fn preload_rc_estimate(&mut self, frame_params: &EncodeFrameParams) {
            let (ducky, start, end, w, h) = self.with_cpi_gf_mut(|cpi, gf, _| {
                if cpi.use_ducky_encode == 0 {
                    cpi.common.current_frame.frame_type = frame_params.frame_type;
                }
                (
                    cpi.use_ducky_encode != 0,
                    i32::from(cpi.gf_frame_index),
                    gf.size,
                    cpi.common.width,
                    cpi.common.height,
                )
            });
            if ducky {
                return;
            }
            for gi in start..end {
                self.with_cpi_gf_mut(|cpi, gf, _| {
                    let u = gi as usize;
                    cpi.common.current_frame.frame_type = gf.frame_type[u];
                    let ut = u32::from(gf.update_type[u]);
                    cpi.common.show_frame = i32::from(ut != ARF_UPDATE && ut != INTNL_ARF_UPDATE);
                });
                let SetupPrimOut::I32(q) = self.setup_prim(SetupPrim::PickQ(w, h, gi)) else {
                    unreachable!()
                };
                self.with_cpi_gf_mut(|_, gf, _| gf.q_val[gi as usize] = q);
            }
        }

        pub(super) fn setup_buffers_safe(
            &mut self,
            mi_rows: i32,
            mi_cols: i32,
            width: i32,
            height: i32,
            byte_alignment: i32,
            lag_in_frames: i32,
        ) {
            let (border, tpl_w, tpl_h) = core::compute_tpl_buffer_dims(mi_rows, mi_cols, 2, 16);
            let SetupPrimOut::I32(setjmp) = self.setup_prim(SetupPrim::SetupBuffersMeta(
                border, tpl_w, tpl_h, mi_rows, mi_cols,
            )) else {
                unreachable!()
            };
            if lag_in_frames <= 1 {
                return;
            }
            c_assert!(
                setjmp != 0,
                c"(&ppi->error)->setjmp",
                c"upstream/aom/av1/encoder/tpl_model.c",
                186,
                c"av1_setup_tpl_buffers"
            );
            let txfm = aom_calloc(
                (2 * 48 + REF_FRAMES + 1) as usize,
                mem::size_of::<TplTxfmStats>(),
            ) as *mut TplTxfmStats;
            self.setup_prim(SetupPrim::StoreTxfmList(txfm));
            if txfm.is_null() {
                self.setup_prim(SetupPrim::MemErr(
                    true,
                    c"Failed to allocate tpl_data->txfm_stats_list",
                ));
            }
            let cnt = (tpl_w * tpl_h) as usize;
            for f in 0..lag_in_frames as usize {
                c_assert!(
                    setjmp != 0,
                    c"(&ppi->error)->setjmp",
                    c"upstream/aom/av1/encoder/tpl_model.c",
                    193,
                    c"av1_setup_tpl_buffers"
                );
                let pool = aom_calloc(cnt, mem::size_of::<TplDepStats>()) as *mut TplDepStats;
                if pool.is_null() {
                    self.setup_prim(SetupPrim::MemErr(
                        true,
                        c"Failed to allocate tpl_data->tpl_stats_pool[frame]",
                    ));
                }
                if !matches!(
                    self.setup_prim(SetupPrim::AllocFrameBuf(
                        Some((f, pool)),
                        width,
                        height,
                        border,
                        byte_alignment,
                    )),
                    SetupPrimOut::I32(0)
                ) {
                    self.setup_prim(SetupPrim::MemErr(true, c"Failed to allocate frame buffer"));
                }
            }
            if !matches!(
                self.setup_prim(SetupPrim::AllocFrameBuf(
                    None,
                    width,
                    height,
                    border,
                    byte_alignment,
                )),
                SetupPrimOut::I32(0)
            ) {
                self.setup_prim(SetupPrim::MemErr(
                    true,
                    c"Failed to allocate prev gop arf buffer",
                ));
            }
        }
    }

    impl core::TplSetupHost for RawTplSetupHost<'_> {
        fn read_cfg(&self) -> core::TplSetupCfg {
            let SetupPrimOut::TplMeta(bit_depth, tpl_bsize_1d, block_mis_log2) =
                self.setup_prim(SetupPrim::ReadTplMeta)
            else {
                unreachable!()
            };
            self.with_cpi_gf_mut(|cpi, gf, p_rc| core::TplSetupCfg {
                gf_frame_index: cpi.gf_frame_index,
                superres_mode: cpi.superres_mode,
                gf_size: gf.size,
                gf_update_type: gf.update_type,
                gf_frame_type: gf.frame_type,
                gf_refbuf_state: gf.refbuf_state,
                gf_cur_frame_idx: gf.cur_frame_idx,
                gf_arf_src_offset: gf.arf_src_offset,
                gf_q_val: gf.q_val,
                gf_layer_depth: gf.layer_depth,
                gf_is_frame_non_ref: gf.is_frame_non_ref,
                gf_max_layer_depth: gf.max_layer_depth,
                gf_max_layer_depth_allowed: gf.max_layer_depth_allowed,
                gf_arf_index: gf.arf_index,
                rc_mode: cpi.oxcf.rc_cfg.mode,
                bit_depth,
                lag_in_frames: cpi.oxcf.gf_cfg.lag_in_frames,
                frames_to_key: cpi.rc.frames_to_key,
                baseline_gf_interval: p_rc.baseline_gf_interval,
                reduce_num_frames: cpi.sf.tpl_sf.reduce_num_frames != 0,
                large_scale: cpi.common.tiles.large_scale,
                mi_rows: cpi.common.mi_params.mi_rows,
                mi_cols: cpi.common.mi_params.mi_cols,
                tpl_bsize_1d,
                block_mis_log2,
            })
        }

        fn setup_op(&mut self, op: core::TplSetupOp<'_>) -> core::TplSetupOut {
            match op {
                core::TplSetupOp::InitTplStats => {
                    self.setup_prim(SetupPrim::InitTplStats);
                    core::TplSetupOut::Unit
                }
                core::TplSetupOp::ConfigureBufUpdates {
                    frame_type,
                    update_type,
                    refbuf_state,
                    write_cpi_refresh,
                } => {
                    self.with_cpi_gf_mut(|cpi, _, _| {
                        cpi.common.current_frame.frame_type = frame_type
                    });
                    self.setup_prim(SetupPrim::ConfigBufUpdates(
                        update_type,
                        refbuf_state,
                        write_cpi_refresh,
                        None,
                    ));
                    core::TplSetupOut::Unit
                }
                core::TplSetupOp::ComputeVbrPframeQ {
                    q_val,
                    qstep_ratio,
                    bit_depth,
                } => match self.setup_prim(SetupPrim::ComputeVbrQ(q_val, qstep_ratio, bit_depth)) {
                    SetupPrimOut::I32(v) => core::TplSetupOut::I32(v),
                    _ => unreachable!(),
                },
                core::TplSetupOp::InitRefSlots {
                    frame_type,
                    ref_map_pairs,
                } => {
                    self.setup_prim(SetupPrim::InitRefMap(ref_map_pairs));
                    let is_kf = u32::from(frame_type) == KEY_FRAME;
                    let mut has_prev = false;
                    for i in 0..REF_FRAMES as usize {
                        if matches!(
                            self.setup_prim(SetupPrim::BindRefSlot(i, is_kf)),
                            SetupPrimOut::Bool(true)
                        ) {
                            has_prev = true;
                        }
                    }
                    if !is_kf && !has_prev {
                        self.setup_prim(SetupPrim::ClearPrevGopArf);
                    }
                    core::TplSetupOut::Unit
                }
                core::TplSetupOp::BindGopFrame {
                    gf_index,
                    lookahead_index,
                    is_overlay,
                    process_frame_count,
                    fp_copy,
                    frame_update_type,
                    is_non_ref,
                    layer_depth,
                    max_layer_depth,
                    ref_map_pairs,
                    ref_picture_map,
                } => {
                    assert!(
                        (0..MAX_TPL_FRAME_IDX).contains(&gf_index)
                            && (is_overlay || process_frame_count < MAX_LAG_BUFFERS as usize),
                        "tpl BindFrame index OOB"
                    );
                    let SetupPrimOut::BindRaw(found, disp_idx, true_disp, rmask, remapped) = self
                        .setup_prim(SetupPrim::BindFrameRaw(BindFrameArgs {
                            is_extend: false,
                            gf_index,
                            disp_or_la: lookahead_index,
                            is_overlay,
                            proc_cnt: process_frame_count,
                            fp_copy,
                            ut: frame_update_type,
                            is_non_ref,
                            rmp: ref_map_pairs,
                        }))
                    else {
                        unreachable!()
                    };
                    if !found {
                        return core::TplSetupOut::Bool(false);
                    }
                    let show_cnt =
                        self.with_cpi_gf_mut(|cpi, _, _| cpi.frame_index_set.show_frame_count);
                    c_assert!(
                        disp_idx == show_cnt + lookahead_index,
                        c"buf->display_idx == cpi->frame_index_set.show_frame_count + lookahead_index",
                        c"upstream/aom/av1/encoder/tpl_model.c",
                        1761,
                        c"init_gop_frames_for_tpl"
                    );
                    let mut rmi = [0i32; 8];
                    core::update_ref_map_after_bind(
                        av1_get_refresh_ref_frame_map(rmask),
                        rmask,
                        gf_index,
                        true_disp,
                        layer_depth,
                        max_layer_depth,
                        &remapped,
                        ref_map_pairs,
                        ref_picture_map,
                        &mut rmi,
                        false,
                    );
                    self.setup_prim(SetupPrim::CommitBindRefMap(gf_index, rmi));
                    core::TplSetupOut::Bool(true)
                }
                core::TplSetupOp::BindExtendFrame {
                    gf_index,
                    frame_display_index,
                    process_frame_count,
                    leaf_frame_qindex,
                    fp_copy,
                    layer_depth,
                    max_layer_depth,
                    ref_map_pairs,
                    ref_picture_map,
                } => {
                    assert!(
                        (0..MAX_TPL_FRAME_IDX).contains(&gf_index)
                            && process_frame_count < MAX_LAG_BUFFERS as usize,
                        "tpl BindFrame index OOB"
                    );
                    let SetupPrimOut::BindRaw(found, _, true_disp, rmask, remapped) = self
                        .setup_prim(SetupPrim::BindFrameRaw(BindFrameArgs {
                            is_extend: true,
                            gf_index,
                            disp_or_la: frame_display_index,
                            is_overlay: false,
                            proc_cnt: process_frame_count,
                            fp_copy,
                            ut: LF_UPDATE as FRAME_UPDATE_TYPE,
                            is_non_ref: false,
                            rmp: ref_map_pairs,
                        }))
                    else {
                        unreachable!()
                    };
                    if !found {
                        return core::TplSetupOut::Bool(false);
                    }
                    self.with_cpi_gf_mut(|_, gf, _| {
                        gf.update_type[gf_index as usize] = LF_UPDATE as FRAME_UPDATE_TYPE;
                        gf.q_val[gf_index as usize] = leaf_frame_qindex;
                    });
                    let mut rmi = [0i32; 8];
                    core::update_ref_map_after_bind(
                        av1_get_refresh_ref_frame_map(rmask),
                        rmask,
                        gf_index,
                        true_disp,
                        layer_depth,
                        max_layer_depth,
                        &remapped,
                        ref_map_pairs,
                        ref_picture_map,
                        &mut rmi,
                        true,
                    );
                    self.setup_prim(SetupPrim::CommitBindRefMap(gf_index, rmi));
                    core::TplSetupOut::Bool(true)
                }
                core::TplSetupOp::PrepareDispenser {
                    pframe_qindex,
                    frame_type,
                    r0_adjust_factor,
                } => {
                    self.with_cpi_gf_mut(|cpi, _, p_rc| {
                        p_rc.base_layer_qp = pframe_qindex;
                        cpi.mt_info.tpl_row_mt.sync_read_ptr = Some(av1_tpl_row_mt_sync_read_dummy);
                        cpi.mt_info.tpl_row_mt.sync_write_ptr =
                            Some(av1_tpl_row_mt_sync_write_dummy);
                    });
                    if !matches!(
                        self.setup_prim(SetupPrim::PrepareDispenserFfi(
                            u32::from(frame_type) == KEY_FRAME,
                            r0_adjust_factor,
                        )),
                        SetupPrimOut::Bool(true)
                    ) {
                        self.setup_prim(SetupPrim::MemErr(false, c"Error allocating tpl data"));
                    }
                    core::TplSetupOut::Unit
                }
                core::TplSetupOp::RunFrameDispenser {
                    frame_idx,
                    gop_length,
                    pframe_qindex,
                } => {
                    assert!(
                        (0..MAX_TPL_FRAME_IDX).contains(&frame_idx),
                        "tpl RunFrameDispenser frame index OOB"
                    );
                    let SetupPrimOut::TplMeta(bd, _, _) = self.setup_prim(SetupPrim::ReadTplMeta)
                    else {
                        unreachable!()
                    };
                    let (base_q, ut, ld, bi, ft, fq, tn, md, bd_ducky, use_pred_sad, allow_comp) =
                        self.with_cpi_gf_mut(|cpi, gf, p_rc| {
                            let (fi, cur_gi) =
                                (frame_idx as usize, usize::from(cpi.gf_frame_index));
                            let base_q = if cpi.use_ducky_encode != 0 {
                                gf.q_val[fi]
                            } else {
                                pframe_qindex
                            };
                            let ld_th = if cpi.sf.tpl_sf.use_sad_for_mode_decision == 1 {
                                5
                            } else {
                                0
                            };
                            let use_pred_sad = i32::from(
                                cpi.sf.tpl_sf.use_sad_for_mode_decision != 0
                                    && u32::from(gf.update_type[cur_gi]) != KF_UPDATE
                                    && gf.layer_depth[fi] >= ld_th,
                            );
                            (
                                base_q,
                                gf.update_type[cur_gi],
                                gf.layer_depth[cur_gi].min(6),
                                (p_rc.gfu_boost / 100).min(15),
                                cpi.common.current_frame.frame_type,
                                cpi.oxcf.q_cfg.use_fixed_qp_offsets,
                                cpi.oxcf.tune_cfg.tuning,
                                cpi.oxcf.mode,
                                (cpi.use_ducky_encode != 0).then(|| gf.rdmult_val[fi]),
                                use_pred_sad,
                                cpi.sf.tpl_sf.allow_compound_pred != 0,
                            )
                        });
                    let SetupPrimOut::I32(raw_rdm) = self.setup_prim(SetupPrim::ComputeRdMult(
                        base_q, bd, ut, ld, bi, ft, fq, tn, md,
                    )) else {
                        unreachable!()
                    };
                    let disp_args = DispInitArgs {
                        fi: frame_idx,
                        gop_len: gop_length,
                        base_q,
                        rdm: raw_rdm.max(1),
                        base_rdmult_ducky: bd_ducky,
                        use_pred_sad,
                        cur_ut: ut,
                        tuning: tn,
                        mode: md,
                        allow_comp,
                    };
                    let SetupPrimOut::DispInit(mi_ok, bsize_1d, mrs) =
                        self.setup_prim(SetupPrim::DispInitFrame(disp_args))
                    else {
                        unreachable!()
                    };
                    c_assert!(
                        mi_ok,
                        c"xd->mi == &mbmi_ptr",
                        c"upstream/aom/av1/encoder/tpl_model.c",
                        1478,
                        c"init_mc_flow_dispenser"
                    );
                    let multi = self.with_cpi_gf_mut(|cpi, _, _| {
                        let m = cpi.mt_info.num_workers > 1;
                        if m {
                            cpi.mt_info.tpl_row_mt.sync_read_ptr = Some(av1_tpl_row_mt_sync_read);
                            cpi.mt_info.tpl_row_mt.sync_write_ptr = Some(av1_tpl_row_mt_sync_write);
                        }
                        m
                    });
                    if multi {
                        self.setup_prim(SetupPrim::DispRunMt);
                    } else {
                        let bsize = convert_length_to_bsize(i32::from(bsize_1d));
                        let (tx_s, mh) = (
                            core::tx_size_for_bsize(bsize),
                            i32::from(mi_size_high[bsize as usize]),
                        );
                        let mut mr = 0i32;
                        while mr < mrs {
                            self.with_cpi_gf_mut(|cpi, _, _| {
                                let xd = &mut cpi.td.mb.e_mbd;
                                (xd.mb_to_top_edge, xd.mb_to_bottom_edge) =
                                    (-(mr * 32), (mrs - mh - mr) * 32);
                            });
                            self.setup_prim(SetupPrim::DispRunRow(mr, mh, bsize, tx_s));
                            mr += mh;
                        }
                    }
                    self.setup_prim(SetupPrim::DispExtendBorders(frame_idx));
                    core::TplSetupOut::Unit
                }
                core::TplSetupOp::SynthesizeFrame {
                    frame_idx,
                    bsize,
                    mi_rows,
                    mi_cols,
                } => {
                    assert!(
                        (-(REF_FRAMES as i32) - 1..MAX_TPL_FRAME_IDX).contains(&frame_idx),
                        "tpl SynthMeta frame index OOB"
                    );
                    let SetupPrimOut::SynthMeta(base_stride, bml, rmap) =
                        self.setup_prim(SetupPrim::SynthMeta(frame_idx))
                    else {
                        unreachable!()
                    };
                    core::synthesize_frame_blocks(
                        mi_rows,
                        mi_cols,
                        bsize,
                        base_stride,
                        bml,
                        &rmap,
                        |pos| {
                            let SetupPrimOut::SynthBlock(s) =
                                self.setup_prim(SetupPrim::SynthRead(frame_idx, pos))
                            else {
                                unreachable!()
                            };
                            let mv_of_ref = |r: i8| {
                                if r >= 0 {
                                    let (rr, cc) = center_mv_t {
                                        mv: s.mv[r as usize],
                                        sad: 0,
                                    }
                                    .mv_row_col();
                                    fullmv_of(&MV { row: rr, col: cc })
                                } else {
                                    FULLPEL_MV { row: 0, col: 0 }
                                }
                            };
                            (
                                s,
                                [
                                    mv_of_ref(s.ref_frame_index[0]),
                                    mv_of_ref(s.ref_frame_index[1]),
                                ],
                            )
                        },
                        |rmi| {
                            assert!(
                                (-(REF_FRAMES as i32) - 1..MAX_TPL_FRAME_IDX).contains(&rmi),
                                "tpl SynthDims frame index OOB"
                            );
                            match self.setup_prim(SetupPrim::SynthDims(rmi)) {
                                SetupPrimOut::Dims(r, c, s) => (r, c, s),
                                _ => unreachable!(),
                            }
                        },
                        |rmi, idx, dd, dr| {
                            assert!(
                                (-(REF_FRAMES as i32) - 1..MAX_TPL_FRAME_IDX).contains(&rmi),
                                "tpl SynthAccum frame index OOB"
                            );
                            self.setup_prim(SetupPrim::SynthAccum(rmi, idx, dd, dr));
                        },
                    );
                    core::TplSetupOut::Unit
                }
                core::TplSetupOp::FinishAndRestore {
                    cur_ut,
                    frame_params,
                    approx_gop_eval,
                } => {
                    self.setup_prim(SetupPrim::ConfigBufUpdates(
                        cur_ut,
                        cur_ut,
                        false,
                        Some(frame_params.refresh_frame),
                    ));
                    self.with_cpi_gf_mut(|cpi, _, _| {
                        cpi.common.current_frame.frame_type = frame_params.frame_type;
                        cpi.common.show_frame = frame_params.show_frame;
                    });
                    self.setup_prim(SetupPrim::DeallocTmpAndReady(approx_gop_eval));
                    core::TplSetupOut::Unit
                }
                core::TplSetupOp::FrameImportance(idx) => {
                    assert!(
                        (0..MAX_TPL_FRAME_IDX).contains(&idx),
                        "tpl FrameImportance index OOB"
                    );
                    match self.setup_prim(SetupPrim::FrameImportance(idx)) {
                        SetupPrimOut::F64(v) => core::TplSetupOut::F64(v),
                        _ => unreachable!(),
                    }
                }
            }
        }
    }
    pub(super) fn qstep_ratio_from_frame(tf: &TplDepFrame, s: &[TplDepStats], bml: u8) -> f64 {
        (1.0 / core::compute_frame_importance(
            s,
            tf.mi_rows,
            tf.mi_cols,
            tf.stride,
            tf.base_rdmult,
            bml,
        ))
        .sqrt()
    }

    pub(super) fn mv_entropy_from_frame(tf: &TplDepFrame, s: &[TplDepStats], rs: u8) -> f64 {
        core::tpl_compute_frame_mv_entropy_core(s, tf.mi_rows, tf.mi_cols, tf.stride, rs, |x| {
            let (row, col) = center_mv_t {
                mv: x.mv[x.ref_frame_index[0] as usize],
                sad: 0,
            }
            .mv_row_col();
            MV { row, col }
        })
    }
}

use raw_host::{RawTplRowHost, RawTplSetupHost};

// SAFETY: caller guarantees `tpl_tmp_buffers` is valid and its pointers were
// allocated by `tpl_alloc_temp_buffers` or are null.
#[inline]
pub(crate) unsafe extern "C-unwind" fn tpl_dealloc_temp_buffers(b: *mut TplBuffers) {
    let t = &*b;
    for p in [
        t.predictor8.cast(),
        t.src_diff.cast(),
        t.coeff.cast(),
        t.qcoeff.cast(),
        t.dqcoeff.cast(),
    ] {
        aom_free(p);
    }
    b.write_bytes(0, 1);
}

// SAFETY: caller guarantees `tpl_tmp_buffers` is writable. Clears pointers
// before allocating so `tpl_dealloc_temp_buffers` on OOM never frees stale handles.
#[inline]
pub(crate) unsafe extern "C-unwind" fn tpl_alloc_temp_buffers(b: *mut TplBuffers, sz: u8) -> bool {
    let ok = core::alloc_tpl_buffers_safe(&mut *b, sz);
    if !ok {
        tpl_dealloc_temp_buffers(b);
    }
    ok
}

// SAFETY: caller guarantees `tpl_txfm_stats` is valid for writes (it may be uninitialized).
pub unsafe extern "C-unwind" fn av1_init_tpl_txfm_stats(tpl_txfm_stats: *mut TplTxfmStats) {
    tpl_txfm_stats.write(core::zero_tpl_txfm_stats());
}

// SAFETY: caller guarantees `ppi` and `mi_params` are valid on the main thread
// with an active `ppi->error.setjmp` handler.
pub unsafe extern "C-unwind" fn av1_setup_tpl_buffers(
    ppi: *mut AV1_PRIMARY,
    mp: *mut CommonModeInfoParams,
    w: i32,
    h: i32,
    align: i32,
    lag: i32,
) {
    RawTplSetupHost::new((*ppi).cpi, ppi).setup_buffers_safe(
        (*mp).mi_rows,
        (*mp).mi_cols,
        w,
        h,
        align,
        lag,
    );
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

// SAFETY: may run concurrently across TPL row-MT workers for distinct `mi_row`
// values. Uses raw pointers into shared `cpi`, `cm`, `tpl_data`, `tpl_frame`,
// and `tpl_row_mt`; writes strictly the `(mi_row, mi_col)` cell in `(*tpl_frame).tpl_stats_ptr`.
pub unsafe extern "C-unwind" fn av1_mc_flow_dispenser_row(
    cpi: *mut AV1_COMP,
    _ts: *mut TplTxfmStats,
    tmp: *mut TplBuffers,
    x: *mut MACROBLOCK,
    mi_row: i32,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
) {
    let (mut host, cfg) = RawTplRowHost::new(cpi, x, tmp, mi_row, bsize, tx_size);
    core::mc_flow_dispenser_row_core(&mut host, &cfg, mi_row, bsize, tx_size);
}

// SAFETY: caller guarantees `tpl_data` is valid on the main thread. Uses raw
// field projections on `tpl_stats_buffer` so `tpl_frame` self-pointer stays valid.
pub unsafe extern "C-unwind" fn av1_init_tpl_stats(td: *mut TplParams) {
    (
        (*td).ready,
        (*td).tpl_stats_block_mis_log2,
        (*td).tpl_bsize_1d,
    ) = (0, 2, 16);
    let base = (&raw mut (*td).tpl_stats_buffer).cast::<TplDepFrame>();
    for f in 0..(MAX_TPL_FRAME_IDX + REF_FRAMES + 1) as isize {
        (*base.offset(f)).is_valid = 0;
    }
    for f in 0..MAX_LAG_BUFFERS as usize {
        let p = (*td).tpl_stats_pool[f];
        if !p.is_null() {
            p.write_bytes(0, ((*base.add(f)).height * (*base.add(f)).width) as usize);
        }
    }
}

// SAFETY: caller guarantees `tpl_data` is initialized (if `ready != 0`, `tpl_frame` covers `0..MAX_TPL_FRAME_IDX`).
pub unsafe extern "C-unwind" fn av1_tpl_stats_ready(td: *const TplParams, gi: i32) -> i32 {
    if (*td).ready == 0 || gi >= MAX_TPL_FRAME_IDX {
        0
    } else {
        i32::from((*(*td).tpl_frame.offset(gi as isize)).is_valid)
    }
}

// SAFETY: caller guarantees `cpi` and `frame_params` are valid on the main thread.
pub unsafe extern "C-unwind" fn av1_tpl_preload_rc_estimate(
    cpi: *mut AV1_COMP,
    fp: *const EncodeFrameParams,
) {
    RawTplSetupHost::new(cpi, (*cpi).ppi).preload_rc_estimate(&*fp);
}

// SAFETY: caller guarantees `cpi` and `frame_params` are valid on the main thread with `gf_frame_index == 0`.
pub unsafe extern "C-unwind" fn av1_tpl_setup_stats(
    cpi: *mut AV1_COMP,
    gop_eval: i32,
    fp: *const EncodeFrameParams,
) -> i32 {
    core::tpl_setup_stats_core(&mut RawTplSetupHost::new(cpi, (*cpi).ppi), gop_eval, &*fp)
}

// SAFETY: caller guarantees `cpi` is valid on the main thread with allocated `tpl_rdmult_scaling_factors`.
pub unsafe extern "C-unwind" fn av1_tpl_rdmult_setup(cpi: *mut AV1_COMP) {
    RawTplSetupHost::new(cpi, (*cpi).ppi).rdmult_setup();
}

// SAFETY: may be called concurrently from parallel tile/row-MT superblock workers.
// Reads `cpi`, `cm`, and `gf` strictly via disjoint raw leaf projections (never whole-struct `&*cm`
// or `&*gf`) and slices ONLY the per-row segments `[row * num_cols + col_start .. row * num_cols + col_end]`
// owned by `(mi_row, mi_col, sb_size)` so concurrent workers never create overlapping `&mut` slices.
pub unsafe extern "C-unwind" fn av1_tpl_rdmult_setup_sb(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    sb_size: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) {
    RawTplRowHost::new(cpi, x, ptr::null_mut(), mi_row, sb_size, TX_4X4 as TX_SIZE)
        .0
        .run_rdmult_setup_sb(sb_size, mi_row, mi_col);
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
pub unsafe extern "C-unwind" fn av1_tpl_get_qstep_ratio(td: *const TplParams, gi: i32) -> f64 {
    if av1_tpl_stats_ready(td, gi) == 0 {
        return 1.0;
    }
    let tf = &*(*td).tpl_frame.offset(gi as isize);
    let len = (tf.height * tf.stride) as usize;
    let s = if len > 0 {
        ::core::slice::from_raw_parts(tf.tpl_stats_ptr, len)
    } else {
        &[]
    };
    raw_host::qstep_ratio_from_frame(tf, s, (*td).tpl_stats_block_mis_log2)
}

// SAFETY: calls safe `av1_dc_quant_QTX` for valid quantizer indices `0..=MAXQ`.
pub unsafe extern "C-unwind" fn av1_get_q_index_from_qstep_ratio(
    leaf_qindex: i32,
    qstep_ratio: f64,
    bit_depth: aom_bit_depth_t,
) -> i32 {
    core::get_q_index_from_qstep_ratio_safe(leaf_qindex, qstep_ratio, bit_depth)
}

// SAFETY: caller guarantees `tpl_data` is initialized.
pub unsafe extern "C-unwind" fn av1_tpl_get_q_index(
    td: *const TplParams,
    gi: i32,
    lq: i32,
    bd: aom_bit_depth_t,
) -> i32 {
    core::get_q_index_from_qstep_ratio_safe(lq, av1_tpl_get_qstep_ratio(td, gi), bd)
}

// SAFETY: caller guarantees `tpl_frame` has a valid `tpl_stats_ptr` covering `(row, col)` and neighbors.
pub unsafe extern "C-unwind" fn av1_compute_mv_difference(
    tf: *const TplDepFrame,
    row: i32,
    col: i32,
    step: i32,
    st: i32,
    rs: i32,
) -> int_mv {
    let base = (*tf).tpl_stats_ptr;
    let rd = |r, c| {
        let s = &*base.offset(core::tpl_ptr_pos(r, c, st, rs as u8) as isize);
        s.mv[s.ref_frame_index[0] as usize].as_mv
    };
    let up = (row - step >= 0).then(|| rd(row - step, col));
    let left = (col - step >= 0).then(|| rd(row, col - step));
    int_mv {
        as_mv: core::compute_mv_diff_from_values(rd(row, col), up, left),
    }
}

// SAFETY: caller guarantees `tpl_frame` is initialized and `tpl_stats_ptr` covers `(0..mi_rows, 0..mi_cols)` at `stride`.
pub unsafe extern "C-unwind" fn av1_tpl_compute_frame_mv_entropy(
    tf: *const TplDepFrame,
    rs: u8,
) -> f64 {
    let tf = &*tf;
    if tf.is_valid == 0 {
        return 0.0;
    }
    let len = (tf.height * tf.stride) as usize;
    let s = if len > 0 {
        ::core::slice::from_raw_parts(tf.tpl_stats_ptr, len)
    } else {
        &[]
    };
    raw_host::mv_entropy_from_frame(tf, s, rs)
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

    #[test]
    fn raw_tpl_host_bounds_and_concurrent_sb_rdmult_are_sound() {
        use super::core::TplRowHost;

        struct SyncPtr<T>(*mut T);
        unsafe impl<T> Send for SyncPtr<T> {}
        unsafe impl<T> Sync for SyncPtr<T> {}

        let ppi =
            Box::into_raw(Box::new(MaybeUninit::<AV1_PRIMARY>::zeroed())).cast::<AV1_PRIMARY>();
        let cpi = Box::into_raw(Box::new(MaybeUninit::<AV1_COMP>::zeroed())).cast::<AV1_COMP>();
        let mut x0 = Box::new(unsafe { MaybeUninit::<MACROBLOCK>::zeroed().assume_init() });
        let mut x1 = Box::new(unsafe { MaybeUninit::<MACROBLOCK>::zeroed().assume_init() });
        let mut tmp_bufs = unsafe { MaybeUninit::<TplBuffers>::zeroed().assume_init() };
        let mut src_factors = vec![1.25_f64; 8 * 8];
        let mut dst_factors = vec![0.0_f64; 8 * 8];
        // SAFETY: `ppi`, `cpi`, `x0`, `x1`, and scaling factor buffers are exclusively owned here.
        unsafe {
            (*ppi).seq_params.bit_depth = AOM_BITS_8;
            (*ppi).tpl_data.tpl_frame = (&raw mut (*ppi).tpl_data.tpl_stats_buffer)
                .cast::<TplDepFrame>()
                .offset((REF_FRAMES + 1) as isize);
            (*(*ppi).tpl_data.tpl_frame).is_valid = 1;
            (*(*ppi).tpl_data.tpl_frame).height = 2;
            (*(*ppi).tpl_data.tpl_frame).stride = 2;
            (*ppi).gf_group.size = 1;
            (*ppi).gf_group.update_type[0] = KF_UPDATE as FRAME_UPDATE_TYPE;
            (*ppi).tpl_sb_rdmult_scaling_factors = dst_factors.as_mut_ptr();
            (*cpi).ppi = ppi;
            (*cpi).common.seq_params = &raw mut (*ppi).seq_params;
            (*cpi).common.superres_scale_denominator = 8;
            (*cpi).common.superres_upscaled_width = 128;
            (*cpi).common.mi_params.mi_rows = 32;
            (*cpi).common.mi_params.mi_cols = 32;
            (*cpi).common.quant_params.base_qindex = 100;
            (*cpi).oxcf.q_cfg.aq_mode = NO_AQ as AQ_MODE;
            (*cpi).tpl_rdmult_scaling_factors = src_factors.as_mut_ptr();

            // Bounds & state checks on `RawTplRowHost`:
            // 1. Operations before `begin_block` panic cleanly (ResetMbmiIntra, PruneMvSad, finish_block).
            let (mut host, _) = raw_host::RawTplRowHost::new(
                cpi,
                &raw mut *x0,
                &raw mut tmp_bufs,
                0,
                BLOCK_16X16,
                TX_16X16 as TX_SIZE,
            );
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.eval_block(core::TplBlockEval::ResetMbmiIntra);
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.finish_block(0, 0, 4, 4, 0, core::zero_tpl_dep_stats());
            }))
            .is_err());
            // 2. OOB coordinates in `begin_block` panic cleanly.
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.begin_block(-1, 0, 4, 4, BLOCK_16X16, TX_16X16 as TX_SIZE, 0);
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.begin_block(0, 32, 4, 4, BLOCK_16X16, TX_16X16 as TX_SIZE, 0);
            }))
            .is_err());
            // 3. OOB ref index, plane, store_idx, and null ref pointer in `PruneMvSad`.
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.eval_block(core::TplBlockEval::PruneMvSad {
                    rf_u: INTER_REFS_PER_FRAME as usize,
                    mv: int_mv { as_int: 0 },
                });
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.eval_rd_plane(core::RdRefSpec::Intra, DC_PRED as PREDICTION_MODE, 0, 3);
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.finish_block(0, 0, 4, 4, 4, core::zero_tpl_dep_stats());
            }))
            .is_err());

            // 4. `RawTplSetupHost` rejects OOB frame indices in `setup_op`.
            use super::core::TplSetupHost;
            let mut setup_host = raw_host::RawTplSetupHost::new(cpi, ppi);
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                setup_host.setup_op(core::TplSetupOp::FrameImportance(MAX_TPL_FRAME_IDX));
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                setup_host.setup_op(core::TplSetupOp::SynthesizeFrame {
                    frame_idx: MAX_TPL_FRAME_IDX,
                    bsize: BLOCK_16X16,
                    mi_rows: 4,
                    mi_cols: 4,
                });
            }))
            .is_err());

            // Concurrent `av1_tpl_rdmult_setup_sb` across 2 superblock workers on disjoint SBs.
            let cpi_s = SyncPtr(cpi);
            let x0_s = SyncPtr(&raw mut *x0);
            let x1_s = SyncPtr(&raw mut *x1);
            std::thread::scope(|s| {
                let c = &cpi_s;
                let a = &x0_s;
                let b = &x1_s;
                s.spawn(move || av1_tpl_rdmult_setup_sb(c.0, a.0, BLOCK_64X64, 0, 0));
                s.spawn(move || av1_tpl_rdmult_setup_sb(c.0, b.0, BLOCK_64X64, 0, 16));
            });
            assert!(dst_factors[0] > 0.0 && dst_factors[4] > 0.0);

            drop(Box::from_raw(cpi.cast::<MaybeUninit<AV1_COMP>>()));
            drop(Box::from_raw(ppi.cast::<MaybeUninit<AV1_PRIMARY>>()));
        }
    }

    #[test]
    fn raw_tpl_host_centralized_rule_a_guards_miri_safe() {
        use super::core::{TplRowHost, TplSetupHost};

        let ppi =
            Box::into_raw(Box::new(MaybeUninit::<AV1_PRIMARY>::zeroed())).cast::<AV1_PRIMARY>();
        let cpi = Box::into_raw(Box::new(MaybeUninit::<AV1_COMP>::zeroed())).cast::<AV1_COMP>();
        let mut x0 = Box::new(unsafe { MaybeUninit::<MACROBLOCK>::zeroed().assume_init() });
        let mut tmp_bufs = unsafe { MaybeUninit::<TplBuffers>::zeroed().assume_init() };
        let mut pred_buf = [0u8; 16 * 16];
        let mut y_buf = [0u8; 32 * 32];
        let mut u_buf = [0u8; 16 * 16];
        let mut v_buf = [0u8; 16 * 16];
        let mut yv = unsafe { MaybeUninit::<YV12_BUFFER_CONFIG>::zeroed().assume_init() };
        let mut mbmi = unsafe { MaybeUninit::<MB_MODE_INFO>::zeroed().assume_init() };
        let mut mbmi_ptr: *mut MB_MODE_INFO = &raw mut mbmi;
        let mut mi_grid = [&raw mut mbmi; 16];
        let mut tx_type_map = [0u8; 16];
        let mut ext_frame =
            unsafe { MaybeUninit::<MB_MODE_INFO_EXT_FRAME>::zeroed().assume_init() };
        let mut stats_arr = [core::zero_tpl_dep_stats(); 4];
        // SAFETY: all structs/buffers are exclusively owned by this test.
        unsafe {
            yv.c2rust_unnamed.c2rust_unnamed.y_width = 16;
            yv.c2rust_unnamed_0.c2rust_unnamed.y_height = 16;
            yv.c2rust_unnamed_3.c2rust_unnamed.y_stride = 32;
            yv.c2rust_unnamed_3.c2rust_unnamed.uv_stride = 16;
            yv.c2rust_unnamed_4.c2rust_unnamed.y_buffer = y_buf.as_mut_ptr();
            yv.c2rust_unnamed_4.c2rust_unnamed.u_buffer = u_buf.as_mut_ptr();
            yv.c2rust_unnamed_4.c2rust_unnamed.v_buffer = v_buf.as_mut_ptr();
            let yv_ptr = &raw mut yv;
            (*ppi).seq_params.bit_depth = AOM_BITS_8;
            (*ppi).tpl_data.tpl_frame = (&raw mut (*ppi).tpl_data.tpl_stats_buffer)
                .cast::<TplDepFrame>()
                .offset((REF_FRAMES + 1) as isize);
            (*(*ppi).tpl_data.tpl_frame).is_valid = 1;
            (*(*ppi).tpl_data.tpl_frame).height = 2;
            (*(*ppi).tpl_data.tpl_frame).stride = 2;
            (*(*ppi).tpl_data.tpl_frame).rec_picture = yv_ptr;
            (*(*ppi).tpl_data.tpl_frame).tpl_stats_ptr = stats_arr.as_mut_ptr();
            (*cpi).ppi = ppi;
            (*cpi).common.seq_params = &raw mut (*ppi).seq_params;
            (*cpi).common.mi_params.mi_rows = 4;
            (*cpi).common.mi_params.mi_cols = 4;
            (*cpi).common.mi_params.mi_stride = 4;
            (*cpi).common.mi_params.mi_alloc_bsize = BLOCK_4X4;
            (*cpi).common.mi_params.mi_alloc_stride = 4;
            (*cpi).common.mi_params.mi_alloc = &raw mut mbmi;
            (*cpi).common.mi_params.mi_grid_base = mi_grid.as_mut_ptr();
            (*cpi).common.mi_params.tx_type_map = tx_type_map.as_mut_ptr();
            (*cpi).mbmi_ext_info.frame_base = &raw mut ext_frame;
            x0.e_mbd.cur_buf = yv_ptr.cast_const();
            x0.e_mbd.mi = &raw mut mbmi_ptr;
            x0.e_mbd.tile.mi_row_end = 4;
            x0.e_mbd.tile.mi_col_end = 4;
            tmp_bufs.predictor8 = pred_buf.as_mut_ptr();

            // 1. `InitRefSlots` with non-keyframe and null `ref_frame_map[i]` panics cleanly.
            let mut setup_host = raw_host::RawTplSetupHost::new(cpi, ppi);
            let mut rmp = [RefFrameMapPair {
                disp_order: 0,
                pyr_level: 0,
            }; 8];
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                setup_host.setup_op(core::TplSetupOp::InitRefSlots {
                    frame_type: INTER_FRAME as FRAME_TYPE,
                    ref_map_pairs: &mut rmp,
                });
            }))
            .is_err());

            // 2. `begin_block` rejects oversized `bsize`, oversized `tx_size`, and mismatched dims.
            let (mut row_host, _) = raw_host::RawTplRowHost::new(
                cpi,
                &raw mut *x0,
                &raw mut tmp_bufs,
                0,
                BLOCK_16X16,
                TX_16X16 as TX_SIZE,
            );
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                row_host.begin_block(0, 0, 8, 8, BLOCK_32X32, TX_16X16 as TX_SIZE, 0);
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                row_host.begin_block(0, 0, 4, 4, BLOCK_16X16, TX_32X32 as TX_SIZE, 0);
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                row_host.begin_block(0, 0, 8, 4, BLOCK_16X16, TX_16X16 as TX_SIZE, 0);
            }))
            .is_err());

            // 3. `finish_block` rejects mismatched `mi_width`/`mi_height` against active block.
            let _ = row_host.begin_block(0, 0, 4, 4, BLOCK_16X16, TX_16X16 as TX_SIZE, 0);
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                row_host.finish_block(0, 0, 8, 8, 0, core::zero_tpl_dep_stats());
            }))
            .is_err());

            drop(Box::from_raw(cpi.cast::<MaybeUninit<AV1_COMP>>()));
            drop(Box::from_raw(ppi.cast::<MaybeUninit<AV1_PRIMARY>>()));
        }
    }

    #[test]
    fn raw_tpl_row_host_edge_subsampling_finish_grid_and_pad_col_miri_safe() {
        use super::core::TplRowHost;

        struct SyncPtr<T>(*mut T);
        unsafe impl<T> Send for SyncPtr<T> {}
        unsafe impl<T> Sync for SyncPtr<T> {}

        // Part 1: Blocker 1 — non-multiple-of-16 width (`mi_cols = 50`, `mi_col = 48`, `mw = 4`)
        // preserves `set_mi_row_col`'s `* 32` `mb_to_right_edge = -64` and sets chroma subsampling
        // before `set_mi_row_col`, and tight-grid `finish_block` writes only in-bounds columns.
        {
            let ppi =
                Box::into_raw(Box::new(MaybeUninit::<AV1_PRIMARY>::zeroed())).cast::<AV1_PRIMARY>();
            let cpi = Box::into_raw(Box::new(MaybeUninit::<AV1_COMP>::zeroed())).cast::<AV1_COMP>();
            let mut x0 = Box::new(unsafe { MaybeUninit::<MACROBLOCK>::zeroed().assume_init() });
            let mut tmp_bufs = unsafe { MaybeUninit::<TplBuffers>::zeroed().assume_init() };
            let mut pred_buf = [0u8; 16 * 16];
            let mut y_buf = vec![0u8; 32 * 256];
            let mut u_buf = vec![0u8; 16 * 128];
            let mut v_buf = vec![0u8; 16 * 128];
            let mut yv = unsafe { MaybeUninit::<YV12_BUFFER_CONFIG>::zeroed().assume_init() };
            let mut mbmi_alloc =
                vec![unsafe { MaybeUninit::<MB_MODE_INFO>::zeroed().assume_init() }; 8 * 50];
            let mut mi_grid = vec![ptr::null_mut::<MB_MODE_INFO>(); 8 * 50];
            let mut tx_type_map = vec![0u8; 8 * 50];
            let mut ext_frame =
                vec![
                    unsafe { MaybeUninit::<MB_MODE_INFO_EXT_FRAME>::zeroed().assume_init() };
                    8 * 50
                ];
            let mut stats_arr = [core::zero_tpl_dep_stats(); 16];
            // SAFETY: all structs and tight allocations are exclusively owned by this test.
            unsafe {
                yv.c2rust_unnamed.c2rust_unnamed.y_width = 200;
                yv.c2rust_unnamed_0.c2rust_unnamed.y_height = 32;
                yv.c2rust_unnamed_3.c2rust_unnamed.y_stride = 256;
                yv.c2rust_unnamed_3.c2rust_unnamed.uv_stride = 128;
                yv.c2rust_unnamed_4.c2rust_unnamed.y_buffer = y_buf.as_mut_ptr();
                yv.c2rust_unnamed_4.c2rust_unnamed.u_buffer = u_buf.as_mut_ptr();
                yv.c2rust_unnamed_4.c2rust_unnamed.v_buffer = v_buf.as_mut_ptr();
                yv.subsampling_x = 1;
                yv.subsampling_y = 1;
                let yv_ptr = &raw mut yv;
                (*ppi).seq_params.bit_depth = AOM_BITS_8;
                (*ppi).tpl_data.tpl_frame = (&raw mut (*ppi).tpl_data.tpl_stats_buffer)
                    .cast::<TplDepFrame>()
                    .offset((REF_FRAMES + 1) as isize);
                (*(*ppi).tpl_data.tpl_frame).is_valid = 1;
                (*(*ppi).tpl_data.tpl_frame).height = 2;
                (*(*ppi).tpl_data.tpl_frame).stride = 8;
                (*(*ppi).tpl_data.tpl_frame).rec_picture = yv_ptr;
                (*(*ppi).tpl_data.tpl_frame).tpl_stats_ptr = stats_arr.as_mut_ptr();
                (*cpi).ppi = ppi;
                (*cpi).common.seq_params = &raw mut (*ppi).seq_params;
                (*cpi).common.mi_params.mi_rows = 8;
                (*cpi).common.mi_params.mi_cols = 50;
                (*cpi).common.mi_params.mi_stride = 50;
                (*cpi).common.mi_params.mi_alloc_bsize = BLOCK_4X4;
                (*cpi).common.mi_params.mi_alloc_stride = 50;
                (*cpi).common.mi_params.mi_alloc = mbmi_alloc.as_mut_ptr();
                (*cpi).common.mi_params.mi_grid_base = mi_grid.as_mut_ptr();
                (*cpi).common.mi_params.tx_type_map = tx_type_map.as_mut_ptr();
                (*cpi).mbmi_ext_info.frame_base = ext_frame.as_mut_ptr();
                x0.e_mbd.cur_buf = yv_ptr.cast_const();
                x0.e_mbd.tile.mi_row_end = 8;
                x0.e_mbd.tile.mi_col_end = 50;
                x0.e_mbd.plane[1].subsampling_x = 0;
                x0.e_mbd.plane[1].subsampling_y = 0;
                tmp_bufs.predictor8 = pred_buf.as_mut_ptr();

                let (mut host, _) = raw_host::RawTplRowHost::new(
                    cpi,
                    &raw mut *x0,
                    &raw mut tmp_bufs,
                    0,
                    BLOCK_16X16,
                    TX_16X16 as TX_SIZE,
                );
                let _ = host.begin_block(4, 48, 4, 4, BLOCK_16X16, TX_16X16 as TX_SIZE, 0);
                assert_eq!(x0.e_mbd.mb_to_left_edge, -(48 * 32));
                assert_eq!(x0.e_mbd.mb_to_right_edge, (50 - 4 - 48) * 32);
                assert_eq!(x0.e_mbd.plane[1].subsampling_x, 1);
                assert_eq!(x0.e_mbd.plane[2].subsampling_y, 1);
                // Tight last-row `mi_col > 0` finish_block must only write cols 48..50 of rows 4..8.
                host.finish_block(4, 48, 4, 4, 0, core::zero_tpl_dep_stats());
                let expected = &raw mut mbmi_alloc[4 * 50 + 48];
                for r in 4..8 {
                    assert_eq!(mi_grid[r * 50 + 48], expected);
                    assert_eq!(mi_grid[r * 50 + 49], expected);
                    assert!(mi_grid[r * 50 + 47].is_null());
                }

                // Rule A negative check (valid under --release too): forged `mb_to_right_edge`
                // that would overrun `mi_cols` panics cleanly instead of writing OOB.
                let _ = host.begin_block(4, 48, 4, 4, BLOCK_16X16, TX_16X16 as TX_SIZE, 0);
                x0.e_mbd.mb_to_right_edge = 320;
                assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    host.finish_block(4, 48, 4, 4, 0, core::zero_tpl_dep_stats());
                }))
                .is_err());

                drop(Box::from_raw(cpi.cast::<MaybeUninit<AV1_COMP>>()));
                drop(Box::from_raw(ppi.cast::<MaybeUninit<AV1_PRIMARY>>()));
            }
        }

        // Part 2: Blockers 2 & 3 — concurrent two-thread row-MT `PadCol` and `FinishBlock`
        // sharing a tight `8x8` `mi_grid` and a `32x32` reconstruction plane under Miri SB + TB.
        {
            let ppi =
                Box::into_raw(Box::new(MaybeUninit::<AV1_PRIMARY>::zeroed())).cast::<AV1_PRIMARY>();
            let cpi = Box::into_raw(Box::new(MaybeUninit::<AV1_COMP>::zeroed())).cast::<AV1_COMP>();
            let mut x0 = Box::new(unsafe { MaybeUninit::<MACROBLOCK>::zeroed().assume_init() });
            let mut x1 = Box::new(unsafe { MaybeUninit::<MACROBLOCK>::zeroed().assume_init() });
            let mut tb0 = unsafe { MaybeUninit::<TplBuffers>::zeroed().assume_init() };
            let mut tb1 = unsafe { MaybeUninit::<TplBuffers>::zeroed().assume_init() };
            let mut pred0 = [0u8; 16 * 16];
            let mut pred1 = [0u8; 16 * 16];
            let mut y_buf = vec![0u8; 32 * 32];
            y_buf[15 * 32 + 15] = 0xA7;
            let mut u_buf = vec![0u8; 16 * 16];
            let mut v_buf = vec![0u8; 16 * 16];
            let mut yv = unsafe { MaybeUninit::<YV12_BUFFER_CONFIG>::zeroed().assume_init() };
            let mut mbmi_alloc =
                vec![unsafe { MaybeUninit::<MB_MODE_INFO>::zeroed().assume_init() }; 8 * 8];
            let mut mi_grid = vec![ptr::null_mut::<MB_MODE_INFO>(); 8 * 8];
            let mut tx_type_map = vec![0u8; 8 * 8];
            let mut ext_frame =
                vec![
                    unsafe { MaybeUninit::<MB_MODE_INFO_EXT_FRAME>::zeroed().assume_init() };
                    8 * 8
                ];
            let mut stats_arr = [core::zero_tpl_dep_stats(); 4];
            // SAFETY: worker 0 owns `(mi_row=0, mi_col=4)` + padded column `15` rows `16..32`;
            // worker 1 owns `(mi_row=4, mi_col=0)` + pixels `(16..32, 0..15)` and `(0..32, 16..32)`.
            unsafe {
                yv.c2rust_unnamed.c2rust_unnamed.y_width = 32;
                yv.c2rust_unnamed_0.c2rust_unnamed.y_height = 32;
                yv.c2rust_unnamed_3.c2rust_unnamed.y_stride = 32;
                yv.c2rust_unnamed_3.c2rust_unnamed.uv_stride = 16;
                yv.c2rust_unnamed_4.c2rust_unnamed.y_buffer = y_buf.as_mut_ptr();
                yv.c2rust_unnamed_4.c2rust_unnamed.u_buffer = u_buf.as_mut_ptr();
                yv.c2rust_unnamed_4.c2rust_unnamed.v_buffer = v_buf.as_mut_ptr();
                let yv_ptr = &raw mut yv;
                (*ppi).seq_params.bit_depth = AOM_BITS_8;
                (*ppi).tpl_data.tpl_frame = (&raw mut (*ppi).tpl_data.tpl_stats_buffer)
                    .cast::<TplDepFrame>()
                    .offset((REF_FRAMES + 1) as isize);
                (*(*ppi).tpl_data.tpl_frame).is_valid = 1;
                (*(*ppi).tpl_data.tpl_frame).height = 2;
                (*(*ppi).tpl_data.tpl_frame).stride = 2;
                (*(*ppi).tpl_data.tpl_frame).rec_picture = yv_ptr;
                (*(*ppi).tpl_data.tpl_frame).tpl_stats_ptr = stats_arr.as_mut_ptr();
                (*cpi).ppi = ppi;
                (*cpi).common.seq_params = &raw mut (*ppi).seq_params;
                (*cpi).common.mi_params.mi_rows = 8;
                (*cpi).common.mi_params.mi_cols = 8;
                (*cpi).common.mi_params.mi_stride = 8;
                (*cpi).common.mi_params.mi_alloc_bsize = BLOCK_4X4;
                (*cpi).common.mi_params.mi_alloc_stride = 8;
                (*cpi).common.mi_params.mi_alloc = mbmi_alloc.as_mut_ptr();
                (*cpi).common.mi_params.mi_grid_base = mi_grid.as_mut_ptr();
                (*cpi).common.mi_params.tx_type_map = tx_type_map.as_mut_ptr();
                (*cpi).mbmi_ext_info.frame_base = ext_frame.as_mut_ptr();
                for (x, tb, pred) in [
                    (&mut *x0, &mut tb0, &mut pred0),
                    (&mut *x1, &mut tb1, &mut pred1),
                ] {
                    x.e_mbd.cur_buf = yv_ptr.cast_const();
                    x.e_mbd.tile.mi_row_end = 8;
                    x.e_mbd.tile.mi_col_end = 8;
                    tb.predictor8 = pred.as_mut_ptr();
                }

                let cpi_s = SyncPtr(cpi);
                let x0_s = SyncPtr(&raw mut *x0);
                let x1_s = SyncPtr(&raw mut *x1);
                let tb0_s = SyncPtr(&raw mut tb0);
                let tb1_s = SyncPtr(&raw mut tb1);
                let y_s = SyncPtr(y_buf.as_mut_ptr());

                std::thread::scope(|s| {
                    let c = &cpi_s;
                    let (a, ta) = (&x0_s, &tb0_s);
                    let (b, tb, yp) = (&x1_s, &tb1_s, &y_s);
                    s.spawn(move || {
                        let (mut h0, _) = raw_host::RawTplRowHost::new(
                            c.0,
                            a.0,
                            ta.0,
                            0,
                            BLOCK_16X16,
                            TX_16X16 as TX_SIZE,
                        );
                        let _ = h0.begin_block(0, 4, 4, 4, BLOCK_16X16, TX_16X16 as TX_SIZE, 0);
                        h0.finish_block(0, 4, 4, 4, 1, core::zero_tpl_dep_stats());
                    });
                    s.spawn(move || {
                        for r in 16..32usize {
                            for col in 0..15usize {
                                *yp.0.add(r * 32 + col) = 0x55;
                            }
                            for col in 16..32usize {
                                *yp.0.add(r * 32 + col) = 0x33;
                            }
                        }
                        let (mut h1, _) = raw_host::RawTplRowHost::new(
                            c.0,
                            b.0,
                            tb.0,
                            0,
                            BLOCK_16X16,
                            TX_16X16 as TX_SIZE,
                        );
                        let _ = h1.begin_block(4, 0, 4, 4, BLOCK_16X16, TX_16X16 as TX_SIZE, 0);
                        h1.finish_block(4, 0, 4, 4, 2, core::zero_tpl_dep_stats());
                    });
                });

                for r in 16..32usize {
                    assert_eq!(y_buf[r * 32 + 15], 0xA7);
                    assert_eq!(y_buf[r * 32 + 14], 0x55);
                    assert_eq!(y_buf[r * 32 + 16], 0x33);
                }
                let p0 = &raw mut mbmi_alloc[4];
                let p1 = &raw mut mbmi_alloc[4 * 8];
                for r in 0..4 {
                    for c in 4..8 {
                        assert_eq!(mi_grid[r * 8 + c], p0);
                    }
                }
                for r in 4..8 {
                    for c in 0..4 {
                        assert_eq!(mi_grid[r * 8 + c], p1);
                    }
                }

                drop(Box::from_raw(cpi.cast::<MaybeUninit<AV1_COMP>>()));
                drop(Box::from_raw(ppi.cast::<MaybeUninit<AV1_PRIMARY>>()));
            }
        }
    }

    #[cfg(all(not(miri), feature = "encode", feature = "decode"))]
    #[test]
    fn multiframe_tpl_non_mult16_width_200x136_roundtrip() {
        use crate::{
            DecodeConfig, Decoder, EncodeConfig, EncodeFlags, Encoder, EncoderControl, Frame,
            Packet, PixelFormat, RateControlMode, Usage,
        };

        let (w, h, num_frames) = (200usize, 136usize, 20usize);
        let cpus: &[i32] = if std::env::var_os("TPL_PARITY_ALL_CPU").is_some() {
            &[1, 3, 6]
        } else {
            &[6]
        };
        for &cpu in cpus {
            for threads in [1u32, 4u32] {
                let mut cfg = EncodeConfig::default_for(Usage::GoodQuality).expect("default good");
                cfg.set_size(w as u32, h as u32)
                    .set_end_usage(RateControlMode::Vbr)
                    .set_target_bitrate(250)
                    .set_lag_in_frames(19)
                    .set_limit(num_frames as u32)
                    .set_threads(threads);
                let mut enc = Encoder::open(&cfg).expect("open encoder");
                enc.set_control(EncoderControl::CpuUsed(cpu))
                    .expect("set cpu_used");
                let mut packets = Vec::new();
                for f in 0..num_frames {
                    let mut y = vec![0u8; w * h];
                    let mut u = vec![0u8; (w / 2) * (h / 2)];
                    let mut v = vec![0u8; (w / 2) * (h / 2)];
                    for row in 0..h {
                        for col in 0..w {
                            let x = col + f * 3;
                            let yy = row + f * 2;
                            let band = (((x / 16) + (yy / 16)) & 1) as u8 * 80;
                            let grad = ((x.wrapping_mul(5) ^ yy.wrapping_mul(3)) & 0x3f) as u8;
                            y[row * w + col] = 32u8.wrapping_add(band).wrapping_add(grad);
                        }
                    }
                    for row in 0..(h / 2) {
                        for col in 0..(w / 2) {
                            let idx = row * (w / 2) + col;
                            u[idx] = 96u8.wrapping_add((((col + f * 2) * 3) & 0x3f) as u8);
                            v[idx] = 160u8.wrapping_sub((((row + f * 2) * 3) & 0x3f) as u8);
                        }
                    }
                    let frame = Frame::from_u8(
                        w as u32,
                        h as u32,
                        PixelFormat::I420,
                        [&y, &u, &v],
                        [w, w / 2, w / 2],
                    )
                    .expect("build frame");
                    let mut pkts = enc
                        .encode(&frame, f as i64, 1, EncodeFlags::NONE)
                        .expect("encode frame");
                    while let Some(pkt) = pkts.next_packet() {
                        if let Packet::Frame(fp) = pkt {
                            packets.push(fp.data.to_vec());
                        }
                    }
                }
                loop {
                    let mut emitted = 0usize;
                    {
                        let mut pkts = enc.flush(-1, 0, EncodeFlags::NONE).expect("flush encoder");
                        while let Some(pkt) = pkts.next_packet() {
                            if let Packet::Frame(fp) = pkt {
                                packets.push(fp.data.to_vec());
                                emitted += 1;
                            }
                        }
                    }
                    if emitted == 0 {
                        break;
                    }
                }
                drop(enc);
                let mut total_bytes = 0usize;
                let mut fnv: u64 = 0xcbf29ce484222325;
                for pkt in &packets {
                    total_bytes += pkt.len();
                    for &b in pkt {
                        fnv ^= u64::from(b);
                        fnv = fnv.wrapping_mul(0x100000001b3);
                    }
                }
                if std::env::var_os("TPL_PARITY_ALL_CPU").is_some() {
                    eprintln!(
                        "TPL_200X136 cpu={cpu} threads={threads} pkts={} bytes={total_bytes} fnv={fnv:016x}",
                        packets.len()
                    );
                }
                let mut dec = Decoder::open(DecodeConfig {
                    threads: 1,
                    allow_lowbitdepth: true,
                })
                .expect("open decoder");
                let mut decoded = 0usize;
                for pkt in &packets {
                    dec.decode(pkt).expect("decode packet");
                    while let Some(pic) = dec.next_picture().expect("next picture") {
                        assert_eq!(pic.width(), w as u32);
                        assert_eq!(pic.height(), h as u32);
                        decoded += 1;
                    }
                }
                assert_eq!(
                    decoded, num_frames,
                    "200x136 TPL encode (cpu={cpu}, threads={threads})"
                );
            }
        }
    }
}
