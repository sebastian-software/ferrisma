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

// Ported from upstream/aom/av1/encoder/mcomp.c.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::avg::{aom_int_pro_col_c, aom_int_pro_row_c, aom_vector_var_c};
use crate::aom_dsp::variance::{
    aom_comp_avg_pred_c, aom_comp_mask_pred_c, aom_highbd_comp_avg_pred_c,
    aom_highbd_comp_mask_pred_c,
};
use crate::aom_mem::aom_mem::{aom_free, aom_malloc};
use crate::av1::common::blockd::is_cur_buf_hbd;
use crate::av1::common::mvref_common::{av1_is_dv_valid, av1_selectSamples, lower_mv_precision};
use crate::av1::common::reconinter::av1_setup_pre_planes;
use crate::av1::common::scale::av1_is_scaled;
use crate::av1::common::warped_motion::av1_find_projection;
use crate::av1::encoder::encodemv::mv_joint;
use crate::av1::encoder::encoder::av1_use_hash_me;
use crate::av1::encoder::hash_motion::{
    av1_get_block_hash_value, av1_hash_get_first_iterator, av1_hash_table_count,
};
use crate::av1::encoder::rd::av1_get_scaled_ref_frame;
use crate::av1::encoder::reconinter_enc::{
    aom_comp_avg_upsampled_pred_c, aom_comp_mask_upsampled_pred,
    aom_highbd_comp_avg_upsampled_pred_c, aom_highbd_comp_mask_upsampled_pred,
    aom_highbd_upsampled_pred_c, aom_upsampled_pred_c, av1_enc_build_inter_predictor,
};
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::third_party::vector::vector::{aom_iterator_get, aom_iterator_increment};
use crate::types::*;

pub(crate) static search_method_lookup: [SEARCH_METHODS; 9] = [
    DIAMOND as SEARCH_METHODS,
    NSTEP as SEARCH_METHODS,
    NSTEP_8PT as SEARCH_METHODS,
    CLAMPED_DIAMOND as SEARCH_METHODS,
    HEX as SEARCH_METHODS,
    BIGDIA as SEARCH_METHODS,
    BIGDIA as SEARCH_METHODS,
    BIGDIA as SEARCH_METHODS,
    BIGDIA as SEARCH_METHODS,
];

pub const SSE_LAMBDA_LOWRES: i32 = 2;
pub const SAD_LAMBDA_LOWRES: i32 = 32;
pub const SSE_LAMBDA_MIDRES: i32 = 0;
pub const SAD_LAMBDA_MIDRES: i32 = 15;
pub const SSE_LAMBDA_HDRES: i32 = 1;
pub const SAD_LAMBDA_HDRES: i32 = 8;

pub const MAX_PATTERN_SCALES: i32 = 11;
pub const MAX_PATTERN_CANDIDATES: i32 = 8;
pub const PATTERN_CANDIDATES_REF: i32 = 3;
pub const USE_SAD_COSTLIST: i32 = 1;
pub const INIT_SUBPEL_STEP_SIZE: i32 = 4;

pub static av1_init_motion_compensation: [av1_init_search_site_config; 6] = [
    Some(init_dsmotion_compensation),
    Some(init_motion_compensation_nstep),
    Some(init_motion_compensation_nstep),
    Some(init_dsmotion_compensation),
    Some(init_motion_compensation_hex),
    Some(init_motion_compensation_bigdia),
];

