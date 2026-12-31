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

// Ported from upstream/aom/av1/encoder/motion_search_facade.c.

use ::core::cell::Cell;
use ::core::mem::MaybeUninit;

use crate::av1::common::av1_common_int::{
    av1_num_planes, frame_is_intra_only, get_ref_scale_factors,
};
use crate::av1::common::blockd::{get_buf_by_bd, is_cur_buf_hbd};
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, max_txsize_rect_lookup, mi_size_high, mi_size_wide,
};
use crate::av1::common::convolve::get_conv_params;
use crate::av1::common::filter::av1_broadcast_interp_filter;
use crate::av1::common::mv::{kZeroFullMv, kZeroMv};
use crate::av1::common::reconinter::{
    av1_get_compound_type_mask, av1_init_inter_params, av1_setup_pre_planes,
};
use crate::av1::common::scale::av1_setup_scale_factors_for_frame;
use crate::av1::encoder::encodemv::{av1_get_ref_mv, av1_get_ref_mv_from_stack};
use crate::av1::encoder::encoder::{cond_cost_list, get_ref_frame_yv12_buf, set_ref_ptrs};
use crate::av1::encoder::mcomp::{
    av1_find_best_obmc_sub_pixel_tree_up, av1_full_pixel_search, av1_init_search_range,
    av1_is_subpelmv_in_range, av1_make_default_fullpel_ms_params,
    av1_make_default_subpel_ms_params, av1_mv_bit_cost, av1_obmc_full_pixel_search,
    av1_refining_search_8p_c, av1_refresh_search_site_config, av1_set_ms_compound_refs,
    search_method_lookup,
};
use crate::av1::encoder::partition_strategy::set_offsets_for_motion_search;
use crate::av1::encoder::rd::{av1_get_scaled_ref_frame, av1_init_rd_stats};
use crate::av1::encoder::reconinter_enc::{
    av1_enc_build_inter_predictor, av1_enc_build_one_inter_predictor,
};
use crate::av1::encoder::tpl_model::convert_length_to_bsize;
use crate::av1::encoder::tx_search::av1_estimate_txfm_yrd;
use crate::av1::encoder::types::*;
use crate::platform::libm::qsort;
use crate::types::*;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct cand_mv_t {
    pub fmv: int_mv,
    pub weight: i32,
}

#[forbid(unsafe_code)]
mod core {
    use super::{cand_mv_t, convert_length_to_bsize, mi_size_high, mi_size_wide};
    use crate::av1::common::blockd::compound_ref1_mode;
    use crate::av1::common::common_data::{block_size_high, block_size_wide};
    use crate::av1::common::mv::core::{get_fullmv_from_mv, get_mv_from_fullmv};
    use crate::av1::encoder::mcomp::search_method_lookup;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    #[inline]
    pub(super) fn default_buf_2d() -> buf_2d {
        buf_2d {
            buf: ::core::ptr::null_mut(),
            buf0: ::core::ptr::null_mut(),
            width: 0,
            height: 0,
            stride: 0,
        }
    }

    #[inline]
    pub(super) fn default_fullpel_ms_params() -> FULLPEL_MOTION_SEARCH_PARAMS {
        FULLPEL_MOTION_SEARCH_PARAMS {
            bsize: BLOCK_4X4,
            vfp: ::core::ptr::null(),
            ms_buffers: MSBuffers {
                ref_0: ::core::ptr::null(),
                src: ::core::ptr::null(),
                second_pred: ::core::ptr::null(),
                mask: ::core::ptr::null(),
                mask_stride: 0,
                inv_mask: 0,
                wsrc: ::core::ptr::null(),
                obmc_mask: ::core::ptr::null(),
            },
            search_method: 0,
            search_sites: ::core::ptr::null(),
            mv_limits: FullMvLimits {
                col_min: 0,
                col_max: 0,
                row_min: 0,
                row_max: 0,
            },
            run_mesh_search: 0,
            prune_mesh_search: 0,
            mesh_search_mv_diff_threshold: 0,
            force_mesh_thresh: 0,
            mesh_patterns: [::core::ptr::null(); 2],
            fine_search_interval: 0,
            is_intra_mode: 0,
            fast_obmc_search: 0,
            mv_cost_params: MV_COST_PARAMS {
                ref_mv: ::core::ptr::null(),
                full_ref_mv: fullpel_mv { row: 0, col: 0 },
                mv_cost_type: 0,
                mvjcost: ::core::ptr::null(),
                mvcost: [::core::ptr::null(); 2],
                error_per_bit: 0,
                sad_per_bit: 0,
            },
            sdf: None,
            sdx4df: None,
            sdx3df: None,
        }
    }

    #[inline]
    pub(super) fn default_subpel_ms_params() -> SUBPEL_MOTION_SEARCH_PARAMS {
        SUBPEL_MOTION_SEARCH_PARAMS {
            allow_hp: 0,
            cost_list: ::core::ptr::null(),
            forced_stop: 0,
            iters_per_step: 0,
            mv_limits: SubpelMvLimits {
                col_min: 0,
                col_max: 0,
                row_min: 0,
                row_max: 0,
            },
            mv_cost_params: MV_COST_PARAMS {
                ref_mv: ::core::ptr::null(),
                full_ref_mv: fullpel_mv { row: 0, col: 0 },
                mv_cost_type: 0,
                mvjcost: ::core::ptr::null(),
                mvcost: [::core::ptr::null(); 2],
                error_per_bit: 0,
                sad_per_bit: 0,
            },
            var_params: SUBPEL_SEARCH_VAR_PARAMS {
                vfp: ::core::ptr::null(),
                subpel_search_type: 0,
                ms_buffers: MSBuffers {
                    ref_0: ::core::ptr::null(),
                    src: ::core::ptr::null(),
                    second_pred: ::core::ptr::null(),
                    mask: ::core::ptr::null(),
                    mask_stride: 0,
                    inv_mask: 0,
                    wsrc: ::core::ptr::null(),
                    obmc_mask: ::core::ptr::null(),
                },
                w: 0,
                h: 0,
            },
        }
    }

    #[inline]
    pub(super) fn default_inter_pred_params() -> InterPredParams {
        InterPredParams {
            mode: TRANSLATION_PRED,
            comp_mode: UNIFORM_SINGLE,
            warp_params: WarpedMotionParams {
                wmmat: [0; 6],
                alpha: 0,
                beta: 0,
                gamma: 0,
                delta: 0,
                wmtype: 0,
                invalid: 0,
            },
            conv_params: ConvolveParams {
                do_average: 0,
                dst: ::core::ptr::null_mut(),
                dst_stride: 0,
                round_0: 0,
                round_1: 0,
                plane: 0,
                is_compound: 0,
                use_dist_wtd_comp_avg: 0,
                fwd_offset: 0,
                bck_offset: 0,
            },
            interp_filter_params: [::core::ptr::null(); 2],
            block_width: 0,
            block_height: 0,
            pix_row: 0,
            pix_col: 0,
            ref_frame_buf: default_buf_2d(),
            subsampling_x: 0,
            subsampling_y: 0,
            scale_factors: ::core::ptr::null(),
            bit_depth: 0,
            use_hbd_buf: 0,
            mask_comp: INTERINTER_COMPOUND_DATA {
                seg_mask: ::core::ptr::null_mut(),
                wedge_index: 0,
                wedge_sign: 0,
                mask_type: 0,
                type_0: 0,
            },
            sb_type: BLOCK_4X4,
            is_intrabc: 0,
            top: 0,
            left: 0,
        }
    }

    #[inline]
    pub(super) fn is_interintra_mode(ref_frames: [MV_REFERENCE_FRAME; 2]) -> bool {
        i32::from(ref_frames[0]) > INTRA_FRAME && i32::from(ref_frames[1]) == INTRA_FRAME
    }

    #[inline]
    pub(super) fn get_faster_search_method(search_method: SEARCH_METHODS) -> SEARCH_METHODS {
        match search_method as i32 {
            1 | 2 => DIAMOND as SEARCH_METHODS,
            0 | 3 => BIGDIA as SEARCH_METHODS,
            5 => HEX as SEARCH_METHODS,
            4 => FAST_DIAMOND as SEARCH_METHODS,
            6 | 8 => VFAST_DIAMOND as SEARCH_METHODS,
            7 => FAST_BIGDIA as SEARCH_METHODS,
            _ => {
                c_assert!(
                    false,
                    c"0 && \"Invalid search method!\"",
                    c"upstream/aom/av1/encoder/motion_search_facade.h",
                    115,
                    c"av1_get_faster_search_method"
                );
                DIAMOND as SEARCH_METHODS
            }
        }
    }

    #[inline]
    pub(super) fn get_default_mv_search_method(
        mut search_method: SEARCH_METHODS,
        sf_blk_search_method: i32,
        bsize: BLOCK_SIZE,
        qindex: i32,
        source_sad_nonrd: u32,
    ) -> SEARCH_METHODS {
        let min_dim = i32::from(block_size_wide[bsize as usize])
            .min(i32::from(block_size_high[bsize as usize]));
        let qband = qindex >> (QINDEX_BITS - 2);
        const MIN_DIM_TH: [i32; 4] = [128, 64, 32, 16];
        let use_faster = if (1..=3).contains(&sf_blk_search_method) {
            min_dim >= MIN_DIM_TH[(sf_blk_search_method - 1) as usize]
        } else if sf_blk_search_method == 4 {
            min_dim >= MIN_DIM_TH[3] && source_sad_nonrd <= kMedSad && qband < 3
        } else {
            false
        };
        if use_faster {
            search_method = get_faster_search_method(search_method);
        }
        search_method
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) enum SiteConfigSelection {
        Src,
        Lookahead,
        LocalBuf { canonical_method: SEARCH_METHODS },
    }

    #[inline]
    pub(super) fn select_search_site_config(
        ref_stride: i32,
        src_stride: i32,
        lookahead_stride: i32,
        search_method: SEARCH_METHODS,
    ) -> SiteConfigSelection {
        if ref_stride == src_stride {
            SiteConfigSelection::Src
        } else if ref_stride == lookahead_stride {
            SiteConfigSelection::Lookahead
        } else {
            let canonical = search_method_lookup[search_method as usize];
            c_assert!(
                search_method_lookup[canonical as usize] == canonical,
                c"search_method_lookup[search_method] == search_method && \"The search_method_lookup table should be idempotent.\"",
                c"upstream/aom/av1/encoder/motion_search_facade.h",
                88,
                c"av1_get_search_site_config"
            );
            SiteConfigSelection::LocalBuf {
                canonical_method: canonical,
            }
        }
    }

    #[inline]
    pub(super) fn use_fine_search_interval(
        is_screen_content: bool,
        gf_update_type: i32,
        speed: i32,
    ) -> i32 {
        i32::from(is_screen_content && gf_update_type == ARF_UPDATE as i32 && speed <= 2)
    }

    #[inline]
    pub(super) fn round_div8_pos_bias(v: i32) -> i32 {
        (v + 3 + i32::from(v >= 0)) >> 3
    }

    #[derive(Copy, Clone)]
    pub(super) struct TplCand {
        pub fmv: FULLPEL_MV,
        pub valid: bool,
        pub weight: i32,
    }

