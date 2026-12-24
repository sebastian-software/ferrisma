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

// Ported from upstream/aom/av1/encoder/partition_search.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::av1::common::blockd::av1_reset_entropy_context;
use crate::av1::common::cfl::cfl_store_block;
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::mvref_common::{av1_findSamples, av1_find_mv_refs};
use crate::av1::common::pred_common::{
    av1_get_comp_reference_type_context, av1_get_intra_inter_context,
    av1_get_pred_context_comp_bwdref_p, av1_get_pred_context_comp_bwdref_p1,
    av1_get_pred_context_comp_ref_p, av1_get_pred_context_comp_ref_p1,
    av1_get_pred_context_comp_ref_p2, av1_get_pred_context_single_ref_p1,
    av1_get_pred_context_single_ref_p2, av1_get_pred_context_single_ref_p3,
    av1_get_pred_context_single_ref_p4, av1_get_pred_context_single_ref_p5,
    av1_get_pred_context_single_ref_p6, av1_get_pred_context_switchable_interp,
    av1_get_pred_context_uni_comp_ref_p, av1_get_pred_context_uni_comp_ref_p1,
    av1_get_pred_context_uni_comp_ref_p2, av1_get_reference_mode_context,
};
use crate::av1::common::quant_common::av1_get_qindex;
use crate::av1::common::reconinter::{
    av1_count_overlappable_neighbors, av1_setup_dst_planes, av1_setup_pre_planes,
    av1_wedge_params_lookup,
};
use crate::av1::encoder::aq_complexity::av1_caq_select_segment;
use crate::av1::encoder::aq_cyclicrefresh::{
    av1_cyclic_refresh_get_rdmult, av1_cyclic_reset_segment_skip,
};
use crate::av1::encoder::aq_variance::av1_log_block_var;
use crate::av1::encoder::av1_quantize::av1_init_plane_quantizers;
use crate::av1::encoder::context_tree::{
    av1_alloc_pc_tree_node, av1_alloc_pmc, av1_copy_tree_context, av1_free_pc_tree_recursive,
    av1_reset_pmc,
};
use crate::av1::encoder::cost::{av1_cost_tokens_from_cdf, av1_prob_cost};
use crate::av1::encoder::encodeframe::{av1_get_perpixel_variance_facade, av1_setup_src_planes};
use crate::av1::encoder::encodeframe_utils::{
    av1_active_h_edge, av1_active_v_edge, av1_get_cb_rdmult, av1_is_leaf_split_partition,
    av1_restore_context, av1_save_context, av1_set_ssim_rdmult, av1_sum_intra_stats,
    av1_update_inter_mode_stats, av1_update_picked_ref_frames_mask, av1_update_state,
};
use crate::av1::encoder::encodemb::{av1_encode_intra_block_plane, av1_encode_sb};
use crate::av1::encoder::encodemv::{
    av1_find_best_ref_mvs_from_stack, av1_get_ref_mv, av1_update_mv_stats,
};
use crate::av1::encoder::encodetxb::av1_update_intra_mb_txb_context;
use crate::av1::encoder::intra_mode_search::av1_calc_normalized_variance;
use crate::av1::encoder::motion_search_facade::av1_simple_motion_search_sse_var;
use crate::av1::encoder::nonrd_pickmode::{
    av1_nonrd_pick_inter_mode_sb, av1_nonrd_pick_intra_mode,
};
use crate::av1::encoder::partition_strategy::{
    av1_ml_early_term_after_split, av1_ml_predict_breakout, av1_ml_prune_4_partition,
    av1_ml_prune_rect_partition, av1_prune_ab_partitions, av1_prune_partitions_before_search,
    av1_prune_partitions_by_max_min_bsize, av1_simple_motion_search_early_term_none,
};
use crate::av1::encoder::rd::{
    av1_compute_rd_mult, av1_get_scaled_ref_frame, av1_mv_pred, av1_setup_pred_block,
};
use crate::av1::encoder::rdopt::{
    av1_rd_pick_inter_mode, av1_rd_pick_inter_mode_sb_seg_skip, av1_rd_pick_intra_mode_sb,
};
use crate::av1::encoder::reconinter_enc::{
    av1_build_obmc_inter_predictors_sb, av1_enc_build_inter_predictor,
};
use crate::av1::encoder::tokenize::{
    av1_cost_color_map, av1_tokenize_color_map, av1_tokenize_sb_vartx,
};
use crate::av1::encoder::types::*;
use crate::platform::libm::{log1p, sqrt};
use crate::types::*;
use libc::{abs, memcpy, memset};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PartitionContextLookup {
    pub above: PARTITION_CONTEXT,
    pub left: PARTITION_CONTEXT,
}
pub type active_edge_info = Option<unsafe extern "C-unwind" fn(*const AV1_COMP, i32, i32) -> i32>;
#[inline]
extern "C-unwind" fn clamp(value: i32, low: i32, high: i32) -> i32 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
#[inline]
unsafe extern "C-unwind" fn get_msb(n: u32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(n != 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"n != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_ports/bitops.h\0" as *const u8 as *const core::ffi::c_char,
            43 as u32,
            (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"get_msb\0")).as_ptr(),
        );
    } else {
    };
    return 31 ^ n.leading_zeros() as i32;
}
static mi_size_wide_log2: [u8; 22] = [
    0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 0, 2, 1, 3, 2, 4,
];
static mi_size_high_log2: [u8; 22] = [
    0, 1, 0, 1, 2, 1, 2, 3, 2, 3, 4, 3, 4, 5, 4, 5, 2, 0, 3, 1, 4, 2,
];
static mi_size_wide: [u8; 22] = [
    1, 1, 2, 2, 2, 4, 4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 1, 4, 2, 8, 4, 16,
];
static mi_size_high: [u8; 22] = [
    1, 2, 1, 2, 4, 2, 4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 4, 1, 8, 2, 16, 4,
];
static block_size_wide: [u8; 22] = [
    4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64, 128, 128, 4, 16, 8, 32, 16, 64,
];
static block_size_high: [u8; 22] = [
    4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 64, 32, 64, 128, 64, 128, 16, 4, 32, 8, 64, 16,
];
static size_group_lookup: [u8; 22] = [
    0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 0, 0, 1, 1, 2, 2,
];
static num_pels_log2_lookup: [u8; 22] = [
    4, 5, 5, 6, 7, 7, 8, 9, 9, 10, 11, 11, 12, 13, 13, 14, 6, 6, 8, 8, 10, 10,
];
static subsize_lookup: [[BLOCK_SIZE; 6]; 10] = [
    [
        BLOCK_4X4,
        BLOCK_8X8,
        BLOCK_16X16,
        BLOCK_32X32,
        BLOCK_64X64,
        BLOCK_128X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_8X4,
        BLOCK_16X8,
        BLOCK_32X16,
        BLOCK_64X32,
        BLOCK_128X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_4X8,
        BLOCK_8X16,
        BLOCK_16X32,
        BLOCK_32X64,
        BLOCK_64X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_4X4,
        BLOCK_8X8,
        BLOCK_16X16,
        BLOCK_32X32,
        BLOCK_64X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_16X8,
        BLOCK_32X16,
        BLOCK_64X32,
        BLOCK_128X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_16X8,
        BLOCK_32X16,
        BLOCK_64X32,
        BLOCK_128X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_8X16,
        BLOCK_16X32,
        BLOCK_32X64,
        BLOCK_64X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_8X16,
        BLOCK_16X32,
        BLOCK_32X64,
        BLOCK_64X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_16X4,
        BLOCK_32X8,
        BLOCK_64X16,
        BLOCK_INVALID,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_4X16,
        BLOCK_8X32,
        BLOCK_16X64,
        BLOCK_INVALID,
    ],
];
static max_txsize_lookup: [TX_SIZE; 22] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
];
static max_txsize_rect_lookup: [TX_SIZE; 22] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X8 as i32 as TX_SIZE,
    TX_8X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X16 as i32 as TX_SIZE,
    TX_16X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X32 as i32 as TX_SIZE,
    TX_32X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X64 as i32 as TX_SIZE,
    TX_64X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_4X16 as i32 as TX_SIZE,
    TX_16X4 as i32 as TX_SIZE,
    TX_8X32 as i32 as TX_SIZE,
    TX_32X8 as i32 as TX_SIZE,
    TX_16X64 as i32 as TX_SIZE,
    TX_64X16 as i32 as TX_SIZE,
];
static sub_tx_size_map: [TX_SIZE; 19] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_4X8 as i32 as TX_SIZE,
    TX_8X4 as i32 as TX_SIZE,
    TX_8X16 as i32 as TX_SIZE,
    TX_16X8 as i32 as TX_SIZE,
    TX_16X32 as i32 as TX_SIZE,
    TX_32X16 as i32 as TX_SIZE,
];
static tx_size_wide: [i32; 19] = [
    4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64,
];
static tx_size_high: [i32; 19] = [
    4, 8, 16, 32, 64, 8, 4, 16, 8, 32, 16, 64, 32, 16, 4, 32, 8, 64, 16,
];
static tx_size_wide_unit: [i32; 19] = [1, 2, 4, 8, 16, 1, 2, 2, 4, 4, 8, 8, 16, 1, 4, 2, 8, 4, 16];
static tx_size_high_unit: [i32; 19] = [1, 2, 4, 8, 16, 2, 1, 4, 2, 8, 4, 16, 8, 4, 1, 8, 2, 16, 4];
static txsize_to_bsize: [BLOCK_SIZE; 19] = [
    BLOCK_4X4,
    BLOCK_8X8,
    BLOCK_16X16,
    BLOCK_32X32,
    BLOCK_64X64,
    BLOCK_4X8,
    BLOCK_8X4,
    BLOCK_8X16,
    BLOCK_16X8,
    BLOCK_16X32,
    BLOCK_32X16,
    BLOCK_32X64,
    BLOCK_64X32,
    BLOCK_4X16,
    BLOCK_16X4,
    BLOCK_8X32,
    BLOCK_32X8,
    BLOCK_16X64,
    BLOCK_64X16,
];
static txsize_sqr_map: [TX_SIZE; 19] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
];
static txsize_sqr_up_map: [TX_SIZE; 19] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
];
static tx_mode_to_biggest_tx_size: [TX_SIZE; 3] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
];
static partition_context_lookup: [PartitionContextLookup; 22] = [
    {
        let init = PartitionContextLookup {
            above: 31 as PARTITION_CONTEXT,
            left: 31 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 31 as PARTITION_CONTEXT,
            left: 30 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 30 as PARTITION_CONTEXT,
            left: 31 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 30 as PARTITION_CONTEXT,
            left: 30 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 30 as PARTITION_CONTEXT,
            left: 28 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 28 as PARTITION_CONTEXT,
            left: 30 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 28 as PARTITION_CONTEXT,
            left: 28 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 28 as PARTITION_CONTEXT,
            left: 24 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 24 as PARTITION_CONTEXT,
            left: 28 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 24 as PARTITION_CONTEXT,
            left: 24 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 24 as PARTITION_CONTEXT,
            left: 16 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 16 as PARTITION_CONTEXT,
            left: 24 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 16 as PARTITION_CONTEXT,
            left: 16 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 16 as PARTITION_CONTEXT,
            left: 0 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 0 as PARTITION_CONTEXT,
            left: 16 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 0 as PARTITION_CONTEXT,
            left: 0 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 31 as PARTITION_CONTEXT,
            left: 28 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 28 as PARTITION_CONTEXT,
            left: 31 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 30 as PARTITION_CONTEXT,
            left: 24 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 24 as PARTITION_CONTEXT,
            left: 30 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 28 as PARTITION_CONTEXT,
            left: 16 as PARTITION_CONTEXT,
        };
        init
    },
    {
        let init = PartitionContextLookup {
            above: 16 as PARTITION_CONTEXT,
            left: 28 as PARTITION_CONTEXT,
        };
        init
    },
];
#[inline]
unsafe extern "C-unwind" fn get_prob(num: u32, den: u32) -> u8 {
    if cfg!(debug_assertions) as i32 != 0 && !(den != 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"den != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/prob.h\0" as *const u8 as *const core::ffi::c_char,
            101 as u32,
            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"get_prob\0")).as_ptr(),
        );
    } else {
    };
    let p: i32 = (num as u64)
        .wrapping_mul(256 as u64)
        .wrapping_add((den >> 1) as u64)
        .wrapping_div(den as u64) as i32;
    let clipped_prob: i32 = p | 255 - p >> 23 | (p == 0) as i32;
    return clipped_prob as u8;
}
#[inline]
unsafe extern "C-unwind" fn update_cdf(cdf: *mut aom_cdf_prob, val: i8, nsymbs: i32) {
    if cfg!(debug_assertions) as i32 != 0 && !(nsymbs < 17) {
        crate::platform::ferrisma_assert_fail(
            b"nsymbs < 17\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/prob.h\0" as *const u8 as *const core::ffi::c_char,
            111 as u32,
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"update_cdf\0"))
                .as_ptr(),
        );
    } else {
    };
    let count: i32 = *cdf.offset(nsymbs as isize) as i32;
    let rate: i32 = 4 + (count >> 4) + (nsymbs > 3) as i32;
    let mut i: i32 = 0;
    loop {
        if i < val as i32 {
            let fresh0 = &raw mut *cdf.offset(i as isize);
            *fresh0 = (*fresh0 as i32 + (CDF_PROB_TOP - *cdf.offset(i as isize) as i32 >> rate))
                as aom_cdf_prob;
        } else {
            let fresh1 = &raw mut *cdf.offset(i as isize);
            *fresh1 = (*fresh1 as i32 - (*cdf.offset(i as isize) as i32 >> rate)) as aom_cdf_prob;
        }
        i += 1;
        if !(i < nsymbs - 1) {
            break;
        }
    }
    let fresh2 = &raw mut *cdf.offset(nsymbs as isize);
    *fresh2 = (*fresh2 as i32 + (count < 32) as i32) as aom_cdf_prob;
}
#[inline]
unsafe extern "C-unwind" fn segfeature_active(
    seg: *const segmentation,
    segment_id: u8,
    feature_id: SEG_LVL_FEATURES,
) -> i32 {
    return ((*seg).enabled as i32 != 0
        && (*seg).feature_mask[segment_id as usize] & (1 << feature_id as i32) as u32 != 0)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_extract_interp_filter(
    filters: int_interpfilters,
    dir: i32,
) -> InterpFilter {
    return (if dir != 0 {
        filters.as_filters.x_filter as i32
    } else {
        filters.as_filters.y_filter as i32
    }) as InterpFilter;
}
#[inline]
unsafe extern "C-unwind" fn av1_scaled_x(val: i32, sf: *const scale_factors) -> i32 {
    let off: i32 = ((*sf).x_scale_fp - (1 << REF_SCALE_SHIFT)) * (1 << SUBPEL_BITS - 1);
    let tval: i64 = val as i64 * (*sf).x_scale_fp as i64 + off as i64;
    return (if tval < 0 as i64 {
        -(-tval + ((1 as i64) << 14 - (10 - 4) >> 1) >> 14 - (10 - 4))
    } else {
        tval + ((1 as i64) << 14 - (10 - 4) >> 1) >> 14 - (10 - 4)
    }) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_scaled_y(val: i32, sf: *const scale_factors) -> i32 {
    let off: i32 = ((*sf).y_scale_fp - (1 << REF_SCALE_SHIFT)) * (1 << SUBPEL_BITS - 1);
    let tval: i64 = val as i64 * (*sf).y_scale_fp as i64 + off as i64;
    return (if tval < 0 as i64 {
        -(-tval + ((1 as i64) << 14 - (10 - 4) >> 1) >> 14 - (10 - 4))
    } else {
        tval + ((1 as i64) << 14 - (10 - 4) >> 1) >> 14 - (10 - 4)
    }) as i32;
}
#[inline]
extern "C-unwind" fn av1_unscaled_value(val: i32, sf: *const scale_factors) -> i32 {
    return val * (1 << SCALE_EXTRA_BITS);
}
#[inline]
unsafe extern "C-unwind" fn av1_is_valid_scale(sf: *const scale_factors) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && sf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"sf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/scale.h\0" as *const u8 as *const core::ffi::c_char,
            65 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_is_valid_scale\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*sf).x_scale_fp != REF_INVALID_SCALE && (*sf).y_scale_fp != REF_INVALID_SCALE) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_is_scaled(sf: *const scale_factors) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && sf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"sf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/scale.h\0" as *const u8 as *const core::ffi::c_char,
            71 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"av1_is_scaled\0"))
                .as_ptr(),
        );
    } else {
    };
    return (av1_is_valid_scale(sf) != 0
        && ((*sf).x_scale_fp != REF_NO_SCALE || (*sf).y_scale_fp != REF_NO_SCALE))
        as i32;
}
#[inline]
extern "C-unwind" fn is_comp_ref_allowed(bsize: BLOCK_SIZE) -> i32 {
    return ((if (block_size_wide[bsize as usize] as i32) < block_size_high[bsize as usize] as i32 {
        block_size_wide[bsize as usize] as i32
    } else {
        block_size_high[bsize as usize] as i32
    }) >= 8) as i32;
}
#[inline]
extern "C-unwind" fn is_inter_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= INTER_MODE_START as i32 && (mode as i32) < INTER_MODE_END as i32)
        as i32;
}
#[inline]
extern "C-unwind" fn is_inter_compound_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= COMP_INTER_MODE_START as i32
        && (mode as i32) < COMP_INTER_MODE_END as i32) as i32;
}
#[inline]
extern "C-unwind" fn have_nearmv_in_inter_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 == NEARMV as i32
        || mode as i32 == NEAR_NEARMV as i32
        || mode as i32 == NEAR_NEWMV as i32
        || mode as i32 == NEW_NEARMV as i32) as i32;
}
#[inline]
extern "C-unwind" fn have_newmv_in_inter_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 == NEWMV as i32
        || mode as i32 == NEW_NEWMV as i32
        || mode as i32 == NEAREST_NEWMV as i32
        || mode as i32 == NEW_NEARESTMV as i32
        || mode as i32 == NEAR_NEWMV as i32
        || mode as i32 == NEW_NEARMV as i32) as i32;
}
#[inline]
extern "C-unwind" fn is_masked_compound_type(type_0: COMPOUND_TYPE) -> i32 {
    return (type_0 as i32 == COMPOUND_WEDGE as i32 || type_0 as i32 == COMPOUND_DIFFWTD as i32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_intrabc_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (*mbmi).use_intrabc() as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_inter_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_intrabc_block(mbmi) != 0 || (*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn has_second_ref(mbmi: *const MB_MODE_INFO) -> i32 {
    return ((*mbmi).ref_frame[1] as i32 > INTRA_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn has_uni_comp_refs(mbmi: *const MB_MODE_INFO) -> i32 {
    return (has_second_ref(mbmi) != 0
        && ((*mbmi).ref_frame[0] as i32 >= BWDREF_FRAME as i32) as i32
            ^ ((*mbmi).ref_frame[1] as i32 >= BWDREF_FRAME as i32) as i32
            == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn comp_ref0(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static lut: [MV_REFERENCE_FRAME; 9] = [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[MV_REFERENCE_FRAME; 9]>() as usize)
            .wrapping_div(::core::mem::size_of::<MV_REFERENCE_FRAME>() as usize)
            as i32
            == TOTAL_UNIDIR_COMP_REFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            397 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"comp_ref0\0")).as_ptr(),
        );
    } else {
    };
    return lut[ref_idx as usize];
}
#[inline]
unsafe extern "C-unwind" fn comp_ref1(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static lut: [MV_REFERENCE_FRAME; 9] = [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[MV_REFERENCE_FRAME; 9]>() as usize)
            .wrapping_div(::core::mem::size_of::<MV_REFERENCE_FRAME>() as usize)
            as i32
            == TOTAL_UNIDIR_COMP_REFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            413 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"comp_ref1\0")).as_ptr(),
        );
    } else {
    };
    return lut[ref_idx as usize];
}
#[inline]
unsafe extern "C-unwind" fn is_global_mv_block(
    mbmi: *const MB_MODE_INFO,
    type_0: TransformationType,
) -> i32 {
    let mode: PREDICTION_MODE = (*mbmi).mode;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let block_size_allowed: i32 =
        ((if (block_size_wide[bsize as usize] as i32) < block_size_high[bsize as usize] as i32 {
            block_size_wide[bsize as usize] as i32
        } else {
            block_size_high[bsize as usize] as i32
        }) >= 8) as i32;
    return ((mode as i32 == GLOBALMV as i32 || mode as i32 == GLOBAL_GLOBALMV as i32)
        && type_0 as i32 > TRANSLATION as i32
        && block_size_allowed != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        1
    } else {
        0
    };
}
#[inline]
extern "C-unwind" fn get_sqr_bsize_idx(bsize: BLOCK_SIZE) -> i32 {
    match bsize as i32 {
        0 => return 0,
        3 => return 1,
        6 => return 2,
        9 => return 3,
        12 => return 4,
        15 => return 5,
        _ => return SQR_BLOCK_SIZES,
    };
}
#[inline]
extern "C-unwind" fn get_partition_subsize(
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
) -> BLOCK_SIZE {
    if partition as i32 == PARTITION_INVALID as i32 {
        return BLOCK_INVALID;
    } else {
        let sqr_bsize_idx: i32 = get_sqr_bsize_idx(bsize) as i32;
        return (if sqr_bsize_idx >= SQR_BLOCK_SIZES {
            BLOCK_INVALID as i32
        } else {
            subsize_lookup[partition as usize][sqr_bsize_idx as usize] as i32
        }) as BLOCK_SIZE;
    };
}
#[inline]
extern "C-unwind" fn is_rect_tx(tx_size: TX_SIZE) -> i32 {
    return (tx_size as i32 >= TX_SIZES as i32) as i32;
}
#[inline]
extern "C-unwind" fn block_signals_txsize(bsize: BLOCK_SIZE) -> i32 {
    return (bsize as i32 > BLOCK_4X4 as i32) as i32;
}
#[inline]
extern "C-unwind" fn tx_size_from_tx_mode(bsize: BLOCK_SIZE, tx_mode: TX_MODE) -> TX_SIZE {
    let largest_tx_size: TX_SIZE = tx_mode_to_biggest_tx_size[tx_mode as usize];
    let max_rect_tx_size: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    if bsize as i32 == BLOCK_4X4 as i32 {
        return (if (max_txsize_lookup[bsize as usize] as i32) < largest_tx_size as i32 {
            max_txsize_lookup[bsize as usize] as i32
        } else {
            largest_tx_size as i32
        }) as TX_SIZE;
    }
    if txsize_sqr_map[max_rect_tx_size as usize] as i32 <= largest_tx_size as i32 {
        return max_rect_tx_size;
    } else {
        return largest_tx_size;
    };
}
#[inline]
unsafe extern "C-unwind" fn get_plane_block_size(
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) -> BLOCK_SIZE {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1194 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_x >= 0 && subsampling_x < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_x >= 0 && subsampling_x < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1195 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_y >= 0 && subsampling_y < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_y >= 0 && subsampling_y < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1196 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return av1_ss_size_lookup[bsize as usize][subsampling_x as usize][subsampling_y as usize];
}
#[inline]
unsafe extern "C-unwind" fn av1_get_txb_size_index(
    bsize: BLOCK_SIZE,
    blk_row: i32,
    blk_col: i32,
) -> i32 {
    static tw_w_log2_table: [u8; 22] = [
        0 as u8, 0 as u8, 0 as u8, 0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8,
        3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 0 as u8, 1 as u8, 1 as u8, 2 as u8,
        2 as u8, 3 as u8,
    ];
    static tw_h_log2_table: [u8; 22] = [
        0 as u8, 0 as u8, 0 as u8, 0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8,
        3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 1 as u8, 0 as u8, 2 as u8, 1 as u8,
        3 as u8, 2 as u8,
    ];
    static stride_log2_table: [u8; 22] = [
        0 as u8, 0 as u8, 1 as u8, 1 as u8, 0 as u8, 1 as u8, 1 as u8, 0 as u8, 1 as u8, 1 as u8,
        0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 0 as u8, 1 as u8, 0 as u8, 1 as u8,
        0 as u8, 1 as u8,
    ];
    let index: i32 = ((blk_row >> tw_h_log2_table[bsize as usize] as i32)
        << stride_log2_table[bsize as usize] as i32)
        + (blk_col >> tw_w_log2_table[bsize as usize] as i32);
    if cfg!(debug_assertions) as i32 != 0 && !(index < 16) {
        crate::platform::ferrisma_assert_fail(
            b"index < INTER_TX_SIZE_BUF_LEN\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1225 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_get_txb_size_index\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return index;
}
#[inline]
extern "C-unwind" fn bsize_to_max_depth(bsize: BLOCK_SIZE) -> i32 {
    static bsize_to_max_depth_table: [u8; 22] = [
        0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8,
        2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8,
        2 as u8, 2 as u8,
    ];
    return bsize_to_max_depth_table[bsize as usize] as i32;
}
#[inline]
unsafe extern "C-unwind" fn bsize_to_tx_size_cat(bsize: BLOCK_SIZE) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1350 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"bsize_to_tx_size_cat\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    static bsize_to_tx_size_depth_table: [u8; 22] = [
        0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8, 3 as u8, 3 as u8, 3 as u8,
        4 as u8, 4 as u8, 4 as u8, 4 as u8, 4 as u8, 4 as u8, 2 as u8, 2 as u8, 3 as u8, 3 as u8,
        4 as u8, 4 as u8,
    ];
    let depth: i32 = bsize_to_tx_size_depth_table[bsize as usize] as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(depth <= TX_SIZES as i32 - (TX_4X4 as i32 + 1)) {
        crate::platform::ferrisma_assert_fail(
            b"depth <= MAX_TX_CATS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1355 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"bsize_to_tx_size_cat\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return depth - 1;
}
#[inline]
extern "C-unwind" fn av1_get_adjusted_tx_size(tx_size: TX_SIZE) -> TX_SIZE {
    match tx_size as i32 {
        4 | 12 | 11 => return TX_32X32 as i32 as TX_SIZE,
        18 => return TX_32X16 as i32 as TX_SIZE,
        17 => return TX_16X32 as i32 as TX_SIZE,
        _ => return tx_size,
    };
}
#[inline]
extern "C-unwind" fn is_interintra_allowed_bsize(bsize: BLOCK_SIZE) -> i32 {
    return (bsize as i32 >= BLOCK_8X8 as i32 && bsize as i32 <= BLOCK_32X32 as i32) as i32;
}
#[inline]
extern "C-unwind" fn is_interintra_allowed_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= SINGLE_INTER_MODE_START as i32
        && (mode as i32) < SINGLE_INTER_MODE_END as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_interintra_allowed_ref(rf: *const MV_REFERENCE_FRAME) -> i32 {
    return (*rf.offset(0) as i32 > INTRA_FRAME as i32 && *rf.offset(1) as i32 <= INTRA_FRAME as i32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_interintra_allowed(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_interintra_allowed_bsize((*mbmi).bsize) != 0
        && is_interintra_allowed_mode((*mbmi).mode) != 0
        && is_interintra_allowed_ref(((*mbmi).ref_frame).as_ptr()) != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_vartx_max_txsize(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    if (*xd).lossless[(**((*xd).mi).offset(0)).segment_id() as usize] != 0 {
        return TX_4X4 as i32;
    }
    let max_txsize: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    if plane == 0 {
        return max_txsize as i32;
    }
    return av1_get_adjusted_tx_size(max_txsize) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_motion_variation_allowed_bsize(bsize: BLOCK_SIZE) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1461 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"is_motion_variation_allowed_bsize\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return ((if (block_size_wide[bsize as usize] as i32) < block_size_high[bsize as usize] as i32 {
        block_size_wide[bsize as usize] as i32
    } else {
        block_size_high[bsize as usize] as i32
    }) >= 8) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_motion_variation_allowed_compound(mbmi: *const MB_MODE_INFO) -> i32 {
    return (has_second_ref(mbmi) == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn check_num_overlappable_neighbors(mbmi: *const MB_MODE_INFO) -> i32 {
    return ((*mbmi).overlappable_neighbors as i32 != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn motion_mode_allowed(
    gm_params: *const WarpedMotionParams,
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
    allow_warped_motion: i32,
) -> MOTION_MODE {
    if check_num_overlappable_neighbors(mbmi) == 0 {
        return SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    }
    if (*xd).cur_frame_force_integer_mv == 0 {
        let gm_type: TransformationType = (*gm_params.offset((*mbmi).ref_frame[0] as isize)).wmtype;
        if is_global_mv_block(mbmi, gm_type) != 0 {
            return SIMPLE_TRANSLATION as i32 as MOTION_MODE;
        }
    }
    if is_motion_variation_allowed_bsize((*mbmi).bsize) != 0
        && is_inter_mode((*mbmi).mode) != 0
        && (*mbmi).ref_frame[1] as i32 != INTRA_FRAME as i32
        && is_motion_variation_allowed_compound(mbmi) != 0
    {
        if cfg!(debug_assertions) as i32 != 0 && has_second_ref(mbmi) != 0 {
            crate::platform::ferrisma_assert_fail(
                b"!has_second_ref(mbmi)\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1488 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"motion_mode_allowed\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if (*mbmi).num_proj_ref as i32 >= 1
            && allow_warped_motion != 0
            && (*xd).cur_frame_force_integer_mv == 0
            && av1_is_scaled((*xd).block_ref_scale_factors[0]) == 0
        {
            return WARPED_CAUSAL as i32 as MOTION_MODE;
        }
        return OBMC_CAUSAL as i32 as MOTION_MODE;
    }
    return SIMPLE_TRANSLATION as i32 as MOTION_MODE;
}
#[inline]
unsafe extern "C-unwind" fn av1_allow_palette(
    allow_screen_content_tools: i32,
    sb_type: BLOCK_SIZE,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((sb_type as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"sb_type < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1505 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_allow_palette\0"))
                .as_ptr(),
        );
    } else {
    };
    return (allow_screen_content_tools != 0
        && block_size_wide[sb_type as usize] as i32 <= MAX_PALETTE_BLOCK_WIDTH
        && block_size_high[sb_type as usize] as i32 <= MAX_PALETTE_BLOCK_HEIGHT
        && sb_type as i32 >= BLOCK_8X8 as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_nontrans_global_motion(
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
) -> i32 {
    let mut ref_0: i32 = 0;
    if (*mbmi).mode as i32 != GLOBALMV as i32 && (*mbmi).mode as i32 != GLOBAL_GLOBALMV as i32 {
        return 0;
    }
    if (if (mi_size_wide[(*mbmi).bsize as usize] as i32)
        < mi_size_high[(*mbmi).bsize as usize] as i32
    {
        mi_size_wide[(*mbmi).bsize as usize] as i32
    } else {
        mi_size_high[(*mbmi).bsize as usize] as i32
    }) < 2
    {
        return 0;
    }
    ref_0 = 0;
    while ref_0 < 1 + has_second_ref(mbmi) {
        if (*((*xd).global_motion).offset((*mbmi).ref_frame[ref_0 as usize] as isize)).wmtype as i32
            == TRANSLATION as i32
        {
            return 0;
        }
        ref_0 += 1;
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_map_idx(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> i32 {
    return if ref_frame as i32 >= LAST_FRAME as i32 && ref_frame as i32 <= EXTREF_FRAME as i32 {
        (*cm).remapped_ref_idx[(ref_frame as i32 - LAST_FRAME as i32) as usize]
    } else {
        INVALID_IDX
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_buf(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *mut RefCntBuffer {
    let map_idx: i32 = get_ref_frame_map_idx(cm, ref_frame) as i32;
    return if map_idx != INVALID_IDX {
        (*cm).ref_frame_map[map_idx as usize]
    } else {
        0 as *mut RefCntBuffer
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_scale_factors_const(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *const scale_factors {
    let map_idx: i32 = get_ref_frame_map_idx(cm, ref_frame) as i32;
    return if map_idx != INVALID_IDX {
        &*((*cm).ref_scale_factors).as_ptr().offset(map_idx as isize) as *const scale_factors
    } else {
        0 as *const scale_factors
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_scale_factors(
    cm: *mut AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *mut scale_factors {
    let map_idx: i32 = get_ref_frame_map_idx(cm, ref_frame) as i32;
    return if map_idx != INVALID_IDX {
        &raw mut *((*cm).ref_scale_factors)
            .as_mut_ptr()
            .offset(map_idx as isize) as *mut scale_factors
    } else {
        0 as *mut scale_factors
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
unsafe extern "C-unwind" fn set_entropy_context(
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    num_planes: i32,
) {
    let mut i: i32 = 0;
    let mut row_offset: i32 = mi_row;
    let mut col_offset: i32 = mi_col;
    i = 0;
    while i < num_planes {
        let pd: *mut macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(i as isize) as *mut macroblockd_plane;
        let bsize: BLOCK_SIZE = (**((*xd).mi).offset(0)).bsize;
        if (*pd).subsampling_y != 0 && mi_row & 0x1 != 0 && mi_size_high[bsize as usize] as i32 == 1
        {
            row_offset = mi_row - 1;
        }
        if (*pd).subsampling_x != 0 && mi_col & 0x1 != 0 && mi_size_wide[bsize as usize] as i32 == 1
        {
            col_offset = mi_col - 1;
        }
        let above_idx: i32 = col_offset;
        let left_idx: i32 = row_offset & MAX_MIB_MASK;
        (*pd).above_entropy_context = &raw mut *(*((*xd).above_entropy_context)
            .as_mut_ptr()
            .offset(i as isize))
        .offset((above_idx >> (*pd).subsampling_x) as isize)
            as *mut ENTROPY_CONTEXT;
        (*pd).left_entropy_context =
            &raw mut *(*((*xd).left_entropy_context).as_mut_ptr().offset(i as isize))
                .as_mut_ptr()
                .offset((left_idx >> (*pd).subsampling_y) as isize)
                as *mut ENTROPY_CONTEXT;
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn set_plane_n4(xd: *mut MACROBLOCKD, bw: i32, bh: i32, num_planes: i32) {
    let mut i: i32 = 0;
    i = 0;
    while i < num_planes {
        (*xd).plane[i as usize].width =
            (bw * MI_SIZE >> (*xd).plane[i as usize].subsampling_x) as u8;
        (*xd).plane[i as usize].height =
            (bh * MI_SIZE >> (*xd).plane[i as usize].subsampling_y) as u8;
        (*xd).plane[i as usize].width = (if (*xd).plane[i as usize].width as i32 > 4 {
            (*xd).plane[i as usize].width as i32
        } else {
            4
        }) as u8;
        (*xd).plane[i as usize].height = (if (*xd).plane[i as usize].height as i32 > 4 {
            (*xd).plane[i as usize].height as i32
        } else {
            4
        }) as u8;
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn set_mi_row_col(
    xd: *mut MACROBLOCKD,
    tile: *const TileInfo,
    mi_row: i32,
    bh: i32,
    mi_col: i32,
    bw: i32,
    mi_rows: i32,
    mi_cols: i32,
) {
    (*xd).mb_to_top_edge = -(mi_row * (1 << 2) * 8);
    (*xd).mb_to_bottom_edge = (mi_rows - bh - mi_row) * (1 << 2) * 8;
    (*xd).mb_to_left_edge = -(mi_col * (1 << 2) * 8);
    (*xd).mb_to_right_edge = (mi_cols - bw - mi_col) * (1 << 2) * 8;
    (*xd).mi_row = mi_row;
    (*xd).mi_col = mi_col;
    (*xd).up_available = mi_row > (*tile).mi_row_start;
    let ss_x: i32 = (*xd).plane[1].subsampling_x;
    let ss_y: i32 = (*xd).plane[1].subsampling_y;
    (*xd).left_available = mi_col > (*tile).mi_col_start;
    (*xd).chroma_up_available = (*xd).up_available;
    (*xd).chroma_left_available = (*xd).left_available;
    if ss_x != 0 && bw < mi_size_wide[BLOCK_8X8 as i32 as usize] as i32 {
        (*xd).chroma_left_available = mi_col - 1 > (*tile).mi_col_start;
    }
    if ss_y != 0 && bh < mi_size_high[BLOCK_8X8 as i32 as usize] as i32 {
        (*xd).chroma_up_available = mi_row - 1 > (*tile).mi_row_start;
    }
    if (*xd).up_available {
        (*xd).above_mbmi = *((*xd).mi).offset(-(*xd).mi_stride as isize);
    } else {
        (*xd).above_mbmi = 0 as *mut MB_MODE_INFO;
    }
    if (*xd).left_available {
        (*xd).left_mbmi = *((*xd).mi).offset(-1 as isize);
    } else {
        (*xd).left_mbmi = 0 as *mut MB_MODE_INFO;
    }
    let chroma_ref: i32 = ((mi_row & 0x1 != 0 || bh & 0x1 == 0 || ss_y == 0)
        && (mi_col & 0x1 != 0 || bw & 0x1 == 0 || ss_x == 0)) as i32;
    (*xd).is_chroma_ref = chroma_ref != 0;
    if chroma_ref != 0 {
        let base_mi: *mut *mut MB_MODE_INFO = &raw mut *((*xd).mi)
            .offset((-(mi_row & ss_y) * (*xd).mi_stride - (mi_col & ss_x)) as isize)
            as *mut *mut MB_MODE_INFO;
        let chroma_above_mi: *mut MB_MODE_INFO = if (*xd).chroma_up_available as i32 != 0 {
            *base_mi.offset((-(*xd).mi_stride + ss_x) as isize)
        } else {
            0 as *mut MB_MODE_INFO
        };
        (*xd).chroma_above_mbmi = chroma_above_mi;
        let chroma_left_mi: *mut MB_MODE_INFO = if (*xd).chroma_left_available as i32 != 0 {
            *base_mi.offset((ss_y * (*xd).mi_stride - 1) as isize)
        } else {
            0 as *mut MB_MODE_INFO
        };
        (*xd).chroma_left_mbmi = chroma_left_mi;
    }
    (*xd).height = bh as u8;
    (*xd).width = bw as u8;
    (*xd).is_last_vertical_rect = 0 != 0;
    if ((*xd).width as i32) < (*xd).height as i32 {
        if mi_col + (*xd).width as i32 & (*xd).height as i32 - 1 == 0 {
            (*xd).is_last_vertical_rect = 1 != 0;
        }
    }
    (*xd).is_first_horizontal_rect = 0 != 0;
    if (*xd).width as i32 > (*xd).height as i32 {
        if mi_row & (*xd).width as i32 - 1 == 0 {
            (*xd).is_first_horizontal_rect = 1 != 0;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn update_partition_context(
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    subsize: BLOCK_SIZE,
    bsize: BLOCK_SIZE,
) {
    let above_ctx: *mut PARTITION_CONTEXT = ((*xd).above_partition_context).offset(mi_col as isize);
    let left_ctx: *mut PARTITION_CONTEXT = ((*xd).left_partition_context)
        .as_mut_ptr()
        .offset((mi_row & MAX_MIB_MASK) as isize);
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    memset(
        above_ctx as *mut core::ffi::c_void,
        partition_context_lookup[subsize as usize].above as i32,
        bw as usize,
    );
    memset(
        left_ctx as *mut core::ffi::c_void,
        partition_context_lookup[subsize as usize].left as i32,
        bh as usize,
    );
}
#[inline]
unsafe extern "C-unwind" fn cdf_element_prob(
    cdf: *const aom_cdf_prob,
    element: usize,
) -> aom_cdf_prob {
    if cfg!(debug_assertions) as i32 != 0 && cdf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"cdf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1468 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"cdf_element_prob\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((if element > 0 as usize {
        *cdf.offset(element.wrapping_sub(1 as usize) as isize) as i32
    } else {
        CDF_PROB_TOP
    }) - *cdf.offset(element as isize) as i32) as aom_cdf_prob;
}
#[inline]
unsafe extern "C-unwind" fn partition_gather_horz_alike(
    out: *mut aom_cdf_prob,
    in_0: *const aom_cdf_prob,
    bsize: BLOCK_SIZE,
) {
    *out.offset(0) = CDF_PROB_TOP as aom_cdf_prob;
    let fresh3 = &raw mut *out.offset(0);
    *fresh3 = (*fresh3 as i32 - cdf_element_prob(in_0, PARTITION_HORZ as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh4 = &raw mut *out.offset(0);
    *fresh4 = (*fresh4 as i32 - cdf_element_prob(in_0, PARTITION_SPLIT as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh5 = &raw mut *out.offset(0);
    *fresh5 = (*fresh5 as i32 - cdf_element_prob(in_0, PARTITION_HORZ_A as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh6 = &raw mut *out.offset(0);
    *fresh6 = (*fresh6 as i32 - cdf_element_prob(in_0, PARTITION_HORZ_B as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh7 = &raw mut *out.offset(0);
    *fresh7 = (*fresh7 as i32 - cdf_element_prob(in_0, PARTITION_VERT_A as i32 as usize) as i32)
        as aom_cdf_prob;
    if bsize as i32 != BLOCK_128X128 as i32 {
        let fresh8 = &raw mut *out.offset(0);
        *fresh8 = (*fresh8 as i32 - cdf_element_prob(in_0, PARTITION_HORZ_4 as i32 as usize) as i32)
            as aom_cdf_prob;
    }
    *out.offset(0) = (CDF_PROB_TOP - *out.offset(0) as i32) as aom_cdf_prob;
    *out.offset(1) = (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob;
}
#[inline]
unsafe extern "C-unwind" fn partition_gather_vert_alike(
    out: *mut aom_cdf_prob,
    in_0: *const aom_cdf_prob,
    bsize: BLOCK_SIZE,
) {
    *out.offset(0) = CDF_PROB_TOP as aom_cdf_prob;
    let fresh9 = &raw mut *out.offset(0);
    *fresh9 = (*fresh9 as i32 - cdf_element_prob(in_0, PARTITION_VERT as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh10 = &raw mut *out.offset(0);
    *fresh10 = (*fresh10 as i32 - cdf_element_prob(in_0, PARTITION_SPLIT as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh11 = &raw mut *out.offset(0);
    *fresh11 = (*fresh11 as i32 - cdf_element_prob(in_0, PARTITION_HORZ_A as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh12 = &raw mut *out.offset(0);
    *fresh12 = (*fresh12 as i32 - cdf_element_prob(in_0, PARTITION_VERT_A as i32 as usize) as i32)
        as aom_cdf_prob;
    let fresh13 = &raw mut *out.offset(0);
    *fresh13 = (*fresh13 as i32 - cdf_element_prob(in_0, PARTITION_VERT_B as i32 as usize) as i32)
        as aom_cdf_prob;
    if bsize as i32 != BLOCK_128X128 as i32 {
        let fresh14 = &raw mut *out.offset(0);
        *fresh14 = (*fresh14 as i32
            - cdf_element_prob(in_0, PARTITION_VERT_4 as i32 as usize) as i32)
            as aom_cdf_prob;
    }
    *out.offset(0) = (CDF_PROB_TOP - *out.offset(0) as i32) as aom_cdf_prob;
    *out.offset(1) = (CDF_PROB_TOP - (1 << 15)) as aom_cdf_prob;
}
#[inline]
unsafe extern "C-unwind" fn update_ext_partition_context(
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    subsize: BLOCK_SIZE,
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
) {
    if bsize as i32 >= BLOCK_8X8 as i32 {
        let hbs: i32 = mi_size_wide[bsize as usize] as i32 / 2;
        let bsize2: BLOCK_SIZE =
            get_partition_subsize(bsize, PARTITION_SPLIT as i32 as PARTITION_TYPE);
        let current_block_11: u64;
        match partition as i32 {
            3 => {
                if bsize as i32 != BLOCK_8X8 as i32 {
                    current_block_11 = 0;
                } else {
                    current_block_11 = 1;
                }
            }
            0 | 1 | 2 | 8 | 9 => {
                current_block_11 = 1;
            }
            4 => {
                update_partition_context(xd, mi_row, mi_col, bsize2, subsize);
                update_partition_context(xd, mi_row + hbs, mi_col, subsize, subsize);
                current_block_11 = 0;
            }
            5 => {
                update_partition_context(xd, mi_row, mi_col, subsize, subsize);
                update_partition_context(xd, mi_row + hbs, mi_col, bsize2, subsize);
                current_block_11 = 0;
            }
            6 => {
                update_partition_context(xd, mi_row, mi_col, bsize2, subsize);
                update_partition_context(xd, mi_row, mi_col + hbs, subsize, subsize);
                current_block_11 = 0;
            }
            7 => {
                update_partition_context(xd, mi_row, mi_col, subsize, subsize);
                update_partition_context(xd, mi_row, mi_col + hbs, bsize2, subsize);
                current_block_11 = 0;
            }
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"0 && \"Invalid partition type\"\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                            as *const core::ffi::c_char,
                        1536 as u32,
                        (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                            *b"update_ext_partition_context\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                current_block_11 = 0;
            }
        }
        match current_block_11 {
            1 => {
                update_partition_context(xd, mi_row, mi_col, subsize, bsize);
            }
            _ => {}
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn partition_plane_context(
    xd: *const MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) -> i32 {
    let above_ctx: *const PARTITION_CONTEXT =
        ((*xd).above_partition_context).offset(mi_col as isize);
    let left_ctx: *const PARTITION_CONTEXT = ((*xd).left_partition_context)
        .as_ptr()
        .offset((mi_row & MAX_MIB_MASK) as isize);
    let bsl: i32 = mi_size_wide_log2[bsize as usize] as i32
        - mi_size_wide_log2[BLOCK_8X8 as i32 as usize] as i32;
    let above: i32 = *above_ctx as i32 >> bsl & 1;
    let left: i32 = *left_ctx as i32 >> bsl & 1;
    if cfg!(debug_assertions) as i32 != 0
        && !(mi_size_wide_log2[bsize as usize] as i32 == mi_size_high_log2[bsize as usize] as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_size_wide_log2[bsize] == mi_size_high_log2[bsize]\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1550 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"partition_plane_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(bsl >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"bsl >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1551 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"partition_plane_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return left * 2 + above + bsl * PARTITION_PLOFFSET;
}
#[inline]
extern "C-unwind" fn partition_cdf_length(bsize: BLOCK_SIZE) -> i32 {
    if bsize as i32 <= BLOCK_8X8 as i32 {
        return PARTITION_TYPES as i32;
    } else if bsize as i32 == BLOCK_128X128 as i32 {
        return EXT_PARTITION_TYPES as i32 - 2;
    } else {
        return EXT_PARTITION_TYPES as i32;
    };
}
#[inline]
unsafe extern "C-unwind" fn max_block_wide(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1569 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"max_block_wide\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut max_blocks_wide: i32 = block_size_wide[bsize as usize] as i32;
    if (*xd).mb_to_right_edge < 0 {
        let pd: *const macroblockd_plane =
            &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
        max_blocks_wide += (*xd).mb_to_right_edge >> 3 + (*pd).subsampling_x;
    }
    return max_blocks_wide >> MI_SIZE_LOG2;
}
#[inline]
unsafe extern "C-unwind" fn max_block_high(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    let mut max_blocks_high: i32 = block_size_high[bsize as usize] as i32;
    if (*xd).mb_to_bottom_edge < 0 {
        let pd: *const macroblockd_plane =
            &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
        max_blocks_high += (*xd).mb_to_bottom_edge >> 3 + (*pd).subsampling_y;
    }
    return max_blocks_high >> MI_SIZE_LOG2;
}
#[inline]
unsafe extern "C-unwind" fn set_txfm_ctx(txfm_ctx: *mut TXFM_CONTEXT, txs: u8, len: i32) {
    let mut i: i32 = 0;
    i = 0;
    while i < len {
        *txfm_ctx.offset(i as isize) = txs as TXFM_CONTEXT;
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn set_txfm_ctxs(
    tx_size: TX_SIZE,
    n4_w: i32,
    n4_h: i32,
    skip: i32,
    xd: *const MACROBLOCKD,
) {
    let mut bw: u8 = tx_size_wide[tx_size as usize] as u8;
    let mut bh: u8 = tx_size_high[tx_size as usize] as u8;
    if skip != 0 {
        bw = (n4_w * MI_SIZE) as u8;
        bh = (n4_h * MI_SIZE) as u8;
    }
    set_txfm_ctx((*xd).above_txfm_context, bw, n4_w);
    set_txfm_ctx((*xd).left_txfm_context, bh, n4_h);
}
#[inline]
unsafe extern "C-unwind" fn get_mi_grid_idx(
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    return mi_row * (*mi_params).mi_stride + mi_col;
}
#[inline]
unsafe extern "C-unwind" fn get_alloc_mi_idx(
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let mi_alloc_size_1d: i32 = mi_size_wide[(*mi_params).mi_alloc_bsize as usize] as i32;
    let mi_alloc_row: i32 = mi_row / mi_alloc_size_1d;
    let mi_alloc_col: i32 = mi_col / mi_alloc_size_1d;
    return mi_alloc_row * (*mi_params).mi_alloc_stride + mi_alloc_col;
}
#[inline]
unsafe extern "C-unwind" fn set_mi_offsets(
    mi_params: *const CommonModeInfoParams,
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
) {
    let mi_grid_idx: i32 = get_mi_grid_idx(mi_params, mi_row, mi_col) as i32;
    let mi_alloc_idx: i32 = get_alloc_mi_idx(mi_params, mi_row, mi_col) as i32;
    let fresh15 = &raw mut *((*mi_params).mi_grid_base).offset(mi_grid_idx as isize);
    *fresh15 = &raw mut *((*mi_params).mi_alloc).offset(mi_alloc_idx as isize) as *mut MB_MODE_INFO;
    (*xd).mi = ((*mi_params).mi_grid_base).offset(mi_grid_idx as isize);
    (*xd).tx_type_map = ((*mi_params).tx_type_map).offset(mi_grid_idx as isize) as *mut u8;
    (*xd).tx_type_map_stride = (*mi_params).mi_stride;
}
#[inline]
unsafe extern "C-unwind" fn txfm_partition_update(
    above_ctx: *mut TXFM_CONTEXT,
    left_ctx: *mut TXFM_CONTEXT,
    tx_size: TX_SIZE,
    txb_size: TX_SIZE,
) {
    let bsize: BLOCK_SIZE = txsize_to_bsize[txb_size as usize];
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    let txw: u8 = tx_size_wide[tx_size as usize] as u8;
    let txh: u8 = tx_size_high[tx_size as usize] as u8;
    let mut i: i32 = 0;
    i = 0;
    while i < bh {
        *left_ctx.offset(i as isize) = txh as TXFM_CONTEXT;
        i += 1;
    }
    i = 0;
    while i < bw {
        *above_ctx.offset(i as isize) = txw as TXFM_CONTEXT;
        i += 1;
    }
}
#[inline]
extern "C-unwind" fn get_sqr_tx_size(tx_dim: i32) -> TX_SIZE {
    match tx_dim {
        128 | 64 => return TX_64X64 as i32 as TX_SIZE,
        32 => return TX_32X32 as i32 as TX_SIZE,
        16 => return TX_16X16 as i32 as TX_SIZE,
        8 => return TX_8X8 as i32 as TX_SIZE,
        _ => return TX_4X4 as i32 as TX_SIZE,
    };
}
#[inline]
unsafe extern "C-unwind" fn txfm_partition_context(
    above_ctx: *const TXFM_CONTEXT,
    left_ctx: *const TXFM_CONTEXT,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
) -> i32 {
    let txw: u8 = tx_size_wide[tx_size as usize] as u8;
    let txh: u8 = tx_size_high[tx_size as usize] as u8;
    let above: i32 = ((*above_ctx as i32) < txw as i32) as i32;
    let left: i32 = ((*left_ctx as i32) < txh as i32) as i32;
    let mut category: i32 = (TX_SIZES as i32 - TX_8X8 as i32) * 6 - 3;
    if tx_size as i32 <= TX_4X4 as i32 {
        return 0;
    }
    let max_tx_size: TX_SIZE = get_sqr_tx_size(
        if block_size_wide[bsize as usize] as i32 > block_size_high[bsize as usize] as i32 {
            block_size_wide[bsize as usize] as i32
        } else {
            block_size_high[bsize as usize] as i32
        },
    );
    if max_tx_size as i32 >= TX_8X8 as i32 {
        category = (txsize_sqr_up_map[tx_size as usize] as i32 != max_tx_size as i32
            && max_tx_size as i32 > TX_8X8 as i32) as i32
            + (TX_SIZES as i32 - 1 - max_tx_size as i32) * 2;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(category != (TX_SIZES as i32 - TX_8X8 as i32) * 6 - 3)
    {
        crate::platform::ferrisma_assert_fail(
            b"category != TXFM_PARTITION_CONTEXTS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1769 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"txfm_partition_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return category * 3 + above + left;
}
#[inline]
unsafe extern "C-unwind" fn get_partition(
    cm: *const AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) -> PARTITION_TYPE {
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    if mi_row >= (*mi_params).mi_rows || mi_col >= (*mi_params).mi_cols {
        return PARTITION_INVALID as i32 as PARTITION_TYPE;
    }
    let offset: i32 = mi_row * (*mi_params).mi_stride + mi_col;
    let mi: *mut *mut MB_MODE_INFO = ((*mi_params).mi_grid_base).offset(offset as isize);
    let subsize: BLOCK_SIZE = (**mi.offset(0)).bsize;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1786 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"get_partition\0"))
                .as_ptr(),
        );
    } else {
    };
    if subsize as i32 == bsize as i32 {
        return PARTITION_NONE as i32 as PARTITION_TYPE;
    }
    let bhigh: i32 = mi_size_high[bsize as usize] as i32;
    let bwide: i32 = mi_size_wide[bsize as usize] as i32;
    let sshigh: i32 = mi_size_high[subsize as usize] as i32;
    let sswide: i32 = mi_size_wide[subsize as usize] as i32;
    if bsize as i32 > BLOCK_8X8 as i32
        && (mi_row + bwide / 2) < (*mi_params).mi_rows
        && (mi_col + bhigh / 2) < (*mi_params).mi_cols
    {
        let mbmi_right: *const MB_MODE_INFO = *mi.offset((bwide / 2) as isize);
        let mbmi_below: *const MB_MODE_INFO =
            *mi.offset((bhigh / 2 * (*mi_params).mi_stride) as isize);
        if sswide == bwide {
            if sshigh * 4 == bhigh {
                return PARTITION_HORZ_4 as i32 as PARTITION_TYPE;
            }
            if cfg!(debug_assertions) as i32 != 0 && !(sshigh * 2 == bhigh) {
                crate::platform::ferrisma_assert_fail(
                    b"sshigh * 2 == bhigh\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1807 as u32,
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"get_partition\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if (*mbmi_below).bsize as i32 == subsize as i32 {
                return PARTITION_HORZ as i32 as PARTITION_TYPE;
            } else {
                return PARTITION_HORZ_B as i32 as PARTITION_TYPE;
            }
        } else if sshigh == bhigh {
            if sswide * 4 == bwide {
                return PARTITION_VERT_4 as i32 as PARTITION_TYPE;
            }
            if cfg!(debug_assertions) as i32 != 0 && !(sswide * 2 == bwide) {
                crate::platform::ferrisma_assert_fail(
                    b"sswide * 2 == bwide\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1818 as u32,
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"get_partition\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if (*mbmi_right).bsize as i32 == subsize as i32 {
                return PARTITION_VERT as i32 as PARTITION_TYPE;
            } else {
                return PARTITION_VERT_B as i32 as PARTITION_TYPE;
            }
        } else {
            if sswide * 2 != bwide || sshigh * 2 != bhigh {
                return PARTITION_SPLIT as i32 as PARTITION_TYPE;
            }
            if mi_size_wide[(*mbmi_below).bsize as usize] as i32 == bwide {
                return PARTITION_HORZ_A as i32 as PARTITION_TYPE;
            }
            if mi_size_high[(*mbmi_right).bsize as usize] as i32 == bhigh {
                return PARTITION_VERT_A as i32 as PARTITION_TYPE;
            }
            return PARTITION_SPLIT as i32 as PARTITION_TYPE;
        }
    }
    let vert_split: i32 = (sswide < bwide) as i32;
    let horz_split: i32 = (sshigh < bhigh) as i32;
    let split_idx: i32 = vert_split << 1 | horz_split;
    if cfg!(debug_assertions) as i32 != 0 && !(split_idx != 0) {
        crate::platform::ferrisma_assert_fail(
            b"split_idx != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1843 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"get_partition\0"))
                .as_ptr(),
        );
    } else {
    };
    static base_partitions: [PARTITION_TYPE; 4] = [
        PARTITION_INVALID as i32 as PARTITION_TYPE,
        PARTITION_HORZ as i32 as PARTITION_TYPE,
        PARTITION_VERT as i32 as PARTITION_TYPE,
        PARTITION_SPLIT as i32 as PARTITION_TYPE,
    ];
    return base_partitions[split_idx as usize];
}
#[inline]
unsafe extern "C-unwind" fn av1_allow_intrabc(cm: *const AV1_COMMON) -> i32 {
    return (frame_is_intra_only(cm) != 0
        && (*cm).features.allow_screen_content_tools as i32 != 0
        && (*cm).features.allow_intrabc as i32 != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_relative_dist(oh: *const OrderHintInfo, a: i32, b: i32) -> i32 {
    if (*oh).enable_order_hint == 0 {
        return 0;
    }
    let bits: i32 = (*oh).order_hint_bits_minus_1 + 1;
    if cfg!(debug_assertions) as i32 != 0 && !(bits >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"bits >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.h\0" as *const u8 as *const core::ffi::c_char,
            42 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"get_relative_dist\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(a >= 0 && a < 1 << bits) {
        crate::platform::ferrisma_assert_fail(
            b"a >= 0 && a < (1 << bits)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.h\0" as *const u8 as *const core::ffi::c_char,
            43 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"get_relative_dist\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(b >= 0 && b < 1 << bits) {
        crate::platform::ferrisma_assert_fail(
            b"b >= 0 && b < (1 << bits)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.h\0" as *const u8 as *const core::ffi::c_char,
            44 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"get_relative_dist\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut diff: i32 = a - b;
    let m: i32 = 1 << bits - 1;
    diff = (diff & m - 1) - (diff & m);
    return diff;
}
#[inline]
unsafe extern "C-unwind" fn get_uni_comp_ref_idx(rf: *const MV_REFERENCE_FRAME) -> i8 {
    if *rf.offset(1) as i32 <= INTRA_FRAME as i32 {
        return -1 as i8;
    }
    if (*rf.offset(0) as i32) < BWDREF_FRAME as i32 && *rf.offset(1) as i32 >= BWDREF_FRAME as i32 {
        return -1 as i8;
    }
    let mut ref_idx: i8 = 0 as i8;
    while (ref_idx as i32) < TOTAL_UNIDIR_COMP_REFS as i32 {
        if *rf.offset(0) as i32 == comp_ref0(ref_idx as i32) as i32
            && *rf.offset(1) as i32 == comp_ref1(ref_idx as i32) as i32
        {
            return ref_idx;
        }
        ref_idx += 1;
    }
    return -1 as i8;
}
#[inline]
unsafe extern "C-unwind" fn av1_ref_frame_type(rf: *const MV_REFERENCE_FRAME) -> i8 {
    if *rf.offset(1) as i32 > INTRA_FRAME as i32 {
        let uni_comp_ref_idx: i8 = get_uni_comp_ref_idx(rf) as i8;
        if uni_comp_ref_idx as i32 >= 0 {
            if cfg!(debug_assertions) as i32 != 0
                && !((REF_FRAMES as i32
                    + FWD_REFS as i32 * BWD_REFS as i32
                    + uni_comp_ref_idx as i32)
                    < REF_FRAMES as i32
                        + (FWD_REFS as i32 * BWD_REFS as i32 + TOTAL_UNIDIR_COMP_REFS as i32))
            {
                crate::platform::ferrisma_assert_fail(
                    b"(REF_FRAMES + FWD_REFS * BWD_REFS + uni_comp_ref_idx) < MODE_CTX_REF_FRAMES\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/mvref_common.h\0" as *const u8
                        as *const core::ffi::c_char,
                    118 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"av1_ref_frame_type\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return (REF_FRAMES as i32 + FWD_REFS as i32 * BWD_REFS as i32 + uni_comp_ref_idx as i32)
                as i8;
        } else {
            return (REF_FRAMES as i32
                + (*rf.offset(0) as i32 - LAST_FRAME as i32)
                + (*rf.offset(1) as i32 - BWDREF_FRAME as i32) * FWD_REFS as i32)
                as i8;
        }
    }
    return *rf.offset(0);
}
static compound_mode_ctx_map: [[u16; 5]; 3] = [[0, 1, 1, 1, 1], [1, 2, 3, 4, 4], [4, 4, 5, 6, 7]];
#[inline]
unsafe extern "C-unwind" fn av1_mode_context_analyzer(
    mode_context: *const i16,
    rf: *const MV_REFERENCE_FRAME,
) -> i16 {
    let ref_frame: i8 = av1_ref_frame_type(rf) as i8;
    if *rf.offset(1) as i32 <= INTRA_FRAME as i32 {
        return *mode_context.offset(ref_frame as isize);
    }
    let newmv_ctx: i16 = (*mode_context.offset(ref_frame as isize) as i32 & NEWMV_CTX_MASK) as i16;
    let refmv_ctx: i16 =
        (*mode_context.offset(ref_frame as isize) as i32 >> REFMV_OFFSET & REFMV_CTX_MASK) as i16;
    let comp_ctx: i16 =
        compound_mode_ctx_map[(refmv_ctx as i32 >> 1) as usize][(if (newmv_ctx as i32) < 5 - 1 {
            newmv_ctx as i32
        } else {
            5 - 1
        }) as usize] as i16;
    return comp_ctx;
}
#[inline]
unsafe extern "C-unwind" fn av1_drl_ctx(ref_mv_weight: *const u16, ref_idx: i32) -> u8 {
    if *ref_mv_weight.offset(ref_idx as isize) as i32 >= REF_CAT_LEVEL
        && *ref_mv_weight.offset((ref_idx + 1) as isize) as i32 >= REF_CAT_LEVEL
    {
        return 0 as u8;
    }
    if *ref_mv_weight.offset(ref_idx as isize) as i32 >= REF_CAT_LEVEL
        && (*ref_mv_weight.offset((ref_idx + 1) as isize) as i32) < REF_CAT_LEVEL
    {
        return 1 as u8;
    }
    if (*ref_mv_weight.offset(ref_idx as isize) as i32) < REF_CAT_LEVEL
        && (*ref_mv_weight.offset((ref_idx + 1) as isize) as i32) < REF_CAT_LEVEL
    {
        return 2 as u8;
    }
    return 0 as u8;
}
#[inline]
unsafe extern "C-unwind" fn av1_collect_neighbors_ref_counts(xd: *mut MACROBLOCKD) {
    memset(
        &raw mut (*xd).neighbors_ref_counts as *mut [u8; 8] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[u8; 8]>() as usize,
    );
    let ref_counts: *mut u8 = ((*xd).neighbors_ref_counts).as_mut_ptr();
    let above_mbmi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mbmi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let above_in_image: i32 = (*xd).up_available as i32;
    let left_in_image: i32 = (*xd).left_available as i32;
    if above_in_image != 0 && is_inter_block(above_mbmi) != 0 {
        let fresh16 = &raw mut *ref_counts.offset((*above_mbmi).ref_frame[0] as isize);
        *fresh16 = (*fresh16).wrapping_add(1);
        if has_second_ref(above_mbmi) != 0 {
            let fresh17 = &raw mut *ref_counts.offset((*above_mbmi).ref_frame[1] as isize);
            *fresh17 = (*fresh17).wrapping_add(1);
        }
    }
    if left_in_image != 0 && is_inter_block(left_mbmi) != 0 {
        let fresh18 = &raw mut *ref_counts.offset((*left_mbmi).ref_frame[0] as isize);
        *fresh18 = (*fresh18).wrapping_add(1);
        if has_second_ref(left_mbmi) != 0 {
            let fresh19 = &raw mut *ref_counts.offset((*left_mbmi).ref_frame[1] as isize);
            *fresh19 = (*fresh19).wrapping_add(1);
        }
    }
}
#[inline]
extern "C-unwind" fn is_rect_tx_allowed_bsize(bsize: BLOCK_SIZE) -> i32 {
    static LUT: [core::ffi::c_char; 22] = [
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        0 as core::ffi::c_char,
        0 as core::ffi::c_char,
        0 as core::ffi::c_char,
        0 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
        1 as core::ffi::c_char,
    ];
    return LUT[bsize as usize] as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_rect_tx_allowed(
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
) -> i32 {
    return (is_rect_tx_allowed_bsize((*mbmi).bsize) != 0
        && (*xd).lossless[(*mbmi).segment_id() as usize] == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn tx_size_to_depth(tx_size: TX_SIZE, bsize: BLOCK_SIZE) -> i32 {
    let mut ctx_size: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    let mut depth: i32 = 0;
    while tx_size as i32 != ctx_size as i32 {
        depth += 1;
        ctx_size = sub_tx_size_map[ctx_size as usize];
        if cfg!(debug_assertions) as i32 != 0 && !(depth <= 2) {
            crate::platform::ferrisma_assert_fail(
                b"depth <= MAX_TX_DEPTH\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/block.h\0" as *const u8 as *const core::ffi::c_char,
                1527 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"tx_size_to_depth\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    return depth;
}
#[inline]
extern "C-unwind" fn cyclic_refresh_segment_id_boosted(segment_id: i32) -> i32 {
    return (segment_id == CR_SEGMENT_ID_BOOST1 || segment_id == CR_SEGMENT_ID_BOOST2) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_cost_symbol(mut p15: aom_cdf_prob) -> i32 {
    p15 = clamp(p15 as i32, 1, CDF_PROB_TOP - 1) as aom_cdf_prob;
    if cfg!(debug_assertions) as i32 != 0 && !(0 < p15 as i32 && (p15 as i32) < 1 << 15) {
        crate::platform::ferrisma_assert_fail(
            b"0 < p15 && p15 < CDF_PROB_TOP\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cost.h\0" as *const u8 as *const core::ffi::c_char,
            37 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"av1_cost_symbol\0"))
                .as_ptr(),
        );
    } else {
    };
    let shift: i32 = CDF_PROB_BITS - 1 - get_msb(p15 as u32) as i32;
    let prob: i32 = get_prob(((p15 as i32) << shift) as u32, CDF_PROB_TOP as u32) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(prob >= 128) {
        crate::platform::ferrisma_assert_fail(
            b"prob >= 128\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cost.h\0" as *const u8 as *const core::ffi::c_char,
            40 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"av1_cost_symbol\0"))
                .as_ptr(),
        );
    } else {
    };
    return av1_prob_cost[(prob - 128) as usize] as i32 + shift * (1 << AV1_PROB_COST_SHIFT);
}
#[inline]
unsafe extern "C-unwind" fn av1_init_rd_stats(rd_stats: *mut RD_STATS) {
    (*rd_stats).rate = 0;
    (*rd_stats).dist = 0 as i64;
    (*rd_stats).rdcost = 0 as i64;
    (*rd_stats).sse = 0 as i64;
    (*rd_stats).skip_txfm = 1 as u8;
    (*rd_stats).zero_rate = 0;
}
#[inline]
unsafe extern "C-unwind" fn av1_invalid_rd_stats(rd_stats: *mut RD_STATS) {
    (*rd_stats).rate = i32::MAX;
    (*rd_stats).dist = i64::MAX as i64;
    (*rd_stats).rdcost = i64::MAX as i64;
    (*rd_stats).sse = i64::MAX as i64;
    (*rd_stats).skip_txfm = 0 as u8;
    (*rd_stats).zero_rate = 0;
}
#[inline]
unsafe extern "C-unwind" fn av1_calculate_rd_cost(mult: i32, rate: i32, dist: i64) -> i64 {
    if cfg!(debug_assertions) as i32 != 0 && !(mult >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"mult >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rd.h\0" as *const u8 as *const core::ffi::c_char,
            220 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_calculate_rd_cost\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if rate >= 0 {
        return (rate as i64 * mult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + dist * (1 << RDDIV_BITS) as i64;
    }
    return dist * (1 << RDDIV_BITS) as i64
        - (-rate as i64 * mult as i64 + (1 << 9 >> 1) as i64 >> 9);
}
#[inline]
unsafe extern "C-unwind" fn av1_rd_cost_update(mult: i32, rd_cost: *mut RD_STATS) {
    if (*rd_cost).rate < i32::MAX
        && (*rd_cost).dist < i64::MAX as i64
        && (*rd_cost).rdcost < i64::MAX as i64
    {
        (*rd_cost).rdcost = av1_calculate_rd_cost(mult, (*rd_cost).rate, (*rd_cost).dist);
    } else {
        av1_invalid_rd_stats(rd_cost);
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_rd_stats_subtraction(
    mult: i32,
    left: *const RD_STATS,
    right: *const RD_STATS,
    result: *mut RD_STATS,
) {
    if (*left).rate == i32::MAX
        || (*right).rate == i32::MAX
        || (*left).dist == i64::MAX as i64
        || (*right).dist == i64::MAX as i64
        || (*left).rdcost == i64::MAX as i64
        || (*right).rdcost == i64::MAX as i64
    {
        av1_invalid_rd_stats(result);
    } else {
        (*result).rate = (*left).rate - (*right).rate;
        (*result).dist = (*left).dist - (*right).dist;
        (*result).rdcost = av1_calculate_rd_cost(mult, (*result).rate, (*result).dist);
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_set_error_per_bit(errorperbit: *mut i32, rdmult: i32) {
    *errorperbit = if rdmult >> 6 > 1 { rdmult >> 6 } else { 1 };
}
#[inline]
unsafe extern "C-unwind" fn get_rd_opt_coeff_thresh(
    coeff_opt_threshold: *const [u32; 2],
    txfm_params: *mut TxfmSearchParams,
    enable_winner_mode_for_coeff_opt: i32,
    is_winner_mode: i32,
) {
    if enable_winner_mode_for_coeff_opt == 0 {
        (*txfm_params).coeff_opt_thresholds[0] =
            (*coeff_opt_threshold.offset(DEFAULT_EVAL as i32 as isize))[0] as u32;
        (*txfm_params).coeff_opt_thresholds[1] =
            (*coeff_opt_threshold.offset(DEFAULT_EVAL as i32 as isize))[1] as u32;
        return;
    }
    if is_winner_mode != 0 {
        (*txfm_params).coeff_opt_thresholds[0] =
            (*coeff_opt_threshold.offset(WINNER_MODE_EVAL as i32 as isize))[0] as u32;
        (*txfm_params).coeff_opt_thresholds[1] =
            (*coeff_opt_threshold.offset(WINNER_MODE_EVAL as i32 as isize))[1] as u32;
    } else {
        (*txfm_params).coeff_opt_thresholds[0] =
            (*coeff_opt_threshold.offset(MODE_EVAL as i32 as isize))[0] as u32;
        (*txfm_params).coeff_opt_thresholds[1] =
            (*coeff_opt_threshold.offset(MODE_EVAL as i32 as isize))[1] as u32;
    };
}
#[inline]
unsafe extern "C-unwind" fn reset_mb_rd_record(mb_rd_record: *mut MB_RD_RECORD) {
    if mb_rd_record.is_null() {
        return;
    }
    (*mb_rd_record).index_start = 0;
    (*mb_rd_record).num = (*mb_rd_record).index_start;
}
#[inline]
unsafe extern "C-unwind" fn av1_set_mv_row_limits(
    mi_params: *const CommonModeInfoParams,
    mv_limits: *mut FullMvLimits,
    mi_row: i32,
    mi_height: i32,
    border: i32,
) {
    let min1: i32 = -(mi_row * MI_SIZE + border - 2 * AOM_INTERP_EXTEND);
    let min2: i32 = -((mi_row + mi_height) * MI_SIZE + 2 * AOM_INTERP_EXTEND);
    (*mv_limits).row_min = if min1 > min2 { min1 } else { min2 };
    let max1: i32 =
        ((*mi_params).mi_rows - mi_row - mi_height) * MI_SIZE + border - 2 * AOM_INTERP_EXTEND;
    let max2: i32 = ((*mi_params).mi_rows - mi_row) * MI_SIZE + 2 * AOM_INTERP_EXTEND;
    (*mv_limits).row_max = if max1 < max2 { max1 } else { max2 };
}
#[inline]
unsafe extern "C-unwind" fn av1_set_mv_col_limits(
    mi_params: *const CommonModeInfoParams,
    mv_limits: *mut FullMvLimits,
    mi_col: i32,
    mi_width: i32,
    border: i32,
) {
    let min1: i32 = -(mi_col * MI_SIZE + border - 2 * AOM_INTERP_EXTEND);
    let min2: i32 = -((mi_col + mi_width) * MI_SIZE + 2 * AOM_INTERP_EXTEND);
    (*mv_limits).col_min = if min1 > min2 { min1 } else { min2 };
    let max1: i32 =
        ((*mi_params).mi_cols - mi_col - mi_width) * MI_SIZE + border - 2 * AOM_INTERP_EXTEND;
    let max2: i32 = ((*mi_params).mi_cols - mi_col) * MI_SIZE + 2 * AOM_INTERP_EXTEND;
    (*mv_limits).col_max = if max1 < max2 { max1 } else { max2 };
}
#[inline]
unsafe extern "C-unwind" fn av1_set_mv_limits(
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
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_yv12_buf(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *const YV12_BUFFER_CONFIG {
    let buf: *const RefCntBuffer = get_ref_frame_buf(cm, ref_frame);
    return if !buf.is_null() {
        &(*buf).buf
    } else {
        0 as *const YV12_BUFFER_CONFIG
    };
}
#[inline]
unsafe extern "C-unwind" fn is_stat_consumption_stage_twopass(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).oxcf.pass as u32 >= AOM_RC_SECOND_PASS as i32 as u32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_consumption_stage(cpi: *const AV1_COMP) -> i32 {
    return (is_stat_consumption_stage_twopass(cpi) != 0
        || (*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
            && (*cpi).compressor_stage as i32 == ENCODE_STAGE as i32
            && (*(*cpi).ppi).lap_enabled != 0
            && (*cpi).oxcf.mode as i32 != REALTIME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_one_pass_rt_lag_params(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
        && (*cpi).oxcf.gf_cfg.lag_in_frames > 0
        && (*cpi).oxcf.mode as i32 == REALTIME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn set_ref_ptrs(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    ref0: MV_REFERENCE_FRAME,
    ref1: MV_REFERENCE_FRAME,
) {
    (*xd).block_ref_scale_factors[0] = get_ref_scale_factors_const(
        cm,
        (if ref0 as i32 >= LAST_FRAME as i32 {
            ref0 as i32
        } else {
            1
        }) as MV_REFERENCE_FRAME,
    );
    (*xd).block_ref_scale_factors[1] = get_ref_scale_factors_const(
        cm,
        (if ref1 as i32 >= LAST_FRAME as i32 {
            ref1 as i32
        } else {
            1
        }) as MV_REFERENCE_FRAME,
    );
}
#[inline]
extern "C-unwind" fn get_mi_ext_idx(
    mi_row: i32,
    mi_col: i32,
    mi_alloc_bsize: BLOCK_SIZE,
    mbmi_ext_stride: i32,
) -> i32 {
    let mi_ext_size_1d: i32 = mi_size_wide[mi_alloc_bsize as usize] as i32;
    let mi_ext_row: i32 = mi_row / mi_ext_size_1d;
    let mi_ext_col: i32 = mi_col / mi_ext_size_1d;
    return mi_ext_row * mbmi_ext_stride + mi_ext_col;
}
#[inline]
unsafe extern "C-unwind" fn set_pixels_to_frame_edge(
    x: *mut MACROBLOCK,
    bw: i32,
    bh: i32,
    mi_col: i32,
    mi_row: i32,
    mi_cols: i32,
    mi_rows: i32,
    frame_width: i32,
    frame_height: i32,
    do_border_pad: bool,
) {
    let boundary_frame_width: i32 = if do_border_pad as i32 != 0 {
        frame_width
    } else {
        mi_cols << MI_SIZE_LOG2
    };
    let boundary_frame_height: i32 = if do_border_pad as i32 != 0 {
        frame_height
    } else {
        mi_rows << MI_SIZE_LOG2
    };
    (*x).pix_to_bottom_edge = boundary_frame_height - (mi_row + bh << MI_SIZE_LOG2);
    (*x).pix_to_right_edge = boundary_frame_width - (mi_col + bw << MI_SIZE_LOG2);
}
#[inline]
unsafe extern "C-unwind" fn set_mode_info_offsets(
    mi_params: *const CommonModeInfoParams,
    mbmi_ext_info: *const MBMIExtFrameBufferInfo,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
) {
    set_mi_offsets(mi_params, xd, mi_row, mi_col);
    let ext_idx: i32 = get_mi_ext_idx(
        mi_row,
        mi_col,
        (*mi_params).mi_alloc_bsize,
        (*mbmi_ext_info).stride,
    ) as i32;
    (*x).mbmi_ext_frame = ((*mbmi_ext_info).frame_base).offset(ext_idx as isize);
}
static av1_ref_frame_flag_list: [u8; 8] = [
    0,
    AOM_LAST_FLAG as i32 as u8,
    AOM_LAST2_FLAG as i32 as u8,
    AOM_LAST3_FLAG as i32 as u8,
    AOM_GOLD_FLAG as i32 as u8,
    AOM_BWD_FLAG as i32 as u8,
    AOM_ALT2_FLAG as i32 as u8,
    AOM_ALT_FLAG as i32 as u8,
];
#[inline]
unsafe extern "C-unwind" fn warped_motion_update_num_proj_ref(
    cpi: *const AV1_COMP,
    mi: *const MB_MODE_INFO,
) -> i32 {
    return ((*cpi).oxcf.motion_mode_cfg.allow_warped_motion as i32 != 0
        && is_inter_block(mi) != 0
        && (*mi).skip_mode() == 0
        && is_motion_variation_allowed_bsize((*mi).bsize) != 0
        && has_second_ref(mi) == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_interinter_compound_used(
    type_0: COMPOUND_TYPE,
    sb_type: BLOCK_SIZE,
) -> i32 {
    let comp_allowed: i32 = is_comp_ref_allowed(sb_type) as i32;
    match type_0 as i32 {
        0 | 1 | 3 => return comp_allowed,
        2 => {
            return (comp_allowed != 0 && av1_wedge_params_lookup[sb_type as usize].wedge_types > 0)
                as i32;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/reconinter.h\0" as *const u8
                        as *const core::ffi::c_char,
                    313 as u32,
                    (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                        *b"is_interinter_compound_used\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return 0;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn is_any_masked_compound_used(sb_type: BLOCK_SIZE) -> i32 {
    let mut comp_type: COMPOUND_TYPE = 0;
    let mut i: i32 = 0;
    if is_comp_ref_allowed(sb_type) == 0 {
        return 0;
    }
    i = 0;
    while i < COMPOUND_TYPES as i32 {
        comp_type = i as COMPOUND_TYPE;
        if is_masked_compound_type(comp_type) != 0
            && is_interinter_compound_used(comp_type, sb_type) != 0
        {
            return 1;
        }
        i += 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn av1_is_wedge_used(sb_type: BLOCK_SIZE) -> i32 {
    return (av1_wedge_params_lookup[sb_type as usize].wedge_types > 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn scaled_buffer_offset(
    x_offset: i32,
    y_offset: i32,
    stride: i32,
    sf: *const scale_factors,
) -> i64 {
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    if sf.is_null() {
        x = x_offset;
        y = y_offset;
    } else if av1_is_scaled(sf) != 0 {
        x = av1_scaled_x(x_offset, sf) >> SCALE_EXTRA_BITS;
        y = av1_scaled_y(y_offset, sf) >> SCALE_EXTRA_BITS;
    } else {
        x = av1_unscaled_value(x_offset, sf) >> SCALE_EXTRA_BITS;
        y = av1_unscaled_value(y_offset, sf) >> SCALE_EXTRA_BITS;
    }
    return y as i64 * stride as i64 + x as i64;
}
#[inline]
unsafe extern "C-unwind" fn setup_pred_plane(
    dst: *mut buf_2d,
    bsize: BLOCK_SIZE,
    src: *mut u8,
    width: i32,
    height: i32,
    stride: i32,
    mut mi_row: i32,
    mut mi_col: i32,
    scale: *const scale_factors,
    subsampling_x: i32,
    subsampling_y: i32,
) {
    if subsampling_y != 0 && mi_row & 0x1 != 0 && mi_size_high[bsize as usize] as i32 == 1 {
        mi_row -= 1;
    }
    if subsampling_x != 0 && mi_col & 0x1 != 0 && mi_size_wide[bsize as usize] as i32 == 1 {
        mi_col -= 1;
    }
    let x: i32 = MI_SIZE * mi_col >> subsampling_x;
    let y: i32 = MI_SIZE * mi_row >> subsampling_y;
    (*dst).buf = src.offset(scaled_buffer_offset(x, y, stride, scale) as isize);
    (*dst).buf0 = src;
    (*dst).width = width;
    (*dst).height = height;
    (*dst).stride = stride;
}
#[inline]
unsafe extern "C-unwind" fn av1_is_interp_needed(xd: *const MACROBLOCKD) -> i32 {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    if (*mbmi).skip_mode() != 0 {
        return 0;
    }
    if (*mbmi).motion_mode as i32 == WARPED_CAUSAL as i32 {
        return 0;
    }
    if is_nontrans_global_motion(xd, *((*xd).mi).offset(0)) != 0 {
        return 0;
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn is_cfl_allowed(xd: *const MACROBLOCKD) -> CFL_ALLOWED_TYPE {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.h\0" as *const u8 as *const core::ffi::c_char,
            22 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"is_cfl_allowed\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*xd).lossless[(*mbmi).segment_id() as usize] != 0 {
        let ssx: i32 = (*xd).plane[AOM_PLANE_U as usize].subsampling_x;
        let ssy: i32 = (*xd).plane[AOM_PLANE_U as usize].subsampling_y;
        let plane_bsize: i32 = get_plane_block_size(bsize, ssx, ssy) as i32;
        return (plane_bsize == BLOCK_4X4 as i32) as i32 as CFL_ALLOWED_TYPE;
    }
    return (block_size_wide[bsize as usize] as i32 <= 32
        && block_size_high[bsize as usize] as i32 <= 32) as i32 as CFL_ALLOWED_TYPE;
}
#[inline]
unsafe extern "C-unwind" fn store_cfl_required(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
) -> CFL_ALLOWED_TYPE {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    if (*(*cm).seq_params).monochrome != 0 {
        return CFL_DISALLOWED as i32 as CFL_ALLOWED_TYPE;
    }
    if !(*xd).is_chroma_ref {
        return CFL_ALLOWED as i32 as CFL_ALLOWED_TYPE;
    }
    return (is_inter_block(mbmi) == 0 && (*mbmi).uv_mode as i32 == UV_CFL_PRED as i32) as i32
        as CFL_ALLOWED_TYPE;
}
#[inline]
unsafe extern "C-unwind" fn get_segment_id(
    mi_params: *const CommonModeInfoParams,
    segment_ids: *const u8,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> u8 {
    let mi_offset: i32 = mi_row * (*mi_params).mi_cols + mi_col;
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    let xmis: i32 = if (*mi_params).mi_cols - mi_col < bw {
        (*mi_params).mi_cols - mi_col
    } else {
        bw
    };
    let ymis: i32 = if (*mi_params).mi_rows - mi_row < bh {
        (*mi_params).mi_rows - mi_row
    } else {
        bh
    };
    let seg_stride: i32 = (*mi_params).mi_cols;
    let mut segment_id: u8 = MAX_SEGMENTS as u8;
    let mut y: i32 = 0;
    while y < ymis {
        let mut x: i32 = 0;
        while x < xmis {
            segment_id = (if (segment_id as i32)
                < *segment_ids.offset((mi_offset + y * seg_stride + x) as isize) as i32
            {
                segment_id as i32
            } else {
                *segment_ids.offset((mi_offset + y * seg_stride + x) as isize) as i32
            }) as u8;
            x += 1;
        }
        y += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !((segment_id as i32) < 8) {
        crate::platform::ferrisma_assert_fail(
            b"segment_id < MAX_SEGMENTS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.h\0" as *const u8 as *const core::ffi::c_char,
            44 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"get_segment_id\0"))
                .as_ptr(),
        );
    } else {
    };
    return segment_id;
}
#[inline]
unsafe extern "C-unwind" fn get_comp_index_context(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
) -> i32 {
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let bck_buf: *const RefCntBuffer = get_ref_frame_buf(cm, (*mbmi).ref_frame[0]);
    let fwd_buf: *const RefCntBuffer = get_ref_frame_buf(cm, (*mbmi).ref_frame[1]);
    let mut bck_frame_index: i32 = 0;
    let mut fwd_frame_index: i32 = 0;
    let cur_frame_index: i32 = (*(*cm).cur_frame).order_hint as i32;
    if !bck_buf.is_null() {
        bck_frame_index = (*bck_buf).order_hint as i32;
    }
    if !fwd_buf.is_null() {
        fwd_frame_index = (*fwd_buf).order_hint as i32;
    }
    let fwd: i32 = abs(get_relative_dist(
        &raw mut (*(*cm).seq_params).order_hint_info,
        fwd_frame_index,
        cur_frame_index,
    ));
    let bck: i32 = abs(get_relative_dist(
        &raw mut (*(*cm).seq_params).order_hint_info,
        cur_frame_index,
        bck_frame_index,
    ));
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let mut above_ctx: i32 = 0;
    let mut left_ctx: i32 = 0;
    let offset: i32 = (fwd == bck) as i32;
    if !above_mi.is_null() {
        if has_second_ref(above_mi) != 0 {
            above_ctx = (*above_mi).compound_idx() as i32;
        } else if (*above_mi).ref_frame[0] as i32 == ALTREF_FRAME as i32 {
            above_ctx = 1;
        }
    }
    if !left_mi.is_null() {
        if has_second_ref(left_mi) != 0 {
            left_ctx = (*left_mi).compound_idx() as i32;
        } else if (*left_mi).ref_frame[0] as i32 == ALTREF_FRAME as i32 {
            left_ctx = 1;
        }
    }
    return above_ctx + left_ctx + 3 * offset;
}
#[inline]
unsafe extern "C-unwind" fn get_comp_group_idx_context(xd: *const MACROBLOCKD) -> i32 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let mut above_ctx: i32 = 0;
    let mut left_ctx: i32 = 0;
    if !above_mi.is_null() {
        if has_second_ref(above_mi) != 0 {
            above_ctx = (*above_mi).comp_group_idx() as i32;
        } else if (*above_mi).ref_frame[0] as i32 == ALTREF_FRAME as i32 {
            above_ctx = 3;
        }
    }
    if !left_mi.is_null() {
        if has_second_ref(left_mi) != 0 {
            left_ctx = (*left_mi).comp_group_idx() as i32;
        } else if (*left_mi).ref_frame[0] as i32 == ALTREF_FRAME as i32 {
            left_ctx = 3;
        }
    }
    return if 5 < above_ctx + left_ctx {
        5
    } else {
        above_ctx + left_ctx
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_get_skip_mode_context(xd: *const MACROBLOCKD) -> i32 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let above_skip_mode: i32 = if !above_mi.is_null() {
        (*above_mi).skip_mode() as i32
    } else {
        0
    };
    let left_skip_mode: i32 = if !left_mi.is_null() {
        (*left_mi).skip_mode() as i32
    } else {
        0
    };
    return above_skip_mode + left_skip_mode;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_skip_txfm_context(xd: *const MACROBLOCKD) -> i32 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let above_skip_txfm: i32 = if !above_mi.is_null() {
        (*above_mi).skip_txfm as i32
    } else {
        0
    };
    let left_skip_txfm: i32 = if !left_mi.is_null() {
        (*left_mi).skip_txfm as i32
    } else {
        0
    };
    return above_skip_txfm + left_skip_txfm;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_reference_mode_cdf(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).comp_inter_cdf[av1_get_reference_mode_context(xd) as usize])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_comp_reference_type_cdf(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_comp_reference_type_context(xd) as i32;
    return ((*(*xd).tile_ctx).comp_ref_type_cdf[pred_context as usize]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_uni_comp_ref_p(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_uni_comp_ref_p(xd) as i32;
    return ((*(*xd).tile_ctx).uni_comp_ref_cdf[pred_context as usize][0]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_uni_comp_ref_p1(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_uni_comp_ref_p1(xd) as i32;
    return ((*(*xd).tile_ctx).uni_comp_ref_cdf[pred_context as usize][1]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_uni_comp_ref_p2(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_uni_comp_ref_p2(xd) as i32;
    return ((*(*xd).tile_ctx).uni_comp_ref_cdf[pred_context as usize][2]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_ref_p(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_comp_ref_p(xd) as i32;
    return ((*(*xd).tile_ctx).comp_ref_cdf[pred_context as usize][0]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_ref_p1(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_comp_ref_p1(xd) as i32;
    return ((*(*xd).tile_ctx).comp_ref_cdf[pred_context as usize][1]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_ref_p2(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_comp_ref_p2(xd) as i32;
    return ((*(*xd).tile_ctx).comp_ref_cdf[pred_context as usize][2]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_bwdref_p(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_comp_bwdref_p(xd) as i32;
    return ((*(*xd).tile_ctx).comp_bwdref_cdf[pred_context as usize][0]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_bwdref_p1(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_comp_bwdref_p1(xd) as i32;
    return ((*(*xd).tile_ctx).comp_bwdref_cdf[pred_context as usize][1]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p1(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).single_ref_cdf[av1_get_pred_context_single_ref_p1(xd) as usize][0])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p2(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).single_ref_cdf[av1_get_pred_context_single_ref_p2(xd) as usize][1])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p3(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).single_ref_cdf[av1_get_pred_context_single_ref_p3(xd) as usize][2])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p4(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).single_ref_cdf[av1_get_pred_context_single_ref_p4(xd) as usize][3])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p5(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).single_ref_cdf[av1_get_pred_context_single_ref_p5(xd) as usize][4])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p6(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).single_ref_cdf[av1_get_pred_context_single_ref_p6(xd) as usize][5])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn get_tx_size_context(xd: *const MACROBLOCKD) -> i32 {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let above_mbmi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mbmi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let max_tx_size: TX_SIZE = max_txsize_rect_lookup[(*mbmi).bsize as usize];
    let max_tx_wide: i32 = tx_size_wide[max_tx_size as usize];
    let max_tx_high: i32 = tx_size_high[max_tx_size as usize];
    let has_above: i32 = (*xd).up_available as i32;
    let has_left: i32 = (*xd).left_available as i32;
    let mut above: i32 = (*((*xd).above_txfm_context).offset(0) as i32 >= max_tx_wide) as i32;
    let mut left: i32 = (*((*xd).left_txfm_context).offset(0) as i32 >= max_tx_high) as i32;
    if has_above != 0 {
        if is_inter_block(above_mbmi) != 0 {
            above = (block_size_wide[(*above_mbmi).bsize as usize] as i32 >= max_tx_wide) as i32;
        }
    }
    if has_left != 0 {
        if is_inter_block(left_mbmi) != 0 {
            left = (block_size_high[(*left_mbmi).bsize as usize] as i32 >= max_tx_high) as i32;
        }
    }
    if has_above != 0 && has_left != 0 {
        return above + left;
    } else if has_above != 0 {
        return above;
    } else if has_left != 0 {
        return left;
    } else {
        return 0;
    };
}
unsafe extern "C-unwind" fn select_tx_mode(
    cm: *const AV1_COMMON,
    tx_size_search_method: TX_SIZE_SEARCH_METHOD,
) -> TX_MODE {
    if (*cm).features.coded_lossless {
        return ONLY_4X4 as i32 as TX_MODE;
    }
    if tx_size_search_method as i32 == USE_LARGESTALL as i32 {
        return TX_MODE_LARGEST as i32 as TX_MODE;
    } else {
        if cfg!(debug_assertions) as i32 != 0
            && !(tx_size_search_method as i32 == USE_FULL_RD as i32
                || tx_size_search_method as i32 == USE_FAST_RD as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"tx_size_search_method == USE_FULL_RD || tx_size_search_method == USE_FAST_RD\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8
                    as *const core::ffi::c_char,
                458 as u32,
                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"select_tx_mode\0"))
                    .as_ptr(),
            );
        } else {
        };
        return TX_MODE_SELECT as i32 as TX_MODE;
    };
}
#[inline]
unsafe extern "C-unwind" fn set_tx_size_search_method(
    cm: *const AV1_COMMON,
    winner_mode_params: *const WinnerModeParams,
    txfm_params: *mut TxfmSearchParams,
    enable_winner_mode_for_tx_size_srch: i32,
    is_winner_mode: i32,
) {
    (*txfm_params).tx_size_search_method =
        (*winner_mode_params).tx_size_search_methods[DEFAULT_EVAL as i32 as usize];
    if enable_winner_mode_for_tx_size_srch != 0 {
        if is_winner_mode != 0 {
            (*txfm_params).tx_size_search_method =
                (*winner_mode_params).tx_size_search_methods[WINNER_MODE_EVAL as i32 as usize];
        } else {
            (*txfm_params).tx_size_search_method =
                (*winner_mode_params).tx_size_search_methods[MODE_EVAL as i32 as usize];
        }
    }
    (*txfm_params).tx_mode_search_type = select_tx_mode(cm, (*txfm_params).tx_size_search_method);
}
#[inline]
unsafe extern "C-unwind" fn set_tx_type_prune(
    sf: *const SPEED_FEATURES,
    txfm_params: *mut TxfmSearchParams,
    winner_mode_tx_type_pruning: i32,
    is_winner_mode: i32,
) {
    (*txfm_params).prune_2d_txfm_mode = (*sf).tx_sf.tx_type_search.prune_2d_txfm_mode as i32;
    if winner_mode_tx_type_pruning == 0 {
        return;
    }
    let prune_mode: [[i32; 2]; 4] = [
        [TX_TYPE_PRUNE_3 as i32, TX_TYPE_PRUNE_0 as i32],
        [TX_TYPE_PRUNE_4 as i32, TX_TYPE_PRUNE_0 as i32],
        [TX_TYPE_PRUNE_5 as i32, TX_TYPE_PRUNE_2 as i32],
        [TX_TYPE_PRUNE_5 as i32, TX_TYPE_PRUNE_3 as i32],
    ];
    (*txfm_params).prune_2d_txfm_mode =
        prune_mode[(winner_mode_tx_type_pruning - 1) as usize][is_winner_mode as usize];
}
#[inline]
unsafe extern "C-unwind" fn set_tx_domain_dist_params(
    winner_mode_params: *const WinnerModeParams,
    txfm_params: *mut TxfmSearchParams,
    enable_winner_mode_for_tx_domain_dist: i32,
    is_winner_mode: i32,
) {
    if (*txfm_params).use_qm_dist_metric != 0 {
        (*txfm_params).use_transform_domain_distortion = 1 as u32;
        (*txfm_params).tx_domain_dist_threshold = 0 as u32;
        return;
    }
    if enable_winner_mode_for_tx_domain_dist == 0 {
        (*txfm_params).use_transform_domain_distortion =
            (*winner_mode_params).use_transform_domain_distortion[DEFAULT_EVAL as i32 as usize];
        (*txfm_params).tx_domain_dist_threshold =
            (*winner_mode_params).tx_domain_dist_threshold[DEFAULT_EVAL as i32 as usize];
        return;
    }
    if is_winner_mode != 0 {
        (*txfm_params).use_transform_domain_distortion =
            (*winner_mode_params).use_transform_domain_distortion[WINNER_MODE_EVAL as i32 as usize];
        (*txfm_params).tx_domain_dist_threshold =
            (*winner_mode_params).tx_domain_dist_threshold[WINNER_MODE_EVAL as i32 as usize];
    } else {
        (*txfm_params).use_transform_domain_distortion =
            (*winner_mode_params).use_transform_domain_distortion[MODE_EVAL as i32 as usize];
        (*txfm_params).tx_domain_dist_threshold =
            (*winner_mode_params).tx_domain_dist_threshold[MODE_EVAL as i32 as usize];
    };
}
#[inline]
unsafe extern "C-unwind" fn set_mode_eval_params(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mode_eval_type: MODE_EVAL_TYPE,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    let winner_mode_params: *const WinnerModeParams = &(*cpi).winner_mode_params;
    let txfm_params: *mut TxfmSearchParams = &raw mut (*x).txfm_search_params;
    (*txfm_params).use_qm_dist_metric =
        ((*cpi).oxcf.tune_cfg.dist_metric as u32 == AOM_DIST_METRIC_QM_PSNR as i32 as u32) as i32;
    match mode_eval_type as i32 {
        0 => {
            (*txfm_params).default_inter_tx_type_prob_thresh = i32::MAX;
            (*txfm_params).use_default_intra_tx_type = 0;
            (*txfm_params).use_derived_intra_tx_type_set = 0;
            (*txfm_params).skip_txfm_level =
                (*winner_mode_params).skip_txfm_level[DEFAULT_EVAL as i32 as usize];
            (*txfm_params).predict_dc_level =
                (*winner_mode_params).predict_dc_level[DEFAULT_EVAL as i32 as usize];
            set_tx_domain_dist_params(winner_mode_params, txfm_params, 0, 0);
            get_rd_opt_coeff_thresh(
                ((*winner_mode_params).coeff_opt_thresholds).as_ptr() as *const [u32; 2],
                txfm_params,
                0,
                0,
            );
            set_tx_size_search_method(cm, winner_mode_params, txfm_params, 0, 0);
            set_tx_type_prune(sf, txfm_params, 0, 0);
        }
        1 => {
            (*txfm_params).use_default_intra_tx_type =
                ((*cpi).sf.tx_sf.tx_type_search.fast_intra_tx_type_search == 2
                    || (*cpi).oxcf.txfm_cfg.use_intra_default_tx_only as i32 != 0)
                    as i32;
            (*txfm_params).use_derived_intra_tx_type_set =
                ((*cpi).sf.tx_sf.tx_type_search.fast_intra_tx_type_search == 1) as i32;
            (*txfm_params).default_inter_tx_type_prob_thresh = (*cpi)
                .sf
                .tx_sf
                .tx_type_search
                .fast_inter_tx_type_prob_thresh;
            (*txfm_params).skip_txfm_level =
                (*winner_mode_params).skip_txfm_level[MODE_EVAL as i32 as usize];
            (*txfm_params).predict_dc_level =
                (*winner_mode_params).predict_dc_level[MODE_EVAL as i32 as usize];
            set_tx_domain_dist_params(
                winner_mode_params,
                txfm_params,
                (*sf)
                    .winner_mode_sf
                    .enable_winner_mode_for_use_tx_domain_dist,
                0,
            );
            get_rd_opt_coeff_thresh(
                ((*winner_mode_params).coeff_opt_thresholds).as_ptr() as *const [u32; 2],
                txfm_params,
                (*sf).winner_mode_sf.enable_winner_mode_for_coeff_opt,
                0,
            );
            set_tx_size_search_method(
                cm,
                winner_mode_params,
                txfm_params,
                (*sf).winner_mode_sf.enable_winner_mode_for_tx_size_srch,
                0,
            );
            set_tx_type_prune(
                sf,
                txfm_params,
                (*sf).tx_sf.tx_type_search.winner_mode_tx_type_pruning,
                0,
            );
        }
        2 => {
            (*txfm_params).default_inter_tx_type_prob_thresh = i32::MAX;
            (*txfm_params).use_default_intra_tx_type = 0;
            (*txfm_params).use_derived_intra_tx_type_set = 0;
            (*txfm_params).skip_txfm_level =
                (*winner_mode_params).skip_txfm_level[WINNER_MODE_EVAL as i32 as usize];
            (*txfm_params).predict_dc_level =
                (*winner_mode_params).predict_dc_level[WINNER_MODE_EVAL as i32 as usize];
            set_tx_domain_dist_params(
                winner_mode_params,
                txfm_params,
                (*sf)
                    .winner_mode_sf
                    .enable_winner_mode_for_use_tx_domain_dist,
                1,
            );
            get_rd_opt_coeff_thresh(
                ((*winner_mode_params).coeff_opt_thresholds).as_ptr() as *const [u32; 2],
                txfm_params,
                (*sf).winner_mode_sf.enable_winner_mode_for_coeff_opt,
                1,
            );
            set_tx_size_search_method(
                cm,
                winner_mode_params,
                txfm_params,
                (*sf).winner_mode_sf.enable_winner_mode_for_tx_size_srch,
                1,
            );
            set_tx_type_prune(
                sf,
                txfm_params,
                (*sf).tx_sf.tx_type_search.winner_mode_tx_type_pruning,
                1,
            );
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8
                        as *const core::ffi::c_char,
                    700 as u32,
                    (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                        *b"set_mode_eval_params\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    if (*txfm_params).mode_eval_type != mode_eval_type as i32 {
        reset_mb_rd_record((*x).txfm_search_info.mb_rd_record);
    }
    (*txfm_params).mode_eval_type = mode_eval_type as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_copy_usable_ref_mv_stack_and_weight(
    xd: *const MACROBLOCKD,
    mbmi_ext: *mut MB_MODE_INFO_EXT,
    ref_frame: MV_REFERENCE_FRAME,
) {
    memcpy(
        ((*mbmi_ext).weight[ref_frame as usize]).as_mut_ptr() as *mut core::ffi::c_void,
        ((*xd).weight[ref_frame as usize]).as_ptr() as *const core::ffi::c_void,
        (USABLE_REF_MV_STACK_SIZE as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
    );
    memcpy(
        ((*mbmi_ext).ref_mv_stack[ref_frame as usize]).as_mut_ptr() as *mut core::ffi::c_void,
        ((*xd).ref_mv_stack[ref_frame as usize]).as_ptr() as *const core::ffi::c_void,
        (USABLE_REF_MV_STACK_SIZE as usize)
            .wrapping_mul(::core::mem::size_of::<CANDIDATE_MV>() as usize),
    );
}
#[inline]
unsafe extern "C-unwind" fn av1_copy_mbmi_ext_to_mbmi_ext_frame(
    mbmi_ext_best: *mut MB_MODE_INFO_EXT_FRAME,
    mbmi_ext: *const MB_MODE_INFO_EXT,
    ref_frame_type: u8,
) {
    memcpy(
        ((*mbmi_ext_best).ref_mv_stack).as_mut_ptr() as *mut core::ffi::c_void,
        ((*mbmi_ext).ref_mv_stack[ref_frame_type as usize]).as_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[CANDIDATE_MV; 4]>() as usize,
    );
    memcpy(
        ((*mbmi_ext_best).weight).as_mut_ptr() as *mut core::ffi::c_void,
        ((*mbmi_ext).weight[ref_frame_type as usize]).as_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[u16; 4]>() as usize,
    );
    (*mbmi_ext_best).mode_context = (*mbmi_ext).mode_context[ref_frame_type as usize];
    (*mbmi_ext_best).ref_mv_count = (*mbmi_ext).ref_mv_count[ref_frame_type as usize];
    memcpy(
        ((*mbmi_ext_best).global_mvs).as_mut_ptr() as *mut core::ffi::c_void,
        ((*mbmi_ext).global_mvs).as_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[int_mv; 8]>() as usize,
    );
}
#[inline]
unsafe extern "C-unwind" fn av1_blk_has_rows_and_cols(
    blk_params: *const PartitionBlkParams,
) -> bool {
    return (*blk_params).has_rows != 0 && (*blk_params).has_cols != 0;
}
#[inline]
unsafe extern "C-unwind" fn av1_is_whole_blk_in_frame(
    blk_params: *const PartitionBlkParams,
    mi_params: *const CommonModeInfoParams,
) -> bool {
    let mi_row: i32 = (*blk_params).mi_row;
    let mi_col: i32 = (*blk_params).mi_col;
    let bsize: BLOCK_SIZE = (*blk_params).bsize;
    return mi_row + mi_size_high[bsize as usize] as i32 <= (*mi_params).mi_rows
        && mi_col + mi_size_wide[bsize as usize] as i32 <= (*mi_params).mi_cols;
}
#[inline]
unsafe extern "C-unwind" fn update_filter_type_cdf(
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
    dual_filter: i32,
) {
    let mut dir: i32 = 0;
    while dir < 2 {
        if dir != 0 && dual_filter == 0 {
            break;
        }
        let ctx: i32 = av1_get_pred_context_switchable_interp(xd, dir) as i32;
        let filter: InterpFilter = av1_extract_interp_filter((*mbmi).interp_filters, dir);
        update_cdf(
            ((*(*xd).tile_ctx).switchable_interp_cdf[ctx as usize]).as_mut_ptr(),
            filter as i8,
            SWITCHABLE_FILTERS as i32,
        );
        dir += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn set_rdmult(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    segment_id: i32,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let quant_params: *const CommonQuantParams = &(*cm).quant_params;
    let bit_depth: aom_bit_depth_t = (*(*cm).seq_params).bit_depth;
    let update_type: FRAME_UPDATE_TYPE =
        (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize];
    let frame_type: FRAME_TYPE = (*cm).current_frame.frame_type;
    let boost_index: i32 = if 15 < (*(*cpi).ppi).p_rc.gfu_boost / 100 {
        15
    } else {
        (*(*cpi).ppi).p_rc.gfu_boost / 100
    };
    let layer_depth: i32 = if (*gf_group).layer_depth[(*cpi).gf_frame_index as usize] < 6 {
        (*gf_group).layer_depth[(*cpi).gf_frame_index as usize]
    } else {
        6
    };
    let mut qindex: i32 = 0;
    if segment_id >= 0 {
        qindex = av1_get_qindex(&(*cm).seg, segment_id, (*cm).quant_params.base_qindex);
    } else {
        qindex =
            (*quant_params).base_qindex + (*x).rdmult_delta_qindex + (*quant_params).y_dc_delta_q;
    }
    return av1_compute_rd_mult(
        qindex,
        bit_depth,
        update_type,
        layer_depth,
        boost_index,
        frame_type,
        (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
        is_stat_consumption_stage(cpi),
        (*cpi).oxcf.tune_cfg.tuning,
        (*cpi).oxcf.mode,
    );
}
#[inline]
unsafe extern "C-unwind" fn get_model_rd_flag(
    cpi: *const AV1_COMP,
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let large_block: i32 = (bsize as i32 >= BLOCK_32X32 as i32) as i32;
    return ((*cpi).oxcf.rc_cfg.mode as u32 == AOM_CBR as i32 as u32
        && large_block != 0
        && cyclic_refresh_segment_id_boosted((**((*xd).mi).offset(0)).segment_id() as i32) == 0
        && (*cm).quant_params.base_qindex != 0
        && !(*cpi).oxcf.use_highbitdepth) as i32;
}
#[inline]
unsafe extern "C-unwind" fn find_predictors(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    ref_frame: MV_REFERENCE_FRAME,
    frame_mv: *mut [int_mv; 8],
    yv12_mb: *mut [buf_2d; 3],
    bsize: BLOCK_SIZE,
    force_skip_low_temp_var: i32,
    skip_pred_mv: i32,
    use_scaled_ref_frame: *mut bool,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mbmi_ext: *mut MB_MODE_INFO_EXT = &raw mut (*x).mbmi_ext;
    let ref_0: *const YV12_BUFFER_CONFIG = get_ref_frame_yv12_buf(cm, ref_frame);
    let ref_is_scaled: bool = (*ref_0).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
        != (*cm).height
        || (*ref_0).c2rust_unnamed_1.c2rust_unnamed.y_crop_width != (*cm).width;
    let scaled_ref: *const YV12_BUFFER_CONFIG = av1_get_scaled_ref_frame(cpi, ref_frame as i32);
    let yv12: *const YV12_BUFFER_CONFIG = if ref_is_scaled as i32 != 0 && !scaled_ref.is_null() {
        scaled_ref
    } else {
        ref_0
    };
    let num_planes: i32 = av1_num_planes(cm) as i32;
    (*x).pred_mv_sad[ref_frame as usize] = i32::MAX;
    (*x).pred_mv0_sad[ref_frame as usize] = i32::MAX;
    (*x).pred_mv1_sad[ref_frame as usize] = i32::MAX;
    (*frame_mv.offset(NEWMV as i32 as isize))[ref_frame as usize].as_int = INVALID_MV as u32;
    if cfg!(debug_assertions) as i32 != 0 && yv12.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"yv12 != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_opt.h\0" as *const u8 as *const core::ffi::c_char,
            486 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"find_predictors\0"))
                .as_ptr(),
        );
    } else {
    };
    if !yv12.is_null() {
        let sf: *mut scale_factors = if !scaled_ref.is_null() {
            0 as *mut scale_factors
        } else {
            get_ref_scale_factors(cm, ref_frame) as *mut scale_factors
        };
        av1_setup_pred_block(
            xd,
            (*yv12_mb.offset(ref_frame as isize)).as_mut_ptr(),
            yv12,
            sf,
            sf,
            num_planes,
        );
        av1_find_mv_refs(
            cm,
            xd,
            mbmi,
            ref_frame,
            ((*mbmi_ext).ref_mv_count).as_mut_ptr(),
            ((*xd).ref_mv_stack).as_mut_ptr(),
            ((*xd).weight).as_mut_ptr(),
            0 as *mut [int_mv; 2],
            ((*mbmi_ext).global_mvs).as_mut_ptr(),
            ((*mbmi_ext).mode_context).as_mut_ptr(),
        );
        av1_copy_usable_ref_mv_stack_and_weight(xd, mbmi_ext, ref_frame);
        av1_find_best_ref_mvs_from_stack(
            (*cm).features.allow_high_precision_mv as i32,
            mbmi_ext,
            ref_frame,
            &raw mut *(*frame_mv.offset(NEARESTMV as i32 as isize))
                .as_mut_ptr()
                .offset(ref_frame as isize),
            &raw mut *(*frame_mv.offset(NEARMV as i32 as isize))
                .as_mut_ptr()
                .offset(ref_frame as isize),
            0,
        );
        (*frame_mv.offset(GLOBALMV as i32 as isize))[ref_frame as usize] =
            (*mbmi_ext).global_mvs[ref_frame as usize];
        if is_one_pass_rt_lag_params(cpi) == 0
            && !ref_is_scaled
            && bsize as i32 >= BLOCK_8X8 as i32
            && skip_pred_mv == 0
            && !(force_skip_low_temp_var != 0 && ref_frame as i32 != LAST_FRAME as i32)
        {
            av1_mv_pred(
                cpi,
                x,
                (*yv12_mb.offset(ref_frame as isize))[0].buf,
                (*yv12).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                ref_frame as i32,
                bsize,
            );
        }
    }
    if (*cm).features.switchable_motion_mode {
        av1_count_overlappable_neighbors(cm, xd);
    }
    (*mbmi).num_proj_ref = 1 as u8;
    *use_scaled_ref_frame = ref_is_scaled as i32 != 0 && !scaled_ref.is_null();
}
#[inline]
unsafe extern "C-unwind" fn set_cb_offsets(
    cb_offset: *mut u16,
    cb_offset_y: u16,
    cb_offset_uv: u16,
) {
    *cb_offset.offset(PLANE_TYPE_Y as i32 as isize) = cb_offset_y;
    *cb_offset.offset(PLANE_TYPE_UV as i32 as isize) = cb_offset_uv;
}
#[inline]
unsafe extern "C-unwind" fn update_cb_offsets(
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) {
    (*x).cb_offset[PLANE_TYPE_Y as i32 as usize] = ((*x).cb_offset[PLANE_TYPE_Y as i32 as usize]
        as i32
        + block_size_wide[bsize as usize] as i32 * block_size_high[bsize as usize] as i32)
        as u16;
    if (*x).e_mbd.is_chroma_ref {
        let plane_bsize: BLOCK_SIZE =
            get_plane_block_size(bsize, subsampling_x, subsampling_y) as BLOCK_SIZE;
        if cfg!(debug_assertions) as i32 != 0 && !(plane_bsize as i32 != BLOCK_INVALID as i32) {
            crate::platform::ferrisma_assert_fail(
                b"plane_bsize != BLOCK_INVALID\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.h\0" as *const u8
                    as *const core::ffi::c_char,
                77 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"update_cb_offsets\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*x).cb_offset[PLANE_TYPE_UV as i32 as usize] =
            ((*x).cb_offset[PLANE_TYPE_UV as i32 as usize] as i32
                + block_size_wide[plane_bsize as usize] as i32
                    * block_size_high[plane_bsize as usize] as i32) as u16;
    }
}
unsafe extern "C-unwind" fn update_txfm_count(
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    counts: *mut FRAME_COUNTS,
    tx_size: TX_SIZE,
    depth: i32,
    blk_row: i32,
    blk_col: i32,
    allow_update_cdf: u8,
) {
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let max_blocks_high: i32 = max_block_high(xd, bsize, 0) as i32;
    let max_blocks_wide: i32 = max_block_wide(xd, bsize, 0) as i32;
    let ctx: i32 = txfm_partition_context(
        ((*xd).above_txfm_context).offset(blk_col as isize),
        ((*xd).left_txfm_context).offset(blk_row as isize),
        (*mbmi).bsize,
        tx_size,
    );
    let txb_size_index: i32 = av1_get_txb_size_index(bsize, blk_row, blk_col) as i32;
    let plane_tx_size: TX_SIZE = (*mbmi).inter_tx_size[txb_size_index as usize];
    if blk_row >= max_blocks_high || blk_col >= max_blocks_wide {
        return;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(tx_size as i32 > TX_4X4 as i32) {
        crate::platform::ferrisma_assert_fail(
            b"tx_size > TX_4X4\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            229 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"update_txfm_count\0"))
                .as_ptr(),
        );
    } else {
    };
    if depth == MAX_VARTX_DEPTH {
        (*mbmi).tx_size = tx_size;
        txfm_partition_update(
            ((*xd).above_txfm_context).offset(blk_col as isize),
            ((*xd).left_txfm_context).offset(blk_row as isize),
            tx_size,
            tx_size,
        );
        return;
    }
    if tx_size as i32 == plane_tx_size as i32 {
        if allow_update_cdf != 0 {
            update_cdf(
                ((*(*xd).tile_ctx).txfm_partition_cdf[ctx as usize]).as_mut_ptr(),
                0 as i8,
                2,
            );
        }
        (*mbmi).tx_size = tx_size;
        txfm_partition_update(
            ((*xd).above_txfm_context).offset(blk_col as isize),
            ((*xd).left_txfm_context).offset(blk_row as isize),
            tx_size,
            tx_size,
        );
    } else {
        let sub_txs: TX_SIZE = sub_tx_size_map[tx_size as usize];
        let bsw: i32 = tx_size_wide_unit[sub_txs as usize];
        let bsh: i32 = tx_size_high_unit[sub_txs as usize];
        if allow_update_cdf != 0 {
            update_cdf(
                ((*(*xd).tile_ctx).txfm_partition_cdf[ctx as usize]).as_mut_ptr(),
                1 as i8,
                2,
            );
        }
        (*x).txfm_search_info.txb_split_count =
            ((*x).txfm_search_info.txb_split_count).wrapping_add(1);
        if sub_txs as i32 == TX_4X4 as i32 {
            (*mbmi).inter_tx_size[txb_size_index as usize] = TX_4X4 as i32 as TX_SIZE;
            (*mbmi).tx_size = TX_4X4 as i32 as TX_SIZE;
            txfm_partition_update(
                ((*xd).above_txfm_context).offset(blk_col as isize),
                ((*xd).left_txfm_context).offset(blk_row as isize),
                TX_4X4 as i32 as TX_SIZE,
                tx_size,
            );
            return;
        }
        let mut row: i32 = 0;
        while row < tx_size_high_unit[tx_size as usize] {
            let mut col: i32 = 0;
            while col < tx_size_wide_unit[tx_size as usize] {
                let offsetr: i32 = row;
                let offsetc: i32 = col;
                update_txfm_count(
                    x,
                    xd,
                    counts,
                    sub_txs,
                    depth + 1,
                    blk_row + offsetr,
                    blk_col + offsetc,
                    allow_update_cdf,
                );
                col += bsw;
            }
            row += bsh;
        }
    };
}
unsafe extern "C-unwind" fn tx_partition_count_update(
    cm: *const AV1_COMMON,
    x: *mut MACROBLOCK,
    plane_bsize: BLOCK_SIZE,
    td_counts: *mut FRAME_COUNTS,
    allow_update_cdf: u8,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mi_width: i32 = mi_size_wide[plane_bsize as usize] as i32;
    let mi_height: i32 = mi_size_high[plane_bsize as usize] as i32;
    let max_tx_size: TX_SIZE = get_vartx_max_txsize(xd, plane_bsize, 0) as TX_SIZE;
    let bh: i32 = tx_size_high_unit[max_tx_size as usize];
    let bw: i32 = tx_size_wide_unit[max_tx_size as usize];
    (*xd).above_txfm_context = (*((*cm).above_contexts.txfm).offset((*xd).tile.tile_row as isize))
        .offset((*xd).mi_col as isize);
    (*xd).left_txfm_context = ((*xd).left_txfm_context_buffer)
        .as_mut_ptr()
        .offset(((*xd).mi_row & MAX_MIB_MASK) as isize);
    let mut idy: i32 = 0;
    while idy < mi_height {
        let mut idx: i32 = 0;
        while idx < mi_width {
            update_txfm_count(x, xd, td_counts, max_tx_size, 0, idy, idx, allow_update_cdf);
            idx += bw;
        }
        idy += bh;
    }
}
unsafe extern "C-unwind" fn set_txfm_context(
    xd: *mut MACROBLOCKD,
    tx_size: TX_SIZE,
    blk_row: i32,
    blk_col: i32,
) {
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let max_blocks_high: i32 = max_block_high(xd, bsize, 0) as i32;
    let max_blocks_wide: i32 = max_block_wide(xd, bsize, 0) as i32;
    let txb_size_index: i32 = av1_get_txb_size_index(bsize, blk_row, blk_col) as i32;
    let plane_tx_size: TX_SIZE = (*mbmi).inter_tx_size[txb_size_index as usize];
    if blk_row >= max_blocks_high || blk_col >= max_blocks_wide {
        return;
    }
    if tx_size as i32 == plane_tx_size as i32 {
        (*mbmi).tx_size = tx_size;
        txfm_partition_update(
            ((*xd).above_txfm_context).offset(blk_col as isize),
            ((*xd).left_txfm_context).offset(blk_row as isize),
            tx_size,
            tx_size,
        );
    } else {
        if tx_size as i32 == TX_8X8 as i32 {
            (*mbmi).inter_tx_size[txb_size_index as usize] = TX_4X4 as i32 as TX_SIZE;
            (*mbmi).tx_size = TX_4X4 as i32 as TX_SIZE;
            txfm_partition_update(
                ((*xd).above_txfm_context).offset(blk_col as isize),
                ((*xd).left_txfm_context).offset(blk_row as isize),
                TX_4X4 as i32 as TX_SIZE,
                tx_size,
            );
            return;
        }
        let sub_txs: TX_SIZE = sub_tx_size_map[tx_size as usize];
        let bsw: i32 = tx_size_wide_unit[sub_txs as usize];
        let bsh: i32 = tx_size_high_unit[sub_txs as usize];
        let row_end: i32 = if tx_size_high_unit[tx_size as usize] < max_blocks_high - blk_row {
            tx_size_high_unit[tx_size as usize]
        } else {
            max_blocks_high - blk_row
        };
        let col_end: i32 = if tx_size_wide_unit[tx_size as usize] < max_blocks_wide - blk_col {
            tx_size_wide_unit[tx_size as usize]
        } else {
            max_blocks_wide - blk_col
        };
        let mut row: i32 = 0;
        while row < row_end {
            let offsetr: i32 = blk_row + row;
            let mut col: i32 = 0;
            while col < col_end {
                let offsetc: i32 = blk_col + col;
                set_txfm_context(xd, sub_txs, offsetr, offsetc);
                col += bsw;
            }
            row += bsh;
        }
    };
}
unsafe extern "C-unwind" fn tx_partition_set_contexts(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    plane_bsize: BLOCK_SIZE,
) {
    let mi_width: i32 = mi_size_wide[plane_bsize as usize] as i32;
    let mi_height: i32 = mi_size_high[plane_bsize as usize] as i32;
    let max_tx_size: TX_SIZE = get_vartx_max_txsize(xd, plane_bsize, 0) as TX_SIZE;
    let bh: i32 = tx_size_high_unit[max_tx_size as usize];
    let bw: i32 = tx_size_wide_unit[max_tx_size as usize];
    (*xd).above_txfm_context = (*((*cm).above_contexts.txfm).offset((*xd).tile.tile_row as isize))
        .offset((*xd).mi_col as isize);
    (*xd).left_txfm_context = ((*xd).left_txfm_context_buffer)
        .as_mut_ptr()
        .offset(((*xd).mi_row & MAX_MIB_MASK) as isize);
    let mut idy: i32 = 0;
    while idy < mi_height {
        let mut idx: i32 = 0;
        while idx < mi_width {
            set_txfm_context(xd, max_tx_size, idy, idx);
            idx += bw;
        }
        idy += bh;
    }
}
unsafe extern "C-unwind" fn update_zeromv_cnt(
    cpi: *const AV1_COMP,
    mi: *const MB_MODE_INFO,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) {
    if (*mi).ref_frame[0] as i32 != LAST_FRAME as i32
        || is_inter_block(mi) == 0
        || (*mi).segment_id() as i32 > CR_SEGMENT_ID_BOOST2
    {
        return;
    }
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mv: MV = (*mi).mv[0].as_mv;
    let bw: i32 = mi_size_wide[bsize as usize] as i32 >> 1;
    let bh: i32 = mi_size_high[bsize as usize] as i32 >> 1;
    let xmis: i32 = if ((*cm).mi_params.mi_cols - mi_col >> 1) < bw {
        (*cm).mi_params.mi_cols - mi_col >> 1
    } else {
        bw
    };
    let ymis: i32 = if ((*cm).mi_params.mi_rows - mi_row >> 1) < bh {
        (*cm).mi_params.mi_rows - mi_row >> 1
    } else {
        bh
    };
    let block_index: i32 = (mi_row >> 1) * ((*cm).mi_params.mi_cols >> 1) + (mi_col >> 1);
    let mut y: i32 = 0;
    while y < ymis {
        let mut x: i32 = 0;
        while x < xmis {
            let map_offset: i32 = block_index + y * ((*cm).mi_params.mi_cols >> 1) + x;
            if abs(mv.row as i32) < 10 && abs(mv.col as i32) < 10 {
                if (*((*cpi).consec_zero_mv).offset(map_offset as isize) as i32) < 255 {
                    let fresh20 = &raw mut *((*cpi).consec_zero_mv).offset(map_offset as isize);
                    *fresh20 = (*fresh20).wrapping_add(1);
                }
            } else {
                *((*cpi).consec_zero_mv).offset(map_offset as isize) = 0 as u8;
            }
            x += 1;
        }
        y += 1;
    }
}
unsafe extern "C-unwind" fn encode_superblock(
    cpi: *const AV1_COMP,
    tile_data: *mut TileDataEnc,
    td: *mut ThreadData,
    t: *mut *mut TokenExtra,
    dry_run: RUN_TYPE,
    bsize: BLOCK_SIZE,
    rate: *mut i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mi_4x4: *mut *mut MB_MODE_INFO = (*xd).mi;
    let mbmi: *mut MB_MODE_INFO = *mi_4x4.offset(0);
    let seg_skip: i32 = segfeature_active(
        &(*cm).seg,
        (*mbmi).segment_id(),
        SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
    ) as i32;
    let mis: i32 = (*cm).mi_params.mi_stride;
    let mi_width: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_height: i32 = mi_size_high[bsize as usize] as i32;
    let is_inter: i32 = is_inter_block(mbmi) as i32;
    let txfm_params: *mut TxfmSearchParams = &raw mut (*x).txfm_search_params;
    set_tx_size_search_method(
        cm,
        &(*cpi).winner_mode_params,
        txfm_params,
        (*cpi).sf.winner_mode_sf.enable_winner_mode_for_tx_size_srch,
        1,
    );
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    if is_inter == 0 {
        (*xd).cfl.store_y = store_cfl_required(cm, xd) as i32;
        let mut plane: i32 = 0;
        while plane < num_planes {
            av1_encode_intra_block_plane(
                cpi as *const AV1_COMP,
                x,
                bsize,
                plane,
                dry_run,
                (*cpi).optimize_seg_arr[(*mbmi).segment_id() as usize],
            );
            plane += 1;
        }
        if (*cpi).common.seg.segid_preskip == 0
            && (*cpi).common.seg.update_map as i32 != 0
            && (*cpi).enc_seg.has_lossless_segment as i32 != 0
        {
            (*mbmi).skip_txfm = 0 as u8;
        }
        (*xd).cfl.store_y = 0;
        if av1_allow_palette((*cm).features.allow_screen_content_tools as i32, bsize) != 0 {
            if (*mbmi).palette_mode_info.palette_size[0] as i32 > 0
                && dry_run as i32 == OUTPUT_ENABLED as i32
            {
                (*x).palette_pixels +=
                    block_size_wide[bsize as usize] as i32 * block_size_high[bsize as usize] as i32;
            }
            let mut plane_0: i32 = 0;
            while plane_0 < (if 2 < num_planes { 2 } else { num_planes }) {
                if (*mbmi).palette_mode_info.palette_size[plane_0 as usize] as i32 > 0 {
                    if dry_run == 0 {
                        av1_tokenize_color_map(
                            x,
                            plane_0,
                            t,
                            bsize,
                            (*mbmi).tx_size,
                            PALETTE_MAP as i32 as COLOR_MAP_TYPE,
                            (*tile_data).allow_update_cdf as i32,
                            (*td).counts as *mut FRAME_COUNTS,
                        );
                    } else if dry_run as i32 == DRY_RUN_COSTCOEFFS as i32 {
                        *rate += av1_cost_color_map(
                            x,
                            plane_0,
                            bsize,
                            (*mbmi).tx_size,
                            PALETTE_MAP as i32 as COLOR_MAP_TYPE,
                        );
                    }
                }
                plane_0 += 1;
            }
        }
        av1_update_intra_mb_txb_context(cpi, td, dry_run, bsize, (*tile_data).allow_update_cdf);
    } else {
        let mut ref_0: i32 = 0;
        let is_compound: i32 = has_second_ref(mbmi) as i32;
        set_ref_ptrs(cm, xd, (*mbmi).ref_frame[0], (*mbmi).ref_frame[1]);
        ref_0 = 0;
        while ref_0 < 1 + is_compound {
            let cfg: *const YV12_BUFFER_CONFIG =
                get_ref_frame_yv12_buf(cm, (*mbmi).ref_frame[ref_0 as usize]);
            if cfg!(debug_assertions) as i32 != 0
                && !(is_intrabc_block(mbmi) != 0 || !cfg.is_null())
            {
                crate::platform::ferrisma_assert_fail(
                    b"IMPLIES(!is_intrabc_block(mbmi), cfg)\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    463 as u32,
                    (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                        *b"encode_superblock\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            av1_setup_pre_planes(
                xd,
                ref_0,
                cfg,
                mi_row,
                mi_col,
                (*xd).block_ref_scale_factors[ref_0 as usize],
                num_planes,
            );
            ref_0 += 1;
        }
        let start_plane: i32 = if (*x).reuse_inter_pred as i32 != 0
            && (*cpi).sf.rt_sf.nonrd_check_partition_split == 0
            && (*(*cm).seq_params).bit_depth as u32 == AOM_BITS_8 as i32 as u32
        {
            1
        } else {
            0
        };
        av1_enc_build_inter_predictor(
            cm,
            xd,
            mi_row,
            mi_col,
            0 as *const BUFFER_SET,
            bsize,
            start_plane,
            av1_num_planes(cm) - 1,
        );
        if (*mbmi).motion_mode as i32 == OBMC_CAUSAL as i32 {
            if cfg!(debug_assertions) as i32 != 0 && !(*cpi).oxcf.motion_mode_cfg.enable_obmc {
                crate::platform::ferrisma_assert_fail(
                    b"cpi->oxcf.motion_mode_cfg.enable_obmc\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    478 as u32,
                    (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                        *b"encode_superblock\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            av1_build_obmc_inter_predictors_sb(cm, xd);
        }
        av1_encode_sb(cpi as *const AV1_COMP, x, bsize, dry_run);
        av1_tokenize_sb_vartx(
            cpi as *const AV1_COMP,
            td as *mut ThreadData,
            dry_run,
            bsize,
            rate,
            (*tile_data).allow_update_cdf,
        );
    }
    if dry_run == 0 {
        if av1_allow_intrabc(cm) != 0 && is_intrabc_block(mbmi) != 0 {
            (*td).intrabc_used = 1;
        }
        if (*txfm_params).tx_mode_search_type as i32 == TX_MODE_SELECT as i32
            && (*xd).lossless[(*mbmi).segment_id() as usize] == 0
            && (*mbmi).bsize as i32 > BLOCK_4X4 as i32
            && !(is_inter != 0 && ((*mbmi).skip_txfm as i32 != 0 || seg_skip != 0))
        {
            if is_inter != 0 {
                tx_partition_count_update(
                    cm,
                    x,
                    bsize,
                    (*td).counts,
                    (*tile_data).allow_update_cdf,
                );
            } else {
                if (*mbmi).tx_size as i32 != max_txsize_rect_lookup[bsize as usize] as i32 {
                    (*x).txfm_search_info.txb_split_count =
                        ((*x).txfm_search_info.txb_split_count).wrapping_add(1);
                }
                if block_signals_txsize(bsize) != 0 {
                    let tx_size_ctx: i32 = get_tx_size_context(xd) as i32;
                    let tx_size_cat: i32 = bsize_to_tx_size_cat(bsize) as i32;
                    let depth: i32 = tx_size_to_depth((*mbmi).tx_size, bsize) as i32;
                    let max_depths: i32 = bsize_to_max_depth(bsize) as i32;
                    if (*tile_data).allow_update_cdf != 0 {
                        update_cdf(
                            ((*(*xd).tile_ctx).tx_size_cdf[tx_size_cat as usize]
                                [tx_size_ctx as usize])
                                .as_mut_ptr(),
                            depth as i8,
                            max_depths + 1,
                        );
                    }
                }
            }
            if cfg!(debug_assertions) as i32 != 0
                && !(is_rect_tx((*mbmi).tx_size) == 0 || is_rect_tx_allowed(xd, mbmi) != 0)
            {
                crate::platform::ferrisma_assert_fail(
                    b"IMPLIES(is_rect_tx(mbmi->tx_size), is_rect_tx_allowed(xd, mbmi))\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    532 as u32,
                    (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                        *b"encode_superblock\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        } else {
            let mut i: i32 = 0;
            let mut j: i32 = 0;
            let mut intra_tx_size: TX_SIZE = 0;
            if is_inter != 0 {
                if (*xd).lossless[(*mbmi).segment_id() as usize] != 0 {
                    intra_tx_size = TX_4X4 as i32 as TX_SIZE;
                } else {
                    intra_tx_size = tx_size_from_tx_mode(bsize, (*txfm_params).tx_mode_search_type);
                }
            } else {
                intra_tx_size = (*mbmi).tx_size;
            }
            let cols: i32 = if (*cm).mi_params.mi_cols - mi_col < mi_width {
                (*cm).mi_params.mi_cols - mi_col
            } else {
                mi_width
            };
            let rows: i32 = if (*cm).mi_params.mi_rows - mi_row < mi_height {
                (*cm).mi_params.mi_rows - mi_row
            } else {
                mi_height
            };
            j = 0;
            while j < rows {
                i = 0;
                while i < cols {
                    (**mi_4x4.offset((mis * j + i) as isize)).tx_size = intra_tx_size;
                    i += 1;
                }
                j += 1;
            }
            if intra_tx_size as i32 != max_txsize_rect_lookup[bsize as usize] as i32 {
                (*x).txfm_search_info.txb_split_count =
                    ((*x).txfm_search_info.txb_split_count).wrapping_add(1);
            }
        }
    }
    if (*txfm_params).tx_mode_search_type as i32 == TX_MODE_SELECT as i32
        && block_signals_txsize((*mbmi).bsize) != 0
        && is_inter != 0
        && !((*mbmi).skip_txfm as i32 != 0 || seg_skip != 0)
        && (*xd).lossless[(*mbmi).segment_id() as usize] == 0
    {
        if dry_run != 0 {
            tx_partition_set_contexts(cm, xd, bsize);
        }
    } else {
        let mut tx_size: TX_SIZE = (*mbmi).tx_size;
        if is_inter != 0 {
            if (*xd).lossless[(*mbmi).segment_id() as usize] != 0 {
                tx_size = TX_4X4 as i32 as TX_SIZE;
            } else {
                tx_size = tx_size_from_tx_mode(bsize, (*txfm_params).tx_mode_search_type);
            }
        } else {
            tx_size = (if bsize as i32 > BLOCK_4X4 as i32 {
                tx_size as i32
            } else {
                TX_4X4 as i32
            }) as TX_SIZE;
        }
        (*mbmi).tx_size = tx_size;
        set_txfm_ctxs(
            tx_size,
            (*xd).width as i32,
            (*xd).height as i32,
            (((*mbmi).skip_txfm as i32 != 0 || seg_skip != 0) && is_inter_block(mbmi) != 0) as i32,
            xd,
        );
    }
    if is_inter_block(mbmi) != 0 && !(*xd).is_chroma_ref && is_cfl_allowed(xd) as i32 != 0 {
        cfl_store_block(xd, (*mbmi).bsize, (*mbmi).tx_size);
    }
    if dry_run == 0 {
        if (*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
            && (*cpi).svc.temporal_layer_id == 0
            && (*cpi).sf.rt_sf.use_temporal_noise_estimate != 0
            && ((*(*cpi).ppi).use_svc == 0
                || (*(*cpi).ppi).use_svc != 0
                    && (*((*cpi).svc.layer_context).offset((*cpi).svc.temporal_layer_id as isize))
                        .is_key_frame
                        == 0
                    && (*cpi).svc.spatial_layer_id == (*cpi).svc.number_spatial_layers - 1)
        {
            update_zeromv_cnt(cpi, mbmi, mi_row, mi_col, bsize);
        }
    }
}
unsafe extern "C-unwind" fn setup_block_rdmult(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    aq_mode: AQ_MODE,
    mbmi: *mut MB_MODE_INFO,
) {
    (*x).rdmult = (*cpi).rd.RDMULT;
    if aq_mode as i32 != NO_AQ as i32 {
        if cfg!(debug_assertions) as i32 != 0 && mbmi.is_null() {
            crate::platform::ferrisma_assert_fail(
                b"mbmi != NULL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                602 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"setup_block_rdmult\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if aq_mode as i32 == VARIANCE_AQ as i32 {
            if (*cpi).vaq_refresh != 0 {
                let energy: i32 = if bsize as i32 <= BLOCK_16X16 as i32 {
                    (*x).mb_energy
                } else {
                    av1_log_block_var(cpi, x, bsize) as i32
                };
                (*mbmi).set_segment_id(energy as u8 as u8);
            }
            (*x).rdmult = set_rdmult(cpi, x, (*mbmi).segment_id() as i32);
        } else if aq_mode as i32 == COMPLEXITY_AQ as i32 {
            (*x).rdmult = set_rdmult(cpi, x, (*mbmi).segment_id() as i32);
        } else if aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 {
            if cyclic_refresh_segment_id_boosted((*mbmi).segment_id() as i32) != 0 {
                (*x).rdmult = av1_cyclic_refresh_get_rdmult((*cpi).cyclic_refresh);
            }
        }
    }
    if (*cpi).cb_delta_rdmult_enabled != 0 && (*cpi).sf.rt_sf.use_nonrd_pick_mode == 0 {
        (*x).rdmult = av1_get_cb_rdmult(cpi, x, bsize, mi_row, mi_col);
    }
    if (*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_SSIM as i32 as u32
        || (*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_IQ as i32 as u32
        || (*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_SSIMULACRA2 as i32 as u32
    {
        av1_set_ssim_rdmult(
            cpi,
            &raw mut (*x).errorperbit,
            bsize,
            mi_row,
            mi_col,
            &raw mut (*x).rdmult,
        );
    }
    if (*cpi).oxcf.mode as i32 == ALLINTRA as i32 {
        (*x).rdmult = ((*x).rdmult as i64 * (*x).intra_sb_rdmult_modifier as i64 >> 7) as i32;
    }
    (*x).rdmult = if (*x).rdmult > 0 { (*x).rdmult } else { 1 };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_offsets_without_segment_id"
)]
pub unsafe extern "C-unwind" fn av1_set_offsets_without_segment_id(
    cpi: *const AV1_COMP,
    tile: *const TileInfo,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            667 as u32,
            (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                *b"av1_set_offsets_without_segment_id\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mi_width: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_height: i32 = mi_size_high[bsize as usize] as i32;
    set_mode_info_offsets(
        &(*cpi).common.mi_params,
        &(*cpi).mbmi_ext_info,
        x,
        xd,
        mi_row,
        mi_col,
    );
    set_entropy_context(xd, mi_row, mi_col, num_planes);
    (*xd).above_txfm_context =
        (*((*cm).above_contexts.txfm).offset((*tile).tile_row as isize)).offset(mi_col as isize);
    (*xd).left_txfm_context = ((*xd).left_txfm_context_buffer)
        .as_mut_ptr()
        .offset((mi_row & MAX_MIB_MASK) as isize);
    av1_setup_dst_planes(
        ((*xd).plane).as_mut_ptr(),
        bsize,
        &raw mut (*(*cm).cur_frame).buf,
        mi_row,
        mi_col,
        0,
        num_planes,
    );
    av1_set_mv_limits(
        &(*cm).mi_params,
        &raw mut (*x).mv_limits,
        mi_row,
        mi_col,
        mi_height,
        mi_width,
        (*cpi).oxcf.border_in_pixels,
    );
    set_plane_n4(xd, mi_width, mi_height, num_planes);
    if cfg!(debug_assertions) as i32 != 0
        && !(mi_col & mi_width - 1 == 0 && mi_row & mi_height - 1 == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"!(mi_col & (mi_width - 1)) && !(mi_row & (mi_height - 1))\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            691 as u32,
            (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                *b"av1_set_offsets_without_segment_id\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    set_mi_row_col(
        xd,
        tile,
        mi_row,
        mi_height,
        mi_col,
        mi_width,
        (*cm).mi_params.mi_rows,
        (*cm).mi_params.mi_cols,
    );
    set_pixels_to_frame_edge(
        x,
        mi_width,
        mi_height,
        mi_col,
        mi_row,
        (*cm).mi_params.mi_cols,
        (*cm).mi_params.mi_rows,
        (*cm).width,
        (*cm).height,
        (*cpi).do_border_pad,
    );
    av1_setup_src_planes(
        x as *mut macroblock,
        (*cpi).source,
        mi_row,
        mi_col,
        num_planes,
        bsize,
    );
    (*xd).tile = *tile;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_set_offsets")]
pub unsafe extern "C-unwind" fn av1_set_offsets(
    cpi: *const AV1_COMP,
    tile: *const TileInfo,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let seg: *const segmentation = &(*cm).seg;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mut mbmi: *mut MB_MODE_INFO = 0 as *mut MB_MODE_INFO;
    av1_set_offsets_without_segment_id(cpi, tile, x, mi_row, mi_col, bsize);
    mbmi = *((*xd).mi).offset(0);
    (*mbmi).set_segment_id(0 as u8 as u8);
    if (*seg).enabled != 0 {
        if (*seg).enabled as i32 != 0 && (*cpi).vaq_refresh == 0 {
            let map: *const u8 = if (*seg).update_map as i32 != 0 {
                (*cpi).enc_seg.map
            } else {
                (*cm).last_frame_seg_map
            };
            (*mbmi).set_segment_id(
                (if !map.is_null() {
                    get_segment_id(&(*cm).mi_params, map, bsize, mi_row, mi_col) as i32
                } else {
                    0
                }) as u8 as u8,
            );
        }
        av1_init_plane_quantizers(cpi as *const AV1_COMP, x, (*mbmi).segment_id() as i32, 0);
    }
    #[cfg(debug_assertions)]
    {
        (*x).last_set_offsets_loc.mi_row = mi_row;
        (*x).last_set_offsets_loc.mi_col = mi_col;
        (*x).last_set_offsets_loc.bsize = bsize;
    };
}
#[inline]
unsafe extern "C-unwind" fn hybrid_intra_mode_search(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    rd_cost: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
) {
    let mut use_rdopt: i32 = 0;
    let hybrid_intra_pickmode: i32 = (*cpi).sf.rt_sf.hybrid_intra_pickmode;
    if hybrid_intra_pickmode != 0 && (bsize as i32) < BLOCK_16X16 as i32 {
        let var_thresh: [u32; 3] = [0 as u32, 101 as u32, 201 as u32];
        if cfg!(debug_assertions) as i32 != 0 && !(hybrid_intra_pickmode <= 3) {
            crate::platform::ferrisma_assert_fail(
                b"hybrid_intra_pickmode <= 3\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                766 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"hybrid_intra_mode_search\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if (*x).source_variance >= var_thresh[(hybrid_intra_pickmode - 1) as usize] {
            use_rdopt = 1;
        }
    }
    if use_rdopt != 0 {
        av1_rd_pick_intra_mode_sb(
            cpi,
            x as *mut macroblock,
            rd_cost as *mut RD_STATS,
            bsize,
            ctx,
            i64::MAX as i64,
        );
    } else {
        av1_nonrd_pick_intra_mode(cpi, x, rd_cost, bsize, ctx);
    };
}
#[inline]
unsafe extern "C-unwind" fn wait_for_top_right_sb(
    enc_row_mt: *mut AV1EncRowMultiThreadInfo,
    row_mt_sync: *mut AV1EncRowMultiThreadSync,
    tile_info: *mut TileInfo,
    sb_size: BLOCK_SIZE,
    sb_mi_size_log2: i32,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) {
    let sb_size_in_mi: i32 = mi_size_wide[sb_size as usize] as i32;
    let bw_in_mi: i32 = mi_size_wide[bsize as usize] as i32;
    let blk_row_in_sb: i32 = mi_row & sb_size_in_mi - 1;
    let blk_col_in_sb: i32 = mi_col & sb_size_in_mi - 1;
    let top_right_block_in_sb: i32 =
        (blk_row_in_sb == 0 && blk_col_in_sb + bw_in_mi >= sb_size_in_mi) as i32;
    if top_right_block_in_sb == 0 {
        return;
    }
    let sb_row_in_tile: i32 = mi_row - (*tile_info).mi_row_start >> sb_mi_size_log2;
    let sb_col_in_tile: i32 = mi_col - (*tile_info).mi_col_start >> sb_mi_size_log2;
    ((*enc_row_mt).sync_read_ptr).expect("non-null function pointer")(
        row_mt_sync,
        sb_row_in_tile,
        sb_col_in_tile,
    );
}
unsafe extern "C-unwind" fn pick_sb_modes(
    cpi: *mut AV1_COMP,
    tile_data: *mut TileDataEnc,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    rd_cost: *mut RD_STATS,
    partition: PARTITION_TYPE,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
    mut best_rd: RD_STATS,
) {
    if (*cpi).sf.part_sf.use_best_rd_for_pruning != 0 && best_rd.rdcost < 0 as i64 {
        (*ctx).rd_stats.rdcost = i64::MAX as i64;
        (*ctx).rd_stats.skip_txfm = 0 as u8;
        av1_invalid_rd_stats(rd_cost);
        return;
    }
    av1_set_offsets(
        cpi,
        &raw mut (*tile_data).tile_info,
        x,
        mi_row,
        mi_col,
        bsize,
    );
    if (*cpi).sf.part_sf.reuse_prev_rd_results_for_part_ab != 0 && (*ctx).rd_mode_is_ready != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !((*ctx).mic.bsize as i32 == bsize as i32) {
            crate::platform::ferrisma_assert_fail(
                b"ctx->mic.bsize == bsize\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                859 as u32,
                (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"pick_sb_modes\0"))
                    .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !((*ctx).mic.partition as i32 == partition as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"ctx->mic.partition == partition\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                860 as u32,
                (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"pick_sb_modes\0"))
                    .as_ptr(),
            );
        } else {
        };
        (*rd_cost).rate = (*ctx).rd_stats.rate;
        (*rd_cost).dist = (*ctx).rd_stats.dist;
        (*rd_cost).rdcost = (*ctx).rd_stats.rdcost;
        return;
    }
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mut mbmi: *mut MB_MODE_INFO = 0 as *mut MB_MODE_INFO;
    let p: *mut macroblock_plane = ((*x).plane).as_mut_ptr();
    let pd: *mut macroblockd_plane = ((*xd).plane).as_mut_ptr();
    let aq_mode: AQ_MODE = (*cpi).oxcf.q_cfg.aq_mode;
    let txfm_info: *mut TxfmSearchInfo = &raw mut (*x).txfm_search_info;
    let mut i: i32 = 0;
    wait_for_top_right_sb(
        &raw mut (*cpi).mt_info.enc_row_mt,
        &raw mut (*tile_data).row_mt_sync,
        &raw mut (*tile_data).tile_info,
        (*(*cm).seq_params).sb_size,
        (*(*cm).seq_params).mib_size_log2,
        bsize,
        mi_row,
        mi_col,
    );
    mbmi = *((*xd).mi).offset(0);
    (*mbmi).bsize = bsize;
    (*mbmi).partition = partition;
    (*xd).tx_type_map = ((*txfm_info).tx_type_map_).as_mut_ptr();
    (*xd).tx_type_map_stride = mi_size_wide[bsize as usize] as i32;
    i = 0;
    while i < num_planes {
        let fresh21 = &raw mut (*p.offset(i as isize)).coeff;
        *fresh21 = (*ctx).coeff[i as usize];
        let fresh22 = &raw mut (*p.offset(i as isize)).qcoeff;
        *fresh22 = (*ctx).qcoeff[i as usize];
        let fresh23 = &raw mut (*p.offset(i as isize)).dqcoeff;
        *fresh23 = (*ctx).dqcoeff[i as usize];
        let fresh24 = &raw mut (*p.offset(i as isize)).eobs;
        *fresh24 = (*ctx).eobs[i as usize];
        let fresh25 = &raw mut (*p.offset(i as isize)).txb_entropy_ctx;
        *fresh25 = (*ctx).txb_entropy_ctx[i as usize];
        i += 1;
    }
    i = 0;
    while i < 2 {
        let fresh26 = &raw mut (*pd.offset(i as isize)).color_index_map;
        *fresh26 = (*ctx).color_index_map[i as usize];
        i += 1;
    }
    (*ctx).skippable = 0;
    (*mbmi).skip_txfm = 0 as u8;
    (*mbmi).set_skip_mode(0 as u8 as u8);
    (*x).source_variance = av1_get_perpixel_variance_facade(
        cpi,
        xd,
        &raw mut (*((*x).plane).as_mut_ptr().offset(0)).src,
        bsize,
        AOM_PLANE_Y,
    );
    set_mode_eval_params(cpi, x, DEFAULT_EVAL as i32 as MODE_EVAL_TYPE);
    let orig_rdmult: i32 = (*x).rdmult;
    setup_block_rdmult(cpi, x, mi_row, mi_col, bsize, aq_mode, mbmi);
    av1_set_error_per_bit(&raw mut (*x).errorperbit, (*x).rdmult);
    av1_rd_cost_update((*x).rdmult, &raw mut best_rd);
    if (*cpi).sf.part_sf.use_best_rd_for_pruning == 0 {
        av1_invalid_rd_stats(&raw mut best_rd);
    }
    if frame_is_intra_only(cm) != 0 {
        av1_rd_pick_intra_mode_sb(
            cpi,
            x as *mut macroblock,
            rd_cost as *mut RD_STATS,
            bsize,
            ctx,
            best_rd.rdcost,
        );
    } else if segfeature_active(
        &raw mut (*cm).seg,
        (*mbmi).segment_id(),
        SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
    ) != 0
    {
        av1_rd_pick_inter_mode_sb_seg_skip(
            cpi,
            tile_data as *mut TileDataEnc,
            x as *mut macroblock,
            mi_row,
            mi_col,
            rd_cost as *mut RD_STATS,
            bsize,
            ctx,
            best_rd.rdcost,
        );
    } else {
        av1_rd_pick_inter_mode(
            cpi as *mut AV1_COMP,
            tile_data as *mut TileDataEnc,
            x as *mut macroblock,
            rd_cost as *mut RD_STATS,
            bsize,
            ctx,
            best_rd.rdcost,
        );
    }
    if (*rd_cost).rate != i32::MAX
        && aq_mode as i32 == COMPLEXITY_AQ as i32
        && bsize as i32 >= BLOCK_16X16 as i32
    {
        av1_caq_select_segment(
            cpi,
            x as *mut macroblock,
            bsize,
            mi_row,
            mi_col,
            (*rd_cost).rate,
        );
    }
    (*x).rdmult = orig_rdmult;
    if (*rd_cost).rate == i32::MAX {
        (*rd_cost).rdcost = i64::MAX as i64;
    }
    (*ctx).rd_stats.rate = (*rd_cost).rate;
    (*ctx).rd_stats.dist = (*rd_cost).dist;
    (*ctx).rd_stats.rdcost = (*rd_cost).rdcost;
}
unsafe extern "C-unwind" fn update_stats(cm: *const AV1_COMMON, td: *mut ThreadData) {
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let mbmi_ext: *const MB_MODE_INFO_EXT = &raw mut (*x).mbmi_ext;
    let current_frame: *const CurrentFrame = &(*cm).current_frame;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let fc: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    let seg_ref_active: i32 = segfeature_active(
        &(*cm).seg,
        (*mbmi).segment_id(),
        SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
    ) as i32;
    if (*current_frame).skip_mode_info.skip_mode_flag != 0
        && seg_ref_active == 0
        && is_comp_ref_allowed(bsize) != 0
    {
        let skip_mode_ctx: i32 = av1_get_skip_mode_context(xd) as i32;
        update_cdf(
            ((*fc).skip_mode_cdfs[skip_mode_ctx as usize]).as_mut_ptr(),
            (*mbmi).skip_mode() as i8,
            2,
        );
    }
    if (*mbmi).skip_mode() == 0 && seg_ref_active == 0 {
        let skip_ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
        update_cdf(
            ((*fc).skip_txfm_cdfs[skip_ctx as usize]).as_mut_ptr(),
            (*mbmi).skip_txfm as i8,
            2,
        );
    }
    if is_inter_block(mbmi) == 0 {
        av1_sum_intra_stats(
            cm,
            (*td).counts,
            xd,
            mbmi,
            (*xd).above_mbmi,
            (*xd).left_mbmi,
            frame_is_intra_only(cm),
        );
    }
    if av1_allow_intrabc(cm) != 0 {
        let is_intrabc: i32 = is_intrabc_block(mbmi) as i32;
        update_cdf(((*fc).intrabc_cdf).as_mut_ptr(), is_intrabc as i8, 2);
        if is_intrabc != 0 {
            let ref_frame_type: i8 = av1_ref_frame_type(((*mbmi).ref_frame).as_ptr()) as i8;
            let dv_ref: int_mv = (*mbmi_ext).ref_mv_stack[ref_frame_type as usize][0].this_mv;
            av1_update_mv_stats(
                &(*((*mbmi).mv).as_ptr().offset(0)).as_mv,
                &dv_ref.as_mv,
                &raw mut (*fc).ndvc,
                MV_SUBPEL_NONE as i32 as MvSubpelPrecision,
            );
        }
    }
    if frame_is_intra_only(cm) != 0 || (*mbmi).skip_mode() as i32 != 0 {
        return;
    }
    let counts: *mut FRAME_COUNTS = (*td).counts;
    let inter_block: i32 = is_inter_block(mbmi) as i32;
    if seg_ref_active == 0 {
        update_cdf(
            ((*fc).intra_inter_cdf[av1_get_intra_inter_context(xd) as usize]).as_mut_ptr(),
            inter_block as i8,
            2,
        );
        if inter_block != 0 {
            let ref0: MV_REFERENCE_FRAME = (*mbmi).ref_frame[0];
            let ref1: MV_REFERENCE_FRAME = (*mbmi).ref_frame[1];
            if (*current_frame).reference_mode as i32 == REFERENCE_MODE_SELECT as i32 {
                if is_comp_ref_allowed(bsize) != 0 {
                    update_cdf(
                        av1_get_reference_mode_cdf(xd),
                        has_second_ref(mbmi) as i8,
                        2,
                    );
                }
            }
            if has_second_ref(mbmi) != 0 {
                let comp_ref_type: COMP_REFERENCE_TYPE = (if has_uni_comp_refs(mbmi) != 0 {
                    UNIDIR_COMP_REFERENCE as i32
                } else {
                    BIDIR_COMP_REFERENCE as i32
                }) as COMP_REFERENCE_TYPE;
                update_cdf(
                    av1_get_comp_reference_type_cdf(xd),
                    comp_ref_type as i8,
                    COMP_REFERENCE_TYPES as i32,
                );
                if comp_ref_type as i32 == UNIDIR_COMP_REFERENCE as i32 {
                    let bit: i32 = (ref0 as i32 == BWDREF_FRAME as i32) as i32;
                    update_cdf(av1_get_pred_cdf_uni_comp_ref_p(xd), bit as i8, 2);
                    if bit == 0 {
                        let bit1: i32 = (ref1 as i32 == LAST3_FRAME as i32
                            || ref1 as i32 == GOLDEN_FRAME as i32)
                            as i32;
                        update_cdf(av1_get_pred_cdf_uni_comp_ref_p1(xd), bit1 as i8, 2);
                        if bit1 != 0 {
                            update_cdf(
                                av1_get_pred_cdf_uni_comp_ref_p2(xd),
                                (ref1 as i32 == GOLDEN_FRAME as i32) as i32 as i8,
                                2,
                            );
                        }
                    }
                } else {
                    let bit_0: i32 = (ref0 as i32 == GOLDEN_FRAME as i32
                        || ref0 as i32 == LAST3_FRAME as i32)
                        as i32;
                    update_cdf(av1_get_pred_cdf_comp_ref_p(xd), bit_0 as i8, 2);
                    if bit_0 == 0 {
                        update_cdf(
                            av1_get_pred_cdf_comp_ref_p1(xd),
                            (ref0 as i32 == LAST2_FRAME as i32) as i32 as i8,
                            2,
                        );
                    } else {
                        update_cdf(
                            av1_get_pred_cdf_comp_ref_p2(xd),
                            (ref0 as i32 == GOLDEN_FRAME as i32) as i32 as i8,
                            2,
                        );
                    }
                    update_cdf(
                        av1_get_pred_cdf_comp_bwdref_p(xd),
                        (ref1 as i32 == ALTREF_FRAME as i32) as i32 as i8,
                        2,
                    );
                    if ref1 as i32 != ALTREF_FRAME as i32 {
                        update_cdf(
                            av1_get_pred_cdf_comp_bwdref_p1(xd),
                            (ref1 as i32 == ALTREF2_FRAME as i32) as i32 as i8,
                            2,
                        );
                    }
                }
            } else {
                let bit_1: i32 = (ref0 as i32 >= BWDREF_FRAME as i32) as i32;
                update_cdf(av1_get_pred_cdf_single_ref_p1(xd), bit_1 as i8, 2);
                if bit_1 != 0 {
                    if cfg!(debug_assertions) as i32 != 0 && !(ref0 as i32 <= ALTREF_FRAME as i32) {
                        crate::platform::ferrisma_assert_fail(
                            b"ref0 <= ALTREF_FRAME\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1180 as u32,
                            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                                *b"update_stats\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    update_cdf(
                        av1_get_pred_cdf_single_ref_p2(xd),
                        (ref0 as i32 == ALTREF_FRAME as i32) as i32 as i8,
                        2,
                    );
                    if ref0 as i32 != ALTREF_FRAME as i32 {
                        update_cdf(
                            av1_get_pred_cdf_single_ref_p6(xd),
                            (ref0 as i32 == ALTREF2_FRAME as i32) as i32 as i8,
                            2,
                        );
                    }
                } else {
                    let bit1_0: i32 = !(ref0 as i32 == LAST2_FRAME as i32
                        || ref0 as i32 == LAST_FRAME as i32)
                        as i32;
                    update_cdf(av1_get_pred_cdf_single_ref_p3(xd), bit1_0 as i8, 2);
                    if bit1_0 == 0 {
                        update_cdf(
                            av1_get_pred_cdf_single_ref_p4(xd),
                            (ref0 as i32 != LAST_FRAME as i32) as i32 as i8,
                            2,
                        );
                    } else {
                        update_cdf(
                            av1_get_pred_cdf_single_ref_p5(xd),
                            (ref0 as i32 != LAST3_FRAME as i32) as i32 as i8,
                            2,
                        );
                    }
                }
            }
            if (*(*cm).seq_params).enable_interintra_compound as i32 != 0
                && is_interintra_allowed(mbmi) != 0
            {
                let bsize_group: i32 = size_group_lookup[bsize as usize] as i32;
                if (*mbmi).ref_frame[1] as i32 == INTRA_FRAME as i32 {
                    update_cdf(
                        ((*fc).interintra_cdf[bsize_group as usize]).as_mut_ptr(),
                        1 as i8,
                        2,
                    );
                    update_cdf(
                        ((*fc).interintra_mode_cdf[bsize_group as usize]).as_mut_ptr(),
                        (*mbmi).interintra_mode as i8,
                        INTERINTRA_MODES as i32,
                    );
                    if av1_is_wedge_used(bsize) != 0 {
                        update_cdf(
                            ((*fc).wedge_interintra_cdf[bsize as usize]).as_mut_ptr(),
                            (*mbmi).use_wedge_interintra() as i8,
                            2,
                        );
                        if (*mbmi).use_wedge_interintra() != 0 {
                            update_cdf(
                                ((*fc).wedge_idx_cdf[bsize as usize]).as_mut_ptr(),
                                (*mbmi).interintra_wedge_index,
                                16,
                            );
                        }
                    }
                } else {
                    update_cdf(
                        ((*fc).interintra_cdf[bsize_group as usize]).as_mut_ptr(),
                        0 as i8,
                        2,
                    );
                }
            }
            let motion_allowed: MOTION_MODE = (if (*cm).features.switchable_motion_mode as i32 != 0
            {
                motion_mode_allowed(
                    (*xd).global_motion,
                    xd,
                    mbmi,
                    (*cm).features.allow_warped_motion as i32,
                ) as i32
            } else {
                SIMPLE_TRANSLATION as i32
            }) as MOTION_MODE;
            if (*mbmi).ref_frame[1] as i32 != INTRA_FRAME as i32 {
                if motion_allowed as i32 == WARPED_CAUSAL as i32 {
                    update_cdf(
                        ((*fc).motion_mode_cdf[bsize as usize]).as_mut_ptr(),
                        (*mbmi).motion_mode as i8,
                        MOTION_MODES as i32,
                    );
                } else if motion_allowed as i32 == OBMC_CAUSAL as i32 {
                    update_cdf(
                        ((*fc).obmc_cdf[bsize as usize]).as_mut_ptr(),
                        ((*mbmi).motion_mode as i32 == OBMC_CAUSAL as i32) as i32 as i8,
                        2,
                    );
                }
            }
            if has_second_ref(mbmi) != 0 {
                if cfg!(debug_assertions) as i32 != 0
                    && !((*current_frame).reference_mode as i32 != SINGLE_REFERENCE as i32
                        && is_inter_compound_mode((*mbmi).mode) != 0
                        && (*mbmi).motion_mode as i32 == SIMPLE_TRANSLATION as i32)
                {
                    crate::platform::ferrisma_assert_fail(
                        b"current_frame->reference_mode != SINGLE_REFERENCE && is_inter_compound_mode(mbmi->mode) && mbmi->motion_mode == SIMPLE_TRANSLATION\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1277 as u32,
                        (::core::mem::transmute::<
                            [u8; 13],
                            [core::ffi::c_char; 13],
                        >(*b"update_stats\0"))
                            .as_ptr(),
                    );
                } else {
                };
                let masked_compound_used: i32 = (is_any_masked_compound_used(bsize) != 0
                    && (*(*cm).seq_params).enable_masked_compound as i32 != 0)
                    as i32;
                if masked_compound_used != 0 {
                    let comp_group_idx_ctx: i32 = get_comp_group_idx_context(xd) as i32;
                    update_cdf(
                        ((*fc).comp_group_idx_cdf[comp_group_idx_ctx as usize]).as_mut_ptr(),
                        (*mbmi).comp_group_idx() as i8,
                        2,
                    );
                }
                if (*mbmi).comp_group_idx() as i32 == 0 {
                    let comp_index_ctx: i32 = get_comp_index_context(cm, xd) as i32;
                    update_cdf(
                        ((*fc).compound_index_cdf[comp_index_ctx as usize]).as_mut_ptr(),
                        (*mbmi).compound_idx() as i8,
                        2,
                    );
                } else {
                    if cfg!(debug_assertions) as i32 != 0 && masked_compound_used == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"masked_compound_used\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1298 as u32,
                            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                                *b"update_stats\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    if is_interinter_compound_used(COMPOUND_WEDGE as i32 as COMPOUND_TYPE, bsize)
                        != 0
                    {
                        update_cdf(
                            ((*fc).compound_type_cdf[bsize as usize]).as_mut_ptr(),
                            ((*mbmi).interinter_comp.type_0 as i32 - COMPOUND_WEDGE as i32) as i8,
                            MASKED_COMPOUND_TYPES as i32,
                        );
                    }
                }
            }
            if (*mbmi).interinter_comp.type_0 as i32 == COMPOUND_WEDGE as i32 {
                if is_interinter_compound_used(COMPOUND_WEDGE as i32 as COMPOUND_TYPE, bsize) != 0 {
                    update_cdf(
                        ((*fc).wedge_idx_cdf[bsize as usize]).as_mut_ptr(),
                        (*mbmi).interinter_comp.wedge_index,
                        16,
                    );
                }
            }
        }
    }
    if inter_block != 0
        && (*cm).features.interp_filter as i32 == SWITCHABLE as i32
        && av1_is_interp_needed(xd) != 0
    {
        update_filter_type_cdf(xd, mbmi, (*(*cm).seq_params).enable_dual_filter as i32);
    }
    if inter_block != 0
        && segfeature_active(
            &(*cm).seg,
            (*mbmi).segment_id(),
            SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
        ) == 0
    {
        let mode: PREDICTION_MODE = (*mbmi).mode;
        let mode_ctx: i16 = av1_mode_context_analyzer(
            ((*mbmi_ext).mode_context).as_ptr(),
            ((*mbmi).ref_frame).as_ptr(),
        ) as i16;
        if has_second_ref(mbmi) != 0 {
            update_cdf(
                ((*fc).inter_compound_mode_cdf[mode_ctx as usize]).as_mut_ptr(),
                (mode as i32 - NEAREST_NEARESTMV as i32) as u8 as i8,
                1 + NEW_NEWMV as i32 - NEAREST_NEARESTMV as i32,
            );
        } else {
            av1_update_inter_mode_stats(fc, counts, mode, mode_ctx);
        }
        let new_mv: i32 =
            ((*mbmi).mode as i32 == NEWMV as i32 || (*mbmi).mode as i32 == NEW_NEWMV as i32) as i32;
        if new_mv != 0 {
            let ref_frame_type_0: u8 = av1_ref_frame_type(((*mbmi).ref_frame).as_ptr()) as u8;
            let mut idx: i32 = 0;
            while idx < 2 {
                if (*mbmi_ext).ref_mv_count[ref_frame_type_0 as usize] as i32 > idx + 1 {
                    let drl_ctx: u8 = av1_drl_ctx(
                        ((*mbmi_ext).weight[ref_frame_type_0 as usize]).as_ptr(),
                        idx,
                    ) as u8;
                    update_cdf(
                        ((*fc).drl_cdf[drl_ctx as usize]).as_mut_ptr(),
                        ((*mbmi).ref_mv_idx() as i32 != idx) as i32 as i8,
                        2,
                    );
                    if (*mbmi).ref_mv_idx() as i32 == idx {
                        break;
                    }
                }
                idx += 1;
            }
        }
        if have_nearmv_in_inter_mode((*mbmi).mode) != 0 {
            let ref_frame_type_1: u8 = av1_ref_frame_type(((*mbmi).ref_frame).as_ptr()) as u8;
            let mut idx_0: i32 = 1;
            while idx_0 < 3 {
                if (*mbmi_ext).ref_mv_count[ref_frame_type_1 as usize] as i32 > idx_0 + 1 {
                    let drl_ctx_0: u8 = av1_drl_ctx(
                        ((*mbmi_ext).weight[ref_frame_type_1 as usize]).as_ptr(),
                        idx_0,
                    ) as u8;
                    update_cdf(
                        ((*fc).drl_cdf[drl_ctx_0 as usize]).as_mut_ptr(),
                        ((*mbmi).ref_mv_idx() as i32 != idx_0 - 1) as i32 as i8,
                        2,
                    );
                    if (*mbmi).ref_mv_idx() as i32 == idx_0 - 1 {
                        break;
                    }
                }
                idx_0 += 1;
            }
        }
        if have_newmv_in_inter_mode((*mbmi).mode) != 0 {
            let allow_hp: i32 = if (*cm).features.cur_frame_force_integer_mv as i32 != 0 {
                MV_SUBPEL_NONE as i32 as i32
            } else {
                (*cm).features.allow_high_precision_mv as i32
            };
            if new_mv != 0 {
                let mut ref_0: i32 = 0;
                while ref_0 < 1 + has_second_ref(mbmi) {
                    let ref_mv: int_mv = av1_get_ref_mv(x, ref_0) as int_mv;
                    av1_update_mv_stats(
                        &(*((*mbmi).mv).as_ptr().offset(ref_0 as isize)).as_mv,
                        &ref_mv.as_mv,
                        &raw mut (*fc).nmvc,
                        allow_hp as MvSubpelPrecision,
                    );
                    ref_0 += 1;
                }
            } else if (*mbmi).mode as i32 == NEAREST_NEWMV as i32
                || (*mbmi).mode as i32 == NEAR_NEWMV as i32
            {
                let ref_1: i32 = 1;
                let ref_mv_0: int_mv = av1_get_ref_mv(x, ref_1) as int_mv;
                av1_update_mv_stats(
                    &(*((*mbmi).mv).as_ptr().offset(ref_1 as isize)).as_mv,
                    &ref_mv_0.as_mv,
                    &raw mut (*fc).nmvc,
                    allow_hp as MvSubpelPrecision,
                );
            } else if (*mbmi).mode as i32 == NEW_NEARESTMV as i32
                || (*mbmi).mode as i32 == NEW_NEARMV as i32
            {
                let ref_2: i32 = 0;
                let ref_mv_1: int_mv = av1_get_ref_mv(x, ref_2) as int_mv;
                av1_update_mv_stats(
                    &(*((*mbmi).mv).as_ptr().offset(ref_2 as isize)).as_mv,
                    &ref_mv_1.as_mv,
                    &raw mut (*fc).nmvc,
                    allow_hp as MvSubpelPrecision,
                );
            }
        }
    }
}
unsafe extern "C-unwind" fn encode_b(
    cpi: *const AV1_COMP,
    tile_data: *mut TileDataEnc,
    td: *mut ThreadData,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    dry_run: RUN_TYPE,
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
    ctx: *mut PICK_MODE_CONTEXT,
    rate: *mut i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let tile: *mut TileInfo = &raw mut (*tile_data).tile_info;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let subsampling_x: i32 = (*(*cm).seq_params).subsampling_x;
    let subsampling_y: i32 = (*(*cm).seq_params).subsampling_y;
    av1_set_offsets_without_segment_id(cpi, tile, x, mi_row, mi_col, bsize);
    let origin_mult: i32 = (*x).rdmult;
    setup_block_rdmult(
        cpi,
        x,
        mi_row,
        mi_col,
        bsize,
        NO_AQ as i32 as AQ_MODE,
        0 as *mut MB_MODE_INFO,
    );
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    (*mbmi).partition = partition;
    av1_update_state(cpi, td, ctx, mi_row, mi_col, bsize, dry_run);
    if dry_run == 0 {
        set_cb_offsets(
            ((*(*x).mbmi_ext_frame).cb_offset).as_mut_ptr(),
            (*x).cb_offset[PLANE_TYPE_Y as i32 as usize],
            (*x).cb_offset[PLANE_TYPE_UV as i32 as usize],
        );
        if cfg!(debug_assertions) as i32 != 0
            && !(((*x).cb_offset[PLANE_TYPE_Y as i32 as usize] as i32)
                < 1 << num_pels_log2_lookup[(*(*cpi).common.seq_params).sb_size as usize] as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"x->cb_offset[PLANE_TYPE_Y] < (1 << num_pels_log2_lookup[cpi->common.seq_params->sb_size])\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                1445 as u32,
                (::core::mem::transmute::<
                    [u8; 9],
                    [core::ffi::c_char; 9],
                >(*b"encode_b\0"))
                    .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !(((*x).cb_offset[PLANE_TYPE_UV as i32 as usize] as i32)
                < 1 << num_pels_log2_lookup[(*(*cpi).common.seq_params).sb_size as usize] as i32
                    >> subsampling_x + subsampling_y)
        {
            crate::platform::ferrisma_assert_fail(
                b"x->cb_offset[PLANE_TYPE_UV] < ((1 << num_pels_log2_lookup[cpi->common.seq_params->sb_size]) >> (subsampling_x + subsampling_y))\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                1448 as u32,
                (::core::mem::transmute::<
                    [u8; 9],
                    [core::ffi::c_char; 9],
                >(*b"encode_b\0"))
                    .as_ptr(),
            );
        } else {
        };
    }
    encode_superblock(cpi, tile_data, td, tp, dry_run, bsize, rate);
    if dry_run == 0 {
        update_cb_offsets(x, bsize, subsampling_x, subsampling_y);
        if bsize as i32 == (*(*cpi).common.seq_params).sb_size as i32
            && (*mbmi).skip_txfm as i32 == 1
            && (*cm).delta_q_info.delta_lf_present_flag != 0
        {
            let frame_lf_count: i32 = if av1_num_planes(cm) > 1 {
                FRAME_LF_COUNT
            } else {
                FRAME_LF_COUNT - 2
            };
            let mut lf_id: i32 = 0;
            while lf_id < frame_lf_count {
                (*mbmi).delta_lf[lf_id as usize] = (*xd).delta_lf[lf_id as usize];
                lf_id += 1;
            }
            (*mbmi).delta_lf_from_base = (*xd).delta_lf_from_base;
        }
        if has_second_ref(mbmi) != 0 {
            if (*mbmi).compound_idx() as i32 == 0
                || (*mbmi).interinter_comp.type_0 as i32 == COMPOUND_AVERAGE as i32
            {
                (*mbmi).set_comp_group_idx(0 as u8 as u8);
            } else {
                (*mbmi).set_comp_group_idx(1 as u8 as u8);
            }
        }
        let super_block_upper_left: i32 = (mi_row & (*(*cm).seq_params).mib_size - 1 == 0
            && mi_col & (*(*cm).seq_params).mib_size - 1 == 0)
            as i32;
        let delta_q_info: *const DeltaQInfo = &(*cm).delta_q_info;
        if (*delta_q_info).delta_q_present_flag != 0
            && (bsize as i32 != (*(*cm).seq_params).sb_size as i32 || (*mbmi).skip_txfm == 0)
            && super_block_upper_left != 0
        {
            (*xd).current_base_qindex = (*mbmi).current_qindex;
            if (*delta_q_info).delta_lf_present_flag != 0 {
                if (*delta_q_info).delta_lf_multi != 0 {
                    let frame_lf_count_0: i32 = if av1_num_planes(cm) > 1 {
                        FRAME_LF_COUNT
                    } else {
                        FRAME_LF_COUNT - 2
                    };
                    let mut lf_id_0: i32 = 0;
                    while lf_id_0 < frame_lf_count_0 {
                        (*xd).delta_lf[lf_id_0 as usize] = (*mbmi).delta_lf[lf_id_0 as usize];
                        lf_id_0 += 1;
                    }
                } else {
                    (*xd).delta_lf_from_base = (*mbmi).delta_lf_from_base;
                }
            }
        }
        let rdc: *mut RD_COUNTS = &raw mut (*td).rd_counts;
        if (*mbmi).skip_mode() != 0 {
            if cfg!(debug_assertions) as i32 != 0 && frame_is_intra_only(cm) != 0 {
                crate::platform::ferrisma_assert_fail(
                    b"!frame_is_intra_only(cm)\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1495 as u32,
                    (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"encode_b\0"))
                        .as_ptr(),
                );
            } else {
            };
            (*rdc).skip_mode_used_flag = 1;
            if (*cm).current_frame.reference_mode as i32 == REFERENCE_MODE_SELECT as i32 {
                if cfg!(debug_assertions) as i32 != 0 && has_second_ref(mbmi) == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"has_second_ref(mbmi)\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1498 as u32,
                        (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"encode_b\0"))
                            .as_ptr(),
                    );
                } else {
                };
                (*rdc).compound_ref_used_flag = 1;
            }
            set_ref_ptrs(cm, xd, (*mbmi).ref_frame[0], (*mbmi).ref_frame[1]);
        } else {
            let seg_ref_active: i32 = segfeature_active(
                &(*cm).seg,
                (*mbmi).segment_id(),
                SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
            ) as i32;
            if seg_ref_active == 0 {
                if is_inter_block(mbmi) != 0 {
                    av1_collect_neighbors_ref_counts(xd);
                    if (*cm).current_frame.reference_mode as i32 == REFERENCE_MODE_SELECT as i32 {
                        if has_second_ref(mbmi) != 0 {
                            (*rdc).compound_ref_used_flag = 1;
                        }
                    }
                    set_ref_ptrs(cm, xd, (*mbmi).ref_frame[0], (*mbmi).ref_frame[1]);
                }
            }
        }
        if (*tile_data).allow_update_cdf != 0 {
            update_stats(&(*cpi).common, td);
        }
        if (*cpi).sf.inter_sf.prune_obmc_prob_thresh > 0
            && (*cpi).sf.inter_sf.prune_obmc_prob_thresh < i32::MAX
            || (*cm).features.allow_warped_motion as i32 != 0
                && (*cpi).sf.inter_sf.prune_warped_prob_thresh > 0
        {
            let inter_block: i32 = is_inter_block(mbmi) as i32;
            let seg_ref_active_0: i32 = segfeature_active(
                &(*cm).seg,
                (*mbmi).segment_id(),
                SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
            ) as i32;
            if seg_ref_active_0 == 0 && inter_block != 0 {
                let motion_allowed: MOTION_MODE =
                    (if (*cm).features.switchable_motion_mode as i32 != 0 {
                        motion_mode_allowed(
                            (*xd).global_motion,
                            xd,
                            mbmi,
                            (*cm).features.allow_warped_motion as i32,
                        ) as i32
                    } else {
                        SIMPLE_TRANSLATION as i32
                    }) as MOTION_MODE;
                if (*mbmi).ref_frame[1] as i32 != INTRA_FRAME as i32 {
                    if motion_allowed as i32 >= OBMC_CAUSAL as i32 {
                        (*td).rd_counts.obmc_used[bsize as usize]
                            [((*mbmi).motion_mode as i32 == OBMC_CAUSAL as i32) as i32 as usize] +=
                            1;
                    }
                    if motion_allowed as i32 == WARPED_CAUSAL as i32 {
                        (*td).rd_counts.warped_used[((*mbmi).motion_mode as i32
                            == WARPED_CAUSAL as i32)
                            as i32 as usize] += 1;
                    }
                }
            }
        }
    }
    av1_copy_mbmi_ext_to_mbmi_ext_frame(
        (*x).mbmi_ext_frame,
        &raw mut (*x).mbmi_ext,
        av1_ref_frame_type(((**((*xd).mi).offset(0)).ref_frame).as_mut_ptr()) as u8,
    );
    (*x).rdmult = origin_mult;
}
unsafe extern "C-unwind" fn encode_sb(
    cpi: *const AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    dry_run: RUN_TYPE,
    bsize: BLOCK_SIZE,
    pc_tree: *mut PC_TREE,
    rate: *mut i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            1588 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"encode_sb\0")).as_ptr(),
        );
    } else {
    };
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            1593 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"encode_sb\0")).as_ptr(),
        );
    } else {
    };
    let hbs: i32 = mi_size_wide[bsize as usize] as i32 / 2;
    let is_partition_root: i32 = (bsize as i32 >= BLOCK_8X8 as i32) as i32;
    let ctx: i32 = if is_partition_root != 0 {
        partition_plane_context(xd, mi_row, mi_col, bsize) as i32
    } else {
        -1
    };
    let partition: PARTITION_TYPE = (*pc_tree).partitioning;
    let subsize: BLOCK_SIZE = get_partition_subsize(bsize, partition) as BLOCK_SIZE;
    let quarter_step: i32 = mi_size_wide[bsize as usize] as i32 / 4;
    let mut i: i32 = 0;
    let bsize2: BLOCK_SIZE = get_partition_subsize(bsize, PARTITION_SPLIT as i32 as PARTITION_TYPE);
    if mi_row >= (*mi_params).mi_rows || mi_col >= (*mi_params).mi_cols {
        return;
    }
    if subsize as i32 == BLOCK_INVALID as i32 {
        return;
    }
    if dry_run == 0 && ctx >= 0 {
        let has_rows: i32 = (mi_row + hbs < (*mi_params).mi_rows) as i32;
        let has_cols: i32 = (mi_col + hbs < (*mi_params).mi_cols) as i32;
        if has_rows != 0 && has_cols != 0 {
            if (*tile_data).allow_update_cdf != 0 {
                let fc: *mut FRAME_CONTEXT = (*xd).tile_ctx;
                update_cdf(
                    ((*fc).partition_cdf[ctx as usize]).as_mut_ptr(),
                    partition as i8,
                    partition_cdf_length(bsize),
                );
            }
        }
    }
    match partition as i32 {
        0 => {
            encode_b(
                cpi,
                tile_data,
                td,
                tp,
                mi_row,
                mi_col,
                dry_run,
                subsize,
                partition,
                (*pc_tree).none,
                rate,
            );
        }
        2 => {
            encode_b(
                cpi,
                tile_data,
                td,
                tp,
                mi_row,
                mi_col,
                dry_run,
                subsize,
                partition,
                (*pc_tree).vertical[0],
                rate,
            );
            if mi_col + hbs < (*mi_params).mi_cols {
                encode_b(
                    cpi,
                    tile_data,
                    td,
                    tp,
                    mi_row,
                    mi_col + hbs,
                    dry_run,
                    subsize,
                    partition,
                    (*pc_tree).vertical[1],
                    rate,
                );
            }
        }
        1 => {
            encode_b(
                cpi,
                tile_data,
                td,
                tp,
                mi_row,
                mi_col,
                dry_run,
                subsize,
                partition,
                (*pc_tree).horizontal[0],
                rate,
            );
            if mi_row + hbs < (*mi_params).mi_rows {
                encode_b(
                    cpi,
                    tile_data,
                    td,
                    tp,
                    mi_row + hbs,
                    mi_col,
                    dry_run,
                    subsize,
                    partition,
                    (*pc_tree).horizontal[1],
                    rate,
                );
            }
        }
        3 => {
            encode_sb(
                cpi,
                td,
                tile_data,
                tp,
                mi_row,
                mi_col,
                dry_run,
                subsize,
                (*pc_tree).split[0],
                rate,
            );
            encode_sb(
                cpi,
                td,
                tile_data,
                tp,
                mi_row,
                mi_col + hbs,
                dry_run,
                subsize,
                (*pc_tree).split[1],
                rate,
            );
            encode_sb(
                cpi,
                td,
                tile_data,
                tp,
                mi_row + hbs,
                mi_col,
                dry_run,
                subsize,
                (*pc_tree).split[2],
                rate,
            );
            encode_sb(
                cpi,
                td,
                tile_data,
                tp,
                mi_row + hbs,
                mi_col + hbs,
                dry_run,
                subsize,
                (*pc_tree).split[3],
                rate,
            );
        }
        4 => {
            encode_b(
                cpi,
                tile_data,
                td,
                tp,
                mi_row,
                mi_col,
                dry_run,
                bsize2,
                partition,
                (*pc_tree).horizontala[0],
                rate,
            );
            encode_b(
                cpi,
                tile_data,
                td,
                tp,
                mi_row,
                mi_col + hbs,
                dry_run,
                bsize2,
                partition,
                (*pc_tree).horizontala[1],
                rate,
            );
            encode_b(
                cpi,
                tile_data,
                td,
                tp,
                mi_row + hbs,
                mi_col,
                dry_run,
                subsize,
                partition,
                (*pc_tree).horizontala[2],
                rate,
            );
        }
        5 => {
            encode_b(
                cpi,
                tile_data,
                td,
                tp,
                mi_row,
                mi_col,
                dry_run,
                subsize,
                partition,
                (*pc_tree).horizontalb[0],
                rate,
            );
            encode_b(
                cpi,
                tile_data,
                td,
                tp,
                mi_row + hbs,
                mi_col,
                dry_run,
                bsize2,
                partition,
                (*pc_tree).horizontalb[1],
                rate,
            );
            encode_b(
                cpi,
                tile_data,
                td,
                tp,
                mi_row + hbs,
                mi_col + hbs,
                dry_run,
                bsize2,
                partition,
                (*pc_tree).horizontalb[2],
                rate,
            );
        }
        6 => {
            encode_b(
                cpi,
                tile_data,
                td,
                tp,
                mi_row,
                mi_col,
                dry_run,
                bsize2,
                partition,
                (*pc_tree).verticala[0],
                rate,
            );
            encode_b(
                cpi,
                tile_data,
                td,
                tp,
                mi_row + hbs,
                mi_col,
                dry_run,
                bsize2,
                partition,
                (*pc_tree).verticala[1],
                rate,
            );
            encode_b(
                cpi,
                tile_data,
                td,
                tp,
                mi_row,
                mi_col + hbs,
                dry_run,
                subsize,
                partition,
                (*pc_tree).verticala[2],
                rate,
            );
        }
        7 => {
            encode_b(
                cpi,
                tile_data,
                td,
                tp,
                mi_row,
                mi_col,
                dry_run,
                subsize,
                partition,
                (*pc_tree).verticalb[0],
                rate,
            );
            encode_b(
                cpi,
                tile_data,
                td,
                tp,
                mi_row,
                mi_col + hbs,
                dry_run,
                bsize2,
                partition,
                (*pc_tree).verticalb[1],
                rate,
            );
            encode_b(
                cpi,
                tile_data,
                td,
                tp,
                mi_row + hbs,
                mi_col + hbs,
                dry_run,
                bsize2,
                partition,
                (*pc_tree).verticalb[2],
                rate,
            );
        }
        8 => {
            i = 0;
            while i < SUB_PARTITIONS_PART4 {
                let this_mi_row: i32 = mi_row + i * quarter_step;
                if i > 0 && this_mi_row >= (*mi_params).mi_rows {
                    break;
                }
                encode_b(
                    cpi,
                    tile_data,
                    td,
                    tp,
                    this_mi_row,
                    mi_col,
                    dry_run,
                    subsize,
                    partition,
                    (*pc_tree).horizontal4[i as usize],
                    rate,
                );
                i += 1;
            }
        }
        9 => {
            i = 0;
            while i < SUB_PARTITIONS_PART4 {
                let this_mi_col: i32 = mi_col + i * quarter_step;
                if i > 0 && this_mi_col >= (*mi_params).mi_cols {
                    break;
                }
                encode_b(
                    cpi,
                    tile_data,
                    td,
                    tp,
                    mi_row,
                    this_mi_col,
                    dry_run,
                    subsize,
                    partition,
                    (*pc_tree).vertical4[i as usize],
                    rate,
                );
                i += 1;
            }
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid partition type.\"\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1711 as u32,
                    (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"encode_sb\0"))
                        .as_ptr(),
                );
            } else {
            };
        }
    }
    update_ext_partition_context(xd, mi_row, mi_col, subsize, bsize, partition);
}
#[inline]
unsafe extern "C-unwind" fn is_adjust_var_based_part_enabled(
    cm: *mut AV1_COMMON,
    part_sf: *const PARTITION_SPEED_FEATURES,
    bsize: BLOCK_SIZE,
) -> i32 {
    if (*part_sf).partition_search_type as i32 != VAR_BASED_PARTITION as i32 {
        return 0;
    }
    if (*part_sf).adjust_var_based_rd_partitioning == 0
        || (*part_sf).adjust_var_based_rd_partitioning > 2
    {
        return 0;
    }
    if bsize as i32 <= BLOCK_32X32 as i32 {
        return 1;
    }
    if (*part_sf).adjust_var_based_rd_partitioning == 2 {
        let is_larger_qindex: i32 = ((*cm).quant_params.base_qindex > 190) as i32;
        let is_360p_or_larger: i32 = ((if (*cm).width < (*cm).height {
            (*cm).width
        } else {
            (*cm).height
        }) >= 360) as i32;
        return (is_360p_or_larger != 0
            && is_larger_qindex != 0
            && bsize as i32 == BLOCK_64X64 as i32) as i32;
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_rd_use_partition")]
pub unsafe extern "C-unwind" fn av1_rd_use_partition(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    mib: *mut *mut MB_MODE_INFO,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    rate: *mut i32,
    dist: *mut i64,
    do_recon: i32,
    pc_tree: *mut PC_TREE,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let tile_info: *mut TileInfo = &raw mut (*tile_data).tile_info;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let bs: i32 = mi_size_wide[bsize as usize] as i32;
    let hbs: i32 = bs / 2;
    let pl: i32 = if bsize as i32 >= BLOCK_8X8 as i32 {
        partition_plane_context(xd, mi_row, mi_col, bsize) as i32
    } else {
        0
    };
    let partition: PARTITION_TYPE = (if bsize as i32 >= BLOCK_8X8 as i32 {
        get_partition(cm, mi_row, mi_col, bsize) as i32
    } else {
        PARTITION_NONE as i32
    }) as PARTITION_TYPE;
    let subsize: BLOCK_SIZE = get_partition_subsize(bsize, partition) as BLOCK_SIZE;
    let mut x_ctx: RD_SEARCH_MACROBLOCK_CONTEXT = RD_SEARCH_MACROBLOCK_CONTEXT {
        a: [0; 96],
        l: [0; 96],
        sa: [0; 32],
        sl: [0; 32],
        p_ta: 0 as *mut TXFM_CONTEXT,
        p_tl: 0 as *mut TXFM_CONTEXT,
        ta: [0; 32],
        tl: [0; 32],
    };
    let mut last_part_rdc: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut none_rdc: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut chosen_rdc: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut invalid_rdc: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let bs_type: BLOCK_SIZE = (**mib.offset(0)).bsize;
    let mut use_partition_none: i32 = 0;
    (*x).try_merge_partition = 0;
    if ((*pc_tree).none).is_null() {
        (*pc_tree).none = av1_alloc_pmc(cpi, bsize, &raw mut (*td).shared_coeff_buf);
        if ((*pc_tree).none).is_null() {
            aom_internal_error(
                (*xd).error_info as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate PICK_MODE_CONTEXT\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    let ctx_none: *mut PICK_MODE_CONTEXT = (*pc_tree).none;
    if mi_row >= (*mi_params).mi_rows || mi_col >= (*mi_params).mi_cols {
        return;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(mi_size_wide[bsize as usize] as i32 == mi_size_high[bsize as usize] as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_size_wide[bsize] == mi_size_high[bsize]\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            1803 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_rd_use_partition\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(bsize as i32 >= (*cpi).sf.part_sf.default_min_partition_size as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"bsize >= cpi->sf.part_sf.default_min_partition_size\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            1805 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_rd_use_partition\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    av1_invalid_rd_stats(&raw mut last_part_rdc);
    av1_invalid_rd_stats(&raw mut none_rdc);
    av1_invalid_rd_stats(&raw mut chosen_rdc);
    av1_invalid_rd_stats(&raw mut invalid_rdc);
    (*pc_tree).partitioning = partition;
    (*xd).above_txfm_context = (*((*cm).above_contexts.txfm)
        .offset((*tile_info).tile_row as isize))
    .offset(mi_col as isize);
    (*xd).left_txfm_context = ((*xd).left_txfm_context_buffer)
        .as_mut_ptr()
        .offset((mi_row & MAX_MIB_MASK) as isize);
    av1_save_context(x, &raw mut x_ctx, mi_row, mi_col, bsize, num_planes);
    if bsize as i32 == BLOCK_16X16 as i32 && (*cpi).vaq_refresh != 0 {
        av1_set_offsets(cpi, tile_info, x, mi_row, mi_col, bsize);
        (*x).mb_energy = av1_log_block_var(cpi, x, bsize);
    }
    let orig_rdmult: i32 = (*x).rdmult;
    setup_block_rdmult(
        cpi,
        x,
        mi_row,
        mi_col,
        bsize,
        NO_AQ as i32 as AQ_MODE,
        0 as *mut MB_MODE_INFO,
    );
    if partition as i32 != PARTITION_NONE as i32
        && is_adjust_var_based_part_enabled(cm, &raw mut (*cpi).sf.part_sf, bsize) != 0
        && (mi_row + hbs < (*mi_params).mi_rows && mi_col + hbs < (*mi_params).mi_cols)
    {
        if cfg!(debug_assertions) as i32 != 0
            && !(bsize as i32 > (*cpi).sf.part_sf.default_min_partition_size as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"bsize > cpi->sf.part_sf.default_min_partition_size\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                1833 as u32,
                (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                    *b"av1_rd_use_partition\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (**mib.offset(0)).bsize = bsize;
        (*pc_tree).partitioning = PARTITION_NONE as i32 as PARTITION_TYPE;
        (*x).try_merge_partition = 1;
        pick_sb_modes(
            cpi,
            tile_data,
            x,
            mi_row,
            mi_col,
            &raw mut none_rdc,
            PARTITION_NONE as i32 as PARTITION_TYPE,
            bsize,
            ctx_none,
            invalid_rdc,
        );
        if none_rdc.rate < i32::MAX {
            none_rdc.rate +=
                (*mode_costs).partition_cost[pl as usize][PARTITION_NONE as i32 as usize];
            none_rdc.rdcost = (none_rdc.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
                >> 9)
                + none_rdc.dist * (1 << RDDIV_BITS) as i64;
        }
        if none_rdc.rate < i32::MAX && none_rdc.skip_txfm as i32 == 1 {
            use_partition_none = 1;
        }
        av1_restore_context(x, &raw mut x_ctx, mi_row, mi_col, bsize, num_planes);
        (**mib.offset(0)).bsize = bs_type;
        (*pc_tree).partitioning = partition;
    }
    let mut i: i32 = 0;
    while i < SUB_PARTITIONS_SPLIT {
        (*pc_tree).split[i as usize] = av1_alloc_pc_tree_node(subsize) as *mut PC_TREE;
        if ((*pc_tree).split[i as usize]).is_null() {
            aom_internal_error(
                (*xd).error_info as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate PC_TREE\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        (*(*pc_tree).split[i as usize]).index = i;
        i += 1;
    }
    let current_block_88: u64;
    match partition as i32 {
        0 => {
            pick_sb_modes(
                cpi,
                tile_data,
                x,
                mi_row,
                mi_col,
                &raw mut last_part_rdc,
                PARTITION_NONE as i32 as PARTITION_TYPE,
                bsize,
                ctx_none,
                invalid_rdc,
            );
            current_block_88 = 2;
        }
        1 => {
            if use_partition_none != 0 {
                av1_invalid_rd_stats(&raw mut last_part_rdc);
            } else {
                let mut i_0: i32 = 0;
                while i_0 < SUB_PARTITIONS_RECT {
                    (*pc_tree).horizontal[i_0 as usize] =
                        av1_alloc_pmc(cpi, subsize, &raw mut (*td).shared_coeff_buf);
                    if ((*pc_tree).horizontal[i_0 as usize]).is_null() {
                        aom_internal_error(
                            (*xd).error_info as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate PICK_MODE_CONTEXT\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                    i_0 += 1;
                }
                pick_sb_modes(
                    cpi,
                    tile_data,
                    x,
                    mi_row,
                    mi_col,
                    &raw mut last_part_rdc,
                    PARTITION_HORZ as i32 as PARTITION_TYPE,
                    subsize,
                    (*pc_tree).horizontal[0],
                    invalid_rdc,
                );
                if last_part_rdc.rate != i32::MAX
                    && bsize as i32 >= BLOCK_8X8 as i32
                    && mi_row + hbs < (*mi_params).mi_rows
                {
                    let mut tmp_rdc: RD_STATS = RD_STATS {
                        rate: 0,
                        zero_rate: 0,
                        dist: 0,
                        rdcost: 0,
                        sse: 0,
                        skip_txfm: 0,
                    };
                    let ctx_h: *const PICK_MODE_CONTEXT = (*pc_tree).horizontal[0];
                    av1_init_rd_stats(&raw mut tmp_rdc);
                    av1_update_state(cpi, td, ctx_h, mi_row, mi_col, subsize, 1 as RUN_TYPE);
                    encode_superblock(
                        cpi,
                        tile_data,
                        td,
                        tp,
                        DRY_RUN_NORMAL as i32 as RUN_TYPE,
                        subsize,
                        0 as *mut i32,
                    );
                    pick_sb_modes(
                        cpi,
                        tile_data,
                        x,
                        mi_row + hbs,
                        mi_col,
                        &raw mut tmp_rdc,
                        PARTITION_HORZ as i32 as PARTITION_TYPE,
                        subsize,
                        (*pc_tree).horizontal[1],
                        invalid_rdc,
                    );
                    if tmp_rdc.rate == i32::MAX || tmp_rdc.dist == i64::MAX as i64 {
                        av1_invalid_rd_stats(&raw mut last_part_rdc);
                    } else {
                        last_part_rdc.rate += tmp_rdc.rate;
                        last_part_rdc.dist += tmp_rdc.dist;
                        last_part_rdc.rdcost += tmp_rdc.rdcost;
                    }
                }
            }
            current_block_88 = 2;
        }
        2 => {
            if use_partition_none != 0 {
                av1_invalid_rd_stats(&raw mut last_part_rdc);
            } else {
                let mut i_1: i32 = 0;
                while i_1 < SUB_PARTITIONS_RECT {
                    (*pc_tree).vertical[i_1 as usize] =
                        av1_alloc_pmc(cpi, subsize, &raw mut (*td).shared_coeff_buf);
                    if ((*pc_tree).vertical[i_1 as usize]).is_null() {
                        aom_internal_error(
                            (*xd).error_info as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate PICK_MODE_CONTEXT\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                    i_1 += 1;
                }
                pick_sb_modes(
                    cpi,
                    tile_data,
                    x,
                    mi_row,
                    mi_col,
                    &raw mut last_part_rdc,
                    PARTITION_VERT as i32 as PARTITION_TYPE,
                    subsize,
                    (*pc_tree).vertical[0],
                    invalid_rdc,
                );
                if last_part_rdc.rate != i32::MAX
                    && bsize as i32 >= BLOCK_8X8 as i32
                    && mi_col + hbs < (*mi_params).mi_cols
                {
                    let mut tmp_rdc_0: RD_STATS = RD_STATS {
                        rate: 0,
                        zero_rate: 0,
                        dist: 0,
                        rdcost: 0,
                        sse: 0,
                        skip_txfm: 0,
                    };
                    let ctx_v: *const PICK_MODE_CONTEXT = (*pc_tree).vertical[0];
                    av1_init_rd_stats(&raw mut tmp_rdc_0);
                    av1_update_state(cpi, td, ctx_v, mi_row, mi_col, subsize, 1 as RUN_TYPE);
                    encode_superblock(
                        cpi,
                        tile_data,
                        td,
                        tp,
                        DRY_RUN_NORMAL as i32 as RUN_TYPE,
                        subsize,
                        0 as *mut i32,
                    );
                    pick_sb_modes(
                        cpi,
                        tile_data,
                        x,
                        mi_row,
                        mi_col + hbs,
                        &raw mut tmp_rdc_0,
                        PARTITION_VERT as i32 as PARTITION_TYPE,
                        subsize,
                        (*pc_tree).vertical[(bsize as i32 > BLOCK_8X8 as i32) as i32 as usize],
                        invalid_rdc,
                    );
                    if tmp_rdc_0.rate == i32::MAX || tmp_rdc_0.dist == i64::MAX as i64 {
                        av1_invalid_rd_stats(&raw mut last_part_rdc);
                    } else {
                        last_part_rdc.rate += tmp_rdc_0.rate;
                        last_part_rdc.dist += tmp_rdc_0.dist;
                        last_part_rdc.rdcost += tmp_rdc_0.rdcost;
                    }
                }
            }
            current_block_88 = 2;
        }
        3 => {
            if use_partition_none != 0 {
                av1_invalid_rd_stats(&raw mut last_part_rdc);
            } else {
                last_part_rdc.rate = 0;
                last_part_rdc.dist = 0 as i64;
                last_part_rdc.rdcost = 0 as i64;
                let mut i_2: i32 = 0;
                while i_2 < SUB_PARTITIONS_SPLIT {
                    let x_idx: i32 = (i_2 & 1) * hbs;
                    let y_idx: i32 = (i_2 >> 1) * hbs;
                    let jj: i32 = i_2 >> 1;
                    let ii: i32 = i_2 & 0x1;
                    let mut tmp_rdc_1: RD_STATS = RD_STATS {
                        rate: 0,
                        zero_rate: 0,
                        dist: 0,
                        rdcost: 0,
                        sse: 0,
                        skip_txfm: 0,
                    };
                    if !(mi_row + y_idx >= (*mi_params).mi_rows
                        || mi_col + x_idx >= (*mi_params).mi_cols)
                    {
                        av1_init_rd_stats(&raw mut tmp_rdc_1);
                        av1_rd_use_partition(
                            cpi,
                            td,
                            tile_data,
                            mib.offset((jj * hbs * (*mi_params).mi_stride) as isize)
                                .offset((ii * hbs) as isize),
                            tp,
                            mi_row + y_idx,
                            mi_col + x_idx,
                            subsize,
                            &raw mut tmp_rdc_1.rate,
                            &raw mut tmp_rdc_1.dist,
                            (i_2 != SUB_PARTITIONS_SPLIT - 1) as i32,
                            (*pc_tree).split[i_2 as usize],
                        );
                        if tmp_rdc_1.rate == i32::MAX || tmp_rdc_1.dist == i64::MAX as i64 {
                            av1_invalid_rd_stats(&raw mut last_part_rdc);
                            break;
                        } else {
                            last_part_rdc.rate += tmp_rdc_1.rate;
                            last_part_rdc.dist += tmp_rdc_1.dist;
                        }
                    }
                    i_2 += 1;
                }
            }
            current_block_88 = 2;
        }
        6 | 7 | 4 | 5 | 8 | 9 => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Cannot handle extended partition types\"\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1977 as u32,
                    (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                        *b"av1_rd_use_partition\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            current_block_88 = 3;
        }
        _ => {
            current_block_88 = 3;
        }
    }
    match current_block_88 {
        3 => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1978 as u32,
                    (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                        *b"av1_rd_use_partition\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
        _ => {}
    }
    if last_part_rdc.rate < i32::MAX {
        last_part_rdc.rate += (*mode_costs).partition_cost[pl as usize][partition as usize];
        last_part_rdc.rdcost =
            (last_part_rdc.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                + last_part_rdc.dist * (1 << RDDIV_BITS) as i64;
    }
    if (*cpi).sf.part_sf.partition_search_type as i32 == VAR_BASED_PARTITION as i32
        && (*cpi).sf.part_sf.adjust_var_based_rd_partitioning > 2
        && partition as i32 != PARTITION_SPLIT as i32
        && bsize as i32 > BLOCK_8X8 as i32
        && (mi_row + bs < (*mi_params).mi_rows || mi_row + hbs == (*mi_params).mi_rows)
        && (mi_col + bs < (*mi_params).mi_cols || mi_col + hbs == (*mi_params).mi_cols)
    {
        let split_subsize: BLOCK_SIZE =
            get_partition_subsize(bsize, PARTITION_SPLIT as i32 as PARTITION_TYPE);
        chosen_rdc.rate = 0;
        chosen_rdc.dist = 0 as i64;
        av1_restore_context(x, &raw mut x_ctx, mi_row, mi_col, bsize, num_planes);
        (*pc_tree).partitioning = PARTITION_SPLIT as i32 as PARTITION_TYPE;
        let mut i_3: i32 = 0;
        while i_3 < SUB_PARTITIONS_SPLIT {
            let x_idx_0: i32 = (i_3 & 1) * hbs;
            let y_idx_0: i32 = (i_3 >> 1) * hbs;
            let mut tmp_rdc_2: RD_STATS = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            if !(mi_row + y_idx_0 >= (*mi_params).mi_rows
                || mi_col + x_idx_0 >= (*mi_params).mi_cols)
            {
                av1_save_context(x, &raw mut x_ctx, mi_row, mi_col, bsize, num_planes);
                (*(*pc_tree).split[i_3 as usize]).partitioning =
                    PARTITION_NONE as i32 as PARTITION_TYPE;
                if ((*(*pc_tree).split[i_3 as usize]).none).is_null() {
                    (*(*pc_tree).split[i_3 as usize]).none =
                        av1_alloc_pmc(cpi, split_subsize, &raw mut (*td).shared_coeff_buf);
                }
                if ((*(*pc_tree).split[i_3 as usize]).none).is_null() {
                    aom_internal_error(
                        (*xd).error_info as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate PICK_MODE_CONTEXT\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
                pick_sb_modes(
                    cpi,
                    tile_data,
                    x,
                    mi_row + y_idx_0,
                    mi_col + x_idx_0,
                    &raw mut tmp_rdc_2,
                    PARTITION_SPLIT as i32 as PARTITION_TYPE,
                    split_subsize,
                    (*(*pc_tree).split[i_3 as usize]).none,
                    invalid_rdc,
                );
                av1_restore_context(x, &raw mut x_ctx, mi_row, mi_col, bsize, num_planes);
                if tmp_rdc_2.rate == i32::MAX || tmp_rdc_2.dist == i64::MAX as i64 {
                    av1_invalid_rd_stats(&raw mut chosen_rdc);
                    break;
                } else {
                    chosen_rdc.rate += tmp_rdc_2.rate;
                    chosen_rdc.dist += tmp_rdc_2.dist;
                    if i_3 != SUB_PARTITIONS_SPLIT - 1 {
                        encode_sb(
                            cpi,
                            td,
                            tile_data,
                            tp,
                            mi_row + y_idx_0,
                            mi_col + x_idx_0,
                            OUTPUT_ENABLED as i32 as RUN_TYPE,
                            split_subsize,
                            (*pc_tree).split[i_3 as usize],
                            0 as *mut i32,
                        );
                    }
                    chosen_rdc.rate +=
                        (*mode_costs).partition_cost[pl as usize][PARTITION_NONE as i32 as usize];
                }
            }
            i_3 += 1;
        }
        if chosen_rdc.rate < i32::MAX {
            chosen_rdc.rate +=
                (*mode_costs).partition_cost[pl as usize][PARTITION_SPLIT as i32 as usize];
            chosen_rdc.rdcost =
                (chosen_rdc.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                    + chosen_rdc.dist * (1 << RDDIV_BITS) as i64;
        }
    }
    if last_part_rdc.rdcost < chosen_rdc.rdcost {
        (**mib.offset(0)).bsize = bs_type;
        if bsize as i32 >= BLOCK_8X8 as i32 {
            (*pc_tree).partitioning = partition;
        }
        chosen_rdc = last_part_rdc;
    }
    if none_rdc.rdcost < i64::MAX as i64
        && none_rdc.rdcost - (none_rdc.rdcost >> 9) < chosen_rdc.rdcost
    {
        (**mib.offset(0)).bsize = bsize;
        if bsize as i32 >= BLOCK_8X8 as i32 {
            (*pc_tree).partitioning = PARTITION_NONE as i32 as PARTITION_TYPE;
        }
        chosen_rdc = none_rdc;
    }
    av1_restore_context(x, &raw mut x_ctx, mi_row, mi_col, bsize, num_planes);
    if bsize as i32 == (*(*cm).seq_params).sb_size as i32 {
        if cfg!(debug_assertions) as i32 != 0
            && !(chosen_rdc.rate < 2147483647 && chosen_rdc.dist < 9223372036854775807 as i64)
        {
            crate::platform::ferrisma_assert_fail(
                b"chosen_rdc.rate < INT_MAX && chosen_rdc.dist < INT64_MAX\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                2064 as u32,
                (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                    *b"av1_rd_use_partition\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if do_recon != 0 {
        if bsize as i32 == (*(*cm).seq_params).sb_size as i32 {
            set_cb_offsets(((*x).cb_offset).as_mut_ptr(), 0 as u16, 0 as u16);
            encode_sb(
                cpi,
                td,
                tile_data,
                tp,
                mi_row,
                mi_col,
                OUTPUT_ENABLED as i32 as RUN_TYPE,
                bsize,
                pc_tree,
                0 as *mut i32,
            );
        } else {
            encode_sb(
                cpi,
                td,
                tile_data,
                tp,
                mi_row,
                mi_col,
                DRY_RUN_NORMAL as i32 as RUN_TYPE,
                bsize,
                pc_tree,
                0 as *mut i32,
            );
        }
    }
    *rate = chosen_rdc.rate;
    *dist = chosen_rdc.dist;
    (*x).rdmult = orig_rdmult;
}
unsafe extern "C-unwind" fn encode_b_nonrd(
    cpi: *const AV1_COMP,
    tile_data: *mut TileDataEnc,
    td: *mut ThreadData,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    dry_run: RUN_TYPE,
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
    ctx: *mut PICK_MODE_CONTEXT,
    rate: *mut i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let tile: *mut TileInfo = &raw mut (*tile_data).tile_info;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    av1_set_offsets_without_segment_id(cpi, tile, x, mi_row, mi_col, bsize);
    let origin_mult: i32 = (*x).rdmult;
    setup_block_rdmult(
        cpi,
        x,
        mi_row,
        mi_col,
        bsize,
        NO_AQ as i32 as AQ_MODE,
        0 as *mut MB_MODE_INFO,
    );
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    (*mbmi).partition = partition;
    av1_update_state(cpi, td, ctx, mi_row, mi_col, bsize, dry_run);
    let subsampling_x: i32 = (*(*cpi).common.seq_params).subsampling_x;
    let subsampling_y: i32 = (*(*cpi).common.seq_params).subsampling_y;
    if dry_run == 0 {
        set_cb_offsets(
            ((*(*x).mbmi_ext_frame).cb_offset).as_mut_ptr(),
            (*x).cb_offset[PLANE_TYPE_Y as i32 as usize],
            (*x).cb_offset[PLANE_TYPE_UV as i32 as usize],
        );
        if cfg!(debug_assertions) as i32 != 0
            && !(((*x).cb_offset[PLANE_TYPE_Y as i32 as usize] as i32)
                < 1 << num_pels_log2_lookup[(*(*cpi).common.seq_params).sb_size as usize] as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"x->cb_offset[PLANE_TYPE_Y] < (1 << num_pels_log2_lookup[cpi->common.seq_params->sb_size])\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                2116 as u32,
                (::core::mem::transmute::<
                    [u8; 15],
                    [core::ffi::c_char; 15],
                >(*b"encode_b_nonrd\0"))
                    .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !(((*x).cb_offset[PLANE_TYPE_UV as i32 as usize] as i32)
                < 1 << num_pels_log2_lookup[(*(*cpi).common.seq_params).sb_size as usize] as i32
                    >> subsampling_x + subsampling_y)
        {
            crate::platform::ferrisma_assert_fail(
                b"x->cb_offset[PLANE_TYPE_UV] < ((1 << num_pels_log2_lookup[cpi->common.seq_params->sb_size]) >> (subsampling_x + subsampling_y))\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                2119 as u32,
                (::core::mem::transmute::<
                    [u8; 15],
                    [core::ffi::c_char; 15],
                >(*b"encode_b_nonrd\0"))
                    .as_ptr(),
            );
        } else {
        };
    }
    if is_inter_block(*((*xd).mi).offset(0)) == 0 {
        (**((*xd).mi).offset(0)).skip_txfm = 0 as u8;
    }
    encode_superblock(cpi, tile_data, td, tp, dry_run, bsize, rate);
    if dry_run == 0 {
        update_cb_offsets(x, bsize, subsampling_x, subsampling_y);
        if has_second_ref(mbmi) != 0 {
            if (*mbmi).compound_idx() as i32 == 0
                || (*mbmi).interinter_comp.type_0 as i32 == COMPOUND_AVERAGE as i32
            {
                (*mbmi).set_comp_group_idx(0 as u8 as u8);
            } else {
                (*mbmi).set_comp_group_idx(1 as u8 as u8);
            }
            (*mbmi).set_compound_idx(1 as u8 as u8);
        }
        let rdc: *mut RD_COUNTS = &raw mut (*td).rd_counts;
        if (*mbmi).skip_mode() != 0 {
            if cfg!(debug_assertions) as i32 != 0 && frame_is_intra_only(cm) != 0 {
                crate::platform::ferrisma_assert_fail(
                    b"!frame_is_intra_only(cm)\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2136 as u32,
                    (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                        *b"encode_b_nonrd\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*rdc).skip_mode_used_flag = 1;
            if (*cm).current_frame.reference_mode as i32 == REFERENCE_MODE_SELECT as i32
                && has_second_ref(mbmi) != 0
            {
                (*rdc).compound_ref_used_flag = 1;
            }
            set_ref_ptrs(cm, xd, (*mbmi).ref_frame[0], (*mbmi).ref_frame[1]);
        } else {
            let seg_ref_active: i32 = segfeature_active(
                &(*cm).seg,
                (*mbmi).segment_id(),
                SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
            ) as i32;
            if seg_ref_active == 0 {
                if is_inter_block(mbmi) != 0 {
                    av1_collect_neighbors_ref_counts(xd);
                    if (*cm).current_frame.reference_mode as i32 == REFERENCE_MODE_SELECT as i32
                        && has_second_ref(mbmi) != 0
                    {
                        (*rdc).compound_ref_used_flag = 1;
                    }
                    set_ref_ptrs(cm, xd, (*mbmi).ref_frame[0], (*mbmi).ref_frame[1]);
                }
            }
        }
        if (*cpi).oxcf.algo_cfg.loopfilter_control as u32 == LOOPFILTER_SELECTIVELY as i32 as u32
            && ((*mbmi).mode as i32 == NEWMV as i32
                || ((*mbmi).mode as i32) < INTRA_MODE_END as i32)
        {
            let blocks: i32 =
                mi_size_high[bsize as usize] as i32 * mi_size_wide[bsize as usize] as i32;
            (*rdc).newmv_or_intra_blocks += blocks as i32;
        }
        if (*tile_data).allow_update_cdf != 0 {
            update_stats(&(*cpi).common, td);
        }
    }
    if ((*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
        || (*cpi).active_map.enabled != 0
        || (*cpi).roi.enabled as i32 != 0)
        && (*mbmi).skip_txfm as i32 != 0
        && (*cpi).rc.rtc_external_ratectrl == 0
        && (*cm).seg.enabled as i32 != 0
    {
        av1_cyclic_reset_segment_skip(cpi as *const AV1_COMP, x, mi_row, mi_col, bsize, dry_run);
    }
    av1_copy_mbmi_ext_to_mbmi_ext_frame(
        (*x).mbmi_ext_frame,
        &raw mut (*x).mbmi_ext,
        av1_ref_frame_type(((**((*xd).mi).offset(0)).ref_frame).as_mut_ptr()) as u8,
    );
    (*x).rdmult = origin_mult;
}
unsafe extern "C-unwind" fn get_force_zeromv_skip_flag_for_blk(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
) -> i32 {
    if (*x).force_zeromv_skip_for_sb < 2 {
        return (*x).force_zeromv_skip_for_sb;
    }
    let cm: *const AV1_COMMON = &(*cpi).common;
    if bsize as i32 == (*(*cm).seq_params).sb_size as i32 {
        return 0;
    }
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let thresh_exit_part_y: u32 = (*cpi).zeromv_skip_thresh_exit_part[bsize as usize];
    let thresh_exit_part_uv: u32 = (3 as u32).wrapping_mul(thresh_exit_part_y) >> 2;
    let thresh_exit_part: [u32; 3] = [thresh_exit_part_y, thresh_exit_part_uv, thresh_exit_part_uv];
    let yv12: *const YV12_BUFFER_CONFIG =
        get_ref_frame_yv12_buf(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME)
            as *const YV12_BUFFER_CONFIG;
    let sf: *const scale_factors =
        get_ref_scale_factors_const(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME)
            as *const scale_factors;
    let mut yv12_mb: [buf_2d; 3] = [buf_2d {
        buf: 0 as *mut u8,
        buf0: 0 as *mut u8,
        width: 0,
        height: 0,
        stride: 0,
    }; 3];
    av1_setup_pred_block(xd, yv12_mb.as_mut_ptr(), yv12, sf, sf, num_planes);
    let mut plane: i32 = 0;
    while plane < num_planes {
        let p: *const macroblock_plane =
            &*((*x).plane).as_ptr().offset(plane as isize) as *const macroblock_plane;
        let pd: *const macroblockd_plane =
            &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
        let bs: BLOCK_SIZE =
            get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
        let plane_sad: u32 = ((*(*cpi).ppi).fn_ptr[bs as usize].sdf)
            .expect("non-null function pointer")(
            (*p).src.buf,
            (*p).src.stride,
            yv12_mb[plane as usize].buf,
            yv12_mb[plane as usize].stride,
        ) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(plane < 3) {
            crate::platform::ferrisma_assert_fail(
                b"plane < MAX_MB_PLANE\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                2219 as u32,
                (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                    *b"get_force_zeromv_skip_flag_for_blk\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if plane_sad >= thresh_exit_part[plane as usize] {
            return 0;
        }
        plane += 1;
    }
    return 1;
}
unsafe extern "C-unwind" fn pick_sb_modes_nonrd(
    cpi: *mut AV1_COMP,
    tile_data: *mut TileDataEnc,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    rd_cost: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
) {
    if bsize as i32 != (*(*cpi).common.seq_params).sb_size as i32
        || (*cpi).sf.rt_sf.nonrd_check_partition_split == 1
    {
        av1_set_offsets(
            cpi,
            &raw mut (*tile_data).tile_info,
            x,
            mi_row,
            mi_col,
            bsize,
        );
    }
    #[cfg(debug_assertions)]
    {
        if cfg!(debug_assertions) as i32 != 0
            && !((*x).last_set_offsets_loc.mi_row == mi_row
                && (*x).last_set_offsets_loc.mi_col == mi_col
                && (*x).last_set_offsets_loc.bsize as i32 == bsize as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"x->last_set_offsets_loc.mi_row == mi_row && x->last_set_offsets_loc.mi_col == mi_col && x->last_set_offsets_loc.bsize == bsize\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                2269 as u32,
                (::core::mem::transmute::<
                    [u8; 20],
                    [core::ffi::c_char; 20],
                >(*b"pick_sb_modes_nonrd\0"))
                    .as_ptr(),
            );
        } else {
        };
    }
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let p: *mut macroblock_plane = ((*x).plane).as_mut_ptr();
    let pd: *mut macroblockd_plane = ((*xd).plane).as_mut_ptr();
    let aq_mode: AQ_MODE = (*cpi).oxcf.q_cfg.aq_mode;
    let txfm_info: *mut TxfmSearchInfo = &raw mut (*x).txfm_search_info;
    let mut i: i32 = 0;
    let seg_skip: i32 = segfeature_active(
        &raw mut (*cm).seg,
        (*mbmi).segment_id(),
        SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
    ) as i32;
    wait_for_top_right_sb(
        &raw mut (*cpi).mt_info.enc_row_mt,
        &raw mut (*tile_data).row_mt_sync,
        &raw mut (*tile_data).tile_info,
        (*(*cm).seq_params).sb_size,
        (*(*cm).seq_params).mib_size_log2,
        bsize,
        mi_row,
        mi_col,
    );
    (*xd).tx_type_map = ((*txfm_info).tx_type_map_).as_mut_ptr();
    (*xd).tx_type_map_stride = mi_size_wide[bsize as usize] as i32;
    i = 0;
    while i < num_planes {
        let fresh28 = &raw mut (*p.offset(i as isize)).coeff;
        *fresh28 = (*ctx).coeff[i as usize];
        let fresh29 = &raw mut (*p.offset(i as isize)).qcoeff;
        *fresh29 = (*ctx).qcoeff[i as usize];
        let fresh30 = &raw mut (*p.offset(i as isize)).dqcoeff;
        *fresh30 = (*ctx).dqcoeff[i as usize];
        let fresh31 = &raw mut (*p.offset(i as isize)).eobs;
        *fresh31 = (*ctx).eobs[i as usize];
        let fresh32 = &raw mut (*p.offset(i as isize)).txb_entropy_ctx;
        *fresh32 = (*ctx).txb_entropy_ctx[i as usize];
        i += 1;
    }
    i = 0;
    while i < 2 {
        let fresh33 = &raw mut (*pd.offset(i as isize)).color_index_map;
        *fresh33 = (*ctx).color_index_map[i as usize];
        i += 1;
    }
    if seg_skip == 0 {
        (*x).force_zeromv_skip_for_blk = get_force_zeromv_skip_flag_for_blk(cpi, x, bsize);
        if (*x).force_zeromv_skip_for_blk == 0
            && ((*x).source_variance == u32::MAX
                || (bsize as i32) < (*(*cm).seq_params).sb_size as i32)
        {
            (*x).source_variance = av1_get_perpixel_variance_facade(
                cpi,
                xd,
                &raw mut (*((*x).plane).as_mut_ptr().offset(0)).src,
                bsize,
                AOM_PLANE_Y,
            );
        }
    }
    let orig_rdmult: i32 = (*x).rdmult;
    setup_block_rdmult(cpi, x, mi_row, mi_col, bsize, aq_mode, mbmi);
    if (*cpi).roi.enabled as i32 != 0
        && (*cpi).roi.delta_qp_enabled != 0
        && (*mbmi).segment_id() as i32 != 0
    {
        (*x).rdmult = (*cpi).roi.rdmult_delta_qp;
    }
    av1_set_error_per_bit(&raw mut (*x).errorperbit, (*x).rdmult);
    if frame_is_intra_only(cm) != 0 {
        hybrid_intra_mode_search(cpi, x, rd_cost, bsize, ctx);
    } else {
        if seg_skip != 0 {
            (*x).force_zeromv_skip_for_blk = 1;
        }
        av1_nonrd_pick_inter_mode_sb(
            cpi as *mut AV1_COMP,
            tile_data as *mut TileDataEnc,
            x as *mut macroblock,
            rd_cost as *mut RD_STATS,
            bsize,
            ctx,
        );
    }
    if (*cpi).sf.rt_sf.skip_cdef_sb != 0 {
        let allow_cdef_skipping: i32 = (seg_skip != 0
            || (*cpi).rc.frames_since_key > 10
                && (*cpi).rc.high_source_sad == 0
                && !((*x).color_sensitivity[(1 - 1) as usize] as i32 != 0
                    || (*x).color_sensitivity[(2 - 1) as usize] as i32 != 0))
            as i32;
        let mi_row_sb: i32 = mi_row - mi_row % MI_SIZE_64X64;
        let mi_col_sb: i32 = mi_col - mi_col % MI_SIZE_64X64;
        let mi_sb: *mut *mut MB_MODE_INFO = ((*cm).mi_params.mi_grid_base).offset(get_mi_grid_idx(
            &raw mut (*cm).mi_params,
            mi_row_sb,
            mi_col_sb,
        )
            as isize);
        let is_720p_or_larger: i32 = ((if (*cm).width < (*cm).height {
            (*cm).width
        } else {
            (*cm).height
        }) >= 720) as i32;
        let thresh_spatial_var: u32 = if (*cpi).oxcf.speed >= 11
            && is_720p_or_larger == 0
            && (*cpi).oxcf.tune_cfg.content as u32 != AOM_CONTENT_SCREEN as i32 as u32
        {
            400 as u32
        } else {
            u32::MAX
        };
        if (*cpi).sf.rt_sf.skip_cdef_sb >= 2 {
            let fresh34 = &raw mut **mi_sb.offset(0);
            (*fresh34).set_cdef_strength(
                ((**mi_sb.offset(0)).cdef_strength() as i32 != 0
                    && (allow_cdef_skipping != 0 || (*x).source_variance == 0 as u32))
                    as i32 as i8 as i8,
            );
        } else {
            let fresh35 = &raw mut **mi_sb.offset(0);
            (*fresh35).set_cdef_strength(
                ((**mi_sb.offset(0)).cdef_strength() as i32 != 0
                    && allow_cdef_skipping != 0
                    && !((*x).source_variance < thresh_spatial_var
                        && (((*mbmi).mode as i32) < INTRA_MODES as i32
                            || (*mbmi).mode as i32 == NEWMV as i32))) as i32 as i8
                    as i8,
            );
        }
        ((*ctx).mic).set_cdef_strength((**mi_sb.offset(0)).cdef_strength() as i8);
    }
    (*x).rdmult = orig_rdmult;
    (*ctx).rd_stats.rate = (*rd_cost).rate;
    (*ctx).rd_stats.dist = (*rd_cost).dist;
    (*ctx).rd_stats.rdcost = (*rd_cost).rdcost;
}
unsafe extern "C-unwind" fn try_split_partition(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tile_info: *mut TileInfo,
    tp: *mut *mut TokenExtra,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    pl: i32,
    pc_tree: *mut PC_TREE,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let hbs: i32 = mi_size_wide[bsize as usize] as i32 / 2;
    if mi_row + mi_size_high[bsize as usize] as i32 >= (*mi_params).mi_rows
        || mi_col + mi_size_wide[bsize as usize] as i32 >= (*mi_params).mi_cols
    {
        return 0;
    }
    if bsize as i32 <= BLOCK_8X8 as i32 || frame_is_intra_only(cm) != 0 {
        return 0;
    }
    if (*x).content_state_sb.source_sad_nonrd as u32 <= kLowSad as i32 as u32 {
        return 0;
    }
    let yv12: *const YV12_BUFFER_CONFIG =
        get_ref_frame_yv12_buf(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME)
            as *const YV12_BUFFER_CONFIG;
    let sf: *const scale_factors =
        get_ref_scale_factors_const(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME)
            as *const scale_factors;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    av1_setup_src_planes(
        x as *mut macroblock,
        (*cpi).source,
        mi_row,
        mi_col,
        num_planes,
        bsize,
    );
    av1_setup_pre_planes(xd, 0, yv12, mi_row, mi_col, sf, num_planes);
    let mut block_sad: i32 = 0;
    let mut plane: i32 = 0;
    while plane < num_planes {
        let p: *const macroblock_plane =
            &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
        let pd: *const macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
        let bs: BLOCK_SIZE =
            get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
        let plane_sad: u32 = ((*(*cpi).ppi).fn_ptr[bs as usize].sdf)
            .expect("non-null function pointer")(
            (*p).src.buf,
            (*p).src.stride,
            (*pd).pre[0].buf,
            (*pd).pre[0].stride,
        ) as u32;
        block_sad = (block_sad as u32).wrapping_add(plane_sad) as i32 as i32;
        plane += 1;
    }
    let blk_pix: i32 =
        block_size_wide[bsize as usize] as i32 * block_size_high[bsize as usize] as i32;
    let block_avg_sad: i32 = block_sad / blk_pix;
    let threshold: i32 = 25;
    if block_avg_sad < threshold {
        return 0;
    }
    let mut x_ctx: RD_SEARCH_MACROBLOCK_CONTEXT = RD_SEARCH_MACROBLOCK_CONTEXT {
        a: [0; 96],
        l: [0; 96],
        sa: [0; 32],
        sl: [0; 32],
        p_ta: 0 as *mut TXFM_CONTEXT,
        p_tl: 0 as *mut TXFM_CONTEXT,
        ta: [0; 32],
        tl: [0; 32],
    };
    let mut split_rdc: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut none_rdc: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_invalid_rd_stats(&raw mut split_rdc);
    av1_invalid_rd_stats(&raw mut none_rdc);
    av1_save_context(x, &raw mut x_ctx, mi_row, mi_col, bsize, 3);
    (*xd).above_txfm_context = (*((*cm).above_contexts.txfm)
        .offset((*tile_info).tile_row as isize))
    .offset(mi_col as isize);
    (*xd).left_txfm_context = ((*xd).left_txfm_context_buffer)
        .as_mut_ptr()
        .offset((mi_row & MAX_MIB_MASK) as isize);
    (*pc_tree).partitioning = PARTITION_NONE as i32 as PARTITION_TYPE;
    av1_set_offsets(cpi, tile_info, x, mi_row, mi_col, bsize);
    if ((*pc_tree).none).is_null() {
        (*pc_tree).none = av1_alloc_pmc(cpi, bsize, &raw mut (*td).shared_coeff_buf);
        if ((*pc_tree).none).is_null() {
            aom_internal_error(
                (*xd).error_info as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate PICK_MODE_CONTEXT\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    } else {
        av1_reset_pmc((*pc_tree).none);
    }
    pick_sb_modes_nonrd(
        cpi,
        tile_data,
        x,
        mi_row,
        mi_col,
        &raw mut none_rdc,
        bsize,
        (*pc_tree).none,
    );
    none_rdc.rate += (*mode_costs).partition_cost[pl as usize][PARTITION_NONE as i32 as usize];
    none_rdc.rdcost = (none_rdc.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + none_rdc.dist * (1 << RDDIV_BITS) as i64;
    av1_restore_context(x, &raw mut x_ctx, mi_row, mi_col, bsize, 3);
    (*pc_tree).partitioning = PARTITION_SPLIT as i32 as PARTITION_TYPE;
    let subsize: BLOCK_SIZE =
        get_partition_subsize(bsize, PARTITION_SPLIT as i32 as PARTITION_TYPE) as BLOCK_SIZE;
    av1_init_rd_stats(&raw mut split_rdc);
    split_rdc.rate += (*mode_costs).partition_cost[pl as usize][PARTITION_SPLIT as i32 as usize];
    if subsize as i32 >= BLOCK_8X8 as i32 {
        split_rdc.rate +=
            (*mode_costs).partition_cost[pl as usize][PARTITION_NONE as i32 as usize] * 4;
    }
    let mut i: i32 = 0;
    while i < SUB_PARTITIONS_SPLIT {
        if ((*pc_tree).split[i as usize]).is_null() {
            (*pc_tree).split[i as usize] = av1_alloc_pc_tree_node(subsize) as *mut PC_TREE;
            if ((*pc_tree).split[i as usize]).is_null() {
                aom_internal_error(
                    (*xd).error_info as *mut aom_internal_error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate PC_TREE\0" as *const u8 as *const core::ffi::c_char,
                );
            }
        }
        (*(*pc_tree).split[i as usize]).index = i;
        i += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < SUB_PARTITIONS_SPLIT {
        let mut block_rdc: RD_STATS = RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        };
        av1_invalid_rd_stats(&raw mut block_rdc);
        let x_idx: i32 = (i_0 & 1) * hbs;
        let y_idx: i32 = (i_0 >> 1) * hbs;
        if !(mi_row + y_idx >= (*mi_params).mi_rows || mi_col + x_idx >= (*mi_params).mi_cols) {
            (*xd).above_txfm_context = (*((*cm).above_contexts.txfm)
                .offset((*tile_info).tile_row as isize))
            .offset(mi_col as isize)
            .offset(x_idx as isize);
            (*xd).left_txfm_context = ((*xd).left_txfm_context_buffer)
                .as_mut_ptr()
                .offset((mi_row + y_idx & MAX_MIB_MASK) as isize);
            if ((*(*pc_tree).split[i_0 as usize]).none).is_null() {
                (*(*pc_tree).split[i_0 as usize]).none =
                    av1_alloc_pmc(cpi, subsize, &raw mut (*td).shared_coeff_buf);
                if ((*(*pc_tree).split[i_0 as usize]).none).is_null() {
                    aom_internal_error(
                        (*xd).error_info as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate PICK_MODE_CONTEXT\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            } else {
                av1_reset_pmc((*(*pc_tree).split[i_0 as usize]).none);
            }
            (*(*pc_tree).split[i_0 as usize]).partitioning =
                PARTITION_NONE as i32 as PARTITION_TYPE;
            pick_sb_modes_nonrd(
                cpi,
                tile_data,
                x,
                mi_row + y_idx,
                mi_col + x_idx,
                &raw mut block_rdc,
                subsize,
                (*(*pc_tree).split[i_0 as usize]).none,
            );
            split_rdc.rate += block_rdc.rate;
            split_rdc.dist += block_rdc.dist;
            av1_rd_cost_update((*x).rdmult, &raw mut split_rdc);
            if none_rdc.rdcost < split_rdc.rdcost {
                break;
            }
            if i_0 != SUB_PARTITIONS_SPLIT - 1 {
                encode_b_nonrd(
                    cpi,
                    tile_data,
                    td,
                    tp,
                    mi_row + y_idx,
                    mi_col + x_idx,
                    1 as RUN_TYPE,
                    subsize,
                    PARTITION_NONE as i32 as PARTITION_TYPE,
                    (*(*pc_tree).split[i_0 as usize]).none,
                    0 as *mut i32,
                );
            }
        }
        i_0 += 1;
    }
    av1_restore_context(x, &raw mut x_ctx, mi_row, mi_col, bsize, 3);
    split_rdc.rdcost = (split_rdc.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + split_rdc.dist * (1 << RDDIV_BITS) as i64;
    let split: i32 = (split_rdc.rdcost < none_rdc.rdcost) as i32;
    return split;
}
unsafe extern "C-unwind" fn calc_do_split_flag(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    pc_tree: *const PC_TREE,
    none_rdc: *const RD_STATS,
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
    hbs: i32,
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
) -> bool {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let is_larger_qindex: i32 = ((*cm).quant_params.base_qindex > 100) as i32;
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mut do_split: bool = if (*cpi).sf.rt_sf.nonrd_check_partition_merge_mode == 3 {
        (bsize as i32 <= BLOCK_32X32 as i32
            || is_larger_qindex != 0 && bsize as i32 <= BLOCK_64X64 as i32) as i32
    } else {
        1
    } != 0;
    if (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32
        || (*cpi).sf.rt_sf.nonrd_check_partition_merge_mode < 2
        || cyclic_refresh_segment_id_boosted((**((*xd).mi).offset(0)).segment_id() as i32) != 0
        || (*none_rdc).skip_txfm == 0
    {
        return do_split;
    }
    let use_model_yrd_large: i32 = get_model_rd_flag(cpi, xd, bsize) as i32;
    if use_model_yrd_large == 0 || is_larger_qindex == 0 {
        return 0 != 0;
    }
    if (*(*pc_tree).none).mic.mode as i32 == NEWMV as i32
        && bsize as i32 == BLOCK_32X32 as i32
        && do_split as i32 != 0
    {
        let subsize: BLOCK_SIZE = get_partition_subsize(bsize, partition) as BLOCK_SIZE;
        if cfg!(debug_assertions) as i32 != 0 && !((subsize as i32) < BLOCK_SIZES_ALL as i32) {
            crate::platform::ferrisma_assert_fail(
                b"subsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                2557 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"calc_do_split_flag\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let mut min_per_pixel_error: f64 = f64::MAX;
        let mut max_per_pixel_error: f64 = 0.0f64;
        let mut i: i32 = 0;
        i = 0;
        while i < SUB_PARTITIONS_SPLIT {
            let x_idx: i32 = (i & 1) * hbs;
            let y_idx: i32 = (i >> 1) * hbs;
            if mi_row + y_idx >= (*mi_params).mi_rows || mi_col + x_idx >= (*mi_params).mi_cols {
                break;
            }
            let mut src_split_buf_2d: buf_2d = buf_2d {
                buf: 0 as *mut u8,
                buf0: 0 as *mut u8,
                width: 0,
                height: 0,
                stride: 0,
            };
            let mut pred_split_buf_2d: buf_2d = buf_2d {
                buf: 0 as *mut u8,
                buf0: 0 as *mut u8,
                width: 0,
                height: 0,
                stride: 0,
            };
            let src_none_buf_2d: *const buf_2d =
                &(*((*x).plane).as_ptr().offset(AOM_PLANE_Y as isize)).src;
            setup_pred_plane(
                &raw mut src_split_buf_2d,
                subsize,
                (*src_none_buf_2d).buf,
                (*src_none_buf_2d).width,
                (*src_none_buf_2d).height,
                (*src_none_buf_2d).stride,
                y_idx,
                x_idx,
                0 as *const scale_factors,
                0,
                0,
            );
            let pred_none_buf_2d: *const buf_2d =
                &(*((*xd).plane).as_ptr().offset(AOM_PLANE_Y as isize)).dst;
            setup_pred_plane(
                &raw mut pred_split_buf_2d,
                subsize,
                (*pred_none_buf_2d).buf,
                (*pred_none_buf_2d).width,
                (*pred_none_buf_2d).height,
                (*pred_none_buf_2d).stride,
                y_idx,
                x_idx,
                0 as *const scale_factors,
                0,
                0,
            );
            let mut curr_uint_mse: u32 = 0;
            let curr_uint_var: u32 = ((*(*cpi).ppi).fn_ptr[subsize as usize].vf)
                .expect("non-null function pointer")(
                src_split_buf_2d.buf,
                src_split_buf_2d.stride,
                pred_split_buf_2d.buf,
                pred_split_buf_2d.stride,
                &raw mut curr_uint_mse,
            ) as u32;
            let curr_per_pixel_error: f64 = sqrt(
                curr_uint_var as f64
                    / block_size_wide[subsize as usize] as i32 as f64
                    / block_size_high[subsize as usize] as i32 as f64,
            ) as f64;
            if curr_per_pixel_error < min_per_pixel_error {
                min_per_pixel_error = curr_per_pixel_error;
            }
            if curr_per_pixel_error > max_per_pixel_error {
                max_per_pixel_error = curr_per_pixel_error;
            }
            i += 1;
        }
        if i == SUB_PARTITIONS_SPLIT {
            if max_per_pixel_error - min_per_pixel_error <= 1.5f64 {
                do_split = 0 != 0;
            }
        }
    }
    return do_split;
}
unsafe extern "C-unwind" fn try_merge(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    mib: *mut *mut MB_MODE_INFO,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    pc_tree: *mut PC_TREE,
    partition: PARTITION_TYPE,
    subsize: BLOCK_SIZE,
    pl: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let tile_info: *mut TileInfo = &raw mut (*tile_data).tile_info;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    if cfg!(debug_assertions) as i32 != 0
        && !(bsize as i32 >= BLOCK_8X8 as i32 && bsize as i32 <= BLOCK_128X128 as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"bsize >= BLOCK_8X8 && bsize <= BLOCK_128X128\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            2619 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"try_merge\0")).as_ptr(),
        );
    } else {
    };
    let bs: i32 = mi_size_wide[bsize as usize] as i32;
    let hbs: i32 = bs / 2;
    let mut do_split: bool = 0 != 0;
    let mut x_ctx: RD_SEARCH_MACROBLOCK_CONTEXT = RD_SEARCH_MACROBLOCK_CONTEXT {
        a: [0; 96],
        l: [0; 96],
        sa: [0; 32],
        sl: [0; 32],
        p_ta: 0 as *mut TXFM_CONTEXT,
        p_tl: 0 as *mut TXFM_CONTEXT,
        ta: [0; 32],
        tl: [0; 32],
    };
    let mut split_rdc: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut none_rdc: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_invalid_rd_stats(&raw mut split_rdc);
    av1_invalid_rd_stats(&raw mut none_rdc);
    av1_save_context(x, &raw mut x_ctx, mi_row, mi_col, bsize, num_planes);
    (*xd).above_txfm_context = (*((*cm).above_contexts.txfm)
        .offset((*tile_info).tile_row as isize))
    .offset(mi_col as isize);
    (*xd).left_txfm_context = ((*xd).left_txfm_context_buffer)
        .as_mut_ptr()
        .offset((mi_row & MAX_MIB_MASK) as isize);
    (*pc_tree).partitioning = PARTITION_NONE as i32 as PARTITION_TYPE;
    if ((*pc_tree).none).is_null() {
        (*pc_tree).none = av1_alloc_pmc(cpi, bsize, &raw mut (*td).shared_coeff_buf);
        if ((*pc_tree).none).is_null() {
            aom_internal_error(
                (*xd).error_info as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate PICK_MODE_CONTEXT\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    } else {
        av1_reset_pmc((*pc_tree).none);
    }
    pick_sb_modes_nonrd(
        cpi,
        tile_data,
        x,
        mi_row,
        mi_col,
        &raw mut none_rdc,
        bsize,
        (*pc_tree).none,
    );
    none_rdc.rate += (*mode_costs).partition_cost[pl as usize][PARTITION_NONE as i32 as usize];
    none_rdc.rdcost = (none_rdc.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + none_rdc.dist * (1 << RDDIV_BITS) as i64;
    av1_restore_context(x, &raw mut x_ctx, mi_row, mi_col, bsize, num_planes);
    if (*cpi).sf.rt_sf.nonrd_check_partition_merge_mode < 2
        || none_rdc.skip_txfm as i32 != 1
        || (*(*pc_tree).none).mic.mode as i32 == NEWMV as i32
    {
        do_split = calc_do_split_flag(
            cpi,
            x,
            pc_tree,
            &raw mut none_rdc,
            mi_params,
            mi_row,
            mi_col,
            hbs,
            bsize,
            partition,
        );
        if do_split {
            av1_init_rd_stats(&raw mut split_rdc);
            split_rdc.rate +=
                (*mode_costs).partition_cost[pl as usize][PARTITION_SPLIT as i32 as usize];
            let mut i: i32 = 0;
            while i < SUB_PARTITIONS_SPLIT {
                let mut block_rdc: RD_STATS = RD_STATS {
                    rate: 0,
                    zero_rate: 0,
                    dist: 0,
                    rdcost: 0,
                    sse: 0,
                    skip_txfm: 0,
                };
                av1_invalid_rd_stats(&raw mut block_rdc);
                let x_idx: i32 = (i & 1) * hbs;
                let y_idx: i32 = (i >> 1) * hbs;
                if !(mi_row + y_idx >= (*mi_params).mi_rows
                    || mi_col + x_idx >= (*mi_params).mi_cols)
                {
                    (*xd).above_txfm_context = (*((*cm).above_contexts.txfm)
                        .offset((*tile_info).tile_row as isize))
                    .offset(mi_col as isize)
                    .offset(x_idx as isize);
                    (*xd).left_txfm_context = ((*xd).left_txfm_context_buffer)
                        .as_mut_ptr()
                        .offset((mi_row + y_idx & MAX_MIB_MASK) as isize);
                    if ((*(*pc_tree).split[i as usize]).none).is_null() {
                        (*(*pc_tree).split[i as usize]).none =
                            av1_alloc_pmc(cpi, subsize, &raw mut (*td).shared_coeff_buf);
                        if ((*(*pc_tree).split[i as usize]).none).is_null() {
                            aom_internal_error(
                                (*xd).error_info as *mut aom_internal_error_info,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate PICK_MODE_CONTEXT\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                    } else {
                        av1_reset_pmc((*(*pc_tree).split[i as usize]).none);
                    }
                    (*(*pc_tree).split[i as usize]).partitioning =
                        PARTITION_NONE as i32 as PARTITION_TYPE;
                    pick_sb_modes_nonrd(
                        cpi,
                        tile_data,
                        x,
                        mi_row + y_idx,
                        mi_col + x_idx,
                        &raw mut block_rdc,
                        subsize,
                        (*(*pc_tree).split[i as usize]).none,
                    );
                    split_rdc.rate += block_rdc.rate;
                    split_rdc.dist += block_rdc.dist;
                    av1_rd_cost_update((*x).rdmult, &raw mut split_rdc);
                    if none_rdc.rdcost < split_rdc.rdcost {
                        break;
                    }
                    if i != SUB_PARTITIONS_SPLIT - 1 {
                        encode_b_nonrd(
                            cpi,
                            tile_data,
                            td,
                            tp,
                            mi_row + y_idx,
                            mi_col + x_idx,
                            1 as RUN_TYPE,
                            subsize,
                            PARTITION_NONE as i32 as PARTITION_TYPE,
                            (*(*pc_tree).split[i as usize]).none,
                            0 as *mut i32,
                        );
                    }
                }
                i += 1;
            }
            av1_restore_context(x, &raw mut x_ctx, mi_row, mi_col, bsize, num_planes);
            split_rdc.rdcost = (split_rdc.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
                >> 9)
                + split_rdc.dist * (1 << RDDIV_BITS) as i64;
        }
    }
    if none_rdc.rdcost < split_rdc.rdcost {
        if do_split {
            (*x).reuse_inter_pred = 0 != 0;
        }
        (**mib.offset(0)).bsize = bsize;
        (*pc_tree).partitioning = PARTITION_NONE as i32 as PARTITION_TYPE;
        encode_b_nonrd(
            cpi,
            tile_data,
            td,
            tp,
            mi_row,
            mi_col,
            0 as RUN_TYPE,
            bsize,
            partition,
            (*pc_tree).none,
            0 as *mut i32,
        );
    } else {
        (**mib.offset(0)).bsize = subsize;
        (*pc_tree).partitioning = PARTITION_SPLIT as i32 as PARTITION_TYPE;
        (*x).reuse_inter_pred = 0 != 0;
        let mut i_0: i32 = 0;
        while i_0 < SUB_PARTITIONS_SPLIT {
            let x_idx_0: i32 = (i_0 & 1) * hbs;
            let y_idx_0: i32 = (i_0 >> 1) * hbs;
            if !(mi_row + y_idx_0 >= (*mi_params).mi_rows
                || mi_col + x_idx_0 >= (*mi_params).mi_cols)
            {
                if ((*(*pc_tree).split[i_0 as usize]).none).is_null() {
                    (*(*pc_tree).split[i_0 as usize]).none =
                        av1_alloc_pmc(cpi, subsize, &raw mut (*td).shared_coeff_buf);
                    if ((*(*pc_tree).split[i_0 as usize]).none).is_null() {
                        aom_internal_error(
                            (*xd).error_info as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate PICK_MODE_CONTEXT\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
                encode_b_nonrd(
                    cpi,
                    tile_data,
                    td,
                    tp,
                    mi_row + y_idx_0,
                    mi_col + x_idx_0,
                    0 as RUN_TYPE,
                    subsize,
                    PARTITION_NONE as i32 as PARTITION_TYPE,
                    (*(*pc_tree).split[i_0 as usize]).none,
                    0 as *mut i32,
                );
            }
            i_0 += 1;
        }
    };
}
unsafe extern "C-unwind" fn direct_partition_merging(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    mib: *mut *mut MB_MODE_INFO,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let tile_info: *mut TileInfo = &raw mut (*tile_data).tile_info;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let bs: i32 = mi_size_wide[bsize as usize] as i32;
    let hbs: i32 = bs / 2;
    let partition: PARTITION_TYPE = (if bsize as i32 >= BLOCK_8X8 as i32 {
        get_partition(cm, mi_row, mi_col, bsize) as i32
    } else {
        PARTITION_NONE as i32
    }) as PARTITION_TYPE;
    let subsize: BLOCK_SIZE = get_partition_subsize(bsize, partition);
    let b0: *mut *mut MB_MODE_INFO = mib;
    let b1: *mut *mut MB_MODE_INFO = mib.offset(hbs as isize);
    let b2: *mut *mut MB_MODE_INFO = mib.offset((hbs * (*mi_params).mi_stride) as isize);
    let b3: *mut *mut MB_MODE_INFO = mib
        .offset((hbs * (*mi_params).mi_stride) as isize)
        .offset(hbs as isize);
    let further_split: i32 = (((**b0.offset(0)).bsize as i32) < subsize as i32
        || ((**b1.offset(0)).bsize as i32) < subsize as i32
        || ((**b2.offset(0)).bsize as i32) < subsize as i32
        || ((**b3.offset(0)).bsize as i32) < subsize as i32) as i32;
    if further_split != 0 {
        return;
    }
    let no_skip: i32 = ((**b0.offset(0)).skip_txfm == 0
        || (**b1.offset(0)).skip_txfm == 0
        || (**b2.offset(0)).skip_txfm == 0
        || (**b3.offset(0)).skip_txfm == 0) as i32;
    if no_skip != 0 {
        return;
    }
    let compound: i32 = ((**b0.offset(0)).ref_frame[1] as i32
        != (**b1.offset(0)).ref_frame[1] as i32
        || (**b0.offset(0)).ref_frame[1] as i32 != (**b2.offset(0)).ref_frame[1] as i32
        || (**b0.offset(0)).ref_frame[1] as i32 != (**b3.offset(0)).ref_frame[1] as i32
        || (**b0.offset(0)).ref_frame[1] as i32 > NONE_FRAME as i32) as i32;
    if compound != 0 {
        return;
    }
    let different_ref: i32 =
        ((**b0.offset(0)).ref_frame[0] as i32 != (**b1.offset(0)).ref_frame[0] as i32
            || (**b0.offset(0)).ref_frame[0] as i32 != (**b2.offset(0)).ref_frame[0] as i32
            || (**b0.offset(0)).ref_frame[0] as i32 != (**b3.offset(0)).ref_frame[0] as i32
            || (**b0.offset(0)).ref_frame[0] as i32 <= INTRA_FRAME as i32) as i32;
    if different_ref != 0 {
        return;
    }
    let different_mode: i32 = ((**b0.offset(0)).mode as i32 != (**b1.offset(0)).mode as i32
        || (**b0.offset(0)).mode as i32 != (**b2.offset(0)).mode as i32
        || (**b0.offset(0)).mode as i32 != (**b3.offset(0)).mode as i32)
        as i32;
    if different_mode != 0 {
        return;
    }
    let unsupported_mode: i32 = ((**b0.offset(0)).mode as i32 != NEARESTMV as i32
        && (**b0.offset(0)).mode as i32 != GLOBALMV as i32) as i32;
    if unsupported_mode != 0 {
        return;
    }
    let different_mv: i32 = ((**b0.offset(0)).mv[0].as_int != (**b1.offset(0)).mv[0].as_int
        || (**b0.offset(0)).mv[0].as_int != (**b2.offset(0)).mv[0].as_int
        || (**b0.offset(0)).mv[0].as_int != (**b3.offset(0)).mv[0].as_int)
        as i32;
    if different_mv != 0 {
        return;
    }
    let unsupported_motion_mode: i32 =
        ((**b0.offset(0)).motion_mode as i32 != (**b1.offset(0)).motion_mode as i32
            || (**b0.offset(0)).motion_mode as i32 != (**b2.offset(0)).motion_mode as i32
            || (**b0.offset(0)).motion_mode as i32 != (**b3.offset(0)).motion_mode as i32
            || (**b0.offset(0)).motion_mode as i32 != SIMPLE_TRANSLATION as i32) as i32;
    if unsupported_motion_mode != 0 {
        return;
    }
    let diffent_filter: i32 = ((**b0.offset(0)).interp_filters.as_int
        != (**b1.offset(0)).interp_filters.as_int
        || (**b0.offset(0)).interp_filters.as_int != (**b2.offset(0)).interp_filters.as_int
        || (**b0.offset(0)).interp_filters.as_int != (**b3.offset(0)).interp_filters.as_int)
        as i32;
    if diffent_filter != 0 {
        return;
    }
    let different_seg: i32 = ((**b0.offset(0)).segment_id() as i32
        != (**b1.offset(0)).segment_id() as i32
        || (**b0.offset(0)).segment_id() as i32 != (**b2.offset(0)).segment_id() as i32
        || (**b0.offset(0)).segment_id() as i32 != (**b3.offset(0)).segment_id() as i32)
        as i32;
    if different_seg != 0 {
        return;
    }
    let this_mi: *mut *mut MB_MODE_INFO = mib;
    let orig_bsize: BLOCK_SIZE = (**this_mi.offset(0)).bsize;
    let orig_partition: PARTITION_TYPE = (**this_mi.offset(0)).partition;
    (**this_mi.offset(0)).bsize = bsize;
    (**this_mi.offset(0)).partition = PARTITION_NONE as i32 as PARTITION_TYPE;
    (**this_mi.offset(0)).skip_txfm = 1 as u8;
    av1_set_offsets_without_segment_id(
        cpi,
        &raw mut (*tile_data).tile_info,
        x,
        mi_row,
        mi_col,
        bsize,
    );
    let ref_frame: MV_REFERENCE_FRAME = (**this_mi.offset(0)).ref_frame[0];
    let mut frame_mv: [[int_mv; 8]; 25] = [[int_mv { as_int: 0 }; 8]; 25];
    let mut yv12_mb: [[buf_2d; 3]; 8] = [[buf_2d {
        buf: 0 as *mut u8,
        buf0: 0 as *mut u8,
        width: 0,
        height: 0,
        stride: 0,
    }; 3]; 8];
    let force_skip_low_temp_var: i32 = 0;
    let mut skip_pred_mv: i32 = 0;
    let mut use_scaled_ref: bool = false;
    let mut i: i32 = 0;
    while i < MB_MODE_COUNT as i32 {
        let mut j: i32 = 0;
        while j < REF_FRAMES as i32 {
            frame_mv[i as usize][j as usize].as_int = INVALID_MV as u32;
            j += 1;
        }
        i += 1;
    }
    memcpy(
        ((*x).color_sensitivity).as_mut_ptr() as *mut core::ffi::c_void,
        ((*x).color_sensitivity_sb).as_mut_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[u8; 2]>() as usize,
    );
    skip_pred_mv = ((*x).nonrd_prune_ref_frame_search > 2
        && (*x).color_sensitivity[(1 - 1) as usize] as i32 != 2
        && (*x).color_sensitivity[(2 - 1) as usize] as i32 != 2) as i32;
    find_predictors(
        cpi,
        x,
        ref_frame,
        frame_mv.as_mut_ptr(),
        yv12_mb.as_mut_ptr(),
        bsize,
        force_skip_low_temp_var,
        skip_pred_mv,
        &raw mut use_scaled_ref,
    );
    let mut continue_merging: i32 = 1;
    if frame_mv[NEARESTMV as i32 as usize][ref_frame as usize]
        .as_mv
        .row as i32
        != (**b0.offset(0)).mv[0].as_mv.row as i32
        || frame_mv[NEARESTMV as i32 as usize][ref_frame as usize]
            .as_mv
            .col as i32
            != (**b0.offset(0)).mv[0].as_mv.col as i32
    {
        continue_merging = 0;
    }
    if continue_merging == 0 {
        (**this_mi.offset(0)).bsize = orig_bsize;
        (**this_mi.offset(0)).partition = orig_partition;
        av1_set_offsets_without_segment_id(
            cpi,
            &raw mut (*tile_data).tile_info,
            x,
            mi_row,
            mi_col,
            (**this_mi.offset(0)).bsize,
        );
        find_predictors(
            cpi,
            x,
            ref_frame,
            frame_mv.as_mut_ptr(),
            yv12_mb.as_mut_ptr(),
            (**this_mi.offset(0)).bsize,
            force_skip_low_temp_var,
            skip_pred_mv,
            &raw mut use_scaled_ref,
        );
    } else {
        let sf: *mut scale_factors = get_ref_scale_factors(cm, ref_frame);
        let is_scaled: i32 = av1_is_scaled(sf) as i32;
        let is_y_subpel_mv: i32 = (abs((**this_mi.offset(0)).mv[0].as_mv.row as i32) % 8 != 0
            || abs((**this_mi.offset(0)).mv[0].as_mv.col as i32) % 8 != 0)
            as i32;
        let is_uv_subpel_mv: i32 = (abs((**this_mi.offset(0)).mv[0].as_mv.row as i32) % 16 != 0
            || abs((**this_mi.offset(0)).mv[0].as_mv.col as i32) % 16 != 0)
            as i32;
        if (*(*cpi).ppi).use_svc != 0
            || is_scaled != 0
            || is_y_subpel_mv != 0
            || is_uv_subpel_mv != 0
        {
            let num_planes: i32 = av1_num_planes(cm) as i32;
            set_ref_ptrs(cm, xd, ref_frame, (**this_mi.offset(0)).ref_frame[1]);
            let cfg: *const YV12_BUFFER_CONFIG = get_ref_frame_yv12_buf(cm, ref_frame);
            av1_setup_pre_planes(
                xd,
                0,
                cfg,
                mi_row,
                mi_col,
                (*xd).block_ref_scale_factors[0],
                num_planes,
            );
            if (*(*cpi).ppi).use_svc == 0 && is_scaled == 0 && is_y_subpel_mv == 0 {
                if cfg!(debug_assertions) as i32 != 0 && !(is_uv_subpel_mv == 1) {
                    crate::platform::ferrisma_assert_fail(
                        b"is_uv_subpel_mv == 1\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                            as *const core::ffi::c_char,
                        2884 as u32,
                        (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                            *b"direct_partition_merging\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                av1_enc_build_inter_predictor(
                    cm,
                    xd,
                    mi_row,
                    mi_col,
                    0 as *const BUFFER_SET,
                    bsize,
                    1,
                    num_planes - 1,
                );
            } else {
                av1_enc_build_inter_predictor(
                    cm,
                    xd,
                    mi_row,
                    mi_col,
                    0 as *const BUFFER_SET,
                    bsize,
                    0,
                    num_planes - 1,
                );
            }
        }
        let mbmi_ext: *mut MB_MODE_INFO_EXT = &raw mut (*x).mbmi_ext;
        let mbmi_ext_frame: *mut MB_MODE_INFO_EXT_FRAME = (*x).mbmi_ext_frame;
        av1_copy_mbmi_ext_to_mbmi_ext_frame(
            mbmi_ext_frame,
            mbmi_ext,
            av1_ref_frame_type(((**this_mi.offset(0)).ref_frame).as_mut_ptr()) as u8,
        );
        let this_subsize: BLOCK_SIZE =
            get_partition_subsize(bsize, (**this_mi.offset(0)).partition) as BLOCK_SIZE;
        update_ext_partition_context(
            xd,
            mi_row,
            mi_col,
            this_subsize,
            bsize,
            (**this_mi.offset(0)).partition,
        );
        let num_planes_0: i32 = av1_num_planes(cm) as i32;
        av1_reset_entropy_context(xd, bsize, num_planes_0);
        let mut tx_size: TX_SIZE =
            tx_size_from_tx_mode(bsize, (*x).txfm_search_params.tx_mode_search_type);
        if (*xd).lossless[(**this_mi.offset(0)).segment_id() as usize] != 0 {
            tx_size = TX_4X4 as i32 as TX_SIZE;
        }
        (**this_mi.offset(0)).tx_size = tx_size;
        memset(
            ((**this_mi.offset(0)).inter_tx_size).as_mut_ptr() as *mut core::ffi::c_void,
            (**this_mi.offset(0)).tx_size as i32,
            ::core::mem::size_of::<[TX_SIZE; 16]>() as usize,
        );
        (*xd).above_txfm_context = (*((*cm).above_contexts.txfm)
            .offset((*tile_info).tile_row as isize))
        .offset(mi_col as isize);
        (*xd).left_txfm_context = ((*xd).left_txfm_context_buffer)
            .as_mut_ptr()
            .offset((mi_row & MAX_MIB_MASK) as isize);
        set_txfm_ctxs(
            (**this_mi.offset(0)).tx_size,
            (*xd).width as i32,
            (*xd).height as i32,
            ((**this_mi.offset(0)).skip_txfm as i32 != 0 && is_inter_block(*this_mi.offset(0)) != 0)
                as i32,
            xd,
        );
        let mut y: i32 = 0;
        while y < bs {
            let mut x_idx: i32 = 0;
            while x_idx < bs {
                let fresh27 =
                    &raw mut *this_mi.offset((x_idx + y * (*mi_params).mi_stride) as isize);
                *fresh27 = *this_mi.offset(0);
                x_idx += 1;
            }
            y += 1;
        }
        (**this_mi.offset(0)).num_proj_ref = 0 as u8;
        if warped_motion_update_num_proj_ref(cpi, *this_mi.offset(0)) != 0 {
            let mut pts: [i32; 16] = [0; 16];
            let mut pts_inref: [i32; 16] = [0; 16];
            (**this_mi.offset(0)).num_proj_ref =
                av1_findSamples(cm, xd, pts.as_mut_ptr(), pts_inref.as_mut_ptr());
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_nonrd_use_partition"
)]
pub unsafe extern "C-unwind" fn av1_nonrd_use_partition(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    mib: *mut *mut MB_MODE_INFO,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    pc_tree: *mut PC_TREE,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let tile_info: *mut TileInfo = &raw mut (*tile_data).tile_info;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    if cfg!(debug_assertions) as i32 != 0
        && !(bsize as i32 >= BLOCK_8X8 as i32 && bsize as i32 <= BLOCK_128X128 as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"bsize >= BLOCK_8X8 && bsize <= BLOCK_128X128\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            2980 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"av1_nonrd_use_partition\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let bs: i32 = mi_size_wide[bsize as usize] as i32;
    let hbs: i32 = bs / 2;
    let mut partition: PARTITION_TYPE = (if bsize as i32 >= BLOCK_8X8 as i32 {
        get_partition(cm, mi_row, mi_col, bsize) as i32
    } else {
        PARTITION_NONE as i32
    }) as PARTITION_TYPE;
    let mut subsize: BLOCK_SIZE = get_partition_subsize(bsize, partition);
    if cfg!(debug_assertions) as i32 != 0 && !(subsize as i32 <= BLOCK_LARGEST as i32) {
        crate::platform::ferrisma_assert_fail(
            b"subsize <= BLOCK_LARGEST\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            2987 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"av1_nonrd_use_partition\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let pl: i32 = if bsize as i32 >= BLOCK_8X8 as i32 {
        partition_plane_context(xd, mi_row, mi_col, bsize) as i32
    } else {
        0
    };
    let mut dummy_cost: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_invalid_rd_stats(&raw mut dummy_cost);
    if mi_row >= (*mi_params).mi_rows || mi_col >= (*mi_params).mi_cols {
        return;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(mi_size_wide[bsize as usize] as i32 == mi_size_high[bsize as usize] as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_size_wide[bsize] == mi_size_high[bsize]\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            2997 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"av1_nonrd_use_partition\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*xd).above_txfm_context = (*((*cm).above_contexts.txfm)
        .offset((*tile_info).tile_row as isize))
    .offset(mi_col as isize);
    (*xd).left_txfm_context = ((*xd).left_txfm_context_buffer)
        .as_mut_ptr()
        .offset((mi_row & MAX_MIB_MASK) as isize);
    set_mode_eval_params(cpi, x, DEFAULT_EVAL as i32 as MODE_EVAL_TYPE);
    (*x).reuse_inter_pred = (*cpi).sf.rt_sf.reuse_inter_pred_nonrd != 0;
    let mut change_none_to_split: i32 = 0;
    if partition as i32 == PARTITION_NONE as i32 && (*cpi).sf.rt_sf.nonrd_check_partition_split == 1
    {
        change_none_to_split = try_split_partition(
            cpi, td, tile_data, tile_info, tp, x, xd, mi_params, mi_row, mi_col, bsize, pl, pc_tree,
        );
        if change_none_to_split != 0 {
            partition = PARTITION_SPLIT as i32 as PARTITION_TYPE;
            subsize = get_partition_subsize(bsize, partition);
            if cfg!(debug_assertions) as i32 != 0 && !(subsize as i32 <= BLOCK_LARGEST as i32) {
                crate::platform::ferrisma_assert_fail(
                    b"subsize <= BLOCK_LARGEST\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3018 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"av1_nonrd_use_partition\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    (*pc_tree).partitioning = partition;
    let current_block_78: u64;
    match partition as i32 {
        0 => {
            if ((*pc_tree).none).is_null() {
                (*pc_tree).none = av1_alloc_pmc(cpi, bsize, &raw mut (*td).shared_coeff_buf);
                if ((*pc_tree).none).is_null() {
                    aom_internal_error(
                        (*xd).error_info as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate PICK_MODE_CONTEXT\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            } else {
                av1_reset_pmc((*pc_tree).none);
            }
            pick_sb_modes_nonrd(
                cpi,
                tile_data,
                x,
                mi_row,
                mi_col,
                &raw mut dummy_cost,
                bsize,
                (*pc_tree).none,
            );
            encode_b_nonrd(
                cpi,
                tile_data,
                td,
                tp,
                mi_row,
                mi_col,
                0 as RUN_TYPE,
                bsize,
                partition,
                (*pc_tree).none,
                0 as *mut i32,
            );
            current_block_78 = 4;
        }
        2 => {
            let mut i: i32 = 0;
            while i < SUB_PARTITIONS_RECT {
                if ((*pc_tree).vertical[i as usize]).is_null() {
                    (*pc_tree).vertical[i as usize] =
                        av1_alloc_pmc(cpi, subsize, &raw mut (*td).shared_coeff_buf);
                    if ((*pc_tree).vertical[i as usize]).is_null() {
                        aom_internal_error(
                            (*xd).error_info as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate PICK_MODE_CONTEXT\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                } else {
                    av1_reset_pmc((*pc_tree).vertical[i as usize]);
                }
                i += 1;
            }
            pick_sb_modes_nonrd(
                cpi,
                tile_data,
                x,
                mi_row,
                mi_col,
                &raw mut dummy_cost,
                subsize,
                (*pc_tree).vertical[0],
            );
            encode_b_nonrd(
                cpi,
                tile_data,
                td,
                tp,
                mi_row,
                mi_col,
                0 as RUN_TYPE,
                subsize,
                PARTITION_VERT as i32 as PARTITION_TYPE,
                (*pc_tree).vertical[0],
                0 as *mut i32,
            );
            if mi_col + hbs < (*mi_params).mi_cols && bsize as i32 > BLOCK_8X8 as i32 {
                pick_sb_modes_nonrd(
                    cpi,
                    tile_data,
                    x,
                    mi_row,
                    mi_col + hbs,
                    &raw mut dummy_cost,
                    subsize,
                    (*pc_tree).vertical[1],
                );
                encode_b_nonrd(
                    cpi,
                    tile_data,
                    td,
                    tp,
                    mi_row,
                    mi_col + hbs,
                    0 as RUN_TYPE,
                    subsize,
                    PARTITION_VERT as i32 as PARTITION_TYPE,
                    (*pc_tree).vertical[1],
                    0 as *mut i32,
                );
            }
            current_block_78 = 4;
        }
        1 => {
            let mut i_0: i32 = 0;
            while i_0 < SUB_PARTITIONS_RECT {
                if ((*pc_tree).horizontal[i_0 as usize]).is_null() {
                    (*pc_tree).horizontal[i_0 as usize] =
                        av1_alloc_pmc(cpi, subsize, &raw mut (*td).shared_coeff_buf);
                    if ((*pc_tree).horizontal[i_0 as usize]).is_null() {
                        aom_internal_error(
                            (*xd).error_info as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate PICK_MODE_CONTEXT\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                } else {
                    av1_reset_pmc((*pc_tree).horizontal[i_0 as usize]);
                }
                i_0 += 1;
            }
            pick_sb_modes_nonrd(
                cpi,
                tile_data,
                x,
                mi_row,
                mi_col,
                &raw mut dummy_cost,
                subsize,
                (*pc_tree).horizontal[0],
            );
            encode_b_nonrd(
                cpi,
                tile_data,
                td,
                tp,
                mi_row,
                mi_col,
                0 as RUN_TYPE,
                subsize,
                PARTITION_HORZ as i32 as PARTITION_TYPE,
                (*pc_tree).horizontal[0],
                0 as *mut i32,
            );
            if mi_row + hbs < (*mi_params).mi_rows && bsize as i32 > BLOCK_8X8 as i32 {
                pick_sb_modes_nonrd(
                    cpi,
                    tile_data,
                    x,
                    mi_row + hbs,
                    mi_col,
                    &raw mut dummy_cost,
                    subsize,
                    (*pc_tree).horizontal[1],
                );
                encode_b_nonrd(
                    cpi,
                    tile_data,
                    td,
                    tp,
                    mi_row + hbs,
                    mi_col,
                    0 as RUN_TYPE,
                    subsize,
                    PARTITION_HORZ as i32 as PARTITION_TYPE,
                    (*pc_tree).horizontal[1],
                    0 as *mut i32,
                );
            }
            current_block_78 = 4;
        }
        3 => {
            let mut i_1: i32 = 0;
            while i_1 < SUB_PARTITIONS_SPLIT {
                if ((*pc_tree).split[i_1 as usize]).is_null() {
                    (*pc_tree).split[i_1 as usize] =
                        av1_alloc_pc_tree_node(subsize) as *mut PC_TREE;
                    if ((*pc_tree).split[i_1 as usize]).is_null() {
                        aom_internal_error(
                            (*xd).error_info as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate PC_TREE\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
                (*(*pc_tree).split[i_1 as usize]).index = i_1;
                i_1 += 1;
            }
            if (*cpi).sf.rt_sf.nonrd_check_partition_merge_mode != 0
                && av1_is_leaf_split_partition(cm, mi_row, mi_col, bsize) != 0
                && frame_is_intra_only(cm) == 0
                && bsize as i32 <= BLOCK_64X64 as i32
            {
                try_merge(
                    cpi, td, tile_data, mib, tp, mi_row, mi_col, bsize, pc_tree, partition,
                    subsize, pl,
                );
            } else {
                let mut i_2: i32 = 0;
                while i_2 < SUB_PARTITIONS_SPLIT {
                    let x_idx: i32 = (i_2 & 1) * hbs;
                    let y_idx: i32 = (i_2 >> 1) * hbs;
                    let jj: i32 = i_2 >> 1;
                    let ii: i32 = i_2 & 0x1;
                    if !(mi_row + y_idx >= (*mi_params).mi_rows
                        || mi_col + x_idx >= (*mi_params).mi_cols)
                    {
                        av1_nonrd_use_partition(
                            cpi,
                            td,
                            tile_data,
                            mib.offset((jj * hbs * (*mi_params).mi_stride) as isize)
                                .offset((ii * hbs) as isize),
                            tp,
                            mi_row + y_idx,
                            mi_col + x_idx,
                            subsize,
                            (*pc_tree).split[i_2 as usize],
                        );
                    }
                    i_2 += 1;
                }
                if change_none_to_split == 0 {
                    if frame_is_intra_only(cm) == 0
                        && (*tile_data).allow_update_cdf == 0
                        && (*cpi).sf.rt_sf.partition_direct_merging != 0
                        && (*mode_costs).partition_cost[pl as usize][PARTITION_NONE as i32 as usize]
                            < (*mode_costs).partition_cost[pl as usize]
                                [PARTITION_SPLIT as i32 as usize]
                        && mi_row + bs <= (*mi_params).mi_rows
                        && mi_col + bs <= (*mi_params).mi_cols
                    {
                        direct_partition_merging(cpi, td, tile_data, mib, mi_row, mi_col, bsize);
                    }
                }
            }
            current_block_78 = 4;
        }
        6 | 7 | 4 | 5 | 8 | 9 => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Cannot handle extended partition types\"\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3135 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"av1_nonrd_use_partition\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            current_block_78 = 5;
        }
        _ => {
            current_block_78 = 5;
        }
    }
    match current_block_78 {
        5 => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3136 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"av1_nonrd_use_partition\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
        _ => {}
    };
}
unsafe extern "C-unwind" fn rd_try_subblock(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    is_last: i32,
    mi_row: i32,
    mi_col: i32,
    subsize: BLOCK_SIZE,
    mut best_rdcost: RD_STATS,
    sum_rdc: *mut RD_STATS,
    partition: PARTITION_TYPE,
    this_ctx: *mut PICK_MODE_CONTEXT,
) -> i32 {
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let orig_mult: i32 = (*x).rdmult;
    setup_block_rdmult(
        cpi,
        x,
        mi_row,
        mi_col,
        subsize,
        NO_AQ as i32 as AQ_MODE,
        0 as *mut MB_MODE_INFO,
    );
    av1_rd_cost_update((*x).rdmult, &raw mut best_rdcost);
    let mut rdcost_remaining: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_rd_stats_subtraction(
        (*x).rdmult,
        &raw mut best_rdcost,
        sum_rdc,
        &raw mut rdcost_remaining,
    );
    let mut this_rdc: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    pick_sb_modes(
        cpi,
        tile_data,
        x,
        mi_row,
        mi_col,
        &raw mut this_rdc,
        partition,
        subsize,
        this_ctx,
        rdcost_remaining,
    );
    if this_rdc.rate == i32::MAX {
        (*sum_rdc).rdcost = i64::MAX as i64;
    } else {
        (*sum_rdc).rate += this_rdc.rate;
        (*sum_rdc).dist += this_rdc.dist;
        av1_rd_cost_update((*x).rdmult, sum_rdc);
    }
    if (*sum_rdc).rdcost >= best_rdcost.rdcost {
        (*x).rdmult = orig_mult;
        return 0;
    }
    if is_last == 0 {
        av1_update_state(cpi, td, this_ctx, mi_row, mi_col, subsize, 1 as RUN_TYPE);
        encode_superblock(
            cpi,
            tile_data,
            td,
            tp,
            DRY_RUN_NORMAL as i32 as RUN_TYPE,
            subsize,
            0 as *mut i32,
        );
    }
    (*x).rdmult = orig_mult;
    return 1;
}
unsafe extern "C-unwind" fn rd_test_partition3(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    pc_tree: *mut PC_TREE,
    best_rdc: *mut RD_STATS,
    this_rdcost: *mut i64,
    ctxs: *mut *mut PICK_MODE_CONTEXT,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
    ab_subsize: *const BLOCK_SIZE,
    ab_mi_pos: *const [i32; 2],
    mode_cache: *mut *const MB_MODE_INFO,
) -> bool {
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *const MACROBLOCKD = &raw mut (*x).e_mbd;
    let pl: i32 = partition_plane_context(xd, mi_row, mi_col, bsize) as i32;
    let mut sum_rdc: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_init_rd_stats(&raw mut sum_rdc);
    sum_rdc.rate = (*x).mode_costs.partition_cost[pl as usize][partition as usize];
    sum_rdc.rdcost = (sum_rdc.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + (0 * (1 << RDDIV_BITS)) as i64;
    let mut i: i32 = 0;
    while i < SUB_PARTITIONS_AB {
        if !mode_cache.is_null() && !(*mode_cache.offset(i as isize)).is_null() {
            (*x).use_mb_mode_cache = 1;
            (*x).mb_mode_cache = *mode_cache.offset(i as isize);
        }
        let mode_search_success: i32 = rd_try_subblock(
            cpi,
            td,
            tile_data,
            tp,
            (i == SUB_PARTITIONS_AB - 1) as i32,
            (*ab_mi_pos.offset(i as isize))[0],
            (*ab_mi_pos.offset(i as isize))[1],
            *ab_subsize.offset(i as isize),
            *best_rdc,
            &raw mut sum_rdc,
            partition,
            *ctxs.offset(i as isize),
        ) as i32;
        (*x).use_mb_mode_cache = 0;
        (*x).mb_mode_cache = 0 as *const MB_MODE_INFO;
        if mode_search_success == 0 {
            return 0 != 0;
        }
        i += 1;
    }
    av1_rd_cost_update((*x).rdmult, &raw mut sum_rdc);
    *this_rdcost = sum_rdc.rdcost;
    if sum_rdc.rdcost >= (*best_rdc).rdcost {
        return 0 != 0;
    }
    sum_rdc.rdcost = (sum_rdc.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + sum_rdc.dist * (1 << RDDIV_BITS) as i64;
    *this_rdcost = sum_rdc.rdcost;
    if sum_rdc.rdcost >= (*best_rdc).rdcost {
        return 0 != 0;
    }
    *best_rdc = sum_rdc;
    (*pc_tree).partitioning = partition;
    return 1 != 0;
}
unsafe extern "C-unwind" fn init_partition_search_state_params(
    x: *mut MACROBLOCK,
    cpi: *mut AV1_COMP,
    part_search_state: *mut PartitionSearchState,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let blk_params: *mut PartitionBlkParams = &raw mut (*part_search_state).part_blk_params;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cpi).common.mi_params;
    (*blk_params).mi_step = mi_size_wide[bsize as usize] as i32 / 2;
    (*blk_params).mi_row = mi_row;
    (*blk_params).mi_col = mi_col;
    (*blk_params).mi_row_edge = mi_row + (*blk_params).mi_step;
    (*blk_params).mi_col_edge = mi_col + (*blk_params).mi_step;
    (*blk_params).width = block_size_wide[bsize as usize] as i32;
    (*blk_params).min_partition_size_1d =
        block_size_wide[(*x).sb_enc.min_partition_size as usize] as i32;
    (*blk_params).subsize = get_partition_subsize(bsize, PARTITION_SPLIT as i32 as PARTITION_TYPE);
    (*blk_params).split_bsize2 = (*blk_params).subsize;
    (*blk_params).bsize_at_least_8x8 = (bsize as i32 >= BLOCK_8X8 as i32) as i32;
    (*blk_params).bsize = bsize;
    (*blk_params).has_rows = ((*blk_params).mi_row_edge < (*mi_params).mi_rows) as i32;
    (*blk_params).has_cols = ((*blk_params).mi_col_edge < (*mi_params).mi_cols) as i32;
    (*part_search_state).intra_part_info = &raw mut (*x).part_search_info;
    if frame_is_intra_only(cm) != 0 && bsize as i32 == BLOCK_64X64 as i32 {
        (*(*part_search_state).intra_part_info).quad_tree_idx = 0;
        (*(*part_search_state).intra_part_info).cnn_output_valid = 0;
    }
    (*part_search_state).pl_ctx_idx = if (*blk_params).bsize_at_least_8x8 != 0 {
        partition_plane_context(xd, mi_row, mi_col, bsize)
    } else {
        0
    };
    let mode_costs: *mut ModeCosts = &raw mut (*x).mode_costs;
    (*part_search_state).partition_cost =
        ((*mode_costs).partition_cost[(*part_search_state).pl_ctx_idx as usize]).as_mut_ptr();
    let mut i: i32 = 0;
    while i < SUB_PARTITIONS_SPLIT {
        (*part_search_state).split_part_rect_win[i as usize].rect_part_win[HORZ as i32 as usize] =
            1;
        (*part_search_state).split_part_rect_win[i as usize].rect_part_win[VERT as i32 as usize] =
            1;
        i += 1;
    }
    av1_init_rd_stats(&raw mut (*part_search_state).this_rdc);
    (*part_search_state).none_rd = 0 as i64;
    memset(
        &raw mut (*part_search_state).split_rd as *mut [i64; 4] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i64; 4]>() as usize,
    );
    memset(
        &raw mut (*part_search_state).rect_part_rd as *mut [[i64; 2]; 2] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[i64; 2]; 2]>() as usize,
    );
    memset(
        &raw mut (*part_search_state).is_split_ctx_is_ready as *mut [i32; 2]
            as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 2]>() as usize,
    );
    memset(
        &raw mut (*part_search_state).is_rect_ctx_is_ready as *mut [i32; 2]
            as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 2]>() as usize,
    );
    (*part_search_state).ss_x = (*x).e_mbd.plane[1].subsampling_x;
    (*part_search_state).ss_y = (*x).e_mbd.plane[1].subsampling_y;
    (*part_search_state).terminate_partition_search = 0;
    (*part_search_state).do_square_split = (*blk_params).bsize_at_least_8x8;
    (*part_search_state).do_rectangular_split =
        ((*cpi).oxcf.part_cfg.enable_rect_partitions as i32 != 0
            && (*blk_params).bsize_at_least_8x8 != 0) as i32;
    memset(
        &raw mut (*part_search_state).prune_rect_part as *mut [i32; 2] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 2]>() as usize,
    );
    (*part_search_state).partition_none_allowed = av1_blk_has_rows_and_cols(blk_params) as i32;
    (*part_search_state).partition_rect_allowed[HORZ as i32 as usize] =
        ((*part_search_state).do_rectangular_split != 0
            && (*blk_params).has_cols != 0
            && get_plane_block_size(
                get_partition_subsize(bsize, PARTITION_HORZ as i32 as PARTITION_TYPE),
                (*part_search_state).ss_x,
                (*part_search_state).ss_y,
            ) as i32
                != BLOCK_INVALID as i32) as i32;
    (*part_search_state).partition_rect_allowed[VERT as i32 as usize] =
        ((*part_search_state).do_rectangular_split != 0
            && (*blk_params).has_rows != 0
            && get_plane_block_size(
                get_partition_subsize(bsize, PARTITION_VERT as i32 as PARTITION_TYPE),
                (*part_search_state).ss_x,
                (*part_search_state).ss_y,
            ) as i32
                != BLOCK_INVALID as i32) as i32;
    (*part_search_state).found_best_partition = 0 != 0;
}
unsafe extern "C-unwind" fn set_partition_cost_for_edge_blk(
    cm: *const AV1_COMMON,
    part_search_state: *mut PartitionSearchState,
) {
    let blk_params: PartitionBlkParams = (*part_search_state).part_blk_params;
    if cfg!(debug_assertions) as i32 != 0
        && !(blk_params.bsize_at_least_8x8 != 0 && (*part_search_state).pl_ctx_idx >= 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"blk_params.bsize_at_least_8x8 && part_search_state->pl_ctx_idx >= 0\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            3423 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"set_partition_cost_for_edge_blk\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let partition_cdf: *const aom_cdf_prob =
        ((*(*cm).fc).partition_cdf[(*part_search_state).pl_ctx_idx as usize]).as_mut_ptr();
    let max_cost: i32 = av1_cost_symbol(0 as aom_cdf_prob) as i32;
    let mut i: PARTITION_TYPE = 0 as PARTITION_TYPE;
    while (i as i32) < PARTITION_TYPES as i32 {
        (*part_search_state).tmp_partition_cost[i as usize] = max_cost;
        i = i.wrapping_add(1);
    }
    if blk_params.has_cols != 0 {
        let mut bot_cdf: [aom_cdf_prob; 2] = [0; 2];
        partition_gather_vert_alike(bot_cdf.as_mut_ptr(), partition_cdf, blk_params.bsize);
        static bot_inv_map: [i32; 2] = [PARTITION_HORZ as i32, PARTITION_SPLIT as i32];
        av1_cost_tokens_from_cdf(
            ((*part_search_state).tmp_partition_cost).as_mut_ptr(),
            bot_cdf.as_mut_ptr(),
            core::ptr::addr_of!(bot_inv_map).cast::<i32>(),
        );
    } else if blk_params.has_rows != 0 {
        let mut rhs_cdf: [aom_cdf_prob; 2] = [0; 2];
        partition_gather_horz_alike(rhs_cdf.as_mut_ptr(), partition_cdf, blk_params.bsize);
        static rhs_inv_map: [i32; 2] = [PARTITION_VERT as i32, PARTITION_SPLIT as i32];
        av1_cost_tokens_from_cdf(
            ((*part_search_state).tmp_partition_cost).as_mut_ptr(),
            rhs_cdf.as_mut_ptr(),
            core::ptr::addr_of!(rhs_inv_map).cast::<i32>(),
        );
    } else {
        (*part_search_state).tmp_partition_cost[PARTITION_SPLIT as i32 as usize] = 0;
    }
    (*part_search_state).partition_cost = ((*part_search_state).tmp_partition_cost).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn reset_part_limitations(
    cpi: *mut AV1_COMP,
    part_search_state: *mut PartitionSearchState,
) {
    let mut blk_params: PartitionBlkParams = (*part_search_state).part_blk_params;
    let is_rect_part_allowed_0: i32 = (blk_params.bsize_at_least_8x8 != 0
        && (*cpi).oxcf.part_cfg.enable_rect_partitions as i32 != 0
        && blk_params.width > blk_params.min_partition_size_1d)
        as i32;
    (*part_search_state).do_square_split = (blk_params.bsize_at_least_8x8 != 0
        && blk_params.width > blk_params.min_partition_size_1d)
        as i32;
    (*part_search_state).partition_none_allowed =
        (av1_blk_has_rows_and_cols(&raw mut blk_params) as i32 != 0
            && blk_params.width >= blk_params.min_partition_size_1d) as i32;
    (*part_search_state).partition_rect_allowed[HORZ as i32 as usize] = (blk_params.has_cols != 0
        && is_rect_part_allowed_0 != 0
        && get_plane_block_size(
            get_partition_subsize(blk_params.bsize, PARTITION_HORZ as i32 as PARTITION_TYPE),
            (*part_search_state).ss_x,
            (*part_search_state).ss_y,
        ) as i32
            != BLOCK_INVALID as i32)
        as i32;
    (*part_search_state).partition_rect_allowed[VERT as i32 as usize] = (blk_params.has_rows != 0
        && is_rect_part_allowed_0 != 0
        && get_plane_block_size(
            get_partition_subsize(blk_params.bsize, PARTITION_VERT as i32 as PARTITION_TYPE),
            (*part_search_state).ss_x,
            (*part_search_state).ss_y,
        ) as i32
            != BLOCK_INVALID as i32)
        as i32;
    (*part_search_state).terminate_partition_search = 0;
}
unsafe extern "C-unwind" fn rd_pick_rect_partition(
    cpi: *mut AV1_COMP,
    tile_data: *mut TileDataEnc,
    x: *mut MACROBLOCK,
    cur_partition_ctx: *mut PICK_MODE_CONTEXT,
    part_search_state: *mut PartitionSearchState,
    best_rdc: *mut RD_STATS,
    idx: i32,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    partition_type: PARTITION_TYPE,
) {
    let mut best_remain_rdcost: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_rd_stats_subtraction(
        (*x).rdmult,
        best_rdc,
        &raw mut (*part_search_state).sum_rdc,
        &raw mut best_remain_rdcost,
    );
    pick_sb_modes(
        cpi,
        tile_data,
        x,
        mi_row,
        mi_col,
        &raw mut (*part_search_state).this_rdc,
        partition_type,
        bsize,
        cur_partition_ctx,
        best_remain_rdcost,
    );
    av1_rd_cost_update((*x).rdmult, &raw mut (*part_search_state).this_rdc);
    if (*part_search_state).this_rdc.rate == i32::MAX {
        (*part_search_state).sum_rdc.rdcost = i64::MAX as i64;
    } else {
        (*part_search_state).sum_rdc.rate += (*part_search_state).this_rdc.rate;
        (*part_search_state).sum_rdc.dist += (*part_search_state).this_rdc.dist;
        av1_rd_cost_update((*x).rdmult, &raw mut (*part_search_state).sum_rdc);
    }
    let rect_part: RECT_PART_TYPE = (if partition_type as i32 == PARTITION_HORZ as i32 {
        HORZ as i32
    } else {
        VERT as i32
    }) as RECT_PART_TYPE;
    (*part_search_state).rect_part_rd[rect_part as usize][idx as usize] =
        (*part_search_state).this_rdc.rdcost;
}
#[inline]
unsafe extern "C-unwind" fn is_rect_part_allowed(
    cpi: *const AV1_COMP,
    part_search_state: *const PartitionSearchState,
    active_edge: *const active_edge_info,
    rect_part: RECT_PART_TYPE,
    mi_pos: i32,
) -> i32 {
    let blk_params: *const PartitionBlkParams = &(*part_search_state).part_blk_params;
    let is_part_allowed: i32 = ((*part_search_state).terminate_partition_search == 0
        && (*part_search_state).partition_rect_allowed[rect_part as usize] != 0
        && (*part_search_state).prune_rect_part[rect_part as usize] == 0
        && ((*part_search_state).do_rectangular_split != 0
            || (*active_edge.offset(rect_part as isize)).expect("non-null function pointer")(
                cpi,
                mi_pos,
                (*blk_params).mi_step,
            ) != 0)) as i32;
    return is_part_allowed;
}
unsafe extern "C-unwind" fn rectangular_partition_search(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    x: *mut MACROBLOCK,
    pc_tree: *mut PC_TREE,
    x_ctx: *mut RD_SEARCH_MACROBLOCK_CONTEXT,
    part_search_state: *mut PartitionSearchState,
    best_rdc: *mut RD_STATS,
    rect_part_win_info: *mut RD_RECT_PART_WIN_INFO,
    start_type: RECT_PART_TYPE,
    end_type: RECT_PART_TYPE,
) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let mut blk_params: PartitionBlkParams = (*part_search_state).part_blk_params;
    let sum_rdc: *mut RD_STATS = &raw mut (*part_search_state).sum_rdc;
    let rect_partition_type: [i32; 2] = [PARTITION_HORZ as i32, PARTITION_VERT as i32];
    let mi_pos_rect: [[[i32; 2]; 2]; 2] = [
        [
            [blk_params.mi_row, blk_params.mi_col],
            [blk_params.mi_row_edge, blk_params.mi_col],
        ],
        [
            [blk_params.mi_row, blk_params.mi_col],
            [blk_params.mi_row, blk_params.mi_col_edge],
        ],
    ];
    let mut active_edge_type: [active_edge_info; 2] =
        [Some(av1_active_h_edge), Some(av1_active_v_edge)];
    let is_not_edge_block: [i32; 2] = [blk_params.has_rows, blk_params.has_cols];
    let mut cur_ctx: [[*mut *mut PICK_MODE_CONTEXT; 2]; 2] = [
        [
            &raw mut *((*pc_tree).horizontal).as_mut_ptr().offset(0) as *mut *mut PICK_MODE_CONTEXT,
            &raw mut *((*pc_tree).horizontal).as_mut_ptr().offset(1) as *mut *mut PICK_MODE_CONTEXT,
        ],
        [
            &raw mut *((*pc_tree).vertical).as_mut_ptr().offset(0) as *mut *mut PICK_MODE_CONTEXT,
            &raw mut *((*pc_tree).vertical).as_mut_ptr().offset(1) as *mut *mut PICK_MODE_CONTEXT,
        ],
    ];
    let mut i: RECT_PART_TYPE = start_type;
    while i as i32 <= end_type as i32 {
        if cfg!(debug_assertions) as i32 != 0
            && !((*cpi).oxcf.part_cfg.enable_rect_partitions
                || (*part_search_state).partition_rect_allowed[i as usize] == 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES(!cpi->oxcf.part_cfg.enable_rect_partitions, !part_search_state->partition_rect_allowed[i])\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                3571 as u32,
                (::core::mem::transmute::<
                    [u8; 29],
                    [core::ffi::c_char; 29],
                >(*b"rectangular_partition_search\0"))
                    .as_ptr(),
            );
        } else {
        };
        if !(is_rect_part_allowed(
            cpi,
            part_search_state,
            active_edge_type.as_mut_ptr(),
            i,
            mi_pos_rect[i as usize][0][i as usize],
        ) == 0)
        {
            let mut sub_part_idx: i32 = 0;
            let partition_type: PARTITION_TYPE = rect_partition_type[i as usize] as PARTITION_TYPE;
            blk_params.subsize = get_partition_subsize(blk_params.bsize, partition_type);
            if cfg!(debug_assertions) as i32 != 0
                && !(blk_params.subsize as i32 <= BLOCK_LARGEST as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"blk_params.subsize <= BLOCK_LARGEST\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3583 as u32,
                    (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                        *b"rectangular_partition_search\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            av1_init_rd_stats(sum_rdc);
            let mut j: i32 = 0;
            while j < SUB_PARTITIONS_RECT {
                if (*(cur_ctx[i as usize][j as usize]).offset(0)).is_null() {
                    let fresh43 = &raw mut *(cur_ctx[i as usize][j as usize]).offset(0);
                    *fresh43 =
                        av1_alloc_pmc(cpi, blk_params.subsize, &raw mut (*td).shared_coeff_buf);
                    if (*(cur_ctx[i as usize][j as usize]).offset(0)).is_null() {
                        aom_internal_error(
                            (*x).e_mbd.error_info as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate PICK_MODE_CONTEXT\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
                j += 1;
            }
            (*sum_rdc).rate =
                *((*part_search_state).partition_cost).offset(partition_type as isize);
            (*sum_rdc).rdcost =
                ((*sum_rdc).rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                    + (0 * (1 << RDDIV_BITS)) as i64;
            rd_pick_rect_partition(
                cpi,
                tile_data,
                x,
                *(cur_ctx[i as usize][sub_part_idx as usize]).offset(0),
                part_search_state,
                best_rdc,
                0,
                mi_pos_rect[i as usize][sub_part_idx as usize][0],
                mi_pos_rect[i as usize][sub_part_idx as usize][1],
                blk_params.subsize,
                partition_type,
            );
            if (*sum_rdc).rdcost < (*best_rdc).rdcost && is_not_edge_block[i as usize] != 0 {
                let mbmi: *const MB_MODE_INFO =
                    &raw mut (**(*(*cur_ctx.as_mut_ptr().offset(i as isize))
                        .as_mut_ptr()
                        .offset(sub_part_idx as isize))
                    .offset(0))
                    .mic;
                let pmi: *const PALETTE_MODE_INFO = &(*mbmi).palette_mode_info;
                if (*pmi).palette_size[PLANE_TYPE_Y as i32 as usize] as i32 == 0
                    && (*pmi).palette_size[PLANE_TYPE_UV as i32 as usize] as i32 == 0
                {
                    if (*mbmi).uv_mode as i32 != UV_CFL_PRED as i32 {
                        (*part_search_state).is_rect_ctx_is_ready[i as usize] = 1;
                    }
                }
                av1_update_state(
                    cpi,
                    td,
                    *(cur_ctx[i as usize][sub_part_idx as usize]).offset(0),
                    blk_params.mi_row,
                    blk_params.mi_col,
                    blk_params.subsize,
                    DRY_RUN_NORMAL as i32 as RUN_TYPE,
                );
                encode_superblock(
                    cpi,
                    tile_data,
                    td,
                    tp,
                    DRY_RUN_NORMAL as i32 as RUN_TYPE,
                    blk_params.subsize,
                    0 as *mut i32,
                );
                sub_part_idx = 1;
                rd_pick_rect_partition(
                    cpi,
                    tile_data,
                    x,
                    *(cur_ctx[i as usize][sub_part_idx as usize]).offset(0),
                    part_search_state,
                    best_rdc,
                    1,
                    mi_pos_rect[i as usize][sub_part_idx as usize][0],
                    mi_pos_rect[i as usize][sub_part_idx as usize][1],
                    blk_params.subsize,
                    partition_type,
                );
            }
            if (*sum_rdc).rdcost < (*best_rdc).rdcost {
                (*sum_rdc).rdcost =
                    ((*sum_rdc).rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                        + (*sum_rdc).dist * (1 << RDDIV_BITS) as i64;
                if (*sum_rdc).rdcost < (*best_rdc).rdcost {
                    *best_rdc = *sum_rdc;
                    (*part_search_state).found_best_partition = 1 != 0;
                    (*pc_tree).partitioning = partition_type;
                }
            } else if !rect_part_win_info.is_null() {
                (*rect_part_win_info).rect_part_win[i as usize] = 0;
            }
            av1_restore_context(
                x,
                x_ctx,
                blk_params.mi_row,
                blk_params.mi_col,
                blk_params.bsize,
                av1_num_planes(cm),
            );
        }
        i = i.wrapping_add(1);
    }
}
unsafe extern "C-unwind" fn rd_pick_ab_part(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    x: *mut MACROBLOCK,
    x_ctx: *mut RD_SEARCH_MACROBLOCK_CONTEXT,
    pc_tree: *mut PC_TREE,
    dst_ctxs: *mut *mut PICK_MODE_CONTEXT,
    part_search_state: *mut PartitionSearchState,
    best_rdc: *mut RD_STATS,
    ab_subsize: *const BLOCK_SIZE,
    ab_mi_pos: *const [i32; 2],
    part_type: PARTITION_TYPE,
    mode_cache: *mut *const MB_MODE_INFO,
) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let blk_params: PartitionBlkParams = (*part_search_state).part_blk_params;
    let mi_row: i32 = blk_params.mi_row;
    let mi_col: i32 = blk_params.mi_col;
    let bsize: BLOCK_SIZE = blk_params.bsize;
    let mut this_rdcost: i64 = 0 as i64;
    let find_best_ab_part: bool = rd_test_partition3(
        cpi,
        td,
        tile_data,
        tp,
        pc_tree,
        best_rdc,
        &raw mut this_rdcost,
        dst_ctxs,
        mi_row,
        mi_col,
        bsize,
        part_type,
        ab_subsize,
        ab_mi_pos,
        mode_cache,
    ) as bool;
    (*part_search_state).found_best_partition =
        ((*part_search_state).found_best_partition as i32 | find_best_ab_part as i32) != 0;
    av1_restore_context(x, x_ctx, mi_row, mi_col, bsize, av1_num_planes(cm));
}
#[inline]
unsafe extern "C-unwind" fn set_mode_search_ctx(
    pc_tree: *mut PC_TREE,
    is_ctx_ready: *const [i32; 2],
    mode_srch_ctx: *mut [*mut *mut PICK_MODE_CONTEXT; 2],
) {
    let fresh38 = &raw mut (*mode_srch_ctx.offset(HORZ_B as i32 as isize))[0];
    *fresh38 =
        &raw mut *((*pc_tree).horizontal).as_mut_ptr().offset(0) as *mut *mut PICK_MODE_CONTEXT;
    let fresh39 = &raw mut (*mode_srch_ctx.offset(VERT_B as i32 as isize))[0];
    *fresh39 =
        &raw mut *((*pc_tree).vertical).as_mut_ptr().offset(0) as *mut *mut PICK_MODE_CONTEXT;
    if (*is_ctx_ready.offset(HORZ_A as i32 as isize))[0] != 0 {
        let fresh40 = &raw mut (*mode_srch_ctx.offset(HORZ_A as i32 as isize))[0];
        *fresh40 = &raw mut (**((*pc_tree).split).as_mut_ptr().offset(0)).none;
    }
    if (*is_ctx_ready.offset(VERT_A as i32 as isize))[0] != 0 {
        let fresh41 = &raw mut (*mode_srch_ctx.offset(VERT_A as i32 as isize))[0];
        *fresh41 = &raw mut (**((*pc_tree).split).as_mut_ptr().offset(0)).none;
    }
    if (*is_ctx_ready.offset(HORZ_A as i32 as isize))[1] != 0 {
        let fresh42 = &raw mut (*mode_srch_ctx.offset(HORZ_A as i32 as isize))[1];
        *fresh42 = &raw mut (**((*pc_tree).split).as_mut_ptr().offset(1)).none;
    }
}
#[inline]
unsafe extern "C-unwind" fn copy_partition_mode_from_mode_context(
    dst_mode: *mut *const MB_MODE_INFO,
    ctx: *const PICK_MODE_CONTEXT,
) {
    if !ctx.is_null() && (*ctx).rd_stats.rate < i32::MAX {
        *dst_mode = &(*ctx).mic;
    } else {
        *dst_mode = 0 as *const MB_MODE_INFO;
    };
}
#[inline]
unsafe extern "C-unwind" fn copy_partition_mode_from_pc_tree(
    dst_mode: *mut *const MB_MODE_INFO,
    pc_tree: *const PC_TREE,
) {
    if !pc_tree.is_null() {
        copy_partition_mode_from_mode_context(dst_mode, (*pc_tree).none);
    } else {
        *dst_mode = 0 as *const MB_MODE_INFO;
    };
}
#[inline]
unsafe extern "C-unwind" fn set_mode_cache_for_partition_ab(
    mode_cache: *mut *const MB_MODE_INFO,
    pc_tree: *const PC_TREE,
    ab_part_type: AB_PART_TYPE,
) {
    match ab_part_type as i32 {
        0 => {
            copy_partition_mode_from_pc_tree(&raw mut *mode_cache.offset(0), (*pc_tree).split[0]);
            copy_partition_mode_from_pc_tree(&raw mut *mode_cache.offset(1), (*pc_tree).split[1]);
            copy_partition_mode_from_mode_context(
                &raw mut *mode_cache.offset(2),
                (*pc_tree).horizontal[1],
            );
        }
        1 => {
            copy_partition_mode_from_mode_context(
                &raw mut *mode_cache.offset(0),
                (*pc_tree).horizontal[0],
            );
            copy_partition_mode_from_pc_tree(&raw mut *mode_cache.offset(1), (*pc_tree).split[2]);
            copy_partition_mode_from_pc_tree(&raw mut *mode_cache.offset(2), (*pc_tree).split[3]);
        }
        2 => {
            copy_partition_mode_from_pc_tree(&raw mut *mode_cache.offset(0), (*pc_tree).split[0]);
            copy_partition_mode_from_pc_tree(&raw mut *mode_cache.offset(1), (*pc_tree).split[2]);
            copy_partition_mode_from_mode_context(
                &raw mut *mode_cache.offset(2),
                (*pc_tree).vertical[1],
            );
        }
        3 => {
            copy_partition_mode_from_mode_context(
                &raw mut *mode_cache.offset(0),
                (*pc_tree).vertical[0],
            );
            copy_partition_mode_from_pc_tree(&raw mut *mode_cache.offset(1), (*pc_tree).split[1]);
            copy_partition_mode_from_pc_tree(&raw mut *mode_cache.offset(2), (*pc_tree).split[3]);
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid ab partition type!\\n\"\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3766 as u32,
                    (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                        *b"set_mode_cache_for_partition_ab\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    };
}
unsafe extern "C-unwind" fn ab_partitions_search(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    x: *mut MACROBLOCK,
    x_ctx: *mut RD_SEARCH_MACROBLOCK_CONTEXT,
    pc_tree: *mut PC_TREE,
    part_search_state: *mut PartitionSearchState,
    best_rdc: *mut RD_STATS,
    rect_part_win_info: *mut RD_RECT_PART_WIN_INFO,
    pb_source_variance: i32,
    ext_partition_allowed: i32,
    start_type: AB_PART_TYPE,
    end_type: AB_PART_TYPE,
) {
    let mut blk_params: PartitionBlkParams = (*part_search_state).part_blk_params;
    let mi_row: i32 = blk_params.mi_row;
    let mi_col: i32 = blk_params.mi_col;
    let bsize: BLOCK_SIZE = blk_params.bsize;
    if (*part_search_state).terminate_partition_search != 0 {
        return;
    }
    let mut ab_partitions_allowed: [i32; 4] = [0; 4];
    av1_prune_ab_partitions(
        cpi,
        x,
        pc_tree,
        pb_source_variance,
        (*best_rdc).rdcost,
        rect_part_win_info,
        ext_partition_allowed != 0,
        part_search_state,
        ab_partitions_allowed.as_mut_ptr(),
    );
    let is_ctx_ready: [[i32; 2]; 4] = [
        [
            (*part_search_state).is_split_ctx_is_ready[0],
            (*part_search_state).is_split_ctx_is_ready[1],
        ],
        [
            (*part_search_state).is_rect_ctx_is_ready[HORZ as i32 as usize],
            0,
        ],
        [(*part_search_state).is_split_ctx_is_ready[0], 0],
        [
            (*part_search_state).is_rect_ctx_is_ready[VERT as i32 as usize],
            0,
        ],
    ];
    let cur_part_ctxs: [*mut *mut PICK_MODE_CONTEXT; 4] = [
        ((*pc_tree).horizontala).as_mut_ptr(),
        ((*pc_tree).horizontalb).as_mut_ptr(),
        ((*pc_tree).verticala).as_mut_ptr(),
        ((*pc_tree).verticalb).as_mut_ptr(),
    ];
    let mut mode_srch_ctx: [[*mut *mut PICK_MODE_CONTEXT; 2]; 4] =
        [[0 as *mut *mut PICK_MODE_CONTEXT; 2]; 4];
    set_mode_search_ctx(pc_tree, is_ctx_ready.as_ptr(), mode_srch_ctx.as_mut_ptr());
    let ab_subsize: [[BLOCK_SIZE; 3]; 4] = [
        [
            blk_params.split_bsize2,
            blk_params.split_bsize2,
            get_partition_subsize(bsize, PARTITION_HORZ_A as i32 as PARTITION_TYPE),
        ],
        [
            get_partition_subsize(bsize, PARTITION_HORZ_B as i32 as PARTITION_TYPE),
            blk_params.split_bsize2,
            blk_params.split_bsize2,
        ],
        [
            blk_params.split_bsize2,
            blk_params.split_bsize2,
            get_partition_subsize(bsize, PARTITION_VERT_A as i32 as PARTITION_TYPE),
        ],
        [
            get_partition_subsize(bsize, PARTITION_VERT_B as i32 as PARTITION_TYPE),
            blk_params.split_bsize2,
            blk_params.split_bsize2,
        ],
    ];
    let ab_mi_pos: [[[i32; 2]; 3]; 4] = [
        [
            [mi_row, mi_col],
            [mi_row, blk_params.mi_col_edge],
            [blk_params.mi_row_edge, mi_col],
        ],
        [
            [mi_row, mi_col],
            [blk_params.mi_row_edge, mi_col],
            [blk_params.mi_row_edge, blk_params.mi_col_edge],
        ],
        [
            [mi_row, mi_col],
            [blk_params.mi_row_edge, mi_col],
            [mi_row, blk_params.mi_col_edge],
        ],
        [
            [mi_row, mi_col],
            [mi_row, blk_params.mi_col_edge],
            [blk_params.mi_row_edge, blk_params.mi_col_edge],
        ],
    ];
    let mut ab_part_type: AB_PART_TYPE = start_type;
    while ab_part_type as i32 <= end_type as i32 {
        let part_type: PARTITION_TYPE =
            (ab_part_type as i32 + PARTITION_HORZ_A as i32) as PARTITION_TYPE;
        if !(ab_partitions_allowed[ab_part_type as usize] == 0) {
            blk_params.subsize = get_partition_subsize(bsize, part_type);
            let mut i: i32 = 0;
            while i < SUB_PARTITIONS_AB {
                let fresh37 = &raw mut *(cur_part_ctxs[ab_part_type as usize]).offset(i as isize);
                *fresh37 = av1_alloc_pmc(
                    cpi,
                    ab_subsize[ab_part_type as usize][i as usize],
                    &raw mut (*td).shared_coeff_buf,
                );
                if (*(cur_part_ctxs[ab_part_type as usize]).offset(i as isize)).is_null() {
                    aom_internal_error(
                        (*x).e_mbd.error_info as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate PICK_MODE_CONTEXT\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
                (**(cur_part_ctxs[ab_part_type as usize]).offset(i as isize)).rd_mode_is_ready = 0;
                i += 1;
            }
            if (*cpi).sf.part_sf.reuse_prev_rd_results_for_part_ab != 0 {
                if is_ctx_ready[ab_part_type as usize][0] != 0 {
                    av1_copy_tree_context(
                        *(cur_part_ctxs[ab_part_type as usize]).offset(0),
                        *(mode_srch_ctx[ab_part_type as usize][0]).offset(0),
                    );
                    (**(cur_part_ctxs[ab_part_type as usize]).offset(0))
                        .mic
                        .partition = part_type;
                    (**(cur_part_ctxs[ab_part_type as usize]).offset(0)).rd_mode_is_ready = 1;
                    if is_ctx_ready[ab_part_type as usize][1] != 0 {
                        av1_copy_tree_context(
                            *(cur_part_ctxs[ab_part_type as usize]).offset(1),
                            *(mode_srch_ctx[ab_part_type as usize][1]).offset(0),
                        );
                        (**(cur_part_ctxs[ab_part_type as usize]).offset(1))
                            .mic
                            .partition = part_type;
                        (**(cur_part_ctxs[ab_part_type as usize]).offset(1)).rd_mode_is_ready = 1;
                    }
                }
            }
            let mut mode_cache: [*const MB_MODE_INFO; 3] = [
                0 as *const MB_MODE_INFO,
                0 as *const MB_MODE_INFO,
                0 as *const MB_MODE_INFO,
            ];
            if (*cpi).sf.part_sf.reuse_best_prediction_for_part_ab != 0 {
                set_mode_cache_for_partition_ab(mode_cache.as_mut_ptr(), pc_tree, ab_part_type);
            }
            rd_pick_ab_part(
                cpi,
                td,
                tile_data,
                tp,
                x,
                x_ctx,
                pc_tree,
                cur_part_ctxs[ab_part_type as usize],
                part_search_state,
                best_rdc,
                (ab_subsize[ab_part_type as usize]).as_ptr(),
                (ab_mi_pos[ab_part_type as usize]).as_ptr(),
                part_type,
                mode_cache.as_mut_ptr(),
            );
        }
        ab_part_type = ab_part_type.wrapping_add(1);
    }
}
unsafe extern "C-unwind" fn set_mi_pos_partition4(
    inc_step: *const i32,
    mi_pos: *mut [i32; 2],
    mi_row: i32,
    mi_col: i32,
) {
    let mut i: PART4_TYPES = 0 as PART4_TYPES;
    while (i as i32) < SUB_PARTITIONS_PART4 {
        (*mi_pos.offset(i as isize))[0] =
            mi_row + i as i32 * *inc_step.offset(HORZ4 as i32 as isize);
        (*mi_pos.offset(i as isize))[1] =
            mi_col + i as i32 * *inc_step.offset(VERT4 as i32 as isize);
        i = i.wrapping_add(1);
    }
}
unsafe extern "C-unwind" fn set_4_part_ctx_and_rdcost(
    x: *mut MACROBLOCK,
    cpi: *const AV1_COMP,
    td: *mut ThreadData,
    cur_part_ctx: *mut *mut PICK_MODE_CONTEXT,
    part_search_state: *mut PartitionSearchState,
    partition_type: PARTITION_TYPE,
    bsize: BLOCK_SIZE,
) {
    av1_init_rd_stats(&raw mut (*part_search_state).sum_rdc);
    let subsize: i32 = get_partition_subsize(bsize, partition_type) as i32;
    (*part_search_state).sum_rdc.rate =
        *((*part_search_state).partition_cost).offset(partition_type as isize);
    (*part_search_state).sum_rdc.rdcost =
        ((*part_search_state).sum_rdc.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (0 * (1 << RDDIV_BITS)) as i64;
    let mut i: PART4_TYPES = 0 as PART4_TYPES;
    while (i as i32) < SUB_PARTITIONS_PART4 {
        let fresh36 = &raw mut *cur_part_ctx.offset(i as isize);
        *fresh36 = av1_alloc_pmc(
            cpi as *const AV1_COMP,
            subsize as BLOCK_SIZE,
            &raw mut (*td).shared_coeff_buf,
        );
        if (*cur_part_ctx.offset(i as isize)).is_null() {
            aom_internal_error(
                (*x).e_mbd.error_info as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate PICK_MODE_CONTEXT\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        i = i.wrapping_add(1);
    }
}
unsafe extern "C-unwind" fn rd_pick_4partition(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    x: *mut MACROBLOCK,
    x_ctx: *mut RD_SEARCH_MACROBLOCK_CONTEXT,
    pc_tree: *mut PC_TREE,
    cur_part_ctx: *mut *mut PICK_MODE_CONTEXT,
    part_search_state: *mut PartitionSearchState,
    best_rdc: *mut RD_STATS,
    inc_step: *const i32,
    partition_type: PARTITION_TYPE,
) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let mut blk_params: PartitionBlkParams = (*part_search_state).part_blk_params;
    let mi_pos_check: [i32; 2] = [(*cm).mi_params.mi_rows, (*cm).mi_params.mi_cols];
    let part4_idx: PART4_TYPES =
        (partition_type as i32 != PARTITION_HORZ_4 as i32) as i32 as PART4_TYPES;
    let mut mi_pos: [[i32; 2]; 4] = [[0; 2]; 4];
    blk_params.subsize = get_partition_subsize(blk_params.bsize, partition_type);
    set_4_part_ctx_and_rdcost(
        x,
        cpi,
        td,
        cur_part_ctx,
        part_search_state,
        partition_type,
        blk_params.bsize,
    );
    set_mi_pos_partition4(
        inc_step,
        mi_pos.as_mut_ptr(),
        blk_params.mi_row,
        blk_params.mi_col,
    );
    let mut i: PART4_TYPES = 0 as PART4_TYPES;
    while (i as i32) < SUB_PARTITIONS_PART4 {
        if i as i32 > 0
            && mi_pos[i as usize][part4_idx as usize] >= mi_pos_check[part4_idx as usize]
        {
            break;
        }
        (**cur_part_ctx.offset(i as isize)).rd_mode_is_ready = 0;
        if rd_try_subblock(
            cpi,
            td,
            tile_data,
            tp,
            (i as i32 == SUB_PARTITIONS_PART4 - 1) as i32,
            mi_pos[i as usize][0],
            mi_pos[i as usize][1],
            blk_params.subsize,
            *best_rdc,
            &raw mut (*part_search_state).sum_rdc,
            partition_type,
            *cur_part_ctx.offset(i as isize),
        ) == 0
        {
            av1_invalid_rd_stats(&raw mut (*part_search_state).sum_rdc);
            break;
        } else {
            i = i.wrapping_add(1);
        }
    }
    av1_rd_cost_update((*x).rdmult, &raw mut (*part_search_state).sum_rdc);
    if (*part_search_state).sum_rdc.rdcost < (*best_rdc).rdcost {
        *best_rdc = (*part_search_state).sum_rdc;
        (*part_search_state).found_best_partition = 1 != 0;
        (*pc_tree).partitioning = partition_type;
    }
    av1_restore_context(
        x,
        x_ctx,
        blk_params.mi_row,
        blk_params.mi_col,
        blk_params.bsize,
        av1_num_planes(cm),
    );
}
#[inline]
unsafe extern "C-unwind" fn prune_ext_part_none_skippable(
    part_none: *mut PICK_MODE_CONTEXT,
    must_find_valid_partition: i32,
    skip_non_sq_part_based_on_none: i32,
    bsize: BLOCK_SIZE,
) -> i32 {
    if skip_non_sq_part_based_on_none >= 1 && !part_none.is_null() {
        if (*part_none).skippable != 0
            && must_find_valid_partition == 0
            && bsize as i32 >= BLOCK_16X16 as i32
        {
            return 1;
        }
    }
    return 0;
}
unsafe extern "C-unwind" fn allow_ab_partition_search(
    part_search_state: *mut PartitionSearchState,
    part_sf: *mut PARTITION_SPEED_FEATURES,
    curr_best_part: PARTITION_TYPE,
    must_find_valid_partition: i32,
    prune_ext_part_state: i32,
    best_rdcost: i64,
) -> i32 {
    let blk_params: PartitionBlkParams = (*part_search_state).part_blk_params;
    let bsize: BLOCK_SIZE = blk_params.bsize;
    if best_rdcost == i64::MAX as i64 {
        return 1;
    }
    let mut ab_bsize_thresh: BLOCK_SIZE = (*part_sf).ext_partition_eval_thresh;
    if (*part_sf).ext_part_eval_based_on_cur_best != 0
        && must_find_valid_partition == 0
        && !(curr_best_part as i32 == PARTITION_HORZ as i32
            || curr_best_part as i32 == PARTITION_VERT as i32)
    {
        ab_bsize_thresh = BLOCK_128X128;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(ab_bsize_thresh as i32 >= BLOCK_8X8 as i32) {
        crate::platform::ferrisma_assert_fail(
            b"ab_bsize_thresh >= BLOCK_8X8\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            4022 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"allow_ab_partition_search\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let ab_partition_allowed: i32 = ((*part_search_state).do_rectangular_split != 0
        && bsize as i32 > ab_bsize_thresh as i32
        && av1_blk_has_rows_and_cols(&blk_params) as i32 != 0
        && prune_ext_part_state == 0) as i32;
    return ab_partition_allowed;
}
unsafe extern "C-unwind" fn prune_4_partition_using_split_info(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    part_search_state: *mut PartitionSearchState,
    part4_search_allowed: *mut i32,
) {
    let cur_part: [PART4_TYPES; 2] = [HORZ4 as i32 as PART4_TYPES, VERT4 as i32 as PART4_TYPES];
    let mut num_child_rect_win: [i32; 2] = [0, 0];
    let num_win_thresh: i32 = if (3 * (255 - (*x).qindex) / 255 + 1) < 3 {
        3 * (255 - (*x).qindex) / 255 + 1
    } else {
        3
    };
    let mut i: RECT_PART_TYPE = HORZ as i32 as RECT_PART_TYPE;
    while (i as i32) < NUM_RECT_PARTS as i32 {
        if (*cpi).sf.part_sf.prune_ext_part_using_split_info != 0
            && *part4_search_allowed.offset(cur_part[i as usize] as isize) != 0
        {
            let mut idx: i32 = 0;
            while idx < SUB_PARTITIONS_SPLIT {
                num_child_rect_win[i as usize] += if (*part_search_state).split_part_rect_win
                    [idx as usize]
                    .rect_part_win[i as usize]
                    != 0
                {
                    1
                } else {
                    0
                };
                idx += 1;
            }
            if num_child_rect_win[i as usize] < num_win_thresh {
                *part4_search_allowed.offset(cur_part[i as usize] as isize) = 0;
            }
        }
        i = i.wrapping_add(1);
    }
}
unsafe extern "C-unwind" fn prune_part4_using_sms(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    part_search_state: *const PartitionSearchState,
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    part4_search_allowed: *mut i32,
) {
    if *part4_search_allowed.offset(HORZ4 as i32 as isize) == 0
        || *part4_search_allowed.offset(VERT4 as i32 as isize) == 0
    {
        return;
    }
    let mut sms_h_part4_sse: [u32; 4] = [0; 4];
    let mut sms_v_part4_sse: [u32; 4] = [0; 4];
    let subsize_h4: BLOCK_SIZE =
        get_partition_subsize(bsize, PARTITION_HORZ_4 as i32 as PARTITION_TYPE) as BLOCK_SIZE;
    let subsize_v4: BLOCK_SIZE =
        get_partition_subsize(bsize, PARTITION_VERT_4 as i32 as PARTITION_TYPE) as BLOCK_SIZE;
    if cfg!(debug_assertions) as i32 != 0 && !(subsize_h4 as i32 != BLOCK_INVALID as i32) {
        crate::platform::ferrisma_assert_fail(
            b"subsize_h4 != BLOCK_INVALID\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            4072 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"prune_part4_using_sms\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsize_v4 as i32 != BLOCK_INVALID as i32) {
        crate::platform::ferrisma_assert_fail(
            b"subsize_v4 != BLOCK_INVALID\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            4073 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"prune_part4_using_sms\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let h_mi: i32 = mi_size_high[bsize as usize] as i32;
    let w_mi: i32 = mi_size_wide[bsize as usize] as i32;
    let ref_0: i32 = if (*cpi).rc.is_src_frame_alt_ref != 0 {
        ALTREF_FRAME as i32 as i32
    } else {
        LAST_FRAME as i32 as i32
    };
    if (*cpi).ref_frame_flags & av1_ref_frame_flag_list[ref_0 as usize] as i32 == 0 {
        return;
    }
    let mut part4_h_sse_sum: i64 = 0 as i64;
    let mut part4_v_sse_sum: i64 = 0 as i64;
    let mut r_idx: i32 = 0;
    while r_idx < SUB_PARTITIONS_PART4 {
        let mut part_var: u32 = 0;
        let sub_mi_row: i32 = mi_row + r_idx * h_mi / 4;
        let sub_mi_col: i32 = mi_col;
        av1_simple_motion_search_sse_var(
            cpi as *mut AV1_COMP,
            x,
            sub_mi_row,
            sub_mi_col,
            subsize_h4,
            ref_0,
            (*sms_tree).start_mvs[ref_0 as usize],
            1,
            1,
            &raw mut *sms_h_part4_sse.as_mut_ptr().offset(r_idx as isize),
            &raw mut part_var,
        );
        part4_h_sse_sum += sms_h_part4_sse[r_idx as usize] as i64;
        r_idx += 1;
    }
    let mut r_idx_0: i32 = 0;
    while r_idx_0 < SUB_PARTITIONS_PART4 {
        let mut part_var_0: u32 = 0;
        let sub_mi_row_0: i32 = mi_row;
        let sub_mi_col_0: i32 = mi_col + r_idx_0 * w_mi / 4;
        av1_simple_motion_search_sse_var(
            cpi as *mut AV1_COMP,
            x,
            sub_mi_row_0,
            sub_mi_col_0,
            subsize_v4,
            ref_0,
            (*sms_tree).start_mvs[ref_0 as usize],
            1,
            1,
            &raw mut *sms_v_part4_sse.as_mut_ptr().offset(r_idx_0 as isize),
            &raw mut part_var_0,
        );
        part4_v_sse_sum += sms_v_part4_sse[r_idx_0 as usize] as i64;
        r_idx_0 += 1;
    }
    let part4_h_rd: i64 = (*((*part_search_state).partition_cost)
        .offset(PARTITION_HORZ_4 as i32 as isize) as i64
        * (*x).rdmult as i64
        + (1 << 9 >> 1) as i64
        >> 9)
        + part4_h_sse_sum * (1 << RDDIV_BITS) as i64;
    let part4_v_rd: i64 = (*((*part_search_state).partition_cost)
        .offset(PARTITION_VERT_4 as i32 as isize) as i64
        * (*x).rdmult as i64
        + (1 << 9 >> 1) as i64
        >> 9)
        + part4_v_sse_sum * (1 << RDDIV_BITS) as i64;
    if part4_h_rd > part4_v_rd {
        *part4_search_allowed.offset(HORZ4 as i32 as isize) = 0;
    }
    if part4_v_rd > part4_h_rd {
        *part4_search_allowed.offset(VERT4 as i32 as isize) = 0;
    }
}
unsafe extern "C-unwind" fn prune_4_way_partition_search(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    pc_tree: *mut PC_TREE,
    part_search_state: *mut PartitionSearchState,
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    best_rdc: *mut RD_STATS,
    pb_source_variance: i32,
    prune_ext_part_state: i32,
    mi_row: i32,
    mi_col: i32,
    part4_search_allowed: *mut i32,
) {
    let blk_params: PartitionBlkParams = (*part_search_state).part_blk_params;
    let bsize: BLOCK_SIZE = blk_params.bsize;
    let part_cfg: *const PartitionCfg = &raw mut (*cpi).oxcf.part_cfg;
    if (*best_rdc).rdcost == i64::MAX as i64
        && (*part_cfg).enable_1to4_partitions as i32 != 0
        && bsize as i32 != BLOCK_128X128 as i32
    {
        return;
    }
    let mut part4_bsize_thresh: BLOCK_SIZE = (*cpi).sf.part_sf.ext_partition_eval_thresh;
    if (*cpi).sf.part_sf.ext_part_eval_based_on_cur_best != 0
        && (*x).must_find_valid_partition == 0
        && (*pc_tree).partitioning as i32 == PARTITION_NONE as i32
    {
        part4_bsize_thresh = BLOCK_128X128;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(part4_bsize_thresh as i32 >= BLOCK_8X8 as i32) {
        crate::platform::ferrisma_assert_fail(
            b"part4_bsize_thresh >= BLOCK_8X8\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            4155 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"prune_4_way_partition_search\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut partition4_allowed: bool = (*part_search_state).do_rectangular_split != 0
        && bsize as i32 > part4_bsize_thresh as i32
        && av1_blk_has_rows_and_cols(&blk_params) as i32 != 0
        && prune_ext_part_state == 0;
    if blk_params.width < blk_params.min_partition_size_1d << (*cpi).sf.part_sf.prune_part4_search {
        *part4_search_allowed.offset(HORZ4 as i32 as isize) = 0;
        *part4_search_allowed.offset(VERT4 as i32 as isize) = 0;
        return;
    }
    let cur_part: [PARTITION_TYPE; 2] = [
        PARTITION_HORZ_4 as i32 as PARTITION_TYPE,
        PARTITION_VERT_4 as i32 as PARTITION_TYPE,
    ];
    partition4_allowed = (partition4_allowed as i32
        & ((*part_cfg).enable_1to4_partitions as i32 != 0 && bsize as i32 != BLOCK_128X128 as i32)
            as i32)
        != 0;
    let mut i: PART4_TYPES = HORZ4 as i32 as PART4_TYPES;
    while (i as i32) < NUM_PART4_TYPES as i32 {
        *part4_search_allowed.offset(i as isize) = (partition4_allowed as i32 != 0
            && (*part_search_state).partition_rect_allowed[i as usize] != 0
            && get_plane_block_size(
                get_partition_subsize(bsize, cur_part[i as usize]),
                (*part_search_state).ss_x,
                (*part_search_state).ss_y,
            ) as i32
                != BLOCK_INVALID as i32) as i32;
        i = i.wrapping_add(1);
    }
    if (*cpi).sf.part_sf.prune_ext_partition_types_search_level == 2 {
        *part4_search_allowed.offset(HORZ4 as i32 as isize) &=
            ((*pc_tree).partitioning as i32 == PARTITION_HORZ as i32
                || (*pc_tree).partitioning as i32 == PARTITION_HORZ_A as i32
                || (*pc_tree).partitioning as i32 == PARTITION_HORZ_B as i32
                || (*pc_tree).partitioning as i32 == PARTITION_SPLIT as i32
                || (*pc_tree).partitioning as i32 == PARTITION_NONE as i32) as i32;
        *part4_search_allowed.offset(VERT4 as i32 as isize) &=
            ((*pc_tree).partitioning as i32 == PARTITION_VERT as i32
                || (*pc_tree).partitioning as i32 == PARTITION_VERT_A as i32
                || (*pc_tree).partitioning as i32 == PARTITION_VERT_B as i32
                || (*pc_tree).partitioning as i32 == PARTITION_SPLIT as i32
                || (*pc_tree).partitioning as i32 == PARTITION_NONE as i32) as i32;
    }
    if (*cpi).sf.part_sf.ml_prune_partition != 0
        && partition4_allowed as i32 != 0
        && (*part_search_state).partition_rect_allowed[HORZ as i32 as usize] != 0
        && (*part_search_state).partition_rect_allowed[VERT as i32 as usize] != 0
    {
        av1_ml_prune_4_partition(
            cpi,
            x,
            (*pc_tree).partitioning as i32,
            (*best_rdc).rdcost,
            part_search_state,
            part4_search_allowed as *mut i32,
            pb_source_variance as u32,
        );
    }
    prune_4_partition_using_split_info(cpi, x, part_search_state, part4_search_allowed);
    if (*cpi).sf.part_sf.prune_h_or_v_4part_using_sms_info as i32 != 0
        && partition4_allowed as i32 != 0
        && (*best_rdc).rdcost != i64::MAX as i64
        && av1_is_whole_blk_in_frame(
            &raw mut (*part_search_state).part_blk_params,
            &raw mut (*cpi).common.mi_params,
        ) as i32
            != 0
        && frame_is_intra_only(&raw mut (*cpi).common) == 0
    {
        prune_part4_using_sms(
            cpi,
            x,
            part_search_state,
            sms_tree,
            mi_row,
            mi_col,
            bsize,
            part4_search_allowed as *mut i32,
        );
    }
}
unsafe extern "C-unwind" fn set_none_partition_params(
    cpi: *const AV1_COMP,
    td: *mut ThreadData,
    x: *mut MACROBLOCK,
    pc_tree: *mut PC_TREE,
    part_search_state: *mut PartitionSearchState,
    best_remain_rdcost: *mut RD_STATS,
    best_rdc: *mut RD_STATS,
    pt_cost: *mut i32,
) {
    let blk_params: PartitionBlkParams = (*part_search_state).part_blk_params;
    let mut partition_rdcost: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    if ((*pc_tree).none).is_null() {
        (*pc_tree).none = av1_alloc_pmc(
            cpi as *const AV1_COMP,
            blk_params.bsize,
            &raw mut (*td).shared_coeff_buf,
        );
    }
    if ((*pc_tree).none).is_null() {
        aom_internal_error(
            (*x).e_mbd.error_info as *mut aom_internal_error_info,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate PICK_MODE_CONTEXT\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if (*part_search_state).partition_none_allowed != 0 {
        if blk_params.bsize_at_least_8x8 != 0 {
            *pt_cost = if *((*part_search_state).partition_cost)
                .offset(PARTITION_NONE as i32 as isize)
                < i32::MAX
            {
                *((*part_search_state).partition_cost).offset(PARTITION_NONE as i32 as isize)
            } else {
                0
            };
        }
        av1_init_rd_stats(&raw mut partition_rdcost);
        partition_rdcost.rate = *pt_cost;
        av1_rd_cost_update((*x).rdmult, &raw mut partition_rdcost);
        av1_rd_stats_subtraction(
            (*x).rdmult,
            best_rdc,
            &raw mut partition_rdcost,
            best_remain_rdcost,
        );
    }
}
unsafe extern "C-unwind" fn prune_partitions_after_none(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    ctx_none: *mut PICK_MODE_CONTEXT,
    part_search_state: *mut PartitionSearchState,
    best_rdc: *mut RD_STATS,
    pb_source_variance: *mut u32,
) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let blk_params: PartitionBlkParams = (*part_search_state).part_blk_params;
    let this_rdc: *mut RD_STATS = &raw mut (*part_search_state).this_rdc;
    let bsize: BLOCK_SIZE = blk_params.bsize;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            4269 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"prune_partitions_after_none\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if frame_is_intra_only(cm) == 0
        && ((*part_search_state).do_square_split != 0
            || (*part_search_state).do_rectangular_split != 0)
        && (*x).e_mbd.lossless[(**((*xd).mi).offset(0)).segment_id() as usize] == 0
        && (*ctx_none).skippable != 0
    {
        let use_ml_based_breakout: i32 =
            (bsize as i32 <= (*cpi).sf.part_sf.use_square_partition_only_threshold as i32
                && bsize as i32 > BLOCK_4X4 as i32
                && (*cpi).sf.part_sf.ml_predict_breakout_level >= 1) as i32;
        if use_ml_based_breakout != 0 {
            av1_ml_predict_breakout(
                cpi,
                x,
                this_rdc,
                *pb_source_variance,
                (*xd).bd,
                part_search_state,
            );
        }
        let dist_breakout_thr: i64 = (*cpi).sf.part_sf.partition_search_breakout_dist_thr
            >> 2 * (MAX_SB_SIZE_LOG2 - 2)
                - (mi_size_wide_log2[bsize as usize] as i32
                    + mi_size_high_log2[bsize as usize] as i32);
        let rate_breakout_thr: i32 = (*cpi).sf.part_sf.partition_search_breakout_rate_thr
            * num_pels_log2_lookup[bsize as usize] as i32;
        if (*best_rdc).dist < dist_breakout_thr && (*best_rdc).rate < rate_breakout_thr {
            (*part_search_state).do_square_split = 0;
            (*part_search_state).do_rectangular_split = 0;
        }
    }
    if (*cpi).sf.part_sf.simple_motion_search_early_term_none != 0
        && (*cm).show_frame != 0
        && frame_is_intra_only(cm) == 0
        && bsize as i32 >= BLOCK_16X16 as i32
        && av1_blk_has_rows_and_cols(&blk_params) as i32 != 0
        && (*this_rdc).rdcost < i64::MAX as i64
        && (*this_rdc).rdcost >= 0 as i64
        && (*this_rdc).rate < i32::MAX
        && (*this_rdc).rate >= 0
        && ((*part_search_state).do_square_split != 0
            || (*part_search_state).do_rectangular_split != 0)
    {
        av1_simple_motion_search_early_term_none(cpi, x, sms_tree, this_rdc, part_search_state);
    }
}
unsafe extern "C-unwind" fn prune_partitions_after_split(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    part_search_state: *mut PartitionSearchState,
    best_rdc: *mut RD_STATS,
    part_none_rd: i64,
    part_split_rd: i64,
) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let blk_params: PartitionBlkParams = (*part_search_state).part_blk_params;
    let mi_row: i32 = blk_params.mi_row;
    let mi_col: i32 = blk_params.mi_col;
    let bsize: BLOCK_SIZE = blk_params.bsize;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            4329 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"prune_partitions_after_split\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*cpi).sf.part_sf.ml_early_term_after_part_split_level != 0
        && frame_is_intra_only(cm) == 0
        && (*part_search_state).terminate_partition_search == 0
        && (*part_search_state).do_rectangular_split != 0
        && ((*part_search_state).partition_rect_allowed[HORZ as i32 as usize] != 0
            || (*part_search_state).partition_rect_allowed[VERT as i32 as usize] != 0)
    {
        av1_ml_early_term_after_split(
            cpi,
            x,
            sms_tree,
            (*best_rdc).rdcost,
            part_none_rd,
            part_split_rd,
            ((*part_search_state).split_rd).as_mut_ptr(),
            part_search_state,
        );
    }
    if (*cpi).sf.part_sf.ml_early_term_after_part_split_level == 0
        && (*cpi).sf.part_sf.ml_prune_partition != 0
        && frame_is_intra_only(cm) == 0
        && ((*part_search_state).partition_rect_allowed[HORZ as i32 as usize] != 0
            || (*part_search_state).partition_rect_allowed[VERT as i32 as usize] != 0)
        && !((*part_search_state).prune_rect_part[HORZ as i32 as usize] != 0
            || (*part_search_state).prune_rect_part[VERT as i32 as usize] != 0)
        && (*part_search_state).terminate_partition_search == 0
    {
        av1_setup_src_planes(
            x as *mut macroblock,
            (*cpi).source,
            mi_row,
            mi_col,
            av1_num_planes(cm),
            bsize,
        );
        av1_ml_prune_rect_partition(
            cpi,
            x,
            (*best_rdc).rdcost,
            (*part_search_state).none_rd,
            ((*part_search_state).split_rd).as_mut_ptr(),
            part_search_state,
        );
    }
}
#[inline]
unsafe extern "C-unwind" fn is_neighbor_blk_larger_than_cur_blk(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
) -> bool {
    let cur_blk_area: i32 =
        block_size_high[bsize as usize] as i32 * block_size_wide[bsize as usize] as i32;
    if (*xd).left_available {
        let left_bsize: BLOCK_SIZE = (*(*xd).left_mbmi).bsize;
        if block_size_high[left_bsize as usize] as i32 * block_size_wide[left_bsize as usize] as i32
            > cur_blk_area
        {
            return 1 != 0;
        }
    }
    if (*xd).up_available {
        let above_bsize: BLOCK_SIZE = (*(*xd).above_mbmi).bsize;
        if block_size_high[above_bsize as usize] as i32
            * block_size_wide[above_bsize as usize] as i32
            > cur_blk_area
        {
            return 1 != 0;
        }
    }
    return 0 != 0;
}
#[inline]
unsafe extern "C-unwind" fn prune_rect_part_using_none_pred_mode(
    xd: *const MACROBLOCKD,
    part_state: *mut PartitionSearchState,
    mode: PREDICTION_MODE,
    bsize: BLOCK_SIZE,
) {
    if mode as i32 == DC_PRED as i32 || mode as i32 == SMOOTH_PRED as i32 {
        if is_neighbor_blk_larger_than_cur_blk(xd, bsize) {
            (*part_state).prune_rect_part[HORZ as i32 as usize] = 1;
            (*part_state).prune_rect_part[VERT as i32 as usize] = 1;
        }
    } else if mode as i32 == D67_PRED as i32
        || mode as i32 == V_PRED as i32
        || mode as i32 == D113_PRED as i32
    {
        (*part_state).prune_rect_part[HORZ as i32 as usize] = 1;
    } else if mode as i32 == D157_PRED as i32
        || mode as i32 == H_PRED as i32
        || mode as i32 == D203_PRED as i32
    {
        (*part_state).prune_rect_part[VERT as i32 as usize] = 1;
    }
}
unsafe extern "C-unwind" fn none_partition_search(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    x: *mut MACROBLOCK,
    pc_tree: *mut PC_TREE,
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    x_ctx: *mut RD_SEARCH_MACROBLOCK_CONTEXT,
    part_search_state: *mut PartitionSearchState,
    best_rdc: *mut RD_STATS,
    pb_source_variance: *mut u32,
    none_rd: *mut i64,
    part_none_rd: *mut i64,
) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let blk_params: PartitionBlkParams = (*part_search_state).part_blk_params;
    let this_rdc: *mut RD_STATS = &raw mut (*part_search_state).this_rdc;
    let mi_row: i32 = blk_params.mi_row;
    let mi_col: i32 = blk_params.mi_col;
    let bsize: BLOCK_SIZE = blk_params.bsize;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            4422 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"none_partition_search\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*part_search_state).terminate_partition_search != 0
        || (*part_search_state).partition_none_allowed == 0
    {
        return;
    }
    let mut pt_cost: i32 = 0;
    let mut best_remain_rdcost: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_invalid_rd_stats(&raw mut best_remain_rdcost);
    set_none_partition_params(
        cpi,
        td,
        x,
        pc_tree,
        part_search_state,
        &raw mut best_remain_rdcost,
        best_rdc,
        &raw mut pt_cost,
    );
    pick_sb_modes(
        cpi,
        tile_data,
        x,
        mi_row,
        mi_col,
        this_rdc,
        PARTITION_NONE as i32 as PARTITION_TYPE,
        bsize,
        (*pc_tree).none,
        best_remain_rdcost,
    );
    av1_rd_cost_update((*x).rdmult, this_rdc);
    *pb_source_variance = (*x).source_variance;
    if !none_rd.is_null() {
        *none_rd = (*this_rdc).rdcost;
    }
    (*part_search_state).none_rd = (*this_rdc).rdcost;
    if (*this_rdc).rate != i32::MAX {
        if (*cpi).sf.inter_sf.prune_ref_frame_for_rect_partitions != 0 {
            let ref_type: i32 =
                av1_ref_frame_type(((*(*pc_tree).none).mic.ref_frame).as_mut_ptr()) as i32;
            av1_update_picked_ref_frames_mask(
                x,
                ref_type,
                bsize,
                (*(*cm).seq_params).mib_size,
                mi_row,
                mi_col,
            );
        }
        if blk_params.bsize_at_least_8x8 != 0 {
            (*this_rdc).rate += pt_cost;
            (*this_rdc).rdcost =
                ((*this_rdc).rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                    + (*this_rdc).dist * (1 << RDDIV_BITS) as i64;
        }
        *part_none_rd = (*this_rdc).rdcost;
        if (*this_rdc).rdcost < (*best_rdc).rdcost {
            *best_rdc = *this_rdc;
            (*part_search_state).found_best_partition = 1 != 0;
            if blk_params.bsize_at_least_8x8 != 0 {
                (*pc_tree).partitioning = PARTITION_NONE as i32 as PARTITION_TYPE;
            }
            prune_partitions_after_none(
                cpi,
                x,
                sms_tree,
                (*pc_tree).none,
                part_search_state,
                best_rdc,
                pb_source_variance,
            );
        }
        if (*cpi).sf.part_sf.prune_rect_part_using_none_pred_mode {
            prune_rect_part_using_none_pred_mode(
                &raw mut (*x).e_mbd,
                part_search_state,
                (*(*pc_tree).none).mic.mode,
                bsize,
            );
        }
    }
    av1_restore_context(x, x_ctx, mi_row, mi_col, bsize, av1_num_planes(cm));
}
#[inline]
unsafe extern "C-unwind" fn get_split_partition_penalty(
    bsize: BLOCK_SIZE,
    split_partition_penalty_level: i32,
) -> f64 {
    if split_partition_penalty_level == 0 {
        return 1.00f64;
    }
    static penalty_factors: [[f64; 5]; 2] = [
        [1.080f64, 1.040f64, 1.020f64, 1.010f64, 1.000f64],
        [1.100f64, 1.075f64, 1.050f64, 1.025f64, 1.000f64],
    ];
    let sqr_bsize_idx: i32 = get_sqr_bsize_idx(bsize) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(sqr_bsize_idx > 0 && sqr_bsize_idx < 6) {
        crate::platform::ferrisma_assert_fail(
            b"sqr_bsize_idx > 0 && sqr_bsize_idx < SQR_BLOCK_SIZES\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            4516 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"get_split_partition_penalty\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let this_penalty_factor: f64 =
        penalty_factors[(split_partition_penalty_level - 1) as usize][(sqr_bsize_idx - 1) as usize];
    return this_penalty_factor;
}
unsafe extern "C-unwind" fn split_partition_search(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    x: *mut MACROBLOCK,
    pc_tree: *mut PC_TREE,
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    x_ctx: *mut RD_SEARCH_MACROBLOCK_CONTEXT,
    part_search_state: *mut PartitionSearchState,
    best_rdc: *mut RD_STATS,
    multi_pass_mode: SB_MULTI_PASS_MODE,
    part_split_rd: *mut i64,
) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let blk_params: PartitionBlkParams = (*part_search_state).part_blk_params;
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    let mi_row: i32 = blk_params.mi_row;
    let mi_col: i32 = blk_params.mi_col;
    let bsize: BLOCK_SIZE = blk_params.bsize;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            4535 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"split_partition_search\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut sum_rdc: RD_STATS = (*part_search_state).sum_rdc;
    let subsize: BLOCK_SIZE =
        get_partition_subsize(bsize, PARTITION_SPLIT as i32 as PARTITION_TYPE) as BLOCK_SIZE;
    if (*part_search_state).terminate_partition_search != 0
        || (*part_search_state).do_square_split == 0
    {
        return;
    }
    let mut i: i32 = 0;
    while i < SUB_PARTITIONS_SPLIT {
        if ((*pc_tree).split[i as usize]).is_null() {
            (*pc_tree).split[i as usize] = av1_alloc_pc_tree_node(subsize) as *mut PC_TREE;
        }
        if ((*pc_tree).split[i as usize]).is_null() {
            aom_internal_error(
                (*x).e_mbd.error_info as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate PC_TREE\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        (*(*pc_tree).split[i as usize]).index = i;
        i += 1;
    }
    av1_init_rd_stats(&raw mut sum_rdc);
    sum_rdc.rate = *((*part_search_state).partition_cost).offset(PARTITION_SPLIT as i32 as isize);
    sum_rdc.rdcost = (sum_rdc.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + (0 * (1 << RDDIV_BITS)) as i64;
    let mut idx: i32 = 0;
    idx = 0;
    while idx < SUB_PARTITIONS_SPLIT && sum_rdc.rdcost < (*best_rdc).rdcost {
        let x_idx: i32 = (idx & 1) * blk_params.mi_step;
        let y_idx: i32 = (idx >> 1) * blk_params.mi_step;
        if !(mi_row + y_idx >= (*mi_params).mi_rows || mi_col + x_idx >= (*mi_params).mi_cols) {
            (*(*pc_tree).split[idx as usize]).index = idx;
            let p_split_rd: *mut i64 = &raw mut *((*part_search_state).split_rd)
                .as_mut_ptr()
                .offset(idx as isize) as *mut i64;
            let mut best_remain_rdcost: RD_STATS = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            av1_rd_stats_subtraction(
                (*x).rdmult,
                best_rdc,
                &raw mut sum_rdc,
                &raw mut best_remain_rdcost,
            );
            let mut curr_quad_tree_idx: i32 = 0;
            if frame_is_intra_only(cm) != 0 && bsize as i32 <= BLOCK_64X64 as i32 {
                curr_quad_tree_idx = (*(*part_search_state).intra_part_info).quad_tree_idx;
                (*(*part_search_state).intra_part_info).quad_tree_idx =
                    4 * curr_quad_tree_idx + idx + 1;
            }
            let sms_tree_split: *mut SIMPLE_MOTION_DATA_TREE = if sms_tree.is_null() {
                0 as *mut SIMPLE_MOTION_DATA_TREE
            } else {
                (*sms_tree).split[idx as usize]
            };
            if !av1_rd_pick_partition(
                cpi,
                td,
                tile_data,
                tp,
                mi_row + y_idx,
                mi_col + x_idx,
                subsize,
                &raw mut (*part_search_state).this_rdc,
                best_remain_rdcost,
                (*pc_tree).split[idx as usize],
                sms_tree_split,
                p_split_rd,
                multi_pass_mode,
                &raw mut *((*part_search_state).split_part_rect_win)
                    .as_mut_ptr()
                    .offset(idx as isize),
            ) {
                av1_invalid_rd_stats(&raw mut sum_rdc);
                break;
            } else {
                if frame_is_intra_only(cm) != 0 && bsize as i32 <= BLOCK_64X64 as i32 {
                    (*(*part_search_state).intra_part_info).quad_tree_idx = curr_quad_tree_idx;
                }
                sum_rdc.rate += (*part_search_state).this_rdc.rate;
                sum_rdc.dist += (*part_search_state).this_rdc.dist;
                av1_rd_cost_update((*x).rdmult, &raw mut sum_rdc);
                if idx <= 1
                    && (bsize as i32 <= BLOCK_8X8 as i32
                        || (*(*pc_tree).split[idx as usize]).partitioning as i32
                            == PARTITION_NONE as i32)
                {
                    let mbmi: *const MB_MODE_INFO =
                        &raw mut (*(**((*pc_tree).split).as_mut_ptr().offset(idx as isize)).none)
                            .mic;
                    let pmi: *const PALETTE_MODE_INFO = &(*mbmi).palette_mode_info;
                    if (*pmi).palette_size[0] as i32 == 0 && (*pmi).palette_size[1] as i32 == 0 {
                        if (*mbmi).uv_mode as i32 != UV_CFL_PRED as i32 {
                            (*part_search_state).is_split_ctx_is_ready[idx as usize] = 1;
                        }
                    }
                }
            }
        }
        idx += 1;
    }
    let reached_last_index: i32 = (idx == SUB_PARTITIONS_SPLIT) as i32;
    *part_split_rd = sum_rdc.rdcost;
    if reached_last_index != 0 && sum_rdc.rdcost < (*best_rdc).rdcost {
        sum_rdc.rdcost = (sum_rdc.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + sum_rdc.dist * (1 << RDDIV_BITS) as i64;
        let penalty_factor: f64 =
            get_split_partition_penalty(bsize, (*cpi).sf.part_sf.split_partition_penalty_level)
                as f64;
        let this_rdcost: i64 = (sum_rdc.rdcost as f64 * penalty_factor) as i64;
        if this_rdcost < (*best_rdc).rdcost {
            *best_rdc = sum_rdc;
            (*part_search_state).found_best_partition = 1 != 0;
            (*pc_tree).partitioning = PARTITION_SPLIT as i32 as PARTITION_TYPE;
        }
    } else if (*cpi).sf.part_sf.less_rectangular_check_level > 0 {
        if (*cpi).sf.part_sf.less_rectangular_check_level == 2 || idx <= 2 {
            let partition_none_valid: i32 = ((*part_search_state).none_rd > 0 as i64) as i32;
            let partition_none_better: i32 = ((*part_search_state).none_rd < sum_rdc.rdcost) as i32;
            (*part_search_state).do_rectangular_split &=
                !(partition_none_valid != 0 && partition_none_better != 0) as i32;
        }
    }
    if bsize as i32 <= (*x).sb_enc.max_partition_size as i32
        || bsize as i32 == (*(*cm).seq_params).sb_size as i32
    {
        av1_restore_context(x, x_ctx, mi_row, mi_col, bsize, av1_num_planes(cm));
    }
}
#[inline]
extern "C-unwind" fn should_do_dry_run_encode_for_current_block(
    sb_size: BLOCK_SIZE,
    max_partition_size: BLOCK_SIZE,
    curr_block_index: i32,
    bsize: BLOCK_SIZE,
) -> bool {
    if bsize as i32 > max_partition_size as i32 {
        return 0 != 0;
    }
    if curr_block_index != 3 {
        return 1 != 0;
    }
    let sub_sb_size: BLOCK_SIZE =
        get_partition_subsize(sb_size, PARTITION_SPLIT as i32 as PARTITION_TYPE) as BLOCK_SIZE;
    return bsize as i32 == max_partition_size as i32
        && sub_sb_size as i32 != max_partition_size as i32;
}
unsafe extern "C-unwind" fn log_sub_block_var(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bs: BLOCK_SIZE,
    var_min: *mut f64,
    var_max: *mut f64,
) {
    let xd: *const MACROBLOCKD = &raw mut (*x).e_mbd;
    let is_hbd: i32 = is_cur_buf_hbd(xd) as i32;
    let right_overflow: i32 = if (*xd).mb_to_right_edge < 0 {
        -(*xd).mb_to_right_edge >> 3
    } else {
        0
    };
    let bottom_overflow: i32 = if (*xd).mb_to_bottom_edge < 0 {
        -(*xd).mb_to_bottom_edge >> 3
    } else {
        0
    };
    let bw: i32 = MI_SIZE * mi_size_wide[bs as usize] as i32 - right_overflow;
    let bh: i32 = MI_SIZE * mi_size_high[bs as usize] as i32 - bottom_overflow;
    let mut min_var_4x4: f64 = i32::MAX as f64;
    let mut max_var_4x4: f64 = 0.0f64;
    let vf: aom_variance_fn_t = (*(*cpi).ppi).fn_ptr[BLOCK_4X4 as i32 as usize].vf;
    let mut i: i32 = 0;
    while i < bh {
        let mut j: i32 = 0;
        while j < bw {
            let mut var: i32 = 0;
            var = av1_calc_normalized_variance(
                vf,
                ((*x).plane[0].src.buf)
                    .offset((i * (*x).plane[0].src.stride) as isize)
                    .offset(j as isize),
                (*x).plane[0].src.stride,
                is_hbd,
            );
            min_var_4x4 = if min_var_4x4 < var as f64 {
                min_var_4x4
            } else {
                var as f64
            };
            max_var_4x4 = if max_var_4x4 > var as f64 {
                max_var_4x4
            } else {
                var as f64
            };
            j += MI_SIZE;
        }
        i += MI_SIZE;
    }
    *var_min = log1p(min_var_4x4 / 16.0f64);
    *var_max = log1p(max_var_4x4 / 16.0f64);
}
#[inline]
unsafe extern "C-unwind" fn set_sms_tree_partitioning(
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    partition: PARTITION_TYPE,
) {
    if sms_tree.is_null() {
        return;
    }
    (*sms_tree).partitioning = partition;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_rd_pick_partition")]
pub unsafe extern "C-unwind" fn av1_rd_pick_partition(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    rd_cost: *mut RD_STATS,
    mut best_rdc: RD_STATS,
    mut pc_tree: *mut PC_TREE,
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    none_rd: *mut i64,
    multi_pass_mode: SB_MULTI_PASS_MODE,
    rect_part_win_info: *mut RD_RECT_PART_WIN_INFO,
) -> bool {
    let mut pb_source_variance: u32 = 0;
    let mut part_none_rd: i64 = 0;
    let mut part_split_rd: i64 = 0;
    let mut prune_ext_part_state: i32 = 0;
    let mut ab_partition_allowed: i32 = 0;
    let mut part4_search_allowed: [i32; 2] = [0; 2];
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let tile_info: *mut TileInfo = &raw mut (*tile_data).tile_info;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mut x_ctx: RD_SEARCH_MACROBLOCK_CONTEXT = RD_SEARCH_MACROBLOCK_CONTEXT {
        a: [0; 96],
        l: [0; 96],
        sa: [0; 32],
        sl: [0; 32],
        p_ta: 0 as *mut TXFM_CONTEXT,
        p_tl: 0 as *mut TXFM_CONTEXT,
        ta: [0; 32],
        tl: [0; 32],
    };
    let tp_orig: *const TokenExtra = *tp;
    let mut part_search_state: PartitionSearchState = PartitionSearchState {
        intra_part_info: 0 as *mut PartitionSearchInfo,
        part_blk_params: PartitionBlkParams {
            mi_step: 0,
            mi_row: 0,
            mi_col: 0,
            mi_row_edge: 0,
            mi_col_edge: 0,
            width: 0,
            min_partition_size_1d: 0,
            bsize_at_least_8x8: 0,
            has_rows: 0,
            has_cols: 0,
            bsize: BLOCK_4X4,
            subsize: BLOCK_4X4,
            split_bsize2: BLOCK_4X4,
        },
        split_part_rect_win: [RD_RECT_PART_WIN_INFO {
            rect_part_win: [0; 2],
        }; 4],
        this_rdc: RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        },
        sum_rdc: RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        },
        tmp_partition_cost: [0; 4],
        partition_cost: 0 as *mut i32,
        none_rd: 0,
        split_rd: [0; 4],
        rect_part_rd: [[0; 2]; 2],
        is_split_ctx_is_ready: [0; 2],
        is_rect_ctx_is_ready: [0; 2],
        terminate_partition_search: 0,
        partition_none_allowed: 0,
        partition_rect_allowed: [0; 2],
        do_rectangular_split: 0,
        do_square_split: 0,
        prune_rect_part: [0; 2],
        ss_x: 0,
        ss_y: 0,
        pl_ctx_idx: 0,
        found_best_partition: false,
    };
    init_partition_search_state_params(x, cpi, &raw mut part_search_state, mi_row, mi_col, bsize);
    let mut blk_params: PartitionBlkParams = part_search_state.part_blk_params;
    set_sms_tree_partitioning(sms_tree, PARTITION_NONE as i32 as PARTITION_TYPE);
    if best_rdc.rdcost < 0 as i64 {
        av1_invalid_rd_stats(rd_cost);
        return part_search_state.found_best_partition;
    }
    if bsize as i32 == (*(*cm).seq_params).sb_size as i32 {
        (*x).must_find_valid_partition = 0;
    }
    if !none_rd.is_null() {
        *none_rd = 0 as i64;
    }
    if !av1_blk_has_rows_and_cols(&raw mut blk_params) {
        set_partition_cost_for_edge_blk(cm, &raw mut part_search_state);
    }
    if bsize as i32 > (*cpi).sf.part_sf.use_square_partition_only_threshold as i32 {
        part_search_state.partition_rect_allowed[HORZ as i32 as usize] &=
            (blk_params.has_rows == 0) as i32;
        part_search_state.partition_rect_allowed[VERT as i32 as usize] &=
            (blk_params.has_cols == 0) as i32;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(mi_size_wide[bsize as usize] as i32 == mi_size_high[bsize as usize] as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_size_wide[bsize] == mi_size_high[bsize]\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                as *const core::ffi::c_char,
            5716 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_rd_pick_partition\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    av1_set_offsets(cpi, tile_info, x, mi_row, mi_col, bsize);
    if (*cpi).oxcf.mode as i32 == ALLINTRA as i32 {
        if bsize as i32 == (*(*cm).seq_params).sb_size as i32 {
            let mut var_min: f64 = 0.;
            let mut var_max: f64 = 0.;
            log_sub_block_var(cpi, x, bsize, &raw mut var_min, &raw mut var_max);
            (*x).intra_sb_rdmult_modifier = 128;
            if var_min < 2.0f64 && var_max > 4.0f64 {
                if var_max - var_min > 8.0f64 {
                    (*x).intra_sb_rdmult_modifier -= 48;
                } else {
                    (*x).intra_sb_rdmult_modifier -= ((var_max - var_min) * 6 as f64) as i32;
                }
            }
        }
    }
    let orig_rdmult: i32 = (*x).rdmult;
    setup_block_rdmult(
        cpi,
        x,
        mi_row,
        mi_col,
        bsize,
        NO_AQ as i32 as AQ_MODE,
        0 as *mut MB_MODE_INFO,
    );
    av1_rd_cost_update((*x).rdmult, &raw mut best_rdc);
    if bsize as i32 == BLOCK_16X16 as i32 && (*cpi).vaq_refresh != 0 {
        (*x).mb_energy = av1_log_block_var(cpi, x, bsize);
    }
    (*xd).above_txfm_context = (*((*cm).above_contexts.txfm)
        .offset((*tile_info).tile_row as isize))
    .offset(mi_col as isize);
    (*xd).left_txfm_context = ((*xd).left_txfm_context_buffer)
        .as_mut_ptr()
        .offset((mi_row & MAX_MIB_MASK) as isize);
    av1_save_context(x, &raw mut x_ctx, mi_row, mi_col, bsize, num_planes);
    av1_prune_partitions_before_search(cpi, x, sms_tree, &raw mut part_search_state);
    av1_prune_partitions_by_max_min_bsize(&raw mut (*x).sb_enc, &raw mut part_search_state);
    loop {
        if (*x).must_find_valid_partition != 0 {
            reset_part_limitations(cpi, &raw mut part_search_state);
            av1_prune_partitions_by_max_min_bsize(&raw mut (*x).sb_enc, &raw mut part_search_state);
            if frame_is_intra_only(cm) != 0 && bsize as i32 == BLOCK_64X64 as i32 {
                (*part_search_state.intra_part_info).quad_tree_idx = 0;
                (*part_search_state.intra_part_info).cnn_output_valid = 0;
            }
        }
        pb_source_variance = u32::MAX;
        if (*cpi).oxcf.mode as i32 == ALLINTRA as i32 {
            let bsize_at_least_16x16: bool = bsize as i32 >= BLOCK_16X16 as i32;
            let prune_rect_part_using_4x4_var_deviation: bool =
                (*cpi).sf.part_sf.prune_rect_part_using_4x4_var_deviation as i32 != 0
                    && (*x).must_find_valid_partition == 0;
            if bsize_at_least_16x16 as i32 != 0
                || prune_rect_part_using_4x4_var_deviation as i32 != 0
            {
                let mut var_min_0: f64 = 0.;
                let mut var_max_0: f64 = 0.;
                log_sub_block_var(cpi, x, bsize, &raw mut var_min_0, &raw mut var_max_0);
                if bsize_at_least_16x16 as i32 != 0
                    && var_min_0 < 0.272f64
                    && var_max_0 - var_min_0 > 3.0f64
                {
                    part_search_state.partition_none_allowed = 0;
                    part_search_state.terminate_partition_search = 0;
                    part_search_state.do_square_split = 1;
                } else if prune_rect_part_using_4x4_var_deviation as i32 != 0
                    && var_max_0 - var_min_0 < 3.0f64
                {
                    part_search_state.do_rectangular_split = 0;
                }
            }
        }
        part_none_rd = i64::MAX as i64;
        none_partition_search(
            cpi,
            td,
            tile_data,
            x,
            pc_tree,
            sms_tree,
            &raw mut x_ctx,
            &raw mut part_search_state,
            &raw mut best_rdc,
            &raw mut pb_source_variance,
            none_rd,
            &raw mut part_none_rd,
        );
        part_split_rd = i64::MAX as i64;
        split_partition_search(
            cpi,
            td,
            tile_data,
            tp,
            x,
            pc_tree,
            sms_tree,
            &raw mut x_ctx,
            &raw mut part_search_state,
            &raw mut best_rdc,
            multi_pass_mode,
            &raw mut part_split_rd,
        );
        if (*cpi).sf.part_sf.early_term_after_none_split != 0
            && part_none_rd == i64::MAX as i64
            && part_split_rd == i64::MAX as i64
            && (*x).must_find_valid_partition == 0
            && bsize as i32 != (*(*cm).seq_params).sb_size as i32
        {
            part_search_state.terminate_partition_search = 1;
        }
        if (*cpi).sf.part_sf.skip_non_sq_part_based_on_none >= 2 && !((*pc_tree).none).is_null() {
            if (*x).qindex <= 200
                && is_inter_mode((*(*pc_tree).none).mic.mode) != 0
                && have_newmv_in_inter_mode((*(*pc_tree).none).mic.mode) == 0
                && (*(*pc_tree).none).skippable != 0
                && (*x).must_find_valid_partition == 0
                && bsize as i32 >= BLOCK_16X16 as i32
            {
                part_search_state.do_rectangular_split = 0;
            }
        }
        prune_partitions_after_split(
            cpi,
            x,
            sms_tree,
            &raw mut part_search_state,
            &raw mut best_rdc,
            part_none_rd,
            part_split_rd,
        );
        rectangular_partition_search(
            cpi,
            td,
            tile_data,
            tp,
            x,
            pc_tree,
            &raw mut x_ctx,
            &raw mut part_search_state,
            &raw mut best_rdc,
            rect_part_win_info,
            HORZ as i32 as RECT_PART_TYPE,
            VERT as i32 as RECT_PART_TYPE,
        );
        if pb_source_variance == u32::MAX {
            av1_setup_src_planes(
                x as *mut macroblock,
                (*cpi).source,
                mi_row,
                mi_col,
                num_planes,
                bsize,
            );
            pb_source_variance = av1_get_perpixel_variance_facade(
                cpi,
                xd,
                &raw mut (*((*x).plane).as_mut_ptr().offset(0)).src,
                bsize,
                AOM_PLANE_Y,
            );
        }
        if cfg!(debug_assertions) as i32 != 0
            && !((*cpi).oxcf.part_cfg.enable_rect_partitions
                || part_search_state.do_rectangular_split == 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES(!cpi->oxcf.part_cfg.enable_rect_partitions, !part_search_state.do_rectangular_split)\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                5900 as u32,
                (::core::mem::transmute::<
                    [u8; 22],
                    [core::ffi::c_char; 22],
                >(*b"av1_rd_pick_partition\0"))
                    .as_ptr(),
            );
        } else {
        };
        prune_ext_part_state = prune_ext_part_none_skippable(
            (*pc_tree).none,
            (*x).must_find_valid_partition,
            (*cpi).sf.part_sf.skip_non_sq_part_based_on_none,
            bsize,
        ) as i32;
        ab_partition_allowed = allow_ab_partition_search(
            &raw mut part_search_state,
            &raw mut (*cpi).sf.part_sf,
            (*pc_tree).partitioning,
            (*x).must_find_valid_partition,
            prune_ext_part_state,
            best_rdc.rdcost,
        ) as i32;
        ab_partitions_search(
            cpi,
            td,
            tile_data,
            tp,
            x,
            &raw mut x_ctx,
            pc_tree,
            &raw mut part_search_state,
            &raw mut best_rdc,
            rect_part_win_info,
            pb_source_variance as i32,
            ab_partition_allowed,
            HORZ_A as i32 as AB_PART_TYPE,
            VERT_B as i32 as AB_PART_TYPE,
        );
        part4_search_allowed = [1, 1];
        prune_4_way_partition_search(
            cpi,
            x,
            pc_tree,
            &raw mut part_search_state,
            sms_tree,
            &raw mut best_rdc,
            pb_source_variance as i32,
            prune_ext_part_state,
            mi_row,
            mi_col,
            part4_search_allowed.as_mut_ptr(),
        );
        if cfg!(debug_assertions) as i32 != 0
            && !((*cpi).oxcf.part_cfg.enable_rect_partitions
                || part4_search_allowed[HORZ4 as i32 as usize] == 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES(!cpi->oxcf.part_cfg.enable_rect_partitions, !part4_search_allowed[HORZ4])\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                5935 as u32,
                (::core::mem::transmute::<
                    [u8; 22],
                    [core::ffi::c_char; 22],
                >(*b"av1_rd_pick_partition\0"))
                    .as_ptr(),
            );
        } else {
        };
        if part_search_state.terminate_partition_search == 0
            && part4_search_allowed[HORZ4 as i32 as usize] != 0
        {
            let inc_step: [i32; 2] = [mi_size_high[blk_params.bsize as usize] as i32 / 4, 0];
            rd_pick_4partition(
                cpi,
                td,
                tile_data,
                tp,
                x,
                &raw mut x_ctx,
                pc_tree,
                ((*pc_tree).horizontal4).as_mut_ptr(),
                &raw mut part_search_state,
                &raw mut best_rdc,
                inc_step.as_ptr(),
                PARTITION_HORZ_4 as i32 as PARTITION_TYPE,
            );
        }
        if cfg!(debug_assertions) as i32 != 0
            && !((*cpi).oxcf.part_cfg.enable_rect_partitions
                || part4_search_allowed[VERT4 as i32 as usize] == 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES(!cpi->oxcf.part_cfg.enable_rect_partitions, !part4_search_allowed[VERT4])\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                5948 as u32,
                (::core::mem::transmute::<
                    [u8; 22],
                    [core::ffi::c_char; 22],
                >(*b"av1_rd_pick_partition\0"))
                    .as_ptr(),
            );
        } else {
        };
        if part_search_state.terminate_partition_search == 0
            && part4_search_allowed[VERT4 as i32 as usize] != 0
            && blk_params.has_cols != 0
        {
            let inc_step_0: [i32; 2] = [0, mi_size_wide[blk_params.bsize as usize] as i32 / 4];
            rd_pick_4partition(
                cpi,
                td,
                tile_data,
                tp,
                x,
                &raw mut x_ctx,
                pc_tree,
                ((*pc_tree).vertical4).as_mut_ptr(),
                &raw mut part_search_state,
                &raw mut best_rdc,
                inc_step_0.as_ptr(),
                PARTITION_VERT_4 as i32 as PARTITION_TYPE,
            );
        }
        if !(bsize as i32 == (*(*cm).seq_params).sb_size as i32
            && !part_search_state.found_best_partition)
        {
            break;
        }
        (*x).must_find_valid_partition = 1;
    }
    *rd_cost = best_rdc;
    set_sms_tree_partitioning(sms_tree, (*pc_tree).partitioning);
    let mut pc_tree_dealloc: i32 = 0;
    if part_search_state.found_best_partition {
        if bsize as i32 == (*(*cm).seq_params).sb_size as i32 {
            let emit_output: i32 = (multi_pass_mode as i32 != SB_DRY_PASS as i32) as i32;
            let run_type: RUN_TYPE = (if emit_output != 0 {
                OUTPUT_ENABLED as i32
            } else {
                DRY_RUN_NORMAL as i32
            }) as RUN_TYPE;
            set_cb_offsets(((*x).cb_offset).as_mut_ptr(), 0 as u16, 0 as u16);
            encode_sb(
                cpi,
                td,
                tile_data,
                tp,
                mi_row,
                mi_col,
                run_type,
                bsize,
                pc_tree,
                0 as *mut i32,
            );
            if cfg!(debug_assertions) as i32 != 0 && !(pc_tree == (*td).pc_root) {
                crate::platform::ferrisma_assert_fail(
                    b"pc_tree == td->pc_root\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    6023 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"av1_rd_pick_partition\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            av1_free_pc_tree_recursive(
                pc_tree,
                num_planes,
                0,
                0,
                (*cpi).sf.part_sf.partition_search_type,
            );
            pc_tree = 0 as *mut PC_TREE;
            (*td).pc_root = 0 as *mut PC_TREE;
            pc_tree_dealloc = 1;
        } else if should_do_dry_run_encode_for_current_block(
            (*(*cm).seq_params).sb_size,
            (*x).sb_enc.max_partition_size,
            (*pc_tree).index,
            bsize,
        ) {
            encode_sb(
                cpi,
                td,
                tile_data,
                tp,
                mi_row,
                mi_col,
                DRY_RUN_NORMAL as i32 as RUN_TYPE,
                bsize,
                pc_tree,
                0 as *mut i32,
            );
        }
    }
    if pc_tree_dealloc == 0 {
        av1_free_pc_tree_recursive(
            pc_tree,
            num_planes,
            1,
            1,
            (*cpi).sf.part_sf.partition_search_type,
        );
    }
    if bsize as i32 == (*(*cm).seq_params).sb_size as i32 {
        if cfg!(debug_assertions) as i32 != 0 && !(best_rdc.rate < 2147483647) {
            crate::platform::ferrisma_assert_fail(
                b"best_rdc.rate < INT_MAX\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                6049 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"av1_rd_pick_partition\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !(best_rdc.dist < 9223372036854775807 as i64) {
            crate::platform::ferrisma_assert_fail(
                b"best_rdc.dist < INT64_MAX\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                6050 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"av1_rd_pick_partition\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(tp_orig == *tp as *const TokenExtra) {
            crate::platform::ferrisma_assert_fail(
                b"tp_orig == *tp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/partition_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                6052 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"av1_rd_pick_partition\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    (*x).rdmult = orig_rdmult;
    return part_search_state.found_best_partition;
}
