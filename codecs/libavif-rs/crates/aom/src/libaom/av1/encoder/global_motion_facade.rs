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

// Ported from upstream/aom/av1/encoder/global_motion_facade.c.

use ::core::ffi::c_void;
use ::core::ptr;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::flow_estimation::flow_estimation::aom_compute_global_motion;
use crate::aom_mem::aom_mem::{aom_free, aom_malloc};
use crate::av1::common::av1_common_int::get_ref_frame_buf;
use crate::av1::common::blockd::is_cur_buf_hbd;
use crate::av1::common::mv::default_warp_params;
use crate::av1::common::warped_motion::av1_get_shear_params;
use crate::av1::encoder::encoder::{av1_ref_frame_flag_list, is_frame_eligible_for_ref_pruning};
use crate::av1::encoder::ethread::av1_global_motion_estimation_mt;
use crate::av1::encoder::global_motion::{
    av1_compute_feature_segmentation_map, av1_convert_model_to_params,
    av1_is_enough_erroradvantage, av1_refine_integerized_param, av1_segmented_frame_error,
};
use crate::av1::encoder::rdopt::{av1_encoder_get_relative_dist, prune_ref_by_selective_ref_frame};
use crate::av1::encoder::types::*;
use crate::types::*;

const DEFAULT_GLOBAL_MOTION_METHOD: GlobalMotionMethod = GLOBAL_MOTION_METHOD_DISFLOW;
const ERRORADV_TR: [f64; 3] = [0.65, 0.3, 0.2];

#[forbid(unsafe_code)]
mod core {
    use crate::aom_dsp::binary_codes_writer::aom_count_signed_primitive_refsubexpfin;
    use crate::av1::encoder::types::*;
    use crate::types::*;

    #[inline]
    pub(super) fn gm_get_params_cost(
        gm: &WarpedMotionParams,
        ref_gm: &WarpedMotionParams,
        allow_hp: i32,
    ) -> i32 {
        let mut params_cost = 0i32;
        match u32::from(gm.wmtype) {
            AFFINE | ROTZOOM => {
                params_cost += aom_count_signed_primitive_refsubexpfin(
                    (GM_ALPHA_MAX + 1) as u16,
                    SUBEXPFIN_K as u16,
                    ((ref_gm.wmmat[2] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS)) as i16,
                    ((gm.wmmat[2] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS)) as i16,
                );
                params_cost += aom_count_signed_primitive_refsubexpfin(
                    (GM_ALPHA_MAX + 1) as u16,
                    SUBEXPFIN_K as u16,
                    (ref_gm.wmmat[3] >> GM_ALPHA_PREC_DIFF) as i16,
                    (gm.wmmat[3] >> GM_ALPHA_PREC_DIFF) as i16,
                );
                if u32::from(gm.wmtype) >= AFFINE {
                    params_cost += aom_count_signed_primitive_refsubexpfin(
                        (GM_ALPHA_MAX + 1) as u16,
                        SUBEXPFIN_K as u16,
                        (ref_gm.wmmat[4] >> GM_ALPHA_PREC_DIFF) as i16,
                        (gm.wmmat[4] >> GM_ALPHA_PREC_DIFF) as i16,
                    );
                    params_cost += aom_count_signed_primitive_refsubexpfin(
                        (GM_ALPHA_MAX + 1) as u16,
                        SUBEXPFIN_K as u16,
                        ((ref_gm.wmmat[5] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS))
                            as i16,
                        ((gm.wmmat[5] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS)) as i16,
                    );
                }
            }
            TRANSLATION => {}
            IDENTITY => return 0,
            _ => unreachable!("invalid TransformationType in gm_get_params_cost"),
        }

        let no_hp = i32::from(allow_hp == 0);
        let trans_bits = if u32::from(gm.wmtype) == TRANSLATION {
            GM_ABS_TRANS_ONLY_BITS - no_hp
        } else {
            GM_ABS_TRANS_BITS
        };
        let trans_prec_diff = if u32::from(gm.wmtype) == TRANSLATION {
            GM_TRANS_ONLY_PREC_DIFF + no_hp
        } else {
            GM_TRANS_PREC_DIFF
        };
        params_cost += aom_count_signed_primitive_refsubexpfin(
            ((1 << trans_bits) + 1) as u16,
            SUBEXPFIN_K as u16,
            (ref_gm.wmmat[0] >> trans_prec_diff) as i16,
            (gm.wmmat[0] >> trans_prec_diff) as i16,
        );
        params_cost += aom_count_signed_primitive_refsubexpfin(
            ((1 << trans_bits) + 1) as u16,
            SUBEXPFIN_K as u16,
            (ref_gm.wmmat[1] >> trans_prec_diff) as i16,
            (gm.wmmat[1] >> trans_prec_diff) as i16,
        );
        params_cost << AV1_PROB_COST_SHIFT
    }

