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

use ::core::ffi::{c_char, c_void};
use ::core::ptr;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::prob::update_cdf;
use crate::aom_mem::aom_mem::{aom_free, aom_malloc, aom_memalign};
use crate::av1::common::av1_common_int::{
    av1_num_planes, frame_is_intra_only, get_alloc_mi_idx, get_mi_grid_idx, get_partition,
    get_y_mode_cdf,
};
use crate::av1::common::blockd::{
    av1_allow_palette, get_partition_subsize, get_uv_mode, is_inter_block,
};
use crate::av1::common::cfl::is_cfl_allowed;
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, mi_size_high, mi_size_wide, num_pels_log2_lookup,
    size_group_lookup,
};
use crate::av1::common::filter::av1_extract_interp_filter;
use crate::av1::common::mvref_common::{av1_copy_frame_mvs, av1_ref_frame_type};
use crate::av1::common::pred_common::{
    av1_get_palette_bsize_ctx, av1_get_palette_mode_ctx, av1_get_pred_context_seg_id,
    av1_get_pred_context_switchable_interp, av1_get_spatial_seg_pred, get_segment_id,
};
use crate::av1::common::quant_common::{av1_ac_quant_QTX, av1_dc_quant_QTX, av1_get_qindex};
use crate::av1::common::reconintra::{
    av1_allow_intrabc, av1_filter_intra_allowed, av1_is_directional_mode, av1_use_angle_delta,
};
use crate::av1::encoder::aq_cyclicrefresh::av1_cyclic_refresh_update_segment;
use crate::av1::encoder::av1_quantize::av1_init_plane_quantizers;
use crate::av1::encoder::bitstream::av1_neg_interleave;
use crate::av1::encoder::encoder::{
    get_frame_update_type, is_frame_tpl_eligible, is_stat_consumption_stage,
    is_stat_consumption_stage_twopass, is_stat_generation_stage,
};
use crate::av1::encoder::rd::{
    av1_compute_rd_mult, av1_fill_coeff_costs, av1_fill_dv_costs, av1_fill_mode_rates,
    av1_fill_mv_costs, av1_get_adaptive_rdmult, av1_get_deltaq_offset, av1_set_error_per_bit,
};
use crate::av1::encoder::rdopt_utils::winner_mode_count_allowed;
use crate::av1::encoder::tpl_model::av1_tpl_stats_ready;
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::av1::common::common_data::{mi_size_high, mi_size_wide};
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
}

