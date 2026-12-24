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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::encoder::mcomp::{
    av1_find_best_sub_pixel_tree, av1_find_best_sub_pixel_tree_pruned,
    av1_find_best_sub_pixel_tree_pruned_more, av1_return_max_sub_pixel_mv,
    av1_return_min_sub_pixel_mv,
};
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::memcpy;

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
#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_lossless_requested(rc_cfg: *const RateControlCfg) -> i32 {
    return ((*rc_cfg).best_allowed_q == 0 && (*rc_cfg).worst_allowed_q == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn frame_is_kf_gf_arf(cpi: *const AV1_COMP) -> i32 {
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let update_type: FRAME_UPDATE_TYPE = (*gf_group).update_type[(*cpi).gf_frame_index as usize];
    return (frame_is_intra_only(&(*cpi).common) != 0
        || update_type as i32 == ARF_UPDATE as i32
        || update_type as i32 == GF_UPDATE as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_generation_stage(cpi: *const AV1_COMP) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*cpi).compressor_stage as i32 == LAP_STAGE as i32)
            || (*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
                && (*(*cpi).ppi).lap_enabled != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->compressor_stage == LAP_STAGE, cpi->oxcf.pass == AOM_RC_ONE_PASS && cpi->ppi->lap_enabled)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8
                as *const core::ffi::c_char,
            4142 as u32,
            (::core::mem::transmute::<
                [u8; 25],
                [core::ffi::c_char; 25],
            >(*b"is_stat_generation_stage\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*cpi).oxcf.pass as u32 == AOM_RC_FIRST_PASS as i32 as u32
        || (*cpi).compressor_stage as i32 == LAP_STAGE as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn has_no_stats_stage(cpi: *const AV1_COMP) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !((*(*cpi).ppi).lap_enabled != 0
            || (*cpi).compressor_stage as i32 == ENCODE_STAGE as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(!cpi->ppi->lap_enabled, cpi->compressor_stage == ENCODE_STAGE)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8 as *const core::ffi::c_char,
            4176 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"has_no_stats_stage\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
        && ((*(*cpi).ppi).lap_enabled == 0 || (*cpi).oxcf.mode as i32 == REALTIME as i32))
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_one_pass_rt_lag_params(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
        && (*cpi).oxcf.gf_cfg.lag_in_frames > 0
        && (*cpi).oxcf.mode as i32 == REALTIME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_frame_update_type(
    gf_group: *const GF_GROUP,
    gf_frame_index: i32,
) -> FRAME_UPDATE_TYPE {
    return (*gf_group).update_type[gf_frame_index as usize];
}
#[inline]
unsafe extern "C-unwind" fn is_psnr_calc_enabled(cpi: *const AV1_COMP) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    return ((*(*cpi).ppi).b_calculate_psnr != 0
        && is_stat_generation_stage(cpi) == 0
        && (*cm).show_frame != 0
        && !(*cpi).is_dropped_frame) as i32;
}
static good_quality_mesh_patterns: [[MESH_PATTERN; 4]; 6] = [
    [
        {
            let init = MESH_PATTERN {
                range: 64,
                interval: 8,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 28,
                interval: 4,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 15,
                interval: 1,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 7,
                interval: 1,
            };
            init
        },
    ],
    [
        {
            let init = MESH_PATTERN {
                range: 64,
                interval: 8,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 28,
                interval: 4,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 15,
                interval: 1,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 7,
                interval: 1,
            };
            init
        },
    ],
    [
        {
            let init = MESH_PATTERN {
                range: 64,
                interval: 8,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 14,
                interval: 2,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 7,
                interval: 1,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 7,
                interval: 1,
            };
            init
        },
    ],
    [
        {
            let init = MESH_PATTERN {
                range: 64,
                interval: 16,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 24,
                interval: 8,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 12,
                interval: 4,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 7,
                interval: 1,
            };
            init
        },
    ],
    [
        {
            let init = MESH_PATTERN {
                range: 64,
                interval: 16,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 24,
                interval: 8,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 12,
                interval: 4,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 7,
                interval: 1,
            };
            init
        },
    ],
    [
        {
            let init = MESH_PATTERN {
                range: 64,
                interval: 16,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 24,
                interval: 8,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 12,
                interval: 4,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 7,
                interval: 1,
            };
            init
        },
    ],
];
static intrabc_mesh_patterns: [[MESH_PATTERN; 4]; 6] = [
    [
        {
            let init = MESH_PATTERN {
                range: 256,
                interval: 1,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 256,
                interval: 1,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 0,
                interval: 0,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 0,
                interval: 0,
            };
            init
        },
    ],
    [
        {
            let init = MESH_PATTERN {
                range: 256,
                interval: 1,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 256,
                interval: 1,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 0,
                interval: 0,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 0,
                interval: 0,
            };
            init
        },
    ],
    [
        {
            let init = MESH_PATTERN {
                range: 64,
                interval: 1,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 64,
                interval: 1,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 0,
                interval: 0,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 0,
                interval: 0,
            };
            init
        },
    ],
    [
        {
            let init = MESH_PATTERN {
                range: 64,
                interval: 1,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 64,
                interval: 1,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 0,
                interval: 0,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 0,
                interval: 0,
            };
            init
        },
    ],
    [
        {
            let init = MESH_PATTERN {
                range: 64,
                interval: 4,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 16,
                interval: 1,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 0,
                interval: 0,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 0,
                interval: 0,
            };
            init
        },
    ],
    [
        {
            let init = MESH_PATTERN {
                range: 64,
                interval: 4,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 16,
                interval: 1,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 0,
                interval: 0,
            };
            init
        },
        {
            let init = MESH_PATTERN {
                range: 0,
                interval: 0,
            };
            init
        },
    ],
];
static mut tx_domain_dist_thresholds: [[u32; 3]; 4] = [[0; 3]; 4];
static tx_domain_dist_types: [[u32; 3]; 4] = [[0, 2, 0], [1, 2, 0], [2, 2, 0], [2, 2, 2]];
static mut coeff_opt_thresholds: [[[u32; 2]; 3]; 9] = [[[0; 2]; 3]; 9];
static tx_size_search_methods: [[TX_SIZE_SEARCH_METHOD; 3]; 4] = [
    [
        USE_FULL_RD as i32 as TX_SIZE_SEARCH_METHOD,
        USE_LARGESTALL as i32 as TX_SIZE_SEARCH_METHOD,
        USE_FULL_RD as i32 as TX_SIZE_SEARCH_METHOD,
    ],
    [
        USE_FAST_RD as i32 as TX_SIZE_SEARCH_METHOD,
        USE_LARGESTALL as i32 as TX_SIZE_SEARCH_METHOD,
        USE_FULL_RD as i32 as TX_SIZE_SEARCH_METHOD,
    ],
    [
        USE_LARGESTALL as i32 as TX_SIZE_SEARCH_METHOD,
        USE_LARGESTALL as i32 as TX_SIZE_SEARCH_METHOD,
        USE_FULL_RD as i32 as TX_SIZE_SEARCH_METHOD,
    ],
    [
        USE_LARGESTALL as i32 as TX_SIZE_SEARCH_METHOD,
        USE_LARGESTALL as i32 as TX_SIZE_SEARCH_METHOD,
        USE_LARGESTALL as i32 as TX_SIZE_SEARCH_METHOD,
    ],
];
static predict_skip_levels: [[u32; 3]; 3] = [[0, 0, 0], [1, 1, 1], [1, 2, 1]];
static predict_dc_levels: [[u32; 3]; 4] = [[0, 0, 0], [1, 1, 0], [2, 2, 0], [2, 2, 2]];
static gm_available_reference_frames: [i32; 5] = [
    INTER_REFS_PER_FRAME as i32,
    INTER_REFS_PER_FRAME as i32 - 2,
    INTER_REFS_PER_FRAME as i32 - 3,
    0,
    0,
];
unsafe extern "C-unwind" fn frame_is_boosted(cpi: *const AV1_COMP) -> i32 {
    return frame_is_kf_gf_arf(cpi);
}
#[inline]
unsafe extern "C-unwind" fn set_txfm_rd_gate_level(txfm_rd_gate_level: *mut i32, level: i32) {
    if cfg!(debug_assertions) as i32 != 0 && !(level <= 5) {
        crate::platform::ferrisma_assert_fail(
            b"level <= MAX_TX_RD_GATE_LEVEL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/speed_features.c\0" as *const u8 as *const core::ffi::c_char,
            161 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"set_txfm_rd_gate_level\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut idx: i32 = 0;
    while idx < TX_SEARCH_CASES as i32 {
        *txfm_rd_gate_level.offset(idx as isize) = level;
        idx += 1;
    }
}
unsafe extern "C-unwind" fn set_allintra_speed_feature_framesize_dependent(
    cpi: *const AV1_COMP,
    sf: *mut SPEED_FEATURES,
    speed: i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let is_480p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 480) as i32;
    let is_720p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 720) as i32;
    let is_1080p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 1080) as i32;
    let is_4k_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 2160) as i32;
    let use_hbd: bool = (*cpi).oxcf.use_highbitdepth;
    if is_480p_or_larger != 0 {
        (*sf).part_sf.use_square_partition_only_threshold = BLOCK_128X128;
        if is_720p_or_larger != 0 {
            (*sf).part_sf.auto_max_partition_based_on_simple_motion =
                ADAPT_PRED as i32 as MAX_PART_PRED_MODE;
        } else {
            (*sf).part_sf.auto_max_partition_based_on_simple_motion =
                RELAXED_PRED as i32 as MAX_PART_PRED_MODE;
        }
    } else {
        (*sf).part_sf.use_square_partition_only_threshold = BLOCK_64X64;
        (*sf).part_sf.auto_max_partition_based_on_simple_motion =
            DIRECT_PRED as i32 as MAX_PART_PRED_MODE;
        if use_hbd {
            (*sf).tx_sf.prune_tx_size_level = 1;
        }
    }
    if is_4k_or_larger != 0 {
        (*sf).part_sf.default_min_partition_size = BLOCK_8X8;
    }
    if is_720p_or_larger == 0 {
        (*sf).part_sf.ml_partition_search_breakout_thresh[0] = -1.0f32;
        (*sf).part_sf.ml_partition_search_breakout_thresh[1] = 0.993307f32;
        (*sf).part_sf.ml_partition_search_breakout_thresh[2] = 0.952574f32;
        (*sf).part_sf.ml_partition_search_breakout_thresh[3] = 0.924142f32;
        (*sf).part_sf.ml_partition_search_breakout_thresh[4] = 0.880797f32;
        (*sf).part_sf.ml_early_term_after_part_split_level = 1;
    }
    (*sf).part_sf.ml_partition_search_breakout_model_index = 0;
    if is_720p_or_larger != 0 {
        (*sf).mv_sf.use_downsampled_sad = 2;
    }
    if speed >= 1 {
        (*sf).part_sf.ml_4_partition_search_level_index = 1;
        if is_720p_or_larger != 0 {
            (*sf).part_sf.use_square_partition_only_threshold = BLOCK_128X128;
        } else if is_480p_or_larger != 0 {
            (*sf).part_sf.use_square_partition_only_threshold = BLOCK_64X64;
        } else {
            (*sf).part_sf.use_square_partition_only_threshold = BLOCK_32X32;
        }
        if is_720p_or_larger != 0 {
            (*sf).part_sf.ml_partition_search_breakout_thresh[0] = 0.5f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[1] = 0.5042595622791082f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[2] = 0.5f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[3] = 0.8378425823517456f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[4] = 0.8047585616503903f32;
            (*sf).part_sf.ml_partition_search_breakout_model_index = 1;
        } else {
            (*sf).part_sf.ml_partition_search_breakout_thresh[0] = -1.0f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[1] = 0.952574f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[2] = 0.952574f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[3] = 0.924142f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[4] = 0.880797f32;
        }
        (*sf).part_sf.ml_early_term_after_part_split_level = 2;
    }
    if speed >= 2 {
        (*sf).part_sf.ml_4_partition_search_level_index = 2;
        if is_720p_or_larger != 0 {
            (*sf).part_sf.use_square_partition_only_threshold = BLOCK_64X64;
        } else {
            (*sf).part_sf.use_square_partition_only_threshold = BLOCK_32X32;
        }
        if is_720p_or_larger != 0 {
            (*sf).part_sf.ml_partition_search_breakout_thresh[0] = 0.5f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[1] = 0.5042595622791082f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[2] = 0.5f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[3] = 0.8378425823517456f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[4] = 0.8047585616503903f32;
            (*sf).part_sf.ml_partition_search_breakout_model_index = 1;
        }
        if is_720p_or_larger != 0 {
            (*sf).part_sf.partition_search_breakout_dist_thr = (1 << 24) as i64;
            (*sf).part_sf.partition_search_breakout_rate_thr = 120;
        } else {
            (*sf).part_sf.partition_search_breakout_dist_thr = (1 << 22) as i64;
            (*sf).part_sf.partition_search_breakout_rate_thr = 100;
        }
        if is_480p_or_larger != 0 {
            (*sf).tx_sf.tx_type_search.prune_tx_type_using_stats = 1;
            if use_hbd {
                (*sf).tx_sf.prune_tx_size_level = 2;
            }
        } else if use_hbd {
            (*sf).tx_sf.prune_tx_size_level = 3;
        }
    }
    if speed >= 3 {
        (*sf).part_sf.ml_early_term_after_part_split_level = 0;
        (*sf).part_sf.ml_4_partition_search_level_index = 3;
        if is_720p_or_larger != 0 {
            let mut i: i32 = 0;
            while i < PARTITION_BLOCK_SIZES {
                (*sf).part_sf.ml_partition_search_breakout_thresh[i as usize] = -1 as f32;
                i += 1;
            }
            (*sf).part_sf.ml_partition_search_breakout_model_index = 0;
        }
        if is_720p_or_larger != 0 {
            (*sf).part_sf.partition_search_breakout_dist_thr = (1 << 25) as i64;
            (*sf).part_sf.partition_search_breakout_rate_thr = 200;
        } else {
            (*sf).part_sf.max_intra_bsize = BLOCK_32X32;
            (*sf).part_sf.partition_search_breakout_dist_thr = (1 << 23) as i64;
            (*sf).part_sf.partition_search_breakout_rate_thr = 120;
        }
        if use_hbd {
            (*sf).tx_sf.prune_tx_size_level = 3;
        }
    }
    if speed >= 4 {
        if is_720p_or_larger != 0 {
            (*sf).part_sf.partition_search_breakout_dist_thr = (1 << 26) as i64;
        } else {
            (*sf).part_sf.partition_search_breakout_dist_thr = (1 << 24) as i64;
        }
        if is_480p_or_larger != 0 {
            (*sf).tx_sf.tx_type_search.prune_tx_type_using_stats = 2;
        }
    }
    if speed >= 6 {
        if is_720p_or_larger != 0 {
            (*sf).part_sf.auto_max_partition_based_on_simple_motion =
                NOT_IN_USE as i32 as MAX_PART_PRED_MODE;
        } else if is_480p_or_larger != 0 {
            (*sf).part_sf.auto_max_partition_based_on_simple_motion =
                DIRECT_PRED as i32 as MAX_PART_PRED_MODE;
        }
        if is_1080p_or_larger != 0 {
            (*sf).part_sf.default_min_partition_size = BLOCK_8X8;
        }
        (*sf).part_sf.use_square_partition_only_threshold = BLOCK_16X16;
    }
    if speed >= 8 {
        if is_480p_or_larger == 0 {
            (*sf).rt_sf.nonrd_check_partition_merge_mode = 2;
        }
        if is_720p_or_larger != 0 {
            (*sf).rt_sf.force_large_partition_blocks_intra = 1;
        }
    }
    if speed >= 9 {
        if is_4k_or_larger == 0 {
            (*sf).inter_sf.coeff_cost_upd_level = INTERNAL_COST_UPD_OFF;
            (*sf).inter_sf.mode_cost_upd_level = INTERNAL_COST_UPD_OFF;
        }
    }
}
unsafe extern "C-unwind" fn set_allintra_speed_features_framesize_independent(
    cpi: *const AV1_COMP,
    sf: *mut SPEED_FEATURES,
    speed: i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let allow_screen_content_tools: i32 = (*cm).features.allow_screen_content_tools as i32;
    let use_hbd: i32 = (*cpi).oxcf.use_highbitdepth as i32;
    (*sf).part_sf.less_rectangular_check_level = 1;
    (*sf).part_sf.ml_prune_partition = 1;
    (*sf).part_sf.prune_ext_partition_types_search_level = 1;
    (*sf).part_sf.prune_part4_search = 2;
    (*sf).part_sf.simple_motion_search_prune_rect = 1;
    (*sf).part_sf.ml_predict_breakout_level = if use_hbd != 0 { 1 } else { 3 };
    (*sf).part_sf.reuse_prev_rd_results_for_part_ab = 1;
    (*sf).part_sf.use_best_rd_for_pruning = 1;
    (*sf).intra_sf.intra_pruning_with_hog = 1;
    (*sf).intra_sf.prune_luma_palette_size_search_level = 1;
    (*sf).intra_sf.dv_cost_upd_level = INTERNAL_COST_UPD_OFF;
    (*sf).intra_sf.early_term_chroma_palette_size_search = 1;
    (*sf).tx_sf.adaptive_txb_search_level = 1;
    (*sf).tx_sf.intra_tx_size_search_init_depth_sqr = 1;
    (*sf).tx_sf.model_based_prune_tx_search_level = 1;
    (*sf).tx_sf.tx_type_search.use_reduced_intra_txset = 1;
    (*sf).tx_sf.use_chroma_trellis_rd_mult = 1;
    (*sf).rt_sf.use_nonrd_pick_mode = 0;
    (*sf).rt_sf.discount_color_cost = 0;
    (*sf).rt_sf.use_real_time_ref_set = 0;
    if (*cpi).twopass_frame.fr_content_type as i32 == FC_GRAPHICS_ANIMATION as i32
        || (*cpi).use_screen_content_tools != 0
    {
        (*sf).mv_sf.exhaustive_searches_thresh = 1 << 20;
    } else {
        (*sf).mv_sf.exhaustive_searches_thresh = 1 << 25;
    }
    (*sf).rd_sf.perform_coeff_opt = 1;
    (*sf).hl_sf.superres_auto_search_type = SUPERRES_AUTO_DUAL as i32 as SUPERRES_AUTO_SEARCH_TYPE;
    if speed >= 1 {
        (*sf).part_sf.intra_cnn_based_part_prune_level = if allow_screen_content_tools != 0 {
            0
        } else {
            2
        };
        (*sf).part_sf.simple_motion_search_prune_agg = if allow_screen_content_tools != 0 {
            NO_PRUNING as i32
        } else {
            SIMPLE_AGG_LVL1 as i32
        };
        (*sf).part_sf.simple_motion_search_early_term_none = 1;
        (*sf).part_sf.simple_motion_search_split = if allow_screen_content_tools != 0 {
            1
        } else {
            2
        };
        (*sf).part_sf.ml_predict_breakout_level = if use_hbd != 0 { 2 } else { 3 };
        (*sf).part_sf.reuse_best_prediction_for_part_ab = 1;
        (*sf).mv_sf.exhaustive_searches_thresh <<= 1;
        (*sf).mv_sf.prune_intrabc_candidate_block_hash_search = 1;
        (*sf).intra_sf.prune_palette_search_level = 1;
        (*sf).intra_sf.prune_luma_palette_size_search_level = 2;
        (*sf).intra_sf.top_intra_model_count_allowed = 3;
        (*sf).tx_sf.adaptive_txb_search_level = 2;
        (*sf).tx_sf.inter_tx_size_search_init_depth_rect = 1;
        (*sf).tx_sf.inter_tx_size_search_init_depth_sqr = 1;
        (*sf).tx_sf.intra_tx_size_search_init_depth_rect = 1;
        (*sf).tx_sf.model_based_prune_tx_search_level = 0;
        (*sf).tx_sf.tx_type_search.ml_tx_split_thresh = 4000;
        (*sf).tx_sf.tx_type_search.prune_2d_txfm_mode =
            TX_TYPE_PRUNE_2 as i32 as TX_TYPE_PRUNE_MODE;
        (*sf).tx_sf.tx_type_search.skip_tx_search = 1;
        (*sf).rd_sf.perform_coeff_opt = 2;
        (*sf).rd_sf.tx_domain_dist_level = 1;
        (*sf).rd_sf.tx_domain_dist_thres_level = 1;
        (*sf).lpf_sf.cdef_pick_method = CDEF_FAST_SEARCH_LVL1;
        (*sf).lpf_sf.dual_sgr_penalty_level = 1;
        (*sf).lpf_sf.enable_sgr_ep_pruning = 1;
    }
    if speed >= 2 {
        (*sf).mv_sf.auto_mv_step_size = 1;
        (*sf).part_sf.simple_motion_search_prune_agg = if allow_screen_content_tools != 0 {
            NO_PRUNING as i32
        } else {
            SIMPLE_AGG_LVL2 as i32
        };
        (*sf).intra_sf.disable_smooth_intra = 1;
        (*sf).intra_sf.intra_pruning_with_hog = 2;
        (*sf).intra_sf.prune_filter_intra_level = 1;
        (*sf).rd_sf.perform_coeff_opt = 3;
        (*sf).lpf_sf.prune_wiener_based_on_src_var = 1;
        (*sf).lpf_sf.prune_sgr_based_on_wiener = 1;
    }
    if speed >= 3 {
        (*sf).hl_sf.high_precision_mv_usage = CURRENT_Q as i32 as MV_PREC_LOGIC;
        (*sf).hl_sf.recode_loop = ALLOW_RECODE_KFARFGF as i32 as RECODE_LOOP_TYPE;
        (*sf).hl_sf.screen_detection_mode2_fast_detection = 1;
        (*sf).part_sf.less_rectangular_check_level = 2;
        (*sf).part_sf.simple_motion_search_prune_agg = SIMPLE_AGG_LVL3 as i32;
        (*sf).part_sf.prune_ext_part_using_split_info = 1;
        (*sf).mv_sf.full_pixel_search_level = 1;
        (*sf).mv_sf.search_method = DIAMOND as i32 as SEARCH_METHODS;
        (*sf).intra_sf.chroma_intra_pruning_with_hog = 2;
        (*sf).intra_sf.intra_pruning_with_hog = 3;
        (*sf).intra_sf.prune_palette_search_level = 2;
        (*sf).tx_sf.adaptive_txb_search_level = 2;
        (*sf).tx_sf.tx_type_search.use_skip_flag_prediction = 2;
        (*sf).tx_sf.use_rd_based_breakout_for_intra_tx_search = 1 != 0;
        (*sf).lpf_sf.prune_sgr_based_on_wiener = if allow_screen_content_tools != 0 {
            1
        } else {
            2
        };
        (*sf).lpf_sf.disable_loop_restoration_chroma = 0;
        (*sf).lpf_sf.reduce_wiener_window_size = 1;
        (*sf).lpf_sf.prune_wiener_based_on_src_var = 2;
    }
    if speed >= 4 {
        (*sf).mv_sf.subpel_search_method = SUBPEL_TREE_PRUNED_MORE as i32 as SUBPEL_SEARCH_METHOD;
        (*sf).part_sf.simple_motion_search_prune_agg = SIMPLE_AGG_LVL4 as i32;
        (*sf).part_sf.simple_motion_search_reduce_search_steps = 4;
        (*sf).part_sf.prune_ext_part_using_split_info = 2;
        (*sf).part_sf.early_term_after_none_split = 1;
        (*sf).part_sf.ml_predict_breakout_level = 3;
        (*sf).intra_sf.prune_chroma_modes_using_luma_winner = 1;
        (*sf).mv_sf.simple_motion_subpel_force_stop = HALF_PEL as i32 as SUBPEL_FORCE_STOP;
        (*sf).tpl_sf.prune_starting_mv = 2;
        (*sf).tpl_sf.subpel_force_stop = HALF_PEL as i32 as SUBPEL_FORCE_STOP;
        (*sf).tpl_sf.search_method = FAST_BIGDIA as i32 as SEARCH_METHODS;
        (*sf).tx_sf.tx_type_search.winner_mode_tx_type_pruning = 2;
        (*sf).tx_sf.tx_type_search.fast_intra_tx_type_search = 2;
        (*sf).tx_sf.tx_type_search.prune_2d_txfm_mode =
            TX_TYPE_PRUNE_3 as i32 as TX_TYPE_PRUNE_MODE;
        (*sf).tx_sf.tx_type_search.prune_tx_type_est_rd = 1;
        (*sf).rd_sf.perform_coeff_opt = 5;
        (*sf).rd_sf.tx_domain_dist_thres_level = 3;
        (*sf).lpf_sf.lpf_pick = LPF_PICK_FROM_FULL_IMAGE_NON_DUAL as i32 as LPF_PICK_METHOD;
        (*sf).lpf_sf.cdef_pick_method = CDEF_FAST_SEARCH_LVL3;
        (*sf).mv_sf.reduce_search_range = 1;
        (*sf).mv_sf.hash_max_8x8_intrabc_blocks = 1;
        (*sf).winner_mode_sf.enable_winner_mode_for_coeff_opt = 1;
        (*sf)
            .winner_mode_sf
            .enable_winner_mode_for_use_tx_domain_dist = 1;
        (*sf).winner_mode_sf.multi_winner_mode_type =
            MULTI_WINNER_MODE_DEFAULT as i32 as MULTI_WINNER_MODE_TYPE;
        (*sf).winner_mode_sf.enable_winner_mode_for_tx_size_srch = 1;
    }
    if speed >= 5 {
        (*sf).part_sf.simple_motion_search_prune_agg = SIMPLE_AGG_LVL5 as i32;
        (*sf).part_sf.ext_partition_eval_thresh = (if allow_screen_content_tools != 0 {
            BLOCK_8X8 as i32
        } else {
            BLOCK_16X16 as i32
        }) as BLOCK_SIZE;
        (*sf).part_sf.intra_cnn_based_part_prune_level = if allow_screen_content_tools != 0 {
            1
        } else {
            2
        };
        (*sf).intra_sf.chroma_intra_pruning_with_hog = 3;
        (*sf).lpf_sf.use_coarse_filter_level_search = 0;
        (*sf).lpf_sf.disable_wiener_filter = 1 != 0;
        (*sf).lpf_sf.disable_sgr_filter = 1 != 0;
        (*sf).mv_sf.prune_mesh_search = PRUNE_MESH_SEARCH_LVL_2;
        (*sf).winner_mode_sf.multi_winner_mode_type =
            MULTI_WINNER_MODE_FAST as i32 as MULTI_WINNER_MODE_TYPE;
    }
    if speed >= 6 {
        (*sf).intra_sf.prune_smooth_intra_mode_for_chroma = 1 != 0;
        (*sf).intra_sf.prune_filter_intra_level = 2;
        (*sf).intra_sf.chroma_intra_pruning_with_hog = 4;
        (*sf).intra_sf.intra_pruning_with_hog = 4;
        (*sf).intra_sf.cfl_search_range = 1;
        (*sf).intra_sf.top_intra_model_count_allowed = 2;
        (*sf).intra_sf.adapt_top_model_rd_count_using_neighbors = 1;
        (*sf).intra_sf.prune_luma_odd_delta_angles_in_intra = 1;
        (*sf).part_sf.prune_rectangular_split_based_on_qidx = if allow_screen_content_tools != 0 {
            0
        } else {
            2
        };
        (*sf).part_sf.prune_rect_part_using_4x4_var_deviation = 1 != 0;
        (*sf).part_sf.prune_rect_part_using_none_pred_mode = 1 != 0;
        (*sf).part_sf.prune_sub_8x8_partition_level = if allow_screen_content_tools != 0 {
            0
        } else {
            1
        };
        (*sf).part_sf.prune_part4_search = 3;
        (*sf).part_sf.default_max_partition_size = BLOCK_32X32;
        (*sf).mv_sf.use_bsize_dependent_search_method = 3;
        (*sf).mv_sf.intrabc_search_level = 1;
        (*sf).tx_sf.tx_type_search.winner_mode_tx_type_pruning = 3;
        (*sf).tx_sf.tx_type_search.prune_tx_type_est_rd = 0;
        (*sf).tx_sf.prune_intra_tx_depths_using_nn = 1 != 0;
        (*sf).rd_sf.perform_coeff_opt = 6;
        (*sf).rd_sf.tx_domain_dist_level = 3;
        (*sf).lpf_sf.cdef_pick_method = CDEF_FAST_SEARCH_LVL4;
        (*sf).lpf_sf.lpf_pick = LPF_PICK_FROM_Q as i32 as LPF_PICK_METHOD;
        (*sf).winner_mode_sf.multi_winner_mode_type =
            MULTI_WINNER_MODE_OFF as i32 as MULTI_WINNER_MODE_TYPE;
        (*sf).winner_mode_sf.prune_winner_mode_eval_level = 1;
        (*sf).winner_mode_sf.dc_blk_pred_level = 1;
    }
    if speed >= 7 {
        (*sf).part_sf.default_min_partition_size = BLOCK_8X8;
        (*sf).part_sf.partition_search_type = VAR_BASED_PARTITION as i32 as PARTITION_SEARCH_TYPE;
        (*sf).lpf_sf.cdef_pick_method = CDEF_PICK_FROM_Q;
        (*sf).rt_sf.mode_search_skip_flags |= FLAG_SKIP_INTRA_DIRMISMATCH as i32 as u32;
        (*sf).rt_sf.var_part_split_threshold_shift = 7;
    }
    if speed >= 8 {
        (*sf).rt_sf.hybrid_intra_pickmode = 2;
        (*sf).rt_sf.use_nonrd_pick_mode = 1;
        (*sf).rt_sf.nonrd_check_partition_merge_mode = 1;
        (*sf).rt_sf.var_part_split_threshold_shift = 8;
        (*sf).rt_sf.prune_palette_search_nonrd = 1;
        let mut i: i32 = 0;
        while i < BLOCK_SIZES as i32 {
            if i >= BLOCK_32X32 as i32 {
                (*sf).rt_sf.intra_y_mode_bsize_mask_nrd[i as usize] = INTRA_DC as i32;
            } else {
                (*sf).rt_sf.intra_y_mode_bsize_mask_nrd[i as usize] = INTRA_DC_H_V as i32;
            }
            i += 1;
        }
    }
    if speed >= 9 {
        (*sf).inter_sf.coeff_cost_upd_level = INTERNAL_COST_UPD_SBROW;
        (*sf).inter_sf.mode_cost_upd_level = INTERNAL_COST_UPD_SBROW;
        (*sf).rt_sf.nonrd_check_partition_merge_mode = 0;
        (*sf).rt_sf.hybrid_intra_pickmode = 0;
        (*sf).rt_sf.var_part_split_threshold_shift = 7;
        (*sf).rt_sf.vbp_prune_16x16_split_using_min_max_sub_blk_var = 1 != 0;
        (*sf).rt_sf.prune_h_pred_using_best_mode_so_far = 1 != 0;
        (*sf).rt_sf.enable_intra_mode_pruning_using_neighbors = 1 != 0;
        (*sf).rt_sf.prune_intra_mode_using_best_sad_so_far = 1 != 0;
    }
    if (*sf).intra_sf.prune_chroma_modes_using_luma_winner != 0 {
        (*sf).intra_sf.chroma_intra_pruning_with_hog = 0;
    }
}
unsafe extern "C-unwind" fn set_good_speed_features_lc_dec_framesize_dependent(
    cpi: *const AV1_COMP,
    sf: *mut SPEED_FEATURES,
    speed: i32,
) {
    if speed < 1 || speed > 3 {
        return;
    }
    let cm: *const AV1_COMMON = &(*cpi).common;
    let is_between_608p_and_1080p: bool = (if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 608
        && (if (*cm).width < (*cm).height {
            (*cm).width
        } else {
            (*cm).height
        }) <= 1080;
    let is_between_720p_and_1080p: bool = (if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 720
        && (if (*cm).width < (*cm).height {
            (*cm).width
        } else {
            (*cm).height
        }) <= 1080;
    let is_vertical_video: bool = (*cm).width < (*cm).height;
    let update_type: FRAME_UPDATE_TYPE = get_frame_update_type(
        &raw mut (*(*cpi).ppi).gf_group,
        (*cpi).gf_frame_index as i32,
    ) as FRAME_UPDATE_TYPE;
    let boosted: i32 = frame_is_boosted(cpi) as i32;
    let is_key_frame: i32 = frame_is_intra_only(cm) as i32;
    (*sf).interp_sf.use_more_sharp_interp = 0;
    if is_vertical_video as i32 != 0 && is_between_608p_and_1080p as i32 != 0 {
        let leaf_and_overlay_frames: i32 = (update_type as i32 == LF_UPDATE as i32
            || update_type as i32 == OVERLAY_UPDATE as i32
            || update_type as i32 == INTNL_OVERLAY_UPDATE as i32)
            as i32;
        if leaf_and_overlay_frames != 0 {
            (*sf).gm_sf.gm_search_type = GM_DISABLE_SEARCH as i32 as GM_SEARCH_TYPE;
        }
        (*sf).gm_sf.gm_erroradv_tr_level = 1;
        (*sf).hl_sf.ref_frame_mvs_lvl = 2;
        (*sf).lpf_sf.adaptive_cdef_mode = 1;
        (*sf).lpf_sf.dual_sgr_penalty_level = if boosted != 0 { 1 } else { 3 };
        (*sf).lpf_sf.switchable_lr_with_bias_level = 1;
        (*sf).lpf_sf.skip_loop_filter_using_filt_error = if update_type as i32
            != OVERLAY_UPDATE as i32
            && update_type as i32 != INTNL_OVERLAY_UPDATE as i32
            && (*cm).current_frame.pyramid_level > 1 as u32
        {
            1
        } else {
            0
        };
        (*sf).inter_sf.bias_warp_mode_rd_scale_pct = 2.5f32;
        (*sf).inter_sf.bias_obmc_mode_rd_scale_pct = 1.5f32;
        (*sf).inter_sf.bias_gm_mode_rd_scale_pct = 2.0f32;
        (*sf).part_sf.split_partition_penalty_level = if is_key_frame != 0 { 0 } else { 2 };
        if speed >= 2 {
            (*sf).part_sf.split_partition_penalty_level = if is_key_frame != 0 { 0 } else { 1 };
        }
    }
    if !is_vertical_video && is_between_720p_and_1080p as i32 != 0 {
        (*sf).gm_sf.gm_erroradv_tr_level = 2;
        (*sf).hl_sf.ref_frame_mvs_lvl = 1;
        (*sf).lpf_sf.adaptive_cdef_mode = 1;
        (*sf).lpf_sf.dual_sgr_penalty_level = if boosted != 0 { 1 } else { 3 };
        (*sf).lpf_sf.skip_loop_filter_using_filt_error = if update_type as i32
            != OVERLAY_UPDATE as i32
            && update_type as i32 != INTNL_OVERLAY_UPDATE as i32
            && (*cm).current_frame.pyramid_level > 1 as u32
        {
            1
        } else {
            0
        };
        (*sf).inter_sf.bias_warp_mode_rd_scale_pct = 2.5f32;
        (*sf).inter_sf.bias_obmc_mode_rd_scale_pct = 1.5f32;
        (*sf).inter_sf.bias_gm_mode_rd_scale_pct = 2.0f32;
        (*sf).part_sf.split_partition_penalty_level = if is_key_frame != 0 { 0 } else { 2 };
        if speed >= 2 {
            (*sf).part_sf.split_partition_penalty_level = if is_key_frame != 0 { 0 } else { 1 };
        }
    }
}
unsafe extern "C-unwind" fn set_good_speed_features_lc_dec_framesize_independent(
    cpi: *const AV1_COMP,
    sf: *mut SPEED_FEATURES,
    speed: i32,
) {
    if speed < 1 || speed > 3 {
        return;
    }
    (*sf).interp_sf.use_more_sharp_interp = 0;
    let update_type: FRAME_UPDATE_TYPE = get_frame_update_type(
        &raw mut (*(*cpi).ppi).gf_group,
        (*cpi).gf_frame_index as i32,
    ) as FRAME_UPDATE_TYPE;
    (*sf).lpf_sf.adaptive_luma_loop_filter_skip = if update_type as i32 != OVERLAY_UPDATE as i32
        && update_type as i32 != INTNL_OVERLAY_UPDATE as i32
    {
        1
    } else {
        0
    };
    if speed == 3 {
        (*sf).hl_sf.weighted_chroma_distortion = 1;
    }
}
unsafe extern "C-unwind" fn set_good_speed_feature_framesize_dependent(
    cpi: *const AV1_COMP,
    sf: *mut SPEED_FEATURES,
    speed: i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let is_480p_or_lesser: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) <= 480) as i32;
    let is_480p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 480) as i32;
    let is_720p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 720) as i32;
    let is_1080p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 1080) as i32;
    let is_4k_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 2160) as i32;
    let use_hbd: bool = (*cpi).oxcf.use_highbitdepth;
    let boosted: i32 = frame_is_boosted(cpi) as i32;
    let is_boosted_arf2_bwd_type: i32 = (boosted != 0
        || (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize] as i32
            == INTNL_ARF_UPDATE as i32) as i32;
    let is_lf_frame: i32 = ((*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize]
        as i32
        == LF_UPDATE as i32) as i32;
    let allow_screen_content_tools: i32 = (*cm).features.allow_screen_content_tools as i32;
    if is_480p_or_larger != 0 {
        (*sf).part_sf.use_square_partition_only_threshold = BLOCK_128X128;
        if is_720p_or_larger != 0 {
            (*sf).part_sf.auto_max_partition_based_on_simple_motion =
                ADAPT_PRED as i32 as MAX_PART_PRED_MODE;
        } else {
            (*sf).part_sf.auto_max_partition_based_on_simple_motion =
                RELAXED_PRED as i32 as MAX_PART_PRED_MODE;
        }
    } else {
        (*sf).part_sf.use_square_partition_only_threshold = BLOCK_64X64;
        (*sf).part_sf.auto_max_partition_based_on_simple_motion =
            DIRECT_PRED as i32 as MAX_PART_PRED_MODE;
        if use_hbd {
            (*sf).tx_sf.prune_tx_size_level = 1;
        }
    }
    if is_4k_or_larger != 0 {
        (*sf).part_sf.default_min_partition_size = BLOCK_8X8;
    }
    if is_720p_or_larger == 0 {
        (*sf).part_sf.ml_partition_search_breakout_thresh[0] = -1.0f32;
        (*sf).part_sf.ml_partition_search_breakout_thresh[1] = 0.993307f32;
        (*sf).part_sf.ml_partition_search_breakout_thresh[2] = 0.952574f32;
        (*sf).part_sf.ml_partition_search_breakout_thresh[3] = 0.924142f32;
        (*sf).part_sf.ml_partition_search_breakout_thresh[4] = 0.880797f32;
        (*sf).part_sf.ml_early_term_after_part_split_level = 1;
    }
    (*sf).part_sf.ml_partition_search_breakout_model_index = 0;
    if is_720p_or_larger != 0 {
        (*sf).mv_sf.use_downsampled_sad = 2;
    }
    if is_720p_or_larger == 0 {
        let rc_cfg: *const RateControlCfg = &(*cpi).oxcf.rc_cfg;
        let rate_tolerance: i32 = if (*rc_cfg).under_shoot_pct < (*rc_cfg).over_shoot_pct {
            (*rc_cfg).under_shoot_pct
        } else {
            (*rc_cfg).over_shoot_pct
        };
        (*sf).hl_sf.recode_tolerance = 25 + (rate_tolerance >> 2);
    }
    if speed >= 1 {
        (*sf).part_sf.ml_4_partition_search_level_index = 1;
        (*sf).inter_sf.skip_newmv_in_drl = 1;
        if is_480p_or_lesser != 0 {
            (*sf).inter_sf.skip_cmp_using_top_cmp_avg_est_rd_lvl = 1;
        } else {
            (*sf).inter_sf.skip_cmp_using_top_cmp_avg_est_rd_lvl = 2;
        }
        if is_720p_or_larger != 0 {
            (*sf).part_sf.use_square_partition_only_threshold = BLOCK_128X128;
        } else if is_480p_or_larger != 0 {
            (*sf).part_sf.use_square_partition_only_threshold = BLOCK_64X64;
        } else {
            (*sf).part_sf.use_square_partition_only_threshold = BLOCK_32X32;
        }
        if is_720p_or_larger != 0 {
            (*sf).part_sf.ml_partition_search_breakout_thresh[0] = 0.5f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[1] = 0.5042595622791082f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[2] = 0.5f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[3] = 0.8378425823517456f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[4] = 0.8047585616503903f32;
            (*sf).part_sf.ml_partition_search_breakout_model_index = 1;
        } else {
            (*sf).part_sf.ml_partition_search_breakout_thresh[0] = -1.0f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[1] = 0.952574f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[2] = 0.952574f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[3] = 0.924142f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[4] = 0.880797f32;
        }
        (*sf).part_sf.ml_early_term_after_part_split_level = 2;
        (*sf).lpf_sf.cdef_pick_method = CDEF_FAST_SEARCH_LVL1;
    }
    if speed >= 2 {
        (*sf).part_sf.ml_4_partition_search_level_index = 2;
        if is_720p_or_larger != 0 {
            (*sf).part_sf.use_square_partition_only_threshold = BLOCK_64X64;
        } else {
            (*sf).part_sf.use_square_partition_only_threshold = BLOCK_32X32;
        }
        if is_720p_or_larger != 0 {
            (*sf).part_sf.ml_partition_search_breakout_thresh[0] = 0.5f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[1] = 0.5042595622791082f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[2] = 0.5f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[3] = 0.8378425823517456f32;
            (*sf).part_sf.ml_partition_search_breakout_thresh[4] = 0.8047585616503903f32;
            (*sf).part_sf.ml_partition_search_breakout_model_index = 1;
        }
        if is_720p_or_larger != 0 {
            (*sf).part_sf.partition_search_breakout_dist_thr = (1 << 24) as i64;
            (*sf).part_sf.partition_search_breakout_rate_thr = 120;
        } else {
            (*sf).part_sf.partition_search_breakout_dist_thr = (1 << 22) as i64;
            (*sf).part_sf.partition_search_breakout_rate_thr = 100;
        }
        if is_720p_or_larger != 0 {
            (*sf).inter_sf.prune_obmc_prob_thresh = 16;
        } else {
            (*sf).inter_sf.prune_obmc_prob_thresh = 8;
        }
        if is_480p_or_larger != 0 {
            (*sf).inter_sf.disable_interintra_wedge_var_thresh = 100 as u32;
        } else {
            (*sf).inter_sf.disable_interintra_wedge_var_thresh = u32::MAX;
        }
        if is_480p_or_lesser != 0 {
            (*sf).inter_sf.skip_ext_comp_nearmv_mode = 1;
        }
        if is_720p_or_larger != 0 {
            (*sf).inter_sf.limit_inter_mode_cands = if is_lf_frame != 0 { 1 } else { 0 };
        } else {
            (*sf).inter_sf.limit_inter_mode_cands = if is_lf_frame != 0 { 2 } else { 0 };
        }
        (*sf).inter_sf.skip_cmp_using_top_cmp_avg_est_rd_lvl = 3;
        if is_480p_or_larger != 0 {
            (*sf).tx_sf.tx_type_search.prune_tx_type_using_stats = 1;
            if use_hbd {
                (*sf).tx_sf.prune_tx_size_level = 2;
            }
        } else {
            if use_hbd {
                (*sf).tx_sf.prune_tx_size_level = 3;
            }
            (*sf).tx_sf.tx_type_search.winner_mode_tx_type_pruning =
                if boosted != 0 { 0 } else { 1 };
            (*sf).winner_mode_sf.enable_winner_mode_for_tx_size_srch =
                if boosted != 0 { 0 } else { 1 };
        }
        if is_720p_or_larger == 0 {
            (*sf).mv_sf.disable_second_mv = 1;
            (*sf).mv_sf.auto_mv_step_size = 2;
        } else {
            (*sf).mv_sf.disable_second_mv = if boosted != 0 { 0 } else { 2 };
            (*sf).mv_sf.auto_mv_step_size = 1;
        }
        if is_720p_or_larger == 0 {
            (*sf).hl_sf.recode_tolerance = 50;
            (*sf).inter_sf.disable_interinter_wedge_newmv_search =
                if is_boosted_arf2_bwd_type != 0 { 0 } else { 1 };
            (*sf).inter_sf.enable_fast_wedge_mask_search = 1;
        }
    }
    if speed >= 3 {
        (*sf).inter_sf.enable_fast_wedge_mask_search = 1;
        (*sf).inter_sf.skip_newmv_in_drl = 2;
        (*sf).inter_sf.skip_ext_comp_nearmv_mode = 1;
        (*sf).inter_sf.limit_inter_mode_cands = if is_lf_frame != 0 { 3 } else { 0 };
        (*sf).inter_sf.disable_interinter_wedge_newmv_search = if boosted != 0 { 0 } else { 1 };
        (*sf).tx_sf.tx_type_search.winner_mode_tx_type_pruning = 1;
        (*sf).winner_mode_sf.enable_winner_mode_for_tx_size_srch =
            if frame_is_intra_only(&(*cpi).common) != 0 {
                0
            } else {
                1
            };
        (*sf).part_sf.ml_early_term_after_part_split_level = 0;
        if is_720p_or_larger != 0 {
            let mut i: i32 = 0;
            while i < PARTITION_BLOCK_SIZES {
                (*sf).part_sf.ml_partition_search_breakout_thresh[i as usize] = -1 as f32;
                i += 1;
            }
            (*sf).part_sf.ml_partition_search_breakout_model_index = 0;
        }
        (*sf).part_sf.ml_4_partition_search_level_index = 3;
        if is_720p_or_larger != 0 {
            (*sf).part_sf.partition_search_breakout_dist_thr = (1 << 25) as i64;
            (*sf).part_sf.partition_search_breakout_rate_thr = 200;
            (*sf).part_sf.skip_non_sq_part_based_on_none = if is_lf_frame != 0 { 2 } else { 0 };
        } else {
            (*sf).part_sf.max_intra_bsize = BLOCK_32X32;
            (*sf).part_sf.partition_search_breakout_dist_thr = (1 << 23) as i64;
            (*sf).part_sf.partition_search_breakout_rate_thr = 120;
            (*sf).part_sf.skip_non_sq_part_based_on_none = if is_lf_frame != 0 { 1 } else { 0 };
        }
        if use_hbd {
            (*sf).tx_sf.prune_tx_size_level = 3;
        }
        if is_480p_or_larger != 0 {
            (*sf).part_sf.early_term_after_none_split = 1;
        } else {
            (*sf).part_sf.early_term_after_none_split = 0;
        }
        if is_720p_or_larger != 0 {
            (*sf).intra_sf.skip_intra_in_interframe = if boosted != 0 { 1 } else { 2 };
        } else {
            (*sf).intra_sf.skip_intra_in_interframe = if boosted != 0 { 1 } else { 3 };
        }
        if is_720p_or_larger != 0 {
            (*sf).inter_sf.disable_interinter_wedge_var_thresh = 100 as u32;
            (*sf).inter_sf.skip_interinter_wedge_search_based_on_mse = 1;
            (*sf).inter_sf.limit_txfm_eval_per_mode = if boosted != 0 { 0 } else { 1 };
        } else {
            (*sf).inter_sf.disable_interinter_wedge_var_thresh = u32::MAX;
            (*sf).inter_sf.limit_txfm_eval_per_mode = if boosted != 0 { 0 } else { 2 };
            (*sf).lpf_sf.cdef_pick_method = CDEF_FAST_SEARCH_LVL2;
        }
        if is_480p_or_lesser != 0 {
            (*sf).inter_sf.prune_comp_ref_frames = 0;
        } else {
            (*sf).inter_sf.prune_comp_ref_frames = 1;
        }
        (*sf).inter_sf.disable_interintra_wedge_var_thresh = u32::MAX;
    }
    if speed >= 4 {
        (*sf).tx_sf.tx_type_search.winner_mode_tx_type_pruning = 2;
        (*sf).winner_mode_sf.enable_winner_mode_for_tx_size_srch = 1;
        if is_720p_or_larger != 0 {
            (*sf).part_sf.partition_search_breakout_dist_thr = (1 << 26) as i64;
        } else {
            (*sf).part_sf.partition_search_breakout_dist_thr = (1 << 24) as i64;
        }
        (*sf).part_sf.early_term_after_none_split = 1;
        if is_480p_or_larger != 0 {
            (*sf).tx_sf.tx_type_search.prune_tx_type_using_stats = 2;
        } else {
            (*sf).mv_sf.skip_fullpel_search_using_startmv_refmv = if boosted != 0 { 0 } else { 1 };
        }
        (*sf).inter_sf.disable_interinter_wedge_var_thresh = u32::MAX;
        (*sf).inter_sf.prune_obmc_prob_thresh = i32::MAX;
        (*sf).inter_sf.limit_txfm_eval_per_mode = if boosted != 0 { 0 } else { 2 };
        if is_480p_or_lesser != 0 {
            (*sf).inter_sf.skip_newmv_in_drl = 3;
        }
        if is_720p_or_larger != 0 {
            (*sf).inter_sf.prune_comp_ref_frames = 2;
        } else if is_480p_or_larger != 0 {
            (*sf).inter_sf.prune_comp_ref_frames =
                if is_boosted_arf2_bwd_type != 0 { 0 } else { 2 };
        }
        if is_720p_or_larger != 0 {
            (*sf).hl_sf.recode_tolerance = 32;
        } else {
            (*sf).hl_sf.recode_tolerance = 55;
        }
        (*sf).intra_sf.skip_intra_in_interframe = 4;
        (*sf).lpf_sf.cdef_pick_method = CDEF_FAST_SEARCH_LVL3;
    }
    if speed >= 5 {
        if is_720p_or_larger != 0 {
            (*sf).inter_sf.prune_warped_prob_thresh = 16;
        } else if is_480p_or_larger != 0 {
            (*sf).inter_sf.prune_warped_prob_thresh = 8;
        }
        if is_720p_or_larger != 0 {
            (*sf).hl_sf.recode_tolerance = 40;
        }
        (*sf).inter_sf.skip_newmv_in_drl = 4;
        (*sf).inter_sf.prune_comp_ref_frames = 2;
        (*sf).mv_sf.skip_fullpel_search_using_startmv_refmv = if boosted != 0 { 0 } else { 1 };
        if is_720p_or_larger == 0 {
            (*sf).inter_sf.mv_cost_upd_level = INTERNAL_COST_UPD_SBROW_SET;
            (*sf).inter_sf.prune_nearest_near_mv_using_refmv_weight =
                if boosted != 0 || allow_screen_content_tools != 0 {
                    0
                } else {
                    1
                };
            (*sf).mv_sf.use_downsampled_sad = 1;
        }
        if is_480p_or_larger == 0 {
            (*sf).part_sf.partition_search_breakout_dist_thr = (1 << 26) as i64;
        }
        if is_480p_or_lesser != 0 {
            (*sf).inter_sf.prune_nearmv_using_neighbors =
                PRUNE_NEARMV_LEVEL1 as i32 as PRUNE_NEARMV_LEVEL;
        } else {
            (*sf).inter_sf.prune_nearmv_using_neighbors =
                PRUNE_NEARMV_LEVEL2 as i32 as PRUNE_NEARMV_LEVEL;
        }
        if is_720p_or_larger != 0 {
            (*sf).part_sf.ext_part_eval_based_on_cur_best =
                if allow_screen_content_tools != 0 || frame_is_intra_only(cm) != 0 {
                    0
                } else {
                    1
                };
            (*sf).part_sf.auto_max_partition_based_on_simple_motion =
                NOT_IN_USE as i32 as MAX_PART_PRED_MODE;
        }
        if is_480p_or_larger != 0 {
            (*sf).tpl_sf.reduce_num_frames = 1;
        }
    }
    if speed >= 6 {
        (*sf).tx_sf.tx_type_search.winner_mode_tx_type_pruning = 4;
        (*sf).inter_sf.prune_nearmv_using_neighbors =
            PRUNE_NEARMV_LEVEL3 as i32 as PRUNE_NEARMV_LEVEL;
        (*sf).inter_sf.prune_comp_ref_frames = 3;
        (*sf).inter_sf.prune_nearest_near_mv_using_refmv_weight =
            if boosted != 0 || allow_screen_content_tools != 0 {
                0
            } else {
                1
            };
        (*sf).mv_sf.skip_fullpel_search_using_startmv_refmv = if boosted != 0 { 0 } else { 2 };
        if is_480p_or_larger != 0 && is_720p_or_larger == 0 {
            (*sf).part_sf.auto_max_partition_based_on_simple_motion =
                DIRECT_PRED as i32 as MAX_PART_PRED_MODE;
        }
        if is_480p_or_larger != 0 {
            (*sf).hl_sf.allow_sub_blk_me_in_tf = 1;
        }
        if is_1080p_or_larger != 0 {
            (*sf).part_sf.default_min_partition_size = BLOCK_8X8;
        }
        if is_720p_or_larger != 0 {
            (*sf).inter_sf.disable_masked_comp = 1;
        }
        if is_720p_or_larger == 0 {
            (*sf).inter_sf.coeff_cost_upd_level = INTERNAL_COST_UPD_SBROW;
            (*sf).inter_sf.mode_cost_upd_level = INTERNAL_COST_UPD_SBROW;
        }
        if is_720p_or_larger != 0 {
            (*sf).part_sf.use_square_partition_only_threshold = BLOCK_32X32;
            (*sf).part_sf.partition_search_breakout_dist_thr = (1 << 28) as i64;
        } else {
            (*sf).part_sf.use_square_partition_only_threshold = BLOCK_16X16;
            (*sf).part_sf.partition_search_breakout_dist_thr = (1 << 26) as i64;
        }
        if is_720p_or_larger != 0 {
            (*sf).inter_sf.prune_ref_mv_idx_search = 2;
        } else {
            (*sf).inter_sf.prune_ref_mv_idx_search = 1;
        }
        if is_720p_or_larger != 0 {
            (*sf).mv_sf.use_bsize_dependent_search_method = 1;
        } else {
            (*sf).mv_sf.use_bsize_dependent_search_method = 2;
        }
        if is_720p_or_larger == 0 {
            (*sf).tx_sf.tx_type_search.fast_inter_tx_type_prob_thresh =
                if is_boosted_arf2_bwd_type != 0 {
                    450
                } else {
                    150
                };
        }
        (*sf).lpf_sf.cdef_pick_method = CDEF_FAST_SEARCH_LVL4;
        (*sf).hl_sf.recode_tolerance = 55;
    }
    if (*cpi).oxcf.enable_low_complexity_decode != 0 {
        set_good_speed_features_lc_dec_framesize_dependent(cpi, sf, speed);
    }
    if (*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_IQ as i32 as u32
        || (*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_SSIMULACRA2 as i32 as u32
    {
        (*sf).intra_sf.skip_intra_in_interframe = 0;
    }
}
unsafe extern "C-unwind" fn set_good_speed_features_framesize_independent(
    cpi: *const AV1_COMP,
    sf: *mut SPEED_FEATURES,
    speed: i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let boosted: i32 = frame_is_boosted(cpi) as i32;
    let is_boosted_arf2_bwd_type: i32 = (boosted != 0
        || (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32
            == INTNL_ARF_UPDATE as i32) as i32;
    let is_inter_frame: i32 = ((*gf_group).frame_type[(*cpi).gf_frame_index as usize] as i32
        == INTER_FRAME as i32) as i32;
    let allow_screen_content_tools: i32 = (*cm).features.allow_screen_content_tools as i32;
    let use_hbd: i32 = (*cpi).oxcf.use_highbitdepth as i32;
    if !(*cpi).oxcf.tile_cfg.enable_large_scale_tile {
        (*sf).hl_sf.high_precision_mv_usage = LAST_MV_DATA as i32 as MV_PREC_LOGIC;
    }
    (*sf).gm_sf.gm_search_type = (if boosted != 0 {
        GM_REDUCED_REF_SEARCH_SKIP_L2_L3_ARF2 as i32
    } else {
        GM_SEARCH_CLOSEST_REFS_ONLY as i32
    }) as GM_SEARCH_TYPE;
    (*sf).gm_sf.prune_ref_frame_for_gm_search = if boosted != 0 { 0 } else { 1 };
    (*sf).gm_sf.disable_gm_search_based_on_stats = 1;
    (*sf).part_sf.ml_prune_partition = 1;
    (*sf).part_sf.prune_ext_partition_types_search_level = 1;
    (*sf).part_sf.prune_part4_search = 2;
    (*sf).part_sf.simple_motion_search_prune_rect = 1;
    (*sf).part_sf.ml_predict_breakout_level = if use_hbd != 0 { 1 } else { 3 };
    (*sf).part_sf.reuse_prev_rd_results_for_part_ab = 1;
    (*sf).part_sf.use_best_rd_for_pruning = 1;
    (*sf).part_sf.simple_motion_search_prune_agg = if allow_screen_content_tools != 0 {
        NO_PRUNING as i32
    } else {
        SIMPLE_AGG_LVL0 as i32
    };
    (*sf).inter_sf.inter_mode_rd_model_estimation = if (*cpi).oxcf.algo_cfg.sharpness != 0 {
        0
    } else {
        1
    };
    (*sf).inter_sf.model_based_post_interp_filter_breakout = 1;
    (*sf).inter_sf.prune_compound_using_single_ref = 1;
    (*sf).inter_sf.prune_mode_search_simple_translation = 1;
    (*sf).inter_sf.prune_ref_frame_for_rect_partitions =
        if boosted != 0 || allow_screen_content_tools != 0 {
            0
        } else if is_boosted_arf2_bwd_type != 0 {
            1
        } else {
            2
        };
    (*sf).inter_sf.reduce_inter_modes = if boosted != 0 { 1 } else { 2 };
    (*sf).inter_sf.selective_ref_frame = 1;
    (*sf).inter_sf.use_dist_wtd_comp_flag =
        DIST_WTD_COMP_SKIP_MV_SEARCH as i32 as DIST_WTD_COMP_FLAG;
    (*sf).inter_sf.enable_fast_compound_mode_search = 1;
    (*sf).inter_sf.prune_inter_modes_based_on_tpl = 1;
    (*sf).interp_sf.use_fast_interpolation_filter_search = 1;
    (*sf).interp_sf.disable_dual_filter = 1;
    (*sf).interp_sf.use_more_sharp_interp = if boosted != 0 { 0 } else { 1 };
    (*sf).intra_sf.intra_pruning_with_hog = 1;
    (*sf).tx_sf.adaptive_txb_search_level = 1;
    (*sf).tx_sf.intra_tx_size_search_init_depth_sqr = 1;
    (*sf).tx_sf.model_based_prune_tx_search_level = 1;
    (*sf).tx_sf.tx_type_search.use_reduced_intra_txset = 1;
    (*sf).tpl_sf.search_method = NSTEP_8PT as i32 as SEARCH_METHODS;
    (*sf).rt_sf.use_nonrd_pick_mode = 0;
    (*sf).rt_sf.discount_color_cost = 0;
    (*sf).rt_sf.use_real_time_ref_set = 0;
    if (*cpi).twopass_frame.fr_content_type as i32 == FC_GRAPHICS_ANIMATION as i32
        || (*cpi).use_screen_content_tools != 0
    {
        (*sf).mv_sf.exhaustive_searches_thresh = 1 << 20;
    } else {
        (*sf).mv_sf.exhaustive_searches_thresh = 1 << 25;
    }
    (*sf).mv_sf.disable_extensive_joint_motion_search = 1;
    (*sf).rd_sf.perform_coeff_opt = 1;
    (*sf).hl_sf.superres_auto_search_type = SUPERRES_AUTO_DUAL as i32 as SUPERRES_AUTO_SEARCH_TYPE;
    (*sf).lpf_sf.reduce_wiener_window_size = 1;
    if speed >= 1 {
        (*sf).hl_sf.adjust_num_frames_for_arf_filtering = if allow_screen_content_tools != 0 {
            0
        } else {
            1
        };
        (*sf).part_sf.intra_cnn_based_part_prune_level = if allow_screen_content_tools != 0 {
            0
        } else {
            2
        };
        (*sf).part_sf.simple_motion_search_prune_agg = if allow_screen_content_tools != 0 {
            NO_PRUNING as i32
        } else {
            SIMPLE_AGG_LVL1 as i32
        };
        (*sf).part_sf.simple_motion_search_early_term_none = 1;
        (*sf).part_sf.simple_motion_search_split = if allow_screen_content_tools != 0 {
            1
        } else {
            2
        };
        (*sf).part_sf.ml_predict_breakout_level = if use_hbd != 0 { 2 } else { 3 };
        (*sf).part_sf.prune_h_or_v_4part_using_sms_info = if boosted != 0 { 0 } else { 1 } != 0;
        (*sf).mv_sf.exhaustive_searches_thresh <<= 1;
        (*sf).mv_sf.obmc_full_pixel_search_level = 1;
        (*sf).mv_sf.use_accurate_subpel_search = USE_4_TAPS as i32 as SUBPEL_SEARCH_TYPE;
        (*sf).inter_sf.prune_comp_search_by_single_result = if boosted != 0 { 2 } else { 1 };
        (*sf).inter_sf.prune_comp_type_by_comp_avg = 1;
        (*sf).inter_sf.prune_comp_type_by_model_rd = if boosted != 0 { 0 } else { 1 };
        (*sf).inter_sf.prune_ref_frame_for_rect_partitions =
            if frame_is_intra_only(&(*cpi).common) != 0 || allow_screen_content_tools != 0 {
                0
            } else if boosted != 0 {
                1
            } else {
                2
            };
        (*sf).inter_sf.reduce_inter_modes = if boosted != 0 { 1 } else { 3 };
        (*sf).inter_sf.reuse_inter_intra_mode = 1;
        (*sf).inter_sf.selective_ref_frame = 2;
        (*sf).inter_sf.skip_arf_compound = 1;
        (*sf).inter_sf.prune_comp_using_best_single_mode_ref = 2;
        (*sf).inter_sf.use_dist_wtd_comp_flag = DIST_WTD_COMP_DISABLED as i32 as DIST_WTD_COMP_FLAG;
        (*sf).inter_sf.enable_comp_wedge_search_using_model_rd = 1;
        (*sf).interp_sf.use_interp_filter = 1;
        (*sf).interp_sf.skip_model_rd_uv = 1;
        (*sf).intra_sf.prune_palette_search_level = 1;
        (*sf).tx_sf.adaptive_txb_search_level = 2;
        (*sf).tx_sf.inter_tx_size_search_init_depth_rect = 1;
        (*sf).tx_sf.inter_tx_size_search_init_depth_sqr = 1;
        (*sf).tx_sf.intra_tx_size_search_init_depth_rect = 1;
        (*sf).tx_sf.model_based_prune_tx_search_level = 0;
        (*sf).tx_sf.tx_type_search.ml_tx_split_thresh = 4000;
        (*sf).tx_sf.tx_type_search.prune_2d_txfm_mode =
            TX_TYPE_PRUNE_2 as i32 as TX_TYPE_PRUNE_MODE;
        (*sf).tx_sf.tx_type_search.skip_tx_search = 1;
        (*sf).tx_sf.prune_inter_tx_split_rd_eval_lvl = 1;
        (*sf).rd_sf.perform_coeff_opt = if boosted != 0 { 2 } else { 3 };
        (*sf).rd_sf.tx_domain_dist_level = if boosted != 0 { 1 } else { 2 };
        (*sf).rd_sf.tx_domain_dist_thres_level = 1;
        (*sf).lpf_sf.dual_sgr_penalty_level = 1;
        (*sf).lpf_sf.enable_sgr_ep_pruning = 1;
        (*sf).tpl_sf.skip_alike_starting_mv = 1;
    }
    if speed >= 2 {
        (*sf).hl_sf.recode_loop = ALLOW_RECODE_KFARFGF as i32 as RECODE_LOOP_TYPE;
        (*sf).part_sf.simple_motion_search_prune_agg = if allow_screen_content_tools != 0 {
            NO_PRUNING as i32
        } else {
            SIMPLE_AGG_LVL2 as i32
        };
        (*sf).fp_sf.skip_motion_search_threshold = 25;
        (*sf).gm_sf.num_refinement_steps = 2;
        (*sf).part_sf.reuse_best_prediction_for_part_ab =
            (frame_is_intra_only(&(*cpi).common) == 0) as i32;
        (*sf).mv_sf.simple_motion_subpel_force_stop = QUARTER_PEL as i32 as SUBPEL_FORCE_STOP;
        (*sf).mv_sf.subpel_iters_per_step = 1;
        (*sf).mv_sf.reduce_search_range = 1;
        (*sf).inter_sf.adaptive_rd_thresh = 1;
        (*sf).inter_sf.disable_interinter_wedge_var_thresh = 100 as u32;
        (*sf).inter_sf.fast_interintra_wedge_search = 1;
        (*sf).inter_sf.prune_comp_search_by_single_result = if boosted != 0 { 4 } else { 1 };
        (*sf).inter_sf.prune_ext_comp_using_neighbors = 1;
        (*sf).inter_sf.prune_comp_type_by_comp_avg = 2;
        (*sf).inter_sf.selective_ref_frame = 3;
        (*sf).inter_sf.reuse_mask_search_results = 1;
        set_txfm_rd_gate_level(
            ((*sf).inter_sf.txfm_rd_gate_level).as_mut_ptr(),
            if boosted != 0 { 0 } else { 1 },
        );
        (*sf).inter_sf.inter_mode_txfm_breakout = if boosted != 0 { 0 } else { 1 };
        (*sf).inter_sf.alt_ref_search_fp = 1;
        (*sf).inter_sf.prune_single_ref = if boosted != 0 { 1 } else { 2 };
        (*sf).interp_sf.adaptive_interp_filter_search = 1;
        (*sf).intra_sf.intra_pruning_with_hog = 2;
        (*sf).intra_sf.skip_intra_in_interframe = if is_inter_frame != 0 { 2 } else { 1 };
        (*sf).intra_sf.skip_filter_intra_in_inter_frames = 1;
        (*sf).tpl_sf.prune_starting_mv = 1;
        (*sf).tpl_sf.search_method = DIAMOND as i32 as SEARCH_METHODS;
        (*sf).rd_sf.perform_coeff_opt = if is_boosted_arf2_bwd_type != 0 { 3 } else { 4 };
        (*sf).rd_sf.use_mb_rd_hash = 1;
        (*sf).lpf_sf.prune_wiener_based_on_src_var = 1;
        (*sf).lpf_sf.prune_sgr_based_on_wiener = 1;
        (*sf).lpf_sf.disable_loop_restoration_chroma = if boosted != 0 { 0 } else { 1 };
        (*sf).tpl_sf.allow_compound_pred = 0;
        (*sf).tpl_sf.prune_ref_frames_in_tpl = 1;
        (*sf).tx_sf.prune_inter_tx_split_rd_eval_lvl = 2;
    }
    if speed >= 3 {
        (*sf).hl_sf.high_precision_mv_usage = CURRENT_Q as i32 as MV_PREC_LOGIC;
        (*sf).hl_sf.weight_calc_level_in_tf = 1;
        (*sf).gm_sf.prune_ref_frame_for_gm_search = 1;
        (*sf).gm_sf.prune_zero_mv_with_sse = 1;
        (*sf).gm_sf.num_refinement_steps = 0;
        (*sf).part_sf.simple_motion_search_prune_agg = if allow_screen_content_tools != 0 {
            SIMPLE_AGG_LVL0 as i32
        } else if boosted != 0 {
            SIMPLE_AGG_LVL3 as i32
        } else {
            QIDX_BASED_AGG_LVL1 as i32
        };
        (*sf).part_sf.prune_ext_part_using_split_info = 1;
        (*sf).part_sf.simple_motion_search_rect_split = 1;
        (*sf).part_sf.prune_h_or_v_4part_using_sms_info = 1 != 0;
        (*sf).mv_sf.subpel_search_method = SUBPEL_TREE_PRUNED as i32 as SUBPEL_SEARCH_METHOD;
        (*sf).mv_sf.search_method = DIAMOND as i32 as SEARCH_METHODS;
        (*sf).mv_sf.disable_second_mv = 2;
        (*sf).mv_sf.prune_mesh_search = PRUNE_MESH_SEARCH_LVL_1;
        (*sf).mv_sf.use_intrabc = 0;
        (*sf).inter_sf.disable_interinter_wedge_newmv_search = if boosted != 0 { 0 } else { 1 };
        (*sf).inter_sf.mv_cost_upd_level = INTERNAL_COST_UPD_SBROW;
        (*sf).inter_sf.disable_onesided_comp = 1;
        (*sf).inter_sf.disable_interintra_wedge_var_thresh = u32::MAX;
        (*sf).inter_sf.perform_best_rd_based_gating_for_chroma = 1;
        (*sf).inter_sf.prune_inter_modes_based_on_tpl = if boosted != 0 { 1 } else { 2 };
        (*sf).inter_sf.prune_comp_search_by_single_result = if boosted != 0 { 4 } else { 2 };
        (*sf).inter_sf.selective_ref_frame = 5;
        (*sf).inter_sf.reuse_compound_type_decision = 1;
        set_txfm_rd_gate_level(
            ((*sf).inter_sf.txfm_rd_gate_level).as_mut_ptr(),
            if boosted != 0 {
                0
            } else if is_boosted_arf2_bwd_type != 0 {
                1
            } else {
                2
            },
        );
        (*sf).inter_sf.inter_mode_txfm_breakout = if boosted != 0 { 0 } else { 2 };
        (*sf).inter_sf.prune_single_ref = 2;
        (*sf).interp_sf.adaptive_interp_filter_search = 2;
        (*sf).intra_sf.chroma_intra_pruning_with_hog = 2;
        (*sf).intra_sf.intra_pruning_with_hog = 3;
        (*sf).intra_sf.prune_palette_search_level = 2;
        (*sf).intra_sf.top_intra_model_count_allowed = 2;
        (*sf).tpl_sf.prune_starting_mv = 2;
        (*sf).tpl_sf.skip_alike_starting_mv = 2;
        (*sf).tpl_sf.prune_intra_modes = 1;
        (*sf).tpl_sf.reduce_first_step_size = 6;
        (*sf).tpl_sf.subpel_force_stop = QUARTER_PEL as i32 as SUBPEL_FORCE_STOP;
        (*sf).tx_sf.adaptive_txb_search_level = if boosted != 0 { 2 } else { 3 };
        (*sf).tx_sf.tx_type_search.use_skip_flag_prediction = 2;
        (*sf).tx_sf.tx_type_search.prune_2d_txfm_mode =
            TX_TYPE_PRUNE_3 as i32 as TX_TYPE_PRUNE_MODE;
        (*sf).winner_mode_sf.enable_winner_mode_for_coeff_opt = 1;
        (*sf)
            .winner_mode_sf
            .enable_winner_mode_for_use_tx_domain_dist = 1;
        (*sf).winner_mode_sf.motion_mode_for_winner_cand = if boosted != 0 {
            0
        } else if (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32
            == INTNL_ARF_UPDATE as i32
        {
            1
        } else {
            2
        };
        (*sf).winner_mode_sf.prune_winner_mode_eval_level = if boosted != 0 { 0 } else { 4 };
        (*sf).lpf_sf.prune_sgr_based_on_wiener = if allow_screen_content_tools != 0 {
            1
        } else {
            2
        };
        (*sf).lpf_sf.prune_wiener_based_on_src_var = 2;
        (*sf).lpf_sf.use_coarse_filter_level_search = if frame_is_intra_only(&(*cpi).common) != 0 {
            0
        } else {
            1
        };
        (*sf).lpf_sf.use_downsampled_wiener_stats = 1;
    }
    if speed >= 4 {
        (*sf).mv_sf.subpel_search_method = SUBPEL_TREE_PRUNED_MORE as i32 as SUBPEL_SEARCH_METHOD;
        (*sf).gm_sf.prune_zero_mv_with_sse = 2;
        (*sf).gm_sf.downsample_level = 1;
        (*sf).part_sf.simple_motion_search_prune_agg = if allow_screen_content_tools != 0 {
            SIMPLE_AGG_LVL0 as i32
        } else {
            SIMPLE_AGG_LVL4 as i32
        };
        (*sf).part_sf.simple_motion_search_reduce_search_steps = 4;
        (*sf).part_sf.prune_ext_part_using_split_info = 2;
        (*sf).part_sf.ml_predict_breakout_level = 3;
        (*sf).part_sf.prune_rectangular_split_based_on_qidx =
            if allow_screen_content_tools != 0 || frame_is_intra_only(&(*cpi).common) != 0 {
                0
            } else {
                1
            };
        (*sf).inter_sf.alt_ref_search_fp = 2;
        (*sf).inter_sf.txfm_rd_gate_level[TX_SEARCH_DEFAULT as i32 as usize] =
            if boosted != 0 { 0 } else { 3 };
        (*sf).inter_sf.txfm_rd_gate_level[TX_SEARCH_MOTION_MODE as i32 as usize] =
            if boosted != 0 { 0 } else { 5 };
        (*sf).inter_sf.txfm_rd_gate_level[TX_SEARCH_COMP_TYPE_MODE as i32 as usize] =
            if boosted != 0 { 0 } else { 3 };
        (*sf).inter_sf.prune_inter_modes_based_on_tpl = if boosted != 0 { 1 } else { 3 };
        (*sf).inter_sf.prune_ext_comp_using_neighbors = 2;
        (*sf).inter_sf.prune_obmc_prob_thresh = i32::MAX;
        (*sf).inter_sf.disable_interinter_wedge_var_thresh = u32::MAX;
        (*sf).interp_sf.cb_pred_filter_search = 1;
        (*sf).interp_sf.skip_sharp_interp_filter_search = 1;
        (*sf).interp_sf.use_interp_filter = 2;
        (*sf).interp_sf.use_more_sharp_interp = 0;
        (*sf).intra_sf.intra_uv_mode_mask[TX_16X16 as i32 as usize] = UV_INTRA_DC_H_V_CFL as i32;
        (*sf).intra_sf.intra_uv_mode_mask[TX_32X32 as i32 as usize] = UV_INTRA_DC_H_V_CFL as i32;
        (*sf).intra_sf.intra_uv_mode_mask[TX_64X64 as i32 as usize] = UV_INTRA_DC_H_V_CFL as i32;
        (*sf).intra_sf.skip_intra_in_interframe = 4;
        (*sf).mv_sf.simple_motion_subpel_force_stop = HALF_PEL as i32 as SUBPEL_FORCE_STOP;
        (*sf).mv_sf.prune_mesh_search = PRUNE_MESH_SEARCH_LVL_2;
        (*sf).tpl_sf.subpel_force_stop = HALF_PEL as i32 as SUBPEL_FORCE_STOP;
        (*sf).tpl_sf.search_method = FAST_BIGDIA as i32 as SEARCH_METHODS;
        (*sf).tpl_sf.use_sad_for_mode_decision = 1;
        (*sf).tx_sf.tx_type_search.fast_intra_tx_type_search = 1;
        (*sf).rd_sf.perform_coeff_opt = if is_boosted_arf2_bwd_type != 0 { 5 } else { 7 };
        (*sf).winner_mode_sf.multi_winner_mode_type = (if frame_is_intra_only(&(*cpi).common) != 0 {
            MULTI_WINNER_MODE_DEFAULT as i32
        } else {
            MULTI_WINNER_MODE_OFF as i32
        }) as MULTI_WINNER_MODE_TYPE;
        (*sf).winner_mode_sf.dc_blk_pred_level = if boosted != 0 { 0 } else { 2 };
        (*sf).lpf_sf.lpf_pick = LPF_PICK_FROM_FULL_IMAGE_NON_DUAL as i32 as LPF_PICK_METHOD;
    }
    if speed >= 5 {
        (*sf).hl_sf.adjust_num_frames_for_arf_filtering = if allow_screen_content_tools != 0 {
            0
        } else {
            2
        };
        (*sf).fp_sf.reduce_mv_step_param = 4;
        (*sf).part_sf.simple_motion_search_prune_agg = if allow_screen_content_tools != 0 {
            SIMPLE_AGG_LVL0 as i32
        } else {
            SIMPLE_AGG_LVL5 as i32
        };
        (*sf).part_sf.ext_partition_eval_thresh = (if allow_screen_content_tools != 0 {
            BLOCK_8X8 as i32
        } else {
            BLOCK_16X16 as i32
        }) as BLOCK_SIZE;
        (*sf).part_sf.prune_sub_8x8_partition_level = if allow_screen_content_tools != 0 {
            1
        } else {
            2
        };
        (*sf).mv_sf.warp_search_method = WARP_SEARCH_DIAMOND as i32 as WARP_SEARCH_METHOD;
        (*sf).inter_sf.prune_inter_modes_if_skippable = 1;
        (*sf).inter_sf.prune_single_ref = if is_boosted_arf2_bwd_type != 0 { 0 } else { 3 };
        (*sf).inter_sf.txfm_rd_gate_level[TX_SEARCH_DEFAULT as i32 as usize] =
            if boosted != 0 { 0 } else { 4 };
        (*sf).inter_sf.txfm_rd_gate_level[TX_SEARCH_COMP_TYPE_MODE as i32 as usize] =
            if boosted != 0 { 0 } else { 5 };
        (*sf).inter_sf.enable_fast_compound_mode_search = 2;
        (*sf).interp_sf.skip_interp_filter_search = if boosted != 0 { 0 } else { 1 };
        (*sf).intra_sf.chroma_intra_pruning_with_hog = 3;
        (*sf).intra_sf.disable_smooth_intra = 1;
        (*sf).winner_mode_sf.multi_winner_mode_type = (if frame_is_intra_only(&(*cpi).common) != 0 {
            MULTI_WINNER_MODE_FAST as i32
        } else {
            MULTI_WINNER_MODE_OFF as i32
        }) as MULTI_WINNER_MODE_TYPE;
        (*sf).lpf_sf.enable_sgr_ep_pruning = 2;
        (*sf).lpf_sf.disable_wiener_coeff_refine_search = 1 != 0;
        (*sf).tpl_sf.prune_starting_mv = 3;
        (*sf).tpl_sf.use_y_only_rate_distortion = 1;
        (*sf).tpl_sf.subpel_force_stop = FULL_PEL as i32 as SUBPEL_FORCE_STOP;
        (*sf).tpl_sf.gop_length_decision_method = 2;
        (*sf).tpl_sf.use_sad_for_mode_decision = 2;
        (*sf).winner_mode_sf.dc_blk_pred_level = 2;
        (*sf).fp_sf.disable_recon = 1;
    }
    if speed >= 6 {
        (*sf).hl_sf.disable_extra_sc_testing = 1;
        (*sf).hl_sf.second_alt_ref_filtering = 0;
        (*sf).gm_sf.downsample_level = 2;
        (*sf).inter_sf.prune_inter_modes_based_on_tpl = if boosted != 0 { 1 } else { 4 };
        (*sf).inter_sf.selective_ref_frame = 6;
        (*sf).inter_sf.prune_single_ref = if is_boosted_arf2_bwd_type != 0 { 0 } else { 4 };
        (*sf).inter_sf.prune_ext_comp_using_neighbors = 3;
        (*sf).intra_sf.chroma_intra_pruning_with_hog = 4;
        (*sf).intra_sf.intra_pruning_with_hog = 4;
        (*sf).intra_sf.intra_uv_mode_mask[TX_32X32 as i32 as usize] = UV_INTRA_DC as i32;
        (*sf).intra_sf.intra_uv_mode_mask[TX_64X64 as i32 as usize] = UV_INTRA_DC as i32;
        (*sf).intra_sf.intra_y_mode_mask[TX_32X32 as i32 as usize] = INTRA_DC as i32;
        (*sf).intra_sf.intra_y_mode_mask[TX_64X64 as i32 as usize] = INTRA_DC as i32;
        (*sf).intra_sf.early_term_chroma_palette_size_search = 1;
        (*sf).part_sf.prune_rectangular_split_based_on_qidx =
            if boosted != 0 || allow_screen_content_tools != 0 {
                0
            } else {
                2
            };
        (*sf).part_sf.prune_part4_search = 3;
        (*sf).mv_sf.simple_motion_subpel_force_stop = FULL_PEL as i32 as SUBPEL_FORCE_STOP;
        (*sf).tpl_sf.gop_length_decision_method = 3;
        (*sf).rd_sf.perform_coeff_opt = if is_boosted_arf2_bwd_type != 0 { 6 } else { 8 };
        (*sf).winner_mode_sf.dc_blk_pred_level = 3;
        (*sf).winner_mode_sf.multi_winner_mode_type =
            MULTI_WINNER_MODE_OFF as i32 as MULTI_WINNER_MODE_TYPE;
        (*sf).fp_sf.skip_zeromv_motion_search = 1;
    }
    if (*cpi).oxcf.enable_low_complexity_decode != 0 {
        set_good_speed_features_lc_dec_framesize_independent(cpi, sf, speed);
    }
    if (*cpi).oxcf.algo_cfg.sharpness == 3 {
        (*sf).tx_sf.adaptive_txb_search_level = 0;
        (*sf).tx_sf.tx_type_search.use_skip_flag_prediction = 0;
    }
    if (*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_IQ as i32 as u32
        || (*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_SSIMULACRA2 as i32 as u32
    {
        (*sf).intra_sf.skip_intra_in_interframe = 0;
        (*sf).inter_sf.inter_mode_rd_model_estimation = 0;
        (*sf).mv_sf.use_intrabc = 1;
        if (*sf).intra_sf.intra_pruning_with_hog > 3 {
            (*sf).intra_sf.intra_pruning_with_hog = 3;
        }
        if (*sf).intra_sf.chroma_intra_pruning_with_hog > 3 {
            (*sf).intra_sf.chroma_intra_pruning_with_hog = 3;
        }
    }
}
unsafe extern "C-unwind" fn set_rt_speed_feature_framesize_dependent(
    cpi: *const AV1_COMP,
    sf: *mut SPEED_FEATURES,
    speed: i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let boosted: i32 = frame_is_boosted(cpi) as i32;
    let is_1080p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 1080) as i32;
    let is_720p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 720) as i32;
    let is_480p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 480) as i32;
    let is_360p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 360) as i32;
    if is_360p_or_larger == 0 {
        (*sf).rt_sf.prune_intra_mode_based_on_mv_range = BLOCK_4X8;
        (*sf).rt_sf.prune_inter_modes_wrt_gf_arf_based_on_sad = 1;
        if speed >= 6 {
            (*sf).winner_mode_sf.prune_winner_mode_eval_level = if boosted != 0 { 0 } else { 2 };
        }
        if speed == 7 {
            (*sf).rt_sf.prefer_large_partition_blocks = 2;
        }
        if speed >= 7 {
            (*sf).lpf_sf.cdef_pick_method = CDEF_PICK_FROM_Q;
            (*sf).rt_sf.check_only_zero_zeromv_on_large_blocks = 1 != 0;
            (*sf).rt_sf.use_rtc_tf = 2;
        }
        if speed == 8 {
            (*sf).rt_sf.prefer_large_partition_blocks = 1;
        }
        if speed >= 8 {
            (*sf).rt_sf.use_nonrd_filter_search = 1;
            (*sf).rt_sf.tx_size_level_based_on_qstep = 1;
        }
        if speed >= 9 {
            (*sf).rt_sf.use_comp_ref_nonrd = 0;
            (*sf).rt_sf.nonrd_aggressive_skip = 1;
            (*sf).rt_sf.skip_intra_pred = 1;
            (*sf).rt_sf.enable_ref_short_signaling = (*sf).rt_sf.use_nonrd_altref_frame == 0
                && ((*sf).rt_sf.use_comp_ref_nonrd == 0
                    || (*sf).rt_sf.ref_frame_comp_nonrd[1] == 0
                        && (*sf).rt_sf.ref_frame_comp_nonrd[2] == 0);
            (*sf).rt_sf.use_adaptive_subpel_search = 0 != 0;
        }
        if speed >= 10 {
            (*sf).rt_sf.estimate_motion_for_var_based_partition = 0;
            (*sf).rt_sf.skip_intra_pred = 2;
            (*sf).rt_sf.hybrid_intra_pickmode = 3;
            (*sf).rt_sf.reduce_mv_pel_precision_lowcomplex = 1;
            (*sf).rt_sf.reduce_mv_pel_precision_highmotion = 2;
            (*sf).rt_sf.use_nonrd_filter_search = 0;
        }
    } else {
        (*sf).rt_sf.prune_intra_mode_based_on_mv_range = BLOCK_8X4;
        (*sf).intra_sf.skip_filter_intra_in_inter_frames = 1;
        if speed <= 5 {
            (*sf).tx_sf.tx_type_search.fast_inter_tx_type_prob_thresh =
                if boosted != 0 { i32::MAX } else { 350 };
            (*sf).winner_mode_sf.prune_winner_mode_eval_level = if boosted != 0 { 0 } else { 2 };
        }
        if speed == 6 {
            (*sf).part_sf.disable_8x8_part_based_on_qidx = 1;
        }
        if speed >= 6 {
            (*sf).rt_sf.skip_newmv_mode_based_on_sse = 2;
        }
        if speed == 7 {
            (*sf).rt_sf.prefer_large_partition_blocks = 1;
            if (*cpi).rc.rtc_external_ratectrl == 0
                && (if (*cm).width < (*cm).height {
                    (*cm).width
                } else {
                    (*cm).height
                }) <= 720
                && !(*cpi).oxcf.use_highbitdepth
            {
                (*sf).hl_sf.accurate_bit_estimate =
                    ((*cpi).oxcf.q_cfg.aq_mode as i32 == NO_AQ as i32) as i32;
            }
        }
        if speed >= 7 {
            (*sf).rt_sf.use_rtc_tf = 1;
        }
        if speed == 8 && (*(*cpi).ppi).use_svc == 0 {
            (*sf).rt_sf.short_circuit_low_temp_var = 0;
            (*sf).rt_sf.use_nonrd_altref_frame = 1;
        }
        if speed >= 8 {
            (*sf).rt_sf.tx_size_level_based_on_qstep = 2;
        }
        if speed >= 9 {
            (*sf).rt_sf.gf_length_lvl = 1;
            (*sf).rt_sf.skip_cdef_sb = 1;
            (*sf).rt_sf.sad_based_adp_altref_lag = 2;
            (*sf).rt_sf.reduce_mv_pel_precision_highmotion = 2;
            (*sf).rt_sf.use_adaptive_subpel_search = 1 != 0;
            (*sf).interp_sf.cb_pred_filter_search = 1;
        }
        if speed >= 10 {
            (*sf).rt_sf.hybrid_intra_pickmode = 2;
            (*sf).rt_sf.sad_based_adp_altref_lag = 4;
            (*sf).rt_sf.tx_size_level_based_on_qstep = 0;
            (*sf).rt_sf.reduce_mv_pel_precision_highmotion = 3;
            (*sf).rt_sf.use_adaptive_subpel_search = 0 != 0;
            (*sf).interp_sf.cb_pred_filter_search = 2;
        }
    }
    if is_480p_or_larger == 0 {
        if speed == 7 {
            (*sf).rt_sf.nonrd_check_partition_merge_mode = 2;
        }
    }
    if is_720p_or_larger == 0 {
        if speed >= 9 {
            (*sf).rt_sf.force_large_partition_blocks_intra = 1;
        }
    } else {
        if speed >= 6 {
            (*sf).rt_sf.skip_newmv_mode_based_on_sse = 3;
        }
        if speed == 7 {
            (*sf).rt_sf.prefer_large_partition_blocks = 0;
        }
        if speed >= 7 {
            (*sf).rt_sf.reduce_mv_pel_precision_lowcomplex = 2;
            (*sf).rt_sf.reduce_mv_pel_precision_highmotion = 1;
        }
        if speed >= 9 {
            (*sf).rt_sf.sad_based_adp_altref_lag = 1;
            (*sf).rt_sf.reduce_mv_pel_precision_lowcomplex = 0;
            (*sf).rt_sf.reduce_mv_pel_precision_highmotion = 2;
        }
        if speed >= 10 {
            (*sf).rt_sf.sad_based_adp_altref_lag = 3;
            (*sf).rt_sf.reduce_mv_pel_precision_highmotion = 3;
        }
    }
    if is_1080p_or_larger != 0 {
        if speed >= 7 {
            (*sf).rt_sf.reduce_mv_pel_precision_highmotion = 0;
            (*sf).rt_sf.use_adaptive_subpel_search = 0 != 0;
        }
        if speed >= 9 {
            (*sf).interp_sf.cb_pred_filter_search = 0;
        }
    } else {
        if speed >= 9 {
            (*sf).lpf_sf.cdef_pick_method = CDEF_PICK_FROM_Q;
        }
        if speed >= 10 {
            (*sf).rt_sf.nonrd_aggressive_skip = 1;
        }
    }
    if speed >= 11 && (*cpi).oxcf.tune_cfg.content as u32 != AOM_CONTENT_SCREEN as i32 as u32 {
        (*sf).rt_sf.skip_cdef_sb = 1;
        (*sf).rt_sf.force_only_last_ref = 1;
        (*sf).rt_sf.selective_cdf_update = 1;
        (*sf).rt_sf.use_nonrd_filter_search = 0;
        if is_360p_or_larger != 0 {
            (*sf).part_sf.fixed_partition_size = BLOCK_32X32;
            (*sf).rt_sf.use_fast_fixed_part = 1;
            (*sf).rt_sf.reduce_mv_pel_precision_lowcomplex = 2;
        }
        (*sf).rt_sf.increase_source_sad_thresh = 1;
        (*sf).rt_sf.part_early_exit_zeromv = 2;
        (*sf).rt_sf.set_zeromv_skip_based_on_source_sad = 2;
        let mut i: i32 = 0;
        while i < BLOCK_SIZES as i32 {
            (*sf).rt_sf.intra_y_mode_bsize_mask_nrd[i as usize] = INTRA_DC as i32;
            i += 1;
        }
        (*sf).rt_sf.hybrid_intra_pickmode = 0;
    }
    if (*(*cpi).ppi).use_svc != 0 || (*(*cpi).ppi).rtc_ref.set_ref_frame_config != 0 {
        let rtc_ref: *const RTC_REF = &raw mut (*(*cpi).ppi).rtc_ref;
        if (*cpi).svc.number_temporal_layers >= 2
            && (*cpi).svc.temporal_layer_id == 0
            && ((*cpi).svc.spatial_layer_id == 0
                || (*cpi).oxcf.frm_dim_cfg.width * (*cpi).oxcf.frm_dim_cfg.height <= 640 * 360)
        {
            (*sf).mv_sf.search_method = NSTEP as i32 as SEARCH_METHODS;
            (*sf).mv_sf.subpel_search_method = SUBPEL_TREE_PRUNED as i32 as SUBPEL_SEARCH_METHOD;
            (*sf).rt_sf.fullpel_search_step_param = 10;
            (*sf).rt_sf.reduce_mv_pel_precision_highmotion = 0;
            if (*cm).width * (*cm).height <= 352 * 288 {
                (*sf).rt_sf.nonrd_prune_ref_frame_search = 2;
            }
            (*sf).rt_sf.force_large_partition_blocks_intra = 0;
        }
        if speed >= 8 {
            if (*cpi).svc.number_temporal_layers > 2 {
                (*sf).rt_sf.disable_cdf_update_non_reference_frame = 1 != 0;
            }
            (*sf).rt_sf.reduce_mv_pel_precision_highmotion = 3;
            if (*rtc_ref).non_reference_frame != 0 {
                (*sf).rt_sf.nonrd_aggressive_skip = 1;
                (*sf).mv_sf.subpel_search_method =
                    SUBPEL_TREE_PRUNED_MORE as i32 as SUBPEL_SEARCH_METHOD;
            }
        }
        if speed <= 9 && (*cpi).svc.number_temporal_layers > 2 && (*cpi).svc.temporal_layer_id == 0
        {
            (*sf).rt_sf.check_only_zero_zeromv_on_large_blocks = 0 != 0;
        } else {
            (*sf).rt_sf.check_only_zero_zeromv_on_large_blocks = 1 != 0;
        }
        (*sf).rt_sf.frame_level_mode_cost_update = 0 != 0;
        if (*rtc_ref).ref_frame_comp[0] != 0
            || (*rtc_ref).ref_frame_comp[1] != 0
            || (*rtc_ref).ref_frame_comp[2] != 0
        {
            (*sf).rt_sf.use_comp_ref_nonrd = 1;
            (*sf).rt_sf.ref_frame_comp_nonrd[0] = ((*rtc_ref).ref_frame_comp[0] != 0
                && (*rtc_ref).reference[(GOLDEN_FRAME as i32 - 1) as usize] != 0)
                as i32;
            (*sf).rt_sf.ref_frame_comp_nonrd[1] = ((*rtc_ref).ref_frame_comp[1] != 0
                && (*rtc_ref).reference[(LAST2_FRAME as i32 - 1) as usize] != 0)
                as i32;
            (*sf).rt_sf.ref_frame_comp_nonrd[2] = ((*rtc_ref).ref_frame_comp[2] != 0
                && (*rtc_ref).reference[(ALTREF_FRAME as i32 - 1) as usize] != 0)
                as i32;
        } else {
            (*sf).rt_sf.use_comp_ref_nonrd = 0;
        }
        if (*cpi).svc.number_spatial_layers > 1 || (*cpi).svc.number_temporal_layers > 1 {
            (*sf).hl_sf.accurate_bit_estimate = 0;
        }
        (*sf).rt_sf.estimate_motion_for_var_based_partition = 1;
        if (*(*cpi).ppi).rtc_ref.bias_recovery_frame {
            (*sf).mv_sf.search_method = NSTEP as i32 as SEARCH_METHODS;
            (*sf).mv_sf.subpel_search_method = SUBPEL_TREE as i32 as SUBPEL_SEARCH_METHOD;
            (*sf).rt_sf.fullpel_search_step_param = 8;
            (*sf).rt_sf.nonrd_aggressive_skip = 0;
        }
    }
    if (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32 {
        (*sf).rt_sf.rt_use_intrabc = 1;
        (*sf).rt_sf.rt_prune_intrabc_nonrd = 1;
        (*sf).mv_sf.intrabc_search_level = 1;
        (*sf).mv_sf.hash_max_8x8_intrabc_blocks = 1;
        (*sf).mv_sf.prune_intrabc_candidate_block_hash_search = 1;
        if speed >= 7 {
            (*sf).rt_sf.rt_intrabc_miss_mode = 2;
            (*sf).rt_sf.reduce_mv_pel_precision_highmotion = 0;
            (*sf).mv_sf.use_bsize_dependent_search_method = 0;
            (*sf).rt_sf.skip_cdef_sb = 1;
            (*sf).rt_sf.increase_color_thresh_palette = 1 != 0;
            if frame_is_intra_only(cm) == 0 {
                (*sf).rt_sf.dct_only_palette_nonrd = 1;
            }
        }
        if speed >= 8 {
            (*sf).rt_sf.nonrd_check_partition_merge_mode = 3;
            (*sf).rt_sf.nonrd_prune_ref_frame_search = 1;
            (*sf).rt_sf.use_nonrd_filter_search = 0;
            (*sf).rt_sf.prune_hv_pred_modes_using_src_sad = 0 != 0;
        }
        if speed >= 9 {
            (*sf).rt_sf.prune_idtx_nonrd = 1;
            (*sf).rt_sf.part_early_exit_zeromv = 2;
            (*sf).rt_sf.skip_lf_screen = 1;
            (*sf).rt_sf.nonrd_prune_ref_frame_search = 3;
            (*sf).rt_sf.var_part_split_threshold_shift = 10;
            (*sf).mv_sf.subpel_search_method =
                SUBPEL_TREE_PRUNED_MORE as i32 as SUBPEL_SEARCH_METHOD;
            (*sf).rt_sf.reduce_mv_pel_precision_lowcomplex = 1;
            (*sf).lpf_sf.cdef_pick_method = CDEF_PICK_FROM_Q;
            (*sf).rt_sf.nonrd_check_partition_merge_mode = 0;
            (*sf).interp_sf.cb_pred_filter_search = 0;
        }
        if speed >= 10 {
            if (*cm).width * (*cm).height > 1920 * 1080 {
                (*sf).part_sf.disable_8x8_part_based_on_qidx = 1;
            }
            (*sf).rt_sf.screen_content_cdef_filter_qindex_thresh = 80;
            (*sf).rt_sf.part_early_exit_zeromv = 1;
            (*sf).rt_sf.nonrd_aggressive_skip = 1;
            (*sf).rt_sf.thresh_active_maps_skip_lf_cdef = 90;
            (*sf).rt_sf.hybrid_intra_pickmode = 0;
            (*sf).rt_sf.dct_only_palette_nonrd = 1;
            (*sf).rt_sf.prune_palette_search_nonrd = 1;
            (*sf).rt_sf.prune_intra_mode_using_best_sad_so_far = 1 != 0;
            (*sf).rt_sf.rc_faster_convergence_static = 1;
            (*sf).rt_sf.rc_compute_spatial_var_sc_kf = 1;
        }
        if speed >= 11 {
            (*sf).rt_sf.skip_lf_screen = 2;
            (*sf).rt_sf.skip_cdef_sb = 2;
            (*sf).rt_sf.prune_palette_search_nonrd = 2;
            (*sf).rt_sf.increase_color_thresh_palette = 0 != 0;
            (*sf).rt_sf.prune_h_pred_using_best_mode_so_far = 1 != 0;
            (*sf).rt_sf.enable_intra_mode_pruning_using_neighbors = 1 != 0;
        }
        if speed >= 12 {
            if (*cpi).rc.high_source_sad != 0
                && (*cpi).rc.frame_source_sad > 40000 as u64
                && (*cpi).rc.prev_avg_source_sad < 1000 as u64
                && (*cpi).oxcf.frm_dim_cfg.width * (*cpi).oxcf.frm_dim_cfg.height >= 1280 * 720
            {
                (*sf).rt_sf.prune_palette_search_nonrd = 3;
                (*sf).rt_sf.skip_newmv_mode_sad_screen = 1;
            }
        }
        (*sf).rt_sf.skip_encoding_non_reference_slide_change =
            if (*cpi).oxcf.rc_cfg.drop_frames_water_mark > 0 {
                1
            } else {
                0
            };
        (*sf).rt_sf.skip_newmv_flat_blocks_screen = 1;
        (*sf).rt_sf.use_idtx_nonrd = 1;
        (*sf).rt_sf.higher_thresh_scene_detection = 0;
        (*sf).rt_sf.use_nonrd_altref_frame = 0;
        (*sf).rt_sf.use_rtc_tf = 0;
        (*sf).rt_sf.use_comp_ref_nonrd = 0;
        (*sf).rt_sf.source_metrics_sb_nonrd = 1;
        if (*cpi).rc.high_source_sad == 1 {
            (*sf).rt_sf.prefer_large_partition_blocks = 0;
            (*sf).part_sf.max_intra_bsize = BLOCK_128X128;
            let mut i_0: i32 = 0;
            while i_0 < BLOCK_SIZES as i32 {
                if i_0 > BLOCK_32X32 as i32 {
                    (*sf).rt_sf.intra_y_mode_bsize_mask_nrd[i_0 as usize] = INTRA_DC as i32;
                } else {
                    (*sf).rt_sf.intra_y_mode_bsize_mask_nrd[i_0 as usize] = INTRA_DC_H_V as i32;
                }
                i_0 += 1;
            }
        }
        if speed >= 11 && (*cpi).rc.high_motion_content_screen_rtc != 0 {
            (*sf).rt_sf.higher_thresh_scene_detection = 1;
            (*sf).rt_sf.force_only_last_ref = 1;
            (*sf).rt_sf.use_nonrd_filter_search = 0;
            (*sf).part_sf.fixed_partition_size = BLOCK_32X32;
            (*sf).rt_sf.use_fast_fixed_part = 1;
            (*sf).rt_sf.increase_source_sad_thresh = 1;
            (*sf).rt_sf.selective_cdf_update = 1;
            (*sf).mv_sf.search_method = FAST_DIAMOND as i32 as SEARCH_METHODS;
        } else if (*cpi).rc.max_block_source_sad > 20000 as u64
            && (*cpi).rc.frame_source_sad > 100 as u64
            && speed >= 6
            && ((*cpi).rc.percent_blocks_with_motion > 1
                || (*cpi).svc.last_layer_dropped[0] as i32 != 0)
        {
            (*sf).mv_sf.search_method = NSTEP as i32 as SEARCH_METHODS;
            (*sf).rt_sf.fullpel_search_step_param = 2;
        }
        if (*cpi).rc.high_source_sad != 0 && (*(*cpi).ppi).rtc_ref.non_reference_frame != 0 {
            (*sf).rt_sf.use_idtx_nonrd = 0;
            (*sf).rt_sf.prefer_large_partition_blocks = 1;
            (*sf).mv_sf.subpel_search_method =
                SUBPEL_TREE_PRUNED_MORE as i32 as SUBPEL_SEARCH_METHOD;
            (*sf).rt_sf.fullpel_search_step_param = 10;
        }
        (*sf).rt_sf.partition_direct_merging = 0;
        (*sf).hl_sf.accurate_bit_estimate = 0;
        if (*sf).rt_sf.use_nonrd_pick_mode != 0 {
            (*sf).rt_sf.estimate_motion_for_var_based_partition = 1;
        } else {
            (*sf).rt_sf.estimate_motion_for_var_based_partition = 0;
        }
    }
    if is_lossless_requested(&(*cpi).oxcf.rc_cfg) != 0 {
        (*sf).rt_sf.use_rtc_tf = 0;
        (*sf).hl_sf.accurate_bit_estimate = 0;
    }
    if (*cpi).oxcf.use_highbitdepth {
        (*sf).rt_sf.estimate_motion_for_var_based_partition = 0;
    }
    if (*cpi).oxcf.superres_cfg.enable_superres {
        (*sf).rt_sf.use_rtc_tf = 0;
        (*sf).rt_sf.nonrd_prune_ref_frame_search = 1;
    }
    if is_psnr_calc_enabled(cpi) != 0
        && ((*cpi).oxcf.frm_dim_cfg.width != (*cm).width
            || (*cpi).oxcf.frm_dim_cfg.height != (*cm).height)
        || (*cpi).svc.number_spatial_layers > 1
    {
        (*sf).rt_sf.use_rtc_tf = 0;
    }
    if (*cpi).active_map.enabled != 0 {
        (*sf).rt_sf.set_zeromv_skip_based_on_source_sad = 0;
    }
    if is_one_pass_rt_lag_params(cpi) != 0 {
        let refresh_frame: *const RefreshFrameInfo = &(*cpi).refresh_frame;
        if (*refresh_frame).alt_ref_frame {
            (*sf).rt_sf.source_metrics_sb_nonrd = 0;
            (*sf).rt_sf.var_part_based_on_qidx = 0;
        }
        (*sf).rt_sf.use_nonrd_altref_frame = 1;
        (*sf).rt_sf.use_rtc_tf = 0;
        (*sf).rt_sf.nonrd_check_partition_merge_mode = 0;
        (*sf).rt_sf.nonrd_check_partition_split = 0;
        if (*cpi).rc.is_src_frame_alt_ref != 0 {
            (*sf).rt_sf.increase_source_sad_thresh = 0;
            (*sf).rt_sf.part_early_exit_zeromv = 0;
        }
        (*sf).rt_sf.gf_refresh_based_on_qp = 0;
    }
}
unsafe extern "C-unwind" fn set_rt_speed_features_framesize_independent(
    cpi: *mut AV1_COMP,
    sf: *mut SPEED_FEATURES,
    speed: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let boosted: i32 = frame_is_boosted(cpi) as i32;
    (*sf).gm_sf.gm_search_type = GM_DISABLE_SEARCH as i32 as GM_SEARCH_TYPE;
    (*sf).hl_sf.recode_loop = ALLOW_RECODE_KFARFGF as i32 as RECODE_LOOP_TYPE;
    (*sf).inter_sf.reuse_inter_intra_mode = 1;
    (*sf).inter_sf.prune_compound_using_single_ref = 0;
    (*sf).inter_sf.prune_comp_search_by_single_result = 2;
    (*sf).inter_sf.prune_comp_type_by_comp_avg = 2;
    (*sf).inter_sf.fast_wedge_sign_estimate = 1;
    (*sf).inter_sf.use_dist_wtd_comp_flag = DIST_WTD_COMP_DISABLED as i32 as DIST_WTD_COMP_FLAG;
    (*sf).inter_sf.mv_cost_upd_level = INTERNAL_COST_UPD_SBROW;
    (*sf).inter_sf.disable_interinter_wedge_var_thresh = 100 as u32;
    (*sf).interp_sf.cb_pred_filter_search = 0;
    (*sf).interp_sf.skip_interp_filter_search = 1;
    (*sf).part_sf.ml_prune_partition = 1;
    (*sf).part_sf.reuse_prev_rd_results_for_part_ab = 1;
    (*sf).part_sf.prune_ext_partition_types_search_level = 2;
    (*sf).part_sf.less_rectangular_check_level = 2;
    (*sf).mv_sf.obmc_full_pixel_search_level = 1;
    (*sf).intra_sf.dv_cost_upd_level = INTERNAL_COST_UPD_OFF;
    (*sf).tx_sf.model_based_prune_tx_search_level = 0;
    (*sf).lpf_sf.dual_sgr_penalty_level = 1;
    (*sf).lpf_sf.disable_wiener_filter = 1 != 0;
    (*sf).lpf_sf.disable_sgr_filter = 1 != 0;
    (*sf).intra_sf.prune_palette_search_level = 2;
    (*sf).intra_sf.prune_luma_palette_size_search_level = 2;
    (*sf).intra_sf.early_term_chroma_palette_size_search = 1;
    (*sf).hl_sf.superres_auto_search_type = SUPERRES_AUTO_SOLO as i32 as SUPERRES_AUTO_SEARCH_TYPE;
    (*sf).hl_sf.frame_parameter_update = 0;
    (*sf).inter_sf.model_based_post_interp_filter_breakout = 1;
    (*sf).inter_sf.prune_mode_search_simple_translation = 0;
    (*sf).inter_sf.prune_ref_frame_for_rect_partitions = (boosted == 0) as i32;
    (*sf).inter_sf.disable_interintra_wedge_var_thresh = u32::MAX;
    (*sf).inter_sf.selective_ref_frame = 4;
    (*sf).inter_sf.alt_ref_search_fp = 2;
    set_txfm_rd_gate_level(
        ((*sf).inter_sf.txfm_rd_gate_level).as_mut_ptr(),
        if boosted != 0 { 0 } else { 4 },
    );
    (*sf).inter_sf.limit_txfm_eval_per_mode = 3;
    (*sf).inter_sf.adaptive_rd_thresh = 4;
    (*sf).inter_sf.inter_mode_rd_model_estimation = 2;
    (*sf).inter_sf.prune_inter_modes_if_skippable = 1;
    (*sf).inter_sf.prune_nearmv_using_neighbors = PRUNE_NEARMV_LEVEL3 as i32 as PRUNE_NEARMV_LEVEL;
    (*sf).inter_sf.reduce_inter_modes = if boosted != 0 { 1 } else { 3 };
    (*sf).inter_sf.skip_newmv_in_drl = 4;
    (*sf).interp_sf.use_fast_interpolation_filter_search = 1;
    (*sf).interp_sf.use_interp_filter = 1;
    (*sf).interp_sf.adaptive_interp_filter_search = 1;
    (*sf).interp_sf.disable_dual_filter = 1;
    (*sf).part_sf.default_max_partition_size = BLOCK_128X128;
    (*sf).part_sf.default_min_partition_size = BLOCK_8X8;
    (*sf).part_sf.use_best_rd_for_pruning = 1;
    (*sf).part_sf.early_term_after_none_split = 1;
    (*sf).part_sf.partition_search_breakout_dist_thr = (1 << 25) as i64;
    (*sf).part_sf.max_intra_bsize = BLOCK_16X16;
    (*sf).part_sf.partition_search_breakout_rate_thr = 500;
    (*sf).part_sf.partition_search_type = VAR_BASED_PARTITION as i32 as PARTITION_SEARCH_TYPE;
    (*sf).part_sf.adjust_var_based_rd_partitioning = 2;
    (*sf).mv_sf.full_pixel_search_level = 1;
    (*sf).mv_sf.exhaustive_searches_thresh = i32::MAX;
    (*sf).mv_sf.auto_mv_step_size = 1;
    (*sf).mv_sf.subpel_iters_per_step = 1;
    (*sf).mv_sf.use_accurate_subpel_search = USE_2_TAPS as i32 as SUBPEL_SEARCH_TYPE;
    (*sf).mv_sf.search_method = FAST_DIAMOND as i32 as SEARCH_METHODS;
    (*sf).mv_sf.subpel_force_stop = EIGHTH_PEL as i32 as SUBPEL_FORCE_STOP;
    (*sf).mv_sf.subpel_search_method = SUBPEL_TREE_PRUNED as i32 as SUBPEL_SEARCH_METHOD;
    let mut i: i32 = 0;
    while i < TX_SIZES as i32 {
        (*sf).intra_sf.intra_y_mode_mask[i as usize] = INTRA_DC as i32;
        (*sf).intra_sf.intra_uv_mode_mask[i as usize] = UV_INTRA_DC_CFL as i32;
        i += 1;
    }
    (*sf).intra_sf.skip_intra_in_interframe = 5;
    (*sf).intra_sf.disable_smooth_intra = 1;
    (*sf).intra_sf.skip_filter_intra_in_inter_frames = 1;
    (*sf).tx_sf.intra_tx_size_search_init_depth_sqr = 1;
    (*sf).tx_sf.tx_type_search.use_reduced_intra_txset = 1;
    (*sf).tx_sf.adaptive_txb_search_level = 2;
    (*sf).tx_sf.intra_tx_size_search_init_depth_rect = 1;
    (*sf).tx_sf.tx_size_search_lgr_block = 1;
    (*sf).tx_sf.tx_type_search.ml_tx_split_thresh = 4000;
    (*sf).tx_sf.tx_type_search.skip_tx_search = 1;
    (*sf).tx_sf.inter_tx_size_search_init_depth_rect = 1;
    (*sf).tx_sf.inter_tx_size_search_init_depth_sqr = 1;
    (*sf).tx_sf.tx_type_search.prune_2d_txfm_mode = TX_TYPE_PRUNE_3 as i32 as TX_TYPE_PRUNE_MODE;
    (*sf).tx_sf.refine_fast_tx_search_results = 0;
    (*sf).tx_sf.tx_type_search.fast_intra_tx_type_search = 2;
    (*sf).tx_sf.tx_type_search.use_skip_flag_prediction = 2;
    (*sf).tx_sf.tx_type_search.winner_mode_tx_type_pruning = 4;
    (*sf).tx_sf.use_chroma_trellis_rd_mult = 1;
    (*sf).rd_sf.optimize_coefficients = NO_TRELLIS_OPT as i32 as TRELLIS_OPT_TYPE;
    (*sf).rd_sf.simple_model_rd_from_var = 1;
    (*sf).rd_sf.tx_domain_dist_level = 2;
    (*sf).rd_sf.tx_domain_dist_thres_level = 2;
    (*sf).lpf_sf.cdef_pick_method = CDEF_FAST_SEARCH_LVL4;
    (*sf).lpf_sf.lpf_pick = LPF_PICK_FROM_Q as i32 as LPF_PICK_METHOD;
    (*sf).winner_mode_sf.dc_blk_pred_level = if frame_is_intra_only(cm) != 0 { 0 } else { 3 };
    (*sf).winner_mode_sf.enable_winner_mode_for_tx_size_srch = 1;
    (*sf).winner_mode_sf.tx_size_search_level = 1;
    (*sf).winner_mode_sf.winner_mode_ifs = 1;
    (*sf).rt_sf.check_intra_pred_nonrd = 1;
    (*sf).rt_sf.estimate_motion_for_var_based_partition = 2;
    (*sf).rt_sf.hybrid_intra_pickmode = 1;
    (*sf).rt_sf.use_comp_ref_nonrd = 0;
    (*sf).rt_sf.ref_frame_comp_nonrd[0] = 0;
    (*sf).rt_sf.ref_frame_comp_nonrd[1] = 0;
    (*sf).rt_sf.ref_frame_comp_nonrd[2] = 0;
    (*sf).rt_sf.use_nonrd_filter_search = 1;
    (*sf).rt_sf.mode_search_skip_flags |= FLAG_SKIP_INTRA_DIRMISMATCH as i32 as u32;
    (*sf).rt_sf.num_inter_modes_for_tx_search = 5;
    (*sf).rt_sf.prune_inter_modes_using_temp_var = 1;
    (*sf).rt_sf.use_real_time_ref_set = if is_one_pass_rt_lag_params(cpi) != 0 {
        0
    } else {
        1
    };
    (*sf).rt_sf.use_simple_rd_model = 1;
    (*sf).rt_sf.prune_inter_modes_with_golden_ref = if boosted != 0 { 0 } else { 1 };
    (*sf).rt_sf.short_circuit_low_temp_var = 1;
    (*sf).rt_sf.check_scene_detection = 1;
    if (*cpi).rc.rtc_external_ratectrl != 0 {
        (*sf).rt_sf.check_scene_detection = 0;
    }
    if (*cm).current_frame.frame_type as i32 != KEY_FRAME as i32
        && (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CBR as i32 as u32
    {
        (*sf).rt_sf.overshoot_detection_cbr = FAST_DETECTION_MAXQ as i32 as OVERSHOOT_DETECTION_CBR;
    }
    if (*cpi).oxcf.kf_cfg.key_freq_max != 0 && (*cm).width * (*cm).height > 640 * 480 {
        (*sf).rt_sf.use_temporal_noise_estimate = 1;
    }
    (*sf).rt_sf.skip_tx_no_split_var_based_partition = 1;
    (*sf).rt_sf.skip_newmv_mode_based_on_sse = 1;
    (*sf).rt_sf.mode_search_skip_flags =
        (if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32 {
            0
        } else {
            FLAG_SKIP_INTRA_DIRMISMATCH as i32
                | FLAG_SKIP_INTRA_BESTINTER as i32
                | FLAG_SKIP_COMP_BESTINTRA as i32
                | FLAG_SKIP_INTRA_LOWVAR as i32
                | FLAG_EARLY_TERMINATE as i32
        }) as u32;
    (*sf).rt_sf.var_part_split_threshold_shift = 5;
    if frame_is_intra_only(&raw mut (*cpi).common) == 0 {
        (*sf).rt_sf.var_part_based_on_qidx = 1;
    }
    (*sf).rt_sf.use_fast_fixed_part = 0;
    (*sf).rt_sf.increase_source_sad_thresh = 0;
    if is_one_pass_rt_lag_params(cpi) != 0 && speed <= 6 {
        (*sf).hl_sf.frame_parameter_update = 1;
        (*sf).inter_sf.use_dist_wtd_comp_flag = 0 as DIST_WTD_COMP_FLAG;
        (*sf).inter_sf.disable_masked_comp = 1;
        (*sf).inter_sf.disable_onesided_comp = 1;
    }
    if speed >= 6 {
        (*sf).mv_sf.use_fullpel_costlist = 1;
        (*sf).rd_sf.tx_domain_dist_thres_level = 3;
        (*sf).tx_sf.tx_type_search.fast_inter_tx_type_prob_thresh = 0;
        (*sf).inter_sf.limit_inter_mode_cands = 4;
        (*sf).inter_sf.prune_warped_prob_thresh = 8;
        (*sf).inter_sf.extra_prune_warped = 1;
        (*sf).rt_sf.gf_refresh_based_on_qp = 1;
        (*sf).rt_sf.prune_inter_modes_wrt_gf_arf_based_on_sad = 1;
        (*sf).rt_sf.var_part_split_threshold_shift = 7;
        if frame_is_intra_only(&raw mut (*cpi).common) == 0 {
            (*sf).rt_sf.var_part_based_on_qidx = 2;
        }
        (*sf).winner_mode_sf.prune_winner_mode_eval_level = if boosted != 0 { 0 } else { 3 };
    }
    if speed >= 7 {
        (*sf).rt_sf.sse_early_term_inter_search = EARLY_TERM_IDX_1;
        (*sf).rt_sf.use_comp_ref_nonrd = 1;
        (*sf).rt_sf.ref_frame_comp_nonrd[2] = 1;
        (*sf).tx_sf.intra_tx_size_search_init_depth_sqr = 2;
        (*sf).part_sf.partition_search_type = VAR_BASED_PARTITION as i32 as PARTITION_SEARCH_TYPE;
        (*sf).part_sf.max_intra_bsize = BLOCK_32X32;
        (*sf).mv_sf.search_method = FAST_DIAMOND as i32 as SEARCH_METHODS;
        (*sf).mv_sf.subpel_force_stop = QUARTER_PEL as i32 as SUBPEL_FORCE_STOP;
        (*sf).inter_sf.inter_mode_rd_model_estimation = 2;
        (*sf).inter_sf.skip_newmv_in_drl = 0;
        (*sf).interp_sf.skip_interp_filter_search = 0;
        let mut i_0: i32 = 0;
        while i_0 < TX_SIZES as i32 {
            (*sf).intra_sf.intra_y_mode_mask[i_0 as usize] = INTRA_ALL as i32;
            i_0 += 1;
        }
        (*sf).lpf_sf.lpf_pick = LPF_PICK_FROM_Q as i32 as LPF_PICK_METHOD;
        (*sf).lpf_sf.cdef_pick_method = CDEF_FAST_SEARCH_LVL5;
        (*sf).rt_sf.mode_search_skip_flags |= FLAG_SKIP_INTRA_DIRMISMATCH as i32 as u32;
        (*sf).rt_sf.nonrd_prune_ref_frame_search = 1;
        (*sf).rt_sf.prune_inter_modes_using_temp_var = 0;
        (*sf).rt_sf.prune_inter_modes_wrt_gf_arf_based_on_sad = 0;
        (*sf).rt_sf.prune_intra_mode_based_on_mv_range = BLOCK_4X4;
        (*sf).rt_sf.reuse_inter_pred_nonrd =
            ((*cpi).oxcf.motion_mode_cfg.enable_warped_motion as i32 == 0) as i32;
        (*sf).rt_sf.short_circuit_low_temp_var = 0;
        (*sf).rt_sf.use_nonrd_altref_frame = if (*cpi).svc.number_spatial_layers > 1 {
            0
        } else {
            1
        };
        (*sf).rt_sf.use_nonrd_pick_mode = 1;
        (*sf).rt_sf.discount_color_cost = 1;
        (*sf).rt_sf.nonrd_check_partition_merge_mode = 3;
        (*sf).rt_sf.skip_intra_pred = 1;
        (*sf).rt_sf.source_metrics_sb_nonrd = 1;
        let mut i_1: i32 = 0;
        while i_1 < BLOCK_SIZES as i32 {
            if i_1 >= BLOCK_32X32 as i32 {
                (*sf).rt_sf.intra_y_mode_bsize_mask_nrd[i_1 as usize] = INTRA_DC as i32;
            } else {
                (*sf).rt_sf.intra_y_mode_bsize_mask_nrd[i_1 as usize] = INTRA_DC_H_V as i32;
            }
            i_1 += 1;
        }
        (*sf).winner_mode_sf.dc_blk_pred_level = 0;
        (*sf).rt_sf.var_part_based_on_qidx = 3;
        (*sf).rt_sf.prune_compoundmode_with_singlecompound_var = 1 != 0;
        (*sf).rt_sf.prune_compoundmode_with_singlemode_var = 1 != 0;
        (*sf).rt_sf.skip_compound_based_on_var = 1 != 0;
        (*sf).rt_sf.use_adaptive_subpel_search = 1 != 0;
    }
    if speed >= 8 {
        (*sf).rt_sf.sse_early_term_inter_search = EARLY_TERM_IDX_2;
        (*sf).intra_sf.intra_pruning_with_hog = 1;
        (*sf).rt_sf.short_circuit_low_temp_var = 1;
        (*sf).rt_sf.use_nonrd_altref_frame = 0;
        (*sf).rt_sf.nonrd_prune_ref_frame_search = 2;
        (*sf).rt_sf.nonrd_check_partition_merge_mode = 0;
        (*sf).rt_sf.var_part_split_threshold_shift = 8;
        (*sf).rt_sf.var_part_based_on_qidx = 4;
        (*sf).rt_sf.partition_direct_merging = 1;
        (*sf).rt_sf.prune_compoundmode_with_singlemode_var = 0 != 0;
        (*sf).mv_sf.use_bsize_dependent_search_method = 4;
        (*sf).rt_sf.prune_hv_pred_modes_using_src_sad = 1 != 0;
    }
    if speed >= 9 {
        (*sf).rt_sf.sse_early_term_inter_search = EARLY_TERM_IDX_3;
        (*sf).rt_sf.estimate_motion_for_var_based_partition = 3;
        (*sf).rt_sf.prefer_large_partition_blocks = 3;
        (*sf).rt_sf.skip_intra_pred = 2;
        (*sf).rt_sf.var_part_split_threshold_shift = 9;
        let mut i_2: i32 = 0;
        while i_2 < BLOCK_SIZES as i32 {
            (*sf).rt_sf.intra_y_mode_bsize_mask_nrd[i_2 as usize] = INTRA_DC as i32;
            i_2 += 1;
        }
        (*sf).rt_sf.var_part_based_on_qidx = 0;
        (*sf).rt_sf.frame_level_mode_cost_update = 1 != 0;
        (*sf).rt_sf.check_only_zero_zeromv_on_large_blocks = 1 != 0;
        (*sf).rt_sf.reduce_mv_pel_precision_highmotion = 0;
        (*sf).rt_sf.use_adaptive_subpel_search = 1 != 0;
        (*sf).mv_sf.use_bsize_dependent_search_method = 0;
    }
    if speed >= 10 {
        (*sf).rt_sf.sse_early_term_inter_search = EARLY_TERM_IDX_4;
        (*sf).rt_sf.nonrd_prune_ref_frame_search = 3;
        (*sf).rt_sf.var_part_split_threshold_shift = 10;
        (*sf).mv_sf.subpel_search_method = SUBPEL_TREE_PRUNED_MORE as i32 as SUBPEL_SEARCH_METHOD;
    }
    if speed >= 11
        && frame_is_intra_only(cm) == 0
        && (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32
    {
        (*sf).winner_mode_sf.dc_blk_pred_level = 3;
    }
    if (*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_IQ as i32 as u32
        || (*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_SSIMULACRA2 as i32 as u32
    {
        (*sf).intra_sf.skip_intra_in_interframe = 0;
    }
}
#[inline]
unsafe extern "C-unwind" fn init_hl_sf(hl_sf: *mut HIGH_LEVEL_SPEED_FEATURES) {
    (*hl_sf).frame_parameter_update = 1;
    (*hl_sf).recode_loop = ALLOW_RECODE as i32 as RECODE_LOOP_TYPE;
    (*hl_sf).recode_tolerance = 25;
    (*hl_sf).high_precision_mv_usage = CURRENT_Q as i32 as MV_PREC_LOGIC;
    (*hl_sf).superres_auto_search_type = SUPERRES_AUTO_ALL as i32 as SUPERRES_AUTO_SEARCH_TYPE;
    (*hl_sf).disable_extra_sc_testing = 0;
    (*hl_sf).second_alt_ref_filtering = 1;
    (*hl_sf).adjust_num_frames_for_arf_filtering = 0;
    (*hl_sf).accurate_bit_estimate = 0;
    (*hl_sf).weight_calc_level_in_tf = 0;
    (*hl_sf).allow_sub_blk_me_in_tf = 0;
    (*hl_sf).ref_frame_mvs_lvl = 0;
    (*hl_sf).screen_detection_mode2_fast_detection = 0;
    (*hl_sf).weighted_chroma_distortion = 0;
}
#[inline]
unsafe extern "C-unwind" fn init_fp_sf(fp_sf: *mut FIRST_PASS_SPEED_FEATURES) {
    (*fp_sf).reduce_mv_step_param = 3;
    (*fp_sf).skip_motion_search_threshold = 0;
    (*fp_sf).disable_recon = 0;
    (*fp_sf).skip_zeromv_motion_search = 0;
}
#[inline]
unsafe extern "C-unwind" fn init_tpl_sf(tpl_sf: *mut TPL_SPEED_FEATURES) {
    (*tpl_sf).gop_length_decision_method = 1;
    (*tpl_sf).prune_intra_modes = 0;
    (*tpl_sf).prune_starting_mv = 0;
    (*tpl_sf).reduce_first_step_size = 0;
    (*tpl_sf).skip_alike_starting_mv = 0;
    (*tpl_sf).subpel_force_stop = EIGHTH_PEL as i32 as SUBPEL_FORCE_STOP;
    (*tpl_sf).search_method = NSTEP as i32 as SEARCH_METHODS;
    (*tpl_sf).prune_ref_frames_in_tpl = 0;
    (*tpl_sf).allow_compound_pred = 1;
    (*tpl_sf).use_y_only_rate_distortion = 0;
    (*tpl_sf).use_sad_for_mode_decision = 0;
    (*tpl_sf).reduce_num_frames = 0;
}
#[inline]
unsafe extern "C-unwind" fn init_gm_sf(gm_sf: *mut GLOBAL_MOTION_SPEED_FEATURES) {
    (*gm_sf).gm_search_type = GM_FULL_SEARCH as i32 as GM_SEARCH_TYPE;
    (*gm_sf).prune_ref_frame_for_gm_search = 0;
    (*gm_sf).prune_zero_mv_with_sse = 0;
    (*gm_sf).disable_gm_search_based_on_stats = 0;
    (*gm_sf).downsample_level = 0;
    (*gm_sf).num_refinement_steps = GM_MAX_REFINEMENT_STEPS;
    (*gm_sf).gm_erroradv_tr_level = 0;
}
#[inline]
unsafe extern "C-unwind" fn init_part_sf(part_sf: *mut PARTITION_SPEED_FEATURES) {
    (*part_sf).partition_search_type = SEARCH_PARTITION as i32 as PARTITION_SEARCH_TYPE;
    (*part_sf).less_rectangular_check_level = 0;
    (*part_sf).use_square_partition_only_threshold = BLOCK_128X128;
    (*part_sf).auto_max_partition_based_on_simple_motion = NOT_IN_USE as i32 as MAX_PART_PRED_MODE;
    (*part_sf).default_max_partition_size = BLOCK_LARGEST;
    (*part_sf).default_min_partition_size = BLOCK_4X4;
    (*part_sf).adjust_var_based_rd_partitioning = 0;
    (*part_sf).max_intra_bsize = BLOCK_LARGEST;
    (*part_sf).fixed_partition_size = BLOCK_16X16;
    (*part_sf).partition_search_breakout_dist_thr = 0 as i64;
    (*part_sf).partition_search_breakout_rate_thr = 0;
    (*part_sf).prune_ext_partition_types_search_level = 0;
    (*part_sf).prune_part4_search = 0;
    (*part_sf).ml_prune_partition = 0;
    (*part_sf).ml_early_term_after_part_split_level = 0;
    let mut i: i32 = 0;
    while i < PARTITION_BLOCK_SIZES {
        (*part_sf).ml_partition_search_breakout_thresh[i as usize] = -1 as f32;
        i += 1;
    }
    (*part_sf).ml_partition_search_breakout_model_index = 0;
    (*part_sf).ml_4_partition_search_level_index = 0;
    (*part_sf).simple_motion_search_prune_agg = SIMPLE_AGG_LVL0 as i32;
    (*part_sf).simple_motion_search_split = 0;
    (*part_sf).simple_motion_search_prune_rect = 0;
    (*part_sf).simple_motion_search_early_term_none = 0;
    (*part_sf).simple_motion_search_reduce_search_steps = 0;
    (*part_sf).intra_cnn_based_part_prune_level = 0;
    (*part_sf).ext_partition_eval_thresh = BLOCK_8X8;
    (*part_sf).rect_partition_eval_thresh = BLOCK_128X128 as i32;
    (*part_sf).ext_part_eval_based_on_cur_best = 0;
    (*part_sf).prune_ext_part_using_split_info = 0;
    (*part_sf).prune_rectangular_split_based_on_qidx = 0;
    (*part_sf).prune_rect_part_using_4x4_var_deviation = 0 != 0;
    (*part_sf).prune_rect_part_using_none_pred_mode = 0 != 0;
    (*part_sf).early_term_after_none_split = 0;
    (*part_sf).ml_predict_breakout_level = 0;
    (*part_sf).prune_sub_8x8_partition_level = 0;
    (*part_sf).simple_motion_search_rect_split = 0;
    (*part_sf).reuse_prev_rd_results_for_part_ab = 0;
    (*part_sf).reuse_best_prediction_for_part_ab = 0;
    (*part_sf).use_best_rd_for_pruning = 0;
    (*part_sf).skip_non_sq_part_based_on_none = 0;
    (*part_sf).disable_8x8_part_based_on_qidx = 0;
    (*part_sf).split_partition_penalty_level = 0;
    (*part_sf).prune_h_or_v_4part_using_sms_info = 0 != 0;
}
#[inline]
unsafe extern "C-unwind" fn init_mv_sf(mv_sf: *mut MV_SPEED_FEATURES) {
    (*mv_sf).full_pixel_search_level = 0;
    (*mv_sf).auto_mv_step_size = 0;
    (*mv_sf).exhaustive_searches_thresh = 0;
    (*mv_sf).obmc_full_pixel_search_level = 0;
    (*mv_sf).prune_mesh_search = PRUNE_MESH_SEARCH_DISABLED;
    (*mv_sf).reduce_search_range = 0;
    (*mv_sf).search_method = NSTEP as i32 as SEARCH_METHODS;
    (*mv_sf).simple_motion_subpel_force_stop = EIGHTH_PEL as i32 as SUBPEL_FORCE_STOP;
    (*mv_sf).subpel_force_stop = EIGHTH_PEL as i32 as SUBPEL_FORCE_STOP;
    (*mv_sf).subpel_iters_per_step = 2;
    (*mv_sf).subpel_search_method = SUBPEL_TREE as i32 as SUBPEL_SEARCH_METHOD;
    (*mv_sf).use_accurate_subpel_search = USE_8_TAPS as i32 as SUBPEL_SEARCH_TYPE;
    (*mv_sf).use_bsize_dependent_search_method = 0;
    (*mv_sf).use_fullpel_costlist = 0;
    (*mv_sf).use_downsampled_sad = 0;
    (*mv_sf).disable_extensive_joint_motion_search = 0;
    (*mv_sf).disable_second_mv = 0;
    (*mv_sf).skip_fullpel_search_using_startmv_refmv = 0;
    (*mv_sf).warp_search_method = WARP_SEARCH_SQUARE as i32 as WARP_SEARCH_METHOD;
    (*mv_sf).warp_search_iters = 8;
    (*mv_sf).use_intrabc = 1;
    (*mv_sf).prune_intrabc_candidate_block_hash_search = 0;
    (*mv_sf).intrabc_search_level = 0;
    (*mv_sf).hash_max_8x8_intrabc_blocks = 0;
}
#[inline]
unsafe extern "C-unwind" fn init_inter_sf(inter_sf: *mut INTER_MODE_SPEED_FEATURES) {
    (*inter_sf).adaptive_rd_thresh = 0;
    (*inter_sf).model_based_post_interp_filter_breakout = 0;
    (*inter_sf).reduce_inter_modes = 0;
    (*inter_sf).alt_ref_search_fp = 0;
    (*inter_sf).prune_single_ref = 0;
    (*inter_sf).prune_comp_ref_frames = 0;
    (*inter_sf).selective_ref_frame = 0;
    (*inter_sf).prune_ref_frame_for_rect_partitions = 0;
    (*inter_sf).fast_wedge_sign_estimate = 0;
    (*inter_sf).use_dist_wtd_comp_flag = DIST_WTD_COMP_ENABLED as i32 as DIST_WTD_COMP_FLAG;
    (*inter_sf).reuse_inter_intra_mode = 0;
    (*inter_sf).mv_cost_upd_level = INTERNAL_COST_UPD_SB;
    (*inter_sf).coeff_cost_upd_level = INTERNAL_COST_UPD_SB;
    (*inter_sf).mode_cost_upd_level = INTERNAL_COST_UPD_SB;
    (*inter_sf).prune_inter_modes_based_on_tpl = 0;
    (*inter_sf).prune_nearmv_using_neighbors = PRUNE_NEARMV_OFF as i32 as PRUNE_NEARMV_LEVEL;
    (*inter_sf).prune_comp_search_by_single_result = 0;
    (*inter_sf).skip_repeated_ref_mv = 0;
    (*inter_sf).skip_newmv_in_drl = 0;
    (*inter_sf).inter_mode_rd_model_estimation = 0;
    (*inter_sf).prune_compound_using_single_ref = 0;
    (*inter_sf).prune_ext_comp_using_neighbors = 0;
    (*inter_sf).skip_ext_comp_nearmv_mode = 0;
    (*inter_sf).prune_comp_using_best_single_mode_ref = 0;
    (*inter_sf).prune_nearest_near_mv_using_refmv_weight = 0;
    (*inter_sf).disable_onesided_comp = 0;
    (*inter_sf).prune_mode_search_simple_translation = 0;
    (*inter_sf).prune_comp_type_by_comp_avg = 0;
    (*inter_sf).disable_interinter_wedge_newmv_search = 0;
    (*inter_sf).fast_interintra_wedge_search = 0;
    (*inter_sf).prune_comp_type_by_model_rd = 0;
    (*inter_sf).perform_best_rd_based_gating_for_chroma = 0;
    (*inter_sf).prune_obmc_prob_thresh = 0;
    (*inter_sf).disable_interinter_wedge_var_thresh = 0 as u32;
    (*inter_sf).disable_interintra_wedge_var_thresh = 0 as u32;
    (*inter_sf).prune_ref_mv_idx_search = 0;
    (*inter_sf).prune_warped_prob_thresh = 0;
    (*inter_sf).reuse_compound_type_decision = 0;
    (*inter_sf).prune_inter_modes_if_skippable = 0;
    (*inter_sf).disable_masked_comp = 0;
    (*inter_sf).enable_fast_compound_mode_search = 0;
    (*inter_sf).reuse_mask_search_results = 0;
    (*inter_sf).enable_fast_wedge_mask_search = 0;
    (*inter_sf).inter_mode_txfm_breakout = 0;
    (*inter_sf).limit_inter_mode_cands = 0;
    (*inter_sf).limit_txfm_eval_per_mode = 0;
    (*inter_sf).skip_arf_compound = 0;
    (*inter_sf).bias_warp_mode_rd_scale_pct = 0.0f32;
    (*inter_sf).bias_obmc_mode_rd_scale_pct = 0.0f32;
    (*inter_sf).bias_gm_mode_rd_scale_pct = 0.0f32;
    (*inter_sf).skip_cmp_using_top_cmp_avg_est_rd_lvl = 0;
    (*inter_sf).skip_interinter_wedge_search_based_on_mse = 0;
    (*inter_sf).enable_comp_wedge_search_using_model_rd = 0;
    set_txfm_rd_gate_level(((*inter_sf).txfm_rd_gate_level).as_mut_ptr(), 0);
}
#[inline]
unsafe extern "C-unwind" fn init_interp_sf(interp_sf: *mut INTERP_FILTER_SPEED_FEATURES) {
    (*interp_sf).adaptive_interp_filter_search = 0;
    (*interp_sf).cb_pred_filter_search = 0;
    (*interp_sf).disable_dual_filter = 0;
    (*interp_sf).skip_sharp_interp_filter_search = 0;
    (*interp_sf).use_fast_interpolation_filter_search = 0;
    (*interp_sf).use_interp_filter = 0;
    (*interp_sf).skip_interp_filter_search = 0;
    (*interp_sf).use_more_sharp_interp = 0;
    (*interp_sf).skip_model_rd_uv = 0;
}
#[inline]
unsafe extern "C-unwind" fn init_intra_sf(intra_sf: *mut INTRA_MODE_SPEED_FEATURES) {
    (*intra_sf).dv_cost_upd_level = INTERNAL_COST_UPD_SB;
    (*intra_sf).skip_intra_in_interframe = 1;
    (*intra_sf).intra_pruning_with_hog = 0;
    (*intra_sf).chroma_intra_pruning_with_hog = 0;
    (*intra_sf).prune_palette_search_level = 0;
    (*intra_sf).prune_luma_palette_size_search_level = 0;
    let mut i: i32 = 0;
    while i < TX_SIZES as i32 {
        (*intra_sf).intra_y_mode_mask[i as usize] = INTRA_ALL as i32;
        (*intra_sf).intra_uv_mode_mask[i as usize] = UV_INTRA_ALL as i32;
        i += 1;
    }
    (*intra_sf).disable_smooth_intra = 0;
    (*intra_sf).prune_smooth_intra_mode_for_chroma = 0 != 0;
    (*intra_sf).prune_filter_intra_level = 0;
    (*intra_sf).prune_chroma_modes_using_luma_winner = 0;
    (*intra_sf).cfl_search_range = 3;
    (*intra_sf).top_intra_model_count_allowed = TOP_INTRA_MODEL_COUNT;
    (*intra_sf).adapt_top_model_rd_count_using_neighbors = 0;
    (*intra_sf).early_term_chroma_palette_size_search = 0;
    (*intra_sf).skip_filter_intra_in_inter_frames = 0;
    (*intra_sf).prune_luma_odd_delta_angles_in_intra = 0;
}
#[inline]
unsafe extern "C-unwind" fn init_tx_sf(tx_sf: *mut TX_SPEED_FEATURES) {
    (*tx_sf).inter_tx_size_search_init_depth_sqr = 0;
    (*tx_sf).inter_tx_size_search_init_depth_rect = 0;
    (*tx_sf).intra_tx_size_search_init_depth_rect = 0;
    (*tx_sf).intra_tx_size_search_init_depth_sqr = 0;
    (*tx_sf).tx_size_search_lgr_block = 0;
    (*tx_sf).model_based_prune_tx_search_level = 0;
    (*tx_sf).tx_type_search.prune_2d_txfm_mode = TX_TYPE_PRUNE_1 as i32 as TX_TYPE_PRUNE_MODE;
    (*tx_sf).tx_type_search.ml_tx_split_thresh = 8500;
    (*tx_sf).tx_type_search.use_skip_flag_prediction = 1;
    (*tx_sf).tx_type_search.use_reduced_intra_txset = 0;
    (*tx_sf).tx_type_search.fast_intra_tx_type_search = 0;
    (*tx_sf).tx_type_search.fast_inter_tx_type_prob_thresh = i32::MAX;
    (*tx_sf).tx_type_search.skip_tx_search = 0;
    (*tx_sf).tx_type_search.prune_tx_type_using_stats = 0;
    (*tx_sf).tx_type_search.prune_tx_type_est_rd = 0;
    (*tx_sf).tx_type_search.winner_mode_tx_type_pruning = 0;
    (*tx_sf).txb_split_cap = 1;
    (*tx_sf).adaptive_txb_search_level = 0;
    (*tx_sf).refine_fast_tx_search_results = 1;
    (*tx_sf).prune_tx_size_level = 0;
    (*tx_sf).prune_intra_tx_depths_using_nn = 0 != 0;
    (*tx_sf).use_rd_based_breakout_for_intra_tx_search = 0 != 0;
    (*tx_sf).prune_inter_tx_split_rd_eval_lvl = 0;
    (*tx_sf).use_chroma_trellis_rd_mult = 0;
}
#[inline]
unsafe extern "C-unwind" fn init_rd_sf(
    rd_sf: *mut RD_CALC_SPEED_FEATURES,
    oxcf: *const AV1EncoderConfig,
) {
    let disable_trellis_quant: i32 = (*oxcf).algo_cfg.disable_trellis_quant;
    if disable_trellis_quant == 3 {
        (*rd_sf).optimize_coefficients = (if is_lossless_requested(&(*oxcf).rc_cfg) == 0 {
            NO_ESTIMATE_YRD_TRELLIS_OPT as i32
        } else {
            NO_TRELLIS_OPT as i32
        }) as TRELLIS_OPT_TYPE;
    } else if disable_trellis_quant == 2 {
        (*rd_sf).optimize_coefficients = (if is_lossless_requested(&(*oxcf).rc_cfg) == 0 {
            FINAL_PASS_TRELLIS_OPT as i32
        } else {
            NO_TRELLIS_OPT as i32
        }) as TRELLIS_OPT_TYPE;
    } else if disable_trellis_quant == 0 {
        if is_lossless_requested(&(*oxcf).rc_cfg) != 0 {
            (*rd_sf).optimize_coefficients = NO_TRELLIS_OPT as i32 as TRELLIS_OPT_TYPE;
        } else {
            (*rd_sf).optimize_coefficients = FULL_TRELLIS_OPT as i32 as TRELLIS_OPT_TYPE;
        }
    } else if disable_trellis_quant == 1 {
        (*rd_sf).optimize_coefficients = NO_TRELLIS_OPT as i32 as TRELLIS_OPT_TYPE;
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"Invalid disable_trellis_quant value\"\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/speed_features.c\0" as *const u8
                    as *const core::ffi::c_char,
                2513 as u32,
                (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"init_rd_sf\0"))
                    .as_ptr(),
            );
        } else {
        };
    }
    (*rd_sf).use_mb_rd_hash = 0;
    (*rd_sf).simple_model_rd_from_var = 0;
    (*rd_sf).tx_domain_dist_level = 0;
    (*rd_sf).tx_domain_dist_thres_level = 0;
    (*rd_sf).perform_coeff_opt = 0;
}
#[inline]
unsafe extern "C-unwind" fn init_winner_mode_sf(winner_mode_sf: *mut WINNER_MODE_SPEED_FEATURES) {
    (*winner_mode_sf).motion_mode_for_winner_cand = 0;
    (*winner_mode_sf).tx_size_search_level = 0;
    (*winner_mode_sf).enable_winner_mode_for_coeff_opt = 0;
    (*winner_mode_sf).enable_winner_mode_for_tx_size_srch = 0;
    (*winner_mode_sf).enable_winner_mode_for_use_tx_domain_dist = 0;
    (*winner_mode_sf).multi_winner_mode_type = 0 as MULTI_WINNER_MODE_TYPE;
    (*winner_mode_sf).dc_blk_pred_level = 0;
    (*winner_mode_sf).winner_mode_ifs = 0;
    (*winner_mode_sf).prune_winner_mode_eval_level = 0;
}
#[inline]
unsafe extern "C-unwind" fn init_lpf_sf(lpf_sf: *mut LOOP_FILTER_SPEED_FEATURES) {
    (*lpf_sf).disable_loop_restoration_chroma = 0;
    (*lpf_sf).disable_loop_restoration_luma = 0;
    (*lpf_sf).min_lr_unit_size = RESTORATION_PROC_UNIT_SIZE;
    (*lpf_sf).max_lr_unit_size = RESTORATION_UNITSIZE_MAX;
    (*lpf_sf).prune_wiener_based_on_src_var = 0;
    (*lpf_sf).prune_sgr_based_on_wiener = 0;
    (*lpf_sf).enable_sgr_ep_pruning = 0;
    (*lpf_sf).reduce_wiener_window_size = 0;
    (*lpf_sf).adaptive_luma_loop_filter_skip = 0;
    (*lpf_sf).skip_loop_filter_using_filt_error = 0;
    (*lpf_sf).lpf_pick = LPF_PICK_FROM_FULL_IMAGE as i32 as LPF_PICK_METHOD;
    (*lpf_sf).use_coarse_filter_level_search = 0;
    (*lpf_sf).cdef_pick_method = CDEF_FULL_SEARCH;
    (*lpf_sf).zero_low_cdef_strengths = 0 != 0;
    (*lpf_sf).dual_sgr_penalty_level = 0;
    (*lpf_sf).disable_wiener_filter = 0 != 0;
    (*lpf_sf).disable_sgr_filter = 0 != 0;
    (*lpf_sf).disable_wiener_coeff_refine_search = 0 != 0;
    (*lpf_sf).use_downsampled_wiener_stats = 0;
    (*lpf_sf).switchable_lr_with_bias_level = 0;
    (*lpf_sf).adaptive_cdef_mode = 0;
}
#[inline]
unsafe extern "C-unwind" fn init_rt_sf(rt_sf: *mut REAL_TIME_SPEED_FEATURES) {
    (*rt_sf).check_intra_pred_nonrd = 0;
    (*rt_sf).skip_intra_pred = 0;
    (*rt_sf).estimate_motion_for_var_based_partition = 0;
    (*rt_sf).nonrd_check_partition_merge_mode = 0;
    (*rt_sf).nonrd_check_partition_split = 0;
    (*rt_sf).mode_search_skip_flags = 0 as u32;
    (*rt_sf).nonrd_prune_ref_frame_search = 0;
    (*rt_sf).use_nonrd_pick_mode = 0;
    (*rt_sf).discount_color_cost = 0;
    (*rt_sf).use_nonrd_altref_frame = 0;
    (*rt_sf).use_comp_ref_nonrd = 0;
    (*rt_sf).use_real_time_ref_set = 0;
    (*rt_sf).short_circuit_low_temp_var = 0;
    (*rt_sf).reuse_inter_pred_nonrd = 0;
    (*rt_sf).num_inter_modes_for_tx_search = i32::MAX;
    (*rt_sf).use_nonrd_filter_search = 0;
    (*rt_sf).use_simple_rd_model = 0;
    (*rt_sf).hybrid_intra_pickmode = 0;
    (*rt_sf).prune_palette_search_nonrd = 0;
    (*rt_sf).source_metrics_sb_nonrd = 0;
    (*rt_sf).overshoot_detection_cbr = NO_DETECTION as i32 as OVERSHOOT_DETECTION_CBR;
    (*rt_sf).check_scene_detection = 0;
    (*rt_sf).rc_adjust_keyframe = 0;
    (*rt_sf).rc_compute_spatial_var_sc_kf = 0;
    (*rt_sf).prefer_large_partition_blocks = 0;
    (*rt_sf).use_temporal_noise_estimate = 0;
    (*rt_sf).fullpel_search_step_param = 0;
    let mut i: i32 = 0;
    while i < BLOCK_SIZES as i32 {
        (*rt_sf).intra_y_mode_bsize_mask_nrd[i as usize] = INTRA_ALL as i32;
        i += 1;
    }
    (*rt_sf).prune_hv_pred_modes_using_src_sad = 0 != 0;
    (*rt_sf).nonrd_aggressive_skip = 0;
    (*rt_sf).skip_cdef_sb = 0;
    (*rt_sf).force_large_partition_blocks_intra = 0;
    (*rt_sf).skip_tx_no_split_var_based_partition = 0;
    (*rt_sf).skip_newmv_mode_based_on_sse = 0;
    (*rt_sf).gf_length_lvl = 0;
    (*rt_sf).prune_inter_modes_with_golden_ref = 0;
    (*rt_sf).prune_inter_modes_wrt_gf_arf_based_on_sad = 0;
    (*rt_sf).prune_inter_modes_using_temp_var = 0;
    (*rt_sf).reduce_mv_pel_precision_highmotion = 0;
    (*rt_sf).reduce_mv_pel_precision_lowcomplex = 0;
    (*rt_sf).prune_intra_mode_based_on_mv_range = BLOCK_4X4;
    (*rt_sf).var_part_split_threshold_shift = 7;
    (*rt_sf).gf_refresh_based_on_qp = 0;
    (*rt_sf).use_rtc_tf = 0;
    (*rt_sf).use_idtx_nonrd = 0;
    (*rt_sf).prune_idtx_nonrd = 0;
    (*rt_sf).dct_only_palette_nonrd = 0;
    (*rt_sf).part_early_exit_zeromv = 0;
    (*rt_sf).sse_early_term_inter_search = EARLY_TERM_DISABLED;
    (*rt_sf).skip_lf_screen = 0;
    (*rt_sf).thresh_active_maps_skip_lf_cdef = 100;
    (*rt_sf).sad_based_adp_altref_lag = 0;
    (*rt_sf).partition_direct_merging = 0;
    (*rt_sf).var_part_based_on_qidx = 0;
    (*rt_sf).tx_size_level_based_on_qstep = 0;
    (*rt_sf).vbp_prune_16x16_split_using_min_max_sub_blk_var = 0 != 0;
    (*rt_sf).prune_compoundmode_with_singlecompound_var = 0 != 0;
    (*rt_sf).frame_level_mode_cost_update = 0 != 0;
    (*rt_sf).prune_h_pred_using_best_mode_so_far = 0 != 0;
    (*rt_sf).enable_intra_mode_pruning_using_neighbors = 0 != 0;
    (*rt_sf).prune_intra_mode_using_best_sad_so_far = 0 != 0;
    (*rt_sf).check_only_zero_zeromv_on_large_blocks = 0 != 0;
    (*rt_sf).disable_cdf_update_non_reference_frame = 0 != 0;
    (*rt_sf).prune_compoundmode_with_singlemode_var = 0 != 0;
    (*rt_sf).skip_compound_based_on_var = 0 != 0;
    (*rt_sf).set_zeromv_skip_based_on_source_sad = 1;
    (*rt_sf).use_adaptive_subpel_search = 0 != 0;
    (*rt_sf).screen_content_cdef_filter_qindex_thresh = 0;
    (*rt_sf).enable_ref_short_signaling = 0 != 0;
    (*rt_sf).check_globalmv_on_single_ref = 1 != 0;
    (*rt_sf).increase_color_thresh_palette = 0 != 0;
    (*rt_sf).selective_cdf_update = 0;
    (*rt_sf).rt_use_intrabc = 0;
    (*rt_sf).rt_prune_intrabc_nonrd = 0;
    (*rt_sf).rt_intrabc_miss_mode = 0;
    (*rt_sf).force_only_last_ref = 0;
    (*rt_sf).higher_thresh_scene_detection = 1;
    (*rt_sf).skip_newmv_flat_blocks_screen = 0;
    (*rt_sf).skip_encoding_non_reference_slide_change = 0;
    (*rt_sf).rc_faster_convergence_static = 0;
    (*rt_sf).skip_newmv_mode_sad_screen = 0;
}
static fractional_mv_search: [Option<fractional_mv_step_fp>; 3] = [
    Some(av1_find_best_sub_pixel_tree),
    Some(av1_find_best_sub_pixel_tree_pruned),
    Some(av1_find_best_sub_pixel_tree_pruned_more),
];
unsafe extern "C-unwind" fn set_subpel_search_method(
    mv_search_params: *mut MotionVectorSearchParams,
    motion_vector_unit_test: u32,
    subpel_search_method: SUBPEL_SEARCH_METHOD,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !(subpel_search_method as i32 <= SUBPEL_TREE_PRUNED_MORE as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"subpel_search_method <= SUBPEL_TREE_PRUNED_MORE\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/speed_features.c\0" as *const u8 as *const core::ffi::c_char,
            2660 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"set_subpel_search_method\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*mv_search_params).find_fractional_mv_step =
        fractional_mv_search[subpel_search_method as usize];
    if motion_vector_unit_test == 1 as u32 {
        (*mv_search_params).find_fractional_mv_step = Some(av1_return_max_sub_pixel_mv);
    } else if motion_vector_unit_test == 2 as u32 {
        (*mv_search_params).find_fractional_mv_step = Some(av1_return_min_sub_pixel_mv);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_speed_features_framesize_dependent"
)]
pub unsafe extern "C-unwind" fn av1_set_speed_features_framesize_dependent(
    cpi: *mut AV1_COMP,
    speed: i32,
) {
    let sf: *mut SPEED_FEATURES = &raw mut (*cpi).sf;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    match (*oxcf).mode as i32 {
        0 => {
            set_good_speed_feature_framesize_dependent(cpi, sf, speed);
        }
        2 => {
            set_allintra_speed_feature_framesize_dependent(cpi, sf, speed);
        }
        1 => {
            set_rt_speed_feature_framesize_dependent(cpi, sf, speed);
        }
        _ => {}
    }
    if (*(*cpi).ppi).seq_params_locked == 0 {
        (*(*cpi).common.seq_params).enable_masked_compound =
            ((*(*cpi).common.seq_params).enable_masked_compound as i32
                & ((*sf).inter_sf.disable_masked_comp == 0) as i32) as u8;
        (*(*cpi).common.seq_params).enable_interintra_compound =
            ((*(*cpi).common.seq_params).enable_interintra_compound as i32
                & ((*sf).inter_sf.disable_interintra_wedge_var_thresh != u32::MAX) as i32)
                as u8;
    }
    set_subpel_search_method(
        &raw mut (*cpi).mv_search_params,
        (*cpi).oxcf.unit_test_cfg.motion_vector_unit_test,
        (*sf).mv_sf.subpel_search_method,
    );
    if (*cpi).oxcf.row_mt as i32 == 1 && (*cpi).mt_info.num_workers > 1 {
        if (*sf).inter_sf.mv_cost_upd_level as u32 == INTERNAL_COST_UPD_SBROW_SET as i32 as u32 {
            (*sf).inter_sf.mv_cost_upd_level = INTERNAL_COST_UPD_SBROW;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_speed_features_framesize_independent"
)]
pub unsafe extern "C-unwind" fn av1_set_speed_features_framesize_independent(
    cpi: *mut AV1_COMP,
    speed: i32,
) {
    let sf: *mut SPEED_FEATURES = &raw mut (*cpi).sf;
    let winner_mode_params: *mut WinnerModeParams = &raw mut (*cpi).winner_mode_params;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let mut i: i32 = 0;
    init_hl_sf(&raw mut (*sf).hl_sf);
    init_fp_sf(&raw mut (*sf).fp_sf);
    init_tpl_sf(&raw mut (*sf).tpl_sf);
    init_gm_sf(&raw mut (*sf).gm_sf);
    init_part_sf(&raw mut (*sf).part_sf);
    init_mv_sf(&raw mut (*sf).mv_sf);
    init_inter_sf(&raw mut (*sf).inter_sf);
    init_interp_sf(&raw mut (*sf).interp_sf);
    init_intra_sf(&raw mut (*sf).intra_sf);
    init_tx_sf(&raw mut (*sf).tx_sf);
    init_rd_sf(&raw mut (*sf).rd_sf, oxcf);
    init_winner_mode_sf(&raw mut (*sf).winner_mode_sf);
    init_lpf_sf(&raw mut (*sf).lpf_sf);
    init_rt_sf(&raw mut (*sf).rt_sf);
    match (*oxcf).mode as i32 {
        0 => {
            set_good_speed_features_framesize_independent(cpi, sf, speed);
        }
        2 => {
            set_allintra_speed_features_framesize_independent(cpi, sf, speed);
        }
        1 => {
            set_rt_speed_features_framesize_independent(cpi, sf, speed);
        }
        _ => {}
    }
    if !(*oxcf).txfm_cfg.enable_tx_size_search && (*sf).rt_sf.use_nonrd_pick_mode == 0 {
        (*sf).winner_mode_sf.tx_size_search_level = 3;
    }
    if (*cpi).mt_info.num_workers > 1 {
        if speed >= 5 {
            (*sf).lpf_sf.disable_sgr_filter = 1 != 0;
            (*sf).lpf_sf.disable_wiener_filter = 1 != 0;
        }
    }
    if (*(*cpi).ppi).seq_params_locked == 0 {
        (*(*cpi).common.seq_params)
            .order_hint_info
            .enable_dist_wtd_comp &=
            ((*sf).inter_sf.use_dist_wtd_comp_flag as i32 != DIST_WTD_COMP_DISABLED as i32) as i32;
        (*(*cpi).common.seq_params).enable_dual_filter =
            ((*(*cpi).common.seq_params).enable_dual_filter as i32
                & ((*sf).interp_sf.disable_dual_filter == 0) as i32) as u8;
        (*(*cpi).common.seq_params).enable_restoration = ((*(*cpi).common.seq_params)
            .enable_restoration as i32
            & (!(*sf).lpf_sf.disable_wiener_filter || !(*sf).lpf_sf.disable_sgr_filter) as i32)
            as u8;
        (*(*cpi).common.seq_params).enable_interintra_compound =
            ((*(*cpi).common.seq_params).enable_interintra_compound as i32
                & ((*sf).inter_sf.disable_interintra_wedge_var_thresh != u32::MAX) as i32)
                as u8;
    }
    let mesh_speed: i32 = if speed < 5 { speed } else { 5 };
    i = 0;
    while i < MAX_MESH_STEP {
        (*sf).mv_sf.mesh_patterns[i as usize].range =
            good_quality_mesh_patterns[mesh_speed as usize][i as usize].range;
        (*sf).mv_sf.mesh_patterns[i as usize].interval =
            good_quality_mesh_patterns[mesh_speed as usize][i as usize].interval;
        i += 1;
    }
    i = 0;
    while i < MAX_MESH_STEP {
        (*sf).mv_sf.intrabc_mesh_patterns[i as usize].range =
            intrabc_mesh_patterns[mesh_speed as usize][i as usize].range;
        (*sf).mv_sf.intrabc_mesh_patterns[i as usize].interval =
            intrabc_mesh_patterns[mesh_speed as usize][i as usize].interval;
        i += 1;
    }
    if is_stat_generation_stage(cpi) != 0 {
        (*sf).rd_sf.optimize_coefficients = NO_TRELLIS_OPT as i32 as TRELLIS_OPT_TYPE;
    }
    if (*oxcf).pass as u32 == AOM_RC_ONE_PASS as i32 as u32 && has_no_stats_stage(cpi) != 0 {
        (*sf).hl_sf.recode_loop = DISALLOW_RECODE as i32 as RECODE_LOOP_TYPE;
    }
    set_subpel_search_method(
        &raw mut (*cpi).mv_search_params,
        (*cpi).oxcf.unit_test_cfg.motion_vector_unit_test,
        (*sf).mv_sf.subpel_search_method,
    );
    if cfg!(debug_assertions) as i32 != 0
        && !((*cpi).sf.rd_sf.tx_domain_dist_thres_level >= 0
            && (*cpi).sf.rd_sf.tx_domain_dist_thres_level < 4)
    {
        crate::platform::ferrisma_assert_fail(
            b"cpi->sf.rd_sf.tx_domain_dist_thres_level >= 0 && cpi->sf.rd_sf.tx_domain_dist_thres_level < 4\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/speed_features.c\0" as *const u8
                as *const core::ffi::c_char,
            2812 as u32,
            (::core::mem::transmute::<
                [u8; 45],
                [core::ffi::c_char; 45],
            >(*b"av1_set_speed_features_framesize_independent\0"))
                .as_ptr(),
        );
    } else {
    };
    memcpy(
        ((*winner_mode_params).tx_domain_dist_threshold).as_mut_ptr() as *mut core::ffi::c_void,
        (tx_domain_dist_thresholds[(*cpi).sf.rd_sf.tx_domain_dist_thres_level as usize]).as_ptr()
            as *const core::ffi::c_void,
        ::core::mem::size_of::<[u32; 3]>() as usize,
    );
    if cfg!(debug_assertions) as i32 != 0
        && !((*cpi).sf.rd_sf.tx_domain_dist_level >= 0 && (*cpi).sf.rd_sf.tx_domain_dist_level < 4)
    {
        crate::platform::ferrisma_assert_fail(
            b"cpi->sf.rd_sf.tx_domain_dist_level >= 0 && cpi->sf.rd_sf.tx_domain_dist_level < TX_DOMAIN_DIST_LEVELS\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/speed_features.c\0" as *const u8
                as *const core::ffi::c_char,
            2818 as u32,
            (::core::mem::transmute::<
                [u8; 45],
                [core::ffi::c_char; 45],
            >(*b"av1_set_speed_features_framesize_independent\0"))
                .as_ptr(),
        );
    } else {
    };
    memcpy(
        ((*winner_mode_params).use_transform_domain_distortion).as_mut_ptr()
            as *mut core::ffi::c_void,
        (tx_domain_dist_types[(*cpi).sf.rd_sf.tx_domain_dist_level as usize]).as_ptr()
            as *const core::ffi::c_void,
        ::core::mem::size_of::<[u32; 3]>() as usize,
    );
    if cfg!(debug_assertions) as i32 != 0
        && !((*cpi).sf.rd_sf.perform_coeff_opt >= 0 && (*cpi).sf.rd_sf.perform_coeff_opt < 9)
    {
        crate::platform::ferrisma_assert_fail(
            b"cpi->sf.rd_sf.perform_coeff_opt >= 0 && cpi->sf.rd_sf.perform_coeff_opt < 9\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/speed_features.c\0" as *const u8 as *const core::ffi::c_char,
            2825 as u32,
            (::core::mem::transmute::<[u8; 45], [core::ffi::c_char; 45]>(
                *b"av1_set_speed_features_framesize_independent\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    memcpy(
        ((*winner_mode_params).coeff_opt_thresholds).as_mut_ptr() as *mut core::ffi::c_void,
        &*core::ptr::addr_of!(coeff_opt_thresholds)
            .cast::<[[u32; 2]; 3]>()
            .offset((*cpi).sf.rd_sf.perform_coeff_opt as isize) as *const [[u32; 2]; 3]
            as *const core::ffi::c_void,
        ::core::mem::size_of::<[[u32; 2]; 3]>() as usize,
    );
    if cfg!(debug_assertions) as i32 != 0
        && !((*cpi).sf.tx_sf.tx_type_search.use_skip_flag_prediction >= 0
            && (*cpi).sf.tx_sf.tx_type_search.use_skip_flag_prediction < 3)
    {
        crate::platform::ferrisma_assert_fail(
            b"cpi->sf.tx_sf.tx_type_search.use_skip_flag_prediction >= 0 && cpi->sf.tx_sf.tx_type_search.use_skip_flag_prediction < 3\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/speed_features.c\0" as *const u8
                as *const core::ffi::c_char,
            2832 as u32,
            (::core::mem::transmute::<
                [u8; 45],
                [core::ffi::c_char; 45],
            >(*b"av1_set_speed_features_framesize_independent\0"))
                .as_ptr(),
        );
    } else {
    };
    memcpy(
        ((*winner_mode_params).skip_txfm_level).as_mut_ptr() as *mut core::ffi::c_void,
        (predict_skip_levels[(*cpi).sf.tx_sf.tx_type_search.use_skip_flag_prediction as usize])
            .as_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[u32; 3]>() as usize,
    );
    if cfg!(debug_assertions) as i32 != 0
        && !((*cpi).sf.winner_mode_sf.tx_size_search_level >= 0
            && (*cpi).sf.winner_mode_sf.tx_size_search_level <= 3)
    {
        crate::platform::ferrisma_assert_fail(
            b"cpi->sf.winner_mode_sf.tx_size_search_level >= 0 && cpi->sf.winner_mode_sf.tx_size_search_level <= 3\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/speed_features.c\0" as *const u8
                as *const core::ffi::c_char,
            2840 as u32,
            (::core::mem::transmute::<
                [u8; 45],
                [core::ffi::c_char; 45],
            >(*b"av1_set_speed_features_framesize_independent\0"))
                .as_ptr(),
        );
    } else {
    };
    memcpy(
        ((*winner_mode_params).tx_size_search_methods).as_mut_ptr() as *mut core::ffi::c_void,
        (tx_size_search_methods[(*cpi).sf.winner_mode_sf.tx_size_search_level as usize]).as_ptr()
            as *const core::ffi::c_void,
        ::core::mem::size_of::<[TX_SIZE_SEARCH_METHOD; 3]>() as usize,
    );
    memcpy(
        ((*winner_mode_params).predict_dc_level).as_mut_ptr() as *mut core::ffi::c_void,
        (predict_dc_levels[(*cpi).sf.winner_mode_sf.dc_blk_pred_level as usize]).as_ptr()
            as *const core::ffi::c_void,
        ::core::mem::size_of::<[u32; 3]>() as usize,
    );
    if (*cpi).oxcf.row_mt as i32 == 1 && (*cpi).mt_info.num_workers > 1 {
        if (*sf).inter_sf.inter_mode_rd_model_estimation == 1 {
            (*sf).inter_sf.inter_mode_rd_model_estimation = 2;
        }
        if (*sf).gm_sf.gm_search_type as i32 != GM_DISABLE_SEARCH as i32
            && (*cpi).mt_info.num_workers
                >= gm_available_reference_frames[(*sf).gm_sf.gm_search_type as usize]
        {
            (*sf).gm_sf.prune_ref_frame_for_gm_search = 0;
        }
    }
    if (*cpi).oxcf.rc_cfg.gf_cbr_boost_pct > 0 as u32 {
        (*sf).rt_sf.gf_refresh_based_on_qp = 0;
    }
}
unsafe extern "C-unwind" fn set_good_speed_features_lc_dec_qindex_dependent(
    cpi: *const AV1_COMP,
    sf: *mut SPEED_FEATURES,
    speed: i32,
) {
    if speed < 1 || speed > 3 {
        return;
    }
    let cm: *const AV1_COMMON = &(*cpi).common;
    let is_between_608p_and_1080p: bool = (if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 608
        && (if (*cm).width < (*cm).height {
            (*cm).width
        } else {
            (*cm).height
        }) <= 1080;
    let is_vertical_video: bool = (*cm).width < (*cm).height;
    (*sf).interp_sf.use_more_sharp_interp = 0;
    if is_vertical_video as i32 != 0 && is_between_608p_and_1080p as i32 != 0 {
        (*sf).lpf_sf.min_lr_unit_size = RESTORATION_UNITSIZE_MAX >> 1;
        (*sf).lpf_sf.max_lr_unit_size = RESTORATION_UNITSIZE_MAX >> 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_speed_features_qindex_dependent"
)]
pub unsafe extern "C-unwind" fn av1_set_speed_features_qindex_dependent(
    cpi: *mut AV1_COMP,
    speed: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let sf: *mut SPEED_FEATURES = &raw mut (*cpi).sf;
    let winner_mode_params: *mut WinnerModeParams = &raw mut (*cpi).winner_mode_params;
    let boosted: i32 = frame_is_boosted(cpi) as i32;
    let is_480p_or_lesser: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) <= 480) as i32;
    let is_480p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 480) as i32;
    let is_720p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 720) as i32;
    let is_1080p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 1080) as i32;
    let is_1440p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 1440) as i32;
    let is_arf2_bwd_type: i32 = ((*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize]
        as i32
        == INTNL_ARF_UPDATE as i32) as i32;
    if (*cpi).oxcf.mode as i32 == ALLINTRA as i32
        || (*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_IQ as i32 as u32
        || (*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_SSIMULACRA2 as i32 as u32
    {
        if (*cm).quant_params.base_qindex <= 140 {
            (*sf).lpf_sf.zero_low_cdef_strengths = 1 != 0;
        }
    }
    if (*cpi).oxcf.mode as i32 == REALTIME as i32 {
        if speed >= 6 {
            let qindex_thresh: i32 = if boosted != 0 {
                190
            } else if is_720p_or_larger != 0 {
                120
            } else {
                150
            };
            (*sf).part_sf.adjust_var_based_rd_partitioning = if frame_is_intra_only(cm) != 0 {
                0
            } else {
                ((*cm).quant_params.base_qindex > qindex_thresh) as i32
            };
        }
        return;
    }
    if speed == 0 {
        let qindex_thresh_0: i32 = if boosted != 0 {
            70
        } else if is_arf2_bwd_type != 0 {
            110
        } else {
            140
        };
        if is_720p_or_larger == 0 && (*cm).quant_params.base_qindex <= qindex_thresh_0 {
            (*sf).part_sf.simple_motion_search_split =
                if (*cm).features.allow_screen_content_tools as i32 != 0 {
                    1
                } else {
                    2
                };
            (*sf).part_sf.simple_motion_search_early_term_none = 1;
            (*sf).tx_sf.model_based_prune_tx_search_level = 0;
        }
        if is_720p_or_larger != 0 && (*cm).quant_params.base_qindex <= 128 {
            (*sf).rd_sf.perform_coeff_opt = 2 + is_1080p_or_larger;
            memcpy(
                ((*winner_mode_params).coeff_opt_thresholds).as_mut_ptr() as *mut core::ffi::c_void,
                &*core::ptr::addr_of!(coeff_opt_thresholds)
                    .cast::<[[u32; 2]; 3]>()
                    .offset((*sf).rd_sf.perform_coeff_opt as isize)
                    as *const [[u32; 2]; 3] as *const core::ffi::c_void,
                ::core::mem::size_of::<[[u32; 2]; 3]>() as usize,
            );
            (*sf).part_sf.simple_motion_search_split =
                if (*cm).features.allow_screen_content_tools as i32 != 0 {
                    1
                } else {
                    2
                };
            (*sf).tx_sf.inter_tx_size_search_init_depth_rect = 1;
            (*sf).tx_sf.inter_tx_size_search_init_depth_sqr = 1;
            (*sf).tx_sf.intra_tx_size_search_init_depth_rect = 1;
            (*sf).tx_sf.model_based_prune_tx_search_level = 0;
            if is_1080p_or_larger != 0 && (*cm).quant_params.base_qindex <= 108 {
                (*sf).inter_sf.selective_ref_frame = 2;
                (*sf).rd_sf.tx_domain_dist_level = if boosted != 0 { 1 } else { 2 };
                (*sf).rd_sf.tx_domain_dist_thres_level = 1;
                (*sf).part_sf.simple_motion_search_early_term_none = 1;
                (*sf).tx_sf.tx_type_search.ml_tx_split_thresh = 4000;
                (*sf).interp_sf.cb_pred_filter_search = 0;
                (*sf).tx_sf.tx_type_search.prune_2d_txfm_mode =
                    TX_TYPE_PRUNE_2 as i32 as TX_TYPE_PRUNE_MODE;
                (*sf).tx_sf.tx_type_search.skip_tx_search = 1;
            }
        }
    }
    if speed >= 2 {
        let aggr: i32 = if 4 < speed - 2 { 4 } else { speed - 2 };
        let qindex_thresh1: [i32; 4] = [50, 50, 80, 100];
        let qindex_thresh2: [i32; 4] = [80, 100, 120, 160];
        let mut qindex_thresh_1: i32 = 0;
        if aggr <= 1 {
            let qthresh2: i32 = if aggr == 0 && is_480p_or_larger == 0 {
                70
            } else {
                qindex_thresh2[aggr as usize]
            };
            qindex_thresh_1 = if (*cm).features.allow_screen_content_tools as i32 != 0 {
                qindex_thresh1[aggr as usize]
            } else {
                qthresh2
            };
            if (*cm).quant_params.base_qindex <= qindex_thresh_1 && boosted == 0 {
                (*sf).part_sf.ext_partition_eval_thresh = BLOCK_128X128;
            }
        } else if aggr <= 2 {
            qindex_thresh_1 = if boosted != 0 {
                qindex_thresh1[aggr as usize]
            } else {
                qindex_thresh2[aggr as usize]
            };
            if (*cm).quant_params.base_qindex <= qindex_thresh_1 && frame_is_intra_only(cm) == 0 {
                (*sf).part_sf.ext_partition_eval_thresh = BLOCK_128X128;
            }
        } else if aggr <= 3 {
            if is_480p_or_larger == 0 {
                (*sf).part_sf.ext_partition_eval_thresh = BLOCK_128X128;
            } else if is_720p_or_larger == 0
                && frame_is_intra_only(cm) == 0
                && !(*cm).features.allow_screen_content_tools
            {
                (*sf).part_sf.ext_partition_eval_thresh = BLOCK_128X128;
            } else {
                qindex_thresh_1 = if boosted != 0 {
                    qindex_thresh1[aggr as usize]
                } else {
                    qindex_thresh2[aggr as usize]
                };
                if (*cm).quant_params.base_qindex <= qindex_thresh_1 && frame_is_intra_only(cm) == 0
                {
                    (*sf).part_sf.ext_partition_eval_thresh = BLOCK_128X128;
                }
            }
        } else {
            (*sf).part_sf.ext_partition_eval_thresh = BLOCK_128X128;
        }
    }
    if speed >= 3 {
        let aggr_0: i32 = if speed <= 4 { 0 } else { 1 };
        let qindex_thresh_2: [i32; 2] = [65, 80];
        let mut disable_rect_part: i32 = 0;
        disable_rect_part = (boosted == 0) as i32;
        if (*cm).quant_params.base_qindex <= qindex_thresh_2[aggr_0 as usize]
            && disable_rect_part != 0
            && is_480p_or_larger != 0
        {
            (*sf).part_sf.rect_partition_eval_thresh = BLOCK_8X8 as i32;
        }
    }
    if speed <= 2 {
        if is_stat_generation_stage(cpi) == 0 {
            let aggr_1: i32 = speed;
            if is_720p_or_larger == 0 {
                let ms_qindex_thresh: [[i32; 2]; 3] = [[200, 70], [170, 50], [170, 40]];
                let qindex_thresh1_0: i32 = ms_qindex_thresh[aggr_1 as usize][0];
                let qindex_thresh2_0: i32 = ms_qindex_thresh[aggr_1 as usize][1];
                if (*cm).quant_params.base_qindex > qindex_thresh1_0 {
                    (*sf).mv_sf.search_method = CLAMPED_DIAMOND as i32 as SEARCH_METHODS;
                    (*sf).tpl_sf.search_method = CLAMPED_DIAMOND as i32 as SEARCH_METHODS;
                } else if (*cm).quant_params.base_qindex > qindex_thresh2_0 {
                    (*sf).mv_sf.search_method = NSTEP_8PT as i32 as SEARCH_METHODS;
                }
            } else {
                let ms_qindex_thresh_0: [[i32; 2]; 3] = [[MAXQ, 200], [MAXQ, -1], [200, -1]];
                let motion_search_method: [[SEARCH_METHODS; 2]; 3] = [
                    [
                        NSTEP_8PT as i32 as SEARCH_METHODS,
                        NSTEP_8PT as i32 as SEARCH_METHODS,
                    ],
                    [
                        NSTEP_8PT as i32 as SEARCH_METHODS,
                        DIAMOND as i32 as SEARCH_METHODS,
                    ],
                    [
                        NSTEP_8PT as i32 as SEARCH_METHODS,
                        DIAMOND as i32 as SEARCH_METHODS,
                    ],
                ];
                let qindex_thresh1_1: i32 = ms_qindex_thresh_0[aggr_1 as usize][0];
                let qindex_thresh2_1: i32 = ms_qindex_thresh_0[aggr_1 as usize][1];
                if (*cm).quant_params.base_qindex > qindex_thresh1_1 {
                    (*sf).mv_sf.search_method = DIAMOND as i32 as SEARCH_METHODS;
                    (*sf).tpl_sf.search_method = DIAMOND as i32 as SEARCH_METHODS;
                } else if (*cm).quant_params.base_qindex > qindex_thresh2_1 {
                    (*sf).mv_sf.search_method = motion_search_method[aggr_1 as usize][0];
                    (*sf).tpl_sf.search_method = motion_search_method[aggr_1 as usize][1];
                }
            }
        }
        (*sf).part_sf.less_rectangular_check_level = 1;
    }
    if speed == 3 {
        (*sf).part_sf.less_rectangular_check_level = if (*cm).quant_params.base_qindex >= 170 {
            1
        } else {
            2
        };
    }
    if speed >= 4 {
        if boosted == 0 && is_arf2_bwd_type == 0 {
            let qindex_low: [i32; 2] = [100, 60];
            let qindex_high: [i32; 2] = [180, 160];
            if (*cm).quant_params.base_qindex <= qindex_low[is_720p_or_larger as usize]
                || (*cm).quant_params.base_qindex > qindex_high[is_720p_or_larger as usize]
            {
                (*sf).lpf_sf.disable_sgr_filter = 1 != 0;
                (*sf).lpf_sf.disable_wiener_coeff_refine_search = 1 != 0;
            }
        }
        (*sf).part_sf.less_rectangular_check_level = 2;
    }
    if speed == 1 {
        if (*cm).quant_params.base_qindex <= 200 {
            if boosted == 0 && is_arf2_bwd_type == 0 {
                (*sf).inter_sf.reuse_mask_search_results = 1;
            }
        }
    }
    if speed == 5 {
        if !(frame_is_intra_only(&raw mut (*cpi).common) != 0
            || (*cm).features.allow_screen_content_tools as i32 != 0)
        {
            let qindex: [i32; 2] = [256, 128];
            if (*cm).quant_params.base_qindex < qindex[is_480p_or_larger as usize] {
                (*sf).tx_sf.tx_type_search.winner_mode_tx_type_pruning = 3;
            }
        }
    }
    if speed >= 5 {
        if (*cm).features.allow_screen_content_tools as i32 != 0
            && (*cm).quant_params.base_qindex < 128
            && is_480p_or_lesser != 0
        {
            (*sf).part_sf.prune_sub_8x8_partition_level = 0;
        }
    }
    (*sf).lpf_sf.min_lr_unit_size = RESTORATION_PROC_UNIT_SIZE;
    (*sf).lpf_sf.max_lr_unit_size = RESTORATION_UNITSIZE_MAX;
    if speed >= 1 {
        if is_1440p_or_larger != 0 {
            (*sf).lpf_sf.min_lr_unit_size = RESTORATION_UNITSIZE_MAX;
        } else if is_720p_or_larger != 0 {
            (*sf).lpf_sf.min_lr_unit_size = RESTORATION_UNITSIZE_MAX >> 1;
        }
    }
    if speed >= 3 || (*cpi).oxcf.mode as i32 == ALLINTRA as i32 && speed >= 1 {
        let qindex_thresh_3: i32 = 96;
        if (*cm).quant_params.base_qindex <= qindex_thresh_3 && is_1440p_or_larger == 0 {
            (*sf).lpf_sf.min_lr_unit_size = RESTORATION_UNITSIZE_MAX >> 1;
            (*sf).lpf_sf.max_lr_unit_size = RESTORATION_UNITSIZE_MAX >> 1;
        } else {
            (*sf).lpf_sf.min_lr_unit_size = RESTORATION_UNITSIZE_MAX;
            (*sf).lpf_sf.max_lr_unit_size = RESTORATION_UNITSIZE_MAX;
        }
    }
    set_subpel_search_method(
        &raw mut (*cpi).mv_search_params,
        (*cpi).oxcf.unit_test_cfg.motion_vector_unit_test,
        (*sf).mv_sf.subpel_search_method,
    );
    if (*cpi).oxcf.enable_low_complexity_decode != 0 && (*cpi).oxcf.mode as i32 == GOOD as i32 {
        set_good_speed_features_lc_dec_qindex_dependent(cpi, sf, speed);
    }
}
unsafe extern "C-unwind" fn run_static_initializers() {
    coeff_opt_thresholds = [
        [
            [u32::MAX, u32::MAX],
            [u32::MAX, u32::MAX],
            [u32::MAX, u32::MAX],
        ],
        [
            [3200 as u32, u32::MAX],
            [250 as u32, u32::MAX],
            [u32::MAX, u32::MAX],
        ],
        [
            [1728 as u32, u32::MAX],
            [142 as u32, u32::MAX],
            [u32::MAX, u32::MAX],
        ],
        [
            [864 as u32, u32::MAX],
            [142 as u32, u32::MAX],
            [u32::MAX, u32::MAX],
        ],
        [
            [432 as u32, u32::MAX],
            [86 as u32, u32::MAX],
            [u32::MAX, u32::MAX],
        ],
        [
            [864 as u32, 97 as u32],
            [142 as u32, 16 as u32],
            [u32::MAX, u32::MAX],
        ],
        [
            [432 as u32, 97 as u32],
            [86 as u32, 16 as u32],
            [u32::MAX, u32::MAX],
        ],
        [
            [216 as u32, 25 as u32],
            [86 as u32, 10 as u32],
            [u32::MAX, u32::MAX],
        ],
        [
            [216 as u32, 25 as u32],
            [0 as u32, 10 as u32],
            [u32::MAX, u32::MAX],
        ],
    ];
    tx_domain_dist_thresholds = [
        [u32::MAX, u32::MAX, u32::MAX],
        [22026 as u32, 22026 as u32, 22026 as u32],
        [1377 as u32, 1377 as u32, 1377 as u32],
        [0 as u32, 0 as u32, 0 as u32],
    ];
}
#[used]
#[cfg_attr(target_os = "linux", link_section = ".init_array")]
#[cfg_attr(target_os = "windows", link_section = ".CRT$XCU")]
#[cfg_attr(target_os = "macos", link_section = "__DATA,__mod_init_func")]
#[cfg_attr(libavif_rs_asan, sanitize(address = "off"))]
static INIT_ARRAY: [unsafe extern "C-unwind" fn(); 1] = [run_static_initializers];