    #[inline]
    pub(super) fn disable_gm_search_based_on_stats(
        arf_index: i32,
        valid_gm_model_found: &[i32; 7],
    ) -> bool {
        let mut is_gm_present = true;
        if arf_index > -1 {
            is_gm_present = valid_gm_model_found[ARF_UPDATE as usize] != 0
                || valid_gm_model_found[INTNL_ARF_UPDATE as usize] != 0
                || valid_gm_model_found[LF_UPDATE as usize] != 0;
        }
        !is_gm_present
    }

    #[inline]
    pub(super) fn do_gm_search_logic(gm_search_type: GM_SEARCH_TYPE, frame: i32) -> bool {
        match u32::from(gm_search_type) {
            GM_FULL_SEARCH | GM_SEARCH_CLOSEST_REFS_ONLY => true,
            GM_REDUCED_REF_SEARCH_SKIP_L2_L3 => frame != LAST2_FRAME && frame != LAST3_FRAME,
            GM_REDUCED_REF_SEARCH_SKIP_L2_L3_ARF2 => {
                frame != LAST2_FRAME && frame != LAST3_FRAME && frame != ALTREF2_FRAME
            }
            GM_DISABLE_SEARCH => false,
            _ => unreachable!("invalid GM_SEARCH_TYPE in do_gm_search_logic"),
        }
    }

    #[inline]
    pub(super) fn compute_segment_map_dims(width: i32, height: i32) -> (i32, i32) {
        (
            (width + WARP_ERROR_BLOCK - 1) >> WARP_ERROR_BLOCK_LOG,
            (height + WARP_ERROR_BLOCK - 1) >> WARP_ERROR_BLOCK_LOG,
        )
    }

    #[inline]
    pub(super) fn reset_reference_frames(
        reference_frames: &mut [[FrameDistPair; 7]; 2],
        num_ref_frames: &mut [i32; 2],
    ) {
        let invalid = FrameDistPair {
            distance: -1,
            frame: -1,
        };
        *reference_frames = [[invalid; 7]; 2];
        *num_ref_frames = [0; 2];
    }

    #[inline]
    pub(super) fn record_reference_frame(
        relative_frame_dist: i32,
        frame: MV_REFERENCE_FRAME,
        reference_frames: &mut [[FrameDistPair; 7]; 2],
        num_ref_frames: &mut [i32; 2],
    ) {
        if relative_frame_dist == 0 {
            return;
        }
        let dir = usize::from(relative_frame_dist > 0);
        let idx = num_ref_frames[dir] as usize;
        reference_frames[dir][idx] = FrameDistPair {
            distance: relative_frame_dist.abs(),
            frame,
        };
        num_ref_frames[dir] += 1;
    }

    #[inline]
    pub(super) fn finalize_reference_frames(
        gm_search_type: GM_SEARCH_TYPE,
        reference_frames: &mut [[FrameDistPair; 7]; 2],
        num_ref_frames: &mut [i32; 2],
    ) {
        for dir in 0..MAX_DIRECTIONS as usize {
            let count = num_ref_frames[dir] as usize;
            reference_frames[dir][..count].sort_by_key(|pair| pair.distance);
        }
        if u32::from(gm_search_type) == GM_SEARCH_CLOSEST_REFS_ONLY {
            if num_ref_frames[1] > 0 {
                num_ref_frames[0] = num_ref_frames[0].min(1);
                num_ref_frames[1] = num_ref_frames[1].min(1);
            } else {
                num_ref_frames[0] = num_ref_frames[0].min(2);
            }
        }
    }

