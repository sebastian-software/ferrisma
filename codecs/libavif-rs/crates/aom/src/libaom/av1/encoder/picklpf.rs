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

// Ported from upstream/aom/av1/encoder/picklpf.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::psnr::aom_get_sse_plane;
use crate::aom_scale::generic::yv12config::aom_realloc_frame_buffer;
use crate::aom_scale::generic::yv12extend::{
    aom_yv12_copy_u_c, aom_yv12_copy_v_c, aom_yv12_copy_y_c,
};
use crate::av1::common::quant_common::av1_ac_quant_QTX;
use crate::av1::common::thread_common::av1_loop_filter_frame_mt;
use crate::av1::encoder::aq_cyclicrefresh::av1_cyclic_refresh_disable_lf_cdef;
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::memset;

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
unsafe extern "C-unwind" fn is_stat_consumption_stage_twopass(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).oxcf.pass as u32 >= AOM_RC_SECOND_PASS as i32 as u32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_inter_tx_size_search_level_one(
    tx_sf: *const TX_SPEED_FEATURES,
) -> i32 {
    return ((*tx_sf).inter_tx_size_search_init_depth_rect >= 1
        && (*tx_sf).inter_tx_size_search_init_depth_sqr >= 1) as i32;
}
unsafe extern "C-unwind" fn yv12_copy_plane(
    src_bc: *const YV12_BUFFER_CONFIG,
    dst_bc: *mut YV12_BUFFER_CONFIG,
    plane: i32,
) {
    match plane {
        0 => {
            aom_yv12_copy_y_c(
                src_bc as *const yv12_buffer_config,
                dst_bc as *mut yv12_buffer_config,
                0,
            );
        }
        1 => {
            aom_yv12_copy_u_c(
                src_bc as *const yv12_buffer_config,
                dst_bc as *mut yv12_buffer_config,
                0,
            );
        }
        2 => {
            aom_yv12_copy_v_c(
                src_bc as *const yv12_buffer_config,
                dst_bc as *mut yv12_buffer_config,
                0,
            );
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(plane >= 0 && plane <= 2) {
                crate::platform::ferrisma_assert_fail(
                    b"plane >= 0 && plane <= 2\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/picklpf.c\0" as *const u8
                        as *const core::ffi::c_char,
                    49 as u32,
                    (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                        *b"yv12_copy_plane\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    };
}
unsafe extern "C-unwind" fn get_max_filter_level(cpi: *const AV1_COMP) -> i32 {
    if is_stat_consumption_stage_twopass(cpi) != 0 {
        return if (*(*cpi).ppi).twopass.section_intra_rating > 8 as u32 {
            MAX_LOOP_FILTER * 3 / 4
        } else {
            MAX_LOOP_FILTER
        };
    } else {
        return MAX_LOOP_FILTER;
    };
}
unsafe extern "C-unwind" fn try_filter_frame(
    sd: *const YV12_BUFFER_CONFIG,
    cpi: *mut AV1_COMP,
    filt_level: i32,
    partial_frame: i32,
    plane: i32,
    dir: i32,
) -> i64 {
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let num_workers: i32 = (*mt_info).num_mod_workers[MOD_LPF as i32 as usize];
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mut filt_err: i64 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !(plane >= 0 && plane <= 2) {
        crate::platform::ferrisma_assert_fail(
            b"plane >= 0 && plane <= 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/picklpf.c\0" as *const u8 as *const core::ffi::c_char,
            70 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"try_filter_frame\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut filter_level: [i32; 2] = [filt_level, filt_level];
    if plane == 0 && dir == 0 {
        filter_level[1] = (*cm).lf.filter_level[1];
    }
    if plane == 0 && dir == 1 {
        filter_level[0] = (*cm).lf.filter_level[0];
    }
    match plane {
        0 => {
            (*cm).lf.filter_level[0] = filter_level[0];
            (*cm).lf.filter_level[1] = filter_level[1];
        }
        1 => {
            (*cm).lf.filter_level_u = filter_level[0];
        }
        2 => {
            (*cm).lf.filter_level_v = filter_level[0];
        }
        _ => {}
    }
    let lpf_opt_level: i32 = is_inter_tx_size_search_level_one(&raw mut (*cpi).sf.tx_sf);
    av1_loop_filter_frame_mt(
        &raw mut (*(*cm).cur_frame).buf,
        cm as *mut AV1Common,
        &raw mut (*cpi).td.mb.e_mbd,
        plane,
        plane + 1,
        partial_frame,
        (*mt_info).workers,
        num_workers,
        &raw mut (*mt_info).lf_row_sync,
        lpf_opt_level,
    );
    filt_err = aom_get_sse_plane(
        sd,
        &raw mut (*(*cm).cur_frame).buf,
        plane,
        (*(*cm).seq_params).use_highbitdepth as i32,
    );
    yv12_copy_plane(
        &raw mut (*cpi).last_frame_uf,
        &raw mut (*(*cm).cur_frame).buf,
        plane,
    );
    return filt_err;
}
unsafe extern "C-unwind" fn search_filter_level(
    sd: *const YV12_BUFFER_CONFIG,
    cpi: *mut AV1_COMP,
    partial_frame: i32,
    last_frame_filter_level: *const i32,
    plane: i32,
    dir: i32,
    best_filter_sse: *mut i64,
) -> i32 {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let min_filter_level: i32 = 0;
    let max_filter_level: i32 = get_max_filter_level(cpi) as i32;
    let mut filt_direction: i32 = 0;
    let mut best_err: i64 = 0;
    let mut filt_best: i32 = 0;
    let mut lvl: i32 = 0;
    match plane {
        0 => match dir {
            2 => {
                lvl = *last_frame_filter_level.offset(0) + *last_frame_filter_level.offset(1) + 1
                    >> 1;
            }
            0 | 1 => {
                lvl = *last_frame_filter_level.offset(dir as isize);
            }
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && !(dir >= 0 && dir <= 2) {
                    crate::platform::ferrisma_assert_fail(
                        b"dir >= 0 && dir <= 2\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/picklpf.c\0" as *const u8
                            as *const core::ffi::c_char,
                        125 as u32,
                        (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                            *b"search_filter_level\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                return 0;
            }
        },
        1 => {
            lvl = *last_frame_filter_level.offset(2);
        }
        2 => {
            lvl = *last_frame_filter_level.offset(3);
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(plane >= 0 && plane <= 2) {
                crate::platform::ferrisma_assert_fail(
                    b"plane >= 0 && plane <= 2\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/picklpf.c\0" as *const u8
                        as *const core::ffi::c_char,
                    130 as u32,
                    (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                        *b"search_filter_level\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return 0;
        }
    }
    let mut filt_mid: i32 = clamp(lvl, min_filter_level, max_filter_level);
    let mut filter_step: i32 = if filt_mid < 16 { 4 } else { filt_mid / 4 };
    let mut ss_err: [i64; 64] = [0; 64];
    let use_coarse_search: i32 = (*cpi).sf.lpf_sf.use_coarse_filter_level_search;
    if cfg!(debug_assertions) as i32 != 0 && !(use_coarse_search <= 1) {
        crate::platform::ferrisma_assert_fail(
            b"use_coarse_search <= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/picklpf.c\0" as *const u8 as *const core::ffi::c_char,
            138 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"search_filter_level\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    static min_filter_step_lookup: [i32; 2] = [0, 2];
    let min_filter_step_thesh: i32 = min_filter_step_lookup[use_coarse_search as usize];
    memset(
        ss_err.as_mut_ptr() as *mut core::ffi::c_void,
        0xff,
        ::core::mem::size_of::<[i64; 64]>() as usize,
    );
    yv12_copy_plane(
        &raw mut (*(*cm).cur_frame).buf,
        &raw mut (*cpi).last_frame_uf,
        plane,
    );
    best_err = try_filter_frame(sd, cpi, filt_mid, partial_frame, plane, dir);
    filt_best = filt_mid;
    ss_err[filt_mid as usize] = best_err;
    while filter_step > min_filter_step_thesh {
        let filt_high: i32 = if filt_mid + filter_step < max_filter_level {
            filt_mid + filter_step
        } else {
            max_filter_level
        };
        let filt_low: i32 = if filt_mid - filter_step > min_filter_level {
            filt_mid - filter_step
        } else {
            min_filter_level
        };
        let mut bias: i64 = (best_err >> 15 - filt_mid / 8) * filter_step as i64;
        if is_stat_consumption_stage_twopass(cpi) != 0
            && (*(*cpi).ppi).twopass.section_intra_rating < 20 as u32
        {
            bias = bias * (*(*cpi).ppi).twopass.section_intra_rating as i64 / 20 as i64;
        }
        if (*cm).features.tx_mode as i32 != ONLY_4X4 as i32 {
            bias >>= 1;
        }
        if filt_direction <= 0 && filt_low != filt_mid {
            if ss_err[filt_low as usize] < 0 as i64 {
                ss_err[filt_low as usize] =
                    try_filter_frame(sd, cpi, filt_low, partial_frame, plane, dir);
            }
            if ss_err[filt_low as usize] < best_err + bias {
                if ss_err[filt_low as usize] < best_err {
                    best_err = ss_err[filt_low as usize];
                }
                filt_best = filt_low;
            }
        }
        if filt_direction >= 0 && filt_high != filt_mid {
            if ss_err[filt_high as usize] < 0 as i64 {
                ss_err[filt_high as usize] =
                    try_filter_frame(sd, cpi, filt_high, partial_frame, plane, dir);
            }
            if ss_err[filt_high as usize] < best_err - bias {
                best_err = ss_err[filt_high as usize];
                filt_best = filt_high;
            }
        }
        if filt_best == filt_mid {
            filter_step /= 2;
            filt_direction = 0;
        } else {
            filt_direction = if filt_best < filt_mid { -1 } else { 1 };
            filt_mid = filt_best;
        }
    }
    *best_filter_sse = ss_err[filt_best as usize];
    return filt_best;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_pick_filter_level")]
pub unsafe extern "C-unwind" fn av1_pick_filter_level(
    sd: *const YV12_BUFFER_CONFIG,
    cpi: *mut AV1_COMP,
    method: LPF_PICK_METHOD,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let lf: *mut loopfilter = &raw mut (*cm).lf;
    let mut disable_filter_rt_screen: i32 = 0;
    if (*cpi).oxcf.mode as i32 == ALLINTRA as i32
        || (*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_IQ as i32 as u32
        || (*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_SSIMULACRA2 as i32 as u32
    {
        (*lf).sharpness_level = (*cpi).oxcf.algo_cfg.sharpness;
    } else {
        (*lf).sharpness_level = 0;
    }
    if (*cpi).oxcf.algo_cfg.enable_adaptive_sharpness {
        let mut max_lf_sharpness: i32 = 0;
        if (*cm).quant_params.base_qindex <= 112 {
            max_lf_sharpness = 7;
        } else if (*cm).quant_params.base_qindex <= 160 {
            max_lf_sharpness = 1;
        } else {
            max_lf_sharpness = 0;
        }
        (*lf).sharpness_level = if (*lf).sharpness_level < max_lf_sharpness {
            (*lf).sharpness_level
        } else {
            max_lf_sharpness
        };
    }
    if (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32
        && (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
        && (*cpi).sf.rt_sf.skip_lf_screen != 0
    {
        disable_filter_rt_screen = av1_cyclic_refresh_disable_lf_cdef(cpi as *mut AV1_COMP);
    }
    if disable_filter_rt_screen != 0
        || (*cpi).oxcf.algo_cfg.loopfilter_control as u32 == LOOPFILTER_NONE as i32 as u32
        || (*cpi).oxcf.algo_cfg.loopfilter_control as u32 == LOOPFILTER_REFERENCE as i32 as u32
            && (*(*cpi).ppi).rtc_ref.non_reference_frame != 0
    {
        (*lf).filter_level[0] = 0;
        (*lf).filter_level[1] = 0;
        return;
    }
    if method as i32 == LPF_PICK_MINIMAL_LPF as i32 {
        (*lf).filter_level[0] = 0;
        (*lf).filter_level[1] = 0;
    } else if method as i32 >= LPF_PICK_FROM_Q as i32 {
        let min_filter_level: i32 = 0;
        let max_filter_level: i32 = get_max_filter_level(cpi) as i32;
        let q: i32 =
            av1_ac_quant_QTX((*cm).quant_params.base_qindex, 0, (*seq_params).bit_depth) as i32;
        let strength_boost_q_treshold: i32 = 0;
        let mut inter_frame_multiplier: i32 = if q > strength_boost_q_treshold
            || (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0
                && (*cpi).common.width * (*cpi).common.height > 352 * 288
        {
            12034
        } else {
            6017
        };
        if (*cpi).svc.number_temporal_layers > 1
            && (*cpi).svc.temporal_layer_id == 0
            && (*cpi).common.width * (*cpi).common.height <= 352 * 288
            && (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0
        {
            if (*cpi).rc.frame_source_sad > 100000 as u64 {
                inter_frame_multiplier = inter_frame_multiplier << 1;
            } else if (*cpi).rc.frame_source_sad > 50000 as u64 {
                inter_frame_multiplier = 3 * (inter_frame_multiplier >> 1);
            }
        } else if (*cpi).sf.rt_sf.use_fast_fixed_part != 0 {
            inter_frame_multiplier = inter_frame_multiplier << 1;
        }
        let mut filt_guess: i32 = 0;
        match (*seq_params).bit_depth as u32 {
            8 => {
                filt_guess = if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32 {
                    q * 17563 - 421574 + (1 << 18 >> 1) >> 18
                } else {
                    q * inter_frame_multiplier + 650707 + (1 << 18 >> 1) >> 18
                };
            }
            10 => {
                filt_guess = q * 20723 + 4060632 + (1 << 20 >> 1) >> 20;
            }
            12 => {
                filt_guess = q * 20723 + 16242526 + (1 << 22 >> 1) >> 22;
            }
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10 \" \"or AOM_BITS_12\"\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/picklpf.c\0" as *const u8
                            as *const core::ffi::c_char,
                        320 as u32,
                        (::core::mem::transmute::<
                            [u8; 22],
                            [core::ffi::c_char; 22],
                        >(*b"av1_pick_filter_level\0"))
                            .as_ptr(),
                    );
                } else {
                };
                return;
            }
        }
        if (*seq_params).bit_depth as u32 != AOM_BITS_8 as i32 as u32
            && (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        {
            filt_guess -= 4;
        }
        (*lf).filter_level[0] = clamp(filt_guess, min_filter_level, max_filter_level);
        (*lf).filter_level[1] = clamp(filt_guess, min_filter_level, max_filter_level);
        (*lf).filter_level_u = clamp(filt_guess, min_filter_level, max_filter_level);
        (*lf).filter_level_v = clamp(filt_guess, min_filter_level, max_filter_level);
        if (*cpi).oxcf.algo_cfg.loopfilter_control as u32 == LOOPFILTER_SELECTIVELY as i32 as u32
            && frame_is_intra_only(cm) == 0
            && (*cpi).rc.high_source_sad == 0
        {
            if (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32 {
                (*lf).filter_level[0] = 0;
                (*lf).filter_level[1] = 0;
            } else {
                let num4x4: i32 = ((*cm).width >> 2) * ((*cm).height >> 2);
                let newmv_thresh: i32 = 7;
                let distance_since_key_thresh: i32 = 5;
                if (*cpi).td.rd_counts.newmv_or_intra_blocks * 100 / num4x4 < newmv_thresh
                    && (*cpi).rc.frames_since_key > distance_since_key_thresh
                {
                    (*lf).filter_level[0] = 0;
                    (*lf).filter_level[1] = 0;
                }
            }
        }
    } else {
        let mut last_frame_filter_level: [i32; 4] = [0; 4];
        if frame_is_intra_only(cm) == 0 {
            last_frame_filter_level[0] = (*(*cpi).ppi).filter_level[0];
            last_frame_filter_level[1] = (*(*cpi).ppi).filter_level[1];
            last_frame_filter_level[2] = (*(*cpi).ppi).filter_level_u;
            last_frame_filter_level[3] = (*(*cpi).ppi).filter_level_v;
        }
        if aom_realloc_frame_buffer(
            &raw mut (*cpi).last_frame_uf,
            (*cm).width,
            (*cm).height,
            (*seq_params).subsampling_x,
            (*seq_params).subsampling_y,
            (*seq_params).use_highbitdepth as i32,
            (*cpi).oxcf.border_in_pixels,
            (*cm).features.byte_alignment,
            0 as *mut aom_codec_frame_buffer_t,
            None,
            core::ptr::null_mut::<core::ffi::c_void>(),
            0 != 0,
            0,
        ) != 0
        {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate last frame buffer\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        let mut zero_filter_sse: [i64; 3] = [0 as i64, 0, 0];
        let mut best_filter_sse: [i64; 3] = [0 as i64, 0, 0];
        if (*cpi).sf.lpf_sf.skip_loop_filter_using_filt_error >= 1 {
            let mut plane: i32 = 0;
            while plane < num_planes {
                zero_filter_sse[plane as usize] = aom_get_sse_plane(
                    sd,
                    &raw mut (*(*cm).cur_frame).buf,
                    plane,
                    (*(*cm).seq_params).use_highbitdepth as i32,
                );
                plane += 1;
            }
        }
        (*lf).filter_level[1] = search_filter_level(
            sd,
            cpi,
            (method as i32 == LPF_PICK_FROM_SUBIMAGE as i32) as i32,
            last_frame_filter_level.as_mut_ptr(),
            0,
            2,
            &raw mut *best_filter_sse.as_mut_ptr().offset(0),
        );
        (*lf).filter_level[0] = (*lf).filter_level[1];
        if method as i32 != LPF_PICK_FROM_FULL_IMAGE_NON_DUAL as i32 {
            (*lf).filter_level[0] = search_filter_level(
                sd,
                cpi,
                (method as i32 == LPF_PICK_FROM_SUBIMAGE as i32) as i32,
                last_frame_filter_level.as_mut_ptr(),
                0,
                0,
                &raw mut *best_filter_sse.as_mut_ptr().offset(0),
            );
            (*lf).filter_level[1] = search_filter_level(
                sd,
                cpi,
                (method as i32 == LPF_PICK_FROM_SUBIMAGE as i32) as i32,
                last_frame_filter_level.as_mut_ptr(),
                0,
                1,
                &raw mut *best_filter_sse.as_mut_ptr().offset(0),
            );
        }
        if num_planes > 1 {
            (*lf).filter_level_u = search_filter_level(
                sd,
                cpi,
                (method as i32 == LPF_PICK_FROM_SUBIMAGE as i32) as i32,
                last_frame_filter_level.as_mut_ptr(),
                1,
                0,
                &raw mut *best_filter_sse.as_mut_ptr().offset(1),
            );
            (*lf).filter_level_v = search_filter_level(
                sd,
                cpi,
                (method as i32 == LPF_PICK_FROM_SUBIMAGE as i32) as i32,
                last_frame_filter_level.as_mut_ptr(),
                2,
                0,
                &raw mut *best_filter_sse.as_mut_ptr().offset(2),
            );
        }
        (*lf).backup_filter_level[0] = (*lf).filter_level[0];
        (*lf).backup_filter_level[1] = (*lf).filter_level[1];
        (*lf).backup_filter_level_u = (*lf).filter_level_u;
        (*lf).backup_filter_level_v = (*lf).filter_level_v;
        if (*cpi).sf.lpf_sf.adaptive_luma_loop_filter_skip >= 1 {
            let mut min_ref_filter_level: [i32; 2] = [MAX_LOOP_FILTER, MAX_LOOP_FILTER];
            let mut ref_0: i32 = LAST_FRAME as i32;
            while ref_0 <= ALTREF_FRAME as i32 {
                let buf: *const RefCntBuffer = get_ref_frame_buf(cm, ref_0 as MV_REFERENCE_FRAME);
                if !buf.is_null() {
                    if (*buf).filter_level[0] != -1 {
                        min_ref_filter_level[0] =
                            if min_ref_filter_level[0] < (*buf).filter_level[0] {
                                min_ref_filter_level[0]
                            } else {
                                (*buf).filter_level[0]
                            };
                    }
                    if (*buf).filter_level[1] != -1 {
                        min_ref_filter_level[1] =
                            if min_ref_filter_level[1] < (*buf).filter_level[1] {
                                min_ref_filter_level[1]
                            } else {
                                (*buf).filter_level[1]
                            };
                    }
                }
                ref_0 += 1;
            }
            let pyramid_level: u32 = (*cm).current_frame.pyramid_level;
            if pyramid_level > 1 as u32 {
                let mut filter_threshold: i32 = 0;
                if pyramid_level >= 4 as u32 {
                    filter_threshold = 16;
                } else {
                    filter_threshold = 8;
                }
                let reset_filter_level_y: bool = (*lf).filter_level[0] < filter_threshold
                    && (*lf).filter_level[1] < filter_threshold
                    && (*lf).filter_level_u < filter_threshold
                    && (*lf).filter_level_v < filter_threshold
                    && min_ref_filter_level[0] == 0
                    && min_ref_filter_level[1] == 0;
                if reset_filter_level_y {
                    (*lf).filter_level[0] = 0;
                    (*lf).filter_level[1] = 0;
                }
            }
        }
        if (*lf).filter_level[0] != 0
            && (*lf).filter_level[1] != 0
            && (*cpi).sf.lpf_sf.skip_loop_filter_using_filt_error >= 1
        {
            let pct_improvement_thresh: f64 = 2.0f64;
            let mut reset_filter_level_y_0: bool = 1 != 0;
            let mut plane_0: i32 = 0;
            while plane_0 < num_planes {
                let pct_improvement_sse: f64 =
                    (zero_filter_sse[plane_0 as usize] - best_filter_sse[plane_0 as usize]) as f64
                        * 100.0f64
                        / zero_filter_sse[plane_0 as usize] as f64;
                reset_filter_level_y_0 = (reset_filter_level_y_0 as i32
                    & (pct_improvement_sse < pct_improvement_thresh) as i32)
                    != 0;
                plane_0 += 1;
            }
            if reset_filter_level_y_0 {
                (*lf).filter_level[0] = 0;
                (*lf).filter_level[1] = 0;
            }
        }
        (*(*cm).cur_frame).filter_level[0] = (*lf).filter_level[0];
        (*(*cm).cur_frame).filter_level[1] = (*lf).filter_level[1];
    };
}
