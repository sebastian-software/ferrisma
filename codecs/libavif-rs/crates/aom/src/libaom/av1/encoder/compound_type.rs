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

// Ported from upstream/aom/av1/encoder/compound_type.c.

use ::core::marker::PhantomData;
use ::core::mem::MaybeUninit;
use ::core::ptr;

use crate::aom_dsp::aom_dsp_rtcd::{
    aom_highbd_subtract_block, aom_subtract_block, aom_sum_squares_i16,
};
use crate::av1::common::blockd::{
    get_buf_by_bd, get_plane_block_size, is_cur_buf_hbd, is_global_mv_block,
};
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, max_txsize_rect_lookup, num_pels_log2_lookup,
};
use crate::av1::common::mvref_common::av1_ref_frame_type;
use crate::av1::common::pred_common::{
    av1_get_skip_txfm_context, get_comp_group_idx_context, get_comp_index_context,
};
use crate::av1::common::reconinter::{
    av1_build_compound_diffwtd_mask_c, av1_build_compound_diffwtd_mask_highbd_c,
    av1_build_intra_predictors_for_interintra, av1_combine_interintra,
    av1_dist_wtd_comp_weight_assign, av1_get_contiguous_soft_mask, av1_wedge_params_lookup,
};
use crate::av1::encoder::model_rd::{model_rd_sb_fn, model_rd_sse_fn, pixel_dist_visible_only};
use crate::av1::encoder::motion_search_facade::{
    av1_compound_single_motion_search, av1_interinter_compound_motion_search,
};
use crate::av1::encoder::rdopt_utils::{
    check_txfm_eval, get_txfm_rd_gate_level, get_visible_dimensions, restore_dst_buf,
};
use crate::av1::encoder::reconinter_enc::{
    av1_build_inter_predictors_for_planes_single_buf, av1_build_wedge_inter_predictor_from_buf,
    av1_enc_build_inter_predictor,
};
use crate::av1::encoder::tx_search::av1_estimate_txfm_yrd;
use crate::av1::encoder::types::*;
use crate::av1::encoder::wedge_utils::{
    av1_wedge_compute_delta_squares_c, av1_wedge_sign_from_residuals_c,
    av1_wedge_sse_from_residuals_c,
};
use crate::types::*;

pub type pick_interinter_mask_type = Option<
    unsafe extern "C-unwind" fn(
        *const AV1_COMP,
        *mut MACROBLOCK,
        BLOCK_SIZE,
        *const u8,
        *const u8,
        *const i16,
        *const i16,
        *mut u64,
    ) -> i64,
>;

#[forbid(unsafe_code)]
pub(crate) mod core {
    use crate::av1::common::av1_common_int::num_planes_from_seq;
    use crate::av1::common::blockd::have_newmv_in_inter_mode;
    use crate::av1::common::common_data::{num_pels_log2_lookup, size_group_lookup};
    use crate::av1::common::reconinter::{av1_is_wedge_used, is_interinter_compound_used};
    use crate::av1::encoder::rdopt_utils::get_rd_thresh_from_best_rd;
    use crate::av1::encoder::types::*;
    use crate::platform::{c_assert, Aligned16, Aligned32};
    use crate::types::*;
    use ::core::mem::MaybeUninit;

    pub(super) static NUM_COMP_MODE_SKIP_CAND: [i32; 3] = [5, 4, 2];
    pub(super) static COMP_TYPE_RD_THRESHOLD_MUL: [i32; 3] = [1, 11, 12];
    pub(super) static COMP_TYPE_RD_THRESHOLD_DIV: [i32; 3] = [3, 16, 16];

    pub(super) static SPLIT_QTR: [BLOCK_SIZE; 22] = [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_4X4,
        BLOCK_4X8,
        BLOCK_8X4,
        BLOCK_8X8,
        BLOCK_8X16,
        BLOCK_16X8,
        BLOCK_16X16,
        BLOCK_16X32,
        BLOCK_32X16,
        BLOCK_32X32,
        BLOCK_32X64,
        BLOCK_64X32,
        BLOCK_64X64,
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_4X16,
        BLOCK_16X4,
        BLOCK_8X32,
        BLOCK_32X8,
    ];

    #[inline]
    pub(crate) fn rd_cost(rdmult: i32, rate: i32, dist: i64) -> i64 {
        ((rate as i64 * rdmult as i64 + (1 << 9 >> 1) as i64) >> 9)
            + dist * (1 << RDDIV_BITS) as i64
    }

    #[inline]
    pub(super) fn rd_cost_rate_only(rdmult: i32, rate: i32) -> i64 {
        (rate as i64 * rdmult as i64 + (1 << 9 >> 1) as i64) >> 9
    }

    #[inline]
    pub(super) fn skip_rd_cost(rdmult: i32, rate: i32, cur_sse: u64) -> i64 {
        (rd_cost_rate_only(rdmult, rate) as u64)
            .wrapping_add((cur_sse << 4).wrapping_mul((1 << RDDIV_BITS) as u64)) as i64
    }

    #[inline]
    pub(super) fn compute_rd_thresh(rdmult: i32, total_mode_rate: i32, ref_best_rd: i64) -> i64 {
        let rd_thresh = get_rd_thresh_from_best_rd(
            ref_best_rd,
            1 << INTER_INTRA_RD_THRESH_SHIFT,
            INTER_INTRA_RD_THRESH_SCALE,
        );
        rd_thresh - rd_cost_rate_only(rdmult, total_mode_rate)
    }

    #[inline]
    pub(super) fn round_bd_sse(sse: u64, bd_round: i32) -> u64 {
        sse.wrapping_add((1 << bd_round >> 1) as u64) >> bd_round
    }

    #[inline]
    pub(super) fn wedge_sign_limit(sum_sq0: u64, sum_sq1: u64) -> i64 {
        (sum_sq0 as i64 - sum_sq1 as i64) * (1 << WEDGE_WEIGHT_BITS) as i64 / 2
    }

    #[inline]
    pub(super) fn split_qtr_bsize(bsize: BLOCK_SIZE) -> BLOCK_SIZE {
        let f_index = SPLIT_QTR[bsize as usize];
        c_assert!(
            f_index != BLOCK_INVALID,
            c"f_index != BLOCK_INVALID",
            c"upstream/aom/av1/encoder/compound_type.c",
            159,
            c"estimate_wedge_sign"
        );
        f_index
    }

    #[inline]
    pub(super) fn wedge_sign_from_quadrant_sse(esq: [[u32; 2]; 2]) -> i8 {
        let tl = esq[0][0] as i64 - esq[1][0] as i64;
        let br = esq[1][1] as i64 - esq[0][1] as i64;
        i8::from(tl + br > 0)
    }

    #[inline]
    pub(super) fn enable_wedge_search(
        source_variance: u32,
        disable_wedge_var_thresh: u32,
        cfg_enabled: bool,
    ) -> bool {
        source_variance > disable_wedge_var_thresh && cfg_enabled
    }

    #[derive(Copy, Clone)]
    pub(super) struct CompStatSnap {
        pub filter_int: u32,
        pub ref_frames: [MV_REFERENCE_FRAME; 2],
        pub mv_int: [u32; 2],
        pub is_global: [i32; 2],
        pub mode: PREDICTION_MODE,
        pub rate: [i32; 4],
        pub dist: [i64; 4],
        pub model_rate: [i32; 4],
        pub model_dist: [i64; 4],
        pub comp_rs2: [i32; 4],
    }

    #[derive(Copy, Clone)]
    pub(super) struct CompQuery {
        pub filter_int: u32,
        pub ref_frames: [MV_REFERENCE_FRAME; 2],
        pub mv_int: [u32; 2],
        pub is_global: [i32; 2],
        pub mode: PREDICTION_MODE,
        pub disable_interinter_wedge_newmv_search: bool,
        pub enable_fast_compound_mode_search: bool,
    }

    pub(super) struct CompCacheBuffers {
        pub comp_rate: [i32; 4],
        pub comp_dist: [i64; 4],
        pub comp_model_rate: [i32; 4],
        pub comp_model_dist: [i64; 4],
        pub comp_rs2: [i32; 4],
    }

    impl CompCacheBuffers {
        #[inline]
        pub(super) fn new_empty() -> Self {
            Self {
                comp_rate: [i32::MAX; 4],
                comp_dist: [i64::MAX; 4],
                comp_model_rate: [i32::MAX; 4],
                comp_model_dist: [i64::MAX; 4],
                comp_rs2: [i32::MAX; 4],
            }
        }

        #[inline]
        pub(super) fn backup(
            &mut self,
            cur_type: COMPOUND_TYPE,
            rate_sum: i32,
            dist_sum: i64,
            rd_stats: &RD_STATS,
            rs2: i32,
        ) {
            let idx = cur_type as usize;
            self.comp_rate[idx] = rd_stats.rate;
            self.comp_dist[idx] = rd_stats.dist;
            self.comp_model_rate[idx] = rate_sum;
            self.comp_model_dist[idx] = dist_sum;
            self.comp_rs2[idx] = rs2;
        }
    }

    pub(super) fn match_comp_rd_stat(
        st: &CompStatSnap,
        q: &CompQuery,
        bufs: &mut CompCacheBuffers,
    ) -> bool {
        if st.filter_int != q.filter_int {
            return false;
        }
        for i in 0..2 {
            if st.ref_frames[i] != q.ref_frames[i]
                || st.mv_int[i] != q.mv_int[i]
                || st.is_global[i] != q.is_global[i]
            {
                return false;
            }
        }
        let mut reuse_data = [true, true, false, false];
        let neither_newmv =
            have_newmv_in_inter_mode(q.mode) == 0 && have_newmv_in_inter_mode(st.mode) == 0;
        if neither_newmv || q.disable_interinter_wedge_newmv_search {
            reuse_data[COMPOUND_WEDGE as usize] = true;
        }
        if q.enable_fast_compound_mode_search || neither_newmv {
            reuse_data[COMPOUND_DIFFWTD as usize] = true;
        }
        for comp_type in (COMPOUND_AVERAGE as usize)..(COMPOUND_TYPES as usize) {
            if reuse_data[comp_type] {
                bufs.comp_rate[comp_type] = st.rate[comp_type];
                bufs.comp_dist[comp_type] = st.dist[comp_type];
                bufs.comp_model_rate[comp_type] = st.model_rate[comp_type];
                bufs.comp_model_dist[comp_type] = st.model_dist[comp_type];
                bufs.comp_rs2[comp_type] = st.comp_rs2[comp_type];
            }
        }
        true
    }

    pub(super) fn push_comp_avg_est_rd(
        top_comp_avg_est_rd: &mut [i64; 5],
        tmp_rd: i64,
        skip_lvl: i32,
    ) {
        if skip_lvl == 0 {
            return;
        }
        c_assert!(
            skip_lvl <= 3,
            c"skip_cmp_using_top_cmp_avg_est_rd_lvl <= 3",
            c"upstream/aom/av1/encoder/compound_type.c",
            742,
            c"push_comp_avg_est_rd"
        );
        let num_top_cand = NUM_COMP_MODE_SKIP_CAND[(skip_lvl - 1) as usize] as usize;
        c_assert!(
            num_top_cand <= 5,
            c"num_top_cand <= TOP_COMP_AVG_EST_RD_COUNT",
            c"upstream/aom/av1/encoder/compound_type.c",
            746,
            c"push_comp_avg_est_rd"
        );
        for i in 0..num_top_cand {
            if tmp_rd < top_comp_avg_est_rd[i] {
                for j in (i + 1..num_top_cand).rev() {
                    top_comp_avg_est_rd[j] = top_comp_avg_est_rd[j - 1];
                }
                top_comp_avg_est_rd[i] = tmp_rd;
                break;
            }
        }
    }

    pub(super) fn prune_comp_eval_using_comp_avg_est_rd(
        top_comp_avg_est_rd: &[i64; 5],
        tmp_rd: i64,
        ref_best_rd: i64,
        skip_lvl: i32,
    ) -> bool {
        if skip_lvl == 0 {
            return false;
        }
        c_assert!(
            skip_lvl <= 3,
            c"skip_cmp_using_top_cmp_avg_est_rd_lvl <= 3",
            c"upstream/aom/av1/encoder/compound_type.c",
            766,
            c"prune_comp_eval_using_comp_avg_est_rd"
        );
        let num_top_cand = NUM_COMP_MODE_SKIP_CAND[(skip_lvl - 1) as usize] as usize;
        c_assert!(
            num_top_cand <= 5,
            c"num_top_cand <= TOP_COMP_AVG_EST_RD_COUNT",
            c"upstream/aom/av1/encoder/compound_type.c",
            770,
            c"prune_comp_eval_using_comp_avg_est_rd"
        );
        let last = top_comp_avg_est_rd[num_top_cand - 1];
        if last == i64::MAX || ref_best_rd == i64::MAX {
            return false;
        }
        tmp_rd > last
    }

