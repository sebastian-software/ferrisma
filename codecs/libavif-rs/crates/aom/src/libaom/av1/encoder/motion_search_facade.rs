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
use crate::av1::common::mv::{
    convert_fullmv_to_mv, get_fullmv_from_mv, get_mv_from_fullmv, kZeroMv,
};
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
use crate::platform::c_assert;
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
    use crate::av1::common::blockd::compound_ref1_mode;
    use crate::av1::common::common_data::{block_size_high, block_size_wide};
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
    let diff = (*a.cast::<cand_mv_t>()).weight - (*b.cast::<cand_mv_t>()).weight;
    if diff < 0 {
        1
    } else if diff > 0 {
        -1
    } else {
        0
    }
}

// SAFETY: caller guarantees `cpi` has initialized `is_screen_content_type`,
// `gf_frame_index`, `ppi->gf_group`, and `oxcf.speed`.
#[inline]
unsafe fn use_fine_search_interval(cpi: *const AV1_COMP) -> i32 {
    let is_screen = *(&raw const (*cpi).is_screen_content_type) != 0;
    let gf_idx = *(&raw const (*cpi).gf_frame_index) as usize;
    let ppi = *(&raw const (*cpi).ppi);
    let update_type = i32::from(*(&raw const (*ppi).gf_group.update_type[gf_idx]));
    let speed = *(&raw const (*cpi).oxcf.speed);
    core::use_fine_search_interval(is_screen, update_type, speed)
}