#[forbid(unsafe_code)]
mod core {
    use super::{
        INIT_SUBPEL_STEP_SIZE, MAX_PATTERN_CANDIDATES, MAX_PATTERN_SCALES, PATTERN_CANDIDATES_REF,
        SAD_LAMBDA_HDRES, SAD_LAMBDA_LOWRES, SAD_LAMBDA_MIDRES, SSE_LAMBDA_HDRES,
        SSE_LAMBDA_LOWRES, SSE_LAMBDA_MIDRES,
    };
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, mi_size_high, mi_size_high_log2, mi_size_wide,
        mi_size_wide_log2,
    };
    use crate::av1::common::mv::kZeroFullMv;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    pub(super) static CARDINAL_NEIGHBORS: [FULLPEL_MV; 4] = [
        FULLPEL_MV { row: 0, col: -1 },
        FULLPEL_MV { row: 1, col: 0 },
        FULLPEL_MV { row: 0, col: 1 },
        FULLPEL_MV { row: -1, col: 0 },
    ];

    pub(super) static REFINE_8P_NEIGHBORS: [search_neighbors; 8] = [
        search_neighbors {
            coord: FULLPEL_MV { row: -1, col: 0 },
            coord_offset: -SEARCH_GRID_STRIDE_8P,
        },
        search_neighbors {
            coord: FULLPEL_MV { row: 0, col: -1 },
            coord_offset: -1,
        },
        search_neighbors {
            coord: FULLPEL_MV { row: 0, col: 1 },
            coord_offset: 1,
        },
        search_neighbors {
            coord: FULLPEL_MV { row: 1, col: 0 },
            coord_offset: SEARCH_GRID_STRIDE_8P,
        },
        search_neighbors {
            coord: FULLPEL_MV { row: -1, col: -1 },
            coord_offset: -SEARCH_GRID_STRIDE_8P - 1,
        },
        search_neighbors {
            coord: FULLPEL_MV { row: 1, col: -1 },
            coord_offset: SEARCH_GRID_STRIDE_8P - 1,
        },
        search_neighbors {
            coord: FULLPEL_MV { row: -1, col: 1 },
            coord_offset: -SEARCH_GRID_STRIDE_8P + 1,
        },
        search_neighbors {
            coord: FULLPEL_MV { row: 1, col: 1 },
            coord_offset: SEARCH_GRID_STRIDE_8P + 1,
        },
    ];

    pub(super) static WARP_SEARCH_INFO: [warp_search_config; 2] = [
        warp_search_config {
            num_neighbors: 4,
            neighbors: [
                MV { row: 0, col: -1 },
                MV { row: 1, col: 0 },
                MV { row: 0, col: 1 },
                MV { row: -1, col: 0 },
                MV { row: 0, col: 0 },
                MV { row: 0, col: 0 },
                MV { row: 0, col: 0 },
                MV { row: 0, col: 0 },
            ],
            neighbor_mask: [
                (1 | (1 << 1) | (1 << 3)) as u8,
                (1 | (1 << 1) | (1 << 2)) as u8,
                ((1 << 1) | (1 << 2) | (1 << 3)) as u8,
                (1 | (1 << 2) | (1 << 3)) as u8,
                0,
                0,
                0,
                0,
            ],
        },
        warp_search_config {
            num_neighbors: 8,
            neighbors: [
                MV { row: 0, col: -1 },
                MV { row: 1, col: 0 },
                MV { row: 0, col: 1 },
                MV { row: -1, col: 0 },
                MV { row: 1, col: -1 },
                MV { row: 1, col: 1 },
                MV { row: -1, col: -1 },
                MV { row: -1, col: 1 },
            ],
            neighbor_mask: [
                (1 | (1 << 4) | (1 << 6)) as u8,
                ((1 << 1) | (1 << 4) | (1 << 5)) as u8,
                ((1 << 2) | (1 << 5) | (1 << 7)) as u8,
                ((1 << 3) | (1 << 6) | (1 << 7)) as u8,
                (1 | (1 << 1) | (1 << 4) | (1 << 5) | (1 << 6)) as u8,
                ((1 << 1) | (1 << 2) | (1 << 4) | (1 << 5) | (1 << 7)) as u8,
                (1 | (1 << 3) | (1 << 4) | (1 << 6) | (1 << 7)) as u8,
                ((1 << 2) | (1 << 3) | (1 << 5) | (1 << 6) | (1 << 7)) as u8,
            ],
        },
    ];

    #[inline]
    pub(super) fn is_fullmv_in_range(mv_limits: &FullMvLimits, mv: FULLPEL_MV) -> bool {
        let c = i32::from(mv.col);
        let r = i32::from(mv.row);
        c >= mv_limits.col_min
            && c <= mv_limits.col_max
            && r >= mv_limits.row_min
            && r <= mv_limits.row_max
    }

    #[inline]
    pub(super) fn clamp_fullmv_val(mv: FULLPEL_MV, mv_limits: &FullMvLimits) -> FULLPEL_MV {
        FULLPEL_MV {
            row: crate::aom_dsp::aom_dsp_common::clamp(
                i32::from(mv.row),
                mv_limits.row_min,
                mv_limits.row_max,
            ) as i16,
            col: crate::aom_dsp::aom_dsp_common::clamp(
                i32::from(mv.col),
                mv_limits.col_min,
                mv_limits.col_max,
            ) as i16,
        }
    }

    #[inline]
    pub(super) fn is_subpelmv_in_range(mv_limits: &SubpelMvLimits, mv: MV) -> bool {
        let c = i32::from(mv.col);
        let r = i32::from(mv.row);
        c >= mv_limits.col_min
            && c <= mv_limits.col_max
            && r >= mv_limits.row_min
            && r <= mv_limits.row_max
    }

    #[inline]
    pub(super) fn check_bounds(mv_limits: &FullMvLimits, row: i32, col: i32, range: i32) -> bool {
        row - range >= mv_limits.row_min
            && row + range <= mv_limits.row_max
            && col - range >= mv_limits.col_min
            && col + range <= mv_limits.col_max
    }

    #[inline]
    pub(super) fn offset_from_fullmv(mv: FULLPEL_MV, stride: i32) -> i32 {
        i32::from(mv.row) * stride + i32::from(mv.col)
    }

    #[inline]
    pub(super) fn offset_from_mv(mv: MV, stride: i32) -> i32 {
        (i32::from(mv.row) >> 3) * stride + (i32::from(mv.col) >> 3)
    }

    #[inline]
    pub(super) fn set_subpel_mv_search_range(
        mv_limits: &FullMvLimits,
        ref_mv: MV,
    ) -> SubpelMvLimits {
        let max_mv = ((1 << (11 - 1)) - 1) * 8;
        let minc = (mv_limits.col_min * 8).max(i32::from(ref_mv.col) - max_mv);
        let mut maxc = (mv_limits.col_max * 8).min(i32::from(ref_mv.col) + max_mv);
        let minr = (mv_limits.row_min * 8).max(i32::from(ref_mv.row) - max_mv);
        let mut maxr = (mv_limits.row_max * 8).min(i32::from(ref_mv.row) + max_mv);
        maxc = maxc.max(minc);
        maxr = maxr.max(minr);
        SubpelMvLimits {
            col_min: minc.max(-(1 << 14) + 1),
            col_max: maxc.min((1 << 14) - 1),
            row_min: minr.max(-(1 << 14) + 1),
            row_max: maxr.min((1 << 14) - 1),
        }
    }

    #[inline]
    pub(super) fn set_mv_search_range(mv_limits: &mut FullMvLimits, mv: MV) {
        let col_min =
            (((i32::from(mv.col) + 7) >> 3) - MAX_FULL_PEL_VAL).max((-(1 << 14) >> 3) + 1);
        let row_min =
            (((i32::from(mv.row) + 7) >> 3) - MAX_FULL_PEL_VAL).max((-(1 << 14) >> 3) + 1);
        let col_max = ((i32::from(mv.col) >> 3) + MAX_FULL_PEL_VAL).min((1 << 14 >> 3) - 1);
        let row_max = ((i32::from(mv.row) >> 3) + MAX_FULL_PEL_VAL).min((1 << 14 >> 3) - 1);
        mv_limits.col_min = mv_limits.col_min.max(col_min);
        mv_limits.col_max = mv_limits.col_max.min(col_max).max(mv_limits.col_min);
        mv_limits.row_min = mv_limits.row_min.max(row_min);
        mv_limits.row_max = mv_limits.row_max.min(row_max).max(mv_limits.row_min);
    }

    #[inline]
    pub(super) fn clamp_fullmv_limits_sharpness3(
        mv_limits: &mut FullMvLimits,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        width: i32,
        height: i32,
    ) {
        let top_margin = mi_row * MI_SIZE + 8;
        let left_margin = mi_col * MI_SIZE + 8;
        let bottom_margin =
            (height - i32::from(mi_size_high[bsize as usize]) * MI_SIZE - top_margin + 16)
                .max(-top_margin);
        let right_margin =
            (width - i32::from(mi_size_wide[bsize as usize]) * MI_SIZE - left_margin + 16)
                .max(-left_margin);
        mv_limits.row_min = mv_limits.row_min.max(-top_margin);
        mv_limits.row_max = mv_limits.row_max.min(bottom_margin);
        mv_limits.col_min = mv_limits.col_min.max(-left_margin);
        mv_limits.col_max = mv_limits.col_max.min(right_margin);
    }

    #[inline]
    pub(super) fn clamp_subpel_limits_sharpness3(
        mv_limits: &mut SubpelMvLimits,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        width: i32,
        height: i32,
    ) {
        let top_margin = (mi_row * MI_SIZE + 8) * 8;
        let left_margin = (mi_col * MI_SIZE + 8) * 8;
        let bottom_margin =
            ((height - i32::from(mi_size_high[bsize as usize]) * MI_SIZE - mi_row * MI_SIZE + 8)
                * 8)
            .max(-top_margin);
        let right_margin =
            ((width - i32::from(mi_size_wide[bsize as usize]) * MI_SIZE - mi_col * MI_SIZE + 8)
                * 8)
            .max(-left_margin);
        mv_limits.row_min = mv_limits.row_min.max(-top_margin);
        mv_limits.row_max = mv_limits.row_max.min(bottom_margin);
        mv_limits.col_min = mv_limits.col_min.max(-left_margin);
        mv_limits.col_max = mv_limits.col_max.min(right_margin);
    }

    #[inline]
    pub(super) fn set_mv_col_limits(
        mi_cols: i32,
        mi_col: i32,
        mi_width: i32,
        border: i32,
    ) -> (i32, i32) {
        let min1 = -(mi_col * MI_SIZE + border - 2 * AOM_INTERP_EXTEND);
        let min2 = -((mi_col + mi_width) * MI_SIZE + 2 * AOM_INTERP_EXTEND);
        let max1 = (mi_cols - mi_col - mi_width) * MI_SIZE + border - 2 * AOM_INTERP_EXTEND;
        let max2 = (mi_cols - mi_col) * MI_SIZE + 2 * AOM_INTERP_EXTEND;
        (min1.max(min2), max1.min(max2))
    }

    #[inline]
    pub(super) fn set_mv_row_limits(
        mi_rows: i32,
        mi_row: i32,
        mi_height: i32,
        border: i32,
    ) -> (i32, i32) {
        let min1 = -(mi_row * MI_SIZE + border - 2 * AOM_INTERP_EXTEND);
        let min2 = -((mi_row + mi_height) * MI_SIZE + 2 * AOM_INTERP_EXTEND);
        let max1 = (mi_rows - mi_row - mi_height) * MI_SIZE + border - 2 * AOM_INTERP_EXTEND;
        let max2 = (mi_rows - mi_row) * MI_SIZE + 2 * AOM_INTERP_EXTEND;
        (min1.max(min2), max1.min(max2))
    }

    #[inline]
    pub(super) fn init_search_range(size: i32) -> i32 {
        let mut sr = 0;
        let s = size.max(16);
        while (s << sr) < MAX_FULL_PEL_VAL {
            sr += 1;
        }
        sr.min(11 - 2)
    }

    #[inline]
    pub(super) fn mv_err_cost_from_raw(
        diff: MV,
        raw_mv_cost: Option<i32>,
        error_per_bit: i32,
        mv_cost_type: MV_COST_TYPE,
    ) -> i32 {
        let abs_sum = i32::from(diff.row).abs() + i32::from(diff.col).abs();
        match i32::from(mv_cost_type) {
            0 => {
                if let Some(c) = raw_mv_cost {
                    ((c as i64 * error_per_bit as i64 + ((1_i64) << (7 + 9 - 6 + 4) >> 1))
                        >> (7 + 9 - 6 + 4)) as i32
                } else {
                    0
                }
            }
            1 => (SSE_LAMBDA_LOWRES * abs_sum) >> 3,
            2 => (SSE_LAMBDA_MIDRES * abs_sum) >> 3,
            3 => (SSE_LAMBDA_HDRES * abs_sum) >> 3,
            4 => 0,
            _ => {
                c_assert!(
                    false,
                    c"0 && \"Invalid rd_cost_type\"",
                    c"upstream/aom/av1/encoder/mcomp.c",
                    339,
                    c"mv_err_cost"
                );
                0
            }
        }
    }

    #[inline]
    pub(super) fn mvsad_err_cost_from_raw(
        diff: MV,
        raw_mv_cost: i32,
        sad_per_bit: i32,
        mv_cost_type: MV_COST_TYPE,
    ) -> i32 {
        let abs_sum = i32::from(diff.row).abs() + i32::from(diff.col).abs();
        match i32::from(mv_cost_type) {
            0 => {
                ((raw_mv_cost as u32)
                    .wrapping_mul(sad_per_bit as u32)
                    .wrapping_add((1 << 9 >> 1) as u32)
                    >> 9) as i32
            }
            1 => (SAD_LAMBDA_LOWRES * abs_sum) >> 3,
            2 => (SAD_LAMBDA_MIDRES * abs_sum) >> 3,
            3 => (SAD_LAMBDA_HDRES * abs_sum) >> 3,
            4 => 0,
            _ => {
                c_assert!(
                    false,
                    c"0 && \"Invalid rd_cost_type\"",
                    c"upstream/aom/av1/encoder/mcomp.c",
                    375,
                    c"mvsad_err_cost"
                );
                0
            }
        }
    }

    #[inline]
    pub(super) fn estimate_obmc_mvcost_from_raw(
        raw_mv_cost: i32,
        error_per_bit: i32,
        mv_cost_type: MV_COST_TYPE,
    ) -> i32 {
        match i32::from(mv_cost_type) {
            0 => ((raw_mv_cost * error_per_bit + 4096) >> 13) as u32 as i32,
            4 => 0,
            _ => {
                c_assert!(
                    false,
                    c"0 && \"L1 norm is not tuned for estimated obmc mvcost\"",
                    c"upstream/aom/av1/encoder/mcomp.c",
                    3733,
                    c"estimate_obmc_mvcost"
                );
                0
            }
        }
    }

    #[inline]
    fn empty_search_site_config(stride: i32) -> search_site_config {
        search_site_config {
            site: [[search_site {
                mv: FULLPEL_MV { row: 0, col: 0 },
                offset: 0,
            }; 17]; 22],
            num_search_steps: 0,
            searches_per_step: [0; 22],
            radius: [0; 22],
            stride,
        }
    }

    pub(super) fn build_dsmotion_compensation(stride: i32, level: i32) -> search_site_config {
        let mut cfg = empty_search_site_config(stride);
        let mut num_search_steps = 0;
        let mut stage_index = MAX_MVSEARCH_STEPS - 1;
        let mut radius = if level > 0 {
            MAX_FIRST_STEP / 4
        } else {
            MAX_FIRST_STEP
        };
        while radius > 0 {
            let r = radius as i16;
            let mvs = [
                FULLPEL_MV { row: 0, col: 0 },
                FULLPEL_MV { row: -r, col: 0 },
                FULLPEL_MV { row: r, col: 0 },
                FULLPEL_MV { row: 0, col: -r },
                FULLPEL_MV { row: 0, col: r },
                FULLPEL_MV { row: -r, col: -r },
                FULLPEL_MV { row: r, col: r },
                FULLPEL_MV { row: -r, col: r },
                FULLPEL_MV { row: r, col: -r },
            ];
            for (i, &mv) in mvs.iter().enumerate() {
                cfg.site[stage_index as usize][i] = search_site {
                    mv,
                    offset: offset_from_fullmv(mv, stride),
                };
            }
            cfg.searches_per_step[stage_index as usize] = 8;
            cfg.radius[stage_index as usize] = radius;
            if level == 0 || (stage_index < 9 && level != 0) {
                radius /= 2;
            }
            stage_index -= 1;
            num_search_steps += 1;
        }
        cfg.num_search_steps = num_search_steps;
        cfg
    }

    pub(super) fn build_motion_fpf(stride: i32) -> search_site_config {
        let mut cfg = empty_search_site_config(stride);
        let mut num_search_steps = 0;
        let mut stage_index = MAX_MVSEARCH_STEPS - 1;
        let mut radius = MAX_FIRST_STEP;
        while radius > 0 {
            let tan_radius = ((0.41f64 * radius as f64) as i32).max(1) as i16;
            let num_search_pts = if radius == 1 { 8 } else { 12 };
            let r = radius as i16;
            let mvs = [
                FULLPEL_MV { row: 0, col: 0 },
                FULLPEL_MV { row: -r, col: 0 },
                FULLPEL_MV { row: r, col: 0 },
                FULLPEL_MV { row: 0, col: -r },
                FULLPEL_MV { row: 0, col: r },
                FULLPEL_MV {
                    row: -r,
                    col: -tan_radius,
                },
                FULLPEL_MV {
                    row: r,
                    col: tan_radius,
                },
                FULLPEL_MV {
                    row: -tan_radius,
                    col: r,
                },
                FULLPEL_MV {
                    row: tan_radius,
                    col: -r,
                },
                FULLPEL_MV {
                    row: -r,
                    col: tan_radius,
                },
                FULLPEL_MV {
                    row: r,
                    col: -tan_radius,
                },
                FULLPEL_MV {
                    row: tan_radius,
                    col: r,
                },
                FULLPEL_MV {
                    row: -tan_radius,
                    col: -r,
                },
            ];
            for (i, &mv) in mvs[..=num_search_pts].iter().enumerate() {
                cfg.site[stage_index as usize][i] = search_site {
                    mv,
                    offset: offset_from_fullmv(mv, stride),
                };
            }
            cfg.searches_per_step[stage_index as usize] = num_search_pts as i32;
            cfg.radius[stage_index as usize] = radius;
            stage_index -= 1;
            num_search_steps += 1;
            radius /= 2;
        }
        cfg.num_search_steps = num_search_steps;
        cfg
    }

    pub(super) fn build_motion_compensation_nstep(stride: i32, level: i32) -> search_site_config {
        let mut cfg = empty_search_site_config(stride);
        let mut num_search_steps = 0;
        let mut radius = 1i32;
        let num_stages = if level > 0 { 16 } else { 15 };
        for stage_index in 0..num_stages {
            let mut tan_radius = ((0.41f64 * radius as f64) as i32).max(1);
            let mut num_search_pts = 12usize;
            if radius <= 5 || level > 0 {
                tan_radius = radius;
                num_search_pts = 8;
            }
            let r = radius as i16;
            let tr = tan_radius as i16;
            let mvs = [
                FULLPEL_MV { row: 0, col: 0 },
                FULLPEL_MV { row: -r, col: 0 },
                FULLPEL_MV { row: r, col: 0 },
                FULLPEL_MV { row: 0, col: -r },
                FULLPEL_MV { row: 0, col: r },
                FULLPEL_MV { row: -r, col: -tr },
                FULLPEL_MV { row: r, col: tr },
                FULLPEL_MV { row: -tr, col: r },
                FULLPEL_MV { row: tr, col: -r },
                FULLPEL_MV { row: -r, col: tr },
                FULLPEL_MV { row: r, col: -tr },
                FULLPEL_MV { row: tr, col: r },
                FULLPEL_MV { row: -tr, col: -r },
            ];
            for (i, &mv) in mvs[..=num_search_pts].iter().enumerate() {
                cfg.site[stage_index as usize][i] = search_site {
                    mv,
                    offset: offset_from_fullmv(mv, stride),
                };
            }
            cfg.searches_per_step[stage_index as usize] = num_search_pts as i32;
            cfg.radius[stage_index as usize] = radius;
            num_search_steps += 1;
            if stage_index < 12 {
                let scaled = radius as f64 * 1.5f64 + 0.5f64;
                let next = (radius + 1) as f64;
                radius = (if scaled > next { scaled } else { next }) as i32;
            }
        }
        cfg.num_search_steps = num_search_steps;
        cfg
    }

    pub(super) fn build_motion_compensation_bigdia(stride: i32) -> search_site_config {
        let mut cfg = empty_search_site_config(stride);
        let mut radius = 1i32;
        for i in 0..MAX_PATTERN_SCALES as usize {
            let num_cands = if i == 0 { 4 } else { 8 };
            cfg.searches_per_step[i] = num_cands;
            cfg.radius[i] = radius;
            let cands: [FULLPEL_MV; 8] = if i == 0 {
                [
                    FULLPEL_MV { row: 0, col: -1 },
                    FULLPEL_MV { row: 1, col: 0 },
                    FULLPEL_MV { row: 0, col: 1 },
                    FULLPEL_MV { row: -1, col: 0 },
                    FULLPEL_MV { row: 0, col: 0 },
                    FULLPEL_MV { row: 0, col: 0 },
                    FULLPEL_MV { row: 0, col: 0 },
                    FULLPEL_MV { row: 0, col: 0 },
                ]
            } else {
                let s = (1_i32 << (i - 1)) as i16;
                let s2 = (1_i32 << i) as i16;
                [
                    FULLPEL_MV { row: -s, col: -s },
                    FULLPEL_MV { row: 0, col: -s2 },
                    FULLPEL_MV { row: s, col: -s },
                    FULLPEL_MV { row: s2, col: 0 },
                    FULLPEL_MV { row: s, col: s },
                    FULLPEL_MV { row: 0, col: s2 },
                    FULLPEL_MV { row: -s, col: s },
                    FULLPEL_MV { row: -s2, col: 0 },
                ]
            };
            for j in 0..MAX_PATTERN_CANDIDATES as usize {
                let mv = cands[j];
                cfg.site[i][j] = search_site {
                    mv,
                    offset: offset_from_fullmv(mv, stride),
                };
            }
            radius *= 2;
        }
        cfg.num_search_steps = MAX_PATTERN_SCALES;
        cfg
    }

    pub(super) fn build_motion_compensation_hex(stride: i32) -> search_site_config {
        let mut cfg = empty_search_site_config(stride);
        let mut radius = 1i32;
        for i in 0..MAX_PATTERN_SCALES as usize {
            let num_cands = if i == 0 { 8 } else { 6 };
            cfg.searches_per_step[i] = num_cands;
            cfg.radius[i] = radius;
            let cands: [FULLPEL_MV; 8] = if i == 0 {
                [
                    FULLPEL_MV { row: -1, col: -1 },
                    FULLPEL_MV { row: 0, col: -1 },
                    FULLPEL_MV { row: 1, col: -1 },
                    FULLPEL_MV { row: 1, col: 0 },
                    FULLPEL_MV { row: 1, col: 1 },
                    FULLPEL_MV { row: 0, col: 1 },
                    FULLPEL_MV { row: -1, col: 1 },
                    FULLPEL_MV { row: -1, col: 0 },
                ]
            } else {
                let s = (1_i32 << (i - 1)) as i16;
                let s2 = (1_i32 << i) as i16;
                [
                    FULLPEL_MV { row: -s, col: -s2 },
                    FULLPEL_MV { row: s, col: -s2 },
                    FULLPEL_MV { row: s2, col: 0 },
                    FULLPEL_MV { row: s, col: s2 },
                    FULLPEL_MV { row: -s, col: s2 },
                    FULLPEL_MV { row: -s2, col: 0 },
                    FULLPEL_MV { row: 0, col: 0 },
                    FULLPEL_MV { row: 0, col: 0 },
                ]
            };
            for j in 0..num_cands as usize {
                let mv = cands[j];
                cfg.site[i][j] = search_site {
                    mv,
                    offset: offset_from_fullmv(mv, stride),
                };
            }
            radius *= 2;
        }
        cfg.num_search_steps = MAX_PATTERN_SCALES;
        cfg
    }

    #[inline]
    pub(super) fn pattern_search_step_for_method(
        search_method: SEARCH_METHODS,
        search_step: i32,
    ) -> Option<(i32, bool)> {
        match i32::from(search_method) {
            7 => Some((search_step.max(11 - 3), false)),
            8 => Some((search_step.max(11 - 1), false)),
            6 => Some((search_step.max(11 - 2), false)),
            4 | 5 => Some((search_step, true)),
            _ => None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn pattern_search_core<FSad1, FSad3, FSad4, FCost>(
        start_mv: FULLPEL_MV,
        cfg: &search_site_config,
        mv_limits: &FullMvLimits,
        mut search_step: i32,
        do_init_search: bool,
        mut cost_list: Option<&mut [i32; 5]>,
        mut sad1: FSad1,
        mut sad3: FSad3,
        mut sad4: FSad4,
        mut mvsad_cost: FCost,
    ) -> (FULLPEL_MV, bool)
    where
        FSad1: FnMut(isize) -> i32,
        FSad3: FnMut([isize; 4]) -> [u32; 4],
        FSad4: FnMut([isize; 4]) -> [u32; 4],
        FCost: FnMut(FULLPEL_MV) -> i32,
    {
        const SEARCH_STEPS: [i32; 11] = [10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0];
        let last_is_4 = cfg.searches_per_step[0] == 4;
        search_step = search_step.min(11 - 1);
        c_assert!(
            search_step >= 0,
            c"search_step >= 0",
            c"upstream/aom/av1/encoder/mcomp.c",
            1026,
            c"pattern_search"
        );
        let mut best_init_s = SEARCH_STEPS[search_step as usize];
        let start_mv = clamp_fullmv_val(start_mv, mv_limits);
        let mut br = i32::from(start_mv.row);
        let mut bc = i32::from(start_mv.col);
        let mut center_off = offset_from_fullmv(start_mv, cfg.stride) as isize;
        let mut best_mv = FULLPEL_MV { row: 0, col: 0 };

        if let Some(cl) = cost_list.as_deref_mut() {
            *cl = [i32::MAX; 5];
        }
        let mut costlist_has_sad = false;
        let mut raw_bestsad = sad1(center_off) as u32;
        let mut bestsad = raw_bestsad.wrapping_add(mvsad_cost(start_mv) as u32);
        let mut k = -1i32;

        #[inline]
        fn try_update<FCost: FnMut(FULLPEL_MV) -> i32>(
            this_sad: u32,
            mv: FULLPEL_MV,
            bestsad: &mut u32,
            raw_bestsad: &mut u32,
            best_mv: &mut FULLPEL_MV,
            mvsad_cost: &mut FCost,
        ) -> bool {
            if this_sad >= *bestsad {
                return false;
            }
            let sad = this_sad.wrapping_add(mvsad_cost(mv) as u32);
            if sad < *bestsad {
                *raw_bestsad = this_sad;
                *bestsad = sad;
                *best_mv = mv;
                true
            } else {
                false
            }
        }

        macro_rules! eval_sad4 {
            ($step:expr, $cand_start:expr, $best_site:expr, $cl_opt:expr) => {{
                let sites = &cfg.site[$step as usize];
                let cs = $cand_start as usize;
                let offs = [
                    center_off + sites[cs].offset as isize,
                    center_off + sites[cs + 1].offset as isize,
                    center_off + sites[cs + 2].offset as isize,
                    center_off + sites[cs + 3].offset as isize,
                ];
                let sads = sad4(offs);
                if let Some(cl) = $cl_opt {
                    cl[1] = sads[0] as i32;
                    cl[2] = sads[1] as i32;
                    cl[3] = sads[2] as i32;
                    cl[4] = sads[3] as i32;
                }
                for j in 0..4usize {
                    let s = sites[cs + j];
                    let mv = FULLPEL_MV {
                        row: (br + i32::from(s.mv.row)) as i16,
                        col: (bc + i32::from(s.mv.col)) as i16,
                    };
                    if try_update(
                        sads[j],
                        mv,
                        &mut bestsad,
                        &mut raw_bestsad,
                        &mut best_mv,
                        &mut mvsad_cost,
                    ) {
                        $best_site = (cs + j) as i32;
                    }
                }
            }};
        }

        macro_rules! eval_sad_range {
            ($step:expr, $num_cands:expr, $cand_start:expr, $best_site:expr, $cl_opt:expr) => {{
                let sites = &cfg.site[$step as usize];
                let mut i = $cand_start;
                while i < $num_cands {
                    let s = sites[i as usize];
                    let mv = FULLPEL_MV {
                        row: (br + i32::from(s.mv.row)) as i16,
                        col: (bc + i32::from(s.mv.col)) as i16,
                    };
                    if is_fullmv_in_range(mv_limits, mv) {
                        let thissad = sad1(center_off + s.offset as isize);
                        if let Some(cl) = $cl_opt.as_deref_mut() {
                            cl[(i + 1) as usize] = thissad;
                        }
                        if try_update(
                            thissad as u32,
                            mv,
                            &mut bestsad,
                            &mut raw_bestsad,
                            &mut best_mv,
                            &mut mvsad_cost,
                        ) {
                            $best_site = i;
                        }
                    }
                    i += 1;
                }
            }};
        }

        macro_rules! eval_sad3_or_indices {
            ($step:expr, $indices:expr, $best_site:expr, $cl_opt:expr) => {{
                let sites = &cfg.site[$step as usize];
                if check_bounds(mv_limits, br, bc, 1 << $step) {
                    let offs = [
                        center_off + sites[$indices[0] as usize].offset as isize,
                        center_off + sites[$indices[1] as usize].offset as isize,
                        center_off + sites[$indices[2] as usize].offset as isize,
                        center_off,
                    ];
                    let sads = sad3(offs);
                    for j in 0..3usize {
                        let idx = $indices[j] as usize;
                        let s = sites[idx];
                        let mv = FULLPEL_MV {
                            row: (br + i32::from(s.mv.row)) as i16,
                            col: (bc + i32::from(s.mv.col)) as i16,
                        };
                        if try_update(
                            sads[j],
                            mv,
                            &mut bestsad,
                            &mut raw_bestsad,
                            &mut best_mv,
                            &mut mvsad_cost,
                        ) {
                            $best_site = j as i32;
                        }
                    }
                    if let Some(cl) = $cl_opt {
                        for j in 0..3usize {
                            cl[($indices[j] + 1) as usize] = sads[j] as i32;
                        }
                    }
                } else {
                    for i in 0..PATTERN_CANDIDATES_REF as usize {
                        let idx = $indices[i] as usize;
                        let s = sites[idx];
                        let mv = FULLPEL_MV {
                            row: (br + i32::from(s.mv.row)) as i16,
                            col: (bc + i32::from(s.mv.col)) as i16,
                        };
                        if !is_fullmv_in_range(mv_limits, mv) {
                            if let Some(cl) = $cl_opt.as_deref_mut() {
                                cl[idx + 1] = i32::MAX;
                            }
                        } else {
                            let thissad = sad1(center_off + s.offset as isize);
                            if let Some(cl) = $cl_opt.as_deref_mut() {
                                cl[idx + 1] = thissad;
                            }
                            if try_update(
                                thissad as u32,
                                mv,
                                &mut bestsad,
                                &mut raw_bestsad,
                                &mut best_mv,
                                &mut mvsad_cost,
                            ) {
                                $best_site = i as i32;
                            }
                        }
                    }
                }
            }};
        }

        if do_init_search {
            let s = best_init_s;
            best_init_s = -1;
            for t in 0..=s {
                let mut best_site = -1i32;
                let num_c = cfg.searches_per_step[t as usize];
                if check_bounds(mv_limits, br, bc, 1 << t) {
                    let loops4 = num_c >> 2;
                    for i in 0..loops4 {
                        eval_sad4!(t, i * 4, best_site, None::<&mut [i32; 5]>);
                    }
                    // Preserve upstream `remaining_cand` vs `loops4 * 4` loop bounds verbatim.
                    eval_sad_range!(t, num_c % 4, loops4 * 4, best_site, None::<&mut [i32; 5]>);
                } else {
                    eval_sad_range!(t, num_c, 0, best_site, None::<&mut [i32; 5]>);
                }
                if best_site != -1 {
                    best_init_s = t;
                    k = best_site;
                }
            }
            if best_init_s != -1 {
                let site = cfg.site[best_init_s as usize][k as usize];
                br += i32::from(site.mv.row);
                bc += i32::from(site.mv.col);
                center_off += site.offset as isize;
            }
        }

        if best_init_s != -1 {
            let last_s = i32::from(last_is_4 && cost_list.is_some());
            let mut best_site = -1i32;
            let mut s = best_init_s;
            while s >= last_s {
                let num_c = cfg.searches_per_step[s as usize];
                let mut do_refine = true;
                if !do_init_search || s != best_init_s {
                    if check_bounds(mv_limits, br, bc, 1 << s) {
                        let loops4 = num_c >> 2;
                        for i in 0..loops4 {
                            eval_sad4!(s, i * 4, best_site, None::<&mut [i32; 5]>);
                        }
                        eval_sad_range!(s, num_c % 4, loops4 * 4, best_site, None::<&mut [i32; 5]>);
                    } else {
                        eval_sad_range!(s, num_c, 0, best_site, None::<&mut [i32; 5]>);
                    }
                    if best_site == -1 {
                        do_refine = false;
                    } else {
                        let site = cfg.site[s as usize][best_site as usize];
                        br += i32::from(site.mv.row);
                        bc += i32::from(site.mv.col);
                        center_off += site.offset as isize;
                        k = best_site;
                    }
                }
                if do_refine {
                    loop {
                        best_site = -1;
                        let indices = [
                            if k == 0 { num_c - 1 } else { k - 1 },
                            k,
                            if k == num_c - 1 { 0 } else { k + 1 },
                        ];
                        eval_sad3_or_indices!(s, indices, best_site, None::<&mut [i32; 5]>);
                        if best_site != -1 {
                            k = indices[best_site as usize];
                            let site = cfg.site[s as usize][k as usize];
                            br += i32::from(site.mv.row);
                            bc += i32::from(site.mv.col);
                            center_off += site.offset as isize;
                        } else {
                            break;
                        }
                    }
                }
                s -= 1;
            }
            if s == 0 {
                if let Some(cl) = cost_list.as_deref_mut() {
                    cl[0] = raw_bestsad as i32;
                }
                costlist_has_sad = true;
                c_assert!(
                    cfg.searches_per_step[0] == 4,
                    c"num_candidates[s] == 4",
                    c"upstream/aom/av1/encoder/mcomp.c",
                    1159,
                    c"pattern_search"
                );
                if !do_init_search || s != best_init_s {
                    if check_bounds(mv_limits, br, bc, 1) {
                        eval_sad4!(0, 0, best_site, cost_list.as_deref_mut());
                    } else {
                        eval_sad_range!(0, 4, 0, best_site, cost_list.as_deref_mut());
                    }
                    if best_site != -1 {
                        let site = cfg.site[0][best_site as usize];
                        br += i32::from(site.mv.row);
                        bc += i32::from(site.mv.col);
                        center_off += site.offset as isize;
                        k = best_site;
                    }
                }
                while best_site != -1 {
                    best_site = -1;
                    let indices = [
                        if k == 0 { 3 } else { k - 1 },
                        k,
                        if k == 3 { 0 } else { k + 1 },
                    ];
                    if let Some(cl) = cost_list.as_deref_mut() {
                        let prev0 = cl[0];
                        cl[1] = i32::MAX;
                        cl[2] = i32::MAX;
                        cl[3] = i32::MAX;
                        cl[4] = i32::MAX;
                        cl[((k + 2) % 4 + 1) as usize] = prev0;
                        cl[0] = raw_bestsad as i32;
                    }
                    eval_sad3_or_indices!(0, indices, best_site, cost_list.as_deref_mut());
                    if best_site != -1 {
                        k = indices[best_site as usize];
                        let site = cfg.site[0][k as usize];
                        br += i32::from(site.mv.row);
                        bc += i32::from(site.mv.col);
                        center_off += site.offset as isize;
                    }
                }
            }
        }
        (
            FULLPEL_MV {
                row: br as i16,
                col: bc as i16,
            },
            costlist_has_sad,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn diamond_search_sad_core<FSad1, FSad4, FCost>(
        start_mv: FULLPEL_MV,
        start_mv_sad: u32,
        cfg: &search_site_config,
        mv_limits: &FullMvLimits,
        search_step: i32,
        is_compound: bool,
        mut second_best_mv: FULLPEL_MV,
        mut sad1: FSad1,
        mut sad4: FSad4,
        mut mvsad_cost: FCost,
    ) -> (i32, FULLPEL_MV, FULLPEL_MV, i32)
    where
        FSad1: FnMut(isize) -> u32,
        FSad4: FnMut([isize; 4]) -> [u32; 4],
        FCost: FnMut(FULLPEL_MV) -> i32,
    {
        let mut is_off_center = false;
        let mut num_center_steps = 0;
        let tot_steps = cfg.num_search_steps - search_step;
        let mut best_mv = start_mv;
        let mut best_off = offset_from_fullmv(start_mv, cfg.stride) as isize;
        let mut bestsad = start_mv_sad;

        let mut step = tot_steps - 1;
        while step >= 0 {
            let sites = &cfg.site[step as usize];
            let num_searches = cfg.searches_per_step[step as usize] as usize;
            let mut best_site = 0usize;

            let use_sdx4 = !is_compound
                && (i32::from(best_mv.row) + i32::from(sites[1].mv.row) >= mv_limits.row_min)
                && (i32::from(best_mv.row) + i32::from(sites[2].mv.row) <= mv_limits.row_max)
                && (i32::from(best_mv.col) + i32::from(sites[3].mv.col) >= mv_limits.col_min)
                && (i32::from(best_mv.col) + i32::from(sites[4].mv.col) <= mv_limits.col_max);

            if use_sdx4 {
                let mut idx = 1usize;
                while idx <= num_searches {
                    let offs = [
                        best_off + sites[idx].offset as isize,
                        best_off + sites[idx + 1].offset as isize,
                        best_off + sites[idx + 2].offset as isize,
                        best_off + sites[idx + 3].offset as isize,
                    ];
                    let sads = sad4(offs);
                    for j in 0..4usize {
                        let s_idx = idx + j;
                        if sads[j] < bestsad {
                            let mv = FULLPEL_MV {
                                row: (i32::from(best_mv.row) + i32::from(sites[s_idx].mv.row))
                                    as i16,
                                col: (i32::from(best_mv.col) + i32::from(sites[s_idx].mv.col))
                                    as i16,
                            };
                            let thissad = sads[j].wrapping_add(mvsad_cost(mv) as u32);
                            if thissad < bestsad {
                                bestsad = thissad;
                                best_site = s_idx;
                            }
                        }
                    }
                    idx += 4;
                }
            } else {
                for idx in 1..=num_searches {
                    let mv = FULLPEL_MV {
                        row: (i32::from(best_mv.row) + i32::from(sites[idx].mv.row)) as i16,
                        col: (i32::from(best_mv.col) + i32::from(sites[idx].mv.col)) as i16,
                    };
                    if is_fullmv_in_range(mv_limits, mv) {
                        let mut thissad = sad1(best_off + sites[idx].offset as isize);
                        if thissad < bestsad {
                            thissad = thissad.wrapping_add(mvsad_cost(mv) as u32);
                            if thissad < bestsad {
                                bestsad = thissad;
                                best_site = idx;
                            }
                        }
                    }
                }
            }

            if best_site != 0 {
                second_best_mv = best_mv;
                best_mv.row = (i32::from(best_mv.row) + i32::from(sites[best_site].mv.row)) as i16;
                best_mv.col = (i32::from(best_mv.col) + i32::from(sites[best_site].mv.col)) as i16;
                best_off += sites[best_site].offset as isize;
                is_off_center = true;
            }
            if !is_off_center {
                num_center_steps += 1;
            }
            if best_site == 0 && step > 2 {
                let mut next_step_size = cfg.radius[(step - 1) as usize];
                while next_step_size == cfg.radius[step as usize] && step > 2 {
                    num_center_steps += 1;
                    step -= 1;
                    next_step_size = cfg.radius[(step - 1) as usize];
                }
            }
            step -= 1;
        }

        (bestsad as i32, best_mv, second_best_mv, num_center_steps)
    }

    pub(super) fn exhaustive_mesh_bounds(
        start_mv: FULLPEL_MV,
        mv_limits: &FullMvLimits,
        range: i32,
    ) -> (i32, i32, i32, i32) {
        let start_row = (-range).max(mv_limits.row_min - i32::from(start_mv.row));
        let start_col = (-range).max(mv_limits.col_min - i32::from(start_mv.col));
        let end_row = range.min(mv_limits.row_max - i32::from(start_mv.row));
        let end_col = range.min(mv_limits.col_max - i32::from(start_mv.col));
        (start_row, end_row, start_col, end_col)
    }

    pub(super) fn exhaustive_initial_range_interval(
        mut range: i32,
        mut interval: i32,
        best_mv: FULLPEL_MV,
        fine_search_interval: bool,
    ) -> Option<(i32, i32)> {
        const K_MIN_RANGE: i32 = 7;
        const K_MAX_RANGE: i32 = 256;
        const K_MIN_INTERVAL: i32 = 1;
        if !(K_MIN_RANGE..=K_MAX_RANGE).contains(&range)
            || interval < K_MIN_INTERVAL
            || interval > range
        {
            return None;
        }
        let baseline_divisor = range / interval;
        let max_comp = i32::from(best_mv.row)
            .abs()
            .max(i32::from(best_mv.col).abs());
        range = range.max((5 * max_comp) / 4).min(K_MAX_RANGE);
        interval = interval.max(range / baseline_divisor);
        if fine_search_interval {
            interval = interval.min(4);
        }
        Some((range, interval))
    }

    pub(super) fn refining_search_8p_core<FSad, FCost>(
        start_mv: FULLPEL_MV,
        mv_limits: &FullMvLimits,
        mut eval_sad: FSad,
        mut mvsad_cost: FCost,
    ) -> (i32, FULLPEL_MV)
    where
        FSad: FnMut(FULLPEL_MV) -> u32,
        FCost: FnMut(FULLPEL_MV) -> i32,
    {
        let mut grid = [0u8; 49];
        let mut grid_center = SEARCH_GRID_CENTER_8P;
        let mut best_mv = clamp_fullmv_val(start_mv, mv_limits);
        let mut best_sad = eval_sad(best_mv).wrapping_add(mvsad_cost(best_mv) as u32);
        grid[grid_center as usize] = 1;

        for _ in 0..SEARCH_RANGE_8P {
            let mut best_site = -1i32;
            for (j, nb) in REFINE_8P_NEIGHBORS.iter().enumerate() {
                let grid_coord = grid_center + nb.coord_offset;
                if grid[grid_coord as usize] == 1 {
                    continue;
                }
                grid[grid_coord as usize] = 1;
                let mv = FULLPEL_MV {
                    row: (i32::from(best_mv.row) + i32::from(nb.coord.row)) as i16,
                    col: (i32::from(best_mv.col) + i32::from(nb.coord.col)) as i16,
                };
                if is_fullmv_in_range(mv_limits, mv) {
                    let mut sad = eval_sad(mv);
                    if sad < best_sad {
                        sad = sad.wrapping_add(mvsad_cost(mv) as u32);
                        if sad < best_sad {
                            best_sad = sad;
                            best_site = j as i32;
                        }
                    }
                }
            }
            if best_site == -1 {
                break;
            }
            let nb = REFINE_8P_NEIGHBORS[best_site as usize];
            best_mv.row = (i32::from(best_mv.row) + i32::from(nb.coord.row)) as i16;
            best_mv.col = (i32::from(best_mv.col) + i32::from(nb.coord.col)) as i16;
            grid_center += nb.coord_offset;
        }
        (best_sad as i32, best_mv)
    }

    pub(super) fn should_run_mesh_search(
        mut run_mesh_search: bool,
        search_method: SEARCH_METHODS,
        is_compound: bool,
        force_mesh_thresh: i32,
        bsize: BLOCK_SIZE,
        var: i32,
        is_intra_mode: bool,
        prune_mesh_search: bool,
        mesh_mv_diff_thresh: i32,
        start_mv: FULLPEL_MV,
        best_mv: FULLPEL_MV,
    ) -> bool {
        if !run_mesh_search
            && (u32::from(search_method) == NSTEP || u32::from(search_method) == NSTEP_8PT)
            && !is_compound
        {
            let shift = 10
                - (i32::from(mi_size_wide_log2[bsize as usize])
                    + i32::from(mi_size_high_log2[bsize as usize]));
            let exhaustive_thr = force_mesh_thresh >> shift;
            if var > exhaustive_thr {
                run_mesh_search = true;
            }
        }
        if !is_intra_mode && prune_mesh_search {
            let diff = (i32::from(start_mv.row) - i32::from(best_mv.row))
                .abs()
                .max((i32::from(start_mv.col) - i32::from(best_mv.col)).abs());
            if diff <= mesh_mv_diff_thresh {
                run_mesh_search = false;
            }
        }
        run_mesh_search
    }

    #[inline]
    pub(super) fn should_retry_full_sad(bsize: BLOCK_SIZE, sad: i32, skip_sad: i32) -> bool {
        let thresh = 1
            << (i32::from(mi_size_wide_log2[bsize as usize])
                + i32::from(mi_size_high_log2[bsize as usize]));
        sad > thresh && (skip_sad - sad).abs() * 10 >= sad.max(1) * 9
    }

    pub(super) fn vector_match_core(
        search_size_top: i32,
        search_size_bottom: i32,
        full_search: bool,
        mut eval_var: impl FnMut(i32) -> i32,
    ) -> (i32, i32) {
        let bw = search_size_top + search_size_bottom;
        let mut best_sad = i32::MAX;
        let mut offset = 0;
        if full_search {
            for d in 0..=bw {
                let this_sad = eval_var(d);
                if this_sad < best_sad {
                    best_sad = this_sad;
                    offset = d;
                }
            }
            return (offset - search_size_top, best_sad);
        }
        let mut d = 0;
        while d <= bw {
            let this_sad = eval_var(d);
            if this_sad < best_sad {
                best_sad = this_sad;
                offset = d;
            }
            d += 16;
        }
        let mut center = offset;
        for step in [8, 4, 2, 1] {
            offset = center;
            for delta in [-step, step] {
                let pos = offset + delta;
                if (0..=bw).contains(&pos) {
                    let this_sad = eval_var(pos);
                    if this_sad < best_sad {
                        best_sad = this_sad;
                        center = pos;
                    }
                }
            }
        }
        (center - search_size_top, best_sad)
    }

    pub(super) fn int_pro_search_bounds(
        mi_row: i32,
        mi_col: i32,
        bw: i32,
        bh: i32,
        width: i32,
        height: i32,
        border_in_pixels: i32,
        me_search_size_col: i32,
        me_search_size_row: i32,
        scroll_superblock: bool,
        is_var_part: bool,
    ) -> (i32, i32, i32, i32) {
        let border = (border_in_pixels >> 4) << 4;
        let mut left = me_search_size_col;
        let mut right = me_search_size_col;
        let mut top = me_search_size_row;
        let mut bottom = me_search_size_row;

        if scroll_superblock && is_var_part {
            if (mi_col << 2) - left < -border {
                left = (mi_col << 2) + border;
            }
            if (mi_col << 2) + right + bw > width + border {
                right = width + border - (mi_col << 2) - bw;
            }
        } else if (mi_col << 2) - left < -border || (mi_col << 2) + right + bw > width + border {
            left = border.min((mi_col << 2) + border);
            right = border.min(width + border - (mi_col << 2) - bw);
        }

        if scroll_superblock && is_var_part {
            if (mi_row << 2) - top < -border {
                top = (mi_row << 2) + border;
            }
            if (mi_row << 2) + bottom + bh > height + border {
                bottom = height + border - (mi_row << 2) - bh;
            }
        } else if (mi_row << 2) - top < -border || (mi_row << 2) + bottom + bh > height + border {
            top = border.min((mi_row << 2) + border);
            bottom = border.min(height + border - (mi_row << 2) - bh);
        }

        (left & !15, right & !15, top & !15, bottom & !15)
    }

    pub(super) fn obmc_refining_search_core<FSad, FCost>(
        start_mv: FULLPEL_MV,
        mv_limits: &FullMvLimits,
        mut eval_sad: FSad,
        mut mvsad_cost: FCost,
    ) -> (i32, FULLPEL_MV)
    where
        FSad: FnMut(FULLPEL_MV) -> u32,
        FCost: FnMut(FULLPEL_MV) -> i32,
    {
        const NEIGHBORS: [FULLPEL_MV; 4] = [
            FULLPEL_MV { row: -1, col: 0 },
            FULLPEL_MV { row: 0, col: -1 },
            FULLPEL_MV { row: 0, col: 1 },
            FULLPEL_MV { row: 1, col: 0 },
        ];
        let mut best_mv = start_mv;
        let mut best_sad = eval_sad(best_mv).wrapping_add(mvsad_cost(best_mv) as u32);
        for _ in 0..8 {
            let mut best_site = -1i32;
            for (j, &nb) in NEIGHBORS.iter().enumerate() {
                let mv = FULLPEL_MV {
                    row: (i32::from(best_mv.row) + i32::from(nb.row)) as i16,
                    col: (i32::from(best_mv.col) + i32::from(nb.col)) as i16,
                };
                if is_fullmv_in_range(mv_limits, mv) {
                    let mut sad = eval_sad(mv);
                    if sad < best_sad {
                        sad = sad.wrapping_add(mvsad_cost(mv) as u32);
                        if sad < best_sad {
                            best_sad = sad;
                            best_site = j as i32;
                        }
                    }
                }
            }
            if best_site == -1 {
                break;
            }
            let nb = NEIGHBORS[best_site as usize];
            best_mv.row = (i32::from(best_mv.row) + i32::from(nb.row)) as i16;
            best_mv.col = (i32::from(best_mv.col) + i32::from(nb.col)) as i16;
        }
        (best_sad as i32, best_mv)
    }

    pub(super) fn obmc_diamond_search_core<FSad, FCost>(
        start_mv: FULLPEL_MV,
        cfg: &search_site_config,
        mv_limits: &FullMvLimits,
        search_step: i32,
        mut eval_sad_off: FSad,
        mut mvsad_cost: FCost,
    ) -> (i32, FULLPEL_MV, i32)
    where
        FSad: FnMut(isize) -> u32,
        FCost: FnMut(FULLPEL_MV) -> i32,
    {
        let start_mv = clamp_fullmv_val(start_mv, mv_limits);
        let init_off = offset_from_fullmv(start_mv, cfg.stride) as isize;
        let mut best_off = init_off;
        let mut best_mv = start_mv;
        let mut num00 = 0;
        let mut best_sad = eval_sad_off(best_off).wrapping_add(mvsad_cost(best_mv) as u32) as i32;
        let tot_steps = cfg.num_search_steps - search_step;

        let mut step = tot_steps - 1;
        while step >= 0 {
            let sites = &cfg.site[step as usize];
            let mut best_site = 0usize;
            for idx in 1..=(cfg.searches_per_step[step as usize] as usize) {
                let mv = FULLPEL_MV {
                    row: (i32::from(best_mv.row) + i32::from(sites[idx].mv.row)) as i16,
                    col: (i32::from(best_mv.col) + i32::from(sites[idx].mv.col)) as i16,
                };
                if is_fullmv_in_range(mv_limits, mv) {
                    let mut sad = eval_sad_off(best_off + sites[idx].offset as isize) as i32;
                    if sad < best_sad {
                        sad += mvsad_cost(mv);
                        if sad < best_sad {
                            best_sad = sad;
                            best_site = idx;
                        }
                    }
                }
            }
            if best_site != 0 {
                best_mv.row = (i32::from(best_mv.row) + i32::from(sites[best_site].mv.row)) as i16;
                best_mv.col = (i32::from(best_mv.col) + i32::from(sites[best_site].mv.col)) as i16;
                best_off += sites[best_site].offset as isize;
            } else if best_off == init_off {
                num00 += 1;
            }
            step -= 1;
        }
        (best_sad, best_mv, num00)
    }

    #[inline]
    pub(super) fn get_subpel_part(x: i32) -> i32 {
        x & 7
    }

    #[inline]
    pub(super) fn divide_and_round(n: i32, d: i32) -> i32 {
        if (n < 0) ^ (d < 0) {
            (n - d / 2) / d
        } else {
            (n + d / 2) / d
        }
    }

    #[inline]
    pub(super) fn is_cost_list_wellbehaved(cost_list: &[i32; 5]) -> bool {
        cost_list[0] < cost_list[1]
            && cost_list[0] < cost_list[2]
            && cost_list[0] < cost_list[3]
            && cost_list[0] < cost_list[4]
    }

    #[inline]
    pub(super) fn get_cost_surf_min(cost_list: &[i32; 5], bits: i32) -> (i32, i32) {
        let ic = divide_and_round(
            (cost_list[1] - cost_list[3]) * (1 << (bits - 1)),
            cost_list[1] - 2 * cost_list[0] + cost_list[3],
        );
        let ir = divide_and_round(
            (cost_list[4] - cost_list[2]) * (1 << (bits - 1)),
            cost_list[4] - 2 * cost_list[0] + cost_list[2],
        );
        (ir, ic)
    }

    #[inline]
    pub(super) fn get_best_diag_step(
        step_size: i32,
        left_cost: u32,
        right_cost: u32,
        up_cost: u32,
        down_cost: u32,
    ) -> MV {
        MV {
            row: (if up_cost <= down_cost {
                -step_size
            } else {
                step_size
            }) as i16,
            col: (if left_cost <= right_cost {
                -step_size
            } else {
                step_size
            }) as i16,
        }
    }

    #[inline]
    pub(super) fn subpel_rounds(forced_stop: i32, allow_hp: i32) -> i32 {
        (FULL_PEL as i32 - forced_stop).min(3 - i32::from(allow_hp == 0))
    }

    #[inline]
    pub(super) fn first_level_search(
        this_mv: MV,
        hstep: i32,
        check: &mut impl FnMut(MV) -> u32,
    ) -> MV {
        let left = check(MV {
            row: this_mv.row,
            col: (i32::from(this_mv.col) - hstep) as i16,
        });
        let right = check(MV {
            row: this_mv.row,
            col: (i32::from(this_mv.col) + hstep) as i16,
        });
        let up = check(MV {
            row: (i32::from(this_mv.row) - hstep) as i16,
            col: this_mv.col,
        });
        let down = check(MV {
            row: (i32::from(this_mv.row) + hstep) as i16,
            col: this_mv.col,
        });
        let diag_step = get_best_diag_step(hstep, left, right, up, down);
        check(MV {
            row: (i32::from(this_mv.row) + i32::from(diag_step.row)) as i16,
            col: (i32::from(this_mv.col) + i32::from(diag_step.col)) as i16,
        });
        diag_step
    }

    #[inline]
    pub(super) fn second_level_fast_search(
        this_mv: MV,
        diag_step: MV,
        best_mv: MV,
        hstep: i32,
        check: &mut impl FnMut(MV) -> u32,
    ) {
        c_assert!(
            i32::from(diag_step.row) == hstep || i32::from(diag_step.row) == -hstep,
            c"diag_step.row == hstep || diag_step.row == -hstep",
            c"upstream/aom/av1/encoder/mcomp.c",
            2733,
            c"second_level_check_fast"
        );
        c_assert!(
            i32::from(diag_step.col) == hstep || i32::from(diag_step.col) == -hstep,
            c"diag_step.col == hstep || diag_step.col == -hstep",
            c"upstream/aom/av1/encoder/mcomp.c",
            2734,
            c"second_level_check_fast"
        );
        let tr = i32::from(this_mv.row);
        let tc = i32::from(this_mv.col);
        let br = i32::from(best_mv.row);
        let bc = i32::from(best_mv.col);
        if tr != br && tc != bc {
            c_assert!(
                i32::from(diag_step.col) == bc - tc,
                c"diag_step.col == bc - tc",
                c"upstream/aom/av1/encoder/mcomp.c",
                2741,
                c"second_level_check_fast"
            );
            c_assert!(
                i32::from(diag_step.row) == br - tr,
                c"diag_step.row == br - tr",
                c"upstream/aom/av1/encoder/mcomp.c",
                2742,
                c"second_level_check_fast"
            );
            check(MV {
                row: br as i16,
                col: (bc + i32::from(diag_step.col)) as i16,
            });
            check(MV {
                row: (br + i32::from(diag_step.row)) as i16,
                col: bc as i16,
            });
        } else if tr == br && tc != bc {
            c_assert!(
                i32::from(diag_step.col) == bc - tc,
                c"diag_step.col == bc - tc",
                c"upstream/aom/av1/encoder/mcomp.c",
                2753,
                c"second_level_check_fast"
            );
            check(MV {
                row: (br + hstep) as i16,
                col: (bc + i32::from(diag_step.col)) as i16,
            });
            check(MV {
                row: (br - hstep) as i16,
                col: (bc + i32::from(diag_step.col)) as i16,
            });
            check(MV {
                row: (br - i32::from(diag_step.row)) as i16,
                col: bc as i16,
            });
        } else if tr != br && tc == bc {
            c_assert!(
                i32::from(diag_step.row) == br - tr,
                c"diag_step.row == br - tr",
                c"upstream/aom/av1/encoder/mcomp.c",
                2770,
                c"second_level_check_fast"
            );
            check(MV {
                row: (br + i32::from(diag_step.row)) as i16,
                col: (bc + hstep) as i16,
            });
            check(MV {
                row: (br + i32::from(diag_step.row)) as i16,
                col: (bc - hstep) as i16,
            });
            check(MV {
                row: br as i16,
                col: (bc - i32::from(diag_step.col)) as i16,
            });
        }
    }

    #[inline]
    pub(super) fn second_level_v2_search(
        this_mv: MV,
        mut diag_step: MV,
        best_mv: MV,
        line_no: u32,
        fn_name: &'static ::core::ffi::CStr,
        check: &mut impl FnMut(MV) -> bool,
    ) {
        c_assert!(
            i32::from(best_mv.row) == i32::from(this_mv.row) + i32::from(diag_step.row)
                || i32::from(best_mv.col) == i32::from(this_mv.col) + i32::from(diag_step.col),
            c"best_mv->row == this_mv.row + diag_step.row || best_mv->col == this_mv.col + diag_step.col",
            c"upstream/aom/av1/encoder/mcomp.c",
            line_no,
            fn_name
        );
        if this_mv.row == best_mv.row && this_mv.col == best_mv.col {
            return;
        } else if this_mv.row == best_mv.row {
            diag_step.row = -diag_step.row;
        } else if this_mv.col == best_mv.col {
            diag_step.col = -diag_step.col;
        }
        let row_bias_mv = MV {
            row: (i32::from(best_mv.row) + i32::from(diag_step.row)) as i16,
            col: best_mv.col,
        };
        let col_bias_mv = MV {
            row: best_mv.row,
            col: (i32::from(best_mv.col) + i32::from(diag_step.col)) as i16,
        };
        let diag_bias_mv = MV {
            row: (i32::from(best_mv.row) + i32::from(diag_step.row)) as i16,
            col: (i32::from(best_mv.col) + i32::from(diag_step.col)) as i16,
        };
        let mut improved = check(row_bias_mv);
        improved |= check(col_bias_mv);
        if improved {
            let _ = check(diag_bias_mv);
        }
    }

    pub(super) fn subpel_pruned_quadrant_mvs(
        start_mv: MV,
        hstep: i32,
        cost_list: &[i32; 5],
    ) -> [MV; 3] {
        let whichdir = usize::from(cost_list[1] >= cost_list[3])
            + 2 * usize::from(cost_list[2] >= cost_list[4]);
        let r = i32::from(start_mv.row);
        let c = i32::from(start_mv.col);
        let left = MV {
            row: start_mv.row,
            col: (c - hstep) as i16,
        };
        let right = MV {
            row: start_mv.row,
            col: (c + hstep) as i16,
        };
        let bottom = MV {
            row: (r + hstep) as i16,
            col: start_mv.col,
        };
        let top = MV {
            row: (r - hstep) as i16,
            col: start_mv.col,
        };
        match whichdir {
            0 => [
                left,
                bottom,
                MV {
                    row: (r + hstep) as i16,
                    col: (c - hstep) as i16,
                },
            ],
            1 => [
                right,
                bottom,
                MV {
                    row: (r + hstep) as i16,
                    col: (c + hstep) as i16,
                },
            ],
            2 => [
                left,
                top,
                MV {
                    row: (r - hstep) as i16,
                    col: (c - hstep) as i16,
                },
            ],
            _ => [
                right,
                top,
                MV {
                    row: (r - hstep) as i16,
                    col: (c + hstep) as i16,
                },
            ],
        }
    }

    #[inline]
    pub(super) fn init_subpel_hstep() -> i32 {
        INIT_SUBPEL_STEP_SIZE
    }

    #[inline(always)]
    pub(super) fn calc_int_sad_list_core(
        best_mv: FULLPEL_MV,
        mv_limits: &FullMvLimits,
        cost_list: &mut [i32; 5],
        costlist_has_sad: bool,
        mut eval_sdf: impl FnMut(FULLPEL_MV) -> i32,
        mut eval_mv_cost: impl FnMut(FULLPEL_MV) -> i32,
    ) {
        c_assert!(
            is_fullmv_in_range(mv_limits, best_mv),
            c"av1_is_fullmv_in_range(&ms_params->mv_limits, best_mv)",
            c"upstream/aom/av1/encoder/mcomp.c",
            791,
            c"calc_int_sad_list"
        );
        let br = i32::from(best_mv.row);
        let bc = i32::from(best_mv.col);
        if !costlist_has_sad {
            cost_list[0] = eval_sdf(best_mv);
            let all_in = check_bounds(mv_limits, br, bc, 1);
            for (i, &nb) in CARDINAL_NEIGHBORS.iter().enumerate() {
                let mv = FULLPEL_MV {
                    row: (br + i32::from(nb.row)) as i16,
                    col: (bc + i32::from(nb.col)) as i16,
                };
                if all_in || is_fullmv_in_range(mv_limits, mv) {
                    cost_list[i + 1] = eval_sdf(mv);
                } else {
                    cost_list[i + 1] = i32::MAX;
                }
            }
        }
        cost_list[0] += eval_mv_cost(best_mv);
        for (idx, &nb) in CARDINAL_NEIGHBORS.iter().enumerate() {
            if cost_list[idx + 1] != i32::MAX {
                let mv = FULLPEL_MV {
                    row: (br + i32::from(nb.row)) as i16,
                    col: (bc + i32::from(nb.col)) as i16,
                };
                cost_list[idx + 1] += eval_mv_cost(mv);
            }
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn diamond_search_driver_core(
        start_mv: FULLPEL_MV,
        cfg: &search_site_config,
        mv_limits: &FullMvLimits,
        step_param: i32,
        is_compound: bool,
        mut sec: FULLPEL_MV,
        cost_list: Option<&mut [i32; 5]>,
        mut eval_sad_mv: impl FnMut(FULLPEL_MV) -> u32,
        mut eval_sad_off: impl FnMut(isize) -> u32,
        mut eval_sad4_off: impl FnMut([isize; 4]) -> [u32; 4],
        mut eval_sdf_mv: impl FnMut(FULLPEL_MV) -> i32,
        mut eval_mv_cost: impl FnMut(FULLPEL_MV) -> i32,
        mut eval_var_cost: impl FnMut(FULLPEL_MV) -> (i32, FULLPEL_MV_STATS),
    ) -> (i32, FULLPEL_MV, FULLPEL_MV_STATS, FULLPEL_MV) {
        let start_mv = clamp_fullmv_val(start_mv, mv_limits);
        let start_mv_sad = (eval_mv_cost(start_mv) as u32).wrapping_add(eval_sad_mv(start_mv));
        let (_, mut cur_best_mv, new_sec, mut n) = diamond_search_sad_core(
            start_mv,
            start_mv_sad,
            cfg,
            mv_limits,
            step_param,
            is_compound,
            sec,
            &mut eval_sad_off,
            &mut eval_sad4_off,
            &mut eval_mv_cost,
        );
        sec = new_sec;
        let (mut bestsme, mut best_mv_stats) = eval_var_cost(cur_best_mv);
        let further_steps = cfg.num_search_steps - 1 - step_param;
        while n < further_steps {
            n += 1;
            let (_, tmp_mv, next_sec, num00) = diamond_search_sad_core(
                start_mv,
                start_mv_sad,
                cfg,
                mv_limits,
                step_param + n,
                is_compound,
                sec,
                &mut eval_sad_off,
                &mut eval_sad4_off,
                &mut eval_mv_cost,
            );
            sec = next_sec;
            let (thissme, tmp_stats) = eval_var_cost(tmp_mv);
            if thissme < bestsme {
                bestsme = thissme;
                cur_best_mv = tmp_mv;
                best_mv_stats = tmp_stats;
            }
            if num00 != 0 {
                n += num00;
            }
        }
        if let Some(cl) = cost_list {
            calc_int_sad_list_core(
                cur_best_mv,
                mv_limits,
                cl,
                false,
                &mut eval_sdf_mv,
                &mut eval_mv_cost,
            );
        }
        (bestsme, cur_best_mv, best_mv_stats, sec)
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn exhaustive_mesh_search_core(
        start_mv: FULLPEL_MV,
        mv_limits: &FullMvLimits,
        range: i32,
        step: i32,
        best_mv: &mut FULLPEL_MV,
        mut second_best_mv: Option<&mut FULLPEL_MV>,
        mut eval_sdf_mv: impl FnMut(FULLPEL_MV) -> u32,
        mut eval_sdf4_mvs: impl FnMut([FULLPEL_MV; 4]) -> [u32; 4],
        mut eval_mv_cost: impl FnMut(FULLPEL_MV) -> i32,
    ) -> i32 {
        c_assert!(
            step >= 1,
            c"step >= 1",
            c"upstream/aom/av1/encoder/mcomp.c",
            1556,
            c"exhaustive_mesh_search"
        );
        let start_mv = clamp_fullmv_val(start_mv, mv_limits);
        *best_mv = start_mv;
        let mut best_sad = eval_sdf_mv(start_mv).wrapping_add(eval_mv_cost(start_mv) as u32);
        let (start_row, end_row, start_col, end_col) =
            exhaustive_mesh_bounds(start_mv, mv_limits, range);
        let col_step = if step > 1 { step } else { 4 };

        let mut r = start_row;
        while r <= end_row {
            let mut c = start_col;
            while c <= end_col {
                if step > 1 {
                    let mv = FULLPEL_MV {
                        row: (i32::from(start_mv.row) + r) as i16,
                        col: (i32::from(start_mv.col) + c) as i16,
                    };
                    let this_sad = eval_sdf_mv(mv);
                    if this_sad < best_sad {
                        let sad = this_sad.wrapping_add(eval_mv_cost(mv) as u32);
                        if sad < best_sad {
                            best_sad = sad;
                            if let Some(sb) = second_best_mv.as_deref_mut() {
                                *sb = *best_mv;
                            }
                            *best_mv = mv;
                        }
                    }
                } else if c + 3 <= end_col {
                    let mvs = [
                        FULLPEL_MV {
                            row: (i32::from(start_mv.row) + r) as i16,
                            col: (i32::from(start_mv.col) + c) as i16,
                        },
                        FULLPEL_MV {
                            row: (i32::from(start_mv.row) + r) as i16,
                            col: (i32::from(start_mv.col) + c + 1) as i16,
                        },
                        FULLPEL_MV {
                            row: (i32::from(start_mv.row) + r) as i16,
                            col: (i32::from(start_mv.col) + c + 2) as i16,
                        },
                        FULLPEL_MV {
                            row: (i32::from(start_mv.row) + r) as i16,
                            col: (i32::from(start_mv.col) + c + 3) as i16,
                        },
                    ];
                    let sads = eval_sdf4_mvs(mvs);
                    for (i, &this_sad) in sads.iter().enumerate() {
                        if this_sad < best_sad {
                            let mv = mvs[i];
                            let sad = this_sad.wrapping_add(eval_mv_cost(mv) as u32);
                            if sad < best_sad {
                                best_sad = sad;
                                if let Some(sb) = second_best_mv.as_deref_mut() {
                                    *sb = *best_mv;
                                }
                                *best_mv = mv;
                            }
                        }
                    }
                } else {
                    for i in 0..(end_col - c) {
                        let mv = FULLPEL_MV {
                            row: (i32::from(start_mv.row) + r) as i16,
                            col: (i32::from(start_mv.col) + c + i) as i16,
                        };
                        let this_sad = eval_sdf_mv(mv);
                        if this_sad < best_sad {
                            let sad = this_sad.wrapping_add(eval_mv_cost(mv) as u32);
                            if sad < best_sad {
                                best_sad = sad;
                                if let Some(sb) = second_best_mv.as_deref_mut() {
                                    *sb = *best_mv;
                                }
                                *best_mv = mv;
                            }
                        }
                    }
                }
                c += col_step;
            }
            r += step;
        }
        best_sad as i32
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn full_pixel_exhaustive_core(
        start_mv: FULLPEL_MV,
        mv_limits: &FullMvLimits,
        mesh_patterns: &[MESH_PATTERN],
        fine_search_interval: bool,
        has_second_pred: bool,
        cost_list: Option<&mut [i32; 5]>,
        best_mv: &mut FULLPEL_MV,
        mv_stats: &mut FULLPEL_MV_STATS,
        mut second_best_mv: Option<&mut FULLPEL_MV>,
        mut eval_sdf_mv: impl FnMut(FULLPEL_MV) -> u32,
        mut eval_sdf4_mvs: impl FnMut([FULLPEL_MV; 4]) -> [u32; 4],
        mut eval_mv_cost: impl FnMut(FULLPEL_MV) -> i32,
        mut eval_var_cost: impl FnMut(FULLPEL_MV) -> (i32, FULLPEL_MV_STATS),
    ) -> i32 {
        c_assert!(
            !has_second_pred,
            c"!ms_params->ms_buffers.second_pred && \"Mesh search does not support compound mode!\"",
            c"upstream/aom/av1/encoder/mcomp.c",
            1635,
            c"full_pixel_exhaustive"
        );
        *best_mv = start_mv;
        let p0 = mesh_patterns[0];
        let Some((range, interval)) = exhaustive_initial_range_interval(
            p0.range,
            p0.interval,
            *best_mv,
            fine_search_interval,
        ) else {
            return i32::MAX;
        };
        let mut bestsme = exhaustive_mesh_search_core(
            *best_mv,
            mv_limits,
            range,
            interval,
            best_mv,
            second_best_mv.as_deref_mut(),
            &mut eval_sdf_mv,
            &mut eval_sdf4_mvs,
            &mut eval_mv_cost,
        );
        if interval > 1 && range > 7 {
            for pat in &mesh_patterns[1..MAX_MESH_STEP as usize] {
                bestsme = exhaustive_mesh_search_core(
                    *best_mv,
                    mv_limits,
                    pat.range,
                    pat.interval,
                    best_mv,
                    second_best_mv.as_deref_mut(),
                    &mut eval_sdf_mv,
                    &mut eval_sdf4_mvs,
                    &mut eval_mv_cost,
                );
                if pat.interval == 1 {
                    break;
                }
            }
        }
        if bestsme < i32::MAX {
            let (v, st) = eval_var_cost(*best_mv);
            bestsme = v;
            *mv_stats = st;
        }
        if let Some(cl) = cost_list {
            calc_int_sad_list_core(
                *best_mv,
                mv_limits,
                cl,
                false,
                |mv| eval_sdf_mv(mv) as i32,
                &mut eval_mv_cost,
            );
        }
        bestsme
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn obmc_full_pixel_search_core(
        start_mv: FULLPEL_MV,
        fast_obmc_search: i32,
        cfg: &search_site_config,
        mv_limits: &FullMvLimits,
        step_param: i32,
        mut eval_osdf_off: impl FnMut(isize) -> u32,
        mut eval_osdf_mv: impl FnMut(FULLPEL_MV) -> u32,
        mut eval_obmc_var: impl FnMut(FULLPEL_MV) -> i32,
        mut eval_mv_cost: impl FnMut(FULLPEL_MV) -> i32,
    ) -> (i32, FULLPEL_MV) {
        if fast_obmc_search == 0 {
            let (mut bestsme, mut cur_best, mut n) = obmc_diamond_search_core(
                start_mv,
                cfg,
                mv_limits,
                step_param,
                &mut eval_osdf_off,
                &mut eval_mv_cost,
            );
            if bestsme < i32::MAX {
                bestsme = eval_obmc_var(cur_best);
            }
            let further_steps = cfg.num_search_steps - 1 - step_param;
            let mut num00 = 0;
            while n < further_steps {
                n += 1;
                if num00 != 0 {
                    num00 -= 1;
                } else {
                    let (mut thissme, tmp_mv, next_num00) = obmc_diamond_search_core(
                        start_mv,
                        cfg,
                        mv_limits,
                        step_param + n,
                        &mut eval_osdf_off,
                        &mut eval_mv_cost,
                    );
                    num00 = next_num00;
                    if thissme < i32::MAX {
                        thissme = eval_obmc_var(tmp_mv);
                    }
                    if thissme < bestsme {
                        bestsme = thissme;
                        cur_best = tmp_mv;
                    }
                }
            }
            (bestsme, cur_best)
        } else {
            let clamped = clamp_fullmv_val(start_mv, mv_limits);
            let (mut thissme, found_mv) =
                obmc_refining_search_core(clamped, mv_limits, &mut eval_osdf_mv, &mut eval_mv_cost);
            if thissme < i32::MAX {
                thissme = eval_obmc_var(found_mv);
            }
            (thissme, found_mv)
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn intrabc_hash_search_core(
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        mv_limits: &FullMvLimits,
        mut count: i32,
        prune_candidates: bool,
        mut next_hash: impl FnMut() -> block_hash,
        mut is_dv_valid: impl FnMut(MV) -> bool,
        mut eval_var_cost: impl FnMut(FULLPEL_MV) -> i32,
    ) -> (i32, Option<FULLPEL_MV>) {
        if count <= 1 {
            return (i32::MAX, None);
        }
        if prune_candidates {
            count = count.min(64);
        }
        let _ = bsize;
        let x_pos = mi_col * MI_SIZE;
        let y_pos = mi_row * MI_SIZE;
        let mut best_hash_cost = i32::MAX;
        let mut best_mv = None;
        for _ in 0..count {
            let ref_block_hash = next_hash();
            if ref_block_hash.hash_value2 != u32::MAX {
                let dr = i32::from(ref_block_hash.y) - y_pos;
                let dc = i32::from(ref_block_hash.x) - x_pos;
                let dv = MV {
                    row: (dr * 8) as i16,
                    col: (dc * 8) as i16,
                };
                if is_dv_valid(dv) {
                    let hash_mv = FULLPEL_MV {
                        row: dr as i16,
                        col: dc as i16,
                    };
                    if is_fullmv_in_range(mv_limits, hash_mv) {
                        let ref_cost = eval_var_cost(hash_mv);
                        if ref_cost < best_hash_cost {
                            best_hash_cost = ref_cost;
                            best_mv = Some(hash_mv);
                        }
                    }
                }
            }
        }
        (best_hash_cost, best_mv)
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn int_pro_finalize_core(
        mut mv: FULLPEL_MV,
        best_sad_col: i32,
        best_sad_row: i32,
        is_screen: bool,
        scroll_superblock: bool,
        mut mv_limits: FullMvLimits,
        ref_mv: MV,
        mut eval_sdf: impl FnMut(FULLPEL_MV) -> u32,
        mut eval_sdf4_around: impl FnMut(FULLPEL_MV) -> [u32; 4],
    ) -> (u32, u32, FULLPEL_MV) {
        if is_screen {
            if best_sad_col < best_sad_row {
                mv.row = 0;
            } else {
                mv.col = 0;
            }
        }
        let mut this_mv = mv;
        let mut best_sad = eval_sdf(this_mv);
        if !is_screen && scroll_superblock {
            if best_sad_col < best_sad_row && best_sad_col < best_sad as i32 {
                mv.row = 0;
                best_sad = best_sad_col as u32;
            } else if best_sad_row < best_sad_col && best_sad_row < best_sad as i32 {
                mv.col = 0;
                best_sad = best_sad_row as u32;
            }
        }
        let y_sad_zero = if mv.row != 0 || mv.col != 0 {
            let tmp_sad = eval_sdf(kZeroFullMv);
            if tmp_sad < best_sad {
                mv = kZeroFullMv;
                this_mv = kZeroFullMv;
                best_sad = tmp_sad;
            }
            tmp_sad
        } else {
            best_sad
        };
        if !scroll_superblock {
            const SEARCH_POS: [MV; 4] = [
                MV { row: -1, col: 0 },
                MV { row: 0, col: -1 },
                MV { row: 0, col: 1 },
                MV { row: 1, col: 0 },
            ];
            let this_sad = eval_sdf4_around(this_mv);
            for (idx, &sad_v) in this_sad.iter().enumerate() {
                if sad_v < best_sad {
                    best_sad = sad_v;
                    mv = FULLPEL_MV {
                        row: (i32::from(SEARCH_POS[idx].row) + i32::from(this_mv.row)) as i16,
                        col: (i32::from(SEARCH_POS[idx].col) + i32::from(this_mv.col)) as i16,
                    };
                }
            }
            this_mv.row =
                (i32::from(this_mv.row) + if this_sad[0] < this_sad[3] { -1 } else { 1 }) as i16;
            this_mv.col =
                (i32::from(this_mv.col) + if this_sad[1] < this_sad[2] { -1 } else { 1 }) as i16;
            let diag_sad = eval_sdf(this_mv);
            if best_sad > diag_sad {
                mv = this_mv;
                best_sad = diag_sad;
            }
        }
        set_mv_search_range(&mut mv_limits, ref_mv);
        mv = clamp_fullmv_val(mv, &mv_limits);
        (best_sad, y_sad_zero, mv)
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn subpel_tree_pruned_core(
        mut start_mv: MV,
        allow_hp: i32,
        forced_stop: i32,
        iters_per_step: i32,
        cost_list: Option<&[i32; 5]>,
        mv_limits: &SubpelMvLimits,
        pruned_more: bool,
        mut besterr: u32,
        mut distortion: i32,
        mut sse1: u32,
        mut check_repeated: impl FnMut(MV, i32) -> bool,
        mut eval_cand: impl FnMut(MV) -> (i32, u32, u32),
    ) -> (i32, MV, i32, u32) {
        let mut cur_best_mv = start_mv;
        if forced_stop == FULL_PEL as i32 {
            return (besterr as i32, cur_best_mv, distortion, sse1);
        }
        let mut iter = 0;
        if check_repeated(cur_best_mv, iter) {
            return (i32::MAX, cur_best_mv, distortion, sse1);
        }
        iter += 1;

        let mut check_fast = |cand: MV,
                              besterr: &mut u32,
                              cur_best_mv: &mut MV,
                              distortion: &mut i32,
                              sse1: &mut u32|
         -> u32 {
            if !is_subpelmv_in_range(mv_limits, cand) {
                return i32::MAX as u32;
            }
            let (thismse, sse, cost) = eval_cand(cand);
            if cost < *besterr {
                *besterr = cost;
                *cur_best_mv = cand;
                *distortion = thismse;
                *sse1 = sse;
            }
            cost
        };

        let mut hstep = init_subpel_hstep();
        let cl_valid = cost_list.map_or(false, |cl| cl.iter().all(|&v| v != i32::MAX));
        if cl_valid {
            let cl = cost_list.unwrap();
            if pruned_more {
                if is_cost_list_wellbehaved(cl) {
                    let (ir, ic) = get_cost_surf_min(cl, 1);
                    if ir != 0 || ic != 0 {
                        check_fast(
                            MV {
                                row: (i32::from(start_mv.row) + ir * hstep) as i16,
                                col: (i32::from(start_mv.col) + ic * hstep) as i16,
                            },
                            &mut besterr,
                            &mut cur_best_mv,
                            &mut distortion,
                            &mut sse1,
                        );
                    }
                } else {
                    let diag = first_level_search(start_mv, hstep, &mut |c| {
                        check_fast(
                            c,
                            &mut besterr,
                            &mut cur_best_mv,
                            &mut distortion,
                            &mut sse1,
                        )
                    });
                    if iters_per_step > 1 {
                        let snap = cur_best_mv;
                        second_level_fast_search(start_mv, diag, snap, hstep, &mut |c| {
                            check_fast(
                                c,
                                &mut besterr,
                                &mut cur_best_mv,
                                &mut distortion,
                                &mut sse1,
                            )
                        });
                    }
                }
            } else {
                for cand in subpel_pruned_quadrant_mvs(start_mv, hstep, cl) {
                    check_fast(
                        cand,
                        &mut besterr,
                        &mut cur_best_mv,
                        &mut distortion,
                        &mut sse1,
                    );
                }
            }
        } else {
            let diag = first_level_search(start_mv, hstep, &mut |c| {
                check_fast(
                    c,
                    &mut besterr,
                    &mut cur_best_mv,
                    &mut distortion,
                    &mut sse1,
                )
            });
            if iters_per_step > 1 {
                let snap = cur_best_mv;
                second_level_fast_search(start_mv, diag, snap, hstep, &mut |c| {
                    check_fast(
                        c,
                        &mut besterr,
                        &mut cur_best_mv,
                        &mut distortion,
                        &mut sse1,
                    )
                });
            }
        }

        if forced_stop < HALF_PEL as i32 {
            if check_repeated(cur_best_mv, iter) {
                return (i32::MAX, cur_best_mv, distortion, sse1);
            }
            iter += 1;
            hstep >>= 1;
            start_mv = cur_best_mv;
            let diag = first_level_search(start_mv, hstep, &mut |c| {
                check_fast(
                    c,
                    &mut besterr,
                    &mut cur_best_mv,
                    &mut distortion,
                    &mut sse1,
                )
            });
            if iters_per_step > 1 {
                let snap = cur_best_mv;
                second_level_fast_search(start_mv, diag, snap, hstep, &mut |c| {
                    check_fast(
                        c,
                        &mut besterr,
                        &mut cur_best_mv,
                        &mut distortion,
                        &mut sse1,
                    )
                });
            }
        }
        if allow_hp != 0 && forced_stop == EIGHTH_PEL as i32 {
            if check_repeated(cur_best_mv, iter) {
                return (i32::MAX, cur_best_mv, distortion, sse1);
            }
            hstep >>= 1;
            start_mv = cur_best_mv;
            let diag = first_level_search(start_mv, hstep, &mut |c| {
                check_fast(
                    c,
                    &mut besterr,
                    &mut cur_best_mv,
                    &mut distortion,
                    &mut sse1,
                )
            });
            if iters_per_step > 1 {
                let snap = cur_best_mv;
                second_level_fast_search(start_mv, diag, snap, hstep, &mut |c| {
                    check_fast(
                        c,
                        &mut besterr,
                        &mut cur_best_mv,
                        &mut distortion,
                        &mut sse1,
                    )
                });
            }
        }
        (besterr as i32, cur_best_mv, distortion, sse1)
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn subpel_tree_rounds_core(
        start_mv: MV,
        round: i32,
        iters_per_step: i32,
        mv_limits: &SubpelMvLimits,
        mut besterr: u32,
        mut distortion: i32,
        mut sse1: u32,
        line_no: u32,
        func_name: &'static ::core::ffi::CStr,
        mut check_repeated: impl FnMut(MV, i32) -> bool,
        mut eval_cand: impl FnMut(MV) -> (i32, u32, u32),
    ) -> (i32, MV, i32, u32) {
        let mut cur_best_mv = start_mv;
        if round == 0 {
            return (besterr as i32, cur_best_mv, distortion, sse1);
        }
        let mut hstep = init_subpel_hstep();
        for iter in 0..round {
            let iter_center_mv = cur_best_mv;
            if check_repeated(iter_center_mv, iter) {
                return (i32::MAX, cur_best_mv, distortion, sse1);
            }
            let mut check_cand = |cand: MV,
                                  besterr: &mut u32,
                                  cur_best_mv: &mut MV,
                                  distortion: &mut i32,
                                  sse1: &mut u32|
             -> (u32, bool) {
                if !is_subpelmv_in_range(mv_limits, cand) {
                    return (i32::MAX as u32, false);
                }
                let (thismse, sse, cost) = eval_cand(cand);
                if cost < *besterr {
                    *besterr = cost;
                    *cur_best_mv = cand;
                    *distortion = thismse;
                    *sse1 = sse;
                    (cost, true)
                } else {
                    (cost, false)
                }
            };
            let diag_step = first_level_search(iter_center_mv, hstep, &mut |c| {
                check_cand(
                    c,
                    &mut besterr,
                    &mut cur_best_mv,
                    &mut distortion,
                    &mut sse1,
                )
                .0
            });
            if (iter_center_mv.row != cur_best_mv.row || iter_center_mv.col != cur_best_mv.col)
                && iters_per_step > 1
            {
                let snap = cur_best_mv;
                second_level_v2_search(
                    iter_center_mv,
                    diag_step,
                    snap,
                    line_no,
                    func_name,
                    &mut |c| {
                        check_cand(
                            c,
                            &mut besterr,
                            &mut cur_best_mv,
                            &mut distortion,
                            &mut sse1,
                        )
                        .1
                    },
                );
            }
            hstep >>= 1;
        }
        (besterr as i32, cur_best_mv, distortion, sse1)
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn refine_warped_mv_core(
        best_mv: &mut MV,
        mut best_wm_params: WarpedMotionParams,
        mut best_num_proj_ref: i32,
        mv_limits: &SubpelMvLimits,
        allow_hp: i32,
        pts0_slice: &[i32],
        pts_inref0_slice: &[i32],
        search_method: WARP_SEARCH_METHOD,
        num_iterations: i32,
        mut bestmse: u32,
        mut eval_proj: impl FnMut(
            MV,
            &mut [i32; 16],
            &mut [i32; 16],
        ) -> Option<(u32, WarpedMotionParams, i32)>,
    ) -> (u32, WarpedMotionParams, i32) {
        let info = &WARP_SEARCH_INFO[search_method as usize];
        let mv_shift = i32::from(allow_hp == 0);
        let copy_len = pts0_slice.len();
        let mut pts = [0i32; 16];
        let mut pts_inref = [0i32; 16];
        let mut valid_neighbors = u8::MAX;
        for _ in 0..num_iterations {
            let mut best_idx = -1i32;
            for idx in 0..info.num_neighbors as usize {
                if (valid_neighbors & (1u8 << idx)) == 0 {
                    continue;
                }
                let nb = info.neighbors[idx];
                let this_mv = MV {
                    row: (i32::from(best_mv.row) + i32::from(nb.row) * (1 << mv_shift)) as i16,
                    col: (i32::from(best_mv.col) + i32::from(nb.col) * (1 << mv_shift)) as i16,
                };
                if is_subpelmv_in_range(mv_limits, this_mv) {
                    pts[..copy_len].copy_from_slice(pts0_slice);
                    pts_inref[..copy_len].copy_from_slice(pts_inref0_slice);
                    if let Some((thismse, wm, nref)) = eval_proj(this_mv, &mut pts, &mut pts_inref)
                    {
                        if thismse < bestmse {
                            best_idx = idx as i32;
                            best_wm_params = wm;
                            best_num_proj_ref = nref;
                            bestmse = thismse;
                        }
                    }
                }
            }
            if best_idx == -1 {
                break;
            }
            let nb = info.neighbors[best_idx as usize];
            best_mv.row = (i32::from(best_mv.row) + i32::from(nb.row) * (1 << mv_shift)) as i16;
            best_mv.col = (i32::from(best_mv.col) + i32::from(nb.col) * (1 << mv_shift)) as i16;
            valid_neighbors = info.neighbor_mask[best_idx as usize];
        }
        (bestmse, best_wm_params, best_num_proj_ref)
    }

    #[inline(always)]
    pub(super) fn should_use_ds_sad(
        use_ds_sad: i32,
        bsize: BLOCK_SIZE,
        is_key_frame: bool,
        start_mv: FULLPEL_MV,
        mv_limits: &FullMvLimits,
        eval_even_odd: impl FnOnce(FULLPEL_MV) -> (u32, u32),
    ) -> bool {
        let bh = i32::from(block_size_high[bsize as usize]);
        if use_ds_sad == 2 && bh >= 16 {
            true
        } else if use_ds_sad == 1 && bh >= 16 && !is_key_frame {
            let clamped = clamp_fullmv_val(start_mv, mv_limits);
            let (even_sad, odd_sad) = eval_even_odd(clamped);
            (even_sad as i32 - odd_sad as i32).abs() * 4 < even_sad as i32
        } else {
            false
        }
    }

    #[inline(always)]
    pub(super) fn compute_fullpel_mv_limits(
        mut mv_limits: FullMvLimits,
        ref_mv: MV,
        sharpness: i32,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        width: i32,
        height: i32,
    ) -> FullMvLimits {
        set_mv_search_range(&mut mv_limits, ref_mv);
        if sharpness == 3 {
            clamp_fullmv_limits_sharpness3(&mut mv_limits, mi_row, mi_col, bsize, width, height);
        }
        mv_limits
    }

    #[inline(always)]
    pub(super) fn compute_subpel_mv_limits(
        mv_limits: &FullMvLimits,
        ref_mv: MV,
        sharpness: i32,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        width: i32,
        height: i32,
    ) -> SubpelMvLimits {
        let mut subpel_limits = set_subpel_mv_search_range(mv_limits, ref_mv);
        if sharpness == 3 {
            clamp_subpel_limits_sharpness3(
                &mut subpel_limits,
                mi_row,
                mi_col,
                bsize,
                width,
                height,
            );
        }
        subpel_limits
    }

    #[inline(always)]
    pub(super) fn block_dims(bsize: BLOCK_SIZE) -> (i32, i32) {
        (
            i32::from(block_size_wide[bsize as usize]),
            i32::from(block_size_high[bsize as usize]),
        )
    }

    #[inline(always)]
    pub(super) fn int_pro_norm_factors(bsize: BLOCK_SIZE, bw: i32) -> (i32, i32) {
        (
            i32::from(mi_size_high_log2[bsize as usize]) + 1,
            3 + (bw >> 5),
        )
    }

    // ---- Safe orchestration drivers for fullpel, subpel, OBMC, warped, int-pro, & IntraBC ----

    use super::search_method_lookup;
    use crate::av1::common::mv::core::{get_fullmv_from_mv, get_mv_from_fullmv};

    pub(super) enum McompOp<'a> {
        DsSadPair(FULLPEL_MV),
        MvCostRaw(MV),
        FullpelSadOff(isize, bool),
        FullpelSadMv(FULLPEL_MV, bool),
        FullpelBatch(bool, [isize; 4]),
        FullpelVar(FULLPEL_MV, bool),
        RetryFullSadCheck(FULLPEL_MV),
        ObmcSadOff(isize),
        ObmcSadMv(FULLPEL_MV),
        ObmcVarMv(FULLPEL_MV),
        SubpelErr(MV, u8),
        ObmcSubpelUp(MV),
        ObmcSubpelOrig(MV),
        ObmcSubpelInitOrig,
        CheckLastMv(i32, MV),
        HashNextBlock(u32),
        HashIsDvValid(MV),
        IntProRun {
            left: i32,
            right: i32,
            top: i32,
            bottom: i32,
            bw: i32,
            bh: i32,
            row_norm: i32,
            col_norm: i32,
            bwl: i32,
            bhl: i32,
            is_screen: bool,
        },
        IntProSad4(FULLPEL_MV),
        WarpBuildCost,
        WarpProject {
            mv: MV,
            pts: &'a mut [i32],
            pts_r: &'a mut [i32],
            total_samples: i32,
            bsize: BLOCK_SIZE,
        },
    }

    pub(super) enum McompOut {
        Bool(bool),
        I32(i32),
        U32(u32),
        PairU32(u32, u32),
        PairI32(i32, i32),
        Batch([u32; 4]),
        Subpel(i32, u32),
        HashBlock(block_hash),
        IntPro(FULLPEL_MV, i32, i32),
        WarpProj(Option<(u32, WarpedMotionParams, i32)>),
    }

    #[derive(Clone, Copy)]
    pub(super) struct FullpelCpiSnap {
        pub(super) exhaustive_searches_thresh: i32,
        pub(super) prune_mesh_search: PRUNE_MESH_SEARCH_LEVEL,
        pub(super) obmc_full_pixel_search_level: i32,
        pub(super) use_downsampled_sad: i32,
        pub(super) sharpness: i32,
        pub(super) width: i32,
        pub(super) height: i32,
        pub(super) is_kf: bool,
    }

    #[derive(Clone, Copy)]
    pub(super) struct SubpelCpiSnap {
        pub(super) allow_high_precision_mv: bool,
        pub(super) subpel_force_stop: SUBPEL_FORCE_STOP,
        pub(super) subpel_iters_per_step: i32,
        pub(super) subpel_search_method: SUBPEL_SEARCH_METHOD,
        pub(super) use_fullpel_costlist: i32,
        pub(super) use_accurate_subpel_search: SUBPEL_SEARCH_TYPE,
        pub(super) sharpness: i32,
        pub(super) width: i32,
        pub(super) height: i32,
    }

    pub(super) trait McompHost {
        fn mop(&self, op: McompOp<'_>) -> McompOut;
    }

    #[inline(always)]
    fn eval_mv_cost_core<H: McompHost>(
        host: &H,
        mcp: &MV_COST_PARAMS,
        ref_mv: MV,
        mv: MV,
        full_mv: FULLPEL_MV,
        mode: u8,
    ) -> i32 {
        let ct = mcp.mv_cost_type;
        let lookup = |d: MV| match host.mop(McompOp::MvCostRaw(d)) {
            McompOut::I32(v) => v,
            _ => unreachable!(),
        };
        match mode {
            0 => {
                if i32::from(ct) == MV_COST_NONE as i32 {
                    return 0;
                }
                let diff = MV {
                    row: (i32::from(mv.row) - i32::from(ref_mv.row)) as i16,
                    col: (i32::from(mv.col) - i32::from(ref_mv.col)) as i16,
                };
                mv_err_cost_from_raw(
                    diff,
                    (i32::from(ct) == MV_COST_ENTROPY as i32).then(|| lookup(diff)),
                    mcp.error_per_bit,
                    ct,
                )
            }
            1 => {
                let fr = mcp.full_ref_mv;
                let diff = MV {
                    row: ((i32::from(full_mv.row) - i32::from(fr.row)) * 8) as i16,
                    col: ((i32::from(full_mv.col) - i32::from(fr.col)) * 8) as i16,
                };
                let raw = if i32::from(ct) == MV_COST_ENTROPY as i32 {
                    lookup(diff)
                } else {
                    0
                };
                mvsad_err_cost_from_raw(diff, raw, mcp.sad_per_bit, ct)
            }
            _ => {
                let raw = if i32::from(ct) == MV_COST_ENTROPY as i32 {
                    lookup(MV {
                        row: ((i32::from(mv.row) - i32::from(ref_mv.row)) * 8) as i16,
                        col: ((i32::from(mv.col) - i32::from(ref_mv.col)) * 8) as i16,
                    })
                } else {
                    0
                };
                estimate_obmc_mvcost_from_raw(raw, mcp.error_per_bit, ct)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn make_default_fullpel_ms_params_core<H: McompHost>(
        host: &H,
        ms_params: &mut FULLPEL_MOTION_SEARCH_PARAMS,
        cpi: &FullpelCpiSnap,
        x: &MACROBLOCK,
        vfp: &aom_variance_fn_ptr_t,
        vfp_ptr: *const aom_variance_fn_ptr_t,
        ref_0_ptr: *const buf_2d,
        src_ptr: *const buf_2d,
        search_site_ptr: *const search_site_config,
        mesh_ptrs: [*const MESH_PATTERN; 2],
        ref_mv: MV,
        ref_mv_ptr: *const MV,
        mvc_ptrs: Option<(*const i32, [*const i32; 2])>,
        bsize: BLOCK_SIZE,
        start_mv: FULLPEL_MV,
        search_method: SEARCH_METHODS,
        fine_search_interval: i32,
    ) {
        ms_params.bsize = bsize;
        ms_params.vfp = vfp_ptr;
        ms_params.ms_buffers.ref_0 = ref_0_ptr;
        ms_params.ms_buffers.src = src_ptr;
        ms_params.ms_buffers.second_pred = ::core::ptr::null();
        ms_params.ms_buffers.mask = ::core::ptr::null();
        ms_params.ms_buffers.mask_stride = 0;
        ms_params.ms_buffers.inv_mask = 0;
        ms_params.ms_buffers.wsrc = x.obmc_buffer.wsrc;
        ms_params.ms_buffers.obmc_mask = x.obmc_buffer.mask;
        ms_params.search_method = search_method;
        ms_params.search_sites = search_site_ptr;
        ms_params.mesh_patterns = mesh_ptrs;
        ms_params.force_mesh_thresh = cpi.exhaustive_searches_thresh;
        ms_params.prune_mesh_search = i32::from(cpi.prune_mesh_search == PRUNE_MESH_SEARCH_LVL_2);
        ms_params.mesh_search_mv_diff_threshold = 4;
        ms_params.run_mesh_search = 0;
        ms_params.fine_search_interval = fine_search_interval;
        ms_params.is_intra_mode = 0;
        ms_params.fast_obmc_search = cpi.obmc_full_pixel_search_level;
        let mv_limits = compute_fullpel_mv_limits(
            x.mv_limits,
            ref_mv,
            cpi.sharpness,
            x.e_mbd.mi_row,
            x.e_mbd.mi_col,
            bsize,
            cpi.width,
            cpi.height,
        );
        ms_params.mv_limits = mv_limits;
        ms_params.mv_cost_params.ref_mv = ref_mv_ptr;
        ms_params.mv_cost_params.full_ref_mv = get_fullmv_from_mv(&ref_mv);
        ms_params.mv_cost_params.mv_cost_type = MV_COST_ENTROPY as MV_COST_TYPE;
        ms_params.mv_cost_params.error_per_bit = x.errorperbit;
        ms_params.mv_cost_params.sad_per_bit = x.sadperbit;
        if let Some((mj, mc)) = mvc_ptrs {
            ms_params.mv_cost_params.mvjcost = mj;
            ms_params.mv_cost_params.mvcost = mc;
        }
        ms_params.sdf = vfp.sdf;
        ms_params.sdx4df = vfp.sdx4df;
        ms_params.sdx3df = vfp.sdx3df;
        if should_use_ds_sad(
            cpi.use_downsampled_sad,
            bsize,
            cpi.is_kf,
            start_mv,
            &mv_limits,
            |clamped| {
                c_assert!(
                    vfp.sdsf.is_some(),
                    c"ms_params->vfp->sdsf != NULL",
                    c"upstream/aom/av1/encoder/mcomp.c",
                    152,
                    c"av1_make_default_fullpel_ms_params"
                );
                match host.mop(McompOp::DsSadPair(clamped)) {
                    McompOut::PairU32(a, b) => (a, b),
                    _ => unreachable!(),
                }
            },
        ) {
            c_assert!(
                vfp.sdsf.is_some() && vfp.sdsx4df.is_some(),
                c"ms_params->vfp->sdsf != NULL",
                c"upstream/aom/av1/encoder/mcomp.c",
                132,
                c"av1_make_default_fullpel_ms_params"
            );
            ms_params.sdf = vfp.sdsf;
            ms_params.sdx4df = vfp.sdsx4df;
            ms_params.sdx3df = vfp.sdsx4df;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn make_default_subpel_ms_params_core(
        ms_params: &mut SUBPEL_MOTION_SEARCH_PARAMS,
        cpi: &SubpelCpiSnap,
        x: &MACROBLOCK,
        vfp_ptr: *const aom_variance_fn_ptr_t,
        ref_0_ptr: *const buf_2d,
        src_ptr: *const buf_2d,
        ref_mv: MV,
        ref_mv_ptr: *const MV,
        cost_list: *const i32,
        mvc_ptrs: Option<(*const i32, [*const i32; 2])>,
        bsize: BLOCK_SIZE,
    ) {
        ms_params.allow_hp = i32::from(cpi.allow_high_precision_mv);
        ms_params.forced_stop = cpi.subpel_force_stop;
        ms_params.iters_per_step = cpi.subpel_iters_per_step;
        let use_cl =
            u32::from(cpi.subpel_search_method) != SUBPEL_TREE && cpi.use_fullpel_costlist != 0;
        ms_params.cost_list = if use_cl {
            cost_list
        } else {
            ::core::ptr::null()
        };
        ms_params.mv_limits = compute_subpel_mv_limits(
            &x.mv_limits,
            ref_mv,
            cpi.sharpness,
            x.e_mbd.mi_row,
            x.e_mbd.mi_col,
            bsize,
            cpi.width,
            cpi.height,
        );
        ms_params.mv_cost_params.ref_mv = ref_mv_ptr;
        ms_params.mv_cost_params.full_ref_mv = get_fullmv_from_mv(&ref_mv);
        ms_params.mv_cost_params.mv_cost_type = MV_COST_ENTROPY as MV_COST_TYPE;
        ms_params.mv_cost_params.error_per_bit = x.errorperbit;
        ms_params.mv_cost_params.sad_per_bit = x.sadperbit;
        if let Some((mj, mc)) = mvc_ptrs {
            ms_params.mv_cost_params.mvjcost = mj;
            ms_params.mv_cost_params.mvcost = mc;
        }
        ms_params.var_params.vfp = vfp_ptr;
        ms_params.var_params.subpel_search_type = cpi.use_accurate_subpel_search;
        let (w, h) = block_dims(bsize);
        ms_params.var_params.w = w;
        ms_params.var_params.h = h;
        ms_params.var_params.ms_buffers.ref_0 = ref_0_ptr;
        ms_params.var_params.ms_buffers.src = src_ptr;
        ms_params.var_params.ms_buffers.second_pred = ::core::ptr::null();
        ms_params.var_params.ms_buffers.mask = ::core::ptr::null();
        ms_params.var_params.ms_buffers.mask_stride = 0;
        ms_params.var_params.ms_buffers.inv_mask = 0;
        ms_params.var_params.ms_buffers.wsrc = x.obmc_buffer.wsrc;
        ms_params.var_params.ms_buffers.obmc_mask = x.obmc_buffer.mask;
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn full_pixel_search_driver<H: McompHost>(
        host: &H,
        start_mv: FULLPEL_MV,
        ms_params: &FULLPEL_MOTION_SEARCH_PARAMS,
        cfg: &search_site_config,
        ref_stride: i32,
        ref_mv: MV,
        is_ds_sad: bool,
        mesh_pats: &[MESH_PATTERN],
        step_param: i32,
        mut cost_list: Option<&mut [i32; 5]>,
        best_mv: &mut FULLPEL_MV,
        best_mv_stats: &mut FULLPEL_MV_STATS,
        mut second_best_mv: Option<&mut FULLPEL_MV>,
    ) -> Result<i32, ()> {
        *best_mv = FULLPEL_MV {
            row: (INVALID_MV as u32 & 0xffff) as i16,
            col: ((INVALID_MV as u32) >> 16) as i16,
        };
        if let Some(sb) = second_best_mv.as_deref_mut() {
            *sb = *best_mv;
        }
        if let Some(cl) = cost_list.as_deref_mut() {
            *cl = [i32::MAX; 5];
        }
        c_assert!(
            ref_stride == cfg.stride,
            c"ms_params->ms_buffers.ref->stride == ms_params->search_sites->stride",
            c"upstream/aom/av1/encoder/mcomp.c",
            1793,
            c"av1_full_pixel_search"
        );
        let mv_lim = &ms_params.mv_limits;
        let mcp = &ms_params.mv_cost_params;
        let is_comp = !ms_params.ms_buffers.second_pred.is_null();
        let eval_var = |mv: FULLPEL_MV, allow_comp: bool| -> (i32, FULLPEL_MV_STATS) {
            let (dist, sse) = match host.mop(McompOp::FullpelVar(mv, allow_comp)) {
                McompOut::PairU32(d, s) => (d, s),
                _ => unreachable!(),
            };
            let ec = eval_mv_cost_core(host, mcp, ref_mv, get_mv_from_fullmv(&mv), kZeroFullMv, 0);
            (
                dist as i32 + ec,
                FULLPEL_MV_STATS {
                    err_cost: ec,
                    distortion: dist,
                    sse,
                },
            )
        };
        let mut var = if let Some((step, do_init)) =
            pattern_search_step_for_method(ms_params.search_method, step_param)
        {
            let (found, has_sad) = pattern_search_core(
                start_mv,
                cfg,
                mv_lim,
                step,
                do_init,
                cost_list.as_deref_mut(),
                |off| match host.mop(McompOp::FullpelSadOff(off, false)) {
                    McompOut::U32(v) => v as i32,
                    _ => unreachable!(),
                },
                |offs| match host.mop(McompOp::FullpelBatch(false, offs)) {
                    McompOut::Batch(b) => b,
                    _ => unreachable!(),
                },
                |offs| match host.mop(McompOp::FullpelBatch(true, offs)) {
                    McompOut::Batch(b) => b,
                    _ => unreachable!(),
                },
                |mv| eval_mv_cost_core(host, mcp, ref_mv, MV { row: 0, col: 0 }, mv, 1),
            );
            *best_mv = found;
            if let Some(c) = cost_list.as_deref_mut() {
                calc_int_sad_list_core(
                    found,
                    mv_lim,
                    c,
                    has_sad,
                    |mv| match host.mop(McompOp::FullpelSadMv(mv, false)) {
                        McompOut::U32(v) => v as i32,
                        _ => unreachable!(),
                    },
                    |mv| eval_mv_cost_core(host, mcp, ref_mv, MV { row: 0, col: 0 }, mv, 1),
                );
            }
            let (v, st) = eval_var(found, false);
            *best_mv_stats = st;
            v
        } else if matches!(i32::from(ms_params.search_method), 0..=3) {
            let sec_in = second_best_mv.as_deref().copied().unwrap_or(kZeroFullMv);
            let (v, bmv, st, sec_out) = diamond_search_driver_core(
                start_mv,
                cfg,
                mv_lim,
                step_param,
                is_comp,
                sec_in,
                cost_list.as_deref_mut(),
                |mv| match host.mop(McompOp::FullpelSadMv(mv, is_comp)) {
                    McompOut::U32(x) => x,
                    _ => unreachable!(),
                },
                |off| match host.mop(McompOp::FullpelSadOff(off, true)) {
                    McompOut::U32(x) => x,
                    _ => unreachable!(),
                },
                |offs| match host.mop(McompOp::FullpelBatch(true, offs)) {
                    McompOut::Batch(b) => b,
                    _ => unreachable!(),
                },
                |mv| match host.mop(McompOp::FullpelSadMv(mv, false)) {
                    McompOut::U32(x) => x as i32,
                    _ => unreachable!(),
                },
                |mv| eval_mv_cost_core(host, mcp, ref_mv, MV { row: 0, col: 0 }, mv, 1),
                |mv| eval_var(mv, true),
            );
            *best_mv = bmv;
            *best_mv_stats = st;
            if let Some(sb) = second_best_mv.as_deref_mut() {
                *sb = sec_out;
            }
            v
        } else {
            c_assert!(
                false,
                c"0 && \"Invalid search method.\"",
                c"upstream/aom/av1/encoder/mcomp.c",
                1823,
                c"av1_full_pixel_search"
            );
            0
        };
        let run_mesh = should_run_mesh_search(
            ms_params.run_mesh_search != 0,
            ms_params.search_method,
            is_comp,
            ms_params.force_mesh_thresh,
            ms_params.bsize,
            var,
            ms_params.is_intra_mode != 0,
            ms_params.prune_mesh_search != 0,
            ms_params.mesh_search_mv_diff_threshold,
            start_mv,
            *best_mv,
        );
        if is_ds_sad {
            let (sad, skip_sad) = match host.mop(McompOp::RetryFullSadCheck(*best_mv)) {
                McompOut::PairI32(a, b) => (a, b),
                _ => unreachable!(),
            };
            if should_retry_full_sad(ms_params.bsize, sad, skip_sad) {
                return Err(());
            }
        }
        if run_mesh {
            let (mut tmp_mv, mut tmp_st) = (
                kZeroFullMv,
                FULLPEL_MV_STATS {
                    err_cost: 0,
                    distortion: 0,
                    sse: 0,
                },
            );
            let var_ex = full_pixel_exhaustive_core(
                *best_mv,
                mv_lim,
                mesh_pats,
                ms_params.fine_search_interval != 0,
                is_comp,
                cost_list,
                &mut tmp_mv,
                &mut tmp_st,
                second_best_mv,
                |mv| match host.mop(McompOp::FullpelSadMv(mv, false)) {
                    McompOut::U32(x) => x,
                    _ => unreachable!(),
                },
                |mvs| match host.mop(McompOp::FullpelBatch(
                    true,
                    [
                        offset_from_fullmv(mvs[0], ref_stride) as isize,
                        offset_from_fullmv(mvs[1], ref_stride) as isize,
                        offset_from_fullmv(mvs[2], ref_stride) as isize,
                        offset_from_fullmv(mvs[3], ref_stride) as isize,
                    ],
                )) {
                    McompOut::Batch(b) => b,
                    _ => unreachable!(),
                },
                |mv| eval_mv_cost_core(host, mcp, ref_mv, MV { row: 0, col: 0 }, mv, 1),
                |mv| eval_var(mv, false),
            );
            if var_ex < var {
                var = var_ex;
                *best_mv_stats = tmp_st;
                *best_mv = tmp_mv;
            }
        }
        Ok(var)
    }

    pub(super) fn refining_search_8p_driver<H: McompHost>(
        host: &H,
        start_mv: FULLPEL_MV,
        ms_params: &FULLPEL_MOTION_SEARCH_PARAMS,
        ref_mv: MV,
        best_mv: &mut FULLPEL_MV,
    ) -> i32 {
        let (best_sad, mv) = refining_search_8p_core(
            start_mv,
            &ms_params.mv_limits,
            |c| match host.mop(McompOp::FullpelSadMv(c, true)) {
                McompOut::U32(v) => v,
                _ => unreachable!(),
            },
            |c| {
                eval_mv_cost_core(
                    host,
                    &ms_params.mv_cost_params,
                    ref_mv,
                    MV { row: 0, col: 0 },
                    c,
                    1,
                )
            },
        );
        *best_mv = mv;
        best_sad
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn intrabc_hash_driver<H: McompHost>(
        host: &H,
        ms_params: &FULLPEL_MOTION_SEARCH_PARAMS,
        ref_mv: MV,
        mi_row: i32,
        mi_col: i32,
        count: i32,
        h2: u32,
        prune: bool,
        best_mv: &mut FULLPEL_MV,
    ) -> i32 {
        let (best_cost, found) = intrabc_hash_search_core(
            ms_params.bsize,
            mi_row,
            mi_col,
            &ms_params.mv_limits,
            count,
            prune,
            || match host.mop(McompOp::HashNextBlock(h2)) {
                McompOut::HashBlock(b) => b,
                _ => unreachable!(),
            },
            |dv| matches!(host.mop(McompOp::HashIsDvValid(dv)), McompOut::Bool(true)),
            |mv| {
                let (dist, _) = match host.mop(McompOp::FullpelVar(mv, false)) {
                    McompOut::PairU32(d, s) => (d, s),
                    _ => unreachable!(),
                };
                dist as i32
                    + eval_mv_cost_core(
                        host,
                        &ms_params.mv_cost_params,
                        ref_mv,
                        get_mv_from_fullmv(&mv),
                        kZeroFullMv,
                        0,
                    )
            },
        );
        if let Some(mv) = found {
            *best_mv = mv;
        }
        best_cost
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn int_pro_driver<H: McompHost>(
        host: &H,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        width: i32,
        height: i32,
        border: i32,
        sb_size: BLOCK_SIZE,
        is_screen: bool,
        mv_limits: FullMvLimits,
        ref_mv: MV,
        me_col: i32,
        me_row: i32,
        is_var_part: bool,
        use_larger: bool,
        bd: i32,
        best_int_mv: &mut int_mv,
        y_sad_zero: &mut u32,
    ) -> u32 {
        if bd != 8 {
            best_int_mv.as_fullmv = kZeroFullMv;
            return match host.mop(McompOp::FullpelSadMv(kZeroFullMv, false)) {
                McompOut::U32(v) => v,
                _ => unreachable!(),
            };
        }
        let (bw, bh) = block_dims(bsize);
        let scroll_sb = use_larger && bsize == sb_size;
        let (left, right, top, bottom) = int_pro_search_bounds(
            mi_row,
            mi_col,
            bw,
            bh,
            width,
            height,
            border,
            me_col,
            me_row,
            scroll_sb,
            is_var_part,
        );
        let (row_norm, col_norm) = int_pro_norm_factors(bsize, bw);
        let (init_mv, sad_c, sad_r) = match host.mop(McompOp::IntProRun {
            left,
            right,
            top,
            bottom,
            bw,
            bh,
            row_norm,
            col_norm,
            bwl: i32::from(mi_size_wide_log2[bsize as usize]),
            bhl: i32::from(mi_size_high_log2[bsize as usize]),
            is_screen,
        }) {
            McompOut::IntPro(mv, sc, sr) => (mv, sc, sr),
            _ => unreachable!(),
        };
        let (best_sad, y0, final_mv) = int_pro_finalize_core(
            init_mv,
            sad_c,
            sad_r,
            is_screen,
            scroll_sb,
            mv_limits,
            ref_mv,
            |mv| match host.mop(McompOp::FullpelSadMv(mv, false)) {
                McompOut::U32(v) => v,
                _ => unreachable!(),
            },
            |mv| match host.mop(McompOp::IntProSad4(mv)) {
                McompOut::Batch(b) => b,
                _ => unreachable!(),
            },
        );
        *y_sad_zero = y0;
        best_int_mv.as_mv = get_mv_from_fullmv(&final_mv);
        best_sad
    }

    pub(super) fn obmc_full_pixel_driver<H: McompHost>(
        host: &H,
        start_mv: FULLPEL_MV,
        ms_params: &FULLPEL_MOTION_SEARCH_PARAMS,
        cfg: &search_site_config,
        ref_mv: MV,
        step_param: i32,
        best_mv: &mut FULLPEL_MV,
    ) -> i32 {
        let mcp = &ms_params.mv_cost_params;
        let (res, found) = obmc_full_pixel_search_core(
            start_mv,
            ms_params.fast_obmc_search,
            cfg,
            &ms_params.mv_limits,
            step_param,
            |off| match host.mop(McompOp::ObmcSadOff(off)) {
                McompOut::U32(v) => v,
                _ => unreachable!(),
            },
            |mv| match host.mop(McompOp::ObmcSadMv(mv)) {
                McompOut::U32(v) => v,
                _ => unreachable!(),
            },
            |mv| {
                let v = match host.mop(McompOp::ObmcVarMv(mv)) {
                    McompOut::U32(x) => x,
                    _ => unreachable!(),
                };
                v.wrapping_add(eval_mv_cost_core(
                    host,
                    mcp,
                    ref_mv,
                    get_mv_from_fullmv(&mv),
                    kZeroFullMv,
                    0,
                ) as u32) as i32
            },
            |mv| eval_mv_cost_core(host, mcp, ref_mv, MV { row: 0, col: 0 }, mv, 1),
        );
        *best_mv = found;
        res
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn subpel_search_driver<H: McompHost>(
        host: &H,
        ms_params: &SUBPEL_MOTION_SEARCH_PARAMS,
        ref_mv: MV,
        start_mv: MV,
        start_mv_stats: Option<&FULLPEL_MV_STATS>,
        cost_list: Option<&[i32; 5]>,
        has_last_list: bool,
        is_scaled: bool,
        mode: u8, // 0=full, 1=pruned, 2=pruned_more, 3=obmc
        bestmv: &mut MV,
        distortion: &mut i32,
        sse1: &mut u32,
    ) -> i32 {
        let mcp = &ms_params.mv_cost_params;
        let use_up = if mode == 3 {
            i32::from(ms_params.var_params.subpel_search_type) != USE_2_TAPS_ORIG as i32
        } else {
            i32::from(ms_params.var_params.subpel_search_type) > USE_2_TAPS as i32
        };
        let (init_err, init_dist, init_sse) = if mode == 3 {
            let (d, s) = match host.mop(if use_up {
                McompOp::ObmcSubpelUp(start_mv)
            } else {
                McompOp::ObmcSubpelInitOrig
            }) {
                McompOut::Subpel(a, b) => (a, b),
                _ => unreachable!(),
            };
            (
                (d as u32).wrapping_add(eval_mv_cost_core(
                    host,
                    mcp,
                    ref_mv,
                    start_mv,
                    kZeroFullMv,
                    0,
                ) as u32),
                d,
                s,
            )
        } else if let (Some(st), false) = (start_mv_stats, is_scaled) {
            (
                st.distortion.wrapping_add(st.err_cost as u32),
                st.distortion as i32,
                st.sse,
            )
        } else {
            let kind = if mode == 0 {
                if use_up {
                    1
                } else {
                    2
                }
            } else if is_scaled {
                1
            } else {
                2
            };
            let (d, s) = match host.mop(McompOp::SubpelErr(start_mv, kind)) {
                McompOut::Subpel(a, b) => (a, b),
                _ => unreachable!(),
            };
            (
                (d as u32).wrapping_add(eval_mv_cost_core(
                    host,
                    mcp,
                    ref_mv,
                    start_mv,
                    kZeroFullMv,
                    0,
                ) as u32),
                d,
                s,
            )
        };
        let check_rep = |cur: MV, iter: i32| -> bool {
            has_last_list
                && matches!(
                    host.mop(McompOp::CheckLastMv(iter, cur)),
                    McompOut::Bool(true)
                )
        };
        let (res, bmv, dist, sse) = if mode == 1 || mode == 2 {
            subpel_tree_pruned_core(
                start_mv,
                ms_params.allow_hp,
                i32::from(ms_params.forced_stop),
                ms_params.iters_per_step,
                cost_list,
                &ms_params.mv_limits,
                mode == 2,
                init_err,
                init_dist,
                init_sse,
                check_rep,
                |cand| {
                    let (mse, s) = match host.mop(McompOp::SubpelErr(cand, u8::from(is_scaled))) {
                        McompOut::Subpel(a, b) => (a, b),
                        _ => unreachable!(),
                    };
                    (
                        mse,
                        s,
                        (eval_mv_cost_core(host, mcp, ref_mv, cand, kZeroFullMv, 0) as u32)
                            .wrapping_add(mse as u32),
                    )
                },
            )
        } else {
            let round = subpel_rounds(i32::from(ms_params.forced_stop), ms_params.allow_hp);
            let (line_no, fname) = if mode == 3 {
                (3866, c"obmc_second_level_check_v2")
            } else {
                (2854, c"second_level_check_v2")
            };
            subpel_tree_rounds_core(
                start_mv,
                round,
                ms_params.iters_per_step,
                &ms_params.mv_limits,
                init_err,
                init_dist,
                init_sse,
                line_no,
                fname,
                |cur, iter| {
                    if mode == 3 {
                        false
                    } else {
                        check_rep(cur, iter)
                    }
                },
                |cand| {
                    if mode == 3 {
                        let (mse, s, mc_v) = if use_up {
                            let (m, s) = match host.mop(McompOp::ObmcSubpelUp(cand)) {
                                McompOut::Subpel(a, b) => (a, b),
                                _ => unreachable!(),
                            };
                            (
                                m,
                                s,
                                eval_mv_cost_core(host, mcp, ref_mv, cand, kZeroFullMv, 0) as u32,
                            )
                        } else {
                            let (m, s) = match host.mop(McompOp::ObmcSubpelOrig(cand)) {
                                McompOut::Subpel(a, b) => (a, b),
                                _ => unreachable!(),
                            };
                            (
                                m,
                                s,
                                eval_mv_cost_core(host, mcp, ref_mv, cand, kZeroFullMv, 2) as u32,
                            )
                        };
                        (mse, s, mc_v.wrapping_add(mse as u32))
                    } else {
                        let (mse, s) = match host
                            .mop(McompOp::SubpelErr(cand, u8::from(use_up || is_scaled)))
                        {
                            McompOut::Subpel(a, b) => (a, b),
                            _ => unreachable!(),
                        };
                        (
                            mse,
                            s,
                            (eval_mv_cost_core(host, mcp, ref_mv, cand, kZeroFullMv, 0) as u32)
                                .wrapping_add(mse as u32),
                        )
                    }
                },
            )
        };
        *bestmv = bmv;
        *distortion = dist;
        *sse1 = sse;
        res
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn refine_warped_mv_driver<H: McompHost>(
        host: &H,
        mut best_mv: MV,
        wm_params: WarpedMotionParams,
        num_proj_ref: i32,
        ms_params: &SUBPEL_MOTION_SEARCH_PARAMS,
        ref_mv: MV,
        bsize: BLOCK_SIZE,
        pts0: &[i32],
        pts_inref0: &[i32],
        total_samples: i32,
        search_method: WARP_SEARCH_METHOD,
        num_iterations: i32,
    ) -> (u32, MV, WarpedMotionParams, i32) {
        c_assert!(
            is_subpelmv_in_range(&ms_params.mv_limits, best_mv),
            c"av1_is_subpelmv_in_range(mv_limits, *best_mv)",
            c"upstream/aom/av1/encoder/mcomp.c",
            3553,
            c"av1_refine_warped_mv"
        );
        let init_var = match host.mop(McompOp::WarpBuildCost) {
            McompOut::U32(v) => v,
            _ => unreachable!(),
        };
        let init_mse = init_var.wrapping_add(eval_mv_cost_core(
            host,
            &ms_params.mv_cost_params,
            ref_mv,
            best_mv,
            kZeroFullMv,
            0,
        ) as u32);
        let (bestmse, wm, nref) = refine_warped_mv_core(
            &mut best_mv,
            wm_params,
            num_proj_ref,
            &ms_params.mv_limits,
            ms_params.allow_hp,
            pts0,
            pts_inref0,
            search_method,
            num_iterations,
            init_mse,
            |this_mv, pts, pts_r| match host.mop(McompOp::WarpProject {
                mv: this_mv,
                pts,
                pts_r,
                total_samples,
                bsize,
            }) {
                McompOut::WarpProj(Some((var, w, nr))) => Some((
                    var.wrapping_add(eval_mv_cost_core(
                        host,
                        &ms_params.mv_cost_params,
                        ref_mv,
                        this_mv,
                        kZeroFullMv,
                        0,
                    ) as u32),
                    w,
                    nr,
                )),
                _ => None,
            },
        );
        (bestmse, best_mv, wm, nref)
    }

    pub(super) fn get_mvpred_sse_driver<H: McompHost>(
        host: &H,
        mcp: &MV_COST_PARAMS,
        ref_mv: MV,
        best_mv: FULLPEL_MV,
    ) -> i32 {
        let sse = match host.mop(McompOp::FullpelVar(best_mv, false)) {
            McompOut::PairU32(_, s) => s,
            _ => unreachable!(),
        };
        sse.wrapping_add(eval_mv_cost_core(
            host,
            mcp,
            ref_mv,
            get_mv_from_fullmv(&best_mv),
            kZeroFullMv,
            0,
        ) as u32) as i32
    }

    #[inline(always)]
    pub(super) fn search_site_slot(search_method: SEARCH_METHODS) -> usize {
        search_method_lookup[search_method as usize] as usize
    }
}

#[inline]
fn convert_to_byteptr_u16(p: *mut u16) -> *mut u8 {
    ((p as usize) >> 1) as *mut u8
}

mod raw_host {
    use ::core::cell::Cell;
    use ::core::marker::PhantomData;
    use ::core::mem::{size_of, MaybeUninit};
    use ::core::ptr;

    use super::*;
    use crate::av1::common::common_data::{mi_size_high_log2, mi_size_wide_log2};

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum HostMode {
        Fullpel,
        Subpel,
        DsSad,
        Hash,
        IntPro,
        Warp,
        MvPred,
    }

    /// Private motion-search FFI host. Only constructed via `pub(super) unsafe fn`
    /// constructors inside `unsafe` public shims.
    pub(super) struct RawMcompHost<'a> {
        mode: HostMode,
        mcp: *const MV_COST_PARAMS,
        fp: *const FULLPEL_MOTION_SEARCH_PARAMS,
        vp: *const SUBPEL_SEARCH_VAR_PARAMS,
        xd: *mut MACROBLOCKD,
        cm: *const AV1_COMMON,
        src_2d: *const buf_2d,
        ref_2d: *const buf_2d,
        vfp: *const aom_variance_fn_ptr_t,
        hash_it: *mut VectorIterator,
        hash_remaining: Cell<usize>,
        last_list: *mut int_mv,
        last_list_len: usize,
        hash_bsize: BLOCK_SIZE,
        hash_mib_log2: i32,
        err: *mut aom_internal_error_info,
        is_scaled: bool,
        full_limits: FullMvLimits,
        subpel_limits: SubpelMvLimits,
        off_min: isize,
        off_max: isize,
        intpro_bounds: [i32; 4], // [max_left, max_right, max_top, max_bottom]
        _marker: PhantomData<&'a mut ()>,
    }

    impl<'a> RawMcompHost<'a> {
        fn empty(mode: HostMode) -> Self {
            Self {
                mode,
                mcp: ptr::null(),
                fp: ptr::null(),
                vp: ptr::null(),
                xd: ptr::null_mut(),
                cm: ptr::null(),
                src_2d: ptr::null(),
                ref_2d: ptr::null(),
                vfp: ptr::null(),
                hash_it: ptr::null_mut(),
                hash_remaining: Cell::new(0),
                last_list: ptr::null_mut(),
                last_list_len: 0,
                hash_bsize: BLOCK_4X4,
                hash_mib_log2: 0,
                err: ptr::null_mut(),
                is_scaled: false,
                full_limits: FullMvLimits {
                    col_min: 1,
                    col_max: 0,
                    row_min: 1,
                    row_max: 0,
                },
                subpel_limits: SubpelMvLimits {
                    col_min: 1,
                    col_max: 0,
                    row_min: 1,
                    row_max: 0,
                },
                off_min: 1,
                off_max: 0,
                intpro_bounds: [0; 4],
                _marker: PhantomData,
            }
        }

        fn compute_off_range(lim: &FullMvLimits, stride: i32) -> (isize, isize) {
            if lim.row_min > lim.row_max || lim.col_min > lim.col_max {
                return (1, 0);
            }
            let rs = stride as isize;
            let (r_lo, r_hi) = if rs >= 0 {
                (
                    (lim.row_min as isize).saturating_mul(rs),
                    (lim.row_max as isize).saturating_mul(rs),
                )
            } else {
                (
                    (lim.row_max as isize).saturating_mul(rs),
                    (lim.row_min as isize).saturating_mul(rs),
                )
            };
            (
                r_lo.saturating_add(lim.col_min as isize),
                r_hi.saturating_add(lim.col_max as isize),
            )
        }

        // SAFETY: caller guarantees `fp` points to a valid `FULLPEL_MOTION_SEARCH_PARAMS` for `'a`.
        // When `(*fp).mv_cost_params.mvjcost` / `mvcost[0..2]` are non-null, `mvjcost` must cover
        // `0..MV_JOINTS` and each `mvcost[i]` must point to the center of an initialized
        // `2 * MV_MAX + 1` (`MV_VALS`) array valid for signed offsets `-MV_MAX..=MV_MAX`.
        pub(super) unsafe fn for_fullpel(fp: *const FULLPEL_MOTION_SEARCH_PARAMS) -> Self {
            let mut h = Self::empty(HostMode::Fullpel);
            h.fp = fp;
            h.mcp = &raw const (*fp).mv_cost_params;
            h.full_limits = (*fp).mv_limits;
            let r = (*fp).ms_buffers.ref_0;
            if !r.is_null() {
                let (lo, hi) = Self::compute_off_range(&h.full_limits, (*r).stride);
                h.off_min = lo;
                h.off_max = hi;
            }
            h
        }

        // SAFETY: caller guarantees `xd`, `cm`, `ms_params`, and optional `last_list`
        // (covering `last_list_len` entries when non-null) are valid for `'a`.
        // When `(*ms_params).mv_cost_params.mvjcost` / `mvcost[0..2]` are non-null, `mvjcost`
        // must cover `0..MV_JOINTS` and each `mvcost[i]` must point to the center of an
        // initialized `2 * MV_MAX + 1` (`MV_VALS`) array valid for signed offsets `-MV_MAX..=MV_MAX`.
        pub(super) unsafe fn for_subpel(
            xd: *mut MACROBLOCKD,
            cm: *const AV1_COMMON,
            ms_params: *const SUBPEL_MOTION_SEARCH_PARAMS,
            last_list: *mut int_mv,
            last_list_len: usize,
            check_scale: bool,
        ) -> Self {
            let mut h = Self::empty(HostMode::Subpel);
            h.xd = xd;
            h.cm = cm;
            h.vp = &raw const (*ms_params).var_params;
            h.mcp = &raw const (*ms_params).mv_cost_params;
            h.subpel_limits = (*ms_params).mv_limits;
            h.last_list = last_list;
            h.last_list_len = if last_list.is_null() {
                0
            } else {
                last_list_len
            };
            if check_scale {
                let sf = if (**(*xd).mi).use_intrabc() != 0 {
                    &raw const (*cm).sf_identity
                } else {
                    (*xd).block_ref_scale_factors[0]
                };
                h.is_scaled = av1_is_scaled(sf) != 0;
            }
            h
        }

        // SAFETY: caller guarantees `xd`, `cm`, `ms_params`, `bestmv`, `distortion`, `sse1`,
        // and optional `start_mv_stats`/`last_list` are valid.
        #[allow(clippy::too_many_arguments)]
        pub(super) unsafe fn run_subpel(
            xd: *mut MACROBLOCKD,
            cm: *const AV1_COMMON,
            ms_params: *const SUBPEL_MOTION_SEARCH_PARAMS,
            start_mv: MV,
            start_mv_stats: *const FULLPEL_MV_STATS,
            bestmv: *mut MV,
            distortion: *mut i32,
            sse1: *mut u32,
            last_list: *mut int_mv,
            mode: u8,
        ) -> i32 {
            let is_obmc = mode == 3;
            let h = Self::for_subpel(
                xd,
                cm,
                ms_params,
                if is_obmc {
                    ::core::ptr::null_mut()
                } else {
                    last_list
                },
                if is_obmc { 0 } else { 3 },
                !is_obmc,
            );
            let cl = (mode == 1 || mode == 2) && !(*ms_params).cost_list.is_null();
            core::subpel_search_driver(
                &h,
                &*ms_params,
                *(*ms_params).mv_cost_params.ref_mv,
                start_mv,
                (!is_obmc && !start_mv_stats.is_null()).then(|| &*start_mv_stats),
                cl.then(|| &*(*ms_params).cost_list.cast::<[i32; 5]>()),
                !is_obmc && !last_list.is_null(),
                h.is_scaled,
                mode,
                &mut *bestmv,
                &mut *distortion,
                &mut *sse1,
            )
        }

        // SAFETY: caller guarantees all non-null pointers in `init` are valid for `'a`.
        // When `mv_cost_params` is provided with non-null `mvjcost` / `mvcost[0..2]`, `mvjcost`
        // must cover `0..MV_JOINTS` and each `mvcost[i]` must point to the center of an
        // initialized `2 * MV_MAX + 1` (`MV_VALS`) array valid for signed offsets `-MV_MAX..=MV_MAX`.
        pub(super) unsafe fn for_misc(init: MiscInit) -> Self {
            match init {
                MiscInit::DsSad(s, r, v, bs, lim) => {
                    let mut h = Self::empty(HostMode::DsSad);
                    h.src_2d = s;
                    h.ref_2d = r;
                    h.vfp = v;
                    h.hash_bsize = bs;
                    h.full_limits = lim;
                    h
                }
                MiscInit::Hash(fp, mcp, xd, cm, it, bs, mib, count) => {
                    let mut h = Self::empty(HostMode::Hash);
                    h.fp = fp;
                    h.mcp = mcp;
                    h.xd = xd;
                    h.cm = cm;
                    h.hash_it = it;
                    h.hash_remaining = Cell::new(count);
                    h.hash_bsize = bs;
                    h.hash_mib_log2 = mib;
                    if !fp.is_null() {
                        h.full_limits = (*fp).mv_limits;
                    }
                    h
                }
                MiscInit::IntPro(s, r, v, bs, err, bounds) => {
                    let mut h = Self::empty(HostMode::IntPro);
                    h.src_2d = s;
                    h.ref_2d = r;
                    h.vfp = v;
                    h.hash_bsize = bs;
                    h.err = err;
                    h.intpro_bounds = bounds;
                    h.full_limits = FullMvLimits {
                        col_min: -bounds[0],
                        col_max: bounds[1],
                        row_min: -bounds[2],
                        row_max: bounds[3],
                    };
                    h
                }
                MiscInit::Warp(mcp, xd, cm, s, v, bs) => {
                    let mut h = Self::empty(HostMode::Warp);
                    h.mcp = mcp;
                    h.xd = xd;
                    h.cm = cm;
                    h.src_2d = s;
                    h.vfp = v;
                    h.hash_bsize = bs;
                    h
                }
                MiscInit::MvPred(mcp, s, r, v, mv) => {
                    let mut h = Self::empty(HostMode::MvPred);
                    h.mcp = mcp;
                    h.src_2d = s;
                    h.ref_2d = r;
                    h.vfp = v;
                    h.full_limits = FullMvLimits {
                        col_min: i32::from(mv.col),
                        col_max: i32::from(mv.col),
                        row_min: i32::from(mv.row),
                        row_max: i32::from(mv.row),
                    };
                    h
                }
            }
        }
    }

    pub(super) enum MiscInit {
        DsSad(
            *const buf_2d,
            *const buf_2d,
            *const aom_variance_fn_ptr_t,
            BLOCK_SIZE,
            FullMvLimits,
        ),
        Hash(
            *const FULLPEL_MOTION_SEARCH_PARAMS,
            *const MV_COST_PARAMS,
            *mut MACROBLOCKD,
            *const AV1_COMMON,
            *mut VectorIterator,
            BLOCK_SIZE,
            i32,
            usize,
        ),
        IntPro(
            *const buf_2d,
            *const buf_2d,
            *const aom_variance_fn_ptr_t,
            BLOCK_SIZE,
            *mut aom_internal_error_info,
            [i32; 4],
        ),
        Warp(
            *const MV_COST_PARAMS,
            *mut MACROBLOCKD,
            *const AV1_COMMON,
            *const buf_2d,
            *const aom_variance_fn_ptr_t,
            BLOCK_SIZE,
        ),
        MvPred(
            *const MV_COST_PARAMS,
            *const buf_2d,
            *const buf_2d,
            *const aom_variance_fn_ptr_t,
            FULLPEL_MV,
        ),
    }

    impl core::McompHost for RawMcompHost<'_> {
        fn mop(&self, op: core::McompOp<'_>) -> core::McompOut {
            match op {
                core::McompOp::DsSadPair(_) | core::McompOp::MvCostRaw(_) => {
                    match &op {
                        core::McompOp::DsSadPair(mv) => {
                            assert!(
                                self.mode == HostMode::DsSad
                                    && !self.src_2d.is_null()
                                    && !self.ref_2d.is_null()
                                    && !self.vfp.is_null()
                                    && core::is_fullmv_in_range(&self.full_limits, *mv),
                                "DsSadPair mode or MV OOB"
                            );
                        }
                        core::McompOp::MvCostRaw(d) => {
                            assert!(
                                !matches!(self.mode, HostMode::DsSad | HostMode::IntPro)
                                    && !self.mcp.is_null()
                                    && (-MV_MAX..=MV_MAX).contains(&i32::from(d.row))
                                    && (-MV_MAX..=MV_MAX).contains(&i32::from(d.col)),
                                "MvCostRaw mode or MV delta OOB"
                            );
                        }
                        _ => unreachable!(),
                    }
                    // SAFETY: host mode, non-null pointers, and MV/table bounds verified above.
                    unsafe {
                        match op {
                            core::McompOp::DsSadPair(mv) => {
                                let (r0, s0, f) = (
                                    self.ref_2d,
                                    self.src_2d,
                                    (*self.vfp).sdsf.expect("non-null"),
                                );
                                assert!(
                                    !(*s0).buf.is_null() && !(*r0).buf.is_null(),
                                    "null DsSadPair buf"
                                );
                                let (rs, ss, sb, ba) = (
                                    (*r0).stride,
                                    (*s0).stride,
                                    (*s0).buf,
                                    get_buf_from_fullmv(r0, &mv),
                                );
                                core::McompOut::PairU32(
                                    f(sb, ss, ba, rs),
                                    f(sb.offset(ss as isize), ss, ba.offset(rs as isize), rs),
                                )
                            }
                            core::McompOp::MvCostRaw(d) => {
                                let mvc = (&raw const (*self.mcp).mvcost).cast::<*const i32>();
                                let (j, r, c) = ((*self.mcp).mvjcost, *mvc.add(0), *mvc.add(1));
                                assert!(
                                    !j.is_null() && !r.is_null() && !c.is_null(),
                                    "null mvcost table"
                                );
                                core::McompOut::I32(
                                    *j.add(mv_joint(d) as usize)
                                        + *r.offset(d.row as isize)
                                        + *c.offset(d.col as isize),
                                )
                            }
                            _ => unreachable!(),
                        }
                    }
                }
                core::McompOp::FullpelSadOff(off, allow_comp) => {
                    assert!(
                        self.mode == HostMode::Fullpel
                            && !self.fp.is_null()
                            && off >= self.off_min
                            && off <= self.off_max,
                        "FullpelSadOff mode or offset OOB"
                    );
                    // SAFETY: `self.fp` mode and `off` within `[off_min, off_max]` verified above.
                    let sad = unsafe {
                        let mb = &raw const (*self.fp).ms_buffers;
                        let (s, r) = ((*mb).src, (*mb).ref_0);
                        assert!(
                            !s.is_null()
                                && !r.is_null()
                                && !(*s).buf.is_null()
                                && !(*r).buf.is_null(),
                            "null fullpel buf"
                        );
                        let p = (*r).buf.offset(off);
                        if allow_comp && !(*mb).mask.is_null() {
                            assert!(!(*self.fp).vfp.is_null(), "FullpelSadOff null vfp");
                            (*(*self.fp).vfp).msdf.expect("non-null")(
                                (*s).buf,
                                (*s).stride,
                                p,
                                (*r).stride,
                                (*mb).second_pred,
                                (*mb).mask,
                                (*mb).mask_stride,
                                (*mb).inv_mask,
                            )
                        } else if allow_comp && !(*mb).second_pred.is_null() {
                            assert!(!(*self.fp).vfp.is_null(), "FullpelSadOff null vfp");
                            (*(*self.fp).vfp).sdaf.expect("non-null")(
                                (*s).buf,
                                (*s).stride,
                                p,
                                (*r).stride,
                                (*mb).second_pred,
                            )
                        } else {
                            (*self.fp).sdf.expect("non-null")((*s).buf, (*s).stride, p, (*r).stride)
                        }
                    };
                    core::McompOut::U32(sad)
                }
                core::McompOp::FullpelSadMv(mv, allow_comp) => {
                    assert!(
                        matches!(
                            self.mode,
                            HostMode::Fullpel
                                | HostMode::Hash
                                | HostMode::IntPro
                                | HostMode::MvPred
                        ) && (!allow_comp || self.mode == HostMode::Fullpel)
                            && (!self.fp.is_null()
                                || (!self.vfp.is_null()
                                    && !self.src_2d.is_null()
                                    && !self.ref_2d.is_null()))
                            && core::is_fullmv_in_range(&self.full_limits, mv),
                        "FullpelSadMv mode, ptr, or MV OOB"
                    );
                    // SAFETY: host mode, non-null `fp`/`vfp`/`src`/`ref`, and `mv` within `full_limits` verified above.
                    let sad = unsafe {
                        let (s, r) = if !self.fp.is_null() {
                            ((*self.fp).ms_buffers.src, (*self.fp).ms_buffers.ref_0)
                        } else {
                            (self.src_2d, self.ref_2d)
                        };
                        assert!(
                            !s.is_null()
                                && !r.is_null()
                                && !(*s).buf.is_null()
                                && !(*r).buf.is_null(),
                            "null fullpel sad buf"
                        );
                        let p = get_buf_from_fullmv(r, &mv);
                        if allow_comp && !self.fp.is_null() && !(*self.fp).ms_buffers.mask.is_null()
                        {
                            assert!(!(*self.fp).vfp.is_null(), "FullpelSadMv null vfp");
                            let mb = &raw const (*self.fp).ms_buffers;
                            (*(*self.fp).vfp).msdf.expect("non-null")(
                                (*s).buf,
                                (*s).stride,
                                p,
                                (*r).stride,
                                (*mb).second_pred,
                                (*mb).mask,
                                (*mb).mask_stride,
                                (*mb).inv_mask,
                            )
                        } else if allow_comp
                            && !self.fp.is_null()
                            && !(*self.fp).ms_buffers.second_pred.is_null()
                        {
                            assert!(!(*self.fp).vfp.is_null(), "FullpelSadMv null vfp");
                            c_assert!(
                                (*(*self.fp).vfp).sdaf.is_some(),
                                c"vfp->sdaf != NULL",
                                c"upstream/aom/av1/encoder/mcomp.c",
                                730,
                                c"get_mvpred_compound_sad"
                            );
                            (*(*self.fp).vfp).sdaf.expect("non-null")(
                                (*s).buf,
                                (*s).stride,
                                p,
                                (*r).stride,
                                (*self.fp).ms_buffers.second_pred,
                            )
                        } else {
                            (if !self.fp.is_null() {
                                (*self.fp).sdf
                            } else {
                                (*self.vfp).sdf
                            })
                            .expect("non-null")(
                                (*s).buf, (*s).stride, p, (*r).stride
                            )
                        }
                    };
                    core::McompOut::U32(sad)
                }
                core::McompOp::FullpelBatch(is_x4, offs) => {
                    let count = if is_x4 { 4 } else { 3 };
                    assert!(
                        self.mode == HostMode::Fullpel
                            && !self.fp.is_null()
                            && offs[..count]
                                .iter()
                                .all(|&o| o >= self.off_min && o <= self.off_max),
                        "FullpelBatch mode or offset OOB"
                    );
                    let mut sads = [0u32; 4];
                    // SAFETY: `self.fp` mode and all active offsets verified in `[off_min, off_max]`.
                    unsafe {
                        let (s, r) = ((*self.fp).ms_buffers.src, (*self.fp).ms_buffers.ref_0);
                        assert!(
                            !s.is_null()
                                && !r.is_null()
                                && !(*s).buf.is_null()
                                && !(*r).buf.is_null(),
                            "null batch buf"
                        );
                        let rb = (*r).buf;
                        let ptrs = [
                            rb.offset(offs[0]).cast_const(),
                            rb.offset(offs[1]).cast_const(),
                            rb.offset(offs[2]).cast_const(),
                            if is_x4 {
                                rb.offset(offs[3]).cast_const()
                            } else {
                                rb.offset(offs[2]).cast_const()
                            },
                        ];
                        (if is_x4 {
                            (*self.fp).sdx4df
                        } else {
                            (*self.fp).sdx3df
                        })
                        .expect("non-null")(
                            (*s).buf,
                            (*s).stride,
                            ptrs.as_ptr(),
                            (*r).stride,
                            sads.as_mut_ptr(),
                        );
                    }
                    core::McompOut::Batch(sads)
                }
                core::McompOp::FullpelVar(_, _) | core::McompOp::RetryFullSadCheck(_) => {
                    match &op {
                        core::McompOp::FullpelVar(mv, allow_comp) => {
                            assert!(
                                matches!(
                                    self.mode,
                                    HostMode::Fullpel | HostMode::Hash | HostMode::MvPred
                                ) && (!*allow_comp || self.mode == HostMode::Fullpel)
                                    && core::is_fullmv_in_range(&self.full_limits, *mv),
                                "FullpelVar mode or MV OOB"
                            );
                        }
                        core::McompOp::RetryFullSadCheck(mv) => {
                            assert!(
                                self.mode == HostMode::Fullpel
                                    && !self.fp.is_null()
                                    && core::is_fullmv_in_range(&self.full_limits, *mv),
                                "RetryFullSadCheck mode or MV OOB"
                            );
                        }
                        _ => unreachable!(),
                    }
                    // SAFETY: host mode and `mv` within `full_limits` verified above.
                    unsafe {
                        match op {
                            core::McompOp::FullpelVar(mv, allow_comp) => {
                                let mut sse = 0u32;
                                let (vfp, s, r) = if !self.fp.is_null() {
                                    (
                                        (*self.fp).vfp,
                                        (*self.fp).ms_buffers.src,
                                        (*self.fp).ms_buffers.ref_0,
                                    )
                                } else {
                                    (self.vfp, self.src_2d, self.ref_2d)
                                };
                                assert!(
                                    !vfp.is_null()
                                        && !s.is_null()
                                        && !r.is_null()
                                        && !(*s).buf.is_null()
                                        && !(*r).buf.is_null(),
                                    "null FullpelVar ptr"
                                );
                                let ra = get_buf_from_fullmv(r, &mv);
                                let dist = if allow_comp
                                    && !self.fp.is_null()
                                    && !(*self.fp).ms_buffers.mask.is_null()
                                {
                                    let mb = &raw const (*self.fp).ms_buffers;
                                    (*vfp).msvf.expect("non-null")(
                                        ra,
                                        (*r).stride,
                                        0,
                                        0,
                                        (*s).buf,
                                        (*s).stride,
                                        (*mb).second_pred,
                                        (*mb).mask,
                                        (*mb).mask_stride,
                                        (*mb).inv_mask,
                                        &raw mut sse,
                                    )
                                } else if allow_comp
                                    && !self.fp.is_null()
                                    && !(*self.fp).ms_buffers.second_pred.is_null()
                                {
                                    (*vfp).svaf.expect("non-null")(
                                        ra,
                                        (*r).stride,
                                        0,
                                        0,
                                        (*s).buf,
                                        (*s).stride,
                                        &raw mut sse,
                                        (*self.fp).ms_buffers.second_pred,
                                    )
                                } else {
                                    (*vfp).vf.expect("non-null")(
                                        (*s).buf,
                                        (*s).stride,
                                        ra,
                                        (*r).stride,
                                        &raw mut sse,
                                    )
                                };
                                core::McompOut::PairU32(dist, sse)
                            }
                            core::McompOp::RetryFullSadCheck(mv) => {
                                let (vfp, s, r) = (
                                    (*self.fp).vfp,
                                    (*self.fp).ms_buffers.src,
                                    (*self.fp).ms_buffers.ref_0,
                                );
                                assert!(
                                    !vfp.is_null()
                                        && !s.is_null()
                                        && !r.is_null()
                                        && !(*s).buf.is_null()
                                        && !(*r).buf.is_null(),
                                    "null RetryFullSadCheck ptr"
                                );
                                let ba = get_buf_from_fullmv(r, &mv);
                                core::McompOut::PairI32(
                                    (*vfp).sdf.expect("non-null")(
                                        (*s).buf,
                                        (*s).stride,
                                        ba,
                                        (*r).stride,
                                    ) as i32,
                                    (*vfp).sdsf.expect("non-null")(
                                        (*s).buf,
                                        (*s).stride,
                                        ba,
                                        (*r).stride,
                                    ) as i32,
                                )
                            }
                            _ => unreachable!(),
                        }
                    }
                }
                core::McompOp::ObmcSadOff(_)
                | core::McompOp::ObmcSadMv(_)
                | core::McompOp::ObmcVarMv(_) => {
                    assert!(
                        self.mode == HostMode::Fullpel && !self.fp.is_null(),
                        "OBMC fullpel op requires Fullpel host"
                    );
                    match &op {
                        core::McompOp::ObmcSadOff(off) => {
                            assert!(
                                *off >= self.off_min && *off <= self.off_max,
                                "ObmcSadOff OOB"
                            )
                        }
                        core::McompOp::ObmcSadMv(mv) | core::McompOp::ObmcVarMv(mv) => {
                            assert!(
                                core::is_fullmv_in_range(&self.full_limits, *mv),
                                "Obmc fullpel MV OOB"
                            )
                        }
                        _ => unreachable!(),
                    }
                    // SAFETY: `self.fp` mode and offset/MV bounds verified above.
                    let val = unsafe {
                        let (mb, r) = (
                            &raw const (*self.fp).ms_buffers,
                            (*self.fp).ms_buffers.ref_0,
                        );
                        assert!(
                            !r.is_null()
                                && !(*self.fp).vfp.is_null()
                                && !(*r).buf.is_null()
                                && !(*mb).wsrc.is_null()
                                && !(*mb).obmc_mask.is_null(),
                            "null OBMC fullpel buf"
                        );
                        match op {
                            core::McompOp::ObmcSadOff(off) => {
                                (*(*self.fp).vfp).osdf.expect("non-null")(
                                    (*r).buf.offset(off),
                                    (*r).stride,
                                    (*mb).wsrc,
                                    (*mb).obmc_mask,
                                )
                            }
                            core::McompOp::ObmcSadMv(mv) => {
                                (*(*self.fp).vfp).osdf.expect("non-null")(
                                    get_buf_from_fullmv(r, &mv),
                                    (*r).stride,
                                    (*mb).wsrc,
                                    (*mb).obmc_mask,
                                )
                            }
                            core::McompOp::ObmcVarMv(mv) => {
                                let mut u = 0u32;
                                (*(*self.fp).vfp).ovf.expect("non-null")(
                                    get_buf_from_fullmv(r, &mv),
                                    (*r).stride,
                                    (*mb).wsrc,
                                    (*mb).obmc_mask,
                                    &raw mut u,
                                )
                            }
                            _ => unreachable!(),
                        }
                    };
                    core::McompOut::U32(val)
                }
                core::McompOp::SubpelErr(mv, kind) => {
                    assert!(
                        self.mode == HostMode::Subpel
                            && !self.vp.is_null()
                            && !self.xd.is_null()
                            && (kind != 1 || !self.cm.is_null())
                            && core::is_subpelmv_in_range(&self.subpel_limits, mv),
                        "SubpelErr mode or MV OOB"
                    );
                    let (sx, sy) = (
                        core::get_subpel_part(i32::from(mv.col)),
                        core::get_subpel_part(i32::from(mv.row)),
                    );
                    let mut sse = 0u32;
                    // SAFETY: `Subpel` host mode, non-null pointers, and `subpel_limits` verified above.
                    let err = unsafe {
                        let (vp, mb) = (self.vp, &raw const (*self.vp).ms_buffers);
                        let (s, r, vfp) = ((*mb).src, (*mb).ref_0, (*vp).vfp);
                        assert!(
                            !s.is_null()
                                && !r.is_null()
                                && !vfp.is_null()
                                && !(*s).buf.is_null()
                                && !(*r).buf.is_null()
                                && !(*self.xd).cur_buf.is_null()
                                && (kind != 1 || !(*self.xd).tmp_upsample_pred.is_null()),
                            "null SubpelErr buf"
                        );
                        let (sb, ss, rs, r0) = (
                            (*s).buf,
                            (*s).stride,
                            (*r).stride,
                            (*r).buf
                                .offset(core::offset_from_mv(mv, (*r).stride) as isize),
                        );
                        let (sec, mask, ms, inv, w, h, hbd) = (
                            (*mb).second_pred,
                            (*mb).mask,
                            (*mb).mask_stride,
                            (*mb).inv_mask,
                            (*vp).w,
                            (*vp).h,
                            is_cur_buf_hbd(self.xd) != 0,
                        );
                        match kind {
                            0 => {
                                if sec.is_null() {
                                    (*vfp).svf.expect("non-null")(
                                        r0,
                                        rs,
                                        sx,
                                        sy,
                                        sb,
                                        ss,
                                        &raw mut sse,
                                    )
                                } else if !mask.is_null() {
                                    (*vfp).msvf.expect("non-null")(
                                        r0,
                                        rs,
                                        sx,
                                        sy,
                                        sb,
                                        ss,
                                        sec,
                                        mask,
                                        ms,
                                        inv,
                                        &raw mut sse,
                                    )
                                } else {
                                    (*vfp).svaf.expect("non-null")(
                                        r0,
                                        rs,
                                        sx,
                                        sy,
                                        sb,
                                        ss,
                                        &raw mut sse,
                                        sec,
                                    )
                                }
                            }
                            1 => {
                                let (st, mr, mc, vf) = (
                                    i32::from((*vp).subpel_search_type),
                                    (*self.xd).mi_row,
                                    (*self.xd).mi_col,
                                    (*vfp).vf.expect("non-null"),
                                );
                                let p = if hbd {
                                    convert_to_byteptr_u16(
                                        (*self.xd).tmp_upsample_pred.cast::<u16>(),
                                    )
                                } else {
                                    (*self.xd).tmp_upsample_pred
                                };
                                if hbd {
                                    let bd = (*self.xd).bd;
                                    if !sec.is_null() && !mask.is_null() {
                                        aom_highbd_comp_mask_upsampled_pred(
                                            self.xd, self.cm, mr, mc, &mv, p, sec, w, h, sx, sy,
                                            r0, rs, mask, ms, inv, bd, st,
                                        );
                                    } else if !sec.is_null() {
                                        aom_highbd_comp_avg_upsampled_pred_c(
                                            self.xd, self.cm, mr, mc, &mv, p, sec, w, h, sx, sy,
                                            r0, rs, bd, st,
                                        );
                                    } else {
                                        aom_highbd_upsampled_pred_c(
                                            self.xd, self.cm, mr, mc, &mv, p, w, h, sx, sy, r0, rs,
                                            bd, st,
                                        );
                                    }
                                } else if !sec.is_null() && !mask.is_null() {
                                    aom_comp_mask_upsampled_pred(
                                        self.xd, self.cm, mr, mc, &mv, p, sec, w, h, sx, sy, r0,
                                        rs, mask, ms, inv, st,
                                    );
                                } else if !sec.is_null() {
                                    aom_comp_avg_upsampled_pred_c(
                                        self.xd, self.cm, mr, mc, &mv, p, sec, w, h, sx, sy, r0,
                                        rs, st,
                                    );
                                } else {
                                    aom_upsampled_pred_c(
                                        self.xd, self.cm, mr, mc, &mv, p, w, h, sx, sy, r0, rs, st,
                                    );
                                }
                                vf(p, w, sb, ss, &raw mut sse)
                            }
                            _ => {
                                let vf = (*vfp).vf.expect("non-null");
                                if sec.is_null() {
                                    vf(r0, rs, sb, ss, &raw mut sse)
                                } else if hbd {
                                    let mut buf = MaybeUninit::<
                                        crate::platform::Aligned16<[u16; 16384]>,
                                    >::uninit();
                                    let p8 = convert_to_byteptr_u16(buf.as_mut_ptr().cast::<u16>());
                                    if !mask.is_null() {
                                        aom_highbd_comp_mask_pred_c(
                                            p8, sec, w, h, r0, rs, mask, ms, inv,
                                        );
                                    } else {
                                        aom_highbd_comp_avg_pred_c(p8, sec, w, h, r0, rs);
                                    }
                                    vf(p8, w, sb, ss, &raw mut sse)
                                } else {
                                    let mut buf = MaybeUninit::<
                                        crate::platform::Aligned16<[u8; 16384]>,
                                    >::uninit();
                                    let p = buf.as_mut_ptr().cast::<u8>();
                                    if !mask.is_null() {
                                        aom_comp_mask_pred_c(p, sec, w, h, r0, rs, mask, ms, inv);
                                    } else {
                                        aom_comp_avg_pred_c(p, sec, w, h, r0, rs);
                                    }
                                    vf(p, w, sb, ss, &raw mut sse)
                                }
                            }
                        }
                    };
                    core::McompOut::Subpel(err as i32, sse)
                }
                core::McompOp::ObmcSubpelUp(_)
                | core::McompOp::ObmcSubpelOrig(_)
                | core::McompOp::ObmcSubpelInitOrig => {
                    assert!(
                        self.mode == HostMode::Subpel && !self.vp.is_null(),
                        "OBMC subpel op requires Subpel host"
                    );
                    match &op {
                        core::McompOp::ObmcSubpelUp(cand) => {
                            assert!(
                                !self.xd.is_null()
                                    && !self.cm.is_null()
                                    && core::is_subpelmv_in_range(&self.subpel_limits, *cand),
                                "ObmcSubpelUp MV OOB"
                            );
                        }
                        core::McompOp::ObmcSubpelOrig(cand) => {
                            assert!(
                                core::is_subpelmv_in_range(&self.subpel_limits, *cand),
                                "ObmcSubpelOrig MV OOB"
                            );
                        }
                        core::McompOp::ObmcSubpelInitOrig => {}
                        _ => unreachable!(),
                    }
                    let mut sse = 0u32;
                    // SAFETY: `Subpel` host mode, non-null pointers, and `subpel_limits` verified above.
                    let err = unsafe {
                        let (vp, mb) = (self.vp, &raw const (*self.vp).ms_buffers);
                        let r = (*mb).ref_0;
                        assert!(
                            !r.is_null()
                                && !(*r).buf.is_null()
                                && !(*mb).wsrc.is_null()
                                && !(*mb).obmc_mask.is_null()
                                && !(*vp).vfp.is_null(),
                            "null OBMC subpel buf"
                        );
                        match op {
                            core::McompOp::ObmcSubpelUp(cand) => {
                                assert!(
                                    !(*self.xd).cur_buf.is_null()
                                        && !(*self.xd).tmp_upsample_pred.is_null(),
                                    "null ObmcSubpelUp xd buf"
                                );
                                let (st, w, h) =
                                    (i32::from((*vp).subpel_search_type), (*vp).w, (*vp).h);
                                let (r0, sx, sy) = (
                                    (*r).buf
                                        .offset(core::offset_from_mv(cand, (*r).stride) as isize),
                                    core::get_subpel_part(i32::from(cand.col)),
                                    core::get_subpel_part(i32::from(cand.row)),
                                );
                                let p = if is_cur_buf_hbd(self.xd) != 0 {
                                    let p8 = convert_to_byteptr_u16(
                                        (*self.xd).tmp_upsample_pred.cast::<u16>(),
                                    );
                                    aom_highbd_upsampled_pred_c(
                                        self.xd,
                                        self.cm,
                                        (*self.xd).mi_row,
                                        (*self.xd).mi_col,
                                        &cand,
                                        p8,
                                        w,
                                        h,
                                        sx,
                                        sy,
                                        r0,
                                        (*r).stride,
                                        (*self.xd).bd,
                                        st,
                                    );
                                    p8
                                } else {
                                    let p = (*self.xd).tmp_upsample_pred;
                                    aom_upsampled_pred_c(
                                        self.xd,
                                        self.cm,
                                        (*self.xd).mi_row,
                                        (*self.xd).mi_col,
                                        &cand,
                                        p,
                                        w,
                                        h,
                                        sx,
                                        sy,
                                        r0,
                                        (*r).stride,
                                        st,
                                    );
                                    p
                                };
                                (*(*vp).vfp).ovf.expect("non-null")(
                                    p,
                                    w,
                                    (*mb).wsrc,
                                    (*mb).obmc_mask,
                                    &raw mut sse,
                                ) as i32
                            }
                            core::McompOp::ObmcSubpelOrig(cand) => {
                                (*(*vp).vfp).osvf.expect("non-null")(
                                    (*r).buf
                                        .offset(core::offset_from_mv(cand, (*r).stride) as isize),
                                    (*r).stride,
                                    core::get_subpel_part(i32::from(cand.col)),
                                    core::get_subpel_part(i32::from(cand.row)),
                                    (*mb).wsrc,
                                    (*mb).obmc_mask,
                                    &raw mut sse,
                                ) as i32
                            }
                            core::McompOp::ObmcSubpelInitOrig => {
                                (*(*vp).vfp).ovf.expect("non-null")(
                                    (*r).buf,
                                    (*r).stride,
                                    (*mb).wsrc,
                                    (*mb).obmc_mask,
                                    &raw mut sse,
                                ) as i32
                            }
                            _ => unreachable!(),
                        }
                    };
                    core::McompOut::Subpel(err, sse)
                }
                core::McompOp::CheckLastMv(iter, cur) => {
                    assert!(
                        self.mode == HostMode::Subpel,
                        "CheckLastMv requires Subpel host"
                    );
                    let idx = usize::try_from(iter).expect("negative subpel iter");
                    assert!(
                        !self.last_list.is_null() && idx < self.last_list_len,
                        "last_mv_search_list OOB"
                    );
                    // SAFETY: `idx < self.last_list_len` verified above for non-null `self.last_list`.
                    let repeated = unsafe {
                        let slot = self.last_list.add(idx);
                        let prev = (*slot).as_mv;
                        if prev.row == cur.row && prev.col == cur.col {
                            true
                        } else {
                            (*slot).as_mv = cur;
                            false
                        }
                    };
                    core::McompOut::Bool(repeated)
                }
                core::McompOp::HashNextBlock(_) | core::McompOp::HashIsDvValid(_) => {
                    assert!(self.mode == HostMode::Hash, "Hash op requires Hash host");
                    match &op {
                        core::McompOp::HashNextBlock(_) => {
                            let rem = self.hash_remaining.get();
                            assert!(!self.hash_it.is_null() && rem > 0, "hash iterator OOB");
                            self.hash_remaining.set(rem - 1);
                        }
                        core::McompOp::HashIsDvValid(_) => {
                            assert!(!self.cm.is_null() && !self.xd.is_null(), "null hash ctx");
                        }
                        _ => unreachable!(),
                    }
                    // SAFETY: `Hash` host mode, non-null pointers, and remaining bucket count verified above.
                    unsafe {
                        match op {
                            core::McompOp::HashNextBlock(h2) => {
                                let mut bh = *aom_iterator_get(self.hash_it).cast::<block_hash>();
                                aom_iterator_increment(self.hash_it);
                                if bh.hash_value2 != h2 {
                                    bh.hash_value2 = u32::MAX;
                                }
                                core::McompOut::HashBlock(bh)
                            }
                            core::McompOp::HashIsDvValid(dv) => core::McompOut::Bool(
                                av1_is_dv_valid(
                                    dv,
                                    self.cm,
                                    self.xd,
                                    (*self.xd).mi_row,
                                    (*self.xd).mi_col,
                                    self.hash_bsize,
                                    self.hash_mib_log2,
                                ) != 0,
                            ),
                            _ => unreachable!(),
                        }
                    }
                }
                core::McompOp::IntProRun {
                    left,
                    right,
                    top,
                    bottom,
                    bw,
                    bh,
                    row_norm,
                    col_norm,
                    bwl,
                    bhl,
                    is_screen,
                } => {
                    assert!(
                        self.mode == HostMode::IntPro
                            && !self.src_2d.is_null()
                            && !self.ref_2d.is_null(),
                        "IntProRun requires IntPro host"
                    );
                    let (exp_bw, exp_bh) = core::block_dims(self.hash_bsize);
                    let (exp_bwl, exp_bhl) = (
                        i32::from(mi_size_wide_log2[self.hash_bsize as usize]),
                        i32::from(mi_size_high_log2[self.hash_bsize as usize]),
                    );
                    let [ml, mr, mt, mb] = self.intpro_bounds;
                    assert!(
                        left >= 0
                            && right >= 0
                            && top >= 0
                            && bottom >= 0
                            && left <= ml
                            && right <= mr
                            && top <= mt
                            && bottom <= mb
                            && bw == exp_bw
                            && bh == exp_bh
                            && bwl == exp_bwl
                            && bhl == exp_bhl,
                        "int_pro dims OOB"
                    );
                    let (w_ref, h_ref) = (left + right + bw, top + bottom + bh);
                    assert!(w_ref > 0 && h_ref > 0 && bw > 0 && bh > 0, "int_pro dims");
                    let hb = aom_malloc((w_ref as usize) * size_of::<i16>()) as *mut i16;
                    let vb = aom_malloc((h_ref as usize) * size_of::<i16>()) as *mut i16;
                    let sh = aom_malloc((bw as usize) * size_of::<i16>()) as *mut i16;
                    let sv = aom_malloc((bh as usize) * size_of::<i16>()) as *mut i16;
                    let (mut sc, mut sr) = (0, 0);
                    // SAFETY: `hb`/`vb`/`sh`/`sv` are checked for null, freed before return,
                    // and `src_2d`/`ref_2d` bounds were validated against `intpro_bounds` above.
                    let (row, col) = unsafe {
                        if hb.is_null() || vb.is_null() || sh.is_null() || sv.is_null() {
                            aom_free(hb.cast());
                            aom_free(vb.cast());
                            aom_free(sh.cast());
                            aom_free(sv.cast());
                            assert!(!self.err.is_null(), "IntProRun OOM with null err");
                            aom_internal_error(
                                self.err,
                                AOM_CODEC_MEM_ERROR,
                                c"Failed to allocate hbuf, vbuf, src_hbuf, or src_vbuf".as_ptr(),
                            );
                        }
                        let (sb, ss, pb, rs) = (
                            (*self.src_2d).buf,
                            (*self.src_2d).stride,
                            (*self.ref_2d).buf,
                            (*self.ref_2d).stride,
                        );
                        assert!(!sb.is_null() && !pb.is_null(), "null int_pro buf");
                        aom_int_pro_row_c(hb, pb.offset(-(left as isize)), rs, w_ref, bh, row_norm);
                        aom_int_pro_col_c(
                            vb,
                            pb.offset(-((top * rs) as isize)),
                            rs,
                            bw,
                            h_ref,
                            col_norm,
                        );
                        aom_int_pro_row_c(sh, sb, ss, bw, bh, row_norm);
                        aom_int_pro_col_c(sv, sb, ss, bw, bh, col_norm);
                        let col = av1_vector_match(
                            hb,
                            sh,
                            bwl,
                            left,
                            right,
                            i32::from(is_screen),
                            &raw mut sc,
                        ) as i16;
                        let row = av1_vector_match(
                            vb,
                            sv,
                            bhl,
                            top,
                            bottom,
                            i32::from(is_screen),
                            &raw mut sr,
                        ) as i16;
                        aom_free(hb.cast());
                        aom_free(vb.cast());
                        aom_free(sh.cast());
                        aom_free(sv.cast());
                        (row, col)
                    };
                    core::McompOut::IntPro(FULLPEL_MV { row, col }, sc, sr)
                }
                core::McompOp::IntProSad4(mv) => {
                    let [ml, mr, mt, mb] = self.intpro_bounds;
                    assert!(
                        self.mode == HostMode::IntPro
                            && !self.src_2d.is_null()
                            && !self.ref_2d.is_null()
                            && !self.vfp.is_null()
                            && i32::from(mv.col) - 1 >= -ml
                            && i32::from(mv.col) + 1 <= mr
                            && i32::from(mv.row) - 1 >= -mt
                            && i32::from(mv.row) + 1 <= mb,
                        "IntProSad4 mode or MV OOB"
                    );
                    let mut out = [0u32; 4];
                    // SAFETY: `IntPro` mode and 1-pel neighbor bounds verified above.
                    unsafe {
                        assert!(
                            !(*self.src_2d).buf.is_null() && !(*self.ref_2d).buf.is_null(),
                            "null IntProSad4 buf"
                        );
                        let (rb, rs) =
                            (get_buf_from_fullmv(self.ref_2d, &mv), (*self.ref_2d).stride);
                        let pos = [
                            rb.offset(-(rs as isize)),
                            rb.offset(-1),
                            rb.offset(1),
                            rb.offset(rs as isize),
                        ];
                        (*self.vfp).sdx4df.expect("non-null")(
                            (*self.src_2d).buf,
                            (*self.src_2d).stride,
                            pos.as_ptr(),
                            rs,
                            out.as_mut_ptr(),
                        );
                    }
                    core::McompOut::Batch(out)
                }
                core::McompOp::WarpBuildCost | core::McompOp::WarpProject { .. } => {
                    assert!(
                        self.mode == HostMode::Warp
                            && !self.cm.is_null()
                            && !self.xd.is_null()
                            && !self.vfp.is_null()
                            && !self.src_2d.is_null(),
                        "Warp op requires Warp host"
                    );
                    if let core::McompOp::WarpProject {
                        pts,
                        pts_r,
                        total_samples,
                        bsize,
                        ..
                    } = &op
                    {
                        assert!(
                            (*bsize as usize) < BLOCK_SIZES_ALL as usize
                                && *total_samples >= 0
                                && *total_samples <= LEAST_SQUARES_SAMPLES_MAX
                                && pts.len() >= (*total_samples as usize) * 2
                                && pts_r.len() >= (*total_samples as usize) * 2,
                            "warp bsize/total_samples/pts OOB"
                        );
                    }
                    // SAFETY: `Warp` host mode, non-null pointers, `bsize`, and `pts`/`pts_r` verified above.
                    unsafe {
                        match op {
                            core::McompOp::WarpBuildCost => {
                                let mut sse = 0u32;
                                av1_enc_build_inter_predictor(
                                    self.cm,
                                    self.xd,
                                    (*self.xd).mi_row,
                                    (*self.xd).mi_col,
                                    ptr::null(),
                                    self.hash_bsize,
                                    AOM_PLANE_Y,
                                    AOM_PLANE_Y,
                                );
                                core::McompOut::U32((*self.vfp).vf.expect("non-null")(
                                    (*self.xd).plane[0].dst.buf,
                                    (*self.xd).plane[0].dst.stride,
                                    (*self.src_2d).buf,
                                    (*self.src_2d).stride,
                                    &raw mut sse,
                                ))
                            }
                            core::McompOp::WarpProject {
                                mut mv,
                                pts,
                                pts_r,
                                total_samples,
                                bsize,
                            } => {
                                assert!(
                                    !(*self.xd).mi.is_null() && !(*(*self.xd).mi).is_null(),
                                    "null warp mbmi"
                                );
                                let mbmi = *(*self.xd).mi;
                                if total_samples > 1 {
                                    (*mbmi).num_proj_ref = av1_selectSamples(
                                        &raw mut mv,
                                        pts.as_mut_ptr(),
                                        pts_r.as_mut_ptr(),
                                        total_samples,
                                        bsize,
                                    );
                                }
                                let np = usize::from((*mbmi).num_proj_ref);
                                assert!(
                                    np * 2 <= pts.len() && np * 2 <= pts_r.len(),
                                    "warp num_proj_ref OOB"
                                );
                                if av1_find_projection(
                                    i32::from((*mbmi).num_proj_ref),
                                    pts.as_mut_ptr(),
                                    pts_r.as_mut_ptr(),
                                    bsize,
                                    i32::from(mv.row),
                                    i32::from(mv.col),
                                    &raw mut (*mbmi).wm_params,
                                    (*self.xd).mi_row,
                                    (*self.xd).mi_col,
                                ) == 0
                                {
                                    let mut sse = 0u32;
                                    av1_enc_build_inter_predictor(
                                        self.cm,
                                        self.xd,
                                        (*self.xd).mi_row,
                                        (*self.xd).mi_col,
                                        ptr::null(),
                                        bsize,
                                        AOM_PLANE_Y,
                                        AOM_PLANE_Y,
                                    );
                                    let var = (*self.vfp).vf.expect("non-null")(
                                        (*self.xd).plane[0].dst.buf,
                                        (*self.xd).plane[0].dst.stride,
                                        (*self.src_2d).buf,
                                        (*self.src_2d).stride,
                                        &raw mut sse,
                                    );
                                    core::McompOut::WarpProj(Some((
                                        var,
                                        (*mbmi).wm_params,
                                        i32::from((*mbmi).num_proj_ref),
                                    )))
                                } else {
                                    core::McompOut::WarpProj(None)
                                }
                            }
                            _ => unreachable!(),
                        }
                    }
                }
            }
        }
    }
}

// SAFETY: caller guarantees `ms_buffers` is valid for writes.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_set_ms_compound_refs(
    ms_buffers: *mut MSBuffers,
    second_pred: *const u8,
    mask: *const u8,
    mask_stride: i32,
    invert_mask: i32,
) {
    (*ms_buffers).second_pred = second_pred;
    (*ms_buffers).mask = mask;
    (*ms_buffers).mask_stride = mask_stride;
    (*ms_buffers).inv_mask = invert_mask;
}

// SAFETY: caller guarantees `mv_limits` points to an initialized `FullMvLimits`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_is_fullmv_in_range(
    mv_limits: *const FullMvLimits,
    mv: FULLPEL_MV,
) -> i32 {
    i32::from(core::is_fullmv_in_range(&*mv_limits, mv))
}

// SAFETY: caller guarantees `subpel_limits` is valid for writes and `mv_limits` and `ref_mv` are initialized.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_set_subpel_mv_search_range(
    subpel_limits: *mut SubpelMvLimits,
    mv_limits: *const FullMvLimits,
    ref_mv: *const MV,
) {
    *subpel_limits = core::set_subpel_mv_search_range(&*mv_limits, *ref_mv);
}

// SAFETY: caller guarantees `mv_limits` points to an initialized `SubpelMvLimits`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_is_subpelmv_in_range(
    mv_limits: *const SubpelMvLimits,
    mv: MV,
) -> i32 {
    i32::from(core::is_subpelmv_in_range(&*mv_limits, mv))
}

// SAFETY: caller guarantees `buf` and `mv` are valid and the computed offset stays within `(*buf).buf`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_buf_from_fullmv(
    buf: *const buf_2d,
    mv: *const FULLPEL_MV,
) -> *const u8 {
    (*buf)
        .buf
        .offset(core::offset_from_fullmv(*mv, (*buf).stride) as isize)
}

// SAFETY: caller guarantees `obmc_buffer` is valid for writes.
pub unsafe extern "C-unwind" fn av1_init_obmc_buffer(obmc_buffer: *mut OBMCBuffer) {
    (*obmc_buffer).wsrc = ::core::ptr::null_mut();
    (*obmc_buffer).mask = ::core::ptr::null_mut();
    (*obmc_buffer).above_pred = ::core::ptr::null_mut();
    (*obmc_buffer).left_pred = ::core::ptr::null_mut();
}

// SAFETY: caller guarantees `ms_params` is valid for writes and `cpi`, `x`, `ref_mv`, `search_sites` are initialized.
// Reads `cpi` strictly via disjoint raw leaf projections so concurrent workers never create whole-struct `&*cpi`.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_make_default_fullpel_ms_params(
    ms_params: *mut FULLPEL_MOTION_SEARCH_PARAMS,
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    ref_mv: *const MV,
    start_mv: FULLPEL_MV,
    search_sites: *const search_site_config,
    search_method: SEARCH_METHODS,
    fine_search_interval: i32,
) {
    let (ppi, mv_sf) = ((*cpi).ppi, &raw const (*cpi).sf.mv_sf);
    let vfp = &raw const (*ppi).fn_ptr[bsize as usize];
    let (r0, s0, mvc) = (
        &raw const (*x).e_mbd.plane[0].pre[0],
        &raw const (*x).plane[0].src,
        (*x).mv_costs,
    );
    let mvc_ptrs = (!mvc.is_null()).then(|| {
        (
            (&raw const (*mvc).nmv_joint_cost).cast(),
            [
                (*(*mvc).mv_cost_stack.add(0)).cast_const(),
                (*(*mvc).mv_cost_stack.add(1)).cast_const(),
            ],
        )
    });
    let snap = core::FullpelCpiSnap {
        exhaustive_searches_thresh: (*mv_sf).exhaustive_searches_thresh,
        prune_mesh_search: (*mv_sf).prune_mesh_search,
        obmc_full_pixel_search_level: (*mv_sf).obmc_full_pixel_search_level,
        use_downsampled_sad: (*mv_sf).use_downsampled_sad,
        sharpness: (*cpi).oxcf.algo_cfg.sharpness,
        width: (*cpi).common.width,
        height: (*cpi).common.height,
        is_kf: u32::from((*ppi).gf_group.update_type[(*cpi).gf_frame_index as usize]) == KF_UPDATE,
    };
    let h = raw_host::RawMcompHost::for_misc(raw_host::MiscInit::DsSad(
        s0,
        r0,
        vfp,
        bsize,
        (*x).mv_limits,
    ));
    core::make_default_fullpel_ms_params_core(
        &h,
        &mut *ms_params,
        &snap,
        &*x,
        &*vfp,
        vfp,
        r0,
        s0,
        search_sites.add(core::search_site_slot(search_method)),
        [
            (&raw const (*mv_sf).mesh_patterns).cast(),
            (&raw const (*mv_sf).intrabc_mesh_patterns).cast(),
        ],
        *ref_mv,
        ref_mv,
        mvc_ptrs,
        bsize,
        start_mv,
        search_method,
        fine_search_interval,
    );
}

// SAFETY: caller guarantees `ms_params` is valid for writes and `dv_costs` is initialized.
pub unsafe extern "C-unwind" fn av1_set_ms_to_intra_mode(
    ms_params: *mut FULLPEL_MOTION_SEARCH_PARAMS,
    dv_costs: *const IntraBCMVCosts,
) {
    (*ms_params).is_intra_mode = 1;
    (*ms_params).mv_cost_params.mvjcost = (&raw const (*dv_costs).joint_mv).cast();
    (*ms_params).mv_cost_params.mvcost = [(*dv_costs).dv_costs[0], (*dv_costs).dv_costs[1]];
}

// SAFETY: caller guarantees `ms_params` is valid for writes and `cpi`, `x`, `ref_mv` are initialized.
// Reads `cpi` strictly via disjoint raw leaf projections so concurrent workers never create whole-struct `&*cpi`.
pub unsafe extern "C-unwind" fn av1_make_default_subpel_ms_params(
    ms_params: *mut SUBPEL_MOTION_SEARCH_PARAMS,
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    ref_mv: *const MV,
    cost_list: *const i32,
) {
    let mvc = (*x).mv_costs;
    let mvc_ptrs = (!mvc.is_null()).then(|| {
        (
            (&raw const (*mvc).nmv_joint_cost).cast(),
            [
                (*(*mvc).mv_cost_stack.add(0)).cast_const(),
                (*(*mvc).mv_cost_stack.add(1)).cast_const(),
            ],
        )
    });
    let snap = core::SubpelCpiSnap {
        allow_high_precision_mv: (*cpi).common.features.allow_high_precision_mv,
        subpel_force_stop: (*cpi).sf.mv_sf.subpel_force_stop,
        subpel_iters_per_step: (*cpi).sf.mv_sf.subpel_iters_per_step,
        subpel_search_method: (*cpi).sf.mv_sf.subpel_search_method,
        use_fullpel_costlist: (*cpi).sf.mv_sf.use_fullpel_costlist,
        use_accurate_subpel_search: (*cpi).sf.mv_sf.use_accurate_subpel_search,
        sharpness: (*cpi).oxcf.algo_cfg.sharpness,
        width: (*cpi).common.width,
        height: (*cpi).common.height,
    };
    core::make_default_subpel_ms_params_core(
        &mut *ms_params,
        &snap,
        &*x,
        &raw const (*(*cpi).ppi).fn_ptr[bsize as usize],
        &raw const (*x).e_mbd.plane[0].pre[0],
        &raw const (*x).plane[0].src,
        *ref_mv,
        ref_mv,
        cost_list,
        mvc_ptrs,
        bsize,
    );
}

// SAFETY: caller guarantees `mv_limits` is valid for reads/writes and `mv` is initialized.
pub unsafe extern "C-unwind" fn av1_set_mv_search_range(
    mv_limits: *mut FullMvLimits,
    mv: *const MV,
) {
    core::set_mv_search_range(&mut *mv_limits, *mv);
}

pub extern "C-unwind" fn av1_init_search_range(size: i32) -> i32 {
    core::init_search_range(size)
}

// SAFETY: caller guarantees `mv`, `ref_mv`, `mvjcost`, and `mvcost[0..2]` are valid.
pub unsafe extern "C-unwind" fn av1_mv_bit_cost(
    mv: *const MV,
    ref_mv: *const MV,
    mvjcost: *const i32,
    mvcost: *const *mut i32,
    weight: i32,
) -> i32 {
    let d = MV {
        row: (i32::from((*mv).row) - i32::from((*ref_mv).row)) as i16,
        col: (i32::from((*mv).col) - i32::from((*ref_mv).col)) as i16,
    };
    ((*mvjcost.add(mv_joint(d) as usize)
        + *(*mvcost.add(0)).offset(d.row as isize)
        + *(*mvcost.add(1)).offset(d.col as isize))
        * weight
        + 64)
        >> 7
}

// SAFETY: caller guarantees `cfg` is valid for writes (it may be uninitialized).
unsafe extern "C-unwind" fn init_dsmotion_compensation(
    cfg: *mut search_site_config,
    stride: i32,
    level: i32,
) {
    cfg.write(core::build_dsmotion_compensation(stride, level));
}
// SAFETY: caller guarantees `cfg` is valid for writes (it may be uninitialized).
pub unsafe extern "C-unwind" fn av1_init_motion_fpf(cfg: *mut search_site_config, stride: i32) {
    cfg.write(core::build_motion_fpf(stride));
}
// SAFETY: caller guarantees `cfg` is valid for writes (it may be uninitialized).
unsafe extern "C-unwind" fn init_motion_compensation_nstep(
    cfg: *mut search_site_config,
    stride: i32,
    level: i32,
) {
    cfg.write(core::build_motion_compensation_nstep(stride, level));
}
// SAFETY: caller guarantees `cfg` is valid for writes (it may be uninitialized).
unsafe extern "C-unwind" fn init_motion_compensation_bigdia(
    cfg: *mut search_site_config,
    stride: i32,
    _level: i32,
) {
    cfg.write(core::build_motion_compensation_bigdia(stride));
}
// SAFETY: caller guarantees `cfg` is valid for writes (it may be uninitialized).
unsafe extern "C-unwind" fn init_motion_compensation_hex(
    cfg: *mut search_site_config,
    stride: i32,
    _level: i32,
) {
    cfg.write(core::build_motion_compensation_hex(stride));
}

// SAFETY: caller guarantees `ms_params` is valid and `best_mv` is valid for writes.
pub unsafe extern "C-unwind" fn av1_refining_search_8p_c(
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    start_mv: FULLPEL_MV,
    best_mv: *mut FULLPEL_MV,
) -> i32 {
    let h = raw_host::RawMcompHost::for_fullpel(ms_params);
    core::refining_search_8p_driver(
        &h,
        start_mv,
        &*ms_params,
        *(*ms_params).mv_cost_params.ref_mv,
        &mut *best_mv,
    )
}

// SAFETY: caller guarantees `ms_params`, `best_mv`, `best_mv_stats`, and optional `cost_list`/`second_best_mv` are valid.
pub unsafe extern "C-unwind" fn av1_full_pixel_search(
    start_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    step_param: i32,
    cost_list: *mut i32,
    best_mv: *mut FULLPEL_MV,
    best_mv_stats: *mut FULLPEL_MV_STATS,
    second_best_mv: *mut FULLPEL_MV,
) -> i32 {
    let mut cur = *ms_params;
    let mut cur_ptr = ms_params;
    loop {
        let vfp = (*cur_ptr).vfp;
        let h = raw_host::RawMcompHost::for_fullpel(cur_ptr);
        let pats = ::core::slice::from_raw_parts(
            (*cur_ptr).mesh_patterns[(*cur_ptr).is_intra_mode as usize],
            MAX_MESH_STEP as usize,
        );
        match core::full_pixel_search_driver(
            &h,
            start_mv,
            &*cur_ptr,
            &*(*cur_ptr).search_sites,
            (*(*cur_ptr).ms_buffers.ref_0).stride,
            *(*cur_ptr).mv_cost_params.ref_mv,
            (*cur_ptr).sdf != (*vfp).sdf,
            pats,
            step_param,
            (!cost_list.is_null()).then(|| &mut *cost_list.cast::<[i32; 5]>()),
            &mut *best_mv,
            &mut *best_mv_stats,
            (!second_best_mv.is_null()).then(|| &mut *second_best_mv),
        ) {
            Ok(v) => return v,
            Err(()) => {
                cur.sdf = (*vfp).sdf;
                cur.sdx4df = (*vfp).sdx4df;
                cur.sdx3df = (*vfp).sdx3df;
                cur_ptr = &raw const cur;
            }
        }
    }
}

// SAFETY: caller guarantees `cpi`, `xd`, `ms_params`, `intrabc_hash_info`, and `best_mv` are valid.
pub unsafe extern "C-unwind" fn av1_intrabc_hash_search(
    cpi: *const AV1_COMP,
    xd: *const MACROBLOCKD,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    intrabc_hash_info: *mut IntraBCHashInfo,
    best_mv: *mut FULLPEL_MV,
) -> i32 {
    let (bw, bh) = core::block_dims((*ms_params).bsize);
    if av1_use_hash_me(cpi) == 0 || bw != bh {
        return i32::MAX;
    }
    let (mut h1, mut h2, src, rfh) = (
        0u32,
        0u32,
        (*ms_params).ms_buffers.src,
        &raw mut (*intrabc_hash_info).intrabc_hash_table,
    );
    av1_get_block_hash_value(
        intrabc_hash_info,
        (*src).buf,
        (*src).stride,
        bw,
        &raw mut h1,
        &raw mut h2,
        is_cur_buf_hbd(xd),
    );
    let count = av1_hash_table_count(rfh, h1) as i32;
    if count <= 1 {
        return i32::MAX;
    }
    let mut it = av1_hash_get_first_iterator(rfh, h1);
    let h = raw_host::RawMcompHost::for_misc(raw_host::MiscInit::Hash(
        ms_params,
        &raw const (*ms_params).mv_cost_params,
        xd.cast_mut(),
        &raw const (*cpi).common,
        &raw mut it,
        (*ms_params).bsize,
        (*(*cpi).common.seq_params).mib_size_log2,
        count as usize,
    ));
    core::intrabc_hash_driver(
        &h,
        &*ms_params,
        *(*ms_params).mv_cost_params.ref_mv,
        (*xd).mi_row,
        (*xd).mi_col,
        count,
        h2,
        (*cpi).sf.mv_sf.prune_intrabc_candidate_block_hash_search != 0,
        &mut *best_mv,
    )
}

// SAFETY: caller guarantees `ref_0`, `src`, and `sad` are valid for the search bounds and `bwl`.
pub unsafe extern "C-unwind" fn av1_vector_match(
    ref_0: *const i16,
    src: *const i16,
    bwl: i32,
    search_size_top: i32,
    search_size_bottom: i32,
    full_search: i32,
    sad: *mut i32,
) -> i32 {
    let (off, best_sad) = core::vector_match_core(
        search_size_top,
        search_size_bottom,
        full_search != 0,
        |pos| aom_vector_var_c(ref_0.offset(pos as isize), src, bwl),
    );
    *sad = best_sad;
    off
}

// SAFETY: caller guarantees `cpi`, `x`, `ref_mv`, and `y_sad_zero` are valid for `bsize`.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_int_pro_motion_estimation(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    ref_mv: *const MV,
    y_sad_zero: *mut u32,
    me_search_size_col: i32,
    me_search_size_row: i32,
    is_var_part: i32,
    use_larger_search: i32,
) -> u32 {
    let (cm, xd) = (&raw const (*cpi).common, &raw mut (*x).e_mbd);
    let mi = *(*xd).mi;
    let scaled_ref = av1_get_scaled_ref_frame(cpi, i32::from((*mi).ref_frame[0]));
    let backup = [
        (*xd).plane[0].pre[0],
        (*xd).plane[1].pre[0],
        (*xd).plane[2].pre[0],
    ];
    if !scaled_ref.is_null() {
        av1_setup_pre_planes(
            xd,
            0,
            scaled_ref,
            mi_row,
            mi_col,
            ::core::ptr::null(),
            MAX_MB_PLANE,
        );
    }
    let (ip_bw, ip_bh) = core::block_dims(bsize);
    let ip_border = (*cpi).oxcf.border_in_pixels;
    let ip_bounds = [
        ((mi_col << 2) + ip_border).max(0),
        ((*cm).width + ip_border - (mi_col << 2) - ip_bw).max(0),
        ((mi_row << 2) + ip_border).max(0),
        ((*cm).height + ip_border - (mi_row << 2) - ip_bh).max(0),
    ];
    let h = raw_host::RawMcompHost::for_misc(raw_host::MiscInit::IntPro(
        &raw const (*x).plane[0].src,
        &raw const (*xd).plane[0].pre[0],
        &raw const (*(*cpi).ppi).fn_ptr[bsize as usize],
        bsize,
        (*xd).error_info,
        ip_bounds,
    ));
    let sad = core::int_pro_driver(
        &h,
        bsize,
        mi_row,
        mi_col,
        (*cm).width,
        (*cm).height,
        (*cpi).oxcf.border_in_pixels,
        (*(*cm).seq_params).sb_size,
        (*cpi).oxcf.tune_cfg.content == AOM_CONTENT_SCREEN,
        (*x).mv_limits,
        *ref_mv,
        me_search_size_col,
        me_search_size_row,
        is_var_part != 0,
        use_larger_search != 0,
        (*xd).bd,
        &mut (*mi).mv[0],
        &mut *y_sad_zero,
    );
    if !scaled_ref.is_null() {
        for i in 0..3 {
            (*xd).plane[i].pre[0] = backup[i];
        }
    }
    sad
}

// SAFETY: caller guarantees `ms_params` has valid OBMC variance/SAD pointers and buffers, and `best_mv` is writable.
pub unsafe extern "C-unwind" fn av1_obmc_full_pixel_search(
    start_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    step_param: i32,
    best_mv: *mut FULLPEL_MV,
) -> i32 {
    let h = raw_host::RawMcompHost::for_fullpel(ms_params);
    core::obmc_full_pixel_driver(
        &h,
        start_mv,
        &*ms_params,
        &*(*ms_params).search_sites,
        *(*ms_params).mv_cost_params.ref_mv,
        step_param,
        &mut *best_mv,
    )
}

// SAFETY: caller guarantees `xd`, `cm`, `ms_params`, `bestmv`, `distortion`, `sse1`, and optional stats/list are valid.
pub unsafe extern "C-unwind" fn av1_find_best_sub_pixel_tree_pruned_more(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    ms_params: *const SUBPEL_MOTION_SEARCH_PARAMS,
    start_mv: MV,
    start_mv_stats: *const FULLPEL_MV_STATS,
    bestmv: *mut MV,
    distortion: *mut i32,
    sse1: *mut u32,
    last_mv_search_list: *mut int_mv,
) -> i32 {
    raw_host::RawMcompHost::run_subpel(
        xd,
        cm,
        ms_params,
        start_mv,
        start_mv_stats,
        bestmv,
        distortion,
        sse1,
        last_mv_search_list,
        2,
    )
}

// SAFETY: caller guarantees `xd`, `cm`, `ms_params`, `bestmv`, `distortion`, `sse1`, and optional stats/list are valid.
pub unsafe extern "C-unwind" fn av1_find_best_sub_pixel_tree_pruned(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    ms_params: *const SUBPEL_MOTION_SEARCH_PARAMS,
    start_mv: MV,
    start_mv_stats: *const FULLPEL_MV_STATS,
    bestmv: *mut MV,
    distortion: *mut i32,
    sse1: *mut u32,
    last_mv_search_list: *mut int_mv,
) -> i32 {
    raw_host::RawMcompHost::run_subpel(
        xd,
        cm,
        ms_params,
        start_mv,
        start_mv_stats,
        bestmv,
        distortion,
        sse1,
        last_mv_search_list,
        1,
    )
}

// SAFETY: caller guarantees `xd`, `cm`, `ms_params`, `bestmv`, `distortion`, `sse1`, and optional stats/list are valid.
pub unsafe extern "C-unwind" fn av1_find_best_sub_pixel_tree(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    ms_params: *const SUBPEL_MOTION_SEARCH_PARAMS,
    start_mv: MV,
    start_mv_stats: *const FULLPEL_MV_STATS,
    bestmv: *mut MV,
    distortion: *mut i32,
    sse1: *mut u32,
    last_mv_search_list: *mut int_mv,
) -> i32 {
    raw_host::RawMcompHost::run_subpel(
        xd,
        cm,
        ms_params,
        start_mv,
        start_mv_stats,
        bestmv,
        distortion,
        sse1,
        last_mv_search_list,
        0,
    )
}

// SAFETY: caller guarantees `ms_params`, `bestmv`, `distortion`, and `sse1` are valid.
pub unsafe extern "C-unwind" fn av1_return_max_sub_pixel_mv(
    _xd: *mut MACROBLOCKD,
    _cm: *const AV1_COMMON,
    ms_params: *const SUBPEL_MOTION_SEARCH_PARAMS,
    _start_mv: MV,
    _start_mv_stats: *const FULLPEL_MV_STATS,
    bestmv: *mut MV,
    distortion: *mut i32,
    sse1: *mut u32,
    _last_mv_search_list: *mut int_mv,
) -> i32 {
    *bestmv = MV {
        row: (*ms_params).mv_limits.row_max as i16,
        col: (*ms_params).mv_limits.col_max as i16,
    };
    lower_mv_precision(bestmv, (*ms_params).allow_hp, 0);
    *distortion = 0;
    *sse1 = 0;
    0
}

// SAFETY: caller guarantees `ms_params`, `bestmv`, `distortion`, and `sse1` are valid.
pub unsafe extern "C-unwind" fn av1_return_min_sub_pixel_mv(
    _xd: *mut MACROBLOCKD,
    _cm: *const AV1_COMMON,
    ms_params: *const SUBPEL_MOTION_SEARCH_PARAMS,
    _start_mv: MV,
    _start_mv_stats: *const FULLPEL_MV_STATS,
    bestmv: *mut MV,
    distortion: *mut i32,
    sse1: *mut u32,
    _last_mv_search_list: *mut int_mv,
) -> i32 {
    *bestmv = MV {
        row: (*ms_params).mv_limits.row_min as i16,
        col: (*ms_params).mv_limits.col_min as i16,
    };
    lower_mv_precision(bestmv, (*ms_params).allow_hp, 0);
    *distortion = 0;
    *sse1 = 0;
    0
}

// SAFETY: caller guarantees `xd`, `cm`, `ms_params`, `pts0`, and `pts_inref0` (`total_samples * 2 <= 16`) are valid.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_refine_warped_mv(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    ms_params: *const SUBPEL_MOTION_SEARCH_PARAMS,
    bsize: BLOCK_SIZE,
    pts0: *const i32,
    pts_inref0: *const i32,
    total_samples: i32,
    search_method: WARP_SEARCH_METHOD,
    num_iterations: i32,
) -> u32 {
    let (mbmi, len) = (*(*xd).mi, (total_samples * 2) as usize);
    let h = raw_host::RawMcompHost::for_misc(raw_host::MiscInit::Warp(
        &raw const (*ms_params).mv_cost_params,
        xd,
        cm,
        (*ms_params).var_params.ms_buffers.src,
        (*ms_params).var_params.vfp,
        bsize,
    ));
    let (bestmse, bmv, wm, nref) = core::refine_warped_mv_driver(
        &h,
        (*mbmi).mv[0].as_mv,
        (*mbmi).wm_params,
        i32::from((*mbmi).num_proj_ref),
        &*ms_params,
        *(*ms_params).mv_cost_params.ref_mv,
        bsize,
        ::core::slice::from_raw_parts(pts0, len),
        ::core::slice::from_raw_parts(pts_inref0, len),
        total_samples,
        search_method,
        num_iterations,
    );
    (*mbmi).mv[0].as_mv = bmv;
    (*mbmi).wm_params = wm;
    (*mbmi).num_proj_ref = nref as u8;
    bestmse
}

// SAFETY: caller guarantees `xd`, `cm`, `ms_params`, `bestmv`, `distortion`, and `sse1` are valid for OBMC subpel search.
pub unsafe extern "C-unwind" fn av1_find_best_obmc_sub_pixel_tree_up(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    ms_params: *const SUBPEL_MOTION_SEARCH_PARAMS,
    start_mv: MV,
    _start_mv_stats: *const FULLPEL_MV_STATS,
    bestmv: *mut MV,
    distortion: *mut i32,
    sse1: *mut u32,
    _last_mv_search_list: *mut int_mv,
) -> i32 {
    raw_host::RawMcompHost::run_subpel(
        xd,
        cm,
        ms_params,
        start_mv,
        ::core::ptr::null(),
        bestmv,
        distortion,
        sse1,
        ::core::ptr::null_mut(),
        3,
    )
}

// SAFETY: caller guarantees `mv_cost_params`, `vfp`, `src`, and `pre` are valid.
pub unsafe extern "C-unwind" fn av1_get_mvpred_sse(
    mv_cost_params: *const MV_COST_PARAMS,
    best_mv: FULLPEL_MV,
    vfp: *const aom_variance_fn_ptr_t,
    src: *const buf_2d,
    pre: *const buf_2d,
) -> i32 {
    let h = raw_host::RawMcompHost::for_misc(raw_host::MiscInit::MvPred(
        mv_cost_params,
        src,
        pre,
        vfp,
        best_mv,
    ));
    core::get_mvpred_sse_driver(&h, &*mv_cost_params, *(*mv_cost_params).ref_mv, best_mv)
}

// SAFETY: caller guarantees `ss_cfg_buf` points to `NUM_DISTINCT_SEARCH_METHODS` writable entries.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_refresh_search_site_config(
    ss_cfg_buf: *mut search_site_config,
    mut search_method: SEARCH_METHODS,
    ref_stride: i32,
) {
    let level = i32::from(
        u32::from(search_method) == NSTEP_8PT || u32::from(search_method) == CLAMPED_DIAMOND,
    );
    search_method = search_method_lookup[search_method as usize];
    av1_init_motion_compensation[search_method as usize].expect("non-null")(
        ss_cfg_buf.add(search_method as usize),
        ref_stride,
        level,
    );
}

// SAFETY: caller guarantees `mi_params` is initialized and `mv_limits` is valid for writes.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_set_mv_col_limits(
    mi_params: *const CommonModeInfoParams,
    mv_limits: *mut FullMvLimits,
    mi_col: i32,
    mi_width: i32,
    border: i32,
) {
    let (cmin, cmax) = core::set_mv_col_limits((*mi_params).mi_cols, mi_col, mi_width, border);
    (*mv_limits).col_min = cmin;
    (*mv_limits).col_max = cmax;
}

// SAFETY: caller guarantees `mi_params` is initialized and `mv_limits` is valid for writes.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_set_mv_limits(
    mi_params: *const CommonModeInfoParams,
    mv_limits: *mut FullMvLimits,
    mi_row: i32,
    mi_col: i32,
    mi_height: i32,
    mi_width: i32,
    border: i32,
) {
    av1_set_mv_row_limits(mi_params, mv_limits, mi_row, mi_height, border);
    av1_set_mv_col_limits(mi_params, mv_limits, mi_col, mi_width, border);
}

// SAFETY: caller guarantees `mi_params` is initialized and `mv_limits` is valid for writes.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_set_mv_row_limits(
    mi_params: *const CommonModeInfoParams,
    mv_limits: *mut FullMvLimits,
    mi_row: i32,
    mi_height: i32,
    border: i32,
) {
    let (rmin, rmax) = core::set_mv_row_limits((*mi_params).mi_rows, mi_row, mi_height, border);
    (*mv_limits).row_min = rmin;
    (*mv_limits).row_max = rmax;
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn search_site_builders_handle_uninit_dst_and_set_offsets() {
        let stride = 128;
        let mut cfg = MaybeUninit::<search_site_config>::uninit();
        unsafe {
            av1_init_motion_fpf(cfg.as_mut_ptr(), stride);
        }
        let fpf = unsafe { cfg.assume_init() };
        assert_eq!(fpf.stride, stride);
        assert_eq!(fpf.num_search_steps, MAX_MVSEARCH_STEPS);
        assert_eq!(fpf.radius[0], 1);
        assert_eq!(fpf.searches_per_step[0], 8);
        assert_eq!(fpf.searches_per_step[1], 12);
        assert_eq!(fpf.site[0][1].offset, -stride);

        let bigdia = core::build_motion_compensation_bigdia(stride);
        assert_eq!(bigdia.searches_per_step[0], 4);
        assert_eq!(bigdia.searches_per_step[1], 8);
        assert_eq!(bigdia.site[1][1].mv.col, -2);
        assert_eq!(bigdia.site[10][3].mv.row, 1024);

        let hex = core::build_motion_compensation_hex(stride);
        assert_eq!(hex.searches_per_step[0], 8);
        assert_eq!(hex.searches_per_step[1], 6);
        assert_eq!(hex.site[1][0].mv.row, -1);
        assert_eq!(hex.site[1][0].mv.col, -2);
        assert_eq!(hex.site[10][2].mv.row, 1024);

        let nstep = core::build_motion_compensation_nstep(stride, 0);
        assert_eq!(nstep.num_search_steps, 15);
        assert_eq!(nstep.radius[0], 1);
        let nstep8 = core::build_motion_compensation_nstep(stride, 1);
        assert_eq!(nstep8.num_search_steps, 16);
    }

    #[test]
    fn mv_range_and_subpel_limits_clamp_correctly() {
        let mut limits = FullMvLimits {
            col_min: -5000,
            col_max: 5000,
            row_min: -5000,
            row_max: 5000,
        };
        let ref_mv = MV { row: 16, col: -24 };
        core::set_mv_search_range(&mut limits, ref_mv);
        // (-24 + 7) >> 3 == -3, and (-24 >> 3) == -3.
        assert_eq!(limits.col_min, -3 - MAX_FULL_PEL_VAL);
        assert_eq!(limits.col_max, -3 + MAX_FULL_PEL_VAL);

        let sub = core::set_subpel_mv_search_range(&limits, ref_mv);
        assert!(core::is_subpelmv_in_range(&sub, ref_mv));
        assert_eq!(av1_init_search_range(16), 6);
    }

    #[test]
    fn pattern_diamond_and_refining_8p_find_quadratic_minimum() {
        let stride = 64;
        let limits = FullMvLimits {
            col_min: -16,
            col_max: 16,
            row_min: -16,
            row_max: 16,
        };
        let target = FULLPEL_MV { row: 3, col: -2 };
        let cost_fn = |mv: FULLPEL_MV| -> u32 {
            let dr = i32::from(mv.row) - i32::from(target.row);
            let dc = i32::from(mv.col) - i32::from(target.col);
            (dr * dr + dc * dc) as u32 * 10
        };
        let (sad, best) =
            core::refining_search_8p_core(FULLPEL_MV { row: 0, col: 0 }, &limits, cost_fn, |_| 0);
        assert_eq!(sad, 0);
        assert_eq!((best.row, best.col), (target.row, target.col));

        let ds_cfg = core::build_dsmotion_compensation(stride, 0);
        let (_, dia_best, _, _) = core::diamond_search_sad_core(
            FULLPEL_MV { row: 0, col: 0 },
            cost_fn(FULLPEL_MV { row: 0, col: 0 }),
            &ds_cfg,
            &limits,
            6,
            true,
            FULLPEL_MV { row: 0, col: 0 },
            |off| {
                let r = (off as i32 + 16 * stride + 16) / stride - 16;
                let c = (off as i32 + 16 * stride + 16) % stride - 16;
                cost_fn(FULLPEL_MV {
                    row: r as i16,
                    col: c as i16,
                })
            },
            |_| [0; 4],
            |_| 0,
        );
        assert_eq!((dia_best.row, dia_best.col), (target.row, target.col));
    }

    #[test]
    fn vector_match_and_subpel_surface_helpers() {
        let mut sad = 0;
        let ref_vec: Vec<i16> = (0..40).map(|i| ((i - 14) * (i - 14)) as i16).collect();
        let src_vec: Vec<i16> = ref_vec[10..18].to_vec();
        let off = unsafe {
            av1_vector_match(
                ref_vec.as_ptr(),
                src_vec.as_ptr(),
                1,
                8,
                24,
                1,
                &raw mut sad,
            )
        };
        assert_eq!(off, 2); // index 10 - search_size_top(8) == 2
        assert_eq!(sad, 0);

        let cl = [10, 20, 30, 20, 30];
        assert!(core::is_cost_list_wellbehaved(&cl));
        assert_eq!(core::get_cost_surf_min(&cl, 1), (0, 0));

        let diag = core::get_best_diag_step(4, 10, 20, 30, 15);
        assert_eq!((diag.row, diag.col), (4, -4));
    }

    #[test]
    fn raw_mcomp_host_bounds_and_concurrent_ms_params_are_sound() {
        use super::core::McompHost;

        struct SyncCpi(*const AV1_COMP);
        unsafe impl Send for SyncCpi {}
        unsafe impl Sync for SyncCpi {}

        let ppi =
            Box::into_raw(Box::new(MaybeUninit::<AV1_PRIMARY>::zeroed())).cast::<AV1_PRIMARY>();
        let cpi = Box::into_raw(Box::new(MaybeUninit::<AV1_COMP>::zeroed())).cast::<AV1_COMP>();
        // SAFETY: `ppi` and `cpi` are exclusively owned here for the test.
        unsafe {
            (*cpi).ppi = ppi;
            (*cpi).common.width = 128;
            (*cpi).common.height = 128;
            (*cpi).common.features.allow_high_precision_mv = true;
            (*cpi).sf.mv_sf.subpel_iters_per_step = 2;

            // Bounds-checked `CheckLastMv`: iter 0 succeeds, iter 3 panics.
            let mut last_list = [int_mv { as_int: 0 }; 3];
            let ms_sub = MaybeUninit::<SUBPEL_MOTION_SEARCH_PARAMS>::zeroed().assume_init();
            let h = raw_host::RawMcompHost::for_subpel(
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
                &raw const ms_sub,
                last_list.as_mut_ptr(),
                3,
                false,
            );
            let mv1 = MV { row: 4, col: -4 };
            assert!(matches!(
                h.mop(core::McompOp::CheckLastMv(0, mv1)),
                core::McompOut::Bool(false)
            ));
            assert!(matches!(
                h.mop(core::McompOp::CheckLastMv(0, mv1)),
                core::McompOut::Bool(true)
            ));
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                h.mop(core::McompOp::CheckLastMv(3, mv1));
            }))
            .is_err());

            // Mode & bounds probes on `RawMcompHost`:
            // 1. MvCostRaw on DsSad host panics.
            let ds_h = raw_host::RawMcompHost::for_misc(raw_host::MiscInit::DsSad(
                ::core::ptr::null(),
                ::core::ptr::null(),
                ::core::ptr::null(),
                BLOCK_16X16,
                FullMvLimits {
                    col_min: 0,
                    col_max: 0,
                    row_min: 0,
                    row_max: 0,
                },
            ));
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ds_h.mop(core::McompOp::MvCostRaw(MV { row: 0, col: 0 }));
            }))
            .is_err());

            // 2. FullpelSadOff, MvCostRaw (delta OOB), FullpelSadMv (MV OOB), SubpelErr (MV OOB).
            let mut ref_buf = [0u8; 64 * 64];
            let ref_p = ref_buf.as_mut_ptr();
            let r2d = buf_2d {
                buf: ref_p,
                buf0: ref_p,
                width: 16,
                height: 16,
                stride: 64,
            };
            let mut fp_params = MaybeUninit::<FULLPEL_MOTION_SEARCH_PARAMS>::zeroed().assume_init();
            fp_params.ms_buffers.ref_0 = &raw const r2d;
            fp_params.mv_limits = FullMvLimits {
                col_min: -4,
                col_max: 4,
                row_min: -4,
                row_max: 4,
            };
            let fp_h = raw_host::RawMcompHost::for_fullpel(&raw const fp_params);
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                fp_h.mop(core::McompOp::FullpelSadOff(10_000, false));
            }))
            .is_err());

            // C-parity regression: `pattern_search_core` / `FullpelSadOff(_, false)` MUST always
            // call `ms_params->sdf`, never `vfp->sdaf`/`msdf`, even when `second_pred`/`mask` are non-null.
            unsafe extern "C-unwind" fn stub_sdf(
                _src: *const u8,
                _ss: i32,
                _ref_0: *const u8,
                _rs: i32,
            ) -> u32 {
                77
            }
            unsafe extern "C-unwind" fn stub_sdx3df(
                _src: *const u8,
                _ss: i32,
                _refs: *const *const u8,
                _rs: i32,
                out: *mut u32,
            ) {
                for k in 0..3 {
                    *out.add(k) = 99;
                }
            }
            unsafe extern "C-unwind" fn stub_sdx4df(
                _src: *const u8,
                _ss: i32,
                _refs: *const *const u8,
                _rs: i32,
                out: *mut u32,
            ) {
                for k in 0..4 {
                    *out.add(k) = 99;
                }
            }
            unsafe extern "C-unwind" fn stub_vf(
                _src: *const u8,
                _ss: i32,
                _ref_0: *const u8,
                _rs: i32,
                sse: *mut u32,
            ) -> u32 {
                *sse = 123;
                45
            }
            let sec_pred = [0u8; 16 * 16];
            let mask_buf = [0u8; 16 * 16];
            let sdf_fn: aom_sad_fn_t = Some(stub_sdf);
            let mut vfp_pat = MaybeUninit::<aom_variance_fn_ptr_t>::zeroed().assume_init();
            vfp_pat.sdf = sdf_fn;
            vfp_pat.vf = Some(stub_vf);
            // Leave `sdaf` and `msdf` as `None` so any erroneous compound SAD dispatch panics.
            let mut sites_pat = core::build_motion_compensation_bigdia(64);
            let mesh_pat = [MESH_PATTERN {
                range: 0,
                interval: 0,
            }; MAX_MESH_STEP as usize];
            let ref_mv_pat = MV { row: 0, col: 0 };
            let mut fp_pat = MaybeUninit::<FULLPEL_MOTION_SEARCH_PARAMS>::zeroed().assume_init();
            fp_pat.bsize = BLOCK_16X16;
            fp_pat.search_method = BIGDIA as SEARCH_METHODS;
            fp_pat.vfp = &raw const vfp_pat;
            fp_pat.sdf = sdf_fn;
            fp_pat.sdx3df = Some(stub_sdx3df);
            fp_pat.sdx4df = Some(stub_sdx4df);
            fp_pat.search_sites = &raw mut sites_pat;
            fp_pat.mesh_patterns[0] = mesh_pat.as_ptr();
            fp_pat.ms_buffers.src = &raw const r2d;
            fp_pat.ms_buffers.ref_0 = &raw const r2d;
            fp_pat.ms_buffers.second_pred = sec_pred.as_ptr();
            fp_pat.ms_buffers.mask = mask_buf.as_ptr();
            fp_pat.mv_cost_params.ref_mv = &raw const ref_mv_pat;
            fp_pat.mv_cost_params.mv_cost_type = MV_COST_NONE as MV_COST_TYPE;
            fp_pat.mv_limits = FullMvLimits {
                col_min: 0,
                col_max: 0,
                row_min: 0,
                row_max: 0,
            };
            let pat_h = raw_host::RawMcompHost::for_fullpel(&raw const fp_pat);
            assert!(matches!(
                pat_h.mop(core::McompOp::FullpelSadOff(0, false)),
                core::McompOut::U32(77)
            ));
            let mut pat_best = FULLPEL_MV { row: 0, col: 0 };
            let mut pat_stats = FULLPEL_MV_STATS {
                err_cost: 0,
                distortion: 0,
                sse: 0,
            };
            let pat_var = av1_full_pixel_search(
                FULLPEL_MV { row: 0, col: 0 },
                &raw const fp_pat,
                0,
                ::core::ptr::null_mut(),
                &raw mut pat_best,
                &raw mut pat_stats,
                ::core::ptr::null_mut(),
            );
            assert_eq!(pat_var, 45);
            assert_eq!(pat_stats.sse, 123);
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                fp_h.mop(core::McompOp::MvCostRaw(MV {
                    row: (MV_MAX + 1) as i16,
                    col: 0,
                }));
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                fp_h.mop(core::McompOp::FullpelSadMv(
                    FULLPEL_MV { row: 100, col: 0 },
                    false,
                ));
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                h.mop(core::McompOp::SubpelErr(MV { row: 100, col: 0 }, 0));
            }))
            .is_err());

            // 3. HashNextBlock bounds check against remaining count.
            let mut dummy_it = MaybeUninit::<VectorIterator>::zeroed().assume_init();
            let hash_h = raw_host::RawMcompHost::for_misc(raw_host::MiscInit::Hash(
                &raw const fp_params,
                &raw const fp_params.mv_cost_params,
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
                &raw mut dummy_it,
                BLOCK_16X16,
                4,
                0,
            ));
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                hash_h.mop(core::McompOp::HashNextBlock(0));
            }))
            .is_err());

            // 4. IntProRun dimension validation & FullpelSadMv null vfp / compound mode rejection.
            let ip_h = raw_host::RawMcompHost::for_misc(raw_host::MiscInit::IntPro(
                &raw const r2d,
                &raw const r2d,
                ::core::ptr::null(),
                BLOCK_16X16,
                ::core::ptr::null_mut(),
                [16, 16, 16, 16],
            ));
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ip_h.mop(core::McompOp::FullpelSadMv(
                    FULLPEL_MV { row: 0, col: 0 },
                    false,
                ));
            }))
            .is_err());
            let vfp_dummy = MaybeUninit::<aom_variance_fn_ptr_t>::zeroed().assume_init();
            let ip_h_vfp = raw_host::RawMcompHost::for_misc(raw_host::MiscInit::IntPro(
                &raw const r2d,
                &raw const r2d,
                &raw const vfp_dummy,
                BLOCK_16X16,
                ::core::ptr::null_mut(),
                [16, 16, 16, 16],
            ));
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ip_h_vfp.mop(core::McompOp::FullpelSadMv(
                    FULLPEL_MV { row: 0, col: 0 },
                    true,
                ));
            }))
            .is_err());
            let mvp_h = raw_host::RawMcompHost::for_misc(raw_host::MiscInit::MvPred(
                &raw const fp_params.mv_cost_params,
                &raw const r2d,
                &raw const r2d,
                &raw const vfp_dummy,
                FULLPEL_MV { row: 0, col: 0 },
            ));
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                mvp_h.mop(core::McompOp::FullpelVar(
                    FULLPEL_MV { row: 0, col: 0 },
                    true,
                ));
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ip_h.mop(core::McompOp::IntProRun {
                    left: 32,
                    right: 0,
                    top: 0,
                    bottom: 0,
                    bw: 16,
                    bh: 16,
                    row_norm: 0,
                    col_norm: 0,
                    bwl: 2,
                    bhl: 2,
                    is_screen: false,
                });
            }))
            .is_err());

            // 5. WarpProject bsize / total_samples validation.
            let mut xd_w = Box::new(MaybeUninit::<MACROBLOCKD>::zeroed().assume_init());
            let vfp_w = MaybeUninit::<aom_variance_fn_ptr_t>::zeroed().assume_init();
            let warp_h = raw_host::RawMcompHost::for_misc(raw_host::MiscInit::Warp(
                &raw const fp_params.mv_cost_params,
                &raw mut *xd_w,
                &raw const (*cpi).common,
                &raw const r2d,
                &raw const vfp_w,
                BLOCK_16X16,
            ));
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut pts = [0i32; 4];
                let mut pts_r = [0i32; 4];
                warp_h.mop(core::McompOp::WarpProject {
                    mv: MV { row: 0, col: 0 },
                    pts: &mut pts,
                    pts_r: &mut pts_r,
                    total_samples: 9,
                    bsize: BLOCK_16X16,
                });
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut pts = [0i32; 4];
                let mut pts_r = [0i32; 4];
                warp_h.mop(core::McompOp::WarpProject {
                    mv: MV { row: 0, col: 0 },
                    pts: &mut pts,
                    pts_r: &mut pts_r,
                    total_samples: 1,
                    bsize: BLOCK_SIZES_ALL,
                });
            }))
            .is_err());

            // 6. Blocking #1 regression: `av1_intrabc_hash_search` returns `i32::MAX`
            // without aborting when hash bucket `count == 0`.
            let mut hash_info = Box::new(MaybeUninit::<IntraBCHashInfo>::zeroed().assume_init());
            let mut hbuf0 = vec![0u32; 4096];
            let mut hbuf1 = vec![0u32; 4096];
            hash_info.hash_value_buffer = [hbuf0.as_mut_ptr(), hbuf1.as_mut_ptr()];
            crate::av1::encoder::hash_motion::av1_hash_table_init(&raw mut *hash_info);
            assert!(crate::av1::encoder::hash_motion::av1_hash_table_create(
                &raw mut (*hash_info).intrabc_hash_table,
            ));
            (*cpi).common.current_frame.frame_type = KEY_FRAME as FRAME_TYPE;
            (*cpi).common.features.allow_screen_content_tools = true;
            (*cpi).common.features.allow_intrabc = true;
            (*cpi).common.seq_params = &raw mut (*ppi).seq_params;
            (*ppi).seq_params.mib_size_log2 = 4;
            let mut src_buf = [0u8; 64 * 64];
            let src_p = src_buf.as_mut_ptr();
            let s2d = buf_2d {
                buf: src_p,
                buf0: src_p,
                width: 16,
                height: 16,
                stride: 64,
            };
            let cur_yv = MaybeUninit::<YV12_BUFFER_CONFIG>::zeroed().assume_init();
            xd_w.cur_buf = &raw const cur_yv;
            let mut hash_ms = MaybeUninit::<FULLPEL_MOTION_SEARCH_PARAMS>::zeroed().assume_init();
            hash_ms.bsize = BLOCK_16X16;
            hash_ms.ms_buffers.src = &raw const s2d;
            let mut best_mv = FULLPEL_MV { row: 0, col: 0 };
            let res = av1_intrabc_hash_search(
                cpi,
                &raw const *xd_w,
                &raw const hash_ms,
                &raw mut *hash_info,
                &raw mut best_mv,
            );
            assert_eq!(res, i32::MAX);
            crate::av1::encoder::hash_motion::av1_hash_table_destroy(
                &raw mut (*hash_info).intrabc_hash_table,
            );

            // Concurrent `av1_make_default_fullpel_ms_params` + `av1_make_default_subpel_ms_params`
            // sharing one `*const AV1_COMP` across two worker threads (Rule B).
            let shared = SyncCpi(cpi);
            std::thread::scope(|s| {
                let p = &shared;
                let t1 = s.spawn(move || {
                    let mut x = Box::new(MaybeUninit::<MACROBLOCK>::zeroed().assume_init());
                    let sites = [MaybeUninit::<search_site_config>::zeroed().assume_init(); 6];
                    let mut out =
                        MaybeUninit::<FULLPEL_MOTION_SEARCH_PARAMS>::zeroed().assume_init();
                    let ref_mv = MV { row: 0, col: 0 };
                    av1_make_default_fullpel_ms_params(
                        &raw mut out,
                        p.0,
                        &raw mut *x,
                        BLOCK_16X16,
                        &raw const ref_mv,
                        FULLPEL_MV { row: 0, col: 0 },
                        sites.as_ptr(),
                        DIAMOND as SEARCH_METHODS,
                        0,
                    );
                    out.bsize
                });
                let t2 = s.spawn(move || {
                    let x = Box::new(MaybeUninit::<MACROBLOCK>::zeroed().assume_init());
                    let mut out =
                        MaybeUninit::<SUBPEL_MOTION_SEARCH_PARAMS>::zeroed().assume_init();
                    let ref_mv = MV { row: 0, col: 0 };
                    av1_make_default_subpel_ms_params(
                        &raw mut out,
                        p.0,
                        &raw const *x,
                        BLOCK_16X16,
                        &raw const ref_mv,
                        ::core::ptr::null(),
                    );
                    out.allow_hp
                });
                assert_eq!(t1.join().unwrap(), BLOCK_16X16);
                assert_eq!(t2.join().unwrap(), 1);
            });

            drop(Box::from_raw(cpi.cast::<MaybeUninit<AV1_COMP>>()));
            drop(Box::from_raw(ppi.cast::<MaybeUninit<AV1_PRIMARY>>()));
        }
    }
}