    pub(super) const GM_ALLOC_FILE: &[u8] = b"upstream/aom/av1/encoder/global_motion_facade.h\0";
    const SEG_DBG: &[u8] = b"Failed to allocate gm_data->segment_map at %s:%d\0";
    const SEG_REL: &[u8] = b"Failed to allocate gm_data->segment_map\0";
    const INL_DBG: &[u8] = b"Failed to allocate gm_data->motion_models[m].inliers at %s:%d\0";
    const INL_REL: &[u8] = b"Failed to allocate gm_data->motion_models[m].inliers\0";

    pub(super) enum GmAllocOp {
        Clear,
        AllocSeg(usize),
        AllocInliers(usize, usize),
        Fail(&'static [u8], &'static [u8], i32),
    }

    pub(super) fn alloc_gm_data_safe(
        seg_w: i32,
        seg_h: i32,
        setjmp: bool,
        mut run: impl FnMut(GmAllocOp) -> bool,
    ) {
        crate::platform::c_assert!(
            setjmp,
            c"((cm)->error)->setjmp",
            c"upstream/aom/av1/encoder/global_motion_facade.h",
            28,
            c"gm_alloc_data"
        );
        run(GmAllocOp::Clear);
        let seg_bytes = (seg_w as usize).wrapping_mul(seg_h as usize);
        if !run(GmAllocOp::AllocSeg(seg_bytes)) {
            run(GmAllocOp::Fail(SEG_DBG, SEG_REL, 28));
        }
        let inlier_bytes = core::mem::size_of::<i32>()
            .wrapping_mul(2)
            .wrapping_mul(4096);
        for m in 0..RANSAC_NUM_MOTIONS as usize {
            crate::platform::c_assert!(
                setjmp,
                c"((cm)->error)->setjmp",
                c"upstream/aom/av1/encoder/global_motion_facade.h",
                34,
                c"gm_alloc_data"
            );
            if !run(GmAllocOp::AllocInliers(m, inlier_bytes)) {
                run(GmAllocOp::Fail(INL_DBG, INL_REL, 34));
            }
        }
    }

