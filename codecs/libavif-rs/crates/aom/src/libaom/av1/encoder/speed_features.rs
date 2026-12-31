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

// Ported from upstream/aom/av1/encoder/speed_features.c.
// Safe Rust speed-feature presets behind narrow `// SAFETY:`-documented shims.

use crate::av1::encoder::encoder::{
    has_no_stats_stage, is_psnr_calc_enabled, is_stat_generation_stage,
};
use crate::av1::encoder::mcomp::{
    av1_find_best_sub_pixel_tree, av1_find_best_sub_pixel_tree_pruned,
    av1_find_best_sub_pixel_tree_pruned_more, av1_return_max_sub_pixel_mv,
    av1_return_min_sub_pixel_mv,
};
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

pub const INTRA_DC_PAETH_H_V: u32 = 4103;
pub const INTRA_DC_H_V_SMOOTH: u32 = 519;
pub const INTRA_DC_H_V: u32 = 7;
pub const INTRA_DC_TM: u32 = 4097;
pub const INTRA_DC: u32 = 1;
pub const UV_INTRA_DC_PAETH_H_V_CFL: u32 = 12295;
pub const UV_INTRA_DC_PAETH_H_V: u32 = 4103;
pub const UV_INTRA_DC_H_V_CFL: u32 = 8199;
pub const UV_INTRA_DC_H_V: u32 = 7;
pub const UV_INTRA_DC_PAETH_CFL: u32 = 12289;
pub const UV_INTRA_DC_TM: u32 = 4097;
pub const UV_INTRA_DC_CFL: u32 = 8193;
pub const UV_INTRA_DC: u32 = 1;
pub const UV_INTRA_ALL: u32 = 16383;

#[forbid(unsafe_code)]
pub(crate) mod core_impl {
    use super::*;

    const GOOD_QUALITY_MESH_PATTERNS: [[MESH_PATTERN; 4]; 6] = [
        [
            MESH_PATTERN {
                range: 64,
                interval: 8,
            },
            MESH_PATTERN {
                range: 28,
                interval: 4,
            },
            MESH_PATTERN {
                range: 15,
                interval: 1,
            },
            MESH_PATTERN {
                range: 7,
                interval: 1,
            },
        ],
        [
            MESH_PATTERN {
                range: 64,
                interval: 8,
            },
            MESH_PATTERN {
                range: 28,
                interval: 4,
            },
            MESH_PATTERN {
                range: 15,
                interval: 1,
            },
            MESH_PATTERN {
                range: 7,
                interval: 1,
            },
        ],
        [
            MESH_PATTERN {
                range: 64,
                interval: 8,
            },
            MESH_PATTERN {
                range: 14,
                interval: 2,
            },
            MESH_PATTERN {
                range: 7,
                interval: 1,
            },
            MESH_PATTERN {
                range: 7,
                interval: 1,
            },
        ],
        [
            MESH_PATTERN {
                range: 64,
                interval: 16,
            },
            MESH_PATTERN {
                range: 24,
                interval: 8,
            },
            MESH_PATTERN {
                range: 12,
                interval: 4,
            },
            MESH_PATTERN {
                range: 7,
                interval: 1,
            },
        ],
        [
            MESH_PATTERN {
                range: 64,
                interval: 16,
            },
            MESH_PATTERN {
                range: 24,
                interval: 8,
            },
            MESH_PATTERN {
                range: 12,
                interval: 4,
            },
            MESH_PATTERN {
                range: 7,
                interval: 1,
            },
        ],
        [
            MESH_PATTERN {
                range: 64,
                interval: 16,
            },
            MESH_PATTERN {
                range: 24,
                interval: 8,
            },
            MESH_PATTERN {
                range: 12,
                interval: 4,
            },
            MESH_PATTERN {
                range: 7,
                interval: 1,
            },
        ],
    ];

    const INTRABC_MESH_PATTERNS: [[MESH_PATTERN; 4]; 6] = [
        [
            MESH_PATTERN {
                range: 256,
                interval: 1,
            },
            MESH_PATTERN {
                range: 256,
                interval: 1,
            },
            MESH_PATTERN {
                range: 0,
                interval: 0,
            },
            MESH_PATTERN {
                range: 0,
                interval: 0,
            },
        ],
        [
            MESH_PATTERN {
                range: 256,
                interval: 1,
            },
            MESH_PATTERN {
                range: 256,
                interval: 1,
            },
            MESH_PATTERN {
                range: 0,
                interval: 0,
            },
            MESH_PATTERN {
                range: 0,
                interval: 0,
            },
        ],
        [
            MESH_PATTERN {
                range: 64,
                interval: 1,
            },
            MESH_PATTERN {
                range: 64,
                interval: 1,
            },
            MESH_PATTERN {
                range: 0,
                interval: 0,
            },
            MESH_PATTERN {
                range: 0,
                interval: 0,
            },
        ],
        [
            MESH_PATTERN {
                range: 64,
                interval: 1,
            },
            MESH_PATTERN {
                range: 64,
                interval: 1,
            },
            MESH_PATTERN {
                range: 0,
                interval: 0,
            },
            MESH_PATTERN {
                range: 0,
                interval: 0,
            },
        ],
        [
            MESH_PATTERN {
                range: 64,
                interval: 4,
            },
            MESH_PATTERN {
                range: 16,
                interval: 1,
            },
            MESH_PATTERN {
                range: 0,
                interval: 0,
            },
            MESH_PATTERN {
                range: 0,
                interval: 0,
            },
        ],
        [
            MESH_PATTERN {
                range: 64,
                interval: 4,
            },
            MESH_PATTERN {
                range: 16,
                interval: 1,
            },
            MESH_PATTERN {
                range: 0,
                interval: 0,
            },
            MESH_PATTERN {
                range: 0,
                interval: 0,
            },
        ],
    ];

    const TX_DOMAIN_DIST_THRESHOLDS: [[u32; 3]; 4] = [
        [u32::MAX, u32::MAX, u32::MAX],
        [22026, 22026, 22026],
        [1377, 1377, 1377],
        [0, 0, 0],
    ];

    const TX_DOMAIN_DIST_TYPES: [[u32; 3]; 4] = [[0, 2, 0], [1, 2, 0], [2, 2, 0], [2, 2, 2]];

    const COEFF_OPT_THRESHOLDS: [[[u32; 2]; 3]; 9] = [
        [
            [u32::MAX, u32::MAX],
            [u32::MAX, u32::MAX],
            [u32::MAX, u32::MAX],
        ],
        [[3200, u32::MAX], [250, u32::MAX], [u32::MAX, u32::MAX]],
        [[1728, u32::MAX], [142, u32::MAX], [u32::MAX, u32::MAX]],
        [[864, u32::MAX], [142, u32::MAX], [u32::MAX, u32::MAX]],
        [[432, u32::MAX], [86, u32::MAX], [u32::MAX, u32::MAX]],
        [[864, 97], [142, 16], [u32::MAX, u32::MAX]],
        [[432, 97], [86, 16], [u32::MAX, u32::MAX]],
        [[216, 25], [86, 10], [u32::MAX, u32::MAX]],
        [[216, 25], [0, 10], [u32::MAX, u32::MAX]],
    ];

    const TX_SIZE_SEARCH_METHODS: [[TX_SIZE_SEARCH_METHOD; 3]; 4] = [
        [
            USE_FULL_RD as TX_SIZE_SEARCH_METHOD,
            USE_LARGESTALL as TX_SIZE_SEARCH_METHOD,
            USE_FULL_RD as TX_SIZE_SEARCH_METHOD,
        ],
        [
            USE_FAST_RD as TX_SIZE_SEARCH_METHOD,
            USE_LARGESTALL as TX_SIZE_SEARCH_METHOD,
            USE_FULL_RD as TX_SIZE_SEARCH_METHOD,
        ],
        [
            USE_LARGESTALL as TX_SIZE_SEARCH_METHOD,
            USE_LARGESTALL as TX_SIZE_SEARCH_METHOD,
            USE_FULL_RD as TX_SIZE_SEARCH_METHOD,
        ],
        [
            USE_LARGESTALL as TX_SIZE_SEARCH_METHOD,
            USE_LARGESTALL as TX_SIZE_SEARCH_METHOD,
            USE_LARGESTALL as TX_SIZE_SEARCH_METHOD,
        ],
    ];

    const PREDICT_SKIP_LEVELS: [[u32; 3]; 3] = [[0, 0, 0], [1, 1, 1], [1, 2, 1]];
    const PREDICT_DC_LEVELS: [[u32; 3]; 4] = [[0, 0, 0], [1, 1, 0], [2, 2, 0], [2, 2, 2]];

    const GM_AVAILABLE_REFERENCE_FRAMES: [i32; 5] = [
        INTER_REFS_PER_FRAME as i32,
        INTER_REFS_PER_FRAME as i32 - 2,
        INTER_REFS_PER_FRAME as i32 - 3,
        0,
        0,
    ];

    const FRACTIONAL_MV_SEARCH: [Option<fractional_mv_step_fp>; 3] = [
        Some(av1_find_best_sub_pixel_tree),
        Some(av1_find_best_sub_pixel_tree_pruned),
        Some(av1_find_best_sub_pixel_tree_pruned_more),
    ];

    #[inline]
    pub(crate) fn set_txfm_rd_gate_level(txfm_rd_gate_level: &mut [i32; 3], level: i32) {
        c_assert!(
            level <= 5,
            c"level <= MAX_TX_RD_GATE_LEVEL",
            c"upstream/aom/av1/encoder/speed_features.c",
            161,
            c"set_txfm_rd_gate_level"
        );
        txfm_rd_gate_level.fill(level);
    }

    #[inline]
    pub(crate) fn select_subpel_search_fn(
        motion_vector_unit_test: u32,
        subpel_search_method: SUBPEL_SEARCH_METHOD,
    ) -> Option<fractional_mv_step_fp> {
        c_assert!(
            subpel_search_method as i32 <= SUBPEL_TREE_PRUNED_MORE as i32,
            c"subpel_search_method <= SUBPEL_TREE_PRUNED_MORE",
            c"upstream/aom/av1/encoder/speed_features.c",
            2660,
            c"set_subpel_search_method"
        );
        if motion_vector_unit_test == 1 {
            Some(av1_return_max_sub_pixel_mv)
        } else if motion_vector_unit_test == 2 {
            Some(av1_return_min_sub_pixel_mv)
        } else {
            FRACTIONAL_MV_SEARCH[subpel_search_method as usize]
        }
    }

    pub(crate) fn set_allintra_speed_feature_framesize_dependent(
        width: i32,
        height: i32,
        use_hbd: bool,
        sf: &mut SPEED_FEATURES,
        speed: i32,
    ) {
        let min_dim = width.min(height);
        let is_480p_or_larger = min_dim >= 480;
        let is_720p_or_larger = min_dim >= 720;
        let is_1080p_or_larger = min_dim >= 1080;
        let is_4k_or_larger = min_dim >= 2160;

        if is_480p_or_larger {
            sf.part_sf.use_square_partition_only_threshold = BLOCK_128X128;
            sf.part_sf.auto_max_partition_based_on_simple_motion = if is_720p_or_larger {
                ADAPT_PRED as MAX_PART_PRED_MODE
            } else {
                RELAXED_PRED as MAX_PART_PRED_MODE
            };
        } else {
            sf.part_sf.use_square_partition_only_threshold = BLOCK_64X64;
            sf.part_sf.auto_max_partition_based_on_simple_motion =
                DIRECT_PRED as MAX_PART_PRED_MODE;
            if use_hbd {
                sf.tx_sf.prune_tx_size_level = 1;
            }
        }
        if is_4k_or_larger {
            sf.part_sf.default_min_partition_size = BLOCK_8X8;
        }
        if !is_720p_or_larger {
            sf.part_sf.ml_partition_search_breakout_thresh =
                [-1.0f32, 0.993307f32, 0.952574f32, 0.924142f32, 0.880797f32];
            sf.part_sf.ml_early_term_after_part_split_level = 1;
        }
        sf.part_sf.ml_partition_search_breakout_model_index = 0;
        if is_720p_or_larger {
            sf.mv_sf.use_downsampled_sad = 2;
        }
        if speed >= 1 {
            sf.part_sf.ml_4_partition_search_level_index = 1;
            sf.part_sf.use_square_partition_only_threshold = if is_720p_or_larger {
                BLOCK_128X128
            } else if is_480p_or_larger {
                BLOCK_64X64
            } else {
                BLOCK_32X32
            };
            if is_720p_or_larger {
                sf.part_sf.ml_partition_search_breakout_thresh = [
                    0.5f32,
                    0.5042595622791082f32,
                    0.5f32,
                    0.8378425823517456f32,
                    0.8047585616503903f32,
                ];
                sf.part_sf.ml_partition_search_breakout_model_index = 1;
            } else {
                sf.part_sf.ml_partition_search_breakout_thresh =
                    [-1.0f32, 0.952574f32, 0.952574f32, 0.924142f32, 0.880797f32];
            }
            sf.part_sf.ml_early_term_after_part_split_level = 2;
        }
        if speed >= 2 {
            sf.part_sf.ml_4_partition_search_level_index = 2;
            sf.part_sf.use_square_partition_only_threshold = if is_720p_or_larger {
                BLOCK_64X64
            } else {
                BLOCK_32X32
            };
            if is_720p_or_larger {
                sf.part_sf.ml_partition_search_breakout_thresh = [
                    0.5f32,
                    0.5042595622791082f32,
                    0.5f32,
                    0.8378425823517456f32,
                    0.8047585616503903f32,
                ];
                sf.part_sf.ml_partition_search_breakout_model_index = 1;
                sf.part_sf.partition_search_breakout_dist_thr = 1i64 << 24;
                sf.part_sf.partition_search_breakout_rate_thr = 120;
            } else {
                sf.part_sf.partition_search_breakout_dist_thr = 1i64 << 22;
                sf.part_sf.partition_search_breakout_rate_thr = 100;
            }
            if is_480p_or_larger {
                sf.tx_sf.tx_type_search.prune_tx_type_using_stats = 1;
                if use_hbd {
                    sf.tx_sf.prune_tx_size_level = 2;
                }
            } else if use_hbd {
                sf.tx_sf.prune_tx_size_level = 3;
            }
        }
        if speed >= 3 {
            sf.part_sf.ml_early_term_after_part_split_level = 0;
            sf.part_sf.ml_4_partition_search_level_index = 3;
            if is_720p_or_larger {
                sf.part_sf.ml_partition_search_breakout_thresh.fill(-1.0f32);
                sf.part_sf.ml_partition_search_breakout_model_index = 0;
                sf.part_sf.partition_search_breakout_dist_thr = 1i64 << 25;
                sf.part_sf.partition_search_breakout_rate_thr = 200;
            } else {
                sf.part_sf.max_intra_bsize = BLOCK_32X32;
                sf.part_sf.partition_search_breakout_dist_thr = 1i64 << 23;
                sf.part_sf.partition_search_breakout_rate_thr = 120;
            }
            if use_hbd {
                sf.tx_sf.prune_tx_size_level = 3;
            }
        }
        if speed >= 4 {
            sf.part_sf.partition_search_breakout_dist_thr = if is_720p_or_larger {
                1i64 << 26
            } else {
                1i64 << 24
            };
            if is_480p_or_larger {
                sf.tx_sf.tx_type_search.prune_tx_type_using_stats = 2;
            }
        }
        if speed >= 6 {
            if is_720p_or_larger {
                sf.part_sf.auto_max_partition_based_on_simple_motion =
                    NOT_IN_USE as MAX_PART_PRED_MODE;
            } else if is_480p_or_larger {
                sf.part_sf.auto_max_partition_based_on_simple_motion =
                    DIRECT_PRED as MAX_PART_PRED_MODE;
            }
            if is_1080p_or_larger {
                sf.part_sf.default_min_partition_size = BLOCK_8X8;
            }
            sf.part_sf.use_square_partition_only_threshold = BLOCK_16X16;
        }
        if speed >= 8 {
            if !is_480p_or_larger {
                sf.rt_sf.nonrd_check_partition_merge_mode = 2;
            }
            if is_720p_or_larger {
                sf.rt_sf.force_large_partition_blocks_intra = 1;
            }
        }
        if speed >= 9 && !is_4k_or_larger {
            sf.inter_sf.coeff_cost_upd_level = INTERNAL_COST_UPD_OFF;
            sf.inter_sf.mode_cost_upd_level = INTERNAL_COST_UPD_OFF;
        }
    }

