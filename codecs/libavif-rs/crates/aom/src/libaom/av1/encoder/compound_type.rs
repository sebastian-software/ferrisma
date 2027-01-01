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
    get_plane_block_size, is_cur_buf_hbd, is_global_mv_block, is_masked_compound_type,
};
use crate::av1::common::common_data::{block_size_high, block_size_wide, max_txsize_rect_lookup};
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
    use super::scratch::{MaskBuf, ResBuf};
    use crate::av1::common::av1_common_int::num_planes_from_seq;
    use crate::av1::common::blockd::have_newmv_in_inter_mode;
    use crate::av1::common::common_data::{num_pels_log2_lookup, size_group_lookup};
    use crate::av1::common::reconinter::{av1_is_wedge_used, is_interinter_compound_used};
    use crate::av1::encoder::rdopt_utils::get_rd_thresh_from_best_rd;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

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
        SubInterIntraResiduals(BLOCK_SIZE, &'b mut ResBuf, &'b mut ResBuf),
        WedgeSseModelRdBuf(BLOCK_SIZE, i8, &'b ResBuf, &'b ResBuf),
        CompoundSingleMotionSearch(BLOCK_SIZE, int_mv),
        GetInterPredsMaskedCompound(BLOCK_SIZE),
        WedgeQuadrantSse(BLOCK_SIZE),
        PrepareWedgeRes0(BLOCK_SIZE, &'b mut ResBuf),
        WedgeSseModelRdSelf(BLOCK_SIZE, i8, i8),
        WedgeSignSseModelRdSelf(BLOCK_SIZE, i8, &'b ResBuf, i64),
        DiffWtdMaskSse(BLOCK_SIZE, u8, &'b mut MaskBuf),
        CopyScratchSegMask(BLOCK_SIZE, &'b MaskBuf),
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
        let mut r1 = ResBuf::new();
        let mut d10 = ResBuf::new();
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
            let mut res0 = ResBuf::new();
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
        let mut sm = MaskBuf::new();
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

mod scratch {
    use super::env::fail_comp;
    use crate::platform::{Aligned16, Aligned32};
    use ::core::mem::MaybeUninit;

    /// Uninitialized stack storage that records how many leading elements a
    /// request has written, so that readers never see uninitialized memory and
    /// the 32 KiB buffers need no zeroing.
    pub(super) struct Scratch<A> {
        buf: MaybeUninit<A>,
        init: usize,
    }

    pub(super) type ResBuf = Scratch<Aligned32<[i16; 16384]>>;
    pub(super) type MaskBuf = Scratch<Aligned16<[u8; 32768]>>;

    impl<A> Scratch<A> {
        #[inline(always)]
        pub(super) fn new() -> Self {
            Self {
                buf: MaybeUninit::uninit(),
                init: 0,
            }
        }

        /// Pointer to at least `n` initialized elements.
        #[inline(always)]
        pub(super) fn filled<E>(&self, n: i32) -> *const E {
            if usize::try_from(n).map_or(true, |n| n > self.init) {
                fail_comp("scratch buffer not filled");
            }
            self.buf.as_ptr().cast()
        }

        #[inline(always)]
        pub(super) fn storage<E>(&mut self) -> *mut E {
            self.buf.as_mut_ptr().cast()
        }

        // SAFETY: the first `n` elements must be initialized.
        #[inline(always)]
        pub(super) unsafe fn set_filled(&mut self, n: i32) {
            self.init = n as usize;
        }
    }
}
use scratch::{MaskBuf, ResBuf};

mod env {
    use super::*;

    /// Lifetime-bound boundary around `AV1_COMP` (disjoint read-only fields),
    /// `MACROBLOCK`, `MB_MODE_INFO`, `HandleInterModeArgs`, and scratch buffers
    /// for `compound_type`. Never forms `&AV1_COMP` because `x` may alias
    /// `(*cpi).td.mb`.
    pub(super) struct Ptrs {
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

    #[cfg_attr(not(debug_assertions), inline(always))]
    fn ct_brw<'a>(e: &'a mut CompEnv<'_>, req: B) -> BO<'a> {
        use BO as O;
        let (c, x, mb, a, cmv) = (e.p.cpi, e.p.x, e.p.mbmi, e.p.args, e.p.cur_mv);
        match req {
            B::ArgsIi(r) if a.is_null() || r >= REF_FRAMES as usize => fail_comp("ArgsIi OOB"),
            B::CurMv(k) if cmv.is_null() || k >= 2 => fail_comp("CurMv OOB"),
            B::GmType(r) if r >= REF_FRAMES as usize => fail_comp("GmType OOB"),
            B::WedgeTypes(i) if i >= BLOCK_SIZES_ALL as usize => fail_comp("WedgeTypes OOB"),
            B::MbmiMv(k) if k >= 2 => fail_comp("MbmiMv OOB"),
            B::StatF(j) if j >= MAX_COMP_RD_STATS as usize => fail_comp("StatF OOB"),
            B::StatMv(j, k) if j >= MAX_COMP_RD_STATS as usize || k >= 2 => fail_comp("StatMv OOB"),
            _ => {}
        }
        let chk = |ok: bool| {
            if !ok {
                fail_comp("ct_brw null");
            }
        };
        // SAFETY: `CompEnv::new` guarantees valid, disjoint encoder pointers for `'a`;
        // all indices, lengths, and nullable sub-pointers are validated above or via `chk`.
        unsafe {
            match req {
                B::State => {
                    chk(!mb.is_null() && !a.is_null());
                    O::St(&(*c).oxcf, &(*c).sf, &mut *x, &mut *mb, &mut *a)
                }
                B::Seq => {
                    chk(!(*c).common.seq_params.is_null());
                    O::Seq(&*(*c).common.seq_params, &(*c).sf)
                }
                B::Hbd => {
                    chk(!(*x).e_mbd.cur_buf.is_null());
                    O::Bool(is_cur_buf_hbd(&raw const (*x).e_mbd) != 0)
                }
                B::WedgeTypes(i) => O::Int(av1_wedge_params_lookup[i].wedge_types),
                B::ArgsIi(r) => {
                    chk(!(*a).inter_intra_mode.is_null());
                    O::Ii(&mut *(*a).inter_intra_mode.add(r))
                }
                B::CurMv(k) => O::U32((*cmv.add(k)).as_int),
                B::MbmiF => {
                    chk(!mb.is_null());
                    O::U32((*mb).interp_filters.as_int)
                }
                B::MbmiMv(k) => {
                    chk(!mb.is_null());
                    O::U32((*mb).mv[k].as_int)
                }
                B::StatF(j) => O::U32((*x).comp_rd_stats[j].filter.as_int),
                B::StatMv(j, k) => O::U32((*x).comp_rd_stats[j].mv[k].as_int),
                B::GmType(r) => {
                    chk(!(*x).e_mbd.global_motion.is_null());
                    O::Gm((*(*x).e_mbd.global_motion.add(r)).wmtype)
                }
            }
        }
    }

    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) fn ct_ffi(e: &mut CompEnv<'_>, call: F<'_>) -> FO {
        use av1_build_compound_diffwtd_mask_c as dwm;
        use av1_build_compound_diffwtd_mask_highbd_c as dwmh;
        use av1_build_inter_predictors_for_planes_single_buf as sbuf;
        use av1_build_intra_predictors_for_interintra as iip;
        use av1_build_wedge_inter_predictor_from_buf as wip;
        use av1_combine_interintra as cii;
        use av1_compound_single_motion_search as csms;
        use av1_dist_wtd_comp_weight_assign as dww;
        use av1_enc_build_inter_predictor as bip;
        use av1_estimate_txfm_yrd as eyrd;
        use av1_get_contiguous_soft_mask as smask;
        use av1_get_skip_txfm_context as sctx;
        use av1_interinter_compound_motion_search as icms;
        use av1_ref_frame_type as rft;
        use av1_wedge_compute_delta_squares_c as wdsq;
        use av1_wedge_sign_from_residuals_c as wsign;
        use av1_wedge_sse_from_residuals_c as wsse;
        use get_comp_group_idx_context as cgc;
        use get_comp_index_context as cic;
        use get_txfm_rd_gate_level as gtl;
        use get_visible_dimensions as gvd;
        use pixel_dist_visible_only as pdv;
        const MC: usize = MODELRD_TYPE_MASKED_COMPOUND as usize;
        const TC: TX_SEARCH_CASE = TX_SEARCH_COMP_TYPE_MODE as TX_SEARCH_CASE;
        let hbd = is_hbd(e);
        let bp = |q: *const u8| if hbd { convert_to_byteptr(q) } else { q };
        let (mut bw, mut bh, mut n) = (0i32, 0i32, 0i32);
        match &call {
            F::Ip(bs, uo, p0, p1) => {
                _ = blk(e, *bs);
                let planes = if e.seq_and_sf().0.monochrome != 0 {
                    1
                } else {
                    MAX_MB_PLANE
                };
                if *p0 < 0 || *p1 < *p0 || *p1 >= planes || (*uo && e.p.orig_dst.is_null()) {
                    fail_comp("Ip invalid");
                }
                // Only the compound environment has a second reference picture.
                let second = i32::from(e.state_mut().3.ref_frame[1]) > INTRA_FRAME as i32;
                need(!second || !e.p.cur_mv.is_null(), "Ip second reference");
                // The predictor derives the difference-weighted mask with plane 0.
                seg_ok(e, *bs, *p0 > 0);
            }
            F::Rdst(t, np) => {
                if !(0..=MAX_MB_PLANE).contains(np)
                    || (*t && e.p.tmp_dst.is_null())
                    || (!*t && e.p.orig_dst.is_null())
                {
                    fail_comp("Rdst invalid");
                }
            }
            F::Ii(bs) => {
                (bw, bh) = ii_dims(e, *bs);
                need(!e.p.orig_dst.is_null(), "Ii null dst");
            }
            F::Cii(bs, tmp) => {
                (bw, bh) = ii_dims(e, *bs);
                need(
                    e.fill.intra && (e.fill.tmp || !*tmp),
                    "interintra buffer not filled",
                );
                seg_ok(e, *bs, false);
            }
            F::Mrd(bs, t) => {
                _ = blk(e, *bs);
                if *t >= model_rd_sb_fn.len() {
                    fail_comp("Mrd OOB");
                }
            }
            F::Msse(bs, _) => {
                (bw, bh) = blk(e, *bs);
                n = bw * bh;
            }
            F::Eyrd(bs, ..) => _ = blk(e, *bs),
            F::SubIi(bs, ..) => {
                (bw, bh) = ii_dims(e, *bs);
                need(e.fill.intra && e.fill.tmp, "interintra buffer not filled");
                n = bw * bh;
            }
            F::SubComp(bs) => {
                (bw, bh) = comp_bufs_ok(e, *bs);
                n = bw * bh;
            }
            F::VfPreds(bs) => {
                (bw, bh) = comp_bufs_ok(e, *bs);
                need(e.fill.pred == [true; 2], "prediction not filled");
            }
            F::Wp(bs) => {
                (bw, bh) = comp_bufs_ok(e, *bs);
                need(e.fill.pred == [true; 2], "prediction not filled");
                let m = &*e.state_mut().3;
                need(
                    i32::from(m.ref_frame[1]) > INTRA_FRAME as i32
                        && is_masked_compound_type(m.interinter_comp.type_0) != 0,
                    "no compound mask",
                );
                seg_ok(e, *bs, true);
            }
            F::VfQuad(bs, i) => {
                (bw, bh) = comp_bufs_ok(e, *bs);
                if *i >= 2 {
                    fail_comp("VfQuad OOB");
                }
                need(e.fill.pred[*i], "prediction not filled");
            }
            F::PrepRes0(bs, _) => {
                (bw, bh) = comp_bufs_ok(e, *bs);
                need(e.fill.pred[0] && e.fill.res, "prediction not filled");
                n = bw * bh;
            }
            F::WsseBuf(bs, wi, ..) => {
                (bw, bh) = blk(e, *bs);
                wedge_ok(e, *bs, *wi, 0);
                n = bw * bh;
            }
            F::WsseSelf(bs, wi, ws) => {
                (bw, bh) = comp_bufs_ok(e, *bs);
                wedge_ok(e, *bs, *wi, *ws);
                need(e.fill.res, "residual not filled");
                n = bw * bh;
            }
            F::Wsign(bs, wi, ..) => {
                (bw, bh) = blk(e, *bs);
                wedge_ok(e, *bs, *wi, 0);
                n = bw * bh;
            }
            F::Sms(bs, _, wi) => {
                (bw, bh) = ii_dims(e, *bs);
                wedge_ok(e, *bs, *wi, 1);
                need(e.fill.intra, "interintra buffer not filled");
            }
            F::Sbuf(bs, i) => {
                (bw, bh) = comp_bufs_ok(e, *bs);
                if *i != 0 && *i != 1 {
                    fail_comp("Sbuf OOB");
                }
            }
            F::Dw(bs, mt, _) => {
                (bw, bh) = comp_bufs_ok(e, *bs);
                n = bw * bh;
                if u32::from(*mt) >= DIFFWTD_MASK_TYPES || e.state_mut().2.e_mbd.seg_mask.is_null()
                {
                    fail_comp("Dw invalid");
                }
                need(
                    e.fill.pred == [true; 2] && e.fill.res,
                    "prediction not filled",
                );
            }
            F::Cpm(bs, _) => {
                (bw, bh) = blk(e, *bs);
                if e.state_mut().2.e_mbd.seg_mask.is_null() {
                    fail_comp("Cpm invalid");
                }
                n = bw * bh;
            }
            F::SegFill(_) => {
                if e.state_mut().2.e_mbd.seg_mask.is_null() {
                    fail_comp("SegFill null");
                }
            }
            F::Glvl(bs, _) | F::Ctxf(bs, ..) => _ = blk(e, *bs),
            F::PdvY(pbs) => (bw, bh) = blk(e, *pbs),
            F::Cms(bs, _) => {
                _ = blk(e, *bs);
                if e.p.cur_mv.is_null() {
                    fail_comp("Cms null cur_mv");
                }
                let second = i32::from(e.state_mut().3.ref_frame[1]) > INTRA_FRAME as i32;
                need(second, "Cms second reference");
                seg_ok(e, *bs, true);
            }
            F::Rft | F::Cgc | F::Cic | F::Sctx | F::Dwf | F::Gmv(_) => {}
        }
        let p = &mut e.p;
        let (c, x, mb, ip, r1p, d10p) = (p.cpi, p.x, p.mbmi, p.intrapred, p.residual1, p.diff10);
        let (sa, p0a, p1a) = (
            p.strides.as_mut_ptr(),
            p.preds0.as_mut_ptr(),
            p.preds1.as_mut_ptr(),
        );
        let (odp, tdp, cmv, tb) = (p.orig_dst, p.tmp_dst, p.cur_mv, p.tmp_buf);
        let (q0, q1, qi0, qi1) = (
            bp(p.preds0[0]),
            bp(p.preds1[0]),
            bp(p.intrapred_raw),
            bp(p.tmp_buf_raw),
        );
        let (z3, z6) = (ptr::null_mut::<i32>(), ptr::null_mut::<i64>());
        let (mut r, mut d, mut sk, mut se, mut s32, mut s32b) = (0i32, 0i64, 0u8, 0i64, 0u32, 0u32);
        let (mut vbw, mut vbh, mut f, mut b, mut u) = (0i32, 0i32, 0i32, 0i32, 0i32);
        let (mut v1, mut u1, mut u2, mut i8o) = (0i64, 0u64, 0u64, 0i8);
        let (pr, pd, pk, pe, ps, psb) = (
            &raw mut r,
            &raw mut d,
            &raw mut sk,
            &raw mut se,
            &raw mut s32,
            &raw mut s32b,
        );
        let (pbw, pbh, pf, pb, pu) = (
            &raw mut vbw,
            &raw mut vbh,
            &raw mut f,
            &raw mut b,
            &raw mut u,
        );
        let ps0 = p.strides[0];
        let bwo = ((bh >> 1) * bw + (bw >> 1)) as isize;
        // SAFETY: `CompEnv::new` guarantees valid, disjoint encoder pointers;
        // every block size, slice length, wedge index/sign, plane range, and null check is enforced above.
        unsafe {
            let (cm, xd) = (&raw const (*c).common, &raw mut (*x).e_mbd);
            let (sb, ss) = ((*x).plane[0].src.buf, (*x).plane[0].src.stride);
            let (db, ds) = ((*xd).plane[0].dst.buf, (*xd).plane[0].dst.stride);
            let gl = (&raw const (*c).sf.inter_sf.txfm_rd_gate_level).cast();
            let sub = if hbd {
                aom_highbd_subtract_block.expect("s")
            } else {
                aom_subtract_block.expect("s")
            };
            match call {
                F::Rft => v1 = i64::from(rft((*mb).ref_frame.as_ptr())),
                F::Cgc => v1 = cgc(xd) as i64,
                F::Cic => v1 = cic(cm, xd) as i64,
                F::Ip(bs, uo, p0, p1) => {
                    bip(
                        cm,
                        xd,
                        (*xd).mi_row,
                        (*xd).mi_col,
                        if uo { odp } else { ptr::null() },
                        bs,
                        p0,
                        p1,
                    );
                    if !uo && p0 == 0 && db == tb {
                        e.fill.tmp = true;
                    }
                    e.fill.mask |= p0 == 0
                        && i32::from((*mb).ref_frame[1]) > INTRA_FRAME as i32
                        && u32::from((*mb).interinter_comp.type_0) == COMPOUND_DIFFWTD;
                }
                F::Rdst(t, np) => restore_dst_buf(xd, if t { *tdp } else { *odp }, np),
                F::Ii(bs) => {
                    iip(cm, xd, bs, 0, odp, ip, bw);
                    e.fill.intra = true;
                }
                F::Cii(bs, true) => cii(xd, bs, 0, tb, bw, ip, bw),
                F::Cii(bs, false) => cii(xd, bs, 0, db, ds, ip, bw),
                F::Mrd(bs, t) => {
                    model_rd_sb_fn[t].expect("m")(c, bs, x, xd, 0, 0, pr, pd, pk, pe, z3, z6, z6)
                }
                F::Msse(bs, s) => model_rd_sse_fn[MC].expect("m")(c, x, bs, 0, s, n, pr, pd),
                F::Eyrd(bs, th, rd) => {
                    v1 = eyrd(c, x, rd, th, bs, max_txsize_rect_lookup[bs as usize])
                }
                F::Sctx => v1 = sctx(xd) as i64,
                F::SubIi(_, r1, d10) => {
                    sub(bh, bw, r1.storage(), bw as _, sb, ss as _, qi1, bw as _);
                    sub(bh, bw, d10.storage(), bw as _, qi1, bw as _, qi0, bw as _);
                    (r1.set_filled(n), d10.set_filled(n));
                }
                F::SubComp(bs) => {
                    (
                        sbuf(xd, bs, 0, 0, 0, p0a, sa),
                        sbuf(xd, bs, 0, 0, 1, p1a, sa),
                    );
                    sub(bh, bw, r1p, bw as _, sb, ss as _, q1, bw as _);
                    sub(bh, bw, d10p, bw as _, q1, bw as _, q0, bw as _);
                    (e.fill.pred, e.fill.res) = ([true; 2], true);
                }
                F::PrepRes0(_, r0) => {
                    let p0: *mut i16 = r0.storage();
                    let ssq = aom_sum_squares_i16.expect("s");
                    sub(bh, bw, p0, bw as _, sb, ss as _, q0, bw as _);
                    (u1, u2) = (ssq(p0, n as u32), ssq(r1p, n as u32));
                    wdsq(p0, p0, r1p, n);
                    r0.set_filled(n);
                }
                F::WsseBuf(bs, wi, r1, d10) => {
                    u1 = wsse(r1.filled(n), d10.filled(n), smask(wi, 0, bs), n)
                }
                F::WsseSelf(bs, wi, ws) => u1 = wsse(r1p, d10p, smask(wi, ws, bs), n),
                F::Wsign(bs, wi, r0, lm) => i8o = wsign(r0.filled(n), smask(wi, 0, bs), n, lm),
                F::Sms(bs, mv, wi) => {
                    _ = csms(
                        c,
                        x,
                        bs,
                        &raw mut (*mv).as_mv,
                        ip,
                        smask(wi, 1, bs),
                        bw,
                        pr,
                        0,
                    )
                }
                F::Sbuf(bs, i) => {
                    sbuf(xd, bs, 0, 0, i, if i == 0 { p0a } else { p1a }, sa);
                    e.fill.pred[i as usize] = true;
                }
                F::VfPreds(bs) => {
                    _ = (*(*c).ppi).fn_ptr[bs as usize].vf.expect("v")(q0, ps0, q1, ps0, ps)
                }
                F::VfQuad(bs, i) => {
                    let (q, vf) = (
                        if i == 0 { q0 } else { q1 },
                        (*(*c).ppi).fn_ptr[core::split_qtr_bsize(bs) as usize]
                            .vf
                            .expect("v"),
                    );
                    let so = ((bh >> 1) * ss + (bw >> 1)) as isize;
                    _ = (
                        vf(sb, ss, q, bw, ps),
                        vf(sb.offset(so), ss, q.offset(bwo), bw, psb),
                    );
                }
                F::Dw(_, mt, sm) => {
                    let mp = if mt == 0 {
                        (*xd).seg_mask
                    } else {
                        sm.storage()
                    };
                    if hbd {
                        dwmh(mp, mt, q0, bw, q1, bw, bh, bw, (*xd).bd)
                    } else {
                        dwm(mp, mt, q0, bw, q1, bw, bh, bw)
                    }
                    if mt == 0 {
                        e.fill.mask = true;
                    } else {
                        sm.set_filled(n);
                    }
                    u1 = wsse(r1p, d10p, mp, n);
                }
                F::Cpm(_, sm) => {
                    ptr::copy_nonoverlapping(sm.filled::<u8>(n), (*xd).seg_mask, n as usize);
                    e.fill.mask = true;
                }
                F::SegFill(v) => {
                    ptr::write_bytes((*xd).seg_mask, v, 2 * MAX_SB_SQUARE as usize);
                    e.fill.mask = true;
                }
                F::Glvl(bs, en) => v1 = gtl(en, gl, bs, TC, 0) as i64,
                F::Ctxf(bs, r_, s, l) => v1 = check_txfm_eval(x, bs, r_, s, l, 1) as i64,
                F::PdvY(pbs) => {
                    _ = gvd(x, 0, pbs, 0, 0, bw, bh, true, pbw, pbh);
                    v1 = pdv(c, x, sb, ss, db, ds, pbs, bh, bw, vbh, vbw) as i64;
                }
                F::Cms(bs, m) => v1 = icms(c, x, cmv, bs, m) as i64,
                F::Wp(bs) => wip(xd, bs, 0, 0, p0a, sa, p1a, sa),
                F::Dwf => dww(cm, mb, pf, pb, pu, 1),
                F::Gmv(t) => v1 = is_global_mv_block(mb, t) as i64,
            }
        }
        FO {
            r,
            d,
            s32,
            s32b,
            f,
            v1,
            u1,
            u2,
            i8o,
        }
    }

    pub(super) type A16 = MaybeUninit<crate::platform::Aligned16<[u8; 2048]>>;

    #[inline(always)]
    pub(super) fn p_ii_bufs(
        cpi: *const AV1_COMP,
        x: *mut MACROBLOCK,
        mbmi: *mut MB_MODE_INFO,
        args: *mut HandleInterModeArgs,
        orig_dst: *const BUFFER_SET,
        tb: &mut A16,
        ip: &mut A16,
    ) -> Ptrs {
        p_ii(
            cpi,
            x,
            mbmi,
            args,
            orig_dst,
            tb.as_mut_ptr().cast(),
            ip.as_mut_ptr().cast(),
        )
    }

    #[inline(always)]
    pub(super) fn p_ii(
        cpi: *const AV1_COMP,
        x: *mut MACROBLOCK,
        mbmi: *mut MB_MODE_INFO,
        args: *mut HandleInterModeArgs,
        orig_dst: *const BUFFER_SET,
        tmp_buf_raw: *mut u8,
        intrapred_raw: *mut u8,
    ) -> Ptrs {
        Ptrs {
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
            tmp_buf_raw,
            intrapred_raw,
            tmp_buf: ptr::null_mut(),
            intrapred: ptr::null_mut(),
        }
    }

    #[cfg(test)]
    impl Ptrs {
        pub(super) fn set_compound(
            &mut self,
            preds: [*mut u8; 2],
            res: [*mut i16; 2],
            cur_mv: *const int_mv,
        ) {
            (self.preds0, self.preds1) = ([preds[0]], [preds[1]]);
            (self.residual1, self.diff10, self.cur_mv) = (res[0], res[1], cur_mv);
        }

        pub(super) fn set_stride(&mut self, stride: i32) {
            self.strides = [stride];
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn p_rd(
        cpi: *const AV1_COMP,
        x: *mut MACROBLOCK,
        args: *mut HandleInterModeArgs,
        bsize: BLOCK_SIZE,
        cur_mv: *const int_mv,
        orig_dst: *const BUFFER_SET,
        tmp_dst: *const BUFFER_SET,
    ) -> Ptrs {
        Ptrs {
            cpi,
            x,
            mbmi: ptr::null_mut(),
            args,
            orig_dst,
            tmp_dst,
            cur_mv,
            preds0: [ptr::null_mut()],
            preds1: [ptr::null_mut()],
            strides: [i32::from(block_size_wide[bsize as usize])],
            residual1: ptr::null_mut(),
            diff10: ptr::null_mut(),
            tmp_buf_raw: ptr::null_mut(),
            intrapred_raw: ptr::null_mut(),
            tmp_buf: ptr::null_mut(),
            intrapred: ptr::null_mut(),
        }
    }

    pub(super) struct CompEnv<'a> {
        p: Ptrs,
        /// Block size of the mode info; every request must use it.
        bs: BLOCK_SIZE,
        fill: Fill,
        _marker: PhantomData<&'a mut MACROBLOCK>,
    }

    /// Buffers that a request of this environment has already written.
    #[derive(Default)]
    struct Fill {
        pred: [bool; 2],
        res: bool,
        tmp: bool,
        intra: bool,
        mask: bool,
    }

    #[cold]
    #[inline(never)]
    pub(super) fn fail_comp(msg: &str) -> ! {
        panic!("compound_type: {msg}")
    }

    #[inline(always)]
    fn need(ok: bool, msg: &str) {
        if !ok {
            fail_comp(msg);
        }
    }

    /// Dimensions of `bs`, which must be the block size of this environment.
    #[inline(always)]
    fn blk(e: &mut CompEnv<'_>, bs: BLOCK_SIZE) -> (i32, i32) {
        let i = bs as usize;
        if i >= BLOCK_SIZES_ALL as usize {
            fail_comp("bsize OOB");
        }
        if bs != e.bs || e.state_mut().3.bsize != bs {
            fail_comp("bsize mismatch");
        }
        (i32::from(block_size_wide[i]), i32::from(block_size_high[i]))
    }

    #[inline(always)]
    fn wedge_ok(e: &mut CompEnv<'_>, bs: BLOCK_SIZE, wi: i8, ws: i8) {
        let i = bs as usize;
        if i >= BLOCK_SIZES_ALL as usize {
            fail_comp("wedge bsize OOB");
        }
        let BO::Int(wt) = ct_brw(e, B::WedgeTypes(i)) else {
            unreachable!()
        };
        if wi < 0 || i32::from(wi) >= wt || (ws != 0 && ws != 1) {
            fail_comp("wedge index/sign OOB");
        }
    }

    /// Checks the mask selection of the mode info before a masked prediction
    /// reads it; `mask` asks for an already computed difference-weighted mask.
    #[inline(always)]
    fn seg_ok(e: &mut CompEnv<'_>, bs: BLOCK_SIZE, mask: bool) {
        let m = &*e.state_mut().3;
        let (ic, second) = (m.interinter_comp, m.ref_frame[1]);
        let (iw, ii) = (m.use_wedge_interintra() != 0, m.interintra_wedge_index);
        if i32::from(second) > INTRA_FRAME as i32 {
            match u32::from(ic.type_0) {
                COMPOUND_WEDGE => wedge_ok(e, bs, ic.wedge_index, ic.wedge_sign),
                COMPOUND_DIFFWTD => need(
                    !e.state_mut().2.e_mbd.seg_mask.is_null() && (e.fill.mask || !mask),
                    "seg_mask not filled",
                ),
                _ => {}
            }
        } else if i32::from(second) == INTRA_FRAME as i32 && iw {
            wedge_ok(e, bs, ii, 0);
        }
    }

    #[inline(always)]
    fn comp_bufs_ok(e: &mut CompEnv<'_>, bs: BLOCK_SIZE) -> (i32, i32) {
        let (bw, bh) = blk(e, bs);
        let p = &e.p;
        let n = (bw as usize).checked_mul(bh as usize).unwrap_or(usize::MAX);
        if n > 16384
            || p.strides[0] != bw
            || p.preds0[0].is_null()
            || p.preds1[0].is_null()
            || p.residual1.is_null()
            || p.diff10.is_null()
        {
            fail_comp("compound buffers invalid");
        }
        (bw, bh)
    }

    pub(super) enum B {
        State,
        Seq,
        Hbd,
        WedgeTypes(usize),
        ArgsIi(usize),
        CurMv(usize),
        MbmiF,
        MbmiMv(usize),
        StatF(usize),
        StatMv(usize, usize),
        GmType(usize),
    }

    pub(super) enum BO<'a> {
        St(
            &'a AV1EncoderConfig,
            &'a SPEED_FEATURES,
            &'a mut MACROBLOCK,
            &'a mut MB_MODE_INFO,
            &'a mut HandleInterModeArgs,
        ),
        Seq(&'a SequenceHeader, &'a SPEED_FEATURES),
        Bool(bool),
        Int(i32),
        U32(u32),
        Ii(&'a mut INTERINTRA_MODE),
        Gm(TransformationType),
    }

    pub(super) enum F<'b> {
        Rft,
        Cgc,
        Cic,
        Ip(BLOCK_SIZE, bool, i32, i32),
        Rdst(bool, i32),
        Ii(BLOCK_SIZE),
        Cii(BLOCK_SIZE, bool),
        Mrd(BLOCK_SIZE, usize),
        Msse(BLOCK_SIZE, i64),
        Eyrd(BLOCK_SIZE, i64, &'b mut RD_STATS),
        Sctx,
        SubIi(BLOCK_SIZE, &'b mut ResBuf, &'b mut ResBuf),
        SubComp(BLOCK_SIZE),
        PrepRes0(BLOCK_SIZE, &'b mut ResBuf),
        WsseBuf(BLOCK_SIZE, i8, &'b ResBuf, &'b ResBuf),
        WsseSelf(BLOCK_SIZE, i8, i8),
        Wsign(BLOCK_SIZE, i8, &'b ResBuf, i64),
        Sms(BLOCK_SIZE, &'b mut int_mv, i8),
        Sbuf(BLOCK_SIZE, i32),
        VfPreds(BLOCK_SIZE),
        VfQuad(BLOCK_SIZE, usize),
        Dw(BLOCK_SIZE, u8, &'b mut MaskBuf),
        Cpm(BLOCK_SIZE, &'b MaskBuf),
        SegFill(u8),
        Glvl(BLOCK_SIZE, i32),
        Ctxf(BLOCK_SIZE, i64, i64, i32),
        PdvY(BLOCK_SIZE),
        Cms(BLOCK_SIZE, PREDICTION_MODE),
        Wp(BLOCK_SIZE),
        Dwf,
        Gmv(TransformationType),
    }

    pub(super) struct FO {
        pub(super) r: i32,
        pub(super) d: i64,
        pub(super) s32: u32,
        pub(super) s32b: u32,
        pub(super) f: i32,
        pub(super) v1: i64,
        pub(super) u1: u64,
        pub(super) u2: u64,
        pub(super) i8o: i8,
    }

    impl CompEnv<'_> {
        // SAFETY: Every non-null pointer in `p` and `b` must be valid and non-aliasing for `'a`
        // (`cpi` is accessed only via disjoint leaf fields). The encoder state behind `cpi` and
        // `x` must be set up for the block that `x.e_mbd` points at: reference buffers, source and
        // destination planes, neighbor mode info and `fn_ptr` belong to the current frame, and
        // `mbmi` describes a block inside the current tile. `orig_dst`, `tmp_dst` and `seg_mask`
        // cover that block (`seg_mask` with `2 * MAX_SB_SQUARE` bytes); the buffers of `b` hold
        // `2 * MAX_SB_SQUARE` bytes and `MAX_SB_SQUARE` residuals, `tmp_buf_raw` and
        // `intrapred_raw` hold 2048 bytes, `cur_mv` two and `inter_intra_mode` `REF_FRAMES`
        // entries. The buffers may be uninitialized; `fill` tracks what has been written.
        #[inline(always)]
        pub(super) unsafe fn new(mut p: Ptrs, b: *const CompoundTypeRdBuffers, ii: bool) -> Self {
            if !ii {
                p.mbmi = *(*p.x).e_mbd.mi;
            }
            let _marker = PhantomData;
            let (bs, fill) = ((*p.mbmi).bsize, Fill::default());
            let mut e = Self {
                p,
                bs,
                fill,
                _marker,
            };
            e.init_bufs(b.as_ref(), ii);
            e
        }

        /// Marks both prediction buffers as written, as after `F::SubComp`.
        #[cfg(test)]
        pub(super) fn mark_predicted(&mut self) {
            self.fill.pred = [true; 2];
        }

        #[inline(always)]
        pub(super) fn run_ii(
            &mut self,
            bs: BLOCK_SIZE,
            r0: i64,
            rm: &mut i32,
            r2: &mut i32,
        ) -> i32 {
            super::core::handle_inter_intra_mode(self, bs, r0, rm, r2)
        }

        #[inline(always)]
        fn init_bufs(&mut self, b: Option<&CompoundTypeRdBuffers>, is_ii: bool) {
            if is_ii {
                let BO::Bool(h) = ct_brw(self, B::Hbd) else {
                    unreachable!()
                };
                let cv = |q: *mut u8| {
                    if h {
                        convert_to_byteptr(q).cast_mut()
                    } else {
                        q
                    }
                };
                (self.p.tmp_buf, self.p.intrapred) =
                    (cv(self.p.tmp_buf_raw), cv(self.p.intrapred_raw));
            } else if let Some(b) = b {
                (
                    self.p.preds0,
                    self.p.preds1,
                    self.p.residual1,
                    self.p.diff10,
                ) = ([b.pred0], [b.pred1], b.residual1, b.diff10);
            }
        }

        #[inline(always)]
        pub(super) fn run_rd(
            &mut self,
            a: (BLOCK_SIZE, i32, i32, i64, i64, i64),
            rm: &mut i32,
            rd: &mut i64,
            rs: &mut RD_STATS,
            dn: &mut i32,
        ) -> i32 {
            let BO::U32(m0) = ct_brw(self, B::CurMv(0)) else {
                unreachable!()
            };
            let BO::U32(m1) = ct_brw(self, B::CurMv(1)) else {
                unreachable!()
            };
            let cmv = [int_mv { as_int: m0 }, int_mv { as_int: m1 }];
            super::core::compound_type_rd(
                self,
                a.0,
                &cmv,
                a.1,
                a.2 != 0,
                rm,
                rd,
                rs,
                a.3,
                a.4,
                dn,
                a.5,
            )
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
            let BO::St(o, s, x, m, a) = ct_brw(self, B::State) else {
                unreachable!()
            };
            (o, s, x, m, a)
        }

        #[inline(always)]
        pub(super) fn seq_and_sf(&mut self) -> (&SequenceHeader, &SPEED_FEATURES) {
            let BO::Seq(sp, sf) = ct_brw(self, B::Seq) else {
                unreachable!()
            };
            (sp, sf)
        }

        #[inline(always)]
        pub(super) fn exec(&mut self, op: super::core::CompOp<'_>) -> super::core::CompOut {
            dispatch_c(self, op)
        }
    }

    fn is_hbd(e: &mut CompEnv<'_>) -> bool {
        let BO::Bool(b) = ct_brw(e, B::Hbd) else {
            unreachable!()
        };
        b
    }

    fn bd_round(e: &mut CompEnv<'_>) -> i32 {
        if is_hbd(e) {
            (e.state_mut().2.e_mbd.bd - 8) * 2
        } else {
            0
        }
    }

    fn ii_dims(e: &mut CompEnv<'_>, bs: BLOCK_SIZE) -> (i32, i32) {
        let (bw, bh) = blk(e, bs);
        let hbd = is_hbd(e);
        let bytes = (bw as usize)
            .checked_mul(bh as usize)
            .and_then(|n| n.checked_mul(if hbd { 2 } else { 1 }))
            .unwrap_or(usize::MAX);
        if bytes > 2048 || e.p.tmp_buf.is_null() || e.p.intrapred.is_null() {
            fail_comp("interintra dims/bufs invalid");
        }
        (bw, bh)
    }

    fn checked_ii_ref(e: &mut CompEnv<'_>) -> usize {
        if e.p.args.is_null() {
            fail_comp("null args");
        }
        let (_, _, _, mbmi, args) = e.state_mut();
        let r = usize::try_from(mbmi.ref_frame[0]).unwrap_or(usize::MAX);
        if args.inter_intra_mode.is_null() || r >= REF_FRAMES as usize {
            fail_comp("inter_intra_mode OOB");
        }
        r
    }

    fn eval_sse_rd(e: &mut CompEnv<'_>, bs: BLOCK_SIZE, raw: u64, bdr: i32) -> (u64, i32, i64) {
        let s = super::core::round_bd_sse(raw, bdr);
        let o = ct_ffi(e, F::Msse(bs, s as i64));
        (s, o.r, o.d)
    }

    fn dispatch_c(e: &mut CompEnv<'_>, op: super::core::CompOp<'_>) -> super::core::CompOut {
        use super::core::{CompOp as Op, CompOut as Out};
        match op {
            Op::WedgeTypesLookup(bs) => {
                let i = bs as usize;
                if i >= BLOCK_SIZES_ALL as usize {
                    fail_comp("WedgeTypesLookup: bsize OOB");
                }
                let BO::Int(wt) = ct_brw(e, B::WedgeTypes(i)) else {
                    unreachable!()
                };
                Out::Int(wt)
            }
            Op::RefFrameType => Out::Int(ct_ffi(e, F::Rft).v1 as i32),
            Op::CompContexts => {
                Out::Contexts(ct_ffi(e, F::Cgc).v1 as usize, ct_ffi(e, F::Cic).v1 as usize)
            }
            Op::BuildInterPredToTmpBuf(bs) => {
                let (bw, _) = ii_dims(e, bs);
                let tb = e.p.tmp_buf;
                let xd = &mut e.state_mut().2.e_mbd;
                xd.plane[0].dst.buf = tb;
                xd.plane[0].dst.stride = bw;
                ct_ffi(e, F::Ip(bs, false, AOM_PLANE_Y, AOM_PLANE_Y));
                Out::Unit
            }
            Op::BuildInterPredOrigDst(bs, p0, p1) => {
                ct_ffi(e, F::Ip(bs, true, p0, p1));
                Out::Unit
            }
            Op::RestoreDstOrig(np) => {
                ct_ffi(e, F::Rdst(false, np));
                Out::Unit
            }
            Op::RestoreDstTmp => {
                ct_ffi(e, F::Rdst(true, 1));
                Out::Unit
            }
            Op::ReadArgsInterIntraMode => {
                let r = checked_ii_ref(e);
                let BO::Ii(m) = ct_brw(e, B::ArgsIi(r)) else {
                    unreachable!()
                };
                Out::InterIntraMode(*m)
            }
            Op::WriteArgsInterIntraMode(val) => {
                let r = checked_ii_ref(e);
                let BO::Ii(m) = ct_brw(e, B::ArgsIi(r)) else {
                    unreachable!()
                };
                *m = val;
                Out::Unit
            }
            Op::BuildIntraForInterIntra(bs) => {
                ct_ffi(e, F::Ii(bs));
                Out::Unit
            }
            Op::CombineInterIntraFromTmp(bs) => {
                ct_ffi(e, F::Cii(bs, true));
                Out::Unit
            }
            Op::CombineInterIntraFromDst(bs) => {
                ct_ffi(e, F::Cii(bs, false));
                Out::Unit
            }
            Op::ModelRdSb(bs, ty) => {
                let o = ct_ffi(e, F::Mrd(bs, ty));
                Out::ModelRd(o.r, o.d)
            }
            Op::EstimateYrdForSb(bs, th, rds) => Out::I64(ct_ffi(e, F::Eyrd(bs, th, rds)).v1),
            Op::SkipTxfmCtx => Out::Int(ct_ffi(e, F::Sctx).v1 as i32),
            Op::SubInterIntraResiduals(bs, r1, d10) => {
                ct_ffi(e, F::SubIi(bs, r1, d10));
                Out::Unit
            }
            Op::WedgeSseModelRdBuf(bs, wi, r1, d10) => {
                let bdr = bd_round(e);
                let raw = ct_ffi(e, F::WsseBuf(bs, wi, r1, d10)).u1;
                let (sse, r, d) = eval_sse_rd(e, bs, raw, bdr);
                Out::WedgeEval(0, sse, r, d)
            }
            Op::CompoundSingleMotionSearch(bs, mv) => {
                let wi = e.state_mut().3.interintra_wedge_index;
                let BO::U32(old_mv0) = ct_brw(e, B::MbmiMv(0)) else {
                    unreachable!()
                };
                let mut mvo = mv;
                let rmv = ct_ffi(e, F::Sms(bs, &mut mvo, wi)).r;
                let new_int = {
                    let prev = e.state_mut().3.mv[0];
                    e.state_mut().3.mv[0] = mvo;
                    let BO::U32(m0) = ct_brw(e, B::MbmiMv(0)) else {
                        unreachable!()
                    };
                    e.state_mut().3.mv[0] = prev;
                    m0
                };
                Out::SingleMotion(mvo, rmv, old_mv0 != new_int)
            }
            Op::GetInterPredsMaskedCompound(bs) => {
                ct_ffi(e, F::SubComp(bs));
                Out::Unit
            }
            Op::WedgeQuadrantSse(bs) => {
                let (o0, o1) = (ct_ffi(e, F::VfQuad(bs, 0)), ct_ffi(e, F::VfQuad(bs, 1)));
                Out::Quadrants([[o0.s32, o0.s32b], [o1.s32, o1.s32b]])
            }
            Op::PrepareWedgeRes0(bs, res0) => {
                let o = ct_ffi(e, F::PrepRes0(bs, res0));
                Out::I64(super::core::wedge_sign_limit(o.u1, o.u2))
            }
            Op::WedgeSseModelRdSelf(bs, wi, ws) => {
                let bdr = bd_round(e);
                let raw = ct_ffi(e, F::WsseSelf(bs, wi, ws)).u1;
                let (sse, r, d) = eval_sse_rd(e, bs, raw, bdr);
                Out::WedgeEval(ws, sse, r, d)
            }
            Op::WedgeSignSseModelRdSelf(bs, wi, res0, lim) => {
                let ws = ct_ffi(e, F::Wsign(bs, wi, res0, lim)).i8o;
                let bdr = bd_round(e);
                let raw = ct_ffi(e, F::WsseSelf(bs, wi, ws)).u1;
                let (sse, r, d) = eval_sse_rd(e, bs, raw, bdr);
                Out::WedgeEval(ws, sse, r, d)
            }
            Op::DiffWtdMaskSse(bs, mt, sm) => {
                let bdr = bd_round(e);
                let raw = ct_ffi(e, F::Dw(bs, mt, sm)).u1;
                let (sse, r, d) = eval_sse_rd(e, bs, raw, bdr);
                Out::WedgeEval(0, sse, r, d)
            }
            Op::CopyScratchSegMask(bs, sm) => {
                ct_ffi(e, F::Cpm(bs, sm));
                Out::Unit
            }
            Op::TxfmRdGateLevel(bs) => {
                let en = i32::from(e.seq_and_sf().0.enable_masked_compound);
                Out::Int(ct_ffi(e, F::Glvl(bs, en)).v1 as i32)
            }
            Op::CheckTxfmEval(bs, r, s, l) => Out::Int(ct_ffi(e, F::Ctxf(bs, r, s, l)).v1 as i32),
            Op::ComputeSsePlaneY(bs) => {
                let (sx, sy) = {
                    let pd = &e.state_mut().2.e_mbd.plane[0];
                    (pd.subsampling_x, pd.subsampling_y)
                };
                let pbs = get_plane_block_size(bs, sx, sy);
                Out::I64(ct_ffi(e, F::PdvY(pbs)).v1)
            }
            Op::InterInterCompoundMotionSearch(bs, m) => {
                Out::Int(ct_ffi(e, F::Cms(bs, m)).v1 as i32)
            }
            Op::BuildWedgeInterPredFromBuf(bs) => {
                ct_ffi(e, F::Wp(bs));
                Out::Unit
            }
            Op::MbmiMatchesCurMv => {
                let BO::U32(mm0) = ct_brw(e, B::MbmiMv(0)) else {
                    unreachable!()
                };
                let BO::U32(mm1) = ct_brw(e, B::MbmiMv(1)) else {
                    unreachable!()
                };
                let BO::U32(cm0) = ct_brw(e, B::CurMv(0)) else {
                    unreachable!()
                };
                let BO::U32(cm1) = ct_brw(e, B::CurMv(1)) else {
                    unreachable!()
                };
                Out::Bool(mm0 == cm0 && mm1 == cm1)
            }
            Op::ReadMbmiUnions => {
                let BO::U32(f) = ct_brw(e, B::MbmiF) else {
                    unreachable!()
                };
                let BO::U32(m0) = ct_brw(e, B::MbmiMv(0)) else {
                    unreachable!()
                };
                let BO::U32(m1) = ct_brw(e, B::MbmiMv(1)) else {
                    unreachable!()
                };
                Out::Unions(f, [m0, m1])
            }
            Op::ReadCompStatUnions(j) => {
                let BO::U32(f) = ct_brw(e, B::StatF(j)) else {
                    unreachable!()
                };
                let BO::U32(m0) = ct_brw(e, B::StatMv(j, 0)) else {
                    unreachable!()
                };
                let BO::U32(m1) = ct_brw(e, B::StatMv(j, 1)) else {
                    unreachable!()
                };
                Out::Unions(f, [m0, m1])
            }
            Op::GlobalMvFlags => {
                let rf = e.state_mut().3.ref_frame;
                let (r0, r1) = (
                    usize::try_from(rf[0]).unwrap_or(usize::MAX),
                    usize::try_from(rf[1]).unwrap_or(usize::MAX),
                );
                let BO::Gm(t0) = ct_brw(e, B::GmType(r0)) else {
                    unreachable!()
                };
                let BO::Gm(t1) = ct_brw(e, B::GmType(r1)) else {
                    unreachable!()
                };
                Out::GlobalFlags([
                    ct_ffi(e, F::Gmv(t0)).v1 as i32,
                    ct_ffi(e, F::Gmv(t1)).v1 as i32,
                ])
            }
            Op::FillDistWtdSegMask => {
                if e.state_mut().2.e_mbd.seg_mask.is_null() {
                    fail_comp("FillDistWtdSegMask: null seg_mask");
                }
                let fwd = ct_ffi(e, F::Dwf).f;
                ct_ffi(e, F::SegFill((fwd * 4) as u8));
                Out::Unit
            }
            Op::FillConstSegMask(v) => {
                ct_ffi(e, F::SegFill(v));
                Out::Unit
            }
            Op::BuildSingleInterPreds(bs) => {
                ct_ffi(e, F::Sbuf(bs, 0));
                ct_ffi(e, F::Sbuf(bs, 1));
                Out::Unit
            }
            Op::ComputePredsMse(bs) => Out::U32(ct_ffi(e, F::VfPreds(bs)).s32),
        }
    }
}

// SAFETY: caller guarantees `cpi`, `x`, `mbmi`, `args`, `rate_mv`, `tmp_rate2`,
// and `orig_dst` point to valid encoder structures for inter-intra mode search.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_handle_inter_intra_mode(
    c: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bs: BLOCK_SIZE,
    m: *mut MB_MODE_INFO,
    a: *mut HandleInterModeArgs,
    r0: i64,
    rm: *mut i32,
    r2: *mut i32,
    od: *const BUFFER_SET,
) -> i32 {
    let (mut tb, mut ip) = (env::A16::uninit(), env::A16::uninit());
    let p = env::p_ii_bufs(c, x, m, a, od, &mut tb, &mut ip);
    env::CompEnv::new(p, ptr::null(), true).run_ii(bs, r0, &mut *rm, &mut *r2)
}

// SAFETY: caller guarantees all pointers are valid encoder structures for
// compound-type RD search on the calling worker thread.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_compound_type_rd(
    c: *const AV1_COMP,
    x: *mut MACROBLOCK,
    a: *mut HandleInterModeArgs,
    bs: BLOCK_SIZE,
    cm: *mut int_mv,
    mk: i32,
    md: i32,
    od: *const BUFFER_SET,
    td: *const BUFFER_SET,
    bf: *const CompoundTypeRdBuffers,
    rm: *mut i32,
    rd: *mut i64,
    rs: *mut RD_STATS,
    r0: i64,
    r1: i64,
    dn: *mut i32,
    rt: i64,
) -> i32 {
    let mut e = env::CompEnv::new(env::p_rd(c, x, a, bs, cm, od, td), bf, false);
    e.run_rd(
        (bs, mk, md, r0, r1, rt),
        &mut *rm,
        &mut *rd,
        &mut *rs,
        &mut *dn,
    )
}

#[cfg(test)]
mod tests {
    use super::core::*;
    use super::env::{p_ii, CompEnv, F};
    use super::{block_size_wide, MaskBuf, ResBuf};
    use crate::av1::encoder::types::*;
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

    #[test]
    #[should_panic(expected = "compound_type: inter_intra_mode OOB")]
    fn args_inter_intra_rejects_negative_ref_frame() {
        // SAFETY: Zeroed POD structs live for the duration of the test.
        unsafe {
            let cpi: Box<AV1_COMP> = {
                let l = std::alloc::Layout::new::<AV1_COMP>();
                Box::from_raw(std::alloc::alloc_zeroed(l).cast())
            };
            let mut x: Box<MACROBLOCK> = {
                let l = std::alloc::Layout::new::<MACROBLOCK>();
                Box::from_raw(std::alloc::alloc_zeroed(l).cast())
            };
            let mut cur_buf: YV12_BUFFER_CONFIG = ::core::mem::zeroed();
            x.e_mbd.cur_buf = &raw mut cur_buf;
            let mut mbmi: MB_MODE_INFO = ::core::mem::zeroed();
            mbmi.ref_frame[0] = -1;
            let mut modes = [0 as INTERINTRA_MODE; 8];
            let mut args: HandleInterModeArgs = ::core::mem::zeroed();
            args.inter_intra_mode = modes.as_mut_ptr();
            let mut tb = [0u8; 2048];
            let mut ip = [0u8; 2048];
            let mut env = super::env::CompEnv::new(
                super::env::p_ii(
                    &raw const *cpi,
                    &raw mut *x,
                    &raw mut mbmi,
                    &raw mut args,
                    ::core::ptr::null(),
                    tb.as_mut_ptr(),
                    ip.as_mut_ptr(),
                ),
                ::core::ptr::null(),
                true,
            );
            env.exec(CompOp::ReadArgsInterIntraMode);
        }
    }

    #[test]
    #[should_panic(expected = "compound_type: SegFill null")]
    fn fill_const_seg_mask_rejects_null_seg_mask() {
        // SAFETY: Zeroed POD structs live for the duration of the test.
        unsafe {
            let cpi: Box<AV1_COMP> = {
                let l = std::alloc::Layout::new::<AV1_COMP>();
                Box::from_raw(std::alloc::alloc_zeroed(l).cast())
            };
            let mut x: Box<MACROBLOCK> = {
                let l = std::alloc::Layout::new::<MACROBLOCK>();
                Box::from_raw(std::alloc::alloc_zeroed(l).cast())
            };
            let mut cur_buf: YV12_BUFFER_CONFIG = ::core::mem::zeroed();
            x.e_mbd.cur_buf = &raw mut cur_buf;
            let mut mbmi: MB_MODE_INFO = ::core::mem::zeroed();
            let mut args: HandleInterModeArgs = ::core::mem::zeroed();
            let mut tb = [0u8; 2048];
            let mut ip = [0u8; 2048];
            let mut env = super::env::CompEnv::new(
                super::env::p_ii(
                    &raw const *cpi,
                    &raw mut *x,
                    &raw mut mbmi,
                    &raw mut args,
                    ::core::ptr::null(),
                    tb.as_mut_ptr(),
                    ip.as_mut_ptr(),
                ),
                ::core::ptr::null(),
                true,
            );
            env.exec(CompOp::FillConstSegMask(32));
        }
    }

    #[test]
    #[should_panic(expected = "compound_type: GmType OOB")]
    fn global_mv_flags_rejects_oob_ref_frame() {
        // SAFETY: Zeroed POD structs live for the duration of the test.
        unsafe {
            let cpi: Box<AV1_COMP> = {
                let l = std::alloc::Layout::new::<AV1_COMP>();
                Box::from_raw(std::alloc::alloc_zeroed(l).cast())
            };
            let mut x: Box<MACROBLOCK> = {
                let l = std::alloc::Layout::new::<MACROBLOCK>();
                Box::from_raw(std::alloc::alloc_zeroed(l).cast())
            };
            let mut cur_buf: YV12_BUFFER_CONFIG = ::core::mem::zeroed();
            x.e_mbd.cur_buf = &raw mut cur_buf;
            let mut gm = [::core::mem::zeroed::<WarpedMotionParams>(); 8];
            x.e_mbd.global_motion = gm.as_mut_ptr();
            let mut mbmi: MB_MODE_INFO = ::core::mem::zeroed();
            mbmi.ref_frame = [0, 8];
            let mut args: HandleInterModeArgs = ::core::mem::zeroed();
            let mut tb = [0u8; 2048];
            let mut ip = [0u8; 2048];
            let mut env = super::env::CompEnv::new(
                super::env::p_ii(
                    &raw const *cpi,
                    &raw mut *x,
                    &raw mut mbmi,
                    &raw mut args,
                    ::core::ptr::null(),
                    tb.as_mut_ptr(),
                    ip.as_mut_ptr(),
                ),
                ::core::ptr::null(),
                true,
            );
            env.exec(CompOp::GlobalMvFlags);
        }
    }

    struct Fixture {
        cpi: Box<AV1_COMP>,
        x: Box<MACROBLOCK>,
        mbmi: MB_MODE_INFO,
        args: HandleInterModeArgs,
        cur_buf: YV12_BUFFER_CONFIG,
        seq: SequenceHeader,
        mv: Option<[int_mv; 2]>,
        bytes: Vec<u8>,
        res: Vec<i16>,
    }

    impl Fixture {
        fn new(bs: BLOCK_SIZE) -> Self {
            // SAFETY: the C structs are plain data that is valid when zeroed.
            unsafe {
                let l = std::alloc::Layout::new::<AV1_COMP>();
                let cpi = Box::from_raw(std::alloc::alloc_zeroed(l).cast());
                let l = std::alloc::Layout::new::<MACROBLOCK>();
                let x = Box::from_raw(std::alloc::alloc_zeroed(l).cast());
                let mut mbmi: MB_MODE_INFO = ::core::mem::zeroed();
                mbmi.bsize = bs;
                Self {
                    cpi,
                    x,
                    mbmi,
                    args: ::core::mem::zeroed(),
                    cur_buf: ::core::mem::zeroed(),
                    seq: ::core::mem::zeroed(),
                    mv: None,
                    bytes: vec![0; 4 * 2048],
                    res: vec![0; 2 * 1024],
                }
            }
        }

        /// Runs one request on an environment for an inter-intra block that also
        /// has compound buffers for blocks up to 1024 pixels.
        fn call(&mut self, f: F<'_>) {
            self.call_with(false, f);
        }

        /// Blends two finished predictions with the mask of compound type `t`.
        fn wedge_pred(&mut self, t: COMPOUND_TYPE) {
            self.mbmi.interinter_comp.type_0 = t;
            self.mv = Some([int_mv { as_int: 0 }; 2]);
            self.call_with(true, F::Wp(B8));
        }

        fn call_with(&mut self, predicted: bool, f: F<'_>) {
            self.x.e_mbd.cur_buf = &raw const self.cur_buf;
            self.cpi.common.seq_params = &raw mut self.seq;
            let (b, r) = (self.bytes.as_mut_ptr(), self.res.as_mut_ptr());
            // SAFETY: all pointers refer to live, disjoint storage of this fixture.
            unsafe {
                let mut p = p_ii(
                    &raw const *self.cpi,
                    &raw mut *self.x,
                    &raw mut self.mbmi,
                    &raw mut self.args,
                    ::core::ptr::null(),
                    b,
                    b.add(2048),
                );
                let mv = self.mv.as_ref().map_or(::core::ptr::null(), |m| m.as_ptr());
                p.set_compound([b.add(4096), b.add(6144)], [r, r.add(1024)], mv);
                p.set_stride(i32::from(block_size_wide[self.mbmi.bsize as usize]));
                let mut e = CompEnv::new(p, ::core::ptr::null(), true);
                if predicted {
                    e.mark_predicted();
                }
                super::env::ct_ffi(&mut e, f);
            }
        }
    }

    macro_rules! rejects {
        ($($name:ident, $msg:literal, |$fx:ident| $body:block)*) => {$(
            #[test]
            #[should_panic(expected = $msg)]
            fn $name() {
                let mut $fx = Fixture::new(BLOCK_8X8 as BLOCK_SIZE);
                $body
            }
        )*};
    }

    const B8: BLOCK_SIZE = BLOCK_8X8 as BLOCK_SIZE;

    rejects! {
        ct_wsse_buf_rejects_unfilled_buffers, "scratch buffer not filled", |fx| {
            fx.call(F::WsseBuf(B8, 0, &ResBuf::new(), &ResBuf::new()));
        }
        ct_wsign_rejects_unfilled_buffer, "scratch buffer not filled", |fx| {
            fx.call(F::Wsign(B8, 0, &ResBuf::new(), 0));
        }
        ct_cpm_rejects_unfilled_buffer, "scratch buffer not filled", |fx| {
            let mut mask = vec![0u8; 2 * MAX_SB_SQUARE as usize];
            fx.x.e_mbd.seg_mask = mask.as_mut_ptr();
            fx.call(F::Cpm(B8, &MaskBuf::new()));
        }
        ct_seg_fill_rejects_null_mask, "SegFill null", |fx| {
            fx.call(F::SegFill(32));
        }
        ct_rejects_foreign_block_size, "bsize mismatch", |fx| {
            fx.call(F::WsseBuf(BLOCK_16X16 as BLOCK_SIZE, 0, &ResBuf::new(), &ResBuf::new()));
        }
        ct_rejects_invalid_block_size, "bsize OOB", |fx| {
            fx.call(F::Ip(BLOCK_SIZES_ALL as BLOCK_SIZE, false, 0, 0));
        }
        ct_rejects_wedge_index_oob, "wedge index/sign OOB", |fx| {
            fx.call(F::WsseBuf(B8, 16, &ResBuf::new(), &ResBuf::new()));
        }
        ct_rejects_stale_wedge_index_in_mode_info, "wedge index/sign OOB", |fx| {
            fx.mbmi.ref_frame = [1, 2];
            fx.mbmi.interinter_comp.type_0 = COMPOUND_WEDGE as COMPOUND_TYPE;
            fx.mbmi.interinter_comp.wedge_index = 100;
            fx.mv = Some([int_mv { as_int: 0 }; 2]);
            fx.call(F::Ip(B8, false, 0, 0));
        }
        ct_rejects_plane_range_oob, "Ip invalid", |fx| {
            fx.call(F::Ip(B8, false, 0, 3));
        }
        ct_rejects_chroma_of_monochrome, "Ip invalid", |fx| {
            fx.seq.monochrome = 1;
            fx.call(F::Ip(B8, false, 0, 1));
        }
        ct_rejects_second_reference_outside_compound, "Ip second reference", |fx| {
            fx.mbmi.ref_frame = [1, 2];
            fx.call(F::Ip(B8, false, 0, 0));
        }
        ct_compound_search_needs_second_reference, "Cms second reference", |fx| {
            fx.mv = Some([int_mv { as_int: 0 }; 2]);
            fx.call(F::Cms(B8, NEW_NEWMV as PREDICTION_MODE));
        }
        ct_restore_dst_rejects_null_dst, "Rdst invalid", |fx| {
            fx.call(F::Rdst(false, 1));
        }
        ct_combine_interintra_rejects_unfilled_buffers, "interintra buffer not filled", |fx| {
            fx.call(F::Cii(B8, true));
        }
        ct_sub_interintra_rejects_unfilled_buffers, "interintra buffer not filled", |fx| {
            fx.call(F::SubIi(B8, &mut ResBuf::new(), &mut ResBuf::new()));
        }
        ct_vf_preds_rejects_unfilled_predictions, "prediction not filled", |fx| {
            fx.call(F::VfPreds(B8));
        }
        ct_wedge_pred_from_buf_rejects_unfilled_predictions, "prediction not filled", |fx| {
            fx.call(F::Wp(B8));
        }
        ct_wedge_pred_from_buf_rejects_block_without_mask, "no compound mask", |fx| {
            fx.mbmi.ref_frame = [1, 2];
            fx.wedge_pred(0);
        }
        ct_wedge_pred_from_buf_rejects_single_reference, "no compound mask", |fx| {
            fx.mbmi.ref_frame = [1, 0];
            fx.wedge_pred(COMPOUND_WEDGE as COMPOUND_TYPE);
        }
        ct_wsse_self_rejects_unfilled_residuals, "residual not filled", |fx| {
            fx.call(F::WsseSelf(B8, 0, 0));
        }
        ct_model_rd_rejects_type_oob, "Mrd OOB", |fx| {
            fx.call(F::Mrd(B8, 1000));
        }
        ct_motion_search_rejects_null_mv, "Cms null cur_mv", |fx| {
            fx.call(F::Cms(B8, NEW_NEWMV as PREDICTION_MODE));
        }
    }
}
