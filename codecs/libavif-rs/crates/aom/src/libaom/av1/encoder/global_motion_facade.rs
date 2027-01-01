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

use ::core::ptr;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::flow_estimation::flow_estimation::aom_compute_global_motion;
use crate::aom_mem::aom_mem::{aom_free, aom_malloc};
use crate::av1::common::av1_common_int::get_ref_frame_buf;
use crate::av1::common::blockd::is_cur_buf_hbd;
use crate::av1::common::mv::default_warp_params;
use crate::av1::common::warped_motion::av1_get_shear_params;
use crate::av1::encoder::encoder::is_frame_eligible_for_ref_pruning;
use crate::av1::encoder::ethread::av1_global_motion_estimation_mt;
use crate::av1::encoder::global_motion::{
    av1_compute_feature_segmentation_map, av1_convert_model_to_params,
    av1_refine_integerized_param, av1_segmented_frame_error,
};
use crate::av1::encoder::rdopt::{av1_encoder_get_relative_dist, prune_ref_by_selective_ref_frame};
use crate::av1::encoder::types::*;
use crate::types::*;

const DEFAULT_GLOBAL_MOTION_METHOD: GlobalMotionMethod = GLOBAL_MOTION_METHOD_DISFLOW;
const ERRORADV_TR: [f64; 3] = [0.65, 0.3, 0.2];

#[forbid(unsafe_code)]
mod core {
    use ::core::ffi::{c_void, CStr};
    use ::core::ptr;

    use super::ERRORADV_TR;
    use crate::aom_dsp::binary_codes_writer::aom_count_signed_primitive_refsubexpfin;
    use crate::av1::common::mv::default_warp_params;
    use crate::av1::encoder::encoder::av1_ref_frame_flag_list;
    use crate::av1::encoder::global_motion::av1_is_enough_erroradvantage;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    pub(super) const HEADER_FILE: &CStr = c"upstream/aom/av1/encoder/global_motion_facade.h";
    pub(super) const SOURCE_FILE: &CStr = c"upstream/aom/av1/encoder/global_motion_facade.c";

    #[inline]
    pub(super) fn clear_gm_data(gm_data: &mut GlobalMotionData) {
        gm_data.segment_map = ptr::null_mut();
        for model in &mut gm_data.motion_models {
            model.params = [0.0; 6];
            model.inliers = ptr::null_mut();
            model.num_inliers = 0;
        }
    }

    #[inline]
    pub(super) fn take_gm_data_ptrs(
        gm_data: &mut GlobalMotionData,
    ) -> [*mut c_void; 1 + RANSAC_NUM_MOTIONS as usize] {
        let mut ptrs = [ptr::null_mut(); 1 + RANSAC_NUM_MOTIONS as usize];
        ptrs[0] = ::core::mem::replace(&mut gm_data.segment_map, ptr::null_mut()).cast::<c_void>();
        for m in 0..RANSAC_NUM_MOTIONS as usize {
            ptrs[1 + m] =
                ::core::mem::replace(&mut gm_data.motion_models[m].inliers, ptr::null_mut())
                    .cast::<c_void>();
        }
        ptrs
    }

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

    pub(super) enum GmCandidateOp<'a> {
        Estimate(TransformationType, &'a mut [MotionModel], &'a mut bool),
        ReportMemErr,
        ConvertAndShear(&'a [f64; 6], &'a mut WarpedMotionParams),
        SegmentAndError(*mut i32, i32),
        Refine(&'a mut WarpedMotionParams, i64, f64),
    }

    pub(super) enum GmCandidateRes {
        Unit,
        Bool(bool),
        I32(i32),
        I64(i64),
    }

