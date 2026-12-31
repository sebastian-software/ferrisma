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

// Ported from upstream/aom/av1/encoder/rd.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use core::mem::MaybeUninit;
use std::sync::OnceLock;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_dsp_common::clamp;
use crate::aom_mem::aom_mem::aom_malloc;
use crate::aom_ports::bitops::get_msb;
use crate::av1::common::av1_common_int::{av1_num_planes, frame_is_intra_only, get_ref_frame_buf};
#[cfg(target_arch = "x86_64")]
use crate::av1::common::av1_rtcd::av1_interp_cubic_rate_dist;
use crate::av1::common::common_data::{mi_size_high, mi_size_wide};
use crate::av1::common::entropymode::av1_ext_tx_inv;
use crate::av1::common::filter::av1_extract_interp_filter;
use crate::av1::common::mv::clamp_mv;
use crate::av1::common::pred_common::av1_get_pred_context_switchable_interp;
use crate::av1::common::quant_common::{av1_dc_quant_QTX, av1_get_qindex};
use crate::av1::common::reconinter::{av1_is_wedge_used, setup_pred_plane};
use crate::av1::common::reconintra::av1_filter_intra_allowed_bsize;
use crate::av1::encoder::cost::av1_cost_tokens_from_cdf;
use crate::av1::encoder::encodemv::{av1_build_nmv_cost_table, av1_get_ref_mv_from_stack};
use crate::av1::encoder::encoder::{
    av1_need_dv_costs, is_frame_resize_pending, is_stat_consumption_stage,
};
use crate::av1::encoder::nonrd_opt::{intra_mode_list, mode_idx};
use crate::av1::encoder::ratectrl::av1_convert_qindex_to_q;
use crate::av1::encoder::types::*;
use crate::types::*;

pub(crate) static real_time_ref_combos: [[MV_REFERENCE_FRAME; 2]; 4] = [
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        NONE_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
        NONE_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        NONE_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
        NONE_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
];

struct MeLuts {
    lut_8: [i32; 256],
    lut_10: [i32; 256],
    lut_12: [i32; 256],
}

static ME_LUTS: OnceLock<MeLuts> = OnceLock::new();

#[forbid(unsafe_code)]
pub(crate) mod core_impl {
    use core::ffi::CStr;

    use super::*;
    use crate::platform::c_assert;

    pub(crate) const SOURCE_FILE: &CStr = c"upstream/aom/av1/encoder/rd.c";

    const INTER_MODE_LIST: [PREDICTION_MODE; 4] = [
        NEARESTMV as PREDICTION_MODE,
        NEARMV as PREDICTION_MODE,
        GLOBALMV as PREDICTION_MODE,
        NEWMV as PREDICTION_MODE,
    ];

    const RD_THRESH_BLOCK_SIZE_FACTOR: [u8; 22] = [
        2, 3, 3, 4, 6, 6, 8, 12, 12, 16, 24, 24, 32, 48, 48, 64, 4, 4, 8, 8, 16, 16,
    ];

    const USE_INTRA_EXT_TX_FOR_TXSIZE: [[i32; 4]; 3] = [[1, 1, 1, 1], [1, 1, 0, 0], [0, 0, 1, 0]];

    const USE_INTER_EXT_TX_FOR_TXSIZE: [[i32; 4]; 4] =
        [[1, 1, 1, 1], [1, 1, 0, 0], [0, 0, 1, 0], [0, 1, 1, 1]];

    const AV1_EXT_TX_SET_IDX_TO_TYPE: [[i32; 4]; 2] = [
        [
            EXT_TX_SET_DCTONLY as i32,
            EXT_TX_SET_DTT4_IDTX_1DDCT as i32,
            EXT_TX_SET_DTT4_IDTX as i32,
            0,
        ],
        [
            EXT_TX_SET_DCTONLY as i32,
            EXT_TX_SET_ALL16 as i32,
            EXT_TX_SET_DTT9_IDTX_1DDCT as i32,
            EXT_TX_SET_DCT_IDTX as i32,
        ],
    ];

    const RD_BOOST_FACTOR: [i32; 16] = [64, 32, 32, 32, 24, 16, 12, 12, 8, 8, 4, 4, 2, 2, 1, 0];

    const RD_LAYER_DEPTH_FACTOR: [i32; 7] = [160, 160, 160, 160, 192, 208, 224];

    const BSIZE_CURVFIT_MODEL_CAT_LOOKUP: [u8; 22] = [
        0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 1, 1, 2, 2, 3, 3,
    ];

    const RATE_TAB_Q10: [i32; 104] = [
        65536, 6086, 5574, 5275, 5063, 4899, 4764, 4651, 4553, 4389, 4255, 4142, 4044, 3958, 3881,
        3811, 3748, 3635, 3538, 3453, 3376, 3307, 3244, 3186, 3133, 3037, 2952, 2877, 2809, 2747,
        2690, 2638, 2589, 2501, 2423, 2353, 2290, 2232, 2179, 2130, 2084, 2001, 1928, 1862, 1802,
        1748, 1698, 1651, 1608, 1530, 1460, 1398, 1342, 1290, 1243, 1199, 1159, 1086, 1021, 963,
        911, 864, 821, 781, 745, 680, 623, 574, 530, 490, 455, 424, 395, 345, 304, 269, 239, 213,
        190, 171, 154, 126, 104, 87, 73, 61, 52, 44, 38, 28, 21, 16, 12, 10, 8, 6, 5, 3, 2, 1, 1,
        1, 0, 0,
    ];

    const DIST_TAB_Q10: [i32; 104] = [
        0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 4, 5, 5, 6, 7, 7, 8, 9, 11, 12, 13, 15, 16, 17, 18, 21, 24,
        26, 29, 31, 34, 36, 39, 44, 49, 54, 59, 64, 69, 73, 78, 88, 97, 106, 115, 124, 133, 142,
        151, 167, 184, 200, 215, 231, 245, 260, 274, 301, 327, 351, 375, 397, 418, 439, 458, 495,
        528, 559, 587, 613, 637, 659, 680, 717, 749, 777, 801, 823, 842, 859, 874, 899, 919, 936,
        949, 960, 969, 977, 983, 994, 1001, 1006, 1010, 1013, 1015, 1017, 1018, 1020, 1022, 1022,
        1023, 1023, 1023, 1024,
    ];

    const XSQ_IQ_Q10: [i32; 104] = [
        0, 4, 8, 12, 16, 20, 24, 28, 32, 40, 48, 56, 64, 72, 80, 88, 96, 112, 128, 144, 160, 176,
        192, 208, 224, 256, 288, 320, 352, 384, 416, 448, 480, 544, 608, 672, 736, 800, 864, 928,
        992, 1120, 1248, 1376, 1504, 1632, 1760, 1888, 2016, 2272, 2528, 2784, 3040, 3296, 3552,
        3808, 4064, 4576, 5088, 5600, 6112, 6624, 7136, 7648, 8160, 9184, 10208, 11232, 12256,
        13280, 14304, 15328, 16352, 18400, 20448, 22496, 24544, 26592, 28640, 30688, 32736, 36832,
        40928, 45024, 49120, 53216, 57312, 61408, 65504, 73696, 81888, 90080, 98272, 106464,
        114656, 122848, 131040, 147424, 163808, 180192, 196576, 212960, 229344, 245728,
    ];

    const MAP_COST_UPD_TO_INTERNAL: [INTERNAL_COST_UPDATE_TYPE; 4] = [
        INTERNAL_COST_UPD_SB,
        INTERNAL_COST_UPD_SBROW,
        INTERNAL_COST_UPD_TILE,
        INTERNAL_COST_UPD_OFF,
    ];

    #[inline]
    pub(crate) fn mode_offset(mode: PREDICTION_MODE) -> i32 {
        if mode as i32 >= NEARESTMV as i32 {
            mode as i32 - NEARESTMV as i32
        } else {
            match mode as i32 {
                0 => 0,
                1 => 1,
                2 => 2,
                9 => 3,
                _ => {
                    c_assert!(
                        false,
                        c"0",
                        c"upstream/aom/av1/encoder/rd.h",
                        87,
                        c"mode_offset"
                    );
                    -1
                }
            }
        }
    }

    #[inline]
    pub(crate) fn error_per_bit(rdmult: i32) -> i32 {
        (rdmult >> 6).max(1)
    }

    pub(crate) fn fill_mode_rates(
        skip_mode_flag: bool,
        is_intra_only: bool,
        mode_costs: &mut ModeCosts,
        fc: &FRAME_CONTEXT,
        mut filter_intra_allowed_bsize: impl FnMut(BLOCK_SIZE) -> bool,
        mut is_wedge_used: impl FnMut(BLOCK_SIZE) -> bool,
        mut cost_tokens: impl FnMut(&mut [i32], &[aom_cdf_prob], Option<&[i32]>),
    ) {
        for i in 0..PARTITION_CONTEXTS as usize {
            cost_tokens(
                &mut mode_costs.partition_cost[i],
                &fc.partition_cdf[i],
                None,
            );
        }
        if skip_mode_flag {
            for i in 0..SKIP_MODE_CONTEXTS as usize {
                cost_tokens(
                    &mut mode_costs.skip_mode_cost[i],
                    &fc.skip_mode_cdfs[i],
                    None,
                );
            }
        } else {
            mode_costs.skip_mode_cost = [[0; 2]; 3];
        }
        for i in 0..SKIP_CONTEXTS as usize {
            cost_tokens(
                &mut mode_costs.skip_txfm_cost[i],
                &fc.skip_txfm_cdfs[i],
                None,
            );
        }
        for i in 0..KF_MODE_CONTEXTS as usize {
            for j in 0..KF_MODE_CONTEXTS as usize {
                cost_tokens(&mut mode_costs.y_mode_costs[i][j], &fc.kf_y_cdf[i][j], None);
            }
        }
        for i in 0..BLOCK_SIZE_GROUPS as usize {
            cost_tokens(&mut mode_costs.mbmode_cost[i], &fc.y_mode_cdf[i], None);
        }
        for i in 0..CFL_ALLOWED_TYPES as usize {
            for j in 0..INTRA_MODES as usize {
                cost_tokens(
                    &mut mode_costs.intra_uv_mode_cost[i][j],
                    &fc.uv_mode_cdf[i][j],
                    None,
                );
            }
        }
        cost_tokens(
            &mut mode_costs.filter_intra_mode_cost,
            &fc.filter_intra_mode_cdf,
            None,
        );
        for i in 0..BLOCK_SIZES_ALL as usize {
            if filter_intra_allowed_bsize(i as BLOCK_SIZE) {
                cost_tokens(
                    &mut mode_costs.filter_intra_cost[i],
                    &fc.filter_intra_cdfs[i],
                    None,
                );
            }
        }
        for i in 0..((SWITCHABLE_FILTERS as usize + 1) * 4) {
            cost_tokens(
                &mut mode_costs.switchable_interp_costs[i],
                &fc.switchable_interp_cdf[i],
                None,
            );
        }
        for i in 0..PALATTE_BSIZE_CTXS as usize {
            cost_tokens(
                &mut mode_costs.palette_y_size_cost[i],
                &fc.palette_y_size_cdf[i],
                None,
            );
            cost_tokens(
                &mut mode_costs.palette_uv_size_cost[i],
                &fc.palette_uv_size_cdf[i],
                None,
            );
            for j in 0..PALETTE_Y_MODE_CONTEXTS as usize {
                cost_tokens(
                    &mut mode_costs.palette_y_mode_cost[i][j],
                    &fc.palette_y_mode_cdf[i][j],
                    None,
                );
            }
        }
        for i in 0..PALETTE_UV_MODE_CONTEXTS as usize {
            cost_tokens(
                &mut mode_costs.palette_uv_mode_cost[i],
                &fc.palette_uv_mode_cdf[i],
                None,
            );
        }
        for i in 0..PALETTE_SIZES as usize {
            for j in 0..PALETTE_COLOR_INDEX_CONTEXTS as usize {
                cost_tokens(
                    &mut mode_costs.palette_y_color_cost[i][j],
                    &fc.palette_y_color_index_cdf[i][j],
                    None,
                );
                cost_tokens(
                    &mut mode_costs.palette_uv_color_cost[i][j],
                    &fc.palette_uv_color_index_cdf[i][j],
                    None,
                );
            }
        }
        let mut sign_cost = [0i32; 8];
        cost_tokens(&mut sign_cost, &fc.cfl_sign_cdf, None);
        for joint_sign in 0..(CFL_SIGNS as i32 * CFL_SIGNS as i32 - 1) {
            let [cost_u, cost_v] = &mut mode_costs.cfl_cost[joint_sign as usize];
            let sign_u = ((joint_sign + 1) * 11) >> 5;
            if sign_u == CFL_SIGN_ZERO as i32 {
                cost_u.fill(0);
            } else {
                let cdf_u = &fc.cfl_alpha_cdf[(joint_sign + 1 - CFL_SIGNS as i32) as usize];
                cost_tokens(cost_u, cdf_u, None);
            }
            let sign_v = joint_sign + 1 - CFL_SIGNS as i32 * sign_u;
            if sign_v == CFL_SIGN_ZERO as i32 {
                cost_v.fill(0);
            } else {
                let idx_v = (sign_v * CFL_SIGNS as i32 + sign_u - CFL_SIGNS as i32) as usize;
                let cdf_v = &fc.cfl_alpha_cdf[idx_v];
                cost_tokens(cost_v, cdf_v, None);
            }
            let sc = sign_cost[joint_sign as usize];
            for entry in cost_u.iter_mut().take(CFL_ALPHABET_SIZE as usize) {
                *entry += sc;
            }
        }
        for i in 0..(TX_SIZES as usize - (TX_4X4 as usize + 1)) {
            for j in 0..TX_SIZE_CONTEXTS as usize {
                cost_tokens(
                    &mut mode_costs.tx_size_cost[i][j],
                    &fc.tx_size_cdf[i][j],
                    None,
                );
            }
        }
        for i in 0..((TX_SIZES as usize - TX_8X8 as usize) * 6 - 3) {
            cost_tokens(
                &mut mode_costs.txfm_partition_cost[i],
                &fc.txfm_partition_cdf[i],
                None,
            );
        }
        for i in (TX_4X4 as usize)..(EXT_TX_SIZES as usize) {
            for s in 1..(EXT_TX_SETS_INTER as usize) {
                if USE_INTER_EXT_TX_FOR_TXSIZE[s][i] != 0 {
                    cost_tokens(
                        &mut mode_costs.inter_tx_type_costs[s][i],
                        &fc.inter_ext_tx_cdf[s][i],
                        Some(&av1_ext_tx_inv[AV1_EXT_TX_SET_IDX_TO_TYPE[1][s] as usize]),
                    );
                }
            }
            for s in 1..(EXT_TX_SETS_INTRA as usize) {
                if USE_INTRA_EXT_TX_FOR_TXSIZE[s][i] != 0 {
                    for j in 0..INTRA_MODES as usize {
                        cost_tokens(
                            &mut mode_costs.intra_tx_type_costs[s][i][j],
                            &fc.intra_ext_tx_cdf[s][i][j],
                            Some(&av1_ext_tx_inv[AV1_EXT_TX_SET_IDX_TO_TYPE[0][s] as usize]),
                        );
                    }
                }
            }
        }
        for i in 0..DIRECTIONAL_MODES as usize {
            cost_tokens(
                &mut mode_costs.angle_delta_cost[i],
                &fc.angle_delta_cdf[i],
                None,
            );
        }
        cost_tokens(&mut mode_costs.intrabc_cost, &fc.intrabc_cdf, None);
        for i in 0..SPATIAL_PREDICTION_PROBS as usize {
            cost_tokens(
                &mut mode_costs.spatial_pred_cost[i],
                &fc.seg.spatial_pred_seg_cdf[i],
                None,
            );
        }
        for i in 0..SEG_TEMPORAL_PRED_CTXS as usize {
            cost_tokens(&mut mode_costs.tmp_pred_cost[i], &fc.seg.pred_cdf[i], None);
        }
        if !is_intra_only {
            for i in 0..COMP_INTER_CONTEXTS as usize {
                cost_tokens(
                    &mut mode_costs.comp_inter_cost[i],
                    &fc.comp_inter_cdf[i],
                    None,
                );
            }
            for i in 0..REF_CONTEXTS as usize {
                for j in 0..(SINGLE_REFS as usize - 1) {
                    cost_tokens(
                        &mut mode_costs.single_ref_cost[i][j],
                        &fc.single_ref_cdf[i][j],
                        None,
                    );
                }
            }
            for i in 0..COMP_REF_TYPE_CONTEXTS as usize {
                cost_tokens(
                    &mut mode_costs.comp_ref_type_cost[i],
                    &fc.comp_ref_type_cdf[i],
                    None,
                );
            }
            for i in 0..UNI_COMP_REF_CONTEXTS as usize {
                for j in 0..(UNIDIR_COMP_REFS as usize - 1) {
                    cost_tokens(
                        &mut mode_costs.uni_comp_ref_cost[i][j],
                        &fc.uni_comp_ref_cdf[i][j],
                        None,
                    );
                }
            }
            for i in 0..REF_CONTEXTS as usize {
                for j in 0..(FWD_REFS as usize - 1) {
                    cost_tokens(
                        &mut mode_costs.comp_ref_cost[i][j],
                        &fc.comp_ref_cdf[i][j],
                        None,
                    );
                }
            }
            for i in 0..REF_CONTEXTS as usize {
                for j in 0..(BWD_REFS as usize - 1) {
                    cost_tokens(
                        &mut mode_costs.comp_bwdref_cost[i][j],
                        &fc.comp_bwdref_cdf[i][j],
                        None,
                    );
                }
            }
            for i in 0..INTRA_INTER_CONTEXTS as usize {
                cost_tokens(
                    &mut mode_costs.intra_inter_cost[i],
                    &fc.intra_inter_cdf[i],
                    None,
                );
            }
            for i in 0..NEWMV_MODE_CONTEXTS as usize {
                cost_tokens(&mut mode_costs.newmv_mode_cost[i], &fc.newmv_cdf[i], None);
            }
            for i in 0..GLOBALMV_MODE_CONTEXTS as usize {
                cost_tokens(&mut mode_costs.zeromv_mode_cost[i], &fc.zeromv_cdf[i], None);
            }
            for i in 0..REFMV_MODE_CONTEXTS as usize {
                cost_tokens(&mut mode_costs.refmv_mode_cost[i], &fc.refmv_cdf[i], None);
            }
            for i in 0..DRL_MODE_CONTEXTS as usize {
                cost_tokens(&mut mode_costs.drl_mode_cost0[i], &fc.drl_cdf[i], None);
            }
            for i in 0..INTER_MODE_CONTEXTS as usize {
                cost_tokens(
                    &mut mode_costs.inter_compound_mode_cost[i],
                    &fc.inter_compound_mode_cdf[i],
                    None,
                );
            }
            for i in 0..BLOCK_SIZES_ALL as usize {
                cost_tokens(
                    &mut mode_costs.compound_type_cost[i],
                    &fc.compound_type_cdf[i],
                    None,
                );
            }
            for i in 0..BLOCK_SIZES_ALL as usize {
                if is_wedge_used(i as BLOCK_SIZE) {
                    cost_tokens(
                        &mut mode_costs.wedge_idx_cost[i],
                        &fc.wedge_idx_cdf[i],
                        None,
                    );
                }
            }
            for i in 0..BLOCK_SIZE_GROUPS as usize {
                cost_tokens(
                    &mut mode_costs.interintra_cost[i],
                    &fc.interintra_cdf[i],
                    None,
                );
                cost_tokens(
                    &mut mode_costs.interintra_mode_cost[i],
                    &fc.interintra_mode_cdf[i],
                    None,
                );
            }
            for i in 0..BLOCK_SIZES_ALL as usize {
                cost_tokens(
                    &mut mode_costs.wedge_interintra_cost[i],
                    &fc.wedge_interintra_cdf[i],
                    None,
                );
            }
            for i in (BLOCK_8X8 as usize)..(BLOCK_SIZES_ALL as usize) {
                cost_tokens(
                    &mut mode_costs.motion_mode_cost[i],
                    &fc.motion_mode_cdf[i],
                    None,
                );
            }
            for i in (BLOCK_8X8 as usize)..(BLOCK_SIZES_ALL as usize) {
                cost_tokens(&mut mode_costs.motion_mode_cost1[i], &fc.obmc_cdf[i], None);
            }
            for i in 0..COMP_INDEX_CONTEXTS as usize {
                cost_tokens(
                    &mut mode_costs.comp_idx_cost[i],
                    &fc.compound_index_cdf[i],
                    None,
                );
            }
            for i in 0..COMP_GROUP_IDX_CONTEXTS as usize {
                cost_tokens(
                    &mut mode_costs.comp_group_idx_cost[i],
                    &fc.comp_group_idx_cdf[i],
                    None,
                );
            }
        }
    }

