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

// Ported from upstream/aom/av1/encoder/interp_search.c.

use crate::av1::common::av1_common_int::{av1_num_planes, get_ref_scale_factors_const};
use crate::av1::common::pred_common::av1_get_pred_context_switchable_interp;
use crate::av1::common::reconinter::{av1_is_interp_needed, clamp_mv_to_umv_border_sb};
use crate::av1::common::scale::av1_is_scaled;
use crate::av1::encoder::encoder::get_frame_update_type;
use crate::av1::encoder::model_rd::model_rd_sb_fn;
use crate::av1::encoder::rdopt_utils::{restore_dst_buf, swap_dst_buf};
use crate::av1::encoder::reconinter_enc::av1_enc_build_inter_predictor;
use crate::av1::encoder::types::*;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use crate::av1::common::blockd::{
        compound_ref0_mode, compound_ref1_mode, have_newmv_in_inter_mode,
    };
    use crate::av1::common::common_data::{block_size_high, block_size_wide, mi_size_wide_log2};
    use crate::av1::encoder::encoder::get_chessboard_index;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct FilterPair {
        pub y_filter: u16,
        pub x_filter: u16,
    }

    impl FilterPair {
        #[inline]
        pub(super) const fn broadcast(f: InterpFilter) -> Self {
            Self {
                y_filter: f as u16,
                x_filter: f as u16,
            }
        }
    }

    pub(super) static AV1_INTERP_DUAL_FILT_MASK: [[u16; 3]; 2] = [
        [
            (1 << REG_REG as i32 | 1 << SMOOTH_REG as i32 | 1 << SHARP_REG as i32) as u16,
            (1 << REG_SMOOTH as i32 | 1 << SMOOTH_SMOOTH as i32 | 1 << SHARP_SMOOTH as i32) as u16,
            (1 << REG_SHARP as i32 | 1 << SMOOTH_SHARP as i32 | 1 << SHARP_SHARP as i32) as u16,
        ],
        [
            (1 << REG_REG as i32 | 1 << REG_SMOOTH as i32 | 1 << REG_SHARP as i32) as u16,
            (1 << SMOOTH_REG as i32 | 1 << SMOOTH_SMOOTH as i32 | 1 << SMOOTH_SHARP as i32) as u16,
            (1 << SHARP_REG as i32 | 1 << SHARP_SMOOTH as i32 | 1 << SHARP_SHARP as i32) as u16,
        ],
    ];

    pub(super) static FILTER_SETS: [FilterPair; 9] = [
        FilterPair {
            y_filter: 0,
            x_filter: 0,
        },
        FilterPair {
            y_filter: 0,
            x_filter: 1,
        },
        FilterPair {
            y_filter: 0,
            x_filter: 2,
        },
        FilterPair {
            y_filter: 1,
            x_filter: 0,
        },
        FilterPair {
            y_filter: 1,
            x_filter: 1,
        },
        FilterPair {
            y_filter: 1,
            x_filter: 2,
        },
        FilterPair {
            y_filter: 2,
            x_filter: 0,
        },
        FilterPair {
            y_filter: 2,
            x_filter: 1,
        },
        FilterPair {
            y_filter: 2,
            x_filter: 2,
        },
    ];

    #[inline]
    pub(super) fn set_interp_filter_allowed_mask(
        allow_interp_mask: &mut u16,
        filt_type: DUAL_FILTER_TYPE,
    ) {
        *allow_interp_mask = (i32::from(*allow_interp_mask) | (1 << filt_type as i32)) as u16;
    }

    #[inline]
    pub(super) fn reset_interp_filter_allowed_mask(
        allow_interp_mask: &mut u16,
        filt_type: DUAL_FILTER_TYPE,
    ) {
        *allow_interp_mask = (i32::from(*allow_interp_mask) & !(1 << filt_type as i32)) as u16;
    }

    #[inline]
    pub(super) fn get_interp_filter_allowed_mask(
        allow_interp_mask: u16,
        filt_type: DUAL_FILTER_TYPE,
    ) -> u8 {
        ((i32::from(allow_interp_mask) >> filt_type as i32) & 1) as u8
    }

    #[inline]
    pub(super) fn default_interp_filters(assign_filter: InterpFilter) -> FilterPair {
        let f = if assign_filter as i32 == SWITCHABLE as i32 {
            EIGHTTAP_REGULAR
        } else {
            assign_filter
        };
        FilterPair::broadcast(f)
    }

    #[inline]
    pub(super) fn init_rd_stats() -> RD_STATS {
        RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 1,
        }
    }

    #[inline]
    pub(super) fn merge_rd_stats(rd_stats_dst: &mut RD_STATS, rd_stats_src: &RD_STATS) {
        rd_stats_dst.rate =
            if (rd_stats_dst.rate as i64 + rd_stats_src.rate as i64) < i32::MAX as i64 {
                rd_stats_dst.rate + rd_stats_src.rate
            } else {
                i32::MAX
            };
        if rd_stats_dst.zero_rate == 0 && rd_stats_src.zero_rate == 0 {
            rd_stats_dst.zero_rate = 0;
        } else {
            rd_stats_dst.zero_rate = if (rd_stats_dst.zero_rate as i64
                + rd_stats_src.zero_rate as i64)
                < i32::MAX as i64
            {
                rd_stats_dst.zero_rate + rd_stats_src.zero_rate
            } else {
                i32::MAX
            };
        }
        rd_stats_dst.dist =
            if (rd_stats_dst.dist as i128 + rd_stats_src.dist as i128) < i64::MAX as i128 {
                rd_stats_dst.dist + rd_stats_src.dist
            } else {
                i64::MAX
            };
        rd_stats_dst.sse =
            if (rd_stats_dst.sse as i128 + rd_stats_src.sse as i128) < i64::MAX as i128 {
                rd_stats_dst.sse + rd_stats_src.sse
            } else {
                i64::MAX
            };
        rd_stats_dst.skip_txfm &= rd_stats_src.skip_txfm;
    }

    #[derive(Copy, Clone)]
    pub(super) struct StatEntry {
        pub filters: FilterPair,
        pub mv: [MV; 2],
        pub ref_frames: [MV_REFERENCE_FRAME; 2],
        pub comp_type: COMPOUND_TYPE,
        pub compound_idx: i32,
        pub rd: i64,
        pub pred_sse: u32,
    }

    #[derive(Copy, Clone)]
    pub(super) struct MbmiSnapshot {
        pub mode: PREDICTION_MODE,
        pub ref_frame: [MV_REFERENCE_FRAME; 2],
        pub mv: [MV; 2],
        pub comp_type: COMPOUND_TYPE,
        pub compound_idx: i32,
        pub comp_group_idx: i32,
        pub ref_mv_idx: i32,
        pub is_intrabc: bool,
    }

    impl MbmiSnapshot {
        #[inline]
        pub(super) fn is_compound(&self) -> bool {
            i32::from(self.ref_frame[1]) > INTRA_FRAME
        }
    }

    #[derive(Copy, Clone)]
    pub(super) struct SearchConfig {
        pub bsize: BLOCK_SIZE,
        pub num_planes: i32,
        pub rdmult: i32,
        pub assign_filter: InterpFilter,
        pub enable_dual_filter: bool,
        pub need_search: bool,
        pub default_interp_skip_flags: i32,
        pub interp_filter_search_mask: u16,
        pub use_interp_filter: i32,
        pub use_more_sharp_interp: bool,
        pub skip_model_rd_uv: bool,
        pub cb_pred_filter_search: bool,
        pub use_fast_interpolation_filter_search: bool,
        pub adaptive_interp_filter_search: i32,
        pub skip_sharp_interp_filter_search: bool,
        pub sharpness: i32,
        pub frame_number: i32,
        pub mi_row: i32,
        pub mi_col: i32,
        pub above_inter_filters: Option<FilterPair>,
        pub left_inter_filters: Option<FilterPair>,
        pub update_type: FRAME_UPDATE_TYPE,
        pub modelled_rd_min: Option<i64>,
        pub ref_best_rd: i64,
    }

    pub(super) trait InterpSearchBackend {
        fn get_interp_filters(&self) -> FilterPair;
        fn set_interp_filters(&mut self, filters: FilterPair);
        fn switchable_interp_cost(&self, ctx: usize, filter: usize) -> i32;
        fn pred_ctx_switchable(&self, dir: i32) -> i32;
        fn frame_interp_probs(&self, update_type: usize, ctx: usize) -> [i32; 3];
        fn eval_model_rd(
            &mut self,
            bsize: BLOCK_SIZE,
            plane_from: i32,
            plane_to: i32,
            is_skip_build_pred: i32,
        ) -> RD_STATS;
        fn build_inter_predictor_y(&mut self, bsize: BLOCK_SIZE);
        fn swap_dst(&mut self, num_planes: i32);
        fn restore_tmp_dst(&mut self, num_planes: i32);
        fn is_ref_scaled(&self, ref_frame: MV_REFERENCE_FRAME) -> bool;
        fn clamp_mv_umv(&self, mv: MV, plane_idx: usize) -> MV;
        fn get_stat(&self, idx: usize) -> StatEntry;
        fn set_stat(&mut self, idx: usize, entry: StatEntry);
    }

    #[inline]
    pub(super) fn is_interp_filter_good_match(
        st: &StatEntry,
        mi: &MbmiSnapshot,
        skip_level: i32,
    ) -> i32 {
        let is_comp = usize::from(mi.is_compound());
        for i in 0..(1 + is_comp) {
            if st.ref_frames[i] != mi.ref_frame[i] {
                return i32::MAX;
            }
        }
        if skip_level == 1 && is_comp != 0 {
            if st.comp_type != mi.comp_type {
                return i32::MAX;
            }
            if st.compound_idx != mi.compound_idx {
                return i32::MAX;
            }
        }
        let mut mv_diff = 0;
        for i in 0..(1 + is_comp) {
            mv_diff += (i32::from(st.mv[i].row) - i32::from(mi.mv[i].row)).abs()
                + (i32::from(st.mv[i].col) - i32::from(mi.mv[i].col)).abs();
        }
        mv_diff
    }

    #[inline]
    fn find_interp_filter_in_stats<B: InterpSearchBackend>(
        backend: &B,
        mi: &MbmiSnapshot,
        stats_idx: i32,
        skip_level: i32,
    ) -> Option<(i32, StatEntry)> {
        const THR: [[i32; 2]; 2] = [[0, 0], [3, 7]];
        let is_comp = usize::from(mi.is_compound());
        let mut best = i32::MAX;
        let mut match_idx: i32 = -1;
        for j in 0..stats_idx {
            let st = backend.get_stat(j as usize);
            let mv_diff = is_interp_filter_good_match(&st, mi, skip_level);
            if mv_diff == 0 {
                match_idx = j;
                break;
            }
            if mv_diff < best && mv_diff <= THR[(skip_level - 1) as usize][is_comp] {
                best = mv_diff;
                match_idx = j;
            }
        }
        if match_idx != -1 {
            Some((match_idx, backend.get_stat(match_idx as usize)))
        } else {
            None
        }
    }

    #[inline]
    fn get_switchable_rate<B: InterpSearchBackend>(
        backend: &B,
        filters: FilterPair,
        ctx: [i32; 2],
        dual_filter: bool,
    ) -> i32 {
        let filter0 = filters.y_filter as usize;
        let mut inter_filter_cost = backend.switchable_interp_cost(ctx[0] as usize, filter0);
        if dual_filter {
            let filter1 = filters.x_filter as usize;
            inter_filter_cost += backend.switchable_interp_cost(ctx[1] as usize, filter1);
        }
        SWITCHABLE_INTERP_RATE_FACTOR * inter_filter_cost
    }

    use crate::av1::encoder::compound_type::core::rd_cost;

    struct SearchState<'a> {
        rd: &'a mut i64,
        rd_stats_luma: RD_STATS,
        rd_stats: RD_STATS,
        switchable_rate: &'a mut i32,
        recalc_luma_mc_data: i32,
        switchable_ctx: [i32; 2],
    }

    fn interpolation_filter_rd<B: InterpSearchBackend>(
        backend: &mut B,
        cfg: &SearchConfig,
        st: &mut SearchState<'_>,
        filter_idx: i32,
        skip_pred: i32,
    ) -> i64 {
        let mut this_rd_stats_luma = init_rd_stats();
        let mut this_rd_stats = st.rd_stats_luma;
        let last_best = backend.get_interp_filters();
        let trial_filters = FILTER_SETS[filter_idx as usize];
        backend.set_interp_filters(trial_filters);

        let is_sharp = i32::from(trial_filters.x_filter) == MULTITAP_SHARP as i32
            || i32::from(trial_filters.y_filter) == MULTITAP_SHARP as i32;
        let mul: i64 = if is_sharp && cfg.use_more_sharp_interp {
            90
        } else {
            100
        };
        let tmp_rs = get_switchable_rate(
            backend,
            trial_filters,
            st.switchable_ctx,
            cfg.enable_dual_filter,
        );
        let min_rd = rd_cost(cfg.rdmult, tmp_rs, 0);
        if min_rd * mul / 100 > *st.rd {
            backend.set_interp_filters(last_best);
            return 0;
        }

        c_assert!(
            st.rd_stats_luma.rate >= 0 && st.rd_stats.rate >= 0,
            c"(rd_stats_luma->rate >= 0) && (rd_stats->rate >= 0)",
            c"upstream/aom/av1/encoder/interp_search.c",
            191,
            c"interpolation_filter_rd"
        );
        c_assert!(
            st.rd_stats_luma.dist >= 0 && st.rd_stats.dist >= 0,
            c"(rd_stats_luma->dist >= 0) && (rd_stats->dist >= 0)",
            c"upstream/aom/av1/encoder/interp_search.c",
            192,
            c"interpolation_filter_rd"
        );
        c_assert!(
            st.rd_stats_luma.sse >= 0 && st.rd_stats.sse >= 0,
            c"(rd_stats_luma->sse >= 0) && (rd_stats->sse >= 0)",
            c"upstream/aom/av1/encoder/interp_search.c",
            193,
            c"interpolation_filter_rd"
        );
        c_assert!(
            st.rd_stats_luma.skip_txfm == 0 || st.rd_stats_luma.skip_txfm == 1,
            c"(rd_stats_luma->skip_txfm == 0) || (rd_stats_luma->skip_txfm == 1)",
            c"upstream/aom/av1/encoder/interp_search.c",
            194,
            c"interpolation_filter_rd"
        );
        c_assert!(
            st.rd_stats.skip_txfm == 0 || st.rd_stats.skip_txfm == 1,
            c"(rd_stats->skip_txfm == 0) || (rd_stats->skip_txfm == 1)",
            c"upstream/aom/av1/encoder/interp_search.c",
            195,
            c"interpolation_filter_rd"
        );
        c_assert!(
            skip_pred >= 0 && skip_pred <= cfg.default_interp_skip_flags,
            c"(skip_pred >= 0) && (skip_pred <= interp_search_flags->default_interp_skip_flags)",
            c"upstream/aom/av1/encoder/interp_search.c",
            197,
            c"interpolation_filter_rd"
        );

        let tmp_skip_pred = if skip_pred == cfg.default_interp_skip_flags {
            INTERP_SKIP_LUMA_SKIP_CHROMA as i32
        } else {
            skip_pred
        };
        c_assert!(
            !(tmp_skip_pred == INTERP_EVAL_LUMA_SKIP_CHROMA as i32) || cfg.skip_model_rd_uv,
            c"IMPLIES(tmp_skip_pred == INTERP_EVAL_LUMA_SKIP_CHROMA, cpi->sf.interp_sf.skip_model_rd_uv)",
            c"upstream/aom/av1/encoder/interp_search.c",
            211,
            c"interpolation_filter_rd"
        );

        if tmp_skip_pred == INTERP_SKIP_LUMA_SKIP_CHROMA as i32 {
            this_rd_stats = st.rd_stats;
        } else {
            if tmp_skip_pred == INTERP_EVAL_LUMA_EVAL_CHROMA as i32
                || tmp_skip_pred == INTERP_EVAL_LUMA_SKIP_CHROMA as i32
            {
                let eval = backend.eval_model_rd(cfg.bsize, AOM_PLANE_Y, AOM_PLANE_Y, 0);
                merge_rd_stats(&mut this_rd_stats_luma, &eval);
                this_rd_stats = this_rd_stats_luma;
            }
            if tmp_skip_pred == INTERP_EVAL_LUMA_EVAL_CHROMA as i32
                || tmp_skip_pred == INTERP_SKIP_LUMA_EVAL_CHROMA as i32
            {
                for plane in 1..cfg.num_planes {
                    let tmp_rd =
                        rd_cost(cfg.rdmult, tmp_rs + this_rd_stats.rate, this_rd_stats.dist);
                    if tmp_rd * mul / 100 >= *st.rd {
                        backend.set_interp_filters(last_best);
                        return 0;
                    }
                    let eval = backend.eval_model_rd(cfg.bsize, plane, plane, 0);
                    merge_rd_stats(&mut this_rd_stats, &eval);
                }
            }
        }

        let tmp_rd = rd_cost(cfg.rdmult, tmp_rs + this_rd_stats.rate, this_rd_stats.dist);
        if tmp_rd * mul / 100 < *st.rd {
            *st.rd = tmp_rd;
            *st.switchable_rate = tmp_rs;
            if skip_pred != cfg.default_interp_skip_flags {
                if skip_pred == INTERP_EVAL_LUMA_EVAL_CHROMA as i32 {
                    st.rd_stats_luma = this_rd_stats_luma;
                    st.rd_stats = this_rd_stats;
                    st.recalc_luma_mc_data = 0;
                } else if skip_pred == INTERP_SKIP_LUMA_EVAL_CHROMA as i32 {
                    st.rd_stats = this_rd_stats;
                    st.recalc_luma_mc_data ^= 1;
                }
                backend.swap_dst(cfg.num_planes);
            }
            return 1;
        }
        backend.set_interp_filters(last_best);
        0
    }

    pub(super) fn is_pred_filter_search_allowed(
        cfg: &SearchConfig,
    ) -> (INTERP_PRED_TYPE, FilterPair, FilterPair) {
        let bsl = i32::from(mi_size_wide_log2[cfg.bsize as usize]);
        let invalid = FilterPair::broadcast(INTERP_INVALID);
        let af = cfg.above_inter_filters.unwrap_or(invalid);
        let lf = cfg.left_inter_filters.unwrap_or(invalid);
        let is_horiz_eq = if i32::from(af.x_filter) != INTERP_INVALID as i32 {
            i32::from(af.x_filter == lf.x_filter)
        } else {
            0
        };
        let is_vert_eq = if i32::from(af.y_filter) != INTERP_INVALID as i32 {
            i32::from(af.y_filter == lf.y_filter)
        } else {
            0
        };
        let pred_filter_type = ((is_vert_eq << 1) + is_horiz_eq) as INTERP_PRED_TYPE;
        let mut pred_filter_enable = if cfg.cb_pred_filter_search {
            (((cfg.mi_row + cfg.mi_col) >> bsl) + get_chessboard_index(cfg.frame_number)) & 0x1
        } else {
            0
        };
        pred_filter_enable &= i32::from(is_horiz_eq != 0 || is_vert_eq != 0);
        (
            (pred_filter_enable * pred_filter_type as i32) as INTERP_PRED_TYPE,
            af,
            lf,
        )
    }

    fn find_best_interp_rd_facade<B: InterpSearchBackend>(
        backend: &mut B,
        cfg: &SearchConfig,
        st: &mut SearchState<'_>,
        skip_pred: i32,
        allow_interp_mask: u16,
        is_w4_or_h4: bool,
    ) -> DUAL_FILTER_TYPE {
        let mut best_filt_type = REG_REG as DUAL_FILTER_TYPE;
        if allow_interp_mask == 0 {
            return best_filt_type;
        }
        let mut tmp_skip_pred = if is_w4_or_h4 {
            cfg.default_interp_skip_flags
        } else {
            skip_pred
        };
        for filt_type in (REG_REG as i32..=SHARP_SHARP as i32).rev() {
            if get_interp_filter_allowed_mask(allow_interp_mask, filt_type as DUAL_FILTER_TYPE) != 0
                && interpolation_filter_rd(backend, cfg, st, filt_type, tmp_skip_pred) != 0
            {
                best_filt_type = filt_type as DUAL_FILTER_TYPE;
            }
            tmp_skip_pred = skip_pred;
        }
        best_filt_type
    }

    fn pred_dual_interp_filter_rd<B: InterpSearchBackend>(
        backend: &mut B,
        cfg: &SearchConfig,
        st: &mut SearchState<'_>,
        skip_pred: i32,
        pred_filt_type: INTERP_PRED_TYPE,
        af: FilterPair,
    ) {
        c_assert!(
            pred_filt_type as i32 > INTERP_HORZ_NEQ_VERT_NEQ as i32,
            c"pred_filt_type > INTERP_HORZ_NEQ_VERT_NEQ",
            c"upstream/aom/av1/encoder/interp_search.c",
            355,
            c"pred_dual_interp_filter_rd"
        );
        c_assert!(
            (pred_filt_type as i32) < INTERP_PRED_TYPE_ALL as i32,
            c"pred_filt_type < INTERP_PRED_TYPE_ALL",
            c"upstream/aom/av1/encoder/interp_search.c",
            356,
            c"pred_dual_interp_filter_rd"
        );
        let mut allowed_interp_mask: u16 = 0;
        if pred_filt_type as i32 == INTERP_HORZ_EQ_VERT_NEQ as i32 {
            allowed_interp_mask = AV1_INTERP_DUAL_FILT_MASK[(pred_filt_type as i32 - 1) as usize]
                [af.x_filter as usize];
        } else if pred_filt_type as i32 == INTERP_HORZ_NEQ_VERT_EQ as i32 {
            allowed_interp_mask = AV1_INTERP_DUAL_FILT_MASK[(pred_filt_type as i32 - 1) as usize]
                [af.y_filter as usize];
        } else {
            let filt_type =
                i32::from(af.x_filter) + i32::from(af.y_filter) * SWITCHABLE_FILTERS as i32;
            set_interp_filter_allowed_mask(&mut allowed_interp_mask, filt_type as DUAL_FILTER_TYPE);
        }
        reset_interp_filter_allowed_mask(&mut allowed_interp_mask, REG_REG as DUAL_FILTER_TYPE);
        find_best_interp_rd_facade(backend, cfg, st, skip_pred, allowed_interp_mask, false);
    }

    fn fast_dual_interp_filter_rd<B: InterpSearchBackend>(
        backend: &mut B,
        cfg: &SearchConfig,
        mi: &MbmiSnapshot,
        st: &mut SearchState<'_>,
        skip_hor: i32,
        skip_ver: i32,
    ) {
        let (pred_filter_type, af, _) = if have_newmv_in_inter_mode(mi.mode) == 0 {
            is_pred_filter_search_allowed(cfg)
        } else {
            let inv = FilterPair::broadcast(INTERP_INVALID);
            (INTERP_HORZ_NEQ_VERT_NEQ as INTERP_PRED_TYPE, inv, inv)
        };
        if pred_filter_type != 0 {
            pred_dual_interp_filter_rd(backend, cfg, st, skip_hor & skip_ver, pred_filter_type, af);
        } else {
            let bw = i32::from(block_size_wide[cfg.bsize as usize]);
            let bh = i32::from(block_size_high[cfg.bsize as usize]);
            let mut best_dual_mode = 0;
            let mut skip_pred = if bw <= 4 {
                cfg.default_interp_skip_flags
            } else {
                skip_hor
            };
            for i in (1..SWITCHABLE_FILTERS as i32).rev() {
                if interpolation_filter_rd(backend, cfg, st, i, skip_pred) != 0 {
                    best_dual_mode = i;
                }
                skip_pred = skip_hor;
            }
            skip_pred = if bh <= 4 {
                cfg.default_interp_skip_flags
            } else {
                skip_ver
            };
            let mut i = best_dual_mode + SWITCHABLE_FILTERS as i32 * 2;
            while i >= best_dual_mode + SWITCHABLE_FILTERS as i32 {
                interpolation_filter_rd(backend, cfg, st, i, skip_pred);
                skip_pred = skip_ver;
                i -= SWITCHABLE_FILTERS as i32;
            }
        }
    }

    fn find_best_non_dual_interp_filter<B: InterpSearchBackend>(
        backend: &mut B,
        cfg: &SearchConfig,
        st: &mut SearchState<'_>,
        skip_ver: i32,
        skip_hor: i32,
    ) {
        let mut interp_filter_search_mask = cfg.interp_filter_search_mask;
        if cfg.adaptive_interp_filter_search == 2 {
            let ctx0 = backend.pred_ctx_switchable(0) as usize;
            let ctx1 = backend.pred_ctx_switchable(1) as usize;
            let p0 = backend.frame_interp_probs(cfg.update_type as usize, ctx0);
            let p1 = backend.frame_interp_probs(cfg.update_type as usize, ctx1);
            const THR: [i32; 7] = [0, 8, 8, 8, 8, 0, 8];
            let thresh = THR[cfg.update_type as usize];
            for i in 0..SWITCHABLE_FILTERS as usize {
                c_assert!(
                    p0[i] == p1[i],
                    c"switchable_interp_p0[i] == switchable_interp_p1[i]",
                    c"upstream/aom/av1/encoder/interp_search.c",
                    479,
                    c"find_best_non_dual_interp_filter"
                );
                let filt_type =
                    (i as i32 + SWITCHABLE_FILTERS as i32 * i as i32) as DUAL_FILTER_TYPE;
                if p0[i] < thresh && p1[i] < thresh {
                    reset_interp_filter_allowed_mask(&mut interp_filter_search_mask, filt_type);
                }
                if cfg.sharpness == 3 && i as i32 == EIGHTTAP_SMOOTH as i32 {
                    reset_interp_filter_allowed_mask(&mut interp_filter_search_mask, filt_type);
                }
            }
        }

        c_assert!(
            backend.get_interp_filters() == FILTER_SETS[0],
            c"x->e_mbd.mi[0]->interp_filters.as_int == filter_sets[0].as_int",
            c"upstream/aom/av1/encoder/interp_search.c",
            495,
            c"find_best_non_dual_interp_filter"
        );

        if (skip_hor & skip_ver) != cfg.default_interp_skip_flags {
            let (pred_filter_type, af, _) = is_pred_filter_search_allowed(cfg);
            if pred_filter_type != 0 {
                c_assert!(
                    i32::from(af.x_filter) != INTERP_INVALID as i32,
                    c"af.as_filters.x_filter != INTERP_INVALID",
                    c"upstream/aom/av1/encoder/interp_search.c",
                    503,
                    c"find_best_non_dual_interp_filter"
                );
                let filter_idx = SWITCHABLE as i32 * i32::from(af.x_filter);
                c_assert!(
                    FILTER_SETS[filter_idx as usize].x_filter
                        == FILTER_SETS[filter_idx as usize].y_filter,
                    c"filter_sets[filter_idx].as_filters.x_filter == filter_sets[filter_idx].as_filters.y_filter",
                    c"upstream/aom/av1/encoder/interp_search.c",
                    507,
                    c"find_best_non_dual_interp_filter"
                );
                if cfg.adaptive_interp_filter_search != 0
                    && get_interp_filter_allowed_mask(
                        interp_filter_search_mask,
                        filter_idx as DUAL_FILTER_TYPE,
                    ) == 0
                {
                    return;
                }
                if filter_idx != 0 {
                    interpolation_filter_rd(backend, cfg, st, filter_idx, skip_hor & skip_ver);
                }
                return;
            }
        }

        if cfg.bsize == BLOCK_4X4
            || (i32::from(block_size_wide[cfg.bsize as usize]) == 4
                && skip_ver == cfg.default_interp_skip_flags)
            || (i32::from(block_size_high[cfg.bsize as usize]) == 4
                && skip_hor == cfg.default_interp_skip_flags)
        {
            let skip_pred = skip_hor & skip_ver;
            let mut allowed_interp_mask: u16 = 0;
            set_interp_filter_allowed_mask(
                &mut allowed_interp_mask,
                SHARP_SHARP as DUAL_FILTER_TYPE,
            );
            set_interp_filter_allowed_mask(
                &mut allowed_interp_mask,
                SMOOTH_SMOOTH as DUAL_FILTER_TYPE,
            );
            if cfg.adaptive_interp_filter_search != 0 {
                allowed_interp_mask &= interp_filter_search_mask;
            }
            find_best_interp_rd_facade(backend, cfg, st, skip_pred, allowed_interp_mask, true);
        } else {
            let skip_pred = skip_hor & skip_ver;
            let step = SWITCHABLE_FILTERS as i32 + 1;
            let mut i = step;
            while i < SWITCHABLE_FILTERS as i32 * SWITCHABLE_FILTERS as i32 {
                c_assert!(
                    FILTER_SETS[i as usize].x_filter == FILTER_SETS[i as usize].y_filter,
                    c"filter_sets[i].as_filters.x_filter == filter_sets[i].as_filters.y_filter",
                    c"upstream/aom/av1/encoder/interp_search.c",
                    556,
                    c"find_best_non_dual_interp_filter"
                );
                if !(cfg.adaptive_interp_filter_search != 0
                    && get_interp_filter_allowed_mask(
                        interp_filter_search_mask,
                        i as DUAL_FILTER_TYPE,
                    ) == 0)
                {
                    interpolation_filter_rd(backend, cfg, st, i, skip_pred);
                    if cfg.skip_sharp_interp_filter_search
                        && skip_pred != cfg.default_interp_skip_flags
                        && backend.get_interp_filters() == FILTER_SETS[SMOOTH_SMOOTH as usize]
                    {
                        break;
                    }
                }
                i += step;
            }
        }
    }

    pub(super) fn calc_interp_skip_pred_flag<B: InterpSearchBackend>(
        backend: &B,
        cfg: &SearchConfig,
        mi: &MbmiSnapshot,
    ) -> (i32, i32) {
        let is_compound = mi.is_compound();
        c_assert!(
            !mi.is_intrabc,
            c"is_intrabc_block(mbmi) == 0",
            c"upstream/aom/av1/encoder/interp_search.c",
            586,
            c"calc_interp_skip_pred_flag"
        );
        let mut skip_hor = cfg.default_interp_skip_flags;
        let mut skip_ver = cfg.default_interp_skip_flags;
        let plane_limit = (cfg.num_planes - 1).max(1) as usize;
        for ref_0 in 0..(1 + usize::from(is_compound)) {
            if backend.is_ref_scaled(mi.ref_frame[ref_0]) {
                skip_hor = 0;
                skip_ver = 0;
                break;
            }
            let mv = mi.mv[ref_0];
            let mut skip_hor_plane = 0;
            let mut skip_ver_plane = 0;
            for plane_idx in 0..plane_limit {
                let mv_q4 = backend.clamp_mv_umv(mv, plane_idx);
                let sub_x = (i32::from(mv_q4.col) & SUBPEL_MASK) << SCALE_EXTRA_BITS;
                let sub_y = (i32::from(mv_q4.row) & SUBPEL_MASK) << SCALE_EXTRA_BITS;
                skip_hor_plane |= i32::from(sub_x == 0) << plane_idx;
                skip_ver_plane |= i32::from(sub_y == 0) << plane_idx;
            }
            skip_hor &= skip_hor_plane;
            skip_ver &= skip_ver_plane;
            c_assert!(
                skip_hor != 2,
                c"*skip_hor != 2",
                c"upstream/aom/av1/encoder/interp_search.c",
                614,
                c"calc_interp_skip_pred_flag"
            );
            c_assert!(
                skip_ver != 2,
                c"*skip_ver != 2",
                c"upstream/aom/av1/encoder/interp_search.c",
                615,
                c"calc_interp_skip_pred_flag"
            );
        }
        if is_compound && mi.compound_idx == 1 && u32::from(mi.comp_type) == COMPOUND_DIFFWTD {
            c_assert!(
                mi.comp_group_idx == 1,
                c"mbmi->comp_group_idx == 1",
                c"upstream/aom/av1/encoder/interp_search.c",
                625,
                c"calc_interp_skip_pred_flag"
            );
            if skip_hor == 0 && skip_ver == 1 {
                skip_ver = 0;
            }
        }
        if cfg.skip_model_rd_uv && cfg.num_planes > 1 {
            skip_hor |= INTERP_EVAL_LUMA_SKIP_CHROMA as i32;
            skip_ver |= INTERP_EVAL_LUMA_SKIP_CHROMA as i32;
        }
        (skip_hor, skip_ver)
    }

    pub(super) struct SearchOutcome {
        pub ret: i64,
        pub pred_sse: u32,
        pub recalc_luma_mc_data: Option<i32>,
        pub new_stats_idx: i32,
    }

    pub(super) fn interpolation_filter_search<B: InterpSearchBackend>(
        backend: &mut B,
        cfg: &SearchConfig,
        mi: &MbmiSnapshot,
        rd: &mut i64,
        switchable_rate: &mut i32,
        skip_build_pred: &mut i32,
        stats_idx: i32,
    ) -> SearchOutcome {
        let match_found = if cfg.use_interp_filter != 0 && cfg.need_search {
            find_interp_filter_in_stats(backend, mi, stats_idx, cfg.use_interp_filter)
        } else {
            None
        };
        if let Some((_match_idx, entry)) = match_found {
            backend.set_interp_filters(entry.filters);
            *rd = entry.rd;
            *skip_build_pred = INTERP_EVAL_LUMA_EVAL_CHROMA as i32;
            return SearchOutcome {
                ret: 0,
                pred_sse: entry.pred_sse,
                recalc_luma_mc_data: None,
                new_stats_idx: stats_idx,
            };
        }

        backend.set_interp_filters(default_interp_filters(cfg.assign_filter));

        let switchable_ctx = [
            backend.pred_ctx_switchable(0),
            backend.pred_ctx_switchable(1),
        ];
        *switchable_rate = get_switchable_rate(
            backend,
            backend.get_interp_filters(),
            switchable_ctx,
            cfg.enable_dual_filter,
        );

        let mut rd_stats_luma = init_rd_stats();
        let mut rd_stats = init_rd_stats();
        let eval_y = backend.eval_model_rd(cfg.bsize, AOM_PLANE_Y, AOM_PLANE_Y, *skip_build_pred);
        merge_rd_stats(&mut rd_stats_luma, &eval_y);
        if cfg.num_planes > 1 && !cfg.skip_model_rd_uv {
            let eval_uv =
                backend.eval_model_rd(cfg.bsize, AOM_PLANE_U, AOM_PLANE_V, *skip_build_pred);
            merge_rd_stats(&mut rd_stats, &eval_uv);
        }
        *skip_build_pred = if cfg.num_planes > 1 && cfg.skip_model_rd_uv {
            INTERP_SKIP_LUMA_EVAL_CHROMA as i32
        } else {
            INTERP_SKIP_LUMA_SKIP_CHROMA as i32
        };
        merge_rd_stats(&mut rd_stats, &rd_stats_luma);
        c_assert!(
            rd_stats.rate >= 0,
            c"rd_stats.rate >= 0",
            c"upstream/aom/av1/encoder/interp_search.c",
            737,
            c"av1_interpolation_filter_search"
        );
        *rd = rd_cost(cfg.rdmult, *switchable_rate + rd_stats.rate, rd_stats.dist);
        let initial_pred_sse = (rd_stats_luma.sse >> 4) as u32;

        if cfg.assign_filter as i32 != SWITCHABLE as i32 {
            return SearchOutcome {
                ret: 0,
                pred_sse: initial_pred_sse,
                recalc_luma_mc_data: None,
                new_stats_idx: stats_idx,
            };
        }
        if !cfg.need_search {
            let filters = FilterPair::broadcast(EIGHTTAP_REGULAR);
            c_assert!(
                backend.get_interp_filters() == filters,
                c"mbmi->interp_filters.as_int == filters.as_int",
                c"upstream/aom/av1/encoder/interp_search.c",
                747,
                c"av1_interpolation_filter_search"
            );
            return SearchOutcome {
                ret: 0,
                pred_sse: initial_pred_sse,
                recalc_luma_mc_data: None,
                new_stats_idx: stats_idx,
            };
        }
        if let Some(mrd) = cfg.modelled_rd_min {
            if (*rd >> 1) > mrd && cfg.ref_best_rd < i64::MAX {
                return SearchOutcome {
                    ret: i64::MAX,
                    pred_sse: initial_pred_sse,
                    recalc_luma_mc_data: None,
                    new_stats_idx: stats_idx,
                };
            }
        }

        let (skip_hor, skip_ver) = calc_interp_skip_pred_flag(backend, cfg, mi);
        backend.restore_tmp_dst(cfg.num_planes);
        let mut st = SearchState {
            rd,
            rd_stats_luma,
            rd_stats,
            switchable_rate,
            recalc_luma_mc_data: 0,
            switchable_ctx,
        };
        if cfg.enable_dual_filter {
            if cfg.use_fast_interpolation_filter_search {
                fast_dual_interp_filter_rd(backend, cfg, mi, &mut st, skip_hor, skip_ver);
            } else {
                let mut allowed_interp_mask = ALLOW_ALL_INTERP_FILT_MASK as u16;
                reset_interp_filter_allowed_mask(
                    &mut allowed_interp_mask,
                    REG_REG as DUAL_FILTER_TYPE,
                );
                find_best_interp_rd_facade(
                    backend,
                    cfg,
                    &mut st,
                    skip_hor & skip_ver,
                    allowed_interp_mask,
                    false,
                );
            }
        } else {
            find_best_non_dual_interp_filter(backend, cfg, &mut st, skip_ver, skip_hor);
        }
        backend.swap_dst(cfg.num_planes);
        if st.recalc_luma_mc_data == 1 {
            c_assert!(
                skip_hor == 1 || skip_ver == 1,
                c"(skip_hor == 1) || (skip_ver == 1)",
                c"upstream/aom/av1/encoder/interp_search.c",
                809,
                c"av1_interpolation_filter_search"
            );
            backend.build_inter_predictor_y(cfg.bsize);
        }
        let final_pred_sse = (st.rd_stats_luma.sse >> 4) as u32;
        let new_stats_idx = if cfg.use_interp_filter != 0 && stats_idx < MAX_INTERP_FILTER_STATS {
            backend.set_stat(
                stats_idx as usize,
                StatEntry {
                    filters: backend.get_interp_filters(),
                    mv: mi.mv,
                    ref_frames: mi.ref_frame,
                    comp_type: mi.comp_type,
                    compound_idx: mi.compound_idx,
                    rd: *st.rd,
                    pred_sse: final_pred_sse,
                },
            );
            stats_idx + 1
        } else {
            stats_idx
        };
        SearchOutcome {
            ret: 0,
            pred_sse: final_pred_sse,
            recalc_luma_mc_data: Some(st.recalc_luma_mc_data),
            new_stats_idx,
        }
    }

    #[inline]
    pub(super) fn compound_ref_modes(mode: PREDICTION_MODE) -> (usize, usize) {
        (
            compound_ref0_mode(mode) as usize,
            compound_ref1_mode(mode) as usize,
        )
    }
}