    /// Collects deduplicated TPL full-pel MV candidates into `cands[..65]`.
    /// Returns `(cand_count, total_cand_weight, needs_sort)`.
    pub(super) fn collect_tpl_candidates(
        nw: i32,
        nh: i32,
        cands: &mut [TplCand; 65],
        mut get_tpl_mv: impl FnMut(i32, i32) -> Option<MV>,
    ) -> (usize, i32, bool) {
        let mut cand_count = 1usize;
        let mut total_cand_weight = 0;
        if nw < 1 || nh < 1 {
            return (cand_count, total_cand_weight, false);
        }
        cands[0].weight = nw * nh;
        let mut valid = true;
        'outer: for k in 0..nh {
            for l in 0..nw {
                let Some(mv) = get_tpl_mv(k, l) else {
                    valid = false;
                    break 'outer;
                };
                let fmv = FULLPEL_MV {
                    row: round_div8_pos_bias(i32::from(mv.row)) as i16,
                    col: round_div8_pos_bias(i32::from(mv.col)) as i16,
                };
                let fmv_rq = round_div8_pos_bias(i32::from(fmv.row));
                let fmv_cq = round_div8_pos_bias(i32::from(fmv.col));
                let mut unique = true;
                for m in 0..cand_count {
                    let cmv = cands[m].fmv;
                    if fmv_rq == round_div8_pos_bias(i32::from(cmv.row))
                        && fmv_cq == round_div8_pos_bias(i32::from(cmv.col))
                    {
                        unique = false;
                        cands[m].weight += 1;
                        break;
                    }
                }
                if unique {
                    cands[cand_count] = TplCand {
                        fmv,
                        valid: true,
                        weight: 1,
                    };
                    cand_count += 1;
                }
            }
        }
        if valid {
            total_cand_weight = 2 * nh * nw;
            (cand_count, total_cand_weight, cand_count > 2)
        } else {
            (cand_count, total_cand_weight, false)
        }
    }

    #[inline]
    pub(super) fn should_skip_start_mv_cand(
        skip_level: i32,
        fmv_cand: FULLPEL_MV,
        fmv_stack: FULLPEL_MV,
        fullpel_ref_mv: FULLPEL_MV,
        this_fullpel_ref_mv: FULLPEL_MV,
    ) -> bool {
        let start_row_diff = (i32::from(fmv_stack.row) - i32::from(fmv_cand.row)).abs();
        let start_col_diff = (i32::from(fmv_stack.col) - i32::from(fmv_cand.col)).abs();
        let ref_row_diff =
            (i32::from(this_fullpel_ref_mv.row) - i32::from(fullpel_ref_mv.row)).abs();
        let ref_col_diff =
            (i32::from(this_fullpel_ref_mv.col) - i32::from(fullpel_ref_mv.col)).abs();
        if skip_level >= 2 {
            start_row_diff <= 1 && start_col_diff <= 1 && ref_row_diff <= 1 && ref_col_diff <= 1
        } else if skip_level >= 1 {
            start_row_diff + start_col_diff <= 1 && ref_row_diff + ref_col_diff <= 1
        } else {
            false
        }
    }

    #[inline]
    pub(super) fn adjust_step_param_for_search_range(
        mut step_param: i32,
        search_range: i32,
        num_search_steps: i32,
        radii: &[i32],
    ) -> i32 {
        if search_range < i32::MAX {
            if search_range < 1 {
                step_param = num_search_steps;
            } else {
                while num_search_steps - step_param - 1 > 0
                    && radii[(num_search_steps - step_param - 1) as usize] > (search_range << 1)
                {
                    step_param += 1;
                }
            }
        }
        step_param
    }

    #[inline]
    pub(super) fn drl_fullpel_early_skip(
        skip_newmv_in_drl: i32,
        this_mv_int: u32,
        this_mv_rate: i32,
        this_bestsme: i32,
        this_drl_cost: i32,
        prev_full_search_mv_int: u32,
        prev_full_mv_rate: i32,
        prev_full_mv_bestsme: i32,
        prev_drl_cost: i32,
    ) -> bool {
        if this_mv_int == prev_full_search_mv_int
            && prev_full_mv_rate + prev_drl_cost <= this_mv_rate + this_drl_cost
        {
            return true;
        }
        if prev_full_mv_bestsme != i32::MAX {
            let thr = if skip_newmv_in_drl == 3 {
                prev_full_mv_bestsme + (prev_full_mv_bestsme >> 2)
            } else {
                prev_full_mv_bestsme
            };
            if skip_newmv_in_drl >= 3 && this_bestsme > thr && prev_drl_cost < this_drl_cost {
                return true;
            }
        }
        false
    }

    pub(super) use crate::av1::encoder::compound_type::core::rd_cost;

    #[inline]
    pub(super) fn joint_refine_should_break(
        ite: i32,
        other_cur_int: u32,
        other_init_int: u32,
        cur_id_int: u32,
        init_id_int: u32,
        cur_id_mv: MV,
        init_id_mv: MV,
    ) -> bool {
        if ite < 2 || other_cur_int != other_init_int {
            return false;
        }
        if cur_id_int == init_id_int {
            return true;
        }
        (i32::from(cur_id_mv.row) >> 3) == (i32::from(init_id_mv.row) >> 3)
            && (i32::from(cur_id_mv.col) >> 3) == (i32::from(init_id_mv.col) >> 3)
    }

    #[inline]
    pub(super) fn interinter_compound_which(this_mode: PREDICTION_MODE) -> Option<i32> {
        let mode_i = i32::from(this_mode);
        if mode_i == NEW_NEWMV as i32 {
            Some(2)
        } else if mode_i >= NEAREST_NEWMV as i32 && mode_i <= NEW_NEARMV as i32 {
            Some(i32::from(
                NEWMV as i32 == i32::from(compound_ref1_mode(this_mode)),
            ))
        } else {
            None
        }
    }

    #[inline]
    pub(super) fn simple_motion_step_param(mv_step_param: i32, reduce_steps: i32) -> i32 {
        (mv_step_param + reduce_steps).min(11 - 2)
    }

    pub(super) struct SingleMsParams {
        pub(super) motion_mode: i32,
        pub(super) ref_mv: MV,
        pub(super) mbmi_mv0: MV,
        pub(super) mbmi_mode: i32,
        pub(super) mbmi_ref_mv_idx: u8,
        pub(super) has_second_ref: bool,
        pub(super) full_pixel_search_level: i32,
        pub(super) tpl_data_count: i32,
        pub(super) skip_startmv_level: i32,
        pub(super) skip_newmv_drl: i32,
        pub(super) has_args: bool,
        pub(super) force_integer: bool,
        pub(super) use_accurate_subpel: bool,
        pub(super) disable_second: i32,
        pub(super) rdmult: i32,
    }

    pub(super) enum SingleMsOp {
        CollectTpl,
        ReadStartStack,
        StackEntry(usize),
        StackRefMv(u8),
        PushStartStack(FULLPEL_MV, u8),
        FullSearch(FULLPEL_MV),
        ObmcFullSearch(FULLPEL_MV),
        RestoreScaled,
        MvCost(MV),
        DrlRecordAndCheck(i32, u32, i32, i32),
        SubpelInit,
        SubpelFind(bool, MV, bool),
        EvalRd(MV),
        ObmcSubpel(MV),
        SetPredSse(u32),
        CheckSubpelDrl(i32, u32, i32),
    }

    pub(super) enum SingleMsRes {
        Unit,
        Tpl(usize, i32),
        I32(i32),
        StackEnt(u8, bool, FULLPEL_MV),
        Mv(MV),
        Full(i32, FULLPEL_MV, FULLPEL_MV),
        Bool(bool),
        Subpel(bool, i32, MV, u32),
        Rd(i32, i64),
    }

    #[inline]
    pub(super) fn mv_as_int(mv: MV) -> u32 {
        let r = mv.row.to_ne_bytes();
        let c = mv.col.to_ne_bytes();
        u32::from_ne_bytes([r[0], r[1], c[0], c[1]])
    }

    #[inline]
    pub(super) fn fmv_as_int(fmv: FULLPEL_MV) -> u32 {
        let r = fmv.row.to_ne_bytes();
        let c = fmv.col.to_ne_bytes();
        u32::from_ne_bytes([r[0], r[1], c[0], c[1]])
    }

    #[inline]
    pub(super) fn invalid_fullmv() -> FULLPEL_MV {
        let b = (INVALID_MV as u32).to_ne_bytes();
        FULLPEL_MV {
            row: i16::from_ne_bytes([b[0], b[1]]),
            col: i16::from_ne_bytes([b[2], b[3]]),
        }
    }

    pub(super) enum BestMvOut {
        Invalid,
        Full(FULLPEL_MV),
        Sub(MV),
    }

    #[inline(always)]
    pub(super) fn single_motion_search_core(
        p: &SingleMsParams,
        tpl_cands: &mut [TplCand; 65],
        mut host: impl FnMut(SingleMsOp, &mut [TplCand; 65]) -> SingleMsRes,
    ) -> (BestMvOut, i32) {
        let start_mv = if p.motion_mode != SIMPLE_TRANSLATION as i32 {
            get_fullmv_from_mv(&p.mbmi_mv0)
        } else {
            get_fullmv_from_mv(&p.ref_mv)
        };
        let fullpel_ref_mv = start_mv;
        tpl_cands[0] = TplCand {
            fmv: start_mv,
            valid: true,
            weight: 0,
        };
        let (mut cnt, mut total_weight) = (1usize, 0i32);
        if p.full_pixel_search_level == 0
            && p.motion_mode == SIMPLE_TRANSLATION as i32
            && p.tpl_data_count != 0
        {
            let SingleMsRes::Tpl(c, tw) = host(SingleMsOp::CollectTpl, tpl_cands) else {
                unreachable!();
            };
            (cnt, total_weight) = (c, tw);
        }
        let cand_cnt = cnt.min(2);

        if p.skip_startmv_level != 0 && p.motion_mode == SIMPLE_TRANSLATION as i32 {
            for cand_idx in 0..cand_cnt {
                let fmv_cand = tpl_cands[cand_idx].fmv;
                let SingleMsRes::I32(stack_cnt) = host(SingleMsOp::ReadStartStack, tpl_cands)
                else {
                    unreachable!();
                };
                let mut skip_cand_mv = false;
                for stack_idx in 0..stack_cnt as usize {
                    let SingleMsRes::StackEnt(orig_ref_idx, newmv_valid, fmv_stack) =
                        host(SingleMsOp::StackEntry(stack_idx), tpl_cands)
                    else {
                        unreachable!();
                    };
                    if !newmv_valid && orig_ref_idx != p.mbmi_ref_mv_idx {
                        continue;
                    }
                    let mut this_ref_mv_idx = orig_ref_idx;
                    if p.mbmi_mode == NEAR_NEWMV as i32 || p.mbmi_mode == NEW_NEARMV as i32 {
                        c_assert!(
                            p.has_second_ref,
                            c"has_second_ref(mbmi)",
                            c"upstream/aom/av1/encoder/motion_search_facade.c",
                            209,
                            c"av1_single_motion_search"
                        );
                        this_ref_mv_idx = this_ref_mv_idx.wrapping_add(1);
                    }
                    let SingleMsRes::Mv(this_ref_mv) =
                        host(SingleMsOp::StackRefMv(this_ref_mv_idx), tpl_cands)
                    else {
                        unreachable!();
                    };
                    c_assert!(
                        orig_ref_idx != p.mbmi_ref_mv_idx || this_ref_mv.row == p.ref_mv.row,
                        c"IMPLIES(args->ref_mv_idx_stack[stack_idx] == mbmi->ref_mv_idx, this_ref_mv.row == ref_mv.row)",
                        c"upstream/aom/av1/encoder/motion_search_facade.c",
                        218,
                        c"av1_single_motion_search"
                    );
                    c_assert!(
                        orig_ref_idx != p.mbmi_ref_mv_idx || this_ref_mv.col == p.ref_mv.col,
                        c"IMPLIES(args->ref_mv_idx_stack[stack_idx] == mbmi->ref_mv_idx, this_ref_mv.col == ref_mv.col)",
                        c"upstream/aom/av1/encoder/motion_search_facade.c",
                        220,
                        c"av1_single_motion_search"
                    );
                    if should_skip_start_mv_cand(
                        p.skip_startmv_level,
                        fmv_cand,
                        fmv_stack,
                        fullpel_ref_mv,
                        get_fullmv_from_mv(&this_ref_mv),
                    ) {
                        skip_cand_mv = true;
                        break;
                    }
                }
                if skip_cand_mv {
                    tpl_cands[cand_idx].valid = false;
                } else {
                    c_assert!(
                        stack_cnt < 3 * 2,
                        c"args->start_mv_cnt < MAX_REF_MV_SEARCH * 2",
                        c"upstream/aom/av1/encoder/motion_search_facade.c",
                        252,
                        c"av1_single_motion_search"
                    );
                    host(
                        SingleMsOp::PushStartStack(fmv_cand, p.mbmi_ref_mv_idx),
                        tpl_cands,
                    );
                }
            }
        }

        let mut bestsme = i32::MAX;
        let mut best_fmv = invalid_fullmv();
        let mut second_best_fmv = invalid_fullmv();

        match p.motion_mode {
            0 => {
                let mut sum_weight = 0;
                for idx in 0..cand_cnt {
                    let cand = tpl_cands[idx];
                    if !cand.valid {
                        continue;
                    }
                    let SingleMsRes::Full(thissme, bm, sbm) =
                        host(SingleMsOp::FullSearch(cand.fmv), tpl_cands)
                    else {
                        unreachable!();
                    };
                    if thissme < bestsme {
                        bestsme = thissme;
                        best_fmv = bm;
                        second_best_fmv = sbm;
                    }
                    sum_weight += cand.weight;
                    if 4 * sum_weight > 3 * total_weight {
                        break;
                    }
                }
            }
            1 => {
                let SingleMsRes::Full(sme, bm, _) =
                    host(SingleMsOp::ObmcFullSearch(start_mv), tpl_cands)
                else {
                    unreachable!();
                };
                bestsme = sme;
                best_fmv = bm;
            }
            _ => {
                c_assert!(
                    false,
                    c"0 && \"Invalid motion mode!\\n\"",
                    c"upstream/aom/av1/encoder/motion_search_facade.c",
                    333,
                    c"av1_single_motion_search"
                );
            }
        }

        let invalid_int = INVALID_MV as u32;
        if fmv_as_int(best_fmv) == invalid_int {
            return (BestMvOut::Invalid, -1);
        }
        host(SingleMsOp::RestoreScaled, tpl_cands);

        if p.skip_newmv_drl >= 2 && p.motion_mode == SIMPLE_TRANSLATION as i32 {
            let this_mv = get_mv_from_fullmv(&best_fmv);
            let SingleMsRes::I32(rate) = host(SingleMsOp::MvCost(this_mv), tpl_cands) else {
                unreachable!();
            };
            let SingleMsRes::Bool(skip) = host(
                SingleMsOp::DrlRecordAndCheck(
                    i32::from(p.mbmi_ref_mv_idx),
                    mv_as_int(this_mv),
                    rate,
                    bestsme,
                ),
                tpl_cands,
            ) else {
                unreachable!();
            };
            if skip {
                return (BestMvOut::Invalid, -1);
            }
        }

        let mut best_out = if p.force_integer {
            BestMvOut::Sub(get_mv_from_fullmv(&best_fmv))
        } else {
            BestMvOut::Full(best_fmv)
        };

        let mut best_mv_rate = 0;
        let mut mv_rate_calculated = false;
        if bestsme < i32::MAX && !p.force_integer {
            host(SingleMsOp::SubpelInit, tpl_cands);
            let subpel_start_mv = get_mv_from_fullmv(&best_fmv);
            let mut sub_mv = MV {
                row: best_fmv.row,
                col: best_fmv.col,
            };
            match p.motion_mode {
                0 => {
                    if p.use_accurate_subpel {
                        let try_second = fmv_as_int(second_best_fmv) != invalid_int
                            && fmv_as_int(second_best_fmv) != fmv_as_int(best_fmv)
                            && p.disable_second <= 1;
                        let SingleMsRes::Subpel(ok, best_mv_var, out_mv, _) = host(
                            SingleMsOp::SubpelFind(true, subpel_start_mv, true),
                            tpl_cands,
                        ) else {
                            unreachable!();
                        };
                        c_assert!(
                            ok,
                            c"av1_is_subpelmv_in_range(&ms_params.mv_limits, subpel_start_mv)",
                            c"upstream/aom/av1/encoder/motion_search_facade.c",
                            411,
                            c"av1_single_motion_search"
                        );
                        sub_mv = out_mv;
                        if try_second {
                            let s2 = get_mv_from_fullmv(&second_best_fmv);
                            let SingleMsRes::Subpel(ok2, this_var, this_mv2, sse2) =
                                host(SingleMsOp::SubpelFind(false, s2, true), tpl_cands)
                            else {
                                unreachable!();
                            };
                            if ok2 {
                                if p.disable_second == 0 && this_var != i32::MAX {
                                    let SingleMsRes::Rd(r1, d1) =
                                        host(SingleMsOp::EvalRd(sub_mv), tpl_cands)
                                    else {
                                        unreachable!();
                                    };
                                    let SingleMsRes::I32(mr1) =
                                        host(SingleMsOp::MvCost(sub_mv), tpl_cands)
                                    else {
                                        unreachable!();
                                    };
                                    let rd1 = rd_cost(p.rdmult, mr1 + r1, d1);
                                    let SingleMsRes::Rd(r2, d2) =
                                        host(SingleMsOp::EvalRd(this_mv2), tpl_cands)
                                    else {
                                        unreachable!();
                                    };
                                    let SingleMsRes::I32(mr2) =
                                        host(SingleMsOp::MvCost(this_mv2), tpl_cands)
                                    else {
                                        unreachable!();
                                    };
                                    let rd2 = rd_cost(p.rdmult, r2 + mr2, d2);
                                    if rd2 < rd1 {
                                        sub_mv = this_mv2;
                                        host(SingleMsOp::SetPredSse(sse2), tpl_cands);
                                    }
                                } else if this_var < best_mv_var {
                                    sub_mv = this_mv2;
                                    host(SingleMsOp::SetPredSse(sse2), tpl_cands);
                                }
                            }
                        }
                    } else {
                        let SingleMsRes::Subpel(ok, _, out_mv, _) = host(
                            SingleMsOp::SubpelFind(true, subpel_start_mv, false),
                            tpl_cands,
                        ) else {
                            unreachable!();
                        };
                        c_assert!(
                            ok,
                            c"av1_is_subpelmv_in_range(&ms_params.mv_limits, subpel_start_mv)",
                            c"upstream/aom/av1/encoder/motion_search_facade.c",
                            411,
                            c"av1_single_motion_search"
                        );
                        sub_mv = out_mv;
                    }
                }
                1 => {
                    let SingleMsRes::Subpel(ok, _, out_mv, _) =
                        host(SingleMsOp::ObmcSubpel(subpel_start_mv), tpl_cands)
                    else {
                        unreachable!();
                    };
                    c_assert!(
                        ok,
                        c"av1_is_subpelmv_in_range(&ms_params.mv_limits, subpel_start_mv)",
                        c"upstream/aom/av1/encoder/motion_search_facade.c",
                        411,
                        c"av1_single_motion_search"
                    );
                    sub_mv = out_mv;
                }
                _ => {
                    c_assert!(
                        false,
                        c"0 && \"Invalid motion mode!\\n\"",
                        c"upstream/aom/av1/encoder/motion_search_facade.c",
                        496,
                        c"av1_single_motion_search"
                    );
                }
            }
            best_out = BestMvOut::Sub(sub_mv);

            if p.skip_newmv_drl >= 1
                && p.has_args
                && p.motion_mode == SIMPLE_TRANSLATION as i32
                && mv_as_int(sub_mv) != invalid_int
            {
                let SingleMsRes::I32(rate) = host(SingleMsOp::MvCost(sub_mv), tpl_cands) else {
                    unreachable!();
                };
                best_mv_rate = rate;
                mv_rate_calculated = true;
                host(
                    SingleMsOp::CheckSubpelDrl(
                        i32::from(p.mbmi_ref_mv_idx),
                        mv_as_int(sub_mv),
                        best_mv_rate,
                    ),
                    tpl_cands,
                );
            }
        }

        let final_rate = if mv_rate_calculated {
            best_mv_rate
        } else {
            let mv_for_cost = match best_out {
                BestMvOut::Sub(m) => m,
                BestMvOut::Full(f) => MV {
                    row: f.row,
                    col: f.col,
                },
                BestMvOut::Invalid => unreachable!(),
            };
            let SingleMsRes::I32(r) = host(SingleMsOp::MvCost(mv_for_cost), tpl_cands) else {
                unreachable!();
            };
            r
        };
        (best_out, final_rate)
    }

    #[inline(always)]
    pub(super) fn joint_motion_search_core(
        has_second_ref: bool,
        scaled_dims_ok: [bool; 2],
        cur_mv: &mut [MV; 2],
        allow_second_mv: bool,
        joint_me_num_refine_iter: i32,
        force_integer: bool,
        mut run_full: impl FnMut(usize, [MV; 2]) -> (i32, FULLPEL_MV, FULLPEL_MV),
        mut run_subpel: impl FnMut(usize, MV, bool) -> (bool, i32, MV),
        mut restore_id: impl FnMut(usize),
    ) -> i32 {
        c_assert!(
            has_second_ref,
            c"has_second_ref(mbmi)",
            c"upstream/aom/av1/encoder/motion_search_facade.c",
            559,
            c"av1_joint_motion_search"
        );
        let init_mv = *cur_mv;
        let mut last_besterr = [i32::MAX, i32::MAX];
        for ite in 0..(2 * joint_me_num_refine_iter) {
            let id = (ite % 2) as usize;
            let other = 1 - id;
            if joint_refine_should_break(
                ite,
                mv_as_int(cur_mv[other]),
                mv_as_int(init_mv[other]),
                mv_as_int(cur_mv[id]),
                mv_as_int(init_mv[id]),
                cur_mv[id],
                init_mv[id],
            ) {
                break;
            }
            c_assert!(
                scaled_dims_ok[0],
                c"IMPLIES(scaled_ref_frame[0] != NULL, cm->width == scaled_ref_frame[0]->y_crop_width && cm->height == scaled_ref_frame[0]->y_crop_height)",
                c"upstream/aom/av1/encoder/motion_search_facade.c",
                625,
                c"av1_joint_motion_search"
            );
            c_assert!(
                scaled_dims_ok[1],
                c"IMPLIES(scaled_ref_frame[1] != NULL, cm->width == scaled_ref_frame[1]->y_crop_width && cm->height == scaled_ref_frame[1]->y_crop_height)",
                c"upstream/aom/av1/encoder/motion_search_facade.c",
                628,
                c"av1_joint_motion_search"
            );
            let (mut bestsme, best_fmv, second_best_fmv) = run_full(id, *cur_mv);
            let try_second = fmv_as_int(second_best_fmv) != INVALID_MV as u32
                && fmv_as_int(second_best_fmv) != fmv_as_int(best_fmv)
                && allow_second_mv;
            let mut best_mv = if force_integer {
                get_mv_from_fullmv(&best_fmv)
            } else {
                MV {
                    row: best_fmv.row,
                    col: best_fmv.col,
                }
            };
            if bestsme < i32::MAX && !force_integer {
                let s1 = get_mv_from_fullmv(&best_fmv);
                let (ok, sme, out_mv) = run_subpel(id, s1, true);
                c_assert!(
                    ok,
                    c"av1_is_subpelmv_in_range(&ms_params.mv_limits, start_mv)",
                    c"upstream/aom/av1/encoder/motion_search_facade.c",
                    727,
                    c"av1_joint_motion_search"
                );
                bestsme = sme;
                best_mv = out_mv;
                if try_second {
                    let s2 = get_mv_from_fullmv(&second_best_fmv);
                    let (ok2, sme2, out_mv2) = run_subpel(id, s2, false);
                    if ok2 && sme2 < bestsme {
                        best_mv = out_mv2;
                        bestsme = sme2;
                    }
                }
            }
            restore_id(id);
            if bestsme >= last_besterr[id] {
                break;
            }
            cur_mv[id] = best_mv;
            last_besterr[id] = bestsme;
        }
        last_besterr[0].min(last_besterr[1])
    }

    #[inline]
    pub(super) fn assert_compound_single_refs(ref_frames: [MV_REFERENCE_FRAME; 2], ref_idx: i32) {
        c_assert!(
            i32::from(ref_frames[1]) > INTRA_FRAME
                || (ref_idx == 0 && is_interintra_mode(ref_frames)),
            c"has_second_ref(mbmi) || (ref_idx == 0 && is_interintra_mode(mbmi))",
            c"upstream/aom/av1/encoder/motion_search_facade.c",
            792,
            c"av1_compound_single_motion_search"
        );
    }

    #[inline]
    pub(super) fn assert_subpel_in_range(ok: bool, line: u32, func: &'static ::core::ffi::CStr) {
        c_assert!(
            ok,
            c"av1_is_subpelmv_in_range(&ms_params.mv_limits, start_mv)",
            c"upstream/aom/av1/encoder/motion_search_facade.c",
            line,
            func
        );
    }

    #[inline]
    pub(super) fn assert_interinter_has_second(ok: bool) {
        c_assert!(
            ok,
            c"has_second_ref(xd->mi[0])",
            c"upstream/aom/av1/encoder/motion_search_facade.c",
            936,
            c"compound_single_motion_search_interinter"
        );
    }

    #[inline]
    pub(super) fn assert_simple_ms_preconditions(num_planes: i32, intra_only: bool) {
        c_assert!(
            num_planes == 1,
            c"num_planes == 1 && \"Currently simple_motion_search only supports luma plane\"",
            c"upstream/aom/av1/encoder/motion_search_facade.c",
            1022,
            c"av1_simple_motion_search_sse_var"
        );
        c_assert!(
            !intra_only,
            c"!frame_is_intra_only(&cpi->common) && \"Simple motion search only enabled for non-key frames\"",
            c"upstream/aom/av1/encoder/motion_search_facade.c",
            1024,
            c"av1_simple_motion_search_sse_var"
        );
    }

    #[inline]
    pub(super) fn default_fullpel_stats() -> FULLPEL_MV_STATS {
        FULLPEL_MV_STATS {
            err_cost: 0,
            distortion: 0,
            sse: 0,
        }
    }

    #[inline]
    pub(super) fn default_frac_list() -> [int_mv; 3] {
        [int_mv {
            as_int: INVALID_MV as u32,
        }; 3]
    }

    #[inline]
    pub(super) fn default_tpl_cands() -> [TplCand; 65] {
        [TplCand {
            fmv: FULLPEL_MV { row: 0, col: 0 },
            valid: false,
            weight: 0,
        }; 65]
    }

    #[inline]
    pub(super) fn best_mv_to_int_mv(out: BestMvOut) -> int_mv {
        match out {
            BestMvOut::Invalid => int_mv {
                as_int: INVALID_MV as u32,
            },
            BestMvOut::Full(f) => int_mv { as_fullmv: f },
            BestMvOut::Sub(m) => int_mv { as_mv: m },
        }
    }

    #[inline]
    pub(super) fn backup_pre_planes(
        planes: &[MACROBLOCKD_PLANE; 3],
        ref_idx: usize,
        num_planes: usize,
    ) -> [buf_2d; 3] {
        let mut bak = [default_buf_2d(); 3];
        for i in 0..num_planes {
            bak[i] = planes[i].pre[ref_idx];
        }
        bak
    }

    #[inline]
    pub(super) fn restore_pre_planes(
        planes: &mut [MACROBLOCKD_PLANE; 3],
        ref_idx: usize,
        num_planes: usize,
        bak: &[buf_2d; 3],
    ) {
        for i in 0..num_planes {
            planes[i].pre[ref_idx] = bak[i];
        }
    }

    #[inline]
    pub(super) fn dst_buffer_set(planes: &[MACROBLOCKD_PLANE; 3]) -> BUFFER_SET {
        BUFFER_SET {
            plane: [planes[0].dst.buf, planes[1].dst.buf, planes[2].dst.buf],
            stride: [
                planes[0].dst.stride,
                planes[1].dst.stride,
                planes[2].dst.stride,
            ],
        }
    }

    #[inline]
    pub(super) fn tpl_grid_params(
        bsize: BLOCK_SIZE,
        sb_size: BLOCK_SIZE,
        tpl_bsize_1d: u8,
        tpl_stride: i32,
        mi_row: i32,
        mi_col: i32,
        ref_0: i32,
    ) -> (i32, i32, i32, i32, usize) {
        let tb = convert_length_to_bsize(i32::from(tpl_bsize_1d));
        let tw = i32::from(mi_size_wide[tb as usize]);
        let th = i32::from(mi_size_high[tb as usize]);
        let nw = i32::from(mi_size_wide[bsize as usize]) / tw;
        let nh = i32::from(mi_size_high[bsize as usize]) / th;
        let sb = sb_size as usize;
        let start = ((mi_row % i32::from(mi_size_high[sb])) / th) * tpl_stride
            + (mi_col % i32::from(mi_size_wide[sb])) / tw;
        (nw, nh, start, tpl_stride, (ref_0 - LAST_FRAME) as usize)
    }

    #[inline]
    pub(super) fn pack_tpl_cands(cands: &[TplCand], cnt: usize) -> [cand_mv_t; 65] {
        let mut raw = [cand_mv_t {
            fmv: int_mv { as_int: 0 },
            weight: 0,
        }; 65];
        for i in 0..cnt {
            raw[i] = cand_mv_t {
                fmv: int_mv {
                    as_fullmv: cands[i].fmv,
                },
                weight: cands[i].weight,
            };
        }
        raw
    }

    #[inline]
    pub(super) fn push_start_stack(args: &mut HandleInterModeArgs, fmv: FULLPEL_MV, ri: u8) {
        let n = args.start_mv_cnt as usize;
        args.start_mv_stack[n] = fmv;
        args.ref_mv_idx_stack[n] = ri;
        args.start_mv_cnt = (n + 1) as i32;
    }

    #[inline]
    pub(super) fn extract_single_ms_params(
        mbmi: &MB_MODE_INFO,
        ref_mv: MV,
        mbmi_mv0: MV,
        mv_sf: &MV_SPEED_FEATURES,
        skip_newmv_drl: i32,
        tpl_data_count: i32,
        rdmult: i32,
        has_args: bool,
        force_integer: bool,
    ) -> SingleMsParams {
        SingleMsParams {
            motion_mode: i32::from(mbmi.motion_mode),
            ref_mv,
            mbmi_mv0,
            mbmi_mode: i32::from(mbmi.mode),
            mbmi_ref_mv_idx: mbmi.ref_mv_idx(),
            has_second_ref: i32::from(mbmi.ref_frame[1]) > INTRA_FRAME,
            full_pixel_search_level: mv_sf.full_pixel_search_level,
            tpl_data_count,
            skip_startmv_level: mv_sf.skip_fullpel_search_using_startmv_refmv,
            skip_newmv_drl,
            has_args,
            force_integer,
            use_accurate_subpel: mv_sf.use_accurate_subpel_search != 0,
            disable_second: mv_sf.disable_second_mv,
            rdmult,
        }
    }

    #[inline]
    pub(super) fn ref_dim_matches(crop_w: i32, crop_h: i32, w: i32, h: i32) -> bool {
        w == crop_w && h == crop_h
    }

    #[inline]
    pub(super) fn setup_simple_ms_mbmi(mbmi: &mut MB_MODE_INFO, bsize: BLOCK_SIZE, ref_0: i32) {
        mbmi.bsize = bsize;
        mbmi.ref_frame = [ref_0 as _, NONE_FRAME as _];
        mbmi.motion_mode = SIMPLE_TRANSLATION as _;
        mbmi.interp_filters =
            crate::av1::common::filter::av1_broadcast_interp_filter(EIGHTTAP_REGULAR);
    }

    #[inline]
    pub(super) fn should_run_simple_subpel(
        bestsme: i32,
        force_int: bool,
        use_subpixel: i32,
        force_stop: SUBPEL_FORCE_STOP,
    ) -> bool {
        bestsme < i32::MAX
            && !force_int
            && use_subpixel != 0
            && i32::from(force_stop) != FULL_PEL as i32
    }

    #[inline]
    pub(super) fn joint_me_refine_iters(enable_fast_compound_mode_search: i32) -> i32 {
        if enable_fast_compound_mode_search == 2 {
            REDUCED_JOINT_ME_REFINE_ITER
        } else {
            NUM_JOINT_ME_REFINE_ITER
        }
    }
}