// SAFETY: `cpi`, `(*cpi).ppi`, `(*cpi).common.seq_params`, and `x` must point
// to valid initialized structs with `(*cpi).gf_frame_index` in bounds of `gf_group`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_rdmult(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    segment_id: i32,
) -> i32 {
    let cm = &raw const (*cpi).common;
    let ppi = (*cpi).ppi;
    let gf_idx = (*cpi).gf_frame_index as usize;
    let (boost_index, layer_depth) =
        core::rdmult_boost_and_layer((*ppi).p_rc.gfu_boost, (*ppi).gf_group.layer_depth[gf_idx]);
    let qindex = if segment_id >= 0 {
        av1_get_qindex(
            &raw const (*cm).seg,
            segment_id,
            (*cm).quant_params.base_qindex,
        )
    } else {
        (*cm).quant_params.base_qindex + (*x).rdmult_delta_qindex + (*cm).quant_params.y_dc_delta_q
    };
    av1_compute_rd_mult(
        qindex,
        (*(*cm).seq_params).bit_depth,
        (*ppi).gf_group.update_type[gf_idx],
        layer_depth,
        boost_index,
        (*cm).current_frame.frame_type,
        (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
        is_stat_consumption_stage(cpi),
        (*cpi).oxcf.tune_cfg.tuning,
        (*cpi).oxcf.mode,
    )
}

// SAFETY: `p` and `(*p).stats_buf_ctx` must be valid, with `stats_in_start`
// and `stats_in_end` bounding the same stats allocation.
#[inline]
pub(crate) unsafe extern "C-unwind" fn read_one_frame_stats(
    p: *const TWO_PASS,
    frm: i32,
) -> *const FIRSTPASS_STATS {
    c_assert!(
        frm >= 0,
        c"frm >= 0",
        c"upstream/aom/av1/encoder/encodeframe_utils.h",
        331,
        c"read_one_frame_stats"
    );
    let ctx = (*p).stats_buf_ctx;
    if frm < 0 || (*ctx).stats_in_start.offset(frm as isize) > (*ctx).stats_in_end {
        return ptr::null();
    }
    (*ctx).stats_in_start.offset(frm as isize)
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
    let tuning = (*cpi).oxcf.tune_cfg.tuning as u32;
    c_assert!(
        tuning == AOM_TUNE_SSIM as u32
            || tuning == AOM_TUNE_IQ as u32
            || tuning == AOM_TUNE_SSIMULACRA2 as u32,
        c"cpi->oxcf.tune_cfg.tuning == AOM_TUNE_SSIM || cpi->oxcf.tune_cfg.tuning == AOM_TUNE_IQ || cpi->oxcf.tune_cfg.tuning == AOM_TUNE_SSIMULACRA2",
        c"upstream/aom/av1/encoder/encodeframe_utils.c",
        53,
        c"av1_set_ssim_rdmult"
    );
    let factors = (*cpi).ssim_rdmult_scaling_factors;
    let new_rdmult = core::compute_ssim_rdmult(
        (*cpi).common.mi_params.mi_rows,
        (*cpi).common.mi_params.mi_cols,
        bsize,
        mi_row,
        mi_col,
        *rdmult,
        |idx| *factors.offset(idx as isize),
    );
    *rdmult = new_rdmult;
    av1_set_error_per_bit(errorperbit, new_rdmult);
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
    let cm = &raw const (*cpi).common;
    let ppi = (*cpi).ppi;
    c_assert!(
        !((*ppi).gf_group.size > 0) || ((*cpi).gf_frame_index as i32) < (*ppi).gf_group.size,
        c"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)",
        c"upstream/aom/av1/encoder/encodeframe_utils.c",
        98,
        c"av1_get_cb_rdmult"
    );
    let tpl_idx = (*cpi).gf_frame_index as i32;
    let deltaq_rdmult = set_rdmult(cpi, x, -1);
    if av1_tpl_stats_ready(&raw mut (*ppi).tpl_data, tpl_idx) == 0
        || i32::from((*cm).superres_scale_denominator) != SCALE_NUMERATOR
        || (*cpi).oxcf.q_cfg.aq_mode as i32 != NO_AQ as i32
        || (*x).rb == 0.0_f64
    {
        return deltaq_rdmult;
    }
    let tpl_data = &raw const (*ppi).tpl_data;
    let tpl_frame = (*tpl_data).tpl_frame.offset(tpl_idx as isize);
    let tpl_stats = (*tpl_frame).tpl_stats_ptr;
    core::compute_cb_rdmult(
        deltaq_rdmult,
        (*x).rb,
        (*cm).mi_params.mi_rows,
        (*cm).mi_params.mi_cols,
        bsize,
        mi_row,
        mi_col,
        (*tpl_frame).stride,
        (*tpl_data).tpl_stats_block_mis_log2,
        (*tpl_frame).base_rdmult,
        |pos| {
            let s = tpl_stats.offset(pos as isize);
            core::TplRdSample {
                srcrf_dist: (*s).srcrf_dist,
                srcrf_sse: (*s).srcrf_sse,
                srcrf_rate: (*s).srcrf_rate,
                recrf_dist: (*s).recrf_dist,
                mc_dep_rate: (*s).mc_dep_rate,
                mc_dep_dist: (*s).mc_dep_dist,
            }
        },
    )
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
    let cm = &raw const (*cpi).common;
    let mi_params = &raw const (*cm).mi_params;
    let num_planes = av1_num_planes(cm);
    let x = &raw mut (*td).mb;
    let xd = &raw mut (*x).e_mbd;
    if ctx.is_null() {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            b"ctx is NULL in av1_update_state: %d %d %d %d %d %d \n\0" as *const u8
                as *const c_char,
            (*cm).current_frame.frame_type as i32,
            (*cm).width,
            (*cm).height,
            mi_col,
            mi_row,
            bsize as i32,
        );
    }
    let mi = &raw const (*ctx).mic;
    if mi.is_null() {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            b"mi is NULL in av1_update_state: %d %d %d %d %d %d \n\0" as *const u8 as *const c_char,
            (*cm).current_frame.frame_type as i32,
            (*cm).width,
            (*cm).height,
            mi_col,
            mi_row,
            bsize as i32,
        );
    }

    let mi_addr = *(*xd).mi;
    let seg = &raw const (*cm).seg;
    c_assert!(
        (bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/encoder/encodeframe_utils.c",
        202,
        c"av1_update_state"
    );
    c_assert!(
        (*mi).bsize as i32 == bsize as i32,
        c"mi->bsize == bsize",
        c"upstream/aom/av1/encoder/encodeframe_utils.c",
        203,
        c"av1_update_state"
    );

    let bw = i32::from(mi_size_wide[bsize as usize]);
    let bh = i32::from(mi_size_high[bsize as usize]);
    let mis = (*mi_params).mi_stride;
    let txfm_info = &raw mut (*x).txfm_search_info;

    *mi_addr = *mi;
    let ref_frame_type = av1_ref_frame_type((&raw const (*ctx).mic.ref_frame).cast()) as usize;
    let mbmi_ext = &raw mut (*x).mbmi_ext;
    let mbmi_ext_best = &raw const (*ctx).mbmi_ext_best;
    (*mbmi_ext).ref_mv_stack[ref_frame_type] = (*mbmi_ext_best).ref_mv_stack;
    (*mbmi_ext).weight[ref_frame_type] = (*mbmi_ext_best).weight;
    (*mbmi_ext).mode_context[ref_frame_type] = (*mbmi_ext_best).mode_context;
    (*mbmi_ext).ref_mv_count[ref_frame_type] = (*mbmi_ext_best).ref_mv_count;
    (*mbmi_ext).global_mvs = (*mbmi_ext_best).global_mvs;

    (*txfm_info).skip_txfm = (*ctx).rd_stats.skip_txfm;
    (*xd).tx_type_map = (*ctx).tx_type_map;
    (*xd).tx_type_map_stride = bw;

    if dry_run == 0 {
        let grid_idx = get_mi_grid_idx(mi_params, mi_row, mi_col);
        let tx_type_map = (*mi_params).tx_type_map.offset(grid_idx as isize);
        let src_stride = (*xd).tx_type_map_stride;
        for blk_row in 0..bh {
            ptr::copy_nonoverlapping(
                (*xd).tx_type_map.offset((blk_row * src_stride) as isize),
                tx_type_map.offset((blk_row * mis) as isize),
                bw as usize,
            );
        }
        (*xd).tx_type_map = tx_type_map;
        (*xd).tx_type_map_stride = mis;
    }

    if (*seg).enabled != 0 {
        if (*cpi).oxcf.q_cfg.aq_mode as i32 == COMPLEXITY_AQ as i32 || (*cpi).roi.enabled != 0 {
            let map = if (*seg).update_map != 0 {
                (*cpi).enc_seg.map
            } else {
                (*cm).last_frame_seg_map
            };
            let seg_id = if !map.is_null() {
                get_segment_id(mi_params, map, bsize, mi_row, mi_col) as u8
            } else {
                0
            };
            (*mi_addr).set_segment_id(seg_id);
        }
        if (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
            && (*cpi).roi.enabled == 0
            && i32::from((*mi_addr).segment_id()) != AM_SEGMENT_ID_INACTIVE
            && (*cpi).rc.rtc_external_ratectrl == 0
        {
            av1_cyclic_refresh_update_segment(
                cpi,
                x,
                mi_row,
                mi_col,
                bsize,
                (*ctx).rd_stats.rate as i64,
                (*ctx).rd_stats.dist,
                i32::from((*txfm_info).skip_txfm),
                dry_run,
            );
        }
        if (*mi_addr).uv_mode as i32 == UV_CFL_PRED as i32 && is_cfl_allowed(xd) == 0 {
            (*mi_addr).uv_mode = UV_DC_PRED as UV_PREDICTION_MODE;
        }
        if dry_run == 0 && (*mi_addr).skip_txfm == 0 {
            let mut cdf_num = 0;
            let spatial_pred = av1_get_spatial_seg_pred(
                cm,
                xd,
                &raw mut cdf_num,
                (*(*cpi).cyclic_refresh).skip_over4x4,
            );
            let coded_id = av1_neg_interleave(
                i32::from((*mi_addr).segment_id()),
                i32::from(spatial_pred),
                (*seg).last_active_segid + 1,
            ) as usize;
            let spatial_cost = (*x).mode_costs.spatial_pred_cost[cdf_num as usize][coded_id] as u64;
            (*td).rd_counts.seg_tmp_pred_cost[0] =
                (*td).rd_counts.seg_tmp_pred_cost[0].wrapping_add(spatial_cost);
            let pred_segment_id = if !(*cm).last_frame_seg_map.is_null() {
                get_segment_id(mi_params, (*cm).last_frame_seg_map, bsize, mi_row, mi_col)
            } else {
                0
            };
            let use_tmp_pred = usize::from(pred_segment_id == (*mi_addr).segment_id());
            let tmp_pred_ctx = av1_get_pred_context_seg_id(xd) as usize;
            (*td).rd_counts.seg_tmp_pred_cost[1] = (*td).rd_counts.seg_tmp_pred_cost[1]
                .wrapping_add((*x).mode_costs.tmp_pred_cost[tmp_pred_ctx][use_tmp_pred] as u64);
            if use_tmp_pred == 0 {
                (*td).rd_counts.seg_tmp_pred_cost[1] =
                    (*td).rd_counts.seg_tmp_pred_cost[1].wrapping_add(spatial_cost);
            }
        }
    }

    if dry_run == 0 && frame_is_intra_only(cm) == 0 {
        let mv = (*mi).mv[0].as_mv;
        if core::should_accumulate_zeromv(
            is_inter_block(mi) != 0,
            (*mi).ref_frame[0],
            mv.row,
            mv.col,
        ) {
            (*x).cnt_zeromv += core::compute_zeromv_increment((*mi_params).mi_rows, mi_row, bw, bh);
        }
    }

    for i in 0..num_planes as usize {
        (*x).plane[i].coeff = (*ctx).coeff[i];
        (*x).plane[i].qcoeff = (*ctx).qcoeff[i];
        (*x).plane[i].dqcoeff = (*ctx).dqcoeff[i];
        (*x).plane[i].eobs = (*ctx).eobs[i];
        (*x).plane[i].txb_entropy_ctx = (*ctx).txb_entropy_ctx[i];
    }
    for i in 0..2 {
        (*xd).plane[i].color_index_map = (*ctx).color_index_map[i];
    }

    let cols = core::clamp_mi_extent((*xd).mb_to_right_edge, bw);
    let rows = core::clamp_mi_extent((*xd).mb_to_bottom_edge, bh);
    for y in 0..rows {
        for x_idx in 0..cols {
            *(*xd).mi.offset((x_idx + y * mis) as isize) = mi_addr;
        }
    }

    if (*cpi).oxcf.q_cfg.aq_mode as i32 != 0
        || ((*cpi).roi.enabled != 0 && (*cpi).roi.delta_qp_enabled != 0)
    {
        av1_init_plane_quantizers(cpi, x, i32::from((*mi_addr).segment_id()), 0);
    }
    if dry_run != 0 {
        return;
    }

    if frame_is_intra_only(cm) == 0
        && is_inter_block(mi) != 0
        && (*cm).features.interp_filter as i32 == SWITCHABLE as i32
    {
        let counts = (*td).counts;
        for dir in 0..2 {
            let ctx_idx = av1_get_pred_context_switchable_interp(xd, dir) as usize;
            let filter = av1_extract_interp_filter((*mi_addr).interp_filters, dir);
            c_assert!(
                (filter as i32) < SWITCHABLE_FILTERS as i32,
                c"filter < SWITCHABLE_FILTERS",
                c"upstream/aom/av1/encoder/encodeframe_utils.c",
                156,
                c"update_filter_type_count"
            );
            (*counts).switchable_interp[ctx_idx][filter as usize] =
                (*counts).switchable_interp[ctx_idx][filter as usize].wrapping_add(1);
        }
    }

    let x_mis = bw.min((*mi_params).mi_cols - mi_col);
    let y_mis = bh.min((*mi_params).mi_rows - mi_row);
    if (*(*cm).seq_params).order_hint_info.enable_ref_frame_mvs != 0 {
        av1_copy_frame_mvs(cm, mi, mi_row, mi_col, x_mis, y_mis);
    }
}

// SAFETY: `fc` must point to a valid, initialized `FRAME_CONTEXT`.
pub unsafe extern "C-unwind" fn av1_update_inter_mode_stats(
    fc: *mut FRAME_CONTEXT,
    _counts: *mut FRAME_COUNTS,
    mode: PREDICTION_MODE,
    mode_context: i16,
) {
    let mode_ctx = (i32::from(mode_context) & NEWMV_CTX_MASK) as usize;
    if mode as i32 == NEWMV as i32 {
        update_cdf((&raw mut (*fc).newmv_cdf[mode_ctx]).cast(), 0, 2);
        return;
    }
    update_cdf((&raw mut (*fc).newmv_cdf[mode_ctx]).cast(), 1, 2);

    let mode_ctx = ((i32::from(mode_context) >> GLOBALMV_OFFSET) & GLOBALMV_CTX_MASK) as usize;
    if mode as i32 == GLOBALMV as i32 {
        update_cdf((&raw mut (*fc).zeromv_cdf[mode_ctx]).cast(), 0, 2);
        return;
    }
    update_cdf((&raw mut (*fc).zeromv_cdf[mode_ctx]).cast(), 1, 2);

    let mode_ctx = ((i32::from(mode_context) >> REFMV_OFFSET) & REFMV_CTX_MASK) as usize;
    update_cdf(
        (&raw mut (*fc).refmv_cdf[mode_ctx]).cast(),
        i8::from(mode as i32 != NEARESTMV as i32),
        2,
    );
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
    let fc = (*xd).tile_ctx;
    let y_mode = (*mbmi).mode;
    let bsize = (*mbmi).bsize;
    if intraonly != 0 {
        update_cdf(
            get_y_mode_cdf(fc, above_mi, left_mi),
            y_mode as i8,
            INTRA_MODES as i32,
        );
    } else {
        let sg = size_group_lookup[bsize as usize] as usize;
        update_cdf(
            (&raw mut (*fc).y_mode_cdf[sg]).cast(),
            y_mode as i8,
            INTRA_MODES as i32,
        );
    }

    if av1_filter_intra_allowed(cm, mbmi) != 0 {
        let use_fi = (*mbmi).filter_intra_mode_info.use_filter_intra;
        update_cdf(
            (&raw mut (*fc).filter_intra_cdfs[bsize as usize]).cast(),
            use_fi as i8,
            2,
        );
        if use_fi != 0 {
            update_cdf(
                (&raw mut (*fc).filter_intra_mode_cdf).cast(),
                (*mbmi).filter_intra_mode_info.filter_intra_mode as i8,
                FILTER_INTRA_MODES as i32,
            );
        }
    }

    if av1_is_directional_mode(y_mode) != 0 && av1_use_angle_delta(bsize) != 0 {
        let dir_idx = (y_mode as i32 - V_PRED as i32) as usize;
        update_cdf(
            (&raw mut (*fc).angle_delta_cdf[dir_idx]).cast(),
            (i32::from((*mbmi).angle_delta[PLANE_TYPE_Y as usize]) + MAX_ANGLE_DELTA) as i8,
            2 * MAX_ANGLE_DELTA + 1,
        );
    }

    if !(*xd).is_chroma_ref {
        return;
    }

    let uv_mode = (*mbmi).uv_mode;
    let cfl_allowed = is_cfl_allowed(xd);
    update_cdf(
        (&raw mut (*fc).uv_mode_cdf[cfl_allowed as usize][y_mode as usize]).cast(),
        uv_mode as i8,
        UV_INTRA_MODES as i32 - i32::from(cfl_allowed == 0),
    );

    if uv_mode as i32 == UV_CFL_PRED as i32 {
        let joint_sign = (*mbmi).cfl_alpha_signs;
        let idx = i32::from((*mbmi).cfl_alpha_idx);
        update_cdf(
            (&raw mut (*fc).cfl_sign_cdf).cast(),
            joint_sign,
            CFL_SIGNS as i32 * CFL_SIGNS as i32 - 1,
        );
        if let Some(u_idx) = core::cfl_u_cdf_index(joint_sign) {
            update_cdf(
                (&raw mut (*fc).cfl_alpha_cdf[u_idx]).cast(),
                (idx >> CFL_ALPHABET_SIZE_LOG2) as i8,
                CFL_ALPHABET_SIZE,
            );
        }
        if let Some(v_idx) = core::cfl_v_cdf_index(joint_sign) {
            update_cdf(
                (&raw mut (*fc).cfl_alpha_cdf[v_idx]).cast(),
                (idx & (CFL_ALPHABET_SIZE - 1)) as i8,
                CFL_ALPHABET_SIZE,
            );
        }
    }

    let intra_mode = get_uv_mode(uv_mode) as PREDICTION_MODE;
    if av1_is_directional_mode(intra_mode) != 0 && av1_use_angle_delta(bsize) != 0 {
        let dir_idx = (intra_mode as i32 - V_PRED as i32) as usize;
        update_cdf(
            (&raw mut (*fc).angle_delta_cdf[dir_idx]).cast(),
            (i32::from((*mbmi).angle_delta[PLANE_TYPE_UV as usize]) + MAX_ANGLE_DELTA) as i8,
            2 * MAX_ANGLE_DELTA + 1,
        );
    }

    if av1_allow_palette(i32::from((*cm).features.allow_screen_content_tools), bsize) != 0 {
        let pmi = &raw const (*mbmi).palette_mode_info;
        let palette_bsize_ctx = av1_get_palette_bsize_ctx(bsize) as usize;
        if y_mode as i32 == DC_PRED as i32 {
            let n = i32::from((*pmi).palette_size[0]);
            let palette_mode_ctx = av1_get_palette_mode_ctx(xd) as usize;
            update_cdf(
                (&raw mut (*fc).palette_y_mode_cdf[palette_bsize_ctx][palette_mode_ctx]).cast(),
                i8::from(n > 0),
                2,
            );
            if n > 0 {
                update_cdf(
                    (&raw mut (*fc).palette_y_size_cdf[palette_bsize_ctx]).cast(),
                    (n - PALETTE_MIN_SIZE) as i8,
                    PALETTE_SIZES as i32,
                );
            }
        }
        if uv_mode as i32 == UV_DC_PRED as i32 {
            let n = i32::from((*pmi).palette_size[1]);
            let palette_uv_mode_ctx = usize::from((*pmi).palette_size[0] > 0);
            update_cdf(
                (&raw mut (*fc).palette_uv_mode_cdf[palette_uv_mode_ctx]).cast(),
                i8::from(n > 0),
                2,
            );
            if n > 0 {
                update_cdf(
                    (&raw mut (*fc).palette_uv_size_cdf[palette_bsize_ctx]).cast(),
                    (n - PALETTE_MIN_SIZE) as i8,
                    PALETTE_SIZES as i32,
                );
            }
        }
    }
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
    let xd = &raw mut (*x).e_mbd;
    let mi_width = usize::from(mi_size_wide[bsize as usize]);
    let mi_height = usize::from(mi_size_high[bsize as usize]);
    let tx_row = mi_row & MAX_MIB_MASK;

    for p in 0..num_planes as usize {
        let sx = (*xd).plane[p].subsampling_x;
        let sy = (*xd).plane[p].subsampling_y;
        ptr::copy_nonoverlapping(
            (&raw const (*ctx).a)
                .cast::<ENTROPY_CONTEXT>()
                .add(mi_width * p),
            (*xd).above_entropy_context[p].offset((mi_col >> sx) as isize),
            mi_width >> sx,
        );
        ptr::copy_nonoverlapping(
            (&raw const (*ctx).l)
                .cast::<ENTROPY_CONTEXT>()
                .add(mi_height * p),
            (&raw mut (*xd).left_entropy_context[p])
                .cast::<ENTROPY_CONTEXT>()
                .offset((tx_row >> sy) as isize),
            mi_height >> sy,
        );
    }
    ptr::copy_nonoverlapping(
        (&raw const (*ctx).sa).cast::<PARTITION_CONTEXT>(),
        (*xd).above_partition_context.offset(mi_col as isize),
        mi_width,
    );
    ptr::copy_nonoverlapping(
        (&raw const (*ctx).sl).cast::<PARTITION_CONTEXT>(),
        (&raw mut (*xd).left_partition_context)
            .cast::<PARTITION_CONTEXT>()
            .offset(tx_row as isize),
        mi_height,
    );
    (*xd).above_txfm_context = (*ctx).p_ta;
    (*xd).left_txfm_context = (*ctx).p_tl;
    ptr::copy_nonoverlapping(
        (&raw const (*ctx).ta).cast::<TXFM_CONTEXT>(),
        (*xd).above_txfm_context,
        mi_width,
    );
    ptr::copy_nonoverlapping(
        (&raw const (*ctx).tl).cast::<TXFM_CONTEXT>(),
        (*xd).left_txfm_context,
        mi_height,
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
    let xd = &raw const (*x).e_mbd;
    let mi_width = usize::from(mi_size_wide[bsize as usize]);
    let mi_height = usize::from(mi_size_high[bsize as usize]);
    let tx_row = mi_row & MAX_MIB_MASK;

    for p in 0..num_planes as usize {
        let sx = (*xd).plane[p].subsampling_x;
        let sy = (*xd).plane[p].subsampling_y;
        ptr::copy_nonoverlapping(
            (*xd).above_entropy_context[p].offset((mi_col >> sx) as isize),
            (&raw mut (*ctx).a)
                .cast::<ENTROPY_CONTEXT>()
                .add(mi_width * p),
            mi_width >> sx,
        );
        ptr::copy_nonoverlapping(
            (&raw const (*xd).left_entropy_context[p])
                .cast::<ENTROPY_CONTEXT>()
                .offset((tx_row >> sy) as isize),
            (&raw mut (*ctx).l)
                .cast::<ENTROPY_CONTEXT>()
                .add(mi_height * p),
            mi_height >> sy,
        );
    }
    ptr::copy_nonoverlapping(
        (*xd).above_partition_context.offset(mi_col as isize),
        (&raw mut (*ctx).sa).cast::<PARTITION_CONTEXT>(),
        mi_width,
    );
    ptr::copy_nonoverlapping(
        (&raw const (*xd).left_partition_context)
            .cast::<PARTITION_CONTEXT>()
            .offset(tx_row as isize),
        (&raw mut (*ctx).sl).cast::<PARTITION_CONTEXT>(),
        mi_height,
    );
    ptr::copy_nonoverlapping(
        (*xd).above_txfm_context,
        (&raw mut (*ctx).ta).cast::<TXFM_CONTEXT>(),
        mi_width,
    );
    ptr::copy_nonoverlapping(
        (*xd).left_txfm_context,
        (&raw mut (*ctx).tl).cast::<TXFM_CONTEXT>(),
        mi_height,
    );
    (*ctx).p_ta = (*xd).above_txfm_context;
    (*ctx).p_tl = (*xd).left_txfm_context;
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
    let cm = &raw const (*cpi).common;
    let mi_params = &raw const (*cm).mi_params;
    let mib_size = (*(*cm).seq_params).mib_size;
    let mi_rows_remaining = (*tile).mi_row_end - mi_row;
    let mi_cols_remaining = (*tile).mi_col_end - mi_col;
    let mi_upper_left = (*mi_params)
        .mi_alloc
        .offset(get_alloc_mi_idx(mi_params, mi_row, mi_col) as isize);
    let mut bh = i32::from(mi_size_high[bsize as usize]);
    let bw_in = i32::from(mi_size_wide[bsize as usize]);
    c_assert!(
        bsize as i32 >= (*mi_params).mi_alloc_bsize as i32,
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
                let grid_idx = get_mi_grid_idx(mi_params, r, c) as isize;
                let mi_idx = get_alloc_mi_idx(mi_params, r, c) as isize;
                let cell = mi_upper_left.offset(mi_idx);
                *mib.offset(grid_idx) = cell;
                (*cell).bsize = bsize;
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
                let grid_idx = get_mi_grid_idx(mi_params, r, c) as isize;
                let mi_idx = get_alloc_mi_idx(mi_params, r, c) as isize;
                let cell = mi_upper_left.offset(mi_idx);
                *mib.offset(grid_idx) = cell;
                (*cell).bsize = core::find_partition_size(
                    bsize,
                    mi_rows_remaining - r,
                    mi_cols_remaining - c,
                    &mut bh,
                    &mut bw,
                );
                c += bw;
            }
            r += bh;
        }
    }
}