#[inline]
fn filters_from_union(f: int_interpfilters) -> core::FilterPair {
    // SAFETY: `int_interpfilters` is a plain POD union of `u32` and `InterpFilters { y_filter: u16, x_filter: u16 }`.
    let af = unsafe { f.as_filters };
    core::FilterPair {
        y_filter: af.y_filter,
        x_filter: af.x_filter,
    }
}

#[inline]
fn filters_to_union(p: core::FilterPair) -> int_interpfilters {
    int_interpfilters {
        as_filters: InterpFilters {
            y_filter: p.y_filter,
            x_filter: p.x_filter,
        },
    }
}

mod env {
    use ::core::marker::PhantomData;

    use super::*;

    pub(super) struct RawInterpBackend<'a> {
        x: *mut MACROBLOCK,
        cpi: *const AV1_COMP,
        bsize: BLOCK_SIZE,
        orig_dst: *const BUFFER_SET,
        dst_bufs: [*const BUFFER_SET; 2],
        stats: &'a mut [INTERPOLATION_FILTER_STATS; 128],
        use_simple_rd_model: bool,
        _marker: PhantomData<&'a mut MACROBLOCK>,
    }

    impl<'a> RawInterpBackend<'a> {
        // SAFETY: caller guarantees `x`, `cpi`, `tmp_dst`, `orig_dst`, and
        // `stats` are valid for `'a` and sized for `bsize`, `x` and `stats`
        // are exclusively mutable, and `cpi`'s read-only fields (`common`,
        // `sf`, `ppi`, `oxcf`, `interp_search_flags`, `gf_frame_index`) do not
        // alias `x`.
        #[inline]
        pub(super) unsafe fn new(
            x: *mut MACROBLOCK,
            cpi: *const AV1_COMP,
            bsize: BLOCK_SIZE,
            tmp_dst: *const BUFFER_SET,
            orig_dst: *const BUFFER_SET,
            stats: &'a mut [INTERPOLATION_FILTER_STATS; 128],
            use_simple_rd_model: bool,
        ) -> Self {
            assert!(
                !x.is_null() && !cpi.is_null() && !tmp_dst.is_null() && !orig_dst.is_null(),
                "RawInterpBackend: null pointer"
            );
            assert!(
                (bsize as usize) < BLOCK_SIZES_ALL as usize,
                "RawInterpBackend: bsize OOB"
            );
            let dst_bufs = [tmp_dst, orig_dst];
            Self {
                x,
                cpi,
                bsize,
                orig_dst,
                dst_bufs,
                stats,
                use_simple_rd_model,
                _marker: PhantomData,
            }
        }
    }

    impl core::InterpSearchBackend for RawInterpBackend<'_> {
        #[inline]
        fn get_interp_filters(&self) -> core::FilterPair {
            // SAFETY: `self.x` has an initialized `e_mbd.mi[0]` pointing to a live `MB_MODE_INFO`.
            let f = unsafe { *(&raw const (**(*(&raw const (*self.x).e_mbd.mi))).interp_filters) };
            filters_from_union(f)
        }

        #[inline]
        fn set_interp_filters(&mut self, filters: core::FilterPair) {
            let u = filters_to_union(filters);
            // SAFETY: `self.x` has an exclusively-mutable `e_mbd.mi[0]->interp_filters`.
            unsafe { *(&raw mut (**(*(&raw const (*self.x).e_mbd.mi))).interp_filters) = u };
        }

        #[inline]
        fn switchable_interp_cost(&self, ctx: usize, filter: usize) -> i32 {
            assert!(ctx < 16 && filter < 3, "switchable_interp_cost index OOB");
            // SAFETY: `ctx < 16` and `filter < 3` are checked above; `self.x->mode_costs` is valid.
            unsafe { *(&raw const (*self.x).mode_costs.switchable_interp_costs[ctx][filter]) }
        }

        #[inline]
        fn pred_ctx_switchable(&self, dir: i32) -> i32 {
            assert!(dir == 0 || dir == 1, "pred_ctx_switchable dir OOB");
            // SAFETY: `dir` is 0 or 1 and `self.x->e_mbd` is a valid `MACROBLOCKD`.
            unsafe { av1_get_pred_context_switchable_interp(&raw const (*self.x).e_mbd, dir) }
        }

        #[inline]
        fn frame_interp_probs(&self, update_type: usize, ctx: usize) -> [i32; 3] {
            assert!(update_type < 7 && ctx < 16, "frame_interp_probs index OOB");
            // SAFETY: `update_type < 7` and `ctx < 16` are checked above; `self.cpi->ppi` is valid.
            unsafe {
                let p = *(&raw const (*self.cpi).ppi);
                *(&raw const (*p).frame_probs.switchable_interp_probs[update_type][ctx])
            }
        }

        #[inline]
        fn eval_model_rd(
            &mut self,
            bsize: BLOCK_SIZE,
            plane_from: i32,
            plane_to: i32,
            is_skip_build_pred: i32,
        ) -> RD_STATS {
            assert!(
                bsize == self.bsize
                    && (0..MAX_MB_PLANE).contains(&plane_from)
                    && (plane_from..MAX_MB_PLANE).contains(&plane_to),
                "eval_model_rd args OOB"
            );
            let mut t = core::init_rd_stats();
            let idx = if self.use_simple_rd_model {
                MODELRD_LEGACY as usize
            } else {
                MODELRD_TYPE_INTERP_FILTER as usize
            };
            let mf = model_rd_sb_fn[idx].expect("non-null");
            let (pf, pt, bs) = (plane_from, plane_to, bsize);
            let (n32, n64) = (::core::ptr::null_mut(), ::core::ptr::null_mut());
            let (rt, dt) = (&raw mut t.rate, &raw mut t.dist);
            let (sk, ss) = (&raw mut t.skip_txfm, &raw mut t.sse);
            // SAFETY: `bsize == self.bsize` and `0 <= plane_from <= plane_to < MAX_MB_PLANE`
            // are checked above; both plane bounds are checked against `av1_num_planes(cm)`
            // below before touching plane buffers; `self.cpi`, `self.x`, and `self.orig_dst`
            // are valid for `self.bsize` per `new`.
            unsafe {
                let (cm, xd) = (&raw const (*self.cpi).common, &raw mut (*self.x).e_mbd);
                let np = av1_num_planes(cm);
                assert!(
                    pf < np && pt < np,
                    "eval_model_rd plane exceeds av1_num_planes"
                );
                let (r, c) = (*(&raw const (*xd).mi_row), *(&raw const (*xd).mi_col));
                if is_skip_build_pred == 0 {
                    av1_enc_build_inter_predictor(cm, xd, r, c, self.orig_dst, bs, pf, pt);
                }
                mf(
                    self.cpi, bs, self.x, xd, pf, pt, rt, dt, sk, ss, n32, n64, n64,
                );
            }
            t
        }

        #[inline]
        fn build_inter_predictor_y(&mut self, bsize: BLOCK_SIZE) {
            assert!(bsize == self.bsize, "bsize mismatch");
            let y = AOM_PLANE_Y;
            // SAFETY: `bsize == self.bsize` checked above; `self.cpi`, `self.x->e_mbd`, and `self.orig_dst` are valid for `self.bsize` per `new`.
            unsafe {
                let (cm, xd) = (&raw const (*self.cpi).common, &raw mut (*self.x).e_mbd);
                let (r, c) = (*(&raw const (*xd).mi_row), *(&raw const (*xd).mi_col));
                av1_enc_build_inter_predictor(cm, xd, r, c, self.orig_dst, bsize, y, y);
            }
        }

        #[inline]
        fn swap_dst(&mut self, num_planes: i32) {
            assert!((0..=MAX_MB_PLANE).contains(&num_planes), "num_planes OOB");
            let p = self.dst_bufs.as_mut_ptr();
            // SAFETY: `num_planes` is in `0..=MAX_MB_PLANE`; `self.x->e_mbd` and `self.dst_bufs` are valid.
            unsafe { swap_dst_buf(&raw mut (*self.x).e_mbd, p, num_planes) };
        }

        #[inline]
        fn restore_tmp_dst(&mut self, num_planes: i32) {
            assert!((0..=MAX_MB_PLANE).contains(&num_planes), "num_planes OOB");
            // SAFETY: `num_planes` is in `0..=MAX_MB_PLANE`; `self.x->e_mbd` and `self.dst_bufs[0]` are valid.
            unsafe { restore_dst_buf(&raw mut (*self.x).e_mbd, *self.dst_bufs[0], num_planes) };
        }

        #[inline]
        fn is_ref_scaled(&self, ref_frame: MV_REFERENCE_FRAME) -> bool {
            assert!(
                (LAST_FRAME..=ALTREF_FRAME).contains(&(ref_frame as i32)),
                "ref_frame OOB"
            );
            // SAFETY: `ref_frame` is checked to be in `LAST_FRAME..=ALTREF_FRAME`
            // (excluding `INTRA_FRAME`), `self.cpi->common` is valid per `new`,
            // and the returned `scale_factors` pointer is asserted non-null before deref.
            unsafe {
                let sf = get_ref_scale_factors_const(&raw const (*self.cpi).common, ref_frame);
                assert!(!sf.is_null(), "is_ref_scaled: null scale factors");
                av1_is_scaled(sf) != 0
            }
        }

        #[inline]
        fn clamp_mv_umv(&self, mv: MV, plane_idx: usize) -> MV {
            assert!(plane_idx < MAX_MB_PLANE as usize, "plane_idx OOB");
            // SAFETY: `plane_idx < MAX_MB_PLANE` is checked above; `self.x->e_mbd` is valid.
            unsafe {
                let xd = &raw const (*self.x).e_mbd;
                let pd = &*(&raw const (*xd).plane[plane_idx]);
                let (w, h) = (i32::from(pd.width), i32::from(pd.height));
                clamp_mv_to_umv_border_sb(xd, &mv, w, h, pd.subsampling_x, pd.subsampling_y)
            }
        }

        #[inline]
        fn get_stat(&self, idx: usize) -> core::StatEntry {
            let st = self.stats[idx];
            // SAFETY: `int_mv` is a plain POD union of `u32` and `MV { row: i16, col: i16 }`.
            let mv = unsafe { [st.mv[0].as_mv, st.mv[1].as_mv] };
            core::StatEntry {
                filters: filters_from_union(st.filters),
                mv,
                ref_frames: st.ref_frames,
                comp_type: st.comp_type,
                compound_idx: st.compound_idx,
                rd: st.rd,
                pred_sse: st.pred_sse,
            }
        }

        #[inline]
        fn set_stat(&mut self, idx: usize, entry: core::StatEntry) {
            self.stats[idx] = INTERPOLATION_FILTER_STATS {
                filters: filters_to_union(entry.filters),
                mv: [int_mv { as_mv: entry.mv[0] }, int_mv { as_mv: entry.mv[1] }],
                ref_frames: entry.ref_frames,
                comp_type: entry.comp_type,
                compound_idx: entry.compound_idx,
                rd: entry.rd,
                pred_sse: entry.pred_sse,
            };
        }
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn build_search_config(
    bsize: BLOCK_SIZE,
    ints: [i32; 6],
    assign_filter: InterpFilter,
    bools: [bool; 2],
    flags: &InterpSearchFlags,
    isf: &INTERP_FILTER_SPEED_FEATURES,
    nbrs: [Option<core::FilterPair>; 2],
    update_type: FRAME_UPDATE_TYPE,
    modelled_rd_min: Option<i64>,
    ref_best_rd: i64,
) -> core::SearchConfig {
    let [num_planes, rdmult, sharpness, frame_number, mi_row, mi_col] = ints;
    let [enable_dual_filter, need_search] = bools;
    core::SearchConfig {
        bsize,
        num_planes,
        rdmult,
        assign_filter,
        enable_dual_filter,
        need_search,
        default_interp_skip_flags: flags.default_interp_skip_flags,
        interp_filter_search_mask: flags.interp_filter_search_mask,
        use_interp_filter: isf.use_interp_filter,
        use_more_sharp_interp: isf.use_more_sharp_interp != 0,
        skip_model_rd_uv: isf.skip_model_rd_uv != 0,
        cb_pred_filter_search: isf.cb_pred_filter_search != 0,
        use_fast_interpolation_filter_search: isf.use_fast_interpolation_filter_search != 0,
        adaptive_interp_filter_search: isf.adaptive_interp_filter_search,
        skip_sharp_interp_filter_search: isf.skip_sharp_interp_filter_search != 0,
        sharpness,
        frame_number,
        mi_row,
        mi_col,
        above_inter_filters: nbrs[0],
        left_inter_filters: nbrs[1],
        update_type,
        modelled_rd_min,
        ref_best_rd,
    }
}