// SAFETY: caller guarantees `cpi` has initialized `mv_search_params.search_site_cfg`
// and `x` has valid `e_mbd.plane[0].pre[0].stride` and writable `search_site_cfg_buf`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_search_site_config(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    search_method: SEARCH_METHODS,
) -> *const search_site_config {
    let ref_stride = *(&raw const (*x).e_mbd.plane[0].pre[0].stride);
    let src_cfg = (&raw const (*cpi).mv_search_params.search_site_cfg[SS_CFG_SRC as usize])
        .cast::<search_site_config>();
    let lookahead_cfg = (&raw const (*cpi).mv_search_params.search_site_cfg
        [SS_CFG_LOOKAHEAD as usize])
        .cast::<search_site_config>();
    let src_stride = *(&raw const (*src_cfg).stride);
    let lookahead_stride = *(&raw const (*lookahead_cfg).stride);
    match core::select_search_site_config(ref_stride, src_stride, lookahead_stride, search_method) {
        core::SiteConfigSelection::Src => src_cfg,
        core::SiteConfigSelection::Lookahead => lookahead_cfg,
        core::SiteConfigSelection::LocalBuf { canonical_method } => {
            let local_buf = (&raw mut (*x).search_site_cfg_buf).cast::<search_site_config>();
            if ref_stride != *(&raw const (*local_buf.add(canonical_method as usize)).stride) {
                av1_refresh_search_site_config(local_buf, canonical_method, ref_stride);
            }
            local_buf
        }
    }
}