    pub(crate) fn fill_lr_rates(
        mode_costs: &mut ModeCosts,
        fc: &FRAME_CONTEXT,
        mut cost_tokens: impl FnMut(&mut [i32], &[aom_cdf_prob]),
    ) {
        cost_tokens(
            &mut mode_costs.switchable_restore_cost,
            &fc.switchable_restore_cdf,
        );
        cost_tokens(&mut mode_costs.wiener_restore_cost, &fc.wiener_restore_cdf);
        cost_tokens(
            &mut mode_costs.sgrproj_restore_cost,
            &fc.sgrproj_restore_cdf,
        );
    }

    pub(super) fn build_me_luts_bd(
        bit_depth: aom_bit_depth_t,
        mut qindex_to_q: impl FnMut(i32, aom_bit_depth_t) -> f64,
    ) -> [i32; 256] {
        let mut lut = [0i32; 256];
        for (i, slot) in lut.iter_mut().enumerate().take(QINDEX_RANGE as usize) {
            let q = qindex_to_q(i as i32, bit_depth);
            *slot = (0.0418f64 * q + 2.4107f64) as i32;
        }
        lut
    }

    pub(super) fn build_me_luts(
        mut qindex_to_q: impl FnMut(i32, aom_bit_depth_t) -> f64,
    ) -> MeLuts {
        MeLuts {
            lut_8: build_me_luts_bd(AOM_BITS_8, &mut qindex_to_q),
            lut_10: build_me_luts_bd(AOM_BITS_10, &mut qindex_to_q),
            lut_12: build_me_luts_bd(AOM_BITS_12, &mut qindex_to_q),
        }
    }

    #[inline]
    pub(crate) fn def_inter_rd_multiplier(qindex: i32) -> f64 {
        3.2f64 + 0.0015f64 * qindex as f64
    }

    #[inline]
    pub(crate) fn def_arf_rd_multiplier(qindex: i32) -> f64 {
        3.25f64 + 0.0015f64 * qindex as f64
    }

    #[inline]
    pub(crate) fn def_kf_rd_multiplier(qindex: i32) -> f64 {
        3.3f64 + 0.0015f64 * qindex as f64
    }

    pub(crate) fn compute_rd_mult_based_on_qindex(
        bit_depth: aom_bit_depth_t,
        update_type: FRAME_UPDATE_TYPE,
        qindex: i32,
        tuning: aom_tune_metric,
        mode: MODE,
        q: i32,
    ) -> i32 {
        let mut rdmult: i64 = i64::from(q * q);
        if update_type as i32 == KF_UPDATE as i32 {
            let def_rd_q_mult = def_kf_rd_multiplier(q);
            rdmult = (rdmult as f64 * def_rd_q_mult) as i64;
        } else if update_type as i32 == GF_UPDATE as i32 || update_type as i32 == ARF_UPDATE as i32
        {
            let def_rd_q_mult = def_arf_rd_multiplier(q);
            rdmult = (rdmult as f64 * def_rd_q_mult) as i64;
        } else {
            let def_rd_q_mult = def_inter_rd_multiplier(q);
            rdmult = (rdmult as f64 * def_rd_q_mult) as i64;
        }
        if tuning as u32 == AOM_TUNE_IQ as u32 || tuning as u32 == AOM_TUNE_SSIMULACRA2 as u32 {
            let weight = if mode as i32 == REALTIME as i32 {
                32
            } else {
                clamp((255 - qindex) * 3 / 4, 0, 72) + 128
            };
            rdmult = (rdmult as f64 * weight as f64 / 128.0f64) as i64;
        }
        match bit_depth as u32 {
            8 => {}
            10 => {
                rdmult = (rdmult + ((1 << 4) >> 1) as i64) >> 4;
            }
            12 => {
                rdmult = (rdmult + ((1 << 8) >> 1) as i64) >> 8;
            }
            _ => {
                c_assert!(
                    false,
                    c"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10 or AOM_BITS_12\"",
                    c"upstream/aom/av1/encoder/rd.c",
                    441,
                    c"av1_compute_rd_mult_based_on_qindex"
                );
                return -1;
            }
        }
        if rdmult > 0 {
            rdmult.min(i32::MAX as i64) as i32
        } else {
            1
        }
    }

    pub(crate) fn compute_rd_mult(
        base_rdmult: i32,
        layer_depth: i32,
        boost_index: i32,
        frame_type: FRAME_TYPE,
        use_fixed_qp_offsets: i32,
        is_stat_consumption_stage_0: i32,
    ) -> i32 {
        let mut rdmult = i64::from(base_rdmult);
        if is_stat_consumption_stage_0 != 0
            && use_fixed_qp_offsets == 0
            && frame_type as i32 != KEY_FRAME as i32
        {
            rdmult = (rdmult * i64::from(RD_LAYER_DEPTH_FACTOR[layer_depth as usize])) >> 7;
            rdmult += (rdmult * i64::from(RD_BOOST_FACTOR[boost_index as usize])) >> 7;
        }
        if rdmult > 0 {
            rdmult.min(i32::MAX as i64) as i32
        } else {
            1
        }
    }

    pub(crate) fn get_deltaq_offset(
        bit_depth: aom_bit_depth_t,
        mut qindex: i32,
        beta: f64,
        mut dc_quant: impl FnMut(i32, aom_bit_depth_t) -> i32,
    ) -> i32 {
        c_assert!(
            beta > 0.0f64,
            c"beta > 0.0",
            c"upstream/aom/av1/encoder/rd.c",
            467,
            c"av1_get_deltaq_offset"
        );
        let mut q = dc_quant(qindex, bit_depth);
        let newq = (q as f64 / beta.sqrt()).round_ties_even() as i32;
        let orig_qindex = qindex;
        if newq == q {
            return 0;
        }
        if newq < q {
            while qindex > 0 {
                qindex -= 1;
                q = dc_quant(qindex, bit_depth);
                if newq >= q {
                    break;
                }
            }
        } else {
            while qindex < MAXQ {
                qindex += 1;
                q = dc_quant(qindex, bit_depth);
                if newq <= q {
                    break;
                }
            }
        }
        qindex - orig_qindex
    }

    pub(crate) fn adjust_q_from_delta_q_res(
        delta_q_res: i32,
        prev_qindex: i32,
        curr_qindex: i32,
    ) -> i32 {
        let curr_qindex = clamp(curr_qindex, delta_q_res, 256 - delta_q_res);
        let sign_deltaq_index = if curr_qindex - prev_qindex >= 0 {
            1
        } else {
            -1
        };
        let deltaq_deadzone = delta_q_res / 4;
        let qmask = !(delta_q_res - 1);
        let abs_deltaq_index = ((curr_qindex - prev_qindex).abs() + deltaq_deadzone) & qmask;
        let adjust_qindex = prev_qindex + sign_deltaq_index * abs_deltaq_index;
        adjust_qindex.max(1)
    }

    pub(crate) fn compute_rd_thresh_factor(bit_depth: aom_bit_depth_t, dc_quant_val: i32) -> i32 {
        let q = match bit_depth as u32 {
            8 => dc_quant_val as f64 / 4.0f64,
            10 => dc_quant_val as f64 / 16.0f64,
            12 => dc_quant_val as f64 / 64.0f64,
            _ => {
                c_assert!(
                    false,
                    c"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10 or AOM_BITS_12\"",
                    c"upstream/aom/av1/encoder/rd.c",
                    540,
                    c"compute_rd_thresh_factor"
                );
                return -1;
            }
        };
        ((q.powf(1.25f64) * 5.12f64) as i32).max(8)
    }

    pub(super) fn lookup_sad_per_bit(
        luts: &MeLuts,
        bit_depth: aom_bit_depth_t,
        qindex: i32,
    ) -> Option<i32> {
        match bit_depth as u32 {
            8 => Some(luts.lut_8[qindex as usize]),
            10 => Some(luts.lut_10[qindex as usize]),
            12 => Some(luts.lut_12[qindex as usize]),
            _ => {
                c_assert!(
                    false,
                    c"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10 or AOM_BITS_12\"",
                    c"upstream/aom/av1/encoder/rd.c",
                    553,
                    c"av1_set_sad_per_bit"
                );
                None
            }
        }
    }

