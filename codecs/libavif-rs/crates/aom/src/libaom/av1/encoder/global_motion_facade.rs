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
use crate::platform::c_assert;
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
}

// SAFETY: caller guarantees `cpi` and `gm_data` are valid and `(*cm).error` has
// an active `setjmp` handler for allocation failures.
#[inline]
pub(crate) unsafe extern "C-unwind" fn gm_alloc_data(
    cpi: *mut AV1_COMP,
    gm_data: *mut GlobalMotionData,
) {
    let cm = &raw mut (*cpi).common;
    let gm_info = &raw const (*cpi).gm_info;
    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/global_motion_facade.h",
        28,
        c"gm_alloc_data"
    );
    // Clear pointers first so OOM unwind teardown cannot double-free stale handles.
    (*gm_data).segment_map = ptr::null_mut();
    (&raw mut (*gm_data).motion_models)
        .cast::<MotionModel>()
        .write_bytes(0, RANSAC_NUM_MOTIONS as usize);

    (*gm_data).segment_map = aom_malloc(
        ::core::mem::size_of::<u8>()
            .wrapping_mul((*gm_info).segment_map_w as usize)
            .wrapping_mul((*gm_info).segment_map_h as usize),
    ) as *mut u8;
    if (*gm_data).segment_map.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate gm_data->segment_map at %s:%d\0"
                    .as_ptr()
                    .cast::<::core::ffi::c_char>(),
                b"upstream/aom/av1/encoder/global_motion_facade.h\0"
                    .as_ptr()
                    .cast::<::core::ffi::c_char>(),
                28,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate gm_data->segment_map\0".as_ptr().cast(),
            );
        }
    }

    for m in 0..RANSAC_NUM_MOTIONS as usize {
        c_assert!(
            (*(*cm).error).setjmp != 0,
            c"((cm)->error)->setjmp",
            c"upstream/aom/av1/encoder/global_motion_facade.h",
            34,
            c"gm_alloc_data"
        );
        let inliers = aom_malloc(
            ::core::mem::size_of::<i32>()
                .wrapping_mul(2)
                .wrapping_mul(4096),
        ) as *mut i32;
        (*gm_data).motion_models[m].inliers = inliers;
        if inliers.is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate gm_data->motion_models[m].inliers at %s:%d\0"
                        .as_ptr()
                        .cast::<::core::ffi::c_char>(),
                    b"upstream/aom/av1/encoder/global_motion_facade.h\0"
                        .as_ptr()
                        .cast::<::core::ffi::c_char>(),
                    34,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate gm_data->motion_models[m].inliers\0"
                        .as_ptr()
                        .cast(),
                );
            }
        }
    }
}

// SAFETY: caller guarantees `gm_data` points to an initialized `GlobalMotionData`
// whose buffers were allocated by `gm_alloc_data` or zeroed/already freed.
#[inline]
pub(crate) unsafe extern "C-unwind" fn gm_dealloc_data(gm_data: *mut GlobalMotionData) {
    aom_free((*gm_data).segment_map as *mut c_void);
    (*gm_data).segment_map = ptr::null_mut();
    for m in 0..RANSAC_NUM_MOTIONS as usize {
        aom_free((*gm_data).motion_models[m].inliers as *mut c_void);
        (*gm_data).motion_models[m].inliers = ptr::null_mut();
    }
}