    pub(super) fn compute_valid_comp_types(
        mode_search_mask: i32,
        enable_dist_wtd_comp: bool,
        use_dist_wtd_comp_flag: i32,
        masked_compound_used: bool,
        enable_wedge_interinter: bool,
        enable_diff_wtd_comp: bool,
        mut is_used: impl FnMut(COMPOUND_TYPE) -> bool,
    ) -> ([COMPOUND_TYPE; 4], usize) {
        let mut valid = [
            COMPOUND_AVERAGE as COMPOUND_TYPE,
            COMPOUND_DISTWTD as COMPOUND_TYPE,
            COMPOUND_WEDGE as COMPOUND_TYPE,
            COMPOUND_DIFFWTD as COMPOUND_TYPE,
        ];
        let mut count = 0usize;
        let try_average = (mode_search_mask & (1 << COMPOUND_AVERAGE as i32)) != 0;
        let try_distwtd = (mode_search_mask & (1 << COMPOUND_DISTWTD as i32)) != 0
            && enable_dist_wtd_comp
            && use_dist_wtd_comp_flag != DIST_WTD_COMP_DISABLED as i32;

        for comp_type in (COMPOUND_AVERAGE as i32)..=(COMPOUND_DISTWTD as i32) {
            let ok = if comp_type == COMPOUND_AVERAGE as i32 {
                try_average
            } else {
                try_distwtd
            };
            if ok && is_used(comp_type as COMPOUND_TYPE) {
                valid[count] = comp_type as COMPOUND_TYPE;
                count += 1;
            }
        }
        if masked_compound_used {
            let enable_masked = [enable_wedge_interinter, enable_diff_wtd_comp];
            for comp_type in (COMPOUND_WEDGE as i32)..=(COMPOUND_DIFFWTD as i32) {
                if (mode_search_mask & (1 << comp_type)) != 0
                    && is_used(comp_type as COMPOUND_TYPE)
                    && enable_masked[(comp_type - COMPOUND_WEDGE as i32) as usize]
                {
                    valid[count] = comp_type as COMPOUND_TYPE;
                    count += 1;
                }
            }
        }
        (valid, count)
    }

    pub(super) fn calc_masked_type_cost(
        comp_group_idx_cost: [i32; 2],
        comp_idx_cost: [i32; 2],
        compound_type_cost: [i32; 2],
        masked_compound_used: bool,
    ) -> [i32; 4] {
        let mut cost = [0_i32; 4];
        if masked_compound_used {
            cost[COMPOUND_AVERAGE as usize] += comp_group_idx_cost[0];
            cost[COMPOUND_DISTWTD as usize] += cost[COMPOUND_AVERAGE as usize];
            cost[COMPOUND_WEDGE as usize] += comp_group_idx_cost[1];
            cost[COMPOUND_DIFFWTD as usize] += cost[COMPOUND_WEDGE as usize];
        }
        cost[COMPOUND_AVERAGE as usize] += comp_idx_cost[1];
        cost[COMPOUND_DISTWTD as usize] += comp_idx_cost[0];
        cost[COMPOUND_WEDGE as usize] += compound_type_cost[0];
        cost[COMPOUND_DIFFWTD as usize] += compound_type_cost[1];
        cost
    }

    #[inline]
    pub(super) fn get_interinter_compound_mask_rate(
        compound_type: COMPOUND_TYPE,
        is_wedge_used: bool,
        wedge_idx_cost: i32,
    ) -> i32 {
        if u32::from(compound_type) == COMPOUND_WEDGE {
            if is_wedge_used {
                (1 << AV1_PROB_COST_SHIFT) + wedge_idx_cost
            } else {
                0
            }
        } else {
            c_assert!(
                u32::from(compound_type) == COMPOUND_DIFFWTD,
                c"compound_type == COMPOUND_DIFFWTD",
                c"upstream/aom/av1/encoder/compound_type.c",
                1037,
                c"get_interinter_compound_mask_rate"
            );
            1 << AV1_PROB_COST_SHIFT
        }
    }

    #[inline]
    pub(super) fn save_mask_search_results(this_mode: PREDICTION_MODE, reuse_level: i32) -> bool {
        reuse_level != 0 || u32::from(this_mode) == NEW_NEWMV
    }

    #[inline]
    pub(super) fn should_prune_diffwtd_by_comp_avg(
        cur_rd: i64,
        ref_best_rd: i64,
        prune_level: usize,
    ) -> bool {
        if cur_rd == i64::MAX {
            return false;
        }
        let mul = COMP_TYPE_RD_THRESHOLD_MUL[prune_level] as i64;
        let div = COMP_TYPE_RD_THRESHOLD_DIV[prune_level] as i64;
        (cur_rd / div) * mul >= ref_best_rd
    }

    #[inline]
    pub(super) fn fast_wedge_mask_step(
        wedge_mask: i32,
        best_mask_index: i32,
        wedge_mask_size: i32,
    ) -> Option<(i32, i32)> {
        const IDX_BEFORE_ASYM_OBLIQUE: i32 = 7;
        const LAST_OBLIQUE_SYM_IDX: i32 = 3;
        const ASYM_MASK_IDX: [i32; 4] = [7, 11, 13, 9];
        if wedge_mask == IDX_BEFORE_ASYM_OBLIQUE {
            if best_mask_index > LAST_OBLIQUE_SYM_IDX {
                return None;
            }
            let next_base = ASYM_MASK_IDX[best_mask_index as usize];
            return Some((next_base + 1, next_base + 3));
        }
        Some((wedge_mask + 1, wedge_mask_size))
    }

    pub(super) fn pick_wedge_search(
        wedge_types: i8,
        rdmult: i32,
        wedge_idx_costs: &[i32],
        mut eval_wedge: impl FnMut(i8) -> (i8, u64, i32, i64),
    ) -> (i64, i8, i8, u64) {
        let mut best_rd = i64::MAX;
        let mut best_idx = 0_i8;
        let mut best_sign = 0_i8;
        let mut best_sse = 0_u64;
        for wedge_index in 0..wedge_types {
            let (wedge_sign, sse, mut rate, dist) = eval_wedge(wedge_index);
            rate += wedge_idx_costs[wedge_index as usize];
            let rd = rd_cost(rdmult, rate, dist);
            if rd < best_rd {
                best_idx = wedge_index;
                best_sign = wedge_sign;
                best_rd = rd;
                best_sse = sse;
            }
        }
        let adjusted = best_rd - rd_cost_rate_only(rdmult, wedge_idx_costs[best_idx as usize]);
        (adjusted, best_sign, best_idx, best_sse)
    }

    #[inline]
    pub(super) fn comp_group_and_idx_bits(cur_type: COMPOUND_TYPE) -> (u8, u8) {
        let group = u8::from(u32::from(cur_type) >= COMPOUND_WEDGE);
        let idx = u8::from(u32::from(cur_type) != COMPOUND_DISTWTD);
        (group, idx)
    }