    pub(crate) fn set_block_thresholds(
        use_nonrd_pick_mode: bool,
        bit_depth: aom_bit_depth_t,
        seg_qindex_plus_delta: &[i32; MAX_SEGMENTS as usize],
        thresh_mult: &[i32; MAX_MODES as usize],
        threshes: &mut [[[i32; MAX_MODES as usize]; BLOCK_SIZES_ALL as usize];
                 MAX_SEGMENTS as usize],
        mut dc_quant: impl FnMut(i32, aom_bit_depth_t) -> i32,
    ) {
        let mut mode_indices = [0 as THR_MODES; 16];
        let mut num_modes_count = if use_nonrd_pick_mode {
            0usize
        } else {
            MAX_MODES as usize
        };
        if use_nonrd_pick_mode {
            for r_idx in 0..RTC_REFS as usize {
                let ref_0 = real_time_ref_combos[r_idx][0];
                if ref_0 as i32 != INTRA_FRAME as i32 {
                    for i in 0..RTC_INTER_MODES as usize {
                        mode_indices[num_modes_count] =
                            mode_idx[ref_0 as usize][mode_offset(INTER_MODE_LIST[i]) as usize];
                        num_modes_count += 1;
                    }
                } else {
                    for i in 0..RTC_INTRA_MODES as usize {
                        mode_indices[num_modes_count] =
                            mode_idx[ref_0 as usize][mode_offset(intra_mode_list[i]) as usize];
                        num_modes_count += 1;
                    }
                }
            }
        }
        for segment_id in 0..MAX_SEGMENTS as usize {
            let qindex = clamp(seg_qindex_plus_delta[segment_id], 0, MAXQ);
            let q = compute_rd_thresh_factor(bit_depth, dc_quant(qindex, bit_depth));
            for bsize in 0..BLOCK_SIZES_ALL as usize {
                let t = q * i32::from(RD_THRESH_BLOCK_SIZE_FACTOR[bsize]);
                let thresh_max = i32::MAX / t;
                let row = &mut threshes[segment_id][bsize];
                for i in 0..num_modes_count {
                    let mode_index = if use_nonrd_pick_mode {
                        mode_indices[i] as usize
                    } else {
                        i
                    };
                    let tm = thresh_mult[mode_index];
                    row[mode_index] = if tm < thresh_max {
                        tm * t / 4
                    } else {
                        i32::MAX
                    };
                }
            }
        }
    }

    pub(crate) fn fill_coeff_costs(
        coeff_costs: &mut CoeffCosts,
        fc: &FRAME_CONTEXT,
        num_planes: i32,
        mut cost_tokens: impl FnMut(&mut [i32], &[aom_cdf_prob]),
    ) {
        let nplanes = (num_planes.min(PLANE_TYPES as i32)) as usize;
        for eob_multi_size in 0..7usize {
            for plane in 0..nplanes {
                let pcost = &mut coeff_costs.eob_costs[eob_multi_size][plane];
                for ctx in 0..2usize {
                    let pcdf: &[aom_cdf_prob] = match eob_multi_size {
                        0 => &fc.eob_flag_cdf16[plane][ctx],
                        1 => &fc.eob_flag_cdf32[plane][ctx],
                        2 => &fc.eob_flag_cdf64[plane][ctx],
                        3 => &fc.eob_flag_cdf128[plane][ctx],
                        4 => &fc.eob_flag_cdf256[plane][ctx],
                        5 => &fc.eob_flag_cdf512[plane][ctx],
                        _ => &fc.eob_flag_cdf1024[plane][ctx],
                    };
                    cost_tokens(&mut pcost.eob_cost[ctx], pcdf);
                }
            }
        }
        for tx_size in 0..TX_SIZES as usize {
            for plane in 0..nplanes {
                let pcost = &mut coeff_costs.coeff_costs[tx_size][plane];
                for ctx in 0..TXB_SKIP_CONTEXTS as usize {
                    cost_tokens(
                        &mut pcost.txb_skip_cost[ctx],
                        &fc.txb_skip_cdf[tx_size][ctx],
                    );
                }
                for ctx in 0..SIG_COEF_CONTEXTS_EOB as usize {
                    cost_tokens(
                        &mut pcost.base_eob_cost[ctx],
                        &fc.coeff_base_eob_cdf[tx_size][plane][ctx],
                    );
                }
                for ctx in 0..SIG_COEF_CONTEXTS as usize {
                    cost_tokens(
                        &mut pcost.base_cost[ctx],
                        &fc.coeff_base_cdf[tx_size][plane][ctx],
                    );
                }
                for ctx in 0..SIG_COEF_CONTEXTS as usize {
                    let bc = &mut pcost.base_cost[ctx];
                    bc[4] = 0;
                    bc[5] = bc[1] + (1 << AV1_PROB_COST_SHIFT) - bc[0];
                    bc[6] = bc[2] - bc[1];
                    bc[7] = bc[3] - bc[2];
                }
                for ctx in 0..EOB_COEF_CONTEXTS as usize {
                    cost_tokens(
                        &mut pcost.eob_extra_cost[ctx],
                        &fc.eob_extra_cdf[tx_size][plane][ctx],
                    );
                }
                for ctx in 0..DC_SIGN_CONTEXTS as usize {
                    cost_tokens(&mut pcost.dc_sign_cost[ctx], &fc.dc_sign_cdf[plane][ctx]);
                }
                let br_tx_size = tx_size.min(TX_32X32 as usize);
                for ctx in 0..LEVEL_CONTEXTS as usize {
                    let mut br_rate = [0i32; 4];
                    cost_tokens(&mut br_rate, &fc.coeff_br_cdf[br_tx_size][plane][ctx]);
                    let mut prev_cost = 0i32;
                    let mut i = 0usize;
                    while i < COEFF_BASE_RANGE as usize {
                        for j in 0..(BR_CDF_SIZE as usize - 1) {
                            pcost.lps_cost[ctx][i + j] = prev_cost + br_rate[j];
                        }
                        prev_cost += br_rate[BR_CDF_SIZE as usize - 1];
                        i += BR_CDF_SIZE as usize - 1;
                    }
                    pcost.lps_cost[ctx][i] = prev_cost;
                }
                for ctx in 0..LEVEL_CONTEXTS as usize {
                    let lps = &mut pcost.lps_cost[ctx];
                    let off = (COEFF_BASE_RANGE + 1) as usize;
                    lps[off] = lps[0];
                    for i in 1..=(COEFF_BASE_RANGE as usize) {
                        lps[i + off] = lps[i] - lps[i - 1];
                    }
                }
            }
        }
    }

    #[inline]
    pub(crate) fn unify_cost_update_levels(
        cost_upd_freq: CostUpdateFreq,
        mv_lvl: INTERNAL_COST_UPDATE_TYPE,
        coeff_lvl: INTERNAL_COST_UPDATE_TYPE,
        mode_lvl: INTERNAL_COST_UPDATE_TYPE,
        dv_lvl: INTERNAL_COST_UPDATE_TYPE,
    ) -> (
        INTERNAL_COST_UPDATE_TYPE,
        INTERNAL_COST_UPDATE_TYPE,
        INTERNAL_COST_UPDATE_TYPE,
        INTERNAL_COST_UPDATE_TYPE,
    ) {
        let pick =
            |cur: INTERNAL_COST_UPDATE_TYPE, freq: COST_UPDATE_TYPE| -> INTERNAL_COST_UPDATE_TYPE {
                let mapped = MAP_COST_UPD_TO_INTERNAL[freq as usize];
                if (cur as u32) < (mapped as u32) {
                    cur
                } else {
                    mapped
                }
            };
        (
            pick(mv_lvl, cost_upd_freq.mv),
            pick(coeff_lvl, cost_upd_freq.coeff),
            pick(mode_lvl, cost_upd_freq.mode),
            pick(dv_lvl, cost_upd_freq.dv),
        )
    }

    #[inline]
    pub(crate) fn is_frame_level_cost_upd_freq_set(
        is_intra_only: bool,
        frame_number: u32,
        cost_upd_level: INTERNAL_COST_UPDATE_TYPE,
        use_nonrd_pick_mode: i32,
        frames_since_key: i32,
    ) -> bool {
        let fill_costs = is_intra_only
            || if use_nonrd_pick_mode != 0 {
                frames_since_key < 2
            } else {
                (frame_number & 0x7) == 1
            };
        (use_nonrd_pick_mode == 0 && cost_upd_level as u32 != INTERNAL_COST_UPD_OFF as u32)
            || cost_upd_level as u32 == INTERNAL_COST_UPD_TILE as u32
            || fill_costs
    }

    pub(crate) struct ForceModeCostUpdateInput {
        pub frame_level_mode_cost_update: bool,
        pub cdf_update_mode: u8,
        pub frames_since_last_update: i32,
        pub number_spatial_layers: i32,
        pub number_temporal_layers: i32,
        pub temporal_layer_id: i32,
        pub is_intra_only: bool,
        pub frame_resize_pending: bool,
        pub high_source_sad: i32,
        pub frames_since_key: i32,
        pub counter_encode_maxq_scene_change: i32,
        pub frame_number: u32,
    }

    #[inline]
    pub(crate) fn should_force_mode_cost_update(input: &ForceModeCostUpdateInput) -> bool {
        if !input.frame_level_mode_cost_update {
            return false;
        }
        if input.cdf_update_mode == 2 {
            return input.frames_since_last_update == 1;
        } else if input.cdf_update_mode == 1 {
            if input.number_spatial_layers == 1 && input.number_temporal_layers == 1 {
                return input.is_intra_only
                    || input.frame_resize_pending
                    || input.high_source_sad != 0
                    || input.frames_since_key < 10
                    || input.counter_encode_maxq_scene_change < 10
                    || (input.frame_number % 8) == 0;
            } else if input.number_temporal_layers > 1 {
                return input.temporal_layer_id != input.number_temporal_layers - 1;
            }
        }
        false
    }

    #[inline]
    pub(crate) fn model_rd_norm(xsq_q10: i32) -> (i32, i32) {
        let tmp = (xsq_q10 >> 2) + 8;
        let k = get_msb(tmp as u32) as i32 - 3;
        let xq = ((k << 3) + ((tmp >> k) & 0x7)) as usize;
        let one_q10 = 1 << 10;
        let a_q10 = ((xsq_q10 - XSQ_IQ_Q10[xq]) << 10) >> (2 + k);
        let b_q10 = one_q10 - a_q10;
        let r_q10 = (RATE_TAB_Q10[xq] * b_q10 + RATE_TAB_Q10[xq + 1] * a_q10) >> 10;
        let d_q10 = (DIST_TAB_Q10[xq] * b_q10 + DIST_TAB_Q10[xq + 1] * a_q10) >> 10;
        (r_q10, d_q10)
    }

    #[inline]
    pub(crate) fn model_rd_from_var_lapndz(var: i64, n_log2: u32, qstep: u32) -> (i32, i64) {
        if var == 0 {
            return (0, 0);
        }
        const MAX_XSQ_Q10: u64 = 245727;
        let xsq_q10_64 = ((u64::from(qstep).wrapping_mul(u64::from(qstep))
            << n_log2.wrapping_add(10))
        .wrapping_add((var >> 1) as u64))
        .wrapping_div(var as u64);
        let xsq_q10 = xsq_q10_64.min(MAX_XSQ_Q10) as i32;
        let (r_q10, d_q10) = model_rd_norm(xsq_q10);
        let rate = ((r_q10 << n_log2) + ((1 << (10 - 9)) >> 1)) >> (10 - 9);
        let dist = (var * i64::from(d_q10) + 512) >> 10;
        (rate, dist)
    }

    #[inline]
    pub(crate) fn interp_cubic(p: &[f64; 4], x: f64) -> f64 {
        p[1] + 0.5f64
            * x
            * (p[2] - p[0]
                + x * (2.0f64 * p[0] - 5.0f64 * p[1] + 4.0f64 * p[2] - p[3]
                    + x * (3.0f64 * (p[1] - p[2]) + p[3] - p[0])))
    }

    #[inline]
    pub(crate) fn interp_cubic_rate_dist(p1: &[f64; 4], p2: &[f64; 4], x: f64) -> [f64; 2] {
        [interp_cubic(p1, x), interp_cubic(p2, x)]
    }

    #[inline]
    pub(crate) fn sse_norm_curvfit_model_cat_lookup(sse_norm: f64) -> i32 {
        i32::from(sse_norm > 16.0f64)
    }

    #[inline]
    pub(crate) fn curvfit_lookup_coords(
        bsize: BLOCK_SIZE,
        sse_norm: f64,
        mut xqr: f64,
    ) -> (usize, usize, usize, f64) {
        let x_start = -15.5f64;
        let x_end = 16.5f64;
        let x_step = 0.5f64;
        let epsilon = 1e-6f64;
        let rcat = BSIZE_CURVFIT_MODEL_CAT_LOOKUP[bsize as usize] as usize;
        let dcat = sse_norm_curvfit_model_cat_lookup(sse_norm) as usize;
        if !(xqr > x_start + x_step + epsilon) {
            xqr = x_start + x_step + epsilon;
        }
        if !(xqr < x_end - x_step - epsilon) {
            xqr = x_end - x_step - epsilon;
        }
        let x = (xqr - x_start) / x_step;
        let xi = x.floor() as i32;
        let xo = x - xi as f64;
        c_assert!(
            xi > 0,
            c"xi > 0",
            c"upstream/aom/av1/encoder/rd.c",
            1086,
            c"av1_model_rd_curvfit"
        );
        (rcat, dcat, (xi - 1) as usize, xo)
    }

    #[inline]
    pub(crate) fn copy_entropy_contexts(
        dst_above: &mut [MaybeUninit<ENTROPY_CONTEXT>],
        src_above: &[MaybeUninit<ENTROPY_CONTEXT>],
        dst_left: &mut [MaybeUninit<ENTROPY_CONTEXT>],
        src_left: &[MaybeUninit<ENTROPY_CONTEXT>],
    ) {
        dst_above.copy_from_slice(src_above);
        dst_left.copy_from_slice(src_left);
    }

    #[inline]
    pub(crate) fn subpel_mv_limits(
        width_mi: i32,
        height_mi: i32,
        mi_col: i32,
        mi_row: i32,
        mi_cols: i32,
        mi_rows: i32,
    ) -> SubpelMvLimits {
        let bw = width_mi << MI_SIZE_LOG2;
        let bh = height_mi << MI_SIZE_LOG2;
        let px_to_left_edge = mi_col << MI_SIZE_LOG2;
        let px_to_right_edge = (mi_cols - mi_col) << MI_SIZE_LOG2;
        let px_to_top_edge = mi_row << MI_SIZE_LOG2;
        let px_to_bottom_edge = (mi_rows - mi_row) << MI_SIZE_LOG2;
        SubpelMvLimits {
            col_min: -((px_to_left_edge + bw + 4) * 8),
            col_max: (px_to_right_edge + 4) * 8,
            row_min: -((px_to_top_edge + bh + 4) * 8),
            row_max: (px_to_bottom_edge + 4) * 8,
        }
    }