// SAFETY: may be invoked concurrently by multiple GM worker threads for
// disjoint `frame` indices (`0..REF_FRAMES`). Uses raw field projections on
// `(*cm).global_motion` and `(*prev_frame).global_motion` so workers never
// form overlapping `&mut` references to shared arrays. `motion_models`,
// `segment_map`, and `error_info` belong exclusively to the calling worker.
pub unsafe extern "C-unwind" fn av1_compute_gm_for_valid_ref_frames(
    cpi: *mut AV1_COMP,
    error_info: *mut aom_internal_error_info,
    ref_buf: *mut *mut YV12_BUFFER_CONFIG,
    frame: i32,
    motion_models: *mut MotionModel,
    segment_map: *mut u8,
    segment_map_w: i32,
    segment_map_h: i32,
) {
    let cm = &raw mut (*cpi).common;
    let prev_frame = (*cm).prev_frame;
    let ref_params_val = if !prev_frame.is_null() {
        (&raw const (*prev_frame).global_motion)
            .cast::<WarpedMotionParams>()
            .offset(frame as isize)
            .read()
    } else {
        default_warp_params
    };

    let xd = &raw const (*cpi).td.mb.e_mbd;
    let source = (*cpi).source;
    let src_width = (*source).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let src_height = (*source).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    let src_stride = (*source).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let src_y = (*source).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let ref_frame_buf = *ref_buf.offset(frame as isize);
    c_assert!(
        !ref_frame_buf.is_null(),
        c"ref_buf[frame] != NULL",
        c"upstream/aom/av1/encoder/global_motion_facade.c",
        89,
        c"compute_global_motion_for_ref_frame"
    );

    let bit_depth = (*(*cm).seq_params).bit_depth as i32;
    let downsample_level = (*cpi).sf.gm_sf.downsample_level;
    let num_refinements = (*cpi).sf.gm_sf.num_refinement_steps;
    let gm_erroradv_tr_level = (*cpi).sf.gm_sf.gm_erroradv_tr_level;
    let mut mem_alloc_failed = false;
    c_assert!(
        gm_erroradv_tr_level < 3,
        c"gm_erroradv_tr_level < 3",
        c"upstream/aom/av1/encoder/global_motion_facade.c",
        97,
        c"compute_global_motion_for_ref_frame"
    );
    let tr = ERRORADV_TR[gm_erroradv_tr_level as usize];
    let mut best_erroradv = tr;
    let use_hbd = is_cur_buf_hbd(xd);
    let bd = (*xd).bd;
    let allow_hp = i32::from((*cm).features.allow_high_precision_mv);
    let ref_y = (*ref_frame_buf).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let ref_w = (*ref_frame_buf)
        .c2rust_unnamed_1
        .c2rust_unnamed
        .y_crop_width;
    let ref_h = (*ref_frame_buf)
        .c2rust_unnamed_2
        .c2rust_unnamed
        .y_crop_height;
    let ref_stride = (*ref_frame_buf).c2rust_unnamed_3.c2rust_unnamed.y_stride;

    let mut model = ROTZOOM as TransformationType;
    while u32::from(model) <= ROTZOOM {
        if !aom_compute_global_motion(
            model,
            source,
            ref_frame_buf,
            bit_depth,
            DEFAULT_GLOBAL_MOTION_METHOD,
            downsample_level,
            motion_models,
            RANSAC_NUM_MOTIONS,
            &raw mut mem_alloc_failed,
        ) {
            if mem_alloc_failed {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate global motion buffers\0"
                        .as_ptr()
                        .cast(),
                );
            }
        } else {
            for i in 0..RANSAC_NUM_MOTIONS as isize {
                let mm = motion_models.offset(i);
                if (*mm).num_inliers == 0 {
                    continue;
                }
                let mut tmp_wm_params = WarpedMotionParams {
                    wmmat: [0; 6],
                    alpha: 0,
                    beta: 0,
                    gamma: 0,
                    delta: 0,
                    wmtype: 0,
                    invalid: 0,
                };
                av1_convert_model_to_params(
                    (&raw const (*mm).params).cast::<f64>(),
                    &raw mut tmp_wm_params,
                );
                if av1_get_shear_params(&raw mut tmp_wm_params) == 0 {
                    continue;
                }
                if u32::from(tmp_wm_params.wmtype) <= TRANSLATION {
                    continue;
                }
                av1_compute_feature_segmentation_map(
                    segment_map,
                    segment_map_w,
                    segment_map_h,
                    (*mm).inliers,
                    (*mm).num_inliers,
                );
                let ref_frame_error = av1_segmented_frame_error(
                    use_hbd,
                    bd,
                    ref_y,
                    ref_stride,
                    src_y,
                    src_stride,
                    src_width,
                    src_height,
                    segment_map,
                    segment_map_w,
                );
                if ref_frame_error == 0 {
                    continue;
                }
                let warp_error = av1_refine_integerized_param(
                    &raw mut tmp_wm_params,
                    tmp_wm_params.wmtype,
                    use_hbd,
                    bd,
                    ref_y,
                    ref_w,
                    ref_h,
                    ref_stride,
                    src_y,
                    src_width,
                    src_height,
                    src_stride,
                    num_refinements,
                    ref_frame_error,
                    segment_map,
                    segment_map_w,
                    tr,
                );
                if u32::from(tmp_wm_params.wmtype) <= TRANSLATION {
                    continue;
                }
                let erroradvantage = (warp_error as f64) / (ref_frame_error as f64);
                let params_cost =
                    core::gm_get_params_cost(&tmp_wm_params, &ref_params_val, allow_hp);
                if av1_is_enough_erroradvantage(erroradvantage, params_cost, tr) == 0 {
                    continue;
                }
                if erroradvantage < best_erroradv {
                    best_erroradv = erroradvantage;
                    (&raw mut (*cm).global_motion)
                        .cast::<WarpedMotionParams>()
                        .offset(frame as isize)
                        .write(tmp_wm_params);
                }
            }
        }
        model = model.wrapping_add(1);
    }
}

