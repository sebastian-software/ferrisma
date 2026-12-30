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

use ::core::mem::MaybeUninit;

use crate::aom_dsp::aom_dsp_rtcd::{
    aom_highbd_subtract_block, aom_subtract_block, aom_sum_squares_i16,
};
use crate::av1::common::av1_common_int::av1_num_planes;
use crate::av1::common::blockd::{
    get_buf_by_bd, get_plane_block_size, have_newmv_in_inter_mode, is_cur_buf_hbd,
    is_global_mv_block,
};
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, max_txsize_rect_lookup, num_pels_log2_lookup,
    size_group_lookup,
};
use crate::av1::common::mvref_common::av1_ref_frame_type;
use crate::av1::common::pred_common::{
    av1_get_skip_txfm_context, get_comp_group_idx_context, get_comp_index_context,
};
use crate::av1::common::reconinter::{
    av1_build_compound_diffwtd_mask_c, av1_build_compound_diffwtd_mask_highbd_c,
    av1_build_intra_predictors_for_interintra, av1_combine_interintra,
    av1_dist_wtd_comp_weight_assign, av1_get_contiguous_soft_mask, av1_is_wedge_used,
    av1_wedge_params_lookup, is_interinter_compound_used,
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
use crate::platform::c_assert;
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
    use crate::av1::common::blockd::have_newmv_in_inter_mode;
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
}

#[inline]
fn convert_to_byteptr(p: *const u8) -> *const u8 {
    ((p as usize) >> 1) as *const u8
}

// SAFETY: `av1_wedge_params_lookup` is a read-only static table indexed by valid `BLOCK_SIZE`.
#[inline]
unsafe fn get_wedge_types_lookup(sb_type: BLOCK_SIZE) -> i32 {
    *(&raw const av1_wedge_params_lookup[sb_type as usize].wedge_types)
}

// SAFETY: caller guarantees `cpi`, `x`, and `xd` are valid for computing SSE on `plane`.
unsafe fn compute_sse_plane(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    plane: i32,
    bsize: BLOCK_SIZE,
) -> i64 {
    let pd = &raw const (*xd).plane[plane as usize];
    let plane_bsize = get_plane_block_size(
        bsize,
        *(&raw const (*pd).subsampling_x),
        *(&raw const (*pd).subsampling_y),
    );
    let mut bw = 0;
    let mut bh = 0;
    let p = &raw const (*x).plane[plane as usize];
    let block_width = i32::from(block_size_wide[plane_bsize as usize]);
    let block_height = i32::from(block_size_high[plane_bsize as usize]);
    get_visible_dimensions(
        x,
        plane,
        plane_bsize,
        0,
        0,
        block_width,
        block_height,
        true,
        &raw mut bw,
        &raw mut bh,
    );
    pixel_dist_visible_only(
        cpi,
        x,
        *(&raw const (*p).src.buf),
        *(&raw const (*p).src.stride),
        *(&raw const (*pd).dst.buf),
        *(&raw const (*pd).dst.stride),
        plane_bsize,
        block_height,
        block_width,
        bh,
        bw,
    ) as i64
}

// SAFETY: caller guarantees `cpi`, `x`, and `mbmi` are valid initialized structures.
unsafe fn find_comp_rd_in_stats(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    mbmi: *const MB_MODE_INFO,
    bufs: &mut core::CompCacheBuffers,
) -> Option<i32> {
    let xd = &raw const (*x).e_mbd;
    let global_motion = *(&raw const (*xd).global_motion);
    let ref_frames = *(&raw const (*mbmi).ref_frame);
    let mut is_global = [0_i32; 2];
    for i in 0..2 {
        let wm = global_motion.offset(ref_frames[i] as isize);
        is_global[i] = is_global_mv_block(mbmi, *(&raw const (*wm).wmtype));
    }
    let query = core::CompQuery {
        filter_int: (*(&raw const (*mbmi).interp_filters)).as_int,
        ref_frames,
        mv_int: [
            (*(&raw const (*mbmi).mv[0])).as_int,
            (*(&raw const (*mbmi).mv[1])).as_int,
        ],
        is_global,
        mode: *(&raw const (*mbmi).mode),
        disable_interinter_wedge_newmv_search: *(&raw const (*cpi)
            .sf
            .inter_sf
            .disable_interinter_wedge_newmv_search)
            != 0,
        enable_fast_compound_mode_search: *(&raw const (*cpi)
            .sf
            .inter_sf
            .enable_fast_compound_mode_search)
            != 0,
    };
    let count = *(&raw const (*x).comp_rd_stats_idx);
    for j in 0..count {
        let st = &raw const (*x).comp_rd_stats[j as usize];
        let snap = core::CompStatSnap {
            filter_int: (*(&raw const (*st).filter)).as_int,
            ref_frames: *(&raw const (*st).ref_frames),
            mv_int: [
                (*(&raw const (*st).mv[0])).as_int,
                (*(&raw const (*st).mv[1])).as_int,
            ],
            is_global: *(&raw const (*st).is_global),
            mode: *(&raw const (*st).mode),
            rate: *(&raw const (*st).rate),
            dist: *(&raw const (*st).dist),
            model_rate: *(&raw const (*st).model_rate),
            model_dist: *(&raw const (*st).model_dist),
            comp_rs2: *(&raw const (*st).comp_rs2),
        };
        if core::match_comp_rd_stat(&snap, &query, bufs) {
            return Some(j);
        }
    }
    None
}

// SAFETY: caller guarantees `cpi`, `x`, `pred0`, and `pred1` cover `bsize` at
// `stride0` and `stride1` (in the HBD/LBD convention of `compound_type`).
unsafe fn estimate_wedge_sign(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    mut pred0: *const u8,
    stride0: i32,
    mut pred1: *const u8,
    stride1: i32,
) -> i8 {
    let p = &raw const (*x).plane[0];
    let src = *(&raw const (*p).src.buf);
    let src_stride = *(&raw const (*p).src.stride);
    let bw_by2 = i32::from(block_size_wide[bsize as usize]) >> 1;
    let bh_by2 = i32::from(block_size_high[bsize as usize]) >> 1;
    let f_index = core::split_qtr_bsize(bsize);
    if is_cur_buf_hbd(&raw const (*x).e_mbd) != 0 {
        pred0 = convert_to_byteptr(pred0);
        pred1 = convert_to_byteptr(pred1);
    }
    let ppi = *(&raw const (*cpi).ppi);
    let vf = (*(&raw const (*ppi).fn_ptr[f_index as usize].vf)).expect("non-null function pointer");
    let mut esq = [[0u32; 2]; 2];
    vf(src, src_stride, pred0, stride0, &raw mut esq[0][0]);
    vf(
        src.offset((bh_by2 * src_stride + bw_by2) as isize),
        src_stride,
        pred0.offset((bh_by2 * stride0 + bw_by2) as isize),
        stride0,
        &raw mut esq[0][1],
    );
    vf(src, src_stride, pred1, stride1, &raw mut esq[1][0]);
    vf(
        src.offset((bh_by2 * src_stride + bw_by2) as isize),
        src_stride,
        pred1.offset((bh_by2 * stride1 + bw_by2) as isize),
        stride0,
        &raw mut esq[1][1],
    );
    core::wedge_sign_from_quadrant_sse(esq)
}

// SAFETY: caller guarantees `cpi`, `x`, `p0`, `residual1`, `diff10` cover `N`
// samples for `bsize` (with `N >= 64`), and output pointers are valid for writes.
#[allow(clippy::too_many_arguments)]
unsafe fn pick_wedge(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    p0: *const u8,
    residual1: *const i16,
    diff10: *const i16,
    best_wedge_sign: *mut i8,
    best_wedge_index: *mut i8,
    best_sse: *mut u64,
) -> i64 {
    let xd = &raw const (*x).e_mbd;
    let src_buf = *(&raw const (*x).plane[0].src.buf);
    let src_stride = *(&raw const (*x).plane[0].src.stride);
    let bw = i32::from(block_size_wide[bsize as usize]);
    let bh = i32::from(block_size_high[bsize as usize]);
    let n = bw * bh;
    c_assert!(
        n >= 64,
        c"N >= 64",
        c"upstream/aom/av1/encoder/compound_type.c",
        200,
        c"pick_wedge"
    );
    let wedge_types = get_wedge_types_lookup(bsize) as i8;
    let hbd = is_cur_buf_hbd(xd) != 0;
    let bd_round = if hbd {
        (*(&raw const (*xd).bd) - 8) * 2
    } else {
        0
    };
    let mut residual0 = MaybeUninit::<crate::platform::Aligned32<[i16; 16384]>>::uninit();
    let res0_ptr = residual0.as_mut_ptr().cast::<i16>();
    if hbd {
        aom_highbd_subtract_block.expect("non-null function pointer")(
            bh,
            bw,
            res0_ptr,
            bw as isize,
            src_buf,
            src_stride as isize,
            convert_to_byteptr(p0),
            bw as isize,
        );
    } else {
        aom_subtract_block.expect("non-null function pointer")(
            bh,
            bw,
            res0_ptr,
            bw as isize,
            src_buf,
            src_stride as isize,
            p0,
            bw as isize,
        );
    }
    let sum_sq = aom_sum_squares_i16.expect("non-null function pointer");
    let sign_limit =
        core::wedge_sign_limit(sum_sq(res0_ptr, n as u32), sum_sq(residual1, n as u32));
    av1_wedge_compute_delta_squares_c(res0_ptr, res0_ptr, residual1, n);

    let model_fn =
        model_rd_sse_fn[MODELRD_TYPE_MASKED_COMPOUND as usize].expect("non-null function pointer");
    let rdmult = *(&raw const (*x).rdmult);
    let wedge_idx_costs = &*(&raw const (*x).mode_costs.wedge_idx_cost[bsize as usize]);
    let (rd, sign, idx, sse) =
        core::pick_wedge_search(wedge_types, rdmult, wedge_idx_costs, |wi| {
            let mask0 = av1_get_contiguous_soft_mask(wi, 0, bsize);
            let ws = av1_wedge_sign_from_residuals_c(res0_ptr, mask0, n, sign_limit);
            let mask = av1_get_contiguous_soft_mask(wi, ws, bsize);
            let raw_sse = av1_wedge_sse_from_residuals_c(residual1, diff10, mask, n);
            let sse = core::round_bd_sse(raw_sse, bd_round);
            let mut rate = 0;
            let mut dist = 0i64;
            model_fn(
                cpi,
                x,
                bsize,
                0,
                sse as i64,
                n,
                &raw mut rate,
                &raw mut dist,
            );
            (ws, sse, rate, dist)
        });
    *best_wedge_sign = sign;
    *best_wedge_index = idx;
    *best_sse = sse;
    rd
}

