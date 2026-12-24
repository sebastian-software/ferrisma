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

// Ported from upstream/aom/av1/encoder/superres_scale.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_scale::generic::yv12config::aom_realloc_frame_buffer;
use crate::av1::common::av1_rtcd::av1_fwd_txfm2d_16x4;
use crate::av1::common::resize::{
    av1_calculate_scaled_size, av1_calculate_scaled_superres_size,
    av1_resize_and_extend_frame_nonnormative, av1_superres_upscale,
};
use crate::av1::common::tile_common::av1_is_min_tile_width_satisfied;
use crate::av1::encoder::encoder::av1_set_frame_size;
use crate::av1::encoder::ratectrl::{
    av1_convert_qindex_to_q, av1_rc_pick_q_and_bounds, av1_set_target_rate,
};
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::memset;

#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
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
unsafe extern "C-unwind" fn is_lossless_requested(rc_cfg: *const RateControlCfg) -> i32 {
    return ((*rc_cfg).best_allowed_q == 0 && (*rc_cfg).worst_allowed_q == 0) as i32;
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
unsafe extern "C-unwind" fn av1_resize_scaled(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).superres_upscaled_width != (*cm).render_width
        || (*cm).superres_upscaled_height != (*cm).render_height) as i32;
}
#[inline]
unsafe extern "C-unwind" fn realloc_and_scale_source(
    cpi: *mut AV1_COMP,
    scaled_width: i32,
    scaled_height: i32,
) -> *mut YV12_BUFFER_CONFIG {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    if scaled_width
        == (*(*cpi).unscaled_source)
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width
        && scaled_height
            == (*(*cpi).unscaled_source)
                .c2rust_unnamed_2
                .c2rust_unnamed
                .y_crop_height
    {
        return (*cpi).unscaled_source;
    }
    if aom_realloc_frame_buffer(
        &raw mut (*cpi).scaled_source,
        scaled_width,
        scaled_height,
        (*(*cm).seq_params).subsampling_x,
        (*(*cm).seq_params).subsampling_y,
        (*(*cm).seq_params).use_highbitdepth as i32,
        AOM_BORDER_IN_PIXELS,
        (*cm).features.byte_alignment,
        0 as *mut aom_codec_frame_buffer_t,
        None,
        core::ptr::null_mut::<core::ffi::c_void>(),
        (*cpi).alloc_pyramid,
        0,
    ) != 0
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to reallocate scaled source buffer\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if cfg!(debug_assertions) as i32 != 0
        && !((*cpi)
            .scaled_source
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width
            == scaled_width)
    {
        crate::platform::ferrisma_assert_fail(
            b"cpi->scaled_source.y_crop_width == scaled_width\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            460 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"realloc_and_scale_source\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*cpi)
            .scaled_source
            .c2rust_unnamed_2
            .c2rust_unnamed
            .y_crop_height
            == scaled_height)
    {
        crate::platform::ferrisma_assert_fail(
            b"cpi->scaled_source.y_crop_height == scaled_height\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            461 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"realloc_and_scale_source\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if !av1_resize_and_extend_frame_nonnormative(
        (*cpi).unscaled_source,
        &raw mut (*cpi).scaled_source,
        (*(*cm).seq_params).bit_depth as i32,
        num_planes,
    ) {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to reallocate buffers during resize\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    return &raw mut (*cpi).scaled_source;
}
#[inline]
unsafe extern "C-unwind" fn lcg_next(state: *mut u32) -> u32 {
    *state = (*state as u64)
        .wrapping_mul(1103515245 as u64)
        .wrapping_add(12345 as u64) as u32;
    return *state;
}
#[inline]
unsafe extern "C-unwind" fn lcg_rand16(state: *mut u32) -> u32 {
    return (lcg_next(state))
        .wrapping_div(65536 as u32)
        .wrapping_rem(32768 as u32);
}
unsafe extern "C-unwind" fn analyze_hor_freq(cpi: *const AV1_COMP, energy: *mut f64) {
    let mut freq_energy: [u64; 16] = [0 as u64, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let buf: *const YV12_BUFFER_CONFIG = (*cpi).source;
    let bd: i32 = (*cpi).td.mb.e_mbd.bd;
    let width: i32 = (*buf).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let height: i32 = (*buf).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    let mut coeff: crate::platform::Aligned16<[i32; 64]> = crate::platform::Aligned16([0; 64]);
    let mut n: i32 = 0;
    memset(
        freq_energy.as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[u64; 16]>() as usize,
    );
    if (*buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        let src16: *const i16 = (((*buf).c2rust_unnamed_4.c2rust_unnamed.y_buffer as usize) << 1)
            as *mut u16 as *const i16;
        let mut i: i32 = 0;
        while i < height - 4 {
            let mut j: i32 = 0;
            while j < width - 16 {
                av1_fwd_txfm2d_16x4.expect("non-null function pointer")(
                    src16
                        .offset((i * (*buf).c2rust_unnamed_3.c2rust_unnamed.y_stride) as isize)
                        .offset(j as isize),
                    coeff.0.as_mut_ptr(),
                    (*buf).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                    H_DCT as i32 as TX_TYPE,
                    bd,
                );
                let mut k: i32 = 1;
                while k < 16 {
                    let this_energy: u64 = (coeff.0[k as usize] as i64 * coeff.0[k as usize] as i64
                        + coeff.0[(k + 16) as usize] as i64 * coeff.0[(k + 16) as usize] as i64
                        + coeff.0[(k + 32) as usize] as i64 * coeff.0[(k + 32) as usize] as i64
                        + coeff.0[(k + 48) as usize] as i64 * coeff.0[(k + 48) as usize] as i64)
                        as u64;
                    freq_energy[k as usize] = (freq_energy[k as usize]).wrapping_add(
                        this_energy.wrapping_add((1 << 2 + 2 * (bd - 8) >> 1) as u64)
                            >> 2 + 2 * (bd - 8),
                    );
                    k += 1;
                }
                n += 1;
                j += 16;
            }
            i += 4;
        }
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(bd == 8) {
            crate::platform::ferrisma_assert_fail(
                b"bd == 8\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/superres_scale.c\0" as *const u8
                    as *const core::ffi::c_char,
                46 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"analyze_hor_freq\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let mut src16_0: crate::platform::Aligned16<[i16; 64]> =
            crate::platform::Aligned16([0; 64]);
        let mut i_0: i32 = 0;
        while i_0 < height - 4 {
            let mut j_0: i32 = 0;
            while j_0 < width - 16 {
                let mut ii: i32 = 0;
                while ii < 4 {
                    let mut jj: i32 = 0;
                    while jj < 16 {
                        src16_0.0[(ii * 16 + jj) as usize] =
                            *((*buf).c2rust_unnamed_4.c2rust_unnamed.y_buffer).offset(
                                ((i_0 + ii) * (*buf).c2rust_unnamed_3.c2rust_unnamed.y_stride
                                    + (j_0 + jj)) as isize,
                            ) as i16;
                        jj += 1;
                    }
                    ii += 1;
                }
                av1_fwd_txfm2d_16x4.expect("non-null function pointer")(
                    src16_0.0.as_mut_ptr(),
                    coeff.0.as_mut_ptr(),
                    16,
                    H_DCT as i32 as TX_TYPE,
                    bd,
                );
                let mut k_0: i32 = 1;
                while k_0 < 16 {
                    let this_energy_0: u64 = (coeff.0[k_0 as usize] as i64
                        * coeff.0[k_0 as usize] as i64
                        + coeff.0[(k_0 + 16) as usize] as i64 * coeff.0[(k_0 + 16) as usize] as i64
                        + coeff.0[(k_0 + 32) as usize] as i64 * coeff.0[(k_0 + 32) as usize] as i64
                        + coeff.0[(k_0 + 48) as usize] as i64 * coeff.0[(k_0 + 48) as usize] as i64)
                        as u64;
                    freq_energy[k_0 as usize] = (freq_energy[k_0 as usize])
                        .wrapping_add(this_energy_0.wrapping_add((1 << 2 >> 1) as u64) >> 2);
                    k_0 += 1;
                }
                n += 1;
                j_0 += 16;
            }
            i_0 += 4;
        }
    }
    if n != 0 {
        let mut k_1: i32 = 1;
        while k_1 < 16 {
            *energy.offset(k_1 as isize) = freq_energy[k_1 as usize] as f64 / n as f64;
            k_1 += 1;
        }
        let mut k_2: i32 = 14;
        while k_2 > 0 {
            *energy.offset(k_2 as isize) += *energy.offset((k_2 + 1) as isize);
            k_2 -= 1;
        }
    } else {
        let mut k_3: i32 = 1;
        while k_3 < 16 {
            *energy.offset(k_3 as isize) = 1e+20f64;
            k_3 += 1;
        }
    };
}
unsafe extern "C-unwind" fn calculate_next_resize_scale(cpi: *const AV1_COMP) -> u8 {
    static mut seed: u32 = 56789 as u32;
    let resize_cfg: *const ResizeCfg = &(*cpi).oxcf.resize_cfg;
    if is_stat_generation_stage(cpi) != 0 {
        return SCALE_NUMERATOR as u8;
    }
    let mut new_denom: u8 = SCALE_NUMERATOR as u8;
    if (*(*cpi).common.seq_params).reduced_still_picture_hdr != 0 {
        return SCALE_NUMERATOR as u8;
    }
    match (*resize_cfg).resize_mode as i32 {
        0 => {
            new_denom = SCALE_NUMERATOR as u8;
        }
        1 => {
            if (*cpi).common.current_frame.frame_type as i32 == KEY_FRAME as i32 {
                new_denom = (*resize_cfg).resize_kf_scale_denominator;
            } else {
                new_denom = (*resize_cfg).resize_scale_denominator;
            }
        }
        2 => {
            new_denom = (lcg_rand16(&raw mut seed))
                .wrapping_rem(9 as u32)
                .wrapping_add(8 as u32) as u8;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/superres_scale.c\0" as *const u8
                        as *const core::ffi::c_char,
                    93 as u32,
                    (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                        *b"calculate_next_resize_scale\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    return new_denom;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_superres_in_recode_allowed"
)]
pub unsafe extern "C-unwind" fn av1_superres_in_recode_allowed(cpi: *const AV1_COMP) -> i32 {
    let oxcf: *const AV1EncoderConfig = &(*cpi).oxcf;
    return ((*oxcf).superres_cfg.superres_mode as u32 == AOM_SUPERRES_AUTO as i32 as u32
        && (*cpi).sf.hl_sf.superres_auto_search_type as i32 != SUPERRES_AUTO_SOLO as i32
        && (*cpi).rc.frames_to_key > 1) as i32;
}
pub const SUPERRES_ENERGY_BY_Q2_THRESH_KEYFRAME_SOLO: f64 = 0.012f64;
pub const SUPERRES_ENERGY_BY_Q2_THRESH_KEYFRAME: f64 = 0.008f64;
pub const SUPERRES_ENERGY_BY_Q2_THRESH_ARFFRAME: f64 = 0.008f64;
pub const SUPERRES_ENERGY_BY_AC_THRESH: f64 = 0.2f64;
unsafe extern "C-unwind" fn get_energy_by_q2_thresh(
    gf_group: *const GF_GROUP,
    rc: *const RATE_CONTROL,
    gf_frame_index: i32,
) -> f64 {
    if (*gf_group).update_type[gf_frame_index as usize] as i32 == ARF_UPDATE as i32 {
        return SUPERRES_ENERGY_BY_Q2_THRESH_ARFFRAME;
    } else if (*gf_group).update_type[gf_frame_index as usize] as i32 == KF_UPDATE as i32 {
        if (*rc).frames_to_key <= 1 {
            return SUPERRES_ENERGY_BY_Q2_THRESH_KEYFRAME_SOLO;
        } else {
            return SUPERRES_ENERGY_BY_Q2_THRESH_KEYFRAME;
        }
    } else {
        if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
            crate::platform::ferrisma_assert_fail(
                b"0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/superres_scale.c\0" as *const u8
                    as *const core::ffi::c_char,
                124 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"get_energy_by_q2_thresh\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    return 0 as f64;
}
unsafe extern "C-unwind" fn get_superres_denom_from_qindex_energy(
    qindex: i32,
    energy: *mut f64,
    threshq: f64,
    threshp: f64,
) -> u8 {
    let q: f64 = av1_convert_qindex_to_q(qindex, AOM_BITS_8) as f64;
    let tq: f64 = threshq * q * q;
    let tp: f64 = threshp * *energy.offset(1);
    let thresh: f64 = if tq < tp { tq } else { tp };
    let mut k: i32 = 0;
    k = SCALE_NUMERATOR * 2;
    while k > SCALE_NUMERATOR {
        if *energy.offset((k - 1) as isize) > thresh {
            break;
        }
        k -= 1;
    }
    return (3 * SCALE_NUMERATOR - k) as u8;
}
unsafe extern "C-unwind" fn get_superres_denom_for_qindex(
    cpi: *const AV1_COMP,
    qindex: i32,
    sr_kf: i32,
    sr_arf: i32,
) -> u8 {
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    if (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32 != KF_UPDATE as i32
        && (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32 != ARF_UPDATE as i32
    {
        return SCALE_NUMERATOR as u8;
    }
    if (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32 == KF_UPDATE as i32
        && sr_kf == 0
    {
        return SCALE_NUMERATOR as u8;
    }
    if (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32 == ARF_UPDATE as i32
        && sr_arf == 0
    {
        return SCALE_NUMERATOR as u8;
    }
    let mut energy: [f64; 16] = [0.; 16];
    analyze_hor_freq(cpi, energy.as_mut_ptr());
    let energy_by_q2_thresh: f64 =
        get_energy_by_q2_thresh(gf_group, &(*cpi).rc, (*cpi).gf_frame_index as i32) as f64;
    let mut denom: i32 = get_superres_denom_from_qindex_energy(
        qindex,
        energy.as_mut_ptr(),
        energy_by_q2_thresh,
        SUPERRES_ENERGY_BY_AC_THRESH,
    ) as i32;
    if av1_superres_in_recode_allowed(cpi) != 0 {
        if cfg!(debug_assertions) as i32 != 0
            && !((*cpi).superres_mode as u32 != AOM_SUPERRES_NONE as i32 as u32)
        {
            crate::platform::ferrisma_assert_fail(
                b"cpi->superres_mode != AOM_SUPERRES_NONE\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/superres_scale.c\0" as *const u8
                    as *const core::ffi::c_char,
                176 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"get_superres_denom_for_qindex\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        denom = if denom > 8 + 1 { denom } else { 8 + 1 };
    }
    return denom as u8;
}
unsafe extern "C-unwind" fn calculate_next_superres_scale(cpi: *mut AV1_COMP) -> u8 {
    static mut seed: u32 = 34567 as u32;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let superres_cfg: *const SuperResCfg = &(*oxcf).superres_cfg;
    let frm_dim_cfg: *const FrameDimensionCfg = &(*oxcf).frm_dim_cfg;
    let rc_cfg: *const RateControlCfg = &(*oxcf).rc_cfg;
    if is_stat_generation_stage(cpi) != 0 {
        return SCALE_NUMERATOR as u8;
    }
    let mut new_denom: u8 = SCALE_NUMERATOR as u8;
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*superres_cfg).superres_mode as u32 != AOM_SUPERRES_NONE as i32 as u32)
            || (*(*cpi).common.seq_params).enable_superres as i32 != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(superres_cfg->superres_mode != AOM_SUPERRES_NONE, cpi->common.seq_params->enable_superres)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/superres_scale.c\0" as *const u8
                as *const core::ffi::c_char,
            198 as u32,
            (::core::mem::transmute::<
                [u8; 30],
                [core::ffi::c_char; 30],
            >(*b"calculate_next_superres_scale\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*(*cpi).common.seq_params).enable_superres != 0
            || (*superres_cfg).superres_mode as u32 == AOM_SUPERRES_NONE as i32 as u32)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(!cpi->common.seq_params->enable_superres, superres_cfg->superres_mode == AOM_SUPERRES_NONE)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/superres_scale.c\0" as *const u8
                as *const core::ffi::c_char,
            200 as u32,
            (::core::mem::transmute::<
                [u8; 30],
                [core::ffi::c_char; 30],
            >(*b"calculate_next_superres_scale\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*superres_cfg).superres_mode as u32 != AOM_SUPERRES_AUTO as i32 as u32)
            || (*cpi).superres_mode as u32 == (*superres_cfg).superres_mode as u32)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(superres_cfg->superres_mode != AOM_SUPERRES_AUTO, cpi->superres_mode == superres_cfg->superres_mode)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/superres_scale.c\0" as *const u8
                as *const core::ffi::c_char,
            204 as u32,
            (::core::mem::transmute::<
                [u8; 30],
                [core::ffi::c_char; 30],
            >(*b"calculate_next_superres_scale\0"))
                .as_ptr(),
        );
    } else {
    };
    match (*cpi).superres_mode as u32 {
        0 => {
            new_denom = SCALE_NUMERATOR as u8;
        }
        1 => {
            if (*cpi).common.current_frame.frame_type as i32 == KEY_FRAME as i32 {
                new_denom = (*superres_cfg).superres_kf_scale_denominator;
            } else {
                new_denom = (*superres_cfg).superres_scale_denominator;
            }
        }
        2 => {
            new_denom = (lcg_rand16(&raw mut seed))
                .wrapping_rem(9 as u32)
                .wrapping_add(8 as u32) as u8;
        }
        3 => {
            if !(*cpi).common.features.allow_screen_content_tools {
                if (*rc_cfg).mode as u32 == AOM_VBR as i32 as u32
                    || (*rc_cfg).mode as u32 == AOM_CQ as i32 as u32
                {
                    av1_set_target_rate(
                        cpi as *mut AV1_COMP,
                        (*frm_dim_cfg).width,
                        (*frm_dim_cfg).height,
                    );
                }
                let mut bottom_index: i32 = 0;
                let mut top_index: i32 = 0;
                let q: i32 = av1_rc_pick_q_and_bounds(
                    cpi as *mut AV1_COMP,
                    (*frm_dim_cfg).width,
                    (*frm_dim_cfg).height,
                    (*cpi).gf_frame_index as i32,
                    &raw mut bottom_index,
                    &raw mut top_index,
                ) as i32;
                let qthresh: i32 = if frame_is_intra_only(&raw mut (*cpi).common) != 0 {
                    (*superres_cfg).superres_kf_qthresh
                } else {
                    (*superres_cfg).superres_qthresh
                };
                if q <= qthresh {
                    new_denom = SCALE_NUMERATOR as u8;
                } else {
                    new_denom = get_superres_denom_for_qindex(cpi, q, 1, 1);
                }
            }
        }
        4 => {
            if !(*cpi).common.features.allow_screen_content_tools {
                if (*rc_cfg).mode as u32 == AOM_VBR as i32 as u32
                    || (*rc_cfg).mode as u32 == AOM_CQ as i32 as u32
                {
                    av1_set_target_rate(
                        cpi as *mut AV1_COMP,
                        (*frm_dim_cfg).width,
                        (*frm_dim_cfg).height,
                    );
                }
                let mut bottom_index_0: i32 = 0;
                let mut top_index_0: i32 = 0;
                let q_0: i32 = av1_rc_pick_q_and_bounds(
                    cpi as *mut AV1_COMP,
                    (*frm_dim_cfg).width,
                    (*frm_dim_cfg).height,
                    (*cpi).gf_frame_index as i32,
                    &raw mut bottom_index_0,
                    &raw mut top_index_0,
                ) as i32;
                let sr_search_type: SUPERRES_AUTO_SEARCH_TYPE =
                    (*cpi).sf.hl_sf.superres_auto_search_type;
                let qthresh_0: i32 = if sr_search_type as i32 == SUPERRES_AUTO_SOLO as i32 {
                    128
                } else {
                    0
                };
                if q_0 <= qthresh_0 {
                    new_denom = SCALE_NUMERATOR as u8;
                } else if sr_search_type as i32 == SUPERRES_AUTO_ALL as i32 {
                    if (*cpi).common.current_frame.frame_type as i32 == KEY_FRAME as i32 {
                        new_denom = (*superres_cfg).superres_kf_scale_denominator;
                    } else {
                        new_denom = (*superres_cfg).superres_scale_denominator;
                    }
                } else {
                    new_denom = get_superres_denom_for_qindex(cpi, q_0, 1, 1);
                }
            }
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/superres_scale.c\0" as *const u8
                        as *const core::ffi::c_char,
                    267 as u32,
                    (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                        *b"calculate_next_superres_scale\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    return new_denom;
}
extern "C-unwind" fn dimension_is_ok(orig_dim: i32, resized_dim: i32, denom: i32) -> i32 {
    return (resized_dim * SCALE_NUMERATOR >= orig_dim * denom / 2) as i32;
}
unsafe extern "C-unwind" fn dimensions_are_ok(
    owidth: i32,
    oheight: i32,
    rsz: *mut size_params_type,
) -> i32 {
    return dimension_is_ok(owidth, (*rsz).resize_width, (*rsz).superres_denom as i32);
}
unsafe extern "C-unwind" fn validate_size_scales(
    resize_mode: RESIZE_MODE,
    superres_mode: aom_superres_mode,
    owidth: i32,
    oheight: i32,
    rsz: *mut size_params_type,
) -> i32 {
    if dimensions_are_ok(owidth, oheight, rsz) != 0 {
        return 1;
    }
    let mut resize_denom: i32 = if (owidth * 8 + ((*rsz).resize_width >> 1)) / (*rsz).resize_width
        > (oheight * 8 + ((*rsz).resize_height >> 1)) / (*rsz).resize_height
    {
        (owidth * 8 + ((*rsz).resize_width >> 1)) / (*rsz).resize_width
    } else {
        (oheight * 8 + ((*rsz).resize_height >> 1)) / (*rsz).resize_height
    };
    if resize_mode as i32 != RESIZE_RANDOM as i32
        && superres_mode as u32 == AOM_SUPERRES_RANDOM as i32 as u32
    {
        (*rsz).superres_denom = (2 * SCALE_NUMERATOR * SCALE_NUMERATOR / resize_denom) as u8;
        if dimensions_are_ok(owidth, oheight, rsz) == 0 {
            if (*rsz).superres_denom as i32 > SCALE_NUMERATOR {
                (*rsz).superres_denom = ((*rsz).superres_denom).wrapping_sub(1);
            }
        }
    } else if resize_mode as i32 == RESIZE_RANDOM as i32
        && superres_mode as u32 != AOM_SUPERRES_RANDOM as i32 as u32
    {
        resize_denom = 2 * SCALE_NUMERATOR * SCALE_NUMERATOR / (*rsz).superres_denom as i32;
        (*rsz).resize_width = owidth;
        (*rsz).resize_height = oheight;
        av1_calculate_scaled_size(
            &raw mut (*rsz).resize_width,
            &raw mut (*rsz).resize_height,
            resize_denom,
        );
        if dimensions_are_ok(owidth, oheight, rsz) == 0 {
            if resize_denom > SCALE_NUMERATOR {
                resize_denom -= 1;
                (*rsz).resize_width = owidth;
                (*rsz).resize_height = oheight;
                av1_calculate_scaled_size(
                    &raw mut (*rsz).resize_width,
                    &raw mut (*rsz).resize_height,
                    resize_denom,
                );
            }
        }
    } else if resize_mode as i32 == RESIZE_RANDOM as i32
        && superres_mode as u32 == AOM_SUPERRES_RANDOM as i32 as u32
    {
        loop {
            if resize_denom > (*rsz).superres_denom as i32 {
                resize_denom -= 1;
            } else {
                (*rsz).superres_denom = ((*rsz).superres_denom).wrapping_sub(1);
            }
            (*rsz).resize_width = owidth;
            (*rsz).resize_height = oheight;
            av1_calculate_scaled_size(
                &raw mut (*rsz).resize_width,
                &raw mut (*rsz).resize_height,
                resize_denom,
            );
            if !(dimensions_are_ok(owidth, oheight, rsz) == 0
                && (resize_denom > SCALE_NUMERATOR
                    || (*rsz).superres_denom as i32 > SCALE_NUMERATOR))
            {
                break;
            }
        }
    } else {
        return 0;
    }
    return dimensions_are_ok(owidth, oheight, rsz);
}
unsafe extern "C-unwind" fn calculate_next_size_params(cpi: *mut AV1_COMP) -> size_params_type {
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let resize_pending_params: *mut ResizePendingParams = &raw mut (*cpi).resize_pending_params;
    let frm_dim_cfg: *const FrameDimensionCfg = &(*oxcf).frm_dim_cfg;
    let mut rsz: size_params_type = {
        let init = size_params_type {
            resize_width: (*frm_dim_cfg).width,
            resize_height: (*frm_dim_cfg).height,
            superres_denom: SCALE_NUMERATOR as u8,
        };
        init
    };
    let mut resize_denom: i32 = SCALE_NUMERATOR;
    if has_no_stats_stage(cpi) != 0
        && (*(*cpi).ppi).use_svc != 0
        && ((*cpi).common.width != (*cpi).oxcf.frm_dim_cfg.width
            || (*cpi).common.height != (*cpi).oxcf.frm_dim_cfg.height)
    {
        rsz.resize_width = (*cpi).common.width;
        rsz.resize_height = (*cpi).common.height;
        return rsz;
    }
    if is_stat_generation_stage(cpi) != 0 {
        return rsz;
    }
    if (*resize_pending_params).width != 0 && (*resize_pending_params).height != 0 {
        rsz.resize_width = (*resize_pending_params).width;
        rsz.resize_height = (*resize_pending_params).height;
        (*resize_pending_params).height = 0;
        (*resize_pending_params).width = (*resize_pending_params).height;
        if (*oxcf).superres_cfg.superres_mode as u32 == AOM_SUPERRES_NONE as i32 as u32 {
            return rsz;
        }
    } else {
        resize_denom = calculate_next_resize_scale(cpi) as i32;
        rsz.resize_width = (*frm_dim_cfg).width;
        rsz.resize_height = (*frm_dim_cfg).height;
        av1_calculate_scaled_size(
            &raw mut rsz.resize_width,
            &raw mut rsz.resize_height,
            resize_denom,
        );
    }
    rsz.superres_denom = calculate_next_superres_scale(cpi);
    if validate_size_scales(
        (*oxcf).resize_cfg.resize_mode,
        (*cpi).superres_mode,
        (*frm_dim_cfg).width,
        (*frm_dim_cfg).height,
        &raw mut rsz,
    ) == 0
    {
        if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"Invalid scale parameters\"\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/superres_scale.c\0" as *const u8
                    as *const core::ffi::c_char,
                372 as u32,
                (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                    *b"calculate_next_size_params\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    return rsz;
}
unsafe extern "C-unwind" fn setup_frame_size_from_params(
    cpi: *mut AV1_COMP,
    rsz: *const size_params_type,
) {
    let mut encode_width: i32 = (*rsz).resize_width;
    let mut encode_height: i32 = (*rsz).resize_height;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    (*cm).superres_upscaled_width = encode_width;
    (*cm).superres_upscaled_height = encode_height;
    (*cm).superres_scale_denominator = (*rsz).superres_denom;
    av1_calculate_scaled_superres_size(
        &raw mut encode_width,
        &raw mut encode_height,
        (*rsz).superres_denom as i32,
    );
    av1_set_frame_size(cpi, encode_width, encode_height);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_setup_frame_size")]
pub unsafe extern "C-unwind" fn av1_setup_frame_size(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    (*cm).superres_scale_denominator = SCALE_NUMERATOR as u8;
    let rsz: size_params_type = calculate_next_size_params(cpi) as size_params_type;
    setup_frame_size_from_params(cpi, &rsz);
    if cfg!(debug_assertions) as i32 != 0 && av1_is_min_tile_width_satisfied(cm) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"av1_is_min_tile_width_satisfied(cm)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/superres_scale.c\0" as *const u8 as *const core::ffi::c_char,
            397 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_setup_frame_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_superres_post_encode"
)]
pub unsafe extern "C-unwind" fn av1_superres_post_encode(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if cfg!(debug_assertions) as i32 != 0 && !(*cpi).oxcf.superres_cfg.enable_superres {
        crate::platform::ferrisma_assert_fail(
            b"cpi->oxcf.superres_cfg.enable_superres\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/superres_scale.c\0" as *const u8 as *const core::ffi::c_char,
            403 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_superres_post_encode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && is_lossless_requested(&raw mut (*cpi).oxcf.rc_cfg) != 0
    {
        crate::platform::ferrisma_assert_fail(
            b"!is_lossless_requested(&cpi->oxcf.rc_cfg)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/superres_scale.c\0" as *const u8 as *const core::ffi::c_char,
            404 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_superres_post_encode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && (*cm).features.all_lossless {
        crate::platform::ferrisma_assert_fail(
            b"!cm->features.all_lossless\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/superres_scale.c\0" as *const u8 as *const core::ffi::c_char,
            405 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_superres_post_encode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    av1_superres_upscale(cm, 0 as *mut BufferPool, (*cpi).alloc_pyramid);
    if av1_resize_scaled(cm) == 0 {
        (*cpi).source = (*cpi).unscaled_source;
        if !((*cpi).last_source).is_null() {
            (*cpi).last_source = (*cpi).unscaled_last_source;
        }
    } else {
        if cfg!(debug_assertions) as i32 != 0
            && !((*(*cpi).unscaled_source)
                .c2rust_unnamed_1
                .c2rust_unnamed
                .y_crop_width
                != (*cm).superres_upscaled_width)
        {
            crate::platform::ferrisma_assert_fail(
                b"cpi->unscaled_source->y_crop_width != cm->superres_upscaled_width\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/superres_scale.c\0" as *const u8
                    as *const core::ffi::c_char,
                416 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_superres_post_encode\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !((*(*cpi).unscaled_source)
                .c2rust_unnamed_2
                .c2rust_unnamed
                .y_crop_height
                != (*cm).superres_upscaled_height)
        {
            crate::platform::ferrisma_assert_fail(
                b"cpi->unscaled_source->y_crop_height != cm->superres_upscaled_height\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/superres_scale.c\0" as *const u8
                    as *const core::ffi::c_char,
                417 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_superres_post_encode\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*cpi).source = realloc_and_scale_source(
            cpi,
            (*cm).superres_upscaled_width,
            (*cm).superres_upscaled_height,
        );
    };
}