// SAFETY: `cm` and its `mi_params` grid must be valid for `(mi_row, mi_col)`.
pub unsafe extern "C-unwind" fn av1_is_leaf_split_partition(
    cm: *mut AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) -> i32 {
    let bs = i32::from(mi_size_wide[bsize as usize]);
    let hbs = bs / 2;
    c_assert!(
        bsize as i32 >= BLOCK_8X8 as i32,
        c"bsize >= BLOCK_8X8",
        c"upstream/aom/av1/encoder/encodeframe_utils.c",
        675,
        c"av1_is_leaf_split_partition"
    );
    let subsize = get_partition_subsize(bsize, PARTITION_SPLIT as PARTITION_TYPE);
    for i in 0..4 {
        let x_idx = (i & 1) * hbs;
        let y_idx = (i >> 1) * hbs;
        if mi_row + y_idx >= (*cm).mi_params.mi_rows || mi_col + x_idx >= (*cm).mi_params.mi_cols {
            return 0;
        }
        if get_partition(cm, mi_row + y_idx, mi_col + x_idx, subsize) as i32
            != PARTITION_NONE as i32
            && subsize as i32 != BLOCK_8X8 as i32
        {
            return 0;
        }
    }
    1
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
    let cm = &raw const (*cpi).common;
    let ppi = (*cpi).ppi;
    let gf_group = &raw const (*ppi).gf_group;
    c_assert!(
        !((*gf_group).size > 0) || ((*cpi).gf_frame_index as i32) < (*gf_group).size,
        c"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)",
        c"upstream/aom/av1/encoder/encodeframe_utils.c",
        698,
        c"av1_get_rdmult_delta"
    );
    let tpl_idx = (*cpi).gf_frame_index as i32;
    let tpl_data = &raw mut (*ppi).tpl_data;
    if av1_tpl_stats_ready(tpl_data, tpl_idx) == 0
        || is_frame_tpl_eligible(gf_group, (*cpi).gf_frame_index as u8) == 0
    {
        return orig_rdmult;
    }
    let tpl_frame = (*tpl_data).tpl_frame.offset(tpl_idx as isize);
    let tpl_stats = (*tpl_frame).tpl_stats_ptr;
    let beta = core::compute_tpl_rdmult_beta(
        (*cm).mi_params.mi_rows,
        (*cm).superres_upscaled_width,
        (*cm).superres_scale_denominator,
        bsize,
        mi_row,
        mi_col,
        (*tpl_frame).stride,
        (*tpl_data).tpl_stats_block_mis_log2,
        (*tpl_frame).base_rdmult,
        (*cpi).rd.r0,
        |pos| {
            let s = tpl_stats.offset(pos as isize);
            core::TplRdSample {
                srcrf_dist: (*s).srcrf_dist,
                srcrf_sse: (*s).srcrf_sse,
                srcrf_rate: (*s).srcrf_rate,
                recrf_dist: (*s).recrf_dist,
                mc_dep_rate: (*s).mc_dep_rate,
                mc_dep_dist: (*s).mc_dep_dist,
            }
        },
    );
    let rdmult = av1_get_adaptive_rdmult(cpi, beta);
    core::clamp_adaptive_rdmult(rdmult, orig_rdmult)
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid initialized pointers.
pub unsafe extern "C-unwind" fn av1_active_h_edge(
    cpi: *const AV1_COMP,
    mi_row: i32,
    mi_step: i32,
) -> i32 {
    let inactive_zone = if is_stat_consumption_stage_twopass(cpi) != 0 {
        let stats = read_one_frame_stats(
            &raw const (*(*cpi).ppi).twopass,
            (*cpi).common.current_frame.display_order_hint as i32,
        );
        if stats.is_null() {
            return AOM_CODEC_ERROR as i32;
        }
        Some((*stats).inactive_zone_rows)
    } else {
        None
    };
    core::is_active_edge(
        (*cpi).common.mi_params.mi_rows,
        inactive_zone,
        mi_row,
        mi_step,
    )
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid initialized pointers.
pub unsafe extern "C-unwind" fn av1_active_v_edge(
    cpi: *const AV1_COMP,
    mi_col: i32,
    mi_step: i32,
) -> i32 {
    let inactive_zone = if is_stat_consumption_stage_twopass(cpi) != 0 {
        let stats = read_one_frame_stats(
            &raw const (*(*cpi).ppi).twopass,
            (*cpi).common.current_frame.display_order_hint as i32,
        );
        if stats.is_null() {
            return AOM_CODEC_ERROR as i32;
        }
        Some((*stats).inactive_zone_cols)
    } else {
        None
    };
    core::is_active_edge(
        (*cpi).common.mi_params.mi_cols,
        inactive_zone,
        mi_col,
        mi_step,
    )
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
    (*sb_enc).tpl_data_count = 0;
    if !(*cpi).oxcf.algo_cfg.enable_tpl_model
        || (*cpi).common.current_frame.frame_type as i32 == KEY_FRAME as i32
    {
        return;
    }
    let ppi = (*cpi).ppi;
    let gf_group = &raw const (*ppi).gf_group;
    let gf_idx = (*cpi).gf_frame_index as i32;
    let update_type = get_frame_update_type(gf_group, gf_idx);
    if update_type as i32 == INTNL_OVERLAY_UPDATE as i32
        || update_type as i32 == OVERLAY_UPDATE as i32
    {
        return;
    }
    c_assert!(
        !((*gf_group).size > 0) || gf_idx < (*gf_group).size,
        c"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)",
        c"upstream/aom/av1/encoder/encodeframe_utils.c",
        835,
        c"av1_get_tpl_stats_sb"
    );
    let tpl_data = &raw mut (*ppi).tpl_data;
    if av1_tpl_stats_ready(tpl_data, gf_idx) == 0 {
        return;
    }
    let cm = &raw const (*cpi).common;
    let tpl_frame = (*tpl_data).tpl_frame.offset(gf_idx as isize);
    let tpl_stats = (*tpl_frame).tpl_stats_ptr;

    let (sb_tpl_stride, mi_count) = core::populate_tpl_stats_sb(
        bsize,
        mi_row,
        mi_col,
        (*cm).mi_params.mi_rows,
        (*cm).superres_upscaled_width,
        (*cm).superres_scale_denominator,
        (*tpl_data).tpl_bsize_1d,
        (*tpl_frame).stride,
        (*tpl_data).tpl_stats_block_mis_log2,
        |pos| {
            let s = tpl_stats.offset(pos as isize);
            ((*s).inter_cost, (*s).intra_cost, (*s).mv)
        },
        |idx, inter_cost, intra_cost, mv| {
            (*sb_enc).tpl_inter_cost[idx] = inter_cost;
            (*sb_enc).tpl_intra_cost[idx] = intra_cost;
            (*sb_enc).tpl_mv[idx] = mv;
        },
    );
    (*sb_enc).tpl_stride = sb_tpl_stride;
    (*sb_enc).tpl_data_count = mi_count;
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
    let cm = &raw const (*cpi).common;
    let ppi = (*cpi).ppi;
    c_assert!(
        !((*ppi).gf_group.size > 0) || ((*cpi).gf_frame_index as i32) < (*ppi).gf_group.size,
        c"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)",
        c"upstream/aom/av1/encoder/encodeframe_utils.c",
        909,
        c"av1_get_q_for_deltaq_objective"
    );
    let tpl_idx = (*cpi).gf_frame_index as i32;
    let base_qindex = (*cm).quant_params.base_qindex;
    if tpl_idx >= MAX_TPL_FRAME_IDX {
        return base_qindex;
    }
    let tpl_data = &raw const (*ppi).tpl_data;
    let tpl_frame = (*tpl_data).tpl_frame.offset(tpl_idx as isize);
    if (*tpl_frame).is_valid == 0 {
        return base_qindex;
    }
    let tpl_stats = (*tpl_frame).tpl_stats_ptr;
    let Some(stats) = core::compute_deltaq_objective_stats(
        (*cm).mi_params.mi_rows,
        (*cm).superres_upscaled_width,
        (*cm).superres_scale_denominator,
        bsize,
        mi_row,
        mi_col,
        (*tpl_frame).stride,
        (*tpl_data).tpl_stats_block_mis_log2,
        (*tpl_frame).base_rdmult,
        (*cpi).rd.r0,
        |pos| {
            let s = tpl_stats.offset(pos as isize);
            core::TplRdSample {
                srcrf_dist: (*s).srcrf_dist,
                srcrf_sse: (*s).srcrf_sse,
                srcrf_rate: (*s).srcrf_rate,
                recrf_dist: (*s).recrf_dist,
                mc_dep_rate: (*s).mc_dep_rate,
                mc_dep_dist: (*s).mc_dep_dist,
            }
        },
    ) else {
        return base_qindex;
    };

    (*td).mb.rb = stats.rb;
    let bit_depth = (*(*cm).seq_params).bit_depth;
    let raw_offset = av1_get_deltaq_offset(bit_depth, base_qindex, stats.beta);
    let (offset, qindex) = core::clamp_deltaq_offset_and_qindex(
        raw_offset,
        (*cm).delta_q_info.delta_q_res,
        base_qindex,
    );
    let frm_qstep = i32::from(av1_dc_quant_QTX(base_qindex, 0, bit_depth));
    let sbs_qstep = i32::from(av1_dc_quant_QTX(base_qindex, offset, bit_depth));
    if !delta_dist.is_null() {
        *delta_dist =
            core::compute_deltaq_delta_dist(&stats, frm_qstep, sbs_qstep, (*tpl_frame).base_rdmult);
    }
    qindex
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
    c_assert!(
        (*(*cm).seq_params).bit_depth as u32 == AOM_BITS_10 as u32,
        c"cm->seq_params->bit_depth == AOM_BITS_10",
        c"upstream/aom/av1/encoder/encodeframe_utils.c",
        1015,
        c"av1_get_q_for_hdr"
    );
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
        let subsize = get_partition_subsize(bsize, PARTITION_SPLIT as PARTITION_TYPE);
        for idx in 0..4 {
            av1_reset_simple_motion_tree_partition((*sms_tree).split[idx], subsize);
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
    if ctx_left == ctx_tr {
        return;
    }
    core::avg_cdf_symbols(&mut *ctx_left, &*ctx_tr, wt_left, wt_tr);
}

// SAFETY: `cpi`, `(*cpi).ppi`, `src_y`, and `last_src_y` (with 1-pixel border
// in all directions for `sdx4df`) must be valid for the current superblock.
unsafe fn fast_detect_non_zero_motion(
    cpi: *mut AV1_COMP,
    src_y: *const u8,
    src_ystride: i32,
    last_src_y: *const u8,
    last_src_ystride: i32,
    mi_row: i32,
    mi_col: i32,
) -> bool {
    let cm = &raw const (*cpi).common;
    let bsize = (*(*cm).seq_params).sb_size;
    let blk_sad = if !(*cpi).src_sad_blk_64x64.is_null() {
        let idx = core::sad_blk_64x64_index(
            bsize,
            (*(*cm).seq_params).mib_size,
            (*cm).mi_params.mi_cols,
            mi_row,
            mi_col,
        );
        *(*cpi).src_sad_blk_64x64.add(idx) as u32
    } else {
        (*(*cpi).ppi).fn_ptr[bsize as usize]
            .sdf
            .expect("non-null function pointer")(
            src_y, src_ystride, last_src_y, last_src_ystride
        )
    };

    let search_pos = [
        last_src_y.offset(-(last_src_ystride as isize)),
        last_src_y.offset(-1),
        last_src_y.offset(1),
        last_src_y.offset(last_src_ystride as isize),
    ];
    let mut sad_arr = [0_u32; 4];
    (*(*cpi).ppi).fn_ptr[bsize as usize]
        .sdx4df
        .expect("non-null function pointer")(
        src_y,
        src_ystride,
        search_pos.as_ptr(),
        last_src_ystride,
        sad_arr.as_mut_ptr(),
    );
    core::is_low_motion_sad(blk_sad, sad_arr)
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
    let source = (*cpi).source;
    let last_source = (*cpi).last_source;
    if (*last_source).c2rust_unnamed.c2rust_unnamed.y_width
        != (*source).c2rust_unnamed.c2rust_unnamed.y_width
        || (*last_source).c2rust_unnamed_0.c2rust_unnamed.y_height
            != (*source).c2rust_unnamed_0.c2rust_unnamed.y_height
    {
        return;
    }
    if ((*(*x).e_mbd.cur_buf).flags & YV12_FLAG_HIGHBITDEPTH) != 0 {
        return;
    }

    let bsize = (*(*cpi).common.seq_params).sb_size;
    let src_ystride = (*source).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let last_src_ystride = (*last_source).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let src_y = (*source)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer
        .offset((src_ystride * (mi_row << 2) + (mi_col << 2)) as isize);
    let last_src_y = (*last_source)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer
        .offset((last_src_ystride * (mi_row << 2) + (mi_col << 2)) as isize);

    let mut tmp_sse = 0_u32;
    let tmp_variance = (*(*cpi).ppi).fn_ptr[bsize as usize]
        .vf
        .expect("non-null function pointer")(
        src_y,
        src_ystride,
        last_src_y,
        last_src_ystride,
        &raw mut tmp_sse,
    );

    let update = core::classify_source_content_sb(
        tmp_sse,
        tmp_variance,
        (*cpi).sf.rt_sf.increase_source_sad_thresh != 0,
        (*x).content_state_sb.lighting_change,
        (*x).content_state_sb.low_sumdiff,
    );
    if let Some(sad_rd) = update.source_sad_rd {
        (*x).content_state_sb.source_sad_rd = sad_rd;
    }
    if let Some(sad_nonrd) = update.source_sad_nonrd {
        (*x).content_state_sb.source_sad_nonrd = sad_nonrd;
    }
    if update.early_return_zero_sad {
        return;
    }
    if update.lighting_change {
        (*x).content_state_sb.lighting_change = 1;
    }
    if update.low_sumdiff {
        (*x).content_state_sb.low_sumdiff = 1;
    }
    if update.clear_force_fixed_part {
        (*x).sb_force_fixed_part = 0;
    }

    if (*cpi).sf.rt_sf.use_rtc_tf == 0
        || (*cpi).rc.high_source_sad != 0
        || (*cpi).rc.frame_source_sad > 20000
        || (*cpi).svc.number_spatial_layers > 1
    {
        return;
    }

    let cm = &raw const (*cpi).common;
    let nmean2 = tmp_sse.wrapping_sub(tmp_variance);
    let bit_depth = (*(*cm).seq_params).bit_depth;
    let ac_q_step = i32::from(av1_ac_quant_QTX(
        (*cm).quant_params.base_qindex,
        0,
        bit_depth,
    ));
    let avg_q_step = i32::from(av1_ac_quant_QTX(
        (*(*cpi).ppi).p_rc.avg_frame_qindex[INTER_FRAME as usize],
        0,
        bit_depth,
    ));
    let threshold =
        core::rtc_tf_variance_threshold((*cpi).sf.rt_sf.use_rtc_tf, avg_q_step, ac_q_step);

    if tmp_variance <= threshold && nmean2 <= 15 {
        let mi = (*cm).mi_params.mi_grid_base.offset(get_mi_grid_idx(
            &raw const (*cm).mi_params,
            mi_row,
            mi_col,
        ) as isize);
        let tile_info = &raw const (*tile_data).tile_info;
        let above_ok = if mi_row > (*tile_info).mi_row_start {
            let above = *mi.offset(-((*cm).mi_params.mi_stride as isize));
            let mv = (*above).mv[0].as_mv;
            core::neighbor_is_low_motion((*above).mode, mv.row, mv.col)
        } else {
            true
        };
        let left_ok = if mi_col > (*tile_info).mi_col_start {
            let left = *mi.offset(-1);
            let mv = (*left).mv[0].as_mv;
            core::neighbor_is_low_motion((*left).mode, mv.row, mv.col)
        } else {
            true
        };
        if !above_ok || !left_ok {
            return;
        }
        if !fast_detect_non_zero_motion(
            cpi,
            src_y,
            src_ystride,
            last_src_y,
            last_src_ystride,
            mi_row,
            mi_col,
        ) {
            return;
        }

        let shift_x = [0, (*source).subsampling_x];
        let shift_y = [0, (*source).subsampling_y];
        let h = i32::from(block_size_high[bsize as usize]);
        let w = i32::from(block_size_wide[bsize as usize]);
        for plane in 0..av1_num_planes(cm) as usize {
            let is_uv = usize::from(plane != 0);
            let src_stride = (*source).c2rust_unnamed_3.strides[is_uv] as isize;
            let last_src_stride = (*last_source).c2rust_unnamed_3.strides[is_uv] as isize;
            let row_off = mi_row << (2 - shift_y[is_uv]);
            let col_off = mi_col << (2 - shift_x[is_uv]);
            let src_base = (*source).c2rust_unnamed_4.buffers[plane]
                .offset(src_stride * row_off as isize + col_off as isize);
            let last_base = (*last_source).c2rust_unnamed_4.buffers[plane]
                .offset(last_src_stride * row_off as isize + col_off as isize);
            let plane_h = h >> shift_y[is_uv];
            let plane_w = (w >> shift_x[is_uv]) as usize;
            for i in 0..plane_h as isize {
                let src_row =
                    ::core::slice::from_raw_parts_mut(src_base.offset(i * src_stride), plane_w);
                let last_row =
                    ::core::slice::from_raw_parts(last_base.offset(i * last_src_stride), plane_w);
                core::blend_row_avg_u8(src_row, last_row);
            }
        }
    }
}

// SAFETY: `mi_params` and its `mi_grid_base`, `tx_type_map`, and `mi_alloc`
// arrays must be valid and writable for the superblock at `(mi_row, mi_col)`.
pub unsafe extern "C-unwind" fn av1_reset_mbmi(
    mi_params: *mut CommonModeInfoParams,
    sb_size: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) {
    let sb_size_mi = i32::from(mi_size_wide[sb_size as usize]);
    let mi_alloc_size_1d = i32::from(mi_size_wide[(*mi_params).mi_alloc_bsize as usize]);
    let sb_size_alloc_mi = sb_size_mi / mi_alloc_size_1d;
    c_assert!(
        (*mi_params).mi_alloc_stride % sb_size_alloc_mi == 0,
        c"mi_params->mi_alloc_stride % sb_size_alloc_mi == 0 && \"mi is not allocated as a multiple of sb!\"",
        c"upstream/aom/av1/encoder/encodeframe_utils.c",
        1451,
        c"av1_reset_mbmi"
    );
    c_assert!(
        (*mi_params).mi_stride % sb_size_mi == 0,
        c"mi_params->mi_stride % sb_size_mi == 0 && \"mi_grid_base is not allocated as a multiple of sb!\"",
        c"upstream/aom/av1/encoder/encodeframe_utils.c",
        1453,
        c"av1_reset_mbmi"
    );
    let mi_rows = i32::from(mi_size_high[sb_size as usize]);
    for cur_mi_row in 0..mi_rows {
        c_assert!(
            get_mi_grid_idx(mi_params, 0, mi_col + mi_alloc_size_1d) < (*mi_params).mi_stride,
            c"get_mi_grid_idx(mi_params, 0, mi_col + mi_alloc_size_1d) < mi_params->mi_stride",
            c"upstream/aom/av1/encoder/encodeframe_utils.c",
            1458,
            c"av1_reset_mbmi"
        );
        let mi_grid_idx = get_mi_grid_idx(mi_params, mi_row + cur_mi_row, mi_col) as isize;
        let alloc_mi_idx = get_alloc_mi_idx(mi_params, mi_row + cur_mi_row, mi_col) as isize;
        ptr::write_bytes(
            (*mi_params).mi_grid_base.offset(mi_grid_idx),
            0,
            sb_size_mi as usize,
        );
        ptr::write_bytes(
            (*mi_params).tx_type_map.offset(mi_grid_idx),
            0,
            sb_size_mi as usize,
        );
        if cur_mi_row % mi_alloc_size_1d == 0 {
            ptr::write_bytes(
                (*mi_params).mi_alloc.offset(alloc_mi_idx),
                0,
                sb_size_alloc_mi as usize,
            );
        }
    }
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
    let x = &raw mut (*td).mb;
    let xd = &raw mut (*x).e_mbd;
    let tile_info = &raw const (*tile_data).tile_info;
    let cm = &raw const (*cpi).common;
    let num_planes = av1_num_planes(cm);
    let sb_size = (*(*cm).seq_params).sb_size;

    (*xd).above_txfm_context = (*(*cm)
        .above_contexts
        .txfm
        .offset((*tile_info).tile_row as isize))
    .offset(mi_col as isize);
    (*xd).left_txfm_context = (&raw mut (*xd).left_txfm_context_buffer)
        .cast::<TXFM_CONTEXT>()
        .offset((mi_row & MAX_MIB_MASK) as isize);

    av1_save_context(
        x,
        &raw mut (*sb_fp_stats).x_ctx,
        mi_row,
        mi_col,
        sb_size,
        num_planes,
    );
    (*sb_fp_stats).rd_count = (*td).rd_counts;
    (*sb_fp_stats).split_count = (*x).txfm_search_info.txb_split_count as i32;
    (*sb_fp_stats).fc = *(*td).counts;
    if (*cpi).sf.inter_sf.inter_mode_rd_model_estimation == 1 {
        ptr::copy_nonoverlapping(
            (&raw const (*tile_data).inter_mode_rd_models).cast::<InterModeRdModel>(),
            (&raw mut (*sb_fp_stats).inter_mode_rd_models).cast::<InterModeRdModel>(),
            22,
        );
    }
    ptr::copy_nonoverlapping(
        (&raw const (*x).thresh_freq_fact).cast::<[i32; 169]>(),
        (&raw mut (*sb_fp_stats).thresh_freq_fact).cast::<[i32; 169]>(),
        22,
    );
    let alloc_mi_idx = get_alloc_mi_idx(&raw const (*cm).mi_params, mi_row, mi_col) as isize;
    (*sb_fp_stats).current_qindex = (*(*cm).mi_params.mi_alloc.offset(alloc_mi_idx)).current_qindex;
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
    let x = &raw mut (*td).mb;
    let cm = &raw const (*cpi).common;
    let num_planes = av1_num_planes(cm);
    let sb_size = (*(*cm).seq_params).sb_size;

    av1_restore_context(
        x,
        &raw const (*sb_fp_stats).x_ctx,
        mi_row,
        mi_col,
        sb_size,
        num_planes,
    );
    (*td).rd_counts = (*sb_fp_stats).rd_count;
    (*x).txfm_search_info.txb_split_count = (*sb_fp_stats).split_count as u32;
    *(*td).counts = (*sb_fp_stats).fc;
    if (*cpi).sf.inter_sf.inter_mode_rd_model_estimation == 1 {
        ptr::copy_nonoverlapping(
            (&raw const (*sb_fp_stats).inter_mode_rd_models).cast::<InterModeRdModel>(),
            (&raw mut (*tile_data).inter_mode_rd_models).cast::<InterModeRdModel>(),
            22,
        );
    }
    ptr::copy_nonoverlapping(
        (&raw const (*sb_fp_stats).thresh_freq_fact).cast::<[i32; 169]>(),
        (&raw mut (*x).thresh_freq_fact).cast::<[i32; 169]>(),
        22,
    );
    let alloc_mi_idx = get_alloc_mi_idx(&raw const (*cm).mi_params, mi_row, mi_col) as isize;
    (*(*cm).mi_params.mi_alloc.offset(alloc_mi_idx)).current_qindex = (*sb_fp_stats).current_qindex;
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
    let cm = &raw mut (*cpi).common;
    let x = &raw mut (*td).mb;
    let xd = &raw mut (*x).e_mbd;
    let seq = (*cm).seq_params;
    let plan = core::plan_cost_updates(
        (*cm).features.disable_cdf_update,
        (*seq).mib_size,
        (*seq).mib_size_log2,
        (*tile_info).mi_row_start,
        (*tile_info).mi_row_end,
        (*tile_info).mi_col_start,
        mi_row,
        mi_col,
        (*cpi).sf.inter_sf.coeff_cost_upd_level,
        (*cpi).sf.inter_sf.mode_cost_upd_level,
        (*cpi).sf.inter_sf.mv_cost_upd_level,
        (*cpi).sf.intra_sf.dv_cost_upd_level,
        frame_is_intra_only(cm) != 0,
        av1_allow_intrabc(cm) != 0,
        is_stat_generation_stage(cpi) != 0,
    );
    if plan.coeff {
        av1_fill_coeff_costs(
            &raw mut (*x).coeff_costs,
            (*xd).tile_ctx,
            av1_num_planes(cm),
        );
    }
    if plan.mode {
        av1_fill_mode_rates(cm, &raw mut (*x).mode_costs, (*xd).tile_ctx);
    }
    if plan.mv {
        av1_fill_mv_costs(
            &raw mut (*(*xd).tile_ctx).nmvc,
            i32::from((*cm).features.cur_frame_force_integer_mv),
            i32::from((*cm).features.allow_high_precision_mv),
            (*x).mv_costs,
        );
    }
    if plan.dv {
        av1_fill_dv_costs(&raw mut (*(*xd).tile_ctx).ndvc, (*x).dv_costs);
    }
}

// SAFETY: `mb` must point to a valid `macroblock` whose `plane[0..num_planes].src_diff`
// pointers were allocated by `aom_memalign` or are null.
pub unsafe extern "C-unwind" fn av1_dealloc_src_diff_buf(mb: *mut macroblock, num_planes: i32) {
    for plane in 0..num_planes as usize {
        aom_free((*mb).plane[plane].src_diff as *mut c_void);
        (*mb).plane[plane].src_diff = ptr::null_mut();
    }
}

// SAFETY: `cm`, `(*cm).seq_params`, `(*cm).error` (with active setjmp), and
// `mb` must be valid initialized pointers.
pub unsafe extern "C-unwind" fn av1_alloc_src_diff_buf(cm: *const AV1Common, mb: *mut macroblock) {
    let num_planes = av1_num_planes(cm as *const AV1_COMMON);
    #[cfg(debug_assertions)]
    {
        for plane in 0..num_planes as usize {
            c_assert!(
                (*mb).plane[plane].src_diff.is_null(),
                c"!mb->plane[plane].src_diff",
                c"upstream/aom/av1/encoder/encodeframe_utils.c",
                1705,
                c"av1_alloc_src_diff_buf"
            );
        }
    }
    let sx = (*(*cm).seq_params).subsampling_x;
    let sy = (*(*cm).seq_params).subsampling_y;
    for plane in 0..num_planes {
        let sb_elems = core::src_diff_buf_elems(plane, sx, sy);
        c_assert!(
            (*(*cm).error).setjmp != 0,
            c"((cm)->error)->setjmp",
            c"upstream/aom/av1/encoder/encodeframe_utils.c",
            1715,
            c"av1_alloc_src_diff_buf"
        );
        let p = aom_memalign(32, ::core::mem::size_of::<i16>().wrapping_mul(sb_elems)) as *mut i16;
        (*mb).plane[plane as usize].src_diff = p;
        if p.is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate mb->plane[plane].src_diff at %s:%d\0" as *const u8
                        as *const c_char,
                    b"upstream/aom/av1/encoder/encodeframe_utils.c\0" as *const u8 as *const c_char,
                    1715,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate mb->plane[plane].src_diff\0" as *const u8 as *const c_char,
                );
            }
        }
    }
}

