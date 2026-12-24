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

// Ported from upstream/aom/av1/encoder/encode_strategy.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::grain_table::aom_film_grain_table_lookup;
use crate::aom_mem::aom_mem::{aom_free, aom_malloc};
use crate::aom_scale::generic::yv12config::{
    aom_copy_metadata_to_frame_buffer, aom_realloc_frame_buffer,
};
use crate::aom_scale::generic::yv12extend::{
    aom_extend_frame_borders_c, aom_yv12_copy_u_c, aom_yv12_copy_v_c, aom_yv12_copy_y_c,
};
use crate::av1::common::alloccommon::av1_alloc_context_buffers;
use crate::av1::common::entropymode::av1_setup_past_independence;
use crate::av1::common::resize::av1_realloc_and_scale_if_required;
use crate::av1::encoder::aq_cyclicrefresh::av1_cyclic_refresh_update_parameters;
use crate::av1::encoder::encoder::{
    av1_apply_encoding_flags, av1_encode, av1_new_framerate, av1_set_frame_size,
    av1_set_mv_search_params, av1_set_screen_content_options,
};
use crate::av1::encoder::firstpass::av1_end_first_pass;
use crate::av1::encoder::gop_structure::av1_gop_is_second_arf;
use crate::av1::encoder::lookahead::{
    av1_lookahead_depth, av1_lookahead_peek, av1_lookahead_pop_sz,
};
use crate::av1::encoder::pass2_strategy::av1_get_second_pass_params;
use crate::av1::encoder::ratectrl::{
    av1_calc_iframe_target_size_one_pass_cbr, av1_calc_pframe_target_size_one_pass_cbr,
    av1_get_one_pass_rt_params, av1_rc_pick_q_and_bounds, av1_rc_set_frame_target,
    av1_set_rtc_reference_structure_one_layer,
};
use crate::av1::encoder::svc_layercontext::{av1_svc_primary_ref_frame, av1_svc_set_last_source};
use crate::av1::encoder::temporal_filter::{
    av1_check_show_filtered_frame, av1_estimate_noise_level, av1_is_temporal_filter_on,
    av1_temporal_filter, av1_tf_info_get_filtered_buf,
};
use crate::av1::encoder::tpl_model::{
    av1_init_tpl_stats, av1_setup_tpl_buffers, av1_tpl_preload_rc_estimate, av1_tpl_setup_stats,
};
use crate::av1::encoder::types::*;
use crate::platform::libm::qsort;
use crate::types::*;
use libc::{abs, memcpy, memset};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RefBufMapData {
    pub map_idx: i32,
    pub disp_order: i32,
    pub pyr_level: i32,
    pub used: i32,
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
unsafe extern "C-unwind" fn frame_is_sframe(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == S_FRAME as i32) as i32;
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
#[inline]
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_use_tpl_for_extrc(ext_rc: *const AOM_EXT_RATECTRL) -> bool {
    return (*ext_rc).ready != 0 && ((*ext_rc).funcs.send_tpl_gop_stats).is_some();
}
#[inline]
unsafe extern "C-unwind" fn is_lossless_requested(rc_cfg: *const RateControlCfg) -> i32 {
    return ((*rc_cfg).best_allowed_q == 0 && (*rc_cfg).worst_allowed_q == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn init_ref_map_pair(
    cpi: *mut AV1_COMP,
    ref_frame_map_pairs: *mut RefFrameMapPair,
) {
    if (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize] as i32 == KF_UPDATE as i32
    {
        memset(
            ref_frame_map_pairs as *mut core::ffi::c_void,
            -1,
            (::core::mem::size_of::<RefFrameMapPair>() as usize)
                .wrapping_mul(REF_FRAMES as i32 as usize),
        );
        return;
    }
    memset(
        ref_frame_map_pairs as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<RefFrameMapPair>() as usize)
            .wrapping_mul(REF_FRAMES as i32 as usize),
    );
    let mut map_idx: i32 = 0;
    while map_idx < REF_FRAMES as i32 {
        let buf: *const RefCntBuffer = (*cpi).common.ref_frame_map[map_idx as usize];
        if !((*ref_frame_map_pairs.offset(map_idx as isize)).disp_order == -1) {
            if buf.is_null() {
                (*ref_frame_map_pairs.offset(map_idx as isize)).disp_order = -1;
                (*ref_frame_map_pairs.offset(map_idx as isize)).pyr_level = -1;
            } else {
                if (*buf).ref_count > 1 {
                    let mut idx2: i32 = map_idx + 1;
                    while idx2 < REF_FRAMES as i32 {
                        let buf2: *const RefCntBuffer = (*cpi).common.ref_frame_map[idx2 as usize];
                        if buf2 == buf {
                            (*ref_frame_map_pairs.offset(idx2 as isize)).disp_order = -1;
                            (*ref_frame_map_pairs.offset(idx2 as isize)).pyr_level = -1;
                        }
                        idx2 += 1;
                    }
                }
                (*ref_frame_map_pairs.offset(map_idx as isize)).disp_order =
                    (*buf).display_order_hint as i32;
                (*ref_frame_map_pairs.offset(map_idx as isize)).pyr_level =
                    (*buf).pyramid_level as i32;
            }
        }
        map_idx += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn ticks_to_timebase_units(
    timestamp_ratio: *const aom_rational64_t,
    n: i64,
) -> i64 {
    let mut round: i64 = (*timestamp_ratio).num / 2 as i64;
    if round > 0 as i64 {
        round -= 1;
    }
    return (n * (*timestamp_ratio).den as i64 + round) / (*timestamp_ratio).num;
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
unsafe extern "C-unwind" fn has_no_stats_stage(cpi: *const AV1_COMP) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !((*(*cpi).ppi).lap_enabled != 0
            || (*cpi).compressor_stage as i32 == ENCODE_STAGE as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(!cpi->ppi->lap_enabled, cpi->compressor_stage == ENCODE_STAGE)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8 as *const core::ffi::c_char,
            4176 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"has_no_stats_stage\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
        && ((*(*cpi).ppi).lap_enabled == 0 || (*cpi).oxcf.mode as i32 == REALTIME as i32))
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_one_pass_rt_lag_params(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
        && (*cpi).oxcf.gf_cfg.lag_in_frames > 0
        && (*cpi).oxcf.mode as i32 == REALTIME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_one_pass_rt_params(cpi: *const AV1_COMP) -> i32 {
    return (has_no_stats_stage(cpi) != 0
        && (*cpi).oxcf.gf_cfg.lag_in_frames == 0
        && ((*cpi).oxcf.mode as i32 == REALTIME as i32 || (*cpi).svc.number_spatial_layers > 1))
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn use_rtc_reference_structure_one_layer(cpi: *const AV1_COMP) -> i32 {
    return (is_one_pass_rt_params(cpi) != 0
        && (*(*cpi).ppi).number_spatial_layers == 1 as u32
        && (*(*cpi).ppi).number_temporal_layers == 1 as u32
        && (*(*cpi).ppi).rtc_ref.set_ref_frame_config == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn encode_show_existing_frame(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).show_existing_frame != 0
        && (!(*cm).features.error_resilient_mode
            || (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32)) as i32;
}
static ref_frame_priority_order: [MV_REFERENCE_FRAME; 7] = [
    LAST_FRAME as i32 as MV_REFERENCE_FRAME,
    ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
    GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
    ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
    LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
];
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_flags(
    sf: *const SPEED_FEATURES,
    use_one_pass_rt_params: i32,
    ref_frames: *mut *const YV12_BUFFER_CONFIG,
    ext_ref_frame_flags: i32,
) -> i32 {
    let mut flags: i32 = ext_ref_frame_flags;
    let mut i: i32 = 1;
    while i < INTER_REFS_PER_FRAME as i32 {
        let this_ref: *const YV12_BUFFER_CONFIG = *ref_frames.offset(i as isize);
        let index: i32 = if use_one_pass_rt_params != 0
            && ref_frame_priority_order[i as usize] as i32 == GOLDEN_FRAME as i32
        {
            1 + (*sf).rt_sf.use_nonrd_altref_frame
        } else {
            i
        };
        let mut j: i32 = 0;
        while j < index {
            if this_ref == *ref_frames.offset(j as isize)
                && flags & 1 << ref_frame_priority_order[j as usize] as i32 - 1 != 0
            {
                flags &= !(1 << ref_frame_priority_order[i as usize] as i32 - 1);
                break;
            } else {
                j += 1;
            }
        }
        i += 1;
    }
    return flags;
}
#[inline]
unsafe extern "C-unwind" fn get_frame_update_type(
    gf_group: *const GF_GROUP,
    gf_frame_index: i32,
) -> FRAME_UPDATE_TYPE {
    return (*gf_group).update_type[gf_frame_index as usize];
}
#[inline]
unsafe extern "C-unwind" fn is_psnr_calc_enabled(cpi: *const AV1_COMP) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    return ((*(*cpi).ppi).b_calculate_psnr != 0
        && is_stat_generation_stage(cpi) == 0
        && (*cm).show_frame != 0
        && !(*cpi).is_dropped_frame) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_frame_droppable(
    rtc_ref: *const RTC_REF,
    ext_refresh_frame_flags: *const ExtRefreshFrameFlagsInfo,
) -> i32 {
    if (*rtc_ref).set_ref_frame_config != 0 {
        return (*rtc_ref).non_reference_frame;
    } else if (*ext_refresh_frame_flags).update_pending {
        return !((*ext_refresh_frame_flags).alt_ref_frame as i32 != 0
            || (*ext_refresh_frame_flags).alt2_ref_frame as i32 != 0
            || (*ext_refresh_frame_flags).bwd_ref_frame as i32 != 0
            || (*ext_refresh_frame_flags).golden_frame as i32 != 0
            || (*ext_refresh_frame_flags).last_frame as i32 != 0) as i32;
    } else {
        return 0;
    };
}
#[inline]
unsafe extern "C-unwind" fn get_current_frame_ref_type(cpi: *const AV1_COMP) -> i32 {
    match (*(*cpi).ppi).gf_group.layer_depth[(*cpi).gf_frame_index as usize] {
        0 => return 0,
        1 => return 1,
        MAX_ARF_LAYERS | 7 => return 4,
        _ => return 7,
    };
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
#[inline]
unsafe extern "C-unwind" fn set_refresh_frame_flags(
    refresh_frame: *mut RefreshFrameInfo,
    refresh_gf: bool,
    refresh_bwdref: bool,
    refresh_arf: bool,
) {
    (*refresh_frame).golden_frame = refresh_gf;
    (*refresh_frame).bwd_ref_frame = refresh_bwdref;
    (*refresh_frame).alt_ref_frame = refresh_arf;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_configure_buffer_updates"
)]
pub unsafe extern "C-unwind" fn av1_configure_buffer_updates(
    cpi: *mut AV1_COMP,
    refresh_frame: *mut RefreshFrameInfo,
    type_0: FRAME_UPDATE_TYPE,
    refbuf_state: REFBUF_STATE,
    force_refresh_all: i32,
) {
    let ext_refresh_frame_flags: *const ExtRefreshFrameFlagsInfo =
        &raw mut (*cpi).ext_flags.refresh_frame;
    (*cpi).rc.is_src_frame_alt_ref = 0;
    match type_0 as i32 {
        0 => {
            set_refresh_frame_flags(refresh_frame, 1 != 0, 1 != 0, 1 != 0);
        }
        1 => {
            set_refresh_frame_flags(refresh_frame, 0 != 0, 0 != 0, 0 != 0);
        }
        2 => {
            set_refresh_frame_flags(refresh_frame, 1 != 0, 0 != 0, 0 != 0);
        }
        4 => {
            if refbuf_state as i32 == REFBUF_RESET as i32 {
                set_refresh_frame_flags(refresh_frame, 1 != 0, 1 != 0, 1 != 0);
            } else {
                set_refresh_frame_flags(refresh_frame, 1 != 0, 0 != 0, 0 != 0);
            }
            (*cpi).rc.is_src_frame_alt_ref = 1;
        }
        3 => {
            if refbuf_state as i32 == REFBUF_RESET as i32 {
                set_refresh_frame_flags(refresh_frame, 1 != 0, 1 != 0, 1 != 0);
            } else {
                set_refresh_frame_flags(refresh_frame, 0 != 0, 0 != 0, 1 != 0);
            }
        }
        5 => {
            set_refresh_frame_flags(refresh_frame, 0 != 0, 0 != 0, 0 != 0);
            (*cpi).rc.is_src_frame_alt_ref = 1;
        }
        6 => {
            set_refresh_frame_flags(refresh_frame, 0 != 0, 1 != 0, 0 != 0);
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encode_strategy.c\0" as *const u8
                        as *const core::ffi::c_char,
                    106 as u32,
                    (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                        *b"av1_configure_buffer_updates\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    if (*ext_refresh_frame_flags).update_pending as i32 != 0 && is_stat_generation_stage(cpi) == 0 {
        set_refresh_frame_flags(
            refresh_frame,
            (*ext_refresh_frame_flags).golden_frame,
            (*ext_refresh_frame_flags).bwd_ref_frame,
            (*ext_refresh_frame_flags).alt_ref_frame,
        );
        let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
        if (*ext_refresh_frame_flags).golden_frame {
            (*gf_group).update_type[(*cpi).gf_frame_index as usize] =
                GF_UPDATE as i32 as FRAME_UPDATE_TYPE;
        }
        if (*ext_refresh_frame_flags).alt_ref_frame {
            (*gf_group).update_type[(*cpi).gf_frame_index as usize] =
                ARF_UPDATE as i32 as FRAME_UPDATE_TYPE;
        }
        if (*ext_refresh_frame_flags).bwd_ref_frame {
            (*gf_group).update_type[(*cpi).gf_frame_index as usize] =
                INTNL_ARF_UPDATE as i32 as FRAME_UPDATE_TYPE;
        }
    }
    if force_refresh_all != 0 {
        set_refresh_frame_flags(refresh_frame, 1 != 0, 1 != 0, 1 != 0);
    }
}
unsafe extern "C-unwind" fn set_additional_frame_flags(
    cm: *const AV1_COMMON,
    frame_flags: *mut u32,
) {
    if frame_is_intra_only(cm) != 0 {
        *frame_flags |= FRAMEFLAGS_INTRAONLY as i32 as u32;
    }
    if frame_is_sframe(cm) != 0 {
        *frame_flags |= FRAMEFLAGS_SWITCH as i32 as u32;
    }
    if (*cm).features.error_resilient_mode {
        *frame_flags |= FRAMEFLAGS_ERROR_RESILIENT as i32 as u32;
    }
}
unsafe extern "C-unwind" fn set_ext_overrides(
    cm: *mut AV1_COMMON,
    frame_params: *mut EncodeFrameParams,
    ext_flags: *mut ExternalFlags,
) {
    if (*ext_flags).use_s_frame {
        (*frame_params).frame_type = S_FRAME as i32 as FRAME_TYPE;
    }
    if (*ext_flags).refresh_frame_context_pending {
        (*cm).features.refresh_frame_context =
            (*ext_flags).refresh_frame_context as REFRESH_FRAME_CONTEXT_MODE;
        (*ext_flags).refresh_frame_context_pending = 0 != 0;
    }
    (*cm).features.allow_ref_frame_mvs = (*ext_flags).use_ref_frame_mvs;
    (*frame_params).error_resilient_mode = (*ext_flags).use_error_resilient as i32;
    (*frame_params).error_resilient_mode &=
        ((*frame_params).frame_type as i32 != KEY_FRAME as i32) as i32;
    (*frame_params).error_resilient_mode |=
        ((*frame_params).frame_type as i32 == S_FRAME as i32) as i32;
}
unsafe extern "C-unwind" fn choose_primary_ref_frame(
    cpi: *mut AV1_COMP,
    frame_params: *const EncodeFrameParams,
) -> i32 {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let intra_only: i32 = ((*frame_params).frame_type as i32 == KEY_FRAME as i32
        || (*frame_params).frame_type as i32 == INTRA_ONLY_FRAME as i32)
        as i32;
    if intra_only != 0
        || (*frame_params).error_resilient_mode != 0
        || (*cpi).ext_flags.use_primary_ref_none as i32 != 0
    {
        return PRIMARY_REF_NONE;
    }
    if (*cpi).use_ducky_encode != 0 {
        let wanted_fb: i32 = (*(*cpi).ppi).gf_group.primary_ref_idx[(*cpi).gf_frame_index as usize];
        let mut ref_frame: i32 = LAST_FRAME as i32;
        while ref_frame <= ALTREF_FRAME as i32 {
            if get_ref_frame_map_idx(cm, ref_frame as MV_REFERENCE_FRAME) == wanted_fb {
                return ref_frame - LAST_FRAME as i32;
            }
            ref_frame += 1;
        }
        return PRIMARY_REF_NONE;
    }
    if (*cm).tiles.large_scale != 0 {
        return LAST_FRAME as i32 - LAST_FRAME as i32;
    }
    if (*(*cpi).ppi).use_svc != 0 || (*(*cpi).ppi).rtc_ref.set_ref_frame_config != 0 {
        return av1_svc_primary_ref_frame(cpi);
    }
    let current_ref_type: i32 = get_current_frame_ref_type(cpi) as i32;
    let wanted_fb_0: i32 = (*(*cpi).ppi).fb_of_context_type[current_ref_type as usize];
    let mut primary_ref_frame: i32 = PRIMARY_REF_NONE;
    let mut ref_frame_0: i32 = LAST_FRAME as i32;
    while ref_frame_0 <= ALTREF_FRAME as i32 {
        if get_ref_frame_map_idx(cm, ref_frame_0 as MV_REFERENCE_FRAME) == wanted_fb_0 {
            primary_ref_frame = ref_frame_0 - LAST_FRAME as i32;
        }
        ref_frame_0 += 1;
    }
    return primary_ref_frame;
}
unsafe extern "C-unwind" fn adjust_frame_rate(cpi: *mut AV1_COMP, ts_start: i64, ts_end: i64) {
    let time_stamps: *mut TimeStamps = &raw mut (*cpi).time_stamps;
    let mut this_duration: i64 = 0;
    let mut step: i32 = 0;
    if is_one_pass_rt_params(cpi) != 0
        || (*(*cpi).ppi).use_svc != 0
            && (*(*cpi).ppi).rtc_ref.set_ref_frame_config != 0
            && (*cpi).svc.number_spatial_layers > 1
    {
        this_duration = ts_end - ts_start;
        if this_duration > 0 as i64 {
            (*cpi).new_framerate = 10000000.0f64 / this_duration as f64;
            av1_new_framerate(cpi, (*cpi).new_framerate);
            (*time_stamps).prev_ts_start = ts_start;
            (*time_stamps).prev_ts_end = ts_end;
            return;
        }
    }
    if ts_start == (*time_stamps).first_ts_start {
        this_duration = ts_end - ts_start;
        step = 1;
    } else {
        let last_duration: i64 = (*time_stamps).prev_ts_end - (*time_stamps).prev_ts_start;
        this_duration = ts_end - (*time_stamps).prev_ts_end;
        if last_duration != 0 {
            step = ((this_duration - last_duration) * 10 as i64 / last_duration) as i32;
        }
    }
    if this_duration != 0 {
        if step != 0 {
            (*cpi).new_framerate = 10000000.0f64 / this_duration as f64;
            av1_new_framerate(cpi, (*cpi).new_framerate);
        } else {
            let interval: f64 = if ((ts_end - (*time_stamps).first_ts_start) as f64) < 10000000.0f64
            {
                (ts_end - (*time_stamps).first_ts_start) as f64
            } else {
                10000000.0f64
            };
            let mut avg_duration: f64 = 10000000.0f64 / (*cpi).framerate;
            avg_duration *= interval - avg_duration + this_duration as f64;
            avg_duration /= interval;
            (*cpi).new_framerate = 10000000.0f64 / avg_duration;
            let framerate: f64 = if (*(*cpi).ppi).gf_group.frame_parallel_level
                [(*cpi).gf_frame_index as usize]
                > 0
            {
                (*cpi).framerate
            } else {
                (*cpi).new_framerate
            };
            av1_new_framerate(cpi, framerate);
        }
    }
    (*time_stamps).prev_ts_start = ts_start;
    (*time_stamps).prev_ts_end = ts_end;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_is_forced_keyframe_pending"
)]
pub unsafe extern "C-unwind" fn is_forced_keyframe_pending(
    lookahead: *mut lookahead_ctx,
    up_to_index: i32,
    compressor_stage: COMPRESSOR_STAGE,
) -> i32 {
    let mut i: i32 = 0;
    while i <= up_to_index {
        let e: *const lookahead_entry = av1_lookahead_peek(lookahead, i, compressor_stage);
        if e.is_null() {
            return -1;
        } else if (*e).flags == AOM_EFLAG_FORCE_KF as aom_enc_frame_flags_t {
            return i;
        } else {
            i += 1;
        }
    }
    return -1;
}
unsafe extern "C-unwind" fn choose_frame_source(
    cpi: *mut AV1_COMP,
    flush: *mut i32,
    pop_lookahead: *mut i32,
    last_source: *mut *mut lookahead_entry,
    show_frame: *mut i32,
) -> *mut lookahead_entry {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let mut source: *mut lookahead_entry = 0 as *mut lookahead_entry;
    let mut src_index: i32 = (*gf_group).arf_src_offset[(*cpi).gf_frame_index as usize] as i32;
    if src_index != 0
        && is_forced_keyframe_pending((*(*cpi).ppi).lookahead, src_index, (*cpi).compressor_stage)
            != -1
        && (*cpi).oxcf.rc_cfg.mode as u32 != AOM_Q as i32 as u32
        && is_stat_generation_stage(cpi) == 0
    {
        src_index = 0;
        *flush = 1;
    }
    *pop_lookahead = (src_index == 0) as i32;
    if *pop_lookahead != 0
        && (*cpi).oxcf.kf_cfg.enable_keyframe_filtering > 1
        && (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32 == ARF_UPDATE as i32
        && is_stat_generation_stage(cpi) == 0
        && !((*(*cpi).ppi).lookahead).is_null()
    {
        if (*(*(*cpi).ppi).lookahead).read_ctxs[(*cpi).compressor_stage as usize].sz != 0
            && (*flush != 0
                || (*(*(*cpi).ppi).lookahead).read_ctxs[(*cpi).compressor_stage as usize].sz
                    == (*(*(*cpi).ppi).lookahead).read_ctxs[(*cpi).compressor_stage as usize]
                        .pop_sz)
        {
            *pop_lookahead = 0;
        }
    }
    if is_stat_generation_stage(cpi) != 0 {
        *pop_lookahead = 1;
        src_index = 0;
    }
    *show_frame = *pop_lookahead;
    if (*gf_group).src_offset[(*cpi).gf_frame_index as usize] != 0
        && is_stat_generation_stage(cpi) == 0
    {
        src_index = (*gf_group).src_offset[(*cpi).gf_frame_index as usize];
    }
    if *show_frame != 0 {
        if (*cm).current_frame.frame_number > 0 as u32 {
            *last_source = av1_lookahead_peek(
                (*(*cpi).ppi).lookahead,
                src_index - 1,
                (*cpi).compressor_stage,
            );
        }
        source = av1_lookahead_peek((*(*cpi).ppi).lookahead, src_index, (*cpi).compressor_stage);
    } else {
        source = av1_lookahead_peek((*(*cpi).ppi).lookahead, src_index, (*cpi).compressor_stage);
        if !source.is_null() {
            (*cm).showable_frame = 1;
        }
    }
    return source;
}
unsafe extern "C-unwind" fn allow_show_existing(cpi: *const AV1_COMP, frame_flags: u32) -> i32 {
    if (*cpi).common.current_frame.frame_number == 0 as u32 {
        return 0;
    }
    let lookahead_src: *const lookahead_entry =
        av1_lookahead_peek((*(*cpi).ppi).lookahead, 0, (*cpi).compressor_stage);
    if lookahead_src.is_null() {
        return 1;
    }
    let is_error_resilient: i32 = ((*cpi).oxcf.tool_cfg.error_resilient_mode as i32 != 0
        || (*lookahead_src).flags & AOM_EFLAG_ERROR_RESILIENT as aom_enc_frame_flags_t != 0)
        as i32;
    let is_s_frame: i32 = ((*cpi).oxcf.kf_cfg.enable_sframe as i32 != 0
        || (*lookahead_src).flags & AOM_EFLAG_SET_S_FRAME as aom_enc_frame_flags_t != 0)
        as i32;
    let is_key_frame: i32 =
        ((*cpi).rc.frames_to_key == 0 || frame_flags & FRAMEFLAGS_KEY as i32 as u32 != 0) as i32;
    return (!(is_error_resilient != 0 || is_s_frame != 0) || is_key_frame != 0) as i32;
}
unsafe extern "C-unwind" fn update_frame_flags(
    cm: *const AV1_COMMON,
    refresh_frame: *const RefreshFrameInfo,
    frame_flags: *mut u32,
) {
    if encode_show_existing_frame(cm) != 0 {
        *frame_flags &= !(FRAMEFLAGS_GOLDEN as i32 as u32) as u32;
        *frame_flags &= !(FRAMEFLAGS_BWDREF as i32 as u32) as u32;
        *frame_flags &= !(FRAMEFLAGS_ALTREF as i32 as u32) as u32;
        *frame_flags &= !(FRAMEFLAGS_KEY as i32 as u32) as u32;
        return;
    }
    if (*refresh_frame).golden_frame {
        *frame_flags |= FRAMEFLAGS_GOLDEN as i32 as u32;
    } else {
        *frame_flags &= !(FRAMEFLAGS_GOLDEN as i32 as u32) as u32;
    }
    if (*refresh_frame).alt_ref_frame {
        *frame_flags |= FRAMEFLAGS_ALTREF as i32 as u32;
    } else {
        *frame_flags &= !(FRAMEFLAGS_ALTREF as i32 as u32) as u32;
    }
    if (*refresh_frame).bwd_ref_frame {
        *frame_flags |= FRAMEFLAGS_BWDREF as i32 as u32;
    } else {
        *frame_flags &= !(FRAMEFLAGS_BWDREF as i32 as u32) as u32;
    }
    if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32 {
        *frame_flags |= FRAMEFLAGS_KEY as i32 as u32;
    } else {
        *frame_flags &= !(FRAMEFLAGS_KEY as i32 as u32) as u32;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_refresh_ref_frame_map"
)]
pub extern "C-unwind" fn av1_get_refresh_ref_frame_map(refresh_frame_flags: i32) -> i32 {
    let mut ref_map_index: i32 = 0;
    ref_map_index = 0;
    while ref_map_index < REF_FRAMES as i32 {
        if refresh_frame_flags >> ref_map_index & 1 != 0 {
            break;
        }
        ref_map_index += 1;
    }
    if ref_map_index == REF_FRAMES as i32 {
        ref_map_index = INVALID_IDX;
    }
    return ref_map_index;
}
unsafe extern "C-unwind" fn get_free_ref_map_index(ref_map_pairs: *mut RefFrameMapPair) -> i32 {
    let mut idx: i32 = 0;
    while idx < REF_FRAMES as i32 {
        if (*ref_map_pairs.offset(idx as isize)).disp_order == -1 {
            return idx;
        }
        idx += 1;
    }
    return INVALID_IDX;
}
unsafe extern "C-unwind" fn get_refresh_idx(
    ref_frame_map_pairs: *mut RefFrameMapPair,
    update_arf: i32,
    gf_group: *mut GF_GROUP,
    gf_index: i32,
    enable_refresh_skip: i32,
    cur_frame_disp: i32,
) -> i32 {
    let mut arf_count: i32 = 0;
    let mut oldest_arf_order: i32 = i32::MAX;
    let mut oldest_arf_idx: i32 = -1;
    let mut oldest_frame_order: i32 = i32::MAX;
    let mut oldest_idx: i32 = -1;
    let mut current_block_10: u64;
    let mut map_idx: i32 = 0;
    while map_idx < REF_FRAMES as i32 {
        let ref_pair: RefFrameMapPair = *ref_frame_map_pairs.offset(map_idx as isize);
        if !(ref_pair.disp_order == -1) {
            let frame_order: i32 = ref_pair.disp_order;
            let reference_frame_level: i32 = ref_pair.pyr_level;
            if !(frame_order > cur_frame_disp - 3) {
                if enable_refresh_skip != 0 {
                    let mut skip_frame: i32 = 0;
                    let mut i: i32 = 0;
                    while i < REF_FRAMES as i32 {
                        let frame_to_skip: i32 =
                            (*gf_group).skip_frame_refresh[gf_index as usize][i as usize];
                        if frame_to_skip == INVALID_IDX {
                            break;
                        }
                        if frame_order == frame_to_skip {
                            skip_frame = 1;
                            break;
                        } else {
                            i += 1;
                        }
                    }
                    if skip_frame != 0 {
                        current_block_10 = 0;
                    } else {
                        current_block_10 = 1;
                    }
                } else {
                    current_block_10 = 1;
                }
                match current_block_10 {
                    0 => {}
                    _ => {
                        if reference_frame_level == 1 {
                            if frame_order < oldest_arf_order {
                                oldest_arf_order = frame_order;
                                oldest_arf_idx = map_idx;
                            }
                            arf_count += 1;
                        } else if frame_order < oldest_frame_order {
                            oldest_frame_order = frame_order;
                            oldest_idx = map_idx;
                        }
                    }
                }
            }
        }
        map_idx += 1;
    }
    if update_arf != 0 && arf_count > 2 {
        return oldest_arf_idx;
    }
    if oldest_idx >= 0 {
        return oldest_idx;
    }
    if oldest_arf_idx >= 0 {
        return oldest_arf_idx;
    }
    if oldest_idx == -1 {
        if cfg!(debug_assertions) as i32 != 0 && !(arf_count > 2 && enable_refresh_skip != 0) {
            crate::platform::ferrisma_assert_fail(
                b"arf_count > 2 && enable_refresh_skip\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encode_strategy.c\0" as *const u8
                    as *const core::ffi::c_char,
                586 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"get_refresh_idx\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return oldest_arf_idx;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
        crate::platform::ferrisma_assert_fail(
            b"0 && \"No valid refresh index found\"\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encode_strategy.c\0" as *const u8
                as *const core::ffi::c_char,
            589 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"get_refresh_idx\0"))
                .as_ptr(),
        );
    } else {
    };
    return -1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_calc_refresh_idx_for_intnl_arf"
)]
pub unsafe extern "C-unwind" fn av1_calc_refresh_idx_for_intnl_arf(
    cpi: *mut AV1_COMP,
    ref_frame_map_pairs: *mut RefFrameMapPair,
    gf_index: i32,
) -> i32 {
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let free_fb_index: i32 = get_free_ref_map_index(ref_frame_map_pairs);
    if free_fb_index != INVALID_IDX {
        return free_fb_index;
    } else {
        let enable_refresh_skip: i32 = (is_one_pass_rt_params(cpi) == 0) as i32;
        let refresh_idx: i32 = get_refresh_idx(
            ref_frame_map_pairs,
            0,
            gf_group,
            gf_index,
            enable_refresh_skip,
            (*gf_group).display_idx[gf_index as usize],
        );
        return refresh_idx;
    };
}
extern "C-unwind" fn get_new_fb_map_idx_rc(new_fb_map_idx: i32) -> i32 {
    if new_fb_map_idx == INVALID_IDX {
        return 0;
    }
    return 1 << new_fb_map_idx;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_refresh_frame_flags"
)]
pub unsafe extern "C-unwind" fn av1_get_refresh_frame_flags(
    cpi: *const AV1_COMP,
    frame_params: *const EncodeFrameParams,
    frame_update_type: FRAME_UPDATE_TYPE,
    gf_index: i32,
    cur_disp_order: i32,
    ref_frame_map_pairs: *mut RefFrameMapPair,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let ext_refresh_frame_flags: *const ExtRefreshFrameFlagsInfo = &(*cpi).ext_flags.refresh_frame;
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    if (*gf_group).refbuf_state[gf_index as usize] as i32 == REFBUF_RESET as i32 {
        return SELECT_ALL_BUF_SLOTS;
    }
    if (*frame_params).frame_type as i32 == S_FRAME as i32 {
        return SELECT_ALL_BUF_SLOTS;
    }
    if (*frame_params).show_existing_frame != 0 {
        return 0;
    }
    let rtc_ref: *const RTC_REF = &raw mut (*(*cpi).ppi).rtc_ref;
    if is_frame_droppable(rtc_ref, ext_refresh_frame_flags) != 0 {
        return 0;
    }
    if (*cpi).use_ducky_encode != 0
        && (*cpi).ducky_encode_info.frame_info.gop_mode as i32 == DUCKY_ENCODE_GOP_MODE_RCL as i32
    {
        return get_new_fb_map_idx_rc((*gf_group).update_ref_idx[gf_index as usize]);
    }
    if (*cpi).ext_ratectrl.ready != 0
        && (*cpi).ext_ratectrl.funcs.rc_type as u32 & AOM_RC_GOP as i32 as u32 != 0 as u32
        && ((*cpi).ext_ratectrl.funcs.get_gop_decision).is_some()
    {
        return get_new_fb_map_idx_rc((*gf_group).update_ref_idx[gf_index as usize]);
    }
    let mut refresh_mask: i32 = 0;
    if (*ext_refresh_frame_flags).update_pending {
        if (*rtc_ref).set_ref_frame_config != 0 || use_rtc_reference_structure_one_layer(cpi) != 0 {
            let mut i: u32 = 0 as u32;
            while i < INTER_REFS_PER_FRAME as i32 as u32 {
                let ref_frame_map_idx: i32 = (*rtc_ref).ref_idx[i as usize];
                refresh_mask |= (*rtc_ref).refresh[ref_frame_map_idx as usize] << ref_frame_map_idx;
                i = i.wrapping_add(1);
            }
            return refresh_mask;
        }
        let mut ref_frame_map_idx_0: i32 =
            get_ref_frame_map_idx(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME);
        if ref_frame_map_idx_0 != INVALID_IDX {
            refresh_mask |= ((*ext_refresh_frame_flags).last_frame as i32) << ref_frame_map_idx_0;
        }
        ref_frame_map_idx_0 = get_ref_frame_map_idx(cm, EXTREF_FRAME as i32 as MV_REFERENCE_FRAME);
        if ref_frame_map_idx_0 != INVALID_IDX {
            refresh_mask |=
                ((*ext_refresh_frame_flags).bwd_ref_frame as i32) << ref_frame_map_idx_0;
        }
        ref_frame_map_idx_0 = get_ref_frame_map_idx(cm, ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME);
        if ref_frame_map_idx_0 != INVALID_IDX {
            refresh_mask |=
                ((*ext_refresh_frame_flags).alt2_ref_frame as i32) << ref_frame_map_idx_0;
        }
        if frame_update_type as i32 == OVERLAY_UPDATE as i32 {
            ref_frame_map_idx_0 =
                get_ref_frame_map_idx(cm, ALTREF_FRAME as i32 as MV_REFERENCE_FRAME);
            if ref_frame_map_idx_0 != INVALID_IDX {
                refresh_mask |=
                    ((*ext_refresh_frame_flags).golden_frame as i32) << ref_frame_map_idx_0;
            }
        } else {
            ref_frame_map_idx_0 =
                get_ref_frame_map_idx(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME);
            if ref_frame_map_idx_0 != INVALID_IDX {
                refresh_mask |=
                    ((*ext_refresh_frame_flags).golden_frame as i32) << ref_frame_map_idx_0;
            }
            ref_frame_map_idx_0 =
                get_ref_frame_map_idx(cm, ALTREF_FRAME as i32 as MV_REFERENCE_FRAME);
            if ref_frame_map_idx_0 != INVALID_IDX {
                refresh_mask |=
                    ((*ext_refresh_frame_flags).alt_ref_frame as i32) << ref_frame_map_idx_0;
            }
        }
        return refresh_mask;
    }
    let free_fb_index: i32 = get_free_ref_map_index(ref_frame_map_pairs);
    if frame_update_type as i32 == OVERLAY_UPDATE as i32
        || frame_update_type as i32 == INTNL_OVERLAY_UPDATE as i32
    {
        return refresh_mask;
    }
    if free_fb_index != INVALID_IDX {
        refresh_mask = 1 << free_fb_index;
        return refresh_mask;
    }
    let enable_refresh_skip: i32 = (is_one_pass_rt_params(cpi) == 0) as i32;
    let update_arf: i32 = (frame_update_type as i32 == ARF_UPDATE as i32) as i32;
    let refresh_idx: i32 = get_refresh_idx(
        ref_frame_map_pairs,
        update_arf,
        &raw mut (*(*cpi).ppi).gf_group,
        gf_index,
        enable_refresh_skip,
        cur_disp_order,
    ) as i32;
    return 1 << refresh_idx;
}
unsafe extern "C-unwind" fn denoise_and_encode(
    cpi: *mut AV1_COMP,
    dest: *mut u8,
    dest_size: usize,
    frame_input: *mut EncodeFrameInput,
    frame_params: *const EncodeFrameParams,
    frame_size: *mut usize,
) -> i32 {
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let update_type: FRAME_UPDATE_TYPE = get_frame_update_type(
        &raw mut (*(*cpi).ppi).gf_group,
        (*cpi).gf_frame_index as i32,
    );
    let is_second_arf: i32 = av1_gop_is_second_arf(gf_group, (*cpi).gf_frame_index as i32) as i32;
    let mut apply_filtering: i32 = (av1_is_temporal_filter_on(oxcf as *const AV1EncoderConfig) != 0
        && is_stat_generation_stage(cpi) == 0) as i32;
    if update_type as i32 != KF_UPDATE as i32
        && update_type as i32 != ARF_UPDATE as i32
        && is_second_arf == 0
    {
        apply_filtering = 0;
    }
    if apply_filtering != 0 {
        if (*frame_params).frame_type as i32 == KEY_FRAME as i32 {
            let allow_kf_filtering: i32 = ((*oxcf).kf_cfg.enable_keyframe_filtering != 0
                && (*frame_params).show_existing_frame == 0
                && is_lossless_requested(&(*oxcf).rc_cfg) == 0)
                as i32;
            if allow_kf_filtering != 0 {
                let mut y_noise_level: f64 = 0.0f64;
                av1_estimate_noise_level(
                    (*frame_input).source,
                    &raw mut y_noise_level,
                    AOM_PLANE_Y,
                    AOM_PLANE_Y,
                    (*(*cm).seq_params).bit_depth as i32,
                    NOISE_ESTIMATION_EDGE_THRESHOLD,
                );
                apply_filtering = (y_noise_level > 0 as f64) as i32;
            } else {
                apply_filtering = 0;
            }
            if apply_filtering != 0 {
                av1_setup_past_independence(cm as *mut AV1Common);
            }
        } else if is_second_arf != 0 {
            apply_filtering = (*cpi).sf.hl_sf.second_alt_ref_filtering;
        }
    }
    let source_buffer: *mut YV12_BUFFER_CONFIG = (*frame_input).source;
    (*cm).current_frame.frame_type = (*frame_params).frame_type;
    av1_set_frame_size(cpi, (*cm).width, (*cm).height);
    if apply_filtering != 0 {
        let mut show_existing_alt_ref: i32 = 0;
        let mut frame_diff: FRAME_DIFF = FRAME_DIFF { sum: 0, sse: 0 };
        let mut top_index: i32 = 0;
        let mut bottom_index: i32 = 0;
        let q_index: i32 = av1_rc_pick_q_and_bounds(
            cpi as *mut AV1_COMP,
            (*cpi).oxcf.frm_dim_cfg.width,
            (*cpi).oxcf.frm_dim_cfg.height,
            (*cpi).gf_frame_index as i32,
            &raw mut bottom_index,
            &raw mut top_index,
        ) as i32;
        if update_type as i32 == KF_UPDATE as i32 || update_type as i32 == ARF_UPDATE as i32 {
            let tf_buf: *mut YV12_BUFFER_CONFIG = av1_tf_info_get_filtered_buf(
                &raw mut (*(*cpi).ppi).tf_info,
                (*cpi).gf_frame_index as i32,
                &raw mut frame_diff,
            );
            if !tf_buf.is_null() {
                (*frame_input).source = tf_buf;
                show_existing_alt_ref = av1_check_show_filtered_frame(
                    tf_buf,
                    &raw mut frame_diff,
                    q_index,
                    (*(*cm).seq_params).bit_depth,
                    (*cpi).oxcf.algo_cfg.enable_overlay as i32,
                    0,
                );
                if show_existing_alt_ref != 0 {
                    (*cpi).common.showable_frame |= 1;
                } else {
                    (*cpi).common.showable_frame = 0;
                }
            }
            if (*gf_group).frame_type[(*cpi).gf_frame_index as usize] as i32 != KEY_FRAME as i32 {
                (*(*cpi).ppi).show_existing_alt_ref = show_existing_alt_ref;
            }
        }
        if is_second_arf != 0 {
            let ret: i32 = aom_realloc_frame_buffer(
                &raw mut (*(*cpi).ppi).tf_info.tf_buf_second_arf,
                (*oxcf).frm_dim_cfg.width,
                (*oxcf).frm_dim_cfg.height,
                (*(*cm).seq_params).subsampling_x,
                (*(*cm).seq_params).subsampling_y,
                (*(*cm).seq_params).use_highbitdepth as i32,
                (*cpi).oxcf.border_in_pixels,
                (*cm).features.byte_alignment,
                0 as *mut aom_codec_frame_buffer_t,
                None,
                core::ptr::null_mut::<core::ffi::c_void>(),
                (*cpi).alloc_pyramid,
                0,
            );
            if ret != 0 {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate tf_buf_second_arf\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
            let tf_buf_second_arf: *mut YV12_BUFFER_CONFIG =
                &raw mut (*(*cpi).ppi).tf_info.tf_buf_second_arf;
            let arf_src_index: i32 =
                (*gf_group).arf_src_offset[(*cpi).gf_frame_index as usize] as i32;
            av1_temporal_filter(
                cpi as *mut AV1_COMP,
                arf_src_index,
                (*cpi).gf_frame_index as i32,
                &raw mut frame_diff,
                tf_buf_second_arf,
            );
            show_existing_alt_ref = av1_check_show_filtered_frame(
                tf_buf_second_arf,
                &raw mut frame_diff,
                q_index,
                (*(*cm).seq_params).bit_depth,
                1,
                1,
            );
            if show_existing_alt_ref != 0 {
                aom_extend_frame_borders_c(
                    tf_buf_second_arf as *mut yv12_buffer_config,
                    av1_num_planes(cm),
                );
                (*frame_input).source = tf_buf_second_arf;
            }
            (*cpi).common.showable_frame |= 1;
        }
        if !((*source_buffer).metadata).is_null()
            && aom_copy_metadata_to_frame_buffer((*frame_input).source, (*source_buffer).metadata)
                != 0
        {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to copy source metadata to the temporal filtered frame\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    let set_mv_params: i32 = ((*frame_params).frame_type as i32 == KEY_FRAME as i32
        || update_type as i32 == ARF_UPDATE as i32
        || update_type as i32 == GF_UPDATE as i32) as i32;
    (*cm).show_frame = (*frame_params).show_frame;
    if set_mv_params != 0 {
        av1_set_mv_search_params(cpi);
    }
    if (*cpi).gf_frame_index as i32 == 0 && is_stat_generation_stage(cpi) == 0 {
        let mut allow_tpl: i32 = ((*oxcf).gf_cfg.lag_in_frames > 1
            && (*oxcf).algo_cfg.enable_tpl_model as i32 != 0)
            as i32;
        if (*gf_group).size > MAX_TPL_FRAME_IDX + REF_FRAMES as i32 + 1 {
            allow_tpl = 0;
        }
        if (*frame_params).frame_type as i32 != KEY_FRAME as i32 {
            let mut frame_type_allow_tpl: bool =
                update_type as i32 == ARF_UPDATE as i32 || update_type as i32 == GF_UPDATE as i32;
            if av1_use_tpl_for_extrc(&raw mut (*cpi).ext_ratectrl) {
                frame_type_allow_tpl = (frame_type_allow_tpl as i32
                    | (update_type as i32 == LF_UPDATE as i32) as i32)
                    != 0;
            }
            allow_tpl = (allow_tpl != 0
                && (frame_type_allow_tpl as i32 != 0
                    || (*cpi).use_ducky_encode != 0
                        && (*cpi).ducky_encode_info.frame_info.gop_mode as i32
                            == DUCKY_ENCODE_GOP_MODE_RCL as i32)) as i32;
        }
        if allow_tpl != 0 {
            if (*cpi).skip_tpl_setup_stats == 0 {
                av1_tpl_preload_rc_estimate(
                    cpi as *mut AV1_COMP,
                    frame_params as *const EncodeFrameParams,
                );
                av1_tpl_setup_stats(
                    cpi as *mut AV1_COMP,
                    0,
                    frame_params as *const EncodeFrameParams,
                );
            }
        } else {
            av1_init_tpl_stats(&raw mut (*(*cpi).ppi).tpl_data);
        }
    }
    if av1_encode(cpi, dest, dest_size, frame_input, frame_params, frame_size)
        != AOM_CODEC_OK as i32
    {
        return AOM_CODEC_ERROR as i32;
    }
    if apply_filtering != 0 && is_psnr_calc_enabled(cpi) != 0 {
        (*cpi).source = av1_realloc_and_scale_if_required(
            cm,
            source_buffer,
            &raw mut (*cpi).scaled_source,
            (*cm).features.interp_filter,
            0,
            0 != 0,
            1 != 0,
            (*cpi).oxcf.border_in_pixels,
            (*cpi).alloc_pyramid,
        );
        (*cpi).unscaled_source = source_buffer;
    }
    return AOM_CODEC_OK as i32;
}
unsafe extern "C-unwind" fn compare_map_idx_pair_asc(
    a: *const core::ffi::c_void,
    b: *const core::ffi::c_void,
) -> i32 {
    if (*(a as *mut RefBufMapData)).disp_order == (*(b as *mut RefBufMapData)).disp_order {
        return 0;
    } else if (*(a as *const RefBufMapData)).disp_order > (*(b as *const RefBufMapData)).disp_order
    {
        return 1;
    } else {
        return -1;
    };
}
unsafe extern "C-unwind" fn is_in_ref_map(
    map: *mut RefBufMapData,
    disp_order: i32,
    n_frames: i32,
) -> i32 {
    let mut i: i32 = 0;
    while i < n_frames {
        if disp_order == (*map.offset(i as isize)).disp_order {
            return 1;
        }
        i += 1;
    }
    return 0;
}
unsafe extern "C-unwind" fn add_ref_to_slot(
    ref_0: *mut RefBufMapData,
    remapped_ref_idx: *mut i32,
    frame: i32,
) {
    *remapped_ref_idx.offset((frame - LAST_FRAME as i32) as isize) = (*ref_0).map_idx;
    (*ref_0).used = 1;
}
pub const LOW_LEVEL_FRAMES_TR: i32 = 5;
unsafe extern "C-unwind" fn set_unmapped_ref(
    buffer_map: *mut RefBufMapData,
    n_bufs: i32,
    n_min_level_refs: i32,
    min_level: i32,
    cur_frame_disp: i32,
) {
    let mut max_dist: i32 = 0;
    let mut unmapped_idx: i32 = -1;
    if n_bufs <= ALTREF_FRAME as i32 {
        return;
    }
    let mut i: i32 = 0;
    while i < n_bufs {
        if !((*buffer_map.offset(i as isize)).used != 0) {
            if (*buffer_map.offset(i as isize)).pyr_level != min_level
                || n_min_level_refs >= LOW_LEVEL_FRAMES_TR
            {
                let dist: i32 = abs(cur_frame_disp - (*buffer_map.offset(i as isize)).disp_order);
                if dist > max_dist {
                    max_dist = dist;
                    unmapped_idx = i;
                }
            }
        }
        i += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(unmapped_idx >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"unmapped_idx >= 0 && \"Unmapped reference not found\"\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encode_strategy.c\0" as *const u8
                as *const core::ffi::c_char,
            1005 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"set_unmapped_ref\0"))
                .as_ptr(),
        );
    } else {
    };
    (*buffer_map.offset(unmapped_idx as isize)).used = 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_ref_frames")]
pub unsafe extern "C-unwind" fn av1_get_ref_frames(
    ref_frame_map_pairs: *mut RefFrameMapPair,
    cur_frame_disp: i32,
    cpi: *const AV1_COMP,
    gf_index: i32,
    is_parallel_encode: i32,
    remapped_ref_idx: *mut i32,
) {
    let mut buf_map_idx: i32 = 0;
    let mut i: i32 = 0;
    while i < REF_FRAMES as i32 {
        *remapped_ref_idx.offset(i as isize) = INVALID_IDX;
        i += 1;
    }
    if (*(*cpi).ppi).gf_group.use_ext_ref_frame_map[gf_index as usize] != 0 {
        let mut rf: i32 = LAST_FRAME as i32;
        while rf < REF_FRAMES as i32 {
            if (*(*cpi).ppi).gf_group.ref_frame_list[gf_index as usize][rf as usize] as i32
                != INVALID_IDX
            {
                *remapped_ref_idx.offset((rf - LAST_FRAME as i32) as isize) =
                    (*(*cpi).ppi).gf_group.ref_frame_list[gf_index as usize][rf as usize] as i32;
            }
            rf += 1;
        }
        let mut i_0: i32 = 0;
        while i_0 < REF_FRAMES as i32 {
            if *remapped_ref_idx.offset(i_0 as isize) == INVALID_IDX {
                *remapped_ref_idx.offset(i_0 as isize) = 0;
            }
            i_0 += 1;
        }
        return;
    }
    if (*cpi).use_ducky_encode != 0
        && (*cpi).ducky_encode_info.frame_info.gop_mode as i32 == DUCKY_ENCODE_GOP_MODE_RCL as i32
    {
        let mut rf_0: i32 = LAST_FRAME as i32;
        while rf_0 < REF_FRAMES as i32 {
            if (*(*cpi).ppi).gf_group.ref_frame_list[gf_index as usize][rf_0 as usize] as i32
                != INVALID_IDX
            {
                *remapped_ref_idx.offset((rf_0 - LAST_FRAME as i32) as isize) =
                    (*(*cpi).ppi).gf_group.ref_frame_list[gf_index as usize][rf_0 as usize] as i32;
            }
            rf_0 += 1;
        }
        let mut valid_rf_idx: i32 = 0;
        static ref_frame_type_order: [i32; 7] = [
            GOLDEN_FRAME as i32,
            ALTREF_FRAME as i32,
            LAST_FRAME as i32,
            BWDREF_FRAME as i32,
            ALTREF2_FRAME as i32,
            LAST2_FRAME as i32,
            LAST3_FRAME as i32,
        ];
        let mut i_1: i32 = 0;
        while i_1 < REF_FRAMES as i32 - LAST_FRAME as i32 {
            let rf_1: i32 = ref_frame_type_order[i_1 as usize];
            if *remapped_ref_idx.offset((rf_1 - LAST_FRAME as i32) as isize) != INVALID_IDX {
                valid_rf_idx = *remapped_ref_idx.offset((rf_1 - LAST_FRAME as i32) as isize);
                break;
            } else {
                i_1 += 1;
            }
        }
        let mut i_2: i32 = 0;
        while i_2 < REF_FRAMES as i32 {
            if *remapped_ref_idx.offset(i_2 as isize) == INVALID_IDX {
                *remapped_ref_idx.offset(i_2 as isize) = valid_rf_idx;
            }
            i_2 += 1;
        }
        return;
    }
    let mut buffer_map: [RefBufMapData; 8] = [RefBufMapData {
        map_idx: 0,
        disp_order: 0,
        pyr_level: 0,
        used: 0,
    }; 8];
    let mut n_bufs: i32 = 0;
    memset(
        buffer_map.as_mut_ptr() as *mut core::ffi::c_void,
        0,
        (REF_FRAMES as i32 as usize).wrapping_mul(::core::mem::size_of::<RefBufMapData>() as usize),
    );
    let mut min_level: i32 = MAX_ARF_LAYERS;
    let mut max_level: i32 = 0;
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let mut skip_ref_unmapping: i32 = 0;
    let is_one_pass_rt: i32 = is_one_pass_rt_params(cpi);
    let mut map_idx: i32 = 0;
    while map_idx < REF_FRAMES as i32 {
        let ref_pair: RefFrameMapPair = *ref_frame_map_pairs.offset(map_idx as isize);
        if !(ref_pair.disp_order == -1) {
            let frame_order: i32 = ref_pair.disp_order;
            if !(is_in_ref_map(buffer_map.as_mut_ptr(), frame_order, n_bufs) != 0) {
                let reference_frame_level: i32 = ref_pair.pyr_level;
                if reference_frame_level < min_level {
                    min_level = reference_frame_level;
                }
                if reference_frame_level > max_level {
                    max_level = reference_frame_level;
                }
                buffer_map[n_bufs as usize].map_idx = map_idx;
                buffer_map[n_bufs as usize].disp_order = frame_order;
                buffer_map[n_bufs as usize].pyr_level = reference_frame_level;
                buffer_map[n_bufs as usize].used = 0;
                n_bufs += 1;
            }
        }
        map_idx += 1;
    }
    qsort(
        buffer_map.as_mut_ptr() as *mut core::ffi::c_void,
        n_bufs as usize,
        ::core::mem::size_of::<RefBufMapData>() as usize,
        Some(compare_map_idx_pair_asc),
    );
    let mut n_min_level_refs: i32 = 0;
    let mut closest_past_ref: i32 = -1;
    let mut golden_idx: i32 = -1;
    let mut altref_idx: i32 = -1;
    let mut i_3: i32 = n_bufs - 1;
    while i_3 >= 0 {
        if buffer_map[i_3 as usize].pyr_level == min_level {
            n_min_level_refs += 1;
            if buffer_map[i_3 as usize].disp_order < cur_frame_disp
                && golden_idx == -1
                && *remapped_ref_idx.offset((GOLDEN_FRAME as i32 - LAST_FRAME as i32) as isize)
                    == INVALID_IDX
            {
                golden_idx = i_3;
            } else if buffer_map[i_3 as usize].disp_order > cur_frame_disp
                && altref_idx == -1
                && *remapped_ref_idx.offset((ALTREF_FRAME as i32 - LAST_FRAME as i32) as isize)
                    == INVALID_IDX
            {
                altref_idx = i_3;
            }
        } else if buffer_map[i_3 as usize].disp_order == cur_frame_disp {
            add_ref_to_slot(
                &raw mut *buffer_map.as_mut_ptr().offset(i_3 as isize),
                remapped_ref_idx as *mut i32,
                BWDREF_FRAME as i32,
            );
        }
        if is_one_pass_rt == 0
            && (*gf_group).frame_parallel_level[gf_index as usize] == 2
            && (*gf_group).frame_parallel_level[(gf_index - 1) as usize] == 1
            && (*gf_group).update_type[(gf_index - 1) as usize] as i32 == INTNL_ARF_UPDATE as i32
        {
            if cfg!(debug_assertions) as i32 != 0
                && !((*gf_group).update_type[gf_index as usize] as i32 == INTNL_ARF_UPDATE as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"gf_group->update_type[gf_index] == INTNL_ARF_UPDATE\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encode_strategy.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1133 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"av1_get_ref_frames\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0
                && !(is_parallel_encode == 0 || (*cpi).ref_idx_to_skip != -1)
            {
                crate::platform::ferrisma_assert_fail(
                    b"IMPLIES(is_parallel_encode, cpi->ref_idx_to_skip != INVALID_IDX)\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encode_strategy.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1141 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"av1_get_ref_frames\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0
                && !(is_parallel_encode != 0
                    || (*gf_group).skip_frame_as_ref[gf_index as usize] != -1)
            {
                crate::platform::ferrisma_assert_fail(
                    b"IMPLIES(!is_parallel_encode, gf_group->skip_frame_as_ref[gf_index] != INVALID_IDX)\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encode_strategy.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1143 as u32,
                    (::core::mem::transmute::<
                        [u8; 19],
                        [core::ffi::c_char; 19],
                    >(*b"av1_get_ref_frames\0"))
                        .as_ptr(),
                );
            } else {
            };
            buffer_map[i_3 as usize].used = if is_parallel_encode != 0 {
                (buffer_map[i_3 as usize].map_idx == (*cpi).ref_idx_to_skip) as i32
            } else {
                (buffer_map[i_3 as usize].disp_order
                    == (*gf_group).skip_frame_as_ref[gf_index as usize]) as i32
            };
            if buffer_map[i_3 as usize].used != 0 {
                skip_ref_unmapping = 1;
            }
        }
        if buffer_map[i_3 as usize].disp_order < cur_frame_disp && closest_past_ref < 0 {
            closest_past_ref = i_3;
        }
        i_3 -= 1;
    }
    if n_min_level_refs < n_bufs {
        if golden_idx > -1 {
            add_ref_to_slot(
                &raw mut *buffer_map.as_mut_ptr().offset(golden_idx as isize),
                remapped_ref_idx as *mut i32,
                GOLDEN_FRAME as i32,
            );
        }
        if altref_idx > -1 {
            add_ref_to_slot(
                &raw mut *buffer_map.as_mut_ptr().offset(altref_idx as isize),
                remapped_ref_idx as *mut i32,
                ALTREF_FRAME as i32,
            );
        }
    }
    if skip_ref_unmapping == 0 {
        set_unmapped_ref(
            buffer_map.as_mut_ptr(),
            n_bufs,
            n_min_level_refs,
            min_level,
            cur_frame_disp,
        );
    }
    let mut frame: i32 = LAST_FRAME as i32;
    while frame < GOLDEN_FRAME as i32 {
        if !(*remapped_ref_idx.offset((frame - LAST_FRAME as i32) as isize) != INVALID_IDX) {
            let mut next_buf_max: i32 = -1;
            let mut next_disp_order: i32 = i32::MIN;
            buf_map_idx = n_bufs - 1;
            while buf_map_idx >= 0 {
                if buffer_map[buf_map_idx as usize].used == 0
                    && buffer_map[buf_map_idx as usize].disp_order < cur_frame_disp
                    && buffer_map[buf_map_idx as usize].disp_order > next_disp_order
                {
                    next_disp_order = buffer_map[buf_map_idx as usize].disp_order;
                    next_buf_max = buf_map_idx;
                }
                buf_map_idx -= 1;
            }
            buf_map_idx = next_buf_max;
            if buf_map_idx < 0 {
                break;
            }
            if buffer_map[buf_map_idx as usize].used != 0 {
                break;
            }
            add_ref_to_slot(
                &raw mut *buffer_map.as_mut_ptr().offset(buf_map_idx as isize),
                remapped_ref_idx as *mut i32,
                frame,
            );
        }
        frame += 1;
    }
    let mut frame_0: i32 = BWDREF_FRAME as i32;
    while frame_0 < REF_FRAMES as i32 {
        if !(*remapped_ref_idx.offset((frame_0 - LAST_FRAME as i32) as isize) != INVALID_IDX) {
            let mut next_buf_max_0: i32 = -1;
            let mut next_disp_order_0: i32 = i32::MAX;
            buf_map_idx = n_bufs - 1;
            while buf_map_idx >= 0 {
                if buffer_map[buf_map_idx as usize].used == 0
                    && buffer_map[buf_map_idx as usize].disp_order > cur_frame_disp
                    && buffer_map[buf_map_idx as usize].disp_order < next_disp_order_0
                {
                    next_disp_order_0 = buffer_map[buf_map_idx as usize].disp_order;
                    next_buf_max_0 = buf_map_idx;
                }
                buf_map_idx -= 1;
            }
            buf_map_idx = next_buf_max_0;
            if buf_map_idx < 0 {
                break;
            }
            if buffer_map[buf_map_idx as usize].used != 0 {
                break;
            }
            add_ref_to_slot(
                &raw mut *buffer_map.as_mut_ptr().offset(buf_map_idx as isize),
                remapped_ref_idx as *mut i32,
                frame_0,
            );
        }
        frame_0 += 1;
    }
    buf_map_idx = closest_past_ref;
    let mut frame_1: i32 = LAST_FRAME as i32;
    while frame_1 < REF_FRAMES as i32 {
        if !(*remapped_ref_idx.offset((frame_1 - LAST_FRAME as i32) as isize) != INVALID_IDX) {
            while buf_map_idx >= 0 {
                if buffer_map[buf_map_idx as usize].used == 0 {
                    break;
                }
                buf_map_idx -= 1;
            }
            if buf_map_idx < 0 {
                break;
            }
            if buffer_map[buf_map_idx as usize].used != 0 {
                break;
            }
            add_ref_to_slot(
                &raw mut *buffer_map.as_mut_ptr().offset(buf_map_idx as isize),
                remapped_ref_idx as *mut i32,
                frame_1,
            );
        }
        frame_1 += 1;
    }
    buf_map_idx = n_bufs - 1;
    let mut frame_2: i32 = ALTREF_FRAME as i32;
    while frame_2 >= LAST_FRAME as i32 {
        if !(*remapped_ref_idx.offset((frame_2 - LAST_FRAME as i32) as isize) != INVALID_IDX) {
            while buf_map_idx > closest_past_ref {
                if buffer_map[buf_map_idx as usize].used == 0 {
                    break;
                }
                buf_map_idx -= 1;
            }
            if buf_map_idx < 0 {
                break;
            }
            if buffer_map[buf_map_idx as usize].used != 0 {
                break;
            }
            add_ref_to_slot(
                &raw mut *buffer_map.as_mut_ptr().offset(buf_map_idx as isize),
                remapped_ref_idx as *mut i32,
                frame_2,
            );
        }
        frame_2 -= 1;
    }
    let mut i_4: i32 = 0;
    while i_4 < REF_FRAMES as i32 {
        if *remapped_ref_idx.offset(i_4 as isize) == INVALID_IDX {
            *remapped_ref_idx.offset(i_4 as isize) = 0;
        }
        i_4 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_encode_strategy")]
pub unsafe extern "C-unwind" fn av1_encode_strategy(
    cpi: *mut AV1_COMP,
    size: *mut usize,
    dest: *mut u8,
    dest_size: usize,
    frame_flags: *mut u32,
    time_stamp: *mut i64,
    time_end: *mut i64,
    timestamp_ratio: *const aom_rational64_t,
    pop_lookahead: *mut i32,
    mut flush: i32,
) -> i32 {
    let oxcf: *mut AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let ext_flags: *mut ExternalFlags = &raw mut (*cpi).ext_flags;
    let gf_cfg: *mut GFConfig = &raw mut (*oxcf).gf_cfg;
    let mut frame_input: EncodeFrameInput = EncodeFrameInput {
        source: 0 as *mut YV12_BUFFER_CONFIG,
        last_source: 0 as *mut YV12_BUFFER_CONFIG,
        ts_duration: 0,
    };
    let mut frame_params: EncodeFrameParams = EncodeFrameParams {
        error_resilient_mode: 0,
        frame_type: 0,
        primary_ref_frame: 0,
        order_offset: 0,
        show_frame: 0,
        refresh_frame_flags: 0,
        show_existing_frame: 0,
        existing_fb_idx_to_show: 0,
        ref_frame_flags: 0,
        remapped_ref_idx: [0; 8],
        refresh_frame: RefreshFrameInfo {
            golden_frame: false,
            bwd_ref_frame: false,
            alt_ref_frame: false,
        },
        speed: 0,
    };
    let mut frame_size: usize = 0;
    memset(
        &raw mut frame_input as *mut EncodeFrameInput as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<EncodeFrameInput>() as usize,
    );
    memset(
        &raw mut frame_params as *mut EncodeFrameParams as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<EncodeFrameParams>() as usize,
    );
    frame_size = 0 as usize;
    if flush == 0 {
        let srcbuf_size: i32 =
            av1_lookahead_depth((*(*cpi).ppi).lookahead, (*cpi).compressor_stage);
        let pop_size: i32 = av1_lookahead_pop_sz((*(*cpi).ppi).lookahead, (*cpi).compressor_stage);
        if srcbuf_size < pop_size {
            return -1;
        }
    }
    if (av1_lookahead_peek((*(*cpi).ppi).lookahead, 0, (*cpi).compressor_stage)).is_null() {
        if flush != 0
            && (*oxcf).pass as u32 == AOM_RC_FIRST_PASS as i32 as u32
            && (*(*cpi).ppi).twopass.first_pass_done == 0
        {
            av1_end_first_pass(cpi as *mut AV1_COMP);
            (*(*cpi).ppi).twopass.first_pass_done = 1;
        }
        return -1;
    }
    if has_no_stats_stage(cpi) != 0 && is_one_pass_rt_lag_params(cpi) == 0 {
        (*gf_cfg).gf_max_pyr_height = if (*gf_cfg).gf_max_pyr_height < 1 {
            (*gf_cfg).gf_max_pyr_height
        } else {
            1
        };
        (*gf_cfg).gf_min_pyr_height = if (*gf_cfg).gf_min_pyr_height < (*gf_cfg).gf_max_pyr_height {
            (*gf_cfg).gf_min_pyr_height
        } else {
            (*gf_cfg).gf_max_pyr_height
        };
    }
    alloc_mb_mode_info_buffers(cpi);
    (*cpi).cb_delta_rdmult_enabled = 0;
    (*cpi).skip_tpl_setup_stats = 0;
    if (*oxcf).pass as u32 != AOM_RC_FIRST_PASS as i32 as u32 {
        let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
        if ((*tpl_data).tpl_stats_pool[0]).is_null() {
            av1_setup_tpl_buffers(
                (*cpi).ppi as *mut AV1_PRIMARY,
                &raw mut (*cm).mi_params,
                (*oxcf).frm_dim_cfg.width,
                (*oxcf).frm_dim_cfg.height,
                0,
                (*oxcf).gf_cfg.lag_in_frames,
            );
        }
    }
    (*cpi).twopass_frame.this_frame = 0 as *const FIRSTPASS_STATS;
    let use_one_pass_rt_params: i32 = is_one_pass_rt_params(cpi) as i32;
    if use_one_pass_rt_params == 0 && is_stat_generation_stage(cpi) == 0 {
        if (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0 {
            let mut i: i32 = 0;
            while i < RATE_FACTOR_LEVELS as i32 {
                (*cpi).rc.frame_level_rate_correction_factors[i as usize] =
                    (*(*cpi).ppi).p_rc.rate_correction_factors[i as usize];
                i += 1;
            }
        }
        (*cpi).mv_stats = (*(*cpi).ppi).mv_stats;
        av1_get_second_pass_params(cpi as *mut AV1_COMP, &raw mut frame_params, *frame_flags);
    }
    if is_stat_generation_stage(cpi) == 0 {
        if (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32 == OVERLAY_UPDATE as i32
            && (*gf_group).refbuf_state[(*cpi).gf_frame_index as usize] as i32
                == REFBUF_RESET as i32
        {
            frame_params.show_existing_frame = 1;
        } else {
            frame_params.show_existing_frame = ((*(*cpi).ppi).show_existing_alt_ref != 0
                && (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32
                    == OVERLAY_UPDATE as i32
                || (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32
                    == INTNL_OVERLAY_UPDATE as i32)
                as i32;
        }
        frame_params.show_existing_frame &= allow_show_existing(cpi, *frame_flags);
        if (*oxcf).rc_cfg.drop_frames_water_mark != 0
            && ((*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32
                == OVERLAY_UPDATE as i32
                || (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32
                    == INTNL_OVERLAY_UPDATE as i32)
        {
            let cur_disp_idx: i32 = (*gf_group).display_idx[(*cpi).gf_frame_index as usize];
            let mut idx: i32 = 0;
            while idx < (*cpi).gf_frame_index as i32 {
                if cur_disp_idx == (*gf_group).display_idx[idx as usize] {
                    if cfg!(debug_assertions) as i32 != 0
                        && !(!((*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32
                            == OVERLAY_UPDATE as i32)
                            || (*gf_group).update_type[idx as usize] as i32 == ARF_UPDATE as i32)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"IMPLIES( gf_group->update_type[cpi->gf_frame_index] == OVERLAY_UPDATE, gf_group->update_type[idx] == ARF_UPDATE)\0"
                                as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/encode_strategy.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1418 as u32,
                            (::core::mem::transmute::<
                                [u8; 20],
                                [core::ffi::c_char; 20],
                            >(*b"av1_encode_strategy\0"))
                                .as_ptr(),
                        );
                    } else {
                    };
                    if cfg!(debug_assertions) as i32 != 0
                        && !(!((*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32
                            == INTNL_OVERLAY_UPDATE as i32)
                            || (*gf_group).update_type[idx as usize] as i32
                                == INTNL_ARF_UPDATE as i32)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"IMPLIES(gf_group->update_type[cpi->gf_frame_index] == INTNL_OVERLAY_UPDATE, gf_group->update_type[idx] == INTNL_ARF_UPDATE)\0"
                                as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/encode_strategy.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1421 as u32,
                            (::core::mem::transmute::<
                                [u8; 20],
                                [core::ffi::c_char; 20],
                            >(*b"av1_encode_strategy\0"))
                                .as_ptr(),
                        );
                    } else {
                    };
                    if (*gf_group).is_frame_dropped[idx as usize] {
                        frame_params.show_existing_frame = 0;
                        if cfg!(debug_assertions) as i32 != 0 && (*cpi).is_dropped_frame {
                            crate::platform::ferrisma_assert_fail(
                                b"!cpi->is_dropped_frame\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/encode_strategy.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                1426 as u32,
                                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                                    *b"av1_encode_strategy\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        (*cpi).is_dropped_frame = 1 != 0;
                    }
                    break;
                } else {
                    idx += 1;
                }
            }
        }
        if (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32 == OVERLAY_UPDATE as i32 {
            (*(*cpi).ppi).show_existing_alt_ref = 0;
        }
    } else {
        frame_params.show_existing_frame = 0;
    }
    let mut source: *mut lookahead_entry = 0 as *mut lookahead_entry;
    let mut last_source: *mut lookahead_entry = 0 as *mut lookahead_entry;
    if frame_params.show_existing_frame != 0 {
        source = av1_lookahead_peek((*(*cpi).ppi).lookahead, 0, (*cpi).compressor_stage);
        *pop_lookahead = 1;
        frame_params.show_frame = 1;
    } else {
        source = choose_frame_source(
            cpi,
            &raw mut flush,
            pop_lookahead,
            &raw mut last_source,
            &raw mut frame_params.show_frame,
        );
    }
    if source.is_null() {
        if flush != 0
            && (*oxcf).pass as u32 == AOM_RC_FIRST_PASS as i32 as u32
            && (*(*cpi).ppi).twopass.first_pass_done == 0
        {
            av1_end_first_pass(cpi as *mut AV1_COMP);
            (*(*cpi).ppi).twopass.first_pass_done = 1;
        }
        return -1;
    }
    (*gf_group).src_offset[(*cpi).gf_frame_index as usize] = 0;
    frame_input.source = &raw mut (*source).img;
    if ((*(*cpi).ppi).use_svc != 0 || (*cpi).rc.prev_frame_is_dropped != 0)
        && !last_source.is_null()
    {
        av1_svc_set_last_source(
            cpi as *mut AV1_COMP,
            &raw mut frame_input,
            &raw mut (*last_source).img,
        );
    } else {
        frame_input.last_source = if !last_source.is_null() {
            &raw mut (*last_source).img
        } else {
            0 as *mut YV12_BUFFER_CONFIG
        };
    }
    frame_input.ts_duration = (*source).ts_end - (*source).ts_start;
    (*cpi).unfiltered_source = frame_input.source;
    *time_stamp = (*source).ts_start;
    *time_end = (*source).ts_end;
    if (*source).ts_start < (*cpi).time_stamps.first_ts_start {
        (*cpi).time_stamps.first_ts_start = (*source).ts_start;
        (*cpi).time_stamps.prev_ts_end = (*source).ts_start;
    }
    av1_apply_encoding_flags(cpi, (*source).flags);
    *frame_flags = (if (*source).flags & AOM_EFLAG_FORCE_KF as aom_enc_frame_flags_t != 0 {
        FRAMEFLAGS_KEY as i32
    } else {
        0
    }) as u32;
    if frame_params.show_frame != 0 {
        adjust_frame_rate(cpi, (*source).ts_start, (*source).ts_end);
    }
    if frame_params.show_existing_frame == 0 {
        if !((*cpi).film_grain_table).is_null() {
            (*(*cm).cur_frame).film_grain_params_present = aom_film_grain_table_lookup(
                (*cpi).film_grain_table,
                *time_stamp,
                *time_end,
                0,
                &raw mut (*cm).film_grain_params,
            ) as u8;
        } else {
            (*(*cm).cur_frame).film_grain_params_present =
                (*(*cm).seq_params).film_grain_params_present;
        }
        let pts64: i64 = ticks_to_timebase_units(timestamp_ratio, *time_stamp) as i64;
        if pts64 < 0 as i64 || pts64 > u32::MAX as i64 {
            return AOM_CODEC_ERROR as i32;
        }
        (*cm).frame_presentation_time = pts64 as u32;
    }
    if use_one_pass_rt_params != 0 {
        av1_get_one_pass_rt_params(
            cpi as *mut AV1_COMP,
            &raw mut frame_params.frame_type,
            &raw mut frame_input,
            *frame_flags,
        );
        if use_rtc_reference_structure_one_layer(cpi) != 0 {
            av1_set_rtc_reference_structure_one_layer(
                cpi as *mut AV1_COMP,
                ((*cpi).gf_frame_index as i32 == 0) as i32,
            );
        }
    } else if is_one_pass_rt_lag_params(cpi) != 0
        && (*oxcf).rc_cfg.mode as u32 == AOM_CBR as i32 as u32
    {
        let mut target: i32 = 0;
        let cur_update_type: FRAME_UPDATE_TYPE =
            (*gf_group).update_type[(*cpi).gf_frame_index as usize];
        if cur_update_type as i32 == KF_UPDATE as i32 {
            target = av1_calc_iframe_target_size_one_pass_cbr(cpi);
        } else {
            target = av1_calc_pframe_target_size_one_pass_cbr(cpi, cur_update_type);
        }
        (*gf_group).bit_allocation[(*cpi).gf_frame_index as usize] = target;
        av1_rc_set_frame_target(cpi as *mut AV1_COMP, target, (*cm).width, (*cm).height);
        (*cpi).rc.base_frame_target = target;
    }
    let frame_update_type: FRAME_UPDATE_TYPE =
        get_frame_update_type(gf_group, (*cpi).gf_frame_index as i32);
    if frame_params.show_existing_frame != 0 && frame_params.frame_type as i32 != KEY_FRAME as i32 {
        frame_params.frame_type = INTER_FRAME as i32 as FRAME_TYPE;
    }
    frame_params.speed = (*oxcf).speed;
    if use_one_pass_rt_params == 0
        && (is_stat_generation_stage(cpi) != 0 || has_no_stats_stage(cpi) != 0)
    {
        let kf_requested: i32 = ((*cm).current_frame.frame_number == 0 as u32
            || (*oxcf).kf_cfg.key_freq_max == 0
            || *frame_flags & FRAMEFLAGS_KEY as i32 as u32 != 0)
            as i32;
        if kf_requested != 0
            && frame_update_type as i32 != OVERLAY_UPDATE as i32
            && frame_update_type as i32 != INTNL_OVERLAY_UPDATE as i32
        {
            frame_params.frame_type = KEY_FRAME as i32 as FRAME_TYPE;
        } else if is_stat_generation_stage(cpi) != 0 {
            frame_params.frame_type = INTER_FRAME as i32 as FRAME_TYPE;
        }
    }
    if has_no_stats_stage(cpi) != 0 && (*oxcf).q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 {
        av1_cyclic_refresh_update_parameters(cpi as *mut AV1_COMP);
    } else if is_stat_generation_stage(cpi) != 0 {
        (*cpi).td.mb.e_mbd.lossless[0] = is_lossless_requested(&raw mut (*oxcf).rc_cfg);
    } else {
    }
    if is_stat_generation_stage(cpi) == 0 {
        set_ext_overrides(cm, &raw mut frame_params, ext_flags);
    }
    let force_refresh_all: i32 = ((frame_params.frame_type as i32 == KEY_FRAME as i32
        && frame_params.show_frame != 0
        || frame_params.frame_type as i32 == S_FRAME as i32)
        && frame_params.show_existing_frame == 0) as i32;
    av1_configure_buffer_updates(
        cpi,
        &raw mut frame_params.refresh_frame,
        frame_update_type,
        (*gf_group).refbuf_state[(*cpi).gf_frame_index as usize],
        force_refresh_all,
    );
    if is_stat_generation_stage(cpi) == 0 {
        let mut ref_frame_buf: [*const YV12_BUFFER_CONFIG; 7] = [0 as *const YV12_BUFFER_CONFIG; 7];
        let mut ref_frame_map_pairs: [RefFrameMapPair; 8] = [RefFrameMapPair {
            pyr_level: 0,
            disp_order: 0,
        }; 8];
        init_ref_map_pair(cpi, ref_frame_map_pairs.as_mut_ptr());
        let order_offset: i32 = (*gf_group).arf_src_offset[(*cpi).gf_frame_index as usize] as i32;
        let cur_frame_disp: i32 =
            ((*cpi).common.current_frame.frame_number).wrapping_add(order_offset as u32) as i32;
        let get_ref_frames: i32 = 0;
        if get_ref_frames != 0
            || (*gf_group).frame_parallel_level[(*cpi).gf_frame_index as usize] == 0
        {
            if !(*ext_flags).refresh_frame.update_pending {
                av1_get_ref_frames(
                    ref_frame_map_pairs.as_mut_ptr(),
                    cur_frame_disp,
                    cpi,
                    (*cpi).gf_frame_index as i32,
                    1,
                    ((*cm).remapped_ref_idx).as_mut_ptr(),
                );
            } else if (*(*cpi).ppi).rtc_ref.set_ref_frame_config != 0
                || use_rtc_reference_structure_one_layer(cpi) != 0
            {
                let mut i_0: u32 = 0 as u32;
                while i_0 < INTER_REFS_PER_FRAME as i32 as u32 {
                    (*cm).remapped_ref_idx[i_0 as usize] =
                        (*(*cpi).ppi).rtc_ref.ref_idx[i_0 as usize];
                    i_0 = i_0.wrapping_add(1);
                }
            }
        }
        let mut has_ref_frames: bool = 0 != 0;
        let mut i_1: i32 = 0;
        while i_1 < INTER_REFS_PER_FRAME as i32 {
            let ref_frame: *const RefCntBuffer =
                get_ref_frame_buf(cm, ref_frame_priority_order[i_1 as usize]);
            ref_frame_buf[i_1 as usize] = if !ref_frame.is_null() {
                &(*ref_frame).buf
            } else {
                0 as *const YV12_BUFFER_CONFIG
            };
            if !ref_frame.is_null() {
                has_ref_frames = 1 != 0;
            }
            i_1 += 1;
        }
        if !has_ref_frames
            && (frame_params.frame_type as i32 == INTER_FRAME as i32
                || frame_params.frame_type as i32 == S_FRAME as i32)
        {
            return AOM_CODEC_ERROR as i32;
        }
        frame_params.ref_frame_flags = get_ref_frame_flags(
            &raw mut (*cpi).sf,
            is_one_pass_rt_params(cpi),
            ref_frame_buf.as_mut_ptr(),
            (*ext_flags).ref_frame_flags,
        );
        if (*(*cpi).ppi).gf_group.is_frame_non_ref[(*cpi).gf_frame_index as usize] {
            frame_params.primary_ref_frame = PRIMARY_REF_NONE;
        } else {
            frame_params.primary_ref_frame = choose_primary_ref_frame(cpi, &raw mut frame_params);
        }
        frame_params.order_offset =
            (*gf_group).arf_src_offset[(*cpi).gf_frame_index as usize] as i32;
        if !(*cpi).refresh_idx_available {
            frame_params.refresh_frame_flags = av1_get_refresh_frame_flags(
                cpi,
                &raw mut frame_params,
                frame_update_type,
                (*cpi).gf_frame_index as i32,
                cur_frame_disp,
                ref_frame_map_pairs.as_mut_ptr(),
            );
        } else {
            if cfg!(debug_assertions) as i32 != 0 && !((*cpi).ref_refresh_index != -1) {
                crate::platform::ferrisma_assert_fail(
                    b"cpi->ref_refresh_index != INVALID_IDX\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encode_strategy.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1680 as u32,
                    (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                        *b"av1_encode_strategy\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            frame_params.refresh_frame_flags = 1 << (*cpi).ref_refresh_index;
        }
        if (*gf_group).is_frame_non_ref[(*cpi).gf_frame_index as usize] {
            frame_params.refresh_frame_flags = 0;
        }
        frame_params.existing_fb_idx_to_show = INVALID_IDX;
        if frame_params.show_existing_frame != 0 {
            let mut frame: i32 = 0;
            while frame < REF_FRAMES as i32 {
                let buf: *const RefCntBuffer = (*cm).ref_frame_map[frame as usize];
                if !buf.is_null() {
                    let frame_order: i32 = (*buf).display_order_hint as i32;
                    if frame_order == cur_frame_disp {
                        frame_params.existing_fb_idx_to_show = frame;
                    }
                }
                frame += 1;
            }
        }
    }
    memcpy(
        (frame_params.remapped_ref_idx).as_mut_ptr() as *mut core::ffi::c_void,
        ((*cm).remapped_ref_idx).as_mut_ptr() as *const core::ffi::c_void,
        (REF_FRAMES as i32 as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
    (*cpi).td.mb.delta_qindex = 0;
    (*cpi).td.mb.rdmult_delta_qindex = (*cpi).td.mb.delta_qindex;
    if frame_params.show_existing_frame == 0 {
        (*cm).quant_params.using_qmatrix = (*oxcf).q_cfg.using_qm;
    }
    let is_intra_frame: i32 = (frame_params.frame_type as i32 == KEY_FRAME as i32
        || frame_params.frame_type as i32 == INTRA_ONLY_FRAME as i32)
        as i32;
    let features: *mut FeatureFlags = &raw mut (*cm).features;
    if is_stat_generation_stage(cpi) == 0
        && ((*oxcf).pass as u32 == AOM_RC_ONE_PASS as i32 as u32
            || (*oxcf).pass as u32 >= AOM_RC_SECOND_PASS as i32 as u32)
        && is_intra_frame != 0
    {
        av1_set_screen_content_options(cpi as *mut AV1_COMP, features);
    }
    if has_no_stats_stage(cpi) != 0
        && (*oxcf).mode as i32 == REALTIME as i32
        && (*gf_cfg).lag_in_frames == 0
    {
        if av1_encode(
            cpi,
            dest,
            dest_size,
            &raw mut frame_input,
            &raw mut frame_params,
            &raw mut frame_size,
        ) != AOM_CODEC_OK as i32
        {
            return AOM_CODEC_ERROR as i32;
        }
    } else if denoise_and_encode(
        cpi,
        dest,
        dest_size,
        &raw mut frame_input,
        &raw mut frame_params,
        &raw mut frame_size,
    ) != AOM_CODEC_OK as i32
    {
        return AOM_CODEC_ERROR as i32;
    }
    if is_psnr_calc_enabled(cpi) != 0 && (*cpi).sf.rt_sf.use_rtc_tf != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !((*cpi).orig_source.buffer_alloc_sz > 0 as usize)
        {
            crate::platform::ferrisma_assert_fail(
                b"cpi->orig_source.buffer_alloc_sz > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encode_strategy.c\0" as *const u8
                    as *const core::ffi::c_char,
                1748 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"av1_encode_strategy\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*cpi).source = &raw mut (*cpi).orig_source;
    }
    if is_stat_generation_stage(cpi) == 0 {
        update_frame_flags(
            &raw mut (*cpi).common,
            &raw mut (*cpi).refresh_frame,
            frame_flags,
        );
        set_additional_frame_flags(cm, frame_flags);
    }
    *size = frame_size;
    if *size > 0 as usize {
        (*cpi).droppable = is_frame_droppable(
            &raw mut (*(*cpi).ppi).rtc_ref,
            &raw mut (*ext_flags).refresh_frame,
        );
    }
    if *size > 0 as usize
        && ((*(*cpi).ppi).use_svc != 0 || (*cpi).oxcf.rc_cfg.drop_frames_water_mark > 0)
        && (*cpi).svc.spatial_layer_id == (*cpi).svc.number_spatial_layers - 1
        && (*cpi).svc.temporal_layer_id == 0
        && (*(*cpi).unscaled_source)
            .c2rust_unnamed
            .c2rust_unnamed
            .y_width
            == (*cpi)
                .svc
                .source_last_TL0
                .c2rust_unnamed
                .c2rust_unnamed
                .y_width
        && (*(*cpi).unscaled_source)
            .c2rust_unnamed_0
            .c2rust_unnamed
            .y_height
            == (*cpi)
                .svc
                .source_last_TL0
                .c2rust_unnamed_0
                .c2rust_unnamed
                .y_height
    {
        aom_yv12_copy_y_c(
            (*cpi).unscaled_source,
            &raw mut (*cpi).svc.source_last_TL0,
            1,
        );
        aom_yv12_copy_u_c(
            (*cpi).unscaled_source,
            &raw mut (*cpi).svc.source_last_TL0,
            1,
        );
        aom_yv12_copy_v_c(
            (*cpi).unscaled_source,
            &raw mut (*cpi).svc.source_last_TL0,
            1,
        );
    }
    return AOM_CODEC_OK as i32;
}
