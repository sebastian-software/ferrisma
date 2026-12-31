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
use crate::av1::common::av1_common_int::{
    av1_num_planes, frame_is_intra_only, get_alloc_mi_idx, get_mi_grid_idx, get_partition,
    get_y_mode_cdf,
};
use crate::av1::common::blockd::{get_partition_subsize, is_inter_block};
use crate::av1::common::cfl::is_cfl_allowed;
use crate::av1::common::common_data::{mi_size_high, mi_size_wide, num_pels_log2_lookup};
use crate::av1::common::filter::av1_extract_interp_filter;
use crate::av1::common::mvref_common::{av1_copy_frame_mvs, av1_ref_frame_type};
use crate::av1::common::pred_common::{
    av1_get_palette_mode_ctx, av1_get_pred_context_seg_id, av1_get_pred_context_switchable_interp,
    av1_get_spatial_seg_pred, get_segment_id,
};
use crate::av1::common::quant_common::av1_get_qindex;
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

    pub(super) fn restore_context_slices(
        xd: &mut MACROBLOCKD,
        ctx: &RD_SEARCH_MACROBLOCK_CONTEXT,
        mi_row: i32,
        bsize: BLOCK_SIZE,
        num_planes: usize,
        above_ent: [&mut [ENTROPY_CONTEXT]; 3],
        above_part: &mut [PARTITION_CONTEXT],
        above_txfm: &mut [TXFM_CONTEXT],
        left_txfm: &mut [TXFM_CONTEXT],
    ) {
        let mi_width = usize::from(mi_size_wide[bsize as usize]);
        let mi_height = usize::from(mi_size_high[bsize as usize]);
        let tx_row = (mi_row & MAX_MIB_MASK) as usize;
        for (p, dst_above) in above_ent.into_iter().enumerate().take(num_planes) {
            let sx = xd.plane[p].subsampling_x;
            let sy = xd.plane[p].subsampling_y;
            let a_off = mi_width * p;
            dst_above.copy_from_slice(&ctx.a[a_off..a_off + (mi_width >> sx)]);
            let l_off = mi_height * p;
            let l_len = mi_height >> sy;
            xd.left_entropy_context[p][tx_row >> sy..(tx_row >> sy) + l_len]
                .copy_from_slice(&ctx.l[l_off..l_off + l_len]);
        }
        above_part.copy_from_slice(&ctx.sa[..mi_width]);
        xd.left_partition_context[tx_row..tx_row + mi_height].copy_from_slice(&ctx.sl[..mi_height]);
        xd.above_txfm_context = ctx.p_ta;
        xd.left_txfm_context = ctx.p_tl;
        above_txfm.copy_from_slice(&ctx.ta[..mi_width]);
        left_txfm.copy_from_slice(&ctx.tl[..mi_height]);
    }

    pub(super) fn save_context_slices(
        xd: &MACROBLOCKD,
        ctx: &mut RD_SEARCH_MACROBLOCK_CONTEXT,
        mi_row: i32,
        bsize: BLOCK_SIZE,
        num_planes: usize,
        above_ent: [&[ENTROPY_CONTEXT]; 3],
        above_part: &[PARTITION_CONTEXT],
        above_txfm: &[TXFM_CONTEXT],
        left_txfm: &[TXFM_CONTEXT],
    ) {
        let mi_width = usize::from(mi_size_wide[bsize as usize]);
        let mi_height = usize::from(mi_size_high[bsize as usize]);
        let tx_row = (mi_row & MAX_MIB_MASK) as usize;
        for (p, src_above) in above_ent.into_iter().enumerate().take(num_planes) {
            let sx = xd.plane[p].subsampling_x;
            let sy = xd.plane[p].subsampling_y;
            let a_off = mi_width * p;
            ctx.a[a_off..a_off + (mi_width >> sx)].copy_from_slice(src_above);
            let l_off = mi_height * p;
            let l_len = mi_height >> sy;
            ctx.l[l_off..l_off + l_len]
                .copy_from_slice(&xd.left_entropy_context[p][tx_row >> sy..(tx_row >> sy) + l_len]);
        }
        ctx.sa[..mi_width].copy_from_slice(above_part);
        ctx.sl[..mi_height].copy_from_slice(&xd.left_partition_context[tx_row..tx_row + mi_height]);
        ctx.ta[..mi_width].copy_from_slice(above_txfm);
        ctx.tl[..mi_height].copy_from_slice(left_txfm);
        ctx.p_ta = xd.above_txfm_context;
        ctx.p_tl = xd.left_txfm_context;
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
}

mod env {
    use ::core::marker::PhantomData;

    use super::core::{self, AllocSpec, TplRdSample};
    use super::*;
    use crate::av1::common::common_data::{block_size_high, block_size_wide};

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