    pub(crate) fn set_allintra_speed_features_framesize_independent(
        allow_screen_content_tools: bool,
        use_hbd: bool,
        is_graphics_or_sc: bool,
        sf: &mut SPEED_FEATURES,
        speed: i32,
    ) {
        sf.part_sf.less_rectangular_check_level = 1;
        sf.part_sf.ml_prune_partition = 1;
        sf.part_sf.prune_ext_partition_types_search_level = 1;
        sf.part_sf.prune_part4_search = 2;
        sf.part_sf.simple_motion_search_prune_rect = 1;
        sf.part_sf.ml_predict_breakout_level = if use_hbd { 1 } else { 3 };
        sf.part_sf.reuse_prev_rd_results_for_part_ab = 1;
        sf.part_sf.use_best_rd_for_pruning = 1;
        sf.intra_sf.intra_pruning_with_hog = 1;
        sf.intra_sf.prune_luma_palette_size_search_level = 1;
        sf.intra_sf.dv_cost_upd_level = INTERNAL_COST_UPD_OFF;
        sf.intra_sf.early_term_chroma_palette_size_search = 1;
        sf.tx_sf.adaptive_txb_search_level = 1;
        sf.tx_sf.intra_tx_size_search_init_depth_sqr = 1;
        sf.tx_sf.model_based_prune_tx_search_level = 1;
        sf.tx_sf.tx_type_search.use_reduced_intra_txset = 1;
        sf.tx_sf.use_chroma_trellis_rd_mult = 1;
        sf.rt_sf.use_nonrd_pick_mode = 0;
        sf.rt_sf.discount_color_cost = 0;
        sf.rt_sf.use_real_time_ref_set = 0;
        sf.mv_sf.exhaustive_searches_thresh = if is_graphics_or_sc { 1 << 20 } else { 1 << 25 };
        sf.rd_sf.perform_coeff_opt = 1;
        sf.hl_sf.superres_auto_search_type = SUPERRES_AUTO_DUAL as SUPERRES_AUTO_SEARCH_TYPE;

        if speed >= 1 {
            sf.part_sf.intra_cnn_based_part_prune_level =
                if allow_screen_content_tools { 0 } else { 2 };
            sf.part_sf.simple_motion_search_prune_agg = if allow_screen_content_tools {
                NO_PRUNING as i32
            } else {
                SIMPLE_AGG_LVL1 as i32
            };
            sf.part_sf.simple_motion_search_early_term_none = 1;
            sf.part_sf.simple_motion_search_split = if allow_screen_content_tools { 1 } else { 2 };
            sf.part_sf.ml_predict_breakout_level = if use_hbd { 2 } else { 3 };
            sf.part_sf.reuse_best_prediction_for_part_ab = 1;
            sf.mv_sf.exhaustive_searches_thresh <<= 1;
            sf.mv_sf.prune_intrabc_candidate_block_hash_search = 1;
            sf.intra_sf.prune_palette_search_level = 1;
            sf.intra_sf.prune_luma_palette_size_search_level = 2;
            sf.intra_sf.top_intra_model_count_allowed = 3;
            sf.tx_sf.adaptive_txb_search_level = 2;
            sf.tx_sf.inter_tx_size_search_init_depth_rect = 1;
            sf.tx_sf.inter_tx_size_search_init_depth_sqr = 1;
            sf.tx_sf.intra_tx_size_search_init_depth_rect = 1;
            sf.tx_sf.model_based_prune_tx_search_level = 0;
            sf.tx_sf.tx_type_search.ml_tx_split_thresh = 4000;
            sf.tx_sf.tx_type_search.prune_2d_txfm_mode = TX_TYPE_PRUNE_2 as TX_TYPE_PRUNE_MODE;
            sf.tx_sf.tx_type_search.skip_tx_search = 1;
            sf.rd_sf.perform_coeff_opt = 2;
            sf.rd_sf.tx_domain_dist_level = 1;
            sf.rd_sf.tx_domain_dist_thres_level = 1;
            sf.lpf_sf.cdef_pick_method = CDEF_FAST_SEARCH_LVL1;
            sf.lpf_sf.dual_sgr_penalty_level = 1;
            sf.lpf_sf.enable_sgr_ep_pruning = 1;
        }
        if speed >= 2 {
            sf.mv_sf.auto_mv_step_size = 1;
            sf.part_sf.simple_motion_search_prune_agg = if allow_screen_content_tools {
                NO_PRUNING as i32
            } else {
                SIMPLE_AGG_LVL2 as i32
            };
            sf.intra_sf.disable_smooth_intra = 1;
            sf.intra_sf.intra_pruning_with_hog = 2;
            sf.intra_sf.prune_filter_intra_level = 1;
            sf.rd_sf.perform_coeff_opt = 3;
            sf.lpf_sf.prune_wiener_based_on_src_var = 1;
            sf.lpf_sf.prune_sgr_based_on_wiener = 1;
        }
        if speed >= 3 {
            sf.hl_sf.high_precision_mv_usage = CURRENT_Q as MV_PREC_LOGIC;
            sf.hl_sf.recode_loop = ALLOW_RECODE_KFARFGF as RECODE_LOOP_TYPE;
            sf.hl_sf.screen_detection_mode2_fast_detection = 1;
            sf.part_sf.less_rectangular_check_level = 2;
            sf.part_sf.simple_motion_search_prune_agg = SIMPLE_AGG_LVL3 as i32;
            sf.part_sf.prune_ext_part_using_split_info = 1;
            sf.mv_sf.full_pixel_search_level = 1;
            sf.mv_sf.search_method = DIAMOND as SEARCH_METHODS;
            sf.intra_sf.chroma_intra_pruning_with_hog = 2;
            sf.intra_sf.intra_pruning_with_hog = 3;
            sf.intra_sf.prune_palette_search_level = 2;
            sf.tx_sf.adaptive_txb_search_level = 2;
            sf.tx_sf.tx_type_search.use_skip_flag_prediction = 2;
            sf.tx_sf.use_rd_based_breakout_for_intra_tx_search = true;
            sf.lpf_sf.prune_sgr_based_on_wiener = if allow_screen_content_tools { 1 } else { 2 };
            sf.lpf_sf.disable_loop_restoration_chroma = 0;
            sf.lpf_sf.reduce_wiener_window_size = 1;
            sf.lpf_sf.prune_wiener_based_on_src_var = 2;
        }
        if speed >= 4 {
            sf.mv_sf.subpel_search_method = SUBPEL_TREE_PRUNED_MORE as SUBPEL_SEARCH_METHOD;
            sf.part_sf.simple_motion_search_prune_agg = SIMPLE_AGG_LVL4 as i32;
            sf.part_sf.simple_motion_search_reduce_search_steps = 4;
            sf.part_sf.prune_ext_part_using_split_info = 2;
            sf.part_sf.early_term_after_none_split = 1;
            sf.part_sf.ml_predict_breakout_level = 3;
            sf.intra_sf.prune_chroma_modes_using_luma_winner = 1;
            sf.mv_sf.simple_motion_subpel_force_stop = HALF_PEL as SUBPEL_FORCE_STOP;
            sf.tpl_sf.prune_starting_mv = 2;
            sf.tpl_sf.subpel_force_stop = HALF_PEL as SUBPEL_FORCE_STOP;
            sf.tpl_sf.search_method = FAST_BIGDIA as SEARCH_METHODS;
            sf.tx_sf.tx_type_search.winner_mode_tx_type_pruning = 2;
            sf.tx_sf.tx_type_search.fast_intra_tx_type_search = 2;
            sf.tx_sf.tx_type_search.prune_2d_txfm_mode = TX_TYPE_PRUNE_3 as TX_TYPE_PRUNE_MODE;
            sf.tx_sf.tx_type_search.prune_tx_type_est_rd = 1;
            sf.rd_sf.perform_coeff_opt = 5;
            sf.rd_sf.tx_domain_dist_thres_level = 3;
            sf.lpf_sf.lpf_pick = LPF_PICK_FROM_FULL_IMAGE_NON_DUAL as LPF_PICK_METHOD;
            sf.lpf_sf.cdef_pick_method = CDEF_FAST_SEARCH_LVL3;
            sf.mv_sf.reduce_search_range = 1;
            sf.mv_sf.hash_max_8x8_intrabc_blocks = 1;
            sf.winner_mode_sf.enable_winner_mode_for_coeff_opt = 1;
            sf.winner_mode_sf.enable_winner_mode_for_use_tx_domain_dist = 1;
            sf.winner_mode_sf.multi_winner_mode_type =
                MULTI_WINNER_MODE_DEFAULT as MULTI_WINNER_MODE_TYPE;
            sf.winner_mode_sf.enable_winner_mode_for_tx_size_srch = 1;
        }
        if speed >= 5 {
            sf.part_sf.simple_motion_search_prune_agg = SIMPLE_AGG_LVL5 as i32;
            sf.part_sf.ext_partition_eval_thresh = if allow_screen_content_tools {
                BLOCK_8X8
            } else {
                BLOCK_16X16
            };
            sf.part_sf.intra_cnn_based_part_prune_level =
                if allow_screen_content_tools { 1 } else { 2 };
            sf.intra_sf.chroma_intra_pruning_with_hog = 3;
            sf.lpf_sf.use_coarse_filter_level_search = 0;
            sf.lpf_sf.disable_wiener_filter = true;
            sf.lpf_sf.disable_sgr_filter = true;
            sf.mv_sf.prune_mesh_search = PRUNE_MESH_SEARCH_LVL_2;
            sf.winner_mode_sf.multi_winner_mode_type =
                MULTI_WINNER_MODE_FAST as MULTI_WINNER_MODE_TYPE;
        }
        if speed >= 6 {
            sf.intra_sf.prune_smooth_intra_mode_for_chroma = true;
            sf.intra_sf.prune_filter_intra_level = 2;
            sf.intra_sf.chroma_intra_pruning_with_hog = 4;
            sf.intra_sf.intra_pruning_with_hog = 4;
            sf.intra_sf.cfl_search_range = 1;
            sf.intra_sf.top_intra_model_count_allowed = 2;
            sf.intra_sf.adapt_top_model_rd_count_using_neighbors = 1;
            sf.intra_sf.prune_luma_odd_delta_angles_in_intra = 1;
            sf.part_sf.prune_rectangular_split_based_on_qidx =
                if allow_screen_content_tools { 0 } else { 2 };
            sf.part_sf.prune_rect_part_using_4x4_var_deviation = true;
            sf.part_sf.prune_rect_part_using_none_pred_mode = true;
            sf.part_sf.prune_sub_8x8_partition_level =
                if allow_screen_content_tools { 0 } else { 1 };
            sf.part_sf.prune_part4_search = 3;
            sf.part_sf.default_max_partition_size = BLOCK_32X32;
            sf.mv_sf.use_bsize_dependent_search_method = 3;
            sf.mv_sf.intrabc_search_level = 1;
            sf.tx_sf.tx_type_search.winner_mode_tx_type_pruning = 3;
            sf.tx_sf.tx_type_search.prune_tx_type_est_rd = 0;
            sf.tx_sf.prune_intra_tx_depths_using_nn = true;
            sf.rd_sf.perform_coeff_opt = 6;
            sf.rd_sf.tx_domain_dist_level = 3;
            sf.lpf_sf.cdef_pick_method = CDEF_FAST_SEARCH_LVL4;
            sf.lpf_sf.lpf_pick = LPF_PICK_FROM_Q as LPF_PICK_METHOD;
            sf.winner_mode_sf.multi_winner_mode_type =
                MULTI_WINNER_MODE_OFF as MULTI_WINNER_MODE_TYPE;
            sf.winner_mode_sf.prune_winner_mode_eval_level = 1;
            sf.winner_mode_sf.dc_blk_pred_level = 1;
        }
        if speed >= 7 {
            sf.part_sf.default_min_partition_size = BLOCK_8X8;
            sf.part_sf.partition_search_type = VAR_BASED_PARTITION as PARTITION_SEARCH_TYPE;
            sf.lpf_sf.cdef_pick_method = CDEF_PICK_FROM_Q;
            sf.rt_sf.mode_search_skip_flags |= FLAG_SKIP_INTRA_DIRMISMATCH as u32;
            sf.rt_sf.var_part_split_threshold_shift = 7;
        }
        if speed >= 8 {
            sf.rt_sf.hybrid_intra_pickmode = 2;
            sf.rt_sf.use_nonrd_pick_mode = 1;
            sf.rt_sf.nonrd_check_partition_merge_mode = 1;
            sf.rt_sf.var_part_split_threshold_shift = 8;
            sf.rt_sf.prune_palette_search_nonrd = 1;
            for i in 0..BLOCK_SIZES as usize {
                sf.rt_sf.intra_y_mode_bsize_mask_nrd[i] = if i >= BLOCK_32X32 as usize {
                    INTRA_DC as i32
                } else {
                    INTRA_DC_H_V as i32
                };
            }
        }
        if speed >= 9 {
            sf.inter_sf.coeff_cost_upd_level = INTERNAL_COST_UPD_SBROW;
            sf.inter_sf.mode_cost_upd_level = INTERNAL_COST_UPD_SBROW;
            sf.rt_sf.nonrd_check_partition_merge_mode = 0;
            sf.rt_sf.hybrid_intra_pickmode = 0;
            sf.rt_sf.var_part_split_threshold_shift = 7;
            sf.rt_sf.vbp_prune_16x16_split_using_min_max_sub_blk_var = true;
            sf.rt_sf.prune_h_pred_using_best_mode_so_far = true;
            sf.rt_sf.enable_intra_mode_pruning_using_neighbors = true;
            sf.rt_sf.prune_intra_mode_using_best_sad_so_far = true;
        }
        if sf.intra_sf.prune_chroma_modes_using_luma_winner != 0 {
            sf.intra_sf.chroma_intra_pruning_with_hog = 0;
        }
    }

    pub(crate) fn set_good_speed_features_lc_dec_framesize_dependent(
        width: i32,
        height: i32,
        update_type: FRAME_UPDATE_TYPE,
        boosted: bool,
        is_key_frame: bool,
        pyramid_level: u32,
        sf: &mut SPEED_FEATURES,
        speed: i32,
    ) {
        if !(1..=3).contains(&speed) {
            return;
        }
        let min_dim = width.min(height);
        let is_between_608p_and_1080p = (608..=1080).contains(&min_dim);
        let is_between_720p_and_1080p = (720..=1080).contains(&min_dim);
        let is_vertical_video = width < height;
        sf.interp_sf.use_more_sharp_interp = 0;
        let skip_lf = i32::from(
            update_type as i32 != OVERLAY_UPDATE as i32
                && update_type as i32 != INTNL_OVERLAY_UPDATE as i32
                && pyramid_level > 1,
        );
        if is_vertical_video && is_between_608p_and_1080p {
            let leaf_and_overlay_frames = update_type as i32 == LF_UPDATE as i32
                || update_type as i32 == OVERLAY_UPDATE as i32
                || update_type as i32 == INTNL_OVERLAY_UPDATE as i32;
            if leaf_and_overlay_frames {
                sf.gm_sf.gm_search_type = GM_DISABLE_SEARCH as GM_SEARCH_TYPE;
            }
            sf.gm_sf.gm_erroradv_tr_level = 1;
            sf.hl_sf.ref_frame_mvs_lvl = 2;
            sf.lpf_sf.adaptive_cdef_mode = 1;
            sf.lpf_sf.dual_sgr_penalty_level = if boosted { 1 } else { 3 };
            sf.lpf_sf.switchable_lr_with_bias_level = 1;
            sf.lpf_sf.skip_loop_filter_using_filt_error = skip_lf;
            sf.inter_sf.bias_warp_mode_rd_scale_pct = 2.5f32;
            sf.inter_sf.bias_obmc_mode_rd_scale_pct = 1.5f32;
            sf.inter_sf.bias_gm_mode_rd_scale_pct = 2.0f32;
            sf.part_sf.split_partition_penalty_level = if is_key_frame { 0 } else { 2 };
            if speed >= 2 {
                sf.part_sf.split_partition_penalty_level = if is_key_frame { 0 } else { 1 };
            }
        }
        if !is_vertical_video && is_between_720p_and_1080p {
            sf.gm_sf.gm_erroradv_tr_level = 2;
            sf.hl_sf.ref_frame_mvs_lvl = 1;
            sf.lpf_sf.adaptive_cdef_mode = 1;
            sf.lpf_sf.dual_sgr_penalty_level = if boosted { 1 } else { 3 };
            sf.lpf_sf.skip_loop_filter_using_filt_error = skip_lf;
            sf.inter_sf.bias_warp_mode_rd_scale_pct = 2.5f32;
            sf.inter_sf.bias_obmc_mode_rd_scale_pct = 1.5f32;
            sf.inter_sf.bias_gm_mode_rd_scale_pct = 2.0f32;
            sf.part_sf.split_partition_penalty_level = if is_key_frame { 0 } else { 2 };
            if speed >= 2 {
                sf.part_sf.split_partition_penalty_level = if is_key_frame { 0 } else { 1 };
            }
        }
    }

    pub(crate) fn set_good_speed_features_lc_dec_framesize_independent(
        update_type: FRAME_UPDATE_TYPE,
        sf: &mut SPEED_FEATURES,
        speed: i32,
    ) {
        if !(1..=3).contains(&speed) {
            return;
        }
        sf.interp_sf.use_more_sharp_interp = 0;
        sf.lpf_sf.adaptive_luma_loop_filter_skip = i32::from(
            update_type as i32 != OVERLAY_UPDATE as i32
                && update_type as i32 != INTNL_OVERLAY_UPDATE as i32,
        );
        if speed == 3 {
            sf.hl_sf.weighted_chroma_distortion = 1;
        }
    }

    pub(crate) struct GoodFramesizeDepInput {
        pub width: i32,
        pub height: i32,
        pub use_hbd: bool,
        pub boosted: bool,
        pub update_type: FRAME_UPDATE_TYPE,
        pub lc_update_type: FRAME_UPDATE_TYPE,
        pub is_intra_only: bool,
        pub pyramid_level: u32,
        pub allow_screen_content_tools: bool,
        pub under_shoot_pct: i32,
        pub over_shoot_pct: i32,
        pub enable_low_complexity_decode: bool,
        pub tuning: aom_tune_metric,
    }

    pub(crate) fn set_good_speed_feature_framesize_dependent(
        input: &GoodFramesizeDepInput,
        sf: &mut SPEED_FEATURES,
        speed: i32,
    ) {
        let min_dim = input.width.min(input.height);
        let is_480p_or_lesser = min_dim <= 480;
        let is_480p_or_larger = min_dim >= 480;
        let is_720p_or_larger = min_dim >= 720;
        let is_1080p_or_larger = min_dim >= 1080;
        let is_4k_or_larger = min_dim >= 2160;
        let boosted = input.boosted;
        let is_boosted_arf2_bwd_type =
            boosted || input.update_type as i32 == INTNL_ARF_UPDATE as i32;
        let is_lf_frame = input.update_type as i32 == LF_UPDATE as i32;
        let allow_sc = input.allow_screen_content_tools;

        if is_480p_or_larger {
            sf.part_sf.use_square_partition_only_threshold = BLOCK_128X128;
            sf.part_sf.auto_max_partition_based_on_simple_motion = if is_720p_or_larger {
                ADAPT_PRED as MAX_PART_PRED_MODE
            } else {
                RELAXED_PRED as MAX_PART_PRED_MODE
            };
        } else {
            sf.part_sf.use_square_partition_only_threshold = BLOCK_64X64;
            sf.part_sf.auto_max_partition_based_on_simple_motion =
                DIRECT_PRED as MAX_PART_PRED_MODE;
            if input.use_hbd {
                sf.tx_sf.prune_tx_size_level = 1;
            }
        }
        if is_4k_or_larger {
            sf.part_sf.default_min_partition_size = BLOCK_8X8;
        }
        if !is_720p_or_larger {
            sf.part_sf.ml_partition_search_breakout_thresh =
                [-1.0f32, 0.993307f32, 0.952574f32, 0.924142f32, 0.880797f32];
            sf.part_sf.ml_early_term_after_part_split_level = 1;
        }
        sf.part_sf.ml_partition_search_breakout_model_index = 0;
        if is_720p_or_larger {
            sf.mv_sf.use_downsampled_sad = 2;
        } else {
            let rate_tolerance = input.under_shoot_pct.min(input.over_shoot_pct);
            sf.hl_sf.recode_tolerance = 25 + (rate_tolerance >> 2);
        }

        if speed >= 1 {
            sf.part_sf.ml_4_partition_search_level_index = 1;
            sf.inter_sf.skip_newmv_in_drl = 1;
            sf.inter_sf.skip_cmp_using_top_cmp_avg_est_rd_lvl =
                if is_480p_or_lesser { 1 } else { 2 };
            sf.part_sf.use_square_partition_only_threshold = if is_720p_or_larger {
                BLOCK_128X128
            } else if is_480p_or_larger {
                BLOCK_64X64
            } else {
                BLOCK_32X32
            };
            if is_720p_or_larger {
                sf.part_sf.ml_partition_search_breakout_thresh = [
                    0.5f32,
                    0.5042595622791082f32,
                    0.5f32,
                    0.8378425823517456f32,
                    0.8047585616503903f32,
                ];
                sf.part_sf.ml_partition_search_breakout_model_index = 1;
            } else {
                sf.part_sf.ml_partition_search_breakout_thresh =
                    [-1.0f32, 0.952574f32, 0.952574f32, 0.924142f32, 0.880797f32];
            }
            sf.part_sf.ml_early_term_after_part_split_level = 2;
            sf.lpf_sf.cdef_pick_method = CDEF_FAST_SEARCH_LVL1;
        }
        if speed >= 2 {
            sf.part_sf.ml_4_partition_search_level_index = 2;
            sf.part_sf.use_square_partition_only_threshold = if is_720p_or_larger {
                BLOCK_64X64
            } else {
                BLOCK_32X32
            };
            if is_720p_or_larger {
                sf.part_sf.ml_partition_search_breakout_thresh = [
                    0.5f32,
                    0.5042595622791082f32,
                    0.5f32,
                    0.8378425823517456f32,
                    0.8047585616503903f32,
                ];
                sf.part_sf.ml_partition_search_breakout_model_index = 1;
                sf.part_sf.partition_search_breakout_dist_thr = 1i64 << 24;
                sf.part_sf.partition_search_breakout_rate_thr = 120;
                sf.inter_sf.prune_obmc_prob_thresh = 16;
                sf.inter_sf.limit_inter_mode_cands = i32::from(is_lf_frame);
            } else {
                sf.part_sf.partition_search_breakout_dist_thr = 1i64 << 22;
                sf.part_sf.partition_search_breakout_rate_thr = 100;
                sf.inter_sf.prune_obmc_prob_thresh = 8;
                sf.inter_sf.limit_inter_mode_cands = if is_lf_frame { 2 } else { 0 };
            }
            sf.inter_sf.disable_interintra_wedge_var_thresh =
                if is_480p_or_larger { 100 } else { u32::MAX };
            if is_480p_or_lesser {
                sf.inter_sf.skip_ext_comp_nearmv_mode = 1;
            }
            sf.inter_sf.skip_cmp_using_top_cmp_avg_est_rd_lvl = 3;
            if is_480p_or_larger {
                sf.tx_sf.tx_type_search.prune_tx_type_using_stats = 1;
                if input.use_hbd {
                    sf.tx_sf.prune_tx_size_level = 2;
                }
            } else {
                if input.use_hbd {
                    sf.tx_sf.prune_tx_size_level = 3;
                }
                sf.tx_sf.tx_type_search.winner_mode_tx_type_pruning = i32::from(!boosted);
                sf.winner_mode_sf.enable_winner_mode_for_tx_size_srch = i32::from(!boosted);
            }
            if !is_720p_or_larger {
                sf.mv_sf.disable_second_mv = 1;
                sf.mv_sf.auto_mv_step_size = 2;
                sf.hl_sf.recode_tolerance = 50;
                sf.inter_sf.disable_interinter_wedge_newmv_search =
                    i32::from(!is_boosted_arf2_bwd_type);
                sf.inter_sf.enable_fast_wedge_mask_search = 1;
            } else {
                sf.mv_sf.disable_second_mv = if boosted { 0 } else { 2 };
                sf.mv_sf.auto_mv_step_size = 1;
            }
        }
        if speed >= 3 {
            sf.inter_sf.enable_fast_wedge_mask_search = 1;
            sf.inter_sf.skip_newmv_in_drl = 2;
            sf.inter_sf.skip_ext_comp_nearmv_mode = 1;
            sf.inter_sf.limit_inter_mode_cands = if is_lf_frame { 3 } else { 0 };
            sf.inter_sf.disable_interinter_wedge_newmv_search = i32::from(!boosted);
            sf.tx_sf.tx_type_search.winner_mode_tx_type_pruning = 1;
            sf.winner_mode_sf.enable_winner_mode_for_tx_size_srch = i32::from(!input.is_intra_only);
            sf.part_sf.ml_early_term_after_part_split_level = 0;
            if is_720p_or_larger {
                sf.part_sf.ml_partition_search_breakout_thresh.fill(-1.0f32);
                sf.part_sf.ml_partition_search_breakout_model_index = 0;
            }
            sf.part_sf.ml_4_partition_search_level_index = 3;
            if is_720p_or_larger {
                sf.part_sf.partition_search_breakout_dist_thr = 1i64 << 25;
                sf.part_sf.partition_search_breakout_rate_thr = 200;
                sf.part_sf.skip_non_sq_part_based_on_none = if is_lf_frame { 2 } else { 0 };
                sf.intra_sf.skip_intra_in_interframe = if boosted { 1 } else { 2 };
                sf.inter_sf.disable_interinter_wedge_var_thresh = 100;
                sf.inter_sf.skip_interinter_wedge_search_based_on_mse = 1;
                sf.inter_sf.limit_txfm_eval_per_mode = i32::from(!boosted);
            } else {
                sf.part_sf.max_intra_bsize = BLOCK_32X32;
                sf.part_sf.partition_search_breakout_dist_thr = 1i64 << 23;
                sf.part_sf.partition_search_breakout_rate_thr = 120;
                sf.part_sf.skip_non_sq_part_based_on_none = i32::from(is_lf_frame);
                sf.intra_sf.skip_intra_in_interframe = if boosted { 1 } else { 3 };
                sf.inter_sf.disable_interinter_wedge_var_thresh = u32::MAX;
                sf.inter_sf.limit_txfm_eval_per_mode = if boosted { 0 } else { 2 };
                sf.lpf_sf.cdef_pick_method = CDEF_FAST_SEARCH_LVL2;
            }
            if input.use_hbd {
                sf.tx_sf.prune_tx_size_level = 3;
            }
            sf.part_sf.early_term_after_none_split = i32::from(is_480p_or_larger);
            sf.inter_sf.prune_comp_ref_frames = i32::from(!is_480p_or_lesser);
            sf.inter_sf.disable_interintra_wedge_var_thresh = u32::MAX;
        }
        if speed >= 4 {
            sf.tx_sf.tx_type_search.winner_mode_tx_type_pruning = 2;
            sf.winner_mode_sf.enable_winner_mode_for_tx_size_srch = 1;
            sf.part_sf.partition_search_breakout_dist_thr = if is_720p_or_larger {
                1i64 << 26
            } else {
                1i64 << 24
            };
            sf.part_sf.early_term_after_none_split = 1;
            if is_480p_or_larger {
                sf.tx_sf.tx_type_search.prune_tx_type_using_stats = 2;
            } else {
                sf.mv_sf.skip_fullpel_search_using_startmv_refmv = i32::from(!boosted);
            }
            sf.inter_sf.disable_interinter_wedge_var_thresh = u32::MAX;
            sf.inter_sf.prune_obmc_prob_thresh = i32::MAX;
            sf.inter_sf.limit_txfm_eval_per_mode = if boosted { 0 } else { 2 };
            if is_480p_or_lesser {
                sf.inter_sf.skip_newmv_in_drl = 3;
            }
            if is_720p_or_larger {
                sf.inter_sf.prune_comp_ref_frames = 2;
                sf.hl_sf.recode_tolerance = 32;
            } else {
                if is_480p_or_larger {
                    sf.inter_sf.prune_comp_ref_frames =
                        if is_boosted_arf2_bwd_type { 0 } else { 2 };
                }
                sf.hl_sf.recode_tolerance = 55;
            }
            sf.intra_sf.skip_intra_in_interframe = 4;
            sf.lpf_sf.cdef_pick_method = CDEF_FAST_SEARCH_LVL3;
        }
        if speed >= 5 {
            if is_720p_or_larger {
                sf.inter_sf.prune_warped_prob_thresh = 16;
                sf.hl_sf.recode_tolerance = 40;
            } else if is_480p_or_larger {
                sf.inter_sf.prune_warped_prob_thresh = 8;
            }
            sf.inter_sf.skip_newmv_in_drl = 4;
            sf.inter_sf.prune_comp_ref_frames = 2;
            sf.mv_sf.skip_fullpel_search_using_startmv_refmv = i32::from(!boosted);
            if !is_720p_or_larger {
                sf.inter_sf.mv_cost_upd_level = INTERNAL_COST_UPD_SBROW_SET;
                sf.inter_sf.prune_nearest_near_mv_using_refmv_weight =
                    i32::from(!(boosted || allow_sc));
                sf.mv_sf.use_downsampled_sad = 1;
            }
            if !is_480p_or_larger {
                sf.part_sf.partition_search_breakout_dist_thr = 1i64 << 26;
            }
            sf.inter_sf.prune_nearmv_using_neighbors = if is_480p_or_lesser {
                PRUNE_NEARMV_LEVEL1 as PRUNE_NEARMV_LEVEL
            } else {
                PRUNE_NEARMV_LEVEL2 as PRUNE_NEARMV_LEVEL
            };
            if is_720p_or_larger {
                sf.part_sf.ext_part_eval_based_on_cur_best =
                    i32::from(!(allow_sc || input.is_intra_only));
                sf.part_sf.auto_max_partition_based_on_simple_motion =
                    NOT_IN_USE as MAX_PART_PRED_MODE;
            }
            if is_480p_or_larger {
                sf.tpl_sf.reduce_num_frames = 1;
            }
        }
        if speed >= 6 {
            sf.tx_sf.tx_type_search.winner_mode_tx_type_pruning = 4;
            sf.inter_sf.prune_nearmv_using_neighbors = PRUNE_NEARMV_LEVEL3 as PRUNE_NEARMV_LEVEL;
            sf.inter_sf.prune_comp_ref_frames = 3;
            sf.inter_sf.prune_nearest_near_mv_using_refmv_weight =
                i32::from(!(boosted || allow_sc));
            sf.mv_sf.skip_fullpel_search_using_startmv_refmv = if boosted { 0 } else { 2 };
            if is_480p_or_larger && !is_720p_or_larger {
                sf.part_sf.auto_max_partition_based_on_simple_motion =
                    DIRECT_PRED as MAX_PART_PRED_MODE;
            }
            if is_480p_or_larger {
                sf.hl_sf.allow_sub_blk_me_in_tf = 1;
            }
            if is_1080p_or_larger {
                sf.part_sf.default_min_partition_size = BLOCK_8X8;
            }
            if is_720p_or_larger {
                sf.inter_sf.disable_masked_comp = 1;
                sf.part_sf.use_square_partition_only_threshold = BLOCK_32X32;
                sf.part_sf.partition_search_breakout_dist_thr = 1i64 << 28;
                sf.inter_sf.prune_ref_mv_idx_search = 2;
                sf.mv_sf.use_bsize_dependent_search_method = 1;
            } else {
                sf.inter_sf.coeff_cost_upd_level = INTERNAL_COST_UPD_SBROW;
                sf.inter_sf.mode_cost_upd_level = INTERNAL_COST_UPD_SBROW;
                sf.part_sf.use_square_partition_only_threshold = BLOCK_16X16;
                sf.part_sf.partition_search_breakout_dist_thr = 1i64 << 26;
                sf.inter_sf.prune_ref_mv_idx_search = 1;
                sf.mv_sf.use_bsize_dependent_search_method = 2;
                sf.tx_sf.tx_type_search.fast_inter_tx_type_prob_thresh =
                    if is_boosted_arf2_bwd_type { 450 } else { 150 };
            }
            sf.lpf_sf.cdef_pick_method = CDEF_FAST_SEARCH_LVL4;
            sf.hl_sf.recode_tolerance = 55;
        }
        if input.enable_low_complexity_decode {
            set_good_speed_features_lc_dec_framesize_dependent(
                input.width,
                input.height,
                input.lc_update_type,
                boosted,
                input.is_intra_only,
                input.pyramid_level,
                sf,
                speed,
            );
        }
        if input.tuning as u32 == AOM_TUNE_IQ as u32
            || input.tuning as u32 == AOM_TUNE_SSIMULACRA2 as u32
        {
            sf.intra_sf.skip_intra_in_interframe = 0;
        }
    }