// SAFETY: caller guarantees `cpi`, `x`, `residual1`, `diff10` cover `N` samples
// for `bsize` (with `N >= 64`), and output pointers are valid for writes.
#[allow(clippy::too_many_arguments)]
unsafe fn pick_wedge_fixed_sign(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    residual1: *const i16,
    diff10: *const i16,
    wedge_sign: i8,
    best_wedge_index: *mut i8,
    best_sse: *mut u64,
) -> i64 {
    let xd = &raw const (*x).e_mbd;
    let bw = i32::from(block_size_wide[bsize as usize]);
    let bh = i32::from(block_size_high[bsize as usize]);
    let n = bw * bh;
    c_assert!(
        n >= 64,
        c"N >= 64",
        c"upstream/aom/av1/encoder/compound_type.c",
        271,
        c"pick_wedge_fixed_sign"
    );
    let wedge_types = get_wedge_types_lookup(bsize) as i8;
    let hbd = is_cur_buf_hbd(xd) != 0;
    let bd_round = if hbd {
        (*(&raw const (*xd).bd) - 8) * 2
    } else {
        0
    };
    let model_fn =
        model_rd_sse_fn[MODELRD_TYPE_MASKED_COMPOUND as usize].expect("non-null function pointer");
    let rdmult = *(&raw const (*x).rdmult);
    let wedge_idx_costs = &*(&raw const (*x).mode_costs.wedge_idx_cost[bsize as usize]);
    let (rd, _, idx, sse) = core::pick_wedge_search(wedge_types, rdmult, wedge_idx_costs, |wi| {
        let mask = av1_get_contiguous_soft_mask(wi, wedge_sign, bsize);
        let raw_sse = av1_wedge_sse_from_residuals_c(residual1, diff10, mask, n);
        let sse = core::round_bd_sse(raw_sse, bd_round);
        let mut rate = 0;
        let mut dist = 0i64;
        model_fn(
            cpi,
            x,
            bsize,
            0,
            sse as i64,
            n,
            &raw mut rate,
            &raw mut dist,
        );
        (wedge_sign, sse, rate, dist)
    });
    *best_wedge_index = idx;
    *best_sse = sse;
    rd
}

// SAFETY: caller guarantees `cpi`, `x`, `p0`, `p1`, `residual1`, `diff10`, and
// `best_sse` are valid for inter-inter wedge mask selection on `bsize`.
unsafe extern "C-unwind" fn pick_interinter_wedge(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    p0: *const u8,
    p1: *const u8,
    residual1: *const i16,
    diff10: *const i16,
    best_sse: *mut u64,
) -> i64 {
    let mbmi = *(*(&raw const (*x).e_mbd.mi));
    let bw = i32::from(block_size_wide[bsize as usize]);
    let mut wedge_index: i8 = -1;
    let mut wedge_sign: i8 = 0;
    c_assert!(
        is_interinter_compound_used(COMPOUND_WEDGE as COMPOUND_TYPE, bsize) != 0,
        c"is_interinter_compound_used(COMPOUND_WEDGE, bsize)",
        c"upstream/aom/av1/encoder/compound_type.c",
        315,
        c"pick_interinter_wedge"
    );
    let seq_params = *(&raw const (*cpi).common.seq_params);
    c_assert!(
        *(&raw const (*seq_params).enable_masked_compound) != 0,
        c"cpi->common.seq_params->enable_masked_compound",
        c"upstream/aom/av1/encoder/compound_type.c",
        316,
        c"pick_interinter_wedge"
    );
    let rd = if *(&raw const (*cpi).sf.inter_sf.fast_wedge_sign_estimate) != 0 {
        wedge_sign = estimate_wedge_sign(cpi, x, bsize, p0, bw, p1, bw);
        pick_wedge_fixed_sign(
            cpi,
            x,
            bsize,
            residual1,
            diff10,
            wedge_sign,
            &raw mut wedge_index,
            best_sse,
        )
    } else {
        pick_wedge(
            cpi,
            x,
            bsize,
            p0,
            residual1,
            diff10,
            &raw mut wedge_sign,
            &raw mut wedge_index,
            best_sse,
        )
    };
    *(&raw mut (*mbmi).interinter_comp.wedge_sign) = wedge_sign;
    *(&raw mut (*mbmi).interinter_comp.wedge_index) = wedge_index;
    rd
}

// SAFETY: caller guarantees `cpi`, `x`, `p0`, `p1`, `residual1`, `diff10`, and
// `best_sse` are valid for diff-weighted mask selection on `bsize`, and
// `x->e_mbd.seg_mask` has capacity `2 * MAX_SB_SQUARE`.
unsafe extern "C-unwind" fn pick_interinter_seg(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    p0: *const u8,
    p1: *const u8,
    residual1: *const i16,
    diff10: *const i16,
    best_sse: *mut u64,
) -> i64 {
    let xd = &raw mut (*x).e_mbd;
    let mbmi = *(*(&raw const (*xd).mi));
    let bw = i32::from(block_size_wide[bsize as usize]);
    let bh = i32::from(block_size_high[bsize as usize]);
    let n = 1 << i32::from(num_pels_log2_lookup[bsize as usize]);
    let hbd = is_cur_buf_hbd(xd) != 0;
    let bd = *(&raw const (*xd).bd);
    let bd_round = if hbd { (bd - 8) * 2 } else { 0 };
    let mut seg_mask = MaybeUninit::<crate::platform::Aligned16<[u8; 32768]>>::uninit();
    let xd_seg_mask = *(&raw const (*xd).seg_mask);
    let tmp_mask = [xd_seg_mask, seg_mask.as_mut_ptr().cast::<u8>()];
    let model_fn =
        model_rd_sse_fn[MODELRD_TYPE_MASKED_COMPOUND as usize].expect("non-null function pointer");
    let rdmult = *(&raw const (*x).rdmult);

    let mut best_rd = i64::MAX;
    let mut best_mask_type: DIFFWTD_MASK_TYPE = 0;
    for cur_mask_type in 0..DIFFWTD_MASK_TYPES as u8 {
        let mask_ptr = tmp_mask[cur_mask_type as usize];
        if hbd {
            av1_build_compound_diffwtd_mask_highbd_c(
                mask_ptr,
                cur_mask_type,
                convert_to_byteptr(p0),
                bw,
                convert_to_byteptr(p1),
                bw,
                bh,
                bw,
                bd,
            );
        } else {
            av1_build_compound_diffwtd_mask_c(mask_ptr, cur_mask_type, p0, bw, p1, bw, bh, bw);
        }
        let raw_sse = av1_wedge_sse_from_residuals_c(residual1, diff10, mask_ptr, n);
        let sse = core::round_bd_sse(raw_sse, bd_round);
        let mut rate = 0;
        let mut dist = 0i64;
        model_fn(
            cpi,
            x,
            bsize,
            0,
            sse as i64,
            n,
            &raw mut rate,
            &raw mut dist,
        );
        let rd0 = core::rd_cost(rdmult, rate, dist);
        if rd0 < best_rd {
            best_mask_type = cur_mask_type;
            best_rd = rd0;
            *best_sse = sse;
        }
    }
    *(&raw mut (*mbmi).interinter_comp.mask_type) = best_mask_type;
    if u32::from(best_mask_type) == DIFFWTD_38_INV {
        ::core::ptr::copy_nonoverlapping(
            seg_mask.as_ptr().cast::<MaybeUninit<u8>>(),
            xd_seg_mask.cast::<MaybeUninit<u8>>(),
            (n * 2) as usize,
        );
    }
    best_rd
}