    pub(super) enum UOp<'b> {
        CbStart,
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
    }

    pub(super) struct UtilsEnv<'a> {
        cpi: *const AV1_COMP,
        cm: *const AV1_COMMON,
        td: *mut ThreadData,
        x: *mut MACROBLOCK,
        tile: *const TileDataEnc,
        ctx: *const PICK_MODE_CONTEXT,
        _m: PhantomData<&'a ()>,
    }

    impl<'a> UtilsEnv<'a> {
        // SAFETY: Any non-null pointers passed to `new` must point to valid initialized
        // encoder structs for `'a`. Shared structs (`cpi`, `common`, `tile`, `ppi`) are
        // accessed only through disjoint read-only leaf fields, never whole-struct borrowed.
        #[inline]
        pub(super) unsafe fn new(
            cpi: *const AV1_COMP,
            cm: *const AV1_COMMON,
            td: *mut ThreadData,
            x: *mut MACROBLOCK,
            tile: *const TileDataEnc,
            ctx: *const PICK_MODE_CONTEXT,
        ) -> Self {
            let cm = if cm.is_null() {
                &raw const (*cpi).common
            } else {
                cm
            };
            Self {
                cpi,
                cm,
                td,
                x,
                tile,
                ctx,
                _m: PhantomData,
            }
        }

        #[inline(always)]
        pub(super) fn with_ro<R>(&mut self, f: impl FnOnce(&RoCtx<'_>) -> R) -> R {
            // SAFETY: `cpi` is valid for `'a` and all projected leaf fields are read-only
            // during tile/row encoding and disjoint from any mutated thread-local state.
            // `gf_group` leaf scalars (`size`, `update_type[gf_idx]`) are copied through raw
            // pointers without forming whole-struct `&(*ppi).gf_group` (avoiding FPMT races on
            // `gf_group.src_offset`).
            unsafe {
                let (c, cm, p) = (self.cpi, self.cm, (*self.cpi).ppi);
                let gf_idx = (*c).gf_frame_index as i32;
                let (gf_size, gf_update_type) = if p.is_null() {
                    (0, 0)
                } else {
                    let g = &raw const (*p).gf_group;
                    let ut =
                        if gf_idx >= 0 && (gf_idx as usize) < MAX_STATIC_GF_GROUP_LENGTH as usize {
                            (*g).update_type[gf_idx as usize] as i32
                        } else {
                            0
                        };
                    ((*g).size, ut)
                };
                let ro = RoCtx {
                    oxcf: &(*c).oxcf,
                    sf: &(*c).sf,
                    sp: &*(*cm).seq_params,
                    mp: &(*cm).mi_params,
                    qp: &(*cm).quant_params,
                    dq: &(*cm).delta_q_info,
                    feat: &(*cm).features,
                    seg: &(*cm).seg,
                    cf: &(*cm).current_frame,
                    roi: &(*c).roi,
                    rc: &(*c).rc,
                    svc: &(*c).svc,
                    gf_size,
                    gf_update_type,
                    rd_r0: (*c).rd.r0,
                    superres_w: (*cm).superres_upscaled_width,
                    superres_d: (*cm).superres_scale_denominator,
                    gf_idx,
                    avg_inter_q: if p.is_null() {
                        0
                    } else {
                        (*p).p_rc.avg_frame_qindex[INTER_FRAME as usize]
                    },
                    num_planes: av1_num_planes(cm),
                    intra_only: frame_is_intra_only(cm) != 0,
                    allow_intrabc: av1_allow_intrabc(cm) != 0,
                    stat_gen: is_stat_generation_stage(c) != 0,
                    stat_2p: is_stat_consumption_stage_twopass(c) != 0,
                };
                f(&ro)
            }
        }

        #[inline(always)]
        pub(super) fn op(&mut self, op: UOp<'_>) -> UOut {
            // SAFETY: `UtilsEnv::new` establishes validity of active pointers for `'a`.
            unsafe { dispatch_u(self, op) }
        }
    }

    // SAFETY: Caller holds a valid `UtilsEnv` constructed by `UtilsEnv::new`.
    #[inline]
    unsafe fn dispatch_u(e: &mut UtilsEnv<'_>, op: UOp<'_>) -> UOut {
        let (cpi, cm, td, x) = (e.cpi, e.cm, e.td, e.x);
        let ppi = if cpi.is_null() {
            ptr::null_mut()
        } else {
            (*cpi).ppi
        };
        let tp_stats = |frm: i32| -> *const FIRSTPASS_STATS {
            if ppi.is_null() || frm < 0 {
                return ptr::null();
            }
            let c = (*ppi).twopass.stats_buf_ctx;
            if c.is_null() {
                return ptr::null();
            }
            let (start, end) = ((*c).stats_in_start, (*c).stats_in_end);
            if start.is_null() || end.is_null() || end <= start {
                return ptr::null();
            }
            let len = end.offset_from(start);
            if (frm as isize) >= len {
                return ptr::null();
            }
            start.add(frm as usize)
        };
        let mut out = UOut::Unit;
        match op {
            UOp::CbStart => out = UOut::CbStart(set_rdmult(cpi, x, -1), (*x).rb),
            UOp::TplInfo(idx, ready) => {
                assert!(!ppi.is_null());
                let t = &raw mut (*ppi).tpl_data;
                let in_range = (0..MAX_TPL_FRAME_IDX).contains(&idx);
                let ok = if ready {
                    in_range && !(*t).tpl_frame.is_null() && av1_tpl_stats_ready(t, idx) != 0
                } else {
                    assert!(in_range && !(*t).tpl_frame.is_null());
                    (*(*t).tpl_frame.offset(idx as isize)).is_valid != 0
                };
                out = UOut::OptTpl(ok.then(|| {
                    let tf = (*t).tpl_frame.offset(idx as isize);
                    (
                        (*tf).stride,
                        (*tf).base_rdmult,
                        (*t).tpl_bsize_1d,
                        (*t).tpl_stats_block_mis_log2,
                    )
                }));
            }
            UOp::IsTplEligible(idx) => {
                assert!(!ppi.is_null() && (0..MAX_STATIC_GF_GROUP_LENGTH).contains(&idx));
                out = UOut::Bool(is_frame_tpl_eligible(&raw const (*ppi).gf_group, idx as u8) != 0)
            }
            UOp::ReadTplSample(idx, pos) => {
                assert!(
                    !ppi.is_null()
                        && !(*ppi).tpl_data.tpl_frame.is_null()
                        && (0..MAX_TPL_FRAME_IDX).contains(&idx)
                );
                let tf = (*ppi).tpl_data.tpl_frame.offset(idx as isize);
                assert!(
                    !(*tf).tpl_stats_ptr.is_null()
                        && pos >= 0
                        && (pos as usize) < ((*tf).width * (*tf).height) as usize
                );
                let s = (*tf).tpl_stats_ptr.offset(pos as isize);
                out = UOut::TplSample(TplRdSample {
                    srcrf_dist: (*s).srcrf_dist,
                    srcrf_sse: (*s).srcrf_sse,
                    srcrf_rate: (*s).srcrf_rate,
                    recrf_dist: (*s).recrf_dist,
                    mc_dep_rate: (*s).mc_dep_rate,
                    mc_dep_dist: (*s).mc_dep_dist,
                });
            }
            UOp::ReadTplBlock(idx, pos) => {
                assert!(
                    !ppi.is_null()
                        && !(*ppi).tpl_data.tpl_frame.is_null()
                        && (0..MAX_TPL_FRAME_IDX).contains(&idx)
                );
                let tf = (*ppi).tpl_data.tpl_frame.offset(idx as isize);
                assert!(
                    !(*tf).tpl_stats_ptr.is_null()
                        && pos >= 0
                        && (pos as usize) < ((*tf).width * (*tf).height) as usize
                );
                let s = (*tf).tpl_stats_ptr.offset(pos as isize);
                out = UOut::TplBlock((*s).inter_cost, (*s).intra_cost, (*s).mv);
            }
            UOp::UpdStatePrep(mr, mc, bs, dry) => {
                assert!(!td.is_null() && (bs as usize) < BLOCK_SIZES_ALL as usize);
                let (mp, xd) = (&raw const (*cm).mi_params, &raw mut (*td).mb.e_mbd);
                assert!(
                    mr >= 0
                        && mc >= 0
                        && mr < (*mp).mi_rows
                        && mc < (*mp).mi_cols
                        && !(*xd).mi.is_null()
                        && !(*(*xd).mi).is_null()
                );
                if e.ctx.is_null() {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_ERROR,
                        c"ctx is NULL in av1_update_state: %d %d %d %d %d %d \n".as_ptr(),
                        (*cm).current_frame.frame_type as i32,
                        (*cm).width,
                        (*cm).height,
                        mc,
                        mr,
                        bs as i32,
                    );
                }
                let (mi, ma, mis) = (&raw const (*e.ctx).mic, *(*xd).mi, (*mp).mi_stride);
                let rft = av1_ref_frame_type((&raw const (*mi).ref_frame).cast()) as usize;
                let (bw, bh) = core::update_state_prepare(
                    &mut *td,
                    &*e.ctx,
                    &mut *ma,
                    bs,
                    rft,
                    av1_num_planes(cm) as usize,
                );
                if dry == 0 {
                    let gidx = get_mi_grid_idx(mp, mr, mc);
                    assert!(
                        !(*mp).tx_type_map.is_null()
                            && !(*xd).tx_type_map.is_null()
                            && gidx >= 0
                            && bh > 0
                            && bw > 0
                            && gidx + (bh - 1) * mis + bw <= (*mp).mi_grid_size
                    );
                    let (dst, ss) = (
                        (*mp).tx_type_map.offset(gidx as isize),
                        (*xd).tx_type_map_stride,
                    );
                    for r in 0..bh {
                        ptr::copy_nonoverlapping(
                            (*xd).tx_type_map.offset((r * ss) as isize),
                            dst.offset((r * mis) as isize),
                            bw as usize,
                        );
                    }
                    (*xd).tx_type_map = dst;
                    (*xd).tx_type_map_stride = mis;
                }
                out = UOut::UpdPre(bw, bh, is_inter_block(mi) != 0);
            }
            UOp::UpdStateSegId(mr, mc, bs) => {
                assert!(!td.is_null() && (bs as usize) < BLOCK_SIZES_ALL as usize);
                let mp = &raw const (*cm).mi_params;
                assert!(
                    mr >= 0
                        && mc >= 0
                        && mr < (*mp).mi_rows
                        && mc < (*mp).mi_cols
                        && !(*td).mb.e_mbd.mi.is_null()
                        && !(*(*td).mb.e_mbd.mi).is_null()
                );
                let ma = *(*td).mb.e_mbd.mi;
                let m = if (*cm).seg.update_map != 0 {
                    (*cpi).enc_seg.map
                } else {
                    (*cm).last_frame_seg_map
                };
                (*ma).set_segment_id(if !m.is_null() {
                    get_segment_id(mp, m, bs, mr, mc) as u8
                } else {
                    0
                });
            }
            UOp::UpdStateCyclicRefresh(mr, mc, bs, dry) => {
                let mp = &raw const (*cm).mi_params;
                assert!(
                    !td.is_null()
                        && !e.ctx.is_null()
                        && (bs as usize) < BLOCK_SIZES_ALL as usize
                        && mr >= 0
                        && mc >= 0
                        && mr < (*mp).mi_rows
                        && mc < (*mp).mi_cols
                        && !(*td).mb.e_mbd.mi.is_null()
                        && !(*(*td).mb.e_mbd.mi).is_null()
                );
                if i32::from((**(*td).mb.e_mbd.mi).segment_id()) != AM_SEGMENT_ID_INACTIVE {
                    assert!(!(*cpi).cyclic_refresh.is_null());
                    av1_cyclic_refresh_update_segment(
                        cpi,
                        &raw mut (*td).mb,
                        mr,
                        mc,
                        bs,
                        (*e.ctx).rd_stats.rate as i64,
                        (*e.ctx).rd_stats.dist,
                        i32::from((*td).mb.txfm_search_info.skip_txfm),
                        dry,
                    );
                }
            }
            UOp::UpdStateCflAndSegCosts(mr, mc, bs, dry) => {
                let mp = &raw const (*cm).mi_params;
                assert!(
                    !td.is_null()
                        && (bs as usize) < BLOCK_SIZES_ALL as usize
                        && mr >= 0
                        && mc >= 0
                        && mr < (*mp).mi_rows
                        && mc < (*mp).mi_cols
                        && !(*td).mb.e_mbd.mi.is_null()
                        && !(*(*td).mb.e_mbd.mi).is_null()
                );
                let (xd, ma) = (&raw mut (*td).mb.e_mbd, *(*td).mb.e_mbd.mi);
                if (*ma).uv_mode as i32 == UV_CFL_PRED as i32 && is_cfl_allowed(xd) == 0 {
                    (*ma).uv_mode = UV_DC_PRED as UV_PREDICTION_MODE;
                }
                if dry == 0 && (*ma).skip_txfm == 0 {
                    assert!(!(*cpi).cyclic_refresh.is_null());
                    let mut cn = 0;
                    let sp = av1_get_spatial_seg_pred(
                        cm,
                        xd,
                        &raw mut cn,
                        (*(*cpi).cyclic_refresh).skip_over4x4,
                    );
                    let pm = (*cm).last_frame_seg_map;
                    let ps = if !pm.is_null() {
                        get_segment_id(mp, pm, bs, mr, mc)
                    } else {
                        0
                    };
                    core::update_state_seg_costs(
                        &mut *td,
                        (*ma).segment_id(),
                        sp,
                        cn as usize,
                        (*cm).seg.last_active_segid,
                        ps,
                        av1_get_pred_context_seg_id(xd) as usize,
                    );
                }
            }
            UOp::UpdStateZeroMv(mr, bw, bh, is_inter) => {
                assert!(!td.is_null() && !e.ctx.is_null());
                let mi = &raw const (*e.ctx).mic;
                let mv = (*mi).mv[0].as_mv;
                if core::should_accumulate_zeromv(is_inter, (*mi).ref_frame[0], mv.row, mv.col) {
                    (*td).mb.cnt_zeromv +=
                        core::compute_zeromv_increment((*cm).mi_params.mi_rows, mr, bw, bh);
                }
            }
            UOp::UpdStateMiGridAndQuant(bw, bh, do_q) => {
                assert!(!td.is_null());
                let (xd, mp) = (&raw mut (*td).mb.e_mbd, &raw const (*cm).mi_params);
                let mis = (*mp).mi_stride;
                assert!(
                    !(*xd).mi.is_null()
                        && !(*(*xd).mi).is_null()
                        && !(*mp).mi_grid_base.is_null()
                        && bw >= 0
                        && bh >= 0
                );
                let ma = *(*xd).mi;
                let (cols, rows) = (
                    core::clamp_mi_extent((*xd).mb_to_right_edge, bw),
                    core::clamp_mi_extent((*xd).mb_to_bottom_edge, bh),
                );
                if rows > 0 && cols > 0 {
                    let base_off = (*xd).mi.offset_from((*mp).mi_grid_base);
                    assert!(
                        base_off >= 0
                            && base_off + ((rows - 1) * mis + cols) as isize
                                <= (*mp).mi_grid_size as isize
                    );
                }
                for y in 0..rows {
                    for xi in 0..cols {
                        *(*xd).mi.offset((xi + y * mis) as isize) = ma;
                    }
                }
                if do_q {
                    av1_init_plane_quantizers(
                        cpi,
                        &raw mut (*td).mb,
                        i32::from((*ma).segment_id()),
                        0,
                    );
                }
            }
            UOp::UpdStateInterpCounts => {
                assert!(
                    !td.is_null()
                        && !(*td).counts.is_null()
                        && !(*td).mb.e_mbd.mi.is_null()
                        && !(*(*td).mb.e_mbd.mi).is_null()
                );
                let (xd, ma) = (&raw mut (*td).mb.e_mbd, *(*td).mb.e_mbd.mi);
                for dir in 0..2 {
                    core::update_filter_type_count_step(
                        &mut *(*td).counts,
                        av1_get_pred_context_switchable_interp(xd, dir) as usize,
                        av1_extract_interp_filter((*ma).interp_filters, dir),
                    );
                }
            }
            UOp::UpdStateCopyMvs(mr, mc, bw, bh) => {
                let mp = &raw const (*cm).mi_params;
                assert!(
                    !e.ctx.is_null()
                        && mr >= 0
                        && mc >= 0
                        && mr < (*mp).mi_rows
                        && mc < (*mp).mi_cols
                        && bw >= 0
                        && bh >= 0
                );
                av1_copy_frame_mvs(
                    cm,
                    &raw const (*e.ctx).mic,
                    mr,
                    mc,
                    bw.min((*mp).mi_cols - mc),
                    bh.min((*mp).mi_rows - mr),
                );
            }
            UOp::AdaptiveRdmult(beta) => {
                out = UOut::I32(av1_get_adaptive_rdmult(cpi.cast_mut(), beta))
            }
            UOp::ReadInactiveZone(frm, is_v) => {
                let s = tp_stats(frm);
                out = UOut::OptF64((!s.is_null()).then(|| {
                    if is_v {
                        (*s).inactive_zone_cols
                    } else {
                        (*s).inactive_zone_rows
                    }
                }));
            }
            UOp::SetRbAndGetDeltaQOffset(rb, bd, bq, beta) => {
                (*td).mb.rb = rb;
                out = UOut::I32(av1_get_deltaq_offset(bd, bq, beta));
            }
            UOp::SrcPrep => {
                let (src, lsrc, ti) = (
                    (*cpi).source,
                    (*cpi).last_source,
                    &raw const (*e.tile).tile_info,
                );
                let same = (*lsrc).c2rust_unnamed.c2rust_unnamed.y_width
                    == (*src).c2rust_unnamed.c2rust_unnamed.y_width
                    && (*lsrc).c2rust_unnamed_0.c2rust_unnamed.y_height
                        == (*src).c2rust_unnamed_0.c2rust_unnamed.y_height;
                out = UOut::SrcPrep(
                    same,
                    ((*(*x).e_mbd.cur_buf).flags & YV12_FLAG_HIGHBITDEPTH) != 0,
                    (*ti).mi_row_start,
                    (*ti).mi_col_start,
                    (*src).subsampling_x,
                    (*src).subsampling_y,
                    (*x).content_state_sb,
                    (*x).sb_force_fixed_part,
                );
            }
            UOp::SrcVf(bs, mr, mc) => {
                assert!(
                    (bs as usize) < BLOCK_SIZES_ALL as usize
                        && !(*cpi).source.is_null()
                        && !(*cpi).last_source.is_null()
                        && !ppi.is_null()
                );
                let (src, lsrc) = ((*cpi).source, (*cpi).last_source);
                let (ys, lys) = (
                    (*src).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                    (*lsrc).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                );
                let (bw, bh) = (
                    usize::from(block_size_wide[bs as usize]),
                    usize::from(block_size_high[bs as usize]),
                );
                let ro = usize::try_from(mr)
                    .ok()
                    .and_then(|v| v.checked_mul(4))
                    .expect("SrcVf: mi_row out of range");
                let co = usize::try_from(mc)
                    .ok()
                    .and_then(|v| v.checked_mul(4))
                    .expect("SrcVf: mi_col out of range");
                let src_h = usize::try_from(
                    (*src)
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .y_height
                        .checked_add((*src).border)
                        .unwrap_or(-1),
                )
                .unwrap_or(0);
                let src_w = usize::try_from(
                    (*src)
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .y_width
                        .checked_add((*src).border)
                        .unwrap_or(-1),
                )
                .unwrap_or(0);
                let lsrc_h = usize::try_from(
                    (*lsrc)
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .y_height
                        .checked_add((*lsrc).border)
                        .unwrap_or(-1),
                )
                .unwrap_or(0);
                let lsrc_w = usize::try_from(
                    (*lsrc)
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .y_width
                        .checked_add((*lsrc).border)
                        .unwrap_or(-1),
                )
                .unwrap_or(0);
                assert!(
                    !(*src).c2rust_unnamed_4.c2rust_unnamed.y_buffer.is_null()
                        && !(*lsrc).c2rust_unnamed_4.c2rust_unnamed.y_buffer.is_null()
                        && ys >= 0
                        && lys >= 0
                        && (ys as usize) >= bw
                        && (lys as usize) >= bw
                        && ro
                            .checked_add(bh)
                            .is_some_and(|e| e <= src_h && e <= lsrc_h)
                        && co
                            .checked_add(bw)
                            .is_some_and(|e| e <= src_w && e <= lsrc_w)
                );
                let sy = (*src)
                    .c2rust_unnamed_4
                    .c2rust_unnamed
                    .y_buffer
                    .add((ys as usize) * ro + co);
                let lsy = (*lsrc)
                    .c2rust_unnamed_4
                    .c2rust_unnamed
                    .y_buffer
                    .add((lys as usize) * ro + co);
                let mut sse = 0u32;
                let v = (*ppi).fn_ptr[bs as usize].vf.expect("non-null")(
                    sy,
                    ys,
                    lsy,
                    lys,
                    &raw mut sse,
                );
                out = UOut::U32Pair(v, sse);
            }
            UOp::SrcNeighbors(mr, mc, ha, hl) => {
                let mp = &raw const (*cm).mi_params;
                assert!(
                    !(*mp).mi_grid_base.is_null()
                        && mr >= 0
                        && mc >= 0
                        && mr < (*mp).mi_rows
                        && mc < (*mp).mi_cols
                );
                let gidx = get_mi_grid_idx(mp, mr, mc);
                assert!(gidx >= 0 && gidx < (*mp).mi_grid_size);
                let mi = (*mp).mi_grid_base.offset(gidx as isize);
                let rd = |p: *mut MB_MODE_INFO| {
                    assert!(!p.is_null());
                    ((*p).mode, (*p).mv[0].as_mv)
                };
                out = UOut::Neighbors(
                    ha.then(|| {
                        assert!(gidx >= (*mp).mi_stride);
                        rd(*mi.offset(-((*mp).mi_stride as isize)))
                    }),
                    hl.then(|| {
                        assert!(gidx >= 1);
                        rd(*mi.offset(-1))
                    }),
                );
            }
            UOp::SrcMotionSad(bs, mr, mc, idx) => {
                assert!(
                    (bs as usize) < BLOCK_SIZES_ALL as usize
                        && !(*cpi).source.is_null()
                        && !(*cpi).last_source.is_null()
                        && !ppi.is_null()
                );
                let (src, lsrc, fp) = (
                    (*cpi).source,
                    (*cpi).last_source,
                    &raw const (*ppi).fn_ptr[bs as usize],
                );
                let (ys, lys) = (
                    (*src).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                    (*lsrc).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                );
                let (bw, bh) = (
                    usize::from(block_size_wide[bs as usize]),
                    usize::from(block_size_high[bs as usize]),
                );
                let ro = usize::try_from(mr)
                    .ok()
                    .and_then(|v| v.checked_mul(4))
                    .expect("SrcMotionSad: mi_row out of range");
                let co = usize::try_from(mc)
                    .ok()
                    .and_then(|v| v.checked_mul(4))
                    .expect("SrcMotionSad: mi_col out of range");
                let src_h = usize::try_from(
                    (*src)
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .y_height
                        .checked_add((*src).border)
                        .unwrap_or(-1),
                )
                .unwrap_or(0);
                let src_w = usize::try_from(
                    (*src)
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .y_width
                        .checked_add((*src).border)
                        .unwrap_or(-1),
                )
                .unwrap_or(0);
                let lsrc_h = usize::try_from(
                    (*lsrc)
                        .c2rust_unnamed_0
                        .c2rust_unnamed
                        .y_height
                        .checked_add((*lsrc).border)
                        .unwrap_or(-1),
                )
                .unwrap_or(0);
                let lsrc_w = usize::try_from(
                    (*lsrc)
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .y_width
                        .checked_add((*lsrc).border)
                        .unwrap_or(-1),
                )
                .unwrap_or(0);
                let lbdr = usize::try_from((*lsrc).border).unwrap_or(0);
                assert!(
                    !(*src).c2rust_unnamed_4.c2rust_unnamed.y_buffer.is_null()
                        && !(*lsrc).c2rust_unnamed_4.c2rust_unnamed.y_buffer.is_null()
                        && ys >= 0
                        && lys >= 0
                        && (ys as usize) >= bw
                        && (lys as usize) >= bw
                        && ro.checked_add(bh).is_some_and(|e| e <= src_h)
                        && co.checked_add(bw).is_some_and(|e| e <= src_w)
                        && ro.checked_add(bh + 1).is_some_and(|e| e <= lsrc_h)
                        && co.checked_add(bw + 1).is_some_and(|e| e <= lsrc_w)
                        && ro.saturating_add(lbdr) >= 1
                        && co.saturating_add(lbdr) >= 1
                );
                let sy = (*src)
                    .c2rust_unnamed_4
                    .c2rust_unnamed
                    .y_buffer
                    .add((ys as usize) * ro + co);
                let lsy = (*lsrc)
                    .c2rust_unnamed_4
                    .c2rust_unnamed
                    .y_buffer
                    .add((lys as usize) * ro + co);
                let bsad = if !(*cpi).src_sad_blk_64x64.is_null() {
                    assert!(idx < (*cpi).src_sad_blk_alloc_size as usize);
                    *(*cpi).src_sad_blk_64x64.add(idx) as u32
                } else {
                    (*fp).sdf.expect("non-null")(sy, ys, lsy, lys)
                };
                let pos = [
                    lsy.offset(-(lys as isize)),
                    lsy.offset(-1),
                    lsy.offset(1),
                    lsy.offset(lys as isize),
                ];
                let mut arr = [0u32; 4];
                (*fp).sdx4df.expect("non-null")(sy, ys, pos.as_ptr().cast(), lys, arr.as_mut_ptr());
                out = UOut::MotionSad(bsad, arr);
            }
            UOp::SrcBlendPlane(pl, bs, mi_row, mi_col) => {
                assert!(
                    pl < av1_num_planes(cm) as usize
                        && (bs as usize) < BLOCK_SIZES_ALL as usize
                        && !(*cpi).source.is_null()
                        && !(*cpi).last_source.is_null()
                );
                let (src, lsrc, sp, uv) = (
                    (*cpi).source,
                    (*cpi).last_source,
                    (*cm).seq_params,
                    usize::from(pl != 0),
                );
                let (sx, sy) = if uv == 0 {
                    (0, 0)
                } else {
                    ((*sp).subsampling_x, (*sp).subsampling_y)
                };
                assert!((0..=2).contains(&sx) && (0..=2).contains(&sy));
                let ro = usize::try_from(mi_row)
                    .ok()
                    .and_then(|v| v.checked_shl((2 - sy) as u32))
                    .expect("SrcBlendPlane: mi_row out of range");
                let co = usize::try_from(mi_col)
                    .ok()
                    .and_then(|v| v.checked_shl((2 - sx) as u32))
                    .expect("SrcBlendPlane: mi_col out of range");
                let ph = usize::from(block_size_high[bs as usize]) >> sy;
                let pw = usize::from(block_size_wide[bs as usize]) >> sx;
                let (ss, lss) = (
                    (*src).c2rust_unnamed_3.strides[uv] as isize,
                    (*lsrc).c2rust_unnamed_3.strides[uv] as isize,
                );
                let (src_bw, src_bh) = ((*src).border >> sx, (*src).border >> sy);
                let (lsrc_bw, lsrc_bh) = ((*lsrc).border >> sx, (*lsrc).border >> sy);
                let sh_lim = usize::try_from(
                    (*src).c2rust_unnamed_0.heights[uv]
                        .checked_add(src_bh)
                        .unwrap_or(-1),
                )
                .unwrap_or(0);
                let sw_lim = usize::try_from(
                    (*src).c2rust_unnamed.widths[uv]
                        .checked_add(src_bw)
                        .unwrap_or(-1),
                )
                .unwrap_or(0);
                let lh_lim = usize::try_from(
                    (*lsrc).c2rust_unnamed_0.heights[uv]
                        .checked_add(lsrc_bh)
                        .unwrap_or(-1),
                )
                .unwrap_or(0);
                let lw_lim = usize::try_from(
                    (*lsrc).c2rust_unnamed.widths[uv]
                        .checked_add(lsrc_bw)
                        .unwrap_or(-1),
                )
                .unwrap_or(0);
                assert!(
                    ss >= pw as isize
                        && lss >= pw as isize
                        && ro
                            .checked_add(ph)
                            .is_some_and(|e| e <= sh_lim && e <= lh_lim)
                        && co
                            .checked_add(pw)
                            .is_some_and(|e| e <= sw_lim && e <= lw_lim)
                        && !(*src).c2rust_unnamed_4.buffers[pl].is_null()
                        && !(*lsrc).c2rust_unnamed_4.buffers[pl].is_null()
                );
                let sb = (*src).c2rust_unnamed_4.buffers[pl].add((ss as usize) * ro + co);
                let lb = (*lsrc).c2rust_unnamed_4.buffers[pl].add((lss as usize) * ro + co);
                for i in 0..ph as isize {
                    core::blend_row_avg_u8(
                        ::core::slice::from_raw_parts_mut(sb.offset(i * ss), pw),
                        ::core::slice::from_raw_parts(lb.offset(i * lss), pw),
                    );
                }
            }
            UOp::WriteSrcState(cs, fp) => {
                (*x).content_state_sb = cs;
                (*x).sb_force_fixed_part = fp;
            }
            UOp::ApplyCostUpdates(co, mo, mv, dv) => {
                let (x, xd) = (&raw mut (*td).mb, &raw mut (*td).mb.e_mbd);
                if co {
                    av1_fill_coeff_costs(
                        &raw mut (*x).coeff_costs,
                        (*xd).tile_ctx,
                        av1_num_planes(cm),
                    );
                }
                if mo {
                    av1_fill_mode_rates(cm.cast_mut(), &raw mut (*x).mode_costs, (*xd).tile_ctx);
                }
                if mv {
                    av1_fill_mv_costs(
                        &raw mut (*(*xd).tile_ctx).nmvc,
                        i32::from((*cm).features.cur_frame_force_integer_mv),
                        i32::from((*cm).features.allow_high_precision_mv),
                        (*x).mv_costs,
                    );
                }
                if dv {
                    av1_fill_dv_costs(&raw mut (*(*xd).tile_ctx).ndvc, (*x).dv_costs);
                }
            }
            UOp::ErrorSetjmp => out = UOut::Bool((*(*cm).error).setjmp != 0),
            UOp::AllocSlot(kind) => {
                let sp = (*cm).seq_params;
                let p = match kind {
                    MbAllocKind::SrcDiff(pl) => {
                        assert!(pl < MAX_MB_PLANE as usize);
                        #[cfg(debug_assertions)]
                        crate::platform::c_assert!(
                            (*x).plane[pl].src_diff.is_null(),
                            c"!mb->plane[plane].src_diff",
                            c"upstream/aom/av1/encoder/encodeframe_utils.c",
                            1705,
                            c"av1_alloc_src_diff_buf"
                        );
                        let sz =
                            ::core::mem::size_of::<i16>().wrapping_mul(core::src_diff_buf_elems(
                                pl as i32,
                                (*sp).subsampling_x,
                                (*sp).subsampling_y,
                            ));
                        let ptr = aom_memalign(32, sz);
                        (*x).plane[pl].src_diff = ptr.cast();
                        ptr
                    }
                    MbAllocKind::MbRdRecord => {
                        let ptr = aom_malloc(::core::mem::size_of::<MB_RD_RECORD>());
                        (*x).txfm_search_info.mb_rd_record = ptr.cast();
                        ptr
                    }
                    MbAllocKind::InterModesInfo => {
                        let ptr = aom_malloc(::core::mem::size_of::<inter_modes_info>());
                        (*x).inter_modes_info = ptr.cast();
                        ptr
                    }
                    MbAllocKind::SegMask => {
                        let ptr = aom_memalign(16, 2 * (1 << 7) * (1 << 7));
                        (*x).e_mbd.seg_mask = ptr.cast();
                        ptr
                    }
                    MbAllocKind::WinnerModeStats => {
                        let mwt = (*cpi).sf.winner_mode_sf.multi_winner_mode_type as usize;
                        let sz = (winner_mode_count_allowed[mwt] as usize)
                            .wrapping_mul(::core::mem::size_of::<WinnerModeStats>());
                        let ptr = aom_malloc(sz);
                        (*x).winner_mode_stats = ptr.cast();
                        ptr
                    }
                    MbAllocKind::DqcoeffBuf => {
                        let sz = (1_usize
                            << usize::from(num_pels_log2_lookup[(*sp).sb_size as usize]))
                        .wrapping_mul(::core::mem::size_of::<tran_low_t>());
                        let ptr = aom_memalign(32, sz);
                        (*x).dqcoeff_buf = ptr.cast();
                        ptr
                    }
                };
                out = UOut::Bool(!p.is_null());
            }
            UOp::MemError(s) => {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        s.msg_dbg.as_ptr(),
                        s.file.as_ptr(),
                        s.line,
                    );
                } else {
                    aom_internal_error((*cm).error, AOM_CODEC_MEM_ERROR, s.msg.as_ptr());
                }
            }
            UOp::ReadTwoPassCodedErr(frm) => {
                let s = tp_stats(frm);
                out = UOut::OptF64((!s.is_null()).then(|| (*s).coded_error));
            }
        }
        out
    }
}

