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

// Ported from upstream/aom/av1/encoder/encodeframe_utils.c.

use ::core::ptr;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::prob::update_cdf;
use crate::aom_mem::aom_mem::{aom_free, aom_malloc, aom_memalign};
use crate::aom_scale::generic::yv12config::plane_extent;
use crate::av1::common::av1_common_int::{classify_partition, get_y_mode_cdf};
use crate::av1::common::blockd::get_partition_subsize;
use crate::av1::common::cfl::is_cfl_allowed;
use crate::av1::common::common_data::{mi_size_high, mi_size_wide, num_pels_log2_lookup};
use crate::av1::common::filter::av1_extract_interp_filter;
use crate::av1::common::mvref_common::{av1_copy_frame_mvs, av1_ref_frame_type};
use crate::av1::common::pred_common::{
    av1_get_palette_mode_ctx, av1_get_pred_context_seg_id, av1_get_pred_context_switchable_interp,
    av1_get_spatial_seg_pred, get_segment_id,
};
use crate::av1::common::reconintra::{av1_allow_intrabc, av1_filter_intra_allowed};
use crate::av1::encoder::aq_cyclicrefresh::av1_cyclic_refresh_update_segment;
use crate::av1::encoder::av1_quantize::av1_init_plane_quantizers;
use crate::av1::encoder::encoder::{
    is_frame_tpl_eligible, is_stat_consumption_stage, is_stat_consumption_stage_twopass,
    is_stat_generation_stage,
};
use crate::av1::encoder::rd::{
    av1_compute_rd_mult, av1_fill_coeff_costs, av1_fill_dv_costs, av1_fill_mode_rates,
    av1_fill_mv_costs, av1_get_adaptive_rdmult, av1_get_deltaq_offset, av1_set_error_per_bit,
};
use crate::av1::encoder::rdopt_utils::winner_mode_count_allowed;
use crate::av1::encoder::tpl_model::av1_tpl_stats_ready;
use crate::av1::encoder::types::*;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::av1::common::blockd::{av1_allow_palette, get_partition_subsize, get_uv_mode};
    use crate::av1::common::common_data::{mi_size_high, mi_size_wide, size_group_lookup};
    use crate::av1::common::pred_common::av1_get_palette_bsize_ctx;
    use crate::av1::common::quant_common::{av1_ac_quant_QTX, av1_dc_quant_QTX};
    use crate::av1::common::reconintra::{av1_is_directional_mode, av1_use_angle_delta};
    use crate::av1::encoder::bitstream::av1_neg_interleave;
    use crate::av1::encoder::encoder::{av1_pixels_to_mi, av1_ref_frame_flag_list, disable_order};
    use crate::av1::encoder::rdopt::{av1_encoder_get_relative_dist, coded_to_superres_mi};
    use crate::av1::encoder::tpl_model::{av1_tpl_ptr_pos, convert_length_to_bsize};
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct TplRdSample {
        pub srcrf_dist: i64,
        pub srcrf_sse: i64,
        pub srcrf_rate: i32,
        pub recrf_dist: i64,
        pub mc_dep_rate: i64,
        pub mc_dep_dist: i64,
    }

    #[derive(Copy, Clone, Debug, PartialEq)]
    pub(super) struct DeltaQObjectiveStats {
        pub beta: f64,
        pub rk: f64,
        pub rb: f64,
        pub srcrf_dist: f64,
        pub srcrf_sse: f64,
        pub srcrf_rate: f64,
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct SourceContentUpdate {
        pub source_sad_rd: Option<u32>,
        pub source_sad_nonrd: Option<u32>,
        pub early_return_zero_sad: bool,
        pub lighting_change: bool,
        pub low_sumdiff: bool,
        pub clear_force_fixed_part: bool,
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct CostUpdatePlan {
        pub coeff: bool,
        pub mode: bool,
        pub mv: bool,
        pub dv: bool,
    }

    #[inline]
    pub(super) fn find_partition_size(
        bsize: BLOCK_SIZE,
        rows_left: i32,
        cols_left: i32,
        bh: &mut i32,
        bw: &mut i32,
    ) -> BLOCK_SIZE {
        let mut int_size = bsize as i32;
        if rows_left <= 0 || cols_left <= 0 {
            return int_size.min(BLOCK_8X8 as i32) as BLOCK_SIZE;
        }
        while int_size > 0 {
            *bh = i32::from(mi_size_high[int_size as usize]);
            *bw = i32::from(mi_size_wide[int_size as usize]);
            if *bh <= rows_left && *bw <= cols_left {
                break;
            }
            int_size -= 3;
        }
        int_size as BLOCK_SIZE
    }

    #[inline]
    pub(super) fn rdmult_boost_and_layer(gfu_boost: i32, raw_layer_depth: i32) -> (i32, i32) {
        ((gfu_boost / 100).min(15), raw_layer_depth.min(6))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_ssim_rdmult(
        mi_rows: i32,
        mi_cols: i32,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        rdmult: i32,
        mut fetch_scale: impl FnMut(i32) -> f64,
    ) -> i32 {
        let bsize_base = BLOCK_16X16;
        let num_mi_w = i32::from(mi_size_wide[bsize_base as usize]);
        let num_mi_h = i32::from(mi_size_high[bsize_base as usize]);
        let num_cols = (mi_cols + num_mi_w - 1) / num_mi_w;
        let num_rows = (mi_rows + num_mi_h - 1) / num_mi_h;
        let num_bcols = (i32::from(mi_size_wide[bsize as usize]) + num_mi_w - 1) / num_mi_w;
        let num_brows = (i32::from(mi_size_high[bsize as usize]) + num_mi_h - 1) / num_mi_h;

        c_assert!(
            bsize_base as i32 >= BLOCK_8X8 as i32,
            c"bsize_base >= BLOCK_8X8",
            c"upstream/aom/av1/encoder/encodeframe_utils.c",
            50,
            c"av1_set_ssim_rdmult"
        );

        let mut num_of_mi = 0.0_f64;
        let mut geom_mean_of_scale = 1.0_f64;
        let row_start = mi_row / num_mi_w;
        let col_start = mi_col / num_mi_h;
        for row in row_start..num_rows.min(row_start + num_brows) {
            for col in col_start..num_cols.min(col_start + num_bcols) {
                let scale = fetch_scale(row * num_cols + col);
                c_assert!(
                    scale != 0.0_f64,
                    c"cpi->ssim_rdmult_scaling_factors[index] != 0.0",
                    c"upstream/aom/av1/encoder/encodeframe_utils.c",
                    60,
                    c"av1_set_ssim_rdmult"
                );
                geom_mean_of_scale *= scale;
                num_of_mi += 1.0_f64;
            }
        }

        geom_mean_of_scale = geom_mean_of_scale.powf(1.0_f64 / num_of_mi);
        let scaled = (rdmult as f64 * geom_mean_of_scale + 0.5_f64) as i32;
        scaled.max(0)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_cb_rdmult(
        deltaq_rdmult: i32,
        rb: f64,
        mi_rows: i32,
        mi_cols: i32,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        tpl_stride: i32,
        block_mis_log2: u8,
        base_rdmult: i32,
        mut fetch_sample: impl FnMut(i32) -> TplRdSample,
    ) -> i32 {
        let mi_wide = i32::from(mi_size_wide[bsize as usize]);
        let mi_high = i32::from(mi_size_high[bsize as usize]);
        let mut intra_cost_base = 0.0_f64;
        let mut mc_dep_cost_base = 0.0_f64;
        let mut cbcmp_base = 0.0_f64;
        let step = 1_i32 << i32::from(block_mis_log2);

        let mut row = mi_row;
        while row < mi_row + mi_high {
            let mut col = mi_col;
            while col < mi_col + mi_wide {
                if row < mi_rows && col < mi_cols {
                    let pos = av1_tpl_ptr_pos(row, col, tpl_stride, block_mis_log2);
                    let stats = fetch_sample(pos);
                    let cbcmp = stats.srcrf_dist as f64;
                    let mc_dep_delta =
                        ((stats.mc_dep_rate * i64::from(base_rdmult) + (1_i64 << 8)) >> 9)
                            + stats.mc_dep_dist * (1_i64 << RDDIV_BITS);
                    let dist_scaled = (stats.recrf_dist << RDDIV_BITS) as f64;
                    intra_cost_base += dist_scaled.ln() * cbcmp;
                    mc_dep_cost_base += (3.0_f64 * dist_scaled + mc_dep_delta as f64).ln() * cbcmp;
                    cbcmp_base += cbcmp;
                }
                col += step;
            }
            row += step;
        }

        if cbcmp_base == 0.0_f64 {
            return deltaq_rdmult;
        }
        let rk = ((intra_cost_base - mc_dep_cost_base) / cbcmp_base).exp();
        let scaled = (deltaq_rdmult as f64 * (rk / rb)) as i32;
        scaled.max(1)
    }

    #[inline]
    pub(super) fn should_accumulate_zeromv(
        is_inter: bool,
        ref_frame_0: MV_REFERENCE_FRAME,
        mv_row: i16,
        mv_col: i16,
    ) -> bool {
        is_inter
            && ref_frame_0 as i32 == LAST_FRAME as i32
            && i32::from(mv_row).wrapping_abs() < 8
            && i32::from(mv_col).wrapping_abs() < 8
    }

    #[inline]
    pub(super) fn compute_zeromv_increment(mi_rows: i32, mi_row: i32, bw: i32, bh: i32) -> i32 {
        let ymis = (mi_rows - mi_row).min(bh);
        let mut inc = 0_i32;
        let mut mi_y = 0_i32;
        while mi_y < ymis {
            inc += bw << 1;
            mi_y += 2;
        }
        inc
    }

    #[inline]
    pub(super) fn clamp_mi_extent(mb_to_edge: i32, mi_dim: i32) -> i32 {
        ((mb_to_edge >> 5) + mi_dim).min(mi_dim)
    }

    #[inline]
    pub(super) fn cfl_u_cdf_index(joint_sign: i8) -> Option<usize> {
        let sign_u = (i32::from(joint_sign) + 1) * 11 >> 5;
        if sign_u != CFL_SIGN_ZERO as i32 {
            Some((i32::from(joint_sign) + 1 - CFL_SIGNS as i32) as usize)
        } else {
            None
        }
    }

    #[inline]
    pub(super) fn cfl_v_cdf_index(joint_sign: i8) -> Option<usize> {
        let js = i32::from(joint_sign) + 1;
        let sign_u = (js * 11) >> 5;
        let sign_v = js - CFL_SIGNS as i32 * sign_u;
        if sign_v != CFL_SIGN_ZERO as i32 {
            Some((sign_v * CFL_SIGNS as i32 + sign_u - CFL_SIGNS as i32) as usize)
        } else {
            None
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_tpl_rdmult_beta(
        mi_rows: i32,
        superres_upscaled_width: i32,
        superres_scale_denominator: u8,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        tpl_stride: i32,
        block_mis_log2: u8,
        base_rdmult: i32,
        r0: f64,
        mut fetch_sample: impl FnMut(i32) -> TplRdSample,
    ) -> f64 {
        let mi_wide = i32::from(mi_size_wide[bsize as usize]);
        let mi_high = i32::from(mi_size_high[bsize as usize]);
        let mut intra_cost = 0_i64;
        let mut mc_dep_cost = 0_i64;
        #[cfg_attr(not(debug_assertions), allow(unused_mut))]
        let mut mi_count = 0_i32;

        let mi_col_sr = coded_to_superres_mi(mi_col, i32::from(superres_scale_denominator));
        let mi_col_end_sr =
            coded_to_superres_mi(mi_col + mi_wide, i32::from(superres_scale_denominator));
        let mi_cols_sr = av1_pixels_to_mi(superres_upscaled_width);
        let step = 1_i32 << i32::from(block_mis_log2);
        let row_step = step;
        let col_step_sr = coded_to_superres_mi(step, i32::from(superres_scale_denominator));

        let mut row = mi_row;
        while row < mi_row + mi_high {
            let mut col = mi_col_sr;
            while col < mi_col_end_sr {
                if row < mi_rows && col < mi_cols_sr {
                    let pos = av1_tpl_ptr_pos(row, col, tpl_stride, block_mis_log2);
                    let stats = fetch_sample(pos);
                    let mc_dep_delta =
                        ((stats.mc_dep_rate * i64::from(base_rdmult) + (1_i64 << 8)) >> 9)
                            + stats.mc_dep_dist * (1_i64 << RDDIV_BITS);
                    intra_cost += stats.recrf_dist << RDDIV_BITS;
                    mc_dep_cost += (stats.recrf_dist << RDDIV_BITS) + mc_dep_delta;
                    #[cfg(debug_assertions)]
                    {
                        mi_count += 1;
                    }
                }
                col += col_step_sr;
            }
            row += row_step;
        }

        c_assert!(
            mi_count <= (1 << 7) / 16 * ((1 << 7) / 16),
            c"mi_count <= MAX_TPL_BLK_IN_SB * MAX_TPL_BLK_IN_SB",
            c"upstream/aom/av1/encoder/encodeframe_utils.c",
            745,
            c"av1_get_rdmult_delta"
        );

        if mc_dep_cost > 0 && intra_cost > 0 {
            let rk = intra_cost as f64 / mc_dep_cost as f64;
            r0 / rk
        } else {
            1.0_f64
        }
    }

    #[inline]
    pub(super) fn clamp_adaptive_rdmult(rdmult: i32, orig_rdmult: i32) -> i32 {
        let rdmult = rdmult.min(orig_rdmult * 3 / 2);
        let rdmult = rdmult.max(orig_rdmult / 2);
        rdmult.max(1)
    }

    #[inline]
    pub(super) fn is_active_edge(
        frame_mi_dim: i32,
        inactive_zone_opt: Option<f64>,
        mi_pos: i32,
        mi_step: i32,
    ) -> i32 {
        let mut start_edge = 0_i32;
        let mut end_edge = frame_mi_dim;
        if let Some(inactive_zone) = inactive_zone_opt {
            let delta = (inactive_zone * 4.0_f64) as i32;
            start_edge += delta;
            end_edge -= delta;
            end_edge = end_edge.max(start_edge);
        }
        i32::from(
            (start_edge >= mi_pos && start_edge < mi_pos + mi_step)
                || (end_edge >= mi_pos && end_edge < mi_pos + mi_step),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn populate_tpl_stats_sb(
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        mi_rows: i32,
        superres_upscaled_width: i32,
        superres_scale_denominator: u8,
        tpl_bsize_1d: u8,
        tpl_stride: i32,
        block_mis_log2: u8,
        mut fetch_block: impl FnMut(i32) -> (i32, i32, [int_mv; 7]),
        mut write_slot: impl FnMut(usize, i64, i64, [int_mv; 7]),
    ) -> (i32, i32) {
        let mi_wide = i32::from(mi_size_wide[bsize as usize]);
        let mi_high = i32::from(mi_size_high[bsize as usize]);
        let mi_col_sr = coded_to_superres_mi(mi_col, i32::from(superres_scale_denominator));
        let mi_col_end_sr =
            coded_to_superres_mi(mi_col + mi_wide, i32::from(superres_scale_denominator));
        let mi_cols_sr = av1_pixels_to_mi(superres_upscaled_width);
        let tpl_bsize = convert_length_to_bsize(i32::from(tpl_bsize_1d));
        c_assert!(
            mi_size_wide[tpl_bsize as usize] == mi_size_high[tpl_bsize as usize],
            c"mi_size_wide[tpl_bsize] == mi_size_high[tpl_bsize]",
            c"upstream/aom/av1/encoder/encodeframe_utils.c",
            861,
            c"av1_get_tpl_stats_sb"
        );
        let row_step = i32::from(mi_size_high[tpl_bsize as usize]);
        let col_step_sr = coded_to_superres_mi(
            i32::from(mi_size_wide[tpl_bsize as usize]),
            i32::from(superres_scale_denominator),
        );
        let sb_tpl_stride = (mi_col_end_sr - mi_col_sr) / col_step_sr;
        let mut mi_count = 0_i32;
        let mut count = 0_i32;

        let mut row = mi_row;
        while row < mi_row + mi_high {
            let mut col = mi_col_sr;
            while col < mi_col_end_sr {
                c_assert!(
                    count < (1 << 7) / 16 * ((1 << 7) / 16),
                    c"count < MAX_TPL_BLK_IN_SB * MAX_TPL_BLK_IN_SB",
                    c"upstream/aom/av1/encoder/encodeframe_utils.c",
                    872,
                    c"av1_get_tpl_stats_sb"
                );
                if row >= mi_rows || col >= mi_cols_sr {
                    let invalid_mvs = [int_mv {
                        as_int: INVALID_MV as u32,
                    }; 7];
                    write_slot(count as usize, i64::MAX, i64::MAX, invalid_mvs);
                } else {
                    let pos = av1_tpl_ptr_pos(row, col, tpl_stride, block_mis_log2);
                    let (inter_cost, intra_cost, mv) = fetch_block(pos);
                    write_slot(
                        count as usize,
                        i64::from(inter_cost.wrapping_shl(TPL_DEP_COST_SCALE_LOG2 as u32)),
                        i64::from(intra_cost.wrapping_shl(TPL_DEP_COST_SCALE_LOG2 as u32)),
                        mv,
                    );
                    mi_count += 1;
                }
                count += 1;
                col += col_step_sr;
            }
            row += row_step;
        }

        c_assert!(
            mi_count <= (1 << 7) / 16 * ((1 << 7) / 16),
            c"mi_count <= MAX_TPL_BLK_IN_SB * MAX_TPL_BLK_IN_SB",
            c"upstream/aom/av1/encoder/encodeframe_utils.c",
            896,
            c"av1_get_tpl_stats_sb"
        );
        (sb_tpl_stride, mi_count)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_deltaq_objective_stats(
        mi_rows: i32,
        superres_upscaled_width: i32,
        superres_scale_denominator: u8,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        tpl_stride: i32,
        block_mis_log2: u8,
        base_rdmult: i32,
        r0: f64,
        mut fetch_sample: impl FnMut(i32) -> TplRdSample,
    ) -> Option<DeltaQObjectiveStats> {
        let mut intra_cost = 0.0_f64;
        let mut mc_dep_reg = 0.0_f64;
        let mut mc_dep_cost = 0.0_f64;
        let mut cbcmp_base = 1.0_f64;
        let mut srcrf_dist = 0.0_f64;
        let mut srcrf_sse = 0.0_f64;
        let mut srcrf_rate = 0.0_f64;

        let mi_wide = i32::from(mi_size_wide[bsize as usize]);
        let mi_high = i32::from(mi_size_high[bsize as usize]);
        #[cfg_attr(not(debug_assertions), allow(unused_mut))]
        let mut mi_count = 0_i32;

        let mi_col_sr = coded_to_superres_mi(mi_col, i32::from(superres_scale_denominator));
        let mi_col_end_sr =
            coded_to_superres_mi(mi_col + mi_wide, i32::from(superres_scale_denominator));
        let mi_cols_sr = av1_pixels_to_mi(superres_upscaled_width);
        let step = 1_i32 << i32::from(block_mis_log2);
        let row_step = step;
        let col_step_sr = coded_to_superres_mi(step, i32::from(superres_scale_denominator));

        let mut row = mi_row;
        while row < mi_row + mi_high {
            let mut col = mi_col_sr;
            while col < mi_col_end_sr {
                if row < mi_rows && col < mi_cols_sr {
                    let pos = av1_tpl_ptr_pos(row, col, tpl_stride, block_mis_log2);
                    let stats = fetch_sample(pos);
                    let cbcmp = stats.srcrf_dist as f64;
                    let mc_dep_delta =
                        ((stats.mc_dep_rate * i64::from(base_rdmult) + (1_i64 << 8)) >> 9)
                            + stats.mc_dep_dist * (1_i64 << RDDIV_BITS);
                    let dist_scaled = (stats.recrf_dist << RDDIV_BITS) as f64;
                    intra_cost += dist_scaled.ln() * cbcmp;
                    mc_dep_cost += (dist_scaled + mc_dep_delta as f64).ln() * cbcmp;
                    mc_dep_reg += (3.0_f64 * dist_scaled + mc_dep_delta as f64).ln() * cbcmp;
                    srcrf_dist += (stats.srcrf_dist << RDDIV_BITS) as f64;
                    srcrf_sse += (stats.srcrf_sse << RDDIV_BITS) as f64;
                    srcrf_rate += (stats
                        .srcrf_rate
                        .wrapping_shl(TPL_DEP_COST_SCALE_LOG2 as u32))
                        as f64;
                    #[cfg(debug_assertions)]
                    {
                        mi_count += 1;
                    }
                    cbcmp_base += cbcmp;
                }
                col += col_step_sr;
            }
            row += row_step;
        }

        c_assert!(
            mi_count <= (1 << 7) / 16 * ((1 << 7) / 16),
            c"mi_count <= MAX_TPL_BLK_IN_SB * MAX_TPL_BLK_IN_SB",
            c"upstream/aom/av1/encoder/encodeframe_utils.c",
            965,
            c"av1_get_q_for_deltaq_objective"
        );

        if mc_dep_cost > 0.0_f64 && intra_cost > 0.0_f64 {
            let rk = ((intra_cost - mc_dep_cost) / cbcmp_base).exp();
            let rb = ((intra_cost - mc_dep_reg) / cbcmp_base).exp();
            let beta = r0 / rk;
            c_assert!(
                beta > 0.0_f64,
                c"beta > 0.0",
                c"upstream/aom/av1/encoder/encodeframe_utils.c",
                975,
                c"av1_get_q_for_deltaq_objective"
            );
            Some(DeltaQObjectiveStats {
                beta,
                rk,
                rb,
                srcrf_dist,
                srcrf_sse,
                srcrf_rate,
            })
        } else {
            None
        }
    }

    #[inline]
    pub(super) fn clamp_deltaq_offset_and_qindex(
        raw_offset: i32,
        delta_q_res: i32,
        base_qindex: i32,
    ) -> (i32, i32) {
        let max_off = delta_q_res * 9 - 1;
        let min_off = -delta_q_res * 9 + 1;
        let offset = raw_offset.clamp(min_off, max_off);
        let qindex = (base_qindex + offset).clamp(0, 255);
        (offset, qindex)
    }

    #[inline]
    pub(super) fn compute_deltaq_delta_dist(
        stats: &DeltaQObjectiveStats,
        frm_qstep: i32,
        sbs_qstep: i32,
        base_rdmult: i32,
    ) -> i64 {
        let mut sbs_dist = stats.srcrf_dist * (sbs_qstep as f64 / frm_qstep as f64).powf(2.0_f64);
        let sbs_rate = stats.srcrf_rate * (frm_qstep as f64 / sbs_qstep as f64);
        if sbs_dist >= stats.srcrf_sse {
            sbs_dist = stats.srcrf_sse;
        }
        let mut delta_dist = ((sbs_dist - stats.srcrf_dist) / stats.rk) as i64;
        delta_dist += ((4 * 256_i64) * i64::from(base_rdmult) + (1_i64 << 8)) >> 9;
        delta_dist +=
            ((sbs_rate - stats.srcrf_rate) as i64 * i64::from(base_rdmult) + (1_i64 << 8)) >> 9;
        delta_dist
    }

    pub(super) fn update_picked_ref_frames_mask(
        mask: &mut [i32; 1024],
        ref_type: i32,
        bsize: BLOCK_SIZE,
        mib_size: i32,
        mi_row: i32,
        mi_col: i32,
    ) {
        c_assert!(
            mi_size_wide[bsize as usize] == mi_size_high[bsize as usize],
            c"mi_size_wide[bsize] == mi_size_high[bsize]",
            c"upstream/aom/av1/encoder/encodeframe_utils.c",
            1063,
            c"av1_update_picked_ref_frames_mask"
        );
        let sb_size_mask = mib_size - 1;
        let mi_row_in_sb = mi_row & sb_size_mask;
        let mi_col_in_sb = mi_col & sb_size_mask;
        let mi_size = i32::from(mi_size_wide[bsize as usize]);
        let bit = 1_i32 << ref_type;
        for i in mi_row_in_sb..mi_row_in_sb + mi_size {
            let row_base = (i * 32) as usize;
            for j in mi_col_in_sb..mi_col_in_sb + mi_size {
                mask[row_base + j as usize] |= bit;
            }
        }
    }

    #[inline]
    fn avg_cdf_1d<const N: usize>(
        left: &mut [aom_cdf_prob; N],
        tr: &[aom_cdf_prob; N],
        nsymbs: usize,
        wt_left: i32,
        wt_tr: i32,
    ) {
        let wt_sum = wt_left + wt_tr;
        let half = wt_sum / 2;
        for (l, &r) in left[..=nsymbs].iter_mut().zip(&tr[..=nsymbs]) {
            let v = (i32::from(*l) * wt_left + i32::from(r) * wt_tr + half) / wt_sum;
            *l = v as aom_cdf_prob;
            c_assert!(
                i32::from(*l) >= 0 && i32::from(*l) < (1 << 15),
                c"cdf_ptr_left[i * cdf_stride + j] >= 0 && cdf_ptr_left[i * cdf_stride + j] < CDF_PROB_TOP",
                c"upstream/aom/av1/encoder/encodeframe_utils.c",
                1086,
                c"avg_cdf_symbol"
            );
        }
    }

    #[inline]
    fn avg_cdf_2d<const A: usize, const N: usize>(
        left: &mut [[aom_cdf_prob; N]; A],
        tr: &[[aom_cdf_prob; N]; A],
        nsymbs: usize,
        wt_left: i32,
        wt_tr: i32,
    ) {
        for (l, r) in left.iter_mut().zip(tr.iter()) {
            avg_cdf_1d(l, r, nsymbs, wt_left, wt_tr);
        }
    }

    #[inline]
    fn avg_cdf_3d<const A: usize, const B: usize, const N: usize>(
        left: &mut [[[aom_cdf_prob; N]; B]; A],
        tr: &[[[aom_cdf_prob; N]; B]; A],
        nsymbs: usize,
        wt_left: i32,
        wt_tr: i32,
    ) {
        for (l, r) in left.iter_mut().zip(tr.iter()) {
            avg_cdf_2d(l, r, nsymbs, wt_left, wt_tr);
        }
    }

    #[inline]
    fn avg_cdf_4d<const A: usize, const B: usize, const C: usize, const N: usize>(
        left: &mut [[[[aom_cdf_prob; N]; C]; B]; A],
        tr: &[[[[aom_cdf_prob; N]; C]; B]; A],
        nsymbs: usize,
        wt_left: i32,
        wt_tr: i32,
    ) {
        for (l, r) in left.iter_mut().zip(tr.iter()) {
            avg_cdf_3d(l, r, nsymbs, wt_left, wt_tr);
        }
    }

    fn avg_nmv(left: &mut nmv_context, tr: &nmv_context, wt_left: i32, wt_tr: i32) {
        avg_cdf_1d(&mut left.joints_cdf, &tr.joints_cdf, 4, wt_left, wt_tr);
        for (lc, rc) in left.comps.iter_mut().zip(tr.comps.iter()) {
            avg_cdf_1d(&mut lc.classes_cdf, &rc.classes_cdf, 11, wt_left, wt_tr);
            avg_cdf_2d(&mut lc.class0_fp_cdf, &rc.class0_fp_cdf, 4, wt_left, wt_tr);
            avg_cdf_1d(&mut lc.fp_cdf, &rc.fp_cdf, 4, wt_left, wt_tr);
            avg_cdf_1d(&mut lc.sign_cdf, &rc.sign_cdf, 2, wt_left, wt_tr);
            avg_cdf_1d(&mut lc.class0_hp_cdf, &rc.class0_hp_cdf, 2, wt_left, wt_tr);
            avg_cdf_1d(&mut lc.hp_cdf, &rc.hp_cdf, 2, wt_left, wt_tr);
            avg_cdf_1d(&mut lc.class0_cdf, &rc.class0_cdf, 2, wt_left, wt_tr);
            avg_cdf_2d(&mut lc.bits_cdf, &rc.bits_cdf, 2, wt_left, wt_tr);
        }
    }

    pub(super) fn avg_cdf_symbols(
        left: &mut FRAME_CONTEXT,
        tr: &FRAME_CONTEXT,
        wt_left: i32,
        wt_tr: i32,
    ) {
        avg_cdf_3d(&mut left.txb_skip_cdf, &tr.txb_skip_cdf, 2, wt_left, wt_tr);
        avg_cdf_4d(
            &mut left.eob_extra_cdf,
            &tr.eob_extra_cdf,
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_3d(&mut left.dc_sign_cdf, &tr.dc_sign_cdf, 2, wt_left, wt_tr);
        avg_cdf_3d(
            &mut left.eob_flag_cdf16,
            &tr.eob_flag_cdf16,
            5,
            wt_left,
            wt_tr,
        );
        avg_cdf_3d(
            &mut left.eob_flag_cdf32,
            &tr.eob_flag_cdf32,
            6,
            wt_left,
            wt_tr,
        );
        avg_cdf_3d(
            &mut left.eob_flag_cdf64,
            &tr.eob_flag_cdf64,
            7,
            wt_left,
            wt_tr,
        );
        avg_cdf_3d(
            &mut left.eob_flag_cdf128,
            &tr.eob_flag_cdf128,
            8,
            wt_left,
            wt_tr,
        );
        avg_cdf_3d(
            &mut left.eob_flag_cdf256,
            &tr.eob_flag_cdf256,
            9,
            wt_left,
            wt_tr,
        );
        avg_cdf_3d(
            &mut left.eob_flag_cdf512,
            &tr.eob_flag_cdf512,
            10,
            wt_left,
            wt_tr,
        );
        avg_cdf_3d(
            &mut left.eob_flag_cdf1024,
            &tr.eob_flag_cdf1024,
            11,
            wt_left,
            wt_tr,
        );
        avg_cdf_4d(
            &mut left.coeff_base_eob_cdf,
            &tr.coeff_base_eob_cdf,
            3,
            wt_left,
            wt_tr,
        );
        avg_cdf_4d(
            &mut left.coeff_base_cdf,
            &tr.coeff_base_cdf,
            4,
            wt_left,
            wt_tr,
        );
        avg_cdf_4d(&mut left.coeff_br_cdf, &tr.coeff_br_cdf, 4, wt_left, wt_tr);
        avg_cdf_2d(&mut left.newmv_cdf, &tr.newmv_cdf, 2, wt_left, wt_tr);
        avg_cdf_2d(&mut left.zeromv_cdf, &tr.zeromv_cdf, 2, wt_left, wt_tr);
        avg_cdf_2d(&mut left.refmv_cdf, &tr.refmv_cdf, 2, wt_left, wt_tr);
        avg_cdf_2d(&mut left.drl_cdf, &tr.drl_cdf, 2, wt_left, wt_tr);
        avg_cdf_2d(
            &mut left.inter_compound_mode_cdf,
            &tr.inter_compound_mode_cdf,
            (1 + NEW_NEWMV as i32 - NEAREST_NEARESTMV as i32) as usize,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.compound_type_cdf,
            &tr.compound_type_cdf,
            MASKED_COMPOUND_TYPES as usize,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.wedge_idx_cdf,
            &tr.wedge_idx_cdf,
            16,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.interintra_cdf,
            &tr.interintra_cdf,
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.wedge_interintra_cdf,
            &tr.wedge_interintra_cdf,
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.interintra_mode_cdf,
            &tr.interintra_mode_cdf,
            INTERINTRA_MODES as usize,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.motion_mode_cdf,
            &tr.motion_mode_cdf,
            MOTION_MODES as usize,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(&mut left.obmc_cdf, &tr.obmc_cdf, 2, wt_left, wt_tr);
        avg_cdf_2d(
            &mut left.palette_y_size_cdf,
            &tr.palette_y_size_cdf,
            PALETTE_SIZES as usize,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.palette_uv_size_cdf,
            &tr.palette_uv_size_cdf,
            PALETTE_SIZES as usize,
            wt_left,
            wt_tr,
        );
        for j in 0..PALETTE_SIZES as usize {
            let nsymbs = j + PALETTE_MIN_SIZE as usize;
            avg_cdf_2d(
                &mut left.palette_y_color_index_cdf[j],
                &tr.palette_y_color_index_cdf[j],
                nsymbs,
                wt_left,
                wt_tr,
            );
            avg_cdf_2d(
                &mut left.palette_uv_color_index_cdf[j],
                &tr.palette_uv_color_index_cdf[j],
                nsymbs,
                wt_left,
                wt_tr,
            );
        }
        avg_cdf_3d(
            &mut left.palette_y_mode_cdf,
            &tr.palette_y_mode_cdf,
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.palette_uv_mode_cdf,
            &tr.palette_uv_mode_cdf,
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.comp_inter_cdf,
            &tr.comp_inter_cdf,
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_3d(
            &mut left.single_ref_cdf,
            &tr.single_ref_cdf,
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.comp_ref_type_cdf,
            &tr.comp_ref_type_cdf,
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_3d(
            &mut left.uni_comp_ref_cdf,
            &tr.uni_comp_ref_cdf,
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_3d(&mut left.comp_ref_cdf, &tr.comp_ref_cdf, 2, wt_left, wt_tr);
        avg_cdf_3d(
            &mut left.comp_bwdref_cdf,
            &tr.comp_bwdref_cdf,
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.txfm_partition_cdf,
            &tr.txfm_partition_cdf,
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.compound_index_cdf,
            &tr.compound_index_cdf,
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.comp_group_idx_cdf,
            &tr.comp_group_idx_cdf,
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.skip_mode_cdfs,
            &tr.skip_mode_cdfs,
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.skip_txfm_cdfs,
            &tr.skip_txfm_cdfs,
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.intra_inter_cdf,
            &tr.intra_inter_cdf,
            2,
            wt_left,
            wt_tr,
        );

        avg_nmv(&mut left.nmvc, &tr.nmvc, wt_left, wt_tr);
        avg_nmv(&mut left.ndvc, &tr.ndvc, wt_left, wt_tr);

        avg_cdf_1d(&mut left.intrabc_cdf, &tr.intrabc_cdf, 2, wt_left, wt_tr);
        avg_cdf_2d(&mut left.seg.pred_cdf, &tr.seg.pred_cdf, 2, wt_left, wt_tr);
        avg_cdf_2d(
            &mut left.seg.spatial_pred_seg_cdf,
            &tr.seg.spatial_pred_seg_cdf,
            8,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.filter_intra_cdfs,
            &tr.filter_intra_cdfs,
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_1d(
            &mut left.filter_intra_mode_cdf,
            &tr.filter_intra_mode_cdf,
            FILTER_INTRA_MODES as usize,
            wt_left,
            wt_tr,
        );
        avg_cdf_1d(
            &mut left.switchable_restore_cdf,
            &tr.switchable_restore_cdf,
            RESTORE_SWITCHABLE_TYPES as usize,
            wt_left,
            wt_tr,
        );
        avg_cdf_1d(
            &mut left.wiener_restore_cdf,
            &tr.wiener_restore_cdf,
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_1d(
            &mut left.sgrproj_restore_cdf,
            &tr.sgrproj_restore_cdf,
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.y_mode_cdf,
            &tr.y_mode_cdf,
            INTRA_MODES as usize,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.uv_mode_cdf[0],
            &tr.uv_mode_cdf[0],
            UV_INTRA_MODES as usize - 1,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.uv_mode_cdf[1],
            &tr.uv_mode_cdf[1],
            UV_INTRA_MODES as usize,
            wt_left,
            wt_tr,
        );

        for i in 0..PARTITION_CONTEXTS as usize {
            let nsymbs = if i < 4 {
                4
            } else if i < 16 {
                10
            } else {
                8
            };
            avg_cdf_1d(
                &mut left.partition_cdf[i],
                &tr.partition_cdf[i],
                nsymbs,
                wt_left,
                wt_tr,
            );
        }

        avg_cdf_2d(
            &mut left.switchable_interp_cdf,
            &tr.switchable_interp_cdf,
            SWITCHABLE_FILTERS as usize,
            wt_left,
            wt_tr,
        );
        avg_cdf_3d(
            &mut left.kf_y_cdf,
            &tr.kf_y_cdf,
            INTRA_MODES as usize,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.angle_delta_cdf,
            &tr.angle_delta_cdf,
            7,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.tx_size_cdf[0],
            &tr.tx_size_cdf[0],
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.tx_size_cdf[1],
            &tr.tx_size_cdf[1],
            3,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.tx_size_cdf[2],
            &tr.tx_size_cdf[2],
            3,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.tx_size_cdf[3],
            &tr.tx_size_cdf[3],
            3,
            wt_left,
            wt_tr,
        );
        avg_cdf_1d(&mut left.delta_q_cdf, &tr.delta_q_cdf, 4, wt_left, wt_tr);
        avg_cdf_1d(&mut left.delta_lf_cdf, &tr.delta_lf_cdf, 4, wt_left, wt_tr);
        for i in 0..FRAME_LF_COUNT as usize {
            avg_cdf_1d(
                &mut left.delta_lf_multi_cdf[i],
                &tr.delta_lf_multi_cdf[i],
                4,
                wt_left,
                wt_tr,
            );
        }
        avg_cdf_3d(
            &mut left.intra_ext_tx_cdf[1],
            &tr.intra_ext_tx_cdf[1],
            7,
            wt_left,
            wt_tr,
        );
        avg_cdf_3d(
            &mut left.intra_ext_tx_cdf[2],
            &tr.intra_ext_tx_cdf[2],
            5,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.inter_ext_tx_cdf[1],
            &tr.inter_ext_tx_cdf[1],
            16,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.inter_ext_tx_cdf[2],
            &tr.inter_ext_tx_cdf[2],
            12,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.inter_ext_tx_cdf[3],
            &tr.inter_ext_tx_cdf[3],
            2,
            wt_left,
            wt_tr,
        );
        avg_cdf_1d(
            &mut left.cfl_sign_cdf,
            &tr.cfl_sign_cdf,
            (CFL_SIGNS as i32 * CFL_SIGNS as i32 - 1) as usize,
            wt_left,
            wt_tr,
        );
        avg_cdf_2d(
            &mut left.cfl_alpha_cdf,
            &tr.cfl_alpha_cdf,
            16,
            wt_left,
            wt_tr,
        );
    }

    #[inline]
    pub(super) fn neighbor_is_low_motion(mode: PREDICTION_MODE, mv_row: i16, mv_col: i16) -> bool {
        const THR: i32 = 24;
        !(mode as i32 >= INTRA_MODE_END as i32
            && (i32::from(mv_row).wrapping_abs() > THR || i32::from(mv_col).wrapping_abs() > THR))
    }

    #[inline]
    pub(super) fn sad_blk_64x64_index(
        sb_size: BLOCK_SIZE,
        mib_size: i32,
        mi_cols: i32,
        mi_row: i32,
        mi_col: i32,
    ) -> usize {
        let sb_size_by_mb = if sb_size as i32 == BLOCK_128X128 as i32 {
            mib_size >> 1
        } else {
            mib_size
        };
        let sb_cols = (mi_cols + sb_size_by_mb - 1) / sb_size_by_mb;
        let sbi_col = mi_col / sb_size_by_mb;
        let sbi_row = mi_row / sb_size_by_mb;
        (sbi_col + sbi_row * sb_cols) as usize
    }

    #[inline]
    pub(super) fn is_low_motion_sad(blk_sad: u32, sad_arr: [u32; 4]) -> bool {
        let scaled = blk_sad.wrapping_mul(5) >> 3;
        scaled < sad_arr[0] && scaled < sad_arr[1] && scaled < sad_arr[2] && scaled < sad_arr[3]
    }

    pub(super) fn classify_source_content_sb(
        tmp_sse: u32,
        tmp_variance: u32,
        increase_source_sad_thresh: bool,
        cur_lighting_change: i32,
        cur_low_sumdiff: i32,
    ) -> SourceContentUpdate {
        let mut thresh_verylow = 10000_u64;
        let mut thresh_low = [100000_u64, 36000_u64];
        let mut thresh_high = 1000000_u64;
        if increase_source_sad_thresh {
            thresh_high <<= 1;
            thresh_low[0] <<= 1;
            thresh_verylow <<= 1;
        }
        const SUM_SQ_THRESH: u64 = 10000;

        let source_sad_rd = if u64::from(tmp_sse) < thresh_low[1] {
            Some(kLowSad)
        } else {
            None
        };
        if tmp_sse == 0 {
            return SourceContentUpdate {
                source_sad_rd,
                source_sad_nonrd: Some(kZeroSad),
                early_return_zero_sad: true,
                lighting_change: false,
                low_sumdiff: false,
                clear_force_fixed_part: false,
            };
        }

        let source_sad_nonrd = if u64::from(tmp_sse) < thresh_verylow {
            Some(kVeryLowSad)
        } else if u64::from(tmp_sse) < thresh_low[0] {
            Some(kLowSad)
        } else if u64::from(tmp_sse) > thresh_high {
            Some(kHighSad)
        } else {
            None
        };

        let diff = u64::from(tmp_sse.wrapping_sub(tmp_variance));
        let lighting_change = tmp_variance < (tmp_sse >> 1) && diff > SUM_SQ_THRESH;
        let low_sumdiff = diff < (SUM_SQ_THRESH >> 1);
        let eff_lighting = cur_lighting_change != 0 || lighting_change;
        let eff_low_sumdiff = cur_low_sumdiff != 0 || low_sumdiff;
        let clear_force_fixed_part = u64::from(tmp_sse) > (thresh_high.wrapping_mul(7) >> 3)
            && !eff_lighting
            && !eff_low_sumdiff;

        SourceContentUpdate {
            source_sad_rd,
            source_sad_nonrd,
            early_return_zero_sad: false,
            lighting_change,
            low_sumdiff,
            clear_force_fixed_part,
        }
    }

    #[inline]
    pub(super) fn rtc_tf_variance_threshold(
        use_rtc_tf: i32,
        avg_q_step: i32,
        ac_q_step: i32,
    ) -> u32 {
        (if use_rtc_tf == 1 {
            clamp(avg_q_step, 250, 1000) * ac_q_step
        } else {
            250 * ac_q_step
        }) as u32
    }

    #[inline]
    pub(super) fn blend_row_avg_u8(src: &mut [u8], last: &[u8]) {
        for (s, &l) in src.iter_mut().zip(last.iter()) {
            *s = ((i32::from(l) + i32::from(*s)) >> 1) as u8;
        }
    }

    pub(super) fn skip_cost_update(
        mib_size: i32,
        mib_size_log2: i32,
        tile_mi_row_start: i32,
        tile_mi_row_end: i32,
        tile_mi_col_start: i32,
        mi_row: i32,
        mi_col: i32,
        upd_level: INTERNAL_COST_UPDATE_TYPE,
    ) -> bool {
        if upd_level as u32 == INTERNAL_COST_UPD_SB as u32 {
            return false;
        }
        if upd_level as u32 == INTERNAL_COST_UPD_OFF as u32 {
            return true;
        }
        if mi_col != tile_mi_col_start {
            return true;
        }
        if upd_level as u32 == INTERNAL_COST_UPD_SBROW_SET as u32 {
            let sb_row = (mi_row - tile_mi_row_start) >> mib_size_log2;
            let sb_size = mib_size * MI_SIZE;
            let tile_height = (tile_mi_row_end - tile_mi_row_start) * MI_SIZE;
            let update_freq_sb_rows = if sb_size != MAX_SB_SIZE { 4 } else { 2 };
            let update_freq_num_rows = sb_size * update_freq_sb_rows;
            let num_updates_per_tile =
                (tile_height + update_freq_num_rows - 1) / update_freq_num_rows;
            let num_rows_update_per_tile = num_updates_per_tile * sb_size;
            let num_sb_rows_per_update =
                (tile_height + num_rows_update_per_tile - 1) / num_rows_update_per_tile;
            if sb_row % num_sb_rows_per_update != 0 {
                return true;
            }
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn plan_cost_updates(
        disable_cdf_update: bool,
        mib_size: i32,
        mib_size_log2: i32,
        tile_mi_row_start: i32,
        tile_mi_row_end: i32,
        tile_mi_col_start: i32,
        mi_row: i32,
        mi_col: i32,
        coeff_lvl: INTERNAL_COST_UPDATE_TYPE,
        mode_lvl: INTERNAL_COST_UPDATE_TYPE,
        mv_lvl: INTERNAL_COST_UPDATE_TYPE,
        dv_lvl: INTERNAL_COST_UPDATE_TYPE,
        is_intra_only: bool,
        allow_intrabc: bool,
        is_stat_gen: bool,
    ) -> CostUpdatePlan {
        if disable_cdf_update {
            return CostUpdatePlan {
                coeff: false,
                mode: false,
                mv: false,
                dv: false,
            };
        }

        let check_level = |lvl: INTERNAL_COST_UPDATE_TYPE, line: u32| -> bool {
            match lvl as u32 {
                0 | 1 => false,
                2 | 3 | 4 => true,
                _ => {
                    c_assert!(
                        false,
                        c"0",
                        c"upstream/aom/av1/encoder/encodeframe_utils.c",
                        line,
                        c"av1_set_cost_upd_freq"
                    );
                    false
                }
            }
        };

        let coeff = check_level(coeff_lvl, 1645)
            && !skip_cost_update(
                mib_size,
                mib_size_log2,
                tile_mi_row_start,
                tile_mi_row_end,
                tile_mi_col_start,
                mi_row,
                mi_col,
                coeff_lvl,
            );
        let mode = check_level(mode_lvl, 1660)
            && !skip_cost_update(
                mib_size,
                mib_size_log2,
                tile_mi_row_start,
                tile_mi_row_end,
                tile_mi_col_start,
                mi_row,
                mi_col,
                mode_lvl,
            );
        let mv = check_level(mv_lvl, 1676)
            && !is_intra_only
            && !skip_cost_update(
                mib_size,
                mib_size_log2,
                tile_mi_row_start,
                tile_mi_row_end,
                tile_mi_col_start,
                mi_row,
                mi_col,
                mv_lvl,
            );
        let dv = check_level(dv_lvl, 1690)
            && allow_intrabc
            && !is_stat_gen
            && !skip_cost_update(
                mib_size,
                mib_size_log2,
                tile_mi_row_start,
                tile_mi_row_end,
                tile_mi_col_start,
                mi_row,
                mi_col,
                dv_lvl,
            );
        CostUpdatePlan {
            coeff,
            mode,
            mv,
            dv,
        }
    }

    #[inline]
    pub(super) fn src_diff_buf_elems(plane: i32, subsampling_x: i32, subsampling_y: i32) -> usize {
        let subsampling_xy = if plane != 0 {
            subsampling_x + subsampling_y
        } else {
            0
        };
        (MAX_SB_SQUARE >> subsampling_xy) as usize
    }

    #[inline]
    pub(super) fn should_alloc_winner_mode_stats(
        is_stat_gen: bool,
        use_nonrd_pick_mode: i32,
        hybrid_intra_pickmode: i32,
        multi_winner_mode_type: MULTI_WINNER_MODE_TYPE,
    ) -> bool {
        !(is_stat_gen
            || (use_nonrd_pick_mode != 0 && hybrid_intra_pickmode == 0)
            || multi_winner_mode_type as i32 == MULTI_WINNER_MODE_OFF as i32)
    }

    #[inline]
    pub(super) fn blk_has_rows_and_cols(has_rows: i32, has_cols: i32) -> bool {
        has_rows != 0 && has_cols != 0
    }

    #[inline]
    pub(super) fn is_whole_blk_in_frame(
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        mi_rows: i32,
        mi_cols: i32,
    ) -> bool {
        mi_row + i32::from(mi_size_high[bsize as usize]) <= mi_rows
            && mi_col + i32::from(mi_size_wide[bsize as usize]) <= mi_cols
    }

    pub(super) fn num_refs_to_disable(
        selective_ref_frame: i32,
        ref_frame_flags: i32,
        last2_display_order_hint: u32,
        cur_frame_display_index: u32,
        twopass_coded_error: Option<f64>,
    ) -> u32 {
        let mut count = 0_u32;
        if selective_ref_frame >= 3 {
            count = count.wrapping_add(1);
            if selective_ref_frame >= 6 {
                count = count.wrapping_add(2);
            } else if selective_ref_frame == 5
                && (ref_frame_flags & av1_ref_frame_flag_list[LAST2_FRAME as usize] as i32) != 0
            {
                let last2_frame_dist = av1_encoder_get_relative_dist(
                    last2_display_order_hint as i32,
                    cur_frame_display_index as i32,
                );
                if last2_frame_dist.wrapping_abs() > 2 {
                    count = count.wrapping_add(1);
                } else if let Some(coded_error) = twopass_coded_error {
                    if coded_error < 100.0_f64 {
                        count = count.wrapping_add(1);
                    }
                }
            }
        }
        count
    }

    #[inline]
    pub(super) fn max_allowed_ref_frames(
        max_reference_frames: u32,
        num_refs_to_disable: u32,
    ) -> i32 {
        let max_for_speed = (INTER_REFS_PER_FRAME as u32).wrapping_sub(num_refs_to_disable);
        max_for_speed.min(max_reference_frames) as i32
    }

    pub(super) fn enforce_max_ref_frames(ref_frame_flags: &mut i32, max_allowed_refs: i32) {
        let mut total_valid_refs = 0_i32;
        for rf in LAST_FRAME as usize..=ALTREF_FRAME as usize {
            if (*ref_frame_flags & av1_ref_frame_flag_list[rf] as i32) != 0 {
                total_valid_refs += 1;
            }
        }
        for &ref_frame_to_disable in &disable_order[..4] {
            if total_valid_refs <= max_allowed_refs {
                break;
            }
            if (*ref_frame_flags & av1_ref_frame_flag_list[ref_frame_to_disable as usize] as i32)
                == 0
            {
                continue;
            }
            match ref_frame_to_disable as i32 {
                3 => *ref_frame_flags &= !(AOM_LAST3_FLAG as i32),
                2 => *ref_frame_flags &= !(AOM_LAST2_FLAG as i32),
                6 => *ref_frame_flags &= !(AOM_ALT2_FLAG as i32),
                5 => *ref_frame_flags &= !(AOM_GOLD_FLAG as i32),
                _ => {
                    c_assert!(
                        false,
                        c"0",
                        c"upstream/aom/av1/encoder/encodeframe_utils.h",
                        578,
                        c"enforce_max_ref_frames"
                    );
                }
            }
            total_valid_refs -= 1;
        }
        c_assert!(
            total_valid_refs <= max_allowed_refs,
            c"total_valid_refs <= max_allowed_refs",
            c"upstream/aom/av1/encoder/encodeframe_utils.h",
            582,
            c"enforce_max_ref_frames"
        );
    }

    #[inline]
    pub(super) fn assert_nonneg_frame(frm: i32) {
        c_assert!(
            frm >= 0,
            c"frm >= 0",
            c"upstream/aom/av1/encoder/encodeframe_utils.h",
            331,
            c"read_one_frame_stats"
        );
    }

    #[inline]
    pub(super) fn assert_ssim_tuning(tuning: u32) {
        c_assert!(
            tuning == AOM_TUNE_SSIM as u32
                || tuning == AOM_TUNE_IQ as u32
                || tuning == AOM_TUNE_SSIMULACRA2 as u32,
            c"cpi->oxcf.tune_cfg.tuning == AOM_TUNE_SSIM || cpi->oxcf.tune_cfg.tuning == AOM_TUNE_IQ || cpi->oxcf.tune_cfg.tuning == AOM_TUNE_SSIMULACRA2",
            c"upstream/aom/av1/encoder/encodeframe_utils.c",
            53,
            c"av1_set_ssim_rdmult"
        );
    }

    #[inline]
    pub(super) fn assert_gf_idx(gf_size: i32, gf_idx: i32, line: u32, func: &::core::ffi::CStr) {
        c_assert!(
            !(gf_size > 0) || gf_idx < gf_size,
            c"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)",
            c"upstream/aom/av1/encoder/encodeframe_utils.c",
            line,
            func
        );
    }

    #[inline]
    pub(super) fn assert_hdr_10bit(bd: aom_bit_depth_t) {
        c_assert!(
            bd as u32 == AOM_BITS_10 as u32,
            c"cm->seq_params->bit_depth == AOM_BITS_10",
            c"upstream/aom/av1/encoder/encodeframe_utils.c",
            1015,
            c"av1_get_q_for_hdr"
        );
    }

    #[inline]
    pub(super) fn update_state_prepare(
        td: &mut ThreadData,
        ctx: &PICK_MODE_CONTEXT,
        mi_addr: &mut MB_MODE_INFO,
        bsize: BLOCK_SIZE,
        ref_frame_type: usize,
        num_planes: usize,
    ) -> (i32, i32) {
        c_assert!(
            (bsize as i32) < BLOCK_SIZES_ALL as i32,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/encodeframe_utils.c",
            202,
            c"av1_update_state"
        );
        c_assert!(
            ctx.mic.bsize as i32 == bsize as i32,
            c"mi->bsize == bsize",
            c"upstream/aom/av1/encoder/encodeframe_utils.c",
            203,
            c"av1_update_state"
        );
        let bw = i32::from(mi_size_wide[bsize as usize]);
        let bh = i32::from(mi_size_high[bsize as usize]);
        *mi_addr = ctx.mic;
        let x = &mut td.mb;
        x.mbmi_ext.ref_mv_stack[ref_frame_type] = ctx.mbmi_ext_best.ref_mv_stack;
        x.mbmi_ext.weight[ref_frame_type] = ctx.mbmi_ext_best.weight;
        x.mbmi_ext.mode_context[ref_frame_type] = ctx.mbmi_ext_best.mode_context;
        x.mbmi_ext.ref_mv_count[ref_frame_type] = ctx.mbmi_ext_best.ref_mv_count;
        x.mbmi_ext.global_mvs = ctx.mbmi_ext_best.global_mvs;
        x.txfm_search_info.skip_txfm = ctx.rd_stats.skip_txfm;
        x.e_mbd.tx_type_map = ctx.tx_type_map;
        x.e_mbd.tx_type_map_stride = bw;
        for i in 0..num_planes {
            x.plane[i].coeff = ctx.coeff[i];
            x.plane[i].qcoeff = ctx.qcoeff[i];
            x.plane[i].dqcoeff = ctx.dqcoeff[i];
            x.plane[i].eobs = ctx.eobs[i];
            x.plane[i].txb_entropy_ctx = ctx.txb_entropy_ctx[i];
        }
        x.e_mbd.plane[0].color_index_map = ctx.color_index_map[0];
        x.e_mbd.plane[1].color_index_map = ctx.color_index_map[1];
        (bw, bh)
    }

    #[inline]
    pub(super) fn update_state_seg_costs(
        td: &mut ThreadData,
        seg_id: u8,
        spatial_pred: u8,
        cdf_num: usize,
        last_active_segid: i32,
        pred_segment_id: u8,
        tmp_pred_ctx: usize,
    ) {
        let coded_id = av1_neg_interleave(
            i32::from(seg_id),
            i32::from(spatial_pred),
            last_active_segid + 1,
        ) as usize;
        let spatial_cost = td.mb.mode_costs.spatial_pred_cost[cdf_num][coded_id] as u64;
        td.rd_counts.seg_tmp_pred_cost[0] =
            td.rd_counts.seg_tmp_pred_cost[0].wrapping_add(spatial_cost);
        let use_tmp_pred = usize::from(pred_segment_id == seg_id);
        td.rd_counts.seg_tmp_pred_cost[1] = td.rd_counts.seg_tmp_pred_cost[1]
            .wrapping_add(td.mb.mode_costs.tmp_pred_cost[tmp_pred_ctx][use_tmp_pred] as u64);
        if use_tmp_pred == 0 {
            td.rd_counts.seg_tmp_pred_cost[1] =
                td.rd_counts.seg_tmp_pred_cost[1].wrapping_add(spatial_cost);
        }
    }

    #[inline]
    pub(super) fn update_filter_type_count_step(
        counts: &mut FRAME_COUNTS,
        ctx_idx: usize,
        filter: InterpFilter,
    ) {
        c_assert!(
            (filter as i32) < SWITCHABLE_FILTERS as i32,
            c"filter < SWITCHABLE_FILTERS",
            c"upstream/aom/av1/encoder/encodeframe_utils.c",
            156,
            c"update_filter_type_count"
        );
        counts.switchable_interp[ctx_idx][filter as usize] =
            counts.switchable_interp[ctx_idx][filter as usize].wrapping_add(1);
    }

    pub(super) fn update_inter_mode_stats(
        fc: &mut FRAME_CONTEXT,
        mode: PREDICTION_MODE,
        mode_context: i16,
        mut upd: impl FnMut(&mut [aom_cdf_prob], i8, i32),
    ) {
        let mode_ctx = (i32::from(mode_context) & NEWMV_CTX_MASK) as usize;
        if mode as i32 == NEWMV as i32 {
            upd(&mut fc.newmv_cdf[mode_ctx], 0, 2);
            return;
        }
        upd(&mut fc.newmv_cdf[mode_ctx], 1, 2);
        let mode_ctx = ((i32::from(mode_context) >> GLOBALMV_OFFSET) & GLOBALMV_CTX_MASK) as usize;
        if mode as i32 == GLOBALMV as i32 {
            upd(&mut fc.zeromv_cdf[mode_ctx], 0, 2);
            return;
        }
        upd(&mut fc.zeromv_cdf[mode_ctx], 1, 2);
        let mode_ctx = ((i32::from(mode_context) >> REFMV_OFFSET) & REFMV_CTX_MASK) as usize;
        upd(
            &mut fc.refmv_cdf[mode_ctx],
            i8::from(mode as i32 != NEARESTMV as i32),
            2,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn sum_intra_stats(
        fc: &mut FRAME_CONTEXT,
        mbmi: &MB_MODE_INFO,
        intraonly: bool,
        filter_intra_allowed: bool,
        is_chroma_ref: bool,
        cfl_allowed: u8,
        allow_screen_content_tools: bool,
        palette_mode_ctx: usize,
        mut upd: impl FnMut(&mut [aom_cdf_prob], i8, i32),
    ) {
        let y_mode = mbmi.mode;
        let bsize = mbmi.bsize;
        if !intraonly {
            let sg = size_group_lookup[bsize as usize] as usize;
            upd(&mut fc.y_mode_cdf[sg], y_mode as i8, INTRA_MODES as i32);
        }
        if filter_intra_allowed {
            let use_fi = mbmi.filter_intra_mode_info.use_filter_intra;
            upd(&mut fc.filter_intra_cdfs[bsize as usize], use_fi as i8, 2);
            if use_fi != 0 {
                upd(
                    &mut fc.filter_intra_mode_cdf,
                    mbmi.filter_intra_mode_info.filter_intra_mode as i8,
                    FILTER_INTRA_MODES as i32,
                );
            }
        }
        if av1_is_directional_mode(y_mode) != 0 && av1_use_angle_delta(bsize) != 0 {
            let dir_idx = (y_mode as i32 - V_PRED as i32) as usize;
            upd(
                &mut fc.angle_delta_cdf[dir_idx],
                (i32::from(mbmi.angle_delta[PLANE_TYPE_Y as usize]) + MAX_ANGLE_DELTA) as i8,
                2 * MAX_ANGLE_DELTA + 1,
            );
        }
        if !is_chroma_ref {
            return;
        }
        let uv_mode = mbmi.uv_mode;
        upd(
            &mut fc.uv_mode_cdf[cfl_allowed as usize][y_mode as usize],
            uv_mode as i8,
            UV_INTRA_MODES as i32 - i32::from(cfl_allowed == 0),
        );
        if uv_mode as i32 == UV_CFL_PRED as i32 {
            let joint_sign = mbmi.cfl_alpha_signs;
            let idx = i32::from(mbmi.cfl_alpha_idx);
            upd(
                &mut fc.cfl_sign_cdf,
                joint_sign,
                CFL_SIGNS as i32 * CFL_SIGNS as i32 - 1,
            );
            if let Some(u_idx) = cfl_u_cdf_index(joint_sign) {
                upd(
                    &mut fc.cfl_alpha_cdf[u_idx],
                    (idx >> CFL_ALPHABET_SIZE_LOG2) as i8,
                    CFL_ALPHABET_SIZE,
                );
            }
            if let Some(v_idx) = cfl_v_cdf_index(joint_sign) {
                upd(
                    &mut fc.cfl_alpha_cdf[v_idx],
                    (idx & (CFL_ALPHABET_SIZE - 1)) as i8,
                    CFL_ALPHABET_SIZE,
                );
            }
        }
        let intra_mode = get_uv_mode(uv_mode) as PREDICTION_MODE;
        if av1_is_directional_mode(intra_mode) != 0 && av1_use_angle_delta(bsize) != 0 {
            let dir_idx = (intra_mode as i32 - V_PRED as i32) as usize;
            upd(
                &mut fc.angle_delta_cdf[dir_idx],
                (i32::from(mbmi.angle_delta[PLANE_TYPE_UV as usize]) + MAX_ANGLE_DELTA) as i8,
                2 * MAX_ANGLE_DELTA + 1,
            );
        }
        if av1_allow_palette(i32::from(allow_screen_content_tools), bsize) != 0 {
            let pmi = &mbmi.palette_mode_info;
            let palette_bsize_ctx = av1_get_palette_bsize_ctx(bsize) as usize;
            if y_mode as i32 == DC_PRED as i32 {
                let n = i32::from(pmi.palette_size[0]);
                upd(
                    &mut fc.palette_y_mode_cdf[palette_bsize_ctx][palette_mode_ctx],
                    i8::from(n > 0),
                    2,
                );
                if n > 0 {
                    upd(
                        &mut fc.palette_y_size_cdf[palette_bsize_ctx],
                        (n - PALETTE_MIN_SIZE) as i8,
                        PALETTE_SIZES as i32,
                    );
                }
            }
            if uv_mode as i32 == UV_DC_PRED as i32 {
                let n = i32::from(pmi.palette_size[1]);
                let uv_ctx = usize::from(pmi.palette_size[0] > 0);
                upd(&mut fc.palette_uv_mode_cdf[uv_ctx], i8::from(n > 0), 2);
                if n > 0 {
                    upd(
                        &mut fc.palette_uv_size_cdf[palette_bsize_ctx],
                        (n - PALETTE_MIN_SIZE) as i8,
                        PALETTE_SIZES as i32,
                    );
                }
            }
        }
    }

    pub(super) fn run_fixed_partitioning(
        mib_size: i32,
        mi_rows_remaining: i32,
        mi_cols_remaining: i32,
        mi_alloc_bsize: BLOCK_SIZE,
        bsize: BLOCK_SIZE,
        mut set_cell: impl FnMut(i32, i32, BLOCK_SIZE),
    ) {
        let mut bh = i32::from(mi_size_high[bsize as usize]);
        let bw_in = i32::from(mi_size_wide[bsize as usize]);
        c_assert!(
            bsize as i32 >= mi_alloc_bsize as i32,
            c"bsize >= mi_params->mi_alloc_bsize && \"Attempted to use bsize < mi_params->mi_alloc_bsize\"",
            c"upstream/aom/av1/encoder/encodeframe_utils.c",
            648,
            c"av1_set_fixed_partitioning"
        );
        c_assert!(
            mi_rows_remaining > 0 && mi_cols_remaining > 0,
            c"(mi_rows_remaining > 0) && (mi_cols_remaining > 0)",
            c"upstream/aom/av1/encoder/encodeframe_utils.c",
            649,
            c"av1_set_fixed_partitioning"
        );
        if mi_cols_remaining >= mib_size && mi_rows_remaining >= mib_size {
            let mut r = 0;
            while r < mib_size {
                let mut c = 0;
                while c < mib_size {
                    set_cell(r, c, bsize);
                    c += bw_in;
                }
                r += bh;
            }
        } else {
            let mut r = 0;
            while r < mib_size {
                let mut bw = bw_in;
                let mut c = 0;
                while c < mib_size {
                    let cell_bs = find_partition_size(
                        bsize,
                        mi_rows_remaining - r,
                        mi_cols_remaining - c,
                        &mut bh,
                        &mut bw,
                    );
                    set_cell(r, c, cell_bs);
                    c += bw;
                }
                r += bh;
            }
        }
    }

    pub(super) fn is_leaf_split_partition(
        mi_rows: i32,
        mi_cols: i32,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        mut part_at: impl FnMut(i32, i32, BLOCK_SIZE) -> PARTITION_TYPE,
    ) -> i32 {
        let hbs = i32::from(mi_size_wide[bsize as usize]) / 2;
        c_assert!(
            bsize as i32 >= BLOCK_8X8 as i32,
            c"bsize >= BLOCK_8X8",
            c"upstream/aom/av1/encoder/encodeframe_utils.c",
            675,
            c"av1_is_leaf_split_partition"
        );
        let subsize = get_partition_subsize(bsize, PARTITION_SPLIT as PARTITION_TYPE);
        for i in 0..4 {
            let (r, c) = (mi_row + (i >> 1) * hbs, mi_col + (i & 1) * hbs);
            if r >= mi_rows || c >= mi_cols {
                return 0;
            }
            if part_at(r, c, subsize) as i32 != PARTITION_NONE as i32
                && subsize as i32 != BLOCK_8X8 as i32
            {
                return 0;
            }
        }
        1
    }

    pub(super) fn deltaq_objective_finish(
        stats: &DeltaQObjectiveStats,
        bit_depth: aom_bit_depth_t,
        base_qindex: i32,
        delta_q_res: i32,
        raw_offset: i32,
        base_rdmult: i32,
    ) -> (i32, i64) {
        let (offset, qindex) = clamp_deltaq_offset_and_qindex(raw_offset, delta_q_res, base_qindex);
        let frm_qstep = i32::from(av1_dc_quant_QTX(base_qindex, 0, bit_depth));
        let sbs_qstep = i32::from(av1_dc_quant_QTX(base_qindex, offset, bit_depth));
        let ddist = compute_deltaq_delta_dist(stats, frm_qstep, sbs_qstep, base_rdmult);
        (qindex, ddist)
    }

    pub(super) fn run_reset_mbmi(
        sb_size: BLOCK_SIZE,
        mi_alloc_bsize: BLOCK_SIZE,
        mi_alloc_stride: i32,
        mi_stride: i32,
        mi_col: i32,
        mut grid_idx_col: impl FnMut(i32) -> i32,
        mut clear_row: impl FnMut(i32, usize, Option<usize>),
    ) {
        let sb_size_mi = i32::from(mi_size_wide[sb_size as usize]);
        let mi_alloc_size_1d = i32::from(mi_size_wide[mi_alloc_bsize as usize]);
        let sb_size_alloc_mi = sb_size_mi / mi_alloc_size_1d;
        c_assert!(
            mi_alloc_stride % sb_size_alloc_mi == 0,
            c"mi_params->mi_alloc_stride % sb_size_alloc_mi == 0 && \"mi is not allocated as a multiple of sb!\"",
            c"upstream/aom/av1/encoder/encodeframe_utils.c",
            1451,
            c"av1_reset_mbmi"
        );
        c_assert!(
            mi_stride % sb_size_mi == 0,
            c"mi_params->mi_stride % sb_size_mi == 0 && \"mi_grid_base is not allocated as a multiple of sb!\"",
            c"upstream/aom/av1/encoder/encodeframe_utils.c",
            1453,
            c"av1_reset_mbmi"
        );
        let mi_rows = i32::from(mi_size_high[sb_size as usize]);
        for cur_mi_row in 0..mi_rows {
            c_assert!(
                grid_idx_col(mi_col + mi_alloc_size_1d) < mi_stride,
                c"get_mi_grid_idx(mi_params, 0, mi_col + mi_alloc_size_1d) < mi_params->mi_stride",
                c"upstream/aom/av1/encoder/encodeframe_utils.c",
                1458,
                c"av1_reset_mbmi"
            );
            let alloc_n = (cur_mi_row % mi_alloc_size_1d == 0).then_some(sb_size_alloc_mi as usize);
            clear_row(cur_mi_row, sb_size_mi as usize, alloc_n);
        }
    }

    pub(super) fn backup_sb_state_fields(
        dst: &mut SB_FIRST_PASS_STATS,
        td: &ThreadData,
        counts: &FRAME_COUNTS,
        rd_models: Option<&[InterModeRdModel; 22]>,
        current_qindex: i32,
    ) {
        dst.rd_count = td.rd_counts;
        dst.split_count = td.mb.txfm_search_info.txb_split_count as i32;
        dst.fc = *counts;
        if let Some(m) = rd_models {
            dst.inter_mode_rd_models = *m;
        }
        dst.thresh_freq_fact = td.mb.thresh_freq_fact;
        dst.current_qindex = current_qindex;
    }

    pub(super) fn restore_sb_state_fields(
        src: &SB_FIRST_PASS_STATS,
        td: &mut ThreadData,
        counts: &mut FRAME_COUNTS,
        rd_models: Option<&mut [InterModeRdModel; 22]>,
    ) -> i32 {
        td.rd_counts = src.rd_count;
        td.mb.txfm_search_info.txb_split_count = src.split_count as u32;
        *counts = src.fc;
        if let Some(m) = rd_models {
            *m = src.inter_mode_rd_models;
        }
        td.mb.thresh_freq_fact = src.thresh_freq_fact;
        src.current_qindex
    }

    #[derive(Copy, Clone)]
    pub(super) struct SrcContentCfg {
        pub inc_thresh: bool,
        pub use_rtc_tf: i32,
        pub high_source_sad: i32,
        pub frame_source_sad: u64,
        pub num_spatial_layers: i32,
        pub base_qindex: i32,
        pub avg_inter_qindex: i32,
        pub bit_depth: aom_bit_depth_t,
        pub bsize: BLOCK_SIZE,
        pub mib_size: i32,
        pub mi_cols: i32,
        pub tile_row_start: i32,
        pub tile_col_start: i32,
        pub num_planes: usize,
    }

    pub(super) struct AllocSpec {
        pub msg: &'static ::core::ffi::CStr,
        pub msg_dbg: &'static ::core::ffi::CStr,
        pub file: &'static ::core::ffi::CStr,
        pub line: i32,
        pub func: &'static ::core::ffi::CStr,
    }

    const F_EFU_C: &::core::ffi::CStr = c"upstream/aom/av1/encoder/encodeframe_utils.c";
    const F_EFU_H: &::core::ffi::CStr = c"upstream/aom/av1/encoder/encodeframe_utils.h";

    pub(super) const SP_SRC_DIFF: AllocSpec = AllocSpec {
        msg: c"Failed to allocate mb->plane[plane].src_diff",
        msg_dbg: c"Failed to allocate mb->plane[plane].src_diff at %s:%d",
        file: F_EFU_C,
        line: 1715,
        func: c"av1_alloc_src_diff_buf",
    };
    pub(super) const SP_WINNER: AllocSpec = AllocSpec {
        msg: c"Failed to allocate mb->winner_mode_stats",
        msg_dbg: c"Failed to allocate mb->winner_mode_stats at %s:%d",
        file: F_EFU_H,
        line: 463,
        func: c"allocate_winner_mode_stats",
    };
    pub(super) const SP_MB_RD: AllocSpec = AllocSpec {
        msg: c"Failed to allocate mb->txfm_search_info.mb_rd_record",
        msg_dbg: c"Failed to allocate mb->txfm_search_info.mb_rd_record at %s:%d",
        file: F_EFU_H,
        line: 477,
        func: c"av1_alloc_mb_data",
    };
    pub(super) const SP_INTER_MODES: AllocSpec = AllocSpec {
        msg: c"Failed to allocate mb->inter_modes_info",
        msg_dbg: c"Failed to allocate mb->inter_modes_info at %s:%d",
        file: F_EFU_H,
        line: 481,
        func: c"av1_alloc_mb_data",
    };
    pub(super) const SP_SEG_MASK: AllocSpec = AllocSpec {
        msg: c"Failed to allocate mb->e_mbd.seg_mask",
        msg_dbg: c"Failed to allocate mb->e_mbd.seg_mask at %s:%d",
        file: F_EFU_H,
        line: 488,
        func: c"av1_alloc_mb_data",
    };
    pub(super) const SP_DQCOEFF: AllocSpec = AllocSpec {
        msg: c"Failed to allocate mb->dqcoeff_buf",
        msg_dbg: c"Failed to allocate mb->dqcoeff_buf at %s:%d",
        file: F_EFU_H,
        line: 496,
        func: c"av1_alloc_mb_data",
    };

    pub(super) fn get_cb_rdmult(
        env: &mut super::env::UtilsEnv<'_>,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
    ) -> i32 {
        let (g_sz, idx, ok_cfg, mr, mc) = env.with_ro(|r| {
            (
                r.gf_size,
                r.gf_idx,
                i32::from(r.superres_d) == SCALE_NUMERATOR
                    && r.oxcf.q_cfg.aq_mode as i32 == NO_AQ as i32,
                r.mp.mi_rows,
                r.mp.mi_cols,
            )
        });
        assert_gf_idx(g_sz, idx, 98, c"av1_get_cb_rdmult");
        let super::env::UOut::CbStart(dq, rb) = env.op(super::env::UOp::CbStart) else {
            unreachable!()
        };
        if !ok_cfg || rb == 0.0 {
            return dq;
        }
        let super::env::UOut::OptTpl(Some((strd, brd, _, l2))) =
            env.op(super::env::UOp::TplInfo(idx, true))
        else {
            return dq;
        };
        let mut cell = |pos: i32| {
            let super::env::UOut::TplSample(s) = env.op(super::env::UOp::ReadTplSample(idx, pos))
            else {
                unreachable!()
            };
            s
        };
        compute_cb_rdmult(
            dq, rb, mr, mc, bsize, mi_row, mi_col, strd, l2, brd, &mut cell,
        )
    }

    pub(super) fn update_state(
        env: &mut super::env::UtilsEnv<'_>,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        dry_run: RUN_TYPE,
    ) {
        let (seg_en, aq, roi_en, roi_dq, ext_rc, intra, sw_if, rfmv) = env.with_ro(|r| {
            (
                r.seg.enabled != 0,
                r.oxcf.q_cfg.aq_mode as i32,
                r.roi.enabled != 0,
                r.roi.delta_qp_enabled != 0,
                r.rc.rtc_external_ratectrl != 0,
                r.intra_only,
                r.feat.interp_filter as i32 == SWITCHABLE as i32,
                r.sp.order_hint_info.enable_ref_frame_mvs != 0,
            )
        });
        let super::env::UOut::UpdPre(bw, bh, is_inter) = env.op(super::env::UOp::UpdStatePrep(
            mi_row, mi_col, bsize, dry_run,
        )) else {
            unreachable!()
        };
        if seg_en {
            if aq == COMPLEXITY_AQ as i32 || roi_en {
                env.op(super::env::UOp::UpdStateSegId(mi_row, mi_col, bsize));
            }
            if aq == CYCLIC_REFRESH_AQ as i32 && !roi_en && !ext_rc {
                env.op(super::env::UOp::UpdStateCyclicRefresh(
                    mi_row, mi_col, bsize, dry_run,
                ));
            }
            env.op(super::env::UOp::UpdStateCflAndSegCosts(
                mi_row, mi_col, bsize, dry_run,
            ));
        }
        if dry_run == 0 && !intra {
            env.op(super::env::UOp::UpdStateZeroMv(mi_row, bw, bh, is_inter));
        }
        env.op(super::env::UOp::UpdStateMiGridAndQuant(
            bw,
            bh,
            aq != 0 || (roi_en && roi_dq),
        ));
        if dry_run != 0 {
            return;
        }
        if !intra && is_inter && sw_if {
            env.op(super::env::UOp::UpdStateInterpCounts);
        }
        if rfmv {
            env.op(super::env::UOp::UpdStateCopyMvs(mi_row, mi_col, bw, bh));
        }
    }

    pub(super) fn get_rdmult_delta(
        env: &mut super::env::UtilsEnv<'_>,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        orig: i32,
    ) -> i32 {
        let (g_sz, idx, mr, sw, sd, r0) = env.with_ro(|r| {
            (
                r.gf_size,
                r.gf_idx,
                r.mp.mi_rows,
                r.superres_w,
                r.superres_d,
                r.rd_r0,
            )
        });
        assert_gf_idx(g_sz, idx, 698, c"av1_get_rdmult_delta");
        let super::env::UOut::OptTpl(Some((strd, brd, _, l2))) =
            env.op(super::env::UOp::TplInfo(idx, true))
        else {
            return orig;
        };
        if let super::env::UOut::Bool(false) = env.op(super::env::UOp::IsTplEligible(idx)) {
            return orig;
        }
        let mut cell = |pos: i32| {
            let super::env::UOut::TplSample(s) = env.op(super::env::UOp::ReadTplSample(idx, pos))
            else {
                unreachable!()
            };
            s
        };
        let beta = compute_tpl_rdmult_beta(
            mr, sw, sd, bsize, mi_row, mi_col, strd, l2, brd, r0, &mut cell,
        );
        let super::env::UOut::I32(ad) = env.op(super::env::UOp::AdaptiveRdmult(beta)) else {
            unreachable!()
        };
        clamp_adaptive_rdmult(ad, orig)
    }

    pub(super) fn active_edge(
        env: &mut super::env::UtilsEnv<'_>,
        mi_pos: i32,
        mi_step: i32,
        is_v: bool,
    ) -> i32 {
        let (mi_lim, is_2p, frm) = env.with_ro(|r| {
            (
                if is_v { r.mp.mi_cols } else { r.mp.mi_rows },
                r.stat_2p,
                r.cf.display_order_hint as i32,
            )
        });
        let iz = if is_2p {
            assert_nonneg_frame(frm);
            let super::env::UOut::OptF64(opt) =
                env.op(super::env::UOp::ReadInactiveZone(frm, is_v))
            else {
                unreachable!()
            };
            let Some(v) = opt else {
                return AOM_CODEC_ERROR as i32;
            };
            Some(v)
        } else {
            None
        };
        is_active_edge(mi_lim, iz, mi_pos, mi_step)
    }

    pub(super) fn get_tpl_stats_sb(
        env: &mut super::env::UtilsEnv<'_>,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        sb_enc: &mut SuperBlockEnc,
    ) {
        sb_enc.tpl_data_count = 0;
        let (early, g_sz, idx, mr, sw, sd) = env.with_ro(|r| {
            let ut = r.gf_update_type;
            let early = !r.oxcf.algo_cfg.enable_tpl_model
                || r.cf.frame_type as i32 == KEY_FRAME as i32
                || ut == INTNL_OVERLAY_UPDATE as i32
                || ut == OVERLAY_UPDATE as i32;
            (
                early,
                r.gf_size,
                r.gf_idx,
                r.mp.mi_rows,
                r.superres_w,
                r.superres_d,
            )
        });
        if early {
            return;
        }
        assert_gf_idx(g_sz, idx, 835, c"av1_get_tpl_stats_sb");
        let super::env::UOut::OptTpl(Some((strd, _, b1d, l2))) =
            env.op(super::env::UOp::TplInfo(idx, true))
        else {
            return;
        };
        let (s_str, cnt) = populate_tpl_stats_sb(
            bsize,
            mi_row,
            mi_col,
            mr,
            sw,
            sd,
            b1d,
            strd,
            l2,
            |pos| {
                let super::env::UOut::TplBlock(ic, ac, mv) =
                    env.op(super::env::UOp::ReadTplBlock(idx, pos))
                else {
                    unreachable!()
                };
                (ic, ac, mv)
            },
            |i, ic, ac, mv| {
                sb_enc.tpl_inter_cost[i] = ic;
                sb_enc.tpl_intra_cost[i] = ac;
                sb_enc.tpl_mv[i] = mv;
            },
        );
        sb_enc.tpl_stride = s_str;
        sb_enc.tpl_data_count = cnt;
    }

    pub(super) fn get_q_for_deltaq_objective(
        env: &mut super::env::UtilsEnv<'_>,
        delta_dist: Option<&mut i64>,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
    ) -> i32 {
        let (g_sz, idx, bq, mr, sw, sd, r0, bd, dq_res) = env.with_ro(|r| {
            (
                r.gf_size,
                r.gf_idx,
                r.qp.base_qindex,
                r.mp.mi_rows,
                r.superres_w,
                r.superres_d,
                r.rd_r0,
                r.sp.bit_depth,
                r.dq.delta_q_res,
            )
        });
        assert_gf_idx(g_sz, idx, 909, c"av1_get_q_for_deltaq_objective");
        if idx >= MAX_TPL_FRAME_IDX {
            return bq;
        }
        let super::env::UOut::OptTpl(Some((strd, brd, _, l2))) =
            env.op(super::env::UOp::TplInfo(idx, false))
        else {
            return bq;
        };
        let mut cell = |pos: i32| {
            let super::env::UOut::TplSample(s) = env.op(super::env::UOp::ReadTplSample(idx, pos))
            else {
                unreachable!()
            };
            s
        };
        let Some(stats) = compute_deltaq_objective_stats(
            mr, sw, sd, bsize, mi_row, mi_col, strd, l2, brd, r0, &mut cell,
        ) else {
            return bq;
        };
        let super::env::UOut::I32(ofs) = env.op(super::env::UOp::SetRbAndGetDeltaQOffset(
            stats.rb, bd, bq, stats.beta,
        )) else {
            unreachable!()
        };
        let (q, dd) = deltaq_objective_finish(&stats, bd, bq, dq_res, ofs, brd);
        if let Some(d) = delta_dist {
            *d = dd;
        }
        q
    }

    pub(super) fn source_content_sb(env: &mut super::env::UtilsEnv<'_>, mi_row: i32, mi_col: i32) {
        let super::env::UOut::SrcPrep(same_dims, is_hbd, tr0, tc0, _ss_x, _ss_y, mut cs, mut fp) =
            env.op(super::env::UOp::SrcPrep)
        else {
            unreachable!()
        };
        if !same_dims || is_hbd {
            return;
        }
        let cfg = env.with_ro(|r| SrcContentCfg {
            inc_thresh: r.sf.rt_sf.increase_source_sad_thresh != 0,
            use_rtc_tf: r.sf.rt_sf.use_rtc_tf,
            high_source_sad: r.rc.high_source_sad,
            frame_source_sad: r.rc.frame_source_sad,
            num_spatial_layers: r.svc.number_spatial_layers,
            base_qindex: r.qp.base_qindex,
            avg_inter_qindex: r.avg_inter_q,
            bit_depth: r.sp.bit_depth,
            bsize: r.sp.sb_size,
            mib_size: r.sp.mib_size,
            mi_cols: r.mp.mi_cols,
            tile_row_start: tr0,
            tile_col_start: tc0,
            num_planes: r.num_planes as usize,
        });
        let super::env::UOut::U32Pair(tmp_variance, tmp_sse) =
            env.op(super::env::UOp::SrcVf(cfg.bsize, mi_row, mi_col))
        else {
            unreachable!()
        };
        let upd = classify_source_content_sb(
            tmp_sse,
            tmp_variance,
            cfg.inc_thresh,
            cs.lighting_change,
            cs.low_sumdiff,
        );
        if let Some(v) = upd.source_sad_rd {
            cs.source_sad_rd = v;
        }
        if let Some(v) = upd.source_sad_nonrd {
            cs.source_sad_nonrd = v;
        }
        if upd.early_return_zero_sad {
            env.op(super::env::UOp::WriteSrcState(cs, fp));
            return;
        }
        if upd.lighting_change {
            cs.lighting_change = 1;
        }
        if upd.low_sumdiff {
            cs.low_sumdiff = 1;
        }
        if upd.clear_force_fixed_part {
            fp = 0;
        }
        env.op(super::env::UOp::WriteSrcState(cs, fp));
        if cfg.use_rtc_tf == 0
            || cfg.high_source_sad != 0
            || cfg.frame_source_sad > 20000
            || cfg.num_spatial_layers > 1
        {
            return;
        }
        let nmean2 = tmp_sse.wrapping_sub(tmp_variance);
        let ac_q = i32::from(av1_ac_quant_QTX(cfg.base_qindex, 0, cfg.bit_depth));
        let avg_q = i32::from(av1_ac_quant_QTX(cfg.avg_inter_qindex, 0, cfg.bit_depth));
        let threshold = rtc_tf_variance_threshold(cfg.use_rtc_tf, avg_q, ac_q);
        if tmp_variance <= threshold && nmean2 <= 15 {
            let super::env::UOut::Neighbors(above, left) = env.op(super::env::UOp::SrcNeighbors(
                mi_row,
                mi_col,
                mi_row > cfg.tile_row_start,
                mi_col > cfg.tile_col_start,
            )) else {
                unreachable!()
            };
            let above_ok = above.map_or(true, |(m, mv)| neighbor_is_low_motion(m, mv.row, mv.col));
            let left_ok = left.map_or(true, |(m, mv)| neighbor_is_low_motion(m, mv.row, mv.col));
            if !above_ok || !left_ok {
                return;
            }
            let sad_idx = sad_blk_64x64_index(cfg.bsize, cfg.mib_size, cfg.mi_cols, mi_row, mi_col);
            let super::env::UOut::MotionSad(blk_sad, sad_arr) = env.op(
                super::env::UOp::SrcMotionSad(cfg.bsize, mi_row, mi_col, sad_idx),
            ) else {
                unreachable!()
            };
            if !is_low_motion_sad(blk_sad, sad_arr) {
                return;
            }
            for plane in 0..cfg.num_planes {
                env.op(super::env::UOp::SrcBlendPlane(
                    plane, cfg.bsize, mi_row, mi_col,
                ));
            }
        }
    }

    pub(super) fn set_cost_upd_freq(
        env: &mut super::env::UtilsEnv<'_>,
        ti: &TileInfo,
        mi_row: i32,
        mi_col: i32,
    ) {
        let p = env.with_ro(|r| {
            plan_cost_updates(
                r.feat.disable_cdf_update,
                r.sp.mib_size,
                r.sp.mib_size_log2,
                ti.mi_row_start,
                ti.mi_row_end,
                ti.mi_col_start,
                mi_row,
                mi_col,
                r.sf.inter_sf.coeff_cost_upd_level,
                r.sf.inter_sf.mode_cost_upd_level,
                r.sf.inter_sf.mv_cost_upd_level,
                r.sf.intra_sf.dv_cost_upd_level,
                r.intra_only,
                r.allow_intrabc,
                r.stat_gen,
            )
        });
        if p.coeff || p.mode || p.mv || p.dv {
            env.op(super::env::UOp::ApplyCostUpdates(
                p.coeff, p.mode, p.mv, p.dv,
            ));
        }
    }

    fn alloc_checked_slot(
        env: &mut super::env::UtilsEnv<'_>,
        kind: super::env::MbAllocKind,
        spec: &AllocSpec,
    ) {
        let super::env::UOut::Bool(sj) = env.op(super::env::UOp::ErrorSetjmp) else {
            unreachable!()
        };
        c_assert!(
            sj,
            c"((cm)->error)->setjmp",
            spec.file,
            spec.line as u32,
            spec.func
        );
        if let super::env::UOut::Bool(false) = env.op(super::env::UOp::AllocSlot(kind)) {
            env.op(super::env::UOp::MemError(spec));
        }
    }

    pub(super) fn alloc_src_diff_planes(
        env: &mut super::env::UtilsEnv<'_>,
        np: i32,
        _sx: i32,
        _sy: i32,
    ) {
        for p in 0..np as usize {
            alloc_checked_slot(env, super::env::MbAllocKind::SrcDiff(p), &SP_SRC_DIFF);
        }
    }

    pub(super) fn alloc_mb_data(env: &mut super::env::UtilsEnv<'_>) {
        let (nonrd, mb_hash, intra, sgen, hybrid, mwt, np, sx, sy) = env.with_ro(|r| {
            (
                r.sf.rt_sf.use_nonrd_pick_mode != 0,
                r.sf.rd_sf.use_mb_rd_hash != 0,
                r.intra_only,
                r.stat_gen,
                r.sf.rt_sf.hybrid_intra_pickmode,
                r.sf.winner_mode_sf.multi_winner_mode_type,
                r.num_planes,
                r.sp.subsampling_x,
                r.sp.subsampling_y,
            )
        });
        if !nonrd {
            if mb_hash {
                alloc_checked_slot(env, super::env::MbAllocKind::MbRdRecord, &SP_MB_RD);
            }
            if !intra {
                alloc_checked_slot(
                    env,
                    super::env::MbAllocKind::InterModesInfo,
                    &SP_INTER_MODES,
                );
            }
        }
        alloc_src_diff_planes(env, np, sx, sy);
        alloc_checked_slot(env, super::env::MbAllocKind::SegMask, &SP_SEG_MASK);
        if should_alloc_winner_mode_stats(sgen, i32::from(nonrd), hybrid, mwt) {
            alloc_checked_slot(env, super::env::MbAllocKind::WinnerModeStats, &SP_WINNER);
        }
        alloc_checked_slot(env, super::env::MbAllocKind::DqcoeffBuf, &SP_DQCOEFF);
    }

    pub(super) fn enforce_max_ref_frames_entry(
        env: &mut super::env::UtilsEnv<'_>,
        flags: &mut i32,
        hints: &[u32; INTER_REFS_PER_FRAME as usize],
        cur_idx: u32,
    ) {
        let (max_ref, sel, is_2p) = env.with_ro(|r| {
            (
                r.oxcf.ref_frm_cfg.max_reference_frames,
                r.sf.inter_sf.selective_ref_frame,
                r.stat_2p,
            )
        });
        let last2_hint = hints[(LAST2_FRAME - LAST_FRAME) as usize];
        let coded_err = if sel == 5
            && (*flags & av1_ref_frame_flag_list[LAST2_FRAME as usize] as i32) != 0
            && is_2p
        {
            assert_nonneg_frame(cur_idx as i32);
            let super::env::UOut::OptF64(opt) =
                env.op(super::env::UOp::ReadTwoPassCodedErr(cur_idx as i32))
            else {
                unreachable!()
            };
            opt
        } else {
            None
        };
        let num_dis = num_refs_to_disable(sel, *flags, last2_hint, cur_idx, coded_err);
        enforce_max_ref_frames(flags, max_allowed_ref_frames(max_ref, num_dis));
    }

    pub(super) fn set_rdmult_entry(env: &mut super::env::UtilsEnv<'_>, segment_id: i32) -> i32 {
        let super::env::UOut::I32(v) = env.op(super::env::UOp::SetRdmult(segment_id)) else {
            unreachable!()
        };
        v
    }

    pub(super) fn set_ssim_rdmult_entry(
        env: &mut super::env::UtilsEnv<'_>,
        errorperbit: &mut i32,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        rdmult: &mut i32,
    ) {
        let (tuning, mr, mc) =
            env.with_ro(|r| (r.oxcf.tune_cfg.tuning as u32, r.mp.mi_rows, r.mp.mi_cols));
        assert_ssim_tuning(tuning);
        *rdmult = compute_ssim_rdmult(mr, mc, bsize, mi_row, mi_col, *rdmult, |i| {
            let super::env::UOut::OptF64(Some(v)) = env.op(super::env::UOp::ReadSsimFactor(i))
            else {
                unreachable!()
            };
            v
        });
        env.op(super::env::UOp::SetErrorPerBit(errorperbit, *rdmult));
    }

    pub(super) fn sum_intra_stats_entry(env: &mut super::env::UtilsEnv<'_>, intraonly: bool) {
        env.op(super::env::UOp::SumIntraStats(intraonly));
    }

    pub(super) fn restore_context_entry(
        env: &mut super::env::UtilsEnv<'_>,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        num_planes: i32,
    ) {
        env.op(super::env::UOp::RestoreContext(
            mi_row, mi_col, bsize, num_planes,
        ));
    }

    pub(super) fn save_context_entry(
        env: &mut super::env::UtilsEnv<'_>,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        num_planes: i32,
    ) {
        env.op(super::env::UOp::SaveContext(
            mi_row, mi_col, bsize, num_planes,
        ));
    }

    pub(super) fn set_fixed_partitioning_entry(
        env: &mut super::env::UtilsEnv<'_>,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
    ) {
        let super::env::UOut::FixedPartInfo(mib_size, row_end, col_end, alloc_bs) =
            env.op(super::env::UOp::FixedPartInfo)
        else {
            unreachable!()
        };
        run_fixed_partitioning(
            mib_size,
            row_end - mi_row,
            col_end - mi_col,
            alloc_bs,
            bsize,
            |r, c, bs| {
                env.op(super::env::UOp::FixedPartSetCell(mi_row, mi_col, r, c, bs));
            },
        );
    }

    pub(super) fn is_leaf_split_partition_entry(
        env: &mut super::env::UtilsEnv<'_>,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
    ) -> i32 {
        let super::env::UOut::I32Pair(mi_rows, mi_cols) = env.op(super::env::UOp::MiDims) else {
            unreachable!()
        };
        is_leaf_split_partition(mi_rows, mi_cols, mi_row, mi_col, bsize, |r, c, s| {
            let super::env::UOut::Partition(p) = env.op(super::env::UOp::GetPartition(r, c, s))
            else {
                unreachable!()
            };
            p
        })
    }

    pub(super) fn reset_mbmi_entry(
        env: &mut super::env::UtilsEnv<'_>,
        sb_size: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
    ) {
        let super::env::UOut::ResetMbmiInfo(alloc_bs, alloc_stride, mi_stride) =
            env.op(super::env::UOp::ResetMbmiInfo)
        else {
            unreachable!()
        };
        let alloc_1d = i32::from(mi_size_wide[alloc_bs as usize]);
        let super::env::UOut::I32(grid_col) =
            env.op(super::env::UOp::ResetMbmiGridCol(mi_col + alloc_1d))
        else {
            unreachable!()
        };
        run_reset_mbmi(
            sb_size,
            alloc_bs,
            alloc_stride,
            mi_stride,
            mi_col,
            |_| grid_col,
            |r, n, an| {
                env.op(super::env::UOp::ResetMbmiClearRow(
                    mi_row + r,
                    mi_col,
                    n,
                    an,
                ));
            },
        );
    }

    pub(super) fn backup_sb_state_entry(
        env: &mut super::env::UtilsEnv<'_>,
        mi_row: i32,
        mi_col: i32,
    ) {
        let super::env::UOut::SbCtxInfo(sb_size, num_planes) =
            env.op(super::env::UOp::BackupSbSetup(mi_row, mi_col))
        else {
            unreachable!()
        };
        env.op(super::env::UOp::SaveContext(
            mi_row, mi_col, sb_size, num_planes,
        ));
        env.op(super::env::UOp::BackupSbFields(mi_row, mi_col));
    }

    pub(super) fn restore_sb_state_entry(
        env: &mut super::env::UtilsEnv<'_>,
        mi_row: i32,
        mi_col: i32,
    ) {
        let super::env::UOut::SbCtxInfo(sb_size, num_planes) =
            env.op(super::env::UOp::RestoreSbInfo)
        else {
            unreachable!()
        };
        env.op(super::env::UOp::RestoreContext(
            mi_row, mi_col, sb_size, num_planes,
        ));
        env.op(super::env::UOp::RestoreSbFields(mi_row, mi_col));
    }

    pub(super) fn alloc_src_diff_buf_entry(env: &mut super::env::UtilsEnv<'_>) {
        let super::env::UOut::SrcDiffInfo(np, sx, sy) = env.op(super::env::UOp::SrcDiffInfo) else {
            unreachable!()
        };
        alloc_src_diff_planes(env, np, sx, sy);
    }

    pub(super) fn dealloc_src_diff_buf_entry(env: &mut super::env::UtilsEnv<'_>, num_planes: i32) {
        for p in 0..num_planes.max(0) as usize {
            env.op(super::env::UOp::FreeSlot(super::env::MbFreeKind::SrcDiff(
                p,
            )));
        }
    }

    pub(super) fn dealloc_mb_data_entry(env: &mut super::env::UtilsEnv<'_>, num_planes: i32) {
        env.op(super::env::UOp::FreeSlot(
            super::env::MbFreeKind::MbRdRecord,
        ));
        env.op(super::env::UOp::FreeSlot(
            super::env::MbFreeKind::InterModesInfo,
        ));
        dealloc_src_diff_buf_entry(env, num_planes);
        env.op(super::env::UOp::FreeSlot(super::env::MbFreeKind::SegMask));
        env.op(super::env::UOp::FreeSlot(
            super::env::MbFreeKind::WinnerModeStats,
        ));
        env.op(super::env::UOp::FreeSlot(
            super::env::MbFreeKind::DqcoeffBuf,
        ));
    }

    pub(super) fn is_whole_blk_in_frame_ref(
        bp: &PartitionBlkParams,
        mp: &CommonModeInfoParams,
    ) -> bool {
        is_whole_blk_in_frame(bp.mi_row, bp.mi_col, bp.bsize, mp.mi_rows, mp.mi_cols)
    }
}

#[inline]
pub(crate) fn mi_grid_idx(mp: &CommonModeInfoParams, r: i32, c: i32) -> i32 {
    r * mp.mi_stride + c
}

#[inline]
pub(crate) fn alloc_mi_idx(mp: &CommonModeInfoParams, r: i32, c: i32) -> i32 {
    let d = i32::from(mi_size_wide[mp.mi_alloc_bsize as usize]);
    (r / d) * mp.mi_alloc_stride + (c / d)
}

mod env {
    use ::core::ffi::{c_void, CStr};
    use ::core::marker::PhantomData;

    use super::core::{self, AllocSpec, TplRdSample};
    use super::*;
    use crate::aom_dsp::prob::update_cdf_slice;
    use crate::av1::common::av1_common_int::num_planes_from_seq;
    use crate::av1::common::blockd::mbmi_is_inter;
    use crate::av1::common::common_data::{block_size_high, block_size_wide};
    use crate::av1::common::quant_common::get_qindex;

    pub(super) const CTX_NULL_FMT: &CStr = c"ctx is NULL in av1_update_state: %d %d %d %d %d %d \n";

    pub(super) struct RoCtx<'a> {
        pub oxcf: &'a AV1EncoderConfig,
        pub sf: &'a SPEED_FEATURES,
        pub sp: &'a SequenceHeader,
        pub mp: &'a CommonModeInfoParams,
        pub qp: &'a CommonQuantParams,
        pub dq: &'a DeltaQInfo,
        pub feat: &'a FeatureFlags,
        pub seg: &'a segmentation,
        pub cf: &'a CurrentFrame,
        pub roi: &'a aom_roi_map_t,
        pub rc: &'a RATE_CONTROL,
        pub svc: &'a SVC,
        pub gf_size: i32,
        pub gf_update_type: i32,
        pub rd_r0: f64,
        pub superres_w: i32,
        pub superres_d: u8,
        pub gf_idx: i32,
        pub avg_inter_q: i32,
        pub num_planes: i32,
        pub intra_only: bool,
        pub allow_intrabc: bool,
        pub stat_gen: bool,
        pub stat_2p: bool,
    }

    #[derive(Copy, Clone)]
    pub(super) enum MbAllocKind {
        SrcDiff(usize),
        MbRdRecord,
        InterModesInfo,
        SegMask,
        WinnerModeStats,
        DqcoeffBuf,
    }

    #[derive(Copy, Clone)]
    pub(super) enum MbFreeKind {
        SrcDiff(usize),
        MbRdRecord,
        InterModesInfo,
        SegMask,
        WinnerModeStats,
        DqcoeffBuf,
    }

    #[derive(Copy, Clone)]
    pub(super) enum ExtraPtrs {
        None,
        IntraStats {
            xd: *mut MACROBLOCKD,
            mbmi: *const MB_MODE_INFO,
            above_mi: *const MB_MODE_INFO,
            left_mi: *const MB_MODE_INFO,
        },
        RdCtxConst(*const RD_SEARCH_MACROBLOCK_CONTEXT),
        RdCtxMut(*mut RD_SEARCH_MACROBLOCK_CONTEXT),
        FixedPart {
            tile: *const TileInfo,
            mib: *mut *mut MB_MODE_INFO,
        },
        ResetMbmi(*mut CommonModeInfoParams),
        BackupSb {
            sb_fp_stats: *mut SB_FIRST_PASS_STATS,
            tile_data: *const TileDataEnc,
        },
        RestoreSb {
            sb_fp_stats: *const SB_FIRST_PASS_STATS,
            tile_data: *mut TileDataEnc,
        },
    }

    #[derive(Copy, Clone)]
    pub(super) struct EnvPtrs {
        cpi: *const AV1_COMP,
        cm: *const AV1_COMMON,
        td: *mut ThreadData,
        x: *mut MACROBLOCK,
        tile: *const TileDataEnc,
        ctx: *const PICK_MODE_CONTEXT,
        extra: ExtraPtrs,
        /// Entries certified behind the above and left transform-context
        /// pointers, both the live ones in `xd` and the saved ones in `extra`.
        tx: (usize, usize),
    }

    #[inline(always)]
    pub(super) fn p_cpi(cpi: *const AV1_COMP) -> EnvPtrs {
        EnvPtrs {
            cpi,
            cm: ptr::null(),
            td: ptr::null_mut(),
            x: ptr::null_mut(),
            tile: ptr::null(),
            ctx: ptr::null(),
            extra: ExtraPtrs::None,
            tx: (0, 0),
        }
    }
    #[inline(always)]
    pub(super) fn p_cm(cm: *const AV1_COMMON) -> EnvPtrs {
        EnvPtrs {
            cm,
            ..p_cpi(ptr::null())
        }
    }
    #[inline(always)]
    pub(super) fn p_x(x: *mut MACROBLOCK) -> EnvPtrs {
        EnvPtrs {
            x,
            ..p_cpi(ptr::null())
        }
    }
    #[inline(always)]
    pub(super) fn p_cx(cpi: *const AV1_COMP, x: *mut MACROBLOCK) -> EnvPtrs {
        EnvPtrs { x, ..p_cpi(cpi) }
    }
    #[inline(always)]
    pub(super) fn p_ctd(cpi: *const AV1_COMP, td: *mut ThreadData) -> EnvPtrs {
        EnvPtrs { td, ..p_cpi(cpi) }
    }
    #[inline(always)]
    pub(super) fn p_intra(
        cm: *const AV1_COMMON,
        xd: *mut MACROBLOCKD,
        mbmi: *const MB_MODE_INFO,
        above_mi: *const MB_MODE_INFO,
        left_mi: *const MB_MODE_INFO,
    ) -> EnvPtrs {
        EnvPtrs {
            extra: ExtraPtrs::IntraStats {
                xd,
                mbmi,
                above_mi,
                left_mi,
            },
            ..p_cm(cm)
        }
    }
    #[inline(always)]
    pub(super) fn p_rd_r(x: *mut MACROBLOCK, c: *const RD_SEARCH_MACROBLOCK_CONTEXT) -> EnvPtrs {
        EnvPtrs {
            extra: ExtraPtrs::RdCtxConst(c),
            ..p_x(x)
        }
    }
    #[inline(always)]
    pub(super) fn p_rd_w(x: *const MACROBLOCK, c: *mut RD_SEARCH_MACROBLOCK_CONTEXT) -> EnvPtrs {
        EnvPtrs {
            extra: ExtraPtrs::RdCtxMut(c),
            ..p_x(x.cast_mut())
        }
    }
    #[inline(always)]
    pub(super) fn p_fpart(
        cpi: *mut AV1_COMP,
        tile: *const TileInfo,
        mib: *mut *mut MB_MODE_INFO,
    ) -> EnvPtrs {
        EnvPtrs {
            extra: ExtraPtrs::FixedPart { tile, mib },
            ..p_cpi(cpi)
        }
    }
    #[inline(always)]
    pub(super) fn p_rmbmi(mp: *mut CommonModeInfoParams) -> EnvPtrs {
        EnvPtrs {
            extra: ExtraPtrs::ResetMbmi(mp),
            ..p_cpi(ptr::null())
        }
    }
    #[inline(always)]
    pub(super) fn p_bak(
        cpi: *const AV1_COMP,
        td: *mut ThreadData,
        sb_fp_stats: *mut SB_FIRST_PASS_STATS,
        tile_data: *const TileDataEnc,
    ) -> EnvPtrs {
        EnvPtrs {
            extra: ExtraPtrs::BackupSb {
                sb_fp_stats,
                tile_data,
            },
            ..p_ctd(cpi, td)
        }
    }
    #[inline(always)]
    pub(super) fn p_res(
        cpi: *mut AV1_COMP,
        td: *mut ThreadData,
        sb_fp_stats: *const SB_FIRST_PASS_STATS,
        tile_data: *mut TileDataEnc,
    ) -> EnvPtrs {
        EnvPtrs {
            extra: ExtraPtrs::RestoreSb {
                sb_fp_stats,
                tile_data,
            },
            ..p_ctd(cpi, td)
        }
    }

    impl EnvPtrs {
        #[inline(always)]
        pub(super) fn with_x(mut self, x: *mut MACROBLOCK) -> Self {
            self.x = x;
            self
        }
        #[inline(always)]
        pub(super) fn with_tile(mut self, tile: *const TileDataEnc) -> Self {
            self.tile = tile;
            self
        }
        /// Certifies transform contexts for one block of size `bs`.
        #[inline(always)]
        pub(super) fn with_tx(mut self, bs: BLOCK_SIZE) -> Self {
            let i = usize::from(bs);
            if i >= BLOCK_SIZES_ALL as usize {
                fail_bounds("with_tx: bsize");
            }
            self.tx = (usize::from(mi_size_wide[i]), usize::from(mi_size_high[i]));
            self
        }
        #[inline(always)]
        pub(super) fn with_ctx(mut self, ctx: *const PICK_MODE_CONTEXT) -> Self {
            self.ctx = ctx;
            self
        }
    }

    pub(super) type EfuRdArgs = (
        i32,
        aom_bit_depth_t,
        u8,
        i32,
        i32,
        FRAME_TYPE,
        i32,
        aom_tune_metric,
        MODE,
    );
    pub(super) type EfuCycArgs = (i32, i32, BLOCK_SIZE, i64, i64, i32, RUN_TYPE);

    pub(super) enum EfuBR<'b> {
        Cm0,
        Cm1,
        Seq,
        Wh,
        SrW,
        SrD,
        Cp0,
        Cp1,
        R0,
        SadN,
        SadOk,
        Cr,
        Ppi,
        GfSz,
        Gf(usize),
        TileP,
        TileD,
        Tf(usize),
        Ts(usize, usize),
        TpSlice,
        SsimOk,
        Ssim(usize),
        MiOff,
        MiC(isize),
        Mv(int_mv),
        Pl0(bool),
        PlB(&'b YV12_BUFFER_CONFIG, usize),
        PlW(&'b YV12_BUFFER_CONFIG, usize),
        /// Columns and rows of a plane that may be used, see `plane_extent!`.
        PlX(&'b YV12_BUFFER_CONFIG, usize),
        PlS(&'b YV12_BUFFER_CONFIG, usize),
        Ae(usize, usize, usize),
        Ap(usize, usize),
        Lt(usize),
        At(usize),
        RdC,
        SbRdC,
        ResetMp,
        Setjmp,
        Hbd,
        CtxMv,
        SegE,
        SegL,
    }

    pub(super) enum EfuRO<'a> {
        Cm0(
            &'a CommonModeInfoParams,
            &'a CommonQuantParams,
            &'a segmentation,
        ),
        Cm1(&'a FeatureFlags, &'a CurrentFrame, &'a DeltaQInfo),
        Seq(Option<&'a SequenceHeader>),
        I2(i32, i32),
        I32(i32),
        U8V(u8),
        Usz(usize),
        Cp0(&'a AV1EncoderConfig, &'a SPEED_FEATURES, &'a aom_roi_map_t),
        Cp1(&'a RATE_CONTROL, &'a SVC),
        R0(f64, i32),
        Cr(Option<i32>),
        Ppi(Option<(&'a TplParams, &'a PRIMARY_RATE_CONTROL)>),
        Gf(i32, u8),
        Tile(&'a TileInfo),
        Tf(&'a TplDepFrame),
        Ts(&'a [TplDepStats]),
        TpSlice(Option<&'a [FIRSTPASS_STATS]>),
        Ssim(&'a [f64]),
        Off(isize),
        MiC(Option<&'a MB_MODE_INFO>),
        Mv(MV),
        Yv(Option<&'a YV12_BUFFER_CONFIG>),
        I8(&'a [ENTROPY_CONTEXT]),
        U8(&'a [u8]),
        RdC(&'a RD_SEARCH_MACROBLOCK_CONTEXT),
        ResetMp(&'a CommonModeInfoParams),
        Bool(bool),
        CMv(i8, MV),
    }

    pub(super) enum EfuBM {
        Td,
        X,
        TdCtxMi,
        Mi,
        TdCounts,
        TxD(usize, usize),
        TxS(usize),
        SetTxMap(usize),
        FillMiRow(isize, usize),
        SrcB(usize, usize, usize),
        LstB(usize, usize, usize),
        AeM(usize, usize, usize),
        ApM(usize, usize),
        RdTa(usize),
        RdTl(usize),
        SbTa(usize),
        SbTl(usize),
        RdM,
        SbRdM,
        Bak,
        BakM,
        Q(isize),
        Res,
        ResM,
        QM(isize),
        In,
    }

    pub(super) enum EfuMO<'a> {
        S(()),
        Td(&'a mut ThreadData),
        X(&'a mut MACROBLOCK),
        TdCtxMi(
            &'a mut ThreadData,
            &'a PICK_MODE_CONTEXT,
            &'a mut MB_MODE_INFO,
        ),
        Mi(&'a mut MB_MODE_INFO),
        TdCounts(&'a mut FRAME_COUNTS, &'a MB_MODE_INFO),
        U8M(&'a mut [u8]),
        U8(&'a [u8]),
        I8M(&'a mut [ENTROPY_CONTEXT]),
        RdM(&'a mut RD_SEARCH_MACROBLOCK_CONTEXT),
        Bak(
            &'a mut SB_FIRST_PASS_STATS,
            &'a ThreadData,
            &'a FRAME_COUNTS,
        ),
        Mdl(&'a [InterModeRdModel; 22]),
        I32(i32),
        Res(
            &'a SB_FIRST_PASS_STATS,
            &'a mut ThreadData,
            &'a mut FRAME_COUNTS,
        ),
        MdlM(&'a mut [InterModeRdModel; 22]),
        I32M(&'a mut i32),
        In(&'a mut FRAME_CONTEXT, &'a MB_MODE_INFO, bool),
    }

    pub(super) enum EfuF<'b> {
        RoFlags,
        RdMult(EfuRdArgs),
        Epb(&'b mut i32, i32),
        UpdYMode(i8),
        FilterIntra,
        Cfl(bool),
        PalCtx,
        FixPtr(isize, isize),
        FixBs(isize, BLOCK_SIZE),
        Part(i32, i32, BLOCK_SIZE),
        ZeroGrid(isize, usize),
        ZeroTx(isize, usize),
        ZeroAlloc(isize, usize),
        BakTxfm(i32, i32, i32),
        Alloc(MbAllocKind),
        Free(MbFreeKind),
        TplRdy(i32),
        TplElig(u8),
        CtxNull((i32, i32, i32, i32, i32, i32)),
        Rft,
        SegE(BLOCK_SIZE, i32, i32),
        SegL(BLOCK_SIZE, i32, i32),
        CycRef(EfuCycArgs),
        SpatialSeg(i32),
        PredSeg,
        Quant(i32),
        InterpCtx(i32),
        CopyMvs(i32, i32, i32, i32),
        AdaptRd(f64),
        DqOff(aom_bit_depth_t, i32, f64),
        SrcVf(BLOCK_SIZE, usize, usize, i32, i32),
        SrcMotion(BLOCK_SIZE, usize, usize, i32, i32, bool, usize),
        FillCo(i32),
        FillMo,
        FillMv(i32, i32),
        FillDv,
        MemErr(&'b [u8]),
    }

    pub(super) enum EfuFO {
        U,
        B(bool),
        I(i32),
        U8(u8),
        Flags(bool, bool, bool),
        Pair(u32, u32),
        Motion(u32, [u32; 4]),
        Part(PARTITION_TYPE),
        Sp(u8, i32),
    }

    #[inline(always)]
    fn efu_chk(ok: bool, msg: &'static str) {
        if !ok {
            fail_bounds(msg);
        }
    }

    #[inline(always)]
    fn efu_mul(a: i32, b: i32) -> usize {
        usize::try_from(a)
            .ok()
            .and_then(|x| usize::try_from(b).ok().and_then(|y| x.checked_mul(y)))
            .unwrap_or(0)
    }

    #[inline(always)]
    fn efu_range_ok(off: usize, len: usize, cap: i32) -> bool {
        usize::try_from(cap)
            .ok()
            .and_then(|c| off.checked_add(len).map(|end| end <= c))
            .unwrap_or(false)
    }

    /// Samples readable from a plane pointer with the extent from `plane_extent!`.
    #[inline(always)]
    fn efu_yv_cap([columns, rows]: [i32; 2], st: i32) -> usize {
        if rows <= 0 || columns <= 0 || st < columns {
            return 0;
        }
        (rows as usize - 1)
            .checked_mul(st as usize)
            .and_then(|v| v.checked_add(columns as usize))
            .unwrap_or(0)
    }

    #[inline(always)]
    fn efu_src_ok(
        bs: BLOCK_SIZE,
        so: usize,
        lo: usize,
        ss: i32,
        ls: i32,
        sd: ([i32; 2], i32, i32),
        ld: ([i32; 2], i32, i32),
        pad: bool,
    ) -> bool {
        use crate::av1::common::common_data::{block_size_high, block_size_wide};
        let (bw, bh) = (
            usize::from(block_size_wide[bs as usize]),
            usize::from(block_size_high[bs as usize]),
        );
        let (sc, lc) = (efu_yv_cap(sd.0, sd.1), efu_yv_cap(ld.0, ld.1));
        let sn = (bh - 1)
            .checked_mul(usize::try_from(ss).unwrap_or(usize::MAX))
            .and_then(|v| v.checked_add(bw));
        let ln = (bh - 1)
            .checked_mul(usize::try_from(ls).unwrap_or(usize::MAX))
            .and_then(|v| v.checked_add(bw));
        let ok_s = ss == sd.1 && sn.and_then(|n| so.checked_add(n)).is_some_and(|e| e <= sc);
        let ok_l = ls == ld.1
            && ln
                .and_then(|n| lo.checked_add(n))
                .and_then(|e| {
                    if pad {
                        e.checked_add(ls as usize)
                    } else {
                        Some(e)
                    }
                })
                .is_some_and(|e| e <= lc)
            && (!pad || ld.2 >= 1 || lo >= ls as usize);
        ok_s && ok_l
    }

    #[inline(always)]
    fn efu_nn<T>(p: *mut T) -> *mut T {
        if p.is_null() {
            fail_bounds("null");
        }
        p
    }

    #[inline(always)]
    fn efu_nnc<T>(p: *const T) -> *const T {
        if p.is_null() {
            fail_bounds("null");
        }
        p
    }

    #[inline(always)]
    fn efu_len(n: usize, cap: usize) -> usize {
        if n > cap {
            fail_bounds("len");
        }
        n
    }

    #[inline(always)]
    fn efu_idx(i: isize, cap: i32) -> isize {
        if i < 0 || (i as usize) >= usize::try_from(cap).unwrap_or(0) {
            fail_bounds("idx");
        }
        i
    }

    #[inline(always)]
    fn efu_rng(s: usize, n: usize, cap: i32) -> usize {
        if !efu_range_ok(s, n, cap) {
            fail_bounds("rng");
        }
        s
    }

    #[inline(always)]
    fn efu_rng_isize(s: isize, n: usize, cap: i32) -> isize {
        if s < 0 || !efu_range_ok(s as usize, n, cap) {
            fail_bounds("rng");
        }
        s
    }

    /// Entries the above-context rows hold for `cols` mode-info columns: they are
    /// allocated in whole 128x128 superblocks. Unset bounds hold nothing.
    #[inline(always)]
    fn efu_above_cols(cols: i32) -> usize {
        const M: usize = MAX_MIB_SIZE as usize - 1;
        usize::try_from(cols)
            .ok()
            .and_then(|v| v.checked_add(M))
            .map_or(0, |v| v & !M)
    }

    #[inline(always)]
    fn efu_col_ok(o: usize, n: usize, cm_cols: i32, tile_end: i32) -> usize {
        let cap = efu_above_cols(if cm_cols > 0 { cm_cols } else { tile_end });
        if !o.checked_add(n).is_some_and(|e| e <= cap) {
            fail_bounds("col");
        }
        o
    }

    #[inline(always)]
    fn efu_seg_ok(r: i32, k: i32, mr: i32, mc: i32) -> (i32, i32) {
        efu_chk(r >= 0 && k >= 0 && r < mr && k < mc, "seg");
        (r, k)
    }

    #[inline(always)]
    fn efu_yv_off(s: usize, n: usize, extent: [i32; 2], st: i32) -> usize {
        efu_chk(
            s.checked_add(n)
                .is_some_and(|e| e <= efu_yv_cap(extent, st)),
            "yv oob",
        );
        s
    }

    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) fn efu_ro<'a, 'b>(e: &'a UtilsEnv<'_>, req: EfuBR<'b>) -> EfuRO<'a> {
        use ::core::slice::from_raw_parts as sl;
        use ptr::null_mut as nm;
        use EfuBR as R;
        use EfuRO as O;
        use ExtraPtrs as EP;
        let (c, m, t, x) = (e.p.cpi, e.p.cm, e.p.td, e.p.x);
        let tile_p = match e.p.extra {
            EP::FixedPart { tile, .. } => tile,
            _ => ptr::null(),
        };
        let rmp = match e.p.extra {
            EP::ResetMbmi(mp) => mp,
            _ => ptr::null(),
        };
        let rd_c = match e.p.extra {
            EP::RdCtxConst(q) => q,
            _ => ptr::null(),
        };
        let (sb_bt, sb_r) = match e.p.extra {
            EP::BackupSb { tile_data, .. } => (tile_data, ptr::null()),
            EP::RestoreSb { sb_fp_stats, .. } => (ptr::null(), sb_fp_stats),
            _ => (ptr::null(), ptr::null()),
        };
        let tde = if !sb_bt.is_null() { sb_bt } else { e.p.tile };
        match &req {
            R::PlB(_, pl) | R::PlX(_, pl) => efu_chk(*pl < 3, "PlB/X OOB"),
            R::PlW(_, u) | R::PlS(_, u) => efu_chk(*u < 2, "PlW/S OOB"),
            R::Mv(_) => {}
            R::ResetMp => efu_chk(!rmp.is_null(), "null rmp"),
            R::TileP => efu_chk(!tile_p.is_null(), "null tile_p"),
            R::TileD => efu_chk(!tde.is_null(), "null tde"),
            R::RdC => efu_chk(!rd_c.is_null(), "null rd_c"),
            R::SbRdC => efu_chk(!sb_r.is_null(), "null sb_r"),
            R::CtxMv => efu_chk(!e.p.ctx.is_null(), "null ctx"),
            R::Hbd => efu_chk(!x.is_null(), "null x"),
            R::MiOff => efu_chk(!t.is_null() && !m.is_null(), "null t/m"),
            R::Gf(i) => efu_chk(
                !c.is_null() && *i < MAX_STATIC_GF_GROUP_LENGTH as usize,
                "Gf OOB",
            ),
            R::Tf(i) | R::Ts(i, _) => {
                efu_chk(!c.is_null() && *i < MAX_TPL_FRAME_IDX as usize, "Tf OOB")
            }
            R::Ae(k, _, n) => efu_chk(*k < 3 && *n <= MAX_MIB_SIZE as usize, "Ae OOB"),
            R::Ap(_, n) => efu_chk(*n <= MAX_MIB_SIZE as usize, "Ap OOB"),
            R::At(n) => efu_chk(*n <= e.p.tx.0, "At OOB"),
            R::Lt(n) => efu_chk(*n <= e.p.tx.1, "Lt OOB"),
            R::Cm0
            | R::Cm1
            | R::Seq
            | R::Wh
            | R::SrW
            | R::SrD
            | R::MiC(_)
            | R::Setjmp
            | R::SegL => efu_chk(!m.is_null(), "null cm"),
            _ => efu_chk(!c.is_null(), "null cpi"),
        }
        // SAFETY: `UtilsEnv::new` guarantees validity and disjointness of active encoder pointers;
        // every index, length, and nullable sub-pointer is validated via `efu_nn`/`efu_len`/`efu_idx`.
        unsafe {
            let p = if c.is_null() { nm() } else { (*c).ppi };
            let xd = if !x.is_null() {
                &raw const (*x).e_mbd
            } else if !t.is_null() {
                &raw const (*t).mb.e_mbd
            } else {
                ptr::null()
            };
            match req {
                R::Cm0 => O::Cm0(&(*m).mi_params, &(*m).quant_params, &(*m).seg),
                R::Cm1 => O::Cm1(&(*m).features, &(*m).current_frame, &(*m).delta_q_info),
                R::Seq => O::Seq((*m).seq_params.as_ref()),
                R::Wh => O::I2((*m).width, (*m).height),
                R::SrW => O::I32((*m).superres_upscaled_width),
                R::SrD => O::U8V((*m).superres_scale_denominator),
                R::Cp0 => O::Cp0(&(*c).oxcf, &(*c).sf, &(*c).roi),
                R::Cp1 => O::Cp1(&(*c).rc, &(*c).svc),
                R::R0 => O::R0((*c).rd.r0, (*c).gf_frame_index as i32),
                R::SadN => O::Usz(usize::try_from((*c).src_sad_blk_alloc_size).unwrap_or(0)),
                R::SadOk => O::Bool(!(*c).src_sad_blk_64x64.is_null()),
                R::Cr => {
                    let cr = (*c).cyclic_refresh;
                    O::Cr((!cr.is_null()).then(|| (*cr).skip_over4x4))
                }
                R::Ppi => O::Ppi((!p.is_null()).then(|| (&(*p).tpl_data, &(*p).p_rc))),
                R::GfSz => O::I32((*efu_nn(p)).gf_group.size),
                R::Gf(i) => O::Gf(
                    (*efu_nn(p)).gf_group.layer_depth[i],
                    (*p).gf_group.update_type[i],
                ),
                R::TileP => O::Tile(&*tile_p),
                R::TileD => O::Tile(&(*tde).tile_info),
                R::Tf(i) => O::Tf(&*efu_nn((*efu_nn(p)).tpl_data.tpl_frame).add(i)),
                R::Ts(i, n) => {
                    let tf = &*efu_nn((*efu_nn(p)).tpl_data.tpl_frame).add(i);
                    O::Ts(sl(
                        efu_nnc(tf.tpl_stats_ptr),
                        efu_len(n, efu_mul(tf.width, tf.height)),
                    ))
                }
                R::TpSlice => O::TpSlice(if p.is_null() {
                    None
                } else {
                    let s = (*p).twopass.stats_buf_ctx;
                    (!s.is_null()
                        && !(*s).stats_in_start.is_null()
                        && (*s).stats_in_end > (*s).stats_in_start)
                        .then(|| {
                            sl(
                                (*s).stats_in_start,
                                (*s).stats_in_end.offset_from((*s).stats_in_start) as usize,
                            )
                        })
                }),
                R::SsimOk => O::Bool(!(*c).ssim_rdmult_scaling_factors.is_null()),
                R::Ssim(n) => O::Ssim(sl(
                    efu_nnc((*c).ssim_rdmult_scaling_factors),
                    efu_len(n, (*c).ssim_rdmult_alloc_len),
                )),
                R::MiOff => O::Off(
                    efu_nnc((*t).mb.e_mbd.mi).offset_from(efu_nnc((*m).mi_params.mi_grid_base)),
                ),
                R::MiC(g) => O::MiC(
                    (*efu_nnc((*m).mi_params.mi_grid_base)
                        .offset(efu_idx(g, (*m).mi_params.mi_grid_size)))
                    .as_ref(),
                ),
                R::Mv(v) => O::Mv(v.as_mv),
                R::Pl0(l) => O::Yv((if l { (*c).last_source } else { (*c).source }).as_ref()),
                R::PlB(y, pl) => O::Bool(!y.c2rust_unnamed_4.buffers[pl].is_null()),
                R::PlW(y, u) => O::I2(y.c2rust_unnamed.widths[u], y.c2rust_unnamed_0.heights[u]),
                R::PlX(y, pl) => {
                    let [columns, rows] = plane_extent!(y, pl);
                    O::I2(columns, rows)
                }
                R::PlS(y, u) => O::I32(y.c2rust_unnamed_3.strides[u]),
                R::Ae(k, o, n) => O::I8(sl(
                    efu_nnc((*efu_nnc(xd)).above_entropy_context[k]).add(efu_col_ok(
                        o,
                        n,
                        if m.is_null() {
                            0
                        } else {
                            (*m).above_contexts.num_mi_cols
                        },
                        (*xd).tile.mi_col_end,
                    )),
                    n,
                )),
                R::Ap(o, n) => O::I8(sl(
                    efu_nnc((*efu_nnc(xd)).above_partition_context).add(efu_col_ok(
                        o,
                        n,
                        if m.is_null() {
                            0
                        } else {
                            (*m).above_contexts.num_mi_cols
                        },
                        (*xd).tile.mi_col_end,
                    )),
                    n,
                )),
                R::Lt(n) => O::U8(sl(efu_nnc((*efu_nnc(xd)).left_txfm_context), n)),
                R::At(n) => O::U8(sl(efu_nnc((*efu_nnc(xd)).above_txfm_context), n)),
                R::RdC => O::RdC(&*rd_c),
                R::SbRdC => O::RdC(&(*sb_r).x_ctx),
                R::ResetMp => O::ResetMp(&*rmp),
                R::Setjmp => O::Bool((*efu_nn((*m).error)).setjmp != 0),
                R::Hbd => {
                    O::Bool(((*efu_nnc((*x).e_mbd.cur_buf)).flags & YV12_FLAG_HIGHBITDEPTH) != 0)
                }
                R::CtxMv => O::CMv((*e.p.ctx).mic.ref_frame[0], (*e.p.ctx).mic.mv[0].as_mv),
                R::SegE => O::Bool(!(*c).enc_seg.map.is_null()),
                R::SegL => O::Bool(!(*m).last_frame_seg_map.is_null()),
            }
        }
    }

    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) fn efu_bm<'a>(e: &'a mut UtilsEnv<'_>, req: EfuBM) -> EfuMO<'a> {
        use ::core::slice::{from_raw_parts as sl, from_raw_parts_mut as slm};
        use EfuBM as M;
        use EfuMO as O;
        use ExtraPtrs as EP;
        let (c, m, t, x) = (e.p.cpi, e.p.cm, e.p.td, e.p.x);
        let (rd_c, rd_m) = match e.p.extra {
            EP::RdCtxConst(q) => (q, ptr::null_mut()),
            EP::RdCtxMut(q) => (ptr::null(), q),
            _ => (ptr::null(), ptr::null_mut()),
        };
        let (sb_b, sb_bt, sb_r, sb_rt) = match e.p.extra {
            EP::BackupSb {
                sb_fp_stats,
                tile_data,
            } => (sb_fp_stats, tile_data, ptr::null(), ptr::null_mut()),
            EP::RestoreSb {
                sb_fp_stats,
                tile_data,
            } => (ptr::null_mut(), ptr::null(), sb_fp_stats, tile_data),
            _ => (ptr::null_mut(), ptr::null(), ptr::null(), ptr::null_mut()),
        };
        let (ixd, imbmi) = match e.p.extra {
            EP::IntraStats { xd, mbmi, .. } => (xd, mbmi),
            _ => (ptr::null_mut(), ptr::null()),
        };
        match &req {
            M::Td | M::Mi | M::TdCounts => efu_chk(!t.is_null(), "null td"),
            M::TdCtxMi | M::TxS(_) => efu_chk(!t.is_null() && !e.p.ctx.is_null(), "null td/ctx"),
            M::X => efu_chk(!x.is_null(), "null x"),
            M::TxD(..) | M::Q(_) | M::QM(_) => efu_chk(!m.is_null(), "null cm"),
            M::SetTxMap(_) | M::FillMiRow(..) => {
                efu_chk(!m.is_null() && !t.is_null(), "null cm/td")
            }
            M::SrcB(p, _, _) | M::LstB(p, _, _) => efu_chk(!c.is_null() && *p < 3, "Src/Lst OOB"),
            M::AeM(k, _, n) => efu_chk(*k < 3 && *n <= MAX_MIB_SIZE as usize, "AeM OOB"),
            M::ApM(_, n) => efu_chk(*n <= MAX_MIB_SIZE as usize, "ApM OOB"),
            M::RdTa(n) => efu_chk(!rd_c.is_null() && *n <= e.p.tx.0, "RdTa OOB"),
            M::RdTl(n) => efu_chk(!rd_c.is_null() && *n <= e.p.tx.1, "RdTl OOB"),
            M::SbTa(n) => efu_chk(!sb_r.is_null() && *n <= e.p.tx.0, "SbTa OOB"),
            M::SbTl(n) => efu_chk(!sb_r.is_null() && *n <= e.p.tx.1, "SbTl OOB"),
            M::RdM => efu_chk(!rd_m.is_null(), "null rd_m"),
            M::SbRdM => efu_chk(!sb_b.is_null(), "null sb_b"),
            M::Bak => efu_chk(!sb_b.is_null() && !t.is_null(), "null bak"),
            M::BakM => efu_chk(!sb_bt.is_null(), "null bakm"),
            M::Res => efu_chk(!sb_r.is_null() && !t.is_null(), "null res"),
            M::ResM => efu_chk(!sb_rt.is_null(), "null resm"),
            M::In => efu_chk(!ixd.is_null() && !imbmi.is_null(), "null in"),
        }
        // SAFETY: `UtilsEnv::new` guarantees exclusive/disjoint active pointers; every index,
        // per-row slice span, and nullable sub-pointer (`*xd.mi`, maps, etc.) is validated via `efu_nn`/`efu_rng`/`efu_yv_off`.
        unsafe {
            let xd = if !x.is_null() {
                &raw mut (*x).e_mbd
            } else if !t.is_null() {
                &raw mut (*t).mb.e_mbd
            } else {
                ptr::null_mut()
            };
            let yv_ptr = |y: *mut YV12_BUFFER_CONFIG, p: usize, s: usize, n: usize| {
                let (y, u) = (&*efu_nnc(y), usize::from(p > 0));
                let (sx, sy) = if p > 0 {
                    (y.subsampling_x, y.subsampling_y)
                } else {
                    (0, 0)
                };
                efu_chk(
                    (0..=1).contains(&sx)
                        && (0..=1).contains(&sy)
                        && (y.flags & YV12_FLAG_HIGHBITDEPTH) == 0,
                    "yv format",
                );
                let off = efu_yv_off(s, n, plane_extent!(y, p), y.c2rust_unnamed_3.strides[u]);
                efu_nn(y.c2rust_unnamed_4.buffers[p]).add(off)
            };
            match req {
                M::Td => O::Td(&mut *t),
                M::X => O::X(&mut *x),
                M::TdCtxMi => {
                    O::TdCtxMi(&mut *t, &*e.p.ctx, &mut *efu_nn(*efu_nn((*t).mb.e_mbd.mi)))
                }
                M::Mi => O::Mi(&mut *efu_nn(*efu_nn((*t).mb.e_mbd.mi))),
                M::TdCounts => O::TdCounts(
                    &mut *efu_nn((*t).counts),
                    &*efu_nn(*efu_nn((*t).mb.e_mbd.mi)),
                ),
                M::TxD(g, n) => O::U8M(slm(
                    efu_nn((*m).mi_params.tx_type_map).add(efu_rng(
                        g,
                        n,
                        (*m).mi_params.mi_grid_size,
                    )),
                    n,
                )),
                M::TxS(n) => {
                    // Only the context's own map has a known length.
                    let map = (*t).mb.e_mbd.tx_type_map;
                    efu_chk(ptr::eq(map, (*e.p.ctx).tx_type_map), "TxS map");
                    let cap = usize::try_from((*e.p.ctx).num_4x4_blk).unwrap_or(0);
                    O::U8(sl(efu_nnc(map), efu_len(n, cap)))
                }
                M::SetTxMap(g) => {
                    let ptr = efu_nn((*m).mi_params.tx_type_map).add(efu_rng(
                        g,
                        1,
                        (*m).mi_params.mi_grid_size,
                    ));
                    let mis = (*m).mi_params.mi_stride;
                    O::S(((*t).mb.e_mbd.tx_type_map, (*t).mb.e_mbd.tx_type_map_stride) = (ptr, mis))
                }
                M::FillMiRow(o, n) => {
                    let cur = efu_nn(*efu_nn((*t).mb.e_mbd.mi));
                    let dst = efu_nn((*m).mi_params.mi_grid_base).offset(efu_rng_isize(
                        o,
                        n,
                        (*m).mi_params.mi_grid_size,
                    ));
                    O::S(slm(dst, n).fill(cur))
                }
                M::SrcB(p, s, n) => O::U8M(slm(yv_ptr((*c).source, p, s, n), n)),
                M::LstB(p, s, n) => O::U8(sl(yv_ptr((*c).last_source, p, s, n), n)),
                M::AeM(k, o, n) => O::I8M(slm(
                    efu_nn((*efu_nn(xd)).above_entropy_context[k]).add(efu_col_ok(
                        o,
                        n,
                        if m.is_null() {
                            0
                        } else {
                            (*m).above_contexts.num_mi_cols
                        },
                        (*xd).tile.mi_col_end,
                    )),
                    n,
                )),
                M::ApM(o, n) => O::I8M(slm(
                    efu_nn((*efu_nn(xd)).above_partition_context).add(efu_col_ok(
                        o,
                        n,
                        if m.is_null() {
                            0
                        } else {
                            (*m).above_contexts.num_mi_cols
                        },
                        (*xd).tile.mi_col_end,
                    )),
                    n,
                )),
                M::RdTa(n) => O::U8M(slm(efu_nn((*rd_c).p_ta), n)),
                M::RdTl(n) => O::U8M(slm(efu_nn((*rd_c).p_tl), n)),
                M::SbTa(n) => O::U8M(slm(efu_nn((*sb_r).x_ctx.p_ta), n)),
                M::SbTl(n) => O::U8M(slm(efu_nn((*sb_r).x_ctx.p_tl), n)),
                M::RdM => O::RdM(&mut *rd_m),
                M::SbRdM => O::RdM(&mut (*sb_b).x_ctx),
                M::Bak => O::Bak(&mut *sb_b, &*t, &*efu_nnc((*t).counts)),
                M::BakM => O::Mdl(&(*sb_bt).inter_mode_rd_models),
                M::Q(a) => O::I32(
                    (*efu_nnc((*m).mi_params.mi_alloc)
                        .offset(efu_idx(a, (*m).mi_params.mi_alloc_size)))
                    .current_qindex,
                ),
                M::Res => O::Res(&*sb_r, &mut *t, &mut *efu_nn((*t).counts)),
                M::ResM => O::MdlM(&mut (*sb_rt).inter_mode_rd_models),
                M::QM(a) => O::I32M(
                    &mut (*efu_nn((*m).mi_params.mi_alloc)
                        .offset(efu_idx(a, (*m).mi_params.mi_alloc_size)))
                    .current_qindex,
                ),
                M::In => O::In(&mut *efu_nn((*ixd).tile_ctx), &*imbmi, (*ixd).is_chroma_ref),
            }
        }
    }

    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) fn efu_ffi(e: &mut UtilsEnv<'_>, call: EfuF<'_>) -> EfuFO {
        use aom_internal_error as ierr;
        use aom_malloc as mlc;
        use aom_memalign as mal;
        use av1_allow_intrabc as aibc;
        use av1_compute_rd_mult as rdm;
        use av1_copy_frame_mvs as cpmv;
        use av1_cyclic_refresh_update_segment as cyc;
        use av1_fill_coeff_costs as fco;
        use av1_fill_dv_costs as fdv;
        use av1_fill_mode_rates as fmo;
        use av1_fill_mv_costs as fmv;
        use av1_filter_intra_allowed as fia;
        use av1_get_adaptive_rdmult as ardm;
        use av1_get_deltaq_offset as dqo;
        use av1_get_palette_mode_ctx as pctx;
        use av1_get_pred_context_seg_id as pseg;
        use av1_get_pred_context_switchable_interp as pint;
        use av1_get_spatial_seg_pred as sseg;
        use av1_init_plane_quantizers as ipq;
        use av1_ref_frame_type as rft;
        use av1_set_error_per_bit as epbf;
        use av1_tpl_stats_ready as tplr;
        use get_segment_id as gsid;
        use get_y_mode_cdf as gym;
        use is_cfl_allowed as icfl;
        use is_frame_tpl_eligible as tple;
        use is_stat_consumption_stage as scs;
        use is_stat_consumption_stage_twopass as sc2p;
        use is_stat_generation_stage as sgs;
        use ptr::write_bytes as wb;
        use update_cdf as ucdf;
        use EfuF as F;
        use EfuFO as O;
        use ExtraPtrs as EP;
        const CE: aom_codec_err_t = AOM_CODEC_ERROR;
        const ME: aom_codec_err_t = AOM_CODEC_MEM_ERROR;
        const ALL: usize = BLOCK_SIZES_ALL as usize;
        let nf = CTX_NULL_FMT.as_ptr();
        let (c, m, t, x) = (e.p.cpi, e.p.cm, e.p.td, e.p.x);
        let (ixd, imbmi, iabove, ileft) = match e.p.extra {
            EP::IntraStats {
                xd,
                mbmi,
                above_mi,
                left_mi,
            } => (xd, mbmi, above_mi, left_mi),
            _ => (ptr::null_mut(), ptr::null(), ptr::null(), ptr::null()),
        };
        let mib_ptr = match e.p.extra {
            EP::FixedPart { mib, .. } => mib,
            _ => ptr::null_mut(),
        };
        let rmp = match e.p.extra {
            EP::ResetMbmi(mp) => mp,
            _ => ptr::null_mut(),
        };
        match &call {
            F::RoFlags | F::RdMult(_) | F::AdaptRd(_) => {
                efu_chk(!c.is_null() && !m.is_null(), "c/m")
            }
            F::Epb(..) | F::DqOff(..) => {}
            F::UpdYMode(_) | F::PalCtx => efu_chk(!ixd.is_null(), "ixd"),
            F::FilterIntra => efu_chk(!m.is_null() && !imbmi.is_null(), "fia"),
            F::Cfl(u) => efu_chk(if *u { !ixd.is_null() } else { !t.is_null() }, "cfl"),
            F::FixPtr(..) => efu_chk(!m.is_null() && !mib_ptr.is_null(), "fixp"),
            F::FixBs(_, b) => efu_chk(!m.is_null() && usize::from(*b) < ALL, "FixBs"),
            F::Part(r, k, b) => efu_chk(
                !m.is_null() && *r >= 0 && *k >= 0 && usize::from(*b) < ALL,
                "Part OOB",
            ),
            F::CtxNull(_) | F::MemErr(_) => efu_chk(!m.is_null(), "cm"),
            F::ZeroGrid(..) | F::ZeroTx(..) | F::ZeroAlloc(..) => efu_chk(!rmp.is_null(), "rmp"),
            F::BakTxfm(..) => efu_chk(
                !m.is_null() && !t.is_null() && matches!(e.p.extra, EP::BackupSb { .. }),
                "BakTxfm",
            ),
            F::Alloc(_) | F::Free(_) => efu_chk(!x.is_null(), "x"),
            F::TplRdy(i) => efu_chk(!c.is_null() && (0..MAX_TPL_FRAME_IDX).contains(i), "tplr"),
            F::TplElig(i) => efu_chk(
                !c.is_null() && usize::from(*i) < MAX_STATIC_GF_GROUP_LENGTH as usize,
                "tple",
            ),
            F::Rft => efu_chk(!e.p.ctx.is_null(), "ctx"),
            F::SegE(b, ..) | F::SegL(b, ..) => {
                efu_chk(!m.is_null() && usize::from(*b) < ALL, "seg")
            }
            F::CycRef(r) => efu_chk(
                !c.is_null() && !m.is_null() && !t.is_null() && usize::from(r.2) < ALL,
                "cyc",
            ),
            F::SpatialSeg(_) | F::FillMo => efu_chk(!m.is_null() && !t.is_null(), "m/t"),
            F::FillCo(np) => efu_chk(
                !t.is_null() && (0..=MAX_MB_PLANE).contains(np),
                "FillCo OOB",
            ),
            F::InterpCtx(d) => efu_chk(!t.is_null() && (0..2).contains(d), "InterpCtx OOB"),
            F::PredSeg | F::FillMv(..) | F::FillDv => efu_chk(!t.is_null(), "td"),
            F::Quant(sid) => efu_chk(
                !c.is_null() && !t.is_null() && (0..MAX_SEGMENTS as i32).contains(sid),
                "Quant OOB",
            ),
            F::CopyMvs(..) => efu_chk(!m.is_null() && !e.p.ctx.is_null(), "cpmv"),
            F::SrcVf(b, ..) | F::SrcMotion(b, ..) => {
                efu_chk(!c.is_null() && usize::from(*b) < ALL, "src")
            }
        }
        let slot = if let F::Alloc(k) = &call {
            slot_layout(e, *k)
        } else {
            (0, 0)
        };
        let (mut o, mut cn, mut sse, mut a4) = (O::U, 0i32, 0u32, [0u32; 4]);
        let (psse, pa4) = (&raw mut sse, a4.as_mut_ptr());
        // SAFETY: `UtilsEnv::new` guarantees valid initialized pointers; every index, slice/buffer bound,
        // and nullable sub-pointer is validated via `efu_nn`/`efu_idx`/`efu_rng`/`efu_src_ok` before FFI.
        unsafe {
            let src_pair = |bs, so, lo, ss, ls, pad| {
                let (s, l) = (&*efu_nnc((*c).source), &*efu_nnc((*c).last_source));
                let (sy, ly) = (
                    efu_nnc(s.c2rust_unnamed_4.buffers[0]),
                    efu_nnc(l.c2rust_unnamed_4.buffers[0]),
                );
                let sd = (plane_extent!(s, 0), s.c2rust_unnamed_3.strides[0], s.border);
                let ld = (plane_extent!(l, 0), l.c2rust_unnamed_3.strides[0], l.border);
                efu_chk(
                    (s.flags ^ l.flags) & YV12_FLAG_HIGHBITDEPTH == 0,
                    "sample size",
                );
                efu_chk(efu_src_ok(bs, so, lo, ss, ls, sd, ld, pad), "src oob");
                (
                    &(*efu_nn((*c).ppi)).fn_ptr[bs as usize],
                    sy.add(so),
                    ly.add(lo),
                )
            };
            // The current block's mode-info cell, which these callees read unchecked.
            let cur_mi = || _ = efu_nn(*efu_nn((*t).mb.e_mbd.mi));
            match call {
                F::RoFlags => {
                    efu_nn((*c).ppi);
                    o = O::Flags(aibc(m) != 0, sgs(c) != 0, sc2p(c) != 0)
                }
                F::RdMult(r) => {
                    efu_nn((*c).ppi);
                    o = O::I(rdm(r.0, r.1, r.2, r.3, r.4, r.5, r.6, scs(c), r.7, r.8))
                }
                F::Epb(epb, r) => epbf(epb as *mut i32, r),
                F::UpdYMode(md) => ucdf(
                    gym(efu_nn((*ixd).tile_ctx), iabove, ileft),
                    md,
                    INTRA_MODES as i32,
                ),
                F::FilterIntra => {
                    efu_nn((*m).seq_params);
                    o = O::B(fia(m, imbmi) != 0)
                }
                F::Cfl(u) => {
                    let xd = if u { ixd } else { &raw mut (*t).mb.e_mbd };
                    efu_nn(*efu_nn((*xd).mi));
                    o = O::U8(icfl(xd))
                }
                F::PalCtx => o = O::I(pctx(ixd)),
                F::FixPtr(u, g) => {
                    let at = mib_ptr.offset_from(efu_nn((*m).mi_params.mi_grid_base));
                    let end = at.checked_add(g).unwrap_or(-1);
                    *(*m)
                        .mi_params
                        .mi_grid_base
                        .offset(efu_idx(end, (*m).mi_params.mi_grid_size)) =
                        efu_nn((*m).mi_params.mi_alloc)
                            .offset(efu_idx(u, (*m).mi_params.mi_alloc_size))
                }
                F::FixBs(u, bs) => {
                    (*efu_nn((*m).mi_params.mi_alloc)
                        .offset(efu_idx(u, (*m).mi_params.mi_alloc_size)))
                    .bsize = bs
                }
                F::Part(r, k, bs) => {
                    let mp = &raw const (*m).mi_params;
                    let (hw, hh) = (
                        i32::from(mi_size_wide[bs as usize]) / 2,
                        i32::from(mi_size_high[bs as usize]) / 2,
                    );
                    let cell = |r: i32, k: i32| {
                        let at = i64::from(r) * i64::from((*mp).mi_stride) + i64::from(k);
                        let at = efu_idx(at as isize, (*mp).mi_grid_size);
                        (*efu_nn(*efu_nn((*mp).mi_grid_base).offset(at))).bsize
                    };
                    let (rows, cols) = ((*mp).mi_rows, (*mp).mi_cols);
                    o = O::Part(if r >= rows || k >= cols {
                        PARTITION_INVALID as PARTITION_TYPE
                    } else {
                        let ext = bs > BLOCK_8X8 && r + hw < rows && k + hh < cols;
                        classify_partition(
                            bs,
                            cell(r, k),
                            ext,
                            || cell(r, k + hw),
                            || cell(r + hh, k),
                        )
                    })
                }
                F::ZeroGrid(g, n) => wb(
                    efu_nn((*rmp).mi_grid_base).offset(efu_rng_isize(g, n, (*rmp).mi_grid_size)),
                    0,
                    n,
                ),
                F::ZeroTx(g, n) => wb(
                    efu_nn((*rmp).tx_type_map).offset(efu_rng_isize(g, n, (*rmp).mi_grid_size)),
                    0,
                    n,
                ),
                F::ZeroAlloc(a, n) => wb(
                    efu_nn((*rmp).mi_alloc).offset(efu_rng_isize(a, n, (*rmp).mi_alloc_size)),
                    0,
                    n,
                ),
                F::BakTxfm(tr, r, k) => {
                    let (ac, xd) = (&raw const (*m).above_contexts, &raw mut (*t).mb.e_mbd);
                    let row = *efu_nn((*ac).txfm).offset(efu_idx(tr as isize, (*ac).num_tile_rows));
                    let col = efu_idx(k as isize, (*ac).num_mi_cols);
                    (*xd).above_txfm_context = efu_nn(row).offset(col);
                    // Raw place projection: a `&mut ThreadData` reborrow would end the
                    // stored pointer's provenance at the next hook.
                    let left = &raw mut (*xd).left_txfm_context_buffer;
                    let lo = (r & MAX_MIB_MASK) as usize;
                    (*xd).left_txfm_context = left.cast::<TXFM_CONTEXT>().add(lo);
                    e.p.tx = (
                        efu_above_cols((*ac).num_mi_cols) - col as usize,
                        MAX_MIB_SIZE as usize - lo,
                    );
                }
                F::Alloc(k) => {
                    let (a, n) = slot;
                    let q = if a != 0 { mal(a, n) } else { mlc(n) };
                    o = O::B(put_alloc(&mut *x, k, q))
                }
                F::Free(k) => aom_free(take_free(&mut *x, k)),
                F::TplRdy(i) => {
                    let td = &raw mut (*efu_nn((*c).ppi)).tpl_data;
                    efu_nn((*td).tpl_frame);
                    o = O::B(tplr(td, i) != 0)
                }
                F::TplElig(i) => o = O::B(tple(&raw const (*efu_nn((*c).ppi)).gf_group, i) != 0),
                F::CtxNull(a) => ierr(efu_nn((*m).error), CE, nf, a.0, a.1, a.2, a.3, a.4, a.5),
                F::Rft => o = O::I(rft((&raw const (*e.p.ctx).mic.ref_frame).cast()) as i32),
                F::SegE(b, r, k) => {
                    let (r, k) = efu_seg_ok(r, k, (*m).mi_params.mi_rows, (*m).mi_params.mi_cols);
                    o = O::U8(gsid(
                        &(*m).mi_params,
                        efu_nnc((*efu_nnc(c)).enc_seg.map),
                        b,
                        r,
                        k,
                    ));
                }
                F::SegL(b, r, k) => {
                    let mp = &raw const (*m).mi_params;
                    let (r, k) = efu_seg_ok(r, k, (*mp).mi_rows, (*mp).mi_cols);
                    // The map of the previous frame keeps the size of that frame.
                    let pf = efu_nnc((*m).prev_frame);
                    efu_chk(
                        (*pf).seg_map == (*m).last_frame_seg_map,
                        "previous segment map",
                    );
                    // The map has the size of its own frame, and libaom reads it in the layout of this
                    // one. Blocks that end beyond it have no prediction.
                    let (rows, cols) = ((*mp).mi_rows, (*mp).mi_cols);
                    let last_row = (r + i32::from(mi_size_high[b as usize])).min(rows) - 1;
                    let end_col = (k + i32::from(mi_size_wide[b as usize])).min(cols);
                    let end = efu_mul(last_row, cols) + end_col as usize;
                    o = O::U8(if end <= efu_mul((*pf).mi_rows, (*pf).mi_cols) {
                        gsid(&(*m).mi_params, efu_nnc((*m).last_frame_seg_map), b, r, k)
                    } else {
                        0
                    });
                }
                F::CycRef(r) => {
                    efu_seg_ok(r.0, r.1, (*m).mi_params.mi_rows, (*m).mi_params.mi_cols);
                    cur_mi();
                    efu_nn((*efu_nn((*c).cyclic_refresh)).map);
                    efu_nn((*c).enc_seg.map);
                    cyc(c, &raw mut (*t).mb, r.0, r.1, r.2, r.3, r.4, r.5, r.6)
                }
                F::SpatialSeg(s4) => {
                    efu_nn((*efu_nn((*m).cur_frame)).seg_map);
                    let (xd, mp) = (&raw const (*t).mb.e_mbd, &raw const (*m).mi_params);
                    let (r, k) =
                        efu_seg_ok((*xd).mi_row, (*xd).mi_col, (*mp).mi_rows, (*mp).mi_cols);
                    // The neighbors are read one cell up and left, two when 4x4 blocks are skipped.
                    let n = if s4 != 0 { 2 } else { 1 };
                    efu_chk(
                        (!(*xd).up_available || r >= n) && (!(*xd).left_available || k >= n),
                        "seg",
                    );
                    o = O::Sp(sseg(m, &raw mut (*t).mb.e_mbd, &raw mut cn, s4), cn)
                }
                F::PredSeg => o = O::U8(pseg(&raw mut (*t).mb.e_mbd)),
                F::Quant(sid) => {
                    (efu_nn((*c).ppi), efu_nn((*m).seq_params));
                    ipq(c, &raw mut (*t).mb, sid, 0)
                }
                F::InterpCtx(d) => o = (cur_mi(), O::I(pint(&raw mut (*t).mb.e_mbd, d))).1,
                F::CopyMvs(r, k, w, h) => {
                    let mp = &raw const (*m).mi_params;
                    let fits = |at: i32, n: i32, cap: i32| (0..=cap).contains(&n) && at <= cap - n;
                    efu_chk(
                        r >= 0 && k >= 0 && fits(k, w, (*mp).mi_cols) && fits(r, h, (*mp).mi_rows),
                        "CopyMvs OOB",
                    );
                    efu_nn((*efu_nn((*m).cur_frame)).mvs);
                    cpmv(m, &raw const (*e.p.ctx).mic, r, k, w, h)
                }
                F::AdaptRd(b) => {
                    (efu_nn((*c).ppi), efu_nn((*m).seq_params));
                    o = O::I(ardm(c.cast_mut(), b))
                }
                F::DqOff(bd, q, b) => o = O::I(dqo(bd, q, b)),
                F::SrcVf(bs, so, lo, ss, ls) => {
                    let (fp, sp, lp) = src_pair(bs, so, lo, ss, ls, false);
                    o = O::Pair(fp.vf.expect("v")(sp, ss, lp, ls, psse), sse);
                }
                F::SrcMotion(bs, so, lo, ss, ls, hs, si) => {
                    let (fp, sp, lp) = src_pair(bs, so, lo, ss, ls, true);
                    let base = if hs {
                        *efu_nnc((*c).src_sad_blk_64x64).add(efu_rng(
                            si,
                            1,
                            (*c).src_sad_blk_alloc_size,
                        )) as u32
                    } else {
                        fp.sdf.expect("s")(sp, ss, lp, ls)
                    };
                    let (lsi, q) = (
                        ls as isize,
                        [
                            lp.offset(-(ls as isize)),
                            lp.offset(-1),
                            lp.offset(1),
                            lp.offset(ls as isize),
                        ],
                    );
                    let _ = lsi;
                    fp.sdx4df.expect("x")(sp, ss, q.as_ptr().cast(), ls, pa4);
                    o = O::Motion(base, a4);
                }
                F::FillCo(np) => fco(
                    &raw mut (*t).mb.coeff_costs,
                    efu_nn((*t).mb.e_mbd.tile_ctx),
                    np,
                ),
                F::FillMo => fmo(
                    m.cast_mut(),
                    &raw mut (*t).mb.mode_costs,
                    efu_nn((*t).mb.e_mbd.tile_ctx),
                ),
                F::FillMv(fi, hp) => fmv(
                    &raw mut (*efu_nn((*t).mb.e_mbd.tile_ctx)).nmvc,
                    fi,
                    hp,
                    (*t).mb.mv_costs,
                ),
                F::FillDv => fdv(
                    &raw mut (*efu_nn((*t).mb.e_mbd.tile_ctx)).ndvc,
                    efu_nn((*t).mb.dv_costs),
                ),
                F::MemErr(s) => ierr(
                    efu_nn((*m).error),
                    ME,
                    c"%.*s".as_ptr(),
                    s.len() as i32,
                    s.as_ptr(),
                ),
            }
        }
        o
    }

    pub(super) enum UOp<'b> {
        CbStart,
        SetRdmult(i32),
        ReadSsimFactor(i32),
        SetErrorPerBit(&'b mut i32, i32),
        SumIntraStats(bool),
        RestoreContext(i32, i32, BLOCK_SIZE, i32),
        SaveContext(i32, i32, BLOCK_SIZE, i32),
        FixedPartInfo,
        FixedPartSetCell(i32, i32, i32, i32, BLOCK_SIZE),
        MiDims,
        GetPartition(i32, i32, BLOCK_SIZE),
        ResetMbmiInfo,
        ResetMbmiGridCol(i32),
        ResetMbmiClearRow(i32, i32, usize, Option<usize>),
        BackupSbSetup(i32, i32),
        BackupSbFields(i32, i32),
        RestoreSbInfo,
        RestoreSbFields(i32, i32),
        SrcDiffInfo,
        FreeSlot(MbFreeKind),
        TplInfo(i32, bool),
        IsTplEligible(i32),
        ReadTplSample(i32, i32),
        ReadTplBlock(i32, i32),
        UpdStatePrep(i32, i32, BLOCK_SIZE, RUN_TYPE),
        UpdStateSegId(i32, i32, BLOCK_SIZE),
        UpdStateCyclicRefresh(i32, i32, BLOCK_SIZE, RUN_TYPE),
        UpdStateCflAndSegCosts(i32, i32, BLOCK_SIZE, RUN_TYPE),
        UpdStateZeroMv(i32, i32, i32, bool),
        UpdStateMiGridAndQuant(i32, i32, bool),
        UpdStateInterpCounts,
        UpdStateCopyMvs(i32, i32, i32, i32),
        AdaptiveRdmult(f64),
        ReadInactiveZone(i32, bool),
        SetRbAndGetDeltaQOffset(f64, aom_bit_depth_t, i32, f64),
        SrcPrep,
        SrcVf(BLOCK_SIZE, i32, i32),
        SrcNeighbors(i32, i32, bool, bool),
        SrcMotionSad(BLOCK_SIZE, i32, i32, usize),
        SrcBlendPlane(usize, BLOCK_SIZE, i32, i32),
        WriteSrcState(CONTENT_STATE_SB, i32),
        ApplyCostUpdates(bool, bool, bool, bool),
        ErrorSetjmp,
        AllocSlot(MbAllocKind),
        MemError(&'b AllocSpec),
        ReadTwoPassCodedErr(i32),
    }

    pub(super) enum UOut {
        Unit,
        Bool(bool),
        I32(i32),
        I32Pair(i32, i32),
        OptF64(Option<f64>),
        U32Pair(u32, u32),
        CbStart(i32, f64),
        OptTpl(Option<(i32, i32, u8, u8)>),
        TplSample(TplRdSample),
        TplBlock(i32, i32, [int_mv; 7]),
        UpdPre(i32, i32, bool),
        SrcPrep(bool, bool, i32, i32, i32, i32, CONTENT_STATE_SB, i32),
        Neighbors(Option<(PREDICTION_MODE, MV)>, Option<(PREDICTION_MODE, MV)>),
        MotionSad(u32, [u32; 4]),
        FixedPartInfo(i32, i32, i32, BLOCK_SIZE),
        Partition(PARTITION_TYPE),
        ResetMbmiInfo(BLOCK_SIZE, i32, i32),
        SbCtxInfo(BLOCK_SIZE, i32),
        SrcDiffInfo(i32, i32, i32),
    }

    pub(super) struct UtilsEnv<'a> {
        p: EnvPtrs,
        _m: PhantomData<&'a ()>,
    }

    #[cold]
    #[inline(never)]
    pub(super) fn fail_bounds(msg: &'static str) -> ! {
        panic!("{msg}");
    }

    #[derive(Copy, Clone)]
    struct PlaneDim {
        has_buf: bool,
        w: i32,
        h: i32,
        /// Columns and rows that may be used, see `plane_extent!`.
        extent: [i32; 2],
        b: i32,
        s: i32,
        sx: i32,
        sy: i32,
    }

    #[inline(always)]
    fn check_rect(
        mr: i32,
        mc: i32,
        bw: usize,
        bh: usize,
        sx: i32,
        sy: i32,
        src: PlaneDim,
        lsrc: PlaneDim,
        pad_lsrc: usize,
    ) -> (usize, usize, usize, usize) {
        if !(0..=2).contains(&sx) || !(0..=2).contains(&sy) {
            fail_bounds("invalid subsampling shift");
        }
        let ro = usize::try_from(mr)
            .ok()
            .and_then(|v| v.checked_shl((2 - sy) as u32))
            .unwrap_or_else(|| fail_bounds("mi_row out of range"));
        let co = usize::try_from(mc)
            .ok()
            .and_then(|v| v.checked_shl((2 - sx) as u32))
            .unwrap_or_else(|| fail_bounds("mi_col out of range"));
        let limit = |v: i32| usize::try_from(v).unwrap_or(0);
        let ([sw, sh], ss) = (src.extent.map(limit), limit(src.s));
        let ([lw, lh], lss) = (lsrc.extent.map(limit), limit(lsrc.s));
        let (lbx, lby) = (
            usize::try_from(lsrc.b >> sx).unwrap_or(0),
            usize::try_from(lsrc.b >> sy).unwrap_or(0),
        );
        let ok = src.has_buf
            && lsrc.has_buf
            && ss >= bw
            && lss >= bw
            && ro.checked_add(bh).is_some_and(|e| e <= sh)
            && co.checked_add(bw).is_some_and(|e| e <= sw)
            && ro.checked_add(bh + pad_lsrc).is_some_and(|e| e <= lh)
            && co.checked_add(bw + pad_lsrc).is_some_and(|e| e <= lw)
            && (pad_lsrc == 0
                || (ro.saturating_add(lby) >= pad_lsrc && co.saturating_add(lbx) >= pad_lsrc));
        if !ok {
            fail_bounds("plane rectangle out of bounds");
        }
        let s_off = ss
            .checked_mul(ro)
            .and_then(|v| v.checked_add(co))
            .unwrap_or_else(|| fail_bounds("src off"));
        let l_off = lss
            .checked_mul(ro)
            .and_then(|v| v.checked_add(co))
            .unwrap_or_else(|| fail_bounds("lsrc off"));
        (s_off, l_off, ss, lss)
    }

    #[inline(always)]
    fn checked_mi_idx(mp: &CommonModeInfoParams, mr: i32, mc: i32) -> i64 {
        if mr < 0 || mc < 0 || mr >= mp.mi_rows || mc >= mp.mi_cols || mp.mi_stride < 0 {
            fail_bounds("mi coordinates out of bounds");
        }
        (mr as i64) * (mp.mi_stride as i64) + (mc as i64)
    }

    #[inline(always)]
    fn store_alloc(x: &mut MACROBLOCK, k: MbAllocKind, p: *mut c_void) {
        match k {
            MbAllocKind::SrcDiff(pl) => x.plane[pl].src_diff = p.cast(),
            MbAllocKind::MbRdRecord => x.txfm_search_info.mb_rd_record = p.cast(),
            MbAllocKind::InterModesInfo => x.inter_modes_info = p.cast(),
            MbAllocKind::SegMask => x.e_mbd.seg_mask = p.cast(),
            MbAllocKind::WinnerModeStats => x.winner_mode_stats = p.cast(),
            MbAllocKind::DqcoeffBuf => x.dqcoeff_buf = p.cast(),
        }
    }

    #[inline(always)]
    fn put_alloc(x: &mut MACROBLOCK, k: MbAllocKind, p: *mut c_void) -> bool {
        store_alloc(x, k, p);
        !p.is_null()
    }

    #[inline(always)]
    fn take_free(x: &mut MACROBLOCK, k: MbFreeKind) -> *mut c_void {
        match k {
            MbFreeKind::SrcDiff(p) => {
                ::core::mem::replace(&mut x.plane[p].src_diff, ptr::null_mut()).cast()
            }
            MbFreeKind::MbRdRecord => {
                ::core::mem::replace(&mut x.txfm_search_info.mb_rd_record, ptr::null_mut()).cast()
            }
            MbFreeKind::InterModesInfo => {
                ::core::mem::replace(&mut x.inter_modes_info, ptr::null_mut()).cast()
            }
            MbFreeKind::SegMask => {
                ::core::mem::replace(&mut x.e_mbd.seg_mask, ptr::null_mut()).cast()
            }
            MbFreeKind::WinnerModeStats => {
                ::core::mem::replace(&mut x.winner_mode_stats, ptr::null_mut()).cast()
            }
            MbFreeKind::DqcoeffBuf => {
                ::core::mem::replace(&mut x.dqcoeff_buf, ptr::null_mut()).cast()
            }
        }
    }

    impl<'a> UtilsEnv<'a> {
        // SAFETY: Any non-null pointers in `p` must point to valid initialized encoder
        // structs for `'a`, in the state the encoder keeps them: every buffer they name is
        // null or as large as its size fields say, `mib` points into `mi_grid_base`,
        // `xd.mi` into the grid at the current block, and `error` is armed when `setjmp`
        // is set. `p.tx` entries lie behind the transform-context pointers. Shared structs
        // (`cpi`, `common`, `tile`, `ppi`) are accessed only through disjoint read-only
        // leaf fields, never whole-struct borrowed. Workers that share a `cpi` pass block
        // coordinates only from superblocks they own.
        #[inline(always)]
        pub(super) unsafe fn new(mut p: EnvPtrs) -> Self {
            if p.cm.is_null() && !p.cpi.is_null() {
                p.cm = &raw const (*p.cpi).common;
            }
            Self { p, _m: PhantomData }
        }

        #[inline(always)]
        pub(super) fn with_ro<R>(&mut self, f: impl FnOnce(&RoCtx<'_>) -> R) -> R {
            let EfuFO::Flags(allow_intrabc, stat_gen, stat_2p) = efu_ffi(self, EfuF::RoFlags)
            else {
                unreachable!()
            };
            let EfuRO::R0(rd_r0, gf_idx) = efu_ro(self, EfuBR::R0) else {
                unreachable!()
            };
            let EfuRO::Ppi(ppi_opt) = efu_ro(self, EfuBR::Ppi) else {
                unreachable!()
            };
            let (gf_size, avg_inter_q, gf_update_type) = match ppi_opt {
                Some((_, prc)) => {
                    let EfuRO::I32(gs) = efu_ro(self, EfuBR::GfSz) else {
                        unreachable!()
                    };
                    let ut = if (0..MAX_STATIC_GF_GROUP_LENGTH).contains(&gf_idx) {
                        let EfuRO::Gf(_, u) = efu_ro(self, EfuBR::Gf(gf_idx as usize)) else {
                            unreachable!()
                        };
                        u as i32
                    } else {
                        0
                    };
                    (gs, prc.avg_frame_qindex[INTER_FRAME as usize], ut)
                }
                None => (0, 0, 0),
            };
            let EfuRO::Seq(Some(sp)) = efu_ro(self, EfuBR::Seq) else {
                fail_bounds("with_ro: null seq_params")
            };
            let EfuRO::Cm0(mp, qp, seg) = efu_ro(self, EfuBR::Cm0) else {
                unreachable!()
            };
            let EfuRO::Cm1(feat, cf, dq) = efu_ro(self, EfuBR::Cm1) else {
                unreachable!()
            };
            let EfuRO::I32(superres_w) = efu_ro(self, EfuBR::SrW) else {
                unreachable!()
            };
            let EfuRO::U8V(superres_d) = efu_ro(self, EfuBR::SrD) else {
                unreachable!()
            };
            let (intra_only, num_planes) = (
                matches!(u32::from(cf.frame_type), KEY_FRAME | INTRA_ONLY_FRAME),
                num_planes_from_seq(sp),
            );
            let EfuRO::Cp0(oxcf, sf, roi) = efu_ro(self, EfuBR::Cp0) else {
                unreachable!()
            };
            let EfuRO::Cp1(rc, svc) = efu_ro(self, EfuBR::Cp1) else {
                unreachable!()
            };
            let ro = RoCtx {
                oxcf,
                sf,
                sp,
                mp,
                qp,
                dq,
                feat,
                seg,
                cf,
                roi,
                rc,
                svc,
                gf_idx,
                gf_size,
                gf_update_type,
                avg_inter_q,
                rd_r0,
                superres_w,
                superres_d,
                num_planes,
                intra_only,
                allow_intrabc,
                stat_gen,
                stat_2p,
            };
            f(&ro)
        }

        #[inline]
        pub(super) fn op(&mut self, op: UOp<'_>) -> UOut {
            dispatch_u(self, op)
        }
    }

    /// Alignment (`0`: plain `aom_malloc`) and byte size of an `MbAllocKind` buffer.
    pub(super) fn slot_layout(e: &UtilsEnv<'_>, kind: MbAllocKind) -> (usize, usize) {
        use ::core::mem::size_of;
        let seq = || {
            let EfuRO::Seq(Some(sp)) = efu_ro(e, EfuBR::Seq) else {
                fail_bounds("AllocSlot: null seq_params")
            };
            (sp.subsampling_x, sp.subsampling_y, usize::from(sp.sb_size))
        };
        match kind {
            MbAllocKind::SrcDiff(pl) => {
                if pl >= MAX_MB_PLANE as usize {
                    fail_bounds("AllocSlot: plane OOB");
                }
                let (sx, sy, _) = seq();
                let n = core::src_diff_buf_elems(pl as i32, sx, sy);
                (32, n.wrapping_mul(size_of::<i16>()))
            }
            MbAllocKind::MbRdRecord => (0, size_of::<MB_RD_RECORD>()),
            MbAllocKind::InterModesInfo => (0, size_of::<inter_modes_info>()),
            MbAllocKind::SegMask => (16, 2 * (1 << 7) * (1 << 7)),
            MbAllocKind::WinnerModeStats => {
                let EfuRO::Cp0(_, sf, _) = efu_ro(e, EfuBR::Cp0) else {
                    unreachable!()
                };
                let mwt = sf.winner_mode_sf.multi_winner_mode_type as usize;
                let n = winner_mode_count_allowed[mwt] as usize;
                (0, n.wrapping_mul(size_of::<WinnerModeStats>()))
            }
            MbAllocKind::DqcoeffBuf => {
                let pels = 1_usize << usize::from(num_pels_log2_lookup[seq().2]);
                (32, pels.wrapping_mul(size_of::<tran_low_t>()))
            }
        }
    }

    fn plane_dim(e: &UtilsEnv<'_>, last: bool, pl: usize) -> Option<PlaneDim> {
        let EfuRO::Yv(opt) = efu_ro(e, EfuBR::Pl0(last)) else {
            unreachable!()
        };
        let uv = usize::from(pl != 0);
        opt.map(|y| {
            let EfuRO::Bool(has_buf) = efu_ro(e, EfuBR::PlB(y, pl)) else {
                unreachable!()
            };
            let EfuRO::I2(w, h) = efu_ro(e, EfuBR::PlW(y, uv)) else {
                unreachable!()
            };
            let EfuRO::I2(columns, rows) = efu_ro(e, EfuBR::PlX(y, pl)) else {
                unreachable!()
            };
            let EfuRO::I32(s) = efu_ro(e, EfuBR::PlS(y, uv)) else {
                unreachable!()
            };
            PlaneDim {
                has_buf,
                w,
                h,
                extent: [columns, rows],
                b: y.border,
                s,
                sx: y.subsampling_x,
                sy: y.subsampling_y,
            }
        })
    }

    fn op_set_rdmult(e: &mut UtilsEnv<'_>, seg_id: i32) -> i32 {
        let EfuRO::R0(_, gi) = efu_ro(e, EfuBR::R0) else {
            unreachable!()
        };
        let EfuRO::Ppi(Some((_, prc))) = efu_ro(e, EfuBR::Ppi) else {
            fail_bounds("SetRdmult: null ppi")
        };
        let gb = prc.gfu_boost;
        let (ld, ut) = if (0..MAX_STATIC_GF_GROUP_LENGTH).contains(&gi) {
            let EfuRO::Gf(l, u) = efu_ro(e, EfuBR::Gf(gi as usize)) else {
                unreachable!()
            };
            (l, u)
        } else {
            fail_bounds("SetRdmult: gf_idx OOB")
        };
        let EfuRO::Cp0(oxcf, ..) = efu_ro(e, EfuBR::Cp0) else {
            unreachable!()
        };
        let (fqp, tun, mode) = (
            oxcf.q_cfg.use_fixed_qp_offsets,
            oxcf.tune_cfg.tuning,
            oxcf.mode,
        );
        let EfuMO::X(x) = efu_bm(e, EfuBM::X) else {
            unreachable!()
        };
        let dq = x.rdmult_delta_qindex;
        let EfuRO::Seq(Some(sp)) = efu_ro(e, EfuBR::Seq) else {
            fail_bounds("SetRdmult: null seq_params")
        };
        let bd = sp.bit_depth;
        let EfuRO::Cm0(_, qp, seg) = efu_ro(e, EfuBR::Cm0) else {
            unreachable!()
        };
        let EfuRO::Cm1(_, cf, _) = efu_ro(e, EfuBR::Cm1) else {
            unreachable!()
        };
        let (ft, bq, ydc) = (cf.frame_type, qp.base_qindex, qp.y_dc_delta_q);
        let q = if seg_id >= 0 {
            get_qindex(seg, seg_id, bq)
        } else {
            bq + dq + ydc
        };
        let (boost, ldepth) = core::rdmult_boost_and_layer(gb, ld);
        let EfuFO::I(v) = efu_ffi(
            e,
            EfuF::RdMult((q, bd, ut, ldepth, boost, ft, fqp, tun, mode)),
        ) else {
            unreachable!()
        };
        v
    }

    fn op_tpl_read(e: &mut UtilsEnv<'_>, idx: i32, pos: i32, is_sample: bool) -> UOut {
        let EfuRO::Ppi(Some((td, ..))) = efu_ro(e, EfuBR::Ppi) else {
            fail_bounds("ReadTpl: null ppi")
        };
        if td.tpl_frame.is_null() || !(0..MAX_TPL_FRAME_IDX).contains(&idx) {
            fail_bounds("ReadTpl: invalid frame index");
        }
        let EfuRO::Tf(tf) = efu_ro(e, EfuBR::Tf(idx as usize)) else {
            unreachable!()
        };
        let cap = usize::try_from(tf.width)
            .ok()
            .and_then(|w| {
                usize::try_from(tf.height)
                    .ok()
                    .and_then(|h| w.checked_mul(h))
            })
            .unwrap_or(0);
        let p = usize::try_from(pos).unwrap_or(usize::MAX);
        if tf.tpl_stats_ptr.is_null() || p >= cap {
            fail_bounds("ReadTpl: pos out of bounds");
        }
        let EfuRO::Ts(stats) = efu_ro(e, EfuBR::Ts(idx as usize, cap)) else {
            unreachable!()
        };
        let s = &stats[p];
        if is_sample {
            UOut::TplSample(TplRdSample {
                srcrf_dist: s.srcrf_dist,
                srcrf_sse: s.srcrf_sse,
                srcrf_rate: s.srcrf_rate,
                recrf_dist: s.recrf_dist,
                mc_dep_rate: s.mc_dep_rate,
                mc_dep_dist: s.mc_dep_dist,
            })
        } else {
            UOut::TplBlock(s.inter_cost, s.intra_cost, s.mv)
        }
    }

    fn op_ctx_transfer(
        e: &mut UtilsEnv<'_>,
        restore: bool,
        mr: i32,
        mc: i32,
        bs: BLOCK_SIZE,
        np: i32,
    ) {
        if mr < 0
            || mc < 0
            || (bs as usize) >= BLOCK_SIZES_ALL as usize
            || !(0..=MAX_MB_PLANE).contains(&np)
        {
            fail_bounds("Save/RestoreContext: invalid args");
        }
        let (mw, mh, npu) = (
            usize::from(mi_size_wide[bs as usize]),
            usize::from(mi_size_high[bs as usize]),
            np as usize,
        );
        let tx_row = (mr & MAX_MIB_MASK) as usize;
        let (ss, ae_null, ap_null, ta_ptr, tl_ptr) = if !e.p.x.is_null() {
            let EfuMO::X(x) = efu_bm(e, EfuBM::X) else {
                unreachable!()
            };
            let xd = &x.e_mbd;
            (
                [
                    (xd.plane[0].subsampling_x, xd.plane[0].subsampling_y),
                    (xd.plane[1].subsampling_x, xd.plane[1].subsampling_y),
                    (xd.plane[2].subsampling_x, xd.plane[2].subsampling_y),
                ],
                [
                    xd.above_entropy_context[0].is_null(),
                    xd.above_entropy_context[1].is_null(),
                    xd.above_entropy_context[2].is_null(),
                ],
                xd.above_partition_context.is_null(),
                xd.above_txfm_context,
                xd.left_txfm_context,
            )
        } else {
            let EfuMO::Td(td) = efu_bm(e, EfuBM::Td) else {
                unreachable!()
            };
            let xd = &td.mb.e_mbd;
            (
                [
                    (xd.plane[0].subsampling_x, xd.plane[0].subsampling_y),
                    (xd.plane[1].subsampling_x, xd.plane[1].subsampling_y),
                    (xd.plane[2].subsampling_x, xd.plane[2].subsampling_y),
                ],
                [
                    xd.above_entropy_context[0].is_null(),
                    xd.above_entropy_context[1].is_null(),
                    xd.above_entropy_context[2].is_null(),
                ],
                xd.above_partition_context.is_null(),
                xd.above_txfm_context,
                xd.left_txfm_context,
            )
        };
        if ap_null {
            fail_bounds("Save/RestoreContext: null above_partition_context");
        }
        for p in 0..npu {
            let (sx, sy) = ss[p];
            if !(0..=2).contains(&sx) || !(0..=2).contains(&sy) {
                fail_bounds("Save/RestoreContext: bad subsampling");
            }
            if (mw >> sx) > 0 && ae_null[p] {
                fail_bounds("Save/RestoreContext: null above_entropy_context");
            }
        }
        if restore {
            let is_rd = matches!(e.p.extra, ExtraPtrs::RdCtxConst(p) if !p.is_null());
            let EfuRO::RdC(c) = efu_ro(e, if is_rd { EfuBR::RdC } else { EfuBR::SbRdC }) else {
                unreachable!()
            };
            let (a, l, sa, sl, ta, tl, p_ta, p_tl) =
                (c.a, c.l, c.sa, c.sl, c.ta, c.tl, c.p_ta, c.p_tl);
            if (mw > 0 && p_ta.is_null()) || (mh > 0 && p_tl.is_null()) {
                fail_bounds("RestoreContext: null txfm ptr");
            }
            for p in 0..npu {
                let (sx, sy) = ss[p];
                let (a_len, l_len) = (mw >> sx, mh >> sy);
                if a_len > 0 {
                    let EfuMO::I8M(dst) = efu_bm(e, EfuBM::AeM(p, (mc >> sx) as usize, a_len))
                    else {
                        unreachable!()
                    };
                    dst.copy_from_slice(&a[mw * p..mw * p + a_len]);
                }
                let lr = tx_row >> sy;
                if !e.p.x.is_null() {
                    let EfuMO::X(x) = efu_bm(e, EfuBM::X) else {
                        unreachable!()
                    };
                    x.e_mbd.left_entropy_context[p][lr..lr + l_len]
                        .copy_from_slice(&l[mh * p..mh * p + l_len]);
                } else {
                    let EfuMO::Td(td) = efu_bm(e, EfuBM::Td) else {
                        unreachable!()
                    };
                    td.mb.e_mbd.left_entropy_context[p][lr..lr + l_len]
                        .copy_from_slice(&l[mh * p..mh * p + l_len]);
                }
            }
            if mw > 0 {
                let EfuMO::I8M(ap) = efu_bm(e, EfuBM::ApM(mc as usize, mw)) else {
                    unreachable!()
                };
                ap.copy_from_slice(&sa[..mw]);
            }
            if !e.p.x.is_null() {
                let EfuMO::X(x) = efu_bm(e, EfuBM::X) else {
                    unreachable!()
                };
                x.e_mbd.left_partition_context[tx_row..tx_row + mh].copy_from_slice(&sl[..mh]);
                x.e_mbd.above_txfm_context = p_ta;
                x.e_mbd.left_txfm_context = p_tl;
            } else {
                let EfuMO::Td(td) = efu_bm(e, EfuBM::Td) else {
                    unreachable!()
                };
                td.mb.e_mbd.left_partition_context[tx_row..tx_row + mh].copy_from_slice(&sl[..mh]);
                td.mb.e_mbd.above_txfm_context = p_ta;
                td.mb.e_mbd.left_txfm_context = p_tl;
            }
            if mw > 0 {
                let EfuMO::U8M(dta) = efu_bm(
                    e,
                    if is_rd {
                        EfuBM::RdTa(mw)
                    } else {
                        EfuBM::SbTa(mw)
                    },
                ) else {
                    unreachable!()
                };
                dta.copy_from_slice(&ta[..mw]);
            }
            if mh > 0 {
                let EfuMO::U8M(dtl) = efu_bm(
                    e,
                    if is_rd {
                        EfuBM::RdTl(mh)
                    } else {
                        EfuBM::SbTl(mh)
                    },
                ) else {
                    unreachable!()
                };
                dtl.copy_from_slice(&tl[..mh]);
            }
        } else {
            if (mw > 0 && ta_ptr.is_null()) || (mh > 0 && tl_ptr.is_null()) {
                fail_bounds("SaveContext: null txfm ptr");
            }
            let mut a = [0 as ENTROPY_CONTEXT; 3 * MAX_MIB_SIZE as usize];
            let mut l = [0 as ENTROPY_CONTEXT; 3 * MAX_MIB_SIZE as usize];
            let mut sa = [0 as PARTITION_CONTEXT; MAX_MIB_SIZE as usize];
            let mut sl = [0 as PARTITION_CONTEXT; MAX_MIB_SIZE as usize];
            let mut ta = [0u8; MAX_MIB_SIZE as usize];
            let mut tl = [0u8; MAX_MIB_SIZE as usize];
            for p in 0..npu {
                let (sx, sy) = ss[p];
                let (a_len, l_len) = (mw >> sx, mh >> sy);
                if a_len > 0 {
                    let EfuRO::I8(src) = efu_ro(e, EfuBR::Ae(p, (mc >> sx) as usize, a_len)) else {
                        unreachable!()
                    };
                    a[mw * p..mw * p + a_len].copy_from_slice(src);
                }
                let lr = tx_row >> sy;
                let src_l = if !e.p.x.is_null() {
                    let EfuMO::X(x) = efu_bm(e, EfuBM::X) else {
                        unreachable!()
                    };
                    x.e_mbd.left_entropy_context[p]
                } else {
                    let EfuMO::Td(td) = efu_bm(e, EfuBM::Td) else {
                        unreachable!()
                    };
                    td.mb.e_mbd.left_entropy_context[p]
                };
                l[mh * p..mh * p + l_len].copy_from_slice(&src_l[lr..lr + l_len]);
            }
            if mw > 0 {
                let EfuRO::I8(ap) = efu_ro(e, EfuBR::Ap(mc as usize, mw)) else {
                    unreachable!()
                };
                sa[..mw].copy_from_slice(ap);
                let EfuRO::U8(sta) = efu_ro(e, EfuBR::At(mw)) else {
                    unreachable!()
                };
                ta[..mw].copy_from_slice(sta);
            }
            let lp = if !e.p.x.is_null() {
                let EfuMO::X(x) = efu_bm(e, EfuBM::X) else {
                    unreachable!()
                };
                x.e_mbd.left_partition_context
            } else {
                let EfuMO::Td(td) = efu_bm(e, EfuBM::Td) else {
                    unreachable!()
                };
                td.mb.e_mbd.left_partition_context
            };
            sl[..mh].copy_from_slice(&lp[tx_row..tx_row + mh]);
            if mh > 0 {
                let EfuRO::U8(stl) = efu_ro(e, EfuBR::Lt(mh)) else {
                    unreachable!()
                };
                tl[..mh].copy_from_slice(stl);
            }
            let is_rdm = matches!(e.p.extra, ExtraPtrs::RdCtxMut(p) if !p.is_null());
            let EfuMO::RdM(c) = efu_bm(e, if is_rdm { EfuBM::RdM } else { EfuBM::SbRdM }) else {
                unreachable!()
            };
            for p in 0..npu {
                let (sx, sy) = ss[p];
                let (a_len, l_len) = (mw >> sx, mh >> sy);
                c.a[mw * p..mw * p + a_len].copy_from_slice(&a[mw * p..mw * p + a_len]);
                c.l[mh * p..mh * p + l_len].copy_from_slice(&l[mh * p..mh * p + l_len]);
            }
            c.sa[..mw].copy_from_slice(&sa[..mw]);
            c.sl[..mh].copy_from_slice(&sl[..mh]);
            c.ta[..mw].copy_from_slice(&ta[..mw]);
            c.tl[..mh].copy_from_slice(&tl[..mh]);
            c.p_ta = ta_ptr;
            c.p_tl = tl_ptr;
        }
    }

    fn op_upd_state_prep(
        e: &mut UtilsEnv<'_>,
        mr: i32,
        mc: i32,
        bs: BLOCK_SIZE,
        dry: RUN_TYPE,
    ) -> UOut {
        if e.p.td.is_null() || (bs as usize) >= BLOCK_SIZES_ALL as usize {
            fail_bounds("UpdStatePrep: invalid args");
        }
        let EfuRO::Cm0(mp, ..) = efu_ro(e, EfuBR::Cm0) else {
            unreachable!()
        };
        let EfuRO::Cm1(_, cf, _) = efu_ro(e, EfuBR::Cm1) else {
            unreachable!()
        };
        let EfuRO::I2(w, h) = efu_ro(e, EfuBR::Wh) else {
            unreachable!()
        };
        let EfuRO::Seq(sp_opt) = efu_ro(e, EfuBR::Seq) else {
            unreachable!()
        };
        let gidx = checked_mi_idx(mp, mr, mc);
        let (mis, gsz, mp_tx_ok, ft) = (
            mp.mi_stride,
            mp.mi_grid_size,
            !mp.tx_type_map.is_null(),
            cf.frame_type as i32,
        );
        let np = sp_opt.map(num_planes_from_seq).unwrap_or(0) as usize;
        let EfuMO::Td(td) = efu_bm(e, EfuBM::Td) else {
            unreachable!()
        };
        if td.mb.e_mbd.mi.is_null() {
            fail_bounds("UpdStatePrep: null xd.mi");
        }
        if e.p.ctx.is_null() {
            efu_ffi(e, EfuF::CtxNull((ft, w, h, mc, mr, bs as i32)));
        }
        let EfuFO::I(rft) = efu_ffi(e, EfuF::Rft) else {
            unreachable!()
        };
        let (bw, bh, is_inter, xd_tx_ok, xd_tx_s) = {
            let EfuMO::TdCtxMi(td, ctx, ma) = efu_bm(e, EfuBM::TdCtxMi) else {
                unreachable!()
            };
            let is_inter = mbmi_is_inter(&ctx.mic);
            let (bw, bh) = core::update_state_prepare(td, ctx, ma, bs, rft as usize, np);
            (
                bw,
                bh,
                is_inter,
                !td.mb.e_mbd.tx_type_map.is_null(),
                td.mb.e_mbd.tx_type_map_stride,
            )
        };
        if dry == 0 {
            let end = gidx
                .checked_add((bh as i64 - 1) * (mis as i64))
                .and_then(|v| v.checked_add(bw as i64))
                .unwrap_or(i64::MAX);
            if !mp_tx_ok
                || !xd_tx_ok
                || gidx < 0
                || bh <= 0
                || bw <= 0
                || xd_tx_s < 0
                || end > gsz as i64
            {
                fail_bounds("UpdStatePrep: tx_type_map out of bounds");
            }
            let (mis_u, ss_u, bw_u, bh_u) =
                (mis as usize, xd_tx_s as usize, bw as usize, bh as usize);
            let slen = (bh_u - 1)
                .checked_mul(ss_u)
                .and_then(|v| v.checked_add(bw_u))
                .unwrap_or(usize::MAX);
            if slen > 1024 {
                fail_bounds("UpdStatePrep: tx_type_map src len OOB");
            }
            let mut src_buf = [0u8; 1024];
            {
                let EfuMO::U8(src) = efu_bm(e, EfuBM::TxS(slen)) else {
                    unreachable!()
                };
                src_buf[..slen].copy_from_slice(src);
            }
            for r in 0..bh_u {
                let EfuMO::U8M(row) = efu_bm(e, EfuBM::TxD(gidx as usize + r * mis_u, bw_u)) else {
                    unreachable!()
                };
                row.copy_from_slice(&src_buf[r * ss_u..r * ss_u + bw_u]);
            }
            efu_bm(e, EfuBM::SetTxMap(gidx as usize));
        }
        UOut::UpdPre(bw, bh, is_inter)
    }

    fn op_src_rect(
        e: &mut UtilsEnv<'_>,
        mode: u8,
        pl: usize,
        bs: BLOCK_SIZE,
        mr: i32,
        mc: i32,
        sad_idx: usize,
    ) -> UOut {
        let (sx, sy) = if mode == 2 {
            let EfuRO::Seq(Some(sp)) = efu_ro(e, EfuBR::Seq) else {
                fail_bounds("SrcBlendPlane: null seq_params")
            };
            if pl >= num_planes_from_seq(sp) as usize {
                fail_bounds("SrcBlendPlane: plane OOB");
            }
            if pl == 0 {
                (0, 0)
            } else {
                (sp.subsampling_x, sp.subsampling_y)
            }
        } else {
            (0, 0)
        };
        if (bs as usize) >= BLOCK_SIZES_ALL as usize {
            fail_bounds("SrcRect: invalid bsize");
        }
        let EfuRO::Ppi(ppi_opt) = efu_ro(e, EfuBR::Ppi) else {
            unreachable!()
        };
        if mode != 2 && ppi_opt.is_none() {
            fail_bounds("SrcRect: null ppi");
        }
        let EfuRO::Usz(sad_cap) = efu_ro(e, EfuBR::SadN) else {
            unreachable!()
        };
        let EfuRO::Bool(has_sad) = efu_ro(e, EfuBR::SadOk) else {
            unreachable!()
        };
        if mode == 1 && has_sad && sad_idx >= sad_cap {
            fail_bounds("SrcMotionSad: sad index out of bounds");
        }
        let Some(src) = plane_dim(e, false, pl) else {
            fail_bounds("SrcRect: null source")
        };
        let Some(lsrc) = plane_dim(e, true, pl) else {
            fail_bounds("SrcRect: null last_source")
        };
        let (bw, bh) = (
            usize::from(block_size_wide[bs as usize]) >> sx,
            usize::from(block_size_high[bs as usize]) >> sy,
        );
        let (so, lo, ss, lss) =
            check_rect(mr, mc, bw, bh, sx, sy, src, lsrc, usize::from(mode == 1));
        match mode {
            0 => {
                let EfuFO::Pair(v, sse) = efu_ffi(e, EfuF::SrcVf(bs, so, lo, src.s, lsrc.s)) else {
                    unreachable!()
                };
                UOut::U32Pair(v, sse)
            }
            1 => {
                let EfuFO::Motion(base, a) = efu_ffi(
                    e,
                    EfuF::SrcMotion(bs, so, lo, src.s, lsrc.s, has_sad, sad_idx),
                ) else {
                    unreachable!()
                };
                UOut::MotionSad(base, a)
            }
            _ => {
                if bh > 0 && bw > 0 {
                    if bw > 128 {
                        fail_bounds("SrcBlendPlane: bw > 128");
                    }
                    let mut lrow = [0u8; 128];
                    for i in 0..bh {
                        {
                            let EfuMO::U8(lb) = efu_bm(e, EfuBM::LstB(pl, lo + i * lss, bw)) else {
                                unreachable!()
                            };
                            lrow[..bw].copy_from_slice(lb);
                        }
                        let EfuMO::U8M(sb) = efu_bm(e, EfuBM::SrcB(pl, so + i * ss, bw)) else {
                            unreachable!()
                        };
                        core::blend_row_avg_u8(sb, &lrow[..bw]);
                    }
                }
                UOut::Unit
            }
        }
    }

    fn dispatch_u(e: &mut UtilsEnv<'_>, op: UOp<'_>) -> UOut {
        match op {
            UOp::CbStart => {
                let dq = op_set_rdmult(e, -1);
                let EfuMO::X(x) = efu_bm(e, EfuBM::X) else {
                    unreachable!()
                };
                UOut::CbStart(dq, x.rb)
            }
            UOp::SetRdmult(sid) => UOut::I32(op_set_rdmult(e, sid)),
            UOp::ReadSsimFactor(idx) => {
                let EfuRO::Cm0(mp, ..) = efu_ro(e, EfuBR::Cm0) else {
                    unreachable!()
                };
                let nr = usize::try_from(mp.mi_rows.checked_add(3).unwrap_or(-1) / 4).unwrap_or(0);
                let nc = usize::try_from(mp.mi_cols.checked_add(3).unwrap_or(-1) / 4).unwrap_or(0);
                let (cap, i) = (
                    nr.checked_mul(nc).unwrap_or(0),
                    usize::try_from(idx).unwrap_or(usize::MAX),
                );
                let EfuRO::Bool(ok) = efu_ro(e, EfuBR::SsimOk) else {
                    unreachable!()
                };
                if !ok {
                    fail_bounds("ReadSsimFactor: null");
                }
                let EfuRO::Ssim(sl) = efu_ro(e, EfuBR::Ssim(cap)) else {
                    unreachable!()
                };
                if i >= sl.len() {
                    fail_bounds("ReadSsimFactor: index out of bounds");
                }
                UOut::OptF64(Some(sl[i]))
            }
            UOp::SetErrorPerBit(epb, rdm) => {
                efu_ffi(e, EfuF::Epb(epb, rdm));
                UOut::Unit
            }
            UOp::SumIntraStats(io) => {
                let EfuMO::In(_, mbmi, cr) = efu_bm(e, EfuBM::In) else {
                    unreachable!()
                };
                let (ym, is_dc) = (mbmi.mode as i8, mbmi.mode as i32 == DC_PRED as i32);
                if io {
                    efu_ffi(e, EfuF::UpdYMode(ym));
                }
                let EfuFO::B(fia) = efu_ffi(e, EfuF::FilterIntra) else {
                    unreachable!()
                };
                let cfl = if cr {
                    let EfuFO::U8(v) = efu_ffi(e, EfuF::Cfl(true)) else {
                        unreachable!()
                    };
                    v
                } else {
                    0
                };
                let pctx = if cr && is_dc {
                    let EfuFO::I(v) = efu_ffi(e, EfuF::PalCtx) else {
                        unreachable!()
                    };
                    v as usize
                } else {
                    0
                };
                let EfuRO::Cm1(feat, ..) = efu_ro(e, EfuBR::Cm1) else {
                    unreachable!()
                };
                let sct = feat.allow_screen_content_tools;
                let EfuMO::In(fc, mbmi, cr) = efu_bm(e, EfuBM::In) else {
                    unreachable!()
                };
                core::sum_intra_stats(fc, mbmi, io, fia, cr, cfl, sct, pctx, |c, s, n| {
                    update_cdf_slice(c, s, n as usize)
                });
                UOut::Unit
            }
            UOp::RestoreContext(mr, mc, bs, np) => {
                op_ctx_transfer(e, true, mr, mc, bs, np);
                UOut::Unit
            }
            UOp::SaveContext(mr, mc, bs, np) => {
                op_ctx_transfer(e, false, mr, mc, bs, np);
                UOut::Unit
            }
            UOp::FixedPartInfo => {
                let EfuRO::Cm0(mp, ..) = efu_ro(e, EfuBR::Cm0) else {
                    unreachable!()
                };
                let EfuRO::Seq(Some(sp)) = efu_ro(e, EfuBR::Seq) else {
                    fail_bounds("FixedPart: null seq_params")
                };
                let (ms, ab) = (sp.mib_size, mp.mi_alloc_bsize);
                let EfuRO::Tile(ti) = efu_ro(e, EfuBR::TileP) else {
                    unreachable!()
                };
                UOut::FixedPartInfo(ms, ti.mi_row_end, ti.mi_col_end, ab)
            }
            UOp::FixedPartSetCell(mr, mc, r, c, bs) => {
                let EfuRO::Cm0(mp, ..) = efu_ro(e, EfuBR::Cm0) else {
                    unreachable!()
                };
                let (u, g) = (
                    (alloc_mi_idx(mp, mr, mc) + alloc_mi_idx(mp, r, c)) as isize,
                    mi_grid_idx(mp, r, c) as isize,
                );
                efu_ffi(e, EfuF::FixPtr(u, g));
                efu_ffi(e, EfuF::FixBs(u, bs));
                UOut::Unit
            }
            UOp::MiDims => {
                let EfuRO::Cm0(mp, ..) = efu_ro(e, EfuBR::Cm0) else {
                    unreachable!()
                };
                UOut::I32Pair(mp.mi_rows, mp.mi_cols)
            }
            UOp::GetPartition(r, c, bs) => {
                let EfuFO::Part(p) = efu_ffi(e, EfuF::Part(r, c, bs)) else {
                    unreachable!()
                };
                UOut::Partition(p)
            }
            UOp::ResetMbmiInfo => {
                let EfuRO::ResetMp(mp) = efu_ro(e, EfuBR::ResetMp) else {
                    unreachable!()
                };
                UOut::ResetMbmiInfo(mp.mi_alloc_bsize, mp.mi_alloc_stride, mp.mi_stride)
            }
            UOp::ResetMbmiGridCol(c) => {
                let EfuRO::ResetMp(mp) = efu_ro(e, EfuBR::ResetMp) else {
                    unreachable!()
                };
                UOut::I32(mi_grid_idx(mp, 0, c))
            }
            UOp::ResetMbmiClearRow(r, c, n, an) => {
                let EfuRO::ResetMp(mp) = efu_ro(e, EfuBR::ResetMp) else {
                    unreachable!()
                };
                let (gi, ai) = (
                    mi_grid_idx(mp, r, c) as isize,
                    alloc_mi_idx(mp, r, c) as isize,
                );
                efu_ffi(e, EfuF::ZeroGrid(gi, n));
                efu_ffi(e, EfuF::ZeroTx(gi, n));
                if let Some(a_len) = an.filter(|&v| v > 0) {
                    efu_ffi(e, EfuF::ZeroAlloc(ai, a_len));
                }
                UOut::Unit
            }
            UOp::BackupSbSetup(mr, mc) => {
                let EfuRO::Tile(ti) = efu_ro(e, EfuBR::TileD) else {
                    unreachable!()
                };
                let tr = ti.tile_row;
                efu_ffi(e, EfuF::BakTxfm(tr, mr, mc));
                let EfuRO::Seq(Some(sp)) = efu_ro(e, EfuBR::Seq) else {
                    fail_bounds("BackupSb: null seq_params")
                };
                UOut::SbCtxInfo(sp.sb_size, num_planes_from_seq(sp))
            }
            UOp::BackupSbFields(mr, mc) => {
                let EfuRO::Cm0(mp, ..) = efu_ro(e, EfuBR::Cm0) else {
                    unreachable!()
                };
                let ai = alloc_mi_idx(mp, mr, mc) as isize;
                let EfuRO::Cp0(_, sf, _) = efu_ro(e, EfuBR::Cp0) else {
                    unreachable!()
                };
                let est = sf.inter_sf.inter_mode_rd_model_estimation == 1;
                let EfuMO::I32(q) = efu_bm(e, EfuBM::Q(ai)) else {
                    unreachable!()
                };
                let r_copy = est.then(|| {
                    let EfuMO::Mdl(r) = efu_bm(e, EfuBM::BakM) else {
                        unreachable!()
                    };
                    *r
                });
                let EfuMO::Bak(d, t, c) = efu_bm(e, EfuBM::Bak) else {
                    unreachable!()
                };
                core::backup_sb_state_fields(d, t, c, r_copy.as_ref(), q);
                UOut::Unit
            }
            UOp::RestoreSbInfo => {
                let EfuRO::Seq(Some(sp)) = efu_ro(e, EfuBR::Seq) else {
                    fail_bounds("RestoreSb: null seq_params")
                };
                UOut::SbCtxInfo(sp.sb_size, num_planes_from_seq(sp))
            }
            UOp::RestoreSbFields(mr, mc) => {
                let EfuRO::Cm0(mp, ..) = efu_ro(e, EfuBR::Cm0) else {
                    unreachable!()
                };
                let ai = alloc_mi_idx(mp, mr, mc) as isize;
                let EfuRO::Cp0(_, sf, _) = efu_ro(e, EfuBR::Cp0) else {
                    unreachable!()
                };
                let est = sf.inter_sf.inter_mode_rd_model_estimation == 1;
                let mut r_tmp = est.then(|| {
                    let EfuMO::MdlM(r) = efu_bm(e, EfuBM::ResM) else {
                        unreachable!()
                    };
                    *r
                });
                let qv = {
                    let EfuMO::Res(s, t, c) = efu_bm(e, EfuBM::Res) else {
                        unreachable!()
                    };
                    core::restore_sb_state_fields(s, t, c, r_tmp.as_mut())
                };
                if let Some(rv) = r_tmp {
                    let EfuMO::MdlM(r) = efu_bm(e, EfuBM::ResM) else {
                        unreachable!()
                    };
                    *r = rv;
                }
                let EfuMO::I32M(q) = efu_bm(e, EfuBM::QM(ai)) else {
                    unreachable!()
                };
                *q = qv;
                UOut::Unit
            }
            UOp::SrcDiffInfo => {
                let EfuRO::Seq(Some(sp)) = efu_ro(e, EfuBR::Seq) else {
                    fail_bounds("SrcDiffInfo: null seq_params")
                };
                UOut::SrcDiffInfo(num_planes_from_seq(sp), sp.subsampling_x, sp.subsampling_y)
            }
            UOp::FreeSlot(k) => {
                efu_ffi(e, EfuF::Free(k));
                UOut::Unit
            }
            UOp::TplInfo(idx, ready) => {
                let EfuRO::Ppi(Some((td, ..))) = efu_ro(e, EfuBR::Ppi) else {
                    fail_bounds("TplInfo: null ppi")
                };
                let (tf_ok, tb, tl) = (
                    !td.tpl_frame.is_null(),
                    td.tpl_bsize_1d,
                    td.tpl_stats_block_mis_log2,
                );
                let in_r = (0..MAX_TPL_FRAME_IDX).contains(&idx);
                let ok = if ready {
                    if in_r && tf_ok {
                        let EfuFO::B(r) = efu_ffi(e, EfuF::TplRdy(idx)) else {
                            unreachable!()
                        };
                        r
                    } else {
                        false
                    }
                } else {
                    if !in_r || !tf_ok {
                        fail_bounds("TplInfo: invalid frame");
                    }
                    let EfuRO::Tf(tf) = efu_ro(e, EfuBR::Tf(idx as usize)) else {
                        unreachable!()
                    };
                    tf.is_valid != 0
                };
                UOut::OptTpl(ok.then(|| {
                    let EfuRO::Tf(tf) = efu_ro(e, EfuBR::Tf(idx as usize)) else {
                        unreachable!()
                    };
                    (tf.stride, tf.base_rdmult, tb, tl)
                }))
            }
            UOp::IsTplEligible(idx) => {
                let EfuRO::Ppi(ppi_opt) = efu_ro(e, EfuBR::Ppi) else {
                    unreachable!()
                };
                if ppi_opt.is_none() || !(0..MAX_STATIC_GF_GROUP_LENGTH).contains(&idx) {
                    fail_bounds("IsTplEligible: invalid");
                }
                let EfuFO::B(b) = efu_ffi(e, EfuF::TplElig(idx as u8)) else {
                    unreachable!()
                };
                UOut::Bool(b)
            }
            UOp::ReadTplSample(idx, pos) => op_tpl_read(e, idx, pos, true),
            UOp::ReadTplBlock(idx, pos) => op_tpl_read(e, idx, pos, false),
            UOp::UpdStatePrep(mr, mc, bs, dry) => op_upd_state_prep(e, mr, mc, bs, dry),
            UOp::UpdStateSegId(mr, mc, bs) => {
                if e.p.td.is_null() || (bs as usize) >= BLOCK_SIZES_ALL as usize {
                    fail_bounds("UpdStateSegId: invalid");
                }
                let EfuRO::Cm0(mp, _, seg) = efu_ro(e, EfuBR::Cm0) else {
                    unreachable!()
                };
                let _ = checked_mi_idx(mp, mr, mc);
                let upd = seg.update_map != 0;
                let EfuMO::Td(td) = efu_bm(e, EfuBM::Td) else {
                    unreachable!()
                };
                if td.mb.e_mbd.mi.is_null() {
                    fail_bounds("UpdStateSegId: null mi");
                }
                let EfuRO::Bool(has_map) = efu_ro(e, if upd { EfuBR::SegE } else { EfuBR::SegL })
                else {
                    unreachable!()
                };
                let sid = if has_map {
                    let EfuFO::U8(v) = efu_ffi(
                        e,
                        if upd {
                            EfuF::SegE(bs, mr, mc)
                        } else {
                            EfuF::SegL(bs, mr, mc)
                        },
                    ) else {
                        unreachable!()
                    };
                    v
                } else {
                    0
                };
                let EfuMO::Mi(ma) = efu_bm(e, EfuBM::Mi) else {
                    unreachable!()
                };
                ma.set_segment_id(sid);
                UOut::Unit
            }
            UOp::UpdStateCyclicRefresh(mr, mc, bs, dry) => {
                if e.p.td.is_null()
                    || e.p.ctx.is_null()
                    || (bs as usize) >= BLOCK_SIZES_ALL as usize
                {
                    fail_bounds("UpdStateCyclicRefresh: invalid");
                }
                let EfuRO::Cm0(mp, ..) = efu_ro(e, EfuBR::Cm0) else {
                    unreachable!()
                };
                let _ = checked_mi_idx(mp, mr, mc);
                let EfuRO::Cr(cr_skip) = efu_ro(e, EfuBR::Cr) else {
                    unreachable!()
                };
                let EfuMO::TdCtxMi(td, ctx, ma) = efu_bm(e, EfuBM::TdCtxMi) else {
                    unreachable!()
                };
                if i32::from(ma.segment_id()) != AM_SEGMENT_ID_INACTIVE {
                    if cr_skip.is_none() {
                        fail_bounds("UpdStateCyclicRefresh: null cyclic_refresh");
                    }
                    let (r, d, sk) = (
                        ctx.rd_stats.rate as i64,
                        ctx.rd_stats.dist,
                        i32::from(td.mb.txfm_search_info.skip_txfm),
                    );
                    efu_ffi(e, EfuF::CycRef((mr, mc, bs, r, d, sk, dry)));
                }
                UOut::Unit
            }
            UOp::UpdStateCflAndSegCosts(mr, mc, bs, dry) => {
                if e.p.td.is_null() || (bs as usize) >= BLOCK_SIZES_ALL as usize {
                    fail_bounds("UpdStateCflAndSegCosts: invalid");
                }
                let EfuRO::Cm0(mp, _, seg) = efu_ro(e, EfuBR::Cm0) else {
                    unreachable!()
                };
                let _ = checked_mi_idx(mp, mr, mc);
                let last_sid = seg.last_active_segid;
                let EfuRO::Cr(cr_skip) = efu_ro(e, EfuBR::Cr) else {
                    unreachable!()
                };
                let EfuMO::Mi(ma) = efu_bm(e, EfuBM::Mi) else {
                    unreachable!()
                };
                let (sid, is_cfl, do_seg) = (
                    ma.segment_id(),
                    ma.uv_mode as i32 == UV_CFL_PRED as i32,
                    dry == 0 && ma.skip_txfm == 0,
                );
                if is_cfl {
                    let EfuFO::U8(cfl_ok) = efu_ffi(e, EfuF::Cfl(false)) else {
                        unreachable!()
                    };
                    if cfl_ok == 0 {
                        let EfuMO::Mi(ma) = efu_bm(e, EfuBM::Mi) else {
                            unreachable!()
                        };
                        ma.uv_mode = UV_DC_PRED as UV_PREDICTION_MODE;
                    }
                }
                if do_seg {
                    let Some(sk4) = cr_skip else {
                        fail_bounds("UpdStateCflAndSegCosts: null cyclic_refresh");
                    };
                    let EfuFO::Sp(sp, cn) = efu_ffi(e, EfuF::SpatialSeg(sk4)) else {
                        unreachable!()
                    };
                    let EfuRO::Bool(has_last) = efu_ro(e, EfuBR::SegL) else {
                        unreachable!()
                    };
                    let ps = if has_last {
                        let EfuFO::U8(v) = efu_ffi(e, EfuF::SegL(bs, mr, mc)) else {
                            unreachable!()
                        };
                        v
                    } else {
                        0
                    };
                    let EfuFO::U8(pc) = efu_ffi(e, EfuF::PredSeg) else {
                        unreachable!()
                    };
                    let EfuMO::Td(td) = efu_bm(e, EfuBM::Td) else {
                        unreachable!()
                    };
                    core::update_state_seg_costs(
                        td,
                        sid,
                        sp,
                        cn as usize,
                        last_sid,
                        ps,
                        pc as usize,
                    );
                }
                UOut::Unit
            }
            UOp::UpdStateZeroMv(mr, bw, bh, is_inter) => {
                if e.p.td.is_null() || e.p.ctx.is_null() {
                    fail_bounds("UpdStateZeroMv: null");
                }
                let EfuRO::Cm0(mp, ..) = efu_ro(e, EfuBR::Cm0) else {
                    unreachable!()
                };
                let mi_rows = mp.mi_rows;
                let EfuRO::CMv(rf0, mv) = efu_ro(e, EfuBR::CtxMv) else {
                    unreachable!()
                };
                if core::should_accumulate_zeromv(is_inter, rf0, mv.row, mv.col) {
                    let EfuMO::Td(td) = efu_bm(e, EfuBM::Td) else {
                        unreachable!()
                    };
                    td.mb.cnt_zeromv += core::compute_zeromv_increment(mi_rows, mr, bw, bh);
                }
                UOut::Unit
            }
            UOp::UpdStateMiGridAndQuant(bw, bh, do_q) => {
                if e.p.td.is_null() || bw < 0 || bh < 0 {
                    fail_bounds("UpdStateMiGridAndQuant: invalid");
                }
                let EfuRO::Cm0(mp, ..) = efu_ro(e, EfuBR::Cm0) else {
                    unreachable!()
                };
                let (mis, gsz, base) = (mp.mi_stride, mp.mi_grid_size, mp.mi_grid_base);
                let EfuMO::Td(td) = efu_bm(e, EfuBM::Td) else {
                    unreachable!()
                };
                let (mi_ptr, mb_r, mb_b) = (
                    td.mb.e_mbd.mi,
                    td.mb.e_mbd.mb_to_right_edge,
                    td.mb.e_mbd.mb_to_bottom_edge,
                );
                if mi_ptr.is_null() || base.is_null() || mis < 0 {
                    fail_bounds("UpdStateMiGridAndQuant: null grid");
                }
                let (cols, rows) = (
                    core::clamp_mi_extent(mb_r, bw),
                    core::clamp_mi_extent(mb_b, bh),
                );
                if rows > 0 && cols > 0 {
                    let EfuRO::Off(bo) = efu_ro(e, EfuBR::MiOff) else {
                        unreachable!()
                    };
                    let end = (bo as i128) + (rows as i128 - 1) * (mis as i128) + (cols as i128);
                    if bo < 0 || end > gsz as i128 {
                        fail_bounds("UpdStateMiGridAndQuant: grid OOB");
                    }
                    let (mis_u, cols_u, rows_u) = (mis as usize, cols as usize, rows as usize);
                    for y in 0..rows_u {
                        efu_bm(e, EfuBM::FillMiRow(bo + (y * mis_u) as isize, cols_u));
                    }
                }
                if do_q {
                    let EfuMO::Mi(ma) = efu_bm(e, EfuBM::Mi) else {
                        unreachable!()
                    };
                    let sid = i32::from(ma.segment_id());
                    efu_ffi(e, EfuF::Quant(sid));
                }
                UOut::Unit
            }
            UOp::UpdStateInterpCounts => {
                if e.p.td.is_null() {
                    fail_bounds("UpdStateInterpCounts: null td");
                }
                let EfuMO::Td(td) = efu_bm(e, EfuBM::Td) else {
                    unreachable!()
                };
                if td.counts.is_null() || td.mb.e_mbd.mi.is_null() {
                    fail_bounds("UpdStateInterpCounts: null");
                }
                let (EfuFO::I(c0), EfuFO::I(c1)) = (
                    efu_ffi(e, EfuF::InterpCtx(0)),
                    efu_ffi(e, EfuF::InterpCtx(1)),
                ) else {
                    unreachable!()
                };
                let EfuMO::TdCounts(cnts, ma) = efu_bm(e, EfuBM::TdCounts) else {
                    unreachable!()
                };
                let flt = ma.interp_filters;
                core::update_filter_type_count_step(
                    cnts,
                    c0 as usize,
                    av1_extract_interp_filter(flt, 0),
                );
                core::update_filter_type_count_step(
                    cnts,
                    c1 as usize,
                    av1_extract_interp_filter(flt, 1),
                );
                UOut::Unit
            }
            UOp::UpdStateCopyMvs(mr, mc, bw, bh) => {
                if e.p.ctx.is_null() || bw < 0 || bh < 0 {
                    fail_bounds("UpdStateCopyMvs: invalid");
                }
                let EfuRO::Cm0(mp, ..) = efu_ro(e, EfuBR::Cm0) else {
                    unreachable!()
                };
                let _ = checked_mi_idx(mp, mr, mc);
                let (w, h) = (bw.min(mp.mi_cols - mc), bh.min(mp.mi_rows - mr));
                efu_ffi(e, EfuF::CopyMvs(mr, mc, w, h));
                UOut::Unit
            }
            UOp::AdaptiveRdmult(beta) => {
                let EfuFO::I(v) = efu_ffi(e, EfuF::AdaptRd(beta)) else {
                    unreachable!()
                };
                UOut::I32(v)
            }
            UOp::ReadInactiveZone(frm, is_v) => {
                let EfuRO::TpSlice(sl) = efu_ro(e, EfuBR::TpSlice) else {
                    unreachable!()
                };
                UOut::OptF64(
                    sl.and_then(|s| usize::try_from(frm).ok().and_then(|i| s.get(i)))
                        .map(|s| {
                            if is_v {
                                s.inactive_zone_cols
                            } else {
                                s.inactive_zone_rows
                            }
                        }),
                )
            }
            UOp::ReadTwoPassCodedErr(frm) => {
                let EfuRO::TpSlice(sl) = efu_ro(e, EfuBR::TpSlice) else {
                    unreachable!()
                };
                UOut::OptF64(
                    sl.and_then(|s| usize::try_from(frm).ok().and_then(|i| s.get(i)))
                        .map(|s| s.coded_error),
                )
            }
            UOp::SetRbAndGetDeltaQOffset(rb, bd, bq, beta) => {
                let EfuMO::Td(td) = efu_bm(e, EfuBM::Td) else {
                    unreachable!()
                };
                td.mb.rb = rb;
                let EfuFO::I(v) = efu_ffi(e, EfuF::DqOff(bd, bq, beta)) else {
                    unreachable!()
                };
                UOut::I32(v)
            }
            UOp::SrcPrep => {
                let Some(src) = plane_dim(e, false, 0) else {
                    fail_bounds("SrcPrep: null source")
                };
                let Some(lsrc) = plane_dim(e, true, 0) else {
                    fail_bounds("SrcPrep: null last_source")
                };
                let EfuRO::Bool(hbd) = efu_ro(e, EfuBR::Hbd) else {
                    unreachable!()
                };
                let EfuRO::Tile(ti) = efu_ro(e, EfuBR::TileD) else {
                    unreachable!()
                };
                let (rs, cs) = (ti.mi_row_start, ti.mi_col_start);
                let EfuMO::X(x) = efu_bm(e, EfuBM::X) else {
                    unreachable!()
                };
                UOut::SrcPrep(
                    lsrc.w == src.w && lsrc.h == src.h,
                    hbd,
                    rs,
                    cs,
                    src.sx,
                    src.sy,
                    x.content_state_sb,
                    x.sb_force_fixed_part,
                )
            }
            UOp::SrcVf(bs, mr, mc) => op_src_rect(e, 0, 0, bs, mr, mc, 0),
            UOp::SrcMotionSad(bs, mr, mc, idx) => op_src_rect(e, 1, 0, bs, mr, mc, idx),
            UOp::SrcBlendPlane(pl, bs, mr, mc) => op_src_rect(e, 2, pl, bs, mr, mc, 0),
            UOp::SrcNeighbors(mr, mc, ha, hl) => {
                let EfuRO::Cm0(mp, ..) = efu_ro(e, EfuBR::Cm0) else {
                    unreachable!()
                };
                let gidx = checked_mi_idx(mp, mr, mc);
                let (mis, gsz, ok) = (
                    mp.mi_stride as i64,
                    mp.mi_grid_size as i64,
                    !mp.mi_grid_base.is_null(),
                );
                if !ok || gidx >= gsz || (ha && gidx < mis) || (hl && gidx < 1) {
                    fail_bounds("SrcNeighbors: OOB");
                }
                let read_cell = |off: isize| {
                    let EfuRO::MiC(opt) = efu_ro(e, EfuBR::MiC(off)) else {
                        unreachable!()
                    };
                    let m = opt.expect("mi");
                    let EfuRO::Mv(mv) = efu_ro(e, EfuBR::Mv(m.mv[0])) else {
                        unreachable!()
                    };
                    (m.mode, mv)
                };
                let a = ha.then(|| read_cell((gidx - mis) as isize));
                let l = hl.then(|| read_cell((gidx - 1) as isize));
                UOut::Neighbors(a, l)
            }
            UOp::WriteSrcState(cs, fp) => {
                let EfuMO::X(x) = efu_bm(e, EfuBM::X) else {
                    unreachable!()
                };
                (x.content_state_sb, x.sb_force_fixed_part) = (cs, fp);
                UOut::Unit
            }
            UOp::ApplyCostUpdates(co, mo, mv, dv) => {
                let EfuRO::Seq(Some(sp)) = efu_ro(e, EfuBR::Seq) else {
                    fail_bounds("ApplyCosts: null seq_params")
                };
                let EfuRO::Cm1(feat, ..) = efu_ro(e, EfuBR::Cm1) else {
                    unreachable!()
                };
                let (np, fi, hp) = (
                    num_planes_from_seq(sp),
                    i32::from(feat.cur_frame_force_integer_mv),
                    i32::from(feat.allow_high_precision_mv),
                );
                if co {
                    efu_ffi(e, EfuF::FillCo(np));
                }
                if mo {
                    efu_ffi(e, EfuF::FillMo);
                }
                if mv {
                    efu_ffi(e, EfuF::FillMv(fi, hp));
                }
                if dv {
                    efu_ffi(e, EfuF::FillDv);
                }
                UOut::Unit
            }
            UOp::ErrorSetjmp => {
                let EfuRO::Bool(b) = efu_ro(e, EfuBR::Setjmp) else {
                    unreachable!()
                };
                UOut::Bool(b)
            }
            UOp::AllocSlot(kind) => {
                #[cfg(debug_assertions)]
                if let MbAllocKind::SrcDiff(pl) = kind {
                    let EfuMO::X(x) = efu_bm(e, EfuBM::X) else {
                        unreachable!()
                    };
                    crate::platform::c_assert!(
                        x.plane[pl].src_diff.is_null(),
                        c"!mb->plane[plane].src_diff",
                        c"upstream/aom/av1/encoder/encodeframe_utils.c",
                        1705,
                        c"av1_alloc_src_diff_buf"
                    );
                }
                let EfuFO::B(ok) = efu_ffi(e, EfuF::Alloc(kind)) else {
                    unreachable!()
                };
                UOut::Bool(ok)
            }
            UOp::MemError(s) => {
                let msg = if cfg!(debug_assertions) {
                    s.msg_dbg
                        .to_string_lossy()
                        .replace("%s", &s.file.to_string_lossy())
                        .replace("%d", &s.line.to_string())
                        .into_bytes()
                } else {
                    s.msg.to_bytes().to_vec()
                };
                efu_ffi(e, EfuF::MemErr(&msg));
                UOut::Unit
            }
        }
    }
}

use env::{p_cm, p_cpi, p_ctd, p_cx, p_x, UtilsEnv as E};

// SAFETY: `cpi`, `(*cpi).ppi`, `(*cpi).common.seq_params`, and `x` must point
// to valid initialized structs with `(*cpi).gf_frame_index` in bounds of `gf_group`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_rdmult(
    c: *const AV1_COMP,
    x: *const MACROBLOCK,
    s: i32,
) -> i32 {
    core::set_rdmult_entry(&mut E::new(p_cx(c, x.cast_mut())), s)
}

// SAFETY: `cpi`, `(*cpi).ssim_rdmult_scaling_factors`, `errorperbit`, and
// `rdmult` must be valid for the block's SSIM scaling grid.
pub unsafe extern "C-unwind" fn av1_set_ssim_rdmult(
    c: *const AV1_COMP,
    ep: *mut i32,
    bs: BLOCK_SIZE,
    r: i32,
    col: i32,
    rd: *mut i32,
) {
    core::set_ssim_rdmult_entry(&mut E::new(p_cpi(c)), &mut *ep, bs, r, col, &mut *rd);
}

// SAFETY: `cpi`, `(*cpi).ppi`, `x`, and active TPL stats buffers (when ready)
// must point to valid initialized data.
pub unsafe extern "C-unwind" fn av1_get_cb_rdmult(
    c: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bs: BLOCK_SIZE,
    r: i32,
    col: i32,
) -> i32 {
    core::get_cb_rdmult(&mut E::new(p_cx(c, x)), bs, r, col)
}

// SAFETY: `cpi`, `td`, `(*td).mb.e_mbd.mi`, `ctx` (or handled error jump when
// null), and all mode-info/plane buffers referenced by `td`/`ctx` must be valid.
pub unsafe extern "C-unwind" fn av1_update_state(
    c: *const AV1_COMP,
    td: *mut ThreadData,
    ctx: *const PICK_MODE_CONTEXT,
    r: i32,
    col: i32,
    bs: BLOCK_SIZE,
    dry: RUN_TYPE,
) {
    core::update_state(&mut E::new(p_ctd(c, td).with_ctx(ctx)), r, col, bs, dry);
}

// SAFETY: `fc` must point to a valid, initialized `FRAME_CONTEXT`.
pub unsafe extern "C-unwind" fn av1_update_inter_mode_stats(
    fc: *mut FRAME_CONTEXT,
    _: *mut FRAME_COUNTS,
    m: PREDICTION_MODE,
    mc: i16,
) {
    let u = |c: &mut _, s, n| crate::aom_dsp::prob::update_cdf_slice(c, s, n as usize);
    core::update_inter_mode_stats(&mut *fc, m, mc, u);
}

// SAFETY: `cm`, `xd`, `(*xd).tile_ctx`, and `mbmi` must point to valid
// initialized structs; `above_mi` and `left_mi` may be null if absent.
pub unsafe extern "C-unwind" fn av1_sum_intra_stats(
    cm: *const AV1_COMMON,
    _: *mut FRAME_COUNTS,
    xd: *mut MACROBLOCKD,
    m: *const MB_MODE_INFO,
    a: *const MB_MODE_INFO,
    l: *const MB_MODE_INFO,
    io: i32,
) {
    core::sum_intra_stats_entry(&mut E::new(env::p_intra(cm, xd, m, a, l)), io != 0);
}

// SAFETY: `x` and `ctx` must be valid, with all context buffers in `(*x).e_mbd`
// and `ctx` covering the `bsize` region at `(mi_row, mi_col)` for `num_planes`.
pub unsafe extern "C-unwind" fn av1_restore_context(
    x: *mut MACROBLOCK,
    ctx: *const RD_SEARCH_MACROBLOCK_CONTEXT,
    r: i32,
    c: i32,
    bs: BLOCK_SIZE,
    np: i32,
) {
    core::restore_context_entry(&mut E::new(env::p_rd_r(x, ctx).with_tx(bs)), r, c, bs, np);
}

// SAFETY: `x` and `ctx` must be valid, with all context buffers in `(*x).e_mbd`
// and `ctx` covering the `bsize` region at `(mi_row, mi_col)` for `num_planes`.
pub unsafe extern "C-unwind" fn av1_save_context(
    x: *const MACROBLOCK,
    ctx: *mut RD_SEARCH_MACROBLOCK_CONTEXT,
    r: i32,
    c: i32,
    bs: BLOCK_SIZE,
    np: i32,
) {
    core::save_context_entry(&mut E::new(env::p_rd_w(x, ctx).with_tx(bs)), r, c, bs, np);
}

// SAFETY: `cpi`, `tile`, `mib`, and `(*cpi).common.mi_params` (`mi_alloc`)
// must be valid for the superblock at `(mi_row, mi_col)`.
pub unsafe extern "C-unwind" fn av1_set_fixed_partitioning(
    c: *mut AV1_COMP,
    t: *const TileInfo,
    m: *mut *mut MB_MODE_INFO,
    r: i32,
    col: i32,
    bs: BLOCK_SIZE,
) {
    core::set_fixed_partitioning_entry(&mut E::new(env::p_fpart(c, t, m)), r, col, bs);
}

// SAFETY: `cm` and its `mi_params` grid must be valid for `(mi_row, mi_col)`.
pub unsafe extern "C-unwind" fn av1_is_leaf_split_partition(
    cm: *mut AV1_COMMON,
    r: i32,
    c: i32,
    bs: BLOCK_SIZE,
) -> i32 {
    core::is_leaf_split_partition_entry(&mut E::new(p_cm(cm)), r, c, bs)
}

// SAFETY: `cpi`, `(*cpi).ppi`, and active TPL stats buffers (when ready) must
// point to valid initialized data.
pub unsafe extern "C-unwind" fn av1_get_rdmult_delta(
    c: *mut AV1_COMP,
    bs: BLOCK_SIZE,
    r: i32,
    col: i32,
    rd: i32,
) -> i32 {
    core::get_rdmult_delta(&mut E::new(p_cpi(c)), bs, r, col, rd)
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid initialized pointers.
pub unsafe extern "C-unwind" fn av1_active_h_edge(c: *const AV1_COMP, r: i32, s: i32) -> i32 {
    core::active_edge(&mut E::new(p_cpi(c)), r, s, false)
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid initialized pointers.
pub unsafe extern "C-unwind" fn av1_active_v_edge(c: *const AV1_COMP, col: i32, s: i32) -> i32 {
    core::active_edge(&mut E::new(p_cpi(c)), col, s, true)
}

// SAFETY: `cpi`, `(*cpi).ppi`, `sb_enc`, and active TPL stats buffers (when
// ready) must be valid initialized pointers.
pub unsafe extern "C-unwind" fn av1_get_tpl_stats_sb(
    c: *mut AV1_COMP,
    bs: BLOCK_SIZE,
    r: i32,
    col: i32,
    sb: *mut SuperBlockEnc,
) {
    core::get_tpl_stats_sb(&mut E::new(p_cpi(c)), bs, r, col, &mut *sb);
}

// SAFETY: `cpi`, `(*cpi).ppi`, `td`, and active TPL stats buffers must be valid;
// `delta_dist` may be null or a valid writable pointer.
pub unsafe extern "C-unwind" fn av1_get_q_for_deltaq_objective(
    c: *mut AV1_COMP,
    td: *mut ThreadData,
    dd: *mut i64,
    bs: BLOCK_SIZE,
    r: i32,
    col: i32,
) -> i32 {
    core::get_q_for_deltaq_objective(&mut E::new(p_ctd(c, td)), dd.as_mut(), bs, r, col)
}

// SAFETY: `cpi` and `(*cpi).common.seq_params` must be valid initialized pointers.
pub unsafe extern "C-unwind" fn av1_get_q_for_hdr(
    c: *mut AV1_COMP,
    _: *mut MACROBLOCK,
    _: BLOCK_SIZE,
    _: i32,
    _: i32,
) -> i32 {
    core::assert_hdr_10bit((*(*c).common.seq_params).bit_depth);
    (*c).common.quant_params.base_qindex
}

fn reset_sm_node(
    n: &mut SIMPLE_MOTION_DATA_TREE,
    bs: BLOCK_SIZE,
    mut rec: impl FnMut(*mut SIMPLE_MOTION_DATA_TREE, BLOCK_SIZE),
) {
    n.partitioning = PARTITION_NONE as PARTITION_TYPE;
    if bs as i32 >= BLOCK_8X8 as i32 {
        let s = get_partition_subsize(bs, PARTITION_SPLIT as PARTITION_TYPE);
        for c in n.split {
            rec(c, s);
        }
    }
}

// SAFETY: `sms_tree` may be null or a valid `SIMPLE_MOTION_DATA_TREE` node
// whose `split` children are null or valid nodes down to `BLOCK_4X4`.
pub unsafe extern "C-unwind" fn av1_reset_simple_motion_tree_partition(
    t: *mut SIMPLE_MOTION_DATA_TREE,
    bs: BLOCK_SIZE,
) {
    if let Some(n) = t.as_mut() {
        reset_sm_node(n, bs, |c, s| av1_reset_simple_motion_tree_partition(c, s));
    }
}

// SAFETY: `x` must point to a valid `MACROBLOCK` with initialized
// `picked_ref_frames_mask`.
pub unsafe extern "C-unwind" fn av1_update_picked_ref_frames_mask(
    x: *mut MACROBLOCK,
    rt: i32,
    bs: BLOCK_SIZE,
    ms: i32,
    r: i32,
    c: i32,
) {
    core::update_picked_ref_frames_mask(&mut (*x).picked_ref_frames_mask, rt, bs, ms, r, c);
}

// SAFETY: `ctx_left` and `ctx_tr` must point to valid, initialized
// `FRAME_CONTEXT` structs (`ctx_left` writable, `ctx_tr` readable).
pub unsafe extern "C-unwind" fn av1_avg_cdf_symbols(
    l: *mut FRAME_CONTEXT,
    r: *mut FRAME_CONTEXT,
    wl: i32,
    wr: i32,
) {
    if l != r {
        core::avg_cdf_symbols(&mut *l, &*r, wl, wr);
    }
}

// SAFETY: `cpi`, `(*cpi).source`, `(*cpi).last_source`, `x`, and `tile_data`
// must be valid for the superblock at `(mi_row, mi_col)`; `source` and
// `last_source` must not alias when RTC temporal filtering blends pixels.
pub unsafe extern "C-unwind" fn av1_source_content_sb(
    c: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    t: *mut TileDataEnc,
    r: i32,
    col: i32,
) {
    core::source_content_sb(&mut E::new(p_cx(c, x).with_tile(t)), r, col);
}

// SAFETY: `mi_params` and its `mi_grid_base`, `tx_type_map`, and `mi_alloc`
// arrays must be valid and writable for the superblock at `(mi_row, mi_col)`.
pub unsafe extern "C-unwind" fn av1_reset_mbmi(
    mp: *mut CommonModeInfoParams,
    sb: BLOCK_SIZE,
    r: i32,
    c: i32,
) {
    core::reset_mbmi_entry(&mut E::new(env::p_rmbmi(mp)), sb, r, c);
}

// SAFETY: `sb_fp_stats`, `cpi`, `td`, and `tile_data` must point to valid
// initialized encoder state for the superblock at `(mi_row, mi_col)`.
pub unsafe extern "C-unwind" fn av1_backup_sb_state(
    s: *mut SB_FIRST_PASS_STATS,
    c: *const AV1_COMP,
    td: *mut ThreadData,
    t: *const TileDataEnc,
    r: i32,
    col: i32,
) {
    core::backup_sb_state_entry(&mut E::new(env::p_bak(c, td, s, t)), r, col);
}

// SAFETY: `sb_fp_stats`, `cpi`, `td`, and `tile_data` must point to valid
// initialized encoder state for the superblock at `(mi_row, mi_col)`, with
// `sb_fp_stats` filled by `av1_backup_sb_state` for that superblock.
pub unsafe extern "C-unwind" fn av1_restore_sb_state(
    s: *const SB_FIRST_PASS_STATS,
    c: *mut AV1_COMP,
    td: *mut ThreadData,
    t: *mut TileDataEnc,
    r: i32,
    col: i32,
) {
    let sb = (*(*c).common.seq_params).sb_size;
    let p = env::p_res(c, td, s, t).with_tx(sb);
    core::restore_sb_state_entry(&mut E::new(p), r, col);
}

// SAFETY: `cpi`, `td`, `(*td).mb.e_mbd.tile_ctx`, and `tile_info` must point
// to valid initialized encoder state.
pub unsafe extern "C-unwind" fn av1_set_cost_upd_freq(
    c: *mut AV1_COMP,
    td: *mut ThreadData,
    t: *const TileInfo,
    r: i32,
    col: i32,
) {
    core::set_cost_upd_freq(&mut E::new(p_ctd(c, td)), &*t, r, col);
}

// SAFETY: `mb` must point to a valid `macroblock` whose `plane[0..num_planes].src_diff`
// pointers were allocated by `aom_memalign` or are null.
pub unsafe extern "C-unwind" fn av1_dealloc_src_diff_buf(mb: *mut macroblock, np: i32) {
    core::dealloc_src_diff_buf_entry(&mut E::new(p_x(mb.cast())), np);
}

// SAFETY: `cm`, `(*cm).seq_params`, `(*cm).error` (with active setjmp), and
// `mb` must be valid initialized pointers.
pub unsafe extern "C-unwind" fn av1_alloc_src_diff_buf(cm: *const AV1Common, mb: *mut macroblock) {
    core::alloc_src_diff_buf_entry(&mut E::new(p_cm(cm.cast()).with_x(mb.cast())));
}

// SAFETY: `cpi`, `(*cpi).common.error` (with active setjmp), `(*cpi).common.seq_params`,
// and `mb` must be valid initialized pointers.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_alloc_mb_data(c: *const AV1_COMP, mb: *mut macroblock) {
    core::alloc_mb_data(&mut E::new(p_cx(c, mb.cast())));
}

// SAFETY: `blk_params` must point to an initialized `PartitionBlkParams`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_blk_has_rows_and_cols(
    b: *const PartitionBlkParams,
) -> bool {
    core::blk_has_rows_and_cols((*b).has_rows, (*b).has_cols)
}

// SAFETY: `mb` must point to a valid `macroblock` whose sub-buffers were
// allocated by `av1_alloc_mb_data` (or are null).
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_dealloc_mb_data(mb: *mut macroblock, np: i32) {
    core::dealloc_mb_data_entry(&mut E::new(p_x(mb.cast())), np);
}

// SAFETY: `blk_params` and `mi_params` must point to valid initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_is_whole_blk_in_frame(
    b: *const PartitionBlkParams,
    mp: *const CommonModeInfoParams,
) -> bool {
    core::is_whole_blk_in_frame_ref(&*b, &*mp)
}

// SAFETY: `cpi`, `ref_frame_flags`, and `ref_display_order_hint` (at least
// `INTER_REFS_PER_FRAME` readable entries) must be valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn enforce_max_ref_frames(
    c: *mut AV1_COMP,
    rf: *mut i32,
    h: *const u32,
    i: u32,
) {
    let h = &*(h as *const [u32; INTER_REFS_PER_FRAME as usize]);
    core::enforce_max_ref_frames_entry(&mut E::new(p_cpi(c)), &mut *rf, h, i);
}

#[cfg(test)]
mod tests {
    use super::core::*;
    use crate::av1::encoder::types::*;
    use crate::types::*;

    #[test]
    fn partition_size_edges_and_ref_frame_enforcement() {
        let (mut bh, mut bw) = (0, 0);
        assert_eq!(
            find_partition_size(BLOCK_64X64, 8, 8, &mut bh, &mut bw),
            BLOCK_32X32
        );
        assert_eq!((bh, bw), (8, 8));
        assert_eq!(
            find_partition_size(BLOCK_64X64, 0, 8, &mut bh, &mut bw),
            BLOCK_8X8
        );

        assert_eq!(is_active_edge(64, Some(2.0), 8, 4), 1);
        assert_eq!(is_active_edge(64, Some(2.0), 16, 4), 0);

        let mut flags = (AOM_LAST_FLAG
            | AOM_LAST2_FLAG
            | AOM_LAST3_FLAG
            | AOM_GOLD_FLAG
            | AOM_BWD_FLAG
            | AOM_ALT2_FLAG
            | AOM_ALT_FLAG) as i32;
        enforce_max_ref_frames(&mut flags, 4);
        assert_eq!(flags & AOM_LAST3_FLAG as i32, 0);
        assert_eq!(flags & AOM_LAST2_FLAG as i32, 0);
        assert_eq!(flags & AOM_ALT2_FLAG as i32, 0);
        assert_ne!(flags & AOM_GOLD_FLAG as i32, 0);
    }

    #[test]
    fn avg_cdf_symbols_weights_and_bounds() {
        // SAFETY: zeroed `FRAME_CONTEXT` is valid (all integer/array fields).
        let mut left: FRAME_CONTEXT = unsafe { ::core::mem::zeroed() };
        let mut tr: FRAME_CONTEXT = unsafe { ::core::mem::zeroed() };
        left.txb_skip_cdf[0][0] = [1000, 2000, 0];
        tr.txb_skip_cdf[0][0] = [3000, 4000, 0];
        left.partition_cdf[0][0] = 10000;
        tr.partition_cdf[0][0] = 20000;
        left.nmvc.joints_cdf = [4000, 8000, 12000, 16000, 0];
        tr.nmvc.joints_cdf = [6000, 10000, 14000, 18000, 0];

        avg_cdf_symbols(&mut left, &tr, 1, 3);
        assert_eq!(left.txb_skip_cdf[0][0], [2500, 3500, 0]);
        assert_eq!(left.partition_cdf[0][0], 17500);
        assert_eq!(left.nmvc.joints_cdf, [5500, 9500, 13500, 17500, 0]);

        // Verify the raw-pointer shim handles aliasing (same pointer) cleanly.
        let before = left.txb_skip_cdf[0][0];
        // SAFETY: `left` is valid and initialized.
        unsafe {
            super::av1_avg_cdf_symbols(&raw mut left, &raw mut left, 3, 1);
        }
        assert_eq!(left.txb_skip_cdf[0][0], before);
    }

    #[test]
    fn source_content_and_cost_update_plan() {
        let upd = classify_source_content_sb(0, 0, false, 0, 0);
        assert!(upd.early_return_zero_sad);
        assert_eq!(upd.source_sad_nonrd, Some(kZeroSad));

        let upd = classify_source_content_sb(2_000_000, 1_900_000, false, 0, 0);
        assert!(!upd.early_return_zero_sad);
        assert_eq!(upd.source_sad_nonrd, Some(kHighSad));
        assert!(upd.clear_force_fixed_part);

        let mut src = [10_u8, 20, 30, 40];
        let last = [20_u8, 40, 60, 80];
        blend_row_avg_u8(&mut src, &last);
        assert_eq!(src, [15, 30, 45, 60]);

        let plan = plan_cost_updates(
            false,
            16,
            4,
            0,
            64,
            0,
            0,
            0,
            INTERNAL_COST_UPD_SB,
            INTERNAL_COST_UPD_SBROW,
            INTERNAL_COST_UPD_SBROW_SET,
            INTERNAL_COST_UPD_OFF,
            false,
            true,
            false,
        );
        assert!(plan.coeff);
        assert!(plan.mode);
        assert!(plan.mv);
        assert!(!plan.dv);
    }

    #[test]
    fn picked_ref_mask_and_cfl_indices() {
        let mut mask = [0_i32; 1024];
        update_picked_ref_frames_mask(&mut mask, 2, BLOCK_16X16, 16, 4, 8);
        assert_eq!(mask[4 * 32 + 8], 1 << 2);
        assert_eq!(mask[7 * 32 + 11], 1 << 2);
        assert_eq!(mask[3 * 32 + 8], 0);

        assert_eq!(cfl_u_cdf_index(0), None); // (0+1)*11>>5 == 0 == CFL_SIGN_ZERO
        assert_eq!(cfl_v_cdf_index(0), Some(0));
    }

    unsafe fn box_zeroed<T>() -> Box<T> {
        let layout = std::alloc::Layout::new::<T>();
        let p = std::alloc::alloc_zeroed(layout).cast::<T>();
        assert!(!p.is_null());
        Box::from_raw(p)
    }

    #[test]
    #[should_panic(expected = "plane rectangle out of bounds")]
    fn src_vf_rejects_wrapping_mi_row() {
        // B5 Rule A Miri regression: `mr = 0x3FFF_FFF0` wraps `mr << 2` in i32
        // to `-64`; checked unsigned arithmetic must reject it cleanly.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut ppi: Box<AV1_PRIMARY> = box_zeroed();
            let mut src: Box<YV12_BUFFER_CONFIG> = box_zeroed();
            let mut lsrc: Box<YV12_BUFFER_CONFIG> = box_zeroed();
            let mut buf = [0_u8; 64 * 64];
            src.c2rust_unnamed.c2rust_unnamed.y_width = 64;
            src.c2rust_unnamed_0.c2rust_unnamed.y_height = 64;
            src.c2rust_unnamed_3.c2rust_unnamed.y_stride = 64;
            src.c2rust_unnamed_4.c2rust_unnamed.y_buffer = buf.as_mut_ptr();
            lsrc.c2rust_unnamed.c2rust_unnamed.y_width = 64;
            lsrc.c2rust_unnamed_0.c2rust_unnamed.y_height = 64;
            lsrc.c2rust_unnamed_3.c2rust_unnamed.y_stride = 64;
            lsrc.c2rust_unnamed_4.c2rust_unnamed.y_buffer = buf.as_mut_ptr();

            let mut cpi: Box<AV1_COMP> = box_zeroed();
            cpi.ppi = &raw mut *ppi;
            cpi.source = &raw mut *src;
            cpi.last_source = &raw mut *lsrc;

            let mut env = super::env::UtilsEnv::new(super::env::p_cpi(&raw mut *cpi));
            env.op(super::env::UOp::SrcVf(BLOCK_16X16, 0x3FFF_FFF0, 0));
        }
    }

    #[test]
    #[should_panic(expected = "mi coordinates out of bounds")]
    fn upd_state_cyclic_refresh_rejects_negative_mi_row() {
        // B5 Rule A Miri regression: negative `mr` must panic before reaching
        // `av1_cyclic_refresh_update_segment`.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut cpi: Box<AV1_COMP> = box_zeroed();
            cpi.common.mi_params.mi_rows = 16;
            cpi.common.mi_params.mi_cols = 16;
            let mut td: Box<ThreadData> = box_zeroed();
            let mut mi_val: MB_MODE_INFO = ::core::mem::zeroed();
            let mut mi_ptr: *mut MB_MODE_INFO = &raw mut mi_val;
            td.mb.e_mbd.mi = &raw mut mi_ptr;
            let ctx: Box<PICK_MODE_CONTEXT> = box_zeroed();

            let mut env = super::env::UtilsEnv::new(
                super::env::p_ctd(&raw mut *cpi, &raw mut *td).with_ctx(&raw const *ctx),
            );
            env.op(super::env::UOp::UpdStateCyclicRefresh(
                -5,
                0,
                BLOCK_16X16,
                0,
            ));
        }
    }

    #[test]
    #[should_panic(expected = "mi coordinates out of bounds")]
    fn upd_state_cfl_and_seg_costs_rejects_negative_mi_row() {
        // B5 Rule A Miri regression: negative `mr` must panic before calling
        // `get_segment_id`.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut cpi: Box<AV1_COMP> = box_zeroed();
            cpi.common.mi_params.mi_rows = 16;
            cpi.common.mi_params.mi_cols = 16;
            let mut td: Box<ThreadData> = box_zeroed();
            let mut mi_val: MB_MODE_INFO = ::core::mem::zeroed();
            let mut mi_ptr: *mut MB_MODE_INFO = &raw mut mi_val;
            td.mb.e_mbd.mi = &raw mut mi_ptr;

            let mut env = super::env::UtilsEnv::new(super::env::p_ctd(&raw mut *cpi, &raw mut *td));
            env.op(super::env::UOp::UpdStateCflAndSegCosts(
                -5,
                0,
                BLOCK_16X16,
                0,
            ));
        }
    }

    #[test]
    fn tpl_info_out_of_range_gf_index_returns_none() {
        // C-parity regression: `TplInfo(100, true)` and `av1_get_tpl_stats_sb`
        // with `enable_tpl_model = true`, `INTER_FRAME`, `tpl_data.ready = 1`,
        // and `gf_frame_index = 100 >= MAX_TPL_FRAME_IDX` must actually reach
        // `TplInfo` and return not-ready (`OptTpl(None)`) without panicking.
        // SAFETY: All structs are zero-initialized and live for the test.
        unsafe {
            let mut seq: SequenceHeader = ::core::mem::zeroed();
            let mut ppi: Box<AV1_PRIMARY> = box_zeroed();
            ppi.tpl_data.ready = 1;
            ppi.gf_group.size = 101;
            ppi.gf_group.update_type[100] = LF_UPDATE as u8;

            let mut cpi: Box<AV1_COMP> = box_zeroed();
            cpi.ppi = &raw mut *ppi;
            cpi.common.seq_params = &raw mut seq;
            cpi.common.current_frame.frame_type = INTER_FRAME as u8;
            cpi.oxcf.algo_cfg.enable_tpl_model = true;
            cpi.gf_frame_index = 100;

            let mut env = super::env::UtilsEnv::new(super::env::p_cpi(&raw mut *cpi));
            assert!(matches!(
                env.op(super::env::UOp::TplInfo(100, true)),
                super::env::UOut::OptTpl(None)
            ));

            let mut sb_enc: SuperBlockEnc = ::core::mem::zeroed();
            sb_enc.tpl_data_count = 7;
            super::av1_get_tpl_stats_sb(&raw mut *cpi, BLOCK_64X64, 0, 0, &raw mut sb_enc);
            assert_eq!(sb_enc.tpl_data_count, 0);
        }
    }

    #[test]
    #[should_panic(expected = "IsTplEligible: invalid")]
    fn is_tpl_eligible_panics_on_null_ppi() {
        // B5 Rule A Miri regression: `IsTplEligible` must panic cleanly when
        // `cpi.ppi` is null.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut cpi: Box<AV1_COMP> = box_zeroed();
            let mut env = super::env::UtilsEnv::new(super::env::p_cpi(&raw mut *cpi));
            env.op(super::env::UOp::IsTplEligible(0));
        }
    }

    #[test]
    #[should_panic(expected = "ReadTpl: pos out of bounds")]
    fn read_tpl_sample_rejects_overflow_pos() {
        // Rule A Miri probe: `i32::MAX` or negative `pos` must panic before indexing.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut ppi: Box<AV1_PRIMARY> = box_zeroed();
            let mut tf: TplDepFrame = ::core::mem::zeroed();
            let mut stats: TplDepStats = ::core::mem::zeroed();
            tf.width = 2;
            tf.height = 2;
            tf.tpl_stats_ptr = &raw mut stats;
            ppi.tpl_data.tpl_frame = &raw mut tf;
            let mut cpi: Box<AV1_COMP> = box_zeroed();
            cpi.ppi = &raw mut *ppi;
            let mut env = super::env::UtilsEnv::new(super::env::p_cpi(&raw mut *cpi));
            env.op(super::env::UOp::ReadTplSample(0, i32::MAX));
        }
    }

    #[test]
    #[should_panic(expected = "len")]
    fn read_ssim_factor_rejects_frame_larger_than_buffer() {
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut cpi: Box<AV1_COMP> = box_zeroed();
            let mut factors = [1.0_f64; 4];
            (cpi.common.mi_params.mi_rows, cpi.common.mi_params.mi_cols) = (16, 16);
            cpi.ssim_rdmult_scaling_factors = factors.as_mut_ptr();
            cpi.ssim_rdmult_alloc_len = factors.len();
            let mut env = super::env::UtilsEnv::new(super::env::p_cpi(&raw mut *cpi));
            env.op(super::env::UOp::ReadSsimFactor(4));
        }
    }

    #[test]
    #[should_panic(expected = "ReadSsimFactor: index out of bounds")]
    fn read_ssim_factor_rejects_oob() {
        // Rule A Miri probe: out-of-bounds SSIM index must panic cleanly.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut cpi: Box<AV1_COMP> = box_zeroed();
            let mut factors = [1.0_f64; 4];
            cpi.common.mi_params.mi_rows = 8;
            cpi.common.mi_params.mi_cols = 8;
            cpi.ssim_rdmult_scaling_factors = factors.as_mut_ptr();
            cpi.ssim_rdmult_alloc_len = factors.len();
            let mut env = super::env::UtilsEnv::new(super::env::p_cpi(&raw mut *cpi));
            env.op(super::env::UOp::ReadSsimFactor(4));
        }
    }

    #[test]
    #[should_panic(expected = "Save/RestoreContext: invalid args")]
    fn restore_context_rejects_negative_coords() {
        // Rule A Miri probe: negative coords must panic before pointer indexing.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut x: Box<MACROBLOCK> = box_zeroed();
            let ctx: Box<RD_SEARCH_MACROBLOCK_CONTEXT> = box_zeroed();
            let mut env =
                super::env::UtilsEnv::new(super::env::p_rd_r(&raw mut *x, &raw const *ctx));
            env.op(super::env::UOp::RestoreContext(-1, 0, BLOCK_16X16, 3));
        }
    }

    #[test]
    fn two_pass_stats_ops_reject_out_of_bounds_without_ub() {
        // B5 Rule A Miri regression: `ReadTwoPassCodedErr` and `ReadInactiveZone`
        // must bounds-check against `[stats_in_start, stats_in_end)` without
        // calling `ptr::offset` out of bounds or dereferencing null/end pointers.
        // SAFETY: All structs and the 2-element stats array live for the test.
        unsafe {
            let mut stats = [::core::mem::zeroed::<FIRSTPASS_STATS>(); 2];
            stats[0].coded_error = 12.5;
            stats[0].inactive_zone_rows = 3.0;
            stats[1].coded_error = 25.0;
            stats[1].inactive_zone_cols = 4.0;

            let base = stats.as_mut_ptr();
            let mut sbc: STATS_BUFFER_CTX = ::core::mem::zeroed();
            sbc.stats_in_start = base;
            sbc.stats_in_end = base.add(stats.len());

            let mut ppi: Box<AV1_PRIMARY> = box_zeroed();
            ppi.twopass.stats_buf_ctx = &raw mut sbc;

            let mut cpi: Box<AV1_COMP> = box_zeroed();
            cpi.ppi = &raw mut *ppi;

            let mut env = super::env::UtilsEnv::new(super::env::p_cpi(&raw mut *cpi));

            assert!(matches!(
                env.op(super::env::UOp::ReadTwoPassCodedErr(1)),
                super::env::UOut::OptF64(Some(v)) if v == 25.0
            ));
            assert!(matches!(
                env.op(super::env::UOp::ReadInactiveZone(1, true)),
                super::env::UOut::OptF64(Some(v)) if v == 4.0
            ));
            // Out-of-bounds indices (including exact end, huge positive, and negative)
            // must return `None` with zero pointer-offset UB under Miri.
            for bad in [-1, 2, 1_000_000, i32::MAX] {
                assert!(matches!(
                    env.op(super::env::UOp::ReadTwoPassCodedErr(bad)),
                    super::env::UOut::OptF64(None)
                ));
                assert!(matches!(
                    env.op(super::env::UOp::ReadInactiveZone(bad, false)),
                    super::env::UOut::OptF64(None)
                ));
            }

            // Null `ppi` also returns `None` cleanly.
            cpi.ppi = ::core::ptr::null_mut();
            let mut env_null = super::env::UtilsEnv::new(super::env::p_cpi(&raw mut *cpi));
            assert!(matches!(
                env_null.op(super::env::UOp::ReadTwoPassCodedErr(0)),
                super::env::UOut::OptF64(None)
            ));
            assert!(matches!(
                env_null.op(super::env::UOp::ReadInactiveZone(0, true)),
                super::env::UOut::OptF64(None)
            ));
        }
    }

    #[test]
    fn row_mt_adjacent_blocks_txd_mig_srcb_no_overlap_miri() {
        // Blocker #1 Rule B two-thread Miri SB+TB regression: two concurrent
        // workers updating horizontally adjacent 16x16 blocks (mi_col 0..4 vs
        // mi_col 4..8 in a 32x16 frame) via `UpdStatePrep` (`TxD`),
        // `UpdStateMiGridAndQuant` (`FillMiRow`/`MiG`), and `SrcBlendPlane`
        // (`SrcB`/`LstB`) must borrow strictly per-row `cols`-element slices
        // with zero cross-tile stride overlap or data race.
        use std::sync::{Arc, Barrier};
        use std::thread;

        #[derive(Copy, Clone)]
        struct SendPtr<T>(*mut T);
        // SAFETY: Test-only wrapper sharing a live `AV1_COMP` whose row slices
        // for columns 0..4 and 4..8 are strictly disjoint across the two threads.
        unsafe impl<T> Send for SendPtr<T> {}
        unsafe impl<T> Sync for SendPtr<T> {}

        // SAFETY: All structs and backing arrays live until after both threads join.
        unsafe {
            let mut seq: SequenceHeader = ::core::mem::zeroed();
            seq.monochrome = 1;
            let mut tx_map = [0u8; 32];
            let mut mi_grid: [*mut MB_MODE_INFO; 32] = [::core::ptr::null_mut(); 32];
            let mut src_y = vec![100u8; 16 * 32];
            let mut lst_y = vec![200u8; 16 * 32];
            let mut src_buf: YV12_BUFFER_CONFIG = ::core::mem::zeroed();
            src_buf.c2rust_unnamed.widths = [32, 16];
            src_buf.c2rust_unnamed_0.heights = [16, 8];
            src_buf.c2rust_unnamed_3.strides = [32, 16];
            src_buf.c2rust_unnamed_4.buffers[0] = src_y.as_mut_ptr();
            let mut lst_buf: YV12_BUFFER_CONFIG = ::core::mem::zeroed();
            lst_buf.c2rust_unnamed.widths = [32, 16];
            lst_buf.c2rust_unnamed_0.heights = [16, 8];
            lst_buf.c2rust_unnamed_3.strides = [32, 16];
            lst_buf.c2rust_unnamed_4.buffers[0] = lst_y.as_mut_ptr();

            let mut mbmi0: MB_MODE_INFO = ::core::mem::zeroed();
            let mut mbmi1: MB_MODE_INFO = ::core::mem::zeroed();
            mi_grid[0] = &raw mut mbmi0;
            mi_grid[4] = &raw mut mbmi1;

            let mut cpi: Box<AV1_COMP> = box_zeroed();
            cpi.common.seq_params = &raw mut seq;
            cpi.common.width = 32;
            cpi.common.height = 16;
            cpi.common.mi_params.mi_rows = 4;
            cpi.common.mi_params.mi_cols = 8;
            cpi.common.mi_params.mi_stride = 8;
            cpi.common.mi_params.mi_grid_size = 32;
            let mi_grid_ptr = mi_grid.as_mut_ptr();
            cpi.common.mi_params.mi_grid_base = mi_grid_ptr;
            cpi.common.mi_params.tx_type_map = tx_map.as_mut_ptr();
            cpi.source = &raw mut src_buf;
            cpi.last_source = &raw mut lst_buf;

            let cpi_p = SendPtr(&raw mut *cpi);
            let grid_p = SendPtr(mi_grid_ptr);
            let barrier = Arc::new(Barrier::new(2));

            let run_worker = move |col: i32, tx_val: u8, b: Arc<Barrier>| {
                let (cpi_p, grid_p) = (cpi_p, grid_p);
                let mut td: Box<ThreadData> = box_zeroed();
                let mut ctx: Box<PICK_MODE_CONTEXT> = box_zeroed();
                ctx.mic.ref_frame = [INTRA_FRAME as MV_REFERENCE_FRAME, NONE_FRAME as _];
                ctx.mic.bsize = BLOCK_16X16;
                let mut local_tx = [tx_val; 16];
                ctx.tx_type_map = local_tx.as_mut_ptr();
                ctx.num_4x4_blk = 16;
                td.mb.e_mbd.mi = grid_p.0.add(col as usize);
                td.mb.e_mbd.tx_type_map_stride = 4;
                td.mb.e_mbd.mb_to_right_edge = 128;
                td.mb.e_mbd.mb_to_bottom_edge = 128;
                let mut env = super::env::UtilsEnv::new(
                    super::env::p_ctd(cpi_p.0, &raw mut *td).with_ctx(&raw const *ctx),
                );
                b.wait();
                env.op(super::env::UOp::UpdStatePrep(0, col, BLOCK_16X16, 0));
                env.op(super::env::UOp::UpdStateMiGridAndQuant(4, 4, false));
                env.op(super::env::UOp::SrcBlendPlane(0, BLOCK_16X16, 0, col));
            };

            let b0 = Arc::clone(&barrier);
            let b1 = Arc::clone(&barrier);
            thread::scope(|s| {
                s.spawn(move || run_worker(0, 3, b0));
                s.spawn(move || run_worker(4, 7, b1));
            });

            for r in 0..4 {
                for c in 0..4 {
                    assert_eq!(tx_map[r * 8 + c], 3);
                    assert_eq!(tx_map[r * 8 + 4 + c], 7);
                    assert_eq!(mi_grid[r * 8 + c], &raw mut mbmi0);
                    assert_eq!(mi_grid[r * 8 + 4 + c], &raw mut mbmi1);
                }
            }
            // Blended pixel `(100 * 3 + 200) / 4 = 125` (or `(100 + 200) / 2 = 150`);
            // verify both halves blended identically without data races.
            for r in 0..16 {
                let expected = src_y[r * 32];
                assert_ne!(expected, 100);
                for c in 0..32 {
                    assert_eq!(src_y[r * 32 + c], expected);
                }
            }
        }
    }

    #[test]
    fn upd_state_seg_id_null_map_returns_zero() {
        // Blocker #4 C-parity regression: `encodeframe_utils.c:240` returns 0
        // when the active segment map pointer is null instead of panicking.
        // SAFETY: All structs are zero-initialized and live for the test.
        unsafe {
            let mut cpi: Box<AV1_COMP> = box_zeroed();
            cpi.common.mi_params.mi_rows = 4;
            cpi.common.mi_params.mi_cols = 4;
            cpi.common.mi_params.mi_stride = 4;
            cpi.common.mi_params.mi_grid_size = 16;

            let mut td: Box<ThreadData> = box_zeroed();
            let mut mbmi: MB_MODE_INFO = ::core::mem::zeroed();
            mbmi.set_segment_id(5);
            let mut mi_ptr: *mut MB_MODE_INFO = &raw mut mbmi;
            td.mb.e_mbd.mi = &raw mut mi_ptr;

            // Case 1: update_map = 1, enc_seg.map = null -> segment_id = 0.
            cpi.common.seg.update_map = 1;
            {
                let mut env =
                    super::env::UtilsEnv::new(super::env::p_ctd(&raw mut *cpi, &raw mut *td));
                env.op(super::env::UOp::UpdStateSegId(0, 0, BLOCK_16X16));
            }
            assert_eq!(mbmi.segment_id(), 0);

            // Case 2: update_map = 0, last_frame_seg_map = null -> segment_id = 0.
            mbmi.set_segment_id(6);
            cpi.common.seg.update_map = 0;
            {
                let mut env =
                    super::env::UtilsEnv::new(super::env::p_ctd(&raw mut *cpi, &raw mut *td));
                env.op(super::env::UOp::UpdStateSegId(0, 0, BLOCK_16X16));
            }
            assert_eq!(mbmi.segment_id(), 0);
        }
    }

    /// The previous frame had two rows of four cells, this one has four. Only blocks that end inside
    /// the smaller map get a prediction.
    #[test]
    fn previous_segment_map_is_only_read_inside_a_smaller_frame() {
        // SAFETY: all structs are valid when zeroed and live for the test.
        unsafe {
            let mut cpi: Box<AV1_COMP> = box_zeroed();
            let mut td: Box<ThreadData> = box_zeroed();
            let mut previous: Box<RefCntBuffer> = box_zeroed();
            let mut map: Box<[u8]> = Box::new([3, 4, 5, 6, 7, 3, 2, 6]);
            (previous.mi_rows, previous.mi_cols) = (2, 4);
            previous.seg_map = map.as_mut_ptr();
            let cm = &mut cpi.common;
            (cm.mi_params.mi_rows, cm.mi_params.mi_cols) = (4, 4);
            cm.last_frame_seg_map = previous.seg_map;
            cm.prev_frame = &raw mut *previous;
            let mut env = super::env::UtilsEnv::new(super::env::p_ctd(&raw mut *cpi, &raw mut *td));
            for (bsize, row, col, segment) in [
                (BLOCK_8X8, 0, 0, 3),
                (BLOCK_8X8, 0, 2, 2),
                (BLOCK_4X4, 1, 3, 6),
                (BLOCK_8X8, 1, 0, 0),
                (BLOCK_4X4, 2, 0, 0),
                (BLOCK_16X16, 0, 0, 0),
            ] {
                let call = super::env::EfuF::SegL(bsize, row, col);
                let super::env::EfuFO::U8(got) = super::env::efu_ffi(&mut env, call) else {
                    unreachable!()
                };
                assert_eq!(got, segment, "{bsize} at {row}, {col}");
            }
        }
    }

    #[test]
    #[should_panic(expected = "null")]
    fn efu_bm_rejects_null_mi_deref() {
        // Finding #8 Rule A probe: non-null `xd.mi` pointing to a null
        // `*mut MB_MODE_INFO` must panic cleanly before dereferencing.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut cpi: Box<AV1_COMP> = box_zeroed();
            let mut td: Box<ThreadData> = box_zeroed();
            let mut null_mi: *mut MB_MODE_INFO = ::core::ptr::null_mut();
            td.mb.e_mbd.mi = &raw mut null_mi;
            let mut env = super::env::UtilsEnv::new(super::env::p_ctd(&raw mut *cpi, &raw mut *td));
            let _ = super::env::efu_bm(&mut env, super::env::EfuBM::Mi);
        }
    }

    #[test]
    #[should_panic(expected = "rng")]
    fn efu_bm_txd_oob_panics() {
        // Blocker #5 Rule A direct interpreter probe under `overflow-checks = false`.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut tx = [0u8; 4];
            let mut cpi: Box<AV1_COMP> = box_zeroed();
            cpi.common.mi_params.tx_type_map = tx.as_mut_ptr();
            cpi.common.mi_params.mi_grid_size = 4;
            let mut env = super::env::UtilsEnv::new(super::env::p_cpi(&raw mut *cpi));
            let _ = super::env::efu_bm(&mut env, super::env::EfuBM::TxD(usize::MAX, 4));
        }
    }

    #[test]
    #[should_panic(expected = "yv oob")]
    fn efu_bm_srcb_oob_panics() {
        // Blocker #5 Rule A direct interpreter probe under `overflow-checks = false`.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut buf = [0u8; 16];
            let mut yv: YV12_BUFFER_CONFIG = ::core::mem::zeroed();
            yv.c2rust_unnamed.widths = [4, 2];
            yv.c2rust_unnamed_0.heights = [4, 2];
            yv.c2rust_unnamed_3.strides = [4, 2];
            yv.c2rust_unnamed_4.buffers[0] = buf.as_mut_ptr();
            let mut cpi: Box<AV1_COMP> = box_zeroed();
            cpi.source = &raw mut yv;
            let mut env = super::env::UtilsEnv::new(super::env::p_cpi(&raw mut *cpi));
            let _ = super::env::efu_bm(&mut env, super::env::EfuBM::SrcB(0, usize::MAX, 1));
        }
    }
}

/// Zeroed test allocations that are reached through raw pointers only and freed on drop,
/// also when a test unwinds.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct Arena(::core::cell::RefCell<Vec<(*mut u8, std::alloc::Layout)>>);

#[cfg(test)]
impl Arena {
    pub(crate) fn zeroed<T>(&self, n: usize) -> *mut T {
        let size = (::core::mem::size_of::<T>() * n).max(1);
        let layout =
            std::alloc::Layout::from_size_align(size, ::core::mem::align_of::<T>().max(32))
                .expect("test layout");
        // SAFETY: `layout` has a nonzero size.
        let p = unsafe { std::alloc::alloc_zeroed(layout) };
        assert!(!p.is_null());
        self.0.borrow_mut().push((p, layout));
        p.cast()
    }
}

#[cfg(test)]
impl Drop for Arena {
    fn drop(&mut self) {
        for (p, layout) in self.0.get_mut().drain(..) {
            // SAFETY: allocated by `zeroed` with this layout and freed once.
            unsafe { std::alloc::dealloc(p, layout) };
        }
    }
}

#[cfg(test)]
mod bad_arguments {
    use super::env::{efu_bm, efu_ffi, efu_ro, EfuBM, EfuBR, EfuF};
    use super::*;

    struct Fx {
        cpi: *mut AV1_COMP,
        td: *mut ThreadData,
        tile: *mut TileDataEnc,
        sb: *mut SB_FIRST_PASS_STATS,
    }

    /// A 128x128 monochrome frame with 64x64 superblocks and one tile.
    fn fx(a: &Arena) -> Fx {
        let (seq, cpi, td) = (a.zeroed::<SequenceHeader>(1), a.zeroed(1), a.zeroed(1));
        // SAFETY: all pointers come from the arena and are valid when zeroed.
        unsafe {
            (*seq).sb_size = BLOCK_64X64;
            (*seq).mib_size = 16;
            (*seq).mib_size_log2 = 4;
            (*seq).monochrome = 1;
            let (cpi, td): (*mut AV1_COMP, *mut ThreadData) = (cpi, td);
            let rows = a.zeroed::<*mut TXFM_CONTEXT>(1);
            *rows = a.zeroed(64);
            (*cpi).common.seq_params = seq;
            (*cpi).common.above_contexts.txfm = rows;
            (*cpi).common.above_contexts.num_tile_rows = 1;
            (*cpi).common.above_contexts.num_mi_cols = 64;
            let mp = &raw mut (*cpi).common.mi_params;
            ((*mp).mi_rows, (*mp).mi_cols) = (32, 32);
            ((*mp).mi_stride, (*mp).mi_alloc_stride) = (32, 32);
            ((*mp).mi_grid_size, (*mp).mi_alloc_size) = (1024, 1024);
            (*mp).mi_alloc_bsize = BLOCK_4X4;
            (*mp).mi_alloc = a.zeroed(1024);
            (*mp).mi_grid_base = a.zeroed(1024);
            (*mp).tx_type_map = a.zeroed(1024);
            (*td).counts = a.zeroed(1);
            (*td).mb.e_mbd.tile.mi_col_end = 32;
            for p in 0..3 {
                (*td).mb.e_mbd.above_entropy_context[p] = a.zeroed(64);
            }
            (*td).mb.e_mbd.above_partition_context = a.zeroed(64);
            Fx {
                cpi,
                td,
                tile: a.zeroed(1),
                sb: a.zeroed(1),
            }
        }
    }

    fn cpi_env(a: &Arena) -> env::UtilsEnv<'_> {
        // SAFETY: `fx` builds a valid compressor in the arena.
        unsafe { env::UtilsEnv::new(env::p_cpi(fx(a).cpi)) }
    }

    fn mode_info_env(a: &Arena) -> env::UtilsEnv<'_> {
        // SAFETY: `fx` builds valid mode info arrays in the arena.
        unsafe { env::UtilsEnv::new(env::p_rmbmi(&raw mut (*fx(a).cpi).common.mi_params)) }
    }

    fn td_env(a: &Arena) -> env::UtilsEnv<'_> {
        let f = fx(a);
        // SAFETY: `fx` builds a valid compressor and thread data in the arena.
        unsafe { env::UtilsEnv::new(env::p_ctd(f.cpi, f.td)) }
    }

    #[test]
    fn backup_and_restore_sb_state_keep_td_reachable() {
        // `BackupSbSetup` must not derive `left_txfm_context` from a temporary `&mut`: later
        // accesses through `td` would invalidate it under Stacked Borrows.
        let a = Arena::default();
        let f = fx(&a);
        // SAFETY: the fixture is valid and single threaded.
        unsafe {
            (*f.td).mb.e_mbd.left_txfm_context_buffer[0] = 7;
            av1_backup_sb_state(f.sb, f.cpi, f.td, f.tile, 0, 0);
            (*f.td).mb.e_mbd.left_txfm_context_buffer[0] = 1;
            av1_restore_sb_state(f.sb, f.cpi, f.td, f.tile, 0, 0);
            assert_eq!((*f.td).mb.e_mbd.left_txfm_context_buffer[0], 7);
            av1_backup_sb_state(f.sb, f.cpi, f.td, f.tile, 16, 16);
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
        get_partition_negative_row, "Part OOB", |a| {
            cpi_env(a).op(env::UOp::GetPartition(-1, 0, BLOCK_16X16))
        };
        fixed_part_cell_outside_grid, "idx", |a: &Arena| {
            let f = fx(a);
            let mib = (*f.cpi).common.mi_params.mi_grid_base.add(16 * 32);
            env::UtilsEnv::new(env::p_fpart(f.cpi, a.zeroed::<TileInfo>(1), mib))
                .op(env::UOp::FixedPartSetCell(0, 0, 16, 0, BLOCK_16X16))
        };
        cyclic_refresh_negative_row, "seg", |a: &Arena| {
            let f = fx(a);
            let cr = a.zeroed::<CYCLIC_REFRESH>(1);
            (*cr).map = a.zeroed(1024);
            (*f.cpi).cyclic_refresh = cr;
            let grid = (*f.cpi).common.mi_params.mi_grid_base;
            *grid = (*f.cpi).common.mi_params.mi_alloc;
            (*f.td).mb.e_mbd.mi = grid;
            efu_ffi(
                &mut env::UtilsEnv::new(env::p_ctd(f.cpi, f.td)),
                EfuF::CycRef((-1, 0, BLOCK_16X16, 0, 0, 0, 0)),
            )
        };
        copy_mvs_outside_frame, "CopyMvs OOB", |a: &Arena| {
            let f = fx(a);
            let fb = a.zeroed::<RefCntBuffer>(1);
            (*fb).mvs = a.zeroed(256);
            (*f.cpi).common.cur_frame = fb;
            let p = env::p_ctd(f.cpi, f.td).with_ctx(a.zeroed(1));
            efu_ffi(&mut env::UtilsEnv::new(p), EfuF::CopyMvs(1000, 0, 2, 2))
        };
        source_chroma_row_outside_border, "yv oob", |a: &Arena| {
            // 64x64 4:2:0, luma border 32, so chroma is 32x32 with border 16.
            let (f, yv) = (fx(a), a.zeroed::<YV12_BUFFER_CONFIG>(1));
            (*yv).c2rust_unnamed.widths = [64, 32];
            (*yv).c2rust_unnamed_0.heights = [64, 32];
            (*yv).c2rust_unnamed_3.strides = [128, 64];
            (*yv).border = 32;
            ((*yv).subsampling_x, (*yv).subsampling_y) = (1, 1);
            (*yv).c2rust_unnamed_4.buffers[2] = a.zeroed::<u8>(64 * 64).add(16 * 64 + 16);
            (*f.cpi).source = yv;
            efu_bm(
                &mut env::UtilsEnv::new(env::p_cpi(f.cpi)),
                EfuBM::SrcB(2, 60 * 64, 16),
            );
        };
        above_context_without_tile_bounds, "col", |a: &Arena| {
            let f = fx(a);
            (*f.td).mb.e_mbd.tile.mi_col_end = 0;
            let e = env::UtilsEnv::new(env::p_x(&raw mut (*f.td).mb));
            efu_ro(&e, EfuBR::Ap(0, 32));
        };
        above_txfm_past_certified_length, "At OOB", |a| {
            efu_ro(&td_env(a), EfuBR::At(32));
        };
        left_txfm_past_certified_length, "Lt OOB", |a| {
            efu_ro(&td_env(a), EfuBR::Lt(33));
        };
        gf_index_past_group, "Gf", |a| {
            efu_ro(&cpi_env(a), EfuBR::Gf(250));
        };
        tpl_frame_past_group, "Tf OOB", |a| {
            efu_ro(&cpi_env(a), EfuBR::Tf(usize::MAX));
        };
        grid_pointer_negative, "idx", |a: &Arena| {
            let f = fx(a);
            let mib = (*f.cpi).common.mi_params.mi_grid_base;
            let p = env::p_fpart(f.cpi, a.zeroed::<TileInfo>(1), mib);
            efu_ffi(&mut env::UtilsEnv::new(p), EfuF::FixPtr(-1, 0))
        };
        fixed_block_size_invalid, "FixBs", |a| efu_ffi(&mut td_env(a), EfuF::FixBs(0, 250));
        zero_grid_past_end, "rng", |a| efu_ffi(&mut mode_info_env(a), EfuF::ZeroGrid(1020, 10));
        zero_tx_past_end, "rng", |a| efu_ffi(&mut mode_info_env(a), EfuF::ZeroTx(1020, 10));
        zero_alloc_past_end, "rng", |a| efu_ffi(&mut mode_info_env(a), EfuF::ZeroAlloc(-1, 1));
        interp_context_direction, "InterpCtx OOB", |a| {
            efu_ffi(&mut td_env(a), EfuF::InterpCtx(2))
        };
        segment_cost_outside_frame, "seg", |a| {
            efu_ffi(&mut td_env(a), EfuF::SegE(BLOCK_16X16, 1000, 0))
        };
        adaptive_rdmult_without_primary, "null", |a| {
            efu_ffi(&mut cpi_env(a), EfuF::AdaptRd(1.0))
        };
        segment_prediction_above_first_row, "seg", |a: &Arena| {
            let (f, fb) = (fx(a), a.zeroed::<RefCntBuffer>(1));
            (*fb).seg_map = a.zeroed(1024);
            (*f.cpi).common.cur_frame = fb;
            (*f.td).mb.e_mbd.up_available = true;
            efu_ffi(
                &mut env::UtilsEnv::new(env::p_ctd(f.cpi, f.td)),
                EfuF::SpatialSeg(0),
            )
        };
        cyclic_refresh_without_map, "null", |a: &Arena| {
            let f = fx(a);
            (*f.cpi).cyclic_refresh = a.zeroed(1);
            let grid = (*f.cpi).common.mi_params.mi_grid_base;
            *grid = (*f.cpi).common.mi_params.mi_alloc;
            (*f.td).mb.e_mbd.mi = grid;
            efu_ffi(
                &mut env::UtilsEnv::new(env::p_ctd(f.cpi, f.td)),
                EfuF::CycRef((0, 0, BLOCK_16X16, 0, 0, 0, 0)),
            )
        };
        source_pair_of_different_sample_size, "sample size", |a: &Arena| {
            let f = fx(a);
            let (s, l) = (
                a.zeroed::<YV12_BUFFER_CONFIG>(1),
                a.zeroed::<YV12_BUFFER_CONFIG>(1),
            );
            ((*s).c2rust_unnamed_4.buffers[0], (*l).c2rust_unnamed_4.buffers[0]) =
                (a.zeroed(4096), a.zeroed(4096));
            (*l).flags = YV12_FLAG_HIGHBITDEPTH;
            ((*f.cpi).source, (*f.cpi).last_source) = (s, l);
            efu_ffi(
                &mut env::UtilsEnv::new(env::p_cpi(f.cpi)),
                EfuF::SrcVf(BLOCK_16X16, 0, 0, 64, 64),
            )
        };
        backup_txfm_outside_row, "idx", |a: &Arena| {
            let f = fx(a);
            efu_ffi(
                &mut env::UtilsEnv::new(env::p_bak(f.cpi, f.td, f.sb, f.tile)),
                EfuF::BakTxfm(0, 0, 1000),
            )
        };
    }
}