    pub(crate) struct MvPredSummary {
        pub pred_mv0_sad: Option<i32>,
        pub pred_mv1_sad: Option<i32>,
        pub max_mv: u32,
        pub best_sad: i32,
    }

    pub(crate) fn mv_pred(
        ref_mv: MV,
        ref_mv_int: u32,
        ref_mv1: MV,
        ref_mv1_int: u32,
        mv_limits: &SubpelMvLimits,
        mut clamp_mv_fn: impl FnMut(&mut MV, &SubpelMvLimits),
        mut eval_sad: impl FnMut(i32, i32) -> i32,
    ) -> MvPredSummary {
        let mut pred_mv = [mv { row: 0, col: 0 }; 3];
        let mut num_mv_refs = 0usize;
        pred_mv[num_mv_refs] = ref_mv;
        num_mv_refs += 1;
        if ref_mv_int != ref_mv1_int {
            pred_mv[num_mv_refs] = ref_mv1;
            num_mv_refs += 1;
        }
        c_assert!(
            num_mv_refs <= pred_mv.len(),
            c"num_mv_refs <= (int)(sizeof(pred_mv) / sizeof(pred_mv[0]))",
            c"upstream/aom/av1/encoder/rd.c",
            1168,
            c"av1_mv_pred"
        );
        let mut zero_seen = false;
        let mut best_sad = i32::MAX;
        let mut max_mv = 0i32;
        let mut pred_mv0_sad = None;
        let mut pred_mv1_sad = None;
        for (i, this_mv) in pred_mv.iter_mut().enumerate().take(num_mv_refs) {
            clamp_mv_fn(this_mv, mv_limits);
            let row = i32::from(this_mv.row);
            let col = i32::from(this_mv.col);
            let fp_row = (row + 3 + i32::from(row >= 0)) >> 3;
            let fp_col = (col + 3 + i32::from(col >= 0)) >> 3;
            let abs_max = row.abs().max(col.abs()) >> 3;
            if abs_max > max_mv {
                max_mv = abs_max;
            }
            if !(fp_row == 0 && fp_col == 0 && zero_seen) {
                zero_seen |= fp_row == 0 && fp_col == 0;
                let this_sad = eval_sad(fp_row, fp_col);
                if this_sad < best_sad {
                    best_sad = this_sad;
                }
                if i == 0 {
                    pred_mv0_sad = Some(this_sad);
                } else if i == 1 {
                    pred_mv1_sad = Some(this_sad);
                }
            }
        }
        MvPredSummary {
            pred_mv0_sad,
            pred_mv1_sad,
            max_mv: max_mv as u32,
            best_sad,
        }
    }

    pub(crate) fn default_rd_speed_thresholds() -> [i32; 169] {
        let mut t = [0i32; 169];
        t[THR_NEARESTMV as usize] = 300;
        t[THR_NEARESTL2 as usize] = 300;
        t[THR_NEARESTL3 as usize] = 300;
        t[THR_NEARESTB as usize] = 300;
        t[THR_NEARESTA2 as usize] = 300;
        t[THR_NEARESTA as usize] = 300;
        t[THR_NEARESTG as usize] = 300;
        t[THR_NEWMV as usize] = 1000;
        t[THR_NEWL2 as usize] = 1000;
        t[THR_NEWL3 as usize] = 1000;
        t[THR_NEWB as usize] = 1000;
        t[THR_NEWA2 as usize] = 1100;
        t[THR_NEWA as usize] = 1000;
        t[THR_NEWG as usize] = 1000;
        t[THR_NEARMV as usize] = 1000;
        t[THR_NEARL2 as usize] = 1000;
        t[THR_NEARL3 as usize] = 1000;
        t[THR_NEARB as usize] = 1000;
        t[THR_NEARA2 as usize] = 1000;
        t[THR_NEARA as usize] = 1000;
        t[THR_NEARG as usize] = 1000;
        t[THR_GLOBALMV as usize] = 2200;
        t[THR_GLOBALL2 as usize] = 2000;
        t[THR_GLOBALL3 as usize] = 2000;
        t[THR_GLOBALB as usize] = 2400;
        t[THR_GLOBALA2 as usize] = 2000;
        t[THR_GLOBALG as usize] = 2000;
        t[THR_GLOBALA as usize] = 2400;
        t[THR_COMP_NEAREST_NEARESTLA as usize] = 1100;
        t[THR_COMP_NEAREST_NEARESTL2A as usize] = 1000;
        t[THR_COMP_NEAREST_NEARESTL3A as usize] = 800;
        t[THR_COMP_NEAREST_NEARESTGA as usize] = 900;
        t[THR_COMP_NEAREST_NEARESTLB as usize] = 1000;
        t[THR_COMP_NEAREST_NEARESTL2B as usize] = 1000;
        t[THR_COMP_NEAREST_NEARESTL3B as usize] = 1000;
        t[THR_COMP_NEAREST_NEARESTGB as usize] = 1000;
        t[THR_COMP_NEAREST_NEARESTLA2 as usize] = 1000;
        t[THR_COMP_NEAREST_NEARESTL2A2 as usize] = 1000;
        t[THR_COMP_NEAREST_NEARESTL3A2 as usize] = 1000;
        t[THR_COMP_NEAREST_NEARESTGA2 as usize] = 1000;
        t[THR_COMP_NEAREST_NEARESTLL2 as usize] = 2000;
        t[THR_COMP_NEAREST_NEARESTLL3 as usize] = 2000;
        t[THR_COMP_NEAREST_NEARESTLG as usize] = 2000;
        t[THR_COMP_NEAREST_NEARESTBA as usize] = 2000;
        t[THR_COMP_NEAR_NEARLA as usize] = 1200;
        t[THR_COMP_NEAREST_NEWLA as usize] = 1500;
        t[THR_COMP_NEW_NEARESTLA as usize] = 1500;
        t[THR_COMP_NEAR_NEWLA as usize] = 1530;
        t[THR_COMP_NEW_NEARLA as usize] = 1870;
        t[THR_COMP_NEW_NEWLA as usize] = 2400;
        t[THR_COMP_GLOBAL_GLOBALLA as usize] = 2750;
        t[THR_COMP_NEAR_NEARL2A as usize] = 1200;
        t[THR_COMP_NEAREST_NEWL2A as usize] = 1500;
        t[THR_COMP_NEW_NEARESTL2A as usize] = 1500;
        t[THR_COMP_NEAR_NEWL2A as usize] = 1870;
        t[THR_COMP_NEW_NEARL2A as usize] = 1700;
        t[THR_COMP_NEW_NEWL2A as usize] = 1800;
        t[THR_COMP_GLOBAL_GLOBALL2A as usize] = 2500;
        t[THR_COMP_NEAR_NEARL3A as usize] = 1200;
        t[THR_COMP_NEAREST_NEWL3A as usize] = 1500;
        t[THR_COMP_NEW_NEARESTL3A as usize] = 1500;
        t[THR_COMP_NEAR_NEWL3A as usize] = 1700;
        t[THR_COMP_NEW_NEARL3A as usize] = 1700;
        t[THR_COMP_NEW_NEWL3A as usize] = 2000;
        t[THR_COMP_GLOBAL_GLOBALL3A as usize] = 3000;
        t[THR_COMP_NEAR_NEARGA as usize] = 1320;
        t[THR_COMP_NEAREST_NEWGA as usize] = 1500;
        t[THR_COMP_NEW_NEARESTGA as usize] = 1500;
        t[THR_COMP_NEAR_NEWGA as usize] = 2040;
        t[THR_COMP_NEW_NEARGA as usize] = 1700;
        t[THR_COMP_NEW_NEWGA as usize] = 2000;
        t[THR_COMP_GLOBAL_GLOBALGA as usize] = 2250;
        t[THR_COMP_NEAR_NEARLB as usize] = 1200;
        t[THR_COMP_NEAREST_NEWLB as usize] = 1500;
        t[THR_COMP_NEW_NEARESTLB as usize] = 1500;
        t[THR_COMP_NEAR_NEWLB as usize] = 1360;
        t[THR_COMP_NEW_NEARLB as usize] = 1700;
        t[THR_COMP_NEW_NEWLB as usize] = 2400;
        t[THR_COMP_GLOBAL_GLOBALLB as usize] = 2250;
        t[THR_COMP_NEAR_NEARL2B as usize] = 1200;
        t[THR_COMP_NEAREST_NEWL2B as usize] = 1500;
        t[THR_COMP_NEW_NEARESTL2B as usize] = 1500;
        t[THR_COMP_NEAR_NEWL2B as usize] = 1700;
        t[THR_COMP_NEW_NEARL2B as usize] = 1700;
        t[THR_COMP_NEW_NEWL2B as usize] = 2000;
        t[THR_COMP_GLOBAL_GLOBALL2B as usize] = 2500;
        t[THR_COMP_NEAR_NEARL3B as usize] = 1200;
        t[THR_COMP_NEAREST_NEWL3B as usize] = 1500;
        t[THR_COMP_NEW_NEARESTL3B as usize] = 1500;
        t[THR_COMP_NEAR_NEWL3B as usize] = 1870;
        t[THR_COMP_NEW_NEARL3B as usize] = 1700;
        t[THR_COMP_NEW_NEWL3B as usize] = 2000;
        t[THR_COMP_GLOBAL_GLOBALL3B as usize] = 2500;
        t[THR_COMP_NEAR_NEARGB as usize] = 1200;
        t[THR_COMP_NEAREST_NEWGB as usize] = 1500;
        t[THR_COMP_NEW_NEARESTGB as usize] = 1500;
        t[THR_COMP_NEAR_NEWGB as usize] = 1700;
        t[THR_COMP_NEW_NEARGB as usize] = 1700;
        t[THR_COMP_NEW_NEWGB as usize] = 2000;
        t[THR_COMP_GLOBAL_GLOBALGB as usize] = 2500;
        t[THR_COMP_NEAR_NEARLA2 as usize] = 1200;
        t[THR_COMP_NEAREST_NEWLA2 as usize] = 1800;
        t[THR_COMP_NEW_NEARESTLA2 as usize] = 1500;
        t[THR_COMP_NEAR_NEWLA2 as usize] = 1700;
        t[THR_COMP_NEW_NEARLA2 as usize] = 1700;
        t[THR_COMP_NEW_NEWLA2 as usize] = 2000;
        t[THR_COMP_GLOBAL_GLOBALLA2 as usize] = 2500;
        t[THR_COMP_NEAR_NEARL2A2 as usize] = 1200;
        t[THR_COMP_NEAREST_NEWL2A2 as usize] = 1500;
        t[THR_COMP_NEW_NEARESTL2A2 as usize] = 1500;
        t[THR_COMP_NEAR_NEWL2A2 as usize] = 1700;
        t[THR_COMP_NEW_NEARL2A2 as usize] = 1700;
        t[THR_COMP_NEW_NEWL2A2 as usize] = 2000;
        t[THR_COMP_GLOBAL_GLOBALL2A2 as usize] = 2500;
        t[THR_COMP_NEAR_NEARL3A2 as usize] = 1440;
        t[THR_COMP_NEAREST_NEWL3A2 as usize] = 1500;
        t[THR_COMP_NEW_NEARESTL3A2 as usize] = 1500;
        t[THR_COMP_NEAR_NEWL3A2 as usize] = 1700;
        t[THR_COMP_NEW_NEARL3A2 as usize] = 1700;
        t[THR_COMP_NEW_NEWL3A2 as usize] = 2000;
        t[THR_COMP_GLOBAL_GLOBALL3A2 as usize] = 2500;
        t[THR_COMP_NEAR_NEARGA2 as usize] = 1200;
        t[THR_COMP_NEAREST_NEWGA2 as usize] = 1500;
        t[THR_COMP_NEW_NEARESTGA2 as usize] = 1500;
        t[THR_COMP_NEAR_NEWGA2 as usize] = 1700;
        t[THR_COMP_NEW_NEARGA2 as usize] = 1700;
        t[THR_COMP_NEW_NEWGA2 as usize] = 2000;
        t[THR_COMP_GLOBAL_GLOBALGA2 as usize] = 2750;
        t[THR_COMP_NEAR_NEARLL2 as usize] = 1600;
        t[THR_COMP_NEAREST_NEWLL2 as usize] = 2000;
        t[THR_COMP_NEW_NEARESTLL2 as usize] = 2000;
        t[THR_COMP_NEAR_NEWLL2 as usize] = 2640;
        t[THR_COMP_NEW_NEARLL2 as usize] = 2200;
        t[THR_COMP_NEW_NEWLL2 as usize] = 2400;
        t[THR_COMP_GLOBAL_GLOBALLL2 as usize] = 3200;
        t[THR_COMP_NEAR_NEARLL3 as usize] = 1600;
        t[THR_COMP_NEAREST_NEWLL3 as usize] = 2000;
        t[THR_COMP_NEW_NEARESTLL3 as usize] = 1800;
        t[THR_COMP_NEAR_NEWLL3 as usize] = 2200;
        t[THR_COMP_NEW_NEARLL3 as usize] = 2200;
        t[THR_COMP_NEW_NEWLL3 as usize] = 2400;
        t[THR_COMP_GLOBAL_GLOBALLL3 as usize] = 3200;
        t[THR_COMP_NEAR_NEARLG as usize] = 1760;
        t[THR_COMP_NEAREST_NEWLG as usize] = 2400;
        t[THR_COMP_NEW_NEARESTLG as usize] = 2000;
        t[THR_COMP_NEAR_NEWLG as usize] = 1760;
        t[THR_COMP_NEW_NEARLG as usize] = 2640;
        t[THR_COMP_NEW_NEWLG as usize] = 2400;
        t[THR_COMP_GLOBAL_GLOBALLG as usize] = 3200;
        t[THR_COMP_NEAR_NEARBA as usize] = 1600;
        t[THR_COMP_NEAREST_NEWBA as usize] = 2000;
        t[THR_COMP_NEW_NEARESTBA as usize] = 2000;
        t[THR_COMP_NEAR_NEWBA as usize] = 2200;
        t[THR_COMP_NEW_NEARBA as usize] = 1980;
        t[THR_COMP_NEW_NEWBA as usize] = 2640;
        t[THR_COMP_GLOBAL_GLOBALBA as usize] = 3200;
        t[THR_DC as usize] = 1000;
        t[THR_PAETH as usize] = 1000;
        t[THR_SMOOTH as usize] = 2200;
        t[THR_SMOOTH_V as usize] = 2000;
        t[THR_SMOOTH_H as usize] = 2000;
        t[THR_H_PRED as usize] = 2000;
        t[THR_V_PRED as usize] = 1800;
        t[THR_D135_PRED as usize] = 2500;
        t[THR_D203_PRED as usize] = 2000;
        t[THR_D157_PRED as usize] = 2500;
        t[THR_D67_PRED as usize] = 2000;
        t[THR_D113_PRED as usize] = 2500;
        t[THR_D45_PRED as usize] = 2500;
        t
    }