// SAFETY: caller guarantees `x` and `mv_sf` point to valid initialized structures.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_default_mv_search_method(
    x: *const MACROBLOCK,
    mv_sf: *const MV_SPEED_FEATURES,
    bsize: BLOCK_SIZE,
) -> SEARCH_METHODS {
    core::get_default_mv_search_method(
        *(&raw const (*mv_sf).search_method),
        *(&raw const (*mv_sf).use_bsize_dependent_search_method),
        bsize,
        *(&raw const (*x).qindex),
        *(&raw const (*x).content_state_sb.source_sad_nonrd),
    )
}

// SAFETY: callback for `qsort` on a `cand_mv_t` array; `a` and `b` point to
// initialized `cand_mv_t` elements.
unsafe extern "C-unwind" fn compare_weight(
    a: *const ::core::ffi::c_void,
    b: *const ::core::ffi::c_void,
) -> i32 {
    (*b.cast::<cand_mv_t>())
        .weight
        .cmp(&(*a.cast::<cand_mv_t>()).weight) as i32
}

// SAFETY: caller guarantees `cpi`, `xd`, and `sub_ms` are valid initialized
// pointers, and optional `st_p`, `sse_p`, and `frac_list` are valid when non-null.
#[inline]
#[allow(clippy::too_many_arguments)]
unsafe fn run_subpel_step(
    cpi: *const AV1_COMP,
    xd: *mut MACROBLOCKD,
    sub_ms: *const SUBPEL_MOTION_SEARCH_PARAMS,
    start: MV,
    st_p: *const FULLPEL_MV_STATS,
    sse_p: *mut u32,
    frac_list: *mut int_mv,
) -> (bool, i32, MV, u32) {
    let ok = av1_is_subpelmv_in_range(&raw const (*sub_ms).mv_limits, start) != 0;
    let (mut out_mv, mut dis, mut local_sse) = (MV { row: 0, col: 0 }, 0, 0u32);
    let var = if ok {
        let sp = if sse_p.is_null() {
            &raw mut local_sse
        } else {
            sse_p
        };
        (*cpi).mv_search_params.find_fractional_mv_step.unwrap()(
            xd,
            &raw const (*cpi).common,
            sub_ms,
            start,
            st_p,
            &raw mut out_mv,
            &raw mut dis,
            sp,
            frac_list,
        )
    } else {
        0
    };
    (ok, var, out_mv, local_sse)
}