#[inline]
fn mbmi_snapshot(mbmi: &MB_MODE_INFO, mv: [MV; 2]) -> core::MbmiSnapshot {
    core::MbmiSnapshot {
        mode: mbmi.mode,
        ref_frame: mbmi.ref_frame,
        mv,
        comp_type: mbmi.interinter_comp.type_0,
        compound_idx: i32::from(mbmi.compound_idx()),
        comp_group_idx: i32::from(mbmi.comp_group_idx()),
        ref_mv_idx: i32::from(mbmi.ref_mv_idx()),
        is_intrabc: mbmi.use_intrabc() != 0,
    }
}

#[inline]
fn neighbor_inter_filters(mbmi: Option<&MB_MODE_INFO>) -> Option<core::FilterPair> {
    let m = mbmi?;
    (m.use_intrabc() != 0 || i32::from(m.ref_frame[0]) > INTRA_FRAME)
        .then(|| filters_from_union(m.interp_filters))
}

// SAFETY: caller guarantees `x`, `cpi`, `tmp_dst`, `orig_dst`, `rd`,
// `switchable_rate`, `skip_build_pred`, and `args` point to valid encoder
// structures for the current inter-mode search, with `x`, `rd`, `switchable_rate`,
// `skip_build_pred`, and `args` exclusively accessible on the calling worker thread.
pub unsafe extern "C-unwind" fn av1_interpolation_filter_search(
    x: *mut MACROBLOCK,
    cpi: *const AV1_COMP,
    _tile_data: *const TileDataEnc,
    bsize: BLOCK_SIZE,
    tmp_dst: *const BUFFER_SET,
    orig_dst: *const BUFFER_SET,
    rd: *mut i64,
    switchable_rate: *mut i32,
    skip_build_pred: *mut i32,
    args: *mut HandleInterModeArgs,
    ref_best_rd: i64,
) -> i64 {
    let (cm, xd) = (&raw const (*cpi).common, &raw mut (*x).e_mbd);
    let mbmi = *(*(&raw const (*xd).mi));
    let mv = [
        (*(&raw const (*mbmi).mv[0])).as_mv,
        (*(&raw const (*mbmi).mv[1])).as_mv,
    ];
    let mi = mbmi_snapshot(&*mbmi, mv);
    let isf = &*(&raw const (*cpi).sf.interp_sf);
    let ut = if isf.adaptive_interp_filter_search == 2 {
        let gf = &raw const (**(&raw const (*cpi).ppi)).gf_group;
        get_frame_update_type(gf, *(&raw const (*cpi).gf_frame_index) as i32)
    } else {
        KF_UPDATE as FRAME_UPDATE_TYPE
    };
    let mrd = *(&raw const (*args).modelled_rd);
    let mrd_min = (!mrd.is_null() && mi.is_compound()).then(|| {
        let ((m0, m1), i) = (core::compound_ref_modes(mi.mode), mi.ref_mv_idx as usize);
        let (r0, r1) = (mi.ref_frame[0] as usize, mi.ref_frame[1] as usize);
        (*mrd.add(m0))[i][r0].min((*mrd.add(m1))[i][r1])
    });
    let ints = [
        av1_num_planes(cm),
        *(&raw const (*x).rdmult),
        *(&raw const (*cpi).oxcf.algo_cfg.sharpness),
        *(&raw const (*cm).current_frame.frame_number) as i32,
        *(&raw const (*xd).mi_row),
        *(&raw const (*xd).mi_col),
    ];
    let af = *(&raw const (*cm).features.interp_filter);
    let df = *(&raw const (**(&raw const (*cm).seq_params)).enable_dual_filter) != 0;
    let ns = av1_is_interp_needed(xd) != 0;
    let fl = &*(&raw const (*cpi).interp_search_flags);
    let nb = [
        neighbor_inter_filters((*(&raw const (*xd).above_mbmi)).as_ref()),
        neighbor_inter_filters((*(&raw const (*xd).left_mbmi)).as_ref()),
    ];
    let (bs, rb) = (bsize, ref_best_rd);
    let cfg = build_search_config(bs, ints, af, [df, ns], fl, isf, nb, ut, mrd_min, rb);
    let st = &mut *(&raw mut (*args).interp_filter_stats);
    let smp = *(&raw const (*cpi).sf.rt_sf.use_simple_rd_model) != 0;
    let mut b = env::RawInterpBackend::new(x, cpi, bs, tmp_dst, orig_dst, st, smp);
    let idx = *(&raw const (*args).interp_filter_stats_idx);
    let (r, sr, sb) = (&mut *rd, &mut *switchable_rate, &mut *skip_build_pred);
    let out = core::interpolation_filter_search(&mut b, &cfg, &mi, r, sr, sb, idx);
    *(&raw mut (*x).pred_sse[mi.ref_frame[0] as usize]) = out.pred_sse;
    if let Some(rc) = out.recalc_luma_mc_data {
        *(&raw mut (*x).recalc_luma_mc_data) = rc;
    }
    *(&raw mut (*args).interp_filter_stats_idx) = out.new_stats_idx;
    out.ret
}