    pub(super) enum GmRefOp<'a> {
        Compute(TransformationType, &'a mut bool),
        MemErr,
        EvalModel(usize, &'a mut WarpedMotionParams, f64),
        WriteBest(WarpedMotionParams),
    }

    pub(super) enum GmRefOut {
        None,
        Bool(bool),
        Eval(Option<(i64, i64)>),
    }

    pub(super) fn compute_gm_for_ref_frame_safe(
        ref_buf_non_null: bool,
        tr_level: i32,
        allow_hp: i32,
        ref_params: &WarpedMotionParams,
        mut run: impl FnMut(GmRefOp<'_>) -> GmRefOut,
    ) {
        crate::platform::c_assert!(
            ref_buf_non_null,
            c"ref_buf[frame] != NULL",
            c"upstream/aom/av1/encoder/global_motion_facade.c",
            89,
            c"compute_global_motion_for_ref_frame"
        );
        crate::platform::c_assert!(
            tr_level < 3,
            c"gm_erroradv_tr_level < 3",
            c"upstream/aom/av1/encoder/global_motion_facade.c",
            97,
            c"compute_global_motion_for_ref_frame"
        );
        let tr = super::ERRORADV_TR[tr_level as usize];
        let mut best_erroradv = tr;
        let mut mem_alloc_failed = false;
        let mut model = ROTZOOM as TransformationType;
        while u32::from(model) <= ROTZOOM {
            let ok = matches!(
                run(GmRefOp::Compute(model, &mut mem_alloc_failed)),
                GmRefOut::Bool(true)
            );
            if !ok {
                if mem_alloc_failed {
                    run(GmRefOp::MemErr);
                }
            } else {
                for i in 0..RANSAC_NUM_MOTIONS as usize {
                    let mut wm = WarpedMotionParams {
                        wmmat: [0; 6],
                        alpha: 0,
                        beta: 0,
                        gamma: 0,
                        delta: 0,
                        wmtype: 0,
                        invalid: 0,
                    };
                    let GmRefOut::Eval(Some((ref_err, warp_err))) =
                        run(GmRefOp::EvalModel(i, &mut wm, tr))
                    else {
                        continue;
                    };
                    if u32::from(wm.wmtype) <= TRANSLATION {
                        continue;
                    }
                    let erroradvantage = (warp_err as f64) / (ref_err as f64);
                    let params_cost = gm_get_params_cost(&wm, ref_params, allow_hp);
                    if super::av1_is_enough_erroradvantage(erroradvantage, params_cost, tr) == 0 {
                        continue;
                    }
                    if erroradvantage < best_erroradv {
                        best_erroradv = erroradvantage;
                        run(GmRefOp::WriteBest(wm));
                    }
                }
            }
            model = model.wrapping_add(1);
        }
    }

    pub(super) struct GmFacadeSnap {
        pub(super) enable_gm: bool,
        pub(super) gf_frame_index: i32,
        pub(super) frame_type: FRAME_TYPE,
        pub(super) has_source: bool,
        pub(super) search_done: bool,
        pub(super) gm_search_type: GM_SEARCH_TYPE,
        pub(super) src_w: i32,
        pub(super) src_h: i32,
        pub(super) ref_pruning_enabled: bool,
        pub(super) disable_gm_on_stats: bool,
        pub(super) arf_index: i32,
        pub(super) valid_gm_model_found: [i32; 7],
        pub(super) pyr_lvl: u32,
        pub(super) ref_frame_flags: i32,
        pub(super) recode_loop: RECODE_LOOP_TYPE,
        pub(super) cur_doh: u32,
        pub(super) num_workers: i32,
        pub(super) prune_ref: bool,
    }

    pub(super) enum GmFacadeOp<'a> {
        ResetValidModels,
        SetSegDims(i32, i32),
        InspectRef(i32, bool),
        AllocData(&'a [[FrameDistPair; 7]; 2], &'a [i32; 2]),
        RunMt,
        RunStRef(i32, i32, i32),
        DeallocAndMarkDone,
        CopyToCurFrame(&'a [[FrameDistPair; 7]; 2], &'a [i32; 2]),
    }

    pub(super) enum GmFacadeOut {
        None,
        RefInfo(Option<(i32, i32, u32, u32, bool)>),
        WmType(TransformationType),
    }

    pub(super) fn build_gm_facade_snap(
        ox: &AV1EncoderConfig,
        sf: &SPEED_FEATURES,
        gf: &GF_GROUP,
        vgm: &[i32; 7],
        cf: &CurrentFrame,
        vals: (i32, bool, bool, i32, i32, bool, u32, i32, u32, i32),
    ) -> GmFacadeSnap {
        let (gf_idx, has_src, done, sw, sh, rp_en, pyr, flags, doh, nw) = vals;
        GmFacadeSnap {
            enable_gm: ox.tool_cfg.enable_global_motion,
            gf_frame_index: gf_idx,
            frame_type: cf.frame_type,
            has_source: has_src,
            search_done: done,
            gm_search_type: sf.gm_sf.gm_search_type,
            src_w: sw,
            src_h: sh,
            ref_pruning_enabled: rp_en,
            disable_gm_on_stats: sf.gm_sf.disable_gm_search_based_on_stats != 0,
            arf_index: gf.arf_index,
            valid_gm_model_found: *vgm,
            pyr_lvl: pyr,
            ref_frame_flags: flags,
            recode_loop: sf.hl_sf.recode_loop,
            cur_doh: doh,
            num_workers: nw,
            prune_ref: sf.gm_sf.prune_ref_frame_for_gm_search != 0,
        }
    }

    pub(super) fn compute_global_motion_facade_safe(
        s: &GmFacadeSnap,
        reference_frames: &mut [[FrameDistPair; 7]; 2],
        num_ref_frames: &mut [i32; 2],
        mut run: impl FnMut(GmFacadeOp<'_>) -> GmFacadeOut,
    ) {
        if s.enable_gm && s.gf_frame_index == 0 {
            run(GmFacadeOp::ResetValidModels);
        }
        if u32::from(s.frame_type) == INTER_FRAME
            && s.has_source
            && s.enable_gm
            && !s.search_done
            && u32::from(s.gm_search_type) != GM_DISABLE_SEARCH
        {
            let (seg_w, seg_h) = compute_segment_map_dims(s.src_w, s.src_h);
            run(GmFacadeOp::SetSegDims(seg_w, seg_h));
            reset_reference_frames(reference_frames, num_ref_frames);
            let cur_frame_gm_disabled = s.disable_gm_on_stats
                && disable_gm_search_based_on_stats(s.arf_index, &s.valid_gm_model_found);
            for frame in (LAST_FRAME..=ALTREF_FRAME).rev() {
                let ref_disabled = (s.ref_frame_flags
                    & (super::av1_ref_frame_flag_list[frame as usize] as i32))
                    == 0;
                let skip_disabled = ref_disabled && u32::from(s.recode_loop) != DISALLOW_RECODE;
                let GmFacadeOut::RefInfo(Some((bw, bh, ref_pyr_lvl, ref_doh, pruned))) =
                    run(GmFacadeOp::InspectRef(frame, skip_disabled))
                else {
                    continue;
                };
                if bw == s.src_w
                    && bh == s.src_h
                    && do_gm_search_logic(s.gm_search_type, frame)
                    && !pruned
                    && ref_pyr_lvl <= s.pyr_lvl
                    && !cur_frame_gm_disabled
                {
                    let rel_dist =
                        super::av1_encoder_get_relative_dist(ref_doh as i32, s.cur_doh as i32);
                    record_reference_frame(
                        rel_dist,
                        frame as MV_REFERENCE_FRAME,
                        reference_frames,
                        num_ref_frames,
                    );
                }
            }
            finalize_reference_frames(s.gm_search_type, reference_frames, num_ref_frames);
            if num_ref_frames[0] != 0 || num_ref_frames[1] != 0 {
                run(GmFacadeOp::AllocData(reference_frames, num_ref_frames));
                if s.num_workers > 1 {
                    run(GmFacadeOp::RunMt);
                } else {
                    for dir in 0..MAX_DIRECTIONS as usize {
                        let count = num_ref_frames[dir] as usize;
                        for idx in 0..count {
                            let ref_frame = reference_frames[dir][idx].frame as i32;
                            let GmFacadeOut::WmType(wmtype) =
                                run(GmFacadeOp::RunStRef(ref_frame, seg_w, seg_h))
                            else {
                                unreachable!()
                            };
                            if s.prune_ref && u32::from(wmtype) <= TRANSLATION {
                                break;
                            }
                        }
                    }
                }
                run(GmFacadeOp::DeallocAndMarkDone);
            }
        }
        run(GmFacadeOp::CopyToCurFrame(reference_frames, num_ref_frames));
    }
}

// SAFETY: caller guarantees `cpi` and `gm_data` are valid and `(*cm).error` has
// an active `setjmp` handler for allocation failures.
#[inline]
pub(crate) unsafe extern "C-unwind" fn gm_alloc_data(c: *mut AV1_COMP, gd: *mut GlobalMotionData) {
    use aom_internal_error as ie;
    use core::GmAllocOp as O;
    let (e, g) = ((*c).common.error, &raw const (*c).gm_info);
    let f = |op| match op {
        O::Clear => {
            (*gd).segment_map = ptr::null_mut();
            (&raw mut (*gd).motion_models)
                .cast::<MotionModel>()
                .write_bytes(0, 1);
            true
        }
        O::AllocSeg(b) => {
            (*gd).segment_map = aom_malloc(b).cast();
            !(*gd).segment_map.is_null()
        }
        O::AllocInliers(m, b) => {
            (*gd).motion_models[m].inliers = aom_malloc(b).cast();
            !(*gd).motion_models[m].inliers.is_null()
        }
        O::Fail(d, r, l) => {
            if cfg!(debug_assertions) {
                ie(
                    e,
                    AOM_CODEC_MEM_ERROR,
                    d.as_ptr().cast(),
                    core::GM_ALLOC_FILE.as_ptr().cast::<::core::ffi::c_char>(),
                    l,
                );
            } else {
                ie(e, AOM_CODEC_MEM_ERROR, r.as_ptr().cast());
            }
            false
        }
    };
    core::alloc_gm_data_safe((*g).segment_map_w, (*g).segment_map_h, (*e).setjmp != 0, f);
}

// SAFETY: caller guarantees `gm_data` points to an initialized `GlobalMotionData`
// whose buffers were allocated by `gm_alloc_data` or zeroed/already freed.
#[inline]
pub(crate) unsafe extern "C-unwind" fn gm_dealloc_data(gd: *mut GlobalMotionData) {
    aom_free((*gd).segment_map.cast());
    (*gd).segment_map = ptr::null_mut();
    for m in &mut (*gd).motion_models {
        aom_free(m.inliers.cast());
        m.inliers = ptr::null_mut();
    }
}

// SAFETY: may be invoked concurrently by multiple GM worker threads for
// disjoint `frame` indices (`0..REF_FRAMES`). Uses raw field projections on
// `(*cm).global_motion` and `(*prev_frame).global_motion` so workers never
// form overlapping `&mut` references to shared arrays. `motion_models`,
// `segment_map`, and `error_info` belong exclusively to the calling worker.
pub unsafe extern "C-unwind" fn av1_compute_gm_for_valid_ref_frames(
    c: *mut AV1_COMP,
    err: *mut aom_internal_error_info,
    rb: *mut *mut YV12_BUFFER_CONFIG,
    fr: i32,
    mms: *mut MotionModel,
    sm: *mut u8,
    smw: i32,
    smh: i32,
) {
    use aom_compute_global_motion as cgm;
    use av1_compute_feature_segmentation_map as fsm;
    use av1_convert_model_to_params as cmp;
    use av1_get_shear_params as gsp;
    use av1_refine_integerized_param as rip;
    use av1_segmented_frame_error as sfe;
    use core::{GmRefOp as O, GmRefOut as R};
    let (m, xd, s, rf) = (
        &raw mut (*c).common,
        &raw const (*c).td.mb.e_mbd,
        (*c).source,
        *rb.offset(fr as isize),
    );
    let pv = (*m).prev_frame;
    let rp = if !pv.is_null() {
        (&raw const (*pv).global_motion)
            .cast::<WarpedMotionParams>()
            .offset(fr as isize)
            .read()
    } else {
        default_warp_params
    };
    let (sw, sh, ss, sy) = (
        (*s).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        (*s).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
        (*s).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*s).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
    );
    let (b_d, ds, nr, hb, bd) = (
        (*(*m).seq_params).bit_depth as i32,
        (*c).sf.gm_sf.downsample_level,
        (*c).sf.gm_sf.num_refinement_steps,
        is_cur_buf_hbd(xd),
        (*xd).bd,
    );
    let gm_fn = |op| match op {
        O::Compute(md, fl) => R::Bool(cgm(
            md,
            s,
            rf,
            b_d,
            DEFAULT_GLOBAL_MOTION_METHOD,
            ds,
            mms,
            1,
            fl,
        )),
        O::MemErr => {
            aom_internal_error(
                err,
                AOM_CODEC_MEM_ERROR,
                c"Failed to allocate global motion buffers".as_ptr(),
            );
            R::None
        }
        O::EvalModel(i, wm, tr) => {
            let mm = mms.add(i);
            if (*mm).num_inliers == 0 {
                return R::Eval(None);
            }
            cmp((&raw const (*mm).params).cast::<f64>(), wm);
            if gsp(wm) == 0 || u32::from(wm.wmtype) <= TRANSLATION {
                return R::Eval(None);
            }
            fsm(sm, smw, smh, (*mm).inliers, (*mm).num_inliers);
            let (ry, rw, rh, rs) = (
                (*rf).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
                (*rf).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                (*rf).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                (*rf).c2rust_unnamed_3.c2rust_unnamed.y_stride,
            );
            let re = sfe(hb, bd, ry, rs, sy, ss, sw, sh, sm, smw);
            if re == 0 {
                return R::Eval(None);
            }
            R::Eval(Some((
                re,
                rip(
                    wm, wm.wmtype, hb, bd, ry, rw, rh, rs, sy, sw, sh, ss, nr, re, sm, smw, tr,
                ),
            )))
        }
        O::WriteBest(wm) => {
            (&raw mut (*m).global_motion)
                .cast::<WarpedMotionParams>()
                .offset(fr as isize)
                .write(wm);
            R::None
        }
    };
    core::compute_gm_for_ref_frame_safe(
        !rf.is_null(),
        (*c).sf.gm_sf.gm_erroradv_tr_level,
        i32::from((*m).features.allow_high_precision_mv),
        &rp,
        gm_fn,
    );
}

// SAFETY: caller guarantees `cpi` is an initialized encoder context on the main
// thread with valid `common`, `ppi`, `source`, `gm_info`, and `td`.
pub unsafe extern "C-unwind" fn av1_compute_global_motion_facade(c: *mut AV1_COMP) {
    use core::{GmFacadeOp as O, GmFacadeOut as R};
    let (m, g, p, s) = (
        &raw mut (*c).common,
        &raw mut (*c).gm_info,
        (*c).ppi,
        (*c).source,
    );
    let (sw, sh) = if !s.is_null() {
        (
            (*s).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
            (*s).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
        )
    } else {
        (0, 0)
    };
    let rp = is_frame_eligible_for_ref_pruning(
        &raw const (*p).gf_group,
        (*c).sf.inter_sf.selective_ref_frame,
        1,
        i32::from((*c).gf_frame_index),
    ) != 0;
    let cf = (*m).cur_frame;
    let snap = core::build_gm_facade_snap(
        &(*c).oxcf,
        &(*c).sf,
        &(*p).gf_group,
        &(*p).valid_gm_model_found,
        &(*m).current_frame,
        (
            i32::from((*c).gf_frame_index),
            !s.is_null(),
            (*g).search_done,
            sw,
            sh,
            rp,
            (*cf).pyramid_level,
            (*c).ref_frame_flags,
            (*cf).display_order_hint,
            (*c).mt_info.num_workers,
        ),
    );
    let (mut refs, mut cnts) = ((*g).reference_frames, (*g).num_ref_frames);
    let run = |op| match op {
        O::ResetValidModels => {
            (*p).valid_gm_model_found = [i32::MAX; 7];
            R::None
        }
        O::SetSegDims(w, h) => {
            ((*g).segment_map_w, (*g).segment_map_h) = (w, h);
            R::None
        }
        O::InspectRef(fr, sk) => {
            let b = get_ref_frame_buf(m, fr as MV_REFERENCE_FRAME);
            ((*g).ref_buf[fr as usize], (*m).global_motion[fr as usize]) =
                (ptr::null_mut(), default_warp_params);
            if b.is_null() || sk {
                return R::RefInfo(None);
            }
            let by = &raw mut (*b).buf;
            (*g).ref_buf[fr as usize] = by;
            let rf = [fr as MV_REFERENCE_FRAME, NONE_FRAME as MV_REFERENCE_FRAME];
            let pr = rp
                && prune_ref_by_selective_ref_frame(
                    c,
                    ptr::null(),
                    rf.as_ptr(),
                    (&raw mut (*cf).ref_display_order_hint).cast(),
                ) != 0;
            R::RefInfo(Some((
                (*by).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                (*by).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                (*b).pyramid_level,
                (*b).display_order_hint,
                pr,
            )))
        }
        O::AllocData(r, n) => {
            ((*g).reference_frames, (*g).num_ref_frames) = (*r, *n);
            gm_alloc_data(c, &raw mut (*c).td.gm_data);
            R::None
        }
        O::RunMt => {
            av1_global_motion_estimation_mt(c);
            R::None
        }
        O::RunStRef(rf, w, h) => {
            let d = &raw mut (*c).td.gm_data;
            av1_compute_gm_for_valid_ref_frames(
                c,
                (*c).td.mb.e_mbd.error_info,
                (&raw mut (*g).ref_buf).cast(),
                rf,
                (&raw mut (*d).motion_models).cast(),
                (*d).segment_map,
                w,
                h,
            );
            R::WmType((*m).global_motion[rf as usize].wmtype)
        }
        O::DeallocAndMarkDone => {
            gm_dealloc_data(&raw mut (*c).td.gm_data);
            (*g).search_done = true;
            R::None
        }
        O::CopyToCurFrame(r, n) => {
            (
                (*g).reference_frames,
                (*g).num_ref_frames,
                (*cf).global_motion,
            ) = (*r, *n, (*m).global_motion);
            R::None
        }
    };
    core::compute_global_motion_facade_safe(&snap, &mut refs, &mut cnts, run);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_frame_sorting_and_closest_clamp() {
        let mut refs = [[FrameDistPair {
            distance: 0,
            frame: 0,
        }; 7]; 2];
        let mut counts = [0i32; 2];
        core::reset_reference_frames(&mut refs, &mut counts);
        core::record_reference_frame(-4, GOLDEN_FRAME as i8, &mut refs, &mut counts);
        core::record_reference_frame(-1, LAST_FRAME as i8, &mut refs, &mut counts);
        core::record_reference_frame(3, ALTREF_FRAME as i8, &mut refs, &mut counts);
        core::record_reference_frame(1, BWDREF_FRAME as i8, &mut refs, &mut counts);
        core::finalize_reference_frames(
            GM_SEARCH_CLOSEST_REFS_ONLY as GM_SEARCH_TYPE,
            &mut refs,
            &mut counts,
        );
        assert_eq!(counts, [1, 1]);
        assert_eq!(refs[0][0].frame, LAST_FRAME as i8);
        assert_eq!(refs[1][0].frame, BWDREF_FRAME as i8);
    }

    #[test]
    fn gm_params_cost_identity_is_zero_and_rotzoom_is_positive() {
        let mut wm = default_warp_params;
        assert_eq!(core::gm_get_params_cost(&wm, &default_warp_params, 1), 0);
        wm.wmtype = ROTZOOM as TransformationType;
        wm.wmmat[0] = 4 << GM_TRANS_PREC_DIFF;
        wm.wmmat[3] = 2 << GM_ALPHA_PREC_DIFF;
        wm.wmmat[4] = -wm.wmmat[3];
        assert!(core::gm_get_params_cost(&wm, &default_warp_params, 1) > 0);
    }

    #[test]
    fn concurrent_gm_workers_disjoint_frame_slots_do_not_race() {
        // Exercises the exact concurrent read (`prev_frame->global_motion[frame]`)
        // and write (`cm->global_motion[frame]`) raw-projection path across two
        // threads under Miri Stacked Borrows, Tree Borrows, and Recursive Validation.
        struct SyncPtr<T>(*mut T);
        unsafe impl<T> Send for SyncPtr<T> {}
        unsafe impl<T> Sync for SyncPtr<T> {}

        let mut prev_buf: Box<RefCntBuffer> =
            unsafe { Box::from_raw(Box::into_raw(Box::new(::core::mem::zeroed()))) };
        let mut cm: Box<AV1_COMMON> =
            unsafe { Box::from_raw(Box::into_raw(Box::new(::core::mem::zeroed()))) };
        prev_buf.global_motion[LAST_FRAME as usize] = default_warp_params;
        prev_buf.global_motion[ALTREF_FRAME as usize] = default_warp_params;
        prev_buf.global_motion[LAST_FRAME as usize].wmmat[0] = 1 << GM_TRANS_PREC_DIFF;
        prev_buf.global_motion[ALTREF_FRAME as usize].wmmat[0] = -1 << GM_TRANS_PREC_DIFF;
        cm.prev_frame = &raw mut *prev_buf;

        let cm_ptr = SyncPtr(&raw mut *cm);
        let run_slot = |cm_raw: *mut AV1_COMMON, frame: i32, delta: i32| {
            let prev = unsafe { (*cm_raw).prev_frame };
            let ref_params = unsafe {
                (&raw const (*prev).global_motion)
                    .cast::<WarpedMotionParams>()
                    .offset(frame as isize)
                    .read()
            };
            let mut cand = ref_params;
            cand.wmtype = ROTZOOM as TransformationType;
            cand.wmmat[0] += delta;
            let cost = core::gm_get_params_cost(&cand, &ref_params, 1);
            assert!(cost > 0);
            unsafe {
                (&raw mut (*cm_raw).global_motion)
                    .cast::<WarpedMotionParams>()
                    .offset(frame as isize)
                    .write(cand);
            }
        };

        std::thread::scope(|s| {
            let p1 = &cm_ptr;
            let p2 = &cm_ptr;
            s.spawn(move || run_slot(p1.0, LAST_FRAME, 1 << GM_TRANS_PREC_DIFF));
            s.spawn(move || run_slot(p2.0, ALTREF_FRAME, 2 << GM_TRANS_PREC_DIFF));
        });

        assert_eq!(
            u32::from(cm.global_motion[LAST_FRAME as usize].wmtype),
            ROTZOOM
        );
        assert_eq!(
            cm.global_motion[LAST_FRAME as usize].wmmat[0],
            2 << GM_TRANS_PREC_DIFF
        );
        assert_eq!(
            u32::from(cm.global_motion[ALTREF_FRAME as usize].wmtype),
            ROTZOOM
        );
        assert_eq!(
            cm.global_motion[ALTREF_FRAME as usize].wmmat[0],
            1 << GM_TRANS_PREC_DIFF
        );
    }
}