// SAFETY: caller guarantees `cpi`, `x`, `rate_mv`, `best_mv`, and when used
// `mode_info` / `args` point to valid encoder structures for the calling thread.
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
    let xd = &raw mut (*x).e_mbd;
    let cm = &raw const (*cpi).common;
    let mv_search_params = &raw const (*cpi).mv_search_params;
    let num_planes = av1_num_planes(cm);
    let mbmi = *(*(&raw const (*xd).mi));
    let mut backup_yv12 = [core::default_buf_2d(); 3];
    let mut bestsme = i32::MAX;
    let ref_0 = i32::from(*(&raw const (*mbmi).ref_frame[ref_idx as usize]));
    let scaled_ref_frame = av1_get_scaled_ref_frame(cpi, ref_0);
    let mi_row = *(&raw const (*xd).mi_row);
    let mi_col = *(&raw const (*xd).mi_col);
    let mv_costs = *(&raw const (*x).mv_costs);

    if !scaled_ref_frame.is_null() {
        for i in 0..num_planes as usize {
            backup_yv12[i] = *(&raw const (*xd).plane[i].pre[ref_idx as usize]);
        }
        av1_setup_pre_planes(
            xd,
            ref_idx,
            scaled_ref_frame,
            mi_row,
            mi_col,
            ::core::ptr::null(),
            num_planes,
        );
    }

    let mv_step_param = *(&raw const (*mv_search_params).mv_step_param);
    let mut step_param = if *(&raw const (*cpi).sf.mv_sf.auto_mv_step_size) != 0
        && *(&raw const (*cm).show_frame) != 0
    {
        (av1_init_search_range((*(&raw const (*x).max_mv_context[ref_0 as usize])) as i32)
            + mv_step_param)
            / 2
    } else {
        mv_step_param
    };

    let ref_mv = av1_get_ref_mv(x, ref_idx).as_mv;
    let motion_mode = *(&raw const (*mbmi).motion_mode);
    let start_mv = if i32::from(motion_mode) != SIMPLE_TRANSLATION as i32 {
        let mv0 = (*(&raw const (*mbmi).mv[0])).as_mv;
        get_fullmv_from_mv(&raw const mv0)
    } else {
        get_fullmv_from_mv(&raw const ref_mv)
    };
    let fullpel_ref_mv = start_mv;

    let mut tpl_cands = [core::TplCand {
        fmv: FULLPEL_MV { row: 0, col: 0 },
        valid: false,
        weight: 0,
    }; 65];
    tpl_cands[0] = core::TplCand {
        fmv: start_mv,
        valid: true,
        weight: 0,
    };
    let mut cnt = 1usize;
    let mut total_weight = 0i32;

    if *(&raw const (*cpi).sf.mv_sf.full_pixel_search_level) == 0
        && i32::from(motion_mode) == SIMPLE_TRANSLATION as i32
        && *(&raw const (*x).sb_enc.tpl_data_count) != 0
    {
        let ppi = *(&raw const (*cpi).ppi);
        let tpl_bsize =
            convert_length_to_bsize(i32::from(*(&raw const (*ppi).tpl_data.tpl_bsize_1d)));
        let tplw = i32::from(mi_size_wide[tpl_bsize as usize]);
        let tplh = i32::from(mi_size_high[tpl_bsize as usize]);
        let nw = i32::from(mi_size_wide[bsize as usize]) / tplw;
        let nh = i32::from(mi_size_high[bsize as usize]) / tplh;
        let seq_params = *(&raw const (*cm).seq_params);
        let sb_size = *(&raw const (*seq_params).sb_size) as usize;
        let of_h = mi_row % i32::from(mi_size_high[sb_size]);
        let of_w = mi_col % i32::from(mi_size_wide[sb_size]);
        let tpl_stride = *(&raw const (*x).sb_enc.tpl_stride);
        let start = (of_h / tplh) * tpl_stride + (of_w / tplw);
        let ref_offset = (ref_0 - LAST_FRAME as i32) as usize;

        let (new_cnt, new_total, needs_sort) =
            core::collect_tpl_candidates(nw, nh, &mut tpl_cands, |k, l| {
                let idx = (start + k * tpl_stride + l) as usize;
                let mv = *(&raw const (*x).sb_enc.tpl_mv[idx][ref_offset]);
                if mv.as_int == INVALID_MV as u32 {
                    None
                } else {
                    Some(mv.as_mv)
                }
            });
        cnt = new_cnt;
        total_weight = new_total;
        if needs_sort {
            // Preserve exact platform `qsort` tie-breaking against upstream C.
            let mut raw_cands = [cand_mv_t {
                fmv: int_mv { as_int: 0 },
                weight: 0,
            }; 65];
            for i in 0..cnt {
                raw_cands[i] = cand_mv_t {
                    fmv: int_mv {
                        as_fullmv: tpl_cands[i].fmv,
                    },
                    weight: tpl_cands[i].weight,
                };
            }
            qsort(
                raw_cands.as_mut_ptr().cast::<::core::ffi::c_void>(),
                cnt,
                ::core::mem::size_of::<cand_mv_t>(),
                Some(compare_weight),
            );
            for i in 0..cnt {
                tpl_cands[i] = core::TplCand {
                    fmv: raw_cands[i].fmv.as_fullmv,
                    valid: true,
                    weight: raw_cands[i].weight,
                };
            }
        }
    }

    let cand_cnt = cnt.min(2);
    let skip_startmv_level = *(&raw const (*cpi).sf.mv_sf.skip_fullpel_search_using_startmv_refmv);
    if skip_startmv_level != 0 && i32::from(motion_mode) == SIMPLE_TRANSLATION as i32 {
        let mbmi_ref_mv_idx = (*mbmi).ref_mv_idx();
        let mbmi_mode = *(&raw const (*mbmi).mode);
        let mbmi_ref_frames = *(&raw const (*mbmi).ref_frame);
        let has_second = i32::from(mbmi_ref_frames[1]) > INTRA_FRAME;
        let single_newmv_valid = *(&raw const (*args).single_newmv_valid);
        for cand_idx in 0..cand_cnt {
            let fmv_cand = tpl_cands[cand_idx].fmv;
            let mut skip_cand_mv = false;
            let stack_cnt = *(&raw const (*args).start_mv_cnt);
            for stack_idx in 0..stack_cnt as usize {
                let mut this_ref_mv_idx = *(&raw const (*args).ref_mv_idx_stack[stack_idx]);
                let this_newmv_valid =
                    (*single_newmv_valid.add(this_ref_mv_idx as usize))[ref_0 as usize];
                if this_newmv_valid == 0 && this_ref_mv_idx != mbmi_ref_mv_idx {
                    continue;
                }
                let fmv_stack = *(&raw const (*args).start_mv_stack[stack_idx]);
                if i32::from(mbmi_mode) == NEAR_NEWMV as i32
                    || i32::from(mbmi_mode) == NEW_NEARMV as i32
                {
                    c_assert!(
                        has_second,
                        c"has_second_ref(mbmi)",
                        c"upstream/aom/av1/encoder/motion_search_facade.c",
                        209,
                        c"av1_single_motion_search"
                    );
                    this_ref_mv_idx = this_ref_mv_idx.wrapping_add(1);
                }
                let this_ref_mv = av1_get_ref_mv_from_stack(
                    ref_idx,
                    mbmi_ref_frames.as_ptr(),
                    i32::from(this_ref_mv_idx),
                    &raw const (*x).mbmi_ext,
                )
                .as_mv;
                c_assert!(
                    !(*(&raw const (*args).ref_mv_idx_stack[stack_idx]) == mbmi_ref_mv_idx)
                        || this_ref_mv.row == ref_mv.row,
                    c"IMPLIES(args->ref_mv_idx_stack[stack_idx] == mbmi->ref_mv_idx, this_ref_mv.row == ref_mv.row)",
                    c"upstream/aom/av1/encoder/motion_search_facade.c",
                    218,
                    c"av1_single_motion_search"
                );
                c_assert!(
                    !(*(&raw const (*args).ref_mv_idx_stack[stack_idx]) == mbmi_ref_mv_idx)
                        || this_ref_mv.col == ref_mv.col,
                    c"IMPLIES(args->ref_mv_idx_stack[stack_idx] == mbmi->ref_mv_idx, this_ref_mv.col == ref_mv.col)",
                    c"upstream/aom/av1/encoder/motion_search_facade.c",
                    220,
                    c"av1_single_motion_search"
                );
                let this_fullpel_ref_mv = get_fullmv_from_mv(&raw const this_ref_mv);
                if core::should_skip_start_mv_cand(
                    skip_startmv_level,
                    fmv_cand,
                    fmv_stack,
                    fullpel_ref_mv,
                    this_fullpel_ref_mv,
                ) {
                    skip_cand_mv = true;
                    break;
                }
            }
            if skip_cand_mv {
                tpl_cands[cand_idx].valid = false;
            } else {
                let start_mv_cnt = *(&raw const (*args).start_mv_cnt);
                c_assert!(
                    start_mv_cnt < 3 * 2,
                    c"args->start_mv_cnt < MAX_REF_MV_SEARCH * 2",
                    c"upstream/aom/av1/encoder/motion_search_facade.c",
                    252,
                    c"av1_single_motion_search"
                );
                *(&raw mut (*args).start_mv_stack[start_mv_cnt as usize]) = fmv_cand;
                *(&raw mut (*args).ref_mv_idx_stack[start_mv_cnt as usize]) = mbmi_ref_mv_idx;
                *(&raw mut (*args).start_mv_cnt) = start_mv_cnt + 1;
            }
        }
    }

    let mv_sf = &raw const (*cpi).sf.mv_sf;
    let search_method = av1_get_default_mv_search_method(x, mv_sf, bsize);
    let src_search_site_cfg = av1_get_search_site_config(cpi, x, search_method);
    if search_range < i32::MAX {
        let cfg = src_search_site_cfg.add(search_method_lookup[search_method as usize] as usize);
        let num_steps = *(&raw const (*cfg).num_search_steps);
        let radii = &*(&raw const (*cfg).radius);
        step_param =
            core::adjust_step_param_for_search_range(step_param, search_range, num_steps, radii);
    }

    let mut cost_list = [0_i32; 5];
    let mut best_mv_stats = FULLPEL_MV_STATS {
        err_cost: 0,
        distortion: 0,
        sse: 0,
    };
    let mut second_best_mv = int_mv {
        as_int: INVALID_MV as u32,
    };
    (*best_mv).as_int = INVALID_MV as u32;
    let fine_search_interval = use_fine_search_interval(cpi);
    let mut full_ms_params = core::default_fullpel_ms_params();

    match i32::from(motion_mode) {
        0 => {
            let mut sum_weight = 0;
            for cand in &tpl_cands[..cand_cnt] {
                if !cand.valid {
                    continue;
                }
                let smv = cand.fmv;
                let mut this_best_mv = FULLPEL_MV { row: 0, col: 0 };
                let mut this_second_best_mv = FULLPEL_MV { row: 0, col: 0 };
                let mut this_mv_stats = FULLPEL_MV_STATS {
                    err_cost: 0,
                    distortion: 0,
                    sse: 0,
                };
                av1_make_default_fullpel_ms_params(
                    &raw mut full_ms_params,
                    cpi,
                    x,
                    bsize,
                    &raw const ref_mv,
                    smv,
                    src_search_site_cfg,
                    search_method,
                    fine_search_interval,
                );
                let thissme = av1_full_pixel_search(
                    smv,
                    &raw mut full_ms_params,
                    step_param,
                    cond_cost_list(cpi, cost_list.as_mut_ptr()),
                    &raw mut this_best_mv,
                    &raw mut this_mv_stats,
                    &raw mut this_second_best_mv,
                );
                if thissme < bestsme {
                    bestsme = thissme;
                    (*best_mv).as_fullmv = this_best_mv;
                    best_mv_stats = this_mv_stats;
                    second_best_mv.as_fullmv = this_second_best_mv;
                }
                sum_weight += cand.weight;
                if 4 * sum_weight > 3 * total_weight {
                    break;
                }
            }
        }
        1 => {
            av1_make_default_fullpel_ms_params(
                &raw mut full_ms_params,
                cpi,
                x,
                bsize,
                &raw const ref_mv,
                start_mv,
                src_search_site_cfg,
                search_method,
                fine_search_interval,
            );
            bestsme = av1_obmc_full_pixel_search(
                start_mv,
                &raw mut full_ms_params,
                step_param,
                &raw mut (*best_mv).as_fullmv,
            );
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

    if (*best_mv).as_int == INVALID_MV as u32 {
        return;
    }

    if !scaled_ref_frame.is_null() {
        for i in 0..num_planes as usize {
            *(&raw mut (*xd).plane[i].pre[ref_idx as usize]) = backup_yv12[i];
        }
    }

    let skip_newmv_drl = *(&raw const (*cpi).sf.inter_sf.skip_newmv_in_drl);
    let nmv_joint_cost = (&raw const (*mv_costs).nmv_joint_cost).cast::<i32>();
    let mv_cost_stack = *(&raw const (*mv_costs).mv_cost_stack) as *const *mut i32;

    if skip_newmv_drl >= 2
        && i32::from(motion_mode) == SIMPLE_TRANSLATION as i32
        && (*best_mv).as_int != INVALID_MV as u32
    {
        let this_mv = int_mv {
            as_mv: get_mv_from_fullmv(&raw const (*best_mv).as_fullmv),
        };
        let ref_mv_idx = i32::from((*mbmi).ref_mv_idx());
        let this_mv_rate = av1_mv_bit_cost(
            &raw const this_mv.as_mv,
            &raw const ref_mv,
            nmv_joint_cost,
            mv_cost_stack,
            MV_COST_WEIGHT,
        );
        let cur_mi = mode_info.offset(ref_mv_idx as isize);
        (*cur_mi).full_search_mv.as_int = this_mv.as_int;
        (*cur_mi).full_mv_rate = this_mv_rate;
        (*cur_mi).full_mv_bestsme = bestsme;
        let this_drl_cost = (*cur_mi).drl_cost;
        for prev_ref_idx in 0..ref_mv_idx {
            let prev_mi = mode_info.offset(prev_ref_idx as isize);
            if core::drl_fullpel_early_skip(
                skip_newmv_drl,
                this_mv.as_int,
                this_mv_rate,
                bestsme,
                this_drl_cost,
                (*prev_mi).full_search_mv.as_int,
                (*prev_mi).full_mv_rate,
                (*prev_mi).full_mv_bestsme,
                (*prev_mi).drl_cost,
            ) {
                (*best_mv).as_int = INVALID_MV as u32;
                return;
            }
        }
    }

    let force_integer = *(&raw const (*cpi).common.features.cur_frame_force_integer_mv);
    if force_integer {
        convert_fullmv_to_mv(best_mv);
    }

    let mut best_mv_rate = 0;
    let mut mv_rate_calculated = false;
    if bestsme < i32::MAX && !force_integer {
        let mut fractional_ms_list = [int_mv {
            as_int: INVALID_MV as u32,
        }; 3];
        let mut dis = 0;
        let mut ms_params = core::default_subpel_ms_params();
        av1_make_default_subpel_ms_params(
            &raw mut ms_params,
            cpi,
            x,
            bsize,
            &raw const ref_mv,
            cost_list.as_ptr(),
        );
        let mut subpel_start_mv = get_mv_from_fullmv(&raw const (*best_mv).as_fullmv);
        c_assert!(
            av1_is_subpelmv_in_range(&raw const ms_params.mv_limits, subpel_start_mv) != 0,
            c"av1_is_subpelmv_in_range(&ms_params.mv_limits, subpel_start_mv)",
            c"upstream/aom/av1/encoder/motion_search_facade.c",
            411,
            c"av1_single_motion_search"
        );
        let find_frac = (*(&raw const (*mv_search_params).find_fractional_mv_step))
            .expect("non-null function pointer");
        let pred_sse_ptr = &raw mut (*x).pred_sse[ref_0 as usize];

        match i32::from(motion_mode) {
            0 => {
                if *(&raw const (*mv_sf).use_accurate_subpel_search) != 0 {
                    let disable_second = *(&raw const (*mv_sf).disable_second_mv);
                    let try_second = second_best_mv.as_int != INVALID_MV as u32
                        && second_best_mv.as_int != (*best_mv).as_int
                        && disable_second <= 1;
                    let best_mv_var = find_frac(
                        xd,
                        cm,
                        &raw const ms_params,
                        subpel_start_mv,
                        &raw const best_mv_stats,
                        &raw mut (*best_mv).as_mv,
                        &raw mut dis,
                        pred_sse_ptr,
                        fractional_ms_list.as_mut_ptr(),
                    );
                    if try_second {
                        let orig_dst = BUFFER_SET {
                            plane: [
                                *(&raw const (*xd).plane[0].dst.buf),
                                *(&raw const (*xd).plane[1].dst.buf),
                                *(&raw const (*xd).plane[2].dst.buf),
                            ],
                            stride: [
                                *(&raw const (*xd).plane[0].dst.stride),
                                *(&raw const (*xd).plane[1].dst.stride),
                                *(&raw const (*xd).plane[2].dst.stride),
                            ],
                        };
                        let mut this_best_mv_0 = MV { row: 0, col: 0 };
                        subpel_start_mv = get_mv_from_fullmv(&raw const second_best_mv.as_fullmv);
                        if av1_is_subpelmv_in_range(&raw const ms_params.mv_limits, subpel_start_mv)
                            != 0
                        {
                            let mut sse = 0u32;
                            let this_var = find_frac(
                                xd,
                                cm,
                                &raw const ms_params,
                                subpel_start_mv,
                                ::core::ptr::null(),
                                &raw mut this_best_mv_0,
                                &raw mut dis,
                                &raw mut sse,
                                fractional_ms_list.as_mut_ptr(),
                            );
                            if disable_second == 0 && this_var != i32::MAX {
                                let rdmult = *(&raw const (*x).rdmult);
                                (*mbmi).mv[0].as_mv = (*best_mv).as_mv;
                                av1_enc_build_inter_predictor(
                                    cm, xd, mi_row, mi_col, &orig_dst, bsize, 0, 0,
                                );
                                let mut this_rd_stats = RD_STATS {
                                    rate: 0,
                                    zero_rate: 0,
                                    dist: 0,
                                    rdcost: 0,
                                    sse: 0,
                                    skip_txfm: 0,
                                };
                                av1_init_rd_stats(&raw mut this_rd_stats);
                                av1_estimate_txfm_yrd(
                                    cpi,
                                    x,
                                    &raw mut this_rd_stats,
                                    i64::MAX,
                                    bsize,
                                    max_txsize_rect_lookup[bsize as usize],
                                );
                                let this_mv_rate_0 = av1_mv_bit_cost(
                                    &raw const (*best_mv).as_mv,
                                    &raw const ref_mv,
                                    nmv_joint_cost,
                                    mv_cost_stack,
                                    MV_COST_WEIGHT,
                                );
                                let rd = core::rd_cost(
                                    rdmult,
                                    this_mv_rate_0 + this_rd_stats.rate,
                                    this_rd_stats.dist,
                                );
                                (*mbmi).mv[0].as_mv = this_best_mv_0;
                                av1_enc_build_inter_predictor(
                                    cm, xd, mi_row, mi_col, &orig_dst, bsize, 0, 0,
                                );
                                let mut tmp_rd_stats = RD_STATS {
                                    rate: 0,
                                    zero_rate: 0,
                                    dist: 0,
                                    rdcost: 0,
                                    sse: 0,
                                    skip_txfm: 0,
                                };
                                av1_init_rd_stats(&raw mut tmp_rd_stats);
                                av1_estimate_txfm_yrd(
                                    cpi,
                                    x,
                                    &raw mut tmp_rd_stats,
                                    i64::MAX,
                                    bsize,
                                    max_txsize_rect_lookup[bsize as usize],
                                );
                                let tmp_mv_rate = av1_mv_bit_cost(
                                    &raw const this_best_mv_0,
                                    &raw const ref_mv,
                                    nmv_joint_cost,
                                    mv_cost_stack,
                                    MV_COST_WEIGHT,
                                );
                                let tmp_rd = core::rd_cost(
                                    rdmult,
                                    tmp_rd_stats.rate + tmp_mv_rate,
                                    tmp_rd_stats.dist,
                                );
                                if tmp_rd < rd {
                                    (*best_mv).as_mv = this_best_mv_0;
                                    *pred_sse_ptr = sse;
                                }
                            } else if this_var < best_mv_var {
                                (*best_mv).as_mv = this_best_mv_0;
                                *pred_sse_ptr = sse;
                            }
                        }
                    }
                } else {
                    find_frac(
                        xd,
                        cm,
                        &raw const ms_params,
                        subpel_start_mv,
                        &raw const best_mv_stats,
                        &raw mut (*best_mv).as_mv,
                        &raw mut dis,
                        pred_sse_ptr,
                        ::core::ptr::null_mut(),
                    );
                }
            }
            1 => {
                av1_find_best_obmc_sub_pixel_tree_up(
                    xd,
                    cm,
                    &raw const ms_params,
                    subpel_start_mv,
                    ::core::ptr::null(),
                    &raw mut (*best_mv).as_mv,
                    &raw mut dis,
                    pred_sse_ptr,
                    ::core::ptr::null_mut(),
                );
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

        if skip_newmv_drl >= 1
            && !args.is_null()
            && i32::from(motion_mode) == SIMPLE_TRANSLATION as i32
            && (*best_mv).as_int != INVALID_MV as u32
        {
            let ref_mv_idx = i32::from((*mbmi).ref_mv_idx());
            best_mv_rate = av1_mv_bit_cost(
                &raw const (*best_mv).as_mv,
                &raw const ref_mv,
                nmv_joint_cost,
                mv_cost_stack,
                MV_COST_WEIGHT,
            );
            mv_rate_calculated = true;
            let single_newmv_valid = *(&raw const (*args).single_newmv_valid);
            let single_newmv = *(&raw const (*args).single_newmv);
            let single_newmv_rate = *(&raw const (*args).single_newmv_rate);
            let cur_drl_cost = (*mode_info.offset(ref_mv_idx as isize)).drl_cost;
            for prev_ref_idx in 0..ref_mv_idx {
                if (*single_newmv_valid.offset(prev_ref_idx as isize))[ref_0 as usize] == 0 {
                    continue;
                }
                if (*best_mv).as_int
                    == (*single_newmv.offset(prev_ref_idx as isize))[ref_0 as usize].as_int
                {
                    let prev_mi = mode_info.offset(prev_ref_idx as isize);
                    if (*prev_mi).skip != 0
                        || (*single_newmv_rate.offset(prev_ref_idx as isize))[ref_0 as usize]
                            + (*prev_mi).drl_cost
                            <= best_mv_rate + cur_drl_cost
                    {
                        (*mode_info.offset(ref_mv_idx as isize)).skip = 1;
                        break;
                    }
                }
            }
        }
    }

    *rate_mv = if mv_rate_calculated {
        best_mv_rate
    } else {
        av1_mv_bit_cost(
            &raw const (*best_mv).as_mv,
            &raw const ref_mv,
            nmv_joint_cost,
            mv_cost_stack,
            MV_COST_WEIGHT,
        )
    };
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
    let cm = &raw const (*cpi).common;
    let num_planes = av1_num_planes(cm);
    let pw = i32::from(block_size_wide[bsize as usize]);
    let ph = i32::from(block_size_high[bsize as usize]);
    let xd = &raw mut (*x).e_mbd;
    let mbmi = *(*(&raw const (*xd).mi));
    let refs = [
        i32::from(*(&raw const (*mbmi).ref_frame[0])),
        i32::from(*(&raw const (*mbmi).ref_frame[1])),
    ];
    c_assert!(
        refs[1] > INTRA_FRAME,
        c"has_second_ref(mbmi)",
        c"upstream/aom/av1/encoder/motion_search_facade.c",
        559,
        c"av1_joint_motion_search"
    );
    let init_mv = [*cur_mv.add(0), *cur_mv.add(1)];
    let mv_costs = *(&raw const (*x).mv_costs);
    let mut ref_mv = [int_mv { as_int: 0 }; 2];
    let interp_filters = av1_broadcast_interp_filter(EIGHTTAP_REGULAR);
    let mut inter_pred_params = core::default_inter_pred_params();
    let mi_row = *(&raw const (*xd).mi_row);
    let mi_col = *(&raw const (*xd).mi_col);
    let mut backup_yv12 = [[core::default_buf_2d(); 3]; 2];
    let mut last_besterr = [i32::MAX, i32::MAX];
    let scaled_ref_frame = [
        av1_get_scaled_ref_frame(cpi, refs[0]),
        av1_get_scaled_ref_frame(cpi, refs[1]),
    ];
    let mut second_pred16 = MaybeUninit::<crate::platform::Aligned16<[u8; 32768]>>::uninit();
    let second_pred = get_buf_by_bd(xd, second_pred16.as_mut_ptr().cast::<u8>());
    let mut best_mv = int_mv { as_int: 0 };
    let mut second_best_mv = int_mv { as_int: 0 };

    for ite in 0..(2 * joint_me_num_refine_iter) {
        let id = (ite % 2) as usize;
        let other = 1 - id;
        let cur_id = *cur_mv.add(id);
        let cur_other = *cur_mv.add(other);
        if core::joint_refine_should_break(
            ite,
            cur_other.as_int,
            init_mv[other].as_int,
            cur_id.as_int,
            init_mv[id].as_int,
            cur_id.as_mv,
            init_mv[id].as_mv,
        ) {
            break;
        }
        for ref_0 in 0..2usize {
            ref_mv[ref_0] = av1_get_ref_mv(x, ref_0 as i32);
            if !scaled_ref_frame[ref_0].is_null() {
                for i in 0..num_planes as usize {
                    backup_yv12[ref_0][i] = *(&raw const (*xd).plane[i].pre[ref_0]);
                }
                av1_setup_pre_planes(
                    xd,
                    ref_0 as i32,
                    scaled_ref_frame[ref_0],
                    mi_row,
                    mi_col,
                    ::core::ptr::null(),
                    num_planes,
                );
            }
        }
        c_assert!(
            scaled_ref_frame[0].is_null()
                || (*(&raw const (*cm).width)
                    == *(&raw const (*scaled_ref_frame[0]).c2rust_unnamed_1.c2rust_unnamed.y_crop_width)
                    && *(&raw const (*cm).height)
                        == *(&raw const (*scaled_ref_frame[0]).c2rust_unnamed_2.c2rust_unnamed.y_crop_height)),
            c"IMPLIES(scaled_ref_frame[0] != NULL, cm->width == scaled_ref_frame[0]->y_crop_width && cm->height == scaled_ref_frame[0]->y_crop_height)",
            c"upstream/aom/av1/encoder/motion_search_facade.c",
            625,
            c"av1_joint_motion_search"
        );
        c_assert!(
            scaled_ref_frame[1].is_null()
                || (*(&raw const (*cm).width)
                    == *(&raw const (*scaled_ref_frame[1]).c2rust_unnamed_1.c2rust_unnamed.y_crop_width)
                    && *(&raw const (*cm).height)
                        == *(&raw const (*scaled_ref_frame[1]).c2rust_unnamed_2.c2rust_unnamed.y_crop_height)),
            c"IMPLIES(scaled_ref_frame[1] != NULL, cm->width == scaled_ref_frame[1]->y_crop_width && cm->height == scaled_ref_frame[1]->y_crop_height)",
            c"upstream/aom/av1/encoder/motion_search_facade.c",
            628,
            c"av1_joint_motion_search"
        );

        let bd = *(&raw const (*xd).bd);
        av1_init_inter_params(
            &raw mut inter_pred_params,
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
            interp_filters,
        );
        inter_pred_params.conv_params = get_conv_params(0, 0, bd);
        av1_enc_build_one_inter_predictor(
            second_pred,
            pw,
            &raw const (*cur_mv.add(other)).as_mv,
            &raw mut inter_pred_params,
        );

        let mut orig_yv12 = core::default_buf_2d();
        if id != 0 {
            orig_yv12 = *(&raw const (*xd).plane[0].pre[0]);
            *(&raw mut (*xd).plane[0].pre[0]) = *(&raw const (*xd).plane[0].pre[id]);
        }

        let mut full_ms_params = core::default_fullpel_ms_params();
        let mut best_mv_stats = FULLPEL_MV_STATS {
            err_cost: 0,
            distortion: 0,
            sse: 0,
        };
        let mv_sf = &raw const (*cpi).sf.mv_sf;
        let search_method = av1_get_default_mv_search_method(x, mv_sf, bsize);
        let src_search_sites = av1_get_search_site_config(cpi, x, search_method);
        let start_fullmv = get_fullmv_from_mv(&raw const (*cur_mv.add(id)).as_mv);
        av1_make_default_fullpel_ms_params(
            &raw mut full_ms_params,
            cpi,
            x,
            bsize,
            &raw const ref_mv[id].as_mv,
            start_fullmv,
            src_search_sites,
            search_method,
            0,
        );
        av1_set_ms_compound_refs(
            &raw mut full_ms_params.ms_buffers,
            second_pred,
            mask,
            mask_stride,
            id as i32,
        );
        let mut bestsme = if *(&raw const (*mv_sf).disable_extensive_joint_motion_search) == 0
            && u32::from(*(&raw const (*mbmi).interinter_comp.type_0)) != COMPOUND_WEDGE
        {
            av1_full_pixel_search(
                start_fullmv,
                &raw mut full_ms_params,
                5,
                ::core::ptr::null_mut(),
                &raw mut best_mv.as_fullmv,
                &raw mut best_mv_stats,
                &raw mut second_best_mv.as_fullmv,
            )
        } else {
            let sme = av1_refining_search_8p_c(
                &raw mut full_ms_params,
                start_fullmv,
                &raw mut best_mv.as_fullmv,
            );
            second_best_mv = best_mv;
            sme
        };
        let try_second = second_best_mv.as_int != INVALID_MV as u32
            && second_best_mv.as_int != best_mv.as_int
            && allow_second_mv != 0;

        if id != 0 {
            *(&raw mut (*xd).plane[0].pre[0]) = orig_yv12;
        }
        for ref_0 in 0..2usize {
            if !scaled_ref_frame[ref_0].is_null() {
                for i in 0..num_planes as usize {
                    *(&raw mut (*xd).plane[i].pre[ref_0]) = backup_yv12[ref_0][i];
                }
            }
        }

        let mut orig_sf: *const scale_factors = ::core::ptr::null();
        if id != 0 {
            orig_yv12 = *(&raw const (*xd).plane[0].pre[0]);
            *(&raw mut (*xd).plane[0].pre[0]) = *(&raw const (*xd).plane[0].pre[id]);
            orig_sf = *(&raw const (*xd).block_ref_scale_factors[0]);
            *(&raw mut (*xd).block_ref_scale_factors[0]) =
                *(&raw const (*xd).block_ref_scale_factors[id]);
        }

        let force_integer = *(&raw const (*cpi).common.features.cur_frame_force_integer_mv);
        if force_integer {
            convert_fullmv_to_mv(&raw mut best_mv);
        }
        if bestsme < i32::MAX && !force_integer {
            let mut dis = 0;
            let mut sse = 0u32;
            let mut ms_params = core::default_subpel_ms_params();
            av1_make_default_subpel_ms_params(
                &raw mut ms_params,
                cpi,
                x,
                bsize,
                &raw const ref_mv[id].as_mv,
                ::core::ptr::null(),
            );
            av1_set_ms_compound_refs(
                &raw mut ms_params.var_params.ms_buffers,
                second_pred,
                mask,
                mask_stride,
                id as i32,
            );
            ms_params.forced_stop = EIGHTH_PEL as SUBPEL_FORCE_STOP;
            if use_subpel_mv_cost_none {
                ms_params.mv_cost_params.mv_cost_type = MV_COST_NONE as MV_COST_TYPE;
            }
            let start_mv = get_mv_from_fullmv(&raw const best_mv.as_fullmv);
            c_assert!(
                av1_is_subpelmv_in_range(&raw const ms_params.mv_limits, start_mv) != 0,
                c"av1_is_subpelmv_in_range(&ms_params.mv_limits, start_mv)",
                c"upstream/aom/av1/encoder/motion_search_facade.c",
                727,
                c"av1_joint_motion_search"
            );
            let find_frac = (*(&raw const (*cpi).mv_search_params.find_fractional_mv_step))
                .expect("non-null function pointer");
            bestsme = find_frac(
                xd,
                cm,
                &raw const ms_params,
                start_mv,
                ::core::ptr::null(),
                &raw mut best_mv.as_mv,
                &raw mut dis,
                &raw mut sse,
                ::core::ptr::null_mut(),
            );
            if try_second {
                let mut this_best_mv = MV { row: 0, col: 0 };
                let subpel_start_mv = get_mv_from_fullmv(&raw const second_best_mv.as_fullmv);
                if av1_is_subpelmv_in_range(&raw const ms_params.mv_limits, subpel_start_mv) != 0 {
                    let thissme = find_frac(
                        xd,
                        cm,
                        &raw const ms_params,
                        subpel_start_mv,
                        ::core::ptr::null(),
                        &raw mut this_best_mv,
                        &raw mut dis,
                        &raw mut sse,
                        ::core::ptr::null_mut(),
                    );
                    if thissme < bestsme {
                        best_mv.as_mv = this_best_mv;
                        bestsme = thissme;
                    }
                }
            }
        }
        if id != 0 {
            *(&raw mut (*xd).plane[0].pre[0]) = orig_yv12;
            *(&raw mut (*xd).block_ref_scale_factors[0]) = orig_sf;
        }
        if bestsme >= last_besterr[id] {
            break;
        }
        *cur_mv.add(id) = best_mv;
        last_besterr[id] = bestsme;
    }

    let nmv_joint_cost = (&raw const (*mv_costs).nmv_joint_cost).cast::<i32>();
    let mv_cost_stack = *(&raw const (*mv_costs).mv_cost_stack) as *const *mut i32;
    let mut total_rate = 0;
    for ref_0 in 0..2 {
        let curr_ref_mv = av1_get_ref_mv(x, ref_0);
        total_rate += av1_mv_bit_cost(
            &raw const (*cur_mv.offset(ref_0 as isize)).as_mv,
            &raw const curr_ref_mv.as_mv,
            nmv_joint_cost,
            mv_cost_stack,
            MV_COST_WEIGHT,
        );
    }
    *rate_mv = total_rate;
    last_besterr[0].min(last_besterr[1])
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
    let cm = &raw const (*cpi).common;
    let num_planes = av1_num_planes(cm);
    let xd = &raw mut (*x).e_mbd;
    let mbmi = *(*(&raw const (*xd).mi));
    let ref_frames = *(&raw const (*mbmi).ref_frame);
    let ref_0 = i32::from(ref_frames[ref_idx as usize]);
    let ref_mv = av1_get_ref_mv(x, ref_idx);
    let pd = &raw mut (*xd).plane[0];
    let mv_costs = *(&raw const (*x).mv_costs);
    let mut backup_yv12 = [core::default_buf_2d(); 3];
    let scaled_ref_frame = av1_get_scaled_ref_frame(cpi, ref_0);
    c_assert!(
        i32::from(ref_frames[1]) > INTRA_FRAME
            || (ref_idx == 0 && core::is_interintra_mode(ref_frames)),
        c"has_second_ref(mbmi) || (ref_idx == 0 && is_interintra_mode(mbmi))",
        c"upstream/aom/av1/encoder/motion_search_facade.c",
        792,
        c"av1_compound_single_motion_search"
    );

    let mut orig_yv12 = core::default_buf_2d();
    if ref_idx != 0 {
        orig_yv12 = *(&raw const (*pd).pre[0]);
        *(&raw mut (*pd).pre[0]) = *(&raw const (*pd).pre[ref_idx as usize]);
    }
    if !scaled_ref_frame.is_null() {
        for i in 0..num_planes as usize {
            backup_yv12[i] = *(&raw const (*xd).plane[i].pre[ref_idx as usize]);
        }
        av1_setup_pre_planes(
            xd,
            0,
            scaled_ref_frame,
            *(&raw const (*xd).mi_row),
            *(&raw const (*xd).mi_col),
            ::core::ptr::null(),
            num_planes,
        );
    }

    let mut best_mv = int_mv { as_int: 0 };
    let mut full_ms_params = core::default_fullpel_ms_params();
    let mut best_mv_stats = FULLPEL_MV_STATS {
        err_cost: 0,
        distortion: 0,
        sse: 0,
    };
    let search_method = av1_get_default_mv_search_method(x, &raw const (*cpi).sf.mv_sf, bsize);
    let src_search_sites = av1_get_search_site_config(cpi, x, search_method);
    let start_fullmv = get_fullmv_from_mv(this_mv);
    av1_make_default_fullpel_ms_params(
        &raw mut full_ms_params,
        cpi,
        x,
        bsize,
        &raw const ref_mv.as_mv,
        start_fullmv,
        src_search_sites,
        search_method,
        0,
    );
    av1_set_ms_compound_refs(
        &raw mut full_ms_params.ms_buffers,
        second_pred,
        mask,
        mask_stride,
        ref_idx,
    );
    let mut bestsme = av1_full_pixel_search(
        start_fullmv,
        &raw mut full_ms_params,
        5,
        ::core::ptr::null_mut(),
        &raw mut best_mv.as_fullmv,
        &raw mut best_mv_stats,
        ::core::ptr::null_mut(),
    );

    if !scaled_ref_frame.is_null() {
        for i in 0..num_planes as usize {
            *(&raw mut (*xd).plane[i].pre[0]) = backup_yv12[i];
        }
    }
    let mut orig_sf: *const scale_factors = ::core::ptr::null();
    if ref_idx != 0 {
        orig_sf = *(&raw const (*xd).block_ref_scale_factors[0]);
        *(&raw mut (*xd).block_ref_scale_factors[0]) =
            *(&raw const (*xd).block_ref_scale_factors[ref_idx as usize]);
    }

    let force_integer = *(&raw const (*cpi).common.features.cur_frame_force_integer_mv);
    if force_integer {
        convert_fullmv_to_mv(&raw mut best_mv);
    }
    if bestsme < i32::MAX && !force_integer {
        let mut dis = 0;
        let mut sse = 0u32;
        let mut ms_params = core::default_subpel_ms_params();
        av1_make_default_subpel_ms_params(
            &raw mut ms_params,
            cpi,
            x,
            bsize,
            &raw const ref_mv.as_mv,
            ::core::ptr::null(),
        );
        av1_set_ms_compound_refs(
            &raw mut ms_params.var_params.ms_buffers,
            second_pred,
            mask,
            mask_stride,
            ref_idx,
        );
        ms_params.forced_stop = EIGHTH_PEL as SUBPEL_FORCE_STOP;
        let start_mv = get_mv_from_fullmv(&raw const best_mv.as_fullmv);
        c_assert!(
            av1_is_subpelmv_in_range(&raw const ms_params.mv_limits, start_mv) != 0,
            c"av1_is_subpelmv_in_range(&ms_params.mv_limits, start_mv)",
            c"upstream/aom/av1/encoder/motion_search_facade.c",
            871,
            c"av1_compound_single_motion_search"
        );
        bestsme = (*(&raw const (*cpi).mv_search_params.find_fractional_mv_step))
            .expect("non-null function pointer")(
            xd,
            cm,
            &raw const ms_params,
            start_mv,
            &raw const best_mv_stats,
            &raw mut best_mv.as_mv,
            &raw mut dis,
            &raw mut sse,
            ::core::ptr::null_mut(),
        );
    }
    if ref_idx != 0 {
        *(&raw mut (*pd).pre[0]) = orig_yv12;
        *(&raw mut (*xd).block_ref_scale_factors[0]) = orig_sf;
    }
    if bestsme < i32::MAX {
        *this_mv = best_mv.as_mv;
    }
    *rate_mv = av1_mv_bit_cost(
        this_mv,
        &raw const ref_mv.as_mv,
        (&raw const (*mv_costs).nmv_joint_cost).cast::<i32>(),
        *(&raw const (*mv_costs).mv_cost_stack) as *const *mut i32,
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
    let mbmi = *(*(&raw const (*xd).mi));
    let mut tmp_mv = [*cur_mv.add(0), *cur_mv.add(1)];
    let mut tmp_rate_mv = 0;
    *(&raw mut (*mbmi).interinter_comp.seg_mask) =
        if u32::from(*(&raw const (*mbmi).interinter_comp.type_0)) == COMPOUND_AVERAGE {
            ::core::ptr::null_mut()
        } else {
            *(&raw const (*xd).seg_mask)
        };
    let Some(which) = core::interinter_compound_which(this_mode) else {
        return 0;
    };
    let comp_data = &raw const (*mbmi).interinter_comp;
    let sb_type = *(&raw const (*mbmi).bsize);
    let mask_stride = i32::from(block_size_wide[bsize as usize]);
    let mask = av1_get_compound_type_mask(comp_data, sb_type);

    if which == 0 || which == 1 {
        c_assert!(
            i32::from(*(&raw const (*mbmi).ref_frame[1])) > INTRA_FRAME,
            c"has_second_ref(xd->mi[0])",
            c"upstream/aom/av1/encoder/motion_search_facade.c",
            936,
            c"compound_single_motion_search_interinter"
        );
        let mut second_pred_alloc_16 =
            MaybeUninit::<crate::platform::Aligned16<[u16; 16384]>>::uninit();
        let second_pred = if is_cur_buf_hbd(xd) != 0 {
            ((second_pred_alloc_16.as_mut_ptr() as usize) >> 1) as *mut u8
        } else {
            second_pred_alloc_16.as_mut_ptr().cast::<u8>()
        };
        let cm = &raw const (*cpi).common;
        let pw = i32::from(block_size_wide[bsize as usize]);
        let ph = i32::from(block_size_high[bsize as usize]);
        let pd = &raw const (*xd).plane[0];
        let ss_x = *(&raw const (*pd).subsampling_x);
        let ss_y = *(&raw const (*pd).subsampling_y);
        let p_col = (*(&raw const (*xd).mi_col) * MI_SIZE) >> ss_x;
        let p_row = (*(&raw const (*xd).mi_row) * MI_SIZE) >> ss_y;
        let other_idx = usize::from(which == 0);
        let ref_yv12 = *(&raw const (*xd).plane[0].pre[other_idx]);
        let mut sf = scale_factors {
            x_scale_fp: 0,
            y_scale_fp: 0,
            x_step_q4: 0,
            y_step_q4: 0,
        };
        av1_setup_scale_factors_for_frame(
            &raw mut sf,
            ref_yv12.width,
            ref_yv12.height,
            *(&raw const (*cm).width),
            *(&raw const (*cm).height),
        );
        let bd = *(&raw const (*xd).bd);
        let mut inter_pred_params = core::default_inter_pred_params();
        av1_init_inter_params(
            &raw mut inter_pred_params,
            pw,
            ph,
            p_row,
            p_col,
            ss_x,
            ss_y,
            bd,
            is_cur_buf_hbd(xd),
            0,
            &raw const sf,
            &raw const ref_yv12,
            *(&raw const (*mbmi).interp_filters),
        );
        inter_pred_params.conv_params = get_conv_params(0, 0, bd);
        av1_enc_build_one_inter_predictor(
            second_pred,
            pw,
            &raw const tmp_mv[other_idx].as_mv,
            &raw mut inter_pred_params,
        );
        av1_compound_single_motion_search(
            cpi,
            x,
            bsize,
            &raw mut tmp_mv[which as usize].as_mv,
            second_pred,
            mask,
            mask_stride,
            &raw mut tmp_rate_mv,
            which,
        );
        *(&raw mut (*mbmi).mv[which as usize]) = tmp_mv[which as usize];
    } else {
        let joint_iter = if *(&raw const (*cpi).sf.inter_sf.enable_fast_compound_mode_search) == 2 {
            REDUCED_JOINT_ME_REFINE_ITER
        } else {
            NUM_JOINT_ME_REFINE_ITER
        };
        av1_joint_motion_search(
            cpi,
            x,
            bsize,
            tmp_mv.as_mut_ptr(),
            mask,
            mask_stride,
            &raw mut tmp_rate_mv,
            i32::from(*(&raw const (*cpi).sf.mv_sf.disable_second_mv) == 0),
            joint_iter,
            false,
        );
        *(&raw mut (*mbmi).mv[0]) = tmp_mv[0];
        *(&raw mut (*mbmi).mv[1]) = tmp_mv[1];
    }
    tmp_rate_mv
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
    c_assert!(
        num_planes == 1,
        c"num_planes == 1 && \"Currently simple_motion_search only supports luma plane\"",
        c"upstream/aom/av1/encoder/motion_search_facade.c",
        1022,
        c"av1_simple_motion_search_sse_var"
    );
    let cm = &raw mut (*cpi).common;
    c_assert!(
        frame_is_intra_only(cm) == 0,
        c"!frame_is_intra_only(&cpi->common) && \"Simple motion search only enabled for non-key frames\"",
        c"upstream/aom/av1/encoder/motion_search_facade.c",
        1024,
        c"av1_simple_motion_search_sse_var"
    );
    let xd = &raw mut (*x).e_mbd;
    set_offsets_for_motion_search(cpi, x, mi_row, mi_col, bsize);
    let mbmi = *(*(&raw const (*xd).mi));
    *(&raw mut (*mbmi).bsize) = bsize;
    *(&raw mut (*mbmi).ref_frame[0]) = ref_0 as MV_REFERENCE_FRAME;
    *(&raw mut (*mbmi).ref_frame[1]) = NONE_FRAME as MV_REFERENCE_FRAME;
    *(&raw mut (*mbmi).motion_mode) = SIMPLE_TRANSLATION as MOTION_MODE;
    *(&raw mut (*mbmi).interp_filters) = av1_broadcast_interp_filter(EIGHTTAP_REGULAR);

    let yv12 = get_ref_frame_yv12_buf(cm, ref_0 as MV_REFERENCE_FRAME);
    let scaled_ref_frame = av1_get_scaled_ref_frame(cpi, ref_0);
    let mut backup_yv12 = core::default_buf_2d();
    let ref_mv = kZeroMv;
    let step_param = core::simple_motion_step_param(
        *(&raw const (*cpi).mv_search_params.mv_step_param),
        *(&raw const (*cpi).sf.part_sf.simple_motion_search_reduce_search_steps),
    );
    let mut cost_list = [0_i32; 5];
    let mut best_mv = int_mv { as_int: 0 };
    let mut best_mv_stats = FULLPEL_MV_STATS {
        err_cost: 0,
        distortion: 0,
        sse: 0,
    };

    av1_setup_pre_planes(
        xd,
        0,
        yv12,
        mi_row,
        mi_col,
        get_ref_scale_factors(cm, ref_0 as MV_REFERENCE_FRAME),
        num_planes,
    );
    set_ref_ptrs(
        cm,
        xd,
        ref_0 as MV_REFERENCE_FRAME,
        NONE_FRAME as MV_REFERENCE_FRAME,
    );
    if !scaled_ref_frame.is_null() {
        backup_yv12 = *(&raw const (*xd).plane[AOM_PLANE_Y as usize].pre[0]);
        av1_setup_pre_planes(
            xd,
            0,
            scaled_ref_frame,
            mi_row,
            mi_col,
            ::core::ptr::null(),
            num_planes,
        );
    }

    let fine_search_interval = use_fine_search_interval(cpi);
    let mut full_ms_params = core::default_fullpel_ms_params();
    let mv_sf = &raw const (*cpi).sf.mv_sf;
    let search_method = av1_get_default_mv_search_method(x, mv_sf, bsize);
    let src_search_sites = av1_get_search_site_config(cpi, x, search_method);
    av1_make_default_fullpel_ms_params(
        &raw mut full_ms_params,
        cpi,
        x,
        bsize,
        &raw const ref_mv,
        start_mv,
        src_search_sites,
        search_method,
        fine_search_interval,
    );
    let bestsme = av1_full_pixel_search(
        start_mv,
        &raw mut full_ms_params,
        step_param,
        cond_cost_list(cpi, cost_list.as_mut_ptr()),
        &raw mut best_mv.as_fullmv,
        &raw mut best_mv_stats,
        ::core::ptr::null_mut(),
    );
    let use_subpel_search = bestsme < i32::MAX
        && !*(&raw const (*cpi).common.features.cur_frame_force_integer_mv)
        && use_subpixel != 0
        && i32::from(*(&raw const (*mv_sf).simple_motion_subpel_force_stop)) != FULL_PEL as i32;
    if !scaled_ref_frame.is_null() {
        *(&raw mut (*xd).plane[AOM_PLANE_Y as usize].pre[0]) = backup_yv12;
    }

    if use_subpel_search {
        let mut not_used = 0;
        let mut ms_params = core::default_subpel_ms_params();
        av1_make_default_subpel_ms_params(
            &raw mut ms_params,
            cpi,
            x,
            bsize,
            &raw const ref_mv,
            cost_list.as_ptr(),
        );
        ms_params.forced_stop = *(&raw const (*mv_sf).simple_motion_subpel_force_stop);
        let subpel_start_mv = get_mv_from_fullmv(&raw const best_mv.as_fullmv);
        c_assert!(
            av1_is_subpelmv_in_range(&raw const ms_params.mv_limits, subpel_start_mv) != 0,
            c"av1_is_subpelmv_in_range(&ms_params.mv_limits, subpel_start_mv)",
            c"upstream/aom/av1/encoder/motion_search_facade.c",
            1095,
            c"av1_simple_motion_search_sse_var"
        );
        (*(&raw const (*cpi).mv_search_params.find_fractional_mv_step))
            .expect("non-null function pointer")(
            xd,
            cm,
            &raw const ms_params,
            subpel_start_mv,
            &raw const best_mv_stats,
            &raw mut best_mv.as_mv,
            &raw mut not_used,
            &raw mut (*x).pred_sse[ref_0 as usize],
            ::core::ptr::null_mut(),
        );
        *(&raw mut (*mbmi).mv[0]) = best_mv;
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
        let ppi = *(&raw const (*cpi).ppi);
        let vf =
            (*(&raw const (*ppi).fn_ptr[bsize as usize].vf)).expect("non-null function pointer");
        *var = vf(
            *(&raw const (*x).plane[0].src.buf),
            *(&raw const (*x).plane[0].src.stride),
            *(&raw const (*xd).plane[0].dst.buf),
            *(&raw const (*xd).plane[0].dst.stride),
            sse,
        );
    } else {
        convert_fullmv_to_mv(&raw mut best_mv);
        *var = best_mv_stats.distortion;
        *sse = best_mv_stats.sse;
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
}
