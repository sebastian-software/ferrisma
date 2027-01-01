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
    av1_mode_context_analyzer, av1_ref_frame_type, av1_selectSamples,
};
use crate::av1::common::pred_common::{
    av1_get_comp_reference_type_context, av1_get_intra_inter_context, av1_get_skip_txfm_context,
};
use crate::av1::common::reconinter::{
    init_inter_block_params, init_subpel_params, set_default_interp_filters,
};
use crate::av1::common::reconintra::av1_allow_intrabc;
use crate::av1::common::scale::{av1_is_scaled, av1_setup_scale_factors_for_frame};
use crate::av1::common::warped_motion::av1_find_projection;
use crate::av1::encoder::aq_cyclicrefresh::cyclic_refresh_segment_id_boosted;
use crate::av1::encoder::av1_noise_estimate::av1_noise_estimate_extract_level;
use crate::av1::encoder::encodemb::av1_foreach_transformed_block_in_plane;
use crate::av1::encoder::encodemv::{av1_find_best_ref_mvs_from_stack, av1_get_ref_mv};
use crate::av1::encoder::encoder::{
    cond_cost_list, get_chessboard_index, get_ref_frame_yv12_buf, is_lossless_requested,
    is_one_pass_rt_lag_params, set_ref_ptrs, warped_motion_update_num_proj_ref,
};
use crate::av1::encoder::intra_mode_search::av1_search_palette_mode_luma;
use crate::av1::encoder::mcomp::{
    av1_find_best_sub_pixel_tree_pruned_more, av1_full_pixel_search, av1_int_pro_motion_estimation,
    av1_intrabc_hash_search, av1_is_subpelmv_in_range, av1_make_default_fullpel_ms_params,
    av1_make_default_subpel_ms_params, av1_mv_bit_cost, av1_refine_warped_mv,
    av1_set_ms_to_intra_mode, get_buf_from_fullmv,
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
use crate::av1::encoder::rdopt::av1_copy_mbmi_ext_to_mbmi_ext_frame;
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

    pub(super) trait NonrdOps {
        fn with_x<R>(&mut self, f: impl FnOnce(&mut MACROBLOCK) -> R) -> R;
        fn with_mi<R>(&mut self, f: impl FnOnce(&mut MB_MODE_INFO) -> R) -> R;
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
        let skip = ops.with_x(|x| x.txfm_search_info.skip_txfm);
        let mi = ops.with_mi(|mi| *mi);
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
        let (ref_0, ref_mv_idx) =
            ops.with_mi(|mi| (mi.ref_frame[0] as i32, mi.ref_mv_idx() as i32));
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
        let (rdmult, qindex, src_sad, src_var) = ops.with_x(|x| {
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
            let (pred_mv_sad_last, qindex, src_sad, src_var) = ops.with_x(|x| {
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
            let mi_mv0 = ops.with_mi(|mi| mi.mv[0]);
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
        let (src_sad, color_sens, uv_sub) = ops.with_x(|x| {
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
        let (mi_tx, mi_mode) = ops.with_mi(|mi| (mi.tx_size, mi.mode));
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

        let (s_st, d_st) = ops.with_x(|x| (x.plane[0].src.stride, x.e_mbd.plane[0].dst.stride));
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
        let (tx_mode_search_type, bd, src_var, color_sens) = ops.with_x(|x| {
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
        let (force_skip_blk, tx_mode_search_type, qindex, bd, src_var, color_sens) =
            ops.with_x(|x| {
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
            ops.with_mi(|mi| mi.tx_size = TX_16X16 as TX_SIZE);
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

        let (s_st, d_st) = ops.with_x(|x| (x.plane[0].src.stride, x.e_mbd.plane[0].dst.stride));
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
        let (seg_id, mi_mode) = ops.with_mi(|mi| (mi.segment_id() as i32, mi.mode));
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
        ops.with_mi(|mi| mi.tx_size = tx_size);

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
        let (force_skip_blk, tx_mode_search_type, qindex, bd, src_var, color_sens) =
            ops.with_x(|x| {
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
        let (ref_0, seg_id) = ops.with_mi(|mi| (mi.ref_frame[0] as i32, mi.segment_id() as i32));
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
        ops.with_mi(|mi| mi.tx_size = tx_size);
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
            let mv0 = ops.with_mi(|mi| super::mv_bits(mi.mv[0]).1);
            let sf0 = ops.with_x(|x| x.e_mbd.block_ref_scale_factors[0]);
            inter_pred_params_sr.scale_factors = sf0;
            let PredVarFfiRes::Subpel(sp) =
                ops.pred_var_ffi(PredVarFfi::InitSubpelParams(&mv0, inter_pred_params_sr))
            else {
                unreachable!()
            };
            subpel_params = sp;
        }
        let rdmult = ops.with_x(|x| x.rdmult);
        let (best_filter_index, out_stats, best_tx_size, best_early_term, best_var) =
            search_filter_ref_core(
                fi.disable_dual_filter,
                rdmult,
                ops,
                |ops, f| {
                    ops.with_mi(|mi| mi.interp_filters = int_interpfilters { as_filters: f });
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
                    let tx_sz = ops.with_mi(|mi| mi.tx_size);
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
        let base_mbmi = ops.with_mi(|mi| *mi);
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
        let rdmult = ops.with_x(|x| x.rdmult);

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
                ops.with_x(|x| {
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
                        let (refined_int, refined_mv, _) =
                            ops.with_mi(|mi| super::mv_bits(mi.mv[0]));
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
                        let mm = ops.with_mi(|mi| mi.motion_mode as usize);
                        let mm_cost =
                            ops.with_x(|x| x.mode_costs.motion_mode_cost[bsize as usize][mm]);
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
                    best_mbmi = ops.with_mi(|mi| *mi);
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
        let (mi_row, mi_col, tile, ori_pre, intrabc_cost1, rdmult) = ops.with_x(|x| {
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
        ) = ops.with_x(|x| {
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
        let seg_id = ops.with_mi(|mi| mi.segment_id() as usize);
        let tx_size = select_intra_tx_size(
            bsize,
            tx_mode_search_type,
            fi.base_qindex,
            source_variance,
            mi_row,
            mi_col,
        );
        ops.with_mi(|mi| mi.tx_size = tx_size);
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
        let bmode_costs = ops.with_x(|x| x.mode_costs.y_mode_costs[above_ctx][left_ctx]);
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
        ops.with_mi(|mi| {
            mi.mv[1] = int_mv { as_int: INVALID_MV };
            mi.mv[0] = int_mv { as_int: INVALID_MV };
        });

        let skip_ctx = query_i32(ops, NonrdQuery::SkipTxfmCtx) as usize;
        let skip_txfm_cost = ops.with_x(|x| x.mode_costs.skip_txfm_cost[skip_ctx]);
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
                ops.with_mi(|mi| mi.mode = this_mode);
                ops.intra_misc_ffi(IntraMiscFfi::ForeachEstimateIntra(
                    bsize,
                    &mut args,
                    &mut this_rdc,
                ));
                (this_rdc, args.skippable)
            },
        );

        let mi_bsize = ops.with_mi(|mi| mi.bsize);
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
        let (src_var, cs_g, cs_alt) = ops.with_x(|x| {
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
            ref_mv_idx = ops.with_mi(|mi| mi.ref_mv_idx() as i32 + 1);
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
            ops.with_x(|x| {
                let e = x.e_mbd.ref_mv_stack[ref_frame_comp][0];
                (super::mv_bits(e.this_mv).0, super::mv_bits(e.comp_mv).0)
            })
        } else if this_mode as i32 == NEAR_NEARMV as i32 {
            ops.with_x(|x| {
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
        let segment_id = ops.with_mi(|mi| mi.segment_id());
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
        let (mut orig_dst, mi_row, mi_col) = ops.with_x(|x| {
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
            let (nr_prune, src_var, src_sad, cs_g, cs_alt, pred_mv_sad_last) = ops.with_x(|x| {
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
        ) = ops.with_x(|x| {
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
        ops.with_mi(|mi| mi.tx_size = init_tx);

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
        ) = ops.with_x(|x| {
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
        let (pd_w, pd_h, sx, sy, bd_y) = ops.with_x(|x| {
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
                let (pred_mv0_last, pred_mv1_last, mut cs, force_color_check) = ops.with_x(|x| {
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
            ) = ops.with_x(|x| {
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
            ops.with_mi(|mi| {
                mi.mode = this_mode;
                mi.mv[0] = int_mv {
                    as_int: this_mv_int,
                };
                mi.mv[1] = int_mv { as_int: mv1_int };
            });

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
                ops.with_mi(|mi| mi.num_proj_ref = 1);
                if fi.switchable_motion_mode {
                    let MotionFfiRes::MotionMode(mm_allow) =
                        ops.motion_ffi(MotionFfi::MotionModeAllowed(fi.allow_warped_motion_feat))
                    else {
                        unreachable!()
                    };
                    if mm_allow as i32 == WARPED_CAUSAL as i32 {
                        let cur_n = ops.with_x(|x| x.warp_sample_info[ref_frame as usize].num);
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
                        ops.with_mi(|mi| mi.num_proj_ref = n_samp as u8);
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

            let cur_mv_safe = ops.with_mi(|mi| read_safe_mv(mi.mv[0]));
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
                frame_mv[this_mode as usize][ref_frame as usize] = ops.with_mi(|mi| mi.mv[0]);
            } else {
                let filt = select_default_interp_filter(
                    fi.interp_filter,
                    force_mv_inter_layer,
                    is_mv_subpel,
                    cb_pred_filter_search,
                    filt_select,
                );
                ops.with_mi(|mi| mi.interp_filters = filt);
                if is_single_pred {
                    let mv0 = ops.with_mi(|mi| super::mv_bits(mi.mv[0]).1);
                    let sf0 = ops.with_x(|x| x.e_mbd.block_ref_scale_factors[0]);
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
            let (no_skip_txfm_cost, skip_txfm_cost, cur_cs) = ops.with_x(|x| {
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
                let mi_tx = ops.with_mi(|mi| mi.tx_size);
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
                let rf_cur = ops.with_mi(|mi| mi.ref_frame);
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
                    let ref_mv_count = ops.with_x(|x| x.mbmi_ext.ref_mv_count[rft]);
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

        let cur_cs = ops.with_x(|x| x.color_sensitivity);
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
                let cur_tx = ops.with_mi(|mi| mi.tx_size);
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
        ops.with_mi(|mi| mi.num_proj_ref = 0);
        if let MotionFfiRes::OptU8(Some(n_samples)) = ops.motion_ffi(MotionFfi::UpdateNumProjRef) {
            ops.with_mi(|mi| mi.num_proj_ref = n_samples);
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
fn read_filter_x(f: int_interpfilters) -> (u32, u16) {
    // SAFETY: `int_interpfilters` is a C union of `as_int: u32` and `as_filters: InterpFilters`,
    // both valid for any initialized bit pattern.
    unsafe { (f.as_int, f.as_filters.x_filter) }
}

mod raw_nonrd {
    use super::*;

    pub(super) struct IntrabcParamsHandle(FULLPEL_MOTION_SEARCH_PARAMS);

    impl IntrabcParamsHandle {
        #[inline(always)]
        pub(super) fn mv_limits(&self) -> FullMvLimits {
            self.0.mv_limits
        }

        #[inline(always)]
        pub(super) fn set_mv_limits(&mut self, lim: FullMvLimits) {
            self.0.mv_limits = lim;
        }
    }

    pub(super) struct RawNonrdOps<'a> {
        cpi: *mut AV1_COMP,
        x: *mut MACROBLOCK,
        ctx: *mut PICK_MODE_CONTEXT,
        tx_map_cap: usize,
        tmp_buffer: Option<&'a mut [PRED_BUFFER; 4]>,
        pred_buf: Option<&'a mut [MaybeUninit<u8>; 49152]>,
        last_ref_bufs: [buf_2d; 3],
    }

    impl<'a> RawNonrdOps<'a> {
        // SAFETY: caller guarantees `cpi` is valid for encoder state access outside `x`,
        // `x` and `ctx` are exclusively owned by this tile thread and disjoint from each other
        // and from `(*cpi).common`/`sf`/`oxcf`/`svc`/`rc`/`rd`, and when `tx_type_map` is
        // non-null both `(*x).e_mbd.tx_type_map` and `(*ctx).tx_type_map` have at least
        // `(*ctx).num_4x4_blk` writable bytes.
        #[inline(always)]
        pub(super) unsafe fn new(
            cpi: *mut AV1_COMP,
            x: *mut MACROBLOCK,
            ctx: *mut PICK_MODE_CONTEXT,
            pred_pool: Option<(&'a mut [PRED_BUFFER; 4], &'a mut [MaybeUninit<u8>; 49152])>,
        ) -> Self {
            let (tmp_buffer, pred_buf) = match pred_pool {
                Some((tb, pb)) => (Some(tb), Some(pb)),
                None => (None, None),
            };
            Self {
                cpi,
                x,
                ctx,
                tx_map_cap: (*ctx).num_4x4_blk.max(0) as usize,
                tmp_buffer,
                pred_buf,
                last_ref_bufs: [core_impl::ZERO_BUF_2D; 3],
            }
        }

        #[inline(always)]
        fn x_mut<F>(&self, off: usize) -> *mut F {
            self.x.wrapping_byte_add(off).cast()
        }

        #[inline(always)]
        fn x_const<F>(&self, off: usize) -> *const F {
            self.x.wrapping_byte_add(off).cast()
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

    impl core_impl::NonrdOps for RawNonrdOps<'_> {
        #[inline(always)]
        fn with_x<R>(&mut self, f: impl FnOnce(&mut MACROBLOCK) -> R) -> R {
            // SAFETY: `self.x` is owned exclusively by this tile thread and no other alias into
            // `self.x` (or `(*self.cpi).td.mb`) is accessed while `f` runs.
            f(unsafe { &mut *self.x })
        }

        #[inline(always)]
        fn with_mi<R>(&mut self, f: impl FnOnce(&mut MB_MODE_INFO) -> R) -> R {
            // SAFETY: `(*self.x).e_mbd.mi[0]` points to the current block's initialized `MB_MODE_INFO`
            // owned by this tile thread and disjoint from `self.x` and `self.ctx`.
            f(unsafe { &mut **(*self.x).e_mbd.mi })
        }

        #[inline(always)]
        fn with_ctx<R>(&mut self, f: impl FnOnce(&mut PICK_MODE_CONTEXT) -> R) -> R {
            // SAFETY: `self.ctx` is owned exclusively by this tile thread and disjoint from `self.x`.
            f(unsafe { &mut *self.ctx })
        }

        #[inline(always)]
        fn with_tx_maps(&mut self, n: usize, f: impl FnOnce(&mut [u8], &mut [u8])) {
            let (xp, cp) = (
                self.with_x(|x| x.e_mbd.tx_type_map),
                self.with_ctx(|c| c.tx_type_map),
            );
            assert!(n <= self.tx_map_cap && (n == 0 || (!xp.is_null() && !cp.is_null())));
            // SAFETY: `n <= self.tx_map_cap` guarantees `xp[..n]` and `cp[..n]` are disjoint writable slices.
            let (xm, cm) = unsafe {
                (
                    core::slice::from_raw_parts_mut(xp, n),
                    core::slice::from_raw_parts_mut(cp, n),
                )
            };
            f(xm, cm);
        }

        #[inline(always)]
        fn read_frame_info(&self, bsize: BLOCK_SIZE) -> core_impl::NonrdFrameInfo {
            use crate::av1::common::av1_common_int::{num_planes_from_seq, ref_frame_map_idx};
            // SAFETY: `self.cpi`, `self.x`, and `self.ctx` are valid per the entrypoint contract;
            // the borrowed sub-structs (`common`, `sf`, `oxcf`, `svc`, `rc`, `rd`, `ppi.rtc_ref`)
            // are disjoint from `(*self.cpi).td` and immutable during block mode search.
            let (cm, sf, oxcf, svc, rc, ppi_rtc, rd, seq, cpi_s, flags, nbs, deq_y, seg_id) = unsafe {
                let (c, x) = (self.cpi, self.x);
                let (cm, xd, dq) = (
                    &(*c).common,
                    &raw const (*x).e_mbd,
                    (*x).plane[0].dequant_QTX,
                );
                let nb_of = |p: *const MB_MODE_INFO| {
                    p.as_ref().map(|m| core_impl::NeighborSummary {
                        ref_frame0: m.ref_frame[0],
                        interp_filters: m.interp_filters,
                        mv0: m.mv[0],
                    })
                };
                let cs = (
                    (*c).speed,
                    (*c).ref_frame_flags,
                    (*c).mv_search_params.mv_step_param,
                    (*c).noise_estimate.enabled,
                    (*(*c).ppi).use_svc,
                    (*self.ctx).num_4x4_blk,
                );
                let fl = (
                    av1_allow_intrabc(cm) != 0,
                    is_lossless_requested(&raw const (*c).oxcf.rc_cfg) != 0,
                    is_one_pass_rt_lag_params(c) != 0,
                    get_model_rd_flag(c, xd, bsize),
                );
                (
                    cm,
                    &(*c).sf,
                    &(*c).oxcf,
                    &(*c).svc,
                    &(*c).rc,
                    &(*(*c).ppi).rtc_ref,
                    &(*c).rd,
                    &*cm.seq_params,
                    cs,
                    fl,
                    (nb_of((*xd).above_mbmi), nb_of((*xd).left_mbmi)),
                    [*dq, *dq.add(1)],
                    (**(*xd).mi).segment_id() as usize,
                )
            };
            let (speed, ref_frame_flags, mv_step_param, noise_estimate_enabled, use_svc, ctx_4x4) =
                cpi_s;
            let (allow_intrabc, is_lossless, is_rt_lag, use_model_large) = flags;
            let num_planes = num_planes_from_seq(seq);
            let (li, gi) = (
                ref_frame_map_idx(cm, LAST_FRAME as i8),
                ref_frame_map_idx(cm, GOLDEN_FRAME as i8),
            );
            let gf_temporal_ref = i32::from(
                li != INVALID_IDX
                    && gi != INVALID_IDX
                    && cm.ref_scale_factors[li as usize].x_scale_fp
                        == cm.ref_scale_factors[gi as usize].x_scale_fp
                    && cm.ref_scale_factors[li as usize].y_scale_fp
                        == cm.ref_scale_factors[gi as usize].y_scale_fp,
            );
            let (width, height, base_qindex) = (cm.width, cm.height, cm.quant_params.base_qindex);
            let (feat, cur) = (&cm.features, &cm.current_frame);
            let seg_active =
                |lvl: u8| cm.seg.enabled != 0 && (cm.seg.feature_mask[seg_id] & (1 << lvl)) != 0;
            let seg_ref = seg_active(SEG_LVL_REF_FRAME as u8);
            let seg_info = (
                seg_ref,
                seg_ref.then(|| i32::from(cm.seg.feature_data[seg_id][SEG_LVL_REF_FRAME as usize])),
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
                noise_estimate_enabled,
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
                above_nb: nbs.0,
                left_nb: nbs.1,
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
            let mut fp = MaybeUninit::<FULLPEL_MOTION_SEARCH_PARAMS>::zeroed();
            let (cpi, x, fpp, clp, z) = (
                self.cpi,
                self.x,
                fp.as_mut_ptr(),
                cl.as_mut_ptr(),
                ptr::null_mut(),
            );
            // SAFETY: `cpi`, `x`, and output buffers are valid for fullpel motion search.
            unsafe {
                let m = av1_get_default_mv_search_method(x, &raw const (*cpi).sf.mv_sf, bs);
                let ss = av1_get_search_site_config(cpi, x, m);
                av1_make_default_fullpel_ms_params(fpp, cpi, x, bs, cmv, smv, ss, m, 0);
                av1_full_pixel_search(smv, fpp, step, cond_cost_list(cpi, clp), fm, st, z) as u32
            }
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
            assert!(ri < REF_FRAMES as usize);
            let mut sp = MaybeUninit::<SUBPEL_MOTION_SEARCH_PARAMS>::zeroed();
            let (cpi, x, mut dis, spp, clp, st, z) = (
                self.cpi,
                self.x,
                0i32,
                sp.as_mut_ptr(),
                cl.map_or(ptr::null(), |a| a.as_ptr()),
                bst.map_or(ptr::null(), ptr::from_ref),
                ptr::null_mut(),
            );
            let (xd, ps, dp) = (
                self.x_mut(core::mem::offset_of!(MACROBLOCK, e_mbd)),
                self.x_mut::<u32>(core::mem::offset_of!(MACROBLOCK, pred_sse))
                    .wrapping_add(ri),
                &raw mut dis,
            );
            // SAFETY: `cpi`, `x`, `xd`, `ps` (`ri < REF_FRAMES` checked above), `clp`, and `out`
            // are valid for subpel motion search; `sp` is initialized before use.
            unsafe {
                av1_make_default_subpel_ms_params(spp, cpi, x, bs, rmv, clp);
                let mut p = sp.assume_init();
                if let Some(fs) = forced_stop {
                    p.forced_stop = fs;
                }
                if av1_is_subpelmv_in_range(&raw const p.mv_limits, smv) == 0 {
                    return false;
                }
                let f = if agg {
                    av1_find_best_sub_pixel_tree_pruned_more
                } else {
                    (*cpi)
                        .mv_search_params
                        .find_fractional_mv_step
                        .expect("non-null")
                };
                f(
                    xd,
                    &raw const (*cpi).common,
                    &raw const p,
                    smv,
                    st,
                    out,
                    dp,
                    ps,
                    z,
                );
                true
            }
        }

        #[inline(always)]
        fn motion_ffi(&mut self, op: core_impl::MotionFfi<'_>) -> core_impl::MotionFfiRes {
            use core_impl::{MotionFfi as M, MotionFfiRes as R};
            let (cpi, x, mut yz) = (self.cpi, self.x, 0u32);
            let (mut p16, mut pr16) = ([0i32; 16], [0i32; 16]);
            let mut sp = MaybeUninit::<SUBPEL_MOTION_SEARCH_PARAMS>::zeroed();
            let (xd, me, rms, wt, rmc, gmvs, mc) = (
                self.x_mut(core::mem::offset_of!(MACROBLOCK, e_mbd)),
                self.x_mut(core::mem::offset_of!(MACROBLOCK, mbmi_ext)),
                self.x_mut(core::mem::offset_of!(MACROBLOCK, e_mbd.ref_mv_stack)),
                self.x_mut(core::mem::offset_of!(MACROBLOCK, e_mbd.weight)),
                self.x_mut(core::mem::offset_of!(MACROBLOCK, mbmi_ext.ref_mv_count)),
                self.x_mut(core::mem::offset_of!(MACROBLOCK, mbmi_ext.global_mvs)),
                self.x_mut(core::mem::offset_of!(MACROBLOCK, mbmi_ext.mode_context)),
            );
            let (spp, yzp, p16p, pr16p, z) = (
                sp.as_mut_ptr(),
                &raw mut yz,
                p16.as_mut_ptr(),
                pr16.as_mut_ptr(),
                ptr::null_mut(),
            );
            // SAFETY: `self.cpi` and `self.x` are valid per the entrypoint contract; all output
            // references and slice/array pointers satisfy each libaom motion-search helper's bounds
            // and initialization preconditions.
            unsafe {
                let cm = &raw mut (*cpi).common;
                match op {
                    M::CheckScaledRef(r) => {
                        if av1_is_scaled(get_ref_scale_factors_const(cm, r as i8)) == 0 {
                            return R::ScaledRef(None);
                        }
                        let sr = av1_get_scaled_ref_frame(cpi, r);
                        R::ScaledRef(Some(sr.as_ref().map(|b| {
                            (
                                b.c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                                b.c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                            )
                        })))
                    }
                    M::MvBitCost(mv, rmv, dv) => {
                        let (j, c) = if dv {
                            (
                                (*(*x).dv_costs).joint_mv.as_ptr(),
                                (*(*x).dv_costs).dv_costs.as_ptr(),
                            )
                        } else {
                            (
                                (*(*x).mv_costs).nmv_joint_cost.as_ptr(),
                                (*(*x).mv_costs).mv_cost_stack as *const *mut i32,
                            )
                        };
                        R::I32(av1_mv_bit_cost(&mv, &rmv, j, c, MV_COST_WEIGHT))
                    }
                    M::IntProMe(bs, r, c, rmv, cs, rs) => R::I32(av1_int_pro_motion_estimation(
                        cpi, x, bs, r, c, rmv, yzp, cs, rs, 0, 0,
                    ) as i32),
                    M::GetRefMv(idx) => R::Mv(av1_get_ref_mv(x, idx)),
                    M::FindPredictors(rf, fm, ym, bs, fl, spm, us) => {
                        find_predictors(
                            cpi,
                            x,
                            rf,
                            fm.as_mut_ptr(),
                            ym.as_mut_ptr(),
                            bs,
                            fl,
                            spm,
                            us,
                        );
                        if rf == LAST_FRAME as MV_REFERENCE_FRAME {
                            self.last_ref_bufs = ym[LAST_FRAME as usize];
                        }
                        R::Unit
                    }
                    M::SetupCompPred(rf, dst, np) => {
                        let yv = get_ref_frame_yv12_buf(cm, rf);
                        if !yv.is_null() {
                            let sf = get_ref_scale_factors_const(cm, rf);
                            av1_setup_pred_block(xd, dst.as_mut_ptr(), yv, sf, sf, np);
                            if rf == LAST_FRAME as MV_REFERENCE_FRAME {
                                self.last_ref_bufs = *dst;
                            }
                        }
                        R::Unit
                    }
                    M::FindMvRefs(rf) => {
                        av1_find_mv_refs(cm, xd, *(*xd).mi, rf, rmc, rms, wt, z, gmvs, mc);
                        av1_copy_usable_ref_mv_stack_and_weight(xd, me, rf);
                        R::Unit
                    }
                    M::MotionModeAllowed(a) => R::MotionMode(motion_mode_allowed(
                        (*xd).global_motion,
                        xd,
                        *(*xd).mi,
                        i32::from(a),
                    )),
                    M::FindSamples(rf) => {
                        let w = &mut (*x).warp_sample_info[rf];
                        R::I32(
                            av1_findSamples(cm, xd, w.pts.as_mut_ptr(), w.pts_inref.as_mut_ptr())
                                as i32,
                        )
                    }
                    M::SelectAndProject(pts, pts_r, bs, r, c, m) => {
                        let (p, pr, mut npr) =
                            (pts.as_mut_ptr(), pts_r.as_mut_ptr(), m.num_proj_ref);
                        if npr > 1 {
                            npr = av1_selectSamples(&raw mut m.mv[0].as_mv, p, pr, npr as i32, bs);
                            m.num_proj_ref = npr;
                        }
                        let mv = m.mv[0].as_mv;
                        R::Bool(
                            av1_find_projection(
                                npr as i32,
                                p,
                                pr,
                                bs,
                                mv.row as i32,
                                mv.col as i32,
                                &raw mut m.wm_params,
                                r,
                                c,
                            ) == 0,
                        )
                    }
                    M::RefineWarpedMv(rf, total, bs, rmv, m, it) => {
                        av1_make_default_subpel_ms_params(spp, cpi, x, bs, &rmv, ptr::null());
                        let sp_v = sp.assume_init();
                        let w = &mut (*x).warp_sample_info[rf];
                        av1_refine_warped_mv(
                            xd,
                            cm,
                            &raw const sp_v,
                            bs,
                            w.pts.as_mut_ptr(),
                            w.pts_inref.as_mut_ptr(),
                            total,
                            m,
                            it,
                        );
                        R::Unit
                    }
                    M::UpdateNumProjRef => R::OptU8(
                        (warped_motion_update_num_proj_ref(cpi, *(*xd).mi) != 0)
                            .then(|| av1_findSamples(cm, xd, p16p, pr16p)),
                    ),
                }
            }
        }

        #[inline(always)]
        fn pred_var_ffi(&mut self, op: core_impl::PredVarFfi<'_>) -> core_impl::PredVarFfiRes {
            use core_impl::{PredVarFfi as P, PredVarFfiRes as R};
            match op {
                P::InitPredPool(bw, pixels_in_block) => {
                    let orig = self.with_x(|x| x.e_mbd.plane[AOM_PLANE_Y as usize].dst);
                    let pb = self.pred_buf.as_deref_mut().expect("pred pool");
                    let tb = self.tmp_buffer.as_deref_mut().expect("pred pool");
                    assert!(pixels_in_block * 3 <= pb.len());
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
                    return R::Unit;
                }
                P::GetPredBuffer => return R::Slot(self.alloc_pred_slot()),
                P::FreePredBuffer(slot) => {
                    if let Some(s) = slot {
                        self.tmp_buffer.as_deref_mut().expect("pred pool")[s as usize].in_use = 0;
                    }
                    return R::Unit;
                }
                P::SetXdDstToSlot(s, stride) => {
                    let slot = self.tmp_buffer.as_deref().expect("pred pool")[s as usize];
                    self.with_x(|x| {
                        x.e_mbd.plane[AOM_PLANE_Y as usize].dst.buf = slot.data;
                        x.e_mbd.plane[AOM_PLANE_Y as usize].dst.stride =
                            stride.unwrap_or(slot.stride);
                    });
                    return R::Unit;
                }
                _ => {}
            }
            let (cpi, x) = (self.cpi, self.x);
            let (mut sse_u, mut r_c, mut d_c) = (0u32, 0i32, 0i64);
            let mut ip_u = MaybeUninit::<InterPredParams>::zeroed();
            let mut sp_u = MaybeUninit::<SubpelParams>::zeroed();
            let mut sf_u = MaybeUninit::<scale_factors>::zeroed();
            let (f16, f8) = (
                aom_get_var_sse_sum_16x16_dual.expect("non-null"),
                aom_get_var_sse_sum_8x8_quad.expect("non-null"),
            );
            let xd: *mut MACROBLOCKD = self.x_mut(core::mem::offset_of!(MACROBLOCK, e_mbd));
            let (sb0, db0, ds0, pw, ph) = self.with_x(|x| {
                (
                    x.plane[0].src.buf,
                    x.e_mbd.plane[0].dst.buf,
                    x.e_mbd.plane[0].dst.stride,
                    x.e_mbd.plane[0].pre[0].width,
                    x.e_mbd.plane[0].pre[0].height,
                )
            });
            let copy_slot = match op {
                P::CopySlotIfOrig(s, ..) => {
                    let tb = self.tmp_buffer.as_deref().expect("pred pool");
                    let src = tb[s as usize];
                    if src.data == tb[3].data {
                        let dst_s = self.alloc_pred_slot();
                        let dst = self.tmp_buffer.as_deref().expect("pred pool")[dst_s as usize];
                        Some((src.data, src.stride, dst.data, dst.stride, Some(dst_s)))
                    } else {
                        return R::OptSlot(None);
                    }
                }
                P::CopySlotToXdDstIfNotOrig(s, ..) => {
                    let tb = self.tmp_buffer.as_deref().expect("pred pool");
                    let src = tb[s as usize];
                    if src.data != tb[3].data {
                        Some((src.data, src.stride, db0, ds0, None))
                    } else {
                        return R::Unit;
                    }
                }
                P::BlockYrdIdtx(s, ..) => {
                    let src = self.tmp_buffer.as_deref().expect("pred pool")[s as usize];
                    Some((src.data, src.stride, ptr::null_mut(), 0, None))
                }
                _ => None,
            };
            match &op {
                P::VarSse16x16DualCell(_, _, _, _, s16, _, _, v16) => {
                    assert!(s16.len() >= 2 && v16.len() >= 2);
                }
                P::VarSse8x8QuadCell(_, _, _, _, s8, m8, _, _, v8) => {
                    assert!(s8.len() >= 4 && m8.len() >= 4 && v8.len() >= 4);
                }
                _ => {}
            }
            let (ipp, spp, sfp, ssep, rcp, dcp, z) = (
                ip_u.as_mut_ptr(),
                sp_u.as_mut_ptr(),
                sf_u.as_mut_ptr(),
                &raw mut sse_u,
                &raw mut r_c,
                &raw mut d_c,
                ptr::null(),
            );
            // SAFETY: `self.cpi`, `self.x`, and adapter-owned prediction/variance buffers are valid
            // for the current block; all slice outputs are bounds-checked before raw pointer passing.
            unsafe {
                let cm = &raw mut (*cpi).common;
                match op {
                    P::InitPredPool(..)
                    | P::GetPredBuffer
                    | P::FreePredBuffer(_)
                    | P::SetXdDstToSlot(..) => unreachable!(),
                    P::SetDefaultInterpFilters(f) => {
                        set_default_interp_filters(*(*xd).mi, f);
                        R::Unit
                    }
                    P::SetRefPtrs(r0, r1) => {
                        set_ref_ptrs(cm, xd, r0, r1);
                        R::Unit
                    }
                    P::InitInterBlockParams(w, h, pr, pc, sx, sy, bd) => {
                        init_inter_block_params(
                            ipp,
                            w,
                            h,
                            pr,
                            pc,
                            sx,
                            sy,
                            bd,
                            is_cur_buf_hbd(xd),
                            0,
                        );
                        R::InterParams(ip_u.assume_init())
                    }
                    P::InitSubpelParams(mv, ip) => {
                        init_subpel_params(mv, ip, spp, pw, ph);
                        R::Subpel(sp_u.assume_init())
                    }
                    P::SetupScaleFactorsNoScale(w, h) => {
                        av1_setup_scale_factors_for_frame(sfp, w, h, w, h);
                        R::Scale(sf_u.assume_init())
                    }
                    P::BuildInterPredYNonrd(ip, sp) => {
                        av1_enc_build_inter_predictor_y_nonrd(xd, ip, sp);
                        R::Unit
                    }
                    P::BuildInterPred(r, c, bs, pf, pt) => {
                        av1_enc_build_inter_predictor(cm, xd, r, c, z, bs, pf, pt);
                        R::Unit
                    }
                    P::VarSse16x16DualCell(so, do_, ss, ds, s16, sse, sum, v16) => {
                        let (sp, vp) = (s16.as_mut_ptr(), v16.as_mut_ptr());
                        f16(sb0.offset(so), ss, db0.offset(do_), ds, sp, sse, sum, vp);
                        R::Unit
                    }
                    P::VarSse8x8QuadCell(so, do_, ss, ds, s8, m8, sse, sum, v8) => {
                        let (sp, mp, vp) = (s8.as_mut_ptr(), m8.as_mut_ptr(), v8.as_mut_ptr());
                        f8(
                            sb0.offset(so),
                            ss,
                            db0.offset(do_),
                            ds,
                            sp,
                            mp,
                            sse,
                            sum,
                            vp,
                        );
                        R::Unit
                    }
                    P::VfPlane(pl, bs) => {
                        let (p, pd) = (&(*x).plane[pl as usize].src, &(*xd).plane[pl as usize].dst);
                        let vf = (*(*cpi).ppi).fn_ptr[bs as usize].vf.expect("non-null");
                        R::U32U32(vf(p.buf, p.stride, pd.buf, pd.stride, ssep), sse_u)
                    }
                    P::SdfLastRef(pl, bs) => {
                        assert!((0..3).contains(&pl));
                        let mr = self.last_ref_bufs[pl as usize];
                        assert!(!mr.buf.is_null());
                        let p = &(*x).plane[pl as usize].src;
                        let sdf = (*(*cpi).ppi).fn_ptr[bs as usize].sdf.expect("non-null");
                        R::I32(sdf(p.buf, p.stride, mr.buf, mr.stride) as i32)
                    }
                    P::ModelRdCurvfit(bs, sse, pels) => {
                        model_rd_with_curvfit(cpi, x, bs, AOM_PLANE_Y, sse, pels, rcp, dcp);
                        R::I32I64(r_c, d_c)
                    }
                    P::SwitchableRate(f, dual) => R::I32(av1_get_switchable_rate(x, xd, f, dual)),
                    P::BlockYrd(bs, tx, rdc, sk) => {
                        av1_block_yrd(x, rdc, sk, bs, tx);
                        R::Unit
                    }
                    P::BlockYrdIdtx(_, bs, tx, rdc, sk) => {
                        let (data, st, ..) = copy_slot.unwrap();
                        av1_block_yrd_idtx(x, data, st, rdc, sk, bs, tx);
                        R::Unit
                    }
                    P::ModelRdUv(bs, rdc, pf, pt) => {
                        R::I64(av1_model_rd_for_sb_uv(cpi, bs, x, xd, rdc, pf, pt) as i64)
                    }
                    P::CopySlotIfOrig(_, w, h) => {
                        let (sb, ss, db, ds, dst_s) = copy_slot.unwrap();
                        aom_convolve_copy_c(sb, ss as isize, db, ds as isize, w, h);
                        R::OptSlot(dst_s)
                    }
                    P::CopySlotToXdDstIfNotOrig(_, w, h) => {
                        let (sb, ss, db, ds, _) = copy_slot.unwrap();
                        aom_convolve_copy_c(sb, ss as isize, db, ds as isize, w, h);
                        R::Unit
                    }
                }
            }
        }

        #[inline(always)]
        fn intra_misc_ffi(
            &mut self,
            mut op: core_impl::IntraMiscFfi<'_>,
        ) -> core_impl::IntraMiscFfiRes {
            use core_impl::{IntraMiscFfi as I, IntraMiscFfiRes as R, NonrdQuery as Q};
            const XD_Q: [unsafe extern "C-unwind" fn(*const MACROBLOCKD) -> i32; 3] = [
                av1_get_skip_txfm_context,
                av1_get_intra_inter_context,
                av1_get_comp_reference_type_context,
            ];
            let (cpi, x, ctx) = (self.cpi, self.x, self.ctx);
            let (mut n0, mut n1) = (int_mv { as_int: 0 }, int_mv { as_int: 0 });
            let mut fp_u = MaybeUninit::<FULLPEL_MOTION_SEARCH_PARAMS>::zeroed();
            let mut st_u = MaybeUninit::<FULLPEL_MV_STATS>::zeroed();
            let mut ia_u = MaybeUninit::<estimate_block_intra_args>::zeroed();
            let (xd, me, tile, ih, vl, mc) = (
                self.x_mut(core::mem::offset_of!(MACROBLOCK, e_mbd)),
                self.x_const(core::mem::offset_of!(MACROBLOCK, mbmi_ext)),
                self.x_const(core::mem::offset_of!(MACROBLOCK, e_mbd.tile)),
                self.x_mut(core::mem::offset_of!(MACROBLOCK, intrabc_hash_info)),
                self.x_const(core::mem::offset_of!(
                    MACROBLOCK,
                    part_search_info.variance_low
                )),
                self.x_const(core::mem::offset_of!(MACROBLOCK, mbmi_ext.mode_context)),
            );
            let (dvc, cb) = self.with_x(|x| (x.dv_costs, x.e_mbd.cur_buf));
            let mut est_tp = ptr::null_mut::<PRED_BUFFER>();
            let est_tb = match &mut op {
                I::EstimateIntraMode(.., this_s, best_s, _, bp, _) => {
                    let tb = self
                        .tmp_buffer
                        .as_deref_mut()
                        .expect("pred pool")
                        .as_mut_ptr();
                    est_tp = this_s.map_or(ptr::null_mut(), |s| tb.wrapping_add(s as usize));
                    bp.best_pred = best_s.map_or(ptr::null_mut(), |s| tb.wrapping_add(s as usize));
                    tb
                }
                _ => ptr::null_mut(),
            };
            let mut post_est: Option<(&mut Option<u8>, &mut Option<u8>, *mut PRED_BUFFER)> = None;
            let est_tpp = &raw mut est_tp;
            let (fpp, stp, iap, n0p, n1p, z, zn) = (
                fp_u.as_mut_ptr(),
                st_u.as_mut_ptr(),
                ia_u.as_mut_ptr(),
                &raw mut n0,
                &raw mut n1,
                ptr::null_mut(),
                ptr::null(),
            );
            // SAFETY: `self.cpi`, `self.x`, `self.ctx`, and all passed argument structs are valid for
            // each intra, intraBC, palette, or context-query call.
            let res = unsafe {
                let cm = &raw mut (*cpi).common;
                match op {
                    I::SetupCurPredBlock(yv, np) => {
                        av1_setup_pred_block(xd, yv.as_mut_ptr(), cb, zn, zn, np);
                        R::Unit
                    }
                    I::FindBestRefMvs(rf) => {
                        av1_find_best_ref_mvs_from_stack(0, me, rf, n0p, n1p, 0);
                        R::RefMvs(n0, n1)
                    }
                    I::FindRefDv(dv, mib, r) => {
                        av1_find_ref_dv(dv, tile, mib, r);
                        R::Unit
                    }
                    I::InitIntrabcFullpel(bs, dv, smv) => {
                        let m = av1_get_default_mv_search_method(x, &raw const (*cpi).sf.mv_sf, bs);
                        let ss = av1_get_search_site_config(cpi, x, m);
                        av1_make_default_fullpel_ms_params(fpp, cpi, x, bs, dv, smv, ss, m, 0);
                        av1_set_ms_to_intra_mode(fpp, dvc);
                        R::FullpelParams(IntrabcParamsHandle(fp_u.assume_init()))
                    }
                    I::IntrabcHashSearch(fp, out) => {
                        R::I32(av1_intrabc_hash_search(cpi, xd, &raw const fp.0, ih, out))
                    }
                    I::IntrabcFullSearch(smv, fp, step, out) => R::I32(av1_full_pixel_search(
                        smv,
                        &raw mut fp.0,
                        step,
                        z,
                        out,
                        stp,
                        z.cast(),
                    )),
                    I::IntrabcProbeSad(fp, cand) => {
                        let (src, rf, f) = (
                            fp.0.ms_buffers.src,
                            fp.0.ms_buffers.ref_0,
                            (*fp.0.vfp).sdf.expect("non-null"),
                        );
                        R::U32(f(
                            (*src).buf,
                            (*src).stride,
                            get_buf_from_fullmv(rf, &cand),
                            (*rf).stride,
                        ))
                    }
                    I::IsDvValid(dv, r, c, bs, l2) => {
                        R::Bool(av1_is_dv_valid(dv, cm, xd, r, c, bs, l2) != 0)
                    }
                    I::InitEstimateIntraArgs => {
                        init_estimate_block_intra_args(iap, cpi, x);
                        R::IntraArgs(ia_u.assume_init())
                    }
                    I::ForeachEstimateIntra(bs, a, rdc) => {
                        a.rdc = rdc;
                        let ap = (a as *mut estimate_block_intra_args).cast();
                        av1_foreach_transformed_block_in_plane(
                            xd,
                            bs,
                            AOM_PLANE_Y,
                            Some(av1_estimate_block_intra),
                            ap,
                        );
                        R::Unit
                    }
                    I::SearchPaletteLuma(bs, cost, rdc, best) => {
                        av1_search_palette_mode_luma(cpi, x, bs, cost, ctx, rdc, best);
                        R::Unit
                    }
                    I::EstimateIntraMode(bs, et, rc, rip, od, this_s, best_s, br, bp, sn) => {
                        av1_estimate_intra_mode(
                            cpi, x, bs, et, rc, rip, od, est_tb, est_tpp, br, bp, sn,
                        );
                        post_est = Some((this_s, best_s, bp.best_pred));
                        R::Unit
                    }
                    I::ReadAboveLeftModes => R::ModePair(
                        av1_above_block_mode((*xd).above_mbmi),
                        av1_left_block_mode((*xd).left_mbmi),
                    ),
                    I::CopyMbmiExt(rft) => {
                        av1_copy_mbmi_ext_to_mbmi_ext_frame(&raw mut (*ctx).mbmi_ext_best, me, rft);
                        R::Unit
                    }
                    I::Query(q) => match q {
                        Q::SkipTxfmCtx => R::I32(XD_Q[0](xd)),
                        Q::IntraInterCtx => R::I32(XD_Q[1](xd)),
                        Q::CompRefTypeCtx => R::I32(XD_Q[2](xd)),
                        Q::ModeContextAnalyzer(rf) => {
                            R::I32(av1_mode_context_analyzer(mc, rf.as_ptr()) as i32)
                        }
                        Q::RefFrameType(rf) => R::I32(av1_ref_frame_type(rf.as_ptr()) as i32),
                        Q::DrlCtx(rft, d) => {
                            R::I32(av1_drl_ctx((*me).weight[rft].as_ptr(), d) as i32)
                        }
                        Q::ForceSkipLowTempVar(sm, r, c, bs) => R::I32(if sm {
                            av1_get_force_skip_low_temp_var_small_sb(vl, r, c, bs)
                        } else {
                            av1_get_force_skip_low_temp_var(vl, r, c, bs)
                        }),
                        Q::NoiseLevel => R::I32(av1_noise_estimate_extract_level(
                            &raw mut (*cpi).noise_estimate,
                        ) as i32),
                        Q::PrunePaletteInter(sv) => {
                            R::I32(i32::from(prune_palette_testing_inter(cpi, sv)))
                        }
                        Q::DeqUv(p) => {
                            let dq = (*x).plane[p as usize].dequant_QTX;
                            R::I16Pair(*dq, *dq.add(1))
                        }
                    },
                }
            };
            if let Some((this_s, best_s, bp_p)) = post_est {
                let to_slot = |p: *mut PRED_BUFFER| -> Option<u8> {
                    if p.is_null() {
                        None
                    } else {
                        let idx =
                            (p as usize - est_tb as usize) / core::mem::size_of::<PRED_BUFFER>();
                        assert!(idx < 4);
                        Some(idx as u8)
                    }
                };
                *this_s = to_slot(est_tp);
                *best_s = to_slot(bp_p);
            }
            res
        }
    }
}

use raw_nonrd::RawNonrdOps;

// SAFETY: `cpi`, `x`, `rd_cost`, and `ctx` must be valid pointers with initialized encoder,
// macroblock, and pick-mode context state for the current block of size `bsize`.
pub unsafe extern "C-unwind" fn av1_nonrd_pick_intra_mode(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    rd_cost: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
) {
    let mut ops = RawNonrdOps::new(cpi, x, ctx, None);
    let mut local_rd = *rd_cost;
    core_impl::pick_intra_mode(&mut ops, &mut local_rd, bsize);
    ptr::write(rd_cost, local_rd);
}

// SAFETY: `cpi`, `tile_data`, `x`, `rd_cost`, and `ctx` must be valid pointers with
// initialized frame, tile, macroblock, and pick-mode context state for `bsize`.
pub unsafe extern "C-unwind" fn av1_nonrd_pick_inter_mode_sb(
    cpi: *mut AV1_COMP,
    _tile_data: *mut TileDataEnc,
    x: *mut MACROBLOCK,
    rd_cost: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
) {
    let mut tb = [PRED_BUFFER {
        data: ptr::null_mut(),
        stride: 0,
        in_use: 0,
    }; 4];
    let mut pb = crate::platform::Aligned16([MaybeUninit::<u8>::uninit(); 49152]);
    let mut ops = RawNonrdOps::new(cpi, x, ctx, Some((&mut tb, &mut pb.0)));
    let mut local_rd = core_impl::invalid_rd_stats();
    core_impl::pick_inter_mode_sb(&mut ops, &mut local_rd, bsize);
    ptr::write(rd_cost, local_rd);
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
}
