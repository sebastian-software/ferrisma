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

// Ported from upstream/aom/av1/encoder/nonrd_pickmode.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use core::mem::MaybeUninit;
use core::ptr;

use crate::aom_dsp::aom_convolve::aom_convolve_copy_c;
use crate::aom_dsp::aom_dsp_rtcd::{aom_get_var_sse_sum_16x16_dual, aom_get_var_sse_sum_8x8_quad};
use crate::av1::common::av1_common_int::get_ref_scale_factors_const;
use crate::av1::common::blockd::{
    av1_above_block_mode, av1_allow_palette, av1_left_block_mode, compound_ref0_mode,
    compound_ref1_mode, get_plane_block_size, have_nearmv_in_inter_mode, is_comp_ref_allowed,
    is_cur_buf_hbd, is_inter_compound_mode, is_inter_mode, motion_mode_allowed,
};
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, intra_mode_context, max_txsize_lookup, mi_size_wide_log2,
    size_group_lookup, tx_mode_to_biggest_tx_size, txsize_to_bsize,
};
use crate::av1::common::convolve::get_conv_params;
use crate::av1::common::filter::{av1_broadcast_interp_filter, av1_unswitchable_filter};
use crate::av1::common::mv::core::{
    get_fullmv_from_mv as safe_get_fullmv_from_mv, get_mv_from_fullmv as safe_get_mv_from_fullmv,
};
use crate::av1::common::mvref_common::{
    av1_drl_ctx, av1_findSamples, av1_find_mv_refs, av1_find_ref_dv, av1_is_dv_valid,
    av1_mode_context_analyzer, av1_selectSamples,
};
use crate::av1::common::pred_common::{
    av1_get_comp_reference_type_context, av1_get_intra_inter_context, av1_get_skip_txfm_context,
};
use crate::av1::common::reconinter::{init_inter_block_params, init_subpel_params};
use crate::av1::common::scale::av1_is_scaled;
use crate::av1::common::warped_motion::av1_find_projection;
use crate::av1::encoder::aq_cyclicrefresh::cyclic_refresh_segment_id_boosted;
use crate::av1::encoder::av1_noise_estimate::av1_noise_estimate_extract_level;
use crate::av1::encoder::encodemb::av1_foreach_transformed_block_in_plane;
use crate::av1::encoder::encodemv::{av1_find_best_ref_mvs_from_stack, av1_get_ref_mv};
use crate::av1::encoder::encoder::{
    cond_cost_list, get_chessboard_index, get_ref_frame_yv12_buf, set_ref_ptrs,
};
use crate::av1::encoder::intra_mode_search::av1_search_palette_mode_luma;
use crate::av1::encoder::mcomp::{
    av1_find_best_sub_pixel_tree_pruned_more, av1_full_pixel_search, av1_int_pro_motion_estimation,
    av1_intrabc_hash_search, av1_make_default_fullpel_ms_params, av1_make_default_subpel_ms_params,
    av1_mv_bit_cost, av1_refine_warped_mv, av1_set_ms_to_intra_mode, get_buf_from_fullmv,
};
use crate::av1::encoder::model_rd::model_rd_with_curvfit;
use crate::av1::encoder::motion_search_facade::{
    av1_get_default_mv_search_method, av1_get_search_site_config,
};
use crate::av1::encoder::nonrd_opt::{
    av1_block_yrd, av1_block_yrd_idtx, av1_estimate_block_intra, av1_estimate_intra_mode,
    av1_model_rd_for_sb_uv, b_height_log2_lookup, b_width_log2_lookup, find_predictors,
    get_model_rd_flag, init_estimate_block_intra_args, intra_mode_list, mode_idx,
    prune_palette_testing_inter,
};
use crate::av1::encoder::rd::{
    av1_get_scaled_ref_frame, av1_get_switchable_rate, av1_setup_pred_block, mode_offset,
    rd_less_than_thresh,
};
use crate::av1::encoder::rdopt_utils::{av1_copy_usable_ref_mv_stack_and_weight, is_mode_intra};
use crate::av1::encoder::reconinter_enc::{
    av1_enc_build_inter_predictor, av1_enc_build_inter_predictor_y_nonrd,
};
use crate::av1::encoder::types::*;
use crate::av1::encoder::var_based_part::{
    av1_get_force_skip_low_temp_var, av1_get_force_skip_low_temp_var_small_sb,
};
use crate::platform::c_assert;
use crate::types::*;

#[forbid(unsafe_code)]
mod core_impl {
    use super::*;

    pub(super) const REF_MODE_SET: [REF_MODE; 12] = [
        REF_MODE {
            ref_frame: LAST_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: LAST_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: LAST_FRAME as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: LAST_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: GOLDEN_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: GOLDEN_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: GOLDEN_FRAME as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: GOLDEN_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: ALTREF_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: ALTREF_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: ALTREF_FRAME as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: ALTREF_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as PREDICTION_MODE,
        },
    ];

    pub(super) const REF_MODE_SET_FULL: [REF_MODE; 28] = [
        REF_MODE {
            ref_frame: LAST_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: LAST_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: LAST_FRAME as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: LAST_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: GOLDEN_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: GOLDEN_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: GOLDEN_FRAME as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: GOLDEN_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: ALTREF_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: ALTREF_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: ALTREF_FRAME as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: ALTREF_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: LAST2_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: LAST2_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: LAST2_FRAME as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: LAST2_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: LAST3_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: LAST3_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: LAST3_FRAME as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: LAST3_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: BWDREF_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: BWDREF_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: BWDREF_FRAME as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: BWDREF_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: ALTREF2_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: ALTREF2_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: ALTREF2_FRAME as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as PREDICTION_MODE,
        },
        REF_MODE {
            ref_frame: ALTREF2_FRAME as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as PREDICTION_MODE,
        },
    ];