// SAFETY: caller guarantees `cpi`, `x`, `rate_mv`, `best_mv`, and when used
// `mode_info` / `args` point to valid encoder structures for the calling thread.
// All shared `cpi`/`cm` fields are read via disjoint raw pointers.
pub unsafe extern "C-unwind" fn av1_single_motion_search(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    ref_idx: i32,
    rate_mv: *mut i32,
    search_range: i32,
    mode_info: *mut inter_mode_info,
    best_mv: *mut int_mv,
    args: *mut HandleInterModeArgs,
) {
    let (xd, cm, msp) = (
        &raw mut (*x).e_mbd,
        &raw const (*cpi).common,
        &raw const (*cpi).mv_search_params,
    );
    let (num_planes, mbmi, mv_costs) = (av1_num_planes(cm), *(*xd).mi, (*x).mv_costs);
    let (ref_0, mi_row, mi_col) = (
        i32::from((*mbmi).ref_frame[ref_idx as usize]),
        (*xd).mi_row,
        (*xd).mi_col,
    );
    let scaled_ref = av1_get_scaled_ref_frame(cpi, ref_0);
    let mut backup_yv12 = [core::default_buf_2d(); 3];
    if !scaled_ref.is_null() {
        backup_yv12 = core::backup_pre_planes(&(*xd).plane, ref_idx as usize, num_planes as usize);
        av1_setup_pre_planes(
            xd,
            ref_idx,
            scaled_ref,
            mi_row,
            mi_col,
            ::core::ptr::null(),
            num_planes,
        );
    }
    let mv_step = (*msp).mv_step_param;
    let mut step_param = if (*cpi).sf.mv_sf.auto_mv_step_size != 0 && (*cm).show_frame != 0 {
        (av1_init_search_range((*x).max_mv_context[ref_0 as usize] as i32) + mv_step) / 2
    } else {
        mv_step
    };
    let (ref_mv, mv_sf) = (av1_get_ref_mv(x, ref_idx).as_mv, &raw const (*cpi).sf.mv_sf);
    let search_method = av1_get_default_mv_search_method(x, mv_sf, bsize);
    let site_cfg = av1_get_search_site_config(cpi, x, search_method);
    if search_range < i32::MAX {
        let cfg = site_cfg.add(search_method_lookup[search_method as usize] as usize);
        step_param = core::adjust_step_param_for_search_range(
            step_param,
            search_range,
            (*cfg).num_search_steps,
            &(*cfg).radius,
        );
    }
    let fine = core::use_fine_search_interval(
        (*cpi).is_screen_content_type != 0,
        i32::from((*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize]),
        (*cpi).oxcf.speed,
    );
    let (nmv_jc, mv_cs) = (
        (&raw const (*mv_costs).nmv_joint_cost).cast::<i32>(),
        (*mv_costs).mv_cost_stack as *const *mut i32,
    );
    let params = core::extract_single_ms_params(
        &*mbmi,
        ref_mv,
        (*mbmi).mv[0].as_mv,
        &*mv_sf,
        (*cpi).sf.inter_sf.skip_newmv_in_drl,
        (*x).sb_enc.tpl_data_count,
        (*x).rdmult,
        !args.is_null(),
        (*cm).features.cur_frame_force_integer_mv,
    );
    let (mut tpl_cands, mut cost_list) = (core::default_tpl_cands(), [0i32; 5]);
    let (mut full_ms, mut sub_ms) = (
        core::default_fullpel_ms_params(),
        core::default_subpel_ms_params(),
    );
    let (mut best_stats, mut frac_list, mut bestsme_track) = (
        core::default_fullpel_stats(),
        core::default_frac_list(),
        i32::MAX,
    );
    let (res_mv, res_rate) =
        core::single_motion_search_core(&params, &mut tpl_cands, |op, cands| {
            use core::{SingleMsOp, SingleMsRes};
            match op {
                SingleMsOp::CollectTpl => {
                    let (nw, nh, start, ts, ro) = core::tpl_grid_params(
                        bsize,
                        (*(*cm).seq_params).sb_size,
                        (*(*cpi).ppi).tpl_data.tpl_bsize_1d,
                        (*x).sb_enc.tpl_stride,
                        mi_row,
                        mi_col,
                        ref_0,
                    );
                    let (cnt, total, sort) = core::collect_tpl_candidates(nw, nh, cands, |k, l| {
                        let m = (*x).sb_enc.tpl_mv[(start + k * ts + l) as usize][ro];
                        (m.as_int != INVALID_MV as u32).then_some(m.as_mv)
                    });
                    if sort {
                        let mut raw = core::pack_tpl_cands(cands, cnt);
                        qsort(
                            raw.as_mut_ptr().cast(),
                            cnt,
                            ::core::mem::size_of::<cand_mv_t>(),
                            Some(compare_weight),
                        );
                        for i in 0..cnt {
                            cands[i] = core::TplCand {
                                fmv: raw[i].fmv.as_fullmv,
                                valid: true,
                                weight: raw[i].weight,
                            };
                        }
                    }
                    SingleMsRes::Tpl(cnt, total)
                }
                SingleMsOp::ReadStartStack => SingleMsRes::I32((*args).start_mv_cnt),
                SingleMsOp::StackEntry(idx) => {
                    let ri = (*args).ref_mv_idx_stack[idx];
                    SingleMsRes::StackEnt(
                        ri,
                        (*(*args).single_newmv_valid.add(ri as usize))[ref_0 as usize] != 0,
                        (*args).start_mv_stack[idx],
                    )
                }
                SingleMsOp::StackRefMv(ri) => SingleMsRes::Mv(
                    av1_get_ref_mv_from_stack(
                        ref_idx,
                        (*mbmi).ref_frame.as_ptr(),
                        i32::from(ri),
                        &raw const (*x).mbmi_ext,
                    )
                    .as_mv,
                ),
                SingleMsOp::PushStartStack(fmv, ri) => {
                    core::push_start_stack(&mut *args, fmv, ri);
                    SingleMsRes::Unit
                }
                SingleMsOp::FullSearch(smv) => {
                    let (mut bm, mut sbm, mut st) =
                        (kZeroFullMv, kZeroFullMv, core::default_fullpel_stats());
                    av1_make_default_fullpel_ms_params(
                        &raw mut full_ms,
                        cpi,
                        x,
                        bsize,
                        &raw const ref_mv,
                        smv,
                        site_cfg,
                        search_method,
                        fine,
                    );
                    let sme = av1_full_pixel_search(
                        smv,
                        &raw mut full_ms,
                        step_param,
                        cond_cost_list(cpi, cost_list.as_mut_ptr()),
                        &raw mut bm,
                        &raw mut st,
                        &raw mut sbm,
                    );
                    if sme < bestsme_track {
                        (bestsme_track, best_stats) = (sme, st);
                    }
                    SingleMsRes::Full(sme, bm, sbm)
                }
                SingleMsOp::ObmcFullSearch(smv) => {
                    let mut bm = kZeroFullMv;
                    av1_make_default_fullpel_ms_params(
                        &raw mut full_ms,
                        cpi,
                        x,
                        bsize,
                        &raw const ref_mv,
                        smv,
                        site_cfg,
                        search_method,
                        fine,
                    );
                    SingleMsRes::Full(
                        av1_obmc_full_pixel_search(smv, &raw mut full_ms, step_param, &raw mut bm),
                        bm,
                        kZeroFullMv,
                    )
                }
                SingleMsOp::RestoreScaled => {
                    if !scaled_ref.is_null() {
                        core::restore_pre_planes(
                            &mut (*xd).plane,
                            ref_idx as usize,
                            num_planes as usize,
                            &backup_yv12,
                        );
                    }
                    SingleMsRes::Unit
                }
                SingleMsOp::MvCost(mv) => SingleMsRes::I32(av1_mv_bit_cost(
                    &raw const mv,
                    &raw const ref_mv,
                    nmv_jc,
                    mv_cs,
                    MV_COST_WEIGHT,
                )),
                SingleMsOp::DrlRecordAndCheck(ri, mv_int, rate, sme) => {
                    let cur = mode_info.offset(ri as isize);
                    (
                        (*cur).full_search_mv.as_int,
                        (*cur).full_mv_rate,
                        (*cur).full_mv_bestsme,
                    ) = (mv_int, rate, sme);
                    SingleMsRes::Bool((0..ri).any(|pi| {
                        let prev = mode_info.offset(pi as isize);
                        core::drl_fullpel_early_skip(
                            params.skip_newmv_drl,
                            mv_int,
                            rate,
                            sme,
                            (*cur).drl_cost,
                            (*prev).full_search_mv.as_int,
                            (*prev).full_mv_rate,
                            (*prev).full_mv_bestsme,
                            (*prev).drl_cost,
                        )
                    }))
                }
                SingleMsOp::SubpelInit => {
                    av1_make_default_subpel_ms_params(
                        &raw mut sub_ms,
                        cpi,
                        x,
                        bsize,
                        &raw const ref_mv,
                        cost_list.as_ptr(),
                    );
                    SingleMsRes::Unit
                }
                SingleMsOp::SubpelFind(primary, start, use_list) => {
                    let (st_p, sse_p) = if primary {
                        (
                            &raw const best_stats,
                            &raw mut (*x).pred_sse[ref_0 as usize],
                        )
                    } else {
                        (::core::ptr::null(), ::core::ptr::null_mut())
                    };
                    let fl = if use_list {
                        frac_list.as_mut_ptr()
                    } else {
                        ::core::ptr::null_mut()
                    };
                    let (ok, var, out_mv, sse) =
                        run_subpel_step(cpi, xd, &raw const sub_ms, start, st_p, sse_p, fl);
                    SingleMsRes::Subpel(ok, var, out_mv, sse)
                }
                SingleMsOp::EvalRd(mv) => {
                    let orig = core::dst_buffer_set(&(*xd).plane);
                    (*mbmi).mv[0].as_mv = mv;
                    av1_enc_build_inter_predictor(cm, xd, mi_row, mi_col, &orig, bsize, 0, 0);
                    let mut rds: RD_STATS = ::core::mem::zeroed();
                    av1_init_rd_stats(&raw mut rds);
                    av1_estimate_txfm_yrd(
                        cpi,
                        x,
                        &raw mut rds,
                        i64::MAX,
                        bsize,
                        max_txsize_rect_lookup[bsize as usize],
                    );
                    SingleMsRes::Rd(rds.rate, rds.dist)
                }
                SingleMsOp::ObmcSubpel(start) => {
                    let ok = av1_is_subpelmv_in_range(&raw const sub_ms.mv_limits, start) != 0;
                    let (mut out_mv, mut dis) = (MV { row: 0, col: 0 }, 0);
                    if ok {
                        av1_find_best_obmc_sub_pixel_tree_up(
                            xd,
                            cm,
                            &raw const sub_ms,
                            start,
                            ::core::ptr::null(),
                            &raw mut out_mv,
                            &raw mut dis,
                            &raw mut (*x).pred_sse[ref_0 as usize],
                            ::core::ptr::null_mut(),
                        );
                    }
                    SingleMsRes::Subpel(ok, 0, out_mv, 0)
                }
                SingleMsOp::SetPredSse(s) => {
                    (*x).pred_sse[ref_0 as usize] = s;
                    SingleMsRes::Unit
                }
                SingleMsOp::CheckSubpelDrl(ri, mv_int, rate) => {
                    let (valid, mvs, rates, cur_dc) = (
                        (*args).single_newmv_valid,
                        (*args).single_newmv,
                        (*args).single_newmv_rate,
                        (*mode_info.offset(ri as isize)).drl_cost,
                    );
                    for pi in 0..ri as isize {
                        if (*valid.offset(pi))[ref_0 as usize] != 0
                            && mv_int == (*mvs.offset(pi))[ref_0 as usize].as_int
                        {
                            let pmi = mode_info.offset(pi);
                            if (*pmi).skip != 0
                                || (*rates.offset(pi))[ref_0 as usize] + (*pmi).drl_cost
                                    <= rate + cur_dc
                            {
                                (*mode_info.offset(ri as isize)).skip = 1;
                                break;
                            }
                        }
                    }
                    SingleMsRes::Unit
                }
            }
        });
    *best_mv = core::best_mv_to_int_mv(res_mv);
    if res_rate >= 0 {
        *rate_mv = res_rate;
    }
}

