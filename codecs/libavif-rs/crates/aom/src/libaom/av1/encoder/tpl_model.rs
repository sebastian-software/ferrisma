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
    block_size_high, block_size_wide, mi_size_high, mi_size_high_log2, mi_size_wide_log2,
    tx_size_high_unit,
};
use crate::av1::common::convolve::{get_conv_params, get_conv_params_no_round};
use crate::av1::common::entropymv::av1_init_mv_probs;
use crate::av1::common::filter::av1_broadcast_interp_filter;
use crate::av1::common::idct::av1_inverse_transform_block;
use crate::av1::common::mv::{clamp_fullmv, get_fullmv_from_mv, get_mv_from_fullmv};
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

    use super::*;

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

    enum RowFfi {
        Sync(bool, i32, i32, i32),
        BeginBlock(i32, i32, i32, i32, BLOCK_SIZE, TX_SIZE, i32),
        ReadNeighborMv(i32, usize),
        IntraCost(PREDICTION_MODE, i32),
        ResetMbmiIntra,
        PruneMvSad(usize, int_mv),
        MotionEst(usize, int_mv),
        InterCost(i32, int_mv, i32),
        SetSingleMbmi(i32, int_mv),
        CompoundSearch(usize, usize, int_mv, int_mv),
        SetCompMbmi(i32, i32),
        SetBestMvs([int_mv; 2]),
        PadChroma,
        RdPlane(core::RdRefSpec, PREDICTION_MODE, i32, i32),
        FinishBlock(i32, i32, usize, TplDepStats),
    }

    enum RowFfiOut {
        Unit,
        Bool(bool),
        Cost(i32),
        Mv(int_mv),
        Me(u32, int_mv),
        Comp(i32, [int_mv; 2]),
        Begin {
            up: bool,
            left: bool,
            has_ur: bool,
            mi_row_end: i32,
            use_pred_sad: i32,
            prune_intra: i32,
            ducky: i32,
            allow_comp: i32,
            prev_arf_disp: i64,
            skip_alike: i32,
            prune_start: i32,
            bml: u8,
            ts_stride: i32,
            valid_refs: [bool; 7],
            same_src_rec: [bool; 7],
        },
        Rd(Option<(i32, i64, i64)>),
    }

    impl<'a> RawTplRowHost<'a> {
        // SAFETY: caller guarantees `cpi`, `x`, and `tpl_tmp_buffers` are valid for `'a`;
        // `x` and `tpl_tmp_buffers` are thread-local; shared `cpi`/`ppi`/`tpl_data`/`tpl_frame`
        // are accessed only via raw leaf projections and synchronized via `tpl_mt_sync`.
        pub(super) unsafe fn new(
            cpi: *mut AV1_COMP,
            x: *mut MACROBLOCK,
            tpl_tmp_buffers: *mut TplBuffers,
            mi_row: i32,
            bsize: BLOCK_SIZE,
            tx_size: TX_SIZE,
        ) -> (Self, core::TplRowConfig) {
            let td = &raw const (*(*cpi).ppi).tpl_data;
            let tf = (*td).tpl_frame.offset((*td).frame_idx as isize);
            let (mi_rows, mi_cols) = (
                (*cpi).common.mi_params.mi_rows,
                (*cpi).common.mi_params.mi_cols,
            );
            let cfg = core::build_tpl_row_cfg(
                mi_cols,
                mi_row,
                bsize,
                (*td).tpl_stats_block_mis_log2,
                (*tf).stride,
                (*td).border_in_pixels,
            );
            let stats_len = ((*tf).height * (*tf).stride).max(0) as usize;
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

        fn row_ffi(&mut self, act: RowFfi) -> RowFfiOut {
            // SAFETY: `self.cpi`, thread-local `self.x`/`self.tpl_tmp_buffers`, and
            // bounds-checked reference/plane/store indices satisfy `RawTplRowHost` invariants.
            unsafe {
                let (cpi, cm, xd) = (
                    self.cpi,
                    &raw mut (*self.cpi).common,
                    &raw mut (*self.x).e_mbd,
                );
                let td = &raw mut (*(*cpi).ppi).tpl_data;
                let satd = |xd_p: *const MACROBLOCKD, pred: *const u8, p_st: i32| -> i32 {
                    let (bd, sd, cf) = (
                        get_bit_depth_info(xd_p),
                        (*self.tpl_tmp_buffers).src_diff,
                        (*self.tpl_tmp_buffers).coeff,
                    );
                    c_assert!(
                        self.bh >= 4 && self.bw >= 4,
                        c"rows >= 4 && cols >= 4",
                        c"upstream/aom/av1/encoder/tpl_model.c",
                        220,
                        c"tpl_subtract_block"
                    );
                    if bd.use_highbitdepth_buf != 0 {
                        aom_highbd_subtract_block.expect("non-null")(
                            self.bh,
                            self.bw,
                            sd,
                            self.bw as isize,
                            self.src_mb_buffer,
                            self.src_stride as isize,
                            pred,
                            p_st as isize,
                        );
                    } else {
                        aom_subtract_block.expect("non-null")(
                            self.bh,
                            self.bw,
                            sd,
                            self.bw as isize,
                            self.src_mb_buffer,
                            self.src_stride as isize,
                            pred,
                            p_st as isize,
                        );
                    }
                    av1_quick_txfm(0, self.tx_size, bd, sd, self.bw, cf);
                    aom_satd_c(cf, self.bw * self.bh)
                };
                match act {
                    RowFfi::Sync(write, r, c, cols) => {
                        let mt = &raw const (*cpi).mt_info;
                        let rmt = &raw const (*mt).tpl_row_mt;
                        if write {
                            (*rmt).sync_write_ptr.expect("non-null")(
                                &raw mut (*td).tpl_mt_sync,
                                r,
                                c,
                                cols,
                            );
                            RowFfiOut::Bool(false)
                        } else {
                            (*rmt).sync_read_ptr.expect("non-null")(
                                &raw mut (*td).tpl_mt_sync,
                                r,
                                c,
                            );
                            let ex = if (*mt).num_workers > 1 {
                                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
                                    (*rmt).mutex_,
                                ));
                                let e = (*rmt).tpl_mt_exit;
                                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
                                    (*rmt).mutex_,
                                ));
                                e
                            } else {
                                false
                            };
                            RowFfiOut::Bool(ex)
                        }
                    }
                    RowFfi::BeginBlock(mr, mc, mw, mh, bsize, tx_size, bip) => {
                        let (sf, tf, mp) = (
                            &raw const (*cpi).sf.tpl_sf,
                            (*td).tpl_frame.offset((*td).frame_idx as isize),
                            &raw mut (*cm).mi_params,
                        );
                        av1_set_mv_col_limits(mp, &raw mut (*self.x).mv_limits, mc, mw, bip);
                        (*xd).mb_to_left_edge = -(mc * 32);
                        (*xd).mb_to_right_edge = ((*mp).mi_cols - mw - mc) * 8;
                        let (cb, rp) = ((*xd).cur_buf, (*tf).rec_picture);
                        assert!(
                            !cb.is_null()
                                && !rp.is_null()
                                && !(*mp).mi_grid_base.is_null()
                                && !(*mp).mi_alloc.is_null(),
                            "tpl begin_block null cur_buf/rec_picture/mi_params"
                        );
                        let (s_st, d_st) = (
                            (*cb).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                            (*rp).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                        );
                        let d_buf = (*rp)
                            .c2rust_unnamed_4
                            .c2rust_unnamed
                            .y_buffer
                            .offset((mr * MI_SIZE * d_st + mc * MI_SIZE) as isize);
                        for pl in 1..MAX_MB_PLANE as usize {
                            (*xd).plane[pl].subsampling_x = (*cb).subsampling_x;
                            (*xd).plane[pl].subsampling_y = (*cb).subsampling_y;
                        }
                        let p8 = (*self.tpl_tmp_buffers).predictor8;
                        self.src_stride = s_st;
                        self.src_width = (*cb).c2rust_unnamed.c2rust_unnamed.y_width;
                        self.src_mb_buffer = (*cb)
                            .c2rust_unnamed_4
                            .c2rust_unnamed
                            .y_buffer
                            .offset((mr * MI_SIZE * s_st + mc * MI_SIZE) as isize);
                        self.dst_buffer = d_buf;
                        self.dst_buffer_stride = d_st;
                        self.rec_buffer_pool = [
                            (*rp).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
                            (*rp).c2rust_unnamed_4.c2rust_unnamed.u_buffer,
                            (*rp).c2rust_unnamed_4.c2rust_unnamed.v_buffer,
                        ];
                        self.rec_stride_pool = [
                            d_st,
                            (*rp).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
                            (*rp).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
                        ];
                        self.predictor = if is_cur_buf_hbd(xd) != 0 {
                            ((p8 as usize) >> 1) as *mut u8
                        } else {
                            p8
                        };
                        set_mode_info_offsets(
                            mp,
                            &raw mut (*cpi).mbmi_ext_info,
                            self.x,
                            xd,
                            mr,
                            mc,
                        );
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
                        let mbmi = *(*xd).mi;
                        (*mbmi).bsize = bsize;
                        (*mbmi).motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
                        (*mbmi).ref_frame[0] = INTRA_FRAME as MV_REFERENCE_FRAME;
                        (*xd).mi_row = mr;
                        (*xd).mi_col = mc;
                        if (*xd).left_available
                            && mr + tx_size_high_unit[tx_size as usize] < (*xd).tile.mi_row_end
                        {
                            if is_cur_buf_hbd(xd) != 0 {
                                let d = CONVERT_TO_SHORTPTR(d_buf);
                                let pad = *d.offset(((self.bw - 1) * d_st - 1) as isize);
                                for i in 0..self.bw {
                                    *d.offset(((self.bw + i) * d_st - 1) as isize) = pad;
                                }
                            } else {
                                let pad = *d_buf.offset(((self.bw - 1) * d_st - 1) as isize);
                                for i in 0..self.bw {
                                    *d_buf.offset(((self.bw + i) * d_st - 1) as isize) = pad;
                                }
                            }
                        }
                        let (up, left) = ((*xd).up_available, (*xd).left_available);
                        let (mut valid_refs, mut same_src_rec) = ([false; 7], [false; 7]);
                        for r in 0..INTER_REFS_PER_FRAME as usize {
                            valid_refs[r] =
                                !(*td).ref_frame[r].is_null() && !(*td).src_ref_frame[r].is_null();
                            same_src_rec[r] =
                                valid_refs[r] && (*td).src_ref_frame[r] == (*td).ref_frame[r];
                        }
                        RowFfiOut::Begin {
                            up,
                            left,
                            has_ur: up && mc + mw < (*xd).tile.mi_col_end,
                            mi_row_end: (*xd).tile.mi_row_end,
                            use_pred_sad: (*tf).use_pred_sad,
                            prune_intra: (*sf).prune_intra_modes,
                            ducky: (*cpi).use_ducky_encode,
                            allow_comp: (*sf).allow_compound_pred,
                            prev_arf_disp: (*td).prev_gop_arf_disp_order,
                            skip_alike: (*sf).skip_alike_starting_mv,
                            prune_start: (*sf).prune_starting_mv,
                            bml: (*td).tpl_stats_block_mis_log2,
                            ts_stride: (*tf).stride,
                            valid_refs,
                            same_src_rec,
                        }
                    }
                    RowFfi::ReadNeighborMv(pos, r) => {
                        assert!(
                            pos >= 0
                                && (pos as usize) < self.stats_len
                                && r < INTER_REFS_PER_FRAME as usize,
                            "tpl neighbor pos OOB"
                        );
                        let tf = (*td).tpl_frame.offset((*td).frame_idx as isize);
                        assert!(!(*tf).tpl_stats_ptr.is_null(), "null tpl_stats_ptr");
                        RowFfiOut::Mv((*(*tf).tpl_stats_ptr.offset(pos as isize)).mv[r])
                    }
                    RowFfi::IntraCost(mode, use_sad) => {
                        let seq = (*cm).seq_params;
                        assert!(!seq.is_null(), "tpl IntraCost null seq_params");
                        av1_predict_intra_block(
                            xd,
                            (*seq).sb_size,
                            i32::from((*seq).enable_intra_edge_filter),
                            i32::from(block_size_wide[self.bsize as usize]),
                            i32::from(block_size_high[self.bsize as usize]),
                            self.tx_size,
                            mode,
                            0,
                            0,
                            FILTER_INTRA_MODES as FILTER_INTRA_MODE,
                            self.dst_buffer,
                            self.dst_buffer_stride,
                            self.predictor,
                            self.bw,
                            0,
                            0,
                            0,
                        );
                        RowFfiOut::Cost(if use_sad != 0 {
                            (*(*cpi).ppi).fn_ptr[self.bsize as usize]
                                .sdf
                                .expect("non-null")(
                                self.src_mb_buffer,
                                self.src_stride,
                                self.predictor,
                                self.bw,
                            ) as i32
                        } else {
                            satd(xd, self.predictor, self.bw)
                        })
                    }
                    RowFfi::ResetMbmiIntra => {
                        assert!(
                            !(*xd).mi.is_null() && !(*(*xd).mi).is_null(),
                            "null tpl mbmi"
                        );
                        let m = *(*xd).mi;
                        (*m).ref_frame[0] = INTRA_FRAME as MV_REFERENCE_FRAME;
                        (*m).ref_frame[1] = NONE_FRAME as MV_REFERENCE_FRAME;
                        (*m).set_compound_idx(1);
                        RowFfiOut::Unit
                    }
                    RowFfi::PruneMvSad(rf_u, mv) => {
                        let rf = (*td).src_ref_frame[rf_u];
                        assert!(!rf.is_null(), "null tpl src_ref_frame");
                        let st = (*rf).c2rust_unnamed_3.c2rust_unnamed.y_stride;
                        let rmb =
                            (*rf).c2rust_unnamed_4.c2rust_unnamed.y_buffer.offset(
                                (self.mi_row * MI_SIZE * st + self.mi_col * MI_SIZE) as isize,
                            );
                        let mut fmv = get_fullmv_from_mv(&raw const mv.as_mv);
                        clamp_fullmv(&raw mut fmv, &raw const (*self.x).mv_limits);
                        RowFfiOut::Cost((*(*cpi).ppi).fn_ptr[self.bsize as usize]
                            .sdf
                            .expect("non-null")(
                            self.src_mb_buffer,
                            self.src_stride,
                            rmb.offset((i32::from(fmv.row) * st + i32::from(fmv.col)) as isize),
                            st,
                        ) as i32)
                    }
                    RowFfi::MotionEst(rf_u, center_mv) => {
                        let (rf, sf) = ((*td).src_ref_frame[rf_u], &raw const (*cpi).sf.tpl_sf);
                        assert!(!rf.is_null(), "null tpl src_ref_frame");
                        let (st, rw) = (
                            (*rf).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                            (*rf).c2rust_unnamed.c2rust_unnamed.y_width,
                        );
                        let rmb =
                            (*rf).c2rust_unnamed_4.c2rust_unnamed.y_buffer.offset(
                                (self.mi_row * MI_SIZE * st + self.mi_col * MI_SIZE) as isize,
                            );
                        let (mut best_mv, mut stats, mut dist, mut sse, mut cl, mut cmv) = (
                            int_mv { as_int: 0 },
                            FULLPEL_MV_STATS {
                                err_cost: 0,
                                distortion: 0,
                                sse: 0,
                            },
                            0i32,
                            0u32,
                            [0i32; 5],
                            center_mv.as_mv,
                        );
                        let smv = get_fullmv_from_mv(&raw const cmv);
                        (*self.x).plane[0].src.buf = self.src_mb_buffer;
                        (*self.x).plane[0].src.stride = self.src_stride;
                        (*self.x).plane[0].src.width = self.src_width;
                        (*xd).plane[0].pre[0].buf = rmb;
                        (*xd).plane[0].pre[0].stride = st;
                        (*xd).plane[0].pre[0].width = rw;
                        let mut ss = (&raw const (*cpi).mv_search_params.search_site_cfg
                            [SS_CFG_SRC as usize])
                            .cast::<search_site_config>();
                        if (*ss).stride != st {
                            ss = (&raw const (*cpi).mv_search_params.search_site_cfg
                                [SS_CFG_LOOKAHEAD as usize])
                                .cast::<search_site_config>();
                        }
                        c_assert!(
                            (*ss).stride == st,
                            c"search_site_cfg->stride == ref_stride",
                            c"upstream/aom/av1/encoder/tpl_model.c",
                            314,
                            c"motion_estimation"
                        );
                        let mut fms: FULLPEL_MOTION_SEARCH_PARAMS = mem::zeroed();
                        av1_make_default_fullpel_ms_params(
                            &raw mut fms,
                            cpi,
                            self.x,
                            self.bsize,
                            &raw mut cmv,
                            smv,
                            ss,
                            (*sf).search_method,
                            0,
                        );
                        let bsme = av1_full_pixel_search(
                            smv,
                            &raw mut fms,
                            (*sf).reduce_first_step_size.min(9),
                            cond_cost_list(cpi, cl.as_mut_ptr()),
                            &raw mut best_mv.as_fullmv,
                            &raw mut stats,
                            ptr::null_mut(),
                        ) as u32;
                        let sme = if u32::from((*sf).subpel_force_stop) == FULL_PEL {
                            best_mv.as_mv = get_mv_from_fullmv(&raw mut best_mv.as_fullmv);
                            bsme
                        } else {
                            let mut sms: SUBPEL_MOTION_SEARCH_PARAMS = mem::zeroed();
                            av1_make_default_subpel_ms_params(
                                &raw mut sms,
                                cpi,
                                self.x,
                                self.bsize,
                                &raw mut cmv,
                                cl.as_mut_ptr(),
                            );
                            sms.forced_stop = (*sf).subpel_force_stop;
                            sms.var_params.subpel_search_type = USE_2_TAPS as SUBPEL_SEARCH_TYPE;
                            sms.mv_cost_params.mv_cost_type = MV_COST_NONE as MV_COST_TYPE;
                            stats.err_cost = 0;
                            let sub_s = get_mv_from_fullmv(&raw mut best_mv.as_fullmv);
                            c_assert!(
                                av1_is_subpelmv_in_range(&raw mut sms.mv_limits, sub_s) != 0,
                                c"av1_is_subpelmv_in_range(&ms_params.mv_limits, subpel_start_mv)",
                                c"upstream/aom/av1/encoder/tpl_model.c",
                                341,
                                c"motion_estimation"
                            );
                            (*cpi)
                                .mv_search_params
                                .find_fractional_mv_step
                                .expect("non-null")(
                                xd,
                                cm,
                                &raw mut sms,
                                sub_s,
                                &raw mut stats,
                                &raw mut best_mv.as_mv,
                                &raw mut dist,
                                &raw mut sse,
                                ptr::null_mut(),
                            ) as u32
                        };
                        RowFfiOut::Me(sme, best_mv)
                    }
                    RowFfi::InterCost(rf_idx, mut mv, use_sad) => {
                        let rf = (*td).src_ref_frame[rf_idx as usize];
                        assert!(!rf.is_null(), "null tpl src_ref_frame");
                        let (pred, p_st) = if u32::from((*cpi).sf.tpl_sf.subpel_force_stop)
                            != FULL_PEL
                        {
                            let rb = buf_2d {
                                buf: ptr::null_mut(),
                                buf0: (*rf).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
                                width: (*rf).c2rust_unnamed.c2rust_unnamed.y_width,
                                height: (*rf).c2rust_unnamed_0.c2rust_unnamed.y_height,
                                stride: (*rf).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                            };
                            let mut ip: InterPredParams = mem::zeroed();
                            av1_init_inter_params(
                                &raw mut ip,
                                self.bw,
                                self.bh,
                                self.mi_row * MI_SIZE,
                                self.mi_col * MI_SIZE,
                                0,
                                0,
                                (*xd).bd,
                                is_cur_buf_hbd(xd),
                                0,
                                &raw const (*td).sf,
                                &raw const rb,
                                av1_broadcast_interp_filter(EIGHTTAP_REGULAR),
                            );
                            ip.conv_params = get_conv_params(0, 0, (*xd).bd);
                            av1_enc_build_one_inter_predictor(
                                self.predictor,
                                self.bw,
                                &raw mut mv.as_mv,
                                &raw mut ip,
                            );
                            (self.predictor as *const u8, self.bw)
                        } else {
                            let st = (*rf).c2rust_unnamed_3.c2rust_unnamed.y_stride;
                            (
                                (*rf).c2rust_unnamed_4.c2rust_unnamed.y_buffer.offset(
                                    ((self.mi_row * MI_SIZE + i32::from(mv.as_mv.row >> 3)) * st
                                        + self.mi_col * MI_SIZE
                                        + i32::from(mv.as_mv.col >> 3))
                                        as isize,
                                ) as *const u8,
                                st,
                            )
                        };
                        RowFfiOut::Cost(if use_sad != 0 {
                            (*(*cpi).ppi).fn_ptr[self.bsize as usize]
                                .sdf
                                .expect("non-null")(
                                self.src_mb_buffer, self.src_stride, pred, p_st
                            ) as i32
                        } else {
                            satd(xd, pred, p_st)
                        })
                    }
                    RowFfi::SetSingleMbmi(rf_idx, mv) => {
                        assert!(
                            !(*xd).mi.is_null() && !(*(*xd).mi).is_null(),
                            "null tpl mbmi"
                        );
                        let m = *(*xd).mi;
                        (*m).ref_frame[0] = (rf_idx + LAST_FRAME) as MV_REFERENCE_FRAME;
                        (*m).mv[0].as_int = mv.as_int;
                        RowFfiOut::Unit
                    }
                    RowFfi::CompoundSearch(rf0, rf1, mv0, mv1) => {
                        assert!(
                            !(*xd).mi.is_null() && !(*(*xd).mi).is_null(),
                            "null tpl mbmi"
                        );
                        let (rfp, mbmi) = (
                            [(*td).src_ref_frame[rf0], (*td).src_ref_frame[rf1]],
                            *(*xd).mi,
                        );
                        assert!(!rfp[0].is_null() && !rfp[1].is_null(), "null tpl comp ref");
                        (*mbmi).ref_frame[0] = (rf0 as i32 + LAST_FRAME) as MV_REFERENCE_FRAME;
                        (*mbmi).ref_frame[1] = (rf1 as i32 + LAST_FRAME) as MV_REFERENCE_FRAME;
                        (*mbmi).mode = NEW_NEWMV as PREDICTION_MODE;
                        let (rft, rmi) = (
                            av1_ref_frame_type((&raw const (*mbmi).ref_frame).cast()) as usize,
                            usize::from((*mbmi).ref_mv_idx()),
                        );
                        (*self.x).mbmi_ext.ref_mv_stack[rft][rmi].this_mv = mv0;
                        (*self.x).mbmi_ext.ref_mv_stack[rft][rmi].comp_mv = mv1;
                        let mut yv12_mb: [[buf_2d; 3]; 2] = mem::zeroed();
                        for i in 0..2 {
                            av1_setup_pred_block(
                                xd,
                                yv12_mb[i].as_mut_ptr(),
                                rfp[i],
                                (*xd).block_ref_scale_factors[i],
                                (*xd).block_ref_scale_factors[i],
                                MAX_MB_PLANE,
                            );
                            for p in 0..MAX_MB_PLANE as usize {
                                (*xd).plane[p].pre[i] = yv12_mb[i][p];
                            }
                        }
                        let (mut tmv, mut rmv) = ([mv0, mv1], 0i32);
                        av1_joint_motion_search(
                            cpi,
                            self.x,
                            self.bsize,
                            tmv.as_mut_ptr(),
                            ptr::null(),
                            0,
                            &raw mut rmv,
                            i32::from((*cpi).sf.mv_sf.disable_second_mv == 0),
                            NUM_JOINT_ME_REFINE_ITER,
                            true,
                        );
                        let k = av1_broadcast_interp_filter(EIGHTTAP_REGULAR);
                        for r0 in 0..2 {
                            let rf = rfp[r0];
                            let rb = buf_2d {
                                buf: ptr::null_mut(),
                                buf0: (*rf).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
                                width: (*rf).c2rust_unnamed.c2rust_unnamed.y_width,
                                height: (*rf).c2rust_unnamed_0.c2rust_unnamed.y_height,
                                stride: (*rf).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                            };
                            let mut ip: InterPredParams = mem::zeroed();
                            av1_init_inter_params(
                                &raw mut ip,
                                self.bw,
                                self.bh,
                                self.mi_row * MI_SIZE,
                                self.mi_col * MI_SIZE,
                                0,
                                0,
                                (*xd).bd,
                                is_cur_buf_hbd(xd),
                                0,
                                &raw const (*td).sf,
                                &raw const rb,
                                k,
                            );
                            av1_init_comp_mode(&raw mut ip);
                            ip.conv_params = get_conv_params_no_round(
                                r0 as i32,
                                0,
                                (*xd).tmp_conv_dst,
                                MAX_SB_SIZE,
                                1,
                                (*xd).bd,
                            );
                            av1_enc_build_one_inter_predictor(
                                self.predictor,
                                self.bw,
                                &raw mut tmv[r0].as_mv,
                                &raw mut ip,
                            );
                        }
                        RowFfiOut::Comp(satd(xd, self.predictor, self.bw), tmv)
                    }
                    RowFfi::SetCompMbmi(r0, r1) => {
                        assert!(
                            !(*xd).mi.is_null() && !(*(*xd).mi).is_null(),
                            "null tpl mbmi"
                        );
                        let m = *(*xd).mi;
                        (*m).ref_frame[0] = (r0 + LAST_FRAME) as MV_REFERENCE_FRAME;
                        (*m).ref_frame[1] = (r1 + LAST_FRAME) as MV_REFERENCE_FRAME;
                        RowFfiOut::Unit
                    }
                    RowFfi::SetBestMvs(mvs) => {
                        assert!(
                            !(*xd).mi.is_null() && !(*(*xd).mi).is_null(),
                            "null tpl mbmi"
                        );
                        let m = *(*xd).mi;
                        (*m).mv[0].as_int = mvs[0].as_int;
                        (*m).mv[1].as_int = mvs[1].as_int;
                        RowFfiOut::Unit
                    }
                    RowFfi::PadChroma => {
                        let np = if (*cpi).sf.tpl_sf.use_y_only_rate_distortion != 0 {
                            1
                        } else {
                            av1_num_planes(cm)
                        };
                        for pl in 1..np as usize {
                            let (pd, st) = (&raw const (*xd).plane[pl], self.rec_stride_pool[pl]);
                            let dst = self.rec_buffer_pool[pl].offset(
                                (((self.mi_row * MI_SIZE) >> (*pd).subsampling_y) * st
                                    + ((self.mi_col * MI_SIZE) >> (*pd).subsampling_x))
                                    as isize,
                            );
                            let bh_uv = self.bh >> (*pd).subsampling_y;
                            if is_cur_buf_hbd(xd) != 0 {
                                let d16 = CONVERT_TO_SHORTPTR(dst);
                                let pad = *d16.offset(((bh_uv - 1) * st - 1) as isize);
                                for i in 0..bh_uv {
                                    *d16.offset(((bh_uv + i) * st - 1) as isize) = pad;
                                }
                            } else {
                                let pad = *dst.offset(((bh_uv - 1) * st - 1) as isize);
                                for i in 0..bh_uv {
                                    *dst.offset(((bh_uv + i) * st - 1) as isize) = pad;
                                }
                            }
                        }
                        RowFfiOut::Unit
                    }
                    RowFfi::RdPlane(ref_spec, best_mode, do_recon, plane) => {
                        if plane > 0 && (*cpi).sf.tpl_sf.use_y_only_rate_distortion != 0 {
                            return RowFfiOut::Rd(None);
                        }
                        let (p_idx, is_comp) =
                            (plane as usize, i32::from(u32::from(best_mode) == NEW_NEWMV));
                        let rps: [*const YV12_BUFFER_CONFIG; 2] = match ref_spec {
                            core::RdRefSpec::Intra => [ptr::null(), ptr::null()],
                            core::RdRefSpec::SingleSrc(r) => {
                                [(*td).src_ref_frame[r as usize], ptr::null()]
                            }
                            core::RdRefSpec::SingleRec(r) => {
                                [(*td).ref_frame[r as usize], ptr::null()]
                            }
                            core::RdRefSpec::CompSrc(a, b) => {
                                [(*td).src_ref_frame[a], (*td).src_ref_frame[b]]
                            }
                            core::RdRefSpec::CompRecSrc(a, b) => {
                                [(*td).ref_frame[a], (*td).src_ref_frame[b]]
                            }
                            core::RdRefSpec::CompSrcRec(a, b) => {
                                [(*td).src_ref_frame[a], (*td).ref_frame[b]]
                            }
                            core::RdRefSpec::CompRec(a, b) => {
                                [(*td).ref_frame[a], (*td).ref_frame[b]]
                            }
                        };
                        let (ss_x, ss_y, cb, dst_st) = (
                            (*xd).plane[p_idx].subsampling_x,
                            (*xd).plane[p_idx].subsampling_y,
                            (*xd).cur_buf,
                            self.rec_stride_pool[p_idx],
                        );
                        let src_st = if plane == 0 {
                            (*cb).c2rust_unnamed_3.c2rust_unnamed.y_stride
                        } else {
                            (*cb).c2rust_unnamed_3.c2rust_unnamed.uv_stride
                        };
                        let (bw_p, bh_p, tx_p, pix_num, shift, d_off, s_off) =
                            core::compute_rd_plane_geom(
                                self.tx_size,
                                ss_x,
                                ss_y,
                                self.mi_row,
                                self.mi_col,
                                dst_st,
                                src_st,
                            );
                        let (dst_buf, src_buf, k) = (
                            self.rec_buffer_pool[p_idx].offset(d_off),
                            (*cb).c2rust_unnamed_4.buffers[p_idx].offset(s_off),
                            av1_broadcast_interp_filter(EIGHTTAP_REGULAR),
                        );
                        for r0 in 0..(1 + is_comp) {
                            if is_inter_mode(best_mode) == 0 {
                                let seq = (*cm).seq_params;
                                assert!(!seq.is_null(), "tpl RdPlane null seq_params");
                                av1_predict_intra_block(
                                    xd,
                                    (*seq).sb_size,
                                    i32::from((*seq).enable_intra_edge_filter),
                                    bw_p,
                                    bh_p,
                                    tx_p,
                                    best_mode,
                                    0,
                                    0,
                                    FILTER_INTRA_MODES as FILTER_INTRA_MODE,
                                    dst_buf,
                                    dst_st,
                                    dst_buf,
                                    dst_st,
                                    0,
                                    0,
                                    plane,
                                );
                            } else {
                                let (mut bmv, rf) =
                                    ((**(*xd).mi).mv[r0 as usize], rps[r0 as usize]);
                                assert!(!rf.is_null(), "null tpl rd ref");
                                let rb = buf_2d {
                                    buf: ptr::null_mut(),
                                    buf0: (*rf).c2rust_unnamed_4.buffers[p_idx],
                                    width: (*rf).c2rust_unnamed.widths[usize::from(plane != 0)],
                                    height: (*rf).c2rust_unnamed_0.heights[usize::from(plane != 0)],
                                    stride: (*rf).c2rust_unnamed_3.strides[usize::from(plane != 0)],
                                };
                                let mut ip: InterPredParams = mem::zeroed();
                                av1_init_inter_params(
                                    &raw mut ip,
                                    bw_p,
                                    bh_p,
                                    (self.mi_row * MI_SIZE) >> ss_y,
                                    (self.mi_col * MI_SIZE) >> ss_x,
                                    ss_x,
                                    ss_y,
                                    (*xd).bd,
                                    is_cur_buf_hbd(xd),
                                    0,
                                    (*xd).block_ref_scale_factors[0],
                                    &raw const rb,
                                    k,
                                );
                                if is_comp != 0 {
                                    av1_init_comp_mode(&raw mut ip);
                                }
                                ip.conv_params = get_conv_params_no_round(
                                    r0,
                                    plane,
                                    (*xd).tmp_conv_dst,
                                    MAX_SB_SIZE,
                                    is_comp,
                                    (*xd).bd,
                                );
                                av1_enc_build_one_inter_predictor(
                                    dst_buf,
                                    dst_st,
                                    &raw mut bmv.as_mv,
                                    &raw mut ip,
                                );
                            }
                        }
                        c_assert!(
                            bh_p >= 4 && bw_p >= 4,
                            c"rows >= 4 && cols >= 4",
                            c"upstream/aom/av1/encoder/tpl_model.c",
                            220,
                            c"tpl_subtract_block"
                        );
                        let (bd, sd, cf, qc, dqc) = (
                            get_bit_depth_info(xd),
                            (*self.tpl_tmp_buffers).src_diff,
                            (*self.tpl_tmp_buffers).coeff,
                            (*self.tpl_tmp_buffers).qcoeff,
                            (*self.tpl_tmp_buffers).dqcoeff,
                        );
                        if bd.use_highbitdepth_buf != 0 {
                            aom_highbd_subtract_block.expect("non-null")(
                                bh_p,
                                bw_p,
                                sd,
                                bw_p as isize,
                                src_buf,
                                src_st as isize,
                                dst_buf,
                                dst_st as isize,
                            );
                        } else {
                            aom_subtract_block.expect("non-null")(
                                bh_p,
                                bw_p,
                                sd,
                                bw_p as isize,
                                src_buf,
                                src_st as isize,
                                dst_buf,
                                dst_st as isize,
                            );
                        }
                        av1_quick_txfm(0, tx_p, bd, sd, bw_p, cf);
                        let so = (&raw const av1_scan_orders)
                            .cast::<[SCAN_ORDER; 16]>()
                            .offset(tx_p as isize)
                            .cast::<SCAN_ORDER>()
                            .offset(DCT_DCT as isize);
                        let (mut qp, mut eob, mut sse) = (mem::zeroed::<QUANT_PARAM>(), 0u16, 0i64);
                        av1_setup_quant(tx_p, 0, AV1_XFORM_QUANT_FP as i32, 0, &raw mut qp);
                        let p0 = (&raw const (*self.x).plane).cast::<MACROBLOCK_PLANE>();
                        let re = if is_cur_buf_hbd(xd) != 0 {
                            av1_highbd_quantize_fp_facade(
                                cf,
                                pix_num as isize,
                                p0,
                                qc,
                                dqc,
                                &raw mut eob,
                                so,
                                &raw mut qp,
                            );
                            (av1_highbd_block_error.expect("non-null")(
                                cf,
                                dqc,
                                pix_num as isize,
                                &raw mut sse,
                                (*xd).bd,
                            ) >> shift)
                                .max(1)
                        } else {
                            av1_quantize_fp_facade(
                                cf,
                                pix_num as isize,
                                p0,
                                qc,
                                dqc,
                                &raw mut eob,
                                so,
                                &raw mut qp,
                            );
                            (av1_block_error.expect("non-null")(
                                cf,
                                dqc,
                                pix_num as isize,
                                &raw mut sse,
                            ) >> shift)
                                .max(1)
                        };
                        sse = (sse >> shift).max(1);
                        c_assert!(
                            pix_num >= usize::from(eob),
                            c"(1 << num_pels_log2_lookup[txsize_to_bsize[tx_size]]) >= eob",
                            c"upstream/aom/av1/encoder/tpl_model.c",
                            249,
                            c"rate_estimator"
                        );
                        let rate = core::rate_estimator(
                            slice::from_raw_parts(qc, pix_num),
                            slice::from_raw_parts((*so).scan, pix_num),
                            usize::from(eob),
                        );
                        if do_recon != 0 {
                            av1_inverse_transform_block(
                                xd,
                                dqc,
                                0,
                                DCT_DCT as TX_TYPE,
                                tx_p,
                                dst_buf,
                                dst_st,
                                i32::from(eob),
                                0,
                            );
                        }
                        RowFfiOut::Rd(Some((rate, re, sse)))
                    }
                    RowFfi::FinishBlock(mw, mh, s_idx, stats) => {
                        assert!(!(*xd).mi.is_null(), "null tpl xd.mi");
                        let (mi_st, mbmi) = ((*cm).mi_params.mi_stride, *(*xd).mi);
                        let (mx, my) = (
                            ((*xd).mb_to_right_edge >> (3 + MI_SIZE_LOG2)) + mw,
                            ((*xd).mb_to_bottom_edge >> (3 + MI_SIZE_LOG2)) + mh,
                        );
                        for idy in 0..mh.min(my) {
                            for idx in 0..mw.min(mx) {
                                *(*xd).mi.offset((idx + idy * mi_st) as isize) = mbmi;
                            }
                        }
                        let tf = (*td).tpl_frame.offset((*td).frame_idx as isize);
                        assert!(!(*tf).tpl_stats_ptr.is_null(), "null tpl_stats_ptr");
                        (*tf).tpl_stats_ptr.add(s_idx).write(stats);
                        RowFfiOut::Unit
                    }
                }
            }
        }
    }

    impl core::TplRowHost for RawTplRowHost<'_> {
        fn sync_op(&mut self, write: bool, tplb_row: i32, tplb_col: i32, cols: i32) -> bool {
            matches!(
                self.row_ffi(RowFfi::Sync(write, tplb_row, tplb_col, cols)),
                RowFfiOut::Bool(true)
            )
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
            let RowFfiOut::Begin {
                up,
                left,
                has_ur,
                mi_row_end,
                use_pred_sad,
                prune_intra,
                ducky,
                allow_comp,
                prev_arf_disp,
                skip_alike,
                prune_start,
                bml,
                ts_stride,
                valid_refs,
                same_src_rec,
            } = self.row_ffi(RowFfi::BeginBlock(
                mi_row,
                mi_col,
                mi_width,
                mi_height,
                bsize,
                tx_size,
                border_in_pixels,
            ))
            else {
                unreachable!()
            };
            self.block_active = true;
            let mut neighbor_mvs = [[int_mv { as_int: 0 }; 3]; 7];
            for r in 0..INTER_REFS_PER_FRAME as usize {
                if valid_refs[r] {
                    if up {
                        if let RowFfiOut::Mv(v) = self.row_ffi(RowFfi::ReadNeighborMv(
                            core::tpl_ptr_pos(mi_row - mi_height, mi_col, ts_stride, bml),
                            r,
                        )) {
                            neighbor_mvs[r][0] = v;
                        }
                    }
                    if left {
                        if let RowFfiOut::Mv(v) = self.row_ffi(RowFfi::ReadNeighborMv(
                            core::tpl_ptr_pos(mi_row, mi_col - mi_width, ts_stride, bml),
                            r,
                        )) {
                            neighbor_mvs[r][1] = v;
                        }
                    }
                    if has_ur {
                        if let RowFfiOut::Mv(v) = self.row_ffi(RowFfi::ReadNeighborMv(
                            core::tpl_ptr_pos(
                                mi_row - mi_height,
                                mi_col + mi_width,
                                ts_stride,
                                bml,
                            ),
                            r,
                        )) {
                            neighbor_mvs[r][2] = v;
                        }
                    }
                }
            }
            core::TplBlockCtx {
                up_available: up,
                left_available: left,
                mi_row_end,
                use_pred_sad,
                prune_intra_modes: prune_intra,
                use_ducky_encode: ducky,
                allow_compound_pred: allow_comp,
                prev_gop_arf_disp_order: prev_arf_disp,
                skip_alike_starting_mv: skip_alike,
                prune_starting_mv: prune_start,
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
                    match self.row_ffi(RowFfi::IntraCost(mode, use_pred_sad)) {
                        RowFfiOut::Cost(c) => core::TplBlockEvalOut::Cost(c),
                        _ => unreachable!(),
                    }
                }
                core::TplBlockEval::ResetMbmiIntra => {
                    self.row_ffi(RowFfi::ResetMbmiIntra);
                    core::TplBlockEvalOut::Unit
                }
                core::TplBlockEval::PruneMvSad { rf_u, mv } => {
                    assert!(rf_u < INTER_REFS_PER_FRAME as usize, "tpl ref_idx OOB");
                    match self.row_ffi(RowFfi::PruneMvSad(rf_u, mv)) {
                        RowFfiOut::Cost(c) => core::TplBlockEvalOut::Cost(c),
                        _ => unreachable!(),
                    }
                }
                core::TplBlockEval::MotionEst { rf_u, center_mv } => {
                    assert!(rf_u < INTER_REFS_PER_FRAME as usize, "tpl ref_idx OOB");
                    match self.row_ffi(RowFfi::MotionEst(rf_u, center_mv)) {
                        RowFfiOut::Me(s, m) => core::TplBlockEvalOut::Me(s, m),
                        _ => unreachable!(),
                    }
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
                    match self.row_ffi(RowFfi::InterCost(rf_idx, mv, use_pred_sad)) {
                        RowFfiOut::Cost(c) => core::TplBlockEvalOut::Cost(c),
                        _ => unreachable!(),
                    }
                }
                core::TplBlockEval::SetSingleBestMbmi { rf_idx, mv } => {
                    assert!(
                        (0..INTER_REFS_PER_FRAME).contains(&rf_idx),
                        "tpl ref_idx OOB"
                    );
                    self.row_ffi(RowFfi::SetSingleMbmi(rf_idx, mv));
                    core::TplBlockEvalOut::Unit
                }
                core::TplBlockEval::CompoundSearch { rf0, rf1, mv0, mv1 } => {
                    assert!(
                        rf0 < INTER_REFS_PER_FRAME as usize && rf1 < INTER_REFS_PER_FRAME as usize,
                        "tpl comp ref_idx OOB"
                    );
                    match self.row_ffi(RowFfi::CompoundSearch(rf0, rf1, mv0, mv1)) {
                        RowFfiOut::Comp(c, m) => core::TplBlockEvalOut::Comp(c, m),
                        _ => unreachable!(),
                    }
                }
                core::TplBlockEval::SetCompBestMbmi { r0, r1 } => {
                    assert!(
                        (0..INTER_REFS_PER_FRAME).contains(&r0)
                            && (0..INTER_REFS_PER_FRAME).contains(&r1),
                        "tpl comp ref_idx OOB"
                    );
                    self.row_ffi(RowFfi::SetCompMbmi(r0, r1));
                    core::TplBlockEvalOut::Unit
                }
                core::TplBlockEval::SetBestMvs(mvs) => {
                    self.row_ffi(RowFfi::SetBestMvs(mvs));
                    core::TplBlockEvalOut::Unit
                }
                core::TplBlockEval::PadD203Chroma => {
                    self.row_ffi(RowFfi::PadChroma);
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
            match ref_spec {
                core::RdRefSpec::SingleSrc(r) | core::RdRefSpec::SingleRec(r) => {
                    assert!((0..INTER_REFS_PER_FRAME).contains(&r), "tpl rd ref OOB")
                }
                core::RdRefSpec::CompSrc(a, b)
                | core::RdRefSpec::CompRecSrc(a, b)
                | core::RdRefSpec::CompSrcRec(a, b)
                | core::RdRefSpec::CompRec(a, b) => assert!(
                    a < INTER_REFS_PER_FRAME as usize && b < INTER_REFS_PER_FRAME as usize,
                    "tpl rd comp ref OOB"
                ),
                core::RdRefSpec::Intra => {}
            }
            match self.row_ffi(RowFfi::RdPlane(ref_spec, best_mode, do_recon, plane)) {
                RowFfiOut::Rd(v) => v,
                _ => unreachable!(),
            }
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
            self.row_ffi(RowFfi::FinishBlock(mi_width, mi_height, s_idx, stats));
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

    enum SetupFfi<'a> {
        ReadTplMeta,
        InitTplStats,
        ConfigBufUpdates(FRAME_TYPE, FRAME_UPDATE_TYPE, FRAME_UPDATE_TYPE, bool),
        ComputeVbrQ(f64, f64, aom_bit_depth_t),
        InitRefSlots(FRAME_TYPE, &'a mut [RefFrameMapPair; 8]),
        BindFrame {
            is_extend: bool,
            gf_index: i32,
            disp_or_la: i32,
            is_overlay: bool,
            proc_cnt: usize,
            leaf_q: i32,
            fp_copy: &'a EncodeFrameParams,
            ut: FRAME_UPDATE_TYPE,
            is_non_ref: bool,
            layer_depth: i32,
            max_layer_depth: i32,
            rmp: &'a mut [RefFrameMapPair; 8],
            rpm: &'a mut [i32; 8],
        },
        PrepareDispenser(i32, FRAME_TYPE, f64),
        RunFrameDispenser(i32, i32, i32),
        SynthRead(i32, i32),
        SynthDims(i32),
        SynthAccum(i32, usize, i64, i64),
        SynthMeta(i32),
        FinishAndRestore(FRAME_UPDATE_TYPE, FRAME_TYPE, i32, RefreshFrameInfo, bool),
        FrameImportance(i32),
        SetupBuffers(i32, i32, i32, i32, i32),
        StoreTxfmList(*mut TplTxfmStats),
        AllocRecFrame(usize, *mut TplDepStats, i32, i32, i32, i32),
        AllocPrevArf(i32, i32, i32, i32),
    }

    enum SetupFfiOut {
        Unit,
        Bool(bool),
        I32(i32),
        F64(f64),
        TplMeta(aom_bit_depth_t, u8, u8),
        SynthMeta(i32, u8, [i32; 8]),
        SynthBlock(TplDepStats, [FULLPEL_MV; 2]),
        Dims(i32, i32, i32),
        BufSetup(i32),
    }

    impl<'a> RawTplSetupHost<'a> {
        // SAFETY: caller guarantees `cpi` (if non-null) and `ppi` (either `(*cpi).ppi` or explicit)
        // are valid on the exclusive main thread for `'a`.
        pub(super) unsafe fn new(cpi: *mut AV1_COMP) -> Self {
            Self {
                cpi,
                ppi: (*cpi).ppi,
                _marker: PhantomData,
            }
        }

        // SAFETY: caller guarantees `ppi` and `mi_params` are valid on the main thread with
        // an active `ppi->error.setjmp` handler.
        pub(super) unsafe fn setup_buffers(
            ppi: *mut AV1_PRIMARY,
            mi_params: *mut CommonModeInfoParams,
            width: i32,
            height: i32,
            byte_alignment: i32,
            lag_in_frames: i32,
        ) {
            let mut h = Self {
                cpi: (*ppi).cpi,
                ppi,
                _marker: PhantomData,
            };
            let (mi_rows, mi_cols) = ((*mi_params).mi_rows, (*mi_params).mi_cols);
            h.setup_buffers_safe(
                mi_rows,
                mi_cols,
                width,
                height,
                byte_alignment,
                lag_in_frames,
            );
        }

        fn with_cpi_gf_mut<R>(
            &mut self,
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

        fn setup_buffers_safe(
            &mut self,
            mi_rows: i32,
            mi_cols: i32,
            width: i32,
            height: i32,
            byte_alignment: i32,
            lag_in_frames: i32,
        ) {
            let (border, tpl_w, tpl_h) = core::compute_tpl_buffer_dims(mi_rows, mi_cols, 2, 16);
            let SetupFfiOut::BufSetup(setjmp) = self.setup_ffi(SetupFfi::SetupBuffers(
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
            self.setup_ffi(SetupFfi::StoreTxfmList(txfm));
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
                self.setup_ffi(SetupFfi::AllocRecFrame(
                    f,
                    pool,
                    width,
                    height,
                    border,
                    byte_alignment,
                ));
            }
            self.setup_ffi(SetupFfi::AllocPrevArf(
                width,
                height,
                border,
                byte_alignment,
            ));
        }

        fn setup_ffi(&self, act: SetupFfi<'_>) -> SetupFfiOut {
            // SAFETY: exclusive main thread with valid `cpi`/`ppi`; raw projections on
            // `tpl_data.tpl_stats_buffer` preserve `tpl_frame` self-pointer provenance.
            unsafe {
                let (cpi, ppi) = (self.cpi, self.ppi);
                let td = &raw mut (*ppi).tpl_data;
                let tf_base = (*td).tpl_frame;
                match act {
                    SetupFfi::ReadTplMeta => {
                        assert!(
                            !(*cpi).common.seq_params.is_null(),
                            "tpl ReadTplMeta null seq_params"
                        );
                        SetupFfiOut::TplMeta(
                            (*(*cpi).common.seq_params).bit_depth,
                            (*td).tpl_bsize_1d,
                            (*td).tpl_stats_block_mis_log2,
                        )
                    }
                    SetupFfi::InitTplStats => {
                        av1_init_tpl_stats(td);
                        SetupFfiOut::Unit
                    }
                    SetupFfi::ConfigBufUpdates(ft, ut, rbs, write_rf) => {
                        (*cpi).common.current_frame.frame_type = ft;
                        let mut rf: RefreshFrameInfo = mem::zeroed();
                        av1_configure_buffer_updates(cpi, &raw mut rf, ut, rbs, 0);
                        if write_rf {
                            (*cpi).refresh_frame = rf;
                        }
                        SetupFfiOut::Unit
                    }
                    SetupFfi::ComputeVbrQ(qv, qr, bd) => {
                        SetupFfiOut::I32(av1_compute_qdelta(&raw mut (*cpi).rc, qv, qv * qr, bd))
                    }
                    SetupFfi::InitRefSlots(ft, rmp) => {
                        assert!(!tf_base.is_null(), "tpl InitRefSlots null tpl_frame");
                        let cm = &raw mut (*cpi).common;
                        init_ref_map_pair(cpi, rmp.as_mut_ptr());
                        let mut has_prev = false;
                        for i in 0..REF_FRAMES as usize {
                            let s = tf_base.offset(-(i as isize) - 1);
                            if u32::from(ft) == KEY_FRAME {
                                (*s).gf_picture = ptr::null();
                                (*s).rec_picture = ptr::null_mut();
                                (*s).frame_display_index = 0;
                            } else {
                                let rb = (*cm).ref_frame_map[i];
                                assert!(!rb.is_null(), "tpl InitRefSlots null ref_frame_map");
                                if i64::from((*rb).display_order_hint)
                                    == (*td).prev_gop_arf_disp_order
                                {
                                    (*s).gf_picture = &raw const (*td).prev_gop_arf_src;
                                    (*s).rec_picture = &raw mut (*td).prev_gop_arf_tpl_recon;
                                    has_prev = true;
                                } else {
                                    (*s).gf_picture = &raw const (*rb).buf;
                                    (*s).rec_picture = &raw mut (*rb).buf;
                                }
                                (*s).frame_display_index = (*rb).display_order_hint;
                            }
                        }
                        if u32::from(ft) != KEY_FRAME && !has_prev {
                            (*td).prev_gop_arf_disp_order = -1;
                        }
                        SetupFfiOut::Unit
                    }
                    SetupFfi::BindFrame {
                        is_extend,
                        gf_index,
                        disp_or_la,
                        is_overlay,
                        proc_cnt,
                        leaf_q,
                        fp_copy,
                        ut,
                        is_non_ref,
                        layer_depth,
                        max_layer_depth,
                        rmp,
                        rpm,
                    } => {
                        assert!(
                            !tf_base.is_null()
                                && !(*ppi).lookahead.is_null()
                                && (0..MAX_TPL_FRAME_IDX).contains(&gf_index)
                                && (is_overlay && !is_extend
                                    || proc_cnt < MAX_LAG_BUFFERS as usize),
                            "tpl BindFrame index OOB"
                        );
                        let cm = &raw mut (*cpi).common;
                        let buf = av1_lookahead_peek(
                            (*ppi).lookahead,
                            disp_or_la,
                            (*cpi).compressor_stage,
                        );
                        if buf.is_null() {
                            return SetupFfiOut::Bool(false);
                        }
                        let tf = tf_base.offset(gf_index as isize);
                        if is_extend {
                            (*tf).gf_picture = &raw const (*buf).img;
                            (*tf).rec_picture = (&raw mut (*td).tpl_rec_pool)
                                .cast::<YV12_BUFFER_CONFIG>()
                                .add(proc_cnt);
                            (*tf).tpl_stats_ptr = (*td).tpl_stats_pool[proc_cnt];
                            (*ppi).gf_group.update_type[gf_index as usize] =
                                LF_UPDATE as FRAME_UPDATE_TYPE;
                            (*ppi).gf_group.q_val[gf_index as usize] = leaf_q;
                        } else {
                            let mut fd = FRAME_DIFF { sum: 0, sse: 0 };
                            let tb = av1_tf_info_get_filtered_buf(
                                &raw mut (*ppi).tf_info,
                                gf_index,
                                &raw mut fd,
                            );
                            (*tf).gf_picture = if tb.is_null() {
                                &raw const (*buf).img
                            } else {
                                tb
                            };
                            c_assert!((*buf).display_idx == (*cpi).frame_index_set.show_frame_count + disp_or_la, c"buf->display_idx == cpi->frame_index_set.show_frame_count + lookahead_index", c"upstream/aom/av1/encoder/tpl_model.c", 1761, c"init_gop_frames_for_tpl");
                            if !is_overlay {
                                (*tf).rec_picture = (&raw mut (*td).tpl_rec_pool)
                                    .cast::<YV12_BUFFER_CONFIG>()
                                    .add(proc_cnt);
                                (*tf).tpl_stats_ptr = (*td).tpl_stats_pool[proc_cnt];
                            }
                        }
                        (*tf).frame_display_index =
                            (disp_or_la as u32).wrapping_add((*cm).current_frame.frame_number);
                        let (true_disp, mut remapped) =
                            ((*tf).frame_display_index as i32, [0i32; 8]);
                        av1_get_ref_frames(
                            rmp.as_mut_ptr(),
                            true_disp,
                            cpi,
                            gf_index,
                            0,
                            remapped.as_mut_ptr(),
                        );
                        let rmask = if !is_extend && is_non_ref {
                            0
                        } else {
                            av1_get_refresh_frame_flags(
                                cpi,
                                fp_copy,
                                ut,
                                gf_index,
                                true_disp,
                                rmp.as_mut_ptr(),
                            )
                        };
                        core::update_ref_map_after_bind(
                            av1_get_refresh_ref_frame_map(rmask),
                            rmask,
                            gf_index,
                            true_disp,
                            layer_depth,
                            max_layer_depth,
                            &remapped,
                            rmp,
                            rpm,
                            &mut (*tf).ref_map_index,
                            is_extend,
                        );
                        SetupFfiOut::Bool(true)
                    }
                    SetupFfi::PrepareDispenser(pq, ft, r0_adj) => {
                        let cm = &raw mut (*cpi).common;
                        assert!(
                            !(*cm).fc.is_null() && !(*cm).error.is_null(),
                            "tpl PrepareDispenser null fc or error"
                        );
                        (*ppi).p_rc.base_layer_qp = pq;
                        av1_init_tpl_stats(td);
                        if !tpl_alloc_temp_buffers(
                            &raw mut (*cpi).td.tpl_tmp_buffers,
                            (*td).tpl_bsize_1d,
                        ) {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_MEM_ERROR,
                                c"Error allocating tpl data".as_ptr(),
                            );
                        }
                        (*cpi).mt_info.tpl_row_mt.sync_read_ptr =
                            Some(av1_tpl_row_mt_sync_read_dummy);
                        (*cpi).mt_info.tpl_row_mt.sync_write_ptr =
                            Some(av1_tpl_row_mt_sync_write_dummy);
                        av1_setup_scale_factors_for_frame(
                            &raw mut (*cm).sf_identity,
                            (*cm).width,
                            (*cm).height,
                            (*cm).width,
                            (*cm).height,
                        );
                        if u32::from(ft) == KEY_FRAME {
                            av1_init_mv_probs(&mut *(*cm).fc);
                        }
                        av1_fill_mv_costs(
                            &raw mut (*(*cm).fc).nmvc,
                            i32::from((*cm).features.cur_frame_force_integer_mv),
                            i32::from((*cm).features.allow_high_precision_mv),
                            (*cpi).td.mb.mv_costs,
                        );
                        (*td).r0_adjust_factor = r0_adj;
                        SetupFfiOut::Unit
                    }
                    SetupFfi::RunFrameDispenser(fi_i, gop_len, pq) => {
                        assert!(
                            !tf_base.is_null() && (0..MAX_TPL_FRAME_IDX).contains(&fi_i),
                            "tpl RunFrameDispenser frame index OOB"
                        );
                        let (cm, gf, fi, tf) = (
                            &raw mut (*cpi).common,
                            &raw mut (*ppi).gf_group,
                            fi_i as usize,
                            tf_base.offset(fi_i as isize),
                        );
                        assert!(
                            !(*tf).gf_picture.is_null()
                                && !(*tf).rec_picture.is_null()
                                && !(*cm).seq_params.is_null(),
                            "tpl null gf_picture/rec_picture/seq_params"
                        );
                        let (this_f, ctd) = ((*tf).gf_picture, &raw mut (*cpi).td);
                        let (x, xd) = (&raw mut (*ctd).mb, &raw mut (*ctd).mb.e_mbd);
                        let rp = is_frame_eligible_for_ref_pruning(
                            gf,
                            (*cpi).sf.inter_sf.selective_ref_frame,
                            (*cpi).sf.tpl_sf.prune_ref_frames_in_tpl,
                            fi_i,
                        );
                        (*td).frame_idx = fi_i;
                        (*td).ref_frame = [ptr::null(); 7];
                        (*td).src_ref_frame = [ptr::null(); 7];
                        av1_tile_init(&raw mut (*xd).tile, cm, 0, 0);
                        let (cur_gi, w, h) = (
                            usize::from((*cpi).gf_frame_index),
                            (*this_f).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                            (*this_f).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                        );
                        av1_setup_scale_factors_for_frame(&raw mut (*td).sf, w, h, w, h);
                        (*xd).cur_buf = this_f;
                        let (mut rdisp, mut ord) =
                            ([0u32; 7], [ptr::null::<YV12_BUFFER_CONFIG>(); 7]);
                        for idx in 0..INTER_REFS_PER_FRAME as usize {
                            let rf = tf_base.offset((*tf).ref_map_index[idx] as isize);
                            (*td).ref_frame[idx] = (*rf).rec_picture;
                            (*td).src_ref_frame[idx] = (*rf).gf_picture;
                            rdisp[idx] = (*rf).frame_display_index;
                        }
                        for i in 0..INTER_REFS_PER_FRAME as usize {
                            ord[i] = (*td).ref_frame
                                [(i32::from(ref_frame_priority_order[i]) - 1) as usize];
                        }
                        let mut rflags = get_ref_frame_flags(
                            &raw mut (*cpi).sf,
                            is_one_pass_rt_params(cpi),
                            ord.as_mut_ptr(),
                            (*cpi).ext_flags.ref_frame_flags,
                        );
                        enforce_max_ref_frames(
                            cpi,
                            &raw mut rflags,
                            rdisp.as_mut_ptr(),
                            (*tf).frame_display_index,
                        );
                        for idx in 0..INTER_REFS_PER_FRAME as usize {
                            if (rflags & (1 << idx)) == 0 {
                                (*td).ref_frame[idx] = ptr::null();
                            } else if rp != 0 && fi_i < gop_len {
                                let refs = [
                                    (idx as i32 + 1) as MV_REFERENCE_FRAME,
                                    NONE_FRAME as MV_REFERENCE_FRAME,
                                ];
                                if prune_ref_by_selective_ref_frame(
                                    cpi,
                                    ptr::null(),
                                    refs.as_ptr(),
                                    rdisp.as_mut_ptr(),
                                ) != 0
                                {
                                    (*td).ref_frame[idx] = ptr::null();
                                }
                            }
                        }
                        let mut mbmi: MB_MODE_INFO = mem::zeroed();
                        let mut mbmi_ptr: *mut MB_MODE_INFO = &raw mut mbmi;
                        (*xd).mi = &raw mut mbmi_ptr;
                        (*xd).block_ref_scale_factors = [&raw const (*td).sf; 2];
                        let base_q = if (*cpi).use_ducky_encode != 0 {
                            (*gf).q_val[fi]
                        } else {
                            pq
                        };
                        let rdm = av1_compute_rd_mult(
                            base_q,
                            (*(*cm).seq_params).bit_depth,
                            (*gf).update_type[cur_gi],
                            (*gf).layer_depth[cur_gi].min(6),
                            ((*ppi).p_rc.gfu_boost / 100).min(15),
                            (*cm).current_frame.frame_type,
                            (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
                            is_stat_consumption_stage(cpi),
                            (*cpi).oxcf.tune_cfg.tuning,
                            (*cpi).oxcf.mode,
                        )
                        .max(1);
                        av1_set_error_per_bit(&raw mut (*x).errorperbit, rdm);
                        av1_set_sad_per_bit(cpi, &raw mut (*x).sadperbit, base_q);
                        (*tf).is_valid = 1;
                        (*cm).quant_params.base_qindex = base_q;
                        av1_frame_init_quantizer(cpi);
                        let bd_i = get_bit_depth_info(xd);
                        (*tf).base_rdmult = if (*cpi).use_ducky_encode != 0 {
                            (*gf).rdmult_val[fi]
                        } else {
                            av1_compute_rd_mult_based_on_qindex(
                                bd_i.bit_depth as aom_bit_depth_t,
                                (*gf).update_type[cur_gi],
                                base_q,
                                (*cpi).oxcf.tune_cfg.tuning,
                                (*cpi).oxcf.mode,
                            ) / 6
                        };
                        av1_init_tpl_txfm_stats(&raw mut (*ctd).tpl_txfm_stats);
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
                        let ld_th = if (*cpi).sf.tpl_sf.use_sad_for_mode_decision == 1 {
                            5
                        } else {
                            0
                        };
                        (*tf).use_pred_sad = i32::from(
                            (*cpi).sf.tpl_sf.use_sad_for_mode_decision != 0
                                && u32::from((*gf).update_type[cur_gi]) != KF_UPDATE
                                && (*gf).layer_depth[fi] >= ld_th,
                        );
                        if (*cpi).mt_info.num_workers > 1 {
                            (*cpi).mt_info.tpl_row_mt.sync_read_ptr =
                                Some(av1_tpl_row_mt_sync_read);
                            (*cpi).mt_info.tpl_row_mt.sync_write_ptr =
                                Some(av1_tpl_row_mt_sync_write);
                            av1_mc_flow_dispenser_mt(cpi);
                        } else {
                            let bsize = convert_length_to_bsize(i32::from((*td).tpl_bsize_1d));
                            let (tx_s, mh, mrs) = (
                                core::tx_size_for_bsize(bsize),
                                i32::from(mi_size_high[bsize as usize]),
                                (*cm).mi_params.mi_rows,
                            );
                            let mut mr = 0i32;
                            while mr < mrs {
                                av1_set_mv_row_limits(
                                    &raw const (*cm).mi_params,
                                    &raw mut (*x).mv_limits,
                                    mr,
                                    mh,
                                    (*td).border_in_pixels,
                                );
                                (*xd).mb_to_top_edge = -(mr * 32);
                                (*xd).mb_to_bottom_edge = (mrs - mh - mr) * 32;
                                av1_mc_flow_dispenser_row(
                                    cpi,
                                    &raw mut (*ctd).tpl_txfm_stats,
                                    &raw mut (*ctd).tpl_tmp_buffers,
                                    x,
                                    mr,
                                    bsize,
                                    tx_s,
                                );
                                mr += mh;
                            }
                        }
                        aom_extend_frame_borders_c(
                            (*tf).rec_picture,
                            if (*cpi).sf.tpl_sf.use_y_only_rate_distortion != 0 {
                                1
                            } else {
                                av1_num_planes(cm)
                            },
                        );
                        SetupFfiOut::Unit
                    }
                    SetupFfi::SynthMeta(fi) => {
                        assert!(
                            !tf_base.is_null()
                                && fi >= -(REF_FRAMES as i32) - 1
                                && fi < MAX_TPL_FRAME_IDX,
                            "tpl SynthMeta frame index OOB"
                        );
                        let cf = tf_base.offset(fi as isize);
                        SetupFfiOut::SynthMeta(
                            (*tf_base).stride,
                            (*td).tpl_stats_block_mis_log2,
                            (*cf).ref_map_index,
                        )
                    }
                    SetupFfi::SynthRead(fi, pos) => {
                        assert!(
                            !tf_base.is_null()
                                && fi >= -(REF_FRAMES as i32) - 1
                                && fi < MAX_TPL_FRAME_IDX,
                            "tpl SynthRead frame index OOB"
                        );
                        let tf = tf_base.offset(fi as isize);
                        let cap = ((*tf).height * (*tf).stride).max(0) as usize;
                        assert!(
                            !(*tf).tpl_stats_ptr.is_null() && pos >= 0 && (pos as usize) < cap,
                            "tpl SynthRead pos OOB"
                        );
                        let s = *(*tf).tpl_stats_ptr.offset(pos as isize);
                        let f0 = if s.ref_frame_index[0] >= 0 {
                            get_fullmv_from_mv(&raw const s.mv[s.ref_frame_index[0] as usize].as_mv)
                        } else {
                            FULLPEL_MV { row: 0, col: 0 }
                        };
                        let f1 = if s.ref_frame_index[1] >= 0 {
                            get_fullmv_from_mv(&raw const s.mv[s.ref_frame_index[1] as usize].as_mv)
                        } else {
                            FULLPEL_MV { row: 0, col: 0 }
                        };
                        SetupFfiOut::SynthBlock(s, [f0, f1])
                    }
                    SetupFfi::SynthDims(rmi) => {
                        assert!(
                            !tf_base.is_null()
                                && rmi >= -(REF_FRAMES as i32) - 1
                                && rmi < MAX_TPL_FRAME_IDX,
                            "tpl SynthDims frame index OOB"
                        );
                        let rtf = tf_base.offset(rmi as isize);
                        SetupFfiOut::Dims((*rtf).mi_rows, (*rtf).mi_cols, (*rtf).stride)
                    }
                    SetupFfi::SynthAccum(rmi, idx, dd, dr) => {
                        assert!(
                            !tf_base.is_null()
                                && rmi >= -(REF_FRAMES as i32) - 1
                                && rmi < MAX_TPL_FRAME_IDX,
                            "tpl SynthAccum frame index OOB"
                        );
                        let rtf = tf_base.offset(rmi as isize);
                        let cap = ((*rtf).height * (*rtf).stride).max(0) as usize;
                        assert!(
                            !(*rtf).tpl_stats_ptr.is_null() && idx < cap,
                            "tpl SynthAccum pos OOB"
                        );
                        let des = (*rtf).tpl_stats_ptr.add(idx);
                        (*des).mc_dep_dist += dd;
                        (*des).mc_dep_rate += dr;
                        SetupFfiOut::Unit
                    }
                    SetupFfi::FinishAndRestore(cur_ut, ft, sf, mut rf, approx) => {
                        av1_configure_buffer_updates(cpi, &raw mut rf, cur_ut, cur_ut, 0);
                        (*cpi).common.current_frame.frame_type = ft;
                        (*cpi).common.show_frame = sf;
                        tpl_dealloc_temp_buffers(&raw mut (*cpi).td.tpl_tmp_buffers);
                        if !approx {
                            (*td).ready = 1;
                        }
                        SetupFfiOut::Unit
                    }
                    SetupFfi::FrameImportance(idx) => {
                        assert!(
                            !tf_base.is_null() && (0..MAX_TPL_FRAME_IDX).contains(&idx),
                            "tpl FrameImportance index OOB"
                        );
                        let tf = tf_base.offset(idx as isize);
                        let len = ((*tf).height * (*tf).stride).max(0) as usize;
                        assert!(
                            len == 0 || !(*tf).tpl_stats_ptr.is_null(),
                            "null tpl_stats_ptr"
                        );
                        let s = if len > 0 {
                            slice::from_raw_parts((*tf).tpl_stats_ptr, len)
                        } else {
                            &[]
                        };
                        SetupFfiOut::F64(core::compute_frame_importance(
                            s,
                            (*tf).mi_rows,
                            (*tf).mi_cols,
                            (*tf).stride,
                            (*tf).base_rdmult,
                            (*td).tpl_stats_block_mis_log2,
                        ))
                    }
                    SetupFfi::SetupBuffers(border, tpl_w, tpl_h, mi_rows, mi_cols) => {
                        (*td).tpl_stats_block_mis_log2 = 2;
                        (*td).tpl_bsize_1d = 16;
                        (*td).border_in_pixels = border;
                        let base = (&raw mut (*td).tpl_stats_buffer).cast::<TplDepFrame>();
                        for f in 0..(MAX_TPL_FRAME_IDX + REF_FRAMES + 1) as isize {
                            let tf = base.offset(f);
                            (*tf).is_valid = 0;
                            (*tf).width = tpl_w;
                            (*tf).height = tpl_h;
                            (*tf).stride = tpl_w;
                            (*tf).mi_rows = mi_rows;
                            (*tf).mi_cols = mi_cols;
                        }
                        (*td).tpl_frame = base.offset((REF_FRAMES + 1) as isize);
                        SetupFfiOut::BufSetup((*ppi).error.setjmp)
                    }
                    SetupFfi::StoreTxfmList(p) => {
                        (*td).txfm_stats_list = p;
                        if p.is_null() {
                            aom_internal_error(
                                &raw mut (*ppi).error,
                                AOM_CODEC_MEM_ERROR,
                                c"Failed to allocate tpl_data->txfm_stats_list".as_ptr(),
                            );
                        }
                        SetupFfiOut::Unit
                    }
                    SetupFfi::AllocRecFrame(f, pool, w, h, border, align) => {
                        assert!(f < MAX_LAG_BUFFERS as usize, "tpl AllocRecFrame index OOB");
                        (*td).tpl_stats_pool[f] = pool;
                        if pool.is_null() {
                            aom_internal_error(
                                &raw mut (*ppi).error,
                                AOM_CODEC_MEM_ERROR,
                                c"Failed to allocate tpl_data->tpl_stats_pool[frame]".as_ptr(),
                            );
                        }
                        let (seq, y_only) = (
                            &raw const (*ppi).seq_params,
                            i32::from((*cpi).sf.tpl_sf.use_y_only_rate_distortion != 0),
                        );
                        let rec = (&raw mut (*td).tpl_rec_pool)
                            .cast::<YV12_BUFFER_CONFIG>()
                            .add(f);
                        if aom_alloc_frame_buffer(
                            rec,
                            w,
                            h,
                            (*seq).subsampling_x,
                            (*seq).subsampling_y,
                            i32::from((*seq).use_highbitdepth),
                            border,
                            align,
                            false,
                            y_only,
                        ) != 0
                        {
                            aom_internal_error(
                                &raw mut (*ppi).error,
                                AOM_CODEC_MEM_ERROR,
                                c"Failed to allocate frame buffer".as_ptr(),
                            );
                        }
                        SetupFfiOut::Unit
                    }
                    SetupFfi::AllocPrevArf(w, h, border, align) => {
                        let (seq, y_only) = (
                            &raw const (*ppi).seq_params,
                            i32::from((*cpi).sf.tpl_sf.use_y_only_rate_distortion != 0),
                        );
                        if aom_alloc_frame_buffer(
                            &raw mut (*td).prev_gop_arf_src,
                            w,
                            h,
                            (*seq).subsampling_x,
                            (*seq).subsampling_y,
                            i32::from((*seq).use_highbitdepth),
                            border,
                            align,
                            false,
                            y_only,
                        ) != 0
                        {
                            aom_internal_error(
                                &raw mut (*ppi).error,
                                AOM_CODEC_MEM_ERROR,
                                c"Failed to allocate prev gop arf buffer".as_ptr(),
                            );
                        }
                        (*td).prev_gop_arf_disp_order = -1;
                        SetupFfiOut::Unit
                    }
                }
            }
        }
    }

    impl core::TplSetupHost for RawTplSetupHost<'_> {
        fn read_cfg(&self) -> core::TplSetupCfg {
            let SetupFfiOut::TplMeta(bit_depth, tpl_bsize_1d, block_mis_log2) =
                self.setup_ffi(SetupFfi::ReadTplMeta)
            else {
                unreachable!()
            };
            let mut tmp = Self {
                cpi: self.cpi,
                ppi: self.ppi,
                _marker: PhantomData,
            };
            tmp.with_cpi_gf_mut(|cpi, gf, p_rc| core::TplSetupCfg {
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
                    self.setup_ffi(SetupFfi::InitTplStats);
                    core::TplSetupOut::Unit
                }
                core::TplSetupOp::ConfigureBufUpdates {
                    frame_type,
                    update_type,
                    refbuf_state,
                    write_cpi_refresh,
                } => {
                    self.setup_ffi(SetupFfi::ConfigBufUpdates(
                        frame_type,
                        update_type,
                        refbuf_state,
                        write_cpi_refresh,
                    ));
                    core::TplSetupOut::Unit
                }
                core::TplSetupOp::ComputeVbrPframeQ {
                    q_val,
                    qstep_ratio,
                    bit_depth,
                } => match self.setup_ffi(SetupFfi::ComputeVbrQ(q_val, qstep_ratio, bit_depth)) {
                    SetupFfiOut::I32(v) => core::TplSetupOut::I32(v),
                    _ => unreachable!(),
                },
                core::TplSetupOp::InitRefSlots {
                    frame_type,
                    ref_map_pairs,
                } => {
                    self.setup_ffi(SetupFfi::InitRefSlots(frame_type, ref_map_pairs));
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
                    match self.setup_ffi(SetupFfi::BindFrame {
                        is_extend: false,
                        gf_index,
                        disp_or_la: lookahead_index,
                        is_overlay,
                        proc_cnt: process_frame_count,
                        leaf_q: 0,
                        fp_copy,
                        ut: frame_update_type,
                        is_non_ref,
                        layer_depth,
                        max_layer_depth,
                        rmp: ref_map_pairs,
                        rpm: ref_picture_map,
                    }) {
                        SetupFfiOut::Bool(b) => core::TplSetupOut::Bool(b),
                        _ => unreachable!(),
                    }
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
                    match self.setup_ffi(SetupFfi::BindFrame {
                        is_extend: true,
                        gf_index,
                        disp_or_la: frame_display_index,
                        is_overlay: false,
                        proc_cnt: process_frame_count,
                        leaf_q: leaf_frame_qindex,
                        fp_copy,
                        ut: LF_UPDATE as FRAME_UPDATE_TYPE,
                        is_non_ref: false,
                        layer_depth,
                        max_layer_depth,
                        rmp: ref_map_pairs,
                        rpm: ref_picture_map,
                    }) {
                        SetupFfiOut::Bool(b) => core::TplSetupOut::Bool(b),
                        _ => unreachable!(),
                    }
                }
                core::TplSetupOp::PrepareDispenser {
                    pframe_qindex,
                    frame_type,
                    r0_adjust_factor,
                } => {
                    self.setup_ffi(SetupFfi::PrepareDispenser(
                        pframe_qindex,
                        frame_type,
                        r0_adjust_factor,
                    ));
                    core::TplSetupOut::Unit
                }
                core::TplSetupOp::RunFrameDispenser {
                    frame_idx,
                    gop_length,
                    pframe_qindex,
                } => {
                    self.setup_ffi(SetupFfi::RunFrameDispenser(
                        frame_idx,
                        gop_length,
                        pframe_qindex,
                    ));
                    core::TplSetupOut::Unit
                }
                core::TplSetupOp::SynthesizeFrame {
                    frame_idx,
                    bsize,
                    mi_rows,
                    mi_cols,
                } => {
                    let SetupFfiOut::SynthMeta(base_stride, bml, rmap) =
                        self.setup_ffi(SetupFfi::SynthMeta(frame_idx))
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
                        |pos| match self.setup_ffi(SetupFfi::SynthRead(frame_idx, pos)) {
                            SetupFfiOut::SynthBlock(s, m) => (s, m),
                            _ => unreachable!(),
                        },
                        |rmi| match self.setup_ffi(SetupFfi::SynthDims(rmi)) {
                            SetupFfiOut::Dims(r, c, s) => (r, c, s),
                            _ => unreachable!(),
                        },
                        |rmi, idx, dd, dr| {
                            self.setup_ffi(SetupFfi::SynthAccum(rmi, idx, dd, dr));
                        },
                    );
                    core::TplSetupOut::Unit
                }
                core::TplSetupOp::FinishAndRestore {
                    cur_ut,
                    frame_params,
                    approx_gop_eval,
                } => {
                    self.setup_ffi(SetupFfi::FinishAndRestore(
                        cur_ut,
                        frame_params.frame_type,
                        frame_params.show_frame,
                        frame_params.refresh_frame,
                        approx_gop_eval,
                    ));
                    core::TplSetupOut::Unit
                }
                core::TplSetupOp::FrameImportance(idx) => {
                    match self.setup_ffi(SetupFfi::FrameImportance(idx)) {
                        SetupFfiOut::F64(v) => core::TplSetupOut::F64(v),
                        _ => unreachable!(),
                    }
                }
            }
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
// before allocating so `tpl_dealloc_temp_buffers` on OOM never frees stale handles.
#[inline]
pub(crate) unsafe extern "C-unwind" fn tpl_alloc_temp_buffers(
    tpl_tmp_buffers: *mut TplBuffers,
    tpl_bsize_1d: u8,
) -> bool {
    let pels = (i32::from(tpl_bsize_1d) * i32::from(tpl_bsize_1d)) as usize;
    let b = &mut *tpl_tmp_buffers;
    b.predictor8 = ptr::null_mut();
    b.src_diff = ptr::null_mut();
    b.coeff = ptr::null_mut();
    b.qcoeff = ptr::null_mut();
    b.dqcoeff = ptr::null_mut();
    b.predictor8 = aom_memalign(32, pels * 2) as *mut u8;
    b.src_diff = aom_memalign(32, pels * ::core::mem::size_of::<i16>()) as *mut i16;
    b.coeff = aom_memalign(32, pels * ::core::mem::size_of::<tran_low_t>()) as *mut tran_low_t;
    b.qcoeff = aom_memalign(32, pels * ::core::mem::size_of::<tran_low_t>()) as *mut tran_low_t;
    b.dqcoeff = aom_memalign(32, pels * ::core::mem::size_of::<tran_low_t>()) as *mut tran_low_t;
    if b.predictor8.is_null()
        || b.src_diff.is_null()
        || b.coeff.is_null()
        || b.qcoeff.is_null()
        || b.dqcoeff.is_null()
    {
        tpl_dealloc_temp_buffers(tpl_tmp_buffers);
        return false;
    }
    true
}

// SAFETY: caller guarantees `tpl_txfm_stats` is valid for writes (it may be uninitialized).
pub unsafe extern "C-unwind" fn av1_init_tpl_txfm_stats(tpl_txfm_stats: *mut TplTxfmStats) {
    tpl_txfm_stats.write(core::zero_tpl_txfm_stats());
}

// SAFETY: caller guarantees `ppi` and `mi_params` are valid on the main thread
// with an active `ppi->error.setjmp` handler.
pub unsafe extern "C-unwind" fn av1_setup_tpl_buffers(
    ppi: *mut AV1_PRIMARY,
    mi_params: *mut CommonModeInfoParams,
    width: i32,
    height: i32,
    byte_alignment: i32,
    lag_in_frames: i32,
) {
    raw_host::RawTplSetupHost::setup_buffers(
        ppi,
        mi_params,
        width,
        height,
        byte_alignment,
        lag_in_frames,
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
    _tpl_txfm_stats: *mut TplTxfmStats,
    tpl_tmp_buffers: *mut TplBuffers,
    x: *mut MACROBLOCK,
    mi_row: i32,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
) {
    let (mut host, cfg) =
        raw_host::RawTplRowHost::new(cpi, x, tpl_tmp_buffers, mi_row, bsize, tx_size);
    core::mc_flow_dispenser_row_core(&mut host, &cfg, mi_row, bsize, tx_size);
}

// SAFETY: caller guarantees `tpl_data` is valid on the main thread. Uses raw
// field projections on `tpl_stats_buffer` so `tpl_frame` self-pointer stays valid.
pub unsafe extern "C-unwind" fn av1_init_tpl_stats(tpl_data: *mut TplParams) {
    (*tpl_data).ready = 0;
    (*tpl_data).tpl_stats_block_mis_log2 = 2;
    (*tpl_data).tpl_bsize_1d = 16;
    let base = (&raw mut (*tpl_data).tpl_stats_buffer).cast::<TplDepFrame>();
    for f in 0..(MAX_TPL_FRAME_IDX + REF_FRAMES + 1) as isize {
        (*base.offset(f)).is_valid = 0;
    }
    for f in 0..MAX_LAG_BUFFERS as usize {
        let p = (*tpl_data).tpl_stats_pool[f];
        if !p.is_null() {
            p.write_bytes(0, ((*base.add(f)).height * (*base.add(f)).width) as usize);
        }
    }
}

// SAFETY: caller guarantees `tpl_data` is initialized (if `ready != 0`, `tpl_frame` covers `0..MAX_TPL_FRAME_IDX`).
pub unsafe extern "C-unwind" fn av1_tpl_stats_ready(
    tpl_data: *const TplParams,
    gf_frame_index: i32,
) -> i32 {
    if (*tpl_data).ready == 0 || gf_frame_index >= MAX_TPL_FRAME_IDX {
        0
    } else {
        i32::from((*(*tpl_data).tpl_frame.offset(gf_frame_index as isize)).is_valid)
    }
}

// SAFETY: caller guarantees `cpi` and `frame_params` are valid on the main thread.
pub unsafe extern "C-unwind" fn av1_tpl_preload_rc_estimate(
    cpi: *mut AV1_COMP,
    frame_params: *const EncodeFrameParams,
) {
    if (*cpi).use_ducky_encode != 0 {
        return;
    }
    let cm = &raw mut (*cpi).common;
    let gf = &raw mut (*(*cpi).ppi).gf_group;
    let (mut b, mut t) = (0i32, 0i32);
    (*cm).current_frame.frame_type = (*frame_params).frame_type;
    for gi in i32::from((*cpi).gf_frame_index)..(*gf).size {
        (*cm).current_frame.frame_type = (*gf).frame_type[gi as usize];
        let ut = u32::from((*gf).update_type[gi as usize]);
        (*cm).show_frame = i32::from(ut != ARF_UPDATE && ut != INTNL_ARF_UPDATE);
        (*gf).q_val[gi as usize] =
            av1_rc_pick_q_and_bounds(cpi, (*cm).width, (*cm).height, gi, &raw mut b, &raw mut t);
    }
}

// SAFETY: caller guarantees `cpi` and `frame_params` are valid on the main thread with `gf_frame_index == 0`.
pub unsafe extern "C-unwind" fn av1_tpl_setup_stats(
    cpi: *mut AV1_COMP,
    gop_eval: i32,
    frame_params: *const EncodeFrameParams,
) -> i32 {
    let mut host = raw_host::RawTplSetupHost::new(cpi);
    core::tpl_setup_stats_core(&mut host, gop_eval, &*frame_params)
}

// SAFETY: caller guarantees `cpi` is valid on the main thread with allocated `tpl_rdmult_scaling_factors`.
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
    let td = &raw const (*(*cpi).ppi).tpl_data;
    let tf = (*td).tpl_frame.offset(tpl_idx as isize);
    if (*tf).is_valid == 0 {
        return;
    }
    let (mi_cols_sr, out_len) =
        core::tpl_rdmult_setup_dims((*cm).superres_upscaled_width, (*cm).mi_params.mi_rows);
    let stats_len = ((*tf).height * (*tf).stride) as usize;
    if out_len == 0 || stats_len == 0 {
        return;
    }
    core::compute_tpl_rdmult_scaling_factors(
        ::core::slice::from_raw_parts((*tf).tpl_stats_ptr, stats_len),
        (*cm).mi_params.mi_rows,
        mi_cols_sr,
        (*tf).stride,
        (*tf).base_rdmult,
        (*td).tpl_stats_block_mis_log2,
        (*cpi).rd.r0,
        ::core::slice::from_raw_parts_mut(
            (*cpi).tpl_rdmult_scaling_factors.cast::<MaybeUninit<f64>>(),
            out_len,
        ),
    );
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
    let (cm, gf, tpl_idx) = (
        &raw const (*cpi).common,
        &raw const (*(*cpi).ppi).gf_group,
        i32::from((*cpi).gf_frame_index),
    );
    c_assert!(
        !((*gf).size > 0) || tpl_idx < (*gf).size,
        c"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)",
        c"upstream/aom/av1/encoder/tpl_model.c",
        2328,
        c"av1_tpl_rdmult_setup_sb"
    );
    if tpl_idx >= MAX_TPL_FRAME_IDX {
        return;
    }
    let tf = (*(*cpi).ppi).tpl_data.tpl_frame.offset(tpl_idx as isize);
    if (*tf).is_valid == 0
        || is_frame_tpl_eligible(gf, (*cpi).gf_frame_index) == 0
        || u32::from((*cpi).oxcf.q_cfg.aq_mode) != NO_AQ
    {
        return;
    }
    let cur_gi = tpl_idx as usize;
    let inp = core::SbRdmultInputs {
        superres_scale_denominator: (*cm).superres_scale_denominator,
        superres_upscaled_width: (*cm).superres_upscaled_width,
        mi_rows: (*cm).mi_params.mi_rows,
        base_qindex: (*cm).quant_params.base_qindex,
        y_dc_delta_q: (*cm).quant_params.y_dc_delta_q,
        frame_type: (*cm).current_frame.frame_type,
        update_type: (*gf).update_type[cur_gi],
        layer_depth: (*gf).layer_depth[cur_gi],
        gfu_boost: (*(*cpi).ppi).p_rc.gfu_boost,
        rdmult_delta_qindex: (*x).rdmult_delta_qindex,
    };
    let (src_base, dst_base) = (
        (*cpi).tpl_rdmult_scaling_factors,
        (*(*cpi).ppi).tpl_sb_rdmult_scaling_factors,
    );
    let (bd, fixed_qp, stat_cons, tuning, mode) = (
        (*(*cm).seq_params).bit_depth,
        (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
        is_stat_consumption_stage(cpi),
        (*cpi).oxcf.tune_cfg.tuning,
        (*cpi).oxcf.mode,
    );
    core::run_tpl_rdmult_setup_sb(
        &inp,
        sb_size,
        mi_row,
        mi_col,
        |off, span| {
            let mut s = 0.0f64;
            for &v in ::core::slice::from_raw_parts(src_base.add(off), span) {
                s += v.ln();
            }
            (s, span as f64)
        },
        |q, p| {
            av1_compute_rd_mult(
                q,
                bd,
                p.update_type,
                p.layer_depth,
                p.boost_index,
                p.frame_type,
                fixed_qp,
                stat_cons,
                tuning,
                mode,
            )
        },
        |off, span, adj| {
            core::scale_sb_rdmult_row(
                ::core::slice::from_raw_parts(src_base.add(off), span),
                ::core::slice::from_raw_parts_mut(
                    dst_base.add(off).cast::<MaybeUninit<f64>>(),
                    span,
                ),
                adj,
            );
        },
    );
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
    let tf = (*tpl_data).tpl_frame.offset(gf_frame_index as isize);
    let len = ((*tf).height * (*tf).stride) as usize;
    let s = if len > 0 {
        ::core::slice::from_raw_parts((*tf).tpl_stats_ptr, len)
    } else {
        &[]
    };
    (1.0 / core::compute_frame_importance(
        s,
        (*tf).mi_rows,
        (*tf).mi_cols,
        (*tf).stride,
        (*tf).base_rdmult,
        (*tpl_data).tpl_stats_block_mis_log2,
    ))
    .sqrt()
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
    tpl_data: *const TplParams,
    gf_frame_index: i32,
    leaf_qindex: i32,
    bit_depth: aom_bit_depth_t,
) -> i32 {
    core::get_q_index_from_qstep_ratio_safe(
        leaf_qindex,
        av1_tpl_get_qstep_ratio(tpl_data, gf_frame_index),
        bit_depth,
    )
}

// SAFETY: caller guarantees `tpl_frame` has a valid `tpl_stats_ptr` covering `(row, col)` and neighbors.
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
    let cur = &*base.offset(core::tpl_ptr_pos(row, col, tpl_stride, rs) as isize);
    let up = (row - step >= 0).then(|| {
        let s = &*base.offset(core::tpl_ptr_pos(row - step, col, tpl_stride, rs) as isize);
        s.mv[s.ref_frame_index[0] as usize].as_mv
    });
    let left = (col - step >= 0).then(|| {
        let s = &*base.offset(core::tpl_ptr_pos(row, col - step, tpl_stride, rs) as isize);
        s.mv[s.ref_frame_index[0] as usize].as_mv
    });
    int_mv {
        as_mv: core::compute_mv_diff_from_values(
            cur.mv[cur.ref_frame_index[0] as usize].as_mv,
            up,
            left,
        ),
    }
}

// SAFETY: caller guarantees `tpl_frame` is initialized and `tpl_stats_ptr` covers `(0..mi_rows, 0..mi_cols)` at `stride`.
pub unsafe extern "C-unwind" fn av1_tpl_compute_frame_mv_entropy(
    tpl_frame: *const TplDepFrame,
    right_shift: u8,
) -> f64 {
    if (*tpl_frame).is_valid == 0 {
        return 0.0;
    }
    let len = ((*tpl_frame).height * (*tpl_frame).stride) as usize;
    let stats = if len > 0 {
        ::core::slice::from_raw_parts((*tpl_frame).tpl_stats_ptr, len)
    } else {
        &[]
    };
    core::tpl_compute_frame_mv_entropy_core(
        stats,
        (*tpl_frame).mi_rows,
        (*tpl_frame).mi_cols,
        (*tpl_frame).stride,
        right_shift,
        |s| s.mv[s.ref_frame_index[0] as usize].as_mv,
    )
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
            let mut setup_host = raw_host::RawTplSetupHost::new(cpi);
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
            let mut setup_host = raw_host::RawTplSetupHost::new(cpi);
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
}