    pub(crate) struct GoodFramesizeIndepInput {
        pub boosted: bool,
        pub update_type: FRAME_UPDATE_TYPE,
        pub lc_update_type: FRAME_UPDATE_TYPE,
        pub frame_type: FRAME_TYPE,
        pub is_intra_only: bool,
        pub allow_screen_content_tools: bool,
        pub use_hbd: bool,
        pub enable_large_scale_tile: bool,
        pub sharpness: i32,
        pub is_graphics_or_sc: bool,
        pub enable_low_complexity_decode: bool,
        pub tuning: aom_tune_metric,
    }

    pub(crate) fn set_good_speed_features_framesize_independent(
        input: &GoodFramesizeIndepInput,
        sf: &mut SPEED_FEATURES,
        speed: i32,
    ) {
        let boosted = input.boosted;
        let is_boosted_arf2_bwd_type =
            boosted || input.update_type as i32 == INTNL_ARF_UPDATE as i32;
        let is_inter_frame = input.frame_type as i32 == INTER_FRAME as i32;
        let allow_sc = input.allow_screen_content_tools;

        if !input.enable_large_scale_tile {
            sf.hl_sf.high_precision_mv_usage = LAST_MV_DATA as MV_PREC_LOGIC;
        }
        sf.gm_sf.gm_search_type = if boosted {
            GM_REDUCED_REF_SEARCH_SKIP_L2_L3_ARF2 as GM_SEARCH_TYPE
        } else {
            GM_SEARCH_CLOSEST_REFS_ONLY as GM_SEARCH_TYPE
        };
        sf.gm_sf.prune_ref_frame_for_gm_search = i32::from(!boosted);
        sf.gm_sf.disable_gm_search_based_on_stats = 1;
        sf.part_sf.ml_prune_partition = 1;
        sf.part_sf.prune_ext_partition_types_search_level = 1;
        sf.part_sf.prune_part4_search = 2;
        sf.part_sf.simple_motion_search_prune_rect = 1;
        sf.part_sf.ml_predict_breakout_level = if input.use_hbd { 1 } else { 3 };
        sf.part_sf.reuse_prev_rd_results_for_part_ab = 1;
        sf.part_sf.use_best_rd_for_pruning = 1;
        sf.part_sf.simple_motion_search_prune_agg = if allow_sc {
            NO_PRUNING as i32
        } else {
            SIMPLE_AGG_LVL0 as i32
        };
        sf.inter_sf.inter_mode_rd_model_estimation = i32::from(input.sharpness == 0);
        sf.inter_sf.model_based_post_interp_filter_breakout = 1;
        sf.inter_sf.prune_compound_using_single_ref = 1;
        sf.inter_sf.prune_mode_search_simple_translation = 1;
        sf.inter_sf.prune_ref_frame_for_rect_partitions = if boosted || allow_sc {
            0
        } else if is_boosted_arf2_bwd_type {
            1
        } else {
            2
        };
        sf.inter_sf.reduce_inter_modes = if boosted { 1 } else { 2 };
        sf.inter_sf.selective_ref_frame = 1;
        sf.inter_sf.use_dist_wtd_comp_flag = DIST_WTD_COMP_SKIP_MV_SEARCH as DIST_WTD_COMP_FLAG;
        sf.inter_sf.enable_fast_compound_mode_search = 1;
        sf.inter_sf.prune_inter_modes_based_on_tpl = 1;
        sf.interp_sf.use_fast_interpolation_filter_search = 1;
        sf.interp_sf.disable_dual_filter = 1;
        sf.interp_sf.use_more_sharp_interp = i32::from(!boosted);
        sf.intra_sf.intra_pruning_with_hog = 1;
        sf.tx_sf.adaptive_txb_search_level = 1;
        sf.tx_sf.intra_tx_size_search_init_depth_sqr = 1;
        sf.tx_sf.model_based_prune_tx_search_level = 1;
        sf.tx_sf.tx_type_search.use_reduced_intra_txset = 1;
        sf.tpl_sf.search_method = NSTEP_8PT as SEARCH_METHODS;
        sf.rt_sf.use_nonrd_pick_mode = 0;
        sf.rt_sf.discount_color_cost = 0;
        sf.rt_sf.use_real_time_ref_set = 0;
        sf.mv_sf.exhaustive_searches_thresh = if input.is_graphics_or_sc {
            1 << 20
        } else {
            1 << 25
        };
        sf.mv_sf.disable_extensive_joint_motion_search = 1;
        sf.rd_sf.perform_coeff_opt = 1;
        sf.hl_sf.superres_auto_search_type = SUPERRES_AUTO_DUAL as SUPERRES_AUTO_SEARCH_TYPE;
        sf.lpf_sf.reduce_wiener_window_size = 1;

        if speed >= 1 {
            sf.hl_sf.adjust_num_frames_for_arf_filtering = i32::from(!allow_sc);
            sf.part_sf.intra_cnn_based_part_prune_level = if allow_sc { 0 } else { 2 };
            sf.part_sf.simple_motion_search_prune_agg = if allow_sc {
                NO_PRUNING as i32
            } else {
                SIMPLE_AGG_LVL1 as i32
            };
            sf.part_sf.simple_motion_search_early_term_none = 1;
            sf.part_sf.simple_motion_search_split = if allow_sc { 1 } else { 2 };
            sf.part_sf.ml_predict_breakout_level = if input.use_hbd { 2 } else { 3 };
            sf.part_sf.prune_h_or_v_4part_using_sms_info = !boosted;
            sf.mv_sf.exhaustive_searches_thresh <<= 1;
            sf.mv_sf.obmc_full_pixel_search_level = 1;
            sf.mv_sf.use_accurate_subpel_search = USE_4_TAPS as SUBPEL_SEARCH_TYPE;
            sf.inter_sf.prune_comp_search_by_single_result = if boosted { 2 } else { 1 };
            sf.inter_sf.prune_comp_type_by_comp_avg = 1;
            sf.inter_sf.prune_comp_type_by_model_rd = i32::from(!boosted);
            sf.inter_sf.prune_ref_frame_for_rect_partitions = if input.is_intra_only || allow_sc {
                0
            } else if boosted {
                1
            } else {
                2
            };
            sf.inter_sf.reduce_inter_modes = if boosted { 1 } else { 3 };
            sf.inter_sf.reuse_inter_intra_mode = 1;
            sf.inter_sf.selective_ref_frame = 2;
            sf.inter_sf.skip_arf_compound = 1;
            sf.inter_sf.prune_comp_using_best_single_mode_ref = 2;
            sf.inter_sf.use_dist_wtd_comp_flag = DIST_WTD_COMP_DISABLED as DIST_WTD_COMP_FLAG;
            sf.inter_sf.enable_comp_wedge_search_using_model_rd = 1;
            sf.interp_sf.use_interp_filter = 1;
            sf.interp_sf.skip_model_rd_uv = 1;
            sf.intra_sf.prune_palette_search_level = 1;
            sf.tx_sf.adaptive_txb_search_level = 2;
            sf.tx_sf.inter_tx_size_search_init_depth_rect = 1;
            sf.tx_sf.inter_tx_size_search_init_depth_sqr = 1;
            sf.tx_sf.intra_tx_size_search_init_depth_rect = 1;
            sf.tx_sf.model_based_prune_tx_search_level = 0;
            sf.tx_sf.tx_type_search.ml_tx_split_thresh = 4000;
            sf.tx_sf.tx_type_search.prune_2d_txfm_mode = TX_TYPE_PRUNE_2 as TX_TYPE_PRUNE_MODE;
            sf.tx_sf.tx_type_search.skip_tx_search = 1;
            sf.tx_sf.prune_inter_tx_split_rd_eval_lvl = 1;
            sf.rd_sf.perform_coeff_opt = if boosted { 2 } else { 3 };
            sf.rd_sf.tx_domain_dist_level = if boosted { 1 } else { 2 };
            sf.rd_sf.tx_domain_dist_thres_level = 1;
            sf.lpf_sf.dual_sgr_penalty_level = 1;
            sf.lpf_sf.enable_sgr_ep_pruning = 1;
            sf.tpl_sf.skip_alike_starting_mv = 1;
        }
        if speed >= 2 {
            sf.hl_sf.recode_loop = ALLOW_RECODE_KFARFGF as RECODE_LOOP_TYPE;
            sf.part_sf.simple_motion_search_prune_agg = if allow_sc {
                NO_PRUNING as i32
            } else {
                SIMPLE_AGG_LVL2 as i32
            };
            sf.fp_sf.skip_motion_search_threshold = 25;
            sf.gm_sf.num_refinement_steps = 2;
            sf.part_sf.reuse_best_prediction_for_part_ab = i32::from(!input.is_intra_only);
            sf.mv_sf.simple_motion_subpel_force_stop = QUARTER_PEL as SUBPEL_FORCE_STOP;
            sf.mv_sf.subpel_iters_per_step = 1;
            sf.mv_sf.reduce_search_range = 1;
            sf.inter_sf.adaptive_rd_thresh = 1;
            sf.inter_sf.disable_interinter_wedge_var_thresh = 100;
            sf.inter_sf.fast_interintra_wedge_search = 1;
            sf.inter_sf.prune_comp_search_by_single_result = if boosted { 4 } else { 1 };
            sf.inter_sf.prune_ext_comp_using_neighbors = 1;
            sf.inter_sf.prune_comp_type_by_comp_avg = 2;
            sf.inter_sf.selective_ref_frame = 3;
            sf.inter_sf.reuse_mask_search_results = 1;
            set_txfm_rd_gate_level(&mut sf.inter_sf.txfm_rd_gate_level, i32::from(!boosted));
            sf.inter_sf.inter_mode_txfm_breakout = i32::from(!boosted);
            sf.inter_sf.alt_ref_search_fp = 1;
            sf.inter_sf.prune_single_ref = if boosted { 1 } else { 2 };
            sf.interp_sf.adaptive_interp_filter_search = 1;
            sf.intra_sf.intra_pruning_with_hog = 2;
            sf.intra_sf.skip_intra_in_interframe = if is_inter_frame { 2 } else { 1 };
            sf.intra_sf.skip_filter_intra_in_inter_frames = 1;
            sf.tpl_sf.prune_starting_mv = 1;
            sf.tpl_sf.search_method = DIAMOND as SEARCH_METHODS;
            sf.rd_sf.perform_coeff_opt = if is_boosted_arf2_bwd_type { 3 } else { 4 };
            sf.rd_sf.use_mb_rd_hash = 1;
            sf.lpf_sf.prune_wiener_based_on_src_var = 1;
            sf.lpf_sf.prune_sgr_based_on_wiener = 1;
            sf.lpf_sf.disable_loop_restoration_chroma = i32::from(!boosted);
            sf.tpl_sf.allow_compound_pred = 0;
            sf.tpl_sf.prune_ref_frames_in_tpl = 1;
            sf.tx_sf.prune_inter_tx_split_rd_eval_lvl = 2;
        }
        if speed >= 3 {
            sf.hl_sf.high_precision_mv_usage = CURRENT_Q as MV_PREC_LOGIC;
            sf.hl_sf.weight_calc_level_in_tf = 1;
            sf.gm_sf.prune_ref_frame_for_gm_search = 1;
            sf.gm_sf.prune_zero_mv_with_sse = 1;
            sf.gm_sf.num_refinement_steps = 0;
            sf.part_sf.simple_motion_search_prune_agg = if allow_sc {
                SIMPLE_AGG_LVL0 as i32
            } else if boosted {
                SIMPLE_AGG_LVL3 as i32
            } else {
                QIDX_BASED_AGG_LVL1 as i32
            };
            sf.part_sf.prune_ext_part_using_split_info = 1;
            sf.part_sf.simple_motion_search_rect_split = 1;
            sf.part_sf.prune_h_or_v_4part_using_sms_info = true;
            sf.mv_sf.subpel_search_method = SUBPEL_TREE_PRUNED as SUBPEL_SEARCH_METHOD;
            sf.mv_sf.search_method = DIAMOND as SEARCH_METHODS;
            sf.mv_sf.disable_second_mv = 2;
            sf.mv_sf.prune_mesh_search = PRUNE_MESH_SEARCH_LVL_1;
            sf.mv_sf.use_intrabc = 0;
            sf.inter_sf.disable_interinter_wedge_newmv_search = i32::from(!boosted);
            sf.inter_sf.mv_cost_upd_level = INTERNAL_COST_UPD_SBROW;
            sf.inter_sf.disable_onesided_comp = 1;
            sf.inter_sf.disable_interintra_wedge_var_thresh = u32::MAX;
            sf.inter_sf.perform_best_rd_based_gating_for_chroma = 1;
            sf.inter_sf.prune_inter_modes_based_on_tpl = if boosted { 1 } else { 2 };
            sf.inter_sf.prune_comp_search_by_single_result = if boosted { 4 } else { 2 };
            sf.inter_sf.selective_ref_frame = 5;
            sf.inter_sf.reuse_compound_type_decision = 1;
            set_txfm_rd_gate_level(
                &mut sf.inter_sf.txfm_rd_gate_level,
                if boosted {
                    0
                } else if is_boosted_arf2_bwd_type {
                    1
                } else {
                    2
                },
            );
            sf.inter_sf.inter_mode_txfm_breakout = if boosted { 0 } else { 2 };
            sf.inter_sf.prune_single_ref = 2;
            sf.interp_sf.adaptive_interp_filter_search = 2;
            sf.intra_sf.chroma_intra_pruning_with_hog = 2;
            sf.intra_sf.intra_pruning_with_hog = 3;
            sf.intra_sf.prune_palette_search_level = 2;
            sf.intra_sf.top_intra_model_count_allowed = 2;
            sf.tpl_sf.prune_starting_mv = 2;
            sf.tpl_sf.skip_alike_starting_mv = 2;
            sf.tpl_sf.prune_intra_modes = 1;
            sf.tpl_sf.reduce_first_step_size = 6;
            sf.tpl_sf.subpel_force_stop = QUARTER_PEL as SUBPEL_FORCE_STOP;
            sf.tx_sf.adaptive_txb_search_level = if boosted { 2 } else { 3 };
            sf.tx_sf.tx_type_search.use_skip_flag_prediction = 2;
            sf.tx_sf.tx_type_search.prune_2d_txfm_mode = TX_TYPE_PRUNE_3 as TX_TYPE_PRUNE_MODE;
            sf.winner_mode_sf.enable_winner_mode_for_coeff_opt = 1;
            sf.winner_mode_sf.enable_winner_mode_for_use_tx_domain_dist = 1;
            sf.winner_mode_sf.motion_mode_for_winner_cand = if boosted {
                0
            } else if input.update_type as i32 == INTNL_ARF_UPDATE as i32 {
                1
            } else {
                2
            };
            sf.winner_mode_sf.prune_winner_mode_eval_level = if boosted { 0 } else { 4 };
            sf.lpf_sf.prune_sgr_based_on_wiener = if allow_sc { 1 } else { 2 };
            sf.lpf_sf.prune_wiener_based_on_src_var = 2;
            sf.lpf_sf.use_coarse_filter_level_search = i32::from(!input.is_intra_only);
            sf.lpf_sf.use_downsampled_wiener_stats = 1;
        }
        if speed >= 4 {
            sf.mv_sf.subpel_search_method = SUBPEL_TREE_PRUNED_MORE as SUBPEL_SEARCH_METHOD;
            sf.gm_sf.prune_zero_mv_with_sse = 2;
            sf.gm_sf.downsample_level = 1;
            sf.part_sf.simple_motion_search_prune_agg = if allow_sc {
                SIMPLE_AGG_LVL0 as i32
            } else {
                SIMPLE_AGG_LVL4 as i32
            };
            sf.part_sf.simple_motion_search_reduce_search_steps = 4;
            sf.part_sf.prune_ext_part_using_split_info = 2;
            sf.part_sf.ml_predict_breakout_level = 3;
            sf.part_sf.prune_rectangular_split_based_on_qidx =
                i32::from(!(allow_sc || input.is_intra_only));
            sf.inter_sf.alt_ref_search_fp = 2;
            sf.inter_sf.txfm_rd_gate_level[TX_SEARCH_DEFAULT as usize] =
                if boosted { 0 } else { 3 };
            sf.inter_sf.txfm_rd_gate_level[TX_SEARCH_MOTION_MODE as usize] =
                if boosted { 0 } else { 5 };
            sf.inter_sf.txfm_rd_gate_level[TX_SEARCH_COMP_TYPE_MODE as usize] =
                if boosted { 0 } else { 3 };
            sf.inter_sf.prune_inter_modes_based_on_tpl = if boosted { 1 } else { 3 };
            sf.inter_sf.prune_ext_comp_using_neighbors = 2;
            sf.inter_sf.prune_obmc_prob_thresh = i32::MAX;
            sf.inter_sf.disable_interinter_wedge_var_thresh = u32::MAX;
            sf.interp_sf.cb_pred_filter_search = 1;
            sf.interp_sf.skip_sharp_interp_filter_search = 1;
            sf.interp_sf.use_interp_filter = 2;
            sf.interp_sf.use_more_sharp_interp = 0;
            sf.intra_sf.intra_uv_mode_mask[TX_16X16 as usize] = UV_INTRA_DC_H_V_CFL as i32;
            sf.intra_sf.intra_uv_mode_mask[TX_32X32 as usize] = UV_INTRA_DC_H_V_CFL as i32;
            sf.intra_sf.intra_uv_mode_mask[TX_64X64 as usize] = UV_INTRA_DC_H_V_CFL as i32;
            sf.intra_sf.skip_intra_in_interframe = 4;
            sf.mv_sf.simple_motion_subpel_force_stop = HALF_PEL as SUBPEL_FORCE_STOP;
            sf.mv_sf.prune_mesh_search = PRUNE_MESH_SEARCH_LVL_2;
            sf.tpl_sf.subpel_force_stop = HALF_PEL as SUBPEL_FORCE_STOP;
            sf.tpl_sf.search_method = FAST_BIGDIA as SEARCH_METHODS;
            sf.tpl_sf.use_sad_for_mode_decision = 1;
            sf.tx_sf.tx_type_search.fast_intra_tx_type_search = 1;
            sf.rd_sf.perform_coeff_opt = if is_boosted_arf2_bwd_type { 5 } else { 7 };
            sf.winner_mode_sf.multi_winner_mode_type = if input.is_intra_only {
                MULTI_WINNER_MODE_DEFAULT as MULTI_WINNER_MODE_TYPE
            } else {
                MULTI_WINNER_MODE_OFF as MULTI_WINNER_MODE_TYPE
            };
            sf.winner_mode_sf.dc_blk_pred_level = if boosted { 0 } else { 2 };
            sf.lpf_sf.lpf_pick = LPF_PICK_FROM_FULL_IMAGE_NON_DUAL as LPF_PICK_METHOD;
        }
        if speed >= 5 {
            sf.hl_sf.adjust_num_frames_for_arf_filtering = if allow_sc { 0 } else { 2 };
            sf.fp_sf.reduce_mv_step_param = 4;
            sf.part_sf.simple_motion_search_prune_agg = if allow_sc {
                SIMPLE_AGG_LVL0 as i32
            } else {
                SIMPLE_AGG_LVL5 as i32
            };
            sf.part_sf.ext_partition_eval_thresh = if allow_sc { BLOCK_8X8 } else { BLOCK_16X16 };
            sf.part_sf.prune_sub_8x8_partition_level = if allow_sc { 1 } else { 2 };
            sf.mv_sf.warp_search_method = WARP_SEARCH_DIAMOND as WARP_SEARCH_METHOD;
            sf.inter_sf.prune_inter_modes_if_skippable = 1;
            sf.inter_sf.prune_single_ref = if is_boosted_arf2_bwd_type { 0 } else { 3 };
            sf.inter_sf.txfm_rd_gate_level[TX_SEARCH_DEFAULT as usize] =
                if boosted { 0 } else { 4 };
            sf.inter_sf.txfm_rd_gate_level[TX_SEARCH_COMP_TYPE_MODE as usize] =
                if boosted { 0 } else { 5 };
            sf.inter_sf.enable_fast_compound_mode_search = 2;
            sf.interp_sf.skip_interp_filter_search = i32::from(!boosted);
            sf.intra_sf.chroma_intra_pruning_with_hog = 3;
            sf.intra_sf.disable_smooth_intra = 1;
            sf.winner_mode_sf.multi_winner_mode_type = if input.is_intra_only {
                MULTI_WINNER_MODE_FAST as MULTI_WINNER_MODE_TYPE
            } else {
                MULTI_WINNER_MODE_OFF as MULTI_WINNER_MODE_TYPE
            };
            sf.lpf_sf.enable_sgr_ep_pruning = 2;
            sf.lpf_sf.disable_wiener_coeff_refine_search = true;
            sf.tpl_sf.prune_starting_mv = 3;
            sf.tpl_sf.use_y_only_rate_distortion = 1;
            sf.tpl_sf.subpel_force_stop = FULL_PEL as SUBPEL_FORCE_STOP;
            sf.tpl_sf.gop_length_decision_method = 2;
            sf.tpl_sf.use_sad_for_mode_decision = 2;
            sf.winner_mode_sf.dc_blk_pred_level = 2;
            sf.fp_sf.disable_recon = 1;
        }
        if speed >= 6 {
            sf.hl_sf.disable_extra_sc_testing = 1;
            sf.hl_sf.second_alt_ref_filtering = 0;
            sf.gm_sf.downsample_level = 2;
            sf.inter_sf.prune_inter_modes_based_on_tpl = if boosted { 1 } else { 4 };
            sf.inter_sf.selective_ref_frame = 6;
            sf.inter_sf.prune_single_ref = if is_boosted_arf2_bwd_type { 0 } else { 4 };
            sf.inter_sf.prune_ext_comp_using_neighbors = 3;
            sf.intra_sf.chroma_intra_pruning_with_hog = 4;
            sf.intra_sf.intra_pruning_with_hog = 4;
            sf.intra_sf.intra_uv_mode_mask[TX_32X32 as usize] = UV_INTRA_DC as i32;
            sf.intra_sf.intra_uv_mode_mask[TX_64X64 as usize] = UV_INTRA_DC as i32;
            sf.intra_sf.intra_y_mode_mask[TX_32X32 as usize] = INTRA_DC as i32;
            sf.intra_sf.intra_y_mode_mask[TX_64X64 as usize] = INTRA_DC as i32;
            sf.intra_sf.early_term_chroma_palette_size_search = 1;
            sf.part_sf.prune_rectangular_split_based_on_qidx =
                if boosted || allow_sc { 0 } else { 2 };
            sf.part_sf.prune_part4_search = 3;
            sf.mv_sf.simple_motion_subpel_force_stop = FULL_PEL as SUBPEL_FORCE_STOP;
            sf.tpl_sf.gop_length_decision_method = 3;
            sf.rd_sf.perform_coeff_opt = if is_boosted_arf2_bwd_type { 6 } else { 8 };
            sf.winner_mode_sf.dc_blk_pred_level = 3;
            sf.winner_mode_sf.multi_winner_mode_type =
                MULTI_WINNER_MODE_OFF as MULTI_WINNER_MODE_TYPE;
            sf.fp_sf.skip_zeromv_motion_search = 1;
        }
        if input.enable_low_complexity_decode {
            set_good_speed_features_lc_dec_framesize_independent(input.lc_update_type, sf, speed);
        }
        if input.sharpness == 3 {
            sf.tx_sf.adaptive_txb_search_level = 0;
            sf.tx_sf.tx_type_search.use_skip_flag_prediction = 0;
        }
        if input.tuning as u32 == AOM_TUNE_IQ as u32
            || input.tuning as u32 == AOM_TUNE_SSIMULACRA2 as u32
        {
            sf.intra_sf.skip_intra_in_interframe = 0;
            sf.inter_sf.inter_mode_rd_model_estimation = 0;
            sf.mv_sf.use_intrabc = 1;
            if sf.intra_sf.intra_pruning_with_hog > 3 {
                sf.intra_sf.intra_pruning_with_hog = 3;
            }
            if sf.intra_sf.chroma_intra_pruning_with_hog > 3 {
                sf.intra_sf.chroma_intra_pruning_with_hog = 3;
            }
        }
    }

