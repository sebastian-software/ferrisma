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

use ::core::mem::MaybeUninit;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::avg::{aom_int_pro_col_c, aom_int_pro_row_c, aom_vector_var_c};
use crate::aom_dsp::variance::{
    aom_comp_avg_pred_c, aom_comp_mask_pred_c, aom_highbd_comp_avg_pred_c,
    aom_highbd_comp_mask_pred_c,
};
use crate::aom_mem::aom_mem::{aom_free, aom_malloc};
use crate::av1::common::blockd::is_cur_buf_hbd;
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, mi_size_high_log2, mi_size_wide_log2,
};
use crate::av1::common::mv::{
    clamp_fullmv, convert_fullmv_to_mv, get_fullmv_from_mv, get_mv_from_fullmv, kZeroFullMv,
};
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
        mi_size_high, mi_size_high_log2, mi_size_wide, mi_size_wide_log2,
    };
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
}

#[inline]
fn convert_to_byteptr_u16(p: *mut u16) -> *mut u8 {
    ((p as usize) >> 1) as *mut u8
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
    *(&raw mut (*ms_buffers).second_pred) = second_pred;
    *(&raw mut (*ms_buffers).mask) = mask;
    *(&raw mut (*ms_buffers).mask_stride) = mask_stride;
    *(&raw mut (*ms_buffers).inv_mask) = invert_mask;
}

// SAFETY: caller guarantees `mv_limits` points to an initialized `FullMvLimits`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_is_fullmv_in_range(
    mv_limits: *const FullMvLimits,
    mv: FULLPEL_MV,
) -> i32 {
    i32::from(core::is_fullmv_in_range(&*mv_limits, mv))
}

// SAFETY: caller guarantees `subpel_limits` is valid for writes and `mv_limits`
// and `ref_mv` point to initialized structures.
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

// SAFETY: caller guarantees `buf` and `mv` are valid and the computed offset
// stays within the allocation of `(*buf).buf`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_buf_from_fullmv(
    buf: *const buf_2d,
    mv: *const FULLPEL_MV,
) -> *const u8 {
    let base = *(&raw const (*buf).buf);
    let stride = *(&raw const (*buf).stride);
    base.offset(core::offset_from_fullmv(*mv, stride) as isize)
}

// SAFETY: caller guarantees `buf` is valid and `mv` lies within the reference frame.
#[inline]
unsafe fn get_buf_from_mv(buf: *const buf_2d, mv: MV) -> *const u8 {
    let base = *(&raw const (*buf).buf);
    let stride = *(&raw const (*buf).stride);
    base.offset(core::offset_from_mv(mv, stride) as isize)
}

// SAFETY: caller guarantees `obmc_buffer` is valid for writes.
pub unsafe extern "C-unwind" fn av1_init_obmc_buffer(obmc_buffer: *mut OBMCBuffer) {
    *(&raw mut (*obmc_buffer).wsrc) = ::core::ptr::null_mut();
    *(&raw mut (*obmc_buffer).mask) = ::core::ptr::null_mut();
    *(&raw mut (*obmc_buffer).above_pred) = ::core::ptr::null_mut();
    *(&raw mut (*obmc_buffer).left_pred) = ::core::ptr::null_mut();
}

// SAFETY: caller guarantees `ms_params` is valid for writes, `cpi`, `x`, `ref_mv`,
// and `search_sites` are valid initialized encoder structures.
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
    let mv_sf = &raw const (*cpi).sf.mv_sf;
    let ppi = *(&raw const (*cpi).ppi);
    let gf_idx = *(&raw const (*cpi).gf_frame_index) as usize;
    let is_key_frame = u32::from(*(&raw const (*ppi).gf_group.update_type[gf_idx])) == KF_UPDATE;
    let vfp = &raw const (*ppi).fn_ptr[bsize as usize];

    *(&raw mut (*ms_params).bsize) = bsize;
    *(&raw mut (*ms_params).vfp) = vfp;
    let ms_bufs = &raw mut (*ms_params).ms_buffers;
    *(&raw mut (*ms_bufs).ref_0) = &raw const (*x).e_mbd.plane[0].pre[0];
    *(&raw mut (*ms_bufs).src) = &raw const (*x).plane[0].src;
    av1_set_ms_compound_refs(ms_bufs, ::core::ptr::null(), ::core::ptr::null(), 0, 0);
    *(&raw mut (*ms_bufs).wsrc) = *(&raw const (*x).obmc_buffer.wsrc);
    *(&raw mut (*ms_bufs).obmc_mask) = *(&raw const (*x).obmc_buffer.mask);

    *(&raw mut (*ms_params).search_method) = search_method;
    *(&raw mut (*ms_params).search_sites) =
        search_sites.add(search_method_lookup[search_method as usize] as usize);
    *(&raw mut (*ms_params).mesh_patterns[0]) =
        (&raw const (*mv_sf).mesh_patterns).cast::<MESH_PATTERN>();
    *(&raw mut (*ms_params).mesh_patterns[1]) =
        (&raw const (*mv_sf).intrabc_mesh_patterns).cast::<MESH_PATTERN>();
    *(&raw mut (*ms_params).force_mesh_thresh) = *(&raw const (*mv_sf).exhaustive_searches_thresh);
    *(&raw mut (*ms_params).prune_mesh_search) =
        i32::from(*(&raw const (*mv_sf).prune_mesh_search) == PRUNE_MESH_SEARCH_LVL_2);
    *(&raw mut (*ms_params).mesh_search_mv_diff_threshold) = 4;
    *(&raw mut (*ms_params).run_mesh_search) = 0;
    *(&raw mut (*ms_params).fine_search_interval) = fine_search_interval;
    *(&raw mut (*ms_params).is_intra_mode) = 0;
    *(&raw mut (*ms_params).fast_obmc_search) = *(&raw const (*mv_sf).obmc_full_pixel_search_level);

    let mut mv_limits = *(&raw const (*x).mv_limits);
    core::set_mv_search_range(&mut mv_limits, *ref_mv);
    if *(&raw const (*cpi).oxcf.algo_cfg.sharpness) == 3 {
        core::clamp_fullmv_limits_sharpness3(
            &mut mv_limits,
            *(&raw const (*x).e_mbd.mi_row),
            *(&raw const (*x).e_mbd.mi_col),
            bsize,
            *(&raw const (*cpi).common.width),
            *(&raw const (*cpi).common.height),
        );
    }
    *(&raw mut (*ms_params).mv_limits) = mv_limits;

    let mv_cost_params = &raw mut (*ms_params).mv_cost_params;
    *(&raw mut (*mv_cost_params).ref_mv) = ref_mv;
    *(&raw mut (*mv_cost_params).full_ref_mv) = get_fullmv_from_mv(ref_mv);
    *(&raw mut (*mv_cost_params).mv_cost_type) = MV_COST_ENTROPY as MV_COST_TYPE;
    *(&raw mut (*mv_cost_params).error_per_bit) = *(&raw const (*x).errorperbit);
    *(&raw mut (*mv_cost_params).sad_per_bit) = *(&raw const (*x).sadperbit);
    let mv_costs = *(&raw const (*x).mv_costs);
    if !mv_costs.is_null() {
        let stack = *(&raw const (*mv_costs).mv_cost_stack);
        *(&raw mut (*mv_cost_params).mvjcost) =
            (&raw const (*mv_costs).nmv_joint_cost).cast::<i32>();
        *(&raw mut (*mv_cost_params).mvcost[0]) = *stack.add(0);
        *(&raw mut (*mv_cost_params).mvcost[1]) = *stack.add(1);
    }

    *(&raw mut (*ms_params).sdf) = *(&raw const (*vfp).sdf);
    *(&raw mut (*ms_params).sdx4df) = *(&raw const (*vfp).sdx4df);
    *(&raw mut (*ms_params).sdx3df) = *(&raw const (*vfp).sdx3df);

    let use_ds_sad = *(&raw const (*mv_sf).use_downsampled_sad);
    let bh = i32::from(block_size_high[bsize as usize]);
    if use_ds_sad == 2 && bh >= 16 {
        c_assert!(
            (*(&raw const (*vfp).sdsf)).is_some(),
            c"ms_params->vfp->sdsf != NULL",
            c"upstream/aom/av1/encoder/mcomp.c",
            132,
            c"av1_make_default_fullpel_ms_params"
        );
        *(&raw mut (*ms_params).sdf) = *(&raw const (*vfp).sdsf);
        c_assert!(
            (*(&raw const (*vfp).sdsx4df)).is_some(),
            c"ms_params->vfp->sdsx4df != NULL",
            c"upstream/aom/av1/encoder/mcomp.c",
            134,
            c"av1_make_default_fullpel_ms_params"
        );
        *(&raw mut (*ms_params).sdx4df) = *(&raw const (*vfp).sdsx4df);
        *(&raw mut (*ms_params).sdx3df) = *(&raw const (*vfp).sdsx4df);
    } else if use_ds_sad == 1 && bh >= 16 && !is_key_frame {
        let clamped = core::clamp_fullmv_val(start_mv, &mv_limits);
        let ref_0 = *(&raw const (*ms_params).ms_buffers.ref_0);
        let ref_stride = *(&raw const (*ref_0).stride);
        let best_address = get_buf_from_fullmv(ref_0, &clamped);
        let src = *(&raw const (*ms_params).ms_buffers.src);
        let src_buf = *(&raw const (*src).buf);
        let src_stride = *(&raw const (*src).stride);
        c_assert!(
            (*(&raw const (*vfp).sdsf)).is_some(),
            c"ms_params->vfp->sdsf != NULL",
            c"upstream/aom/av1/encoder/mcomp.c",
            152,
            c"av1_make_default_fullpel_ms_params"
        );
        let sdsf = (*(&raw const (*vfp).sdsf)).expect("non-null function pointer");
        let even_sad = sdsf(src_buf, src_stride, best_address, ref_stride);
        let odd_sad = sdsf(
            src_buf.offset(src_stride as isize),
            src_stride,
            best_address.offset(ref_stride as isize),
            ref_stride,
        );
        if (even_sad as i32 - odd_sad as i32).abs() * 4 < even_sad as i32 {
            *(&raw mut (*ms_params).sdf) = *(&raw const (*vfp).sdsf);
            c_assert!(
                (*(&raw const (*vfp).sdsx4df)).is_some(),
                c"ms_params->vfp->sdsx4df != NULL",
                c"upstream/aom/av1/encoder/mcomp.c",
                166,
                c"av1_make_default_fullpel_ms_params"
            );
            *(&raw mut (*ms_params).sdx4df) = *(&raw const (*vfp).sdsx4df);
            *(&raw mut (*ms_params).sdx3df) = *(&raw const (*vfp).sdsx4df);
        }
    }
}

// SAFETY: caller guarantees `ms_params` is valid for writes and `dv_costs` is initialized.
pub unsafe extern "C-unwind" fn av1_set_ms_to_intra_mode(
    ms_params: *mut FULLPEL_MOTION_SEARCH_PARAMS,
    dv_costs: *const IntraBCMVCosts,
) {
    *(&raw mut (*ms_params).is_intra_mode) = 1;
    let mcp = &raw mut (*ms_params).mv_cost_params;
    *(&raw mut (*mcp).mvjcost) = (&raw const (*dv_costs).joint_mv).cast::<i32>();
    *(&raw mut (*mcp).mvcost[0]) = *(&raw const (*dv_costs).dv_costs[0]);
    *(&raw mut (*mcp).mvcost[1]) = *(&raw const (*dv_costs).dv_costs[1]);
}