// SAFETY: caller guarantees `cpi`, `x`, `cur_mv` (2 entries), `rate_mv`, and
// optional `mask` (at `mask_stride`) are valid for joint compound motion search.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_joint_motion_search(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    cur_mv: *mut int_mv,
    mask: *const u8,
    mask_stride: i32,
    rate_mv: *mut i32,
    allow_second_mv: i32,
    joint_me_num_refine_iter: i32,
    use_subpel_mv_cost_none: bool,
) -> i32 {
    let (cm, xd) = (&raw const (*cpi).common, &raw mut (*x).e_mbd);
    let (num_planes, mbmi) = (av1_num_planes(cm), *(*xd).mi);
    let (pw, ph) = (
        i32::from(block_size_wide[bsize as usize]),
        i32::from(block_size_high[bsize as usize]),
    );
    let (refs, mi_row, mi_col, bd) = (
        [
            i32::from((*mbmi).ref_frame[0]),
            i32::from((*mbmi).ref_frame[1]),
        ],
        (*xd).mi_row,
        (*xd).mi_col,
        (*xd).bd,
    );
    let scaled = [
        av1_get_scaled_ref_frame(cpi, refs[0]),
        av1_get_scaled_ref_frame(cpi, refs[1]),
    ];
    let dim_ok = |r: *const YV12_BUFFER_CONFIG| {
        r.is_null()
            || core::ref_dim_matches(
                (*r).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                (*r).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                (*cm).width,
                (*cm).height,
            )
    };
    let mut second_pred16 = MaybeUninit::<crate::platform::Aligned16<[u8; 32768]>>::uninit();
    let (second_pred, interp_f) = (
        get_buf_by_bd(xd, second_pred16.as_mut_ptr().cast::<u8>()),
        av1_broadcast_interp_filter(EIGHTTAP_REGULAR),
    );
    let mut cur = [(*cur_mv.add(0)).as_mv, (*cur_mv.add(1)).as_mv];
    let (ref_mv, live_rmv, orig_yv12, orig_sf) = (
        Cell::new([MV { row: 0, col: 0 }; 2]),
        Cell::new(MV { row: 0, col: 0 }),
        Cell::new(core::default_buf_2d()),
        Cell::new(::core::ptr::null::<scale_factors>()),
    );
    let mut sub_ms = core::default_subpel_ms_params();
    let best_err = core::joint_motion_search_core(
        refs[1] > INTRA_FRAME,
        [dim_ok(scaled[0]), dim_ok(scaled[1])],
        &mut cur,
        allow_second_mv != 0,
        joint_me_num_refine_iter,
        (*cm).features.cur_frame_force_integer_mv,
        |id, cmv| {
            let (other, mut bak, mut rmv) =
                (1 - id, [[core::default_buf_2d(); 3]; 2], ref_mv.get());
            for r in 0..2usize {
                rmv[r] = av1_get_ref_mv(x, r as i32).as_mv;
                if !scaled[r].is_null() {
                    bak[r] = core::backup_pre_planes(&(*xd).plane, r, num_planes as usize);
                    av1_setup_pre_planes(
                        xd,
                        r as i32,
                        scaled[r],
                        mi_row,
                        mi_col,
                        ::core::ptr::null(),
                        num_planes,
                    );
                }
            }
            ref_mv.set(rmv);
            let mut ip = core::default_inter_pred_params();
            av1_init_inter_params(
                &raw mut ip,
                pw,
                ph,
                mi_row * MI_SIZE,
                mi_col * MI_SIZE,
                0,
                0,
                bd,
                is_cur_buf_hbd(xd),
                0,
                &raw const (*cm).sf_identity,
                &raw const (*xd).plane[0].pre[other],
                interp_f,
            );
            ip.conv_params = get_conv_params(0, 0, bd);
            av1_enc_build_one_inter_predictor(second_pred, pw, &raw const cmv[other], &raw mut ip);
            if id != 0 {
                orig_yv12.set((*xd).plane[0].pre[0]);
                (*xd).plane[0].pre[0] = (*xd).plane[0].pre[id];
            }
            let mv_sf = &raw const (*cpi).sf.mv_sf;
            let sm = av1_get_default_mv_search_method(x, mv_sf, bsize);
            let (sites, sfmv) = (
                av1_get_search_site_config(cpi, x, sm),
                crate::av1::common::mv::core::get_fullmv_from_mv(&cmv[id]),
            );
            let (mut fms, mut st, mut bm, mut sbm) = (
                core::default_fullpel_ms_params(),
                core::default_fullpel_stats(),
                kZeroFullMv,
                kZeroFullMv,
            );
            av1_make_default_fullpel_ms_params(
                &raw mut fms,
                cpi,
                x,
                bsize,
                &raw const rmv[id],
                sfmv,
                sites,
                sm,
                0,
            );
            av1_set_ms_compound_refs(
                &raw mut fms.ms_buffers,
                second_pred,
                mask,
                mask_stride,
                id as i32,
            );
            let sme = if (*mv_sf).disable_extensive_joint_motion_search == 0
                && u32::from((*mbmi).interinter_comp.type_0) != COMPOUND_WEDGE
            {
                av1_full_pixel_search(
                    sfmv,
                    &raw mut fms,
                    5,
                    ::core::ptr::null_mut(),
                    &raw mut bm,
                    &raw mut st,
                    &raw mut sbm,
                )
            } else {
                let e = av1_refining_search_8p_c(&raw mut fms, sfmv, &raw mut bm);
                sbm = bm;
                e
            };
            if id != 0 {
                (*xd).plane[0].pre[0] = orig_yv12.get();
            }
            for r in 0..2usize {
                if !scaled[r].is_null() {
                    core::restore_pre_planes(&mut (*xd).plane, r, num_planes as usize, &bak[r]);
                }
            }
            if id != 0 {
                orig_yv12.set((*xd).plane[0].pre[0]);
                (*xd).plane[0].pre[0] = (*xd).plane[0].pre[id];
                orig_sf.set((*xd).block_ref_scale_factors[0]);
                (*xd).block_ref_scale_factors[0] = (*xd).block_ref_scale_factors[id];
            }
            (sme, bm, sbm)
        },
        |id, start, init| {
            if init {
                sub_ms = core::default_subpel_ms_params();
                live_rmv.set(ref_mv.get()[id]);
                av1_make_default_subpel_ms_params(
                    &raw mut sub_ms,
                    cpi,
                    x,
                    bsize,
                    live_rmv.as_ptr().cast_const(),
                    ::core::ptr::null(),
                );
                av1_set_ms_compound_refs(
                    &raw mut sub_ms.var_params.ms_buffers,
                    second_pred,
                    mask,
                    mask_stride,
                    id as i32,
                );
                sub_ms.forced_stop = EIGHTH_PEL as SUBPEL_FORCE_STOP;
                if use_subpel_mv_cost_none {
                    sub_ms.mv_cost_params.mv_cost_type = MV_COST_NONE as MV_COST_TYPE;
                }
            }
            let (ok, sme, out_mv, _) = run_subpel_step(
                cpi,
                xd,
                &raw const sub_ms,
                start,
                ::core::ptr::null(),
                ::core::ptr::null_mut(),
                ::core::ptr::null_mut(),
            );
            (ok, sme, out_mv)
        },
        |id| {
            if id != 0 {
                ((*xd).plane[0].pre[0], (*xd).block_ref_scale_factors[0]) =
                    (orig_yv12.get(), orig_sf.get());
            }
        },
    );
    ((*cur_mv.add(0)).as_mv, (*cur_mv.add(1)).as_mv) = (cur[0], cur[1]);
    let mc = (*x).mv_costs;
    let (jc, cs) = (
        (&raw const (*mc).nmv_joint_cost).cast::<i32>(),
        (*mc).mv_cost_stack as *const *mut i32,
    );
    *rate_mv = (0..2)
        .map(|r| {
            let rm = av1_get_ref_mv(x, r);
            av1_mv_bit_cost(
                &raw const cur[r as usize],
                &raw const rm.as_mv,
                jc,
                cs,
                MV_COST_WEIGHT,
            )
        })
        .sum();
    best_err
}

