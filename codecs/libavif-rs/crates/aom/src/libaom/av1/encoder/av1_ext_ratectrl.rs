/*
 * Copyright (c) 2025, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/av1_ext_ratectrl.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_mem::aom_mem::{aom_free, aom_malloc};
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::memset;

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_extrc_init")]
pub unsafe extern "C-unwind" fn av1_extrc_init(
    ext_ratectrl: *mut AOM_EXT_RATECTRL,
) -> aom_codec_err_t {
    if ext_ratectrl.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    memset(
        ext_ratectrl as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<AOM_EXT_RATECTRL>() as usize,
    );
    return AOM_CODEC_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_extrc_create")]
pub unsafe extern "C-unwind" fn av1_extrc_create(
    funcs: aom_rc_funcs_t,
    ratectrl_config: aom_rc_config_t,
    ext_ratectrl: *mut AOM_EXT_RATECTRL,
) -> aom_codec_err_t {
    let mut rc_status: aom_rc_status_t = AOM_RC_OK;
    let mut rc_firstpass_stats: *mut aom_rc_firstpass_stats_t = 0 as *mut aom_rc_firstpass_stats_t;
    if ext_ratectrl.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    av1_extrc_delete(ext_ratectrl);
    (*ext_ratectrl).funcs = funcs;
    (*ext_ratectrl).ratectrl_config = ratectrl_config;
    rc_status = ((*ext_ratectrl).funcs.create_model).expect("non-null function pointer")(
        (*ext_ratectrl).funcs.priv_0,
        &raw mut (*ext_ratectrl).ratectrl_config,
        &raw mut (*ext_ratectrl).model,
    );
    if rc_status as u32 == AOM_RC_ERROR as i32 as u32 {
        return AOM_CODEC_ERROR;
    }
    rc_firstpass_stats = &raw mut (*ext_ratectrl).rc_firstpass_stats;
    (*rc_firstpass_stats).num_frames = ratectrl_config.show_frame_count;
    (*rc_firstpass_stats).frame_stats = aom_malloc(
        (::core::mem::size_of::<aom_rc_frame_stats_t>() as usize)
            .wrapping_mul((*rc_firstpass_stats).num_frames as usize),
    ) as *mut aom_rc_frame_stats_t;
    if ((*rc_firstpass_stats).frame_stats).is_null() {
        return AOM_CODEC_MEM_ERROR;
    }
    (*ext_ratectrl).ready = 1;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn gen_rc_firstpass_stats(
    stats: *const FIRSTPASS_STATS,
    rc_frame_stats: *mut aom_rc_frame_stats_t,
) {
    (*rc_frame_stats).frame = (*stats).frame;
    (*rc_frame_stats).weight = (*stats).weight;
    (*rc_frame_stats).intra_error = (*stats).intra_error;
    (*rc_frame_stats).coded_error = (*stats).coded_error;
    (*rc_frame_stats).sr_coded_error = (*stats).sr_coded_error;
    (*rc_frame_stats).frame_avg_wavelet_energy = (*stats).frame_avg_wavelet_energy;
    (*rc_frame_stats).pcnt_inter = (*stats).pcnt_inter;
    (*rc_frame_stats).pcnt_motion = (*stats).pcnt_motion;
    (*rc_frame_stats).pcnt_second_ref = (*stats).pcnt_second_ref;
    (*rc_frame_stats).pcnt_neutral = (*stats).pcnt_neutral;
    (*rc_frame_stats).intra_skip_pct = (*stats).intra_skip_pct;
    (*rc_frame_stats).inactive_zone_rows = (*stats).inactive_zone_rows;
    (*rc_frame_stats).inactive_zone_cols = (*stats).inactive_zone_cols;
    (*rc_frame_stats).MVr = (*stats).MVr;
    (*rc_frame_stats).mvr_abs = (*stats).mvr_abs;
    (*rc_frame_stats).MVc = (*stats).MVc;
    (*rc_frame_stats).mvc_abs = (*stats).mvc_abs;
    (*rc_frame_stats).MVrv = (*stats).MVrv;
    (*rc_frame_stats).MVcv = (*stats).MVcv;
    (*rc_frame_stats).mv_in_out_count = (*stats).mv_in_out_count;
    (*rc_frame_stats).duration = (*stats).duration;
    (*rc_frame_stats).count = (*stats).count;
    (*rc_frame_stats).new_mv_count = (*stats).new_mv_count;
    (*rc_frame_stats).raw_error_stdev = (*stats).raw_error_stdev;
    (*rc_frame_stats).is_flash = (*stats).is_flash;
    (*rc_frame_stats).noise_var = (*stats).noise_var;
    (*rc_frame_stats).cor_coeff = (*stats).cor_coeff;
    (*rc_frame_stats).log_intra_error = (*stats).log_intra_error;
    (*rc_frame_stats).log_coded_error = (*stats).log_coded_error;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_extrc_send_firstpass_stats"
)]
pub unsafe extern "C-unwind" fn av1_extrc_send_firstpass_stats(
    ext_ratectrl: *mut AOM_EXT_RATECTRL,
    first_pass_info: *const FIRSTPASS_INFO,
) -> aom_codec_err_t {
    if cfg!(debug_assertions) as i32 != 0 && first_pass_info.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"first_pass_info != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/av1_ext_ratectrl.c\0" as *const u8
                as *const core::ffi::c_char,
            88 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"av1_extrc_send_firstpass_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && ext_ratectrl.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"ext_ratectrl != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/av1_ext_ratectrl.c\0" as *const u8
                as *const core::ffi::c_char,
            89 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"av1_extrc_send_firstpass_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*ext_ratectrl).ready != 0 {
        let mut rc_status: aom_rc_status_t = AOM_RC_OK;
        let rc_firstpass_stats: *mut aom_rc_firstpass_stats_t =
            &raw mut (*ext_ratectrl).rc_firstpass_stats;
        if cfg!(debug_assertions) as i32 != 0
            && !((*rc_firstpass_stats).num_frames == (*first_pass_info).stats_buf_size)
        {
            crate::platform::ferrisma_assert_fail(
                b"rc_firstpass_stats->num_frames == first_pass_info->stats_buf_size\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/av1_ext_ratectrl.c\0" as *const u8
                    as *const core::ffi::c_char,
                94 as u32,
                (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                    *b"av1_extrc_send_firstpass_stats\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let mut i: i32 = 0;
        while i < (*rc_firstpass_stats).num_frames {
            gen_rc_firstpass_stats(
                &raw mut *((*first_pass_info).stats_buf).offset(i as isize),
                &raw mut *((*rc_firstpass_stats).frame_stats).offset(i as isize),
            );
            i += 1;
        }
        rc_status = ((*ext_ratectrl).funcs.send_firstpass_stats)
            .expect("non-null function pointer")(
            (*ext_ratectrl).model, rc_firstpass_stats
        );
        if rc_status as u32 == AOM_RC_ERROR as i32 as u32 {
            return AOM_CODEC_ERROR;
        }
    }
    return AOM_CODEC_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_extrc_send_tpl_stats"
)]
pub unsafe extern "C-unwind" fn av1_extrc_send_tpl_stats(
    ext_ratectrl: *mut AOM_EXT_RATECTRL,
    extrc_tpl_gop_stats: *const AomTplGopStats,
) -> aom_codec_err_t {
    if cfg!(debug_assertions) as i32 != 0 && ext_ratectrl.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"ext_ratectrl != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/av1_ext_ratectrl.c\0" as *const u8
                as *const core::ffi::c_char,
            110 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_extrc_send_tpl_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && extrc_tpl_gop_stats.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"extrc_tpl_gop_stats != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/av1_ext_ratectrl.c\0" as *const u8
                as *const core::ffi::c_char,
            111 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_extrc_send_tpl_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*ext_ratectrl).ready != 0 && ((*ext_ratectrl).funcs.send_tpl_gop_stats).is_some() {
        let rc_status: aom_rc_status_t = ((*ext_ratectrl).funcs.send_tpl_gop_stats)
            .expect("non-null function pointer")(
            (*ext_ratectrl).model, extrc_tpl_gop_stats
        );
        if rc_status as u32 == AOM_RC_ERROR as i32 as u32 {
            return AOM_CODEC_ERROR;
        }
    }
    return AOM_CODEC_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_extrc_get_gop_decision"
)]
pub unsafe extern "C-unwind" fn av1_extrc_get_gop_decision(
    ext_ratectrl: *mut AOM_EXT_RATECTRL,
    gop_decision: *mut aom_rc_gop_decision_t,
) -> aom_codec_err_t {
    let mut rc_status: aom_rc_status_t = AOM_RC_OK;
    if cfg!(debug_assertions) as i32 != 0 && ext_ratectrl.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"ext_ratectrl != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/av1_ext_ratectrl.c\0" as *const u8
                as *const core::ffi::c_char,
            125 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"av1_extrc_get_gop_decision\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && gop_decision.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"gop_decision != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/av1_ext_ratectrl.c\0" as *const u8
                as *const core::ffi::c_char,
            126 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"av1_extrc_get_gop_decision\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*ext_ratectrl).funcs.rc_type as u32 & AOM_RC_GOP as i32 as u32 == 0 as u32 {
        return AOM_CODEC_INVALID_PARAM;
    }
    rc_status = ((*ext_ratectrl).funcs.get_gop_decision).expect("non-null function pointer")(
        (*ext_ratectrl).model,
        gop_decision,
    );
    if rc_status as u32 == AOM_RC_ERROR as i32 as u32 {
        return AOM_CODEC_ERROR;
    }
    return AOM_CODEC_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_extrc_get_encodeframe_decision"
)]
pub unsafe extern "C-unwind" fn av1_extrc_get_encodeframe_decision(
    ext_ratectrl: *mut AOM_EXT_RATECTRL,
    gop_index: i32,
    encode_frame_decision: *mut aom_rc_encodeframe_decision_t,
) -> aom_codec_err_t {
    if cfg!(debug_assertions) as i32 != 0 && ext_ratectrl.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"ext_ratectrl != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/av1_ext_ratectrl.c\0" as *const u8
                as *const core::ffi::c_char,
            141 as u32,
            (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                *b"av1_extrc_get_encodeframe_decision\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*ext_ratectrl).ready != 0
            && (*ext_ratectrl).funcs.rc_type as u32 & AOM_RC_QP as i32 as u32 != 0 as u32)
    {
        crate::platform::ferrisma_assert_fail(
            b"ext_ratectrl->ready && (ext_ratectrl->funcs.rc_type & AOM_RC_QP) != 0\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/av1_ext_ratectrl.c\0" as *const u8
                as *const core::ffi::c_char,
            142 as u32,
            (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                *b"av1_extrc_get_encodeframe_decision\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && encode_frame_decision.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"encode_frame_decision != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/av1_ext_ratectrl.c\0" as *const u8
                as *const core::ffi::c_char,
            143 as u32,
            (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                *b"av1_extrc_get_encodeframe_decision\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let rc_status: aom_rc_status_t = ((*ext_ratectrl).funcs.get_encodeframe_decision)
        .expect("non-null function pointer")(
        (*ext_ratectrl).model,
        gop_index,
        encode_frame_decision,
    );
    if rc_status as u32 == AOM_RC_ERROR as i32 as u32 {
        return AOM_CODEC_ERROR;
    }
    return AOM_CODEC_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_extrc_update_encodeframe_result"
)]
pub unsafe extern "C-unwind" fn av1_extrc_update_encodeframe_result(
    ext_ratectrl: *mut AOM_EXT_RATECTRL,
    bit_count: i64,
    actual_encoding_qindex: i32,
) -> aom_codec_err_t {
    if cfg!(debug_assertions) as i32 != 0 && ext_ratectrl.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"ext_ratectrl != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/av1_ext_ratectrl.c\0" as *const u8
                as *const core::ffi::c_char,
            155 as u32,
            (::core::mem::transmute::<[u8; 36], [core::ffi::c_char; 36]>(
                *b"av1_extrc_update_encodeframe_result\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*ext_ratectrl).ready != 0 {
        let mut rc_status: aom_rc_status_t = AOM_RC_OK;
        let mut encode_frame_result: aom_rc_encodeframe_result_t = aom_rc_encodeframe_result {
            bit_count: 0,
            actual_encoding_qindex: 0,
        };
        encode_frame_result.bit_count = bit_count;
        encode_frame_result.actual_encoding_qindex = actual_encoding_qindex;
        rc_status = ((*ext_ratectrl).funcs.update_encodeframe_result)
            .expect("non-null function pointer")(
            (*ext_ratectrl).model,
            &raw mut encode_frame_result,
        );
        if rc_status as u32 == AOM_RC_ERROR as i32 as u32 {
            return AOM_CODEC_ERROR;
        }
    }
    return AOM_CODEC_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_extrc_get_key_frame_decision"
)]
pub unsafe extern "C-unwind" fn av1_extrc_get_key_frame_decision(
    ext_ratectrl: *mut AOM_EXT_RATECTRL,
    key_frame_decision: *mut aom_rc_key_frame_decision_t,
) -> aom_codec_err_t {
    if cfg!(debug_assertions) as i32 != 0 && ext_ratectrl.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"ext_ratectrl != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/av1_ext_ratectrl.c\0" as *const u8
                as *const core::ffi::c_char,
            173 as u32,
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"av1_extrc_get_key_frame_decision\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*ext_ratectrl).ready == 0
        || (*ext_ratectrl).funcs.rc_type as u32 & AOM_RC_GOP as i32 as u32 == 0 as u32
    {
        return AOM_CODEC_INVALID_PARAM;
    }
    let rc_status: aom_rc_status_t = ((*ext_ratectrl).funcs.get_key_frame_decision)
        .expect("non-null function pointer")(
        (*ext_ratectrl).model, key_frame_decision
    );
    return (if rc_status as u32 == AOM_RC_OK as i32 as u32 {
        AOM_CODEC_OK as i32
    } else {
        AOM_CODEC_ERROR as i32
    }) as aom_codec_err_t;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_extrc_delete")]
pub unsafe extern "C-unwind" fn av1_extrc_delete(
    ext_ratectrl: *mut AOM_EXT_RATECTRL,
) -> aom_codec_err_t {
    if ext_ratectrl.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*ext_ratectrl).ready != 0 {
        let rc_status: aom_rc_status_t = ((*ext_ratectrl).funcs.delete_model)
            .expect("non-null function pointer")(
            (*ext_ratectrl).model
        );
        if rc_status as u32 == AOM_RC_ERROR as i32 as u32 {
            return AOM_CODEC_ERROR;
        }
        aom_free((*ext_ratectrl).rc_firstpass_stats.frame_stats as *mut core::ffi::c_void);
        aom_free((*ext_ratectrl).sb_params_list as *mut core::ffi::c_void);
    }
    return av1_extrc_init(ext_ratectrl);
}