    pub(super) enum CompOp<'b> {
        WedgeTypesLookup(BLOCK_SIZE),
        RefFrameType,
        CompContexts,
        BuildInterPredToTmpBuf(BLOCK_SIZE),
        BuildInterPredOrigDst(BLOCK_SIZE, i32, i32),
        RestoreDstOrig(i32),
        RestoreDstTmp,
        ReadArgsInterIntraMode,
        WriteArgsInterIntraMode(INTERINTRA_MODE),
        BuildIntraForInterIntra(BLOCK_SIZE),
        CombineInterIntraFromTmp(BLOCK_SIZE),
        CombineInterIntraFromDst(BLOCK_SIZE),
        ModelRdSb(BLOCK_SIZE, usize),
        EstimateYrdForSb(BLOCK_SIZE, i64, &'b mut RD_STATS),
        SkipTxfmCtx,
        SubInterIntraResiduals(
            BLOCK_SIZE,
            &'b mut MaybeUninit<Aligned32<[i16; 16384]>>,
            &'b mut MaybeUninit<Aligned32<[i16; 16384]>>,
        ),
        WedgeSseModelRdBuf(
            BLOCK_SIZE,
            i8,
            &'b MaybeUninit<Aligned32<[i16; 16384]>>,
            &'b MaybeUninit<Aligned32<[i16; 16384]>>,
        ),
        CompoundSingleMotionSearch(BLOCK_SIZE, int_mv),
        GetInterPredsMaskedCompound(BLOCK_SIZE),
        WedgeQuadrantSse(BLOCK_SIZE),
        PrepareWedgeRes0(BLOCK_SIZE, &'b mut MaybeUninit<Aligned32<[i16; 16384]>>),
        WedgeSseModelRdSelf(BLOCK_SIZE, i8, i8),
        WedgeSignSseModelRdSelf(
            BLOCK_SIZE,
            i8,
            &'b MaybeUninit<Aligned32<[i16; 16384]>>,
            i64,
        ),
        DiffWtdMaskSse(BLOCK_SIZE, u8, &'b mut MaybeUninit<Aligned16<[u8; 32768]>>),
        CopyScratchSegMask(BLOCK_SIZE, &'b MaybeUninit<Aligned16<[u8; 32768]>>),
        TxfmRdGateLevel(BLOCK_SIZE),
        CheckTxfmEval(BLOCK_SIZE, i64, i64, i32),
        ComputeSsePlaneY(BLOCK_SIZE),
        InterInterCompoundMotionSearch(BLOCK_SIZE, PREDICTION_MODE),
        BuildWedgeInterPredFromBuf(BLOCK_SIZE),
        MbmiMatchesCurMv,
        ReadMbmiUnions,
        ReadCompStatUnions(usize),
        GlobalMvFlags,
        FillDistWtdSegMask,
        FillConstSegMask(u8),
        BuildSingleInterPreds(BLOCK_SIZE),
        ComputePredsMse(BLOCK_SIZE),
    }

    pub(super) enum CompOut {
        Unit,
        Int(i32),
        I64(i64),
        U32(u32),
        Bool(bool),
        Contexts(usize, usize),
        InterIntraMode(INTERINTRA_MODE),
        ModelRd(i32, i64),
        SingleMotion(int_mv, i32, bool),
        WedgeEval(i8, u64, i32, i64),
        Quadrants([[u32; 2]; 2]),
        Unions(u32, [u32; 2]),
        GlobalFlags([i32; 2]),
    }

    #[inline(always)]
    fn c_int(env: &mut super::env::CompEnv<'_>, op: CompOp<'_>) -> i32 {
        match env.exec(op) {
            CompOut::Int(v) => v,
            _ => unreachable!(),
        }
    }

    #[inline(always)]
    fn c_i64(env: &mut super::env::CompEnv<'_>, op: CompOp<'_>) -> i64 {
        match env.exec(op) {
            CompOut::I64(v) => v,
            _ => unreachable!(),
        }
    }

    #[inline]
    fn estimate_yrd_for_sb(
        env: &mut super::env::CompEnv<'_>,
        bs: BLOCK_SIZE,
        ref_best_rd: i64,
        rd_stats: &mut RD_STATS,
    ) -> i64 {
        if ref_best_rd < 0 {
            return i64::MAX;
        }
        let rd = c_i64(env, CompOp::EstimateYrdForSb(bs, ref_best_rd, rd_stats));
        if rd != i64::MAX {
            let ctx = c_int(env, CompOp::SkipTxfmCtx) as usize;
            let costs = env.state_mut().2.mode_costs.skip_txfm_cost[ctx];
            if rd_stats.skip_txfm != 0 {
                rd_stats.rate = costs[1];
            } else {
                rd_stats.rate += costs[0];
            }
        }
        rd
    }

    #[inline]
    fn pick_interintra_wedge(env: &mut super::env::CompEnv<'_>, bs: BLOCK_SIZE) -> i64 {
        c_assert!(
            av1_is_wedge_used(bs) != 0,
            c"av1_is_wedge_used(bsize)",
            c"upstream/aom/av1/encoder/compound_type.c",
            399,
            c"pick_interintra_wedge"
        );
        c_assert!(
            env.seq_and_sf().0.enable_interintra_compound != 0,
            c"cpi->common.seq_params->enable_interintra_compound",
            c"upstream/aom/av1/encoder/compound_type.c",
            400,
            c"pick_interintra_wedge"
        );
        c_assert!(
            (1_i32 << i32::from(num_pels_log2_lookup[bs as usize])) >= 64,
            c"N >= 64",
            c"upstream/aom/av1/encoder/compound_type.c",
            271,
            c"pick_wedge_fixed_sign"
        );
        let mut r1 = MaybeUninit::<Aligned32<[i16; 16384]>>::uninit();
        let mut d10 = MaybeUninit::<Aligned32<[i16; 16384]>>::uninit();
        env.exec(CompOp::SubInterIntraResiduals(bs, &mut r1, &mut d10));
        let wt = c_int(env, CompOp::WedgeTypesLookup(bs)) as i8;
        let (rdmult, idx_costs) = {
            let (_, _, x, _, _) = env.state_mut();
            (x.rdmult, x.mode_costs.wedge_idx_cost[bs as usize])
        };
        let (rd, _, idx, _) = pick_wedge_search(wt, rdmult, &idx_costs, |wi| {
            match env.exec(CompOp::WedgeSseModelRdBuf(bs, wi, &r1, &d10)) {
                CompOut::WedgeEval(_, sse, r, d) => (0, sse, r, d),
                _ => unreachable!(),
            }
        });
        env.state_mut().3.interintra_wedge_index = idx;
        rd
    }

    #[inline]
    fn pick_interinter_wedge(
        env: &mut super::env::CompEnv<'_>,
        bs: BLOCK_SIZE,
        fast_sign: bool,
    ) -> (i64, u64) {
        let wt = c_int(env, CompOp::WedgeTypesLookup(bs)) as i8;
        let (rdmult, idx_costs) = {
            let (_, _, x, _, _) = env.state_mut();
            (x.rdmult, x.mode_costs.wedge_idx_cost[bs as usize])
        };
        let n = 1_i32 << i32::from(num_pels_log2_lookup[bs as usize]);
        let (rd, sign, idx, sse) = if fast_sign {
            let esq = match env.exec(CompOp::WedgeQuadrantSse(bs)) {
                CompOut::Quadrants(q) => q,
                _ => unreachable!(),
            };
            let ws = wedge_sign_from_quadrant_sse(esq);
            c_assert!(
                n >= 64,
                c"N >= 64",
                c"upstream/aom/av1/encoder/compound_type.c",
                271,
                c"pick_wedge_fixed_sign"
            );
            pick_wedge_search(wt, rdmult, &idx_costs, |wi| {
                match env.exec(CompOp::WedgeSseModelRdSelf(bs, wi, ws)) {
                    CompOut::WedgeEval(_, s, r, d) => (ws, s, r, d),
                    _ => unreachable!(),
                }
            })
        } else {
            c_assert!(
                n >= 64,
                c"N >= 64",
                c"upstream/aom/av1/encoder/compound_type.c",
                200,
                c"pick_wedge"
            );
            let mut res0 = MaybeUninit::<Aligned32<[i16; 16384]>>::uninit();
            let lim = c_i64(env, CompOp::PrepareWedgeRes0(bs, &mut res0));
            pick_wedge_search(wt, rdmult, &idx_costs, |wi| {
                match env.exec(CompOp::WedgeSignSseModelRdSelf(bs, wi, &res0, lim)) {
                    CompOut::WedgeEval(ws, s, r, d) => (ws, s, r, d),
                    _ => unreachable!(),
                }
            })
        };
        let (_, _, _, mbmi, _) = env.state_mut();
        mbmi.interinter_comp.wedge_sign = sign;
        mbmi.interinter_comp.wedge_index = idx;
        (rd, sse)
    }

    #[inline]
    fn pick_interinter_seg(env: &mut super::env::CompEnv<'_>, bs: BLOCK_SIZE) -> (i64, u64) {
        let mut sm = MaybeUninit::<Aligned16<[u8; 32768]>>::uninit();
        let rdmult = env.state_mut().2.rdmult;
        let (mut brd, mut bmt, mut bsse) = (i64::MAX, 0u8, u64::MAX);
        for mt in 0..DIFFWTD_MASK_TYPES as u8 {
            let (_, sse, r, d) = match env.exec(CompOp::DiffWtdMaskSse(bs, mt, &mut sm)) {
                CompOut::WedgeEval(a, b, c, d) => (a, b, c, d),
                _ => unreachable!(),
            };
            let rd0 = rd_cost(rdmult, r, d);
            if rd0 < brd {
                bmt = mt;
                brd = rd0;
                bsse = sse;
            }
        }
        env.state_mut().3.interinter_comp.mask_type = bmt;
        if u32::from(bmt) == DIFFWTD_38_INV {
            env.exec(CompOp::CopyScratchSegMask(bs, &sm));
        }
        (brd, bsse)
    }

    #[inline]
    fn find_comp_rd_in_stats(
        env: &mut super::env::CompEnv<'_>,
        bufs: &mut CompCacheBuffers,
    ) -> Option<i32> {
        let (filter_int, mv_int) = match env.exec(CompOp::ReadMbmiUnions) {
            CompOut::Unions(f, m) => (f, m),
            _ => unreachable!(),
        };
        let is_global = match env.exec(CompOp::GlobalMvFlags) {
            CompOut::GlobalFlags(g) => g,
            _ => unreachable!(),
        };
        let (q, count) = {
            let (_, sf, x, mbmi, _) = env.state_mut();
            (
                CompQuery {
                    filter_int,
                    ref_frames: mbmi.ref_frame,
                    mv_int,
                    is_global,
                    mode: mbmi.mode,
                    disable_interinter_wedge_newmv_search: sf
                        .inter_sf
                        .disable_interinter_wedge_newmv_search
                        != 0,
                    enable_fast_compound_mode_search: sf.inter_sf.enable_fast_compound_mode_search
                        != 0,
                },
                x.comp_rd_stats_idx,
            )
        };
        for j in 0..count {
            let (sf_int, smv_int) = match env.exec(CompOp::ReadCompStatUnions(j as usize)) {
                CompOut::Unions(f, m) => (f, m),
                _ => unreachable!(),
            };
            let snap = {
                let st = &env.state_mut().2.comp_rd_stats[j as usize];
                CompStatSnap {
                    filter_int: sf_int,
                    ref_frames: st.ref_frames,
                    mv_int: smv_int,
                    is_global: st.is_global,
                    mode: st.mode,
                    rate: st.rate,
                    dist: st.dist,
                    model_rate: st.model_rate,
                    model_dist: st.model_dist,
                    comp_rs2: st.comp_rs2,
                }
            };
            if match_comp_rd_stat(&snap, &q, bufs) {
                return Some(j);
            }
        }
        None
    }

    #[inline]
    fn save_comp_rd_search_stat(
        env: &mut super::env::CompEnv<'_>,
        cur_mv: &[int_mv; 2],
        cache: &CompCacheBuffers,
    ) {
        let is_global = match env.exec(CompOp::GlobalMvFlags) {
            CompOut::GlobalFlags(g) => g,
            _ => unreachable!(),
        };
        let (_, _, x, mbmi, _) = env.state_mut();
        let off = x.comp_rd_stats_idx;
        if off < MAX_COMP_RD_STATS {
            let rs = &mut x.comp_rd_stats[off as usize];
            rs.rate = cache.comp_rate;
            rs.dist = cache.comp_dist;
            rs.model_rate = cache.comp_model_rate;
            rs.model_dist = cache.comp_model_dist;
            rs.comp_rs2 = cache.comp_rs2;
            rs.mv = *cur_mv;
            rs.ref_frames = mbmi.ref_frame;
            rs.mode = mbmi.mode;
            rs.filter = mbmi.interp_filters;
            rs.ref_mv_idx = i32::from(mbmi.ref_mv_idx());
            rs.is_global = is_global;
            rs.interinter_comp = mbmi.interinter_comp;
            x.comp_rd_stats_idx = off + 1;
        }
    }

    #[inline]
    fn prune_mode_by_skip_rd(
        env: &mut super::env::CompEnv<'_>,
        bsize: BLOCK_SIZE,
        ref_skip_rd: i64,
        mode_rate: i32,
    ) -> bool {
        let gate = c_int(env, CompOp::TxfmRdGateLevel(bsize));
        if gate != 0 {
            let sse_y = c_i64(env, CompOp::ComputeSsePlaneY(bsize));
            let rdmult = env.state_mut().2.rdmult;
            let skip_rd = rd_cost(rdmult, mode_rate, sse_y << 4);
            return c_int(
                env,
                CompOp::CheckTxfmEval(bsize, ref_skip_rd, skip_rd, gate),
            ) != 0;
        }
        true
    }

    #[inline]
    fn compute_best_interintra_mode(
        env: &mut super::env::CompEnv<'_>,
        interintra_mode_cost: &[i32; 4],
        best_interintra_mode: &mut INTERINTRA_MODE,
        best_interintra_rd: &mut i64,
        interintra_mode: INTERINTRA_MODE,
        bsize: BLOCK_SIZE,
    ) {
        env.state_mut().3.interintra_mode = interintra_mode;
        let rmode = interintra_mode_cost[interintra_mode as usize];
        env.exec(CompOp::BuildIntraForInterIntra(bsize));
        env.exec(CompOp::CombineInterIntraFromTmp(bsize));
        let (rate, dist) =
            match env.exec(CompOp::ModelRdSb(bsize, MODELRD_TYPE_INTERINTRA as usize)) {
                CompOut::ModelRd(r, d) => (r, d),
                _ => unreachable!(),
            };
        let rdmult = env.state_mut().2.rdmult;
        let rd = rd_cost(rdmult, rate + rmode, dist);
        if rd < *best_interintra_rd {
            *best_interintra_rd = rd;
            *best_interintra_mode = interintra_mode;
        }
    }

    pub(super) fn handle_inter_intra_mode(
        env: &mut super::env::CompEnv<'_>,
        bsize: BLOCK_SIZE,
        ref_best_rd: i64,
        rate_mv: &mut i32,
        tmp_rate2: &mut i32,
    ) -> i32 {
        let is_wedge_used = av1_is_wedge_used(bsize) != 0;
        let (
            try_smooth_interintra,
            try_wedge_interintra,
            interintra_mode_cost,
            wedge_ii_cost,
            rdmult,
            reuse_flag,
            skip_smooth,
            fast_ii_wedge,
        ) = {
            let (oxcf, sf, x, _, _) = env.state_mut();
            let try_smooth = oxcf.comp_type_cfg.enable_smooth_interintra;
            let try_wedge = is_wedge_used
                && enable_wedge_search(
                    x.source_variance,
                    sf.inter_sf.disable_interintra_wedge_var_thresh,
                    oxcf.comp_type_cfg.enable_interintra_wedge,
                );
            let sg = size_group_lookup[bsize as usize] as usize;
            (
                try_smooth,
                try_wedge,
                x.mode_costs.interintra_mode_cost[sg],
                x.mode_costs.wedge_interintra_cost[bsize as usize],
                x.rdmult,
                sf.inter_sf.reuse_inter_intra_mode != 0,
                !oxcf.intra_mode_cfg.enable_smooth_intra || sf.intra_sf.disable_smooth_intra != 0,
                sf.inter_sf.fast_interintra_wedge_search != 0,
            )
        };

        env.state_mut().3.ref_frame[1] = NONE_FRAME as MV_REFERENCE_FRAME;
        env.exec(CompOp::BuildInterPredToTmpBuf(bsize));
        let num_planes = num_planes_from_seq(env.seq_and_sf().0);
        env.exec(CompOp::RestoreDstOrig(num_planes));
        env.state_mut().3.ref_frame[1] = INTRA_FRAME as MV_REFERENCE_FRAME;

        let mut best_interintra_mode = match env.exec(CompOp::ReadArgsInterIntraMode) {
            CompOut::InterIntraMode(m) => m,
            _ => unreachable!(),
        };
        let mut best_interintra_rd_nowedge = i64::MAX;
        let mut best_mode_rate = i32::MAX;

        if try_smooth_interintra {
            env.state_mut().3.set_use_wedge_interintra(0);
            if !reuse_flag || u32::from(best_interintra_mode) == INTERINTRA_MODES {
                let mut best_interintra_rd = i64::MAX;
                for cur_mode in 0..INTERINTRA_MODES as u8 {
                    if !(skip_smooth && u32::from(cur_mode) == II_SMOOTH_PRED) {
                        compute_best_interintra_mode(
                            env,
                            &interintra_mode_cost,
                            &mut best_interintra_mode,
                            &mut best_interintra_rd,
                            cur_mode,
                            bsize,
                        );
                    }
                }
                env.exec(CompOp::WriteArgsInterIntraMode(best_interintra_mode));
            }
            c_assert!(
                try_smooth_interintra || u32::from(best_interintra_mode) != II_SMOOTH_PRED,
                c"IMPLIES(!cpi->oxcf.comp_type_cfg.enable_smooth_interintra, *best_interintra_mode != II_SMOOTH_PRED)",
                c"upstream/aom/av1/encoder/compound_type.c",
                578,
                c"handle_smooth_inter_intra_mode"
            );
            let mode_reuse = reuse_flag || u32::from(best_interintra_mode) != INTERINTRA_MODES;
            if mode_reuse || u32::from(best_interintra_mode) != INTERINTRA_MODES - 1 {
                env.state_mut().3.interintra_mode = best_interintra_mode;
                env.exec(CompOp::BuildIntraForInterIntra(bsize));
                env.exec(CompOp::CombineInterIntraFromTmp(bsize));
            }
            let mut rd_stats = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            let rmode = interintra_mode_cost[best_interintra_mode as usize]
                + if is_wedge_used { wedge_ii_cost[0] } else { 0 };
            let total_mode_rate = rmode + *rate_mv;
            let rd_thresh = compute_rd_thresh(rdmult, total_mode_rate, ref_best_rd);
            if estimate_yrd_for_sb(env, bsize, rd_thresh, &mut rd_stats) == i64::MAX {
                return IGNORE_MODE;
            }
            best_interintra_rd_nowedge =
                rd_cost(rdmult, total_mode_rate + rd_stats.rate, rd_stats.dist);
            best_mode_rate = rmode;
            if ref_best_rd < i64::MAX
                && (best_interintra_rd_nowedge >> INTER_INTRA_RD_THRESH_SHIFT)
                    * INTER_INTRA_RD_THRESH_SCALE as i64
                    > ref_best_rd
            {
                return IGNORE_MODE;
            }
        }

        let mut best_interintra_rd_wedge = i64::MAX;
        let mv0 = env.state_mut().3.mv[0];
        let mut tmp_mv = mv0;
        let mut tmp_rate_mv = 0;
        let mut rate_overhead = 0;

        if try_wedge_interintra {
            env.state_mut().3.set_use_wedge_interintra(1);
            if !fast_ii_wedge {
                let mut best_total_rd = i64::MAX;
                let mut best_mode = 0i32;
                let mut best_wedge_index = 0i32;
                for mode in 0..INTERINTRA_MODES as u8 {
                    env.state_mut().3.interintra_mode = mode;
                    env.exec(CompOp::BuildIntraForInterIntra(bsize));
                    let rd = pick_interintra_wedge(env, bsize);
                    let (wi, wi_cost) = {
                        let (_, _, x, mbmi, _) = env.state_mut();
                        let wi = mbmi.interintra_wedge_index as usize;
                        (wi, x.mode_costs.wedge_idx_cost[bsize as usize][wi])
                    };
                    let ro = interintra_mode_cost[mode as usize] + wi_cost;
                    let total_rd = rd + rd_cost_rate_only(rdmult, ro);
                    if total_rd < best_total_rd {
                        best_total_rd = total_rd;
                        best_interintra_rd_wedge = rd;
                        best_mode = i32::from(mode);
                        best_wedge_index = wi as i32;
                    }
                }
                {
                    let (_, _, _, mbmi, _) = env.state_mut();
                    mbmi.interintra_mode = best_mode as INTERINTRA_MODE;
                    mbmi.interintra_wedge_index = best_wedge_index as i8;
                }
                if best_mode != (INTERINTRA_MODES - 1) as i32 {
                    env.exec(CompOp::BuildIntraForInterIntra(bsize));
                }
            } else if !try_smooth_interintra {
                if u32::from(best_interintra_mode) == INTERINTRA_MODES {
                    let last_mode = (INTERINTRA_MODES - 1) as INTERINTRA_MODE;
                    env.state_mut().3.interintra_mode = last_mode;
                    best_interintra_mode = last_mode;
                    env.exec(CompOp::BuildIntraForInterIntra(bsize));
                    best_interintra_rd_wedge = pick_interintra_wedge(env, bsize);
                    for cur_mode in 0..INTERINTRA_MODES as u8 {
                        compute_best_interintra_mode(
                            env,
                            &interintra_mode_cost,
                            &mut best_interintra_mode,
                            &mut best_interintra_rd_wedge,
                            cur_mode,
                            bsize,
                        );
                    }
                    env.exec(CompOp::WriteArgsInterIntraMode(best_interintra_mode));
                    env.state_mut().3.interintra_mode = best_interintra_mode;
                    if best_interintra_mode != last_mode {
                        env.exec(CompOp::BuildIntraForInterIntra(bsize));
                    }
                } else {
                    env.state_mut().3.interintra_mode = best_interintra_mode;
                    env.exec(CompOp::BuildIntraForInterIntra(bsize));
                    best_interintra_rd_wedge = pick_interintra_wedge(env, bsize);
                }
            } else {
                best_interintra_rd_wedge = pick_interintra_wedge(env, bsize);
            }

            let (cur_mode, wi_cost) = {
                let (_, _, x, mbmi, _) = env.state_mut();
                let cur_ii_mode = mbmi.interintra_mode as usize;
                let cur_wi = mbmi.interintra_wedge_index as usize;
                (
                    mbmi.mode,
                    interintra_mode_cost[cur_ii_mode]
                        + x.mode_costs.wedge_idx_cost[bsize as usize][cur_wi]
                        + wedge_ii_cost[1],
                )
            };
            rate_overhead = wi_cost;
            best_interintra_rd_wedge += rd_cost_rate_only(rdmult, rate_overhead + *rate_mv);

            let mut rd = i64::MAX;
            if have_newmv_in_inter_mode(cur_mode) != 0 {
                let (new_mv, new_rate_mv, changed) =
                    match env.exec(CompOp::CompoundSingleMotionSearch(bsize, tmp_mv)) {
                        CompOut::SingleMotion(m, r, c) => (m, r, c),
                        _ => unreachable!(),
                    };
                tmp_mv = new_mv;
                tmp_rate_mv = new_rate_mv;
                if changed {
                    {
                        let (_, _, _, mbmi, _) = env.state_mut();
                        mbmi.mv[0] = tmp_mv;
                        mbmi.ref_frame[1] = NONE_FRAME as MV_REFERENCE_FRAME;
                    }
                    env.exec(CompOp::BuildInterPredOrigDst(
                        bsize,
                        AOM_PLANE_Y,
                        AOM_PLANE_Y,
                    ));
                    env.state_mut().3.ref_frame[1] = INTRA_FRAME as MV_REFERENCE_FRAME;
                    env.exec(CompOp::CombineInterIntraFromDst(bsize));
                    let (rate_sum, dist_sum) = match env.exec(CompOp::ModelRdSb(
                        bsize,
                        MODELRD_TYPE_MASKED_COMPOUND as usize,
                    )) {
                        CompOut::ModelRd(r, d) => (r, d),
                        _ => unreachable!(),
                    };
                    rd = rd_cost(rdmult, tmp_rate_mv + rate_overhead + rate_sum, dist_sum);
                }
            }
            if rd >= best_interintra_rd_wedge {
                tmp_mv = mv0;
                tmp_rate_mv = *rate_mv;
                env.exec(CompOp::CombineInterIntraFromTmp(bsize));
            }
            let mut rd_stats = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            let mode_rd = rd_cost_rate_only(rdmult, rate_overhead + tmp_rate_mv);
            let tmp_rd_thresh = best_interintra_rd_nowedge - mode_rd;
            if estimate_yrd_for_sb(env, bsize, tmp_rd_thresh, &mut rd_stats) != i64::MAX {
                best_interintra_rd_wedge = rd_cost(
                    rdmult,
                    rate_overhead + tmp_rate_mv + rd_stats.rate,
                    rd_stats.dist,
                );
            } else if best_interintra_rd_wedge == i64::MAX {
                return IGNORE_MODE;
            } else {
                best_interintra_rd_wedge = i64::MAX;
            }
        }

        if best_interintra_rd_nowedge == i64::MAX && best_interintra_rd_wedge == i64::MAX {
            return IGNORE_MODE;
        }
        if best_interintra_rd_wedge < best_interintra_rd_nowedge {
            env.state_mut().3.mv[0] = tmp_mv;
            *tmp_rate2 += tmp_rate_mv - *rate_mv;
            *rate_mv = tmp_rate_mv;
            best_mode_rate = rate_overhead;
        } else if try_smooth_interintra && try_wedge_interintra {
            {
                let (_, _, _, mbmi, _) = env.state_mut();
                mbmi.set_use_wedge_interintra(0);
                mbmi.interintra_mode = best_interintra_mode;
                mbmi.mv[0] = mv0;
            }
            env.exec(CompOp::BuildInterPredOrigDst(
                bsize,
                AOM_PLANE_Y,
                AOM_PLANE_Y,
            ));
        }
        *tmp_rate2 += best_mode_rate;
        if num_planes > 1 {
            env.exec(CompOp::BuildInterPredOrigDst(
                bsize,
                AOM_PLANE_U,
                num_planes - 1,
            ));
        }
        0
    }

    #[allow(clippy::too_many_arguments)]
    fn masked_compound_type_rd(
        env: &mut super::env::CompEnv<'_>,
        cur_mv: &[int_mv; 2],
        bsize: BLOCK_SIZE,
        this_mode: PREDICTION_MODE,
        rs2: &mut i32,
        rate_mv: i32,
        out_rate_mv: &mut i32,
        mode_rate: i32,
        rd_thresh: i64,
        calc_pred_masked_compound: &mut bool,
        cache: &mut CompCacheBuffers,
        comp_best_model_rd: i64,
        comp_model_rd_cur: &mut i64,
        ref_skip_rd: i64,
        enable_masked_compound: bool,
    ) -> i64 {
        let (compound_type, fast_wedge_sign, disable_wedge_newmv, prune_by_model_rd) = {
            let (_, sf, _, mbmi, _) = env.state_mut();
            (
                mbmi.interinter_comp.type_0,
                sf.inter_sf.fast_wedge_sign_estimate != 0,
                sf.inter_sf.disable_interinter_wedge_newmv_search != 0,
                sf.inter_sf.prune_comp_type_by_model_rd != 0,
            )
        };
        c_assert!(
            u32::from(compound_type) == COMPOUND_WEDGE
                || u32::from(compound_type) == COMPOUND_DIFFWTD,
            c"compound_type == COMPOUND_WEDGE || compound_type == COMPOUND_DIFFWTD",
            c"upstream/aom/av1/encoder/compound_type.c",
            1098,
            c"masked_compound_type_rd"
        );
        if *calc_pred_masked_compound {
            env.exec(CompOp::GetInterPredsMaskedCompound(bsize));
            *calc_pred_masked_compound = false;
        }
        let (mut best_rd_cur, cur_sse) = if u32::from(compound_type) == COMPOUND_WEDGE {
            c_assert!(
                is_interinter_compound_used(COMPOUND_WEDGE as COMPOUND_TYPE, bsize) != 0,
                c"is_interinter_compound_used(COMPOUND_WEDGE, bsize)",
                c"upstream/aom/av1/encoder/compound_type.c",
                315,
                c"pick_interinter_wedge"
            );
            c_assert!(
                enable_masked_compound,
                c"cpi->common.seq_params->enable_masked_compound",
                c"upstream/aom/av1/encoder/compound_type.c",
                316,
                c"pick_interinter_wedge"
            );
            pick_interinter_wedge(env, bsize, fast_wedge_sign)
        } else {
            pick_interinter_seg(env, bsize)
        };

        let (mask_rate, rdmult) = {
            let (_, _, x, mbmi, _) = env.state_mut();
            let mbmi_bsize = mbmi.bsize;
            let wedge_idx = mbmi.interinter_comp.wedge_index;
            let wedge_used = av1_is_wedge_used(mbmi_bsize) != 0;
            let mr = get_interinter_compound_mask_rate(
                compound_type,
                wedge_used,
                if u32::from(compound_type) == COMPOUND_WEDGE && wedge_used {
                    x.mode_costs.wedge_idx_cost[mbmi_bsize as usize][wedge_idx as usize]
                } else {
                    0
                },
            );
            (mr, x.rdmult)
        };
        *rs2 += mask_rate;
        best_rd_cur += rd_cost_rate_only(rdmult, *rs2 + rate_mv);
        c_assert!(
            cur_sse != u64::MAX,
            c"cur_sse != UINT64_MAX",
            c"upstream/aom/av1/encoder/compound_type.c",
            1121,
            c"masked_compound_type_rd"
        );
        let skip_rd_cur = skip_rd_cost(rdmult, *rs2 + rate_mv, cur_sse);
        let mode_rd = rd_cost_rate_only(rdmult, *rs2 + mode_rate);
        if mode_rd > rd_thresh {
            *comp_model_rd_cur = i64::MAX;
            return i64::MAX;
        }
        let gate = c_int(env, CompOp::TxfmRdGateLevel(bsize));
        if gate != 0
            && c_int(
                env,
                CompOp::CheckTxfmEval(bsize, ref_skip_rd, skip_rd_cur, gate),
            ) == 0
        {
            *comp_model_rd_cur = i64::MAX;
            return i64::MAX;
        }

        let ct_idx = compound_type as usize;
        if cache.comp_rate[ct_idx] == i32::MAX {
            let wedge_newmv_search = have_newmv_in_inter_mode(this_mode) != 0
                && u32::from(compound_type) == COMPOUND_WEDGE
                && !disable_wedge_newmv;
            if wedge_newmv_search {
                *out_rate_mv = c_int(
                    env,
                    CompOp::InterInterCompoundMotionSearch(bsize, this_mode),
                );
                env.exec(CompOp::BuildInterPredOrigDst(
                    bsize,
                    AOM_PLANE_Y,
                    AOM_PLANE_Y,
                ));
            } else {
                *out_rate_mv = rate_mv;
                env.exec(CompOp::BuildWedgeInterPredFromBuf(bsize));
            }
            let (rate_sum, dist_sum) = match env.exec(CompOp::ModelRdSb(
                bsize,
                MODELRD_TYPE_MASKED_COMPOUND as usize,
            )) {
                CompOut::ModelRd(r, d) => (r, d),
                _ => unreachable!(),
            };
            let mut rd = rd_cost(rdmult, *rs2 + *out_rate_mv + rate_sum, dist_sum);
            *comp_model_rd_cur = rd;
            if wedge_newmv_search && rd >= best_rd_cur {
                {
                    let (_, _, _, mbmi, _) = env.state_mut();
                    mbmi.mv[0] = cur_mv[0];
                    mbmi.mv[1] = cur_mv[1];
                }
                *out_rate_mv = rate_mv;
                env.exec(CompOp::BuildWedgeInterPredFromBuf(bsize));
                *comp_model_rd_cur = best_rd_cur;
            }
            if prune_by_model_rd
                && *comp_model_rd_cur > comp_best_model_rd
                && comp_best_model_rd != i64::MAX
            {
                *comp_model_rd_cur = i64::MAX;
                return i64::MAX;
            }
            let mut rd_stats = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            let tmp_mode_rd = rd_cost_rate_only(rdmult, *rs2 + *out_rate_mv);
            rd = estimate_yrd_for_sb(env, bsize, rd_thresh - tmp_mode_rd, &mut rd_stats);
            if rd != i64::MAX {
                rd = rd_cost(rdmult, *rs2 + *out_rate_mv + rd_stats.rate, rd_stats.dist);
                cache.backup(compound_type, rate_sum, dist_sum, &rd_stats, *rs2);
            }
            rd
        } else {
            c_assert!(
                cache.comp_dist[ct_idx] != i64::MAX,
                c"comp_dist[compound_type] != INT64_MAX",
                c"upstream/aom/av1/encoder/compound_type.c",
                1208,
                c"masked_compound_type_rd"
            );
            c_assert!(
                !(have_newmv_in_inter_mode(this_mode) != 0
                    && u32::from(compound_type) == COMPOUND_WEDGE)
                    || disable_wedge_newmv,
                c"IMPLIES((have_newmv_in_inter_mode(this_mode) && (compound_type == COMPOUND_WEDGE)), cpi->sf.inter_sf.disable_interinter_wedge_newmv_search)",
                c"upstream/aom/av1/encoder/compound_type.c",
                1213,
                c"masked_compound_type_rd"
            );
            c_assert!(
                matches!(env.exec(CompOp::MbmiMatchesCurMv), CompOut::Bool(true)),
                c"mbmi->mv[0].as_int == cur_mv[0].as_int && mbmi->mv[1].as_int == cur_mv[1].as_int",
                c"upstream/aom/av1/encoder/compound_type.c",
                1214,
                c"masked_compound_type_rd"
            );
            *out_rate_mv = rate_mv;
            *comp_model_rd_cur = rd_cost(
                rdmult,
                *rs2 + *out_rate_mv + cache.comp_model_rate[ct_idx],
                cache.comp_model_dist[ct_idx],
            );
            rd_cost(
                rdmult,
                *rs2 + *out_rate_mv + cache.comp_rate[ct_idx],
                cache.comp_dist[ct_idx],
            )
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn compound_type_rd(
        env: &mut super::env::CompEnv<'_>,
        bsize: BLOCK_SIZE,
        cur_mv: &[int_mv; 2],
        mode_search_mask: i32,
        masked_compound_used: bool,
        rate_mv: &mut i32,
        rd: &mut i64,
        rd_stats: &mut RD_STATS,
        mut ref_best_rd: i64,
        ref_skip_rd: i64,
        is_luma_interp_done: &mut i32,
        rd_thresh: i64,
    ) -> i32 {
        let ref_frame = c_int(env, CompOp::RefFrameType) as usize;
        let (enable_masked, enable_dist_wtd) = {
            let (sp, _) = env.seq_and_sf();
            (
                sp.enable_masked_compound != 0,
                sp.order_hint_info.enable_dist_wtd_comp == 1,
            )
        };
        let (comp_group_idx_ctx, comp_index_ctx) = match env.exec(CompOp::CompContexts) {
            CompOut::Contexts(g, i) => (g, i),
            _ => unreachable!(),
        };

        let mut cache = CompCacheBuffers::new_empty();
        let match_index = find_comp_rd_in_stats(env, &mut cache);
        *rd = i64::MAX;

        let (
            this_mode,
            mbmi_bsize,
            rdmult,
            valid_comp_types,
            valid_type_count,
            masked_type_cost,
            reuse_decision,
            enable_fast_compound_mode_search,
            enable_comp_wedge_model_rd,
            disable_wedge_newmv,
            skip_by_mse,
            fast_wedge_mask,
            reuse_mask_results,
            prune_comp_avg_lvl,
            skip_cmp_top_lvl,
        ) = {
            let (oxcf, sf, x, mbmi, _) = env.state_mut();
            let (valid, count) = compute_valid_comp_types(
                mode_search_mask,
                enable_dist_wtd,
                i32::from(sf.inter_sf.use_dist_wtd_comp_flag),
                masked_compound_used,
                enable_wedge_search(
                    x.source_variance,
                    sf.inter_sf.disable_interinter_wedge_var_thresh,
                    oxcf.comp_type_cfg.enable_interinter_wedge,
                ),
                oxcf.comp_type_cfg.enable_diff_wtd_comp,
                |ct| is_interinter_compound_used(ct, bsize) != 0,
            );
            let mtc = calc_masked_type_cost(
                x.mode_costs.comp_group_idx_cost[comp_group_idx_ctx],
                x.mode_costs.comp_idx_cost[comp_index_ctx],
                x.mode_costs.compound_type_cost[bsize as usize],
                masked_compound_used,
            );
            (
                mbmi.mode,
                mbmi.bsize,
                x.rdmult,
                valid,
                count,
                mtc,
                sf.inter_sf.reuse_compound_type_decision != 0,
                sf.inter_sf.enable_fast_compound_mode_search,
                sf.inter_sf.enable_comp_wedge_search_using_model_rd != 0,
                sf.inter_sf.disable_interinter_wedge_newmv_search != 0,
                sf.inter_sf.skip_interinter_wedge_search_based_on_mse != 0,
                sf.inter_sf.enable_fast_wedge_mask_search != 0,
                sf.inter_sf.reuse_mask_search_results,
                sf.inter_sf.prune_comp_type_by_comp_avg as usize,
                sf.inter_sf.skip_cmp_using_top_cmp_avg_est_rd_lvl,
            )
        };

        let mut best_mv = *cur_mv;
        let mut best_tmp_rate_mv = *rate_mv;
        let mut best_type_stats = BEST_COMP_TYPE_STATS {
            best_compound_data: INTERINTER_COMPOUND_DATA {
                seg_mask: ::core::ptr::null_mut(),
                wedge_index: 0,
                wedge_sign: 0,
                mask_type: 0,
                type_0: COMPOUND_AVERAGE as COMPOUND_TYPE,
            },
            comp_best_model_rd: i64::MAX,
            best_compmode_interinter_cost: 0,
        };
        let mut calc_pred_masked_compound = true;

        if let Some(m_idx) = match_index {
            if reuse_decision {
                let (_, _, x, mbmi, _) = env.state_mut();
                let saved = x.comp_rd_stats[m_idx as usize].interinter_comp;
                let winner = saved.type_0 as usize;
                if cache.comp_rate[winner] == i32::MAX {
                    return best_type_stats.best_compmode_interinter_cost;
                }
                let (grp, idx) = comp_group_and_idx_bits(saved.type_0);
                mbmi.set_comp_group_idx(grp);
                mbmi.set_compound_idx(idx);
                mbmi.interinter_comp = saved;
                *rd = rd_cost(
                    rdmult,
                    cache.comp_rs2[winner] + *rate_mv + cache.comp_rate[winner],
                    cache.comp_dist[winner],
                );
                mbmi.mv = *cur_mv;
                return cache.comp_rs2[winner];
            }
        }

        if u32::from(valid_comp_types[0]) != COMPOUND_AVERAGE {
            env.exec(CompOp::RestoreDstTmp);
        }

        let skip_mv_refinement_for_avg_distwtd = enable_fast_compound_mode_search == 3
            || (enable_fast_compound_mode_search == 2 && u32::from(this_mode) != NEW_NEWMV);
        let wedge_used = av1_is_wedge_used(mbmi_bsize) != 0;

        for &cur_type in &valid_comp_types[..valid_type_count] {
            if env.state_mut().4.cmp_mode[ref_frame] == COMPOUND_AVERAGE as i32
                && u32::from(cur_type) == COMPOUND_WEDGE
            {
                continue;
            }
            let mut comp_model_rd_cur = i64::MAX;
            let mut tmp_rate_mv = *rate_mv;
            let mut best_rd_cur = i64::MAX;
            ref_best_rd = ref_best_rd.min(*rd);
            let (grp, idx) = comp_group_and_idx_bits(cur_type);
            {
                let (_, _, _, mbmi, _) = env.state_mut();
                mbmi.interinter_comp.type_0 = cur_type;
                mbmi.set_comp_group_idx(grp);
                mbmi.set_compound_idx(idx);
            }

            let mut rs2 = masked_type_cost[cur_type as usize];
            let mut mode_rd = rd_cost_rate_only(rdmult, rs2 + rd_stats.rate);
            if mode_rd >= ref_best_rd {
                continue;
            }

            if u32::from(cur_type) < COMPOUND_WEDGE {
                let ct_idx = cur_type as usize;
                if skip_mv_refinement_for_avg_distwtd {
                    if cache.comp_rate[ct_idx] == i32::MAX {
                        env.exec(CompOp::BuildInterPredOrigDst(
                            bsize,
                            AOM_PLANE_Y,
                            AOM_PLANE_Y,
                        ));
                        if u32::from(cur_type) == COMPOUND_AVERAGE {
                            *is_luma_interp_done = 1;
                        }
                        let mut est_rd_stats = RD_STATS {
                            rate: 0,
                            zero_rate: 0,
                            dist: 0,
                            rdcost: 0,
                            sse: 0,
                            skip_txfm: 0,
                        };
                        let tmp_rd_thresh = (*rd).min(rd_thresh) - mode_rd;
                        let mut est_rd = i64::MAX;
                        if prune_mode_by_skip_rd(env, bsize, ref_skip_rd, rs2 + *rate_mv) {
                            est_rd =
                                estimate_yrd_for_sb(env, bsize, tmp_rd_thresh, &mut est_rd_stats);
                        }
                        if est_rd != i64::MAX {
                            best_rd_cur = rd_cost(
                                rdmult,
                                rs2 + *rate_mv + est_rd_stats.rate,
                                est_rd_stats.dist,
                            );
                            let (rate_sum, dist_sum) = match env.exec(CompOp::ModelRdSb(
                                bsize,
                                MODELRD_TYPE_MASKED_COMPOUND as usize,
                            )) {
                                CompOut::ModelRd(r, d) => (r, d),
                                _ => unreachable!(),
                            };
                            comp_model_rd_cur =
                                rd_cost(rdmult, rs2 + *rate_mv + rate_sum, dist_sum);
                            cache.backup(cur_type, rate_sum, dist_sum, &est_rd_stats, rs2);
                        }
                    } else {
                        c_assert!(
                            cache.comp_dist[ct_idx] != i64::MAX,
                            c"comp_dist[cur_type] != INT64_MAX",
                            c"upstream/aom/av1/encoder/compound_type.c",
                            1381,
                            c"av1_compound_type_rd"
                        );
                        best_rd_cur = rd_cost(
                            rdmult,
                            rs2 + *rate_mv + cache.comp_rate[ct_idx],
                            cache.comp_dist[ct_idx],
                        );
                        comp_model_rd_cur = rd_cost(
                            rdmult,
                            rs2 + *rate_mv + cache.comp_model_rate[ct_idx],
                            cache.comp_model_dist[ct_idx],
                        );
                    }
                } else {
                    tmp_rate_mv = *rate_mv;
                    if have_newmv_in_inter_mode(this_mode) != 0 {
                        env.exec(CompOp::FillDistWtdSegMask);
                        tmp_rate_mv = c_int(
                            env,
                            CompOp::InterInterCompoundMotionSearch(bsize, this_mode),
                        );
                    }
                    env.exec(CompOp::BuildInterPredOrigDst(
                        bsize,
                        AOM_PLANE_Y,
                        AOM_PLANE_Y,
                    ));
                    if u32::from(cur_type) == COMPOUND_AVERAGE {
                        *is_luma_interp_done = 1;
                    }
                    let mut est_rd = i64::MAX;
                    let mut est_rd_stats = RD_STATS {
                        rate: 0,
                        zero_rate: 0,
                        dist: 0,
                        rdcost: 0,
                        sse: 0,
                        skip_txfm: 0,
                    };
                    if prune_mode_by_skip_rd(env, bsize, ref_skip_rd, rs2 + *rate_mv) {
                        est_rd = estimate_yrd_for_sb(env, bsize, i64::MAX, &mut est_rd_stats);
                    }
                    if est_rd != i64::MAX {
                        best_rd_cur = rd_cost(
                            rdmult,
                            rs2 + tmp_rate_mv + est_rd_stats.rate,
                            est_rd_stats.dist,
                        );
                        let (rate_sum, dist_sum) = match env.exec(CompOp::ModelRdSb(
                            bsize,
                            MODELRD_TYPE_MASKED_COMPOUND as usize,
                        )) {
                            CompOut::ModelRd(r, d) => (r, d),
                            _ => unreachable!(),
                        };
                        comp_model_rd_cur = rd_cost(rdmult, rs2 + tmp_rate_mv + rate_sum, dist_sum);
                        cache.backup(cur_type, rate_sum, dist_sum, &est_rd_stats, rs2);
                    }
                }
                if u32::from(cur_type) == COMPOUND_AVERAGE {
                    env.exec(CompOp::RestoreDstTmp);
                }
            } else if !enable_comp_wedge_model_rd && u32::from(cur_type) == COMPOUND_WEDGE {
                let mut best_mask_index = 0;
                let mut best_wedge_sign = 0;
                let mut tmp_mv = env.state_mut().3.mv;
                let mut best_rs2 = 0;
                let mut best_rate_mv = *rate_mv;
                let mut wedge_mask_size = c_int(env, CompOp::WedgeTypesLookup(bsize));
                let need_mask_search = env.state_mut().4.wedge_index == -1;
                let wedge_newmv_search =
                    have_newmv_in_inter_mode(this_mode) != 0 && !disable_wedge_newmv;
                if (need_mask_search && !wedge_newmv_search) || skip_by_mse {
                    env.exec(CompOp::BuildSingleInterPreds(bsize));
                    if skip_by_mse {
                        let sse = match env.exec(CompOp::ComputePredsMse(bsize)) {
                            CompOut::U32(v) => v,
                            _ => unreachable!(),
                        };
                        let shift = i32::from(num_pels_log2_lookup[bsize as usize]);
                        let mse = sse.wrapping_add((1 << shift >> 1) as u32) >> shift;
                        if mse < 512 {
                            continue;
                        }
                    }
                }

                let mut wedge_mask = 0;
                while wedge_mask < wedge_mask_size && need_mask_search {
                    for wedge_sign in 0..2 {
                        tmp_rate_mv = *rate_mv;
                        let wi_cost = {
                            let (_, _, x, mbmi, _) = env.state_mut();
                            mbmi.interinter_comp.wedge_index = wedge_mask as i8;
                            mbmi.interinter_comp.wedge_sign = wedge_sign as i8;
                            if wedge_used {
                                x.mode_costs.wedge_idx_cost[mbmi_bsize as usize]
                                    [wedge_mask as usize]
                            } else {
                                0
                            }
                        };
                        rs2 = masked_type_cost[cur_type as usize]
                            + get_interinter_compound_mask_rate(cur_type, wedge_used, wi_cost);
                        mode_rd = rd_cost_rate_only(rdmult, rs2 + rd_stats.rate);
                        if mode_rd >= ref_best_rd / 2 {
                            continue;
                        }
                        if wedge_newmv_search {
                            tmp_rate_mv = c_int(
                                env,
                                CompOp::InterInterCompoundMotionSearch(bsize, this_mode),
                            );
                            env.exec(CompOp::BuildInterPredOrigDst(
                                bsize,
                                AOM_PLANE_Y,
                                AOM_PLANE_Y,
                            ));
                        } else {
                            env.exec(CompOp::BuildWedgeInterPredFromBuf(bsize));
                        }
                        let mut est_rd_stats = RD_STATS {
                            rate: 0,
                            zero_rate: 0,
                            dist: 0,
                            rdcost: 0,
                            sse: 0,
                            skip_txfm: 0,
                        };
                        let mut this_rd_cur = i64::MAX;
                        if prune_mode_by_skip_rd(env, bsize, ref_skip_rd, rs2 + *rate_mv) {
                            this_rd_cur = estimate_yrd_for_sb(
                                env,
                                bsize,
                                best_rd_cur.min(ref_best_rd),
                                &mut est_rd_stats,
                            );
                        }
                        if this_rd_cur < i64::MAX {
                            this_rd_cur = rd_cost(
                                rdmult,
                                rs2 + tmp_rate_mv + est_rd_stats.rate,
                                est_rd_stats.dist,
                            );
                        }
                        if this_rd_cur < best_rd_cur {
                            best_mask_index = wedge_mask;
                            best_wedge_sign = wedge_sign;
                            best_rd_cur = this_rd_cur;
                            tmp_mv = env.state_mut().3.mv;
                            best_rate_mv = tmp_rate_mv;
                            best_rs2 = rs2;
                        }
                    }
                    if fast_wedge_mask {
                        match fast_wedge_mask_step(wedge_mask, best_mask_index, wedge_mask_size) {
                            Some((next, new_size)) => {
                                wedge_mask = next;
                                wedge_mask_size = new_size;
                            }
                            None => break,
                        }
                    } else {
                        wedge_mask += 1;
                    }
                }
                if need_mask_search {
                    if save_mask_search_results(this_mode, reuse_mask_results) {
                        let (_, _, _, _, args) = env.state_mut();
                        args.wedge_index = best_mask_index;
                        args.wedge_sign = best_wedge_sign;
                    }
                } else {
                    let (saved_wi, saved_ws, wi_cost) = {
                        let (_, _, x, mbmi, args) = env.state_mut();
                        let swi = args.wedge_index;
                        let sws = args.wedge_sign;
                        mbmi.interinter_comp.wedge_index = swi as i8;
                        mbmi.interinter_comp.wedge_sign = sws as i8;
                        let c = if wedge_used {
                            x.mode_costs.wedge_idx_cost[mbmi_bsize as usize][swi as usize]
                        } else {
                            0
                        };
                        (swi, sws, c)
                    };
                    rs2 = masked_type_cost[cur_type as usize]
                        + get_interinter_compound_mask_rate(cur_type, wedge_used, wi_cost);
                    if wedge_newmv_search {
                        tmp_rate_mv = c_int(
                            env,
                            CompOp::InterInterCompoundMotionSearch(bsize, this_mode),
                        );
                    }
                    best_mask_index = saved_wi;
                    best_wedge_sign = saved_ws;
                    tmp_mv = env.state_mut().3.mv;
                    best_rate_mv = tmp_rate_mv;
                    best_rs2 = rs2;
                    env.exec(CompOp::BuildInterPredOrigDst(
                        bsize,
                        AOM_PLANE_Y,
                        AOM_PLANE_Y,
                    ));
                    if prune_mode_by_skip_rd(env, bsize, ref_skip_rd, best_rs2 + *rate_mv) {
                        let mut est_rd_stats = RD_STATS {
                            rate: 0,
                            zero_rate: 0,
                            dist: 0,
                            rdcost: 0,
                            sse: 0,
                            skip_txfm: 0,
                        };
                        estimate_yrd_for_sb(env, bsize, i64::MAX, &mut est_rd_stats);
                        best_rd_cur = rd_cost(
                            rdmult,
                            best_rs2 + tmp_rate_mv + est_rd_stats.rate,
                            est_rd_stats.dist,
                        );
                    }
                }
                {
                    let (_, _, _, mbmi, _) = env.state_mut();
                    mbmi.interinter_comp.wedge_index = best_mask_index as i8;
                    mbmi.interinter_comp.wedge_sign = best_wedge_sign as i8;
                    mbmi.mv = tmp_mv;
                }
                tmp_rate_mv = best_rate_mv;
                rs2 = best_rs2;
            } else if enable_fast_compound_mode_search == 0
                && u32::from(cur_type) == COMPOUND_DIFFWTD
            {
                let mut tmp_mv_0 = [int_mv { as_int: 0 }; 2];
                let mut best_mask_index_0 = 0;
                rs2 += get_interinter_compound_mask_rate(cur_type, false, 0);
                let need_mask_search_0 = env.state_mut().4.diffwtd_index == -1;
                if need_mask_search_0 {
                    for mask_index in 0..2 {
                        tmp_rate_mv = *rate_mv;
                        env.state_mut().3.interinter_comp.mask_type =
                            mask_index as DIFFWTD_MASK_TYPE;
                        if have_newmv_in_inter_mode(this_mode) != 0 {
                            env.exec(CompOp::FillConstSegMask(if mask_index == 0 {
                                38
                            } else {
                                26
                            }));
                            tmp_rate_mv = c_int(
                                env,
                                CompOp::InterInterCompoundMotionSearch(bsize, this_mode),
                            );
                        }
                        env.exec(CompOp::BuildInterPredOrigDst(
                            bsize,
                            AOM_PLANE_Y,
                            AOM_PLANE_Y,
                        ));
                        let mut est_rd_stats = RD_STATS {
                            rate: 0,
                            zero_rate: 0,
                            dist: 0,
                            rdcost: 0,
                            sse: 0,
                            skip_txfm: 0,
                        };
                        let mut this_rd_cur = i64::MAX;
                        if prune_mode_by_skip_rd(env, bsize, ref_skip_rd, rs2 + *rate_mv) {
                            this_rd_cur =
                                estimate_yrd_for_sb(env, bsize, ref_best_rd, &mut est_rd_stats);
                        }
                        if this_rd_cur < i64::MAX {
                            this_rd_cur = rd_cost(
                                rdmult,
                                rs2 + tmp_rate_mv + est_rd_stats.rate,
                                est_rd_stats.dist,
                            );
                        }
                        if this_rd_cur < best_rd_cur {
                            best_rd_cur = this_rd_cur;
                            best_mask_index_0 = mask_index;
                            tmp_mv_0 = env.state_mut().3.mv;
                        }
                    }
                    if save_mask_search_results(this_mode, 0) {
                        env.state_mut().4.diffwtd_index = best_mask_index_0;
                    }
                } else {
                    let saved_diffwtd = {
                        let (_, _, _, mbmi, args) = env.state_mut();
                        let s = args.diffwtd_index;
                        mbmi.interinter_comp.mask_type = s as DIFFWTD_MASK_TYPE;
                        s
                    };
                    rs2 = masked_type_cost[cur_type as usize]
                        + get_interinter_compound_mask_rate(cur_type, false, 0);
                    env.exec(CompOp::FillConstSegMask(if saved_diffwtd == 0 {
                        38
                    } else {
                        26
                    }));
                    if have_newmv_in_inter_mode(this_mode) != 0 {
                        tmp_rate_mv = c_int(
                            env,
                            CompOp::InterInterCompoundMotionSearch(bsize, this_mode),
                        );
                    }
                    best_mask_index_0 = saved_diffwtd;
                    tmp_mv_0 = env.state_mut().3.mv;
                    env.exec(CompOp::BuildInterPredOrigDst(
                        bsize,
                        AOM_PLANE_Y,
                        AOM_PLANE_Y,
                    ));
                    let mut est_rd_stats = RD_STATS {
                        rate: 0,
                        zero_rate: 0,
                        dist: 0,
                        rdcost: 0,
                        sse: 0,
                        skip_txfm: 0,
                    };
                    let mut this_rd_cur = i64::MAX;
                    if prune_mode_by_skip_rd(env, bsize, ref_skip_rd, rs2 + *rate_mv) {
                        this_rd_cur =
                            estimate_yrd_for_sb(env, bsize, ref_best_rd, &mut est_rd_stats);
                    }
                    if this_rd_cur < i64::MAX {
                        best_rd_cur = rd_cost(
                            rdmult,
                            rs2 + tmp_rate_mv + est_rd_stats.rate,
                            est_rd_stats.dist,
                        );
                    }
                }
                let (_, _, _, mbmi, _) = env.state_mut();
                mbmi.interinter_comp.mask_type = best_mask_index_0 as DIFFWTD_MASK_TYPE;
                mbmi.mv = tmp_mv_0;
            } else {
                let eval_masked = !(u32::from(cur_type) == COMPOUND_DIFFWTD
                    && should_prune_diffwtd_by_comp_avg(*rd, ref_best_rd, prune_comp_avg_lvl));
                if eval_masked {
                    best_rd_cur = masked_compound_type_rd(
                        env,
                        cur_mv,
                        bsize,
                        this_mode,
                        &mut rs2,
                        *rate_mv,
                        &mut tmp_rate_mv,
                        rd_stats.rate,
                        (*rd).min(rd_thresh),
                        &mut calc_pred_masked_compound,
                        &mut cache,
                        best_type_stats.comp_best_model_rd,
                        &mut comp_model_rd_cur,
                        ref_skip_rd,
                        enable_masked,
                    );
                }
            }

            if best_rd_cur < *rd {
                let (_, _, _, mbmi, _) = env.state_mut();
                *rd = best_rd_cur;
                best_type_stats.comp_best_model_rd = comp_model_rd_cur;
                best_type_stats.best_compound_data = mbmi.interinter_comp;
                best_type_stats.best_compmode_interinter_cost = rs2;
                if have_newmv_in_inter_mode(this_mode) != 0 {
                    best_tmp_rate_mv = tmp_rate_mv;
                    best_mv = mbmi.mv;
                }
            }

            if u32::from(cur_type) == COMPOUND_AVERAGE {
                let prune = {
                    let (_, _, x, _, _) = env.state_mut();
                    push_comp_avg_est_rd(&mut x.top_comp_avg_est_rd, best_rd_cur, skip_cmp_top_lvl);
                    prune_comp_eval_using_comp_avg_est_rd(
                        &x.top_comp_avg_est_rd,
                        best_rd_cur,
                        ref_best_rd,
                        skip_cmp_top_lvl,
                    )
                };
                if prune {
                    *rd = i64::MAX;
                    env.exec(CompOp::RestoreDstOrig(1));
                    return 0;
                }
            }
            env.state_mut().3.mv = *cur_mv;
        }

        let (grp, idx) = comp_group_and_idx_bits(best_type_stats.best_compound_data.type_0);
        {
            let (_, _, _, mbmi, args) = env.state_mut();
            mbmi.set_comp_group_idx(grp);
            mbmi.set_compound_idx(idx);
            mbmi.interinter_comp = best_type_stats.best_compound_data;
            if have_newmv_in_inter_mode(this_mode) != 0 {
                mbmi.mv = best_mv;
                rd_stats.rate += best_tmp_rate_mv - *rate_mv;
                *rate_mv = best_tmp_rate_mv;
            }
            if u32::from(this_mode) == NEW_NEWMV {
                args.cmp_mode[ref_frame] = i32::from(best_type_stats.best_compound_data.type_0);
            }
        }
        env.exec(CompOp::RestoreDstOrig(1));
        if match_index.is_none() {
            save_comp_rd_search_stat(env, cur_mv, &cache);
        }
        best_type_stats.best_compmode_interinter_cost
    }
}

#[inline]
fn convert_to_byteptr(p: *const u8) -> *const u8 {
    ((p as usize) >> 1) as *const u8
}

mod env {
    use super::*;

    /// Lifetime-bound boundary around `AV1_COMP` (disjoint read-only fields),
    /// `MACROBLOCK`, `MB_MODE_INFO`, `HandleInterModeArgs`, and scratch buffers
    /// for `compound_type`. Never forms `&AV1_COMP` because `x` may alias
    /// `(*cpi).td.mb`.
    struct Ptrs {
        cpi: *const AV1_COMP,
        x: *mut MACROBLOCK,
        mbmi: *mut MB_MODE_INFO,
        args: *mut HandleInterModeArgs,
        orig_dst: *const BUFFER_SET,
        tmp_dst: *const BUFFER_SET,
        cur_mv: *const int_mv,
        preds0: [*mut u8; 1],
        preds1: [*mut u8; 1],
        strides: [i32; 1],
        residual1: *mut i16,
        diff10: *mut i16,
        tmp_buf_raw: *mut u8,
        intrapred_raw: *mut u8,
        tmp_buf: *mut u8,
        intrapred: *mut u8,
    }

    impl Ptrs {
        #[inline(always)]
        fn base(
            cpi: *const AV1_COMP,
            x: *mut MACROBLOCK,
            mbmi: *mut MB_MODE_INFO,
            args: *mut HandleInterModeArgs,
            orig_dst: *const BUFFER_SET,
        ) -> Self {
            Self {
                cpi,
                x,
                mbmi,
                args,
                orig_dst,
                tmp_dst: ptr::null(),
                cur_mv: ptr::null(),
                preds0: [ptr::null_mut()],
                preds1: [ptr::null_mut()],
                strides: [0],
                residual1: ptr::null_mut(),
                diff10: ptr::null_mut(),
                tmp_buf_raw: ptr::null_mut(),
                intrapred_raw: ptr::null_mut(),
                tmp_buf: ptr::null_mut(),
                intrapred: ptr::null_mut(),
            }
        }
    }

    pub(super) struct CompEnv<'a> {
        p: Ptrs,
        _marker: PhantomData<&'a mut MACROBLOCK>,
    }

    enum Enter<'b> {
        State,
        Seq,
        Op(super::core::CompOp<'b>),
    }

    enum Access<'a> {
        State(
            &'a AV1EncoderConfig,
            &'a SPEED_FEATURES,
            &'a mut MACROBLOCK,
            &'a mut MB_MODE_INFO,
            &'a mut HandleInterModeArgs,
        ),
        Seq(&'a SequenceHeader, &'a SPEED_FEATURES),
        Out(super::core::CompOut),
    }

    impl CompEnv<'_> {
        // SAFETY: `cpi` (disjoint `common`/`oxcf`/`sf`/`ppi`), `x`, `mbmi`,
        // `args`, `orig_dst`, `tmp_buf_raw`, and `intrapred_raw` (each 2048
        // bytes, 16-byte aligned) must be valid and non-aliasing for `'a`.
        #[inline(always)]
        pub(super) unsafe fn new_inter_intra(
            cpi: *const AV1_COMP,
            x: *mut MACROBLOCK,
            mbmi: *mut MB_MODE_INFO,
            args: *mut HandleInterModeArgs,
            orig_dst: *const BUFFER_SET,
            tmp_buf_raw: *mut u8,
            intrapred_raw: *mut u8,
        ) -> Self {
            let xd = &raw mut (*x).e_mbd;
            let mut p = Ptrs::base(cpi, x, mbmi, args, orig_dst);
            p.tmp_buf_raw = tmp_buf_raw;
            p.intrapred_raw = intrapred_raw;
            p.tmp_buf = get_buf_by_bd(xd, tmp_buf_raw);
            p.intrapred = get_buf_by_bd(xd, intrapred_raw);
            Self {
                p,
                _marker: PhantomData,
            }
        }

        // SAFETY: `cpi` (disjoint `common`/`oxcf`/`sf`/`ppi`), `x`, `*x->e_mbd.mi`,
        // `args`, `cur_mv` (2 entries), `orig_dst`, `tmp_dst`, and `buffers`
        // must be valid and non-aliasing for `'a`.
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        pub(super) unsafe fn new_compound_rd(
            cpi: *const AV1_COMP,
            x: *mut MACROBLOCK,
            args: *mut HandleInterModeArgs,
            bsize: BLOCK_SIZE,
            cur_mv: *const int_mv,
            orig_dst: *const BUFFER_SET,
            tmp_dst: *const BUFFER_SET,
            buffers: *const CompoundTypeRdBuffers,
        ) -> Self {
            let mut p = Ptrs::base(cpi, x, *(*x).e_mbd.mi, args, orig_dst);
            p.tmp_dst = tmp_dst;
            p.cur_mv = cur_mv;
            p.preds0 = [(*buffers).pred0];
            p.preds1 = [(*buffers).pred1];
            p.strides = [i32::from(block_size_wide[bsize as usize])];
            p.residual1 = (*buffers).residual1;
            p.diff10 = (*buffers).diff10;
            Self {
                p,
                _marker: PhantomData,
            }
        }

        #[inline(always)]
        fn enter(&mut self, req: Enter<'_>) -> Access<'_> {
            // SAFETY: `self` was constructed via `unsafe fn` with valid, disjoint pointers.
            unsafe { dispatch(self, req) }
        }

        #[inline(always)]
        pub(super) fn state_mut(
            &mut self,
        ) -> (
            &AV1EncoderConfig,
            &SPEED_FEATURES,
            &mut MACROBLOCK,
            &mut MB_MODE_INFO,
            &mut HandleInterModeArgs,
        ) {
            match self.enter(Enter::State) {
                Access::State(oxcf, sf, x, mbmi, args) => (oxcf, sf, x, mbmi, args),
                _ => unreachable!(),
            }
        }

        #[inline(always)]
        pub(super) fn seq_and_sf(&mut self) -> (&SequenceHeader, &SPEED_FEATURES) {
            match self.enter(Enter::Seq) {
                Access::Seq(sp, sf) => (sp, sf),
                _ => unreachable!(),
            }
        }

        #[inline(always)]
        pub(super) fn exec(&mut self, op: super::core::CompOp<'_>) -> super::core::CompOut {
            match self.enter(Enter::Op(op)) {
                Access::Out(out) => out,
                _ => unreachable!(),
            }
        }
    }

    // SAFETY: `env` must hold valid pointers satisfying `CompEnv`'s constructor
    // invariants; `(*cpi).oxcf`, `(*cpi).sf`, and `*(*cpi).common.seq_params`
    // are disjoint from `(*cpi).td` (which `x` may alias) and immutable during
    // tile encoding.
    #[inline(always)]
    unsafe fn dispatch<'a>(env: &'a mut CompEnv<'_>, req: Enter<'_>) -> Access<'a> {
        use super::core::{self as c, CompOp as Op, CompOut as Out};
        let p = &mut env.p;
        let (cpi, x, mbmi, args) = (p.cpi, p.x, p.mbmi, p.args);
        let op = match req {
            Enter::State => {
                return Access::State(&(*cpi).oxcf, &(*cpi).sf, &mut *x, &mut *mbmi, &mut *args);
            }
            Enter::Seq => {
                return Access::Seq(&*(*cpi).common.seq_params, &(*cpi).sf);
            }
            Enter::Op(op) => op,
        };
        let (cm, xd) = (&raw const (*cpi).common, &raw mut (*x).e_mbd);
        let dims = |bs: BLOCK_SIZE| -> (i32, i32) {
            let i = bs as usize;
            assert!(i < BLOCK_SIZES_ALL as usize);
            (i32::from(block_size_wide[i]), i32::from(block_size_high[i]))
        };
        let ii_dims = |p: &Ptrs, bs: BLOCK_SIZE| -> (i32, i32) {
            let (bw, bh) = dims(bs);
            let bytes = (bw * bh) as usize * if is_cur_buf_hbd(xd) != 0 { 2 } else { 1 };
            assert!(bytes <= 2048 && !p.tmp_buf.is_null() && !p.intrapred.is_null());
            (bw, bh)
        };
        let comp_bufs_ok = |p: &Ptrs, bs: BLOCK_SIZE| -> (i32, i32) {
            let (bw, bh) = dims(bs);
            assert!(
                bw * bh <= 16384
                    && !p.preds0[0].is_null()
                    && !p.preds1[0].is_null()
                    && !p.residual1.is_null()
                    && !p.diff10.is_null()
            );
            (bw, bh)
        };
        let wedge_ok = |bs: BLOCK_SIZE, wi: i8, ws: i8| {
            let wt = av1_wedge_params_lookup[bs as usize].wedge_types;
            assert!(wi >= 0 && i32::from(wi) < wt && (ws == 0 || ws == 1));
        };
        let bp = |ptr: *const u8, hbd: bool| if hbd { convert_to_byteptr(ptr) } else { ptr };
        let sub = |bh, bw, d, a, sa, b, sb, hbd: bool| {
            (if hbd {
                *aom_highbd_subtract_block
            } else {
                *aom_subtract_block
            })
            .expect("non-null")(bh, bw, d, bw as isize, a, sa, b, sb)
        };
        let sse_rd = |bs: BLOCK_SIZE, r1, d10, mask, n, ws| -> Out {
            let bdr = if is_cur_buf_hbd(xd) != 0 {
                ((*xd).bd - 8) * 2
            } else {
                0
            };
            let sse = c::round_bd_sse(av1_wedge_sse_from_residuals_c(r1, d10, mask, n), bdr);
            let (mut r, mut d) = (0, 0i64);
            model_rd_sse_fn[MODELRD_TYPE_MASKED_COMPOUND as usize].expect("non-null")(
                cpi, x, bs, 0, sse as i64, n, &raw mut r, &raw mut d,
            );
            Out::WedgeEval(ws, sse, r, d)
        };
        let singles = |p: &mut Ptrs, bs: BLOCK_SIZE| {
            let s = p.strides.as_mut_ptr();
            av1_build_inter_predictors_for_planes_single_buf(
                xd,
                bs,
                0,
                0,
                0,
                p.preds0.as_mut_ptr(),
                s,
            );
            av1_build_inter_predictors_for_planes_single_buf(
                xd,
                bs,
                0,
                0,
                1,
                p.preds1.as_mut_ptr(),
                s,
            );
        };
        let mut out = Out::Unit;
        match op {
            Op::WedgeTypesLookup(bs) => {
                assert!((bs as usize) < BLOCK_SIZES_ALL as usize);
                out = Out::Int(av1_wedge_params_lookup[bs as usize].wedge_types);
            }
            Op::RefFrameType => {
                out = Out::Int(i32::from(av1_ref_frame_type((*mbmi).ref_frame.as_ptr())))
            }
            Op::CompContexts => {
                out = Out::Contexts(
                    get_comp_group_idx_context(xd) as usize,
                    get_comp_index_context(cm, xd) as usize,
                )
            }
            Op::BuildInterPredToTmpBuf(bs) => {
                let (bw, _) = ii_dims(p, bs);
                (*xd).plane[0].dst.buf = p.tmp_buf;
                (*xd).plane[0].dst.stride = bw;
                av1_enc_build_inter_predictor(
                    cm,
                    xd,
                    (*xd).mi_row,
                    (*xd).mi_col,
                    ptr::null(),
                    bs,
                    AOM_PLANE_Y,
                    AOM_PLANE_Y,
                );
            }
            Op::BuildInterPredOrigDst(bs, p0, p1) => {
                assert!(p0 >= 0 && p1 >= p0 && p1 < MAX_MB_PLANE);
                av1_enc_build_inter_predictor(
                    cm,
                    xd,
                    (*xd).mi_row,
                    (*xd).mi_col,
                    p.orig_dst,
                    bs,
                    p0,
                    p1,
                );
            }
            Op::RestoreDstOrig(np) => {
                assert!((0..=MAX_MB_PLANE).contains(&np));
                restore_dst_buf(xd, *p.orig_dst, np);
            }
            Op::RestoreDstTmp => {
                assert!(!p.tmp_dst.is_null());
                restore_dst_buf(xd, *p.tmp_dst, 1);
            }
            Op::ReadArgsInterIntraMode => {
                let r = (*mbmi).ref_frame[0] as usize;
                assert!(
                    !args.is_null()
                        && !(*args).inter_intra_mode.is_null()
                        && r < REF_FRAMES as usize
                );
                out = Out::InterIntraMode(*(*args).inter_intra_mode.add(r));
            }
            Op::WriteArgsInterIntraMode(m) => {
                let r = (*mbmi).ref_frame[0] as usize;
                assert!(
                    !args.is_null()
                        && !(*args).inter_intra_mode.is_null()
                        && r < REF_FRAMES as usize
                );
                *(*args).inter_intra_mode.add(r) = m;
            }
            Op::BuildIntraForInterIntra(bs) => av1_build_intra_predictors_for_interintra(
                cm,
                xd,
                bs,
                0,
                p.orig_dst,
                p.intrapred,
                ii_dims(p, bs).0,
            ),
            Op::CombineInterIntraFromTmp(bs) => {
                let bw = ii_dims(p, bs).0;
                av1_combine_interintra(xd, bs, 0, p.tmp_buf, bw, p.intrapred, bw);
            }
            Op::CombineInterIntraFromDst(bs) => av1_combine_interintra(
                xd,
                bs,
                0,
                (*xd).plane[0].dst.buf,
                (*xd).plane[0].dst.stride,
                p.intrapred,
                ii_dims(p, bs).0,
            ),
            Op::ModelRdSb(bs, ty) => {
                let (mut r, mut d, mut sk, mut sse) = (0, 0i64, 0u8, 0i64);
                model_rd_sb_fn[ty].expect("non-null")(
                    cpi,
                    bs,
                    x,
                    xd,
                    0,
                    0,
                    &raw mut r,
                    &raw mut d,
                    &raw mut sk,
                    &raw mut sse,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
                out = Out::ModelRd(r, d);
            }
            Op::EstimateYrdForSb(bs, th, rds) => {
                out = Out::I64(av1_estimate_txfm_yrd(
                    cpi,
                    x,
                    rds,
                    th,
                    bs,
                    max_txsize_rect_lookup[bs as usize],
                ))
            }
            Op::SkipTxfmCtx => out = Out::Int(av1_get_skip_txfm_context(xd)),
            Op::SubInterIntraResiduals(bs, r1, d10) => {
                let ((bw, bh), hbd) = (ii_dims(p, bs), is_cur_buf_hbd(xd) != 0);
                let (p0, p1) = (bp(p.intrapred_raw, hbd), bp(p.tmp_buf_raw, hbd));
                let sp = &raw const (*x).plane[0].src;
                sub(
                    bh,
                    bw,
                    r1.as_mut_ptr().cast(),
                    (*sp).buf,
                    (*sp).stride as isize,
                    p1,
                    bw as isize,
                    hbd,
                );
                sub(
                    bh,
                    bw,
                    d10.as_mut_ptr().cast(),
                    p1,
                    bw as isize,
                    p0,
                    bw as isize,
                    hbd,
                );
            }
            Op::WedgeSseModelRdBuf(bs, wi, r1, d10) => {
                let (bw, bh) = dims(bs);
                assert!(bw * bh <= 16384);
                wedge_ok(bs, wi, 0);
                out = sse_rd(
                    bs,
                    r1.as_ptr().cast(),
                    d10.as_ptr().cast(),
                    av1_get_contiguous_soft_mask(wi, 0, bs),
                    bw * bh,
                    0,
                );
            }
            Op::CompoundSingleMotionSearch(bs, mut mv) => {
                let bw = ii_dims(p, bs).0;
                wedge_ok(bs, (*mbmi).interintra_wedge_index, 1);
                let mut rmv = 0;
                let m = av1_get_contiguous_soft_mask((*mbmi).interintra_wedge_index, 1, bs);
                av1_compound_single_motion_search(
                    cpi,
                    x,
                    bs,
                    &raw mut mv.as_mv,
                    p.intrapred,
                    m,
                    bw,
                    &raw mut rmv,
                    0,
                );
                out = Out::SingleMotion(mv, rmv, (*mbmi).mv[0].as_int != mv.as_int);
            }
            Op::GetInterPredsMaskedCompound(bs) => {
                let ((bw, bh), hbd) = (comp_bufs_ok(p, bs), is_cur_buf_hbd(xd) != 0);
                singles(p, bs);
                let (p0, p1, sp) = (
                    bp(p.preds0[0], hbd),
                    bp(p.preds1[0], hbd),
                    &raw const (*x).plane[0].src,
                );
                sub(
                    bh,
                    bw,
                    p.residual1,
                    (*sp).buf,
                    (*sp).stride as isize,
                    p1,
                    bw as isize,
                    hbd,
                );
                sub(bh, bw, p.diff10, p1, bw as isize, p0, bw as isize, hbd);
            }
            Op::WedgeQuadrantSse(bs) => {
                let ((bw, bh), hbd) = (comp_bufs_ok(p, bs), is_cur_buf_hbd(xd) != 0);
                let (bw2, bh2, sp) = (bw >> 1, bh >> 1, &raw const (*x).plane[0].src);
                let (src, ss, ps) = (
                    (*sp).buf,
                    (*sp).stride,
                    [bp(p.preds0[0], hbd), bp(p.preds1[0], hbd)],
                );
                let vf = (*(*cpi).ppi).fn_ptr[c::split_qtr_bsize(bs) as usize]
                    .vf
                    .expect("non-null");
                let mut esq = [[0u32; 2]; 2];
                for i in 0..2 {
                    vf(src, ss, ps[i], bw, &raw mut esq[i][0]);
                    vf(
                        src.offset((bh2 * ss + bw2) as isize),
                        ss,
                        ps[i].offset((bh2 * bw + bw2) as isize),
                        bw,
                        &raw mut esq[i][1],
                    );
                }
                out = Out::Quadrants(esq);
            }
            Op::PrepareWedgeRes0(bs, res0) => {
                let ((bw, bh), hbd) = (comp_bufs_ok(p, bs), is_cur_buf_hbd(xd) != 0);
                let (n, r0p, sp) = (
                    bw * bh,
                    res0.as_mut_ptr().cast::<i16>(),
                    &raw const (*x).plane[0].src,
                );
                sub(
                    bh,
                    bw,
                    r0p,
                    (*sp).buf,
                    (*sp).stride as isize,
                    bp(p.preds0[0], hbd),
                    bw as isize,
                    hbd,
                );
                let ssq = aom_sum_squares_i16.expect("non-null");
                out = Out::I64(c::wedge_sign_limit(
                    ssq(r0p, n as u32),
                    ssq(p.residual1, n as u32),
                ));
                av1_wedge_compute_delta_squares_c(r0p, r0p, p.residual1, n);
            }
            Op::WedgeSseModelRdSelf(bs, wi, ws) => {
                let (bw, bh) = comp_bufs_ok(p, bs);
                wedge_ok(bs, wi, ws);
                out = sse_rd(
                    bs,
                    p.residual1,
                    p.diff10,
                    av1_get_contiguous_soft_mask(wi, ws, bs),
                    bw * bh,
                    ws,
                );
            }
            Op::WedgeSignSseModelRdSelf(bs, wi, res0, lim) => {
                let (bw, bh) = comp_bufs_ok(p, bs);
                wedge_ok(bs, wi, 0);
                let n = bw * bh;
                let ws = av1_wedge_sign_from_residuals_c(
                    res0.as_ptr().cast(),
                    av1_get_contiguous_soft_mask(wi, 0, bs),
                    n,
                    lim,
                );
                wedge_ok(bs, wi, ws);
                out = sse_rd(
                    bs,
                    p.residual1,
                    p.diff10,
                    av1_get_contiguous_soft_mask(wi, ws, bs),
                    n,
                    ws,
                );
            }
            Op::DiffWtdMaskSse(bs, mt, sm) => {
                assert!((mt as u32) < DIFFWTD_MASK_TYPES && !(*xd).seg_mask.is_null());
                let ((bw, bh), hbd) = (comp_bufs_ok(p, bs), is_cur_buf_hbd(xd) != 0);
                let n = 1 << i32::from(num_pels_log2_lookup[bs as usize]);
                let mp = if mt == 0 {
                    (*xd).seg_mask
                } else {
                    sm.as_mut_ptr().cast()
                };
                let (p0, p1) = (bp(p.preds0[0], hbd), bp(p.preds1[0], hbd));
                if hbd {
                    av1_build_compound_diffwtd_mask_highbd_c(
                        mp,
                        mt,
                        p0,
                        bw,
                        p1,
                        bw,
                        bh,
                        bw,
                        (*xd).bd,
                    );
                } else {
                    av1_build_compound_diffwtd_mask_c(mp, mt, p0, bw, p1, bw, bh, bw);
                }
                out = sse_rd(bs, p.residual1, p.diff10, mp, n, 0);
            }
            Op::CopyScratchSegMask(bs, sm) => {
                assert!((bs as usize) < BLOCK_SIZES_ALL as usize && !(*xd).seg_mask.is_null());
                let len = 2usize << usize::from(num_pels_log2_lookup[bs as usize]);
                assert!(len <= 32768);
                ptr::copy_nonoverlapping(
                    sm.as_ptr().cast::<MaybeUninit<u8>>(),
                    (*xd).seg_mask.cast(),
                    len,
                );
            }
            Op::TxfmRdGateLevel(bs) => {
                out = Out::Int(get_txfm_rd_gate_level(
                    i32::from((*(*cm).seq_params).enable_masked_compound),
                    (&raw const (*cpi).sf.inter_sf.txfm_rd_gate_level).cast::<i32>(),
                    bs,
                    TX_SEARCH_COMP_TYPE_MODE as TX_SEARCH_CASE,
                    0,
                ))
            }
            Op::CheckTxfmEval(bs, r, s, l) => out = Out::Int(check_txfm_eval(x, bs, r, s, l, 1)),
            Op::ComputeSsePlaneY(bs) => {
                let (pd, pl) = (&raw const (*xd).plane[0], &raw const (*x).plane[0]);
                let pbs = get_plane_block_size(bs, (*pd).subsampling_x, (*pd).subsampling_y);
                let ((bw0, bh0), mut bw, mut bh) = (dims(pbs), 0, 0);
                get_visible_dimensions(x, 0, pbs, 0, 0, bw0, bh0, true, &raw mut bw, &raw mut bh);
                out = Out::I64(pixel_dist_visible_only(
                    cpi,
                    x,
                    (*pl).src.buf,
                    (*pl).src.stride,
                    (*pd).dst.buf,
                    (*pd).dst.stride,
                    pbs,
                    bh0,
                    bw0,
                    bh,
                    bw,
                ) as i64);
            }
            Op::InterInterCompoundMotionSearch(bs, m) => {
                assert!(!p.cur_mv.is_null());
                out = Out::Int(av1_interinter_compound_motion_search(
                    cpi, x, p.cur_mv, bs, m,
                ))
            }
            Op::BuildWedgeInterPredFromBuf(bs) => {
                comp_bufs_ok(p, bs);
                let s = p.strides.as_mut_ptr();
                av1_build_wedge_inter_predictor_from_buf(
                    xd,
                    bs,
                    0,
                    0,
                    p.preds0.as_mut_ptr(),
                    s,
                    p.preds1.as_mut_ptr(),
                    s,
                );
            }
            Op::MbmiMatchesCurMv => {
                assert!(!p.cur_mv.is_null());
                out = Out::Bool(
                    (*mbmi).mv[0].as_int == (*p.cur_mv.add(0)).as_int
                        && (*mbmi).mv[1].as_int == (*p.cur_mv.add(1)).as_int,
                )
            }
            Op::ReadMbmiUnions => {
                out = Out::Unions(
                    (*mbmi).interp_filters.as_int,
                    [(*mbmi).mv[0].as_int, (*mbmi).mv[1].as_int],
                )
            }
            Op::ReadCompStatUnions(j) => {
                assert!(j < MAX_COMP_RD_STATS as usize);
                let st = &raw const (*x).comp_rd_stats[j];
                out = Out::Unions(
                    (*st).filter.as_int,
                    [(*st).mv[0].as_int, (*st).mv[1].as_int],
                );
            }
            Op::GlobalMvFlags => {
                let (gm, rf) = ((*xd).global_motion, (*mbmi).ref_frame);
                assert!(
                    rf[0] >= 0
                        && (rf[0] as usize) < REF_FRAMES as usize
                        && rf[1] >= 0
                        && (rf[1] as usize) < REF_FRAMES as usize
                );
                out = Out::GlobalFlags([
                    is_global_mv_block(mbmi, (*gm.offset(rf[0] as isize)).wmtype),
                    is_global_mv_block(mbmi, (*gm.offset(rf[1] as isize)).wmtype),
                ]);
            }
            Op::FillDistWtdSegMask => {
                assert!(!(*xd).seg_mask.is_null());
                let (mut fwd, mut bck, mut udw) = (0, 0, 0);
                av1_dist_wtd_comp_weight_assign(
                    cm,
                    mbmi,
                    &raw mut fwd,
                    &raw mut bck,
                    &raw mut udw,
                    1,
                );
                ptr::write_bytes((*xd).seg_mask, (fwd * 4) as u8, 2 * MAX_SB_SQUARE as usize);
            }
            Op::FillConstSegMask(v) => {
                assert!(!(*xd).seg_mask.is_null());
                ptr::write_bytes((*xd).seg_mask, v, 2 * MAX_SB_SQUARE as usize)
            }
            Op::BuildSingleInterPreds(bs) => {
                comp_bufs_ok(p, bs);
                singles(p, bs);
            }
            Op::ComputePredsMse(bs) => {
                comp_bufs_ok(p, bs);
                let (mut sse, hbd) = (0u32, is_cur_buf_hbd(xd) != 0);
                let vf = (*(*cpi).ppi).fn_ptr[bs as usize].vf.expect("non-null");
                vf(
                    bp(p.preds0[0], hbd),
                    p.strides[0],
                    bp(p.preds1[0], hbd),
                    p.strides[0],
                    &raw mut sse,
                );
                out = Out::U32(sse);
            }
        }
        Access::Out(out)
    }
}

// SAFETY: caller guarantees `cpi`, `x`, `mbmi`, `args`, `rate_mv`, `tmp_rate2`,
// and `orig_dst` point to valid encoder structures for inter-intra mode search.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_handle_inter_intra_mode(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    mbmi: *mut MB_MODE_INFO,
    args: *mut HandleInterModeArgs,
    ref_best_rd: i64,
    rate_mv: *mut i32,
    tmp_rate2: *mut i32,
    orig_dst: *const BUFFER_SET,
) -> i32 {
    let mut tb = MaybeUninit::<crate::platform::Aligned16<[u8; 2048]>>::uninit();
    let mut ip = MaybeUninit::<crate::platform::Aligned16<[u8; 2048]>>::uninit();
    let mut env = env::CompEnv::new_inter_intra(
        cpi,
        x,
        mbmi,
        args,
        orig_dst,
        tb.as_mut_ptr().cast(),
        ip.as_mut_ptr().cast(),
    );
    core::handle_inter_intra_mode(&mut env, bsize, ref_best_rd, &mut *rate_mv, &mut *tmp_rate2)
}

// SAFETY: caller guarantees all pointers are valid encoder structures for
// compound-type RD search on the calling worker thread.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_compound_type_rd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    args: *mut HandleInterModeArgs,
    bsize: BLOCK_SIZE,
    cur_mv: *mut int_mv,
    mode_search_mask: i32,
    masked_compound_used: i32,
    orig_dst: *const BUFFER_SET,
    tmp_dst: *const BUFFER_SET,
    buffers: *const CompoundTypeRdBuffers,
    rate_mv: *mut i32,
    rd: *mut i64,
    rd_stats: *mut RD_STATS,
    ref_best_rd: i64,
    ref_skip_rd: i64,
    is_luma_interp_done: *mut i32,
    rd_thresh: i64,
) -> i32 {
    let mut env =
        env::CompEnv::new_compound_rd(cpi, x, args, bsize, cur_mv, orig_dst, tmp_dst, buffers);
    let cmv = [*cur_mv.add(0), *cur_mv.add(1)];
    core::compound_type_rd(
        &mut env,
        bsize,
        &cmv,
        mode_search_mask,
        masked_compound_used != 0,
        &mut *rate_mv,
        &mut *rd,
        &mut *rd_stats,
        ref_best_rd,
        ref_skip_rd,
        &mut *is_luma_interp_done,
        rd_thresh,
    )
}

