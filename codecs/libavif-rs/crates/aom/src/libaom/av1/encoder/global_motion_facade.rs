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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::binary_codes_writer::aom_count_signed_primitive_refsubexpfin;
use crate::aom_dsp::flow_estimation::flow_estimation::aom_compute_global_motion;
use crate::aom_mem::aom_mem::{aom_free, aom_malloc};
use crate::av1::common::warped_motion::av1_get_shear_params;
use crate::av1::encoder::ethread::av1_global_motion_estimation_mt;
use crate::av1::encoder::global_motion::{
    av1_compute_feature_segmentation_map, av1_convert_model_to_params,
    av1_is_enough_erroradvantage, av1_refine_integerized_param, av1_segmented_frame_error,
};
use crate::av1::encoder::types::*;
use crate::platform::libm::qsort;
use crate::types::*;
use libc::{abs, memcpy, memset};

static default_global_motion_method: GlobalMotionMethod = GLOBAL_MOTION_METHOD_DISFLOW;
static default_warp_params: WarpedMotionParams = {
    let init = WarpedMotionParams {
        wmmat: [
            0,
            0,
            1 << WARPEDMODEL_PREC_BITS,
            0,
            0,
            1 << WARPEDMODEL_PREC_BITS,
        ],
        alpha: 0,
        beta: 0,
        gamma: 0,
        delta: 0,
        wmtype: IDENTITY as i32 as TransformationType,
        invalid: 0,
    };
    init
};
#[inline]
unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        1
    } else {
        0
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_map_idx(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> i32 {
    return if ref_frame as i32 >= LAST_FRAME as i32 && ref_frame as i32 <= EXTREF_FRAME as i32 {
        (*cm).remapped_ref_idx[(ref_frame as i32 - LAST_FRAME as i32) as usize]
    } else {
        INVALID_IDX
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_buf(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *mut RefCntBuffer {
    let map_idx: i32 = get_ref_frame_map_idx(cm, ref_frame) as i32;
    return if map_idx != INVALID_IDX {
        (*cm).ref_frame_map[map_idx as usize]
    } else {
        0 as *mut RefCntBuffer
    };
}
static erroradv_tr: [f64; 3] = [0.65f64, 0.3f64, 0.2f64];
static av1_ref_frame_flag_list: [u8; 8] = [
    0,
    AOM_LAST_FLAG as i32 as u8,
    AOM_LAST2_FLAG as i32 as u8,
    AOM_LAST3_FLAG as i32 as u8,
    AOM_GOLD_FLAG as i32 as u8,
    AOM_BWD_FLAG as i32 as u8,
    AOM_ALT2_FLAG as i32 as u8,
    AOM_ALT_FLAG as i32 as u8,
];
#[inline]
unsafe extern "C-unwind" fn is_frame_tpl_eligible(gf_group: *const GF_GROUP, index: u8) -> i32 {
    let update_type: FRAME_UPDATE_TYPE = (*gf_group).update_type[index as usize];
    return (update_type as i32 == ARF_UPDATE as i32
        || update_type as i32 == GF_UPDATE as i32
        || update_type as i32 == KF_UPDATE as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_frame_eligible_for_ref_pruning(
    gf_group: *const GF_GROUP,
    selective_ref_frame: i32,
    prune_ref_frames: i32,
    gf_index: i32,
) -> i32 {
    return (selective_ref_frame > 0
        && prune_ref_frames > 0
        && is_frame_tpl_eligible(gf_group, gf_index as u8) == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_encoder_get_relative_dist(a: i32, b: i32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(a >= 0 && b >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"a >= 0 && b >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.h\0" as *const u8 as *const core::ffi::c_char,
            174 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"av1_encoder_get_relative_dist\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return a - b;
}
#[inline]
unsafe extern "C-unwind" fn prune_ref(
    ref_frame: *const MV_REFERENCE_FRAME,
    ref_display_order_hint: *const u32,
    frame_display_order_hint: u32,
    ref_frame_list: *const i32,
) -> i32 {
    let mut i: i32 = 0;
    while i < 2 {
        if !(*ref_frame_list.offset(i as isize) == NONE_FRAME as i32) {
            if *ref_frame.offset(0) as i32 == *ref_frame_list.offset(i as isize)
                || *ref_frame.offset(1) as i32 == *ref_frame_list.offset(i as isize)
            {
                if av1_encoder_get_relative_dist(
                    *ref_display_order_hint
                        .offset((*ref_frame_list.offset(i as isize) - LAST_FRAME as i32) as isize)
                        as i32,
                    frame_display_order_hint as i32,
                ) < 0
                {
                    return 1;
                }
            }
        }
        i += 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn has_closest_ref_frames(
    ref_frame: *const MV_REFERENCE_FRAME,
    closest_past_ref: i8,
    closest_future_ref: i8,
) -> i32 {
    let has_closest_past_ref: i32 = (*ref_frame.offset(0) as i32 == closest_past_ref as i32
        || *ref_frame.offset(1) as i32 == closest_past_ref as i32)
        as i32;
    let has_closest_future_ref: i32 = (*ref_frame.offset(0) as i32 == closest_future_ref as i32
        || *ref_frame.offset(1) as i32 == closest_future_ref as i32)
        as i32;
    return (has_closest_past_ref != 0 && has_closest_future_ref != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn has_best_pred_mv_sad(
    ref_frame: *const MV_REFERENCE_FRAME,
    x: *const MACROBLOCK,
) -> i32 {
    let mut has_best_past_pred_mv_sad: i32 = 0;
    let mut has_best_future_pred_mv_sad: i32 = 0;
    if (*x).best_pred_mv_sad[0] < i32::MAX && (*x).best_pred_mv_sad[1] < i32::MAX {
        has_best_past_pred_mv_sad = ((*x).pred_mv_sad[*ref_frame.offset(0) as usize]
            == (*x).best_pred_mv_sad[0]
            || (*x).pred_mv_sad[*ref_frame.offset(1) as usize] == (*x).best_pred_mv_sad[0])
            as i32;
        has_best_future_pred_mv_sad = ((*x).pred_mv_sad[*ref_frame.offset(0) as usize]
            == (*x).best_pred_mv_sad[1]
            || (*x).pred_mv_sad[*ref_frame.offset(1) as usize] == (*x).best_pred_mv_sad[1])
            as i32;
    }
    return (has_best_past_pred_mv_sad != 0 && has_best_future_pred_mv_sad != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn prune_ref_by_selective_ref_frame(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    ref_frame: *const MV_REFERENCE_FRAME,
    ref_display_order_hint: *const u32,
) -> i32 {
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    if (*sf).inter_sf.selective_ref_frame == 0 {
        return 0;
    }
    let comp_pred: i32 = (*ref_frame.offset(1) as i32 > INTRA_FRAME as i32) as i32;
    if (*sf).inter_sf.selective_ref_frame >= 2
        || (*sf).inter_sf.selective_ref_frame == 1 && comp_pred != 0
    {
        let mut ref_frame_list: [i32; 2] = [LAST3_FRAME as i32, LAST2_FRAME as i32];
        if !x.is_null() {
            if (*x).tpl_keep_ref_frame[LAST3_FRAME as i32 as usize] as i32 != 0
                || (*x).pred_mv_sad[LAST3_FRAME as i32 as usize] == (*x).best_pred_mv_sad[0]
            {
                ref_frame_list[0] = NONE_FRAME as i32;
            }
            if (*x).tpl_keep_ref_frame[LAST2_FRAME as i32 as usize] as i32 != 0
                || (*x).pred_mv_sad[LAST2_FRAME as i32 as usize] == (*x).best_pred_mv_sad[0]
            {
                ref_frame_list[1] = NONE_FRAME as i32;
            }
        }
        if prune_ref(
            ref_frame,
            ref_display_order_hint,
            *ref_display_order_hint.offset((GOLDEN_FRAME as i32 - LAST_FRAME as i32) as isize),
            ref_frame_list.as_mut_ptr(),
        ) != 0
        {
            return 1;
        }
    }
    if (*sf).inter_sf.selective_ref_frame >= 3 {
        let mut ref_frame_list_0: [i32; 2] = [ALTREF2_FRAME as i32, BWDREF_FRAME as i32];
        if !x.is_null() {
            if (*x).tpl_keep_ref_frame[ALTREF2_FRAME as i32 as usize] as i32 != 0
                || (*x).pred_mv_sad[ALTREF2_FRAME as i32 as usize] == (*x).best_pred_mv_sad[0]
            {
                ref_frame_list_0[0] = NONE_FRAME as i32;
            }
            if (*x).tpl_keep_ref_frame[BWDREF_FRAME as i32 as usize] as i32 != 0
                || (*x).pred_mv_sad[BWDREF_FRAME as i32 as usize] == (*x).best_pred_mv_sad[0]
            {
                ref_frame_list_0[1] = NONE_FRAME as i32;
            }
        }
        if prune_ref(
            ref_frame,
            ref_display_order_hint,
            *ref_display_order_hint.offset((LAST_FRAME as i32 - LAST_FRAME as i32) as isize),
            ref_frame_list_0.as_mut_ptr(),
        ) != 0
        {
            return 1;
        }
    }
    if !x.is_null() && (*sf).inter_sf.prune_comp_ref_frames != 0 && comp_pred != 0 {
        let closest_ref_frames: i32 = has_closest_ref_frames(
            ref_frame,
            (*cpi).ref_frame_dist_info.nearest_past_ref,
            (*cpi).ref_frame_dist_info.nearest_future_ref,
        );
        let ref_idx0: i32 = *ref_frame.offset(0) as i32 - LAST_FRAME as i32 as i32;
        let ref_idx1: i32 = *ref_frame.offset(1) as i32 - LAST_FRAME as i32 as i32;
        let keep_comp_ref_pair_mask: i32 = ((*cpi).keep_comp_ref_frame_mask & 1 << ref_idx0 != 0
            && (*cpi).keep_comp_ref_frame_mask & 1 << ref_idx1 != 0)
            as i32;
        if !(keep_comp_ref_pair_mask != 0 || closest_ref_frames != 0) {
            if (*sf).inter_sf.prune_comp_ref_frames >= 3 {
                return 1;
            } else if (*sf).inter_sf.prune_comp_ref_frames >= 1 {
                if has_best_pred_mv_sad(ref_frame, x) == 0 {
                    return 1;
                }
            }
        }
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn gm_alloc_data(cpi: *mut AV1_COMP, gm_data: *mut GlobalMotionData) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let gm_info: *mut GlobalMotionInfo = &raw mut (*cpi).gm_info;
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/global_motion_facade.h\0" as *const u8
                as *const core::ffi::c_char,
            28 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"gm_alloc_data\0"))
                .as_ptr(),
        );
    } else {
    };
    (*gm_data).segment_map = aom_malloc(
        (::core::mem::size_of::<u8>() as usize)
            .wrapping_mul((*gm_info).segment_map_w as usize)
            .wrapping_mul((*gm_info).segment_map_h as usize),
    ) as *mut u8;
    if ((*gm_data).segment_map).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate gm_data->segment_map at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/global_motion_facade.h\0" as *const u8
                    as *const core::ffi::c_char,
                28,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate gm_data->segment_map\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    memset(
        ((*gm_data).motion_models).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        (1 as usize).wrapping_mul(::core::mem::size_of::<MotionModel>() as usize),
    );
    let mut m: i32 = 0;
    while m < RANSAC_NUM_MOTIONS {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/global_motion_facade.h\0" as *const u8
                    as *const core::ffi::c_char,
                34 as u32,
                (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"gm_alloc_data\0"))
                    .as_ptr(),
            );
        } else {
        };
        (*gm_data).motion_models[m as usize].inliers = aom_malloc(
            (::core::mem::size_of::<i32>() as usize)
                .wrapping_mul(2 as usize)
                .wrapping_mul(4096 as usize),
        ) as *mut i32;
        if ((*gm_data).motion_models[m as usize].inliers).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate gm_data->motion_models[m].inliers at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/global_motion_facade.h\0" as *const u8
                        as *const core::ffi::c_char,
                    34,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate gm_data->motion_models[m].inliers\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        m += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn gm_dealloc_data(gm_data: *mut GlobalMotionData) {
    aom_free((*gm_data).segment_map as *mut core::ffi::c_void);
    (*gm_data).segment_map = 0 as *mut u8;
    let mut m: i32 = 0;
    while m < RANSAC_NUM_MOTIONS {
        aom_free((*gm_data).motion_models[m as usize].inliers as *mut core::ffi::c_void);
        (*gm_data).motion_models[m as usize].inliers = 0 as *mut i32;
        m += 1;
    }
}
unsafe extern "C-unwind" fn gm_get_params_cost(
    gm: *const WarpedMotionParams,
    ref_gm: *const WarpedMotionParams,
    allow_hp: i32,
) -> i32 {
    let mut params_cost: i32 = 0;
    let mut trans_bits: i32 = 0;
    let mut trans_prec_diff: i32 = 0;
    let current_block_14: u64;
    match (*gm).wmtype as i32 {
        3 | 2 => {
            params_cost += aom_count_signed_primitive_refsubexpfin(
                (GM_ALPHA_MAX + 1) as u16,
                SUBEXPFIN_K as u16,
                (((*ref_gm).wmmat[2] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS)) as i16,
                (((*gm).wmmat[2] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS)) as i16,
            );
            params_cost += aom_count_signed_primitive_refsubexpfin(
                (GM_ALPHA_MAX + 1) as u16,
                SUBEXPFIN_K as u16,
                ((*ref_gm).wmmat[3] >> GM_ALPHA_PREC_DIFF) as i16,
                ((*gm).wmmat[3] >> GM_ALPHA_PREC_DIFF) as i16,
            );
            if (*gm).wmtype as i32 >= AFFINE as i32 {
                params_cost += aom_count_signed_primitive_refsubexpfin(
                    (GM_ALPHA_MAX + 1) as u16,
                    SUBEXPFIN_K as u16,
                    ((*ref_gm).wmmat[4] >> GM_ALPHA_PREC_DIFF) as i16,
                    ((*gm).wmmat[4] >> GM_ALPHA_PREC_DIFF) as i16,
                );
                params_cost += aom_count_signed_primitive_refsubexpfin(
                    (GM_ALPHA_MAX + 1) as u16,
                    SUBEXPFIN_K as u16,
                    (((*ref_gm).wmmat[5] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS)) as i16,
                    (((*gm).wmmat[5] >> GM_ALPHA_PREC_DIFF) - (1 << GM_ALPHA_PREC_BITS)) as i16,
                );
            }
            current_block_14 = 0;
        }
        1 => {
            current_block_14 = 0;
        }
        0 => {
            current_block_14 = 1;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/global_motion_facade.c\0" as *const u8
                        as *const core::ffi::c_char,
                    72 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"gm_get_params_cost\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            current_block_14 = 1;
        }
    }
    match current_block_14 {
        0 => {
            trans_bits = if (*gm).wmtype as i32 == TRANSLATION as i32 {
                GM_ABS_TRANS_ONLY_BITS - (allow_hp == 0) as i32
            } else {
                GM_ABS_TRANS_BITS
            };
            trans_prec_diff = if (*gm).wmtype as i32 == TRANSLATION as i32 {
                GM_TRANS_ONLY_PREC_DIFF + (allow_hp == 0) as i32
            } else {
                GM_TRANS_PREC_DIFF
            };
            params_cost += aom_count_signed_primitive_refsubexpfin(
                ((1 << trans_bits) + 1) as u16,
                SUBEXPFIN_K as u16,
                ((*ref_gm).wmmat[0] >> trans_prec_diff) as i16,
                ((*gm).wmmat[0] >> trans_prec_diff) as i16,
            );
            params_cost += aom_count_signed_primitive_refsubexpfin(
                ((1 << trans_bits) + 1) as u16,
                SUBEXPFIN_K as u16,
                ((*ref_gm).wmmat[1] >> trans_prec_diff) as i16,
                ((*gm).wmmat[1] >> trans_prec_diff) as i16,
            );
        }
        _ => {}
    }
    return params_cost << AV1_PROB_COST_SHIFT;
}
#[inline]
unsafe extern "C-unwind" fn compute_global_motion_for_ref_frame(
    cpi: *mut AV1_COMP,
    error_info: *mut aom_internal_error_info,
    ref_buf: *mut *mut YV12_BUFFER_CONFIG,
    frame: i32,
    motion_models: *mut MotionModel,
    segment_map: *mut u8,
    segment_map_w: i32,
    segment_map_h: i32,
    ref_params: *const WarpedMotionParams,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*cpi).td.mb.e_mbd;
    let src_width: i32 = (*(*cpi).source)
        .c2rust_unnamed_1
        .c2rust_unnamed
        .y_crop_width;
    let src_height: i32 = (*(*cpi).source)
        .c2rust_unnamed_2
        .c2rust_unnamed
        .y_crop_height;
    let src_stride: i32 = (*(*cpi).source).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    if cfg!(debug_assertions) as i32 != 0 && (*ref_buf.offset(frame as isize)).is_null() {
        crate::platform::ferrisma_assert_fail(
            b"ref_buf[frame] != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/global_motion_facade.c\0" as *const u8
                as *const core::ffi::c_char,
            89 as u32,
            (::core::mem::transmute::<[u8; 36], [core::ffi::c_char; 36]>(
                *b"compute_global_motion_for_ref_frame\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let bit_depth: i32 = (*(*cpi).common.seq_params).bit_depth as i32;
    let global_motion_method: GlobalMotionMethod = default_global_motion_method;
    let downsample_level: i32 = (*cpi).sf.gm_sf.downsample_level;
    let num_refinements: i32 = (*cpi).sf.gm_sf.num_refinement_steps;
    let gm_erroradv_tr_level: i32 = (*cpi).sf.gm_sf.gm_erroradv_tr_level;
    let mut mem_alloc_failed: bool = 0 != 0;
    if cfg!(debug_assertions) as i32 != 0 && !(gm_erroradv_tr_level < 3) {
        crate::platform::ferrisma_assert_fail(
            b"gm_erroradv_tr_level < 3\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/global_motion_facade.c\0" as *const u8
                as *const core::ffi::c_char,
            97 as u32,
            (::core::mem::transmute::<[u8; 36], [core::ffi::c_char; 36]>(
                *b"compute_global_motion_for_ref_frame\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut best_erroradv: f64 = erroradv_tr[gm_erroradv_tr_level as usize];
    let mut model: TransformationType = ROTZOOM as i32 as TransformationType;
    while model as i32 <= ROTZOOM as i32 {
        if !aom_compute_global_motion(
            model,
            (*cpi).source,
            *ref_buf.offset(frame as isize),
            bit_depth,
            global_motion_method,
            downsample_level,
            motion_models,
            RANSAC_NUM_MOTIONS,
            &raw mut mem_alloc_failed,
        ) {
            if mem_alloc_failed {
                aom_internal_error(
                    error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate global motion buffers\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        } else {
            let mut i: i32 = 0;
            while i < RANSAC_NUM_MOTIONS {
                if !((*motion_models.offset(i as isize)).num_inliers == 0) {
                    let mut tmp_wm_params: WarpedMotionParams = WarpedMotionParams {
                        wmmat: [0; 6],
                        alpha: 0,
                        beta: 0,
                        gamma: 0,
                        delta: 0,
                        wmtype: 0,
                        invalid: 0,
                    };
                    av1_convert_model_to_params(
                        ((*motion_models.offset(i as isize)).params).as_mut_ptr(),
                        &raw mut tmp_wm_params,
                    );
                    if !(av1_get_shear_params(&raw mut tmp_wm_params) == 0) {
                        if !(tmp_wm_params.wmtype as i32 <= TRANSLATION as i32) {
                            av1_compute_feature_segmentation_map(
                                segment_map,
                                segment_map_w,
                                segment_map_h,
                                (*motion_models.offset(i as isize)).inliers,
                                (*motion_models.offset(i as isize)).num_inliers,
                            );
                            let ref_frame_error: i64 = av1_segmented_frame_error(
                                is_cur_buf_hbd(xd),
                                (*xd).bd,
                                (**ref_buf.offset(frame as isize))
                                    .c2rust_unnamed_4
                                    .c2rust_unnamed
                                    .y_buffer,
                                (**ref_buf.offset(frame as isize))
                                    .c2rust_unnamed_3
                                    .c2rust_unnamed
                                    .y_stride,
                                (*(*cpi).source).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
                                src_stride,
                                src_width,
                                src_height,
                                segment_map,
                                segment_map_w,
                            );
                            if !(ref_frame_error == 0 as i64) {
                                let warp_error: i64 = av1_refine_integerized_param(
                                    &raw mut tmp_wm_params,
                                    tmp_wm_params.wmtype,
                                    is_cur_buf_hbd(xd),
                                    (*xd).bd,
                                    (**ref_buf.offset(frame as isize))
                                        .c2rust_unnamed_4
                                        .c2rust_unnamed
                                        .y_buffer,
                                    (**ref_buf.offset(frame as isize))
                                        .c2rust_unnamed_1
                                        .c2rust_unnamed
                                        .y_crop_width,
                                    (**ref_buf.offset(frame as isize))
                                        .c2rust_unnamed_2
                                        .c2rust_unnamed
                                        .y_crop_height,
                                    (**ref_buf.offset(frame as isize))
                                        .c2rust_unnamed_3
                                        .c2rust_unnamed
                                        .y_stride,
                                    (*(*cpi).source).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
                                    src_width,
                                    src_height,
                                    src_stride,
                                    num_refinements,
                                    ref_frame_error,
                                    segment_map,
                                    segment_map_w,
                                    erroradv_tr[gm_erroradv_tr_level as usize],
                                ) as i64;
                                if !(tmp_wm_params.wmtype as i32 <= TRANSLATION as i32) {
                                    let erroradvantage: f64 =
                                        warp_error as f64 / ref_frame_error as f64;
                                    if !(av1_is_enough_erroradvantage(
                                        erroradvantage,
                                        gm_get_params_cost(
                                            &raw mut tmp_wm_params,
                                            ref_params,
                                            (*cm).features.allow_high_precision_mv as i32,
                                        ),
                                        erroradv_tr[gm_erroradv_tr_level as usize],
                                    ) == 0)
                                    {
                                        if erroradvantage < best_erroradv {
                                            best_erroradv = erroradvantage;
                                            memcpy(
                                                &raw mut *((*cm).global_motion)
                                                    .as_mut_ptr()
                                                    .offset(frame as isize)
                                                    as *mut WarpedMotionParams
                                                    as *mut core::ffi::c_void,
                                                &raw mut tmp_wm_params as *mut WarpedMotionParams
                                                    as *const core::ffi::c_void,
                                                ::core::mem::size_of::<WarpedMotionParams>()
                                                    as usize,
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                i += 1;
            }
        }
        model = model.wrapping_add(1);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_compute_gm_for_valid_ref_frames"
)]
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
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let ref_params: *const WarpedMotionParams = if !((*cm).prev_frame).is_null() {
        &raw mut *((*(*cm).prev_frame).global_motion)
            .as_mut_ptr()
            .offset(frame as isize) as *mut WarpedMotionParams as *const WarpedMotionParams
    } else {
        &raw const default_warp_params
    };
    compute_global_motion_for_ref_frame(
        cpi,
        error_info,
        ref_buf,
        frame,
        motion_models,
        segment_map,
        segment_map_w,
        segment_map_h,
        ref_params,
    );
}
#[inline]
unsafe extern "C-unwind" fn compute_global_motion_for_references(
    cpi: *mut AV1_COMP,
    ref_buf: *mut *mut YV12_BUFFER_CONFIG,
    reference_frame: *mut FrameDistPair,
    num_ref_frames: i32,
    motion_models: *mut MotionModel,
    segment_map: *mut u8,
    segment_map_w: i32,
    segment_map_h: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let error_info: *mut aom_internal_error_info =
        (*cpi).td.mb.e_mbd.error_info as *mut aom_internal_error_info;
    let mut frame: i32 = 0;
    while frame < num_ref_frames {
        let ref_frame: i32 = (*reference_frame.offset(frame as isize)).frame as i32;
        av1_compute_gm_for_valid_ref_frames(
            cpi,
            error_info,
            ref_buf,
            ref_frame,
            motion_models,
            segment_map,
            segment_map_w,
            segment_map_h,
        );
        if (*cpi).sf.gm_sf.prune_ref_frame_for_gm_search != 0
            && (*cm).global_motion[ref_frame as usize].wmtype as i32 <= TRANSLATION as i32
        {
            break;
        }
        frame += 1;
    }
}
unsafe extern "C-unwind" fn compare_distance(
    a: *const core::ffi::c_void,
    b: *const core::ffi::c_void,
) -> i32 {
    let diff: i32 = (*(a as *mut FrameDistPair)).distance - (*(b as *mut FrameDistPair)).distance;
    if diff > 0 {
        return 1;
    } else if diff < 0 {
        return -1;
    }
    return 0;
}
unsafe extern "C-unwind" fn disable_gm_search_based_on_stats(cpi: *const AV1_COMP) -> i32 {
    let mut is_gm_present: i32 = 1;
    if (*(*cpi).ppi).gf_group.arf_index > -1 {
        is_gm_present = ((*(*cpi).ppi).valid_gm_model_found[ARF_UPDATE as i32 as usize] != 0
            || (*(*cpi).ppi).valid_gm_model_found[INTNL_ARF_UPDATE as i32 as usize] != 0
            || (*(*cpi).ppi).valid_gm_model_found[LF_UPDATE as i32 as usize] != 0)
            as i32;
    }
    return (is_gm_present == 0) as i32;
}
unsafe extern "C-unwind" fn do_gm_search_logic(sf: *mut SPEED_FEATURES, frame: i32) -> i32 {
    match (*sf).gm_sf.gm_search_type as i32 {
        0 => return 1,
        1 => {
            return !(frame == LAST2_FRAME as i32 || frame == LAST3_FRAME as i32) as i32;
        }
        2 => {
            return !(frame == LAST2_FRAME as i32
                || frame == LAST3_FRAME as i32
                || frame == ALTREF2_FRAME as i32) as i32;
        }
        3 => return 1,
        4 => return 0,
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/global_motion_facade.c\0" as *const u8
                        as *const core::ffi::c_char,
                    270 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"do_gm_search_logic\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn update_valid_ref_frames_for_gm(
    cpi: *mut AV1_COMP,
    ref_buf: *mut *mut YV12_BUFFER_CONFIG,
    reference_frames: *mut [FrameDistPair; 7],
    num_ref_frames: *mut i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let num_past_ref_frames: *mut i32 = &raw mut *num_ref_frames.offset(0) as *mut i32;
    let num_future_ref_frames: *mut i32 = &raw mut *num_ref_frames.offset(1) as *mut i32;
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let ref_pruning_enabled: i32 = is_frame_eligible_for_ref_pruning(
        gf_group,
        (*cpi).sf.inter_sf.selective_ref_frame,
        1,
        (*cpi).gf_frame_index as i32,
    );
    let mut cur_frame_gm_disabled: i32 = 0;
    let pyr_lvl: i32 = (*(*cm).cur_frame).pyramid_level as i32;
    if (*cpi).sf.gm_sf.disable_gm_search_based_on_stats != 0 {
        cur_frame_gm_disabled = disable_gm_search_based_on_stats(cpi);
    }
    let mut frame: i32 = ALTREF_FRAME as i32;
    while frame >= LAST_FRAME as i32 {
        let ref_frame: [MV_REFERENCE_FRAME; 2] = [
            frame as MV_REFERENCE_FRAME,
            NONE_FRAME as i32 as MV_REFERENCE_FRAME,
        ];
        let buf: *mut RefCntBuffer = get_ref_frame_buf(cm, frame as MV_REFERENCE_FRAME);
        let ref_disabled: i32 =
            ((*cpi).ref_frame_flags & av1_ref_frame_flag_list[frame as usize] as i32 == 0) as i32;
        let fresh0 = &raw mut *ref_buf.offset(frame as isize);
        *fresh0 = 0 as *mut YV12_BUFFER_CONFIG;
        (*cm).global_motion[frame as usize] = default_warp_params;
        if !(buf.is_null()
            || ref_disabled != 0 && (*cpi).sf.hl_sf.recode_loop as i32 != DISALLOW_RECODE as i32)
        {
            let fresh1 = &raw mut *ref_buf.offset(frame as isize);
            *fresh1 = &raw mut (*buf).buf;
            let prune_ref_frames: i32 = (ref_pruning_enabled != 0
                && prune_ref_by_selective_ref_frame(
                    cpi,
                    0 as *const MACROBLOCK,
                    ref_frame.as_ptr(),
                    ((*(*cm).cur_frame).ref_display_order_hint).as_mut_ptr(),
                ) != 0) as i32;
            let ref_pyr_lvl: i32 = (*buf).pyramid_level as i32;
            if (**ref_buf.offset(frame as isize))
                .c2rust_unnamed_1
                .c2rust_unnamed
                .y_crop_width
                == (*(*cpi).source)
                    .c2rust_unnamed_1
                    .c2rust_unnamed
                    .y_crop_width
                && (**ref_buf.offset(frame as isize))
                    .c2rust_unnamed_2
                    .c2rust_unnamed
                    .y_crop_height
                    == (*(*cpi).source)
                        .c2rust_unnamed_2
                        .c2rust_unnamed
                        .y_crop_height
                && do_gm_search_logic(&raw mut (*cpi).sf, frame) != 0
                && prune_ref_frames == 0
                && ref_pyr_lvl <= pyr_lvl
                && cur_frame_gm_disabled == 0
            {
                if cfg!(debug_assertions) as i32 != 0 && (*ref_buf.offset(frame as isize)).is_null()
                {
                    crate::platform::ferrisma_assert_fail(
                        b"ref_buf[frame] != NULL\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/global_motion_facade.c\0" as *const u8
                            as *const core::ffi::c_char,
                        319 as u32,
                        (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                            *b"update_valid_ref_frames_for_gm\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                let relative_frame_dist: i32 = av1_encoder_get_relative_dist(
                    (*buf).display_order_hint as i32,
                    (*(*cm).cur_frame).display_order_hint as i32,
                ) as i32;
                if !(relative_frame_dist == 0) {
                    if relative_frame_dist < 0 {
                        (*reference_frames.offset(0 as isize))[*num_past_ref_frames as usize]
                            .distance = abs(relative_frame_dist);
                        (*reference_frames.offset(0 as isize))[*num_past_ref_frames as usize]
                            .frame = frame as MV_REFERENCE_FRAME;
                        *num_past_ref_frames += 1;
                    } else {
                        (*reference_frames.offset(1 as isize))[*num_future_ref_frames as usize]
                            .distance = abs(relative_frame_dist);
                        (*reference_frames.offset(1 as isize))[*num_future_ref_frames as usize]
                            .frame = frame as MV_REFERENCE_FRAME;
                        *num_future_ref_frames += 1;
                    }
                }
            }
        }
        frame -= 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn setup_global_motion_info_params(cpi: *mut AV1_COMP) {
    let gm_info: *mut GlobalMotionInfo = &raw mut (*cpi).gm_info;
    let source: *mut YV12_BUFFER_CONFIG = (*cpi).source;
    (*gm_info).segment_map_w =
        (*source).c2rust_unnamed_1.c2rust_unnamed.y_crop_width + WARP_ERROR_BLOCK - 1
            >> WARP_ERROR_BLOCK_LOG;
    (*gm_info).segment_map_h =
        (*source).c2rust_unnamed_2.c2rust_unnamed.y_crop_height + WARP_ERROR_BLOCK - 1
            >> WARP_ERROR_BLOCK_LOG;
    memset(
        ((*gm_info).reference_frames).as_mut_ptr() as *mut core::ffi::c_void,
        -1,
        (::core::mem::size_of::<FrameDistPair>() as usize)
            .wrapping_mul(MAX_DIRECTIONS as usize)
            .wrapping_mul((REF_FRAMES as i32 - 1) as usize),
    );
    memset(
        &raw mut (*gm_info).num_ref_frames as *mut [i32; 2] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 2]>() as usize,
    );
    update_valid_ref_frames_for_gm(
        cpi,
        ((*gm_info).ref_buf).as_mut_ptr(),
        ((*gm_info).reference_frames).as_mut_ptr(),
        ((*gm_info).num_ref_frames).as_mut_ptr(),
    );
    qsort(
        ((*gm_info).reference_frames[0]).as_mut_ptr() as *mut core::ffi::c_void,
        (*gm_info).num_ref_frames[0] as usize,
        ::core::mem::size_of::<FrameDistPair>() as usize,
        Some(compare_distance),
    );
    qsort(
        ((*gm_info).reference_frames[1]).as_mut_ptr() as *mut core::ffi::c_void,
        (*gm_info).num_ref_frames[1] as usize,
        ::core::mem::size_of::<FrameDistPair>() as usize,
        Some(compare_distance),
    );
    if (*cpi).sf.gm_sf.gm_search_type as i32 == GM_SEARCH_CLOSEST_REFS_ONLY as i32 {
        if (*gm_info).num_ref_frames[1] > 0 {
            (*gm_info).num_ref_frames[0] = if (*gm_info).num_ref_frames[0] < 1 {
                (*gm_info).num_ref_frames[0]
            } else {
                1
            };
            (*gm_info).num_ref_frames[1] = if (*gm_info).num_ref_frames[1] < 1 {
                (*gm_info).num_ref_frames[1]
            } else {
                1
            };
        } else {
            (*gm_info).num_ref_frames[0] = if (*gm_info).num_ref_frames[0] < 2 {
                (*gm_info).num_ref_frames[0]
            } else {
                2
            };
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn global_motion_estimation(cpi: *mut AV1_COMP) {
    let gm_info: *mut GlobalMotionInfo = &raw mut (*cpi).gm_info;
    let gm_data: *mut GlobalMotionData = &raw mut (*cpi).td.gm_data;
    let mut dir: i32 = 0;
    while dir < MAX_DIRECTIONS {
        if (*gm_info).num_ref_frames[dir as usize] > 0 {
            compute_global_motion_for_references(
                cpi,
                ((*gm_info).ref_buf).as_mut_ptr(),
                ((*gm_info).reference_frames[dir as usize]).as_mut_ptr(),
                (*gm_info).num_ref_frames[dir as usize],
                ((*gm_data).motion_models).as_mut_ptr(),
                (*gm_data).segment_map,
                (*gm_info).segment_map_w,
                (*gm_info).segment_map_h,
            );
        }
        dir += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_compute_global_motion_facade"
)]
pub unsafe extern "C-unwind" fn av1_compute_global_motion_facade(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let gm_info: *mut GlobalMotionInfo = &raw mut (*cpi).gm_info;
    if (*cpi).oxcf.tool_cfg.enable_global_motion {
        if (*cpi).gf_frame_index as i32 == 0 {
            let mut i: i32 = 0;
            while i < FRAME_UPDATE_TYPES as i32 {
                (*(*cpi).ppi).valid_gm_model_found[i as usize] = i32::MAX;
                i += 1;
            }
        }
    }
    if (*cpi).common.current_frame.frame_type as i32 == INTER_FRAME as i32
        && !((*cpi).source).is_null()
        && (*cpi).oxcf.tool_cfg.enable_global_motion as i32 != 0
        && !(*gm_info).search_done
        && (*cpi).sf.gm_sf.gm_search_type as i32 != GM_DISABLE_SEARCH as i32
    {
        setup_global_motion_info_params(cpi);
        if (*cpi).gm_info.num_ref_frames[0] != 0 || (*cpi).gm_info.num_ref_frames[1] != 0 {
            gm_alloc_data(cpi, &raw mut (*cpi).td.gm_data);
            if (*cpi).mt_info.num_workers > 1 {
                av1_global_motion_estimation_mt(cpi);
            } else {
                global_motion_estimation(cpi);
            }
            gm_dealloc_data(&raw mut (*cpi).td.gm_data);
            (*gm_info).search_done = 1 != 0;
        }
    }
    memcpy(
        ((*(*cm).cur_frame).global_motion).as_mut_ptr() as *mut core::ffi::c_void,
        ((*cm).global_motion).as_mut_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[WarpedMotionParams; 8]>() as usize,
    );
}