    #[inline]
    pub(super) fn compute_gm_for_ref_frame(
        has_ref_buf: bool,
        gm_erroradv_tr_level: i32,
        ref_params_val: WarpedMotionParams,
        allow_hp: i32,
        models: &mut [MotionModel],
        mut op: impl FnMut(GmCandidateOp<'_>) -> GmCandidateRes,
    ) -> Option<WarpedMotionParams> {
        c_assert!(
            has_ref_buf,
            c"ref_buf[frame] != NULL",
            SOURCE_FILE,
            89,
            c"compute_global_motion_for_ref_frame"
        );
        c_assert!(
            gm_erroradv_tr_level < 3,
            c"gm_erroradv_tr_level < 3",
            SOURCE_FILE,
            97,
            c"compute_global_motion_for_ref_frame"
        );
        let tr = ERRORADV_TR[gm_erroradv_tr_level as usize];
        let mut best_erroradv = tr;
        let mut best_params = None;
        let mut mem_alloc_failed = false;

        let mut model = ROTZOOM as TransformationType;
        while u32::from(model) <= ROTZOOM {
            let ok = match op(GmCandidateOp::Estimate(
                model,
                models,
                &mut mem_alloc_failed,
            )) {
                GmCandidateRes::Bool(b) => b,
                _ => false,
            };
            if !ok {
                if mem_alloc_failed {
                    let _ = op(GmCandidateOp::ReportMemErr);
                }
            } else {
                for mm in models.iter().take(RANSAC_NUM_MOTIONS as usize) {
                    if mm.num_inliers == 0 {
                        continue;
                    }
                    let mut tmp = default_warp_params;
                    let shear_ok = match op(GmCandidateOp::ConvertAndShear(&mm.params, &mut tmp)) {
                        GmCandidateRes::I32(v) => v,
                        _ => 0,
                    };
                    if shear_ok == 0 || u32::from(tmp.wmtype) <= TRANSLATION {
                        continue;
                    }
                    let ref_err =
                        match op(GmCandidateOp::SegmentAndError(mm.inliers, mm.num_inliers)) {
                            GmCandidateRes::I64(v) => v,
                            _ => 0,
                        };
                    if ref_err == 0 {
                        continue;
                    }
                    let warp_err = match op(GmCandidateOp::Refine(&mut tmp, ref_err, tr)) {
                        GmCandidateRes::I64(v) => v,
                        _ => continue,
                    };
                    if u32::from(tmp.wmtype) <= TRANSLATION {
                        continue;
                    }
                    let erroradvantage = (warp_err as f64) / (ref_err as f64);
                    let params_cost = gm_get_params_cost(&tmp, &ref_params_val, allow_hp);
                    if av1_is_enough_erroradvantage(erroradvantage, params_cost, tr) == 0 {
                        continue;
                    }
                    if erroradvantage < best_erroradv {
                        best_erroradv = erroradvantage;
                        best_params = Some(tmp);
                    }
                }
            }
            model = model.wrapping_add(1);
        }
        best_params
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

    #[cfg(test)]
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

    pub(super) struct RefCandidateInfo {
        pub(super) y_crop_width: i32,
        pub(super) y_crop_height: i32,
        pub(super) pyramid_level: u32,
        pub(super) display_order_hint: i32,
        pub(super) pruned: bool,
    }

    pub(super) struct FacadePlan {
        pub(super) seg_w: i32,
        pub(super) seg_h: i32,
        pub(super) run_mt: bool,
        pub(super) prune_ref_frame: bool,
        pub(super) has_refs: bool,
        pub(super) ref_buf: [*mut YV12_BUFFER_CONFIG; 8],
        pub(super) reference_frames: [[FrameDistPair; 7]; 2],
        pub(super) num_ref_frames: [i32; 2],
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn plan_facade_from_state(
        oxcf: &AV1EncoderConfig,
        sf: &SPEED_FEATURES,
        mt_info: &MultiThreadInfo,
        gm_info: &GlobalMotionInfo,
        cur_frame: &CurrentFrame,
        cur_buf: &RefCntBuffer,
        gf_frame_index: u8,
        ref_frame_flags: i32,
        src_dims: Option<(i32, i32)>,
        ref_pruning_enabled: bool,
        arf_index: i32,
        mut reset_valid: impl FnMut(),
        read_valid: impl FnOnce() -> [i32; 7],
        mut prepare_ref: impl FnMut(
            i32,
            bool,
            bool,
        ) -> Option<(*mut YV12_BUFFER_CONFIG, RefCandidateInfo)>,
        mut rel_dist: impl FnMut(i32, i32) -> i32,
    ) -> Option<FacadePlan> {
        let (search_done, frame_type, pyr_lvl, cur_doh) = (
            gm_info.search_done,
            cur_frame.frame_type,
            cur_buf.pyramid_level,
            cur_buf.display_order_hint as i32,
        );
        let enable_gm = oxcf.tool_cfg.enable_global_motion;
        if enable_gm && gf_frame_index == 0 {
            reset_valid();
        }
        let gm_search_type = sf.gm_sf.gm_search_type;
        let Some((src_w, src_h)) = src_dims else {
            return None;
        };
        if u32::from(frame_type) != INTER_FRAME
            || !enable_gm
            || search_done
            || u32::from(gm_search_type) == GM_DISABLE_SEARCH
        {
            return None;
        }
        let cur_gm_disabled = if sf.gm_sf.disable_gm_search_based_on_stats != 0 {
            let valid_gm_found = read_valid();
            disable_gm_search_based_on_stats(arf_index, &valid_gm_found)
        } else {
            false
        };
        let (seg_w, seg_h) = compute_segment_map_dims(src_w, src_h);
        let mut ref_buf = [core::ptr::null_mut(); 8];
        let mut reference_frames = [[FrameDistPair {
            distance: -1,
            frame: -1,
        }; 7]; 2];
        let mut num_ref_frames = [0i32; 2];

        for frame in (LAST_FRAME..=ALTREF_FRAME).rev() {
            let ref_disabled =
                (ref_frame_flags & (av1_ref_frame_flag_list[frame as usize] as i32)) == 0;
            let skip_disabled = ref_disabled && u32::from(sf.hl_sf.recode_loop) != DISALLOW_RECODE;
            let Some((buf_yuv, cand)) = prepare_ref(frame, skip_disabled, ref_pruning_enabled)
            else {
                continue;
            };
            ref_buf[frame as usize] = buf_yuv;
            if cand.y_crop_width == src_w
                && cand.y_crop_height == src_h
                && do_gm_search_logic(gm_search_type, frame)
                && !cand.pruned
                && cand.pyramid_level <= pyr_lvl
                && !cur_gm_disabled
            {
                let dist = rel_dist(cand.display_order_hint, cur_doh);
                record_reference_frame(
                    dist,
                    frame as MV_REFERENCE_FRAME,
                    &mut reference_frames,
                    &mut num_ref_frames,
                );
            }
        }

        finalize_reference_frames(gm_search_type, &mut reference_frames, &mut num_ref_frames);
        Some(FacadePlan {
            seg_w,
            seg_h,
            run_mt: mt_info.num_workers > 1,
            prune_ref_frame: sf.gm_sf.prune_ref_frame_for_gm_search != 0,
            has_refs: num_ref_frames[0] != 0 || num_ref_frames[1] != 0,
            ref_buf,
            reference_frames,
            num_ref_frames,
        })
    }

    pub(super) fn apply_facade_plan(
        plan: &FacadePlan,
        gm_info: &mut GlobalMotionInfo,
        global_motion: &mut [WarpedMotionParams; 8],
    ) {
        gm_info.segment_map_w = plan.seg_w;
        gm_info.segment_map_h = plan.seg_h;
        gm_info.reference_frames = plan.reference_frames;
        gm_info.num_ref_frames = plan.num_ref_frames;
        for frame in LAST_FRAME..=ALTREF_FRAME {
            gm_info.ref_buf[frame as usize] = plan.ref_buf[frame as usize];
            global_motion[frame as usize] = default_warp_params;
        }
    }

    pub(super) fn gm_alloc_begin(
        gm_data: &mut GlobalMotionData,
        gm_info: &GlobalMotionInfo,
        setjmp: i32,
    ) -> (usize, usize) {
        clear_gm_data(gm_data);
        c_assert!(
            setjmp != 0,
            c"((cm)->error)->setjmp",
            HEADER_FILE,
            28,
            c"gm_alloc_data"
        );
        (
            (gm_info.segment_map_w * gm_info.segment_map_h) as usize,
            2 * 4096 * core::mem::size_of::<i32>(),
        )
    }

    pub(super) fn gm_alloc_fail_msg(
        seg_failed: bool,
        inlier_failed: bool,
    ) -> Option<(&'static CStr, Option<i32>)> {
        if seg_failed {
            Some(if cfg!(debug_assertions) {
                (
                    c"Failed to allocate gm_data->segment_map at %s:%d",
                    Some(28),
                )
            } else {
                (c"Failed to allocate gm_data->segment_map", None)
            })
        } else if inlier_failed {
            Some(if cfg!(debug_assertions) {
                (
                    c"Failed to allocate gm_data->motion_models[m].inliers at %s:%d",
                    Some(34),
                )
            } else {
                (
                    c"Failed to allocate gm_data->motion_models[m].inliers",
                    None,
                )
            })
        } else {
            None
        }
    }
}

// SAFETY: caller guarantees `cpi` and `gm_data` are valid and `(*cm).error` has
// an active `setjmp` handler for allocation failures.
#[inline]
pub(crate) unsafe extern "C-unwind" fn gm_alloc_data(
    cpi: *mut AV1_COMP,
    gd: *mut GlobalMotionData,
) {
    let err = (*cpi).common.error;
    let (sb, ib) = core::gm_alloc_begin(&mut *gd, &(*cpi).gm_info, (*err).setjmp);
    let seg = aom_malloc(sb) as *mut u8;
    (*gd).segment_map = seg;
    let mut inf = false;
    if !seg.is_null() {
        for m in 0..RANSAC_NUM_MOTIONS as usize {
            let p = aom_malloc(ib) as *mut i32;
            (*gd).motion_models[m].inliers = p;
            if p.is_null() {
                inf = true;
                break;
            }
        }
    }
    if let Some((m, l)) = core::gm_alloc_fail_msg(seg.is_null(), inf) {
        match l {
            Some(l) => aom_internal_error(
                err,
                AOM_CODEC_MEM_ERROR,
                m.as_ptr(),
                core::HEADER_FILE.as_ptr(),
                l,
            ),
            None => aom_internal_error(err, AOM_CODEC_MEM_ERROR, m.as_ptr()),
        }
    }
}

// SAFETY: caller guarantees `gm_data` points to an initialized `GlobalMotionData`
// whose buffers were allocated by `gm_alloc_data` or zeroed/already freed.
#[inline]
pub(crate) unsafe extern "C-unwind" fn gm_dealloc_data(gm_data: *mut GlobalMotionData) {
    for p in core::take_gm_data_ptrs(&mut *gm_data) {
        aom_free(p);
    }
}

// SAFETY: may be invoked concurrently by multiple GM worker threads for
// disjoint `frame` indices (`0..REF_FRAMES`). Uses raw field projections on
// `(*cm).global_motion` and `(*prev_frame).global_motion` so workers never
// form overlapping `&mut` references to shared arrays. `motion_models`,
// `segment_map`, and `error_info` belong exclusively to the calling worker.
pub unsafe extern "C-unwind" fn av1_compute_gm_for_valid_ref_frames(
    cpi: *mut AV1_COMP,
    err: *mut aom_internal_error_info,
    rbuf: *mut *mut YV12_BUFFER_CONFIG,
    fr: i32,
    mms: *mut MotionModel,
    smap: *mut u8,
    sw: i32,
    sh: i32,
) {
    use core::{GmCandidateOp as O, GmCandidateRes as R};
    let (cm, xd, src) = (
        &raw mut (*cpi).common,
        &raw const (*cpi).td.mb.e_mbd,
        (&raw const (*cpi).source).read(),
    );
    let prev = (&raw const (*cm).prev_frame).read();
    let rp = if prev.is_null() {
        default_warp_params
    } else {
        (&raw const (*prev).global_motion)
            .cast::<WarpedMotionParams>()
            .offset(fr as isize)
            .read()
    };
    let (srcw, srch) = (
        (*src).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        (*src).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
    );
    let (srcs, sy) = (
        (*src).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*src).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
    );
    let rfb = *rbuf.offset(fr as isize);
    let (ry, rw, rh, rs) = if rfb.is_null() {
        (ptr::null_mut(), 0, 0, 0)
    } else {
        (
            (*rfb).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
            (*rfb).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
            (*rfb).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
            (*rfb).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        )
    };
    let (bds, gs) = (
        (*(&raw const (*cm).seq_params).read()).bit_depth as i32,
        &(*cpi).sf.gm_sf,
    );
    let (hbd, bd, hp) = (
        is_cur_buf_hbd(xd),
        (*xd).bd,
        i32::from((&raw const (*cm).features.allow_high_precision_mv).read()),
    );
    let ms = ::core::slice::from_raw_parts_mut(mms, RANSAC_NUM_MOTIONS as usize);
    let best =
        core::compute_gm_for_ref_frame(!rfb.is_null(), gs.gm_erroradv_tr_level, rp, hp, ms, |op| {
            match op {
                O::Estimate(m, ms, f) => R::Bool(aom_compute_global_motion(
                    m,
                    src,
                    rfb,
                    bds,
                    DEFAULT_GLOBAL_MOTION_METHOD,
                    gs.downsample_level,
                    ms.as_mut_ptr(),
                    RANSAC_NUM_MOTIONS,
                    f,
                )),
                O::ReportMemErr => {
                    aom_internal_error(
                        err,
                        AOM_CODEC_MEM_ERROR,
                        c"Failed to allocate global motion buffers".as_ptr(),
                    );
                    R::Unit
                }
                O::ConvertAndShear(p, t) => {
                    av1_convert_model_to_params(p.as_ptr(), t);
                    R::I32(av1_get_shear_params(t))
                }
                O::SegmentAndError(i, n) => {
                    av1_compute_feature_segmentation_map(smap, sw, sh, i, n);
                    R::I64(av1_segmented_frame_error(
                        hbd, bd, ry, rs, sy, srcs, srcw, srch, smap, sw,
                    ))
                }
                O::Refine(t, re, tr) => R::I64(av1_refine_integerized_param(
                    t,
                    t.wmtype,
                    hbd,
                    bd,
                    ry,
                    rw,
                    rh,
                    rs,
                    sy,
                    srcw,
                    srch,
                    srcs,
                    gs.num_refinement_steps,
                    re,
                    smap,
                    sw,
                    tr,
                )),
            }
        });
    if let Some(wm) = best {
        (&raw mut (*cm).global_motion)
            .cast::<WarpedMotionParams>()
            .offset(fr as isize)
            .write(wm);
    }
}

// SAFETY: caller guarantees `cpi` is an initialized encoder context on the main
// thread with valid `common`, `ppi`, `source`, `gm_info`, and `td`.
pub unsafe extern "C-unwind" fn av1_compute_global_motion_facade(cpi: *mut AV1_COMP) {
    let (cm, src, ppi) = (&raw mut (*cpi).common, (*cpi).source, (*cpi).ppi);
    let (cur, gfg, gfi) = (
        (*cm).cur_frame,
        &raw const (*ppi).gf_group,
        (*cpi).gf_frame_index,
    );
    let sdims = (!src.is_null()).then(|| {
        (
            (*src).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
            (*src).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
        )
    });
    let rpr = is_frame_eligible_for_ref_pruning(
        gfg,
        (*cpi).sf.inter_sf.selective_ref_frame,
        1,
        i32::from(gfi),
    ) != 0;
    let arf = (&raw const (*gfg).arf_index).read();
    let prep = |f: i32, skip: bool, chk: bool| {
        let b = get_ref_frame_buf(cm, f as MV_REFERENCE_FRAME);
        if b.is_null() || skip {
            return None;
        }
        let (yuv, rf) = (
            &raw mut (*b).buf,
            [f as MV_REFERENCE_FRAME, NONE_FRAME as MV_REFERENCE_FRAME],
        );
        let pruned = chk
            && prune_ref_by_selective_ref_frame(
                cpi,
                ptr::null(),
                rf.as_ptr(),
                (&raw mut (*cur).ref_display_order_hint).cast(),
            ) != 0;
        let (w, h) = (
            (*yuv).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
            (*yuv).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
        );
        Some((
            yuv,
            core::RefCandidateInfo {
                y_crop_width: w,
                y_crop_height: h,
                pyramid_level: (*b).pyramid_level,
                display_order_hint: (*b).display_order_hint as i32,
                pruned,
            },
        ))
    };
    let rst = || (&raw mut (*ppi).valid_gm_model_found).write([i32::MAX; 7]);
    let rd_vgm = || (&raw const (*ppi).valid_gm_model_found).read();
    let plan = core::plan_facade_from_state(
        &(*cpi).oxcf,
        &(*cpi).sf,
        &(*cpi).mt_info,
        &(*cpi).gm_info,
        &(*cm).current_frame,
        &*cur,
        gfi,
        (*cpi).ref_frame_flags,
        sdims,
        rpr,
        arf,
        rst,
        rd_vgm,
        prep,
        |a, b| av1_encoder_get_relative_dist(a, b),
    );
    if let Some(p) = plan {
        core::apply_facade_plan(&p, &mut (*cpi).gm_info, &mut (*cm).global_motion);
        if p.has_refs {
            let gd = &raw mut (*cpi).td.gm_data;
            gm_alloc_data(cpi, gd);
            if p.run_mt {
                av1_global_motion_estimation_mt(cpi);
            } else {
                for d in 0..MAX_DIRECTIONS as usize {
                    for i in 0..p.num_ref_frames[d] as usize {
                        let rf = p.reference_frames[d][i].frame as i32;
                        av1_compute_gm_for_valid_ref_frames(
                            cpi,
                            (*cpi).td.mb.e_mbd.error_info,
                            (&raw mut (*cpi).gm_info.ref_buf).cast(),
                            rf,
                            (&raw mut (*gd).motion_models).cast(),
                            (*gd).segment_map,
                            p.seg_w,
                            p.seg_h,
                        );
                        if p.prune_ref_frame
                            && u32::from((*cm).global_motion[rf as usize].wmtype) <= TRANSLATION
                        {
                            break;
                        }
                    }
                }
            }
            gm_dealloc_data(gd);
            (*cpi).gm_info.search_done = true;
        }
    }
    (*cur).global_motion = (*cm).global_motion;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b1_plan_facade_reads_valid_gm_stats_after_gop_reset() {
        // SAFETY: zeroed encoder state structs are valid for unit testing.
        let mut oxcf: AV1EncoderConfig = unsafe { ::core::mem::zeroed() };
        oxcf.tool_cfg.enable_global_motion = true;
        let mut sf: SPEED_FEATURES = unsafe { ::core::mem::zeroed() };
        sf.gm_sf.gm_search_type = GM_FULL_SEARCH as GM_SEARCH_TYPE;
        sf.gm_sf.disable_gm_search_based_on_stats = 1;
        let mt_info: MultiThreadInfo = unsafe { ::core::mem::zeroed() };
        let gm_info: GlobalMotionInfo = unsafe { ::core::mem::zeroed() };
        let mut cur_frame: CurrentFrame = unsafe { ::core::mem::zeroed() };
        cur_frame.frame_type = INTER_FRAME as FRAME_TYPE;
        let mut cur_buf: RefCntBuffer = unsafe { ::core::mem::zeroed() };
        cur_buf.pyramid_level = 2;
        cur_buf.display_order_hint = 10;

        // Simulate prior GOP finishing with all-zero `valid_gm_model_found`,
        // followed by a new GOP (`gf_frame_index == 0`) with `arf_index >= 0`.
        let valid_gm_model_found = ::core::cell::Cell::new([0i32; 7]);
        let plan = core::plan_facade_from_state(
            &oxcf,
            &sf,
            &mt_info,
            &gm_info,
            &cur_frame,
            &cur_buf,
            0,
            !0,
            Some((64, 64)),
            false,
            1,
            || valid_gm_model_found.set([i32::MAX; 7]),
            || valid_gm_model_found.get(),
            |frame, _, _| {
                (frame == LAST_FRAME).then_some((
                    ptr::null_mut(),
                    core::RefCandidateInfo {
                        y_crop_width: 64,
                        y_crop_height: 64,
                        pyramid_level: 1,
                        display_order_hint: 8,
                        pruned: false,
                    },
                ))
            },
            |a, b| a - b,
        )
        .expect("plan should be produced for inter frame with GM enabled");

        assert_eq!(valid_gm_model_found.get(), [i32::MAX; 7]);
        assert!(
            plan.has_refs,
            "new GOP at gf_frame_index==0 must see reset valid_gm_model_found"
        );
        assert_eq!(plan.num_ref_frames[0], 1);
    }

    #[test]
    fn b2_compute_gm_rejects_model_demoted_to_translation_or_identity_after_refine() {
        use self::core::{GmCandidateOp as O, GmCandidateRes as R};
        for demoted in [
            TRANSLATION as TransformationType,
            IDENTITY as TransformationType,
        ] {
            let mut models = [MotionModel {
                params: [0.0; 6],
                inliers: ptr::null_mut(),
                num_inliers: 16,
            }; RANSAC_NUM_MOTIONS as usize];
            let best = core::compute_gm_for_ref_frame(
                true,
                0,
                default_warp_params,
                1,
                &mut models,
                |op| match op {
                    O::Estimate(_, _, _) => R::Bool(true),
                    O::ReportMemErr => R::Unit,
                    O::ConvertAndShear(_, tmp) => {
                        tmp.wmtype = ROTZOOM as TransformationType;
                        R::I32(1)
                    }
                    O::SegmentAndError(_, _) => R::I64(10_000),
                    O::Refine(tmp, _, _) => {
                        tmp.wmtype = demoted;
                        R::I64(1)
                    }
                },
            );
            assert!(
                best.is_none(),
                "refined model demoted to {demoted} must be rejected"
            );
        }
    }

    #[test]
    fn reference_frame_sorting_and_closest_clamp() {
        let mut refs = [[FrameDistPair {
            distance: 0,
            frame: 0,
        }; 7]; 2];
        let mut counts = [0i32; 2];
        core::reset_reference_frames(&mut refs, &mut counts);
        core::record_reference_frame(
            -4,
            GOLDEN_FRAME as MV_REFERENCE_FRAME,
            &mut refs,
            &mut counts,
        );
        core::record_reference_frame(-1, LAST_FRAME as MV_REFERENCE_FRAME, &mut refs, &mut counts);
        core::record_reference_frame(
            3,
            ALTREF_FRAME as MV_REFERENCE_FRAME,
            &mut refs,
            &mut counts,
        );
        core::record_reference_frame(
            1,
            BWDREF_FRAME as MV_REFERENCE_FRAME,
            &mut refs,
            &mut counts,
        );
        core::finalize_reference_frames(
            GM_SEARCH_CLOSEST_REFS_ONLY as GM_SEARCH_TYPE,
            &mut refs,
            &mut counts,
        );
        assert_eq!(counts, [1, 1]);
        assert_eq!(refs[0][0].frame, LAST_FRAME as MV_REFERENCE_FRAME);
        assert_eq!(refs[1][0].frame, BWDREF_FRAME as MV_REFERENCE_FRAME);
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
    fn gm_alloc_and_dealloc_data_miri() {
        // SAFETY: zeroed structs are valid initial states for gm alloc/dealloc.
        let mut err: aom_internal_error_info = unsafe { ::core::mem::zeroed() };
        err.setjmp = 1;
        let mut cpi: Box<AV1_COMP> = Box::new(unsafe { ::core::mem::zeroed() });
        cpi.common.error = &raw mut err;
        cpi.gm_info.segment_map_w = 8;
        cpi.gm_info.segment_map_h = 8;
        let mut gm_data: GlobalMotionData = unsafe { ::core::mem::zeroed() };
        // SAFETY: `cpi` and `gm_data` are live and exclusively owned.
        unsafe {
            gm_alloc_data(&raw mut *cpi, &raw mut gm_data);
            assert!(!gm_data.segment_map.is_null());
            for m in 0..RANSAC_NUM_MOTIONS as usize {
                assert!(!gm_data.motion_models[m].inliers.is_null());
            }
            gm_dealloc_data(&raw mut gm_data);
            assert!(gm_data.segment_map.is_null());
            for m in 0..RANSAC_NUM_MOTIONS as usize {
                assert!(gm_data.motion_models[m].inliers.is_null());
            }
            // Idempotent second dealloc.
            gm_dealloc_data(&raw mut gm_data);
        }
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