// SAFETY: `cpi`, `(*cpi).common.error` (with active setjmp), and `mb` must be valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn allocate_winner_mode_stats(
    cpi: *const AV1_COMP,
    mb: *mut macroblock,
) {
    let sf = &raw const (*cpi).sf;
    if !core::should_alloc_winner_mode_stats(
        is_stat_generation_stage(cpi) != 0,
        (*sf).rt_sf.use_nonrd_pick_mode,
        (*sf).rt_sf.hybrid_intra_pickmode,
        (*sf).winner_mode_sf.multi_winner_mode_type,
    ) {
        return;
    }
    let cm = &raw const (*cpi).common;
    let winner_mode_count =
        winner_mode_count_allowed[(*sf).winner_mode_sf.multi_winner_mode_type as usize] as usize;
    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/encodeframe_utils.h",
        463,
        c"allocate_winner_mode_stats"
    );
    let ptr_stats =
        aom_malloc(winner_mode_count.wrapping_mul(::core::mem::size_of::<WinnerModeStats>()))
            as *mut WinnerModeStats;
    (*mb).winner_mode_stats = ptr_stats;
    if ptr_stats.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate mb->winner_mode_stats at %s:%d\0" as *const u8
                    as *const c_char,
                b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8 as *const c_char,
                463,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate mb->winner_mode_stats\0" as *const u8 as *const c_char,
            );
        }
    }
}