// SAFETY: caller guarantees `cpi`, `x`, `p0`, and `p1` cover `bsize` for
// inter-intra wedge selection.
unsafe fn pick_interintra_wedge(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    p0: *const u8,
    p1: *const u8,
) -> i64 {
    let xd = &raw const (*x).e_mbd;
    let mbmi = *(*(&raw const (*xd).mi));
    c_assert!(
        av1_is_wedge_used(bsize) != 0,
        c"av1_is_wedge_used(bsize)",
        c"upstream/aom/av1/encoder/compound_type.c",
        399,
        c"pick_interintra_wedge"
    );
    let seq_params = *(&raw const (*cpi).common.seq_params);
    c_assert!(
        *(&raw const (*seq_params).enable_interintra_compound) != 0,
        c"cpi->common.seq_params->enable_interintra_compound",
        c"upstream/aom/av1/encoder/compound_type.c",
        400,
        c"pick_interintra_wedge"
    );
    let src_buf = *(&raw const (*x).plane[0].src.buf);
    let src_stride = *(&raw const (*x).plane[0].src.stride);
    let bw = i32::from(block_size_wide[bsize as usize]);
    let bh = i32::from(block_size_high[bsize as usize]);
    let mut residual1 = MaybeUninit::<crate::platform::Aligned32<[i16; 16384]>>::uninit();
    let mut diff10 = MaybeUninit::<crate::platform::Aligned32<[i16; 16384]>>::uninit();
    let res1_ptr = residual1.as_mut_ptr().cast::<i16>();
    let diff10_ptr = diff10.as_mut_ptr().cast::<i16>();
    if is_cur_buf_hbd(xd) != 0 {
        let sub = aom_highbd_subtract_block.expect("non-null function pointer");
        sub(
            bh,
            bw,
            res1_ptr,
            bw as isize,
            src_buf,
            src_stride as isize,
            convert_to_byteptr(p1),
            bw as isize,
        );
        sub(
            bh,
            bw,
            diff10_ptr,
            bw as isize,
            convert_to_byteptr(p1),
            bw as isize,
            convert_to_byteptr(p0),
            bw as isize,
        );
    } else {
        let sub = aom_subtract_block.expect("non-null function pointer");
        sub(
            bh,
            bw,
            res1_ptr,
            bw as isize,
            src_buf,
            src_stride as isize,
            p1,
            bw as isize,
        );
        sub(
            bh,
            bw,
            diff10_ptr,
            bw as isize,
            p1,
            bw as isize,
            p0,
            bw as isize,
        );
    }
    let mut wedge_index: i8 = -1;
    let mut sse = 0u64;
    let rd = pick_wedge_fixed_sign(
        cpi,
        x,
        bsize,
        res1_ptr,
        diff10_ptr,
        0,
        &raw mut wedge_index,
        &raw mut sse,
    );
    *(&raw mut (*mbmi).interintra_wedge_index) = wedge_index;
    rd
}

// SAFETY: caller guarantees `x`, `preds0`, `preds1`, `residual1`, `diff10`, and
// `strides` point to valid buffers covering `bsize`.
unsafe fn get_inter_predictors_masked_compound(
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    preds0: *mut *mut u8,
    preds1: *mut *mut u8,
    residual1: *mut i16,
    diff10: *mut i16,
    strides: *mut i32,
) {
    let xd = &raw mut (*x).e_mbd;
    let bw = i32::from(block_size_wide[bsize as usize]);
    let bh = i32::from(block_size_high[bsize as usize]);
    av1_build_inter_predictors_for_planes_single_buf(xd, bsize, 0, 0, 0, preds0, strides);
    av1_build_inter_predictors_for_planes_single_buf(xd, bsize, 0, 0, 1, preds1, strides);
    let src_buf = *(&raw const (*x).plane[0].src.buf);
    let src_stride = *(&raw const (*x).plane[0].src.stride);
    let p0 = *preds0;
    let p1 = *preds1;
    if is_cur_buf_hbd(xd) != 0 {
        let sub = aom_highbd_subtract_block.expect("non-null function pointer");
        sub(
            bh,
            bw,
            residual1,
            bw as isize,
            src_buf,
            src_stride as isize,
            convert_to_byteptr(p1),
            bw as isize,
        );
        sub(
            bh,
            bw,
            diff10,
            bw as isize,
            convert_to_byteptr(p1),
            bw as isize,
            convert_to_byteptr(p0),
            bw as isize,
        );
    } else {
        let sub = aom_subtract_block.expect("non-null function pointer");
        sub(
            bh,
            bw,
            residual1,
            bw as isize,
            src_buf,
            src_stride as isize,
            p1,
            bw as isize,
        );
        sub(
            bh,
            bw,
            diff10,
            bw as isize,
            p1,
            bw as isize,
            p0,
            bw as isize,
        );
    }
}

// SAFETY: caller guarantees `cpi`, `mbmi`, `xd`, `x`, `interintra_mode_cost`,
// `orig_dst`, `intrapred`, and `tmp_buf` are valid for inter-intra mode evaluation.
#[allow(clippy::too_many_arguments)]
unsafe fn compute_best_interintra_mode(
    cpi: *const AV1_COMP,
    mbmi: *mut MB_MODE_INFO,
    xd: *mut MACROBLOCKD,
    x: *mut MACROBLOCK,
    interintra_mode_cost: *const i32,
    orig_dst: *const BUFFER_SET,
    intrapred: *mut u8,
    tmp_buf: *const u8,
    best_interintra_mode: &mut INTERINTRA_MODE,
    best_interintra_rd: &mut i64,
    interintra_mode: INTERINTRA_MODE,
    bsize: BLOCK_SIZE,
) {
    let cm = &raw const (*cpi).common;
    let bw = i32::from(block_size_wide[bsize as usize]);
    *(&raw mut (*mbmi).interintra_mode) = interintra_mode;
    let rmode = *interintra_mode_cost.add(interintra_mode as usize);
    av1_build_intra_predictors_for_interintra(cm, xd, bsize, 0, orig_dst, intrapred, bw);
    av1_combine_interintra(xd, bsize, 0, tmp_buf, bw, intrapred, bw);
    let mut rate = 0;
    let mut skip_txfm_sb = 0u8;
    let mut dist = 0i64;
    let mut skip_sse_sb = 0i64;
    model_rd_sb_fn[MODELRD_TYPE_INTERINTRA as usize].expect("non-null function pointer")(
        cpi,
        bsize,
        x,
        xd,
        0,
        0,
        &raw mut rate,
        &raw mut dist,
        &raw mut skip_txfm_sb,
        &raw mut skip_sse_sb,
        ::core::ptr::null_mut(),
        ::core::ptr::null_mut(),
        ::core::ptr::null_mut(),
    );
    let rd = core::rd_cost(*(&raw const (*x).rdmult), rate + rmode, dist);
    if rd < *best_interintra_rd {
        *best_interintra_rd = rd;
        *best_interintra_mode = interintra_mode;
    }
}

// SAFETY: caller guarantees `cpi`, `x`, and `rd_stats` are valid for luma transform RD estimation.
unsafe fn estimate_yrd_for_sb(
    cpi: *const AV1_COMP,
    bs: BLOCK_SIZE,
    x: *mut MACROBLOCK,
    ref_best_rd: i64,
    rd_stats: &mut RD_STATS,
) -> i64 {
    if ref_best_rd < 0 {
        return i64::MAX;
    }
    let rd = av1_estimate_txfm_yrd(
        cpi,
        x,
        rd_stats,
        ref_best_rd,
        bs,
        max_txsize_rect_lookup[bs as usize],
    );
    if rd != i64::MAX {
        let skip_ctx = av1_get_skip_txfm_context(&raw const (*x).e_mbd) as usize;
        if rd_stats.skip_txfm != 0 {
            rd_stats.rate = *(&raw const (*x).mode_costs.skip_txfm_cost[skip_ctx][1]);
        } else {
            rd_stats.rate += *(&raw const (*x).mode_costs.skip_txfm_cost[skip_ctx][0]);
        }
    }
    rd
}