    #[inline]
    pub(crate) fn update_thr_fact(
        factor_buf: &mut [[i32; 169]],
        best_mode_index: THR_MODES,
        mode_start: THR_MODES,
        mode_end: THR_MODES,
        min_size: BLOCK_SIZE,
        max_size: BLOCK_SIZE,
        max_rd_thresh_factor: i32,
    ) {
        let mut mode = mode_start;
        while (mode as i32) < (mode_end as i32) {
            let mut bs = min_size;
            while (bs as i32) <= (max_size as i32) {
                let fact = &mut factor_buf[bs as usize][mode as usize];
                if mode as i32 == best_mode_index as i32 {
                    *fact -= *fact >> RD_THRESH_LOG_DEC_FACTOR;
                } else {
                    *fact = (*fact + 1).min(max_rd_thresh_factor);
                }
                bs += 1;
            }
            mode = mode.wrapping_add(1);
        }
    }

    #[inline]
    pub(crate) fn rd_thresh_size_bounds(
        sb_size: BLOCK_SIZE,
        bsize: BLOCK_SIZE,
    ) -> (BLOCK_SIZE, BLOCK_SIZE) {
        if (bsize as i32) > (sb_size as i32) {
            (bsize, bsize)
        } else {
            let min_size = (bsize as i32 - 2).max(BLOCK_4X4 as i32) as BLOCK_SIZE;
            let max_size = (bsize as i32 + 2).min(sb_size as i32) as BLOCK_SIZE;
            (min_size, max_size)
        }
    }

    pub(crate) fn update_rd_thresh_fact(
        factor_buf: &mut [[i32; 169]],
        sb_size: BLOCK_SIZE,
        use_adaptive_rd_thresh: i32,
        bsize: BLOCK_SIZE,
        best_mode_index: THR_MODES,
        inter_mode_start: THR_MODES,
        inter_mode_end: THR_MODES,
        intra_mode_start: THR_MODES,
        intra_mode_end: THR_MODES,
    ) {
        c_assert!(
            use_adaptive_rd_thresh > 0,
            c"use_adaptive_rd_thresh > 0",
            c"upstream/aom/av1/encoder/rd.c",
            1478,
            c"av1_update_rd_thresh_fact"
        );
        let max_rd_thresh_factor = use_adaptive_rd_thresh * RD_THRESH_MAX_FACT;
        let (min_size, max_size) = rd_thresh_size_bounds(sb_size, bsize);
        update_thr_fact(
            factor_buf,
            best_mode_index,
            inter_mode_start,
            inter_mode_end,
            min_size,
            max_size,
            max_rd_thresh_factor,
        );
        update_thr_fact(
            factor_buf,
            best_mode_index,
            intra_mode_start,
            intra_mode_end,
            min_size,
            max_size,
            max_rd_thresh_factor,
        );
    }

    #[inline]
    pub(crate) fn get_intra_cost_penalty(bit_depth: aom_bit_depth_t, q: i32) -> i32 {
        match bit_depth as u32 {
            8 => 20 * q,
            10 => 5 * q,
            12 => (5 * q + ((1 << 2) >> 1)) >> 2,
            _ => {
                c_assert!(
                    false,
                    c"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10 or AOM_BITS_12\"",
                    c"upstream/aom/av1/encoder/rd.c",
                    1507,
                    c"av1_get_intra_cost_penalty"
                );
                -1
            }
        }
    }

    #[inline]
    pub(crate) fn calculate_rd_cost(mult: i32, rate: i32, dist: i64) -> i64 {
        c_assert!(
            mult >= 0,
            c"mult >= 0",
            c"upstream/aom/av1/encoder/rd.h",
            220,
            c"av1_calculate_rd_cost"
        );
        if rate >= 0 {
            return ((i64::from(rate) * i64::from(mult) + ((1 << 9) >> 1) as i64) >> 9)
                + dist * (1 << RDDIV_BITS) as i64;
        }
        dist * (1 << RDDIV_BITS) as i64
            - ((i64::from(-rate) * i64::from(mult) + ((1 << 9) >> 1) as i64) >> 9)
    }

    #[inline]
    pub(crate) fn init_rd_stats() -> RD_STATS {
        RD_STATS {
            rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 1,
            zero_rate: 0,
        }
    }

    #[inline]
    pub(crate) fn invalid_rd_stats() -> RD_STATS {
        RD_STATS {
            rate: i32::MAX,
            dist: i64::MAX,
            rdcost: i64::MAX,
            sse: i64::MAX,
            skip_txfm: 0,
            zero_rate: 0,
        }
    }

    #[inline]
    pub(crate) fn merge_rd_stats(dst: &mut RD_STATS, src: &RD_STATS) {
        if dst.rate == i32::MAX || src.rate == i32::MAX {
            *dst = invalid_rd_stats();
            return;
        }
        dst.rate = (i64::from(dst.rate) + i64::from(src.rate)).min(i32::MAX as i64) as i32;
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
    pub(crate) fn rd_cost_update(mult: i32, rd_cost: &mut RD_STATS) {
        if rd_cost.rate < i32::MAX && rd_cost.dist < i64::MAX && rd_cost.rdcost < i64::MAX {
            rd_cost.rdcost = calculate_rd_cost(mult, rd_cost.rate, rd_cost.dist);
        } else {
            *rd_cost = invalid_rd_stats();
        }
    }

    #[inline]
    pub(crate) fn select_rd_opt_coeff_thresh(
        coeff_opt_thresholds: &[[u32; 2]; 3],
        enable_winner_mode_for_coeff_opt: i32,
        is_winner_mode: i32,
    ) -> [u32; 2] {
        let idx = if enable_winner_mode_for_coeff_opt == 0 {
            DEFAULT_EVAL as usize
        } else if is_winner_mode != 0 {
            WINNER_MODE_EVAL as usize
        } else {
            MODE_EVAL as usize
        };
        coeff_opt_thresholds[idx]
    }

    #[inline]
    pub(crate) fn rd_less_than_thresh(best_rd: i64, thresh: i64, thresh_fact: i32) -> i32 {
        i32::from(
            best_rd < ((thresh * i64::from(thresh_fact)) >> 5) || thresh == i64::from(i32::MAX),
        )
    }

    #[inline]
    pub(crate) fn adaptive_rdmult_params(
        beta: f64,
        gfu_boost: i32,
        layer_depth: i32,
    ) -> (i32, i32) {
        c_assert!(
            beta > 0.0f64,
            c"beta > 0.0",
            SOURCE_FILE,
            509,
            c"av1_get_adaptive_rdmult"
        );
        ((gfu_boost / 100).min(15), layer_depth.min(6))
    }

    #[inline]
    pub(crate) fn mv_cost_selection(integer_mv: i32, usehp: i32) -> (bool, MvSubpelPrecision) {
        if integer_mv != 0 {
            (false, MV_SUBPEL_NONE as MvSubpelPrecision)
        } else if usehp != 0 {
            (true, usehp as MvSubpelPrecision)
        } else {
            (false, usehp as MvSubpelPrecision)
        }
    }

    #[inline]
    pub(crate) fn entropy_context_lens(plane_bsize: BLOCK_SIZE) -> (usize, usize) {
        c_assert!(
            (plane_bsize as i32) < BLOCK_SIZES_ALL as i32,
            c"plane_bsize < BLOCK_SIZES_ALL",
            SOURCE_FILE,
            1110,
            c"av1_get_entropy_contexts"
        );
        (
            mi_size_wide[plane_bsize as usize] as usize,
            mi_size_high[plane_bsize as usize] as usize,
        )
    }

    #[inline]
    pub(crate) fn assert_scaled_ref_frame(ref_frame: i32) -> usize {
        c_assert!(
            ref_frame >= LAST_FRAME as i32 && ref_frame <= ALTREF_FRAME as i32,
            c"ref_frame >= LAST_FRAME && ref_frame <= ALTREF_FRAME",
            SOURCE_FILE,
            1231,
            c"av1_get_scaled_ref_frame"
        );
        (ref_frame - 1) as usize
    }

    #[inline]
    pub(crate) fn switchable_rate(
        mode_costs: &ModeCosts,
        interp_filter: InterpFilter,
        dual_filter: i32,
        interp_filters: int_interpfilters,
        mut pred_ctx: impl FnMut(i32) -> i32,
    ) -> i32 {
        if interp_filter as i32 != SWITCHABLE as i32 {
            return 0;
        }
        let mut cost = 0i32;
        let dirs = if dual_filter != 0 { 2 } else { 1 };
        for dir in 0..dirs {
            let ctx = pred_ctx(dir) as usize;
            let filter = av1_extract_interp_filter(interp_filters, dir) as usize;
            cost += mode_costs.switchable_interp_costs[ctx][filter];
        }
        SWITCHABLE_INTERP_RATE_FACTOR * cost
    }

    #[inline]
    pub(crate) fn init_pred_block_bufs(
        dst: &mut [buf_2d; 3],
        y_buf: *mut u8,
        u_buf: *mut u8,
        v_buf: *mut u8,
        y_stride: i32,
        uv_stride: i32,
    ) {
        dst[0].buf = y_buf;
        dst[0].stride = y_stride;
        dst[1].buf = u_buf;
        dst[2].buf = v_buf;
        dst[2].stride = uv_stride;
        dst[1].stride = uv_stride;
    }

    #[inline]
    pub(crate) fn rd_consts_update_flags(
        cost_upd_freq: CostUpdateFreq,
        sf: &mut SPEED_FEATURES,
        is_intra_only: bool,
        frame_number: u32,
        frames_since_key: i32,
        cdf_update_mode: u8,
        frames_since_last_update: i32,
        number_spatial_layers: i32,
        number_temporal_layers: i32,
        temporal_layer_id: i32,
        high_source_sad: i32,
        read_scene_and_resize: impl FnOnce() -> (i32, bool),
    ) -> (bool, bool, bool) {
        let (mv_lvl, coeff_lvl, mode_lvl, dv_lvl) = unify_cost_update_levels(
            cost_upd_freq,
            sf.inter_sf.mv_cost_upd_level,
            sf.inter_sf.coeff_cost_upd_level,
            sf.inter_sf.mode_cost_upd_level,
            sf.intra_sf.dv_cost_upd_level,
        );
        sf.inter_sf.mv_cost_upd_level = mv_lvl;
        sf.inter_sf.coeff_cost_upd_level = coeff_lvl;
        sf.inter_sf.mode_cost_upd_level = mode_lvl;
        sf.intra_sf.dv_cost_upd_level = dv_lvl;
        let nonrd = sf.rt_sf.use_nonrd_pick_mode;
        let do_mv = is_frame_level_cost_upd_freq_set(
            is_intra_only,
            frame_number,
            mv_lvl,
            nonrd,
            frames_since_key,
        );
        let do_coeff = is_frame_level_cost_upd_freq_set(
            is_intra_only,
            frame_number,
            coeff_lvl,
            nonrd,
            frames_since_key,
        );
        let force_mode = if sf.rt_sf.frame_level_mode_cost_update {
            let (counter_scene_change, frame_resize_pending) = if cdf_update_mode == 1
                && number_spatial_layers == 1
                && number_temporal_layers == 1
            {
                read_scene_and_resize()
            } else {
                (0, false)
            };
            should_force_mode_cost_update(&ForceModeCostUpdateInput {
                frame_level_mode_cost_update: true,
                cdf_update_mode,
                frames_since_last_update,
                number_spatial_layers,
                number_temporal_layers,
                temporal_layer_id,
                is_intra_only,
                frame_resize_pending,
                high_source_sad,
                frames_since_key,
                counter_encode_maxq_scene_change: counter_scene_change,
                frame_number,
            })
        } else {
            false
        };
        let do_mode = force_mode
            || is_frame_level_cost_upd_freq_set(
                is_intra_only,
                frame_number,
                mode_lvl,
                nonrd,
                frames_since_key,
            );
        (do_mv, do_coeff, do_mode)
    }

    #[inline]
    pub(crate) fn check_dv_costs_alloc(
        setjmp: i32,
        ok: bool,
    ) -> Option<(&'static CStr, Option<i32>)> {
        c_assert!(
            setjmp != 0,
            c"((cm)->error)->setjmp",
            SOURCE_FILE,
            848,
            c"av1_initialize_rd_consts"
        );
        (!ok).then_some(if cfg!(debug_assertions) {
            (
                c"Failed to allocate cpi->td.dv_costs_alloc at %s:%d",
                Some(848),
            )
        } else {
            (c"Failed to allocate cpi->td.dv_costs_alloc", None)
        })
    }

    #[inline]
    pub(crate) fn init_rd_consts_state(
        muts: (&mut RD_OPT, &mut SPEED_FEATURES, &mut i32),
        refs: (
            &AV1EncoderConfig,
            &RATE_CONTROL,
            &SVC,
            &CommonQuantParams,
            &CurrentFrame,
        ),
        cfg: (aom_bit_depth_t, FRAME_UPDATE_TYPE, i32, i32, i32, bool, i32),
        mut get_seg_q: impl FnMut(i32, i32) -> i32,
        mut dc_qtx: impl FnMut(i32, aom_bit_depth_t) -> i32,
        read_scene_and_resize: impl FnOnce() -> (i32, bool),
    ) -> (bool, bool, bool) {
        let ((rd, sf, errorperbit), (oxcf, rc, svc, qp, cf)) = (muts, refs);
        let (bd, ut, ld, gb, sc, is_intra_only, frames_since_last_update) = cfg;
        let q0 = qp.base_qindex + qp.y_dc_delta_q;
        let base_rd = compute_rd_mult_based_on_qindex(
            bd,
            ut,
            q0,
            oxcf.tune_cfg.tuning,
            oxcf.mode,
            dc_qtx(q0, bd),
        );
        let rdmult = compute_rd_mult(
            base_rd,
            ld,
            gb,
            cf.frame_type,
            oxcf.q_cfg.use_fixed_qp_offsets,
            sc,
        );
        rd.RDMULT = rdmult;
        *errorperbit = error_per_bit(rdmult);
        let mut seg_q = [0i32; MAX_SEGMENTS as usize];
        for (i, slot) in seg_q.iter_mut().enumerate() {
            *slot = get_seg_q(i as i32, qp.base_qindex) + qp.y_dc_delta_q;
        }
        set_block_thresholds(
            sf.rt_sf.use_nonrd_pick_mode != 0,
            bd,
            &seg_q,
            &rd.thresh_mult,
            &mut rd.threshes,
            dc_qtx,
        );
        rd_consts_update_flags(
            oxcf.cost_upd_freq,
            sf,
            is_intra_only,
            cf.frame_number,
            rc.frames_since_key,
            oxcf.algo_cfg.cdf_update_mode,
            frames_since_last_update,
            svc.number_spatial_layers,
            svc.number_temporal_layers,
            svc.temporal_layer_id,
            rc.high_source_sad,
            read_scene_and_resize,
        )
    }

    #[inline]
    pub(crate) fn mv_pred_core(
        dims: (u8, u8, i32, i32, i32, i32),
        mvs: (MV, u32, MV, u32),
        clamp: impl FnMut(&mut MV, &SubpelMvLimits),
        eval_sad: impl FnMut(i32, i32) -> i32,
    ) -> MvPredSummary {
        let limits = subpel_mv_limits(
            i32::from(dims.0),
            i32::from(dims.1),
            dims.2,
            dims.3,
            dims.4,
            dims.5,
        );
        mv_pred(mvs.0, mvs.1, mvs.2, mvs.3, &limits, clamp, eval_sad)
    }

    #[inline]
    pub(crate) fn setup_pred_block_core(
        ss: [(i32, i32); 3],
        dst: &mut [buf_2d; 3],
        bufs: (*mut u8, *mut u8, *mut u8, i32, i32),
        crops: ((i32, i32), (i32, i32)),
        num_planes: usize,
        mut setup_plane: impl FnMut(&mut buf_2d, i32, i32, bool, i32, i32),
    ) {
        init_pred_block_bufs(dst, bufs.0, bufs.1, bufs.2, bufs.3, bufs.4);
        for (i, d) in dst.iter_mut().enumerate().take(num_planes) {
            let (cw, ch) = if i != 0 { crops.1 } else { crops.0 };
            let (sx, sy) = ss[i];
            setup_plane(d, cw, ch, i != 0, sx, sy);
        }
    }
}

#[inline]
pub(crate) extern "C-unwind" fn mode_offset(mode: PREDICTION_MODE) -> i32 {
    core_impl::mode_offset(mode)
}

// SAFETY: caller guarantees `errorperbit` is valid for writes.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_set_error_per_bit(errorperbit: *mut i32, rdmult: i32) {
    *errorperbit = core_impl::error_per_bit(rdmult);
}