    pub(super) const COMP_REF_MODE_SET: [COMP_REF_MODE; 6] = [
        COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as MV_REFERENCE_FRAME,
            ],
            pred_mode: GLOBAL_GLOBALMV as PREDICTION_MODE,
        },
        COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as MV_REFERENCE_FRAME,
            ],
            pred_mode: NEAREST_NEARESTMV as PREDICTION_MODE,
        },
        COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as MV_REFERENCE_FRAME,
                LAST2_FRAME as MV_REFERENCE_FRAME,
            ],
            pred_mode: GLOBAL_GLOBALMV as PREDICTION_MODE,
        },
        COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as MV_REFERENCE_FRAME,
                LAST2_FRAME as MV_REFERENCE_FRAME,
            ],
            pred_mode: NEAREST_NEARESTMV as PREDICTION_MODE,
        },
        COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as MV_REFERENCE_FRAME,
                ALTREF_FRAME as MV_REFERENCE_FRAME,
            ],
            pred_mode: GLOBAL_GLOBALMV as PREDICTION_MODE,
        },
        COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as MV_REFERENCE_FRAME,
                ALTREF_FRAME as MV_REFERENCE_FRAME,
            ],
            pred_mode: NEAREST_NEARESTMV as PREDICTION_MODE,
        },
    ];

    pub(super) const COMP_REF_MODE_SET_FULL: [COMP_REF_MODE; 10] = [
        COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as MV_REFERENCE_FRAME,
            ],
            pred_mode: GLOBAL_GLOBALMV as PREDICTION_MODE,
        },
        COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as MV_REFERENCE_FRAME,
            ],
            pred_mode: NEAREST_NEARESTMV as PREDICTION_MODE,
        },
        COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as MV_REFERENCE_FRAME,
                LAST2_FRAME as MV_REFERENCE_FRAME,
            ],
            pred_mode: GLOBAL_GLOBALMV as PREDICTION_MODE,
        },
        COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as MV_REFERENCE_FRAME,
                LAST2_FRAME as MV_REFERENCE_FRAME,
            ],
            pred_mode: NEAREST_NEARESTMV as PREDICTION_MODE,
        },
        COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as MV_REFERENCE_FRAME,
                ALTREF_FRAME as MV_REFERENCE_FRAME,
            ],
            pred_mode: GLOBAL_GLOBALMV as PREDICTION_MODE,
        },
        COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as MV_REFERENCE_FRAME,
                ALTREF_FRAME as MV_REFERENCE_FRAME,
            ],
            pred_mode: NEAREST_NEARESTMV as PREDICTION_MODE,
        },
        COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as MV_REFERENCE_FRAME,
                BWDREF_FRAME as MV_REFERENCE_FRAME,
            ],
            pred_mode: GLOBAL_GLOBALMV as PREDICTION_MODE,
        },
        COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as MV_REFERENCE_FRAME,
                BWDREF_FRAME as MV_REFERENCE_FRAME,
            ],
            pred_mode: NEAREST_NEARESTMV as PREDICTION_MODE,
        },
        COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as MV_REFERENCE_FRAME,
            ],
            pred_mode: GLOBAL_GLOBALMV as PREDICTION_MODE,
        },
        COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as MV_REFERENCE_FRAME,
            ],
            pred_mode: NEAREST_NEARESTMV as PREDICTION_MODE,
        },
    ];

    pub(super) const FILTERS_REF_SET: [InterpFilters; 9] = [
        InterpFilters {
            y_filter: EIGHTTAP_REGULAR as u16,
            x_filter: EIGHTTAP_REGULAR as u16,
        },
        InterpFilters {
            y_filter: EIGHTTAP_SMOOTH as u16,
            x_filter: EIGHTTAP_SMOOTH as u16,
        },
        InterpFilters {
            y_filter: EIGHTTAP_REGULAR as u16,
            x_filter: EIGHTTAP_SMOOTH as u16,
        },
        InterpFilters {
            y_filter: EIGHTTAP_SMOOTH as u16,
            x_filter: EIGHTTAP_REGULAR as u16,
        },
        InterpFilters {
            y_filter: MULTITAP_SHARP as u16,
            x_filter: MULTITAP_SHARP as u16,
        },
        InterpFilters {
            y_filter: EIGHTTAP_REGULAR as u16,
            x_filter: MULTITAP_SHARP as u16,
        },
        InterpFilters {
            y_filter: MULTITAP_SHARP as u16,
            x_filter: EIGHTTAP_REGULAR as u16,
        },
        InterpFilters {
            y_filter: EIGHTTAP_SMOOTH as u16,
            x_filter: MULTITAP_SHARP as u16,
        },
        InterpFilters {
            y_filter: MULTITAP_SHARP as u16,
            x_filter: EIGHTTAP_SMOOTH as u16,
        },
    ];

    pub(super) const INTRABC_MISS_OFFSETS: [(i32, i32); 12] = [
        (-1, 0),
        (1, 0),
        (0, -1),
        (0, 1),
        (-2, 0),
        (2, 0),
        (0, -2),
        (0, 2),
        (-1, -1),
        (-1, 1),
        (1, -1),
        (1, 1),
    ];

    #[derive(Copy, Clone, Default, Debug, PartialEq, Eq)]
    pub(super) struct SafeMv {
        pub(super) as_int: u32,
        pub(super) row: i16,
        pub(super) col: i16,
    }

    impl SafeMv {
        #[inline(always)]
        pub(super) fn is_subpel(self) -> bool {
            (self.row as i32 & 0x7) != 0 || (self.col as i32 & 0x7) != 0
        }

        #[inline(always)]
        pub(super) fn manhattan_abs(self) -> i32 {
            (self.row as i32).wrapping_abs() + (self.col as i32).wrapping_abs()
        }
    }

    #[inline(always)]
    pub(super) fn rdcost_calc(rate: i32, dist: i64, rdmult: i32) -> i64 {
        ((rate as i64 * rdmult as i64 + (1 << 9 >> 1) as i64) >> 9)
            + dist * (1 << RDDIV_BITS) as i64
    }

    #[inline(always)]
    pub(super) fn invalid_rd_stats() -> RD_STATS {
        RD_STATS {
            rate: i32::MAX,
            zero_rate: 0,
            dist: i64::MAX,
            rdcost: i64::MAX,
            sse: i64::MAX,
            skip_txfm: 0,
        }
    }

    #[inline(always)]
    pub(super) fn early_term_inter_search_with_sse(
        early_term_idx: i32,
        bsize: BLOCK_SIZE,
        this_sse: i64,
        best_sse: i64,
        this_mode: PREDICTION_MODE,
    ) -> i32 {
        const EARLY_TERM_THRESH: [[f64; 4]; 4] = [
            [0.65f64, 0.65f64, 0.65f64, 0.7f64],
            [0.6f64, 0.65f64, 0.85f64, 0.9f64],
            [0.5f64, 0.5f64, 0.55f64, 0.6f64],
            [0.6f64, 0.75f64, 0.85f64, 0.85f64],
        ];
        const EARLY_TERM_THRESH_NEWMV_NEARESTMV: [f64; 4] = [0.3f64, 0.3f64, 0.3f64, 0.3f64];
        let size_group = size_group_lookup[bsize as usize] as i32;
        c_assert!(
            size_group < 4,
            c"size_group < 4",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            48,
            c"early_term_inter_search_with_sse"
        );
        c_assert!(
            early_term_idx > 0 && early_term_idx < EARLY_TERM_INDICES as i32,
            c"(early_term_idx > 0) && (early_term_idx < EARLY_TERM_INDICES)",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            49,
            c"early_term_inter_search_with_sse"
        );
        let threshold = if early_term_idx == EARLY_TERM_IDX_4 as i32
            && (this_mode as i32 == NEWMV as i32 || this_mode as i32 == NEARESTMV as i32)
        {
            EARLY_TERM_THRESH_NEWMV_NEARESTMV[size_group as usize]
        } else {
            EARLY_TERM_THRESH[(early_term_idx - 1) as usize][size_group as usize]
        };
        if early_term_idx > 0 && threshold * this_sse as f64 > best_sse as f64 {
            1
        } else {
            0
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn subpel_select(
        frame_lowmotion: i32,
        reduce_mv_pel_precision_highmotion: i32,
        reduce_mv_pel_precision_lowcomplex: i32,
        subpel_force_stop: SUBPEL_FORCE_STOP,
        width: i32,
        height: i32,
        qindex: i32,
        source_sad_nonrd: u32,
        source_variance: u32,
        bsize: BLOCK_SIZE,
        fullmv: FULLPEL_MV,
        ref_mv: MV,
        start_mv: FULLPEL_MV,
        fullpel_performed_well: bool,
    ) -> SUBPEL_FORCE_STOP {
        if reduce_mv_pel_precision_highmotion >= 3 {
            let is_low_resoln = width * height <= 320 * 240;
            let mut mv_thresh = if bsize as i32 > BLOCK_32X32 as i32 {
                2
            } else if bsize as i32 > BLOCK_16X16 as i32 {
                4
            } else {
                6
            };
            if frame_lowmotion > 0 && frame_lowmotion < 40 {
                mv_thresh = 12;
            }
            if is_low_resoln {
                mv_thresh >>= 1;
            }
            if (fullmv.row as i32).wrapping_abs() >= mv_thresh
                || (fullmv.col as i32).wrapping_abs() >= mv_thresh
            {
                return HALF_PEL as SUBPEL_FORCE_STOP;
            }
        } else if reduce_mv_pel_precision_highmotion >= 1 {
            const TH_VALS: [[i32; 3]; 2] = [[4, 8, 10], [4, 6, 8]];
            let th_idx = reduce_mv_pel_precision_highmotion - 1;
            c_assert!(
                (0..2).contains(&th_idx),
                c"th_idx >= 0 && th_idx < 2",
                c"upstream/aom/av1/encoder/nonrd_pickmode.c",
                124,
                c"subpel_select"
            );
            let mv_thresh = if frame_lowmotion > 0 && frame_lowmotion < 40 {
                12
            } else if bsize as i32 >= BLOCK_32X32 as i32 {
                TH_VALS[th_idx as usize][0]
            } else if bsize as i32 >= BLOCK_16X16 as i32 {
                TH_VALS[th_idx as usize][1]
            } else {
                TH_VALS[th_idx as usize][2]
            };
            let abs_r = (fullmv.row as i32).wrapping_abs();
            let abs_c = (fullmv.col as i32).wrapping_abs();
            if abs_r >= (mv_thresh << 1) || abs_c >= (mv_thresh << 1) {
                return FULL_PEL as SUBPEL_FORCE_STOP;
            } else if abs_r >= mv_thresh || abs_c >= mv_thresh {
                return HALF_PEL as SUBPEL_FORCE_STOP;
            }
        }
        if reduce_mv_pel_precision_lowcomplex >= 2 {
            let qband = qindex >> (QINDEX_BITS - 2);
            c_assert!(
                qband < 4,
                c"qband < 4",
                c"upstream/aom/av1/encoder/nonrd_pickmode.c",
                142,
                c"subpel_select"
            );
            if source_sad_nonrd <= kVeryLowSad as u32
                && bsize as i32 > BLOCK_16X16 as i32
                && qband != 0
            {
                if source_variance < 500 {
                    return FULL_PEL as SUBPEL_FORCE_STOP;
                } else if source_variance < 5000 {
                    return HALF_PEL as SUBPEL_FORCE_STOP;
                }
            }
        } else if reduce_mv_pel_precision_lowcomplex >= 1
            && fullpel_performed_well
            && ref_mv.row == 0
            && ref_mv.col == 0
            && start_mv.row == 0
            && start_mv.col == 0
        {
            return HALF_PEL as SUBPEL_FORCE_STOP;
        }
        subpel_force_stop
    }

    #[inline(always)]
    pub(super) fn use_aggressive_subpel_search_method(
        qindex: i32,
        source_sad_nonrd: u32,
        source_variance: u32,
        use_adaptive_subpel_search: bool,
        fullpel_performed_well: bool,
    ) -> bool {
        if !use_adaptive_subpel_search {
            return false;
        }
        let qband = qindex >> (QINDEX_BITS - 2);
        c_assert!(
            qband < 4,
            c"qband < 4",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            163,
            c"use_aggressive_subpel_search_method"
        );
        qband > 0
            && (fullpel_performed_well
                || source_sad_nonrd <= kLowSad as u32
                || source_variance < 100)
    }

    #[inline(always)]
    pub(super) fn fullpel_performed_well(bsize: BLOCK_SIZE, full_var_rd: u32) -> bool {
        (bsize as i32 == BLOCK_64X64 as i32 && full_var_rd.wrapping_mul(40) < (62267 * 7) as u32)
            || (bsize as i32 == BLOCK_32X32 as i32 && full_var_rd.wrapping_mul(8) < 42380)
            || (bsize as i32 == BLOCK_16X16 as i32 && full_var_rd.wrapping_mul(8) < 10127)
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn estimate_single_ref_frame_costs(
        seg_ref_active: bool,
        intra_inter_cost: [i32; 2],
        comp_ref_type_cost_1: i32,
        add_comp_ref_cost: bool,
        single_ref_cost_0: &[[i32; 2]; 6],
        is_one_pass_rt_lag: bool,
    ) -> [u32; 8] {
        let mut ref_costs_single = [0u32; 8];
        if seg_ref_active {
            return ref_costs_single;
        }
        ref_costs_single[INTRA_FRAME as usize] = intra_inter_cost[0] as u32;
        let mut base_cost = intra_inter_cost[1] as u32;
        if add_comp_ref_cost {
            base_cost = base_cost.wrapping_add(comp_ref_type_cost_1 as u32);
        }
        let c00 = single_ref_cost_0[0][0] as u32;
        let c01 = single_ref_cost_0[0][1] as u32;
        let c10 = single_ref_cost_0[1][0] as u32;
        let c20 = single_ref_cost_0[2][0] as u32;

        ref_costs_single[LAST_FRAME as usize] = base_cost.wrapping_add(c00);
        ref_costs_single[GOLDEN_FRAME as usize] = base_cost.wrapping_add(c01).wrapping_add(c10);
        ref_costs_single[ALTREF_FRAME as usize] = base_cost.wrapping_add(c01).wrapping_add(c20);
        if is_one_pass_rt_lag {
            ref_costs_single[LAST2_FRAME as usize] = base_cost.wrapping_add(c00);
            ref_costs_single[LAST3_FRAME as usize] = base_cost.wrapping_add(c00);
            ref_costs_single[BWDREF_FRAME as usize] = base_cost.wrapping_add(c01).wrapping_add(c10);
            ref_costs_single[ALTREF2_FRAME as usize] =
                base_cost.wrapping_add(c01).wrapping_add(c20);
        }
        ref_costs_single
    }

    #[inline(always)]
    pub(super) fn should_force_skip(
        tx_mode_search_type: TX_MODE,
        tx_size_level_based_on_qstep: i32,
        dequant_ac: i16,
        bd: i32,
        sse: u32,
        source_variance: u32,
        color_sensitivity: [u8; 2],
    ) -> bool {
        if tx_mode_search_type as i32 == TX_MODE_SELECT as i32 && tx_size_level_based_on_qstep >= 2
        {
            let qstep = (dequant_ac as i32) >> (bd - 5);
            let qstep_sq = (qstep * qstep) as u32;
            sse < qstep_sq
                && source_variance < qstep_sq
                && color_sensitivity[0] == 0
                && color_sensitivity[1] == 0
        } else {
            false
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn calculate_tx_size(
        tx_mode_search_type: TX_MODE,
        tx_size_level_based_on_qstep: i32,
        qindex: i32,
        dequant_ac: i16,
        bd: i32,
        bsize: BLOCK_SIZE,
        var: u32,
        sse: u32,
        source_variance: u32,
        color_sensitivity: [u8; 2],
        aq_mode: AQ_MODE,
        segment_id: i32,
        force_skip: &mut i32,
    ) -> TX_SIZE {
        let max_tx = max_txsize_lookup[bsize as usize] as i32;
        let biggest_tx = tx_mode_to_biggest_tx_size[tx_mode_search_type as usize] as i32;
        let mut tx_size: TX_SIZE = if tx_mode_search_type as i32 == TX_MODE_SELECT as i32 {
            let mut multiplier: i32 = 8;
            let mut var_thresh: u32 = 0;
            let mut is_high_var: u32 = 1;
            if tx_size_level_based_on_qstep != 0 {
                let qband = qindex >> (QINDEX_BITS - 2);
                const MULT: [i32; 4] = [8, 7, 6, 5];
                c_assert!(
                    qband < 4,
                    c"qband < 4",
                    c"upstream/aom/av1/encoder/nonrd_pickmode.c",
                    464,
                    c"calculate_tx_size"
                );
                multiplier = MULT[qband as usize];
                let qstep = (dequant_ac as i32) >> (bd - 5);
                let qstep_sq = (qstep * qstep) as u32;
                var_thresh = qstep_sq.wrapping_mul(2);
                if tx_size_level_based_on_qstep >= 2 {
                    if sse < qstep_sq
                        && source_variance < qstep_sq
                        && color_sensitivity[0] == 0
                        && color_sensitivity[1] == 0
                    {
                        *force_skip = 1;
                    }
                    is_high_var = u32::from(var >= var_thresh);
                }
            }
            let mut ts = if sse > (var.wrapping_mul(multiplier as u32) >> 2) || var < var_thresh {
                max_tx.min(biggest_tx) as TX_SIZE
            } else {
                TX_8X8 as TX_SIZE
            };
            if aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
                && cyclic_refresh_segment_id_boosted(segment_id) != 0
                && is_high_var != 0
            {
                ts = TX_8X8 as TX_SIZE;
            } else if ts as i32 > TX_16X16 as i32 {
                ts = TX_16X16 as TX_SIZE;
            }
            ts
        } else {
            max_tx.min(biggest_tx) as TX_SIZE
        };
        if tx_mode_search_type as i32 != ONLY_4X4 as i32 && bsize as i32 > BLOCK_32X32 as i32 {
            tx_size = TX_16X16 as TX_SIZE;
        }
        (tx_size as i32).min(TX_16X16 as i32) as TX_SIZE
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn calculate_variance(
        bw: i32,
        bh: i32,
        tx_size: TX_SIZE,
        sse_i: &[u32],
        sum_i: &[i32],
        var_o: &mut [u32],
        sse_o: &mut [u32],
        sum_o: &mut [i32],
    ) {
        let unit_size = txsize_to_bsize[tx_size as usize];
        let uw = b_width_log2_lookup[unit_size as usize] as i32;
        let uh = b_height_log2_lookup[unit_size as usize] as i32;
        let nw = (1usize) << (bw - uw);
        let nh = (1usize) << (bh - uh);
        let shift = uw + uh + 6;
        let mut k = 0usize;
        let mut row = 0usize;
        while row < nh {
            let mut col = 0usize;
            while col < nw {
                let r0 = row * nw + col;
                let r1 = (row + 1) * nw + col;
                let s_sse = sse_i[r0]
                    .wrapping_add(sse_i[r0 + 1])
                    .wrapping_add(sse_i[r1])
                    .wrapping_add(sse_i[r1 + 1]);
                let s_sum = sum_i[r0] + sum_i[r0 + 1] + sum_i[r1] + sum_i[r1 + 1];
                sse_o[k] = s_sse;
                sum_o[k] = s_sum;
                var_o[k] = s_sse.wrapping_sub(((s_sum as i64 * s_sum as i64) >> shift) as u32);
                k += 1;
                col += 2;
            }
            row += 2;
        }
    }

    #[inline(always)]
    pub(super) fn ac_thr_factor(speed: i32, width: i32, height: i32, norm_sum: i32) -> i32 {
        if speed >= 8 && norm_sum < 5 {
            if width <= 640 && height <= 480 {
                return 4;
            } else {
                return 2;
            }
        }
        1
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn check_luma_ac_dc_skip(
        dc_quant: u32,
        ac_quant: u32,
        bw: i32,
        bh: i32,
        speed: i32,
        width: i32,
        height: i32,
        content: u32,
        increase_source_sad_thresh: i32,
        source_sad_nonrd: u32,
        sse_tx: &[u32],
        var_tx: &[u32],
        sum: i32,
        var: u32,
        sse: u32,
    ) -> bool {
        let mut dc_thr = (dc_quant.wrapping_mul(dc_quant) >> 6) as i64;
        let mut ac_thr = (ac_quant.wrapping_mul(ac_quant) >> 6) as i64;
        let norm_sum = sum.wrapping_abs() >> (bw + bh);
        ac_thr *= ac_thr_factor(speed, width, height, norm_sum) as i64;
        if increase_source_sad_thresh != 0 {
            dc_thr <<= 1;
            ac_thr <<= 2;
        }
        if width * height >= 1280 * 720
            && content != AOM_CONTENT_SCREEN as u32
            && source_sad_nonrd > kLowSad as u32
            && (sse >> (bw + bh)) > 1000
        {
            dc_thr >>= 4;
            ac_thr >>= 4;
        }
        for (&v, &s) in var_tx.iter().zip(sse_tx.iter()) {
            if !((v as i64) < ac_thr || var == 0) {
                return false;
            }
            if !((s.wrapping_sub(v) as i64) < dc_thr || sse == var) {
                return false;
            }
        }
        true
    }

    #[inline(always)]
    pub(super) fn check_uv_plane_skip(
        increase_source_sad_thresh: i32,
        dc_quant: i16,
        ac_quant: i16,
        var_uv: u32,
        sse_uv: u32,
    ) -> bool {
        let shift_ac = if increase_source_sad_thresh != 0 {
            5
        } else {
            3
        };
        let shift_dc = if increase_source_sad_thresh != 0 {
            4
        } else {
            3
        };
        let uv_dc_thr = ((dc_quant as i32 * dc_quant as i32) >> shift_dc) as i64;
        let uv_ac_thr = ((ac_quant as i32 * ac_quant as i32) >> shift_ac) as i64;
        ((var_uv as i64) < uv_ac_thr || var_uv == 0)
            && ((sse_uv.wrapping_sub(var_uv) as i64) < uv_dc_thr || sse_uv == var_uv)
    }

    #[inline(always)]
    pub(super) fn get_drl_cost<F>(
        this_mode: PREDICTION_MODE,
        ref_mv_idx: i32,
        ref_mv_count: u8,
        drl_mode_cost0: &[[i32; 2]; 3],
        mut drl_ctx_at: F,
    ) -> i32
    where
        F: FnMut(i32) -> u8,
    {
        let mut cost: i32 = 0;
        if this_mode as i32 == NEWMV as i32 || this_mode as i32 == NEW_NEWMV as i32 {
            for idx in 0..2 {
                if ref_mv_count as i32 > idx + 1 {
                    let drl_ctx = drl_ctx_at(idx);
                    cost += drl_mode_cost0[drl_ctx as usize][usize::from(ref_mv_idx != idx)];
                    if ref_mv_idx == idx {
                        return cost;
                    }
                }
            }
            return cost;
        }
        if have_nearmv_in_inter_mode(this_mode) != 0 {
            for idx in 1..3 {
                if ref_mv_count as i32 > idx + 1 {
                    let drl_ctx = drl_ctx_at(idx);
                    cost += drl_mode_cost0[drl_ctx as usize][usize::from(ref_mv_idx != idx - 1)];
                    if ref_mv_idx == idx - 1 {
                        return cost;
                    }
                }
            }
            return cost;
        }
        cost
    }

    #[inline(always)]
    pub(super) fn cost_mv_ref(
        inter_compound_mode_cost: &[[i32; 8]; 8],
        newmv_mode_cost: &[[i32; 2]; 6],
        zeromv_mode_cost: &[[i32; 2]; 2],
        refmv_mode_cost: &[[i32; 2]; 6],
        mode: PREDICTION_MODE,
        mode_context: i16,
    ) -> i32 {
        if is_inter_compound_mode(mode) != 0 {
            return inter_compound_mode_cost[mode_context as usize]
                [(mode as i32 - NEAREST_NEARESTMV as i32) as u8 as usize];
        }
        let mut mode_ctx = (mode_context as i32 & NEWMV_CTX_MASK) as i16;
        c_assert!(
            is_inter_mode(mode) != 0,
            c"is_inter_mode(mode)",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            970,
            c"cost_mv_ref"
        );
        if mode as i32 == NEWMV as i32 {
            newmv_mode_cost[mode_ctx as usize][0]
        } else {
            let mut mode_cost = newmv_mode_cost[mode_ctx as usize][1];
            mode_ctx = ((mode_context as i32 >> GLOBALMV_OFFSET) & GLOBALMV_CTX_MASK) as i16;
            if mode as i32 == GLOBALMV as i32 {
                mode_cost += zeromv_mode_cost[mode_ctx as usize][0];
                mode_cost
            } else {
                mode_cost += zeromv_mode_cost[mode_ctx as usize][1];
                mode_ctx = ((mode_context as i32 >> REFMV_OFFSET) & REFMV_CTX_MASK) as i16;
                mode_cost
                    + refmv_mode_cost[mode_ctx as usize]
                        [usize::from(mode as i32 != NEARESTMV as i32)]
            }
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn newmv_diff_bias(
        above_mv: Option<(i32, i32)>,
        left_mv: Option<(i32, i32)>,
        this_mode: PREDICTION_MODE,
        rdcost: i64,
        bsize: BLOCK_SIZE,
        mv_row: i32,
        mv_col: i32,
        speed: i32,
        spatial_variance: u32,
        source_sad_nonrd: u32,
    ) -> i64 {
        if this_mode as i32 == NEWMV as i32 {
            if bsize as i32 >= BLOCK_64X64 as i32
                && source_sad_nonrd != kHighSad as u32
                && spatial_variance < 300
                && !(-16..=16).contains(&mv_row)
                || (bsize as i32 >= BLOCK_64X64 as i32
                    && source_sad_nonrd != kHighSad as u32
                    && spatial_variance < 300
                    && !(-16..=16).contains(&mv_col))
            {
                return rdcost << 2;
            }
            let (al_mv_average_row, al_mv_average_col) = match (above_mv, left_mv) {
                (Some((ar, ac)), Some((lr, lc))) => ((ar + lr + 1) >> 1, (ac + lc + 1) >> 1),
                (Some((ar, ac)), None) => (ar, ac),
                (None, Some((lr, lc))) => (lr, lc),
                (None, None) => (0, 0),
            };
            let row_diff = al_mv_average_row - mv_row;
            let col_diff = al_mv_average_col - mv_col;
            if !(-80..=80).contains(&row_diff) || !(-80..=80).contains(&col_diff) {
                if bsize as i32 >= BLOCK_32X32 as i32 {
                    return rdcost << 1;
                } else {
                    return (5 * rdcost) >> 2;
                }
            }
        } else if speed >= 8
            && spatial_variance < 150
            && (!(-64..=64).contains(&mv_row) || !(-64..=64).contains(&mv_col))
        {
            return (5 * rdcost) >> 2;
        }
        rdcost
    }

    #[inline(always)]
    pub(super) fn update_thresh_freq_fact(
        thresh_freq_fact: &mut [[i32; MAX_MODES as usize]; BLOCK_SIZES_ALL as usize],
        adaptive_rd_thresh: i32,
        bsize: BLOCK_SIZE,
        ref_frame: MV_REFERENCE_FRAME,
        best_mode_idx: THR_MODES,
        mode: PREDICTION_MODE,
    ) {
        let thr_mode_idx = mode_idx[ref_frame as usize][mode_offset(mode) as usize];
        let min_size = (bsize as i32 - 3).max(BLOCK_4X4 as i32);
        let max_size = (bsize as i32 + 6).min(BLOCK_128X128 as i32);
        let cap = adaptive_rd_thresh * ((1 << 5) << 1);
        let mut bs = min_size;
        while bs <= max_size {
            let freq_fact = &mut thresh_freq_fact[bs as usize][thr_mode_idx as usize];
            if thr_mode_idx == best_mode_idx {
                *freq_fact -= *freq_fact >> 4;
            } else {
                *freq_fact = (*freq_fact + 1).min(cap);
            }
            bs += 3;
        }
    }

    #[inline(always)]
    pub(super) fn should_prune_intra_modes_using_neighbors(
        up_available: bool,
        left_available: bool,
        enable_intra_mode_pruning_using_neighbors: bool,
        this_mode: PREDICTION_MODE,
        above_mode: PREDICTION_MODE,
        left_mode: PREDICTION_MODE,
    ) -> bool {
        if !enable_intra_mode_pruning_using_neighbors || this_mode as i32 == DC_PRED as i32 {
            return false;
        }
        up_available && this_mode != above_mode && left_available && this_mode != left_mode
    }

    #[inline(always)]
    pub(super) fn select_intra_tx_size(
        bsize: BLOCK_SIZE,
        tx_mode_search_type: TX_MODE,
        base_qindex: i32,
        source_variance: u32,
        mi_row: i32,
        mi_col: i32,
    ) -> TX_SIZE {
        let mut tx_size = (max_txsize_lookup[bsize as usize] as i32)
            .min(tx_mode_to_biggest_tx_size[tx_mode_search_type as usize] as i32)
            as TX_SIZE;
        if base_qindex > 150
            && source_variance == 0
            && (mi_row == 0 || mi_col == 0)
            && tx_size as i32 > TX_16X16 as i32
        {
            tx_size = TX_16X16 as TX_SIZE;
        }
        tx_size
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pick_intra_mode_loop_core<F>(
        source_variance: u32,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        prune_h_pred: bool,
        enable_neighbor_pruning: bool,
        up_available: bool,
        left_available: bool,
        above_mode: PREDICTION_MODE,
        left_mode: PREDICTION_MODE,
        flat_blocks_screen: bool,
        bmode_costs: &[i32; 13],
        skip_txfm_cost: [i32; 2],
        rdmult: i32,
        mut eval_mode: F,
    ) -> (RD_STATS, PREDICTION_MODE)
    where
        F: FnMut(PREDICTION_MODE) -> (RD_STATS, i32),
    {
        let mut best_rdc = invalid_rd_stats();
        let mut best_mode = DC_PRED as PREDICTION_MODE;
        let mut allow_skip_nondc = true;

        for &this_mode in &intra_mode_list[..RTC_INTRA_MODES as usize] {
            if source_variance == 0
                && mi_col == 0
                && mi_row == 0
                && bsize as i32 >= BLOCK_32X32 as i32
                && this_mode as i32 > 0
            {
                continue;
            }
            if prune_h_pred
                && this_mode as i32 == H_PRED as i32
                && best_mode as i32 == V_PRED as i32
                && allow_skip_nondc
            {
                continue;
            }
            if should_prune_intra_modes_using_neighbors(
                up_available,
                left_available,
                enable_neighbor_pruning,
                this_mode,
                above_mode,
                left_mode,
            ) {
                if (this_mode as i32 == V_PRED as i32 || this_mode as i32 == H_PRED as i32)
                    && source_variance <= 50
                    && allow_skip_nondc
                {
                    continue;
                }
                if best_mode as i32 == DC_PRED as i32
                    && this_mode as i32 == SMOOTH_PRED as i32
                    && allow_skip_nondc
                {
                    continue;
                }
            }
            let (mut this_rdc, skippable) = eval_mode(this_mode);
            if this_rdc.rate == i32::MAX {
                continue;
            }
            if skippable != 0 {
                this_rdc.rate = skip_txfm_cost[1];
            } else {
                this_rdc.rate += skip_txfm_cost[0];
            }
            this_rdc.rate += bmode_costs[this_mode as usize];
            this_rdc.rdcost = rdcost_calc(this_rdc.rate, this_rdc.dist, rdmult);
            if this_rdc.rdcost < best_rdc.rdcost {
                best_rdc = this_rdc;
                best_mode = this_mode;
            }
            if this_mode as i32 == DC_PRED as i32
                && flat_blocks_screen
                && skippable != 0
                && this_rdc.dist > 0
            {
                allow_skip_nondc = false;
            }
        }
        (best_rdc, best_mode)
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn should_try_palette_intra(
        enable_palette: bool,
        allow_screen_content_tools: i32,
        bsize: BLOCK_SIZE,
        prune_palette_search_nonrd: i32,
        prune_mode_based_on_sad: bool,
        best_sad: u32,
        source_variance: u32,
    ) -> (bool, i32) {
        let thresh_sad: u32 = if prune_palette_search_nonrd > 1 {
            100
        } else {
            20
        };
        let best_sad_norm = best_sad
            >> (b_width_log2_lookup[bsize as usize] as i32
                + b_height_log2_lookup[bsize as usize] as i32);
        let mut try_palette =
            enable_palette && av1_allow_palette(allow_screen_content_tools, bsize) != 0;
        if prune_palette_search_nonrd > 0 {
            let prune = (!prune_mode_based_on_sad || best_sad_norm > thresh_sad)
                && bsize as i32 <= BLOCK_16X16 as i32
                && source_variance > 200;
            try_palette &= prune;
        }
        let color_palette_thresh = if best_sad_norm < 500 { 32 } else { 64 };
        (try_palette, color_palette_thresh)
    }

    #[inline(always)]
    pub(super) fn should_try_intrabc_intra(
        rt_use_intrabc: i32,
        allow_intrabc: bool,
        bsize: BLOCK_SIZE,
        rt_prune_intrabc_nonrd: i32,
        palette_selected: bool,
    ) -> bool {
        rt_use_intrabc != 0
            && allow_intrabc
            && bsize as i32 <= BLOCK_16X16 as i32
            && (rt_prune_intrabc_nonrd == 0 || palette_selected)
    }

    #[inline(always)]
    pub(super) fn intrabc_miss_probe_core<F>(
        miss_mode: i32,
        start_mv: FULLPEL_MV,
        limits: FullMvLimits,
        mut eval_cand: F,
    ) -> (i32, FULLPEL_MV)
    where
        F: FnMut(FULLPEL_MV) -> Option<i32>,
    {
        let mut bestsme = i32::MAX;
        let mut best_mv = FULLPEL_MV { row: 0, col: 0 };
        let in_limits = |mv: FULLPEL_MV| {
            (mv.col as i32) >= limits.col_min
                && (mv.col as i32) <= limits.col_max
                && (mv.row as i32) >= limits.row_min
                && (mv.row as i32) <= limits.row_max
        };
        if in_limits(start_mv) {
            if let Some(cost) = eval_cand(start_mv) {
                best_mv = start_mv;
                bestsme = cost;
            }
        }
        if miss_mode == 2 {
            for &(dr, dc) in &INTRABC_MISS_OFFSETS {
                let probe_mv = FULLPEL_MV {
                    row: (start_mv.row as i32 + dr) as i16,
                    col: (start_mv.col as i32 + dc) as i16,
                };
                if in_limits(probe_mv) {
                    if let Some(cost) = eval_cand(probe_mv) {
                        if cost < bestsme {
                            bestsme = cost;
                            best_mv = probe_mv;
                        }
                    }
                }
            }
        }
        (bestsme, best_mv)
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn search_filter_ref_core<S, Eval, OnNewBest>(
        disable_dual_filter: i32,
        rdmult: i32,
        state: &mut S,
        mut eval_filter: Eval,
        mut on_new_best: OnNewBest,
    ) -> (i32, RD_STATS, TX_SIZE, i32, u32)
    where
        Eval: FnMut(&mut S, InterpFilters) -> (RD_STATS, TX_SIZE, i32, u32),
        OnNewBest: FnMut(&mut S),
    {
        let dim_factor = if disable_dual_filter == 0 {
            FILTER_SEARCH_SIZE
        } else {
            1
        };
        let mut pf_rd_stats = [RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        }; 4];
        let mut pf_tx_size = [0 as TX_SIZE; 4];
        let mut best_skip = 0i32;
        let mut best_early_term = 0i32;
        let mut best_cost = i64::MAX;
        let mut best_filter_index = -1i32;
        let mut best_var = u32::MAX;

        for filter_idx in 0..(FILTER_SEARCH_SIZE * FILTER_SEARCH_SIZE) {
            let f = FILTERS_REF_SET[filter_idx as usize];
            if disable_dual_filter != 0 && f.x_filter != f.y_filter {
                continue;
            }
            let (stats, tx_size, early_term, curr_var) = eval_filter(state, f);
            pf_rd_stats[filter_idx as usize] = stats;
            pf_tx_size[filter_idx as usize] = tx_size;
            let cost = rdcost_calc(stats.rate, stats.dist, rdmult);
            if cost < best_cost {
                best_var = curr_var;
                best_filter_index = filter_idx;
                best_cost = cost;
                best_skip = stats.skip_txfm as i32;
                best_early_term = early_term;
                on_new_best(state);
            }
        }
        c_assert!(
            best_filter_index >= 0 && best_filter_index < dim_factor * 2,
            c"best_filter_index >= 0 && best_filter_index < dim_factor * FILTER_SEARCH_SIZE",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            1272,
            c"search_filter_ref"
        );
        let mut out_stats = pf_rd_stats[best_filter_index as usize];
        out_stats.skip_txfm = u8::from(best_skip != 0 || best_early_term != 0);
        (
            best_filter_index,
            out_stats,
            pf_tx_size[best_filter_index as usize],
            best_early_term,
            best_var,
        )
    }

    #[derive(Copy, Clone, Debug)]
    pub(super) struct RefMaskInput {
        pub(super) set_ref_frame_config: i32,
        pub(super) use_nonrd_altref_frame: i32,
        pub(super) ref_frame_flags: i32,
        pub(super) frames_since_golden: i32,
        pub(super) gf_temporal_ref: i32,
        pub(super) short_circuit_low_temp_var: i32,
        pub(super) nonrd_prune_ref_frame_search: i32,
        pub(super) force_zeromv_skip_for_blk: i32,
        pub(super) bsize: BLOCK_SIZE,
        pub(super) seg_ref_frame: Option<i32>,
        pub(super) content: u32,
        pub(super) source_variance: u32,
        pub(super) source_sad_nonrd: u32,
        pub(super) color_sensitivity_sb_g: [u8; 2],
        pub(super) color_sensitivity_sb_alt: [u8; 2],
        pub(super) pred_mv_sad_last: i32,
        pub(super) width: i32,
        pub(super) height: i32,
        pub(super) svc_spatial_layer_id: i32,
        pub(super) svc_golden_matches_superframe: bool,
    }

    #[inline(always)]
    pub(super) fn compute_ref_frame_use_mask<F>(
        inp: &RefMaskInput,
        use_ref_frame: &mut [i32; 8],
        force_skip_low_temp_var: &mut i32,
        get_low_temp_var: F,
    ) where
        F: FnOnce() -> i32,
    {
        let mut use_alt_ref_frame =
            i32::from(inp.set_ref_frame_config != 0 || inp.use_nonrd_altref_frame != 0);
        let mut use_golden_ref_frame = 1i32;
        let mut use_last_ref_frame = 1i32;

        if inp.set_ref_frame_config != 0 && (inp.ref_frame_flags & AOM_LAST_FLAG as i32) == 0 {
            use_last_ref_frame = 0;
        }
        if inp.set_ref_frame_config == 0
            && use_last_ref_frame != 0
            && inp.frames_since_golden == 0
            && inp.gf_temporal_ref != 0
        {
            use_golden_ref_frame = 0;
        }
        if use_last_ref_frame != 0
            && inp.short_circuit_low_temp_var != 0
            && inp.nonrd_prune_ref_frame_search != 0
        {
            *force_skip_low_temp_var = get_low_temp_var();
            if *force_skip_low_temp_var != 0 {
                use_golden_ref_frame = 0;
                use_alt_ref_frame = 0;
            }
        }
        if use_last_ref_frame != 0
            && (inp.nonrd_prune_ref_frame_search > 2
                || inp.force_zeromv_skip_for_blk != 0
                || (inp.nonrd_prune_ref_frame_search > 1 && inp.bsize as i32 > BLOCK_64X64 as i32))
        {
            use_golden_ref_frame = 0;
            use_alt_ref_frame = 0;
        }
        if let Some(seg_rf) = inp.seg_ref_frame {
            if seg_rf == GOLDEN_FRAME as i32 {
                use_ref_frame[GOLDEN_FRAME as usize] = 1;
                use_ref_frame[ALTREF_FRAME as usize] = 0;
                return;
            } else if seg_rf == ALTREF_FRAME as i32 {
                use_ref_frame[GOLDEN_FRAME as usize] = 0;
                use_ref_frame[ALTREF_FRAME as usize] = 1;
                return;
            }
        }
        if use_last_ref_frame != 0
            && ((inp.content == AOM_CONTENT_SCREEN as u32 && inp.nonrd_prune_ref_frame_search != 0)
                || (inp.source_variance < 200 && inp.source_sad_nonrd >= kLowSad as u32))
        {
            if inp.color_sensitivity_sb_g[0] == 1 || inp.color_sensitivity_sb_g[1] == 1 {
                use_golden_ref_frame = 0;
            }
            if inp.color_sensitivity_sb_alt[0] == 1 || inp.color_sensitivity_sb_alt[1] == 1 {
                use_alt_ref_frame = 0;
            }
        }
        if inp.content != AOM_CONTENT_SCREEN as u32
            && (inp.ref_frame_flags & AOM_LAST_FLAG as i32) != 0
            && use_golden_ref_frame == 0
            && use_alt_ref_frame == 0
            && inp.pred_mv_sad_last != i32::MAX
            && inp.nonrd_prune_ref_frame_search > 2
            && inp.color_sensitivity_sb_g[0] == 0
            && inp.color_sensitivity_sb_g[1] == 0
        {
            let thr = if inp.width * inp.height > RESOLUTION_288P {
                100
            } else {
                150
            };
            let pred = inp.pred_mv_sad_last
                >> (b_width_log2_lookup[inp.bsize as usize] as i32
                    + b_height_log2_lookup[inp.bsize as usize] as i32);
            if pred > thr {
                use_golden_ref_frame = 1;
            }
        }
        if (inp.ref_frame_flags & AOM_ALT_FLAG as i32) == 0 {
            use_alt_ref_frame = 0;
        }
        if (inp.ref_frame_flags & AOM_GOLD_FLAG as i32) == 0 {
            use_golden_ref_frame = 0;
        }
        if inp.svc_spatial_layer_id > 0
            && (inp.ref_frame_flags & AOM_GOLD_FLAG as i32) != 0
            && inp.source_sad_nonrd < kHighSad as u32
            && inp.svc_golden_matches_superframe
        {
            use_golden_ref_frame = 1;
        }
        use_ref_frame[ALTREF_FRAME as usize] = use_alt_ref_frame;
        use_ref_frame[GOLDEN_FRAME as usize] = use_golden_ref_frame;
        use_ref_frame[LAST_FRAME as usize] = use_last_ref_frame;
        c_assert!(
            use_last_ref_frame != 0 || use_golden_ref_frame != 0 || use_alt_ref_frame != 0,
            c"use_last_ref_frame || use_golden_ref_frame || use_alt_ref_frame",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            2113,
            c"get_ref_frame_use_mask"
        );
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn is_filter_search_enabled_blk(
        use_nonrd_filter_search: i32,
        cb_pred_filter_search: i32,
        both_neighbors_inter: bool,
        left_filters_as_int: u32,
        above_filters_as_int: u32,
        left_x_filter: u16,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        frame_number: u32,
        segment_id: i32,
    ) -> (i32, InterpFilter) {
        let mut filt_select = EIGHTTAP_REGULAR;
        if use_nonrd_filter_search == 0 {
            return (0, filt_select);
        }
        if cb_pred_filter_search == 0 {
            return (1, filt_select);
        }
        let enable_interp_search = if !both_neighbors_inter
            || left_filters_as_int != above_filters_as_int
            || (cb_pred_filter_search == 1 && left_x_filter as i32 != EIGHTTAP_REGULAR as i32)
        {
            2
        } else {
            if left_x_filter as i32 == EIGHTTAP_SMOOTH as i32 {
                filt_select = EIGHTTAP_SMOOTH;
            }
            let bsl = mi_size_wide_log2[bsize as usize] as i32;
            let mut en = i32::from(
                (((mi_row + mi_col) >> bsl) + get_chessboard_index(frame_number as i32)) & 0x1 != 0,
            );
            if cyclic_refresh_segment_id_boosted(segment_id) != 0 {
                en = 1;
            }
            en
        };
        (enable_interp_search, filt_select)
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn skip_mode_by_threshold(
        mode: PREDICTION_MODE,
        ref_frame: MV_REFERENCE_FRAME,
        mv_as_int: u32,
        frames_since_golden: i32,
        rd_threshes: &[i32; MAX_MODES as usize],
        rd_thresh_freq_fact: &[i32; MAX_MODES as usize],
        best_cost: i64,
        best_skip: i32,
        extra_shift: i32,
    ) -> bool {
        let mode_index = mode_idx[ref_frame as usize][(mode as i32 - NEARESTMV as i32) as usize];
        let mut mode_rd_thresh = if best_skip != 0 {
            (rd_threshes[mode_index as usize] as i64) << (extra_shift + 1)
        } else {
            (rd_threshes[mode_index as usize] as i64) << extra_shift
        };
        if ref_frame as i32 != LAST_FRAME as i32 {
            mode_rd_thresh <<= 1;
            if ref_frame as i32 == GOLDEN_FRAME as i32 && frames_since_golden > 4 {
                mode_rd_thresh <<= extra_shift + 1;
            }
        }
        rd_less_than_thresh(
            best_cost,
            mode_rd_thresh,
            rd_thresh_freq_fact[mode_index as usize],
        ) != 0
            && mv_as_int != 0
    }

    #[inline(always)]
    pub(super) fn skip_mode_by_low_temp(
        mode: PREDICTION_MODE,
        ref_frame: MV_REFERENCE_FRAME,
        bsize: BLOCK_SIZE,
        source_sad_nonrd: u32,
        mv_as_int: u32,
        force_skip_low_temp_var: i32,
    ) -> bool {
        if force_skip_low_temp_var != 0 && ref_frame as i32 != LAST_FRAME as i32 && mv_as_int != 0 {
            return true;
        }
        source_sad_nonrd != kHighSad as u32
            && bsize as i32 >= BLOCK_64X64 as i32
            && force_skip_low_temp_var != 0
            && mode as i32 == NEWMV as i32
    }

    #[inline(always)]
    pub(super) fn skip_mode_by_bsize_and_ref_frame(
        mode: PREDICTION_MODE,
        ref_frame: MV_REFERENCE_FRAME,
        bsize: BLOCK_SIZE,
        extra_prune: i32,
        sse_zeromv_norm: u32,
        more_prune: i32,
        skip_nearmv: i32,
    ) -> bool {
        const THRESH_SKIP_GOLDEN: u32 = 500;
        if ref_frame as i32 != LAST_FRAME as i32
            && sse_zeromv_norm < THRESH_SKIP_GOLDEN
            && mode as i32 == NEWMV as i32
        {
            return true;
        }
        if (bsize as i32 == BLOCK_128X128 as i32 && mode as i32 == NEWMV as i32)
            || (skip_nearmv != 0 && mode as i32 == NEARMV as i32)
        {
            return true;
        }
        if extra_prune != 0 {
            if extra_prune > 1
                && ref_frame as i32 != LAST_FRAME as i32
                && bsize as i32 > BLOCK_16X16 as i32
                && mode as i32 == NEWMV as i32
            {
                return true;
            }
            if ref_frame as i32 != LAST_FRAME as i32 && mode as i32 == NEARMV as i32 {
                return true;
            }
            if more_prune != 0 && bsize as i32 >= BLOCK_32X32 as i32 && mode as i32 == NEARMV as i32
            {
                return true;
            }
        }
        false
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_color_sensitivity_core<F>(
        bsize: BLOCK_SIZE,
        sb_size: BLOCK_SIZE,
        subsampling_x: i32,
        subsampling_y: i32,
        source_sad_nonrd: i32,
        width: i32,
        height: i32,
        content: u32,
        high_source_sad: i32,
        percent_blocks_with_motion: i32,
        frame_source_sad: u64,
        noise_level: NOISE_LEVEL,
        force_color_check_block_level: i32,
        x_source_variance: u32,
        y_sad: i32,
        source_variance: u32,
        num_planes: i32,
        color_sensitivity: &mut [u8; 2],
        mut eval_uv_sad: F,
    ) where
        F: FnMut(i32, BLOCK_SIZE) -> i32,
    {
        let high_res = width * height >= 640 * 360;
        if bsize == sb_size && force_color_check_block_level == 0 {
            for cs in color_sensitivity.iter_mut() {
                if *cs == 2 {
                    *cs = u8::from(source_sad_nonrd >= kMedSad as i32);
                }
            }
            return;
        }
        let mut shift = 3i32;
        let mut source_var_thr = 50u32;
        let mut norm_uv_sad_thresh = 100i32;
        let mut norm_uv_sad_thresh2 = 40i32;
        if source_sad_nonrd >= kMedSad as i32 && x_source_variance > 0 && high_res {
            shift = 4;
        }
        if content == AOM_CONTENT_SCREEN as u32 {
            if high_source_sad != 0 {
                shift = 6;
            }
            if source_sad_nonrd > kMedSad as i32 {
                source_var_thr = 1200;
                norm_uv_sad_thresh = 10;
            }
            if percent_blocks_with_motion > 90
                && frame_source_sad > 10000
                && source_sad_nonrd > kLowSad as i32
            {
                shift = 10;
                norm_uv_sad_thresh = 0;
                norm_uv_sad_thresh2 = 0;
            }
        }
        let norm_sad = y_sad
            >> (b_width_log2_lookup[bsize as usize] as i32
                + b_height_log2_lookup[bsize as usize] as i32);
        let thresh_spatial: u32 = if width > 1920 { 5000 } else { 1000 };
        if noise_level as u32 == kLow as u32
            && source_variance > thresh_spatial
            && content != AOM_CONTENT_SCREEN as u32
            && norm_sad < 50
        {
            color_sensitivity[0] = 0;
            color_sensitivity[1] = 0;
            return;
        }
        let mut plane = AOM_PLANE_U;
        while plane < num_planes {
            let cs_idx = (plane - 1) as usize;
            if color_sensitivity[cs_idx] == 2
                || force_color_check_block_level != 0
                || (color_sensitivity[cs_idx] == 0
                    && source_sad_nonrd >= kMedSad as i32
                    && high_res)
            {
                let bs = get_plane_block_size(bsize, subsampling_x, subsampling_y) as BLOCK_SIZE;
                let uv_sad = eval_uv_sad(plane, bs);
                let norm_uv_sad = uv_sad
                    >> (b_width_log2_lookup[bs as usize] as i32
                        + b_height_log2_lookup[bs as usize] as i32);
                color_sensitivity[cs_idx] =
                    u8::from(uv_sad > (y_sad >> shift) && norm_uv_sad > norm_uv_sad_thresh2);
                if source_variance < source_var_thr && norm_uv_sad > norm_uv_sad_thresh {
                    color_sensitivity[cs_idx] = 1;
                }
            }
            plane += 1;
        }
    }

    #[inline(always)]
    pub(super) fn skip_comp_based_on_var(single_vars: &[[u32; 8]; 4], bsize: BLOCK_SIZE) -> bool {
        let mut best_var = u32::MAX;
        for row in single_vars.iter().take(RTC_INTER_MODES as usize) {
            for &v in row.iter().take(REF_FRAMES as usize) {
                best_var = best_var.min(v);
            }
        }
        let thresh_64 = (0.57356805f32 * 8659f32) as u32;
        let thresh_32 = (0.23964763f32 * 4281f32) as u32;
        match bsize as i32 {
            15 => best_var < 4u32.wrapping_mul(thresh_64),
            12 => best_var < thresh_64,
            9 => best_var < thresh_32,
            6 => best_var < thresh_32.wrapping_div(4),
            _ => false,
        }
    }

    #[inline(always)]
    pub(super) fn fill_single_inter_mode_costs<F>(
        single_inter_mode_costs: &mut [[i32; 8]; 4],
        reference_mode_set: &[REF_MODE],
        inter_compound_mode_cost: &[[i32; 8]; 8],
        newmv_mode_cost: &[[i32; 2]; 6],
        zeromv_mode_cost: &[[i32; 2]; 2],
        refmv_mode_cost: &[[i32; 2]; 6],
        mut mode_context_for_ref: F,
    ) where
        F: FnMut(MV_REFERENCE_FRAME) -> i16,
    {
        let mut ref_frame_used = [false; 8];
        for entry in reference_mode_set {
            ref_frame_used[entry.ref_frame as usize] = true;
        }
        for this_ref_frame in LAST_FRAME as usize..REF_FRAMES as usize {
            if ref_frame_used[this_ref_frame] {
                let mode_ctx = mode_context_for_ref(this_ref_frame as MV_REFERENCE_FRAME);
                let mut this_mode = NEARESTMV as PREDICTION_MODE;
                while this_mode as i32 <= NEWMV as i32 {
                    single_inter_mode_costs[(this_mode as i32 - NEARESTMV as i32) as usize]
                        [this_ref_frame] = cost_mv_ref(
                        inter_compound_mode_cost,
                        newmv_mode_cost,
                        zeromv_mode_cost,
                        refmv_mode_cost,
                        this_mode,
                        mode_ctx,
                    );
                    this_mode = this_mode.wrapping_add(1);
                }
            }
        }
    }

    #[inline(always)]
    pub(super) fn is_globalmv_better<F>(
        this_mode: PREDICTION_MODE,
        ref_frame: MV_REFERENCE_FRAME,
        rate_mv: i32,
        single_inter_mode_costs: &[[i32; 8]; 4],
        ref_mv_count: u8,
        drl_mode_cost0: &[[i32; 2]; 3],
        drl_ctx_at: F,
    ) -> bool
    where
        F: FnMut(i32) -> u8,
    {
        let globalmv_mode_cost = single_inter_mode_costs
            [(GLOBALMV as i32 - NEARESTMV as i32) as usize][ref_frame as usize];
        let mut this_mode_cost = rate_mv
            + single_inter_mode_costs[(this_mode as i32 - NEARESTMV as i32) as usize]
                [ref_frame as usize];
        if this_mode as i32 == NEWMV as i32 || this_mode as i32 == NEARMV as i32 {
            this_mode_cost += get_drl_cost(
                NEWMV as PREDICTION_MODE,
                0,
                ref_mv_count,
                drl_mode_cost0,
                drl_ctx_at,
            );
        }
        this_mode_cost > globalmv_mode_cost
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn allow_compound_candidate(
        this_mode: PREDICTION_MODE,
        ref_frame2: MV_REFERENCE_FRAME,
        source_variance: u32,
        bsize: BLOCK_SIZE,
        color_sensitivity_sb_g: [u8; 2],
        color_sensitivity_sb_alt: [u8; 2],
        comp_use_zero_zeromv_only: bool,
        ref_frame_comp_nonrd: [i32; 3],
        ref_frame_flags: i32,
    ) -> bool {
        let mut skip_gf = false;
        let mut skip_alt = false;
        if source_variance < 50 && bsize as i32 > BLOCK_16X16 as i32 {
            if color_sensitivity_sb_g[0] == 1 || color_sensitivity_sb_g[1] == 1 {
                skip_gf = true;
            }
            if color_sensitivity_sb_alt[0] == 1 || color_sensitivity_sb_alt[1] == 1 {
                skip_alt = true;
            }
        }
        if comp_use_zero_zeromv_only && this_mode as i32 != GLOBAL_GLOBALMV as i32 {
            return false;
        }
        if ref_frame2 as i32 == GOLDEN_FRAME as i32
            && (ref_frame_comp_nonrd[0] == 0
                || skip_gf
                || (ref_frame_flags & AOM_GOLD_FLAG as i32) == 0)
        {
            return false;
        } else if ref_frame2 as i32 == LAST2_FRAME as i32
            && (ref_frame_comp_nonrd[1] == 0 || (ref_frame_flags & AOM_LAST2_FLAG as i32) == 0)
        {
            return false;
        } else if ref_frame2 as i32 == ALTREF_FRAME as i32
            && (ref_frame_comp_nonrd[2] == 0
                || skip_alt
                || (ref_frame_flags & AOM_ALT_FLAG as i32) == 0)
        {
            return false;
        }
        true
    }

    #[inline(always)]
    pub(super) fn previous_mode_performed_poorly(
        mode: PREDICTION_MODE,
        ref_frame: MV_REFERENCE_FRAME,
        vars: &[[u32; 8]; 4],
        uv_dist: &[[i64; 8]; 4],
    ) -> bool {
        let mut best_var = u32::MAX;
        let mut best_uv_dist = i64::MAX;
        for midx in 0..RTC_INTER_MODES as usize {
            best_var = best_var.min(vars[midx][ref_frame as usize]);
            best_uv_dist = best_uv_dist.min(uv_dist[midx][ref_frame as usize]);
        }
        c_assert!(
            best_var != u32::MAX,
            c"best_var != UINT_MAX && \"Invalid variance data.\"",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            2521,
            c"previous_mode_performed_poorly"
        );
        let mult = 1.125f32;
        let mode_idx_rel = (mode as i32 - NEARESTMV as i32) as usize;
        let mut var_bad = (mult * best_var as f32) < vars[mode_idx_rel][ref_frame as usize] as f32;
        let cur_uv = uv_dist[mode_idx_rel][ref_frame as usize];
        if cur_uv < i64::MAX && best_uv_dist != cur_uv {
            var_bad &= (mult * best_uv_dist as f32) < cur_uv as f32;
        }
        var_bad
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn prune_compoundmode_with_singlemode_var(
        compound_mode: PREDICTION_MODE,
        ref_frame: MV_REFERENCE_FRAME,
        ref_frame2: MV_REFERENCE_FRAME,
        single0_mv_eq: bool,
        single1_mv_eq: bool,
        mode_checked: &[[u8; 8]; 25],
        vars: &[[u32; 8]; 4],
        uv_dist: &[[i64; 8]; 4],
    ) -> bool {
        let single_mode0 = compound_ref0_mode(compound_mode);
        let single_mode1 = compound_ref1_mode(compound_mode);
        let mut first_ref_valid = false;
        let mut second_ref_valid = false;
        let mut first_ref_bad = false;
        let mut second_ref_bad = false;
        if mode_checked[single_mode0 as usize][ref_frame as usize] != 0
            && single0_mv_eq
            && vars[(single_mode0 as i32 - NEARESTMV as i32) as usize][ref_frame as usize]
                < u32::MAX
        {
            first_ref_valid = true;
            first_ref_bad = previous_mode_performed_poorly(single_mode0, ref_frame, vars, uv_dist);
        }
        if mode_checked[single_mode1 as usize][ref_frame2 as usize] != 0
            && single1_mv_eq
            && vars[(single_mode1 as i32 - NEARESTMV as i32) as usize][ref_frame2 as usize]
                < u32::MAX
        {
            second_ref_valid = true;
            second_ref_bad =
                previous_mode_performed_poorly(single_mode1, ref_frame2, vars, uv_dist);
        }
        if first_ref_valid && second_ref_valid {
            first_ref_bad && second_ref_bad
        } else if first_ref_valid || second_ref_valid {
            first_ref_bad || second_ref_bad
        } else {
            false
        }
    }

    #[derive(Copy, Clone)]
    pub(super) struct SkipInterModeCtx {
        pub(super) is_one_pass_rt_lag: bool,
        pub(super) is_src_frame_alt_ref: i32,
        pub(super) skip_newmv_mode_sad_screen: i32,
        pub(super) high_source_sad: i32,
        pub(super) source_sad_nonrd: u32,
        pub(super) bsize: BLOCK_SIZE,
        pub(super) sb_me_block: i32,
        pub(super) sb_me_mv_as_int: u32,
        pub(super) seg_skip_active: bool,
        pub(super) seg_ref_frame: Option<i32>,
        pub(super) use_svc: i32,
        pub(super) svc_spatial_layer_id: i32,
        pub(super) svc_skip_mvsearch_last: i32,
        pub(super) svc_skip_mvsearch_gf: i32,
        pub(super) svc_skip_mvsearch_altref: i32,
        pub(super) svc_mv_as_int: u32,
        pub(super) ref_frame_flags: i32,
        pub(super) force_zeromv_skip_for_blk: i32,
        pub(super) check_globalmv: bool,
        pub(super) prune_compoundmode_with_singlemode_var: bool,
        pub(super) content: u32,
        pub(super) source_metrics_sb_nonrd: i32,
        pub(super) block_is_zero_sad: i32,
        pub(super) color_sensitivity_sb: [u8; 2],
        pub(super) color_sensitivity: [u8; 2],
        pub(super) source_variance: u32,
        pub(super) skip_newmv_flat_blocks_screen: i32,
        pub(super) nonrd_prune_ref_frame_search_x: i32,
        pub(super) nonrd_prune_ref_frame_search_sf: i32,
        pub(super) sse_zeromv_norm: u32,
        pub(super) nonrd_aggressive_skip: i32,
        pub(super) increase_source_sad_thresh: i32,
        pub(super) force_skip_low_temp_var: i32,
        pub(super) thresh_sad_pred: i64,
        pub(super) pred_mv_sad_ref: i32,
        pub(super) pred_mv0_sad_ref: i32,
        pub(super) pred_mv1_sad_ref: i32,
        pub(super) frames_since_golden: i32,
        pub(super) best_rdcost: i64,
        pub(super) best_mode_skip_txfm: u8,
    }

    /// Outcome of `skip_inter_mode_nonrd` after mode selection.
    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) enum SkipDecision {
        /// Skip this candidate mode.
        Skip,
        /// Do not skip; do not set `mi.mode`/`mi.ref_frame` yet (early accept before MI update).
        KeepEarly,
        /// Do not skip; caller should set `mi.mode`/`mi.ref_frame` and continue checks.
        KeepAfterMiUpdate,
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn check_skip_inter_mode_before_mi(
        c: &SkipInterModeCtx,
        this_mode: PREDICTION_MODE,
        ref_frame: MV_REFERENCE_FRAME,
        is_single_pred: bool,
        use_ref_frame_mask: &[i32; 8],
        mode_checked: &[[u8; 8]; 25],
        cur_mv_as_int: u32,
        nearest_last_mv_as_int: u32,
        near_last_mv_as_int: u32,
        force_mv_inter_layer: &mut i32,
        write_svc_mv_to_newmv: &mut bool,
    ) -> SkipDecision {
        if c.is_one_pass_rt_lag
            && c.is_src_frame_alt_ref != 0
            && (this_mode as i32 != GLOBALMV as i32 || ref_frame as i32 != ALTREF_FRAME as i32)
        {
            return SkipDecision::Skip;
        }
        if c.skip_newmv_mode_sad_screen != 0
            && c.high_source_sad != 0
            && c.source_sad_nonrd >= kMedSad as u32
            && c.bsize as i32 <= BLOCK_16X16 as i32
            && c.sb_me_block == 0
            && (ref_frame as i32 != LAST_FRAME as i32 || this_mode as i32 == NEWMV as i32)
        {
            return SkipDecision::Skip;
        }
        if c.seg_skip_active
            && (this_mode as i32 != GLOBALMV as i32 || ref_frame as i32 != LAST_FRAME as i32)
        {
            return SkipDecision::Skip;
        }
        if use_ref_frame_mask[ref_frame as usize] == 0 {
            return SkipDecision::Skip;
        }
        *force_mv_inter_layer = 0;
        *write_svc_mv_to_newmv = false;
        if c.use_svc != 0
            && c.svc_spatial_layer_id > 0
            && ((ref_frame as i32 == LAST_FRAME as i32 && c.svc_skip_mvsearch_last != 0)
                || (ref_frame as i32 == GOLDEN_FRAME as i32 && c.svc_skip_mvsearch_gf != 0)
                || (ref_frame as i32 == ALTREF_FRAME as i32 && c.svc_skip_mvsearch_altref != 0))
        {
            *force_mv_inter_layer = 1;
            if this_mode as i32 == NEWMV as i32 {
                *write_svc_mv_to_newmv = true;
            } else if cur_mv_as_int != c.svc_mv_as_int {
                return SkipDecision::Skip;
            }
        }
        if let Some(seg_rf) = c.seg_ref_frame {
            return if seg_rf != ref_frame as i32 {
                SkipDecision::Skip
            } else {
                SkipDecision::KeepEarly
            };
        }
        if (c.ref_frame_flags & AOM_LAST_FLAG as i32) == 0
            && (ref_frame as i32 == GOLDEN_FRAME as i32 || ref_frame as i32 == ALTREF_FRAME as i32)
        {
            return SkipDecision::KeepEarly;
        }
        if c.force_zeromv_skip_for_blk != 0
            && ((!(this_mode as i32 == NEARESTMV as i32 && cur_mv_as_int == 0)
                && this_mode as i32 != GLOBALMV as i32)
                || ref_frame as i32 != LAST_FRAME as i32)
        {
            return SkipDecision::Skip;
        }
        if c.sb_me_block != 0 && ref_frame as i32 == LAST_FRAME as i32 {
            if this_mode as i32 == NEARESTMV as i32 && nearest_last_mv_as_int == c.sb_me_mv_as_int {
                return SkipDecision::KeepEarly;
            }
            if this_mode as i32 == NEARMV as i32 && near_last_mv_as_int == c.sb_me_mv_as_int {
                return SkipDecision::KeepEarly;
            }
            if this_mode as i32 == NEWMV as i32 {
                return SkipDecision::KeepEarly;
            }
        }
        if is_single_pred && mode_checked[this_mode as usize][ref_frame as usize] != 0 {
            return SkipDecision::Skip;
        }
        if !c.check_globalmv && this_mode as i32 == GLOBALMV as i32 {
            return SkipDecision::Skip;
        }
        SkipDecision::KeepAfterMiUpdate
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn check_skip_inter_mode_after_mi(
        c: &SkipInterModeCtx,
        this_mode: PREDICTION_MODE,
        ref_frame: MV_REFERENCE_FRAME,
        ref_frame2: MV_REFERENCE_FRAME,
        is_single_pred: bool,
        cur_mv_as_int: u32,
        single0_mv_eq: bool,
        single1_mv_eq: bool,
        mode_checked: &[[u8; 8]; 25],
        vars: &[[u32; 8]; 4],
        uv_dist: &[[i64; 8]; 4],
        rd_threshes: &[i32; MAX_MODES as usize],
        rd_thresh_freq_fact: &[i32; MAX_MODES as usize],
    ) -> bool {
        if c.prune_compoundmode_with_singlemode_var
            && !is_single_pred
            && !c.is_one_pass_rt_lag
            && prune_compoundmode_with_singlemode_var(
                this_mode,
                ref_frame,
                ref_frame2,
                single0_mv_eq,
                single1_mv_eq,
                mode_checked,
                vars,
                uv_dist,
            )
        {
            return true;
        }
        if c.content == AOM_CONTENT_SCREEN as u32 && c.force_zeromv_skip_for_blk == 0 {
            if c.source_metrics_sb_nonrd != 0
                && ((cur_mv_as_int != 0 && c.source_sad_nonrd == kZeroSad as u32)
                    || (cur_mv_as_int == 0
                        && c.block_is_zero_sad == 0
                        && ref_frame as i32 == LAST_FRAME as i32
                        && ((c.color_sensitivity_sb[0] == 0 && c.color_sensitivity_sb[1] == 0)
                            || c.high_source_sad != 0)
                        && c.source_variance == 0))
            {
                return true;
            }
            if c.skip_newmv_flat_blocks_screen != 0
                && this_mode as i32 == NEWMV as i32
                && c.source_variance < 100
            {
                return true;
            }
            if ref_frame as i32 > LAST_FRAME as i32
                && c.source_variance == 0
                && (c.color_sensitivity[0] == 1 || c.color_sensitivity[1] == 1)
            {
                return true;
            }
        }
        if c.is_one_pass_rt_lag {
            return false;
        }
        if skip_mode_by_bsize_and_ref_frame(
            this_mode,
            ref_frame,
            c.bsize,
            c.nonrd_prune_ref_frame_search_x,
            c.sse_zeromv_norm,
            c.nonrd_aggressive_skip,
            c.increase_source_sad_thresh,
        ) {
            return true;
        }
        if skip_mode_by_low_temp(
            this_mode,
            ref_frame,
            c.bsize,
            c.source_sad_nonrd,
            cur_mv_as_int,
            c.force_skip_low_temp_var,
        ) {
            return true;
        }
        if c.seg_ref_frame.is_none()
            && c.nonrd_prune_ref_frame_search_sf > 0
            && c.pred_mv_sad_ref != i32::MAX
            && ref_frame as i32 != LAST_FRAME as i32
            && (c.pred_mv_sad_ref as i64) > c.thresh_sad_pred
        {
            return true;
        }
        if this_mode as i32 == NEARMV as i32
            && c.pred_mv1_sad_ref != i32::MAX
            && c.pred_mv1_sad_ref > (c.pred_mv0_sad_ref << 1)
        {
            return true;
        }
        if is_single_pred
            && skip_mode_by_threshold(
                this_mode,
                ref_frame,
                cur_mv_as_int,
                c.frames_since_golden,
                rd_threshes,
                rd_thresh_freq_fact,
                c.best_rdcost,
                c.best_mode_skip_txfm as i32,
                i32::from(c.nonrd_aggressive_skip != 0),
            )
        {
            return true;
        }
        false
    }

    #[inline(always)]
    pub(super) fn should_skip_newmv_screen_zero(
        this_mode: PREDICTION_MODE,
        content: u32,
        svc_spatial_layer_id: i32,
        source_metrics_sb_nonrd: i32,
        this_mv_as_int: u32,
        ref_frame: MV_REFERENCE_FRAME,
        block_is_zero_sad: i32,
        color_sensitivity_sb: [u8; 2],
        high_source_sad: i32,
        source_variance: u32,
    ) -> bool {
        this_mode as i32 == NEWMV as i32
            && content == AOM_CONTENT_SCREEN as u32
            && svc_spatial_layer_id == 0
            && source_metrics_sb_nonrd != 0
            && this_mv_as_int == 0
            && ref_frame as i32 == LAST_FRAME as i32
            && block_is_zero_sad == 0
            && ((color_sensitivity_sb[0] == 0 && color_sensitivity_sb[1] == 0)
                || high_source_sad != 0)
            && source_variance == 0
    }

    #[inline(always)]
    pub(super) fn compute_compound_var_threshold(
        prune_compoundmode_with_singlecompound_var: bool,
        is_single_pred: bool,
        use_model_yrd_large: bool,
        this_mode: PREDICTION_MODE,
        ref_frame: MV_REFERENCE_FRAME,
        ref_frame2: MV_REFERENCE_FRAME,
        vars: &[[u32; 8]; 4],
    ) -> u32 {
        let mut var_threshold = u32::MAX;
        if prune_compoundmode_with_singlecompound_var && !is_single_pred && use_model_yrd_large {
            let single_mode0 = compound_ref0_mode(this_mode);
            let single_mode1 = compound_ref1_mode(this_mode);
            var_threshold = var_threshold
                .min(vars[(single_mode0 as i32 - NEARESTMV as i32) as usize][ref_frame as usize]);
            var_threshold = var_threshold
                .min(vars[(single_mode1 as i32 - NEARESTMV as i32) as usize][ref_frame2 as usize]);
        }
        var_threshold
    }

    #[inline(always)]
    pub(super) fn select_default_interp_filter(
        filter_ref: InterpFilter,
        force_mv_inter_layer: i32,
        is_mv_subpel: bool,
        cb_pred_filter_search: i32,
        filt_select: InterpFilter,
    ) -> int_interpfilters {
        let mut f = if filter_ref as i32 == SWITCHABLE as i32 {
            av1_broadcast_interp_filter(EIGHTTAP_REGULAR)
        } else {
            av1_broadcast_interp_filter(filter_ref)
        };
        if force_mv_inter_layer != 0 {
            f = av1_broadcast_interp_filter(EIGHTTAP_REGULAR);
        }
        if is_mv_subpel && cb_pred_filter_search != 0 {
            f = av1_broadcast_interp_filter(filt_select);
        }
        f
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn finalize_yrd_skip_decision(
        this_rdc: &mut RD_STATS,
        nonskip_rdc: &mut RD_STATS,
        rdmult: i32,
        skip_txfm_cost: i32,
        no_skip_txfm_cost: i32,
    ) {
        if this_rdc.skip_txfm != 0
            || rdcost_calc(this_rdc.rate, this_rdc.dist, rdmult)
                >= rdcost_calc(0, this_rdc.sse, rdmult)
        {
            if this_rdc.skip_txfm == 0 {
                *nonskip_rdc = *this_rdc;
                nonskip_rdc.rate += no_skip_txfm_cost;
            }
            this_rdc.rate = skip_txfm_cost;
            this_rdc.skip_txfm = 1;
            this_rdc.dist = this_rdc.sse;
        } else {
            this_rdc.rate += no_skip_txfm_cost;
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn enable_palette(
        enable_palette_cfg: bool,
        allow_screen_content_tools: i32,
        prune_palette_search_nonrd: i32,
        frm_width: i32,
        frm_height: i32,
        high_source_sad: i32,
        non_reference_frame: i32,
        prune_palette_inter: bool,
        is_mode_intra_0: bool,
        bsize: BLOCK_SIZE,
        source_variance: u32,
        force_zeromv_skip: i32,
        skip_idtx_palette: i32,
        force_palette_test: i32,
        best_intra_sad_norm: u32,
    ) -> bool {
        let sad_thresh: u32 = if prune_palette_search_nonrd > 2 {
            if frm_width * frm_height <= 1280 * 720 {
                6
            } else {
                12
            }
        } else {
            10
        };
        if !enable_palette_cfg
            || av1_allow_palette(allow_screen_content_tools, bsize) == 0
            || skip_idtx_palette != 0
        {
            return false;
        }
        if prune_palette_search_nonrd > 1
            && ((high_source_sad != 0 && non_reference_frame != 0)
                || bsize as i32 > BLOCK_16X16 as i32)
        {
            return false;
        }
        if prune_palette_inter && best_intra_sad_norm < sad_thresh {
            return false;
        }
        (is_mode_intra_0 || force_palette_test != 0)
            && source_variance > 0
            && force_zeromv_skip == 0
            && (high_source_sad != 0 || source_variance > 300)
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn should_try_idtx(
        bit_depth: u32,
        use_idtx_nonrd: i32,
        skip_idtx_palette: i32,
        use_inter_dct_only: bool,
        force_zeromv_skip_for_blk: i32,
        best_mode: PREDICTION_MODE,
        has_best_pred: bool,
        prune_idtx_nonrd: i32,
        bsize: BLOCK_SIZE,
        best_mode_skip_txfm: u8,
        source_variance: u32,
    ) -> bool {
        bit_depth == 8
            && use_idtx_nonrd != 0
            && skip_idtx_palette == 0
            && !use_inter_dct_only
            && force_zeromv_skip_for_blk == 0
            && is_inter_mode(best_mode) != 0
            && has_best_pred
            && (prune_idtx_nonrd == 0
                || (bsize as i32 <= BLOCK_32X32 as i32
                    && best_mode_skip_txfm != 1
                    && source_variance > 200))
    }

    #[inline(always)]
    pub(super) fn should_force_palette_test(
        content: u32,
        source_sad_nonrd: u32,
        bsize: BLOCK_SIZE,
        high_source_sad: i32,
        best_rdc_sse: i64,
        source_variance: u32,
    ) -> i32 {
        if content == AOM_CONTENT_SCREEN as u32
            && source_sad_nonrd != kZeroSad as u32
            && bsize as i32 <= BLOCK_16X16 as i32
        {
            let thresh_sse: u32 = if high_source_sad != 0 { 15000 } else { 100000 };
            let thresh_source_var: u32 = if high_source_sad != 0 { 50 } else { 200 };
            let best_sse_inter_motion = (best_rdc_sse
                >> (b_width_log2_lookup[bsize as usize] as i32
                    + b_height_log2_lookup[bsize as usize] as i32))
                as u32;
            if best_sse_inter_motion > thresh_sse && source_variance > thresh_source_var {
                return 1;
            }
        }
        0
    }

    #[inline(always)]
    pub(super) fn should_skip_idtx_palette(
        color_sensitivity: [u8; 2],
        source_sad_nonrd: u32,
        high_source_sad: i32,
        high_motion_content_screen_rtc: i32,
        frame_source_sad: u64,
    ) -> i32 {
        i32::from(
            (color_sensitivity[0] != 0 || color_sensitivity[1] != 0)
                && source_sad_nonrd != kZeroSad as u32
                && high_source_sad == 0
                && (high_motion_content_screen_rtc != 0 || frame_source_sad < 1000),
        )
    }

    #[inline(always)]
    pub(super) fn compute_svc_mv(
        use_svc: i32,
        spatial_layer_id: i32,
        has_lower_quality_layer: i32,
        prev_layer_downsample_phase: i32,
        width: i32,
        height: i32,
    ) -> (i16, i16) {
        if use_svc != 0
            && spatial_layer_id > 0
            && has_lower_quality_layer == 0
            && prev_layer_downsample_phase == 8
            && width * height > 640 * 480
        {
            (-4, -4)
        } else {
            (0, 0)
        }
    }

    #[inline(always)]
    pub(super) fn compute_thresh_sad_pred(
        pred_mv_sad_last: i32,
        nonrd_prune_ref_frame_search: i32,
    ) -> i64 {
        if pred_mv_sad_last != i32::MAX {
            let mut thresh = (pred_mv_sad_last as i64) << 1;
            if nonrd_prune_ref_frame_search == 1 {
                thresh += (pred_mv_sad_last >> 2) as i64;
            }
            thresh
        } else {
            i64::MAX
        }
    }

    #[inline(always)]
    pub(super) fn compute_sb_me_block(
        sb_me_partition: i32,
        sb_size: BLOCK_SIZE,
        bsize: BLOCK_SIZE,
    ) -> i32 {
        if sb_me_partition == 0 {
            return 0;
        }
        if (sb_size as i32 == BLOCK_128X128 as i32 && (bsize as i32) < BLOCK_64X64 as i32)
            || (sb_size as i32 == BLOCK_64X64 as i32 && (bsize as i32) < BLOCK_32X32 as i32)
        {
            0
        } else {
            sb_me_partition
        }
    }

    #[inline(always)]
    pub(super) fn select_y_sad_for_color_sensitivity(
        pred_mv0_sad_last: i32,
        pred_mv1_sad_last: i32,
        near_last_mv: SafeMv,
        nearest_last_mv: SafeMv,
    ) -> i32 {
        if pred_mv1_sad_last != i32::MAX
            && near_last_mv.manhattan_abs() < nearest_last_mv.manhattan_abs()
        {
            pred_mv1_sad_last
        } else {
            pred_mv0_sad_last
        }
    }

    pub(super) const ZERO_BUF_2D: buf_2d = buf_2d {
        buf: ptr::null_mut(),
        buf0: ptr::null_mut(),
        width: 0,
        height: 0,
        stride: 0,
    };

    pub(super) const ZERO_WARP_PARAMS: WarpedMotionParams = WarpedMotionParams {
        wmmat: [0; 6],
        alpha: 0,
        beta: 0,
        gamma: 0,
        delta: 0,
        wmtype: 0,
        invalid: 0,
    };

    pub(super) const ZERO_PALETTE_MODE_INFO: PALETTE_MODE_INFO = PALETTE_MODE_INFO {
        palette_colors: [0; 24],
        palette_size: [0; 2],
    };

    #[inline(always)]
    pub(super) fn read_safe_mv(mv: int_mv) -> SafeMv {
        let (as_int, m, _) = super::mv_bits(mv);
        SafeMv {
            as_int,
            row: m.row,
            col: m.col,
        }
    }

    #[inline(always)]
    pub(super) fn init_best_pickmode() -> BEST_PICKMODE {
        BEST_PICKMODE {
            best_sse: i64::MAX,
            best_mode: NEARESTMV as PREDICTION_MODE,
            best_ref_frame: LAST_FRAME as MV_REFERENCE_FRAME,
            best_second_ref_frame: NONE_FRAME as MV_REFERENCE_FRAME,
            best_tx_size: TX_8X8 as TX_SIZE,
            tx_type: DCT_DCT as TX_TYPE,
            best_pred_filter: av1_broadcast_interp_filter(EIGHTTAP_REGULAR),
            best_mode_skip_txfm: 0,
            best_mode_initial_skip_flag: 0,
            best_pred: ptr::null_mut(),
            best_motion_mode: SIMPLE_TRANSLATION as MOTION_MODE,
            num_proj_ref: 0,
            wm_params: ZERO_WARP_PARAMS,
            pmi: ZERO_PALETTE_MODE_INFO,
        }
    }

    pub(super) struct NonrdFrameInfo {
        pub width: i32,
        pub height: i32,
        pub num_planes: i32,
        pub base_qindex: i32,
        pub frame_number: u32,
        pub reference_mode: REFERENCE_MODE,
        pub interp_filter: InterpFilter,
        pub switchable_motion_mode: bool,
        pub allow_warped_motion_feat: bool,
        pub allow_screen_content_tools: i32,
        pub allow_intrabc: bool,
        pub enable_dual_filter: i32,
        pub bit_depth: u32,
        pub sb_size: BLOCK_SIZE,
        pub mib_size: i32,
        pub mib_size_log2: i32,
        pub subsampling_x: i32,
        pub subsampling_y: i32,
        pub speed: i32,
        pub oxcf_speed: i32,
        pub oxcf_mode: i32,
        pub content: u32,
        pub enable_palette: bool,
        pub frm_dim_width: i32,
        pub frm_dim_height: i32,
        pub use_inter_dct_only: bool,
        pub allow_warped_cfg: bool,
        pub is_cbr: bool,
        pub is_lossless: bool,
        pub is_rt_lag: bool,
        pub ref_frame_flags: i32,
        pub mv_step_param: i32,
        pub avg_frame_low_motion: i32,
        pub frames_since_golden: i32,
        pub is_src_frame_alt_ref: i32,
        pub high_source_sad: i32,
        pub percent_blocks_with_motion: i32,
        pub frame_source_sad: u64,
        pub high_motion_content_screen_rtc: i32,
        pub noise_estimate_enabled: i32,
        pub use_svc: i32,
        pub svc_spatial_layer_id: i32,
        pub svc_has_lower_quality_layer: i32,
        pub svc_prev_phase: i32,
        pub svc_skip_mvsearch_last: i32,
        pub svc_skip_mvsearch_gf: i32,
        pub svc_skip_mvsearch_altref: i32,
        pub set_ref_frame_config: i32,
        pub non_reference_frame: i32,
        pub svc_golden_matches_superframe: bool,
        pub gf_temporal_ref: i32,
        pub seg_ref_active: bool,
        pub seg_ref_frame: Option<i32>,
        pub seg_skip_active: bool,
        pub use_model_yrd_large: i32,
        pub rt_fullpel_step: i32,
        pub reduce_mv_pel_precision_highmotion: i32,
        pub reduce_mv_pel_precision_lowcomplex: i32,
        pub subpel_force_stop: SUBPEL_FORCE_STOP,
        pub use_adaptive_subpel_search: bool,
        pub increase_source_sad_thresh: i32,
        pub tx_size_level_based_on_qstep: i32,
        pub sse_early_term_inter_search: i32,
        pub disable_dual_filter: i32,
        pub extra_prune_warped: i32,
        pub warp_search_method: SEARCH_METHODS,
        pub warp_search_iters: i32,
        pub hash_max_8x8_intrabc_blocks: i32,
        pub rt_intrabc_miss_mode: i32,
        pub prune_intra_mode_using_best_sad_so_far: bool,
        pub prune_h_pred_using_best_mode_so_far: bool,
        pub enable_intra_mode_pruning_using_neighbors: bool,
        pub prune_palette_search_nonrd: i32,
        pub rt_use_intrabc: i32,
        pub rt_prune_intrabc_nonrd: i32,
        pub ref_frame_comp_nonrd: [i32; 3],
        pub check_globalmv_on_single_ref: bool,
        pub reuse_inter_pred_nonrd: i32,
        pub use_nonrd_altref_frame: i32,
        pub short_circuit_low_temp_var: i32,
        pub use_comp_ref_nonrd: i32,
        pub check_only_zero_zeromv_on_large_blocks: bool,
        pub nonrd_prune_ref_frame_search_sf: i32,
        pub cb_pred_filter_search_sf: i32,
        pub use_nonrd_filter_search: i32,
        pub skip_compound_based_on_var: bool,
        pub skip_newmv_mode_sad_screen: i32,
        pub prune_compoundmode_with_singlemode_var: bool,
        pub source_metrics_sb_nonrd: i32,
        pub skip_newmv_flat_blocks_screen: i32,
        pub nonrd_aggressive_skip: i32,
        pub prune_compoundmode_with_singlecompound_var: bool,
        pub use_idtx_nonrd: i32,
        pub prune_idtx_nonrd: i32,
        pub adaptive_rd_thresh: i32,
        pub aq_mode: AQ_MODE,
        pub rd_threshes_blk: [i32; 169],
        pub dequant_y: [i16; 2],
        pub above_nb: Option<NeighborSummary>,
        pub left_nb: Option<NeighborSummary>,
        pub ctx_num_4x4_blk: i32,
    }

    #[derive(Copy, Clone)]
    pub(super) struct NeighborSummary {
        pub ref_frame0: MV_REFERENCE_FRAME,
        pub interp_filters: int_interpfilters,
        pub mv0: int_mv,
    }

    pub(super) enum MotionFfi<'a> {
        CheckScaledRef(i32),
        MvBitCost(MV, MV, bool),
        IntProMe(BLOCK_SIZE, i32, i32, &'a MV, i32, i32),
        GetRefMv(i32),
        FindPredictors(
            MV_REFERENCE_FRAME,
            &'a mut [[int_mv; 8]; 25],
            &'a mut [[buf_2d; 3]; 8],
            BLOCK_SIZE,
            i32,
            i32,
            &'a mut bool,
        ),
        SetupCompPred(MV_REFERENCE_FRAME, &'a mut [buf_2d; 3], i32),
        FindMvRefs(MV_REFERENCE_FRAME),
        MotionModeAllowed(bool),
        FindSamples(usize),
        SelectAndProject(
            &'a mut [i32; 16],
            &'a mut [i32; 16],
            BLOCK_SIZE,
            i32,
            i32,
            &'a mut MB_MODE_INFO,
        ),
        RefineWarpedMv(usize, i32, BLOCK_SIZE, MV, SEARCH_METHODS, i32),
        UpdateNumProjRef,
    }

    pub(super) enum MotionFfiRes {
        ScaledRef(Option<Option<(i32, i32)>>),
        I32(i32),
        Bool(bool),
        Mv(int_mv),
        MotionMode(MOTION_MODE),
        OptU8(Option<u8>),
        Unit,
    }

    pub(super) enum PredVarFfi<'a> {
        SetDefaultInterpFilters(InterpFilter),
        SetRefPtrs(MV_REFERENCE_FRAME, MV_REFERENCE_FRAME),
        InitInterBlockParams(i32, i32, i32, i32, i32, i32, i32),
        InitSubpelParams(&'a MV, &'a mut InterPredParams),
        SetupScaleFactorsNoScale(i32, i32),
        BuildInterPredYNonrd(&'a mut InterPredParams, &'a SubpelParams),
        BuildInterPred(i32, i32, BLOCK_SIZE, i32, i32),
        VarSse16x16DualCell(
            isize,
            isize,
            i32,
            i32,
            &'a mut [u32],
            &'a mut u32,
            &'a mut i32,
            &'a mut [u32],
        ),
        VarSse8x8QuadCell(
            isize,
            isize,
            i32,
            i32,
            &'a mut [u32],
            &'a mut [i32],
            &'a mut u32,
            &'a mut i32,
            &'a mut [u32],
        ),
        VfPlane(i32, BLOCK_SIZE),
        SdfLastRef(i32, BLOCK_SIZE),
        ModelRdCurvfit(BLOCK_SIZE, i64, i32),
        SwitchableRate(InterpFilter, i32),
        BlockYrd(BLOCK_SIZE, TX_SIZE, &'a mut RD_STATS, &'a mut i32),
        BlockYrdIdtx(u8, BLOCK_SIZE, TX_SIZE, &'a mut RD_STATS, &'a mut i32),
        ModelRdUv(BLOCK_SIZE, &'a mut RD_STATS, i32, i32),
        InitPredPool(i32, usize),
        GetPredBuffer,
        FreePredBuffer(Option<u8>),
        SetXdDstToSlot(u8, Option<i32>),
        CopySlotIfOrig(u8, i32, i32),
        CopySlotToXdDstIfNotOrig(u8, i32, i32),
    }

    pub(super) enum PredVarFfiRes {
        InterParams(InterPredParams),
        Subpel(SubpelParams),
        Scale(scale_factors),
        U32U32(u32, u32),
        I32I64(i32, i64),
        I32(i32),
        I64(i64),
        Slot(u8),
        OptSlot(Option<u8>),
        Unit,
    }

    pub(super) enum NonrdQuery {
        SkipTxfmCtx,
        IntraInterCtx,
        CompRefTypeCtx,
        ModeContextAnalyzer([MV_REFERENCE_FRAME; 2]),
        RefFrameType([MV_REFERENCE_FRAME; 2]),
        DrlCtx(usize, i32),
        ForceSkipLowTempVar(bool, i32, i32, BLOCK_SIZE),
        NoiseLevel,
        PrunePaletteInter(u32),
        DeqUv(i32),
    }

    pub(super) enum IntraMiscFfi<'a> {
        SetupCurPredBlock(&'a mut [buf_2d; 3], i32),
        FindBestRefMvs(MV_REFERENCE_FRAME),
        FindRefDv(&'a mut int_mv, i32, i32),
        InitIntrabcFullpel(BLOCK_SIZE, &'a mut MV, FULLPEL_MV),
        IntrabcHashSearch(
            &'a super::raw_nonrd::IntrabcParamsHandle,
            &'a mut FULLPEL_MV,
        ),
        IntrabcFullSearch(
            FULLPEL_MV,
            &'a mut super::raw_nonrd::IntrabcParamsHandle,
            i32,
            &'a mut FULLPEL_MV,
        ),
        IntrabcProbeSad(&'a super::raw_nonrd::IntrabcParamsHandle, FULLPEL_MV),
        IsDvValid(MV, i32, i32, BLOCK_SIZE, i32),
        InitEstimateIntraArgs,
        ForeachEstimateIntra(
            BLOCK_SIZE,
            &'a mut estimate_block_intra_args,
            &'a mut RD_STATS,
        ),
        SearchPaletteLuma(BLOCK_SIZE, u32, &'a mut RD_STATS, i64),
        EstimateIntraMode(
            BLOCK_SIZE,
            i32,
            u32,
            i32,
            &'a mut buf_2d,
            &'a mut Option<u8>,
            &'a mut Option<u8>,
            &'a mut RD_STATS,
            &'a mut BEST_PICKMODE,
            &'a mut u32,
        ),
        ReadAboveLeftModes,
        CopyMbmiExt(u8),
        Query(NonrdQuery),
    }

    pub(super) enum IntraMiscFfiRes {
        RefMvs(int_mv, int_mv),
        FullpelParams(super::raw_nonrd::IntrabcParamsHandle),
        IntraArgs(estimate_block_intra_args),
        ModePair(PREDICTION_MODE, PREDICTION_MODE),
        I32(i32),
        U32(u32),
        Bool(bool),
        I16Pair(i16, i16),
        Unit,
    }

    pub(super) enum MiField {
        Mode(PREDICTION_MODE),
        Mv([int_mv; 2]),
        TxSize(TX_SIZE),
        Filters(int_interpfilters),
        NumProjRef(u8),
    }

    pub(super) trait NonrdOps {
        fn with_x<R>(&mut self, f: impl FnOnce(&mut MACROBLOCK) -> R) -> R;
        fn with_x_ref<R>(&self, f: impl FnOnce(&MACROBLOCK) -> R) -> R;
        fn with_mi<R>(&mut self, f: impl FnOnce(&mut MB_MODE_INFO) -> R) -> R;
        /// Stores one field of the current mode info. Only the new value needs a check.
        fn set_mi(&mut self, v: MiField);
        /// The mode info of the current block. Unlike [`Self::with_mi`], a read needs no check.
        fn mi(&self) -> &MB_MODE_INFO;
        fn with_ctx<R>(&mut self, f: impl FnOnce(&mut PICK_MODE_CONTEXT) -> R) -> R;
        fn with_tx_maps(&mut self, n: usize, f: impl FnOnce(&mut [u8], &mut [u8]));
        fn read_frame_info(&self, bsize: BLOCK_SIZE) -> NonrdFrameInfo;
        #[allow(clippy::too_many_arguments)]
        fn fullpel_search(
            &mut self,
            bs: BLOCK_SIZE,
            cmv: &mut MV,
            smv: FULLPEL_MV,
            step: i32,
            cl: &mut [i32; 5],
            fm: &mut FULLPEL_MV,
            st: &mut FULLPEL_MV_STATS,
        ) -> u32;
        #[allow(clippy::too_many_arguments)]
        fn subpel_search(
            &mut self,
            bs: BLOCK_SIZE,
            rmv: &MV,
            cl: Option<&[i32; 5]>,
            forced_stop: Option<SUBPEL_FORCE_STOP>,
            smv: MV,
            bst: Option<&FULLPEL_MV_STATS>,
            agg: bool,
            ri: usize,
            out: &mut MV,
        ) -> bool;
        fn motion_ffi(&mut self, op: MotionFfi<'_>) -> MotionFfiRes;
        fn pred_var_ffi(&mut self, op: PredVarFfi<'_>) -> PredVarFfiRes;
        fn intra_misc_ffi(&mut self, op: IntraMiscFfi<'_>) -> IntraMiscFfiRes;
    }

    #[inline(always)]
    fn store_coding_context(ops: &mut impl NonrdOps) {
        let skip = ops.with_x_ref(|x| x.txfm_search_info.skip_txfm);
        let mi = *ops.mi();
        ops.with_ctx(|ctx| {
            ctx.rd_stats.skip_txfm = skip;
            ctx.skippable = skip as i32;
            ctx.mic = mi;
        });
        let rft = query_i32(ops, NonrdQuery::RefFrameType(mi.ref_frame)) as u8;
        ops.intra_misc_ffi(IntraMiscFfi::CopyMbmiExt(rft));
    }

    #[inline(always)]
    fn query_i32(ops: &mut impl NonrdOps, q: NonrdQuery) -> i32 {
        match ops.intra_misc_ffi(IntraMiscFfi::Query(q)) {
            IntraMiscFfiRes::I32(v) => v,
            _ => unreachable!(),
        }
    }

    #[inline(always)]
    fn init_mbmi_nonrd(
        ops: &mut impl NonrdOps,
        pred_mode: PREDICTION_MODE,
        ref_frame0: MV_REFERENCE_FRAME,
        ref_frame1: MV_REFERENCE_FRAME,
        interp_filter: InterpFilter,
    ) {
        ops.with_mi(|mi| {
            mi.set_ref_mv_idx(0);
            mi.mode = pred_mode;
            mi.uv_mode = UV_DC_PRED as UV_PREDICTION_MODE;
            mi.ref_frame[0] = ref_frame0;
            mi.ref_frame[1] = ref_frame1;
            mi.palette_mode_info.palette_size[PLANE_TYPE_Y as usize] = 0;
            mi.palette_mode_info.palette_size[PLANE_TYPE_UV as usize] = 0;
            mi.set_use_intrabc(0);
            mi.filter_intra_mode_info.use_filter_intra = 0;
            mi.mv[1] = int_mv { as_int: 0 };
            mi.mv[0] = int_mv { as_int: 0 };
            mi.motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
            mi.num_proj_ref = 1;
            mi.interintra_mode = 0 as INTERINTRA_MODE;
        });
        ops.pred_var_ffi(PredVarFfi::SetDefaultInterpFilters(interp_filter));
    }

    #[inline]
    fn combined_motion_search(
        ops: &mut impl NonrdOps,
        fi: &NonrdFrameInfo,
        bsize: BLOCK_SIZE,
        tmp_mv: &mut int_mv,
        rate_mv: &mut i32,
        best_rd_sofar: i64,
        use_base_mv: i32,
    ) -> i32 {
        let (ref_0, ref_mv_idx) = {
            let mi = ops.mi();
            (mi.ref_frame[0] as i32, mi.ref_mv_idx() as i32)
        };
        let step_param = if fi.rt_fullpel_step != 0 {
            fi.rt_fullpel_step
        } else {
            fi.mv_step_param
        };
        let MotionFfiRes::Mv(ref_mv_union) = ops.motion_ffi(MotionFfi::GetRefMv(ref_mv_idx)) else {
            unreachable!()
        };
        let ref_mv = super::mv_bits(ref_mv_union).1;
        let mut cost_list = [0i32; 5];

        // Only the asserts look at the scaled reference. It can be missing, as in C.
        if let MotionFfiRes::ScaledRef(Some(dims)) =
            ops.motion_ffi(MotionFfi::CheckScaledRef(ref_0))
        {
            c_assert!(
                dims.is_some(),
                c"scaled_ref != NULL",
                c"upstream/aom/av1/encoder/nonrd_pickmode.c",
                216,
                c"combined_motion_search"
            );
            c_assert!(
                dims == Some((fi.width, fi.height)),
                c"scaled_ref->y_crop_width == cm->width && scaled_ref->y_crop_height == cm->height",
                c"upstream/aom/av1/encoder/nonrd_pickmode.c",
                218,
                c"combined_motion_search"
            );
        }

        let start_mv = safe_get_fullmv_from_mv(&ref_mv);
        let mut center_mv = if use_base_mv == 0 {
            ref_mv
        } else {
            super::mv_bits(*tmp_mv).1
        };
        let mut out_fullmv = FULLPEL_MV { row: 0, col: 0 };
        let mut best_mv_stats = FULLPEL_MV_STATS {
            err_cost: 0,
            distortion: 0,
            sse: 0,
        };
        let full_var_rd = ops.fullpel_search(
            bsize,
            &mut center_mv,
            start_mv,
            step_param,
            &mut cost_list,
            &mut out_fullmv,
            &mut best_mv_stats,
        );
        *tmp_mv = int_mv {
            as_fullmv: out_fullmv,
        };
        let mvp_full = safe_get_mv_from_fullmv(&out_fullmv);
        let MotionFfiRes::I32(r_mv) = ops.motion_ffi(MotionFfi::MvBitCost(mvp_full, ref_mv, false))
        else {
            unreachable!()
        };
        *rate_mv = r_mv;
        let (rdmult, qindex, src_sad, src_var) = ops.with_x_ref(|x| {
            (
                x.rdmult,
                x.qindex,
                x.content_state_sb.source_sad_nonrd as u32,
                x.source_variance,
            )
        });
        let rv = rdcost_calc(r_mv, 0, rdmult) <= best_rd_sofar;
        if rv {
            let fp_well = fullpel_performed_well(bsize, full_var_rd);
            let forced_stop = if fi.reduce_mv_pel_precision_highmotion != 0
                || fi.reduce_mv_pel_precision_lowcomplex != 0
            {
                Some(subpel_select(
                    fi.avg_frame_low_motion,
                    fi.reduce_mv_pel_precision_highmotion,
                    fi.reduce_mv_pel_precision_lowcomplex,
                    fi.subpel_force_stop,
                    fi.width,
                    fi.height,
                    qindex,
                    src_sad,
                    src_var,
                    bsize,
                    out_fullmv,
                    ref_mv,
                    start_mv,
                    fp_well,
                ))
            } else {
                None
            };
            let subpel_start_mv = safe_get_mv_from_fullmv(&out_fullmv);
            let aggressive = use_aggressive_subpel_search_method(
                qindex,
                src_sad,
                src_var,
                fi.use_adaptive_subpel_search,
                fp_well,
            );
            let mut final_mv = super::mv_bits(*tmp_mv).1;
            let in_range = ops.subpel_search(
                bsize,
                &ref_mv,
                Some(&cost_list),
                forced_stop,
                subpel_start_mv,
                Some(&best_mv_stats),
                aggressive,
                ref_0 as usize,
                &mut final_mv,
            );
            c_assert!(
                in_range,
                c"av1_is_subpelmv_in_range(&ms_params.mv_limits, subpel_start_mv)",
                c"upstream/aom/av1/encoder/nonrd_pickmode.c",
                265,
                c"combined_motion_search"
            );
            *tmp_mv = int_mv { as_mv: final_mv };
            let MotionFfiRes::I32(final_r_mv) =
                ops.motion_ffi(MotionFfi::MvBitCost(final_mv, ref_mv, false))
            else {
                unreachable!()
            };
            *rate_mv = final_r_mv;
        }
        let out_mv = super::mv_bits(*tmp_mv).1;
        i32::from(out_mv.col != ref_mv.col || out_mv.row != ref_mv.row)
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn search_new_mv(
        ops: &mut impl NonrdOps,
        fi: &NonrdFrameInfo,
        frame_mv: &mut [[int_mv; 8]; 25],
        ref_frame: MV_REFERENCE_FRAME,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        rate_mv: &mut i32,
        best_rdc: &RD_STATS,
    ) -> i32 {
        if ref_frame as i32 > LAST_FRAME as i32
            && fi.is_cbr
            && (fi.ref_frame_flags & AOM_LAST_FLAG as i32) != 0
            && fi.gf_temporal_ref != 0
            && !fi.is_rt_lag
        {
            if (bsize as i32) < BLOCK_16X16 as i32 {
                return -1;
            }
            let me_search_size_col = block_size_wide[bsize as usize] as i32 >> 1;
            let me_search_size_row = block_size_high[bsize as usize] as i32 >> 1;
            let MotionFfiRes::Mv(ref_mv_u) = ops.motion_ffi(MotionFfi::GetRefMv(0)) else {
                unreachable!()
            };
            let ref_mv = super::mv_bits(ref_mv_u).1;
            let MotionFfiRes::I32(tmp_sad) = ops.motion_ffi(MotionFfi::IntProMe(
                bsize,
                mi_row,
                mi_col,
                &ref_mv,
                me_search_size_col,
                me_search_size_row,
            )) else {
                unreachable!()
            };
            let (pred_mv_sad_last, qindex, src_sad, src_var) = ops.with_x_ref(|x| {
                (
                    x.pred_mv_sad[LAST_FRAME as usize],
                    x.qindex,
                    x.content_state_sb.source_sad_nonrd as u32,
                    x.source_variance,
                )
            });
            if tmp_sad > pred_mv_sad_last {
                return -1;
            }
            let mi_mv0 = ops.mi().mv[0];
            let (_, mut cur_mv, _) = super::mv_bits(mi_mv0);
            cur_mv.row = (cur_mv.row as i32 >> 3) as i16;
            cur_mv.col = (cur_mv.col as i32 >> 3) as i16;
            let best_mv_fp = super::mv_bits(int_mv { as_mv: cur_mv }).2;
            frame_mv[NEWMV as usize][ref_frame as usize] = int_mv { as_mv: cur_mv };

            let forced_stop = if fi.reduce_mv_pel_precision_highmotion != 0
                || fi.reduce_mv_pel_precision_lowcomplex != 0
            {
                Some(subpel_select(
                    fi.avg_frame_low_motion,
                    fi.reduce_mv_pel_precision_highmotion,
                    fi.reduce_mv_pel_precision_lowcomplex,
                    fi.subpel_force_stop,
                    fi.width,
                    fi.height,
                    qindex,
                    src_sad,
                    src_var,
                    bsize,
                    best_mv_fp,
                    ref_mv,
                    FULLPEL_MV { row: 0, col: 0 },
                    false,
                ))
            } else {
                None
            };
            let start_mv = safe_get_mv_from_fullmv(&best_mv_fp);
            let mut out_mv = cur_mv;
            ops.subpel_search(
                bsize,
                &ref_mv,
                None,
                forced_stop,
                start_mv,
                None,
                false,
                ref_frame as usize,
                &mut out_mv,
            );
            frame_mv[NEWMV as usize][ref_frame as usize] = int_mv { as_mv: out_mv };
            if out_mv.col == ref_mv.col && out_mv.row == ref_mv.row {
                return -1;
            }
            let MotionFfiRes::I32(r) = ops.motion_ffi(MotionFfi::MvBitCost(out_mv, ref_mv, false))
            else {
                unreachable!()
            };
            *rate_mv = r;
        } else if combined_motion_search(
            ops,
            fi,
            bsize,
            &mut frame_mv[NEWMV as usize][ref_frame as usize],
            rate_mv,
            best_rdc.rdcost,
            0,
        ) == 0
        {
            return -1;
        }
        0
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn set_early_term_based_on_uv_plane(
        ops: &mut impl NonrdOps,
        fi: &NonrdFrameInfo,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        early_term: &mut i32,
        sse_tx: &[u32],
        var_tx: &[u32],
        sum: i32,
        var: u32,
        sse: u32,
    ) {
        let bw = b_width_log2_lookup[bsize as usize] as i32;
        let bh = b_height_log2_lookup[bsize as usize] as i32;
        let (src_sad, color_sens, uv_sub) = ops.with_x_ref(|x| {
            (
                x.content_state_sb.source_sad_nonrd as u32,
                x.color_sensitivity,
                [
                    (
                        x.e_mbd.plane[AOM_PLANE_U as usize].subsampling_x,
                        x.e_mbd.plane[AOM_PLANE_U as usize].subsampling_y,
                    ),
                    (
                        x.e_mbd.plane[AOM_PLANE_V as usize].subsampling_x,
                        x.e_mbd.plane[AOM_PLANE_V as usize].subsampling_y,
                    ),
                ],
            )
        });
        if !check_luma_ac_dc_skip(
            fi.dequant_y[0] as u32,
            fi.dequant_y[1] as u32,
            bw,
            bh,
            fi.oxcf_speed,
            fi.width,
            fi.height,
            fi.content,
            fi.increase_source_sad_thresh,
            src_sad,
            sse_tx,
            var_tx,
            sum,
            var,
            sse,
        ) {
            return;
        }
        let mut skip_uv = [0i32; 2];
        for plane in AOM_PLANE_U..=AOM_PLANE_V {
            let j = (plane - 1) as usize;
            skip_uv[j] = 1;
            if color_sens[j] != 0 {
                skip_uv[j] = 0;
                let uv_bsize = get_plane_block_size(bsize, uv_sub[j].0, uv_sub[j].1) as BLOCK_SIZE;
                ops.pred_var_ffi(PredVarFfi::BuildInterPred(
                    mi_row, mi_col, bsize, plane, plane,
                ));
                let PredVarFfiRes::U32U32(var_uv, sse_uv) =
                    ops.pred_var_ffi(PredVarFfi::VfPlane(plane, uv_bsize))
                else {
                    unreachable!()
                };
                let IntraMiscFfiRes::I16Pair(deq0, deq1) =
                    ops.intra_misc_ffi(IntraMiscFfi::Query(NonrdQuery::DeqUv(plane)))
                else {
                    unreachable!()
                };
                if !check_uv_plane_skip(fi.increase_source_sad_thresh, deq0, deq1, var_uv, sse_uv) {
                    break;
                }
                skip_uv[j] = 1;
            }
        }
        if (skip_uv[0] & skip_uv[1]) != 0 {
            *early_term = 1;
        }
    }

    #[inline(always)]
    fn calc_rate_dist_block_param(
        ops: &mut impl NonrdOps,
        rd_stats: &mut RD_STATS,
        calculate_rd: i32,
        early_term: i32,
        bsize: BLOCK_SIZE,
        sse: u32,
    ) {
        if calculate_rd != 0 {
            if early_term == 0 {
                let bw = block_size_wide[bsize as usize] as i32;
                let bh = block_size_high[bsize as usize] as i32;
                let PredVarFfiRes::I32I64(rate, dist) =
                    ops.pred_var_ffi(PredVarFfi::ModelRdCurvfit(bsize, rd_stats.sse, bw * bh))
                else {
                    unreachable!()
                };
                rd_stats.rate = rate;
                rd_stats.dist = dist;
            }
            if early_term != 0 {
                rd_stats.rate = 0;
                rd_stats.dist = (sse << 4) as i64;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn model_skip_for_sb_y_large_64(
        ops: &mut impl NonrdOps,
        fi: &NonrdFrameInfo,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        rd_stats: &mut RD_STATS,
        early_term: &mut i32,
        calculate_rd: i32,
        best_sse: i64,
        var_output: Option<&mut u32>,
        var_prune_threshold: u32,
    ) {
        let (mi_tx, mi_mode) = {
            let mi = ops.mi();
            (mi.tx_size, mi.mode)
        };
        c_assert!(
            mi_tx as i32 == TX_16X16 as i32,
            c"xd->mi[0]->tx_size == TX_16X16",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            729,
            c"model_skip_for_sb_y_large_64"
        );
        c_assert!(
            bsize as i32 > BLOCK_32X32 as i32,
            c"bsize > BLOCK_32X32",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            730,
            c"model_skip_for_sb_y_large_64"
        );
        let bw = b_width_log2_lookup[bsize as usize] as i32;
        let bh = b_height_log2_lookup[bsize as usize] as i32;
        let w = 4 << bw;
        let h = 4 << bh;
        c_assert!(
            w >= 32,
            c"w >= 32",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            547,
            c"block_variance_16x16_dual"
        );
        c_assert!(
            h >= 16,
            c"h >= 16",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            548,
            c"block_variance_16x16_dual"
        );

        let (s_st, d_st) = ops.with_x_ref(|x| (x.plane[0].src.stride, x.e_mbd.plane[0].dst.stride));
        let mut sse16x16 = [0u32; 64];
        let mut var16x16 = [0u32; 64];
        let (mut sse, mut sum, mut k, mut row) = (0u32, 0i32, 0usize, 0i32);
        while row < h {
            let mut col = 0i32;
            while col < w {
                ops.pred_var_ffi(PredVarFfi::VarSse16x16DualCell(
                    (s_st * row + col) as isize,
                    (d_st * row + col) as isize,
                    s_st,
                    d_st,
                    &mut sse16x16[k..k + 2],
                    &mut sse,
                    &mut sum,
                    &mut var16x16[k..k + 2],
                ));
                k += 2;
                col += 32;
            }
            row += 16;
        }
        let var = sse.wrapping_sub(((sum as i64 * sum as i64) >> (bw + bh + 4)) as u32);
        if let Some(vo) = var_output {
            *vo = var;
            if var > var_prune_threshold {
                return;
            }
        }
        rd_stats.sse = sse as i64;
        *early_term = 0;
        let (tx_mode_search_type, bd, src_var, color_sens) = ops.with_x_ref(|x| {
            (
                x.txfm_search_params.tx_mode_search_type,
                x.e_mbd.bd,
                x.source_variance,
                x.color_sensitivity,
            )
        });
        if should_force_skip(
            tx_mode_search_type,
            fi.tx_size_level_based_on_qstep,
            fi.dequant_y[1],
            bd,
            sse,
            src_var,
            color_sens,
        ) {
            *early_term = 1;
        }
        let mut test_skip = 1i32;
        if calculate_rd == 0
            && fi.sse_early_term_inter_search != 0
            && early_term_inter_search_with_sse(
                fi.sse_early_term_inter_search,
                bsize,
                sse as i64,
                best_sse,
                mi_mode,
            ) != 0
        {
            test_skip = 0;
        }
        if *early_term != 0 {
            test_skip = 0;
        }
        if test_skip != 0 {
            let num_block = (1usize << (bw + bh - 2)) >> 2;
            set_early_term_based_on_uv_plane(
                ops,
                fi,
                bsize,
                mi_row,
                mi_col,
                early_term,
                &sse16x16[..num_block],
                &var16x16[..num_block],
                sum,
                var,
                sse,
            );
        }
        calc_rate_dist_block_param(ops, rd_stats, calculate_rd, *early_term, bsize, sse);
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn model_skip_for_sb_y_large(
        ops: &mut impl NonrdOps,
        fi: &NonrdFrameInfo,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        rd_stats: &mut RD_STATS,
        early_term: &mut i32,
        calculate_rd: i32,
        best_sse: i64,
        var_output: Option<&mut u32>,
        var_prune_threshold: u32,
    ) {
        let (force_skip_blk, tx_mode_search_type, qindex, bd, src_var, color_sens) = ops
            .with_x_ref(|x| {
                (
                    x.force_zeromv_skip_for_blk,
                    x.txfm_search_params.tx_mode_search_type,
                    x.qindex,
                    x.e_mbd.bd,
                    x.source_variance,
                    x.color_sensitivity,
                )
            });
        if force_skip_blk != 0 {
            *early_term = 1;
            rd_stats.rate = 0;
            rd_stats.dist = 0;
            rd_stats.sse = 0;
            return;
        }
        if tx_mode_search_type as i32 != ONLY_4X4 as i32 && bsize as i32 > BLOCK_32X32 as i32 {
            ops.set_mi(MiField::TxSize(TX_16X16 as TX_SIZE));
            model_skip_for_sb_y_large_64(
                ops,
                fi,
                bsize,
                mi_row,
                mi_col,
                rd_stats,
                early_term,
                calculate_rd,
                best_sse,
                var_output,
                var_prune_threshold,
            );
            return;
        }
        let bw = b_width_log2_lookup[bsize as usize] as i32;
        let bh = b_height_log2_lookup[bsize as usize] as i32;
        let w = 4 << bw;
        let h = 4 << bh;
        c_assert!(
            w >= 32,
            c"w >= 32",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            522,
            c"block_variance"
        );
        c_assert!(
            h >= 8,
            c"h >= 8",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            523,
            c"block_variance"
        );

        let (s_st, d_st) = ops.with_x_ref(|x| (x.plane[0].src.stride, x.e_mbd.plane[0].dst.stride));
        let mut sse8x8 = [0u32; 256];
        let mut sum8x8 = [0i32; 256];
        let mut var8x8 = [0u32; 256];
        let (mut sse, mut sum, mut k, mut row) = (0u32, 0i32, 0usize, 0i32);
        while row < h {
            let mut col = 0i32;
            while col < w {
                ops.pred_var_ffi(PredVarFfi::VarSse8x8QuadCell(
                    (s_st * row + col) as isize,
                    (d_st * row + col) as isize,
                    s_st,
                    d_st,
                    &mut sse8x8[k..k + 4],
                    &mut sum8x8[k..k + 4],
                    &mut sse,
                    &mut sum,
                    &mut var8x8[k..k + 4],
                ));
                k += 4;
                col += 32;
            }
            row += 8;
        }
        let var = sse.wrapping_sub(((sum as i64 * sum as i64) >> (bw + bh + 4)) as u32);
        if let Some(vo) = var_output {
            *vo = var;
            if var > var_prune_threshold {
                return;
            }
        }
        rd_stats.sse = sse as i64;
        let (seg_id, mi_mode) = {
            let mi = ops.mi();
            (mi.segment_id() as i32, mi.mode)
        };
        let mut early_term_val = 0i32;
        let mut tx_size = calculate_tx_size(
            tx_mode_search_type,
            fi.tx_size_level_based_on_qstep,
            qindex,
            fi.dequant_y[1],
            bd,
            bsize,
            var,
            sse,
            src_var,
            color_sens,
            fi.aq_mode,
            seg_id,
            &mut early_term_val,
        );
        *early_term = early_term_val;
        c_assert!(
            tx_size as i32 <= TX_16X16 as i32,
            c"tx_size <= TX_16X16",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            835,
            c"model_skip_for_sb_y_large"
        );
        if (tx_size as i32) < TX_8X8 as i32 {
            tx_size = TX_8X8 as TX_SIZE;
        }
        ops.set_mi(MiField::TxSize(tx_size));

        let mut test_skip = 1i32;
        if calculate_rd == 0
            && fi.sse_early_term_inter_search != 0
            && early_term_inter_search_with_sse(
                fi.sse_early_term_inter_search,
                bsize,
                sse as i64,
                best_sse,
                mi_mode,
            ) != 0
        {
            test_skip = 0;
        }
        if *early_term != 0 {
            test_skip = 0;
        }
        if test_skip != 0 {
            let num_blks_8x8 = 1usize << (bw + bh - 2);
            if tx_size as i32 >= TX_16X16 as i32 {
                let num_blks_16x16 = num_blks_8x8 >> 2;
                let mut sse16x16 = [0u32; 64];
                let mut sum16x16 = [0i32; 64];
                let mut var16x16 = [0u32; 64];
                calculate_variance(
                    bw,
                    bh,
                    TX_8X8 as TX_SIZE,
                    &sse8x8[..num_blks_8x8],
                    &sum8x8[..num_blks_8x8],
                    &mut var16x16[..num_blks_16x16],
                    &mut sse16x16[..num_blks_16x16],
                    &mut sum16x16[..num_blks_16x16],
                );
                set_early_term_based_on_uv_plane(
                    ops,
                    fi,
                    bsize,
                    mi_row,
                    mi_col,
                    early_term,
                    &sse16x16[..num_blks_16x16],
                    &var16x16[..num_blks_16x16],
                    sum,
                    var,
                    sse,
                );
            } else {
                set_early_term_based_on_uv_plane(
                    ops,
                    fi,
                    bsize,
                    mi_row,
                    mi_col,
                    early_term,
                    &sse8x8[..num_blks_8x8],
                    &var8x8[..num_blks_8x8],
                    sum,
                    var,
                    sse,
                );
            }
        }
        calc_rate_dist_block_param(ops, rd_stats, calculate_rd, *early_term, bsize, sse);
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn model_rd_for_sb_y(
        ops: &mut impl NonrdOps,
        fi: &NonrdFrameInfo,
        bsize: BLOCK_SIZE,
        rd_stats: &mut RD_STATS,
        var_out: Option<&mut u32>,
        calculate_rd: i32,
        early_term: Option<&mut i32>,
    ) {
        let (force_skip_blk, tx_mode_search_type, qindex, bd, src_var, color_sens) = ops
            .with_x_ref(|x| {
                (
                    x.force_zeromv_skip_for_blk,
                    x.txfm_search_params.tx_mode_search_type,
                    x.qindex,
                    x.e_mbd.bd,
                    x.source_variance,
                    x.color_sensitivity,
                )
            });
        if force_skip_blk != 0 {
            if let Some(et) = early_term {
                *et = 1;
                rd_stats.rate = 0;
                rd_stats.dist = 0;
                rd_stats.sse = 0;
            }
        }
        let (ref_0, seg_id) = {
            let mi = ops.mi();
            (mi.ref_frame[0] as i32, mi.segment_id() as i32)
        };
        c_assert!(
            (bsize as i32) < BLOCK_SIZES_ALL as i32,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            890,
            c"model_rd_for_sb_y"
        );
        let PredVarFfiRes::U32U32(var, sse) =
            ops.pred_var_ffi(PredVarFfi::VfPlane(AOM_PLANE_Y, bsize))
        else {
            unreachable!()
        };
        let mut force_skip = 0i32;
        let tx_size = calculate_tx_size(
            tx_mode_search_type,
            fi.tx_size_level_based_on_qstep,
            qindex,
            fi.dequant_y[1],
            bd,
            bsize,
            var,
            sse,
            src_var,
            color_sens,
            fi.aq_mode,
            seg_id,
            &mut force_skip,
        );
        ops.set_mi(MiField::TxSize(tx_size));
        if let Some(vo) = var_out {
            *vo = var;
        }
        let (mut rate, mut dist) =
            if calculate_rd != 0 && (force_skip == 0 || ref_0 == INTRA_FRAME as i32) {
                let bwide = block_size_wide[bsize as usize] as i32;
                let bhigh = block_size_high[bsize as usize] as i32;
                let PredVarFfiRes::I32I64(r, d) =
                    ops.pred_var_ffi(PredVarFfi::ModelRdCurvfit(bsize, sse as i64, bwide * bhigh))
                else {
                    unreachable!()
                };
                (r, d)
            } else {
                (i32::MAX, i32::MAX as i64)
            };
        rd_stats.sse = sse as i64;
        ops.with_x(|x| x.pred_sse[ref_0 as usize] = sse);
        if force_skip != 0 && ref_0 > INTRA_FRAME as i32 {
            rate = 0;
            dist = (sse as i64) << 4;
        }
        c_assert!(
            rate >= 0,
            c"rate >= 0",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            923,
            c"model_rd_for_sb_y"
        );
        rd_stats.skip_txfm = u8::from(rate == 0);
        rd_stats.rate = rate;
        rd_stats.dist = dist;
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn search_filter_ref(
        ops: &mut impl NonrdOps,
        fi: &NonrdFrameInfo,
        this_rdc: &mut RD_STATS,
        inter_pred_params_sr: &mut InterPredParams,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        reuse_inter_pred: i32,
        this_mode_pred: &mut Option<u8>,
        this_early_term: &mut i32,
        var: &mut u32,
        use_model_yrd_large: i32,
        best_sse: i64,
        is_single_pred: bool,
    ) {
        let bw = block_size_wide[bsize as usize] as i32;
        let dim_factor = if fi.disable_dual_filter == 0 {
            FILTER_SEARCH_SIZE
        } else {
            1
        };
        let mut current_pred = *this_mode_pred;
        let mut subpel_params = SubpelParams {
            xs: 0,
            ys: 0,
            subpel_x: 0,
            subpel_y: 0,
            pos_x: 0,
            pos_y: 0,
        };
        if is_single_pred {
            let mv0 = super::mv_bits(ops.mi().mv[0]).1;
            let sf0 = ops.with_x_ref(|x| x.e_mbd.block_ref_scale_factors[0]);
            inter_pred_params_sr.scale_factors = sf0;
            let PredVarFfiRes::Subpel(sp) =
                ops.pred_var_ffi(PredVarFfi::InitSubpelParams(&mv0, inter_pred_params_sr))
            else {
                unreachable!()
            };
            subpel_params = sp;
        }
        let rdmult = ops.with_x_ref(|x| x.rdmult);
        let (best_filter_index, out_stats, best_tx_size, best_early_term, best_var) =
            search_filter_ref_core(
                fi.disable_dual_filter,
                rdmult,
                ops,
                |ops, f| {
                    ops.set_mi(MiField::Filters(int_interpfilters { as_filters: f }));
                    if is_single_pred {
                        ops.pred_var_ffi(PredVarFfi::BuildInterPredYNonrd(
                            inter_pred_params_sr,
                            &subpel_params,
                        ));
                    } else {
                        ops.pred_var_ffi(PredVarFfi::BuildInterPred(
                            mi_row,
                            mi_col,
                            bsize,
                            AOM_PLANE_Y,
                            AOM_PLANE_Y,
                        ));
                    }
                    let mut curr_var = u32::MAX;
                    let mut stats = RD_STATS {
                        rate: 0,
                        zero_rate: 0,
                        dist: 0,
                        rdcost: 0,
                        sse: 0,
                        skip_txfm: 0,
                    };
                    if use_model_yrd_large != 0 {
                        model_skip_for_sb_y_large(
                            ops,
                            fi,
                            bsize,
                            mi_row,
                            mi_col,
                            &mut stats,
                            this_early_term,
                            1,
                            best_sse,
                            Some(&mut curr_var),
                            u32::MAX,
                        );
                    } else {
                        model_rd_for_sb_y(ops, fi, bsize, &mut stats, Some(&mut curr_var), 1, None);
                    }
                    let PredVarFfiRes::I32(sw_rate) = ops.pred_var_ffi(PredVarFfi::SwitchableRate(
                        fi.interp_filter,
                        fi.enable_dual_filter,
                    )) else {
                        unreachable!()
                    };
                    stats.rate += sw_rate;
                    let tx_sz = ops.mi().tx_size;
                    (stats, tx_sz, *this_early_term, curr_var)
                },
                |ops| {
                    if reuse_inter_pred != 0 {
                        if *this_mode_pred != current_pred {
                            ops.pred_var_ffi(PredVarFfi::FreePredBuffer(*this_mode_pred));
                            *this_mode_pred = current_pred;
                        }
                        let PredVarFfiRes::Slot(idx_buf) =
                            ops.pred_var_ffi(PredVarFfi::GetPredBuffer)
                        else {
                            unreachable!()
                        };
                        current_pred = Some(idx_buf);
                        ops.pred_var_ffi(PredVarFfi::SetXdDstToSlot(idx_buf, Some(bw)));
                    }
                },
            );
        *var = best_var;
        if reuse_inter_pred != 0 && *this_mode_pred != current_pred {
            ops.pred_var_ffi(PredVarFfi::FreePredBuffer(current_pred));
        }
        ops.with_mi(|mi| {
            mi.interp_filters = int_interpfilters {
                as_filters: FILTERS_REF_SET[best_filter_index as usize],
            };
            mi.tx_size = best_tx_size;
        });
        this_rdc.rate = out_stats.rate;
        this_rdc.dist = out_stats.dist;
        this_rdc.sse = out_stats.sse;
        this_rdc.skip_txfm = out_stats.skip_txfm;
        *this_early_term = best_early_term;
        if reuse_inter_pred != 0 {
            ops.pred_var_ffi(PredVarFfi::SetXdDstToSlot(
                this_mode_pred.expect("active pred slot"),
                None,
            ));
        } else if best_filter_index < dim_factor * FILTER_SEARCH_SIZE - 1 {
            if is_single_pred {
                ops.pred_var_ffi(PredVarFfi::BuildInterPredYNonrd(
                    inter_pred_params_sr,
                    &subpel_params,
                ));
            } else {
                ops.pred_var_ffi(PredVarFfi::BuildInterPred(
                    mi_row,
                    mi_col,
                    bsize,
                    AOM_PLANE_Y,
                    AOM_PLANE_Y,
                ));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn search_motion_mode(
        ops: &mut impl NonrdOps,
        fi: &NonrdFrameInfo,
        this_rdc: &mut RD_STATS,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        this_early_term: &mut i32,
        use_model_yrd_large: i32,
        rate_mv: &mut i32,
        best_sse: i64,
    ) {
        let base_mbmi = *ops.mi();
        let has_sec = base_mbmi.ref_frame[1] as i32 > INTRA_FRAME as i32;
        let mm_allowed =
            match ops.motion_ffi(MotionFfi::MotionModeAllowed(fi.allow_warped_motion_feat)) {
                MotionFfiRes::MotionMode(m) => m,
                _ => unreachable!(),
            };
        let warped_allowed = fi.extra_prune_warped == 0
            && !has_sec
            && fi.switchable_motion_mode
            && mm_allowed as i32 == WARPED_CAUSAL as i32;
        let total_samples = base_mbmi.num_proj_ref as i32;
        let mode_search_size = if warped_allowed && total_samples != 0 {
            2
        } else {
            1
        };
        let ref0 = base_mbmi.ref_frame[0] as usize;
        let mut best_mbmi = base_mbmi;
        let mut pf_rd_stats = [RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        }; 2];
        let mut best_skip = 0i32;
        let mut best_early_term = 0i32;
        let mut best_cost = i64::MAX;
        let mut best_mode_index = -1i32;
        let motion_modes = [
            SIMPLE_TRANSLATION as MOTION_MODE,
            WARPED_CAUSAL as MOTION_MODE,
        ];
        let rdmult = ops.with_x_ref(|x| x.rdmult);

        for mode_index in 0..mode_search_size {
            let motion_mode = motion_modes[mode_index as usize];
            ops.with_mi(|mi| {
                *mi = base_mbmi;
                mi.motion_mode = motion_mode;
            });
            let cost: Option<i64> = if motion_mode as i32 == SIMPLE_TRANSLATION as i32 {
                ops.with_mi(|mi| {
                    mi.interp_filters = av1_broadcast_interp_filter(EIGHTTAP_REGULAR);
                });
                ops.pred_var_ffi(PredVarFfi::BuildInterPred(
                    mi_row,
                    mi_col,
                    bsize,
                    AOM_PLANE_Y,
                    AOM_PLANE_Y,
                ));
                if use_model_yrd_large != 0 {
                    model_skip_for_sb_y_large(
                        ops,
                        fi,
                        bsize,
                        mi_row,
                        mi_col,
                        &mut pf_rd_stats[mode_index as usize],
                        this_early_term,
                        1,
                        best_sse,
                        None,
                        u32::MAX,
                    );
                } else {
                    model_rd_for_sb_y(
                        ops,
                        fi,
                        bsize,
                        &mut pf_rd_stats[mode_index as usize],
                        None,
                        1,
                        None,
                    );
                }
                let PredVarFfiRes::I32(sw_rate) = ops.pred_var_ffi(PredVarFfi::SwitchableRate(
                    fi.interp_filter,
                    fi.enable_dual_filter,
                )) else {
                    unreachable!()
                };
                pf_rd_stats[mode_index as usize].rate += sw_rate;
                Some(rdcost_calc(
                    pf_rd_stats[mode_index as usize].rate,
                    pf_rd_stats[mode_index as usize].dist,
                    rdmult,
                ))
            } else if motion_mode as i32 == WARPED_CAUSAL as i32 {
                let mut cur_mi = ops.with_mi(|mi| {
                    mi.wm_params.wmtype = AFFINE as TransformationType;
                    mi.interp_filters =
                        av1_broadcast_interp_filter(av1_unswitchable_filter(fi.interp_filter));
                    *mi
                });
                let (mut pts, mut pts_r) = ([0i32; 16], [0i32; 16]);
                let n = (total_samples * 2) as usize;
                ops.with_x_ref(|x| {
                    pts[..n].copy_from_slice(&x.warp_sample_info[ref0].pts[..n]);
                    pts_r[..n].copy_from_slice(&x.warp_sample_info[ref0].pts_inref[..n]);
                });
                let MotionFfiRes::Bool(proj_ok) = ops.motion_ffi(MotionFfi::SelectAndProject(
                    &mut pts,
                    &mut pts_r,
                    bsize,
                    mi_row,
                    mi_col,
                    &mut cur_mi,
                )) else {
                    unreachable!()
                };
                ops.with_mi(|mi| *mi = cur_mi);
                if proj_ok {
                    let mut skip_update = false;
                    if cur_mi.mode as i32 == NEWMV as i32 {
                        let mv0 = cur_mi.mv[0];
                        let wm_params0 = cur_mi.wm_params;
                        let num_proj_ref0 = cur_mi.num_proj_ref;
                        let MotionFfiRes::Mv(ref_mv) = ops.motion_ffi(MotionFfi::GetRefMv(0))
                        else {
                            unreachable!()
                        };
                        let (ref_mv_int, ref_mv_s, _) = super::mv_bits(ref_mv);
                        ops.motion_ffi(MotionFfi::RefineWarpedMv(
                            ref0,
                            total_samples,
                            bsize,
                            ref_mv_s,
                            fi.warp_search_method,
                            fi.warp_search_iters,
                        ));
                        let (refined_int, refined_mv, _) = super::mv_bits(ops.mi().mv[0]);
                        if refined_int == ref_mv_int {
                            skip_update = true;
                        } else if super::mv_bits(mv0).0 != refined_int {
                            let MotionFfiRes::I32(r) =
                                ops.motion_ffi(MotionFfi::MvBitCost(refined_mv, ref_mv_s, false))
                            else {
                                unreachable!()
                            };
                            *rate_mv = r;
                        } else {
                            ops.with_mi(|mi| {
                                mi.mv[0] = mv0;
                                mi.wm_params = wm_params0;
                                mi.num_proj_ref = num_proj_ref0;
                            });
                        }
                    }
                    if skip_update {
                        None
                    } else {
                        ops.pred_var_ffi(PredVarFfi::BuildInterPred(
                            mi_row,
                            mi_col,
                            bsize,
                            AOM_PLANE_Y,
                            fi.num_planes - 1,
                        ));
                        if use_model_yrd_large != 0 {
                            model_skip_for_sb_y_large(
                                ops,
                                fi,
                                bsize,
                                mi_row,
                                mi_col,
                                &mut pf_rd_stats[mode_index as usize],
                                this_early_term,
                                1,
                                best_sse,
                                None,
                                u32::MAX,
                            );
                        } else {
                            model_rd_for_sb_y(
                                ops,
                                fi,
                                bsize,
                                &mut pf_rd_stats[mode_index as usize],
                                None,
                                1,
                                None,
                            );
                        }
                        let mm = ops.mi().motion_mode as usize;
                        let mm_cost =
                            ops.with_x_ref(|x| x.mode_costs.motion_mode_cost[bsize as usize][mm]);
                        pf_rd_stats[mode_index as usize].rate += mm_cost;
                        Some(rdcost_calc(
                            pf_rd_stats[mode_index as usize].rate,
                            pf_rd_stats[mode_index as usize].dist,
                            rdmult,
                        ))
                    }
                } else {
                    Some(i64::MAX)
                }
            } else {
                Some(i64::MAX)
            };

            if let Some(c) = cost {
                if c < best_cost {
                    best_mode_index = mode_index;
                    best_cost = c;
                    best_skip = pf_rd_stats[mode_index as usize].skip_txfm as i32;
                    best_early_term = *this_early_term;
                    best_mbmi = *ops.mi();
                }
            }
        }

        c_assert!(
            (0..2).contains(&best_mode_index),
            c"best_mode_index >= 0 && best_mode_index < FILTER_SEARCH_SIZE",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            1483,
            c"search_motion_mode"
        );
        ops.with_mi(|mi| *mi = best_mbmi);
        this_rdc.rate = pf_rd_stats[best_mode_index as usize].rate;
        this_rdc.dist = pf_rd_stats[best_mode_index as usize].dist;
        this_rdc.sse = pf_rd_stats[best_mode_index as usize].sse;
        this_rdc.skip_txfm = u8::from(best_skip != 0 || best_early_term != 0);
        *this_early_term = best_early_term;
        if best_mode_index < FILTER_SEARCH_SIZE - 1 {
            ops.pred_var_ffi(PredVarFfi::BuildInterPred(
                mi_row,
                mi_col,
                bsize,
                AOM_PLANE_Y,
                AOM_PLANE_Y,
            ));
        }
    }

    #[inline]
    fn search_intrabc_nonrd(
        ops: &mut impl NonrdOps,
        fi: &NonrdFrameInfo,
        bsize: BLOCK_SIZE,
        this_rdc: &mut RD_STATS,
        best_dv: &mut int_mv,
    ) {
        let (mi_row, mi_col, tile, ori_pre, intrabc_cost1, rdmult) = ops.with_x_ref(|x| {
            let mut ori = [ZERO_BUF_2D; 3];
            for i in 0..fi.num_planes as usize {
                ori[i] = x.e_mbd.plane[i].pre[0];
            }
            (
                x.e_mbd.mi_row,
                x.e_mbd.mi_col,
                x.e_mbd.tile,
                ori,
                x.mode_costs.intrabc_cost[1],
                x.rdmult,
            )
        });
        this_rdc.rdcost = i64::MAX;

        let mut yv = [ZERO_BUF_2D; 3];
        ops.intra_misc_ffi(IntraMiscFfi::SetupCurPredBlock(&mut yv, fi.num_planes));
        ops.with_x(|x| {
            for i in 0..fi.num_planes as usize {
                x.e_mbd.plane[i].pre[0] = yv[i];
            }
        });
        ops.motion_ffi(MotionFfi::FindMvRefs(INTRA_FRAME as MV_REFERENCE_FRAME));
        let IntraMiscFfiRes::RefMvs(mut nearestmv, mut nearmv) = ops.intra_misc_ffi(
            IntraMiscFfi::FindBestRefMvs(INTRA_FRAME as MV_REFERENCE_FRAME),
        ) else {
            unreachable!()
        };
        if super::mv_bits(nearestmv).0 == INVALID_MV {
            nearestmv = int_mv { as_int: 0 };
        }
        if super::mv_bits(nearmv).0 == INVALID_MV {
            nearmv = int_mv { as_int: 0 };
        }
        let mut dv_ref = if super::mv_bits(nearestmv).0 == 0 {
            nearmv
        } else {
            nearestmv
        };
        if super::mv_bits(dv_ref).0 == 0 {
            ops.intra_misc_ffi(IntraMiscFfi::FindRefDv(&mut dv_ref, fi.mib_size, mi_row));
        }
        ops.with_x(|x| x.mbmi_ext.ref_mv_stack[INTRA_FRAME as usize][0].this_mv = dv_ref);
        let mut dv_ref_mv = super::mv_bits(dv_ref).1;
        c_assert!(
            (dv_ref_mv.col as i32 & 7) == 0,
            c"(dv_ref.as_mv.col & 7) == 0",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            1629,
            c"av1_search_intrabc_nonrd"
        );
        c_assert!(
            (dv_ref_mv.row as i32 & 7) == 0,
            c"(dv_ref.as_mv.row & 7) == 0",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            1630,
            c"av1_search_intrabc_nonrd"
        );
        let start_mv = safe_get_fullmv_from_mv(&dv_ref_mv);
        let IntraMiscFfiRes::FullpelParams(mut fullms_params) = ops.intra_misc_ffi(
            IntraMiscFfi::InitIntrabcFullpel(bsize, &mut dv_ref_mv, start_mv),
        ) else {
            unreachable!()
        };
        fullms_params.set_mv_limits(FullMvLimits {
            col_min: (tile.mi_col_start - mi_col) * MI_SIZE,
            col_max: (tile.mi_col_end - mi_col) * MI_SIZE - block_size_wide[bsize as usize] as i32,
            row_min: (tile.mi_row_start - mi_row) * MI_SIZE,
            row_max: (tile.mi_row_end - mi_row) * MI_SIZE - block_size_high[bsize as usize] as i32,
        });

        let mut best_fullmv = FULLPEL_MV { row: 0, col: 0 };
        let mut bestsme = i32::MAX;
        if fi.hash_max_8x8_intrabc_blocks == 0 || bsize as i32 <= BLOCK_8X8 as i32 {
            let IntraMiscFfiRes::I32(s) = ops.intra_misc_ffi(IntraMiscFfi::IntrabcHashSearch(
                &fullms_params,
                &mut best_fullmv,
            )) else {
                unreachable!()
            };
            bestsme = s;
        }
        if bestsme == i32::MAX {
            if fi.rt_intrabc_miss_mode == 0 {
                let IntraMiscFfiRes::I32(s) = ops.intra_misc_ffi(IntraMiscFfi::IntrabcFullSearch(
                    start_mv,
                    &mut fullms_params,
                    fi.mv_step_param,
                    &mut best_fullmv,
                )) else {
                    unreachable!()
                };
                bestsme = s;
            } else if fi.rt_intrabc_miss_mode == 1 || fi.rt_intrabc_miss_mode == 2 {
                let (sme, mv_fp) = intrabc_miss_probe_core(
                    fi.rt_intrabc_miss_mode,
                    start_mv,
                    fullms_params.mv_limits(),
                    |cand_mv| {
                        let dv = safe_get_mv_from_fullmv(&cand_mv);
                        let IntraMiscFfiRes::Bool(valid) = ops.intra_misc_ffi(
                            IntraMiscFfi::IsDvValid(dv, mi_row, mi_col, bsize, fi.mib_size_log2),
                        ) else {
                            unreachable!()
                        };
                        if !valid {
                            return None;
                        }
                        let IntraMiscFfiRes::U32(sad) = ops
                            .intra_misc_ffi(IntraMiscFfi::IntrabcProbeSad(&fullms_params, cand_mv))
                        else {
                            unreachable!()
                        };
                        let MotionFfiRes::I32(rate) =
                            ops.motion_ffi(MotionFfi::MvBitCost(dv, dv_ref_mv, true))
                        else {
                            unreachable!()
                        };
                        Some(sad.wrapping_add(rate as u32) as i32)
                    },
                );
                bestsme = sme;
                if bestsme != i32::MAX {
                    best_fullmv = mv_fp;
                }
            } else {
                bestsme = i32::MAX;
            }
        }

        if bestsme != i32::MAX {
            let dv_1 = safe_get_mv_from_fullmv(&best_fullmv);
            let IntraMiscFfiRes::Bool(valid) = ops.intra_misc_ffi(IntraMiscFfi::IsDvValid(
                dv_1,
                mi_row,
                mi_col,
                bsize,
                fi.mib_size_log2,
            )) else {
                unreachable!()
            };
            if valid {
                let (ori_use_ibc, ori_mv0, ori_mode, ori_ref0, cur_tx) = ops.with_mi(|mi| {
                    let saved = (
                        mi.use_intrabc(),
                        mi.mv[0],
                        mi.mode,
                        mi.ref_frame[0],
                        mi.tx_size,
                    );
                    mi.set_use_intrabc(1);
                    mi.mv[0] = int_mv { as_mv: dv_1 };
                    mi.mode = DC_PRED as PREDICTION_MODE;
                    mi.ref_frame[0] = INTRA_FRAME as MV_REFERENCE_FRAME;
                    saved
                });
                ops.pred_var_ffi(PredVarFfi::BuildInterPred(mi_row, mi_col, bsize, 0, 0));
                if fi.num_planes > 1 {
                    ops.pred_var_ffi(PredVarFfi::BuildInterPred(mi_row, mi_col, bsize, 1, 1));
                    ops.pred_var_ffi(PredVarFfi::BuildInterPred(mi_row, mi_col, bsize, 2, 2));
                }
                let MotionFfiRes::I32(mv_cost) =
                    ops.motion_ffi(MotionFfi::MvBitCost(dv_1, dv_ref_mv, true))
                else {
                    unreachable!()
                };
                this_rdc.rate = mv_cost + intrabc_cost1;
                this_rdc.dist = 0;
                let mut skippable = 0i32;
                ops.pred_var_ffi(PredVarFfi::BlockYrd(
                    bsize,
                    (cur_tx as i32).min(TX_16X16 as i32) as TX_SIZE,
                    this_rdc,
                    &mut skippable,
                ));
                if fi.num_planes > 1 {
                    let mut rdc_uv = invalid_rd_stats();
                    ops.pred_var_ffi(PredVarFfi::ModelRdUv(bsize, &mut rdc_uv, 1, 2));
                    this_rdc.rate += rdc_uv.rate;
                    this_rdc.dist += rdc_uv.dist;
                }
                this_rdc.rdcost = rdcost_calc(this_rdc.rate, this_rdc.dist, rdmult);
                *best_dv = ops.with_mi(|mi| {
                    let dv_saved = mi.mv[0];
                    mi.set_use_intrabc(ori_use_ibc);
                    mi.mv[0] = ori_mv0;
                    mi.mode = ori_mode;
                    mi.ref_frame[0] = ori_ref0;
                    dv_saved
                });
            }
        }

        ops.with_x(|x| {
            for i in 0..fi.num_planes as usize {
                x.e_mbd.plane[i].pre[0] = ori_pre[i];
            }
        });
    }

    pub(super) fn pick_intra_mode(
        ops: &mut impl NonrdOps,
        rd_cost: &mut RD_STATS,
        bsize: BLOCK_SIZE,
    ) {
        let fi = ops.read_frame_info(bsize);
        let IntraMiscFfiRes::IntraArgs(mut args) =
            ops.intra_misc_ffi(IntraMiscFfi::InitEstimateIntraArgs)
        else {
            unreachable!()
        };
        let (
            mi_row,
            mi_col,
            source_variance,
            tx_mode_search_type,
            lossless_seg,
            up_avail,
            left_avail,
            rdmult,
        ) = ops.with_x_ref(|x| {
            (
                x.e_mbd.mi_row,
                x.e_mbd.mi_col,
                x.source_variance,
                x.txfm_search_params.tx_mode_search_type,
                x.e_mbd.lossless,
                x.e_mbd.up_available,
                x.e_mbd.left_available,
                x.rdmult,
            )
        });
        let seg_id = ops.mi().segment_id() as usize;
        let tx_size = select_intra_tx_size(
            bsize,
            tx_mode_search_type,
            fi.base_qindex,
            source_variance,
            mi_row,
            mi_col,
        );
        ops.set_mi(MiField::TxSize(tx_size));
        c_assert!(
            lossless_seg[seg_id] == 0 || tx_size as i32 == TX_4X4 as i32,
            c"IMPLIES(xd->lossless[mi->segment_id], mi->tx_size == TX_4X4)",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            1796,
            c"av1_nonrd_pick_intra_mode"
        );
        let tx_bsize = txsize_to_bsize[tx_size as usize];
        if fi.prune_intra_mode_using_best_sad_so_far && bsize == tx_bsize {
            args.prune_mode_based_on_sad = true;
        }

        let IntraMiscFfiRes::ModePair(above_mode, left_mode) =
            ops.intra_misc_ffi(IntraMiscFfi::ReadAboveLeftModes)
        else {
            unreachable!()
        };
        let above_ctx = intra_mode_context[above_mode as usize] as usize;
        let left_ctx = intra_mode_context[left_mode as usize] as usize;
        let bmode_costs = ops.with_x_ref(|x| x.mode_costs.y_mode_costs[above_ctx][left_ctx]);
        let flat_blocks_screen = fi.content == AOM_CONTENT_SCREEN as u32
            && fi.oxcf_mode == REALTIME as i32
            && source_variance == 0
            && bsize as i32 >= BLOCK_32X32 as i32;

        init_mbmi_nonrd(
            ops,
            DC_PRED as PREDICTION_MODE,
            INTRA_FRAME as MV_REFERENCE_FRAME,
            NONE_FRAME as MV_REFERENCE_FRAME,
            fi.interp_filter,
        );
        ops.set_mi(MiField::Mv([int_mv { as_int: INVALID_MV }; 2]));

        let skip_ctx = query_i32(ops, NonrdQuery::SkipTxfmCtx) as usize;
        let skip_txfm_cost = ops.with_x_ref(|x| x.mode_costs.skip_txfm_cost[skip_ctx]);
        let mut this_rdc = invalid_rd_stats();
        let (mut best_rdc, mut best_mode) = pick_intra_mode_loop_core(
            source_variance,
            mi_row,
            mi_col,
            bsize,
            fi.prune_h_pred_using_best_mode_so_far,
            fi.enable_intra_mode_pruning_using_neighbors,
            up_avail,
            left_avail,
            above_mode,
            left_mode,
            flat_blocks_screen,
            &bmode_costs,
            skip_txfm_cost,
            rdmult,
            |this_mode| {
                this_rdc.rate = 0;
                this_rdc.dist = 0;
                args.mode = this_mode;
                args.skippable = 1;
                ops.set_mi(MiField::Mode(this_mode));
                ops.intra_misc_ffi(IntraMiscFfi::ForeachEstimateIntra(
                    bsize,
                    &mut args,
                    &mut this_rdc,
                ));
                (this_rdc, args.skippable)
            },
        );

        let mi_bsize = ops.mi().bsize;
        let (try_palette, palette_thresh) = should_try_palette_intra(
            fi.enable_palette,
            fi.allow_screen_content_tools,
            mi_bsize,
            fi.prune_palette_search_nonrd,
            args.prune_mode_based_on_sad,
            args.best_sad,
            source_variance,
        );
        let mut palette_selected = false;
        if try_palette {
            ops.with_x(|x| x.color_palette_thresh = palette_thresh);
            ops.intra_misc_ffi(IntraMiscFfi::SearchPaletteLuma(
                bsize,
                0,
                &mut this_rdc,
                best_rdc.rdcost,
            ));
            if this_rdc.rdcost < best_rdc.rdcost {
                palette_selected = true;
                best_mode = DC_PRED as PREDICTION_MODE;
                ops.with_mi(|mi| {
                    mi.mv[0] = int_mv { as_int: INVALID_MV };
                    mi.mv[1] = int_mv { as_int: INVALID_MV };
                });
                best_rdc.rate = this_rdc.rate;
                best_rdc.dist = this_rdc.dist;
                best_rdc.rdcost = this_rdc.rdcost;
                ops.with_tx_maps(fi.ctx_num_4x4_blk as usize, |xd_m, ctx_m| {
                    if xd_m[0] as i32 != DCT_DCT as i32 {
                        ctx_m.copy_from_slice(xd_m);
                    }
                });
            } else {
                ops.with_mi(|mi| mi.palette_mode_info = ZERO_PALETTE_MODE_INFO);
            }
        }

        if should_try_intrabc_intra(
            fi.rt_use_intrabc,
            fi.allow_intrabc,
            bsize,
            fi.rt_prune_intrabc_nonrd,
            palette_selected,
        ) {
            let mut best_dv = int_mv { as_int: 0 };
            search_intrabc_nonrd(ops, &fi, bsize, &mut this_rdc, &mut best_dv);
            if this_rdc.rdcost < best_rdc.rdcost {
                best_rdc = this_rdc;
                best_mode = DC_PRED as PREDICTION_MODE;
                ops.with_mi(|mi| {
                    mi.set_use_intrabc(1);
                    mi.mv[0] = best_dv;
                    mi.uv_mode = UV_DC_PRED as UV_PREDICTION_MODE;
                    mi.motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
                    mi.interp_filters = av1_broadcast_interp_filter(BILINEAR);
                    mi.palette_mode_info = ZERO_PALETTE_MODE_INFO;
                    mi.inter_tx_size = [mi.tx_size; 16];
                });
            } else {
                ops.with_mi(|mi| mi.set_use_intrabc(0));
            }
        }

        ops.with_mi(|mi| {
            mi.mode = best_mode;
            mi.uv_mode = UV_DC_PRED as UV_PREDICTION_MODE;
        });
        *rd_cost = best_rdc;
        if fi.is_lossless {
            ops.with_x(|x| x.txfm_search_info.skip_txfm = 0);
        }
        store_coding_context(ops);
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn setup_compound_params_from_comp_idx(
        ops: &mut impl NonrdOps,
        fi: &NonrdFrameInfo,
        yv12_mb: &mut [[buf_2d; 3]; 8],
        this_mode: PREDICTION_MODE,
        ref_frame: MV_REFERENCE_FRAME,
        ref_frame2: MV_REFERENCE_FRAME,
        frame_mv: &mut [[int_mv; 8]; 25],
        use_ref_frame_mask: &[i32; 8],
        comp_index: i32,
        comp_use_zero_zeromv_only: bool,
        last_comp_ref_frame: &mut MV_REFERENCE_FRAME,
        bsize: BLOCK_SIZE,
    ) -> bool {
        let rf = if fi.is_rt_lag {
            COMP_REF_MODE_SET_FULL[comp_index as usize].ref_frame
        } else {
            COMP_REF_MODE_SET[comp_index as usize].ref_frame
        };
        let (src_var, cs_g, cs_alt) = ops.with_x_ref(|x| {
            (
                x.source_variance,
                x.color_sensitivity_sb_g,
                x.color_sensitivity_sb_alt,
            )
        });
        if !allow_compound_candidate(
            this_mode,
            ref_frame2,
            src_var,
            bsize,
            cs_g,
            cs_alt,
            comp_use_zero_zeromv_only,
            fi.ref_frame_comp_nonrd,
            fi.ref_frame_flags,
        ) {
            return false;
        }
        let mut ref_mv_idx = 0i32;
        if *last_comp_ref_frame != rf[1] {
            if use_ref_frame_mask[rf[1] as usize] == 0 {
                ops.motion_ffi(MotionFfi::SetupCompPred(
                    rf[1],
                    &mut yv12_mb[rf[1] as usize],
                    fi.num_planes,
                ));
            }
            let rfc = query_i32(ops, NonrdQuery::RefFrameType(rf)) as MV_REFERENCE_FRAME;
            ops.with_x(|x| {
                x.mbmi_ext.mode_context[rfc as usize] = 0;
                x.mbmi_ext.ref_mv_count[rfc as usize] = u8::MAX;
            });
            ops.motion_ffi(MotionFfi::FindMvRefs(rfc));
            ref_mv_idx = ops.mi().ref_mv_idx() as i32 + 1;
            *last_comp_ref_frame = rf[1];
        }
        ops.with_mi(|mi| {
            mi.ref_frame[0] = ref_frame;
            mi.ref_frame[1] = ref_frame2;
            mi.set_compound_idx(1);
            mi.set_comp_group_idx(0);
            mi.interinter_comp.type_0 = COMPOUND_AVERAGE as COMPOUND_TYPE;
        });
        let ref_frame_comp =
            query_i32(ops, NonrdQuery::RefFrameType([ref_frame, ref_frame2])) as usize;
        let (mv0_int, mv1_int) = if this_mode as i32 == GLOBAL_GLOBALMV as i32 {
            (0u32, 0u32)
        } else if this_mode as i32 == NEAREST_NEARESTMV as i32 {
            ops.with_x_ref(|x| {
                let e = x.e_mbd.ref_mv_stack[ref_frame_comp][0];
                (super::mv_bits(e.this_mv).0, super::mv_bits(e.comp_mv).0)
            })
        } else if this_mode as i32 == NEAR_NEARMV as i32 {
            ops.with_x_ref(|x| {
                let e = x.e_mbd.ref_mv_stack[ref_frame_comp][ref_mv_idx as usize];
                (super::mv_bits(e.this_mv).0, super::mv_bits(e.comp_mv).0)
            })
        } else {
            (
                super::mv_bits(frame_mv[this_mode as usize][ref_frame as usize]).0,
                super::mv_bits(frame_mv[this_mode as usize][ref_frame2 as usize]).0,
            )
        };
        if this_mode as i32 == GLOBAL_GLOBALMV as i32
            || this_mode as i32 == NEAREST_NEARESTMV as i32
            || this_mode as i32 == NEAR_NEARMV as i32
        {
            frame_mv[this_mode as usize][ref_frame as usize] = int_mv { as_int: mv0_int };
            frame_mv[this_mode as usize][ref_frame2 as usize] = int_mv { as_int: mv1_int };
        }
        if this_mode as i32 != GLOBAL_GLOBALMV as i32 && mv0_int == 0 && mv1_int == 0 {
            return false;
        }
        true
    }

    pub(super) fn pick_inter_mode_sb(
        ops: &mut impl NonrdOps,
        rd_cost: &mut RD_STATS,
        bsize: BLOCK_SIZE,
    ) {
        let fi = ops.read_frame_info(bsize);
        let segment_id = ops.mi().segment_id();
        let num_inter_modes = if fi.is_rt_lag {
            NUM_INTER_MODES_FULL
        } else {
            NUM_INTER_MODES
        };
        let mut check_globalmv = fi.check_globalmv_on_single_ref;
        let reuse_inter_pred =
            i32::from(fi.reuse_inter_pred_nonrd != 0 && fi.bit_depth == AOM_BITS_8 as u32);

        let mut this_mode_pred: Option<u8> = None;
        let mut best_pred_slot: Option<u8> = None;

        let mut best_pickmode = init_best_pickmode();
        let mut best_rdc = invalid_rd_stats();
        let mut this_rdc = invalid_rd_stats();
        *rd_cost = invalid_rd_stats();

        let mut vars = [[u32::MAX; 8]; 4];
        let mut uv_dist = [[i64::MAX; 8]; 4];
        let mut yv12_mb = [[ZERO_BUF_2D; 3]; 8];
        let mut frame_mv = [[int_mv { as_int: 0 }; 8]; 25];
        let mut frame_mv_best = [[int_mv { as_int: 0 }; 8]; 25];
        let mut single_inter_mode_costs = [[0i32; 8]; 4];
        let mut use_ref_frame_mask = [0i32; 8];
        let mut mode_checked = [[0u8; 8]; 25];
        let mut use_scaled_ref_frame = [false; 8];

        let bh = block_size_high[bsize as usize] as i32;
        let bw = block_size_wide[bsize as usize] as i32;
        let pixels_in_block = bh * bw;
        let (mut orig_dst, mi_row, mi_col) = ops.with_x_ref(|x| {
            (
                x.e_mbd.plane[AOM_PLANE_Y as usize].dst,
                x.e_mbd.mi_row,
                x.e_mbd.mi_col,
            )
        });
        let PredVarFfiRes::Scale(sf_no_scale) =
            ops.pred_var_ffi(PredVarFfi::SetupScaleFactorsNoScale(fi.width, fi.height))
        else {
            unreachable!()
        };

        if reuse_inter_pred != 0 {
            ops.pred_var_ffi(PredVarFfi::InitPredPool(bw, pixels_in_block as usize));
        }

        let (svc_r, svc_c) = compute_svc_mv(
            fi.use_svc,
            fi.svc_spatial_layer_id,
            fi.svc_has_lower_quality_layer,
            fi.svc_prev_phase,
            fi.width,
            fi.height,
        );
        let svc_mv = int_mv {
            as_mv: MV {
                row: svc_r,
                col: svc_c,
            },
        };

        // --- set_params_nonrd_pick_inter_mode ---
        let intra_inter_ctx = query_i32(ops, NonrdQuery::IntraInterCtx) as usize;
        let add_comp = fi.reference_mode as i32 == REFERENCE_MODE_SELECT as i32
            && is_comp_ref_allowed(bsize) != 0;
        let comp_ctx = if add_comp {
            query_i32(ops, NonrdQuery::CompRefTypeCtx) as usize
        } else {
            0
        };
        let (intra_inter_cost, comp_cost_1, single_ref_0, force_zeromv_skip) = ops.with_x(|x| {
            x.color_sensitivity = x.color_sensitivity_sb;
            x.txfm_search_info.skip_txfm = 0;
            for w in &mut x.warp_sample_info[..REF_FRAMES as usize] {
                w.num = -1;
            }
            (
                x.mode_costs.intra_inter_cost[intra_inter_ctx],
                if add_comp {
                    x.mode_costs.comp_ref_type_cost[comp_ctx][1]
                } else {
                    0
                },
                x.mode_costs.single_ref_cost[0],
                x.force_zeromv_skip_for_blk,
            )
        });
        let ref_costs_single = estimate_single_ref_frame_costs(
            fi.seg_ref_active,
            intra_inter_cost,
            comp_cost_1,
            add_comp,
            &single_ref_0,
            fi.is_rt_lag,
        );
        ops.with_mi(|mi| {
            mi.bsize = bsize;
            mi.ref_frame[0] = NONE_FRAME as MV_REFERENCE_FRAME;
            mi.ref_frame[1] = NONE_FRAME as MV_REFERENCE_FRAME;
        });

        let mut force_skip_low_temp_var = 0i32;
        if (fi.ref_frame_flags & AOM_LAST_FLAG as i32) != 0 {
            ops.motion_ffi(MotionFfi::FindPredictors(
                LAST_FRAME as MV_REFERENCE_FRAME,
                &mut frame_mv,
                &mut yv12_mb,
                bsize,
                force_skip_low_temp_var,
                force_zeromv_skip,
                &mut use_scaled_ref_frame[LAST_FRAME as usize],
            ));
        }
        if !fi.is_rt_lag {
            let (nr_prune, src_var, src_sad, cs_g, cs_alt, pred_mv_sad_last) =
                ops.with_x_ref(|x| {
                    (
                        x.nonrd_prune_ref_frame_search,
                        x.source_variance,
                        x.content_state_sb.source_sad_nonrd as u32,
                        x.color_sensitivity_sb_g,
                        x.color_sensitivity_sb_alt,
                        x.pred_mv_sad[LAST_FRAME as usize],
                    )
                });
            let mask_input = RefMaskInput {
                set_ref_frame_config: fi.set_ref_frame_config,
                use_nonrd_altref_frame: fi.use_nonrd_altref_frame,
                ref_frame_flags: fi.ref_frame_flags,
                frames_since_golden: fi.frames_since_golden,
                gf_temporal_ref: fi.gf_temporal_ref,
                short_circuit_low_temp_var: fi.short_circuit_low_temp_var,
                nonrd_prune_ref_frame_search: nr_prune,
                force_zeromv_skip_for_blk: force_zeromv_skip,
                bsize,
                seg_ref_frame: fi.seg_ref_frame,
                content: fi.content,
                source_variance: src_var,
                source_sad_nonrd: src_sad,
                color_sensitivity_sb_g: cs_g,
                color_sensitivity_sb_alt: cs_alt,
                pred_mv_sad_last,
                width: fi.width,
                height: fi.height,
                svc_spatial_layer_id: fi.svc_spatial_layer_id,
                svc_golden_matches_superframe: fi.svc_golden_matches_superframe,
            };
            let is_small_sb = fi.sb_size as i32 == BLOCK_64X64 as i32;
            compute_ref_frame_use_mask(
                &mask_input,
                &mut use_ref_frame_mask,
                &mut force_skip_low_temp_var,
                || {
                    query_i32(
                        ops,
                        NonrdQuery::ForceSkipLowTempVar(is_small_sb, mi_row, mi_col, bsize),
                    )
                },
            );
        } else {
            for rf in LAST_FRAME as usize..=ALTREF_FRAME as usize {
                use_ref_frame_mask[rf] = fi.ref_frame_flags & (1 << (rf as i32 - 1));
            }
        }

        let (
            color_sens_init,
            nr_prune_x,
            pred_mv_sad_last,
            source_sad_nonrd,
            source_variance,
            tx_mode_search_type,
        ) = ops.with_x_ref(|x| {
            (
                x.color_sensitivity,
                x.nonrd_prune_ref_frame_search,
                x.pred_mv_sad[LAST_FRAME as usize],
                x.content_state_sb.source_sad_nonrd as u32,
                x.source_variance,
                x.txfm_search_params.tx_mode_search_type,
            )
        });
        let skip_pred_mv = i32::from(
            force_zeromv_skip != 0
                || (nr_prune_x > 2 && color_sens_init[0] != 2 && color_sens_init[1] != 2),
        );
        for rf in (LAST_FRAME as usize + 1)..=ALTREF_FRAME as usize {
            if use_ref_frame_mask[rf] != 0 {
                ops.motion_ffi(MotionFfi::FindPredictors(
                    rf as MV_REFERENCE_FRAME,
                    &mut frame_mv,
                    &mut yv12_mb,
                    bsize,
                    force_skip_low_temp_var,
                    skip_pred_mv,
                    &mut use_scaled_ref_frame[rf],
                ));
            }
        }

        let mut comp_use_zero_zeromv_only = false;
        let mut tot_num_comp_modes = if fi.is_rt_lag {
            NUM_COMP_INTER_MODES_RT_FULL
        } else {
            NUM_COMP_INTER_MODES_RT
        };
        if fi.use_comp_ref_nonrd != 0 && is_comp_ref_allowed(bsize) != 0 {
            if bsize as i32 > BLOCK_16X16 as i32 {
                comp_use_zero_zeromv_only = fi.check_only_zero_zeromv_on_large_blocks;
            } else {
                tot_num_comp_modes = 0;
            }
        } else {
            tot_num_comp_modes = 0;
        }
        if fi.seg_ref_active {
            tot_num_comp_modes = 0;
        }

        let thresh_sad_pred =
            compute_thresh_sad_pred(pred_mv_sad_last, fi.nonrd_prune_ref_frame_search_sf);
        let cb_pred_filter_search = if source_sad_nonrd > kVeryLowSad as u32 {
            fi.cb_pred_filter_search_sf
        } else {
            0
        };
        let (filter_search_enabled_blk, filt_select) = {
            let both_inter = fi
                .left_nb
                .is_some_and(|l| l.ref_frame0 as i32 > INTRA_FRAME as i32)
                && fi
                    .above_nb
                    .is_some_and(|a| a.ref_frame0 as i32 > INTRA_FRAME as i32);
            let (l_int, a_int, l_xf) = if both_inter {
                let (li, lxf) = super::read_filter_x(fi.left_nb.unwrap().interp_filters);
                let (ai, _) = super::read_filter_x(fi.above_nb.unwrap().interp_filters);
                (li, ai, lxf)
            } else {
                (0, 0, 0)
            };
            is_filter_search_enabled_blk(
                fi.use_nonrd_filter_search,
                cb_pred_filter_search,
                both_inter,
                l_int,
                a_int,
                l_xf,
                mi_row,
                mi_col,
                bsize,
                fi.frame_number,
                segment_id as i32,
            )
        };

        init_mbmi_nonrd(
            ops,
            DC_PRED as PREDICTION_MODE,
            NONE_FRAME as MV_REFERENCE_FRAME,
            NONE_FRAME as MV_REFERENCE_FRAME,
            fi.interp_filter,
        );
        let init_tx = (max_txsize_lookup[bsize as usize] as i32)
            .min(tx_mode_to_biggest_tx_size[tx_mode_search_type as usize] as i32)
            .min(TX_16X16 as i32) as TX_SIZE;
        ops.set_mi(MiField::TxSize(init_tx));

        let (
            inter_compound_mode_cost,
            newmv_mode_cost,
            zeromv_mode_cost,
            refmv_mode_cost,
            drl_mode_cost0,
            thresh_freq_fact_blk,
            rdmult,
            sb_me_partition,
            uv_sub,
        ) = ops.with_x_ref(|x| {
            (
                x.mode_costs.inter_compound_mode_cost,
                x.mode_costs.newmv_mode_cost,
                x.mode_costs.zeromv_mode_cost,
                x.mode_costs.refmv_mode_cost,
                x.mode_costs.drl_mode_cost0,
                x.thresh_freq_fact[bsize as usize],
                x.rdmult,
                x.sb_me_partition,
                (
                    x.e_mbd.plane[AOM_PLANE_U as usize].subsampling_x,
                    x.e_mbd.plane[AOM_PLANE_U as usize].subsampling_y,
                ),
            )
        });
        let mode_set_slice: &[REF_MODE] = if fi.is_rt_lag {
            &REF_MODE_SET_FULL
        } else {
            &REF_MODE_SET
        };
        fill_single_inter_mode_costs(
            &mut single_inter_mode_costs,
            mode_set_slice,
            &inter_compound_mode_cost,
            &newmv_mode_cost,
            &zeromv_mode_cost,
            &refmv_mode_cost,
            |rf0| {
                query_i32(
                    ops,
                    NonrdQuery::ModeContextAnalyzer([rf0, NONE_FRAME as MV_REFERENCE_FRAME]),
                ) as i16
            },
        );

        let mut last_comp_ref_frame = NONE_FRAME as MV_REFERENCE_FRAME;
        let (pd_w, pd_h, sx, sy, bd_y) = ops.with_x_ref(|x| {
            let pd = &x.e_mbd.plane[0];
            (
                pd.width as i32,
                pd.height as i32,
                pd.subsampling_x,
                pd.subsampling_y,
                x.e_mbd.bd,
            )
        });
        let PredVarFfiRes::InterParams(mut inter_pred_params_sr) =
            ops.pred_var_ffi(PredVarFfi::InitInterBlockParams(
                pd_w,
                pd_h,
                mi_row * MI_SIZE,
                mi_col * MI_SIZE,
                sx,
                sy,
                bd_y,
            ))
        else {
            unreachable!()
        };
        inter_pred_params_sr.conv_params = get_conv_params(0, AOM_PLANE_Y, bd_y);

        ops.with_x(|x| {
            x.block_is_zero_sad =
                i32::from(source_sad_nonrd == kZeroSad as u32 || fi.seg_skip_active);
        });
        if fi.content == AOM_CONTENT_SCREEN as u32
            && force_zeromv_skip == 0
            && source_sad_nonrd != kZeroSad as u32
            && source_variance == 0
            && (bsize as i32) < fi.sb_size as i32
            && use_ref_frame_mask[LAST_FRAME as usize] != 0
            && yv12_mb[LAST_FRAME as usize][0].width == fi.width
            && yv12_mb[LAST_FRAME as usize][0].height == fi.height
        {
            let PredVarFfiRes::I32(y_sad) = ops.pred_var_ffi(PredVarFfi::SdfLastRef(0, bsize))
            else {
                unreachable!()
            };
            if y_sad == 0 {
                ops.with_x(|x| x.block_is_zero_sad = 1);
            }
        }

        let mut sb_me_has_been_tested = 0i32;
        let sb_me_block = compute_sb_me_block(sb_me_partition, fi.sb_size, bsize);
        ops.with_x(|x| {
            x.sb_me_block = sb_me_block;
            x.min_dist_inter_uv = i64::MAX;
        });

        let mut best_early_term = 0i32;
        let mut sse_zeromv_norm = u32::MAX;
        let mut force_mv_inter_layer = 0i32;

        for idx in 0..(num_inter_modes + tot_num_comp_modes) {
            if fi.skip_compound_based_on_var
                && idx == num_inter_modes
                && skip_comp_based_on_var(&vars, bsize)
            {
                break;
            }
            let mut is_single_pred = true;
            let this_mode: PREDICTION_MODE;
            let ref_frame: MV_REFERENCE_FRAME;
            let ref_frame2: MV_REFERENCE_FRAME;

            if idx == 0 && force_zeromv_skip == 0 {
                if fi.content == AOM_CONTENT_SCREEN as u32
                    && use_ref_frame_mask[GOLDEN_FRAME as usize] != 0
                {
                    ops.with_x(|x| {
                        if x.color_sensitivity_sb_g[0] == 1 {
                            x.color_sensitivity[0] = 1;
                        }
                        if x.color_sensitivity_sb_g[1] == 1 {
                            x.color_sensitivity[1] = 1;
                        }
                    });
                }
                let (pred_mv0_last, pred_mv1_last, mut cs, force_color_check) =
                    ops.with_x_ref(|x| {
                        (
                            x.pred_mv0_sad[LAST_FRAME as usize],
                            x.pred_mv1_sad[LAST_FRAME as usize],
                            x.color_sensitivity,
                            x.force_color_check_block_level,
                        )
                    });
                if use_ref_frame_mask[LAST_FRAME as usize] != 0 && pred_mv0_last != i32::MAX {
                    let y_sad = select_y_sad_for_color_sensitivity(
                        pred_mv0_last,
                        pred_mv1_last,
                        read_safe_mv(frame_mv[NEARMV as usize][LAST_FRAME as usize]),
                        read_safe_mv(frame_mv[NEARESTMV as usize][LAST_FRAME as usize]),
                    );
                    let noise_level = if fi.noise_estimate_enabled != 0 {
                        query_i32(ops, NonrdQuery::NoiseLevel) as NOISE_LEVEL
                    } else {
                        kLow
                    };
                    compute_color_sensitivity_core(
                        bsize,
                        fi.sb_size,
                        fi.subsampling_x,
                        fi.subsampling_y,
                        source_sad_nonrd as i32,
                        fi.width,
                        fi.height,
                        fi.content,
                        fi.high_source_sad,
                        fi.percent_blocks_with_motion,
                        fi.frame_source_sad,
                        noise_level,
                        force_color_check,
                        source_variance,
                        y_sad,
                        source_variance,
                        fi.num_planes,
                        &mut cs,
                        |plane, bs| match ops.pred_var_ffi(PredVarFfi::SdfLastRef(plane, bs)) {
                            PredVarFfiRes::I32(v) => v,
                            _ => unreachable!(),
                        },
                    );
                    ops.with_x(|x| x.color_sensitivity = cs);
                }
            }

            if idx >= num_inter_modes {
                let comp_index = idx - num_inter_modes;
                let comp_entry = if fi.is_rt_lag {
                    COMP_REF_MODE_SET_FULL[comp_index as usize]
                } else {
                    COMP_REF_MODE_SET[comp_index as usize]
                };
                this_mode = comp_entry.pred_mode;
                ref_frame = comp_entry.ref_frame[0];
                ref_frame2 = comp_entry.ref_frame[1];
                c_assert!(
                    ref_frame as i32 == LAST_FRAME as i32,
                    c"*ref_frame == LAST_FRAME",
                    c"upstream/aom/av1/encoder/nonrd_pickmode.c",
                    2695,
                    c"skip_inter_mode_nonrd"
                );
                c_assert!(
                    this_mode as i32 == GLOBAL_GLOBALMV as i32
                        || this_mode as i32 == NEAREST_NEARESTMV as i32,
                    c"*this_mode == GLOBAL_GLOBALMV || *this_mode == NEAREST_NEARESTMV",
                    c"upstream/aom/av1/encoder/nonrd_pickmode.c",
                    2696,
                    c"skip_inter_mode_nonrd"
                );
                if !setup_compound_params_from_comp_idx(
                    ops,
                    &fi,
                    &mut yv12_mb,
                    this_mode,
                    ref_frame,
                    ref_frame2,
                    &mut frame_mv,
                    &use_ref_frame_mask,
                    comp_index,
                    comp_use_zero_zeromv_only,
                    &mut last_comp_ref_frame,
                    bsize,
                ) {
                    continue;
                }
                is_single_pred = false;
            } else {
                ref_frame2 = NONE_FRAME as MV_REFERENCE_FRAME;
                let entry = mode_set_slice[idx as usize];
                this_mode = entry.pred_mode;
                ref_frame = entry.ref_frame;
            }

            let (
                sb_me_mv_int,
                blk_zero_sad,
                cs_sb,
                cs_cur,
                nr_prune_cur,
                pmv_sad_r,
                pmv0_sad_r,
                pmv1_sad_r,
            ) = ops.with_x_ref(|x| {
                (
                    super::mv_bits(x.sb_me_mv).0,
                    x.block_is_zero_sad,
                    x.color_sensitivity_sb,
                    x.color_sensitivity,
                    x.nonrd_prune_ref_frame_search,
                    x.pred_mv_sad[ref_frame as usize],
                    x.pred_mv0_sad[ref_frame as usize],
                    x.pred_mv1_sad[ref_frame as usize],
                )
            });
            let skip_ctx_in = SkipInterModeCtx {
                is_one_pass_rt_lag: fi.is_rt_lag,
                is_src_frame_alt_ref: fi.is_src_frame_alt_ref,
                skip_newmv_mode_sad_screen: fi.skip_newmv_mode_sad_screen,
                high_source_sad: fi.high_source_sad,
                source_sad_nonrd,
                bsize,
                sb_me_block,
                sb_me_mv_as_int: sb_me_mv_int,
                seg_skip_active: fi.seg_skip_active,
                seg_ref_frame: fi.seg_ref_frame,
                use_svc: fi.use_svc,
                svc_spatial_layer_id: fi.svc_spatial_layer_id,
                svc_skip_mvsearch_last: fi.svc_skip_mvsearch_last,
                svc_skip_mvsearch_gf: fi.svc_skip_mvsearch_gf,
                svc_skip_mvsearch_altref: fi.svc_skip_mvsearch_altref,
                svc_mv_as_int: super::mv_bits(svc_mv).0,
                ref_frame_flags: fi.ref_frame_flags,
                force_zeromv_skip_for_blk: force_zeromv_skip,
                check_globalmv,
                prune_compoundmode_with_singlemode_var: fi.prune_compoundmode_with_singlemode_var,
                content: fi.content,
                source_metrics_sb_nonrd: fi.source_metrics_sb_nonrd,
                block_is_zero_sad: blk_zero_sad,
                color_sensitivity_sb: cs_sb,
                color_sensitivity: cs_cur,
                source_variance,
                skip_newmv_flat_blocks_screen: fi.skip_newmv_flat_blocks_screen,
                nonrd_prune_ref_frame_search_x: nr_prune_cur,
                nonrd_prune_ref_frame_search_sf: fi.nonrd_prune_ref_frame_search_sf,
                sse_zeromv_norm,
                nonrd_aggressive_skip: fi.nonrd_aggressive_skip,
                increase_source_sad_thresh: fi.increase_source_sad_thresh,
                force_skip_low_temp_var,
                thresh_sad_pred,
                pred_mv_sad_ref: pmv_sad_r,
                pred_mv0_sad_ref: pmv0_sad_r,
                pred_mv1_sad_ref: pmv1_sad_r,
                frames_since_golden: fi.frames_since_golden,
                best_rdcost: best_rdc.rdcost,
                best_mode_skip_txfm: best_pickmode.best_mode_skip_txfm,
            };
            let mut write_svc_mv = false;
            let decision = check_skip_inter_mode_before_mi(
                &skip_ctx_in,
                this_mode,
                ref_frame,
                is_single_pred,
                &use_ref_frame_mask,
                &mode_checked,
                super::mv_bits(frame_mv[this_mode as usize][ref_frame as usize]).0,
                super::mv_bits(frame_mv[NEARESTMV as usize][LAST_FRAME as usize]).0,
                super::mv_bits(frame_mv[NEARMV as usize][LAST_FRAME as usize]).0,
                &mut force_mv_inter_layer,
                &mut write_svc_mv,
            );
            if write_svc_mv {
                frame_mv[this_mode as usize][ref_frame as usize] = svc_mv;
            }
            match decision {
                SkipDecision::Skip => continue,
                SkipDecision::KeepEarly => {}
                SkipDecision::KeepAfterMiUpdate => {
                    ops.with_mi(|mi| {
                        mi.mode = this_mode;
                        mi.ref_frame[0] = ref_frame;
                        mi.ref_frame[1] = ref_frame2;
                    });
                    let (s0_eq, s1_eq) = if !is_single_pred {
                        let sm0 = compound_ref0_mode(this_mode) as usize;
                        let sm1 = compound_ref1_mode(this_mode) as usize;
                        (
                            super::mv_bits(frame_mv[sm0][ref_frame as usize]).0
                                == super::mv_bits(frame_mv[this_mode as usize][ref_frame as usize])
                                    .0,
                            super::mv_bits(frame_mv[sm1][ref_frame2 as usize]).0
                                == super::mv_bits(
                                    frame_mv[this_mode as usize][ref_frame2 as usize],
                                )
                                .0,
                        )
                    } else {
                        (false, false)
                    };
                    if check_skip_inter_mode_after_mi(
                        &skip_ctx_in,
                        this_mode,
                        ref_frame,
                        ref_frame2,
                        is_single_pred,
                        super::mv_bits(frame_mv[this_mode as usize][ref_frame as usize]).0,
                        s0_eq,
                        s1_eq,
                        &mode_checked,
                        &vars,
                        &uv_dist,
                        &fi.rd_threshes_blk,
                        &thresh_freq_fact_blk,
                    ) {
                        continue;
                    }
                }
            }

            ops.with_x(|x| {
                for plane in 0..MAX_MB_PLANE as usize {
                    x.e_mbd.plane[plane].pre[0] = yv12_mb[ref_frame as usize][plane];
                    if !is_single_pred {
                        x.e_mbd.plane[plane].pre[1] = yv12_mb[ref_frame2 as usize][plane];
                    }
                }
            });
            ops.with_mi(|mi| {
                mi.ref_frame[0] = ref_frame;
                mi.ref_frame[1] = ref_frame2;
            });
            ops.pred_var_ffi(PredVarFfi::SetRefPtrs(ref_frame, ref_frame2));
            ops.with_x(|x| {
                if use_scaled_ref_frame[ref_frame as usize] {
                    x.e_mbd.block_ref_scale_factors[0] = &raw const sf_no_scale;
                }
                if !is_single_pred && use_scaled_ref_frame[ref_frame2 as usize] {
                    x.e_mbd.block_ref_scale_factors[1] = &raw const sf_no_scale;
                }
            });

            // --- handle_inter_mode_nonrd ---
            let mut inter_pred_params_cur = inter_pred_params_sr;
            let mut var = u32::MAX;
            let mut this_early_term = 0i32;
            let mut rate_mv = 0i32;
            let mut is_skippable = 0i32;
            let mut nonskip_rdc = invalid_rd_stats();

            if sb_me_block != 0
                && this_mode as i32 == NEWMV as i32
                && ref_frame as i32 == LAST_FRAME as i32
            {
                frame_mv[NEWMV as usize][LAST_FRAME as usize] = int_mv {
                    as_int: sb_me_mv_int,
                };
            } else if this_mode as i32 == NEWMV as i32 && force_mv_inter_layer == 0 {
                if search_new_mv(
                    ops,
                    &fi,
                    &mut frame_mv,
                    ref_frame,
                    bsize,
                    mi_row,
                    mi_col,
                    &mut rate_mv,
                    &best_rdc,
                ) != 0
                {
                    continue;
                }
            }

            let this_mv_int = super::mv_bits(frame_mv[this_mode as usize][ref_frame as usize]).0;
            if is_single_pred {
                let mut duplicate = false;
                let mut m = NEARESTMV as PREDICTION_MODE;
                while m as i32 <= NEWMV as i32 {
                    if m != this_mode
                        && mode_checked[m as usize][ref_frame as usize] != 0
                        && this_mv_int == super::mv_bits(frame_mv[m as usize][ref_frame as usize]).0
                    {
                        duplicate = true;
                        break;
                    }
                    m = m.wrapping_add(1);
                }
                if duplicate {
                    continue;
                }
            }

            if should_skip_newmv_screen_zero(
                this_mode,
                fi.content,
                fi.svc_spatial_layer_id,
                fi.source_metrics_sb_nonrd,
                this_mv_int,
                ref_frame,
                blk_zero_sad,
                cs_sb,
                fi.high_source_sad,
                source_variance,
            ) {
                continue;
            }

            let mv1_int = if is_single_pred {
                0
            } else {
                super::mv_bits(frame_mv[this_mode as usize][ref_frame2 as usize]).0
            };
            ops.set_mi(MiField::Mode(this_mode));
            let mv = [this_mv_int, mv1_int].map(|as_int| int_mv { as_int });
            ops.set_mi(MiField::Mv(mv));

            if reuse_inter_pred != 0 {
                if this_mode_pred.is_none() {
                    this_mode_pred = Some(3);
                } else {
                    let PredVarFfiRes::Slot(idx_buf) = ops.pred_var_ffi(PredVarFfi::GetPredBuffer)
                    else {
                        unreachable!()
                    };
                    this_mode_pred = Some(idx_buf);
                    ops.pred_var_ffi(PredVarFfi::SetXdDstToSlot(idx_buf, Some(bw)));
                }
            }

            ops.with_mi(|mi| mi.motion_mode = SIMPLE_TRANSLATION as MOTION_MODE);
            if fi.allow_warped_cfg {
                ops.set_mi(MiField::NumProjRef(1));
                if fi.switchable_motion_mode {
                    let MotionFfiRes::MotionMode(mm_allow) =
                        ops.motion_ffi(MotionFfi::MotionModeAllowed(fi.allow_warped_motion_feat))
                    else {
                        unreachable!()
                    };
                    if mm_allow as i32 == WARPED_CAUSAL as i32 {
                        let cur_n = ops.with_x_ref(|x| x.warp_sample_info[ref_frame as usize].num);
                        let n_samp = if cur_n < 0 {
                            let MotionFfiRes::I32(n) =
                                ops.motion_ffi(MotionFfi::FindSamples(ref_frame as usize))
                            else {
                                unreachable!()
                            };
                            ops.with_x(|x| x.warp_sample_info[ref_frame as usize].num = n);
                            n
                        } else {
                            cur_n
                        };
                        ops.set_mi(MiField::NumProjRef(n_samp as u8));
                    }
                }
            }

            let var_threshold = compute_compound_var_threshold(
                fi.prune_compoundmode_with_singlecompound_var,
                is_single_pred,
                fi.use_model_yrd_large != 0,
                this_mode,
                ref_frame,
                ref_frame2,
                &vars,
            );

            let cur_mv_safe = read_safe_mv(ops.mi().mv[0]);
            let is_mv_subpel = cur_mv_safe.is_subpel();
            let enable_filt_search_this_mode = if filter_search_enabled_blk == 2 {
                true
            } else {
                filter_search_enabled_blk != 0
                    && force_mv_inter_layer == 0
                    && is_single_pred
                    && (ref_frame as i32 == LAST_FRAME as i32 || nr_prune_cur == 0)
            };

            if is_mv_subpel && enable_filt_search_this_mode {
                search_filter_ref(
                    ops,
                    &fi,
                    &mut this_rdc,
                    &mut inter_pred_params_cur,
                    mi_row,
                    mi_col,
                    bsize,
                    reuse_inter_pred,
                    &mut this_mode_pred,
                    &mut this_early_term,
                    &mut var,
                    fi.use_model_yrd_large,
                    best_pickmode.best_sse,
                    is_single_pred,
                );
            } else if fi.allow_warped_cfg && this_mode as i32 == NEWMV as i32 {
                search_motion_mode(
                    ops,
                    &fi,
                    &mut this_rdc,
                    mi_row,
                    mi_col,
                    bsize,
                    &mut this_early_term,
                    fi.use_model_yrd_large,
                    &mut rate_mv,
                    best_pickmode.best_sse,
                );
                frame_mv[this_mode as usize][ref_frame as usize] = ops.mi().mv[0];
            } else {
                let filt = select_default_interp_filter(
                    fi.interp_filter,
                    force_mv_inter_layer,
                    is_mv_subpel,
                    cb_pred_filter_search,
                    filt_select,
                );
                ops.set_mi(MiField::Filters(filt));
                if is_single_pred {
                    let mv0 = super::mv_bits(ops.mi().mv[0]).1;
                    let sf0 = ops.with_x_ref(|x| x.e_mbd.block_ref_scale_factors[0]);
                    inter_pred_params_cur.scale_factors = sf0;
                    let PredVarFfiRes::Subpel(sp) = ops.pred_var_ffi(PredVarFfi::InitSubpelParams(
                        &mv0,
                        &mut inter_pred_params_cur,
                    )) else {
                        unreachable!()
                    };
                    ops.pred_var_ffi(PredVarFfi::BuildInterPredYNonrd(
                        &mut inter_pred_params_cur,
                        &sp,
                    ));
                } else {
                    ops.pred_var_ffi(PredVarFfi::BuildInterPred(
                        mi_row,
                        mi_col,
                        bsize,
                        AOM_PLANE_Y,
                        AOM_PLANE_Y,
                    ));
                }
                if fi.use_model_yrd_large != 0 {
                    model_skip_for_sb_y_large(
                        ops,
                        &fi,
                        bsize,
                        mi_row,
                        mi_col,
                        &mut this_rdc,
                        &mut this_early_term,
                        0,
                        best_pickmode.best_sse,
                        Some(&mut var),
                        var_threshold,
                    );
                } else {
                    model_rd_for_sb_y(
                        ops,
                        &fi,
                        bsize,
                        &mut this_rdc,
                        Some(&mut var),
                        0,
                        Some(&mut this_early_term),
                    );
                }
            }

            let updated_mv_int = super::mv_bits(frame_mv[this_mode as usize][ref_frame as usize]).0;
            if is_single_pred {
                vars[(this_mode as i32 - NEARESTMV as i32) as usize][ref_frame as usize] = var;
                if updated_mv_int == 0 {
                    vars[(GLOBALMV as i32 - NEARESTMV as i32) as usize][ref_frame as usize] = var;
                }
            }
            if !is_single_pred && var > var_threshold {
                if reuse_inter_pred != 0 {
                    ops.pred_var_ffi(PredVarFfi::FreePredBuffer(this_mode_pred));
                }
                continue;
            }
            if ref_frame as i32 == LAST_FRAME as i32 && updated_mv_int == 0 {
                sse_zeromv_norm = (this_rdc.sse
                    >> (b_width_log2_lookup[bsize as usize] as i32
                        + b_height_log2_lookup[bsize as usize] as i32))
                    as u32;
            }
            if fi.sse_early_term_inter_search != 0
                && early_term_inter_search_with_sse(
                    fi.sse_early_term_inter_search,
                    bsize,
                    this_rdc.sse,
                    best_pickmode.best_sse,
                    this_mode,
                ) != 0
            {
                if reuse_inter_pred != 0 {
                    ops.pred_var_ffi(PredVarFfi::FreePredBuffer(this_mode_pred));
                }
                continue;
            }

            let skip_ctx = query_i32(ops, NonrdQuery::SkipTxfmCtx) as usize;
            let (no_skip_txfm_cost, skip_txfm_cost, cur_cs) = ops.with_x_ref(|x| {
                (
                    x.mode_costs.skip_txfm_cost[skip_ctx][0],
                    x.mode_costs.skip_txfm_cost[skip_ctx][1],
                    x.color_sensitivity,
                )
            });
            let sse_y = this_rdc.sse;
            if this_early_term != 0 {
                this_rdc.skip_txfm = 1;
                this_rdc.rate = skip_txfm_cost;
                this_rdc.dist = this_rdc.sse << 4;
            } else {
                let mi_tx = ops.mi().tx_size;
                ops.pred_var_ffi(PredVarFfi::BlockYrd(
                    bsize,
                    mi_tx,
                    &mut this_rdc,
                    &mut is_skippable,
                ));
                finalize_yrd_skip_decision(
                    &mut this_rdc,
                    &mut nonskip_rdc,
                    rdmult,
                    skip_txfm_cost,
                    no_skip_txfm_cost,
                );
                if cur_cs[0] != 0 || cur_cs[1] != 0 {
                    let mut rdc_uv = RD_STATS {
                        rate: 0,
                        zero_rate: 0,
                        dist: 0,
                        rdcost: 0,
                        sse: 0,
                        skip_txfm: 0,
                    };
                    let uv_bsize = get_plane_block_size(bsize, uv_sub.0, uv_sub.1) as BLOCK_SIZE;
                    if cur_cs[0] != 0 {
                        ops.pred_var_ffi(PredVarFfi::BuildInterPred(
                            mi_row,
                            mi_col,
                            bsize,
                            AOM_PLANE_U,
                            AOM_PLANE_U,
                        ));
                    }
                    if cur_cs[1] != 0 {
                        ops.pred_var_ffi(PredVarFfi::BuildInterPred(
                            mi_row,
                            mi_col,
                            bsize,
                            AOM_PLANE_V,
                            AOM_PLANE_V,
                        ));
                    }
                    let PredVarFfiRes::I64(sse_uv) = ops.pred_var_ffi(PredVarFfi::ModelRdUv(
                        uv_bsize,
                        &mut rdc_uv,
                        AOM_PLANE_U,
                        AOM_PLANE_V,
                    )) else {
                        unreachable!()
                    };
                    ops.with_x(|x| {
                        if rdc_uv.dist < x.min_dist_inter_uv {
                            x.min_dist_inter_uv = rdc_uv.dist;
                        }
                    });
                    this_rdc.sse += sse_uv;
                    if this_rdc.skip_txfm != 0
                        && rdc_uv.skip_txfm == 0
                        && nonskip_rdc.rate != i32::MAX
                    {
                        this_rdc = nonskip_rdc;
                    }
                    if is_single_pred {
                        uv_dist[(this_mode as i32 - NEARESTMV as i32) as usize]
                            [ref_frame as usize] = rdc_uv.dist;
                    }
                    this_rdc.rate += rdc_uv.rate;
                    this_rdc.dist += rdc_uv.dist;
                    this_rdc.skip_txfm = u8::from(this_rdc.skip_txfm != 0 && rdc_uv.skip_txfm != 0);
                }
            }

            let mut this_best_mode = this_mode;
            this_rdc.rate += rate_mv;
            if !is_single_pred {
                let rf_cur = ops.mi().ref_frame;
                let mode_ctx = query_i32(ops, NonrdQuery::ModeContextAnalyzer(rf_cur)) as i16;
                this_rdc.rate += cost_mv_ref(
                    &inter_compound_mode_cost,
                    &newmv_mode_cost,
                    &zeromv_mode_cost,
                    &refmv_mode_cost,
                    this_mode,
                    mode_ctx,
                );
            } else {
                if this_mode as i32 != GLOBALMV as i32
                    && updated_mv_int
                        == super::mv_bits(frame_mv[GLOBALMV as usize][ref_frame as usize]).0
                {
                    let rft = query_i32(
                        ops,
                        NonrdQuery::RefFrameType([ref_frame, NONE_FRAME as MV_REFERENCE_FRAME]),
                    ) as usize;
                    let ref_mv_count = ops.with_x_ref(|x| x.mbmi_ext.ref_mv_count[rft]);
                    if is_globalmv_better(
                        this_mode,
                        ref_frame,
                        rate_mv,
                        &single_inter_mode_costs,
                        ref_mv_count,
                        &drl_mode_cost0,
                        |drl_idx| query_i32(ops, NonrdQuery::DrlCtx(rft, drl_idx)) as u8,
                    ) {
                        this_best_mode = GLOBALMV as PREDICTION_MODE;
                    }
                }
                this_rdc.rate += single_inter_mode_costs
                    [(this_best_mode as i32 - NEARESTMV as i32) as usize][ref_frame as usize];
            }
            if is_single_pred && updated_mv_int == 0 && var < u32::MAX {
                vars[(GLOBALMV as i32 - NEARESTMV as i32) as usize][ref_frame as usize] = var;
            }
            this_rdc.rate =
                (this_rdc.rate as u32).wrapping_add(ref_costs_single[ref_frame as usize]) as i32;
            this_rdc.rdcost = rdcost_calc(this_rdc.rate, this_rdc.dist, rdmult);

            let best_mode_mv = read_safe_mv(frame_mv[this_best_mode as usize][ref_frame as usize]);
            if fi.is_cbr && is_single_pred {
                let above_mv = fi.above_nb.and_then(|am| {
                    let amv = read_safe_mv(am.mv0);
                    (amv.as_int != INVALID_MV).then_some((amv.row as i32, amv.col as i32))
                });
                let left_mv = fi.left_nb.and_then(|lm| {
                    let lmv = read_safe_mv(lm.mv0);
                    (lmv.as_int != INVALID_MV).then_some((lmv.row as i32, lmv.col as i32))
                });
                this_rdc.rdcost = newmv_diff_bias(
                    above_mv,
                    left_mv,
                    this_best_mode,
                    this_rdc.rdcost,
                    bsize,
                    best_mode_mv.row as i32,
                    best_mode_mv.col as i32,
                    fi.speed,
                    source_variance,
                    source_sad_nonrd,
                );
            }

            mode_checked[this_mode as usize][ref_frame as usize] = 1;
            mode_checked[this_best_mode as usize][ref_frame as usize] = 1;
            if check_globalmv && best_mode_mv.manhattan_abs() < 2 {
                check_globalmv = false;
            }
            if sb_me_block != 0
                && ref_frame as i32 == LAST_FRAME as i32
                && best_mode_mv.as_int == sb_me_mv_int
            {
                sb_me_has_been_tested = 1;
            }

            if this_rdc.rdcost < best_rdc.rdcost {
                best_rdc = this_rdc;
                best_early_term = this_early_term;
                best_pickmode.best_sse = sse_y;
                best_pickmode.best_mode = this_best_mode;
                ops.with_mi(|mi| {
                    best_pickmode.best_motion_mode = mi.motion_mode;
                    best_pickmode.wm_params = mi.wm_params;
                    best_pickmode.num_proj_ref = mi.num_proj_ref as i32;
                    best_pickmode.best_pred_filter = mi.interp_filters;
                    best_pickmode.best_tx_size = mi.tx_size;
                    best_pickmode.best_ref_frame = mi.ref_frame[0];
                    best_pickmode.best_second_ref_frame = mi.ref_frame[1];
                });
                best_pickmode.best_mode_skip_txfm = this_rdc.skip_txfm;
                best_pickmode.best_mode_initial_skip_flag =
                    u8::from(nonskip_rdc.rate == i32::MAX && this_rdc.skip_txfm != 0);
                frame_mv_best[this_best_mode as usize][ref_frame as usize] =
                    frame_mv[this_best_mode as usize][ref_frame as usize];
                if ref_frame2 as i32 > NONE_FRAME as i32 {
                    frame_mv_best[this_best_mode as usize][ref_frame2 as usize] =
                        frame_mv[this_best_mode as usize][ref_frame2 as usize];
                }
                if reuse_inter_pred != 0 {
                    ops.pred_var_ffi(PredVarFfi::FreePredBuffer(best_pred_slot));
                    best_pred_slot = this_mode_pred;
                }
            } else if reuse_inter_pred != 0 {
                ops.pred_var_ffi(PredVarFfi::FreePredBuffer(this_mode_pred));
            }

            if best_early_term != 0 && (idx > 0 || fi.nonrd_aggressive_skip != 0) {
                ops.with_x(|x| x.txfm_search_info.skip_txfm = 1);
                if sb_me_block == 0 || sb_me_has_been_tested != 0 {
                    break;
                }
            }
        }

        ops.with_mi(|mi| {
            mi.mode = best_pickmode.best_mode;
            mi.motion_mode = best_pickmode.best_motion_mode;
            mi.wm_params = best_pickmode.wm_params;
            mi.num_proj_ref = best_pickmode.num_proj_ref as u8;
            mi.interp_filters = best_pickmode.best_pred_filter;
            mi.tx_size = best_pickmode.best_tx_size;
            mi.inter_tx_size = [best_pickmode.best_tx_size; 16];
            mi.ref_frame[0] = best_pickmode.best_ref_frame;
            mi.mv[0] = frame_mv_best[best_pickmode.best_mode as usize]
                [best_pickmode.best_ref_frame as usize];
            mi.mv[1] = int_mv { as_int: 0 };
            if best_pickmode.best_second_ref_frame as i32 > INTRA_FRAME as i32 {
                mi.ref_frame[1] = best_pickmode.best_second_ref_frame;
                mi.mv[1] = frame_mv_best[best_pickmode.best_mode as usize]
                    [best_pickmode.best_second_ref_frame as usize];
            }
            mi.angle_delta[PLANE_TYPE_Y as usize] = 0;
            mi.angle_delta[PLANE_TYPE_UV as usize] = 0;
            mi.filter_intra_mode_info.use_filter_intra = 0;
        });

        let force_palette_test = should_force_palette_test(
            fi.content,
            source_sad_nonrd,
            bsize,
            fi.high_source_sad,
            best_rdc.sse,
            source_variance,
        );
        let inter_forced_on_segment = fi.seg_ref_frame.is_some_and(|rf| rf != INTRA_FRAME as i32);
        let mut best_intra_sad_norm = u32::MAX;
        if force_zeromv_skip == 0 && !inter_forced_on_segment {
            ops.intra_misc_ffi(IntraMiscFfi::EstimateIntraMode(
                bsize,
                best_early_term,
                ref_costs_single[INTRA_FRAME as usize],
                reuse_inter_pred,
                &mut orig_dst,
                &mut this_mode_pred,
                &mut best_pred_slot,
                &mut best_rdc,
                &mut best_pickmode,
                &mut best_intra_sad_norm,
            ));
        }

        let cur_cs = ops.with_x_ref(|x| x.color_sensitivity);
        let skip_idtx_palette = should_skip_idtx_palette(
            cur_cs,
            source_sad_nonrd,
            fi.high_source_sad,
            fi.high_motion_content_screen_rtc,
            fi.frame_source_sad,
        );
        let prune_palette_inter =
            query_i32(ops, NonrdQuery::PrunePaletteInter(source_variance)) != 0;
        let try_palette = enable_palette(
            fi.enable_palette,
            fi.allow_screen_content_tools,
            fi.prune_palette_search_nonrd,
            fi.frm_dim_width,
            fi.frm_dim_height,
            fi.high_source_sad,
            fi.non_reference_frame,
            prune_palette_inter,
            is_mode_intra(best_pickmode.best_mode) != 0,
            bsize,
            source_variance,
            force_zeromv_skip,
            skip_idtx_palette,
            force_palette_test,
            best_intra_sad_norm,
        );
        if try_palette && prune_palette_inter {
            let thresh = if fi.prune_palette_search_nonrd > 2 {
                20
            } else {
                32
            };
            ops.with_x(|x| x.color_palette_thresh = thresh);
        }

        // --- handle_screen_content_mode_nonrd ---
        if !inter_forced_on_segment {
            if should_try_idtx(
                fi.bit_depth,
                fi.use_idtx_nonrd,
                skip_idtx_palette,
                fi.use_inter_dct_only,
                force_zeromv_skip,
                best_pickmode.best_mode,
                best_pred_slot.is_some(),
                fi.prune_idtx_nonrd,
                bsize,
                best_pickmode.best_mode_skip_txfm,
                source_variance,
            ) {
                let mut idtx_rdc = RD_STATS {
                    rate: 0,
                    zero_rate: 0,
                    dist: 0,
                    rdcost: 0,
                    sse: 0,
                    skip_txfm: 0,
                };
                let mut is_skippable = 0i32;
                let PredVarFfiRes::Slot(idx_buf) = ops.pred_var_ffi(PredVarFfi::GetPredBuffer)
                else {
                    unreachable!()
                };
                this_mode_pred = Some(idx_buf);
                ops.pred_var_ffi(PredVarFfi::SetXdDstToSlot(idx_buf, Some(bw)));
                let cur_tx = ops.mi().tx_size;
                ops.pred_var_ffi(PredVarFfi::BlockYrdIdtx(
                    best_pred_slot.expect("active best pred slot"),
                    bsize,
                    cur_tx,
                    &mut idtx_rdc,
                    &mut is_skippable,
                ));
                let idx_rdcost_y = rdcost_calc(idtx_rdc.rate, idtx_rdc.dist, rdmult);
                let mut allow_idtx = true;
                if cur_cs[0] != 0 || cur_cs[1] != 0 {
                    let mut rdc_uv = RD_STATS {
                        rate: 0,
                        zero_rate: 0,
                        dist: 0,
                        rdcost: 0,
                        sse: 0,
                        skip_txfm: 0,
                    };
                    let uv_bsize = get_plane_block_size(bsize, uv_sub.0, uv_sub.1) as BLOCK_SIZE;
                    if cur_cs[0] != 0 {
                        ops.pred_var_ffi(PredVarFfi::BuildInterPred(
                            mi_row,
                            mi_col,
                            bsize,
                            AOM_PLANE_U,
                            AOM_PLANE_U,
                        ));
                    }
                    if cur_cs[1] != 0 {
                        ops.pred_var_ffi(PredVarFfi::BuildInterPred(
                            mi_row,
                            mi_col,
                            bsize,
                            AOM_PLANE_V,
                            AOM_PLANE_V,
                        ));
                    }
                    ops.pred_var_ffi(PredVarFfi::ModelRdUv(
                        uv_bsize,
                        &mut rdc_uv,
                        AOM_PLANE_U,
                        AOM_PLANE_V,
                    ));
                    ops.with_x(|x| {
                        if rdc_uv.dist < x.min_dist_inter_uv {
                            x.min_dist_inter_uv = rdc_uv.dist;
                        }
                    });
                    idtx_rdc.rate += rdc_uv.rate;
                    idtx_rdc.dist += rdc_uv.dist;
                    idtx_rdc.skip_txfm = u8::from(idtx_rdc.skip_txfm != 0 && rdc_uv.skip_txfm != 0);
                    if idx_rdcost_y == 0
                        && rdc_uv.dist > 0
                        && source_variance < 3000
                        && source_sad_nonrd > kMedSad as u32
                    {
                        allow_idtx = false;
                    }
                }
                let idx_rdcost = rdcost_calc(idtx_rdc.rate, idtx_rdc.dist, rdmult);
                if allow_idtx && idx_rdcost < best_rdc.rdcost {
                    best_pickmode.tx_type = IDTX as TX_TYPE;
                    best_rdc.rdcost = idx_rdcost;
                    best_pickmode.best_mode_skip_txfm = idtx_rdc.skip_txfm;
                    ops.with_tx_maps(fi.ctx_num_4x4_blk as usize, |xd_m, ctx_m| {
                        ctx_m.fill(best_pickmode.tx_type as u8);
                        xd_m.fill(best_pickmode.tx_type as u8);
                    });
                }
                ops.with_x(|x| x.e_mbd.plane[AOM_PLANE_Y as usize].dst = orig_dst);
            }

            if try_palette {
                let intra_ref_frame_cost = ref_costs_single[INTRA_FRAME as usize];
                if is_mode_intra(best_pickmode.best_mode) == 0 {
                    if reuse_inter_pred != 0 {
                        if let Some(bp_slot) = best_pred_slot {
                            let PredVarFfiRes::OptSlot(copied) =
                                ops.pred_var_ffi(PredVarFfi::CopySlotIfOrig(bp_slot, bw, bh))
                            else {
                                unreachable!()
                            };
                            if let Some(new_slot) = copied {
                                this_mode_pred = Some(new_slot);
                                best_pred_slot = Some(new_slot);
                            }
                        }
                    }
                    ops.with_x(|x| x.e_mbd.plane[AOM_PLANE_Y as usize].dst = orig_dst);
                }
                ops.intra_misc_ffi(IntraMiscFfi::SearchPaletteLuma(
                    bsize,
                    intra_ref_frame_cost,
                    &mut this_rdc,
                    best_rdc.rdcost,
                ));
                if this_rdc.rdcost < best_rdc.rdcost {
                    best_pickmode.pmi = ops.with_mi(|mi| {
                        mi.mv[0] = int_mv { as_int: INVALID_MV };
                        mi.mv[1] = int_mv { as_int: INVALID_MV };
                        mi.palette_mode_info
                    });
                    best_pickmode.best_mode = DC_PRED as PREDICTION_MODE;
                    best_pickmode.best_ref_frame = INTRA_FRAME as MV_REFERENCE_FRAME;
                    best_pickmode.best_second_ref_frame = NONE as MV_REFERENCE_FRAME;
                    best_rdc.rate = this_rdc.rate;
                    best_rdc.dist = this_rdc.dist;
                    best_rdc.rdcost = this_rdc.rdcost;
                    best_pickmode.best_mode_skip_txfm = this_rdc.skip_txfm;
                    if cur_cs[0] != 0 || cur_cs[1] != 0 {
                        this_rdc.skip_txfm = 0;
                    }
                    ops.with_tx_maps(fi.ctx_num_4x4_blk as usize, |xd_m, ctx_m| {
                        if xd_m[0] as i32 != DCT_DCT as i32 {
                            ctx_m.copy_from_slice(xd_m);
                        }
                    });
                }
            }
        }

        ops.with_x(|x| {
            x.e_mbd.plane[AOM_PLANE_Y as usize].dst = orig_dst;
            x.txfm_search_info.skip_txfm = if fi.is_lossless {
                0
            } else {
                best_pickmode.best_mode_skip_txfm
            };
        });
        let (has_sec_final, is_inter_final, final_mode, final_rf0, final_rf1) = ops.with_mi(|mi| {
            if try_palette {
                mi.palette_mode_info = best_pickmode.pmi;
            }
            mi.mode = best_pickmode.best_mode;
            mi.ref_frame[0] = best_pickmode.best_ref_frame;
            mi.ref_frame[1] = best_pickmode.best_second_ref_frame;
            let has_sec = mi.ref_frame[1] as i32 > INTRA_FRAME as i32;
            if has_sec {
                mi.set_comp_group_idx(0);
                mi.set_compound_idx(1);
                mi.interinter_comp.type_0 = COMPOUND_AVERAGE as COMPOUND_TYPE;
            }
            let is_inter = mi.ref_frame[0] as i32 > INTRA_FRAME as i32;
            if !is_inter {
                mi.interp_filters = av1_broadcast_interp_filter(SWITCHABLE_FILTERS);
            }
            (has_sec, is_inter, mi.mode, mi.ref_frame[0], mi.ref_frame[1])
        });
        if is_inter_final
            && (use_scaled_ref_frame[best_pickmode.best_ref_frame as usize]
                || (has_sec_final
                    && use_scaled_ref_frame[best_pickmode.best_second_ref_frame as usize]))
        {
            ops.with_x(|x| x.reuse_inter_pred = false);
        }
        if reuse_inter_pred != 0 {
            if let Some(bp_slot) = best_pred_slot {
                if is_inter_mode(final_mode) != 0 {
                    ops.pred_var_ffi(PredVarFfi::CopySlotToXdDstIfNotOrig(bp_slot, bw, bh));
                }
            }
        }

        if fi.adaptive_rd_thresh != 0 && !has_sec_final {
            let best_mode_idx =
                mode_idx[best_pickmode.best_ref_frame as usize][mode_offset(final_mode) as usize];
            ops.with_x(|x| {
                let tff = &mut x.thresh_freq_fact;
                if best_pickmode.best_ref_frame as i32 == INTRA_FRAME as i32 {
                    for &m in &intra_mode_list {
                        update_thresh_freq_fact(
                            tff,
                            fi.adaptive_rd_thresh,
                            bsize,
                            INTRA_FRAME as MV_REFERENCE_FRAME,
                            best_mode_idx,
                            m,
                        );
                    }
                } else {
                    let mut m = NEARESTMV as PREDICTION_MODE;
                    while m as i32 <= NEWMV as i32 {
                        update_thresh_freq_fact(
                            tff,
                            fi.adaptive_rd_thresh,
                            bsize,
                            best_pickmode.best_ref_frame,
                            best_mode_idx,
                            m,
                        );
                        m = m.wrapping_add(1);
                    }
                }
            });
        }

        store_coding_context(ops);
        *rd_cost = best_rdc;
        ops.set_mi(MiField::NumProjRef(0));
        if let MotionFfiRes::OptU8(Some(n_samples)) = ops.motion_ffi(MotionFfi::UpdateNumProjRef) {
            ops.set_mi(MiField::NumProjRef(n_samples));
        }
        ops.pred_var_ffi(PredVarFfi::SetRefPtrs(final_rf0, final_rf1));
    }
}

#[inline(always)]
fn mv_bits(mv: int_mv) -> (u32, MV, FULLPEL_MV) {
    // SAFETY: `int_mv` is a C union of plain integer/MV fields (`as_int: u32`, `as_mv: MV`,
    // `as_fullmv: FULLPEL_MV`), all valid for any initialized bit pattern.
    unsafe { (mv.as_int, mv.as_mv, mv.as_fullmv) }
}

#[inline(always)]
pub(crate) fn read_filter_x(f: int_interpfilters) -> (u32, u16) {
    // SAFETY: `int_interpfilters` is a C union of `as_int: u32` and `as_filters: InterpFilters`,
    // both valid for any initialized bit pattern.
    unsafe { (f.as_int, f.as_filters.x_filter) }
}

mod raw_nonrd {
    use super::core_impl::NonrdOps as _;
    use super::*;

    use crate::av1::encoder::encoder::field::{fld, Element as _, Field, Project as _};

    /// Number of single and compound reference types with their own motion vector stack.
    const REF_TYPES: i8 = 29;

    /// The encoder state, cost tables and block position that search parameters belong to.
    type Origin = (
        *const AV1_COMP,
        *const MACROBLOCK,
        *const IntraBCMVCosts,
        (i32, i32),
    );

    /// Search parameters for the current block. `params` points at the caller's reference vector,
    /// so each use points it at a copy of `ref_mv` instead.
    pub(super) struct IntrabcParamsHandle {
        params: FULLPEL_MOTION_SEARCH_PARAMS,
        ref_mv: MV,
        origin: Origin,
    }

    impl IntrabcParamsHandle {
        #[inline(always)]
        pub(super) fn mv_limits(&self) -> FullMvLimits {
            self.params.mv_limits
        }

        #[inline(always)]
        pub(super) fn set_mv_limits(&mut self, lim: FullMvLimits) {
            self.params.mv_limits = lim;
        }
    }

    pub(super) struct RawNonrdOps<'a> {
        cpi: *mut AV1_COMP,
        x: *mut MACROBLOCK,
        ctx: *mut PICK_MODE_CONTEXT,
        tx_map_cap: usize,
        /// Size and position (row, column) of the current block.
        block: BLOCK_SIZE,
        pos: (i32, i32),
        num_planes: i32,
        /// The frame that is being encoded has 16-bit buffers.
        hbd: bool,
        /// Luma destination of the current block when the search started.
        orig_dst: buf_2d,
        /// Last block vector that `av1_is_dv_valid` accepted.
        valid_dv: Option<MV>,
        /// Last `SubpelParams` handed out, with the vector, reference and scaling they belong to.
        subpel: Option<(SubpelParams, MV, *mut u8, *const scale_factors)>,
        tmp_buffer: Option<&'a mut [PRED_BUFFER; 4]>,
        pred_buf: Option<&'a mut [MaybeUninit<u8>; 49152]>,
        last_ref_bufs: [buf_2d; 3],
    }

    impl<'a> RawNonrdOps<'a> {
        // SAFETY: for as long as the adapter lives, the caller guarantees that
        // - `cpi` is valid and set up for the current frame; other threads may read it, and nothing
        //   writes the fields that the search reads.
        // - `x` and `ctx` are valid, disjoint from each other and from `cpi` outside its `td.mb`,
        //   and used by this thread only.
        // - `x` is set up for a block of size `bsize` in the current tile, as the encoder leaves it
        //   before the mode search: `mi`, neighbor and context pointers, segment, quantizer, cost
        //   tables and scratch buffers. Source, reconstruction and reference planes are readable for
        //   a whole superblock from the block, and the reconstruction of the block is writable.
        // - when `tx_type_map` is non-null, the maps of `x` and `ctx` hold `(*ctx).num_4x4_blk`
        //   initialized bytes each.
        // - the closures given to `with_x`, `with_mi` and `with_ctx` keep it that way: they store
        //   only pointers and buffer descriptions that came from these structures or the adapter.
        #[inline(always)]
        pub(super) unsafe fn new(
            cpi: *mut AV1_COMP,
            x: *mut MACROBLOCK,
            ctx: *mut PICK_MODE_CONTEXT,
            bsize: BLOCK_SIZE,
            pred_pool: Option<(&'a mut [PRED_BUFFER; 4], &'a mut [MaybeUninit<u8>; 49152])>,
        ) -> Self {
            assert!(bsize < BLOCK_SIZES_ALL, "block size out of range");
            let (tmp_buffer, pred_buf) =
                pred_pool.map_or((None, None), |(t, p)| (Some(t), Some(p)));
            let xd = &raw const (*x).e_mbd;
            let mono = (*(*cpi).common.seq_params).monochrome != 0;
            let flags = (*xd).cur_buf.as_ref().map_or(0, |b| b.flags);
            Self {
                cpi,
                x,
                ctx,
                tx_map_cap: (*ctx).num_4x4_blk.max(0) as usize,
                block: bsize,
                pos: ((*xd).mi_row, (*xd).mi_col),
                num_planes: if mono { 1 } else { MAX_MB_PLANE as i32 },
                hbd: flags & YV12_FLAG_HIGHBITDEPTH != 0,
                orig_dst: (*xd).plane[0].dst,
                valid_dv: None,
                subpel: None,
                tmp_buffer,
                pred_buf,
                last_ref_bufs: [core_impl::ZERO_BUF_2D; 3],
            }
        }

        #[inline(always)]
        fn x_mut<F>(&self, f: Field<MACROBLOCK, F>) -> *mut F {
            self.x.at(f)
        }

        #[inline(always)]
        fn x_const<F>(&self, f: Field<MACROBLOCK, F>) -> *const F {
            self.x.cast_const().at(f)
        }

        #[inline(always)]
        fn mi_mut(&mut self) -> &mut MB_MODE_INFO {
            // SAFETY: `(*self.x).e_mbd.mi[0]` points to the current block's initialized `MB_MODE_INFO`
            // owned by this tile thread and disjoint from `self.x` and `self.ctx`.
            unsafe { &mut **(*self.x).e_mbd.mi }
        }

        /// Whether the luma prediction goes to the frame and not to a slot of the pool. Intra modes
        /// and palettes need that, because they read the samples around the block.
        #[inline(always)]
        fn predicts_to_frame(&self) -> bool {
            let (o, d) = (&self.orig_dst, self.with_x_ref(|x| x.e_mbd.plane[0].dst));
            (d.buf, d.stride) == (o.buf, o.stride)
        }

        /// Whether a slot of the pool is unused.
        #[inline(always)]
        fn has_free_slot(&self) -> bool {
            self.tmp_buffer
                .as_deref()
                .is_some_and(|t| t[..3].iter().any(|b| b.in_use == 0 && !b.data.is_null()))
        }

        #[inline(always)]
        fn is_hbd(&self) -> bool {
            self.hbd
        }

        /// Size of the current block in plane `p`.
        #[inline(always)]
        fn plane_block(&self, p: i32) -> Option<BLOCK_SIZE> {
            (0..self.num_planes).contains(&p).then(|| {
                let (sx, sy) = self.with_x_ref(|x| {
                    let pd = &x.e_mbd.plane[p as usize];
                    (pd.subsampling_x, pd.subsampling_y)
                });
                get_plane_block_size(self.block, sx, sy)
            })
        }

        /// Whether the frame has a buffer for reference `rf`.
        #[inline(always)]
        fn has_ref(&self, rf: i32) -> bool {
            (1..=7).contains(&rf) && {
                let i = *self.cpi_ref(fld!(AV1_COMP, common.remapped_ref_idx).nth(rf as usize - 1));
                let map = self.cpi_ref(fld!(AV1_COMP, common.ref_frame_map));
                usize::try_from(i).is_ok_and(|i| map.get(i).is_some_and(|b| !b.is_null()))
            }
        }

        /// Whether the current mode info can be predicted from: its references have buffers and
        /// scale factors in `x`, and a block vector was accepted before. Other vectors must stay
        /// inside the border of the reference.
        #[inline(always)]
        fn can_predict(&self, planes: ::core::ops::RangeInclusive<i32>) -> bool {
            let mi = self.mi();
            let refs = if mi.use_intrabc() != 0 {
                let (dv, ok) = (mv_bits(mi.mv[0]).1, self.valid_dv);
                if !ok.is_some_and(|v| (v.row, v.col) == (dv.row, dv.col)) {
                    return false;
                }
                1
            } else if mi.ref_frame[0] >= INTRA_FRAME as i8 {
                // The chroma check of an intra block predicts from the last searched reference.
                1 + usize::from(mi.ref_frame[1] > INTRA_FRAME as i8)
            } else {
                return false;
            };
            *planes.start() >= 0
                && *planes.end() < self.num_planes
                && crate::av1::encoder::rdopt::warp_in_range(mi)
                && self.with_x_ref(|x| {
                    let xd = &x.e_mbd;
                    (0..refs).all(|i| {
                        (mi.use_intrabc() != 0 || !xd.block_ref_scale_factors[i].is_null())
                            && planes
                                .clone()
                                .all(|p| !xd.plane[p as usize].pre[i].buf.is_null())
                    }) && (mi.use_intrabc() != 0
                        // SAFETY: `cpi` is valid (see `new`), and the scale factors were checked.
                        || unsafe {
                            crate::av1::encoder::rdopt::vectors_in_border(
                                self.cpi,
                                xd,
                                mi,
                                refs,
                                planes.clone(),
                            )
                        })
                })
        }

        /// Whether `ip` describes an unmasked prediction of the current luma block.
        #[inline(always)]
        fn holds_luma_params(&self, ip: &InterPredParams) -> bool {
            let hbd = self.is_hbd();
            let (r, c) = self.pos;
            let conv = get_conv_params(0, AOM_PLANE_Y, ip.bit_depth);
            self.with_x_ref(|x| {
                let (xd, pd) = (&x.e_mbd, &x.e_mbd.plane[0]);
                (ip.block_width, ip.block_height) == (i32::from(pd.width), i32::from(pd.height))
                    && (ip.pix_row, ip.pix_col) == (r * MI_SIZE, c * MI_SIZE)
                    && (ip.subsampling_x, ip.subsampling_y) == (0, 0)
                    && (ip.bit_depth, ip.use_hbd_buf != 0) == (xd.bd, hbd)
                    && (ip.mode, ip.comp_mode) == (TRANSLATION_PRED, UNIFORM_SINGLE)
                    && ip.is_intrabc == 0
                    && ip.conv_params.is_compound == 0
                    && ip.conv_params.do_average == 0
                    && (ip.conv_params.round_0, ip.conv_params.round_1)
                        == (conv.round_0, conv.round_1)
                    && !ip.scale_factors.is_null()
                    && ip.scale_factors == xd.block_ref_scale_factors[0]
            })
        }

        /// Whether the offsets `so` and `d` name the same `w` by `h` part of the current 8-bit
        /// luma block in the source and in the prediction.
        #[inline(always)]
        fn holds_cell(&self, so: isize, d: isize, ss: i32, ds: i32, w: i32, h: i32) -> bool {
            let strides = self.with_x_ref(|x| (x.plane[0].src.stride, x.e_mbd.plane[0].dst.stride));
            let (bw, bh) = self.dims();
            (ss, ds) == strides && ss >= bw && ds >= bw && so >= 0 && !self.is_hbd() && {
                let (row, col) = (so / ss as isize, so % ss as isize);
                col + w as isize <= bw as isize
                    && row + h as isize <= bh as isize
                    && row * ds as isize + col == d
            }
        }

        /// Width and height of the current block in luma samples.
        #[inline(always)]
        fn dims(&self) -> (i32, i32) {
            (
                i32::from(block_size_wide[self.block as usize]),
                i32::from(block_size_high[self.block as usize]),
            )
        }

        #[inline(always)]
        fn holds_tx(&self, tx: TX_SIZE) -> bool {
            tx <= TX_16X16 as TX_SIZE && tx <= max_txsize_lookup[self.block as usize]
        }

        /// Whether `lim` keeps the current block inside its tile.
        #[inline(always)]
        fn holds_limits(&self, lim: &FullMvLimits) -> bool {
            let (tile, (r, c), (w, h)) = (self.with_x_ref(|x| x.e_mbd.tile), self.pos, self.dims());
            lim.col_min >= (tile.mi_col_start - c) * MI_SIZE
                && lim.col_max <= (tile.mi_col_end - c) * MI_SIZE - w
                && lim.row_min >= (tile.mi_row_start - r) * MI_SIZE
                && lim.row_max <= (tile.mi_row_end - r) * MI_SIZE - h
        }

        /// Whether `op` stays inside the current block, its references and the cost tables.
        #[cfg_attr(not(debug_assertions), inline(always))]
        fn check_motion(&self, op: &core_impl::MotionFfi<'_>) -> bool {
            use core_impl::MotionFfi as M;
            let mi = self.mi();
            // The cost tables cover differences up to `MV_MAX` in each direction.
            let near = |a: &MV, b: &MV| {
                (i32::from(a.row) - i32::from(b.row)).abs() <= MV_MAX
                    && (i32::from(a.col) - i32::from(b.col)).abs() <= MV_MAX
            };
            match op {
                M::CheckScaledRef(rf) => self.has_ref(*rf),
                M::MvBitCost(mv, rmv, _) => near(mv, rmv),
                M::IntProMe(bs, r, c, _, w, h) => {
                    let (bw, bh) = self.dims();
                    *bs == self.block
                        && (*r, *c) == self.pos
                        && bw >= 16
                        && bh >= 16
                        && (*w, *h) == (bw >> 1, bh >> 1)
                        && self.has_ref(i32::from(mi.ref_frame[0]))
                        && self.can_predict(0..=0)
                        // libaom projects 8-bit samples whenever the bit depth is 8.
                        && (self.with_x_ref(|x| x.e_mbd.bd) != 8 || !self.is_hbd())
                }
                M::GetRefMv(i) => (0..=1).contains(i) && mi.ref_frame[0] >= 0,
                M::FindPredictors(rf, _, _, bs, ..) => {
                    *bs == self.block && self.has_ref(i32::from(*rf))
                }
                M::SetupCompPred(rf, _, np) => {
                    (1..=7).contains(rf) && (0..=self.num_planes).contains(np)
                }
                M::FindMvRefs(rf) => (0..REF_TYPES).contains(rf),
                M::MotionModeAllowed(_) => {
                    mi.ref_frame[0] >= 0
                        && self.with_x_ref(|x| !x.e_mbd.block_ref_scale_factors[0].is_null())
                }
                M::FindSamples(rf) => *rf < REF_FRAMES as usize && mi.ref_frame[0] >= 0,
                M::SelectAndProject(_, _, bs, r, c, m) => {
                    *bs == self.block
                        && (*r, *c) == self.pos
                        && i32::from(m.num_proj_ref) <= LEAST_SQUARES_SAMPLES_MAX
                }
                M::RefineWarpedMv(rf, n, bs, rmv, ..) => {
                    *rf < REF_FRAMES as usize
                        && *bs == self.block
                        && (0..=LEAST_SQUARES_SAMPLES_MAX).contains(n)
                        && near(&mv_bits(mi.mv[0]).1, rmv)
                        && self.can_predict(0..=0)
                }
                M::UpdateNumProjRef => mi.ref_frame[0] >= 0,
            }
        }

        /// Like [`Self::check_motion`], for predictions, variances and transforms.
        #[cfg_attr(not(debug_assertions), inline(always))]
        fn check_pred(&self, op: &core_impl::PredVarFfi<'_>) -> bool {
            use core_impl::PredVarFfi as P;
            let (bw, bh) = self.dims();
            let slot = |s: u8| {
                self.tmp_buffer
                    .as_deref()
                    .and_then(|t| t.get(usize::from(s)))
                    .is_some_and(|b| !b.data.is_null())
            };
            match op {
                P::SetRefPtrs(a, b) => (-1..=7).contains(a) && (-1..=7).contains(b),
                P::InitInterBlockParams(..) => true,
                P::InitSubpelParams(_, ip) => self.holds_luma_params(ip),
                P::BuildInterPredYNonrd(ip, sp) => {
                    let mv = mv_bits(self.mi().mv[0]).1;
                    let pre = self.with_x_ref(|x| x.e_mbd.plane[0].pre[0].buf);
                    let key =
                        |s: &SubpelParams| (s.xs, s.ys, s.subpel_x, s.subpel_y, s.pos_x, s.pos_y);
                    self.holds_luma_params(ip)
                        && self.can_predict(0..=0)
                        && self.subpel.is_some_and(|(s, m, p, sf)| {
                            key(&s) == key(sp)
                                && (m.row, m.col) == (mv.row, mv.col)
                                && p == pre
                                && sf == ip.scale_factors
                        })
                }
                P::BuildInterPred(r, c, bs, from, to) => {
                    *bs == self.block && (*r, *c) == self.pos && self.can_predict(*from..=*to)
                }
                P::VarSse16x16DualCell(so, d, ss, ds, ..) => {
                    self.holds_cell(*so, *d, *ss, *ds, 32, 16)
                }
                P::VarSse8x8QuadCell(so, d, ss, ds, ..) => {
                    self.holds_cell(*so, *d, *ss, *ds, 32, 8)
                }
                P::VfPlane(p, bs) | P::SdfLastRef(p, bs) => self.plane_block(*p) == Some(*bs),
                P::ModelRdCurvfit(bs, sse, n) => *bs == self.block && *sse >= 0 && *n == bw * bh,
                P::SwitchableRate(_, dual) => (0..=1).contains(dual),
                P::BlockYrd(bs, tx, ..) => *bs == self.block && self.holds_tx(*tx),
                P::BlockYrdIdtx(s, bs, tx, ..) => {
                    slot(*s) && *bs == self.block && self.holds_tx(*tx) && !self.is_hbd()
                }
                // The block vector search passes the luma size here, as libaom does.
                P::ModelRdUv(bs, _, from, to) => {
                    (*bs == self.block || self.plane_block(1) == Some(*bs))
                        && *from >= 1
                        && *to < self.num_planes
                }
                P::InitPredPool(w, n) => *w == bw && *n == (bw * bh) as usize && !self.is_hbd(),
                P::SetXdDstToSlot(s, stride) => {
                    slot(*s)
                        && stride.is_none_or(|v| {
                            self.tmp_buffer
                                .as_deref()
                                .is_some_and(|t| t[usize::from(*s)].stride == v)
                        })
                }
                P::CopySlotIfOrig(s, w, h) | P::CopySlotToXdDstIfNotOrig(s, w, h) => {
                    slot(*s) && (*w, *h) == (bw, bh)
                }
                P::SetDefaultInterpFilters(_)
                | P::SetupScaleFactorsNoScale(..)
                | P::GetPredBuffer
                | P::FreePredBuffer(_) => true,
            }
        }

        /// Like [`Self::check_motion`], for full and subpixel search.
        #[cfg_attr(not(debug_assertions), inline(always))]
        fn check_search(&self, op: &ExtraMotion<'_>) -> bool {
            self.can_predict(0..=0)
                && match op {
                    ExtraMotion::Fullpel(bs, center, _, step, ..) => {
                        // libaom searches where the range around `center` meets the limits. If
                        // they don't meet, it leaves the frame.
                        let meets = |v: i16, lo: i32, hi: i32| {
                            (i32::from(v) >> 3) + MAX_FULL_PEL_VAL as i32 >= lo
                                && ((i32::from(v) + 7) >> 3) - MAX_FULL_PEL_VAL as i32 <= hi
                        };
                        let lim = self.with_x_ref(|x| x.mv_limits);
                        *bs == self.block
                            && (0..MAX_MVSEARCH_STEPS).contains(step)
                            && meets(center.row, lim.row_min, lim.row_max)
                            && meets(center.col, lim.col_min, lim.col_max)
                    }
                    ExtraMotion::Subpel(bs, _, _, _, start, _, _, rf, ..) => {
                        // The start is read without a look at the limits.
                        let inside =
                            |v: i16, lo: i32, hi: i32| (lo * 8..=hi * 8).contains(&i32::from(v));
                        let lim = self.with_x_ref(|x| x.mv_limits);
                        *bs == self.block
                            && *rf < REF_FRAMES as usize
                            && inside(start.row, lim.row_min, lim.row_max)
                            && inside(start.col, lim.col_min, lim.col_max)
                    }
                }
        }

        #[inline(always)]
        fn origin(&self) -> Origin {
            let costs = self.with_x_ref(|x| x.dv_costs);
            (self.cpi, self.x, costs, self.pos)
        }

        /// Like [`Self::check_motion`], for intra modes, block vectors and queries.
        #[cfg_attr(not(debug_assertions), inline(always))]
        fn check_intra(&self, op: &core_impl::IntraMiscFfi<'_>) -> bool {
            use core_impl::{IntraMiscFfi as I, NonrdQuery as Q};
            let costs = || self.with_x_ref(|x| !x.dv_costs.is_null());
            let params = |p: &IntrabcParamsHandle| {
                p.params.bsize == self.block
                    && p.origin == self.origin()
                    && self.holds_limits(&p.params.mv_limits)
                    && costs()
            };
            let is_ref_pair = crate::av1::encoder::rdopt::is_ref_pair;
            match op {
                I::SetupCurPredBlock(_, np) => (0..=self.num_planes).contains(np),
                I::FindBestRefMvs(rf) => (0..=7).contains(rf),
                I::FindRefDv(_, mib, r) => (16..=32).contains(mib) && *r == self.pos.0,
                I::InitIntrabcFullpel(bs, ..) => {
                    *bs == self.block
                        && costs()
                        && self.with_x_ref(|x| !x.e_mbd.plane[0].pre[0].buf.is_null())
                }
                I::IntrabcHashSearch(p, _) => params(p),
                I::IntrabcFullSearch(_, p, step, _) => {
                    params(p) && (0..MAX_MVSEARCH_STEPS).contains(step)
                }
                I::IntrabcProbeSad(p, mv) => {
                    let l = &p.params.mv_limits;
                    params(p)
                        && (l.row_min..=l.row_max).contains(&i32::from(mv.row))
                        && (l.col_min..=l.col_max).contains(&i32::from(mv.col))
                }
                I::IsDvValid(_, r, c, bs, log2) => {
                    *bs == self.block && (*r, *c) == self.pos && (4..=5).contains(log2)
                }
                I::ForeachEstimateIntra(bs, a, _) => {
                    *bs == self.block
                        && u32::from(a.mode) < INTRA_MODES
                        && self.mi().tx_size <= max_txsize_lookup[self.block as usize]
                        && self.predicts_to_frame()
                }
                I::SearchPaletteLuma(bs, ..) => {
                    *bs == self.block
                        && crate::av1::common::blockd::av1_allow_palette(1, *bs) != 0
                        && self.predicts_to_frame()
                }
                // A best prediction in the frame (slot 3) moves to a free slot of the pool first.
                I::EstimateIntraMode(bs, _, _, reuse, dst, _, best, ..) => {
                    let o = &self.orig_dst;
                    *bs == self.block
                        && (dst.buf, dst.stride) == (o.buf, o.stride)
                        && (*reuse == 0 || **best != Some(3) || self.has_free_slot())
                }
                I::Query(q) => match q {
                    Q::ModeContextAnalyzer(rf) => rf[0] >= 0 && is_ref_pair(*rf),
                    Q::DrlCtx(rft, i) => {
                        *rft < REF_TYPES as usize
                            && (0..USABLE_REF_MV_STACK_SIZE as i32 - 1).contains(i)
                    }
                    Q::ForceSkipLowTempVar(_, r, c, bs) => {
                        *bs == self.block && (*r, *c) == self.pos
                    }
                    Q::DeqUv(p) => (1..self.num_planes).contains(p),
                    _ => true,
                },
                I::InitEstimateIntraArgs | I::ReadAboveLeftModes | I::CopyMbmiExt(_) => true,
            }
        }

        #[inline(always)]
        fn cpi_const<F>(&self, f: Field<AV1_COMP, F>) -> *const F {
            self.cpi.cast_const().at(f)
        }

        #[inline(always)]
        fn cpi_ref<T>(&self, f: Field<AV1_COMP, T>) -> &T {
            // SAFETY: `self.cpi` is valid and its frame state is only read during the search (see
            // `new`), and `f` names one of its fields of type `T`.
            unsafe { &*self.cpi.at(f) }
        }

        #[inline(always)]
        fn cpi_mut<F>(&self, f: Field<AV1_COMP, F>) -> *mut F {
            self.cpi.at(f)
        }

        #[inline(always)]
        fn alloc_pred_slot(&mut self) -> u8 {
            let tb = self.tmp_buffer.as_deref_mut().expect("pred pool");
            for (i, slot) in tb.iter_mut().enumerate().take(3) {
                if slot.in_use == 0 {
                    slot.in_use = 1;
                    return i as u8;
                }
            }
            panic!("exhausted nonrd pred buffer slots");
        }
    }

    #[inline(always)]
    fn nb_summary(m: Option<&MB_MODE_INFO>) -> Option<core_impl::NeighborSummary> {
        m.map(|m| core_impl::NeighborSummary {
            ref_frame0: m.ref_frame[0],
            interp_filters: m.interp_filters,
            mv0: m.mv[0],
        })
    }

    impl core_impl::NonrdOps for RawNonrdOps<'_> {
        #[inline(always)]
        fn with_x_ref<R>(&self, f: impl FnOnce(&MACROBLOCK) -> R) -> R {
            // SAFETY: `self.x` is valid and used by this thread only (see `new`); `f` only reads it.
            f(unsafe { &*self.x })
        }

        #[inline(always)]
        fn with_x<R>(&mut self, f: impl FnOnce(&mut MACROBLOCK) -> R) -> R {
            // SAFETY: `self.x` is valid and used by this thread only (see `new`), and `f` cannot
            // reach the adapter, so there is no other access while it runs.
            let x = unsafe { &mut *self.x };
            let before = crate::av1::encoder::rdopt::block_layout(x);
            let res = f(x);
            assert!(
                before == crate::av1::encoder::rdopt::block_layout(x),
                "block layout changed"
            );
            res
        }

        #[inline(always)]
        fn set_mi(&mut self, v: core_impl::MiField) {
            use core_impl::MiField as F;
            let mi = self.mi_mut();
            let ok = match v {
                F::Mode(m) => u32::from(m) < MB_MODE_COUNT,
                F::TxSize(tx) => u32::from(tx) < TX_SIZES_ALL,
                F::NumProjRef(n) => i32::from(n) <= LEAST_SQUARES_SAMPLES_MAX,
                F::Mv(_) | F::Filters(_) => true,
            };
            assert!(ok, "mode info out of range");
            match v {
                F::Mode(m) => mi.mode = m,
                F::Mv(mv) => mi.mv = mv,
                F::TxSize(tx) => mi.tx_size = tx,
                F::Filters(f) => mi.interp_filters = f,
                F::NumProjRef(n) => mi.num_proj_ref = n,
            }
        }

        #[inline(always)]
        fn with_mi<R>(&mut self, f: impl FnOnce(&mut MB_MODE_INFO) -> R) -> R {
            let block = self.block;
            let mi = self.mi_mut();
            // The encoder may leave an older size here until the search stores the current one.
            let old = mi.bsize;
            let res = f(mi);
            let bs = if mi.bsize == old { old } else { block };
            assert!(
                crate::av1::encoder::rdopt::mode_info_in_range(mi, bs),
                "mode info out of range"
            );
            res
        }

        #[inline(always)]
        fn mi(&self) -> &MB_MODE_INFO {
            // SAFETY: `mi[0]` is the initialized mode info of the current block (see `new`), used by
            // this thread only. The adapter changes it only through `&mut self`.
            unsafe { &**(*self.x).e_mbd.mi }
        }

        #[inline(always)]
        fn with_ctx<R>(&mut self, f: impl FnOnce(&mut PICK_MODE_CONTEXT) -> R) -> R {
            // SAFETY: `self.ctx` is owned exclusively by this tile thread and disjoint from `self.x`.
            f(unsafe { &mut *self.ctx })
        }

        #[inline(always)]
        fn with_tx_maps(&mut self, n: usize, f: impl FnOnce(&mut [u8], &mut [u8])) {
            let (xp, cp) = (
                self.with_x_ref(|x| x.e_mbd.tx_type_map),
                self.with_ctx(|c| c.tx_type_map),
            );
            assert!(n <= self.tx_map_cap && (n == 0 || (!xp.is_null() && !cp.is_null())));
            use core::slice::from_raw_parts_mut as sm;
            // SAFETY: `n <= self.tx_map_cap` guarantees `xp[..n]` and `cp[..n]` are disjoint writable slices.
            let (xm, cm) = unsafe { (sm(xp, n), sm(cp, n)) };
            f(xm, cm);
        }

        #[inline(always)]
        fn read_frame_info(&self, bsize: BLOCK_SIZE) -> core_impl::NonrdFrameInfo {
            use crate::av1::common::av1_common_int::num_planes_from_seq;
            assert!(bsize == self.block, "not the current block");
            let (c, x, ctx) = (self.cpi, self.x, self.ctx);
            let xd = self.x_const::<MACROBLOCKD>(fld!(MACROBLOCK, e_mbd));
            let width = *self.cpi_ref(fld!(AV1_COMP, common.width));
            let height = *self.cpi_ref(fld!(AV1_COMP, common.height));
            let base_qindex = *self.cpi_ref(fld!(AV1_COMP, common.quant_params.base_qindex));
            let feat = self.cpi_ref(fld!(AV1_COMP, common.features));
            let cur = self.cpi_ref(fld!(AV1_COMP, common.current_frame));
            let seg = self.cpi_ref(fld!(AV1_COMP, common.seg));
            let rmap = self.cpi_ref(fld!(AV1_COMP, common.remapped_ref_idx));
            let rsf = self.cpi_ref(fld!(AV1_COMP, common.ref_scale_factors));
            let sf = self.cpi_ref(fld!(AV1_COMP, sf));
            let oxcf = self.cpi_ref(fld!(AV1_COMP, oxcf));
            let svc = self.cpi_ref(fld!(AV1_COMP, svc));
            let rc = self.cpi_ref(fld!(AV1_COMP, rc));
            let rd = self.cpi_ref(fld!(AV1_COMP, rd));
            let speed = *self.cpi_ref(fld!(AV1_COMP, speed));
            let ref_frame_flags = *self.cpi_ref(fld!(AV1_COMP, ref_frame_flags));
            let mv_step_param = *self.cpi_ref(fld!(AV1_COMP, mv_search_params.mv_step_param));
            let noise_est = *self.cpi_ref(fld!(AV1_COMP, noise_estimate.enabled));
            let pp = *self.cpi_ref(fld!(AV1_COMP, ppi));
            let sq = *self.cpi_ref(fld!(AV1_COMP, common.seq_params));
            let f_mrd = get_model_rd_flag;
            // SAFETY: `pp`, `sq`, `x`, `ctx`, and `(*xd).mi`/`above_mbmi`/`left_mbmi` are valid for this block.
            let (a, b, (ctx_4x4, seg_u8)) = unsafe {
                let (dq, m) = ((*x).plane[0].dequant_QTX, f_mrd(c, xd, bsize));
                let ab = ((*xd).above_mbmi.as_ref(), (*xd).left_mbmi.as_ref());
                let a = (&(*pp).rtc_ref, (*pp).use_svc, &*sq);
                let b = (m, ab.0, ab.1, [*dq, *dq.add(1)]);
                (a, b, ((*ctx).num_4x4_blk, (**(*xd).mi).segment_id()))
            };
            let ((ppi_rtc, use_svc, seq), (use_model_large, ab_nb, lf_nb, deq_y)) = (a, b);
            let seg_id = seg_u8 as usize;
            let ft = u32::from(cur.frame_type);
            let allow_intrabc = matches!(ft, KEY_FRAME | INTRA_ONLY_FRAME)
                && feat.allow_screen_content_tools
                && feat.allow_intrabc;
            let is_lossless = oxcf.rc_cfg.best_allowed_q == 0 && oxcf.rc_cfg.worst_allowed_q == 0;
            let is_rt_lag = oxcf.pass as u32 == AOM_RC_ONE_PASS as u32
                && oxcf.gf_cfg.lag_in_frames > 0
                && oxcf.mode as i32 == REALTIME as i32;
            let num_planes = num_planes_from_seq(seq);
            let (li, gi) = (
                rmap[(LAST_FRAME - LAST_FRAME) as usize],
                rmap[(GOLDEN_FRAME - LAST_FRAME) as usize],
            );
            let gf_temporal_ref = i32::from(
                li != INVALID_IDX
                    && gi != INVALID_IDX
                    && rsf[li as usize].x_scale_fp == rsf[gi as usize].x_scale_fp
                    && rsf[li as usize].y_scale_fp == rsf[gi as usize].y_scale_fp,
            );
            let seg_active =
                |lvl: u8| seg.enabled != 0 && (seg.feature_mask[seg_id] & (1 << lvl)) != 0;
            let seg_ref = seg_active(SEG_LVL_REF_FRAME as u8);
            let seg_info = (
                seg_ref,
                seg_ref.then(|| i32::from(seg.feature_data[seg_id][SEG_LVL_REF_FRAME as usize])),
                seg_active(SEG_LVL_SKIP as u8),
            );
            let threshes = rd.threshes[seg_id][bsize as usize];
            let svc_spatial_layer_id = svc.spatial_layer_id;
            let svc_prev_phase = if svc_spatial_layer_id > 0 {
                svc.downsample_filter_phase[(svc_spatial_layer_id - 1) as usize]
            } else {
                0
            };
            let buffslot_golden = ppi_rtc.ref_idx[(GOLDEN_FRAME - LAST_FRAME) as usize];
            let svc_golden_matches_superframe = svc_spatial_layer_id > 0
                && (ref_frame_flags & AOM_GOLD_FLAG as i32) != 0
                && ppi_rtc.buffer_time_index[buffslot_golden as usize] == svc.current_superframe;
            let rt_sf = &sf.rt_sf;
            core_impl::NonrdFrameInfo {
                width,
                height,
                num_planes,
                base_qindex,
                frame_number: cur.frame_number,
                reference_mode: cur.reference_mode,
                interp_filter: feat.interp_filter,
                switchable_motion_mode: feat.switchable_motion_mode,
                allow_warped_motion_feat: feat.allow_warped_motion,
                allow_screen_content_tools: feat.allow_screen_content_tools as i32,
                allow_intrabc,
                enable_dual_filter: seq.enable_dual_filter as i32,
                bit_depth: seq.bit_depth as u32,
                sb_size: seq.sb_size,
                mib_size: seq.mib_size,
                mib_size_log2: seq.mib_size_log2,
                subsampling_x: seq.subsampling_x,
                subsampling_y: seq.subsampling_y,
                speed,
                oxcf_speed: oxcf.speed,
                oxcf_mode: oxcf.mode as i32,
                content: oxcf.tune_cfg.content as u32,
                enable_palette: oxcf.tool_cfg.enable_palette,
                frm_dim_width: oxcf.frm_dim_cfg.width,
                frm_dim_height: oxcf.frm_dim_cfg.height,
                use_inter_dct_only: oxcf.txfm_cfg.use_inter_dct_only,
                allow_warped_cfg: oxcf.motion_mode_cfg.allow_warped_motion,
                is_cbr: oxcf.rc_cfg.mode as u32 == AOM_CBR as u32,
                is_lossless,
                is_rt_lag,
                ref_frame_flags,
                mv_step_param,
                avg_frame_low_motion: rc.avg_frame_low_motion,
                frames_since_golden: rc.frames_since_golden,
                is_src_frame_alt_ref: rc.is_src_frame_alt_ref,
                high_source_sad: rc.high_source_sad,
                percent_blocks_with_motion: rc.percent_blocks_with_motion,
                frame_source_sad: rc.frame_source_sad,
                high_motion_content_screen_rtc: rc.high_motion_content_screen_rtc,
                noise_estimate_enabled: noise_est,
                use_svc,
                svc_spatial_layer_id,
                svc_has_lower_quality_layer: svc.has_lower_quality_layer,
                svc_prev_phase,
                svc_skip_mvsearch_last: svc.skip_mvsearch_last,
                svc_skip_mvsearch_gf: svc.skip_mvsearch_gf,
                svc_skip_mvsearch_altref: svc.skip_mvsearch_altref,
                set_ref_frame_config: ppi_rtc.set_ref_frame_config,
                non_reference_frame: ppi_rtc.non_reference_frame,
                svc_golden_matches_superframe,
                gf_temporal_ref,
                seg_ref_active: seg_info.0,
                seg_ref_frame: seg_info.1,
                seg_skip_active: seg_info.2,
                use_model_yrd_large: use_model_large,
                rt_fullpel_step: rt_sf.fullpel_search_step_param,
                reduce_mv_pel_precision_highmotion: rt_sf.reduce_mv_pel_precision_highmotion,
                reduce_mv_pel_precision_lowcomplex: rt_sf.reduce_mv_pel_precision_lowcomplex,
                subpel_force_stop: sf.mv_sf.subpel_force_stop,
                use_adaptive_subpel_search: rt_sf.use_adaptive_subpel_search,
                increase_source_sad_thresh: rt_sf.increase_source_sad_thresh,
                tx_size_level_based_on_qstep: rt_sf.tx_size_level_based_on_qstep,
                sse_early_term_inter_search: rt_sf.sse_early_term_inter_search as i32,
                disable_dual_filter: sf.interp_sf.disable_dual_filter,
                extra_prune_warped: sf.inter_sf.extra_prune_warped,
                warp_search_method: sf.mv_sf.warp_search_method,
                warp_search_iters: sf.mv_sf.warp_search_iters,
                hash_max_8x8_intrabc_blocks: sf.mv_sf.hash_max_8x8_intrabc_blocks,
                rt_intrabc_miss_mode: rt_sf.rt_intrabc_miss_mode,
                prune_intra_mode_using_best_sad_so_far: rt_sf
                    .prune_intra_mode_using_best_sad_so_far,
                prune_h_pred_using_best_mode_so_far: rt_sf.prune_h_pred_using_best_mode_so_far,
                enable_intra_mode_pruning_using_neighbors: rt_sf
                    .enable_intra_mode_pruning_using_neighbors,
                prune_palette_search_nonrd: rt_sf.prune_palette_search_nonrd,
                rt_use_intrabc: rt_sf.rt_use_intrabc,
                rt_prune_intrabc_nonrd: rt_sf.rt_prune_intrabc_nonrd,
                ref_frame_comp_nonrd: rt_sf.ref_frame_comp_nonrd,
                check_globalmv_on_single_ref: rt_sf.check_globalmv_on_single_ref,
                reuse_inter_pred_nonrd: rt_sf.reuse_inter_pred_nonrd,
                use_nonrd_altref_frame: rt_sf.use_nonrd_altref_frame,
                short_circuit_low_temp_var: rt_sf.short_circuit_low_temp_var,
                use_comp_ref_nonrd: rt_sf.use_comp_ref_nonrd,
                check_only_zero_zeromv_on_large_blocks: rt_sf
                    .check_only_zero_zeromv_on_large_blocks,
                nonrd_prune_ref_frame_search_sf: rt_sf.nonrd_prune_ref_frame_search,
                cb_pred_filter_search_sf: sf.interp_sf.cb_pred_filter_search,
                use_nonrd_filter_search: rt_sf.use_nonrd_filter_search,
                skip_compound_based_on_var: rt_sf.skip_compound_based_on_var,
                skip_newmv_mode_sad_screen: rt_sf.skip_newmv_mode_sad_screen,
                prune_compoundmode_with_singlemode_var: rt_sf
                    .prune_compoundmode_with_singlemode_var,
                source_metrics_sb_nonrd: rt_sf.source_metrics_sb_nonrd,
                skip_newmv_flat_blocks_screen: rt_sf.skip_newmv_flat_blocks_screen,
                nonrd_aggressive_skip: rt_sf.nonrd_aggressive_skip,
                prune_compoundmode_with_singlecompound_var: rt_sf
                    .prune_compoundmode_with_singlecompound_var,
                use_idtx_nonrd: rt_sf.use_idtx_nonrd,
                prune_idtx_nonrd: rt_sf.prune_idtx_nonrd,
                adaptive_rd_thresh: sf.inter_sf.adaptive_rd_thresh,
                aq_mode: oxcf.q_cfg.aq_mode,
                rd_threshes_blk: threshes,
                dequant_y: deq_y,
                above_nb: nb_summary(ab_nb),
                left_nb: nb_summary(lf_nb),
                ctx_num_4x4_blk: ctx_4x4,
            }
        }

        #[inline(always)]
        fn fullpel_search(
            &mut self,
            bs: BLOCK_SIZE,
            cmv: &mut MV,
            smv: FULLPEL_MV,
            step: i32,
            cl: &mut [i32; 5],
            fm: &mut FULLPEL_MV,
            st: &mut FULLPEL_MV_STATS,
        ) -> u32 {
            let mut sad = 0u32;
            self.raw_motion_pred(
                None,
                None,
                Some(ExtraMotion::Fullpel(
                    bs, cmv, smv, step, cl, fm, st, &mut sad,
                )),
                None,
            );
            sad
        }

        #[inline(always)]
        fn subpel_search(
            &mut self,
            bs: BLOCK_SIZE,
            rmv: &MV,
            cl: Option<&[i32; 5]>,
            forced_stop: Option<SUBPEL_FORCE_STOP>,
            smv: MV,
            bst: Option<&FULLPEL_MV_STATS>,
            agg: bool,
            ri: usize,
            out: &mut MV,
        ) -> bool {
            let mut ok = false;
            self.raw_motion_pred(
                None,
                None,
                Some(ExtraMotion::Subpel(
                    bs,
                    rmv,
                    cl,
                    forced_stop,
                    smv,
                    bst,
                    agg,
                    ri,
                    out,
                    &mut ok,
                )),
                None,
            );
            ok
        }

        #[inline(always)]
        fn motion_ffi(&mut self, op: core_impl::MotionFfi<'_>) -> core_impl::MotionFfiRes {
            self.raw_motion_pred(Some(op), None, None, None).0.unwrap()
        }

        #[inline(always)]
        fn pred_var_ffi(&mut self, op: core_impl::PredVarFfi<'_>) -> core_impl::PredVarFfiRes {
            self.raw_motion_pred(None, Some(op), None, None).1.unwrap()
        }

        #[inline(always)]
        fn intra_misc_ffi(
            &mut self,
            op: core_impl::IntraMiscFfi<'_>,
        ) -> core_impl::IntraMiscFfiRes {
            self.raw_motion_pred(None, None, None, Some(op)).2.unwrap()
        }
    }

    enum ExtraMotion<'a> {
        Fullpel(
            BLOCK_SIZE,
            &'a mut MV,
            FULLPEL_MV,
            i32,
            &'a mut [i32; 5],
            &'a mut FULLPEL_MV,
            &'a mut FULLPEL_MV_STATS,
            &'a mut u32,
        ),
        Subpel(
            BLOCK_SIZE,
            &'a MV,
            Option<&'a [i32; 5]>,
            Option<SUBPEL_FORCE_STOP>,
            MV,
            Option<&'a FULLPEL_MV_STATS>,
            bool,
            usize,
            &'a mut MV,
            &'a mut bool,
        ),
    }

    impl RawNonrdOps<'_> {
        #[cfg_attr(not(debug_assertions), inline(always))]
        #[allow(clippy::type_complexity)]
        fn raw_motion_pred(
            &mut self,
            mut m_opt: Option<core_impl::MotionFfi<'_>>,
            mut p_opt: Option<core_impl::PredVarFfi<'_>>,
            ex_opt: Option<ExtraMotion<'_>>,
            mut in_opt: Option<core_impl::IntraMiscFfi<'_>>,
        ) -> (
            Option<core_impl::MotionFfiRes>,
            Option<core_impl::PredVarFfiRes>,
            Option<core_impl::IntraMiscFfiRes>,
        ) {
            use aom_convolve_copy_c as f_copy;
            use av1_above_block_mode as f_abm;
            use av1_block_yrd as f_yrd;
            use av1_block_yrd_idtx as f_idtx;
            use av1_copy_usable_ref_mv_stack_and_weight as f_copy_mv;
            use av1_drl_ctx as f_drl;
            use av1_enc_build_inter_predictor as f_bip;
            use av1_enc_build_inter_predictor_y_nonrd as f_bipy;
            use av1_estimate_intra_mode as f_eim;
            use av1_findSamples as f_samps;
            use av1_find_best_ref_mvs_from_stack as f_fbrm;
            use av1_find_mv_refs as f_find_mvr;
            use av1_find_projection as f_proj;
            use av1_find_ref_dv as f_frdv;
            use av1_foreach_transformed_block_in_plane as f_ftb;
            use av1_full_pixel_search as f_fps;
            use av1_get_default_mv_search_method as f_dmv;
            use av1_get_force_skip_low_temp_var as f_ltv;
            use av1_get_force_skip_low_temp_var_small_sb as f_ltvs;
            use av1_get_ref_mv as f_get_rmv;
            use av1_get_scaled_ref_frame as f_sc_ref;
            use av1_get_search_site_config as f_ssc;
            use av1_get_switchable_rate as f_swr;
            use av1_int_pro_motion_estimation as f_ipme;
            use av1_intrabc_hash_search as f_ihs;
            use av1_is_dv_valid as f_dvv;
            use av1_is_scaled as f_is_sc;
            use av1_left_block_mode as f_lbm;
            use av1_make_default_fullpel_ms_params as f_mdfp;
            use av1_make_default_subpel_ms_params as f_sub_p;
            use av1_mode_context_analyzer as f_mca;
            use av1_model_rd_for_sb_uv as f_mruv;
            use av1_mv_bit_cost as f_mvc;
            use av1_noise_estimate_extract_level as f_nel;
            use av1_refine_warped_mv as f_ref_w;
            use av1_search_palette_mode_luma as f_spl;
            use av1_selectSamples as f_sel_s;
            use av1_set_ms_to_intra_mode as f_smi;
            use av1_setup_pred_block as f_pred_b;
            use core_impl::{
                IntraMiscFfi as I, IntraMiscFfiRes as IR, MotionFfi as M, MotionFfiRes as MR,
                NonrdOps as _, NonrdQuery as Q, PredVarFfi as P, PredVarFfiRes as PR,
            };
            use find_predictors as f_pred;
            use get_ref_frame_yv12_buf as f_yv12;
            use get_ref_scale_factors_const as f_rsf;
            use init_estimate_block_intra_args as f_ieia;
            use init_inter_block_params as f_iibp;
            use init_subpel_params as f_isp;
            use model_rd_with_curvfit as f_mrcf;
            use motion_mode_allowed as f_mma;
            use prune_palette_testing_inter as f_ppi;
            use set_ref_ptrs as f_srp;
            const XD_Q: [unsafe extern "C-unwind" fn(*const MACROBLOCKD) -> i32; 3] = [
                av1_get_skip_txfm_context,
                av1_get_intra_inter_context,
                av1_get_comp_reference_type_context,
            ];
            const LTV_FNS: [unsafe extern "C-unwind" fn(*const u8, i32, i32, BLOCK_SIZE) -> i32;
                2] = [f_ltv, f_ltvs];
            let ok = if let Some(op) = &m_opt {
                self.check_motion(op)
            } else if let Some(op) = &p_opt {
                self.check_pred(op)
            } else if let Some(op) = &ex_opt {
                self.check_search(op)
            } else if let Some(op) = &in_opt {
                self.check_intra(op)
            } else {
                true
            };
            assert!(ok, "operation outside the current block");
            if let Some(op) = in_opt {
                match op {
                    I::CopyMbmiExt(rft) => {
                        // Only one of the 29 entries of each table is copied.
                        let mut best = self.with_ctx(|ct| ct.mbmi_ext_best);
                        self.with_x_ref(|x| {
                            crate::av1::encoder::rdopt::copy_mbmi_ext_safe(
                                &mut best,
                                &x.mbmi_ext,
                                rft,
                            )
                        });
                        self.with_ctx(|ct| ct.mbmi_ext_best = best);
                        return (None, None, Some(IR::Unit));
                    }
                    I::Query(Q::RefFrameType(rf)) => {
                        return (
                            None,
                            None,
                            Some(IR::I32(crate::av1::encoder::rdopt::ref_frame_type_safe(rf))),
                        );
                    }
                    other => in_opt = Some(other),
                }
            }
            if let Some(op) = p_opt {
                match op {
                    P::InitPredPool(bw, pixels_in_block) => {
                        let orig = self.with_x_ref(|x| x.e_mbd.plane[AOM_PLANE_Y as usize].dst);
                        let pb = self.pred_buf.as_deref_mut().expect("pred pool");
                        let tb = self.tmp_buffer.as_deref_mut().expect("pred pool");
                        // Every slot can be read from here on, also before a prediction is stored.
                        pb[..pixels_in_block * 3].fill(MaybeUninit::new(0));
                        let base_ptr = pb.as_mut_ptr().cast::<u8>();
                        for (i, slot) in tb.iter_mut().enumerate().take(3) {
                            slot.data = base_ptr.wrapping_add(pixels_in_block * i);
                            slot.stride = bw;
                            slot.in_use = 0;
                        }
                        tb[3] = PRED_BUFFER {
                            data: orig.buf,
                            stride: orig.stride,
                            in_use: 0,
                        };
                        return (None, Some(PR::Unit), None);
                    }
                    P::GetPredBuffer => {
                        return (None, Some(PR::Slot(self.alloc_pred_slot())), None)
                    }
                    P::FreePredBuffer(slot) => {
                        if let Some(s) = slot {
                            self.tmp_buffer.as_deref_mut().expect("pred pool")[s as usize].in_use =
                                0;
                        }
                        return (None, Some(PR::Unit), None);
                    }
                    P::SetXdDstToSlot(s, stride) => {
                        let slot = self.tmp_buffer.as_deref().expect("pred pool")[s as usize];
                        self.with_x(|x| {
                            x.e_mbd.plane[AOM_PLANE_Y as usize].dst.buf = slot.data;
                            x.e_mbd.plane[AOM_PLANE_Y as usize].dst.stride =
                                stride.unwrap_or(slot.stride);
                        });
                        return (None, Some(PR::Unit), None);
                    }
                    P::SetDefaultInterpFilters(f) => {
                        let flt = av1_broadcast_interp_filter(av1_unswitchable_filter(f));
                        self.with_mi(|m| m.interp_filters = flt);
                        return (None, Some(PR::Unit), None);
                    }
                    P::SetupScaleFactorsNoScale(w, h) => {
                        let mut sf = scale_factors {
                            x_scale_fp: 0,
                            y_scale_fp: 0,
                            x_step_q4: 0,
                            y_step_q4: 0,
                        };
                        crate::av1::common::scale::setup_scale_factors_for_frame(
                            &mut sf, w, h, w, h,
                        );
                        return (None, Some(PR::Scale(sf)), None);
                    }
                    other => p_opt = Some(other),
                }
            }
            let (c, x, ctx, mut yz, mut i32_o, mut u32_o, mut i64_o, mut d_c) =
                (self.cpi, self.x, self.ctx, 0u32, 0i32, 0u32, 0i64, 0i64);
            let (mut sse_u, mut dis, mut mv_o, mut opt_u8, mut sc_p) = (
                0u32,
                0i32,
                int_mv { as_int: 0 },
                None,
                ptr::null::<YV12_BUFFER_CONFIG>(),
            );
            let (mut n0, mut n1, mut b_o, mut i16_o) = (
                int_mv { as_int: 0 },
                int_mv { as_int: 0 },
                false,
                (0i16, 0i16),
            );
            let mut mp_o = (DC_PRED as PREDICTION_MODE, DC_PRED as PREDICTION_MODE);
            let mut st_u = MaybeUninit::<FULLPEL_MV_STATS>::zeroed();
            let mut ia_u = MaybeUninit::<estimate_block_intra_args>::zeroed();
            let ne_p = self.cpi_mut(fld!(AV1_COMP, noise_estimate));
            let (tile, ih, vl) = (
                self.x_const(fld!(MACROBLOCK, e_mbd.tile)),
                self.x_mut(fld!(MACROBLOCK, intrabc_hash_info)),
                self.x_const(fld!(MACROBLOCK, part_search_info.variance_low)),
            );
            let (cb, ab_p, lf_p, wt_len) = self.with_x_ref(|x| {
                (
                    x.e_mbd.cur_buf,
                    x.e_mbd.above_mbmi,
                    x.e_mbd.left_mbmi,
                    x.mbmi_ext.weight.len(),
                )
            });
            let (mut deq_p, mut drl_wt, mut rf_p) = (
                ptr::null::<i16>(),
                ptr::null::<u16>(),
                ptr::null::<MV_REFERENCE_FRAME>(),
            );
            let (mut est_tp, mut est_tb) = (ptr::null_mut::<PRED_BUFFER>(), ptr::null_mut());
            let (mut imv_p, mut p_c0, mut p_c2, mut p_c3, mut p_c4) = (
                ptr::null_mut::<int_mv>(),
                ptr::null_mut::<::core::ffi::c_void>(),
                ptr::null_mut::<RD_STATS>(),
                ptr::null_mut::<BEST_PICKMODE>(),
                ptr::null_mut::<buf_2d>(),
            );
            let (mut s_m, mut f_v, mut b_rd) = (0usize, 0u32, 0i64);
            let (mut mm_o, mut p16, mut pr16) =
                (SIMPLE_TRANSLATION as MOTION_MODE, [0i32; 16], [0i32; 16]);
            let mut sp = MaybeUninit::<SUBPEL_MOTION_SEARCH_PARAMS>::zeroed();
            let mut fp_u = MaybeUninit::<FULLPEL_MOTION_SEARCH_PARAMS>::zeroed();
            // Loads the parameters of a handle, pointing at the copy of the reference vector in `mv`.
            let load = |u: &mut MaybeUninit<FULLPEL_MOTION_SEARCH_PARAMS>,
                        mv: &mut MV,
                        p: &IntrabcParamsHandle| {
                *mv = p.ref_mv;
                u.write(p.params).mv_cost_params.ref_mv = &raw const *mv;
            };
            let mut ip_u = MaybeUninit::<InterPredParams>::zeroed();
            let mut sub_u = MaybeUninit::<SubpelParams>::zeroed();
            let cm = self.cpi_mut::<AV1_COMMON>(fld!(AV1_COMP, common));
            let mvsf = self.cpi_const(fld!(AV1_COMP, sf.mv_sf));
            let f_ptr = self.cpi_const::<Option<fractional_mv_step_fp>>(fld!(
                AV1_COMP,
                mv_search_params.find_fractional_mv_step
            ));
            let (xd, me, rms, wt, rmc, gmvs, mc) = (
                self.x_mut(fld!(MACROBLOCK, e_mbd)),
                self.x_mut(fld!(MACROBLOCK, mbmi_ext)),
                self.x_mut(fld!(MACROBLOCK, e_mbd.ref_mv_stack)).elem(0),
                self.x_mut(fld!(MACROBLOCK, e_mbd.weight)).elem(0),
                self.x_mut(fld!(MACROBLOCK, mbmi_ext.ref_mv_count)).elem(0),
                self.x_mut(fld!(MACROBLOCK, mbmi_ext.global_mvs)).elem(0),
                self.x_mut(fld!(MACROBLOCK, mbmi_ext.mode_context)).elem(0),
            );
            let (dvc, mvc, gm, mi_s, sb0, db0, ds0, pw, ph) = self.with_x_ref(|x| {
                (
                    x.dv_costs,
                    x.mv_costs,
                    x.e_mbd.global_motion,
                    x.e_mbd.mi,
                    x.plane[0].src.buf,
                    x.e_mbd.plane[0].dst.buf,
                    x.e_mbd.plane[0].dst.stride,
                    x.e_mbd.plane[0].pre[0].width,
                    x.e_mbd.plane[0].pre[0].height,
                )
            });
            let (mut wp, mut wpr, mut a0, mut a1, mut a2, mut a3, mut p4, mut p5, mut p6) = (
                ptr::null_mut(),
                ptr::null_mut(),
                0i32,
                0i32,
                0i32,
                0i32,
                0i32,
                0i32,
                0i32,
            );
            let (mut bs0, mut rf0, mut r1, mut tx0, mut f0, mut u0) = (
                BLOCK_4X4,
                0i8,
                0i8,
                TX_4X4 as TX_SIZE,
                0 as InterpFilter,
                0u8,
            );
            let (mut mv0, mut mv1, mut fmv0, mut sse64) = (
                MV { row: 0, col: 0 },
                MV { row: 0, col: 0 },
                FULLPEL_MV { row: 0, col: 0 },
                0i64,
            );
            let (mut fp_p, mut ym_p, mut dst_p, mut wm_p, mut mvp) = (
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            );
            let (mut us_p, mut sm_u, mut sc_s, mut dst_slot, mut fn_bs) =
                (ptr::null_mut(), 0 as SEARCH_METHODS, false, None, 0usize);
            let (mut ip_p, mut sp_p, mut rdc_p, mut sk_p) = (
                ptr::null_mut::<InterPredParams>(),
                ptr::null::<SubpelParams>(),
                ptr::null_mut(),
                ptr::null_mut(),
            );
            let (mut b_s, mut b_d, mut s_s, mut s_d) =
                (ptr::null::<u8>(), ptr::null_mut::<u8>(), 0i32, 0i32);
            let (mut a_u, mut b_u, mut c_u, mut d_u, mut e_u) = (
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            );
            let (mut ex_cl_m, mut ex_cl_r, mut ex_fm, mut ex_st_m, mut ex_st_r) = (
                ptr::null_mut::<i32>(),
                ptr::null::<i32>(),
                ptr::null_mut::<FULLPEL_MV>(),
                ptr::null_mut::<FULLPEL_MV_STATS>(),
                ptr::null::<FULLPEL_MV_STATS>(),
            );
            let (mut ex_sad, mut ex_ok, mut ex_ps, mut ex_agg, mut ex_fs) = (
                ptr::null_mut::<u32>(),
                ptr::null_mut::<bool>(),
                ptr::null_mut::<u32>(),
                None::<fractional_mv_step_fp>,
                None::<SUBPEL_FORCE_STOP>,
            );
            let mut is_dv_cost = false;
            let tag: u8 = if let Some(op) = m_opt.as_mut() {
                match op {
                    M::CheckScaledRef(r) => {
                        (a0, rf0) = (*r, *r as i8);
                        0
                    }
                    M::MvBitCost(mv, rmv, dv) => {
                        (mv0, mv1, is_dv_cost) = (*mv, *rmv, *dv);
                        1
                    }
                    M::IntProMe(bs, r, col, rmv, cs, rs) => {
                        (bs0, a0, a1, mv0, a2, a3) = (*bs, *r, *col, **rmv, *cs, *rs);
                        3
                    }
                    M::GetRefMv(idx) => {
                        a0 = *idx;
                        4
                    }
                    M::FindPredictors(rf, fm, ym, bs, fl, spm, us) => {
                        (rf0, fp_p, ym_p, bs0, a0, a1, us_p) = (
                            *rf,
                            fm.as_mut_ptr(),
                            ym.as_mut_ptr(),
                            *bs,
                            *fl,
                            *spm,
                            *us as *mut _,
                        );
                        5
                    }
                    M::SetupCompPred(rf, dst, np) => {
                        (rf0, dst_p, a0) = (*rf, dst.as_mut_ptr(), *np);
                        6
                    }
                    M::FindMvRefs(rf) => {
                        rf0 = *rf;
                        7
                    }
                    M::MotionModeAllowed(a) => {
                        a0 = i32::from(*a);
                        8
                    }
                    M::FindSamples(rf) => {
                        assert!(*rf < REF_FRAMES as usize);
                        let w: *mut WARP_SAMPLE_INFO =
                            self.x_mut(fld!(MACROBLOCK, warp_sample_info)).elem(*rf);
                        wp = w.at(fld!(WARP_SAMPLE_INFO, pts)).elem(0);
                        wpr = w.at(fld!(WARP_SAMPLE_INFO, pts_inref)).elem(0);
                        9
                    }
                    M::SelectAndProject(pts, pts_r, bs, r, col, m) => {
                        (wp, wpr, bs0, a0, a1, u0, mv0) = (
                            pts.as_mut_ptr(),
                            pts_r.as_mut_ptr(),
                            *bs,
                            *r,
                            *col,
                            m.num_proj_ref,
                            mv_bits(m.mv[0]).1,
                        );
                        wm_p = &raw mut m.wm_params;
                        mvp = (&raw mut m.mv[0]).cast::<MV>();
                        10
                    }
                    M::RefineWarpedMv(rf, tot, bs, rmv, m, it) => {
                        assert!(*rf < REF_FRAMES as usize);
                        let w: *mut WARP_SAMPLE_INFO =
                            self.x_mut(fld!(MACROBLOCK, warp_sample_info)).elem(*rf);
                        wp = w.at(fld!(WARP_SAMPLE_INFO, pts)).elem(0);
                        wpr = w.at(fld!(WARP_SAMPLE_INFO, pts_inref)).elem(0);
                        (a0, bs0, mv0, sm_u, a1) = (*tot, *bs, *rmv, *m, *it);
                        11
                    }
                    M::UpdateNumProjRef => {
                        (wp, wpr) = (p16.as_mut_ptr(), pr16.as_mut_ptr());
                        13
                    }
                }
            } else if let Some(op) = p_opt.as_mut() {
                match op {
                    P::SetRefPtrs(a, b) => {
                        (rf0, r1) = (*a, *b);
                        14
                    }
                    P::InitInterBlockParams(w, h, pr, pc, sx, sy, bd) => {
                        (a0, a1, a2, a3, p4, p5, p6) = (*w, *h, *pr, *pc, *sx, *sy, *bd);
                        15
                    }
                    P::InitSubpelParams(mv, ip) => {
                        (mv0, ip_p) = (**mv, *ip as *mut _);
                        16
                    }
                    P::BuildInterPredYNonrd(ip, sp) => {
                        (ip_p, sp_p) = (*ip as *mut _, *sp as *const _);
                        17
                    }
                    P::BuildInterPred(r, col, bs, pf, pt) => {
                        (a0, a1, bs0, a2, a3) = (*r, *col, *bs, *pf, *pt);
                        18
                    }
                    P::VarSse16x16DualCell(so, d, ss, ds, s16, sse, sum, v16) => {
                        assert!(s16.len() >= 2 && v16.len() >= 2);
                        (b_s, b_d, s_s, s_d) =
                            (sb0.wrapping_offset(*so), db0.wrapping_offset(*d), *ss, *ds);
                        (a_u, b_u, c_u, d_u) = (
                            s16.as_mut_ptr(),
                            *sse as *mut _,
                            *sum as *mut _,
                            v16.as_mut_ptr(),
                        );
                        19
                    }
                    P::VarSse8x8QuadCell(so, d, ss, ds, s8, m8, sse, sum, v8) => {
                        assert!(s8.len() >= 4 && m8.len() >= 4 && v8.len() >= 4);
                        (b_s, b_d, s_s, s_d) =
                            (sb0.wrapping_offset(*so), db0.wrapping_offset(*d), *ss, *ds);
                        (a_u, e_u, b_u, c_u, d_u) = (
                            s8.as_mut_ptr(),
                            m8.as_mut_ptr(),
                            *sse as *mut _,
                            *sum as *mut _,
                            v8.as_mut_ptr(),
                        );
                        20
                    }
                    P::VfPlane(pl, bs) => {
                        assert!((0..3).contains(pl) && (*bs as usize) < BLOCK_SIZES_ALL as usize);
                        let (ps, pd) = self.with_x_ref(|x| {
                            (x.plane[*pl as usize].src, x.e_mbd.plane[*pl as usize].dst)
                        });
                        (b_s, s_s, b_d, s_d, fn_bs) =
                            (ps.buf, ps.stride, pd.buf, pd.stride, *bs as usize);
                        21
                    }
                    P::SdfLastRef(pl, bs) => {
                        assert!((0..3).contains(pl) && (*bs as usize) < BLOCK_SIZES_ALL as usize);
                        let mr = self.last_ref_bufs[*pl as usize];
                        assert!(!mr.buf.is_null());
                        let ps = self.with_x_ref(|x| x.plane[*pl as usize].src);
                        (b_s, s_s, b_d, s_d, fn_bs) =
                            (ps.buf, ps.stride, mr.buf, mr.stride, *bs as usize);
                        22
                    }
                    P::ModelRdCurvfit(bs, sse, pels) => {
                        (bs0, sse64, a0) = (*bs, *sse, *pels);
                        23
                    }
                    P::SwitchableRate(f, dual) => {
                        (f0, a0) = (*f, *dual);
                        24
                    }
                    P::BlockYrd(bs, tx, rdc, sk) => {
                        (bs0, tx0, rdc_p, sk_p) = (*bs, *tx, *rdc as *mut _, *sk as *mut _);
                        25
                    }
                    P::BlockYrdIdtx(s, bs, tx, rdc, sk) => {
                        let src = self.tmp_buffer.as_deref().expect("pred pool")[*s as usize];
                        (b_d, s_d, bs0, tx0, rdc_p, sk_p) = (
                            src.data,
                            src.stride,
                            *bs,
                            *tx,
                            *rdc as *mut _,
                            *sk as *mut _,
                        );
                        26
                    }
                    P::ModelRdUv(bs, rdc, pf, pt) => {
                        (bs0, rdc_p, a0, a1) = (*bs, *rdc as *mut _, *pf, *pt);
                        27
                    }
                    P::CopySlotIfOrig(s, w, h) => {
                        let tb = self.tmp_buffer.as_deref().expect("pred pool");
                        let src = tb[*s as usize];
                        if src.data != tb[3].data {
                            return (None, Some(PR::OptSlot(None)), None);
                        }
                        let ds = self.alloc_pred_slot();
                        let dst = self.tmp_buffer.as_deref().expect("pred pool")[ds as usize];
                        (b_s, s_s, b_d, s_d, a0, a1, dst_slot) =
                            (src.data, src.stride, dst.data, dst.stride, *w, *h, Some(ds));
                        28
                    }
                    P::CopySlotToXdDstIfNotOrig(s, w, h) => {
                        let tb = self.tmp_buffer.as_deref().expect("pred pool");
                        let src = tb[*s as usize];
                        if src.data == tb[3].data {
                            return (None, Some(PR::Unit), None);
                        }
                        (b_s, s_s, b_d, s_d, a0, a1) = (src.data, src.stride, db0, ds0, *w, *h);
                        28
                    }
                    _ => unreachable!(),
                }
            } else if let Some(ex) = ex_opt {
                match ex {
                    ExtraMotion::Fullpel(bs, cmv, smv, step, cl, fm, st, sad) => {
                        (bs0, mvp, fmv0, a0, ex_cl_m, ex_fm, ex_st_m, ex_sad) = (
                            bs,
                            cmv as *mut _,
                            smv,
                            step,
                            cl.as_mut_ptr(),
                            fm as *mut _,
                            st as *mut _,
                            sad as *mut _,
                        );
                        29
                    }
                    ExtraMotion::Subpel(bs, rmv, cl, fs, smv, bst, agg, ri, out, ok) => {
                        let afn: fractional_mv_step_fp = av1_find_best_sub_pixel_tree_pruned_more;
                        (bs0, mv0, mv1, ex_cl_r, ex_fs, ex_st_r, ex_agg, mvp, ex_ok) = (
                            bs,
                            *rmv,
                            smv,
                            cl.map_or(ptr::null(), |a| a.as_ptr()),
                            fs,
                            bst.map_or(ptr::null(), ptr::from_ref),
                            agg.then_some(afn),
                            out as *mut _,
                            ok as *mut _,
                        );
                        ex_ps = self.x_mut(fld!(MACROBLOCK, pred_sse)).elem(ri);
                        30
                    }
                }
            } else {
                match in_opt.as_mut().unwrap() {
                    I::SetupCurPredBlock(yv, np) => {
                        (dst_p, a0) = (yv.as_mut_ptr(), *np);
                        31
                    }
                    I::FindBestRefMvs(rf) => {
                        rf0 = *rf;
                        32
                    }
                    I::FindRefDv(dv, mib, r) => {
                        (imv_p, a0, a1) = (*dv as *mut _, *mib, *r);
                        33
                    }
                    I::InitIntrabcFullpel(bs, dv, smv) => {
                        (bs0, mvp, fmv0) = (*bs, *dv as *mut MV, *smv);
                        34
                    }
                    I::IntrabcHashSearch(fp, out) => {
                        load(&mut fp_u, &mut mv0, fp);
                        ex_fm = *out as *mut _;
                        35
                    }
                    I::IntrabcFullSearch(smv, fp, step, out) => {
                        load(&mut fp_u, &mut mv0, fp);
                        (fmv0, a0, ex_fm) = (*smv, *step, *out as *mut _);
                        36
                    }
                    I::IntrabcProbeSad(fp, cand) => {
                        load(&mut fp_u, &mut mv0, fp);
                        fmv0 = *cand;
                        37
                    }
                    I::IsDvValid(dv, r, col, bs, l2) => {
                        (mv0, a0, a1, bs0, a2) = (*dv, *r, *col, *bs, *l2);
                        38
                    }
                    I::InitEstimateIntraArgs => 39,
                    I::ForeachEstimateIntra(bs, a, rdc) => {
                        (a.cpi, a.x) = (self.cpi, self.x);
                        a.rdc = *rdc;
                        (bs0, p_c0) = (*bs, (*a as *mut estimate_block_intra_args).cast());
                        40
                    }
                    I::SearchPaletteLuma(bs, cost, rdc, best) => {
                        (bs0, f_v, p_c2, b_rd) = (*bs, *cost, *rdc as *mut _, *best);
                        41
                    }
                    I::EstimateIntraMode(bs, et, rc, rip, od, this_s, best_s, br, bp, sn) => {
                        assert!(
                            this_s.is_none_or(|s| (s as usize) < 4)
                                && best_s.is_none_or(|s| (s as usize) < 4),
                            "pred pool slot out of bounds"
                        );
                        est_tb = self
                            .tmp_buffer
                            .as_deref_mut()
                            .expect("pred pool")
                            .as_mut_ptr();
                        est_tp =
                            this_s.map_or(ptr::null_mut(), |s| est_tb.wrapping_add(s as usize));
                        bp.best_pred =
                            best_s.map_or(ptr::null_mut(), |s| est_tb.wrapping_add(s as usize));
                        (bs0, a0, f_v, a2, p_c4, p_c2, p_c3, ex_ps) = (
                            *bs,
                            *et,
                            *rc,
                            *rip,
                            *od as *mut _,
                            *br as *mut _,
                            *bp as *mut _,
                            *sn as *mut _,
                        );
                        42
                    }
                    I::ReadAboveLeftModes => 43,
                    I::Query(Q::SkipTxfmCtx) => {
                        s_m = 0;
                        44
                    }
                    I::Query(Q::IntraInterCtx) => {
                        s_m = 1;
                        44
                    }
                    I::Query(Q::CompRefTypeCtx) => {
                        s_m = 2;
                        44
                    }
                    I::Query(Q::ModeContextAnalyzer(rf)) => {
                        rf_p = rf.as_ptr();
                        45
                    }
                    I::Query(Q::DrlCtx(rft, d)) => {
                        assert!(*rft < wt_len);
                        drl_wt = self
                            .x_const(fld!(MACROBLOCK, mbmi_ext.weight))
                            .elem(*rft)
                            .elem(0);
                        a0 = *d;
                        46
                    }
                    I::Query(Q::ForceSkipLowTempVar(sm, r, col, bs)) => {
                        (a0, a1, a2, bs0) = (i32::from(*sm), *r, *col, *bs);
                        47
                    }
                    I::Query(Q::NoiseLevel) => 48,
                    I::Query(Q::PrunePaletteInter(sv)) => {
                        f_v = *sv;
                        49
                    }
                    I::Query(Q::DeqUv(p)) => {
                        assert!((0..3).contains(p));
                        deq_p = self.with_x_ref(|x| x.plane[*p as usize].dequant_QTX);
                        assert!(!deq_p.is_null());
                        50
                    }
                    _ => unreachable!(),
                }
            };
            let (est_tpp, stp, iap, n0p, n1p) = (
                &raw mut est_tp,
                st_u.as_mut_ptr(),
                ia_u.as_mut_ptr(),
                &raw mut n0,
                &raw mut n1,
            );
            let ebi = Some(av1_estimate_block_intra as _);
            let ltv_f = LTV_FNS[usize::from(a0 != 0)];
            let (f_gbf, py, xdq, tb, tp, zsf, zi32) = (
                get_buf_from_fullmv,
                AOM_PLANE_Y,
                XD_Q[s_m],
                est_tb,
                est_tpp,
                ptr::null::<scale_factors>(),
                ptr::null_mut::<i32>(),
            );
            let (mut fp_out, mut ia_out) = (None, None);
            let (spp, fpp, ipp, subp, yzp, ssep, rcp, dcp, dp) = (
                sp.as_mut_ptr(),
                fp_u.as_mut_ptr(),
                ip_u.as_mut_ptr(),
                sub_u.as_mut_ptr(),
                &raw mut yz,
                &raw mut sse_u,
                &raw mut i32_o,
                &raw mut d_c,
                &raw mut dis,
            );
            let (z, zn, z32) = (ptr::null_mut(), ptr::null(), ptr::null::<i32>());
            let f_hbd = is_cur_buf_hbd;
            let (mr, mc0, wgt) = (i32::from(mv0.row), i32::from(mv0.col), MV_COST_WEIGHT);
            let (d_j, d_v) = (
                dvc.at(fld!(IntraBCMVCosts, joint_mv)).elem(0),
                dvc.at(fld!(IntraBCMVCosts, dv_costs)).elem(0),
            );
            let m_j = mvc.at(fld!(MvCosts, nmv_joint_cost)).elem(0);
            let mv_j = if is_dv_cost { d_j } else { m_j };
            if tag == 1 {
                assert!(
                    if is_dv_cost {
                        !dvc.is_null()
                    } else {
                        !mvc.is_null()
                    },
                    "mv/dv costs pointer is null"
                );
            }
            let aw_p =
                self.cpi_const::<bool>(fld!(AV1_COMP, oxcf.motion_mode_cfg.allow_warped_motion));
            let f_wnp = crate::av1::encoder::encoder::warped_num_proj_safe;
            let (smc, smr) = (i32::from(mv1.col), i32::from(mv1.row));
            let chk_sub = |p: &mut SUBPEL_MOTION_SEARCH_PARAMS| -> bool {
                p.forced_stop = ex_fs.unwrap_or(p.forced_stop);
                let l = &p.mv_limits;
                smc >= l.col_min && smc <= l.col_max && smr >= l.row_min && smr <= l.row_max
            };
            let (mut sc_ref, mut ip_out, mut sp_out) = (None, None, None);
            let (f_ccl, zf, zi) = (cond_cost_list, ptr::null_mut(), ptr::null_mut());
            let (fy, fp, sr, fm, fc, sp0, rw) = (
                f_yv12, f_pred_b, f_rsf, f_find_mvr, f_copy_mv, f_sub_p, f_ref_w,
            );
            let (r, d, g, p, b0, mv, su) = (rf0, dst_p, gmvs, spp, bs0, &mv0, sm_u);
            let (dv, vm, m1, j, w) = (is_dv_cost, mvc, &mv1, mv_j, wgt);
            // SAFETY: `new` guarantees that `cpi` and `x` are set up for the current block, and the
            // `check_*` functions above hold every argument to that block, to references that have
            // a buffer, and to the bounds of the tables. The other pointers come from references
            // that outlive the call.
            unsafe {
                match tag {
                    0 => sc_ref = (f_is_sc(sr(cm, r)) != 0).then(|| f_sc_ref(c, a0).as_ref()),
                    1 => i32_o = f_mvc(mv, m1, j, if dv { d_v } else { (*vm).mv_cost_stack }, w),
                    3 => i32_o = f_ipme(c, x, b0, a0, a1, &mv0, yzp, a2, a3, 0, 0) as i32,
                    4 => mv_o = f_get_rmv(x, a0),
                    5 => f_pred(c, x, r, fp_p, ym_p, b0, a0, a1, us_p),
                    6 => {
                        if let Some(y) = fy(cm, r).as_ref() {
                            fp(xd, d, y, sr(cm, r), sr(cm, r), a0);
                        }
                    }
                    7 => (fm(cm, xd, *mi_s, r, rmc, rms, wt, z, g, mc), fc(xd, me, r)).0,
                    8 => mm_o = f_mma(gm, xd, *mi_s, a0),
                    9 => i32_o = f_samps(cm, xd, wp, wpr) as i32,
                    10 => {
                        _ = (u0 > 1).then(|| u0 = f_sel_s(mvp, wp, wpr, u0 as i32, b0));
                        i32_o = f_proj(u0 as i32, wp, wpr, b0, mr, mc0, wm_p, a0, a1);
                    }
                    11 => {
                        sp0(p, c, x, b0, mv, z32);
                        rw(xd, cm, p, b0, wp, wpr, a0, su, a1);
                    }
                    13 if f_wnp(*aw_p, &**mi_s) != 0 => opt_u8 = Some(f_samps(cm, xd, wp, wpr)),
                    14 => f_srp(cm, xd, r, r1),
                    15 => {
                        f_iibp(ipp, a0, a1, a2, a3, p4, p5, p6, f_hbd(xd), 0);
                        ip_out = Some(ip_u.assume_init());
                    }
                    16 => {
                        f_isp(&mv0, ip_p, subp, pw, ph);
                        sp_out = Some(sub_u.assume_init());
                    }
                    17 => f_bipy(xd, ip_p, sp_p),
                    18 => f_bip(cm, xd, a0, a1, zn, b0, a2, a3),
                    19 => aom_get_var_sse_sum_16x16_dual.expect("non-null")(
                        b_s, s_s, b_d, s_d, a_u, b_u, c_u, d_u,
                    ),
                    20 => aom_get_var_sse_sum_8x8_quad.expect("non-null")(
                        b_s, s_s, b_d, s_d, a_u, e_u, b_u, c_u, d_u,
                    ),
                    21 => u32_o = (*(*c).ppi).fn_ptr[fn_bs].vf.unwrap()(b_s, s_s, b_d, s_d, ssep),
                    22 => i32_o = (*(*c).ppi).fn_ptr[fn_bs].sdf.unwrap()(b_s, s_s, b_d, s_d) as i32,
                    23 => f_mrcf(c, x, b0, AOM_PLANE_Y, sse64, a0, rcp, dcp),
                    24 => i32_o = f_swr(x, xd, f0, a0),
                    25 => f_yrd(x, rdc_p, sk_p, b0, tx0),
                    26 => f_idtx(x, b_d, s_d, rdc_p, sk_p, b0, tx0),
                    27 => i64_o = f_mruv(c, b0, x, xd, rdc_p, a0, a1) as i64,
                    28 => f_copy(b_s, s_s as isize, b_d, s_d as isize, a0, a1),
                    29 | 34 => {
                        let m = f_dmv(x, mvsf, b0);
                        f_mdfp(fpp, c, x, b0, mvp, fmv0, f_ssc(c, x, m), m, 0);
                        if tag == 34 {
                            f_smi(fpp, dvc);
                            fp_out = Some(IntrabcParamsHandle {
                                params: fp_u.assume_init(),
                                ref_mv: *mvp,
                                origin: self.origin(),
                            });
                        } else {
                            let cl = f_ccl(c, ex_cl_m);
                            *ex_sad = f_fps(fmv0, fpp, a0, cl, ex_fm, ex_st_m, zf) as u32;
                        }
                    }
                    30 => {
                        sp0(p, c, x, b0, mv, ex_cl_r);
                        let (mut q, f) = (sp.assume_init(), ex_agg.unwrap_or((*f_ptr).unwrap()));
                        *ex_ok = chk_sub(&mut q);
                        if *ex_ok {
                            f(xd, cm, &raw const q, mv1, ex_st_r, mvp, dp, ex_ps, zi);
                        }
                    }
                    31 => fp(xd, d, cb, zsf, zsf, a0),
                    32 => f_fbrm(0, me, r, n0p, n1p, 0),
                    33 => f_frdv(imv_p, tile, a0, a1),
                    35 => i32_o = f_ihs(c, xd, fpp, ih, ex_fm),
                    36 => i32_o = f_fps(fmv0, fpp, a0, zi32, ex_fm, stp, zf),
                    37 => {
                        let (s, rb) = ((*fpp).ms_buffers.src, (*fpp).ms_buffers.ref_0);
                        let f = (*(*fpp).vfp).sdf.unwrap();
                        u32_o = f((*s).buf, (*s).stride, f_gbf(rb, &fmv0), (*rb).stride);
                    }
                    38 => b_o = f_dvv(mv0, cm, xd, a0, a1, b0, a2) != 0,
                    39 => (f_ieia(iap, c, x), ia_out = Some(ia_u.assume_init())).0,
                    40 => f_ftb(xd, b0, py, ebi, p_c0),
                    41 => f_spl(c, x, b0, f_v, ctx, p_c2, b_rd),
                    42 => f_eim(c, x, b0, a0, f_v, a2, p_c4, tb, tp, p_c2, p_c3, ex_ps),
                    43 => mp_o = (f_abm(ab_p), f_lbm(lf_p)),
                    44 => i32_o = xdq(xd),
                    45 => i32_o = f_mca(mc, rf_p) as i32,
                    46 => i32_o = f_drl(drl_wt, a0) as i32,
                    47 => i32_o = ltv_f(vl.cast(), a1, a2, b0),
                    48 => i32_o = f_nel(ne_p) as i32,
                    49 => i32_o = i32::from(f_ppi(c, f_v)),
                    50 => i16_o = (*deq_p, *deq_p.add(1)),
                    _ => {}
                }
            }
            sc_s = sc_ref.is_some();
            let sc_ref = sc_ref.flatten();
            if let Some(op) = m_opt {
                let mut last_ref_copy: Option<[buf_2d; 3]> = None;
                let (mut sw, mut sh) = (0i32, 0i32);
                if let Some(b) = sc_ref {
                    (sc_p, (sw, sh)) = (b, crate::av1::encoder::encoder::yv12_crop_wh(b));
                }
                let res = match op {
                    M::CheckScaledRef(_) => {
                        MR::ScaledRef(sc_s.then(|| (!sc_p.is_null()).then_some((sw, sh))))
                    }
                    M::MvBitCost(..) | M::IntProMe(..) | M::FindSamples(_) => MR::I32(i32_o),
                    M::GetRefMv(_) => MR::Mv(mv_o),
                    M::FindPredictors(rf, _, ym, ..) => {
                        if rf == LAST_FRAME as MV_REFERENCE_FRAME {
                            last_ref_copy = Some(ym[LAST_FRAME as usize]);
                        }
                        MR::Unit
                    }
                    M::SetupCompPred(rf, dst, _) => {
                        if rf == LAST_FRAME as MV_REFERENCE_FRAME && !dst[0].buf.is_null() {
                            last_ref_copy = Some(*dst);
                        }
                        MR::Unit
                    }
                    M::FindMvRefs(_) | M::RefineWarpedMv(..) => MR::Unit,
                    M::MotionModeAllowed(_) => MR::MotionMode(mm_o),
                    M::SelectAndProject(.., m) => {
                        m.num_proj_ref = u0;
                        MR::Bool(i32_o == 0)
                    }
                    M::UpdateNumProjRef => MR::OptU8(opt_u8),
                };
                if let Some(bufs) = last_ref_copy {
                    self.last_ref_bufs = bufs;
                }
                return (Some(res), None, None);
            }
            if let Some(op) = p_opt {
                let res = match op {
                    P::InitInterBlockParams(..) => PR::InterParams(ip_out.unwrap()),
                    P::InitSubpelParams(mv, ip) => {
                        let sp = sp_out.unwrap();
                        let pre = self.with_x_ref(|x| x.e_mbd.plane[0].pre[0].buf);
                        self.subpel = Some((sp, *mv, pre, ip.scale_factors));
                        PR::Subpel(sp)
                    }
                    P::VfPlane(..) => PR::U32U32(u32_o, sse_u),
                    P::SdfLastRef(..) | P::SwitchableRate(..) => PR::I32(i32_o),
                    P::ModelRdCurvfit(..) => PR::I32I64(i32_o, d_c),
                    P::ModelRdUv(..) => PR::I64(i64_o),
                    P::CopySlotIfOrig(..) => PR::OptSlot(dst_slot),
                    _ => PR::Unit,
                };
                return (None, Some(res), None);
            }
            if let Some(op) = in_opt {
                let res = match op {
                    I::FindBestRefMvs(_) => IR::RefMvs(n0, n1),
                    I::InitIntrabcFullpel(..) => IR::FullpelParams(fp_out.unwrap()),
                    I::IntrabcHashSearch(..) | I::IntrabcFullSearch(..) => IR::I32(i32_o),
                    I::IntrabcProbeSad(..) => IR::U32(u32_o),
                    I::IsDvValid(dv, ..) => {
                        self.valid_dv = b_o.then_some(dv);
                        IR::Bool(b_o)
                    }
                    I::InitEstimateIntraArgs => IR::IntraArgs(ia_out.unwrap()),
                    I::EstimateIntraMode(.., this_s, best_s, _, bp, _) => {
                        let to_slot = |p: *mut PRED_BUFFER| -> Option<u8> {
                            if p.is_null() {
                                None
                            } else {
                                let diff = (p as usize)
                                    .checked_sub(est_tb as usize)
                                    .expect("pred ptr before pool");
                                let idx = diff / core::mem::size_of::<PRED_BUFFER>();
                                assert!(idx < 4);
                                Some(idx as u8)
                            }
                        };
                        *this_s = to_slot(est_tp);
                        *best_s = to_slot(bp.best_pred);
                        IR::Unit
                    }
                    I::ReadAboveLeftModes => IR::ModePair(mp_o.0, mp_o.1),
                    I::Query(Q::DeqUv(_)) => IR::I16Pair(i16_o.0, i16_o.1),
                    I::Query(_) => IR::I32(i32_o),
                    _ => IR::Unit,
                };
                return (None, None, Some(res));
            }
            (None, None, None)
        }
    }
}

use raw_nonrd::RawNonrdOps;

fn run_pick_intra_mode(
    ops: &mut RawNonrdOps<'_>,
    mut local_rd: RD_STATS,
    bsize: BLOCK_SIZE,
) -> RD_STATS {
    core_impl::pick_intra_mode(ops, &mut local_rd, bsize);
    local_rd
}

fn run_pick_inter_mode_sb(ops: &mut RawNonrdOps<'_>, bsize: BLOCK_SIZE) -> RD_STATS {
    let mut local_rd = core_impl::invalid_rd_stats();
    core_impl::pick_inter_mode_sb(ops, &mut local_rd, bsize);
    local_rd
}

const ZERO_PRED_BUFFER: PRED_BUFFER = PRED_BUFFER {
    data: ptr::null_mut(),
    stride: 0,
    in_use: 0,
};

// SAFETY: `cpi`, `x`, `rd_cost`, and `ctx` must be valid pointers with initialized encoder,
// macroblock, and pick-mode context state for the current block of size `bsize`.
pub unsafe extern "C-unwind" fn av1_nonrd_pick_intra_mode(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    rd_cost: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
) {
    let mut ops = RawNonrdOps::new(cpi, x, ctx, bsize, None);
    ptr::write(rd_cost, run_pick_intra_mode(&mut ops, *rd_cost, bsize));
}

fn alloc_pred_pool() -> (
    [PRED_BUFFER; 4],
    crate::platform::Aligned16<[MaybeUninit<u8>; 49152]>,
) {
    (
        [ZERO_PRED_BUFFER; 4],
        crate::platform::Aligned16([MaybeUninit::uninit(); 49152]),
    )
}

// SAFETY: `cpi`, `tile_data`, `x`, `rd_cost`, and `ctx` must be valid pointers with
// initialized frame, tile, macroblock, and pick-mode context state for `bsize`.
pub unsafe extern "C-unwind" fn av1_nonrd_pick_inter_mode_sb(
    cpi: *mut AV1_COMP,
    _td: *mut TileDataEnc,
    x: *mut MACROBLOCK,
    rd: *mut RD_STATS,
    bs: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
) {
    let (mut tb, mut pb) = alloc_pred_pool();
    let mut ops = RawNonrdOps::new(cpi, x, ctx, bs, Some((&mut tb, &mut pb.0)));
    rd.write(run_pick_inter_mode_sb(&mut ops, bs));
}

#[cfg(test)]
mod tests {
    use super::core_impl;
    use super::*;
    use crate::av1::encoder::nonrd_opt::get_pred_buffer;

    unsafe fn free_pred_buffer(p: *mut PRED_BUFFER) {
        if !p.is_null() {
            (&raw mut (*p).in_use).write(0);
        }
    }

    #[test]
    fn early_term_and_subpel_selection() {
        assert_eq!(
            core_impl::early_term_inter_search_with_sse(
                EARLY_TERM_IDX_1 as i32,
                BLOCK_16X16,
                1000,
                500,
                NEARESTMV as PREDICTION_MODE,
            ),
            1
        );
        assert_eq!(
            core_impl::early_term_inter_search_with_sse(
                EARLY_TERM_IDX_4 as i32,
                BLOCK_16X16,
                1000,
                500,
                NEWMV as PREDICTION_MODE,
            ),
            0
        );
        assert_eq!(
            core_impl::subpel_select(
                50,
                3,
                0,
                EIGHTH_PEL as SUBPEL_FORCE_STOP,
                640,
                480,
                100,
                kLowSad as u32,
                1000,
                BLOCK_16X16,
                FULLPEL_MV { row: 6, col: 0 },
                MV { row: 0, col: 0 },
                FULLPEL_MV { row: 0, col: 0 },
                false,
            ),
            HALF_PEL as SUBPEL_FORCE_STOP
        );
        assert_eq!(
            core_impl::subpel_select(
                50,
                1,
                0,
                EIGHTH_PEL as SUBPEL_FORCE_STOP,
                640,
                480,
                100,
                kLowSad as u32,
                1000,
                BLOCK_32X32,
                FULLPEL_MV { row: 8, col: 0 },
                MV { row: 0, col: 0 },
                FULLPEL_MV { row: 0, col: 0 },
                false,
            ),
            FULL_PEL as SUBPEL_FORCE_STOP
        );
        assert!(core_impl::use_aggressive_subpel_search_method(
            128,
            kLowSad as u32,
            200,
            true,
            false,
        ));
    }

    #[test]
    fn tx_size_variance_rollup_and_newmv_bias() {
        let mut force_skip = 0i32;
        let tx = core_impl::calculate_tx_size(
            TX_MODE_SELECT as TX_MODE,
            2,
            128,
            64,
            8,
            BLOCK_32X32,
            10,
            20,
            10,
            [0, 0],
            NO_AQ as AQ_MODE,
            0,
            &mut force_skip,
        );
        assert_eq!(force_skip, 1);
        assert_eq!(tx as i32, TX_16X16 as i32);

        let sse8 = [100u32, 120, 140, 160];
        let sum8 = [4i32, 4, 4, 4];
        let mut var16 = [0u32; 1];
        let mut sse16 = [0u32; 1];
        let mut sum16 = [0i32; 1];
        core_impl::calculate_variance(
            2,
            2,
            TX_8X8 as TX_SIZE,
            &sse8,
            &sum8,
            &mut var16,
            &mut sse16,
            &mut sum16,
        );
        assert_eq!(sse16[0], 520);
        assert_eq!(sum16[0], 16);
        assert_eq!(var16[0], 520 - ((16 * 16) >> 8));

        let biased = core_impl::newmv_diff_bias(
            Some((0, 0)),
            Some((0, 0)),
            NEWMV as PREDICTION_MODE,
            1000,
            BLOCK_64X64,
            32,
            0,
            8,
            100,
            kLowSad as u32,
        );
        assert_eq!(biased, 4000);
    }

    #[test]
    fn cost_pruning_and_palette_decisions() {
        let ref_costs = core_impl::estimate_single_ref_frame_costs(
            false,
            [10, 20],
            5,
            true,
            &[[1, 2], [3, 4], [5, 6], [0, 0], [0, 0], [0, 0]],
            true,
        );
        assert_eq!(ref_costs[INTRA_FRAME as usize], 10);
        assert_eq!(ref_costs[LAST_FRAME as usize], 26);
        assert_eq!(ref_costs[GOLDEN_FRAME as usize], 30);
        assert_eq!(ref_costs[ALTREF_FRAME as usize], 32);
        assert_eq!(ref_costs[LAST2_FRAME as usize], 26);
        assert_eq!(ref_costs[ALTREF2_FRAME as usize], 32);

        let mut vars = [[u32::MAX; 8]; 4];
        vars[0][LAST_FRAME as usize] = 100;
        assert!(core_impl::skip_comp_based_on_var(&vars, BLOCK_64X64));

        assert!(core_impl::skip_mode_by_bsize_and_ref_frame(
            NEWMV as PREDICTION_MODE,
            GOLDEN_FRAME as MV_REFERENCE_FRAME,
            BLOCK_32X32,
            0,
            100,
            0,
            0,
        ));
        assert!(core_impl::enable_palette(
            true,
            1,
            1,
            1280,
            720,
            1,
            0,
            false,
            true,
            BLOCK_16X16,
            400,
            0,
            0,
            0,
            50,
        ));
    }

    #[test]
    fn intra_loop_and_filter_search_core() {
        let bmode_costs = [50i32; 13];
        let (best_rdc, best_mode) = core_impl::pick_intra_mode_loop_core(
            300,
            4,
            4,
            BLOCK_16X16,
            false,
            false,
            true,
            true,
            DC_PRED as PREDICTION_MODE,
            DC_PRED as PREDICTION_MODE,
            false,
            &bmode_costs,
            [20, 10],
            512,
            |mode| {
                let dist = if mode as i32 == H_PRED as i32 {
                    100
                } else {
                    1000
                };
                (
                    RD_STATS {
                        rate: 100,
                        zero_rate: 0,
                        dist,
                        rdcost: 0,
                        sse: dist,
                        skip_txfm: 0,
                    },
                    0,
                )
            },
        );
        assert_eq!(best_mode as i32, H_PRED as i32);
        assert!(best_rdc.rdcost < i64::MAX);

        let mut new_best_count = 0usize;
        let (best_idx, stats, tx, early, var) = core_impl::search_filter_ref_core(
            1,
            512,
            &mut (),
            |_, f| {
                let dist = if f.x_filter as i32 == EIGHTTAP_SMOOTH as i32 {
                    50
                } else {
                    500
                };
                (
                    RD_STATS {
                        rate: 10,
                        zero_rate: 0,
                        dist,
                        rdcost: 0,
                        sse: dist,
                        skip_txfm: 0,
                    },
                    TX_8X8 as TX_SIZE,
                    0,
                    dist as u32,
                )
            },
            |_| new_best_count += 1,
        );
        assert_eq!(best_idx, 1);
        assert_eq!(stats.dist, 50);
        assert_eq!(tx as i32, TX_8X8 as i32);
        assert_eq!(early, 0);
        assert_eq!(var, 50);
        assert_eq!(new_best_count, 2);
    }

    #[test]
    fn pred_buffer_reuse_provenance_under_miri() {
        unsafe {
            let mut pred_buf = crate::platform::Aligned16([0u8; 3 * 64]);
            let mut orig_dst = [7u8; 64];
            let mut tmp_buffer = [PRED_BUFFER {
                data: ptr::null_mut(),
                stride: 0,
                in_use: 0,
            }; 4];
            let base_ptr = pred_buf.0.as_mut_ptr();
            for (idx, slot) in tmp_buffer.iter_mut().enumerate().take(3) {
                slot.data = base_ptr.add(64 * idx);
                slot.stride = 8;
                slot.in_use = 0;
            }
            tmp_buffer[3].data = orig_dst.as_mut_ptr();
            tmp_buffer[3].stride = 8;
            tmp_buffer[3].in_use = 0;

            let tmp_buffer_ptr = tmp_buffer.as_mut_ptr();

            // Mode 0 starts on slot 3 (`orig_dst`).
            let first_pred = tmp_buffer_ptr.add(3);
            assert_eq!(
                (&raw const (*first_pred).data).read(),
                orig_dst.as_mut_ptr()
            );
            let mut best_pred = first_pred;

            // Mode 1 allocates a scratch buffer while `best_pred` still points into `tmp_buffer`.
            let mode1_pred = tmp_buffer_ptr.offset(get_pred_buffer(tmp_buffer_ptr, 3) as isize);
            let mode1_data = (&raw const (*mode1_pred).data).read();
            mode1_data.write(42);
            // Mode 1 becomes the new best; free old best (`slot 3`).
            free_pred_buffer(best_pred);
            best_pred = mode1_pred;

            // Mode 2 allocates a second scratch buffer while `best_pred` (`mode1_pred`) stays live.
            let mode2_pred = tmp_buffer_ptr.offset(get_pred_buffer(tmp_buffer_ptr, 3) as isize);
            let mode2_data = (&raw const (*mode2_pred).data).read();
            mode2_data.write(99);
            // Mode 2 loses and is freed, then `best_pred` is still readable with intact provenance.
            free_pred_buffer(mode2_pred);
            assert_eq!((&raw const (*best_pred).data).read().read(), 42);
            assert_eq!((&raw const (*best_pred).in_use).read(), 1);
            free_pred_buffer(best_pred);
            assert_eq!((&raw const (*tmp_buffer_ptr).in_use).read(), 0);
        }
    }

    #[test]
    #[should_panic(expected = "pred pool slot out of bounds")]
    fn nonrd_estimate_intra_mode_rejects_oob_slot_rule_a_miri() {
        let layout_cpi = std::alloc::Layout::new::<AV1_COMP>();
        let layout_x = std::alloc::Layout::new::<MACROBLOCK>();
        let layout_ctx = std::alloc::Layout::new::<PICK_MODE_CONTEXT>();
        // SAFETY: zero-initialized C POD structs freed before unwind propagates.
        let cpi = unsafe { std::alloc::alloc_zeroed(layout_cpi).cast::<AV1_COMP>() };
        let x = unsafe { std::alloc::alloc_zeroed(layout_x).cast::<MACROBLOCK>() };
        let ctx = unsafe { std::alloc::alloc_zeroed(layout_ctx).cast::<PICK_MODE_CONTEXT>() };
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut pb = vec![MaybeUninit::<u8>::zeroed(); 49152];
            let pb_arr: &mut [MaybeUninit<u8>; 49152] = pb.as_mut_slice().try_into().unwrap();
            let mut tb = [ZERO_PRED_BUFFER; 4];
            let mut orig_dst = buf_2d {
                buf: ptr::null_mut(),
                buf0: ptr::null_mut(),
                width: 0,
                height: 0,
                stride: 0,
            };
            // SAFETY: zeroed C POD struct; `cpi` was allocated above.
            let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
            unsafe { (*cpi).common.seq_params = &raw mut seq };
            let mut this_s = Some(99u8);
            let mut best_s = None;
            let mut br = core_impl::invalid_rd_stats();
            let mut bp: BEST_PICKMODE = unsafe { core::mem::zeroed() };
            let mut sn = 0u32;
            // SAFETY: `cpi`, `x`, and `ctx` are valid disjoint allocations.
            let mut ops =
                unsafe { RawNonrdOps::new(cpi, x, ctx, BLOCK_8X8, Some((&mut tb, pb_arr))) };
            let _ = core_impl::NonrdOps::intra_misc_ffi(
                &mut ops,
                core_impl::IntraMiscFfi::EstimateIntraMode(
                    BLOCK_8X8,
                    0,
                    0,
                    0,
                    &mut orig_dst,
                    &mut this_s,
                    &mut best_s,
                    &mut br,
                    &mut bp,
                    &mut sn,
                ),
            );
        }));
        // SAFETY: reclaim all three heap allocations so Miri sees zero leaks.
        unsafe {
            std::alloc::dealloc(cpi.cast(), layout_cpi);
            std::alloc::dealloc(x.cast(), layout_x);
            std::alloc::dealloc(ctx.cast(), layout_ctx);
        }
        if let Err(p) = res {
            std::panic::resume_unwind(p);
        }
    }

    #[test]
    #[should_panic(expected = "operation outside the current block")]
    fn nonrd_prediction_rejects_another_block_size() {
        fn zeroed<T>() -> Box<T> {
            // SAFETY: only used with C structs that are valid when zeroed.
            unsafe { Box::<T>::new_zeroed().assume_init() }
        }
        let (mut cpi, mut seq) = (zeroed::<AV1_COMP>(), zeroed::<SequenceHeader>());
        let (mut x, mut ctx) = (zeroed::<MACROBLOCK>(), zeroed::<PICK_MODE_CONTEXT>());
        let mut mi = zeroed::<MB_MODE_INFO>();
        let mut grid = [mi.as_mut() as *mut MB_MODE_INFO];
        cpi.common.seq_params = seq.as_mut();
        x.e_mbd.mi = grid.as_mut_ptr();
        // SAFETY: all structs outlive `ops` and are used through it only.
        let mut ops =
            unsafe { RawNonrdOps::new(cpi.as_mut(), x.as_mut(), ctx.as_mut(), BLOCK_8X8, None) };
        let op = core_impl::PredVarFfi::BuildInterPred(0, 0, BLOCK_64X64, 0, 0);
        let _ = core_impl::NonrdOps::pred_var_ffi(&mut ops, op);
    }
}