// SAFETY: `cpi`, `(*cpi).ppi`, `(*cpi).common.seq_params`, and `x` must point
// to valid initialized structs with `(*cpi).gf_frame_index` in bounds of `gf_group`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_rdmult(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    segment_id: i32,
) -> i32 {
    let (cm, ppi, gf) = (
        &raw const (*cpi).common,
        (*cpi).ppi,
        (*cpi).gf_frame_index as usize,
    );
    let (boost, ld) =
        core::rdmult_boost_and_layer((*ppi).p_rc.gfu_boost, (*ppi).gf_group.layer_depth[gf]);
    let bq = (*cm).quant_params.base_qindex;
    let q = if segment_id >= 0 {
        av1_get_qindex(&raw const (*cm).seg, segment_id, bq)
    } else {
        bq + (*x).rdmult_delta_qindex + (*cm).quant_params.y_dc_delta_q
    };
    av1_compute_rd_mult(
        q,
        (*(*cm).seq_params).bit_depth,
        (*ppi).gf_group.update_type[gf],
        ld,
        boost,
        (*cm).current_frame.frame_type,
        (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
        is_stat_consumption_stage(cpi),
        (*cpi).oxcf.tune_cfg.tuning,
        (*cpi).oxcf.mode,
    )
}

// SAFETY: `cpi`, `(*cpi).ssim_rdmult_scaling_factors`, `errorperbit`, and
// `rdmult` must be valid for the block's SSIM scaling grid.
pub unsafe extern "C-unwind" fn av1_set_ssim_rdmult(
    cpi: *const AV1_COMP,
    errorperbit: *mut i32,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    rdmult: *mut i32,
) {
    core::assert_ssim_tuning((*cpi).oxcf.tune_cfg.tuning as u32);
    let (mp, f) = (
        &raw const (*cpi).common.mi_params,
        (*cpi).ssim_rdmult_scaling_factors,
    );
    *rdmult = core::compute_ssim_rdmult(
        (*mp).mi_rows,
        (*mp).mi_cols,
        bsize,
        mi_row,
        mi_col,
        *rdmult,
        |i| *f.offset(i as isize),
    );
    av1_set_error_per_bit(errorperbit, *rdmult);
}

// SAFETY: `cpi`, `(*cpi).ppi`, `x`, and active TPL stats buffers (when ready)
// must point to valid initialized data.
pub unsafe extern "C-unwind" fn av1_get_cb_rdmult(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let mut e = env::UtilsEnv::new(
        cpi,
        ptr::null(),
        ptr::null_mut(),
        x,
        ptr::null(),
        ptr::null(),
    );
    core::get_cb_rdmult(&mut e, bsize, mi_row, mi_col)
}

// SAFETY: `cpi`, `td`, `(*td).mb.e_mbd.mi`, `ctx` (or handled error jump when
// null), and all mode-info/plane buffers referenced by `td`/`ctx` must be valid.
pub unsafe extern "C-unwind" fn av1_update_state(
    cpi: *const AV1_COMP,
    td: *mut ThreadData,
    ctx: *const PICK_MODE_CONTEXT,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    dry_run: RUN_TYPE,
) {
    let mut e = env::UtilsEnv::new(cpi, ptr::null(), td, ptr::null_mut(), ptr::null(), ctx);
    core::update_state(&mut e, mi_row, mi_col, bsize, dry_run);
}

// SAFETY: `fc` must point to a valid, initialized `FRAME_CONTEXT`.
pub unsafe extern "C-unwind" fn av1_update_inter_mode_stats(
    fc: *mut FRAME_CONTEXT,
    _counts: *mut FRAME_COUNTS,
    mode: PREDICTION_MODE,
    mode_context: i16,
) {
    core::update_inter_mode_stats(&mut *fc, mode, mode_context, |c, s, n| {
        update_cdf(c.as_mut_ptr(), s, n)
    });
}

// SAFETY: `cm`, `xd`, `(*xd).tile_ctx`, and `mbmi` must point to valid
// initialized structs; `above_mi` and `left_mi` may be null if absent.
pub unsafe extern "C-unwind" fn av1_sum_intra_stats(
    cm: *const AV1_COMMON,
    _counts: *mut FRAME_COUNTS,
    xd: *mut MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
    above_mi: *const MB_MODE_INFO,
    left_mi: *const MB_MODE_INFO,
    intraonly: i32,
) {
    let (fc, cr) = ((*xd).tile_ctx, (*xd).is_chroma_ref);
    if intraonly != 0 {
        update_cdf(
            get_y_mode_cdf(fc, above_mi, left_mi),
            (*mbmi).mode as i8,
            INTRA_MODES as i32,
        );
    }
    let pctx = if cr && (*mbmi).mode as i32 == DC_PRED as i32 {
        av1_get_palette_mode_ctx(xd) as usize
    } else {
        0
    };
    core::sum_intra_stats(
        &mut *fc,
        &*mbmi,
        intraonly != 0,
        av1_filter_intra_allowed(cm, mbmi) != 0,
        cr,
        if cr { is_cfl_allowed(xd) } else { 0 },
        (*cm).features.allow_screen_content_tools,
        pctx,
        |c, s, n| update_cdf(c.as_mut_ptr(), s, n),
    );
}

// SAFETY: `x` and `ctx` must be valid, with all context buffers in `(*x).e_mbd`
// and `ctx` covering the `bsize` region at `(mi_row, mi_col)` for `num_planes`.
pub unsafe extern "C-unwind" fn av1_restore_context(
    x: *mut MACROBLOCK,
    ctx: *const RD_SEARCH_MACROBLOCK_CONTEXT,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    num_planes: i32,
) {
    let (xd, mw, mh, np) = (
        &raw mut (*x).e_mbd,
        usize::from(mi_size_wide[bsize as usize]),
        usize::from(mi_size_high[bsize as usize]),
        num_planes as usize,
    );
    let ae = ::core::array::from_fn(|p| {
        let (sx, len) = if p < np {
            (
                (*xd).plane[p].subsampling_x,
                mw >> (*xd).plane[p].subsampling_x,
            )
        } else {
            (0, 0)
        };
        if len > 0 {
            ::core::slice::from_raw_parts_mut(
                (*xd).above_entropy_context[p].offset((mi_col >> sx) as isize),
                len,
            )
        } else {
            &mut []
        }
    });
    core::restore_context_slices(
        &mut *xd,
        &*ctx,
        mi_row,
        bsize,
        np,
        ae,
        ::core::slice::from_raw_parts_mut(
            (*xd).above_partition_context.offset(mi_col as isize),
            mw,
        ),
        ::core::slice::from_raw_parts_mut((*ctx).p_ta, mw),
        ::core::slice::from_raw_parts_mut((*ctx).p_tl, mh),
    );
}

// SAFETY: `x` and `ctx` must be valid, with all context buffers in `(*x).e_mbd`
// and `ctx` covering the `bsize` region at `(mi_row, mi_col)` for `num_planes`.
pub unsafe extern "C-unwind" fn av1_save_context(
    x: *const MACROBLOCK,
    ctx: *mut RD_SEARCH_MACROBLOCK_CONTEXT,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    num_planes: i32,
) {
    let (xd, mw, mh, np) = (
        &raw const (*x).e_mbd,
        usize::from(mi_size_wide[bsize as usize]),
        usize::from(mi_size_high[bsize as usize]),
        num_planes as usize,
    );
    let ae = ::core::array::from_fn(|p| {
        let (sx, len) = if p < np {
            (
                (*xd).plane[p].subsampling_x,
                mw >> (*xd).plane[p].subsampling_x,
            )
        } else {
            (0, 0)
        };
        if len > 0 {
            ::core::slice::from_raw_parts(
                (*xd).above_entropy_context[p].offset((mi_col >> sx) as isize),
                len,
            )
        } else {
            &[]
        }
    });
    core::save_context_slices(
        &*xd,
        &mut *ctx,
        mi_row,
        bsize,
        np,
        ae,
        ::core::slice::from_raw_parts((*xd).above_partition_context.offset(mi_col as isize), mw),
        ::core::slice::from_raw_parts((*xd).above_txfm_context, mw),
        ::core::slice::from_raw_parts((*xd).left_txfm_context, mh),
    );
}

// SAFETY: `cpi`, `tile`, `mib`, and `(*cpi).common.mi_params` (`mi_alloc`)
// must be valid for the superblock at `(mi_row, mi_col)`.
pub unsafe extern "C-unwind" fn av1_set_fixed_partitioning(
    cpi: *mut AV1_COMP,
    tile: *const TileInfo,
    mib: *mut *mut MB_MODE_INFO,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) {
    let mp = &raw const (*cpi).common.mi_params;
    let ul = (*mp)
        .mi_alloc
        .offset(get_alloc_mi_idx(mp, mi_row, mi_col) as isize);
    core::run_fixed_partitioning(
        (*(*cpi).common.seq_params).mib_size,
        (*tile).mi_row_end - mi_row,
        (*tile).mi_col_end - mi_col,
        (*mp).mi_alloc_bsize,
        bsize,
        |r, c, bs| {
            let cell = ul.offset(get_alloc_mi_idx(mp, r, c) as isize);
            *mib.offset(get_mi_grid_idx(mp, r, c) as isize) = cell;
            (*cell).bsize = bs;
        },
    );
}

// SAFETY: `cm` and its `mi_params` grid must be valid for `(mi_row, mi_col)`.
pub unsafe extern "C-unwind" fn av1_is_leaf_split_partition(
    cm: *mut AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) -> i32 {
    core::is_leaf_split_partition(
        (*cm).mi_params.mi_rows,
        (*cm).mi_params.mi_cols,
        mi_row,
        mi_col,
        bsize,
        |r, c, s| get_partition(cm, r, c, s),
    )
}

// SAFETY: `cpi`, `(*cpi).ppi`, and active TPL stats buffers (when ready) must
// point to valid initialized data.
pub unsafe extern "C-unwind" fn av1_get_rdmult_delta(
    cpi: *mut AV1_COMP,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    orig_rdmult: i32,
) -> i32 {
    let mut e = env::UtilsEnv::new(
        cpi,
        ptr::null(),
        ptr::null_mut(),
        ptr::null_mut(),
        ptr::null(),
        ptr::null(),
    );
    core::get_rdmult_delta(&mut e, bsize, mi_row, mi_col, orig_rdmult)
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid initialized pointers.
pub unsafe extern "C-unwind" fn av1_active_h_edge(
    cpi: *const AV1_COMP,
    mi_row: i32,
    mi_step: i32,
) -> i32 {
    let mut e = env::UtilsEnv::new(
        cpi,
        ptr::null(),
        ptr::null_mut(),
        ptr::null_mut(),
        ptr::null(),
        ptr::null(),
    );
    core::active_edge(&mut e, mi_row, mi_step, false)
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid initialized pointers.
pub unsafe extern "C-unwind" fn av1_active_v_edge(
    cpi: *const AV1_COMP,
    mi_col: i32,
    mi_step: i32,
) -> i32 {
    let mut e = env::UtilsEnv::new(
        cpi,
        ptr::null(),
        ptr::null_mut(),
        ptr::null_mut(),
        ptr::null(),
        ptr::null(),
    );
    core::active_edge(&mut e, mi_col, mi_step, true)
}

// SAFETY: `cpi`, `(*cpi).ppi`, `sb_enc`, and active TPL stats buffers (when
// ready) must be valid initialized pointers.
pub unsafe extern "C-unwind" fn av1_get_tpl_stats_sb(
    cpi: *mut AV1_COMP,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    sb_enc: *mut SuperBlockEnc,
) {
    let mut e = env::UtilsEnv::new(
        cpi,
        ptr::null(),
        ptr::null_mut(),
        ptr::null_mut(),
        ptr::null(),
        ptr::null(),
    );
    core::get_tpl_stats_sb(&mut e, bsize, mi_row, mi_col, &mut *sb_enc);
}

// SAFETY: `cpi`, `(*cpi).ppi`, `td`, and active TPL stats buffers must be valid;
// `delta_dist` may be null or a valid writable pointer.
pub unsafe extern "C-unwind" fn av1_get_q_for_deltaq_objective(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    delta_dist: *mut i64,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let mut e = env::UtilsEnv::new(
        cpi,
        ptr::null(),
        td,
        ptr::null_mut(),
        ptr::null(),
        ptr::null(),
    );
    core::get_q_for_deltaq_objective(
        &mut e,
        (!delta_dist.is_null()).then(|| &mut *delta_dist),
        bsize,
        mi_row,
        mi_col,
    )
}

// SAFETY: `cpi` and `(*cpi).common.seq_params` must be valid initialized pointers.
pub unsafe extern "C-unwind" fn av1_get_q_for_hdr(
    cpi: *mut AV1_COMP,
    _x: *mut MACROBLOCK,
    _bsize: BLOCK_SIZE,
    _mi_row: i32,
    _mi_col: i32,
) -> i32 {
    let cm = &raw const (*cpi).common;
    core::assert_hdr_10bit((*(*cm).seq_params).bit_depth);
    (*cm).quant_params.base_qindex
}

// SAFETY: `sms_tree` may be null or a valid `SIMPLE_MOTION_DATA_TREE` node
// whose `split` children are null or valid nodes down to `BLOCK_4X4`.
pub unsafe extern "C-unwind" fn av1_reset_simple_motion_tree_partition(
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    bsize: BLOCK_SIZE,
) {
    if sms_tree.is_null() {
        return;
    }
    (*sms_tree).partitioning = PARTITION_NONE as PARTITION_TYPE;
    if bsize as i32 >= BLOCK_8X8 as i32 {
        let sub = get_partition_subsize(bsize, PARTITION_SPLIT as PARTITION_TYPE);
        for c in (*sms_tree).split {
            av1_reset_simple_motion_tree_partition(c, sub);
        }
    }
}

// SAFETY: `x` must point to a valid `MACROBLOCK` with initialized
// `picked_ref_frames_mask`.
pub unsafe extern "C-unwind" fn av1_update_picked_ref_frames_mask(
    x: *mut MACROBLOCK,
    ref_type: i32,
    bsize: BLOCK_SIZE,
    mib_size: i32,
    mi_row: i32,
    mi_col: i32,
) {
    core::update_picked_ref_frames_mask(
        &mut (*x).picked_ref_frames_mask,
        ref_type,
        bsize,
        mib_size,
        mi_row,
        mi_col,
    );
}

// SAFETY: `ctx_left` and `ctx_tr` must point to valid, initialized
// `FRAME_CONTEXT` structs (`ctx_left` writable, `ctx_tr` readable).
pub unsafe extern "C-unwind" fn av1_avg_cdf_symbols(
    ctx_left: *mut FRAME_CONTEXT,
    ctx_tr: *mut FRAME_CONTEXT,
    wt_left: i32,
    wt_tr: i32,
) {
    if ctx_left != ctx_tr {
        core::avg_cdf_symbols(&mut *ctx_left, &*ctx_tr, wt_left, wt_tr);
    }
}

// SAFETY: `cpi`, `(*cpi).source`, `(*cpi).last_source`, `x`, and `tile_data`
// must be valid for the superblock at `(mi_row, mi_col)`; `source` and
// `last_source` must not alias when RTC temporal filtering blends pixels.
pub unsafe extern "C-unwind" fn av1_source_content_sb(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    tile_data: *mut TileDataEnc,
    mi_row: i32,
    mi_col: i32,
) {
    let mut e = env::UtilsEnv::new(cpi, ptr::null(), ptr::null_mut(), x, tile_data, ptr::null());
    core::source_content_sb(&mut e, mi_row, mi_col);
}

// SAFETY: `mi_params` and its `mi_grid_base`, `tx_type_map`, and `mi_alloc`
// arrays must be valid and writable for the superblock at `(mi_row, mi_col)`.
pub unsafe extern "C-unwind" fn av1_reset_mbmi(
    mi_params: *mut CommonModeInfoParams,
    sb_size: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) {
    core::run_reset_mbmi(
        sb_size,
        (*mi_params).mi_alloc_bsize,
        (*mi_params).mi_alloc_stride,
        (*mi_params).mi_stride,
        mi_col,
        |c| get_mi_grid_idx(mi_params, 0, c),
        |r, n, an| {
            let gi = get_mi_grid_idx(mi_params, mi_row + r, mi_col) as isize;
            ptr::write_bytes((*mi_params).mi_grid_base.offset(gi), 0, n);
            ptr::write_bytes((*mi_params).tx_type_map.offset(gi), 0, n);
            if let Some(a) = an {
                ptr::write_bytes(
                    (*mi_params)
                        .mi_alloc
                        .offset(get_alloc_mi_idx(mi_params, mi_row + r, mi_col) as isize),
                    0,
                    a,
                );
            }
        },
    );
}

// SAFETY: `sb_fp_stats`, `cpi`, `td`, and `tile_data` must point to valid
// initialized encoder state for the superblock at `(mi_row, mi_col)`.
pub unsafe extern "C-unwind" fn av1_backup_sb_state(
    sb_fp_stats: *mut SB_FIRST_PASS_STATS,
    cpi: *const AV1_COMP,
    td: *mut ThreadData,
    tile_data: *const TileDataEnc,
    mi_row: i32,
    mi_col: i32,
) {
    let (x, cm, xd) = (
        &raw mut (*td).mb,
        &raw const (*cpi).common,
        &raw mut (*td).mb.e_mbd,
    );
    (*xd).above_txfm_context = (*(*cm)
        .above_contexts
        .txfm
        .offset((*tile_data).tile_info.tile_row as isize))
    .offset(mi_col as isize);
    (*xd).left_txfm_context = (&raw mut (*xd).left_txfm_context_buffer)
        .cast::<TXFM_CONTEXT>()
        .offset((mi_row & MAX_MIB_MASK) as isize);
    av1_save_context(
        x,
        &raw mut (*sb_fp_stats).x_ctx,
        mi_row,
        mi_col,
        (*(*cm).seq_params).sb_size,
        av1_num_planes(cm),
    );
    let rd_m = ((*cpi).sf.inter_sf.inter_mode_rd_model_estimation == 1)
        .then(|| &(*tile_data).inter_mode_rd_models);
    let q = (*(*cm).mi_params.mi_alloc.offset(get_alloc_mi_idx(
        &raw const (*cm).mi_params,
        mi_row,
        mi_col,
    ) as isize))
    .current_qindex;
    core::backup_sb_state_fields(&mut *sb_fp_stats, &*td, &*(*td).counts, rd_m, q);
}

// SAFETY: `sb_fp_stats`, `cpi`, `td`, and `tile_data` must point to valid
// initialized encoder state for the superblock at `(mi_row, mi_col)`.
pub unsafe extern "C-unwind" fn av1_restore_sb_state(
    sb_fp_stats: *const SB_FIRST_PASS_STATS,
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    mi_row: i32,
    mi_col: i32,
) {
    let cm = &raw const (*cpi).common;
    av1_restore_context(
        &raw mut (*td).mb,
        &raw const (*sb_fp_stats).x_ctx,
        mi_row,
        mi_col,
        (*(*cm).seq_params).sb_size,
        av1_num_planes(cm),
    );
    let rd_m = ((*cpi).sf.inter_sf.inter_mode_rd_model_estimation == 1)
        .then(|| &mut (*tile_data).inter_mode_rd_models);
    let q = core::restore_sb_state_fields(&*sb_fp_stats, &mut *td, &mut *(*td).counts, rd_m);
    (*(*cm)
        .mi_params
        .mi_alloc
        .offset(get_alloc_mi_idx(&raw const (*cm).mi_params, mi_row, mi_col) as isize))
    .current_qindex = q;
}

// SAFETY: `cpi`, `td`, `(*td).mb.e_mbd.tile_ctx`, and `tile_info` must point
// to valid initialized encoder state.
pub unsafe extern "C-unwind" fn av1_set_cost_upd_freq(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_info: *const TileInfo,
    mi_row: i32,
    mi_col: i32,
) {
    let mut e = env::UtilsEnv::new(
        cpi,
        ptr::null(),
        td,
        ptr::null_mut(),
        ptr::null(),
        ptr::null(),
    );
    core::set_cost_upd_freq(&mut e, &*tile_info, mi_row, mi_col);
}

// SAFETY: `mb` must point to a valid `macroblock` whose `plane[0..num_planes].src_diff`
// pointers were allocated by `aom_memalign` or are null.
pub unsafe extern "C-unwind" fn av1_dealloc_src_diff_buf(mb: *mut macroblock, num_planes: i32) {
    for p in 0..num_planes as usize {
        aom_free((*mb).plane[p].src_diff.cast());
        (*mb).plane[p].src_diff = ptr::null_mut();
    }
}

// SAFETY: `cm`, `(*cm).seq_params`, `(*cm).error` (with active setjmp), and
// `mb` must be valid initialized pointers.
pub unsafe extern "C-unwind" fn av1_alloc_src_diff_buf(cm: *const AV1Common, mb: *mut macroblock) {
    let (cm, sp) = (cm as *const AV1_COMMON, (*cm).seq_params);
    let mut e = env::UtilsEnv::new(
        ptr::null(),
        cm,
        ptr::null_mut(),
        mb as *mut MACROBLOCK,
        ptr::null(),
        ptr::null(),
    );
    core::alloc_src_diff_planes(
        &mut e,
        av1_num_planes(cm),
        (*sp).subsampling_x,
        (*sp).subsampling_y,
    );
}

// SAFETY: `cpi`, `(*cpi).common.error` (with active setjmp), `(*cpi).common.seq_params`,
// and `mb` must be valid initialized pointers.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_alloc_mb_data(
    cpi: *const AV1_COMP,
    mb: *mut macroblock,
) {
    let mut e = env::UtilsEnv::new(
        cpi,
        ptr::null(),
        ptr::null_mut(),
        mb as *mut MACROBLOCK,
        ptr::null(),
        ptr::null(),
    );
    core::alloc_mb_data(&mut e);
}

// SAFETY: `blk_params` must point to an initialized `PartitionBlkParams`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_blk_has_rows_and_cols(
    blk_params: *const PartitionBlkParams,
) -> bool {
    core::blk_has_rows_and_cols((*blk_params).has_rows, (*blk_params).has_cols)
}

// SAFETY: `mb` must point to a valid `macroblock` whose sub-buffers were
// allocated by `av1_alloc_mb_data` (or are null).
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_dealloc_mb_data(mb: *mut macroblock, num_planes: i32) {
    aom_free((*mb).txfm_search_info.mb_rd_record.cast());
    (*mb).txfm_search_info.mb_rd_record = ptr::null_mut();
    aom_free((*mb).inter_modes_info.cast());
    (*mb).inter_modes_info = ptr::null_mut();
    av1_dealloc_src_diff_buf(mb, num_planes);
    aom_free((*mb).e_mbd.seg_mask.cast());
    (*mb).e_mbd.seg_mask = ptr::null_mut();
    aom_free((*mb).winner_mode_stats.cast());
    (*mb).winner_mode_stats = ptr::null_mut();
    aom_free((*mb).dqcoeff_buf.cast());
    (*mb).dqcoeff_buf = ptr::null_mut();
}

// SAFETY: `blk_params` and `mi_params` must point to valid initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_is_whole_blk_in_frame(
    blk_params: *const PartitionBlkParams,
    mi_params: *const CommonModeInfoParams,
) -> bool {
    core::is_whole_blk_in_frame(
        (*blk_params).mi_row,
        (*blk_params).mi_col,
        (*blk_params).bsize,
        (*mi_params).mi_rows,
        (*mi_params).mi_cols,
    )
}