// SAFETY: caller guarantees `ms_params` is valid for writes and `cpi`, `x`, and
// `ref_mv` are valid initialized encoder structures.
pub unsafe extern "C-unwind" fn av1_make_default_subpel_ms_params(
    ms_params: *mut SUBPEL_MOTION_SEARCH_PARAMS,
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    ref_mv: *const MV,
    cost_list: *const i32,
) {
    let cm = &raw const (*cpi).common;
    *(&raw mut (*ms_params).allow_hp) =
        i32::from(*(&raw const (*cm).features.allow_high_precision_mv));
    *(&raw mut (*ms_params).forced_stop) = *(&raw const (*cpi).sf.mv_sf.subpel_force_stop);
    *(&raw mut (*ms_params).iters_per_step) = *(&raw const (*cpi).sf.mv_sf.subpel_iters_per_step);
    let use_cost_list = u32::from(*(&raw const (*cpi).sf.mv_sf.subpel_search_method))
        != SUBPEL_TREE
        && *(&raw const (*cpi).sf.mv_sf.use_fullpel_costlist) != 0;
    *(&raw mut (*ms_params).cost_list) = if use_cost_list {
        cost_list
    } else {
        ::core::ptr::null()
    };

    let mut subpel_limits =
        core::set_subpel_mv_search_range(&*(&raw const (*x).mv_limits), *ref_mv);
    if *(&raw const (*cpi).oxcf.algo_cfg.sharpness) == 3 {
        core::clamp_subpel_limits_sharpness3(
            &mut subpel_limits,
            *(&raw const (*x).e_mbd.mi_row),
            *(&raw const (*x).e_mbd.mi_col),
            bsize,
            *(&raw const (*cm).width),
            *(&raw const (*cm).height),
        );
    }
    *(&raw mut (*ms_params).mv_limits) = subpel_limits;

    let mcp = &raw mut (*ms_params).mv_cost_params;
    *(&raw mut (*mcp).ref_mv) = ref_mv;
    *(&raw mut (*mcp).full_ref_mv) = get_fullmv_from_mv(ref_mv);
    *(&raw mut (*mcp).mv_cost_type) = MV_COST_ENTROPY as MV_COST_TYPE;
    *(&raw mut (*mcp).error_per_bit) = *(&raw const (*x).errorperbit);
    *(&raw mut (*mcp).sad_per_bit) = *(&raw const (*x).sadperbit);
    let mv_costs = *(&raw const (*x).mv_costs);
    if !mv_costs.is_null() {
        let stack = *(&raw const (*mv_costs).mv_cost_stack);
        *(&raw mut (*mcp).mvjcost) = (&raw const (*mv_costs).nmv_joint_cost).cast::<i32>();
        *(&raw mut (*mcp).mvcost[0]) = *stack.add(0);
        *(&raw mut (*mcp).mvcost[1]) = *stack.add(1);
    }

    let ppi = *(&raw const (*cpi).ppi);
    *(&raw mut (*ms_params).var_params.vfp) = &raw const (*ppi).fn_ptr[bsize as usize];
    *(&raw mut (*ms_params).var_params.subpel_search_type) =
        *(&raw const (*cpi).sf.mv_sf.use_accurate_subpel_search);
    *(&raw mut (*ms_params).var_params.w) = i32::from(block_size_wide[bsize as usize]);
    *(&raw mut (*ms_params).var_params.h) = i32::from(block_size_high[bsize as usize]);
    let ms_bufs = &raw mut (*ms_params).var_params.ms_buffers;
    *(&raw mut (*ms_bufs).ref_0) = &raw const (*x).e_mbd.plane[0].pre[0];
    *(&raw mut (*ms_bufs).src) = &raw const (*x).plane[0].src;
    av1_set_ms_compound_refs(ms_bufs, ::core::ptr::null(), ::core::ptr::null(), 0, 0);
    *(&raw mut (*ms_bufs).wsrc) = *(&raw const (*x).obmc_buffer.wsrc);
    *(&raw mut (*ms_bufs).obmc_mask) = *(&raw const (*x).obmc_buffer.mask);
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

// SAFETY: caller guarantees `joint_cost` has `MV_JOINTS` readable entries and
// `comp_cost[0..2]` point to centered MV cost tables spanning `[-MV_MAX..=MV_MAX]`.
#[inline]
unsafe fn raw_mv_cost(mv: MV, joint_cost: *const i32, comp_cost: *const *const i32) -> i32 {
    *joint_cost.add(mv_joint(mv) as usize)
        + *(*comp_cost.add(0)).offset(mv.row as isize)
        + *(*comp_cost.add(1)).offset(mv.col as isize)
}

// SAFETY: caller guarantees `mv`, `ref_mv`, `mvjcost`, and `mvcost[0..2]` are
// valid for MV cost lookup.
pub unsafe extern "C-unwind" fn av1_mv_bit_cost(
    mv: *const MV,
    ref_mv: *const MV,
    mvjcost: *const i32,
    mvcost: *const *mut i32,
    weight: i32,
) -> i32 {
    let diff = MV {
        row: (i32::from((*mv).row) - i32::from((*ref_mv).row)) as i16,
        col: (i32::from((*mv).col) - i32::from((*ref_mv).col)) as i16,
    };
    (raw_mv_cost(diff, mvjcost, mvcost.cast::<*const i32>()) * weight + (1 << 7 >> 1)) >> 7
}

// SAFETY: caller guarantees `mv_cost_params` is initialized with valid `ref_mv`
// and cost tables when `mv_cost_type == MV_COST_ENTROPY`.
#[inline]
unsafe fn mv_err_cost_(mv: MV, mv_cost_params: *const MV_COST_PARAMS) -> i32 {
    let cost_type = *(&raw const (*mv_cost_params).mv_cost_type);
    if i32::from(cost_type) == MV_COST_NONE as i32 {
        return 0;
    }
    let ref_mv = *(*(&raw const (*mv_cost_params).ref_mv));
    let diff = MV {
        row: (i32::from(mv.row) - i32::from(ref_mv.row)) as i16,
        col: (i32::from(mv.col) - i32::from(ref_mv.col)) as i16,
    };
    let raw = if i32::from(cost_type) == MV_COST_ENTROPY as i32 {
        let mvj = *(&raw const (*mv_cost_params).mvjcost);
        let mvc = (&raw const (*mv_cost_params).mvcost).cast::<*const i32>();
        Some(raw_mv_cost(diff, mvj, mvc))
    } else {
        None
    };
    core::mv_err_cost_from_raw(
        diff,
        raw,
        *(&raw const (*mv_cost_params).error_per_bit),
        cost_type,
    )
}

// SAFETY: caller guarantees `mv_cost_params` is initialized with valid cost
// tables when `mv_cost_type == MV_COST_ENTROPY`.
#[inline]
unsafe fn mvsad_err_cost_(mv: FULLPEL_MV, mv_cost_params: *const MV_COST_PARAMS) -> i32 {
    let cost_type = *(&raw const (*mv_cost_params).mv_cost_type);
    let full_ref = *(&raw const (*mv_cost_params).full_ref_mv);
    let diff = MV {
        row: ((i32::from(mv.row) - i32::from(full_ref.row)) * 8) as i16,
        col: ((i32::from(mv.col) - i32::from(full_ref.col)) * 8) as i16,
    };
    let raw = if i32::from(cost_type) == MV_COST_ENTROPY as i32 {
        let mvj = *(&raw const (*mv_cost_params).mvjcost);
        let mvc = (&raw const (*mv_cost_params).mvcost).cast::<*const i32>();
        raw_mv_cost(diff, mvj, mvc)
    } else {
        0
    };
    core::mvsad_err_cost_from_raw(
        diff,
        raw,
        *(&raw const (*mv_cost_params).sad_per_bit),
        cost_type,
    )
}

// SAFETY: caller guarantees `mv_cost_params` is initialized with valid `ref_mv`
// and cost tables when `mv_cost_type == MV_COST_ENTROPY`.
#[inline]
unsafe fn estimate_obmc_mvcost(this_mv: MV, mv_cost_params: *const MV_COST_PARAMS) -> i32 {
    let cost_type = *(&raw const (*mv_cost_params).mv_cost_type);
    let raw = if i32::from(cost_type) == MV_COST_ENTROPY as i32 {
        let ref_mv = *(*(&raw const (*mv_cost_params).ref_mv));
        let diff_mv = MV {
            row: ((i32::from(this_mv.row) - i32::from(ref_mv.row)) * 8) as i16,
            col: ((i32::from(this_mv.col) - i32::from(ref_mv.col)) * 8) as i16,
        };
        let mvj = *(&raw const (*mv_cost_params).mvjcost);
        let mvc = (&raw const (*mv_cost_params).mvcost).cast::<*const i32>();
        raw_mv_cost(diff_mv, mvj, mvc)
    } else {
        0
    };
    core::estimate_obmc_mvcost_from_raw(
        raw,
        *(&raw const (*mv_cost_params).error_per_bit),
        cost_type,
    )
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

// SAFETY: caller guarantees `ms_params` has valid `vfp`, `ms_buffers`, and
// `mv_cost_params`, and `mv_stats` is valid for writes.
#[inline]
unsafe fn get_mvpred_var_cost(
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    this_mv: FULLPEL_MV,
    mv_stats: *mut FULLPEL_MV_STATS,
) -> i32 {
    let vfp = *(&raw const (*ms_params).vfp);
    let src = *(&raw const (*ms_params).ms_buffers.src);
    let ref_0 = *(&raw const (*ms_params).ms_buffers.ref_0);
    let mut sse = 0u32;
    let dist = (*(&raw const (*vfp).vf)).expect("non-null function pointer")(
        *(&raw const (*src).buf),
        *(&raw const (*src).stride),
        get_buf_from_fullmv(ref_0, &this_mv),
        *(&raw const (*ref_0).stride),
        &raw mut sse,
    );
    let sub_this_mv = get_mv_from_fullmv(&this_mv);
    let err_cost = mv_err_cost_(sub_this_mv, &raw const (*ms_params).mv_cost_params);
    *mv_stats = FULLPEL_MV_STATS {
        err_cost,
        distortion: dist,
        sse,
    };
    dist as i32 + err_cost
}

// SAFETY: caller guarantees `ms_params` has valid `vfp`, `ms_buffers`, and
// `mv_cost_params`, and `mv_stats` is valid for writes.
#[inline]
unsafe fn get_mvpred_compound_var_cost(
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    this_mv: FULLPEL_MV,
    mv_stats: *mut FULLPEL_MV_STATS,
) -> i32 {
    let vfp = *(&raw const (*ms_params).vfp);
    let src = *(&raw const (*ms_params).ms_buffers.src);
    let ref_0 = *(&raw const (*ms_params).ms_buffers.ref_0);
    let src_buf = *(&raw const (*src).buf);
    let src_stride = *(&raw const (*src).stride);
    let ref_stride = *(&raw const (*ref_0).stride);
    let ref_addr = get_buf_from_fullmv(ref_0, &this_mv);
    let mask = *(&raw const (*ms_params).ms_buffers.mask);
    let second_pred = *(&raw const (*ms_params).ms_buffers.second_pred);
    let mut sse = 0u32;
    let dist = if !mask.is_null() {
        (*(&raw const (*vfp).msvf)).expect("non-null function pointer")(
            ref_addr,
            ref_stride,
            0,
            0,
            src_buf,
            src_stride,
            second_pred,
            mask,
            *(&raw const (*ms_params).ms_buffers.mask_stride),
            *(&raw const (*ms_params).ms_buffers.inv_mask),
            &raw mut sse,
        )
    } else if !second_pred.is_null() {
        (*(&raw const (*vfp).svaf)).expect("non-null function pointer")(
            ref_addr,
            ref_stride,
            0,
            0,
            src_buf,
            src_stride,
            &raw mut sse,
            second_pred,
        )
    } else {
        (*(&raw const (*vfp).vf)).expect("non-null function pointer")(
            src_buf,
            src_stride,
            ref_addr,
            ref_stride,
            &raw mut sse,
        )
    };
    let sub_this_mv = get_mv_from_fullmv(&this_mv);
    let err_cost = mv_err_cost_(sub_this_mv, &raw const (*ms_params).mv_cost_params);
    *mv_stats = FULLPEL_MV_STATS {
        err_cost,
        distortion: dist,
        sse,
    };
    dist as i32 + err_cost
}

// SAFETY: caller guarantees `ms_params` has valid `vfp`/`sdf` and `ms_buffers`
// and `ref_address` points to a readable block at `ref_stride`.
#[inline]
unsafe fn get_mvpred_compound_sad(
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    ref_address: *const u8,
) -> i32 {
    let vfp = *(&raw const (*ms_params).vfp);
    let src = *(&raw const (*ms_params).ms_buffers.src);
    let ref_0 = *(&raw const (*ms_params).ms_buffers.ref_0);
    let src_buf = *(&raw const (*src).buf);
    let src_stride = *(&raw const (*src).stride);
    let ref_stride = *(&raw const (*ref_0).stride);
    let mask = *(&raw const (*ms_params).ms_buffers.mask);
    let second_pred = *(&raw const (*ms_params).ms_buffers.second_pred);
    if !mask.is_null() {
        (*(&raw const (*vfp).msdf)).expect("non-null function pointer")(
            src_buf,
            src_stride,
            ref_address,
            ref_stride,
            second_pred,
            mask,
            *(&raw const (*ms_params).ms_buffers.mask_stride),
            *(&raw const (*ms_params).ms_buffers.inv_mask),
        ) as i32
    } else if !second_pred.is_null() {
        c_assert!(
            (*(&raw const (*vfp).sdaf)).is_some(),
            c"vfp->sdaf != NULL",
            c"upstream/aom/av1/encoder/mcomp.c",
            730,
            c"get_mvpred_compound_sad"
        );
        (*(&raw const (*vfp).sdaf)).expect("non-null function pointer")(
            src_buf,
            src_stride,
            ref_address,
            ref_stride,
            second_pred,
        ) as i32
    } else {
        (*(&raw const (*ms_params).sdf)).expect("non-null function pointer")(
            src_buf,
            src_stride,
            ref_address,
            ref_stride,
        ) as i32
    }
}

// SAFETY: caller guarantees `ms_params` is valid and `cost_list` points to 5
// writable `i32` entries (initialized when `costlist_has_sad` is true).
unsafe fn calc_int_sad_list(
    best_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    cost_list: &mut [i32; 5],
    costlist_has_sad: bool,
) {
    let mv_limits = &*(&raw const (*ms_params).mv_limits);
    c_assert!(
        core::is_fullmv_in_range(mv_limits, best_mv),
        c"av1_is_fullmv_in_range(&ms_params->mv_limits, best_mv)",
        c"upstream/aom/av1/encoder/mcomp.c",
        791,
        c"calc_int_sad_list"
    );
    let src = *(&raw const (*ms_params).ms_buffers.src);
    let ref_0 = *(&raw const (*ms_params).ms_buffers.ref_0);
    let src_buf = *(&raw const (*src).buf);
    let src_stride = *(&raw const (*src).stride);
    let ref_stride = *(&raw const (*ref_0).stride);
    let sdf = (*(&raw const (*ms_params).sdf)).expect("non-null function pointer");
    let br = i32::from(best_mv.row);
    let bc = i32::from(best_mv.col);

    if !costlist_has_sad {
        cost_list[0] = sdf(
            src_buf,
            src_stride,
            get_buf_from_fullmv(ref_0, &best_mv),
            ref_stride,
        ) as i32;
        let all_in = core::check_bounds(mv_limits, br, bc, 1);
        for (i, &nb) in core::CARDINAL_NEIGHBORS.iter().enumerate() {
            let mv = FULLPEL_MV {
                row: (br + i32::from(nb.row)) as i16,
                col: (bc + i32::from(nb.col)) as i16,
            };
            if all_in || core::is_fullmv_in_range(mv_limits, mv) {
                cost_list[i + 1] = sdf(
                    src_buf,
                    src_stride,
                    get_buf_from_fullmv(ref_0, &mv),
                    ref_stride,
                ) as i32;
            } else {
                cost_list[i + 1] = i32::MAX;
            }
        }
    }

    let mcp = &raw const (*ms_params).mv_cost_params;
    cost_list[0] += mvsad_err_cost_(best_mv, mcp);
    for (idx, &nb) in core::CARDINAL_NEIGHBORS.iter().enumerate() {
        if cost_list[idx + 1] != i32::MAX {
            let mv = FULLPEL_MV {
                row: (br + i32::from(nb.row)) as i16,
                col: (bc + i32::from(nb.col)) as i16,
            };
            cost_list[idx + 1] += mvsad_err_cost_(mv, mcp);
        }
    }
}

// SAFETY: caller guarantees `ms_params` has valid buffers, search sites, and
// function pointers, and `best_mv` / `best_mv_stats` / optional `cost_list` are valid.
unsafe fn run_pattern_search(
    start_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    search_step: i32,
    do_init_search: bool,
    cost_list: *mut i32,
    best_mv: *mut FULLPEL_MV,
    best_mv_stats: *mut FULLPEL_MV_STATS,
) -> i32 {
    let src = *(&raw const (*ms_params).ms_buffers.src);
    let ref_0 = *(&raw const (*ms_params).ms_buffers.ref_0);
    let src_buf = *(&raw const (*src).buf);
    let src_stride = *(&raw const (*src).stride);
    let ref_base = *(&raw const (*ref_0).buf);
    let ref_stride = *(&raw const (*ref_0).stride);
    let cfg = &*(*(&raw const (*ms_params).search_sites));
    let mv_limits = &*(&raw const (*ms_params).mv_limits);
    let mcp = &raw const (*ms_params).mv_cost_params;
    let sdf = (*(&raw const (*ms_params).sdf)).expect("non-null function pointer");
    let sdx3df = *(&raw const (*ms_params).sdx3df);
    let sdx4df = *(&raw const (*ms_params).sdx4df);

    let mut cl_opt = if cost_list.is_null() {
        None
    } else {
        Some(&mut *cost_list.cast::<[i32; 5]>())
    };
    let (found_mv, costlist_has_sad) = core::pattern_search_core(
        start_mv,
        cfg,
        mv_limits,
        search_step,
        do_init_search,
        cl_opt.as_deref_mut(),
        |off| sdf(src_buf, src_stride, ref_base.offset(off), ref_stride) as i32,
        |offs| {
            let ptrs = [
                ref_base.offset(offs[0]).cast_const(),
                ref_base.offset(offs[1]).cast_const(),
                ref_base.offset(offs[2]).cast_const(),
                ref_base.offset(offs[3]).cast_const(),
            ];
            let mut sads = [0u32; 4];
            sdx3df.expect("non-null function pointer")(
                src_buf,
                src_stride,
                ptrs.as_ptr(),
                ref_stride,
                sads.as_mut_ptr(),
            );
            sads
        },
        |offs| {
            let ptrs = [
                ref_base.offset(offs[0]).cast_const(),
                ref_base.offset(offs[1]).cast_const(),
                ref_base.offset(offs[2]).cast_const(),
                ref_base.offset(offs[3]).cast_const(),
            ];
            let mut sads = [0u32; 4];
            sdx4df.expect("non-null function pointer")(
                src_buf,
                src_stride,
                ptrs.as_ptr(),
                ref_stride,
                sads.as_mut_ptr(),
            );
            sads
        },
        |mv| mvsad_err_cost_(mv, mcp),
    );
    *best_mv = found_mv;
    if let Some(cl) = cl_opt {
        calc_int_sad_list(found_mv, ms_params, cl, costlist_has_sad);
    }
    get_mvpred_var_cost(ms_params, found_mv, best_mv_stats)
}

// SAFETY: caller guarantees `ms_params` and output pointers are valid for diamond search.
unsafe fn run_full_pixel_diamond(
    start_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    step_param: i32,
    cost_list: *mut i32,
    best_mv: *mut FULLPEL_MV,
    best_mv_stats: *mut FULLPEL_MV_STATS,
    second_best_mv: *mut FULLPEL_MV,
) -> i32 {
    let cfg = &*(*(&raw const (*ms_params).search_sites));
    let mv_limits = &*(&raw const (*ms_params).mv_limits);
    let src = *(&raw const (*ms_params).ms_buffers.src);
    let ref_0 = *(&raw const (*ms_params).ms_buffers.ref_0);
    let src_buf = *(&raw const (*src).buf);
    let src_stride = *(&raw const (*src).stride);
    let ref_base = *(&raw const (*ref_0).buf);
    let ref_stride = *(&raw const (*ref_0).stride);
    let mcp = &raw const (*ms_params).mv_cost_params;
    let is_compound = !(*(&raw const (*ms_params).ms_buffers.second_pred)).is_null();
    let sdf = *(&raw const (*ms_params).sdf);
    let sdx4df = *(&raw const (*ms_params).sdx4df);

    let start_mv = core::clamp_fullmv_val(start_mv, mv_limits);
    let start_addr = get_buf_from_fullmv(ref_0, &start_mv);
    let start_mv_sad = (mvsad_err_cost_(start_mv, mcp) as u32).wrapping_add(if is_compound {
        get_mvpred_compound_sad(ms_params, start_addr) as u32
    } else {
        sdf.expect("non-null function pointer")(src_buf, src_stride, start_addr, ref_stride)
    });

    let mut sec = if second_best_mv.is_null() {
        FULLPEL_MV { row: 0, col: 0 }
    } else {
        *second_best_mv
    };

    let run_dia = |s_step: i32, cur_sec: FULLPEL_MV| -> (FULLPEL_MV, FULLPEL_MV, i32) {
        let (_, bmv, smv, num00) = core::diamond_search_sad_core(
            start_mv,
            start_mv_sad,
            cfg,
            mv_limits,
            s_step,
            is_compound,
            cur_sec,
            |off| {
                let ptr = ref_base.offset(off);
                if is_compound {
                    get_mvpred_compound_sad(ms_params, ptr) as u32
                } else {
                    sdf.expect("non-null function pointer")(src_buf, src_stride, ptr, ref_stride)
                }
            },
            |offs| {
                let ptrs = [
                    ref_base.offset(offs[0]).cast_const(),
                    ref_base.offset(offs[1]).cast_const(),
                    ref_base.offset(offs[2]).cast_const(),
                    ref_base.offset(offs[3]).cast_const(),
                ];
                let mut sads = [0u32; 4];
                sdx4df.expect("non-null function pointer")(
                    src_buf,
                    src_stride,
                    ptrs.as_ptr(),
                    ref_stride,
                    sads.as_mut_ptr(),
                );
                sads
            },
            |mv| mvsad_err_cost_(mv, mcp),
        );
        (bmv, smv, num00)
    };

    let (mut cur_best_mv, new_sec, mut n) = run_dia(step_param, sec);
    sec = new_sec;
    let mut bestsme = get_mvpred_compound_var_cost(ms_params, cur_best_mv, best_mv_stats);
    let further_steps = cfg.num_search_steps - 1 - step_param;
    while n < further_steps {
        n += 1;
        let (tmp_mv, new_sec, num00) = run_dia(step_param + n, sec);
        sec = new_sec;
        let mut tmp_stats = FULLPEL_MV_STATS {
            err_cost: 0,
            distortion: 0,
            sse: 0,
        };
        let thissme = get_mvpred_compound_var_cost(ms_params, tmp_mv, &raw mut tmp_stats);
        if thissme < bestsme {
            bestsme = thissme;
            cur_best_mv = tmp_mv;
            *best_mv_stats = tmp_stats;
        }
        if num00 != 0 {
            n += num00;
        }
    }
    *best_mv = cur_best_mv;
    if !second_best_mv.is_null() {
        *second_best_mv = sec;
    }
    if !cost_list.is_null() {
        calc_int_sad_list(
            cur_best_mv,
            ms_params,
            &mut *cost_list.cast::<[i32; 5]>(),
            false,
        );
    }
    bestsme
}

// SAFETY: caller guarantees `ms_params` and output pointers are valid for mesh search.
unsafe fn exhaustive_mesh_search(
    start_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    range: i32,
    step: i32,
    best_mv: *mut FULLPEL_MV,
    second_best_mv: *mut FULLPEL_MV,
) -> i32 {
    c_assert!(
        step >= 1,
        c"step >= 1",
        c"upstream/aom/av1/encoder/mcomp.c",
        1556,
        c"exhaustive_mesh_search"
    );
    let mcp = &raw const (*ms_params).mv_cost_params;
    let src = *(&raw const (*ms_params).ms_buffers.src);
    let ref_0 = *(&raw const (*ms_params).ms_buffers.ref_0);
    let src_buf = *(&raw const (*src).buf);
    let src_stride = *(&raw const (*src).stride);
    let ref_stride = *(&raw const (*ref_0).stride);
    let sdf = (*(&raw const (*ms_params).sdf)).expect("non-null function pointer");
    let sdx4df = *(&raw const (*ms_params).sdx4df);
    let mv_limits = &*(&raw const (*ms_params).mv_limits);

    let start_mv = core::clamp_fullmv_val(start_mv, mv_limits);
    *best_mv = start_mv;
    let mut best_sad = sdf(
        src_buf,
        src_stride,
        get_buf_from_fullmv(ref_0, &start_mv),
        ref_stride,
    )
    .wrapping_add(mvsad_err_cost_(start_mv, mcp) as u32);

    let (start_row, end_row, start_col, end_col) =
        core::exhaustive_mesh_bounds(start_mv, mv_limits, range);
    let col_step = if step > 1 { step } else { 4 };

    let update = |this_sad: u32, mv: FULLPEL_MV, best_sad: &mut u32| {
        if this_sad < *best_sad {
            let sad = this_sad.wrapping_add(mvsad_err_cost_(mv, mcp) as u32);
            if sad < *best_sad {
                *best_sad = sad;
                if !second_best_mv.is_null() {
                    *second_best_mv = *best_mv;
                }
                *best_mv = mv;
            }
        }
    };

    let mut r = start_row;
    while r <= end_row {
        let mut c = start_col;
        while c <= end_col {
            if step > 1 {
                let mv = FULLPEL_MV {
                    row: (i32::from(start_mv.row) + r) as i16,
                    col: (i32::from(start_mv.col) + c) as i16,
                };
                let sad = sdf(
                    src_buf,
                    src_stride,
                    get_buf_from_fullmv(ref_0, &mv),
                    ref_stride,
                );
                update(sad, mv, &mut best_sad);
            } else if c + 3 <= end_col {
                let mut addrs = [::core::ptr::null::<u8>(); 4];
                for i in 0..4i32 {
                    let mv = FULLPEL_MV {
                        row: (i32::from(start_mv.row) + r) as i16,
                        col: (i32::from(start_mv.col) + c + i) as i16,
                    };
                    addrs[i as usize] = get_buf_from_fullmv(ref_0, &mv);
                }
                let mut sads = [0u32; 4];
                sdx4df.expect("non-null function pointer")(
                    src_buf,
                    src_stride,
                    addrs.as_ptr(),
                    ref_stride,
                    sads.as_mut_ptr(),
                );
                for (i, &sad) in sads.iter().enumerate() {
                    if sad < best_sad {
                        let mv = FULLPEL_MV {
                            row: (i32::from(start_mv.row) + r) as i16,
                            col: (i32::from(start_mv.col) + c + i as i32) as i16,
                        };
                        update(sad, mv, &mut best_sad);
                    }
                }
            } else {
                // Preserve exact upstream `< end_col - c` loop bound.
                for i in 0..(end_col - c) {
                    let mv = FULLPEL_MV {
                        row: (i32::from(start_mv.row) + r) as i16,
                        col: (i32::from(start_mv.col) + c + i) as i16,
                    };
                    let sad = sdf(
                        src_buf,
                        src_stride,
                        get_buf_from_fullmv(ref_0, &mv),
                        ref_stride,
                    );
                    update(sad, mv, &mut best_sad);
                }
            }
            c += col_step;
        }
        r += step;
    }
    best_sad as i32
}

// SAFETY: caller guarantees `ms_params`, `mesh_patterns`, and output pointers are valid.
unsafe fn full_pixel_exhaustive(
    start_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    mesh_patterns: *const MESH_PATTERN,
    cost_list: *mut i32,
    best_mv: *mut FULLPEL_MV,
    mv_stats: *mut FULLPEL_MV_STATS,
    second_best_mv: *mut FULLPEL_MV,
) -> i32 {
    c_assert!(
        (*(&raw const (*ms_params).ms_buffers.second_pred)).is_null(),
        c"!ms_params->ms_buffers.second_pred && \"Mesh search does not support compound mode!\"",
        c"upstream/aom/av1/encoder/mcomp.c",
        1635,
        c"full_pixel_exhaustive"
    );
    *best_mv = start_mv;
    let p0 = *mesh_patterns.add(0);
    let Some((range, interval)) = core::exhaustive_initial_range_interval(
        p0.range,
        p0.interval,
        *best_mv,
        *(&raw const (*ms_params).fine_search_interval) != 0,
    ) else {
        return i32::MAX;
    };
    let mut bestsme = exhaustive_mesh_search(
        *best_mv,
        ms_params,
        range,
        interval,
        best_mv,
        second_best_mv,
    );
    if interval > 1 && range > 7 {
        for i in 1..MAX_MESH_STEP as usize {
            let pat = *mesh_patterns.add(i);
            bestsme = exhaustive_mesh_search(
                *best_mv,
                ms_params,
                pat.range,
                pat.interval,
                best_mv,
                second_best_mv,
            );
            if pat.interval == 1 {
                break;
            }
        }
    }
    if bestsme < i32::MAX {
        bestsme = get_mvpred_var_cost(ms_params, *best_mv, mv_stats);
    }
    if !cost_list.is_null() {
        calc_int_sad_list(
            *best_mv,
            ms_params,
            &mut *cost_list.cast::<[i32; 5]>(),
            false,
        );
    }
    bestsme
}

// SAFETY: caller guarantees `ms_params` is valid and `best_mv` is valid for writes.
pub unsafe extern "C-unwind" fn av1_refining_search_8p_c(
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    start_mv: FULLPEL_MV,
    best_mv: *mut FULLPEL_MV,
) -> i32 {
    let mv_limits = &*(&raw const (*ms_params).mv_limits);
    let mcp = &raw const (*ms_params).mv_cost_params;
    let ref_0 = *(&raw const (*ms_params).ms_buffers.ref_0);
    let (best_sad, mv) = core::refining_search_8p_core(
        start_mv,
        mv_limits,
        |cand| get_mvpred_compound_sad(ms_params, get_buf_from_fullmv(ref_0, &cand)) as u32,
        |cand| mvsad_err_cost_(cand, mcp),
    );
    *best_mv = mv;
    best_sad
}

// SAFETY: caller guarantees `ms_params`, `best_mv`, `best_mv_stats`, and
// optional `cost_list` / `second_best_mv` point to valid encoder structures.
pub unsafe extern "C-unwind" fn av1_full_pixel_search(
    start_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    step_param: i32,
    cost_list: *mut i32,
    best_mv: *mut FULLPEL_MV,
    best_mv_stats: *mut FULLPEL_MV_STATS,
    second_best_mv: *mut FULLPEL_MV,
) -> i32 {
    let bsize = *(&raw const (*ms_params).bsize);
    let search_method = *(&raw const (*ms_params).search_method);
    let is_intra_mode = *(&raw const (*ms_params).is_intra_mode);
    best_mv.cast::<int_mv>().write(int_mv {
        as_int: INVALID_MV as u32,
    });
    if !second_best_mv.is_null() {
        second_best_mv.cast::<int_mv>().write(int_mv {
            as_int: INVALID_MV as u32,
        });
    }
    if !cost_list.is_null() {
        *cost_list.cast::<[i32; 5]>() = [i32::MAX; 5];
    }
    let ref_0 = *(&raw const (*ms_params).ms_buffers.ref_0);
    let search_sites = *(&raw const (*ms_params).search_sites);
    c_assert!(
        *(&raw const (*ref_0).stride) == *(&raw const (*search_sites).stride),
        c"ms_params->ms_buffers.ref->stride == ms_params->search_sites->stride",
        c"upstream/aom/av1/encoder/mcomp.c",
        1793,
        c"av1_full_pixel_search"
    );

    let mut var = if let Some((step, do_init)) =
        core::pattern_search_step_for_method(search_method, step_param)
    {
        run_pattern_search(
            start_mv,
            ms_params,
            step,
            do_init,
            cost_list,
            best_mv,
            best_mv_stats,
        )
    } else if matches!(i32::from(search_method), 0..=3) {
        run_full_pixel_diamond(
            start_mv,
            ms_params,
            step_param,
            cost_list,
            best_mv,
            best_mv_stats,
            second_best_mv,
        )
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

    let run_mesh = core::should_run_mesh_search(
        *(&raw const (*ms_params).run_mesh_search) != 0,
        search_method,
        !(*(&raw const (*ms_params).ms_buffers.second_pred)).is_null(),
        *(&raw const (*ms_params).force_mesh_thresh),
        bsize,
        var,
        is_intra_mode != 0,
        *(&raw const (*ms_params).prune_mesh_search) != 0,
        *(&raw const (*ms_params).mesh_search_mv_diff_threshold),
        start_mv,
        *best_mv,
    );

    let vfp = *(&raw const (*ms_params).vfp);
    if *(&raw const (*ms_params).sdf) != *(&raw const (*vfp).sdf) {
        let src = *(&raw const (*ms_params).ms_buffers.src);
        let src_buf = *(&raw const (*src).buf);
        let src_stride = *(&raw const (*src).stride);
        let ref_stride = *(&raw const (*ref_0).stride);
        let best_addr = get_buf_from_fullmv(ref_0, best_mv);
        let sad = (*(&raw const (*vfp).sdf)).expect("non-null function pointer")(
            src_buf, src_stride, best_addr, ref_stride,
        ) as i32;
        let skip_sad = (*(&raw const (*vfp).sdsf)).expect("non-null function pointer")(
            src_buf, src_stride, best_addr, ref_stride,
        ) as i32;
        if core::should_retry_full_sad(bsize, sad, skip_sad) {
            let mut new_ms_params = *ms_params;
            new_ms_params.sdf = *(&raw const (*vfp).sdf);
            new_ms_params.sdx4df = *(&raw const (*vfp).sdx4df);
            new_ms_params.sdx3df = *(&raw const (*vfp).sdx3df);
            return av1_full_pixel_search(
                start_mv,
                &raw const new_ms_params,
                step_param,
                cost_list,
                best_mv,
                best_mv_stats,
                second_best_mv,
            );
        }
    }

    if run_mesh {
        let mut tmp_mv_ex = FULLPEL_MV { row: 0, col: 0 };
        let mut tmp_mv_stats = FULLPEL_MV_STATS {
            err_cost: 0,
            distortion: 0,
            sse: 0,
        };
        let mesh_patterns = *(&raw const (*ms_params).mesh_patterns[is_intra_mode as usize]);
        let var_ex = full_pixel_exhaustive(
            *best_mv,
            ms_params,
            mesh_patterns,
            cost_list,
            &raw mut tmp_mv_ex,
            &raw mut tmp_mv_stats,
            second_best_mv,
        );
        if var_ex < var {
            var = var_ex;
            *best_mv_stats = tmp_mv_stats;
            *best_mv = tmp_mv_ex;
        }
    }
    var
}

// SAFETY: caller guarantees `cpi`, `xd`, `ms_params`, `intrabc_hash_info`, and
// `best_mv` point to valid encoder structures.
pub unsafe extern "C-unwind" fn av1_intrabc_hash_search(
    cpi: *const AV1_COMP,
    xd: *const MACROBLOCKD,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    intrabc_hash_info: *mut IntraBCHashInfo,
    best_mv: *mut FULLPEL_MV,
) -> i32 {
    if av1_use_hash_me(cpi) == 0 {
        return i32::MAX;
    }
    let bsize = *(&raw const (*ms_params).bsize);
    let bw = i32::from(block_size_wide[bsize as usize]);
    let bh = i32::from(block_size_high[bsize as usize]);
    if bw != bh {
        return i32::MAX;
    }
    let mv_limits = &*(&raw const (*ms_params).mv_limits);
    let src = *(&raw const (*ms_params).ms_buffers.src);
    let mi_row = *(&raw const (*xd).mi_row);
    let mi_col = *(&raw const (*xd).mi_col);
    let x_pos = mi_col * MI_SIZE;
    let y_pos = mi_row * MI_SIZE;
    let mut hash_value1 = 0u32;
    let mut hash_value2 = 0u32;
    let ref_frame_hash = &raw mut (*intrabc_hash_info).intrabc_hash_table;
    av1_get_block_hash_value(
        intrabc_hash_info,
        *(&raw const (*src).buf),
        *(&raw const (*src).stride),
        bw,
        &raw mut hash_value1,
        &raw mut hash_value2,
        is_cur_buf_hbd(xd),
    );
    let mut count = av1_hash_table_count(ref_frame_hash, hash_value1) as i32;
    if count <= 1 {
        return i32::MAX;
    }
    if *(&raw const (*cpi).sf.mv_sf.prune_intrabc_candidate_block_hash_search) != 0 {
        count = count.min(64);
    }
    let cm = &raw const (*cpi).common;
    let seq_params = *(&raw const (*cm).seq_params);
    let mib_size_log2 = *(&raw const (*seq_params).mib_size_log2);
    let mut best_hash_cost = i32::MAX;
    let mut iterator = av1_hash_get_first_iterator(ref_frame_hash, hash_value1);
    for _ in 0..count {
        let ref_block_hash = *aom_iterator_get(&raw mut iterator).cast::<block_hash>();
        if hash_value2 == ref_block_hash.hash_value2 {
            let dr = i32::from(ref_block_hash.y) - y_pos;
            let dc = i32::from(ref_block_hash.x) - x_pos;
            let dv = MV {
                row: (dr * 8) as i16,
                col: (dc * 8) as i16,
            };
            if av1_is_dv_valid(dv, cm, xd, mi_row, mi_col, bsize, mib_size_log2) != 0 {
                let hash_mv = FULLPEL_MV {
                    row: dr as i16,
                    col: dc as i16,
                };
                if core::is_fullmv_in_range(mv_limits, hash_mv) {
                    let mut mv_stats = FULLPEL_MV_STATS {
                        err_cost: 0,
                        distortion: 0,
                        sse: 0,
                    };
                    let ref_cost = get_mvpred_var_cost(ms_params, hash_mv, &raw mut mv_stats);
                    if ref_cost < best_hash_cost {
                        best_hash_cost = ref_cost;
                        *best_mv = hash_mv;
                    }
                }
            }
        }
        aom_iterator_increment(&raw mut iterator);
    }
    best_hash_cost
}

// SAFETY: caller guarantees `ref_0` points to at least
// `(search_size_top + search_size_bottom) + (4 << bwl)` readable `i16` values,
// `src` points to `4 << bwl` readable `i16` values, and `sad` is valid for writes.
pub unsafe extern "C-unwind" fn av1_vector_match(
    ref_0: *const i16,
    src: *const i16,
    bwl: i32,
    search_size_top: i32,
    search_size_bottom: i32,
    full_search: i32,
    sad: *mut i32,
) -> i32 {
    let (best_offset, best_sad) = core::vector_match_core(
        search_size_top,
        search_size_bottom,
        full_search != 0,
        |pos| aom_vector_var_c(ref_0.offset(pos as isize), src, bwl),
    );
    *sad = best_sad;
    best_offset
}

// SAFETY: caller guarantees `cpi`, `x`, `ref_mv`, and `y_sad_zero` are valid
// for integral-projection motion estimation on `bsize`.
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
    let cm = &raw const (*cpi).common;
    let xd = &raw mut (*x).e_mbd;
    let mi = *(*(&raw const (*xd).mi));
    let bw = i32::from(block_size_wide[bsize as usize]);
    let bh = i32::from(block_size_high[bsize as usize]);
    let is_screen = *(&raw const (*cpi).oxcf.tune_cfg.content) == AOM_CONTENT_SCREEN;
    let seq_params = *(&raw const (*cm).seq_params);
    let scroll_superblock = use_larger_search != 0 && bsize == *(&raw const (*seq_params).sb_size);
    let (left, right, top, bottom) = core::int_pro_search_bounds(
        mi_row,
        mi_col,
        bw,
        bh,
        *(&raw const (*cm).width),
        *(&raw const (*cm).height),
        *(&raw const (*cpi).oxcf.border_in_pixels),
        me_search_size_col,
        me_search_size_row,
        scroll_superblock,
        is_var_part != 0,
    );

    let src_stride = *(&raw const (*x).plane[0].src.stride);
    let src_buf = *(&raw const (*x).plane[0].src.buf);
    let best_int_mv = &raw mut (*mi).mv[0];
    let row_norm_factor = i32::from(mi_size_high_log2[bsize as usize]) + 1;
    let col_norm_factor = 3 + (bw >> 5);
    let scaled_ref_frame =
        av1_get_scaled_ref_frame(cpi, i32::from(*(&raw const (*mi).ref_frame[0])));
    let mut backup_yv12 = [buf_2d {
        buf: ::core::ptr::null_mut(),
        buf0: ::core::ptr::null_mut(),
        width: 0,
        height: 0,
        stride: 0,
    }; 3];
    if !scaled_ref_frame.is_null() {
        for i in 0..MAX_MB_PLANE as usize {
            backup_yv12[i] = *(&raw const (*xd).plane[i].pre[0]);
        }
        av1_setup_pre_planes(
            xd,
            0,
            scaled_ref_frame,
            mi_row,
            mi_col,
            ::core::ptr::null(),
            MAX_MB_PLANE,
        );
    }

    let ref_stride = *(&raw const (*xd).plane[0].pre[0].stride);
    let pre_buf = *(&raw const (*xd).plane[0].pre[0].buf);
    let ppi = *(&raw const (*cpi).ppi);
    let sdf = (*(&raw const (*ppi).fn_ptr[bsize as usize].sdf)).expect("non-null function pointer");
    if *(&raw const (*xd).bd) != 8 {
        (*best_int_mv).as_fullmv = kZeroFullMv;
        let best_sad = sdf(src_buf, src_stride, pre_buf, ref_stride);
        if !scaled_ref_frame.is_null() {
            for i in 0..MAX_MB_PLANE as usize {
                *(&raw mut (*xd).plane[i].pre[0]) = backup_yv12[i];
            }
        }
        return best_sad;
    }

    let width_ref_buf = left + right + bw;
    let height_ref_buf = top + bottom + bh;
    let hbuf = aom_malloc((width_ref_buf as usize) * ::core::mem::size_of::<i16>()).cast::<i16>();
    let vbuf = aom_malloc((height_ref_buf as usize) * ::core::mem::size_of::<i16>()).cast::<i16>();
    let src_hbuf = aom_malloc((bw as usize) * ::core::mem::size_of::<i16>()).cast::<i16>();
    let src_vbuf = aom_malloc((bh as usize) * ::core::mem::size_of::<i16>()).cast::<i16>();
    if hbuf.is_null() || vbuf.is_null() || src_hbuf.is_null() || src_vbuf.is_null() {
        aom_free(hbuf.cast());
        aom_free(vbuf.cast());
        aom_free(src_hbuf.cast());
        aom_free(src_vbuf.cast());
        aom_internal_error(
            *(&raw const (*xd).error_info),
            AOM_CODEC_MEM_ERROR,
            c"Failed to allocate hbuf, vbuf, src_hbuf, or src_vbuf".as_ptr(),
        );
    }

    aom_int_pro_row_c(
        hbuf,
        pre_buf.offset(-(left as isize)),
        ref_stride,
        width_ref_buf,
        bh,
        row_norm_factor,
    );
    aom_int_pro_col_c(
        vbuf,
        pre_buf.offset(-((top * ref_stride) as isize)),
        ref_stride,
        bw,
        height_ref_buf,
        col_norm_factor,
    );
    aom_int_pro_row_c(src_hbuf, src_buf, src_stride, bw, bh, row_norm_factor);
    aom_int_pro_col_c(src_vbuf, src_buf, src_stride, bw, bh, col_norm_factor);

    let mut best_sad_col = 0;
    let mut best_sad_row = 0;
    (*best_int_mv).as_fullmv.col = av1_vector_match(
        hbuf,
        src_hbuf,
        i32::from(mi_size_wide_log2[bsize as usize]),
        left,
        right,
        i32::from(is_screen),
        &raw mut best_sad_col,
    ) as i16;
    (*best_int_mv).as_fullmv.row = av1_vector_match(
        vbuf,
        src_vbuf,
        i32::from(mi_size_high_log2[bsize as usize]),
        top,
        bottom,
        i32::from(is_screen),
        &raw mut best_sad_row,
    ) as i16;

    if is_screen {
        if best_sad_col < best_sad_row {
            (*best_int_mv).as_fullmv.row = 0;
        } else {
            (*best_int_mv).as_fullmv.col = 0;
        }
    }
    let mut this_mv = (*best_int_mv).as_fullmv;
    let pre0 = &raw const (*xd).plane[0].pre[0];
    let mut ref_buf = get_buf_from_fullmv(pre0, &this_mv);
    let mut best_sad = sdf(src_buf, src_stride, ref_buf, ref_stride);
    if !is_screen && scroll_superblock {
        if best_sad_col < best_sad_row && best_sad_col < best_sad as i32 {
            (*best_int_mv).as_fullmv.row = 0;
            best_sad = best_sad_col as u32;
        } else if best_sad_row < best_sad_col && best_sad_row < best_sad as i32 {
            (*best_int_mv).as_fullmv.col = 0;
            best_sad = best_sad_row as u32;
        }
    }
    if (*best_int_mv).as_int != 0 {
        let tmp_sad = sdf(src_buf, src_stride, pre_buf, ref_stride);
        *y_sad_zero = tmp_sad;
        if tmp_sad < best_sad {
            (*best_int_mv).as_fullmv = kZeroFullMv;
            this_mv = kZeroFullMv;
            ref_buf = pre_buf;
            best_sad = tmp_sad;
        }
    } else {
        *y_sad_zero = best_sad;
    }

    if !scroll_superblock {
        const SEARCH_POS: [MV; 4] = [
            MV { row: -1, col: 0 },
            MV { row: 0, col: -1 },
            MV { row: 0, col: 1 },
            MV { row: 1, col: 0 },
        ];
        let pos = [
            ref_buf.offset(-(ref_stride as isize)),
            ref_buf.offset(-1),
            ref_buf.offset(1),
            ref_buf.offset(ref_stride as isize),
        ];
        let mut this_sad = [0u32; 4];
        (*(&raw const (*ppi).fn_ptr[bsize as usize].sdx4df)).expect("non-null function pointer")(
            src_buf,
            src_stride,
            pos.as_ptr(),
            ref_stride,
            this_sad.as_mut_ptr(),
        );
        for (idx, &sad_v) in this_sad.iter().enumerate() {
            if sad_v < best_sad {
                best_sad = sad_v;
                (*best_int_mv).as_fullmv = FULLPEL_MV {
                    row: (i32::from(SEARCH_POS[idx].row) + i32::from(this_mv.row)) as i16,
                    col: (i32::from(SEARCH_POS[idx].col) + i32::from(this_mv.col)) as i16,
                };
            }
        }
        this_mv.row =
            (i32::from(this_mv.row) + if this_sad[0] < this_sad[3] { -1 } else { 1 }) as i16;
        this_mv.col =
            (i32::from(this_mv.col) + if this_sad[1] < this_sad[2] { -1 } else { 1 }) as i16;
        let diag_sad = sdf(
            src_buf,
            src_stride,
            get_buf_from_fullmv(pre0, &this_mv),
            ref_stride,
        );
        if best_sad > diag_sad {
            (*best_int_mv).as_fullmv = this_mv;
            best_sad = diag_sad;
        }
    }

    let mut mv_limits = *(&raw const (*x).mv_limits);
    core::set_mv_search_range(&mut mv_limits, *ref_mv);
    clamp_fullmv(&raw mut (*best_int_mv).as_fullmv, &raw const mv_limits);
    convert_fullmv_to_mv(best_int_mv);
    if !scaled_ref_frame.is_null() {
        for i in 0..MAX_MB_PLANE as usize {
            *(&raw mut (*xd).plane[i].pre[0]) = backup_yv12[i];
        }
    }
    aom_free(hbuf.cast());
    aom_free(vbuf.cast());
    aom_free(src_hbuf.cast());
    aom_free(src_vbuf.cast());
    best_sad
}

// SAFETY: caller guarantees `ms_params` has valid OBMC variance/SAD pointers
// and buffers, and `best_mv` is valid for writes.
pub unsafe extern "C-unwind" fn av1_obmc_full_pixel_search(
    start_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    step_param: i32,
    best_mv: *mut FULLPEL_MV,
) -> i32 {
    let vfp = *(&raw const (*ms_params).vfp);
    let mcp = &raw const (*ms_params).mv_cost_params;
    let mv_limits = &*(&raw const (*ms_params).mv_limits);
    let wsrc = *(&raw const (*ms_params).ms_buffers.wsrc);
    let mask = *(&raw const (*ms_params).ms_buffers.obmc_mask);
    let ref_buf = *(&raw const (*ms_params).ms_buffers.ref_0);
    let ref_base = *(&raw const (*ref_buf).buf);
    let ref_stride = *(&raw const (*ref_buf).stride);
    let osdf = (*(&raw const (*vfp).osdf)).expect("non-null function pointer");
    let ovf = (*(&raw const (*vfp).ovf)).expect("non-null function pointer");

    let eval_obmc_var = |mv: FULLPEL_MV| -> i32 {
        let mut unused = 0u32;
        let sub_mv = get_mv_from_fullmv(&mv);
        ovf(
            get_buf_from_fullmv(ref_buf, &mv),
            ref_stride,
            wsrc,
            mask,
            &raw mut unused,
        )
        .wrapping_add(mv_err_cost_(sub_mv, mcp) as u32) as i32
    };

    if *(&raw const (*ms_params).fast_obmc_search) == 0 {
        let cfg = &*(*(&raw const (*ms_params).search_sites));
        let (mut bestsme, mut cur_best, mut n) = core::obmc_diamond_search_core(
            start_mv,
            cfg,
            mv_limits,
            step_param,
            |off| osdf(ref_base.offset(off), ref_stride, wsrc, mask),
            |mv| mvsad_err_cost_(mv, mcp),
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
                let (mut thissme, tmp_mv, next_num00) = core::obmc_diamond_search_core(
                    start_mv,
                    cfg,
                    mv_limits,
                    step_param + n,
                    |off| osdf(ref_base.offset(off), ref_stride, wsrc, mask),
                    |mv| mvsad_err_cost_(mv, mcp),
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
        *best_mv = cur_best;
        bestsme
    } else {
        let clamped = core::clamp_fullmv_val(start_mv, mv_limits);
        let (mut thissme, found_mv) = core::obmc_refining_search_core(
            clamped,
            mv_limits,
            |mv| osdf(get_buf_from_fullmv(ref_buf, &mv), ref_stride, wsrc, mask),
            |mv| mvsad_err_cost_(mv, mcp),
        );
        *best_mv = found_mv;
        if thissme < i32::MAX {
            thissme = eval_obmc_var(found_mv);
        }
        thissme
    }
}

// SAFETY: caller guarantees `var_params` has valid `vfp` and `ms_buffers`, and `sse` is writable.
#[inline]
unsafe fn estimated_pref_error(
    this_mv: MV,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    sse: *mut u32,
) -> i32 {
    let vfp = *(&raw const (*var_params).vfp);
    let ms_buffers = &raw const (*var_params).ms_buffers;
    let src_buf_2d = *(&raw const (*ms_buffers).src);
    let ref_buf_2d = *(&raw const (*ms_buffers).ref_0);
    let src = *(&raw const (*src_buf_2d).buf);
    let src_stride = *(&raw const (*src_buf_2d).stride);
    let ref_0 = get_buf_from_mv(ref_buf_2d, this_mv);
    let ref_stride = *(&raw const (*ref_buf_2d).stride);
    let second_pred = *(&raw const (*ms_buffers).second_pred);
    let mask = *(&raw const (*ms_buffers).mask);
    let subpel_x_q3 = core::get_subpel_part(i32::from(this_mv.col));
    let subpel_y_q3 = core::get_subpel_part(i32::from(this_mv.row));
    if second_pred.is_null() {
        (*(&raw const (*vfp).svf)).expect("non-null function pointer")(
            ref_0,
            ref_stride,
            subpel_x_q3,
            subpel_y_q3,
            src,
            src_stride,
            sse,
        ) as i32
    } else if !mask.is_null() {
        (*(&raw const (*vfp).msvf)).expect("non-null function pointer")(
            ref_0,
            ref_stride,
            subpel_x_q3,
            subpel_y_q3,
            src,
            src_stride,
            second_pred,
            mask,
            *(&raw const (*ms_buffers).mask_stride),
            *(&raw const (*ms_buffers).inv_mask),
            sse,
        ) as i32
    } else {
        (*(&raw const (*vfp).svaf)).expect("non-null function pointer")(
            ref_0,
            ref_stride,
            subpel_x_q3,
            subpel_y_q3,
            src,
            src_stride,
            sse,
            second_pred,
        ) as i32
    }
}

// SAFETY: caller guarantees `xd`, `cm`, `var_params`, and `sse` are valid for
// upsampled subpel prediction error evaluation.
unsafe fn upsampled_pref_error(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    this_mv: MV,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    sse: *mut u32,
) -> i32 {
    let vfp = *(&raw const (*var_params).vfp);
    let subpel_search_type = i32::from(*(&raw const (*var_params).subpel_search_type));
    let ms_buffers = &raw const (*var_params).ms_buffers;
    let src_buf_2d = *(&raw const (*ms_buffers).src);
    let ref_buf_2d = *(&raw const (*ms_buffers).ref_0);
    let src = *(&raw const (*src_buf_2d).buf);
    let src_stride = *(&raw const (*src_buf_2d).stride);
    let ref_0 = get_buf_from_mv(ref_buf_2d, this_mv);
    let ref_stride = *(&raw const (*ref_buf_2d).stride);
    let second_pred = *(&raw const (*ms_buffers).second_pred);
    let mask = *(&raw const (*ms_buffers).mask);
    let mask_stride = *(&raw const (*ms_buffers).mask_stride);
    let invert_mask = *(&raw const (*ms_buffers).inv_mask);
    let w = *(&raw const (*var_params).w);
    let h = *(&raw const (*var_params).h);
    let mi_row = *(&raw const (*xd).mi_row);
    let mi_col = *(&raw const (*xd).mi_col);
    let subpel_x_q3 = core::get_subpel_part(i32::from(this_mv.col));
    let subpel_y_q3 = core::get_subpel_part(i32::from(this_mv.row));
    let vf = (*(&raw const (*vfp).vf)).expect("non-null function pointer");

    if is_cur_buf_hbd(xd) != 0 {
        let pred16 = (*(&raw const (*xd).tmp_upsample_pred)).cast::<u16>();
        let pred8 = convert_to_byteptr_u16(pred16);
        let bd = *(&raw const (*xd).bd);
        if !second_pred.is_null() {
            if !mask.is_null() {
                aom_highbd_comp_mask_upsampled_pred(
                    xd,
                    cm,
                    mi_row,
                    mi_col,
                    &this_mv,
                    pred8,
                    second_pred,
                    w,
                    h,
                    subpel_x_q3,
                    subpel_y_q3,
                    ref_0,
                    ref_stride,
                    mask,
                    mask_stride,
                    invert_mask,
                    bd,
                    subpel_search_type,
                );
            } else {
                aom_highbd_comp_avg_upsampled_pred_c(
                    xd,
                    cm,
                    mi_row,
                    mi_col,
                    &this_mv,
                    pred8,
                    second_pred,
                    w,
                    h,
                    subpel_x_q3,
                    subpel_y_q3,
                    ref_0,
                    ref_stride,
                    bd,
                    subpel_search_type,
                );
            }
        } else {
            aom_highbd_upsampled_pred_c(
                xd,
                cm,
                mi_row,
                mi_col,
                &this_mv,
                pred8,
                w,
                h,
                subpel_x_q3,
                subpel_y_q3,
                ref_0,
                ref_stride,
                bd,
                subpel_search_type,
            );
        }
        vf(pred8, w, src, src_stride, sse) as i32
    } else {
        let pred = *(&raw const (*xd).tmp_upsample_pred);
        if !second_pred.is_null() {
            if !mask.is_null() {
                aom_comp_mask_upsampled_pred(
                    xd,
                    cm,
                    mi_row,
                    mi_col,
                    &this_mv,
                    pred,
                    second_pred,
                    w,
                    h,
                    subpel_x_q3,
                    subpel_y_q3,
                    ref_0,
                    ref_stride,
                    mask,
                    mask_stride,
                    invert_mask,
                    subpel_search_type,
                );
            } else {
                aom_comp_avg_upsampled_pred_c(
                    xd,
                    cm,
                    mi_row,
                    mi_col,
                    &this_mv,
                    pred,
                    second_pred,
                    w,
                    h,
                    subpel_x_q3,
                    subpel_y_q3,
                    ref_0,
                    ref_stride,
                    subpel_search_type,
                );
            }
        } else {
            aom_upsampled_pred_c(
                xd,
                cm,
                mi_row,
                mi_col,
                &this_mv,
                pred,
                w,
                h,
                subpel_x_q3,
                subpel_y_q3,
                ref_0,
                ref_stride,
                subpel_search_type,
            );
        }
        vf(pred, w, src, src_stride, sse) as i32
    }
}

// SAFETY: caller guarantees `xd`, `var_params`, `mv_cost_params`, `sse1`, and
// `distortion` are valid for subpel center error evaluation.
unsafe fn setup_center_error(
    xd: *const MACROBLOCKD,
    bestmv: MV,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    sse1: *mut u32,
    distortion: *mut i32,
) -> u32 {
    let vfp = *(&raw const (*var_params).vfp);
    let w = *(&raw const (*var_params).w);
    let h = *(&raw const (*var_params).h);
    let ms_buffers = &raw const (*var_params).ms_buffers;
    let src_2d = *(&raw const (*ms_buffers).src);
    let ref_2d = *(&raw const (*ms_buffers).ref_0);
    let src = *(&raw const (*src_2d).buf);
    let src_stride = *(&raw const (*src_2d).stride);
    let y = get_buf_from_mv(ref_2d, bestmv);
    let y_stride = *(&raw const (*ref_2d).stride);
    let second_pred = *(&raw const (*ms_buffers).second_pred);
    let mask = *(&raw const (*ms_buffers).mask);
    let mask_stride = *(&raw const (*ms_buffers).mask_stride);
    let invert_mask = *(&raw const (*ms_buffers).inv_mask);
    let vf = (*(&raw const (*vfp).vf)).expect("non-null function pointer");

    let besterr = if !second_pred.is_null() {
        if is_cur_buf_hbd(xd) != 0 {
            let mut comp_pred16 = MaybeUninit::<crate::platform::Aligned16<[u16; 16384]>>::uninit();
            let comp_pred = convert_to_byteptr_u16(comp_pred16.as_mut_ptr().cast::<u16>());
            if !mask.is_null() {
                aom_highbd_comp_mask_pred_c(
                    comp_pred,
                    second_pred,
                    w,
                    h,
                    y,
                    y_stride,
                    mask,
                    mask_stride,
                    invert_mask,
                );
            } else {
                aom_highbd_comp_avg_pred_c(comp_pred, second_pred, w, h, y, y_stride);
            }
            vf(comp_pred, w, src, src_stride, sse1)
        } else {
            let mut comp_pred = MaybeUninit::<crate::platform::Aligned16<[u8; 16384]>>::uninit();
            let comp_ptr = comp_pred.as_mut_ptr().cast::<u8>();
            if !mask.is_null() {
                aom_comp_mask_pred_c(
                    comp_ptr,
                    second_pred,
                    w,
                    h,
                    y,
                    y_stride,
                    mask,
                    mask_stride,
                    invert_mask,
                );
            } else {
                aom_comp_avg_pred_c(comp_ptr, second_pred, w, h, y, y_stride);
            }
            vf(comp_ptr, w, src, src_stride, sse1)
        }
    } else {
        vf(y, y_stride, src, src_stride, sse1)
    };
    *distortion = besterr as i32;
    besterr.wrapping_add(mv_err_cost_(bestmv, mv_cost_params) as u32)
}

// SAFETY: caller guarantees `last_mv_search_list`, if non-null, points to at
// least `iter + 1` initialized `int_mv` entries.
#[inline]
unsafe fn check_repeated_mv_and_update(
    last_mv_search_list: *mut int_mv,
    current_mv: MV,
    iter: i32,
) -> bool {
    if !last_mv_search_list.is_null() {
        let slot = last_mv_search_list.offset(iter as isize);
        let prev = (*slot).as_mv;
        if prev.row == current_mv.row && prev.col == current_mv.col {
            return true;
        }
        (*slot).as_mv = current_mv;
    }
    false
}

// SAFETY: caller guarantees `xd`, `cm`, `ms_params`, `bestmv`, `distortion`,
// `sse1`, and optional `start_mv_stats` / `last_mv_search_list` are valid.
#[allow(clippy::too_many_arguments)]
unsafe fn find_best_sub_pixel_tree_pruned_impl(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    ms_params: *const SUBPEL_MOTION_SEARCH_PARAMS,
    mut start_mv: MV,
    start_mv_stats: *const FULLPEL_MV_STATS,
    bestmv: *mut MV,
    distortion: *mut i32,
    sse1: *mut u32,
    last_mv_search_list: *mut int_mv,
    pruned_more: bool,
) -> i32 {
    let allow_hp = *(&raw const (*ms_params).allow_hp);
    let forced_stop = i32::from(*(&raw const (*ms_params).forced_stop));
    let iters_per_step = *(&raw const (*ms_params).iters_per_step);
    let cost_list = *(&raw const (*ms_params).cost_list);
    let mv_limits = &*(&raw const (*ms_params).mv_limits);
    let mcp = &raw const (*ms_params).mv_cost_params;
    let var_params = &raw const (*ms_params).var_params;

    let mut cur_best_mv = start_mv;
    let mbmi = *(*(&raw const (*xd).mi));
    let sf = if (*mbmi).use_intrabc() != 0 {
        &raw const (*cm).sf_identity
    } else {
        *(&raw const (*xd).block_ref_scale_factors[0])
    };
    let is_scaled = av1_is_scaled(sf) != 0;

    let mut besterr = if !start_mv_stats.is_null() && !is_scaled {
        let st = *start_mv_stats;
        *distortion = st.distortion as i32;
        *sse1 = st.sse;
        st.distortion.wrapping_add(st.err_cost as u32)
    } else if is_scaled {
        let err = upsampled_pref_error(xd, cm, cur_best_mv, var_params, sse1) as u32;
        *distortion = err as i32;
        err.wrapping_add(mv_err_cost_(cur_best_mv, mcp) as u32)
    } else {
        setup_center_error(xd, cur_best_mv, var_params, mcp, sse1, distortion)
    };

    if forced_stop == FULL_PEL as i32 {
        *bestmv = cur_best_mv;
        return besterr as i32;
    }

    let mut iter = 0;
    if check_repeated_mv_and_update(last_mv_search_list, cur_best_mv, iter) {
        *bestmv = cur_best_mv;
        return i32::MAX;
    }
    iter += 1;

    let check_fast = |cand: MV, besterr: &mut u32, cur_best_mv: &mut MV| -> u32 {
        if !core::is_subpelmv_in_range(mv_limits, cand) {
            return i32::MAX as u32;
        }
        let mut sse = 0u32;
        let thismse = if is_scaled {
            upsampled_pref_error(xd, cm, cand, var_params, &raw mut sse)
        } else {
            estimated_pref_error(cand, var_params, &raw mut sse)
        };
        let cost = (mv_err_cost_(cand, mcp) as u32).wrapping_add(thismse as u32);
        if cost < *besterr {
            *besterr = cost;
            *cur_best_mv = cand;
            *distortion = thismse;
            *sse1 = sse;
        }
        cost
    };

    let mut hstep = core::init_subpel_hstep();
    let cl_valid = !cost_list.is_null() && {
        let cl = &*cost_list.cast::<[i32; 5]>();
        cl.iter().all(|&v| v != i32::MAX)
    };
    if cl_valid {
        let cl = &*cost_list.cast::<[i32; 5]>();
        if pruned_more {
            if core::is_cost_list_wellbehaved(cl) {
                let (ir, ic) = core::get_cost_surf_min(cl, 1);
                if ir != 0 || ic != 0 {
                    check_fast(
                        MV {
                            row: (i32::from(start_mv.row) + ir * hstep) as i16,
                            col: (i32::from(start_mv.col) + ic * hstep) as i16,
                        },
                        &mut besterr,
                        &mut cur_best_mv,
                    );
                }
            } else {
                let diag = core::first_level_search(start_mv, hstep, &mut |c| {
                    check_fast(c, &mut besterr, &mut cur_best_mv)
                });
                if iters_per_step > 1 {
                    let best_snapshot = cur_best_mv;
                    core::second_level_fast_search(
                        start_mv,
                        diag,
                        best_snapshot,
                        hstep,
                        &mut |c| check_fast(c, &mut besterr, &mut cur_best_mv),
                    );
                }
            }
        } else {
            for cand in core::subpel_pruned_quadrant_mvs(start_mv, hstep, cl) {
                check_fast(cand, &mut besterr, &mut cur_best_mv);
            }
        }
    } else {
        let diag = core::first_level_search(start_mv, hstep, &mut |c| {
            check_fast(c, &mut besterr, &mut cur_best_mv)
        });
        if iters_per_step > 1 {
            let best_snapshot = cur_best_mv;
            core::second_level_fast_search(start_mv, diag, best_snapshot, hstep, &mut |c| {
                check_fast(c, &mut besterr, &mut cur_best_mv)
            });
        }
    }

    if forced_stop < HALF_PEL as i32 {
        if check_repeated_mv_and_update(last_mv_search_list, cur_best_mv, iter) {
            *bestmv = cur_best_mv;
            return i32::MAX;
        }
        iter += 1;
        hstep >>= 1;
        start_mv = cur_best_mv;
        let diag = core::first_level_search(start_mv, hstep, &mut |c| {
            check_fast(c, &mut besterr, &mut cur_best_mv)
        });
        if iters_per_step > 1 {
            let best_snapshot = cur_best_mv;
            core::second_level_fast_search(start_mv, diag, best_snapshot, hstep, &mut |c| {
                check_fast(c, &mut besterr, &mut cur_best_mv)
            });
        }
    }
    if allow_hp != 0 && forced_stop == EIGHTH_PEL as i32 {
        if check_repeated_mv_and_update(last_mv_search_list, cur_best_mv, iter) {
            *bestmv = cur_best_mv;
            return i32::MAX;
        }
        hstep >>= 1;
        start_mv = cur_best_mv;
        let diag = core::first_level_search(start_mv, hstep, &mut |c| {
            check_fast(c, &mut besterr, &mut cur_best_mv)
        });
        if iters_per_step > 1 {
            let best_snapshot = cur_best_mv;
            core::second_level_fast_search(start_mv, diag, best_snapshot, hstep, &mut |c| {
                check_fast(c, &mut besterr, &mut cur_best_mv)
            });
        }
    }

    *bestmv = cur_best_mv;
    besterr as i32
}

// SAFETY: caller guarantees `xd`, `cm`, `ms_params`, `bestmv`, `distortion`,
// `sse1`, and optional `start_mv_stats` / `last_mv_search_list` are valid.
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
    find_best_sub_pixel_tree_pruned_impl(
        xd,
        cm,
        ms_params,
        start_mv,
        start_mv_stats,
        bestmv,
        distortion,
        sse1,
        last_mv_search_list,
        true,
    )
}

// SAFETY: caller guarantees `xd`, `cm`, `ms_params`, `bestmv`, `distortion`,
// `sse1`, and optional `start_mv_stats` / `last_mv_search_list` are valid.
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
    find_best_sub_pixel_tree_pruned_impl(
        xd,
        cm,
        ms_params,
        start_mv,
        start_mv_stats,
        bestmv,
        distortion,
        sse1,
        last_mv_search_list,
        false,
    )
}

// SAFETY: caller guarantees `xd`, `cm`, `ms_params`, `bestmv`, `distortion`,
// `sse1`, and optional `start_mv_stats` / `last_mv_search_list` are valid.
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
    let allow_hp = *(&raw const (*ms_params).allow_hp);
    let forced_stop = i32::from(*(&raw const (*ms_params).forced_stop));
    let iters_per_step = *(&raw const (*ms_params).iters_per_step);
    let mcp = &raw const (*ms_params).mv_cost_params;
    let var_params = &raw const (*ms_params).var_params;
    let subpel_search_type = i32::from(*(&raw const (*var_params).subpel_search_type));
    let mv_limits = &*(&raw const (*ms_params).mv_limits);
    let round = core::subpel_rounds(forced_stop, allow_hp);

    let mut cur_best_mv = start_mv;
    let mbmi = *(*(&raw const (*xd).mi));
    let sf = if (*mbmi).use_intrabc() != 0 {
        &raw const (*cm).sf_identity
    } else {
        *(&raw const (*xd).block_ref_scale_factors[0])
    };
    let is_scaled = av1_is_scaled(sf) != 0;
    let use_upsampled = subpel_search_type > USE_2_TAPS as i32;

    let mut besterr = if !start_mv_stats.is_null() && !is_scaled {
        let st = *start_mv_stats;
        *distortion = st.distortion as i32;
        *sse1 = st.sse;
        st.distortion.wrapping_add(st.err_cost as u32)
    } else if use_upsampled {
        let err = upsampled_pref_error(xd, cm, cur_best_mv, var_params, sse1) as u32;
        *distortion = err as i32;
        err.wrapping_add(mv_err_cost_(cur_best_mv, mcp) as u32)
    } else {
        setup_center_error(xd, cur_best_mv, var_params, mcp, sse1, distortion)
    };

    if round == 0 {
        *bestmv = cur_best_mv;
        return besterr as i32;
    }

    let mut hstep = core::init_subpel_hstep();
    for iter in 0..round {
        let iter_center_mv = cur_best_mv;
        if check_repeated_mv_and_update(last_mv_search_list, iter_center_mv, iter) {
            *bestmv = cur_best_mv;
            return i32::MAX;
        }
        let check_cand = |cand: MV, besterr: &mut u32, cur_best_mv: &mut MV| -> (u32, bool) {
            if !core::is_subpelmv_in_range(mv_limits, cand) {
                return (i32::MAX as u32, false);
            }
            let mut sse = 0u32;
            let thismse = if use_upsampled || is_scaled {
                upsampled_pref_error(xd, cm, cand, var_params, &raw mut sse)
            } else {
                estimated_pref_error(cand, var_params, &raw mut sse)
            };
            let cost = (mv_err_cost_(cand, mcp) as u32).wrapping_add(thismse as u32);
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
        let diag_step = core::first_level_search(iter_center_mv, hstep, &mut |c| {
            check_cand(c, &mut besterr, &mut cur_best_mv).0
        });
        if (iter_center_mv.row != cur_best_mv.row || iter_center_mv.col != cur_best_mv.col)
            && iters_per_step > 1
        {
            let best_snapshot = cur_best_mv;
            core::second_level_v2_search(
                iter_center_mv,
                diag_step,
                best_snapshot,
                2854,
                c"second_level_check_v2",
                &mut |c| check_cand(c, &mut besterr, &mut cur_best_mv).1,
            );
        }
        hstep >>= 1;
    }

    *bestmv = cur_best_mv;
    besterr as i32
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
    let allow_hp = *(&raw const (*ms_params).allow_hp);
    let mv_limits = *(&raw const (*ms_params).mv_limits);
    *bestmv = MV {
        row: mv_limits.row_max as i16,
        col: mv_limits.col_max as i16,
    };
    lower_mv_precision(bestmv, allow_hp, 0);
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
    let allow_hp = *(&raw const (*ms_params).allow_hp);
    let mv_limits = *(&raw const (*ms_params).mv_limits);
    *bestmv = MV {
        row: mv_limits.row_min as i16,
        col: mv_limits.col_min as i16,
    };
    lower_mv_precision(bestmv, allow_hp, 0);
    *distortion = 0;
    *sse1 = 0;
    0
}

// SAFETY: caller guarantees `xd`, `cm`, `ms_params`, `pts0`, and `pts_inref0`
// (`total_samples * 2` entries each, `<= 16`) are valid for warped MV refinement.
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
    let mbmi = *(*(&raw const (*xd).mi));
    let info = &core::WARP_SEARCH_INFO[search_method as usize];
    let best_mv = &raw mut (*mbmi).mv[0].as_mv;
    let mut best_wm_params = *(&raw const (*mbmi).wm_params);
    let mut best_num_proj_ref = i32::from(*(&raw const (*mbmi).num_proj_ref));
    let mv_limits = &*(&raw const (*ms_params).mv_limits);
    let mv_shift = i32::from(*(&raw const (*ms_params).allow_hp) == 0);
    c_assert!(
        core::is_subpelmv_in_range(mv_limits, *best_mv),
        c"av1_is_subpelmv_in_range(mv_limits, *best_mv)",
        c"upstream/aom/av1/encoder/mcomp.c",
        3553,
        c"av1_refine_warped_mv"
    );

    let mi_row = *(&raw const (*xd).mi_row);
    let mi_col = *(&raw const (*xd).mi_col);
    let src_2d = *(&raw const (*ms_params).var_params.ms_buffers.src);
    let src = *(&raw const (*src_2d).buf);
    let src_stride = *(&raw const (*src_2d).stride);
    let vfp = *(&raw const (*ms_params).var_params.vfp);
    let vf = (*(&raw const (*vfp).vf)).expect("non-null function pointer");
    let mcp = &raw const (*ms_params).mv_cost_params;

    let compute_cost = |mv: MV| -> u32 {
        let mut sse = 0u32;
        av1_enc_build_inter_predictor(
            cm,
            xd,
            mi_row,
            mi_col,
            ::core::ptr::null(),
            bsize,
            AOM_PLANE_Y,
            AOM_PLANE_Y,
        );
        let mse = vf(
            *(&raw const (*xd).plane[0].dst.buf),
            *(&raw const (*xd).plane[0].dst.stride),
            src,
            src_stride,
            &raw mut sse,
        );
        mse.wrapping_add(mv_err_cost_(mv, mcp) as u32)
    };

    let mut bestmse = compute_cost(*best_mv);
    let mut pts = [0i32; 16];
    let mut pts_inref = [0i32; 16];
    let copy_len = (total_samples * 2) as usize;
    let pts0_slice = ::core::slice::from_raw_parts(pts0, copy_len);
    let pts_inref0_slice = ::core::slice::from_raw_parts(pts_inref0, copy_len);
    let mut valid_neighbors = u8::MAX;

    for _ in 0..num_iterations {
        let mut best_idx = -1i32;
        for idx in 0..info.num_neighbors as usize {
            if (valid_neighbors & (1u8 << idx)) == 0 {
                continue;
            }
            let nb = info.neighbors[idx];
            let mut this_mv = MV {
                row: (i32::from((*best_mv).row) + i32::from(nb.row) * (1 << mv_shift)) as i16,
                col: (i32::from((*best_mv).col) + i32::from(nb.col) * (1 << mv_shift)) as i16,
            };
            if core::is_subpelmv_in_range(mv_limits, this_mv) {
                pts[..copy_len].copy_from_slice(pts0_slice);
                pts_inref[..copy_len].copy_from_slice(pts_inref0_slice);
                if total_samples > 1 {
                    *(&raw mut (*mbmi).num_proj_ref) = av1_selectSamples(
                        &raw mut this_mv,
                        pts.as_mut_ptr(),
                        pts_inref.as_mut_ptr(),
                        total_samples,
                        bsize,
                    );
                }
                if av1_find_projection(
                    i32::from(*(&raw const (*mbmi).num_proj_ref)),
                    pts.as_mut_ptr(),
                    pts_inref.as_mut_ptr(),
                    bsize,
                    i32::from(this_mv.row),
                    i32::from(this_mv.col),
                    &raw mut (*mbmi).wm_params,
                    mi_row,
                    mi_col,
                ) == 0
                {
                    let thismse = compute_cost(this_mv);
                    if thismse < bestmse {
                        best_idx = idx as i32;
                        best_wm_params = *(&raw const (*mbmi).wm_params);
                        best_num_proj_ref = i32::from(*(&raw const (*mbmi).num_proj_ref));
                        bestmse = thismse;
                    }
                }
            }
        }
        if best_idx == -1 {
            break;
        }
        let nb = info.neighbors[best_idx as usize];
        (*best_mv).row = (i32::from((*best_mv).row) + i32::from(nb.row) * (1 << mv_shift)) as i16;
        (*best_mv).col = (i32::from((*best_mv).col) + i32::from(nb.col) * (1 << mv_shift)) as i16;
        valid_neighbors = info.neighbor_mask[best_idx as usize];
    }
    *(&raw mut (*mbmi).wm_params) = best_wm_params;
    *(&raw mut (*mbmi).num_proj_ref) = best_num_proj_ref as u8;
    bestmse
}

// SAFETY: caller guarantees `xd`, `cm`, `ms_params`, `bestmv`, `distortion`,
// and `sse1` are valid for OBMC subpel motion search.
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
    let allow_hp = *(&raw const (*ms_params).allow_hp);
    let forced_stop = i32::from(*(&raw const (*ms_params).forced_stop));
    let iters_per_step = *(&raw const (*ms_params).iters_per_step);
    let mcp = &raw const (*ms_params).mv_cost_params;
    let var_params = &raw const (*ms_params).var_params;
    let subpel_search_type = i32::from(*(&raw const (*var_params).subpel_search_type));
    let mv_limits = &*(&raw const (*ms_params).mv_limits);
    let round = core::subpel_rounds(forced_stop, allow_hp);
    let use_upsampled = subpel_search_type != USE_2_TAPS_ORIG as i32;

    let vfp = *(&raw const (*var_params).vfp);
    let w = *(&raw const (*var_params).w);
    let h = *(&raw const (*var_params).h);
    let wsrc = *(&raw const (*var_params).ms_buffers.wsrc);
    let mask = *(&raw const (*var_params).ms_buffers.obmc_mask);
    let ref_2d = *(&raw const (*var_params).ms_buffers.ref_0);
    let ref_stride = *(&raw const (*ref_2d).stride);
    let mi_row = *(&raw const (*xd).mi_row);
    let mi_col = *(&raw const (*xd).mi_col);
    let is_hbd = is_cur_buf_hbd(xd) != 0;
    let bd = *(&raw const (*xd).bd);

    let eval_upsampled = |cand: MV, sse: *mut u32| -> i32 {
        let ref_0 = get_buf_from_mv(ref_2d, cand);
        let sub_x = core::get_subpel_part(i32::from(cand.col));
        let sub_y = core::get_subpel_part(i32::from(cand.row));
        let ovf = (*(&raw const (*vfp).ovf)).expect("non-null function pointer");
        if is_hbd {
            let pred8 =
                convert_to_byteptr_u16((*(&raw const (*xd).tmp_upsample_pred)).cast::<u16>());
            aom_highbd_upsampled_pred_c(
                xd,
                cm,
                mi_row,
                mi_col,
                &cand,
                pred8,
                w,
                h,
                sub_x,
                sub_y,
                ref_0,
                ref_stride,
                bd,
                subpel_search_type,
            );
            ovf(pred8, w, wsrc, mask, sse) as i32
        } else {
            let pred = *(&raw const (*xd).tmp_upsample_pred);
            aom_upsampled_pred_c(
                xd,
                cm,
                mi_row,
                mi_col,
                &cand,
                pred,
                w,
                h,
                sub_x,
                sub_y,
                ref_0,
                ref_stride,
                subpel_search_type,
            );
            ovf(pred, w, wsrc, mask, sse) as i32
        }
    };

    let mut cur_best_mv = start_mv;
    let mut besterr = if use_upsampled {
        let err = eval_upsampled(cur_best_mv, sse1) as u32;
        *distortion = err as i32;
        err.wrapping_add(mv_err_cost_(cur_best_mv, mcp) as u32)
    } else {
        let ovf = (*(&raw const (*vfp).ovf)).expect("non-null function pointer");
        let err = ovf(*(&raw const (*ref_2d).buf), ref_stride, wsrc, mask, sse1);
        *distortion = err as i32;
        err.wrapping_add(mv_err_cost_(cur_best_mv, mcp) as u32)
    };

    let check_cand = |cand: MV, besterr: &mut u32, cur_best_mv: &mut MV| -> (u32, bool) {
        if !core::is_subpelmv_in_range(mv_limits, cand) {
            return (i32::MAX as u32, false);
        }
        let mut sse = 0u32;
        let (thismse, mv_cost_v) = if use_upsampled {
            (
                eval_upsampled(cand, &raw mut sse),
                mv_err_cost_(cand, mcp) as u32,
            )
        } else {
            let ref_0 = get_buf_from_mv(ref_2d, cand);
            let sub_x = core::get_subpel_part(i32::from(cand.col));
            let sub_y = core::get_subpel_part(i32::from(cand.row));
            let mse = (*(&raw const (*vfp).osvf)).expect("non-null function pointer")(
                ref_0,
                ref_stride,
                sub_x,
                sub_y,
                wsrc,
                mask,
                &raw mut sse,
            ) as i32;
            (mse, estimate_obmc_mvcost(cand, mcp) as u32)
        };
        let cost = mv_cost_v.wrapping_add(thismse as u32);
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

    let mut hstep = core::init_subpel_hstep();
    for _ in 0..round {
        let iter_center_mv = cur_best_mv;
        let diag_step = core::first_level_search(iter_center_mv, hstep, &mut |c| {
            check_cand(c, &mut besterr, &mut cur_best_mv).0
        });
        if (iter_center_mv.row != cur_best_mv.row || iter_center_mv.col != cur_best_mv.col)
            && iters_per_step > 1
        {
            let best_snapshot = cur_best_mv;
            core::second_level_v2_search(
                iter_center_mv,
                diag_step,
                best_snapshot,
                3866,
                c"obmc_second_level_check_v2",
                &mut |c| check_cand(c, &mut besterr, &mut cur_best_mv).1,
            );
        }
        hstep >>= 1;
    }

    *bestmv = cur_best_mv;
    besterr as i32
}

// SAFETY: caller guarantees `mv_cost_params`, `vfp`, `src`, and `pre` are valid.
pub unsafe extern "C-unwind" fn av1_get_mvpred_sse(
    mv_cost_params: *const MV_COST_PARAMS,
    best_mv: FULLPEL_MV,
    vfp: *const aom_variance_fn_ptr_t,
    src: *const buf_2d,
    pre: *const buf_2d,
) -> i32 {
    let mv = get_mv_from_fullmv(&best_mv);
    let mut sse = 0u32;
    let _var = (*(&raw const (*vfp).vf)).expect("non-null function pointer")(
        *(&raw const (*src).buf),
        *(&raw const (*src).stride),
        get_buf_from_fullmv(pre, &best_mv),
        *(&raw const (*pre).stride),
        &raw mut sse,
    );
    sse.wrapping_add(mv_err_cost_(mv, mv_cost_params) as u32) as i32
}

// SAFETY: caller guarantees `ss_cfg_buf` points to an array of
// `NUM_DISTINCT_SEARCH_METHODS` writable `search_site_config` entries.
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
    av1_init_motion_compensation[search_method as usize].expect("non-null function pointer")(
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
    let (col_min, col_max) =
        core::set_mv_col_limits(*(&raw const (*mi_params).mi_cols), mi_col, mi_width, border);
    *(&raw mut (*mv_limits).col_min) = col_min;
    *(&raw mut (*mv_limits).col_max) = col_max;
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
    let (row_min, row_max) = core::set_mv_row_limits(
        *(&raw const (*mi_params).mi_rows),
        mi_row,
        mi_height,
        border,
    );
    *(&raw mut (*mv_limits).row_min) = row_min;
    *(&raw mut (*mv_limits).row_max) = row_max;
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
}
