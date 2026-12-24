/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/ratectrl.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::avg::{aom_avg_4x4_c, aom_int_pro_col_c, aom_int_pro_row_c};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc};
use crate::av1::common::alloccommon::av1_get_MBs;
use crate::av1::common::quant_common::av1_ac_quant_QTX;
use crate::av1::encoder::aq_cyclicrefresh::{
    av1_cyclic_refresh_estimate_bits_at_q, av1_cyclic_refresh_rc_bits_per_mb,
};
use crate::av1::encoder::mcomp::av1_vector_match;
use crate::av1::encoder::svc_layercontext::{
    av1_check_ref_is_low_spatial_res_super_frame, av1_restore_layer_context,
    av1_svc_get_min_ref_dist, av1_svc_reset_temporal_layers, av1_update_temporal_layer_framerate,
};
use crate::av1::encoder::types::*;
use crate::platform::libm::{ceil, fabs, llabs, log10, round, sqrt, tanh};
use crate::types::*;
use libc::{abs, memcpy};

#[inline]
extern "C-unwind" fn clamp(value: i32, low: i32, high: i32) -> i32 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
#[inline]
extern "C-unwind" fn fclamp(value: f64, low: f64, high: f64) -> f64 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
#[inline]
extern "C-unwind" fn saturate_cast_double_to_int(d: f64) -> i32 {
    if d > i32::MAX as f64 {
        return i32::MAX;
    }
    return d as i32;
}
unsafe extern "C-unwind" fn aom_once(func: Option<unsafe extern "C-unwind" fn() -> ()>) {
    static LOCK: std::sync::Once = std::sync::Once::new();
    LOCK.call_once(|| {
        if let Some(routine) = func {
            unsafe { routine() }
        }
    });
}
static mi_size_wide_log2: [u8; 22] = [
    0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 0, 2, 1, 3, 2, 4,
];
static mi_size_high_log2: [u8; 22] = [
    0, 1, 0, 1, 2, 1, 2, 3, 2, 3, 4, 3, 4, 5, 4, 5, 2, 0, 3, 1, 4, 2,
];
static block_size_wide: [u8; 22] = [
    4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64, 128, 128, 4, 16, 8, 32, 16, 64,
];
static block_size_high: [u8; 22] = [
    4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 64, 32, 64, 128, 64, 128, 16, 4, 32, 8, 64, 16,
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
unsafe extern "C-unwind" fn av1_superres_scaled(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).width != (*cm).superres_upscaled_width) as i32;
}
#[inline]
unsafe extern "C-unwind" fn frame_is_kf_gf_arf(cpi: *const AV1_COMP) -> i32 {
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let update_type: FRAME_UPDATE_TYPE = (*gf_group).update_type[(*cpi).gf_frame_index as usize];
    return (frame_is_intra_only(&(*cpi).common) != 0
        || update_type as i32 == ARF_UPDATE as i32
        || update_type as i32 == GF_UPDATE as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_yv12_buf(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *const YV12_BUFFER_CONFIG {
    let buf: *const RefCntBuffer = get_ref_frame_buf(cm, ref_frame);
    return if !buf.is_null() {
        &(*buf).buf
    } else {
        0 as *const YV12_BUFFER_CONFIG
    };
}
#[inline]
extern "C-unwind" fn is_altref_enabled(lag_in_frames: i32, enable_auto_arf: bool) -> i32 {
    return (lag_in_frames >= ALT_MIN_LAG && enable_auto_arf as i32 != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_consumption_stage_twopass(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).oxcf.pass as u32 >= AOM_RC_SECOND_PASS as i32 as u32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_consumption_stage(cpi: *const AV1_COMP) -> i32 {
    return (is_stat_consumption_stage_twopass(cpi) != 0
        || (*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
            && (*cpi).compressor_stage as i32 == ENCODE_STAGE as i32
            && (*(*cpi).ppi).lap_enabled != 0
            && (*cpi).oxcf.mode as i32 != REALTIME as i32) as i32;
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
unsafe extern "C-unwind" fn av1_resize_scaled(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).superres_upscaled_width != (*cm).render_width
        || (*cm).superres_upscaled_height != (*cm).render_height) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_frame_scaled(cm: *const AV1_COMMON) -> i32 {
    return (av1_superres_scaled(cm) != 0 || av1_resize_scaled(cm) != 0) as i32;
}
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
unsafe extern "C-unwind" fn is_frame_resize_pending(cpi: *const AV1_COMP) -> i32 {
    let resize_pending_params: *const ResizePendingParams = &(*cpi).resize_pending_params;
    return ((*resize_pending_params).width != 0
        && (*resize_pending_params).height != 0
        && ((*cpi).common.width != (*resize_pending_params).width
            || (*cpi).common.height != (*resize_pending_params).height)) as i32;
}
#[inline]
extern "C-unwind" fn size_in_mi(size: i32) -> i32 {
    let aligned_size: i32 = size + ((1 << 3) - 1) & !((1 << 3) - 1);
    return aligned_size >> MI_SIZE_LOG2;
}
#[inline]
unsafe extern "C-unwind" fn restore_cdef_coding_context(dst: *mut CdefInfo, src: *const CdefInfo) {
    (*dst).cdef_bits = (*src).cdef_bits;
    (*dst).cdef_damping = (*src).cdef_damping;
    memcpy(
        ((*dst).cdef_strengths).as_mut_ptr() as *mut core::ffi::c_void,
        ((*src).cdef_strengths).as_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[i32; 16]>() as usize,
    );
    memcpy(
        ((*dst).cdef_uv_strengths).as_mut_ptr() as *mut core::ffi::c_void,
        ((*src).cdef_uv_strengths).as_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[i32; 16]>() as usize,
    );
    (*dst).nb_cdef_strengths = (*src).nb_cdef_strengths;
}
#[inline]
unsafe extern "C-unwind" fn restore_extra_coding_context(cpi: *mut AV1_COMP) {
    let cc: *mut CODING_CONTEXT = &raw mut (*cpi).coding_context;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    (*cm).lf = (*cc).lf;
    restore_cdef_coding_context(&raw mut (*cm).cdef_info, &raw mut (*cc).cdef_info);
    (*cpi).rc = (*cc).rc;
    (*(*cpi).ppi).mv_stats = (*cc).mv_stats;
    (*cpi).common.current_frame.frame_number = (*cc).frame_number;
    (*cpi).frame_index_set = (*cc).frame_index_set;
}
#[inline]
unsafe extern "C-unwind" fn release_scaled_references(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let refresh_golden: bool = if (*cpi).refresh_frame.golden_frame as i32 != 0 {
        1
    } else {
        0
    } != 0;
    let mut release_golden: bool = 1 != 0;
    let mut i: i32 = 0;
    while i < INTER_REFS_PER_FRAME as i32 {
        let buf: *mut RefCntBuffer = (*cpi).scaled_ref_buf[i as usize];
        let golden_ref: i32 = (i == GOLDEN_FRAME as i32 - 1) as i32;
        if golden_ref != 0
            && is_one_pass_rt_params(cpi) != 0
            && (*(*cpi).ppi).use_svc == 0
            && !buf.is_null()
        {
            let ref_0: *const RefCntBuffer =
                get_ref_frame_buf(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME);
            let same_resoln: bool = (*buf).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                == (*ref_0).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                && (*buf).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height
                    == (*ref_0).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
            release_golden = refresh_golden as i32 != 0 || same_resoln as i32 != 0;
        }
        if !buf.is_null() && (golden_ref == 0 || golden_ref != 0 && release_golden as i32 != 0) {
            (*buf).ref_count -= 1;
            (*cpi).scaled_ref_buf[i as usize] = 0 as *mut RefCntBuffer;
        }
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn restore_all_coding_context(cpi: *mut AV1_COMP) {
    restore_extra_coding_context(cpi);
    if frame_is_intra_only(&raw mut (*cpi).common) == 0 {
        release_scaled_references(cpi);
    }
}
pub const RES_NUM: i32 = 2;
pub const MODE_NUM: i32 = 2;
pub const MIN_BPB_FACTOR: f64 = 0.005f64;
pub const MAX_BPB_FACTOR: i32 = 50;
pub const SUPERRES_QADJ_PER_DENOM_KEYFRAME_SOLO: i32 = 0;
pub const SUPERRES_QADJ_PER_DENOM_KEYFRAME: i32 = 2;
pub const SUPERRES_QADJ_PER_DENOM_ARFFRAME: i32 = 0;
pub const FRAME_OVERHEAD_BITS: i32 = 200;
static mut kf_low_motion_minq_8: [[[i32; 256]; 2]; 2] = [[[0; 256]; 2]; 2];
static mut kf_high_motion_minq_8: [[[i32; 256]; 2]; 2] = [[[0; 256]; 2]; 2];
static mut arfgf_low_motion_minq_8: [[[i32; 256]; 2]; 2] = [[[0; 256]; 2]; 2];
static mut arfgf_high_motion_minq_8: [[[i32; 256]; 2]; 2] = [[[0; 256]; 2]; 2];
static mut inter_minq_8: [[[i32; 256]; 2]; 2] = [[[0; 256]; 2]; 2];
static mut rtc_minq_8: [i32; 256] = [0; 256];
static mut kf_low_motion_minq_10: [[[i32; 256]; 2]; 2] = [[[0; 256]; 2]; 2];
static mut kf_high_motion_minq_10: [[[i32; 256]; 2]; 2] = [[[0; 256]; 2]; 2];
static mut arfgf_low_motion_minq_10: [[[i32; 256]; 2]; 2] = [[[0; 256]; 2]; 2];
static mut arfgf_high_motion_minq_10: [[[i32; 256]; 2]; 2] = [[[0; 256]; 2]; 2];
static mut inter_minq_10: [[[i32; 256]; 2]; 2] = [[[0; 256]; 2]; 2];
static mut rtc_minq_10: [i32; 256] = [0; 256];
static mut kf_low_motion_minq_12: [[[i32; 256]; 2]; 2] = [[[0; 256]; 2]; 2];
static mut kf_high_motion_minq_12: [[[i32; 256]; 2]; 2] = [[[0; 256]; 2]; 2];
static mut arfgf_low_motion_minq_12: [[[i32; 256]; 2]; 2] = [[[0; 256]; 2]; 2];
static mut arfgf_high_motion_minq_12: [[[i32; 256]; 2]; 2] = [[[0; 256]; 2]; 2];
static mut inter_minq_12: [[[i32; 256]; 2]; 2] = [[[0; 256]; 2]; 2];
static mut rtc_minq_12: [i32; 256] = [0; 256];
static gf_high_1: i32 = 2875;
static gf_low_1: i32 = 562;
static gf_high_2: i32 = 4994;
static gf_low_2: i32 = 100;
static kf_high: i32 = 8000;
static kf_low: i32 = 553;
static gf_high_rtc: i32 = 2400;
static gf_low_rtc: i32 = 300;
static kf_high_rtc: i32 = 5000;
static kf_low_rtc: i32 = 400;
unsafe extern "C-unwind" fn resize_rate_factor(
    frm_dim_cfg: *const FrameDimensionCfg,
    width: i32,
    height: i32,
) -> f64 {
    return ((*frm_dim_cfg).width * (*frm_dim_cfg).height) as f64 / (width * height) as f64;
}
unsafe extern "C-unwind" fn get_minq_index(
    maxq: f64,
    x3: f64,
    x2: f64,
    x1_0: f64,
    bit_depth: aom_bit_depth_t,
) -> i32 {
    let minqtarget: f64 = if ((x3 * maxq + x2) * maxq + x1_0) * maxq < maxq {
        ((x3 * maxq + x2) * maxq + x1_0) * maxq
    } else {
        maxq
    };
    if minqtarget <= 2.0f64 {
        return 0;
    }
    return av1_find_qindex(minqtarget, bit_depth, 0, QINDEX_RANGE - 1);
}
static x1: [[[f64; 5]; 2]; 2] = [
    [
        [0.1771f64, 0.379f64, 0.3279f64, 0.6634f64, 1.385f64],
        [0.1917f64, 0.3760f64, 0.34570f64, 0.6916f64, 1.14820f64],
    ],
    [
        [0.15f64, 0.45f64, 0.30f64, 0.55f64, 0.90f64],
        [0.15f64, 0.45f64, 0.30f64, 0.55f64, 0.90f64],
    ],
];
unsafe extern "C-unwind" fn init_minq_luts(
    kf_low_m: *mut [[i32; 256]; 2],
    kf_high_m: *mut [[i32; 256]; 2],
    arfgf_low: *mut [[i32; 256]; 2],
    arfgf_high: *mut [[i32; 256]; 2],
    inter: *mut [[i32; 256]; 2],
    rtc: *mut i32,
    bit_depth: aom_bit_depth_t,
) {
    let mut i: i32 = 0;
    let mut mode: i32 = 0;
    while mode < MODE_NUM {
        let mut res: i32 = 0;
        while res < RES_NUM {
            i = 0;
            while i < QINDEX_RANGE {
                let maxq: f64 = av1_convert_qindex_to_q(i, bit_depth) as f64;
                (*kf_low_m.offset(mode as isize))[res as usize][i as usize] = get_minq_index(
                    maxq,
                    0.000001f64,
                    -0.0004f64,
                    x1[mode as usize][res as usize][0],
                    bit_depth,
                );
                (*kf_high_m.offset(mode as isize))[res as usize][i as usize] = get_minq_index(
                    maxq,
                    0.0000021f64,
                    -0.00125f64,
                    x1[mode as usize][res as usize][1],
                    bit_depth,
                );
                (*arfgf_low.offset(mode as isize))[res as usize][i as usize] = get_minq_index(
                    maxq,
                    0.0000015f64,
                    -0.0009f64,
                    x1[mode as usize][res as usize][2],
                    bit_depth,
                );
                (*arfgf_high.offset(mode as isize))[res as usize][i as usize] = get_minq_index(
                    maxq,
                    0.0000021f64,
                    -0.00125f64,
                    x1[mode as usize][res as usize][3],
                    bit_depth,
                );
                (*inter.offset(mode as isize))[res as usize][i as usize] = get_minq_index(
                    maxq,
                    0.00000271f64,
                    -0.00113f64,
                    x1[mode as usize][res as usize][4],
                    bit_depth,
                );
                *rtc.offset(i as isize) =
                    get_minq_index(maxq, 0.00000271f64, -0.00113f64, 0.70f64, bit_depth);
                i += 1;
            }
            res += 1;
        }
        mode += 1;
    }
}
unsafe extern "C-unwind" fn rc_init_minq_luts() {
    init_minq_luts(
        core::ptr::addr_of_mut!(kf_low_motion_minq_8).cast::<[[i32; 256]; 2]>(),
        core::ptr::addr_of_mut!(kf_high_motion_minq_8).cast::<[[i32; 256]; 2]>(),
        core::ptr::addr_of_mut!(arfgf_low_motion_minq_8).cast::<[[i32; 256]; 2]>(),
        core::ptr::addr_of_mut!(arfgf_high_motion_minq_8).cast::<[[i32; 256]; 2]>(),
        core::ptr::addr_of_mut!(inter_minq_8).cast::<[[i32; 256]; 2]>(),
        core::ptr::addr_of_mut!(rtc_minq_8).cast::<i32>(),
        AOM_BITS_8,
    );
    init_minq_luts(
        core::ptr::addr_of_mut!(kf_low_motion_minq_10).cast::<[[i32; 256]; 2]>(),
        core::ptr::addr_of_mut!(kf_high_motion_minq_10).cast::<[[i32; 256]; 2]>(),
        core::ptr::addr_of_mut!(arfgf_low_motion_minq_10).cast::<[[i32; 256]; 2]>(),
        core::ptr::addr_of_mut!(arfgf_high_motion_minq_10).cast::<[[i32; 256]; 2]>(),
        core::ptr::addr_of_mut!(inter_minq_10).cast::<[[i32; 256]; 2]>(),
        core::ptr::addr_of_mut!(rtc_minq_10).cast::<i32>(),
        AOM_BITS_10,
    );
    init_minq_luts(
        core::ptr::addr_of_mut!(kf_low_motion_minq_12).cast::<[[i32; 256]; 2]>(),
        core::ptr::addr_of_mut!(kf_high_motion_minq_12).cast::<[[i32; 256]; 2]>(),
        core::ptr::addr_of_mut!(arfgf_low_motion_minq_12).cast::<[[i32; 256]; 2]>(),
        core::ptr::addr_of_mut!(arfgf_high_motion_minq_12).cast::<[[i32; 256]; 2]>(),
        core::ptr::addr_of_mut!(inter_minq_12).cast::<[[i32; 256]; 2]>(),
        core::ptr::addr_of_mut!(rtc_minq_12).cast::<i32>(),
        AOM_BITS_12,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_rc_init_minq_luts")]
pub unsafe extern "C-unwind" fn av1_rc_init_minq_luts() {
    aom_once(Some(rc_init_minq_luts));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_convert_qindex_to_q"
)]
pub unsafe extern "C-unwind" fn av1_convert_qindex_to_q(
    qindex: i32,
    bit_depth: aom_bit_depth_t,
) -> f64 {
    match bit_depth as u32 {
        8 => {
            return av1_ac_quant_QTX(qindex, 0, bit_depth) as i32 as f64 / 4.0f64;
        }
        10 => {
            return av1_ac_quant_QTX(qindex, 0, bit_depth) as i32 as f64 / 16.0f64;
        }
        12 => {
            return av1_ac_quant_QTX(qindex, 0, bit_depth) as i32 as f64 / 64.0f64;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10 or AOM_BITS_12\"\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8
                        as *const core::ffi::c_char,
                    206 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"av1_convert_qindex_to_q\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return -1.0f64;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_convert_q_to_qindex"
)]
pub unsafe extern "C-unwind" fn av1_convert_q_to_qindex(q: f64, bit_depth: aom_bit_depth_t) -> i32 {
    let mut qindex: i32 = MINQ;
    while qindex < MAXQ && av1_convert_qindex_to_q(qindex, bit_depth) < q {
        qindex += 1;
    }
    return qindex;
}
extern "C-unwind" fn get_bpmb_enumerator(
    frame_type: FRAME_TYPE,
    is_screen_content_type: i32,
) -> i32 {
    let mut enumerator: i32 = 0;
    if is_screen_content_type != 0 {
        enumerator = if frame_type as i32 == KEY_FRAME as i32 {
            1000000
        } else {
            750000
        };
    } else {
        enumerator = if frame_type as i32 == KEY_FRAME as i32 {
            2000000
        } else {
            1500000
        };
    }
    return enumerator;
}
extern "C-unwind" fn get_init_ratio(sse: f64) -> i32 {
    return (300000 as f64 / sse) as i32;
}
unsafe extern "C-unwind" fn adjust_rtc_keyframe(rc: *const RATE_CONTROL, enumerator: i32) -> i32 {
    if (*rc).perc_spatial_flat_blocks > 70 {
        return enumerator;
    }
    if (*rc).last_encoded_size_keyframe == 0
        || (*rc).frames_since_scene_change < (*rc).frames_since_key
    {
        if (*rc).frame_spatial_variance > 1000 as u64
            || (*rc).frame_spatial_variance > 500 as u64 && (*rc).perc_spatial_flat_blocks == 0
        {
            return enumerator << 3;
        } else if (*rc).frame_spatial_variance > 500 as u64 && (*rc).perc_spatial_flat_blocks < 10 {
            return enumerator << 2;
        } else if (*rc).frame_spatial_variance > 400 as u64 {
            return enumerator << 1;
        }
    } else if (*rc).frames_since_scene_change >= (*rc).frames_since_key {
        if (*rc).last_encoded_size_keyframe > 4 * (*rc).last_target_size_keyframe
            && (*rc).frame_spatial_variance > 500 as u64
        {
            return enumerator << 3;
        } else if (*rc).last_encoded_size_keyframe > 2 * (*rc).last_target_size_keyframe
            && (*rc).frame_spatial_variance > 200 as u64
        {
            return enumerator << 2;
        } else if (*rc).last_encoded_size_keyframe > (*rc).last_target_size_keyframe {
            return enumerator << 1;
        }
    }
    return enumerator;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_rc_bits_per_mb")]
pub unsafe extern "C-unwind" fn av1_rc_bits_per_mb(
    cpi: *const AV1_COMP,
    frame_type: FRAME_TYPE,
    qindex: i32,
    correction_factor: f64,
    accurate_estimate: i32,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let is_screen_content_type: i32 = (*cpi).is_screen_content_type;
    let bit_depth: aom_bit_depth_t = (*(*cm).seq_params).bit_depth;
    let q: f64 = av1_convert_qindex_to_q(qindex, bit_depth) as f64;
    let mut enumerator: i32 = get_bpmb_enumerator(frame_type, is_screen_content_type);
    if cfg!(debug_assertions) as i32 != 0
        && !(correction_factor <= 50 as f64 && correction_factor >= 0.005f64)
    {
        crate::platform::ferrisma_assert_fail(
            b"correction_factor <= MAX_BPB_FACTOR && correction_factor >= MIN_BPB_FACTOR\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            282 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_rc_bits_per_mb\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CBR as i32 as u32
        && frame_type as i32 != KEY_FRAME as i32
        && accurate_estimate != 0
        && (*cpi).rec_sse != u64::MAX as u64
    {
        let mbs: i32 = (*cm).mi_params.MBs;
        let sse_sqrt: f64 =
            ((sqrt((*cpi).rec_sse as f64) as i32) << BPER_MB_NORMBITS) as f64 / mbs as f64;
        let ratio: i32 = if (*cpi).rc.bit_est_ratio == 0 {
            get_init_ratio(sse_sqrt) as i32
        } else {
            (*cpi).rc.bit_est_ratio
        };
        enumerator = clamp((ratio as f64 * sse_sqrt) as i32, 20000, 170000);
    } else if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CBR as i32 as u32
        && frame_type as i32 == KEY_FRAME as i32
        && (*cpi).sf.rt_sf.rc_adjust_keyframe != 0
        && bit_depth as u32 == 8 as u32
        && (*cpi).oxcf.rc_cfg.max_intra_bitrate_pct > 0 as u32
        && (*cpi).svc.spatial_layer_id == 0
    {
        enumerator = adjust_rtc_keyframe(&(*cpi).rc, enumerator);
    }
    return (enumerator as f64 * correction_factor / q) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_estimate_bits_at_q"
)]
pub unsafe extern "C-unwind" fn av1_estimate_bits_at_q(
    cpi: *const AV1_COMP,
    q: i32,
    correction_factor: f64,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let frame_type: FRAME_TYPE = (*cm).current_frame.frame_type;
    let mbs: i32 = (*cm).mi_params.MBs;
    let bpm: i32 = av1_rc_bits_per_mb(
        cpi,
        frame_type,
        q,
        correction_factor,
        (*cpi).sf.hl_sf.accurate_bit_estimate,
    );
    return if 200 > (bpm as u64).wrapping_mul(mbs as u64) as i32 >> 9 {
        200
    } else {
        (bpm as u64).wrapping_mul(mbs as u64) as i32 >> 9
    };
}
unsafe extern "C-unwind" fn clamp_pframe_target_size(
    cpi: *const AV1_COMP,
    mut target: i64,
    frame_update_type: FRAME_UPDATE_TYPE,
) -> i32 {
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let rc_cfg: *const RateControlCfg = &(*cpi).oxcf.rc_cfg;
    let min_frame_target: i32 = if (*rc).min_frame_bandwidth > (*rc).avg_frame_bandwidth >> 5 {
        (*rc).min_frame_bandwidth
    } else {
        (*rc).avg_frame_bandwidth >> 5
    };
    if frame_update_type as i32 == OVERLAY_UPDATE as i32
        || frame_update_type as i32 == INTNL_OVERLAY_UPDATE as i32
    {
        target = min_frame_target as i64;
    } else if target < min_frame_target as i64 {
        target = min_frame_target as i64;
    }
    if target > (*rc).max_frame_bandwidth as i64 {
        target = (*rc).max_frame_bandwidth as i64;
    }
    if (*rc_cfg).max_inter_bitrate_pct != 0 {
        let max_rate: i64 =
            (*rc).avg_frame_bandwidth as i64 * (*rc_cfg).max_inter_bitrate_pct as i64 / 100 as i64;
        target = if target < max_rate { target } else { max_rate };
    }
    return target as i32;
}
unsafe extern "C-unwind" fn clamp_iframe_target_size(cpi: *const AV1_COMP, mut target: i64) -> i32 {
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let rc_cfg: *const RateControlCfg = &(*cpi).oxcf.rc_cfg;
    if (*rc_cfg).max_intra_bitrate_pct != 0 {
        let max_rate: i64 =
            (*rc).avg_frame_bandwidth as i64 * (*rc_cfg).max_intra_bitrate_pct as i64 / 100 as i64;
        target = if target < max_rate { target } else { max_rate };
    }
    if target > (*rc).max_frame_bandwidth as i64 {
        target = (*rc).max_frame_bandwidth as i64;
    }
    return target as i32;
}
unsafe extern "C-unwind" fn update_layer_buffer_level(
    svc: *mut SVC,
    encoded_frame_size: i32,
    is_screen: bool,
) {
    let current_temporal_layer: i32 = (*svc).temporal_layer_id;
    let mut i: i32 = current_temporal_layer + 1;
    while i < (*svc).number_temporal_layers {
        let layer: i32 = (*svc).spatial_layer_id * (*svc).number_temporal_layers + i;
        let lc: *mut LAYER_CONTEXT =
            &raw mut *((*svc).layer_context).offset(layer as isize) as *mut LAYER_CONTEXT;
        let lp_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*lc).p_rc;
        (*lp_rc).bits_off_target += (round((*lc).target_bandwidth as f64 / (*lc).framerate) as i32
            - encoded_frame_size) as i64;
        (*lp_rc).bits_off_target = if (*lp_rc).bits_off_target < (*lp_rc).maximum_buffer_size {
            (*lp_rc).bits_off_target
        } else {
            (*lp_rc).maximum_buffer_size
        };
        (*lp_rc).buffer_level = (*lp_rc).bits_off_target;
        if is_screen {
            (*lp_rc).bits_off_target = if (*lp_rc).bits_off_target > -(*lp_rc).maximum_buffer_size {
                (*lp_rc).bits_off_target
            } else {
                -(*lp_rc).maximum_buffer_size
            };
            (*lp_rc).buffer_level = (*lp_rc).bits_off_target;
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn update_buffer_level(cpi: *mut AV1_COMP, encoded_frame_size: i32) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    if (*cm).show_frame == 0 {
        (*p_rc).bits_off_target -= encoded_frame_size as i64;
    } else {
        (*p_rc).bits_off_target += ((*rc).avg_frame_bandwidth - encoded_frame_size) as i64;
    }
    (*p_rc).bits_off_target = if (*p_rc).bits_off_target < (*p_rc).maximum_buffer_size {
        (*p_rc).bits_off_target
    } else {
        (*p_rc).maximum_buffer_size
    };
    if (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32 {
        (*p_rc).bits_off_target = if (*p_rc).bits_off_target > -(*p_rc).maximum_buffer_size {
            (*p_rc).bits_off_target
        } else {
            -(*p_rc).maximum_buffer_size
        };
    }
    (*p_rc).buffer_level = (*p_rc).bits_off_target;
    if (*(*cpi).ppi).use_svc != 0 {
        update_layer_buffer_level(
            &raw mut (*cpi).svc,
            encoded_frame_size,
            (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32,
        );
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_rc_get_default_min_gf_interval"
)]
pub extern "C-unwind" fn av1_rc_get_default_min_gf_interval(
    width: i32,
    height: i32,
    framerate: f64,
) -> i32 {
    static factor_safe: f64 = (3840 * 2160) as f64 * 20.0f64;
    let factor: f64 = width as f64 * height as f64 * framerate;
    let default_interval: i32 = clamp(
        (framerate * 0.125f64) as i32,
        MIN_GF_INTERVAL,
        MAX_GF_INTERVAL,
    ) as i32;
    if factor <= factor_safe {
        return default_interval;
    } else {
        return if default_interval > (4 as f64 * factor / factor_safe + 0.5f64) as i32 {
            default_interval
        } else {
            (4 as f64 * factor / factor_safe + 0.5f64) as i32
        };
    };
}
extern "C-unwind" fn get_default_max_gf_interval(framerate: f64, min_gf_interval: i32) -> i32 {
    let mut interval: i32 = if 32 < (framerate * 0.75f64) as i32 {
        32
    } else {
        (framerate * 0.75f64) as i32
    };
    interval += interval & 0x1;
    interval = if 32 > interval { 32 } else { interval };
    return if interval > min_gf_interval {
        interval
    } else {
        min_gf_interval
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_primary_rc_init")]
pub unsafe extern "C-unwind" fn av1_primary_rc_init(
    oxcf: *const AV1EncoderConfig,
    p_rc: *mut PRIMARY_RATE_CONTROL,
) {
    let rc_cfg: *const RateControlCfg = &(*oxcf).rc_cfg;
    let mut worst_allowed_q: i32 = (*rc_cfg).worst_allowed_q;
    let mut min_gf_interval: i32 = (*oxcf).gf_cfg.min_gf_interval;
    let mut max_gf_interval: i32 = (*oxcf).gf_cfg.max_gf_interval;
    if min_gf_interval == 0 {
        min_gf_interval = av1_rc_get_default_min_gf_interval(
            (*oxcf).frm_dim_cfg.width,
            (*oxcf).frm_dim_cfg.height,
            (*oxcf).input_cfg.init_framerate,
        );
    }
    if max_gf_interval == 0 {
        max_gf_interval =
            get_default_max_gf_interval((*oxcf).input_cfg.init_framerate, min_gf_interval);
    }
    (*p_rc).baseline_gf_interval = (min_gf_interval + max_gf_interval) / 2;
    (*p_rc).this_key_frame_forced = 0;
    (*p_rc).next_key_frame_forced = 0;
    (*p_rc).ni_frames = 0;
    (*p_rc).tot_q = 0.0f64;
    (*p_rc).total_actual_bits = 0 as i64;
    (*p_rc).total_target_bits = 0 as i64;
    (*p_rc).buffer_level = (*p_rc).starting_buffer_level;
    if ((*oxcf).target_seq_level_idx[0] as i32) < SEQ_LEVELS as i32 {
        worst_allowed_q = 255;
    }
    if (*oxcf).pass as u32 == AOM_RC_ONE_PASS as i32 as u32
        && (*rc_cfg).mode as u32 == AOM_CBR as i32 as u32
    {
        (*p_rc).avg_frame_qindex[KEY_FRAME as i32 as usize] = worst_allowed_q;
        (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] = worst_allowed_q;
    } else {
        (*p_rc).avg_frame_qindex[KEY_FRAME as i32 as usize] =
            (worst_allowed_q + (*rc_cfg).best_allowed_q) / 2;
        (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] =
            (worst_allowed_q + (*rc_cfg).best_allowed_q) / 2;
    }
    (*p_rc).avg_q = av1_convert_qindex_to_q((*rc_cfg).worst_allowed_q, (*oxcf).tool_cfg.bit_depth);
    (*p_rc).last_q[KEY_FRAME as i32 as usize] = (*rc_cfg).best_allowed_q;
    (*p_rc).last_q[INTER_FRAME as i32 as usize] = (*rc_cfg).worst_allowed_q;
    let mut i: i32 = 0;
    while i < RATE_FACTOR_LEVELS as i32 {
        (*p_rc).rate_correction_factors[i as usize] = 0.7f64;
        i += 1;
    }
    (*p_rc).rate_correction_factors[KF_STD as i32 as usize] = 1.0f64;
    (*p_rc).bits_off_target = (*p_rc).starting_buffer_level;
    let bits_per_frame: f64 =
        (*oxcf).rc_cfg.target_bandwidth as f64 / (*oxcf).input_cfg.init_framerate;
    (*p_rc).rolling_target_bits = if 1
        > (if bits_per_frame > 2147483647 as f64 {
            2147483647
        } else {
            bits_per_frame as i32
        }) {
        1
    } else if bits_per_frame > 2147483647 as f64 {
        2147483647
    } else {
        bits_per_frame as i32
    };
    (*p_rc).rolling_actual_bits = (*p_rc).rolling_target_bits;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_rc_init")]
pub unsafe extern "C-unwind" fn av1_rc_init(oxcf: *const AV1EncoderConfig, rc: *mut RATE_CONTROL) {
    let rc_cfg: *const RateControlCfg = &(*oxcf).rc_cfg;
    (*rc).frames_since_key = 8;
    (*rc).frames_to_fwd_kf = (*oxcf).kf_cfg.fwd_kf_dist;
    (*rc).frames_till_gf_update_due = 0;
    (*rc).ni_av_qi = (*rc_cfg).worst_allowed_q;
    (*rc).ni_tot_qi = 0;
    (*rc).min_gf_interval = (*oxcf).gf_cfg.min_gf_interval;
    (*rc).max_gf_interval = (*oxcf).gf_cfg.max_gf_interval;
    if (*rc).min_gf_interval == 0 {
        (*rc).min_gf_interval = av1_rc_get_default_min_gf_interval(
            (*oxcf).frm_dim_cfg.width,
            (*oxcf).frm_dim_cfg.height,
            (*oxcf).input_cfg.init_framerate,
        );
    }
    if (*rc).max_gf_interval == 0 {
        (*rc).max_gf_interval =
            get_default_max_gf_interval((*oxcf).input_cfg.init_framerate, (*rc).min_gf_interval);
    }
    (*rc).avg_frame_low_motion = 0;
    (*rc).resize_state = ORIG;
    (*rc).resize_avg_qp = 0;
    (*rc).resize_buffer_underflow = 0;
    (*rc).resize_count = 0;
    (*rc).rtc_external_ratectrl = 0;
    (*rc).frame_level_fast_extra_bits = 0;
    (*rc).use_external_qp_one_pass = 0;
    (*rc).percent_blocks_inactive = 0;
    (*rc).force_max_q = 0;
    (*rc).postencode_drop = 0;
    (*rc).frames_since_scene_change = 0;
    (*rc).last_frame_low_source_sad = 0 as u32;
}
unsafe extern "C-unwind" fn check_buffer_below_thresh(
    cpi: *mut AV1_COMP,
    buffer_level: i64,
    drop_mark: i32,
) -> bool {
    let svc: *mut SVC = &raw mut (*cpi).svc;
    if (*(*cpi).ppi).use_svc == 0
        || (*cpi).svc.number_spatial_layers == 1
        || (*cpi).svc.framedrop_mode as u32 == AOM_LAYER_DROP as i32 as u32
    {
        return buffer_level <= drop_mark as i64;
    } else {
        let mut i: i32 = (*svc).spatial_layer_id;
        while i < (*svc).number_spatial_layers {
            let layer: i32 = i * (*svc).number_temporal_layers + (*svc).temporal_layer_id;
            let lc: *mut LAYER_CONTEXT =
                &raw mut *((*svc).layer_context).offset(layer as isize) as *mut LAYER_CONTEXT;
            let lrc: *mut PRIMARY_RATE_CONTROL = &raw mut (*lc).p_rc;
            if (*lc).target_bandwidth > 0 as i64 {
                let drop_thresh: i32 = (*cpi).oxcf.rc_cfg.drop_frames_water_mark;
                let drop_mark_layer: i32 =
                    (drop_thresh as i64 * (*lrc).optimal_buffer_level / 100 as i64) as i32;
                if (*lrc).buffer_level <= drop_mark_layer as i64 {
                    return 1 != 0;
                }
            }
            i += 1;
        }
        return 0 != 0;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_rc_drop_frame")]
pub unsafe extern "C-unwind" fn av1_rc_drop_frame(cpi: *mut AV1_COMP) -> i32 {
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let buffer_level: i64 = (*p_rc).buffer_level;
    if (*cpi).common.current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*(*cpi).ppi).use_svc != 0
            && (*((*cpi).svc.layer_context).offset((*cpi).svc.temporal_layer_id as isize))
                .is_key_frame
                != 0
        || (*oxcf).rc_cfg.drop_frames_water_mark == 0
        || (*rc).max_consec_drop > 0 && (*rc).drop_count_consec >= (*rc).max_consec_drop
    {
        return 0;
    } else {
        let svc: *mut SVC = &raw mut (*cpi).svc;
        if (*(*cpi).ppi).use_svc != 0
            && (*svc).spatial_layer_id > 0
            && (*svc).drop_spatial_layer[((*svc).spatial_layer_id - 1) as usize] as i32 != 0
            && (*svc).framedrop_mode as u32 == AOM_FULL_SUPERFRAME_DROP as i32 as u32
        {
            return 1;
        }
        if check_buffer_below_thresh(cpi, buffer_level, -1) {
            (*rc).drop_count_consec += 1;
            return 1;
        } else {
            let drop_mark: i32 = ((*oxcf).rc_cfg.drop_frames_water_mark as i64
                * (*p_rc).optimal_buffer_level
                / 100 as i64) as i32;
            let buffer_below_thresh: bool =
                check_buffer_below_thresh(cpi, buffer_level, drop_mark) as bool;
            if !buffer_below_thresh && (*rc).decimation_factor > 0 {
                (*rc).decimation_factor -= 1;
            } else if buffer_below_thresh as i32 != 0 && (*rc).decimation_factor == 0 {
                (*rc).decimation_factor = 1;
            }
            if (*rc).decimation_factor > 0 {
                if (*rc).decimation_count > 0 {
                    (*rc).decimation_count -= 1;
                    (*rc).drop_count_consec += 1;
                    return 1;
                } else {
                    (*rc).decimation_count = (*rc).decimation_factor;
                    return 0;
                }
            } else {
                (*rc).decimation_count = 0;
                return 0;
            }
        }
    };
}
unsafe extern "C-unwind" fn adjust_q_cbr(
    cpi: *const AV1_COMP,
    mut q: i32,
    active_worst_quality: i32,
    width: i32,
    height: i32,
) -> i32 {
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let cm: *const AV1_COMMON = &(*cpi).common;
    let svc: *const SVC = &(*cpi).svc;
    let refresh_frame: *const RefreshFrameInfo = &(*cpi).refresh_frame;
    let overshoot_buffer_low: bool = (*cpi).rc.rc_1_frame == -1
        && (*rc).frame_source_sad > 1000 as u64
        && (*p_rc).buffer_level < (*p_rc).optimal_buffer_level >> 1
        && (*rc).frames_since_key > 4;
    let mut max_delta_down: i32 = 0;
    let mut max_delta_up: i32 = if overshoot_buffer_low as i32 != 0 {
        120
    } else {
        20
    };
    let change_avg_frame_bandwidth: i32 =
        (abs((*rc).avg_frame_bandwidth - (*rc).prev_avg_frame_bandwidth) as f64
            > 0.1f64 * (*rc).avg_frame_bandwidth as f64) as i32;
    if (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
        && (*(*cpi).cyclic_refresh).apply_cyclic_refresh != 0
    {
        if (*cpi).is_screen_content_type != 0
            && (*(*cpi).cyclic_refresh).sb_index > (*(*cpi).cyclic_refresh).last_sb_index
        {
            max_delta_down = clamp((*rc).q_1_frame / 32, 1, 8);
        } else {
            max_delta_down = clamp((*rc).q_1_frame / 8, 1, 16);
        }
        if (*(*cpi).ppi).use_svc == 0 && (*cpi).is_screen_content_type != 0 {
            if (*p_rc).buffer_level > (*p_rc).optimal_buffer_level {
                max_delta_up = if 4 > max_delta_down {
                    4
                } else {
                    max_delta_down
                };
            } else if !overshoot_buffer_low {
                max_delta_up = if 8 > max_delta_down {
                    8
                } else {
                    max_delta_down
                };
            }
        }
    } else {
        max_delta_down = if (*cpi).is_screen_content_type != 0 {
            clamp((*rc).q_1_frame / 16, 1, 8)
        } else {
            clamp((*rc).q_1_frame / 8, 1, 16)
        };
    }
    if (*cpi).sf.rt_sf.rc_faster_convergence_static == 1
        && (*cpi).sf.rt_sf.check_scene_detection != 0
        && (*rc).frame_source_sad == 0 as u64
        && (*rc).static_since_last_scene_change != 0
        && (*p_rc).buffer_level > (*p_rc).optimal_buffer_level >> 1
        && (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
        && (*(*cpi).cyclic_refresh).counter_encode_maxq_scene_change > 4
    {
        let mut qp_delta: i32 = 32;
        let mut qp_bias: i32 = 16;
        if (*p_rc).buffer_level > (*p_rc).optimal_buffer_level {
            qp_delta = 60;
            qp_bias = 32;
        }
        if (*cpi).rc.rc_1_frame == 1 {
            q = q - qp_bias;
        }
        max_delta_down = if max_delta_down > qp_delta {
            max_delta_down
        } else {
            qp_delta
        };
        max_delta_up = if max_delta_up < 4 { max_delta_up } else { 4 };
    }
    let change_target_bits_mb: i32 = (!((*cm).prev_frame).is_null()
        && (width != (*(*cm).prev_frame).width
            || height != (*(*cm).prev_frame).height
            || change_avg_frame_bandwidth != 0)) as i32;
    if frame_is_intra_only(cm) == 0
        && (*rc).frames_since_key > 1
        && (*rc).q_1_frame > 0
        && (*rc).q_2_frame > 0
        && ((*(*cpi).ppi).use_svc == 0
            || (*svc).current_superframe > (*svc).number_temporal_layers as u32)
        && change_target_bits_mb == 0
        && (*cpi).rc.rtc_external_ratectrl == 0
        && ((*cpi).oxcf.rc_cfg.gf_cbr_boost_pct == 0
            || !((*refresh_frame).alt_ref_frame as i32 != 0
                || (*refresh_frame).golden_frame as i32 != 0))
    {
        if (*rc).rc_1_frame * (*rc).rc_2_frame == -1
            && (*rc).q_1_frame != (*rc).q_2_frame
            && !overshoot_buffer_low
        {
            let qclamp: i32 = clamp(
                q,
                if (*rc).q_1_frame < (*rc).q_2_frame {
                    (*rc).q_1_frame
                } else {
                    (*rc).q_2_frame
                },
                if (*rc).q_1_frame > (*rc).q_2_frame {
                    (*rc).q_1_frame
                } else {
                    (*rc).q_2_frame
                },
            );
            if (*cpi).rc.rc_1_frame == -1 && q > qclamp && (*rc).frames_since_key > 10 {
                q = q + qclamp >> 1;
            } else {
                q = qclamp;
            }
        }
        if (*cpi).sf.rt_sf.check_scene_detection != 0
            && (*rc).prev_avg_source_sad > 0 as u64
            && (*rc).frames_since_key > 10
            && (*rc).frame_source_sad > 0 as u64
            && (*cpi).rc.rtc_external_ratectrl == 0
        {
            let bit_depth: i32 = (*(*cm).seq_params).bit_depth as i32;
            let delta: f64 =
                (*rc).avg_source_sad as f64 / (*rc).prev_avg_source_sad as f64 - 1.0f64;
            if delta < 0.0f64
                && (*p_rc).buffer_level > (*p_rc).optimal_buffer_level >> 2
                && q > (*rc).worst_quality >> 1
            {
                let q_adj_factor: f64 = 1.0f64 + 0.5f64 * tanh(4.0f64 * delta);
                let q_val: f64 = av1_convert_qindex_to_q(q, bit_depth as aom_bit_depth_t);
                q += av1_compute_qdelta(
                    rc,
                    q_val,
                    q_val * q_adj_factor,
                    bit_depth as aom_bit_depth_t,
                );
            } else if (*rc).q_1_frame - q > 0
                && delta > 0.1f64
                && (*p_rc).buffer_level
                    < (if (*p_rc).maximum_buffer_size < (*p_rc).optimal_buffer_level << 1 {
                        (*p_rc).maximum_buffer_size
                    } else {
                        (*p_rc).optimal_buffer_level << 1
                    })
            {
                q = 3 * q + (*rc).q_1_frame >> 2;
            }
        }
        if (*rc).q_1_frame - q > max_delta_down {
            q = (*rc).q_1_frame - max_delta_down;
        } else if q - (*rc).q_1_frame > max_delta_up {
            q = (*rc).q_1_frame + max_delta_up;
        }
    }
    if (*svc).number_temporal_layers > 1
        && (*svc).spatial_layer_id == 0
        && change_target_bits_mb == 0
        && (*cpi).rc.rtc_external_ratectrl == 0
        && (*cpi).oxcf.resize_cfg.resize_mode as i32 != RESIZE_DYNAMIC as i32
    {
        if (*svc).temporal_layer_id > 0 {
            let layer: i32 = 0 * (*svc).number_temporal_layers + 0;
            let lc: *mut LAYER_CONTEXT =
                &raw mut *((*svc).layer_context).offset(layer as isize) as *mut LAYER_CONTEXT;
            let last_qindex_tl0: i32 = if (*rc).frames_since_key < (*svc).number_temporal_layers {
                (*lc).p_rc.last_q[KEY_FRAME as i32 as usize]
            } else {
                (*lc).p_rc.last_q[INTER_FRAME as i32 as usize]
            };
            if (*rc).avg_frame_bandwidth < (*lc).rc.avg_frame_bandwidth && q < last_qindex_tl0 - 4 {
                q = last_qindex_tl0 - 4;
            }
        } else if (*cpi).svc.temporal_layer_id == 0
            && frame_is_intra_only(cm) == 0
            && (*p_rc).buffer_level > (*p_rc).optimal_buffer_level >> 2
            && (*rc).frame_source_sad < 100000 as u64
        {
            let delta_0: i32 = if (*svc).number_temporal_layers == 2 {
                4
            } else {
                10
            };
            q = q - delta_0;
        }
    }
    if (*(*cpi).ppi).use_svc == 0
        && !((*cm).prev_frame).is_null()
        && (width * height) as f64
            > 1.5f64 * (*(*cm).prev_frame).width as f64 * (*(*cm).prev_frame).height as f64
    {
        q = q + active_worst_quality >> 1;
    }
    if (*(*cpi).ppi).rtc_ref.bias_recovery_frame {
        let min_dist: i32 = av1_svc_get_min_ref_dist(cpi as *const AV1_COMP) as i32;
        q = q - (if min_dist < 20 { min_dist } else { 20 });
    }
    return clamp(q, (*cpi).rc.best_quality, (*cpi).rc.worst_quality);
}
static rate_factor_levels: [RATE_FACTOR_LEVEL; 7] = [
    KF_STD as i32 as RATE_FACTOR_LEVEL,
    INTER_NORMAL as i32 as RATE_FACTOR_LEVEL,
    GF_ARF_STD as i32 as RATE_FACTOR_LEVEL,
    GF_ARF_STD as i32 as RATE_FACTOR_LEVEL,
    INTER_NORMAL as i32 as RATE_FACTOR_LEVEL,
    INTER_NORMAL as i32 as RATE_FACTOR_LEVEL,
    GF_ARF_LOW as i32 as RATE_FACTOR_LEVEL,
];
unsafe extern "C-unwind" fn get_rate_factor_level(
    gf_group: *const GF_GROUP,
    gf_frame_index: i32,
) -> RATE_FACTOR_LEVEL {
    let update_type: FRAME_UPDATE_TYPE = (*gf_group).update_type[gf_frame_index as usize];
    if cfg!(debug_assertions) as i32 != 0 && !((update_type as i32) < FRAME_UPDATE_TYPES as i32) {
        crate::platform::ferrisma_assert_fail(
            b"update_type < FRAME_UPDATE_TYPES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            821 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"get_rate_factor_level\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return rate_factor_levels[update_type as usize];
}
unsafe extern "C-unwind" fn get_rate_correction_factor(
    cpi: *const AV1_COMP,
    width: i32,
    height: i32,
) -> f64 {
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let refresh_frame: *const RefreshFrameInfo = &(*cpi).refresh_frame;
    let mut rcf: f64 = 0.;
    let mut rate_correction_factors_kfstd: f64 = 0.;
    let mut rate_correction_factors_gfarfstd: f64 = 0.;
    let mut rate_correction_factors_internormal: f64 = 0.;
    rate_correction_factors_kfstd =
        if (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0 {
            (*rc).frame_level_rate_correction_factors[KF_STD as i32 as usize]
        } else {
            (*p_rc).rate_correction_factors[KF_STD as i32 as usize]
        };
    rate_correction_factors_gfarfstd =
        if (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0 {
            (*rc).frame_level_rate_correction_factors[GF_ARF_STD as i32 as usize]
        } else {
            (*p_rc).rate_correction_factors[GF_ARF_STD as i32 as usize]
        };
    rate_correction_factors_internormal =
        if (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0 {
            (*rc).frame_level_rate_correction_factors[INTER_NORMAL as i32 as usize]
        } else {
            (*p_rc).rate_correction_factors[INTER_NORMAL as i32 as usize]
        };
    if (*cpi).common.current_frame.frame_type as i32 == KEY_FRAME as i32 {
        rcf = rate_correction_factors_kfstd;
    } else if is_stat_consumption_stage(cpi) != 0 {
        let rf_lvl: RATE_FACTOR_LEVEL = get_rate_factor_level(
            &raw mut (*(*cpi).ppi).gf_group,
            (*cpi).gf_frame_index as i32,
        ) as RATE_FACTOR_LEVEL;
        let rate_correction_factors_rflvl: f64 =
            if (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0 {
                (*rc).frame_level_rate_correction_factors[rf_lvl as usize]
            } else {
                (*p_rc).rate_correction_factors[rf_lvl as usize]
            };
        rcf = rate_correction_factors_rflvl;
    } else if ((*refresh_frame).alt_ref_frame as i32 != 0
        || (*refresh_frame).golden_frame as i32 != 0)
        && (*rc).is_src_frame_alt_ref == 0
        && (*(*cpi).ppi).use_svc == 0
        && ((*cpi).oxcf.rc_cfg.mode as u32 != AOM_CBR as i32 as u32
            || (*cpi).oxcf.rc_cfg.gf_cbr_boost_pct > 20 as u32)
    {
        rcf = rate_correction_factors_gfarfstd;
    } else {
        rcf = rate_correction_factors_internormal;
    }
    rcf *= resize_rate_factor(&(*cpi).oxcf.frm_dim_cfg, width, height);
    return fclamp(rcf, MIN_BPB_FACTOR, MAX_BPB_FACTOR as f64);
}
unsafe extern "C-unwind" fn set_rate_correction_factor(
    cpi: *mut AV1_COMP,
    is_encode_stage: i32,
    mut factor: f64,
    width: i32,
    height: i32,
) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let refresh_frame: *const RefreshFrameInfo = &raw mut (*cpi).refresh_frame;
    let mut update_default_rcf: i32 = 1;
    factor /= resize_rate_factor(&raw mut (*cpi).oxcf.frm_dim_cfg, width, height);
    factor = fclamp(factor, MIN_BPB_FACTOR, MAX_BPB_FACTOR as f64);
    if (*cpi).common.current_frame.frame_type as i32 == KEY_FRAME as i32 {
        (*p_rc).rate_correction_factors[KF_STD as i32 as usize] = factor;
    } else if is_stat_consumption_stage(cpi) != 0 {
        let rf_lvl: RATE_FACTOR_LEVEL = get_rate_factor_level(
            &raw mut (*(*cpi).ppi).gf_group,
            (*cpi).gf_frame_index as i32,
        ) as RATE_FACTOR_LEVEL;
        if is_encode_stage != 0
            && (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0
        {
            (*rc).frame_level_rate_correction_factors[rf_lvl as usize] = factor;
            update_default_rcf = 0;
        }
        if update_default_rcf != 0 {
            (*p_rc).rate_correction_factors[rf_lvl as usize] = factor;
        }
    } else if ((*refresh_frame).alt_ref_frame as i32 != 0
        || (*refresh_frame).golden_frame as i32 != 0)
        && (*rc).is_src_frame_alt_ref == 0
        && (*(*cpi).ppi).use_svc == 0
        && ((*cpi).oxcf.rc_cfg.mode as u32 != AOM_CBR as i32 as u32
            || (*cpi).oxcf.rc_cfg.gf_cbr_boost_pct > 20 as u32)
    {
        (*p_rc).rate_correction_factors[GF_ARF_STD as i32 as usize] = factor;
    } else {
        if is_encode_stage != 0
            && (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0
        {
            (*rc).frame_level_rate_correction_factors[INTER_NORMAL as i32 as usize] = factor;
            update_default_rcf = 0;
        }
        if update_default_rcf != 0 {
            (*p_rc).rate_correction_factors[INTER_NORMAL as i32 as usize] = factor;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_rc_update_rate_correction_factors"
)]
pub unsafe extern "C-unwind" fn av1_rc_update_rate_correction_factors(
    cpi: *mut AV1_COMP,
    is_encode_stage: i32,
    width: i32,
    height: i32,
) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let mut correction_factor: f64 = 1.0f64;
    let mut rate_correction_factor: f64 = get_rate_correction_factor(cpi, width, height);
    let mut adjustment_limit: f64 = 0.;
    let mut projected_size_based_on_q: i32 = 0;
    let cyclic_refresh_active: i32 = ((*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
        && (*cpi).common.seg.enabled as i32 != 0) as i32;
    if (*cpi).rc.is_src_frame_alt_ref != 0 {
        return;
    }
    if (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
        && (*cpi).sf.rt_sf.overshoot_detection_cbr as i32 == FAST_DETECTION_MAXQ as i32
        && (*cpi).rc.high_source_sad != 0
        && (*(*cpi).cyclic_refresh).counter_encode_maxq_scene_change == 0
        && frame_is_intra_only(cm) == 0
        && (*(*cpi).ppi).use_svc == 0
    {
        (*cpi).rc.q_2_frame = (*cm).quant_params.base_qindex;
        (*cpi).rc.q_1_frame = (*cm).quant_params.base_qindex;
        (*cpi).rc.rc_2_frame = 0;
        (*cpi).rc.rc_1_frame = 0;
        return;
    }
    if cyclic_refresh_active != 0 {
        projected_size_based_on_q =
            av1_cyclic_refresh_estimate_bits_at_q(cpi, rate_correction_factor);
    } else {
        projected_size_based_on_q =
            av1_estimate_bits_at_q(cpi, (*cm).quant_params.base_qindex, rate_correction_factor);
    }
    if projected_size_based_on_q > FRAME_OVERHEAD_BITS {
        correction_factor =
            (*cpi).rc.projected_frame_size as f64 / projected_size_based_on_q as f64;
    }
    correction_factor = if correction_factor > 0.25f64 {
        correction_factor
    } else {
        0.25f64
    };
    (*cpi).rc.q_2_frame = (*cpi).rc.q_1_frame;
    (*cpi).rc.q_1_frame = (*cm).quant_params.base_qindex;
    (*cpi).rc.rc_2_frame = (*cpi).rc.rc_1_frame;
    if correction_factor > 1.1f64 {
        (*cpi).rc.rc_1_frame = -1;
    } else if correction_factor < 0.9f64 {
        (*cpi).rc.rc_1_frame = 1;
    } else {
        (*cpi).rc.rc_1_frame = 0;
    }
    if correction_factor > 0.0f64 {
        if (*cpi).is_screen_content_type != 0 {
            adjustment_limit = 0.25f64
                + 0.5f64
                    * (if 0.5f64 < fabs(log10(correction_factor)) {
                        0.5f64
                    } else {
                        fabs(log10(correction_factor))
                    });
        } else {
            adjustment_limit = 0.25f64
                + 0.75f64
                    * (if 0.5f64 < fabs(log10(correction_factor)) {
                        0.5f64
                    } else {
                        fabs(log10(correction_factor))
                    });
        }
    } else {
        adjustment_limit = 0.75f64;
    }
    if cyclic_refresh_active != 0 && (*cpi).rc.this_frame_target > 0 {
        let cr: *mut CYCLIC_REFRESH = (*cpi).cyclic_refresh;
        if correction_factor > 1.25f64 {
            (*cr).percent_refresh_adjustment = if (*cr).percent_refresh_adjustment - 1 > -5 {
                (*cr).percent_refresh_adjustment - 1
            } else {
                -5
            };
            (*cr).rate_ratio_qdelta_adjustment =
                if (*cr).rate_ratio_qdelta_adjustment - 0.05f64 > -0.0f64 {
                    (*cr).rate_ratio_qdelta_adjustment - 0.05f64
                } else {
                    -0.0f64
                };
        } else if correction_factor < 0.5f64 {
            (*cr).percent_refresh_adjustment = if ((*cr).percent_refresh_adjustment + 1) < 5 {
                (*cr).percent_refresh_adjustment + 1
            } else {
                5
            };
            (*cr).rate_ratio_qdelta_adjustment =
                if (*cr).rate_ratio_qdelta_adjustment + 0.05f64 < 0.25f64 {
                    (*cr).rate_ratio_qdelta_adjustment + 0.05f64
                } else {
                    0.25f64
                };
        }
    }
    if correction_factor > 1.01f64 {
        correction_factor = 1.0f64 + (correction_factor - 1.0f64) * adjustment_limit;
        rate_correction_factor = rate_correction_factor * correction_factor;
        if rate_correction_factor > MAX_BPB_FACTOR as f64 {
            rate_correction_factor = MAX_BPB_FACTOR as f64;
        }
    } else if correction_factor < 0.99f64 {
        correction_factor = 1.0f64 / correction_factor;
        correction_factor = 1.0f64 + (correction_factor - 1.0f64) * adjustment_limit;
        correction_factor = 1.0f64 / correction_factor;
        rate_correction_factor = rate_correction_factor * correction_factor;
        if rate_correction_factor < MIN_BPB_FACTOR {
            rate_correction_factor = MIN_BPB_FACTOR;
        }
    }
    set_rate_correction_factor(cpi, is_encode_stage, rate_correction_factor, width, height);
}
unsafe extern "C-unwind" fn get_bits_per_mb(
    cpi: *const AV1_COMP,
    use_cyclic_refresh: i32,
    correction_factor: f64,
    q: i32,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    return if use_cyclic_refresh != 0 {
        av1_cyclic_refresh_rc_bits_per_mb(cpi as *const AV1_COMP, q, correction_factor)
    } else {
        av1_rc_bits_per_mb(
            cpi,
            (*cm).current_frame.frame_type,
            q,
            correction_factor,
            (*cpi).sf.hl_sf.accurate_bit_estimate,
        )
    };
}
unsafe extern "C-unwind" fn find_closest_qindex_by_rate(
    desired_bits_per_mb: i32,
    cpi: *const AV1_COMP,
    correction_factor: f64,
    best_qindex: i32,
    worst_qindex: i32,
) -> i32 {
    let use_cyclic_refresh: i32 = ((*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
        && (*(*cpi).cyclic_refresh).apply_cyclic_refresh != 0)
        as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(best_qindex <= worst_qindex) {
        crate::platform::ferrisma_assert_fail(
            b"best_qindex <= worst_qindex\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            1096 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"find_closest_qindex_by_rate\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut low: i32 = best_qindex;
    let mut high: i32 = worst_qindex;
    while low < high {
        let mid: i32 = low + high >> 1;
        let mid_bits_per_mb: i32 =
            get_bits_per_mb(cpi, use_cyclic_refresh, correction_factor, mid) as i32;
        if mid_bits_per_mb > desired_bits_per_mb {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && !(low == high) {
        crate::platform::ferrisma_assert_fail(
            b"low == high\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            1109 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"find_closest_qindex_by_rate\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let curr_q: i32 = low;
    let curr_bits_per_mb: i32 =
        get_bits_per_mb(cpi, use_cyclic_refresh, correction_factor, curr_q) as i32;
    let curr_bit_diff: i32 = if curr_bits_per_mb <= desired_bits_per_mb {
        desired_bits_per_mb - curr_bits_per_mb
    } else {
        i32::MAX
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(curr_bit_diff != 2147483647 && curr_bit_diff >= 0 || curr_q == worst_qindex)
    {
        crate::platform::ferrisma_assert_fail(
            b"(curr_bit_diff != INT_MAX && curr_bit_diff >= 0) || curr_q == worst_qindex\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            1119 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"find_closest_qindex_by_rate\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let prev_q: i32 = curr_q - 1;
    let mut prev_bit_diff: i32 = 0;
    if curr_bit_diff == i32::MAX || curr_q == best_qindex {
        prev_bit_diff = i32::MAX;
    } else {
        let prev_bits_per_mb: i32 =
            get_bits_per_mb(cpi, use_cyclic_refresh, correction_factor, prev_q) as i32;
        if cfg!(debug_assertions) as i32 != 0 && !(prev_bits_per_mb > desired_bits_per_mb) {
            crate::platform::ferrisma_assert_fail(
                b"prev_bits_per_mb > desired_bits_per_mb\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
                1129 as u32,
                (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                    *b"find_closest_qindex_by_rate\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        prev_bit_diff = prev_bits_per_mb - desired_bits_per_mb;
    }
    return if curr_bit_diff <= prev_bit_diff {
        curr_q
    } else {
        prev_q
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_rc_regulate_q")]
pub unsafe extern "C-unwind" fn av1_rc_regulate_q(
    cpi: *const AV1_COMP,
    target_bits_per_frame: i32,
    active_best_quality: i32,
    active_worst_quality: i32,
    width: i32,
    height: i32,
) -> i32 {
    let MBs: i32 = av1_get_MBs(width, height) as i32;
    let correction_factor: f64 = get_rate_correction_factor(cpi, width, height) as f64;
    let target_bits_per_mb: i32 =
        ((target_bits_per_frame as u64) << BPER_MB_NORMBITS).wrapping_div(MBs as u64) as i32;
    let q: i32 = find_closest_qindex_by_rate(
        target_bits_per_mb,
        cpi,
        correction_factor,
        active_best_quality,
        active_worst_quality,
    );
    if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CBR as i32 as u32 && has_no_stats_stage(cpi) != 0 {
        return adjust_q_cbr(cpi, q, active_worst_quality, width, height);
    }
    return q;
}
unsafe extern "C-unwind" fn get_active_quality(
    q: i32,
    gfu_boost: i32,
    low: i32,
    high: i32,
    low_motion_minq: *mut i32,
    high_motion_minq: *mut i32,
) -> i32 {
    if gfu_boost > high {
        return *low_motion_minq.offset(q as isize);
    } else if gfu_boost < low {
        return *high_motion_minq.offset(q as isize);
    } else {
        let gap: i32 = high - low;
        let offset: i32 = high - gfu_boost;
        let qdiff: i32 = *high_motion_minq.offset(q as isize) - *low_motion_minq.offset(q as isize);
        let adjustment: i32 = (offset * qdiff + (gap >> 1)) / gap;
        return *low_motion_minq.offset(q as isize) + adjustment;
    };
}
static gfboost_thresh: [i32; 3] = [4000, 4000, 3000];
unsafe extern "C-unwind" fn get_kf_active_quality(
    p_rc: *const PRIMARY_RATE_CONTROL,
    q: i32,
    bit_depth: aom_bit_depth_t,
    res_idx: i32,
    rtc_mode: bool,
) -> i32 {
    let mut kf_low_motion_minq: *mut i32 = 0 as *mut i32;
    let mut kf_high_motion_minq: *mut i32 = 0 as *mut i32;
    match bit_depth as u32 {
        8 => {
            kf_low_motion_minq = (kf_low_motion_minq_8[rtc_mode as usize]
                [(res_idx > 1) as i32 as usize])
                .as_mut_ptr();
        }
        10 => {
            kf_low_motion_minq = (kf_low_motion_minq_10[rtc_mode as usize]
                [(res_idx > 1) as i32 as usize])
                .as_mut_ptr();
        }
        12 => {
            kf_low_motion_minq = (kf_low_motion_minq_12[rtc_mode as usize]
                [(res_idx > 1) as i32 as usize])
                .as_mut_ptr();
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10\" \" or AOM_BITS_12\"\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1178 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"get_kf_active_quality\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            kf_low_motion_minq = 0 as *mut i32;
        }
    }
    match bit_depth as u32 {
        8 => {
            kf_high_motion_minq = (kf_high_motion_minq_8[rtc_mode as usize]
                [(res_idx > 1) as i32 as usize])
                .as_mut_ptr();
        }
        10 => {
            kf_high_motion_minq = (kf_high_motion_minq_10[rtc_mode as usize]
                [(res_idx > 1) as i32 as usize])
                .as_mut_ptr();
        }
        12 => {
            kf_high_motion_minq = (kf_high_motion_minq_12[rtc_mode as usize]
                [(res_idx > 1) as i32 as usize])
                .as_mut_ptr();
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10\" \" or AOM_BITS_12\"\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1179 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"get_kf_active_quality\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            kf_high_motion_minq = 0 as *mut i32;
        }
    }
    let kf_low_local: i32 = if rtc_mode as i32 != 0 {
        kf_low_rtc
    } else {
        kf_low
    };
    let kf_high_local: i32 = if rtc_mode as i32 != 0 {
        kf_high_rtc
    } else {
        kf_high
    };
    return get_active_quality(
        q,
        (*p_rc).kf_boost,
        kf_low_local,
        kf_high_local,
        kf_low_motion_minq,
        kf_high_motion_minq,
    );
}
unsafe extern "C-unwind" fn get_gf_active_quality_no_rc(
    p_rc: *const PRIMARY_RATE_CONTROL,
    q: i32,
    bit_depth: aom_bit_depth_t,
    res_idx: i32,
    rtc_mode: bool,
) -> i32 {
    let mut arfgf_low_motion_minq: *mut i32 = 0 as *mut i32;
    let mut arfgf_high_motion_minq: *mut i32 = 0 as *mut i32;
    match bit_depth as u32 {
        8 => {
            arfgf_low_motion_minq = (arfgf_low_motion_minq_8[rtc_mode as usize]
                [(res_idx > 1) as i32 as usize])
                .as_mut_ptr();
        }
        10 => {
            arfgf_low_motion_minq = (arfgf_low_motion_minq_10[rtc_mode as usize]
                [(res_idx > 1) as i32 as usize])
                .as_mut_ptr();
        }
        12 => {
            arfgf_low_motion_minq = (arfgf_low_motion_minq_12[rtc_mode as usize]
                [(res_idx > 1) as i32 as usize])
                .as_mut_ptr();
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10\" \" or AOM_BITS_12\"\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1193 as u32,
                    (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                        *b"get_gf_active_quality_no_rc\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            arfgf_low_motion_minq = 0 as *mut i32;
        }
    }
    match bit_depth as u32 {
        8 => {
            arfgf_high_motion_minq = (arfgf_high_motion_minq_8[rtc_mode as usize]
                [(res_idx > 1) as i32 as usize])
                .as_mut_ptr();
        }
        10 => {
            arfgf_high_motion_minq = (arfgf_high_motion_minq_10[rtc_mode as usize]
                [(res_idx > 1) as i32 as usize])
                .as_mut_ptr();
        }
        12 => {
            arfgf_high_motion_minq = (arfgf_high_motion_minq_12[rtc_mode as usize]
                [(res_idx > 1) as i32 as usize])
                .as_mut_ptr();
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10\" \" or AOM_BITS_12\"\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1194 as u32,
                    (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                        *b"get_gf_active_quality_no_rc\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            arfgf_high_motion_minq = 0 as *mut i32;
        }
    }
    let mut gf_low_local: i32 = 0;
    let mut gf_high_local: i32 = 0;
    if !rtc_mode {
        gf_low_local = if (*p_rc).gfu_boost_average < gfboost_thresh[res_idx as usize] {
            gf_low_1
        } else {
            gf_low_2
        };
        gf_high_local = if (*p_rc).gfu_boost_average < gfboost_thresh[res_idx as usize] {
            gf_high_1
        } else {
            gf_high_2
        };
    } else {
        gf_low_local = gf_low_rtc;
        gf_high_local = gf_high_rtc;
    }
    return get_active_quality(
        q,
        (*p_rc).gfu_boost,
        gf_low_local,
        gf_high_local,
        arfgf_low_motion_minq,
        arfgf_high_motion_minq,
    );
}
unsafe extern "C-unwind" fn get_gf_active_quality(
    p_rc: *const PRIMARY_RATE_CONTROL,
    q: i32,
    bit_depth: aom_bit_depth_t,
    res_idx: i32,
    rtc_mode: bool,
) -> i32 {
    return get_gf_active_quality_no_rc(p_rc, q, bit_depth, res_idx, rtc_mode);
}
unsafe extern "C-unwind" fn get_gf_high_motion_quality(
    q: i32,
    bit_depth: aom_bit_depth_t,
    res_idx: i32,
    rtc_mode: bool,
) -> i32 {
    let mut arfgf_high_motion_minq: *mut i32 = 0 as *mut i32;
    match bit_depth as u32 {
        8 => {
            arfgf_high_motion_minq = (arfgf_high_motion_minq_8[rtc_mode as usize]
                [(res_idx > 1) as i32 as usize])
                .as_mut_ptr();
        }
        10 => {
            arfgf_high_motion_minq = (arfgf_high_motion_minq_10[rtc_mode as usize]
                [(res_idx > 1) as i32 as usize])
                .as_mut_ptr();
        }
        12 => {
            arfgf_high_motion_minq = (arfgf_high_motion_minq_12[rtc_mode as usize]
                [(res_idx > 1) as i32 as usize])
                .as_mut_ptr();
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10\" \" or AOM_BITS_12\"\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1222 as u32,
                    (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                        *b"get_gf_high_motion_quality\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            arfgf_high_motion_minq = 0 as *mut i32;
        }
    }
    return *arfgf_high_motion_minq.offset(q as isize);
}
unsafe extern "C-unwind" fn calc_active_worst_quality_no_stats_vbr(cpi: *const AV1_COMP) -> i32 {
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let refresh_frame: *const RefreshFrameInfo = &(*cpi).refresh_frame;
    let curr_frame: u32 = (*cpi).common.current_frame.frame_number;
    let mut active_worst_quality: i32 = 0;
    let mut last_q_key_frame: i32 = 0;
    let mut last_q_inter_frame: i32 = 0;
    last_q_key_frame = (*p_rc).last_q[KEY_FRAME as i32 as usize];
    last_q_inter_frame = (*p_rc).last_q[INTER_FRAME as i32 as usize];
    if (*cpi).common.current_frame.frame_type as i32 == KEY_FRAME as i32 {
        active_worst_quality = if curr_frame == 0 as u32 {
            (*rc).worst_quality
        } else {
            last_q_key_frame * 2
        };
    } else if (*rc).is_src_frame_alt_ref == 0
        && ((*refresh_frame).golden_frame as i32 != 0
            || (*refresh_frame).bwd_ref_frame as i32 != 0
            || (*refresh_frame).alt_ref_frame as i32 != 0)
    {
        active_worst_quality = if curr_frame == 1 as u32 {
            last_q_key_frame * 5 / 4
        } else {
            last_q_inter_frame
        };
    } else {
        active_worst_quality = if curr_frame == 1 as u32 {
            last_q_key_frame * 2
        } else {
            last_q_inter_frame * 2
        };
    }
    return if active_worst_quality < (*rc).worst_quality {
        active_worst_quality
    } else {
        (*rc).worst_quality
    };
}
unsafe extern "C-unwind" fn calc_active_worst_quality_no_stats_cbr(cpi: *const AV1_COMP) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let svc: *const SVC = &(*cpi).svc;
    let num_frames_weight_key: u32 = (5 * (*cpi).svc.number_temporal_layers) as u32;
    let critical_level: i64 = (*p_rc).optimal_buffer_level >> 3;
    let mut buff_lvl_step: i64 = 0 as i64;
    let mut adjustment: i32 = 0;
    let mut active_worst_quality: i32 = 0;
    let mut ambient_qp: i32 = 0;
    if frame_is_intra_only(cm) != 0 {
        if (*cpi).sf.rt_sf.rc_compute_spatial_var_sc_kf != 0
            && (*svc).number_spatial_layers == 1
            && (*rc).frame_spatial_variance < 1000 as u64
            && (*p_rc).buffer_level > (*p_rc).optimal_buffer_level
            && (*p_rc).optimal_buffer_level > ((*rc).avg_frame_bandwidth << 3) as i64
            && (*rc).last_encoded_size_keyframe < (*rc).last_target_size_keyframe << 3
        {
            if (*p_rc).buffer_level > 9 as i64 * (*p_rc).optimal_buffer_level >> 3 {
                ambient_qp = (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize];
            } else {
                ambient_qp = (*rc).worst_quality
                    + (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize]
                    >> 1;
            }
            return if (*rc).worst_quality
                < (if ambient_qp > (*rc).best_quality {
                    ambient_qp
                } else {
                    (*rc).best_quality
                }) {
                (*rc).worst_quality
            } else if ambient_qp > (*rc).best_quality {
                ambient_qp
            } else {
                (*rc).best_quality
            };
        } else {
            return (*rc).worst_quality;
        }
    }
    let mut avg_qindex_key: i32 = (*p_rc).avg_frame_qindex[KEY_FRAME as i32 as usize];
    if (*svc).number_temporal_layers > 1 {
        let layer: i32 = 0 * (*svc).number_temporal_layers + 0;
        let lc: *const LAYER_CONTEXT =
            &raw mut *((*svc).layer_context).offset(layer as isize) as *mut LAYER_CONTEXT;
        let lp_rc: *const PRIMARY_RATE_CONTROL = &(*lc).p_rc;
        avg_qindex_key = if (*lp_rc).avg_frame_qindex[KEY_FRAME as i32 as usize]
            < (*lp_rc).last_q[KEY_FRAME as i32 as usize]
        {
            (*lp_rc).avg_frame_qindex[KEY_FRAME as i32 as usize]
        } else {
            (*lp_rc).last_q[KEY_FRAME as i32 as usize]
        };
    }
    if (*svc).temporal_layer_id > 0 && (*rc).frames_since_key < 2 * (*svc).number_temporal_layers {
        ambient_qp = avg_qindex_key;
    } else {
        ambient_qp = if (*cm).current_frame.frame_number < num_frames_weight_key {
            if (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] < avg_qindex_key {
                (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize]
            } else {
                avg_qindex_key
            }
        } else {
            (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize]
        };
    }
    ambient_qp = if (*rc).worst_quality < ambient_qp {
        (*rc).worst_quality
    } else {
        ambient_qp
    };
    if (*p_rc).buffer_level > (*p_rc).optimal_buffer_level {
        let mut max_adjustment_down: i32 = 0;
        if (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
            && (*(*cpi).ppi).use_svc == 0
            && (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32
        {
            active_worst_quality = if (*rc).worst_quality < ambient_qp {
                (*rc).worst_quality
            } else {
                ambient_qp
            };
            max_adjustment_down = if 4 < active_worst_quality / 16 {
                4
            } else {
                active_worst_quality / 16
            };
        } else {
            active_worst_quality = if (*rc).worst_quality < ambient_qp * 5 / 4 {
                (*rc).worst_quality
            } else {
                ambient_qp * 5 / 4
            };
            max_adjustment_down = active_worst_quality / 3;
        }
        if max_adjustment_down != 0 {
            buff_lvl_step = ((*p_rc).maximum_buffer_size - (*p_rc).optimal_buffer_level)
                / max_adjustment_down as i64;
            if buff_lvl_step != 0 {
                adjustment =
                    (((*p_rc).buffer_level - (*p_rc).optimal_buffer_level) / buff_lvl_step) as i32;
            }
            active_worst_quality -= adjustment;
        }
    } else if (*p_rc).buffer_level > critical_level {
        active_worst_quality = if (*rc).worst_quality < ambient_qp {
            (*rc).worst_quality
        } else {
            ambient_qp
        };
        if critical_level != 0 {
            buff_lvl_step = (*p_rc).optimal_buffer_level - critical_level;
            if buff_lvl_step != 0 {
                adjustment = (((*rc).worst_quality - ambient_qp) as i64
                    * ((*p_rc).optimal_buffer_level - (*p_rc).buffer_level)
                    / buff_lvl_step) as i32;
            }
            active_worst_quality += adjustment;
        }
    } else {
        active_worst_quality = (*rc).worst_quality;
    }
    return active_worst_quality;
}
unsafe extern "C-unwind" fn calc_active_best_quality_no_stats_cbr(
    cpi: *const AV1_COMP,
    active_worst_quality: i32,
    width: i32,
    height: i32,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let refresh_frame: *const RefreshFrameInfo = &(*cpi).refresh_frame;
    let current_frame: *const CurrentFrame = &(*cm).current_frame;
    let mut rtc_minq: *mut i32 = 0 as *mut i32;
    let bit_depth: i32 = (*(*cm).seq_params).bit_depth as i32;
    let mut active_best_quality: i32 = (*rc).best_quality;
    match bit_depth {
        8 => {
            rtc_minq = core::ptr::addr_of_mut!(rtc_minq_8).cast::<i32>();
        }
        10 => {
            rtc_minq = core::ptr::addr_of_mut!(rtc_minq_10).cast::<i32>();
        }
        12 => {
            rtc_minq = core::ptr::addr_of_mut!(rtc_minq_12).cast::<i32>();
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10\" \" or AOM_BITS_12\"\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1380 as u32,
                    (::core::mem::transmute::<[u8; 38], [core::ffi::c_char; 38]>(
                        *b"calc_active_best_quality_no_stats_cbr\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            rtc_minq = 0 as *mut i32;
        }
    }
    let is_608p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 608) as i32;
    let is_480p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 480) as i32;
    let res_idx: i32 = is_480p_or_larger + is_608p_or_larger;
    let rtc_mode: bool = (*cpi).oxcf.mode as i32 == REALTIME as i32;
    if frame_is_intra_only(cm) != 0 {
        if (*p_rc).this_key_frame_forced != 0 {
            let qindex: i32 = (*p_rc).last_boosted_qindex;
            let last_boosted_q: f64 = av1_convert_qindex_to_q(qindex, bit_depth as aom_bit_depth_t);
            let delta_qindex: i32 = av1_compute_qdelta(
                rc,
                last_boosted_q,
                last_boosted_q * 0.75f64,
                bit_depth as aom_bit_depth_t,
            );
            active_best_quality = if qindex + delta_qindex > (*rc).best_quality {
                qindex + delta_qindex
            } else {
                (*rc).best_quality
            };
        } else if (*current_frame).frame_number > 0 as u32 {
            let mut q_adj_factor: f64 = 1.0f64;
            let mut q_val: f64 = 0.;
            active_best_quality = get_kf_active_quality(
                p_rc,
                (*p_rc).avg_frame_qindex[KEY_FRAME as i32 as usize],
                bit_depth as aom_bit_depth_t,
                res_idx,
                rtc_mode,
            );
            if width * height <= 352 * 288 {
                q_adj_factor -= 0.25f64;
            }
            q_val = av1_convert_qindex_to_q(active_best_quality, bit_depth as aom_bit_depth_t);
            active_best_quality += av1_compute_qdelta(
                rc,
                q_val,
                q_val * q_adj_factor,
                bit_depth as aom_bit_depth_t,
            );
        }
    } else if (*rc).is_src_frame_alt_ref == 0
        && (*(*cpi).ppi).use_svc == 0
        && (*cpi).oxcf.rc_cfg.gf_cbr_boost_pct != 0
        && ((*refresh_frame).golden_frame as i32 != 0 || (*refresh_frame).alt_ref_frame as i32 != 0)
    {
        let mut q: i32 = active_worst_quality;
        if (*rc).frames_since_key > 1
            && (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] < active_worst_quality
        {
            q = (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize];
        }
        active_best_quality =
            get_gf_active_quality(p_rc, q, bit_depth as aom_bit_depth_t, res_idx, rtc_mode);
    } else {
        let frame_type: FRAME_TYPE = (if (*current_frame).frame_number > 1 as u32 {
            INTER_FRAME as i32
        } else {
            KEY_FRAME as i32
        }) as FRAME_TYPE;
        if (*p_rc).avg_frame_qindex[frame_type as usize] < active_worst_quality {
            active_best_quality =
                *rtc_minq.offset((*p_rc).avg_frame_qindex[frame_type as usize] as isize);
        } else {
            active_best_quality = *rtc_minq.offset(active_worst_quality as isize);
        }
    }
    return active_best_quality;
}
unsafe extern "C-unwind" fn rc_pick_q_and_bounds_no_stats_cbr(
    cpi: *const AV1_COMP,
    width: i32,
    height: i32,
    bottom_index: *mut i32,
    top_index: *mut i32,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let current_frame: *const CurrentFrame = &(*cm).current_frame;
    let mut q: i32 = 0;
    let mut active_worst_quality: i32 = calc_active_worst_quality_no_stats_cbr(cpi);
    let mut active_best_quality: i32 =
        calc_active_best_quality_no_stats_cbr(cpi, active_worst_quality, width, height);
    if cfg!(debug_assertions) as i32 != 0 && has_no_stats_stage(cpi) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"has_no_stats_stage(cpi)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            1490 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"rc_pick_q_and_bounds_no_stats_cbr\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*cpi).oxcf.rc_cfg.mode as u32 == AOM_CBR as i32 as u32)
    {
        crate::platform::ferrisma_assert_fail(
            b"cpi->oxcf.rc_cfg.mode == AOM_CBR\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            1491 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"rc_pick_q_and_bounds_no_stats_cbr\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    active_best_quality = clamp(active_best_quality, (*rc).best_quality, (*rc).worst_quality);
    active_worst_quality = clamp(
        active_worst_quality,
        active_best_quality,
        (*rc).worst_quality,
    );
    *top_index = active_worst_quality;
    *bottom_index = active_best_quality;
    if (*current_frame).frame_type as i32 == KEY_FRAME as i32
        && (*p_rc).this_key_frame_forced == 0
        && (*current_frame).frame_number != 0 as u32
    {
        let mut qdelta: i32 = 0;
        qdelta = av1_compute_qdelta_by_rate(
            cpi,
            (*current_frame).frame_type,
            active_worst_quality,
            2.0f64,
        );
        *top_index = active_worst_quality + qdelta;
        *top_index = if *top_index > *bottom_index {
            *top_index
        } else {
            *bottom_index
        };
    }
    q = av1_rc_regulate_q(
        cpi,
        (*rc).this_frame_target,
        active_best_quality,
        active_worst_quality,
        width,
        height,
    );
    if q > *top_index {
        if (*rc).this_frame_target >= (*rc).max_frame_bandwidth {
            *top_index = q;
        } else {
            q = *top_index;
        }
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(*top_index <= (*rc).worst_quality && *top_index >= (*rc).best_quality)
    {
        crate::platform::ferrisma_assert_fail(
            b"*top_index <= rc->worst_quality && *top_index >= rc->best_quality\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            1528 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"rc_pick_q_and_bounds_no_stats_cbr\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(*bottom_index <= (*rc).worst_quality && *bottom_index >= (*rc).best_quality)
    {
        crate::platform::ferrisma_assert_fail(
            b"*bottom_index <= rc->worst_quality && *bottom_index >= rc->best_quality\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            1530 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"rc_pick_q_and_bounds_no_stats_cbr\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(q <= (*rc).worst_quality && q >= (*rc).best_quality)
    {
        crate::platform::ferrisma_assert_fail(
            b"q <= rc->worst_quality && q >= rc->best_quality\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            1531 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"rc_pick_q_and_bounds_no_stats_cbr\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return q;
}
unsafe extern "C-unwind" fn gf_group_pyramid_level(
    gf_group: *const GF_GROUP,
    gf_index: i32,
) -> i32 {
    return (*gf_group).layer_depth[gf_index as usize];
}
unsafe extern "C-unwind" fn get_active_cq_level(
    rc: *const RATE_CONTROL,
    p_rc: *const PRIMARY_RATE_CONTROL,
    oxcf: *const AV1EncoderConfig,
    intra_only: i32,
    superres_mode: aom_superres_mode,
    superres_denom: i32,
) -> i32 {
    let rc_cfg: *const RateControlCfg = &(*oxcf).rc_cfg;
    static cq_adjust_threshold: f64 = 0.1f64;
    let mut active_cq_level: i32 = (*rc_cfg).cq_level;
    if (*rc_cfg).mode as u32 == AOM_CQ as i32 as u32 || (*rc_cfg).mode as u32 == AOM_Q as i32 as u32
    {
        if (superres_mode as u32 == AOM_SUPERRES_QTHRESH as i32 as u32
            || superres_mode as u32 == AOM_SUPERRES_AUTO as i32 as u32)
            && superres_denom != SCALE_NUMERATOR
        {
            let mut mult: i32 = SUPERRES_QADJ_PER_DENOM_KEYFRAME_SOLO;
            if intra_only != 0 && (*rc).frames_to_key <= 1 {
                mult = 0;
            } else if intra_only != 0 {
                mult = SUPERRES_QADJ_PER_DENOM_KEYFRAME;
            } else {
                mult = SUPERRES_QADJ_PER_DENOM_ARFFRAME;
            }
            active_cq_level = if active_cq_level - (superres_denom - 8) * mult > 0 {
                active_cq_level - (superres_denom - 8) * mult
            } else {
                0
            };
        }
    }
    if (*rc_cfg).mode as u32 == AOM_CQ as i32 as u32 && (*p_rc).total_target_bits > 0 as i64 {
        let x: f64 = (*p_rc).total_actual_bits as f64 / (*p_rc).total_target_bits as f64;
        if x < cq_adjust_threshold {
            active_cq_level = (active_cq_level as f64 * x / cq_adjust_threshold) as i32;
        }
    }
    return active_cq_level;
}
unsafe extern "C-unwind" fn rc_pick_q_and_bounds_no_stats(
    cpi: *const AV1_COMP,
    width: i32,
    height: i32,
    bottom_index: *mut i32,
    top_index: *mut i32,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let current_frame: *const CurrentFrame = &(*cm).current_frame;
    let oxcf: *const AV1EncoderConfig = &(*cpi).oxcf;
    let refresh_frame: *const RefreshFrameInfo = &(*cpi).refresh_frame;
    let rc_mode: aom_rc_mode = (*oxcf).rc_cfg.mode;
    let is_608p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 608) as i32;
    let is_480p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 480) as i32;
    let res_idx: i32 = is_480p_or_larger + is_608p_or_larger;
    let rtc_mode: bool = (*cpi).oxcf.mode as i32 == REALTIME as i32;
    if cfg!(debug_assertions) as i32 != 0 && has_no_stats_stage(cpi) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"has_no_stats_stage(cpi)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            1605 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"rc_pick_q_and_bounds_no_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(rc_mode as u32 == AOM_VBR as i32 as u32
            || 0 == 0 && rc_mode as u32 == AOM_CQ as i32 as u32
            || rc_mode as u32 == AOM_Q as i32 as u32)
    {
        crate::platform::ferrisma_assert_fail(
            b"rc_mode == AOM_VBR || (!USE_UNRESTRICTED_Q_IN_CQ_MODE && rc_mode == AOM_CQ) || rc_mode == AOM_Q\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8
                as *const core::ffi::c_char,
            1608 as u32,
            (::core::mem::transmute::<
                [u8; 30],
                [core::ffi::c_char; 30],
            >(*b"rc_pick_q_and_bounds_no_stats\0"))
                .as_ptr(),
        );
    } else {
    };
    let cq_level: i32 = get_active_cq_level(
        rc,
        p_rc,
        oxcf,
        frame_is_intra_only(cm),
        (*cpi).superres_mode,
        (*cm).superres_scale_denominator as i32,
    ) as i32;
    let bit_depth: i32 = (*(*cm).seq_params).bit_depth as i32;
    let mut active_best_quality: i32 = 0;
    let mut active_worst_quality: i32 = calc_active_worst_quality_no_stats_vbr(cpi);
    let mut q: i32 = 0;
    let mut inter_minq: *mut i32 = 0 as *mut i32;
    match bit_depth {
        8 => {
            inter_minq =
                (inter_minq_8[rtc_mode as usize][(res_idx > 1) as i32 as usize]).as_mut_ptr();
        }
        10 => {
            inter_minq =
                (inter_minq_10[rtc_mode as usize][(res_idx > 1) as i32 as usize]).as_mut_ptr();
        }
        12 => {
            inter_minq =
                (inter_minq_12[rtc_mode as usize][(res_idx > 1) as i32 as usize]).as_mut_ptr();
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10\" \" or AOM_BITS_12\"\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1619 as u32,
                    (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                        *b"rc_pick_q_and_bounds_no_stats\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            inter_minq = 0 as *mut i32;
        }
    }
    if frame_is_intra_only(cm) != 0 {
        if rc_mode as u32 == AOM_Q as i32 as u32 {
            let qindex: i32 = cq_level;
            let q_val: f64 = av1_convert_qindex_to_q(qindex, bit_depth as aom_bit_depth_t) as f64;
            let delta_qindex: i32 =
                av1_compute_qdelta(rc, q_val, q_val * 0.25f64, bit_depth as aom_bit_depth_t) as i32;
            active_best_quality = if qindex + delta_qindex > (*rc).best_quality {
                qindex + delta_qindex
            } else {
                (*rc).best_quality
            };
        } else if (*p_rc).this_key_frame_forced != 0 {
            let qindex_0: i32 = (*p_rc).last_boosted_qindex;
            let last_boosted_q: f64 =
                av1_convert_qindex_to_q(qindex_0, bit_depth as aom_bit_depth_t) as f64;
            let delta_qindex_0: i32 = av1_compute_qdelta(
                rc,
                last_boosted_q,
                last_boosted_q * 0.75f64,
                bit_depth as aom_bit_depth_t,
            ) as i32;
            active_best_quality = if qindex_0 + delta_qindex_0 > (*rc).best_quality {
                qindex_0 + delta_qindex_0
            } else {
                (*rc).best_quality
            };
        } else {
            let mut q_adj_factor: f64 = 1.0f64;
            active_best_quality = get_kf_active_quality(
                p_rc,
                (*p_rc).avg_frame_qindex[KEY_FRAME as i32 as usize],
                bit_depth as aom_bit_depth_t,
                res_idx,
                rtc_mode,
            );
            if width * height <= 352 * 288 {
                q_adj_factor -= 0.25f64;
            }
            let q_val_0: f64 =
                av1_convert_qindex_to_q(active_best_quality, bit_depth as aom_bit_depth_t) as f64;
            active_best_quality += av1_compute_qdelta(
                rc,
                q_val_0,
                q_val_0 * q_adj_factor,
                bit_depth as aom_bit_depth_t,
            );
        }
    } else if (*rc).is_src_frame_alt_ref == 0
        && ((*refresh_frame).golden_frame as i32 != 0 || (*refresh_frame).alt_ref_frame as i32 != 0)
    {
        q = if (*rc).frames_since_key > 1
            && (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] < active_worst_quality
        {
            (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize]
        } else {
            (*p_rc).avg_frame_qindex[KEY_FRAME as i32 as usize]
        };
        if rc_mode as u32 == AOM_CQ as i32 as u32 {
            if q < cq_level {
                q = cq_level;
            }
            active_best_quality =
                get_gf_active_quality(p_rc, q, bit_depth as aom_bit_depth_t, res_idx, rtc_mode);
            active_best_quality = active_best_quality * 15 / 16;
        } else if rc_mode as u32 == AOM_Q as i32 as u32 {
            let qindex_1: i32 = cq_level;
            let q_val_1: f64 =
                av1_convert_qindex_to_q(qindex_1, bit_depth as aom_bit_depth_t) as f64;
            let delta_qindex_1: i32 = if (*refresh_frame).alt_ref_frame as i32 != 0 {
                av1_compute_qdelta(rc, q_val_1, q_val_1 * 0.40f64, bit_depth as aom_bit_depth_t)
                    as i32
            } else {
                av1_compute_qdelta(rc, q_val_1, q_val_1 * 0.50f64, bit_depth as aom_bit_depth_t)
                    as i32
            };
            active_best_quality = if qindex_1 + delta_qindex_1 > (*rc).best_quality {
                qindex_1 + delta_qindex_1
            } else {
                (*rc).best_quality
            };
        } else {
            active_best_quality =
                get_gf_active_quality(p_rc, q, bit_depth as aom_bit_depth_t, res_idx, rtc_mode);
        }
    } else if rc_mode as u32 == AOM_Q as i32 as u32 {
        let qindex_2: i32 = cq_level;
        let q_val_2: f64 = av1_convert_qindex_to_q(qindex_2, bit_depth as aom_bit_depth_t) as f64;
        let delta_rate: [f64; 16] = [
            0.50f64, 1.0f64, 0.85f64, 1.0f64, 0.70f64, 1.0f64, 0.85f64, 1.0f64, 0., 0., 0., 0., 0.,
            0., 0., 0.,
        ];
        let delta_qindex_2: i32 = av1_compute_qdelta(
            rc,
            q_val_2,
            q_val_2
                * delta_rate[((*current_frame).frame_number).wrapping_rem(FIXED_GF_INTERVAL as u32)
                    as usize],
            bit_depth as aom_bit_depth_t,
        ) as i32;
        active_best_quality = if qindex_2 + delta_qindex_2 > (*rc).best_quality {
            qindex_2 + delta_qindex_2
        } else {
            (*rc).best_quality
        };
    } else {
        active_best_quality = if (*current_frame).frame_number > 1 as u32 {
            *inter_minq.offset((*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] as isize)
        } else {
            *inter_minq.offset((*p_rc).avg_frame_qindex[KEY_FRAME as i32 as usize] as isize)
        };
        if rc_mode as u32 == AOM_CQ as i32 as u32 && active_best_quality < cq_level {
            active_best_quality = cq_level;
        }
    }
    active_best_quality = clamp(active_best_quality, (*rc).best_quality, (*rc).worst_quality);
    active_worst_quality = clamp(
        active_worst_quality,
        active_best_quality,
        (*rc).worst_quality,
    );
    *top_index = active_worst_quality;
    *bottom_index = active_best_quality;
    let mut qdelta: i32 = 0;
    if (*current_frame).frame_type as i32 == KEY_FRAME as i32
        && (*p_rc).this_key_frame_forced == 0
        && (*current_frame).frame_number != 0 as u32
    {
        qdelta = av1_compute_qdelta_by_rate(
            cpi,
            (*current_frame).frame_type,
            active_worst_quality,
            2.0f64,
        );
    } else if (*rc).is_src_frame_alt_ref == 0
        && ((*refresh_frame).golden_frame as i32 != 0 || (*refresh_frame).alt_ref_frame as i32 != 0)
    {
        qdelta = av1_compute_qdelta_by_rate(
            cpi,
            (*current_frame).frame_type,
            active_worst_quality,
            1.75f64,
        );
    }
    *top_index = active_worst_quality + qdelta;
    *top_index = if *top_index > *bottom_index {
        *top_index
    } else {
        *bottom_index
    };
    if rc_mode as u32 == AOM_Q as i32 as u32 {
        q = active_best_quality;
    } else if (*current_frame).frame_type as i32 == KEY_FRAME as i32
        && (*p_rc).this_key_frame_forced != 0
    {
        q = (*p_rc).last_boosted_qindex;
    } else {
        q = av1_rc_regulate_q(
            cpi,
            (*rc).this_frame_target,
            active_best_quality,
            active_worst_quality,
            width,
            height,
        );
        if q > *top_index {
            if (*rc).this_frame_target >= (*rc).max_frame_bandwidth {
                *top_index = q;
            } else {
                q = *top_index;
            }
        }
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(*top_index <= (*rc).worst_quality && *top_index >= (*rc).best_quality)
    {
        crate::platform::ferrisma_assert_fail(
            b"*top_index <= rc->worst_quality && *top_index >= rc->best_quality\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            1766 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"rc_pick_q_and_bounds_no_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(*bottom_index <= (*rc).worst_quality && *bottom_index >= (*rc).best_quality)
    {
        crate::platform::ferrisma_assert_fail(
            b"*bottom_index <= rc->worst_quality && *bottom_index >= rc->best_quality\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            1768 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"rc_pick_q_and_bounds_no_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(q <= (*rc).worst_quality && q >= (*rc).best_quality)
    {
        crate::platform::ferrisma_assert_fail(
            b"q <= rc->worst_quality && q >= rc->best_quality\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            1769 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"rc_pick_q_and_bounds_no_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return q;
}
static arf_layer_deltas: [f64; 7] = [2.50f64, 2.00f64, 1.75f64, 1.50f64, 1.25f64, 1.15f64, 1.0f64];
unsafe extern "C-unwind" fn frame_type_qdelta(cpi: *const AV1_COMP, q: i32) -> i32 {
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let rf_lvl: RATE_FACTOR_LEVEL =
        get_rate_factor_level(gf_group, (*cpi).gf_frame_index as i32) as RATE_FACTOR_LEVEL;
    let frame_type: FRAME_TYPE = (*gf_group).frame_type[(*cpi).gf_frame_index as usize];
    let arf_layer: i32 = if (*gf_group).layer_depth[(*cpi).gf_frame_index as usize] < 6 {
        (*gf_group).layer_depth[(*cpi).gf_frame_index as usize]
    } else {
        6
    };
    let rate_factor: f64 = if rf_lvl as i32 == INTER_NORMAL as i32 {
        1.0f64
    } else {
        arf_layer_deltas[arf_layer as usize]
    };
    return av1_compute_qdelta_by_rate(cpi, frame_type, q, rate_factor);
}
pub const STATIC_MOTION_THRESH: i32 = 95;
unsafe extern "C-unwind" fn get_intra_q_and_bounds(
    cpi: *const AV1_COMP,
    width: i32,
    height: i32,
    active_best: *mut i32,
    active_worst: *mut i32,
    cq_level: i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let oxcf: *const AV1EncoderConfig = &(*cpi).oxcf;
    let mut active_best_quality: i32 = 0;
    let mut active_worst_quality: i32 = *active_worst;
    let bit_depth: i32 = (*(*cm).seq_params).bit_depth as i32;
    let is_608p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 608) as i32;
    let is_480p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 480) as i32;
    let res_idx: i32 = is_480p_or_larger + is_608p_or_larger;
    let rtc_mode: bool = (*cpi).oxcf.mode as i32 == REALTIME as i32;
    if (*rc).frames_to_key <= 1 && (*oxcf).rc_cfg.mode as u32 == AOM_Q as i32 as u32 {
        active_best_quality = cq_level;
        active_worst_quality = cq_level;
    } else if (*p_rc).this_key_frame_forced != 0 {
        let mut last_boosted_q: f64 = 0.;
        let mut delta_qindex: i32 = 0;
        let mut qindex: i32 = 0;
        let last_boosted_qindex: i32 = (*p_rc).last_boosted_qindex;
        if is_stat_consumption_stage_twopass(cpi) != 0
            && (*(*cpi).ppi).twopass.last_kfgroup_zeromotion_pct >= STATIC_MOTION_THRESH
        {
            qindex = if (*p_rc).last_kf_qindex < last_boosted_qindex {
                (*p_rc).last_kf_qindex
            } else {
                last_boosted_qindex
            };
            active_best_quality = qindex;
            last_boosted_q = av1_convert_qindex_to_q(qindex, bit_depth as aom_bit_depth_t);
            delta_qindex = av1_compute_qdelta(
                rc,
                last_boosted_q,
                last_boosted_q * 1.25f64,
                bit_depth as aom_bit_depth_t,
            );
            active_worst_quality = if qindex + delta_qindex < active_worst_quality {
                qindex + delta_qindex
            } else {
                active_worst_quality
            };
        } else {
            qindex = last_boosted_qindex;
            last_boosted_q = av1_convert_qindex_to_q(qindex, bit_depth as aom_bit_depth_t);
            delta_qindex = av1_compute_qdelta(
                rc,
                last_boosted_q,
                last_boosted_q * 0.50f64,
                bit_depth as aom_bit_depth_t,
            );
            active_best_quality = if qindex + delta_qindex > (*rc).best_quality {
                qindex + delta_qindex
            } else {
                (*rc).best_quality
            };
        }
    } else {
        let mut q_adj_factor: f64 = 1.0f64;
        let mut q_val: f64 = 0.;
        active_best_quality = get_kf_active_quality(
            p_rc,
            active_worst_quality,
            bit_depth as aom_bit_depth_t,
            res_idx,
            rtc_mode,
        );
        if (*cpi).is_screen_content_type != 0 {
            active_best_quality /= 2;
        }
        if is_stat_consumption_stage_twopass(cpi) != 0
            && (*(*cpi).ppi).twopass.kf_zeromotion_pct >= STATIC_KF_GROUP_THRESH
        {
            active_best_quality /= 3;
        }
        if width * height <= 352 * 288 {
            q_adj_factor -= 0.25f64;
        }
        if is_stat_consumption_stage_twopass(cpi) != 0 {
            q_adj_factor += 0.05f64 - 0.001f64 * (*(*cpi).ppi).twopass.kf_zeromotion_pct as f64;
        }
        q_val = av1_convert_qindex_to_q(active_best_quality, bit_depth as aom_bit_depth_t);
        active_best_quality += av1_compute_qdelta(
            rc,
            q_val,
            q_val * q_adj_factor,
            bit_depth as aom_bit_depth_t,
        );
        if (*oxcf).rc_cfg.mode as u32 == AOM_Q as i32 as u32
            && ((*cpi).superres_mode as u32 == AOM_SUPERRES_QTHRESH as i32 as u32
                || (*cpi).superres_mode as u32 == AOM_SUPERRES_AUTO as i32 as u32)
            && (*cm).superres_scale_denominator as i32 != SCALE_NUMERATOR
        {
            active_best_quality =
                if active_best_quality - ((*cm).superres_scale_denominator as i32 - 8) * 2 > 0 {
                    active_best_quality - ((*cm).superres_scale_denominator as i32 - 8) * 2
                } else {
                    0
                };
        }
    }
    *active_best = active_best_quality;
    *active_worst = active_worst_quality;
}
unsafe extern "C-unwind" fn adjust_active_best_and_worst_quality(
    cpi: *const AV1_COMP,
    is_intrl_arf_boost: i32,
    active_worst: *mut i32,
    active_best: *mut i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let mut active_best_quality: i32 = *active_best;
    let mut active_worst_quality: i32 = *active_worst;
    if (*cpi).oxcf.rc_cfg.mode as u32 != AOM_Q as i32 as u32 {
        active_best_quality -= (*(*cpi).ppi).twopass.extend_minq / 4;
        active_worst_quality += (*(*cpi).ppi).twopass.extend_maxq;
    }
    if frame_is_intra_only(cm) == 0
        || (*p_rc).this_key_frame_forced == 0
        || (*(*cpi).ppi).twopass.last_kfgroup_zeromotion_pct < STATIC_MOTION_THRESH
    {
        let qdelta: i32 = frame_type_qdelta(cpi, active_worst_quality) as i32;
        active_worst_quality = if active_worst_quality + qdelta > active_best_quality {
            active_worst_quality + qdelta
        } else {
            active_best_quality
        };
    }
    if av1_frame_scaled(cm) != 0 && frame_is_kf_gf_arf(cpi) == 0 {
        let qdelta_0: i32 = av1_compute_qdelta_by_rate(
            cpi,
            (*cm).current_frame.frame_type,
            active_best_quality,
            2.0f64,
        );
        active_best_quality = if active_best_quality + qdelta_0 > (*rc).best_quality {
            active_best_quality + qdelta_0
        } else {
            (*rc).best_quality
        };
    }
    active_best_quality = clamp(active_best_quality, (*rc).best_quality, (*rc).worst_quality);
    active_worst_quality = clamp(
        active_worst_quality,
        active_best_quality,
        (*rc).worst_quality,
    );
    *active_best = active_best_quality;
    *active_worst = active_worst_quality;
}
unsafe extern "C-unwind" fn get_q(
    cpi: *const AV1_COMP,
    width: i32,
    height: i32,
    active_worst_quality: i32,
    active_best_quality: i32,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let mut q: i32 = 0;
    let last_boosted_qindex: i32 = (*p_rc).last_boosted_qindex;
    if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_Q as i32 as u32
        || frame_is_intra_only(cm) != 0
            && (*p_rc).this_key_frame_forced == 0
            && (*(*cpi).ppi).twopass.kf_zeromotion_pct >= STATIC_KF_GROUP_THRESH
            && (*rc).frames_to_key > 1
    {
        q = active_best_quality;
    } else if frame_is_intra_only(cm) != 0 && (*p_rc).this_key_frame_forced != 0 {
        if (*(*cpi).ppi).twopass.last_kfgroup_zeromotion_pct >= STATIC_MOTION_THRESH {
            q = if (*p_rc).last_kf_qindex < last_boosted_qindex {
                (*p_rc).last_kf_qindex
            } else {
                last_boosted_qindex
            };
        } else {
            q = if last_boosted_qindex < (active_best_quality + active_worst_quality) / 2 {
                last_boosted_qindex
            } else {
                (active_best_quality + active_worst_quality) / 2
            };
        }
        q = clamp(q, active_best_quality, active_worst_quality);
    } else {
        q = av1_rc_regulate_q(
            cpi,
            (*rc).this_frame_target,
            active_best_quality,
            active_worst_quality,
            width,
            height,
        );
        if q > active_worst_quality {
            if (*rc).this_frame_target < (*rc).max_frame_bandwidth {
                q = active_worst_quality;
            }
        }
        q = if q > active_best_quality {
            q
        } else {
            active_best_quality
        };
    }
    return q;
}
unsafe extern "C-unwind" fn get_active_best_quality(
    cpi: *const AV1_COMP,
    active_worst_quality: i32,
    cq_level: i32,
    gf_index: i32,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let bit_depth: i32 = (*(*cm).seq_params).bit_depth as i32;
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let oxcf: *const AV1EncoderConfig = &(*cpi).oxcf;
    let refresh_frame: *const RefreshFrameInfo = &(*cpi).refresh_frame;
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let rc_mode: aom_rc_mode = (*oxcf).rc_cfg.mode;
    let mut active_best_quality: i32 = 0;
    let update_type: FRAME_UPDATE_TYPE = (*gf_group).update_type[gf_index as usize];
    let is_intrl_arf_boost: i32 = (update_type as i32 == INTNL_ARF_UPDATE as i32) as i32;
    let mut is_leaf_frame: i32 = !(update_type as i32 == ARF_UPDATE as i32
        || update_type as i32 == GF_UPDATE as i32
        || is_intrl_arf_boost != 0) as i32;
    let is_608p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 608) as i32;
    let is_480p_or_larger: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) >= 480) as i32;
    let res_idx: i32 = is_480p_or_larger + is_608p_or_larger;
    let rtc_mode: bool = (*cpi).oxcf.mode as i32 == REALTIME as i32;
    let mut inter_minq: *mut i32 = 0 as *mut i32;
    match bit_depth {
        8 => {
            inter_minq =
                (inter_minq_8[rtc_mode as usize][(res_idx > 1) as i32 as usize]).as_mut_ptr();
        }
        10 => {
            inter_minq =
                (inter_minq_10[rtc_mode as usize][(res_idx > 1) as i32 as usize]).as_mut_ptr();
        }
        12 => {
            inter_minq =
                (inter_minq_12[rtc_mode as usize][(res_idx > 1) as i32 as usize]).as_mut_ptr();
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10\" \" or AOM_BITS_12\"\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2081 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"get_active_best_quality\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            inter_minq = 0 as *mut i32;
        }
    }
    if (*cm).tiles.large_scale != 0 {
        is_leaf_frame = !((*refresh_frame).golden_frame as i32 != 0
            || (*refresh_frame).alt_ref_frame as i32 != 0
            || is_intrl_arf_boost != 0) as i32;
    }
    let is_overlay_frame: i32 = (update_type as i32 == OVERLAY_UPDATE as i32
        || update_type as i32 == INTNL_OVERLAY_UPDATE as i32)
        as i32;
    if is_leaf_frame != 0 || is_overlay_frame != 0 {
        if rc_mode as u32 == AOM_Q as i32 as u32 {
            return cq_level;
        }
        active_best_quality = *inter_minq.offset(active_worst_quality as isize);
        if rc_mode as u32 == AOM_CQ as i32 as u32 && active_best_quality < cq_level {
            active_best_quality = cq_level;
        }
        return active_best_quality;
    }
    let mut q: i32 = active_worst_quality;
    if (*rc).frames_since_key > 1
        && (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] < active_worst_quality
    {
        q = (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize];
    }
    if rc_mode as u32 == AOM_CQ as i32 as u32 && q < cq_level {
        q = cq_level;
    }
    active_best_quality =
        get_gf_active_quality(p_rc, q, bit_depth as aom_bit_depth_t, res_idx, rtc_mode);
    if rc_mode as u32 == AOM_CQ as i32 as u32 {
        active_best_quality = active_best_quality * 15 / 16;
    }
    let min_boost: i32 =
        get_gf_high_motion_quality(q, bit_depth as aom_bit_depth_t, res_idx, rtc_mode) as i32;
    let boost: i32 = min_boost - active_best_quality;
    active_best_quality = min_boost - (boost as float_t * (*p_rc).arf_boost_factor) as i32;
    if is_intrl_arf_boost == 0 {
        return active_best_quality;
    }
    if rc_mode as u32 == AOM_Q as i32 as u32 || rc_mode as u32 == AOM_CQ as i32 as u32 {
        active_best_quality = (*p_rc).arf_q;
    }
    let mut this_height: i32 = gf_group_pyramid_level(gf_group, gf_index);
    while this_height > 1 {
        active_best_quality = (active_best_quality + active_worst_quality + 1) / 2;
        this_height -= 1;
    }
    return active_best_quality;
}
unsafe extern "C-unwind" fn rc_pick_q_and_bounds_q_mode(
    cpi: *const AV1_COMP,
    width: i32,
    height: i32,
    gf_index: i32,
    bottom_index: *mut i32,
    top_index: *mut i32,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let oxcf: *const AV1EncoderConfig = &(*cpi).oxcf;
    let cq_level: i32 = get_active_cq_level(
        rc,
        p_rc,
        oxcf,
        frame_is_intra_only(cm),
        (*cpi).superres_mode,
        (*cm).superres_scale_denominator as i32,
    ) as i32;
    let mut active_best_quality: i32 = 0;
    let mut active_worst_quality: i32 = (*rc).active_worst_quality;
    let mut q: i32 = 0;
    if frame_is_intra_only(cm) != 0 {
        get_intra_q_and_bounds(
            cpi,
            width,
            height,
            &raw mut active_best_quality,
            &raw mut active_worst_quality,
            cq_level,
        );
    } else {
        active_best_quality =
            get_active_best_quality(cpi, active_worst_quality, cq_level, gf_index);
    }
    if cq_level > 0 {
        active_best_quality = if 1 > active_best_quality {
            1
        } else {
            active_best_quality
        };
    }
    *top_index = clamp(
        active_worst_quality,
        (*rc).best_quality,
        (*rc).worst_quality,
    );
    *bottom_index = clamp(active_best_quality, (*rc).best_quality, (*rc).worst_quality);
    q = *bottom_index;
    if cfg!(debug_assertions) as i32 != 0
        && !(*top_index <= (*rc).worst_quality && *top_index >= (*rc).best_quality)
    {
        crate::platform::ferrisma_assert_fail(
            b"*top_index <= rc->worst_quality && *top_index >= rc->best_quality\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            2165 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"rc_pick_q_and_bounds_q_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(*bottom_index <= (*rc).worst_quality && *bottom_index >= (*rc).best_quality)
    {
        crate::platform::ferrisma_assert_fail(
            b"*bottom_index <= rc->worst_quality && *bottom_index >= rc->best_quality\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            2167 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"rc_pick_q_and_bounds_q_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(q <= (*rc).worst_quality && q >= (*rc).best_quality)
    {
        crate::platform::ferrisma_assert_fail(
            b"q <= rc->worst_quality && q >= rc->best_quality\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            2168 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"rc_pick_q_and_bounds_q_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return q;
}
unsafe extern "C-unwind" fn rc_pick_q_and_bounds(
    cpi: *const AV1_COMP,
    width: i32,
    height: i32,
    gf_index: i32,
    bottom_index: *mut i32,
    top_index: *mut i32,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let oxcf: *const AV1EncoderConfig = &(*cpi).oxcf;
    let refresh_frame: *const RefreshFrameInfo = &(*cpi).refresh_frame;
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    if cfg!(debug_assertions) as i32 != 0
        && !(has_no_stats_stage(cpi) == 0
            || (*cpi).oxcf.rc_cfg.mode as u32 == AOM_Q as i32 as u32
                && (*gf_group).update_type[gf_index as usize] as i32 != ARF_UPDATE as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(has_no_stats_stage(cpi), cpi->oxcf.rc_cfg.mode == AOM_Q && gf_group->update_type[gf_index] != ARF_UPDATE)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8
                as *const core::ffi::c_char,
            2199 as u32,
            (::core::mem::transmute::<
                [u8; 21],
                [core::ffi::c_char; 21],
            >(*b"rc_pick_q_and_bounds\0"))
                .as_ptr(),
        );
    } else {
    };
    let cq_level: i32 = get_active_cq_level(
        rc,
        p_rc,
        oxcf,
        frame_is_intra_only(cm),
        (*cpi).superres_mode,
        (*cm).superres_scale_denominator as i32,
    ) as i32;
    if (*oxcf).rc_cfg.mode as u32 == AOM_Q as i32 as u32 {
        return rc_pick_q_and_bounds_q_mode(cpi, width, height, gf_index, bottom_index, top_index);
    }
    let mut active_best_quality: i32 = 0;
    let mut active_worst_quality: i32 = (*rc).active_worst_quality;
    let mut q: i32 = 0;
    let is_intrl_arf_boost: i32 =
        ((*gf_group).update_type[gf_index as usize] as i32 == INTNL_ARF_UPDATE as i32) as i32;
    if frame_is_intra_only(cm) != 0 {
        get_intra_q_and_bounds(
            cpi,
            width,
            height,
            &raw mut active_best_quality,
            &raw mut active_worst_quality,
            cq_level,
        );
    } else {
        let pyramid_level: i32 = gf_group_pyramid_level(gf_group, gf_index) as i32;
        if pyramid_level <= 1 || pyramid_level > MAX_ARF_LAYERS {
            active_best_quality =
                get_active_best_quality(cpi, active_worst_quality, cq_level, gf_index);
        } else {
            active_best_quality = (*p_rc).active_best_quality[(pyramid_level - 1) as usize] + 1;
            active_best_quality = if active_best_quality < active_worst_quality {
                active_best_quality
            } else {
                active_worst_quality
            };
            active_best_quality += (active_worst_quality - active_best_quality) / 2;
        }
        if (*rc).is_src_frame_alt_ref == 0
            && ((*refresh_frame).golden_frame as i32 != 0
                || (*refresh_frame).alt_ref_frame as i32 != 0
                || is_intrl_arf_boost != 0)
        {
            active_worst_quality = (active_best_quality + 3 * active_worst_quality + 2) / 4;
        }
    }
    adjust_active_best_and_worst_quality(
        cpi,
        is_intrl_arf_boost,
        &raw mut active_worst_quality,
        &raw mut active_best_quality,
    );
    q = get_q(
        cpi,
        width,
        height,
        active_worst_quality,
        active_best_quality,
    );
    if (*rc).this_frame_target >= (*rc).max_frame_bandwidth && q > active_worst_quality {
        active_worst_quality = q;
    }
    *top_index = active_worst_quality;
    *bottom_index = active_best_quality;
    if cfg!(debug_assertions) as i32 != 0
        && !(*top_index <= (*rc).worst_quality && *top_index >= (*rc).best_quality)
    {
        crate::platform::ferrisma_assert_fail(
            b"*top_index <= rc->worst_quality && *top_index >= rc->best_quality\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            2277 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"rc_pick_q_and_bounds\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(*bottom_index <= (*rc).worst_quality && *bottom_index >= (*rc).best_quality)
    {
        crate::platform::ferrisma_assert_fail(
            b"*bottom_index <= rc->worst_quality && *bottom_index >= rc->best_quality\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            2279 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"rc_pick_q_and_bounds\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(q <= (*rc).worst_quality && q >= (*rc).best_quality)
    {
        crate::platform::ferrisma_assert_fail(
            b"q <= rc->worst_quality && q >= rc->best_quality\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            2280 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"rc_pick_q_and_bounds\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return q;
}
unsafe extern "C-unwind" fn rc_compute_variance_onepass_rt(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let unscaled_src: *const YV12_BUFFER_CONFIG = (*cpi).unscaled_source;
    if unscaled_src.is_null() {
        return;
    }
    let mut src_y: *const u8 = (*unscaled_src).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let src_ystride: i32 = (*unscaled_src).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let yv12: *const YV12_BUFFER_CONFIG =
        get_ref_frame_yv12_buf(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME);
    let mut pre_y: *const u8 = (*yv12).c2rust_unnamed_4.buffers[0];
    let pre_ystride: i32 = (*yv12).c2rust_unnamed_3.strides[0];
    if !((*cpi).scaled_ref_buf[(LAST_FRAME as i32 - 1) as usize]).is_null() {
        return;
    }
    let mut i: i32 = 0;
    while i < 2 {
        if (*unscaled_src).c2rust_unnamed.widths[i as usize]
            != (*yv12).c2rust_unnamed.widths[i as usize]
            || (*unscaled_src).c2rust_unnamed_0.heights[i as usize]
                != (*yv12).c2rust_unnamed_0.heights[i as usize]
        {
            return;
        }
        i += 1;
    }
    let num_mi_cols: i32 = (*cm).mi_params.mi_cols;
    let num_mi_rows: i32 = (*cm).mi_params.mi_rows;
    let bsize: BLOCK_SIZE = BLOCK_64X64;
    let mut num_samples: i32 = 0;
    let sb_size_by_mb: i32 = if (*(*cm).seq_params).sb_size as i32 == BLOCK_128X128 as i32 {
        (*(*cm).seq_params).mib_size >> 1
    } else {
        (*(*cm).seq_params).mib_size
    };
    let sb_cols: i32 = (num_mi_cols + sb_size_by_mb - 1) / sb_size_by_mb;
    let sb_rows: i32 = (num_mi_rows + sb_size_by_mb - 1) / sb_size_by_mb;
    let mut fsse: u64 = 0 as u64;
    (*cpi).rec_sse = 0 as u64;
    let mut sbi_row: i32 = 0;
    while sbi_row < sb_rows {
        let mut sbi_col: i32 = 0;
        while sbi_col < sb_cols {
            let mut sse: u32 = 0;
            let mut src: [u8; 4096] = [
                0 as u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ];
            let mut i_0: i32 = 0;
            while i_0 < 64 {
                let mut j: i32 = 0;
                while j < 64 {
                    let avg: u32 = aom_avg_4x4_c(
                        src_y
                            .offset((i_0 * src_ystride) as isize)
                            .offset(j as isize),
                        src_ystride,
                    ) as u32;
                    let mut m: i32 = 0;
                    while m < 4 {
                        let mut n: i32 = 0;
                        while n < 4 {
                            src[(i_0 * 64 + j + m * 64 + n) as usize] = avg as u8;
                            n += 1;
                        }
                        m += 1;
                    }
                    j += 4;
                }
                i_0 += 4;
            }
            ((*(*cpi).ppi).fn_ptr[bsize as usize].vf).expect("non-null function pointer")(
                src.as_mut_ptr(),
                64,
                pre_y,
                pre_ystride,
                &raw mut sse,
            );
            fsse = fsse.wrapping_add(sse as u64);
            num_samples += 1;
            src_y = src_y.offset(64);
            pre_y = pre_y.offset(64);
            sbi_col += 1;
        }
        src_y = src_y.offset(((src_ystride << 6) - (sb_cols << 6)) as isize);
        pre_y = pre_y.offset(((pre_ystride << 6) - (sb_cols << 6)) as isize);
        sbi_row += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(num_samples > 0) {
        crate::platform::ferrisma_assert_fail(
            b"num_samples > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            2345 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"rc_compute_variance_onepass_rt\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if num_samples > 0 {
        (*cpi).rec_sse = if fsse > 0 as u64 { fsse } else { 1 as u64 };
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_rc_pick_q_and_bounds"
)]
pub unsafe extern "C-unwind" fn av1_rc_pick_q_and_bounds(
    cpi: *mut AV1_COMP,
    width: i32,
    height: i32,
    gf_index: i32,
    bottom_index: *mut i32,
    top_index: *mut i32,
) -> i32 {
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let mut q: i32 = 0;
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    if ((*cpi).oxcf.rc_cfg.mode as u32 != AOM_Q as i32 as u32
        || (*gf_group).update_type[gf_index as usize] as i32 == ARF_UPDATE as i32)
        && has_no_stats_stage(cpi) != 0
    {
        if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CBR as i32 as u32 {
            (*cpi).rec_sse = u64::MAX as u64;
            if (*cpi).sf.hl_sf.accurate_bit_estimate != 0
                && (*cpi).common.current_frame.frame_type as i32 != KEY_FRAME as i32
            {
                rc_compute_variance_onepass_rt(cpi);
            }
            q = rc_pick_q_and_bounds_no_stats_cbr(cpi, width, height, bottom_index, top_index);
            (*cpi).rc.active_worst_quality = *top_index;
        } else {
            q = rc_pick_q_and_bounds_no_stats(cpi, width, height, bottom_index, top_index);
        }
    } else {
        q = rc_pick_q_and_bounds(cpi, width, height, gf_index, bottom_index, top_index);
    }
    if (*gf_group).update_type[gf_index as usize] as i32 == ARF_UPDATE as i32 {
        (*p_rc).arf_q = q;
    }
    return q;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_rc_compute_frame_size_bounds"
)]
pub unsafe extern "C-unwind" fn av1_rc_compute_frame_size_bounds(
    cpi: *const AV1_COMP,
    frame_target: i32,
    frame_under_shoot_limit: *mut i32,
    frame_over_shoot_limit: *mut i32,
) {
    if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_Q as i32 as u32 {
        *frame_under_shoot_limit = 0;
        *frame_over_shoot_limit = i32::MAX;
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !((*cpi).sf.hl_sf.recode_tolerance <= 100) {
            crate::platform::ferrisma_assert_fail(
                b"cpi->sf.hl_sf.recode_tolerance <= 100\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
                2399 as u32,
                (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                    *b"av1_rc_compute_frame_size_bounds\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let tolerance: i32 = (if 100 as i64
            > (*cpi).sf.hl_sf.recode_tolerance as i64 * frame_target as i64 / 100 as i64
        {
            100 as i64
        } else {
            (*cpi).sf.hl_sf.recode_tolerance as i64 * frame_target as i64 / 100 as i64
        }) as i32;
        *frame_under_shoot_limit = if frame_target - tolerance > 0 {
            frame_target - tolerance
        } else {
            0
        };
        *frame_over_shoot_limit =
            (if (frame_target as i64 + tolerance as i64) < (*cpi).rc.max_frame_bandwidth as i64 {
                frame_target as i64 + tolerance as i64
            } else {
                (*cpi).rc.max_frame_bandwidth as i64
            }) as i32;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_rc_set_frame_target"
)]
pub unsafe extern "C-unwind" fn av1_rc_set_frame_target(
    cpi: *mut AV1_COMP,
    target: i32,
    width: i32,
    height: i32,
) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    (*rc).this_frame_target = target;
    if av1_frame_scaled(cm) != 0 && (*cpi).oxcf.rc_cfg.mode as u32 != AOM_CBR as i32 as u32 {
        (*rc).this_frame_target = saturate_cast_double_to_int(
            (*rc).this_frame_target as f64
                * resize_rate_factor(&raw mut (*cpi).oxcf.frm_dim_cfg, width, height),
        );
    }
    let sb64_target_rate: i64 = (((*rc).this_frame_target as i64) << 12) / (width * height) as i64;
    (*rc).sb64_target_rate = (if sb64_target_rate < 2147483647 as i64 {
        sb64_target_rate
    } else {
        2147483647 as i64
    }) as i32;
}
unsafe extern "C-unwind" fn update_alt_ref_frame_stats(cpi: *mut AV1_COMP) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    (*rc).frames_since_golden = 0;
}
unsafe extern "C-unwind" fn update_golden_frame_stats(cpi: *mut AV1_COMP) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    if (*cpi).refresh_frame.golden_frame as i32 != 0 || (*rc).is_src_frame_alt_ref != 0 {
        (*rc).frames_since_golden = 0;
    } else if (*cpi).common.show_frame != 0 {
        (*rc).frames_since_golden += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_rc_postencode_update"
)]
pub unsafe extern "C-unwind" fn av1_rc_postencode_update(cpi: *mut AV1_COMP, bytes_used: u64) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let current_frame: *const CurrentFrame = &(*cm).current_frame;
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let refresh_frame: *const RefreshFrameInfo = &raw mut (*cpi).refresh_frame;
    let is_intrnl_arf: i32 = ((*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32
        == INTNL_ARF_UPDATE as i32) as i32;
    let qindex: i32 = (*cm).quant_params.base_qindex;
    (*rc).projected_frame_size = (bytes_used << 3) as i32;
    av1_rc_update_rate_correction_factors(cpi, 0, (*cm).width, (*cm).height);
    if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CBR as i32 as u32
        && (*cm).current_frame.frame_type as i32 != KEY_FRAME as i32
        && (*cpi).sf.hl_sf.accurate_bit_estimate != 0
    {
        let q: f64 = av1_convert_qindex_to_q(
            (*cm).quant_params.base_qindex,
            (*(*cm).seq_params).bit_depth,
        ) as f64;
        let this_bit_est_ratio: i32 =
            ((*rc).projected_frame_size as f64 * q / sqrt((*cpi).rec_sse as f64)) as i32;
        (*cpi).rc.bit_est_ratio = if (*cpi).rc.bit_est_ratio == 0 {
            this_bit_est_ratio
        } else {
            (7 * (*cpi).rc.bit_est_ratio + this_bit_est_ratio) / 8
        };
    }
    if (*current_frame).frame_type as i32 == KEY_FRAME as i32 {
        (*p_rc).last_q[KEY_FRAME as i32 as usize] = qindex;
        (*p_rc).avg_frame_qindex[KEY_FRAME as i32 as usize] =
            3 * (*p_rc).avg_frame_qindex[KEY_FRAME as i32 as usize] + qindex + (1 << 2 >> 1) >> 2;
        if (*cpi).svc.spatial_layer_id == 0 {
            (*rc).last_encoded_size_keyframe = (*rc).projected_frame_size;
            (*rc).last_target_size_keyframe = (*rc).this_frame_target;
        }
    } else if (*(*cpi).ppi).use_svc != 0 && (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CBR as i32 as u32
        || (*cpi).rc.rtc_external_ratectrl != 0
        || (*rc).is_src_frame_alt_ref == 0
            && !((*refresh_frame).golden_frame as i32 != 0
                || is_intrnl_arf != 0
                || (*refresh_frame).alt_ref_frame as i32 != 0)
    {
        (*p_rc).last_q[INTER_FRAME as i32 as usize] = qindex;
        (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] =
            3 * (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] + qindex + (1 << 2 >> 1) >> 2;
        (*p_rc).ni_frames += 1;
        (*p_rc).tot_q += av1_convert_qindex_to_q(qindex, (*(*cm).seq_params).bit_depth);
        (*p_rc).avg_q = (*p_rc).tot_q / (*p_rc).ni_frames as f64;
        (*rc).ni_tot_qi += qindex;
        (*rc).ni_av_qi = (*rc).ni_tot_qi / (*p_rc).ni_frames;
    }
    if qindex < (*p_rc).last_boosted_qindex
        || (*current_frame).frame_type as i32 == KEY_FRAME as i32
        || (*p_rc).constrained_gf_group == 0
            && ((*refresh_frame).alt_ref_frame as i32 != 0
                || is_intrnl_arf != 0
                || (*refresh_frame).golden_frame as i32 != 0 && (*rc).is_src_frame_alt_ref == 0)
    {
        (*p_rc).last_boosted_qindex = qindex;
    }
    if (*current_frame).frame_type as i32 == KEY_FRAME as i32 {
        (*p_rc).last_kf_qindex = qindex;
    }
    update_buffer_level(cpi, (*rc).projected_frame_size);
    (*rc).prev_avg_frame_bandwidth = (*rc).avg_frame_bandwidth;
    if av1_frame_scaled(cm) != 0 {
        (*rc).this_frame_target = saturate_cast_double_to_int(
            (*rc).this_frame_target as f64
                / resize_rate_factor(&raw mut (*cpi).oxcf.frm_dim_cfg, (*cm).width, (*cm).height),
        );
    }
    if (*current_frame).frame_type as i32 != KEY_FRAME as i32 {
        (*p_rc).rolling_target_bits = ((*p_rc).rolling_target_bits as i64 * 3 as i64
            + (*rc).this_frame_target as i64
            + ((1 as i64) << 2 >> 1)
            >> 2) as i32;
        (*p_rc).rolling_actual_bits = ((*p_rc).rolling_actual_bits as i64 * 3 as i64
            + (*rc).projected_frame_size as i64
            + ((1 as i64) << 2 >> 1)
            >> 2) as i32;
    }
    (*p_rc).total_actual_bits += (*rc).projected_frame_size as i64;
    (*p_rc).total_target_bits += (if (*cm).show_frame != 0 {
        (*rc).avg_frame_bandwidth
    } else {
        0
    }) as i64;
    if is_altref_enabled(
        (*cpi).oxcf.gf_cfg.lag_in_frames,
        (*cpi).oxcf.gf_cfg.enable_auto_arf,
    ) != 0
        && (*refresh_frame).alt_ref_frame as i32 != 0
        && ((*current_frame).frame_type as i32 != KEY_FRAME as i32 && frame_is_sframe(cm) == 0)
    {
        update_alt_ref_frame_stats(cpi);
    } else {
        update_golden_frame_stats(cpi);
    }
    if (*current_frame).frame_type as i32 == KEY_FRAME as i32 {
        (*rc).frames_since_key = 0;
        (*rc).frames_since_scene_change = 0;
    }
    if (*cpi).refresh_frame.golden_frame {
        (*rc).frame_num_last_gf_refresh = (*current_frame).frame_number as i32;
    }
    if (*rc).frame_source_sad < 10000 as u64 {
        (*rc).last_frame_low_source_sad = (*rc).frame_number_encoded;
    }
    (*rc).prev_coded_width = (*cm).width;
    (*rc).prev_coded_height = (*cm).height;
    (*rc).frame_number_encoded = ((*rc).frame_number_encoded).wrapping_add(1);
    (*rc).prev_frame_is_dropped = 0;
    (*rc).drop_count_consec = 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_rc_postencode_update_drop_frame"
)]
pub unsafe extern "C-unwind" fn av1_rc_postencode_update_drop_frame(cpi: *mut AV1_COMP) {
    update_buffer_level(cpi, 0);
    (*cpi).rc.rc_2_frame = 0;
    (*cpi).rc.rc_1_frame = 0;
    (*cpi).rc.prev_avg_frame_bandwidth = (*cpi).rc.avg_frame_bandwidth;
    (*cpi).rc.prev_coded_width = (*cpi).common.width;
    (*cpi).rc.prev_coded_height = (*cpi).common.height;
    (*cpi).rc.prev_frame_is_dropped = 1;
    if (*cpi).rc.high_source_sad != 0 {
        (*cpi).rc.avg_source_sad = 0 as u64;
    }
    if (*(*cpi).ppi).use_svc != 0 && (*cpi).svc.number_spatial_layers > 1 {
        (*cpi).svc.last_layer_dropped[(*cpi).svc.spatial_layer_id as usize] = 1 != 0;
        (*cpi).svc.drop_spatial_layer[(*cpi).svc.spatial_layer_id as usize] = 1 != 0;
    }
    if (*cpi).svc.spatial_layer_id == (*cpi).svc.number_spatial_layers - 1 {
        (*cpi).svc.prev_number_spatial_layers = (*cpi).svc.number_spatial_layers;
    }
    (*cpi).svc.prev_number_temporal_layers = (*cpi).svc.number_temporal_layers;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_find_qindex")]
pub unsafe extern "C-unwind" fn av1_find_qindex(
    desired_q: f64,
    bit_depth: aom_bit_depth_t,
    best_qindex: i32,
    worst_qindex: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(best_qindex <= worst_qindex) {
        crate::platform::ferrisma_assert_fail(
            b"best_qindex <= worst_qindex\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            2621 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"av1_find_qindex\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut low: i32 = best_qindex;
    let mut high: i32 = worst_qindex;
    while low < high {
        let mid: i32 = low + high >> 1;
        let mid_q: f64 = av1_convert_qindex_to_q(mid, bit_depth) as f64;
        if mid_q < desired_q {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && !(low == high) {
        crate::platform::ferrisma_assert_fail(
            b"low == high\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            2633 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"av1_find_qindex\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(av1_convert_qindex_to_q(low, bit_depth) >= desired_q || low == worst_qindex)
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_convert_qindex_to_q(low, bit_depth) >= desired_q || low == worst_qindex\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            2635 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"av1_find_qindex\0"))
                .as_ptr(),
        );
    } else {
    };
    return low;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_compute_qdelta")]
pub unsafe extern "C-unwind" fn av1_compute_qdelta(
    rc: *const RATE_CONTROL,
    qstart: f64,
    qtarget: f64,
    bit_depth: aom_bit_depth_t,
) -> i32 {
    let start_index: i32 =
        av1_find_qindex(qstart, bit_depth, (*rc).best_quality, (*rc).worst_quality) as i32;
    let target_index: i32 =
        av1_find_qindex(qtarget, bit_depth, (*rc).best_quality, (*rc).worst_quality) as i32;
    return target_index - start_index;
}
unsafe extern "C-unwind" fn find_qindex_by_rate(
    cpi: *const AV1_COMP,
    desired_bits_per_mb: i32,
    frame_type: FRAME_TYPE,
    best_qindex: i32,
    worst_qindex: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(best_qindex <= worst_qindex) {
        crate::platform::ferrisma_assert_fail(
            b"best_qindex <= worst_qindex\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            2656 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"find_qindex_by_rate\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut low: i32 = best_qindex;
    let mut high: i32 = worst_qindex;
    while low < high {
        let mid: i32 = low + high >> 1;
        let mid_bits_per_mb: i32 = av1_rc_bits_per_mb(cpi, frame_type, mid, 1.0f64, 0) as i32;
        if mid_bits_per_mb > desired_bits_per_mb {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && !(low == high) {
        crate::platform::ferrisma_assert_fail(
            b"low == high\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            2669 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"find_qindex_by_rate\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(av1_rc_bits_per_mb(cpi, frame_type, low, 1.0f64, 0) <= desired_bits_per_mb
            || low == worst_qindex)
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_rc_bits_per_mb(cpi, frame_type, low, 1.0, 0) <= desired_bits_per_mb || low == worst_qindex\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8
                as *const core::ffi::c_char,
            2672 as u32,
            (::core::mem::transmute::<
                [u8; 20],
                [core::ffi::c_char; 20],
            >(*b"find_qindex_by_rate\0"))
                .as_ptr(),
        );
    } else {
    };
    return low;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_compute_qdelta_by_rate"
)]
pub unsafe extern "C-unwind" fn av1_compute_qdelta_by_rate(
    cpi: *const AV1_COMP,
    frame_type: FRAME_TYPE,
    qindex: i32,
    rate_target_ratio: f64,
) -> i32 {
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let base_bits_per_mb: i32 = av1_rc_bits_per_mb(cpi, frame_type, qindex, 1.0f64, 0) as i32;
    let target_bits_per_mb: i32 = (rate_target_ratio * base_bits_per_mb as f64) as i32;
    let target_index: i32 = find_qindex_by_rate(
        cpi,
        target_bits_per_mb,
        frame_type,
        (*rc).best_quality,
        (*rc).worst_quality,
    ) as i32;
    return target_index - qindex;
}
unsafe extern "C-unwind" fn set_gf_interval_range(cpi: *const AV1_COMP, rc: *mut RATE_CONTROL) {
    let oxcf: *const AV1EncoderConfig = &(*cpi).oxcf;
    (*rc).max_gf_interval = (*oxcf).gf_cfg.max_gf_interval;
    (*rc).min_gf_interval = (*oxcf).gf_cfg.min_gf_interval;
    if (*rc).min_gf_interval == 0 {
        (*rc).min_gf_interval = av1_rc_get_default_min_gf_interval(
            (*oxcf).frm_dim_cfg.width,
            (*oxcf).frm_dim_cfg.height,
            (*cpi).framerate,
        );
    }
    if (*rc).max_gf_interval == 0 {
        (*rc).max_gf_interval =
            get_default_max_gf_interval((*cpi).framerate, (*rc).min_gf_interval);
    }
    if (*(*cpi).ppi).lap_enabled != 0 {
        (*rc).static_scene_max_gf_interval = (*rc).max_gf_interval + 1;
    } else {
        (*rc).static_scene_max_gf_interval = MAX_STATIC_GF_GROUP_LENGTH;
    }
    if (*rc).max_gf_interval > (*rc).static_scene_max_gf_interval {
        (*rc).max_gf_interval = (*rc).static_scene_max_gf_interval;
    }
    (*rc).min_gf_interval = if (*rc).min_gf_interval < (*rc).max_gf_interval {
        (*rc).min_gf_interval
    } else {
        (*rc).max_gf_interval
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_rc_update_framerate"
)]
pub unsafe extern "C-unwind" fn av1_rc_update_framerate(
    cpi: *mut AV1_COMP,
    width: i32,
    height: i32,
) {
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let MBs: i32 = av1_get_MBs(width, height) as i32;
    (*rc).avg_frame_bandwidth = saturate_cast_double_to_int(round(
        (*oxcf).rc_cfg.target_bandwidth as f64 / (*cpi).framerate,
    ));
    let mut vbr_min_bits: i64 =
        (*rc).avg_frame_bandwidth as i64 * (*oxcf).rc_cfg.vbrmin_section as i64 / 100 as i64;
    vbr_min_bits = if vbr_min_bits < 2147483647 as i64 {
        vbr_min_bits
    } else {
        2147483647 as i64
    };
    (*rc).min_frame_bandwidth = if vbr_min_bits as i32 > 200 {
        vbr_min_bits as i32
    } else {
        200
    };
    let mut vbr_max_bits: i64 =
        (*rc).avg_frame_bandwidth as i64 * (*oxcf).rc_cfg.vbrmax_section as i64 / 100 as i64;
    vbr_max_bits = if vbr_max_bits < 2147483647 as i64 {
        vbr_max_bits
    } else {
        2147483647 as i64
    };
    (*rc).max_frame_bandwidth = if (if MBs * 250 > 2025000 {
        MBs * 250
    } else {
        2025000
    }) > vbr_max_bits as i32
    {
        if MBs * 250 > 2025000 {
            MBs * 250
        } else {
            2025000
        }
    } else {
        vbr_max_bits as i32
    };
    set_gf_interval_range(cpi, rc);
}
unsafe extern "C-unwind" fn vbr_rate_correction(cpi: *mut AV1_COMP, this_frame_target: *mut i32) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let vbr_bits_off_target: i64 = (*p_rc).vbr_bits_off_target;
    let mut frame_target: i64 = *this_frame_target as i64;
    let stats_count: f64 = if !((*(*(*cpi).ppi).twopass.stats_buf_ctx).total_stats).is_null() {
        (*(*(*(*cpi).ppi).twopass.stats_buf_ctx).total_stats).count
    } else {
        0.0f64
    };
    let frame_window: i32 =
        (if (16 as f64) < stats_count - (*cpi).common.current_frame.frame_number as f64 {
            16 as f64
        } else {
            stats_count - (*cpi).common.current_frame.frame_number as f64
        }) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(50 <= 100) {
        crate::platform::ferrisma_assert_fail(
            b"VBR_PCT_ADJUSTMENT_LIMIT <= 100\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
            2775 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"vbr_rate_correction\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if frame_window > 0 {
        let max_delta: i64 = if (llabs(vbr_bits_off_target as i64 / frame_window as i64) as i64)
            < frame_target * 50 as i64 / 100 as i64
        {
            llabs(vbr_bits_off_target as i64 / frame_window as i64) as i64
        } else {
            frame_target * 50 as i64 / 100 as i64
        };
        frame_target += if vbr_bits_off_target >= 0 as i64 {
            max_delta
        } else {
            -max_delta
        };
    }
    if frame_is_kf_gf_arf(cpi) == 0
        && (*p_rc).vbr_bits_off_target_fast != 0
        && (*rc).is_src_frame_alt_ref == 0
    {
        let one_frame_bits: i64 = if (*rc).avg_frame_bandwidth as i64 > frame_target {
            (*rc).avg_frame_bandwidth as i64
        } else {
            frame_target
        };
        let mut fast_extra_bits: i64 = 0;
        fast_extra_bits = if (*p_rc).vbr_bits_off_target_fast < one_frame_bits {
            (*p_rc).vbr_bits_off_target_fast
        } else {
            one_frame_bits
        };
        fast_extra_bits = if fast_extra_bits
            < (if one_frame_bits / 8 as i64 > (*p_rc).vbr_bits_off_target_fast / 8 as i64 {
                one_frame_bits / 8 as i64
            } else {
                (*p_rc).vbr_bits_off_target_fast / 8 as i64
            }) {
            fast_extra_bits
        } else if one_frame_bits / 8 as i64 > (*p_rc).vbr_bits_off_target_fast / 8 as i64 {
            one_frame_bits / 8 as i64
        } else {
            (*p_rc).vbr_bits_off_target_fast / 8 as i64
        };
        fast_extra_bits = if fast_extra_bits < 2147483647 as i64 {
            fast_extra_bits
        } else {
            2147483647 as i64
        };
        if fast_extra_bits > 0 as i64 {
            frame_target += fast_extra_bits;
        }
        (*rc).frame_level_fast_extra_bits = fast_extra_bits as i32;
        (*cpi).do_update_vbr_bits_off_target_fast = 1;
    }
    *this_frame_target = (if frame_target < 2147483647 as i64 {
        frame_target
    } else {
        2147483647 as i64
    }) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_set_target_rate")]
pub unsafe extern "C-unwind" fn av1_set_target_rate(cpi: *mut AV1_COMP, width: i32, height: i32) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let mut target_rate: i32 = (*rc).base_frame_target;
    if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_VBR as i32 as u32
        || (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CQ as i32 as u32
    {
        vbr_rate_correction(cpi, &raw mut target_rate);
    }
    av1_rc_set_frame_target(cpi, target_rate, width, height);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_calc_pframe_target_size_one_pass_vbr"
)]
pub unsafe extern "C-unwind" fn av1_calc_pframe_target_size_one_pass_vbr(
    cpi: *const AV1_COMP,
    frame_update_type: FRAME_UPDATE_TYPE,
) -> i32 {
    let af_ratio: i32 = if is_one_pass_rt_lag_params(cpi) != 0 {
        6
    } else {
        10
    };
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let mut target: i64 = 0;
    if frame_update_type as i32 == KF_UPDATE as i32
        || frame_update_type as i32 == GF_UPDATE as i32
        || frame_update_type as i32 == ARF_UPDATE as i32
    {
        target = (*rc).avg_frame_bandwidth as i64
            * (*p_rc).baseline_gf_interval as i64
            * af_ratio as i64
            / ((*p_rc).baseline_gf_interval + af_ratio - 1) as i64;
    } else {
        target = (*rc).avg_frame_bandwidth as i64 * (*p_rc).baseline_gf_interval as i64
            / ((*p_rc).baseline_gf_interval + af_ratio - 1) as i64;
    }
    return clamp_pframe_target_size(cpi, target, frame_update_type);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_calc_iframe_target_size_one_pass_vbr"
)]
pub unsafe extern "C-unwind" fn av1_calc_iframe_target_size_one_pass_vbr(
    cpi: *const AV1_COMP,
) -> i32 {
    static kf_ratio: i32 = 25;
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let target: i64 = (*rc).avg_frame_bandwidth as i64 * kf_ratio as i64;
    return clamp_iframe_target_size(cpi, target);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_calc_pframe_target_size_one_pass_cbr"
)]
pub unsafe extern "C-unwind" fn av1_calc_pframe_target_size_one_pass_cbr(
    cpi: *const AV1_COMP,
    frame_update_type: FRAME_UPDATE_TYPE,
) -> i32 {
    let oxcf: *const AV1EncoderConfig = &(*cpi).oxcf;
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let rc_cfg: *const RateControlCfg = &(*oxcf).rc_cfg;
    let refresh_frame: *const RefreshFrameInfo = &(*cpi).refresh_frame;
    let mut diff: i64 = (*p_rc).optimal_buffer_level - (*p_rc).buffer_level;
    if is_one_pass_rt_lag_params(cpi) != 0
        && ((*refresh_frame).alt_ref_frame as i32 != 0 || (*refresh_frame).golden_frame as i32 != 0)
    {
        diff = if diff < -(*p_rc).optimal_buffer_level {
            diff
        } else {
            -(*p_rc).optimal_buffer_level
        };
    }
    let one_pct_bits: i64 = 1 as i64 + (*p_rc).optimal_buffer_level / 100 as i64;
    let mut min_frame_target: i32 = if (*rc).avg_frame_bandwidth >> 4 > 200 {
        (*rc).avg_frame_bandwidth >> 4
    } else {
        200
    };
    let mut target: i64 = 0;
    if (*rc_cfg).gf_cbr_boost_pct != 0 {
        let af_ratio_pct: i32 = ((*rc_cfg).gf_cbr_boost_pct).wrapping_add(100 as u32) as i32;
        if frame_update_type as i32 == GF_UPDATE as i32
            || frame_update_type as i32 == OVERLAY_UPDATE as i32
        {
            target = (*rc).avg_frame_bandwidth as i64
                * (*p_rc).baseline_gf_interval as i64
                * af_ratio_pct as i64
                / ((*p_rc).baseline_gf_interval * 100 + af_ratio_pct - 100) as i64;
        } else {
            target =
                (*rc).avg_frame_bandwidth as i64 * (*p_rc).baseline_gf_interval as i64 * 100 as i64
                    / ((*p_rc).baseline_gf_interval * 100 + af_ratio_pct - 100) as i64;
        }
    } else {
        target = (*rc).avg_frame_bandwidth as i64;
    }
    if (*(*cpi).ppi).use_svc != 0 {
        let layer: i32 = (*cpi).svc.spatial_layer_id * (*cpi).svc.number_temporal_layers
            + (*cpi).svc.temporal_layer_id;
        let lc: *const LAYER_CONTEXT =
            &raw mut *((*cpi).svc.layer_context).offset(layer as isize) as *mut LAYER_CONTEXT;
        target = (*lc).avg_frame_size as i64;
        min_frame_target = if (*lc).avg_frame_size >> 4 > 200 {
            (*lc).avg_frame_size >> 4
        } else {
            200
        };
    }
    if diff > 0 as i64 {
        let pct_low: i32 = (if diff / one_pct_bits < (*rc_cfg).under_shoot_pct as i64 {
            diff / one_pct_bits
        } else {
            (*rc_cfg).under_shoot_pct as i64
        }) as i32;
        target -= target * pct_low as i64 / 200 as i64;
    } else if diff < 0 as i64 {
        let pct_high: i32 = (if -diff / one_pct_bits < (*rc_cfg).over_shoot_pct as i64 {
            -diff / one_pct_bits
        } else {
            (*rc_cfg).over_shoot_pct as i64
        }) as i32;
        target += target * pct_high as i64 / 200 as i64;
    }
    if (*rc_cfg).max_inter_bitrate_pct != 0 {
        let max_rate: i64 =
            (*rc).avg_frame_bandwidth as i64 * (*rc_cfg).max_inter_bitrate_pct as i64 / 100 as i64;
        target = if target < max_rate { target } else { max_rate };
    }
    if target > i32::MAX as i64 {
        target = i32::MAX as i64;
    }
    return if min_frame_target > target as i32 {
        min_frame_target
    } else {
        target as i32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_calc_iframe_target_size_one_pass_cbr"
)]
pub unsafe extern "C-unwind" fn av1_calc_iframe_target_size_one_pass_cbr(
    cpi: *const AV1_COMP,
) -> i32 {
    let rc: *const RATE_CONTROL = &(*cpi).rc;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let mut target: i64 = 0;
    if (*cpi).common.current_frame.frame_number == 0 as u32 {
        target = (if (*p_rc).starting_buffer_level / 2 as i64 > i32::MAX as i64 {
            i32::MAX
        } else {
            ((*p_rc).starting_buffer_level / 2 as i64) as i32
        }) as i64;
        if (*cpi).svc.number_temporal_layers > 1 && target < (i32::MAX >> 2) as i64 {
            target = target
                << (if 2 < (*cpi).svc.number_temporal_layers - 1 {
                    2
                } else {
                    (*cpi).svc.number_temporal_layers - 1
                });
        }
    } else {
        let mut kf_boost: i32 = 32;
        let framerate: f64 = (*cpi).framerate;
        kf_boost = if kf_boost > round(2 as f64 * framerate - 16 as f64) as i32 {
            kf_boost
        } else {
            round(2 as f64 * framerate - 16 as f64) as i32
        };
        if ((*rc).frames_since_key as f64) < framerate / 2 as f64 {
            kf_boost = ((kf_boost * (*rc).frames_since_key) as f64 / (framerate / 2 as f64)) as i32;
        }
        target = (16 + kf_boost) as i64 * (*rc).avg_frame_bandwidth as i64 >> 4;
    }
    return clamp_iframe_target_size(cpi, target);
}
unsafe extern "C-unwind" fn set_golden_update(cpi: *mut AV1_COMP) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let mut divisor: i32 = 10;
    if (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 {
        divisor = (*(*cpi).cyclic_refresh).percent_refresh;
    }
    let gf_length_mult: [i32; 2] = [8, 4];
    if divisor > 0 {
        (*p_rc).baseline_gf_interval =
            if gf_length_mult[(*cpi).sf.rt_sf.gf_length_lvl as usize] * (100 / divisor) < 160 {
                gf_length_mult[(*cpi).sf.rt_sf.gf_length_lvl as usize] * (100 / divisor)
            } else {
                160
            };
    } else {
        (*p_rc).baseline_gf_interval = FIXED_GF_INTERVAL_RT;
    }
    if (*rc).avg_frame_low_motion != 0 && (*rc).avg_frame_low_motion < 40 {
        (*p_rc).baseline_gf_interval = 16;
    }
}
unsafe extern "C-unwind" fn set_baseline_gf_interval(cpi: *mut AV1_COMP, frame_type: FRAME_TYPE) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    set_golden_update(cpi);
    if (*p_rc).baseline_gf_interval > (*rc).frames_to_key && (*cpi).oxcf.kf_cfg.auto_key as i32 != 0
    {
        (*p_rc).baseline_gf_interval = (*rc).frames_to_key;
    }
    (*p_rc).gfu_boost = DEFAULT_GF_BOOST_RT;
    (*p_rc).constrained_gf_group = if (*p_rc).baseline_gf_interval >= (*rc).frames_to_key
        && (*cpi).oxcf.kf_cfg.auto_key as i32 != 0
    {
        1
    } else {
        0
    };
    (*rc).frames_till_gf_update_due = (*p_rc).baseline_gf_interval;
    (*cpi).gf_frame_index = 0 as u8;
    if (*(*cpi).ppi).use_svc != 0 {
        let svc: *mut SVC = &raw mut (*cpi).svc;
        (*p_rc).baseline_gf_interval = MAX_STATIC_GF_GROUP_LENGTH - 1;
        (*p_rc).gfu_boost = 1;
        (*p_rc).constrained_gf_group = 0;
        (*rc).frames_till_gf_update_due = (*p_rc).baseline_gf_interval;
        let mut layer: i32 = 0;
        while layer < (*svc).number_spatial_layers * (*svc).number_temporal_layers {
            let lc: *mut LAYER_CONTEXT =
                &raw mut *((*svc).layer_context).offset(layer as isize) as *mut LAYER_CONTEXT;
            (*lc).p_rc.baseline_gf_interval = (*p_rc).baseline_gf_interval;
            (*lc).p_rc.gfu_boost = (*p_rc).gfu_boost;
            (*lc).p_rc.constrained_gf_group = (*p_rc).constrained_gf_group;
            (*lc).rc.frames_till_gf_update_due = (*rc).frames_till_gf_update_due;
            (*lc).group_index = 0 as u8;
            layer += 1;
        }
    }
    (*gf_group).size = (*p_rc).baseline_gf_interval;
    (*gf_group).update_type[0] = (if frame_type as i32 == KEY_FRAME as i32 {
        KF_UPDATE as i32
    } else {
        GF_UPDATE as i32
    }) as FRAME_UPDATE_TYPE;
    (*gf_group).refbuf_state[(*cpi).gf_frame_index as usize] =
        (if frame_type as i32 == KEY_FRAME as i32 {
            REFBUF_RESET as i32
        } else {
            REFBUF_UPDATE as i32
        }) as REFBUF_STATE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_adjust_gf_refresh_qp_one_pass_rt"
)]
pub unsafe extern "C-unwind" fn av1_adjust_gf_refresh_qp_one_pass_rt(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let rtc_ref: *mut RTC_REF = &raw mut (*(*cpi).ppi).rtc_ref;
    let resize_pending: i32 = is_frame_resize_pending(cpi) as i32;
    if resize_pending == 0 && (*rc).high_source_sad == 0 {
        let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
        let avg_qp: i32 = (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize];
        let allow_gf_update: i32 =
            ((*rc).frames_till_gf_update_due <= (*p_rc).baseline_gf_interval - 10) as i32;
        let mut gf_update_changed: i32 = 0;
        let thresh: i32 = 87;
        if ((*cm).current_frame.frame_number)
            .wrapping_sub((*cpi).rc.frame_num_last_gf_refresh as u32)
            < FIXED_GF_INTERVAL_RT as u32
            && (*rc).frames_till_gf_update_due == 1
            && (*cm).quant_params.base_qindex > avg_qp
        {
            (*rtc_ref).refresh[(*rtc_ref).gld_idx_1layer as usize] = 0;
            gf_update_changed = 1;
            (*cpi).refresh_frame.golden_frame = 0 != 0;
        } else if allow_gf_update != 0
            && ((*cm).quant_params.base_qindex < thresh * avg_qp / 100
                || (*rc).avg_frame_low_motion != 0 && (*rc).avg_frame_low_motion < 20)
        {
            (*rtc_ref).refresh[(*rtc_ref).gld_idx_1layer as usize] = 1;
            gf_update_changed = 1;
            (*cpi).refresh_frame.golden_frame = 1 != 0;
        }
        if gf_update_changed != 0 {
            set_baseline_gf_interval(cpi, INTER_FRAME as i32 as FRAME_TYPE);
            let mut refresh_mask: i32 = 0;
            let mut i: u32 = 0 as u32;
            while i < INTER_REFS_PER_FRAME as i32 as u32 {
                let ref_frame_map_idx: i32 = (*rtc_ref).ref_idx[i as usize];
                refresh_mask |= (*rtc_ref).refresh[ref_frame_map_idx as usize] << ref_frame_map_idx;
                i = i.wrapping_add(1);
            }
            (*cm).current_frame.refresh_frame_flags = refresh_mask;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_rtc_reference_structure_one_layer"
)]
pub unsafe extern "C-unwind" fn av1_set_rtc_reference_structure_one_layer(
    cpi: *mut AV1_COMP,
    gf_update: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let ext_flags: *mut ExternalFlags = &raw mut (*cpi).ext_flags;
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let ext_refresh_frame_flags: *mut ExtRefreshFrameFlagsInfo =
        &raw mut (*ext_flags).refresh_frame;
    let rtc_ref: *mut RTC_REF = &raw mut (*(*cpi).ppi).rtc_ref;
    let frame_number: u32 = if (*cpi).oxcf.rc_cfg.drop_frames_water_mark != 0 {
        (*rc).frame_number_encoded
    } else {
        (*cm).current_frame.frame_number
    };
    let mut lag_alt: u32 = 4 as u32;
    let mut last_idx: i32 = 0;
    let mut last_idx_refresh: i32 = 0;
    let mut gld_idx: i32 = 0;
    let mut alt_ref_idx: i32 = 0;
    let mut last2_idx: i32 = 0;
    (*ext_refresh_frame_flags).update_pending = 1 != 0;
    (*ext_flags).ref_frame_flags = 0;
    (*ext_refresh_frame_flags).last_frame = 1 != 0;
    (*ext_refresh_frame_flags).golden_frame = 0 != 0;
    (*ext_refresh_frame_flags).alt_ref_frame = 0 != 0;
    if (*cpi).sf.rt_sf.sad_based_adp_altref_lag != 0 {
        lag_alt = 6 as u32;
        let th_frame_sad: [[u64; 3]; 4] = [
            [18000 as u64, 18000 as u64, 18000 as u64],
            [25000 as u64, 25000 as u64, 25000 as u64],
            [40000 as u64, 30000 as u64, 20000 as u64],
            [30000 as u64, 25000 as u64, 20000 as u64],
        ];
        let th_idx: i32 = (*cpi).sf.rt_sf.sad_based_adp_altref_lag - 1;
        if cfg!(debug_assertions) as i32 != 0 && !(th_idx < 4) {
            crate::platform::ferrisma_assert_fail(
                b"th_idx < 4\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8 as *const core::ffi::c_char,
                3115 as u32,
                (::core::mem::transmute::<[u8; 42], [core::ffi::c_char; 42]>(
                    *b"av1_set_rtc_reference_structure_one_layer\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if (*rc).avg_source_sad > th_frame_sad[th_idx as usize][0] {
            lag_alt = 3 as u32;
        } else if (*rc).avg_source_sad > th_frame_sad[th_idx as usize][1] {
            lag_alt = 4 as u32;
        } else if (*rc).avg_source_sad > th_frame_sad[th_idx as usize][2] {
            lag_alt = 5 as u32;
        }
    }
    let mut i: i32 = 0;
    while i < INTER_REFS_PER_FRAME as i32 {
        (*rtc_ref).ref_idx[i as usize] = 7;
        i += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < REF_FRAMES as i32 {
        (*rtc_ref).refresh[i_0 as usize] = 0;
        i_0 += 1;
    }
    (*ext_flags).ref_frame_flags ^= AOM_LAST_FLAG as i32;
    if (*cpi).sf.rt_sf.force_only_last_ref == 0 {
        (*ext_flags).ref_frame_flags ^= AOM_ALT_FLAG as i32;
        (*ext_flags).ref_frame_flags ^= AOM_GOLD_FLAG as i32;
        if (*cpi).sf.rt_sf.ref_frame_comp_nonrd[1] != 0 {
            (*ext_flags).ref_frame_flags ^= AOM_LAST2_FLAG as i32;
        }
    }
    let sh: i32 = 6;
    if frame_number > 1 as u32 {
        last_idx = frame_number.wrapping_sub(1 as u32).wrapping_rem(sh as u32) as i32;
    }
    last_idx_refresh = frame_number.wrapping_rem(sh as u32) as i32;
    gld_idx = 6;
    if frame_number > lag_alt {
        alt_ref_idx = frame_number.wrapping_sub(lag_alt).wrapping_rem(sh as u32) as i32;
    }
    if (*cpi).sf.rt_sf.ref_frame_comp_nonrd[1] != 0 {
        if frame_number > 2 as u32 {
            last2_idx = frame_number.wrapping_sub(2 as u32).wrapping_rem(sh as u32) as i32;
        }
    }
    (*rtc_ref).ref_idx[0] = last_idx;
    (*rtc_ref).ref_idx[1] = last_idx_refresh;
    if (*cpi).sf.rt_sf.ref_frame_comp_nonrd[1] != 0 {
        (*rtc_ref).ref_idx[1] = last2_idx;
        (*rtc_ref).ref_idx[2] = last_idx_refresh;
    }
    (*rtc_ref).ref_idx[3] = gld_idx;
    (*rtc_ref).ref_idx[6] = alt_ref_idx;
    (*rtc_ref).refresh[last_idx_refresh as usize] = 1;
    if gf_update != 0 && (*cm).current_frame.frame_type as i32 != KEY_FRAME as i32 {
        (*ext_refresh_frame_flags).golden_frame = 1 != 0;
        (*rtc_ref).refresh[gld_idx as usize] = 1;
    }
    (*rtc_ref).gld_idx_1layer = gld_idx;
    (*cpi).rt_reduce_num_ref_buffers = 1;
    (*cpi).rt_reduce_num_ref_buffers &= ((*rtc_ref).ref_idx[0] < 7) as i32;
    (*cpi).rt_reduce_num_ref_buffers &= ((*rtc_ref).ref_idx[1] < 7) as i32;
    (*cpi).rt_reduce_num_ref_buffers &= ((*rtc_ref).ref_idx[3] < 7) as i32;
    (*cpi).rt_reduce_num_ref_buffers &= ((*rtc_ref).ref_idx[6] < 7) as i32;
    if (*cpi).sf.rt_sf.ref_frame_comp_nonrd[1] != 0 {
        (*cpi).rt_reduce_num_ref_buffers &= ((*rtc_ref).ref_idx[2] < 7) as i32;
    }
}
unsafe extern "C-unwind" fn set_block_is_active(
    active_map_4x4: *mut u8,
    mi_cols: i32,
    mi_rows: i32,
    sbi_col: i32,
    sbi_row: i32,
) -> i32 {
    let num_4x4: i32 = 16;
    let r: i32 = sbi_row << 4;
    let c: i32 = sbi_col << 4;
    let row_max: i32 = if num_4x4 < mi_rows - r {
        num_4x4
    } else {
        mi_rows - r
    };
    let col_max: i32 = if num_4x4 < mi_cols - c {
        num_4x4
    } else {
        mi_cols - c
    };
    let mut x: i32 = 0;
    while x < row_max {
        let mut y: i32 = 0;
        while y < col_max {
            if *active_map_4x4.offset(((r + x) * mi_cols + (c + y)) as isize) as i32
                == AM_SEGMENT_ID_ACTIVE
            {
                return 1;
            }
            y += 4;
        }
        x += 4;
    }
    return 0;
}
unsafe extern "C-unwind" fn estimate_scroll_motion(
    cpi: *const AV1_COMP,
    src_buf: *mut u8,
    last_src_buf: *mut u8,
    src_stride: i32,
    ref_stride: i32,
    bsize: BLOCK_SIZE,
    pos_col: i32,
    pos_row: i32,
    best_intmv_col: *mut i32,
    best_intmv_row: *mut i32,
    sw_col: i32,
    sw_row: i32,
) -> u32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let bh: i32 = block_size_high[bsize as usize] as i32;
    let full_search: i32 = 1;
    let border: i32 = ((*cpi).oxcf.border_in_pixels >> 4) << 4;
    let mut search_size_width: i32 = sw_col;
    let mut search_size_height: i32 = sw_row;
    if pos_col - search_size_width < -border || pos_col + search_size_width > (*cm).width + border {
        search_size_width = border;
    }
    if pos_row - search_size_height < -border
        || pos_row + search_size_height > (*cm).height + border
    {
        search_size_height = border;
    }
    let mut ref_buf: *const u8 = 0 as *const u8;
    let row_norm_factor: i32 = mi_size_high_log2[bsize as usize] as i32 + 1;
    let col_norm_factor: i32 = 3 + (bw >> 5);
    let ref_buf_width: i32 = (search_size_width << 1) + bw;
    let ref_buf_height: i32 = (search_size_height << 1) + bh;
    let hbuf: *mut i16 =
        aom_malloc((ref_buf_width as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize))
            as *mut i16;
    let vbuf: *mut i16 =
        aom_malloc((ref_buf_height as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize))
            as *mut i16;
    let src_hbuf: *mut i16 =
        aom_malloc((bw as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize)) as *mut i16;
    let src_vbuf: *mut i16 =
        aom_malloc((bh as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize)) as *mut i16;
    if hbuf.is_null() || vbuf.is_null() || src_hbuf.is_null() || src_vbuf.is_null() {
        aom_free(hbuf as *mut core::ffi::c_void);
        aom_free(vbuf as *mut core::ffi::c_void);
        aom_free(src_hbuf as *mut core::ffi::c_void);
        aom_free(src_vbuf as *mut core::ffi::c_void);
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate hbuf, vbuf, src_hbuf, or src_vbuf\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    ref_buf = last_src_buf.offset(-(search_size_width as isize));
    aom_int_pro_row_c(
        hbuf,
        ref_buf,
        ref_stride,
        ref_buf_width,
        bh,
        row_norm_factor,
    );
    ref_buf = last_src_buf.offset(-((search_size_height * ref_stride) as isize));
    aom_int_pro_col_c(
        vbuf,
        ref_buf,
        ref_stride,
        bw,
        ref_buf_height,
        col_norm_factor,
    );
    aom_int_pro_row_c(src_hbuf, src_buf, src_stride, bw, bh, row_norm_factor);
    aom_int_pro_col_c(src_vbuf, src_buf, src_stride, bw, bh, col_norm_factor);
    let mut best_sad: u32 = 0;
    let mut best_sad_col: i32 = 0;
    let mut best_sad_row: i32 = 0;
    *best_intmv_col = av1_vector_match(
        hbuf,
        src_hbuf,
        mi_size_wide_log2[bsize as usize] as i32,
        search_size_width,
        search_size_width,
        full_search,
        &raw mut best_sad_col,
    );
    *best_intmv_row = av1_vector_match(
        vbuf,
        src_vbuf,
        mi_size_high_log2[bsize as usize] as i32,
        search_size_height,
        search_size_height,
        full_search,
        &raw mut best_sad_row,
    );
    if best_sad_col < best_sad_row {
        *best_intmv_row = 0;
        best_sad = best_sad_col as u32;
    } else {
        *best_intmv_col = 0;
        best_sad = best_sad_row as u32;
    }
    aom_free(hbuf as *mut core::ffi::c_void);
    aom_free(vbuf as *mut core::ffi::c_void);
    aom_free(src_hbuf as *mut core::ffi::c_void);
    aom_free(src_vbuf as *mut core::ffi::c_void);
    return best_sad;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_rc_scene_detection_onepass_rt"
)]
pub unsafe extern "C-unwind" fn av1_rc_scene_detection_onepass_rt(
    cpi: *mut AV1_COMP,
    frame_input: *const EncodeFrameInput,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let unscaled_src: *const YV12_BUFFER_CONFIG = (*frame_input).source;
    let unscaled_last_src: *const YV12_BUFFER_CONFIG = (*frame_input).last_source;
    let mut src_y: *mut u8 = 0 as *mut u8;
    let mut src_ystride: i32 = 0;
    let mut src_width: i32 = 0;
    let mut src_height: i32 = 0;
    let mut last_src_y: *mut u8 = 0 as *mut u8;
    let mut last_src_ystride: i32 = 0;
    let mut last_src_width: i32 = 0;
    let mut last_src_height: i32 = 0;
    let mut width: i32 = (*cm).width;
    let mut height: i32 = (*cm).height;
    if (*cpi).svc.number_spatial_layers > 1 {
        width = (*cpi).oxcf.frm_dim_cfg.width;
        height = (*cpi).oxcf.frm_dim_cfg.height;
    }
    if width != (*cm).render_width
        || height != (*cm).render_height
        || (*cpi).svc.number_spatial_layers > 1
        || unscaled_src.is_null()
        || unscaled_last_src.is_null()
        || is_one_pass_rt_lag_params(cpi) != 0
    {
        aom_free((*cpi).src_sad_blk_64x64 as *mut core::ffi::c_void);
        (*cpi).src_sad_blk_64x64 = 0 as *mut u64;
        (*cpi).src_sad_blk_alloc_size = 0;
    }
    if unscaled_src.is_null() || unscaled_last_src.is_null() {
        return;
    }
    src_y = (*unscaled_src).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    src_ystride = (*unscaled_src).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    src_width = (*unscaled_src).c2rust_unnamed.c2rust_unnamed.y_width;
    src_height = (*unscaled_src).c2rust_unnamed_0.c2rust_unnamed.y_height;
    last_src_y = (*unscaled_last_src)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer;
    last_src_ystride = (*unscaled_last_src)
        .c2rust_unnamed_3
        .c2rust_unnamed
        .y_stride;
    last_src_width = (*unscaled_last_src).c2rust_unnamed.c2rust_unnamed.y_width;
    last_src_height = (*unscaled_last_src)
        .c2rust_unnamed_0
        .c2rust_unnamed
        .y_height;
    if src_width != last_src_width || src_height != last_src_height {
        aom_free((*cpi).src_sad_blk_64x64 as *mut core::ffi::c_void);
        (*cpi).src_sad_blk_64x64 = 0 as *mut u64;
        (*cpi).src_sad_blk_alloc_size = 0;
        return;
    }
    (*rc).high_source_sad = 0;
    (*rc).percent_blocks_with_motion = 0;
    (*rc).max_block_source_sad = 0 as u64;
    (*rc).prev_avg_source_sad = (*rc).avg_source_sad;
    let mut num_mi_cols: i32 = (*cm).mi_params.mi_cols;
    let mut num_mi_rows: i32 = (*cm).mi_params.mi_rows;
    if (*cpi).svc.number_spatial_layers > 1 {
        num_mi_cols = size_in_mi(src_width);
        num_mi_rows = size_in_mi(src_height);
    }
    let mut num_zero_temp_sad: i32 = 0;
    let mut min_thresh: u32 =
        (if (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32 {
            8000
        } else {
            10000
        }) as u32;
    if (*cpi).sf.rt_sf.higher_thresh_scene_detection != 0 {
        min_thresh = (if (*cm).width * (*cm).height <= 320 * 240 && (*cpi).framerate < 10.0f64 {
            50000
        } else {
            100000
        }) as u32;
    }
    let bsize: BLOCK_SIZE = BLOCK_64X64;
    let mut avg_sad: u64 = 0 as u64;
    let mut tmp_sad: u64 = 0 as u64;
    let mut num_samples: i32 = 0;
    let thresh: i32 = if (*cm).width * (*cm).height <= 320 * 240 && (*cpi).framerate < 10.0f64
        || (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32
    {
        5
    } else {
        6
    };
    let sb_size_by_mb: i32 = if (*(*cm).seq_params).sb_size as i32 == BLOCK_128X128 as i32 {
        (*(*cm).seq_params).mib_size >> 1
    } else {
        (*(*cm).seq_params).mib_size
    };
    let sb_cols: i32 = (num_mi_cols + sb_size_by_mb - 1) / sb_size_by_mb;
    let sb_rows: i32 = (num_mi_rows + sb_size_by_mb - 1) / sb_size_by_mb;
    let sum_sq_thresh: u64 = 10000 as u64;
    let mut num_low_var_high_sumdiff: i32 = 0;
    let mut light_change: i32 = 0;
    let check_light_change: i32 = 0;
    let border: i32 =
        ((*rc).prev_frame_is_dropped != 0 || (*cpi).svc.number_temporal_layers > 1) as i32;
    if width == (*cm).render_width
        && height == (*cm).render_height
        && (*cpi).svc.number_spatial_layers == 1
        && is_one_pass_rt_lag_params(cpi) == 0
    {
        if (*cpi).src_sad_blk_alloc_size != sb_cols * sb_rows {
            aom_free((*cpi).src_sad_blk_64x64 as *mut core::ffi::c_void);
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3370 as u32,
                    (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                        *b"av1_rc_scene_detection_onepass_rt\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*cpi).src_sad_blk_64x64 = aom_calloc(
                (sb_cols * sb_rows) as usize,
                ::core::mem::size_of::<u64>() as usize,
            ) as *mut u64;
            if ((*cpi).src_sad_blk_64x64).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cpi->src_sad_blk_64x64 at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8
                            as *const core::ffi::c_char,
                        3370,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cpi->src_sad_blk_64x64\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            (*cpi).src_sad_blk_alloc_size = sb_cols * sb_rows;
        }
    }
    let mi_params: *const CommonModeInfoParams = &raw mut (*cpi).common.mi_params;
    let mi_cols: i32 = (*mi_params).mi_cols;
    let mi_rows: i32 = (*mi_params).mi_rows;
    let active_map_4x4: *mut u8 = (*cpi).active_map.map;
    let mut sbi_row: i32 = 0;
    while sbi_row < sb_rows - border {
        let mut sbi_col: i32 = 0;
        while sbi_col < sb_cols {
            let mut block_is_active: i32 = 1;
            if (*cpi).active_map.enabled != 0 && (*rc).percent_blocks_inactive > 0 {
                block_is_active =
                    set_block_is_active(active_map_4x4, mi_cols, mi_rows, sbi_col, sbi_row);
            }
            if block_is_active != 0 {
                tmp_sad = ((*(*cpi).ppi).fn_ptr[bsize as usize].sdf)
                    .expect("non-null function pointer")(
                    src_y,
                    src_ystride,
                    last_src_y,
                    last_src_ystride,
                ) as u64;
            } else {
                tmp_sad = 0 as u64;
            }
            if !((*cpi).src_sad_blk_64x64).is_null() {
                *((*cpi).src_sad_blk_64x64).offset((sbi_col + sbi_row * sb_cols) as isize) =
                    tmp_sad;
            }
            if check_light_change != 0 {
                let mut sse: u32 = 0;
                let mut variance: u32 = 0;
                variance = ((*(*cpi).ppi).fn_ptr[bsize as usize].vf)
                    .expect("non-null function pointer")(
                    src_y,
                    src_ystride,
                    last_src_y,
                    last_src_ystride,
                    &raw mut sse,
                );
                if variance < sse >> 1 && sse.wrapping_sub(variance) as u64 > sum_sq_thresh {
                    num_low_var_high_sumdiff += 1;
                }
            }
            avg_sad = avg_sad.wrapping_add(tmp_sad);
            num_samples += 1;
            if tmp_sad == 0 as u64 {
                num_zero_temp_sad += 1;
            }
            if tmp_sad > (*rc).max_block_source_sad {
                (*rc).max_block_source_sad = tmp_sad;
            }
            src_y = src_y.offset(64);
            last_src_y = last_src_y.offset(64);
            sbi_col += 1;
        }
        src_y = src_y.offset(((src_ystride << 6) - (sb_cols << 6)) as isize);
        last_src_y = last_src_y.offset(((last_src_ystride << 6) - (sb_cols << 6)) as isize);
        sbi_row += 1;
    }
    if check_light_change != 0 && num_samples > 0 && num_low_var_high_sumdiff > num_samples >> 1 {
        light_change = 1;
    }
    if num_samples > 0 {
        avg_sad = avg_sad.wrapping_div(num_samples as u64);
    }
    let thresh_zero_sad_samples: i32 = if avg_sad > (8 as u32).wrapping_mul(min_thresh) as u64 {
        3 * (num_samples >> 2)
    } else {
        num_samples >> 1
    };
    if light_change == 0
        && avg_sad
            > (if min_thresh > ((*rc).avg_source_sad).wrapping_mul(thresh as u64) as u32 {
                min_thresh
            } else {
                ((*rc).avg_source_sad).wrapping_mul(thresh as u64) as u32
            }) as u64
        && (*rc).frames_since_key > 1 + (*cpi).svc.number_spatial_layers
        && num_zero_temp_sad < thresh_zero_sad_samples
    {
        (*rc).high_source_sad = 1;
    } else {
        (*rc).high_source_sad = 0;
    }
    (*rc).avg_source_sad = (3 as u64)
        .wrapping_mul((*rc).avg_source_sad)
        .wrapping_add(avg_sad)
        >> 2;
    (*rc).frame_source_sad = avg_sad;
    if num_samples > 0 {
        (*rc).percent_blocks_with_motion = (num_samples - num_zero_temp_sad) * 100 / num_samples;
    }
    if (*rc).frame_source_sad > 0 as u64 {
        (*rc).static_since_last_scene_change = 0;
    }
    if (*rc).high_source_sad != 0 {
        (*cpi).rc.frames_since_scene_change = 0;
        (*rc).static_since_last_scene_change = 1;
    }
    let scale: i32 = if (*unscaled_src).c2rust_unnamed.c2rust_unnamed.y_width
        * (*unscaled_src).c2rust_unnamed_0.c2rust_unnamed.y_height
        > 1920 * 1080
    {
        30
    } else {
        10
    };
    let thresh_high_motion: u64 = (scale * 64 * 64) as u64;
    if (*cpi).svc.temporal_layer_id == 0 && (*rc).drop_count_consec < 3 {
        (*cpi).rc.high_motion_content_screen_rtc = 0;
        if (*cpi).oxcf.speed >= 11
            && is_one_pass_rt_lag_params(cpi) == 0
            && (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32
            && (*rc).num_col_blscroll_last_tl0 < 5
            && (*rc).num_row_blscroll_last_tl0 < 5
            && (*rc).percent_blocks_with_motion > 40
            && (*rc).prev_avg_source_sad > thresh_high_motion
            && (*rc).avg_source_sad > thresh_high_motion
            && ((*rc).frame_number_encoded).wrapping_sub((*rc).last_frame_low_source_sad)
                > 12 as u32
            && (*rc).avg_frame_low_motion < 60
            && (*unscaled_src).c2rust_unnamed.c2rust_unnamed.y_width >= 1280
            && (*unscaled_src).c2rust_unnamed_0.c2rust_unnamed.y_height >= 720
        {
            (*cpi).rc.high_motion_content_screen_rtc = 1;
            if (*(*cm).seq_params).bit_depth as u32 == 8 as u32 {
                let mut sw_row: i32 = if (*cpi).rc.frame_source_sad > 20000 as u64 {
                    512
                } else {
                    192
                };
                let mut sw_col: i32 = if (*cpi).rc.frame_source_sad > 20000 as u64 {
                    512
                } else {
                    160
                };
                if (*cm).width * (*cm).height >= 3840 * 2160
                    && (*cpi).svc.number_temporal_layers > 1
                {
                    sw_row = sw_row << 1;
                    sw_col = sw_col << 1;
                }
                let num_pts: i32 = if (*unscaled_src).c2rust_unnamed.c2rust_unnamed.y_width
                    * (*unscaled_src).c2rust_unnamed_0.c2rust_unnamed.y_height
                    >= 1920 * 1080
                {
                    3
                } else {
                    1
                };
                let mut pts: i32 = 0;
                while pts < num_pts {
                    let mut fac: i32 = 1;
                    let mut shift: i32 = 1;
                    if pts == 1 {
                        fac = 1;
                        shift = 2;
                    } else if pts == 2 {
                        fac = 3;
                        shift = 2;
                    }
                    let mut pos_col: i32 =
                        (fac * (*unscaled_src).c2rust_unnamed.c2rust_unnamed.y_width >> shift) - 64;
                    let mut pos_row: i32 =
                        (fac * (*unscaled_src).c2rust_unnamed_0.c2rust_unnamed.y_height >> shift)
                            - 64;
                    pos_col = if sw_col
                        > (if ((*unscaled_src).c2rust_unnamed.c2rust_unnamed.y_width - sw_col - 1)
                            < pos_col
                        {
                            (*unscaled_src).c2rust_unnamed.c2rust_unnamed.y_width - sw_col - 1
                        } else {
                            pos_col
                        }) {
                        sw_col
                    } else if ((*unscaled_src).c2rust_unnamed.c2rust_unnamed.y_width - sw_col - 1)
                        < pos_col
                    {
                        (*unscaled_src).c2rust_unnamed.c2rust_unnamed.y_width - sw_col - 1
                    } else {
                        pos_col
                    };
                    pos_row = if sw_row
                        > (if ((*unscaled_src).c2rust_unnamed_0.c2rust_unnamed.y_height
                            - sw_row
                            - 1)
                            < pos_row
                        {
                            (*unscaled_src).c2rust_unnamed_0.c2rust_unnamed.y_height - sw_row - 1
                        } else {
                            pos_row
                        }) {
                        sw_row
                    } else if ((*unscaled_src).c2rust_unnamed_0.c2rust_unnamed.y_height
                        - sw_row
                        - 1)
                        < pos_row
                    {
                        (*unscaled_src).c2rust_unnamed_0.c2rust_unnamed.y_height - sw_row - 1
                    } else {
                        pos_row
                    };
                    if pos_col >= 0
                        && pos_col < (*unscaled_src).c2rust_unnamed.c2rust_unnamed.y_width - 64
                        && pos_row >= 0
                        && pos_row < (*unscaled_src).c2rust_unnamed_0.c2rust_unnamed.y_height - 64
                    {
                        src_y = ((*unscaled_src).c2rust_unnamed_4.c2rust_unnamed.y_buffer)
                            .offset((pos_row * src_ystride) as isize)
                            .offset(pos_col as isize);
                        last_src_y = ((*unscaled_last_src)
                            .c2rust_unnamed_4
                            .c2rust_unnamed
                            .y_buffer)
                            .offset((pos_row * last_src_ystride) as isize)
                            .offset(pos_col as isize);
                        let mut best_intmv_col: i32 = 0;
                        let mut best_intmv_row: i32 = 0;
                        let y_sad: u32 = estimate_scroll_motion(
                            cpi,
                            src_y,
                            last_src_y,
                            src_ystride,
                            last_src_ystride,
                            BLOCK_128X128,
                            pos_col,
                            pos_row,
                            &raw mut best_intmv_col,
                            &raw mut best_intmv_row,
                            sw_col,
                            sw_row,
                        );
                        let sad_thresh: u32 =
                            (if abs(best_intmv_col) > 150 || abs(best_intmv_row) > 150 {
                                300
                            } else {
                                150
                            }) as u32;
                        if y_sad < sad_thresh
                            && (abs(best_intmv_col) > 16 || abs(best_intmv_row) > 16)
                        {
                            (*cpi).rc.high_motion_content_screen_rtc = 0;
                            break;
                        }
                    }
                    pts += 1;
                }
            }
        }
        if (*cpi).svc.number_spatial_layers > 1 || (*cpi).svc.number_temporal_layers > 1 {
            let svc: *mut SVC = &raw mut (*cpi).svc;
            let mut sl: i32 = 0;
            while sl < (*svc).number_spatial_layers {
                let mut tl: i32 = 1;
                while tl < (*svc).number_temporal_layers {
                    let layer: i32 = sl * (*svc).number_temporal_layers + tl;
                    let lc: *mut LAYER_CONTEXT = &raw mut *((*svc).layer_context)
                        .offset(layer as isize)
                        as *mut LAYER_CONTEXT;
                    let lrc: *mut RATE_CONTROL = &raw mut (*lc).rc;
                    (*lrc).high_motion_content_screen_rtc = (*rc).high_motion_content_screen_rtc;
                    tl += 1;
                }
                sl += 1;
            }
        }
    }
    if (*cpi).svc.number_spatial_layers > 1 {
        let svc_0: *mut SVC = &raw mut (*cpi).svc;
        let mut sl_0: i32 = 0;
        while sl_0 < (*svc_0).number_spatial_layers {
            let tl_0: i32 = (*svc_0).temporal_layer_id;
            let layer_0: i32 = sl_0 * (*svc_0).number_temporal_layers + tl_0;
            let lc_0: *mut LAYER_CONTEXT =
                &raw mut *((*svc_0).layer_context).offset(layer_0 as isize) as *mut LAYER_CONTEXT;
            let lrc_0: *mut RATE_CONTROL = &raw mut (*lc_0).rc;
            (*lrc_0).high_source_sad = (*rc).high_source_sad;
            (*lrc_0).frame_source_sad = (*rc).frame_source_sad;
            (*lrc_0).avg_source_sad = (*rc).avg_source_sad;
            (*lrc_0).percent_blocks_with_motion = (*rc).percent_blocks_with_motion;
            (*lrc_0).max_block_source_sad = (*rc).max_block_source_sad;
            sl_0 += 1;
        }
    }
}
static AV1_VAR_OFFS: [u8; 128] = [
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
];
unsafe extern "C-unwind" fn rc_spatial_act_onepass_rt(
    cpi: *mut AV1_COMP,
    mut src_y: *mut u8,
    src_ystride: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let num_mi_cols: i32 = (*cm).mi_params.mi_cols;
    let num_mi_rows: i32 = (*cm).mi_params.mi_rows;
    let bsize: BLOCK_SIZE = BLOCK_64X64;
    let mut avg_variance: u64 = 0 as u64;
    let mut num_samples: i32 = 0;
    let mut num_zero_var_blocks: i32 = 0;
    (*cpi).rc.perc_spatial_flat_blocks = 0;
    let sb_size_by_mb: i32 = if (*(*cm).seq_params).sb_size as i32 == BLOCK_128X128 as i32 {
        (*(*cm).seq_params).mib_size >> 1
    } else {
        (*(*cm).seq_params).mib_size
    };
    let sb_cols: i32 = (num_mi_cols + sb_size_by_mb - 1) / sb_size_by_mb;
    let sb_rows: i32 = (num_mi_rows + sb_size_by_mb - 1) / sb_size_by_mb;
    let mut sbi_row: i32 = 0;
    while sbi_row < sb_rows {
        let mut sbi_col: i32 = 0;
        while sbi_col < sb_cols {
            let mut sse: u32 = 0;
            let var: u32 = ((*(*cpi).ppi).fn_ptr[bsize as usize].vf)
                .expect("non-null function pointer")(
                src_y,
                src_ystride,
                core::ptr::addr_of!(AV1_VAR_OFFS).cast::<u8>(),
                0,
                &raw mut sse,
            ) as u32;
            avg_variance = avg_variance.wrapping_add(var as u64);
            num_samples += 1;
            if var == 0 as u32 {
                num_zero_var_blocks += 1;
            }
            src_y = src_y.offset(64);
            sbi_col += 1;
        }
        src_y = src_y.offset(((src_ystride << 6) - (sb_cols << 6)) as isize);
        sbi_row += 1;
    }
    if num_samples > 0 {
        (*cpi).rc.perc_spatial_flat_blocks = 100 * num_zero_var_blocks / num_samples;
        avg_variance = avg_variance.wrapping_div(num_samples as u64);
    }
    (*cpi).rc.frame_spatial_variance = avg_variance >> 12;
}
unsafe extern "C-unwind" fn set_gf_interval_update_onepass_rt(
    cpi: *mut AV1_COMP,
    frame_type: FRAME_TYPE,
) -> i32 {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let mut gf_update: i32 = 0;
    let resize_pending: i32 = is_frame_resize_pending(cpi) as i32;
    if (resize_pending != 0 || (*rc).high_source_sad != 0 || (*rc).frames_till_gf_update_due == 0)
        && (*cpi).svc.temporal_layer_id == 0
        && (*cpi).svc.spatial_layer_id == 0
    {
        set_baseline_gf_interval(cpi, frame_type);
        gf_update = 1;
    }
    return gf_update;
}
unsafe extern "C-unwind" fn resize_reset_rc(
    cpi: *mut AV1_COMP,
    resize_width: i32,
    resize_height: i32,
    prev_width: i32,
    prev_height: i32,
) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let svc: *mut SVC = &raw mut (*cpi).svc;
    let mut target_bits_per_frame: i32 = 0;
    let mut active_worst_quality: i32 = 0;
    let mut qindex: i32 = 0;
    let tot_scale_change: f64 =
        (resize_width * resize_height) as f64 / (prev_width * prev_height) as f64;
    (*svc).skip_mvsearch_last = 0;
    (*svc).skip_mvsearch_gf = 0;
    (*svc).skip_mvsearch_altref = 0;
    (*p_rc).buffer_level = (*p_rc).optimal_buffer_level;
    (*p_rc).bits_off_target = (*p_rc).optimal_buffer_level;
    (*rc).this_frame_target =
        av1_calc_pframe_target_size_one_pass_cbr(cpi, INTER_FRAME as i32 as FRAME_UPDATE_TYPE);
    target_bits_per_frame = (*rc).this_frame_target;
    if tot_scale_change > 4.0f64 {
        (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] = (*rc).worst_quality;
    } else if tot_scale_change > 1.0f64 {
        (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] =
            (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] + (*rc).worst_quality >> 1;
    }
    active_worst_quality = calc_active_worst_quality_no_stats_cbr(cpi);
    qindex = av1_rc_regulate_q(
        cpi,
        target_bits_per_frame,
        (*rc).best_quality,
        active_worst_quality,
        resize_width,
        resize_height,
    );
    if tot_scale_change < 1.0f64 && qindex > 90 * (*rc).worst_quality / 100 {
        (*p_rc).rate_correction_factors[INTER_NORMAL as i32 as usize] *= 0.85f64;
    }
    if tot_scale_change >= 1.0f64 {
        if tot_scale_change < 4.0f64
            && qindex > 130 * (*p_rc).last_q[INTER_FRAME as i32 as usize] / 100
        {
            (*p_rc).rate_correction_factors[INTER_NORMAL as i32 as usize] *= 0.8f64;
        }
        if qindex <= 120 * (*p_rc).last_q[INTER_FRAME as i32 as usize] / 100 {
            (*p_rc).rate_correction_factors[INTER_NORMAL as i32 as usize] *= 1.5f64;
        }
    }
    if (*svc).number_temporal_layers > 1 {
        let mut tl: i32 = 0;
        while tl < (*svc).number_temporal_layers {
            let mut lc: *mut LAYER_CONTEXT = 0 as *mut LAYER_CONTEXT;
            lc = &raw mut *((*svc).layer_context)
                .offset(((*svc).spatial_layer_id * (*svc).number_temporal_layers + tl) as isize)
                as *mut LAYER_CONTEXT;
            (*lc).rc.resize_state = (*rc).resize_state;
            (*lc).p_rc.buffer_level = (*lc).p_rc.optimal_buffer_level;
            (*lc).p_rc.bits_off_target = (*lc).p_rc.optimal_buffer_level;
            (*lc).p_rc.rate_correction_factors[INTER_NORMAL as i32 as usize] =
                (*p_rc).rate_correction_factors[INTER_NORMAL as i32 as usize];
            (*lc).p_rc.avg_frame_qindex[INTER_FRAME as i32 as usize] =
                (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize];
            tl += 1;
        }
    }
}
unsafe extern "C-unwind" fn dynamic_resize_one_pass_cbr(cpi: *mut AV1_COMP, one_half_only: i32) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let mut resize_action: RESIZE_ACTION = NO_RESIZE;
    let avg_qp_thr1: i32 = 70;
    let avg_qp_thr2: i32 = 50;
    let min_width: i32 = 160 * 4 / 3;
    let min_height: i32 = 90 * 4 / 3;
    let mut down_size_on: i32 = 1;
    if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32 {
        (*rc).resize_avg_qp = 0;
        (*rc).resize_count = 0;
        (*rc).resize_buffer_underflow = 0;
        return;
    }
    if (*cm).width * (*cm).height < min_width * min_height {
        down_size_on = 0;
    }
    if (*rc).frames_since_key as f64 > (*cpi).framerate && (*rc).high_source_sad == 0 {
        let window: i32 = if 60 > (3 as f64 * (*cpi).framerate) as i32 {
            60
        } else {
            (3 as f64 * (*cpi).framerate) as i32
        };
        (*rc).resize_avg_qp += (*p_rc).last_q[INTER_FRAME as i32 as usize];
        if (*(*cpi).ppi).p_rc.buffer_level
            < (30 as i64 * (*p_rc).optimal_buffer_level / 100 as i64) as i32 as i64
        {
            (*rc).resize_buffer_underflow += 1;
        }
        (*rc).resize_count += 1;
        if (*rc).resize_count >= window {
            let avg_qp: i32 = (*rc).resize_avg_qp / (*rc).resize_count;
            if (*rc).resize_buffer_underflow > (*rc).resize_count >> 2 && down_size_on != 0 {
                if (*rc).resize_state as u32 == THREE_QUARTER as i32 as u32 {
                    resize_action = DOWN_ONEHALF;
                    (*rc).resize_state = ONE_HALF;
                } else if (*rc).resize_state as u32 == ORIG as i32 as u32 {
                    resize_action = (if one_half_only != 0 {
                        DOWN_ONEHALF as i32
                    } else {
                        DOWN_THREEFOUR as i32
                    }) as RESIZE_ACTION;
                    (*rc).resize_state = (if one_half_only != 0 {
                        ONE_HALF as i32
                    } else {
                        THREE_QUARTER as i32
                    }) as RESIZE_STATE;
                }
            } else if (*rc).resize_state as u32 != ORIG as i32 as u32
                && avg_qp < avg_qp_thr1 * (*cpi).rc.worst_quality / 100
            {
                if (*rc).resize_state as u32 == THREE_QUARTER as i32 as u32
                    || avg_qp < avg_qp_thr2 * (*cpi).rc.worst_quality / 100
                    || one_half_only != 0
                {
                    resize_action = UP_ORIG;
                    (*rc).resize_state = ORIG;
                } else if (*rc).resize_state as u32 == ONE_HALF as i32 as u32 {
                    resize_action = UP_THREEFOUR;
                    (*rc).resize_state = THREE_QUARTER;
                }
            }
            (*rc).resize_avg_qp = 0;
            (*rc).resize_count = 0;
            (*rc).resize_buffer_underflow = 0;
        }
    }
    if resize_action as i32 != NO_RESIZE as i32 {
        let mut resize_width: i32 = (*cpi).oxcf.frm_dim_cfg.width;
        let mut resize_height: i32 = (*cpi).oxcf.frm_dim_cfg.height;
        let mut resize_scale_num: i32 = 1;
        let mut resize_scale_den: i32 = 1;
        if resize_action as i32 == DOWN_THREEFOUR as i32
            || resize_action as i32 == UP_THREEFOUR as i32
        {
            resize_scale_num = 3;
            resize_scale_den = 4;
        } else if resize_action as i32 == DOWN_ONEHALF as i32 {
            resize_scale_num = 1;
            resize_scale_den = 2;
        }
        resize_width = resize_width * resize_scale_num / resize_scale_den;
        resize_height = resize_height * resize_scale_num / resize_scale_den;
        resize_reset_rc(cpi, resize_width, resize_height, (*cm).width, (*cm).height);
    }
}
#[inline]
unsafe extern "C-unwind" fn set_key_frame(cpi: *mut AV1_COMP, frame_flags: u32) -> i32 {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let svc: *mut SVC = &raw mut (*cpi).svc;
    if (*cm).current_frame.frame_number == 0 as u32 {
        return 1;
    }
    if frame_flags & FRAMEFLAGS_KEY as i32 as u32 != 0 {
        return 1;
    }
    if (*(*cpi).ppi).use_svc == 0 {
        if (*cpi).oxcf.kf_cfg.auto_key as i32 != 0 && (*rc).frames_to_key == 0 {
            return 1;
        }
    } else if (*svc).spatial_layer_id == 0
        && ((*cpi).oxcf.kf_cfg.auto_key as i32 != 0
            && ((*cpi).oxcf.kf_cfg.key_freq_max == 0
                || ((*svc).current_superframe)
                    .wrapping_rem((*cpi).oxcf.kf_cfg.key_freq_max as u32)
                    == 0 as u32))
    {
        return 1;
    }
    return 0;
}
unsafe extern "C-unwind" fn set_flag_rps_bias_recovery_frame(cpi: *const AV1_COMP) -> bool {
    if (*(*cpi).ppi).rtc_ref.set_ref_frame_config != 0
        && (*cpi).svc.number_temporal_layers == 1
        && (*cpi).svc.number_spatial_layers == 1
        && (*(*cpi).ppi).rtc_ref.reference_was_previous_frame as i32 != 0
    {
        let min_dist: i32 = av1_svc_get_min_ref_dist(cpi as *const AV1_COMP);
        if min_dist != i32::MAX && min_dist >= 4 {
            return 1 != 0;
        }
    }
    return 0 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_one_pass_rt_params"
)]
pub unsafe extern "C-unwind" fn av1_get_one_pass_rt_params(
    cpi: *mut AV1_COMP,
    frame_type: *mut FRAME_TYPE,
    frame_input: *const EncodeFrameInput,
    frame_flags: u32,
) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let svc: *mut SVC = &raw mut (*cpi).svc;
    let resize_pending_params: *mut ResizePendingParams = &raw mut (*cpi).resize_pending_params;
    let mut target: i32 = 0;
    let layer: i32 =
        (*svc).spatial_layer_id * (*svc).number_temporal_layers + (*svc).temporal_layer_id;
    if (*cpi).oxcf.rc_cfg.max_consec_drop_ms > 0 {
        let framerate: f64 = if (*cpi).framerate > 1 as f64 {
            round((*cpi).framerate)
        } else {
            (*cpi).framerate
        };
        (*rc).max_consec_drop = saturate_cast_double_to_int(ceil(
            (*cpi).oxcf.rc_cfg.max_consec_drop_ms as f64 * framerate / 1000 as f64,
        ));
    }
    if (*(*cpi).ppi).use_svc != 0 {
        av1_update_temporal_layer_framerate(cpi as *mut AV1_COMP);
        av1_restore_layer_context(cpi as *mut AV1_COMP);
    }
    (*(*cpi).ppi).rtc_ref.bias_recovery_frame = set_flag_rps_bias_recovery_frame(cpi);
    if set_key_frame(cpi, frame_flags) != 0 {
        *frame_type = KEY_FRAME as i32 as FRAME_TYPE;
        (*p_rc).this_key_frame_forced =
            ((*cm).current_frame.frame_number != 0 as u32 && (*rc).frames_to_key == 0) as i32;
        (*rc).frames_to_key = (*cpi).oxcf.kf_cfg.key_freq_max;
        (*p_rc).kf_boost = DEFAULT_KF_BOOST_RT;
        (*gf_group).update_type[(*cpi).gf_frame_index as usize] =
            KF_UPDATE as i32 as FRAME_UPDATE_TYPE;
        (*gf_group).frame_type[(*cpi).gf_frame_index as usize] = KEY_FRAME as i32 as FRAME_TYPE;
        (*gf_group).refbuf_state[(*cpi).gf_frame_index as usize] =
            REFBUF_RESET as i32 as REFBUF_STATE;
        if (*(*cpi).ppi).use_svc != 0 {
            if (*cm).current_frame.frame_number > 0 as u32 {
                av1_svc_reset_temporal_layers(cpi as *mut AV1_COMP, 1);
            }
            (*((*svc).layer_context).offset(layer as isize)).is_key_frame = 1;
        }
        (*rc).frame_number_encoded = 0 as u32;
        (*(*cpi).ppi).rtc_ref.non_reference_frame = 0;
        (*rc).static_since_last_scene_change = 0;
    } else {
        *frame_type = INTER_FRAME as i32 as FRAME_TYPE;
        (*gf_group).update_type[(*cpi).gf_frame_index as usize] =
            LF_UPDATE as i32 as FRAME_UPDATE_TYPE;
        (*gf_group).frame_type[(*cpi).gf_frame_index as usize] = INTER_FRAME as i32 as FRAME_TYPE;
        (*gf_group).refbuf_state[(*cpi).gf_frame_index as usize] =
            REFBUF_UPDATE as i32 as REFBUF_STATE;
        if (*(*cpi).ppi).use_svc != 0 {
            let lc: *mut LAYER_CONTEXT =
                &raw mut *((*svc).layer_context).offset(layer as isize) as *mut LAYER_CONTEXT;
            (*lc).is_key_frame = if (*svc).spatial_layer_id == 0 {
                0
            } else {
                (*((*svc).layer_context).offset((*svc).temporal_layer_id as isize)).is_key_frame
            };
        }
        if (*(*cpi).ppi).rtc_ref.set_ref_frame_config != 0 {
            let mut no_references_set: i32 = 1;
            let mut i: i32 = 0;
            while i < INTER_REFS_PER_FRAME as i32 {
                if (*(*cpi).ppi).rtc_ref.reference[i as usize] != 0 {
                    no_references_set = 0;
                    break;
                } else {
                    i += 1;
                }
            }
            if no_references_set != 0 {
                *frame_type = INTRA_ONLY_FRAME as i32 as FRAME_TYPE;
            }
        }
    }
    if (*cpi).active_map.enabled != 0 && (*cpi).rc.percent_blocks_inactive == 100 {
        (*rc).frame_source_sad = 0 as u64;
        (*rc).avg_source_sad = (3 as u64)
            .wrapping_mul((*rc).avg_source_sad)
            .wrapping_add((*rc).frame_source_sad)
            >> 2;
        (*rc).percent_blocks_with_motion = 0;
        (*rc).high_source_sad = 0;
    } else if (*cpi).sf.rt_sf.check_scene_detection != 0 && (*svc).spatial_layer_id == 0 {
        if (*rc).prev_coded_width == (*cm).width && (*rc).prev_coded_height == (*cm).height {
            av1_rc_scene_detection_onepass_rt(cpi, frame_input);
        } else {
            aom_free((*cpi).src_sad_blk_64x64 as *mut core::ffi::c_void);
            (*cpi).src_sad_blk_64x64 = 0 as *mut u64;
            (*cpi).src_sad_blk_alloc_size = 0;
        }
    }
    if (*cpi).sf.rt_sf.rc_compute_spatial_var_sc_kf != 0
        && (*frame_type as i32 == KEY_FRAME as i32 || (*rc).high_source_sad != 0)
        && (*svc).spatial_layer_id == 0
        && (*(*cm).seq_params).use_highbitdepth == 0
        && (*cpi).oxcf.rc_cfg.max_intra_bitrate_pct > 0 as u32
    {
        rc_spatial_act_onepass_rt(
            cpi,
            (*(*frame_input).source)
                .c2rust_unnamed_4
                .c2rust_unnamed
                .y_buffer,
            (*(*frame_input).source)
                .c2rust_unnamed_3
                .c2rust_unnamed
                .y_stride,
        );
    }
    if (*cpi).oxcf.resize_cfg.resize_mode as i32 == RESIZE_DYNAMIC as i32 {
        if (*svc).number_spatial_layers == 1 && (*svc).temporal_layer_id == 0 {
            dynamic_resize_one_pass_cbr(cpi, 1);
        }
        if (*rc).resize_state as u32 == THREE_QUARTER as i32 as u32 {
            (*resize_pending_params).width = 3 + (*cpi).oxcf.frm_dim_cfg.width * 3 >> 2;
            (*resize_pending_params).height = 3 + (*cpi).oxcf.frm_dim_cfg.height * 3 >> 2;
        } else if (*rc).resize_state as u32 == ONE_HALF as i32 as u32 {
            (*resize_pending_params).width = 1 + (*cpi).oxcf.frm_dim_cfg.width >> 1;
            (*resize_pending_params).height = 1 + (*cpi).oxcf.frm_dim_cfg.height >> 1;
        } else {
            (*resize_pending_params).width = (*cpi).oxcf.frm_dim_cfg.width;
            (*resize_pending_params).height = (*cpi).oxcf.frm_dim_cfg.height;
        }
    } else if is_frame_resize_pending(cpi) != 0 {
        resize_reset_rc(
            cpi,
            (*resize_pending_params).width,
            (*resize_pending_params).height,
            (*cm).width,
            (*cm).height,
        );
    }
    if (*rc).rtc_external_ratectrl == 0 {
        set_gf_interval_update_onepass_rt(cpi, *frame_type);
    }
    if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CBR as i32 as u32 {
        if *frame_type as i32 == KEY_FRAME as i32 || *frame_type as i32 == INTRA_ONLY_FRAME as i32 {
            target = av1_calc_iframe_target_size_one_pass_cbr(cpi);
        } else {
            target = av1_calc_pframe_target_size_one_pass_cbr(
                cpi,
                (*gf_group).update_type[(*cpi).gf_frame_index as usize],
            );
        }
    } else if *frame_type as i32 == KEY_FRAME as i32
        || *frame_type as i32 == INTRA_ONLY_FRAME as i32
    {
        target = av1_calc_iframe_target_size_one_pass_vbr(cpi);
    } else {
        target = av1_calc_pframe_target_size_one_pass_vbr(
            cpi,
            (*gf_group).update_type[(*cpi).gf_frame_index as usize],
        );
    }
    if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_Q as i32 as u32 {
        (*rc).active_worst_quality = (*cpi).oxcf.rc_cfg.cq_level;
    }
    av1_rc_set_frame_target(cpi, target, (*cm).width, (*cm).height);
    (*rc).base_frame_target = target;
    (*cm).current_frame.frame_type = *frame_type;
    if (*(*cpi).ppi).use_svc != 0
        && (*svc).use_flexible_mode == 0
        && (*svc).ksvc_fixed_mode != 0
        && (*svc).number_spatial_layers > 1
        && (*((*svc).layer_context).offset(layer as isize)).is_key_frame == 0
    {
        let ext_flags: *mut ExternalFlags = &raw mut (*cpi).ext_flags;
        (*ext_flags).ref_frame_flags ^= AOM_GOLD_FLAG as i32;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_encodedframe_overshoot_cbr"
)]
pub unsafe extern "C-unwind" fn av1_encodedframe_overshoot_cbr(
    cpi: *mut AV1_COMP,
    q: *mut i32,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let mut rate_correction_factor: f64 =
        (*(*cpi).ppi).p_rc.rate_correction_factors[INTER_NORMAL as i32 as usize];
    let target_size: i32 = (*cpi).rc.avg_frame_bandwidth;
    let mut new_correction_factor: f64 = 0.;
    let mut target_bits_per_mb: i32 = 0;
    let mut q2: f64 = 0.;
    let mut enumerator: i32 = 0;
    let mut inter_layer_pred_on: i32 = 0;
    let is_screen_content: i32 =
        ((*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32) as i32;
    (*(*cpi).cyclic_refresh).counter_encode_maxq_scene_change = 0;
    if (*cpi).svc.spatial_layer_id > 0 {
        inter_layer_pred_on = ((*cpi).ref_frame_flags
            & av1_ref_frame_flag_list[LAST_FRAME as i32 as usize] as i32
            != 0
            && av1_check_ref_is_low_spatial_res_super_frame(cpi as *mut AV1_COMP, LAST_FRAME as i32)
                as i32
                != 0
            || (*cpi).ref_frame_flags
                & av1_ref_frame_flag_list[GOLDEN_FRAME as i32 as usize] as i32
                != 0
                && av1_check_ref_is_low_spatial_res_super_frame(
                    cpi as *mut AV1_COMP,
                    GOLDEN_FRAME as i32,
                ) as i32
                    != 0
            || (*cpi).ref_frame_flags
                & av1_ref_frame_flag_list[ALTREF_FRAME as i32 as usize] as i32
                != 0
                && av1_check_ref_is_low_spatial_res_super_frame(
                    cpi as *mut AV1_COMP,
                    ALTREF_FRAME as i32,
                ) as i32
                    != 0) as i32;
    }
    if (*cpi).svc.spatial_layer_id > 0 && inter_layer_pred_on != 0 {
        *q = (*cpi).rc.worst_quality + *q >> 1;
    } else if (*cpi).sf.rt_sf.rc_compute_spatial_var_sc_kf != 0 {
        if (*cpi).rc.frame_spatial_variance < 100 as u64 {
            *q = (*cpi).rc.worst_quality + *q >> 1;
        } else if (*cpi).rc.frame_spatial_variance < 400 as u64
            || (*cpi).rc.frame_source_sad < 80000 as u64
                && (*cpi).rc.frame_spatial_variance < 1000 as u64
        {
            *q = 3 * (*cpi).rc.worst_quality + *q >> 2;
        } else {
            *q = (*cpi).rc.worst_quality;
        }
    } else {
        let sad_thr: u64 = (64 * 64 * 32) as u64;
        if (*cm).width * (*cm).height >= 1280 * 720
            && (*p_rc).buffer_level > (*p_rc).optimal_buffer_level >> 1
            && (*cpi).rc.avg_source_sad < sad_thr
        {
            *q = *q + (*cpi).rc.worst_quality >> 1;
        } else {
            *q = 3 * (*cpi).rc.worst_quality + *q >> 2;
        }
        if is_screen_content != 0 {
            *q = (*cpi).rc.worst_quality;
        }
    }
    (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] = *q;
    (*p_rc).buffer_level = (*p_rc).optimal_buffer_level;
    (*p_rc).bits_off_target = (*p_rc).optimal_buffer_level;
    (*cpi).rc.rc_1_frame = 0;
    (*cpi).rc.rc_2_frame = 0;
    target_bits_per_mb =
        ((target_size as u64) << BPER_MB_NORMBITS).wrapping_div((*cm).mi_params.MBs as u64) as i32;
    q2 = av1_convert_qindex_to_q(*q, (*(*cm).seq_params).bit_depth);
    enumerator = get_bpmb_enumerator(INTER_NORMAL as i32 as FRAME_TYPE, is_screen_content);
    new_correction_factor = target_bits_per_mb as f64 * q2 / enumerator as f64;
    if new_correction_factor > rate_correction_factor {
        rate_correction_factor = (new_correction_factor + rate_correction_factor) / 2.0f64;
        if rate_correction_factor > MAX_BPB_FACTOR as f64 {
            rate_correction_factor = MAX_BPB_FACTOR as f64;
        }
        (*(*cpi).ppi).p_rc.rate_correction_factors[INTER_NORMAL as i32 as usize] =
            rate_correction_factor;
    }
    if (*cpi).svc.number_temporal_layers > 1
        && ((*cpi).svc.spatial_layer_id == 0 || inter_layer_pred_on == 0)
    {
        let svc: *mut SVC = &raw mut (*cpi).svc;
        let mut tl: i32 = 0;
        while tl < (*svc).number_temporal_layers {
            let sl: i32 = (*svc).spatial_layer_id;
            let layer: i32 = sl * (*svc).number_temporal_layers + tl;
            let lc: *mut LAYER_CONTEXT =
                &raw mut *((*svc).layer_context).offset(layer as isize) as *mut LAYER_CONTEXT;
            let lrc: *mut RATE_CONTROL = &raw mut (*lc).rc;
            let lp_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*lc).p_rc;
            (*lp_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] = *q;
            (*lp_rc).buffer_level = (*lp_rc).optimal_buffer_level;
            (*lp_rc).bits_off_target = (*lp_rc).optimal_buffer_level;
            (*lrc).rc_1_frame = 0;
            (*lrc).rc_2_frame = 0;
            (*lp_rc).rate_correction_factors[INTER_NORMAL as i32 as usize] = rate_correction_factor;
            tl += 1;
        }
    }
    return 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_postencode_drop_cbr"
)]
pub unsafe extern "C-unwind" fn av1_postencode_drop_cbr(
    cpi: *mut AV1_COMP,
    size: *mut usize,
) -> i32 {
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let frame_size: usize = *size << 3;
    let new_buffer_level: i64 =
        (*p_rc).buffer_level + (*cpi).rc.avg_frame_bandwidth as i64 - frame_size as i64;
    let qp_thresh: i32 = 3 * ((*cpi).rc.worst_quality >> 2);
    let buffer_thresh: i64 = (*p_rc).optimal_buffer_level >> 2;
    if (*cpi).rc.high_source_sad == 0
        && new_buffer_level < buffer_thresh
        && frame_size > (8 as u32).wrapping_mul((*cpi).rc.avg_frame_bandwidth as u32) as usize
        && (*cpi).common.quant_params.base_qindex < qp_thresh
    {
        *size = 0 as usize;
        (*cpi).is_dropped_frame = 1 != 0;
        restore_all_coding_context(cpi);
        av1_rc_postencode_update_drop_frame(cpi);
        (*cpi).rc.force_max_q = 1;
        (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] = (*cpi).rc.worst_quality;
        (*p_rc).buffer_level = (*p_rc).optimal_buffer_level;
        (*p_rc).bits_off_target = (*p_rc).optimal_buffer_level;
        (*cpi).rc.rc_1_frame = 0;
        (*cpi).rc.rc_2_frame = 0;
        if (*cpi).svc.number_spatial_layers > 1 || (*cpi).svc.number_temporal_layers > 1 {
            let svc: *mut SVC = &raw mut (*cpi).svc;
            let mut sl: i32 = 0;
            while sl < (*svc).number_spatial_layers {
                let mut tl: i32 = 0;
                while tl < (*svc).number_temporal_layers {
                    let layer: i32 = sl * (*svc).number_temporal_layers + tl;
                    let lc: *mut LAYER_CONTEXT = &raw mut *((*svc).layer_context)
                        .offset(layer as isize)
                        as *mut LAYER_CONTEXT;
                    let lrc: *mut RATE_CONTROL = &raw mut (*lc).rc;
                    let lp_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*lc).p_rc;
                    (*lrc).force_max_q = 1;
                    (*lp_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] =
                        (*cpi).rc.worst_quality;
                    (*lp_rc).buffer_level = (*lp_rc).optimal_buffer_level;
                    (*lp_rc).bits_off_target = (*lp_rc).optimal_buffer_level;
                    (*lrc).rc_1_frame = 0;
                    (*lrc).rc_2_frame = 0;
                    tl += 1;
                }
                sl += 1;
            }
        }
        return 1;
    }
    return 0;
}
