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

use ::core::mem::{size_of, zeroed, MaybeUninit};
use ::core::ptr::{self, null as np, null_mut as nm};

use crate::av1::common::av1_common_int::{
    av1_num_planes as npl, frame_is_intra_only as is_io, get_ref_scale_factors as ref_sf,
};
use crate::av1::common::blockd::{get_buf_by_bd as buf_bd, is_cur_buf_hbd as is_hbd};
use crate::av1::common::common_data::{
    max_txsize_rect_lookup as max_tx_rect, mi_size_high, mi_size_wide,
};
use crate::av1::common::mv::kZeroFullMv;
use crate::av1::common::reconinter::{
    av1_get_compound_type_mask as comp_mask, av1_init_inter_params as init_ip,
    av1_setup_pre_planes as pre_pl,
};
use crate::av1::common::scale::av1_setup_scale_factors_for_frame as sf_frm;
use crate::av1::encoder::encodemv::{
    av1_get_ref_mv as get_rmv, av1_get_ref_mv_from_stack as stack_rmv,
};
use crate::av1::encoder::encoder::{
    cond_cost_list as ccl, get_ref_frame_yv12_buf as ref_yv, set_ref_ptrs,
};
use crate::av1::encoder::mcomp::{
    av1_find_best_obmc_sub_pixel_tree_up as obmc_sub, av1_full_pixel_search as full_ps,
    av1_is_subpelmv_in_range as sub_in_rng, av1_make_default_fullpel_ms_params as mk_fms,
    av1_make_default_subpel_ms_params as mk_sms, av1_mv_bit_cost as mv_cost,
    av1_obmc_full_pixel_search as obmc_full, av1_refining_search_8p_c as ref_8p,
    av1_refresh_search_site_config as ref_ss, av1_set_ms_compound_refs as set_comp,
    search_method_lookup as sm_lut,
};
use crate::av1::encoder::partition_strategy::set_offsets_for_motion_search as set_ms_off;
use crate::av1::encoder::rd::{av1_get_scaled_ref_frame as sc_rf, av1_init_rd_stats as init_rd};
use crate::av1::encoder::reconinter_enc::{
    av1_enc_build_inter_predictor as bld_ip, av1_enc_build_one_inter_predictor as bld_1ip,
};
use crate::av1::encoder::tpl_model::convert_length_to_bsize;
use crate::av1::encoder::tx_search::av1_estimate_txfm_yrd as est_yrd;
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
    use super::{convert_length_to_bsize, mi_size_high, mi_size_wide};
    use crate::av1::common::blockd::compound_ref1_mode;
    use crate::av1::common::common_data::{block_size_high, block_size_wide};
    use crate::av1::common::convolve::get_conv_params;
    use crate::av1::common::filter::av1_broadcast_interp_filter;
    use crate::av1::common::mv::core::{get_fullmv_from_mv, get_mv_from_fullmv};
    use crate::av1::common::mv::kZeroMv;
    use crate::av1::encoder::mcomp::{av1_init_search_range, search_method_lookup};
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
    #[repr(C)]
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

    #[cfg(test)]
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

    #[inline]
    #[allow(clippy::type_complexity)]
    pub(super) fn build_single_init(
        mbmi: &MB_MODE_INFO,
        mv_sf: &MV_SPEED_FEATURES,
        rmv: MV,
        mbmi_mv0: MV,
        s: (i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32),
        f: (bool, bool, bool, bool, bool),
        t: (BLOCK_SIZE, u8, i32),
    ) -> SingleInit {
        SingleInit {
            num_planes: s.0,
            ref_0: s.1,
            mi_row: s.2,
            mi_col: s.3,
            has_scaled: f.0,
            auto_mv_step: mv_sf.auto_mv_step_size != 0,
            show_frame: f.1,
            max_mv_ctx: s.4,
            mv_step: s.5,
            is_screen: f.2,
            gf_update_type: s.6,
            speed: s.7,
            sb_size: t.0,
            tpl_bsize_1d: t.1,
            tpl_stride: t.2,
            params: extract_single_ms_params(mbmi, rmv, mbmi_mv0, mv_sf, s.8, s.9, s.10, f.3, f.4),
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn build_joint_init(
        num_planes: i32,
        ref1: i32,
        s0: Option<(i32, i32)>,
        s1: Option<(i32, i32)>,
        w: i32,
        h: i32,
        force_int: bool,
        disable_ext: i32,
        comp_type: u32,
    ) -> JointInit {
        let dok = |s: Option<(i32, i32)>| s.is_none_or(|(cw, ch)| ref_dim_matches(cw, ch, w, h));
        JointInit {
            num_planes,
            has_second_ref: ref1 > INTRA_FRAME,
            scaled_present: [s0.is_some(), s1.is_some()],
            scaled_dims_ok: [dok(s0), dok(s1)],
            force_int,
            extensive: disable_ext == 0 && comp_type != COMPOUND_WEDGE,
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn build_simple_init(
        intra_only: bool,
        has_scaled: bool,
        is_screen: bool,
        gf_update_type: i32,
        speed: i32,
        mv_step: i32,
        reduce_steps: i32,
        force_int: bool,
        force_stop: SUBPEL_FORCE_STOP,
    ) -> SimpleInit {
        SimpleInit {
            intra_only,
            has_scaled,
            is_screen,
            gf_update_type,
            speed,
            mv_step,
            reduce_steps,
            force_int,
            force_stop,
        }
    }

    pub(super) struct SingleInit {
        pub num_planes: i32,
        pub ref_0: i32,
        pub mi_row: i32,
        pub mi_col: i32,
        pub has_scaled: bool,
        pub auto_mv_step: bool,
        pub show_frame: bool,
        pub max_mv_ctx: i32,
        pub mv_step: i32,
        pub is_screen: bool,
        pub gf_update_type: i32,
        pub speed: i32,
        pub sb_size: BLOCK_SIZE,
        pub tpl_bsize_1d: u8,
        pub tpl_stride: i32,
        pub params: SingleMsParams,
    }

    pub(super) struct JointInit {
        pub num_planes: i32,
        pub has_second_ref: bool,
        pub scaled_present: [bool; 2],
        pub scaled_dims_ok: [bool; 2],
        pub force_int: bool,
        pub extensive: bool,
    }

    pub(super) struct SimpleInit {
        pub intra_only: bool,
        pub has_scaled: bool,
        pub is_screen: bool,
        pub gf_update_type: i32,
        pub speed: i32,
        pub mv_step: i32,
        pub reduce_steps: i32,
        pub force_int: bool,
        pub force_stop: SUBPEL_FORCE_STOP,
    }

    pub(super) struct FullArgs {
        pub(super) bs: BLOCK_SIZE,
        pub(super) rmv: MV,
        pub(super) start: FULLPEL_MV,
        pub(super) step: i32,
        pub(super) fine: i32,
        pub(super) cl: bool,
        pub(super) cid: Option<i32>,
        pub(super) mode: FullMode,
    }

    pub(super) struct SubInitArgs {
        pub(super) bs: BLOCK_SIZE,
        pub(super) rmv: MV,
        pub(super) cl: bool,
        pub(super) cid: Option<i32>,
        pub(super) fstop: Option<SUBPEL_FORCE_STOP>,
        pub(super) no_cost: bool,
    }

    pub(super) struct SubStepArgs<'a> {
        pub(super) start: MV,
        pub(super) stats: Option<&'a FULLPEL_MV_STATS>,
        pub(super) sse_ref: Option<i32>,
        pub(super) fl: bool,
        pub(super) obmc: bool,
    }

    pub(super) struct PredArgs {
        pub(super) other: usize,
        pub(super) mv: MV,
        pub(super) pw: i32,
        pub(super) ph: i32,
        pub(super) mr: i32,
        pub(super) mc: i32,
        pub(super) sx: i32,
        pub(super) sy: i32,
        pub(super) bd: i32,
        pub(super) hb: i32,
        pub(super) w: i32,
        pub(super) h: i32,
        pub(super) frame_sf: bool,
        pub(super) cp: ConvolveParams,
        pub(super) flt: int_interpfilters,
    }

    #[derive(Clone, Copy)]
    pub(super) enum FullMode {
        Normal,
        Obmc,
        Refining8p,
    }

    pub(super) type CfgCb<'a> = &'a mut dyn FnMut(
        &AV1EncoderConfig,
        &SPEED_FEATURES,
        &FeatureFlags,
        &SequenceHeader,
        &GF_GROUP,
        &TplParams,
        &MB_MODE_INFO,
        &MACROBLOCK,
        (i32, bool, i32, i32, bool, bool, u8, i32, MV, i32),
    );

    pub(super) enum MsOp<'a> {
        Cfg(CfgCb<'a>),
        Scaled(usize, i32),
        PrepSp(bool, i32),
        PrepSimple(i32, i32, BLOCK_SIZE, i32, i32),
        SetupSites(BLOCK_SIZE),
        BackupSetupPre(usize, i32, i32, bool),
        RestorePre(usize, i32, i32),
        Swap(u8, usize),
        GetRefMv(i32),
        Full(FullArgs),
        SubInit(SubInitArgs),
        SubStep(SubStepArgs<'a>),
        MvCost(MV, MV),
        BuildPred(PredArgs),
        EvalRd(BLOCK_SIZE, MV),
        SetPredSse(i32, u32),
        ReadTplMv(usize, usize),
        QsortTpl(&'a mut [TplCand; 65], usize),
        ReadStartStack,
        StackEntry(usize, i32),
        StackRefMv(i32, u8),
        PushStartStack(FULLPEL_MV, u8),
        Drl(i32, Option<(u32, i32, i32)>, bool),
        ReadSubDrlEntry(i32, i32),
        WriteMbmiMv(usize, int_mv),
        SimpleBuildAndVf(i32, i32, BLOCK_SIZE, int_mv),
    }

    pub(super) enum MsRes {
        Unit,
        I32(i32),
        Mv(MV),
        OptMv(Option<MV>),
        OptDim(Option<(i32, i32)>),
        Sites(i32, [i32; 22]),
        Full(i32, FULLPEL_MV, FULLPEL_MV, FULLPEL_MV_STATS),
        Subpel(bool, i32, MV, u32),
        Rd(i32, i64),
        DrlEntry(u32, i32, i32, i32),
        SubDrlEntry(bool, u32, i32, i32, i32),
        StackEnt(u8, bool, FULLPEL_MV),
        VarSse(u32, u32),
    }

    #[inline(always)]
    pub(super) fn single_motion_search_entry(
        bsize: BLOCK_SIZE,
        ref_idx: i32,
        search_range: i32,
        has_args: bool,
        mut host: impl FnMut(MsOp<'_>) -> MsRes,
    ) -> (int_mv, i32) {
        let mut r0 = 0;
        let MsRes::Mv(rmv) = host(MsOp::GetRefMv(ref_idx)) else {
            unreachable!()
        };
        let mut init_opt = None;
        host(MsOp::Cfg(&mut |ox, sf, feat, seq, gfg, tpl, mbmi, x, c| {
            r0 = i32::from(mbmi.ref_frame[ref_idx as usize]);
            let gfu = i32::from(gfg.update_type[c.6 as usize]);
            let s = (
                c.0,
                r0,
                x.e_mbd.mi_row,
                x.e_mbd.mi_col,
                x.max_mv_context[r0 as usize] as i32,
                c.7,
                gfu,
                ox.speed,
                sf.inter_sf.skip_newmv_in_drl,
                x.sb_enc.tpl_data_count,
                x.rdmult,
            );
            let f = (false, c.4, c.5, has_args, feat.cur_frame_force_integer_mv);
            let t = (seq.sb_size, tpl.tpl_bsize_1d, x.sb_enc.tpl_stride);
            init_opt = Some(build_single_init(mbmi, &sf.mv_sf, rmv, c.8, s, f, t));
        }));
        let mut init = init_opt.unwrap();
        let MsRes::OptDim(sc) = host(MsOp::Scaled(0, r0)) else {
            unreachable!()
        };
        init.has_scaled = sc.is_some();
        if init.has_scaled {
            host(MsOp::BackupSetupPre(0, ref_idx, init.num_planes, true));
        }
        let mut step_param = if init.auto_mv_step && init.show_frame {
            (av1_init_search_range(init.max_mv_ctx) + init.mv_step) / 2
        } else {
            init.mv_step
        };
        let MsRes::Sites(num_steps, radii) = host(MsOp::SetupSites(bsize)) else {
            unreachable!()
        };
        if search_range < i32::MAX {
            step_param =
                adjust_step_param_for_search_range(step_param, search_range, num_steps, &radii);
        }
        let fine = use_fine_search_interval(init.is_screen, init.gf_update_type, init.speed);
        let ref_mv = init.params.ref_mv;
        let mut tpl_cands = default_tpl_cands();
        let (mut bestsme_track, mut best_stats) = (i32::MAX, default_fullpel_stats());
        let (res_mv, res_rate) =
            single_motion_search_core(&init.params, &mut tpl_cands, |op, cands| match op {
                SingleMsOp::CollectTpl => {
                    let (nw, nh, start, ts, ro) = tpl_grid_params(
                        bsize,
                        init.sb_size,
                        init.tpl_bsize_1d,
                        init.tpl_stride,
                        init.mi_row,
                        init.mi_col,
                        init.ref_0,
                    );
                    let (cnt, tot, sort) = collect_tpl_candidates(nw, nh, cands, |k, l| {
                        let idx = (start + k * ts + l) as usize;
                        let MsRes::OptMv(m) = host(MsOp::ReadTplMv(idx, ro)) else {
                            unreachable!()
                        };
                        m
                    });
                    if sort {
                        host(MsOp::QsortTpl(cands, cnt));
                    }
                    SingleMsRes::Tpl(cnt, tot)
                }
                SingleMsOp::ReadStartStack => {
                    let MsRes::I32(v) = host(MsOp::ReadStartStack) else {
                        unreachable!()
                    };
                    SingleMsRes::I32(v)
                }
                SingleMsOp::StackEntry(idx) => {
                    let MsRes::StackEnt(ri, ok, fmv) = host(MsOp::StackEntry(idx, init.ref_0))
                    else {
                        unreachable!()
                    };
                    SingleMsRes::StackEnt(ri, ok, fmv)
                }
                SingleMsOp::StackRefMv(ri) => {
                    let MsRes::Mv(m) = host(MsOp::StackRefMv(ref_idx, ri)) else {
                        unreachable!()
                    };
                    SingleMsRes::Mv(m)
                }
                SingleMsOp::PushStartStack(fmv, ri) => {
                    host(MsOp::PushStartStack(fmv, ri));
                    SingleMsRes::Unit
                }
                SingleMsOp::FullSearch(start) => {
                    let MsRes::Full(sme, bm, sbm, bst) = host(MsOp::Full(FullArgs {
                        bs: bsize,
                        rmv: ref_mv,
                        start,
                        step: step_param,
                        fine,
                        cl: true,
                        cid: None,
                        mode: FullMode::Normal,
                    })) else {
                        unreachable!()
                    };
                    if sme < bestsme_track {
                        (bestsme_track, best_stats) = (sme, bst);
                    }
                    SingleMsRes::Full(sme, bm, sbm)
                }
                SingleMsOp::ObmcFullSearch(start) => {
                    let MsRes::Full(sme, bm, sbm, _) = host(MsOp::Full(FullArgs {
                        bs: bsize,
                        rmv: ref_mv,
                        start,
                        step: step_param,
                        fine,
                        cl: false,
                        cid: None,
                        mode: FullMode::Obmc,
                    })) else {
                        unreachable!()
                    };
                    SingleMsRes::Full(sme, bm, sbm)
                }
                SingleMsOp::RestoreScaled => {
                    if init.has_scaled {
                        host(MsOp::RestorePre(0, ref_idx, init.num_planes));
                    }
                    SingleMsRes::Unit
                }
                SingleMsOp::MvCost(mv) => {
                    let MsRes::I32(v) = host(MsOp::MvCost(mv, ref_mv)) else {
                        unreachable!()
                    };
                    SingleMsRes::I32(v)
                }
                SingleMsOp::DrlRecordAndCheck(ri, mv_int, rate, sme) => {
                    let MsRes::DrlEntry(_, _, _, cur_dc) =
                        host(MsOp::Drl(ri, Some((mv_int, rate, sme)), false))
                    else {
                        unreachable!()
                    };
                    let mut skip = false;
                    for pi in 0..ri {
                        let MsRes::DrlEntry(pmv, pr, ps, pdc) = host(MsOp::Drl(pi, None, false))
                        else {
                            unreachable!()
                        };
                        if drl_fullpel_early_skip(
                            init.params.skip_newmv_drl,
                            mv_int,
                            rate,
                            sme,
                            cur_dc,
                            pmv,
                            pr,
                            ps,
                            pdc,
                        ) {
                            skip = true;
                            break;
                        }
                    }
                    SingleMsRes::Bool(skip)
                }
                SingleMsOp::SubpelInit => {
                    host(MsOp::SubInit(SubInitArgs {
                        bs: bsize,
                        rmv: ref_mv,
                        cl: true,
                        cid: None,
                        fstop: None,
                        no_cost: false,
                    }));
                    SingleMsRes::Unit
                }
                SingleMsOp::SubpelFind(primary, start, fl) => {
                    let MsRes::Subpel(ok, var, mv, sse) = host(MsOp::SubStep(SubStepArgs {
                        start,
                        stats: primary.then_some(&best_stats),
                        sse_ref: primary.then_some(init.ref_0),
                        fl,
                        obmc: false,
                    })) else {
                        unreachable!()
                    };
                    SingleMsRes::Subpel(ok, var, mv, sse)
                }
                SingleMsOp::EvalRd(mv) => {
                    let MsRes::Rd(r, d) = host(MsOp::EvalRd(bsize, mv)) else {
                        unreachable!()
                    };
                    SingleMsRes::Rd(r, d)
                }
                SingleMsOp::ObmcSubpel(start) => {
                    let MsRes::Subpel(ok, var, mv, sse) = host(MsOp::SubStep(SubStepArgs {
                        start,
                        stats: None,
                        sse_ref: Some(init.ref_0),
                        fl: false,
                        obmc: true,
                    })) else {
                        unreachable!()
                    };
                    SingleMsRes::Subpel(ok, var, mv, sse)
                }
                SingleMsOp::SetPredSse(s) => {
                    host(MsOp::SetPredSse(init.ref_0, s));
                    SingleMsRes::Unit
                }
                SingleMsOp::CheckSubpelDrl(ri, mv_int, rate) => {
                    let MsRes::DrlEntry(_, _, _, cur_dc) = host(MsOp::Drl(ri, None, false)) else {
                        unreachable!()
                    };
                    for pi in 0..ri {
                        let MsRes::SubDrlEntry(valid, pmv, pr, pskip, pdc) =
                            host(MsOp::ReadSubDrlEntry(pi, init.ref_0))
                        else {
                            unreachable!()
                        };
                        if valid && mv_int == pmv && (pskip != 0 || pr + pdc <= rate + cur_dc) {
                            host(MsOp::Drl(ri, None, true));
                            break;
                        }
                    }
                    SingleMsRes::Unit
                }
            });
        (best_mv_to_int_mv(res_mv), res_rate)
    }

    #[inline(always)]
    pub(super) fn joint_motion_search_entry(
        bsize: BLOCK_SIZE,
        cur: &mut [MV; 2],
        allow_second_mv: i32,
        joint_me_num_refine_iter: i32,
        use_subpel_mv_cost_none: bool,
        mut host: impl FnMut(MsOp<'_>) -> MsRes,
    ) -> (i32, i32) {
        let (mut r, mut np, mut w, mut h, mut fi, mut dext, mut ct, mut bd, mut hb, mut mr, mut mc) =
            ([0i32; 2], 0, 0, 0, false, 0, 0u32, 8, 0, 0, 0);
        host(MsOp::Cfg(&mut |_, sf, feat, _, _, _, mbmi, x, c| {
            r = [i32::from(mbmi.ref_frame[0]), i32::from(mbmi.ref_frame[1])];
            (np, w, h, fi, dext, ct, bd, hb, mr, mc) = (
                c.0,
                c.2,
                c.3,
                feat.cur_frame_force_integer_mv,
                sf.mv_sf.disable_extensive_joint_motion_search,
                u32::from(mbmi.interinter_comp.type_0),
                x.e_mbd.bd,
                c.9,
                x.e_mbd.mi_row * MI_SIZE,
                x.e_mbd.mi_col * MI_SIZE,
            );
        }));
        let MsRes::OptDim(s0) = host(MsOp::Scaled(0, r[0])) else {
            unreachable!()
        };
        let MsRes::OptDim(s1) = host(MsOp::Scaled(1, r[1])) else {
            unreachable!()
        };
        host(MsOp::PrepSp(false, 0));
        let init = build_joint_init(np, r[1], s0, s1, w, h, fi, dext, ct);
        let cp = get_conv_params(0, 0, bd);
        let reg_filt = av1_broadcast_interp_filter(EIGHTTAP_REGULAR);
        let (pw, ph) = (
            i32::from(block_size_wide[bsize as usize]),
            i32::from(block_size_high[bsize as usize]),
        );
        let mut ref_mv = [MV { row: 0, col: 0 }; 2];
        c_assert!(
            init.has_second_ref,
            c"has_second_ref(mbmi)",
            c"upstream/aom/av1/encoder/motion_search_facade.c",
            559,
            c"av1_joint_motion_search"
        );
        let init_mv = *cur;
        let mut last_besterr = [i32::MAX, i32::MAX];
        for ite in 0..(2 * joint_me_num_refine_iter) {
            let id = (ite % 2) as usize;
            let other = 1 - id;
            if joint_refine_should_break(
                ite,
                mv_as_int(cur[other]),
                mv_as_int(init_mv[other]),
                mv_as_int(cur[id]),
                mv_as_int(init_mv[id]),
                cur[id],
                init_mv[id],
            ) {
                break;
            }
            c_assert!(
                init.scaled_dims_ok[0],
                c"IMPLIES(scaled_ref_frame[0] != NULL, cm->width == scaled_ref_frame[0]->y_crop_width && cm->height == scaled_ref_frame[0]->y_crop_height)",
                c"upstream/aom/av1/encoder/motion_search_facade.c",
                625,
                c"av1_joint_motion_search"
            );
            c_assert!(
                init.scaled_dims_ok[1],
                c"IMPLIES(scaled_ref_frame[1] != NULL, cm->width == scaled_ref_frame[1]->y_crop_width && cm->height == scaled_ref_frame[1]->y_crop_height)",
                c"upstream/aom/av1/encoder/motion_search_facade.c",
                628,
                c"av1_joint_motion_search"
            );
            for r in 0..2usize {
                let MsRes::Mv(m) = host(MsOp::GetRefMv(r as i32)) else {
                    unreachable!()
                };
                ref_mv[r] = m;
                if init.scaled_present[r] {
                    host(MsOp::BackupSetupPre(r, r as i32, init.num_planes, true));
                }
            }
            host(MsOp::BuildPred(PredArgs {
                other,
                mv: cur[other],
                pw,
                ph,
                mr,
                mc,
                sx: 0,
                sy: 0,
                bd,
                hb,
                w,
                h,
                frame_sf: false,
                cp,
                flt: reg_filt,
            }));
            if id != 0 {
                host(MsOp::Swap(0, id));
            }
            host(MsOp::SetupSites(bsize));
            let sfmv = get_fullmv_from_mv(&cur[id]);
            let mode = if init.extensive {
                FullMode::Normal
            } else {
                FullMode::Refining8p
            };
            let MsRes::Full(mut bestsme, best_fmv, second_best_fmv, _) =
                host(MsOp::Full(FullArgs {
                    bs: bsize,
                    rmv: ref_mv[id],
                    start: sfmv,
                    step: 5,
                    fine: 0,
                    cl: false,
                    cid: Some(id as i32),
                    mode,
                }))
            else {
                unreachable!()
            };
            if id != 0 {
                host(MsOp::Swap(2, 0));
            }
            for r in 0..2usize {
                if init.scaled_present[r] {
                    host(MsOp::RestorePre(r, r as i32, init.num_planes));
                }
            }
            if id != 0 {
                host(MsOp::Swap(0, id));
                host(MsOp::Swap(1, id));
            }
            let try_second = fmv_as_int(second_best_fmv) != INVALID_MV as u32
                && fmv_as_int(second_best_fmv) != fmv_as_int(best_fmv)
                && allow_second_mv != 0;
            let mut best_mv = if init.force_int {
                get_mv_from_fullmv(&best_fmv)
            } else {
                MV {
                    row: best_fmv.row,
                    col: best_fmv.col,
                }
            };
            if bestsme < i32::MAX && !init.force_int {
                host(MsOp::SubInit(SubInitArgs {
                    bs: bsize,
                    rmv: ref_mv[id],
                    cl: false,
                    cid: Some(id as i32),
                    fstop: Some(EIGHTH_PEL as SUBPEL_FORCE_STOP),
                    no_cost: use_subpel_mv_cost_none,
                }));
                let s1 = get_mv_from_fullmv(&best_fmv);
                let MsRes::Subpel(ok, sme, out_mv, _) = host(MsOp::SubStep(SubStepArgs {
                    start: s1,
                    stats: None,
                    sse_ref: None,
                    fl: false,
                    obmc: false,
                })) else {
                    unreachable!()
                };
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
                    let MsRes::Subpel(ok2, sme2, out_mv2, _) = host(MsOp::SubStep(SubStepArgs {
                        start: s2,
                        stats: None,
                        sse_ref: None,
                        fl: false,
                        obmc: false,
                    })) else {
                        unreachable!()
                    };
                    if ok2 && sme2 < bestsme {
                        best_mv = out_mv2;
                        bestsme = sme2;
                    }
                }
            }
            if id != 0 {
                host(MsOp::Swap(3, 0));
            }
            if bestsme >= last_besterr[id] {
                break;
            }
            cur[id] = best_mv;
            last_besterr[id] = bestsme;
        }
        let best_err = last_besterr[0].min(last_besterr[1]);
        let mut rate = 0i32;
        for r in 0..2 {
            let MsRes::Mv(rm) = host(MsOp::GetRefMv(r)) else {
                unreachable!()
            };
            let MsRes::I32(c) = host(MsOp::MvCost(cur[r as usize], rm)) else {
                unreachable!()
            };
            rate += c;
        }
        (best_err, rate)
    }

    #[inline(always)]
    pub(super) fn compound_single_motion_search_entry(
        bsize: BLOCK_SIZE,
        this_mv: &mut MV,
        ref_idx: i32,
        mut host: impl FnMut(MsOp<'_>) -> MsRes,
    ) -> (i32, i32) {
        let (mut np, mut rf, mut fi) = (0, [NONE_FRAME as MV_REFERENCE_FRAME; 2], false);
        host(MsOp::Cfg(&mut |_, _, feat, _, _, _, mbmi, _, c| {
            (np, rf, fi) = (c.0, mbmi.ref_frame, feat.cur_frame_force_integer_mv);
        }));
        let MsRes::Mv(ref_mv) = host(MsOp::GetRefMv(ref_idx)) else {
            unreachable!()
        };
        let MsRes::OptDim(sc) = host(MsOp::Scaled(0, i32::from(rf[ref_idx as usize]))) else {
            unreachable!()
        };
        let has_scaled = sc.is_some();
        assert_compound_single_refs(rf, ref_idx);
        if ref_idx != 0 {
            host(MsOp::Swap(0, ref_idx as usize));
        }
        if has_scaled {
            host(MsOp::BackupSetupPre(0, ref_idx, np, false));
        }
        host(MsOp::SetupSites(bsize));
        let sfmv = get_fullmv_from_mv(this_mv);
        let MsRes::Full(mut bestsme, best_fmv, _, bst) = host(MsOp::Full(FullArgs {
            bs: bsize,
            rmv: ref_mv,
            start: sfmv,
            step: 5,
            fine: 0,
            cl: false,
            cid: Some(ref_idx),
            mode: FullMode::Normal,
        })) else {
            unreachable!()
        };
        if has_scaled {
            host(MsOp::RestorePre(0, 0, np));
        }
        if ref_idx != 0 {
            host(MsOp::Swap(1, ref_idx as usize));
        }
        let mut out_mv = get_mv_from_fullmv(&best_fmv);
        if !fi && bestsme < i32::MAX {
            host(MsOp::SubInit(SubInitArgs {
                bs: bsize,
                rmv: ref_mv,
                cl: false,
                cid: Some(ref_idx),
                fstop: Some(EIGHTH_PEL as SUBPEL_FORCE_STOP),
                no_cost: false,
            }));
            let MsRes::Subpel(ok, var, mv, _) = host(MsOp::SubStep(SubStepArgs {
                start: out_mv,
                stats: Some(&bst),
                sse_ref: None,
                fl: false,
                obmc: false,
            })) else {
                unreachable!()
            };
            assert_subpel_in_range(ok, 871, c"av1_compound_single_motion_search");
            (bestsme, out_mv) = (var, mv);
        }
        if ref_idx != 0 {
            host(MsOp::Swap(3, 0));
        }
        if bestsme < i32::MAX {
            *this_mv = out_mv;
        }
        let MsRes::I32(rate) = host(MsOp::MvCost(*this_mv, ref_mv)) else {
            unreachable!()
        };
        (bestsme, rate)
    }

    #[inline(always)]
    pub(super) fn interinter_compound_motion_search_entry(
        cur_mv: [MV; 2],
        bsize: BLOCK_SIZE,
        this_mode: PREDICTION_MODE,
        mut host: impl FnMut(MsOp<'_>) -> MsRes,
    ) -> i32 {
        let (pw, ph) = (
            i32::from(block_size_wide[bsize as usize]),
            i32::from(block_size_high[bsize as usize]),
        );
        host(MsOp::PrepSp(true, pw));
        let (mut has2, mut fast_c, mut dis2, mut bd, mut hb) = (false, 0, 0, 8, 0);
        let (mut w, mut h, mut sx, mut sy, mut mr, mut mc) = (0, 0, 0, 0, 0, 0);
        let mut iflt = av1_broadcast_interp_filter(EIGHTTAP_REGULAR);
        host(MsOp::Cfg(&mut |_, sf, _, _, _, _, mbmi, x, c| {
            let pd = &x.e_mbd.plane[0];
            (has2, fast_c, dis2, bd, hb) = (
                i32::from(mbmi.ref_frame[1]) > INTRA_FRAME,
                sf.inter_sf.enable_fast_compound_mode_search,
                sf.mv_sf.disable_second_mv,
                x.e_mbd.bd,
                c.9,
            );
            (w, h, sx, sy, iflt) = (
                c.2,
                c.3,
                pd.subsampling_x,
                pd.subsampling_y,
                mbmi.interp_filters,
            );
            (mr, mc) = (
                (x.e_mbd.mi_row * MI_SIZE) >> sy,
                (x.e_mbd.mi_col * MI_SIZE) >> sx,
            );
        }));
        let Some(which) = interinter_compound_which(this_mode) else {
            return 0;
        };
        if which == 0 || which == 1 {
            assert_interinter_has_second(has2);
            let other = usize::from(which == 0);
            host(MsOp::BuildPred(PredArgs {
                other,
                mv: cur_mv[other],
                pw,
                ph,
                mr,
                mc,
                sx,
                sy,
                bd,
                hb,
                w,
                h,
                frame_sf: true,
                cp: get_conv_params(0, 0, bd),
                flt: iflt,
            }));
            let mut out_mv = cur_mv[which as usize];
            let (_, rate) =
                compound_single_motion_search_entry(bsize, &mut out_mv, which, &mut host);
            host(MsOp::WriteMbmiMv(which as usize, int_mv { as_mv: out_mv }));
            rate
        } else {
            let iter = joint_me_refine_iters(fast_c);
            let allow_second = i32::from(dis2 == 0);
            let mut cur = cur_mv;
            let (_, rate) =
                joint_motion_search_entry(bsize, &mut cur, allow_second, iter, false, &mut host);
            host(MsOp::WriteMbmiMv(0, int_mv { as_mv: cur[0] }));
            host(MsOp::WriteMbmiMv(1, int_mv { as_mv: cur[1] }));
            rate
        }
    }

    #[inline(always)]
    pub(super) fn simple_motion_search_entry(
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        ref_0: i32,
        start_mv: FULLPEL_MV,
        num_planes: i32,
        use_subpixel: i32,
        mut host: impl FnMut(MsOp<'_>) -> MsRes,
    ) -> (int_mv, u32, u32) {
        let mut init_opt = None;
        host(MsOp::Cfg(&mut |ox, sf, feat, _, gfg, _, _, _, c| {
            init_opt = Some(build_simple_init(
                c.1,
                false,
                c.5,
                i32::from(gfg.update_type[c.6 as usize]),
                ox.speed,
                c.7,
                sf.part_sf.simple_motion_search_reduce_search_steps,
                feat.cur_frame_force_integer_mv,
                sf.mv_sf.simple_motion_subpel_force_stop,
            ));
        }));
        let mut init = init_opt.unwrap();
        assert_simple_ms_preconditions(num_planes, init.intra_only);
        host(MsOp::PrepSimple(mi_row, mi_col, bsize, ref_0, num_planes));
        let MsRes::OptDim(sc) = host(MsOp::Scaled(0, ref_0)) else {
            unreachable!()
        };
        init.has_scaled = sc.is_some();
        if init.has_scaled {
            host(MsOp::BackupSetupPre(0, 0, num_planes, false));
        }
        host(MsOp::SetupSites(bsize));
        let fine = use_fine_search_interval(init.is_screen, init.gf_update_type, init.speed);
        let step = simple_motion_step_param(init.mv_step, init.reduce_steps);
        let MsRes::Full(bestsme, best_fmv, _, st) = host(MsOp::Full(FullArgs {
            bs: bsize,
            rmv: kZeroMv,
            start: start_mv,
            step,
            fine,
            cl: true,
            cid: None,
            mode: FullMode::Normal,
        })) else {
            unreachable!()
        };
        if init.has_scaled {
            host(MsOp::RestorePre(0, 0, 1));
        }
        if should_run_simple_subpel(bestsme, init.force_int, use_subpixel, init.force_stop) {
            host(MsOp::SubInit(SubInitArgs {
                bs: bsize,
                rmv: kZeroMv,
                cl: true,
                cid: None,
                fstop: Some(init.force_stop),
                no_cost: false,
            }));
            let smv = get_mv_from_fullmv(&best_fmv);
            let MsRes::Subpel(ok, _, out_mv, _) = host(MsOp::SubStep(SubStepArgs {
                start: smv,
                stats: Some(&st),
                sse_ref: Some(ref_0),
                fl: false,
                obmc: false,
            })) else {
                unreachable!()
            };
            assert_subpel_in_range(ok, 1095, c"av1_simple_motion_search_sse_var");
            let best_mv = int_mv { as_mv: out_mv };
            let MsRes::VarSse(var, sse) =
                host(MsOp::SimpleBuildAndVf(mi_row, mi_col, bsize, best_mv))
            else {
                unreachable!()
            };
            (best_mv, var, sse)
        } else {
            let best_mv = int_mv {
                as_mv: get_mv_from_fullmv(&best_fmv),
            };
            (best_mv, st.distortion, st.sse)
        }
    }
}

struct MsRawCtx {
    cpi: *const AV1_COMP,
    cpi_mut: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    mode_info: *mut inter_mode_info,
    args: *mut HandleInterModeArgs,
    second_pred: *const u8,
    second_pred_mut: *mut u8,
    mask: *const u8,
    mask_stride: i32,
    scaled: [*mut YV12_BUFFER_CONFIG; 2],
    bak: [[buf_2d; 3]; 2],
    orig_yv12: buf_2d,
    orig_sf: *const scale_factors,
    site_cfg: *const search_site_config,
    search_method: SEARCH_METHODS,
    full_ms: FULLPEL_MOTION_SEARCH_PARAMS,
    sub_ms: SUBPEL_MOTION_SEARCH_PARAMS,
    cost_list: [i32; 5],
    frac_list: [int_mv; 3],
    live_ref_mv: MV,
}

impl MsRawCtx {
    #[inline(always)]
    fn base(cpi: *const AV1_COMP, cpi_mut: *mut AV1_COMP, x: *mut MACROBLOCK) -> Self {
        Self {
            cpi,
            cpi_mut,
            x,
            mode_info: ptr::null_mut(),
            args: ptr::null_mut(),
            second_pred: ptr::null(),
            second_pred_mut: ptr::null_mut(),
            mask: ptr::null(),
            mask_stride: 0,
            scaled: [ptr::null_mut(); 2],
            bak: [[core::default_buf_2d(); 3]; 2],
            orig_yv12: core::default_buf_2d(),
            orig_sf: ptr::null(),
            site_cfg: ptr::null(),
            search_method: 0,
            full_ms: core::default_fullpel_ms_params(),
            sub_ms: core::default_subpel_ms_params(),
            cost_list: [0; 5],
            frac_list: core::default_frac_list(),
            live_ref_mv: MV { row: 0, col: 0 },
        }
    }
}

// SAFETY: caller guarantees `cpi` has initialized `mv_search_params.search_site_cfg`
// and `x` has valid `e_mbd.plane[0].pre[0].stride` and writable `search_site_cfg_buf`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_search_site_config(
    c: *const AV1_COMP,
    x: *mut MACROBLOCK,
    sm: SEARCH_METHODS,
) -> *const search_site_config {
    let (rs, cfg) = (
        (*x).e_mbd.plane[0].pre[0].stride,
        &(*c).mv_search_params.search_site_cfg,
    );
    let (sc, lc) = (
        (&raw const cfg[SS_CFG_SRC as usize]).cast::<search_site_config>(),
        (&raw const cfg[SS_CFG_LOOKAHEAD as usize]).cast::<search_site_config>(),
    );
    match core::select_search_site_config(rs, (*sc).stride, (*lc).stride, sm) {
        core::SiteConfigSelection::Src => sc,
        core::SiteConfigSelection::Lookahead => lc,
        core::SiteConfigSelection::LocalBuf {
            canonical_method: cm,
        } => {
            let lb = (&raw mut (*x).search_site_cfg_buf).cast::<search_site_config>();
            if rs != (*lb.add(cm as usize)).stride {
                ref_ss(lb, cm, rs);
            }
            lb
        }
    }
}

// SAFETY: caller guarantees `x` and `mv_sf` point to valid initialized structures.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_default_mv_search_method(
    x: *const MACROBLOCK,
    m: *const MV_SPEED_FEATURES,
    bs: BLOCK_SIZE,
) -> SEARCH_METHODS {
    let f = core::get_default_mv_search_method;
    let (sm, u, q, s) = (
        (*m).search_method,
        (*m).use_bsize_dependent_search_method,
        (*x).qindex,
        (*x).content_state_sb.source_sad_nonrd,
    );
    f(sm, u, bs, q, s)
}

// SAFETY: callback for `qsort` on a `core::TplCand` array; `a` and `b` point to
// initialized `core::TplCand` elements.
unsafe extern "C-unwind" fn compare_weight(
    a: *const ::core::ffi::c_void,
    b: *const ::core::ffi::c_void,
) -> i32 {
    let (a, b) = (a.cast::<core::TplCand>(), b.cast::<core::TplCand>());
    (*b).weight.cmp(&(*a).weight) as i32
}

// SAFETY: `st` points to a valid `MsRawCtx` whose `cpi`/`x`/`mode_info`/`args`/
// `second_pred`/`mask` pointers satisfy the calling motion-search entry point's
// preconditions, and `op` is one that this entry point issues, with the arguments
// of the block in progress and in the order of the original function: the searches
// rely on the sites, the parameters and the scaled references that earlier
// operations stored in `st`, and `x` on what those left there. A callback issues no
// operation. Uses raw projections on `st`, `cpi`, and `cm` so `live_ref_mv`
// and `cost_list` keep valid provenance across subpel calls and shared `cpi`/`cm`
// are never whole-struct borrowed.
#[inline(always)]
unsafe fn exec_ms_op(st: *mut MsRawCtx, op: core::MsOp<'_>) -> core::MsRes {
    use core::{FullMode, MsOp as O, MsRes as R};
    let (c, x, mut out) = ((*st).cpi, (*st).x, R::Unit);
    let (m, xd) = (&raw const (*c).common, &raw mut (*x).e_mbd);
    let mb = *(*xd).mi;
    match op {
        O::Cfg(f) => {
            let (p, io, sh, sc) = (
                (*c).ppi,
                is_io(m) != 0,
                (*m).show_frame != 0,
                (*c).is_screen_content_type != 0,
            );
            let s = (
                npl(m),
                io,
                (*m).width,
                (*m).height,
                sh,
                sc,
                (*c).gf_frame_index,
                (*c).mv_search_params.mv_step_param,
                (*mb).mv[0].as_mv,
                is_hbd(xd),
            );
            let (ox, sf, ft, sp) = (&(*c).oxcf, &(*c).sf, &(*m).features, &*(*m).seq_params);
            f(ox, sf, ft, sp, &(*p).gf_group, &(*p).tpl_data, &*mb, &*x, s);
        }
        O::Scaled(sl, rf) => {
            let p = sc_rf(c, rf);
            (*st).scaled[sl] = p;
            out = R::OptDim((!p.is_null()).then(|| {
                (
                    (*p).c2rust_unnamed_1.crop_widths[0],
                    (*p).c2rust_unnamed_2.crop_heights[0],
                )
            }));
        }
        O::PrepSp(seg, ms) => {
            if seg {
                let avg = u32::from((*mb).interinter_comp.type_0) == COMPOUND_AVERAGE;
                (*mb).interinter_comp.seg_mask = if avg { nm() } else { (*xd).seg_mask };
                ((*st).mask, (*st).mask_stride) =
                    (comp_mask(&raw const (*mb).interinter_comp, (*mb).bsize), ms);
            }
            (*st).second_pred = buf_bd(xd, (*st).second_pred_mut);
        }
        O::PrepSimple(mr, mc, bs, rf, np_) => {
            let (cm_m, yv) = (&raw mut (*(*st).cpi_mut).common, ref_yv(m, rf as _));
            set_ms_off((*st).cpi_mut, x, mr, mc, bs);
            let mb = *(*xd).mi;
            core::setup_simple_ms_mbmi(&mut *mb, bs, rf);
            pre_pl(xd, 0, yv, mr, mc, ref_sf(cm_m, rf as _), np_);
            set_ref_ptrs(cm_m, xd, rf as _, NONE_FRAME as _);
        }
        O::SetupSites(bs) => {
            let sm = av1_get_default_mv_search_method(x, &raw const (*c).sf.mv_sf, bs);
            let cfg = av1_get_search_site_config(c, x, sm);
            ((*st).search_method, (*st).site_cfg) = (sm, cfg);
            let k = cfg.add(sm_lut[sm as usize] as usize);
            out = R::Sites((*k).num_search_steps, (*k).radius);
        }
        O::BackupSetupPre(sl, ri, np_, sd) => {
            (*st).bak[sl] = core::backup_pre_planes(&(*xd).plane, ri as usize, np_ as usize);
            pre_pl(
                xd,
                if sd { ri } else { 0 },
                (*st).scaled[sl],
                (*xd).mi_row,
                (*xd).mi_col,
                np(),
                np_,
            );
        }
        O::RestorePre(sl, ri, np_) => {
            core::restore_pre_planes(&mut (*xd).plane, ri as usize, np_ as usize, &(*st).bak[sl])
        }
        O::Swap(k, i) => match k {
            0 => {
                ((*st).orig_yv12, (*xd).plane[0].pre[0]) =
                    ((*xd).plane[0].pre[0], (*xd).plane[0].pre[i])
            }
            1 => {
                ((*st).orig_sf, (*xd).block_ref_scale_factors[0]) = (
                    (*xd).block_ref_scale_factors[0],
                    (*xd).block_ref_scale_factors[i],
                )
            }
            _ => {
                (*xd).plane[0].pre[0] = (*st).orig_yv12;
                if k == 3 {
                    (*xd).block_ref_scale_factors[0] = (*st).orig_sf;
                }
            }
        },
        O::GetRefMv(ri) => out = R::Mv(get_rmv(x, ri).as_mv),
        O::Full(a) => {
            let (mut bm, mut sbm, mut bst) =
                (kZeroFullMv, kZeroFullMv, core::default_fullpel_stats());
            let (fms, sc, sm) = (&raw mut (*st).full_ms, (*st).site_cfg, (*st).search_method);
            mk_fms(fms, c, x, a.bs, &raw const a.rmv, a.start, sc, sm, a.fine);
            if let Some(id) = a.cid {
                let (sp, mk, ms) = ((*st).second_pred, (*st).mask, (*st).mask_stride);
                set_comp(&raw mut (*fms).ms_buffers, sp, mk, ms, id);
            }
            let cl = if a.cl {
                ccl(c, (*st).cost_list.as_mut_ptr())
            } else {
                nm()
            };
            let (p1, p2, p3) = (&raw mut bm, &raw mut bst, &raw mut sbm);
            let sme = match a.mode {
                FullMode::Normal => full_ps(a.start, fms, a.step, cl, p1, p2, p3),
                FullMode::Obmc => obmc_full(a.start, fms, a.step, p1),
                FullMode::Refining8p => {
                    let e = ref_8p(fms, a.start, p1);
                    sbm = bm;
                    e
                }
            };
            out = R::Full(sme, bm, sbm, bst);
        }
        O::SubInit(a) => {
            ((*st).sub_ms, (*st).live_ref_mv) = (core::default_subpel_ms_params(), a.rmv);
            let (sms, cl) = (
                &raw mut (*st).sub_ms,
                if a.cl { (*st).cost_list.as_ptr() } else { np() },
            );
            mk_sms(sms, c, x, a.bs, &raw const (*st).live_ref_mv, cl);
            if let Some(id) = a.cid {
                let (sp, mk, ms) = ((*st).second_pred, (*st).mask, (*st).mask_stride);
                set_comp(&raw mut (*sms).var_params.ms_buffers, sp, mk, ms, id);
            }
            if let Some(fs) = a.fstop {
                (*sms).forced_stop = fs;
            }
            if a.no_cost {
                (*sms).mv_cost_params.mv_cost_type = MV_COST_NONE as MV_COST_TYPE;
            }
        }
        O::SubStep(a) => {
            let sms = &raw const (*st).sub_ms;
            let (ok, mut omv, mut dis, mut lsse) = (
                sub_in_rng(&raw const (*sms).mv_limits, a.start) != 0,
                MV { row: 0, col: 0 },
                0,
                0u32,
            );
            let var = if ok {
                let sp = a
                    .sse_ref
                    .map_or(&raw mut lsse, |r| &raw mut (*x).pred_sse[r as usize]);
                let f = if a.obmc {
                    obmc_sub
                } else {
                    (*c).mv_search_params.find_fractional_mv_step.unwrap()
                };
                let (s0, fl) = (
                    a.stats.map_or(np(), |s| s as *const _),
                    if a.fl {
                        (*st).frac_list.as_mut_ptr()
                    } else {
                        nm()
                    },
                );
                f(xd, m, sms, a.start, s0, &raw mut omv, &raw mut dis, sp, fl)
            } else {
                0
            };
            out = R::Subpel(ok, var, omv, lsse);
        }
        O::MvCost(mv, rm) => {
            let mc = (*x).mv_costs;
            let (jc, cs) = (
                (&raw const (*mc).nmv_joint_cost).cast(),
                (*mc).mv_cost_stack as *const *mut i32,
            );
            out = R::I32(mv_cost(
                &raw const mv,
                &raw const rm,
                jc,
                cs,
                MV_COST_WEIGHT,
            ));
        }
        O::BuildPred(a) => {
            let (pr, mut ip, mut sf) = (
                &raw const (*xd).plane[0].pre[a.other],
                core::default_inter_pred_params(),
                zeroed(),
            );
            let sfp = if a.frame_sf {
                sf_frm(&raw mut sf, (*pr).width, (*pr).height, a.w, a.h);
                &raw const sf
            } else {
                &raw const (*m).sf_identity
            };
            let (w, h, r, k, sx, sy, bd, hb, fl) =
                (a.pw, a.ph, a.mr, a.mc, a.sx, a.sy, a.bd, a.hb, a.flt);
            init_ip(&raw mut ip, w, h, r, k, sx, sy, bd, hb, 0, sfp, pr, fl);
            ip.conv_params = a.cp;
            bld_1ip(
                (*st).second_pred.cast_mut(),
                w,
                &raw const a.mv,
                &raw mut ip,
            );
        }
        O::EvalRd(bs, mv) => {
            let (orig, mut rds) = (core::dst_buffer_set(&(*xd).plane), zeroed());
            (*mb).mv[0].as_mv = mv;
            bld_ip(m, xd, (*xd).mi_row, (*xd).mi_col, &orig, bs, 0, 0);
            init_rd(&raw mut rds);
            est_yrd(c, x, &raw mut rds, i64::MAX, bs, max_tx_rect[bs as usize]);
            out = R::Rd(rds.rate, rds.dist);
        }
        O::SetPredSse(rf, s) => (*x).pred_sse[rf as usize] = s,
        O::ReadTplMv(i, r) => {
            let v = (*x).sb_enc.tpl_mv[i][r];
            out = R::OptMv((v.as_int != INVALID_MV as u32).then_some(v.as_mv));
        }
        O::QsortTpl(cd, n) => qsort(
            cd.as_mut_ptr().cast(),
            n,
            size_of::<core::TplCand>(),
            Some(compare_weight),
        ),
        O::ReadStartStack => out = R::I32((*(*st).args).start_mv_cnt),
        O::StackEntry(i, rf) => {
            let a = (*st).args;
            let ri = (*a).ref_mv_idx_stack[i];
            let v = (*(*a).single_newmv_valid.add(ri as usize))[rf as usize] != 0;
            out = R::StackEnt(ri, v, (*a).start_mv_stack[i]);
        }
        O::StackRefMv(ri, idx) => {
            let (rf, ex) = ((*mb).ref_frame.as_ptr(), &raw const (*x).mbmi_ext);
            out = R::Mv(stack_rmv(ri, rf, i32::from(idx), ex).as_mv);
        }
        O::PushStartStack(fmv, ri) => core::push_start_stack(&mut *(*st).args, fmv, ri),
        O::Drl(i, wr, sk) => {
            let d = (*st).mode_info.offset(i as isize);
            if let Some((mv, r, sm)) = wr {
                (
                    (*d).full_search_mv.as_int,
                    (*d).full_mv_rate,
                    (*d).full_mv_bestsme,
                ) = (mv, r, sm);
            }
            if sk {
                (*d).skip = 1;
            }
            out = R::DrlEntry(
                (*d).full_search_mv.as_int,
                (*d).full_mv_rate,
                (*d).full_mv_bestsme,
                (*d).drl_cost,
            );
        }
        O::ReadSubDrlEntry(i, rf) => {
            let (a, d, r, o) = (
                (*st).args,
                (*st).mode_info.offset(i as isize),
                rf as usize,
                i as isize,
            );
            let v = (*(*a).single_newmv_valid.offset(o))[r] != 0;
            out = R::SubDrlEntry(
                v,
                (*(*a).single_newmv.offset(o))[r].as_int,
                (*(*a).single_newmv_rate.offset(o))[r],
                (*d).skip,
                (*d).drl_cost,
            );
        }
        O::WriteMbmiMv(s, mv) => (*mb).mv[s] = mv,
        O::SimpleBuildAndVf(mr, mc, bs, mv) => {
            (*mb).mv[0] = mv;
            bld_ip(m, xd, mr, mc, np(), bs, 0, 0);
            let (mut sse, sp, dp) = (0u32, &(*x).plane[0].src, &(*xd).plane[0].dst);
            let vf = (*(*c).ppi).fn_ptr[bs as usize].vf.unwrap();
            out = R::VarSse(vf(sp.buf, sp.stride, dp.buf, dp.stride, &raw mut sse), sse);
        }
    }
    out
}

// SAFETY: caller guarantees `cpi`, `x`, `rate_mv`, `best_mv`, and when used
// `mode_info` / `args` point to valid encoder structures for the calling thread.
// All shared `cpi`/`cm` fields are read via disjoint raw pointers.
pub unsafe extern "C-unwind" fn av1_single_motion_search(
    c: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bs: BLOCK_SIZE,
    ri: i32,
    rmv: *mut i32,
    sr: i32,
    mi: *mut inter_mode_info,
    bmv: *mut int_mv,
    a: *mut HandleInterModeArgs,
) {
    let mut st = MsRawCtx::base(c, nm(), x);
    (st.mode_info, st.args) = (mi, a);
    let (mv, r) =
        core::single_motion_search_entry(bs, ri, sr, !a.is_null(), |o| exec_ms_op(&raw mut st, o));
    *bmv = mv;
    if r >= 0 {
        *rmv = r;
    }
}

// SAFETY: caller guarantees `cpi`, `x`, `cur_mv` (2 entries), `rate_mv`, and
// optional `mask` (at `mask_stride`) are valid for joint compound motion search.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_joint_motion_search(
    c: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bs: BLOCK_SIZE,
    cmv: *mut int_mv,
    mk: *const u8,
    ms: i32,
    rmv: *mut i32,
    a2: i32,
    it: i32,
    nc: bool,
) -> i32 {
    let mut sp = MaybeUninit::<crate::platform::Aligned16<[u8; 32768]>>::uninit();
    let mut st = MsRawCtx::base(c, nm(), x);
    (st.second_pred_mut, st.mask, st.mask_stride) = (sp.as_mut_ptr().cast(), mk, ms);
    let mut cur = [(*cmv.add(0)).as_mv, (*cmv.add(1)).as_mv];
    let (e, r) =
        core::joint_motion_search_entry(bs, &mut cur, a2, it, nc, |o| exec_ms_op(&raw mut st, o));
    ((*cmv.add(0)).as_mv, (*cmv.add(1)).as_mv, *rmv) = (cur[0], cur[1], r);
    e
}

// SAFETY: caller guarantees `cpi`, `x`, `this_mv`, `second_pred`, optional
// `mask`, and `rate_mv` are valid for single-reference compound motion search.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_compound_single_motion_search(
    c: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bs: BLOCK_SIZE,
    tmv: *mut MV,
    sp: *const u8,
    mk: *const u8,
    ms: i32,
    rmv: *mut i32,
    ri: i32,
) -> i32 {
    let mut st = MsRawCtx::base(c, nm(), x);
    (st.second_pred, st.mask, st.mask_stride) = (sp, mk, ms);
    let (sme, r) = core::compound_single_motion_search_entry(bs, &mut *tmv, ri, |o| {
        exec_ms_op(&raw mut st, o)
    });
    *rmv = r;
    sme
}

// SAFETY: caller guarantees `cpi`, `x`, and `cur_mv` (2 entries) are valid for
// inter-inter compound motion search.
pub unsafe extern "C-unwind" fn av1_interinter_compound_motion_search(
    c: *const AV1_COMP,
    x: *mut MACROBLOCK,
    cmv: *const int_mv,
    bs: BLOCK_SIZE,
    mode: PREDICTION_MODE,
) -> i32 {
    let mut sp = MaybeUninit::<crate::platform::Aligned16<[u16; 16384]>>::uninit();
    let mut st = MsRawCtx::base(c, nm(), x);
    st.second_pred_mut = sp.as_mut_ptr().cast();
    let cur = [(*cmv.add(0)).as_mv, (*cmv.add(1)).as_mv];
    core::interinter_compound_motion_search_entry(cur, bs, mode, |o| exec_ms_op(&raw mut st, o))
}

// SAFETY: caller guarantees `cpi`, `x`, `sse`, and `var` are valid for luma
// simple motion search on a non-intra frame (`num_planes == 1`).
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_simple_motion_search_sse_var(
    c: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    mr: i32,
    mc: i32,
    bs: BLOCK_SIZE,
    rf: i32,
    smv: FULLPEL_MV,
    np: i32,
    sub: i32,
    sse: *mut u32,
    var: *mut u32,
) -> int_mv {
    let mut st = MsRawCtx::base(c.cast_const(), c, x);
    let (mv, v, s) = core::simple_motion_search_entry(mr, mc, bs, rf, smv, np, sub, |o| {
        exec_ms_op(&raw mut st, o)
    });
    (*var, *sse) = (v, s);
    mv
}

#[cfg(test)]
mod tests {
    use ::core::cell::Cell;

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

    #[cfg(all(feature = "encode", not(miri)))]
    #[test]
    fn simple_motion_search_lag35_cpu2_bitstream_regression() {
        use crate::{
            EncodeConfig, EncodeFlags, Encoder, EncoderControl, Frame, Packet, PixelFormat,
            RateControlMode, Usage,
        };

        let (w, h) = (64usize, 64usize);
        let mut cfg = EncodeConfig::default_for(Usage::GoodQuality).unwrap();
        cfg.set_size(w as u32, h as u32)
            .set_threads(1)
            .set_limit(12)
            .set_lag_in_frames(35)
            .set_end_usage(RateControlMode::Q);
        let mut enc = Encoder::open(&cfg).unwrap();
        enc.set_control(EncoderControl::CpuUsed(2)).unwrap();
        enc.set_control(EncoderControl::CqLevel(32)).unwrap();

        let mut packets_seen = 0usize;
        let mut total_bytes = 0usize;
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut feed = |bytes: &[u8]| {
            for &b in bytes {
                hash ^= u64::from(b);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };

        let mut y = vec![0u8; w * h];
        let mut u = vec![128u8; (w / 2) * (h / 2)];
        let mut v = vec![128u8; (w / 2) * (h / 2)];
        for f in 0..12u32 {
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
                    feed(&fp.data);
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
                    feed(&fp.data);
                    got = true;
                }
            }
            if !got {
                break;
            }
        }
        // The lagged two-pass path calls `powf`, `exp` and `ln_1p`, whose last bits depend on the
        // platform's math library. Both digests come from the code before the safe-Rust rewrite
        // (`bc34aa7b7`), run on macOS (AArch64 and x86-64) and on Windows MSVC.
        let (expected_bytes, expected_hash) = if cfg!(windows) {
            (2128, 0x31e8_a163_a91a_a6b4)
        } else {
            (2103, 0x32fd_25c9_19af_87f4)
        };
        assert_eq!(packets_seen, 12);
        assert_eq!(total_bytes, expected_bytes);
        assert_eq!(hash, expected_hash);
    }
}