// SAFETY: `cpi`, `ref_frame_flags`, and `ref_display_order_hint` (at least
// `INTER_REFS_PER_FRAME` readable entries) must be valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn enforce_max_ref_frames(
    cpi: *mut AV1_COMP,
    ref_frame_flags: *mut i32,
    ref_display_order_hint: *const u32,
    cur_frame_display_index: u32,
) {
    let hints: &[u32; INTER_REFS_PER_FRAME as usize] =
        &*(ref_display_order_hint as *const [u32; INTER_REFS_PER_FRAME as usize]);
    let mut e = env::UtilsEnv::new(
        cpi,
        ptr::null(),
        ptr::null_mut(),
        ptr::null_mut(),
        ptr::null(),
        ptr::null(),
    );
    core::enforce_max_ref_frames_entry(
        &mut e,
        &mut *ref_frame_flags,
        hints,
        cur_frame_display_index,
    );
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

    #[test]
    #[should_panic]
    fn src_vf_rejects_wrapping_mi_row() {
        // B5 Rule A Miri regression: `mr = 0x3FFF_FFF0` wraps `mr << 2` in i32
        // to `-64`; checked unsigned arithmetic must reject it cleanly.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut ppi: Box<AV1_PRIMARY> = Box::new(::core::mem::zeroed());
            let mut src: Box<YV12_BUFFER_CONFIG> = Box::new(::core::mem::zeroed());
            let mut lsrc: Box<YV12_BUFFER_CONFIG> = Box::new(::core::mem::zeroed());
            let mut buf = [0_u8; 64 * 64];
            src.c2rust_unnamed.c2rust_unnamed.y_width = 64;
            src.c2rust_unnamed_0.c2rust_unnamed.y_height = 64;
            src.c2rust_unnamed_3.c2rust_unnamed.y_stride = 64;
            src.c2rust_unnamed_4.c2rust_unnamed.y_buffer = buf.as_mut_ptr();
            lsrc.c2rust_unnamed.c2rust_unnamed.y_width = 64;
            lsrc.c2rust_unnamed_0.c2rust_unnamed.y_height = 64;
            lsrc.c2rust_unnamed_3.c2rust_unnamed.y_stride = 64;
            lsrc.c2rust_unnamed_4.c2rust_unnamed.y_buffer = buf.as_mut_ptr();

            let mut cpi: Box<AV1_COMP> = Box::new(::core::mem::zeroed());
            cpi.ppi = &raw mut *ppi;
            cpi.source = &raw mut *src;
            cpi.last_source = &raw mut *lsrc;

            let mut env = super::env::UtilsEnv::new(
                &raw mut *cpi,
                ::core::ptr::null(),
                ::core::ptr::null_mut(),
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
                ::core::ptr::null(),
            );
            env.op(super::env::UOp::SrcVf(BLOCK_16X16, 0x3FFF_FFF0, 0));
        }
    }

    #[test]
    #[should_panic]
    fn upd_state_cyclic_refresh_rejects_negative_mi_row() {
        // B5 Rule A Miri regression: negative `mr` must panic before reaching
        // `av1_cyclic_refresh_update_segment`.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut cpi: Box<AV1_COMP> = Box::new(::core::mem::zeroed());
            cpi.common.mi_params.mi_rows = 16;
            cpi.common.mi_params.mi_cols = 16;
            let mut td: Box<ThreadData> = Box::new(::core::mem::zeroed());
            let mut mi_val: MB_MODE_INFO = ::core::mem::zeroed();
            let mut mi_ptr: *mut MB_MODE_INFO = &raw mut mi_val;
            td.mb.e_mbd.mi = &raw mut mi_ptr;
            let ctx: Box<PICK_MODE_CONTEXT> = Box::new(::core::mem::zeroed());

            let mut env = super::env::UtilsEnv::new(
                &raw mut *cpi,
                ::core::ptr::null(),
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
                &raw const *ctx,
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
    #[should_panic]
    fn upd_state_cfl_and_seg_costs_rejects_negative_mi_row() {
        // B5 Rule A Miri regression: negative `mr` must panic before calling
        // `get_segment_id`.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut cpi: Box<AV1_COMP> = Box::new(::core::mem::zeroed());
            cpi.common.mi_params.mi_rows = 16;
            cpi.common.mi_params.mi_cols = 16;
            let mut td: Box<ThreadData> = Box::new(::core::mem::zeroed());
            let mut mi_val: MB_MODE_INFO = ::core::mem::zeroed();
            let mut mi_ptr: *mut MB_MODE_INFO = &raw mut mi_val;
            td.mb.e_mbd.mi = &raw mut mi_ptr;

            let mut env = super::env::UtilsEnv::new(
                &raw mut *cpi,
                ::core::ptr::null(),
                &raw mut *td,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
                ::core::ptr::null(),
            );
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
            let mut ppi: Box<AV1_PRIMARY> = Box::new(::core::mem::zeroed());
            ppi.tpl_data.ready = 1;
            ppi.gf_group.size = 101;
            ppi.gf_group.update_type[100] = LF_UPDATE as u8;

            let mut cpi: Box<AV1_COMP> = Box::new(::core::mem::zeroed());
            cpi.ppi = &raw mut *ppi;
            cpi.common.seq_params = &raw mut seq;
            cpi.common.current_frame.frame_type = INTER_FRAME as u8;
            cpi.oxcf.algo_cfg.enable_tpl_model = true;
            cpi.gf_frame_index = 100;

            let mut env = super::env::UtilsEnv::new(
                &raw mut *cpi,
                ::core::ptr::null(),
                ::core::ptr::null_mut(),
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
                ::core::ptr::null(),
            );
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
    #[should_panic]
    fn is_tpl_eligible_panics_on_null_ppi() {
        // B5 Rule A Miri regression: `IsTplEligible` must panic cleanly when
        // `cpi.ppi` is null.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut cpi: Box<AV1_COMP> = Box::new(::core::mem::zeroed());
            let mut env = super::env::UtilsEnv::new(
                &raw mut *cpi,
                ::core::ptr::null(),
                ::core::ptr::null_mut(),
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
                ::core::ptr::null(),
            );
            env.op(super::env::UOp::IsTplEligible(0));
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

            let mut ppi: Box<AV1_PRIMARY> = Box::new(::core::mem::zeroed());
            ppi.twopass.stats_buf_ctx = &raw mut sbc;

            let mut cpi: Box<AV1_COMP> = Box::new(::core::mem::zeroed());
            cpi.ppi = &raw mut *ppi;

            let mut env = super::env::UtilsEnv::new(
                &raw mut *cpi,
                ::core::ptr::null(),
                ::core::ptr::null_mut(),
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
                ::core::ptr::null(),
            );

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
            let mut env_null = super::env::UtilsEnv::new(
                &raw mut *cpi,
                ::core::ptr::null(),
                ::core::ptr::null_mut(),
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
                ::core::ptr::null(),
            );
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
}
