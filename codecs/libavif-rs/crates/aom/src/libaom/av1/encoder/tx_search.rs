/*
 * Copyright (c) 2020, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with the LICENSE file, you can
 * obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/tx_search.c.
// Pure transform-search heuristics, RD accumulation, sorting networks, and
// energy/feature math live in `#[forbid(unsafe_code)] mod core` behind narrow,
// documented boundary shims.

use crate::aom_dsp::aom_convolve::{aom_convolve_copy_c, aom_highbd_convolve_copy_c};
use crate::aom_dsp::aom_dsp_rtcd::{
    aom_get_blk_sse_sum, aom_sum_squares_2d_i16, aom_sum_sse_2d_i16,
};
use crate::aom_dsp::avg::aom_satd_c;
use crate::av1::common::av1_common_int::txfm_partition_context;
#[cfg(target_arch = "x86_64")]
use crate::av1::common::av1_rtcd::av1_nn_fast_softmax_16;
use crate::av1::common::av1_rtcd::{
    av1_block_error, av1_get_horver_correlation_full, av1_highbd_block_error, av1_nn_predict,
};
use crate::av1::common::blockd::{
    av1_get_max_eob, av1_get_tx_type, get_plane_type, is_cur_buf_hbd,
};
use crate::av1::common::cfl::cfl_store_tx;
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, tx_size_high, tx_size_wide,
};
use crate::av1::common::idct::av1_inverse_transform_block;
use crate::av1::common::pred_common::{av1_get_skip_txfm_context, get_tx_size_context};
use crate::av1::common::reconintra::av1_predict_intra_block_facade;
use crate::av1::common::scan::get_scan;
use crate::av1::encoder::encodemb::{
    av1_foreach_transformed_block_in_plane, av1_optimize_b, av1_quant, av1_set_txb_context,
    av1_subtract_plane, av1_subtract_txb, av1_xform, av1_xform_dc_only, av1_xform_quant,
};
use crate::av1::encoder::encoder::get_frame_update_type;
use crate::av1::encoder::hash::av1_get_crc32c_value_c;
use crate::av1::encoder::hybrid_fwd_txfm::av1_fwd_txfm;
#[cfg(target_arch = "aarch64")]
use crate::av1::encoder::ml::av1_nn_fast_softmax_16_c;
use crate::av1::encoder::model_rd::{model_rd_sb_fn, pixel_dist_visible_only};
use crate::av1::encoder::rd::av1_get_entropy_contexts;
use crate::av1::encoder::txb_rdopt::{
    av1_cost_coeffs_txb, av1_cost_coeffs_txb_laplacian, optimize_b_below,
};
use crate::av1::encoder::types::*;
use crate::platform::Aligned32;
use crate::types::*;

pub const PROB_THRESH_OFFSET_TX_TYPE: i32 = 100;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct rdcost_block_args {
    pub cpi: *const AV1_COMP,
    pub x: *mut MACROBLOCK,
    pub t_above: [ENTROPY_CONTEXT; 32],
    pub t_left: [ENTROPY_CONTEXT; 32],
    pub rd_stats: RD_STATS,
    pub current_rd: i64,
    pub best_rd: i64,
    pub exit_early: i32,
    pub incomplete_exit: i32,
    pub ftxs_mode: FAST_TX_SEARCH_MODE,
    pub skip_trellis: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TxCandidateInfo {
    pub rd: i64,
    pub txb_entropy_ctx: i32,
    pub tx_type: TX_TYPE,
}

#[repr(transparent)]
struct SyncNnConfig(NN_CONFIG);

// SAFETY: Every `SyncNnConfig` in this module is an immutable static neural-network
// descriptor whose weight and bias pointers target immutable `'static` `f32` arrays,
// so concurrent shared reads across encoder tile threads are data-race free.
unsafe impl Sync for SyncNnConfig {}

#[forbid(unsafe_code)]
mod core {
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::av1::common::blockd::{
        av1_get_ext_tx_set_type, av1_get_txb_size_index, block_signals_txsize, fimode_to_intradir,
        get_plane_block_size, get_plane_type, is_rect_tx, mbmi_is_inter, mbmi_is_intrabc,
        tx_size_from_tx_mode,
    };
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, max_txsize_rect_lookup, mi_size_high, mi_size_wide,
        sub_tx_size_map, tx_size_2d, tx_size_high, tx_size_high_log2, tx_size_high_unit,
        tx_size_wide, tx_size_wide_log2, tx_size_wide_unit, txsize_sqr_up_map, txsize_to_bsize,
    };
    use crate::av1::common::entropy::get_txsize_entropy_ctx;
    use crate::av1::common::idct::av1_get_tx_scale;
    use crate::av1::common::quant_common::{av1_ac_quant_QTX, av1_dc_quant_QTX};
    use crate::av1::encoder::block::is_rect_tx_allowed_bsize;
    use crate::av1::encoder::encodemb::{dc_coeff_scale, is_trellis_used};
    use crate::av1::encoder::rdopt_utils::bsize_to_num_blk;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::platform::Aligned32;
    use crate::types::*;

    use super::{
        av1_intra_tx_prune_nn_thresh_8x8, av1_intra_tx_split_8x8_mean, av1_intra_tx_split_8x8_std,
        PROB_THRESH_OFFSET_TX_TYPE,
    };

    pub(super) const TX_TYPE_TABLE_2D: [i32; 16] = [
        DCT_DCT as i32,
        DCT_ADST as i32,
        DCT_FLIPADST as i32,
        V_DCT as i32,
        ADST_DCT as i32,
        ADST_ADST as i32,
        ADST_FLIPADST as i32,
        V_ADST as i32,
        FLIPADST_DCT as i32,
        FLIPADST_ADST as i32,
        FLIPADST_FLIPADST as i32,
        V_FLIPADST as i32,
        H_DCT as i32,
        H_ADST as i32,
        H_FLIPADST as i32,
        IDTX as i32,
    ];

    const PRUNE_2D_THRESH_4X4: [f32; 14] = [
        0.00549f32, 0.01306f32, 0.02039f32, 0.02747f32, 0.03406f32, 0.04065f32, 0.04724f32,
        0.05383f32, 0.06067f32, 0.06799f32, 0.07605f32, 0.08533f32, 0.09778f32, 0.11780f32,
    ];
    const PRUNE_2D_THRESH_8X8: [f32; 14] = [
        0.00037f32, 0.00183f32, 0.00525f32, 0.01038f32, 0.01697f32, 0.02502f32, 0.03381f32,
        0.04333f32, 0.05286f32, 0.06287f32, 0.07434f32, 0.08850f32, 0.10803f32, 0.14124f32,
    ];
    const PRUNE_2D_THRESH_16X16: [f32; 10] = [
        0.01404f32, 0.02000f32, 0.04211f32, 0.05164f32, 0.05798f32, 0.06335f32, 0.06897f32,
        0.07629f32, 0.08875f32, 0.11169f32,
    ];
    const PRUNE_2D_THRESH_4X8: [f32; 14] = [
        0.00183f32, 0.00745f32, 0.01428f32, 0.02185f32, 0.02966f32, 0.03723f32, 0.04456f32,
        0.05188f32, 0.05920f32, 0.06702f32, 0.07605f32, 0.08704f32, 0.10168f32, 0.12585f32,
    ];
    const PRUNE_2D_THRESH_8X4: [f32; 14] = [
        0.00085f32, 0.00476f32, 0.01135f32, 0.01892f32, 0.02698f32, 0.03528f32, 0.04358f32,
        0.05164f32, 0.05994f32, 0.06848f32, 0.07849f32, 0.09021f32, 0.10583f32, 0.13123f32,
    ];
    const PRUNE_2D_THRESH_8X16: [f32; 14] = [
        0.00037f32, 0.00232f32, 0.00671f32, 0.01257f32, 0.01965f32, 0.02722f32, 0.03552f32,
        0.04382f32, 0.05237f32, 0.06189f32, 0.07336f32, 0.08728f32, 0.10730f32, 0.14221f32,
    ];
    const PRUNE_2D_THRESH_16X8: [f32; 14] = [
        0.00061f32, 0.00330f32, 0.00818f32, 0.01453f32, 0.02185f32, 0.02966f32, 0.03772f32,
        0.04578f32, 0.05383f32, 0.06262f32, 0.07288f32, 0.08582f32, 0.10339f32, 0.13464f32,
    ];
    const PRUNE_2D_THRESH_4X16: [f32; 14] = [
        0.00232f32, 0.00671f32, 0.01257f32, 0.01941f32, 0.02673f32, 0.03430f32, 0.04211f32,
        0.04968f32, 0.05750f32, 0.06580f32, 0.07507f32, 0.08655f32, 0.10242f32, 0.12878f32,
    ];
    const PRUNE_2D_THRESH_16X4: [f32; 14] = [
        0.00110f32, 0.00525f32, 0.01208f32, 0.01990f32, 0.02795f32, 0.03601f32, 0.04358f32,
        0.05115f32, 0.05896f32, 0.06702f32, 0.07629f32, 0.08752f32, 0.10217f32, 0.12610f32,
    ];

    static PRUNE_2D_ADAPTIVE_THRESHOLDS: [Option<&'static [f32]>; 19] = [
        Some(&PRUNE_2D_THRESH_4X4),
        Some(&PRUNE_2D_THRESH_8X8),
        Some(&PRUNE_2D_THRESH_16X16),
        None,
        None,
        Some(&PRUNE_2D_THRESH_4X8),
        Some(&PRUNE_2D_THRESH_8X4),
        Some(&PRUNE_2D_THRESH_8X16),
        Some(&PRUNE_2D_THRESH_16X8),
        None,
        None,
        None,
        None,
        Some(&PRUNE_2D_THRESH_4X16),
        Some(&PRUNE_2D_THRESH_16X4),
        None,
        None,
        None,
        None,
    ];

    static AV1_DERIVED_INTRA_TX_USED_FLAG: [u16; 13] = [
        0x209, 0x403, 0x805, 0x20f, 0x9, 0x9, 0x9, 0x805, 0x403, 0x205, 0x403, 0x805, 0x209,
    ];
    static AV1_REDUCED_INTRA_TX_USED_FLAG: [u16; 13] = [
        0x80f, 0x40f, 0x80f, 0x20f, 0x80f, 0x40f, 0x80f, 0x80f, 0x40f, 0x80f, 0x40f, 0x80f, 0xc0e,
    ];
    static AV1_EXT_TX_USED_FLAG: [u16; 6] = [0x1, 0x201, 0x20f, 0xe0f, 0xfff, 0xffff];

    static SKIP_PRED_THRESHOLD: [[u32; 22]; 3] = [
        [
            64, 64, 64, 70, 60, 60, 68, 68, 68, 68, 68, 68, 68, 68, 68, 68, 64, 64, 70, 70, 68, 68,
        ],
        [
            88, 88, 88, 86, 87, 87, 68, 68, 68, 68, 68, 68, 68, 68, 68, 68, 88, 88, 86, 86, 68, 68,
        ],
        [
            90, 93, 93, 90, 93, 93, 74, 74, 74, 74, 74, 74, 74, 74, 74, 74, 90, 90, 90, 90, 74, 74,
        ],
    ];

    pub(super) static MAX_PREDICT_SF_TX_SIZE: [TX_SIZE; 22] = [
        TX_4X4 as i32 as TX_SIZE,
        TX_4X8 as i32 as TX_SIZE,
        TX_8X4 as i32 as TX_SIZE,
        TX_8X8 as i32 as TX_SIZE,
        TX_8X16 as i32 as TX_SIZE,
        TX_16X8 as i32 as TX_SIZE,
        TX_16X16 as i32 as TX_SIZE,
        TX_16X16 as i32 as TX_SIZE,
        TX_16X16 as i32 as TX_SIZE,
        TX_16X16 as i32 as TX_SIZE,
        TX_16X16 as i32 as TX_SIZE,
        TX_16X16 as i32 as TX_SIZE,
        TX_16X16 as i32 as TX_SIZE,
        TX_16X16 as i32 as TX_SIZE,
        TX_16X16 as i32 as TX_SIZE,
        TX_16X16 as i32 as TX_SIZE,
        TX_4X16 as i32 as TX_SIZE,
        TX_16X4 as i32 as TX_SIZE,
        TX_8X8 as i32 as TX_SIZE,
        TX_8X8 as i32 as TX_SIZE,
        TX_16X16 as i32 as TX_SIZE,
        TX_16X16 as i32 as TX_SIZE,
    ];

    static SQRT_TX_PIXELS_2D: [i32; 19] = [
        4, 8, 16, 32, 32, 6, 6, 12, 12, 23, 23, 32, 32, 8, 8, 16, 16, 23, 23,
    ];

    static NUM_INTER_TX_NO_SPLIT_CAND: [i32; 2] = [4, 3];
    static PRUNE_FACTORS: [i32; 5] = [200, 200, 120, 80, 40];
    static MUL_FACTORS: [i32; 5] = [80, 80, 70, 50, 30];

    #[inline(always)]
    pub(super) fn rdcost(rdmult: i32, rate: i32, dist: i64) -> i64 {
        ((rate as i64 * rdmult as i64 + (1 << 9 >> 1) as i64) >> 9)
            + dist * (1 << RDDIV_BITS) as i64
    }

    #[inline(always)]
    pub(super) fn rdcost_i64_rate(rdmult: i32, rate: i64, dist: i64) -> i64 {
        ((rate * rdmult as i64 + (1 << 9 >> 1) as i64) >> 9) + dist * (1 << RDDIV_BITS) as i64
    }

    pub(super) use crate::av1::encoder::rd::core_impl::{init_rd_stats, invalid_rd_stats};

    #[inline]
    pub(super) fn merge_rd_stats(dst: &mut RD_STATS, src: &RD_STATS) {
        if dst.rate == i32::MAX || src.rate == i32::MAX {
            *dst = invalid_rd_stats();
            return;
        }
        let sum_rate = dst.rate as i64 + src.rate as i64;
        dst.rate = sum_rate.min(i32::MAX as i64) as i32;
        if dst.zero_rate == 0 {
            dst.zero_rate = src.zero_rate;
        }
        dst.dist += src.dist;
        if dst.sse < i64::MAX && src.sse < i64::MAX {
            dst.sse += src.sse;
        }
        dst.skip_txfm &= src.skip_txfm;
    }

    #[inline]
    pub(super) fn merge_rd_stats_weighted(dst: &mut RD_STATS, src: &RD_STATS) {
        if dst.rate == i32::MAX || src.rate == i32::MAX {
            *dst = invalid_rd_stats();
            return;
        }
        let sum_rate = dst.rate as i64 + src.rate as i64;
        dst.rate = sum_rate.min(i32::MAX as i64) as i32;
        if dst.zero_rate == 0 {
            dst.zero_rate = src.zero_rate;
        }
        dst.dist += src.dist * 15 / 16;
        if dst.sse < i64::MAX && src.sse < i64::MAX {
            dst.sse += src.sse * 15 / 16;
        }
        dst.skip_txfm &= src.skip_txfm;
    }

    /// The lowest rate that alone, without any distortion, costs more than `rd`:
    /// `RDCOST(rdmult, rate, 0) > rd`. `i32::MAX` when no useful one exists.
    #[inline]
    pub(super) fn lowest_rate_above(rdmult: i32, rd: i64) -> i32 {
        if rdmult <= 0 || !(0..i64::MAX >> 10).contains(&rd) {
            return i32::MAX;
        }
        let cost = ((rd + 1) << 9) - (1 << 9 >> 1);
        let rate = (cost + i64::from(rdmult) - 1) / i64::from(rdmult);
        rate.min(i64::from(i32::MAX)) as i32
    }

    #[inline]
    pub(super) fn sort_rd(rds: &mut [i64], txk: &mut [i32]) {
        let len = rds.len().min(txk.len());
        let mut i: usize = 1;
        while i < len {
            let mut j: usize = 0;
            while j < i {
                if rds[j] > rds[i] {
                    rds[j..=i].rotate_right(1);
                    txk[j..=i].rotate_right(1);
                    break;
                }
                j += 1;
            }
            i += 1;
        }
    }

    #[inline(always)]
    fn cmp_swap_desc(k: &mut [f32], v: &mut [i32], a: usize, b: usize) {
        if !(k[a] >= k[b]) {
            k.swap(a, b);
            v.swap(a, b);
        }
    }

    #[inline]
    pub(super) fn sort_fi32_16(k: &mut [f32; 16], v: &mut [i32; 16]) {
        const PAIRS: [(usize, usize); 65] = [
            (0, 1),
            (2, 3),
            (4, 5),
            (6, 7),
            (8, 9),
            (10, 11),
            (12, 13),
            (14, 15),
            (0, 2),
            (1, 3),
            (4, 6),
            (5, 7),
            (8, 10),
            (9, 11),
            (12, 14),
            (13, 15),
            (1, 2),
            (5, 6),
            (0, 4),
            (3, 7),
            (9, 10),
            (13, 14),
            (8, 12),
            (11, 15),
            (1, 5),
            (2, 6),
            (9, 13),
            (10, 14),
            (0, 8),
            (7, 15),
            (1, 4),
            (3, 6),
            (9, 12),
            (11, 14),
            (2, 4),
            (3, 5),
            (10, 12),
            (11, 13),
            (1, 9),
            (6, 14),
            (3, 4),
            (11, 12),
            (1, 8),
            (2, 10),
            (5, 13),
            (7, 14),
            (3, 11),
            (2, 8),
            (4, 12),
            (7, 13),
            (3, 10),
            (5, 12),
            (3, 9),
            (6, 12),
            (3, 8),
            (7, 12),
            (5, 9),
            (6, 10),
            (4, 8),
            (7, 11),
            (5, 8),
            (7, 10),
            (6, 8),
            (7, 9),
            (7, 8),
        ];
        for &(a, b) in &PAIRS {
            cmp_swap_desc(k, v, a, b);
        }
    }

    #[inline]
    pub(super) fn sort_fi32_8(k: &mut [f32; 8], v: &mut [i32; 8]) {
        const PAIRS: [(usize, usize); 19] = [
            (0, 1),
            (2, 3),
            (4, 5),
            (6, 7),
            (0, 2),
            (1, 3),
            (4, 6),
            (5, 7),
            (1, 2),
            (5, 6),
            (0, 4),
            (3, 7),
            (1, 5),
            (2, 6),
            (1, 4),
            (3, 6),
            (2, 4),
            (3, 5),
            (3, 4),
        ];
        for &(a, b) in &PAIRS {
            cmp_swap_desc(k, v, a, b);
        }
    }

    #[inline(always)]
    pub(super) fn check_bit_mask(mask: u16, val: i32) -> bool {
        (mask as i32) & (1 << val) != 0
    }

    #[inline(always)]
    pub(super) fn set_bit_mask(mask: &mut u16, val: i32) {
        *mask = (*mask as i32 | (1 << val)) as u16;
    }

    #[inline(always)]
    pub(super) fn unset_bit_mask(mask: &mut u16, val: i32) {
        *mask = (*mask as i32 & !(1 << val)) as u16;
    }

    #[inline(always)]
    pub(super) fn hbd_round_shift_i64(val: i64, bd: i32) -> i64 {
        let shift = (bd - 8) * 2;
        (val + ((1 << shift) >> 1) as i64) >> shift
    }

    #[inline(always)]
    pub(super) fn hbd_round_shift_u32(val: u32, bd: i32) -> u32 {
        let shift = (bd - 8) * 2;
        val.wrapping_add(((1 << shift) >> 1) as u32) >> shift
    }

    #[inline(always)]
    pub(super) fn hbd_round_shift_u64(val: u64, bd: i32) -> u64 {
        let shift = (bd - 8) * 2;
        val.wrapping_add(((1 << shift) >> 1) as u64) >> shift
    }

    #[inline]
    pub(super) fn get_adaptive_thresholds(
        tx_size: TX_SIZE,
        tx_set_type: TxSetType,
        prune_2d_txfm_mode: TX_TYPE_PRUNE_MODE,
    ) -> f32 {
        const PRUNE_AGGR_TABLE: [[i32; 2]; 5] = [[4, 1], [6, 3], [9, 6], [9, 6], [12, 9]];
        let mode_idx = (prune_2d_txfm_mode as i32 - TX_TYPE_PRUNE_1 as i32) as usize;
        let pruning_aggressiveness: i32 = if tx_set_type as i32 == EXT_TX_SET_ALL16 as i32 {
            PRUNE_AGGR_TABLE[mode_idx][0]
        } else if tx_set_type as i32 == EXT_TX_SET_DTT9_IDTX_1DDCT as i32 {
            PRUNE_AGGR_TABLE[mode_idx][1]
        } else {
            0
        };
        let table = PRUNE_2D_ADAPTIVE_THRESHOLDS[tx_size as usize]
            .expect("adaptive threshold table exists for pruned tx_size");
        table[pruning_aggressiveness as usize]
    }

    #[inline]
    pub(super) fn find_mb_rd_info(
        num: i32,
        index_start: i32,
        ref_best_rd: i64,
        hash: u32,
        mut hash_at: impl FnMut(usize) -> u32,
    ) -> i32 {
        if ref_best_rd == i64::MAX {
            return -1;
        }
        for i in 0..num {
            let index = (index_start + i) % RD_RECORD_BUFFER_LEN;
            if hash_at(index as usize) == hash {
                return index;
            }
        }
        -1
    }

    #[inline]
    pub(super) fn alloc_mb_rd_record_slot(num: i32, index_start: i32) -> (usize, i32, i32) {
        if num < RD_RECORD_BUFFER_LEN {
            let index = (index_start + num) % RD_RECORD_BUFFER_LEN;
            (index as usize, num + 1, index_start)
        } else {
            let index = index_start;
            let next_start = (index_start + 1) % RD_RECORD_BUFFER_LEN;
            (index as usize, num, next_start)
        }
    }

    #[inline]
    pub(super) fn compute_block_mse_q8(sse: u64, visible_cols: i32, visible_rows: i32) -> u32 {
        256u64
            .wrapping_mul(sse)
            .wrapping_div((visible_cols * visible_rows) as u64) as u32
    }

    #[inline]
    pub(super) fn compute_pixel_diff_stats(
        sse: u64,
        sum: i32,
        visible_cols: i32,
        visible_rows: i32,
    ) -> (u32, i64, u64) {
        let norm_factor: f64 = 1.0f64 / (visible_cols * visible_rows) as f64;
        let sign_sum: i32 = if sum > 0 { 1 } else { -1 };
        let abs_mean = ((norm_factor * sum.wrapping_abs() as f64) as i64) << 7;
        let per_px_mean = sign_sum as i64 * abs_mean;
        let block_mse_q8 = (norm_factor * 256u64.wrapping_mul(sse) as f64) as u32;
        let block_var = sse.wrapping_sub((norm_factor * sum as f64 * sum as f64) as u64);
        (block_mse_q8, per_px_mean, block_var)
    }

    #[inline]
    pub(super) fn predict_skip_txfm_initial(
        dist: i64,
        bw: i32,
        bh: i32,
        dc_q: i16,
        skip_txfm_level: u32,
    ) -> Option<i32> {
        let mse = dist / bw as i64 / bh as i64;
        let normalized_dc_q = (dc_q as i32 >> 3) as i16;
        let mse_thresh = normalized_dc_q as i64 * normalized_dc_q as i64 / 8;
        let pred_err = if skip_txfm_level >= 2 { dist } else { mse };
        if pred_err > mse_thresh {
            Some(0)
        } else if skip_txfm_level >= 2 {
            Some(1)
        } else {
            None
        }
    }

    #[inline]
    pub(super) fn skip_txfm_thresholds(
        bd: i32,
        bsize: BLOCK_SIZE,
        dc_q: i16,
        ac_q: i16,
    ) -> (u32, u32) {
        let bd_idx = if bd == 8 {
            0
        } else if bd == 10 {
            1
        } else {
            2
        };
        let max_qcoef_thresh = SKIP_PRED_THRESHOLD[bd_idx][bsize as usize];
        (
            max_qcoef_thresh.wrapping_mul(dc_q as u32),
            max_qcoef_thresh.wrapping_mul(ac_q as u32),
        )
    }

    #[inline]
    pub(super) fn check_skip_txfm_coefs(
        coefs: &[tran_low_t],
        dc_thresh: u32,
        ac_thresh: u32,
    ) -> bool {
        if let Some((&dc, ac_slice)) = coefs.split_first() {
            if ((dc.wrapping_abs() as u32) << 7) >= dc_thresh {
                return false;
            }
            for &ac in ac_slice {
                if ((ac.wrapping_abs() as u32) << 7) >= ac_thresh {
                    return false;
                }
            }
        }
        true
    }

    #[inline]
    pub(super) fn apply_skip_txfm_rd_stats(
        rd_stats: &mut RD_STATS,
        bsize: BLOCK_SIZE,
        tx_size: TX_SIZE,
        is_hbd: bool,
        bd: i32,
        mut dist: i64,
        zero_blk_rate: i32,
    ) {
        rd_stats.skip_txfm = 1;
        if is_hbd {
            dist = hbd_round_shift_i64(dist, bd);
        }
        rd_stats.sse = dist << 4;
        rd_stats.dist = rd_stats.sse;
        let num_tx_w =
            block_size_wide[bsize as usize] as i32 >> tx_size_wide_log2[tx_size as usize];
        let num_tx_h =
            block_size_high[bsize as usize] as i32 >> tx_size_high_log2[tx_size as usize];
        rd_stats.rate = zero_blk_rate * num_tx_w * num_tx_h;
    }

    #[inline]
    pub(super) fn push_inter_block_tx_no_split_rd(
        top_rd: &mut [[i64; 4]; 4],
        skip_mode: bool,
        is_intrabc: bool,
        tmp_rd: i64,
        blk_idx: i32,
        prune_lvl: i32,
    ) {
        c_assert!(
            blk_idx < 1 << ((7 - 6) * 2),
            c"blk_idx < MAX_TX_BLOCKS_IN_MAX_SB",
            c"upstream/aom/av1/encoder/tx_search.c",
            321,
            c"push_inter_block_tx_no_split_rd"
        );
        if prune_lvl == 0 || blk_idx == -1 || tmp_rd == i64::MAX || skip_mode || is_intrabc {
            return;
        }
        c_assert!(
            prune_lvl <= 2,
            c"prune_inter_tx_split_rd_eval_lvl <= 2",
            c"upstream/aom/av1/encoder/tx_search.c",
            329,
            c"push_inter_block_tx_no_split_rd"
        );
        let num_top_cand = NUM_INTER_TX_NO_SPLIT_CAND[(prune_lvl - 1) as usize] as usize;
        c_assert!(
            num_top_cand <= 4,
            c"num_top_cand <= TOP_INTER_TX_NO_SPLIT_COUNT",
            c"upstream/aom/av1/encoder/tx_search.c",
            332,
            c"push_inter_block_tx_no_split_rd"
        );
        let row = &mut top_rd[blk_idx as usize][..num_top_cand];
        for i in 0..num_top_cand {
            if tmp_rd < row[i] {
                row[i..].rotate_right(1);
                row[i] = tmp_rd;
                break;
            }
        }
    }

    #[inline]
    pub(super) fn prune_tx_split_eval_using_no_split_rd(
        top_rd: &[[i64; 4]; 4],
        skip_mode: bool,
        is_intrabc: bool,
        tmp_rd: i64,
        blk_idx: i32,
        prune_lvl: i32,
    ) -> bool {
        if prune_lvl == 0 || blk_idx == -1 || tmp_rd == i64::MAX || skip_mode || is_intrabc {
            return false;
        }
        c_assert!(
            prune_lvl <= 2,
            c"prune_inter_tx_split_rd_eval_lvl <= 2",
            c"upstream/aom/av1/encoder/tx_search.c",
            358,
            c"prune_tx_split_eval_using_no_split_rd"
        );
        let num_top_cand = NUM_INTER_TX_NO_SPLIT_CAND[(prune_lvl - 1) as usize] as usize;
        c_assert!(
            num_top_cand <= 4,
            c"num_top_cand <= TOP_INTER_TX_NO_SPLIT_COUNT",
            c"upstream/aom/av1/encoder/tx_search.c",
            361,
            c"prune_tx_split_eval_using_no_split_rd"
        );
        let worst = top_rd[blk_idx as usize][num_top_cand - 1];
        worst != i64::MAX && tmp_rd > worst
    }

    #[inline]
    pub(super) fn get_search_init_depth(
        mi_width: i32,
        mi_height: i32,
        is_inter: i32,
        tx_sf: &TX_SPEED_FEATURES,
        tx_size_search_method: i32,
    ) -> i32 {
        if tx_size_search_method == USE_LARGESTALL as i32 {
            return MAX_VARTX_DEPTH;
        }
        if tx_sf.tx_size_search_lgr_block != 0
            && (mi_width > mi_size_wide[BLOCK_64X64 as usize] as i32
                || mi_height > mi_size_high[BLOCK_64X64 as usize] as i32)
        {
            return MAX_VARTX_DEPTH;
        }
        if is_inter != 0 {
            if mi_height != mi_width {
                tx_sf.inter_tx_size_search_init_depth_rect
            } else {
                tx_sf.inter_tx_size_search_init_depth_sqr
            }
        } else if mi_height != mi_width {
            tx_sf.intra_tx_size_search_init_depth_rect
        } else {
            tx_sf.intra_tx_size_search_init_depth_sqr
        }
    }

    #[inline]
    pub(super) fn should_recon_intra(
        is_inter: i32,
        best_eob: u16,
        blk_row: i32,
        blk_col: i32,
        tx_size: TX_SIZE,
        plane_bsize: BLOCK_SIZE,
    ) -> bool {
        is_inter == 0
            && best_eob != 0
            && (blk_row + tx_size_high_unit[tx_size as usize]
                < mi_size_high[plane_bsize as usize] as i32
                || blk_col + tx_size_wide_unit[tx_size as usize]
                    < mi_size_wide[plane_bsize as usize] as i32)
    }

    #[inline(always)]
    pub(super) fn quant_mode_for_skip_trellis(skip_trellis: i32) -> i32 {
        if skip_trellis != 0 && USE_B_QUANT_NO_TRELLIS != 0 {
            AV1_XFORM_QUANT_B as i32
        } else {
            AV1_XFORM_QUANT_FP as i32
        }
    }

    #[inline]
    pub(super) fn scale_tx_domain_dist(dist: i64, sse: i64, tx_size: TX_SIZE) -> (i64, i64) {
        let shift = (MAX_TX_SCALE - av1_get_tx_scale(tx_size)) * 2;
        if shift < 0 {
            (dist << -shift, sse << -shift)
        } else {
            (dist >> shift, sse >> shift)
        }
    }

    #[inline]
    pub(super) fn mark_separ_skipped_1d(
        rds: &mut [i64; 4],
        idxs: &mut [i32; 4],
        skip: &mut [i32; 4],
    ) {
        sort_rd(rds, idxs);
        let threshold = rds[0] as f64 * 1.2f64;
        for idx in 1..4 {
            if (rds[idx] as f64) > threshold {
                skip[idxs[idx] as usize] = 1;
            }
        }
    }

    #[inline]
    pub(super) fn finalize_prune_txk_type_separ(
        rds_h: &[i64; 4],
        rds_v: &[i64; 4],
        idx_h: &[i32; 4],
        idx_v: &[i32; 4],
        skip_h: &[i32; 4],
        skip_v: &[i32; 4],
        allowed_tx_mask: i16,
        prune_factor: i32,
        mut num_sel: i32,
        txk_map: &mut [i32; 16],
    ) -> u16 {
        const SEL_PATTERN_V: [usize; 16] = [0, 0, 1, 1, 0, 2, 1, 2, 2, 0, 3, 1, 3, 2, 3, 3];
        const SEL_PATTERN_H: [usize; 16] = [0, 1, 0, 1, 2, 0, 2, 1, 2, 3, 0, 3, 1, 3, 2, 3];
        let mut rds = [0i64; 16];
        let mut num_cand: usize = 0;
        let mut last: usize = TX_TYPES as usize - 1;
        for i in 0..16 {
            let i_v = SEL_PATTERN_V[i];
            let i_h = SEL_PATTERN_H[i];
            let iv = idx_v[i_v] as usize;
            let ih = idx_h[i_h] as usize;
            let tx_type = TX_TYPE_TABLE_2D[iv * 4 + ih];
            if (allowed_tx_mask as i32 & (1 << tx_type)) == 0 || skip_h[ih] != 0 || skip_v[iv] != 0
            {
                txk_map[last] = tx_type;
                last = last.wrapping_sub(1);
            } else {
                txk_map[num_cand] = tx_type;
                let mut sum_rd = rds_v[i_v] + rds_h[i_h];
                if sum_rd == 0 {
                    sum_rd = 1;
                }
                rds[num_cand] = sum_rd;
                num_cand += 1;
            }
        }
        sort_rd(&mut rds[..num_cand], &mut txk_map[..num_cand]);
        let mut prune = !(1i32 << txk_map[0]) as u16;
        num_sel = num_sel.min(num_cand as i32);
        for i in 1..(num_sel.max(0) as usize) {
            let factor = 1800i64 * (rds[i] - rds[0]) / rds[0];
            if factor >= prune_factor as i64 {
                break;
            }
            prune = (prune as i32 & !(1 << txk_map[i])) as u16;
        }
        prune
    }

    #[inline]
    pub(super) fn finalize_prune_txk_type(
        rds: &mut [i64; 16],
        num_cand: usize,
        prune_factor: i32,
        txk_map: &mut [i32; 16],
    ) -> u16 {
        if num_cand == 0 {
            return 0xffff;
        }
        sort_rd(&mut rds[..num_cand], &mut txk_map[..num_cand]);
        let mut prune = !(1i32 << txk_map[0]) as u16;
        for idx in 1..num_cand {
            let factor = 1000i64 * (rds[idx] - rds[0]) / rds[0];
            if factor >= prune_factor as i64 {
                break;
            }
            prune = (prune as i32 & !(1 << txk_map[idx])) as u16;
        }
        prune
    }

    #[inline]
    pub(super) fn get_energy_distribution_finer(
        diff: &[i16],
        stride: usize,
        bw: usize,
        bh: usize,
        hordist: &mut [f32],
        verdist: &mut [f32],
    ) {
        let mut esq = [0u32; 256];
        let w_shift: usize = usize::from(bw > 8);
        let h_shift: usize = usize::from(bh > 8);
        let esq_w = bw >> w_shift;
        let esq_h = bh >> h_shift;
        let esq_sz = esq_w * esq_h;

        if w_shift != 0 {
            for i in 0..bh {
                let row_base = (i >> h_shift) * esq_w;
                let cur_esq_row = &mut esq[row_base..row_base + esq_w];
                let cur_diff_row = &diff[i * stride..i * stride + bw];
                for (dst, pair) in cur_esq_row.iter_mut().zip(cur_diff_row.chunks_exact(2)) {
                    let d0 = pair[0] as i32;
                    let d1 = pair[1] as i32;
                    let e = d0.wrapping_mul(d0).wrapping_add(d1.wrapping_mul(d1)) as u32;
                    *dst = dst.wrapping_add(e);
                }
            }
        } else {
            for i in 0..bh {
                let row_base = (i >> h_shift) * esq_w;
                let cur_esq_row = &mut esq[row_base..row_base + esq_w];
                let cur_diff_row = &diff[i * stride..i * stride + bw];
                for (dst, &d) in cur_esq_row.iter_mut().zip(cur_diff_row.iter()) {
                    let di = d as i32;
                    *dst = dst.wrapping_add(di.wrapping_mul(di) as u32);
                }
            }
        }

        let mut total: u64 = 0;
        for &e in &esq[..esq_sz] {
            total = total.wrapping_add(e as u64);
        }
        let hor = &mut hordist[..esq_w - 1];
        let ver = &mut verdist[..esq_h - 1];
        if total == 0 {
            hor.fill(1.0f32 / esq_w as f32);
            ver.fill(1.0f32 / esq_h as f32);
            return;
        }
        let e_recip = 1.0f32 / total as f32;
        hor.fill(0.0f32);
        ver.fill(0.0f32);
        for (i, ver_slot) in ver.iter_mut().enumerate() {
            let cur_esq_row = &esq[i * esq_w..i * esq_w + esq_w];
            for j in 0..(esq_w - 1) {
                let v = cur_esq_row[j] as f32;
                hor[j] += v;
                *ver_slot += v;
            }
            *ver_slot += cur_esq_row[esq_w - 1] as f32;
        }
        let last_esq_row = &esq[(esq_h - 1) * esq_w..(esq_h - 1) * esq_w + esq_w];
        for j in 0..(esq_w - 1) {
            hor[j] += last_esq_row[j] as f32;
        }
        for h in hor.iter_mut() {
            *h *= e_recip;
        }
        for v in ver.iter_mut() {
            *v *= e_recip;
        }
    }

    #[inline]
    pub(super) fn compute_2d_raw_scores(hscores: &[f32; 4], vscores: &[f32; 4]) -> [f32; 16] {
        let mut scores_2d_raw = [0.0f32; 16];
        for i in 0..4 {
            let vs = vscores[i];
            scores_2d_raw[i * 4] = vs * hscores[0];
            scores_2d_raw[i * 4 + 1] = vs * hscores[1];
            scores_2d_raw[i * 4 + 2] = vs * hscores[2];
            scores_2d_raw[i * 4 + 3] = vs * hscores[3];
        }
        scores_2d_raw
    }

    #[inline]
    pub(super) fn select_prune_2d_candidates(
        scores_2d_raw: &[f32; 16],
        tx_size: TX_SIZE,
        tx_set_type: TxSetType,
        prune_2d_txfm_mode: TX_TYPE_PRUNE_MODE,
        txk_map: &mut [i32; 16],
        allowed_tx_mask: &mut u16,
    ) {
        let score_thresh = get_adaptive_thresholds(tx_size, tx_set_type, prune_2d_txfm_mode);
        let mut max_score_i: usize = 0;
        let mut max_score: f32 = 0.0f32;
        let mut allow_bitmask: u16 = 0;
        let mut sum_score: f32 = 0.0f32;
        let mut allow_count: usize = 0;
        let mut tx_type_allowed = [TX_TYPE_INVALID as i32; 16];
        let mut scores_2d = [-1.0f32; 16];

        for tx_idx in 0..TX_TYPES as usize {
            let tx_type = TX_TYPE_TABLE_2D[tx_idx];
            if !check_bit_mask(*allowed_tx_mask, tx_type) {
                continue;
            }
            let s = scores_2d_raw[tx_idx];
            if s > max_score {
                max_score = s;
                max_score_i = tx_idx;
            }
            if s >= score_thresh {
                set_bit_mask(&mut allow_bitmask, tx_type);
                sum_score += s;
                scores_2d[allow_count] = s;
                tx_type_allowed[allow_count] = tx_type;
                allow_count += 1;
            }
        }

        if !check_bit_mask(allow_bitmask, TX_TYPE_TABLE_2D[max_score_i]) {
            set_bit_mask(&mut allow_bitmask, TX_TYPE_TABLE_2D[max_score_i]);
            *txk_map = TX_TYPE_TABLE_2D;
            *allowed_tx_mask = allow_bitmask;
            return;
        }

        if allow_count <= 8 {
            let k8: &mut [f32; 8] = (&mut scores_2d[..8]).try_into().unwrap();
            let v8: &mut [i32; 8] = (&mut tx_type_allowed[..8]).try_into().unwrap();
            sort_fi32_8(k8, v8);
        } else {
            sort_fi32_16(&mut scores_2d, &mut tx_type_allowed);
        }

        if prune_2d_txfm_mode as i32 >= TX_TYPE_PRUNE_4 as i32 {
            let mut temp_score: f32 = 0.0f32;
            let mut score_ratio: f32 = 0.0f32;
            let mut tx_idx: usize = 0;
            let mut tx_count: i32 = 0;
            let inv_sum_score: f32 = 100.0f32 / sum_score;
            while tx_idx < allow_count {
                if (score_ratio as f64) > 30.0f64 && tx_count >= 2 {
                    break;
                }
                c_assert!(
                    check_bit_mask(allow_bitmask, tx_type_allowed[tx_idx]),
                    c"check_bit_mask(allow_bitmask, tx_type_allowed[tx_idx])",
                    c"upstream/aom/av1/encoder/tx_search.c",
                    1664,
                    c"prune_tx_2D"
                );
                temp_score += scores_2d[tx_idx];
                score_ratio = temp_score * inv_sum_score;
                tx_count += 1;
                tx_idx += 1;
            }
            while tx_idx < allow_count {
                unset_bit_mask(&mut allow_bitmask, tx_type_allowed[tx_idx]);
                tx_idx += 1;
            }
        }

        *txk_map = tx_type_allowed;
        *allowed_tx_mask = allow_bitmask;
    }

    #[inline]
    pub(super) fn get_var(mean: f32, x2_sum: f64, num: i32) -> f32 {
        let e_x2 = (x2_sum / num as f64) as f32;
        e_x2 - mean * mean
    }

    #[inline]
    pub(super) fn get_dev(mean: f32, x2_sum: f64, num: i32) -> f32 {
        let diff = get_var(mean, x2_sum, num);
        if diff > 0.0f32 {
            diff.sqrt()
        } else {
            0.0f32
        }
    }

    #[inline]
    pub(super) fn subblock_dims(bw: i32, bh: i32) -> (i32, i32) {
        let subh = if bh >= bw { bh >> 1 } else { bh };
        let subw = if bw >= bh { bw >> 1 } else { bw };
        (subw, subh)
    }

    #[inline]
    pub(super) fn compute_mean_dev_features(
        subblocks: &[(i32, i64)],
        bw: i32,
        bh: i32,
        subw: i32,
        subh: i32,
        features: &mut [f32],
    ) -> usize {
        let num = bw * bh;
        let sub_num = subw * subh;
        let mut feature_idx: usize = 2;
        let mut total_x_sum: i32 = 0;
        let mut total_x2_sum: i64 = 0;
        let mut mean2_sum: f64 = 0.0;
        let mut dev_sum: f32 = 0.0;
        for &(x_sum, x2_sum) in subblocks {
            total_x_sum += x_sum;
            total_x2_sum += x2_sum;
            let mean = x_sum as f32 / sub_num as f32;
            let dev = get_dev(mean, x2_sum as f64, sub_num);
            features[feature_idx] = mean;
            feature_idx += 1;
            features[feature_idx] = dev;
            feature_idx += 1;
            mean2_sum += (mean * mean) as f64;
            dev_sum += dev;
        }
        let num_sub_blks = subblocks.len() as i32;
        let lvl0_mean = total_x_sum as f32 / num as f32;
        features[0] = lvl0_mean;
        features[1] = get_dev(lvl0_mean, total_x2_sum as f64, num);
        features[feature_idx] = get_dev(lvl0_mean, mean2_sum, num_sub_blks);
        feature_idx += 1;
        features[feature_idx] = dev_sum / num_sub_blks as f32;
        feature_idx += 1;
        feature_idx
    }

    #[inline]
    pub(super) fn compute_blk_var_dev(
        subblocks: &[(i32, i64)],
        bw: i32,
        bh: i32,
        subw: i32,
        subh: i32,
    ) -> (f32, f32) {
        let num = bw * bh;
        let sub_num = subw * subh;
        let mut total_x_sum: i32 = 0;
        let mut total_x2_sum: i64 = 0;
        let mut var_sum: f32 = 0.0;
        let mut mean_sum: f32 = 0.0;
        let mut var2_sum: f64 = 0.0;
        let mut mean2_sum: f64 = 0.0;
        for &(x_sum, x2_sum) in subblocks {
            total_x_sum += x_sum;
            total_x2_sum += x2_sum;
            let mean = x_sum as f32 / sub_num as f32;
            let var = get_var(mean, x2_sum as f64, sub_num);
            mean_sum += mean;
            mean2_sum += (mean * mean) as f64;
            var_sum += var;
            var2_sum += (var * var) as f64;
        }
        let lvl0_mean = total_x_sum as f32 / num as f32;
        let block_var = get_var(lvl0_mean, total_x2_sum as f64, num);
        mean_sum += lvl0_mean;
        mean2_sum += (lvl0_mean * lvl0_mean) as f64;
        var_sum += block_var;
        var2_sum += (block_var * block_var) as f64;
        let av_mean = mean_sum / 5.0f32;
        let blk_idx = subblocks.len() as i32;
        if blk_idx > 1 {
            let dev_of_mean = get_dev(av_mean, mean2_sum, blk_idx + 1);
            let mean_var = var_sum / (blk_idx + 1) as f32;
            let var_of_vars = get_var(mean_var, var2_sum, blk_idx + 1);
            (dev_of_mean, var_of_vars)
        } else {
            (0.0, 0.0)
        }
    }

    #[inline]
    pub(super) fn clamp_ml_tx_split_score(score: f32) -> i32 {
        let int_score = (score * 10000.0f32) as i32;
        clamp(int_score, -80000, 80000)
    }

    #[inline]
    pub(super) fn decide_tx_split_no_split(
        dev_of_means: f32,
        var_of_vars: f32,
        dc_q: i32,
        ac_q: i32,
        pruning_level: i32,
        try_no_split: &mut i32,
        try_split: &mut i32,
    ) {
        const NO_SPLIT_THRESH_SCALES: [i32; 4] = [0, 24, 8, 8];
        const SPLIT_THRESH_SCALES: [i32; 4] = [0, 24, 10, 8];
        let no_split_thresh_scale = NO_SPLIT_THRESH_SCALES[pruning_level as usize];
        let split_thresh_scale = SPLIT_THRESH_SCALES[pruning_level as usize];
        if dev_of_means <= dc_q as f32
            && (split_thresh_scale as f32) * var_of_vars <= (ac_q * ac_q) as f32
        {
            *try_split = 0;
        }
        if dev_of_means > (no_split_thresh_scale * dc_q) as f32
            && var_of_vars > (no_split_thresh_scale * ac_q * ac_q) as f32
        {
            *try_no_split = 0;
        }
    }

    #[inline]
    pub(super) fn finalize_intra_tx_split_features(
        features: &mut [f32; 14],
        mut feature_idx: usize,
        source_variance: u32,
        dc_q: i32,
    ) {
        features[feature_idx] = (source_variance as f32).ln_1p();
        feature_idx += 1;
        features[feature_idx] = ((dc_q * dc_q) as f32 / 256.0f32).ln_1p();
        feature_idx += 1;
        c_assert!(
            feature_idx == NUM_INTRA_TX_SPLIT_FEATURES as usize,
            c"feature_idx == NUM_INTRA_TX_SPLIT_FEATURES",
            c"upstream/aom/av1/encoder/tx_search.c",
            2874,
            c"ml_predict_intra_tx_depth_prune"
        );
        for i in 0..NUM_INTRA_TX_SPLIT_FEATURES as usize {
            features[i] =
                (features[i] - av1_intra_tx_split_8x8_mean[i]) / av1_intra_tx_split_8x8_std[i];
        }
    }

    #[inline]
    pub(super) fn classify_intra_tx_depth_prune(score: f32) -> Option<TX_PRUNE_TYPE> {
        if score <= av1_intra_tx_prune_nn_thresh_8x8[0] {
            Some(TX_PRUNE_SPLIT as TX_PRUNE_TYPE)
        } else if score > av1_intra_tx_prune_nn_thresh_8x8[1] {
            Some(TX_PRUNE_LARGEST as TX_PRUNE_TYPE)
        } else {
            None
        }
    }

    #[derive(Copy, Clone)]
    pub(super) struct TxMaskInputs {
        pub plane: i32,
        pub is_inter: i32,
        pub tx_size: TX_SIZE,
        pub tx_set_type: TxSetType,
        pub update_type: FRAME_UPDATE_TYPE,
        pub tx_type_probs: [i32; 16],
        pub ftxs_mode: FAST_TX_SEARCH_MODE,
        pub default_inter_tx_type_prob_thresh: i32,
        pub use_derived_intra_tx_type_set: i32,
        pub prune_2d_txfm_mode: i32,
        pub rd_model: TXFM_RD_MODEL,
        pub default_tx_type_if_forced: Option<TX_TYPE>,
        pub uv_tx_type: TX_TYPE,
        pub use_filter_intra: u8,
        pub filter_intra_mode: FILTER_INTRA_MODE,
        pub mode: PREDICTION_MODE,
        pub use_reduced_intra_txset: i32,
        pub is_lossless: bool,
        pub use_inter_dct_only: bool,
        pub use_intra_dct_only: bool,
        pub enable_flip_idtx: bool,
        pub prune_tx_type_using_stats: i32,
        pub prune_tx_type_est_rd: i32,
    }

    pub(super) enum TxMaskPlan {
        Ready {
            allowed_tx_mask: u16,
            txk_allowed: TX_TYPE,
        },
        PruneFull {
            allowed_tx_mask: u16,
            txk_allowed: TX_TYPE,
            pf: i32,
        },
        PruneSepar {
            allowed_tx_mask: u16,
            txk_allowed: TX_TYPE,
            pf: i32,
            num_sel: i32,
        },
        Prune2d {
            allowed_tx_mask: u16,
            txk_allowed: TX_TYPE,
        },
    }

    #[inline]
    pub(super) fn plan_tx_mask(inp: &TxMaskInputs) -> TxMaskPlan {
        let fast_tx_search = (inp.ftxs_mode as i32) & (FTXS_DCT_AND_1D_DCT_ONLY as i32);
        let mut txk_allowed: TX_TYPE = TX_TYPES as TX_TYPE;
        if let Some(default_tx) = inp.default_tx_type_if_forced {
            txk_allowed = default_tx;
        } else if inp.is_inter != 0 && inp.default_inter_tx_type_prob_thresh != i32::MAX {
            if inp.tx_type_probs[DCT_DCT as usize] > inp.default_inter_tx_type_prob_thresh {
                txk_allowed = DCT_DCT as TX_TYPE;
            } else {
                let mut force_tx_type: i32 = 0;
                let mut max_prob: i32 = 0;
                let tx_type_prob_threshold =
                    inp.default_inter_tx_type_prob_thresh + PROB_THRESH_OFFSET_TX_TYPE;
                for i in 1..TX_TYPES as usize {
                    if inp.tx_type_probs[i] > max_prob {
                        max_prob = inp.tx_type_probs[i];
                        force_tx_type = i as i32;
                    }
                }
                if max_prob > tx_type_prob_threshold {
                    txk_allowed = force_tx_type as TX_TYPE;
                } else if inp.rd_model as i32 == LOW_TXFM_RD as i32 && inp.plane == 0 {
                    txk_allowed = DCT_DCT as TX_TYPE;
                }
            }
        } else if inp.rd_model as i32 == LOW_TXFM_RD as i32 && inp.plane == 0 {
            txk_allowed = DCT_DCT as TX_TYPE;
        }

        if inp.plane != 0 {
            txk_allowed = inp.uv_tx_type;
        }

        let intra_dir: usize = if inp.use_filter_intra != 0 {
            fimode_to_intradir[inp.filter_intra_mode as usize] as usize
        } else {
            inp.mode as usize
        };

        let mut ext_tx_used_flag: u16 = if inp.use_reduced_intra_txset != 0
            && inp.tx_set_type as i32 == EXT_TX_SET_DTT4_IDTX_1DDCT as i32
        {
            AV1_REDUCED_INTRA_TX_USED_FLAG[intra_dir]
        } else {
            AV1_EXT_TX_USED_FLAG[inp.tx_set_type as usize]
        };
        if inp.use_reduced_intra_txset == 2 {
            ext_tx_used_flag &= AV1_DERIVED_INTRA_TX_USED_FLAG[intra_dir];
        }
        if inp.is_lossless
            || txsize_sqr_up_map[inp.tx_size as usize] as i32 > TX_32X32 as i32
            || ext_tx_used_flag == 0x1
            || (inp.is_inter != 0 && inp.use_inter_dct_only)
            || (inp.is_inter == 0 && inp.use_intra_dct_only)
        {
            txk_allowed = DCT_DCT as TX_TYPE;
        }
        if !inp.enable_flip_idtx {
            ext_tx_used_flag &= DCT_ADST_TX_MASK as u16;
        }

        if (txk_allowed as i32) < TX_TYPES as i32 {
            let allowed_tx_mask = ((1u16) << txk_allowed) & ext_tx_used_flag;
            return TxMaskPlan::Ready {
                allowed_tx_mask,
                txk_allowed,
            };
        }
        if fast_tx_search != 0 {
            return TxMaskPlan::Ready {
                allowed_tx_mask: 0xc01u16 & ext_tx_used_flag,
                txk_allowed,
            };
        }
        if inp.is_inter == 0 && inp.use_derived_intra_tx_type_set != 0 {
            return TxMaskPlan::Ready {
                allowed_tx_mask: AV1_DERIVED_INTRA_TX_USED_FLAG[intra_dir] & ext_tx_used_flag,
                txk_allowed,
            };
        }

        c_assert!(
            inp.plane == 0,
            c"plane == 0",
            c"upstream/aom/av1/encoder/tx_search.c",
            1866,
            c"get_tx_mask"
        );
        let mut allowed_tx_mask = ext_tx_used_flag;
        if inp.prune_tx_type_using_stats != 0 {
            const THRESH_ARR: [[i32; 7]; 2] =
                [[10, 15, 15, 10, 15, 15, 15], [10, 17, 17, 10, 17, 17, 17]];
            let thresh =
                THRESH_ARR[(inp.prune_tx_type_using_stats - 1) as usize][inp.update_type as usize];
            let mut prune: u16 = 0;
            let mut max_prob: i32 = -1;
            let mut max_idx: i32 = 0;
            for i in 0..TX_TYPES as i32 {
                let prob = inp.tx_type_probs[i as usize];
                if prob > max_prob && (allowed_tx_mask as i32 & (1 << i)) != 0 {
                    max_prob = prob;
                    max_idx = i;
                }
                if prob < thresh {
                    prune |= 1u16 << i;
                }
            }
            if ((prune as i32 >> max_idx) & 0x1) != 0 {
                prune &= !(1u16 << max_idx);
            }
            allowed_tx_mask &= !prune;
        }

        let num_allowed = allowed_tx_mask.count_ones() as i32;
        c_assert!(
            num_allowed > 0,
            c"num_allowed > 0",
            c"upstream/aom/av1/encoder/tx_search.c",
            1893,
            c"get_tx_mask"
        );
        if num_allowed > 2 && inp.prune_tx_type_est_rd != 0 {
            let pf = PRUNE_FACTORS[inp.prune_2d_txfm_mode as usize];
            let mf = MUL_FACTORS[inp.prune_2d_txfm_mode as usize];
            if num_allowed <= 7 {
                TxMaskPlan::PruneFull {
                    allowed_tx_mask,
                    txk_allowed,
                    pf,
                }
            } else {
                let num_sel = (num_allowed * mf + 50) / 100;
                TxMaskPlan::PruneSepar {
                    allowed_tx_mask,
                    txk_allowed,
                    pf,
                    num_sel,
                }
            }
        } else {
            c_assert!(
                num_allowed > 0,
                c"num_allowed > 0",
                c"upstream/aom/av1/encoder/tx_search.c",
                1914,
                c"get_tx_mask"
            );
            let allowed_tx_count = if inp.prune_2d_txfm_mode >= TX_TYPE_PRUNE_4 as i32 {
                1
            } else {
                5
            };
            if inp.prune_2d_txfm_mode >= TX_TYPE_PRUNE_1 as i32
                && inp.is_inter != 0
                && num_allowed > allowed_tx_count
            {
                TxMaskPlan::Prune2d {
                    allowed_tx_mask,
                    txk_allowed,
                }
            } else {
                TxMaskPlan::Ready {
                    allowed_tx_mask,
                    txk_allowed,
                }
            }
        }
    }

    #[inline]
    pub(super) fn finalize_tx_mask(
        mut allowed_tx_mask: u16,
        mut txk_allowed: TX_TYPE,
        plane: i32,
        uv_tx_type: TX_TYPE,
    ) -> (u16, TX_TYPE) {
        if allowed_tx_mask == 0 {
            txk_allowed = if plane != 0 {
                uv_tx_type
            } else {
                DCT_DCT as TX_TYPE
            };
            allowed_tx_mask = 1u16 << txk_allowed;
        }
        c_assert!(
            !((txk_allowed as i32) < TX_TYPES as i32)
                || allowed_tx_mask as i32 == (1 << txk_allowed as i32),
            c"IMPLIES(txk_allowed < TX_TYPES, allowed_tx_mask == 1 << txk_allowed)",
            c"upstream/aom/av1/encoder/tx_search.c",
            1932,
            c"get_tx_mask"
        );
        (allowed_tx_mask, txk_allowed)
    }

    #[inline]
    pub(super) fn should_skip_trellis_on_satd(
        satd_raw: i32,
        tx_size: TX_SIZE,
        bd: i32,
        qstep: i32,
        coeff_opt_satd_threshold: u32,
    ) -> bool {
        let shift = MAX_TX_SCALE - av1_get_tx_scale(tx_size);
        let mut satd = if shift < 0 {
            satd_raw << -shift
        } else {
            satd_raw >> shift
        };
        satd >>= bd - 8;
        (satd as u64)
            > (coeff_opt_satd_threshold as u64)
                .wrapping_mul(qstep as u64)
                .wrapping_mul(SQRT_TX_PIXELS_2D[tx_size as usize] as u64)
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) enum DcOnlyDecision {
        None,
        SkipBlock,
        DcOnly,
    }

    #[inline]
    pub(super) fn decide_dc_only_block(
        mut block_var: u64,
        per_px_mean: i64,
        qstep: i32,
        dc_qstep: i32,
        tx_size: TX_SIZE,
        is_hbd: bool,
        bd: i32,
        predict_dc_level: u32,
        plane: i32,
        is_inter: bool,
    ) -> DcOnlyDecision {
        let var_threshold = (1.8f64 * qstep as f64 * qstep as f64) as u64;
        if is_hbd {
            block_var = hbd_round_shift_u64(block_var, bd);
        }
        if block_var >= var_threshold {
            return DcOnlyDecision::None;
        }
        c_assert!(
            predict_dc_level != 0,
            c"predict_dc_level != 0",
            c"upstream/aom/av1/encoder/tx_search.c",
            2019,
            c"predict_dc_only_block"
        );
        if (per_px_mean.wrapping_abs() * dc_coeff_scale[tx_size as usize] as i64)
            < ((dc_qstep << 12) as i64)
        {
            DcOnlyDecision::SkipBlock
        } else if predict_dc_level > 1 && (plane == 0 || (plane > 0 && is_inter)) {
            DcOnlyDecision::DcOnly
        } else {
            DcOnlyDecision::None
        }
    }

    pub(super) struct SearchTxTypeConfig {
        pub block_sse: i64,
        pub skip_trellis: i32,
        pub use_transform_domain_distortion: bool,
        pub calc_pixel_domain_distortion_final: bool,
    }

    #[inline]
    pub(super) fn compute_search_tx_type_config(
        mut block_sse: i64,
        mut block_mse_q8: u32,
        is_hbd: bool,
        bd: i32,
        qstep: i32,
        tx_size: TX_SIZE,
        dc_only_blk: i32,
        initial_skip_trellis: i32,
        coeff_opt_threshold_0: u32,
        use_tx_domain_dist_cfg: u32,
        tx_domain_dist_threshold: u32,
        rd_model: TXFM_RD_MODEL,
        txk_allowed: TX_TYPE,
        allowed_tx_mask: u16,
    ) -> SearchTxTypeConfig {
        if is_hbd {
            block_sse = hbd_round_shift_i64(block_sse, bd);
            block_mse_q8 = hbd_round_shift_u32(block_mse_q8, bd);
        }
        block_sse *= 16;
        let perform_block_coeff_opt = (block_mse_q8 as u64)
            <= (coeff_opt_threshold_0 as u64)
                .wrapping_mul(qstep as u64)
                .wrapping_mul(qstep as u64);
        let skip_trellis = initial_skip_trellis | i32::from(!perform_block_coeff_opt);
        let mut use_transform_domain_distortion = use_tx_domain_dist_cfg > 0
            && block_mse_q8 >= tx_domain_dist_threshold
            && txsize_sqr_up_map[tx_size as usize] as i32 != TX_64X64 as i32
            && dc_only_blk == 0;
        let mut calc_pixel_domain_distortion_final = use_tx_domain_dist_cfg == 1
            && use_transform_domain_distortion
            && rd_model as i32 != LOW_TXFM_RD as i32;
        if calc_pixel_domain_distortion_final
            && ((txk_allowed as i32) < TX_TYPES as i32 || allowed_tx_mask == 0x1)
        {
            use_transform_domain_distortion = false;
            calc_pixel_domain_distortion_final = false;
        }
        SearchTxTypeConfig {
            block_sse,
            skip_trellis,
            use_transform_domain_distortion,
            calc_pixel_domain_distortion_final,
        }
    }

    #[inline]
    pub(super) fn should_early_break_tx_type(
        best_rd: i64,
        ref_best_rd: i64,
        adaptive_level: i32,
        skip_tx_search: i32,
        best_eob: u16,
    ) -> bool {
        if adaptive_level != 0 && (best_rd - (best_rd >> adaptive_level)) > ref_best_rd {
            return true;
        }
        skip_tx_search != 0 && best_eob == 0
    }

    #[inline]
    pub(super) fn finalize_tx_block_no_split(
        rd_stats: &mut RD_STATS,
        zero_blk_rate: i32,
        rdmult: i32,
        is_lossless: bool,
        tx_size: TX_SIZE,
        depth: i32,
        txfm_part_cost_0: i32,
    ) -> (bool, i64) {
        c_assert!(
            rd_stats.rate < i32::MAX,
            c"rd_stats->rate < INT_MAX",
            c"upstream/aom/av1/encoder/tx_search.c",
            2430,
            c"try_tx_block_no_split"
        );
        let pick_skip_txfm = !is_lossless
            && (rd_stats.skip_txfm == 1
                || rdcost(rdmult, rd_stats.rate, rd_stats.dist)
                    >= rdcost(rdmult, zero_blk_rate, rd_stats.sse));
        if pick_skip_txfm {
            rd_stats.rate = zero_blk_rate;
            rd_stats.dist = rd_stats.sse;
        }
        rd_stats.skip_txfm = u8::from(pick_skip_txfm);
        if tx_size as i32 > TX_4X4 as i32 && depth < MAX_VARTX_DEPTH {
            rd_stats.rate += txfm_part_cost_0;
        }
        let no_split_rd = rdcost(rdmult, rd_stats.rate, rd_stats.dist);
        (pick_skip_txfm, no_split_rd)
    }

    pub(super) struct SplitTxGeometry {
        pub sub_txs: TX_SIZE,
        pub txb_width: i32,
        pub txb_height: i32,
        pub sub_txb_width: i32,
        pub sub_txb_height: i32,
        pub sub_step: i32,
        pub nblks: i32,
    }

    #[inline]
    pub(super) fn split_tx_block_geometry(tx_size: TX_SIZE) -> SplitTxGeometry {
        let txb_width = tx_size_wide_unit[tx_size as usize];
        let txb_height = tx_size_high_unit[tx_size as usize];
        let sub_txs = sub_tx_size_map[tx_size as usize];
        let sub_txb_width = tx_size_wide_unit[sub_txs as usize];
        let sub_txb_height = tx_size_high_unit[sub_txs as usize];
        let sub_step = sub_txb_width * sub_txb_height;
        let nblks = (txb_height / sub_txb_height) * (txb_width / sub_txb_width);
        c_assert!(
            nblks > 0,
            c"nblks > 0",
            c"upstream/aom/av1/encoder/tx_search.c",
            2475,
            c"try_tx_block_split"
        );
        SplitTxGeometry {
            sub_txs,
            txb_width,
            txb_height,
            sub_txb_width,
            sub_txb_height,
            sub_step,
            nblks,
        }
    }

    #[inline]
    pub(super) fn initial_select_tx_try_flags(
        tx_size: TX_SIZE,
        depth: i32,
        enable_tx64: bool,
        enable_rect_tx: bool,
    ) -> (i32, i32) {
        let try_no_split = i32::from(
            (enable_tx64 || txsize_sqr_up_map[tx_size as usize] as i32 != TX_64X64 as i32)
                && (enable_rect_tx
                    || tx_size_wide[tx_size as usize] == tx_size_high[tx_size as usize]),
        );
        let try_split = i32::from(tx_size as i32 > TX_4X4 as i32 && depth < MAX_VARTX_DEPTH);
        (try_no_split, try_split)
    }

    #[inline]
    pub(super) fn evaluate_no_split_adaptive_pruning(
        no_split_rd: i64,
        ref_best_rd: i64,
        prev_level_rd: i64,
        search_level: i32,
    ) -> (bool, bool) {
        if search_level == 0 {
            return (false, false);
        }
        if (no_split_rd - (no_split_rd >> (1 + search_level))) > ref_best_rd {
            return (true, false);
        }
        let disable_split = (no_split_rd - (no_split_rd >> (2 + search_level))) > prev_level_rd;
        (false, disable_split)
    }

    #[inline]
    pub(super) fn choose_largest_tx_size_clamped(
        base_tx_size: TX_SIZE,
        enable_tx64: bool,
        enable_rect_tx: bool,
    ) -> TX_SIZE {
        const TX_SIZE_MAX_32: [TX_SIZE; 19] = [
            TX_4X4 as TX_SIZE,
            TX_8X8 as TX_SIZE,
            TX_16X16 as TX_SIZE,
            TX_32X32 as TX_SIZE,
            TX_32X32 as TX_SIZE,
            TX_4X8 as TX_SIZE,
            TX_8X4 as TX_SIZE,
            TX_8X16 as TX_SIZE,
            TX_16X8 as TX_SIZE,
            TX_16X32 as TX_SIZE,
            TX_32X16 as TX_SIZE,
            TX_32X32 as TX_SIZE,
            TX_32X32 as TX_SIZE,
            TX_4X16 as TX_SIZE,
            TX_16X4 as TX_SIZE,
            TX_8X32 as TX_SIZE,
            TX_32X8 as TX_SIZE,
            TX_16X32 as TX_SIZE,
            TX_32X16 as TX_SIZE,
        ];
        const TX_SIZE_MAX_SQUARE: [TX_SIZE; 19] = [
            TX_4X4 as TX_SIZE,
            TX_8X8 as TX_SIZE,
            TX_16X16 as TX_SIZE,
            TX_32X32 as TX_SIZE,
            TX_64X64 as TX_SIZE,
            TX_4X4 as TX_SIZE,
            TX_4X4 as TX_SIZE,
            TX_8X8 as TX_SIZE,
            TX_8X8 as TX_SIZE,
            TX_16X16 as TX_SIZE,
            TX_16X16 as TX_SIZE,
            TX_32X32 as TX_SIZE,
            TX_32X32 as TX_SIZE,
            TX_4X4 as TX_SIZE,
            TX_4X4 as TX_SIZE,
            TX_8X8 as TX_SIZE,
            TX_8X8 as TX_SIZE,
            TX_16X16 as TX_SIZE,
            TX_16X16 as TX_SIZE,
        ];
        const TX_SIZE_MAX_32_SQUARE: [TX_SIZE; 19] = [
            TX_4X4 as TX_SIZE,
            TX_8X8 as TX_SIZE,
            TX_16X16 as TX_SIZE,
            TX_32X32 as TX_SIZE,
            TX_32X32 as TX_SIZE,
            TX_4X4 as TX_SIZE,
            TX_4X4 as TX_SIZE,
            TX_8X8 as TX_SIZE,
            TX_8X8 as TX_SIZE,
            TX_16X16 as TX_SIZE,
            TX_16X16 as TX_SIZE,
            TX_32X32 as TX_SIZE,
            TX_32X32 as TX_SIZE,
            TX_4X4 as TX_SIZE,
            TX_4X4 as TX_SIZE,
            TX_8X8 as TX_SIZE,
            TX_8X8 as TX_SIZE,
            TX_16X16 as TX_SIZE,
            TX_16X16 as TX_SIZE,
        ];
        if !enable_tx64 && enable_rect_tx {
            TX_SIZE_MAX_32[base_tx_size as usize]
        } else if enable_tx64 && !enable_rect_tx {
            TX_SIZE_MAX_SQUARE[base_tx_size as usize]
        } else if !enable_tx64 && !enable_rect_tx {
            TX_SIZE_MAX_32_SQUARE[base_tx_size as usize]
        } else {
            base_tx_size
        }
    }

    #[inline]
    pub(super) fn finalize_uniform_txfm_yrd(
        rd_stats: &mut RD_STATS,
        is_inter: bool,
        is_lossless: bool,
        rdmult: i32,
        no_skip_txfm_rate: i32,
        skip_txfm_rate: i32,
        tx_size_rate: i32,
    ) -> i64 {
        if rd_stats.rate == i32::MAX {
            return i64::MAX;
        }
        let mut rd = if rd_stats.skip_txfm != 0 && is_inter {
            rdcost(rdmult, skip_txfm_rate, rd_stats.sse)
        } else {
            let cost = rdcost(
                rdmult,
                rd_stats.rate + no_skip_txfm_rate + tx_size_rate,
                rd_stats.dist,
            );
            rd_stats.rate += tx_size_rate;
            cost
        };
        if is_inter && rd_stats.skip_txfm == 0 && !is_lossless {
            let temp_skip_txfm_rd = rdcost(rdmult, skip_txfm_rate, rd_stats.sse);
            if temp_skip_txfm_rd <= rd {
                rd = temp_skip_txfm_rd;
                rd_stats.rate = 0;
                rd_stats.dist = rd_stats.sse;
                rd_stats.skip_txfm = 1;
            }
        }
        rd
    }

    #[inline]
    pub(super) fn should_skip_uniform_tx_size(
        tx_size: TX_SIZE,
        enable_tx64: bool,
        enable_rect_tx: bool,
    ) -> bool {
        (!enable_tx64 && txsize_sqr_up_map[tx_size as usize] as i32 == TX_64X64 as i32)
            || (!enable_rect_tx && tx_size_wide[tx_size as usize] != tx_size_high[tx_size as usize])
    }

    #[inline]
    pub(super) fn should_break_intra_tx_depth(
        depth: i32,
        init_depth: i32,
        source_variance: u32,
        rd: &[i64; 3],
    ) -> bool {
        depth > init_depth
            && depth != MAX_TX_DEPTH
            && source_variance < 256
            && rd[(depth - 1) as usize] != i64::MAX
            && rd[depth as usize] > rd[(depth - 1) as usize]
    }

    #[inline]
    pub(super) fn compute_block_rd_contribution(
        this_rd_stats: &mut RD_STATS,
        is_inter: bool,
        eob_zero: bool,
        rdmult: i32,
    ) -> i64 {
        if is_inter {
            let no_skip_txfm_rd = rdcost(rdmult, this_rd_stats.rate, this_rd_stats.dist);
            let skip_txfm_rd = rdcost(rdmult, 0, this_rd_stats.sse);
            this_rd_stats.skip_txfm &= u8::from(eob_zero);
            no_skip_txfm_rd.min(skip_txfm_rd)
        } else {
            this_rd_stats.skip_txfm = 0;
            rdcost(rdmult, this_rd_stats.rate, this_rd_stats.dist)
        }
    }

    #[inline]
    pub(super) fn finalize_inter_leaf_tx_block(
        rd_stats: &mut RD_STATS,
        zero_blk_rate: i32,
        rdmult: i32,
        tx_size: TX_SIZE,
        depth: i32,
        txfm_part_cost_0: i32,
    ) -> bool {
        let pick_skip = rdcost(rdmult, rd_stats.rate, rd_stats.dist)
            >= rdcost(rdmult, zero_blk_rate, rd_stats.sse)
            || rd_stats.skip_txfm == 1;
        if pick_skip {
            rd_stats.rate = zero_blk_rate;
            rd_stats.dist = rd_stats.sse;
            rd_stats.skip_txfm = 1;
        } else {
            rd_stats.skip_txfm = 0;
        }
        if tx_size as i32 > TX_4X4 as i32 && depth < MAX_VARTX_DEPTH {
            rd_stats.rate += txfm_part_cost_0;
        }
        pick_skip
    }

    #[inline]
    pub(super) fn finalize_inter_block_yrd(
        rd_stats: &mut RD_STATS,
        rdmult: i32,
        no_skip_txfm_rate: i32,
        skip_txfm_rate: i32,
        ref_best_rd: i64,
    ) -> i32 {
        let skip_txfm_rd = rdcost(rdmult, skip_txfm_rate, rd_stats.sse);
        let mut this_rd = rdcost(rdmult, rd_stats.rate + no_skip_txfm_rate, rd_stats.dist);
        if skip_txfm_rd < this_rd {
            this_rd = skip_txfm_rd;
            rd_stats.rate = 0;
            rd_stats.dist = rd_stats.sse;
            rd_stats.skip_txfm = 1;
        }
        let is_cost_valid = i32::from(this_rd > ref_best_rd);
        if is_cost_valid == 0 {
            *rd_stats = invalid_rd_stats();
        }
        is_cost_valid
    }

    #[inline]
    pub(super) fn compute_select_tx_rd_thresh(
        ref_best_rd: i64,
        fast_tx_search: bool,
    ) -> Option<i64> {
        let mut rd_thresh = ref_best_rd;
        if rd_thresh == 0 {
            return None;
        }
        if fast_tx_search && rd_thresh < i64::MAX && (i64::MAX - rd_thresh) > (rd_thresh >> 3) {
            rd_thresh += rd_thresh >> 3;
        }
        c_assert!(
            rd_thresh > 0,
            c"rd_thresh > 0",
            c"upstream/aom/av1/encoder/tx_search.c",
            3455,
            c"select_tx_size_and_type"
        );
        Some(rd_thresh)
    }

    #[inline]
    pub(super) fn finalize_select_tx_size_and_type(
        rd_stats: &RD_STATS,
        rdmult: i32,
        no_skip_txfm_cost: i32,
        skip_txfm_cost: i32,
        is_lossless: bool,
    ) -> i64 {
        if rd_stats.skip_txfm != 0 {
            rdcost(rdmult, skip_txfm_cost, rd_stats.sse)
        } else {
            let mut final_rd = rdcost(rdmult, rd_stats.rate + no_skip_txfm_cost, rd_stats.dist);
            if !is_lossless {
                final_rd = final_rd.min(rdcost(rdmult, skip_txfm_cost, rd_stats.sse));
            }
            final_rd
        }
    }

    #[inline]
    pub(super) fn should_model_prune_tx_search(
        model_rate: i32,
        model_dist: i64,
        model_skip: u8,
        rdmult: i32,
        level: i32,
        ref_best_rd: i64,
    ) -> i32 {
        if model_skip != 0 {
            return 0;
        }
        let model_rd = rdcost(rdmult, model_rate, model_dist);
        const PRUNE_FACTOR_BY8: [i32; 2] = [3, 5];
        let factor = PRUNE_FACTOR_BY8[(level - 1) as usize];
        i32::from(((model_rd * factor as i64) >> 3) > ref_best_rd)
    }

    #[inline]
    pub(super) fn is_within_tile_border(
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        mi_row_start: i32,
        mi_row_end: i32,
        mi_col_start: i32,
        mi_col_end: i32,
    ) -> bool {
        mi_row >= mi_row_start
            && (mi_row + mi_size_high[bsize as usize] as i32) < mi_row_end
            && mi_col >= mi_col_start
            && (mi_col + mi_size_wide[bsize as usize] as i32) < mi_col_end
    }

    #[inline]
    pub(super) fn compute_chroma_ref_best_rd(
        ref_best_rd: i64,
        this_rd: i64,
        skip_txfm_rd: i64,
        gate_chroma: bool,
        is_inter: bool,
    ) -> i64 {
        if gate_chroma && is_inter && ref_best_rd != i64::MAX {
            ref_best_rd - this_rd.min(skip_txfm_rd)
        } else {
            ref_best_rd
        }
    }

    #[inline]
    pub(super) fn check_chroma_rd_budget(
        rd_stats: &RD_STATS,
        rdmult: i32,
        ref_best_rd: i64,
    ) -> (i64, i64, bool) {
        let this_rd = rdcost(rdmult, rd_stats.rate, rd_stats.dist);
        let skip_txfm_rd = rdcost(rdmult, 0, rd_stats.sse);
        (
            this_rd,
            skip_txfm_rd,
            this_rd.min(skip_txfm_rd) <= ref_best_rd,
        )
    }

    #[inline]
    pub(super) fn compute_tx_search_header_budget(
        mode_rate: i32,
        skip_txfm_cost: [i32; 2],
        rdmult: i32,
        ref_best_rd: i64,
    ) -> Option<i64> {
        let min_header_rate = (mode_rate + skip_txfm_cost[0].min(skip_txfm_cost[1])) as i64;
        let min_header_rd_possible = rdcost_i64_rate(rdmult, min_header_rate, 0);
        if min_header_rd_possible > ref_best_rd {
            return None;
        }
        let mode_rd = rdcost(rdmult, mode_rate, 0);
        let rd_thresh = if ref_best_rd == i64::MAX {
            i64::MAX
        } else {
            ref_best_rd - mode_rd
        };
        Some(rd_thresh)
    }

    #[inline]
    pub(super) fn finalize_txfm_search(
        rd_stats: &mut RD_STATS,
        rd_stats_y: &mut RD_STATS,
        rd_stats_uv: &mut RD_STATS,
        mode_rate: i32,
        skip_txfm_cost: [i32; 2],
        rdmult: i32,
        ref_best_rd: i64,
        is_lossless: bool,
    ) -> (i32, u8) {
        let mut choose_skip_txfm = rd_stats.skip_txfm != 0;
        if !choose_skip_txfm && !is_lossless {
            let rdcost_no_skip_txfm = rdcost(
                rdmult,
                rd_stats_y.rate + rd_stats_uv.rate + skip_txfm_cost[0],
                rd_stats.dist,
            );
            let rdcost_skip_txfm = rdcost(rdmult, skip_txfm_cost[1], rd_stats.sse);
            if rdcost_no_skip_txfm >= rdcost_skip_txfm {
                choose_skip_txfm = true;
            }
        }
        if choose_skip_txfm {
            rd_stats_y.rate = 0;
            rd_stats_uv.rate = 0;
            rd_stats.rate = mode_rate + skip_txfm_cost[1];
            rd_stats.dist = rd_stats.sse;
            rd_stats_y.dist = rd_stats_y.sse;
            rd_stats_uv.dist = rd_stats_uv.sse;
            if rd_stats.skip_txfm != 0 {
                let tmprd = rdcost(rdmult, rd_stats.rate, rd_stats.dist);
                if tmprd > ref_best_rd {
                    return (0, 1);
                }
            }
            (1, 1)
        } else {
            rd_stats.rate += skip_txfm_cost[0];
            (1, 0)
        }
    }

    pub(super) struct TxFrameCfg {
        pub tx_sf: TX_SPEED_FEATURES,
        pub txfm_cfg: TxfmSizeTypeCfg,
        pub use_mb_rd_hash: i32,
        pub skip_tx_no_split_var_based_partition: i32,
        pub dct_only_palette_nonrd: i32,
        pub perform_best_rd_based_gating_for_chroma: i32,
        pub weighted_chroma_distortion: i32,
        pub quant_b_adapt: i32,
        pub reduced_tx_set_used: i32,
        pub do_border_pad: bool,
        pub use_screen_content_tools: i32,
        pub optimize_seg_arr: [TRELLIS_OPT_TYPE; 8],
        pub num_planes: i32,
        pub update_type: FRAME_UPDATE_TYPE,
    }

    #[derive(Copy, Clone)]
    pub(super) enum TxQuery {
        IsHbd,
        SkipTxfmCtx,
        TxSizeCost(BLOCK_SIZE, TX_SIZE),
        MaxBlockHigh(BLOCK_SIZE, i32),
        MaxBlockWide(BLOCK_SIZE, i32),
        VartxMaxTxSize(BLOCK_SIZE, i32),
        GetTxSize(i32),
        GetTxType(i32, i32, i32, TX_SIZE, i32),
        DefaultTxType(TX_SIZE, i32),
        TxfmPartCtxXd(BLOCK_SIZE, TX_SIZE),
    }

    pub(super) enum TxFfi<'a> {
        PixelDiffDist(i32, i32, i32, BLOCK_SIZE, BLOCK_SIZE, bool),
        FwdTxfmAt(i32, i32, i32, &'a mut [tran_low_t; 1024], &'a mut TxfmParam),
        UpdateTxkArray(i32, i32, TX_SIZE, TX_TYPE),
        GetEntropyContexts(
            BLOCK_SIZE,
            i32,
            &'a mut [ENTROPY_CONTEXT; 32],
            &'a mut [ENTROPY_CONTEXT; 32],
        ),
        GetTxbCtx(
            BLOCK_SIZE,
            TX_SIZE,
            i32,
            &'a [ENTROPY_CONTEXT],
            &'a [ENTROPY_CONTEXT],
        ),
        SetTxbContext(
            i32,
            i32,
            TX_SIZE,
            &'a mut [ENTROPY_CONTEXT],
            &'a mut [ENTROPY_CONTEXT],
        ),
        CopyTxfmCtxs(
            &'a mut [TXFM_CONTEXT; 32],
            &'a mut [TXFM_CONTEXT; 32],
            usize,
            usize,
        ),
        TxfmPartCtxSlice(&'a [TXFM_CONTEXT], &'a [TXFM_CONTEXT], BLOCK_SIZE, TX_SIZE),
        TxfmPartUpdateSlice(&'a mut [TXFM_CONTEXT], &'a mut [TXFM_CONTEXT], TX_SIZE),
        SetupXformQuant(
            TX_SIZE,
            TX_TYPE,
            i32,
            i32,
            i32,
            &'a mut TxfmParam,
            &'a mut QUANT_PARAM,
        ),
        SetupQuantOnly(TX_SIZE, i32, i32, i32, &'a mut QUANT_PARAM),
        SetupQmatrix(i32, TX_SIZE, TX_TYPE, &'a mut QUANT_PARAM, Option<i32>),
        XformQuant(
            i32,
            i32,
            i32,
            i32,
            BLOCK_SIZE,
            &'a mut TxfmParam,
            &'a mut QUANT_PARAM,
        ),
        Xform(
            i32,
            i32,
            i32,
            i32,
            BLOCK_SIZE,
            &'a mut TxfmParam,
            Option<i64>,
        ),
        Quant(i32, i32, &'a mut TxfmParam, &'a mut QUANT_PARAM),
        OptimizeB(
            i32,
            i32,
            TX_SIZE,
            TX_TYPE,
            &'a TXB_CTX,
            &'a mut i32,
            Option<i32>,
        ),
        CostCoeffsTxb(i32, i32, TX_SIZE, TX_TYPE, &'a TXB_CTX, i32, bool),
        SubtractTxb(i32, BLOCK_SIZE, i32, i32, TX_SIZE, TX_TYPE, bool),
        SubtractPlane(BLOCK_SIZE, i32, bool),
        PredictIntra(i32, i32, i32, TX_SIZE),
        CflStoreTx(i32, i32, TX_SIZE, BLOCK_SIZE),
        SumSse2dAt(i32, isize, i32, i32, i32),
        BlkSseSumCell(isize, i32, i32, i32),
        NnSoftmax16(&'a mut Aligned32<[f32; 16]>),
        SatdBlock(i32, i32, TX_SIZE, bool),
        MbRdFetch(i32, i32, &'a mut RD_STATS),
        MbRdSave(i32, u32, &'a RD_STATS),
        TxTypeProbs(FRAME_UPDATE_TYPE, TX_SIZE),
        Query(TxQuery),
    }

    pub(super) enum TxFfiRes {
        Unit,
        I32(i32),
        DiffDist(i64, u32),
        TxbCtx(TXB_CTX),
        SseSum(u64, i32),
        BlkSse(i32, i64),
        Probs([i32; 16]),
    }

    pub(super) trait TxSearchOps {
        fn with_x<R>(&mut self, f: impl FnOnce(&mut MACROBLOCK) -> R) -> R;
        fn with_mi<R>(&mut self, f: impl FnOnce(&mut MB_MODE_INFO) -> R) -> R;
        fn with_tx_type_map<R>(&mut self, len: usize, f: impl FnOnce(&mut [u8], usize) -> R) -> R;
        fn with_eob_ctx<R>(
            &mut self,
            p: i32,
            blk: i32,
            f: impl FnOnce(&mut u16, &mut u8) -> R,
        ) -> R;
        fn read_dequant(&self, p: i32) -> (i16, i16);
        fn read_frame_cfg(&self) -> TxFrameCfg;
        #[allow(clippy::too_many_arguments)]
        fn prune_2d_eval(
            &mut self,
            bsize: BLOCK_SIZE,
            tx_size: TX_SIZE,
            blk_row: i32,
            blk_col: i32,
            hf: &mut [f32; 16],
            vf: &mut [f32; 16],
            hfn: i32,
            vfn: i32,
            hs: &mut [f32; 4],
            vs: &mut [f32; 4],
        ) -> bool;
        fn nn_predict_split(&mut self, tx_opt: Option<TX_SIZE>, feats: &[f32]) -> Option<f32>;
        fn foreach_block_rd(
            &mut self,
            plane: i32,
            plane_bsize: BLOCK_SIZE,
            current_rd: i64,
            best_rd: i64,
            ftxs_mode: FAST_TX_SEARCH_MODE,
        ) -> (RD_STATS, i32, i32);
        fn dist_block_tx_domain_qm(
            &mut self,
            plane: i32,
            block: i32,
            tx_size: TX_SIZE,
            tx_type: TX_TYPE,
        ) -> Option<(i64, i64)>;
        fn dist_block_tx_domain_raw(
            &mut self,
            plane: i32,
            block: i32,
            tx_size: TX_SIZE,
            hbd: bool,
        ) -> (i64, i64);
        #[allow(clippy::too_many_arguments)]
        fn px_domain_recon_dist(
            &mut self,
            plane: i32,
            block: i32,
            blk_row: i32,
            blk_col: i32,
            tx_size: TX_SIZE,
            tx_type: TX_TYPE,
            tx_bsize: BLOCK_SIZE,
            bsw: i32,
            bsh: i32,
            vis_rows: i32,
            vis_cols: i32,
            eob: i32,
            reduced: i32,
            hbd: bool,
            recon16: &mut Aligned32<::core::mem::MaybeUninit<[u16; 4096]>>,
        ) -> u32;
        #[allow(clippy::too_many_arguments)]
        fn inv_txfm_block(
            &mut self,
            plane: i32,
            block: i32,
            blk_row: i32,
            blk_col: i32,
            tx_size: TX_SIZE,
            tx_type: TX_TYPE,
            eob: i32,
            reduced: i32,
        );
        fn model_rd_prune(&mut self, bsize: BLOCK_SIZE) -> (i32, i64, u8);
        fn mb_rd_lookup(&mut self, bsize: BLOCK_SIZE, ref_best_rd: i64) -> (u32, i32);
        fn tx_ffi(&mut self, op: TxFfi<'_>) -> TxFfiRes;
    }

    #[inline(always)]
    fn visible_dims(
        ops: &mut impl TxSearchOps,
        plane: i32,
        plane_bsize: BLOCK_SIZE,
        blk_col: i32,
        blk_row: i32,
        cols: i32,
        rows: i32,
    ) -> (i32, i32, i32) {
        let (pb, pr, sx, sy) = ops.with_x(|x| {
            let pd = &x.e_mbd.plane[plane as usize];
            (
                x.pix_to_bottom_edge,
                x.pix_to_right_edge,
                pd.subsampling_x,
                pd.subsampling_y,
            )
        });
        let (vc, vr, clipped) = crate::av1::encoder::rdopt_utils::core_impl::get_visible_dimensions(
            pb,
            pr,
            sx,
            sy,
            plane_bsize,
            blk_col,
            blk_row,
            cols,
            rows,
            true,
        );
        (clipped, vc, vr)
    }

    #[inline(always)]
    fn read_eob(ops: &mut impl TxSearchOps, plane: i32, block: i32) -> i32 {
        ops.with_eob_ctx(plane, block, |e, _| *e as i32)
    }

    #[inline(always)]
    fn read_txb_ctx(ops: &mut impl TxSearchOps, plane: i32, block: i32) -> i32 {
        ops.with_eob_ctx(plane, block, |_, c| *c as i32)
    }

    #[inline(always)]
    fn write_eob_ctx(
        ops: &mut impl TxSearchOps,
        plane: i32,
        block: i32,
        eob: Option<u16>,
        ctx: Option<u8>,
    ) {
        ops.with_eob_ctx(plane, block, |e, c| {
            if let Some(v) = eob {
                *e = v;
            }
            if let Some(v) = ctx {
                *c = v;
            }
        });
    }

    #[inline(always)]
    fn write_tx_type_map_at(ops: &mut impl TxSearchOps, blk_row: i32, blk_col: i32, val: u8) {
        let idx_len = ops.with_x(|x| {
            let st = x.e_mbd.tx_type_map_stride as usize;
            (blk_row as usize) * st + (blk_col as usize) + 1
        });
        ops.with_tx_type_map(idx_len, |m, st| {
            m[(blk_row as usize) * st + (blk_col as usize)] = val;
        });
    }

    #[inline(always)]
    fn read_tx_type_map_at(ops: &mut impl TxSearchOps, blk_row: i32, blk_col: i32) -> u8 {
        let idx_len = ops.with_x(|x| {
            let st = x.e_mbd.tx_type_map_stride as usize;
            (blk_row as usize) * st + (blk_col as usize) + 1
        });
        ops.with_tx_type_map(idx_len, |m, st| {
            m[(blk_row as usize) * st + (blk_col as usize)]
        })
    }

    #[inline]
    pub(super) fn pixel_diff_dist_with(
        x: &MACROBLOCK,
        plane: i32,
        blk_row: i32,
        blk_col: i32,
        plane_bsize: BLOCK_SIZE,
        tx_bsize: BLOCK_SIZE,
        sum_sq: impl FnOnce(isize, i32, i32, i32) -> u64,
    ) -> (i64, u32) {
        let pd = &x.e_mbd.plane[plane as usize];
        let (vc, vr, _) = crate::av1::encoder::rdopt_utils::core_impl::get_visible_dimensions(
            x.pix_to_bottom_edge,
            x.pix_to_right_edge,
            pd.subsampling_x,
            pd.subsampling_y,
            plane_bsize,
            blk_col,
            blk_row,
            block_size_wide[tx_bsize as usize] as i32,
            block_size_high[tx_bsize as usize] as i32,
            true,
        );
        if vc > 0 && vr > 0 {
            let st = block_size_wide[plane_bsize as usize] as i32;
            let off = ((blk_row as isize) * (st as isize) + (blk_col as isize)) << MI_SIZE_LOG2;
            let sse = sum_sq(off, st, vc, vr);
            (sse as i64, compute_block_mse_q8(sse, vc, vr))
        } else {
            (0, 0)
        }
    }

    #[inline(always)]
    pub(super) fn tx_size_cost_core(
        x: &MACROBLOCK,
        mi_bsize: BLOCK_SIZE,
        bsize: BLOCK_SIZE,
        tx_size: TX_SIZE,
        tx_size_ctx: i32,
    ) -> i32 {
        c_assert!(
            bsize as i32 == mi_bsize as i32,
            c"bsize == x->e_mbd.mi[0]->bsize",
            c"upstream/aom/av1/encoder/tx_search.h",
            38,
            c"tx_size_cost"
        );
        if x.txfm_search_params.tx_mode_search_type as i32 != TX_MODE_SELECT as i32
            || block_signals_txsize(bsize) == 0
        {
            return 0;
        }
        x.mode_costs.tx_size_cost[crate::av1::common::blockd::bsize_to_tx_size_cat(bsize) as usize]
            [tx_size_ctx as usize]
            [crate::av1::encoder::block::tx_size_to_depth(tx_size, bsize) as usize]
    }

    #[inline]
    pub(super) fn dist_block_tx_domain(
        ops: &mut impl TxSearchOps,
        plane: i32,
        block: i32,
        tx_size: TX_SIZE,
        tx_type: TX_TYPE,
    ) -> (i64, i64) {
        let (use_qm, bd) =
            ops.with_x(|x| (x.txfm_search_params.use_qm_dist_metric != 0, x.e_mbd.bd));
        let (raw_dist, sse) = if use_qm {
            if let Some((d, s)) = ops.dist_block_tx_domain_qm(plane, block, tx_size, tx_type) {
                (hbd_round_shift_i64(d, bd), hbd_round_shift_i64(s, bd))
            } else {
                let hbd = tx_q(ops, TxQuery::IsHbd) != 0;
                ops.dist_block_tx_domain_raw(plane, block, tx_size, hbd)
            }
        } else {
            let hbd = tx_q(ops, TxQuery::IsHbd) != 0;
            ops.dist_block_tx_domain_raw(plane, block, tx_size, hbd)
        };
        scale_tx_domain_dist(raw_dist, sse, tx_size)
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn dist_block_px_domain(
        ops: &mut impl TxSearchOps,
        plane: i32,
        plane_bsize: BLOCK_SIZE,
        block: i32,
        blk_row: i32,
        blk_col: i32,
        tx_size: TX_SIZE,
        reduced: i32,
    ) -> i64 {
        let tx_bsize = txsize_to_bsize[tx_size as usize];
        let (bsw, bsh) = (
            block_size_wide[tx_bsize as usize] as i32,
            block_size_high[tx_bsize as usize] as i32,
        );
        c_assert!(
            tx_size_wide_log2[0] == tx_size_high_log2[0],
            c"tx_size_wide_log2[0] == tx_size_high_log2[0]",
            c"upstream/aom/av1/encoder/tx_search.c",
            1024,
            c"dist_block_px_domain"
        );
        let (_, vis_cols, vis_rows) =
            visible_dims(ops, plane, plane_bsize, blk_col, blk_row, bsw, bsh);
        c_assert!(
            vis_rows > 0,
            c"visible_rows > 0",
            c"upstream/aom/av1/encoder/tx_search.c",
            994,
            c"pixel_dist"
        );
        c_assert!(
            vis_cols > 0,
            c"visible_cols > 0",
            c"upstream/aom/av1/encoder/tx_search.c",
            995,
            c"pixel_dist"
        );
        let eob = read_eob(ops, plane, block);
        let hbd = tx_q(ops, TxQuery::IsHbd) != 0;
        let tt = tx_q(
            ops,
            TxQuery::GetTxType(plane, blk_row, blk_col, tx_size, reduced),
        ) as TX_TYPE;
        let mut recon16 = Aligned32(::core::mem::MaybeUninit::<[u16; 4096]>::uninit());
        let dist = ops.px_domain_recon_dist(
            plane,
            block,
            blk_row,
            blk_col,
            tx_size,
            tt,
            tx_bsize,
            bsw,
            bsh,
            vis_rows,
            vis_cols,
            eob,
            reduced,
            hbd,
            &mut recon16,
        );
        16u32.wrapping_mul(dist) as i64
    }

    #[inline(always)]
    fn tx_q(ops: &mut impl TxSearchOps, q: TxQuery) -> i32 {
        match ops.tx_ffi(TxFfi::Query(q)) {
            TxFfiRes::I32(v) => v,
            _ => unreachable!(),
        }
    }

    const ZERO_TXFM_PARAM: TxfmParam = TxfmParam {
        tx_type: 0,
        tx_size: 0,
        lossless: 0,
        bd: 0,
        is_hbd: 0,
        tx_set_type: 0,
        eob: 0,
    };

    const ZERO_QUANT_PARAM: QUANT_PARAM = QUANT_PARAM {
        log_scale: 0,
        tx_size: 0,
        qmatrix: ::core::ptr::null(),
        iqmatrix: ::core::ptr::null(),
        use_quant_b_adapt: 0,
        use_optimize_b: 0,
        xform_quant_idx: 0,
    };

    #[inline]
    fn predict_skip_txfm(
        ops: &mut impl TxSearchOps,
        bsize: BLOCK_SIZE,
        dist: &mut i64,
        reduced_tx_set: i32,
    ) -> i32 {
        let bw = block_size_wide[bsize as usize] as i32;
        let bh = block_size_high[bsize as usize] as i32;
        let (bd, qindex, skip_lvl) =
            ops.with_x(|x| (x.e_mbd.bd, x.qindex, x.txfm_search_params.skip_txfm_level));
        let dc_q = av1_dc_quant_QTX(qindex, 0, bd as aom_bit_depth_t) as i16;
        let TxFfiRes::DiffDist(d, _) =
            ops.tx_ffi(TxFfi::PixelDiffDist(0, 0, 0, bsize, bsize, false))
        else {
            unreachable!()
        };
        *dist = d;
        if let Some(res) = predict_skip_txfm_initial(*dist, bw, bh, dc_q, skip_lvl) {
            return res;
        }
        let max_tx_size = MAX_PREDICT_SF_TX_SIZE[bsize as usize];
        let tx_h = tx_size_high[max_tx_size as usize];
        let tx_w = tx_size_wide[max_tx_size as usize];
        let is_inter = i32::from(ops.with_mi(|mi| mbmi_is_inter(mi)));
        let is_hbd = tx_q(ops, TxQuery::IsHbd);
        let mut coefs: Aligned32<[tran_low_t; 1024]> = Aligned32([0; 1024]);
        let mut param = TxfmParam {
            tx_type: DCT_DCT as TX_TYPE,
            tx_size: max_tx_size,
            lossless: 0,
            bd,
            is_hbd,
            tx_set_type: av1_get_ext_tx_set_type(max_tx_size, is_inter, reduced_tx_set),
            eob: 0,
        };
        let n_coeff = (tx_w * tx_h) as usize;
        let ac_q = av1_ac_quant_QTX(qindex, 0, bd as aom_bit_depth_t) as i16;
        let (dc_thresh, ac_thresh) = skip_txfm_thresholds(bd, bsize, dc_q, ac_q);
        let mut row: i32 = 0;
        while row < bh {
            let mut col: i32 = 0;
            while col < bw {
                ops.tx_ffi(TxFfi::FwdTxfmAt(row, col, bw, &mut coefs.0, &mut param));
                if !check_skip_txfm_coefs(&coefs.0[..n_coeff], dc_thresh, ac_thresh) {
                    return 0;
                }
                col += tx_w;
            }
            row += tx_h;
        }
        1
    }

    #[inline]
    fn set_skip_txfm(
        ops: &mut impl TxSearchOps,
        rd_stats: &mut RD_STATS,
        bsize: BLOCK_SIZE,
        dist: i64,
    ) {
        let n4 = bsize_to_num_blk(bsize) as usize;
        let tx_size = max_txsize_rect_lookup[bsize as usize];
        ops.with_tx_type_map(n4, |m, _| m.fill(DCT_DCT as u8));
        ops.with_mi(|mi| {
            mi.inter_tx_size = [tx_size; 16];
            mi.tx_size = tx_size;
        });
        let (mut ctxa, mut ctxl) = ([0 as ENTROPY_CONTEXT; 32], [0 as ENTROPY_CONTEXT; 32]);
        ops.tx_ffi(TxFfi::GetEntropyContexts(bsize, 0, &mut ctxa, &mut ctxl));
        let txs_ctx = get_txsize_entropy_ctx(tx_size);
        let TxFfiRes::TxbCtx(txb_ctx) =
            ops.tx_ffi(TxFfi::GetTxbCtx(bsize, tx_size, 0, &ctxa, &ctxl))
        else {
            unreachable!()
        };
        let (bd, zero_blk_rate) = ops.with_x(|x| {
            (
                x.e_mbd.bd,
                x.coeff_costs.coeff_costs[txs_ctx as usize][PLANE_TYPE_Y as usize].txb_skip_cost
                    [txb_ctx.txb_skip_ctx as usize][1],
            )
        });
        let is_hbd = tx_q(ops, TxQuery::IsHbd) != 0;
        apply_skip_txfm_rd_stats(rd_stats, bsize, tx_size, is_hbd, bd, dist, zero_blk_rate);
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn recon_intra(
        ops: &mut impl TxSearchOps,
        cfg: &TxFrameCfg,
        plane: i32,
        block: i32,
        blk_row: i32,
        blk_col: i32,
        plane_bsize: BLOCK_SIZE,
        tx_size: TX_SIZE,
        txb_ctx: &TXB_CTX,
        skip_trellis: i32,
        best_tx_type: TX_TYPE,
        do_quant: i32,
        rate_cost: &mut i32,
        best_eob: u16,
    ) {
        let is_inter = i32::from(ops.with_mi(|mi| mbmi_is_inter(mi)));
        if !should_recon_intra(is_inter, best_eob, blk_row, blk_col, tx_size, plane_bsize) {
            return;
        }
        if do_quant != 0 {
            let mut txfm_param = ZERO_TXFM_PARAM;
            let mut quant_param = ZERO_QUANT_PARAM;
            ops.tx_ffi(TxFfi::SetupXformQuant(
                tx_size,
                best_tx_type,
                i32::from(skip_trellis == 0),
                quant_mode_for_skip_trellis(skip_trellis),
                cfg.quant_b_adapt,
                &mut txfm_param,
                &mut quant_param,
            ));
            ops.tx_ffi(TxFfi::SetupQmatrix(
                plane,
                tx_size,
                best_tx_type,
                &mut quant_param,
                None,
            ));
            ops.tx_ffi(TxFfi::XformQuant(
                plane,
                block,
                blk_row,
                blk_col,
                plane_bsize,
                &mut txfm_param,
                &mut quant_param,
            ));
            if quant_param.use_optimize_b != 0 {
                ops.tx_ffi(TxFfi::OptimizeB(
                    plane,
                    block,
                    tx_size,
                    best_tx_type,
                    txb_ctx,
                    rate_cost,
                    None,
                ));
            }
        }
        let eob = read_eob(ops, plane, block);
        if eob != 0 {
            let tx = tx_q(ops, TxQuery::GetTxSize(plane)) as TX_SIZE;
            let tt = tx_q(
                ops,
                TxQuery::GetTxType(plane, blk_row, blk_col, tx, cfg.reduced_tx_set_used),
            ) as TX_TYPE;
            ops.inv_txfm_block(
                plane,
                block,
                blk_row,
                blk_col,
                tx,
                tt,
                eob,
                cfg.reduced_tx_set_used,
            );
        }
        if plane == 0 && eob == 0 && best_tx_type as i32 != DCT_DCT as i32 {
            ops.tx_ffi(TxFfi::UpdateTxkArray(
                blk_row,
                blk_col,
                tx_size,
                DCT_DCT as TX_TYPE,
            ));
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn eval_tx_type_laplacian_rd(
        ops: &mut impl TxSearchOps,
        plane: i32,
        block: i32,
        tx_size: TX_SIZE,
        blk_row: i32,
        blk_col: i32,
        plane_bsize: BLOCK_SIZE,
        tx_type: TX_TYPE,
        txb_ctx: &TXB_CTX,
        reduced_tx_set_used: i32,
        txfm_param: &mut TxfmParam,
        quant_param: &mut QUANT_PARAM,
    ) -> i64 {
        txfm_param.tx_type = tx_type;
        ops.tx_ffi(TxFfi::SetupQmatrix(
            plane,
            tx_size,
            tx_type,
            quant_param,
            None,
        ));
        ops.tx_ffi(TxFfi::XformQuant(
            plane,
            block,
            blk_row,
            blk_col,
            plane_bsize,
            txfm_param,
            quant_param,
        ));
        let (dist, _) = dist_block_tx_domain(ops, plane, block, tx_size, txfm_param.tx_type);
        let TxFfiRes::I32(rate_cost) = ops.tx_ffi(TxFfi::CostCoeffsTxb(
            plane,
            block,
            tx_size,
            tx_type,
            txb_ctx,
            reduced_tx_set_used,
            true,
        )) else {
            unreachable!()
        };
        let rdmult = ops.with_x(|x| x.rdmult);
        rdcost(rdmult, rate_cost, dist)
    }

    #[allow(clippy::too_many_arguments)]
    fn prune_txk_type_separ(
        ops: &mut impl TxSearchOps,
        cfg: &TxFrameCfg,
        plane: i32,
        block: i32,
        tx_size: TX_SIZE,
        blk_row: i32,
        blk_col: i32,
        plane_bsize: BLOCK_SIZE,
        txk_map: &mut [i32; 16],
        allowed_tx_mask: i16,
        prune_factor: i32,
        txb_ctx: &TXB_CTX,
        reduced_tx_set_used: i32,
        ref_best_rd: i64,
        num_sel: i32,
    ) -> u16 {
        let (mut rds_v, mut rds_h) = ([0i64; 4], [0i64; 4]);
        let (mut idx_v, mut idx_h) = ([0i32, 1, 2, 3], [0i32, 1, 2, 3]);
        let (mut skip_v, mut skip_h) = ([0i32; 4], [0i32; 4]);
        let mut txfm_param = ZERO_TXFM_PARAM;
        let mut quant_param = ZERO_QUANT_PARAM;
        ops.tx_ffi(TxFfi::SetupXformQuant(
            tx_size,
            DCT_DCT as TX_TYPE,
            1,
            AV1_XFORM_QUANT_B as i32,
            cfg.quant_b_adapt,
            &mut txfm_param,
            &mut quant_param,
        ));
        c_assert!(
            txsize_sqr_up_map[tx_size as usize] as i32 <= TX_16X16 as i32,
            c"txsize_sqr_up_map[tx_size] <= TX_16X16",
            c"upstream/aom/av1/encoder/tx_search.c",
            1195,
            c"prune_txk_type_separ"
        );
        txfm_param.tx_set_type = EXT_TX_SET_ALL16 as TxSetType;
        for idx in 0..4usize {
            let tx_type = TX_TYPE_TABLE_2D[idx] as TX_TYPE;
            let rd = eval_tx_type_laplacian_rd(
                ops,
                plane,
                block,
                tx_size,
                blk_row,
                blk_col,
                plane_bsize,
                tx_type,
                txb_ctx,
                reduced_tx_set_used,
                &mut txfm_param,
                &mut quant_param,
            );
            rds_h[idx] = rd;
            if rd - (rd >> 2) > ref_best_rd {
                skip_h[idx] = 1;
            }
        }
        mark_separ_skipped_1d(&mut rds_h, &mut idx_h, &mut skip_h);
        if skip_h[idx_h[0] as usize] != 0 {
            return 0xffff;
        }
        rds_v[0] = rds_h[0];
        let best_h = idx_h[0] as usize;
        for idx in 1..4usize {
            let tx_type = TX_TYPE_TABLE_2D[best_h + (idx_v[idx] as usize) * 4] as TX_TYPE;
            let rd = eval_tx_type_laplacian_rd(
                ops,
                plane,
                block,
                tx_size,
                blk_row,
                blk_col,
                plane_bsize,
                tx_type,
                txb_ctx,
                reduced_tx_set_used,
                &mut txfm_param,
                &mut quant_param,
            );
            rds_v[idx] = rd;
            if rd - (rd >> 2) > ref_best_rd {
                skip_v[idx] = 1;
            }
        }
        mark_separ_skipped_1d(&mut rds_v, &mut idx_v, &mut skip_v);
        finalize_prune_txk_type_separ(
            &rds_h,
            &rds_v,
            &idx_h,
            &idx_v,
            &skip_h,
            &skip_v,
            allowed_tx_mask,
            prune_factor,
            num_sel,
            txk_map,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn prune_txk_type(
        ops: &mut impl TxSearchOps,
        cfg: &TxFrameCfg,
        plane: i32,
        block: i32,
        tx_size: TX_SIZE,
        blk_row: i32,
        blk_col: i32,
        plane_bsize: BLOCK_SIZE,
        txk_map: &mut [i32; 16],
        allowed_tx_mask: u16,
        prune_factor: i32,
        txb_ctx: &TXB_CTX,
        reduced_tx_set_used: i32,
    ) -> u16 {
        let mut rds = [0i64; 16];
        let mut num_cand: usize = 0;
        let mut last: usize = TX_TYPES as usize - 1;
        let mut txfm_param = ZERO_TXFM_PARAM;
        let mut quant_param = ZERO_QUANT_PARAM;
        ops.tx_ffi(TxFfi::SetupXformQuant(
            tx_size,
            DCT_DCT as TX_TYPE,
            1,
            AV1_XFORM_QUANT_B as i32,
            cfg.quant_b_adapt,
            &mut txfm_param,
            &mut quant_param,
        ));
        for tx_type in 0..TX_TYPES as i32 {
            if (allowed_tx_mask as i32 & (1 << tx_type)) == 0 {
                txk_map[last] = tx_type;
                last = last.wrapping_sub(1);
            } else {
                let mut rd = eval_tx_type_laplacian_rd(
                    ops,
                    plane,
                    block,
                    tx_size,
                    blk_row,
                    blk_col,
                    plane_bsize,
                    tx_type as TX_TYPE,
                    txb_ctx,
                    reduced_tx_set_used,
                    &mut txfm_param,
                    &mut quant_param,
                );
                if rd == 0 {
                    rd = 1;
                }
                txk_map[num_cand] = tx_type;
                rds[num_cand] = rd;
                num_cand += 1;
            }
        }
        finalize_prune_txk_type(&mut rds, num_cand, prune_factor, txk_map)
    }

    #[allow(clippy::too_many_arguments)]
    fn prune_tx_2d(
        ops: &mut impl TxSearchOps,
        bsize: BLOCK_SIZE,
        tx_size: TX_SIZE,
        blk_row: i32,
        blk_col: i32,
        tx_set_type: TxSetType,
        prune_2d_txfm_mode: TX_TYPE_PRUNE_MODE,
        txk_map: &mut [i32; 16],
        allowed_tx_mask: &mut u16,
    ) {
        if tx_set_type as i32 != EXT_TX_SET_ALL16 as i32
            && tx_set_type as i32 != EXT_TX_SET_DTT9_IDTX_1DDCT as i32
        {
            return;
        }
        let bw = tx_size_wide[tx_size as usize];
        let bh = tx_size_high[tx_size as usize];
        let hfeatures_num = if bw <= 8 { bw } else { bw / 2 };
        let vfeatures_num = if bh <= 8 { bh } else { bh / 2 };
        c_assert!(
            hfeatures_num <= 16,
            c"hfeatures_num <= 16",
            c"upstream/aom/av1/encoder/tx_search.c",
            1556,
            c"prune_tx_2D"
        );
        c_assert!(
            vfeatures_num <= 16,
            c"vfeatures_num <= 16",
            c"upstream/aom/av1/encoder/tx_search.c",
            1557,
            c"prune_tx_2D"
        );
        let mut hfeatures = Aligned32([0.0f32; 16]);
        let mut vfeatures = Aligned32([0.0f32; 16]);
        let mut hscores = Aligned32([0.0f32; 4]);
        let mut vscores = Aligned32([0.0f32; 4]);
        let has_nn = ops.prune_2d_eval(
            bsize,
            tx_size,
            blk_row,
            blk_col,
            &mut hfeatures.0,
            &mut vfeatures.0,
            hfeatures_num,
            vfeatures_num,
            &mut hscores.0,
            &mut vscores.0,
        );
        if !has_nn {
            return;
        }
        let mut scores_2d_raw = Aligned32(compute_2d_raw_scores(&hscores.0, &vscores.0));
        c_assert!(
            TX_TYPES as i32 == 16,
            c"TX_TYPES == 16",
            c"upstream/aom/av1/encoder/tx_search.c",
            1585,
            c"prune_tx_2D"
        );
        ops.tx_ffi(TxFfi::NnSoftmax16(&mut scores_2d_raw));
        select_prune_2d_candidates(
            &scores_2d_raw.0,
            tx_size,
            tx_set_type,
            prune_2d_txfm_mode,
            txk_map,
            allowed_tx_mask,
        );
    }

    #[inline]
    fn collect_subblock_sse_sums(
        ops: &mut impl TxSearchOps,
        plane_bsize: BLOCK_SIZE,
        blk_row: i32,
        blk_col: i32,
        bw: i32,
        bh: i32,
    ) -> (usize, [(i32, i64); 4], i32, i32) {
        let (subw, subh) = subblock_dims(bw, bh);
        let mut out = [(0i32, 0i64); 4];
        let mut count: usize = 0;
        let mut row: i32 = 0;
        let stride = block_size_wide[plane_bsize as usize] as i32;
        while row < bh {
            let mut col: i32 = 0;
            while col < bw {
                let off = (4 * blk_row as isize + row as isize) * (stride as isize)
                    + (4 * blk_col as isize + col as isize);
                let TxFfiRes::BlkSse(xs, x2s) =
                    ops.tx_ffi(TxFfi::BlkSseSumCell(off, stride, subw, subh))
                else {
                    unreachable!()
                };
                out[count] = (xs, x2s);
                count += 1;
                col += subw;
            }
            row += subh;
        }
        (count, out, subw, subh)
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn get_tx_mask(
        ops: &mut impl TxSearchOps,
        cfg: &TxFrameCfg,
        plane: i32,
        block: i32,
        blk_row: i32,
        blk_col: i32,
        plane_bsize: BLOCK_SIZE,
        tx_size: TX_SIZE,
        txb_ctx: &TXB_CTX,
        ftxs_mode: FAST_TX_SEARCH_MODE,
        ref_best_rd: i64,
        allowed_txk_types: &mut TX_TYPE,
        txk_map: &mut [i32; 16],
    ) -> u16 {
        let (is_inter, use_fi, fi_mode, mode, seg_id) = ops.with_mi(|mi| {
            (
                i32::from(mbmi_is_inter(mi)),
                mi.filter_intra_mode_info.use_filter_intra,
                mi.filter_intra_mode_info.filter_intra_mode,
                mi.mode,
                mi.segment_id() as usize,
            )
        });
        let (
            use_default_intra,
            default_inter_thresh,
            use_derived_intra,
            prune_2d_mode,
            rd_model,
            is_lossless,
        ) = ops.with_x(|x| {
            let tp = &x.txfm_search_params;
            (
                tp.use_default_intra_tx_type,
                tp.default_inter_tx_type_prob_thresh,
                tp.use_derived_intra_tx_type_set,
                tp.prune_2d_txfm_mode,
                x.rd_model,
                x.e_mbd.lossless[seg_id] != 0,
            )
        });
        let TxFfiRes::Probs(tx_type_probs) =
            ops.tx_ffi(TxFfi::TxTypeProbs(cfg.update_type, tx_size))
        else {
            unreachable!()
        };
        let default_tx_type_if_forced = if (is_inter == 0 && use_default_intra != 0)
            || (is_inter != 0 && default_inter_thresh == 0)
        {
            Some(tx_q(
                ops,
                TxQuery::DefaultTxType(tx_size, cfg.use_screen_content_tools),
            ) as TX_TYPE)
        } else {
            None
        };
        let reduced_tx_set = cfg.reduced_tx_set_used;
        let tx_set_type = av1_get_ext_tx_set_type(tx_size, is_inter, reduced_tx_set);
        let uv_tx_type = if plane != 0 {
            tx_q(
                ops,
                TxQuery::GetTxType(plane, blk_row, blk_col, tx_size, reduced_tx_set),
            ) as TX_TYPE
        } else {
            DCT_DCT as TX_TYPE
        };
        let inputs = TxMaskInputs {
            plane,
            is_inter,
            tx_size,
            tx_set_type,
            update_type: cfg.update_type,
            tx_type_probs,
            ftxs_mode,
            default_inter_tx_type_prob_thresh: default_inter_thresh,
            use_derived_intra_tx_type_set: use_derived_intra,
            prune_2d_txfm_mode: prune_2d_mode,
            rd_model,
            default_tx_type_if_forced,
            uv_tx_type,
            use_filter_intra: use_fi,
            filter_intra_mode: fi_mode,
            mode,
            use_reduced_intra_txset: cfg.tx_sf.tx_type_search.use_reduced_intra_txset,
            is_lossless,
            use_inter_dct_only: cfg.txfm_cfg.use_inter_dct_only,
            use_intra_dct_only: cfg.txfm_cfg.use_intra_dct_only,
            enable_flip_idtx: cfg.txfm_cfg.enable_flip_idtx,
            prune_tx_type_using_stats: cfg.tx_sf.tx_type_search.prune_tx_type_using_stats,
            prune_tx_type_est_rd: cfg.tx_sf.tx_type_search.prune_tx_type_est_rd,
        };
        let (allowed_tx_mask, txk_allowed) = match plan_tx_mask(&inputs) {
            TxMaskPlan::Ready {
                allowed_tx_mask,
                txk_allowed,
            } => (allowed_tx_mask, txk_allowed),
            TxMaskPlan::PruneFull {
                allowed_tx_mask,
                txk_allowed,
                pf,
            } => {
                let prune = prune_txk_type(
                    ops,
                    cfg,
                    plane,
                    block,
                    tx_size,
                    blk_row,
                    blk_col,
                    plane_bsize,
                    txk_map,
                    allowed_tx_mask,
                    pf,
                    txb_ctx,
                    reduced_tx_set,
                );
                (allowed_tx_mask & !prune, txk_allowed)
            }
            TxMaskPlan::PruneSepar {
                allowed_tx_mask,
                txk_allowed,
                pf,
                num_sel,
            } => {
                let prune = prune_txk_type_separ(
                    ops,
                    cfg,
                    plane,
                    block,
                    tx_size,
                    blk_row,
                    blk_col,
                    plane_bsize,
                    txk_map,
                    allowed_tx_mask as i16,
                    pf,
                    txb_ctx,
                    reduced_tx_set,
                    ref_best_rd,
                    num_sel,
                );
                (allowed_tx_mask & !prune, txk_allowed)
            }
            TxMaskPlan::Prune2d {
                mut allowed_tx_mask,
                txk_allowed,
            } => {
                prune_tx_2d(
                    ops,
                    plane_bsize,
                    tx_size,
                    blk_row,
                    blk_col,
                    tx_set_type,
                    prune_2d_mode as TX_TYPE_PRUNE_MODE,
                    txk_map,
                    &mut allowed_tx_mask,
                );
                (allowed_tx_mask, txk_allowed)
            }
        };
        let (final_mask, final_allowed) =
            finalize_tx_mask(allowed_tx_mask, txk_allowed, plane, uv_tx_type);
        *allowed_txk_types = final_allowed;
        final_mask
    }

    #[allow(clippy::too_many_arguments)]
    fn skip_trellis_opt_based_on_satd(
        ops: &mut impl TxSearchOps,
        quant_param: &mut QUANT_PARAM,
        plane: i32,
        block: i32,
        tx_size: TX_SIZE,
        quant_b_adapt: i32,
        qstep: i32,
        coeff_opt_satd_threshold: u32,
        skip_trellis: i32,
        dc_only_blk: i32,
    ) -> i32 {
        if skip_trellis != 0 || coeff_opt_satd_threshold == u32::MAX {
            return skip_trellis;
        }
        let TxFfiRes::I32(satd_raw) =
            ops.tx_ffi(TxFfi::SatdBlock(plane, block, tx_size, dc_only_blk != 0))
        else {
            unreachable!()
        };
        let bd = ops.with_x(|x| x.e_mbd.bd);
        let skip_block_trellis = i32::from(should_skip_trellis_on_satd(
            satd_raw,
            tx_size,
            bd,
            qstep,
            coeff_opt_satd_threshold,
        ));
        ops.tx_ffi(TxFfi::SetupQuantOnly(
            tx_size,
            i32::from(skip_block_trellis == 0),
            quant_mode_for_skip_trellis(skip_block_trellis),
            quant_b_adapt,
            quant_param,
        ));
        skip_block_trellis
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn predict_dc_only_block(
        ops: &mut impl TxSearchOps,
        plane: i32,
        plane_bsize: BLOCK_SIZE,
        tx_size: TX_SIZE,
        block: i32,
        blk_row: i32,
        blk_col: i32,
        best_rd_stats: &mut RD_STATS,
        block_sse: &mut i64,
        block_mse_q8: &mut u32,
        per_px_mean: &mut i64,
        dc_only_blk: &mut i32,
    ) {
        let is_hbd = tx_q(ops, TxQuery::IsHbd) != 0;
        let (bd, predict_dc_level, rdmult) =
            ops.with_x(|x| (x.e_mbd.bd, x.txfm_search_params.predict_dc_level, x.rdmult));
        let dequant_shift = if is_hbd { bd - 5 } else { 3 };
        let (dq0, dq1) = ops.read_dequant(plane);
        let qstep = (dq1 as i32) >> dequant_shift;
        let dc_qstep = (dq0 as i32) >> 3;
        let tx_bsize = txsize_to_bsize[tx_size as usize];
        let txb_cols = block_size_wide[tx_bsize as usize] as i32;
        let txb_rows = block_size_high[tx_bsize as usize] as i32;
        let (_, vis_cols, vis_rows) = visible_dims(
            ops,
            plane,
            plane_bsize,
            blk_col,
            blk_row,
            txb_cols,
            txb_rows,
        );
        let mut sse: u64 = 0;
        let block_var: u64;
        if vis_cols > 0 && vis_rows > 0 {
            let stride = block_size_wide[plane_bsize as usize] as i32;
            let off = ((blk_row as isize) * (stride as isize) + blk_col as isize) << MI_SIZE_LOG2;
            let TxFfiRes::SseSum(s, sum) =
                ops.tx_ffi(TxFfi::SumSse2dAt(plane, off, stride, vis_cols, vis_rows))
            else {
                unreachable!()
            };
            sse = s;
            let (mse_q8, mean, var) = compute_pixel_diff_stats(sse, sum, vis_cols, vis_rows);
            *block_mse_q8 = mse_q8;
            *per_px_mean = mean;
            block_var = var;
        } else {
            *block_mse_q8 = 0;
            *per_px_mean = 0;
            block_var = 0;
        }
        *block_sse = sse as i64;
        c_assert!(
            *block_mse_q8 != u32::MAX,
            c"(*block_mse_q8) != UINT_MAX",
            c"upstream/aom/av1/encoder/tx_search.c",
            2012,
            c"predict_dc_only_block"
        );
        let is_inter = ops.with_mi(|mi| mbmi_is_inter(mi));
        match decide_dc_only_block(
            block_var,
            *per_px_mean,
            qstep,
            dc_qstep,
            tx_size,
            is_hbd,
            bd,
            predict_dc_level,
            plane,
            is_inter,
        ) {
            DcOnlyDecision::None => {}
            DcOnlyDecision::SkipBlock => {
                best_rd_stats.skip_txfm = 1;
                write_eob_ctx(ops, plane, block, Some(0), Some(0));
                if is_hbd {
                    *block_sse = hbd_round_shift_i64(*block_sse, bd);
                }
                best_rd_stats.dist = *block_sse << 4;
                best_rd_stats.sse = best_rd_stats.dist;
                let (mut ctxa, mut ctxl) = ([0 as ENTROPY_CONTEXT; 32], [0 as ENTROPY_CONTEXT; 32]);
                ops.tx_ffi(TxFfi::GetEntropyContexts(
                    plane_bsize,
                    plane,
                    &mut ctxa,
                    &mut ctxl,
                ));
                let txs_ctx = get_txsize_entropy_ctx(tx_size);
                let plane_type = get_plane_type(plane);
                let TxFfiRes::TxbCtx(txb_ctx_tmp) =
                    ops.tx_ffi(TxFfi::GetTxbCtx(plane_bsize, tx_size, plane, &ctxa, &ctxl))
                else {
                    unreachable!()
                };
                let zero_blk_rate = ops.with_x(|x| {
                    x.coeff_costs.coeff_costs[txs_ctx as usize][plane_type as usize].txb_skip_cost
                        [txb_ctx_tmp.txb_skip_ctx as usize][1]
                });
                best_rd_stats.rate = zero_blk_rate;
                best_rd_stats.rdcost = rdcost(rdmult, zero_blk_rate, best_rd_stats.sse);
            }
            DcOnlyDecision::DcOnly => {
                *dc_only_blk = 1;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn search_tx_type(
        ops: &mut impl TxSearchOps,
        cfg: &TxFrameCfg,
        plane: i32,
        block: i32,
        blk_row: i32,
        blk_col: i32,
        plane_bsize: BLOCK_SIZE,
        tx_size: TX_SIZE,
        txb_ctx: &TXB_CTX,
        ftxs_mode: FAST_TX_SEARCH_MODE,
        ref_best_rd: i64,
        best_rd_stats: &mut RD_STATS,
    ) {
        let mut best_rd: i64 = i64::MAX;
        let mut best_eob: u16 = 0;
        let mut best_tx_type: TX_TYPE = DCT_DCT as TX_TYPE;
        let mut rate_cost: i32 = 0;
        let (
            orig_dqcoeff,
            mut best_dqcoeff,
            bd,
            predict_dc_level,
            coeff_opt_thresholds,
            use_tx_dom_dist,
            tx_dom_dist_thresh,
            rd_model,
            rdmult,
        ) = ops.with_x(|x| {
            let tp = &x.txfm_search_params;
            (
                x.plane[plane as usize].dqcoeff,
                x.dqcoeff_buf,
                x.e_mbd.bd,
                tp.predict_dc_level,
                tp.coeff_opt_thresholds,
                tp.use_transform_domain_distortion,
                tp.tx_domain_dist_threshold,
                x.rd_model,
                x.rdmult,
            )
        });
        let seg_id = ops.with_mi(|mi| mi.segment_id() as usize);
        *best_rd_stats = invalid_rd_stats();
        let initial_skip_trellis = i32::from(
            is_trellis_used(cfg.optimize_seg_arr[seg_id], DRY_RUN_NORMAL as RUN_TYPE) == 0,
        );
        let mut best_txb_ctx: u8 = 0;
        let mut txk_allowed: TX_TYPE = TX_TYPES as TX_TYPE;
        let mut txk_map: [i32; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
        let is_hbd = tx_q(ops, TxQuery::IsHbd) != 0;
        let dequant_shift = if is_hbd { bd - 5 } else { 3 };
        let (_, dq1) = ops.read_dequant(plane);
        let qstep = (dq1 as i32) >> dequant_shift;
        let txw = tx_size_wide[tx_size as usize];
        let txh = tx_size_high[tx_size as usize];
        let mut block_sse: i64 = 0;
        let mut block_mse_q8: u32 = 0;
        let mut dc_only_blk: i32 = 0;
        let predict_dc_block = predict_dc_level >= 1 && txw != 64 && txh != 64;
        let mut per_px_mean: i64 = i64::MAX;
        let mut is_border_block: i32 = 0;
        if cfg.do_border_pad {
            let (ret, _, _) = visible_dims(ops, plane, plane_bsize, blk_col, blk_row, txw, txh);
            is_border_block = ret;
            if is_border_block != 0 {
                ops.tx_ffi(TxFfi::SubtractTxb(
                    plane,
                    plane_bsize,
                    blk_col,
                    blk_row,
                    tx_size,
                    best_tx_type,
                    cfg.do_border_pad,
                ));
            }
        }
        if predict_dc_block {
            predict_dc_only_block(
                ops,
                plane,
                plane_bsize,
                tx_size,
                block,
                blk_row,
                blk_col,
                best_rd_stats,
                &mut block_sse,
                &mut block_mse_q8,
                &mut per_px_mean,
                &mut dc_only_blk,
            );
            if best_rd_stats.skip_txfm == 1 {
                if plane == 0 {
                    write_tx_type_map_at(ops, blk_row, blk_col, DCT_DCT as u8);
                }
                return;
            }
        } else {
            let TxFfiRes::DiffDist(sse, mse_q8) = ops.tx_ffi(TxFfi::PixelDiffDist(
                plane,
                blk_row,
                blk_col,
                plane_bsize,
                txsize_to_bsize[tx_size as usize],
                true,
            )) else {
                unreachable!()
            };
            block_sse = sse;
            block_mse_q8 = mse_q8;
            c_assert!(
                block_mse_q8 != u32::MAX,
                c"block_mse_q8 != UINT_MAX",
                c"upstream/aom/av1/encoder/tx_search.c",
                2128,
                c"search_tx_type"
            );
        }
        let allowed_tx_mask = if dc_only_blk != 0 || cfg.dct_only_palette_nonrd == 1 {
            1u16 << DCT_DCT
        } else {
            get_tx_mask(
                ops,
                cfg,
                plane,
                block,
                blk_row,
                blk_col,
                plane_bsize,
                tx_size,
                txb_ctx,
                ftxs_mode,
                ref_best_rd,
                &mut txk_allowed,
                &mut txk_map,
            )
        };
        let scfg = compute_search_tx_type_config(
            block_sse,
            block_mse_q8,
            is_hbd,
            bd,
            qstep,
            tx_size,
            dc_only_blk,
            initial_skip_trellis,
            coeff_opt_thresholds[0],
            use_tx_dom_dist,
            tx_dom_dist_thresh,
            rd_model,
            txk_allowed,
            allowed_tx_mask,
        );
        let block_sse = scfg.block_sse;
        let skip_trellis = scfg.skip_trellis;
        let mut txfm_param = ZERO_TXFM_PARAM;
        let mut quant_param = ZERO_QUANT_PARAM;
        let mut skip_trellis_based_on_satd = [0i32; 16];
        ops.tx_ffi(TxFfi::SetupXformQuant(
            tx_size,
            DCT_DCT as TX_TYPE,
            i32::from(skip_trellis == 0),
            quant_mode_for_skip_trellis(skip_trellis),
            cfg.quant_b_adapt,
            &mut txfm_param,
            &mut quant_param,
        ));
        let reduced_tx_set = cfg.reduced_tx_set_used;
        let high_energy_thresh = 128i64 * 128i64 * tx_size_2d[tx_size as usize] as i64;
        let is_high_energy = block_sse >= high_energy_thresh;
        for &tx_type_i32 in &txk_map {
            if tx_type_i32 == TX_TYPE_INVALID as i32
                || !check_bit_mask(allowed_tx_mask, tx_type_i32)
            {
                continue;
            }
            let tx_type_0 = tx_type_i32 as TX_TYPE;
            txfm_param.tx_type = tx_type_0;
            ops.tx_ffi(TxFfi::SetupQmatrix(
                plane,
                tx_size,
                tx_type_0,
                &mut quant_param,
                Some(seg_id as i32),
            ));
            if plane == 0 {
                write_tx_type_map_at(ops, blk_row, blk_col, tx_type_0 as u8);
            }
            let mut this_rd_stats = invalid_rd_stats();
            if is_border_block != 0 {
                ops.tx_ffi(TxFfi::SubtractTxb(
                    plane,
                    plane_bsize,
                    blk_col,
                    blk_row,
                    tx_size,
                    tx_type_0,
                    cfg.do_border_pad,
                ));
            }
            ops.tx_ffi(TxFfi::Xform(
                plane,
                block,
                blk_row,
                blk_col,
                plane_bsize,
                &mut txfm_param,
                (dc_only_blk != 0).then_some(per_px_mean),
            ));
            skip_trellis_based_on_satd[tx_type_0 as usize] = skip_trellis_opt_based_on_satd(
                ops,
                &mut quant_param,
                plane,
                block,
                tx_size,
                cfg.quant_b_adapt,
                qstep,
                coeff_opt_thresholds[1],
                skip_trellis,
                dc_only_blk,
            );
            ops.tx_ffi(TxFfi::Quant(
                plane,
                block,
                &mut txfm_param,
                &mut quant_param,
            ));
            if quant_param.use_optimize_b != 0 {
                ops.tx_ffi(TxFfi::OptimizeB(
                    plane,
                    block,
                    tx_size,
                    tx_type_0,
                    txb_ctx,
                    &mut rate_cost,
                    Some(lowest_rate_above(rdmult, best_rd)),
                ));
            } else {
                let TxFfiRes::I32(rc) = ops.tx_ffi(TxFfi::CostCoeffsTxb(
                    plane,
                    block,
                    tx_size,
                    tx_type_0,
                    txb_ctx,
                    reduced_tx_set,
                    false,
                )) else {
                    unreachable!()
                };
                rate_cost = rc;
            }
            if rdcost(rdmult, rate_cost, 0) > best_rd {
                continue;
            }
            let eob = read_eob(ops, plane, block) as u16;
            if eob == 0 {
                this_rd_stats.sse = block_sse;
                this_rd_stats.dist = block_sse;
            } else if dc_only_blk != 0 {
                this_rd_stats.sse = block_sse;
                this_rd_stats.dist = dist_block_px_domain(
                    ops,
                    plane,
                    plane_bsize,
                    block,
                    blk_row,
                    blk_col,
                    tx_size,
                    cfg.reduced_tx_set_used,
                );
            } else if scfg.use_transform_domain_distortion {
                let (d, s) = dist_block_tx_domain(ops, plane, block, tx_size, txfm_param.tx_type);
                this_rd_stats.dist = d;
                this_rd_stats.sse = s;
            } else {
                let mut sse_diff: i64 = i64::MAX;
                if tx_size as i32 == TX_64X64 as i32 || is_high_energy {
                    let (d, s) =
                        dist_block_tx_domain(ops, plane, block, tx_size, txfm_param.tx_type);
                    this_rd_stats.dist = d;
                    this_rd_stats.sse = s;
                    sse_diff = block_sse - this_rd_stats.sse;
                }
                if tx_size as i32 != TX_64X64 as i32
                    || !is_high_energy
                    || (sse_diff * 2) < this_rd_stats.sse
                {
                    let tx_domain_dist = this_rd_stats.dist;
                    this_rd_stats.dist = dist_block_px_domain(
                        ops,
                        plane,
                        plane_bsize,
                        block,
                        blk_row,
                        blk_col,
                        tx_size,
                        cfg.reduced_tx_set_used,
                    );
                    if is_high_energy && this_rd_stats.dist < tx_domain_dist {
                        this_rd_stats.dist = tx_domain_dist;
                    }
                } else {
                    c_assert!(
                        sse_diff < i64::MAX,
                        c"sse_diff < INT64_MAX",
                        c"upstream/aom/av1/encoder/tx_search.c",
                        2285,
                        c"search_tx_type"
                    );
                    this_rd_stats.dist += sse_diff;
                }
                this_rd_stats.sse = block_sse;
            }
            this_rd_stats.rate = rate_cost;
            let rd = rdcost(rdmult, this_rd_stats.rate, this_rd_stats.dist);
            if rd < best_rd {
                best_rd = rd;
                *best_rd_stats = this_rd_stats;
                best_tx_type = tx_type_0;
                best_txb_ctx = read_txb_ctx(ops, plane, block) as u8;
                best_eob = eob;
                ops.with_x(|x| {
                    ::core::mem::swap(&mut best_dqcoeff, &mut x.plane[plane as usize].dqcoeff)
                });
            }
            if should_early_break_tx_type(
                best_rd,
                ref_best_rd,
                cfg.tx_sf.adaptive_txb_search_level,
                cfg.tx_sf.tx_type_search.skip_tx_search,
                best_eob,
            ) {
                break;
            }
        }
        c_assert!(
            best_rd != i64::MAX,
            c"best_rd != INT64_MAX",
            c"upstream/aom/av1/encoder/tx_search.c",
            2364,
            c"search_tx_type"
        );
        best_rd_stats.skip_txfm = u8::from(best_eob == 0);
        if plane == 0 {
            ops.tx_ffi(TxFfi::UpdateTxkArray(
                blk_row,
                blk_col,
                tx_size,
                best_tx_type,
            ));
        }
        write_eob_ctx(ops, plane, block, Some(best_eob), Some(best_txb_ctx));
        let final_skip_trellis = skip_trellis_based_on_satd[best_tx_type as usize];
        ops.with_x(|x| x.plane[plane as usize].dqcoeff = best_dqcoeff);
        if scfg.calc_pixel_domain_distortion_final && best_eob != 0 {
            best_rd_stats.dist = dist_block_px_domain(
                ops,
                plane,
                plane_bsize,
                block,
                blk_row,
                blk_col,
                tx_size,
                cfg.reduced_tx_set_used,
            );
            best_rd_stats.sse = block_sse;
        }
        if is_border_block != 0 {
            ops.tx_ffi(TxFfi::SubtractTxb(
                plane,
                plane_bsize,
                blk_col,
                blk_row,
                tx_size,
                best_tx_type,
                cfg.do_border_pad,
            ));
        }
        recon_intra(
            ops,
            cfg,
            plane,
            block,
            blk_row,
            blk_col,
            plane_bsize,
            tx_size,
            txb_ctx,
            final_skip_trellis,
            best_tx_type,
            0,
            &mut rate_cost,
            best_eob,
        );
        ops.with_x(|x| x.plane[plane as usize].dqcoeff = orig_dqcoeff);
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn select_tx_block(
        ops: &mut impl TxSearchOps,
        cfg: &TxFrameCfg,
        blk_row: i32,
        blk_col: i32,
        block: i32,
        tx_size: TX_SIZE,
        depth: i32,
        plane_bsize: BLOCK_SIZE,
        ta: &mut [ENTROPY_CONTEXT; 32],
        tl: &mut [ENTROPY_CONTEXT; 32],
        tx_above: &mut [TXFM_CONTEXT; 32],
        tx_left: &mut [TXFM_CONTEXT; 32],
        rd_stats: &mut RD_STATS,
        prev_level_rd: i64,
        ref_best_rd: i64,
        is_cost_valid: &mut i32,
        ftxs_mode: FAST_TX_SEARCH_MODE,
        blk_idx: i32,
    ) {
        c_assert!(
            (tx_size as i32) < TX_SIZES_ALL as i32,
            c"tx_size < TX_SIZES_ALL",
            c"upstream/aom/av1/encoder/tx_search.c",
            2610,
            c"select_tx_block"
        );
        *rd_stats = init_rd_stats();
        if ref_best_rd < 0 {
            *is_cost_valid = 0;
            return;
        }
        let max_bh = tx_q(ops, TxQuery::MaxBlockHigh(plane_bsize, 0));
        let max_bw = tx_q(ops, TxQuery::MaxBlockWide(plane_bsize, 0));
        c_assert!(
            blk_row < max_bh && blk_col < max_bw,
            c"blk_row < max_block_high(xd, plane_bsize, 0) && blk_col < max_block_wide(xd, plane_bsize, 0)",
            c"upstream/aom/av1/encoder/tx_search.c",
            2619,
            c"select_tx_block"
        );
        let (mi_bsize, mi_inter, mi_seg_id, skip_mode, is_intrabc) = ops.with_mi(|mi| {
            (
                mi.bsize,
                mbmi_is_inter(mi),
                mi.segment_id() as usize,
                mi.skip_mode() != 0,
                mbmi_is_intrabc(mi),
            )
        });
        let TxFfiRes::I32(ctx) = ops.tx_ffi(TxFfi::TxfmPartCtxSlice(
            &tx_above[blk_col as usize..],
            &tx_left[blk_row as usize..],
            mi_bsize,
            tx_size,
        )) else {
            unreachable!()
        };
        let (mut try_no_split, mut try_split) = initial_select_tx_try_flags(
            tx_size,
            depth,
            cfg.txfm_cfg.enable_tx64,
            cfg.txfm_cfg.enable_rect_tx,
        );
        let mut no_split = super::TxCandidateInfo {
            rd: i64::MAX,
            txb_entropy_ctx: 0,
            tx_type: TX_TYPES as TX_TYPE,
        };
        if tx_size as i32 != TX_4X4 as i32
            && try_split == 1
            && try_no_split == 1
            && cfg.tx_sf.prune_tx_size_level > 0
        {
            let bw = tx_size_wide[tx_size as usize];
            let bh = tx_size_high[tx_size as usize];
            let (count, subblocks, subw, subh) =
                collect_subblock_sse_sums(ops, plane_bsize, blk_row, blk_col, bw, bh);
            let (dev_of_means, var_of_vars) =
                compute_blk_var_dev(&subblocks[..count], bw, bh, subw, subh);
            let (dq0, dq1) = ops.read_dequant(0);
            decide_tx_split_no_split(
                dev_of_means,
                var_of_vars,
                (dq0 as i32) >> 3,
                (dq1 as i32) >> 3,
                cfg.tx_sf.prune_tx_size_level,
                &mut try_no_split,
                &mut try_split,
            );
        }
        let (try_merge_part, rdmult, bd, is_lossless, part_cost_0, part_cost_1) = ops.with_x(|x| {
            (
                x.try_merge_partition,
                x.rdmult,
                x.e_mbd.bd,
                x.e_mbd.lossless[mi_seg_id] != 0,
                x.mode_costs.txfm_partition_cost[ctx as usize][0],
                x.mode_costs.txfm_partition_cost[ctx as usize][1],
            )
        });
        if cfg.skip_tx_no_split_var_based_partition != 0
            && try_merge_part != 0
            && try_split != 0
            && read_eob(ops, 0, block) != 0
        {
            try_no_split = 0;
        }
        if try_no_split != 0 {
            let txs_ctx = get_txsize_entropy_ctx(tx_size);
            let TxFfiRes::TxbCtx(txb_ctx) = ops.tx_ffi(TxFfi::GetTxbCtx(
                plane_bsize,
                tx_size,
                0,
                &ta[blk_col as usize..],
                &tl[blk_row as usize..],
            )) else {
                unreachable!()
            };
            let zero_blk_rate = ops.with_x(|x| {
                x.coeff_costs.coeff_costs[txs_ctx as usize][PLANE_TYPE_Y as usize].txb_skip_cost
                    [txb_ctx.txb_skip_ctx as usize][1]
            });
            rd_stats.zero_rate = zero_blk_rate;
            let index = av1_get_txb_size_index(plane_bsize, blk_row, blk_col) as usize;
            ops.with_mi(|mi| mi.inter_tx_size[index] = tx_size);
            c_assert!(
                mi_inter,
                c"is_inter_block(x->e_mbd.mi[0])",
                c"upstream/aom/av1/encoder/tx_search.c",
                2401,
                c"tx_type_rd"
            );
            let mut this_rd_stats = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            search_tx_type(
                ops,
                cfg,
                0,
                block,
                blk_row,
                blk_col,
                plane_bsize,
                tx_size,
                &txb_ctx,
                ftxs_mode,
                ref_best_rd,
                &mut this_rd_stats,
            );
            merge_rd_stats(rd_stats, &this_rd_stats);
            let (pick_skip_txfm, no_split_rd) = finalize_tx_block_no_split(
                rd_stats,
                zero_blk_rate,
                rdmult,
                is_lossless,
                tx_size,
                depth,
                part_cost_0,
            );
            if pick_skip_txfm {
                write_eob_ctx(ops, 0, block, Some(0), None);
                ops.tx_ffi(TxFfi::UpdateTxkArray(
                    blk_row,
                    blk_col,
                    tx_size,
                    DCT_DCT as TX_TYPE,
                ));
            }
            no_split.rd = no_split_rd;
            no_split.txb_entropy_ctx = read_txb_ctx(ops, 0, block);
            no_split.tx_type = read_tx_type_map_at(ops, blk_row, blk_col) as TX_TYPE;

            let prune_lvl = cfg.tx_sf.prune_inter_tx_split_rd_eval_lvl;
            ops.with_x(|x| {
                push_inter_block_tx_no_split_rd(
                    &mut x.top_inter_tx_no_split_rd,
                    skip_mode,
                    is_intrabc,
                    no_split.rd,
                    blk_idx,
                    prune_lvl,
                );
            });
            let (invalidate, disable_split) = evaluate_no_split_adaptive_pruning(
                no_split.rd,
                ref_best_rd,
                prev_level_rd,
                cfg.tx_sf.adaptive_txb_search_level,
            );
            if invalidate {
                *is_cost_valid = 0;
                return;
            }
            if disable_split {
                try_split = 0;
            }
            if cfg.tx_sf.txb_split_cap != 0 && read_eob(ops, 0, block) == 0 {
                try_split = 0;
            }
            let prune_split = ops.with_x(|x| {
                prune_tx_split_eval_using_no_split_rd(
                    &x.top_inter_tx_no_split_rd,
                    skip_mode,
                    is_intrabc,
                    no_split.rd,
                    blk_idx,
                    prune_lvl,
                )
            });
            if prune_split {
                try_split = 0;
            }
        }
        if bd == 8 && try_split != 0 && !(ref_best_rd == i64::MAX && no_split.rd == i64::MAX) {
            let threshold = cfg.tx_sf.tx_type_search.ml_tx_split_thresh;
            if threshold >= 0 {
                let bw = tx_size_wide[tx_size as usize];
                let bh = tx_size_high[tx_size as usize];
                let mut features = Aligned32([0.0f32; 64]);
                let (count, subblocks, subw, subh) =
                    collect_subblock_sse_sums(ops, plane_bsize, blk_row, blk_col, bw, bh);
                compute_mean_dev_features(&subblocks[..count], bw, bh, subw, subh, &mut features.0);
                let split_score = ops
                    .nn_predict_split(Some(tx_size), &features.0)
                    .map_or(-1, clamp_ml_tx_split_score);
                if split_score < -threshold {
                    try_split = 0;
                }
            }
        }
        let mut split_rd_stats = RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: i64::MAX,
            sse: 0,
            skip_txfm: 0,
        };
        if try_split != 0 {
            c_assert!(
                (tx_size as i32) < TX_SIZES_ALL as i32,
                c"tx_size < TX_SIZES_ALL",
                c"upstream/aom/av1/encoder/tx_search.c",
                2463,
                c"try_tx_block_split"
            );
            let geom = split_tx_block_geometry(tx_size);
            split_rd_stats = init_rd_stats();
            split_rd_stats.rate = part_cost_1;
            let split_ref_best_rd = no_split.rd.min(ref_best_rd);
            let mut sub_block = block;
            let mut sub_blk_idx: i32 = 0;
            let mut r: i32 = 0;
            'split_loop: while r < geom.txb_height {
                let offsetr = blk_row + r;
                if offsetr >= max_bh {
                    break;
                }
                let mut c: i32 = 0;
                while c < geom.txb_width {
                    c_assert!(
                        sub_blk_idx < 4,
                        c"blk_idx < 4",
                        c"upstream/aom/av1/encoder/tx_search.c",
                        2484,
                        c"try_tx_block_split"
                    );
                    let offsetc = blk_col + c;
                    if offsetc < max_bw {
                        let mut this_rd_stats = RD_STATS {
                            rate: 0,
                            zero_rate: 0,
                            dist: 0,
                            rdcost: 0,
                            sse: 0,
                            skip_txfm: 0,
                        };
                        let mut this_cost_valid: i32 = 1;
                        select_tx_block(
                            ops,
                            cfg,
                            offsetr,
                            offsetc,
                            sub_block,
                            geom.sub_txs,
                            depth + 1,
                            plane_bsize,
                            ta,
                            tl,
                            tx_above,
                            tx_left,
                            &mut this_rd_stats,
                            no_split.rd / geom.nblks as i64,
                            split_ref_best_rd - split_rd_stats.rdcost,
                            &mut this_cost_valid,
                            ftxs_mode,
                            -1,
                        );
                        if this_cost_valid == 0 {
                            split_rd_stats.rdcost = i64::MAX;
                            break 'split_loop;
                        }
                        merge_rd_stats(&mut split_rd_stats, &this_rd_stats);
                        split_rd_stats.rdcost =
                            rdcost(rdmult, split_rd_stats.rate, split_rd_stats.dist);
                        if split_rd_stats.rdcost > split_ref_best_rd {
                            split_rd_stats.rdcost = i64::MAX;
                            break 'split_loop;
                        }
                        sub_block += geom.sub_step;
                    }
                    c += geom.sub_txb_width;
                    sub_blk_idx += 1;
                }
                r += geom.sub_txb_height;
            }
        }
        if no_split.rd < split_rd_stats.rdcost {
            write_eob_ctx(ops, 0, block, None, Some(no_split.txb_entropy_ctx as u8));
            ops.tx_ffi(TxFfi::SetTxbContext(
                0,
                block,
                tx_size,
                &mut ta[blk_col as usize..],
                &mut tl[blk_row as usize..],
            ));
            ops.tx_ffi(TxFfi::TxfmPartUpdateSlice(
                &mut tx_above[blk_col as usize..],
                &mut tx_left[blk_row as usize..],
                tx_size,
            ));
            ops.with_mi(|mi| {
                for idy in 0..tx_size_high_unit[tx_size as usize] {
                    for idx in 0..tx_size_wide_unit[tx_size as usize] {
                        let index =
                            av1_get_txb_size_index(plane_bsize, blk_row + idy, blk_col + idx);
                        mi.inter_tx_size[index as usize] = tx_size;
                    }
                }
                mi.tx_size = tx_size;
            });
            ops.tx_ffi(TxFfi::UpdateTxkArray(
                blk_row,
                blk_col,
                tx_size,
                no_split.tx_type,
            ));
        } else {
            *rd_stats = split_rd_stats;
            if split_rd_stats.rdcost == i64::MAX {
                *is_cost_valid = 0;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn uniform_txfm_yrd(
        ops: &mut impl TxSearchOps,
        cfg: &TxFrameCfg,
        rd_stats: &mut RD_STATS,
        ref_best_rd: i64,
        bs: BLOCK_SIZE,
        tx_size: TX_SIZE,
        ftxs_mode: FAST_TX_SEARCH_MODE,
    ) -> i64 {
        c_assert!(
            is_rect_tx(tx_size) == 0 || is_rect_tx_allowed_bsize(bs) != 0,
            c"IMPLIES(is_rect_tx(tx_size), is_rect_tx_allowed_bsize(bs))",
            c"upstream/aom/av1/encoder/tx_search.c",
            2912,
            c"uniform_txfm_yrd"
        );
        let (is_inter, mi_bsize, seg_id) =
            ops.with_mi(|mi| (mbmi_is_inter(mi), mi.bsize, mi.segment_id() as usize));
        let tx_mode_st = ops.with_x(|x| x.txfm_search_params.tx_mode_search_type);
        let tx_select =
            tx_mode_st as i32 == TX_MODE_SELECT as i32 && block_signals_txsize(mi_bsize) != 0;
        let tx_size_rate = if tx_select {
            if is_inter {
                let ctx = tx_q(ops, TxQuery::TxfmPartCtxXd(mi_bsize, tx_size)) as usize;
                ops.with_x(|x| x.mode_costs.txfm_partition_cost[ctx][0])
            } else {
                tx_q(ops, TxQuery::TxSizeCost(bs, tx_size))
            }
        } else {
            0
        };
        let skip_ctx = tx_q(ops, TxQuery::SkipTxfmCtx) as usize;
        let (no_skip_rate, skip_rate, rdmult, is_lossless) = ops.with_x(|x| {
            (
                x.mode_costs.skip_txfm_cost[skip_ctx][0],
                x.mode_costs.skip_txfm_cost[skip_ctx][1],
                x.rdmult,
                x.e_mbd.lossless[seg_id] != 0,
            )
        });
        let skip_txfm_rd = if is_inter {
            rdcost(rdmult, skip_rate, 0)
        } else {
            i64::MAX
        };
        let no_this_rd = rdcost(rdmult, no_skip_rate + tx_size_rate, 0);
        ops.with_mi(|mi| mi.tx_size = tx_size);
        txfm_rd_in_plane(
            ops,
            cfg,
            rd_stats,
            ref_best_rd,
            no_this_rd.min(skip_txfm_rd),
            AOM_PLANE_Y,
            bs,
            tx_size,
            ftxs_mode,
        );
        finalize_uniform_txfm_yrd(
            rd_stats,
            is_inter,
            is_lossless,
            rdmult,
            no_skip_rate,
            skip_rate,
            tx_size_rate,
        )
    }

    #[inline]
    fn choose_tx_size_type_from_rd(
        ops: &mut impl TxSearchOps,
        cfg: &TxFrameCfg,
        rd_stats: &mut RD_STATS,
        ref_best_rd: i64,
        bs: BLOCK_SIZE,
    ) {
        *rd_stats = invalid_rd_stats();
        let is_inter = i32::from(ops.with_mi(|mi| mbmi_is_inter(mi)));
        let (tx_mode_st, tx_size_sm) = ops.with_x(|x| {
            (
                x.txfm_search_params.tx_mode_search_type,
                x.txfm_search_params.tx_size_search_method,
            )
        });
        let max_rect_tx_size = max_txsize_rect_lookup[bs as usize];
        let (start_tx, init_depth) = if tx_mode_st as i32 == TX_MODE_SELECT as i32 {
            let mut st = max_rect_tx_size;
            let depth = get_search_init_depth(
                mi_size_wide[bs as usize] as i32,
                mi_size_high[bs as usize] as i32,
                is_inter,
                &cfg.tx_sf,
                tx_size_sm as i32,
            );
            if depth == MAX_TX_DEPTH
                && !cfg.txfm_cfg.enable_tx64
                && txsize_sqr_up_map[st as usize] as i32 == TX_64X64 as i32
            {
                st = sub_tx_size_map[st as usize];
            }
            (st, depth)
        } else {
            (tx_size_from_tx_mode(bs, tx_mode_st), MAX_TX_DEPTH)
        };
        let mut best_txk_type_map = [0u8; 1024];
        let mut best_tx_size = max_rect_tx_size;
        let mut best_rd: i64 = i64::MAX;
        let num_blks = bsize_to_num_blk(bs) as usize;
        ops.with_x(|x| x.rd_model = FULL_TXFM_RD as TXFM_RD_MODEL);
        let mut rd = [i64::MAX; 3];
        let mut tx_size = start_tx;
        let mut depth = init_depth;
        while depth <= MAX_TX_DEPTH {
            if !should_skip_uniform_tx_size(
                tx_size,
                cfg.txfm_cfg.enable_tx64,
                cfg.txfm_cfg.enable_rect_tx,
            ) {
                let nn_prune = ops.with_x(|x| x.txfm_search_params.nn_prune_depths_for_intra_tx);
                if nn_prune as i32 == TX_PRUNE_SPLIT as i32 {
                    break;
                }
                ops.with_x(|x| {
                    x.txfm_search_params.enable_nn_prune_intra_tx_depths =
                        cfg.tx_sf.prune_intra_tx_depths_using_nn && tx_size == start_tx;
                });
                let mut this_rd_stats = RD_STATS {
                    rate: 0,
                    zero_rate: 0,
                    dist: 0,
                    rdcost: 0,
                    sse: 0,
                    skip_txfm: 0,
                };
                let rd_thresh = if cfg.tx_sf.use_rd_based_breakout_for_intra_tx_search {
                    ref_best_rd.min(best_rd)
                } else {
                    ref_best_rd
                };
                rd[depth as usize] = uniform_txfm_yrd(
                    ops,
                    cfg,
                    &mut this_rd_stats,
                    rd_thresh,
                    bs,
                    tx_size,
                    FTXS_NONE as FAST_TX_SEARCH_MODE,
                );
                if rd[depth as usize] < best_rd {
                    ops.with_tx_type_map(num_blks, |m, _| {
                        best_txk_type_map[..num_blks].copy_from_slice(m);
                    });
                    best_tx_size = tx_size;
                    best_rd = rd[depth as usize];
                    *rd_stats = this_rd_stats;
                }
                if tx_size as i32 == TX_4X4 as i32 {
                    break;
                }
                let src_var = ops.with_x(|x| x.source_variance);
                if should_break_intra_tx_depth(depth, init_depth, src_var, &rd) {
                    break;
                }
            }
            depth += 1;
            tx_size = sub_tx_size_map[tx_size as usize];
        }
        if rd_stats.rate != i32::MAX {
            ops.with_mi(|mi| mi.tx_size = best_tx_size);
            ops.with_tx_type_map(num_blks, |m, _| {
                m.copy_from_slice(&best_txk_type_map[..num_blks]);
            });
        }
        ops.with_x(|x| {
            x.txfm_search_params.enable_nn_prune_intra_tx_depths = false;
            x.txfm_search_params.nn_prune_depths_for_intra_tx = TX_PRUNE_NONE as TX_PRUNE_TYPE;
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn block_rd_txfm_core(
        ops: &mut impl TxSearchOps,
        args: &mut super::rdcost_block_args,
        plane: i32,
        block: i32,
        blk_row: i32,
        blk_col: i32,
        plane_bsize: BLOCK_SIZE,
        tx_size: TX_SIZE,
    ) {
        if args.exit_early != 0 {
            args.incomplete_exit = 1;
            return;
        }
        let cfg = ops.read_frame_cfg();
        let (is_inter, seg_id) = ops.with_mi(|mi| (mbmi_is_inter(mi), mi.segment_id() as usize));
        let mut this_rd_stats = init_rd_stats();
        if !is_inter {
            ops.tx_ffi(TxFfi::PredictIntra(plane, blk_col, blk_row, tx_size));
            ops.tx_ffi(TxFfi::SubtractTxb(
                plane,
                plane_bsize,
                blk_col,
                blk_row,
                tx_size,
                DCT_DCT as TX_TYPE,
                false,
            ));
            let (en_nn, is_ll, bd, qindex, src_var) = ops.with_x(|x| {
                (
                    x.txfm_search_params.enable_nn_prune_intra_tx_depths,
                    x.e_mbd.lossless[seg_id] != 0,
                    x.e_mbd.bd,
                    x.qindex,
                    x.source_variance,
                )
            });
            if en_nn {
                if !is_ll
                    && txsize_to_bsize[tx_size as usize] as i32 == plane_bsize as i32
                    && bd == 8
                    && tx_size as i32 == TX_8X8 as i32
                {
                    let mut features = Aligned32([0.0f32; 14]);
                    let bw = tx_size_wide[tx_size as usize];
                    let bh = tx_size_high[tx_size as usize];
                    let (count, subblocks, subw, subh) =
                        collect_subblock_sse_sums(ops, plane_bsize, blk_row, blk_col, bw, bh);
                    let fidx = compute_mean_dev_features(
                        &subblocks[..count],
                        bw,
                        bh,
                        subw,
                        subh,
                        &mut features.0,
                    );
                    let dc_q =
                        av1_dc_quant_QTX(qindex, 0, bd as aom_bit_depth_t) as i32 >> (bd - 8);
                    finalize_intra_tx_split_features(&mut features.0, fidx, src_var, dc_q);
                    if let Some(score) = ops.nn_predict_split(None, &features.0) {
                        if let Some(prune_type) = classify_intra_tx_depth_prune(score) {
                            ops.with_x(|x| {
                                x.txfm_search_params.nn_prune_depths_for_intra_tx = prune_type;
                            });
                        }
                    }
                }
                if ops.with_x(|x| x.txfm_search_params.nn_prune_depths_for_intra_tx) as i32
                    == TX_PRUNE_LARGEST as i32
                {
                    args.rd_stats = invalid_rd_stats();
                    args.exit_early = 1;
                    return;
                }
            }
        }
        let TxFfiRes::TxbCtx(txb_ctx) = ops.tx_ffi(TxFfi::GetTxbCtx(
            plane_bsize,
            tx_size,
            plane,
            &args.t_above[blk_col as usize..],
            &args.t_left[blk_row as usize..],
        )) else {
            unreachable!()
        };
        search_tx_type(
            ops,
            &cfg,
            plane,
            block,
            blk_row,
            blk_col,
            plane_bsize,
            tx_size,
            &txb_ctx,
            args.ftxs_mode,
            args.best_rd - args.current_rd,
            &mut this_rd_stats,
        );
        let (store_y, rdmult) = ops.with_x(|x| (x.e_mbd.cfl.store_y, x.rdmult));
        if plane == AOM_PLANE_Y && store_y != 0 {
            c_assert!(
                !is_inter || (plane_bsize as i32) < BLOCK_8X8 as i32,
                c"!is_inter || plane_bsize < BLOCK_8X8",
                c"upstream/aom/av1/encoder/tx_search.c",
                3113,
                c"block_rd_txfm"
            );
            ops.tx_ffi(TxFfi::CflStoreTx(blk_row, blk_col, tx_size, plane_bsize));
        }
        ops.tx_ffi(TxFfi::SetTxbContext(
            plane,
            block,
            tx_size,
            &mut args.t_above[blk_col as usize..],
            &mut args.t_left[blk_row as usize..],
        ));
        let eob_zero = read_eob(ops, plane, block) == 0;
        let rd = compute_block_rd_contribution(&mut this_rd_stats, is_inter, eob_zero, rdmult);
        merge_rd_stats(&mut args.rd_stats, &this_rd_stats);
        args.current_rd += rd;
        if args.current_rd > args.best_rd {
            args.exit_early = 1;
        }
    }

    pub(super) fn estimate_txfm_yrd_core(
        ops: &mut impl TxSearchOps,
        rd_stats: &mut RD_STATS,
        ref_best_rd: i64,
        bs: BLOCK_SIZE,
        tx_size: TX_SIZE,
    ) -> i64 {
        let cfg = ops.read_frame_cfg();
        let (is_inter, mi_bsize, seg_id) =
            ops.with_mi(|mi| (mbmi_is_inter(mi), mi.bsize, mi.segment_id() as usize));
        let tx_mode_st = ops.with_x(|x| x.txfm_search_params.tx_mode_search_type);
        let tx_select =
            tx_mode_st as i32 == TX_MODE_SELECT as i32 && block_signals_txsize(mi_bsize) != 0;
        let tx_size_rate = if tx_select {
            let ctx = tx_q(ops, TxQuery::TxfmPartCtxXd(mi_bsize, tx_size)) as usize;
            ops.with_x(|x| x.mode_costs.txfm_partition_cost[ctx][0])
        } else {
            0
        };
        let skip_ctx = tx_q(ops, TxQuery::SkipTxfmCtx) as usize;
        let (no_skip_rate, skip_rate, rdmult, is_lossless) = ops.with_x(|x| {
            (
                x.mode_costs.skip_txfm_cost[skip_ctx][0],
                x.mode_costs.skip_txfm_cost[skip_ctx][1],
                x.rdmult,
                x.e_mbd.lossless[seg_id] != 0,
            )
        });
        let skip_txfm_rd = rdcost(rdmult, skip_rate, 0);
        let no_this_rd = rdcost(rdmult, no_skip_rate + tx_size_rate, 0);
        ops.with_mi(|mi| mi.tx_size = tx_size);
        let txw_unit = tx_size_wide_unit[tx_size as usize];
        let txh_unit = tx_size_high_unit[tx_size as usize];
        let step = txw_unit * txh_unit;
        let max_blocks_wide = tx_q(ops, TxQuery::MaxBlockWide(bs, 0));
        let max_blocks_high = tx_q(ops, TxQuery::MaxBlockHigh(bs, 0));
        let (mut t_above, mut t_left) = ([0 as ENTROPY_CONTEXT; 32], [0 as ENTROPY_CONTEXT; 32]);
        let mut acc_rd_stats = init_rd_stats();
        let mut current_rd = no_this_rd.min(skip_txfm_rd);
        let (mut exit_early, mut incomplete_exit) = (false, false);
        ops.tx_ffi(TxFfi::GetEntropyContexts(bs, 0, &mut t_above, &mut t_left));
        let (mut i, mut blk_row) = (0i32, 0i32);
        while blk_row < max_blocks_high && !incomplete_exit {
            let mut blk_col: i32 = 0;
            while blk_col < max_blocks_wide {
                let mut this_rd_stats = init_rd_stats();
                if exit_early {
                    incomplete_exit = true;
                    break;
                }
                let TxFfiRes::TxbCtx(txb_ctx) = ops.tx_ffi(TxFfi::GetTxbCtx(
                    bs,
                    tx_size,
                    0,
                    &t_above[blk_col as usize..],
                    &t_left[blk_row as usize..],
                )) else {
                    unreachable!()
                };
                let mut txfm_param = ZERO_TXFM_PARAM;
                let mut quant_param = ZERO_QUANT_PARAM;
                ops.tx_ffi(TxFfi::SetupXformQuant(
                    tx_size,
                    DCT_DCT as TX_TYPE,
                    0,
                    AV1_XFORM_QUANT_B as i32,
                    0,
                    &mut txfm_param,
                    &mut quant_param,
                ));
                ops.tx_ffi(TxFfi::SubtractTxb(
                    PLANE_TYPE_Y as i32,
                    bs,
                    blk_col,
                    blk_row,
                    tx_size,
                    DCT_DCT as TX_TYPE,
                    cfg.do_border_pad,
                ));
                ops.tx_ffi(TxFfi::Xform(
                    0,
                    i,
                    blk_row,
                    blk_col,
                    bs,
                    &mut txfm_param,
                    None,
                ));
                ops.tx_ffi(TxFfi::Quant(0, i, &mut txfm_param, &mut quant_param));
                let TxFfiRes::I32(rc) = ops.tx_ffi(TxFfi::CostCoeffsTxb(
                    0,
                    i,
                    tx_size,
                    txfm_param.tx_type,
                    &txb_ctx,
                    0,
                    false,
                )) else {
                    unreachable!()
                };
                this_rd_stats.rate = rc;
                let (d, s) = dist_block_tx_domain(ops, 0, i, tx_size, txfm_param.tx_type);
                this_rd_stats.dist = d;
                this_rd_stats.sse = s;
                let eob_zero = read_eob(ops, 0, i) == 0;
                let blk_rd =
                    compute_block_rd_contribution(&mut this_rd_stats, true, eob_zero, rdmult);
                merge_rd_stats(&mut acc_rd_stats, &this_rd_stats);
                current_rd += blk_rd;
                if current_rd > ref_best_rd {
                    exit_early = true;
                    break;
                }
                ops.tx_ffi(TxFfi::SetTxbContext(
                    0,
                    i,
                    tx_size,
                    &mut t_above[blk_col as usize..],
                    &mut t_left[blk_row as usize..],
                ));
                i += step;
                blk_col += txw_unit;
            }
            blk_row += txh_unit;
        }
        if incomplete_exit {
            acc_rd_stats = invalid_rd_stats();
        }
        let rd = finalize_uniform_txfm_yrd(
            &mut acc_rd_stats,
            is_inter,
            is_lossless,
            rdmult,
            no_skip_rate,
            skip_rate,
            tx_size_rate,
        );
        *rd_stats = acc_rd_stats;
        rd
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn tx_block_yrd(
        ops: &mut impl TxSearchOps,
        cfg: &TxFrameCfg,
        blk_row: i32,
        blk_col: i32,
        mut block: i32,
        tx_size: TX_SIZE,
        plane_bsize: BLOCK_SIZE,
        depth: i32,
        above_ctx: &mut [ENTROPY_CONTEXT; 32],
        left_ctx: &mut [ENTROPY_CONTEXT; 32],
        tx_above: &mut [TXFM_CONTEXT; 32],
        tx_left: &mut [TXFM_CONTEXT; 32],
        ref_best_rd: i64,
        rd_stats: &mut RD_STATS,
        ftxs_mode: FAST_TX_SEARCH_MODE,
    ) {
        c_assert!(
            (tx_size as i32) < TX_SIZES_ALL as i32,
            c"tx_size < TX_SIZES_ALL",
            c"upstream/aom/av1/encoder/tx_search.c",
            3279,
            c"tx_block_yrd"
        );
        let (is_inter, mi_bsize, plane_tx_size) = ops.with_mi(|mi| {
            (
                mbmi_is_inter(mi),
                mi.bsize,
                mi.inter_tx_size[av1_get_txb_size_index(plane_bsize, blk_row, blk_col) as usize],
            )
        });
        c_assert!(
            is_inter,
            c"is_inter_block(mbmi)",
            c"upstream/aom/av1/encoder/tx_search.c",
            3282,
            c"tx_block_yrd"
        );
        let max_blocks_high = tx_q(ops, TxQuery::MaxBlockHigh(plane_bsize, 0));
        let max_blocks_wide = tx_q(ops, TxQuery::MaxBlockWide(plane_bsize, 0));
        if blk_row >= max_blocks_high || blk_col >= max_blocks_wide {
            return;
        }
        let TxFfiRes::I32(ctx) = ops.tx_ffi(TxFfi::TxfmPartCtxSlice(
            &tx_above[blk_col as usize..],
            &tx_left[blk_row as usize..],
            mi_bsize,
            tx_size,
        )) else {
            unreachable!()
        };
        let (rdmult, part_cost_0, part_cost_1) = ops.with_x(|x| {
            (
                x.rdmult,
                x.mode_costs.txfm_partition_cost[ctx as usize][0],
                x.mode_costs.txfm_partition_cost[ctx as usize][1],
            )
        });
        *rd_stats = init_rd_stats();
        if tx_size == plane_tx_size {
            let txs_ctx = get_txsize_entropy_ctx(tx_size);
            let TxFfiRes::TxbCtx(txb_ctx) = ops.tx_ffi(TxFfi::GetTxbCtx(
                plane_bsize,
                tx_size,
                0,
                &above_ctx[blk_col as usize..],
                &left_ctx[blk_row as usize..],
            )) else {
                unreachable!()
            };
            let zero_blk_rate = ops.with_x(|x| {
                x.coeff_costs.coeff_costs[txs_ctx as usize][get_plane_type(0) as usize]
                    .txb_skip_cost[txb_ctx.txb_skip_ctx as usize][1]
            });
            rd_stats.zero_rate = zero_blk_rate;
            let mut this_rd_stats = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            search_tx_type(
                ops,
                cfg,
                0,
                block,
                blk_row,
                blk_col,
                plane_bsize,
                tx_size,
                &txb_ctx,
                ftxs_mode,
                ref_best_rd,
                &mut this_rd_stats,
            );
            merge_rd_stats(rd_stats, &this_rd_stats);
            if finalize_inter_leaf_tx_block(
                rd_stats,
                zero_blk_rate,
                rdmult,
                tx_size,
                depth,
                part_cost_0,
            ) {
                write_eob_ctx(ops, 0, block, Some(0), Some(0));
                ops.tx_ffi(TxFfi::UpdateTxkArray(
                    blk_row,
                    blk_col,
                    tx_size,
                    DCT_DCT as TX_TYPE,
                ));
            }
            ops.tx_ffi(TxFfi::SetTxbContext(
                0,
                block,
                tx_size,
                &mut above_ctx[blk_col as usize..],
                &mut left_ctx[blk_row as usize..],
            ));
            ops.tx_ffi(TxFfi::TxfmPartUpdateSlice(
                &mut tx_above[blk_col as usize..],
                &mut tx_left[blk_row as usize..],
                tx_size,
            ));
        } else {
            let sub_txs = sub_tx_size_map[tx_size as usize];
            let txb_width = tx_size_wide_unit[sub_txs as usize];
            let txb_height = tx_size_high_unit[sub_txs as usize];
            let step = txb_height * txb_width;
            let row_end = tx_size_high_unit[tx_size as usize].min(max_blocks_high - blk_row);
            let col_end = tx_size_wide_unit[tx_size as usize].min(max_blocks_wide - blk_col);
            let mut this_rd: i64 = 0;
            c_assert!(
                txb_width > 0 && txb_height > 0,
                c"txb_width > 0 && txb_height > 0",
                c"upstream/aom/av1/encoder/tx_search.c",
                3335,
                c"tx_block_yrd"
            );
            let mut row: i32 = 0;
            while row < row_end {
                let offsetr = blk_row + row;
                let mut col: i32 = 0;
                while col < col_end {
                    let offsetc = blk_col + col;
                    let mut pn_rd_stats = init_rd_stats();
                    tx_block_yrd(
                        ops,
                        cfg,
                        offsetr,
                        offsetc,
                        block,
                        sub_txs,
                        plane_bsize,
                        depth + 1,
                        above_ctx,
                        left_ctx,
                        tx_above,
                        tx_left,
                        ref_best_rd - this_rd,
                        &mut pn_rd_stats,
                        ftxs_mode,
                    );
                    if pn_rd_stats.rate == i32::MAX {
                        *rd_stats = invalid_rd_stats();
                        return;
                    }
                    merge_rd_stats(rd_stats, &pn_rd_stats);
                    this_rd += rdcost(rdmult, pn_rd_stats.rate, pn_rd_stats.dist);
                    block += step;
                    col += txb_width;
                }
                row += txb_height;
            }
            if tx_size as i32 > TX_4X4 as i32 && depth < MAX_VARTX_DEPTH {
                rd_stats.rate += part_cost_1;
            }
        }
    }

    fn select_tx_size_and_type(
        ops: &mut impl TxSearchOps,
        cfg: &TxFrameCfg,
        rd_stats: &mut RD_STATS,
        bsize: BLOCK_SIZE,
        ref_best_rd: i64,
    ) -> i64 {
        let (is_inter, seg_id) = ops.with_mi(|mi| (mbmi_is_inter(mi), mi.segment_id() as usize));
        c_assert!(
            is_inter,
            c"is_inter_block(xd->mi[0])",
            c"upstream/aom/av1/encoder/tx_search.c",
            3444,
            c"select_tx_size_and_type"
        );
        c_assert!(
            (bsize as i32) < BLOCK_SIZES_ALL as i32,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/tx_search.c",
            3445,
            c"select_tx_size_and_type"
        );
        let (tx_size_sm, rdmult, is_lossless) = ops.with_x(|x| {
            (
                x.txfm_search_params.tx_size_search_method,
                x.rdmult,
                x.e_mbd.lossless[seg_id] != 0,
            )
        });
        let fast_tx_search = tx_size_sm as i32 > USE_FULL_RD as i32;
        let Some(rd_thresh) = compute_select_tx_rd_thresh(ref_best_rd, fast_tx_search) else {
            *rd_stats = invalid_rd_stats();
            return i64::MAX;
        };
        let ftxs_mode = if fast_tx_search {
            FTXS_DCT_AND_1D_DCT_ONLY as FAST_TX_SEARCH_MODE
        } else {
            FTXS_NONE as FAST_TX_SEARCH_MODE
        };
        let mi_width = mi_size_wide[bsize as usize] as i32;
        let mi_height = mi_size_high[bsize as usize] as i32;
        let (mut ctxa, mut ctxl) = ([0 as ENTROPY_CONTEXT; 32], [0 as ENTROPY_CONTEXT; 32]);
        let (mut tx_above, mut tx_left) = ([0 as TXFM_CONTEXT; 32], [0 as TXFM_CONTEXT; 32]);
        ops.tx_ffi(TxFfi::GetEntropyContexts(bsize, 0, &mut ctxa, &mut ctxl));
        ops.tx_ffi(TxFfi::CopyTxfmCtxs(
            &mut tx_above,
            &mut tx_left,
            mi_width as usize,
            mi_height as usize,
        ));
        let init_depth =
            get_search_init_depth(mi_width, mi_height, 1, &cfg.tx_sf, tx_size_sm as i32);
        let max_tx_size = max_txsize_rect_lookup[bsize as usize];
        let bh = tx_size_high_unit[max_tx_size as usize];
        let bw = tx_size_wide_unit[max_tx_size as usize];
        let step = bw * bh;
        let skip_ctx = tx_q(ops, TxQuery::SkipTxfmCtx) as usize;
        let (no_skip_cost, skip_cost) = ops.with_x(|x| {
            (
                x.mode_costs.skip_txfm_cost[skip_ctx][0],
                x.mode_costs.skip_txfm_cost[skip_ctx][1],
            )
        });
        let mut skip_txfm_rd = rdcost(rdmult, skip_cost, 0);
        let mut no_skip_txfm_rd = rdcost(rdmult, no_skip_cost, 0);
        let (mut block, mut blk_idx) = (0i32, 0i32);
        *rd_stats = init_rd_stats();
        let max_h = tx_q(ops, TxQuery::MaxBlockHigh(bsize, 0));
        let max_w = tx_q(ops, TxQuery::MaxBlockWide(bsize, 0));
        let mut idy: i32 = 0;
        while idy < max_h {
            let mut idx: i32 = 0;
            while idx < max_w {
                let best_rd_sofar = if rd_thresh == i64::MAX {
                    i64::MAX
                } else {
                    rd_thresh - skip_txfm_rd.min(no_skip_txfm_rd)
                };
                let mut is_cost_valid: i32 = 1;
                let mut pn_rd_stats = RD_STATS {
                    rate: 0,
                    zero_rate: 0,
                    dist: 0,
                    rdcost: 0,
                    sse: 0,
                    skip_txfm: 0,
                };
                select_tx_block(
                    ops,
                    cfg,
                    idy,
                    idx,
                    block,
                    max_tx_size,
                    init_depth,
                    bsize,
                    &mut ctxa,
                    &mut ctxl,
                    &mut tx_above,
                    &mut tx_left,
                    &mut pn_rd_stats,
                    i64::MAX,
                    best_rd_sofar,
                    &mut is_cost_valid,
                    ftxs_mode,
                    blk_idx,
                );
                blk_idx += 1;
                if is_cost_valid == 0 || pn_rd_stats.rate == i32::MAX {
                    *rd_stats = invalid_rd_stats();
                    return i64::MAX;
                }
                merge_rd_stats(rd_stats, &pn_rd_stats);
                skip_txfm_rd = rdcost(rdmult, skip_cost, rd_stats.sse);
                no_skip_txfm_rd = rdcost(rdmult, rd_stats.rate + no_skip_cost, rd_stats.dist);
                block += step;
                idx += bw;
            }
            idy += bh;
        }
        if rd_stats.rate == i32::MAX {
            return i64::MAX;
        }
        rd_stats.skip_txfm = u8::from(skip_txfm_rd <= no_skip_txfm_rd);
        if fast_tx_search && cfg.tx_sf.refine_fast_tx_search_results != 0 {
            if ref_best_rd < 0 {
                *rd_stats = invalid_rd_stats();
                return i64::MAX;
            }
            *rd_stats = init_rd_stats();
            let refine_max_tx = tx_q(ops, TxQuery::VartxMaxTxSize(bsize, 0)) as TX_SIZE;
            let r_bh = tx_size_high_unit[refine_max_tx as usize];
            let r_bw = tx_size_wide_unit[refine_max_tx as usize];
            let r_step = r_bw * r_bh;
            let r_init_depth =
                get_search_init_depth(mi_width, mi_height, 1, &cfg.tx_sf, tx_size_sm as i32);
            ops.tx_ffi(TxFfi::GetEntropyContexts(bsize, 0, &mut ctxa, &mut ctxl));
            ops.tx_ffi(TxFfi::CopyTxfmCtxs(
                &mut tx_above,
                &mut tx_left,
                mi_width as usize,
                mi_height as usize,
            ));
            let (mut this_rd, mut r_block, mut r_idy) = (0i64, 0i32, 0i32);
            while r_idy < mi_height {
                let mut r_idx: i32 = 0;
                while r_idx < mi_width {
                    let mut pn_rd_stats = init_rd_stats();
                    tx_block_yrd(
                        ops,
                        cfg,
                        r_idy,
                        r_idx,
                        r_block,
                        refine_max_tx,
                        bsize,
                        r_init_depth,
                        &mut ctxa,
                        &mut ctxl,
                        &mut tx_above,
                        &mut tx_left,
                        ref_best_rd - this_rd,
                        &mut pn_rd_stats,
                        FTXS_NONE as FAST_TX_SEARCH_MODE,
                    );
                    if pn_rd_stats.rate == i32::MAX {
                        *rd_stats = invalid_rd_stats();
                        return i64::MAX;
                    }
                    merge_rd_stats(rd_stats, &pn_rd_stats);
                    let blk_rd = rdcost(rdmult, pn_rd_stats.rate, pn_rd_stats.dist);
                    let blk_zero_rd = rdcost(rdmult, pn_rd_stats.zero_rate, pn_rd_stats.sse);
                    this_rd += blk_rd.min(blk_zero_rd);
                    r_block += r_step;
                    r_idx += r_bw;
                }
                r_idy += r_bh;
            }
            let r_skip_ctx = tx_q(ops, TxQuery::SkipTxfmCtx) as usize;
            let (r_ns, r_s) = ops.with_x(|x| {
                (
                    x.mode_costs.skip_txfm_cost[r_skip_ctx][0],
                    x.mode_costs.skip_txfm_cost[r_skip_ctx][1],
                )
            });
            if finalize_inter_block_yrd(rd_stats, rdmult, r_ns, r_s, ref_best_rd) == 0 {
                return i64::MAX;
            }
        }
        finalize_select_tx_size_and_type(rd_stats, rdmult, no_skip_cost, skip_cost, is_lossless)
    }

    pub(super) fn pick_recursive_tx_size_type_yrd_core(
        ops: &mut impl TxSearchOps,
        cfg: &TxFrameCfg,
        rd_stats: &mut RD_STATS,
        bsize: BLOCK_SIZE,
        ref_best_rd: i64,
    ) {
        c_assert!(
            ops.with_mi(|mi| mbmi_is_inter(mi)),
            c"is_inter_block(xd->mi[0])",
            c"upstream/aom/av1/encoder/tx_search.c",
            3564,
            c"av1_pick_recursive_tx_size_type_yrd"
        );
        let mut local_rd_stats = invalid_rd_stats();
        let prune_lvl = cfg.tx_sf.model_based_prune_tx_search_level;
        if prune_lvl != 0 && ref_best_rd != i64::MAX {
            c_assert!(
                (0..=2).contains(&prune_lvl),
                c"level >= 0 && level <= 2",
                c"upstream/aom/av1/encoder/tx_search.c",
                3542,
                c"model_based_tx_search_prune"
            );
            let (m_rate, m_dist, m_skip) = ops.model_rd_prune(bsize);
            let rdmult = ops.with_x(|x| x.rdmult);
            if should_model_prune_tx_search(m_rate, m_dist, m_skip, rdmult, prune_lvl, ref_best_rd)
                != 0
            {
                *rd_stats = local_rd_stats;
                return;
            }
        }
        let (mi_row, mi_col, tile, skip_lvl, has_rec) = ops.with_x(|x| {
            (
                x.e_mbd.mi_row,
                x.e_mbd.mi_col,
                x.e_mbd.tile,
                x.txfm_search_params.skip_txfm_level,
                !x.txfm_search_info.mb_rd_record.is_null(),
            )
        });
        let within_border = is_within_tile_border(
            mi_row,
            mi_col,
            bsize,
            tile.mi_row_start,
            tile.mi_row_end,
            tile.mi_col_start,
            tile.mi_col_end,
        );
        let is_mb_rd_hash_enabled = within_border && cfg.use_mb_rd_hash != 0;
        let n4 = bsize_to_num_blk(bsize);
        let mut hash: u32 = 0;
        if is_mb_rd_hash_enabled {
            let (h, match_index) = ops.mb_rd_lookup(bsize, ref_best_rd);
            hash = h;
            if match_index != -1 {
                ops.tx_ffi(TxFfi::MbRdFetch(n4, match_index, &mut local_rd_stats));
                *rd_stats = local_rd_stats;
                return;
            }
        }
        let mut dist: i64 = 0;
        if skip_lvl != 0 && predict_skip_txfm(ops, bsize, &mut dist, cfg.reduced_tx_set_used) != 0 {
            set_skip_txfm(ops, &mut local_rd_stats, bsize, dist);
            if is_mb_rd_hash_enabled {
                ops.tx_ffi(TxFfi::MbRdSave(n4, hash, &local_rd_stats));
            }
            *rd_stats = local_rd_stats;
            return;
        }
        let rd = select_tx_size_and_type(ops, cfg, &mut local_rd_stats, bsize, ref_best_rd);
        if rd == i64::MAX {
            c_assert!(
                ref_best_rd != i64::MAX,
                c"ref_best_rd != INT64_MAX",
                c"upstream/aom/av1/encoder/tx_search.c",
                3622,
                c"av1_pick_recursive_tx_size_type_yrd"
            );
            *rd_stats = invalid_rd_stats();
            return;
        }
        if is_mb_rd_hash_enabled {
            c_assert!(
                has_rec,
                c"mb_rd_record != NULL",
                c"upstream/aom/av1/encoder/tx_search.c",
                3629,
                c"av1_pick_recursive_tx_size_type_yrd"
            );
            ops.tx_ffi(TxFfi::MbRdSave(n4, hash, &local_rd_stats));
        }
        *rd_stats = local_rd_stats;
    }

    pub(super) fn pick_uniform_tx_size_type_yrd_core(
        ops: &mut impl TxSearchOps,
        cfg: &TxFrameCfg,
        rd_stats: &mut RD_STATS,
        bs: BLOCK_SIZE,
        ref_best_rd: i64,
    ) {
        let (mi_bsize, is_inter, seg_id) =
            ops.with_mi(|mi| (mi.bsize, mbmi_is_inter(mi), mi.segment_id() as usize));
        c_assert!(
            bs as i32 == mi_bsize as i32,
            c"bs == mbmi->bsize",
            c"upstream/aom/av1/encoder/tx_search.c",
            3640,
            c"av1_pick_uniform_tx_size_type_yrd"
        );
        let mut local_rd_stats = init_rd_stats();
        let mut hash: u32 = 0;
        let (mi_row, mi_col, tile, skip_lvl, is_lossless, tx_size_sm, tx_mode_st, rdmult, has_rec) =
            ops.with_x(|x| {
                (
                    x.e_mbd.mi_row,
                    x.e_mbd.mi_col,
                    x.e_mbd.tile,
                    x.txfm_search_params.skip_txfm_level,
                    x.e_mbd.lossless[seg_id] != 0,
                    x.txfm_search_params.tx_size_search_method,
                    x.txfm_search_params.tx_mode_search_type,
                    x.rdmult,
                    !x.txfm_search_info.mb_rd_record.is_null(),
                )
            });
        let num_blks = bsize_to_num_blk(bs);
        let mut save_hash = false;
        if is_inter
            && cfg.use_mb_rd_hash != 0
            && is_within_tile_border(
                mi_row,
                mi_col,
                bs,
                tile.mi_row_start,
                tile.mi_row_end,
                tile.mi_col_start,
                tile.mi_col_end,
            )
        {
            let (h, match_index) = ops.mb_rd_lookup(bs, ref_best_rd);
            hash = h;
            save_hash = has_rec;
            if match_index != -1 {
                ops.tx_ffi(TxFfi::MbRdFetch(num_blks, match_index, &mut local_rd_stats));
                *rd_stats = local_rd_stats;
                return;
            }
        }
        let mut dist: i64 = 0;
        if skip_lvl != 0
            && is_inter
            && !is_lossless
            && predict_skip_txfm(ops, bs, &mut dist, cfg.reduced_tx_set_used) != 0
        {
            set_skip_txfm(ops, &mut local_rd_stats, bs, dist);
            if save_hash {
                ops.tx_ffi(TxFfi::MbRdSave(num_blks, hash, &local_rd_stats));
            }
            *rd_stats = local_rd_stats;
            return;
        }
        if is_lossless {
            ops.with_mi(|mi| mi.tx_size = TX_4X4 as TX_SIZE);
            txfm_rd_in_plane(
                ops,
                cfg,
                &mut local_rd_stats,
                ref_best_rd,
                0,
                0,
                bs,
                TX_4X4 as TX_SIZE,
                FTXS_NONE as FAST_TX_SEARCH_MODE,
            );
        } else if tx_size_sm as i32 == USE_LARGESTALL as i32 {
            let base_tx = tx_size_from_tx_mode(bs, tx_mode_st);
            let tx_sz = choose_largest_tx_size_clamped(
                base_tx,
                cfg.txfm_cfg.enable_tx64,
                cfg.txfm_cfg.enable_rect_tx,
            );
            ops.with_mi(|mi| mi.tx_size = tx_sz);
            let skip_ctx = tx_q(ops, TxQuery::SkipTxfmCtx) as usize;
            let (ns, s) = ops.with_x(|x| {
                (
                    x.mode_costs.skip_txfm_cost[skip_ctx][0],
                    x.mode_costs.skip_txfm_cost[skip_ctx][1],
                )
            });
            let no_skip_txfm_rd = rdcost(rdmult, ns, 0);
            let skip_txfm_rd = if is_inter {
                rdcost(rdmult, s, 0)
            } else {
                i64::MAX
            };
            txfm_rd_in_plane(
                ops,
                cfg,
                &mut local_rd_stats,
                ref_best_rd,
                no_skip_txfm_rd.min(skip_txfm_rd),
                AOM_PLANE_Y,
                bs,
                tx_sz,
                FTXS_NONE as FAST_TX_SEARCH_MODE,
            );
        } else {
            choose_tx_size_type_from_rd(ops, cfg, &mut local_rd_stats, ref_best_rd, bs);
        }
        if save_hash {
            ops.tx_ffi(TxFfi::MbRdSave(num_blks, hash, &local_rd_stats));
        }
        *rd_stats = local_rd_stats;
    }

    pub(super) fn txfm_uvrd_core(
        ops: &mut impl TxSearchOps,
        cfg: &TxFrameCfg,
        rd_stats: &mut RD_STATS,
        bsize: BLOCK_SIZE,
        ref_best_rd: i64,
    ) -> i32 {
        let mut local_rd_stats = init_rd_stats();
        if ref_best_rd < 0 {
            *rd_stats = local_rd_stats;
            return 0;
        }
        let (is_chroma_ref, ss_x, ss_y, rdmult) = ops.with_x(|x| {
            let pd = &x.e_mbd.plane[AOM_PLANE_U as usize];
            (
                x.e_mbd.is_chroma_ref,
                pd.subsampling_x,
                pd.subsampling_y,
                x.rdmult,
            )
        });
        if !is_chroma_ref {
            *rd_stats = local_rd_stats;
            return 1;
        }
        let is_inter = ops.with_mi(|mi| mbmi_is_inter(mi));
        let (mut this_rd, mut skip_txfm_rd) = (0i64, 0i64);
        let plane_bsize = get_plane_block_size(bsize, ss_x, ss_y);
        if is_inter {
            for plane in 1..MAX_MB_PLANE {
                ops.tx_ffi(TxFfi::SubtractPlane(plane_bsize, plane, cfg.do_border_pad));
            }
        }
        let uv_tx_size = tx_q(ops, TxQuery::GetTxSize(AOM_PLANE_U)) as TX_SIZE;
        let gate_chroma = cfg.perform_best_rd_based_gating_for_chroma != 0;
        let mut is_cost_valid: i32 = 1;
        for plane in 1..MAX_MB_PLANE {
            let mut this_rd_stats = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            let chroma_ref_best_rd = compute_chroma_ref_best_rd(
                ref_best_rd,
                this_rd,
                skip_txfm_rd,
                gate_chroma,
                is_inter,
            );
            txfm_rd_in_plane(
                ops,
                cfg,
                &mut this_rd_stats,
                chroma_ref_best_rd,
                0,
                plane,
                plane_bsize,
                uv_tx_size,
                FTXS_NONE as FAST_TX_SEARCH_MODE,
            );
            if this_rd_stats.rate == i32::MAX {
                is_cost_valid = 0;
                break;
            }
            merge_rd_stats(&mut local_rd_stats, &this_rd_stats);
            let (next_rd, next_skip_rd, within_budget) =
                check_chroma_rd_budget(&local_rd_stats, rdmult, ref_best_rd);
            this_rd = next_rd;
            skip_txfm_rd = next_skip_rd;
            if !within_budget {
                is_cost_valid = 0;
                break;
            }
        }
        if is_cost_valid == 0 {
            local_rd_stats = invalid_rd_stats();
        }
        *rd_stats = local_rd_stats;
        is_cost_valid
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn txfm_rd_in_plane(
        ops: &mut impl TxSearchOps,
        cfg: &TxFrameCfg,
        rd_stats: &mut RD_STATS,
        ref_best_rd: i64,
        current_rd: i64,
        plane: i32,
        plane_bsize: BLOCK_SIZE,
        tx_size: TX_SIZE,
        ftxs_mode: FAST_TX_SEARCH_MODE,
    ) {
        let mi_tx = ops.with_mi(|mi| mi.tx_size);
        c_assert!(
            plane != 0 || mi_tx == tx_size,
            c"IMPLIES(plane == 0, x->e_mbd.mi[0]->tx_size == tx_size)",
            c"upstream/aom/av1/encoder/tx_search.c",
            3761,
            c"av1_txfm_rd_in_plane"
        );
        if (!cfg.txfm_cfg.enable_tx64
            && txsize_sqr_up_map[tx_size as usize] as i32 == TX_64X64 as i32)
            || current_rd > ref_best_rd
        {
            *rd_stats = invalid_rd_stats();
            return;
        }
        let (out_stats, exit_early, incomplete_exit) =
            ops.foreach_block_rd(plane, plane_bsize, current_rd, ref_best_rd, ftxs_mode);
        let is_inter = ops.with_mi(|mi| mbmi_is_inter(mi));
        let invalid_rd = if is_inter {
            incomplete_exit != 0
        } else {
            exit_early != 0
        };
        *rd_stats = if invalid_rd {
            invalid_rd_stats()
        } else {
            out_stats
        };
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn txfm_search_core(
        ops: &mut impl TxSearchOps,
        bsize: BLOCK_SIZE,
        mode_rate: i32,
        ref_best_rd: i64,
    ) -> (i32, Option<RD_STATS>, RD_STATS, Option<RD_STATS>) {
        let cfg = ops.read_frame_cfg();
        let skip_ctx = tx_q(ops, TxQuery::SkipTxfmCtx) as usize;
        let (skip_txfm_cost, rdmult, tx_mode_st) = ops.with_x(|x| {
            (
                x.mode_costs.skip_txfm_cost[skip_ctx],
                x.rdmult,
                x.txfm_search_params.tx_mode_search_type,
            )
        });
        let Some(rd_thresh) =
            compute_tx_search_header_budget(mode_rate, skip_txfm_cost, rdmult, ref_best_rd)
        else {
            return (0, None, invalid_rd_stats(), None);
        };
        let seg_id = ops.with_mi(|mi| mi.segment_id() as usize);
        let is_lossless = ops.with_x(|x| x.e_mbd.lossless[seg_id] != 0);
        let mut local_rd_stats = init_rd_stats();
        let mut local_rd_stats_y = init_rd_stats();
        local_rd_stats.rate = mode_rate;
        ops.tx_ffi(TxFfi::SubtractPlane(
            bsize,
            PLANE_TYPE_Y as i32,
            cfg.do_border_pad,
        ));
        if tx_mode_st as i32 == TX_MODE_SELECT as i32 && !is_lossless {
            pick_recursive_tx_size_type_yrd_core(
                ops,
                &cfg,
                &mut local_rd_stats_y,
                bsize,
                rd_thresh,
            );
        } else {
            pick_uniform_tx_size_type_yrd_core(ops, &cfg, &mut local_rd_stats_y, bsize, rd_thresh);
            ops.with_mi(|mi| mi.inter_tx_size = [mi.tx_size; 16]);
        }
        if local_rd_stats_y.rate == i32::MAX {
            return (0, Some(local_rd_stats), local_rd_stats_y, None);
        }
        merge_rd_stats(&mut local_rd_stats, &local_rd_stats_y);
        let non_skip_rd = rdcost(
            rdmult,
            local_rd_stats.rate + skip_txfm_cost[0],
            local_rd_stats.dist,
        );
        let skip_rd = rdcost(rdmult, mode_rate + skip_txfm_cost[1], local_rd_stats.sse);
        let min_rdcosty = non_skip_rd.min(skip_rd);
        if min_rdcosty > ref_best_rd {
            return (0, Some(local_rd_stats), local_rd_stats_y, None);
        }
        let mut local_rd_stats_uv = init_rd_stats();
        if cfg.num_planes > 1 {
            let ref_best_chroma_rd =
                if cfg.perform_best_rd_based_gating_for_chroma != 0 && ref_best_rd != i64::MAX {
                    ref_best_rd - min_rdcosty
                } else {
                    ref_best_rd
                };
            if txfm_uvrd_core(ops, &cfg, &mut local_rd_stats_uv, bsize, ref_best_chroma_rd) == 0 {
                return (
                    0,
                    Some(local_rd_stats),
                    local_rd_stats_y,
                    Some(local_rd_stats_uv),
                );
            }
            if cfg.weighted_chroma_distortion != 0 {
                merge_rd_stats_weighted(&mut local_rd_stats, &local_rd_stats_uv);
            } else {
                merge_rd_stats(&mut local_rd_stats, &local_rd_stats_uv);
            }
        }
        let (valid, mbmi_skip_txfm) = finalize_txfm_search(
            &mut local_rd_stats,
            &mut local_rd_stats_y,
            &mut local_rd_stats_uv,
            mode_rate,
            skip_txfm_cost,
            rdmult,
            ref_best_rd,
            is_lossless,
        );
        ops.with_mi(|mi| mi.skip_txfm = mbmi_skip_txfm);
        (
            valid,
            Some(local_rd_stats),
            local_rd_stats_y,
            Some(local_rd_stats_uv),
        )
    }
}

static av1_tx_type_nn_weights_4x4_hor_layer0: [f32; 32] = [
    -1.64947f32,
    -1.54497f32,
    -1.62832f32,
    -0.17774f32,
    -2.89498f32,
    -0.72498f32,
    0.72036f32,
    0.17996f32,
    1.20000f32,
    -0.27654f32,
    0.77396f32,
    1.21684f32,
    -1.75909f32,
    -0.51272f32,
    -1.25923f32,
    0.35005f32,
    -0.04257f32,
    -0.23389f32,
    -0.41841f32,
    -0.08229f32,
    0.09503f32,
    2.73144f32,
    -0.16875f32,
    -0.23482f32,
    0.02194f32,
    -0.26427f32,
    0.28049f32,
    0.21260f32,
    1.35792f32,
    0.27733f32,
    0.88660f32,
    -0.68304f32,
];
static av1_tx_type_nn_bias_4x4_hor_layer0: [f32; 8] = [
    1.38742f32,
    0.59540f32,
    -1.37622f32,
    1.92114f32,
    0.00000f32,
    -0.38998f32,
    -0.32726f32,
    -0.15650f32,
];
static av1_tx_type_nn_weights_4x4_hor_layer1: [f32; 32] = [
    1.65254f32,
    1.00915f32,
    -0.89318f32,
    -2.05142f32,
    -0.23235f32,
    0.96781f32,
    -0.37145f32,
    -0.21056f32,
    1.13891f32,
    0.38675f32,
    0.87739f32,
    -1.42697f32,
    0.48015f32,
    0.61883f32,
    -0.03979f32,
    0.11487f32,
    0.48042f32,
    0.45200f32,
    -0.23242f32,
    0.75166f32,
    0.55458f32,
    0.39452f32,
    -0.35285f32,
    1.59120f32,
    -1.49221f32,
    -0.48349f32,
    -0.64692f32,
    1.49297f32,
    -0.26782f32,
    -0.65416f32,
    -0.10648f32,
    0.05568f32,
];
static av1_tx_type_nn_bias_4x4_hor_layer1: [f32; 4] =
    [4.07177f32, 3.26961f32, 0.58083f32, 1.21199f32];
static av1_tx_type_nnconfig_4x4_hor: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 4,
    num_outputs: 4,
    num_hidden_layers: 1,
    num_hidden_nodes: [8, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_4x4_hor_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_4x4_hor_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_4x4_hor_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_4x4_hor_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_type_nn_weights_4x4_ver_layer0: [f32; 32] = [
    -0.02032f32,
    2.61610f32,
    0.02098f32,
    -0.30217f32,
    0.12637f32,
    0.11017f32,
    -3.01996f32,
    0.35144f32,
    1.93776f32,
    -0.20463f32,
    1.64102f32,
    -1.41986f32,
    -3.66717f32,
    -0.51655f32,
    0.43910f32,
    0.37778f32,
    -1.02634f32,
    0.85337f32,
    -0.69753f32,
    1.00206f32,
    2.11784f32,
    1.89427f32,
    1.92919f32,
    0.43201f32,
    -1.67358f32,
    -1.67035f32,
    -1.54623f32,
    0.16714f32,
    -0.06589f32,
    -0.28142f32,
    -0.33118f32,
    1.72227f32,
];
static av1_tx_type_nn_bias_4x4_ver_layer0: [f32; 8] = [
    -0.33685f32,
    0.22025f32,
    0.28140f32,
    0.56138f32,
    0.93489f32,
    -1.77048f32,
    1.34989f32,
    -0.93747f32,
];
static av1_tx_type_nn_weights_4x4_ver_layer1: [f32; 32] = [
    -1.39506f32,
    -1.06271f32,
    -1.10886f32,
    -1.69719f32,
    0.19699f32,
    -2.39850f32,
    -1.26457f32,
    0.75328f32,
    -1.26005f32,
    -0.82738f32,
    -0.12015f32,
    -1.02702f32,
    1.40828f32,
    -2.37739f32,
    -0.65639f32,
    -0.71992f32,
    -0.90453f32,
    -1.12510f32,
    -2.41362f32,
    -1.16061f32,
    -1.85577f32,
    -0.99165f32,
    -1.91366f32,
    0.16785f32,
    0.34776f32,
    0.58154f32,
    -0.18217f32,
    -0.29257f32,
    -0.86315f32,
    -0.53336f32,
    0.30320f32,
    -1.32331f32,
];
static av1_tx_type_nn_bias_4x4_ver_layer1: [f32; 4] =
    [-1.31519f32, -3.26321f32, 1.71794f32, -1.90778f32];
static av1_tx_type_nnconfig_4x4_ver: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 4,
    num_outputs: 4,
    num_hidden_layers: 1,
    num_hidden_nodes: [8, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_4x4_ver_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_4x4_ver_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_4x4_ver_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_4x4_ver_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_type_nn_weights_4x8_hor_layer0: [f32; 32] = [
    0.00218f32,
    -0.41880f32,
    -0.61215f32,
    -0.92588f32,
    0.54291f32,
    -0.10898f32,
    0.70691f32,
    0.46819f32,
    -1.61598f32,
    -0.08834f32,
    -0.96839f32,
    1.18489f32,
    -0.45171f32,
    -0.65445f32,
    -0.32179f32,
    -0.10399f32,
    1.04379f32,
    0.91895f32,
    0.85589f32,
    0.08267f32,
    1.35388f32,
    -2.03096f32,
    0.08168f32,
    -0.06372f32,
    -0.26732f32,
    -0.48262f32,
    -0.08682f32,
    2.44071f32,
    -1.35896f32,
    -1.17121f32,
    1.68866f32,
    0.10357f32,
];
static av1_tx_type_nn_bias_4x8_hor_layer0: [f32; 8] = [
    2.93391f32,
    0.66831f32,
    -0.21419f32,
    0.00000f32,
    -0.72878f32,
    0.15127f32,
    -1.46755f32,
    0.16658f32,
];
static av1_tx_type_nn_weights_4x8_hor_layer1: [f32; 32] = [
    -1.52077f32,
    -1.06243f32,
    0.35319f32,
    -0.49207f32,
    0.54524f32,
    0.44271f32,
    1.37117f32,
    -0.38957f32,
    -1.28889f32,
    -0.57133f32,
    0.04658f32,
    0.62278f32,
    0.37984f32,
    0.33247f32,
    1.65547f32,
    -0.56806f32,
    -1.38645f32,
    -0.76258f32,
    0.67926f32,
    0.08783f32,
    -0.01443f32,
    0.34950f32,
    1.45812f32,
    -0.51332f32,
    -1.41331f32,
    -0.16453f32,
    0.05755f32,
    0.31405f32,
    -0.50191f32,
    0.18219f32,
    1.83664f32,
    -0.75276f32,
];
static av1_tx_type_nn_bias_4x8_hor_layer1: [f32; 4] =
    [-1.17455f32, -2.26089f32, -1.79863f32, -2.26333f32];
static av1_tx_type_nnconfig_4x8_hor: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 4,
    num_outputs: 4,
    num_hidden_layers: 1,
    num_hidden_nodes: [8, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_4x8_hor_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_4x8_hor_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_4x8_hor_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_4x8_hor_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_type_nn_weights_4x8_ver_layer0: [f32; 128] = [
    -0.00952f32,
    -0.98858f32,
    -0.93181f32,
    1.39594f32,
    0.96559f32,
    0.18162f32,
    -0.76064f32,
    -0.06066f32,
    0.07907f32,
    -0.09365f32,
    -0.21313f32,
    -0.02187f32,
    -2.61707f32,
    -2.68702f32,
    -0.10982f32,
    0.18559f32,
    1.17049f32,
    1.11387f32,
    1.12697f32,
    1.05804f32,
    1.12764f32,
    1.06318f32,
    1.12052f32,
    0.17406f32,
    1.83157f32,
    0.19362f32,
    0.46910f32,
    0.39608f32,
    0.33342f32,
    0.40083f32,
    0.27645f32,
    1.06864f32,
    -4.06645f32,
    -0.38775f32,
    -0.11070f32,
    0.03781f32,
    -0.09141f32,
    0.06185f32,
    -0.04852f32,
    0.20163f32,
    0.16784f32,
    0.16641f32,
    -0.50941f32,
    -0.61087f32,
    2.07008f32,
    -0.82381f32,
    -0.85558f32,
    0.05528f32,
    -0.10535f32,
    -2.81150f32,
    0.67038f32,
    0.43643f32,
    0.49062f32,
    -0.04465f32,
    0.90438f32,
    0.00977f32,
    0.46272f32,
    1.59751f32,
    0.95234f32,
    0.35086f32,
    0.85624f32,
    0.73149f32,
    1.67779f32,
    -2.21511f32,
    -1.24746f32,
    -1.09014f32,
    -0.92441f32,
    -1.22591f32,
    -1.06961f32,
    -0.95897f32,
    -1.24956f32,
    0.73797f32,
    1.23275f32,
    -0.60064f32,
    -0.07851f32,
    0.14397f32,
    0.22110f32,
    -0.04422f32,
    0.14350f32,
    0.75926f32,
    0.35032f32,
    0.48104f32,
    2.81408f32,
    0.34662f32,
    0.42090f32,
    0.35521f32,
    -1.36804f32,
    -0.14974f32,
    -0.47696f32,
    -0.07892f32,
    0.36910f32,
    0.32299f32,
    0.23916f32,
    0.06032f32,
    -0.17844f32,
    -0.17558f32,
    -1.42746f32,
    -0.55828f32,
    -1.00418f32,
    -0.64823f32,
    -0.73654f32,
    -0.85197f32,
    -1.50989f32,
    1.69385f32,
    -0.04973f32,
    -0.09273f32,
    1.04249f32,
    0.79235f32,
    1.13229f32,
    0.99617f32,
    0.03851f32,
    0.56334f32,
    0.90795f32,
    1.08296f32,
    0.58519f32,
    1.74765f32,
    0.63971f32,
    1.35951f32,
    0.07803f32,
    -0.05127f32,
    0.26514f32,
    -0.84629f32,
    -0.66343f32,
    -2.10630f32,
    0.11017f32,
    2.18528f32,
    -0.21958f32,
    0.05970f32,
];
static av1_tx_type_nn_bias_4x8_ver_layer0: [f32; 16] = [
    0.04205f32,
    0.22260f32,
    -1.03870f32,
    -1.19568f32,
    0.44283f32,
    0.01143f32,
    0.00235f32,
    4.26772f32,
    0.44364f32,
    -0.33199f32,
    -0.39076f32,
    -0.35129f32,
    0.08288f32,
    0.18195f32,
    -0.79890f32,
    0.10047f32,
];
static av1_tx_type_nn_weights_4x8_ver_layer1: [f32; 64] = [
    -0.38193f32,
    -0.12095f32,
    1.57802f32,
    0.34932f32,
    -0.47333f32,
    -0.12304f32,
    -0.01736f32,
    -2.52445f32,
    0.18983f32,
    -0.64707f32,
    -0.60889f32,
    -0.53750f32,
    0.91666f32,
    -0.62823f32,
    -0.13377f32,
    -0.43594f32,
    -0.38618f32,
    -0.01328f32,
    0.97457f32,
    1.48589f32,
    -1.03238f32,
    -0.33459f32,
    -0.35108f32,
    -2.42417f32,
    0.60229f32,
    0.06824f32,
    -0.75495f32,
    0.26902f32,
    0.65311f32,
    -0.23887f32,
    -0.44604f32,
    -0.55800f32,
    -0.33842f32,
    0.04259f32,
    -0.59589f32,
    0.49738f32,
    -0.62301f32,
    -0.30896f32,
    -0.29602f32,
    -2.57052f32,
    2.00943f32,
    -0.66490f32,
    -0.76312f32,
    0.28256f32,
    1.06311f32,
    -0.38364f32,
    -0.63508f32,
    -0.57609f32,
    -0.88765f32,
    -1.04403f32,
    -0.46531f32,
    0.34084f32,
    -1.20498f32,
    -0.68352f32,
    -0.72251f32,
    -2.63242f32,
    -0.68736f32,
    -0.37904f32,
    -1.32371f32,
    0.47288f32,
    1.51904f32,
    0.78372f32,
    -1.01830f32,
    -1.01848f32,
];
static av1_tx_type_nn_bias_4x8_ver_layer1: [f32; 4] =
    [-1.45955f32, -2.08949f32, -1.24813f32, -1.55368f32];
static av1_tx_type_nnconfig_4x8_ver: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 8,
    num_outputs: 4,
    num_hidden_layers: 1,
    num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_4x8_ver_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_4x8_ver_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_4x8_ver_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_4x8_ver_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_type_nn_weights_8x4_hor_layer0: [f32; 128] = [
    -0.22492f32,
    0.13341f32,
    -4.03243f32,
    -0.64015f32,
    0.02783f32,
    0.60466f32,
    -0.13335f32,
    0.16828f32,
    0.12336f32,
    0.52904f32,
    1.18455f32,
    -0.32425f32,
    0.13052f32,
    0.93810f32,
    -3.71165f32,
    0.02990f32,
    -4.63558f32,
    0.05666f32,
    0.03524f32,
    -0.07449f32,
    -0.44006f32,
    -0.33215f32,
    -0.33713f32,
    0.08097f32,
    0.60873f32,
    0.29582f32,
    0.21696f32,
    -0.78729f32,
    -0.16757f32,
    -0.26567f32,
    -0.00720f32,
    -1.11226f32,
    1.58189f32,
    1.58463f32,
    1.48536f32,
    1.54374f32,
    1.60069f32,
    1.46125f32,
    1.53932f32,
    0.05974f32,
    -1.82192f32,
    0.47043f32,
    0.38090f32,
    0.20833f32,
    -0.05637f32,
    0.05183f32,
    0.01323f32,
    -0.25662f32,
    0.78634f32,
    -0.55069f32,
    -0.02975f32,
    -1.29294f32,
    -0.77192f32,
    -2.34299f32,
    -1.28074f32,
    0.77894f32,
    -1.69740f32,
    -1.66032f32,
    -1.44323f32,
    -1.55063f32,
    -1.50845f32,
    -1.23690f32,
    -1.80663f32,
    0.75079f32,
    2.32551f32,
    0.05878f32,
    0.80438f32,
    0.88584f32,
    0.69153f32,
    0.89060f32,
    0.73660f32,
    0.87259f32,
    -0.00745f32,
    -1.30044f32,
    -0.59430f32,
    2.07270f32,
    1.03307f32,
    -0.84697f32,
    -1.19393f32,
    0.17549f32,
    -0.24978f32,
    -3.67234f32,
    0.20781f32,
    -0.53946f32,
    -0.05068f32,
    0.88274f32,
    1.30371f32,
    0.10288f32,
    0.07585f32,
    0.12259f32,
    -0.30815f32,
    0.25437f32,
    -2.82096f32,
    -2.69482f32,
    0.02370f32,
    0.12500f32,
    -0.21019f32,
    -0.49220f32,
    0.03638f32,
    -0.29795f32,
    0.28645f32,
    -0.48432f32,
    -0.38584f32,
    -0.32148f32,
    -0.47197f32,
    0.32437f32,
    0.32528f32,
    -0.19437f32,
    0.30383f32,
    -0.31879f32,
    0.26359f32,
    -0.12164f32,
    -0.43647f32,
    -0.08288f32,
    -0.33438f32,
    -0.63608f32,
    -0.46647f32,
    -0.46574f32,
    0.47806f32,
    -0.49012f32,
    -1.51234f32,
    -1.13502f32,
    -1.20470f32,
    -1.02913f32,
    -1.09182f32,
    -0.93921f32,
    -1.85523f32,
    0.92532f32,
];
static av1_tx_type_nn_bias_8x4_hor_layer0: [f32; 16] = [
    0.36631f32,
    0.02901f32,
    0.64305f32,
    1.53074f32,
    -1.40229f32,
    0.03852f32,
    -0.05043f32,
    0.89632f32,
    -1.23312f32,
    0.07036f32,
    0.17070f32,
    0.56250f32,
    -0.28958f32,
    -0.32869f32,
    -0.01704f32,
    0.68171f32,
];
static av1_tx_type_nn_weights_8x4_hor_layer1: [f32; 64] = [
    -0.49441f32,
    -0.31960f32,
    -0.84946f32,
    -0.85800f32,
    -2.37767f32,
    0.81373f32,
    -0.73172f32,
    -0.69337f32,
    0.88807f32,
    -0.49242f32,
    -0.44717f32,
    -0.11436f32,
    0.09978f32,
    0.15393f32,
    0.17083f32,
    1.44850f32,
    -0.20582f32,
    -0.04906f32,
    0.42990f32,
    -0.61939f32,
    -1.09692f32,
    -1.14885f32,
    -1.36879f32,
    -1.30828f32,
    -0.59558f32,
    -0.30903f32,
    -0.08906f32,
    0.06953f32,
    0.15383f32,
    -0.04193f32,
    -0.54858f32,
    1.82676f32,
    -0.22411f32,
    0.05264f32,
    -0.45848f32,
    -0.72985f32,
    0.87553f32,
    0.04116f32,
    -1.29774f32,
    -2.63018f32,
    1.09089f32,
    -0.36048f32,
    -0.16725f32,
    0.11627f32,
    0.49918f32,
    0.07539f32,
    0.00763f32,
    0.73706f32,
    0.87800f32,
    0.57049f32,
    0.60969f32,
    1.02779f32,
    1.53339f32,
    -0.35915f32,
    0.06410f32,
    1.44582f32,
    0.09698f32,
    0.71888f32,
    0.60594f32,
    0.84103f32,
    -0.50440f32,
    -0.38825f32,
    0.15626f32,
    -1.10654f32,
];
static av1_tx_type_nn_bias_8x4_hor_layer1: [f32; 4] =
    [-0.92861f32, -1.45151f32, -1.33588f32, -4.33853f32];
static av1_tx_type_nnconfig_8x4_hor: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 8,
    num_outputs: 4,
    num_hidden_layers: 1,
    num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_8x4_hor_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_8x4_hor_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_8x4_hor_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_8x4_hor_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_type_nn_weights_8x4_ver_layer0: [f32; 32] = [
    -1.10946f32,
    1.86574f32,
    -1.59343f32,
    0.27018f32,
    -1.70676f32,
    -0.73982f32,
    -0.19021f32,
    -1.94208f32,
    -2.29759f32,
    -1.44402f32,
    0.28700f32,
    -1.18340f32,
    -1.50158f32,
    -0.44175f32,
    -1.36831f32,
    1.00374f32,
    2.59312f32,
    0.50291f32,
    -0.71042f32,
    -0.12238f32,
    -0.15901f32,
    -0.22807f32,
    -0.67376f32,
    -0.30215f32,
    0.54407f32,
    -0.45538f32,
    1.18262f32,
    2.28687f32,
    1.66212f32,
    1.70826f32,
    1.55182f32,
    0.12230f32,
];
static av1_tx_type_nn_bias_8x4_ver_layer0: [f32; 8] = [
    0.10943f32,
    2.09789f32,
    2.16578f32,
    0.15766f32,
    -0.42461f32,
    0.00000f32,
    1.22090f32,
    -1.28717f32,
];
static av1_tx_type_nn_weights_8x4_ver_layer1: [f32; 32] = [
    1.20426f32,
    -1.23237f32,
    2.41053f32,
    -0.72488f32,
    1.25249f32,
    0.18018f32,
    -0.09586f32,
    2.17901f32,
    0.15364f32,
    1.21535f32,
    -0.38263f32,
    -0.74309f32,
    0.50551f32,
    -0.54208f32,
    0.59139f32,
    1.16095f32,
    0.55919f32,
    -0.60183f32,
    1.18949f32,
    1.60787f32,
    0.54002f32,
    -0.10712f32,
    -0.16153f32,
    0.16207f32,
    -0.32338f32,
    2.68712f32,
    -2.83483f32,
    -0.27086f32,
    -1.15005f32,
    -0.39311f32,
    1.51236f32,
    -1.68973f32,
];
static av1_tx_type_nn_bias_8x4_ver_layer1: [f32; 4] =
    [1.81013f32, 1.10517f32, 2.90059f32, 0.95391f32];
static av1_tx_type_nnconfig_8x4_ver: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 4,
    num_outputs: 4,
    num_hidden_layers: 1,
    num_hidden_nodes: [8, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_8x4_ver_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_8x4_ver_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_8x4_ver_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_8x4_ver_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_type_nn_weights_8x8_hor_layer0: [f32; 128] = [
    -0.85529f32,
    0.37619f32,
    0.12754f32,
    0.08622f32,
    0.45278f32,
    0.54929f32,
    1.60651f32,
    -0.62654f32,
    -0.54929f32,
    -0.10131f32,
    -0.17569f32,
    0.13948f32,
    0.31695f32,
    -0.05616f32,
    0.20483f32,
    -0.36448f32,
    2.27203f32,
    -0.33087f32,
    0.47679f32,
    0.86888f32,
    0.39370f32,
    0.46239f32,
    0.01113f32,
    1.50327f32,
    -1.48226f32,
    -1.69621f32,
    -1.49777f32,
    -1.38885f32,
    -1.37753f32,
    -1.22681f32,
    -1.70576f32,
    0.51329f32,
    -1.65662f32,
    1.74197f32,
    -0.13579f32,
    -0.13133f32,
    -0.58396f32,
    -0.55510f32,
    -1.10709f32,
    -2.34975f32,
    0.22445f32,
    -0.56491f32,
    -0.83432f32,
    0.13492f32,
    1.32147f32,
    2.85285f32,
    0.13819f32,
    0.03792f32,
    -1.30792f32,
    0.04155f32,
    -0.70644f32,
    -0.43430f32,
    -0.16212f32,
    -0.86945f32,
    -1.16976f32,
    1.68339f32,
    0.29540f32,
    0.01137f32,
    -0.25335f32,
    -0.16856f32,
    0.12028f32,
    0.05207f32,
    0.39357f32,
    -0.01545f32,
    -0.21980f32,
    -1.94091f32,
    -1.01315f32,
    -0.68270f32,
    -0.40590f32,
    -0.67111f32,
    2.08283f32,
    0.19291f32,
    -4.81426f32,
    -0.65044f32,
    -0.24598f32,
    0.06371f32,
    -0.10272f32,
    -0.14502f32,
    -0.06821f32,
    0.45202f32,
    0.21091f32,
    -0.80864f32,
    0.39255f32,
    1.79189f32,
    1.80453f32,
    1.10484f32,
    1.17608f32,
    0.96901f32,
    -0.35871f32,
    -0.94311f32,
    0.63147f32,
    2.95157f32,
    0.45917f32,
    -0.42849f32,
    -0.55643f32,
    -0.06097f32,
    3.49299f32,
    -0.50972f32,
    0.11075f32,
    -0.08405f32,
    -0.09274f32,
    -0.22694f32,
    -0.42426f32,
    0.48632f32,
    -1.61074f32,
    1.82998f32,
    0.37623f32,
    -1.20330f32,
    -0.01142f32,
    -1.33307f32,
    -0.27492f32,
    -2.23621f32,
    1.38846f32,
    1.42085f32,
    1.42568f32,
    1.36152f32,
    1.46910f32,
    1.27473f32,
    1.34752f32,
    0.12753f32,
    -1.08197f32,
    -1.08280f32,
    -0.79489f32,
    -1.12338f32,
    -1.06795f32,
    -0.87857f32,
    -0.99892f32,
    1.09823f32,
];
static av1_tx_type_nn_bias_8x8_hor_layer0: [f32; 16] = [
    -0.49232f32,
    -0.29685f32,
    -1.44020f32,
    1.10940f32,
    1.16452f32,
    -0.34862f32,
    -0.38761f32,
    -0.36243f32,
    0.21776f32,
    0.28234f32,
    2.34269f32,
    -0.04104f32,
    -0.26319f32,
    2.65579f32,
    -1.30137f32,
    -0.01487f32,
];
static av1_tx_type_nn_weights_8x8_hor_layer1: [f32; 64] = [
    -0.38058f32,
    -0.41295f32,
    -1.26884f32,
    -0.75560f32,
    -1.57450f32,
    0.56072f32,
    -1.42322f32,
    -0.29106f32,
    0.07228f32,
    0.04391f32,
    1.61388f32,
    -0.03055f32,
    0.81637f32,
    2.06045f32,
    0.27119f32,
    -0.48328f32,
    -0.45528f32,
    -0.60534f32,
    -1.61209f32,
    -0.78157f32,
    -1.65034f32,
    0.60958f32,
    -1.30523f32,
    0.25143f32,
    0.11398f32,
    0.37860f32,
    1.54829f32,
    0.02309f32,
    0.67288f32,
    2.11447f32,
    0.44845f32,
    -0.70406f32,
    -0.67897f32,
    -0.38759f32,
    -1.30383f32,
    -1.22646f32,
    -1.54571f32,
    0.60552f32,
    -1.52565f32,
    0.11469f32,
    0.17344f32,
    0.08622f32,
    1.57906f32,
    -0.00909f32,
    0.81634f32,
    2.04909f32,
    1.26466f32,
    -1.45741f32,
    -0.75229f32,
    0.06200f32,
    -1.05835f32,
    -0.66257f32,
    -1.73766f32,
    0.99923f32,
    -1.87082f32,
    0.14580f32,
    0.49525f32,
    0.46839f32,
    1.32203f32,
    0.33923f32,
    0.97001f32,
    2.38584f32,
    1.58811f32,
    0.06161f32,
];
static av1_tx_type_nn_bias_8x8_hor_layer1: [f32; 4] =
    [1.70385f32, 1.82373f32, 1.78496f32, 1.80826f32];
static av1_tx_type_nnconfig_8x8_hor: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 8,
    num_outputs: 4,
    num_hidden_layers: 1,
    num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_8x8_hor_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_8x8_hor_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_8x8_hor_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_8x8_hor_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_type_nn_weights_8x8_ver_layer0: [f32; 128] = [
    -0.67016f32,
    -1.72366f32,
    -1.86576f32,
    -1.50962f32,
    -1.70419f32,
    -1.73964f32,
    -1.84615f32,
    2.09681f32,
    -0.05081f32,
    -0.61030f32,
    2.02541f32,
    0.60222f32,
    0.99936f32,
    2.02114f32,
    -0.53893f32,
    -0.23757f32,
    0.73566f32,
    0.25443f32,
    0.00132f32,
    -0.74036f32,
    -0.75351f32,
    -0.76964f32,
    -1.71007f32,
    -0.15770f32,
    1.60982f32,
    2.17638f32,
    0.90681f32,
    0.64973f32,
    0.85914f32,
    0.58786f32,
    -1.46228f32,
    0.05187f32,
    1.18804f32,
    0.30850f32,
    0.29512f32,
    0.40526f32,
    0.37635f32,
    0.32311f32,
    0.37471f32,
    1.12346f32,
    3.41856f32,
    -0.36653f32,
    0.42537f32,
    -0.19240f32,
    0.00155f32,
    0.30826f32,
    -0.02116f32,
    -0.53435f32,
    -0.34829f32,
    -0.52466f32,
    -0.11521f32,
    -0.29163f32,
    -2.05689f32,
    -2.87372f32,
    -0.62626f32,
    0.09585f32,
    -0.75257f32,
    0.10057f32,
    1.43474f32,
    0.89450f32,
    0.75900f32,
    1.11147f32,
    1.00558f32,
    0.25886f32,
    2.22095f32,
    -0.17926f32,
    0.57161f32,
    0.39546f32,
    0.47846f32,
    0.40452f32,
    0.54298f32,
    0.45814f32,
    -3.62788f32,
    -3.02374f32,
    0.03716f32,
    -0.13937f32,
    -0.09415f32,
    -0.12463f32,
    0.05682f32,
    0.03672f32,
    1.20746f32,
    1.25003f32,
    1.27071f32,
    1.31883f32,
    1.27473f32,
    1.34943f32,
    1.23158f32,
    0.09039f32,
    0.19388f32,
    0.63420f32,
    2.79612f32,
    0.93803f32,
    -0.11323f32,
    -0.02027f32,
    0.41286f32,
    -0.05979f32,
    -3.80705f32,
    -0.52451f32,
    -0.77098f32,
    -0.68132f32,
    -0.65559f32,
    -0.60975f32,
    -1.26165f32,
    0.25582f32,
    0.05346f32,
    0.61403f32,
    0.32140f32,
    -2.39831f32,
    -1.42355f32,
    1.30541f32,
    1.02361f32,
    0.12930f32,
    -1.61469f32,
    -0.77036f32,
    -0.59144f32,
    1.27769f32,
    1.52068f32,
    0.82137f32,
    1.83159f32,
    -0.66626f32,
    -0.69806f32,
    -1.00564f32,
    -0.85995f32,
    -0.90889f32,
    -0.84412f32,
    -0.85712f32,
    -1.29848f32,
    0.39308f32,
];
static av1_tx_type_nn_bias_8x8_ver_layer0: [f32; 16] = [
    -0.14868f32,
    -0.48343f32,
    3.94416f32,
    -0.78037f32,
    -1.33789f32,
    -0.60611f32,
    0.51793f32,
    0.44030f32,
    -0.71563f32,
    0.22561f32,
    -1.19083f32,
    -0.46149f32,
    0.83015f32,
    0.06024f32,
    1.17180f32,
    0.65122f32,
];
static av1_tx_type_nn_weights_8x8_ver_layer1: [f32; 64] = [
    -1.42711f32,
    -0.21683f32,
    2.12061f32,
    0.20489f32,
    -0.50228f32,
    -0.24770f32,
    0.23391f32,
    1.03470f32,
    -0.44847f32,
    -0.63225f32,
    -0.21583f32,
    -0.06467f32,
    -0.21892f32,
    -0.07786f32,
    1.43322f32,
    0.00280f32,
    -1.53057f32,
    -0.18912f32,
    1.95333f32,
    0.31151f32,
    -2.07601f32,
    0.06776f32,
    0.25529f32,
    0.94800f32,
    -1.11453f32,
    -0.20594f32,
    -0.13281f32,
    0.01485f32,
    0.17650f32,
    -0.07955f32,
    1.43734f32,
    -0.23193f32,
    -2.06463f32,
    -0.21238f32,
    2.13707f32,
    0.30351f32,
    0.27594f32,
    -0.36245f32,
    0.19539f32,
    0.91045f32,
    -0.24068f32,
    -0.37616f32,
    0.88792f32,
    0.02947f32,
    -0.16903f32,
    -0.04932f32,
    1.51293f32,
    -0.95967f32,
    -1.62903f32,
    0.05326f32,
    2.30703f32,
    0.64445f32,
    -1.09464f32,
    -0.16623f32,
    1.00240f32,
    0.07548f32,
    -0.50406f32,
    0.63854f32,
    1.02340f32,
    0.49833f32,
    0.13671f32,
    0.26722f32,
    2.09516f32,
    -0.41305f32,
];
static av1_tx_type_nn_bias_8x8_ver_layer1: [f32; 4] =
    [2.14067f32, 2.76699f32, 2.04233f32, 1.34803f32];
static av1_tx_type_nnconfig_8x8_ver: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 8,
    num_outputs: 4,
    num_hidden_layers: 1,
    num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_8x8_ver_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_8x8_ver_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_8x8_ver_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_8x8_ver_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_type_nn_weights_8x16_hor_layer0: [f32; 128] = [
    -1.61872f32,
    -1.58520f32,
    -1.41236f32,
    -1.53255f32,
    -1.59794f32,
    -1.25769f32,
    -1.90043f32,
    0.73431f32,
    1.10135f32,
    0.47054f32,
    0.43230f32,
    -0.43009f32,
    -0.09135f32,
    -0.07289f32,
    -0.38785f32,
    1.23775f32,
    -0.35312f32,
    0.73789f32,
    0.88864f32,
    0.75957f32,
    0.62579f32,
    0.46974f32,
    0.21851f32,
    1.63821f32,
    -2.27289f32,
    -0.68522f32,
    -0.69814f32,
    -0.84368f32,
    -0.91320f32,
    -0.63055f32,
    -1.03296f32,
    0.55778f32,
    -0.00071f32,
    1.27539f32,
    1.60068f32,
    1.40975f32,
    0.97372f32,
    0.92843f32,
    1.90853f32,
    0.12626f32,
    1.71953f32,
    1.41978f32,
    -0.12234f32,
    -1.27058f32,
    0.76207f32,
    0.02495f32,
    -0.67038f32,
    -0.05255f32,
    1.72923f32,
    1.47630f32,
    1.47058f32,
    1.47614f32,
    1.49354f32,
    1.66131f32,
    1.50801f32,
    0.17145f32,
    -2.30947f32,
    -2.10850f32,
    -1.25636f32,
    -0.24900f32,
    0.72602f32,
    1.26572f32,
    0.97865f32,
    -0.65466f32,
    1.31129f32,
    0.26916f32,
    0.12139f32,
    -0.12761f32,
    -0.39143f32,
    -0.28134f32,
    0.06584f32,
    2.24418f32,
    0.22516f32,
    0.05011f32,
    -0.01671f32,
    -0.29476f32,
    -0.40326f32,
    0.21138f32,
    -0.11573f32,
    -0.31154f32,
    -0.36828f32,
    0.03694f32,
    -0.07172f32,
    -0.63419f32,
    -3.14351f32,
    -1.23125f32,
    0.65311f32,
    -0.11406f32,
    1.97287f32,
    -0.10422f32,
    0.83896f32,
    0.85033f32,
    0.49724f32,
    0.80482f32,
    0.51454f32,
    1.06447f32,
    0.76693f32,
    0.72599f32,
    -0.78573f32,
    -0.53950f32,
    0.40894f32,
    0.00086f32,
    0.10784f32,
    -0.70498f32,
    1.16395f32,
    1.14597f32,
    1.13496f32,
    1.12177f32,
    1.02100f32,
    -1.37574f32,
    -2.97144f32,
    0.33899f32,
    0.42013f32,
    0.86327f32,
    2.31983f32,
    2.04008f32,
    0.95503f32,
    0.15081f32,
    0.11530f32,
    -0.02574f32,
    -4.77119f32,
    0.13257f32,
    -0.01704f32,
    -0.23087f32,
    -0.00825f32,
    0.07029f32,
    -0.28136f32,
    0.42556f32,
];
static av1_tx_type_nn_bias_8x16_hor_layer0: [f32; 16] = [
    0.93617f32,
    -0.24000f32,
    -1.26821f32,
    0.78780f32,
    0.13690f32,
    -0.21948f32,
    -1.45162f32,
    0.44584f32,
    -1.92582f32,
    -0.23169f32,
    0.56004f32,
    -1.19937f32,
    1.81560f32,
    -1.02643f32,
    -0.81690f32,
    0.08302f32,
];
static av1_tx_type_nn_weights_8x16_hor_layer1: [f32; 64] = [
    0.06696f32,
    -0.11538f32,
    -1.42029f32,
    0.32965f32,
    0.81046f32,
    0.01146f32,
    1.20945f32,
    -0.16899f32,
    0.53224f32,
    -0.40232f32,
    0.01786f32,
    -0.73242f32,
    1.29750f32,
    1.95185f32,
    0.70143f32,
    1.43287f32,
    0.76220f32,
    0.79937f32,
    -1.79011f32,
    -1.15178f32,
    0.42526f32,
    -0.67519f32,
    0.77267f32,
    -0.30697f32,
    2.46004f32,
    -0.49828f32,
    0.02875f32,
    1.09972f32,
    1.47662f32,
    0.61719f32,
    0.61417f32,
    -0.12363f32,
    2.53048f32,
    0.00418f32,
    -1.38964f32,
    0.88117f32,
    0.39239f32,
    -0.19347f32,
    -2.58600f32,
    -0.33715f32,
    1.09323f32,
    -0.32127f32,
    0.02456f32,
    -0.19125f32,
    1.12728f32,
    0.66502f32,
    0.34296f32,
    1.14897f32,
    0.29967f32,
    1.19209f32,
    0.22108f32,
    -0.11975f32,
    1.49776f32,
    -1.34624f32,
    -2.58478f32,
    -1.34632f32,
    1.53207f32,
    0.45634f32,
    -1.48476f32,
    0.17489f32,
    0.71790f32,
    -2.12086f32,
    -1.21778f32,
    -1.31243f32,
];
static av1_tx_type_nn_bias_8x16_hor_layer1: [f32; 4] =
    [0.83359f32, 1.06875f32, 1.77645f32, 1.49570f32];
static av1_tx_type_nnconfig_8x16_hor: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 8,
    num_outputs: 4,
    num_hidden_layers: 1,
    num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_8x16_hor_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_8x16_hor_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_8x16_hor_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_8x16_hor_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_type_nn_weights_8x16_ver_layer0: [f32; 128] = [
    0.32858f32,
    -1.28887f32,
    0.25632f32,
    -0.05262f32,
    2.69203f32,
    -0.07004f32,
    1.37337f32,
    -0.05725f32,
    -0.05659f32,
    0.05592f32,
    0.01039f32,
    -0.29343f32,
    1.58628f32,
    -0.30003f32,
    -3.43118f32,
    0.00272f32,
    1.70928f32,
    -0.76348f32,
    0.05889f32,
    -0.03263f32,
    -0.07724f32,
    0.03523f32,
    -0.19890f32,
    1.18005f32,
    -0.03605f32,
    -0.20530f32,
    -4.00733f32,
    0.10210f32,
    -0.05368f32,
    -0.17650f32,
    -0.15317f32,
    0.06499f32,
    0.56705f32,
    1.04341f32,
    0.62890f32,
    0.73451f32,
    -0.22199f32,
    0.86659f32,
    0.78443f32,
    -0.61664f32,
    -0.50606f32,
    0.30247f32,
    0.14455f32,
    0.39276f32,
    0.49203f32,
    0.65019f32,
    0.12269f32,
    1.64080f32,
    1.68289f32,
    1.42694f32,
    1.60825f32,
    1.58501f32,
    1.47252f32,
    1.62589f32,
    1.48218f32,
    0.17726f32,
    -0.04884f32,
    0.35376f32,
    -0.04796f32,
    0.32589f32,
    0.35087f32,
    0.35258f32,
    -0.46103f32,
    -0.31176f32,
    -0.05203f32,
    0.07247f32,
    -0.26756f32,
    0.22019f32,
    0.03412f32,
    0.33773f32,
    0.29811f32,
    -0.11140f32,
    0.12831f32,
    -0.44673f32,
    -0.09858f32,
    0.07889f32,
    0.15137f32,
    0.00347f32,
    -0.23394f32,
    0.08886f32,
    -0.31201f32,
    -0.79912f32,
    -0.51092f32,
    0.14123f32,
    -1.09599f32,
    -4.26020f32,
    -0.68675f32,
    -0.02842f32,
    -1.54538f32,
    -1.28977f32,
    -1.30558f32,
    -1.21074f32,
    -1.37142f32,
    -1.14743f32,
    -1.85397f32,
    0.82985f32,
    -0.30681f32,
    0.04494f32,
    -0.24023f32,
    -4.18053f32,
    -0.16096f32,
    -0.55492f32,
    -0.27882f32,
    0.05829f32,
    -0.41224f32,
    -2.52088f32,
    -0.56162f32,
    -1.04547f32,
    -1.70685f32,
    -0.28842f32,
    -1.43673f32,
    -0.01468f32,
    -3.20585f32,
    -0.69120f32,
    -0.43931f32,
    -0.46270f32,
    -0.65885f32,
    -0.55884f32,
    -0.75138f32,
    0.36381f32,
    -5.70858f32,
    -0.14548f32,
    -0.15745f32,
    -0.11812f32,
    -0.07605f32,
    -0.07693f32,
    -0.12236f32,
    0.16075f32,
];
static av1_tx_type_nn_bias_8x16_ver_layer0: [f32; 16] = [
    -0.35385f32,
    0.30491f32,
    -0.90011f32,
    0.42941f32,
    1.20928f32,
    -0.88331f32,
    -1.48818f32,
    -0.34785f32,
    -0.32668f32,
    -0.22695f32,
    0.89188f32,
    0.65521f32,
    0.57598f32,
    0.99819f32,
    0.75175f32,
    0.17044f32,
];
static av1_tx_type_nn_weights_8x16_ver_layer1: [f32; 64] = [
    -0.62913f32,
    -0.34304f32,
    0.42963f32,
    -0.17440f32,
    -1.44092f32,
    0.69142f32,
    -1.36067f32,
    0.52211f32,
    0.44658f32,
    -0.26501f32,
    -0.41657f32,
    0.34428f32,
    -0.34390f32,
    -0.58567f32,
    -0.84097f32,
    -1.96311f32,
    -0.37215f32,
    -0.22250f32,
    -1.23811f32,
    -0.07247f32,
    -0.81731f32,
    0.58755f32,
    -1.30559f32,
    0.39551f32,
    0.41743f32,
    -0.09940f32,
    -0.33230f32,
    0.14458f32,
    -0.25139f32,
    -0.54517f32,
    0.13469f32,
    -0.38157f32,
    -0.39109f32,
    -0.18205f32,
    0.06834f32,
    -0.08395f32,
    -0.92187f32,
    0.56724f32,
    1.44381f32,
    0.53226f32,
    -0.22356f32,
    0.12285f32,
    -0.29418f32,
    -1.86749f32,
    -0.22372f32,
    -0.60204f32,
    -0.87746f32,
    -1.16936f32,
    0.56884f32,
    0.62641f32,
    -0.11823f32,
    1.00395f32,
    1.64794f32,
    -0.64535f32,
    2.29322f32,
    -0.23397f32,
    0.17251f32,
    -0.35927f32,
    0.65631f32,
    -0.26812f32,
    0.80128f32,
    0.85748f32,
    0.47404f32,
    2.20547f32,
];
static av1_tx_type_nn_bias_8x16_ver_layer1: [f32; 4] =
    [-0.44080f32, -1.67455f32, -1.46332f32, -6.13206f32];
static av1_tx_type_nnconfig_8x16_ver: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 8,
    num_outputs: 4,
    num_hidden_layers: 1,
    num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_8x16_ver_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_8x16_ver_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_8x16_ver_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_8x16_ver_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_type_nn_weights_16x8_hor_layer0: [f32; 128] = [
    0.02600f32,
    0.09786f32,
    -1.05107f32,
    -0.35594f32,
    -0.15658f32,
    2.99828f32,
    -0.07106f32,
    -0.10101f32,
    -0.14412f32,
    -0.83790f32,
    -0.19434f32,
    2.28368f32,
    1.91727f32,
    -0.00956f32,
    -0.90640f32,
    0.09174f32,
    1.58895f32,
    1.38945f32,
    1.49431f32,
    1.51381f32,
    1.44803f32,
    1.53544f32,
    1.44694f32,
    0.17753f32,
    1.69735f32,
    -0.78652f32,
    0.31092f32,
    -0.23736f32,
    0.02231f32,
    -0.09884f32,
    -0.00493f32,
    1.21189f32,
    -1.94382f32,
    -0.34629f32,
    -0.58309f32,
    0.72291f32,
    -0.30056f32,
    0.90660f32,
    -0.57495f32,
    3.07809f32,
    0.73644f32,
    1.43050f32,
    1.34356f32,
    -0.66554f32,
    0.50102f32,
    -0.64305f32,
    0.42044f32,
    -1.66165f32,
    -0.05733f32,
    -2.51402f32,
    -1.01067f32,
    -0.33390f32,
    -0.32986f32,
    -0.92431f32,
    1.86281f32,
    -0.07290f32,
    -0.26290f32,
    -0.68941f32,
    1.81156f32,
    0.66125f32,
    -2.09974f32,
    0.17032f32,
    -0.67461f32,
    -0.00876f32,
    -1.50154f32,
    1.17153f32,
    1.00377f32,
    0.33022f32,
    0.74689f32,
    0.42878f32,
    0.61725f32,
    -0.83967f32,
    0.09467f32,
    -0.39892f32,
    0.33863f32,
    0.10656f32,
    -0.09249f32,
    -0.39757f32,
    0.48481f32,
    -0.35162f32,
    1.47014f32,
    1.67827f32,
    -1.84051f32,
    0.16291f32,
    -0.50135f32,
    -2.29911f32,
    -0.42217f32,
    -0.13358f32,
    1.45899f32,
    -0.14743f32,
    -0.02763f32,
    -0.28003f32,
    -0.01364f32,
    0.21014f32,
    -0.29026f32,
    -0.20198f32,
    1.38782f32,
    0.56731f32,
    0.27489f32,
    0.43227f32,
    0.41326f32,
    0.42721f32,
    0.87720f32,
    -1.90067f32,
    -5.04951f32,
    -0.17638f32,
    -0.58119f32,
    -0.08954f32,
    -0.13692f32,
    -0.12325f32,
    -0.38548f32,
    0.66462f32,
    -1.42377f32,
    -1.21917f32,
    -1.38193f32,
    -1.36539f32,
    -1.39378f32,
    -1.19629f32,
    -1.59812f32,
    0.28689f32,
    0.32394f32,
    0.52128f32,
    0.01013f32,
    -0.28948f32,
    -0.26293f32,
    -0.44331f32,
    -0.36570f32,
    -0.50757f32,
];
static av1_tx_type_nn_bias_16x8_hor_layer0: [f32; 16] = [
    -0.08696f32,
    -0.22110f32,
    -1.43604f32,
    -1.00451f32,
    -1.51029f32,
    0.63736f32,
    0.45260f32,
    0.16229f32,
    4.01393f32,
    -0.21748f32,
    0.36411f32,
    -0.08764f32,
    -0.12329f32,
    0.08986f32,
    1.08117f32,
    -0.00220f32,
];
static av1_tx_type_nn_weights_16x8_hor_layer1: [f32; 64] = [
    0.55824f32,
    -0.14648f32,
    0.81947f32,
    -0.45867f32,
    -1.86078f32,
    -0.17291f32,
    0.34849f32,
    0.15153f32,
    1.75625f32,
    -0.25760f32,
    0.72015f32,
    -0.30059f32,
    -0.57975f32,
    0.07609f32,
    -0.02036f32,
    0.07912f32,
    0.57080f32,
    -0.13792f32,
    0.74184f32,
    -0.87669f32,
    -1.87572f32,
    -0.27270f32,
    0.39751f32,
    0.19652f32,
    2.03514f32,
    -0.32944f32,
    0.76251f32,
    0.04399f32,
    -0.63175f32,
    0.37420f32,
    0.08309f32,
    0.04466f32,
    0.60255f32,
    -0.12820f32,
    1.66065f32,
    -0.59496f32,
    -1.94794f32,
    -0.14847f32,
    0.39424f32,
    0.16273f32,
    1.80587f32,
    0.41197f32,
    0.74691f32,
    -0.21217f32,
    -0.63173f32,
    0.09510f32,
    -0.35538f32,
    -0.04407f32,
    0.92847f32,
    0.20141f32,
    1.68680f32,
    -0.56528f32,
    -2.26960f32,
    0.12978f32,
    0.73748f32,
    0.42438f32,
    2.00673f32,
    -0.40189f32,
    0.95423f32,
    0.23234f32,
    -0.80953f32,
    0.65814f32,
    0.49444f32,
    -0.23347f32,
];
static av1_tx_type_nn_bias_16x8_hor_layer1: [f32; 4] =
    [3.57175f32, 2.42612f32, 3.31259f32, 2.08287f32];
static av1_tx_type_nnconfig_16x8_hor: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 8,
    num_outputs: 4,
    num_hidden_layers: 1,
    num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_16x8_hor_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_16x8_hor_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_16x8_hor_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_16x8_hor_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_type_nn_weights_16x8_ver_layer0: [f32; 128] = [
    0.46633f32,
    1.55328f32,
    -0.11230f32,
    -0.29571f32,
    0.18814f32,
    -1.52430f32,
    -2.34660f32,
    0.08644f32,
    -1.97718f32,
    -1.29140f32,
    -1.12262f32,
    -1.12985f32,
    -1.25911f32,
    -0.96506f32,
    -1.57129f32,
    0.96021f32,
    1.34192f32,
    1.28623f32,
    1.21655f32,
    1.28758f32,
    1.25482f32,
    1.30195f32,
    1.19190f32,
    0.09310f32,
    0.52072f32,
    0.91487f32,
    1.24100f32,
    1.61236f32,
    1.72166f32,
    2.20750f32,
    1.62379f32,
    -1.43936f32,
    0.50665f32,
    0.40213f32,
    0.66502f32,
    -1.66699f32,
    -3.07618f32,
    0.05877f32,
    0.60987f32,
    -0.09995f32,
    -0.10916f32,
    0.48049f32,
    0.23812f32,
    0.39847f32,
    -0.21682f32,
    -0.63455f32,
    0.33453f32,
    -0.67939f32,
    -4.14355f32,
    -0.62756f32,
    -0.22502f32,
    -0.17215f32,
    0.01062f32,
    0.27049f32,
    -0.10748f32,
    0.30945f32,
    2.72445f32,
    -0.89181f32,
    -0.06800f32,
    0.20595f32,
    -0.73385f32,
    0.04071f32,
    -1.30294f32,
    1.83507f32,
    0.92570f32,
    0.69609f32,
    0.76285f32,
    0.69892f32,
    0.76409f32,
    0.63104f32,
    0.73397f32,
    1.09575f32,
    -0.20129f32,
    -0.24022f32,
    -0.24599f32,
    -0.59107f32,
    -0.88755f32,
    -0.68987f32,
    -0.75495f32,
    -1.31002f32,
    -1.30237f32,
    -0.94093f32,
    -2.15678f32,
    -1.49303f32,
    -1.17498f32,
    -1.39952f32,
    -0.91270f32,
    -0.05587f32,
    1.02381f32,
    -0.75580f32,
    -0.65263f32,
    -0.78996f32,
    -0.71075f32,
    -0.71018f32,
    -0.70350f32,
    -1.26196f32,
    2.34208f32,
    -0.53611f32,
    0.19752f32,
    -0.16842f32,
    -0.24828f32,
    0.21857f32,
    0.08222f32,
    -2.55894f32,
    -1.75702f32,
    0.11394f32,
    1.03083f32,
    0.79972f32,
    -1.54112f32,
    -1.82341f32,
    -0.57597f32,
    -0.02077f32,
    -0.39616f32,
    -0.00995f32,
    -0.12809f32,
    0.01188f32,
    -0.25117f32,
    0.09202f32,
    0.09336f32,
    -0.05614f32,
    -0.30039f32,
    0.25834f32,
    1.19944f32,
    1.22533f32,
    0.92330f32,
    0.75967f32,
    -0.81945f32,
    -0.41647f32,
];
static av1_tx_type_nn_bias_16x8_ver_layer0: [f32; 16] = [
    0.17841f32,
    0.67315f32,
    -1.24450f32,
    3.13859f32,
    0.16203f32,
    -0.14992f32,
    0.29553f32,
    -1.15567f32,
    -0.71421f32,
    1.15977f32,
    1.14585f32,
    3.02460f32,
    -0.04510f32,
    0.48000f32,
    -0.09354f32,
    -0.42422f32,
];
static av1_tx_type_nn_weights_16x8_ver_layer1: [f32; 64] = [
    0.29912f32,
    -0.10009f32,
    -1.11478f32,
    1.76812f32,
    -0.27719f32,
    0.52148f32,
    0.17622f32,
    -1.17116f32,
    0.73397f32,
    -0.69279f32,
    -0.11080f32,
    1.53751f32,
    -1.42003f32,
    0.14731f32,
    0.13592f32,
    -0.04883f32,
    0.39186f32,
    -0.13655f32,
    -0.43994f32,
    1.82759f32,
    -0.25601f32,
    -0.15018f32,
    0.51920f32,
    -1.56070f32,
    0.31683f32,
    -0.79367f32,
    -0.02904f32,
    1.28637f32,
    -1.15203f32,
    0.26627f32,
    0.42828f32,
    -0.24258f32,
    0.38647f32,
    -0.83352f32,
    0.32553f32,
    2.09522f32,
    -0.26822f32,
    -0.42191f32,
    0.32825f32,
    -1.30748f32,
    1.50551f32,
    -0.52669f32,
    0.20045f32,
    1.69318f32,
    -1.47839f32,
    0.30802f32,
    -0.07290f32,
    -0.28106f32,
    0.68192f32,
    -0.15522f32,
    1.12579f32,
    2.21921f32,
    0.09720f32,
    -0.50265f32,
    0.83165f32,
    -1.31721f32,
    0.72422f32,
    -1.24952f32,
    0.61653f32,
    2.04117f32,
    -1.42406f32,
    0.52568f32,
    -0.46180f32,
    -0.00873f32,
];
static av1_tx_type_nn_bias_16x8_ver_layer1: [f32; 4] =
    [3.34981f32, 3.74710f32, 1.38339f32, 0.45176f32];
static av1_tx_type_nnconfig_16x8_ver: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 8,
    num_outputs: 4,
    num_hidden_layers: 1,
    num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_16x8_ver_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_16x8_ver_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_16x8_ver_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_16x8_ver_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_type_nn_weights_16x16_layer0: [f32; 128] = [
    1.26592f32,
    1.36313f32,
    1.30956f32,
    1.29926f32,
    1.48816f32,
    1.68851f32,
    1.32000f32,
    0.13321f32,
    -0.22477f32,
    -0.88906f32,
    -0.19622f32,
    1.69605f32,
    1.22180f32,
    -1.57771f32,
    -1.15765f32,
    0.05710f32,
    -1.13355f32,
    -0.85486f32,
    -0.99971f32,
    -0.91571f32,
    -1.06031f32,
    -0.77952f32,
    -1.15723f32,
    1.17809f32,
    1.35602f32,
    -0.05243f32,
    -0.37596f32,
    0.26108f32,
    0.17611f32,
    -0.10323f32,
    0.77279f32,
    -0.48911f32,
    -0.79308f32,
    0.55112f32,
    0.43918f32,
    0.27872f32,
    0.28714f32,
    0.45830f32,
    1.05689f32,
    0.03705f32,
    -2.49975f32,
    -0.01940f32,
    0.05709f32,
    0.07942f32,
    -0.13290f32,
    -0.10359f32,
    0.00143f32,
    0.37303f32,
    0.96470f32,
    0.53293f32,
    1.14459f32,
    0.89185f32,
    0.43378f32,
    0.47764f32,
    0.90924f32,
    0.15279f32,
    -0.15361f32,
    0.02949f32,
    0.42240f32,
    0.68143f32,
    0.89588f32,
    0.73754f32,
    0.10974f32,
    1.57755f32,
    -0.39870f32,
    -0.32914f32,
    0.35638f32,
    0.34991f32,
    -0.00003f32,
    -0.23373f32,
    0.29630f32,
    -0.76699f32,
    -0.01356f32,
    0.04234f32,
    0.84253f32,
    1.92078f32,
    0.93160f32,
    0.71993f32,
    0.71604f32,
    0.76455f32,
    -1.59782f32,
    0.32332f32,
    1.11628f32,
    0.33062f32,
    -0.03728f32,
    -0.05710f32,
    0.80447f32,
    -0.14719f32,
    1.34658f32,
    -0.05718f32,
    0.64015f32,
    0.21926f32,
    0.41653f32,
    0.12720f32,
    0.54092f32,
    1.39411f32,
    1.81819f32,
    -0.24513f32,
    0.00955f32,
    0.38011f32,
    -0.57787f32,
    -0.41759f32,
    0.68834f32,
    -0.31783f32,
    -0.40607f32,
    -0.10107f32,
    -0.79374f32,
    0.75599f32,
    -0.16282f32,
    -0.14490f32,
    -0.20783f32,
    -0.55019f32,
    -0.13793f32,
    -0.22293f32,
    0.18305f32,
    0.12445f32,
    0.56830f32,
    0.24567f32,
    0.09278f32,
    0.70803f32,
    0.35803f32,
    -1.52676f32,
    -0.89624f32,
    0.77665f32,
    0.19877f32,
    0.77175f32,
    0.50355f32,
    0.08592f32,
];
static av1_tx_type_nn_bias_16x16_layer0: [f32; 16] = [
    -1.31834f32,
    0.14346f32,
    -0.10062f32,
    0.84489f32,
    0.95617f32,
    -0.06720f32,
    -0.68502f32,
    -0.91442f32,
    -0.31932f32,
    0.25276f32,
    -0.15138f32,
    -1.57661f32,
    -0.14062f32,
    -0.42120f32,
    0.94573f32,
    -0.09287f32,
];
static av1_tx_type_nn_weights_16x16_layer1: [f32; 64] = [
    -1.80333f32,
    -1.06353f32,
    0.55139f32,
    0.74644f32,
    0.13747f32,
    -0.93018f32,
    -0.10286f32,
    0.67133f32,
    0.24460f32,
    1.44583f32,
    0.02173f32,
    0.26037f32,
    -0.73687f32,
    0.19566f32,
    0.61846f32,
    -0.58601f32,
    -1.03196f32,
    -0.74415f32,
    0.30041f32,
    -0.41967f32,
    1.08740f32,
    0.96224f32,
    -0.59139f32,
    0.03813f32,
    0.05403f32,
    1.33427f32,
    -0.54375f32,
    -1.92181f32,
    0.54704f32,
    0.13608f32,
    0.22151f32,
    -0.38076f32,
    1.18390f32,
    -0.77508f32,
    -1.84283f32,
    1.00894f32,
    0.62318f32,
    -0.15296f32,
    1.27600f32,
    0.22822f32,
    0.12751f32,
    0.93910f32,
    -0.28502f32,
    0.53912f32,
    -0.96889f32,
    0.10182f32,
    0.81508f32,
    -0.43028f32,
    2.67386f32,
    0.52204f32,
    0.49820f32,
    -0.41711f32,
    1.05038f32,
    1.12192f32,
    0.74349f32,
    -0.75417f32,
    -0.03718f32,
    -0.35769f32,
    0.89651f32,
    0.63236f32,
    0.54215f32,
    -0.07894f32,
    0.48274f32,
    1.08829f32,
];
static av1_tx_type_nn_bias_16x16_layer1: [f32; 4] =
    [0.81986f32, 1.26865f32, 0.11118f32, 2.48404f32];
static av1_tx_type_nnconfig_16x16: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 8,
    num_outputs: 4,
    num_hidden_layers: 1,
    num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_16x16_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_16x16_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_16x16_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_16x16_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_type_nn_weights_4x16_hor_layer0: [f32; 32] = [
    0.36539f32,
    0.25667f32,
    0.01491f32,
    -0.21959f32,
    2.55105f32,
    0.17615f32,
    1.79884f32,
    1.65936f32,
    -0.44363f32,
    0.00706f32,
    -0.68004f32,
    -0.64360f32,
    1.75760f32,
    1.91906f32,
    1.47682f32,
    0.09650f32,
    -3.59244f32,
    -0.35004f32,
    0.93295f32,
    0.25806f32,
    -0.08154f32,
    0.79332f32,
    0.79535f32,
    1.09467f32,
    1.57855f32,
    -0.51359f32,
    0.90553f32,
    -1.67744f32,
    -1.74563f32,
    -0.88830f32,
    -1.77603f32,
    2.15935f32,
];
static av1_tx_type_nn_bias_4x16_hor_layer0: [f32; 8] = [
    -0.36435f32,
    -2.22731f32,
    -0.00837f32,
    -1.34546f32,
    0.62806f32,
    -0.20675f32,
    4.91940f32,
    -0.56079f32,
];
static av1_tx_type_nn_weights_4x16_hor_layer1: [f32; 32] = [
    -0.57191f32,
    -1.46418f32,
    0.67331f32,
    -1.15027f32,
    0.46288f32,
    0.81251f32,
    2.51768f32,
    -0.27147f32,
    0.00761f32,
    -2.15214f32,
    -0.69650f32,
    -0.50808f32,
    0.92832f32,
    0.45668f32,
    2.34201f32,
    -0.52941f32,
    0.51008f32,
    -1.55496f32,
    -0.01371f32,
    -0.12356f32,
    0.66624f32,
    0.88043f32,
    2.64862f32,
    -1.28024f32,
    -0.17578f32,
    -1.80034f32,
    -0.32217f32,
    0.89519f32,
    1.28413f32,
    -0.30326f32,
    2.45329f32,
    -0.83335f32,
];
static av1_tx_type_nn_bias_4x16_hor_layer1: [f32; 4] =
    [2.33198f32, 3.36245f32, 1.62603f32, 2.91056f32];
static av1_tx_type_nnconfig_4x16_hor: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 4,
    num_outputs: 4,
    num_hidden_layers: 1,
    num_hidden_nodes: [8, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_4x16_hor_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_4x16_hor_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_4x16_hor_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_4x16_hor_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_type_nn_weights_4x16_ver_layer0: [f32; 128] = [
    1.61392f32,
    1.41239f32,
    1.47646f32,
    1.47325f32,
    1.46110f32,
    1.49208f32,
    1.49414f32,
    0.12835f32,
    -0.76986f32,
    0.07087f32,
    -0.24572f32,
    -0.93168f32,
    3.07935f32,
    -0.18183f32,
    -0.09831f32,
    -0.07703f32,
    -0.03222f32,
    -0.25473f32,
    -0.06090f32,
    2.93713f32,
    -0.38711f32,
    -0.12884f32,
    -0.18329f32,
    -0.06262f32,
    -0.00327f32,
    -0.02930f32,
    -0.01641f32,
    -0.00622f32,
    -0.03305f32,
    -4.07069f32,
    -2.76643f32,
    0.04413f32,
    -1.03176f32,
    -0.19217f32,
    -0.44980f32,
    -2.48615f32,
    -2.58112f32,
    -0.87695f32,
    0.16187f32,
    -0.04891f32,
    -0.06854f32,
    1.08104f32,
    0.75245f32,
    1.49302f32,
    0.63363f32,
    1.45715f32,
    0.92574f32,
    1.72029f32,
    0.33326f32,
    3.86646f32,
    0.04422f32,
    0.41019f32,
    0.36212f32,
    0.56600f32,
    -1.01552f32,
    0.05128f32,
    0.40454f32,
    -1.05100f32,
    -0.47461f32,
    -1.33168f32,
    -0.46145f32,
    -1.36870f32,
    -0.88838f32,
    -1.05358f32,
    -0.18537f32,
    -0.34357f32,
    -0.03698f32,
    0.68905f32,
    0.41010f32,
    0.31223f32,
    -0.43382f32,
    -0.74715f32,
    2.03366f32,
    -0.30419f32,
    0.45747f32,
    0.09526f32,
    0.31678f32,
    0.22915f32,
    0.21832f32,
    1.26385f32,
    -0.06814f32,
    -0.71417f32,
    -1.18947f32,
    0.03762f32,
    0.10936f32,
    2.97396f32,
    -0.42638f32,
    -0.03123f32,
    -5.49756f32,
    -0.17029f32,
    -0.11323f32,
    0.05173f32,
    -0.44274f32,
    -0.15738f32,
    0.11311f32,
    0.43872f32,
    0.16837f32,
    -0.52849f32,
    2.90050f32,
    -0.54735f32,
    -0.29591f32,
    1.24030f32,
    0.21696f32,
    -0.04443f32,
    -1.60877f32,
    -1.36365f32,
    -1.27432f32,
    -1.52060f32,
    -1.34397f32,
    -1.13371f32,
    -1.87554f32,
    0.80123f32,
    0.42820f32,
    -0.14157f32,
    -2.73963f32,
    -0.68040f32,
    -0.35236f32,
    0.14490f32,
    2.23477f32,
    0.01370f32,
    -0.20426f32,
    -1.51411f32,
    -0.72293f32,
    0.64516f32,
    0.97638f32,
    0.32616f32,
    -0.27975f32,
    -0.01149f32,
];
static av1_tx_type_nn_bias_4x16_ver_layer0: [f32; 16] = [
    -1.37863f32,
    -0.05763f32,
    -0.07041f32,
    0.15306f32,
    0.96026f32,
    -1.42105f32,
    -0.55822f32,
    1.04845f32,
    -0.17662f32,
    -1.25345f32,
    -0.11927f32,
    0.49845f32,
    -0.32530f32,
    0.73483f32,
    0.08322f32,
    -0.23890f32,
];
static av1_tx_type_nn_weights_4x16_ver_layer1: [f32; 64] = [
    0.27194f32,
    0.50607f32,
    0.49229f32,
    -0.48192f32,
    0.15667f32,
    -1.38891f32,
    0.38102f32,
    -0.58825f32,
    -0.07337f32,
    -0.52909f32,
    0.36975f32,
    0.28710f32,
    0.34992f32,
    -0.73630f32,
    0.30386f32,
    -0.58822f32,
    0.36127f32,
    0.57950f32,
    0.55878f32,
    -0.42796f32,
    0.19967f32,
    -1.45517f32,
    0.42529f32,
    -0.54630f32,
    -0.38169f32,
    -0.84899f32,
    0.41622f32,
    0.46935f32,
    0.39077f32,
    -0.75448f32,
    0.31698f32,
    -0.76187f32,
    0.97765f32,
    0.57052f32,
    0.55825f32,
    -0.54273f32,
    0.20466f32,
    -1.46347f32,
    0.41813f32,
    -0.55019f32,
    -0.19948f32,
    -0.57982f32,
    0.41206f32,
    0.32373f32,
    0.38537f32,
    -1.11657f32,
    0.32887f32,
    -0.76911f32,
    1.12259f32,
    0.72163f32,
    0.82603f32,
    0.37786f32,
    0.34976f32,
    -1.86642f32,
    0.59961f32,
    -0.16329f32,
    -0.36631f32,
    -0.56814f32,
    0.60410f32,
    0.53158f32,
    0.56389f32,
    -0.70508f32,
    0.51009f32,
    -0.56513f32,
];
static av1_tx_type_nn_bias_4x16_ver_layer1: [f32; 4] =
    [4.60896f32, 4.53551f32, 4.53124f32, 4.27435f32];
static av1_tx_type_nnconfig_4x16_ver: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 8,
    num_outputs: 4,
    num_hidden_layers: 1,
    num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_4x16_ver_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_4x16_ver_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_4x16_ver_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_4x16_ver_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_type_nn_weights_16x4_hor_layer0: [f32; 128] = [
    1.45347f32,
    -0.15743f32,
    0.44236f32,
    0.25808f32,
    0.33944f32,
    0.38678f32,
    0.24428f32,
    1.67287f32,
    0.09539f32,
    -0.42940f32,
    -0.31507f32,
    -0.00154f32,
    -2.98755f32,
    -2.27744f32,
    -0.49183f32,
    0.09333f32,
    -0.99026f32,
    -0.22157f32,
    0.53701f32,
    0.60447f32,
    0.15686f32,
    -0.04646f32,
    0.26341f32,
    2.12361f32,
    0.27090f32,
    -1.14716f32,
    -0.64146f32,
    -0.91604f32,
    -0.75335f32,
    -0.60056f32,
    -1.25084f32,
    1.68473f32,
    -3.24075f32,
    -4.03867f32,
    -2.07877f32,
    -0.02347f32,
    0.00333f32,
    -0.01259f32,
    -0.00465f32,
    0.02526f32,
    0.36286f32,
    -0.10324f32,
    2.12780f32,
    -0.74584f32,
    -1.05052f32,
    1.78467f32,
    -0.55065f32,
    -0.03326f32,
    2.46781f32,
    1.18349f32,
    0.96015f32,
    1.01696f32,
    1.10584f32,
    1.07263f32,
    1.11531f32,
    -1.06413f32,
    0.32389f32,
    -1.87360f32,
    -0.14435f32,
    1.77926f32,
    1.09966f32,
    -0.12680f32,
    -0.61386f32,
    -0.09724f32,
    -0.33095f32,
    1.12122f32,
    1.00791f32,
    1.52416f32,
    1.35004f32,
    1.32657f32,
    0.60950f32,
    -1.13538f32,
    -0.38654f32,
    0.06473f32,
    2.10669f32,
    0.27734f32,
    -0.38359f32,
    -1.91455f32,
    -1.22676f32,
    0.05786f32,
    0.97432f32,
    2.19967f32,
    0.50457f32,
    0.78976f32,
    0.95183f32,
    -0.32414f32,
    0.49437f32,
    -0.04506f32,
    0.18993f32,
    -0.07971f32,
    0.23889f32,
    -0.09872f32,
    -0.66036f32,
    0.05377f32,
    2.69638f32,
    -0.08259f32,
    -0.69210f32,
    -1.08296f32,
    -1.96504f32,
    -2.31947f32,
    -0.80161f32,
    -0.80456f32,
    -1.35556f32,
    -0.05323f32,
    -4.42658f32,
    -0.30732f32,
    -0.12043f32,
    0.11126f32,
    0.10771f32,
    -0.14956f32,
    -0.02218f32,
    0.41016f32,
    1.16599f32,
    1.14629f32,
    1.12881f32,
    1.18676f32,
    1.24677f32,
    1.28695f32,
    1.11270f32,
    0.08233f32,
    1.75440f32,
    0.49228f32,
    -0.34858f32,
    -0.17032f32,
    0.29288f32,
    0.47175f32,
    0.19055f32,
    -1.56413f32,
];
static av1_tx_type_nn_bias_16x4_hor_layer0: [f32; 16] = [
    -1.71227f32,
    0.47291f32,
    -0.97536f32,
    -0.66216f32,
    0.11729f32,
    -0.21451f32,
    2.75281f32,
    0.04318f32,
    2.03965f32,
    0.14618f32,
    -0.70483f32,
    -0.24517f32,
    1.14048f32,
    0.33308f32,
    -1.10886f32,
    0.41184f32,
];
static av1_tx_type_nn_weights_16x4_hor_layer1: [f32; 64] = [
    -1.17079f32,
    0.19096f32,
    -1.05753f32,
    -0.30803f32,
    -1.21680f32,
    -0.67255f32,
    1.60115f32,
    0.05972f32,
    1.44759f32,
    -0.04068f32,
    -0.26331f32,
    0.31400f32,
    0.96923f32,
    0.33443f32,
    -0.77215f32,
    -0.91316f32,
    -1.78928f32,
    0.21483f32,
    -1.24008f32,
    -0.46190f32,
    -0.12127f32,
    -0.62144f32,
    1.37593f32,
    0.08373f32,
    1.56215f32,
    0.00279f32,
    -0.14556f32,
    0.38710f32,
    0.96228f32,
    0.66433f32,
    -0.51798f32,
    -0.80738f32,
    -0.18539f32,
    0.19377f32,
    -1.03090f32,
    -1.51044f32,
    -0.59485f32,
    -0.62589f32,
    1.90742f32,
    0.09078f32,
    1.49113f32,
    0.00205f32,
    -0.15918f32,
    0.40827f32,
    1.08553f32,
    0.43431f32,
    0.33519f32,
    -1.12669f32,
    -1.10274f32,
    0.80004f32,
    -1.83599f32,
    -0.53134f32,
    2.00515f32,
    -0.32670f32,
    1.37124f32,
    0.51136f32,
    1.62563f32,
    0.24787f32,
    0.31757f32,
    0.81751f32,
    1.57262f32,
    0.83214f32,
    1.04661f32,
    -0.43819f32,
];
static av1_tx_type_nn_bias_16x4_hor_layer1: [f32; 4] =
    [2.32575f32, 2.75703f32, 1.12304f32, 2.15567f32];
static av1_tx_type_nnconfig_16x4_hor: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 8,
    num_outputs: 4,
    num_hidden_layers: 1,
    num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_16x4_hor_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_16x4_hor_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_16x4_hor_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_16x4_hor_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_type_nn_weights_16x4_ver_layer0: [f32; 32] = [
    0.26047f32,
    0.99930f32,
    1.16484f32,
    -0.28196f32,
    -2.67483f32,
    -0.21456f32,
    -0.16854f32,
    0.46375f32,
    1.47951f32,
    1.13735f32,
    1.12356f32,
    0.27385f32,
    0.50978f32,
    2.09967f32,
    -1.47386f32,
    0.01950f32,
    -0.06362f32,
    0.26014f32,
    1.04544f32,
    -0.03099f32,
    0.07478f32,
    -0.39701f32,
    0.05545f32,
    2.73633f32,
    -0.56305f32,
    -0.02208f32,
    -0.44517f32,
    -0.00897f32,
    -0.17967f32,
    -0.96622f32,
    0.42635f32,
    -1.04784f32,
];
static av1_tx_type_nn_bias_16x4_ver_layer0: [f32; 8] = [
    -0.52088f32,
    0.52844f32,
    -1.03655f32,
    -0.30974f32,
    2.59952f32,
    -1.93604f32,
    0.00000f32,
    2.51787f32,
];
static av1_tx_type_nn_weights_16x4_ver_layer1: [f32; 32] = [
    0.10916f32,
    -0.21219f32,
    -0.51340f32,
    0.69161f32,
    1.45988f32,
    -1.36942f32,
    -0.40899f32,
    1.05136f32,
    -0.08486f32,
    0.10008f32,
    -0.55304f32,
    0.88012f32,
    1.61177f32,
    -1.64507f32,
    0.63428f32,
    1.15130f32,
    -0.17287f32,
    -0.18592f32,
    -0.01143f32,
    0.88293f32,
    1.73326f32,
    -1.63624f32,
    0.09359f32,
    1.18393f32,
    0.26531f32,
    0.22378f32,
    0.15170f32,
    1.06965f32,
    1.26814f32,
    -1.93873f32,
    -0.00768f32,
    1.58309f32,
];
static av1_tx_type_nn_bias_16x4_ver_layer1: [f32; 4] =
    [2.34713f32, 1.68667f32, 1.25488f32, 1.69812f32];
static av1_tx_type_nnconfig_16x4_ver: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 4,
    num_outputs: 4,
    num_hidden_layers: 1,
    num_hidden_nodes: [8, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_16x4_ver_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_weights_16x4_ver_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_16x4_ver_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_type_nn_bias_16x4_ver_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_type_nnconfig_map_hor: [Option<&'static SyncNnConfig>; 19] = [
    Some(&av1_tx_type_nnconfig_4x4_hor),
    Some(&av1_tx_type_nnconfig_8x8_hor),
    Some(&av1_tx_type_nnconfig_16x16),
    None,
    None,
    Some(&av1_tx_type_nnconfig_4x8_hor),
    Some(&av1_tx_type_nnconfig_8x4_hor),
    Some(&av1_tx_type_nnconfig_8x16_hor),
    Some(&av1_tx_type_nnconfig_16x8_hor),
    None,
    None,
    None,
    None,
    Some(&av1_tx_type_nnconfig_4x16_hor),
    Some(&av1_tx_type_nnconfig_16x4_hor),
    None,
    None,
    None,
    None,
];
static av1_tx_type_nnconfig_map_ver: [Option<&'static SyncNnConfig>; 19] = [
    Some(&av1_tx_type_nnconfig_4x4_ver),
    Some(&av1_tx_type_nnconfig_8x8_ver),
    Some(&av1_tx_type_nnconfig_16x16),
    None,
    None,
    Some(&av1_tx_type_nnconfig_4x8_ver),
    Some(&av1_tx_type_nnconfig_8x4_ver),
    Some(&av1_tx_type_nnconfig_8x16_ver),
    Some(&av1_tx_type_nnconfig_16x8_ver),
    None,
    None,
    None,
    None,
    Some(&av1_tx_type_nnconfig_4x16_ver),
    Some(&av1_tx_type_nnconfig_16x4_ver),
    None,
    None,
    None,
    None,
];
static av1_tx_split_nn_weights_4x8_layer0: [f32; 128] = [
    0.068650f32,
    -0.732073f32,
    -0.040361f32,
    0.322550f32,
    -0.021123f32,
    0.212518f32,
    -0.350546f32,
    0.435987f32,
    -0.111756f32,
    -0.401568f32,
    0.069548f32,
    -0.313000f32,
    0.073918f32,
    -0.373805f32,
    -0.775810f32,
    -0.124753f32,
    0.181094f32,
    -0.602641f32,
    -0.026219f32,
    -0.350112f32,
    0.020599f32,
    -0.311752f32,
    -0.476482f32,
    -0.669465f32,
    -0.310921f32,
    0.348869f32,
    -0.115984f32,
    0.154250f32,
    0.200485f32,
    -0.016689f32,
    0.020392f32,
    0.413810f32,
    0.634064f32,
    -0.627530f32,
    0.399178f32,
    -0.012284f32,
    0.472030f32,
    0.091087f32,
    -0.706100f32,
    -0.447944f32,
    -0.274226f32,
    0.445656f32,
    0.309339f32,
    0.505522f32,
    0.038496f32,
    -0.152809f32,
    0.408684f32,
    -0.068151f32,
    0.271612f32,
    0.353233f32,
    -0.150365f32,
    0.075212f32,
    -0.035096f32,
    0.346615f32,
    0.124382f32,
    0.477072f32,
    0.216288f32,
    0.070548f32,
    -0.106362f32,
    0.681613f32,
    -0.145502f32,
    -0.218631f32,
    -0.099248f32,
    -0.001983f32,
    -0.196819f32,
    -0.969045f32,
    0.063009f32,
    -0.123053f32,
    0.104875f32,
    -0.137581f32,
    -0.282933f32,
    -0.003624f32,
    -0.315659f32,
    -0.333523f32,
    -0.503000f32,
    -0.100063f32,
    -0.536711f32,
    -0.059978f32,
    -0.670248f32,
    -0.353762f32,
    0.181109f32,
    0.289715f32,
    -0.071206f32,
    0.261141f32,
    0.052796f32,
    -0.114554f32,
    -0.139214f32,
    -0.261380f32,
    0.075984f32,
    -0.647925f32,
    -0.099528f32,
    -0.677814f32,
    0.015712f32,
    -0.389385f32,
    -0.095622f32,
    -0.165117f32,
    -0.109454f32,
    -0.175240f32,
    -0.393914f32,
    0.212330f32,
    0.037822f32,
    0.248280f32,
    0.180197f32,
    0.110493f32,
    -0.525727f32,
    -0.092329f32,
    -0.524029f32,
    -0.407364f32,
    -0.542373f32,
    -0.435626f32,
    -0.912194f32,
    0.062794f32,
    0.160433f32,
    0.741485f32,
    -0.103659f32,
    -0.119327f32,
    -0.055275f32,
    0.334358f32,
    0.014713f32,
    0.046327f32,
    0.831114f32,
    -0.576682f32,
    0.354369f32,
    -0.082088f32,
    0.452331f32,
    0.039730f32,
    -0.792429f32,
    -0.385862f32,
];
static av1_tx_split_nn_bias_4x8_layer0: [f32; 16] = [
    0.238621f32,
    2.186830f32,
    1.383035f32,
    -0.867139f32,
    1.257119f32,
    -0.351571f32,
    -0.240650f32,
    -0.971692f32,
    2.744843f32,
    1.116991f32,
    0.139062f32,
    -0.165332f32,
    0.262171f32,
    -1.598153f32,
    -1.427340f32,
    -1.602306f32,
];
static av1_tx_split_nn_weights_4x8_layer1: [f32; 16] = [
    -0.367134f32,
    1.373058f32,
    -0.897039f32,
    -0.326819f32,
    -0.734030f32,
    -0.290413f32,
    -0.501249f32,
    0.505321f32,
    -0.537692f32,
    -0.767893f32,
    0.268697f32,
    0.278987f32,
    0.085082f32,
    0.614986f32,
    0.847904f32,
    0.637578f32,
];
static av1_tx_split_nn_bias_4x8_layer1: [f32; 1] = [0.20586078f32];
static av1_tx_split_nnconfig_4x8: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 8,
    num_outputs: 1,
    num_hidden_layers: 1,
    num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_4x8_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_4x8_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_4x8_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_4x8_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_split_nn_weights_8x8_layer0: [f32; 144] = [
    0.177983f32,
    -0.938386f32,
    -0.074460f32,
    -0.221843f32,
    -0.073182f32,
    -0.295155f32,
    -0.098202f32,
    -0.279510f32,
    0.001054f32,
    -0.119319f32,
    -1.835282f32,
    -0.581507f32,
    -1.222222f32,
    -1.049006f32,
    -0.807508f32,
    -0.454252f32,
    -0.774879f32,
    -0.180607f32,
    -0.886976f32,
    -0.231971f32,
    -0.824677f32,
    -0.351872f32,
    -1.323819f32,
    0.235378f32,
    0.015331f32,
    -0.341818f32,
    0.145549f32,
    -0.348362f32,
    0.147647f32,
    -0.323400f32,
    0.047558f32,
    -0.553025f32,
    -0.295485f32,
    -0.330368f32,
    -0.530605f32,
    -0.407516f32,
    0.447740f32,
    0.782381f32,
    -0.179164f32,
    -0.584675f32,
    -0.052645f32,
    0.038656f32,
    -0.096783f32,
    0.038342f32,
    -0.170762f32,
    -0.405844f32,
    -0.552665f32,
    -0.509866f32,
    0.757204f32,
    -1.296465f32,
    0.631015f32,
    0.009265f32,
    0.646192f32,
    0.044523f32,
    0.653161f32,
    0.033820f32,
    0.849639f32,
    -0.068555f32,
    -1.036085f32,
    -0.511652f32,
    0.104693f32,
    -1.458690f32,
    0.286051f32,
    -0.089800f32,
    0.381564f32,
    -0.302640f32,
    0.304465f32,
    -0.268706f32,
    0.432603f32,
    -0.117914f32,
    -2.070031f32,
    -0.565696f32,
    -0.073027f32,
    -1.783570f32,
    -0.318144f32,
    -0.320990f32,
    -0.343966f32,
    -0.140996f32,
    -0.322977f32,
    -0.232147f32,
    -0.373210f32,
    -0.158266f32,
    -1.922305f32,
    -0.634373f32,
    0.101894f32,
    -0.221847f32,
    0.018412f32,
    -0.423887f32,
    -0.266684f32,
    -0.444930f32,
    -0.196237f32,
    0.106638f32,
    -0.065834f32,
    -0.538401f32,
    -0.280772f32,
    -0.620348f32,
    1.089957f32,
    -0.799928f32,
    0.504112f32,
    -0.165763f32,
    0.578741f32,
    -0.172653f32,
    0.547316f32,
    -0.143484f32,
    0.717220f32,
    -0.297190f32,
    -1.237854f32,
    -0.074819f32,
    -0.977304f32,
    -0.484092f32,
    -0.646427f32,
    -0.451443f32,
    -0.612126f32,
    -0.224475f32,
    -0.731608f32,
    -0.257077f32,
    -0.665857f32,
    -0.346742f32,
    -1.216372f32,
    0.227267f32,
    0.231249f32,
    -1.693073f32,
    -0.035899f32,
    0.380845f32,
    -0.058476f32,
    0.409405f32,
    -0.066679f32,
    0.406731f32,
    -0.068501f32,
    0.396748f32,
    0.639462f32,
    0.150834f32,
    -0.418659f32,
    -1.421931f32,
    0.101889f32,
    0.083573f32,
    0.129746f32,
    0.134460f32,
    0.081185f32,
    0.127420f32,
    0.083664f32,
    0.051096f32,
    1.361688f32,
    0.386093f32,
];
static av1_tx_split_nn_bias_8x8_layer0: [f32; 12] = [
    4.280443f32,
    2.218902f32,
    -0.256953f32,
    3.161431f32,
    2.082548f32,
    2.506052f32,
    2.563224f32,
    1.421976f32,
    -1.627813f32,
    -1.436085f32,
    2.297265f32,
    1.500469f32,
];
static av1_tx_split_nn_weights_8x8_layer1: [f32; 12] = [
    1.178833f32,
    -0.428527f32,
    -0.078737f32,
    0.381434f32,
    -0.466895f32,
    -0.901745f32,
    -0.766968f32,
    -0.356663f32,
    0.450146f32,
    0.509370f32,
    -0.356604f32,
    -0.443506f32,
];
static av1_tx_split_nn_bias_8x8_layer1: [f32; 1] = [-0.156294f32];
static av1_tx_split_nnconfig_8x8: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 12,
    num_outputs: 1,
    num_hidden_layers: 1,
    num_hidden_nodes: [12, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_8x8_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_8x8_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_8x8_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_8x8_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_split_nn_weights_8x16_layer0: [f32; 512] = [
    0.374660f32,
    0.218905f32,
    -0.139779f32,
    0.212141f32,
    0.056517f32,
    0.051114f32,
    0.042860f32,
    -0.273258f32,
    -0.340809f32,
    0.138983f32,
    -0.216996f32,
    -0.241519f32,
    -0.123244f32,
    0.078577f32,
    -0.472273f32,
    -0.194201f32,
    0.125056f32,
    0.239761f32,
    -0.332782f32,
    0.174782f32,
    -0.211400f32,
    -0.129795f32,
    0.062195f32,
    0.113176f32,
    -0.008869f32,
    0.140764f32,
    0.059833f32,
    0.163826f32,
    0.359293f32,
    -0.109797f32,
    -0.022091f32,
    -0.059536f32,
    -0.188226f32,
    0.179709f32,
    0.031386f32,
    0.164790f32,
    0.214364f32,
    0.198555f32,
    0.152262f32,
    -0.242980f32,
    0.319367f32,
    -0.136902f32,
    0.046524f32,
    -0.043591f32,
    0.342178f32,
    -0.011757f32,
    -0.014286f32,
    0.072871f32,
    -0.278314f32,
    -0.345303f32,
    -0.252103f32,
    -0.107154f32,
    -0.235101f32,
    -0.106739f32,
    -0.120865f32,
    -0.160042f32,
    0.240028f32,
    0.112902f32,
    -0.141587f32,
    -0.703012f32,
    -0.136591f32,
    0.318993f32,
    -0.154417f32,
    -0.054668f32,
    0.192870f32,
    0.176166f32,
    -0.029965f32,
    0.266942f32,
    -0.178384f32,
    0.038680f32,
    0.134403f32,
    -0.002426f32,
    0.534825f32,
    -0.070923f32,
    0.413281f32,
    0.418148f32,
    0.093729f32,
    0.016454f32,
    0.305358f32,
    -0.040512f32,
    0.069904f32,
    -0.227588f32,
    -0.362220f32,
    -0.031604f32,
    -0.394901f32,
    0.071506f32,
    -0.342833f32,
    -0.142550f32,
    -0.164005f32,
    0.182600f32,
    0.213062f32,
    0.076805f32,
    0.278758f32,
    0.125613f32,
    -0.035552f32,
    0.040971f32,
    0.182785f32,
    -0.227961f32,
    -0.105413f32,
    -0.074949f32,
    -0.084629f32,
    -0.254767f32,
    0.114657f32,
    0.047121f32,
    0.195902f32,
    0.264759f32,
    0.017799f32,
    0.210230f32,
    0.150749f32,
    -0.142142f32,
    0.182494f32,
    -0.142415f32,
    -0.259782f32,
    -0.114830f32,
    -0.198826f32,
    0.000061f32,
    -0.375668f32,
    -0.276656f32,
    -0.373202f32,
    0.210298f32,
    0.422680f32,
    0.066960f32,
    0.351106f32,
    -0.209034f32,
    0.367195f32,
    -0.110274f32,
    0.115573f32,
    -0.066642f32,
    -0.389673f32,
    -0.260447f32,
    0.056949f32,
    -0.180425f32,
    0.069922f32,
    -0.153506f32,
    -0.097053f32,
    -0.111757f32,
    0.094069f32,
    0.144837f32,
    -0.052984f32,
    -0.506681f32,
    -0.034474f32,
    0.279057f32,
    -0.105025f32,
    0.006656f32,
    -0.125017f32,
    -0.114096f32,
    0.103153f32,
    -0.117402f32,
    -0.359472f32,
    0.072534f32,
    0.110291f32,
    0.003088f32,
    -0.456897f32,
    0.038331f32,
    -0.322298f32,
    0.113942f32,
    -0.119916f32,
    -0.194392f32,
    0.093167f32,
    0.193459f32,
    0.074671f32,
    0.033602f32,
    0.004440f32,
    -0.179578f32,
    -0.036637f32,
    -0.216172f32,
    -0.296530f32,
    -0.318992f32,
    0.319160f32,
    -0.066218f32,
    0.291246f32,
    0.181292f32,
    0.089914f32,
    0.025273f32,
    0.303128f32,
    0.019063f32,
    0.078545f32,
    -0.396919f32,
    0.014065f32,
    -0.122121f32,
    0.037107f32,
    -0.151886f32,
    -0.299392f32,
    -0.172207f32,
    -0.124571f32,
    -0.232553f32,
    0.102970f32,
    -0.225040f32,
    0.061059f32,
    -0.258188f32,
    -0.469871f32,
    -0.099607f32,
    -0.061524f32,
    -0.213700f32,
    0.070237f32,
    -0.289134f32,
    -0.238225f32,
    0.256403f32,
    -0.119344f32,
    0.067782f32,
    -0.398983f32,
    -0.123975f32,
    -0.200205f32,
    -0.047038f32,
    0.026569f32,
    0.031037f32,
    0.094302f32,
    -0.101239f32,
    0.433307f32,
    -0.303612f32,
    0.088537f32,
    -0.164436f32,
    0.202471f32,
    -0.048592f32,
    -0.251904f32,
    0.122577f32,
    -0.309874f32,
    -0.263405f32,
    -0.292503f32,
    0.216589f32,
    0.035378f32,
    0.136599f32,
    -0.145844f32,
    -0.018211f32,
    0.174084f32,
    -0.449941f32,
    -0.001428f32,
    0.064134f32,
    0.039652f32,
    0.111083f32,
    -0.246076f32,
    -0.204733f32,
    0.056559f32,
    -0.000123f32,
    0.104049f32,
    0.138512f32,
    -0.128309f32,
    0.087855f32,
    0.232784f32,
    0.247138f32,
    0.162766f32,
    0.154829f32,
    0.313605f32,
    -0.164115f32,
    -0.050844f32,
    0.156549f32,
    0.185279f32,
    -0.238962f32,
    -0.308281f32,
    -0.179592f32,
    -0.193262f32,
    0.201670f32,
    -0.203399f32,
    -0.096831f32,
    -0.127867f32,
    0.310674f32,
    -0.008181f32,
    0.004078f32,
    -0.211038f32,
    -0.193480f32,
    -0.185639f32,
    -0.150202f32,
    -0.204858f32,
    -0.240758f32,
    0.114268f32,
    -0.032535f32,
    -0.052403f32,
    -0.234333f32,
    -0.064072f32,
    -0.208444f32,
    -0.352853f32,
    -0.224001f32,
    -0.156330f32,
    0.215436f32,
    0.171846f32,
    0.291849f32,
    0.108832f32,
    0.046991f32,
    -0.127801f32,
    0.032485f32,
    0.141493f32,
    0.123319f32,
    -0.057250f32,
    0.315346f32,
    -0.061317f32,
    -0.465086f32,
    -0.130179f32,
    -0.217841f32,
    -0.239089f32,
    -0.073251f32,
    -0.327718f32,
    0.054905f32,
    -0.283169f32,
    -0.028900f32,
    0.071450f32,
    0.270072f32,
    0.248891f32,
    0.088052f32,
    0.253319f32,
    0.122808f32,
    0.175490f32,
    -0.147805f32,
    0.089169f32,
    -0.045457f32,
    -0.330788f32,
    0.099791f32,
    -0.137376f32,
    -0.195977f32,
    -0.350942f32,
    -0.284930f32,
    -0.559037f32,
    0.030504f32,
    0.162554f32,
    -0.199100f32,
    -0.050453f32,
    -0.131320f32,
    -0.077863f32,
    -0.066253f32,
    -0.379723f32,
    -0.424047f32,
    -0.081182f32,
    -0.252261f32,
    -0.102815f32,
    0.058240f32,
    -0.182036f32,
    0.176772f32,
    -0.070823f32,
    0.216054f32,
    -0.211533f32,
    -0.232992f32,
    0.279346f32,
    0.117984f32,
    0.236674f32,
    0.126625f32,
    -0.046220f32,
    0.044919f32,
    0.278492f32,
    0.083944f32,
    0.180512f32,
    0.217994f32,
    0.401170f32,
    -0.064417f32,
    0.011636f32,
    -0.139597f32,
    -0.050020f32,
    -0.268438f32,
    -0.032803f32,
    0.024908f32,
    -0.085713f32,
    -0.012984f32,
    -0.055192f32,
    -0.338657f32,
    0.045826f32,
    -0.312849f32,
    -0.023393f32,
    -0.168800f32,
    -0.030886f32,
    -0.131816f32,
    -0.253542f32,
    -0.104812f32,
    -0.354389f32,
    0.169464f32,
    0.094151f32,
    -0.217122f32,
    -0.456397f32,
    0.211478f32,
    0.219232f32,
    -0.155519f32,
    -0.353700f32,
    -0.264759f32,
    -0.034709f32,
    0.034409f32,
    -0.148639f32,
    -0.132850f32,
    -0.216791f32,
    -0.118492f32,
    0.173721f32,
    -0.144181f32,
    0.335028f32,
    0.176439f32,
    0.105980f32,
    0.169390f32,
    0.155615f32,
    -0.040618f32,
    -0.176029f32,
    0.155569f32,
    -0.184833f32,
    -0.171099f32,
    -0.178663f32,
    -0.032051f32,
    -0.434334f32,
    0.092238f32,
    -0.263103f32,
    0.061804f32,
    -0.172957f32,
    0.005962f32,
    -0.100176f32,
    0.125898f32,
    0.048092f32,
    -0.088141f32,
    0.247196f32,
    -0.221601f32,
    -0.114474f32,
    -0.124410f32,
    -0.156393f32,
    -0.181782f32,
    -0.083562f32,
    0.034937f32,
    0.403401f32,
    -0.046200f32,
    0.322259f32,
    0.219678f32,
    0.109850f32,
    0.051837f32,
    0.196861f32,
    -0.019118f32,
    0.248818f32,
    -0.137567f32,
    0.127862f32,
    0.052293f32,
    0.298726f32,
    0.275788f32,
    0.015344f32,
    0.058714f32,
    0.283691f32,
    -0.053794f32,
    -0.123270f32,
    -0.227761f32,
    -0.141744f32,
    -0.268515f32,
    -0.007189f32,
    -0.242117f32,
    -0.252396f32,
    -0.069017f32,
    0.034803f32,
    -0.003388f32,
    -0.262577f32,
    0.062115f32,
    -0.298393f32,
    0.215415f32,
    -0.153615f32,
    0.289902f32,
    0.085886f32,
    -0.504290f32,
    0.077178f32,
    0.150861f32,
    -0.228848f32,
    -0.261020f32,
    0.198204f32,
    0.162113f32,
    0.346418f32,
    -0.286950f32,
    0.354756f32,
    -0.226419f32,
    0.024720f32,
    0.208037f32,
    0.107286f32,
    -0.110849f32,
    0.104415f32,
    -0.207725f32,
    0.063932f32,
    -0.037748f32,
    -0.167037f32,
    -0.068282f32,
    0.320815f32,
    -0.051884f32,
    0.099989f32,
    -0.078388f32,
    0.127071f32,
    0.046675f32,
    -0.336571f32,
    -0.273080f32,
    0.264694f32,
    -0.007352f32,
    -0.093828f32,
    0.094773f32,
    -0.144434f32,
    0.091795f32,
    -0.031615f32,
    0.056914f32,
    0.064673f32,
    -0.136669f32,
    0.344734f32,
    0.225926f32,
    0.283451f32,
    -0.068354f32,
    0.030572f32,
    0.180784f32,
    -0.378047f32,
    -0.092962f32,
    -0.083291f32,
    0.038970f32,
    0.052094f32,
    -0.017932f32,
    0.216302f32,
    -0.184396f32,
    0.079888f32,
    0.210406f32,
    -0.020627f32,
    0.244744f32,
    0.336972f32,
    -0.182914f32,
    -0.220976f32,
    -0.304225f32,
    -0.330974f32,
    -0.370868f32,
    -0.084935f32,
    -0.136489f32,
    -0.210082f32,
    -0.188088f32,
    -0.408768f32,
    0.184693f32,
];
static av1_tx_split_nn_bias_8x16_layer0: [f32; 64] = [
    -0.274107f32,
    0.445751f32,
    0.234359f32,
    0.291593f32,
    0.163298f32,
    0.183707f32,
    -0.548839f32,
    -0.190779f32,
    -0.163346f32,
    -0.669028f32,
    0.399209f32,
    -0.354974f32,
    0.000000f32,
    -0.254630f32,
    0.220149f32,
    0.371104f32,
    0.789759f32,
    0.270300f32,
    0.195126f32,
    -0.206958f32,
    0.917708f32,
    -0.256232f32,
    1.131933f32,
    1.178944f32,
    0.461270f32,
    0.246169f32,
    -0.818614f32,
    -0.111986f32,
    0.759355f32,
    0.154889f32,
    0.470299f32,
    -1.025250f32,
    0.678678f32,
    0.959346f32,
    -0.164105f32,
    0.544079f32,
    -0.448733f32,
    0.649221f32,
    -0.536672f32,
    0.962758f32,
    -0.256427f32,
    0.808664f32,
    -0.118694f32,
    0.684873f32,
    -0.015635f32,
    -0.046469f32,
    0.075481f32,
    0.412647f32,
    0.454456f32,
    -0.107169f32,
    0.775235f32,
    -0.261629f32,
    -1.194849f32,
    0.010093f32,
    -0.231289f32,
    0.658286f32,
    -0.769320f32,
    0.564545f32,
    0.482962f32,
    -0.131378f32,
    -0.255844f32,
    -0.078400f32,
    0.476752f32,
    0.643001f32,
];
static av1_tx_split_nn_weights_8x16_layer1: [f32; 64] = [
    -0.145065f32,
    -0.145101f32,
    0.174786f32,
    0.196692f32,
    0.102025f32,
    -0.087735f32,
    0.386353f32,
    -0.660539f32,
    -0.183940f32,
    0.490045f32,
    -0.276404f32,
    -0.145669f32,
    0.209846f32,
    -0.085574f32,
    -0.156821f32,
    -0.377450f32,
    -0.950010f32,
    0.450709f32,
    -0.108545f32,
    -0.261181f32,
    1.435606f32,
    -0.176621f32,
    -1.158548f32,
    2.035680f32,
    0.218069f32,
    -0.138629f32,
    0.305958f32,
    -0.277194f32,
    -0.602468f32,
    0.203873f32,
    0.120720f32,
    0.216095f32,
    -0.434502f32,
    -0.579746f32,
    -0.239450f32,
    0.755529f32,
    0.545643f32,
    0.232091f32,
    0.330169f32,
    0.988136f32,
    -0.070465f32,
    -0.345584f32,
    -0.162455f32,
    -0.617064f32,
    0.123881f32,
    -0.201098f32,
    0.222756f32,
    0.112932f32,
    0.048647f32,
    -0.147890f32,
    0.394584f32,
    -0.262148f32,
    0.280564f32,
    -0.195432f32,
    -0.047515f32,
    1.133410f32,
    0.255415f32,
    -0.299032f32,
    -0.397807f32,
    -0.153246f32,
    -0.256734f32,
    0.177370f32,
    0.213522f32,
    -0.530158f32,
];
static av1_tx_split_nn_bias_8x16_layer1: [f32; 1] = [0.14910713f32];
static av1_tx_split_nnconfig_8x16: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 8,
    num_outputs: 1,
    num_hidden_layers: 1,
    num_hidden_nodes: [64, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_8x16_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_8x16_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_8x16_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_8x16_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_split_nn_weights_16x16_layer0: [f32; 288] = [
    -0.177215f32,
    -0.297166f32,
    0.299924f32,
    0.207878f32,
    0.216871f32,
    0.173264f32,
    0.295464f32,
    0.048395f32,
    0.154731f32,
    0.305880f32,
    0.056787f32,
    -0.166617f32,
    0.115653f32,
    -0.529477f32,
    -0.073995f32,
    -0.211746f32,
    -0.018169f32,
    0.000788f32,
    -0.024940f32,
    -0.007055f32,
    0.001392f32,
    0.021678f32,
    -1.594600f32,
    -0.099593f32,
    0.332930f32,
    0.103574f32,
    0.158249f32,
    0.182601f32,
    0.332665f32,
    0.226207f32,
    -0.139566f32,
    0.185531f32,
    0.099074f32,
    -0.185654f32,
    -0.203121f32,
    -0.285678f32,
    -0.313453f32,
    -0.294452f32,
    -0.143707f32,
    -0.031265f32,
    -0.453030f32,
    -0.061874f32,
    -0.066150f32,
    -0.099058f32,
    -0.458879f32,
    0.127544f32,
    0.338314f32,
    -0.161350f32,
    0.030091f32,
    -0.075528f32,
    0.004320f32,
    0.353690f32,
    -0.013480f32,
    -0.420402f32,
    -0.004659f32,
    -0.329401f32,
    -0.001745f32,
    0.227384f32,
    -0.055183f32,
    0.121405f32,
    0.160340f32,
    0.143603f32,
    -0.221813f32,
    0.079107f32,
    -0.657639f32,
    -0.084348f32,
    -0.303414f32,
    0.046774f32,
    -0.367679f32,
    0.060005f32,
    0.168645f32,
    0.084421f32,
    -0.133625f32,
    0.301375f32,
    0.079412f32,
    -0.419303f32,
    0.017235f32,
    0.068637f32,
    0.018384f32,
    -0.428325f32,
    -0.019753f32,
    0.149444f32,
    -0.474836f32,
    -0.287162f32,
    0.198083f32,
    0.028292f32,
    -0.299092f32,
    -0.005849f32,
    -0.256245f32,
    0.233277f32,
    -0.217561f32,
    -0.264003f32,
    0.269411f32,
    0.207032f32,
    -0.339411f32,
    -0.198431f32,
    -0.028521f32,
    0.158076f32,
    0.177116f32,
    0.345702f32,
    -0.145132f32,
    0.064623f32,
    -0.090867f32,
    0.288816f32,
    -0.263198f32,
    -0.071028f32,
    -0.044546f32,
    0.380017f32,
    -0.014100f32,
    -0.271192f32,
    -0.318559f32,
    0.129015f32,
    -0.050314f32,
    -0.093355f32,
    -0.578498f32,
    0.099090f32,
    -0.133080f32,
    -0.029975f32,
    -0.059828f32,
    -0.157765f32,
    -0.321153f32,
    -0.343671f32,
    -0.242959f32,
    0.128304f32,
    0.017170f32,
    0.072787f32,
    -0.475838f32,
    -0.003806f32,
    -0.068615f32,
    0.150556f32,
    -0.159903f32,
    -0.416513f32,
    0.218794f32,
    -0.290456f32,
    -0.084569f32,
    -0.170014f32,
    -0.044414f32,
    -0.153069f32,
    -0.077329f32,
    -0.089747f32,
    -0.096526f32,
    0.537952f32,
    0.134725f32,
    -0.006469f32,
    -0.323335f32,
    -0.168183f32,
    -0.107163f32,
    -0.139954f32,
    0.011286f32,
    -0.021712f32,
    -0.513992f32,
    0.259135f32,
    -0.319808f32,
    0.077811f32,
    0.104613f32,
    0.370571f32,
    0.185244f32,
    0.065530f32,
    -0.091098f32,
    -0.573741f32,
    0.111934f32,
    0.437417f32,
    -0.123691f32,
    0.220641f32,
    -0.024783f32,
    -0.149460f32,
    -0.354185f32,
    -0.134127f32,
    0.038015f32,
    -0.380596f32,
    0.250980f32,
    0.142208f32,
    0.135170f32,
    -0.131129f32,
    -0.357556f32,
    -0.530945f32,
    0.159672f32,
    -0.147025f32,
    -0.377829f32,
    -0.504508f32,
    -0.492870f32,
    0.020753f32,
    0.142818f32,
    0.025172f32,
    0.086140f32,
    0.091283f32,
    0.087491f32,
    -0.186415f32,
    0.177785f32,
    -0.195121f32,
    -1.191148f32,
    -0.477102f32,
    0.023371f32,
    0.227004f32,
    -0.023502f32,
    -0.242913f32,
    -0.074398f32,
    -0.153480f32,
    0.162900f32,
    0.415509f32,
    -0.162565f32,
    -0.131709f32,
    -0.258852f32,
    -0.252027f32,
    -0.080845f32,
    -0.330274f32,
    0.021874f32,
    0.232398f32,
    0.069277f32,
    0.220567f32,
    -0.024237f32,
    -0.366771f32,
    0.081673f32,
    -0.429906f32,
    -0.302170f32,
    0.061045f32,
    0.352777f32,
    -0.230376f32,
    0.408153f32,
    0.064758f32,
    0.142051f32,
    0.007219f32,
    0.622878f32,
    0.212577f32,
    0.036489f32,
    0.081150f32,
    -0.284767f32,
    0.107763f32,
    -0.529786f32,
    -0.072190f32,
    -0.300421f32,
    -0.287959f32,
    -0.568900f32,
    0.011547f32,
    -0.131696f32,
    -0.356854f32,
    -0.587962f32,
    -0.026598f32,
    0.405829f32,
    0.057565f32,
    0.414265f32,
    -0.159155f32,
    0.221456f32,
    0.146314f32,
    0.265776f32,
    -0.006516f32,
    0.473978f32,
    -0.186431f32,
    0.288672f32,
    -0.060437f32,
    0.083380f32,
    -0.205641f32,
    0.360016f32,
    0.222041f32,
    0.420011f32,
    0.024579f32,
    0.377546f32,
    0.250380f32,
    -0.069900f32,
    0.296743f32,
    0.073532f32,
    -0.243225f32,
    -0.374987f32,
    -0.387288f32,
    -0.237255f32,
    -0.287013f32,
    0.417831f32,
    -0.252988f32,
    -0.257652f32,
    -0.066775f32,
    -0.253926f32,
    0.057841f32,
    0.346133f32,
    -0.157797f32,
    -0.406028f32,
    -0.286893f32,
    0.274507f32,
    -0.452561f32,
    0.143381f32,
    -0.097755f32,
    0.021242f32,
    0.034561f32,
    0.044115f32,
    0.004065f32,
    0.066729f32,
    0.043558f32,
    0.102991f32,
    -0.477574f32,
];
static av1_tx_split_nn_bias_16x16_layer0: [f32; 24] = [
    -0.479033f32,
    1.467402f32,
    -0.366291f32,
    0.372511f32,
    0.715322f32,
    -0.605500f32,
    0.176848f32,
    0.032318f32,
    0.237429f32,
    -0.046047f32,
    0.452082f32,
    0.451805f32,
    -0.822845f32,
    0.636762f32,
    -0.057350f32,
    1.163978f32,
    0.728287f32,
    0.603654f32,
    -0.245519f32,
    -0.893569f32,
    -1.428185f32,
    0.808870f32,
    -0.076159f32,
    1.231976f32,
];
static av1_tx_split_nn_weights_16x16_layer1: [f32; 24] = [
    -0.176161f32,
    1.670188f32,
    -0.180755f32,
    -0.321326f32,
    0.249728f32,
    -0.170504f32,
    -0.538432f32,
    0.033893f32,
    0.149842f32,
    0.404140f32,
    -0.377812f32,
    0.338838f32,
    -0.176091f32,
    0.249844f32,
    -0.362533f32,
    1.412460f32,
    0.196862f32,
    0.278194f32,
    -0.140444f32,
    0.297746f32,
    0.172533f32,
    0.116470f32,
    -0.151656f32,
    -0.603250f32,
];
static av1_tx_split_nn_bias_16x16_layer1: [f32; 1] = [0.184803f32];
static av1_tx_split_nnconfig_16x16: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 12,
    num_outputs: 1,
    num_hidden_layers: 1,
    num_hidden_nodes: [24, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_16x16_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_16x16_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_16x16_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_16x16_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_split_nn_weights_32x32_layer0: [f32; 384] = [
    -0.439303f32,
    0.004813f32,
    -0.365052f32,
    -0.116868f32,
    -0.356716f32,
    -0.196537f32,
    -0.196770f32,
    -0.076096f32,
    0.357004f32,
    -0.044909f32,
    -0.112910f32,
    -0.129081f32,
    0.156725f32,
    -0.386346f32,
    0.038971f32,
    0.160696f32,
    0.204923f32,
    -0.384333f32,
    -0.319546f32,
    0.028179f32,
    -0.250524f32,
    -0.289669f32,
    -0.284138f32,
    -0.258963f32,
    -0.180854f32,
    -0.000807f32,
    -0.029620f32,
    -0.353134f32,
    0.212408f32,
    0.141414f32,
    0.303016f32,
    0.098066f32,
    0.482455f32,
    0.036069f32,
    -0.166279f32,
    0.210119f32,
    -0.086337f32,
    -0.023550f32,
    -0.250796f32,
    -0.183945f32,
    -0.393856f32,
    0.170608f32,
    -0.306403f32,
    0.026318f32,
    -0.277296f32,
    0.092684f32,
    -0.033584f32,
    -0.018371f32,
    -0.025043f32,
    -0.257659f32,
    -0.139163f32,
    -0.206949f32,
    -0.190105f32,
    0.028053f32,
    0.361851f32,
    -0.364726f32,
    -0.096771f32,
    -0.184166f32,
    -0.433228f32,
    -0.182191f32,
    -0.097051f32,
    0.259172f32,
    0.016432f32,
    0.259358f32,
    0.145059f32,
    0.037196f32,
    0.091581f32,
    -0.219644f32,
    0.140384f32,
    -0.446837f32,
    -0.234531f32,
    0.149508f32,
    -0.083429f32,
    0.186189f32,
    -0.099890f32,
    -0.111277f32,
    0.495214f32,
    0.085053f32,
    -0.266613f32,
    -0.051366f32,
    0.148593f32,
    0.111875f32,
    0.077787f32,
    -0.371653f32,
    -0.146157f32,
    -0.229235f32,
    0.076203f32,
    0.488975f32,
    0.096771f32,
    -0.009483f32,
    0.192985f32,
    0.246273f32,
    -0.192671f32,
    -0.557890f32,
    -0.292650f32,
    -0.088907f32,
    -0.106892f32,
    -0.329659f32,
    0.012105f32,
    -0.359326f32,
    0.170723f32,
    -0.004357f32,
    0.171593f32,
    -0.478768f32,
    -0.236016f32,
    -0.035077f32,
    0.133731f32,
    0.137962f32,
    -0.397926f32,
    -0.155164f32,
    -0.276709f32,
    -0.186602f32,
    -0.258301f32,
    0.036965f32,
    -0.649359f32,
    0.127605f32,
    0.097930f32,
    0.182775f32,
    -0.313324f32,
    0.053349f32,
    0.204203f32,
    -0.222948f32,
    -0.059008f32,
    -0.049759f32,
    -0.056848f32,
    0.087497f32,
    -0.039987f32,
    -0.055042f32,
    -0.041623f32,
    -0.078424f32,
    -0.317291f32,
    -0.191398f32,
    0.632147f32,
    0.221825f32,
    0.268394f32,
    -0.096357f32,
    0.442545f32,
    -0.007117f32,
    -0.036125f32,
    0.000525f32,
    0.088092f32,
    -0.203653f32,
    0.086925f32,
    0.439141f32,
    0.329889f32,
    -0.370050f32,
    -0.194306f32,
    -0.207430f32,
    0.132779f32,
    -0.217614f32,
    -0.039444f32,
    -0.053019f32,
    -0.260725f32,
    -0.116563f32,
    -0.271048f32,
    0.283737f32,
    -0.007300f32,
    0.062257f32,
    -0.347865f32,
    -0.296767f32,
    -0.359123f32,
    0.230459f32,
    -0.189117f32,
    -0.087622f32,
    -0.561091f32,
    0.184182f32,
    -0.044980f32,
    0.012643f32,
    0.241672f32,
    0.050272f32,
    -0.204851f32,
    -0.159285f32,
    -0.064081f32,
    -0.118666f32,
    -0.269471f32,
    0.231668f32,
    0.135749f32,
    -0.131162f32,
    0.062760f32,
    0.100949f32,
    0.074967f32,
    -0.056918f32,
    0.251707f32,
    0.034098f32,
    0.341290f32,
    -0.105027f32,
    0.313246f32,
    -0.092679f32,
    -0.014632f32,
    -0.390967f32,
    0.136881f32,
    -0.241554f32,
    0.097674f32,
    0.110832f32,
    -0.390245f32,
    0.017654f32,
    -0.506222f32,
    0.065252f32,
    0.244834f32,
    -0.171352f32,
    -0.331702f32,
    0.111043f32,
    0.125217f32,
    -0.058116f32,
    -0.382595f32,
    -0.052545f32,
    0.114261f32,
    -0.493617f32,
    0.243984f32,
    -0.171053f32,
    0.165009f32,
    -0.063020f32,
    0.096502f32,
    0.341339f32,
    -0.013443f32,
    0.056372f32,
    0.339284f32,
    0.398376f32,
    0.389409f32,
    0.257252f32,
    0.517368f32,
    0.078856f32,
    0.087716f32,
    -0.171092f32,
    0.227461f32,
    0.125307f32,
    -0.054423f32,
    -0.143161f32,
    0.224041f32,
    -0.086477f32,
    -0.092548f32,
    0.072392f32,
    -0.061608f32,
    0.258347f32,
    0.147033f32,
    -0.478244f32,
    -0.204869f32,
    0.038552f32,
    -0.144563f32,
    0.224087f32,
    -0.296705f32,
    0.153889f32,
    -0.064624f32,
    0.085265f32,
    -0.103826f32,
    0.127971f32,
    0.019965f32,
    0.111937f32,
    -0.074187f32,
    -0.029518f32,
    -0.127305f32,
    -0.012210f32,
    0.042714f32,
    0.070052f32,
    -0.202360f32,
    0.348144f32,
    -0.132097f32,
    -0.209585f32,
    -0.248286f32,
    -0.065774f32,
    -0.089482f32,
    -0.133226f32,
    0.325430f32,
    -0.013468f32,
    -0.406090f32,
    -0.144936f32,
    0.208620f32,
    0.343445f32,
    -0.059639f32,
    0.114857f32,
    -0.069431f32,
    -0.218725f32,
    0.190575f32,
    -0.368101f32,
    0.030030f32,
    0.062815f32,
    -0.239369f32,
    -0.537852f32,
    0.022487f32,
    0.023038f32,
    0.190788f32,
    0.040123f32,
    -0.004304f32,
    0.060749f32,
    -0.108929f32,
    0.136796f32,
    -0.542875f32,
    -0.227074f32,
    -0.182244f32,
    0.082559f32,
    0.019149f32,
    0.178854f32,
    0.120284f32,
    0.009070f32,
    0.068268f32,
    -0.544822f32,
    0.120536f32,
    0.354028f32,
    -0.119890f32,
    -0.122055f32,
    -0.405335f32,
    0.122341f32,
    -0.304412f32,
    0.062405f32,
    -0.302568f32,
    -0.276505f32,
    -0.120915f32,
    -0.221841f32,
    0.282007f32,
    -0.253971f32,
    0.059517f32,
    -0.144976f32,
    0.149391f32,
    -0.047355f32,
    -0.167742f32,
    -0.392333f32,
    -0.041132f32,
    0.342135f32,
    0.017485f32,
    0.021038f32,
    -0.023728f32,
    -0.192181f32,
    -0.103996f32,
    0.092873f32,
    -0.114365f32,
    -0.397732f32,
    -0.065421f32,
    0.053084f32,
    0.035201f32,
    0.053019f32,
    -0.105377f32,
    -0.039500f32,
    0.131904f32,
    -0.123911f32,
    -0.390328f32,
    -0.125198f32,
    -0.000126f32,
    0.014864f32,
    -0.220187f32,
    0.084056f32,
    -0.492155f32,
    -0.164979f32,
    0.133592f32,
    0.121519f32,
    -0.240813f32,
    0.186680f32,
    0.118673f32,
    0.235006f32,
    -0.239894f32,
    -0.185759f32,
    -0.336992f32,
    0.209620f32,
    -0.298845f32,
    0.127803f32,
    -0.083992f32,
    0.194340f32,
    -0.245378f32,
    0.212308f32,
    0.142512f32,
    -0.163324f32,
    0.383495f32,
    0.291065f32,
    0.286620f32,
    -0.239957f32,
    0.225127f32,
    -0.174424f32,
    0.297231f32,
    -0.045434f32,
    0.156444f32,
    -0.184273f32,
    -0.204567f32,
    0.202551f32,
    0.370019f32,
    -0.073910f32,
    0.344897f32,
    0.063100f32,
    0.338547f32,
    -0.099145f32,
    0.391863f32,
    -0.214244f32,
    -0.241734f32,
    -0.281851f32,
    -0.035133f32,
    -0.153157f32,
];
static av1_tx_split_nn_bias_32x32_layer0: [f32; 32] = [
    0.143343f32,
    -0.021982f32,
    -0.314939f32,
    0.170867f32,
    -0.081248f32,
    0.125758f32,
    -0.355762f32,
    0.279798f32,
    1.027712f32,
    -0.434660f32,
    1.072005f32,
    0.668893f32,
    -0.031216f32,
    -0.528650f32,
    0.328349f32,
    0.543645f32,
    -0.188810f32,
    0.221110f32,
    -1.638637f32,
    0.058045f32,
    -1.731105f32,
    -0.444284f32,
    0.513693f32,
    0.890025f32,
    0.160288f32,
    0.393312f32,
    0.332856f32,
    -0.080767f32,
    0.299822f32,
    0.235876f32,
    0.254942f32,
    -0.017796f32,
];
static av1_tx_split_nn_weights_32x32_layer1: [f32; 32] = [
    -0.090326f32,
    -0.267553f32,
    -0.026071f32,
    0.100912f32,
    0.279137f32,
    0.079064f32,
    -0.074885f32,
    0.053804f32,
    0.736810f32,
    -0.031693f32,
    -0.970514f32,
    0.174069f32,
    0.095940f32,
    -0.065047f32,
    0.052911f32,
    0.176728f32,
    -0.058274f32,
    0.148364f32,
    -0.162210f32,
    0.093875f32,
    -0.367663f32,
    0.020876f32,
    0.137280f32,
    -1.099116f32,
    0.146854f32,
    0.075590f32,
    0.228534f32,
    0.141993f32,
    0.072143f32,
    0.101421f32,
    -0.068547f32,
    -0.154148f32,
];
static av1_tx_split_nn_bias_32x32_layer1: [f32; 1] = [0.316622f32];
static av1_tx_split_nnconfig_32x32: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 12,
    num_outputs: 1,
    num_hidden_layers: 1,
    num_hidden_nodes: [32, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_32x32_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_32x32_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_32x32_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_32x32_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_split_nn_weights_64x64_layer0: [f32; 384] = [
    -0.006828f32,
    0.149944f32,
    -0.017614f32,
    -0.044599f32,
    -0.024517f32,
    0.507698f32,
    0.001039f32,
    0.037164f32,
    0.015091f32,
    -0.306620f32,
    -0.162047f32,
    -0.369440f32,
    0.396310f32,
    0.087121f32,
    0.208609f32,
    -0.083068f32,
    0.493774f32,
    0.217682f32,
    0.377393f32,
    0.172879f32,
    0.397422f32,
    0.078919f32,
    0.741350f32,
    0.064169f32,
    -0.099989f32,
    -0.192983f32,
    -0.278230f32,
    -0.310048f32,
    -0.439965f32,
    -0.226698f32,
    -0.436596f32,
    -0.007551f32,
    -0.396721f32,
    0.153570f32,
    -0.190838f32,
    -0.071869f32,
    0.048799f32,
    -0.301301f32,
    -0.005015f32,
    0.500480f32,
    -0.030622f32,
    -0.559095f32,
    -0.032634f32,
    -0.054160f32,
    -0.056979f32,
    -0.456545f32,
    0.306536f32,
    -0.411323f32,
    -0.005366f32,
    -0.069496f32,
    0.019990f32,
    0.327931f32,
    -0.002516f32,
    0.393190f32,
    0.001759f32,
    0.035093f32,
    -0.030302f32,
    -0.528984f32,
    0.174781f32,
    0.241462f32,
    -0.415427f32,
    -0.164502f32,
    0.143065f32,
    -0.122595f32,
    0.082049f32,
    -0.143346f32,
    0.055642f32,
    -0.124701f32,
    0.004050f32,
    -0.216235f32,
    -2.681730f32,
    0.101658f32,
    0.381239f32,
    0.465936f32,
    0.331154f32,
    0.301708f32,
    -0.360171f32,
    0.054886f32,
    -0.118658f32,
    0.287921f32,
    0.277859f32,
    0.203784f32,
    0.247809f32,
    0.656924f32,
    -0.354628f32,
    0.315081f32,
    0.105108f32,
    -0.510179f32,
    0.059267f32,
    0.061386f32,
    0.076423f32,
    0.347119f32,
    0.100134f32,
    0.028402f32,
    -0.118621f32,
    -0.238689f32,
    0.080141f32,
    -0.138863f32,
    0.009009f32,
    -0.100526f32,
    -0.138875f32,
    0.066992f32,
    0.005949f32,
    0.564336f32,
    0.046994f32,
    0.004655f32,
    0.366047f32,
    0.014695f32,
    -0.146928f32,
    -0.024665f32,
    -0.440357f32,
    -0.109395f32,
    0.527231f32,
    -0.020925f32,
    -0.227236f32,
    -0.068141f32,
    0.282009f32,
    0.040192f32,
    -0.267100f32,
    0.229228f32,
    0.133861f32,
    0.338706f32,
    -0.030178f32,
    -0.040919f32,
    -0.026343f32,
    -0.330338f32,
    -0.066931f32,
    -0.110580f32,
    -0.072056f32,
    0.599457f32,
    -0.020738f32,
    0.169200f32,
    0.836240f32,
    -0.157548f32,
    0.386273f32,
    0.002404f32,
    0.329410f32,
    -0.007020f32,
    0.351705f32,
    -0.041259f32,
    0.388861f32,
    0.003899f32,
    0.582627f32,
    0.023572f32,
    0.409912f32,
    -0.158472f32,
    0.536383f32,
    0.525093f32,
    0.604247f32,
    0.439159f32,
    0.692832f32,
    0.046272f32,
    0.590367f32,
    -0.082166f32,
    0.262357f32,
    0.478671f32,
    0.031935f32,
    0.042675f32,
    0.120002f32,
    0.398616f32,
    -0.078967f32,
    0.227986f32,
    -0.044679f32,
    0.151061f32,
    -0.085564f32,
    0.220205f32,
    -0.265606f32,
    -0.203623f32,
    0.204719f32,
    -0.125922f32,
    0.038544f32,
    -0.269379f32,
    0.025866f32,
    0.109967f32,
    0.019064f32,
    -0.237297f32,
    -0.309746f32,
    -0.329118f32,
    -0.278368f32,
    -0.063859f32,
    0.278496f32,
    0.018620f32,
    0.209971f32,
    0.296250f32,
    0.142850f32,
    0.288689f32,
    0.137084f32,
    0.130517f32,
    0.128171f32,
    -0.155396f32,
    -0.008449f32,
    -0.099845f32,
    0.173455f32,
    -0.059909f32,
    -0.147318f32,
    0.102851f32,
    -0.251389f32,
    -0.001448f32,
    0.103907f32,
    0.297273f32,
    -0.027846f32,
    0.028260f32,
    -0.382601f32,
    0.346695f32,
    -0.601641f32,
    0.162366f32,
    -0.477495f32,
    -0.042731f32,
    -0.387871f32,
    -0.051791f32,
    -0.401498f32,
    -0.048446f32,
    -0.456270f32,
    -0.062287f32,
    0.493919f32,
    0.003008f32,
    0.099917f32,
    -0.358525f32,
    -0.094903f32,
    -0.022811f32,
    -0.062259f32,
    0.019455f32,
    -0.050644f32,
    0.020041f32,
    -0.132912f32,
    -0.061578f32,
    -3.083691f32,
    -0.014961f32,
    -0.129115f32,
    -0.710559f32,
    0.157213f32,
    -0.844037f32,
    -0.121991f32,
    -0.943386f32,
    -0.231269f32,
    -0.003462f32,
    0.331478f32,
    -0.132703f32,
    -1.285993f32,
    -0.120957f32,
    -0.373755f32,
    -0.322609f32,
    0.309059f32,
    -0.131523f32,
    -0.118334f32,
    -0.063805f32,
    -0.104251f32,
    0.012166f32,
    -0.094699f32,
    -0.283753f32,
    0.128168f32,
    -0.526929f32,
    -0.050331f32,
    0.186153f32,
    0.005913f32,
    -0.221236f32,
    0.036363f32,
    0.160909f32,
    -0.001342f32,
    -0.382749f32,
    0.037820f32,
    0.281689f32,
    -0.024275f32,
    0.028854f32,
    0.318291f32,
    0.318526f32,
    0.035778f32,
    0.034031f32,
    0.189663f32,
    -0.293367f32,
    0.082022f32,
    0.127923f32,
    0.078866f32,
    -0.081361f32,
    -0.268117f32,
    0.246675f32,
    0.248605f32,
    -0.215479f32,
    -0.073084f32,
    0.496140f32,
    -0.067327f32,
    0.396237f32,
    -0.120739f32,
    0.033752f32,
    -0.044120f32,
    -0.218941f32,
    -0.028078f32,
    0.195132f32,
    -0.040400f32,
    0.281604f32,
    -0.100471f32,
    0.415207f32,
    -0.258503f32,
    -0.429749f32,
    0.150569f32,
    -0.010859f32,
    0.136448f32,
    0.026589f32,
    0.148466f32,
    0.110764f32,
    0.380967f32,
    0.009177f32,
    0.103075f32,
    0.116417f32,
    0.226273f32,
    -0.327746f32,
    0.169346f32,
    0.284553f32,
    -0.094986f32,
    0.312745f32,
    -0.147840f32,
    0.025062f32,
    -0.494482f32,
    0.112388f32,
    -0.213962f32,
    0.107050f32,
    -0.433371f32,
    -0.096276f32,
    -0.244835f32,
    -0.003518f32,
    -0.459148f32,
    -0.145080f32,
    0.017150f32,
    0.042846f32,
    -0.237479f32,
    0.104746f32,
    0.158677f32,
    0.358937f32,
    0.099921f32,
    0.277109f32,
    0.012410f32,
    -0.062897f32,
    0.116130f32,
    0.255309f32,
    0.341628f32,
    0.145002f32,
    -0.429344f32,
    -0.016433f32,
    -0.068985f32,
    0.285194f32,
    -0.286719f32,
    -0.018298f32,
    -0.179369f32,
    -0.194655f32,
    -0.165380f32,
    0.026071f32,
    -0.428268f32,
    -0.379929f32,
    -0.727543f32,
    0.179610f32,
    -0.963979f32,
    -0.042026f32,
    -0.616202f32,
    0.133401f32,
    -0.784966f32,
    0.061205f32,
    -0.713357f32,
    0.129795f32,
    0.120512f32,
    -0.339545f32,
    0.353557f32,
    0.114906f32,
    -0.329813f32,
    -0.209987f32,
    0.085410f32,
    0.214313f32,
    -0.122082f32,
    0.335770f32,
    -0.020937f32,
    0.202456f32,
    0.289023f32,
    -0.421186f32,
    0.337905f32,
    0.407663f32,
    0.132771f32,
    0.071734f32,
    0.213914f32,
    0.128595f32,
    0.302659f32,
    -0.209501f32,
    0.217756f32,
    0.253079f32,
    -0.089505f32,
    -0.205614f32,
];
static av1_tx_split_nn_bias_64x64_layer0: [f32; 32] = [
    0.296914f32,
    -1.826816f32,
    0.346130f32,
    0.969520f32,
    -0.528154f32,
    1.175862f32,
    -0.075985f32,
    -0.097323f32,
    -0.233059f32,
    0.004846f32,
    0.401279f32,
    -2.272435f32,
    0.086257f32,
    0.414162f32,
    -0.194786f32,
    -0.233887f32,
    -0.113215f32,
    -2.453546f32,
    0.861214f32,
    0.298361f32,
    0.267397f32,
    -0.158557f32,
    -0.119911f32,
    -0.098134f32,
    -0.339263f32,
    0.385871f32,
    -0.678123f32,
    0.263218f32,
    0.251611f32,
    -1.155773f32,
    -0.365437f32,
    0.229255f32,
];
static av1_tx_split_nn_weights_64x64_layer1: [f32; 32] = [
    0.502104f32,
    -0.708023f32,
    0.419648f32,
    1.583418f32,
    0.419355f32,
    -1.462981f32,
    -0.439623f32,
    0.405691f32,
    0.823257f32,
    0.061654f32,
    0.750875f32,
    0.775031f32,
    -0.387909f32,
    0.447385f32,
    0.284690f32,
    0.353262f32,
    -0.224347f32,
    0.832864f32,
    -1.708491f32,
    -1.042447f32,
    -0.272829f32,
    0.540640f32,
    0.310509f32,
    0.723745f32,
    0.245592f32,
    -0.218417f32,
    -0.597987f32,
    -0.362301f32,
    0.702217f32,
    -0.692614f32,
    0.207812f32,
    0.513560f32,
];
static av1_tx_split_nn_bias_64x64_layer1: [f32; 1] = [-0.2307045f32];
static av1_tx_split_nnconfig_64x64: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 12,
    num_outputs: 1,
    num_hidden_layers: 1,
    num_hidden_nodes: [32, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_64x64_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_64x64_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_64x64_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_64x64_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_split_nn_weights_4x16_layer0: [f32; 128] = [
    -1.344184f32,
    -1.454625f32,
    -0.703110f32,
    -0.140570f32,
    -0.841536f32,
    -0.068131f32,
    -2.128968f32,
    -0.655518f32,
    0.432180f32,
    0.879752f32,
    -0.222211f32,
    0.061615f32,
    -0.230969f32,
    0.569496f32,
    1.424188f32,
    0.598063f32,
    -0.436005f32,
    -0.737606f32,
    -0.137875f32,
    -0.085730f32,
    -0.076512f32,
    -0.583101f32,
    -0.937377f32,
    -0.203556f32,
    -0.215797f32,
    -0.015361f32,
    -0.124098f32,
    -0.411917f32,
    0.340441f32,
    -0.331752f32,
    -0.472607f32,
    -0.097714f32,
    -0.930572f32,
    -1.354713f32,
    -0.550724f32,
    0.176212f32,
    -0.636060f32,
    0.183271f32,
    -0.610212f32,
    0.345895f32,
    -1.100906f32,
    -1.605713f32,
    0.111888f32,
    -0.140937f32,
    0.063013f32,
    -0.013315f32,
    -0.273472f32,
    -0.255870f32,
    1.200328f32,
    0.274002f32,
    1.005776f32,
    0.322392f32,
    1.222373f32,
    0.158227f32,
    0.408810f32,
    0.145022f32,
    0.139842f32,
    -1.249412f32,
    0.286672f32,
    -0.635699f32,
    0.312562f32,
    -0.495606f32,
    -1.117034f32,
    -0.085107f32,
    -0.097484f32,
    -0.341521f32,
    -0.132199f32,
    -0.863055f32,
    0.217579f32,
    -1.161425f32,
    -0.302087f32,
    -1.357271f32,
    -0.520724f32,
    -1.211069f32,
    -1.048729f32,
    -0.333087f32,
    -1.171527f32,
    -0.280824f32,
    -2.057684f32,
    -0.228755f32,
    0.606278f32,
    0.101198f32,
    -0.314847f32,
    -1.303255f32,
    -0.294964f32,
    1.301923f32,
    0.041712f32,
    0.077593f32,
    -1.152746f32,
    0.495315f32,
    -0.751566f32,
    0.230249f32,
    -0.840661f32,
    0.100731f32,
    1.346269f32,
    0.649898f32,
    -1.432258f32,
    -0.456710f32,
    -1.018123f32,
    -0.348559f32,
    -1.225226f32,
    -0.170717f32,
    -0.354072f32,
    0.068292f32,
    -0.234168f32,
    0.277503f32,
    0.179134f32,
    0.907420f32,
    0.354626f32,
    -0.627210f32,
    0.905779f32,
    0.512612f32,
    0.161190f32,
    -0.843177f32,
    0.014953f32,
    -0.354983f32,
    0.011116f32,
    -0.429598f32,
    -1.017138f32,
    -0.211432f32,
    0.941840f32,
    -0.281747f32,
    0.957776f32,
    -0.541914f32,
    1.041880f32,
    -0.433580f32,
    -1.416451f32,
    -0.166467f32,
];
static av1_tx_split_nn_bias_4x16_layer0: [f32; 16] = [
    3.086118f32,
    -3.235095f32,
    4.830956f32,
    -0.165706f32,
    0.955031f32,
    4.055783f32,
    -0.311489f32,
    4.660205f32,
    -0.576277f32,
    -0.248111f32,
    -0.790519f32,
    -1.686412f32,
    -1.191704f32,
    -3.800073f32,
    4.121552f32,
    -1.399397f32,
];
static av1_tx_split_nn_weights_4x16_layer1: [f32; 16] = [
    -0.758677f32,
    0.388776f32,
    0.439906f32,
    0.011390f32,
    -0.084319f32,
    -0.667969f32,
    -0.467316f32,
    -0.875491f32,
    -0.160668f32,
    0.805292f32,
    0.114393f32,
    -0.549682f32,
    0.462109f32,
    0.343315f32,
    1.092593f32,
    0.483152f32,
];
static av1_tx_split_nn_bias_4x16_layer1: [f32; 1] = [0.8205083f32];
static av1_tx_split_nnconfig_4x16: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 8,
    num_outputs: 1,
    num_hidden_layers: 1,
    num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_4x16_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_4x16_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_4x16_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_4x16_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_split_nn_weights_16x32_layer0: [f32; 256] = [
    0.180713f32,
    0.033211f32,
    0.607561f32,
    0.138642f32,
    0.637204f32,
    -0.000940f32,
    0.012630f32,
    0.358109f32,
    0.022238f32,
    0.190418f32,
    0.079088f32,
    0.065925f32,
    0.038242f32,
    0.162380f32,
    -0.122728f32,
    0.379382f32,
    -0.303283f32,
    -0.327550f32,
    0.029120f32,
    -0.284553f32,
    0.269588f32,
    -0.309805f32,
    -0.241036f32,
    -0.161103f32,
    -0.304887f32,
    0.239843f32,
    -0.149146f32,
    0.311234f32,
    -0.073640f32,
    -0.132718f32,
    0.178901f32,
    0.474712f32,
    0.020280f32,
    0.063685f32,
    -0.609170f32,
    -0.013658f32,
    -0.338074f32,
    0.250429f32,
    0.082978f32,
    -0.186315f32,
    -0.788959f32,
    0.039859f32,
    -0.426461f32,
    -0.001524f32,
    -0.447211f32,
    0.378102f32,
    0.315617f32,
    0.017428f32,
    0.745494f32,
    -0.219024f32,
    0.512836f32,
    0.200522f32,
    0.680449f32,
    0.313686f32,
    -0.412569f32,
    -0.132927f32,
    0.631120f32,
    0.042735f32,
    0.336153f32,
    0.044772f32,
    0.432606f32,
    0.175681f32,
    -0.634411f32,
    -0.073509f32,
    -0.040643f32,
    -0.559260f32,
    -0.104034f32,
    -0.570495f32,
    -0.247365f32,
    0.063256f32,
    -0.582021f32,
    -0.492585f32,
    -0.194955f32,
    -0.207934f32,
    -0.506627f32,
    0.021743f32,
    -0.416518f32,
    0.320876f32,
    0.115889f32,
    0.149399f32,
    -0.229376f32,
    0.095505f32,
    0.115191f32,
    -0.471921f32,
    0.113068f32,
    0.343684f32,
    -0.036831f32,
    0.021240f32,
    0.295112f32,
    0.031166f32,
    0.448201f32,
    -0.132241f32,
    0.164032f32,
    0.355572f32,
    0.072154f32,
    0.017335f32,
    -0.046113f32,
    0.178719f32,
    -0.026881f32,
    -0.242590f32,
    0.055073f32,
    -0.012958f32,
    0.077904f32,
    0.351356f32,
    0.107655f32,
    0.260568f32,
    -0.080052f32,
    -0.197553f32,
    0.085763f32,
    0.263416f32,
    -0.327741f32,
    0.158855f32,
    0.056899f32,
    -0.162121f32,
    0.339518f32,
    -0.571204f32,
    0.264966f32,
    -0.252214f32,
    -0.202560f32,
    -0.134213f32,
    -0.330188f32,
    0.009470f32,
    -0.468376f32,
    -0.065240f32,
    -0.307957f32,
    0.116479f32,
    -0.222238f32,
    -0.458716f32,
    0.186493f32,
    -0.391415f32,
    0.118649f32,
    -0.104653f32,
    -0.259958f32,
    -0.332081f32,
    -0.403785f32,
    -0.050147f32,
    -0.573511f32,
    0.177117f32,
    -0.598358f32,
    0.164947f32,
    -0.119694f32,
    -0.058520f32,
    0.203829f32,
    -0.267404f32,
    -0.048202f32,
    -0.600006f32,
    0.181594f32,
    -0.731805f32,
    0.146417f32,
    -0.687148f32,
    -1.210525f32,
    -0.450101f32,
    -0.620635f32,
    0.208825f32,
    -0.611357f32,
    0.112202f32,
    -0.309468f32,
    -0.323545f32,
    0.357770f32,
    0.308061f32,
    0.553199f32,
    0.049012f32,
    0.530093f32,
    -0.208597f32,
    0.607882f32,
    -0.058120f32,
    -0.527634f32,
    0.018136f32,
    0.060753f32,
    0.118894f32,
    0.175649f32,
    0.014731f32,
    0.428318f32,
    -0.106465f32,
    -0.119077f32,
    0.080179f32,
    0.524997f32,
    0.368286f32,
    0.528286f32,
    0.213659f32,
    0.639286f32,
    0.195079f32,
    -0.049815f32,
    -0.092008f32,
    -0.302958f32,
    0.298149f32,
    -0.173870f32,
    -0.145205f32,
    -0.233589f32,
    -0.303368f32,
    0.141275f32,
    0.325622f32,
    -0.115293f32,
    0.155188f32,
    0.047225f32,
    0.231050f32,
    -0.167447f32,
    0.349754f32,
    0.295544f32,
    -0.319466f32,
    0.095144f32,
    0.174612f32,
    -0.194652f32,
    0.305915f32,
    -0.239008f32,
    -0.037453f32,
    0.280696f32,
    0.125850f32,
    0.749196f32,
    -0.101919f32,
    0.791808f32,
    -0.236811f32,
    0.064157f32,
    0.032865f32,
    -0.225911f32,
    0.350384f32,
    0.723183f32,
    -0.103992f32,
    0.483085f32,
    -0.123992f32,
    0.602138f32,
    0.023895f32,
    -0.692601f32,
    -0.118387f32,
    0.162527f32,
    0.145178f32,
    -0.184702f32,
    -0.017753f32,
    -0.159436f32,
    0.124105f32,
    -0.131067f32,
    0.310275f32,
    0.151499f32,
    0.138924f32,
    0.537459f32,
    0.263212f32,
    0.615896f32,
    0.281255f32,
    0.021293f32,
    -0.473459f32,
    0.210145f32,
    -0.056682f32,
    0.063658f32,
    0.377254f32,
    -0.314410f32,
    -0.183487f32,
    0.300384f32,
    0.328471f32,
    0.164694f32,
    -0.159272f32,
    -0.160942f32,
    -0.502861f32,
    -0.129147f32,
    0.045916f32,
    -0.606865f32,
    -0.101378f32,
];
static av1_tx_split_nn_bias_16x32_layer0: [f32; 32] = [
    0.051664f32,
    -0.212487f32,
    -0.077596f32,
    -0.818467f32,
    0.638475f32,
    -0.759937f32,
    0.157198f32,
    0.989640f32,
    1.586035f32,
    0.431144f32,
    0.041605f32,
    0.543085f32,
    0.498379f32,
    0.320504f32,
    0.134233f32,
    0.670979f32,
    -0.105562f32,
    -1.574879f32,
    1.261812f32,
    -0.287530f32,
    -1.610592f32,
    0.730899f32,
    -0.894240f32,
    -0.657790f32,
    0.270806f32,
    -0.181708f32,
    0.298578f32,
    0.817240f32,
    -0.221508f32,
    -0.201771f32,
    -0.294389f32,
    1.456413f32,
];
static av1_tx_split_nn_weights_16x32_layer1: [f32; 32] = [
    1.208914f32,
    0.324728f32,
    0.383352f32,
    -0.874321f32,
    0.172565f32,
    -0.580927f32,
    -0.432927f32,
    0.433698f32,
    -0.801935f32,
    0.672028f32,
    0.563493f32,
    0.260077f32,
    -0.200557f32,
    -0.121638f32,
    0.530735f32,
    -0.525196f32,
    0.281799f32,
    0.624204f32,
    -0.662775f32,
    -0.230887f32,
    0.980989f32,
    0.223437f32,
    -0.790591f32,
    0.600724f32,
    -0.273445f32,
    0.427635f32,
    -0.501641f32,
    -0.878390f32,
    0.234731f32,
    -0.172550f32,
    0.418904f32,
    1.792187f32,
];
static av1_tx_split_nn_bias_16x32_layer1: [f32; 1] = [-0.29233751f32];
static av1_tx_split_nnconfig_16x32: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 8,
    num_outputs: 1,
    num_hidden_layers: 1,
    num_hidden_nodes: [32, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_16x32_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_16x32_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_16x32_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_16x32_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_split_nn_weights_32x64_layer0: [f32; 256] = [
    0.031614f32,
    -0.110926f32,
    0.052418f32,
    -0.702506f32,
    0.045708f32,
    0.238329f32,
    -0.021806f32,
    -0.208128f32,
    0.509745f32,
    -0.293891f32,
    0.277788f32,
    0.113937f32,
    0.741576f32,
    0.062848f32,
    0.351878f32,
    0.212532f32,
    0.385842f32,
    0.081517f32,
    0.398502f32,
    -0.015156f32,
    0.242616f32,
    0.214619f32,
    -0.182678f32,
    -0.170546f32,
    0.110605f32,
    -0.236749f32,
    -0.023831f32,
    -0.285243f32,
    0.147156f32,
    -0.257639f32,
    0.341355f32,
    -0.571641f32,
    -0.721797f32,
    0.139588f32,
    -0.518494f32,
    -0.206526f32,
    -0.570560f32,
    -0.184295f32,
    0.110271f32,
    0.210292f32,
    -0.109132f32,
    -0.001080f32,
    0.129251f32,
    -0.204230f32,
    -0.396312f32,
    -0.183024f32,
    0.421243f32,
    -0.013154f32,
    0.222627f32,
    0.169826f32,
    0.226037f32,
    0.218153f32,
    -0.343528f32,
    0.274906f32,
    -0.156632f32,
    0.250261f32,
    -0.484020f32,
    0.019909f32,
    -0.349575f32,
    -0.286643f32,
    -0.507396f32,
    0.202446f32,
    -0.154110f32,
    -0.292644f32,
    0.122666f32,
    0.306963f32,
    0.424895f32,
    0.005579f32,
    0.494094f32,
    -0.079551f32,
    0.473740f32,
    0.352414f32,
    -0.356917f32,
    0.264331f32,
    -0.554487f32,
    0.119978f32,
    0.012291f32,
    -0.141641f32,
    -0.254714f32,
    -0.213723f32,
    -0.116701f32,
    -0.011267f32,
    0.190025f32,
    -0.118501f32,
    0.305151f32,
    -0.316782f32,
    -0.220801f32,
    -0.308420f32,
    -0.324285f32,
    0.421329f32,
    -0.177066f32,
    -0.055114f32,
    0.229698f32,
    -0.199523f32,
    0.054278f32,
    0.365020f32,
    -0.060586f32,
    -0.300618f32,
    0.157563f32,
    -0.064338f32,
    -0.005711f32,
    -0.176991f32,
    -0.424502f32,
    -0.111914f32,
    0.092608f32,
    0.126621f32,
    0.078547f32,
    0.148008f32,
    0.024221f32,
    0.124599f32,
    0.001343f32,
    0.059402f32,
    0.453753f32,
    0.047102f32,
    0.242544f32,
    0.055735f32,
    -0.067451f32,
    -0.170061f32,
    -0.170469f32,
    -0.232173f32,
    0.214908f32,
    0.248889f32,
    0.544348f32,
    -0.084566f32,
    0.402478f32,
    0.298031f32,
    0.099038f32,
    -0.238019f32,
    -0.475085f32,
    -0.070042f32,
    -0.754955f32,
    -0.049095f32,
    -0.783801f32,
    -0.099857f32,
    -0.582008f32,
    -0.055194f32,
    -0.103655f32,
    0.143689f32,
    0.100219f32,
    0.293934f32,
    0.099271f32,
    -0.036320f32,
    0.356626f32,
    -0.261445f32,
    0.879544f32,
    0.000878f32,
    0.532920f32,
    -0.093918f32,
    0.508867f32,
    -0.040215f32,
    -0.789042f32,
    -0.145380f32,
    -0.090040f32,
    -0.066636f32,
    0.015212f32,
    0.352989f32,
    -0.058831f32,
    -0.164588f32,
    0.039890f32,
    0.122861f32,
    0.222508f32,
    0.061217f32,
    0.466487f32,
    0.022666f32,
    0.423777f32,
    -0.002200f32,
    -0.656835f32,
    -0.099760f32,
    -0.520606f32,
    0.303204f32,
    -0.563620f32,
    -0.160922f32,
    -0.243203f32,
    0.313354f32,
    -0.336516f32,
    -0.206764f32,
    -0.236040f32,
    0.325899f32,
    -0.418748f32,
    0.163205f32,
    -0.476242f32,
    -0.121928f32,
    0.139178f32,
    -0.157193f32,
    -0.531766f32,
    -0.180202f32,
    -0.485254f32,
    0.187703f32,
    -0.440072f32,
    0.137854f32,
    0.029139f32,
    0.109530f32,
    -0.078475f32,
    -0.360618f32,
    -0.334672f32,
    -0.350890f32,
    -0.403976f32,
    0.180336f32,
    -0.304542f32,
    0.005123f32,
    0.413995f32,
    0.314639f32,
    0.342648f32,
    -0.293264f32,
    0.358135f32,
    -0.180425f32,
    -0.369530f32,
    -0.048413f32,
    0.498366f32,
    0.121875f32,
    0.270948f32,
    -0.187966f32,
    0.342503f32,
    0.174420f32,
    -0.352105f32,
    0.088080f32,
    0.008277f32,
    0.020275f32,
    -0.002381f32,
    0.504389f32,
    -0.018832f32,
    -0.366047f32,
    -0.090947f32,
    -0.168150f32,
    0.016184f32,
    -0.328914f32,
    0.089579f32,
    -0.017349f32,
    0.005844f32,
    -0.005010f32,
    -1.857514f32,
    -0.282426f32,
    0.010177f32,
    -0.214727f32,
    -0.182529f32,
    0.156943f32,
    -0.162032f32,
    -0.472654f32,
    0.069432f32,
    0.016901f32,
    -0.767905f32,
    0.137129f32,
    -0.411463f32,
    0.049056f32,
    -0.431657f32,
    -0.037641f32,
    0.785500f32,
    0.046225f32,
    0.195831f32,
    0.245204f32,
    0.368614f32,
    0.212261f32,
    0.440626f32,
    -0.158048f32,
    -0.461031f32,
    -0.146280f32,
];
static av1_tx_split_nn_bias_32x64_layer0: [f32; 32] = [
    0.490777f32,
    -1.894238f32,
    0.621333f32,
    -0.076756f32,
    0.286298f32,
    0.286375f32,
    -0.126431f32,
    -0.350034f32,
    -1.017572f32,
    0.620125f32,
    0.408128f32,
    0.238756f32,
    -0.060728f32,
    0.210912f32,
    0.043124f32,
    0.445649f32,
    0.907025f32,
    0.360272f32,
    1.083101f32,
    -0.068952f32,
    1.062348f32,
    0.396354f32,
    0.280075f32,
    0.501732f32,
    0.328422f32,
    0.066241f32,
    0.474697f32,
    0.126313f32,
    0.741206f32,
    0.314796f32,
    0.552712f32,
    0.299410f32,
];
static av1_tx_split_nn_weights_32x64_layer1: [f32; 32] = [
    1.033823f32,
    0.603439f32,
    0.304591f32,
    -0.279940f32,
    -0.780909f32,
    -0.132801f32,
    0.154059f32,
    0.662014f32,
    -0.718368f32,
    0.198733f32,
    0.039766f32,
    -0.208516f32,
    -0.104909f32,
    -0.394209f32,
    0.081617f32,
    0.365041f32,
    -0.874960f32,
    -0.063315f32,
    -1.189897f32,
    0.337225f32,
    0.410893f32,
    0.307519f32,
    0.221323f32,
    0.233895f32,
    0.469536f32,
    0.438557f32,
    0.280144f32,
    0.422423f32,
    -1.394513f32,
    0.781900f32,
    0.352981f32,
    0.111265f32,
];
static av1_tx_split_nn_bias_32x64_layer1: [f32; 1] = [-0.18160765f32];
static av1_tx_split_nnconfig_32x64: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 8,
    num_outputs: 1,
    num_hidden_layers: 1,
    num_hidden_nodes: [32, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_32x64_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_32x64_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_32x64_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_32x64_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_split_nn_weights_8x32_layer0: [f32; 192] = [
    -0.687846f32,
    0.121404f32,
    -0.372905f32,
    0.126770f32,
    -0.103298f32,
    -0.101650f32,
    -0.148490f32,
    -0.271740f32,
    0.682915f32,
    -0.079765f32,
    0.634347f32,
    -0.151503f32,
    0.287692f32,
    -0.079072f32,
    -0.236948f32,
    0.065064f32,
    0.713383f32,
    0.397123f32,
    0.553621f32,
    0.368529f32,
    0.767663f32,
    -0.046601f32,
    -0.392402f32,
    -0.294822f32,
    -0.292325f32,
    -0.010573f32,
    -0.837945f32,
    0.050113f32,
    -0.811360f32,
    0.199162f32,
    0.150832f32,
    0.011602f32,
    0.369694f32,
    -0.225876f32,
    0.234113f32,
    -0.269808f32,
    0.303805f32,
    -0.190281f32,
    -0.451136f32,
    0.209755f32,
    -0.308894f32,
    0.326956f32,
    0.313591f32,
    0.089923f32,
    -0.095754f32,
    0.390981f32,
    0.467366f32,
    0.169670f32,
    0.853322f32,
    0.054055f32,
    0.830319f32,
    -0.121918f32,
    0.262019f32,
    -0.093526f32,
    0.385558f32,
    0.419174f32,
    0.040198f32,
    -0.347030f32,
    -0.450492f32,
    -0.106764f32,
    0.487502f32,
    -0.204188f32,
    0.430374f32,
    -0.116388f32,
    0.236407f32,
    -0.157376f32,
    0.732294f32,
    -0.651387f32,
    0.347446f32,
    0.342575f32,
    0.048406f32,
    0.187657f32,
    0.434899f32,
    -0.447782f32,
    0.032728f32,
    -0.071168f32,
    -0.255327f32,
    0.104174f32,
    0.095689f32,
    -0.431743f32,
    0.725694f32,
    0.031797f32,
    0.523171f32,
    0.061801f32,
    0.469804f32,
    -0.071068f32,
    -0.059024f32,
    -0.211937f32,
    0.392134f32,
    -0.321490f32,
    0.366060f32,
    -0.427798f32,
    0.166771f32,
    0.299652f32,
    0.044660f32,
    0.205142f32,
    0.039133f32,
    -0.051835f32,
    -0.465475f32,
    0.216976f32,
    -0.341156f32,
    0.095358f32,
    0.230807f32,
    0.201674f32,
    0.279266f32,
    -0.713534f32,
    -0.091690f32,
    -0.569708f32,
    -0.119001f32,
    0.252160f32,
    -1.544578f32,
    -0.284477f32,
    0.555348f32,
    0.226471f32,
    0.347690f32,
    0.034365f32,
    0.770835f32,
    -0.241859f32,
    -0.130241f32,
    0.292936f32,
    0.396622f32,
    -0.417916f32,
    0.492224f32,
    0.125517f32,
    0.344824f32,
    0.232172f32,
    -0.432106f32,
    -0.278745f32,
    0.035069f32,
    -0.307247f32,
    -0.120760f32,
    0.170950f32,
    0.433601f32,
    0.044286f32,
    0.141463f32,
    -0.041382f32,
    0.529346f32,
    0.010868f32,
    -0.323674f32,
    0.185205f32,
    0.623459f32,
    0.232842f32,
    -0.406693f32,
    -0.142944f32,
    0.222988f32,
    0.343634f32,
    0.065401f32,
    0.002621f32,
    0.805335f32,
    -0.426926f32,
    0.279181f32,
    0.131364f32,
    0.192339f32,
    -0.402391f32,
    0.544120f32,
    -0.060618f32,
    0.467780f32,
    0.165224f32,
    -0.373131f32,
    0.002427f32,
    0.688064f32,
    0.322317f32,
    0.259713f32,
    0.130583f32,
    0.185032f32,
    -0.189111f32,
    -0.067821f32,
    0.010875f32,
    0.644724f32,
    -0.179291f32,
    0.463222f32,
    0.155230f32,
    0.721384f32,
    -0.046019f32,
    0.438501f32,
    0.440027f32,
    -0.462090f32,
    -0.002039f32,
    -0.468026f32,
    -0.008890f32,
    -0.328530f32,
    0.370102f32,
    0.482531f32,
    0.043471f32,
    -0.469732f32,
    -0.532663f32,
    0.122081f32,
    -0.379659f32,
    0.037219f32,
    -0.519913f32,
    -0.128975f32,
    -0.404365f32,
];
static av1_tx_split_nn_bias_8x32_layer0: [f32; 24] = [
    -1.198965f32,
    0.395204f32,
    -0.408627f32,
    -0.021654f32,
    -0.658355f32,
    0.154525f32,
    -0.288354f32,
    1.207574f32,
    0.411608f32,
    0.964678f32,
    -1.176893f32,
    1.059006f32,
    -0.472969f32,
    2.087975f32,
    1.065536f32,
    0.595569f32,
    0.197907f32,
    -0.349938f32,
    1.013651f32,
    -0.931093f32,
    -0.973595f32,
    -0.459094f32,
    -1.253062f32,
    1.624782f32,
];
static av1_tx_split_nn_weights_8x32_layer1: [f32; 24] = [
    0.815787f32,
    -0.393465f32,
    -0.483427f32,
    -0.565592f32,
    0.493494f32,
    0.430229f32,
    -0.507073f32,
    -0.251379f32,
    -0.353418f32,
    -0.495445f32,
    0.820029f32,
    0.649146f32,
    -0.487383f32,
    1.844503f32,
    0.480324f32,
    -0.982705f32,
    -0.501446f32,
    -0.220584f32,
    0.334299f32,
    0.802238f32,
    0.805838f32,
    -0.487848f32,
    0.300772f32,
    -1.232857f32,
];
static av1_tx_split_nn_bias_8x32_layer1: [f32; 1] = [0.13435879f32];
static av1_tx_split_nnconfig_8x32: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 8,
    num_outputs: 1,
    num_hidden_layers: 1,
    num_hidden_nodes: [24, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_8x32_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_8x32_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_8x32_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_8x32_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_split_nn_weights_16x64_layer0: [f32; 128] = [
    -0.378223f32,
    -0.124216f32,
    -0.514089f32,
    -0.110117f32,
    -0.585801f32,
    -0.094838f32,
    -0.455385f32,
    -0.220254f32,
    -0.504568f32,
    -0.082351f32,
    -0.476420f32,
    -0.253993f32,
    -0.454709f32,
    -0.059461f32,
    0.210313f32,
    -0.155683f32,
    0.192968f32,
    -0.127804f32,
    0.471996f32,
    0.253377f32,
    0.472625f32,
    0.485322f32,
    0.150560f32,
    0.164868f32,
    -0.475587f32,
    0.447559f32,
    -0.455759f32,
    -0.306665f32,
    -0.194866f32,
    -0.283716f32,
    -0.243897f32,
    0.293020f32,
    -0.308298f32,
    -0.191904f32,
    -0.468568f32,
    0.014053f32,
    -0.618848f32,
    0.096273f32,
    -0.444586f32,
    0.347750f32,
    -0.280643f32,
    -0.062872f32,
    0.118661f32,
    0.540099f32,
    0.104141f32,
    -0.279300f32,
    -0.098721f32,
    -0.173427f32,
    -0.984558f32,
    -0.424559f32,
    -0.411928f32,
    -0.120875f32,
    -0.488999f32,
    -0.050716f32,
    -0.523103f32,
    0.093620f32,
    -0.930396f32,
    -0.431997f32,
    -1.163297f32,
    0.190384f32,
    -0.422581f32,
    -0.005354f32,
    0.450552f32,
    0.369210f32,
    0.562484f32,
    0.679922f32,
    0.282099f32,
    -0.039075f32,
    0.404196f32,
    0.006371f32,
    0.069679f32,
    -0.196160f32,
    -0.213675f32,
    0.275187f32,
    -0.104235f32,
    -0.193090f32,
    0.003116f32,
    -0.252454f32,
    -0.094591f32,
    0.210439f32,
    -0.137070f32,
    0.145043f32,
    0.024558f32,
    0.121718f32,
    0.010138f32,
    0.301651f32,
    -0.377990f32,
    0.444414f32,
    0.001845f32,
    -0.095334f32,
    0.550259f32,
    0.087603f32,
    0.792492f32,
    -0.044584f32,
    0.641706f32,
    -0.328458f32,
    -0.447791f32,
    0.135376f32,
    0.356385f32,
    0.135748f32,
    0.310370f32,
    0.293757f32,
    -0.062000f32,
    -0.056368f32,
    0.343930f32,
    0.312039f32,
    0.370763f32,
    0.452381f32,
    -0.023630f32,
    -0.185909f32,
    0.422277f32,
    -0.006306f32,
    0.045166f32,
    0.423359f32,
    -0.157735f32,
    -0.084901f32,
    0.219527f32,
    -0.209510f32,
    0.575057f32,
    0.249276f32,
    0.069267f32,
    0.233898f32,
    -0.229392f32,
    0.117197f32,
    -0.038551f32,
    0.293976f32,
    0.101996f32,
    0.120878f32,
];
static av1_tx_split_nn_bias_16x64_layer0: [f32; 16] = [
    1.036995f32,
    0.160249f32,
    0.100264f32,
    0.694881f32,
    0.694677f32,
    0.128379f32,
    -0.843405f32,
    -0.405515f32,
    0.104139f32,
    0.182980f32,
    -0.025472f32,
    0.901067f32,
    -0.299866f32,
    -0.103079f32,
    -0.190352f32,
    -0.048121f32,
];
static av1_tx_split_nn_weights_16x64_layer1: [f32; 16] = [
    -1.778868f32,
    0.174690f32,
    0.211991f32,
    0.712138f32,
    0.589352f32,
    0.466652f32,
    1.029146f32,
    -0.490044f32,
    0.483015f32,
    0.600215f32,
    -0.577776f32,
    -0.755546f32,
    0.348337f32,
    -0.205082f32,
    0.347129f32,
    -0.322277f32,
];
static av1_tx_split_nn_bias_16x64_layer1: [f32; 1] = [0.04230947f32];
static av1_tx_split_nnconfig_16x64: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: 8,
    num_outputs: 1,
    num_hidden_layers: 1,
    num_hidden_nodes: [16, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_16x64_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_weights_16x64_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_16x64_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_tx_split_nn_bias_16x64_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_tx_split_nnconfig_map: [Option<&'static SyncNnConfig>; 19] = [
    None,
    Some(&av1_tx_split_nnconfig_8x8),
    Some(&av1_tx_split_nnconfig_16x16),
    Some(&av1_tx_split_nnconfig_32x32),
    Some(&av1_tx_split_nnconfig_64x64),
    Some(&av1_tx_split_nnconfig_4x8),
    Some(&av1_tx_split_nnconfig_4x8),
    Some(&av1_tx_split_nnconfig_8x16),
    Some(&av1_tx_split_nnconfig_8x16),
    Some(&av1_tx_split_nnconfig_16x32),
    Some(&av1_tx_split_nnconfig_16x32),
    Some(&av1_tx_split_nnconfig_32x64),
    Some(&av1_tx_split_nnconfig_32x64),
    Some(&av1_tx_split_nnconfig_4x16),
    Some(&av1_tx_split_nnconfig_4x16),
    Some(&av1_tx_split_nnconfig_8x32),
    Some(&av1_tx_split_nnconfig_8x32),
    Some(&av1_tx_split_nnconfig_16x64),
    Some(&av1_tx_split_nnconfig_16x64),
];
static av1_intra_tx_split_8x8_mean: [f32; 14] = [
    0.110706f32,
    18.901518f32,
    0.250436f32,
    13.483487f32,
    0.118141f32,
    14.318728f32,
    0.028409f32,
    14.257664f32,
    0.045839f32,
    15.143358f32,
    9.702971f32,
    14.300809f32,
    6.018646f32,
    3.682534f32,
];
static av1_intra_tx_split_8x8_std: [f32; 14] = [
    13.750575f32,
    13.440116f32,
    14.334330f32,
    12.236641f32,
    18.415247f32,
    12.733355f32,
    18.309339f32,
    12.858130f32,
    23.465142f32,
    13.447014f32,
    8.625048f32,
    10.456774f32,
    1.185447f32,
    1.810423f32,
];
static av1_intra_tx_split_nn_weights_8x8_layer0: [f32; 224] = [
    -0.156142f32,
    -0.753623f32,
    0.026883f32,
    0.039188f32,
    -0.035310f32,
    0.106140f32,
    0.051622f32,
    0.077838f32,
    0.101632f32,
    0.107278f32,
    0.232200f32,
    0.269083f32,
    0.048966f32,
    -1.553293f32,
    -0.113983f32,
    -0.151248f32,
    -0.067369f32,
    0.787292f32,
    0.076651f32,
    -0.802634f32,
    0.266414f32,
    1.107563f32,
    -0.068848f32,
    -0.956468f32,
    -0.074920f32,
    -0.192258f32,
    0.006207f32,
    0.176196f32,
    -0.493442f32,
    0.152290f32,
    -0.208874f32,
    -0.014658f32,
    0.297385f32,
    -0.351695f32,
    0.246295f32,
    -0.178519f32,
    -0.204191f32,
    0.049663f32,
    -0.330343f32,
    -0.299754f32,
    0.246215f32,
    -0.014558f32,
    -0.117611f32,
    0.206445f32,
    0.045840f32,
    -0.047563f32,
    -0.049679f32,
    0.406892f32,
    -0.052307f32,
    -1.513404f32,
    0.166166f32,
    0.520760f32,
    -0.143320f32,
    -0.593928f32,
    -0.010533f32,
    0.250752f32,
    0.076738f32,
    0.537512f32,
    -0.082619f32,
    -1.534031f32,
    0.047109f32,
    0.634247f32,
    -0.089730f32,
    0.545534f32,
    -0.022742f32,
    -0.779047f32,
    -0.606358f32,
    -0.199145f32,
    -0.051269f32,
    0.248784f32,
    0.327545f32,
    -0.851751f32,
    0.071739f32,
    0.035975f32,
    0.387781f32,
    -0.136427f32,
    -0.284436f32,
    0.578449f32,
    -0.198276f32,
    0.579950f32,
    0.600111f32,
    -0.370164f32,
    -0.215297f32,
    0.517342f32,
    0.200061f32,
    -2.507660f32,
    -0.030851f32,
    0.227315f32,
    -0.078289f32,
    0.276052f32,
    -0.050281f32,
    0.251481f32,
    -0.139318f32,
    0.281175f32,
    0.226524f32,
    0.058968f32,
    0.197436f32,
    0.517294f32,
    -0.105914f32,
    -1.599567f32,
    0.064985f32,
    0.043209f32,
    -0.280038f32,
    0.126874f32,
    0.330387f32,
    -0.014407f32,
    0.031241f32,
    0.237801f32,
    0.948959f32,
    -0.253791f32,
    -0.022622f32,
    -0.061430f32,
    0.265852f32,
    0.750823f32,
    0.086606f32,
    0.853527f32,
    -0.180971f32,
    -1.255744f32,
    -0.152979f32,
    -1.022198f32,
    -0.044708f32,
    0.506424f32,
    -0.501968f32,
    -0.416863f32,
    -0.012688f32,
    0.193523f32,
    -0.093698f32,
    0.430875f32,
    0.007379f32,
    0.019278f32,
    0.080890f32,
    0.462755f32,
    -0.054326f32,
    -0.157611f32,
    -0.004851f32,
    -1.275676f32,
    -0.060528f32,
    -0.508170f32,
    0.195429f32,
    -0.023534f32,
    0.355211f32,
    0.983561f32,
    -0.122036f32,
    -0.911948f32,
    -0.172280f32,
    -1.135245f32,
    -0.043211f32,
    0.576456f32,
    -0.075247f32,
    0.429734f32,
    -0.246309f32,
    -0.355575f32,
    -0.048809f32,
    0.217113f32,
    0.078385f32,
    0.720341f32,
    0.007070f32,
    0.144617f32,
    -0.167642f32,
    0.303056f32,
    -0.031425f32,
    0.123448f32,
    -0.320530f32,
    0.164070f32,
    -0.497849f32,
    -0.233918f32,
    -0.032123f32,
    0.084983f32,
    0.312216f32,
    0.062609f32,
    -0.389815f32,
    0.237593f32,
    0.000157f32,
    -0.642068f32,
    0.167898f32,
    0.495234f32,
    -0.083493f32,
    -0.555971f32,
    0.124437f32,
    0.381125f32,
    -0.459219f32,
    0.047924f32,
    -0.138222f32,
    -2.232816f32,
    0.127585f32,
    -0.102420f32,
    0.131598f32,
    0.036837f32,
    -0.163055f32,
    -0.067429f32,
    -0.078521f32,
    -0.055666f32,
    1.387057f32,
    0.400154f32,
    -0.003355f32,
    -0.073627f32,
    -0.305098f32,
    -0.413383f32,
    -0.008266f32,
    -0.038329f32,
    0.209808f32,
    0.375777f32,
    0.037274f32,
    -0.050226f32,
    -0.100576f32,
    0.237441f32,
    0.237854f32,
    0.828296f32,
    0.001149f32,
    -0.093964f32,
    0.214051f32,
    -0.031486f32,
    -0.561307f32,
    0.014540f32,
    0.169357f32,
    0.323202f32,
    -0.395334f32,
    -0.038941f32,
    0.476800f32,
    -0.213122f32,
    -0.287521f32,
    -0.420717f32,
    -0.054142f32,
    -0.102266f32,
];
static av1_intra_tx_split_nn_bias_8x8_layer0: [f32; 16] = [
    -1.150850f32,
    -0.236404f32,
    0.184554f32,
    -0.904162f32,
    -0.949979f32,
    0.427016f32,
    -0.546867f32,
    -0.611094f32,
    -0.676570f32,
    -0.208959f32,
    -0.286384f32,
    0.562238f32,
    0.434197f32,
    -0.746518f32,
    0.123085f32,
    -0.549836f32,
];
static av1_intra_tx_split_nn_weights_8x8_layer1: [f32; 16] = [
    0.749814f32,
    0.598172f32,
    0.375611f32,
    0.751612f32,
    0.947538f32,
    -0.282228f32,
    -1.457522f32,
    -1.092290f32,
    0.738657f32,
    0.575779f32,
    0.514823f32,
    -0.560616f32,
    -0.491619f32,
    -1.482014f32,
    0.524625f32,
    -0.533590f32,
];
static av1_intra_tx_split_nn_bias_8x8_layer1: [f32; 1] = [-0.488888f32];
static av1_intra_tx_split_nnconfig_8x8: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: NUM_INTRA_TX_SPLIT_FEATURES,
    num_outputs: 1,
    num_hidden_layers: NUM_INTRA_TX_SPLIT_HIDDEN_LAYERS,
    num_hidden_nodes: [NUM_INTRA_TX_SPLIT_HIDDEN_NODES, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        ::core::ptr::addr_of!(av1_intra_tx_split_nn_weights_8x8_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_intra_tx_split_nn_weights_8x8_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
    bias: [
        ::core::ptr::addr_of!(av1_intra_tx_split_nn_bias_8x8_layer0).cast::<f32>(),
        ::core::ptr::addr_of!(av1_intra_tx_split_nn_bias_8x8_layer1).cast::<f32>(),
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
        0 as *const f32,
    ],
});
static av1_intra_tx_prune_nn_thresh_8x8: [f32; 2] = [-0.405465f32, 0.405465f32];

// SAFETY: Caller guarantees `x` points to an initialized `MACROBLOCK` whose
// `e_mbd.mi[0]` is a valid `MB_MODE_INFO` pointer matching `bsize` and `tx_size`
// is a valid transform size for `bsize`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn tx_size_cost(
    x: *const MACROBLOCK,
    b: BLOCK_SIZE,
    t: TX_SIZE,
) -> i32 {
    let xd = &raw const (*x).e_mbd;
    core::tx_size_cost_core(&*x, (**(*xd).mi).bsize, b, t, get_tx_size_context(xd))
}

// SAFETY: Caller guarantees `scores` holds 16 initialized, 32-byte-aligned `f32` values.
#[cfg(target_arch = "aarch64")]
#[inline]
unsafe fn nn_fast_softmax_16(scores: &mut Aligned32<[f32; 16]>) {
    let p = scores.0.as_mut_ptr();
    av1_nn_fast_softmax_16_c(p, p);
}

// SAFETY: Caller guarantees `scores` holds 16 initialized, 32-byte-aligned `f32` values
// meeting `av1_nn_fast_softmax_16` SIMD alignment preconditions.
#[cfg(target_arch = "x86_64")]
#[inline]
unsafe fn nn_fast_softmax_16(scores: &mut Aligned32<[f32; 16]>) {
    let p = scores.0.as_mut_ptr();
    av1_nn_fast_softmax_16.expect("non-null function pointer")(p, p);
}

type MuU32 = ::core::mem::MaybeUninit<u32>;
type MuRd = ::core::mem::MaybeUninit<RD_STATS>;

// SAFETY: Caller guarantees `x` points to a valid `MACROBLOCK` whose
// `plane[plane].src_diff` has at least the visible block dimensions at stride
// `block_size_wide[plane_bsize]` meeting `aom_sum_squares_2d_i16` SIMD
// alignment/padding preconditions, and `block_mse_q8` is either null or valid
// for a single `u32` write.
pub unsafe extern "C-unwind" fn av1_pixel_diff_dist(
    x: *const MACROBLOCK,
    p: i32,
    r: i32,
    c: i32,
    pbs: BLOCK_SIZE,
    tbs: BLOCK_SIZE,
    mse: *mut u32,
) -> i64 {
    let mut o = RawTxSearchOps::new(::core::ptr::null(), x.cast_mut(), pbs);
    o.pixel_diff_dist_out(p, r, c, pbs, tbs, mse.cast::<MuU32>().as_mut())
}

#[inline]
pub(crate) fn vartx_max_txsize_ref(
    xd: &MACROBLOCKD,
    m: &MB_MODE_INFO,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    if xd.lossless[m.segment_id() as usize] != 0 {
        return TX_4X4 as i32;
    }
    let mx = crate::av1::common::common_data::max_txsize_rect_lookup[bsize as usize];
    if plane == 0 {
        mx as i32
    } else {
        crate::av1::common::blockd::av1_get_adjusted_tx_size(mx) as i32
    }
}

#[inline]
pub(crate) fn get_tx_size_ref(plane: i32, xd: &MACROBLOCKD, m: &MB_MODE_INFO) -> TX_SIZE {
    if xd.lossless[m.segment_id() as usize] != 0 {
        TX_4X4 as TX_SIZE
    } else if plane == 0 {
        m.tx_size
    } else {
        let pd = &xd.plane[plane as usize];
        crate::av1::common::blockd::av1_get_max_uv_txsize(
            m.bsize,
            pd.subsampling_x,
            pd.subsampling_y,
        )
    }
}

mod raw_tx {
    use super::core::{self, TxSearchOps};
    use super::*;
    use crate::av1::common::av1_common_int::{
        max_block_high_for_plane, max_block_wide_for_plane, txfm_partition_context_from_vals,
    };
    use crate::av1::common::blockd::{av1_get_ext_tx_set_type, for_each_txk_cell, mbmi_is_inter};

    #[inline]
    fn default_tx_type_y(xd: &MACROBLOCKD, m: &MB_MODE_INFO, ts: TX_SIZE, sct: i32) -> TX_TYPE {
        if mbmi_is_inter(m)
            || xd.lossless[m.segment_id() as usize] != 0
            || (ts as i32) >= TX_32X32 as i32
            || sct != 0
        {
            return DCT_DCT as TX_TYPE;
        }
        match m.mode {
            1 | 5 | 8 | 10 => ADST_DCT as TX_TYPE,
            2 | 6 | 7 | 11 => DCT_ADST as TX_TYPE,
            4 | 9 | 12 => ADST_ADST as TX_TYPE,
            0 | 3 => DCT_DCT as TX_TYPE,
            _ => unreachable!("mode < INTRA_MODES"),
        }
    }
    use crate::av1::common::common_data::{
        av1_ss_size_lookup, mi_size_high, mi_size_wide, tx_size_high_unit, tx_size_wide_unit,
        txsize_to_bsize,
    };
    use crate::av1::common::quant_common::{get_iqmatrix, get_qmatrix, use_qmatrix};
    use crate::av1::common::txb_common::compute_txb_ctx;
    use crate::av1::encoder::encodemb::core_impl::build_quant_param;

    use crate::av1::encoder::encoder::field::{fld, Element as _, Field, Project as _};

    pub(super) struct RawTxSearchOps {
        cpi: *const AV1_COMP,
        x: *mut MACROBLOCK,
        tx_type_map_cap: usize,
        mi_w: usize,
        mi_h: usize,
        /// Planes the sequence has: one for monochrome.
        planes: i32,
        /// Width and height in 4x4 units of the chroma planes of the current block.
        uv: (usize, usize),
        last_qm: (*const qm_val_t, *const qm_val_t),
        last_qm_tx: TX_SIZE,
    }

    impl RawTxSearchOps {
        // SAFETY: caller guarantees `cpi` (when non-null) is valid for concurrent read access
        // across tile threads, `x` is exclusively owned by this tile thread and disjoint from
        // `(*cpi).common`/`sf`/`oxcf`, `(*x).e_mbd.tx_type_map` (when non-null) has at least
        // `(mi_size_high[b] - 1) * tx_type_map_stride + mi_size_wide[b]` writable bytes for `bs`
        // and for the size `b` of the current block `*(*x).e_mbd.mi` (when non-null). `bs` is that
        // block, a part of it, or one of its planes. For each plane the sequence has,
        // `(*x).plane[p].eobs` / `txb_entropy_ctx` have an entry for every 4x4 unit of the block in
        // that plane, `src_diff` / `coeff` / `qcoeff` / `dqcoeff` 16 samples for each of them, and the
        // source and destination buffers contain the block. `above_txfm_context` /
        // `left_txfm_context` cover `mi_size_wide[bs]` / `mi_size_high[bs]`. `mb_rd_record` is null or a
        // record whose `num` and `index_start` describe its written slots. Nobody replaces a pointer
        // in `*x` by one that breaks this while the returned value is used.
        #[inline(always)]
        pub(super) unsafe fn new(cpi: *const AV1_COMP, x: *mut MACROBLOCK, bs: BLOCK_SIZE) -> Self {
            let d = &raw const (*x).e_mbd;
            let (has_map, stride) = (!(*d).tx_type_map.is_null(), (*d).tx_type_map_stride);
            let units = |b: BLOCK_SIZE| {
                (
                    usize::from(mi_size_high[b as usize]),
                    usize::from(mi_size_wide[b as usize]),
                )
            };
            let map_len = |(h, w): (usize, usize)| (h - 1) * stride.max(0) as usize + w;
            let (h, w) = units(bs);
            // `bs` may be a chroma block, while the map always covers the whole luma block.
            let mi = (*d).mi;
            let whole = if mi.is_null() || (*mi).is_null() {
                bs
            } else {
                (**mi).bsize
            };
            let cap = if has_map {
                map_len((h, w)).max(map_len(units(whole)))
            } else {
                0
            };
            let (sx, sy) = ((*d).plane[1].subsampling_x, (*d).plane[1].subsampling_y);
            let uv_bs = av1_ss_size_lookup[whole as usize][(sx != 0) as usize][(sy != 0) as usize];
            let uv = if uv_bs < BLOCK_SIZES_ALL as BLOCK_SIZE {
                let (uh, uw) = units(uv_bs);
                (uw, uh)
            } else {
                (0, 0)
            };
            let mono = !cpi.is_null()
                && (*cpi)
                    .common
                    .seq_params
                    .as_ref()
                    .is_some_and(|s| s.monochrome != 0);
            Self {
                cpi,
                x,
                tx_type_map_cap: cap,
                mi_w: w,
                mi_h: h,
                planes: if mono { 1 } else { MAX_MB_PLANE as i32 },
                uv,
                last_qm: (::core::ptr::null(), ::core::ptr::null()),
                last_qm_tx: TX_4X4 as TX_SIZE,
            }
        }

        #[inline(always)]
        fn has_plane(&self, p: i32) -> bool {
            (0..self.planes).contains(&p)
        }

        /// Width and height of the block in plane `p`, in 4x4 units. The chroma buffers are smaller
        /// than the luma ones, so a luma block size says nothing about them.
        #[inline(always)]
        fn plane_units(&self, p: i32) -> (usize, usize) {
            if p == 0 {
                (self.mi_w, self.mi_h)
            } else {
                (self.mi_w.min(self.uv.0), self.mi_h.min(self.uv.1))
            }
        }

        /// Whether plane `p` exists and transform block `blk` of size `tx` lies inside the
        /// per-plane coefficient and end-of-block arrays.
        #[inline(always)]
        fn holds_txb(&self, p: i32, blk: i32, tx: TX_SIZE) -> bool {
            let (ts, (w, h)) = (tx as usize, self.plane_units(p));
            self.has_plane(p)
                && blk >= 0
                && ts < TX_SIZES_ALL as usize
                && blk as usize + (tx_size_wide_unit[ts] * tx_size_high_unit[ts]) as usize <= w * h
        }

        /// Whether the end-of-block position stored for `blk` is one a block of size `tx` can have.
        #[inline(always)]
        fn holds_eob(&mut self, p: i32, blk: i32, tx: TX_SIZE) -> bool {
            use core::TxSearchOps as _;
            self.with_eob_ctx(p, blk, |eob, _| i32::from(*eob) <= av1_get_max_eob(tx))
        }

        /// Whether transform type `tt` exists for size `tx`.
        #[inline(always)]
        fn holds_type(tx: TX_SIZE, tt: TX_TYPE) -> bool {
            let side = tx_size_wide[tx as usize].max(tx_size_high[tx as usize]);
            (tt as usize) < TX_TYPES as usize
                && (side <= 16 || tt == DCT_DCT as TX_TYPE || (side == 32 && tt == IDTX as TX_TYPE))
        }

        /// Whether a block of size `bs` fits plane `p` of the block this adapter was created for.
        #[inline(always)]
        fn holds_block(&self, p: i32, bs: BLOCK_SIZE) -> bool {
            let (b, (w, h)) = (bs as usize, self.plane_units(p));
            self.has_plane(p)
                && b < BLOCK_SIZES_ALL as usize
                && mi_size_wide[b] as usize <= w
                && mi_size_high[b] as usize <= h
        }

        /// Whether `w4` x `h4` 4x4 units at `(row, col)` lie inside a block of `bw4` x `bh4` units.
        #[inline(always)]
        fn holds_units(row: i32, col: i32, w4: i32, h4: i32, bw4: usize, bh4: usize) -> bool {
            row >= 0
                && col >= 0
                && i64::from(row) + i64::from(h4) <= bh4 as i64
                && i64::from(col) + i64::from(w4) <= bw4 as i64
        }

        /// Whether transform `tx` at 4x4 position `(row, col)` lies inside block `bs` of plane `p`.
        #[inline(always)]
        fn holds_tx_at(&self, p: i32, row: i32, col: i32, tx: TX_SIZE, bs: BLOCK_SIZE) -> bool {
            let (ts, b) = (tx as usize, bs as usize);
            self.holds_block(p, bs)
                && ts < TX_SIZES_ALL as usize
                && Self::holds_units(
                    row,
                    col,
                    tx_size_wide_unit[ts],
                    tx_size_high_unit[ts],
                    mi_size_wide[b] as usize,
                    mi_size_high[b] as usize,
                )
        }

        /// Whether `rows` x `cols` samples from `off` at `stride` lie inside `src_diff` of plane `p`.
        #[inline(always)]
        fn holds_diff(&self, p: i32, off: isize, stride: i32, cols: i32, rows: i32) -> bool {
            let end = i64::try_from(off).ok().and_then(|o| {
                (i64::from(rows) - 1)
                    .checked_mul(i64::from(stride))?
                    .checked_add(i64::from(cols))?
                    .checked_add(o)
            });
            let (w, h) = self.plane_units(p);
            self.has_plane(p)
                && off >= 0
                && rows > 0
                && cols > 0
                && stride >= cols
                && end.is_some_and(|e| e <= (w * h * 16) as i64)
        }

        /// Whether the matrices of `qp` are unset, or the ones last selected for size `tx`.
        #[inline(always)]
        fn holds_qmatrix(&self, qp: &QUANT_PARAM, tx: TX_SIZE) -> bool {
            (qp.qmatrix.is_null() && qp.iqmatrix.is_null())
                || ((qp.qmatrix, qp.iqmatrix) == self.last_qm && tx == self.last_qm_tx)
        }

        /// Whether the current frame buffer stores 16-bit samples.
        #[inline(always)]
        fn is_hbd(&self) -> bool {
            // SAFETY: `self.x` is a valid `MACROBLOCK` with a valid `e_mbd.cur_buf` per `new`.
            unsafe { is_cur_buf_hbd(self.xd_ptr()) != 0 }
        }

        #[cfg(test)]
        #[inline(always)]
        pub(super) fn set_test_qmatrix(&mut self, qm: &'static [qm_val_t], tx: TX_SIZE) {
            assert!(qm.len() >= av1_get_max_eob(tx) as usize);
            (self.last_qm, self.last_qm_tx) = ((qm.as_ptr(), ::core::ptr::null()), tx);
        }

        #[inline(always)]
        fn rd_cpi<T: Copy>(&self, f: Field<AV1_COMP, T>) -> T {
            assert!(!self.cpi.is_null());
            // SAFETY: `self.cpi` is valid for concurrent leaf-field reads; `f` names a field of `AV1_COMP`.
            unsafe { self.cpi.at(f).read() }
        }

        #[cfg(test)]
        #[inline(always)]
        pub(super) fn mb_rd_find_hash(&self, rec: &MB_RD_RECORD, ref_rd: i64, h: u32) -> i32 {
            core::find_mb_rd_info(rec.num, rec.index_start, ref_rd, h, |s| {
                rec.mb_rd_info[s].hash_value
            })
        }

        #[inline(always)]
        fn xd_ptr(&self) -> *mut MACROBLOCKD {
            self.x.at(fld!(MACROBLOCK, e_mbd))
        }

        #[inline(always)]
        pub(super) fn pixel_diff_dist(
            &mut self,
            plane: i32,
            blk_row: i32,
            blk_col: i32,
            plane_bsize: BLOCK_SIZE,
            tx_bsize: BLOCK_SIZE,
        ) -> (i64, u32) {
            let (pb, tb) = (plane_bsize as usize, tx_bsize as usize);
            assert!(
                self.holds_block(plane, plane_bsize)
                    && self.holds_block(plane, tx_bsize)
                    && Self::holds_units(
                        blk_row,
                        blk_col,
                        i32::from(mi_size_wide[tb]),
                        i32::from(mi_size_high[tb]),
                        mi_size_wide[pb] as usize,
                        mi_size_high[pb] as usize,
                    ),
                "pixel_diff_dist: block outside the plane"
            );
            let f = aom_sum_squares_2d_i16.expect("non-null");
            self.with_x(|x_ref| {
                let sd = x_ref.plane[plane as usize].src_diff;
                assert!(!sd.is_null());
                core::pixel_diff_dist_with(
                    x_ref,
                    plane,
                    blk_row,
                    blk_col,
                    plane_bsize,
                    tx_bsize,
                    |o, st, vc, vr| {
                        // SAFETY: the transform block lies inside the plane block (checked above) and
                        // `(vc, vr)` is its visible part, so `sd` covers it at stride `st` from `o`.
                        unsafe { f(sd.offset(o), st, vc, vr) }
                    },
                )
            })
        }

        #[inline(always)]
        pub(super) fn pixel_diff_dist_out(
            &mut self,
            plane: i32,
            blk_row: i32,
            blk_col: i32,
            plane_bsize: BLOCK_SIZE,
            tx_bsize: BLOCK_SIZE,
            mse_out: Option<&mut ::core::mem::MaybeUninit<u32>>,
        ) -> i64 {
            let (sse, mse) = self.pixel_diff_dist(plane, blk_row, blk_col, plane_bsize, tx_bsize);
            if let Some(o) = mse_out {
                o.write(mse);
            }
            sse
        }

        #[inline(always)]
        pub(super) fn run_block_rd(
            &mut self,
            a: &mut rdcost_block_args,
            p: i32,
            b: i32,
            r: i32,
            c: i32,
            pbs: BLOCK_SIZE,
            tx: TX_SIZE,
        ) {
            core::block_rd_txfm_core(self, a, p, b, r, c, pbs, tx);
        }

        #[inline(always)]
        pub(super) fn run_txfm_search_out(
            &mut self,
            bs: BLOCK_SIZE,
            mr: i32,
            br: i64,
            ry: &mut ::core::mem::MaybeUninit<RD_STATS>,
            rd: Option<&mut ::core::mem::MaybeUninit<RD_STATS>>,
            ruv: Option<&mut ::core::mem::MaybeUninit<RD_STATS>>,
        ) -> i32 {
            let (v, lr, ly, lv) = self.run_txfm_search(bs, mr, br);
            ry.write(ly);
            if let (Some(dst), Some(val)) = (rd, lr) {
                dst.write(val);
            }
            if let (Some(dst), Some(val)) = (ruv, lv) {
                dst.write(val);
            }
            v
        }

        #[inline(always)]
        pub(super) fn run_estimate_yrd(
            &mut self,
            ref_best_rd: i64,
            bs: BLOCK_SIZE,
            tx_size: TX_SIZE,
        ) -> (i64, RD_STATS) {
            let mut local = core::init_rd_stats();
            let rd = core::estimate_txfm_yrd_core(self, &mut local, ref_best_rd, bs, tx_size);
            (rd, local)
        }

        #[inline(always)]
        pub(super) fn run_recursive_yrd(&mut self, bs: BLOCK_SIZE, ref_best_rd: i64) -> RD_STATS {
            let cfg = core::TxSearchOps::read_frame_cfg(self);
            let mut local = core::invalid_rd_stats();
            core::pick_recursive_tx_size_type_yrd_core(self, &cfg, &mut local, bs, ref_best_rd);
            local
        }

        #[inline(always)]
        pub(super) fn run_uniform_yrd(&mut self, bs: BLOCK_SIZE, ref_best_rd: i64) -> RD_STATS {
            let cfg = core::TxSearchOps::read_frame_cfg(self);
            let mut local = core::init_rd_stats();
            core::pick_uniform_tx_size_type_yrd_core(self, &cfg, &mut local, bs, ref_best_rd);
            local
        }

        #[inline(always)]
        pub(super) fn run_uvrd(&mut self, bs: BLOCK_SIZE, ref_best_rd: i64) -> (i32, RD_STATS) {
            let cfg = core::TxSearchOps::read_frame_cfg(self);
            let mut local = core::init_rd_stats();
            let ok = core::txfm_uvrd_core(self, &cfg, &mut local, bs, ref_best_rd);
            (ok, local)
        }

        #[inline(always)]
        pub(super) fn run_rd_in_plane(
            &mut self,
            ref_best_rd: i64,
            current_rd: i64,
            plane: i32,
            plane_bsize: BLOCK_SIZE,
            tx_size: TX_SIZE,
            ftxs_mode: FAST_TX_SEARCH_MODE,
        ) -> RD_STATS {
            let cfg = core::TxSearchOps::read_frame_cfg(self);
            let mut local = core::invalid_rd_stats();
            core::txfm_rd_in_plane(
                self,
                &cfg,
                &mut local,
                ref_best_rd,
                current_rd,
                plane,
                plane_bsize,
                tx_size,
                ftxs_mode,
            );
            local
        }

        #[inline(always)]
        pub(super) fn run_txfm_search(
            &mut self,
            bsize: BLOCK_SIZE,
            mode_rate: i32,
            ref_best_rd: i64,
        ) -> (i32, Option<RD_STATS>, RD_STATS, Option<RD_STATS>) {
            core::txfm_search_core(self, bsize, mode_rate, ref_best_rd)
        }
    }

    impl core::TxSearchOps for RawTxSearchOps {
        #[inline(always)]
        fn with_x<R>(&mut self, f: impl FnOnce(&mut MACROBLOCK) -> R) -> R {
            // SAFETY: `self.x` is owned exclusively by this tile thread and no other alias into
            // `self.x` (or `(*self.cpi).td.mb`) is accessed while `f` runs.
            f(unsafe { &mut *self.x })
        }

        #[inline(always)]
        fn with_mi<R>(&mut self, f: impl FnOnce(&mut MB_MODE_INFO) -> R) -> R {
            // SAFETY: `(*self.x).e_mbd.mi[0]` points to the current block's initialized `MB_MODE_INFO`
            // owned exclusively by this tile thread and disjoint from `self.x`.
            f(unsafe { &mut **(*self.x).e_mbd.mi })
        }

        #[inline(always)]
        fn with_tx_type_map<R>(&mut self, len: usize, f: impl FnOnce(&mut [u8], usize) -> R) -> R {
            let (p, st) =
                self.with_x(|x| (x.e_mbd.tx_type_map, x.e_mbd.tx_type_map_stride as usize));
            assert!(len <= self.tx_type_map_cap && (len == 0 || !p.is_null()));
            // SAFETY: `len <= self.tx_type_map_cap` guarantees `tx_type_map[..len]` is writable.
            let sl = unsafe { ::core::slice::from_raw_parts_mut(p, len) };
            f(sl, st)
        }

        #[inline(always)]
        fn with_eob_ctx<R>(
            &mut self,
            p: i32,
            blk: i32,
            f: impl FnOnce(&mut u16, &mut u8) -> R,
        ) -> R {
            assert!(self.holds_txb(p, blk, TX_4X4 as TX_SIZE));
            let (ep, cp) = self.with_x(|x| {
                (
                    x.plane[p as usize].eobs,
                    x.plane[p as usize].txb_entropy_ctx,
                )
            });
            assert!(!ep.is_null() && !cp.is_null());
            // SAFETY: `p`, `blk` and non-null `ep`/`cp` are checked above;
            // `eobs` and `txb_entropy_ctx` are disjoint per-plane arrays.
            let (e, c) = unsafe { (&mut *ep.add(blk as usize), &mut *cp.add(blk as usize)) };
            f(e, c)
        }

        #[inline(always)]
        fn read_dequant(&self, p: i32) -> (i16, i16) {
            assert!(self.has_plane(p));
            let dq_p = self
                .x
                .at(fld!(MACROBLOCK, plane))
                .elem(p as usize)
                .at(fld!(macroblock_plane, dequant_QTX));
            // SAFETY: `p` is checked above and `(*self.x).plane[p].dequant_QTX` holds at least 2 `i16`s.
            unsafe {
                let q = *dq_p;
                assert!(!q.is_null());
                (*q, *q.add(1))
            }
        }

        #[inline(always)]
        fn read_frame_cfg(&self) -> core::TxFrameCfg {
            let ppi = self.rd_cpi(fld!(AV1_COMP, ppi));
            let seq = self.rd_cpi(fld!(AV1_COMP, common.seq_params));
            let gfi = self.rd_cpi(fld!(AV1_COMP, gf_frame_index)) as i32;
            assert!(!ppi.is_null() && !seq.is_null() && gfi < MAX_STATIC_GF_GROUP_LENGTH as i32);
            let gfg = ppi.at::<GF_GROUP>(fld!(AV1_PRIMARY, gf_group));
            let mono_p = seq.at(fld!(SequenceHeader, monochrome));
            // SAFETY: `ppi.gf_group` and `seq_params.monochrome` are immutable during tile search.
            let (ut, mono) = unsafe { (get_frame_update_type(gfg, gfi), mono_p.read()) };
            core::TxFrameCfg {
                tx_sf: self.rd_cpi(fld!(AV1_COMP, sf.tx_sf)),
                txfm_cfg: self.rd_cpi(fld!(AV1_COMP, oxcf.txfm_cfg)),
                use_mb_rd_hash: self.rd_cpi(fld!(AV1_COMP, sf.rd_sf.use_mb_rd_hash)),
                skip_tx_no_split_var_based_partition: self.rd_cpi(fld!(
                    AV1_COMP,
                    sf.rt_sf.skip_tx_no_split_var_based_partition
                )),
                dct_only_palette_nonrd: self
                    .rd_cpi(fld!(AV1_COMP, sf.rt_sf.dct_only_palette_nonrd)),
                perform_best_rd_based_gating_for_chroma: self.rd_cpi(fld!(
                    AV1_COMP,
                    sf.inter_sf.perform_best_rd_based_gating_for_chroma
                )),
                weighted_chroma_distortion: self
                    .rd_cpi(fld!(AV1_COMP, sf.hl_sf.weighted_chroma_distortion)),
                quant_b_adapt: self.rd_cpi(fld!(AV1_COMP, oxcf.q_cfg.quant_b_adapt)),
                reduced_tx_set_used: self
                    .rd_cpi(fld!(AV1_COMP, common.features.reduced_tx_set_used))
                    as i32,
                do_border_pad: self.rd_cpi(fld!(AV1_COMP, do_border_pad)),
                use_screen_content_tools: self.rd_cpi(fld!(AV1_COMP, use_screen_content_tools)),
                optimize_seg_arr: self.rd_cpi(fld!(AV1_COMP, optimize_seg_arr)),
                num_planes: if mono != 0 { 1 } else { MAX_MB_PLANE as i32 },
                update_type: ut,
            }
        }

        #[inline(always)]
        fn prune_2d_eval(
            &mut self,
            bs: BLOCK_SIZE,
            tx: TX_SIZE,
            r: i32,
            c: i32,
            hf: &mut [f32; 16],
            vf: &mut [f32; 16],
            hfn: i32,
            vfn: i32,
            hs: &mut [f32; 4],
            vs: &mut [f32; 4],
        ) -> bool {
            assert!(
                self.holds_tx_at(0, r, c, tx, bs)
                    && hfn >= 1
                    && (hfn as usize) <= hf.len()
                    && vfn >= 1
                    && (vfn as usize) <= vf.len()
            );
            let (Some(nh), Some(nv)) = (
                av1_tx_type_nnconfig_map_hor[tx as usize],
                av1_tx_type_nnconfig_map_ver[tx as usize],
            ) else {
                return false;
            };
            let (bw, bh, stride) = (
                tx_size_wide[tx as usize],
                tx_size_high[tx as usize],
                block_size_wide[bs as usize] as i32,
            );
            let off_i64 = i64::from(r) * 4 * i64::from(stride) + i64::from(c) * 4;
            let off = isize::try_from(off_i64).expect("src_diff offset overflow");
            let len = (bh as usize - 1)
                .checked_mul(stride as usize)
                .and_then(|v| v.checked_add(bw as usize))
                .expect("src_diff len overflow");
            let sd_base = self.with_x(|x| x.plane[0].src_diff);
            assert!(!sd_base.is_null());
            let sd = sd_base.wrapping_offset(off);
            // SAFETY: the transform block lies inside the luma block (checked above), so `src_diff`
            // holds `len` initialized `i16` samples from `off`.
            let diff_slice = unsafe { ::core::slice::from_raw_parts(sd, len) };
            core::get_energy_distribution_finer(
                diff_slice,
                stride as usize,
                bw as usize,
                bh as usize,
                hf,
                vf,
            );
            self.raw_tx_exec(
                None,
                Some(ExtraTx::Prune2d(
                    diff_slice,
                    stride,
                    bw,
                    bh,
                    &mut hf[(hfn - 1) as usize],
                    &mut vf[(vfn - 1) as usize],
                )),
            );
            self.raw_tx_exec(None, Some(ExtraTx::NnSplit(hf, &nh.0, hs)));
            self.raw_tx_exec(None, Some(ExtraTx::NnSplit(vf, &nv.0, vs)));
            true
        }

        #[inline(always)]
        fn nn_predict_split(&mut self, tx_opt: Option<TX_SIZE>, feats: &[f32]) -> Option<f32> {
            let nn = match tx_opt {
                Some(tx) => av1_tx_split_nnconfig_map[tx as usize]?,
                None => &av1_intra_tx_split_nnconfig_8x8,
            };
            assert!(feats.len() >= nn.0.num_inputs as usize);
            let mut sc = [0.0f32; 1];
            self.raw_tx_exec(None, Some(ExtraTx::NnSplit(feats, &nn.0, &mut sc)));
            Some(sc[0])
        }

        #[inline(always)]
        fn foreach_block_rd(
            &mut self,
            p: i32,
            pbs: BLOCK_SIZE,
            cur_rd: i64,
            best_rd: i64,
            ftxs: FAST_TX_SEARCH_MODE,
        ) -> (RD_STATS, i32, i32) {
            let mut args = rdcost_block_args {
                cpi: self.cpi,
                x: self.x,
                t_above: [0; 32],
                t_left: [0; 32],
                rd_stats: core::init_rd_stats(),
                current_rd: cur_rd,
                best_rd,
                exit_early: 0,
                incomplete_exit: 0,
                ftxs_mode: ftxs,
                skip_trellis: 0,
            };
            self.tx_ffi(core::TxFfi::GetEntropyContexts(
                pbs,
                p,
                &mut args.t_above,
                &mut args.t_left,
            ));
            self.raw_tx_exec(None, Some(ExtraTx::ForeachRd(p, pbs, &mut args)));
            (args.rd_stats, args.exit_early, args.incomplete_exit)
        }

        #[inline(always)]
        fn dist_block_tx_domain_qm(
            &mut self,
            p: i32,
            blk: i32,
            tx: TX_SIZE,
            tt: TX_TYPE,
        ) -> Option<(i64, i64)> {
            let qm = self.last_qm.0;
            if qm.is_null() {
                return None;
            }
            assert!(
                self.holds_txb(p, blk, tx)
                    && tx == self.last_qm_tx
                    && (tt as usize) < TX_TYPES as usize
            );
            let (n, off) = (av1_get_max_eob(tx) as usize, (blk as isize) << 4);
            let (cop, dqp) = self.with_x(|x| {
                let pl = &x.plane[p as usize];
                assert!(!pl.coeff.is_null() && !pl.dqcoeff.is_null());
                (
                    pl.coeff.wrapping_offset(off),
                    pl.dqcoeff.wrapping_offset(off),
                )
            });
            let sc = get_scan(tx, tt);
            use ::core::slice::from_raw_parts as sl;
            // SAFETY: the transform block lies inside `coeff` / `dqcoeff`, `qm` was selected for this
            // `tx`, and `(*sc).scan` belongs to it, so each holds `n` entries.
            let (co, dq, qm_s, sc_s) =
                unsafe { (sl(cop, n), sl(dqp, n), sl(qm, n), sl((*sc).scan, n)) };
            Some(crate::fast_paths::block_error_qm(co, dq, qm_s, sc_s))
        }

        #[inline(always)]
        fn dist_block_tx_domain_raw(
            &mut self,
            p: i32,
            blk: i32,
            tx: TX_SIZE,
            hbd: bool,
        ) -> (i64, i64) {
            let (mut d, mut sse) = (0i64, 0i64);
            self.raw_tx_exec(
                None,
                Some(ExtraTx::DistRaw(p, blk, tx, hbd, &mut d, &mut sse)),
            );
            (d, sse)
        }

        #[inline(always)]
        fn px_domain_recon_dist(
            &mut self,
            p: i32,
            blk: i32,
            r: i32,
            c: i32,
            tx: TX_SIZE,
            tt: TX_TYPE,
            tbs: BLOCK_SIZE,
            bsw: i32,
            bsh: i32,
            vr: i32,
            vc: i32,
            eob: i32,
            red: i32,
            hbd: bool,
            r16: &mut Aligned32<::core::mem::MaybeUninit<[u16; 4096]>>,
        ) -> u32 {
            let mut out = 0u32;
            self.raw_tx_exec(
                None,
                Some(ExtraTx::PxRecon(
                    p, blk, r, c, tx, tt, tbs, bsw, bsh, vr, vc, eob, red, hbd, r16, &mut out,
                )),
            );
            out
        }

        #[inline(always)]
        fn inv_txfm_block(
            &mut self,
            p: i32,
            blk: i32,
            r: i32,
            c: i32,
            tx: TX_SIZE,
            tt: TX_TYPE,
            eob: i32,
            red: i32,
        ) {
            self.raw_tx_exec(None, Some(ExtraTx::InvTxfm(p, blk, r, c, tx, tt, eob, red)));
        }

        #[inline(always)]
        fn model_rd_prune(&mut self, bs: BLOCK_SIZE) -> (i32, i64, u8) {
            let (mut r, mut d, mut s) = (0i32, 0i64, 0u8);
            self.raw_tx_exec(None, Some(ExtraTx::ModelPrune(bs, &mut r, &mut d, &mut s)));
            (r, d, s)
        }

        #[inline(always)]
        fn mb_rd_lookup(&mut self, bs: BLOCK_SIZE, ref_rd: i64) -> (u32, i32) {
            let (mut h, mut idx) = (0u32, -1i32);
            self.raw_tx_exec(None, Some(ExtraTx::MbLookup(bs, ref_rd, &mut h, &mut idx)));
            (h, idx)
        }

        #[inline(always)]
        fn tx_ffi(&mut self, op: core::TxFfi<'_>) -> core::TxFfiRes {
            self.raw_tx_exec(Some(op), None)
        }
    }

    enum ExtraTx<'a> {
        Prune2d(&'a [i16], i32, i32, i32, &'a mut f32, &'a mut f32),
        NnSplit(&'a [f32], &'a NN_CONFIG, &'a mut [f32]),
        ForeachRd(i32, BLOCK_SIZE, &'a mut rdcost_block_args),
        DistRaw(i32, i32, TX_SIZE, bool, &'a mut i64, &'a mut i64),
        PxRecon(
            i32,
            i32,
            i32,
            i32,
            TX_SIZE,
            TX_TYPE,
            BLOCK_SIZE,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            bool,
            &'a mut Aligned32<::core::mem::MaybeUninit<[u16; 4096]>>,
            &'a mut u32,
        ),
        InvTxfm(i32, i32, i32, i32, TX_SIZE, TX_TYPE, i32, i32),
        ModelPrune(BLOCK_SIZE, &'a mut i32, &'a mut i64, &'a mut u8),
        MbLookup(BLOCK_SIZE, i64, &'a mut u32, &'a mut i32),
    }

    impl RawTxSearchOps {
        #[cfg_attr(not(debug_assertions), inline(always))]
        fn raw_tx_exec(
            &mut self,
            mut op_opt: Option<core::TxFfi<'_>>,
            ext_opt: Option<ExtraTx<'_>>,
        ) -> core::TxFfiRes {
            use core::TxSearchOps as _;
            use core::{TxFfi as F, TxFfiRes as R, TxQuery as Q};
            if let Some(op) = op_opt {
                match op {
                    F::PixelDiffDist(p, r, c, pbs, tbs, w) => {
                        let (sse, mse) = self.pixel_diff_dist(p, r, c, pbs, tbs);
                        return R::DiffDist(sse, if w { mse } else { 0 });
                    }
                    F::UpdateTxkArray(r, c, tx, tt) => {
                        assert!(r >= 0 && c >= 0 && (tx as usize) < TX_SIZES_ALL as usize);
                        let cap = self.tx_type_map_cap;
                        self.with_tx_type_map(cap, |map, st| {
                            for_each_txk_cell(r as usize, c as usize, tx, |rr, cc| {
                                map[rr * st + cc] = tt as u8;
                            });
                        });
                        return R::Unit;
                    }
                    F::GetTxbCtx(bs, tx, p, ta, tl) => {
                        return R::TxbCtx(compute_txb_ctx(bs, tx, p, ta, tl));
                    }
                    F::TxfmPartCtxSlice(ta, tl, bs, tx) => {
                        return R::I32(txfm_partition_context_from_vals(ta[0], tl[0], bs, tx));
                    }
                    F::TxfmPartUpdateSlice(ta, tl, tx) => {
                        let bs = txsize_to_bsize[tx as usize];
                        ta[..mi_size_wide[bs as usize] as usize]
                            .fill(tx_size_wide[tx as usize] as u8);
                        tl[..mi_size_high[bs as usize] as usize]
                            .fill(tx_size_high[tx as usize] as u8);
                        return R::Unit;
                    }
                    F::SetupQuantOnly(tx, opt, qm, qba, qp) => {
                        *qp = build_quant_param(tx, opt, qm, qba);
                        self.last_qm = (qp.qmatrix, qp.iqmatrix);
                        return R::Unit;
                    }
                    F::SetupQmatrix(p, tx, tt, qp, chk) => {
                        assert!(!self.cpi.is_null() && self.has_plane(p));
                        let seg_id = self.with_mi(|m| m.segment_id()) as usize;
                        let qm = self.cpi.at(fld!(AV1_COMP, common.quant_params));
                        let xd = self.xd_ptr();
                        // SAFETY: the frame's quantizer tables are valid and not written while tiles
                        // are encoded; `xd` belongs to this tile thread and is only read here.
                        let (qm, xd) = unsafe { (&*qm, &*xd) };
                        let (ok, qm_p, iqm_p) = if chk.is_none_or(|seg| use_qmatrix(qm, xd, seg)) {
                            let pd = &xd.plane[p as usize];
                            (
                                true,
                                get_qmatrix(qm, pd, seg_id, tx, tt),
                                get_iqmatrix(qm, pd, seg_id, tx, tt),
                            )
                        } else {
                            (false, qp.qmatrix, qp.iqmatrix)
                        };
                        if ok {
                            (qp.qmatrix, qp.iqmatrix) = (qm_p, iqm_p);
                            (self.last_qm, self.last_qm_tx) = ((qm_p, iqm_p), tx);
                        } else if (qp.qmatrix, qp.iqmatrix) != self.last_qm {
                            self.last_qm = (::core::ptr::null(), ::core::ptr::null());
                        }
                        return R::Unit;
                    }
                    F::Query(Q::MaxBlockHigh(bs, p)) => {
                        assert!((0..MAX_MB_PLANE as i32).contains(&p));
                        return R::I32(self.with_x(|x| {
                            max_block_high_for_plane(
                                x.e_mbd.mb_to_bottom_edge,
                                x.e_mbd.plane[p as usize].subsampling_y,
                                bs,
                            )
                        }));
                    }
                    F::Query(Q::MaxBlockWide(bs, p)) => {
                        assert!((0..MAX_MB_PLANE as i32).contains(&p));
                        return R::I32(self.with_x(|x| {
                            max_block_wide_for_plane(
                                x.e_mbd.mb_to_right_edge,
                                x.e_mbd.plane[p as usize].subsampling_x,
                                bs,
                            )
                        }));
                    }
                    F::Query(Q::VartxMaxTxSize(bs, p)) => {
                        let mi = self.with_mi(|m| *m);
                        return R::I32(self.with_x(|x| vartx_max_txsize_ref(&x.e_mbd, &mi, bs, p)));
                    }
                    F::Query(Q::GetTxSize(p)) => {
                        let mi = self.with_mi(|m| *m);
                        return R::I32(self.with_x(|x| get_tx_size_ref(p, &x.e_mbd, &mi) as i32));
                    }
                    F::Query(Q::DefaultTxType(tx, sct)) => {
                        let mi = self.with_mi(|m| *m);
                        return R::I32(
                            self.with_x(|x| default_tx_type_y(&x.e_mbd, &mi, tx, sct) as i32),
                        );
                    }
                    F::SetupXformQuant(tx, tt, opt, qm, qba, tp, qp) => {
                        *qp = build_quant_param(tx, opt, qm, qba);
                        self.last_qm = (qp.qmatrix, qp.iqmatrix);
                        let mi = self.with_mi(|m| *m);
                        let (ll, bd) = self
                            .with_x(|x| (x.e_mbd.lossless[mi.segment_id() as usize], x.e_mbd.bd));
                        let red =
                            self.rd_cpi(fld!(AV1_COMP, common.features.reduced_tx_set_used)) as i32;
                        // Calling `tx_ffi` here would make it recursive, and no recursive function is inlined.
                        let hbd = i32::from(self.is_hbd());
                        (tp.tx_type, tp.tx_size, tp.lossless, tp.bd, tp.is_hbd) =
                            (tt, tx, ll, bd, hbd);
                        tp.tx_set_type =
                            av1_get_ext_tx_set_type(tx, i32::from(mbmi_is_inter(&mi)), red);
                        return R::Unit;
                    }
                    F::NnSoftmax16(scores) => {
                        // SAFETY: `Aligned32<[f32; 16]>` is 16 initialized, 32-byte-aligned `f32` values.
                        unsafe { nn_fast_softmax_16(scores) };
                        return R::Unit;
                    }
                    other => op_opt = Some(other),
                }
            }
            const XD_Q: [unsafe extern "C-unwind" fn(*const MACROBLOCKD) -> i32; 3] = [
                is_cur_buf_hbd,
                av1_get_skip_txfm_context,
                get_tx_size_context,
            ];
            let (cpi, x, xd) = (self.cpi, self.x, self.xd_ptr());
            let cm = cpi.at::<AV1_COMMON>(fld!(AV1_COMP, common));
            let (mut sum, mut xs, mut x2s) = (0i32, 0i32, 0i64);
            let (sump, xsp, x2sp) = (&raw mut sum, &raw mut xs, &raw mut x2s);
            let (mut out_i32, mut out_u64, mut out_probs) = (0i32, 0u64, None);
            let (mut map_buf, mut f_tx, mut f_itx, mut f_n4) =
                (None::<[u8; 1024]>, 0 as TX_SIZE, [0 as TX_SIZE; 16], 0usize);
            let (mut p_sd, mut p_co, mut p_pd) = (
                ::core::ptr::null::<i16>(),
                ::core::ptr::null::<tran_low_t>(),
                ::core::ptr::null::<macroblockd_plane>(),
            );
            let (mut p_atx, mut p_ltx, mut p_rec, mut p_probs) = (
                ::core::ptr::null::<TXFM_CONTEXT>(),
                ::core::ptr::null::<TXFM_CONTEXT>(),
                ::core::ptr::null_mut::<MB_RD_RECORD>(),
                ::core::ptr::null::<[i32; 16]>(),
            );
            let (mut a0, mut a1, mut a2, mut a3, mut a4_i64, mut b_pad) =
                (0i32, 0i32, 0i32, 0i32, 0i64, false);
            let (mut u0, mut u1, mut u2) = (0u8, 0u8, 0u8);
            let (mut p_co_m, mut p_a_u8, mut p_l_u8, mut p_a_i8, mut p_l_i8, mut p_rc) = (
                ::core::ptr::null_mut::<tran_low_t>(),
                ::core::ptr::null_mut::<u8>(),
                ::core::ptr::null_mut::<u8>(),
                ::core::ptr::null_mut::<ENTROPY_CONTEXT>(),
                ::core::ptr::null_mut::<ENTROPY_CONTEXT>(),
                ::core::ptr::null_mut::<i32>(),
            );
            let (mut p_tp, mut p_qp, mut p_tc, mut p_rd) = (
                ::core::ptr::null_mut::<TxfmParam>(),
                ::core::ptr::null_mut::<QUANT_PARAM>(),
                ::core::ptr::null_mut::<TXB_CTX>(),
                ::core::ptr::null_mut::<RD_STATS>(),
            );
            let (mut p_opt_u, mut u_h, mut w_s, mut h_s) = (0u8, 0u32, 0usize, 0usize);
            let mut tx_k: u8 = 0;
            let (mut ex_ho, mut ex_vo, mut ex_hf, mut ex_hs) = (
                ::core::ptr::null_mut::<f32>(),
                ::core::ptr::null_mut::<f32>(),
                ::core::ptr::null::<f32>(),
                ::core::ptr::null_mut::<f32>(),
            );
            let (mut ex_nh, mut ex_args, mut ex_dq, mut ex_out_d, mut ex_out_s) = (
                ::core::ptr::null::<NN_CONFIG>(),
                ::core::ptr::null_mut::<::core::ffi::c_void>(),
                ::core::ptr::null::<tran_low_t>(),
                ::core::ptr::null_mut::<i64>(),
                ::core::ptr::null_mut::<i64>(),
            );
            let (mut ex_src, mut ex_dst, mut ex_p16, mut ex_recon) = (
                ::core::ptr::null::<u8>(),
                ::core::ptr::null_mut::<u8>(),
                ::core::ptr::null_mut::<u16>(),
                ::core::ptr::null_mut::<u8>(),
            );
            let (mut ex_a4, mut ex_a5, mut ex_a6, mut ex_ss, mut ex_ds) =
                (0i32, 0i32, 0i32, 0i32, 0isize);
            let (mut ex_u32_p, mut ex_u8_p, mut ex_hbd, mut ex_len) = (
                ::core::ptr::null_mut::<u32>(),
                ::core::ptr::null_mut::<u8>(),
                false,
                0isize,
            );
            let tag: u8 = if let Some(op) = op_opt.as_mut() {
                match op {
                    F::FwdTxfmAt(r, c, bw, co, p) => {
                        let off = isize::try_from(i64::from(*r) * i64::from(*bw) + i64::from(*c))
                            .expect("src_diff offset overflow");
                        let ts = p.tx_size as usize;
                        assert!(
                            ts < TX_SIZES_ALL as usize
                                && (tx_size_wide[ts] * tx_size_high[ts]) as usize <= co.len()
                                && Self::holds_type(p.tx_size, p.tx_type)
                                && self.holds_diff(0, off, *bw, tx_size_wide[ts], tx_size_high[ts]),
                            "forward transform block"
                        );
                        p_sd = self.with_x(|x| x.plane[0].src_diff).wrapping_offset(off);
                        (a0, p_co_m, p_tp, tx_k) = (*bw, co.as_mut_ptr(), *p as *mut _, 0);
                        0
                    }
                    F::GetEntropyContexts(b, pl, a, l) => {
                        assert!(self.holds_block(*pl, *b));
                        p_pd = xd.at(fld!(MACROBLOCKD, plane)).elem(*pl as usize);
                        (u0, p_a_i8, p_l_i8, tx_k) = (*b, a.as_mut_ptr(), l.as_mut_ptr(), 1);
                        0
                    }
                    F::SetTxbContext(p, b, t, a, l) => {
                        assert!(
                            self.holds_txb(*p, *b, *t)
                                && a.len() as i64 >= i64::from(tx_size_wide_unit[*t as usize])
                                && l.len() as i64 >= i64::from(tx_size_high_unit[*t as usize]),
                            "transform block context"
                        );
                        (a0, a1, u0, p_a_i8, p_l_i8, tx_k) =
                            (*p, *b, *t, a.as_mut_ptr(), l.as_mut_ptr(), 2);
                        0
                    }
                    F::CopyTxfmCtxs(ta, tl, w, h) => {
                        assert!(
                            *w <= 32
                                && *h <= 32
                                && *w <= ta.len()
                                && *h <= tl.len()
                                && *w <= self.mi_w
                                && *h <= self.mi_h
                        );
                        (p_atx, p_ltx) = self
                            .with_x(|x| (x.e_mbd.above_txfm_context, x.e_mbd.left_txfm_context));
                        (p_a_u8, p_l_u8, w_s, h_s, tx_k) =
                            (ta.as_mut_ptr(), tl.as_mut_ptr(), *w, *h, 3);
                        0
                    }
                    F::XformQuant(p, b, r, c, s, t, q) => {
                        assert!(
                            self.holds_txb(*p, *b, t.tx_size)
                                && self.holds_tx_at(*p, *r, *c, t.tx_size, *s)
                                && Self::holds_type(t.tx_size, t.tx_type)
                                && self.holds_qmatrix(q, t.tx_size),
                            "transform and quantize arguments"
                        );
                        (a0, a1, a2, a3, u0, p_tp, p_qp, tx_k) =
                            (*p, *b, *r, *c, *s, *t as *mut _, *q as *mut _, 4);
                        0
                    }
                    F::Xform(p, b, r, c, s, t, m) => {
                        assert!(
                            self.holds_txb(*p, *b, t.tx_size)
                                && self.holds_tx_at(*p, *r, *c, t.tx_size, *s)
                                && Self::holds_type(t.tx_size, t.tx_type),
                            "transform arguments"
                        );
                        (a0, a1, a2, a3, u0, p_tp) = (*p, *b, *r, *c, *s, *t as *mut _);
                        if let Some(mv) = *m {
                            (a4_i64, tx_k) = (mv, 5);
                        } else {
                            tx_k = 6;
                        }
                        0
                    }
                    F::Quant(p, b, t, q) => {
                        assert!(
                            self.holds_txb(*p, *b, t.tx_size)
                                && Self::holds_type(t.tx_size, t.tx_type)
                                && self.holds_qmatrix(q, t.tx_size),
                            "quantize arguments"
                        );
                        (a0, a1, p_tp, p_qp, tx_k) = (*p, *b, *t as *mut _, *q as *mut _, 7);
                        0
                    }
                    F::OptimizeB(p, b, t, y, k, r, l) => {
                        assert!(
                            self.holds_txb(*p, *b, *t)
                                && self.holds_eob(*p, *b, *t)
                                && Self::holds_type(*t, *y)
                                && (0..TXB_SKIP_CONTEXTS as i32).contains(&k.txb_skip_ctx)
                                && (0..DC_SIGN_CONTEXTS as i32).contains(&k.dc_sign_ctx)
                                && !self.cpi.is_null(),
                            "coefficient cost arguments"
                        );
                        (a0, a1, u0, u1, p_tc, p_rc) =
                            (*p, *b, *t, *y, *k as *const _ as *mut _, *r as *mut _);
                        if let Some(lv) = *l {
                            (a3, tx_k) = (lv, 8);
                        } else {
                            tx_k = 9;
                        }
                        0
                    }
                    F::CostCoeffsTxb(p, b, t, y, k, r, lap) => {
                        assert!(
                            self.holds_txb(*p, *b, *t)
                                && self.holds_eob(*p, *b, *t)
                                && Self::holds_type(*t, *y)
                                && (0..TXB_SKIP_CONTEXTS as i32).contains(&k.txb_skip_ctx)
                                && (0..DC_SIGN_CONTEXTS as i32).contains(&k.dc_sign_ctx),
                            "coefficient cost arguments"
                        );
                        (a0, a1, u0, u1, p_tc, a2, tx_k) = (
                            *p,
                            *b,
                            *t,
                            *y,
                            *k as *const _ as *mut _,
                            *r,
                            if *lap { 10 } else { 11 },
                        );
                        3
                    }
                    F::SubtractTxb(p, s, c, r, t, y, d) => {
                        assert!(
                            self.holds_tx_at(*p, *r, *c, *t, *s) && Self::holds_type(*t, *y),
                            "subtract: transform block outside the plane"
                        );
                        (a0, u0, a1, a2, u1, u2, b_pad, tx_k) = (*p, *s, *c, *r, *t, *y, *d, 12);
                        0
                    }
                    F::SubtractPlane(s, p, d) => {
                        assert!(self.holds_block(*p, *s));
                        (u0, a0, b_pad, tx_k) = (*s, *p, *d, 13);
                        0
                    }
                    F::PredictIntra(p, c, r, t) => {
                        let (w, h) = self.plane_units(*p);
                        let intra = self.with_mi(|m| {
                            if *p == 0 {
                                u32::from(m.mode) < INTRA_MODES
                            } else {
                                u32::from(m.uv_mode) < UV_INTRA_MODES
                            }
                        });
                        assert!(
                            self.has_plane(*p)
                                && intra
                                && (*t as usize) < TX_SIZES_ALL as usize
                                && Self::holds_units(
                                    *r,
                                    *c,
                                    tx_size_wide_unit[*t as usize],
                                    tx_size_high_unit[*t as usize],
                                    w,
                                    h,
                                )
                                && !self.cpi.is_null(),
                            "intra prediction: transform block outside the plane"
                        );
                        (a0, a1, a2, u0, tx_k) = (*p, *c, *r, *t, 14);
                        0
                    }
                    F::CflStoreTx(r, c, t, s) => {
                        assert!(
                            self.holds_tx_at(0, *r, *c, *t, *s)
                                && tx_size_wide[*t as usize].max(tx_size_high[*t as usize]) <= 32,
                            "CfL: transform block"
                        );
                        (a0, a1, u0, u1, tx_k) = (*r, *c, *t, *s, 15);
                        0
                    }
                    F::SumSse2dAt(pl, off, s, c, r) => {
                        assert!(self.holds_diff(*pl, *off, *s, *c, *r), "residual area");
                        p_sd = self
                            .with_x(|x| x.plane[*pl as usize].src_diff)
                            .wrapping_offset(*off);
                        (a0, a1, a2, tx_k) = (*s, *c, *r, 16);
                        1
                    }
                    F::BlkSseSumCell(off, s, w, h) => {
                        assert!(self.holds_diff(0, *off, *s, *w, *h), "residual area");
                        p_sd = self.with_x(|x| x.plane[0].src_diff).wrapping_offset(*off);
                        (a0, a1, a2, tx_k) = (*s, *w, *h, 17);
                        2
                    }
                    F::SatdBlock(pl, blk, t, d) => {
                        assert!(self.holds_txb(*pl, *blk, *t), "transform block index");
                        p_co = self
                            .with_x(|x| x.plane[*pl as usize].coeff)
                            .wrapping_offset((*blk as isize) << 4);
                        (a0, tx_k) = (av1_get_max_eob(*t), if *d { 19 } else { 27 });
                        3
                    }
                    F::MbRdFetch(n4, idx, rds) => {
                        assert!(
                            *n4 >= 0
                                && (*n4 as usize) <= 1024
                                && (*n4 as usize) <= self.tx_type_map_cap
                                && (0..RD_RECORD_BUFFER_LEN).contains(idx)
                        );
                        p_rec = self.with_x(|x| x.txfm_search_info.mb_rd_record);
                        assert!(!p_rec.is_null());
                        f_n4 = *n4 as usize;
                        map_buf = Some([0; 1024]);
                        (a0, p_rd, tx_k) = (*idx, *rds as *mut _, 20);
                        5
                    }
                    F::MbRdSave(n4, h, rds) => {
                        assert!(
                            *n4 >= 0
                                && (*n4 as usize) <= 1024
                                && (*n4 as usize) <= self.tx_type_map_cap
                        );
                        p_rec = self.with_x(|x| x.txfm_search_info.mb_rd_record);
                        assert!(!p_rec.is_null());
                        f_n4 = *n4 as usize;
                        (f_tx, f_itx) = self.with_mi(|m| (m.tx_size, m.inter_tx_size));
                        let buf = map_buf.insert([0; 1024]);
                        self.with_tx_type_map(f_n4, |src, _| buf[..f_n4].copy_from_slice(src));
                        (u_h, p_rd, tx_k) = (*h, *rds as *const _ as *mut _, 21);
                        0
                    }
                    F::TxTypeProbs(ut, tx) => {
                        assert!(
                            (*ut as usize) < FRAME_UPDATE_TYPES as usize
                                && (*tx as usize) < TX_SIZES_ALL as usize
                        );
                        let ppi = self.rd_cpi(fld!(AV1_COMP, ppi));
                        assert!(!ppi.is_null());
                        p_probs = ppi
                            .at(fld!(AV1_PRIMARY, frame_probs.tx_type_probs))
                            .elem(*ut as usize)
                            .elem(*tx as usize);
                        tx_k = 22;
                        4
                    }
                    F::Query(q) => {
                        match q {
                            Q::IsHbd => (a0, tx_k) = (0, 23),
                            Q::SkipTxfmCtx => (a0, tx_k) = (1, 23),
                            Q::TxSizeCost(b, t) => {
                                (u0, u1, a0, tx_k) = (*b, *t, 2, 23);
                            }
                            Q::GetTxType(p, r, c, t, d) => {
                                let uv = get_plane_type(*p) as usize;
                                let ((sx, sy), st) = self.with_x(|x| {
                                    let pd = &x.e_mbd.plane[uv];
                                    (
                                        (pd.subsampling_x, pd.subsampling_y),
                                        x.e_mbd.tx_type_map_stride,
                                    )
                                });
                                let cell = (i64::from(*r) << (sy & 1)) * i64::from(st)
                                    + (i64::from(*c) << (sx & 1));
                                assert!(
                                    *r >= 0
                                        && *c >= 0
                                        && cell < self.tx_type_map_cap as i64
                                        && (*t as usize) < TX_SIZES_ALL as usize,
                                    "transform type map position"
                                );
                                (p_opt_u, a0, a1, u0, a2, tx_k) =
                                    (get_plane_type(*p) as u8, *r, *c, *t, *d, 25);
                            }
                            Q::TxfmPartCtxXd(b, t) => {
                                (p_atx, p_ltx) = self.with_x(|x| {
                                    (x.e_mbd.above_txfm_context, x.e_mbd.left_txfm_context)
                                });
                                assert!(
                                    self.holds_block(0, *b)
                                        && (*t as usize) < TX_SIZES_ALL as usize
                                );
                                (u0, u1, tx_k) = (*b, *t, 26);
                            }
                            _ => unreachable!(),
                        }
                        3
                    }
                    _ => unreachable!(),
                }
            } else {
                match ext_opt.unwrap() {
                    ExtraTx::Prune2d(dp, st, bw, bh, ho, vo) => {
                        let need = (i64::from(bh) - 1) * i64::from(st) + i64::from(bw);
                        assert!(st >= bw && bw > 0 && bh > 0 && need <= dp.len() as i64);
                        (p_sd, a0, a1, a2, ex_ho, ex_vo, tx_k) =
                            (dp.as_ptr(), st, bw, bh, ho, vo, 28);
                    }
                    ExtraTx::NnSplit(feats, nn, sc) => {
                        assert!(
                            i64::from(nn.num_inputs) <= feats.len() as i64
                                && i64::from(nn.num_outputs) <= sc.len() as i64,
                            "NN layer sizes"
                        );
                        (ex_hf, ex_nh, ex_hs, tx_k) = (feats.as_ptr(), nn, sc.as_mut_ptr(), 29);
                    }
                    ExtraTx::ForeachRd(p, pbs, args) => {
                        assert!(self.holds_block(p, pbs));
                        (args.cpi, args.x) = (self.cpi, self.x);
                        (a0, u0, ex_args, tx_k) =
                            (p, pbs, (args as *mut rdcost_block_args).cast(), 30);
                    }
                    ExtraTx::DistRaw(p, blk, tx, hbd, out_d, out_s) => {
                        assert!(self.holds_txb(p, blk, tx), "transform block index");
                        let off = (blk as isize) << 4;
                        let (co, dq, bd) = self.with_x(|x| {
                            let pl = &x.plane[p as usize];
                            assert!(!pl.coeff.is_null() && !pl.dqcoeff.is_null());
                            (
                                pl.coeff.wrapping_offset(off),
                                pl.dqcoeff.wrapping_offset(off),
                                x.e_mbd.bd,
                            )
                        });
                        (p_co, ex_dq, ex_len, a0, ex_hbd, ex_out_d, ex_out_s, tx_k) = (
                            co,
                            dq,
                            av1_get_max_eob(tx) as isize,
                            bd,
                            hbd,
                            out_d as *mut _,
                            out_s as *mut _,
                            if hbd { 31 } else { 32 },
                        );
                    }
                    ExtraTx::PxRecon(
                        p,
                        blk,
                        r,
                        c,
                        tx,
                        tt,
                        tbs,
                        bsw,
                        bsh,
                        vr,
                        vc,
                        eob,
                        red,
                        hbd,
                        r16,
                        out,
                    ) => {
                        let (ts, tb) = (tx as usize, tbs as usize);
                        let (w, h) = self.plane_units(p);
                        assert!(
                            self.holds_txb(p, blk, tx)
                                && self.holds_block(p, tbs)
                                && Self::holds_units(
                                    r,
                                    c,
                                    tx_size_wide_unit[ts],
                                    tx_size_high_unit[ts],
                                    w,
                                    h,
                                )
                                && (bsw, bsh) == (tx_size_wide[ts], tx_size_high[ts])
                                && i32::from(block_size_wide[tb]) == bsw
                                && i32::from(block_size_high[tb]) == bsh
                                && (0..=bsh).contains(&vr)
                                && (0..=bsw).contains(&vc)
                                && (0..=av1_get_max_eob(tx)).contains(&eob)
                                && Self::holds_type(tx, tt)
                                && hbd == self.is_hbd()
                                && !self.cpi.is_null(),
                            "pixel-domain reconstruction arguments"
                        );
                        let boff = (blk as isize) << 4;
                        let p16 = r16.0.as_mut_ptr().cast::<u16>();
                        let p8 = p16.cast::<u8>();
                        let recon = if hbd {
                            ((p16 as usize) >> 1) as *mut u8
                        } else {
                            p8
                        };
                        let (src, ss, dst, ds, dq) = self.with_x(|x| {
                            let (pl, pd) = (&x.plane[p as usize], &x.e_mbd.plane[p as usize]);
                            let (ss, ds) = (pl.src.stride, pd.dst.stride);
                            let src = pl.src.buf.wrapping_offset(
                                ((r as isize) * (ss as isize) + c as isize) << MI_SIZE_LOG2,
                            );
                            let dst = pd.dst.buf.wrapping_offset(
                                ((r as isize) * (ds as isize) + c as isize) << MI_SIZE_LOG2,
                            );
                            (src, ss, dst, ds, pl.dqcoeff.wrapping_offset(boff))
                        });
                        (
                            ex_src, ex_ss, ex_dst, ex_ds, ex_dq, ex_p16, ex_recon, ex_hbd,
                        ) = (src, ss, dst, ds as isize, dq, p16, recon, hbd);
                        (
                            a0, u0, u1, u2, a1, a2, a3, ex_a4, ex_a5, ex_a6, ex_u32_p, tx_k,
                        ) = (
                            p,
                            tx,
                            tt,
                            tbs,
                            bsw,
                            bsh,
                            vr,
                            vc,
                            eob,
                            red,
                            out as *mut _,
                            33,
                        );
                    }
                    ExtraTx::InvTxfm(p, blk, r, c, tx, tt, eob, red) => {
                        let (ts, (w, h)) = (tx as usize, self.plane_units(p));
                        assert!(
                            self.holds_txb(p, blk, tx)
                                && Self::holds_units(
                                    r,
                                    c,
                                    tx_size_wide_unit[ts],
                                    tx_size_high_unit[ts],
                                    w,
                                    h,
                                )
                                && (0..=av1_get_max_eob(tx)).contains(&eob)
                                && Self::holds_type(tx, tt),
                            "inverse transform arguments"
                        );
                        let (dst, ds, dq) = self.with_x(|x| {
                            let pd = &x.e_mbd.plane[p as usize];
                            let ds = pd.dst.stride;
                            let dst = pd.dst.buf.wrapping_offset(
                                ((r as isize) * (ds as isize) + c as isize) << MI_SIZE_LOG2,
                            );
                            let dq = x.plane[p as usize]
                                .dqcoeff
                                .wrapping_offset((blk as isize) << 4);
                            (dst, ds, dq)
                        });
                        (a0, u0, u1, ex_dst, ex_ss, ex_dq, ex_a5, ex_a6, tx_k) =
                            (p, tx, tt, dst, ds, dq, eob, red, 34);
                    }
                    ExtraTx::ModelPrune(bs, r, d, s) => {
                        assert!(self.holds_block(0, bs) && !self.cpi.is_null());
                        (u0, p_rc, ex_out_d, ex_u8_p, tx_k) =
                            (bs, r as *mut _, d as *mut _, s as *mut _, 35);
                    }
                    ExtraTx::MbLookup(bs, ref_rd, out_h, out_i) => {
                        assert!(self.holds_block(0, bs));
                        w_s = 2
                            * (block_size_high[bs as usize] as usize)
                            * (block_size_wide[bs as usize] as usize);
                        let (rec, sd) = self.with_x(|x| {
                            (
                                x.txfm_search_info.mb_rd_record,
                                x.plane[0].src_diff.cast::<u8>(),
                            )
                        });
                        assert!(!rec.is_null() && !sd.is_null());
                        (p_rec, ex_src, u0, a4_i64, ex_u32_p, p_rc, tx_k) =
                            (rec, sd, bs, ref_rd, out_h as *mut _, out_i as *mut _, 36);
                    }
                }
                0
            };
            let mbp = map_buf
                .as_mut()
                .map_or(::core::ptr::null_mut(), |b| b.as_mut_ptr());
            let (f_ft, f_ge, f_st, f_xq, f_xd, f_xf, f_qn, f_ob, f_o0) = (
                av1_fwd_txfm,
                av1_get_entropy_contexts,
                av1_set_txb_context,
                av1_xform_quant,
                av1_xform_dc_only,
                av1_xform,
                av1_quant,
                optimize_b_below,
                av1_optimize_b,
            );
            let (f_cl, f_cc, f_sb, f_sp, f_pi, f_cf, f_gt, f_tp, f_sat) = (
                av1_cost_coeffs_txb_laplacian,
                av1_cost_coeffs_txb,
                av1_subtract_txb,
                av1_subtract_plane,
                av1_predict_intra_block_facade,
                cfl_store_tx,
                av1_get_tx_type,
                txfm_partition_context,
                aom_satd_c,
            );
            let f_fe = av1_foreach_transformed_block_in_plane;
            let (f_hc, f_lc, f_it, f_pd, f_mp, f_crc) = (
                aom_highbd_convolve_copy_c,
                aom_convolve_copy_c,
                av1_inverse_transform_block,
                pixel_dist_visible_only,
                model_rd_sb_fn[MODELRD_TYPE_TX_SEARCH_PRUNE as usize].expect("non-null"),
                av1_get_crc32c_value_c,
            );
            let (mb_info, mb_num, mb_ist, mb_crc) = if !p_rec.is_null() {
                (
                    p_rec.at(fld!(MB_RD_RECORD, mb_rd_info)).elem(0),
                    p_rec.at::<i32>(fld!(MB_RD_RECORD, num)),
                    p_rec.at::<i32>(fld!(MB_RD_RECORD, index_start)),
                    p_rec
                        .at(fld!(MB_RD_RECORD, crc_calculator))
                        .cast::<::core::ffi::c_void>(),
                )
            } else {
                (
                    ::core::ptr::null_mut(),
                    ::core::ptr::null_mut(),
                    ::core::ptr::null_mut(),
                    ::core::ptr::null_mut(),
                )
            };
            let (f_alloc, f_find) = (core::alloc_mb_rd_record_slot, core::find_mb_rd_info);
            let mb_f = mb_info.wrapping_add(a0.max(0) as usize);
            use ::core::ptr::copy_nonoverlapping as cpy;
            let q_fn = XD_Q[a0.clamp(0, 2) as usize];
            let (mf, mi, mn, ms) = (mb_f, mb_info, mb_num, mb_ist);
            let d16 = if ex_hbd {
                ((ex_dst as usize) << 1) as *mut u16
            } else {
                ::core::ptr::null_mut()
            };
            let (z64, z32, p8, mt) = (
                ::core::ptr::null_mut::<i64>(),
                ::core::ptr::null_mut::<i32>(),
                ex_p16.cast::<u8>(),
                MAX_TX_SIZE as isize,
            );
            let (ex_s, ex_r, mxs) = (ex_src, ex_recon, MAX_TX_SIZE);
            let (e4, e5, e6, es, ed, ep, eu, edp, e8, el) = (
                ex_a4, ex_a5, ex_a6, ex_ss, ex_ds, ex_p16, ex_u32_p, ex_out_d, ex_u8_p, ex_len,
            );
            // SAFETY: `cpi` (checked non-null where used), `x`, and the buffers they own are valid per
            // `new`. The arm that set `tx_k` checked every plane, position, size, and slice length
            // against the block recorded there; all other pointers are live, distinct borrows.
            unsafe {
                match tx_k {
                    0 => f_ft(p_sd, p_co_m, a0, p_tp),
                    1 => f_ge(u0, p_pd, p_a_i8, p_l_i8),
                    2 => f_st(x, a0, a1, u0, p_a_i8, p_l_i8),
                    3 => _ = (cpy(p_atx, p_a_u8, w_s), cpy(p_ltx, p_l_u8, h_s)),
                    4 => f_xq(x, a0, a1, a2, a3, u0, p_tp, p_qp),
                    5 => f_xd(x, a0, a1, p_tp, a4_i64),
                    6 => f_xf(x, a0, a1, a2, a3, u0, p_tp),
                    7 => f_qn(x, a0, a1, p_tp, p_qp),
                    8 => _ = f_ob(cpi, x, a0, a1, u0, u1, p_tc, p_rc, a3),
                    9 => _ = f_o0(cpi, x, a0, a1, u0, u1, p_tc, p_rc),
                    10 => out_i32 = f_cl(x, a0, a1, u0, u1, p_tc, a2, 0),
                    11 => out_i32 = f_cc(x, a0, a1, u0, u1, p_tc, a2),
                    12 => f_sb(x, a0, u0, a1, a2, u1, u2, b_pad),
                    13 => f_sp(x, u0, a0, b_pad),
                    14 => f_pi(cm, xd, a0, a1, a2, u0),
                    15 => f_cf(xd, a0, a1, u0, u1),
                    16 => out_u64 = aom_sum_sse_2d_i16.expect("non-null")(p_sd, a0, a1, a2, sump),
                    17 => aom_get_blk_sse_sum.expect("non-null")(p_sd, a0, a1, a2, xsp, x2sp),
                    19 => out_i32 = (*p_co).wrapping_abs(),
                    20 => {
                        // Only slots in use have been written.
                        let (n, s, len) = (*mn, *ms, RD_RECORD_BUFFER_LEN);
                        assert!((a0 - s).rem_euclid(len) < n, "unused transform record");
                        (f_tx, f_itx, *p_rd) = ((*mf).tx_size, (*mf).inter_tx_size, (*mf).rd_stats);
                        cpy((*mf).tx_type_map.as_ptr(), mbp, f_n4);
                    }
                    21 => {
                        let (i, nn, ns) = f_alloc(*mn, *ms);
                        let p = mi.add(i);
                        (*mn, *ms, (*p).hash_value) = (nn, ns, u_h);
                        ((*p).tx_size, (*p).inter_tx_size, (*p).rd_stats) = (f_tx, f_itx, *p_rd);
                        cpy(mbp, (*p).tx_type_map.as_mut_ptr(), f_n4);
                    }
                    22 => out_probs = Some(*p_probs),
                    23 => out_i32 = q_fn(xd),
                    25 => out_i32 = f_gt(xd, p_opt_u as PLANE_TYPE, a0, a1, u0, a2) as i32,
                    26 => out_i32 = f_tp(p_atx, p_ltx, u0, u1),
                    27 => out_i32 = f_sat(p_co, a0),
                    28 => av1_get_horver_correlation_full.expect("non-null")(
                        p_sd, a0, a1, a2, ex_ho, ex_vo,
                    ),
                    29 => av1_nn_predict.expect("non-null")(ex_hf, ex_nh, 1, ex_hs),
                    30 => f_fe(xd, u0, a0, Some(block_rd_txfm), ex_args),
                    31 => {
                        *edp =
                            av1_highbd_block_error.expect("non-null")(p_co, ex_dq, el, ex_out_s, a0)
                    }
                    32 => *edp = av1_block_error.expect("non-null")(p_co, ex_dq, el, ex_out_s),
                    33 => {
                        _ = ex_hbd.then(|| f_hc(d16, ed, ep, mt, a1, a2));
                        _ = (!ex_hbd).then(|| f_lc(ex_dst, ed, p8, mt, a1, a2));
                        f_it(xd, ex_dq, a0, u1, u0, ex_r, mxs, e5, e6);
                        *eu = f_pd(cpi, x, ex_s, es, ex_r, mxs, u2, a2, a1, a3, e4);
                    }
                    34 => f_it(xd, ex_dq, a0, u1, u0, ex_dst, es, e5, e6),
                    35 => f_mp(cpi, u0, x, xd, 0, 0, p_rc, edp, e8, z64, z32, z64, z64),
                    _ => {
                        let h = (f_crc(mb_crc, ex_s, w_s) << 5).wrapping_add(u0 as u32);
                        let i = f_find(*mn, *ms, a4_i64, h, |s| (*mi.add(s)).hash_value);
                        (*eu, *p_rc) = (h, i);
                    }
                }
            }
            if matches!(op_opt, Some(F::Query(Q::TxSizeCost(..)))) {
                let mb = self.with_mi(|m| m.bsize);
                out_i32 = self.with_x(|x| core::tx_size_cost_core(x, mb, u0, u1, out_i32));
            }
            if tag == 5 {
                self.with_mi(|m| (m.tx_size, m.inter_tx_size) = (f_tx, f_itx));
                let buf = map_buf.as_ref().expect("transform type copy");
                self.with_tx_type_map(f_n4, |dst, _| dst.copy_from_slice(&buf[..f_n4]));
            }
            match tag {
                1 => R::SseSum(out_u64, sum),
                2 => R::BlkSse(xs, x2s),
                3 => R::I32(out_i32),
                4 => R::Probs(out_probs.unwrap()),
                _ => R::Unit,
            }
        }
    }
}

use raw_tx::RawTxSearchOps;

// SAFETY: Visitor callback for `av1_foreach_transformed_block_in_plane`; caller
// guarantees `arg` points to a valid `rdcost_block_args` whose `cpi` and `x`
// are valid for the visited block `(plane, block, blk_row, blk_col, tx_size)`.
#[inline]
unsafe extern "C-unwind" fn block_rd_txfm(
    p: i32,
    b: i32,
    r: i32,
    c: i32,
    pbs: BLOCK_SIZE,
    tx: TX_SIZE,
    arg: *mut ::core::ffi::c_void,
) {
    let a = &mut *arg.cast::<rdcost_block_args>();
    RawTxSearchOps::new(a.cpi, a.x, pbs).run_block_rd(a, p, b, r, c, pbs, tx);
}

// SAFETY: Caller guarantees `cpi` is a valid `AV1_COMP`, `x` is a valid
// thread-local `MACROBLOCK`, `rd_stats` is valid for writes, and `tx_size` is
// valid for `bs`.
pub unsafe extern "C-unwind" fn av1_estimate_txfm_yrd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rd_stats: *mut RD_STATS,
    ref_best_rd: i64,
    bs: BLOCK_SIZE,
    tx_size: TX_SIZE,
) -> i64 {
    let (rd, local) = RawTxSearchOps::new(cpi, x, bs).run_estimate_yrd(ref_best_rd, bs, tx_size);
    rd_stats.write(local);
    rd
}

// SAFETY: Caller guarantees `cpi` is a valid `AV1_COMP`, `x` is a valid
// thread-local `MACROBLOCK` representing an inter block of size `bsize`, and
// `rd_stats` is valid for writes.
pub unsafe extern "C-unwind" fn av1_pick_recursive_tx_size_type_yrd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rd_stats: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ref_best_rd: i64,
) {
    rd_stats.write(RawTxSearchOps::new(cpi, x, bsize).run_recursive_yrd(bsize, ref_best_rd));
}

// SAFETY: Caller guarantees `cpi` is a valid `AV1_COMP`, `x` is a valid
// thread-local `MACROBLOCK` with `e_mbd.mi[0]->bsize == bs`, and `rd_stats` is
// valid for writes.
pub unsafe extern "C-unwind" fn av1_pick_uniform_tx_size_type_yrd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rd_stats: *mut RD_STATS,
    bs: BLOCK_SIZE,
    ref_best_rd: i64,
) {
    rd_stats.write(RawTxSearchOps::new(cpi, x, bs).run_uniform_yrd(bs, ref_best_rd));
}

// SAFETY: Caller guarantees `cpi` is a valid `AV1_COMP`, `x` is a valid
// thread-local `MACROBLOCK` with valid chroma planes `1..MAX_MB_PLANE`, and
// `rd_stats` is valid for writes.
pub unsafe extern "C-unwind" fn av1_txfm_uvrd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rd_stats: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ref_best_rd: i64,
) -> i32 {
    let (ok, local) = RawTxSearchOps::new(cpi, x, bsize).run_uvrd(bsize, ref_best_rd);
    rd_stats.write(local);
    ok
}

// SAFETY: Caller guarantees `x` is a valid thread-local `MACROBLOCK`, `cpi` is
// a valid `AV1_COMP`, `rd_stats` is valid for writes, and when `plane == 0`,
// `x->e_mbd.mi[0]->tx_size == tx_size`.
pub unsafe extern "C-unwind" fn av1_txfm_rd_in_plane(
    x: *mut MACROBLOCK,
    cpi: *const AV1_COMP,
    rd: *mut RD_STATS,
    br: i64,
    cr: i64,
    p: i32,
    pbs: BLOCK_SIZE,
    tx: TX_SIZE,
    fm: FAST_TX_SEARCH_MODE,
) {
    rd.write(RawTxSearchOps::new(cpi, x, pbs).run_rd_in_plane(br, cr, p, pbs, tx, fm));
}

// SAFETY: Caller guarantees `cpi` is a valid `AV1_COMP`, `x` is a valid
// thread-local `MACROBLOCK` for a block of size `bsize`, and `rd_stats`,
// `rd_stats_y`, and `rd_stats_uv` are valid non-aliasing writable pointers.
pub unsafe extern "C-unwind" fn av1_txfm_search(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bs: BLOCK_SIZE,
    rd: *mut RD_STATS,
    ry: *mut RD_STATS,
    ruv: *mut RD_STATS,
    mr: i32,
    br: i64,
) -> i32 {
    let (d, u) = (rd.cast::<MuRd>().as_mut(), ruv.cast::<MuRd>().as_mut());
    RawTxSearchOps::new(cpi, x, bs).run_txfm_search_out(bs, mr, br, &mut *ry.cast(), d, u)
}

#[cfg(test)]
mod tests {
    use super::core as tx_core;
    use super::*;

    #[test]
    fn lowest_rate_above_is_the_first_rate_over_the_cost() {
        let rd_cost = |rate: i32, rdmult: i32| (i64::from(rate) * i64::from(rdmult) + 256) >> 9;
        for rdmult in [1, 7, 255, 256, 257, 512, 513, 4_801, 90_000, 3_000_001] {
            for rd in [
                0,
                1,
                2,
                255,
                256,
                511,
                512,
                513,
                77_777,
                1 << 24,
                (1 << 31) + 5,
            ] {
                let rate = tx_core::lowest_rate_above(rdmult, rd);
                if rate < i32::MAX {
                    assert!(rd_cost(rate, rdmult) > rd, "rdmult={rdmult} rd={rd}");
                }
                assert!(rd_cost(rate - 1, rdmult) <= rd, "rdmult={rdmult} rd={rd}");
            }
        }
        assert_eq!(tx_core::lowest_rate_above(0, 5), i32::MAX);
        assert_eq!(tx_core::lowest_rate_above(100, i64::MAX), i32::MAX);
    }

    #[test]
    fn sort_fi32_networks_sort_descending_and_preserve_payloads() {
        let mut k8 = [0.2f32, 0.9, -1.0, 0.5, 0.5, 0.1, 0.8, 0.0];
        let mut v8 = [10, 11, 12, 13, 14, 15, 16, 17];
        tx_core::sort_fi32_8(&mut k8, &mut v8);
        for w in k8.windows(2) {
            assert!(w[0] >= w[1], "not sorted descending: {k8:?}");
        }
        assert_eq!(v8[0], 11);
        assert_eq!(v8[7], 12);
        // Verify permutation integrity.
        let mut sorted_v8 = v8;
        sorted_v8.sort();
        assert_eq!(sorted_v8, [10, 11, 12, 13, 14, 15, 16, 17]);

        let mut k16 = [
            0.05f32, 0.95, 0.15, 0.85, 0.25, 0.75, 0.35, 0.65, 0.45, 0.55, -0.5, 1.5, 0.55, 0.0,
            -1.0, 0.25,
        ];
        let mut v16: [i32; 16] = ::core::array::from_fn(|i| i as i32);
        tx_core::sort_fi32_16(&mut k16, &mut v16);
        for w in k16.windows(2) {
            assert!(w[0] >= w[1], "not sorted descending: {k16:?}");
        }
        assert_eq!(v16[0], 11);
        assert_eq!(v16[15], 14);
        let mut sorted_v16 = v16;
        sorted_v16.sort();
        assert_eq!(
            sorted_v16,
            ::core::array::from_fn::<i32, 16, _>(|i| i as i32)
        );
    }

    #[test]
    fn sort_rd_orders_ascending_with_matching_txk() {
        let mut rds = [500i64, 100, 300, 100, 200];
        let mut txk = [0, 1, 2, 3, 4];
        tx_core::sort_rd(&mut rds, &mut txk);
        assert_eq!(rds, [100, 100, 200, 300, 500]);
        assert_eq!(txk, [1, 3, 4, 2, 0]);
    }

    #[test]
    fn merge_rd_stats_and_weighted_handle_valid_and_invalid_inputs() {
        let mut dst = tx_core::init_rd_stats();
        let src = RD_STATS {
            rate: 100,
            zero_rate: 12,
            dist: 320,
            rdcost: 0,
            sse: 640,
            skip_txfm: 0,
        };
        tx_core::merge_rd_stats(&mut dst, &src);
        assert_eq!(dst.rate, 100);
        assert_eq!(dst.zero_rate, 12);
        assert_eq!(dst.dist, 320);
        assert_eq!(dst.sse, 640);
        assert_eq!(dst.skip_txfm, 0);

        let uv = RD_STATS {
            rate: 40,
            zero_rate: 8,
            dist: 160,
            rdcost: 0,
            sse: 320,
            skip_txfm: 1,
        };
        tx_core::merge_rd_stats_weighted(&mut dst, &uv);
        assert_eq!(dst.rate, 140);
        assert_eq!(dst.zero_rate, 12);
        assert_eq!(dst.dist, 320 + 150);
        assert_eq!(dst.sse, 640 + 300);
        assert_eq!(dst.skip_txfm, 0);

        tx_core::merge_rd_stats_weighted(&mut dst, &tx_core::invalid_rd_stats());
        assert_eq!(dst.rate, i32::MAX);
        assert_eq!(dst.dist, i64::MAX);
    }

    #[test]
    fn energy_distribution_finer_handles_zero_and_strided_blocks() {
        // Zero block produces uniform 1/esq_w and 1/esq_h distributions.
        let zeros = [0i16; 16 * 16];
        let mut h = [0.0f32; 16];
        let mut v = [0.0f32; 16];
        tx_core::get_energy_distribution_finer(&zeros, 16, 16, 16, &mut h, &mut v);
        for i in 0..7 {
            assert_eq!(h[i], 0.125f32);
            assert_eq!(v[i], 0.125f32);
        }

        // Exact strided 4x4 subblock at the bottom-right corner of an 8x8 plane:
        // slice length is (bh - 1) * stride + bw = 3 * 8 + 4 = 28 (NOT bh * stride = 32).
        let mut diff = [0i16; 28];
        // Put energy only at (row=0, col=0) and (row=3, col=3).
        diff[0] = 3; // e = 9
        diff[3 * 8 + 3] = 4; // e = 16, total = 25
        let mut h4 = [0.0f32; 4];
        let mut v4 = [0.0f32; 4];
        tx_core::get_energy_distribution_finer(&diff, 8, 4, 4, &mut h4, &mut v4);
        assert!((h4[0] - 9.0 / 25.0).abs() < 1e-6);
        assert_eq!(h4[1], 0.0);
        assert_eq!(h4[2], 0.0);
        assert!((v4[0] - 9.0 / 25.0).abs() < 1e-6);
        assert_eq!(v4[1], 0.0);
        assert_eq!(v4[2], 0.0);
    }

    #[test]
    fn select_prune_2d_candidates_respects_threshold_and_fallback() {
        // Case 1: all scores below threshold -> keeps max-scoring allowed tx_type.
        let low_scores = [0.0001f32; 16];
        let mut txk_map = [0i32; 16];
        let mut mask: u16 = 0xffff;
        tx_core::select_prune_2d_candidates(
            &low_scores,
            TX_4X4 as TX_SIZE,
            EXT_TX_SET_ALL16 as TxSetType,
            TX_TYPE_PRUNE_1 as TX_TYPE_PRUNE_MODE,
            &mut txk_map,
            &mut mask,
        );
        assert_eq!(mask, 1u16 << DCT_DCT);
        assert_eq!(txk_map, tx_core::TX_TYPE_TABLE_2D);

        // Case 2: two strong candidates under TX_TYPE_PRUNE_4 keep both sorted by score.
        let mut scores = [0.001f32; 16];
        scores[0] = 0.25; // DCT_DCT
        scores[1] = 0.45; // DCT_ADST
        scores[15] = 0.20; // IDTX
        let mut mask2: u16 = 0xffff;
        tx_core::select_prune_2d_candidates(
            &scores,
            TX_4X4 as TX_SIZE,
            EXT_TX_SET_ALL16 as TxSetType,
            TX_TYPE_PRUNE_4 as TX_TYPE_PRUNE_MODE,
            &mut txk_map,
            &mut mask2,
        );
        assert_eq!(txk_map[0], DCT_ADST as i32);
        assert_eq!(txk_map[1], DCT_DCT as i32);
        assert!(tx_core::check_bit_mask(mask2, DCT_ADST as i32));
        assert!(tx_core::check_bit_mask(mask2, DCT_DCT as i32));
        // Third candidate should be pruned because cumulative ratio > 30% after 2.
        assert!(!tx_core::check_bit_mask(mask2, IDTX as i32));
    }

    #[test]
    fn no_split_rd_ring_and_pruning_behave_consistently() {
        let mut top_rd = [[i64::MAX; 4]; 4];
        tx_core::push_inter_block_tx_no_split_rd(&mut top_rd, false, false, 300, 0, 2);
        tx_core::push_inter_block_tx_no_split_rd(&mut top_rd, false, false, 100, 0, 2);
        tx_core::push_inter_block_tx_no_split_rd(&mut top_rd, false, false, 200, 0, 2);
        assert_eq!(top_rd[0], [100, 200, 300, i64::MAX]);
        assert!(tx_core::prune_tx_split_eval_using_no_split_rd(
            &top_rd, false, false, 301, 0, 2
        ));
        assert!(!tx_core::prune_tx_split_eval_using_no_split_rd(
            &top_rd, false, false, 300, 0, 2
        ));
        // Intrabc or skip_mode disables pruning.
        assert!(!tx_core::prune_tx_split_eval_using_no_split_rd(
            &top_rd, true, false, 999, 0, 2
        ));
    }

    #[test]
    fn predict_skip_txfm_and_dc_only_decisions_match_thresholds() {
        assert_eq!(
            tx_core::predict_skip_txfm_initial(1000, 8, 8, 64, 1),
            Some(0)
        );
        assert_eq!(tx_core::predict_skip_txfm_initial(0, 8, 8, 64, 2), Some(1));
        assert_eq!(tx_core::predict_skip_txfm_initial(0, 8, 8, 64, 1), None);

        let (dc_t, ac_t) = tx_core::skip_txfm_thresholds(8, BLOCK_8X8 as BLOCK_SIZE, 16, 16);
        assert!(tx_core::check_skip_txfm_coefs(&[0, 1, -1, 0], dc_t, ac_t));
        assert!(!tx_core::check_skip_txfm_coefs(
            &[1000, 0, 0, 0],
            dc_t,
            ac_t
        ));

        assert_eq!(
            tx_core::decide_dc_only_block(10, 0, 16, 16, TX_8X8 as TX_SIZE, false, 8, 2, 0, true,),
            tx_core::DcOnlyDecision::SkipBlock
        );
        assert_eq!(
            tx_core::decide_dc_only_block(
                10,
                100_000,
                16,
                16,
                TX_8X8 as TX_SIZE,
                false,
                8,
                2,
                0,
                true,
            ),
            tx_core::DcOnlyDecision::DcOnly
        );
        assert_eq!(
            tx_core::decide_dc_only_block(
                10_000,
                0,
                16,
                16,
                TX_8X8 as TX_SIZE,
                false,
                8,
                2,
                0,
                true,
            ),
            tx_core::DcOnlyDecision::None
        );
    }

    #[test]
    fn feature_aggregation_and_intra_ml_normalization_are_miri_clean() {
        let subblocks = [(16, 64i64), (-16, 64), (32, 256), (0, 0)];
        let mut features = [0.0f32; 14];
        let idx = tx_core::compute_mean_dev_features(&subblocks, 8, 8, 4, 4, &mut features);
        assert_eq!(idx, 12);
        tx_core::finalize_intra_tx_split_features(&mut features, idx, 100, 32);
        assert!(features.iter().all(|f| f.is_finite()));

        let (dev_m, var_v) = tx_core::compute_blk_var_dev(&subblocks, 8, 8, 4, 4);
        assert!(dev_m >= 0.0 && var_v.is_finite());

        assert_eq!(
            tx_core::classify_intra_tx_depth_prune(-1.0),
            Some(TX_PRUNE_SPLIT as TX_PRUNE_TYPE)
        );
        assert_eq!(
            tx_core::classify_intra_tx_depth_prune(1.0),
            Some(TX_PRUNE_LARGEST as TX_PRUNE_TYPE)
        );
        assert_eq!(tx_core::classify_intra_tx_depth_prune(0.0), None);
    }

    #[test]
    fn choose_largest_tx_size_and_finalize_txfm_search_cover_modes() {
        assert_eq!(
            tx_core::choose_largest_tx_size_clamped(TX_64X64 as TX_SIZE, false, true),
            TX_32X32 as TX_SIZE
        );
        assert_eq!(
            tx_core::choose_largest_tx_size_clamped(TX_16X32 as TX_SIZE, true, false),
            TX_16X16 as TX_SIZE
        );
        assert_eq!(
            tx_core::choose_largest_tx_size_clamped(TX_64X64 as TX_SIZE, false, false),
            TX_32X32 as TX_SIZE
        );

        let mut rd = RD_STATS {
            rate: 500,
            zero_rate: 0,
            dist: 100,
            rdcost: 0,
            sse: 100,
            skip_txfm: 0,
        };
        let mut rd_y = rd;
        let mut rd_uv = tx_core::init_rd_stats();
        let (valid, skip) = tx_core::finalize_txfm_search(
            &mut rd,
            &mut rd_y,
            &mut rd_uv,
            50,
            [100, 10],
            512,
            i64::MAX,
            false,
        );
        assert_eq!(valid, 1);
        assert_eq!(skip, 1);
        assert_eq!(rd.rate, 60);
        assert_eq!(rd_y.rate, 0);
    }

    #[test]
    fn mb_rd_record_ring_buffer_wraps_and_matches_over_uninit_memory() {
        // Match production `aom_malloc` allocation: leave all 8 `mb_rd_info`
        // slots (including `blk_skip` and `tx_type_map[n4..]`) and
        // `crc_calculator` uninitialized; only `num` and `index_start` are set.
        let mut rec = ::core::mem::MaybeUninit::<MB_RD_RECORD>::uninit();
        let rec_ptr = rec.as_mut_ptr();
        // SAFETY: `rec_ptr` points to allocated storage for `MB_RD_RECORD`;
        // writing only `num` and `index_start` initializes the ring header.
        unsafe {
            (&raw mut (*rec_ptr).num).write(0);
            (&raw mut (*rec_ptr).index_start).write(0);
        }

        // SAFETY: `MACROBLOCK` and `MB_MODE_INFO` are POD structs.
        let mut x: MACROBLOCK = unsafe { ::core::mem::zeroed() };
        let mut mbmi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        let mut mi_ptr: *mut MB_MODE_INFO = &raw mut mbmi;
        let mut tx_type_map = [0u8; 32];
        let tx_type_map_ptr = tx_type_map.as_mut_ptr();
        x.e_mbd.mi = &raw mut mi_ptr;
        x.e_mbd.tx_type_map = tx_type_map_ptr;
        x.e_mbd.tx_type_map_stride = 4;
        x.txfm_search_info.mb_rd_record = rec_ptr;

        let n4 = 16;
        for i in 0..(RD_RECORD_BUFFER_LEN + 3) {
            let hash = (i + 1) as u32;
            let saved_stats = RD_STATS {
                rate: 100 + i,
                zero_rate: 10,
                dist: 500 + i as i64,
                rdcost: 0,
                sse: 700 + i as i64,
                skip_txfm: (i & 1) as u8,
            };
            // SAFETY: Route all accesses through `mi_ptr`, `tx_type_map_ptr`, and `RawTxSearchOps`
            // so Stacked/Tree Borrows provenance stays intact across calls;
            // `rec_ptr` has initialized `num` and `index_start`.
            let mut ops =
                unsafe { RawTxSearchOps::new(::core::ptr::null(), &raw mut x, BLOCK_16X16) };
            unsafe {
                (&raw mut (*mi_ptr).tx_size).write((i % 4) as TX_SIZE);
                (&raw mut (*mi_ptr).inter_tx_size).write([(i % 3) as TX_SIZE; 16]);
                for j in 0..(n4 as usize) {
                    tx_type_map_ptr
                        .add(j)
                        .write(((i as usize + j) & 0x0f) as u8);
                }
            }
            tx_core::TxSearchOps::tx_ffi(
                &mut ops,
                tx_core::TxFfi::MbRdSave(n4, hash, &saved_stats),
            );
        }

        // SAFETY: `rec_ptr` has initialized `num`, `index_start`, and active slot hashes;
        // all `mbmi` and `tx_type_map` accesses go through `mi_ptr` and `tx_type_map_ptr`.
        let mut ops = unsafe { RawTxSearchOps::new(::core::ptr::null(), &raw mut x, BLOCK_16X16) };
        unsafe {
            assert_eq!((&raw const (*rec_ptr).num).read(), RD_RECORD_BUFFER_LEN);
            // Oldest entries (1, 2, 3) were evicted; latest entry is found.
            assert_eq!(ops.mb_rd_find_hash(&*rec_ptr, 1000, 1), -1);
            let latest_hash = (RD_RECORD_BUFFER_LEN + 3) as u32;
            let hit = ops.mb_rd_find_hash(&*rec_ptr, 1000, latest_hash);
            assert_ne!(hit, -1);
            assert_eq!(ops.mb_rd_find_hash(&*rec_ptr, i64::MAX, latest_hash), -1);

            // Clobber `mbmi` and `tx_type_map`, then restore via `MbRdFetch`
            // without touching uninitialized `tx_type_map[16..]` or `blk_skip`.
            (&raw mut (*mi_ptr).tx_size).write(TX_64X64 as TX_SIZE);
            (&raw mut (*mi_ptr).inter_tx_size).write([TX_64X64 as TX_SIZE; 16]);
            for j in 0..32usize {
                tx_type_map_ptr.add(j).write(0xff);
            }
            let mut fetched = tx_core::invalid_rd_stats();
            tx_core::TxSearchOps::tx_ffi(
                &mut ops,
                tx_core::TxFfi::MbRdFetch(n4, hit, &mut fetched),
            );
            let last_i = RD_RECORD_BUFFER_LEN + 2;
            assert_eq!(fetched.rate, 100 + last_i);
            assert_eq!(fetched.dist, 500 + last_i as i64);
            assert_eq!(fetched.sse, 700 + last_i as i64);
            assert_eq!(
                (&raw const (*mi_ptr).tx_size).read(),
                (last_i % 4) as TX_SIZE
            );
            assert_eq!(
                (&raw const (*mi_ptr).inter_tx_size).read(),
                [(last_i % 3) as TX_SIZE; 16]
            );
            for j in 0..(n4 as usize) {
                assert_eq!(
                    tx_type_map_ptr.add(j).read(),
                    ((last_i as usize + j) & 0x0f) as u8
                );
            }
            for j in (n4 as usize)..32usize {
                assert_eq!(tx_type_map_ptr.add(j).read(), 0xff);
            }
        }
    }

    #[cfg(target_arch = "aarch64")]
    #[test]
    fn nn_fast_softmax_16_in_place_preserves_provenance() {
        let mut scores = Aligned32([
            0.0f32, 1.0, -1.0, 2.0, 0.5, -0.5, 0.25, -0.25, 1.5, -1.5, 0.1, 0.2, 0.3, 0.4, -0.1,
            -0.2,
        ]);
        // SAFETY: this target always has NEON.
        unsafe { nn_fast_softmax_16(&mut scores) };
        let sum: f32 = scores.0.iter().sum();
        assert!((sum - 1.0).abs() < 1e-3, "softmax sum={sum}");
        assert!(scores.0.iter().all(|&v| v.is_finite() && v > 0.0));
        assert!(scores.0[3] > scores.0[8] && scores.0[8] > scores.0[1]);
    }

    #[test]
    fn plan_and_finalize_tx_mask_cover_pruning_and_fallbacks() {
        let base = tx_core::TxMaskInputs {
            plane: 0,
            is_inter: 1,
            tx_size: TX_8X8 as TX_SIZE,
            tx_set_type: EXT_TX_SET_ALL16 as TxSetType,
            update_type: KF_UPDATE as FRAME_UPDATE_TYPE,
            tx_type_probs: [200; 16],
            ftxs_mode: FTXS_NONE as FAST_TX_SEARCH_MODE,
            default_inter_tx_type_prob_thresh: i32::MAX,
            use_derived_intra_tx_type_set: 0,
            prune_2d_txfm_mode: TX_TYPE_PRUNE_2 as i32,
            rd_model: FULL_TXFM_RD as TXFM_RD_MODEL,
            default_tx_type_if_forced: None,
            uv_tx_type: DCT_DCT as TX_TYPE,
            use_filter_intra: 0,
            filter_intra_mode: FILTER_DC_PRED as FILTER_INTRA_MODE,
            mode: DC_PRED as PREDICTION_MODE,
            use_reduced_intra_txset: 0,
            is_lossless: false,
            use_inter_dct_only: false,
            use_intra_dct_only: false,
            enable_flip_idtx: true,
            prune_tx_type_using_stats: 0,
            prune_tx_type_est_rd: 0,
        };
        assert!(matches!(
            tx_core::plan_tx_mask(&base),
            tx_core::TxMaskPlan::Prune2d {
                allowed_tx_mask: 0xffff,
                ..
            }
        ));

        let mut est_rd = base;
        est_rd.prune_tx_type_est_rd = 1;
        assert!(matches!(
            tx_core::plan_tx_mask(&est_rd),
            tx_core::TxMaskPlan::PruneSepar {
                allowed_tx_mask: 0xffff,
                ..
            }
        ));

        let mut stats_prune = base;
        stats_prune.prune_tx_type_using_stats = 1;
        stats_prune.tx_type_probs = [0; 16];
        stats_prune.tx_type_probs[ADST_DCT as usize] = 5;
        stats_prune.prune_2d_txfm_mode = TX_TYPE_PRUNE_0 as i32;
        match tx_core::plan_tx_mask(&stats_prune) {
            tx_core::TxMaskPlan::Ready {
                allowed_tx_mask, ..
            } => assert_eq!(allowed_tx_mask, 1u16 << ADST_DCT),
            _ => panic!("expected Ready plan with single surviving max_prob tx_type"),
        }

        let (mask_y, allowed_y) =
            tx_core::finalize_tx_mask(0, TX_TYPES as TX_TYPE, 0, ADST_ADST as TX_TYPE);
        assert_eq!(mask_y, 1u16 << DCT_DCT);
        assert_eq!(allowed_y, DCT_DCT as TX_TYPE);

        let (mask_uv, allowed_uv) =
            tx_core::finalize_tx_mask(0, TX_TYPES as TX_TYPE, 1, ADST_ADST as TX_TYPE);
        assert_eq!(mask_uv, 1u16 << ADST_ADST);
        assert_eq!(allowed_uv, ADST_ADST as TX_TYPE);
    }

    #[test]
    fn finalize_prune_txk_type_and_separ_rank_and_prune() {
        let mut rds = [0i64; 16];
        let mut txk_map = [0i32; 16];
        rds[0] = 2000;
        txk_map[0] = DCT_DCT as i32;
        rds[1] = 1000;
        txk_map[1] = ADST_DCT as i32;
        rds[2] = 1050;
        txk_map[2] = DCT_ADST as i32;
        let prune = tx_core::finalize_prune_txk_type(&mut rds, 3, 100, &mut txk_map);
        assert_eq!(txk_map[0], ADST_DCT as i32);
        assert_eq!(txk_map[1], DCT_ADST as i32);
        // ADST_DCT (best) and DCT_ADST (factor 50 < 100) are unpruned; DCT_DCT (factor 1000) is pruned.
        assert_eq!(prune & (1u16 << ADST_DCT), 0);
        assert_eq!(prune & (1u16 << DCT_ADST), 0);
        assert_ne!(prune & (1u16 << DCT_DCT), 0);

        let mut rds_h = [1000i64, 1500, 1100, 2000];
        let mut idx_h = [0, 1, 2, 3];
        let mut skip_h = [0; 4];
        tx_core::mark_separ_skipped_1d(&mut rds_h, &mut idx_h, &mut skip_h);
        assert_eq!(idx_h[0], 0);
        assert_eq!(skip_h[0], 0);
        assert_eq!(skip_h[2], 0);
        assert_eq!(skip_h[1], 1);
        assert_eq!(skip_h[3], 1);

        let rds_v = [1000i64, 1050, 2000, 2500];
        let idx_v = [0, 1, 2, 3];
        let skip_v = [0, 0, 1, 1];
        let mut sep_map = [0i32; 16];
        let sep_prune = tx_core::finalize_prune_txk_type_separ(
            &rds_h,
            &rds_v,
            &idx_h,
            &idx_v,
            &skip_h,
            &skip_v,
            -1i16,
            200,
            4,
            &mut sep_map,
        );
        assert_eq!(sep_map[0], DCT_DCT as i32);
        assert_eq!(sep_prune & (1u16 << DCT_DCT), 0);
    }

    #[test]
    fn pixel_diff_stats_and_rd_budget_helpers_are_exact() {
        let (mse_q8, mean, var) = tx_core::compute_pixel_diff_stats(640, -32, 4, 4);
        assert_eq!(mse_q8, (256u64 * 640 / 16) as u32);
        assert_eq!(mean, -256);
        assert_eq!(var, 640 - 64);

        let mut st = tx_core::init_rd_stats();
        tx_core::apply_skip_txfm_rd_stats(
            &mut st,
            BLOCK_16X16 as BLOCK_SIZE,
            TX_8X8 as TX_SIZE,
            false,
            8,
            100,
            25,
        );
        assert_eq!(st.skip_txfm, 1);
        assert_eq!(st.sse, 1600);
        assert_eq!(st.dist, 1600);
        assert_eq!(st.rate, 100);

        assert_eq!(
            tx_core::compute_tx_search_header_budget(100, [50, 20], 512, 50),
            None
        );
        assert_eq!(
            tx_core::compute_tx_search_header_budget(100, [50, 20], 512, 1000),
            Some(900)
        );
        assert_eq!(
            tx_core::should_model_prune_tx_search(100, 10, 0, 512, 2, 100),
            1
        );
        assert_eq!(
            tx_core::should_model_prune_tx_search(100, 10, 1, 512, 2, 100),
            0
        );
        assert_eq!(tx_core::compute_select_tx_rd_thresh(0, true), None);
        assert_eq!(tx_core::compute_select_tx_rd_thresh(800, true), Some(900));
    }

    #[test]
    fn dist_block_tx_domain_qm_path_is_miri_clean() {
        let mut coeff = Aligned32([0 as tran_low_t; 32]);
        let mut dqcoeff = Aligned32([0 as tran_low_t; 32]);
        static QMATRIX: Aligned32<[qm_val_t; 32]> = Aligned32([16; 32]);
        for i in 0..16 {
            coeff.0[i] = (i as tran_low_t + 1) * 4;
            dqcoeff.0[i] = (i as tran_low_t + 1) * 3;
        }
        // SAFETY: `MACROBLOCK` is POD; zeroing initializes all non-pointer fields validly.
        let mut x: MACROBLOCK = unsafe { ::core::mem::zeroed() };
        x.e_mbd.bd = 8;
        x.txfm_search_params.use_qm_dist_metric = 1;
        x.plane[0].coeff = coeff.0.as_mut_ptr();
        x.plane[0].dqcoeff = dqcoeff.0.as_mut_ptr();
        // SAFETY: `x` is exclusively owned by this test; `cpi` is null and unused by `dist_block_tx_domain_qm`.
        let mut ops = unsafe {
            RawTxSearchOps::new(::core::ptr::null(), &raw mut x, BLOCK_4X4 as BLOCK_SIZE)
        };
        ops.set_test_qmatrix(&QMATRIX.0, TX_4X4 as TX_SIZE);
        let (out_dist, out_sse) =
            core::dist_block_tx_domain(&mut ops, 0, 0, TX_4X4 as TX_SIZE, DCT_DCT as TX_TYPE);
        assert!(out_dist > 0);
        assert!(out_sse > 0);
    }

    #[test]
    fn prune_2d_eval_is_miri_clean() {
        crate::aom_dsp::aom_dsp_rtcd::aom_dsp_rtcd();
        crate::av1::common::av1_rtcd::av1_rtcd();
        let mut src_diff = Aligned32([0i16; 64]);
        for (i, v) in src_diff.0.iter_mut().enumerate() {
            *v = ((i as i16) * 5) - 100;
        }
        // SAFETY: `MACROBLOCK` is POD; zeroing initializes all non-pointer fields validly.
        let mut x: Box<MACROBLOCK> = unsafe { box_zeroed() };
        x.plane[0].src_diff = src_diff.0.as_mut_ptr();
        // SAFETY: `x` is exclusively owned by this test; `cpi` is null and unused by `prune_2d_eval`.
        let mut ops = unsafe {
            RawTxSearchOps::new(::core::ptr::null(), x.as_mut(), BLOCK_8X8 as BLOCK_SIZE)
        };
        let mut hf = [0.0f32; 16];
        let mut vf = [0.0f32; 16];
        let mut hs = [0.0f32; 4];
        let mut vs = [0.0f32; 4];
        let ran = core::TxSearchOps::prune_2d_eval(
            &mut ops,
            BLOCK_8X8 as BLOCK_SIZE,
            TX_8X8 as TX_SIZE,
            0,
            0,
            &mut hf,
            &mut vf,
            16,
            16,
            &mut hs,
            &mut vs,
        );
        assert!(ran);
        assert!(hs.iter().all(|v| v.is_finite()));
        assert!(vs.iter().all(|v| v.is_finite()));
    }

    unsafe fn box_zeroed<T>() -> Box<T> {
        let ptr = std::alloc::alloc_zeroed(std::alloc::Layout::new::<T>()).cast::<T>();
        assert!(!ptr.is_null());
        Box::from_raw(ptr)
    }

    #[test]
    fn px_domain_recon_dist_is_miri_clean() {
        unsafe extern "C-unwind" fn stub_var4x4(
            a: *const u8,
            a_stride: i32,
            b: *const u8,
            b_stride: i32,
            sse: *mut u32,
        ) -> u32 {
            let mut sum = 0i32;
            let mut sq = 0u32;
            for r in 0..4isize {
                for c in 0..4isize {
                    let d = i32::from(*a.offset(r * a_stride as isize + c))
                        - i32::from(*b.offset(r * b_stride as isize + c));
                    sum += d;
                    sq += (d * d) as u32;
                }
            }
            *sse = sq;
            sq - ((sum * sum) as u32 >> 4)
        }
        unsafe extern "C-unwind" fn stub_highbd_8_var4x4(
            a: *const u8,
            a_stride: i32,
            b: *const u8,
            b_stride: i32,
            sse: *mut u32,
        ) -> u32 {
            let a16 = ((a as usize) << 1) as *const u16;
            let b16 = ((b as usize) << 1) as *const u16;
            let mut sum = 0i32;
            let mut sq = 0u32;
            for r in 0..4isize {
                for c in 0..4isize {
                    let d = i32::from(*a16.offset(r * a_stride as isize + c))
                        - i32::from(*b16.offset(r * b_stride as isize + c));
                    sum += d;
                    sq += (d * d) as u32;
                }
            }
            *sse = sq;
            sq - ((sum * sum) as u32 >> 4)
        }
        // SAFETY: `AV1_COMP`, `AV1_PRIMARY`, `MACROBLOCK`, and `YV12_BUFFER_CONFIG` are POD.
        let mut cpi: Box<AV1_COMP> = unsafe { box_zeroed() };
        let mut ppi: Box<AV1_PRIMARY> = unsafe { box_zeroed() };
        let mut x: Box<MACROBLOCK> = unsafe { box_zeroed() };
        let mut cur_buf: YV12_BUFFER_CONFIG = unsafe { ::core::mem::zeroed() };
        ppi.fn_ptr[BLOCK_4X4 as usize].vf = Some(stub_var4x4);
        cpi.ppi = ppi.as_mut();

        // Low bit-depth path (`hbd == false`), exercising `p8 = p16.cast()` without retagging `r16`:
        let mut src8 = [100u8; 64];
        let mut dst8 = [96u8; 64];
        let mut dq = [0 as tran_low_t; 32];
        x.e_mbd.bd = 8;
        x.e_mbd.cur_buf = &raw const cur_buf;
        x.plane[0].src.buf = src8.as_mut_ptr();
        x.plane[0].src.stride = 8;
        x.e_mbd.plane[0].dst.buf = dst8.as_mut_ptr();
        x.e_mbd.plane[0].dst.stride = 8;
        x.plane[0].dqcoeff = dq.as_mut_ptr();
        let mut r16 = Aligned32(::core::mem::MaybeUninit::<[u16; 4096]>::uninit());
        // SAFETY: `cpi`, `x`, `src8`, `dst8`, and `dq` are valid disjoint allocations for 4x4.
        let mut ops =
            unsafe { RawTxSearchOps::new(cpi.as_ref(), x.as_mut(), BLOCK_4X4 as BLOCK_SIZE) };
        let dist8 = core::TxSearchOps::px_domain_recon_dist(
            &mut ops,
            0,
            0,
            0,
            0,
            TX_4X4 as TX_SIZE,
            DCT_DCT as TX_TYPE,
            BLOCK_4X4 as BLOCK_SIZE,
            4,
            4,
            4,
            4,
            0,
            0,
            false,
            &mut r16,
        );
        assert_eq!(dist8, 16 * 16);

        // High bit-depth path (`hbd == true`):
        cur_buf.flags = YV12_FLAG_HIGHBITDEPTH as i32;
        ppi.fn_ptr[BLOCK_4X4 as usize].vf = Some(stub_highbd_8_var4x4);
        cpi.ppi = ppi.as_mut();
        x.e_mbd.cur_buf = &raw const cur_buf;
        let mut src16 = Aligned32([100u16; 64]);
        let mut dst16 = Aligned32([96u16; 64]);
        x.plane[0].src.buf = ((src16.0.as_mut_ptr() as usize) >> 1) as *mut u8;
        x.e_mbd.plane[0].dst.buf = ((dst16.0.as_mut_ptr() as usize) >> 1) as *mut u8;
        // SAFETY: `cpi`, `x`, `src16`, `dst16`, and `dq` are valid HBD `CONVERT_TO_BYTEPTR` buffers.
        let mut ops16 =
            unsafe { RawTxSearchOps::new(cpi.as_ref(), x.as_mut(), BLOCK_4X4 as BLOCK_SIZE) };
        let dist16 = core::TxSearchOps::px_domain_recon_dist(
            &mut ops16,
            0,
            0,
            0,
            0,
            TX_4X4 as TX_SIZE,
            DCT_DCT as TX_TYPE,
            BLOCK_4X4 as BLOCK_SIZE,
            4,
            4,
            4,
            4,
            0,
            0,
            true,
            &mut r16,
        );
        assert_eq!(dist16, 16 * 16);
    }

    fn ops_8x8(src_diff: &mut Aligned32<[i16; 64]>, x: &mut MACROBLOCK) -> RawTxSearchOps {
        crate::aom_dsp::aom_dsp_rtcd::aom_dsp_rtcd();
        crate::av1::common::av1_rtcd::av1_rtcd();
        x.plane[0].src_diff = src_diff.0.as_mut_ptr();
        // SAFETY: `x` describes an 8x8 block with a full residual; `cpi` is null and unused.
        unsafe { RawTxSearchOps::new(::core::ptr::null(), x, BLOCK_8X8 as BLOCK_SIZE) }
    }

    #[test]
    #[should_panic(expected = "self.holds_tx_at(0, r, c, tx, bs)")]
    fn prune_2d_eval_rejects_a_block_outside_the_residual() {
        let mut src_diff = Aligned32([0i16; 64]);
        // SAFETY: `MACROBLOCK` is POD.
        let mut x: Box<MACROBLOCK> = unsafe { box_zeroed() };
        let mut ops = ops_8x8(&mut src_diff, &mut x);
        let (mut hf, mut vf, mut hs, mut vs) = ([0.0; 16], [0.0; 16], [0.0; 4], [0.0; 4]);
        let (bs, tx) = (BLOCK_8X8 as BLOCK_SIZE, TX_8X8 as TX_SIZE);
        core::TxSearchOps::prune_2d_eval(
            &mut ops, bs, tx, 1000, 0, &mut hf, &mut vf, 16, 16, &mut hs, &mut vs,
        );
    }

    #[test]
    #[should_panic(expected = "pixel_diff_dist: block outside the plane")]
    fn pixel_diff_dist_rejects_a_block_outside_the_residual() {
        let mut src_diff = Aligned32([0i16; 64]);
        // SAFETY: `MACROBLOCK` is POD.
        let mut x: Box<MACROBLOCK> = unsafe { box_zeroed() };
        let bs = BLOCK_8X8 as BLOCK_SIZE;
        ops_8x8(&mut src_diff, &mut x).pixel_diff_dist(0, 1000, 1000, bs, bs);
    }

    #[test]
    #[should_panic(expected = "pixel_diff_dist: block outside the plane")]
    fn pixel_diff_dist_rejects_a_luma_block_in_subsampled_chroma() {
        let mut src_diff = Aligned32([0i16; 64]);
        // SAFETY: `MACROBLOCK` is POD.
        let mut x: Box<MACROBLOCK> = unsafe { box_zeroed() };
        let (pd, diff) = (&mut x.e_mbd.plane[1], src_diff.0.as_mut_ptr());
        (pd.subsampling_x, pd.subsampling_y) = (1, 1);
        x.plane[1].src_diff = diff;
        let bs = BLOCK_8X8 as BLOCK_SIZE;
        // SAFETY: `x` describes an 8x8 block; `cpi` is null and unused.
        let mut ops = unsafe { RawTxSearchOps::new(::core::ptr::null(), x.as_mut(), bs) };
        ops.pixel_diff_dist(1, 0, 0, bs, bs);
    }

    #[test]
    fn read_frame_cfg_reads_monochrome_as_one_byte() {
        // SAFETY: all four are POD.
        let (mut x, mut cpi): (Box<MACROBLOCK>, Box<AV1_COMP>) =
            unsafe { (box_zeroed(), box_zeroed()) };
        let (mut ppi, mut seq): (Box<AV1_PRIMARY>, Box<SequenceHeader>) =
            unsafe { (box_zeroed(), box_zeroed()) };
        // The field behind `monochrome`, which a wider read would include.
        seq.color_primaries = 2;
        cpi.ppi = ppi.as_mut();
        cpi.common.seq_params = seq.as_mut();
        // SAFETY: all structs outlive `ops`.
        let ops = unsafe { RawTxSearchOps::new(cpi.as_ref(), x.as_mut(), BLOCK_8X8 as BLOCK_SIZE) };
        assert_eq!(core::TxSearchOps::read_frame_cfg(&ops).num_planes, 3);
    }
}