// SAFETY: caller guarantees `cpi`, `x`, `this_mv`, `second_pred`, optional
// `mask`, and `rate_mv` are valid for single-reference compound motion search.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_compound_single_motion_search(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    this_mv: *mut MV,
    second_pred: *const u8,
    mask: *const u8,
    mask_stride: i32,
    rate_mv: *mut i32,
    ref_idx: i32,
) -> i32 {
    let (cm, xd) = (&raw const (*cpi).common, &raw mut (*x).e_mbd);
    let (num_planes, mbmi, pd) = (av1_num_planes(cm), *(*xd).mi, &raw mut (*xd).plane[0]);
    let ref_frames = (*mbmi).ref_frame;
    core::assert_compound_single_refs(ref_frames, ref_idx);
    let (ref_mv, scaled) = (
        av1_get_ref_mv(x, ref_idx),
        av1_get_scaled_ref_frame(cpi, i32::from(ref_frames[ref_idx as usize])),
    );
    let (mut bak, mut orig_yv12, mut orig_sf) = (
        [core::default_buf_2d(); 3],
        core::default_buf_2d(),
        ::core::ptr::null(),
    );
    if ref_idx != 0 {
        orig_yv12 = (*pd).pre[0];
        (*pd).pre[0] = (*pd).pre[ref_idx as usize];
    }
    if !scaled.is_null() {
        bak = core::backup_pre_planes(&(*xd).plane, ref_idx as usize, num_planes as usize);
        av1_setup_pre_planes(
            xd,
            0,
            scaled,
            (*xd).mi_row,
            (*xd).mi_col,
            ::core::ptr::null(),
            num_planes,
        );
    }
    let sm = av1_get_default_mv_search_method(x, &raw const (*cpi).sf.mv_sf, bsize);
    let (sites, sfmv) = (
        av1_get_search_site_config(cpi, x, sm),
        crate::av1::common::mv::core::get_fullmv_from_mv(&*this_mv),
    );
    let (mut fms, mut st, mut best_mv) = (
        core::default_fullpel_ms_params(),
        core::default_fullpel_stats(),
        int_mv { as_int: 0 },
    );
    av1_make_default_fullpel_ms_params(
        &raw mut fms,
        cpi,
        x,
        bsize,
        &raw const ref_mv.as_mv,
        sfmv,
        sites,
        sm,
        0,
    );
    av1_set_ms_compound_refs(
        &raw mut fms.ms_buffers,
        second_pred,
        mask,
        mask_stride,
        ref_idx,
    );
    let mut bestsme = av1_full_pixel_search(
        sfmv,
        &raw mut fms,
        5,
        ::core::ptr::null_mut(),
        &raw mut best_mv.as_fullmv,
        &raw mut st,
        ::core::ptr::null_mut(),
    );
    if !scaled.is_null() {
        core::restore_pre_planes(&mut (*xd).plane, 0, num_planes as usize, &bak);
    }
    if ref_idx != 0 {
        orig_sf = (*xd).block_ref_scale_factors[0];
        (*xd).block_ref_scale_factors[0] = (*xd).block_ref_scale_factors[ref_idx as usize];
    }
    if (*cm).features.cur_frame_force_integer_mv {
        best_mv.as_mv = crate::av1::common::mv::core::get_mv_from_fullmv(&best_mv.as_fullmv);
    } else if bestsme < i32::MAX {
        let mut sms = core::default_subpel_ms_params();
        av1_make_default_subpel_ms_params(
            &raw mut sms,
            cpi,
            x,
            bsize,
            &raw const ref_mv.as_mv,
            ::core::ptr::null(),
        );
        av1_set_ms_compound_refs(
            &raw mut sms.var_params.ms_buffers,
            second_pred,
            mask,
            mask_stride,
            ref_idx,
        );
        sms.forced_stop = EIGHTH_PEL as SUBPEL_FORCE_STOP;
        let smv = crate::av1::common::mv::core::get_mv_from_fullmv(&best_mv.as_fullmv);
        let (ok, var, out_mv, _) = run_subpel_step(
            cpi,
            xd,
            &raw const sms,
            smv,
            &raw const st,
            ::core::ptr::null_mut(),
            ::core::ptr::null_mut(),
        );
        core::assert_subpel_in_range(ok, 871, c"av1_compound_single_motion_search");
        (bestsme, best_mv.as_mv) = (var, out_mv);
    }
    if ref_idx != 0 {
        ((*pd).pre[0], (*xd).block_ref_scale_factors[0]) = (orig_yv12, orig_sf);
    }
    if bestsme < i32::MAX {
        *this_mv = best_mv.as_mv;
    }
    let mc = (*x).mv_costs;
    *rate_mv = av1_mv_bit_cost(
        this_mv,
        &raw const ref_mv.as_mv,
        (&raw const (*mc).nmv_joint_cost).cast(),
        (*mc).mv_cost_stack as *const *mut i32,
        MV_COST_WEIGHT,
    );
    bestsme
}

// SAFETY: caller guarantees `cpi`, `x`, and `cur_mv` (2 entries) are valid for
// inter-inter compound motion search.
pub unsafe extern "C-unwind" fn av1_interinter_compound_motion_search(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    cur_mv: *const int_mv,
    bsize: BLOCK_SIZE,
    this_mode: PREDICTION_MODE,
) -> i32 {
    let xd = &raw mut (*x).e_mbd;
    let mbmi = *(*xd).mi;
    let (mut tmp_mv, mut tmp_rate) = ([*cur_mv.add(0), *cur_mv.add(1)], 0);
    (*mbmi).interinter_comp.seg_mask =
        if u32::from((*mbmi).interinter_comp.type_0) == COMPOUND_AVERAGE {
            ::core::ptr::null_mut()
        } else {
            (*xd).seg_mask
        };
    let Some(which) = core::interinter_compound_which(this_mode) else {
        return 0;
    };
    let (pw, ph, mask) = (
        i32::from(block_size_wide[bsize as usize]),
        i32::from(block_size_high[bsize as usize]),
        av1_get_compound_type_mask(&raw const (*mbmi).interinter_comp, (*mbmi).bsize),
    );
    if which == 0 || which == 1 {
        core::assert_interinter_has_second(i32::from((*mbmi).ref_frame[1]) > INTRA_FRAME);
        let mut sp16 = MaybeUninit::<crate::platform::Aligned16<[u16; 16384]>>::uninit();
        let hbd = is_cur_buf_hbd(xd);
        let sp = if hbd != 0 {
            ((sp16.as_mut_ptr() as usize) >> 1) as *mut u8
        } else {
            sp16.as_mut_ptr().cast()
        };
        let (cm, pd, other) = (
            &raw const (*cpi).common,
            &raw const (*xd).plane[0],
            usize::from(which == 0),
        );
        let (ss_x, ss_y, ref_yv) = ((*pd).subsampling_x, (*pd).subsampling_y, (*pd).pre[other]);
        let (mut sf, mut ip) = (::core::mem::zeroed(), core::default_inter_pred_params());
        av1_setup_scale_factors_for_frame(
            &raw mut sf,
            ref_yv.width,
            ref_yv.height,
            (*cm).width,
            (*cm).height,
        );
        av1_init_inter_params(
            &raw mut ip,
            pw,
            ph,
            ((*xd).mi_row * MI_SIZE) >> ss_y,
            ((*xd).mi_col * MI_SIZE) >> ss_x,
            ss_x,
            ss_y,
            (*xd).bd,
            hbd,
            0,
            &raw const sf,
            &raw const ref_yv,
            (*mbmi).interp_filters,
        );
        ip.conv_params = get_conv_params(0, 0, (*xd).bd);
        av1_enc_build_one_inter_predictor(sp, pw, &raw const tmp_mv[other].as_mv, &raw mut ip);
        av1_compound_single_motion_search(
            cpi,
            x,
            bsize,
            &raw mut tmp_mv[which as usize].as_mv,
            sp,
            mask,
            pw,
            &raw mut tmp_rate,
            which,
        );
        (*mbmi).mv[which as usize] = tmp_mv[which as usize];
    } else {
        let iter = core::joint_me_refine_iters((*cpi).sf.inter_sf.enable_fast_compound_mode_search);
        av1_joint_motion_search(
            cpi,
            x,
            bsize,
            tmp_mv.as_mut_ptr(),
            mask,
            pw,
            &raw mut tmp_rate,
            i32::from((*cpi).sf.mv_sf.disable_second_mv == 0),
            iter,
            false,
        );
        ((*mbmi).mv[0], (*mbmi).mv[1]) = (tmp_mv[0], tmp_mv[1]);
    }
    tmp_rate
}