// SAFETY: caller guarantees `cm` is a valid `AV1_COMMON`, `mode_costs` points
// to an initialized, exclusively writable `ModeCosts`, and `fc` points to an
// initialized `FRAME_CONTEXT` not aliasing `mode_costs`.
pub unsafe extern "C-unwind" fn av1_fill_mode_rates(
    cm: *mut AV1_COMMON,
    mc: *mut ModeCosts,
    fc: *mut FRAME_CONTEXT,
) {
    let (sm, io) = (
        (*cm).current_frame.skip_mode_info.skip_mode_flag != 0,
        frame_is_intra_only(cm) != 0,
    );
    let tok = |c: &mut [i32], cdf: &[aom_cdf_prob], im: Option<&[i32]>| {
        av1_cost_tokens_from_cdf(
            c.as_mut_ptr(),
            cdf.as_ptr(),
            im.map_or(core::ptr::null(), <[i32]>::as_ptr),
        );
    };
    core_impl::fill_mode_rates(
        sm,
        io,
        &mut *mc,
        &*fc,
        |b| av1_filter_intra_allowed_bsize(cm, b) != 0,
        |b| av1_is_wedge_used(b) != 0,
        tok,
    );
}

// SAFETY: caller guarantees `mode_costs` points to an initialized, exclusively
// writable `ModeCosts` and `fc` points to an initialized `FRAME_CONTEXT`.
pub unsafe extern "C-unwind" fn av1_fill_lr_rates(
    mode_costs: *mut ModeCosts,
    fc: *mut FRAME_CONTEXT,
) {
    core_impl::fill_lr_rates(&mut *mode_costs, &*fc, |costs, cdf| {
        av1_cost_tokens_from_cdf(costs.as_mut_ptr(), cdf.as_ptr(), core::ptr::null());
    });
}

// SAFETY: `av1_convert_qindex_to_q` only reads static tables and takes no
// pointers; `OnceLock` serializes one-time initialization across threads.
pub unsafe extern "C-unwind" fn av1_init_me_luts() {
    let _ =
        ME_LUTS.get_or_init(|| core_impl::build_me_luts(|i, bd| av1_convert_qindex_to_q(i, bd)));
}

// SAFETY: `av1_dc_quant_QTX` performs a clamped static table lookup and takes
// no pointers.
pub unsafe extern "C-unwind" fn av1_compute_rd_mult_based_on_qindex(
    bit_depth: aom_bit_depth_t,
    update_type: FRAME_UPDATE_TYPE,
    qindex: i32,
    tuning: aom_tune_metric,
    mode: MODE,
) -> i32 {
    let q = i32::from(av1_dc_quant_QTX(qindex, 0, bit_depth));
    core_impl::compute_rd_mult_based_on_qindex(bit_depth, update_type, qindex, tuning, mode, q)
}

// SAFETY: delegates to `av1_compute_rd_mult_based_on_qindex`, which takes no
// pointers; `layer_depth` is in `0..7` and `boost_index` is in `0..16` when
// multi-pass stats are active.
pub unsafe extern "C-unwind" fn av1_compute_rd_mult(
    qindex: i32,
    bit_depth: aom_bit_depth_t,
    update_type: FRAME_UPDATE_TYPE,
    layer_depth: i32,
    boost_index: i32,
    frame_type: FRAME_TYPE,
    use_fixed_qp_offsets: i32,
    is_stat_consumption_stage_0: i32,
    tuning: aom_tune_metric,
    mode: MODE,
) -> i32 {
    let base = av1_compute_rd_mult_based_on_qindex(bit_depth, update_type, qindex, tuning, mode);
    core_impl::compute_rd_mult(
        base,
        layer_depth,
        boost_index,
        frame_type,
        use_fixed_qp_offsets,
        is_stat_consumption_stage_0,
    )
}

// SAFETY: `av1_dc_quant_QTX` performs a clamped static table lookup and takes
// no pointers.
pub unsafe extern "C-unwind" fn av1_get_deltaq_offset(
    bit_depth: aom_bit_depth_t,
    qindex: i32,
    beta: f64,
) -> i32 {
    core_impl::get_deltaq_offset(bit_depth, qindex, beta, |q, bd| {
        i32::from(av1_dc_quant_QTX(q, 0, bd))
    })
}

// SAFETY: pure arithmetic helper taking no pointers; signature retained for
// existing callers.
pub unsafe extern "C-unwind" fn av1_adjust_q_from_delta_q_res(
    delta_q_res: i32,
    prev_qindex: i32,
    curr_qindex: i32,
) -> i32 {
    core_impl::adjust_q_from_delta_q_res(delta_q_res, prev_qindex, curr_qindex)
}

// SAFETY: caller guarantees `cpi`, `(*cpi).ppi`, and `(*cpi).common.seq_params`
// are valid initialized pointers and `(*cpi).gf_frame_index` is in range.
pub unsafe extern "C-unwind" fn av1_get_adaptive_rdmult(cpi: *const AV1_COMP, beta: f64) -> i32 {
    let (cm, ppi, gf) = (
        &raw const (*cpi).common,
        (*cpi).ppi,
        (*cpi).gf_frame_index as usize,
    );
    let (bi, ld) = core_impl::adaptive_rdmult_params(
        beta,
        (&raw const (*ppi).p_rc.gfu_boost).read(),
        (&raw const (*ppi).gf_group.layer_depth[gf]).read(),
    );
    let (ut, ox) = (
        (&raw const (*ppi).gf_group.update_type[gf]).read(),
        &(*cpi).oxcf,
    );
    let (q, bd, ft) = (
        (*cm).quant_params.base_qindex,
        (*(*cm).seq_params).bit_depth,
        (*cm).current_frame.frame_type,
    );
    let r = av1_compute_rd_mult(
        q,
        bd,
        ut,
        ld,
        bi,
        ft,
        ox.q_cfg.use_fixed_qp_offsets,
        is_stat_consumption_stage(cpi),
        ox.tune_cfg.tuning,
        ox.mode,
    );
    (r as f64 / beta) as i32
}

// SAFETY: caller guarantees `cpi` and `(*cpi).common.seq_params` are valid,
// `sadperbit` is valid for writes, and `qindex` is in `0..QINDEX_RANGE`.
pub unsafe extern "C-unwind" fn av1_set_sad_per_bit(
    cpi: *const AV1_COMP,
    sadperbit: *mut i32,
    qindex: i32,
) {
    let luts =
        ME_LUTS.get_or_init(|| core_impl::build_me_luts(|i, bd| av1_convert_qindex_to_q(i, bd)));
    if let Some(val) =
        core_impl::lookup_sad_per_bit(luts, (*(*cpi).common.seq_params).bit_depth, qindex)
    {
        *sadperbit = val;
    }
}

// SAFETY: caller guarantees `coeff_costs` points to an initialized, exclusively
// writable `CoeffCosts`, `fc` points to an initialized `FRAME_CONTEXT` not
// aliasing `coeff_costs`, and `num_planes >= 0`.
pub unsafe extern "C-unwind" fn av1_fill_coeff_costs(
    coeff_costs: *mut CoeffCosts,
    fc: *mut FRAME_CONTEXT,
    num_planes: i32,
) {
    core_impl::fill_coeff_costs(&mut *coeff_costs, &*fc, num_planes, |costs, cdf| {
        av1_cost_tokens_from_cdf(costs.as_mut_ptr(), cdf.as_ptr(), core::ptr::null());
    });
}

// SAFETY: caller guarantees `nmvc` is valid and `mv_costs`, when non-null,
// points to writable `MvCosts` storage (possibly uninitialized before first
// population). Raw field projections avoid forming `&mut MvCosts` over
// self-referential pointer fields.
pub unsafe extern "C-unwind" fn av1_fill_mv_costs(
    nmvc: *const nmv_context,
    int_mv: i32,
    usehp: i32,
    mc: *mut MvCosts,
) {
    if mc.is_null() {
        return;
    }
    let (a, np) = (
        (&raw mut (*mc).nmv_cost_alloc).cast::<[i32; 32767]>(),
        (&raw mut (*mc).nmv_cost).cast::<*mut i32>(),
    );
    let (ha, hp) = (
        (&raw mut (*mc).nmv_cost_hp_alloc).cast::<[i32; 32767]>(),
        (&raw mut (*mc).nmv_cost_hp).cast::<*mut i32>(),
    );
    for i in 0..2 {
        np.add(i).write(a.add(i).cast::<i32>().add(MV_MAX as usize));
        hp.add(i)
            .write(ha.add(i).cast::<i32>().add(MV_MAX as usize));
    }
    let (use_hp, prec) = core_impl::mv_cost_selection(int_mv, usehp);
    let sp = if use_hp { hp } else { np };
    (&raw mut (*mc).mv_cost_stack).write(sp);
    av1_build_nmv_cost_table((&raw mut (*mc).nmv_joint_cost).cast(), sp, nmvc, prec);
}

// SAFETY: caller guarantees `ndvc` is valid and `dv_costs` points to writable
// `IntraBCMVCosts` storage (possibly uninitialized after `aom_malloc`). Raw
// field projections avoid forming `&mut IntraBCMVCosts` over uninitialized or
// self-referential fields.
pub unsafe extern "C-unwind" fn av1_fill_dv_costs(
    ndvc: *const nmv_context,
    dc: *mut IntraBCMVCosts,
) {
    let (a, dp) = (
        (&raw mut (*dc).dv_costs_alloc).cast::<[i32; 32767]>(),
        (&raw mut (*dc).dv_costs).cast::<*mut i32>(),
    );
    for i in 0..2 {
        dp.add(i).write(a.add(i).cast::<i32>().add(MV_MAX as usize));
    }
    av1_build_nmv_cost_table(
        (&raw mut (*dc).joint_mv).cast(),
        dp,
        ndvc,
        MV_SUBPEL_NONE as MvSubpelPrecision,
    );
}

// SAFETY: caller guarantees `cpi` is a valid initialized `AV1_COMP` called
// single-threaded during frame setup, with valid `ppi`, `common.seq_params`,
// `common.fc`, `common.error`, and `cyclic_refresh` (when referenced).
pub unsafe extern "C-unwind" fn av1_initialize_rd_consts(cpi: *mut AV1_COMP) {
    let (cm, x, ppi) = (&raw mut (*cpi).common, &raw mut (*cpi).td.mb, (*cpi).ppi);
    let (gf, bd) = (
        (*cpi).gf_frame_index as usize,
        (*(*cm).seq_params).bit_depth,
    );
    let ut = (&raw const (*ppi).gf_group.update_type[gf]).read();
    let ld = (&raw const (*ppi).gf_group.layer_depth[gf]).read().min(6);
    let gb = ((&raw const (*ppi).p_rc.gfu_boost).read() / 100).min(15);
    let (io, seg) = (frame_is_intra_only(cm) != 0, &raw const (*cm).seg);
    let (rp, cr) = (is_frame_resize_pending(cpi) != 0, (*cpi).cyclic_refresh);
    let sc = || ((*cr).counter_encode_maxq_scene_change, rp);
    let cfg = (
        bd,
        ut,
        ld,
        gb,
        is_stat_consumption_stage(cpi),
        io,
        (*cpi).frames_since_last_update,
    );
    let refs = (
        &(*cpi).oxcf,
        &(*cpi).rc,
        &(*cpi).svc,
        &(*cm).quant_params,
        &(*cm).current_frame,
    );
    let muts = (&mut (*cpi).rd, &mut (*cpi).sf, &mut (*x).errorperbit);
    let dc = |q, b| i32::from(av1_dc_quant_QTX(q, 0, b));
    let (dmv, dco, dmd) =
        core_impl::init_rd_consts_state(muts, refs, cfg, |s, q| av1_get_qindex(seg, s, q), dc, sc);
    let fc = (*cm).fc;
    if dmv {
        let (imv, hp) = (
            (*cm).features.cur_frame_force_integer_mv as i32,
            (*cm).features.allow_high_precision_mv as i32,
        );
        av1_fill_mv_costs(&raw const (*fc).nmvc, imv, hp, (*x).mv_costs);
    }
    if dco {
        av1_fill_coeff_costs(&raw mut (*x).coeff_costs, fc, av1_num_planes(cm));
    }
    if dmd {
        av1_fill_mode_rates(cm, &raw mut (*x).mode_costs, fc);
    }
    if av1_need_dv_costs(cpi) {
        if (*cpi).td.dv_costs_alloc.is_null() {
            let (err, p) = ((*cm).error, aom_malloc(size_of::<IntraBCMVCosts>()).cast());
            (*cpi).td.dv_costs_alloc = p;
            if let Some((m, l)) = core_impl::check_dv_costs_alloc((*err).setjmp, !p.is_null()) {
                let sf = core_impl::SOURCE_FILE.as_ptr();
                match l {
                    Some(l) => aom_internal_error(err, AOM_CODEC_MEM_ERROR, m.as_ptr(), sf, l),
                    None => aom_internal_error(err, AOM_CODEC_MEM_ERROR, m.as_ptr()),
                }
            }
            (*cpi).td.mb.dv_costs = (*cpi).td.dv_costs_alloc;
        }
        av1_fill_dv_costs(&raw const (*fc).ndvc, (*x).dv_costs);
    }
}