    pub(crate) struct RtFramesizeDepInput {
        pub width: i32,
        pub height: i32,
        pub frm_dim_width: i32,
        pub frm_dim_height: i32,
        pub boosted: bool,
        pub is_intra_only: bool,
        pub rtc_external_ratectrl: i32,
        pub use_hbd: bool,
        pub aq_mode: AQ_MODE,
        pub use_svc: i32,
        pub content: aom_tune_content,
        pub set_ref_frame_config: i32,
        pub non_reference_frame: i32,
        pub bias_recovery_frame: bool,
        pub ref_frame_comp: [i32; 3],
        pub ref_golden: i32,
        pub ref_last2: i32,
        pub ref_altref: i32,
        pub number_temporal_layers: i32,
        pub number_spatial_layers: i32,
        pub temporal_layer_id: i32,
        pub spatial_layer_id: i32,
        pub last_layer_dropped_0: bool,
        pub high_source_sad: i32,
        pub frame_source_sad: u64,
        pub prev_avg_source_sad: u64,
        pub drop_frames_water_mark: i32,
        pub high_motion_content_screen_rtc: i32,
        pub max_block_source_sad: u64,
        pub percent_blocks_with_motion: i32,
        pub is_src_frame_alt_ref: i32,
        pub is_lossless: bool,
        pub enable_superres: bool,
        pub psnr_calc_enabled: bool,
        pub active_map_enabled: i32,
        pub one_pass_rt_lag: bool,
        pub refresh_alt_ref_frame: bool,
    }

    pub(crate) fn set_rt_speed_feature_framesize_dependent(
        input: &RtFramesizeDepInput,
        sf: &mut SPEED_FEATURES,
        speed: i32,
    ) {
        let min_dim = input.width.min(input.height);
        let is_1080p_or_larger = min_dim >= 1080;
        let is_720p_or_larger = min_dim >= 720;
        let is_480p_or_larger = min_dim >= 480;
        let is_360p_or_larger = min_dim >= 360;
        let boosted = input.boosted;

        if !is_360p_or_larger {
            sf.rt_sf.prune_intra_mode_based_on_mv_range = BLOCK_4X8;
            sf.rt_sf.prune_inter_modes_wrt_gf_arf_based_on_sad = 1;
            if speed >= 6 {
                sf.winner_mode_sf.prune_winner_mode_eval_level = if boosted { 0 } else { 2 };
            }
            if speed == 7 {
                sf.rt_sf.prefer_large_partition_blocks = 2;
            }
            if speed >= 7 {
                sf.lpf_sf.cdef_pick_method = CDEF_PICK_FROM_Q;
                sf.rt_sf.check_only_zero_zeromv_on_large_blocks = true;
                sf.rt_sf.use_rtc_tf = 2;
            }
            if speed == 8 {
                sf.rt_sf.prefer_large_partition_blocks = 1;
            }
            if speed >= 8 {
                sf.rt_sf.use_nonrd_filter_search = 1;
                sf.rt_sf.tx_size_level_based_on_qstep = 1;
            }
            if speed >= 9 {
                sf.rt_sf.use_comp_ref_nonrd = 0;
                sf.rt_sf.nonrd_aggressive_skip = 1;
                sf.rt_sf.skip_intra_pred = 1;
                sf.rt_sf.enable_ref_short_signaling = sf.rt_sf.use_nonrd_altref_frame == 0
                    && (sf.rt_sf.use_comp_ref_nonrd == 0
                        || (sf.rt_sf.ref_frame_comp_nonrd[1] == 0
                            && sf.rt_sf.ref_frame_comp_nonrd[2] == 0));
                sf.rt_sf.use_adaptive_subpel_search = false;
            }
            if speed >= 10 {
                sf.rt_sf.estimate_motion_for_var_based_partition = 0;
                sf.rt_sf.skip_intra_pred = 2;
                sf.rt_sf.hybrid_intra_pickmode = 3;
                sf.rt_sf.reduce_mv_pel_precision_lowcomplex = 1;
                sf.rt_sf.reduce_mv_pel_precision_highmotion = 2;
                sf.rt_sf.use_nonrd_filter_search = 0;
            }
        } else {
            sf.rt_sf.prune_intra_mode_based_on_mv_range = BLOCK_8X4;
            sf.intra_sf.skip_filter_intra_in_inter_frames = 1;
            if speed <= 5 {
                sf.tx_sf.tx_type_search.fast_inter_tx_type_prob_thresh =
                    if boosted { i32::MAX } else { 350 };
                sf.winner_mode_sf.prune_winner_mode_eval_level = if boosted { 0 } else { 2 };
            }
            if speed == 6 {
                sf.part_sf.disable_8x8_part_based_on_qidx = 1;
            }
            if speed >= 6 {
                sf.rt_sf.skip_newmv_mode_based_on_sse = 2;
            }
            if speed == 7 {
                sf.rt_sf.prefer_large_partition_blocks = 1;
                if input.rtc_external_ratectrl == 0 && min_dim <= 720 && !input.use_hbd {
                    sf.hl_sf.accurate_bit_estimate =
                        i32::from(input.aq_mode as i32 == NO_AQ as i32);
                }
            }
            if speed >= 7 {
                sf.rt_sf.use_rtc_tf = 1;
            }
            if speed == 8 && input.use_svc == 0 {
                sf.rt_sf.short_circuit_low_temp_var = 0;
                sf.rt_sf.use_nonrd_altref_frame = 1;
            }
            if speed >= 8 {
                sf.rt_sf.tx_size_level_based_on_qstep = 2;
            }
            if speed >= 9 {
                sf.rt_sf.gf_length_lvl = 1;
                sf.rt_sf.skip_cdef_sb = 1;
                sf.rt_sf.sad_based_adp_altref_lag = 2;
                sf.rt_sf.reduce_mv_pel_precision_highmotion = 2;
                sf.rt_sf.use_adaptive_subpel_search = true;
                sf.interp_sf.cb_pred_filter_search = 1;
            }
            if speed >= 10 {
                sf.rt_sf.hybrid_intra_pickmode = 2;
                sf.rt_sf.sad_based_adp_altref_lag = 4;
                sf.rt_sf.tx_size_level_based_on_qstep = 0;
                sf.rt_sf.reduce_mv_pel_precision_highmotion = 3;
                sf.rt_sf.use_adaptive_subpel_search = false;
                sf.interp_sf.cb_pred_filter_search = 2;
            }
        }
        if !is_480p_or_larger && speed == 7 {
            sf.rt_sf.nonrd_check_partition_merge_mode = 2;
        }
        if !is_720p_or_larger {
            if speed >= 9 {
                sf.rt_sf.force_large_partition_blocks_intra = 1;
            }
        } else {
            if speed >= 6 {
                sf.rt_sf.skip_newmv_mode_based_on_sse = 3;
            }
            if speed == 7 {
                sf.rt_sf.prefer_large_partition_blocks = 0;
            }
            if speed >= 7 {
                sf.rt_sf.reduce_mv_pel_precision_lowcomplex = 2;
                sf.rt_sf.reduce_mv_pel_precision_highmotion = 1;
            }
            if speed >= 9 {
                sf.rt_sf.sad_based_adp_altref_lag = 1;
                sf.rt_sf.reduce_mv_pel_precision_lowcomplex = 0;
                sf.rt_sf.reduce_mv_pel_precision_highmotion = 2;
            }
            if speed >= 10 {
                sf.rt_sf.sad_based_adp_altref_lag = 3;
                sf.rt_sf.reduce_mv_pel_precision_highmotion = 3;
            }
        }
        if is_1080p_or_larger {
            if speed >= 7 {
                sf.rt_sf.reduce_mv_pel_precision_highmotion = 0;
                sf.rt_sf.use_adaptive_subpel_search = false;
            }
            if speed >= 9 {
                sf.interp_sf.cb_pred_filter_search = 0;
            }
        } else {
            if speed >= 9 {
                sf.lpf_sf.cdef_pick_method = CDEF_PICK_FROM_Q;
            }
            if speed >= 10 {
                sf.rt_sf.nonrd_aggressive_skip = 1;
            }
        }
        if speed >= 11 && input.content as u32 != AOM_CONTENT_SCREEN as u32 {
            sf.rt_sf.skip_cdef_sb = 1;
            sf.rt_sf.force_only_last_ref = 1;
            sf.rt_sf.selective_cdf_update = 1;
            sf.rt_sf.use_nonrd_filter_search = 0;
            if is_360p_or_larger {
                sf.part_sf.fixed_partition_size = BLOCK_32X32;
                sf.rt_sf.use_fast_fixed_part = 1;
                sf.rt_sf.reduce_mv_pel_precision_lowcomplex = 2;
            }
            sf.rt_sf.increase_source_sad_thresh = 1;
            sf.rt_sf.part_early_exit_zeromv = 2;
            sf.rt_sf.set_zeromv_skip_based_on_source_sad = 2;
            for mask in sf
                .rt_sf
                .intra_y_mode_bsize_mask_nrd
                .iter_mut()
                .take(BLOCK_SIZES as usize)
            {
                *mask = INTRA_DC as i32;
            }
            sf.rt_sf.hybrid_intra_pickmode = 0;
        }
        if input.use_svc != 0 || input.set_ref_frame_config != 0 {
            if input.number_temporal_layers >= 2
                && input.temporal_layer_id == 0
                && (input.spatial_layer_id == 0
                    || input.frm_dim_width * input.frm_dim_height <= 640 * 360)
            {
                sf.mv_sf.search_method = NSTEP as SEARCH_METHODS;
                sf.mv_sf.subpel_search_method = SUBPEL_TREE_PRUNED as SUBPEL_SEARCH_METHOD;
                sf.rt_sf.fullpel_search_step_param = 10;
                sf.rt_sf.reduce_mv_pel_precision_highmotion = 0;
                if input.width * input.height <= 352 * 288 {
                    sf.rt_sf.nonrd_prune_ref_frame_search = 2;
                }
                sf.rt_sf.force_large_partition_blocks_intra = 0;
            }
            if speed >= 8 {
                if input.number_temporal_layers > 2 {
                    sf.rt_sf.disable_cdf_update_non_reference_frame = true;
                }
                sf.rt_sf.reduce_mv_pel_precision_highmotion = 3;
                if input.non_reference_frame != 0 {
                    sf.rt_sf.nonrd_aggressive_skip = 1;
                    sf.mv_sf.subpel_search_method = SUBPEL_TREE_PRUNED_MORE as SUBPEL_SEARCH_METHOD;
                }
            }
            sf.rt_sf.check_only_zero_zeromv_on_large_blocks =
                !(speed <= 9 && input.number_temporal_layers > 2 && input.temporal_layer_id == 0);
            sf.rt_sf.frame_level_mode_cost_update = false;
            if input.ref_frame_comp[0] != 0
                || input.ref_frame_comp[1] != 0
                || input.ref_frame_comp[2] != 0
            {
                sf.rt_sf.use_comp_ref_nonrd = 1;
                sf.rt_sf.ref_frame_comp_nonrd[0] =
                    i32::from(input.ref_frame_comp[0] != 0 && input.ref_golden != 0);
                sf.rt_sf.ref_frame_comp_nonrd[1] =
                    i32::from(input.ref_frame_comp[1] != 0 && input.ref_last2 != 0);
                sf.rt_sf.ref_frame_comp_nonrd[2] =
                    i32::from(input.ref_frame_comp[2] != 0 && input.ref_altref != 0);
            } else {
                sf.rt_sf.use_comp_ref_nonrd = 0;
            }
            if input.number_spatial_layers > 1 || input.number_temporal_layers > 1 {
                sf.hl_sf.accurate_bit_estimate = 0;
            }
            sf.rt_sf.estimate_motion_for_var_based_partition = 1;
            if input.bias_recovery_frame {
                sf.mv_sf.search_method = NSTEP as SEARCH_METHODS;
                sf.mv_sf.subpel_search_method = SUBPEL_TREE as SUBPEL_SEARCH_METHOD;
                sf.rt_sf.fullpel_search_step_param = 8;
                sf.rt_sf.nonrd_aggressive_skip = 0;
            }
        }
        if input.content as u32 == AOM_CONTENT_SCREEN as u32 {
            sf.rt_sf.rt_use_intrabc = 1;
            sf.rt_sf.rt_prune_intrabc_nonrd = 1;
            sf.mv_sf.intrabc_search_level = 1;
            sf.mv_sf.hash_max_8x8_intrabc_blocks = 1;
            sf.mv_sf.prune_intrabc_candidate_block_hash_search = 1;
            if speed >= 7 {
                sf.rt_sf.rt_intrabc_miss_mode = 2;
                sf.rt_sf.reduce_mv_pel_precision_highmotion = 0;
                sf.mv_sf.use_bsize_dependent_search_method = 0;
                sf.rt_sf.skip_cdef_sb = 1;
                sf.rt_sf.increase_color_thresh_palette = true;
                if !input.is_intra_only {
                    sf.rt_sf.dct_only_palette_nonrd = 1;
                }
            }
            if speed >= 8 {
                sf.rt_sf.nonrd_check_partition_merge_mode = 3;
                sf.rt_sf.nonrd_prune_ref_frame_search = 1;
                sf.rt_sf.use_nonrd_filter_search = 0;
                sf.rt_sf.prune_hv_pred_modes_using_src_sad = false;
            }
            if speed >= 9 {
                sf.rt_sf.prune_idtx_nonrd = 1;
                sf.rt_sf.part_early_exit_zeromv = 2;
                sf.rt_sf.skip_lf_screen = 1;
                sf.rt_sf.nonrd_prune_ref_frame_search = 3;
                sf.rt_sf.var_part_split_threshold_shift = 10;
                sf.mv_sf.subpel_search_method = SUBPEL_TREE_PRUNED_MORE as SUBPEL_SEARCH_METHOD;
                sf.rt_sf.reduce_mv_pel_precision_lowcomplex = 1;
                sf.lpf_sf.cdef_pick_method = CDEF_PICK_FROM_Q;
                sf.rt_sf.nonrd_check_partition_merge_mode = 0;
                sf.interp_sf.cb_pred_filter_search = 0;
            }
            if speed >= 10 {
                if input.width * input.height > 1920 * 1080 {
                    sf.part_sf.disable_8x8_part_based_on_qidx = 1;
                }
                sf.rt_sf.screen_content_cdef_filter_qindex_thresh = 80;
                sf.rt_sf.part_early_exit_zeromv = 1;
                sf.rt_sf.nonrd_aggressive_skip = 1;
                sf.rt_sf.thresh_active_maps_skip_lf_cdef = 90;
                sf.rt_sf.hybrid_intra_pickmode = 0;
                sf.rt_sf.dct_only_palette_nonrd = 1;
                sf.rt_sf.prune_palette_search_nonrd = 1;
                sf.rt_sf.prune_intra_mode_using_best_sad_so_far = true;
                sf.rt_sf.rc_faster_convergence_static = 1;
                sf.rt_sf.rc_compute_spatial_var_sc_kf = 1;
            }
            if speed >= 11 {
                sf.rt_sf.skip_lf_screen = 2;
                sf.rt_sf.skip_cdef_sb = 2;
                sf.rt_sf.prune_palette_search_nonrd = 2;
                sf.rt_sf.increase_color_thresh_palette = false;
                sf.rt_sf.prune_h_pred_using_best_mode_so_far = true;
                sf.rt_sf.enable_intra_mode_pruning_using_neighbors = true;
            }
            if speed >= 12
                && input.high_source_sad != 0
                && input.frame_source_sad > 40000
                && input.prev_avg_source_sad < 1000
                && input.frm_dim_width * input.frm_dim_height >= 1280 * 720
            {
                sf.rt_sf.prune_palette_search_nonrd = 3;
                sf.rt_sf.skip_newmv_mode_sad_screen = 1;
            }
            sf.rt_sf.skip_encoding_non_reference_slide_change =
                i32::from(input.drop_frames_water_mark > 0);
            sf.rt_sf.skip_newmv_flat_blocks_screen = 1;
            sf.rt_sf.use_idtx_nonrd = 1;
            sf.rt_sf.higher_thresh_scene_detection = 0;
            sf.rt_sf.use_nonrd_altref_frame = 0;
            sf.rt_sf.use_rtc_tf = 0;
            sf.rt_sf.use_comp_ref_nonrd = 0;
            sf.rt_sf.source_metrics_sb_nonrd = 1;
            if input.high_source_sad == 1 {
                sf.rt_sf.prefer_large_partition_blocks = 0;
                sf.part_sf.max_intra_bsize = BLOCK_128X128;
                for i in 0..BLOCK_SIZES as usize {
                    sf.rt_sf.intra_y_mode_bsize_mask_nrd[i] = if i > BLOCK_32X32 as usize {
                        INTRA_DC as i32
                    } else {
                        INTRA_DC_H_V as i32
                    };
                }
            }
            if speed >= 11 && input.high_motion_content_screen_rtc != 0 {
                sf.rt_sf.higher_thresh_scene_detection = 1;
                sf.rt_sf.force_only_last_ref = 1;
                sf.rt_sf.use_nonrd_filter_search = 0;
                sf.part_sf.fixed_partition_size = BLOCK_32X32;
                sf.rt_sf.use_fast_fixed_part = 1;
                sf.rt_sf.increase_source_sad_thresh = 1;
                sf.rt_sf.selective_cdf_update = 1;
                sf.mv_sf.search_method = FAST_DIAMOND as SEARCH_METHODS;
            } else if input.max_block_source_sad > 20000
                && input.frame_source_sad > 100
                && speed >= 6
                && (input.percent_blocks_with_motion > 1 || input.last_layer_dropped_0)
            {
                sf.mv_sf.search_method = NSTEP as SEARCH_METHODS;
                sf.rt_sf.fullpel_search_step_param = 2;
            }
            if input.high_source_sad != 0 && input.non_reference_frame != 0 {
                sf.rt_sf.use_idtx_nonrd = 0;
                sf.rt_sf.prefer_large_partition_blocks = 1;
                sf.mv_sf.subpel_search_method = SUBPEL_TREE_PRUNED_MORE as SUBPEL_SEARCH_METHOD;
                sf.rt_sf.fullpel_search_step_param = 10;
            }
            sf.rt_sf.partition_direct_merging = 0;
            sf.hl_sf.accurate_bit_estimate = 0;
            sf.rt_sf.estimate_motion_for_var_based_partition =
                i32::from(sf.rt_sf.use_nonrd_pick_mode != 0);
        }
        if input.is_lossless {
            sf.rt_sf.use_rtc_tf = 0;
            sf.hl_sf.accurate_bit_estimate = 0;
        }
        if input.use_hbd {
            sf.rt_sf.estimate_motion_for_var_based_partition = 0;
        }
        if input.enable_superres {
            sf.rt_sf.use_rtc_tf = 0;
            sf.rt_sf.nonrd_prune_ref_frame_search = 1;
        }
        if (input.psnr_calc_enabled
            && (input.frm_dim_width != input.width || input.frm_dim_height != input.height))
            || input.number_spatial_layers > 1
        {
            sf.rt_sf.use_rtc_tf = 0;
        }
        if input.active_map_enabled != 0 {
            sf.rt_sf.set_zeromv_skip_based_on_source_sad = 0;
        }
        if input.one_pass_rt_lag {
            if input.refresh_alt_ref_frame {
                sf.rt_sf.source_metrics_sb_nonrd = 0;
                sf.rt_sf.var_part_based_on_qidx = 0;
            }
            sf.rt_sf.use_nonrd_altref_frame = 1;
            sf.rt_sf.use_rtc_tf = 0;
            sf.rt_sf.nonrd_check_partition_merge_mode = 0;
            sf.rt_sf.nonrd_check_partition_split = 0;
            if input.is_src_frame_alt_ref != 0 {
                sf.rt_sf.increase_source_sad_thresh = 0;
                sf.rt_sf.part_early_exit_zeromv = 0;
            }
            sf.rt_sf.gf_refresh_based_on_qp = 0;
        }
    }