#[cfg(test)]
mod tests {
    use super::core::*;
    use crate::av1::encoder::types::*;
    use crate::types::*;

    struct MockInterpBackend {
        filters: FilterPair,
        costs: [[i32; 3]; 4],
        stats: [StatEntry; MAX_INTERP_FILTER_STATS as usize],
        eval_calls: usize,
        swaps: usize,
        rebuilt_y: bool,
    }

    impl InterpSearchBackend for MockInterpBackend {
        fn get_interp_filters(&self) -> FilterPair {
            self.filters
        }
        fn set_interp_filters(&mut self, filters: FilterPair) {
            self.filters = filters;
        }
        fn switchable_interp_cost(&self, ctx: usize, filter: usize) -> i32 {
            self.costs[ctx % 4][filter % 3]
        }
        fn pred_ctx_switchable(&self, dir: i32) -> i32 {
            dir
        }
        fn frame_interp_probs(&self, _update_type: usize, _ctx: usize) -> [i32; 3] {
            [100, 100, 100]
        }
        fn eval_model_rd(
            &mut self,
            _bsize: BLOCK_SIZE,
            _plane_from: i32,
            _plane_to: i32,
            _is_skip_build_pred: i32,
        ) -> RD_STATS {
            self.eval_calls += 1;
            let dist = if self.filters == FILTER_SETS[SMOOTH_SMOOTH as usize] {
                100
            } else {
                500
            };
            RD_STATS {
                rate: 10,
                zero_rate: 0,
                dist,
                rdcost: 0,
                sse: dist * 16,
                skip_txfm: 0,
            }
        }
        fn build_inter_predictor_y(&mut self, _bsize: BLOCK_SIZE) {
            self.rebuilt_y = true;
        }
        fn swap_dst(&mut self, _num_planes: i32) {
            self.swaps += 1;
        }
        fn restore_tmp_dst(&mut self, _num_planes: i32) {}
        fn is_ref_scaled(&self, _ref_frame: MV_REFERENCE_FRAME) -> bool {
            false
        }
        fn clamp_mv_umv(&self, mv: MV, _plane_idx: usize) -> MV {
            mv
        }
        fn get_stat(&self, idx: usize) -> StatEntry {
            self.stats[idx]
        }
        fn set_stat(&mut self, idx: usize, entry: StatEntry) {
            self.stats[idx] = entry;
        }
    }