#[cfg(test)]
mod tests {
    use super::core::*;
    use crate::types::*;

    #[test]
    fn top_comp_avg_est_rd_push_and_prune() {
        let mut top = [i64::MAX; 5];
        push_comp_avg_est_rd(&mut top, 300, 3); // num_top_cand = 2
        push_comp_avg_est_rd(&mut top, 100, 3);
        push_comp_avg_est_rd(&mut top, 200, 3);
        assert_eq!(&top[..2], &[100, 200]);
        assert!(prune_comp_eval_using_comp_avg_est_rd(&top, 250, 500, 3));
        assert!(!prune_comp_eval_using_comp_avg_est_rd(&top, 150, 500, 3));
        assert!(!prune_comp_eval_using_comp_avg_est_rd(
            &top,
            250,
            i64::MAX,
            3
        ));
    }

    #[test]
    fn valid_comp_types_and_masked_costs() {
        let mask = (1 << COMPOUND_AVERAGE as i32)
            | (1 << COMPOUND_DISTWTD as i32)
            | (1 << COMPOUND_WEDGE as i32)
            | (1 << COMPOUND_DIFFWTD as i32);
        let (valid, count) = compute_valid_comp_types(mask, true, 1, true, true, false, |_| true);
        assert_eq!(count, 3);
        assert_eq!(
            &valid[..count],
            &[
                COMPOUND_AVERAGE as COMPOUND_TYPE,
                COMPOUND_DISTWTD as COMPOUND_TYPE,
                COMPOUND_WEDGE as COMPOUND_TYPE,
            ]
        );

        let costs = calc_masked_type_cost([10, 20], [5, 7], [11, 13], true);
        assert_eq!(costs, [17, 15, 31, 33]);
    }

    #[test]
    fn pick_wedge_search_selects_lowest_rd_and_subtracts_idx_cost() {
        let idx_costs = [100, 20, 40, 80];
        let (rd, sign, idx, sse) = pick_wedge_search(4, 512, &idx_costs, |wi| {
            let sse = match wi {
                2 => 50,
                _ => 200,
            };
            (wi & 1, sse, 10, sse as i64)
        });
        assert_eq!(idx, 2);
        assert_eq!(sign, 0);
        assert_eq!(sse, 50);
        assert_eq!(rd, rd_cost(512, 50, 50) - rd_cost_rate_only(512, 40));
    }

    #[test]
    fn fast_wedge_mask_step_and_sign_estimation() {
        assert_eq!(fast_wedge_mask_step(7, 1, 16), Some((12, 14)));
        assert_eq!(fast_wedge_mask_step(7, 4, 16), None);
        assert_eq!(wedge_sign_from_quadrant_sse([[100, 50], [80, 90]]), 1);
        assert_eq!(wedge_sign_from_quadrant_sse([[50, 90], [100, 80]]), 0);
    }
}