    pub(crate) struct RtFramesizeIndepInput {
        pub boosted: bool,
        pub is_intra_only: bool,
        pub frame_type: FRAME_TYPE,
        pub width: i32,
        pub height: i32,
        pub one_pass_rt_lag: bool,
        pub rtc_external_ratectrl: i32,
        pub rc_mode: aom_rc_mode,
        pub key_freq_max: i32,
        pub enable_warped_motion: bool,
        pub number_spatial_layers: i32,
        pub content: aom_tune_content,
        pub tuning: aom_tune_metric,
    }

    pub(crate) fn set_rt_speed_features_framesize_independent(
        input: &RtFramesizeIndepInput,
        sf: &mut SPEED_FEATURES,
        speed: i32,
    ) {
        let boosted = input.boosted;
        sf.gm_sf.gm_search_type = GM_DISABLE_SEARCH as GM_SEARCH_TYPE;
        sf.hl_sf.recode_loop = ALLOW_RECODE_KFARFGF as RECODE_LOOP_TYPE;
        sf.inter_sf.reuse_inter_intra_mode = 1;
        sf.inter_sf.prune_compound_using_single_ref = 0;
        sf.inter_sf.prune_comp_search_by_single_result = 2;
        sf.inter_sf.prune_comp_type_by_comp_avg = 2;
        sf.inter_sf.fast_wedge_sign_estimate = 1;
        sf.inter_sf.use_dist_wtd_comp_flag = DIST_WTD_COMP_DISABLED as DIST_WTD_COMP_FLAG;
        sf.inter_sf.mv_cost_upd_level = INTERNAL_COST_UPD_SBROW;
        sf.inter_sf.disable_interinter_wedge_var_thresh = 100;
        sf.interp_sf.cb_pred_filter_search = 0;
        sf.interp_sf.skip_interp_filter_search = 1;
        sf.part_sf.ml_prune_partition = 1;
        sf.part_sf.reuse_prev_rd_results_for_part_ab = 1;
        sf.part_sf.prune_ext_partition_types_search_level = 2;
        sf.part_sf.less_rectangular_check_level = 2;
        sf.mv_sf.obmc_full_pixel_search_level = 1;
        sf.intra_sf.dv_cost_upd_level = INTERNAL_COST_UPD_OFF;
        sf.tx_sf.model_based_prune_tx_search_level = 0;
        sf.lpf_sf.dual_sgr_penalty_level = 1;
        sf.lpf_sf.disable_wiener_filter = true;
        sf.lpf_sf.disable_sgr_filter = true;
        sf.intra_sf.prune_palette_search_level = 2;
        sf.intra_sf.prune_luma_palette_size_search_level = 2;
        sf.intra_sf.early_term_chroma_palette_size_search = 1;
        sf.hl_sf.superres_auto_search_type = SUPERRES_AUTO_SOLO as SUPERRES_AUTO_SEARCH_TYPE;
        sf.hl_sf.frame_parameter_update = 0;
        sf.inter_sf.model_based_post_interp_filter_breakout = 1;
        sf.inter_sf.prune_mode_search_simple_translation = 0;
        sf.inter_sf.prune_ref_frame_for_rect_partitions = i32::from(!boosted);
        sf.inter_sf.disable_interintra_wedge_var_thresh = u32::MAX;
        sf.inter_sf.selective_ref_frame = 4;
        sf.inter_sf.alt_ref_search_fp = 2;
        set_txfm_rd_gate_level(
            &mut sf.inter_sf.txfm_rd_gate_level,
            if boosted { 0 } else { 4 },
        );
        sf.inter_sf.limit_txfm_eval_per_mode = 3;
        sf.inter_sf.adaptive_rd_thresh = 4;
        sf.inter_sf.inter_mode_rd_model_estimation = 2;
        sf.inter_sf.prune_inter_modes_if_skippable = 1;
        sf.inter_sf.prune_nearmv_using_neighbors = PRUNE_NEARMV_LEVEL3 as PRUNE_NEARMV_LEVEL;
        sf.inter_sf.reduce_inter_modes = if boosted { 1 } else { 3 };
        sf.inter_sf.skip_newmv_in_drl = 4;
        sf.interp_sf.use_fast_interpolation_filter_search = 1;
        sf.interp_sf.use_interp_filter = 1;
        sf.interp_sf.adaptive_interp_filter_search = 1;
        sf.interp_sf.disable_dual_filter = 1;
        sf.part_sf.default_max_partition_size = BLOCK_128X128;
        sf.part_sf.default_min_partition_size = BLOCK_8X8;
        sf.part_sf.use_best_rd_for_pruning = 1;
        sf.part_sf.early_term_after_none_split = 1;
        sf.part_sf.partition_search_breakout_dist_thr = 1i64 << 25;
        sf.part_sf.max_intra_bsize = BLOCK_16X16;
        sf.part_sf.partition_search_breakout_rate_thr = 500;
        sf.part_sf.partition_search_type = VAR_BASED_PARTITION as PARTITION_SEARCH_TYPE;
        sf.part_sf.adjust_var_based_rd_partitioning = 2;
        sf.mv_sf.full_pixel_search_level = 1;
        sf.mv_sf.exhaustive_searches_thresh = i32::MAX;
        sf.mv_sf.auto_mv_step_size = 1;
        sf.mv_sf.subpel_iters_per_step = 1;
        sf.mv_sf.use_accurate_subpel_search = USE_2_TAPS as SUBPEL_SEARCH_TYPE;
        sf.mv_sf.search_method = FAST_DIAMOND as SEARCH_METHODS;
        sf.mv_sf.subpel_force_stop = EIGHTH_PEL as SUBPEL_FORCE_STOP;
        sf.mv_sf.subpel_search_method = SUBPEL_TREE_PRUNED as SUBPEL_SEARCH_METHOD;
        for i in 0..TX_SIZES as usize {
            sf.intra_sf.intra_y_mode_mask[i] = INTRA_DC as i32;
            sf.intra_sf.intra_uv_mode_mask[i] = UV_INTRA_DC_CFL as i32;
        }
        sf.intra_sf.skip_intra_in_interframe = 5;
        sf.intra_sf.disable_smooth_intra = 1;
        sf.intra_sf.skip_filter_intra_in_inter_frames = 1;
        sf.tx_sf.intra_tx_size_search_init_depth_sqr = 1;
        sf.tx_sf.tx_type_search.use_reduced_intra_txset = 1;
        sf.tx_sf.adaptive_txb_search_level = 2;
        sf.tx_sf.intra_tx_size_search_init_depth_rect = 1;
        sf.tx_sf.tx_size_search_lgr_block = 1;
        sf.tx_sf.tx_type_search.ml_tx_split_thresh = 4000;
        sf.tx_sf.tx_type_search.skip_tx_search = 1;
        sf.tx_sf.inter_tx_size_search_init_depth_rect = 1;
        sf.tx_sf.inter_tx_size_search_init_depth_sqr = 1;
        sf.tx_sf.tx_type_search.prune_2d_txfm_mode = TX_TYPE_PRUNE_3 as TX_TYPE_PRUNE_MODE;
        sf.tx_sf.refine_fast_tx_search_results = 0;
        sf.tx_sf.tx_type_search.fast_intra_tx_type_search = 2;
        sf.tx_sf.tx_type_search.use_skip_flag_prediction = 2;
        sf.tx_sf.tx_type_search.winner_mode_tx_type_pruning = 4;
        sf.tx_sf.use_chroma_trellis_rd_mult = 1;
        sf.rd_sf.optimize_coefficients = NO_TRELLIS_OPT as TRELLIS_OPT_TYPE;
        sf.rd_sf.simple_model_rd_from_var = 1;
        sf.rd_sf.tx_domain_dist_level = 2;
        sf.rd_sf.tx_domain_dist_thres_level = 2;
        sf.lpf_sf.cdef_pick_method = CDEF_FAST_SEARCH_LVL4;
        sf.lpf_sf.lpf_pick = LPF_PICK_FROM_Q as LPF_PICK_METHOD;
        sf.winner_mode_sf.dc_blk_pred_level = if input.is_intra_only { 0 } else { 3 };
        sf.winner_mode_sf.enable_winner_mode_for_tx_size_srch = 1;
        sf.winner_mode_sf.tx_size_search_level = 1;
        sf.winner_mode_sf.winner_mode_ifs = 1;
        sf.rt_sf.check_intra_pred_nonrd = 1;
        sf.rt_sf.estimate_motion_for_var_based_partition = 2;
        sf.rt_sf.hybrid_intra_pickmode = 1;
        sf.rt_sf.use_comp_ref_nonrd = 0;
        sf.rt_sf.ref_frame_comp_nonrd = [0, 0, 0];
        sf.rt_sf.use_nonrd_filter_search = 1;
        sf.rt_sf.mode_search_skip_flags |= FLAG_SKIP_INTRA_DIRMISMATCH as u32;
        sf.rt_sf.num_inter_modes_for_tx_search = 5;
        sf.rt_sf.prune_inter_modes_using_temp_var = 1;
        sf.rt_sf.use_real_time_ref_set = i32::from(!input.one_pass_rt_lag);
        sf.rt_sf.use_simple_rd_model = 1;
        sf.rt_sf.prune_inter_modes_with_golden_ref = i32::from(!boosted);
        sf.rt_sf.short_circuit_low_temp_var = 1;
        sf.rt_sf.check_scene_detection = i32::from(input.rtc_external_ratectrl == 0);
        if input.frame_type as i32 != KEY_FRAME as i32 && input.rc_mode as u32 == AOM_CBR as u32 {
            sf.rt_sf.overshoot_detection_cbr = FAST_DETECTION_MAXQ as OVERSHOOT_DETECTION_CBR;
        }
        if input.key_freq_max != 0 && input.width * input.height > 640 * 480 {
            sf.rt_sf.use_temporal_noise_estimate = 1;
        }
        sf.rt_sf.skip_tx_no_split_var_based_partition = 1;
        sf.rt_sf.skip_newmv_mode_based_on_sse = 1;
        sf.rt_sf.mode_search_skip_flags = if input.frame_type as i32 == KEY_FRAME as i32 {
            0
        } else {
            (FLAG_SKIP_INTRA_DIRMISMATCH as i32
                | FLAG_SKIP_INTRA_BESTINTER as i32
                | FLAG_SKIP_COMP_BESTINTRA as i32
                | FLAG_SKIP_INTRA_LOWVAR as i32
                | FLAG_EARLY_TERMINATE as i32) as u32
        };
        sf.rt_sf.var_part_split_threshold_shift = 5;
        if !input.is_intra_only {
            sf.rt_sf.var_part_based_on_qidx = 1;
        }
        sf.rt_sf.use_fast_fixed_part = 0;
        sf.rt_sf.increase_source_sad_thresh = 0;
        if input.one_pass_rt_lag && speed <= 6 {
            sf.hl_sf.frame_parameter_update = 1;
            sf.inter_sf.use_dist_wtd_comp_flag = 0 as DIST_WTD_COMP_FLAG;
            sf.inter_sf.disable_masked_comp = 1;
            sf.inter_sf.disable_onesided_comp = 1;
        }
        if speed >= 6 {
            sf.mv_sf.use_fullpel_costlist = 1;
            sf.rd_sf.tx_domain_dist_thres_level = 3;
            sf.tx_sf.tx_type_search.fast_inter_tx_type_prob_thresh = 0;
            sf.inter_sf.limit_inter_mode_cands = 4;
            sf.inter_sf.prune_warped_prob_thresh = 8;
            sf.inter_sf.extra_prune_warped = 1;
            sf.rt_sf.gf_refresh_based_on_qp = 1;
            sf.rt_sf.prune_inter_modes_wrt_gf_arf_based_on_sad = 1;
            sf.rt_sf.var_part_split_threshold_shift = 7;
            if !input.is_intra_only {
                sf.rt_sf.var_part_based_on_qidx = 2;
            }
            sf.winner_mode_sf.prune_winner_mode_eval_level = if boosted { 0 } else { 3 };
        }
        if speed >= 7 {
            sf.rt_sf.sse_early_term_inter_search = EARLY_TERM_IDX_1;
            sf.rt_sf.use_comp_ref_nonrd = 1;
            sf.rt_sf.ref_frame_comp_nonrd[2] = 1;
            sf.tx_sf.intra_tx_size_search_init_depth_sqr = 2;
            sf.part_sf.partition_search_type = VAR_BASED_PARTITION as PARTITION_SEARCH_TYPE;
            sf.part_sf.max_intra_bsize = BLOCK_32X32;
            sf.mv_sf.search_method = FAST_DIAMOND as SEARCH_METHODS;
            sf.mv_sf.subpel_force_stop = QUARTER_PEL as SUBPEL_FORCE_STOP;
            sf.inter_sf.inter_mode_rd_model_estimation = 2;
            sf.inter_sf.skip_newmv_in_drl = 0;
            sf.interp_sf.skip_interp_filter_search = 0;
            for mask in sf
                .intra_sf
                .intra_y_mode_mask
                .iter_mut()
                .take(TX_SIZES as usize)
            {
                *mask = INTRA_ALL as i32;
            }
            sf.lpf_sf.lpf_pick = LPF_PICK_FROM_Q as LPF_PICK_METHOD;
            sf.lpf_sf.cdef_pick_method = CDEF_FAST_SEARCH_LVL5;
            sf.rt_sf.mode_search_skip_flags |= FLAG_SKIP_INTRA_DIRMISMATCH as u32;
            sf.rt_sf.nonrd_prune_ref_frame_search = 1;
            sf.rt_sf.prune_inter_modes_using_temp_var = 0;
            sf.rt_sf.prune_inter_modes_wrt_gf_arf_based_on_sad = 0;
            sf.rt_sf.prune_intra_mode_based_on_mv_range = BLOCK_4X4;
            sf.rt_sf.reuse_inter_pred_nonrd = i32::from(!input.enable_warped_motion);
            sf.rt_sf.short_circuit_low_temp_var = 0;
            sf.rt_sf.use_nonrd_altref_frame = i32::from(input.number_spatial_layers <= 1);
            sf.rt_sf.use_nonrd_pick_mode = 1;
            sf.rt_sf.discount_color_cost = 1;
            sf.rt_sf.nonrd_check_partition_merge_mode = 3;
            sf.rt_sf.skip_intra_pred = 1;
            sf.rt_sf.source_metrics_sb_nonrd = 1;
            for i in 0..BLOCK_SIZES as usize {
                sf.rt_sf.intra_y_mode_bsize_mask_nrd[i] = if i >= BLOCK_32X32 as usize {
                    INTRA_DC as i32
                } else {
                    INTRA_DC_H_V as i32
                };
            }
            sf.winner_mode_sf.dc_blk_pred_level = 0;
            sf.rt_sf.var_part_based_on_qidx = 3;
            sf.rt_sf.prune_compoundmode_with_singlecompound_var = true;
            sf.rt_sf.prune_compoundmode_with_singlemode_var = true;
            sf.rt_sf.skip_compound_based_on_var = true;
            sf.rt_sf.use_adaptive_subpel_search = true;
        }
        if speed >= 8 {
            sf.rt_sf.sse_early_term_inter_search = EARLY_TERM_IDX_2;
            sf.intra_sf.intra_pruning_with_hog = 1;
            sf.rt_sf.short_circuit_low_temp_var = 1;
            sf.rt_sf.use_nonrd_altref_frame = 0;
            sf.rt_sf.nonrd_prune_ref_frame_search = 2;
            sf.rt_sf.nonrd_check_partition_merge_mode = 0;
            sf.rt_sf.var_part_split_threshold_shift = 8;
            sf.rt_sf.var_part_based_on_qidx = 4;
            sf.rt_sf.partition_direct_merging = 1;
            sf.rt_sf.prune_compoundmode_with_singlemode_var = false;
            sf.mv_sf.use_bsize_dependent_search_method = 4;
            sf.rt_sf.prune_hv_pred_modes_using_src_sad = true;
        }
        if speed >= 9 {
            sf.rt_sf.sse_early_term_inter_search = EARLY_TERM_IDX_3;
            sf.rt_sf.estimate_motion_for_var_based_partition = 3;
            sf.rt_sf.prefer_large_partition_blocks = 3;
            sf.rt_sf.skip_intra_pred = 2;
            sf.rt_sf.var_part_split_threshold_shift = 9;
            for mask in sf
                .rt_sf
                .intra_y_mode_bsize_mask_nrd
                .iter_mut()
                .take(BLOCK_SIZES as usize)
            {
                *mask = INTRA_DC as i32;
            }
            sf.rt_sf.var_part_based_on_qidx = 0;
            sf.rt_sf.frame_level_mode_cost_update = true;
            sf.rt_sf.check_only_zero_zeromv_on_large_blocks = true;
            sf.rt_sf.reduce_mv_pel_precision_highmotion = 0;
            sf.rt_sf.use_adaptive_subpel_search = true;
            sf.mv_sf.use_bsize_dependent_search_method = 0;
        }
        if speed >= 10 {
            sf.rt_sf.sse_early_term_inter_search = EARLY_TERM_IDX_4;
            sf.rt_sf.nonrd_prune_ref_frame_search = 3;
            sf.rt_sf.var_part_split_threshold_shift = 10;
            sf.mv_sf.subpel_search_method = SUBPEL_TREE_PRUNED_MORE as SUBPEL_SEARCH_METHOD;
        }
        if speed >= 11 && !input.is_intra_only && input.content as u32 == AOM_CONTENT_SCREEN as u32
        {
            sf.winner_mode_sf.dc_blk_pred_level = 3;
        }
        if input.tuning as u32 == AOM_TUNE_IQ as u32
            || input.tuning as u32 == AOM_TUNE_SSIMULACRA2 as u32
        {
            sf.intra_sf.skip_intra_in_interframe = 0;
        }
    }