// SAFETY: caller guarantees `cpi`, `x`, and `xd` are valid for skip-RD transform gating.
unsafe fn prune_mode_by_skip_rd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    bsize: BLOCK_SIZE,
    ref_skip_rd: i64,
    mode_rate: i32,
) -> i32 {
    let seq_params = *(&raw const (*cpi).common.seq_params);
    let txfm_rd_gate_level = get_txfm_rd_gate_level(
        i32::from(*(&raw const (*seq_params).enable_masked_compound)),
        (&raw const (*cpi).sf.inter_sf.txfm_rd_gate_level).cast::<i32>(),
        bsize,
        TX_SEARCH_COMP_TYPE_MODE as TX_SEARCH_CASE,
        0,
    );
    if txfm_rd_gate_level != 0 {
        let sse_y = compute_sse_plane(cpi, x, xd, PLANE_TYPE_Y as i32, bsize);
        let skip_rd = core::rd_cost(*(&raw const (*x).rdmult), mode_rate, sse_y << 4);
        return check_txfm_eval(x, bsize, ref_skip_rd, skip_rd, txfm_rd_gate_level, 1);
    }
    1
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
    let try_smooth_interintra = *(&raw const (*cpi).oxcf.comp_type_cfg.enable_smooth_interintra);
    let is_wedge_used = av1_is_wedge_used(bsize) != 0;
    let try_wedge_interintra = is_wedge_used
        && core::enable_wedge_search(
            *(&raw const (*x).source_variance),
            *(&raw const (*cpi).sf.inter_sf.disable_interintra_wedge_var_thresh),
            *(&raw const (*cpi).oxcf.comp_type_cfg.enable_interintra_wedge),
        );
    let cm = &raw const (*cpi).common;
    let xd = &raw mut (*x).e_mbd;
    let bw = i32::from(block_size_wide[bsize as usize]);
    let mut tmp_buf_ = MaybeUninit::<crate::platform::Aligned16<[u8; 2048]>>::uninit();
    let mut intrapred_ = MaybeUninit::<crate::platform::Aligned16<[u8; 2048]>>::uninit();
    let tmp_buf_raw = tmp_buf_.as_mut_ptr().cast::<u8>();
    let intrapred_raw = intrapred_.as_mut_ptr().cast::<u8>();
    let tmp_buf = get_buf_by_bd(xd, tmp_buf_raw);
    let intrapred = get_buf_by_bd(xd, intrapred_raw);
    let mi_row = *(&raw const (*xd).mi_row);
    let mi_col = *(&raw const (*xd).mi_col);

    *(&raw mut (*mbmi).ref_frame[1]) = NONE_FRAME as MV_REFERENCE_FRAME;
    *(&raw mut (*xd).plane[0].dst.buf) = tmp_buf;
    *(&raw mut (*xd).plane[0].dst.stride) = bw;
    av1_enc_build_inter_predictor(
        cm,
        xd,
        mi_row,
        mi_col,
        ::core::ptr::null(),
        bsize,
        AOM_PLANE_Y,
        AOM_PLANE_Y,
    );
    let num_planes = av1_num_planes(cm);
    restore_dst_buf(xd, *orig_dst, num_planes);
    *(&raw mut (*mbmi).ref_frame[1]) = INTRA_FRAME as MV_REFERENCE_FRAME;

    let ref_frame0 = *(&raw const (*mbmi).ref_frame[0]) as usize;
    let inter_intra_mode_arr = *(&raw const (*args).inter_intra_mode);
    let mut best_interintra_mode = *inter_intra_mode_arr.add(ref_frame0);
    let mut best_interintra_rd_nowedge = i64::MAX;
    let mut best_mode_rate = i32::MAX;
    let size_group = size_group_lookup[bsize as usize] as usize;
    let interintra_mode_cost =
        (&raw const (*x).mode_costs.interintra_mode_cost[size_group]).cast::<i32>();
    let rdmult = *(&raw const (*x).rdmult);

    if try_smooth_interintra {
        (*mbmi).set_use_wedge_interintra(0);
        let reuse_flag = *(&raw const (*cpi).sf.inter_sf.reuse_inter_intra_mode) != 0;
        if !reuse_flag || u32::from(best_interintra_mode) == INTERINTRA_MODES {
            let mut best_interintra_rd = i64::MAX;
            let skip_smooth = !*(&raw const (*cpi).oxcf.intra_mode_cfg.enable_smooth_intra)
                || *(&raw const (*cpi).sf.intra_sf.disable_smooth_intra) != 0;
            for cur_mode in 0..INTERINTRA_MODES as u8 {
                if !(skip_smooth && u32::from(cur_mode) == II_SMOOTH_PRED) {
                    compute_best_interintra_mode(
                        cpi,
                        mbmi,
                        xd,
                        x,
                        interintra_mode_cost,
                        orig_dst,
                        intrapred,
                        tmp_buf,
                        &mut best_interintra_mode,
                        &mut best_interintra_rd,
                        cur_mode,
                        bsize,
                    );
                }
            }
            *inter_intra_mode_arr.add(ref_frame0) = best_interintra_mode;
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
            *(&raw mut (*mbmi).interintra_mode) = best_interintra_mode;
            av1_build_intra_predictors_for_interintra(cm, xd, bsize, 0, orig_dst, intrapred, bw);
            av1_combine_interintra(xd, bsize, 0, tmp_buf, bw, intrapred, bw);
        }
        let mut rd_stats = RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        };
        let rmode = *interintra_mode_cost.add(best_interintra_mode as usize)
            + if is_wedge_used {
                *(&raw const (*x).mode_costs.wedge_interintra_cost[bsize as usize][0])
            } else {
                0
            };
        let total_mode_rate = rmode + *rate_mv;
        let rd_thresh = core::compute_rd_thresh(rdmult, total_mode_rate, ref_best_rd);
        let est_rd = estimate_yrd_for_sb(cpi, bsize, x, rd_thresh, &mut rd_stats);
        if est_rd == i64::MAX {
            return IGNORE_MODE;
        }
        let rd = core::rd_cost(rdmult, total_mode_rate + rd_stats.rate, rd_stats.dist);
        best_interintra_rd_nowedge = rd;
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
    let mv0 = *(&raw const (*mbmi).mv[0]);
    let mut tmp_mv = mv0;
    let mut tmp_rate_mv = 0;
    let mut rate_overhead = 0;

    if try_wedge_interintra {
        (*mbmi).set_use_wedge_interintra(1);
        if *(&raw const (*cpi).sf.inter_sf.fast_interintra_wedge_search) == 0 {
            let mut best_total_rd = i64::MAX;
            let mut best_mode = 0i32;
            let mut best_wedge_index = 0i32;
            for mode in 0..INTERINTRA_MODES as u8 {
                *(&raw mut (*mbmi).interintra_mode) = mode;
                av1_build_intra_predictors_for_interintra(
                    cm, xd, bsize, 0, orig_dst, intrapred, bw,
                );
                let rd = pick_interintra_wedge(cpi, x, bsize, intrapred_raw, tmp_buf_raw);
                let wi = *(&raw const (*mbmi).interintra_wedge_index) as usize;
                let ro = *interintra_mode_cost.add(mode as usize)
                    + *(&raw const (*x).mode_costs.wedge_idx_cost[bsize as usize][wi]);
                let total_rd = rd + core::rd_cost_rate_only(rdmult, ro);
                if total_rd < best_total_rd {
                    best_total_rd = total_rd;
                    best_interintra_rd_wedge = rd;
                    best_mode = i32::from(mode);
                    best_wedge_index = wi as i32;
                }
            }
            *(&raw mut (*mbmi).interintra_mode) = best_mode as INTERINTRA_MODE;
            *(&raw mut (*mbmi).interintra_wedge_index) = best_wedge_index as i8;
            if best_mode != (INTERINTRA_MODES - 1) as i32 {
                av1_build_intra_predictors_for_interintra(
                    cm, xd, bsize, 0, orig_dst, intrapred, bw,
                );
            }
        } else if !try_smooth_interintra {
            if u32::from(best_interintra_mode) == INTERINTRA_MODES {
                let last_mode = (INTERINTRA_MODES - 1) as INTERINTRA_MODE;
                *(&raw mut (*mbmi).interintra_mode) = last_mode;
                best_interintra_mode = last_mode;
                av1_build_intra_predictors_for_interintra(
                    cm, xd, bsize, 0, orig_dst, intrapred, bw,
                );
                best_interintra_rd_wedge =
                    pick_interintra_wedge(cpi, x, bsize, intrapred_raw, tmp_buf_raw);
                for cur_mode in 0..INTERINTRA_MODES as u8 {
                    compute_best_interintra_mode(
                        cpi,
                        mbmi,
                        xd,
                        x,
                        interintra_mode_cost,
                        orig_dst,
                        intrapred,
                        tmp_buf,
                        &mut best_interintra_mode,
                        &mut best_interintra_rd_wedge,
                        cur_mode,
                        bsize,
                    );
                }
                *inter_intra_mode_arr.add(ref_frame0) = best_interintra_mode;
                *(&raw mut (*mbmi).interintra_mode) = best_interintra_mode;
                if best_interintra_mode != last_mode {
                    av1_build_intra_predictors_for_interintra(
                        cm, xd, bsize, 0, orig_dst, intrapred, bw,
                    );
                }
            } else {
                *(&raw mut (*mbmi).interintra_mode) = best_interintra_mode;
                av1_build_intra_predictors_for_interintra(
                    cm, xd, bsize, 0, orig_dst, intrapred, bw,
                );
                best_interintra_rd_wedge =
                    pick_interintra_wedge(cpi, x, bsize, intrapred_raw, tmp_buf_raw);
            }
        } else {
            best_interintra_rd_wedge =
                pick_interintra_wedge(cpi, x, bsize, intrapred_raw, tmp_buf_raw);
        }

        let cur_ii_mode = *(&raw const (*mbmi).interintra_mode) as usize;
        let cur_wi = *(&raw const (*mbmi).interintra_wedge_index) as usize;
        rate_overhead = *interintra_mode_cost.add(cur_ii_mode)
            + *(&raw const (*x).mode_costs.wedge_idx_cost[bsize as usize][cur_wi])
            + *(&raw const (*x).mode_costs.wedge_interintra_cost[bsize as usize][1]);
        best_interintra_rd_wedge += core::rd_cost_rate_only(rdmult, rate_overhead + *rate_mv);

        let mut rd = i64::MAX;
        if have_newmv_in_inter_mode(*(&raw const (*mbmi).mode)) != 0 {
            let mask = av1_get_contiguous_soft_mask(cur_wi as i8, 1, bsize);
            av1_compound_single_motion_search(
                cpi,
                x,
                bsize,
                &raw mut tmp_mv.as_mv,
                intrapred,
                mask,
                bw,
                &raw mut tmp_rate_mv,
                0,
            );
            if mv0.as_int != tmp_mv.as_int {
                *(&raw mut (*mbmi).mv[0]) = tmp_mv;
                *(&raw mut (*mbmi).ref_frame[1]) = NONE_FRAME as MV_REFERENCE_FRAME;
                av1_enc_build_inter_predictor(
                    cm,
                    xd,
                    mi_row,
                    mi_col,
                    orig_dst,
                    bsize,
                    AOM_PLANE_Y,
                    AOM_PLANE_Y,
                );
                *(&raw mut (*mbmi).ref_frame[1]) = INTRA_FRAME as MV_REFERENCE_FRAME;
                av1_combine_interintra(
                    xd,
                    bsize,
                    0,
                    *(&raw const (*xd).plane[AOM_PLANE_Y as usize].dst.buf),
                    *(&raw const (*xd).plane[AOM_PLANE_Y as usize].dst.stride),
                    intrapred,
                    bw,
                );
                let mut rate_sum = 0;
                let mut skip_txfm_sb = 0u8;
                let mut dist_sum = 0i64;
                let mut skip_sse_sb = 0i64;
                model_rd_sb_fn[MODELRD_TYPE_MASKED_COMPOUND as usize]
                    .expect("non-null function pointer")(
                    cpi,
                    bsize,
                    x,
                    xd,
                    0,
                    0,
                    &raw mut rate_sum,
                    &raw mut dist_sum,
                    &raw mut skip_txfm_sb,
                    &raw mut skip_sse_sb,
                    ::core::ptr::null_mut(),
                    ::core::ptr::null_mut(),
                    ::core::ptr::null_mut(),
                );
                rd = core::rd_cost(rdmult, tmp_rate_mv + rate_overhead + rate_sum, dist_sum);
            }
        }
        if rd >= best_interintra_rd_wedge {
            tmp_mv = mv0;
            tmp_rate_mv = *rate_mv;
            av1_combine_interintra(xd, bsize, 0, tmp_buf, bw, intrapred, bw);
        }
        let mut rd_stats = RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        };
        let mode_rd = core::rd_cost_rate_only(rdmult, rate_overhead + tmp_rate_mv);
        let tmp_rd_thresh = best_interintra_rd_nowedge - mode_rd;
        let est_rd = estimate_yrd_for_sb(cpi, bsize, x, tmp_rd_thresh, &mut rd_stats);
        if est_rd != i64::MAX {
            best_interintra_rd_wedge = core::rd_cost(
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
        *(&raw mut (*mbmi).mv[0]) = tmp_mv;
        *tmp_rate2 += tmp_rate_mv - *rate_mv;
        *rate_mv = tmp_rate_mv;
        best_mode_rate = rate_overhead;
    } else if try_smooth_interintra && try_wedge_interintra {
        (*mbmi).set_use_wedge_interintra(0);
        *(&raw mut (*mbmi).interintra_mode) = best_interintra_mode;
        *(&raw mut (*mbmi).mv[0]) = mv0;
        av1_enc_build_inter_predictor(
            cm,
            xd,
            mi_row,
            mi_col,
            orig_dst,
            bsize,
            AOM_PLANE_Y,
            AOM_PLANE_Y,
        );
    }
    *tmp_rate2 += best_mode_rate;
    if num_planes > 1 {
        av1_enc_build_inter_predictor(
            cm,
            xd,
            mi_row,
            mi_col,
            orig_dst,
            bsize,
            AOM_PLANE_U,
            num_planes - 1,
        );
    }
    0
}

// SAFETY: caller guarantees all pointers are valid for masked compound-type RD evaluation.
#[allow(clippy::too_many_arguments)]
unsafe fn masked_compound_type_rd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    cur_mv: *const int_mv,
    bsize: BLOCK_SIZE,
    this_mode: PREDICTION_MODE,
    rs2: &mut i32,
    rate_mv: i32,
    ctx: *const BUFFER_SET,
    out_rate_mv: &mut i32,
    preds0: *mut *mut u8,
    preds1: *mut *mut u8,
    residual1: *mut i16,
    diff10: *mut i16,
    strides: *mut i32,
    mode_rate: i32,
    rd_thresh: i64,
    calc_pred_masked_compound: &mut bool,
    cache: &mut core::CompCacheBuffers,
    comp_best_model_rd: i64,
    comp_model_rd_cur: &mut i64,
    ref_skip_rd: i64,
) -> i64 {
    let cm = &raw const (*cpi).common;
    let xd = &raw mut (*x).e_mbd;
    let mbmi = *(*(&raw const (*xd).mi));
    let compound_type = *(&raw const (*mbmi).interinter_comp.type_0);
    c_assert!(
        u32::from(compound_type) == COMPOUND_WEDGE || u32::from(compound_type) == COMPOUND_DIFFWTD,
        c"compound_type == COMPOUND_WEDGE || compound_type == COMPOUND_DIFFWTD",
        c"upstream/aom/av1/encoder/compound_type.c",
        1098,
        c"masked_compound_type_rd"
    );
    if *calc_pred_masked_compound {
        get_inter_predictors_masked_compound(x, bsize, preds0, preds1, residual1, diff10, strides);
        *calc_pred_masked_compound = false;
    }
    let pick_interinter_mask: [pick_interinter_mask_type; 2] =
        [Some(pick_interinter_wedge), Some(pick_interinter_seg)];
    let mut cur_sse = u64::MAX;
    let mut best_rd_cur = pick_interinter_mask[(compound_type as usize) - COMPOUND_WEDGE as usize]
        .expect("non-null function pointer")(
        cpi,
        x,
        bsize,
        *preds0,
        *preds1,
        residual1,
        diff10,
        &raw mut cur_sse,
    );
    let mbmi_bsize = *(&raw const (*mbmi).bsize);
    let wedge_idx = *(&raw const (*mbmi).interinter_comp.wedge_index);
    let mask_rate = core::get_interinter_compound_mask_rate(
        compound_type,
        av1_is_wedge_used(mbmi_bsize) != 0,
        if u32::from(compound_type) == COMPOUND_WEDGE && av1_is_wedge_used(mbmi_bsize) != 0 {
            *(&raw const (*x).mode_costs.wedge_idx_cost[mbmi_bsize as usize][wedge_idx as usize])
        } else {
            0
        },
    );
    *rs2 += mask_rate;
    let rdmult = *(&raw const (*x).rdmult);
    best_rd_cur += core::rd_cost_rate_only(rdmult, *rs2 + rate_mv);
    c_assert!(
        cur_sse != u64::MAX,
        c"cur_sse != UINT64_MAX",
        c"upstream/aom/av1/encoder/compound_type.c",
        1121,
        c"masked_compound_type_rd"
    );
    let skip_rd_cur = core::skip_rd_cost(rdmult, *rs2 + rate_mv, cur_sse);
    let mode_rd = core::rd_cost_rate_only(rdmult, *rs2 + mode_rate);
    if mode_rd > rd_thresh {
        *comp_model_rd_cur = i64::MAX;
        return i64::MAX;
    }
    let seq_params = *(&raw const (*cm).seq_params);
    let txfm_rd_gate_level = get_txfm_rd_gate_level(
        i32::from(*(&raw const (*seq_params).enable_masked_compound)),
        (&raw const (*cpi).sf.inter_sf.txfm_rd_gate_level).cast::<i32>(),
        bsize,
        TX_SEARCH_COMP_TYPE_MODE as TX_SEARCH_CASE,
        0,
    );
    if txfm_rd_gate_level != 0
        && check_txfm_eval(x, bsize, ref_skip_rd, skip_rd_cur, txfm_rd_gate_level, 1) == 0
    {
        *comp_model_rd_cur = i64::MAX;
        return i64::MAX;
    }

    let ct_idx = compound_type as usize;
    if cache.comp_rate[ct_idx] == i32::MAX {
        let wedge_newmv_search = have_newmv_in_inter_mode(this_mode) != 0
            && u32::from(compound_type) == COMPOUND_WEDGE
            && *(&raw const (*cpi).sf.inter_sf.disable_interinter_wedge_newmv_search) == 0;
        if wedge_newmv_search {
            *out_rate_mv = av1_interinter_compound_motion_search(cpi, x, cur_mv, bsize, this_mode);
            av1_enc_build_inter_predictor(
                cm,
                xd,
                *(&raw const (*xd).mi_row),
                *(&raw const (*xd).mi_col),
                ctx,
                bsize,
                AOM_PLANE_Y,
                AOM_PLANE_Y,
            );
        } else {
            *out_rate_mv = rate_mv;
            av1_build_wedge_inter_predictor_from_buf(
                xd, bsize, 0, 0, preds0, strides, preds1, strides,
            );
        }
        let mut rate_sum = 0;
        let mut tmp_skip_txfm_sb = 0u8;
        let mut dist_sum = 0i64;
        let mut tmp_skip_sse_sb = 0i64;
        model_rd_sb_fn[MODELRD_TYPE_MASKED_COMPOUND as usize].expect("non-null function pointer")(
            cpi,
            bsize,
            x,
            xd,
            0,
            0,
            &raw mut rate_sum,
            &raw mut dist_sum,
            &raw mut tmp_skip_txfm_sb,
            &raw mut tmp_skip_sse_sb,
            ::core::ptr::null_mut(),
            ::core::ptr::null_mut(),
            ::core::ptr::null_mut(),
        );
        let mut rd = core::rd_cost(rdmult, *rs2 + *out_rate_mv + rate_sum, dist_sum);
        *comp_model_rd_cur = rd;
        if wedge_newmv_search && rd >= best_rd_cur {
            *(&raw mut (*mbmi).mv[0]) = *cur_mv.add(0);
            *(&raw mut (*mbmi).mv[1]) = *cur_mv.add(1);
            *out_rate_mv = rate_mv;
            av1_build_wedge_inter_predictor_from_buf(
                xd, bsize, 0, 0, preds0, strides, preds1, strides,
            );
            *comp_model_rd_cur = best_rd_cur;
        }
        if *(&raw const (*cpi).sf.inter_sf.prune_comp_type_by_model_rd) != 0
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
        let tmp_mode_rd = core::rd_cost_rate_only(rdmult, *rs2 + *out_rate_mv);
        rd = estimate_yrd_for_sb(cpi, bsize, x, rd_thresh - tmp_mode_rd, &mut rd_stats);
        if rd != i64::MAX {
            rd = core::rd_cost(rdmult, *rs2 + *out_rate_mv + rd_stats.rate, rd_stats.dist);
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
                || *(&raw const (*cpi).sf.inter_sf.disable_interinter_wedge_newmv_search) != 0,
            c"IMPLIES((have_newmv_in_inter_mode(this_mode) && (compound_type == COMPOUND_WEDGE)), cpi->sf.inter_sf.disable_interinter_wedge_newmv_search)",
            c"upstream/aom/av1/encoder/compound_type.c",
            1213,
            c"masked_compound_type_rd"
        );
        c_assert!(
            (*(&raw const (*mbmi).mv[0])).as_int == (*cur_mv.add(0)).as_int,
            c"mbmi->mv[0].as_int == cur_mv[0].as_int",
            c"upstream/aom/av1/encoder/compound_type.c",
            1214,
            c"masked_compound_type_rd"
        );
        c_assert!(
            (*(&raw const (*mbmi).mv[1])).as_int == (*cur_mv.add(1)).as_int,
            c"mbmi->mv[1].as_int == cur_mv[1].as_int",
            c"upstream/aom/av1/encoder/compound_type.c",
            1215,
            c"masked_compound_type_rd"
        );
        *out_rate_mv = rate_mv;
        *comp_model_rd_cur = core::rd_cost(
            rdmult,
            *rs2 + *out_rate_mv + cache.comp_model_rate[ct_idx],
            cache.comp_model_dist[ct_idx],
        );
        core::rd_cost(
            rdmult,
            *rs2 + *out_rate_mv + cache.comp_rate[ct_idx],
            cache.comp_dist[ct_idx],
        )
    }
}