// SAFETY: caller guarantees `cpi` is an initialized encoder context on the main
// thread with valid `common`, `ppi`, `source`, `gm_info`, and `td`.
pub unsafe extern "C-unwind" fn av1_compute_global_motion_facade(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let gm_info = &raw mut (*cpi).gm_info;

    if (*cpi).oxcf.tool_cfg.enable_global_motion && (*cpi).gf_frame_index == 0 {
        (*(*cpi).ppi).valid_gm_model_found = [i32::MAX; FRAME_UPDATE_TYPES as usize];
    }

    if u32::from((*cm).current_frame.frame_type) == INTER_FRAME
        && !(*cpi).source.is_null()
        && (*cpi).oxcf.tool_cfg.enable_global_motion
        && !(*gm_info).search_done
        && u32::from((*cpi).sf.gm_sf.gm_search_type) != GM_DISABLE_SEARCH
    {
        let source = (*cpi).source;
        let src_w = (*source).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
        let src_h = (*source).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
        let (seg_w, seg_h) = core::compute_segment_map_dims(src_w, src_h);
        (*gm_info).segment_map_w = seg_w;
        (*gm_info).segment_map_h = seg_h;

        core::reset_reference_frames(
            &mut (*gm_info).reference_frames,
            &mut (*gm_info).num_ref_frames,
        );

        let gf_group = &raw const (*(*cpi).ppi).gf_group;
        let ref_pruning_enabled = is_frame_eligible_for_ref_pruning(
            gf_group,
            (*cpi).sf.inter_sf.selective_ref_frame,
            1,
            i32::from((*cpi).gf_frame_index),
        ) != 0;
        let cur_frame_gm_disabled = if (*cpi).sf.gm_sf.disable_gm_search_based_on_stats != 0 {
            core::disable_gm_search_based_on_stats(
                (*gf_group).arf_index,
                &(*(*cpi).ppi).valid_gm_model_found,
            )
        } else {
            false
        };
        let pyr_lvl = (*(*cm).cur_frame).pyramid_level;
        let gm_search_type = (*cpi).sf.gm_sf.gm_search_type;

        for frame in (LAST_FRAME..=ALTREF_FRAME).rev() {
            let ref_frame = [
                frame as MV_REFERENCE_FRAME,
                NONE_FRAME as MV_REFERENCE_FRAME,
            ];
            let buf = get_ref_frame_buf(cm, frame as MV_REFERENCE_FRAME);
            let ref_disabled =
                ((*cpi).ref_frame_flags & (av1_ref_frame_flag_list[frame as usize] as i32)) == 0;
            (*gm_info).ref_buf[frame as usize] = ptr::null_mut();
            (*cm).global_motion[frame as usize] = default_warp_params;

            if buf.is_null()
                || (ref_disabled && u32::from((*cpi).sf.hl_sf.recode_loop) != DISALLOW_RECODE)
            {
                continue;
            }
            let buf_yuv = &raw mut (*buf).buf;
            (*gm_info).ref_buf[frame as usize] = buf_yuv;
            let prune_ref_frames = ref_pruning_enabled
                && prune_ref_by_selective_ref_frame(
                    cpi,
                    ptr::null(),
                    ref_frame.as_ptr(),
                    (&raw mut (*(*cm).cur_frame).ref_display_order_hint).cast(),
                ) != 0;
            let ref_pyr_lvl = (*buf).pyramid_level;

            if (*buf_yuv).c2rust_unnamed_1.c2rust_unnamed.y_crop_width == src_w
                && (*buf_yuv).c2rust_unnamed_2.c2rust_unnamed.y_crop_height == src_h
                && core::do_gm_search_logic(gm_search_type, frame)
                && !prune_ref_frames
                && ref_pyr_lvl <= pyr_lvl
                && !cur_frame_gm_disabled
            {
                let relative_frame_dist = av1_encoder_get_relative_dist(
                    (*buf).display_order_hint as i32,
                    (*(*cm).cur_frame).display_order_hint as i32,
                );
                core::record_reference_frame(
                    relative_frame_dist,
                    frame as MV_REFERENCE_FRAME,
                    &mut (*gm_info).reference_frames,
                    &mut (*gm_info).num_ref_frames,
                );
            }
        }

        core::finalize_reference_frames(
            gm_search_type,
            &mut (*gm_info).reference_frames,
            &mut (*gm_info).num_ref_frames,
        );

        if (*gm_info).num_ref_frames[0] != 0 || (*gm_info).num_ref_frames[1] != 0 {
            gm_alloc_data(cpi, &raw mut (*cpi).td.gm_data);
            if (*cpi).mt_info.num_workers > 1 {
                av1_global_motion_estimation_mt(cpi);
            } else {
                let error_info = (*cpi).td.mb.e_mbd.error_info;
                let gm_data = &raw mut (*cpi).td.gm_data;
                let ref_buf_ptr = (&raw mut (*gm_info).ref_buf).cast::<*mut YV12_BUFFER_CONFIG>();
                let mm_ptr = (&raw mut (*gm_data).motion_models).cast::<MotionModel>();
                let seg_map = (*gm_data).segment_map;
                let prune = (*cpi).sf.gm_sf.prune_ref_frame_for_gm_search != 0;

                for dir in 0..MAX_DIRECTIONS as usize {
                    let count = (*gm_info).num_ref_frames[dir] as usize;
                    for idx in 0..count {
                        let ref_frame = (*gm_info).reference_frames[dir][idx].frame as i32;
                        av1_compute_gm_for_valid_ref_frames(
                            cpi,
                            error_info,
                            ref_buf_ptr,
                            ref_frame,
                            mm_ptr,
                            seg_map,
                            seg_w,
                            seg_h,
                        );
                        if prune
                            && u32::from((*cm).global_motion[ref_frame as usize].wmtype)
                                <= TRANSLATION
                        {
                            break;
                        }
                    }
                }
            }
            gm_dealloc_data(&raw mut (*cpi).td.gm_data);
            (*gm_info).search_done = true;
        }
    }

    (*(*cm).cur_frame).global_motion = (*cm).global_motion;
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