    fn base_mi() -> MbmiSnapshot {
        MbmiSnapshot {
            mode: NEWMV as PREDICTION_MODE,
            ref_frame: [LAST_FRAME as i8, NONE_FRAME as i8],
            mv: [MV { row: 4, col: 4 }, MV { row: 0, col: 0 }],
            comp_type: COMPOUND_AVERAGE as COMPOUND_TYPE,
            compound_idx: 0,
            comp_group_idx: 0,
            ref_mv_idx: 0,
            is_intrabc: false,
        }
    }

    fn base_cfg() -> SearchConfig {
        SearchConfig {
            bsize: BLOCK_16X16,
            num_planes: 3,
            rdmult: 64,
            assign_filter: SWITCHABLE,
            enable_dual_filter: false,
            need_search: true,
            default_interp_skip_flags: 3,
            interp_filter_search_mask: ALLOW_ALL_INTERP_FILT_MASK as u16,
            use_interp_filter: 1,
            use_more_sharp_interp: false,
            skip_model_rd_uv: false,
            cb_pred_filter_search: false,
            use_fast_interpolation_filter_search: false,
            adaptive_interp_filter_search: 0,
            skip_sharp_interp_filter_search: false,
            sharpness: 0,
            frame_number: 1,
            mi_row: 0,
            mi_col: 0,
            above_inter_filters: None,
            left_inter_filters: None,
            update_type: LF_UPDATE as FRAME_UPDATE_TYPE,
            modelled_rd_min: None,
            ref_best_rd: i64::MAX,
        }
    }