// SAFETY: `cpi`, `(*cpi).common.error` (with active setjmp), `(*cpi).common.seq_params`,
// and `mb` must be valid initialized pointers.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_alloc_mb_data(
    cpi: *const AV1_COMP,
    mb: *mut macroblock,
) {
    let cm = &raw const (*cpi).common;
    let sf = &raw const (*cpi).sf;
    if (*sf).rt_sf.use_nonrd_pick_mode == 0 {
        if (*sf).rd_sf.use_mb_rd_hash != 0 {
            c_assert!(
                (*(*cm).error).setjmp != 0,
                c"((cm)->error)->setjmp",
                c"upstream/aom/av1/encoder/encodeframe_utils.h",
                477,
                c"av1_alloc_mb_data"
            );
            let p = aom_malloc(::core::mem::size_of::<MB_RD_RECORD>()) as *mut MB_RD_RECORD;
            (*mb).txfm_search_info.mb_rd_record = p;
            if p.is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate mb->txfm_search_info.mb_rd_record at %s:%d\0"
                            as *const u8 as *const c_char,
                        b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                            as *const c_char,
                        477,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate mb->txfm_search_info.mb_rd_record\0" as *const u8
                            as *const c_char,
                    );
                }
            }
        }
        if frame_is_intra_only(cm) == 0 {
            c_assert!(
                (*(*cm).error).setjmp != 0,
                c"((cm)->error)->setjmp",
                c"upstream/aom/av1/encoder/encodeframe_utils.h",
                481,
                c"av1_alloc_mb_data"
            );
            let p = aom_malloc(::core::mem::size_of::<inter_modes_info>()) as *mut inter_modes_info;
            (*mb).inter_modes_info = p;
            if p.is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate mb->inter_modes_info at %s:%d\0" as *const u8
                            as *const c_char,
                        b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                            as *const c_char,
                        481,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate mb->inter_modes_info\0" as *const u8 as *const c_char,
                    );
                }
            }
        }
    }

    av1_alloc_src_diff_buf(cm as *const AV1Common, mb);
    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/encodeframe_utils.h",
        488,
        c"av1_alloc_mb_data"
    );
    let seg_mask = aom_memalign(16, 2 * (1 << 7) * (1 << 7)) as *mut u8;
    (*mb).e_mbd.seg_mask = seg_mask;
    if seg_mask.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate mb->e_mbd.seg_mask at %s:%d\0" as *const u8 as *const c_char,
                b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8 as *const c_char,
                488,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate mb->e_mbd.seg_mask\0" as *const u8 as *const c_char,
            );
        }
    }

    allocate_winner_mode_stats(cpi, mb);

    let max_sb_square_y =
        1_usize << usize::from(num_pels_log2_lookup[(*(*cm).seq_params).sb_size as usize]);
    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/encodeframe_utils.h",
        496,
        c"av1_alloc_mb_data"
    );
    let dq = aom_memalign(
        32,
        max_sb_square_y.wrapping_mul(::core::mem::size_of::<tran_low_t>()),
    ) as *mut tran_low_t;
    (*mb).dqcoeff_buf = dq;
    if dq.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate mb->dqcoeff_buf at %s:%d\0" as *const u8 as *const c_char,
                b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8 as *const c_char,
                496,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate mb->dqcoeff_buf\0" as *const u8 as *const c_char,
            );
        }
    }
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
    aom_free((*mb).txfm_search_info.mb_rd_record as *mut c_void);
    (*mb).txfm_search_info.mb_rd_record = ptr::null_mut();
    aom_free((*mb).inter_modes_info as *mut c_void);
    (*mb).inter_modes_info = ptr::null_mut();
    av1_dealloc_src_diff_buf(mb, num_planes);
    aom_free((*mb).e_mbd.seg_mask as *mut c_void);
    (*mb).e_mbd.seg_mask = ptr::null_mut();
    aom_free((*mb).winner_mode_stats as *mut c_void);
    (*mb).winner_mode_stats = ptr::null_mut();
    aom_free((*mb).dqcoeff_buf as *mut c_void);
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
    let max_allowed = get_max_allowed_ref_frames(
        cpi,
        ref_frame_flags,
        ref_display_order_hint,
        cur_frame_display_index,
    );
    core::enforce_max_ref_frames(&mut *ref_frame_flags, max_allowed);
}

