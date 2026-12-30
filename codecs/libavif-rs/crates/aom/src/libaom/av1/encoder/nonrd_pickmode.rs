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
use crate::av1::common::av1_common_int::{
    av1_num_planes, get_ref_scale_factors, get_ref_scale_factors_const,
};
use crate::av1::common::blockd::{
    av1_above_block_mode, av1_allow_palette, av1_left_block_mode, compound_ref0_mode,
    compound_ref1_mode, get_plane_block_size, has_second_ref, have_nearmv_in_inter_mode,
    is_comp_ref_allowed, is_cur_buf_hbd, is_inter_block, is_inter_compound_mode, is_inter_mode,
    motion_mode_allowed,
};
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, intra_mode_context, max_txsize_lookup, mi_size_wide_log2,
    size_group_lookup, tx_mode_to_biggest_tx_size, txsize_to_bsize,
};
use crate::av1::common::convolve::get_conv_params;
use crate::av1::common::filter::{av1_broadcast_interp_filter, av1_unswitchable_filter};
use crate::av1::common::mv::{get_fullmv_from_mv, get_mv_from_fullmv};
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
use crate::av1::common::seg_common::{get_segdata, segfeature_active};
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
    get_model_rd_flag, get_pred_buffer, init_estimate_block_intra_args, intra_mode_list, mode_idx,
    prune_palette_testing_inter,
};
use crate::av1::encoder::rd::{
    av1_get_scaled_ref_frame, av1_get_switchable_rate, av1_init_rd_stats, av1_invalid_rd_stats,
    av1_setup_pred_block, mode_offset, rd_less_than_thresh,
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
    pub(super) fn search_filter_ref_core<Eval, OnNewBest>(
        disable_dual_filter: i32,
        rdmult: i32,
        mut eval_filter: Eval,
        mut on_new_best: OnNewBest,
    ) -> (i32, RD_STATS, TX_SIZE, i32, u32)
    where
        Eval: FnMut(InterpFilters) -> (RD_STATS, TX_SIZE, i32, u32),
        OnNewBest: FnMut(),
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
            let (stats, tx_size, early_term, curr_var) = eval_filter(f);
            pf_rd_stats[filter_idx as usize] = stats;
            pf_tx_size[filter_idx as usize] = tx_size;
            let cost = rdcost_calc(stats.rate, stats.dist, rdmult);
            if cost < best_cost {
                best_var = curr_var;
                best_filter_index = filter_idx;
                best_cost = cost;
                best_skip = stats.skip_txfm as i32;
                best_early_term = early_term;
                on_new_best();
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
}

// SAFETY: `mv` must be a valid initialized `int_mv` union.
#[inline(always)]
unsafe fn read_safe_mv(mv: *const int_mv) -> core_impl::SafeMv {
    let as_int = (&raw const (*mv).as_int).read();
    let m = (&raw const (*mv).as_mv).read();
    core_impl::SafeMv {
        as_int,
        row: m.row,
        col: m.col,
    }
}

// SAFETY: `mbmi` and `cm` must point to valid `MB_MODE_INFO` and `AV1_COMMON` structs.
#[inline(always)]
unsafe fn init_mbmi_nonrd(
    mbmi: *mut MB_MODE_INFO,
    pred_mode: PREDICTION_MODE,
    ref_frame0: MV_REFERENCE_FRAME,
    ref_frame1: MV_REFERENCE_FRAME,
    cm: *const AV1_COMMON,
) {
    let pmi = &raw mut (*mbmi).palette_mode_info;
    (*mbmi).set_ref_mv_idx(0);
    (&raw mut (*mbmi).mode).write(pred_mode);
    (&raw mut (*mbmi).uv_mode).write(UV_DC_PRED as UV_PREDICTION_MODE);
    (&raw mut (*mbmi).ref_frame[0]).write(ref_frame0);
    (&raw mut (*mbmi).ref_frame[1]).write(ref_frame1);
    (&raw mut (*pmi).palette_size[PLANE_TYPE_Y as usize]).write(0);
    (&raw mut (*pmi).palette_size[PLANE_TYPE_UV as usize]).write(0);
    (*mbmi).set_use_intrabc(0);
    (&raw mut (*mbmi).filter_intra_mode_info.use_filter_intra).write(0);
    (&raw mut (*mbmi).mv[1].as_int).write(0);
    (&raw mut (*mbmi).mv[0].as_int).write(0);
    (&raw mut (*mbmi).motion_mode).write(SIMPLE_TRANSLATION as MOTION_MODE);
    (&raw mut (*mbmi).num_proj_ref).write(1);
    (&raw mut (*mbmi).interintra_mode).write(0 as INTERINTRA_MODE);
    set_default_interp_filters(mbmi, (&raw const (*cm).features.interp_filter).read());
}

// SAFETY: `p` must be null or point to a valid writable `PRED_BUFFER`.
#[inline(always)]
unsafe fn free_pred_buffer(p: *mut PRED_BUFFER) {
    if !p.is_null() {
        (&raw mut (*p).in_use).write(0);
    }
}

// SAFETY: `x` and `ctx` must point to valid `MACROBLOCK` and `PICK_MODE_CONTEXT` structs
// with `x.e_mbd.mi[0]` initialized.
#[inline(always)]
unsafe fn store_coding_context_nonrd(x: *mut MACROBLOCK, ctx: *mut PICK_MODE_CONTEXT) {
    let xd = &raw mut (*x).e_mbd;
    let skip_txfm = (&raw const (*x).txfm_search_info.skip_txfm).read();
    (&raw mut (*ctx).rd_stats.skip_txfm).write(skip_txfm);
    (&raw mut (*ctx).skippable).write(skip_txfm as i32);
    let mi = (&raw const (*xd).mi).read().read();
    ptr::copy_nonoverlapping(mi, &raw mut (*ctx).mic, 1);
    av1_copy_mbmi_ext_to_mbmi_ext_frame(
        &raw mut (*ctx).mbmi_ext_best,
        &raw mut (*x).mbmi_ext,
        av1_ref_frame_type((&raw const (*mi).ref_frame).cast::<MV_REFERENCE_FRAME>()) as u8,
    );
}

// SAFETY: `bp` must point to writable storage for `BEST_PICKMODE`.
#[inline(always)]
unsafe fn init_best_pickmode(bp: *mut BEST_PICKMODE) {
    (&raw mut (*bp).best_sse).write(i64::MAX);
    (&raw mut (*bp).best_mode).write(NEARESTMV as PREDICTION_MODE);
    (&raw mut (*bp).best_ref_frame).write(LAST_FRAME as MV_REFERENCE_FRAME);
    (&raw mut (*bp).best_second_ref_frame).write(NONE_FRAME as MV_REFERENCE_FRAME);
    (&raw mut (*bp).best_tx_size).write(TX_8X8 as TX_SIZE);
    (&raw mut (*bp).tx_type).write(DCT_DCT as TX_TYPE);
    (&raw mut (*bp).best_pred_filter).write(av1_broadcast_interp_filter(EIGHTTAP_REGULAR));
    (&raw mut (*bp).best_mode_skip_txfm).write(0);
    (&raw mut (*bp).best_mode_initial_skip_flag).write(0);
    (&raw mut (*bp).best_pred).write(ptr::null_mut());
    (&raw mut (*bp).best_motion_mode).write(SIMPLE_TRANSLATION as MOTION_MODE);
    (&raw mut (*bp).num_proj_ref).write(0);
    ptr::write_bytes(&raw mut (*bp).wm_params, 0, 1);
    ptr::write_bytes(&raw mut (*bp).pmi, 0, 1);
}

// SAFETY: `cpi`, `x`, `tmp_mv`, and `rate_mv` must be valid pointers with initialized
// motion-search state on `cpi` and `x`.
unsafe fn combined_motion_search(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    tmp_mv: *mut int_mv,
    rate_mv: *mut i32,
    best_rd_sofar: i64,
    use_base_mv: i32,
) -> i32 {
    let xd = &raw mut (*x).e_mbd;
    let cm = &raw const (*cpi).common;
    let sf = &raw const (*cpi).sf;
    let mi = (&raw const (*xd).mi).read().read();
    let rt_step = (&raw const (*sf).rt_sf.fullpel_search_step_param).read();
    let step_param = if rt_step != 0 {
        rt_step
    } else {
        (&raw const (*cpi).mv_search_params.mv_step_param).read()
    };
    let ref_0 = (&raw const (*mi).ref_frame[0]).read() as i32;
    let ref_mv = av1_get_ref_mv(x, (*mi).ref_mv_idx() as i32).as_mv;
    let mut cost_list = [0i32; 5];

    if av1_is_scaled(get_ref_scale_factors_const(cm, ref_0 as MV_REFERENCE_FRAME)) != 0 {
        let scaled_ref = av1_get_scaled_ref_frame(cpi, ref_0);
        c_assert!(
            !scaled_ref.is_null(),
            c"scaled_ref != NULL",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            216,
            c"combined_motion_search"
        );
        let y_crop_w =
            (&raw const (*scaled_ref).c2rust_unnamed_1.c2rust_unnamed.y_crop_width).read();
        let y_crop_h =
            (&raw const (*scaled_ref).c2rust_unnamed_2.c2rust_unnamed.y_crop_height).read();
        c_assert!(
            y_crop_w == (&raw const (*cm).width).read()
                && y_crop_h == (&raw const (*cm).height).read(),
            c"scaled_ref->y_crop_width == cm->width && scaled_ref->y_crop_height == cm->height",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            218,
            c"combined_motion_search"
        );
    }

    let start_mv = get_fullmv_from_mv(&raw const ref_mv);
    let mut center_mv = if use_base_mv == 0 {
        ref_mv
    } else {
        (&raw const (*tmp_mv).as_mv).read()
    };
    let search_method = av1_get_default_mv_search_method(x, &raw const (*cpi).sf.mv_sf, bsize);
    let src_search_sites = av1_get_search_site_config(cpi, x, search_method);
    let mut full_ms_params: FULLPEL_MOTION_SEARCH_PARAMS = MaybeUninit::zeroed().assume_init();
    let mut best_mv_stats: FULLPEL_MV_STATS = MaybeUninit::zeroed().assume_init();
    av1_make_default_fullpel_ms_params(
        &raw mut full_ms_params,
        cpi,
        x,
        bsize,
        &raw mut center_mv,
        start_mv,
        src_search_sites,
        search_method,
        0,
    );
    let full_var_rd = av1_full_pixel_search(
        start_mv,
        &raw mut full_ms_params,
        step_param,
        cond_cost_list(cpi, cost_list.as_mut_ptr()),
        &raw mut (*tmp_mv).as_fullmv,
        &raw mut best_mv_stats,
        ptr::null_mut(),
    ) as u32;
    let mvp_full = get_mv_from_fullmv(&raw const (*tmp_mv).as_fullmv);
    let mv_costs = (&raw const (*x).mv_costs).read();
    let r_mv = av1_mv_bit_cost(
        &raw const mvp_full,
        &raw const ref_mv,
        (&raw const (*mv_costs).nmv_joint_cost).cast::<i32>(),
        (&raw const (*mv_costs).mv_cost_stack).read() as *const *mut i32,
        MV_COST_WEIGHT,
    );
    rate_mv.write(r_mv);
    let rdmult = (&raw const (*x).rdmult).read();
    let rv = core_impl::rdcost_calc(r_mv, 0, rdmult) <= best_rd_sofar;
    if rv {
        let mut ms_params: SUBPEL_MOTION_SEARCH_PARAMS = MaybeUninit::zeroed().assume_init();
        av1_make_default_subpel_ms_params(
            &raw mut ms_params,
            cpi,
            x,
            bsize,
            &raw const ref_mv,
            cost_list.as_mut_ptr(),
        );
        let fp_well = core_impl::fullpel_performed_well(bsize, full_var_rd);
        let reduce_hi = (&raw const (*sf).rt_sf.reduce_mv_pel_precision_highmotion).read();
        let reduce_lo = (&raw const (*sf).rt_sf.reduce_mv_pel_precision_lowcomplex).read();
        if reduce_hi != 0 || reduce_lo != 0 {
            ms_params.forced_stop = core_impl::subpel_select(
                (&raw const (*cpi).rc.avg_frame_low_motion).read(),
                reduce_hi,
                reduce_lo,
                (&raw const (*sf).mv_sf.subpel_force_stop).read(),
                (&raw const (*cm).width).read(),
                (&raw const (*cm).height).read(),
                (&raw const (*x).qindex).read(),
                (&raw const (*x).content_state_sb.source_sad_nonrd).read() as u32,
                (&raw const (*x).source_variance).read(),
                bsize,
                (&raw const (*tmp_mv).as_fullmv).read(),
                ref_mv,
                start_mv,
                fp_well,
            );
        }
        let subpel_start_mv = get_mv_from_fullmv(&raw const (*tmp_mv).as_fullmv);
        c_assert!(
            av1_is_subpelmv_in_range(&raw const ms_params.mv_limits, subpel_start_mv) != 0,
            c"av1_is_subpelmv_in_range(&ms_params.mv_limits, subpel_start_mv)",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            265,
            c"combined_motion_search"
        );
        let mut dis = 0i32;
        let pred_sse_ptr = (&raw mut (*x).pred_sse)
            .cast::<u32>()
            .offset(ref_0 as isize);
        if core_impl::use_aggressive_subpel_search_method(
            (&raw const (*x).qindex).read(),
            (&raw const (*x).content_state_sb.source_sad_nonrd).read() as u32,
            (&raw const (*x).source_variance).read(),
            (&raw const (*sf).rt_sf.use_adaptive_subpel_search).read(),
            fp_well,
        ) {
            av1_find_best_sub_pixel_tree_pruned_more(
                xd,
                cm,
                &raw const ms_params,
                subpel_start_mv,
                &raw const best_mv_stats,
                &raw mut (*tmp_mv).as_mv,
                &raw mut dis,
                pred_sse_ptr,
                ptr::null_mut(),
            );
        } else {
            (&raw const (*cpi).mv_search_params.find_fractional_mv_step)
                .read()
                .expect("non-null function pointer")(
                xd,
                cm,
                &raw const ms_params,
                subpel_start_mv,
                &raw const best_mv_stats,
                &raw mut (*tmp_mv).as_mv,
                &raw mut dis,
                pred_sse_ptr,
                ptr::null_mut(),
            );
        }
        let final_mv = (&raw const (*tmp_mv).as_mv).read();
        rate_mv.write(av1_mv_bit_cost(
            &raw const final_mv,
            &raw const ref_mv,
            (&raw const (*mv_costs).nmv_joint_cost).cast::<i32>(),
            (&raw const (*mv_costs).mv_cost_stack).read() as *const *mut i32,
            MV_COST_WEIGHT,
        ));
    }
    let out_mv = (&raw const (*tmp_mv).as_mv).read();
    i32::from(out_mv.col != ref_mv.col || out_mv.row != ref_mv.row)
}

// SAFETY: `cpi`, `x`, `frame_mv`, `rate_mv`, and `best_rdc` must be valid pointers.
#[allow(clippy::too_many_arguments)]
unsafe fn search_new_mv(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    frame_mv: *mut [int_mv; 8],
    ref_frame: MV_REFERENCE_FRAME,
    gf_temporal_ref: i32,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    rate_mv: *mut i32,
    best_rdc: *const RD_STATS,
) -> i32 {
    let xd = &raw mut (*x).e_mbd;
    let mi = (&raw const (*xd).mi).read().read();
    let cm = &raw mut (*cpi).common;
    let this_ref_frm_newmv = frame_mv
        .add(NEWMV as usize)
        .cast::<int_mv>()
        .add(ref_frame as usize);
    let mut y_sad_zero = 0u32;

    if ref_frame as i32 > LAST_FRAME as i32
        && (&raw const (*cpi).oxcf.rc_cfg.mode).read() as u32 == AOM_CBR as u32
        && ((&raw const (*cpi).ref_frame_flags).read() & AOM_LAST_FLAG as i32) != 0
        && gf_temporal_ref != 0
        && is_one_pass_rt_lag_params(cpi) == 0
    {
        if (bsize as i32) < BLOCK_16X16 as i32 {
            return -1;
        }
        let me_search_size_col = block_size_wide[bsize as usize] as i32 >> 1;
        let me_search_size_row = block_size_high[bsize as usize] as i32 >> 1;
        let ref_mv = av1_get_ref_mv(x, 0).as_mv;
        let tmp_sad = av1_int_pro_motion_estimation(
            cpi,
            x,
            bsize,
            mi_row,
            mi_col,
            &raw const ref_mv,
            &raw mut y_sad_zero,
            me_search_size_col,
            me_search_size_row,
            0,
            0,
        ) as i32;
        if tmp_sad > (&raw const (*x).pred_mv_sad[LAST_FRAME as usize]).read() {
            return -1;
        }
        let mi_mv0 = (&raw const (*mi).mv[0]).read();
        (&raw mut (*this_ref_frm_newmv).as_int).write(mi_mv0.as_int);
        let mut best_mv = mi_mv0;
        best_mv.as_mv.row = (best_mv.as_mv.row as i32 >> 3) as i16;
        best_mv.as_mv.col = (best_mv.as_mv.col as i32 >> 3) as i16;
        let cur = (&raw const (*this_ref_frm_newmv).as_mv).read();
        (&raw mut (*this_ref_frm_newmv).as_mv).write(MV {
            row: (cur.row as i32 >> 3) as i16,
            col: (cur.col as i32 >> 3) as i16,
        });

        let mut ms_params: SUBPEL_MOTION_SEARCH_PARAMS = MaybeUninit::zeroed().assume_init();
        av1_make_default_subpel_ms_params(
            &raw mut ms_params,
            cpi,
            x,
            bsize,
            &raw const ref_mv,
            ptr::null(),
        );
        let reduce_hi = (&raw const (*cpi).sf.rt_sf.reduce_mv_pel_precision_highmotion).read();
        let reduce_lo = (&raw const (*cpi).sf.rt_sf.reduce_mv_pel_precision_lowcomplex).read();
        if reduce_hi != 0 || reduce_lo != 0 {
            ms_params.forced_stop = core_impl::subpel_select(
                (&raw const (*cpi).rc.avg_frame_low_motion).read(),
                reduce_hi,
                reduce_lo,
                (&raw const (*cpi).sf.mv_sf.subpel_force_stop).read(),
                (&raw const (*cm).width).read(),
                (&raw const (*cm).height).read(),
                (&raw const (*x).qindex).read(),
                (&raw const (*x).content_state_sb.source_sad_nonrd).read() as u32,
                (&raw const (*x).source_variance).read(),
                bsize,
                best_mv.as_fullmv,
                ref_mv,
                FULLPEL_MV { row: 0, col: 0 },
                false,
            );
        }
        let start_mv = get_mv_from_fullmv(&raw const best_mv.as_fullmv);
        c_assert!(
            av1_is_subpelmv_in_range(&raw const ms_params.mv_limits, start_mv) != 0,
            c"av1_is_subpelmv_in_range(&ms_params.mv_limits, start_mv)",
            c"upstream/aom/av1/encoder/nonrd_pickmode.c",
            357,
            c"search_new_mv"
        );
        let mut dis = 0i32;
        (&raw const (*cpi).mv_search_params.find_fractional_mv_step)
            .read()
            .expect("non-null function pointer")(
            xd,
            cm,
            &raw const ms_params,
            start_mv,
            ptr::null(),
            &raw mut best_mv.as_mv,
            &raw mut dis,
            (&raw mut (*x).pred_sse)
                .cast::<u32>()
                .add(ref_frame as usize),
            ptr::null_mut(),
        );
        (&raw mut (*this_ref_frm_newmv).as_int).write(best_mv.as_int);
        let final_mv = (&raw const (*this_ref_frm_newmv).as_mv).read();
        if final_mv.col == ref_mv.col && final_mv.row == ref_mv.row {
            return -1;
        }
        let mv_costs = (&raw const (*x).mv_costs).read();
        rate_mv.write(av1_mv_bit_cost(
            &raw const final_mv,
            &raw const ref_mv,
            (&raw const (*mv_costs).nmv_joint_cost).cast::<i32>(),
            (&raw const (*mv_costs).mv_cost_stack).read() as *const *mut i32,
            MV_COST_WEIGHT,
        ));
    } else if combined_motion_search(
        cpi,
        x,
        bsize,
        this_ref_frm_newmv,
        rate_mv,
        (&raw const (*best_rdc).rdcost).read(),
        0,
    ) == 0
    {
        return -1;
    }
    0
}

// SAFETY: `cpi`, `x`, `xd`, `early_term` must be valid pointers; `sse_tx` and `var_tx` must
// contain `num_blk` initialized elements.
#[allow(clippy::too_many_arguments)]
unsafe fn set_early_term_based_on_uv_plane(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    early_term: *mut i32,
    sse_tx: &[u32],
    var_tx: &[u32],
    sum: i32,
    var: u32,
    sse: u32,
) {
    let cm = &raw mut (*cpi).common;
    let dequant_y = (&raw const (*x).plane[AOM_PLANE_Y as usize].dequant_QTX).read();
    let dc_quant = dequant_y.read() as u32;
    let ac_quant = dequant_y.add(1).read() as u32;
    let bw = b_width_log2_lookup[bsize as usize] as i32;
    let bh = b_height_log2_lookup[bsize as usize] as i32;
    let inc_sad_thr = (&raw const (*cpi).sf.rt_sf.increase_source_sad_thresh).read();
    if !core_impl::check_luma_ac_dc_skip(
        dc_quant,
        ac_quant,
        bw,
        bh,
        (&raw const (*cpi).oxcf.speed).read(),
        (&raw const (*cm).width).read(),
        (&raw const (*cm).height).read(),
        (&raw const (*cpi).oxcf.tune_cfg.content).read() as u32,
        inc_sad_thr,
        (&raw const (*x).content_state_sb.source_sad_nonrd).read() as u32,
        sse_tx,
        var_tx,
        sum,
        var,
        sse,
    ) {
        return;
    }

    let mut skip_uv = [0i32; 2];
    let ppi = (&raw const (*cpi).ppi).read();
    let color_sens = (&raw const (*x).color_sensitivity).read();
    for plane in AOM_PLANE_U..=AOM_PLANE_V {
        let j = (plane - 1) as usize;
        skip_uv[j] = 1;
        if color_sens[j] != 0 {
            skip_uv[j] = 0;
            let puv = (&raw const (*x).plane)
                .cast::<macroblock_plane>()
                .add(plane as usize);
            let puvd = (&raw const (*xd).plane)
                .cast::<macroblockd_plane>()
                .add(plane as usize);
            let uv_bsize = get_plane_block_size(
                bsize,
                (&raw const (*puvd).subsampling_x).read(),
                (&raw const (*puvd).subsampling_y).read(),
            ) as BLOCK_SIZE;
            av1_enc_build_inter_predictor(cm, xd, mi_row, mi_col, ptr::null(), bsize, plane, plane);
            let mut sse_uv = 0u32;
            let var_uv = (&raw const (*ppi).fn_ptr[uv_bsize as usize].vf)
                .read()
                .expect("non-null function pointer")(
                (&raw const (*puv).src.buf).read(),
                (&raw const (*puv).src.stride).read(),
                (&raw const (*puvd).dst.buf).read(),
                (&raw const (*puvd).dst.stride).read(),
                &raw mut sse_uv,
            );
            let dequant_uv = (&raw const (*puv).dequant_QTX).read();
            if !core_impl::check_uv_plane_skip(
                inc_sad_thr,
                dequant_uv.read(),
                dequant_uv.add(1).read(),
                var_uv,
                sse_uv,
            ) {
                break;
            }
            skip_uv[j] = 1;
        }
    }
    if (skip_uv[0] & skip_uv[1]) != 0 {
        early_term.write(1);
    }
}

// SAFETY: `cpi`, `x`, `rd_stats`, and `early_term` must be valid pointers.
#[inline(always)]
unsafe fn calc_rate_dist_block_param(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    rd_stats: *mut RD_STATS,
    calculate_rd: i32,
    early_term: *const i32,
    bsize: BLOCK_SIZE,
    sse: u32,
) {
    if calculate_rd != 0 {
        if early_term.read() == 0 {
            let bw = block_size_wide[bsize as usize] as i32;
            let bh = block_size_high[bsize as usize] as i32;
            model_rd_with_curvfit(
                cpi,
                x,
                bsize,
                AOM_PLANE_Y,
                (&raw const (*rd_stats).sse).read(),
                bw * bh,
                &raw mut (*rd_stats).rate,
                &raw mut (*rd_stats).dist,
            );
        }
        if early_term.read() != 0 {
            (&raw mut (*rd_stats).rate).write(0);
            (&raw mut (*rd_stats).dist).write((sse << 4) as i64);
        }
    }
}

// SAFETY: `cpi`, `x`, `xd`, `rd_stats`, `early_term` must be valid pointers; `var_output`
// may be null; luma `src`/`dst` buffers must cover `bsize` pixels (`w >= 32, h >= 16`).
#[allow(clippy::too_many_arguments)]
unsafe fn model_skip_for_sb_y_large_64(
    cpi: *mut AV1_COMP,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    rd_stats: *mut RD_STATS,
    early_term: *mut i32,
    calculate_rd: i32,
    best_sse: i64,
    var_output: *mut u32,
    var_prune_threshold: u32,
) {
    let mi = (&raw const (*xd).mi).read().read();
    c_assert!(
        (&raw const (*mi).tx_size).read() as i32 == TX_16X16 as i32,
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

    let p = &raw const (*x).plane[AOM_PLANE_Y as usize];
    let pd = &raw const (*xd).plane[AOM_PLANE_Y as usize];
    let src = (&raw const (*p).src.buf).read();
    let src_stride = (&raw const (*p).src.stride).read();
    let dst = (&raw const (*pd).dst.buf).read();
    let dst_stride = (&raw const (*pd).dst.stride).read();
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

    let mut sse = 0u32;
    let mut sum = 0i32;
    let mut sse16x16 = [MaybeUninit::<u32>::uninit(); 64];
    let mut var16x16 = [MaybeUninit::<u32>::uninit(); 64];
    let fn_dual = aom_get_var_sse_sum_16x16_dual.expect("non-null function pointer");
    let mut k = 0usize;
    let mut row = 0i32;
    while row < h {
        let mut col = 0i32;
        while col < w {
            fn_dual(
                src.offset((src_stride * row + col) as isize),
                src_stride,
                dst.offset((dst_stride * row + col) as isize),
                dst_stride,
                sse16x16.as_mut_ptr().add(k).cast::<u32>(),
                &raw mut sse,
                &raw mut sum,
                var16x16.as_mut_ptr().add(k).cast::<u32>(),
            );
            k += 2;
            col += 32;
        }
        row += 16;
    }

    let var = sse.wrapping_sub(((sum as i64 * sum as i64) >> (bw + bh + 4)) as u32);
    if !var_output.is_null() {
        var_output.write(var);
        if var > var_prune_threshold {
            return;
        }
    }
    (&raw mut (*rd_stats).sse).write(sse as i64);
    early_term.write(0);
    let dequant_ac = (&raw const (*p).dequant_QTX).read().add(1).read();
    if core_impl::should_force_skip(
        (&raw const (*x).txfm_search_params.tx_mode_search_type).read(),
        (&raw const (*cpi).sf.rt_sf.tx_size_level_based_on_qstep).read(),
        dequant_ac,
        (&raw const (*xd).bd).read(),
        sse,
        (&raw const (*x).source_variance).read(),
        (&raw const (*x).color_sensitivity).read(),
    ) {
        early_term.write(1);
    }

    let mut test_skip = 1i32;
    let early_term_idx = (&raw const (*cpi).sf.rt_sf.sse_early_term_inter_search).read() as i32;
    if calculate_rd == 0
        && early_term_idx != 0
        && core_impl::early_term_inter_search_with_sse(
            early_term_idx,
            bsize,
            sse as i64,
            best_sse,
            (&raw const (*mi).mode).read(),
        ) != 0
    {
        test_skip = 0;
    }
    if early_term.read() != 0 {
        test_skip = 0;
    }
    if test_skip != 0 {
        let num_block = (1usize << (bw + bh - 2)) >> 2;
        let sse_slice = core::slice::from_raw_parts(sse16x16.as_ptr().cast::<u32>(), num_block);
        let var_slice = core::slice::from_raw_parts(var16x16.as_ptr().cast::<u32>(), num_block);
        set_early_term_based_on_uv_plane(
            cpi, x, bsize, xd, mi_row, mi_col, early_term, sse_slice, var_slice, sum, var, sse,
        );
    }
    calc_rate_dist_block_param(cpi, x, rd_stats, calculate_rd, early_term, bsize, sse);
}

// SAFETY: `cpi`, `x`, `xd`, `rd_stats`, `early_term` must be valid pointers; `var_output`
// may be null; luma `src`/`dst` buffers must cover `bsize` pixels (`w >= 32, h >= 8`).
#[allow(clippy::too_many_arguments)]
unsafe fn model_skip_for_sb_y_large(
    cpi: *mut AV1_COMP,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    rd_stats: *mut RD_STATS,
    early_term: *mut i32,
    calculate_rd: i32,
    best_sse: i64,
    var_output: *mut u32,
    var_prune_threshold: u32,
) {
    if (&raw const (*x).force_zeromv_skip_for_blk).read() != 0 {
        early_term.write(1);
        (&raw mut (*rd_stats).rate).write(0);
        (&raw mut (*rd_stats).dist).write(0);
        (&raw mut (*rd_stats).sse).write(0);
        return;
    }
    let tx_mode_search_type = (&raw const (*x).txfm_search_params.tx_mode_search_type).read();
    let mi = (&raw const (*xd).mi).read().read();
    if tx_mode_search_type as i32 != ONLY_4X4 as i32 && bsize as i32 > BLOCK_32X32 as i32 {
        (&raw mut (*mi).tx_size).write(TX_16X16 as TX_SIZE);
        model_skip_for_sb_y_large_64(
            cpi,
            bsize,
            mi_row,
            mi_col,
            x,
            xd,
            rd_stats,
            early_term,
            calculate_rd,
            best_sse,
            var_output,
            var_prune_threshold,
        );
        return;
    }

    let p = &raw const (*x).plane[AOM_PLANE_Y as usize];
    let pd = &raw const (*xd).plane[AOM_PLANE_Y as usize];
    let src = (&raw const (*p).src.buf).read();
    let src_stride = (&raw const (*p).src.stride).read();
    let dst = (&raw const (*pd).dst.buf).read();
    let dst_stride = (&raw const (*pd).dst.stride).read();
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

    let mut sse = 0u32;
    let mut sum = 0i32;
    let mut sse8x8 = [MaybeUninit::<u32>::uninit(); 256];
    let mut sum8x8 = [MaybeUninit::<i32>::uninit(); 256];
    let mut var8x8 = [MaybeUninit::<u32>::uninit(); 256];
    let fn_quad = aom_get_var_sse_sum_8x8_quad.expect("non-null function pointer");
    let mut k = 0usize;
    let mut row = 0i32;
    while row < h {
        let mut col = 0i32;
        while col < w {
            fn_quad(
                src.offset((src_stride * row + col) as isize),
                src_stride,
                dst.offset((dst_stride * row + col) as isize),
                dst_stride,
                sse8x8.as_mut_ptr().add(k).cast::<u32>(),
                sum8x8.as_mut_ptr().add(k).cast::<i32>(),
                &raw mut sse,
                &raw mut sum,
                var8x8.as_mut_ptr().add(k).cast::<u32>(),
            );
            k += 4;
            col += 32;
        }
        row += 8;
    }

    let var = sse.wrapping_sub(((sum as i64 * sum as i64) >> (bw + bh + 4)) as u32);
    if !var_output.is_null() {
        var_output.write(var);
        if var > var_prune_threshold {
            return;
        }
    }
    (&raw mut (*rd_stats).sse).write(sse as i64);
    let mut early_term_val = 0i32;
    let mut tx_size = core_impl::calculate_tx_size(
        tx_mode_search_type,
        (&raw const (*cpi).sf.rt_sf.tx_size_level_based_on_qstep).read(),
        (&raw const (*x).qindex).read(),
        (&raw const (*p).dequant_QTX).read().add(1).read(),
        (&raw const (*xd).bd).read(),
        bsize,
        var,
        sse,
        (&raw const (*x).source_variance).read(),
        (&raw const (*x).color_sensitivity).read(),
        (&raw const (*cpi).oxcf.q_cfg.aq_mode).read(),
        (*mi).segment_id() as i32,
        &mut early_term_val,
    );
    early_term.write(early_term_val);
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
    (&raw mut (*mi).tx_size).write(tx_size);

    let mut test_skip = 1i32;
    let early_term_idx = (&raw const (*cpi).sf.rt_sf.sse_early_term_inter_search).read() as i32;
    if calculate_rd == 0
        && early_term_idx != 0
        && core_impl::early_term_inter_search_with_sse(
            early_term_idx,
            bsize,
            sse as i64,
            best_sse,
            (&raw const (*mi).mode).read(),
        ) != 0
    {
        test_skip = 0;
    }
    if early_term.read() != 0 {
        test_skip = 0;
    }
    if test_skip != 0 {
        let num_blks_8x8 = 1usize << (bw + bh - 2);
        let sse8_slice = core::slice::from_raw_parts(sse8x8.as_ptr().cast::<u32>(), num_blks_8x8);
        let sum8_slice = core::slice::from_raw_parts(sum8x8.as_ptr().cast::<i32>(), num_blks_8x8);
        let var8_slice = core::slice::from_raw_parts(var8x8.as_ptr().cast::<u32>(), num_blks_8x8);
        if tx_size as i32 >= TX_16X16 as i32 {
            let num_blks_16x16 = num_blks_8x8 >> 2;
            let mut sse16x16 = [0u32; 64];
            let mut sum16x16 = [0i32; 64];
            let mut var16x16 = [0u32; 64];
            core_impl::calculate_variance(
                bw,
                bh,
                TX_8X8 as TX_SIZE,
                sse8_slice,
                sum8_slice,
                &mut var16x16[..num_blks_16x16],
                &mut sse16x16[..num_blks_16x16],
                &mut sum16x16[..num_blks_16x16],
            );
            set_early_term_based_on_uv_plane(
                cpi,
                x,
                bsize,
                xd,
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
                cpi, x, bsize, xd, mi_row, mi_col, early_term, sse8_slice, var8_slice, sum, var,
                sse,
            );
        }
    }
    calc_rate_dist_block_param(cpi, x, rd_stats, calculate_rd, early_term, bsize, sse);
}

// SAFETY: `cpi`, `x`, `xd`, `rd_stats` must be valid pointers; `var_out` and `early_term` may
// be null; luma `src`/`dst` buffers must cover `bsize` pixels.
#[allow(clippy::too_many_arguments)]
unsafe fn model_rd_for_sb_y(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    rd_stats: *mut RD_STATS,
    var_out: *mut u32,
    calculate_rd: i32,
    early_term: *mut i32,
) {
    if (&raw const (*x).force_zeromv_skip_for_blk).read() != 0 && !early_term.is_null() {
        early_term.write(1);
        (&raw mut (*rd_stats).rate).write(0);
        (&raw mut (*rd_stats).dist).write(0);
        (&raw mut (*rd_stats).sse).write(0);
    }
    let mi = (&raw const (*xd).mi).read().read();
    let ref_0 = (&raw const (*mi).ref_frame[0]).read() as i32;
    c_assert!(
        (bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/encoder/nonrd_pickmode.c",
        890,
        c"model_rd_for_sb_y"
    );
    let p = &raw const (*x).plane[AOM_PLANE_Y as usize];
    let pd = &raw const (*xd).plane[AOM_PLANE_Y as usize];
    let mut sse = 0u32;
    let mut rate = 0i32;
    let mut dist = 0i64;
    let ppi = (&raw const (*cpi).ppi).read();
    let var = (&raw const (*ppi).fn_ptr[bsize as usize].vf)
        .read()
        .expect("non-null function pointer")(
        (&raw const (*p).src.buf).read(),
        (&raw const (*p).src.stride).read(),
        (&raw const (*pd).dst.buf).read(),
        (&raw const (*pd).dst.stride).read(),
        &raw mut sse,
    );
    let mut force_skip = 0i32;
    let tx_size = core_impl::calculate_tx_size(
        (&raw const (*x).txfm_search_params.tx_mode_search_type).read(),
        (&raw const (*cpi).sf.rt_sf.tx_size_level_based_on_qstep).read(),
        (&raw const (*x).qindex).read(),
        (&raw const (*p).dequant_QTX).read().add(1).read(),
        (&raw const (*xd).bd).read(),
        bsize,
        var,
        sse,
        (&raw const (*x).source_variance).read(),
        (&raw const (*x).color_sensitivity).read(),
        (&raw const (*cpi).oxcf.q_cfg.aq_mode).read(),
        (*mi).segment_id() as i32,
        &mut force_skip,
    );
    (&raw mut (*mi).tx_size).write(tx_size);
    if !var_out.is_null() {
        var_out.write(var);
    }
    if calculate_rd != 0 && (force_skip == 0 || ref_0 == INTRA_FRAME as i32) {
        let bwide = block_size_wide[bsize as usize] as i32;
        let bhigh = block_size_high[bsize as usize] as i32;
        model_rd_with_curvfit(
            cpi,
            x,
            bsize,
            AOM_PLANE_Y,
            sse as i64,
            bwide * bhigh,
            &raw mut rate,
            &raw mut dist,
        );
    } else {
        rate = i32::MAX;
        dist = i32::MAX as i64;
    }
    (&raw mut (*rd_stats).sse).write(sse as i64);
    (&raw mut (*x).pred_sse[ref_0 as usize]).write(sse);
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
    (&raw mut (*rd_stats).skip_txfm).write(u8::from(rate == 0));
    (&raw mut (*rd_stats).rate).write(rate);
    (&raw mut (*rd_stats).dist).write(dist);
}

// SAFETY: `cpi`, `x`, `this_rdc`, `inter_pred_params_sr`, `tmp_buffer`, `this_mode_pred`,
// `this_early_term`, and `var` must be valid pointers for this block search.
#[allow(clippy::too_many_arguments)]
unsafe fn search_filter_ref(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    this_rdc: *mut RD_STATS,
    inter_pred_params_sr: *mut InterPredParams,
    mi_row: i32,
    mi_col: i32,
    tmp_buffer: *mut PRED_BUFFER,
    bsize: BLOCK_SIZE,
    reuse_inter_pred: i32,
    this_mode_pred: *mut *mut PRED_BUFFER,
    this_early_term: *mut i32,
    var: *mut u32,
    use_model_yrd_large: i32,
    best_sse: i64,
    is_single_pred: i32,
) {
    let cm = &raw mut (*cpi).common;
    let xd = &raw mut (*x).e_mbd;
    let pd = &raw mut (*xd).plane[AOM_PLANE_Y as usize];
    let mi = (&raw const (*xd).mi).read().read();
    let bw = block_size_wide[bsize as usize] as i32;
    let disable_dual_filter = (&raw const (*cpi).sf.interp_sf.disable_dual_filter).read();
    let dim_factor = if disable_dual_filter == 0 {
        FILTER_SEARCH_SIZE
    } else {
        1
    };
    let mut current_pred = this_mode_pred.read();
    let mut subpel_params: SubpelParams = MaybeUninit::zeroed().assume_init();
    if is_single_pred != 0 {
        (&raw mut (*inter_pred_params_sr).scale_factors)
            .write((&raw const (*xd).block_ref_scale_factors[0]).read());
        init_subpel_params(
            &raw const (*mi).mv[0].as_mv,
            inter_pred_params_sr,
            &raw mut subpel_params,
            (&raw const (*pd).pre[0].width).read(),
            (&raw const (*pd).pre[0].height).read(),
        );
    }

    let (best_filter_index, out_stats, best_tx_size, best_early_term, best_var) =
        core_impl::search_filter_ref_core(
            disable_dual_filter,
            (&raw const (*x).rdmult).read(),
            |f| {
                (&raw mut (*mi).interp_filters).write(int_interpfilters { as_filters: f });
                if is_single_pred != 0 {
                    av1_enc_build_inter_predictor_y_nonrd(
                        xd,
                        inter_pred_params_sr,
                        &raw const subpel_params,
                    );
                } else {
                    av1_enc_build_inter_predictor(
                        cm,
                        xd,
                        mi_row,
                        mi_col,
                        ptr::null(),
                        bsize,
                        AOM_PLANE_Y,
                        AOM_PLANE_Y,
                    );
                }
                let mut curr_var = u32::MAX;
                let mut stats: RD_STATS = MaybeUninit::zeroed().assume_init();
                if use_model_yrd_large != 0 {
                    model_skip_for_sb_y_large(
                        cpi,
                        bsize,
                        mi_row,
                        mi_col,
                        x,
                        xd,
                        &raw mut stats,
                        this_early_term,
                        1,
                        best_sse,
                        &raw mut curr_var,
                        u32::MAX,
                    );
                } else {
                    model_rd_for_sb_y(
                        cpi,
                        bsize,
                        x,
                        xd,
                        &raw mut stats,
                        &raw mut curr_var,
                        1,
                        ptr::null_mut(),
                    );
                }
                let seq_params = (&raw const (*cm).seq_params).read();
                stats.rate += av1_get_switchable_rate(
                    x,
                    xd,
                    (&raw const (*cm).features.interp_filter).read(),
                    (&raw const (*seq_params).enable_dual_filter).read() as i32,
                );
                (
                    stats,
                    (&raw const (*mi).tx_size).read(),
                    this_early_term.read(),
                    curr_var,
                )
            },
            || {
                if reuse_inter_pred != 0 {
                    let prev_best = this_mode_pred.read();
                    if prev_best != current_pred {
                        free_pred_buffer(prev_best);
                        this_mode_pred.write(current_pred);
                    }
                    current_pred = tmp_buffer.offset(get_pred_buffer(tmp_buffer, 3) as isize);
                    (&raw mut (*pd).dst.buf).write((&raw const (*current_pred).data).read());
                    (&raw mut (*pd).dst.stride).write(bw);
                }
            },
        );
    var.write(best_var);
    if reuse_inter_pred != 0 && this_mode_pred.read() != current_pred {
        free_pred_buffer(current_pred);
    }
    (&raw mut (*mi).interp_filters).write(int_interpfilters {
        as_filters: core_impl::FILTERS_REF_SET[best_filter_index as usize],
    });
    (&raw mut (*mi).tx_size).write(best_tx_size);
    (&raw mut (*this_rdc).rate).write(out_stats.rate);
    (&raw mut (*this_rdc).dist).write(out_stats.dist);
    (&raw mut (*this_rdc).sse).write(out_stats.sse);
    (&raw mut (*this_rdc).skip_txfm).write(out_stats.skip_txfm);
    this_early_term.write(best_early_term);
    if reuse_inter_pred != 0 {
        let best_pred = this_mode_pred.read();
        (&raw mut (*pd).dst.buf).write((&raw const (*best_pred).data).read());
        (&raw mut (*pd).dst.stride).write((&raw const (*best_pred).stride).read());
    } else if best_filter_index < dim_factor * FILTER_SEARCH_SIZE - 1 {
        if is_single_pred != 0 {
            av1_enc_build_inter_predictor_y_nonrd(
                xd,
                inter_pred_params_sr,
                &raw const subpel_params,
            );
        } else {
            av1_enc_build_inter_predictor(
                cm,
                xd,
                mi_row,
                mi_col,
                ptr::null(),
                bsize,
                AOM_PLANE_Y,
                AOM_PLANE_Y,
            );
        }
    }
}

// SAFETY: `cpi`, `x`, `this_rdc`, `this_early_term`, and `rate_mv` must be valid pointers.
#[allow(clippy::too_many_arguments)]
unsafe fn search_motion_mode(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    this_rdc: *mut RD_STATS,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    this_early_term: *mut i32,
    use_model_yrd_large: i32,
    rate_mv: *mut i32,
    best_sse: i64,
) {
    let cm = &raw mut (*cpi).common;
    let xd = &raw mut (*x).e_mbd;
    let mi = (&raw const (*xd).mi).read().read();
    let interp_filter = (&raw const (*cm).features.interp_filter).read();
    let warped_allowed = (&raw const (*cpi).sf.inter_sf.extra_prune_warped).read() == 0
        && has_second_ref(mi) == 0
        && (&raw const (*cm).features.switchable_motion_mode).read()
        && motion_mode_allowed(
            (&raw const (*xd).global_motion).read(),
            xd,
            mi,
            (&raw const (*cm).features.allow_warped_motion).read() as i32,
        ) as i32
            == WARPED_CAUSAL as i32;
    let total_samples = (&raw const (*mi).num_proj_ref).read() as i32;
    let mode_search_size = if warped_allowed && total_samples != 0 {
        2
    } else {
        1
    };
    let ref0 = (&raw const (*mi).ref_frame[0]).read() as usize;
    let warp_sample_info = (&raw mut (*x).warp_sample_info)
        .cast::<WARP_SAMPLE_INFO>()
        .add(ref0);
    let pts0 = (&raw mut (*warp_sample_info).pts).cast::<i32>();
    let pts_inref0 = (&raw mut (*warp_sample_info).pts_inref).cast::<i32>();

    let mut base_mbmi = MaybeUninit::<MB_MODE_INFO>::uninit();
    ptr::copy_nonoverlapping(mi, base_mbmi.as_mut_ptr(), 1);
    let mut best_mbmi = MaybeUninit::<MB_MODE_INFO>::zeroed();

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
    let rdmult = (&raw const (*x).rdmult).read();

    for mode_index in 0..mode_search_size {
        let motion_mode = motion_modes[mode_index as usize];
        ptr::copy_nonoverlapping(base_mbmi.as_ptr(), mi, 1);
        (&raw mut (*mi).motion_mode).write(motion_mode);
        let cost: Option<i64> = if motion_mode as i32 == SIMPLE_TRANSLATION as i32 {
            (&raw mut (*mi).interp_filters).write(av1_broadcast_interp_filter(EIGHTTAP_REGULAR));
            av1_enc_build_inter_predictor(
                cm,
                xd,
                mi_row,
                mi_col,
                ptr::null(),
                bsize,
                AOM_PLANE_Y,
                AOM_PLANE_Y,
            );
            if use_model_yrd_large != 0 {
                model_skip_for_sb_y_large(
                    cpi,
                    bsize,
                    mi_row,
                    mi_col,
                    x,
                    xd,
                    &raw mut pf_rd_stats[mode_index as usize],
                    this_early_term,
                    1,
                    best_sse,
                    ptr::null_mut(),
                    u32::MAX,
                );
            } else {
                model_rd_for_sb_y(
                    cpi,
                    bsize,
                    x,
                    xd,
                    &raw mut pf_rd_stats[mode_index as usize],
                    ptr::null_mut(),
                    1,
                    ptr::null_mut(),
                );
            }
            let seq_params = (&raw const (*cm).seq_params).read();
            pf_rd_stats[mode_index as usize].rate += av1_get_switchable_rate(
                x,
                xd,
                interp_filter,
                (&raw const (*seq_params).enable_dual_filter).read() as i32,
            );
            Some(core_impl::rdcost_calc(
                pf_rd_stats[mode_index as usize].rate,
                pf_rd_stats[mode_index as usize].dist,
                rdmult,
            ))
        } else if motion_mode as i32 == WARPED_CAUSAL as i32 {
            let mut pts = [0i32; 16];
            let mut pts_inref = [0i32; 16];
            (&raw mut (*mi).wm_params.wmtype).write(AFFINE as TransformationType);
            (&raw mut (*mi).interp_filters).write(av1_broadcast_interp_filter(
                av1_unswitchable_filter(interp_filter),
            ));
            let n_copy = (total_samples * 2) as usize;
            ptr::copy_nonoverlapping(pts0, pts.as_mut_ptr(), n_copy);
            ptr::copy_nonoverlapping(pts_inref0, pts_inref.as_mut_ptr(), n_copy);
            if (&raw const (*mi).num_proj_ref).read() > 1 {
                let selected = av1_selectSamples(
                    &raw mut (*mi).mv[0].as_mv,
                    pts.as_mut_ptr(),
                    pts_inref.as_mut_ptr(),
                    (&raw const (*mi).num_proj_ref).read() as i32,
                    bsize,
                );
                (&raw mut (*mi).num_proj_ref).write(selected);
            }
            let mv0_cur = (&raw const (*mi).mv[0].as_mv).read();
            if av1_find_projection(
                (&raw const (*mi).num_proj_ref).read() as i32,
                pts.as_mut_ptr(),
                pts_inref.as_mut_ptr(),
                bsize,
                mv0_cur.row as i32,
                mv0_cur.col as i32,
                &raw mut (*mi).wm_params,
                mi_row,
                mi_col,
            ) == 0
            {
                let mut skip_update = false;
                if (&raw const (*mi).mode).read() as i32 == NEWMV as i32 {
                    let mv0 = (&raw const (*mi).mv[0]).read();
                    let wm_params0 = (&raw const (*mi).wm_params).read();
                    let num_proj_ref0 = (&raw const (*mi).num_proj_ref).read();
                    let ref_mv = av1_get_ref_mv(x, 0);
                    let mut ms_params: SUBPEL_MOTION_SEARCH_PARAMS =
                        MaybeUninit::zeroed().assume_init();
                    av1_make_default_subpel_ms_params(
                        &raw mut ms_params,
                        cpi,
                        x,
                        bsize,
                        &raw const ref_mv.as_mv,
                        ptr::null(),
                    );
                    av1_refine_warped_mv(
                        xd,
                        cm,
                        &raw const ms_params,
                        bsize,
                        pts0,
                        pts_inref0,
                        total_samples,
                        (&raw const (*cpi).sf.mv_sf.warp_search_method).read(),
                        (&raw const (*cpi).sf.mv_sf.warp_search_iters).read(),
                    );
                    let refined_int = (&raw const (*mi).mv[0].as_int).read();
                    if refined_int == ref_mv.as_int {
                        skip_update = true;
                    } else if mv0.as_int != refined_int {
                        let mv_costs = (&raw const (*x).mv_costs).read();
                        let refined_mv = (&raw const (*mi).mv[0].as_mv).read();
                        rate_mv.write(av1_mv_bit_cost(
                            &raw const refined_mv,
                            &raw const ref_mv.as_mv,
                            (&raw const (*mv_costs).nmv_joint_cost).cast::<i32>(),
                            (&raw const (*mv_costs).mv_cost_stack).read() as *const *mut i32,
                            MV_COST_WEIGHT,
                        ));
                    } else {
                        (&raw mut (*mi).mv[0]).write(mv0);
                        (&raw mut (*mi).wm_params).write(wm_params0);
                        (&raw mut (*mi).num_proj_ref).write(num_proj_ref0);
                    }
                }
                if skip_update {
                    None
                } else {
                    av1_enc_build_inter_predictor(
                        cm,
                        xd,
                        mi_row,
                        mi_col,
                        ptr::null(),
                        bsize,
                        AOM_PLANE_Y,
                        av1_num_planes(cm) - 1,
                    );
                    if use_model_yrd_large != 0 {
                        model_skip_for_sb_y_large(
                            cpi,
                            bsize,
                            mi_row,
                            mi_col,
                            x,
                            xd,
                            &raw mut pf_rd_stats[mode_index as usize],
                            this_early_term,
                            1,
                            best_sse,
                            ptr::null_mut(),
                            u32::MAX,
                        );
                    } else {
                        model_rd_for_sb_y(
                            cpi,
                            bsize,
                            x,
                            xd,
                            &raw mut pf_rd_stats[mode_index as usize],
                            ptr::null_mut(),
                            1,
                            ptr::null_mut(),
                        );
                    }
                    let mm = (&raw const (*mi).motion_mode).read() as usize;
                    pf_rd_stats[mode_index as usize].rate +=
                        (&raw const (*x).mode_costs.motion_mode_cost[bsize as usize][mm]).read();
                    Some(core_impl::rdcost_calc(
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
                best_early_term = this_early_term.read();
                ptr::copy_nonoverlapping(mi, best_mbmi.as_mut_ptr(), 1);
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
    ptr::copy_nonoverlapping(best_mbmi.as_ptr(), mi, 1);
    (&raw mut (*this_rdc).rate).write(pf_rd_stats[best_mode_index as usize].rate);
    (&raw mut (*this_rdc).dist).write(pf_rd_stats[best_mode_index as usize].dist);
    (&raw mut (*this_rdc).sse).write(pf_rd_stats[best_mode_index as usize].sse);
    (&raw mut (*this_rdc).skip_txfm).write(u8::from(best_skip != 0 || best_early_term != 0));
    this_early_term.write(best_early_term);
    if best_mode_index < FILTER_SEARCH_SIZE - 1 {
        av1_enc_build_inter_predictor(
            cm,
            xd,
            mi_row,
            mi_col,
            ptr::null(),
            bsize,
            AOM_PLANE_Y,
            AOM_PLANE_Y,
        );
    }
}

// SAFETY: `cpi`, `x`, `this_rdc`, and `best_dv` must be valid pointers with initialized
// intraBC state (`dv_costs`, `cur_buf`, `intrabc_hash_info`).
unsafe fn av1_search_intrabc_nonrd(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    this_rdc: *mut RD_STATS,
    best_dv: *mut int_mv,
) {
    let cm = &raw mut (*cpi).common;
    let xd = &raw mut (*x).e_mbd;
    let mi = (&raw const (*xd).mi).read().read();
    let mi_row = (&raw const (*xd).mi_row).read();
    let mi_col = (&raw const (*xd).mi_col).read();
    let num_planes = av1_num_planes(cm);
    (&raw mut (*this_rdc).rdcost).write(i64::MAX);

    let mut ori_pre = [MaybeUninit::<buf_2d>::uninit(); 3];
    for i in 0..num_planes as usize {
        ori_pre[i].write((&raw const (*xd).plane[i].pre[0]).read());
    }
    let mut yv12_mb: [buf_2d; 3] = MaybeUninit::zeroed().assume_init();
    av1_setup_pred_block(
        xd,
        yv12_mb.as_mut_ptr(),
        (&raw const (*xd).cur_buf).read(),
        ptr::null(),
        ptr::null(),
        num_planes,
    );
    for (i, buf) in yv12_mb.iter().enumerate().take(num_planes as usize) {
        (&raw mut (*xd).plane[i].pre[0]).write(*buf);
    }

    let mbmi_ext = &raw mut (*x).mbmi_ext;
    let ref_frame = INTRA_FRAME as MV_REFERENCE_FRAME;
    av1_find_mv_refs(
        cm,
        xd,
        mi,
        ref_frame,
        (&raw mut (*mbmi_ext).ref_mv_count).cast::<u8>(),
        (&raw mut (*xd).ref_mv_stack).cast::<[CANDIDATE_MV; 8]>(),
        (&raw mut (*xd).weight).cast::<[u16; 8]>(),
        ptr::null_mut(),
        (&raw mut (*mbmi_ext).global_mvs).cast::<int_mv>(),
        (&raw mut (*mbmi_ext).mode_context).cast::<i16>(),
    );
    av1_copy_usable_ref_mv_stack_and_weight(xd, mbmi_ext, ref_frame);

    let mut nearestmv = int_mv { as_int: 0 };
    let mut nearmv = int_mv { as_int: 0 };
    av1_find_best_ref_mvs_from_stack(
        0,
        mbmi_ext,
        ref_frame,
        &raw mut nearestmv,
        &raw mut nearmv,
        0,
    );
    if nearestmv.as_int == INVALID_MV {
        nearestmv.as_int = 0;
    }
    if nearmv.as_int == INVALID_MV {
        nearmv.as_int = 0;
    }
    let mut dv_ref = if nearestmv.as_int == 0 {
        nearmv
    } else {
        nearestmv
    };
    let seq_params = (&raw const (*cm).seq_params).read();
    if dv_ref.as_int == 0 {
        av1_find_ref_dv(
            &raw mut dv_ref,
            &raw const (*xd).tile,
            (&raw const (*seq_params).mib_size).read(),
            mi_row,
        );
    }
    c_assert!(
        (dv_ref.as_mv.col as i32 & 7) == 0,
        c"(dv_ref.as_mv.col & 7) == 0",
        c"upstream/aom/av1/encoder/nonrd_pickmode.c",
        1629,
        c"av1_search_intrabc_nonrd"
    );
    c_assert!(
        (dv_ref.as_mv.row as i32 & 7) == 0,
        c"(dv_ref.as_mv.row & 7) == 0",
        c"upstream/aom/av1/encoder/nonrd_pickmode.c",
        1630,
        c"av1_search_intrabc_nonrd"
    );
    (&raw mut (*mbmi_ext).ref_mv_stack[INTRA_FRAME as usize][0].this_mv).write(dv_ref);

    let mut fullms_params: FULLPEL_MOTION_SEARCH_PARAMS = MaybeUninit::zeroed().assume_init();
    let search_method = av1_get_default_mv_search_method(x, &raw const (*cpi).sf.mv_sf, bsize);
    let src_search_sites = av1_get_search_site_config(cpi, x, search_method);
    let start_mv = get_fullmv_from_mv(&raw const dv_ref.as_mv);
    av1_make_default_fullpel_ms_params(
        &raw mut fullms_params,
        cpi,
        x,
        bsize,
        &raw mut dv_ref.as_mv,
        start_mv,
        src_search_sites,
        search_method,
        0,
    );
    let dv_costs = (&raw const (*x).dv_costs).read();
    av1_set_ms_to_intra_mode(&raw mut fullms_params, dv_costs);
    fullms_params.mv_limits.col_min =
        ((&raw const (*xd).tile.mi_col_start).read() - mi_col) * MI_SIZE;
    fullms_params.mv_limits.col_max = ((&raw const (*xd).tile.mi_col_end).read() - mi_col)
        * MI_SIZE
        - block_size_wide[bsize as usize] as i32;
    fullms_params.mv_limits.row_min =
        ((&raw const (*xd).tile.mi_row_start).read() - mi_row) * MI_SIZE;
    fullms_params.mv_limits.row_max = ((&raw const (*xd).tile.mi_row_end).read() - mi_row)
        * MI_SIZE
        - block_size_high[bsize as usize] as i32;

    let mut best_mv = int_mv { as_int: 0 };
    let mut bestsme = i32::MAX;
    if (&raw const (*cpi).sf.mv_sf.hash_max_8x8_intrabc_blocks).read() == 0
        || bsize as i32 <= BLOCK_8X8 as i32
    {
        bestsme = av1_intrabc_hash_search(
            cpi,
            xd,
            &raw const fullms_params,
            &raw mut (*x).intrabc_hash_info,
            &raw mut best_mv.as_fullmv,
        );
    }
    let mib_size_log2 = (&raw const (*seq_params).mib_size_log2).read();
    if bestsme == i32::MAX {
        let miss_mode = (&raw const (*cpi).sf.rt_sf.rt_intrabc_miss_mode).read();
        if miss_mode == 0 {
            let mut best_mv_stats: FULLPEL_MV_STATS = MaybeUninit::zeroed().assume_init();
            bestsme = av1_full_pixel_search(
                start_mv,
                &raw mut fullms_params,
                (&raw const (*cpi).mv_search_params.mv_step_param).read(),
                ptr::null_mut(),
                &raw mut best_mv.as_fullmv,
                &raw mut best_mv_stats,
                ptr::null_mut(),
            );
        } else if miss_mode == 1 || miss_mode == 2 {
            let (sme, mv_fp) = core_impl::intrabc_miss_probe_core(
                miss_mode,
                start_mv,
                fullms_params.mv_limits,
                |cand_mv| {
                    let dv = get_mv_from_fullmv(&raw const cand_mv);
                    if av1_is_dv_valid(dv, cm, xd, mi_row, mi_col, bsize, mib_size_log2) == 0 {
                        return None;
                    }
                    let src = fullms_params.ms_buffers.src;
                    let ref_0 = fullms_params.ms_buffers.ref_0;
                    let sad = (&raw const (*fullms_params.vfp).sdf)
                        .read()
                        .expect("non-null function pointer")(
                        (&raw const (*src).buf).read(),
                        (&raw const (*src).stride).read(),
                        get_buf_from_fullmv(ref_0, &raw const cand_mv),
                        (&raw const (*ref_0).stride).read(),
                    );
                    let rate = av1_mv_bit_cost(
                        &raw const dv,
                        &raw const dv_ref.as_mv,
                        (&raw const (*dv_costs).joint_mv).cast::<i32>(),
                        (&raw const (*dv_costs).dv_costs).cast::<*mut i32>(),
                        MV_COST_WEIGHT,
                    ) as u32;
                    Some(sad.wrapping_add(rate) as i32)
                },
            );
            bestsme = sme;
            if bestsme != i32::MAX {
                best_mv.as_fullmv = mv_fp;
            }
        } else {
            bestsme = i32::MAX;
        }
    }

    if bestsme != i32::MAX {
        let dv_1 = get_mv_from_fullmv(&raw const best_mv.as_fullmv);
        if av1_is_dv_valid(dv_1, cm, xd, mi_row, mi_col, bsize, mib_size_log2) != 0 {
            let ori_mi_use_intrabc = (*mi).use_intrabc();
            let ori_mi_mv0 = (&raw const (*mi).mv[0]).read();
            let ori_mi_mode = (&raw const (*mi).mode).read();
            let ori_ref0 = (&raw const (*mi).ref_frame[0]).read();
            (*mi).set_use_intrabc(1);
            (&raw mut (*mi).mv[0].as_mv).write(dv_1);
            (&raw mut (*mi).mode).write(DC_PRED as PREDICTION_MODE);
            (&raw mut (*mi).ref_frame[0]).write(INTRA_FRAME as MV_REFERENCE_FRAME);
            av1_enc_build_inter_predictor(cm, xd, mi_row, mi_col, ptr::null(), bsize, 0, 0);
            if num_planes > 1 {
                av1_enc_build_inter_predictor(cm, xd, mi_row, mi_col, ptr::null(), bsize, 1, 1);
                av1_enc_build_inter_predictor(cm, xd, mi_row, mi_col, ptr::null(), bsize, 2, 2);
            }
            let dv_rate = av1_mv_bit_cost(
                &raw const dv_1,
                &raw const dv_ref.as_mv,
                (&raw const (*dv_costs).joint_mv).cast::<i32>(),
                (&raw const (*dv_costs).dv_costs).cast::<*mut i32>(),
                MV_COST_WEIGHT,
            ) + (&raw const (*x).mode_costs.intrabc_cost[1]).read();
            (&raw mut (*this_rdc).rate).write(dv_rate);
            (&raw mut (*this_rdc).dist).write(0);
            let mut skippable = 0i32;
            let cur_tx = (&raw const (*mi).tx_size).read();
            av1_block_yrd(
                x,
                this_rdc,
                &raw mut skippable,
                bsize,
                (cur_tx as i32).min(TX_16X16 as i32) as TX_SIZE,
            );
            if num_planes > 1 {
                let mut rdc_uv = core_impl::invalid_rd_stats();
                av1_model_rd_for_sb_uv(cpi, bsize, x, xd, &raw mut rdc_uv, 1, 2);
                (&raw mut (*this_rdc).rate)
                    .write((&raw const (*this_rdc).rate).read() + rdc_uv.rate);
                (&raw mut (*this_rdc).dist)
                    .write((&raw const (*this_rdc).dist).read() + rdc_uv.dist);
            }
            let rd = core_impl::rdcost_calc(
                (&raw const (*this_rdc).rate).read(),
                (&raw const (*this_rdc).dist).read(),
                (&raw const (*x).rdmult).read(),
            );
            (&raw mut (*this_rdc).rdcost).write(rd);
            best_dv.write((&raw const (*mi).mv[0]).read());
            (*mi).set_use_intrabc(ori_mi_use_intrabc);
            (&raw mut (*mi).mv[0]).write(ori_mi_mv0);
            (&raw mut (*mi).mode).write(ori_mi_mode);
            (&raw mut (*mi).ref_frame[0]).write(ori_ref0);
        }
    }

    for (i, saved) in ori_pre.iter().enumerate().take(num_planes as usize) {
        (&raw mut (*xd).plane[i].pre[0]).write(saved.assume_init_read());
    }
}

// SAFETY: `cpi`, `x`, `rd_cost`, and `ctx` must be valid pointers with initialized encoder,
// macroblock, and pick-mode context state for the current block of size `bsize`.
pub unsafe extern "C-unwind" fn av1_nonrd_pick_intra_mode(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    rd_cost: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
) {
    let cm = &raw mut (*cpi).common;
    let xd = &raw mut (*x).e_mbd;
    let mi = (&raw const (*xd).mi).read().read();
    let mut args: estimate_block_intra_args = MaybeUninit::zeroed().assume_init();
    init_estimate_block_intra_args(&raw mut args, cpi, x);

    let mi_row = (&raw const (*xd).mi_row).read();
    let mi_col = (&raw const (*xd).mi_col).read();
    let source_variance = (&raw const (*x).source_variance).read();
    let tx_size = core_impl::select_intra_tx_size(
        bsize,
        (&raw const (*x).txfm_search_params.tx_mode_search_type).read(),
        (&raw const (*cm).quant_params.base_qindex).read(),
        source_variance,
        mi_row,
        mi_col,
    );
    (&raw mut (*mi).tx_size).write(tx_size);
    c_assert!(
        (&raw const (*xd).lossless[(*mi).segment_id() as usize]).read() == 0
            || tx_size as i32 == TX_4X4 as i32,
        c"IMPLIES(xd->lossless[mi->segment_id], mi->tx_size == TX_4X4)",
        c"upstream/aom/av1/encoder/nonrd_pickmode.c",
        1796,
        c"av1_nonrd_pick_intra_mode"
    );
    let tx_bsize = txsize_to_bsize[tx_size as usize];
    if (&raw const (*cpi).sf.rt_sf.prune_intra_mode_using_best_sad_so_far).read()
        && bsize == tx_bsize
    {
        args.prune_mode_based_on_sad = true;
    }

    let above_mi = (&raw const (*xd).above_mbmi).read();
    let left_mi = (&raw const (*xd).left_mbmi).read();
    let above_mode = av1_above_block_mode(above_mi);
    let left_mode = av1_left_block_mode(left_mi);
    let above_ctx = intra_mode_context[above_mode as usize] as usize;
    let left_ctx = intra_mode_context[left_mode as usize] as usize;
    let bmode_costs = (&raw const (*x).mode_costs.y_mode_costs[above_ctx][left_ctx]).read();
    let flat_blocks_screen = (&raw const (*cpi).oxcf.tune_cfg.content).read() as u32
        == AOM_CONTENT_SCREEN as u32
        && (&raw const (*cpi).oxcf.mode).read() as i32 == REALTIME as i32
        && source_variance == 0
        && bsize as i32 >= BLOCK_32X32 as i32;

    init_mbmi_nonrd(
        mi,
        DC_PRED as PREDICTION_MODE,
        INTRA_FRAME as MV_REFERENCE_FRAME,
        NONE_FRAME as MV_REFERENCE_FRAME,
        cm,
    );
    (&raw mut (*mi).mv[1].as_int).write(INVALID_MV);
    (&raw mut (*mi).mv[0].as_int).write(INVALID_MV);

    let skip_ctx = av1_get_skip_txfm_context(xd) as usize;
    let skip_txfm_cost = (&raw const (*x).mode_costs.skip_txfm_cost[skip_ctx]).read();
    let rdmult = (&raw const (*x).rdmult).read();
    let mut this_rdc = core_impl::invalid_rd_stats();
    let (mut best_rdc, mut best_mode) = core_impl::pick_intra_mode_loop_core(
        source_variance,
        mi_row,
        mi_col,
        bsize,
        (&raw const (*cpi).sf.rt_sf.prune_h_pred_using_best_mode_so_far).read(),
        (&raw const (*cpi).sf.rt_sf.enable_intra_mode_pruning_using_neighbors).read(),
        (&raw const (*xd).up_available).read(),
        (&raw const (*xd).left_available).read(),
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
            args.rdc = &raw mut this_rdc;
            (&raw mut (*mi).mode).write(this_mode);
            av1_foreach_transformed_block_in_plane(
                xd,
                bsize,
                AOM_PLANE_Y,
                Some(av1_estimate_block_intra),
                (&raw mut args).cast::<core::ffi::c_void>(),
            );
            (this_rdc, args.skippable)
        },
    );

    let (try_palette, palette_thresh) = core_impl::should_try_palette_intra(
        (&raw const (*cpi).oxcf.tool_cfg.enable_palette).read(),
        (&raw const (*cm).features.allow_screen_content_tools).read() as i32,
        (&raw const (*mi).bsize).read(),
        (&raw const (*cpi).sf.rt_sf.prune_palette_search_nonrd).read(),
        args.prune_mode_based_on_sad,
        args.best_sad,
        source_variance,
    );
    let mut palette_selected = false;
    if try_palette {
        (&raw mut (*x).color_palette_thresh).write(palette_thresh);
        av1_search_palette_mode_luma(cpi, x, bsize, 0, ctx, &raw mut this_rdc, best_rdc.rdcost);
        if this_rdc.rdcost < best_rdc.rdcost {
            palette_selected = true;
            best_mode = DC_PRED as PREDICTION_MODE;
            (&raw mut (*mi).mv[0].as_int).write(INVALID_MV);
            (&raw mut (*mi).mv[1].as_int).write(INVALID_MV);
            best_rdc.rate = this_rdc.rate;
            best_rdc.dist = this_rdc.dist;
            best_rdc.rdcost = this_rdc.rdcost;
            let xd_tx_map = (&raw const (*xd).tx_type_map).read();
            if xd_tx_map.read() as i32 != DCT_DCT as i32 {
                let ctx_tx_map = (&raw const (*ctx).tx_type_map).read();
                ptr::copy_nonoverlapping(
                    xd_tx_map,
                    ctx_tx_map,
                    (&raw const (*ctx).num_4x4_blk).read() as usize,
                );
            }
        } else {
            ptr::write_bytes(&raw mut (*mi).palette_mode_info, 0, 1);
        }
    }

    if core_impl::should_try_intrabc_intra(
        (&raw const (*cpi).sf.rt_sf.rt_use_intrabc).read(),
        av1_allow_intrabc(cm) != 0,
        bsize,
        (&raw const (*cpi).sf.rt_sf.rt_prune_intrabc_nonrd).read(),
        palette_selected,
    ) {
        let mut best_dv = int_mv { as_int: 0 };
        av1_search_intrabc_nonrd(cpi, x, bsize, &raw mut this_rdc, &raw mut best_dv);
        if this_rdc.rdcost < best_rdc.rdcost {
            best_rdc = this_rdc;
            best_mode = DC_PRED as PREDICTION_MODE;
            (*mi).set_use_intrabc(1);
            (&raw mut (*mi).mv[0]).write(best_dv);
            (&raw mut (*mi).uv_mode).write(UV_DC_PRED as UV_PREDICTION_MODE);
            (&raw mut (*mi).motion_mode).write(SIMPLE_TRANSLATION as MOTION_MODE);
            (&raw mut (*mi).interp_filters).write(av1_broadcast_interp_filter(BILINEAR));
            ptr::write_bytes(&raw mut (*mi).palette_mode_info, 0, 1);
            let cur_tx = (&raw const (*mi).tx_size).read();
            (&raw mut (*mi).inter_tx_size).write([cur_tx; 16]);
        } else {
            (*mi).set_use_intrabc(0);
        }
    }

    (&raw mut (*mi).mode).write(best_mode);
    (&raw mut (*mi).uv_mode).write(UV_DC_PRED as UV_PREDICTION_MODE);
    rd_cost.write(best_rdc);
    if is_lossless_requested(&raw const (*cpi).oxcf.rc_cfg) != 0 {
        (&raw mut (*x).txfm_search_info.skip_txfm).write(0);
    }
    store_coding_context_nonrd(x, ctx);
}

// SAFETY: `cpi`, `x`, `yv12_mb`, `this_mode`, `ref_frame`, `ref_frame2`, `frame_mv`,
// `use_ref_frame_mask`, and `last_comp_ref_frame` must be valid pointers.
#[allow(clippy::too_many_arguments)]
unsafe fn setup_compound_params_from_comp_idx(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    yv12_mb: *mut [buf_2d; 3],
    this_mode: PREDICTION_MODE,
    ref_frame: MV_REFERENCE_FRAME,
    ref_frame2: MV_REFERENCE_FRAME,
    frame_mv: *mut [int_mv; 8],
    use_ref_frame_mask: &[i32; 8],
    comp_index: i32,
    comp_use_zero_zeromv_only: bool,
    last_comp_ref_frame: &mut MV_REFERENCE_FRAME,
    bsize: BLOCK_SIZE,
) -> bool {
    let rf = if is_one_pass_rt_lag_params(cpi) != 0 {
        core_impl::COMP_REF_MODE_SET_FULL[comp_index as usize].ref_frame
    } else {
        core_impl::COMP_REF_MODE_SET[comp_index as usize].ref_frame
    };
    if !core_impl::allow_compound_candidate(
        this_mode,
        ref_frame2,
        (&raw const (*x).source_variance).read(),
        bsize,
        (&raw const (*x).color_sensitivity_sb_g).read(),
        (&raw const (*x).color_sensitivity_sb_alt).read(),
        comp_use_zero_zeromv_only,
        (&raw const (*cpi).sf.rt_sf.ref_frame_comp_nonrd).read(),
        (&raw const (*cpi).ref_frame_flags).read(),
    ) {
        return false;
    }

    let xd = &raw mut (*x).e_mbd;
    let mi = (&raw const (*xd).mi).read().read();
    let mut ref_mv_idx = 0i32;
    if *last_comp_ref_frame != rf[1] {
        let cm = &raw const (*cpi).common;
        let mbmi_ext = &raw mut (*x).mbmi_ext;
        if use_ref_frame_mask[rf[1] as usize] == 0 {
            let yv12 = get_ref_frame_yv12_buf(cm, rf[1]);
            let num_planes = av1_num_planes(cm);
            if !yv12.is_null() {
                let sf = get_ref_scale_factors_const(cm, rf[1]);
                av1_setup_pred_block(
                    xd,
                    yv12_mb.add(rf[1] as usize).cast::<buf_2d>(),
                    yv12,
                    sf,
                    sf,
                    num_planes,
                );
            }
        }
        let ref_frame_comp = av1_ref_frame_type(rf.as_ptr()) as MV_REFERENCE_FRAME;
        (&raw mut (*mbmi_ext).mode_context[ref_frame_comp as usize]).write(0);
        (&raw mut (*mbmi_ext).ref_mv_count[ref_frame_comp as usize]).write(u8::MAX);
        av1_find_mv_refs(
            cm,
            xd,
            mi,
            ref_frame_comp,
            (&raw mut (*mbmi_ext).ref_mv_count).cast::<u8>(),
            (&raw mut (*xd).ref_mv_stack).cast::<[CANDIDATE_MV; 8]>(),
            (&raw mut (*xd).weight).cast::<[u16; 8]>(),
            ptr::null_mut(),
            (&raw mut (*mbmi_ext).global_mvs).cast::<int_mv>(),
            (&raw mut (*mbmi_ext).mode_context).cast::<i16>(),
        );
        av1_copy_usable_ref_mv_stack_and_weight(xd, mbmi_ext, ref_frame_comp);
        ref_mv_idx = (*mi).ref_mv_idx() as i32 + 1;
        *last_comp_ref_frame = rf[1];
    }

    (&raw mut (*mi).ref_frame[0]).write(ref_frame);
    (&raw mut (*mi).ref_frame[1]).write(ref_frame2);
    (*mi).set_compound_idx(1);
    (*mi).set_comp_group_idx(0);
    (&raw mut (*mi).interinter_comp.type_0).write(COMPOUND_AVERAGE as COMPOUND_TYPE);
    let ref_frame_comp =
        av1_ref_frame_type((&raw const (*mi).ref_frame).cast::<MV_REFERENCE_FRAME>()) as usize;
    let dst_row = frame_mv.add(this_mode as usize).cast::<int_mv>();
    if this_mode as i32 == GLOBAL_GLOBALMV as i32 {
        (&raw mut (*dst_row.add(ref_frame as usize)).as_int).write(0);
        (&raw mut (*dst_row.add(ref_frame2 as usize)).as_int).write(0);
    } else if this_mode as i32 == NEAREST_NEARESTMV as i32 {
        let entry = (&raw const (*xd).ref_mv_stack[ref_frame_comp][0]).read();
        (&raw mut (*dst_row.add(ref_frame as usize)).as_int).write(entry.this_mv.as_int);
        (&raw mut (*dst_row.add(ref_frame2 as usize)).as_int).write(entry.comp_mv.as_int);
    } else if this_mode as i32 == NEAR_NEARMV as i32 {
        let entry = (&raw const (*xd).ref_mv_stack[ref_frame_comp][ref_mv_idx as usize]).read();
        (&raw mut (*dst_row.add(ref_frame as usize)).as_int).write(entry.this_mv.as_int);
        (&raw mut (*dst_row.add(ref_frame2 as usize)).as_int).write(entry.comp_mv.as_int);
    }

    if this_mode as i32 != GLOBAL_GLOBALMV as i32
        && (&raw const (*dst_row.add(ref_frame as usize)).as_int).read() == 0
        && (&raw const (*dst_row.add(ref_frame2 as usize)).as_int).read() == 0
    {
        return false;
    }
    true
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
    let cm = &raw mut (*cpi).common;
    let svc = &raw const (*cpi).svc;
    let xd = &raw mut (*x).e_mbd;
    let mi = (&raw const (*xd).mi).read().read();
    let seg = &raw const (*cm).seg;
    let pd = &raw mut (*xd).plane[AOM_PLANE_Y as usize];
    let mbmi_ext = &raw const (*x).mbmi_ext;
    let rt_sf = &raw const (*cpi).sf.rt_sf;
    let ppi = (&raw const (*cpi).ppi).read();
    let seq_params = (&raw const (*cm).seq_params).read();

    let segment_id = (*mi).segment_id();
    let is_rt_lag = is_one_pass_rt_lag_params(cpi) != 0;
    let num_inter_modes = if is_rt_lag {
        NUM_INTER_MODES_FULL
    } else {
        NUM_INTER_MODES
    };
    let mut check_globalmv = (&raw const (*rt_sf).check_globalmv_on_single_ref).read();
    let reuse_inter_pred = i32::from(
        (&raw const (*rt_sf).reuse_inter_pred_nonrd).read() != 0
            && (&raw const (*seq_params).bit_depth).read() as u32 == AOM_BITS_8 as u32,
    );

    let mut tmp_buffer = [PRED_BUFFER {
        data: ptr::null_mut(),
        stride: 0,
        in_use: 0,
    }; 4];
    let mut pred_buf = crate::platform::Aligned16([MaybeUninit::<u8>::uninit(); 49152]);
    let mut this_mode_pred: *mut PRED_BUFFER = ptr::null_mut();

    let mut best_pickmode: BEST_PICKMODE = MaybeUninit::zeroed().assume_init();
    init_best_pickmode(&raw mut best_pickmode);
    let mut best_rdc = core_impl::invalid_rd_stats();
    let mut this_rdc = core_impl::invalid_rd_stats();
    av1_invalid_rd_stats(rd_cost);

    let mut vars = [[u32::MAX; 8]; 4];
    let mut uv_dist = [[i64::MAX; 8]; 4];
    let mut yv12_mb: [[buf_2d; 3]; 8] = MaybeUninit::zeroed().assume_init();
    let mut frame_mv: [[int_mv; 8]; 25] = MaybeUninit::zeroed().assume_init();
    let mut frame_mv_best: [[int_mv; 8]; 25] = MaybeUninit::zeroed().assume_init();
    let mut single_inter_mode_costs = [[0i32; 8]; 4];
    let mut use_ref_frame_mask = [0i32; 8];
    let mut mode_checked = [[0u8; 8]; 25];
    let mut use_scaled_ref_frame = [false; 8];

    let bh = block_size_high[bsize as usize] as i32;
    let bw = block_size_wide[bsize as usize] as i32;
    let pixels_in_block = bh * bw;
    let mut orig_dst = (&raw const (*pd).dst).read();
    let mi_row = (&raw const (*xd).mi_row).read();
    let mi_col = (&raw const (*xd).mi_col).read();
    let width = (&raw const (*cm).width).read();
    let height = (&raw const (*cm).height).read();

    let mut sf_no_scale: scale_factors = MaybeUninit::zeroed().assume_init();
    av1_setup_scale_factors_for_frame(&raw mut sf_no_scale, width, height, width, height);

    if reuse_inter_pred != 0 {
        let base_ptr = pred_buf.0.as_mut_ptr().cast::<u8>();
        for (buf_idx, slot) in tmp_buffer.iter_mut().enumerate().take(3) {
            slot.data = base_ptr.add((pixels_in_block as usize) * buf_idx);
            slot.stride = bw;
            slot.in_use = 0;
        }
        tmp_buffer[3].data = orig_dst.buf;
        tmp_buffer[3].stride = orig_dst.stride;
        tmp_buffer[3].in_use = 0;
    }
    // Derive a single raw base pointer once so later `get_pred_buffer`/`offset` calls
    // never reborrow `tmp_buffer` while `this_mode_pred`/`best_pickmode.best_pred` are live.
    let tmp_buffer_ptr = tmp_buffer.as_mut_ptr();

    let sf_last = get_ref_scale_factors(cm, LAST_FRAME as MV_REFERENCE_FRAME);
    let sf_golden = get_ref_scale_factors(cm, GOLDEN_FRAME as MV_REFERENCE_FRAME);
    let gf_temporal_ref = i32::from(
        (&raw const (*sf_last).x_scale_fp).read() == (&raw const (*sf_golden).x_scale_fp).read()
            && (&raw const (*sf_last).y_scale_fp).read()
                == (&raw const (*sf_golden).y_scale_fp).read(),
    );

    let use_svc = (&raw const (*ppi).use_svc).read();
    let svc_spatial_layer_id = (&raw const (*svc).spatial_layer_id).read();
    let prev_phase = if svc_spatial_layer_id > 0 {
        (&raw const (*svc).downsample_filter_phase[(svc_spatial_layer_id - 1) as usize]).read()
    } else {
        0
    };
    let (svc_r, svc_c) = core_impl::compute_svc_mv(
        use_svc,
        svc_spatial_layer_id,
        (&raw const (*svc).has_lower_quality_layer).read(),
        prev_phase,
        width,
        height,
    );
    let svc_mv = int_mv {
        as_mv: MV {
            row: svc_r,
            col: svc_c,
        },
    };

    // --- set_params_nonrd_pick_inter_mode ---
    (&raw mut (*x).color_sensitivity).write((&raw const (*x).color_sensitivity_sb).read());
    let seg_ref_active =
        segfeature_active(seg, segment_id, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES) != 0;
    let seg_ref_frame = if seg_ref_active {
        Some(get_segdata(
            seg,
            segment_id as i32,
            SEG_LVL_REF_FRAME as SEG_LVL_FEATURES,
        ))
    } else {
        None
    };
    let ref_costs_single = {
        let intra_inter_ctx = av1_get_intra_inter_context(xd) as usize;
        let intra_inter_cost =
            (&raw const (*x).mode_costs.intra_inter_cost[intra_inter_ctx]).read();
        let add_comp = (&raw const (*cm).current_frame.reference_mode).read() as i32
            == REFERENCE_MODE_SELECT as i32
            && is_comp_ref_allowed(bsize) != 0;
        let comp_cost_1 = if add_comp {
            let ctx_c = av1_get_comp_reference_type_context(xd) as usize;
            (&raw const (*x).mode_costs.comp_ref_type_cost[ctx_c][1]).read()
        } else {
            0
        };
        let single_ref_0 = (&raw const (*x).mode_costs.single_ref_cost[0]).read();
        core_impl::estimate_single_ref_frame_costs(
            seg_ref_active,
            intra_inter_cost,
            comp_cost_1,
            add_comp,
            &single_ref_0,
            is_rt_lag,
        )
    };
    (&raw mut (*x).txfm_search_info.skip_txfm).write(0);
    for ref_idx in 0..REF_FRAMES as usize {
        (&raw mut (*x).warp_sample_info[ref_idx].num).write(-1);
    }
    (&raw mut (*mi).bsize).write(bsize);
    (&raw mut (*mi).ref_frame[0]).write(NONE_FRAME as MV_REFERENCE_FRAME);
    (&raw mut (*mi).ref_frame[1]).write(NONE_FRAME as MV_REFERENCE_FRAME);

    let ref_frame_flags = (&raw const (*cpi).ref_frame_flags).read();
    let force_zeromv_skip = (&raw const (*x).force_zeromv_skip_for_blk).read();
    let mut force_skip_low_temp_var = 0i32;
    if (ref_frame_flags & AOM_LAST_FLAG as i32) != 0 {
        find_predictors(
            cpi,
            x,
            LAST_FRAME as MV_REFERENCE_FRAME,
            frame_mv.as_mut_ptr(),
            yv12_mb.as_mut_ptr(),
            bsize,
            force_skip_low_temp_var,
            force_zeromv_skip,
            &raw mut use_scaled_ref_frame[LAST_FRAME as usize],
        );
    }
    let sb_size = (&raw const (*seq_params).sb_size).read();
    if !is_rt_lag {
        let buffslot_golden =
            (&raw const (*ppi).rtc_ref.ref_idx[(GOLDEN_FRAME - LAST_FRAME) as usize]).read();
        let svc_golden_matches = svc_spatial_layer_id > 0
            && (ref_frame_flags & AOM_GOLD_FLAG as i32) != 0
            && (&raw const (*ppi).rtc_ref.buffer_time_index[buffslot_golden as usize]).read()
                == (&raw const (*svc).current_superframe).read();
        let mask_input = core_impl::RefMaskInput {
            set_ref_frame_config: (&raw const (*ppi).rtc_ref.set_ref_frame_config).read(),
            use_nonrd_altref_frame: (&raw const (*rt_sf).use_nonrd_altref_frame).read(),
            ref_frame_flags,
            frames_since_golden: (&raw const (*cpi).rc.frames_since_golden).read(),
            gf_temporal_ref,
            short_circuit_low_temp_var: (&raw const (*rt_sf).short_circuit_low_temp_var).read(),
            nonrd_prune_ref_frame_search: (&raw const (*x).nonrd_prune_ref_frame_search).read(),
            force_zeromv_skip_for_blk: force_zeromv_skip,
            bsize,
            seg_ref_frame,
            content: (&raw const (*cpi).oxcf.tune_cfg.content).read() as u32,
            source_variance: (&raw const (*x).source_variance).read(),
            source_sad_nonrd: (&raw const (*x).content_state_sb.source_sad_nonrd).read() as u32,
            color_sensitivity_sb_g: (&raw const (*x).color_sensitivity_sb_g).read(),
            color_sensitivity_sb_alt: (&raw const (*x).color_sensitivity_sb_alt).read(),
            pred_mv_sad_last: (&raw const (*x).pred_mv_sad[LAST_FRAME as usize]).read(),
            width,
            height,
            svc_spatial_layer_id,
            svc_golden_matches_superframe: svc_golden_matches,
        };
        let is_small_sb = sb_size as i32 == BLOCK_64X64 as i32;
        core_impl::compute_ref_frame_use_mask(
            &mask_input,
            &mut use_ref_frame_mask,
            &mut force_skip_low_temp_var,
            || {
                let var_low = (&raw mut (*x).part_search_info.variance_low).cast::<u8>();
                if is_small_sb {
                    av1_get_force_skip_low_temp_var_small_sb(var_low, mi_row, mi_col, bsize)
                } else {
                    av1_get_force_skip_low_temp_var(var_low, mi_row, mi_col, bsize)
                }
            },
        );
    } else {
        for rf in LAST_FRAME as usize..=ALTREF_FRAME as usize {
            use_ref_frame_mask[rf] = ref_frame_flags & (1 << (rf as i32 - 1));
        }
    }

    let color_sens_init = (&raw const (*x).color_sensitivity).read();
    let skip_pred_mv = i32::from(
        force_zeromv_skip != 0
            || ((&raw const (*x).nonrd_prune_ref_frame_search).read() > 2
                && color_sens_init[0] != 2
                && color_sens_init[1] != 2),
    );
    for rf in (LAST_FRAME as usize + 1)..=ALTREF_FRAME as usize {
        if use_ref_frame_mask[rf] != 0 {
            find_predictors(
                cpi,
                x,
                rf as MV_REFERENCE_FRAME,
                frame_mv.as_mut_ptr(),
                yv12_mb.as_mut_ptr(),
                bsize,
                force_skip_low_temp_var,
                skip_pred_mv,
                &raw mut use_scaled_ref_frame[rf],
            );
        }
    }

    let mut comp_use_zero_zeromv_only = false;
    let mut tot_num_comp_modes = if is_rt_lag {
        NUM_COMP_INTER_MODES_RT_FULL
    } else {
        NUM_COMP_INTER_MODES_RT
    };
    if (&raw const (*rt_sf).use_comp_ref_nonrd).read() != 0 && is_comp_ref_allowed(bsize) != 0 {
        if bsize as i32 > BLOCK_16X16 as i32 {
            comp_use_zero_zeromv_only =
                (&raw const (*rt_sf).check_only_zero_zeromv_on_large_blocks).read();
        } else {
            tot_num_comp_modes = 0;
        }
    } else {
        tot_num_comp_modes = 0;
    }
    if seg_ref_active {
        tot_num_comp_modes = 0;
    }

    let thresh_sad_pred = core_impl::compute_thresh_sad_pred(
        (&raw const (*x).pred_mv_sad[LAST_FRAME as usize]).read(),
        (&raw const (*rt_sf).nonrd_prune_ref_frame_search).read(),
    );
    let use_model_yrd_large = get_model_rd_flag(cpi, xd, bsize);
    let cb_pred_filter_search =
        if (&raw const (*x).content_state_sb.source_sad_nonrd).read() as u32 > kVeryLowSad as u32 {
            (&raw const (*cpi).sf.interp_sf.cb_pred_filter_search).read()
        } else {
            0
        };
    let (filter_search_enabled_blk, filt_select) = {
        let left_mbmi = (&raw const (*xd).left_mbmi).read();
        let above_mbmi = (&raw const (*xd).above_mbmi).read();
        let both_inter = !left_mbmi.is_null()
            && !above_mbmi.is_null()
            && is_inter_block(left_mbmi) != 0
            && is_inter_block(above_mbmi) != 0;
        let (l_int, a_int, l_xf) = if both_inter {
            (
                (&raw const (*left_mbmi).interp_filters.as_int).read(),
                (&raw const (*above_mbmi).interp_filters.as_int).read(),
                (&raw const (*left_mbmi).interp_filters.as_filters.x_filter).read(),
            )
        } else {
            (0, 0, 0)
        };
        core_impl::is_filter_search_enabled_blk(
            (&raw const (*rt_sf).use_nonrd_filter_search).read(),
            cb_pred_filter_search,
            both_inter,
            l_int,
            a_int,
            l_xf,
            mi_row,
            mi_col,
            bsize,
            (&raw const (*cm).current_frame.frame_number).read(),
            segment_id as i32,
        )
    };

    init_mbmi_nonrd(
        mi,
        DC_PRED as PREDICTION_MODE,
        NONE_FRAME as MV_REFERENCE_FRAME,
        NONE_FRAME as MV_REFERENCE_FRAME,
        cm,
    );
    let tx_mode_search_type = (&raw const (*x).txfm_search_params.tx_mode_search_type).read();
    let init_tx = (max_txsize_lookup[bsize as usize] as i32)
        .min(tx_mode_to_biggest_tx_size[tx_mode_search_type as usize] as i32)
        .min(TX_16X16 as i32) as TX_SIZE;
    (&raw mut (*mi).tx_size).write(init_tx);

    let inter_compound_mode_cost = (&raw const (*x).mode_costs.inter_compound_mode_cost).read();
    let newmv_mode_cost = (&raw const (*x).mode_costs.newmv_mode_cost).read();
    let zeromv_mode_cost = (&raw const (*x).mode_costs.zeromv_mode_cost).read();
    let refmv_mode_cost = (&raw const (*x).mode_costs.refmv_mode_cost).read();
    let drl_mode_cost0 = (&raw const (*x).mode_costs.drl_mode_cost0).read();
    let mode_set_slice: &[REF_MODE] = if is_rt_lag {
        &core_impl::REF_MODE_SET_FULL
    } else {
        &core_impl::REF_MODE_SET
    };
    core_impl::fill_single_inter_mode_costs(
        &mut single_inter_mode_costs,
        mode_set_slice,
        &inter_compound_mode_cost,
        &newmv_mode_cost,
        &zeromv_mode_cost,
        &refmv_mode_cost,
        |rf0| {
            let rf = [rf0, NONE_FRAME as MV_REFERENCE_FRAME];
            av1_mode_context_analyzer(
                (&raw const (*mbmi_ext).mode_context).cast::<i16>(),
                rf.as_ptr(),
            )
        },
    );

    let mut last_comp_ref_frame = NONE_FRAME as MV_REFERENCE_FRAME;
    let mut inter_pred_params_sr: InterPredParams = MaybeUninit::zeroed().assume_init();
    init_inter_block_params(
        &raw mut inter_pred_params_sr,
        (&raw const (*pd).width).read() as i32,
        (&raw const (*pd).height).read() as i32,
        mi_row * MI_SIZE,
        mi_col * MI_SIZE,
        (&raw const (*pd).subsampling_x).read(),
        (&raw const (*pd).subsampling_y).read(),
        (&raw const (*xd).bd).read(),
        is_cur_buf_hbd(xd),
        0,
    );
    inter_pred_params_sr.conv_params =
        get_conv_params(0, AOM_PLANE_Y, (&raw const (*xd).bd).read());

    let seg_skip_active = segfeature_active(seg, segment_id, SEG_LVL_SKIP as SEG_LVL_FEATURES) != 0;
    let source_sad_nonrd = (&raw const (*x).content_state_sb.source_sad_nonrd).read() as u32;
    let source_variance = (&raw const (*x).source_variance).read();
    let content = (&raw const (*cpi).oxcf.tune_cfg.content).read() as u32;
    (&raw mut (*x).block_is_zero_sad).write(i32::from(
        source_sad_nonrd == kZeroSad as u32 || seg_skip_active,
    ));
    if content == AOM_CONTENT_SCREEN as u32
        && force_zeromv_skip == 0
        && source_sad_nonrd != kZeroSad as u32
        && source_variance == 0
        && (bsize as i32) < sb_size as i32
        && use_ref_frame_mask[LAST_FRAME as usize] != 0
        && yv12_mb[LAST_FRAME as usize][0].width == width
        && yv12_mb[LAST_FRAME as usize][0].height == height
    {
        let p0 = &raw const (*x).plane[0];
        let y_sad = (&raw const (*ppi).fn_ptr[bsize as usize].sdf)
            .read()
            .expect("non-null function pointer")(
            (&raw const (*p0).src.buf).read(),
            (&raw const (*p0).src.stride).read(),
            yv12_mb[LAST_FRAME as usize][0].buf,
            yv12_mb[LAST_FRAME as usize][0].stride,
        ) as i32;
        if y_sad == 0 {
            (&raw mut (*x).block_is_zero_sad).write(1);
        }
    }

    let mut sb_me_has_been_tested = 0i32;
    let sb_me_block =
        core_impl::compute_sb_me_block((&raw const (*x).sb_me_partition).read(), sb_size, bsize);
    (&raw mut (*x).sb_me_block).write(sb_me_block);
    (&raw mut (*x).min_dist_inter_uv).write(i64::MAX);

    let mut best_early_term = 0i32;
    let mut sse_zeromv_norm = u32::MAX;
    let mut force_mv_inter_layer = 0i32;
    let rd_threshes_blk =
        (&raw const (*cpi).rd.threshes[segment_id as usize][bsize as usize]).read();
    let thresh_freq_fact_blk = (&raw const (*x).thresh_freq_fact[bsize as usize]).read();
    let filter_ref = (&raw const (*cm).features.interp_filter).read();
    let rdmult = (&raw const (*x).rdmult).read();
    let allow_warped = (&raw const (*cpi).oxcf.motion_mode_cfg.allow_warped_motion).read();
    let is_cbr = (&raw const (*cpi).oxcf.rc_cfg.mode).read() as u32 == AOM_CBR as u32;

    for idx in 0..(num_inter_modes + tot_num_comp_modes) {
        if (&raw const (*rt_sf).skip_compound_based_on_var).read()
            && idx == num_inter_modes
            && core_impl::skip_comp_based_on_var(&vars, bsize)
        {
            break;
        }
        let mut is_single_pred = true;
        let this_mode: PREDICTION_MODE;
        let ref_frame: MV_REFERENCE_FRAME;
        let ref_frame2: MV_REFERENCE_FRAME;

        if idx == 0 && force_zeromv_skip == 0 {
            if content == AOM_CONTENT_SCREEN as u32
                && use_ref_frame_mask[GOLDEN_FRAME as usize] != 0
            {
                let g_sens = (&raw const (*x).color_sensitivity_sb_g).read();
                let mut cur_cs = (&raw const (*x).color_sensitivity).read();
                if g_sens[0] == 1 {
                    cur_cs[0] = 1;
                }
                if g_sens[1] == 1 {
                    cur_cs[1] = 1;
                }
                (&raw mut (*x).color_sensitivity).write(cur_cs);
            }
            let pred_mv0_last = (&raw const (*x).pred_mv0_sad[LAST_FRAME as usize]).read();
            if use_ref_frame_mask[LAST_FRAME as usize] != 0 && pred_mv0_last != i32::MAX {
                let y_sad = core_impl::select_y_sad_for_color_sensitivity(
                    pred_mv0_last,
                    (&raw const (*x).pred_mv1_sad[LAST_FRAME as usize]).read(),
                    read_safe_mv(&raw const frame_mv[NEARMV as usize][LAST_FRAME as usize]),
                    read_safe_mv(&raw const frame_mv[NEARESTMV as usize][LAST_FRAME as usize]),
                );
                let noise_level = if (&raw const (*cpi).noise_estimate.enabled).read() != 0 {
                    av1_noise_estimate_extract_level(&raw mut (*cpi).noise_estimate)
                } else {
                    kLow
                };
                let mut cs = (&raw const (*x).color_sensitivity).read();
                let num_planes = av1_num_planes(cm);
                core_impl::compute_color_sensitivity_core(
                    bsize,
                    sb_size,
                    (&raw const (*seq_params).subsampling_x).read(),
                    (&raw const (*seq_params).subsampling_y).read(),
                    source_sad_nonrd as i32,
                    width,
                    height,
                    content,
                    (&raw const (*cpi).rc.high_source_sad).read(),
                    (&raw const (*cpi).rc.percent_blocks_with_motion).read(),
                    (&raw const (*cpi).rc.frame_source_sad).read(),
                    noise_level,
                    (&raw const (*x).force_color_check_block_level).read(),
                    source_variance,
                    y_sad,
                    source_variance,
                    num_planes,
                    &mut cs,
                    |plane, bs| {
                        let pl = (&raw const (*x).plane)
                            .cast::<macroblock_plane>()
                            .add(plane as usize);
                        let mb_ref = yv12_mb[LAST_FRAME as usize][plane as usize];
                        (&raw const (*ppi).fn_ptr[bs as usize].sdf)
                            .read()
                            .expect("non-null function pointer")(
                            (&raw const (*pl).src.buf).read(),
                            (&raw const (*pl).src.stride).read(),
                            mb_ref.buf,
                            mb_ref.stride,
                        ) as i32
                    },
                );
                (&raw mut (*x).color_sensitivity).write(cs);
            }
        }

        // --- skip_inter_mode_nonrd ---
        if idx >= num_inter_modes {
            let comp_index = idx - num_inter_modes;
            let comp_entry = if is_rt_lag {
                core_impl::COMP_REF_MODE_SET_FULL[comp_index as usize]
            } else {
                core_impl::COMP_REF_MODE_SET[comp_index as usize]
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
                cpi,
                x,
                yv12_mb.as_mut_ptr(),
                this_mode,
                ref_frame,
                ref_frame2,
                frame_mv.as_mut_ptr(),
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

        let skip_ctx_in = core_impl::SkipInterModeCtx {
            is_one_pass_rt_lag: is_rt_lag,
            is_src_frame_alt_ref: (&raw const (*cpi).rc.is_src_frame_alt_ref).read(),
            skip_newmv_mode_sad_screen: (&raw const (*rt_sf).skip_newmv_mode_sad_screen).read(),
            high_source_sad: (&raw const (*cpi).rc.high_source_sad).read(),
            source_sad_nonrd,
            bsize,
            sb_me_block,
            sb_me_mv_as_int: (&raw const (*x).sb_me_mv.as_int).read(),
            seg_skip_active,
            seg_ref_frame,
            use_svc,
            svc_spatial_layer_id,
            svc_skip_mvsearch_last: (&raw const (*svc).skip_mvsearch_last).read(),
            svc_skip_mvsearch_gf: (&raw const (*svc).skip_mvsearch_gf).read(),
            svc_skip_mvsearch_altref: (&raw const (*svc).skip_mvsearch_altref).read(),
            svc_mv_as_int: svc_mv.as_int,
            ref_frame_flags,
            force_zeromv_skip_for_blk: force_zeromv_skip,
            check_globalmv,
            prune_compoundmode_with_singlemode_var: (&raw const (*rt_sf)
                .prune_compoundmode_with_singlemode_var)
                .read(),
            content,
            source_metrics_sb_nonrd: (&raw const (*rt_sf).source_metrics_sb_nonrd).read(),
            block_is_zero_sad: (&raw const (*x).block_is_zero_sad).read(),
            color_sensitivity_sb: (&raw const (*x).color_sensitivity_sb).read(),
            color_sensitivity: (&raw const (*x).color_sensitivity).read(),
            source_variance,
            skip_newmv_flat_blocks_screen: (&raw const (*rt_sf).skip_newmv_flat_blocks_screen)
                .read(),
            nonrd_prune_ref_frame_search_x: (&raw const (*x).nonrd_prune_ref_frame_search).read(),
            nonrd_prune_ref_frame_search_sf: (&raw const (*rt_sf).nonrd_prune_ref_frame_search)
                .read(),
            sse_zeromv_norm,
            nonrd_aggressive_skip: (&raw const (*rt_sf).nonrd_aggressive_skip).read(),
            increase_source_sad_thresh: (&raw const (*rt_sf).increase_source_sad_thresh).read(),
            force_skip_low_temp_var,
            thresh_sad_pred,
            pred_mv_sad_ref: (&raw const (*x).pred_mv_sad[ref_frame as usize]).read(),
            pred_mv0_sad_ref: (&raw const (*x).pred_mv0_sad[ref_frame as usize]).read(),
            pred_mv1_sad_ref: (&raw const (*x).pred_mv1_sad[ref_frame as usize]).read(),
            frames_since_golden: (&raw const (*cpi).rc.frames_since_golden).read(),
            best_rdcost: best_rdc.rdcost,
            best_mode_skip_txfm: best_pickmode.best_mode_skip_txfm,
        };
        let mut write_svc_mv = false;
        let decision = core_impl::check_skip_inter_mode_before_mi(
            &skip_ctx_in,
            this_mode,
            ref_frame,
            is_single_pred,
            &use_ref_frame_mask,
            &mode_checked,
            frame_mv[this_mode as usize][ref_frame as usize].as_int,
            frame_mv[NEARESTMV as usize][LAST_FRAME as usize].as_int,
            frame_mv[NEARMV as usize][LAST_FRAME as usize].as_int,
            &mut force_mv_inter_layer,
            &mut write_svc_mv,
        );
        if write_svc_mv {
            frame_mv[this_mode as usize][ref_frame as usize] = svc_mv;
        }
        match decision {
            core_impl::SkipDecision::Skip => continue,
            core_impl::SkipDecision::KeepEarly => {}
            core_impl::SkipDecision::KeepAfterMiUpdate => {
                (&raw mut (*mi).mode).write(this_mode);
                (&raw mut (*mi).ref_frame[0]).write(ref_frame);
                (&raw mut (*mi).ref_frame[1]).write(ref_frame2);
                let (s0_eq, s1_eq) = if !is_single_pred {
                    let sm0 = compound_ref0_mode(this_mode) as usize;
                    let sm1 = compound_ref1_mode(this_mode) as usize;
                    (
                        frame_mv[sm0][ref_frame as usize].as_int
                            == frame_mv[this_mode as usize][ref_frame as usize].as_int,
                        frame_mv[sm1][ref_frame2 as usize].as_int
                            == frame_mv[this_mode as usize][ref_frame2 as usize].as_int,
                    )
                } else {
                    (false, false)
                };
                if core_impl::check_skip_inter_mode_after_mi(
                    &skip_ctx_in,
                    this_mode,
                    ref_frame,
                    ref_frame2,
                    is_single_pred,
                    frame_mv[this_mode as usize][ref_frame as usize].as_int,
                    s0_eq,
                    s1_eq,
                    &mode_checked,
                    &vars,
                    &uv_dist,
                    &rd_threshes_blk,
                    &thresh_freq_fact_blk,
                ) {
                    continue;
                }
            }
        }

        for plane in 0..MAX_MB_PLANE as usize {
            (&raw mut (*xd).plane[plane].pre[0]).write(yv12_mb[ref_frame as usize][plane]);
            if !is_single_pred {
                (&raw mut (*xd).plane[plane].pre[1]).write(yv12_mb[ref_frame2 as usize][plane]);
            }
        }
        (&raw mut (*mi).ref_frame[0]).write(ref_frame);
        (&raw mut (*mi).ref_frame[1]).write(ref_frame2);
        set_ref_ptrs(cm, xd, ref_frame, ref_frame2);
        if use_scaled_ref_frame[ref_frame as usize] {
            (&raw mut (*xd).block_ref_scale_factors[0]).write(&raw const sf_no_scale);
        }
        if !is_single_pred && use_scaled_ref_frame[ref_frame2 as usize] {
            (&raw mut (*xd).block_ref_scale_factors[1]).write(&raw const sf_no_scale);
        }

        // --- handle_inter_mode_nonrd ---
        let mut inter_pred_params_cur = inter_pred_params_sr;
        let mut var = u32::MAX;
        let mut this_early_term = 0i32;
        let mut rate_mv = 0i32;
        let mut is_skippable = 0i32;
        let mut nonskip_rdc = core_impl::invalid_rd_stats();

        if sb_me_block != 0
            && this_mode as i32 == NEWMV as i32
            && ref_frame as i32 == LAST_FRAME as i32
        {
            frame_mv[NEWMV as usize][LAST_FRAME as usize].as_int =
                (&raw const (*x).sb_me_mv.as_int).read();
        } else if this_mode as i32 == NEWMV as i32 && force_mv_inter_layer == 0 {
            if search_new_mv(
                cpi,
                x,
                frame_mv.as_mut_ptr(),
                ref_frame,
                gf_temporal_ref,
                bsize,
                mi_row,
                mi_col,
                &raw mut rate_mv,
                &raw const best_rdc,
            ) != 0
            {
                continue;
            }
        }

        let this_mv_int = frame_mv[this_mode as usize][ref_frame as usize].as_int;
        if is_single_pred {
            let mut duplicate = false;
            let mut m = NEARESTMV as PREDICTION_MODE;
            while m as i32 <= NEWMV as i32 {
                if m != this_mode
                    && mode_checked[m as usize][ref_frame as usize] != 0
                    && this_mv_int == frame_mv[m as usize][ref_frame as usize].as_int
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

        if core_impl::should_skip_newmv_screen_zero(
            this_mode,
            content,
            svc_spatial_layer_id,
            (&raw const (*rt_sf).source_metrics_sb_nonrd).read(),
            this_mv_int,
            ref_frame,
            (&raw const (*x).block_is_zero_sad).read(),
            (&raw const (*x).color_sensitivity_sb).read(),
            (&raw const (*cpi).rc.high_source_sad).read(),
            source_variance,
        ) {
            continue;
        }

        (&raw mut (*mi).mode).write(this_mode);
        (&raw mut (*mi).mv[0].as_int).write(this_mv_int);
        (&raw mut (*mi).mv[1].as_int).write(if is_single_pred {
            0
        } else {
            frame_mv[this_mode as usize][ref_frame2 as usize].as_int
        });

        if reuse_inter_pred != 0 {
            if this_mode_pred.is_null() {
                this_mode_pred = tmp_buffer_ptr.add(3);
            } else {
                this_mode_pred = tmp_buffer_ptr.offset(get_pred_buffer(tmp_buffer_ptr, 3) as isize);
                (&raw mut (*pd).dst.buf).write((&raw const (*this_mode_pred).data).read());
                (&raw mut (*pd).dst.stride).write(bw);
            }
        }

        (&raw mut (*mi).motion_mode).write(SIMPLE_TRANSLATION as MOTION_MODE);
        if allow_warped {
            (&raw mut (*mi).num_proj_ref).write(1);
            let wsi = (&raw mut (*x).warp_sample_info)
                .cast::<WARP_SAMPLE_INFO>()
                .add(ref_frame as usize);
            if (&raw const (*cm).features.switchable_motion_mode).read()
                && motion_mode_allowed(
                    (&raw const (*xd).global_motion).read(),
                    xd,
                    mi,
                    (&raw const (*cm).features.allow_warped_motion).read() as i32,
                ) as i32
                    == WARPED_CAUSAL as i32
            {
                if (&raw const (*wsi).num).read() < 0 {
                    let n = av1_findSamples(
                        cm,
                        xd,
                        (&raw mut (*wsi).pts).cast::<i32>(),
                        (&raw mut (*wsi).pts_inref).cast::<i32>(),
                    ) as i32;
                    (&raw mut (*wsi).num).write(n);
                }
                (&raw mut (*mi).num_proj_ref).write((&raw const (*wsi).num).read() as u8);
            }
        }

        let var_threshold = core_impl::compute_compound_var_threshold(
            (&raw const (*rt_sf).prune_compoundmode_with_singlecompound_var).read(),
            is_single_pred,
            use_model_yrd_large != 0,
            this_mode,
            ref_frame,
            ref_frame2,
            &vars,
        );

        let cur_mv_safe = read_safe_mv(&raw const (*mi).mv[0]);
        let is_mv_subpel = cur_mv_safe.is_subpel();
        let enable_filt_search_this_mode = if filter_search_enabled_blk == 2 {
            true
        } else {
            filter_search_enabled_blk != 0
                && force_mv_inter_layer == 0
                && is_single_pred
                && (ref_frame as i32 == LAST_FRAME as i32
                    || (&raw const (*x).nonrd_prune_ref_frame_search).read() == 0)
        };

        if is_mv_subpel && enable_filt_search_this_mode {
            search_filter_ref(
                cpi,
                x,
                &raw mut this_rdc,
                &raw mut inter_pred_params_cur,
                mi_row,
                mi_col,
                tmp_buffer_ptr,
                bsize,
                reuse_inter_pred,
                &raw mut this_mode_pred,
                &raw mut this_early_term,
                &raw mut var,
                use_model_yrd_large,
                best_pickmode.best_sse,
                i32::from(is_single_pred),
            );
        } else if allow_warped && this_mode as i32 == NEWMV as i32 {
            search_motion_mode(
                cpi,
                x,
                &raw mut this_rdc,
                mi_row,
                mi_col,
                bsize,
                &raw mut this_early_term,
                use_model_yrd_large,
                &raw mut rate_mv,
                best_pickmode.best_sse,
            );
            frame_mv[this_mode as usize][ref_frame as usize] = (&raw const (*mi).mv[0]).read();
        } else {
            (&raw mut (*mi).interp_filters).write(core_impl::select_default_interp_filter(
                filter_ref,
                force_mv_inter_layer,
                is_mv_subpel,
                cb_pred_filter_search,
                filt_select,
            ));
            if is_single_pred {
                let mut subpel_params: SubpelParams = MaybeUninit::zeroed().assume_init();
                inter_pred_params_cur.scale_factors =
                    (&raw const (*xd).block_ref_scale_factors[0]).read();
                init_subpel_params(
                    &raw const (*mi).mv[0].as_mv,
                    &raw mut inter_pred_params_cur,
                    &raw mut subpel_params,
                    (&raw const (*pd).pre[0].width).read(),
                    (&raw const (*pd).pre[0].height).read(),
                );
                av1_enc_build_inter_predictor_y_nonrd(
                    xd,
                    &raw mut inter_pred_params_cur,
                    &raw const subpel_params,
                );
            } else {
                av1_enc_build_inter_predictor(
                    cm,
                    xd,
                    mi_row,
                    mi_col,
                    ptr::null(),
                    bsize,
                    AOM_PLANE_Y,
                    AOM_PLANE_Y,
                );
            }
            if use_model_yrd_large != 0 {
                model_skip_for_sb_y_large(
                    cpi,
                    bsize,
                    mi_row,
                    mi_col,
                    x,
                    xd,
                    &raw mut this_rdc,
                    &raw mut this_early_term,
                    0,
                    best_pickmode.best_sse,
                    &raw mut var,
                    var_threshold,
                );
            } else {
                model_rd_for_sb_y(
                    cpi,
                    bsize,
                    x,
                    xd,
                    &raw mut this_rdc,
                    &raw mut var,
                    0,
                    &raw mut this_early_term,
                );
            }
        }

        let updated_mv_int = frame_mv[this_mode as usize][ref_frame as usize].as_int;
        if is_single_pred {
            vars[(this_mode as i32 - NEARESTMV as i32) as usize][ref_frame as usize] = var;
            if updated_mv_int == 0 {
                vars[(GLOBALMV as i32 - NEARESTMV as i32) as usize][ref_frame as usize] = var;
            }
        }
        if !is_single_pred && var > var_threshold {
            if reuse_inter_pred != 0 {
                free_pred_buffer(this_mode_pred);
            }
            continue;
        }
        if ref_frame as i32 == LAST_FRAME as i32 && updated_mv_int == 0 {
            sse_zeromv_norm = (this_rdc.sse
                >> (b_width_log2_lookup[bsize as usize] as i32
                    + b_height_log2_lookup[bsize as usize] as i32))
                as u32;
        }
        let early_term_idx = (&raw const (*rt_sf).sse_early_term_inter_search).read() as i32;
        if early_term_idx != 0
            && core_impl::early_term_inter_search_with_sse(
                early_term_idx,
                bsize,
                this_rdc.sse,
                best_pickmode.best_sse,
                this_mode,
            ) != 0
        {
            if reuse_inter_pred != 0 {
                free_pred_buffer(this_mode_pred);
            }
            continue;
        }

        let skip_ctx = av1_get_skip_txfm_context(xd) as usize;
        let skip_txfm_cost = (&raw const (*x).mode_costs.skip_txfm_cost[skip_ctx][1]).read();
        let no_skip_txfm_cost = (&raw const (*x).mode_costs.skip_txfm_cost[skip_ctx][0]).read();
        let sse_y = this_rdc.sse;
        if this_early_term != 0 {
            this_rdc.skip_txfm = 1;
            this_rdc.rate = skip_txfm_cost;
            this_rdc.dist = this_rdc.sse << 4;
        } else {
            av1_block_yrd(
                x,
                &raw mut this_rdc,
                &raw mut is_skippable,
                bsize,
                (&raw const (*mi).tx_size).read(),
            );
            core_impl::finalize_yrd_skip_decision(
                &mut this_rdc,
                &mut nonskip_rdc,
                rdmult,
                skip_txfm_cost,
                no_skip_txfm_cost,
            );
            let cur_cs = (&raw const (*x).color_sensitivity).read();
            if cur_cs[0] != 0 || cur_cs[1] != 0 {
                let mut rdc_uv: RD_STATS = MaybeUninit::zeroed().assume_init();
                let uv_bsize = get_plane_block_size(
                    bsize,
                    (&raw const (*xd).plane[AOM_PLANE_U as usize].subsampling_x).read(),
                    (&raw const (*xd).plane[AOM_PLANE_U as usize].subsampling_y).read(),
                ) as BLOCK_SIZE;
                if cur_cs[0] != 0 {
                    av1_enc_build_inter_predictor(
                        cm,
                        xd,
                        mi_row,
                        mi_col,
                        ptr::null(),
                        bsize,
                        AOM_PLANE_U,
                        AOM_PLANE_U,
                    );
                }
                if cur_cs[1] != 0 {
                    av1_enc_build_inter_predictor(
                        cm,
                        xd,
                        mi_row,
                        mi_col,
                        ptr::null(),
                        bsize,
                        AOM_PLANE_V,
                        AOM_PLANE_V,
                    );
                }
                let sse_uv = av1_model_rd_for_sb_uv(
                    cpi,
                    uv_bsize,
                    x,
                    xd,
                    &raw mut rdc_uv,
                    AOM_PLANE_U,
                    AOM_PLANE_V,
                ) as i64;
                if rdc_uv.dist < (&raw const (*x).min_dist_inter_uv).read() {
                    (&raw mut (*x).min_dist_inter_uv).write(rdc_uv.dist);
                }
                this_rdc.sse += sse_uv;
                if this_rdc.skip_txfm != 0 && rdc_uv.skip_txfm == 0 && nonskip_rdc.rate != i32::MAX
                {
                    this_rdc = nonskip_rdc;
                }
                if is_single_pred {
                    uv_dist[(this_mode as i32 - NEARESTMV as i32) as usize][ref_frame as usize] =
                        rdc_uv.dist;
                }
                this_rdc.rate += rdc_uv.rate;
                this_rdc.dist += rdc_uv.dist;
                this_rdc.skip_txfm = u8::from(this_rdc.skip_txfm != 0 && rdc_uv.skip_txfm != 0);
            }
        }

        let mut this_best_mode = this_mode;
        this_rdc.rate += rate_mv;
        if !is_single_pred {
            let mode_ctx = av1_mode_context_analyzer(
                (&raw const (*mbmi_ext).mode_context).cast::<i16>(),
                (&raw const (*mi).ref_frame).cast::<MV_REFERENCE_FRAME>(),
            );
            this_rdc.rate += core_impl::cost_mv_ref(
                &inter_compound_mode_cost,
                &newmv_mode_cost,
                &zeromv_mode_cost,
                &refmv_mode_cost,
                this_mode,
                mode_ctx,
            );
        } else {
            if this_mode as i32 != GLOBALMV as i32
                && updated_mv_int == frame_mv[GLOBALMV as usize][ref_frame as usize].as_int
            {
                let rf_pair = [ref_frame, NONE_FRAME as MV_REFERENCE_FRAME];
                let rft = av1_ref_frame_type(rf_pair.as_ptr()) as usize;
                let ref_mv_count = (&raw const (*mbmi_ext).ref_mv_count[rft]).read();
                let weight_ptr = (&raw const (*mbmi_ext).weight[rft]).cast::<u16>();
                if core_impl::is_globalmv_better(
                    this_mode,
                    ref_frame,
                    rate_mv,
                    &single_inter_mode_costs,
                    ref_mv_count,
                    &drl_mode_cost0,
                    |drl_idx| av1_drl_ctx(weight_ptr, drl_idx),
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
        this_rdc.rdcost = core_impl::rdcost_calc(this_rdc.rate, this_rdc.dist, rdmult);

        let best_mode_mv =
            read_safe_mv(&raw const frame_mv[this_best_mode as usize][ref_frame as usize]);
        if is_cbr && is_single_pred {
            let above_mbmi = (&raw const (*xd).above_mbmi).read();
            let left_mbmi = (&raw const (*xd).left_mbmi).read();
            let above_mv = if !above_mbmi.is_null() {
                let amv = read_safe_mv(&raw const (*above_mbmi).mv[0]);
                (amv.as_int != INVALID_MV).then_some((amv.row as i32, amv.col as i32))
            } else {
                None
            };
            let left_mv = if !left_mbmi.is_null() {
                let lmv = read_safe_mv(&raw const (*left_mbmi).mv[0]);
                (lmv.as_int != INVALID_MV).then_some((lmv.row as i32, lmv.col as i32))
            } else {
                None
            };
            this_rdc.rdcost = core_impl::newmv_diff_bias(
                above_mv,
                left_mv,
                this_best_mode,
                this_rdc.rdcost,
                bsize,
                best_mode_mv.row as i32,
                best_mode_mv.col as i32,
                (&raw const (*cpi).speed).read(),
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
            && best_mode_mv.as_int == (&raw const (*x).sb_me_mv.as_int).read()
        {
            sb_me_has_been_tested = 1;
        }

        if this_rdc.rdcost < best_rdc.rdcost {
            best_rdc = this_rdc;
            best_early_term = this_early_term;
            best_pickmode.best_sse = sse_y;
            best_pickmode.best_mode = this_best_mode;
            best_pickmode.best_motion_mode = (&raw const (*mi).motion_mode).read();
            best_pickmode.wm_params = (&raw const (*mi).wm_params).read();
            best_pickmode.num_proj_ref = (&raw const (*mi).num_proj_ref).read() as i32;
            best_pickmode.best_pred_filter = (&raw const (*mi).interp_filters).read();
            best_pickmode.best_tx_size = (&raw const (*mi).tx_size).read();
            best_pickmode.best_ref_frame = (&raw const (*mi).ref_frame[0]).read();
            best_pickmode.best_second_ref_frame = (&raw const (*mi).ref_frame[1]).read();
            best_pickmode.best_mode_skip_txfm = this_rdc.skip_txfm;
            best_pickmode.best_mode_initial_skip_flag =
                u8::from(nonskip_rdc.rate == i32::MAX && this_rdc.skip_txfm != 0);
            frame_mv_best[this_best_mode as usize][ref_frame as usize].as_int =
                frame_mv[this_best_mode as usize][ref_frame as usize].as_int;
            if ref_frame2 as i32 > NONE_FRAME as i32 {
                frame_mv_best[this_best_mode as usize][ref_frame2 as usize].as_int =
                    frame_mv[this_best_mode as usize][ref_frame2 as usize].as_int;
            }
            if reuse_inter_pred != 0 {
                free_pred_buffer(best_pickmode.best_pred);
                best_pickmode.best_pred = this_mode_pred;
            }
        } else if reuse_inter_pred != 0 {
            free_pred_buffer(this_mode_pred);
        }

        if best_early_term != 0
            && (idx > 0 || (&raw const (*rt_sf).nonrd_aggressive_skip).read() != 0)
        {
            (&raw mut (*x).txfm_search_info.skip_txfm).write(1);
            if sb_me_block == 0 || sb_me_has_been_tested != 0 {
                break;
            }
        }
    }

    (&raw mut (*mi).mode).write(best_pickmode.best_mode);
    (&raw mut (*mi).motion_mode).write(best_pickmode.best_motion_mode);
    (&raw mut (*mi).wm_params).write(best_pickmode.wm_params);
    (&raw mut (*mi).num_proj_ref).write(best_pickmode.num_proj_ref as u8);
    (&raw mut (*mi).interp_filters).write(best_pickmode.best_pred_filter);
    (&raw mut (*mi).tx_size).write(best_pickmode.best_tx_size);
    (&raw mut (*mi).inter_tx_size).write([best_pickmode.best_tx_size; 16]);
    (&raw mut (*mi).ref_frame[0]).write(best_pickmode.best_ref_frame);
    (&raw mut (*mi).mv[0].as_int).write(
        frame_mv_best[best_pickmode.best_mode as usize][best_pickmode.best_ref_frame as usize]
            .as_int,
    );
    (&raw mut (*mi).mv[1].as_int).write(0);
    if best_pickmode.best_second_ref_frame as i32 > INTRA_FRAME as i32 {
        (&raw mut (*mi).ref_frame[1]).write(best_pickmode.best_second_ref_frame);
        (&raw mut (*mi).mv[1].as_int).write(
            frame_mv_best[best_pickmode.best_mode as usize]
                [best_pickmode.best_second_ref_frame as usize]
                .as_int,
        );
    }
    (&raw mut (*mi).angle_delta[PLANE_TYPE_Y as usize]).write(0);
    (&raw mut (*mi).angle_delta[PLANE_TYPE_UV as usize]).write(0);
    (&raw mut (*mi).filter_intra_mode_info.use_filter_intra).write(0);

    let force_palette_test = core_impl::should_force_palette_test(
        content,
        source_sad_nonrd,
        bsize,
        (&raw const (*cpi).rc.high_source_sad).read(),
        best_rdc.sse,
        source_variance,
    );
    let inter_forced_on_segment = seg_ref_frame.is_some_and(|rf| rf != INTRA_FRAME as i32);
    let mut best_intra_sad_norm = u32::MAX;
    if force_zeromv_skip == 0 && !inter_forced_on_segment {
        av1_estimate_intra_mode(
            cpi,
            x,
            bsize,
            best_early_term,
            ref_costs_single[INTRA_FRAME as usize],
            reuse_inter_pred,
            &raw mut orig_dst,
            tmp_buffer_ptr,
            &raw mut this_mode_pred,
            &raw mut best_rdc,
            &raw mut best_pickmode,
            &raw mut best_intra_sad_norm,
        );
    }

    let cur_cs = (&raw const (*x).color_sensitivity).read();
    let skip_idtx_palette = core_impl::should_skip_idtx_palette(
        cur_cs,
        source_sad_nonrd,
        (&raw const (*cpi).rc.high_source_sad).read(),
        (&raw const (*cpi).rc.high_motion_content_screen_rtc).read(),
        (&raw const (*cpi).rc.frame_source_sad).read(),
    );
    let prune_palette_inter = prune_palette_testing_inter(cpi, source_variance);
    let try_palette = core_impl::enable_palette(
        (&raw const (*cpi).oxcf.tool_cfg.enable_palette).read(),
        (&raw const (*cm).features.allow_screen_content_tools).read() as i32,
        (&raw const (*rt_sf).prune_palette_search_nonrd).read(),
        (&raw const (*cpi).oxcf.frm_dim_cfg.width).read(),
        (&raw const (*cpi).oxcf.frm_dim_cfg.height).read(),
        (&raw const (*cpi).rc.high_source_sad).read(),
        (&raw const (*ppi).rtc_ref.non_reference_frame).read(),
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
        (&raw mut (*x).color_palette_thresh).write(
            if (&raw const (*rt_sf).prune_palette_search_nonrd).read() > 2 {
                20
            } else {
                32
            },
        );
    }

    // --- handle_screen_content_mode_nonrd ---
    if !inter_forced_on_segment {
        if core_impl::should_try_idtx(
            (&raw const (*seq_params).bit_depth).read() as u32,
            (&raw const (*rt_sf).use_idtx_nonrd).read(),
            skip_idtx_palette,
            (&raw const (*cpi).oxcf.txfm_cfg.use_inter_dct_only).read(),
            force_zeromv_skip,
            best_pickmode.best_mode,
            !best_pickmode.best_pred.is_null(),
            (&raw const (*rt_sf).prune_idtx_nonrd).read(),
            bsize,
            best_pickmode.best_mode_skip_txfm,
            source_variance,
        ) {
            let mut idtx_rdc: RD_STATS = MaybeUninit::zeroed().assume_init();
            av1_init_rd_stats(&raw mut idtx_rdc);
            let mut is_skippable = 0i32;
            this_mode_pred = tmp_buffer_ptr.offset(get_pred_buffer(tmp_buffer_ptr, 3) as isize);
            (&raw mut (*pd).dst.buf).write((&raw const (*this_mode_pred).data).read());
            (&raw mut (*pd).dst.stride).write(bw);
            let best_pred = best_pickmode.best_pred;
            av1_block_yrd_idtx(
                x,
                (&raw const (*best_pred).data).read(),
                (&raw const (*best_pred).stride).read(),
                &raw mut idtx_rdc,
                &raw mut is_skippable,
                bsize,
                (&raw const (*mi).tx_size).read(),
            );
            let idx_rdcost_y = core_impl::rdcost_calc(idtx_rdc.rate, idtx_rdc.dist, rdmult);
            let mut allow_idtx = true;
            if cur_cs[0] != 0 || cur_cs[1] != 0 {
                let mut rdc_uv: RD_STATS = MaybeUninit::zeroed().assume_init();
                let uv_bsize = get_plane_block_size(
                    bsize,
                    (&raw const (*xd).plane[AOM_PLANE_U as usize].subsampling_x).read(),
                    (&raw const (*xd).plane[AOM_PLANE_U as usize].subsampling_y).read(),
                ) as BLOCK_SIZE;
                if cur_cs[0] != 0 {
                    av1_enc_build_inter_predictor(
                        cm,
                        xd,
                        mi_row,
                        mi_col,
                        ptr::null(),
                        bsize,
                        AOM_PLANE_U,
                        AOM_PLANE_U,
                    );
                }
                if cur_cs[1] != 0 {
                    av1_enc_build_inter_predictor(
                        cm,
                        xd,
                        mi_row,
                        mi_col,
                        ptr::null(),
                        bsize,
                        AOM_PLANE_V,
                        AOM_PLANE_V,
                    );
                }
                av1_model_rd_for_sb_uv(
                    cpi,
                    uv_bsize,
                    x,
                    xd,
                    &raw mut rdc_uv,
                    AOM_PLANE_U,
                    AOM_PLANE_V,
                );
                if rdc_uv.dist < (&raw const (*x).min_dist_inter_uv).read() {
                    (&raw mut (*x).min_dist_inter_uv).write(rdc_uv.dist);
                }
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
            let idx_rdcost = core_impl::rdcost_calc(idtx_rdc.rate, idtx_rdc.dist, rdmult);
            if allow_idtx && idx_rdcost < best_rdc.rdcost {
                best_pickmode.tx_type = IDTX as TX_TYPE;
                best_rdc.rdcost = idx_rdcost;
                best_pickmode.best_mode_skip_txfm = idtx_rdc.skip_txfm;
                let n_blk = (&raw const (*ctx).num_4x4_blk).read() as usize;
                let tx_t = best_pickmode.tx_type as u8;
                ptr::write_bytes((&raw const (*ctx).tx_type_map).read(), tx_t, n_blk);
                ptr::write_bytes((&raw const (*xd).tx_type_map).read(), tx_t, n_blk);
            }
            (&raw mut (*pd).dst).write(orig_dst);
        }

        if try_palette {
            let intra_ref_frame_cost = ref_costs_single[INTRA_FRAME as usize];
            if is_mode_intra(best_pickmode.best_mode) == 0 {
                let best_pred_0 = best_pickmode.best_pred;
                if reuse_inter_pred != 0
                    && !best_pred_0.is_null()
                    && (&raw const (*best_pred_0).data).read() == orig_dst.buf
                {
                    this_mode_pred =
                        tmp_buffer_ptr.offset(get_pred_buffer(tmp_buffer_ptr, 3) as isize);
                    aom_convolve_copy_c(
                        (&raw const (*best_pred_0).data).read(),
                        (&raw const (*best_pred_0).stride).read() as isize,
                        (&raw const (*this_mode_pred).data).read(),
                        (&raw const (*this_mode_pred).stride).read() as isize,
                        bw,
                        bh,
                    );
                    best_pickmode.best_pred = this_mode_pred;
                }
                (&raw mut (*pd).dst).write(orig_dst);
            }
            av1_search_palette_mode_luma(
                cpi,
                x,
                bsize,
                intra_ref_frame_cost,
                ctx,
                &raw mut this_rdc,
                best_rdc.rdcost,
            );
            if this_rdc.rdcost < best_rdc.rdcost {
                best_pickmode.pmi = (&raw const (*mi).palette_mode_info).read();
                best_pickmode.best_mode = DC_PRED as PREDICTION_MODE;
                (&raw mut (*mi).mv[0].as_int).write(INVALID_MV);
                (&raw mut (*mi).mv[1].as_int).write(INVALID_MV);
                best_pickmode.best_ref_frame = INTRA_FRAME as MV_REFERENCE_FRAME;
                best_pickmode.best_second_ref_frame = NONE as MV_REFERENCE_FRAME;
                best_rdc.rate = this_rdc.rate;
                best_rdc.dist = this_rdc.dist;
                best_rdc.rdcost = this_rdc.rdcost;
                best_pickmode.best_mode_skip_txfm = this_rdc.skip_txfm;
                if cur_cs[0] != 0 || cur_cs[1] != 0 {
                    this_rdc.skip_txfm = 0;
                }
                let xd_tx_map = (&raw const (*xd).tx_type_map).read();
                if xd_tx_map.read() as i32 != DCT_DCT as i32 {
                    ptr::copy_nonoverlapping(
                        xd_tx_map,
                        (&raw const (*ctx).tx_type_map).read(),
                        (&raw const (*ctx).num_4x4_blk).read() as usize,
                    );
                }
            }
        }
    }

    (&raw mut (*pd).dst).write(orig_dst);
    if try_palette {
        (&raw mut (*mi).palette_mode_info).write(best_pickmode.pmi);
    }
    (&raw mut (*mi).mode).write(best_pickmode.best_mode);
    (&raw mut (*mi).ref_frame[0]).write(best_pickmode.best_ref_frame);
    (&raw mut (*mi).ref_frame[1]).write(best_pickmode.best_second_ref_frame);
    if is_lossless_requested(&raw const (*cpi).oxcf.rc_cfg) != 0 {
        (&raw mut (*x).txfm_search_info.skip_txfm).write(0);
    } else {
        (&raw mut (*x).txfm_search_info.skip_txfm).write(best_pickmode.best_mode_skip_txfm);
    }
    if has_second_ref(mi) != 0 {
        (*mi).set_comp_group_idx(0);
        (*mi).set_compound_idx(1);
        (&raw mut (*mi).interinter_comp.type_0).write(COMPOUND_AVERAGE as COMPOUND_TYPE);
    }
    if is_inter_block(mi) == 0 {
        (&raw mut (*mi).interp_filters).write(av1_broadcast_interp_filter(SWITCHABLE_FILTERS));
    } else if use_scaled_ref_frame[best_pickmode.best_ref_frame as usize]
        || (has_second_ref(mi) != 0
            && use_scaled_ref_frame[best_pickmode.best_second_ref_frame as usize])
    {
        (&raw mut (*x).reuse_inter_pred).write(false);
    }
    if reuse_inter_pred != 0 && !best_pickmode.best_pred.is_null() {
        let best_pred = best_pickmode.best_pred;
        let pred_data = (&raw const (*best_pred).data).read();
        if pred_data != orig_dst.buf && is_inter_mode((&raw const (*mi).mode).read()) != 0 {
            aom_convolve_copy_c(
                pred_data,
                (&raw const (*best_pred).stride).read() as isize,
                (&raw const (*pd).dst.buf).read(),
                (&raw const (*pd).dst.stride).read() as isize,
                bw,
                bh,
            );
        }
    }

    let adaptive_rd_thresh = (&raw const (*cpi).sf.inter_sf.adaptive_rd_thresh).read();
    if adaptive_rd_thresh != 0 && has_second_ref(mi) == 0 {
        let best_mode_idx = mode_idx[best_pickmode.best_ref_frame as usize]
            [mode_offset((&raw const (*mi).mode).read()) as usize];
        let tff = &mut *(&raw mut (*x).thresh_freq_fact);
        if best_pickmode.best_ref_frame as i32 == INTRA_FRAME as i32 {
            for &m in &intra_mode_list {
                core_impl::update_thresh_freq_fact(
                    tff,
                    adaptive_rd_thresh,
                    bsize,
                    INTRA_FRAME as MV_REFERENCE_FRAME,
                    best_mode_idx,
                    m,
                );
            }
        } else {
            let mut m = NEARESTMV as PREDICTION_MODE;
            while m as i32 <= NEWMV as i32 {
                core_impl::update_thresh_freq_fact(
                    tff,
                    adaptive_rd_thresh,
                    bsize,
                    best_pickmode.best_ref_frame,
                    best_mode_idx,
                    m,
                );
                m = m.wrapping_add(1);
            }
        }
    }

    store_coding_context_nonrd(x, ctx);
    rd_cost.write(best_rdc);
    (&raw mut (*mi).num_proj_ref).write(0);
    if warped_motion_update_num_proj_ref(cpi, mi) != 0 {
        let mut pts = [0i32; 16];
        let mut pts_inref = [0i32; 16];
        let n_samples = av1_findSamples(cm, xd, pts.as_mut_ptr(), pts_inref.as_mut_ptr());
        (&raw mut (*mi).num_proj_ref).write(n_samples);
    }
    set_ref_ptrs(
        cm,
        xd,
        (&raw const (*mi).ref_frame[0]).read(),
        (&raw const (*mi).ref_frame[1]).read(),
    );
}

#[cfg(test)]
mod tests {
    use super::core_impl;
    use super::*;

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
            |f| {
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
            || new_best_count += 1,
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