    fn empty_stats() -> [StatEntry; MAX_INTERP_FILTER_STATS as usize] {
        [StatEntry {
            filters: FILTER_SETS[0],
            mv: [MV { row: 0, col: 0 }; 2],
            ref_frames: [0; 2],
            comp_type: 0,
            compound_idx: 0,
            rd: 0,
            pred_sse: 0,
        }; MAX_INTERP_FILTER_STATS as usize]
    }

    #[test]
    fn non_dual_search_picks_smooth_and_caches_stat() {
        let mut backend = MockInterpBackend {
            filters: FilterPair::broadcast(EIGHTTAP_REGULAR),
            costs: [[10, 12, 14]; 4],
            stats: empty_stats(),
            eval_calls: 0,
            swaps: 0,
            rebuilt_y: false,
        };
        let cfg = base_cfg();
        let mi = base_mi();
        let mut rd = i64::MAX;
        let mut sw_rate = 0;
        let mut skip_build_pred = 0;

        let out = interpolation_filter_search(
            &mut backend,
            &cfg,
            &mi,
            &mut rd,
            &mut sw_rate,
            &mut skip_build_pred,
            0,
        );
        assert_eq!(out.ret, 0);
        assert_eq!(out.new_stats_idx, 1);
        assert_eq!(backend.filters, FILTER_SETS[SMOOTH_SMOOTH as usize]);

        let prev_evals = backend.eval_calls;
        let mut rd2 = 0;
        let mut skip2 = 0;
        let out2 = interpolation_filter_search(
            &mut backend,
            &cfg,
            &mi,
            &mut rd2,
            &mut sw_rate,
            &mut skip2,
            out.new_stats_idx,
        );
        assert_eq!(out2.ret, 0);
        assert_eq!(backend.eval_calls, prev_evals);
        assert_eq!(rd2, rd);
    }