// SAFETY: caller guarantees `rate` and `dist` are valid for writes.
pub unsafe extern "C-unwind" fn av1_model_rd_from_var_lapndz(
    var: i64,
    n_log2: u32,
    qstep: u32,
    rate: *mut i32,
    dist: *mut i64,
) {
    let (r, d) = core_impl::model_rd_from_var_lapndz(var, n_log2, qstep);
    *rate = r;
    *dist = d;
}

// SAFETY: caller guarantees `p1` and `p2` each point to at least 4 readable
// `f64` values and `rate_dist_f` points to 2 writable `f64` values.
pub unsafe extern "C-unwind" fn av1_interp_cubic_rate_dist_c(
    p1: *const f64,
    p2: *const f64,
    x: f64,
    rate_dist_f: *mut f64,
) {
    let p1_arr = &*(p1 as *const [f64; 4]);
    let p2_arr = &*(p2 as *const [f64; 4]);
    let out = core_impl::interp_cubic_rate_dist(p1_arr, p2_arr, x);
    rate_dist_f.add(0).write(out[0]);
    rate_dist_f.add(1).write(out[1]);
}
static interp_rgrid_curv: [[f64; 65]; 4] = [
    [
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        118.257702f64,
        120.210658f64,
        121.434853f64,
        122.100487f64,
        122.377758f64,
        122.436865f64,
        72.290102f64,
        96.974289f64,
        101.652727f64,
        126.830141f64,
        140.417377f64,
        157.644879f64,
        184.315291f64,
        215.823873f64,
        262.300169f64,
        335.919859f64,
        420.624173f64,
        519.185032f64,
        619.854243f64,
        726.053595f64,
        827.663369f64,
        933.127475f64,
        1037.988755f64,
        1138.839609f64,
        1233.342933f64,
        1333.508064f64,
        1428.760126f64,
        1533.396364f64,
        1616.952052f64,
        1744.539319f64,
        1803.413586f64,
        1951.466618f64,
        1994.227838f64,
        2086.031680f64,
        2148.635443f64,
        2239.068450f64,
        2222.590637f64,
        2338.859809f64,
        2402.929011f64,
        2418.727875f64,
        2435.342670f64,
        2471.159469f64,
        2523.187446f64,
        2591.183827f64,
        2674.905840f64,
        2774.110714f64,
        2888.555675f64,
        3017.997952f64,
        3162.194773f64,
        3320.903365f64,
        3493.880956f64,
        3680.884773f64,
        3881.672045f64,
        4096.000000f64,
    ],
    [
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        13.087244f64,
        15.919735f64,
        25.930313f64,
        24.412411f64,
        28.567417f64,
        29.924194f64,
        30.857010f64,
        32.742979f64,
        36.382570f64,
        39.210386f64,
        42.265690f64,
        47.378572f64,
        57.014850f64,
        82.740067f64,
        137.346562f64,
        219.968084f64,
        316.781856f64,
        415.643773f64,
        516.706538f64,
        614.914364f64,
        714.303763f64,
        815.512135f64,
        911.210485f64,
        1008.501528f64,
        1109.787854f64,
        1213.772279f64,
        1322.922561f64,
        1414.752579f64,
        1510.505641f64,
        1615.741888f64,
        1697.989032f64,
        1780.123933f64,
        1847.453790f64,
        1913.742309f64,
        1960.828122f64,
        2047.500168f64,
        2085.454095f64,
        2129.230668f64,
        2158.171824f64,
        2182.231724f64,
        2217.684864f64,
        2269.589211f64,
        2337.264824f64,
        2420.618694f64,
        2519.557814f64,
        2633.989178f64,
        2763.819779f64,
        2908.956609f64,
        3069.306660f64,
        3244.776927f64,
        3435.274401f64,
        3640.706076f64,
        3860.978945f64,
        4096.000000f64,
    ],
    [
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        4.656893f64,
        5.123633f64,
        5.594132f64,
        6.162376f64,
        6.918433f64,
        7.768444f64,
        8.739415f64,
        10.105862f64,
        11.477328f64,
        13.236604f64,
        15.421030f64,
        19.093623f64,
        25.801871f64,
        46.724612f64,
        98.841054f64,
        181.113466f64,
        272.586364f64,
        359.499769f64,
        445.546343f64,
        525.944439f64,
        605.188743f64,
        681.793483f64,
        756.668359f64,
        838.486885f64,
        926.950356f64,
        1015.482542f64,
        1113.353926f64,
        1204.897193f64,
        1288.871992f64,
        1373.464145f64,
        1455.746628f64,
        1527.796460f64,
        1588.475066f64,
        1658.144771f64,
        1710.302500f64,
        1807.563351f64,
        1863.197608f64,
        1927.281616f64,
        1964.450872f64,
        2022.719898f64,
        2100.041145f64,
        2185.205712f64,
        2280.993936f64,
        2387.616216f64,
        2505.282950f64,
        2634.204540f64,
        2774.591385f64,
        2926.653884f64,
        3090.602436f64,
        3266.647443f64,
        3454.999303f64,
        3655.868416f64,
        3869.465182f64,
        4096.000000f64,
    ],
    [
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.337370f64,
        0.391916f64,
        0.468839f64,
        0.566334f64,
        0.762564f64,
        1.069225f64,
        1.384361f64,
        1.787581f64,
        2.293948f64,
        3.251909f64,
        4.412991f64,
        8.050068f64,
        11.606073f64,
        27.668092f64,
        65.227758f64,
        128.463938f64,
        202.097653f64,
        262.715851f64,
        312.464873f64,
        355.601398f64,
        400.609054f64,
        447.201352f64,
        495.761568f64,
        552.871938f64,
        619.067625f64,
        691.984883f64,
        773.753288f64,
        860.628503f64,
        946.262808f64,
        1019.805896f64,
        1106.061360f64,
        1178.422145f64,
        1244.852258f64,
        1302.173987f64,
        1399.650266f64,
        1548.092912f64,
        1545.928652f64,
        1670.817500f64,
        1694.523823f64,
        1779.195362f64,
        1882.155494f64,
        1990.662097f64,
        2108.325181f64,
        2235.456119f64,
        2372.366287f64,
        2519.367059f64,
        2676.769812f64,
        2844.885918f64,
        3024.026754f64,
        3214.503695f64,
        3416.628115f64,
        3630.711389f64,
        3857.064892f64,
        4096.000000f64,
    ],
];
static interp_dgrid_curv: [[f64; 65]; 3] = [
    [
        16.000000f64,
        15.962891f64,
        15.925174f64,
        15.886888f64,
        15.848074f64,
        15.808770f64,
        15.769015f64,
        15.728850f64,
        15.688313f64,
        15.647445f64,
        15.606284f64,
        15.564870f64,
        15.525918f64,
        15.483820f64,
        15.373330f64,
        15.126844f64,
        14.637442f64,
        14.184387f64,
        13.560070f64,
        12.880717f64,
        12.165995f64,
        11.378144f64,
        10.438769f64,
        9.130790f64,
        7.487633f64,
        5.688649f64,
        4.267515f64,
        3.196300f64,
        2.434201f64,
        1.834064f64,
        1.369920f64,
        1.035921f64,
        0.775279f64,
        0.574895f64,
        0.427232f64,
        0.314123f64,
        0.233236f64,
        0.171440f64,
        0.128188f64,
        0.092762f64,
        0.067569f64,
        0.049324f64,
        0.036330f64,
        0.027008f64,
        0.019853f64,
        0.015539f64,
        0.011093f64,
        0.008733f64,
        0.007624f64,
        0.008105f64,
        0.005427f64,
        0.004065f64,
        0.003427f64,
        0.002848f64,
        0.002328f64,
        0.001865f64,
        0.001457f64,
        0.001103f64,
        0.000801f64,
        0.000550f64,
        0.000348f64,
        0.000193f64,
        0.000085f64,
        0.000021f64,
        0.000000f64,
    ],
    [
        16.000000f64,
        15.996116f64,
        15.984769f64,
        15.966413f64,
        15.941505f64,
        15.910501f64,
        15.873856f64,
        15.832026f64,
        15.785466f64,
        15.734633f64,
        15.679981f64,
        15.621967f64,
        15.560961f64,
        15.460157f64,
        15.288367f64,
        15.052462f64,
        14.466922f64,
        13.921212f64,
        13.073692f64,
        12.222005f64,
        11.237799f64,
        9.985848f64,
        8.898823f64,
        7.423519f64,
        5.995325f64,
        4.773152f64,
        3.744032f64,
        2.938217f64,
        2.294526f64,
        1.762412f64,
        1.327145f64,
        1.020728f64,
        0.765535f64,
        0.570548f64,
        0.425833f64,
        0.313825f64,
        0.232959f64,
        0.171324f64,
        0.128174f64,
        0.092750f64,
        0.067558f64,
        0.049319f64,
        0.036330f64,
        0.027008f64,
        0.019853f64,
        0.015539f64,
        0.011093f64,
        0.008733f64,
        0.007624f64,
        0.008105f64,
        0.005427f64,
        0.004065f64,
        0.003427f64,
        0.002848f64,
        0.002328f64,
        0.001865f64,
        0.001457f64,
        0.001103f64,
        0.000801f64,
        0.000550f64,
        0.000348f64,
        0.000193f64,
        0.000085f64,
        0.000021f64,
        -0.000000f64,
    ],
    [0.; 65],
];
// SAFETY: caller guarantees `rate_dist_f` points to 2 writable `f64` values;
// `bsize < BLOCK_SIZES_ALL` and `curvfit_lookup_coords` bounds `idx` so the
// 4-element slices in `interp_rgrid_curv` and `interp_dgrid_curv` are in range.
pub unsafe extern "C-unwind" fn av1_model_rd_curvfit(
    bsize: BLOCK_SIZE,
    sse_norm: f64,
    xqr: f64,
    rate_dist_f: *mut f64,
) {
    let (rcat, dcat, idx, xo) = core_impl::curvfit_lookup_coords(bsize, sse_norm, xqr);
    let prate = interp_rgrid_curv[rcat][idx..].as_ptr();
    let pdist = interp_dgrid_curv[dcat][idx..].as_ptr();
    #[cfg(target_arch = "x86_64")]
    av1_interp_cubic_rate_dist.expect("non-null function pointer")(prate, pdist, xo, rate_dist_f);
    #[cfg(not(target_arch = "x86_64"))]
    {
        let out = core_impl::interp_cubic_rate_dist(
            &*(prate as *const [f64; 4]),
            &*(pdist as *const [f64; 4]),
            xo,
        );
        core::slice::from_raw_parts_mut(rate_dist_f, 2).copy_from_slice(&out);
    }
}

// SAFETY: caller guarantees `pd` is valid, `plane_bsize < BLOCK_SIZES_ALL`,
// `(*pd).above_entropy_context` / `t_above` cover `mi_size_wide[plane_bsize]`
// entries, and `(*pd).left_entropy_context` / `t_left` cover
// `mi_size_high[plane_bsize]` entries without overlapping.
pub unsafe extern "C-unwind" fn av1_get_entropy_contexts(
    plane_bsize: BLOCK_SIZE,
    pd: *const macroblockd_plane,
    t_above: *mut ENTROPY_CONTEXT,
    t_left: *mut ENTROPY_CONTEXT,
) {
    let (w, h) = core_impl::entropy_context_lens(plane_bsize);
    core_impl::copy_entropy_contexts(
        core::slice::from_raw_parts_mut(t_above.cast(), w),
        core::slice::from_raw_parts((*pd).above_entropy_context.cast(), w),
        core::slice::from_raw_parts_mut(t_left.cast(), h),
        core::slice::from_raw_parts((*pd).left_entropy_context.cast(), h),
    );
}

// SAFETY: caller guarantees `cpi`, `(*cpi).ppi`, and `x` are valid, `ref_frame`
// is in range, `(*x).plane[0].src` and `ref_y_buffer` (with border padding for
// clamped MVs) meet the RTCD `sdf` kernel's readability and alignment
// preconditions.
pub unsafe extern "C-unwind" fn av1_mv_pred(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    ref_y: *mut u8,
    ref_st: i32,
    rf: i32,
    bs: BLOCK_SIZE,
) {
    let rfs = [rf as MV_REFERENCE_FRAME, NONE_FRAME as MV_REFERENCE_FRAME];
    let ext = &raw const (*x).mbmi_ext;
    let (mv0, mv1) = (
        av1_get_ref_mv_from_stack(0, rfs.as_ptr(), 0, ext),
        av1_get_ref_mv_from_stack(0, rfs.as_ptr(), 1, ext),
    );
    let (sp, ss) = ((*x).plane[0].src.buf, (*x).plane[0].src.stride);
    let sdf = ((*(*cpi).ppi).fn_ptr[bs as usize].sdf).unwrap();
    let dims = (
        (*x).e_mbd.width,
        (*x).e_mbd.height,
        (*x).e_mbd.mi_col,
        (*x).e_mbd.mi_row,
        (*cpi).common.mi_params.mi_cols,
        (*cpi).common.mi_params.mi_rows,
    );
    let s = core_impl::mv_pred_core(
        dims,
        (mv0.as_mv, mv0.as_int, mv1.as_mv, mv1.as_int),
        |m, l| clamp_mv(m, l),
        |r, c| {
            sdf(
                sp,
                ss,
                ref_y.offset(ref_st as isize * r as isize + c as isize),
                ref_st,
            ) as i32
        },
    );
    let u = rf as usize;
    if let Some(s0) = s.pred_mv0_sad {
        (*x).pred_mv0_sad[u] = s0;
    }
    if let Some(s1) = s.pred_mv1_sad {
        (*x).pred_mv1_sad[u] = s1;
    }
    ((*x).max_mv_context[u], (*x).pred_mv_sad[u]) = (s.max_mv, s.best_sad);
}