    pub(crate) fn init_default_speed_features(
        sf: &mut SPEED_FEATURES,
        disable_trellis_quant: i32,
        is_lossless: bool,
    ) {
        init_hl_sf(&mut sf.hl_sf);
        init_fp_sf(&mut sf.fp_sf);
        init_tpl_sf(&mut sf.tpl_sf);
        init_gm_sf(&mut sf.gm_sf);
        init_part_sf(&mut sf.part_sf);
        init_mv_sf(&mut sf.mv_sf);
        init_inter_sf(&mut sf.inter_sf);
        init_interp_sf(&mut sf.interp_sf);
        init_intra_sf(&mut sf.intra_sf);
        init_tx_sf(&mut sf.tx_sf);
        init_rd_sf(&mut sf.rd_sf, disable_trellis_quant, is_lossless);
        init_winner_mode_sf(&mut sf.winner_mode_sf);
        init_lpf_sf(&mut sf.lpf_sf);
        init_rt_sf(&mut sf.rt_sf);
    }

    fn init_hl_sf(hl_sf: &mut HIGH_LEVEL_SPEED_FEATURES) {
        hl_sf.frame_parameter_update = 1;
        hl_sf.recode_loop = ALLOW_RECODE as RECODE_LOOP_TYPE;
        hl_sf.recode_tolerance = 25;
        hl_sf.high_precision_mv_usage = CURRENT_Q as MV_PREC_LOGIC;
        hl_sf.superres_auto_search_type = SUPERRES_AUTO_ALL as SUPERRES_AUTO_SEARCH_TYPE;
        hl_sf.disable_extra_sc_testing = 0;
        hl_sf.second_alt_ref_filtering = 1;
        hl_sf.adjust_num_frames_for_arf_filtering = 0;
        hl_sf.accurate_bit_estimate = 0;
        hl_sf.weight_calc_level_in_tf = 0;
        hl_sf.allow_sub_blk_me_in_tf = 0;
        hl_sf.ref_frame_mvs_lvl = 0;
        hl_sf.screen_detection_mode2_fast_detection = 0;
        hl_sf.weighted_chroma_distortion = 0;
    }

    fn init_fp_sf(fp_sf: &mut FIRST_PASS_SPEED_FEATURES) {
        fp_sf.reduce_mv_step_param = 3;
        fp_sf.skip_motion_search_threshold = 0;
        fp_sf.disable_recon = 0;
        fp_sf.skip_zeromv_motion_search = 0;
    }

    fn init_tpl_sf(tpl_sf: &mut TPL_SPEED_FEATURES) {
        tpl_sf.gop_length_decision_method = 1;
        tpl_sf.prune_intra_modes = 0;
        tpl_sf.prune_starting_mv = 0;
        tpl_sf.reduce_first_step_size = 0;
        tpl_sf.skip_alike_starting_mv = 0;
        tpl_sf.subpel_force_stop = EIGHTH_PEL as SUBPEL_FORCE_STOP;
        tpl_sf.search_method = NSTEP as SEARCH_METHODS;
        tpl_sf.prune_ref_frames_in_tpl = 0;
        tpl_sf.allow_compound_pred = 1;
        tpl_sf.use_y_only_rate_distortion = 0;
        tpl_sf.use_sad_for_mode_decision = 0;
        tpl_sf.reduce_num_frames = 0;
    }

    fn init_gm_sf(gm_sf: &mut GLOBAL_MOTION_SPEED_FEATURES) {
        gm_sf.gm_search_type = GM_FULL_SEARCH as GM_SEARCH_TYPE;
        gm_sf.prune_ref_frame_for_gm_search = 0;
        gm_sf.prune_zero_mv_with_sse = 0;
        gm_sf.disable_gm_search_based_on_stats = 0;
        gm_sf.downsample_level = 0;
        gm_sf.num_refinement_steps = GM_MAX_REFINEMENT_STEPS;
        gm_sf.gm_erroradv_tr_level = 0;
    }

    fn init_part_sf(part_sf: &mut PARTITION_SPEED_FEATURES) {
        part_sf.partition_search_type = SEARCH_PARTITION as PARTITION_SEARCH_TYPE;
        part_sf.less_rectangular_check_level = 0;
        part_sf.use_square_partition_only_threshold = BLOCK_128X128;
        part_sf.auto_max_partition_based_on_simple_motion = NOT_IN_USE as MAX_PART_PRED_MODE;
        part_sf.default_max_partition_size = BLOCK_LARGEST;
        part_sf.default_min_partition_size = BLOCK_4X4;
        part_sf.adjust_var_based_rd_partitioning = 0;
        part_sf.max_intra_bsize = BLOCK_LARGEST;
        part_sf.fixed_partition_size = BLOCK_16X16;
        part_sf.partition_search_breakout_dist_thr = 0;
        part_sf.partition_search_breakout_rate_thr = 0;
        part_sf.prune_ext_partition_types_search_level = 0;
        part_sf.prune_part4_search = 0;
        part_sf.ml_prune_partition = 0;
        part_sf.ml_early_term_after_part_split_level = 0;
        part_sf.ml_partition_search_breakout_thresh.fill(-1.0f32);
        part_sf.ml_partition_search_breakout_model_index = 0;
        part_sf.ml_4_partition_search_level_index = 0;
        part_sf.simple_motion_search_prune_agg = SIMPLE_AGG_LVL0 as i32;
        part_sf.simple_motion_search_split = 0;
        part_sf.simple_motion_search_prune_rect = 0;
        part_sf.simple_motion_search_early_term_none = 0;
        part_sf.simple_motion_search_reduce_search_steps = 0;
        part_sf.intra_cnn_based_part_prune_level = 0;
        part_sf.ext_partition_eval_thresh = BLOCK_8X8;
        part_sf.rect_partition_eval_thresh = BLOCK_128X128 as i32;
        part_sf.ext_part_eval_based_on_cur_best = 0;
        part_sf.prune_ext_part_using_split_info = 0;
        part_sf.prune_rectangular_split_based_on_qidx = 0;
        part_sf.prune_rect_part_using_4x4_var_deviation = false;
        part_sf.prune_rect_part_using_none_pred_mode = false;
        part_sf.early_term_after_none_split = 0;
        part_sf.ml_predict_breakout_level = 0;
        part_sf.prune_sub_8x8_partition_level = 0;
        part_sf.simple_motion_search_rect_split = 0;
        part_sf.reuse_prev_rd_results_for_part_ab = 0;
        part_sf.reuse_best_prediction_for_part_ab = 0;
        part_sf.use_best_rd_for_pruning = 0;
        part_sf.skip_non_sq_part_based_on_none = 0;
        part_sf.disable_8x8_part_based_on_qidx = 0;
        part_sf.split_partition_penalty_level = 0;
        part_sf.prune_h_or_v_4part_using_sms_info = false;
    }

    fn init_mv_sf(mv_sf: &mut MV_SPEED_FEATURES) {
        mv_sf.full_pixel_search_level = 0;
        mv_sf.auto_mv_step_size = 0;
        mv_sf.exhaustive_searches_thresh = 0;
        mv_sf.obmc_full_pixel_search_level = 0;
        mv_sf.prune_mesh_search = PRUNE_MESH_SEARCH_DISABLED;
        mv_sf.reduce_search_range = 0;
        mv_sf.search_method = NSTEP as SEARCH_METHODS;
        mv_sf.simple_motion_subpel_force_stop = EIGHTH_PEL as SUBPEL_FORCE_STOP;
        mv_sf.subpel_force_stop = EIGHTH_PEL as SUBPEL_FORCE_STOP;
        mv_sf.subpel_iters_per_step = 2;
        mv_sf.subpel_search_method = SUBPEL_TREE as SUBPEL_SEARCH_METHOD;
        mv_sf.use_accurate_subpel_search = USE_8_TAPS as SUBPEL_SEARCH_TYPE;
        mv_sf.use_bsize_dependent_search_method = 0;
        mv_sf.use_fullpel_costlist = 0;
        mv_sf.use_downsampled_sad = 0;
        mv_sf.disable_extensive_joint_motion_search = 0;
        mv_sf.disable_second_mv = 0;
        mv_sf.skip_fullpel_search_using_startmv_refmv = 0;
        mv_sf.warp_search_method = WARP_SEARCH_SQUARE as WARP_SEARCH_METHOD;
        mv_sf.warp_search_iters = 8;
        mv_sf.use_intrabc = 1;
        mv_sf.prune_intrabc_candidate_block_hash_search = 0;
        mv_sf.intrabc_search_level = 0;
        mv_sf.hash_max_8x8_intrabc_blocks = 0;
    }

    fn init_inter_sf(inter_sf: &mut INTER_MODE_SPEED_FEATURES) {
        inter_sf.adaptive_rd_thresh = 0;
        inter_sf.model_based_post_interp_filter_breakout = 0;
        inter_sf.reduce_inter_modes = 0;
        inter_sf.alt_ref_search_fp = 0;
        inter_sf.prune_single_ref = 0;
        inter_sf.prune_comp_ref_frames = 0;
        inter_sf.selective_ref_frame = 0;
        inter_sf.prune_ref_frame_for_rect_partitions = 0;
        inter_sf.fast_wedge_sign_estimate = 0;
        inter_sf.use_dist_wtd_comp_flag = DIST_WTD_COMP_ENABLED as DIST_WTD_COMP_FLAG;
        inter_sf.reuse_inter_intra_mode = 0;
        inter_sf.mv_cost_upd_level = INTERNAL_COST_UPD_SB;
        inter_sf.coeff_cost_upd_level = INTERNAL_COST_UPD_SB;
        inter_sf.mode_cost_upd_level = INTERNAL_COST_UPD_SB;
        inter_sf.prune_inter_modes_based_on_tpl = 0;
        inter_sf.prune_nearmv_using_neighbors = PRUNE_NEARMV_OFF as PRUNE_NEARMV_LEVEL;
        inter_sf.prune_comp_search_by_single_result = 0;
        inter_sf.skip_repeated_ref_mv = 0;
        inter_sf.skip_newmv_in_drl = 0;
        inter_sf.inter_mode_rd_model_estimation = 0;
        inter_sf.prune_compound_using_single_ref = 0;
        inter_sf.prune_ext_comp_using_neighbors = 0;
        inter_sf.skip_ext_comp_nearmv_mode = 0;
        inter_sf.prune_comp_using_best_single_mode_ref = 0;
        inter_sf.prune_nearest_near_mv_using_refmv_weight = 0;
        inter_sf.disable_onesided_comp = 0;
        inter_sf.prune_mode_search_simple_translation = 0;
        inter_sf.prune_comp_type_by_comp_avg = 0;
        inter_sf.disable_interinter_wedge_newmv_search = 0;
        inter_sf.fast_interintra_wedge_search = 0;
        inter_sf.prune_comp_type_by_model_rd = 0;
        inter_sf.perform_best_rd_based_gating_for_chroma = 0;
        inter_sf.prune_obmc_prob_thresh = 0;
        inter_sf.disable_interinter_wedge_var_thresh = 0;
        inter_sf.disable_interintra_wedge_var_thresh = 0;
        inter_sf.prune_ref_mv_idx_search = 0;
        inter_sf.prune_warped_prob_thresh = 0;
        inter_sf.reuse_compound_type_decision = 0;
        inter_sf.prune_inter_modes_if_skippable = 0;
        inter_sf.disable_masked_comp = 0;
        inter_sf.enable_fast_compound_mode_search = 0;
        inter_sf.reuse_mask_search_results = 0;
        inter_sf.enable_fast_wedge_mask_search = 0;
        inter_sf.inter_mode_txfm_breakout = 0;
        inter_sf.limit_inter_mode_cands = 0;
        inter_sf.limit_txfm_eval_per_mode = 0;
        inter_sf.skip_arf_compound = 0;
        inter_sf.bias_warp_mode_rd_scale_pct = 0.0f32;
        inter_sf.bias_obmc_mode_rd_scale_pct = 0.0f32;
        inter_sf.bias_gm_mode_rd_scale_pct = 0.0f32;
        inter_sf.skip_cmp_using_top_cmp_avg_est_rd_lvl = 0;
        inter_sf.skip_interinter_wedge_search_based_on_mse = 0;
        inter_sf.enable_comp_wedge_search_using_model_rd = 0;
        set_txfm_rd_gate_level(&mut inter_sf.txfm_rd_gate_level, 0);
    }

    fn init_interp_sf(interp_sf: &mut INTERP_FILTER_SPEED_FEATURES) {
        interp_sf.adaptive_interp_filter_search = 0;
        interp_sf.cb_pred_filter_search = 0;
        interp_sf.disable_dual_filter = 0;
        interp_sf.skip_sharp_interp_filter_search = 0;
        interp_sf.use_fast_interpolation_filter_search = 0;
        interp_sf.use_interp_filter = 0;
        interp_sf.skip_interp_filter_search = 0;
        interp_sf.use_more_sharp_interp = 0;
        interp_sf.skip_model_rd_uv = 0;
    }

    fn init_intra_sf(intra_sf: &mut INTRA_MODE_SPEED_FEATURES) {
        intra_sf.dv_cost_upd_level = INTERNAL_COST_UPD_SB;
        intra_sf.skip_intra_in_interframe = 1;
        intra_sf.intra_pruning_with_hog = 0;
        intra_sf.chroma_intra_pruning_with_hog = 0;
        intra_sf.prune_palette_search_level = 0;
        intra_sf.prune_luma_palette_size_search_level = 0;
        for i in 0..TX_SIZES as usize {
            intra_sf.intra_y_mode_mask[i] = INTRA_ALL as i32;
            intra_sf.intra_uv_mode_mask[i] = UV_INTRA_ALL as i32;
        }
        intra_sf.disable_smooth_intra = 0;
        intra_sf.prune_smooth_intra_mode_for_chroma = false;
        intra_sf.prune_filter_intra_level = 0;
        intra_sf.prune_chroma_modes_using_luma_winner = 0;
        intra_sf.cfl_search_range = 3;
        intra_sf.top_intra_model_count_allowed = TOP_INTRA_MODEL_COUNT;
        intra_sf.adapt_top_model_rd_count_using_neighbors = 0;
        intra_sf.early_term_chroma_palette_size_search = 0;
        intra_sf.skip_filter_intra_in_inter_frames = 0;
        intra_sf.prune_luma_odd_delta_angles_in_intra = 0;
    }

    fn init_tx_sf(tx_sf: &mut TX_SPEED_FEATURES) {
        tx_sf.inter_tx_size_search_init_depth_sqr = 0;
        tx_sf.inter_tx_size_search_init_depth_rect = 0;
        tx_sf.intra_tx_size_search_init_depth_rect = 0;
        tx_sf.intra_tx_size_search_init_depth_sqr = 0;
        tx_sf.tx_size_search_lgr_block = 0;
        tx_sf.model_based_prune_tx_search_level = 0;
        tx_sf.tx_type_search.prune_2d_txfm_mode = TX_TYPE_PRUNE_1 as TX_TYPE_PRUNE_MODE;
        tx_sf.tx_type_search.ml_tx_split_thresh = 8500;
        tx_sf.tx_type_search.use_skip_flag_prediction = 1;
        tx_sf.tx_type_search.use_reduced_intra_txset = 0;
        tx_sf.tx_type_search.fast_intra_tx_type_search = 0;
        tx_sf.tx_type_search.fast_inter_tx_type_prob_thresh = i32::MAX;
        tx_sf.tx_type_search.skip_tx_search = 0;
        tx_sf.tx_type_search.prune_tx_type_using_stats = 0;
        tx_sf.tx_type_search.prune_tx_type_est_rd = 0;
        tx_sf.tx_type_search.winner_mode_tx_type_pruning = 0;
        tx_sf.txb_split_cap = 1;
        tx_sf.adaptive_txb_search_level = 0;
        tx_sf.refine_fast_tx_search_results = 1;
        tx_sf.prune_tx_size_level = 0;
        tx_sf.prune_intra_tx_depths_using_nn = false;
        tx_sf.use_rd_based_breakout_for_intra_tx_search = false;
        tx_sf.prune_inter_tx_split_rd_eval_lvl = 0;
        tx_sf.use_chroma_trellis_rd_mult = 0;
    }

    fn init_rd_sf(
        rd_sf: &mut RD_CALC_SPEED_FEATURES,
        disable_trellis_quant: i32,
        is_lossless: bool,
    ) {
        if disable_trellis_quant == 3 {
            rd_sf.optimize_coefficients = if !is_lossless {
                NO_ESTIMATE_YRD_TRELLIS_OPT as TRELLIS_OPT_TYPE
            } else {
                NO_TRELLIS_OPT as TRELLIS_OPT_TYPE
            };
        } else if disable_trellis_quant == 2 {
            rd_sf.optimize_coefficients = if !is_lossless {
                FINAL_PASS_TRELLIS_OPT as TRELLIS_OPT_TYPE
            } else {
                NO_TRELLIS_OPT as TRELLIS_OPT_TYPE
            };
        } else if disable_trellis_quant == 0 {
            rd_sf.optimize_coefficients = if is_lossless {
                NO_TRELLIS_OPT as TRELLIS_OPT_TYPE
            } else {
                FULL_TRELLIS_OPT as TRELLIS_OPT_TYPE
            };
        } else if disable_trellis_quant == 1 {
            rd_sf.optimize_coefficients = NO_TRELLIS_OPT as TRELLIS_OPT_TYPE;
        } else {
            c_assert!(
                false,
                c"0 && \"Invalid disable_trellis_quant value\"",
                c"upstream/aom/av1/encoder/speed_features.c",
                2513,
                c"init_rd_sf"
            );
        }
        rd_sf.use_mb_rd_hash = 0;
        rd_sf.simple_model_rd_from_var = 0;
        rd_sf.tx_domain_dist_level = 0;
        rd_sf.tx_domain_dist_thres_level = 0;
        rd_sf.perform_coeff_opt = 0;
    }

    fn init_winner_mode_sf(winner_mode_sf: &mut WINNER_MODE_SPEED_FEATURES) {
        winner_mode_sf.motion_mode_for_winner_cand = 0;
        winner_mode_sf.tx_size_search_level = 0;
        winner_mode_sf.enable_winner_mode_for_coeff_opt = 0;
        winner_mode_sf.enable_winner_mode_for_tx_size_srch = 0;
        winner_mode_sf.enable_winner_mode_for_use_tx_domain_dist = 0;
        winner_mode_sf.multi_winner_mode_type = 0 as MULTI_WINNER_MODE_TYPE;
        winner_mode_sf.dc_blk_pred_level = 0;
        winner_mode_sf.winner_mode_ifs = 0;
        winner_mode_sf.prune_winner_mode_eval_level = 0;
    }

    fn init_lpf_sf(lpf_sf: &mut LOOP_FILTER_SPEED_FEATURES) {
        lpf_sf.disable_loop_restoration_chroma = 0;
        lpf_sf.disable_loop_restoration_luma = 0;
        lpf_sf.min_lr_unit_size = RESTORATION_PROC_UNIT_SIZE;
        lpf_sf.max_lr_unit_size = RESTORATION_UNITSIZE_MAX;
        lpf_sf.prune_wiener_based_on_src_var = 0;
        lpf_sf.prune_sgr_based_on_wiener = 0;
        lpf_sf.enable_sgr_ep_pruning = 0;
        lpf_sf.reduce_wiener_window_size = 0;
        lpf_sf.adaptive_luma_loop_filter_skip = 0;
        lpf_sf.skip_loop_filter_using_filt_error = 0;
        lpf_sf.lpf_pick = LPF_PICK_FROM_FULL_IMAGE as LPF_PICK_METHOD;
        lpf_sf.use_coarse_filter_level_search = 0;
        lpf_sf.cdef_pick_method = CDEF_FULL_SEARCH;
        lpf_sf.zero_low_cdef_strengths = false;
        lpf_sf.dual_sgr_penalty_level = 0;
        lpf_sf.disable_wiener_filter = false;
        lpf_sf.disable_sgr_filter = false;
        lpf_sf.disable_wiener_coeff_refine_search = false;
        lpf_sf.use_downsampled_wiener_stats = 0;
        lpf_sf.switchable_lr_with_bias_level = 0;
        lpf_sf.adaptive_cdef_mode = 0;
    }