// SAFETY: caller guarantees `cpi`, `x`, `sse`, and `var` are valid for luma
// simple motion search on a non-intra frame (`num_planes == 1`).
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_simple_motion_search_sse_var(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    ref_0: i32,
    start_mv: FULLPEL_MV,
    num_planes: i32,
    use_subpixel: i32,
    sse: *mut u32,
    var: *mut u32,
) -> int_mv {
    let (cm, xd) = (&raw mut (*cpi).common, &raw mut (*x).e_mbd);
    core::assert_simple_ms_preconditions(num_planes, frame_is_intra_only(cm) != 0);
    set_offsets_for_motion_search(cpi, x, mi_row, mi_col, bsize);
    let mbmi = *(*xd).mi;
    core::setup_simple_ms_mbmi(&mut *mbmi, bsize, ref_0);
    let (yv12, scaled, mut bak) = (
        get_ref_frame_yv12_buf(cm, ref_0 as _),
        av1_get_scaled_ref_frame(cpi, ref_0),
        core::default_buf_2d(),
    );
    av1_setup_pre_planes(
        xd,
        0,
        yv12,
        mi_row,
        mi_col,
        get_ref_scale_factors(cm, ref_0 as _),
        num_planes,
    );
    set_ref_ptrs(cm, xd, ref_0 as _, NONE_FRAME as _);
    if !scaled.is_null() {
        bak = (*xd).plane[0].pre[0];
        av1_setup_pre_planes(
            xd,
            0,
            scaled,
            mi_row,
            mi_col,
            ::core::ptr::null(),
            num_planes,
        );
    }
    let mv_sf = &raw const (*cpi).sf.mv_sf;
    let sm = av1_get_default_mv_search_method(x, mv_sf, bsize);
    let sites = av1_get_search_site_config(cpi, x, sm);
    let fine = core::use_fine_search_interval(
        (*cpi).is_screen_content_type != 0,
        i32::from((*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize]),
        (*cpi).oxcf.speed,
    );
    let (mut fms, mut cost_list, mut best_mv, mut st) = (
        core::default_fullpel_ms_params(),
        [0i32; 5],
        int_mv { as_int: 0 },
        core::default_fullpel_stats(),
    );
    av1_make_default_fullpel_ms_params(
        &raw mut fms,
        cpi,
        x,
        bsize,
        &raw const kZeroMv,
        start_mv,
        sites,
        sm,
        fine,
    );
    let step = core::simple_motion_step_param(
        (*cpi).mv_search_params.mv_step_param,
        (*cpi).sf.part_sf.simple_motion_search_reduce_search_steps,
    );
    let bestsme = av1_full_pixel_search(
        start_mv,
        &raw mut fms,
        step,
        cond_cost_list(cpi, cost_list.as_mut_ptr()),
        &raw mut best_mv.as_fullmv,
        &raw mut st,
        ::core::ptr::null_mut(),
    );
    if !scaled.is_null() {
        (*xd).plane[0].pre[0] = bak;
    }
    if core::should_run_simple_subpel(
        bestsme,
        (*cm).features.cur_frame_force_integer_mv,
        use_subpixel,
        (*mv_sf).simple_motion_subpel_force_stop,
    ) {
        let mut sms = core::default_subpel_ms_params();
        av1_make_default_subpel_ms_params(
            &raw mut sms,
            cpi,
            x,
            bsize,
            &raw const kZeroMv,
            cost_list.as_ptr(),
        );
        sms.forced_stop = (*mv_sf).simple_motion_subpel_force_stop;
        let smv = crate::av1::common::mv::core::get_mv_from_fullmv(&best_mv.as_fullmv);
        let (ok, _, out_mv, _) = run_subpel_step(
            cpi,
            xd,
            &raw const sms,
            smv,
            &raw const st,
            &raw mut (*x).pred_sse[ref_0 as usize],
            ::core::ptr::null_mut(),
        );
        core::assert_subpel_in_range(ok, 1095, c"av1_simple_motion_search_sse_var");
        best_mv.as_mv = out_mv;
        (*mbmi).mv[0] = best_mv;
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
        *var = (*(*cpi).ppi).fn_ptr[bsize as usize].vf.unwrap()(
            (*x).plane[0].src.buf,
            (*x).plane[0].src.stride,
            (*xd).plane[0].dst.buf,
            (*xd).plane[0].dst.stride,
            sse,
        );
    } else {
        best_mv.as_mv = crate::av1::common::mv::core::get_mv_from_fullmv(&best_mv.as_fullmv);
        (*var, *sse) = (st.distortion, st.sse);
    }
    best_mv
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faster_and_default_search_methods() {
        assert_eq!(
            core::get_faster_search_method(NSTEP as SEARCH_METHODS),
            DIAMOND as SEARCH_METHODS
        );
        assert_eq!(
            core::get_faster_search_method(DIAMOND as SEARCH_METHODS),
            BIGDIA as SEARCH_METHODS
        );
        assert_eq!(
            core::get_default_mv_search_method(
                DIAMOND as SEARCH_METHODS,
                2,
                BLOCK_64X64,
                100,
                kLowSad
            ),
            BIGDIA as SEARCH_METHODS
        );
        assert_eq!(
            core::get_default_mv_search_method(
                DIAMOND as SEARCH_METHODS,
                2,
                BLOCK_32X32,
                100,
                kLowSad
            ),
            DIAMOND as SEARCH_METHODS
        );
    }

    #[test]
    fn tpl_candidate_dedup_and_weight_counting() {
        let mut cands = [core::TplCand {
            fmv: FULLPEL_MV { row: 0, col: 0 },
            valid: false,
            weight: 0,
        }; 65];
        cands[0] = core::TplCand {
            fmv: FULLPEL_MV { row: 0, col: 0 },
            valid: true,
            weight: 0,
        };
        let (cnt, total, needs_sort) = core::collect_tpl_candidates(2, 2, &mut cands, |k, l| {
            if k == 0 && l == 0 {
                Some(MV { row: 0, col: 0 })
            } else {
                Some(MV { row: 80, col: 0 })
            }
        });
        assert_eq!(cnt, 2);
        assert_eq!(total, 8);
        assert!(!needs_sort);
        assert_eq!(cands[0].weight, 5);
        assert_eq!(cands[1].weight, 3);
        assert_eq!(cands[1].fmv.row, 10);
    }

    #[test]
    fn step_param_drl_and_joint_break_helpers() {
        let radii = [1, 2, 4, 8, 16, 32];
        assert_eq!(core::adjust_step_param_for_search_range(0, 4, 6, &radii), 2);
        assert_eq!(core::adjust_step_param_for_search_range(0, 0, 6, &radii), 6);
        assert!(core::drl_fullpel_early_skip(
            2, 42, 10, 100, 5, 42, 8, 100, 4
        ));
        assert!(!core::drl_fullpel_early_skip(
            2, 42, 10, 100, 5, 99, 8, 100, 4
        ));
        assert!(core::joint_refine_should_break(
            2,
            10,
            10,
            100,
            101,
            MV { row: 17, col: 8 },
            MV { row: 16, col: 15 },
        ));
    }

    #[test]
    fn joint_motion_search_live_rmv_outlives_subpel_init_and_reprobe() {
        let mut cur = [MV { row: 8, col: 0 }, MV { row: 0, col: 8 }];
        let ref_mv = Cell::new([MV { row: 16, col: -8 }, MV { row: -24, col: 32 }]);
        let live_rmv = Cell::new(MV { row: 0, col: 0 });
        let mut sub_ms = core::default_subpel_ms_params();
        let mut observed = Vec::new();

        let best = core::joint_motion_search_core(
            true,
            [true, true],
            &mut cur,
            true,
            2,
            false,
            |id, _cmv| {
                let b = FULLPEL_MV {
                    row: (id as i16) + 1,
                    col: 2,
                };
                let sb = FULLPEL_MV {
                    row: (id as i16) + 3,
                    col: 4,
                };
                (500 - (id as i32) * 10, b, sb)
            },
            |id, start, init| {
                if init {
                    sub_ms = core::default_subpel_ms_params();
                    live_rmv.set(ref_mv.get()[id]);
                    sub_ms.mv_cost_params.ref_mv = live_rmv.as_ptr().cast_const();
                }
                // SAFETY: `live_rmv` is declared alongside `sub_ms` at function
                // scope and outlives both `init == true` and subsequent
                // `init == false` second-best probes without intervening writes.
                let seen = unsafe { *sub_ms.mv_cost_params.ref_mv };
                observed.push((id, init, seen));
                let err = if init {
                    200 - (observed.len() as i32) * 10
                } else {
                    150 - (observed.len() as i32) * 10
                };
                (true, err, start)
            },
            |_id| {},
        );

        assert!(best < 200);
        // Must have exercised both `init == true` and `init == false` probes across both ids.
        assert!(observed.iter().any(|&(id, init, _)| id == 0 && init));
        assert!(observed.iter().any(|&(id, init, _)| id == 0 && !init));
        assert!(observed.iter().any(|&(id, init, _)| id == 1 && init));
        assert!(observed.iter().any(|&(id, init, _)| id == 1 && !init));
        let expected = ref_mv.get();
        for &(id, _init, seen) in &observed {
            assert_eq!(seen.row, expected[id].row);
            assert_eq!(seen.col, expected[id].col);
        }
    }

    #[cfg(all(feature = "encode", not(miri)))]
    #[test]
    fn multi_frame_good_quality_compound_joint_motion_search() {
        use crate::{
            EncodeConfig, EncodeFlags, Encoder, EncoderControl, Frame, Packet, PixelFormat,
            RateControlMode, Usage,
        };

        let (w, h) = (64usize, 64usize);
        let mut cfg = EncodeConfig::default_for(Usage::GoodQuality).unwrap();
        cfg.set_size(w as u32, h as u32)
            .set_threads(1)
            .set_limit(10)
            .set_lag_in_frames(10)
            .set_end_usage(RateControlMode::Q);
        let mut enc = Encoder::open(&cfg).unwrap();
        enc.set_control(EncoderControl::CpuUsed(4)).unwrap();
        enc.set_control(EncoderControl::CqLevel(32)).unwrap();

        let mut packets_seen = 0usize;
        let mut total_bytes = 0usize;
        let mut y = vec![0u8; w * h];
        let mut u = vec![128u8; (w / 2) * (h / 2)];
        let mut v = vec![128u8; (w / 2) * (h / 2)];

        for f in 0..10u32 {
            let dx = (f as usize) * 3;
            let dy = (f as usize) * 2;
            for row in 0..h {
                for col in 0..w {
                    let sx = (col + dx) & 63;
                    let sy = (row + dy) & 63;
                    let checker = if ((sx >> 3) ^ (sy >> 3)) & 1 != 0 {
                        200u8
                    } else {
                        48u8
                    };
                    y[row * w + col] = checker.wrapping_add(((sx * 3 + sy * 5) & 31) as u8);
                }
            }
            for row in 0..(h / 2) {
                for col in 0..(w / 2) {
                    u[row * (w / 2) + col] = 96u8.wrapping_add(((col + row + dx) & 63) as u8);
                    v[row * (w / 2) + col] = 144u8.wrapping_add(((col * 2 + dy) & 63) as u8);
                }
            }
            let frame = Frame::from_u8(
                w as u32,
                h as u32,
                PixelFormat::I420,
                [&y, &u, &v],
                [w, w / 2, w / 2],
            )
            .unwrap();
            let mut pkts = enc.encode(&frame, f as i64, 1, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = pkts.next_packet() {
                if let Packet::Frame(fp) = pkt {
                    packets_seen += 1;
                    total_bytes += fp.data.len();
                }
            }
        }
        loop {
            let mut got = false;
            let mut pkts = enc.flush(-1, 0, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = pkts.next_packet() {
                if let Packet::Frame(fp) = pkt {
                    packets_seen += 1;
                    total_bytes += fp.data.len();
                    got = true;
                }
            }
            if !got {
                break;
            }
        }
        assert!(
            packets_seen >= 10,
            "expected >= 10 packets, got {packets_seen}"
        );
        assert!(total_bytes > 0);
    }
}