    #[test]
    fn skip_pred_flags_detect_integer_and_subpel_mvs() {
        let backend = MockInterpBackend {
            filters: FilterPair::broadcast(EIGHTTAP_REGULAR),
            costs: [[0; 3]; 4],
            stats: empty_stats(),
            eval_calls: 0,
            swaps: 0,
            rebuilt_y: false,
        };
        let cfg = base_cfg();
        let mut mi = base_mi();
        mi.mv[0] = MV { row: 16, col: 4 };
        let (skip_hor, skip_ver) = calc_interp_skip_pred_flag(&backend, &cfg, &mi);
        assert_eq!(skip_hor, 0);
        assert_eq!(skip_ver, 3);
    }

    fn make_dummy_raw_backend<'a>(
        x: &'a mut Box<::core::mem::MaybeUninit<MACROBLOCK>>,
        cpi: &'a Box<::core::mem::MaybeUninit<AV1_COMP>>,
        tmp: &'a BUFFER_SET,
        orig: &'a BUFFER_SET,
        stats: &'a mut [INTERPOLATION_FILTER_STATS; 128],
    ) -> super::env::RawInterpBackend<'a> {
        unsafe {
            super::env::RawInterpBackend::new(
                x.as_mut_ptr(),
                cpi.as_ptr(),
                BLOCK_16X16,
                tmp,
                orig,
                stats,
                false,
            )
        }
    }

    #[test]
    #[should_panic(expected = "RawInterpBackend: null pointer")]
    fn raw_interp_backend_rejects_null_pointer() {
        let tmp: BUFFER_SET = unsafe { ::core::mem::zeroed() };
        let mut stats: [INTERPOLATION_FILTER_STATS; 128] = unsafe { ::core::mem::zeroed() };
        let _ = unsafe {
            super::env::RawInterpBackend::new(
                ::core::ptr::null_mut(),
                ::core::ptr::null(),
                BLOCK_16X16,
                &tmp,
                &tmp,
                &mut stats,
                false,
            )
        };
    }

    #[test]
    #[should_panic(expected = "switchable_interp_cost index OOB")]
    fn raw_interp_backend_rejects_cost_oob() {
        let mut x = Box::<MACROBLOCK>::new_uninit();
        let cpi = Box::<AV1_COMP>::new_uninit();
        let tmp: BUFFER_SET = unsafe { ::core::mem::zeroed() };
        let mut stats: [INTERPOLATION_FILTER_STATS; 128] = unsafe { ::core::mem::zeroed() };
        let b = make_dummy_raw_backend(&mut x, &cpi, &tmp, &tmp, &mut stats);
        let _ = b.switchable_interp_cost(16, 0);
    }

    #[test]
    #[should_panic(expected = "pred_ctx_switchable dir OOB")]
    fn raw_interp_backend_rejects_dir_oob() {
        let mut x = Box::<MACROBLOCK>::new_uninit();
        let cpi = Box::<AV1_COMP>::new_uninit();
        let tmp: BUFFER_SET = unsafe { ::core::mem::zeroed() };
        let mut stats: [INTERPOLATION_FILTER_STATS; 128] = unsafe { ::core::mem::zeroed() };
        let b = make_dummy_raw_backend(&mut x, &cpi, &tmp, &tmp, &mut stats);
        let _ = b.pred_ctx_switchable(2);
    }

    #[test]
    #[should_panic(expected = "frame_interp_probs index OOB")]
    fn raw_interp_backend_rejects_probs_oob() {
        let mut x = Box::<MACROBLOCK>::new_uninit();
        let cpi = Box::<AV1_COMP>::new_uninit();
        let tmp: BUFFER_SET = unsafe { ::core::mem::zeroed() };
        let mut stats: [INTERPOLATION_FILTER_STATS; 128] = unsafe { ::core::mem::zeroed() };
        let b = make_dummy_raw_backend(&mut x, &cpi, &tmp, &tmp, &mut stats);
        let _ = b.frame_interp_probs(7, 0);
    }

    #[test]
    #[should_panic(expected = "eval_model_rd args OOB")]
    fn raw_interp_backend_rejects_eval_plane_oob() {
        let mut x = Box::<MACROBLOCK>::new_uninit();
        let cpi = Box::<AV1_COMP>::new_uninit();
        let tmp: BUFFER_SET = unsafe { ::core::mem::zeroed() };
        let mut stats: [INTERPOLATION_FILTER_STATS; 128] = unsafe { ::core::mem::zeroed() };
        let mut b = make_dummy_raw_backend(&mut x, &cpi, &tmp, &tmp, &mut stats);
        let _ = b.eval_model_rd(BLOCK_16X16, 0, MAX_MB_PLANE, 1);
    }

    #[test]
    #[should_panic(expected = "eval_model_rd plane exceeds av1_num_planes")]
    fn raw_interp_backend_rejects_chroma_eval_on_monochrome() {
        let mut seq: SequenceHeader = unsafe { ::core::mem::zeroed() };
        seq.monochrome = 1;
        let mut x = Box::<MACROBLOCK>::new_uninit();
        let mut cpi = Box::<AV1_COMP>::new_uninit();
        // SAFETY: `cpi` points to allocated storage; initialize only `common.seq_params`
        // read by `av1_num_planes` before `eval_model_rd` panics.
        unsafe {
            *(&raw mut (*cpi.as_mut_ptr()).common.seq_params) = &raw mut seq;
        }
        let tmp: BUFFER_SET = unsafe { ::core::mem::zeroed() };
        let mut stats: [INTERPOLATION_FILTER_STATS; 128] = unsafe { ::core::mem::zeroed() };
        let mut b = make_dummy_raw_backend(&mut x, &cpi, &tmp, &tmp, &mut stats);
        let _ = b.eval_model_rd(BLOCK_16X16, 1, 2, 1);
    }

    #[test]
    #[should_panic(expected = "num_planes OOB")]
    fn raw_interp_backend_rejects_swap_planes_oob() {
        let mut x = Box::<MACROBLOCK>::new_uninit();
        let cpi = Box::<AV1_COMP>::new_uninit();
        let tmp: BUFFER_SET = unsafe { ::core::mem::zeroed() };
        let mut stats: [INTERPOLATION_FILTER_STATS; 128] = unsafe { ::core::mem::zeroed() };
        let mut b = make_dummy_raw_backend(&mut x, &cpi, &tmp, &tmp, &mut stats);
        b.swap_dst(MAX_MB_PLANE + 1);
    }

    #[test]
    #[should_panic(expected = "ref_frame OOB")]
    fn raw_interp_backend_rejects_ref_frame_oob() {
        let mut x = Box::<MACROBLOCK>::new_uninit();
        let cpi = Box::<AV1_COMP>::new_uninit();
        let tmp: BUFFER_SET = unsafe { ::core::mem::zeroed() };
        let mut stats: [INTERPOLATION_FILTER_STATS; 128] = unsafe { ::core::mem::zeroed() };
        let b = make_dummy_raw_backend(&mut x, &cpi, &tmp, &tmp, &mut stats);
        let _ = b.is_ref_scaled(REF_FRAMES as MV_REFERENCE_FRAME);
    }

    #[test]
    #[should_panic(expected = "ref_frame OOB")]
    fn raw_interp_backend_rejects_intra_ref_frame() {
        let mut x = Box::<MACROBLOCK>::new_uninit();
        let cpi = Box::<AV1_COMP>::new_uninit();
        let tmp: BUFFER_SET = unsafe { ::core::mem::zeroed() };
        let mut stats: [INTERPOLATION_FILTER_STATS; 128] = unsafe { ::core::mem::zeroed() };
        let b = make_dummy_raw_backend(&mut x, &cpi, &tmp, &tmp, &mut stats);
        let _ = b.is_ref_scaled(INTRA_FRAME as MV_REFERENCE_FRAME);
    }

    #[test]
    #[should_panic(expected = "eval_model_rd args OOB")]
    fn raw_interp_backend_rejects_eval_bsize_mismatch() {
        let mut x = Box::<MACROBLOCK>::new_uninit();
        let cpi = Box::<AV1_COMP>::new_uninit();
        let tmp: BUFFER_SET = unsafe { ::core::mem::zeroed() };
        let mut stats: [INTERPOLATION_FILTER_STATS; 128] = unsafe { ::core::mem::zeroed() };
        let mut b = make_dummy_raw_backend(&mut x, &cpi, &tmp, &tmp, &mut stats);
        let _ = b.eval_model_rd(BLOCK_32X32, 0, 0, 1);
    }

    #[test]
    #[should_panic(expected = "bsize mismatch")]
    fn raw_interp_backend_rejects_build_pred_bsize_mismatch() {
        let mut x = Box::<MACROBLOCK>::new_uninit();
        let cpi = Box::<AV1_COMP>::new_uninit();
        let tmp: BUFFER_SET = unsafe { ::core::mem::zeroed() };
        let mut stats: [INTERPOLATION_FILTER_STATS; 128] = unsafe { ::core::mem::zeroed() };
        let mut b = make_dummy_raw_backend(&mut x, &cpi, &tmp, &tmp, &mut stats);
        b.build_inter_predictor_y(BLOCK_32X32);
    }

    #[test]
    #[should_panic(expected = "plane_idx OOB")]
    fn raw_interp_backend_rejects_clamp_plane_oob() {
        let mut x = Box::<MACROBLOCK>::new_uninit();
        let cpi = Box::<AV1_COMP>::new_uninit();
        let tmp: BUFFER_SET = unsafe { ::core::mem::zeroed() };
        let mut stats: [INTERPOLATION_FILTER_STATS; 128] = unsafe { ::core::mem::zeroed() };
        let b = make_dummy_raw_backend(&mut x, &cpi, &tmp, &tmp, &mut stats);
        let _ = b.clamp_mv_umv(MV { row: 0, col: 0 }, MAX_MB_PLANE as usize);
    }
}