    fn init_rt_sf(rt_sf: &mut REAL_TIME_SPEED_FEATURES) {
        rt_sf.check_intra_pred_nonrd = 0;
        rt_sf.skip_intra_pred = 0;
        rt_sf.estimate_motion_for_var_based_partition = 0;
        rt_sf.nonrd_check_partition_merge_mode = 0;
        rt_sf.nonrd_check_partition_split = 0;
        rt_sf.mode_search_skip_flags = 0;
        rt_sf.nonrd_prune_ref_frame_search = 0;
        rt_sf.use_nonrd_pick_mode = 0;
        rt_sf.discount_color_cost = 0;
        rt_sf.use_nonrd_altref_frame = 0;
        rt_sf.use_comp_ref_nonrd = 0;
        rt_sf.use_real_time_ref_set = 0;
        rt_sf.short_circuit_low_temp_var = 0;
        rt_sf.reuse_inter_pred_nonrd = 0;
        rt_sf.num_inter_modes_for_tx_search = i32::MAX;
        rt_sf.use_nonrd_filter_search = 0;
        rt_sf.use_simple_rd_model = 0;
        rt_sf.hybrid_intra_pickmode = 0;
        rt_sf.prune_palette_search_nonrd = 0;
        rt_sf.source_metrics_sb_nonrd = 0;
        rt_sf.overshoot_detection_cbr = NO_DETECTION as OVERSHOOT_DETECTION_CBR;
        rt_sf.check_scene_detection = 0;
        rt_sf.rc_adjust_keyframe = 0;
        rt_sf.rc_compute_spatial_var_sc_kf = 0;
        rt_sf.prefer_large_partition_blocks = 0;
        rt_sf.use_temporal_noise_estimate = 0;
        rt_sf.fullpel_search_step_param = 0;
        for mask in rt_sf
            .intra_y_mode_bsize_mask_nrd
            .iter_mut()
            .take(BLOCK_SIZES as usize)
        {
            *mask = INTRA_ALL as i32;
        }
        rt_sf.prune_hv_pred_modes_using_src_sad = false;
        rt_sf.nonrd_aggressive_skip = 0;
        rt_sf.skip_cdef_sb = 0;
        rt_sf.force_large_partition_blocks_intra = 0;
        rt_sf.skip_tx_no_split_var_based_partition = 0;
        rt_sf.skip_newmv_mode_based_on_sse = 0;
        rt_sf.gf_length_lvl = 0;
        rt_sf.prune_inter_modes_with_golden_ref = 0;
        rt_sf.prune_inter_modes_wrt_gf_arf_based_on_sad = 0;
        rt_sf.prune_inter_modes_using_temp_var = 0;
        rt_sf.reduce_mv_pel_precision_highmotion = 0;
        rt_sf.reduce_mv_pel_precision_lowcomplex = 0;
        rt_sf.prune_intra_mode_based_on_mv_range = BLOCK_4X4;
        rt_sf.var_part_split_threshold_shift = 7;
        rt_sf.gf_refresh_based_on_qp = 0;
        rt_sf.use_rtc_tf = 0;
        rt_sf.use_idtx_nonrd = 0;
        rt_sf.prune_idtx_nonrd = 0;
        rt_sf.dct_only_palette_nonrd = 0;
        rt_sf.part_early_exit_zeromv = 0;
        rt_sf.sse_early_term_inter_search = EARLY_TERM_DISABLED;
        rt_sf.skip_lf_screen = 0;
        rt_sf.thresh_active_maps_skip_lf_cdef = 100;
        rt_sf.sad_based_adp_altref_lag = 0;
        rt_sf.partition_direct_merging = 0;
        rt_sf.var_part_based_on_qidx = 0;
        rt_sf.tx_size_level_based_on_qstep = 0;
        rt_sf.vbp_prune_16x16_split_using_min_max_sub_blk_var = false;
        rt_sf.prune_compoundmode_with_singlecompound_var = false;
        rt_sf.frame_level_mode_cost_update = false;
        rt_sf.prune_h_pred_using_best_mode_so_far = false;
        rt_sf.enable_intra_mode_pruning_using_neighbors = false;
        rt_sf.prune_intra_mode_using_best_sad_so_far = false;
        rt_sf.check_only_zero_zeromv_on_large_blocks = false;
        rt_sf.disable_cdf_update_non_reference_frame = false;
        rt_sf.prune_compoundmode_with_singlemode_var = false;
        rt_sf.skip_compound_based_on_var = false;
        rt_sf.set_zeromv_skip_based_on_source_sad = 1;
        rt_sf.use_adaptive_subpel_search = false;
        rt_sf.screen_content_cdef_filter_qindex_thresh = 0;
        rt_sf.enable_ref_short_signaling = false;
        rt_sf.check_globalmv_on_single_ref = true;
        rt_sf.increase_color_thresh_palette = false;
        rt_sf.selective_cdf_update = 0;
        rt_sf.rt_use_intrabc = 0;
        rt_sf.rt_prune_intrabc_nonrd = 0;
        rt_sf.rt_intrabc_miss_mode = 0;
        rt_sf.force_only_last_ref = 0;
        rt_sf.higher_thresh_scene_detection = 1;
        rt_sf.skip_newmv_flat_blocks_screen = 0;
        rt_sf.skip_encoding_non_reference_slide_change = 0;
        rt_sf.rc_faster_convergence_static = 0;
        rt_sf.skip_newmv_mode_sad_screen = 0;
    }

    pub(crate) fn finalize_framesize_independent(
        sf: &mut SPEED_FEATURES,
        winner_mode_params: &mut WinnerModeParams,
        speed: i32,
        enable_tx_size_search: bool,
        num_workers: i32,
        row_mt: bool,
        is_stat_gen: bool,
        is_one_pass_no_stats: bool,
        gf_cbr_boost_pct: u32,
    ) {
        if !enable_tx_size_search && sf.rt_sf.use_nonrd_pick_mode == 0 {
            sf.winner_mode_sf.tx_size_search_level = 3;
        }
        if num_workers > 1 && speed >= 5 {
            sf.lpf_sf.disable_sgr_filter = true;
            sf.lpf_sf.disable_wiener_filter = true;
        }
        let mesh_speed = speed.min(5) as usize;
        for i in 0..MAX_MESH_STEP as usize {
            sf.mv_sf.mesh_patterns[i] = GOOD_QUALITY_MESH_PATTERNS[mesh_speed][i];
            sf.mv_sf.intrabc_mesh_patterns[i] = INTRABC_MESH_PATTERNS[mesh_speed][i];
        }
        if is_stat_gen {
            sf.rd_sf.optimize_coefficients = NO_TRELLIS_OPT as TRELLIS_OPT_TYPE;
        }
        if is_one_pass_no_stats {
            sf.hl_sf.recode_loop = DISALLOW_RECODE as RECODE_LOOP_TYPE;
        }
        c_assert!(
            sf.rd_sf.tx_domain_dist_thres_level >= 0 && sf.rd_sf.tx_domain_dist_thres_level < 4,
            c"cpi->sf.rd_sf.tx_domain_dist_thres_level >= 0 && cpi->sf.rd_sf.tx_domain_dist_thres_level < 4",
            c"upstream/aom/av1/encoder/speed_features.c",
            2812,
            c"av1_set_speed_features_framesize_independent"
        );
        winner_mode_params.tx_domain_dist_threshold =
            TX_DOMAIN_DIST_THRESHOLDS[sf.rd_sf.tx_domain_dist_thres_level as usize];
        c_assert!(
            sf.rd_sf.tx_domain_dist_level >= 0 && sf.rd_sf.tx_domain_dist_level < 4,
            c"cpi->sf.rd_sf.tx_domain_dist_level >= 0 && cpi->sf.rd_sf.tx_domain_dist_level < TX_DOMAIN_DIST_LEVELS",
            c"upstream/aom/av1/encoder/speed_features.c",
            2818,
            c"av1_set_speed_features_framesize_independent"
        );
        winner_mode_params.use_transform_domain_distortion =
            TX_DOMAIN_DIST_TYPES[sf.rd_sf.tx_domain_dist_level as usize];
        c_assert!(
            sf.rd_sf.perform_coeff_opt >= 0 && sf.rd_sf.perform_coeff_opt < 9,
            c"cpi->sf.rd_sf.perform_coeff_opt >= 0 && cpi->sf.rd_sf.perform_coeff_opt < 9",
            c"upstream/aom/av1/encoder/speed_features.c",
            2825,
            c"av1_set_speed_features_framesize_independent"
        );
        winner_mode_params.coeff_opt_thresholds =
            COEFF_OPT_THRESHOLDS[sf.rd_sf.perform_coeff_opt as usize];
        c_assert!(
            sf.tx_sf.tx_type_search.use_skip_flag_prediction >= 0
                && sf.tx_sf.tx_type_search.use_skip_flag_prediction < 3,
            c"cpi->sf.tx_sf.tx_type_search.use_skip_flag_prediction >= 0 && cpi->sf.tx_sf.tx_type_search.use_skip_flag_prediction < 3",
            c"upstream/aom/av1/encoder/speed_features.c",
            2832,
            c"av1_set_speed_features_framesize_independent"
        );
        winner_mode_params.skip_txfm_level =
            PREDICT_SKIP_LEVELS[sf.tx_sf.tx_type_search.use_skip_flag_prediction as usize];
        c_assert!(
            sf.winner_mode_sf.tx_size_search_level >= 0
                && sf.winner_mode_sf.tx_size_search_level <= 3,
            c"cpi->sf.winner_mode_sf.tx_size_search_level >= 0 && cpi->sf.winner_mode_sf.tx_size_search_level <= 3",
            c"upstream/aom/av1/encoder/speed_features.c",
            2840,
            c"av1_set_speed_features_framesize_independent"
        );
        winner_mode_params.tx_size_search_methods =
            TX_SIZE_SEARCH_METHODS[sf.winner_mode_sf.tx_size_search_level as usize];
        winner_mode_params.predict_dc_level =
            PREDICT_DC_LEVELS[sf.winner_mode_sf.dc_blk_pred_level as usize];

        if row_mt && num_workers > 1 {
            if sf.inter_sf.inter_mode_rd_model_estimation == 1 {
                sf.inter_sf.inter_mode_rd_model_estimation = 2;
            }
            if sf.gm_sf.gm_search_type as i32 != GM_DISABLE_SEARCH as i32
                && num_workers >= GM_AVAILABLE_REFERENCE_FRAMES[sf.gm_sf.gm_search_type as usize]
            {
                sf.gm_sf.prune_ref_frame_for_gm_search = 0;
            }
        }
        if gf_cbr_boost_pct > 0 {
            sf.rt_sf.gf_refresh_based_on_qp = 0;
        }
    }

    pub(crate) fn set_good_speed_features_lc_dec_qindex_dependent(
        width: i32,
        height: i32,
        sf: &mut SPEED_FEATURES,
        speed: i32,
    ) {
        if !(1..=3).contains(&speed) {
            return;
        }
        let min_dim = width.min(height);
        let is_between_608p_and_1080p = (608..=1080).contains(&min_dim);
        let is_vertical_video = width < height;
        sf.interp_sf.use_more_sharp_interp = 0;
        if is_vertical_video && is_between_608p_and_1080p {
            sf.lpf_sf.min_lr_unit_size = RESTORATION_UNITSIZE_MAX >> 1;
            sf.lpf_sf.max_lr_unit_size = RESTORATION_UNITSIZE_MAX >> 1;
        }
    }

    pub(crate) struct QindexDepInput {
        pub width: i32,
        pub height: i32,
        pub base_qindex: i32,
        pub boosted: bool,
        pub is_intra_only: bool,
        pub is_arf2_bwd_type: bool,
        pub allow_screen_content_tools: bool,
        pub mode: MODE,
        pub tuning: aom_tune_metric,
        pub is_stat_gen: bool,
        pub enable_low_complexity_decode: bool,
    }

    pub(crate) fn set_speed_features_qindex_dependent(
        input: &QindexDepInput,
        sf: &mut SPEED_FEATURES,
        winner_mode_params: &mut WinnerModeParams,
        speed: i32,
    ) {
        let min_dim = input.width.min(input.height);
        let is_480p_or_lesser = min_dim <= 480;
        let is_480p_or_larger = min_dim >= 480;
        let is_720p_or_larger = min_dim >= 720;
        let is_1080p_or_larger = min_dim >= 1080;
        let is_1440p_or_larger = min_dim >= 1440;
        let base_qindex = input.base_qindex;
        let boosted = input.boosted;

        if input.mode as i32 == ALLINTRA as i32
            || input.tuning as u32 == AOM_TUNE_IQ as u32
            || input.tuning as u32 == AOM_TUNE_SSIMULACRA2 as u32
        {
            if base_qindex <= 140 {
                sf.lpf_sf.zero_low_cdef_strengths = true;
            }
        }
        if input.mode as i32 == REALTIME as i32 {
            if speed >= 6 {
                let qindex_thresh = if boosted {
                    190
                } else if is_720p_or_larger {
                    120
                } else {
                    150
                };
                sf.part_sf.adjust_var_based_rd_partitioning = if input.is_intra_only {
                    0
                } else {
                    i32::from(base_qindex > qindex_thresh)
                };
            }
            return;
        }
        if speed == 0 {
            let qindex_thresh_0 = if boosted {
                70
            } else if input.is_arf2_bwd_type {
                110
            } else {
                140
            };
            if !is_720p_or_larger && base_qindex <= qindex_thresh_0 {
                sf.part_sf.simple_motion_search_split = if input.allow_screen_content_tools {
                    1
                } else {
                    2
                };
                sf.part_sf.simple_motion_search_early_term_none = 1;
                sf.tx_sf.model_based_prune_tx_search_level = 0;
            }
            if is_720p_or_larger && base_qindex <= 128 {
                sf.rd_sf.perform_coeff_opt = 2 + i32::from(is_1080p_or_larger);
                winner_mode_params.coeff_opt_thresholds =
                    COEFF_OPT_THRESHOLDS[sf.rd_sf.perform_coeff_opt as usize];
                sf.part_sf.simple_motion_search_split = if input.allow_screen_content_tools {
                    1
                } else {
                    2
                };
                sf.tx_sf.inter_tx_size_search_init_depth_rect = 1;
                sf.tx_sf.inter_tx_size_search_init_depth_sqr = 1;
                sf.tx_sf.intra_tx_size_search_init_depth_rect = 1;
                sf.tx_sf.model_based_prune_tx_search_level = 0;
                if is_1080p_or_larger && base_qindex <= 108 {
                    sf.inter_sf.selective_ref_frame = 2;
                    sf.rd_sf.tx_domain_dist_level = if boosted { 1 } else { 2 };
                    sf.rd_sf.tx_domain_dist_thres_level = 1;
                    sf.part_sf.simple_motion_search_early_term_none = 1;
                    sf.tx_sf.tx_type_search.ml_tx_split_thresh = 4000;
                    sf.interp_sf.cb_pred_filter_search = 0;
                    sf.tx_sf.tx_type_search.prune_2d_txfm_mode =
                        TX_TYPE_PRUNE_2 as TX_TYPE_PRUNE_MODE;
                    sf.tx_sf.tx_type_search.skip_tx_search = 1;
                }
            }
        }
        if speed >= 2 {
            let aggr = (speed - 2).min(4) as usize;
            const QINDEX_THRESH1: [i32; 4] = [50, 50, 80, 100];
            const QINDEX_THRESH2: [i32; 4] = [80, 100, 120, 160];
            if aggr <= 1 {
                let qthresh2 = if aggr == 0 && !is_480p_or_larger {
                    70
                } else {
                    QINDEX_THRESH2[aggr]
                };
                let qindex_thresh_1 = if input.allow_screen_content_tools {
                    QINDEX_THRESH1[aggr]
                } else {
                    qthresh2
                };
                if base_qindex <= qindex_thresh_1 && !boosted {
                    sf.part_sf.ext_partition_eval_thresh = BLOCK_128X128;
                }
            } else if aggr <= 2 {
                let qindex_thresh_1 = if boosted {
                    QINDEX_THRESH1[aggr]
                } else {
                    QINDEX_THRESH2[aggr]
                };
                if base_qindex <= qindex_thresh_1 && !input.is_intra_only {
                    sf.part_sf.ext_partition_eval_thresh = BLOCK_128X128;
                }
            } else if aggr <= 3 {
                if !is_480p_or_larger
                    || (!is_720p_or_larger
                        && !input.is_intra_only
                        && !input.allow_screen_content_tools)
                {
                    sf.part_sf.ext_partition_eval_thresh = BLOCK_128X128;
                } else {
                    let qindex_thresh_1 = if boosted {
                        QINDEX_THRESH1[aggr]
                    } else {
                        QINDEX_THRESH2[aggr]
                    };
                    if base_qindex <= qindex_thresh_1 && !input.is_intra_only {
                        sf.part_sf.ext_partition_eval_thresh = BLOCK_128X128;
                    }
                }
            } else {
                sf.part_sf.ext_partition_eval_thresh = BLOCK_128X128;
            }
        }
        if speed >= 3 {
            let aggr_0 = usize::from(speed > 4);
            const QINDEX_THRESH_2: [i32; 2] = [65, 80];
            if base_qindex <= QINDEX_THRESH_2[aggr_0] && !boosted && is_480p_or_larger {
                sf.part_sf.rect_partition_eval_thresh = BLOCK_8X8 as i32;
            }
        }
        if speed <= 2 {
            if !input.is_stat_gen {
                let aggr_1 = speed as usize;
                if !is_720p_or_larger {
                    const MS_QINDEX_THRESH: [[i32; 2]; 3] = [[200, 70], [170, 50], [170, 40]];
                    if base_qindex > MS_QINDEX_THRESH[aggr_1][0] {
                        sf.mv_sf.search_method = CLAMPED_DIAMOND as SEARCH_METHODS;
                        sf.tpl_sf.search_method = CLAMPED_DIAMOND as SEARCH_METHODS;
                    } else if base_qindex > MS_QINDEX_THRESH[aggr_1][1] {
                        sf.mv_sf.search_method = NSTEP_8PT as SEARCH_METHODS;
                    }
                } else {
                    const MS_QINDEX_THRESH_0: [[i32; 2]; 3] = [[MAXQ, 200], [MAXQ, -1], [200, -1]];
                    const MOTION_SEARCH_METHOD: [[SEARCH_METHODS; 2]; 3] = [
                        [NSTEP_8PT as SEARCH_METHODS, NSTEP_8PT as SEARCH_METHODS],
                        [NSTEP_8PT as SEARCH_METHODS, DIAMOND as SEARCH_METHODS],
                        [NSTEP_8PT as SEARCH_METHODS, DIAMOND as SEARCH_METHODS],
                    ];
                    if base_qindex > MS_QINDEX_THRESH_0[aggr_1][0] {
                        sf.mv_sf.search_method = DIAMOND as SEARCH_METHODS;
                        sf.tpl_sf.search_method = DIAMOND as SEARCH_METHODS;
                    } else if base_qindex > MS_QINDEX_THRESH_0[aggr_1][1] {
                        sf.mv_sf.search_method = MOTION_SEARCH_METHOD[aggr_1][0];
                        sf.tpl_sf.search_method = MOTION_SEARCH_METHOD[aggr_1][1];
                    }
                }
            }
            sf.part_sf.less_rectangular_check_level = 1;
        }
        if speed == 3 {
            sf.part_sf.less_rectangular_check_level = if base_qindex >= 170 { 1 } else { 2 };
        }
        if speed >= 4 {
            if !boosted && !input.is_arf2_bwd_type {
                const QINDEX_LOW: [i32; 2] = [100, 60];
                const QINDEX_HIGH: [i32; 2] = [180, 160];
                let idx = usize::from(is_720p_or_larger);
                if base_qindex <= QINDEX_LOW[idx] || base_qindex > QINDEX_HIGH[idx] {
                    sf.lpf_sf.disable_sgr_filter = true;
                    sf.lpf_sf.disable_wiener_coeff_refine_search = true;
                }
            }
            sf.part_sf.less_rectangular_check_level = 2;
        }
        if speed == 1 && base_qindex <= 200 && !boosted && !input.is_arf2_bwd_type {
            sf.inter_sf.reuse_mask_search_results = 1;
        }
        if speed == 5 && !(input.is_intra_only || input.allow_screen_content_tools) {
            const QINDEX: [i32; 2] = [256, 128];
            if base_qindex < QINDEX[usize::from(is_480p_or_larger)] {
                sf.tx_sf.tx_type_search.winner_mode_tx_type_pruning = 3;
            }
        }
        if speed >= 5 && input.allow_screen_content_tools && base_qindex < 128 && is_480p_or_lesser
        {
            sf.part_sf.prune_sub_8x8_partition_level = 0;
        }
        sf.lpf_sf.min_lr_unit_size = RESTORATION_PROC_UNIT_SIZE;
        sf.lpf_sf.max_lr_unit_size = RESTORATION_UNITSIZE_MAX;
        if speed >= 1 {
            if is_1440p_or_larger {
                sf.lpf_sf.min_lr_unit_size = RESTORATION_UNITSIZE_MAX;
            } else if is_720p_or_larger {
                sf.lpf_sf.min_lr_unit_size = RESTORATION_UNITSIZE_MAX >> 1;
            }
        }
        if speed >= 3 || (input.mode as i32 == ALLINTRA as i32 && speed >= 1) {
            if base_qindex <= 96 && !is_1440p_or_larger {
                sf.lpf_sf.min_lr_unit_size = RESTORATION_UNITSIZE_MAX >> 1;
                sf.lpf_sf.max_lr_unit_size = RESTORATION_UNITSIZE_MAX >> 1;
            } else {
                sf.lpf_sf.min_lr_unit_size = RESTORATION_UNITSIZE_MAX;
                sf.lpf_sf.max_lr_unit_size = RESTORATION_UNITSIZE_MAX;
            }
        }
        if input.enable_low_complexity_decode && input.mode as i32 == GOOD as i32 {
            set_good_speed_features_lc_dec_qindex_dependent(input.width, input.height, sf, speed);
        }
    }