// SAFETY: caller guarantees `x`, `mbmi`, and `cur_mv` are valid and
// `x->comp_rd_stats_idx < MAX_COMP_RD_STATS` when saving.
unsafe fn save_comp_rd_search_stat(
    x: *mut MACROBLOCK,
    mbmi: *const MB_MODE_INFO,
    cache: &core::CompCacheBuffers,
    cur_mv: *const int_mv,
) {
    let offset = *(&raw const (*x).comp_rd_stats_idx);
    if offset < MAX_COMP_RD_STATS {
        let rd_stats = &raw mut (*x).comp_rd_stats[offset as usize];
        *(&raw mut (*rd_stats).rate) = cache.comp_rate;
        *(&raw mut (*rd_stats).dist) = cache.comp_dist;
        *(&raw mut (*rd_stats).model_rate) = cache.comp_model_rate;
        *(&raw mut (*rd_stats).model_dist) = cache.comp_model_dist;
        *(&raw mut (*rd_stats).comp_rs2) = cache.comp_rs2;
        *(&raw mut (*rd_stats).mv) = [*cur_mv.add(0), *cur_mv.add(1)];
        let ref_frames = *(&raw const (*mbmi).ref_frame);
        *(&raw mut (*rd_stats).ref_frames) = ref_frames;
        *(&raw mut (*rd_stats).mode) = *(&raw const (*mbmi).mode);
        *(&raw mut (*rd_stats).filter) = *(&raw const (*mbmi).interp_filters);
        *(&raw mut (*rd_stats).ref_mv_idx) = i32::from((*mbmi).ref_mv_idx());
        let global_motion = *(&raw const (*x).e_mbd.global_motion);
        for i in 0..2 {
            let wm = global_motion.offset(ref_frames[i] as isize);
            *(&raw mut (*rd_stats).is_global[i]) =
                is_global_mv_block(mbmi, *(&raw const (*wm).wmtype));
        }
        *(&raw mut (*rd_stats).interinter_comp) = *(&raw const (*mbmi).interinter_comp);
        *(&raw mut (*x).comp_rd_stats_idx) = offset + 1;
    }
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
    mut ref_best_rd: i64,
    ref_skip_rd: i64,
    is_luma_interp_done: *mut i32,
    rd_thresh: i64,
) -> i32 {
    let cm = &raw const (*cpi).common;
    let xd = &raw mut (*x).e_mbd;
    let mbmi = *(*(&raw const (*xd).mi));
    let this_mode = *(&raw const (*mbmi).mode);
    let ref_frames = *(&raw const (*mbmi).ref_frame);
    let ref_frame = av1_ref_frame_type(ref_frames.as_ptr()) as usize;
    let bw = i32::from(block_size_wide[bsize as usize]);
    let rdmult = *(&raw const (*x).rdmult);

    let mut best_mv = [*cur_mv.add(0), *cur_mv.add(1)];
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
    let mut preds0 = [*(&raw const (*buffers).pred0)];
    let mut preds1 = [*(&raw const (*buffers).pred1)];
    let mut strides = [bw];
    let mut calc_pred_masked_compound = true;
    let mut cache = core::CompCacheBuffers::new_empty();
    let match_index = find_comp_rd_in_stats(cpi, x, mbmi, &mut cache);
    *rd = i64::MAX;

    let seq_params = *(&raw const (*cm).seq_params);
    let (valid_comp_types, valid_type_count) = core::compute_valid_comp_types(
        mode_search_mask,
        *(&raw const (*seq_params).order_hint_info.enable_dist_wtd_comp) == 1,
        i32::from(*(&raw const (*cpi).sf.inter_sf.use_dist_wtd_comp_flag)),
        masked_compound_used != 0,
        core::enable_wedge_search(
            *(&raw const (*x).source_variance),
            *(&raw const (*cpi).sf.inter_sf.disable_interinter_wedge_var_thresh),
            *(&raw const (*cpi).oxcf.comp_type_cfg.enable_interinter_wedge),
        ),
        *(&raw const (*cpi).oxcf.comp_type_cfg.enable_diff_wtd_comp),
        |ct| is_interinter_compound_used(ct, bsize) != 0,
    );

    let comp_group_idx_ctx = get_comp_group_idx_context(xd) as usize;
    let comp_index_ctx = get_comp_index_context(cm, xd) as usize;
    let masked_type_cost = core::calc_masked_type_cost(
        *(&raw const (*x).mode_costs.comp_group_idx_cost[comp_group_idx_ctx]),
        *(&raw const (*x).mode_costs.comp_idx_cost[comp_index_ctx]),
        *(&raw const (*x).mode_costs.compound_type_cost[bsize as usize]),
        masked_compound_used != 0,
    );

    let mi_row = *(&raw const (*xd).mi_row);
    let mi_col = *(&raw const (*xd).mi_col);

    if let Some(m_idx) = match_index {
        if *(&raw const (*cpi).sf.inter_sf.reuse_compound_type_decision) != 0 {
            let saved = *(&raw const (*x).comp_rd_stats[m_idx as usize].interinter_comp);
            let winner = saved.type_0 as usize;
            if cache.comp_rate[winner] == i32::MAX {
                return best_type_stats.best_compmode_interinter_cost;
            }
            let (grp, idx) = core::comp_group_and_idx_bits(saved.type_0);
            (*mbmi).set_comp_group_idx(grp);
            (*mbmi).set_compound_idx(idx);
            *(&raw mut (*mbmi).interinter_comp) = saved;
            *rd = core::rd_cost(
                rdmult,
                cache.comp_rs2[winner] + *rate_mv + cache.comp_rate[winner],
                cache.comp_dist[winner],
            );
            *(&raw mut (*mbmi).mv[0]) = *cur_mv.add(0);
            *(&raw mut (*mbmi).mv[1]) = *cur_mv.add(1);
            return cache.comp_rs2[winner];
        }
    }

    if u32::from(valid_comp_types[0]) != COMPOUND_AVERAGE {
        restore_dst_buf(xd, *tmp_dst, 1);
    }

    let enable_fast_compound_mode_search =
        *(&raw const (*cpi).sf.inter_sf.enable_fast_compound_mode_search);
    let skip_mv_refinement_for_avg_distwtd = enable_fast_compound_mode_search == 3
        || (enable_fast_compound_mode_search == 2 && u32::from(this_mode) != NEW_NEWMV);
    let mbmi_bsize = *(&raw const (*mbmi).bsize);

    for &cur_type in &valid_comp_types[..valid_type_count] {
        if *(&raw const (*args).cmp_mode[ref_frame]) == COMPOUND_AVERAGE as i32
            && u32::from(cur_type) == COMPOUND_WEDGE
        {
            continue;
        }
        let mut comp_model_rd_cur = i64::MAX;
        let mut tmp_rate_mv = *rate_mv;
        let mut best_rd_cur = i64::MAX;
        ref_best_rd = ref_best_rd.min(*rd);
        let (grp, idx) = core::comp_group_and_idx_bits(cur_type);
        *(&raw mut (*mbmi).interinter_comp.type_0) = cur_type;
        (*mbmi).set_comp_group_idx(grp);
        (*mbmi).set_compound_idx(idx);

        let mut rs2 = masked_type_cost[cur_type as usize];
        let mut mode_rd = core::rd_cost_rate_only(rdmult, rs2 + (*rd_stats).rate);
        if mode_rd >= ref_best_rd {
            continue;
        }

        if u32::from(cur_type) < COMPOUND_WEDGE {
            let ct_idx = cur_type as usize;
            if skip_mv_refinement_for_avg_distwtd {
                if cache.comp_rate[ct_idx] == i32::MAX {
                    av1_enc_build_inter_predictor(
                        cm,
                        xd,
                        mi_row,
                        mi_col,
                        orig_dst,
                        bsize,
                        AOM_PLANE_Y,
                        AOM_PLANE_Y,
                    );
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
                    if prune_mode_by_skip_rd(cpi, x, xd, bsize, ref_skip_rd, rs2 + *rate_mv) != 0 {
                        est_rd =
                            estimate_yrd_for_sb(cpi, bsize, x, tmp_rd_thresh, &mut est_rd_stats);
                    }
                    if est_rd != i64::MAX {
                        best_rd_cur = core::rd_cost(
                            rdmult,
                            rs2 + *rate_mv + est_rd_stats.rate,
                            est_rd_stats.dist,
                        );
                        let mut rate_sum = 0;
                        let mut tmp_skip_txfm_sb = 0u8;
                        let mut dist_sum = 0i64;
                        let mut tmp_skip_sse_sb = 0i64;
                        model_rd_sb_fn[MODELRD_TYPE_MASKED_COMPOUND as usize]
                            .expect("non-null function pointer")(
                            cpi,
                            bsize,
                            x,
                            xd,
                            0,
                            0,
                            &raw mut rate_sum,
                            &raw mut dist_sum,
                            &raw mut tmp_skip_txfm_sb,
                            &raw mut tmp_skip_sse_sb,
                            ::core::ptr::null_mut(),
                            ::core::ptr::null_mut(),
                            ::core::ptr::null_mut(),
                        );
                        comp_model_rd_cur =
                            core::rd_cost(rdmult, rs2 + *rate_mv + rate_sum, dist_sum);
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
                    best_rd_cur = core::rd_cost(
                        rdmult,
                        rs2 + *rate_mv + cache.comp_rate[ct_idx],
                        cache.comp_dist[ct_idx],
                    );
                    comp_model_rd_cur = core::rd_cost(
                        rdmult,
                        rs2 + *rate_mv + cache.comp_model_rate[ct_idx],
                        cache.comp_model_dist[ct_idx],
                    );
                }
            } else {
                tmp_rate_mv = *rate_mv;
                if have_newmv_in_inter_mode(this_mode) != 0 {
                    let mut fwd_offset = 0;
                    let mut bck_offset = 0;
                    let mut use_dist_wtd = 0;
                    av1_dist_wtd_comp_weight_assign(
                        cm,
                        mbmi,
                        &raw mut fwd_offset,
                        &raw mut bck_offset,
                        &raw mut use_dist_wtd,
                        1,
                    );
                    let mask_value = (fwd_offset * 4) as u8;
                    ::core::ptr::write_bytes(
                        *(&raw const (*xd).seg_mask),
                        mask_value,
                        2 * MAX_SB_SQUARE as usize,
                    );
                    tmp_rate_mv =
                        av1_interinter_compound_motion_search(cpi, x, cur_mv, bsize, this_mode);
                }
                av1_enc_build_inter_predictor(
                    cm,
                    xd,
                    mi_row,
                    mi_col,
                    orig_dst,
                    bsize,
                    AOM_PLANE_Y,
                    AOM_PLANE_Y,
                );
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
                if prune_mode_by_skip_rd(cpi, x, xd, bsize, ref_skip_rd, rs2 + *rate_mv) != 0 {
                    est_rd = estimate_yrd_for_sb(cpi, bsize, x, i64::MAX, &mut est_rd_stats);
                }
                if est_rd != i64::MAX {
                    best_rd_cur = core::rd_cost(
                        rdmult,
                        rs2 + tmp_rate_mv + est_rd_stats.rate,
                        est_rd_stats.dist,
                    );
                    let mut rate_sum = 0;
                    let mut tmp_skip_txfm_sb = 0u8;
                    let mut dist_sum = 0i64;
                    let mut tmp_skip_sse_sb = 0i64;
                    model_rd_sb_fn[MODELRD_TYPE_MASKED_COMPOUND as usize]
                        .expect("non-null function pointer")(
                        cpi,
                        bsize,
                        x,
                        xd,
                        0,
                        0,
                        &raw mut rate_sum,
                        &raw mut dist_sum,
                        &raw mut tmp_skip_txfm_sb,
                        &raw mut tmp_skip_sse_sb,
                        ::core::ptr::null_mut(),
                        ::core::ptr::null_mut(),
                        ::core::ptr::null_mut(),
                    );
                    comp_model_rd_cur =
                        core::rd_cost(rdmult, rs2 + tmp_rate_mv + rate_sum, dist_sum);
                    cache.backup(cur_type, rate_sum, dist_sum, &est_rd_stats, rs2);
                }
            }
            if u32::from(cur_type) == COMPOUND_AVERAGE {
                restore_dst_buf(xd, *tmp_dst, 1);
            }
        } else if *(&raw const (*cpi).sf.inter_sf.enable_comp_wedge_search_using_model_rd) == 0
            && u32::from(cur_type) == COMPOUND_WEDGE
        {
            let mut best_mask_index = 0;
            let mut best_wedge_sign = 0;
            let mut tmp_mv = [*(&raw const (*mbmi).mv[0]), *(&raw const (*mbmi).mv[1])];
            let mut best_rs2 = 0;
            let mut best_rate_mv = *rate_mv;
            let mut wedge_mask_size = get_wedge_types_lookup(bsize);
            let need_mask_search = *(&raw const (*args).wedge_index) == -1;
            let wedge_newmv_search = have_newmv_in_inter_mode(this_mode) != 0
                && *(&raw const (*cpi).sf.inter_sf.disable_interinter_wedge_newmv_search) == 0;
            let skip_by_mse =
                *(&raw const (*cpi).sf.inter_sf.skip_interinter_wedge_search_based_on_mse) != 0;
            if (need_mask_search && !wedge_newmv_search) || skip_by_mse {
                av1_build_inter_predictors_for_planes_single_buf(
                    xd,
                    bsize,
                    0,
                    0,
                    0,
                    preds0.as_mut_ptr(),
                    strides.as_mut_ptr(),
                );
                av1_build_inter_predictors_for_planes_single_buf(
                    xd,
                    bsize,
                    0,
                    0,
                    1,
                    preds1.as_mut_ptr(),
                    strides.as_mut_ptr(),
                );
                if skip_by_mse {
                    let mut sse = 0u32;
                    let ppi = *(&raw const (*cpi).ppi);
                    let vf = (*(&raw const (*ppi).fn_ptr[bsize as usize].vf))
                        .expect("non-null function pointer");
                    if is_cur_buf_hbd(xd) != 0 {
                        vf(
                            convert_to_byteptr(preds0[0]),
                            strides[0],
                            convert_to_byteptr(preds1[0]),
                            strides[0],
                            &raw mut sse,
                        );
                    } else {
                        vf(preds0[0], strides[0], preds1[0], strides[0], &raw mut sse);
                    }
                    let shift = i32::from(num_pels_log2_lookup[bsize as usize]);
                    let mse = sse.wrapping_add((1 << shift >> 1) as u32) >> shift;
                    if mse < 512 {
                        continue;
                    }
                }
            }

            let wedge_used = av1_is_wedge_used(mbmi_bsize) != 0;
            let fast_wedge_mask =
                *(&raw const (*cpi).sf.inter_sf.enable_fast_wedge_mask_search) != 0;
            let mut wedge_mask = 0;
            while wedge_mask < wedge_mask_size && need_mask_search {
                for wedge_sign in 0..2 {
                    tmp_rate_mv = *rate_mv;
                    *(&raw mut (*mbmi).interinter_comp.wedge_index) = wedge_mask as i8;
                    *(&raw mut (*mbmi).interinter_comp.wedge_sign) = wedge_sign as i8;
                    rs2 = masked_type_cost[cur_type as usize]
                        + core::get_interinter_compound_mask_rate(
                            cur_type,
                            wedge_used,
                            if wedge_used {
                                *(&raw const (*x).mode_costs.wedge_idx_cost[mbmi_bsize as usize]
                                    [wedge_mask as usize])
                            } else {
                                0
                            },
                        );
                    mode_rd = core::rd_cost_rate_only(rdmult, rs2 + (*rd_stats).rate);
                    if mode_rd >= ref_best_rd / 2 {
                        continue;
                    }
                    if wedge_newmv_search {
                        tmp_rate_mv =
                            av1_interinter_compound_motion_search(cpi, x, cur_mv, bsize, this_mode);
                        av1_enc_build_inter_predictor(
                            cm,
                            xd,
                            mi_row,
                            mi_col,
                            orig_dst,
                            bsize,
                            AOM_PLANE_Y,
                            AOM_PLANE_Y,
                        );
                    } else {
                        av1_build_wedge_inter_predictor_from_buf(
                            xd,
                            bsize,
                            0,
                            0,
                            preds0.as_mut_ptr(),
                            strides.as_mut_ptr(),
                            preds1.as_mut_ptr(),
                            strides.as_mut_ptr(),
                        );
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
                    if prune_mode_by_skip_rd(cpi, x, xd, bsize, ref_skip_rd, rs2 + *rate_mv) != 0 {
                        this_rd_cur = estimate_yrd_for_sb(
                            cpi,
                            bsize,
                            x,
                            best_rd_cur.min(ref_best_rd),
                            &mut est_rd_stats,
                        );
                    }
                    if this_rd_cur < i64::MAX {
                        this_rd_cur = core::rd_cost(
                            rdmult,
                            rs2 + tmp_rate_mv + est_rd_stats.rate,
                            est_rd_stats.dist,
                        );
                    }
                    if this_rd_cur < best_rd_cur {
                        best_mask_index = wedge_mask;
                        best_wedge_sign = wedge_sign;
                        best_rd_cur = this_rd_cur;
                        tmp_mv = [*(&raw const (*mbmi).mv[0]), *(&raw const (*mbmi).mv[1])];
                        best_rate_mv = tmp_rate_mv;
                        best_rs2 = rs2;
                    }
                }
                if fast_wedge_mask {
                    match core::fast_wedge_mask_step(wedge_mask, best_mask_index, wedge_mask_size) {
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
                if core::save_mask_search_results(
                    this_mode,
                    *(&raw const (*cpi).sf.inter_sf.reuse_mask_search_results),
                ) {
                    *(&raw mut (*args).wedge_index) = best_mask_index;
                    *(&raw mut (*args).wedge_sign) = best_wedge_sign;
                }
            } else {
                let saved_wi = *(&raw const (*args).wedge_index);
                let saved_ws = *(&raw const (*args).wedge_sign);
                *(&raw mut (*mbmi).interinter_comp.wedge_index) = saved_wi as i8;
                *(&raw mut (*mbmi).interinter_comp.wedge_sign) = saved_ws as i8;
                rs2 = masked_type_cost[cur_type as usize]
                    + core::get_interinter_compound_mask_rate(
                        cur_type,
                        wedge_used,
                        if wedge_used {
                            *(&raw const (*x).mode_costs.wedge_idx_cost[mbmi_bsize as usize]
                                [saved_wi as usize])
                        } else {
                            0
                        },
                    );
                if wedge_newmv_search {
                    tmp_rate_mv =
                        av1_interinter_compound_motion_search(cpi, x, cur_mv, bsize, this_mode);
                }
                best_mask_index = saved_wi;
                best_wedge_sign = saved_ws;
                tmp_mv = [*(&raw const (*mbmi).mv[0]), *(&raw const (*mbmi).mv[1])];
                best_rate_mv = tmp_rate_mv;
                best_rs2 = rs2;
                av1_enc_build_inter_predictor(
                    cm,
                    xd,
                    mi_row,
                    mi_col,
                    orig_dst,
                    bsize,
                    AOM_PLANE_Y,
                    AOM_PLANE_Y,
                );
                if prune_mode_by_skip_rd(cpi, x, xd, bsize, ref_skip_rd, best_rs2 + *rate_mv) != 0 {
                    let mut est_rd_stats = RD_STATS {
                        rate: 0,
                        zero_rate: 0,
                        dist: 0,
                        rdcost: 0,
                        sse: 0,
                        skip_txfm: 0,
                    };
                    estimate_yrd_for_sb(cpi, bsize, x, i64::MAX, &mut est_rd_stats);
                    best_rd_cur = core::rd_cost(
                        rdmult,
                        best_rs2 + tmp_rate_mv + est_rd_stats.rate,
                        est_rd_stats.dist,
                    );
                }
            }
            *(&raw mut (*mbmi).interinter_comp.wedge_index) = best_mask_index as i8;
            *(&raw mut (*mbmi).interinter_comp.wedge_sign) = best_wedge_sign as i8;
            *(&raw mut (*mbmi).mv[0]) = tmp_mv[0];
            *(&raw mut (*mbmi).mv[1]) = tmp_mv[1];
            tmp_rate_mv = best_rate_mv;
            rs2 = best_rs2;
        } else if enable_fast_compound_mode_search == 0 && u32::from(cur_type) == COMPOUND_DIFFWTD {
            let mut tmp_mv_0 = [int_mv { as_int: 0 }; 2];
            let mut best_mask_index_0 = 0;
            rs2 += core::get_interinter_compound_mask_rate(cur_type, false, 0);
            let need_mask_search_0 = *(&raw const (*args).diffwtd_index) == -1;
            if need_mask_search_0 {
                for mask_index in 0..2 {
                    tmp_rate_mv = *rate_mv;
                    *(&raw mut (*mbmi).interinter_comp.mask_type) = mask_index as DIFFWTD_MASK_TYPE;
                    if have_newmv_in_inter_mode(this_mode) != 0 {
                        let mask_value: u8 = if mask_index == 0 { 38 } else { 26 };
                        ::core::ptr::write_bytes(
                            *(&raw const (*xd).seg_mask),
                            mask_value,
                            2 * MAX_SB_SQUARE as usize,
                        );
                        tmp_rate_mv =
                            av1_interinter_compound_motion_search(cpi, x, cur_mv, bsize, this_mode);
                    }
                    av1_enc_build_inter_predictor(
                        cm,
                        xd,
                        mi_row,
                        mi_col,
                        orig_dst,
                        bsize,
                        AOM_PLANE_Y,
                        AOM_PLANE_Y,
                    );
                    let mut est_rd_stats = RD_STATS {
                        rate: 0,
                        zero_rate: 0,
                        dist: 0,
                        rdcost: 0,
                        sse: 0,
                        skip_txfm: 0,
                    };
                    let mut this_rd_cur = i64::MAX;
                    if prune_mode_by_skip_rd(cpi, x, xd, bsize, ref_skip_rd, rs2 + *rate_mv) != 0 {
                        this_rd_cur =
                            estimate_yrd_for_sb(cpi, bsize, x, ref_best_rd, &mut est_rd_stats);
                    }
                    if this_rd_cur < i64::MAX {
                        this_rd_cur = core::rd_cost(
                            rdmult,
                            rs2 + tmp_rate_mv + est_rd_stats.rate,
                            est_rd_stats.dist,
                        );
                    }
                    if this_rd_cur < best_rd_cur {
                        best_rd_cur = this_rd_cur;
                        best_mask_index_0 = mask_index;
                        tmp_mv_0 = [*(&raw const (*mbmi).mv[0]), *(&raw const (*mbmi).mv[1])];
                    }
                }
                if core::save_mask_search_results(this_mode, 0) {
                    *(&raw mut (*args).diffwtd_index) = best_mask_index_0;
                }
            } else {
                let saved_diffwtd = *(&raw const (*args).diffwtd_index);
                *(&raw mut (*mbmi).interinter_comp.mask_type) = saved_diffwtd as DIFFWTD_MASK_TYPE;
                rs2 = masked_type_cost[cur_type as usize]
                    + core::get_interinter_compound_mask_rate(cur_type, false, 0);
                let mask_value: u8 = if saved_diffwtd == 0 { 38 } else { 26 };
                ::core::ptr::write_bytes(
                    *(&raw const (*xd).seg_mask),
                    mask_value,
                    2 * MAX_SB_SQUARE as usize,
                );
                if have_newmv_in_inter_mode(this_mode) != 0 {
                    tmp_rate_mv =
                        av1_interinter_compound_motion_search(cpi, x, cur_mv, bsize, this_mode);
                }
                best_mask_index_0 = saved_diffwtd;
                tmp_mv_0 = [*(&raw const (*mbmi).mv[0]), *(&raw const (*mbmi).mv[1])];
                av1_enc_build_inter_predictor(
                    cm,
                    xd,
                    mi_row,
                    mi_col,
                    orig_dst,
                    bsize,
                    AOM_PLANE_Y,
                    AOM_PLANE_Y,
                );
                let mut est_rd_stats = RD_STATS {
                    rate: 0,
                    zero_rate: 0,
                    dist: 0,
                    rdcost: 0,
                    sse: 0,
                    skip_txfm: 0,
                };
                let mut this_rd_cur = i64::MAX;
                if prune_mode_by_skip_rd(cpi, x, xd, bsize, ref_skip_rd, rs2 + *rate_mv) != 0 {
                    this_rd_cur =
                        estimate_yrd_for_sb(cpi, bsize, x, ref_best_rd, &mut est_rd_stats);
                }
                if this_rd_cur < i64::MAX {
                    best_rd_cur = core::rd_cost(
                        rdmult,
                        rs2 + tmp_rate_mv + est_rd_stats.rate,
                        est_rd_stats.dist,
                    );
                }
            }
            *(&raw mut (*mbmi).interinter_comp.mask_type) = best_mask_index_0 as DIFFWTD_MASK_TYPE;
            *(&raw mut (*mbmi).mv[0]) = tmp_mv_0[0];
            *(&raw mut (*mbmi).mv[1]) = tmp_mv_0[1];
        } else {
            let prune_level = *(&raw const (*cpi).sf.inter_sf.prune_comp_type_by_comp_avg) as usize;
            let eval_masked = !(u32::from(cur_type) == COMPOUND_DIFFWTD
                && core::should_prune_diffwtd_by_comp_avg(*rd, ref_best_rd, prune_level));
            if eval_masked {
                best_rd_cur = masked_compound_type_rd(
                    cpi,
                    x,
                    cur_mv,
                    bsize,
                    this_mode,
                    &mut rs2,
                    *rate_mv,
                    orig_dst,
                    &mut tmp_rate_mv,
                    preds0.as_mut_ptr(),
                    preds1.as_mut_ptr(),
                    *(&raw const (*buffers).residual1),
                    *(&raw const (*buffers).diff10),
                    strides.as_mut_ptr(),
                    (*rd_stats).rate,
                    (*rd).min(rd_thresh),
                    &mut calc_pred_masked_compound,
                    &mut cache,
                    best_type_stats.comp_best_model_rd,
                    &mut comp_model_rd_cur,
                    ref_skip_rd,
                );
            }
        }

        if best_rd_cur < *rd {
            *rd = best_rd_cur;
            best_type_stats.comp_best_model_rd = comp_model_rd_cur;
            best_type_stats.best_compound_data = *(&raw const (*mbmi).interinter_comp);
            best_type_stats.best_compmode_interinter_cost = rs2;
            if have_newmv_in_inter_mode(this_mode) != 0 {
                best_tmp_rate_mv = tmp_rate_mv;
                best_mv = [*(&raw const (*mbmi).mv[0]), *(&raw const (*mbmi).mv[1])];
            }
        }

        if u32::from(cur_type) == COMPOUND_AVERAGE {
            let skip_lvl = *(&raw const (*cpi).sf.inter_sf.skip_cmp_using_top_cmp_avg_est_rd_lvl);
            let top = &mut *(&raw mut (*x).top_comp_avg_est_rd);
            core::push_comp_avg_est_rd(top, best_rd_cur, skip_lvl);
            if core::prune_comp_eval_using_comp_avg_est_rd(top, best_rd_cur, ref_best_rd, skip_lvl)
            {
                *rd = i64::MAX;
                restore_dst_buf(xd, *orig_dst, 1);
                return 0;
            }
        }
        *(&raw mut (*mbmi).mv[0]) = *cur_mv.add(0);
        *(&raw mut (*mbmi).mv[1]) = *cur_mv.add(1);
    }

    let (grp, idx) = core::comp_group_and_idx_bits(best_type_stats.best_compound_data.type_0);
    (*mbmi).set_comp_group_idx(grp);
    (*mbmi).set_compound_idx(idx);
    *(&raw mut (*mbmi).interinter_comp) = best_type_stats.best_compound_data;
    if have_newmv_in_inter_mode(this_mode) != 0 {
        *(&raw mut (*mbmi).mv[0]) = best_mv[0];
        *(&raw mut (*mbmi).mv[1]) = best_mv[1];
        (*rd_stats).rate += best_tmp_rate_mv - *rate_mv;
        *rate_mv = best_tmp_rate_mv;
    }
    if u32::from(this_mode) == NEW_NEWMV {
        *(&raw mut (*args).cmp_mode[ref_frame]) =
            i32::from(best_type_stats.best_compound_data.type_0);
    }
    restore_dst_buf(xd, *orig_dst, 1);
    if match_index.is_none() {
        save_comp_rd_search_stat(x, mbmi, &cache, cur_mv);
    }
    best_type_stats.best_compmode_interinter_cost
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