// SAFETY: `cpi`, `ref_frame_flags`, and `ref_display_order_hint` (at least
// `INTER_REFS_PER_FRAME` readable entries) must be valid.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_max_allowed_ref_frames(
    cpi: *const AV1_COMP,
    ref_frame_flags: *const i32,
    ref_display_order_hint: *const u32,
    cur_frame_display_index: u32,
) -> i32 {
    let num_disable = get_num_refs_to_disable(
        cpi,
        ref_frame_flags,
        ref_display_order_hint,
        cur_frame_display_index,
    );
    core::max_allowed_ref_frames((*cpi).oxcf.ref_frm_cfg.max_reference_frames, num_disable)
}

// SAFETY: `cpi`, `ref_frame_flags`, and `ref_display_order_hint` (at least
// `INTER_REFS_PER_FRAME` readable entries) must be valid; when twopass
// consumption is active, `(*(*cpi).ppi).twopass` stats must cover
// `cur_frame_display_index`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_num_refs_to_disable(
    cpi: *const AV1_COMP,
    ref_frame_flags: *const i32,
    ref_display_order_hint: *const u32,
    cur_frame_display_index: u32,
) -> u32 {
    let selective = (*cpi).sf.inter_sf.selective_ref_frame;
    let flags = *ref_frame_flags;
    let last2_hint = *ref_display_order_hint.add((LAST2_FRAME - LAST_FRAME) as usize);
    let twopass_coded_error = if selective == 5
        && (flags
            & crate::av1::encoder::encoder::av1_ref_frame_flag_list[LAST2_FRAME as usize] as i32)
            != 0
        && is_stat_consumption_stage_twopass(cpi) != 0
    {
        let stats = read_one_frame_stats(
            &raw const (*(*cpi).ppi).twopass,
            cur_frame_display_index as i32,
        );
        if !stats.is_null() {
            Some((*stats).coded_error)
        } else {
            None
        }
    } else {
        None
    };
    core::num_refs_to_disable(
        selective,
        flags,
        last2_hint,
        cur_frame_display_index,
        twopass_coded_error,
    )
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
}