// SAFETY: caller guarantees `xd` (with valid `(*xd).mi[0]`), `src`, `scale`,
// `scale_uv` are valid, `dst` points to at least 3 writable `buf_2d` entries,
// and `num_planes` is in `0..=MAX_MB_PLANE`.
pub unsafe extern "C-unwind" fn av1_setup_pred_block(
    xd: *const MACROBLOCKD,
    dst: *mut buf_2d,
    src: *const YV12_BUFFER_CONFIG,
    scale: *const scale_factors,
    scale_uv: *const scale_factors,
    num_planes: i32,
) {
    let (mr, mc, bs) = ((*xd).mi_row, (*xd).mi_col, (**(*xd).mi).bsize);
    let ss = core::array::from_fn(|i| ((*xd).plane[i].subsampling_x, (*xd).plane[i].subsampling_y));
    let (u4, u3, u1, u2) = (
        &(*src).c2rust_unnamed_4.c2rust_unnamed,
        &(*src).c2rust_unnamed_3.c2rust_unnamed,
        &(*src).c2rust_unnamed_1.c2rust_unnamed,
        &(*src).c2rust_unnamed_2.c2rust_unnamed,
    );
    let bufs = (
        u4.y_buffer,
        u4.u_buffer,
        u4.v_buffer,
        u3.y_stride,
        u3.uv_stride,
    );
    let crops = (
        (u1.y_crop_width, u2.y_crop_height),
        (u1.uv_crop_width, u2.uv_crop_height),
    );
    core_impl::setup_pred_block_core(
        ss,
        &mut *(dst as *mut [buf_2d; 3]),
        bufs,
        crops,
        num_planes as usize,
        |d, cw, ch, uv, sx, sy| {
            setup_pred_plane(
                d,
                bs,
                d.buf,
                cw,
                ch,
                d.stride,
                mr,
                mc,
                if uv { scale_uv } else { scale },
                sx,
                sy,
            )
        },
    );
}

// SAFETY: caller guarantees `cpi` is valid and `ref_frame` is in
// `LAST_FRAME..=ALTREF_FRAME`.
pub unsafe extern "C-unwind" fn av1_get_scaled_ref_frame(
    cpi: *const AV1_COMP,
    ref_frame: i32,
) -> *mut YV12_BUFFER_CONFIG {
    let idx = core_impl::assert_scaled_ref_frame(ref_frame);
    let scaled_buf = (*cpi).scaled_ref_buf[idx];
    let ref_buf = get_ref_frame_buf(&raw const (*cpi).common, ref_frame as MV_REFERENCE_FRAME);
    if scaled_buf != ref_buf as *mut RefCntBuffer && !scaled_buf.is_null() {
        &raw mut (*scaled_buf).buf
    } else {
        core::ptr::null_mut()
    }
}

// SAFETY: caller guarantees `x` and `xd` are valid and, when `interp_filter`
// is `SWITCHABLE`, `(*xd).mi[0]` is readable.
pub unsafe extern "C-unwind" fn av1_get_switchable_rate(
    x: *const MACROBLOCK,
    xd: *const MACROBLOCKD,
    interp_filter: InterpFilter,
    dual_filter: i32,
) -> i32 {
    if interp_filter as i32 != SWITCHABLE as i32 {
        return 0;
    }
    core_impl::switchable_rate(
        &(*x).mode_costs,
        interp_filter,
        dual_filter,
        (**(*xd).mi).interp_filters,
        |dir| av1_get_pred_context_switchable_interp(xd, dir),
    )
}

// SAFETY: caller guarantees `cpi` is valid for writes to `(*cpi).rd.thresh_mult`.
pub unsafe extern "C-unwind" fn av1_set_rd_speed_thresholds(cpi: *mut AV1_COMP) {
    (&raw mut (*cpi).rd.thresh_mult).write(core_impl::default_rd_speed_thresholds());
}

// SAFETY: caller guarantees `cm`, `(*cm).seq_params` are valid, `factor_buf`
// points to at least `BLOCK_SIZES_ALL` initialized `[i32; 169]` rows, and mode
// bounds are within `0..=169`.
pub unsafe extern "C-unwind" fn av1_update_rd_thresh_fact(
    cm: *const AV1_COMMON,
    factor_buf: *mut [i32; 169],
    use_adaptive_rd_thresh: i32,
    bsize: BLOCK_SIZE,
    best_mode_index: THR_MODES,
    inter_mode_start: THR_MODES,
    inter_mode_end: THR_MODES,
    intra_mode_start: THR_MODES,
    intra_mode_end: THR_MODES,
) {
    let sb_size = (*(*cm).seq_params).sb_size;
    let (_, max_size) = core_impl::rd_thresh_size_bounds(sb_size, bsize);
    let rows = core::slice::from_raw_parts_mut(factor_buf, max_size as usize + 1);
    core_impl::update_rd_thresh_fact(
        rows,
        sb_size,
        use_adaptive_rd_thresh,
        bsize,
        best_mode_index,
        inter_mode_start,
        inter_mode_end,
        intra_mode_start,
        intra_mode_end,
    );
}

// SAFETY: `av1_dc_quant_QTX` performs a clamped static table lookup and takes
// no pointers.
pub unsafe extern "C-unwind" fn av1_get_intra_cost_penalty(
    qindex: i32,
    qdelta: i32,
    bit_depth: aom_bit_depth_t,
) -> i32 {
    let q = i32::from(av1_dc_quant_QTX(qindex, qdelta, bit_depth));
    core_impl::get_intra_cost_penalty(bit_depth, q)
}

#[inline]
pub(crate) extern "C-unwind" fn av1_calculate_rd_cost(mult: i32, rate: i32, dist: i64) -> i64 {
    core_impl::calculate_rd_cost(mult, rate, dist)
}

// SAFETY: caller guarantees `rd_stats` is valid for writes (it may point to
// uninitialized `RD_STATS` storage).
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_init_rd_stats(rd_stats: *mut RD_STATS) {
    rd_stats.write(core_impl::init_rd_stats());
}

// SAFETY: caller guarantees `rd_stats` is valid for writes (it may point to
// uninitialized `RD_STATS` storage).
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_invalid_rd_stats(rd_stats: *mut RD_STATS) {
    rd_stats.write(core_impl::invalid_rd_stats());
}

// SAFETY: caller guarantees `rd_stats_dst` and `rd_stats_src` point to valid
// initialized `RD_STATS` structs (`rd_stats_dst` exclusively writable).
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_merge_rd_stats(
    rd_stats_dst: *mut RD_STATS,
    rd_stats_src: *const RD_STATS,
) {
    let src = *rd_stats_src;
    core_impl::merge_rd_stats(&mut *rd_stats_dst, &src);
}

// SAFETY: caller guarantees `rd_cost` points to a valid initialized `RD_STATS`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_rd_cost_update(mult: i32, rd_cost: *mut RD_STATS) {
    core_impl::rd_cost_update(mult, &mut *rd_cost);
}

// SAFETY: caller guarantees `coeff_opt_threshold` points to 3 readable
// `[u32; 2]` entries and `txfm_params` is valid for writes.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_rd_opt_coeff_thresh(
    coeff_opt_threshold: *const [u32; 2],
    txfm_params: *mut TxfmSearchParams,
    enable_winner_mode_for_coeff_opt: i32,
    is_winner_mode: i32,
) {
    let table = &*(coeff_opt_threshold as *const [[u32; 2]; 3]);
    let pair = core_impl::select_rd_opt_coeff_thresh(
        table,
        enable_winner_mode_for_coeff_opt,
        is_winner_mode,
    );
    (*txfm_params).coeff_opt_thresholds = pair;
}

#[inline]
pub(crate) extern "C-unwind" fn rd_less_than_thresh(
    best_rd: i64,
    thresh: i64,
    thresh_fact: i32,
) -> i32 {
    core_impl::rd_less_than_thresh(best_rd, thresh, thresh_fact)
}

// SAFETY: caller guarantees `mb_rd_record`, when non-null, is valid for writes.
#[inline]
pub(crate) unsafe extern "C-unwind" fn reset_mb_rd_record(mb_rd_record: *mut MB_RD_RECORD) {
    if mb_rd_record.is_null() {
        return;
    }
    (*mb_rd_record).index_start = 0;
    (*mb_rd_record).num = 0;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::Aligned32;

    #[test]
    fn rd_multipliers_and_deltaq_offsets() {
        assert_eq!(core_impl::mode_offset(DC_PRED as PREDICTION_MODE), 0);
        assert_eq!(core_impl::mode_offset(NEARESTMV as PREDICTION_MODE), 0);
        assert_eq!(core_impl::error_per_bit(1024), 16);
        assert_eq!(core_impl::error_per_bit(0), 1);

        let m8 = core_impl::compute_rd_mult_based_on_qindex(
            AOM_BITS_8 as aom_bit_depth_t,
            LF_UPDATE as FRAME_UPDATE_TYPE,
            128,
            AOM_TUNE_PSNR as aom_tune_metric,
            GOOD as MODE,
            120,
        );
        let m10 = core_impl::compute_rd_mult_based_on_qindex(
            AOM_BITS_10 as aom_bit_depth_t,
            LF_UPDATE as FRAME_UPDATE_TYPE,
            128,
            AOM_TUNE_PSNR as aom_tune_metric,
            GOOD as MODE,
            120 * 4,
        );
        assert!(m8 > 0);
        assert!(m10 > 0);

        let m_kf_iq = core_impl::compute_rd_mult_based_on_qindex(
            AOM_BITS_8 as aom_bit_depth_t,
            KF_UPDATE as FRAME_UPDATE_TYPE,
            128,
            AOM_TUNE_IQ as aom_tune_metric,
            ALLINTRA as MODE,
            120,
        );
        assert!(m_kf_iq > m8);

        assert_eq!(
            core_impl::get_deltaq_offset(AOM_BITS_8 as aom_bit_depth_t, 128, 1.0, |qi, _| qi * 2),
            0
        );
        assert_eq!(core_impl::adjust_q_from_delta_q_res(4, 100, 107), 108);
        assert_eq!(core_impl::adjust_q_from_delta_q_res(4, 100, 100), 100);
    }

    #[test]
    fn model_rd_norm_and_lapndz_monotonicity() {
        // Larger xsq_q10 (higher qstep^2/var) yields lower rate and higher distortion
        let (r_low, d_low) = core_impl::model_rd_norm(100);
        let (r_high, d_high) = core_impl::model_rd_norm(4000);
        assert!(r_low >= r_high);
        assert!(d_high >= d_low);

        let (r0, d0) = core_impl::model_rd_from_var_lapndz(0, 6, 16);
        assert_eq!((r0, d0), (0, 0));
        let (r1, d1) = core_impl::model_rd_from_var_lapndz(10000, 6, 16);
        assert!(r1 > 0);
        assert!(d1 >= 0);
    }

    #[test]
    fn cubic_interp_core_impl_matches_polynomial() {
        let p1 = Aligned32([1.0f64, 2.0, 4.0, 8.0]);
        let p2 = Aligned32([10.0f64, 7.0, 4.5, 2.0]);
        let out = core_impl::interp_cubic_rate_dist(&p1.0, &p2.0, 0.375);
        assert_eq!(
            out[0].to_bits(),
            core_impl::interp_cubic(&p1.0, 0.375).to_bits()
        );
        assert_eq!(
            out[1].to_bits(),
            core_impl::interp_cubic(&p2.0, 0.375).to_bits()
        );
        // Endpoints x=0 and x=1 reproduce p[1] and p[2] exactly
        assert_eq!(core_impl::interp_cubic(&p1.0, 0.0), p1.0[1]);
        assert_eq!(core_impl::interp_cubic(&p1.0, 1.0), p1.0[2]);
    }

    #[test]
    fn curvfit_coords_and_rd_stats_lifecycle() {
        let (rcat, dcat, idx, rem) =
            core_impl::curvfit_lookup_coords(BLOCK_16X16 as BLOCK_SIZE, 64.0, 2.25);
        assert!(rcat < 3);
        assert!(dcat < 2);
        assert!(idx <= 61);
        assert!(rem.is_finite());

        let mut a = MaybeUninit::<RD_STATS>::uninit();
        let mut b = MaybeUninit::<RD_STATS>::uninit();
        // SAFETY: valid uninitialized stack slots initialized via av1_init_rd_stats.
        unsafe {
            av1_init_rd_stats(a.as_mut_ptr());
            av1_init_rd_stats(b.as_mut_ptr());
            let a_ref = a.assume_init_mut();
            let b_ref = b.assume_init_mut();
            a_ref.rate = 120;
            a_ref.dist = 300;
            a_ref.sse = 400;
            a_ref.skip_txfm = 1;
            b_ref.rate = 80;
            b_ref.dist = 200;
            b_ref.sse = 250;
            b_ref.skip_txfm = 1;
            av1_merge_rd_stats(a.as_mut_ptr(), b.as_ptr());
            av1_rd_cost_update(1024, a.as_mut_ptr());
            let a_fin = a.assume_init_ref();
            assert_eq!(a_fin.rate, 200);
            assert_eq!(a_fin.dist, 500);
            assert_eq!(a_fin.sse, 650);
            assert_eq!(a_fin.skip_txfm, 1);
            assert_eq!(a_fin.rdcost, core_impl::calculate_rd_cost(1024, 200, 500));
        }

        let inv = core_impl::invalid_rd_stats();
        assert_eq!(inv.rate, i32::MAX);
        assert_eq!(inv.rdcost, i64::MAX);
        assert_eq!(core_impl::rd_less_than_thresh(100, 200, 128), 1);
        assert_eq!(core_impl::rd_less_than_thresh(900, 200, 128), 0);
    }

    #[test]
    fn mv_limits_pred_and_thresholds() {
        let lim = core_impl::subpel_mv_limits(4, 4, 8, 8, 32, 32);
        assert_eq!(lim.col_min, -((32 + 16 + 4) * 8));
        assert_eq!(lim.col_max, (96 + 4) * 8);
        assert_eq!(lim.row_min, -((32 + 16 + 4) * 8));
        assert_eq!(lim.row_max, (96 + 4) * 8);

        let thresh = core_impl::default_rd_speed_thresholds();
        assert_eq!(thresh[0], 300);
        assert_eq!(thresh[168], 2500);

        let pen8 = core_impl::get_intra_cost_penalty(AOM_BITS_8 as aom_bit_depth_t, 128);
        let pen10 = core_impl::get_intra_cost_penalty(AOM_BITS_10 as aom_bit_depth_t, 128);
        assert!(pen8 > 0);
        assert!(pen10 > 0);
    }
}
