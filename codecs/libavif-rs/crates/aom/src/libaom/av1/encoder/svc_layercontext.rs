/*
 * Copyright (c) 2019, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/svc_layercontext.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc};
use crate::av1::common::alloccommon::av1_alloc_context_buffers;
use crate::av1::encoder::av1_quantize::av1_quantizer_to_qindex;
use crate::av1::encoder::encoder::av1_update_frame_size;
use crate::av1::encoder::types::*;
use crate::platform::libm::round;
use crate::types::*;

pub const SVC_GOLDEN_FRAME: u32 = 3;
pub const SVC_LAST_FRAME: u32 = 0;
pub const SVC_LAST2_FRAME: u32 = 1;
pub const SVC_LAST3_FRAME: u32 = 2;
pub const SVC_ALTREF_FRAME: u32 = 6;
pub const SVC_ALTREF2_FRAME: u32 = 5;
pub const SVC_BWDREF_FRAME: u32 = 4;
#[inline]
extern "C-unwind" fn saturate_cast_double_to_int(d: f64) -> i32 {
    if d > i32::MAX as f64 {
        return i32::MAX;
    }
    return d as i32;
}
static mi_size_wide: [u8; 22] = [
    1, 1, 2, 2, 2, 4, 4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 1, 4, 2, 8, 4, 16,
];
#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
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
unsafe extern "C-unwind" fn is_stat_generation_stage(cpi: *const AV1_COMP) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*cpi).compressor_stage as i32 == LAP_STAGE as i32)
            || (*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
                && (*(*cpi).ppi).lap_enabled != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->compressor_stage == LAP_STAGE, cpi->oxcf.pass == AOM_RC_ONE_PASS && cpi->ppi->lap_enabled)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8
                as *const core::ffi::c_char,
            4142 as u32,
            (::core::mem::transmute::<
                [u8; 25],
                [core::ffi::c_char; 25],
            >(*b"is_stat_generation_stage\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*cpi).oxcf.pass as u32 == AOM_RC_FIRST_PASS as i32 as u32
        || (*cpi).compressor_stage as i32 == LAP_STAGE as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn dealloc_context_buffers_ext(
    mbmi_ext_info: *mut MBMIExtFrameBufferInfo,
) {
    aom_free((*mbmi_ext_info).frame_base as *mut core::ffi::c_void);
    (*mbmi_ext_info).frame_base = 0 as *mut MB_MODE_INFO_EXT_FRAME;
    (*mbmi_ext_info).alloc_size = 0;
}
#[inline]
unsafe extern "C-unwind" fn alloc_context_buffers_ext(
    cm: *mut AV1_COMMON,
    mbmi_ext_info: *mut MBMIExtFrameBufferInfo,
) {
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let mi_alloc_size_1d: i32 = mi_size_wide[(*mi_params).mi_alloc_bsize as usize] as i32;
    let mi_alloc_rows: i32 = ((*mi_params).mi_rows + mi_alloc_size_1d - 1) / mi_alloc_size_1d;
    let mi_alloc_cols: i32 = ((*mi_params).mi_cols + mi_alloc_size_1d - 1) / mi_alloc_size_1d;
    let new_ext_mi_size: i32 = mi_alloc_rows * mi_alloc_cols;
    if new_ext_mi_size > (*mbmi_ext_info).alloc_size {
        dealloc_context_buffers_ext(mbmi_ext_info);
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                51 as u32,
                (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                    *b"alloc_context_buffers_ext\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*mbmi_ext_info).frame_base = aom_malloc(
            (new_ext_mi_size as usize)
                .wrapping_mul(::core::mem::size_of::<MB_MODE_INFO_EXT_FRAME>() as usize),
        ) as *mut MB_MODE_INFO_EXT_FRAME;
        if ((*mbmi_ext_info).frame_base).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate mbmi_ext_info->frame_base at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                        as *const core::ffi::c_char,
                    51,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate mbmi_ext_info->frame_base\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        (*mbmi_ext_info).alloc_size = new_ext_mi_size;
    }
    (*mbmi_ext_info).stride = mi_alloc_cols;
}
#[inline]
unsafe extern "C-unwind" fn alloc_mb_mode_info_buffers(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if av1_alloc_context_buffers(
        cm as *mut AV1Common,
        (*cm).width,
        (*cm).height,
        (*cpi).sf.part_sf.default_min_partition_size,
    ) != 0
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate context buffers\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if is_stat_generation_stage(cpi) == 0 {
        alloc_context_buffers_ext(cm, &raw mut (*cpi).mbmi_ext_info);
    }
}
unsafe extern "C-unwind" fn swap_ptr(a: *mut core::ffi::c_void, b: *mut core::ffi::c_void) {
    let a_p: *mut *mut core::ffi::c_void = a as *mut *mut core::ffi::c_void;
    let b_p: *mut *mut core::ffi::c_void = b as *mut *mut core::ffi::c_void;
    let c: *mut core::ffi::c_void = *a_p;
    *a_p = *b_p;
    *b_p = c;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_init_layer_context"
)]
pub unsafe extern "C-unwind" fn av1_init_layer_context(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let svc: *mut SVC = &raw mut (*cpi).svc;
    let mi_rows: i32 = (*cpi).common.mi_params.mi_rows;
    let mi_cols: i32 = (*cpi).common.mi_params.mi_cols;
    (*svc).base_framerate = 30.0f64;
    (*svc).current_superframe = 0 as u32;
    (*svc).force_zero_mode_spatial_ref = 1;
    (*svc).num_encoded_top_layer = 0;
    (*svc).use_flexible_mode = 0;
    (*svc).has_lower_quality_layer = 0;
    let mut sl: i32 = 0;
    while sl < (*svc).number_spatial_layers {
        let mut tl: i32 = 0;
        while tl < (*svc).number_temporal_layers {
            let layer: i32 = sl * (*svc).number_temporal_layers + tl;
            let lc: *mut LAYER_CONTEXT =
                &raw mut *((*svc).layer_context).offset(layer as isize) as *mut LAYER_CONTEXT;
            let lrc: *mut RATE_CONTROL = &raw mut (*lc).rc;
            let lp_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*lc).p_rc;
            (*lrc).ni_av_qi = (*oxcf).rc_cfg.worst_allowed_q;
            (*lp_rc).total_actual_bits = 0 as i64;
            (*lrc).ni_tot_qi = 0;
            (*lp_rc).tot_q = 0.0f64;
            (*lp_rc).avg_q = 0.0f64;
            (*lp_rc).ni_frames = 0;
            (*lrc).decimation_count = 0;
            (*lrc).decimation_factor = 0;
            (*lrc).worst_quality = av1_quantizer_to_qindex((*lc).max_q);
            (*lrc).best_quality = av1_quantizer_to_qindex((*lc).min_q);
            (*lrc).rtc_external_ratectrl = 0;
            let mut i: i32 = 0;
            while i < RATE_FACTOR_LEVELS as i32 {
                (*lp_rc).rate_correction_factors[i as usize] = 1.0f64;
                i += 1;
            }
            (*lc).target_bandwidth = (*lc).layer_target_bitrate;
            (*lp_rc).last_q[INTER_FRAME as i32 as usize] = (*lrc).worst_quality;
            (*lp_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] = (*lrc).worst_quality;
            (*lp_rc).avg_frame_qindex[KEY_FRAME as i32 as usize] = (*lrc).worst_quality;
            (*lp_rc).buffer_level =
                (*oxcf).rc_cfg.starting_buffer_level_ms * (*lc).target_bandwidth / 1000 as i64;
            (*lp_rc).bits_off_target = (*lp_rc).buffer_level;
            if (*svc).number_spatial_layers > 1
                && tl == 0
                && (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
            {
                (*lc).sb_index = 0;
                (*lc).actual_num_seg1_blocks = 0;
                (*lc).actual_num_seg2_blocks = 0;
                (*lc).counter_encode_maxq_scene_change = 0;
                aom_free((*lc).map as *mut core::ffi::c_void);
                if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/svc_layercontext.c\0" as *const u8
                            as *const core::ffi::c_char,
                        77 as u32,
                        (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                            *b"av1_init_layer_context\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*lc).map = aom_calloc(
                    (mi_rows * mi_cols) as usize,
                    ::core::mem::size_of::<i8>() as usize,
                ) as *mut i8;
                if ((*lc).map).is_null() {
                    if cfg!(debug_assertions) {
                        aom_internal_error(
                            (*cm).error,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate lc->map at %s:%d\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/svc_layercontext.c\0" as *const u8
                                as *const core::ffi::c_char,
                            77,
                        );
                    } else {
                        aom_internal_error(
                            (*cm).error,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate lc->map\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
            }
            tl += 1;
        }
        (*svc).downsample_filter_type[sl as usize] = BILINEAR;
        (*svc).downsample_filter_phase[sl as usize] = 8;
        (*svc).last_layer_dropped[sl as usize] = 0 != 0;
        (*svc).drop_spatial_layer[sl as usize] = 0 != 0;
        sl += 1;
    }
    if (*svc).number_spatial_layers == 3 {
        (*svc).downsample_filter_type[0] = EIGHTTAP_SMOOTH;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_alloc_layer_context"
)]
pub unsafe extern "C-unwind" fn av1_alloc_layer_context(
    cpi: *mut AV1_COMP,
    num_layers: i32,
) -> bool {
    let svc: *mut SVC = &raw mut (*cpi).svc;
    if ((*svc).layer_context).is_null() || (*svc).num_allocated_layers < num_layers {
        av1_free_svc_cyclic_refresh(cpi);
        if cfg!(debug_assertions) as i32 != 0 && !(num_layers > 1) {
            crate::platform::ferrisma_assert_fail(
                b"num_layers > 1\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/svc_layercontext.c\0" as *const u8
                    as *const core::ffi::c_char,
                94 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"av1_alloc_layer_context\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        aom_free((*svc).layer_context as *mut core::ffi::c_void);
        (*svc).num_allocated_layers = 0;
        (*svc).layer_context = aom_calloc(
            num_layers as usize,
            ::core::mem::size_of::<LAYER_CONTEXT>() as usize,
        ) as *mut LAYER_CONTEXT;
        if ((*svc).layer_context).is_null() {
            return 0 != 0;
        }
        (*svc).num_allocated_layers = num_layers;
    }
    return 1 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_update_layer_context_change_config"
)]
pub unsafe extern "C-unwind" fn av1_update_layer_context_change_config(
    cpi: *mut AV1_COMP,
    target_bandwidth: i64,
) {
    let rc: *const RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let svc: *mut SVC = &raw mut (*cpi).svc;
    let mut layer: i32 = 0;
    let mut spatial_layer_target: i64 = 0 as i64;
    let mut bitrate_alloc: f32 = 1.0f32;
    let mi_rows: i32 = (*cm).mi_params.mi_rows;
    let mi_cols: i32 = (*cm).mi_params.mi_cols;
    let mut sl: i32 = 0;
    while sl < (*svc).number_spatial_layers {
        let mut tl: i32 = 0;
        while tl < (*svc).number_temporal_layers {
            layer = sl * (*svc).number_temporal_layers + tl;
            let lc: *mut LAYER_CONTEXT =
                &raw mut *((*svc).layer_context).offset(layer as isize) as *mut LAYER_CONTEXT;
            (*((*svc).layer_context).offset(layer as isize)).target_bandwidth =
                (*lc).layer_target_bitrate;
            tl += 1;
        }
        spatial_layer_target = (*((*svc).layer_context).offset(layer as isize)).target_bandwidth;
        let mut tl_0: i32 = 0;
        while tl_0 < (*svc).number_temporal_layers {
            let lc_0: *mut LAYER_CONTEXT = &raw mut *((*svc).layer_context)
                .offset((sl * (*svc).number_temporal_layers + tl_0) as isize)
                as *mut LAYER_CONTEXT;
            let lrc: *mut RATE_CONTROL = &raw mut (*lc_0).rc;
            let lp_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*lc_0).p_rc;
            (*lc_0).spatial_layer_target_bandwidth = spatial_layer_target;
            if target_bandwidth != 0 as i64 {
                bitrate_alloc = (*lc_0).target_bandwidth as f32 / target_bandwidth as f32;
            }
            (*lp_rc).starting_buffer_level =
                ((*p_rc).starting_buffer_level as f32 * bitrate_alloc) as i64;
            (*lp_rc).optimal_buffer_level =
                ((*p_rc).optimal_buffer_level as f32 * bitrate_alloc) as i64;
            (*lp_rc).maximum_buffer_size =
                ((*p_rc).maximum_buffer_size as f32 * bitrate_alloc) as i64;
            (*lp_rc).bits_off_target = if (*lp_rc).bits_off_target < (*lp_rc).maximum_buffer_size {
                (*lp_rc).bits_off_target
            } else {
                (*lp_rc).maximum_buffer_size
            };
            (*lp_rc).buffer_level = if (*lp_rc).buffer_level < (*lp_rc).maximum_buffer_size {
                (*lp_rc).buffer_level
            } else {
                (*lp_rc).maximum_buffer_size
            };
            (*lc_0).framerate = (*cpi).framerate / (*lc_0).framerate_factor as f64;
            (*lrc).avg_frame_bandwidth =
                round((*lc_0).target_bandwidth as f64 / (*lc_0).framerate) as i32;
            (*lrc).max_frame_bandwidth = (*rc).max_frame_bandwidth;
            (*lrc).rtc_external_ratectrl = (*rc).rtc_external_ratectrl;
            (*lrc).worst_quality = av1_quantizer_to_qindex((*lc_0).max_q);
            (*lrc).best_quality = av1_quantizer_to_qindex((*lc_0).min_q);
            if (*rc).use_external_qp_one_pass != 0 {
                (*lrc).worst_quality = (*rc).worst_quality;
                (*lrc).best_quality = (*rc).best_quality;
            }
            if (*svc).number_spatial_layers > 1
                && tl_0 == 0
                && (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
                && (((*lc_0).map).is_null()
                    || (*svc).prev_number_spatial_layers != (*svc).number_spatial_layers)
            {
                (*lc_0).sb_index = 0;
                (*lc_0).actual_num_seg1_blocks = 0;
                (*lc_0).actual_num_seg2_blocks = 0;
                (*lc_0).counter_encode_maxq_scene_change = 0;
                aom_free((*lc_0).map as *mut core::ffi::c_void);
                if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/svc_layercontext.c\0" as *const u8
                            as *const core::ffi::c_char,
                        167 as u32,
                        (::core::mem::transmute::<[u8; 39], [core::ffi::c_char; 39]>(
                            *b"av1_update_layer_context_change_config\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*lc_0).map = aom_calloc(
                    (mi_rows * mi_cols) as usize,
                    ::core::mem::size_of::<i8>() as usize,
                ) as *mut i8;
                if ((*lc_0).map).is_null() {
                    if cfg!(debug_assertions) {
                        aom_internal_error(
                            (*cm).error,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate lc->map at %s:%d\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/svc_layercontext.c\0" as *const u8
                                as *const core::ffi::c_char,
                            167,
                        );
                    } else {
                        aom_internal_error(
                            (*cm).error,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate lc->map\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
            }
            tl_0 += 1;
        }
        sl += 1;
    }
}
unsafe extern "C-unwind" fn get_layer_context(cpi: *mut AV1_COMP) -> *mut LAYER_CONTEXT {
    return &raw mut *((*cpi).svc.layer_context).offset(
        ((*cpi).svc.spatial_layer_id * (*cpi).svc.number_temporal_layers
            + (*cpi).svc.temporal_layer_id) as isize,
    ) as *mut LAYER_CONTEXT;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_update_temporal_layer_framerate"
)]
pub unsafe extern "C-unwind" fn av1_update_temporal_layer_framerate(cpi: *mut AV1_COMP) {
    let svc: *mut SVC = &raw mut (*cpi).svc;
    let lc: *mut LAYER_CONTEXT = get_layer_context(cpi) as *mut LAYER_CONTEXT;
    let lrc: *mut RATE_CONTROL = &raw mut (*lc).rc;
    let tl: i32 = (*svc).temporal_layer_id;
    (*lc).framerate = (*cpi).framerate / (*lc).framerate_factor as f64;
    (*lrc).avg_frame_bandwidth =
        saturate_cast_double_to_int(round((*lc).target_bandwidth as f64 / (*lc).framerate));
    (*lrc).max_frame_bandwidth = (*cpi).rc.max_frame_bandwidth;
    if tl == 0 {
        (*lc).avg_frame_size = (*lrc).avg_frame_bandwidth;
    } else {
        let prev_layer: i32 =
            (*svc).spatial_layer_id * (*svc).number_temporal_layers + (*svc).temporal_layer_id - 1;
        let lcprev: *mut LAYER_CONTEXT =
            &raw mut *((*svc).layer_context).offset(prev_layer as isize) as *mut LAYER_CONTEXT;
        let prev_layer_framerate: f64 = (*cpi).framerate / (*lcprev).framerate_factor as f64;
        let prev_layer_target_bandwidth: i64 = (*lcprev).layer_target_bitrate;
        if (*lc).framerate > prev_layer_framerate {
            (*lc).avg_frame_size = round(
                ((*lc).target_bandwidth - prev_layer_target_bandwidth) as f64
                    / ((*lc).framerate - prev_layer_framerate),
            ) as i32;
        } else {
            (*lc).avg_frame_size = round((*lc).target_bandwidth as f64 / (*lc).framerate) as i32;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_check_ref_is_low_spatial_res_super_frame"
)]
pub unsafe extern "C-unwind" fn av1_check_ref_is_low_spatial_res_super_frame(
    cpi: *mut AV1_COMP,
    ref_frame: i32,
) -> bool {
    let svc: *mut SVC = &raw mut (*cpi).svc;
    let rtc_ref: *mut RTC_REF = &raw mut (*(*cpi).ppi).rtc_ref;
    let ref_frame_idx: i32 = (*rtc_ref).ref_idx[(ref_frame - 1) as usize];
    return (*rtc_ref).buffer_time_index[ref_frame_idx as usize] == (*svc).current_superframe
        && (*rtc_ref).buffer_spatial_layer[ref_frame_idx as usize] as i32
            <= (*svc).spatial_layer_id - 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_restore_layer_context"
)]
pub unsafe extern "C-unwind" fn av1_restore_layer_context(cpi: *mut AV1_COMP) {
    let svc: *mut SVC = &raw mut (*cpi).svc;
    let rtc_ref: *mut RTC_REF = &raw mut (*(*cpi).ppi).rtc_ref;
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let lc: *mut LAYER_CONTEXT = get_layer_context(cpi) as *mut LAYER_CONTEXT;
    let old_frame_since_key: i32 = (*cpi).rc.frames_since_key;
    let old_frame_to_key: i32 = (*cpi).rc.frames_to_key;
    let frames_since_scene_change: i32 = (*cpi).rc.frames_since_scene_change;
    let last_encoded_size_keyframe: i32 = (*cpi).rc.last_encoded_size_keyframe;
    let last_target_size_keyframe: i32 = (*cpi).rc.last_target_size_keyframe;
    let max_consec_drop: i32 = (*cpi).rc.max_consec_drop;
    let postencode_drop: i32 = (*cpi).rc.postencode_drop;
    let static_since_last_scene_change: i32 = (*cpi).rc.static_since_last_scene_change;
    (*cpi).rc = (*lc).rc;
    (*(*cpi).ppi).p_rc = (*lc).p_rc;
    (*cpi).oxcf.rc_cfg.target_bandwidth = (*lc).target_bandwidth;
    (*cpi).gf_frame_index = 0 as u8;
    (*cpi).mv_search_params.max_mv_magnitude = (*lc).max_mv_magnitude;
    if (*cpi).mv_search_params.max_mv_magnitude == 0 {
        (*cpi).mv_search_params.max_mv_magnitude = if (*cm).width > (*cm).height {
            (*cm).width
        } else {
            (*cm).height
        };
    }
    (*cpi).rc.frames_since_key = old_frame_since_key;
    (*cpi).rc.frames_to_key = old_frame_to_key;
    (*cpi).rc.frames_since_scene_change = frames_since_scene_change;
    (*cpi).rc.last_encoded_size_keyframe = last_encoded_size_keyframe;
    (*cpi).rc.last_target_size_keyframe = last_target_size_keyframe;
    (*cpi).rc.max_consec_drop = max_consec_drop;
    (*cpi).rc.postencode_drop = postencode_drop;
    (*cpi).rc.static_since_last_scene_change = static_since_last_scene_change;
    if (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
        && (*svc).number_spatial_layers > 1
        && (*svc).temporal_layer_id == 0
    {
        let cr: *mut CYCLIC_REFRESH = (*cpi).cyclic_refresh;
        swap_ptr(
            &raw mut (*cr).map as *mut *mut i8 as *mut core::ffi::c_void,
            &raw mut (*lc).map as *mut *mut i8 as *mut core::ffi::c_void,
        );
        (*cr).sb_index = (*lc).sb_index;
        (*cr).actual_num_seg1_blocks = (*lc).actual_num_seg1_blocks;
        (*cr).actual_num_seg2_blocks = (*lc).actual_num_seg2_blocks;
        (*cr).counter_encode_maxq_scene_change = (*lc).counter_encode_maxq_scene_change;
    }
    (*svc).skip_mvsearch_last = 0;
    (*svc).skip_mvsearch_gf = 0;
    (*svc).skip_mvsearch_altref = 0;
    if (*rtc_ref).set_ref_frame_config != 0
        && (*svc).force_zero_mode_spatial_ref != 0
        && (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0
    {
        if av1_check_ref_is_low_spatial_res_super_frame(cpi, LAST_FRAME as i32) {
            (*svc).skip_mvsearch_last = 1;
        }
        if av1_check_ref_is_low_spatial_res_super_frame(cpi, GOLDEN_FRAME as i32) {
            (*svc).skip_mvsearch_gf = 1;
        }
        if av1_check_ref_is_low_spatial_res_super_frame(cpi, ALTREF_FRAME as i32) {
            (*svc).skip_mvsearch_altref = 1;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_svc_update_buffer_slot_refreshed"
)]
pub unsafe extern "C-unwind" fn av1_svc_update_buffer_slot_refreshed(cpi: *mut AV1_COMP) {
    let svc: *mut SVC = &raw mut (*cpi).svc;
    let rtc_ref: *mut RTC_REF = &raw mut (*(*cpi).ppi).rtc_ref;
    let current_frame: u32 = if (*(*cpi).ppi).use_svc != 0 {
        (*svc).current_superframe
    } else {
        (*cpi).common.current_frame.frame_number
    };
    if (*cpi).common.current_frame.frame_type as i32 == KEY_FRAME as i32 {
        let mut i: u32 = 0 as u32;
        while i < REF_FRAMES as i32 as u32 {
            (*rtc_ref).buffer_time_index[i as usize] = current_frame;
            (*rtc_ref).buffer_spatial_layer[i as usize] = (*svc).spatial_layer_id as u8;
            i = i.wrapping_add(1);
        }
    } else if (*rtc_ref).set_ref_frame_config != 0 {
        let mut i_0: u32 = 0 as u32;
        while i_0 < INTER_REFS_PER_FRAME as i32 as u32 {
            let ref_frame_map_idx: i32 = (*rtc_ref).ref_idx[i_0 as usize];
            if (*rtc_ref).refresh[ref_frame_map_idx as usize] != 0 {
                (*rtc_ref).buffer_time_index[ref_frame_map_idx as usize] = current_frame;
                (*rtc_ref).buffer_spatial_layer[ref_frame_map_idx as usize] =
                    (*svc).spatial_layer_id as u8;
            }
            i_0 = i_0.wrapping_add(1);
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_save_layer_context"
)]
pub unsafe extern "C-unwind" fn av1_save_layer_context(cpi: *mut AV1_COMP) {
    let svc: *mut SVC = &raw mut (*cpi).svc;
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let lc: *mut LAYER_CONTEXT = get_layer_context(cpi);
    (*lc).rc = (*cpi).rc;
    (*lc).p_rc = (*(*cpi).ppi).p_rc;
    (*lc).target_bandwidth = (*cpi).oxcf.rc_cfg.target_bandwidth as i32 as i64;
    (*lc).group_index = (*cpi).gf_frame_index;
    (*lc).max_mv_magnitude = (*cpi).mv_search_params.max_mv_magnitude;
    if (*svc).spatial_layer_id == 0 {
        (*svc).base_framerate = (*cpi).framerate;
    }
    if (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
        && (*cpi).svc.number_spatial_layers > 1
        && (*svc).temporal_layer_id == 0
    {
        let cr: *mut CYCLIC_REFRESH = (*cpi).cyclic_refresh;
        let temp: *mut i8 = (*lc).map as *mut i8;
        (*lc).map = (*cr).map;
        (*cr).map = temp as *mut i8;
        (*lc).sb_index = (*cr).sb_index;
        (*lc).actual_num_seg1_blocks = (*cr).actual_num_seg1_blocks;
        (*lc).actual_num_seg2_blocks = (*cr).actual_num_seg2_blocks;
        (*lc).counter_encode_maxq_scene_change = (*cr).counter_encode_maxq_scene_change;
    }
    if !(*cpi).is_dropped_frame {
        av1_svc_update_buffer_slot_refreshed(cpi);
        let mut i: u32 = 0 as u32;
        while i < REF_FRAMES as i32 as u32 {
            if frame_is_intra_only(cm) != 0 || (*cm).current_frame.refresh_frame_flags & 1 << i != 0
            {
                (*svc).spatial_layer_fb[i as usize] = (*svc).spatial_layer_id;
                (*svc).temporal_layer_fb[i as usize] = (*svc).temporal_layer_id;
            }
            i = i.wrapping_add(1);
        }
    }
    if (*svc).spatial_layer_id == (*svc).number_spatial_layers - 1 {
        (*svc).current_superframe = ((*svc).current_superframe).wrapping_add(1);
        let mut sl: i32 = 0;
        while sl < (*svc).number_spatial_layers {
            (*svc).drop_spatial_layer[sl as usize] = 0 != 0;
            sl += 1;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_svc_primary_ref_frame"
)]
pub unsafe extern "C-unwind" fn av1_svc_primary_ref_frame(cpi: *const AV1_COMP) -> i32 {
    let svc: *const SVC = &(*cpi).svc;
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mut fb_idx: i32 = -1;
    let mut primary_ref_frame: i32 = PRIMARY_REF_NONE;
    if (*cpi).svc.number_spatial_layers > 1 || (*cpi).svc.number_temporal_layers > 1 {
        fb_idx = get_ref_frame_map_idx(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME);
        if (*(*cpi).ppi).rtc_ref.reference[0] == 1
            && (*svc).spatial_layer_fb[fb_idx as usize] == (*svc).spatial_layer_id
            && ((*svc).temporal_layer_fb[fb_idx as usize] < (*svc).temporal_layer_id
                || (*svc).temporal_layer_fb[fb_idx as usize] == 0)
        {
            primary_ref_frame = 0;
        }
    } else if (*(*cpi).ppi).rtc_ref.set_ref_frame_config != 0 {
        let ext_flags: *const ExternalFlags = &(*cpi).ext_flags;
        let flags: i32 = (*ext_flags).ref_frame_flags;
        if flags & AOM_LAST_FLAG as i32 != 0 {
            primary_ref_frame = 0;
        } else if flags & AOM_GOLD_FLAG as i32 != 0 {
            primary_ref_frame = GOLDEN_FRAME as i32 - LAST_FRAME as i32;
        } else if flags & AOM_ALT_FLAG as i32 != 0 {
            primary_ref_frame = ALTREF_FRAME as i32 - LAST_FRAME as i32;
        }
    }
    return primary_ref_frame;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_free_svc_cyclic_refresh"
)]
pub unsafe extern "C-unwind" fn av1_free_svc_cyclic_refresh(cpi: *mut AV1_COMP) {
    let svc: *mut SVC = &raw mut (*cpi).svc;
    if ((*svc).layer_context).is_null() {
        return;
    }
    let mut i: i32 = 0;
    while i < (*svc).num_allocated_layers {
        let lc: *mut LAYER_CONTEXT =
            &raw mut *((*svc).layer_context).offset(i as isize) as *mut LAYER_CONTEXT;
        if !((*lc).map).is_null() {
            aom_free((*lc).map as *mut core::ffi::c_void);
            (*lc).map = 0 as *mut i8;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_svc_reset_temporal_layers"
)]
pub unsafe extern "C-unwind" fn av1_svc_reset_temporal_layers(cpi: *mut AV1_COMP, is_key: i32) {
    let svc: *mut SVC = &raw mut (*cpi).svc;
    let mut lc: *mut LAYER_CONTEXT = 0 as *mut LAYER_CONTEXT;
    let mut sl: i32 = 0;
    while sl < (*svc).number_spatial_layers {
        let mut tl: i32 = 0;
        while tl < (*svc).number_temporal_layers {
            lc = &raw mut *((*cpi).svc.layer_context)
                .offset((sl * (*svc).number_temporal_layers + tl) as isize)
                as *mut LAYER_CONTEXT;
            if is_key != 0 {
                (*lc).frames_from_key_frame = 0;
            }
            tl += 1;
        }
        sl += 1;
    }
    av1_update_temporal_layer_framerate(cpi);
    av1_restore_layer_context(cpi);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_layer_resolution"
)]
pub unsafe extern "C-unwind" fn av1_get_layer_resolution(
    width_org: i32,
    height_org: i32,
    num: i32,
    den: i32,
    width_out: *mut i32,
    height_out: *mut i32,
) {
    let mut w: i32 = 0;
    let mut h: i32 = 0;
    if width_out.is_null() || height_out.is_null() || den == 0 {
        return;
    }
    if den == 1 && num == 1 {
        *width_out = width_org;
        *height_out = height_org;
        return;
    }
    w = width_org * num / den;
    h = height_org * num / den;
    w += w % 2;
    h += h % 2;
    *width_out = w;
    *height_out = h;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_one_pass_cbr_svc_start_layer"
)]
pub unsafe extern "C-unwind" fn av1_one_pass_cbr_svc_start_layer(cpi: *mut AV1_COMP) {
    let svc: *mut SVC = &raw mut (*cpi).svc;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mut lc: *mut LAYER_CONTEXT = 0 as *mut LAYER_CONTEXT;
    let mut width: i32 = 0;
    let mut height: i32 = 0;
    lc = &raw mut *((*svc).layer_context).offset(
        ((*svc).spatial_layer_id * (*svc).number_temporal_layers + (*svc).temporal_layer_id)
            as isize,
    ) as *mut LAYER_CONTEXT;
    (*svc).has_lower_quality_layer = 0;
    if (*cpi).svc.spatial_layer_id > 0 {
        let lc_prev: *const LAYER_CONTEXT = &raw mut *((*svc).layer_context).offset(
            (((*svc).spatial_layer_id - 1) * (*svc).number_temporal_layers
                + (*svc).temporal_layer_id) as isize,
        ) as *mut LAYER_CONTEXT;
        if (*lc_prev).scaling_factor_den == 1 && (*lc_prev).scaling_factor_num == 1 {
            (*svc).has_lower_quality_layer = 1;
        }
    }
    av1_get_layer_resolution(
        (*cpi).oxcf.frm_dim_cfg.width,
        (*cpi).oxcf.frm_dim_cfg.height,
        (*lc).scaling_factor_num,
        (*lc).scaling_factor_den,
        &raw mut width,
        &raw mut height,
    );
    if width * height <= 320 * 240 {
        (*svc).downsample_filter_type[(*svc).spatial_layer_id as usize] = EIGHTTAP_SMOOTH;
    }
    (*cm).width = width;
    (*cm).height = height;
    alloc_mb_mode_info_buffers(cpi);
    av1_update_frame_size(cpi);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_svc_fixed_mode"
)]
pub unsafe extern "C-unwind" fn av1_set_svc_fixed_mode(cpi: *mut AV1_COMP) {
    let svc: *mut SVC = &raw mut (*cpi).svc;
    let rtc_ref: *mut RTC_REF = &raw mut (*(*cpi).ppi).rtc_ref;
    let mut i: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !((*svc).use_flexible_mode == 0) {
        crate::platform::ferrisma_assert_fail(
            b"svc->use_flexible_mode == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/svc_layercontext.c\0" as *const u8
                as *const core::ffi::c_char,
            479 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_set_svc_fixed_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*svc).number_spatial_layers >= 1 && (*svc).number_temporal_layers >= 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"svc->number_spatial_layers >= 1 && svc->number_temporal_layers >= 1\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/svc_layercontext.c\0" as *const u8
                as *const core::ffi::c_char,
            480 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_set_svc_fixed_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*svc).number_spatial_layers > 3 || (*svc).number_temporal_layers > 3 {
        aom_internal_error(
            &raw mut (*(*cpi).ppi).error as *mut aom_internal_error_info,
            AOM_CODEC_INVALID_PARAM,
            b"Invalid number of spatial/temporal layers for fixed SVC mode (max: 3)\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    (*rtc_ref).set_ref_frame_config = 1;
    let superframe_cnt: i32 = (*svc).current_superframe as i32;
    i = 0;
    while i < INTER_REFS_PER_FRAME as i32 {
        (*rtc_ref).reference[i as usize] = 0;
        (*rtc_ref).ref_idx[i as usize] = i;
        i += 1;
    }
    i = 0;
    while i < REF_FRAMES as i32 {
        (*rtc_ref).refresh[i as usize] = 0;
        i += 1;
    }
    (*rtc_ref).reference[SVC_LAST_FRAME as i32 as usize] = 1;
    if (*svc).spatial_layer_id > 0 {
        (*rtc_ref).reference[SVC_GOLDEN_FRAME as i32 as usize] = 1;
    }
    if (*svc).temporal_layer_id == 0 {
        if (*svc).spatial_layer_id == 0 {
            i = 0;
            while i < INTER_REFS_PER_FRAME as i32 {
                (*rtc_ref).ref_idx[i as usize] = 0;
                i += 1;
            }
            (*rtc_ref).refresh[0] = 1;
        } else if (*svc).spatial_layer_id == 1 {
            i = 0;
            while i < INTER_REFS_PER_FRAME as i32 {
                (*rtc_ref).ref_idx[i as usize] = 0;
                i += 1;
            }
            (*rtc_ref).ref_idx[SVC_LAST_FRAME as i32 as usize] = 1;
            (*rtc_ref).refresh[1] = 1;
        } else if (*svc).spatial_layer_id == 2 {
            i = 0;
            while i < INTER_REFS_PER_FRAME as i32 {
                (*rtc_ref).ref_idx[i as usize] = 1;
                i += 1;
            }
            (*rtc_ref).ref_idx[SVC_LAST_FRAME as i32 as usize] = 2;
            (*rtc_ref).refresh[2] = 1;
        }
    } else if (*svc).temporal_layer_id == 2 && (superframe_cnt - 1) % 4 == 0 {
        if (*svc).spatial_layer_id == 0 {
            i = 0;
            while i < INTER_REFS_PER_FRAME as i32 {
                (*rtc_ref).ref_idx[i as usize] = 0;
                i += 1;
            }
            if (*svc).spatial_layer_id < (*svc).number_spatial_layers - 1 {
                (*rtc_ref).ref_idx[SVC_GOLDEN_FRAME as i32 as usize] = 3;
                (*rtc_ref).refresh[3] = 1;
            }
        } else if (*svc).spatial_layer_id == 1 {
            i = 0;
            while i < INTER_REFS_PER_FRAME as i32 {
                (*rtc_ref).ref_idx[i as usize] = 3;
                i += 1;
            }
            (*rtc_ref).ref_idx[SVC_LAST_FRAME as i32 as usize] = 1;
            if (*svc).spatial_layer_id < (*svc).number_spatial_layers - 1 {
                (*rtc_ref).ref_idx[SVC_LAST2_FRAME as i32 as usize] = 4;
                (*rtc_ref).refresh[4] = 1;
            }
        } else if (*svc).spatial_layer_id == 2 {
            i = 0;
            while i < INTER_REFS_PER_FRAME as i32 {
                (*rtc_ref).ref_idx[i as usize] = 4;
                i += 1;
            }
            (*rtc_ref).ref_idx[SVC_LAST_FRAME as i32 as usize] = 2;
        }
    } else if (*svc).temporal_layer_id == 1 {
        if (*svc).spatial_layer_id == 0 {
            i = 0;
            while i < INTER_REFS_PER_FRAME as i32 {
                (*rtc_ref).ref_idx[i as usize] = 0;
                i += 1;
            }
            if (*svc).temporal_layer_id < (*svc).number_temporal_layers - 1
                || (*svc).spatial_layer_id < (*svc).number_spatial_layers - 1
            {
                (*rtc_ref).ref_idx[SVC_GOLDEN_FRAME as i32 as usize] = 5;
                (*rtc_ref).refresh[5] = 1;
            }
        } else if (*svc).spatial_layer_id == 1 {
            i = 0;
            while i < INTER_REFS_PER_FRAME as i32 {
                (*rtc_ref).ref_idx[i as usize] = 5;
                i += 1;
            }
            (*rtc_ref).ref_idx[SVC_LAST_FRAME as i32 as usize] = 1;
            if (*svc).temporal_layer_id < (*svc).number_temporal_layers - 1
                || (*svc).spatial_layer_id < (*svc).number_spatial_layers - 1
            {
                (*rtc_ref).ref_idx[SVC_LAST3_FRAME as i32 as usize] = 6;
                (*rtc_ref).refresh[6] = 1;
            }
        } else if (*svc).spatial_layer_id == 2 {
            i = 0;
            while i < INTER_REFS_PER_FRAME as i32 {
                (*rtc_ref).ref_idx[i as usize] = 6;
                i += 1;
            }
            (*rtc_ref).ref_idx[SVC_LAST_FRAME as i32 as usize] = 2;
            if (*svc).temporal_layer_id < (*svc).number_temporal_layers - 1 {
                (*rtc_ref).ref_idx[SVC_LAST3_FRAME as i32 as usize] = 7;
                (*rtc_ref).refresh[7] = 1;
            }
        }
    } else if (*svc).temporal_layer_id == 2 && (superframe_cnt - 3) % 4 == 0 {
        if (*svc).spatial_layer_id == 0 {
            i = 0;
            while i < INTER_REFS_PER_FRAME as i32 {
                (*rtc_ref).ref_idx[i as usize] = 0;
                i += 1;
            }
            (*rtc_ref).ref_idx[SVC_LAST_FRAME as i32 as usize] = 5;
            if (*svc).spatial_layer_id < (*svc).number_spatial_layers - 1 {
                (*rtc_ref).ref_idx[SVC_GOLDEN_FRAME as i32 as usize] = 3;
                (*rtc_ref).refresh[3] = 1;
            }
        } else if (*svc).spatial_layer_id == 1 {
            i = 0;
            while i < INTER_REFS_PER_FRAME as i32 {
                (*rtc_ref).ref_idx[i as usize] = 0;
                i += 1;
            }
            (*rtc_ref).ref_idx[SVC_LAST_FRAME as i32 as usize] = 6;
            (*rtc_ref).ref_idx[SVC_GOLDEN_FRAME as i32 as usize] = 3;
            if (*svc).spatial_layer_id < (*svc).number_spatial_layers - 1 {
                (*rtc_ref).ref_idx[SVC_LAST2_FRAME as i32 as usize] = 4;
                (*rtc_ref).refresh[4] = 1;
            }
        } else if (*svc).spatial_layer_id == 2 {
            i = 0;
            while i < INTER_REFS_PER_FRAME as i32 {
                (*rtc_ref).ref_idx[i as usize] = 0;
                i += 1;
            }
            (*rtc_ref).ref_idx[SVC_LAST_FRAME as i32 as usize] = 7;
            (*rtc_ref).ref_idx[SVC_GOLDEN_FRAME as i32 as usize] = 4;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_svc_check_reset_layer_rc_flag"
)]
pub unsafe extern "C-unwind" fn av1_svc_check_reset_layer_rc_flag(cpi: *mut AV1_COMP) {
    let svc: *mut SVC = &raw mut (*cpi).svc;
    let mut sl: i32 = 0;
    while sl < (*svc).number_spatial_layers {
        let mut layer: i32 =
            sl * (*svc).number_temporal_layers + ((*svc).number_temporal_layers - 1);
        let mut lc: *mut LAYER_CONTEXT =
            &raw mut *((*svc).layer_context).offset(layer as isize) as *mut LAYER_CONTEXT;
        let mut lrc: *mut RATE_CONTROL = &raw mut (*lc).rc;
        let mut avg_frame_bandwidth: i32 = (*lrc).avg_frame_bandwidth;
        let mut prev_avg_frame_bandwidth: i32 = (*lrc).prev_avg_frame_bandwidth;
        if avg_frame_bandwidth == 0 || prev_avg_frame_bandwidth == 0 {
            layer = sl * (*svc).number_temporal_layers + 0;
            lc = &raw mut *((*svc).layer_context).offset(layer as isize) as *mut LAYER_CONTEXT;
            lrc = &raw mut (*lc).rc;
            avg_frame_bandwidth = (*lrc).avg_frame_bandwidth;
            prev_avg_frame_bandwidth = (*lrc).prev_avg_frame_bandwidth;
        }
        if avg_frame_bandwidth / 3 > prev_avg_frame_bandwidth >> 1
            || avg_frame_bandwidth < prev_avg_frame_bandwidth >> 1
        {
            let mut tl: i32 = 0;
            while tl < (*svc).number_temporal_layers {
                let layer2: i32 = sl * (*svc).number_temporal_layers + tl;
                let lc2: *mut LAYER_CONTEXT =
                    &raw mut *((*svc).layer_context).offset(layer2 as isize) as *mut LAYER_CONTEXT;
                let lrc2: *mut RATE_CONTROL = &raw mut (*lc2).rc;
                let lp_rc2: *mut PRIMARY_RATE_CONTROL = &raw mut (*lc2).p_rc;
                let lp_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*lc2).p_rc;
                (*lrc2).rc_1_frame = 0;
                (*lrc2).rc_2_frame = 0;
                (*lp_rc2).bits_off_target = (*lp_rc).optimal_buffer_level;
                (*lp_rc2).buffer_level = (*lp_rc).optimal_buffer_level;
                tl += 1;
            }
        }
        sl += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_svc_set_last_source"
)]
pub unsafe extern "C-unwind" fn av1_svc_set_last_source(
    cpi: *mut AV1_COMP,
    frame_input: *mut EncodeFrameInput,
    prev_source: *mut YV12_BUFFER_CONFIG,
) {
    (*frame_input).last_source = if !prev_source.is_null() {
        prev_source
    } else {
        0 as *mut YV12_BUFFER_CONFIG
    };
    if (*cpi).svc.source_last_TL0.buffer_alloc_sz == 0 as usize {
        return;
    }
    if (*(*cpi).ppi).use_svc == 0
        && (*cpi).rc.prev_frame_is_dropped != 0
        && (*cpi).rc.frame_number_encoded > 0 as u32
    {
        (*frame_input).last_source = &raw mut (*cpi).svc.source_last_TL0;
    } else {
        let rtc_ref: *mut RTC_REF = &raw mut (*(*cpi).ppi).rtc_ref;
        if (*cpi).svc.spatial_layer_id == 0 {
            if (*cpi).svc.current_superframe > 0 as u32 {
                let buffslot_last: i32 = (*rtc_ref).ref_idx[0];
                let layer: i32 = 0 * (*cpi).svc.number_temporal_layers + 0;
                let lc: *mut LAYER_CONTEXT = &raw mut *((*cpi).svc.layer_context)
                    .offset(layer as isize)
                    as *mut LAYER_CONTEXT;
                let lrc: *mut RATE_CONTROL = &raw mut (*lc).rc;
                if (*lrc).prev_frame_is_dropped != 0
                    || (*rtc_ref).buffer_time_index[buffslot_last as usize]
                        < ((*cpi).svc.current_superframe).wrapping_sub(1 as u32)
                {
                    (*frame_input).last_source = &raw mut (*cpi).svc.source_last_TL0;
                }
            }
        } else if (*cpi).svc.spatial_layer_id > 0 {
            if (*cpi).svc.current_superframe > 0 as u32 {
                (*frame_input).last_source = &raw mut (*cpi).svc.source_last_TL0;
            } else {
                (*frame_input).last_source = 0 as *mut YV12_BUFFER_CONFIG;
            }
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_svc_get_min_ref_dist"
)]
pub unsafe extern "C-unwind" fn av1_svc_get_min_ref_dist(cpi: *const AV1_COMP) -> i32 {
    let rtc_ref: *mut RTC_REF = &raw mut (*(*cpi).ppi).rtc_ref;
    let mut min_dist: i32 = i32::MAX;
    let current_frame_num: u32 = if (*(*cpi).ppi).use_svc != 0 {
        (*cpi).svc.current_superframe
    } else {
        (*cpi).common.current_frame.frame_number
    };
    let mut i: u32 = 0 as u32;
    while i < INTER_REFS_PER_FRAME as i32 as u32 {
        if (*rtc_ref).reference[i as usize] != 0 {
            let ref_frame_map_idx: i32 = (*rtc_ref).ref_idx[i as usize];
            let dist: i32 = (1 as u32)
                .wrapping_add(current_frame_num)
                .wrapping_sub((*rtc_ref).buffer_time_index[ref_frame_map_idx as usize])
                as i32;
            if dist < min_dist {
                min_dist = dist;
            }
        }
        i = i.wrapping_add(1);
    }
    return min_dist;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_svc_set_reference_was_previous"
)]
pub unsafe extern "C-unwind" fn av1_svc_set_reference_was_previous(cpi: *mut AV1_COMP) {
    let rtc_ref: *mut RTC_REF = &raw mut (*(*cpi).ppi).rtc_ref;
    let current_frame: u32 = if (*(*cpi).ppi).use_svc != 0 {
        (*cpi).svc.current_superframe
    } else {
        (*cpi).common.current_frame.frame_number
    };
    (*rtc_ref).reference_was_previous_frame = 1 != 0;
    if current_frame > 0 as u32 {
        (*rtc_ref).reference_was_previous_frame = 0 != 0;
        let mut i: u32 = 0 as u32;
        while i < INTER_REFS_PER_FRAME as i32 as u32 {
            if (*rtc_ref).reference[i as usize] != 0 {
                let ref_frame_map_idx: i32 = (*rtc_ref).ref_idx[i as usize];
                if (*rtc_ref).buffer_time_index[ref_frame_map_idx as usize]
                    == current_frame.wrapping_sub(1 as u32)
                {
                    (*rtc_ref).reference_was_previous_frame = 1 != 0;
                }
            }
            i = i.wrapping_add(1);
        }
    }
}