    #[inline]
    pub(super) fn needs_lc_update_type(oxcf: &AV1EncoderConfig, speed: i32) -> bool {
        oxcf.mode as i32 == 0 && oxcf.enable_low_complexity_decode != 0 && (1..=3).contains(&speed)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_framesize_dependent(
        oxcf: &AV1EncoderConfig,
        rc: &RATE_CONTROL,
        svc: &SVC,
        active_map_enabled: i32,
        refresh_frame: &RefreshFrameInfo,
        rtc_ref: &RTC_REF,
        gf_group: &GF_GROUP,
        gf_idx: usize,
        lc_update_type: FRAME_UPDATE_TYPE,
        dims: (i32, i32),
        cur_frame: &CurrentFrame,
        features: &FeatureFlags,
        use_svc: i32,
        num_workers: i32,
        flags: [bool; 5],
        sf: &mut SPEED_FEATURES,
        speed: i32,
    ) -> (u8, u8, Option<fractional_mv_step_fp>) {
        let (width, height) = dims;
        let [boosted, is_intra_only, is_lossless, psnr_calc_enabled, one_pass_rt_lag] = flags;
        let pyramid_level = cur_frame.pyramid_level;
        let allow_screen_content_tools = features.allow_screen_content_tools;
        let use_hbd = oxcf.use_highbitdepth;
        match oxcf.mode as i32 {
            0 => {
                let input = GoodFramesizeDepInput {
                    width,
                    height,
                    use_hbd,
                    boosted,
                    update_type: gf_group.update_type[gf_idx],
                    lc_update_type,
                    is_intra_only,
                    pyramid_level,
                    allow_screen_content_tools,
                    under_shoot_pct: oxcf.rc_cfg.under_shoot_pct,
                    over_shoot_pct: oxcf.rc_cfg.over_shoot_pct,
                    enable_low_complexity_decode: oxcf.enable_low_complexity_decode != 0,
                    tuning: oxcf.tune_cfg.tuning,
                };
                set_good_speed_feature_framesize_dependent(&input, sf, speed);
            }
            2 => set_allintra_speed_feature_framesize_dependent(width, height, use_hbd, sf, speed),
            1 => {
                let input = RtFramesizeDepInput {
                    width,
                    height,
                    frm_dim_width: oxcf.frm_dim_cfg.width,
                    frm_dim_height: oxcf.frm_dim_cfg.height,
                    boosted,
                    is_intra_only,
                    rtc_external_ratectrl: rc.rtc_external_ratectrl,
                    use_hbd,
                    aq_mode: oxcf.q_cfg.aq_mode,
                    use_svc,
                    content: oxcf.tune_cfg.content,
                    set_ref_frame_config: rtc_ref.set_ref_frame_config,
                    non_reference_frame: rtc_ref.non_reference_frame,
                    bias_recovery_frame: rtc_ref.bias_recovery_frame,
                    ref_frame_comp: rtc_ref.ref_frame_comp,
                    ref_golden: rtc_ref.reference[(GOLDEN_FRAME as usize) - 1],
                    ref_last2: rtc_ref.reference[(LAST2_FRAME as usize) - 1],
                    ref_altref: rtc_ref.reference[(ALTREF_FRAME as usize) - 1],
                    number_temporal_layers: svc.number_temporal_layers,
                    number_spatial_layers: svc.number_spatial_layers,
                    temporal_layer_id: svc.temporal_layer_id,
                    spatial_layer_id: svc.spatial_layer_id,
                    last_layer_dropped_0: svc.last_layer_dropped[0],
                    high_source_sad: rc.high_source_sad,
                    frame_source_sad: rc.frame_source_sad,
                    prev_avg_source_sad: rc.prev_avg_source_sad,
                    drop_frames_water_mark: oxcf.rc_cfg.drop_frames_water_mark,
                    high_motion_content_screen_rtc: rc.high_motion_content_screen_rtc,
                    max_block_source_sad: rc.max_block_source_sad,
                    percent_blocks_with_motion: rc.percent_blocks_with_motion,
                    is_src_frame_alt_ref: rc.is_src_frame_alt_ref,
                    is_lossless,
                    enable_superres: oxcf.superres_cfg.enable_superres,
                    psnr_calc_enabled,
                    active_map_enabled,
                    one_pass_rt_lag,
                    refresh_alt_ref_frame: refresh_frame.alt_ref_frame,
                };
                set_rt_speed_feature_framesize_dependent(&input, sf, speed);
            }
            _ => {}
        }
        if oxcf.row_mt
            && num_workers > 1
            && sf.inter_sf.mv_cost_upd_level as u32 == INTERNAL_COST_UPD_SBROW_SET as u32
        {
            sf.inter_sf.mv_cost_upd_level = INTERNAL_COST_UPD_SBROW;
        }
        let m_masked = u8::from(sf.inter_sf.disable_masked_comp == 0);
        let m_ii = u8::from(sf.inter_sf.disable_interintra_wedge_var_thresh != u32::MAX);
        let fp = select_subpel_search_fn(
            oxcf.unit_test_cfg.motion_vector_unit_test,
            sf.mv_sf.subpel_search_method,
        );
        (m_masked, m_ii, fp)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_framesize_independent(
        oxcf: &AV1EncoderConfig,
        rc: &RATE_CONTROL,
        svc: &SVC,
        gf_group: &GF_GROUP,
        gf_idx: usize,
        lc_update_type: FRAME_UPDATE_TYPE,
        dims: (i32, i32),
        cur_frame: &CurrentFrame,
        features: &FeatureFlags,
        fr_content_type: FRAME_CONTENT_TYPE,
        use_screen_content_tools: i32,
        num_workers: i32,
        flags: [bool; 6],
        sf: &mut SPEED_FEATURES,
        wmp: &mut WinnerModeParams,
        speed: i32,
    ) -> ((i32, u8, u8, u8), Option<fractional_mv_step_fp>) {
        let (width, height) = dims;
        let [boosted, is_intra_only, is_lossless, one_pass_rt_lag, is_stat_gen, has_no_stats] =
            flags;
        let frame_type = cur_frame.frame_type;
        let allow_screen_content_tools = features.allow_screen_content_tools;
        init_default_speed_features(sf, oxcf.algo_cfg.disable_trellis_quant, is_lossless);
        let is_graphics_or_sc =
            fr_content_type as i32 == FC_GRAPHICS_ANIMATION as i32 || use_screen_content_tools != 0;
        match oxcf.mode as i32 {
            0 => {
                let input = GoodFramesizeIndepInput {
                    boosted,
                    update_type: gf_group.update_type[gf_idx],
                    lc_update_type,
                    frame_type: gf_group.frame_type[gf_idx],
                    is_intra_only,
                    allow_screen_content_tools,
                    use_hbd: oxcf.use_highbitdepth,
                    enable_large_scale_tile: oxcf.tile_cfg.enable_large_scale_tile,
                    sharpness: oxcf.algo_cfg.sharpness,
                    is_graphics_or_sc,
                    enable_low_complexity_decode: oxcf.enable_low_complexity_decode != 0,
                    tuning: oxcf.tune_cfg.tuning,
                };
                set_good_speed_features_framesize_independent(&input, sf, speed);
            }
            2 => set_allintra_speed_features_framesize_independent(
                allow_screen_content_tools,
                oxcf.use_highbitdepth,
                is_graphics_or_sc,
                sf,
                speed,
            ),
            1 => {
                let input = RtFramesizeIndepInput {
                    boosted,
                    is_intra_only,
                    frame_type,
                    width,
                    height,
                    one_pass_rt_lag,
                    rtc_external_ratectrl: rc.rtc_external_ratectrl,
                    rc_mode: oxcf.rc_cfg.mode,
                    key_freq_max: oxcf.kf_cfg.key_freq_max,
                    enable_warped_motion: oxcf.motion_mode_cfg.enable_warped_motion,
                    number_spatial_layers: svc.number_spatial_layers,
                    content: oxcf.tune_cfg.content,
                    tuning: oxcf.tune_cfg.tuning,
                };
                set_rt_speed_features_framesize_independent(&input, sf, speed);
            }
            _ => {}
        }
        let is_one_pass_no_stats = oxcf.pass as u32 == AOM_RC_ONE_PASS as u32 && has_no_stats;
        finalize_framesize_independent(
            sf,
            wmp,
            speed,
            oxcf.txfm_cfg.enable_tx_size_search,
            num_workers,
            oxcf.row_mt,
            is_stat_gen,
            is_one_pass_no_stats,
            oxcf.rc_cfg.gf_cbr_boost_pct,
        );
        let masks = (
            i32::from(sf.inter_sf.use_dist_wtd_comp_flag as i32 != DIST_WTD_COMP_DISABLED as i32),
            u8::from(sf.interp_sf.disable_dual_filter == 0),
            u8::from(!sf.lpf_sf.disable_wiener_filter || !sf.lpf_sf.disable_sgr_filter),
            u8::from(sf.inter_sf.disable_interintra_wedge_var_thresh != u32::MAX),
        );
        let fp = select_subpel_search_fn(
            oxcf.unit_test_cfg.motion_vector_unit_test,
            sf.mv_sf.subpel_search_method,
        );
        (masks, fp)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_qindex_dependent(
        oxcf: &AV1EncoderConfig,
        dims: (i32, i32),
        base_qindex: i32,
        flags: [bool; 3],
        update_type: FRAME_UPDATE_TYPE,
        allow_screen_content_tools: bool,
        sf: &mut SPEED_FEATURES,
        wmp: &mut WinnerModeParams,
        speed: i32,
    ) -> Option<Option<fractional_mv_step_fp>> {
        let (width, height) = dims;
        let [boosted, is_intra_only, is_stat_gen] = flags;
        let input = QindexDepInput {
            width,
            height,
            base_qindex,
            boosted,
            is_intra_only,
            is_arf2_bwd_type: update_type as i32 == INTNL_ARF_UPDATE as i32,
            allow_screen_content_tools,
            mode: oxcf.mode,
            tuning: oxcf.tune_cfg.tuning,
            is_stat_gen,
            enable_low_complexity_decode: oxcf.enable_low_complexity_decode != 0,
        };
        set_speed_features_qindex_dependent(&input, sf, wmp, speed);
        (oxcf.mode as i32 != REALTIME as i32).then(|| {
            select_subpel_search_fn(
                oxcf.unit_test_cfg.motion_vector_unit_test,
                sf.mv_sf.subpel_search_method,
            )
        })
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_dep(
        ox: &AV1EncoderConfig,
        rc: &RATE_CONTROL,
        sv: &SVC,
        rf: &RefreshFrameInfo,
        rr: &RTC_REF,
        gg: &GF_GROUP,
        cf: &CurrentFrame,
        ft: &FeatureFlags,
        s: [i32; 7],
        psnr: bool,
        sf: &mut SPEED_FEATURES,
    ) -> (u8, u8, Option<fractional_mv_step_fp>) {
        let [gi, w, h, am, us, nw, speed] = s;
        let is_intra = cf.frame_type == KEY_FRAME as FRAME_TYPE
            || cf.frame_type == INTRA_ONLY_FRAME as FRAME_TYPE;
        let ut0 = gg.update_type[gi as usize];
        let boosted = is_intra
            || ut0 == ARF_UPDATE as FRAME_UPDATE_TYPE
            || ut0 == GF_UPDATE as FRAME_UPDATE_TYPE;
        let lc_ut = if needs_lc_update_type(ox, speed) {
            ut0
        } else {
            0
        };
        let lossless = ox.rc_cfg.best_allowed_q == 0 && ox.rc_cfg.worst_allowed_q == 0;
        let rt_lag = ox.pass == AOM_RC_ONE_PASS
            && ox.gf_cfg.lag_in_frames > 0
            && ox.mode == REALTIME as MODE;
        apply_framesize_dependent(
            ox,
            rc,
            sv,
            am,
            rf,
            rr,
            gg,
            gi as usize,
            lc_ut,
            (w, h),
            cf,
            ft,
            us,
            nw,
            [boosted, is_intra, lossless, psnr, rt_lag],
            sf,
            speed,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_indep(
        ox: &AV1EncoderConfig,
        rc: &RATE_CONTROL,
        sv: &SVC,
        gg: &GF_GROUP,
        cf: &CurrentFrame,
        ft: &FeatureFlags,
        s: [i32; 6],
        fct: FRAME_CONTENT_TYPE,
        b: [bool; 2],
        sf: &mut SPEED_FEATURES,
        wmp: &mut WinnerModeParams,
    ) -> ((i32, u8, u8, u8), Option<fractional_mv_step_fp>) {
        let [gi, w, h, sct, nw, speed] = s;
        let [stat_gen, no_stats] = b;
        let is_intra = cf.frame_type == KEY_FRAME as FRAME_TYPE
            || cf.frame_type == INTRA_ONLY_FRAME as FRAME_TYPE;
        let ut0 = gg.update_type[gi as usize];
        let boosted = is_intra
            || ut0 == ARF_UPDATE as FRAME_UPDATE_TYPE
            || ut0 == GF_UPDATE as FRAME_UPDATE_TYPE;
        let lc_ut = if needs_lc_update_type(ox, speed) {
            ut0
        } else {
            0
        };
        let lossless = ox.rc_cfg.best_allowed_q == 0 && ox.rc_cfg.worst_allowed_q == 0;
        let rt_lag = ox.pass == AOM_RC_ONE_PASS
            && ox.gf_cfg.lag_in_frames > 0
            && ox.mode == REALTIME as MODE;
        apply_framesize_independent(
            ox,
            rc,
            sv,
            gg,
            gi as usize,
            lc_ut,
            (w, h),
            cf,
            ft,
            fct,
            sct,
            nw,
            [boosted, is_intra, lossless, rt_lag, stat_gen, no_stats],
            sf,
            wmp,
            speed,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_qdep(
        ox: &AV1EncoderConfig,
        gg: &GF_GROUP,
        cf: &CurrentFrame,
        ft: &FeatureFlags,
        s: [i32; 5],
        stat_gen: bool,
        sf: &mut SPEED_FEATURES,
        wmp: &mut WinnerModeParams,
    ) -> Option<Option<fractional_mv_step_fp>> {
        let [gi, w, h, bq, speed] = s;
        let is_intra = cf.frame_type == KEY_FRAME as FRAME_TYPE
            || cf.frame_type == INTRA_ONLY_FRAME as FRAME_TYPE;
        let ut = gg.update_type[gi as usize];
        let boosted = is_intra
            || ut == ARF_UPDATE as FRAME_UPDATE_TYPE
            || ut == GF_UPDATE as FRAME_UPDATE_TYPE;
        apply_qindex_dependent(
            ox,
            (w, h),
            bq,
            [boosted, is_intra, stat_gen],
            ut,
            ft.allow_screen_content_tools,
            sf,
            wmp,
            speed,
        )
    }
}

// SAFETY: caller guarantees `cpi` is a valid initialized `AV1_COMP` called
// single-threaded during frame setup, with valid `ppi`, `common.seq_params`,
// and `oxcf`.
pub unsafe extern "C-unwind" fn av1_set_speed_features_framesize_dependent(
    cpi: *mut AV1_COMP,
    speed: i32,
) {
    let (cm, ppi) = (&raw const (*cpi).common, *(&raw const (*cpi).ppi));
    let (ox, rc) = (&*(&raw const (*cpi).oxcf), &*(&raw const (*cpi).rc));
    let sv = &*(&raw const (*cpi).svc);
    let rf = &*(&raw const (*cpi).refresh_frame);
    let rr = &*(&raw const (*ppi).rtc_ref);
    let gg = &*(&raw const (*ppi).gf_group);
    let cf = &*(&raw const (*cm).current_frame);
    let ft = &*(&raw const (*cm).features);
    let (w, h) = (*(&raw const (*cm).width), *(&raw const (*cm).height));
    let gi = i32::from(*(&raw const (*cpi).gf_frame_index));
    let am = *(&raw const (*cpi).active_map.enabled);
    let us = *(&raw const (*ppi).use_svc);
    let nw = *(&raw const (*cpi).mt_info.num_workers);
    let psnr = is_psnr_calc_enabled(cpi) != 0;
    let (s, sf) = ([gi, w, h, am, us, nw, speed], &mut *(&raw mut (*cpi).sf));
    let (mm, mi, fp) = core_impl::apply_dep(ox, rc, sv, rf, rr, gg, cf, ft, s, psnr, sf);
    if *(&raw const (*ppi).seq_params_locked) == 0 {
        let sp = *(&raw const (*cm).seq_params);
        *(&raw mut (*sp).enable_masked_compound) &= mm;
        *(&raw mut (*sp).enable_interintra_compound) &= mi;
    }
    *(&raw mut (*cpi).mv_search_params.find_fractional_mv_step) = fp;
}

// SAFETY: caller guarantees `cpi` is a valid initialized `AV1_COMP` called
// single-threaded during frame setup, with valid `ppi`, `common.seq_params`,
// and `oxcf`.
pub unsafe extern "C-unwind" fn av1_set_speed_features_framesize_independent(
    cpi: *mut AV1_COMP,
    speed: i32,
) {
    let (cm, ppi) = (&raw const (*cpi).common, *(&raw const (*cpi).ppi));
    let (ox, rc) = (&*(&raw const (*cpi).oxcf), &*(&raw const (*cpi).rc));
    let (sv, gg) = (&*(&raw const (*cpi).svc), &*(&raw const (*ppi).gf_group));
    let cf = &*(&raw const (*cm).current_frame);
    let ft = &*(&raw const (*cm).features);
    let (w, h) = (*(&raw const (*cm).width), *(&raw const (*cm).height));
    let gi = i32::from(*(&raw const (*cpi).gf_frame_index));
    let nw = *(&raw const (*cpi).mt_info.num_workers);
    let fct = *(&raw const (*cpi).twopass_frame.fr_content_type);
    let sct = *(&raw const (*cpi).use_screen_content_tools);
    let b = [
        is_stat_generation_stage(cpi) != 0,
        has_no_stats_stage(cpi) != 0,
    ];
    let sf = &mut *(&raw mut (*cpi).sf);
    let wmp = &mut *(&raw mut (*cpi).winner_mode_params);
    let s = [gi, w, h, sct, nw, speed];
    let (m, fp) = core_impl::apply_indep(ox, rc, sv, gg, cf, ft, s, fct, b, sf, wmp);
    if *(&raw const (*ppi).seq_params_locked) == 0 {
        let sp = *(&raw const (*cm).seq_params);
        *(&raw mut (*sp).order_hint_info.enable_dist_wtd_comp) &= m.0;
        *(&raw mut (*sp).enable_dual_filter) &= m.1;
        *(&raw mut (*sp).enable_restoration) &= m.2;
        *(&raw mut (*sp).enable_interintra_compound) &= m.3;
    }
    *(&raw mut (*cpi).mv_search_params.find_fractional_mv_step) = fp;
}

// SAFETY: caller guarantees `cpi` is a valid initialized `AV1_COMP` called
// single-threaded during frame setup, with valid `ppi`, `common`, and `oxcf`.
pub unsafe extern "C-unwind" fn av1_set_speed_features_qindex_dependent(
    cpi: *mut AV1_COMP,
    speed: i32,
) {
    let (cm, ppi) = (&raw const (*cpi).common, *(&raw const (*cpi).ppi));
    let (ox, gg) = (&*(&raw const (*cpi).oxcf), &*(&raw const (*ppi).gf_group));
    let cf = &*(&raw const (*cm).current_frame);
    let ft = &*(&raw const (*cm).features);
    let (w, h) = (*(&raw const (*cm).width), *(&raw const (*cm).height));
    let gi = i32::from(*(&raw const (*cpi).gf_frame_index));
    let bq = *(&raw const (*cm).quant_params.base_qindex);
    let sf = &mut *(&raw mut (*cpi).sf);
    let wmp = &mut *(&raw mut (*cpi).winner_mode_params);
    let sg = is_stat_generation_stage(cpi) != 0;
    let s = [gi, w, h, bq, speed];
    if let Some(fp) = core_impl::apply_qdep(ox, gg, cf, ft, s, sg, sf, wmp) {
        *(&raw mut (*cpi).mv_search_params.find_fractional_mv_step) = fp;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::MaybeUninit;

    fn zeroed_sf() -> Box<SPEED_FEATURES> {
        // SAFETY: SPEED_FEATURES consists solely of integer, bool, fixed array,
        // and Option<fn> fields, all valid when zero-initialized.
        unsafe { Box::new(MaybeUninit::<SPEED_FEATURES>::zeroed().assume_init()) }
    }

    fn zeroed_wmp() -> WinnerModeParams {
        // SAFETY: WinnerModeParams consists solely of integer arrays.
        unsafe { MaybeUninit::<WinnerModeParams>::zeroed().assume_init() }
    }

    #[test]
    fn default_and_allintra_presets_across_speeds() {
        for speed in 0..=9 {
            let mut sf = zeroed_sf();
            let mut wmp = zeroed_wmp();
            core_impl::init_default_speed_features(&mut sf, 0, false);
            core_impl::set_allintra_speed_features_framesize_independent(
                true, false, false, &mut sf, speed,
            );
            core_impl::set_allintra_speed_feature_framesize_dependent(
                1920, 1080, false, &mut sf, speed,
            );
            core_impl::finalize_framesize_independent(
                &mut sf, &mut wmp, speed, true, 1, false, false, false, 0,
            );
            assert!(sf.tx_sf.tx_type_search.prune_2d_txfm_mode <= 4);
            assert!(core_impl::select_subpel_search_fn(0, sf.mv_sf.subpel_search_method).is_some());
        }
    }

    #[test]
    fn good_and_qindex_dependent_presets() {
        let mut sf = zeroed_sf();
        let mut wmp = zeroed_wmp();
        core_impl::init_default_speed_features(&mut sf, 2, true);
        assert_eq!(sf.rd_sf.perform_coeff_opt, 0);

        let dep = core_impl::GoodFramesizeDepInput {
            width: 1280,
            height: 720,
            use_hbd: true,
            boosted: true,
            update_type: KF_UPDATE as FRAME_UPDATE_TYPE,
            lc_update_type: KF_UPDATE as FRAME_UPDATE_TYPE,
            is_intra_only: true,
            pyramid_level: 0,
            allow_screen_content_tools: true,
            under_shoot_pct: 25,
            over_shoot_pct: 25,
            enable_low_complexity_decode: false,
            tuning: AOM_TUNE_IQ as aom_tune_metric,
        };
        let indep = core_impl::GoodFramesizeIndepInput {
            boosted: true,
            update_type: KF_UPDATE as FRAME_UPDATE_TYPE,
            lc_update_type: KF_UPDATE as FRAME_UPDATE_TYPE,
            frame_type: KEY_FRAME as FRAME_TYPE,
            is_intra_only: true,
            allow_screen_content_tools: true,
            use_hbd: true,
            enable_large_scale_tile: false,
            sharpness: 0,
            is_graphics_or_sc: false,
            enable_low_complexity_decode: false,
            tuning: AOM_TUNE_IQ as aom_tune_metric,
        };
        core_impl::set_good_speed_features_framesize_independent(&indep, &mut sf, 4);
        core_impl::set_good_speed_feature_framesize_dependent(&dep, &mut sf, 4);

        let q_in = core_impl::QindexDepInput {
            width: 1280,
            height: 720,
            base_qindex: 128,
            boosted: true,
            is_intra_only: true,
            is_arf2_bwd_type: false,
            allow_screen_content_tools: true,
            mode: GOOD as MODE,
            tuning: AOM_TUNE_IQ as aom_tune_metric,
            is_stat_gen: false,
            enable_low_complexity_decode: false,
        };
        core_impl::set_speed_features_qindex_dependent(&q_in, &mut sf, &mut wmp, 4);
        assert!(core_impl::select_subpel_search_fn(1, sf.mv_sf.subpel_search_method).is_some());
    }

    #[test]
    fn rt_presets_and_txfm_gate_level() {
        let mut gates = [0i32; 3];
        core_impl::set_txfm_rd_gate_level(&mut gates, 3);
        assert_eq!(gates, [3, 3, 3]);

        let mut sf = zeroed_sf();
        core_impl::init_default_speed_features(&mut sf, 1, false);
        let indep = core_impl::RtFramesizeIndepInput {
            boosted: false,
            is_intra_only: false,
            frame_type: INTER_FRAME as FRAME_TYPE,
            width: 1280,
            height: 720,
            one_pass_rt_lag: false,
            rtc_external_ratectrl: 0,
            rc_mode: AOM_CBR as aom_rc_mode,
            key_freq_max: 9999,
            enable_warped_motion: false,
            number_spatial_layers: 1,
            content: AOM_CONTENT_SCREEN as aom_tune_content,
            tuning: AOM_TUNE_PSNR as aom_tune_metric,
        };
        core_impl::set_rt_speed_features_framesize_independent(&indep, &mut sf, 8);
        assert!(sf.rt_sf.use_nonrd_pick_mode != 0);
    }
}
