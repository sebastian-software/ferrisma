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

/*!\defgroup gf_group_algo Golden Frame Group
 * \ingroup high_level_algo
 * Algorithms regarding determining the length of GF groups and defining GF
 * group structures.
 * @{
 */
/*! @} - end defgroup gf_group_algo */

// Ported from upstream/aom/av1/encoder/pass2_strategy.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc};
use crate::av1::encoder::av1_ext_ratectrl::{
    av1_extrc_get_key_frame_decision, av1_extrc_send_firstpass_stats,
};
use crate::av1::encoder::encode_strategy::is_forced_keyframe_pending;
use crate::av1::encoder::encoder::av1_new_framerate;
use crate::av1::encoder::firstpass::{
    av1_accumulate_stats, av1_firstpass_info_future_count, av1_firstpass_info_peek,
};
use crate::av1::encoder::gop_structure::av1_gop_setup_structure;
use crate::av1::encoder::level::av1_get_max_bitrate_for_level;
use crate::av1::encoder::lookahead::{
    av1_lookahead_depth, av1_lookahead_peek, av1_lookahead_pop_sz,
};
use crate::av1::encoder::ratectrl::{
    av1_calc_iframe_target_size_one_pass_cbr, av1_calc_iframe_target_size_one_pass_vbr,
    av1_calc_pframe_target_size_one_pass_cbr, av1_calc_pframe_target_size_one_pass_vbr,
    av1_convert_qindex_to_q, av1_rc_scene_detection_onepass_rt, av1_rc_set_frame_target,
};
use crate::av1::encoder::temporal_filter::{av1_tf_info_filtering, av1_tf_info_reset};
use crate::av1::encoder::tpl_model::{av1_tpl_preload_rc_estimate, av1_tpl_setup_stats};
use crate::av1::encoder::types::*;
use crate::platform::libm::{fabs, log1p, pow, rint, sqrt};
use crate::types::*;
use libc::{memmove, memset};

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
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
}
#[inline]
extern "C-unwind" fn is_valid_seq_level_idx(seq_level_idx: AV1_LEVEL) -> i32 {
    return (seq_level_idx as i32 == SEQ_LEVEL_MAX as i32
        || (seq_level_idx as i32) < SEQ_LEVELS as i32
            && seq_level_idx as i32 != SEQ_LEVEL_2_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_2_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_3_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_3_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_4_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_4_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_0 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_1 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_7_3 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_0 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_1 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_2 as i32
            && seq_level_idx as i32 != SEQ_LEVEL_8_3 as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_fp_wavelet_energy_invalid(fp_stats: *const FIRSTPASS_STATS) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && fp_stats.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"fp_stats != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/firstpass.h\0" as *const u8 as *const core::ffi::c_char,
            550 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"is_fp_wavelet_energy_invalid\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return ((*fp_stats).frame_avg_wavelet_energy < 0 as f64) as i32;
}
#[inline]
extern "C-unwind" fn is_in_operating_point(
    operating_point: i32,
    temporal_layer_id: i32,
    spatial_layer_id: i32,
) -> i32 {
    if operating_point == 0 {
        return 1;
    }
    return (operating_point >> temporal_layer_id & 1 != 0
        && operating_point >> spatial_layer_id + 8 & 1 != 0) as i32;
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
unsafe extern "C-unwind" fn frame_is_kf_gf_arf(cpi: *const AV1_COMP) -> i32 {
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let update_type: FRAME_UPDATE_TYPE = (*gf_group).update_type[(*cpi).gf_frame_index as usize];
    return (frame_is_intra_only(&(*cpi).common) != 0
        || update_type as i32 == ARF_UPDATE as i32
        || update_type as i32 == GF_UPDATE as i32) as i32;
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
unsafe extern "C-unwind" fn av1_encode_for_extrc(ext_rc: *const AOM_EXT_RATECTRL) -> bool {
    return (*ext_rc).ready != 0
        && (*ext_rc).funcs.rc_type as u32 & AOM_RC_QP as i32 as u32 != 0 as u32
        && ((*ext_rc).funcs.get_encodeframe_decision).is_some();
}
#[inline]
unsafe extern "C-unwind" fn get_frame_update_type(
    gf_group: *const GF_GROUP,
    gf_frame_index: i32,
) -> FRAME_UPDATE_TYPE {
    return (*gf_group).update_type[gf_frame_index as usize];
}
#[inline]
unsafe extern "C-unwind" fn av1_get_gfu_boost_projection_factor(
    min_factor: f64,
    max_factor: f64,
    frame_count: i32,
) -> f64 {
    let mut factor: f64 = sqrt(frame_count as f64);
    factor = if factor < max_factor {
        factor
    } else {
        max_factor
    };
    factor = if factor > min_factor {
        factor
    } else {
        min_factor
    };
    factor = 200.0f64 + 10.0f64 * factor;
    return factor;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_kf_boost_projection_factor(frame_count: i32) -> f64 {
    let mut factor: f64 = sqrt(frame_count as f64);
    factor = if factor < 10.0f64 { factor } else { 10.0f64 };
    factor = if factor > 4.0f64 { factor } else { 4.0f64 };
    factor = 75.0f64 + 14.0f64 * factor;
    return factor;
}
pub const DEFAULT_KF_BOOST: i32 = 2300;
pub const DEFAULT_GF_BOOST: i32 = 2000;
pub const MIN_ACTIVE_AREA: f64 = 0.5f64;
pub const MAX_ACTIVE_AREA: f64 = 1.0f64;
unsafe extern "C-unwind" fn calculate_active_area(
    frame_info: *const FRAME_INFO,
    this_frame: *const FIRSTPASS_STATS,
) -> f64 {
    let active_pct: f64 = 1.0f64
        - ((*this_frame).intra_skip_pct / 2 as f64
            + (*this_frame).inactive_zone_rows * 2 as f64 / (*frame_info).mb_rows as f64);
    return fclamp(active_pct, MIN_ACTIVE_AREA, MAX_ACTIVE_AREA);
}
pub const ACT_AREA_CORRECTION: f64 = 0.5f64;
unsafe extern "C-unwind" fn calculate_modified_err_new(
    frame_info: *const FRAME_INFO,
    total_stats: *const FIRSTPASS_STATS,
    this_stats: *const FIRSTPASS_STATS,
    vbrbias: i32,
    modified_error_min: f64,
    modified_error_max: f64,
) -> f64 {
    if total_stats.is_null() {
        return 0 as f64;
    }
    let av_weight: f64 = (*total_stats).weight / (*total_stats).count;
    let av_err: f64 = (*total_stats).coded_error * av_weight / (*total_stats).count;
    let mut modified_error: f64 = av_err
        * pow(
            (*this_stats).coded_error * (*this_stats).weight
                / (if av_err < 0 as f64 {
                    av_err - 0.000001f64
                } else {
                    av_err + 0.000001f64
                }),
            vbrbias as f64 / 100.0f64,
        );
    modified_error *= pow(
        calculate_active_area(frame_info, this_stats),
        ACT_AREA_CORRECTION,
    );
    return fclamp(modified_error, modified_error_min, modified_error_max);
}
unsafe extern "C-unwind" fn calculate_modified_err(
    frame_info: *const FRAME_INFO,
    twopass: *const TWO_PASS,
    oxcf: *const AV1EncoderConfig,
    this_frame: *const FIRSTPASS_STATS,
) -> f64 {
    let total_stats: *const FIRSTPASS_STATS = (*(*twopass).stats_buf_ctx).total_stats;
    return calculate_modified_err_new(
        frame_info,
        total_stats,
        this_frame,
        (*oxcf).rc_cfg.vbrbias,
        (*twopass).modified_error_min,
        (*twopass).modified_error_max,
    );
}
unsafe extern "C-unwind" fn reset_fpf_position(
    p_frame: *mut TWO_PASS_FRAME,
    position: *const FIRSTPASS_STATS,
) {
    (*p_frame).stats_in = position;
}
unsafe extern "C-unwind" fn input_stats(
    p: *mut TWO_PASS,
    p_frame: *mut TWO_PASS_FRAME,
    fps: *mut FIRSTPASS_STATS,
) -> i32 {
    if (*p_frame).stats_in >= (*(*p).stats_buf_ctx).stats_in_end as *const FIRSTPASS_STATS {
        return libc::EOF;
    }
    *fps = *(*p_frame).stats_in;
    (*p_frame).stats_in = ((*p_frame).stats_in).offset(1);
    return 1;
}
unsafe extern "C-unwind" fn input_stats_lap(
    p: *mut TWO_PASS,
    p_frame: *mut TWO_PASS_FRAME,
    fps: *mut FIRSTPASS_STATS,
) -> i32 {
    if (*p_frame).stats_in >= (*(*p).stats_buf_ctx).stats_in_end as *const FIRSTPASS_STATS {
        return libc::EOF;
    }
    *fps = *(*p_frame).stats_in;
    memmove(
        (*p).frame_stats_arr[0] as *mut core::ffi::c_void,
        (*p).frame_stats_arr[1] as *const core::ffi::c_void,
        ((((*(*p).stats_buf_ctx).stats_in_end).offset_from((*p_frame).stats_in) as isize
            - 1 as isize) as usize)
            .wrapping_mul(::core::mem::size_of::<FIRSTPASS_STATS>() as usize),
    );
    (*(*p).stats_buf_ctx).stats_in_end = ((*(*p).stats_buf_ctx).stats_in_end).offset(-1);
    return 1;
}
unsafe extern "C-unwind" fn read_frame_stats(
    p: *const TWO_PASS,
    p_frame: *const TWO_PASS_FRAME,
    offset: i32,
) -> *const FIRSTPASS_STATS {
    if offset >= 0
        && ((*p_frame).stats_in).offset(offset as isize)
            >= (*(*p).stats_buf_ctx).stats_in_end as *const FIRSTPASS_STATS
        || offset < 0
            && ((*p_frame).stats_in).offset(offset as isize)
                < (*(*p).stats_buf_ctx).stats_in_start as *const FIRSTPASS_STATS
    {
        return 0 as *const FIRSTPASS_STATS;
    }
    return &*((*p_frame).stats_in).offset(offset as isize) as *const FIRSTPASS_STATS;
}
unsafe extern "C-unwind" fn frame_max_bits(
    rc: *const RATE_CONTROL,
    oxcf: *const AV1EncoderConfig,
) -> i32 {
    let mut max_bits: i64 =
        (*rc).avg_frame_bandwidth as i64 * (*oxcf).rc_cfg.vbrmax_section as i64 / 100 as i64;
    if max_bits < 0 as i64 {
        max_bits = 0 as i64;
    } else if max_bits > (*rc).max_frame_bandwidth as i64 {
        max_bits = (*rc).max_frame_bandwidth as i64;
    }
    return max_bits as i32;
}
static q_pow_term: [f64; 9] = [
    0.65f64, 0.70f64, 0.75f64, 0.80f64, 0.85f64, 0.90f64, 0.95f64, 0.95f64, 0.95f64,
];
pub const ERR_DIVISOR: f64 = 96.0f64;
unsafe extern "C-unwind" fn calc_correction_factor(
    err_per_mb: f64,
    q: i32,
    inactive_zone: f64,
    lower_qindex_on_static_frame: bool,
) -> f64 {
    let mut error_term: f64 = err_per_mb / ERR_DIVISOR;
    if lower_qindex_on_static_frame {
        error_term = error_term
            * (1 as f64
                - (if 0.6f64 < inactive_zone {
                    0.6f64
                } else {
                    inactive_zone
                }));
    }
    let index: i32 = q >> 5;
    let power_term: f64 = q_pow_term[index as usize]
        + (q_pow_term[(index + 1) as usize] - q_pow_term[index as usize]) * (q % 32) as f64
            / 32.0f64;
    if cfg!(debug_assertions) as i32 != 0 && !(error_term >= 0.0f64) {
        crate::platform::ferrisma_assert_fail(
            b"error_term >= 0.0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pass2_strategy.c\0" as *const u8 as *const core::ffi::c_char,
            183 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"calc_correction_factor\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return fclamp(pow(error_term, power_term), 0.05f64, 5.0f64);
}
unsafe extern "C-unwind" fn twopass_update_bpm_factor(cpi: *mut AV1_COMP, rate_err_tol: i32) {
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let damp_fac: f64 = if 5.0f64 > rate_err_tol as f64 / 10.0f64 {
        5.0f64
    } else {
        rate_err_tol as f64 / 10.0f64
    };
    let mut rate_err_factor: f64 = 1.0f64;
    let err_estimate: i32 = (*p_rc).rate_error_estimate;
    let bits_left: i64 = (*twopass).bits_left;
    let total_actual_bits: i64 = (*p_rc).total_actual_bits;
    let bits_off_target: i64 = (*p_rc).vbr_bits_off_target;
    let rolling_arf_group_actual_bits: f64 = (*twopass).rolling_arf_group_actual_bits as f64;
    let rolling_arf_group_target_bits: f64 = (*twopass).rolling_arf_group_target_bits as f64;
    let mut adj_limit_cap: f64 = 0.;
    if rate_err_tol != 0 {
        let initial_adj_limit: f64 = 0.0626f64;
        let abs_err_tol: f64 = 0.6f64 * rate_err_tol as f64;
        let step_size: f64 = (0.2f64 - initial_adj_limit) / (rate_err_tol as f64 - abs_err_tol);
        let abs_err_till_now: f64 = 100 as f64
            * fabs(
                bits_off_target as f64
                    / (if total_actual_bits > bits_left {
                        total_actual_bits
                    } else {
                        bits_left
                    }) as f64,
            ) as f64;
        adj_limit_cap = initial_adj_limit;
        if abs_err_till_now >= abs_err_tol {
            adj_limit_cap =
                if 0.2f64 < initial_adj_limit + (abs_err_till_now - abs_err_tol) * step_size {
                    0.2f64
                } else {
                    initial_adj_limit + (abs_err_till_now - abs_err_tol) * step_size
                };
        }
    } else {
        adj_limit_cap = 0.2f64;
    }
    let adj_limit: f64 = if adj_limit_cap > (100 - rate_err_tol) as f64 / 200.0f64 {
        adj_limit_cap
    } else {
        (100 - rate_err_tol) as f64 / 200.0f64
    };
    let min_fac: f64 = 1.0f64 - adj_limit;
    let max_fac: f64 = 1.0f64 + adj_limit;
    if (*p_rc).bits_off_target != 0 && total_actual_bits > 0 as i64 {
        if (*(*cpi).ppi).lap_enabled != 0 {
            rate_err_factor = rolling_arf_group_actual_bits
                / (if rolling_arf_group_target_bits < 0 as f64 {
                    rolling_arf_group_target_bits - 0.000001f64
                } else {
                    rolling_arf_group_target_bits + 0.000001f64
                });
        } else {
            rate_err_factor = 1.0f64
                - bits_off_target as f64
                    / (if total_actual_bits > bits_left {
                        total_actual_bits
                    } else {
                        bits_left
                    }) as f64;
        }
        if (*twopass).bpm_factor != 1.0f64 || (*(*cpi).ppi).lap_enabled != 0 {
            rate_err_factor = 1.0f64 + (rate_err_factor - 1.0f64) / damp_fac;
        }
        rate_err_factor = if min_fac
            > (if max_fac < rate_err_factor {
                max_fac
            } else {
                rate_err_factor
            }) {
            min_fac
        } else if max_fac < rate_err_factor {
            max_fac
        } else {
            rate_err_factor
        };
    }
    if rate_err_factor < 1.0f64 && err_estimate >= 0
        || rate_err_factor > 1.0f64 && err_estimate <= 0
    {
        (*twopass).bpm_factor *= rate_err_factor;
        if rate_err_tol >= 100 {
            (*twopass).bpm_factor = if min_fac
                > (if max_fac < (*twopass).bpm_factor {
                    max_fac
                } else {
                    (*twopass).bpm_factor
                }) {
                min_fac
            } else if max_fac < (*twopass).bpm_factor {
                max_fac
            } else {
                (*twopass).bpm_factor
            };
        } else {
            (*twopass).bpm_factor = if 0.1f64
                > (if 10.0f64 < (*twopass).bpm_factor {
                    10.0f64
                } else {
                    (*twopass).bpm_factor
                }) {
                0.1f64
            } else if 10.0f64 < (*twopass).bpm_factor {
                10.0f64
            } else {
                (*twopass).bpm_factor
            };
        }
    }
}
extern "C-unwind" fn qbpm_enumerator(rate_err_tol: i32, use_smaller_enumerator: bool) -> i32 {
    return (if use_smaller_enumerator as i32 != 0 {
        1050000
    } else {
        1125750
    }) + 300000
        * (if 75
            < (if rate_err_tol - 25 > 0 {
                rate_err_tol - 25
            } else {
                0
            })
        {
            75
        } else {
            if rate_err_tol - 25 > 0 {
                rate_err_tol - 25
            } else {
                0
            }
        })
        / 75;
}
unsafe extern "C-unwind" fn find_qindex_by_rate_with_correction(
    desired_bits_per_mb: u64,
    bit_depth: aom_bit_depth_t,
    error_per_mb: f64,
    lower_qindex_on_static_frame: bool,
    group_weight_factor: f64,
    rate_err_tol: i32,
    best_qindex: i32,
    worst_qindex: i32,
    use_smaller_enumerator: bool,
    inactive_zone: f64,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(best_qindex <= worst_qindex) {
        crate::platform::ferrisma_assert_fail(
            b"best_qindex <= worst_qindex\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pass2_strategy.c\0" as *const u8 as *const core::ffi::c_char,
            330 as u32,
            (::core::mem::transmute::<[u8; 36], [core::ffi::c_char; 36]>(
                *b"find_qindex_by_rate_with_correction\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut low: i32 = best_qindex;
    let mut high: i32 = worst_qindex;
    while low < high {
        let mid: i32 = low + high >> 1;
        let mid_factor: f64 = calc_correction_factor(
            error_per_mb,
            mid,
            inactive_zone,
            lower_qindex_on_static_frame,
        ) as f64;
        let q: f64 = av1_convert_qindex_to_q(mid, bit_depth) as f64;
        let enumerator: i32 = qbpm_enumerator(rate_err_tol, use_smaller_enumerator) as i32;
        let mid_bits_per_mb: u64 =
            (enumerator as f64 * mid_factor * group_weight_factor / q) as u64;
        if mid_bits_per_mb > desired_bits_per_mb {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    return low;
}
unsafe extern "C-unwind" fn get_twopass_worst_quality(
    cpi: *mut AV1_COMP,
    av_frame_err: f64,
    mut inactive_zone: f64,
    av_target_bandwidth: i32,
) -> i32 {
    let rc: *const RATE_CONTROL = &raw mut (*cpi).rc;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let rc_cfg: *const RateControlCfg = &(*oxcf).rc_cfg;
    inactive_zone = fclamp(inactive_zone, 0.0f64, 0.9999f64);
    let use_smaller_enumerator: bool = if (*(*cpi).ppi).p_rc.total_actual_bits == 0 as i64 {
        1
    } else {
        0
    } != 0;
    if av_target_bandwidth <= 0 {
        return (*rc).worst_quality;
    } else {
        let num_mbs: i32 = if (*oxcf).resize_cfg.resize_mode as i32 != RESIZE_NONE as i32 {
            (*cpi).initial_mbs
        } else {
            (*cpi).common.mi_params.MBs
        };
        let active_mbs: i32 = if 1 > num_mbs - (num_mbs as f64 * inactive_zone) as i32 {
            1
        } else {
            num_mbs - (num_mbs as f64 * inactive_zone) as i32
        };
        let av_err_per_mb: f64 = av_frame_err / (1.0f64 - inactive_zone);
        let target_norm_bits_per_mb: u64 =
            ((av_target_bandwidth as u64) << BPER_MB_NORMBITS).wrapping_div(active_mbs as u64);
        let rate_err_tol: i32 = if (*rc_cfg).under_shoot_pct < (*rc_cfg).over_shoot_pct {
            (*rc_cfg).under_shoot_pct
        } else {
            (*rc_cfg).over_shoot_pct
        };
        twopass_update_bpm_factor(cpi, rate_err_tol);
        let baseline_gf_interval: i32 = (*(*cpi).ppi).p_rc.baseline_gf_interval - 1;
        let cur_arf_stats: *const FIRSTPASS_STATS = av1_firstpass_info_peek(
            &raw mut (*(*cpi).ppi).twopass.firstpass_info,
            baseline_gf_interval,
        );
        let mut lower_qindex_on_static_frame: bool = 0 != 0;
        if !cur_arf_stats.is_null() {
            lower_qindex_on_static_frame = (*cur_arf_stats).coded_error < 2 as f64 * av_err_per_mb;
        }
        let mut q: i32 = find_qindex_by_rate_with_correction(
            target_norm_bits_per_mb,
            (*(*cpi).common.seq_params).bit_depth,
            av_err_per_mb,
            lower_qindex_on_static_frame,
            (*(*cpi).ppi).twopass.bpm_factor,
            rate_err_tol,
            (*rc).best_quality,
            (*rc).worst_quality,
            use_smaller_enumerator,
            inactive_zone,
        );
        if (*rc_cfg).mode as u32 == AOM_CQ as i32 as u32 {
            q = if q > (*rc_cfg).cq_level {
                q
            } else {
                (*rc_cfg).cq_level
            };
        }
        return q;
    };
}
pub const INTRA_PART: f64 = 0.005f64;
pub const LOW_SR_DIFF_TRHESH: f64 = 0.01f64;
pub const NCOUNT_FRAME_II_THRESH: f64 = 5.0f64;
pub const LOW_CODED_ERR_PER_MB: f64 = 0.01f64;
unsafe extern "C-unwind" fn get_sr_decay_rate(frame: *const FIRSTPASS_STATS) -> f64 {
    let sr_diff: f64 = (*frame).sr_coded_error - (*frame).coded_error;
    let mut sr_decay: f64 = 1.0f64;
    let mut modified_pct_inter: f64 = 0.;
    let mut modified_pcnt_intra: f64 = 0.;
    modified_pct_inter = (*frame).pcnt_inter;
    if (*frame).coded_error > LOW_CODED_ERR_PER_MB
        && (*frame).intra_error
            / (if (*frame).coded_error < 0 as f64 {
                (*frame).coded_error - 0.000001f64
            } else {
                (*frame).coded_error + 0.000001f64
            })
            < NCOUNT_FRAME_II_THRESH
    {
        modified_pct_inter = (*frame).pcnt_inter - (*frame).pcnt_neutral;
    }
    modified_pcnt_intra = 100 as f64 * (1.0f64 - modified_pct_inter);
    if sr_diff > LOW_SR_DIFF_TRHESH {
        let sr_diff_part: f64 = sr_diff * 0.25f64 / (*frame).intra_error;
        sr_decay = 1.0f64 - sr_diff_part - INTRA_PART * modified_pcnt_intra;
    }
    return if sr_decay > 0.75f64 {
        sr_decay
    } else {
        0.75f64
    };
}
unsafe extern "C-unwind" fn get_zero_motion_factor(frame: *const FIRSTPASS_STATS) -> f64 {
    let zero_motion_pct: f64 = (*frame).pcnt_inter - (*frame).pcnt_motion;
    let sr_decay: f64 = get_sr_decay_rate(frame);
    return if sr_decay < zero_motion_pct {
        sr_decay
    } else {
        zero_motion_pct
    };
}
pub const DEFAULT_ZM_FACTOR: f64 = 0.5f64;
unsafe extern "C-unwind" fn get_prediction_decay_rate(frame_stats: *const FIRSTPASS_STATS) -> f64 {
    let sr_decay_rate: f64 = get_sr_decay_rate(frame_stats) as f64;
    let mut zero_motion_factor: f64 =
        DEFAULT_ZM_FACTOR * ((*frame_stats).pcnt_inter - (*frame_stats).pcnt_motion);
    if zero_motion_factor > 1.0f64 {
        zero_motion_factor = 1.0f64;
    } else if zero_motion_factor < 0.0f64 {
        zero_motion_factor = 0.0f64;
    }
    return if zero_motion_factor > sr_decay_rate + (1.0f64 - sr_decay_rate) * zero_motion_factor {
        zero_motion_factor
    } else {
        sr_decay_rate + (1.0f64 - sr_decay_rate) * zero_motion_factor
    };
}
unsafe extern "C-unwind" fn detect_transition_to_still(
    firstpass_info: *const FIRSTPASS_INFO,
    next_stats_index: i32,
    min_gf_interval: i32,
    frame_interval: i32,
    still_interval: i32,
    loop_decay_rate: f64,
    last_decay_rate: f64,
) -> i32 {
    if frame_interval > min_gf_interval && loop_decay_rate >= 0.999f64 && last_decay_rate < 0.9f64 {
        let stats_left: i32 = av1_firstpass_info_future_count(firstpass_info, next_stats_index);
        if stats_left >= still_interval {
            let mut j: i32 = 0;
            j = 0;
            while j < still_interval {
                let stats: *const FIRSTPASS_STATS =
                    av1_firstpass_info_peek(firstpass_info, next_stats_index + j);
                if (*stats).pcnt_inter - (*stats).pcnt_motion < 0.999f64 {
                    break;
                }
                j += 1;
            }
            return (j == still_interval) as i32;
        }
    }
    return 0;
}
unsafe extern "C-unwind" fn detect_flash(
    twopass: *const TWO_PASS,
    twopass_frame: *const TWO_PASS_FRAME,
    offset: i32,
) -> i32 {
    let next_frame: *const FIRSTPASS_STATS =
        read_frame_stats(twopass, twopass_frame, offset) as *const FIRSTPASS_STATS;
    return (!next_frame.is_null()
        && (*next_frame).pcnt_second_ref > (*next_frame).pcnt_inter
        && (*next_frame).pcnt_second_ref >= 0.5f64) as i32;
}
unsafe extern "C-unwind" fn accumulate_frame_motion_stats(
    stats: *const FIRSTPASS_STATS,
    gf_stats: *mut GF_GROUP_STATS,
    f_w: f64,
    f_h: f64,
) {
    let pct: f64 = (*stats).pcnt_motion;
    (*gf_stats).this_frame_mv_in_out = (*stats).mv_in_out_count * pct;
    (*gf_stats).mv_in_out_accumulator += (*gf_stats).this_frame_mv_in_out;
    (*gf_stats).abs_mv_in_out_accumulator += fabs((*gf_stats).this_frame_mv_in_out);
    if pct > 0.05f64 {
        let mvr_ratio: f64 = fabs((*stats).mvr_abs) as f64
            / (if fabs((*stats).MVr) < 0 as f64 {
                fabs((*stats).MVr) as f64 - 0.000001f64
            } else {
                fabs((*stats).MVr) as f64 + 0.000001f64
            });
        let mvc_ratio: f64 = fabs((*stats).mvc_abs) as f64
            / (if fabs((*stats).MVc) < 0 as f64 {
                fabs((*stats).MVc) as f64 - 0.000001f64
            } else {
                fabs((*stats).MVc) as f64 + 0.000001f64
            });
        (*gf_stats).mv_ratio_accumulator += pct
            * (if mvr_ratio < (*stats).mvr_abs * f_h {
                mvr_ratio
            } else {
                (*stats).mvr_abs * f_h
            });
        (*gf_stats).mv_ratio_accumulator += pct
            * (if mvc_ratio < (*stats).mvc_abs * f_w {
                mvc_ratio
            } else {
                (*stats).mvc_abs * f_w
            });
    }
}
unsafe extern "C-unwind" fn accumulate_this_frame_stats(
    stats: *const FIRSTPASS_STATS,
    mod_frame_err: f64,
    gf_stats: *mut GF_GROUP_STATS,
) {
    (*gf_stats).gf_group_err += mod_frame_err;
    (*gf_stats).gf_group_raw_error += (*stats).coded_error;
    (*gf_stats).gf_group_skip_pct += (*stats).intra_skip_pct;
    (*gf_stats).gf_group_inactive_zone_rows += (*stats).inactive_zone_rows;
}
unsafe extern "C-unwind" fn accumulate_next_frame_stats(
    stats: *const FIRSTPASS_STATS,
    flash_detected: i32,
    frames_since_key: i32,
    cur_idx: i32,
    gf_stats: *mut GF_GROUP_STATS,
    f_w: i32,
    f_h: i32,
) {
    accumulate_frame_motion_stats(stats, gf_stats, f_w as f64, f_h as f64);
    (*gf_stats).avg_sr_coded_error += (*stats).sr_coded_error;
    (*gf_stats).avg_pcnt_second_ref += (*stats).pcnt_second_ref;
    (*gf_stats).avg_new_mv_count += (*stats).new_mv_count;
    (*gf_stats).avg_wavelet_energy += (*stats).frame_avg_wavelet_energy;
    if fabs((*stats).raw_error_stdev) > 0.000001f64 {
        (*gf_stats).non_zero_stdev_count += 1;
        (*gf_stats).avg_raw_err_stdev += (*stats).raw_error_stdev;
    }
    if flash_detected == 0 {
        (*gf_stats).last_loop_decay_rate = (*gf_stats).loop_decay_rate;
        (*gf_stats).loop_decay_rate = get_prediction_decay_rate(stats);
        (*gf_stats).decay_accumulator = (*gf_stats).decay_accumulator * (*gf_stats).loop_decay_rate;
        if frames_since_key + cur_idx - 1 > 1 {
            (*gf_stats).zero_motion_accumulator =
                if (*gf_stats).zero_motion_accumulator < get_zero_motion_factor(stats) {
                    (*gf_stats).zero_motion_accumulator
                } else {
                    get_zero_motion_factor(stats)
                };
        }
    }
}
unsafe extern "C-unwind" fn average_gf_stats(total_frame: i32, gf_stats: *mut GF_GROUP_STATS) {
    if total_frame != 0 {
        (*gf_stats).avg_sr_coded_error /= total_frame as f64;
        (*gf_stats).avg_pcnt_second_ref /= total_frame as f64;
        (*gf_stats).avg_new_mv_count /= total_frame as f64;
        (*gf_stats).avg_wavelet_energy /= total_frame as f64;
    }
    if (*gf_stats).non_zero_stdev_count != 0 {
        (*gf_stats).avg_raw_err_stdev /= (*gf_stats).non_zero_stdev_count as f64;
    }
}
pub const BOOST_FACTOR: f64 = 12.5f64;
unsafe extern "C-unwind" fn baseline_err_per_mb(frame_info: *const FRAME_INFO) -> f64 {
    let screen_area: u32 = ((*frame_info).frame_height * (*frame_info).frame_width) as u32;
    if screen_area <= (640 * 360) as u32 {
        return 500.0f64;
    } else {
        return 1000.0f64;
    };
}
unsafe extern "C-unwind" fn calc_frame_boost(
    p_rc: *const PRIMARY_RATE_CONTROL,
    frame_info: *const FRAME_INFO,
    this_frame: *const FIRSTPASS_STATS,
    this_frame_mv_in_out: f64,
    mut max_boost: f64,
    scale_max_boost: bool,
) -> f64 {
    let mut frame_boost: f64 = 0.;
    let lq: f64 = av1_convert_qindex_to_q(
        (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize],
        (*frame_info).bit_depth,
    ) as f64;
    let boost_q_correction: f64 = if 0.5f64 + lq * 0.015f64 < 1.5f64 {
        0.5f64 + lq * 0.015f64
    } else {
        1.5f64
    };
    let active_area: f64 = calculate_active_area(frame_info, this_frame) as f64;
    frame_boost = (if baseline_err_per_mb(frame_info) * active_area
        > (*this_frame).intra_error * active_area
    {
        baseline_err_per_mb(frame_info) * active_area
    } else {
        (*this_frame).intra_error * active_area
    }) / (if (*this_frame).coded_error < 0 as f64 {
        (*this_frame).coded_error - 0.000001f64
    } else {
        (*this_frame).coded_error + 0.000001f64
    });
    frame_boost = frame_boost * BOOST_FACTOR * boost_q_correction;
    if this_frame_mv_in_out > 0.0f64 {
        frame_boost += frame_boost * (this_frame_mv_in_out * 2.0f64);
        if scale_max_boost {
            max_boost += max_boost * (this_frame_mv_in_out * 2.0f64);
        }
    } else {
        frame_boost += frame_boost * (this_frame_mv_in_out / 2.0f64);
    }
    return if frame_boost < max_boost * boost_q_correction {
        frame_boost
    } else {
        max_boost * boost_q_correction
    };
}
unsafe extern "C-unwind" fn calc_kf_frame_boost(
    p_rc: *const PRIMARY_RATE_CONTROL,
    frame_info: *const FRAME_INFO,
    this_frame: *const FIRSTPASS_STATS,
    sr_accumulator: *mut f64,
    max_boost: f64,
) -> f64 {
    let mut frame_boost: f64 = 0.;
    let lq: f64 = av1_convert_qindex_to_q(
        (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize],
        (*frame_info).bit_depth,
    ) as f64;
    let boost_q_correction: f64 = if 0.50f64 + lq * 0.015f64 < 2.00f64 {
        0.50f64 + lq * 0.015f64
    } else {
        2.00f64
    };
    let active_area: f64 = calculate_active_area(frame_info, this_frame) as f64;
    frame_boost = (if baseline_err_per_mb(frame_info) * active_area
        > (*this_frame).intra_error * active_area
    {
        baseline_err_per_mb(frame_info) * active_area
    } else {
        (*this_frame).intra_error * active_area
    }) / (if ((*this_frame).coded_error + *sr_accumulator) * active_area < 0 as f64 {
        ((*this_frame).coded_error + *sr_accumulator) * active_area - 0.000001f64
    } else {
        ((*this_frame).coded_error + *sr_accumulator) * active_area + 0.000001f64
    });
    *sr_accumulator += (*this_frame).sr_coded_error - (*this_frame).coded_error;
    *sr_accumulator = if 0.0f64 > *sr_accumulator {
        0.0f64
    } else {
        *sr_accumulator
    };
    frame_boost = (frame_boost + 40.0f64) * boost_q_correction;
    return if frame_boost < max_boost * boost_q_correction {
        frame_boost
    } else {
        max_boost * boost_q_correction
    };
}
unsafe extern "C-unwind" fn get_projected_gfu_boost(
    p_rc: *const PRIMARY_RATE_CONTROL,
    gfu_boost: i32,
    frames_to_project: i32,
    num_stats_used_for_gfu_boost: i32,
) -> i32 {
    if num_stats_used_for_gfu_boost >= frames_to_project {
        return gfu_boost;
    }
    let min_boost_factor: f64 = sqrt((*p_rc).baseline_gf_interval as f64);
    let tpl_factor: f64 = av1_get_gfu_boost_projection_factor(
        min_boost_factor,
        MAX_GFUBOOST_FACTOR,
        frames_to_project,
    );
    let tpl_factor_num_stats: f64 = av1_get_gfu_boost_projection_factor(
        min_boost_factor,
        MAX_GFUBOOST_FACTOR,
        num_stats_used_for_gfu_boost,
    );
    let projected_gfu_boost: i32 =
        rint(tpl_factor * gfu_boost as f64 / tpl_factor_num_stats) as i32;
    return projected_gfu_boost;
}
pub const GF_MAX_BOOST: f64 = 90.0f64;
pub const GF_MIN_BOOST: i32 = 50;
pub const MIN_DECAY_FACTOR: f64 = 0.01f64;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_calc_arf_boost")]
pub unsafe extern "C-unwind" fn av1_calc_arf_boost(
    twopass: *const TWO_PASS,
    twopass_frame: *const TWO_PASS_FRAME,
    p_rc: *const PRIMARY_RATE_CONTROL,
    frame_info: *mut FRAME_INFO,
    offset: i32,
    f_frames: i32,
    b_frames: i32,
    num_fpstats_used: *mut i32,
    num_fpstats_required: *mut i32,
    project_gfu_boost: i32,
    scale_max_boost: bool,
) -> i32 {
    let mut i: i32 = 0;
    let mut gf_stats: GF_GROUP_STATS = GF_GROUP_STATS {
        gf_group_err: 0.,
        gf_group_raw_error: 0.,
        gf_group_skip_pct: 0.,
        gf_group_inactive_zone_rows: 0.,
        mv_ratio_accumulator: 0.,
        decay_accumulator: 0.,
        zero_motion_accumulator: 0.,
        loop_decay_rate: 0.,
        last_loop_decay_rate: 0.,
        this_frame_mv_in_out: 0.,
        mv_in_out_accumulator: 0.,
        abs_mv_in_out_accumulator: 0.,
        avg_sr_coded_error: 0.,
        avg_pcnt_second_ref: 0.,
        avg_new_mv_count: 0.,
        avg_wavelet_energy: 0.,
        avg_raw_err_stdev: 0.,
        non_zero_stdev_count: 0,
    };
    init_gf_stats(&raw mut gf_stats);
    let mut boost_score: f64 = NORMAL_BOOST as f64;
    let mut arf_boost: i32 = 0;
    let mut flash_detected: i32 = 0;
    if !num_fpstats_used.is_null() {
        *num_fpstats_used = 0;
    }
    i = 0;
    while i < f_frames {
        let this_frame: *const FIRSTPASS_STATS =
            read_frame_stats(twopass, twopass_frame, i + offset);
        if this_frame.is_null() {
            break;
        }
        accumulate_frame_motion_stats(
            this_frame,
            &raw mut gf_stats,
            (*frame_info).frame_width as f64,
            (*frame_info).frame_height as f64,
        );
        flash_detected = (detect_flash(twopass, twopass_frame, i + offset) != 0
            || detect_flash(twopass, twopass_frame, i + offset + 1) != 0)
            as i32;
        if flash_detected == 0 {
            gf_stats.decay_accumulator *= get_prediction_decay_rate(this_frame);
            gf_stats.decay_accumulator = if gf_stats.decay_accumulator < MIN_DECAY_FACTOR {
                MIN_DECAY_FACTOR
            } else {
                gf_stats.decay_accumulator
            };
        }
        boost_score += gf_stats.decay_accumulator
            * calc_frame_boost(
                p_rc,
                frame_info,
                this_frame,
                gf_stats.this_frame_mv_in_out,
                GF_MAX_BOOST,
                scale_max_boost,
            );
        if !num_fpstats_used.is_null() {
            *num_fpstats_used += 1;
        }
        i += 1;
    }
    arf_boost = boost_score as i32;
    boost_score = 0.0f64;
    init_gf_stats(&raw mut gf_stats);
    i = -1;
    while i >= -b_frames {
        let this_frame_0: *const FIRSTPASS_STATS =
            read_frame_stats(twopass, twopass_frame, i + offset);
        if this_frame_0.is_null() {
            break;
        }
        accumulate_frame_motion_stats(
            this_frame_0,
            &raw mut gf_stats,
            (*frame_info).frame_width as f64,
            (*frame_info).frame_height as f64,
        );
        flash_detected = (detect_flash(twopass, twopass_frame, i + offset) != 0
            || detect_flash(twopass, twopass_frame, i + offset + 1) != 0)
            as i32;
        if flash_detected == 0 {
            gf_stats.decay_accumulator *= get_prediction_decay_rate(this_frame_0);
            gf_stats.decay_accumulator = if gf_stats.decay_accumulator < MIN_DECAY_FACTOR {
                MIN_DECAY_FACTOR
            } else {
                gf_stats.decay_accumulator
            };
        }
        boost_score += gf_stats.decay_accumulator
            * calc_frame_boost(
                p_rc,
                frame_info,
                this_frame_0,
                gf_stats.this_frame_mv_in_out,
                GF_MAX_BOOST,
                scale_max_boost,
            );
        if !num_fpstats_used.is_null() {
            *num_fpstats_used += 1;
        }
        i -= 1;
    }
    arf_boost += boost_score as i32;
    if project_gfu_boost != 0 {
        if cfg!(debug_assertions) as i32 != 0 && num_fpstats_required.is_null() {
            crate::platform::ferrisma_assert_fail(
                b"num_fpstats_required != NULL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/pass2_strategy.c\0" as *const u8
                    as *const core::ffi::c_char,
                816 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"av1_calc_arf_boost\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && num_fpstats_used.is_null() {
            crate::platform::ferrisma_assert_fail(
                b"num_fpstats_used != NULL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/pass2_strategy.c\0" as *const u8
                    as *const core::ffi::c_char,
                817 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"av1_calc_arf_boost\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        *num_fpstats_required = f_frames + b_frames;
        arf_boost =
            get_projected_gfu_boost(p_rc, arf_boost, *num_fpstats_required, *num_fpstats_used);
    }
    if arf_boost < (b_frames + f_frames) * GF_MIN_BOOST {
        arf_boost = (b_frames + f_frames) * GF_MIN_BOOST;
    }
    return arf_boost;
}
unsafe extern "C-unwind" fn calculate_section_intra_ratio(
    begin: *const FIRSTPASS_STATS,
    end: *const FIRSTPASS_STATS,
    section_length: i32,
) -> i32 {
    let mut s: *const FIRSTPASS_STATS = begin;
    let mut intra_error: f64 = 0.0f64;
    let mut coded_error: f64 = 0.0f64;
    let mut i: i32 = 0;
    while s < end && i < section_length {
        intra_error += (*s).intra_error;
        coded_error += (*s).coded_error;
        s = s.offset(1);
        i += 1;
    }
    return (intra_error
        / (if coded_error < 0 as f64 {
            coded_error - 0.000001f64
        } else {
            coded_error + 0.000001f64
        })) as i32;
}
unsafe extern "C-unwind" fn calculate_total_gf_group_bits(
    cpi: *mut AV1_COMP,
    gf_group_err: f64,
) -> i64 {
    let rc: *const RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let twopass: *const TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let max_bits: i32 = frame_max_bits(rc, &raw mut (*cpi).oxcf) as i32;
    let mut total_group_bits: i64 = 0;
    if (*twopass).kf_group_bits > 0 as i64 && (*twopass).kf_group_error_left > 0 as f64 {
        total_group_bits = ((*twopass).kf_group_bits as f64
            * (gf_group_err / (*twopass).kf_group_error_left)) as i64;
    } else {
        total_group_bits = 0 as i64;
    }
    total_group_bits = if total_group_bits < 0 as i64 {
        0 as i64
    } else if total_group_bits > (*twopass).kf_group_bits {
        (*twopass).kf_group_bits
    } else {
        total_group_bits
    };
    if total_group_bits > max_bits as i64 * (*p_rc).baseline_gf_interval as i64 {
        total_group_bits = max_bits as i64 * (*p_rc).baseline_gf_interval as i64;
    }
    return total_group_bits;
}
extern "C-unwind" fn calculate_boost_bits(
    frame_count: i32,
    mut boost: i32,
    total_group_bits: i64,
) -> i32 {
    let mut allocation_chunks: i32 = 0;
    if boost == 0 || total_group_bits <= 0 as i64 {
        return 0;
    }
    if frame_count <= 0 {
        return (if total_group_bits < 2147483647 as i64 {
            total_group_bits
        } else {
            2147483647 as i64
        }) as i32;
    }
    allocation_chunks = frame_count * 100 + boost;
    if boost > 1023 {
        let divisor: i32 = boost >> 10;
        boost /= divisor;
        allocation_chunks /= divisor;
    }
    return if (boost as i64 * total_group_bits / allocation_chunks as i64) as i32 > 0 {
        (boost as i64 * total_group_bits / allocation_chunks as i64) as i32
    } else {
        0
    };
}
extern "C-unwind" fn calculate_boost_factor(
    frame_count: i32,
    bits: i32,
    total_group_bits: i64,
) -> i32 {
    return (100.0f64 * frame_count as f64 * bits as f64 / (total_group_bits - bits as i64) as f64)
        as i32;
}
unsafe extern "C-unwind" fn adjust_boost_bits_for_target_level(
    cpi: *const AV1_COMP,
    rc: *mut RATE_CONTROL,
    mut bits_assigned: i32,
    group_bits: i64,
    frame_type: i32,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let temporal_layer_id: i32 = (*cm).temporal_layer_id;
    let spatial_layer_id: i32 = (*cm).spatial_layer_id;
    let mut index: i32 = 0;
    while index < (*seq_params).operating_points_cnt_minus_1 + 1 {
        if !(is_in_operating_point(
            (*seq_params).operating_point_idc[index as usize],
            temporal_layer_id,
            spatial_layer_id,
        ) == 0)
        {
            let target_level: AV1_LEVEL =
                (*(*cpi).ppi).level_params.target_seq_level_idx[index as usize];
            if !(target_level as i32 >= SEQ_LEVELS as i32) {
                if cfg!(debug_assertions) as i32 != 0 && is_valid_seq_level_idx(target_level) == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"is_valid_seq_level_idx(target_level)\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/pass2_strategy.c\0" as *const u8
                            as *const core::ffi::c_char,
                        944 as u32,
                        (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                            *b"adjust_boost_bits_for_target_level\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                let level_bitrate_limit: f64 = av1_get_max_bitrate_for_level(
                    target_level,
                    (*seq_params).tier[0] as i32,
                    (*seq_params).profile,
                ) as f64;
                let target_bits_per_frame: i32 = (level_bitrate_limit / (*cpi).framerate) as i32;
                if frame_type == 0 {
                    let level_enforced_max_kf_bits: i32 = target_bits_per_frame * 8;
                    if bits_assigned > level_enforced_max_kf_bits {
                        let frames: i32 = (*rc).frames_to_key - 1;
                        (*p_rc).kf_boost =
                            calculate_boost_factor(frames, level_enforced_max_kf_bits, group_bits);
                        bits_assigned = calculate_boost_bits(frames, (*p_rc).kf_boost, group_bits);
                    }
                } else if frame_type == 1 {
                    let level_enforced_max_arf_bits: i32 = target_bits_per_frame * 4;
                    if bits_assigned > level_enforced_max_arf_bits {
                        (*p_rc).gfu_boost = calculate_boost_factor(
                            (*p_rc).baseline_gf_interval,
                            level_enforced_max_arf_bits,
                            group_bits,
                        );
                        bits_assigned = calculate_boost_bits(
                            (*p_rc).baseline_gf_interval,
                            (*p_rc).gfu_boost,
                            group_bits,
                        );
                    }
                } else {
                    if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"0\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/pass2_strategy.c\0" as *const u8
                                as *const core::ffi::c_char,
                            971 as u32,
                            (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                                *b"adjust_boost_bits_for_target_level\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                }
            }
        }
        index += 1;
    }
    return bits_assigned;
}
unsafe extern "C-unwind" fn allocate_gf_group_bits(
    gf_group: *mut GF_GROUP,
    p_rc: *mut PRIMARY_RATE_CONTROL,
    rc: *mut RATE_CONTROL,
    gf_group_bits: i64,
    mut gf_arf_bits: i32,
    key_frame: i32,
    use_arf: i32,
) {
    static layer_fraction: [f64; 7] = [1.0f64, 0.70f64, 0.55f64, 0.60f64, 0.60f64, 1.0f64, 1.0f64];
    let mut total_group_bits: i64 = gf_group_bits;
    let mut base_frame_bits: i32 = 0;
    let gf_group_size: i32 = (*gf_group).size;
    let mut layer_frames: [i32; 7] = [0; 7];
    let frame_index: i32 = (key_frame != 0) as i32;
    if use_arf != 0 {
        total_group_bits -= gf_arf_bits as i64;
    }
    let num_frames: i32 = if 1 > (*p_rc).baseline_gf_interval - ((*rc).frames_since_key == 0) as i32
    {
        1
    } else {
        (*p_rc).baseline_gf_interval - ((*rc).frames_since_key == 0) as i32
    };
    base_frame_bits = (total_group_bits / num_frames as i64) as i32;
    let max_arf_layer: i32 = (*gf_group).max_layer_depth - 1;
    let mut idx: i32 = frame_index;
    while idx < gf_group_size {
        if (*gf_group).update_type[idx as usize] as i32 == ARF_UPDATE as i32
            || (*gf_group).update_type[idx as usize] as i32 == INTNL_ARF_UPDATE as i32
        {
            layer_frames[(*gf_group).layer_depth[idx as usize] as usize] += 1;
        }
        idx += 1;
    }
    let mut i: i32 = 0;
    let mut layer_extra_bits: [i32; 7] = [0; 7];
    if cfg!(debug_assertions) as i32 != 0 && !(max_arf_layer <= 6) {
        crate::platform::ferrisma_assert_fail(
            b"max_arf_layer <= MAX_ARF_LAYERS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pass2_strategy.c\0" as *const u8 as *const core::ffi::c_char,
            1017 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"allocate_gf_group_bits\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    i = 1;
    while i <= max_arf_layer {
        let fraction: f64 = if i == max_arf_layer {
            1.0f64
        } else {
            layer_fraction[i as usize]
        };
        layer_extra_bits[i as usize] = (gf_arf_bits as f64 * fraction
            / (if 1 > layer_frames[i as usize] {
                1
            } else {
                layer_frames[i as usize]
            }) as f64) as i32;
        gf_arf_bits -= (gf_arf_bits as f64 * fraction) as i32;
        i += 1;
    }
    let mut arf_extra_bits: i32 = 0;
    let mut idx_0: i32 = frame_index;
    while idx_0 < gf_group_size {
        match (*gf_group).update_type[idx_0 as usize] as i32 {
            3 | 6 => {
                arf_extra_bits = layer_extra_bits[(*gf_group).layer_depth[idx_0 as usize] as usize];
                (*gf_group).bit_allocation[idx_0 as usize] =
                    if base_frame_bits > i32::MAX - arf_extra_bits {
                        i32::MAX
                    } else {
                        base_frame_bits + arf_extra_bits
                    };
            }
            5 | 4 => {
                (*gf_group).bit_allocation[idx_0 as usize] = 0;
            }
            _ => {
                (*gf_group).bit_allocation[idx_0 as usize] = base_frame_bits;
            }
        }
        idx_0 += 1;
    }
    if gf_group_size < MAX_STATIC_GF_GROUP_LENGTH {
        (*gf_group).bit_allocation[gf_group_size as usize] = 0;
    }
}
#[inline]
extern "C-unwind" fn is_almost_static(
    gf_zero_motion: f64,
    kf_zero_motion: i32,
    is_lap_enabled: i32,
) -> i32 {
    if is_lap_enabled != 0 {
        return (gf_zero_motion >= 0.999f64) as i32;
    } else {
        return (gf_zero_motion >= 0.995f64 && kf_zero_motion >= STATIC_KF_GROUP_THRESH) as i32;
    };
}
pub const ARF_ABS_ZOOM_THRESH: f64 = 4.4f64;
#[inline]
unsafe extern "C-unwind" fn detect_gf_cut(
    cpi: *mut AV1_COMP,
    frame_index: i32,
    cur_start: i32,
    flash_detected: i32,
    active_max_gf_interval: i32,
    active_min_gf_interval: i32,
    gf_stats: *mut GF_GROUP_STATS,
) -> i32 {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mv_ratio_accumulator_thresh: f64 = ((*cm).height + (*cm).width) as f64 / 4.0f64;
    if flash_detected == 0 {
        let index: i32 = ((*cpi).twopass_frame.stats_in)
            .offset_from((*(*twopass).stats_buf_ctx).stats_in_start)
            as isize as i32;
        if detect_transition_to_still(
            &raw mut (*twopass).firstpass_info,
            index,
            (*rc).min_gf_interval,
            frame_index - cur_start,
            5,
            (*gf_stats).loop_decay_rate,
            (*gf_stats).last_loop_decay_rate,
        ) != 0
        {
            return 1;
        }
    }
    if frame_index - cur_start >= active_min_gf_interval
        && (*rc).frames_to_key - frame_index >= (*rc).min_gf_interval
        && frame_index - cur_start & 0x1 != 0
        && flash_detected == 0
        && ((*gf_stats).mv_ratio_accumulator > mv_ratio_accumulator_thresh
            || (*gf_stats).abs_mv_in_out_accumulator > ARF_ABS_ZOOM_THRESH)
    {
        return 1;
    }
    if frame_index - cur_start >= active_max_gf_interval + 1
        && ((*cpi).oxcf.mode as i32 != REALTIME as i32
            || is_almost_static(
                (*gf_stats).zero_motion_accumulator,
                (*twopass).kf_zeromotion_pct,
                (*(*cpi).ppi).lap_enabled,
            ) == 0)
    {
        return 1;
    }
    return 0;
}
unsafe extern "C-unwind" fn is_shorter_gf_interval_better(
    cpi: *mut AV1_COMP,
    frame_params: *const EncodeFrameParams,
) -> i32 {
    if av1_use_tpl_for_extrc(&raw mut (*cpi).ext_ratectrl) as i32 != 0
        || av1_encode_for_extrc(&raw mut (*cpi).ext_ratectrl) as i32 != 0
    {
        return 0;
    }
    let rc: *const RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let gop_length_decision_method: i32 = (*cpi).sf.tpl_sf.gop_length_decision_method;
    let mut shorten_gf_interval: i32 = 0;
    av1_tpl_preload_rc_estimate(
        cpi as *mut AV1_COMP,
        frame_params as *const EncodeFrameParams,
    );
    if gop_length_decision_method == 2 {
        shorten_gf_interval = (((*p_rc).gfu_boost as f64)
            < ((*p_rc).num_stats_used_for_gfu_boost * GF_MIN_BOOST) as f64 * 1.4f64
            && av1_tpl_setup_stats(
                cpi as *mut AV1_COMP,
                3,
                frame_params as *const EncodeFrameParams,
            ) == 0) as i32;
    } else {
        let mut do_complete_tpl: i32 = 1;
        let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
        let is_temporal_filter_enabled: i32 =
            ((*rc).frames_since_key > 0 && (*gf_group).arf_index > -1) as i32;
        if gop_length_decision_method == 1 {
            let gop_length_eval: i32 = av1_tpl_setup_stats(
                cpi as *mut AV1_COMP,
                2,
                frame_params as *const EncodeFrameParams,
            );
            if gop_length_eval != 2 {
                do_complete_tpl = 0;
                shorten_gf_interval = (gop_length_eval == 0) as i32;
            }
        }
        if do_complete_tpl != 0 {
            shorten_gf_interval = (av1_tpl_setup_stats(
                cpi as *mut AV1_COMP,
                1,
                frame_params as *const EncodeFrameParams,
            ) == 0) as i32;
            if is_temporal_filter_enabled != 0 && shorten_gf_interval == 0 {
                (*cpi).skip_tpl_setup_stats = 1;
            }
        }
    }
    return shorten_gf_interval;
}
pub const SMOOTH_FILT_LEN: i32 = 7;
pub const HALF_FILT_LEN: i32 = SMOOTH_FILT_LEN / 2;
pub const WINDOW_SIZE: i32 = 7;
pub const HALF_WIN: i32 = WINDOW_SIZE / 2;
unsafe extern "C-unwind" fn smooth_filter_stats(
    stats: *const FIRSTPASS_STATS,
    start_idx: i32,
    last_idx: i32,
    filt_intra_err: *mut f64,
    filt_coded_err: *mut f64,
) {
    static smooth_filt: [f64; 7] = [
        0.006f64, 0.061f64, 0.242f64, 0.383f64, 0.242f64, 0.061f64, 0.006f64,
    ];
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    i = start_idx;
    while i <= last_idx {
        let mut total_wt: f64 = 0 as f64;
        j = -HALF_FILT_LEN;
        while j <= HALF_FILT_LEN {
            let idx: i32 = clamp(i + j, start_idx, last_idx);
            if !((*stats.offset(idx as isize)).is_flash != 0) {
                *filt_intra_err.offset(i as isize) += smooth_filt[(j + HALF_FILT_LEN) as usize]
                    * (*stats.offset(idx as isize)).intra_error;
                total_wt += smooth_filt[(j + HALF_FILT_LEN) as usize];
            }
            j += 1;
        }
        if total_wt > 0.01f64 {
            *filt_intra_err.offset(i as isize) /= total_wt;
        } else {
            *filt_intra_err.offset(i as isize) = (*stats.offset(i as isize)).intra_error;
        }
        i += 1;
    }
    i = start_idx;
    while i <= last_idx {
        let mut total_wt_0: f64 = 0 as f64;
        j = -HALF_FILT_LEN;
        while j <= HALF_FILT_LEN {
            let idx_0: i32 = clamp(i + j, start_idx, last_idx);
            if !((*stats.offset(idx_0 as isize)).is_flash != 0
                || idx_0 > 0 && (*stats.offset((idx_0 - 1) as isize)).is_flash != 0)
            {
                *filt_coded_err.offset(i as isize) += smooth_filt[(j + HALF_FILT_LEN) as usize]
                    * (*stats.offset(idx_0 as isize)).coded_error;
                total_wt_0 += smooth_filt[(j + HALF_FILT_LEN) as usize];
            }
            j += 1;
        }
        if total_wt_0 > 0.01f64 {
            *filt_coded_err.offset(i as isize) /= total_wt_0;
        } else {
            *filt_coded_err.offset(i as isize) = (*stats.offset(i as isize)).coded_error;
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn get_gradient(
    values: *const f64,
    start: i32,
    last: i32,
    grad: *mut f64,
) {
    if start == last {
        *grad.offset(start as isize) = 0 as f64;
        return;
    }
    let mut i: i32 = start;
    while i <= last {
        let prev: i32 = if i - 1 > start { i - 1 } else { start };
        let next: i32 = if (i + 1) < last { i + 1 } else { last };
        *grad.offset(i as isize) =
            (*values.offset(next as isize) - *values.offset(prev as isize)) / (next - prev) as f64;
        i += 1;
    }
}
unsafe extern "C-unwind" fn find_next_scenecut(
    stats_start: *const FIRSTPASS_STATS,
    first: i32,
    last: i32,
) -> i32 {
    let mut this_ratio: f64 = 0.;
    let mut max_prev_ratio: f64 = 0.;
    let mut max_next_ratio: f64 = 0.;
    let mut max_prev_coded: f64 = 0.;
    let mut max_next_coded: f64 = 0.;
    if last - first == 0 {
        return -1;
    }
    let mut current_block_25: u64;
    let mut i: i32 = first;
    while i <= last {
        if !((*stats_start.offset(i as isize)).is_flash != 0
            || i > 0 && (*stats_start.offset((i - 1) as isize)).is_flash != 0)
        {
            let mut temp_intra: f64 = if (*stats_start.offset(i as isize)).intra_error > 0.01f64 {
                (*stats_start.offset(i as isize)).intra_error
            } else {
                0.01f64
            };
            this_ratio = (*stats_start.offset(i as isize)).coded_error / temp_intra;
            max_prev_ratio = 0 as f64;
            max_prev_coded = 0 as f64;
            let mut j: i32 = if first > i - 7 / 2 { first } else { i - 7 / 2 };
            while j < i {
                if !((*stats_start.offset(j as isize)).is_flash != 0
                    || j > 0 && (*stats_start.offset((j - 1) as isize)).is_flash != 0)
                {
                    temp_intra = if (*stats_start.offset(j as isize)).intra_error > 0.01f64 {
                        (*stats_start.offset(j as isize)).intra_error
                    } else {
                        0.01f64
                    };
                    let temp_ratio: f64 =
                        (*stats_start.offset(j as isize)).coded_error / temp_intra;
                    if temp_ratio > max_prev_ratio {
                        max_prev_ratio = temp_ratio;
                    }
                    if (*stats_start.offset(j as isize)).coded_error > max_prev_coded {
                        max_prev_coded = (*stats_start.offset(j as isize)).coded_error;
                    }
                }
                j += 1;
            }
            max_next_ratio = 0 as f64;
            max_next_coded = 0 as f64;
            let mut j_0: i32 = i + 1;
            while j_0 <= (if (i + 7 / 2) < last { i + 7 / 2 } else { last }) {
                if !((*stats_start.offset(i as isize)).is_flash != 0
                    || i > 0 && (*stats_start.offset((i - 1) as isize)).is_flash != 0)
                {
                    temp_intra = if (*stats_start.offset(j_0 as isize)).intra_error > 0.01f64 {
                        (*stats_start.offset(j_0 as isize)).intra_error
                    } else {
                        0.01f64
                    };
                    let temp_ratio_0: f64 =
                        (*stats_start.offset(j_0 as isize)).coded_error / temp_intra;
                    if temp_ratio_0 > max_next_ratio {
                        max_next_ratio = temp_ratio_0;
                    }
                    if (*stats_start.offset(j_0 as isize)).coded_error > max_next_coded {
                        max_next_coded = (*stats_start.offset(j_0 as isize)).coded_error;
                    }
                }
                j_0 += 1;
            }
            if max_prev_ratio < 0.001f64 && max_next_ratio < 0.001f64 {
                if this_ratio < 0.02f64 {
                    current_block_25 = 0;
                } else {
                    current_block_25 = 1;
                }
            } else {
                let mut max_sr: f64 = (*stats_start.offset(i as isize)).sr_coded_error;
                if i < last {
                    max_sr = if max_sr > (*stats_start.offset((i + 1) as isize)).sr_coded_error {
                        max_sr
                    } else {
                        (*stats_start.offset((i + 1) as isize)).sr_coded_error
                    };
                }
                let max_sr_fr_ratio: f64 = max_sr
                    / (if (*stats_start.offset(i as isize)).coded_error > 0.01f64 {
                        (*stats_start.offset(i as isize)).coded_error
                    } else {
                        0.01f64
                    });
                if max_sr_fr_ratio > 1.2f64 {
                    current_block_25 = 0;
                } else if this_ratio
                    < 2 as f64
                        * (if max_prev_ratio > max_next_ratio {
                            max_prev_ratio
                        } else {
                            max_next_ratio
                        })
                    && (*stats_start.offset(i as isize)).coded_error
                        < 2 as f64
                            * (if max_prev_coded > max_next_coded {
                                max_prev_coded
                            } else {
                                max_next_coded
                            })
                {
                    current_block_25 = 0;
                } else {
                    current_block_25 = 1;
                }
            }
            match current_block_25 {
                0 => {}
                _ => return i,
            }
        }
        i += 1;
    }
    return -1;
}
unsafe extern "C-unwind" fn remove_region(
    mut merge: i32,
    regions: *mut REGIONS,
    num_regions: *mut i32,
    next_region: *mut i32,
) {
    let mut k: i32 = *next_region;
    if cfg!(debug_assertions) as i32 != 0 && !(k < *num_regions) {
        crate::platform::ferrisma_assert_fail(
            b"k < *num_regions\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pass2_strategy.c\0" as *const u8 as *const core::ffi::c_char,
            1312 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"remove_region\0"))
                .as_ptr(),
        );
    } else {
    };
    if *num_regions == 1 {
        *num_regions = 0;
        return;
    }
    if k == 0 {
        merge = 1;
    } else if k == *num_regions - 1 {
        merge = 0;
    }
    let num_merge: i32 = if merge == 2 { 2 } else { 1 };
    match merge {
        0 => {
            (*regions.offset((k - 1) as isize)).last = (*regions.offset(k as isize)).last;
            *next_region = k;
        }
        1 => {
            (*regions.offset((k + 1) as isize)).start = (*regions.offset(k as isize)).start;
            *next_region = k + 1;
        }
        2 => {
            (*regions.offset((k - 1) as isize)).last = (*regions.offset((k + 1) as isize)).last;
            *next_region = k;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/pass2_strategy.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1336 as u32,
                    (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                        *b"remove_region\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    *num_regions -= num_merge;
    k = *next_region - (merge == 1) as i32;
    while k < *num_regions {
        *regions.offset(k as isize) = *regions.offset((k + num_merge) as isize);
        k += 1;
    }
}
unsafe extern "C-unwind" fn insert_region(
    start: i32,
    last: i32,
    type_0: REGION_TYPES,
    regions: *mut REGIONS,
    num_regions: *mut i32,
    cur_region_idx: *mut i32,
) {
    let mut k: i32 = *cur_region_idx;
    let this_region_type: REGION_TYPES = (*regions.offset(k as isize)).type_0;
    let this_region_last: i32 = (*regions.offset(k as isize)).last;
    let num_add: i32 = (start != (*regions.offset(k as isize)).start) as i32
        + (last != (*regions.offset(k as isize)).last) as i32;
    let mut r: i32 = *num_regions - 1;
    while r > k {
        *regions.offset((r + num_add) as isize) = *regions.offset(r as isize);
        r -= 1;
    }
    *num_regions += num_add;
    if start > (*regions.offset(k as isize)).start {
        (*regions.offset(k as isize)).last = start - 1;
        k += 1;
        (*regions.offset(k as isize)).start = start;
    }
    (*regions.offset(k as isize)).type_0 = type_0;
    if last < this_region_last {
        (*regions.offset(k as isize)).last = last;
        k += 1;
        (*regions.offset(k as isize)).start = last + 1;
        (*regions.offset(k as isize)).last = this_region_last;
        (*regions.offset(k as isize)).type_0 = this_region_type;
    } else {
        (*regions.offset(k as isize)).last = this_region_last;
    }
    *cur_region_idx = k;
}
unsafe extern "C-unwind" fn analyze_region(
    stats: *const FIRSTPASS_STATS,
    k: i32,
    regions: *mut REGIONS,
) {
    let mut i: i32 = 0;
    (*regions.offset(k as isize)).avg_cor_coeff = 0 as f64;
    (*regions.offset(k as isize)).avg_sr_fr_ratio = 0 as f64;
    (*regions.offset(k as isize)).avg_intra_err = 0 as f64;
    (*regions.offset(k as isize)).avg_coded_err = 0 as f64;
    let check_first_sr: i32 = (k != 0) as i32;
    i = (*regions.offset(k as isize)).start;
    while i <= (*regions.offset(k as isize)).last {
        if i > (*regions.offset(k as isize)).start || check_first_sr != 0 {
            let num_frames: f64 = ((*regions.offset(k as isize)).last
                - (*regions.offset(k as isize)).start
                + check_first_sr) as f64;
            let max_coded_error: f64 = if (*stats.offset(i as isize)).coded_error
                > (*stats.offset((i - 1) as isize)).coded_error
            {
                (*stats.offset(i as isize)).coded_error
            } else {
                (*stats.offset((i - 1) as isize)).coded_error
            };
            let this_ratio: f64 = (*stats.offset(i as isize)).sr_coded_error
                / (if max_coded_error > 0.001f64 {
                    max_coded_error
                } else {
                    0.001f64
                });
            (*regions.offset(k as isize)).avg_sr_fr_ratio += this_ratio / num_frames;
        }
        (*regions.offset(k as isize)).avg_intra_err += (*stats.offset(i as isize)).intra_error
            / ((*regions.offset(k as isize)).last - (*regions.offset(k as isize)).start + 1) as f64;
        (*regions.offset(k as isize)).avg_coded_err += (*stats.offset(i as isize)).coded_error
            / ((*regions.offset(k as isize)).last - (*regions.offset(k as isize)).start + 1) as f64;
        (*regions.offset(k as isize)).avg_cor_coeff +=
            (if (*stats.offset(i as isize)).cor_coeff > 0.001f64 {
                (*stats.offset(i as isize)).cor_coeff
            } else {
                0.001f64
            }) / ((*regions.offset(k as isize)).last - (*regions.offset(k as isize)).start + 1)
                as f64;
        (*regions.offset(k as isize)).avg_noise_var +=
            (if (*stats.offset(i as isize)).noise_var > 0.001f64 {
                (*stats.offset(i as isize)).noise_var
            } else {
                0.001f64
            }) / ((*regions.offset(k as isize)).last - (*regions.offset(k as isize)).start + 1)
                as f64;
        i += 1;
    }
}
unsafe extern "C-unwind" fn get_region_stats(
    stats: *const FIRSTPASS_STATS,
    regions: *mut REGIONS,
    num_regions: i32,
) {
    let mut k: i32 = 0;
    while k < num_regions {
        analyze_region(stats, k, regions);
        k += 1;
    }
}
unsafe extern "C-unwind" fn find_stable_regions(
    stats: *const FIRSTPASS_STATS,
    grad_coded: *const f64,
    this_start: i32,
    this_last: i32,
    regions: *mut REGIONS,
) -> i32 {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut k: i32 = 0;
    (*regions.offset(k as isize)).start = this_start;
    i = this_start;
    while i <= this_last {
        let mut mean_intra: f64 = 0.001f64;
        let mut var_intra: f64 = 0.001f64;
        let mut mean_coded: f64 = 0.001f64;
        let mut var_coded: f64 = 0.001f64;
        let mut count: i32 = 0;
        j = -HALF_WIN;
        while j <= HALF_WIN {
            let idx: i32 = clamp(i + j, this_start, this_last);
            if !((*stats.offset(idx as isize)).is_flash != 0
                || idx > 0 && (*stats.offset((idx - 1) as isize)).is_flash != 0)
            {
                mean_intra += (*stats.offset(idx as isize)).intra_error;
                var_intra += (*stats.offset(idx as isize)).intra_error
                    * (*stats.offset(idx as isize)).intra_error;
                mean_coded += (*stats.offset(idx as isize)).coded_error;
                var_coded += (*stats.offset(idx as isize)).coded_error
                    * (*stats.offset(idx as isize)).coded_error;
                count += 1;
            }
            j += 1;
        }
        let mut cur_type: REGION_TYPES = STABLE_REGION;
        if count > 0 {
            mean_intra /= count as f64;
            var_intra /= count as f64;
            mean_coded /= count as f64;
            var_coded /= count as f64;
            let is_intra_stable: i32 = (var_intra / (mean_intra * mean_intra) < 1.03f64) as i32;
            let is_coded_stable: i32 = (var_coded / (mean_coded * mean_coded) < 1.04f64
                && fabs(*grad_coded.offset(i as isize)) / mean_coded < 0.05f64
                || mean_coded / mean_intra < 0.05f64) as i32;
            let is_coded_small: i32 = (mean_coded < 0.5f64 * mean_intra) as i32;
            cur_type = (if is_intra_stable != 0 && is_coded_stable != 0 && is_coded_small != 0 {
                STABLE_REGION as i32
            } else {
                HIGH_VAR_REGION as i32
            }) as REGION_TYPES;
        } else {
            cur_type = HIGH_VAR_REGION;
        }
        if i == (*regions.offset(k as isize)).start {
            (*regions.offset(k as isize)).type_0 = cur_type;
        } else if cur_type as u32 != (*regions.offset(k as isize)).type_0 as u32 {
            (*regions.offset(k as isize)).last = i - 1;
            (*regions.offset((k + 1) as isize)).start = i;
            (*regions.offset((k + 1) as isize)).type_0 = cur_type;
            k += 1;
        }
        i += 1;
    }
    (*regions.offset(k as isize)).last = this_last;
    return k + 1;
}
unsafe extern "C-unwind" fn cleanup_regions(regions: *mut REGIONS, num_regions: *mut i32) {
    let mut k: i32 = 0;
    while k < *num_regions {
        if k > 0
            && (*regions.offset((k - 1) as isize)).type_0 as u32
                == (*regions.offset(k as isize)).type_0 as u32
            && (*regions.offset(k as isize)).type_0 as u32 != SCENECUT_REGION as i32 as u32
            || (*regions.offset(k as isize)).last < (*regions.offset(k as isize)).start
        {
            remove_region(0, regions, num_regions, &raw mut k);
        } else {
            k += 1;
        }
    }
}
unsafe extern "C-unwind" fn remove_short_regions(
    regions: *mut REGIONS,
    num_regions: *mut i32,
    type_0: REGION_TYPES,
    length: i32,
) {
    let mut k: i32 = 0;
    while k < *num_regions && *num_regions > 1 {
        if ((*regions.offset(k as isize)).last - (*regions.offset(k as isize)).start + 1) < length
            && (*regions.offset(k as isize)).type_0 as u32 == type_0 as u32
        {
            remove_region(2, regions, num_regions, &raw mut k);
        } else {
            k += 1;
        }
    }
    cleanup_regions(regions, num_regions);
}
unsafe extern "C-unwind" fn adjust_unstable_region_bounds(
    stats: *const FIRSTPASS_STATS,
    regions: *mut REGIONS,
    num_regions: *mut i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut k: i32 = 0;
    remove_short_regions(regions, num_regions, STABLE_REGION, HALF_WIN);
    remove_short_regions(regions, num_regions, HIGH_VAR_REGION, HALF_WIN);
    get_region_stats(stats, regions, *num_regions);
    k = 0;
    while k < *num_regions {
        if !((*regions.offset(k as isize)).type_0 as u32 == STABLE_REGION as i32 as u32) {
            if k > 0 {
                let mut avg_intra_err: f64 = 0 as f64;
                let starti: i32 = if (*regions.offset((k - 1) as isize)).last - 7 + 1
                    > (*regions.offset((k - 1) as isize)).start + 1
                {
                    (*regions.offset((k - 1) as isize)).last - 7 + 1
                } else {
                    (*regions.offset((k - 1) as isize)).start + 1
                };
                let lasti: i32 = (*regions.offset((k - 1) as isize)).last;
                let mut counti: i32 = 0;
                i = starti;
                while i <= lasti {
                    avg_intra_err += (*stats.offset(i as isize)).intra_error;
                    counti += 1;
                    i += 1;
                }
                if counti > 0 {
                    avg_intra_err = if avg_intra_err / counti as f64 > 0.001f64 {
                        avg_intra_err / counti as f64
                    } else {
                        0.001f64
                    };
                    let mut count_coded: i32 = 0;
                    let count_grad: i32 = 0;
                    j = lasti + 1;
                    while j <= (*regions.offset(k as isize)).last {
                        let intra_close: i32 =
                            (fabs((*stats.offset(j as isize)).intra_error - avg_intra_err)
                                / avg_intra_err
                                < 0.1f64) as i32;
                        let coded_small: i32 = ((*stats.offset(j as isize)).coded_error
                            / avg_intra_err
                            < 0.1f64) as i32;
                        let coeff_close: i32 =
                            ((*stats.offset(j as isize)).cor_coeff > 0.995f64) as i32;
                        if coeff_close == 0 || coded_small == 0 {
                            count_coded -= 1;
                        }
                        if !(intra_close != 0 && count_coded >= 0 && count_grad >= 0) {
                            break;
                        }
                        (*regions.offset((k - 1) as isize)).last = j;
                        (*regions.offset(k as isize)).start = j + 1;
                        j += 1;
                    }
                }
            }
            if k < *num_regions - 1 {
                let mut avg_intra_err_0: f64 = 0 as f64;
                let starti_0: i32 = (*regions.offset((k + 1) as isize)).start;
                let lasti_0: i32 = if ((*regions.offset((k + 1) as isize)).last - 1)
                    < (*regions.offset((k + 1) as isize)).start + 7 - 1
                {
                    (*regions.offset((k + 1) as isize)).last - 1
                } else {
                    (*regions.offset((k + 1) as isize)).start + 7 - 1
                };
                let mut counti_0: i32 = 0;
                i = starti_0;
                while i <= lasti_0 {
                    avg_intra_err_0 += (*stats.offset(i as isize)).intra_error;
                    counti_0 += 1;
                    i += 1;
                }
                if counti_0 > 0 {
                    avg_intra_err_0 = if avg_intra_err_0 / counti_0 as f64 > 0.001f64 {
                        avg_intra_err_0 / counti_0 as f64
                    } else {
                        0.001f64
                    };
                    let mut count_coded_0: i32 = 1;
                    let count_grad_0: i32 = 1;
                    j = starti_0 - 1;
                    while j >= (*regions.offset(k as isize)).start {
                        let intra_close_0: i32 =
                            (fabs((*stats.offset(j as isize)).intra_error - avg_intra_err_0)
                                / avg_intra_err_0
                                < 0.1f64) as i32;
                        let coded_small_0: i32 = ((*stats.offset((j + 1) as isize)).coded_error
                            / avg_intra_err_0
                            < 0.1f64) as i32;
                        let coeff_close_0: i32 =
                            ((*stats.offset(j as isize)).cor_coeff > 0.995f64) as i32;
                        if coeff_close_0 == 0 || coded_small_0 == 0 {
                            count_coded_0 -= 1;
                        }
                        if !(intra_close_0 != 0 && count_coded_0 >= 0 && count_grad_0 >= 0) {
                            break;
                        }
                        (*regions.offset((k + 1) as isize)).start = j;
                        (*regions.offset(k as isize)).last = j - 1;
                        j -= 1;
                    }
                }
            }
        }
        k += 1;
    }
    cleanup_regions(regions, num_regions);
    remove_short_regions(regions, num_regions, HIGH_VAR_REGION, HALF_WIN);
    get_region_stats(stats, regions, *num_regions);
    k = 0;
    while k < *num_regions && *num_regions > 1 {
        if (*regions.offset(k as isize)).type_0 as u32 == STABLE_REGION as i32 as u32
            && ((*regions.offset(k as isize)).last - (*regions.offset(k as isize)).start + 1)
                < 2 * WINDOW_SIZE
            && (k > 0
                && ((*regions.offset(k as isize)).avg_coded_err
                    > (*regions.offset((k - 1) as isize)).avg_coded_err * 1.01f64
                    || (*regions.offset(k as isize)).avg_cor_coeff
                        < (*regions.offset((k - 1) as isize)).avg_cor_coeff * 0.999f64)
                && (k < *num_regions - 1
                    && ((*regions.offset(k as isize)).avg_coded_err
                        > (*regions.offset((k + 1) as isize)).avg_coded_err * 1.01f64
                        || (*regions.offset(k as isize)).avg_cor_coeff
                            < (*regions.offset((k + 1) as isize)).avg_cor_coeff * 0.999f64)))
        {
            remove_region(2, regions, num_regions, &raw mut k);
            analyze_region(stats, k - 1, regions);
        } else if (*regions.offset(k as isize)).type_0 as u32 == HIGH_VAR_REGION as i32 as u32
            && ((*regions.offset(k as isize)).last - (*regions.offset(k as isize)).start + 1)
                < 2 * WINDOW_SIZE
            && (k > 0
                && ((*regions.offset(k as isize)).avg_coded_err
                    < (*regions.offset((k - 1) as isize)).avg_coded_err * 0.99f64
                    || (*regions.offset(k as isize)).avg_cor_coeff
                        > (*regions.offset((k - 1) as isize)).avg_cor_coeff * 1.001f64)
                && (k < *num_regions - 1
                    && ((*regions.offset(k as isize)).avg_coded_err
                        < (*regions.offset((k + 1) as isize)).avg_coded_err * 0.99f64
                        || (*regions.offset(k as isize)).avg_cor_coeff
                            > (*regions.offset((k + 1) as isize)).avg_cor_coeff * 1.001f64)))
        {
            remove_region(2, regions, num_regions, &raw mut k);
            analyze_region(stats, k - 1, regions);
        } else {
            k += 1;
        }
    }
    remove_short_regions(regions, num_regions, STABLE_REGION, WINDOW_SIZE);
    remove_short_regions(regions, num_regions, HIGH_VAR_REGION, HALF_WIN);
}
unsafe extern "C-unwind" fn find_blending_regions(
    stats: *const FIRSTPASS_STATS,
    regions: *mut REGIONS,
    num_regions: *mut i32,
) {
    let mut i: i32 = 0;
    let mut k: i32 = 0;
    let mut count_stable: i32 = 0;
    while k < *num_regions {
        if (*regions.offset(k as isize)).type_0 as u32 == STABLE_REGION as i32 as u32 {
            k += 1;
            count_stable += 1;
        } else {
            let mut dir: i32 = 0;
            let mut start: i32 = 0;
            let mut last: i32 = 0;
            i = (*regions.offset(k as isize)).start;
            while i <= (*regions.offset(k as isize)).last {
                if !(k == 0 && i == (*regions.offset(k as isize)).start) {
                    if !((*stats.offset(i as isize)).is_flash != 0
                        || i > 0 && (*stats.offset((i - 1) as isize)).is_flash != 0)
                    {
                        let grad: f64 = (*stats.offset(i as isize)).intra_error
                            - (*stats.offset((i - 1) as isize)).intra_error;
                        let large_change: i32 = (fabs(grad)
                            / (if (*stats.offset(i as isize)).intra_error > 0.01f64 {
                                (*stats.offset(i as isize)).intra_error
                            } else {
                                0.01f64
                            })
                            > 0.05f64) as i32;
                        let mut this_dir: i32 = 0;
                        if large_change != 0 {
                            this_dir = if grad > 0 as f64 { 1 } else { -1 };
                        }
                        if !(dir == this_dir) {
                            if dir != 0 {
                                last = i - 1;
                                insert_region(
                                    start,
                                    last,
                                    BLENDING_REGION,
                                    regions,
                                    num_regions,
                                    &raw mut k,
                                );
                            }
                            dir = this_dir;
                            if k == 0 && i == (*regions.offset(k as isize)).start + 1 {
                                start = i - 1;
                            } else {
                                start = i;
                            }
                        }
                    }
                }
                i += 1;
            }
            if dir != 0 {
                last = (*regions.offset(k as isize)).last;
                insert_region(
                    start,
                    last,
                    BLENDING_REGION,
                    regions,
                    num_regions,
                    &raw mut k,
                );
            }
            k += 1;
        }
    }
    get_region_stats(stats, regions, *num_regions);
    k = 0;
    while k < *num_regions {
        if !((*regions.offset(k as isize)).type_0 as u32 != BLENDING_REGION as i32 as u32) {
            if (*regions.offset(k as isize)).last == (*regions.offset(k as isize)).start
                || (*regions.offset(k as isize)).avg_cor_coeff < 0.6f64
                || count_stable == 0
            {
                (*regions.offset(k as isize)).type_0 = HIGH_VAR_REGION;
            }
        }
        k += 1;
    }
    get_region_stats(stats, regions, *num_regions);
    k = 1;
    while k < *num_regions {
        if k < *num_regions - 1
            && (*regions.offset(k as isize)).type_0 as u32 == HIGH_VAR_REGION as i32 as u32
        {
            if (*regions.offset((k - 1) as isize)).type_0 as u32 == BLENDING_REGION as i32 as u32
                && (*regions.offset((k + 1) as isize)).type_0 as u32
                    == BLENDING_REGION as i32 as u32
                && (*regions.offset(k as isize)).last - (*regions.offset(k as isize)).start < 3
            {
                let prev_dir: i32 = if (*stats
                    .offset((*regions.offset((k - 1) as isize)).last as isize))
                .intra_error
                    - (*stats.offset(((*regions.offset((k - 1) as isize)).last - 1) as isize))
                        .intra_error
                    > 0 as f64
                {
                    1
                } else {
                    -1
                };
                let next_dir: i32 = if (*stats
                    .offset((*regions.offset((k + 1) as isize)).last as isize))
                .intra_error
                    - (*stats.offset(((*regions.offset((k + 1) as isize)).last - 1) as isize))
                        .intra_error
                    > 0 as f64
                {
                    1
                } else {
                    -1
                };
                if prev_dir < 0 && next_dir > 0 {
                    let ratio_thres: f64 = (if (*regions.offset((k - 1) as isize)).avg_sr_fr_ratio
                        < (*regions.offset((k + 1) as isize)).avg_sr_fr_ratio
                    {
                        (*regions.offset((k - 1) as isize)).avg_sr_fr_ratio
                    } else {
                        (*regions.offset((k + 1) as isize)).avg_sr_fr_ratio
                    }) * 0.95f64;
                    if (*regions.offset(k as isize)).avg_sr_fr_ratio > ratio_thres {
                        (*regions.offset(k as isize)).type_0 = BLENDING_REGION;
                        remove_region(2, regions, num_regions, &raw mut k);
                        analyze_region(stats, k - 1, regions);
                        continue;
                    }
                }
            }
        }
        if (*regions.offset((k - 1) as isize)).type_0 as u32 == BLENDING_REGION as i32 as u32
            && (*regions.offset(k as isize)).type_0 as u32 == BLENDING_REGION as i32 as u32
        {
            let prev_dir_0: i32 =
                if (*stats.offset((*regions.offset((k - 1) as isize)).last as isize)).intra_error
                    - (*stats.offset(((*regions.offset((k - 1) as isize)).last - 1) as isize))
                        .intra_error
                    > 0 as f64
                {
                    1
                } else {
                    -1
                };
            let next_dir_0: i32 = if (*stats.offset((*regions.offset(k as isize)).last as isize))
                .intra_error
                - (*stats.offset(((*regions.offset(k as isize)).last - 1) as isize)).intra_error
                > 0 as f64
            {
                1
            } else {
                -1
            };
            let total_length: i32 =
                (*regions.offset(k as isize)).last - (*regions.offset((k - 1) as isize)).start + 1;
            if total_length < 4 {
                (*regions.offset((k - 1) as isize)).type_0 = HIGH_VAR_REGION;
                k += 1;
                continue;
            } else {
                let mut to_merge: i32 = 0;
                if prev_dir_0 < 0 && next_dir_0 > 0 {
                    let prev_length: f64 = ((*regions.offset((k - 1) as isize)).last
                        - (*regions.offset((k - 1) as isize)).start
                        + 1) as f64;
                    let mut last_ratio: f64 = 0.;
                    let mut ratio_thres_0: f64 = 0.;
                    if prev_length < 2.01f64 {
                        let max_coded_error: f64 = if (*stats
                            .offset((*regions.offset((k - 1) as isize)).last as isize))
                        .coded_error
                            > (*stats
                                .offset(((*regions.offset((k - 1) as isize)).last - 1) as isize))
                            .coded_error
                        {
                            (*stats.offset((*regions.offset((k - 1) as isize)).last as isize))
                                .coded_error
                        } else {
                            (*stats.offset(((*regions.offset((k - 1) as isize)).last - 1) as isize))
                                .coded_error
                        };
                        last_ratio = (*stats
                            .offset((*regions.offset((k - 1) as isize)).last as isize))
                        .sr_coded_error
                            / (if max_coded_error > 0.001f64 {
                                max_coded_error
                            } else {
                                0.001f64
                            });
                        ratio_thres_0 = (*regions.offset(k as isize)).avg_sr_fr_ratio * 0.95f64;
                    } else {
                        let max_coded_error_0: f64 = if (*stats
                            .offset((*regions.offset((k - 1) as isize)).last as isize))
                        .coded_error
                            > (*stats
                                .offset(((*regions.offset((k - 1) as isize)).last - 1) as isize))
                            .coded_error
                        {
                            (*stats.offset((*regions.offset((k - 1) as isize)).last as isize))
                                .coded_error
                        } else {
                            (*stats.offset(((*regions.offset((k - 1) as isize)).last - 1) as isize))
                                .coded_error
                        };
                        last_ratio = (*stats
                            .offset((*regions.offset((k - 1) as isize)).last as isize))
                        .sr_coded_error
                            / (if max_coded_error_0 > 0.001f64 {
                                max_coded_error_0
                            } else {
                                0.001f64
                            });
                        let prev_ratio: f64 = ((*regions.offset((k - 1) as isize)).avg_sr_fr_ratio
                            * prev_length
                            - last_ratio)
                            / (prev_length - 1.0f64);
                        ratio_thres_0 =
                            (if prev_ratio < (*regions.offset(k as isize)).avg_sr_fr_ratio {
                                prev_ratio
                            } else {
                                (*regions.offset(k as isize)).avg_sr_fr_ratio
                            }) * 0.95f64;
                    }
                    if last_ratio > ratio_thres_0 {
                        to_merge = 1;
                    }
                }
                if to_merge != 0 {
                    remove_region(0, regions, num_regions, &raw mut k);
                    analyze_region(stats, k - 1, regions);
                    continue;
                } else {
                    let mut prev_k: i32 = k - 1;
                    insert_region(
                        (*regions.offset(prev_k as isize)).last,
                        (*regions.offset(prev_k as isize)).last,
                        HIGH_VAR_REGION,
                        regions,
                        num_regions,
                        &raw mut prev_k,
                    );
                    analyze_region(stats, prev_k, regions);
                    k = prev_k + 1;
                    analyze_region(stats, k, regions);
                }
            }
        }
        k += 1;
    }
    cleanup_regions(regions, num_regions);
}
unsafe extern "C-unwind" fn cleanup_blendings(regions: *mut REGIONS, num_regions: *mut i32) {
    let mut k: i32 = 0;
    while k < *num_regions && *num_regions > 1 {
        let is_short_blending: i32 = ((*regions.offset(k as isize)).type_0 as u32
            == BLENDING_REGION as i32 as u32
            && ((*regions.offset(k as isize)).last - (*regions.offset(k as isize)).start + 1) < 5)
            as i32;
        let is_short_hv: i32 = ((*regions.offset(k as isize)).type_0 as u32
            == HIGH_VAR_REGION as i32 as u32
            && ((*regions.offset(k as isize)).last - (*regions.offset(k as isize)).start + 1) < 5)
            as i32;
        let has_stable_neighbor: i32 = (k > 0
            && (*regions.offset((k - 1) as isize)).type_0 as u32 == STABLE_REGION as i32 as u32
            || k < *num_regions - 1
                && (*regions.offset((k + 1) as isize)).type_0 as u32 == STABLE_REGION as i32 as u32)
            as i32;
        let has_blend_neighbor: i32 = (k > 0
            && (*regions.offset((k - 1) as isize)).type_0 as u32 == BLENDING_REGION as i32 as u32
            || k < *num_regions - 1
                && (*regions.offset((k + 1) as isize)).type_0 as u32
                    == BLENDING_REGION as i32 as u32) as i32;
        let total_neighbors: i32 = (k > 0) as i32 + (k < *num_regions - 1) as i32;
        if is_short_blending != 0
            || is_short_hv != 0 && has_stable_neighbor + has_blend_neighbor >= total_neighbors
        {
            let mut merge: i32 = 0;
            let prev_diff: f64 = if k > 0 {
                fabs(
                    (*regions.offset(k as isize)).avg_cor_coeff
                        - (*regions.offset((k - 1) as isize)).avg_cor_coeff,
                )
            } else {
                1 as f64
            };
            let next_diff: f64 = if k < *num_regions - 1 {
                fabs(
                    (*regions.offset(k as isize)).avg_cor_coeff
                        - (*regions.offset((k + 1) as isize)).avg_cor_coeff,
                )
            } else {
                1 as f64
            };
            merge = (prev_diff > next_diff) as i32;
            remove_region(merge, regions, num_regions, &raw mut k);
        } else {
            k += 1;
        }
    }
    cleanup_regions(regions, num_regions);
}
unsafe extern "C-unwind" fn free_firstpass_stats_buffers(
    temp_regions: *mut REGIONS,
    filt_intra_err: *mut f64,
    filt_coded_err: *mut f64,
    grad_coded: *mut f64,
) {
    aom_free(temp_regions as *mut core::ffi::c_void);
    aom_free(filt_intra_err as *mut core::ffi::c_void);
    aom_free(filt_coded_err as *mut core::ffi::c_void);
    aom_free(grad_coded as *mut core::ffi::c_void);
}
unsafe extern "C-unwind" fn identify_regions(
    stats_start: *const FIRSTPASS_STATS,
    total_frames: i32,
    offset: i32,
    regions: *mut REGIONS,
    total_regions: *mut i32,
) -> i32 {
    let mut k: i32 = 0;
    if total_frames <= 1 {
        return 0;
    }
    let temp_regions: *mut REGIONS = aom_malloc(
        (total_frames as usize).wrapping_mul(::core::mem::size_of::<REGIONS>() as usize),
    ) as *mut REGIONS;
    let filt_intra_err: *mut f64 = aom_calloc(
        total_frames as usize,
        ::core::mem::size_of::<f64>() as usize,
    ) as *mut f64;
    let filt_coded_err: *mut f64 = aom_calloc(
        total_frames as usize,
        ::core::mem::size_of::<f64>() as usize,
    ) as *mut f64;
    let grad_coded: *mut f64 = aom_calloc(
        total_frames as usize,
        ::core::mem::size_of::<f64>() as usize,
    ) as *mut f64;
    if !(!temp_regions.is_null()
        && !filt_intra_err.is_null()
        && !filt_coded_err.is_null()
        && !grad_coded.is_null())
    {
        free_firstpass_stats_buffers(temp_regions, filt_intra_err, filt_coded_err, grad_coded);
        return -1;
    }
    memset(
        temp_regions as *mut core::ffi::c_void,
        0,
        (total_frames as usize).wrapping_mul(::core::mem::size_of::<REGIONS>() as usize),
    );
    let mut cur_region: i32 = 0;
    let mut this_start: i32 = 0;
    let mut this_last: i32 = 0;
    let mut next_scenecut: i32 = -1;
    loop {
        next_scenecut = find_next_scenecut(stats_start, this_start, total_frames - 1);
        this_last = if next_scenecut >= 0 {
            next_scenecut - 1
        } else {
            total_frames - 1
        };
        smooth_filter_stats(
            stats_start,
            this_start,
            this_last,
            filt_intra_err,
            filt_coded_err,
        );
        get_gradient(filt_coded_err, this_start, this_last, grad_coded);
        let mut num_regions: i32 =
            find_stable_regions(stats_start, grad_coded, this_start, this_last, temp_regions);
        adjust_unstable_region_bounds(stats_start, temp_regions, &raw mut num_regions);
        get_region_stats(stats_start, temp_regions, num_regions);
        find_blending_regions(stats_start, temp_regions, &raw mut num_regions);
        cleanup_blendings(temp_regions, &raw mut num_regions);
        k = 0;
        while k < num_regions {
            if (*temp_regions.offset(k as isize)).type_0 as u32 != STABLE_REGION as i32 as u32 {
                k += 1;
            } else {
                let start: i32 = (*temp_regions.offset(k as isize)).start;
                let last: i32 = (*temp_regions.offset(k as isize)).last;
                let mut i: i32 = start;
                while i <= last {
                    if (*stats_start.offset(i as isize)).is_flash != 0 {
                        insert_region(
                            i,
                            i,
                            HIGH_VAR_REGION,
                            temp_regions,
                            &raw mut num_regions,
                            &raw mut k,
                        );
                    }
                    i += 1;
                }
                k += 1;
            }
        }
        cleanup_regions(temp_regions, &raw mut num_regions);
        k = 0;
        while k < num_regions {
            if (*temp_regions.offset(k as isize)).last < (*temp_regions.offset(k as isize)).start
                && k == num_regions - 1
            {
                num_regions -= 1;
                break;
            } else {
                *regions.offset((k + cur_region) as isize) = *temp_regions.offset(k as isize);
                k += 1;
            }
        }
        cur_region += num_regions;
        if next_scenecut > -1 {
            (*regions.offset(cur_region as isize)).type_0 = SCENECUT_REGION;
            (*regions.offset(cur_region as isize)).start = next_scenecut;
            (*regions.offset(cur_region as isize)).last = next_scenecut;
            cur_region += 1;
            this_start = next_scenecut + 1;
        }
        if !(next_scenecut >= 0) {
            break;
        }
    }
    *total_regions = cur_region;
    get_region_stats(stats_start, regions, *total_regions);
    k = 0;
    while k < *total_regions {
        if !((*regions.offset(k as isize)).type_0 as u32 != SCENECUT_REGION as i32 as u32
            || (*regions.offset(k as isize)).avg_cor_coeff
                * (1 as f64
                    - (*stats_start.offset((*regions.offset(k as isize)).start as isize))
                        .noise_var
                        / (*regions.offset(k as isize)).avg_intra_err)
                < 0.8f64)
        {
            (*regions.offset(k as isize)).type_0 = HIGH_VAR_REGION;
        }
        k += 1;
    }
    cleanup_regions(regions, total_regions);
    get_region_stats(stats_start, regions, *total_regions);
    k = 0;
    while k < *total_regions {
        (*regions.offset(k as isize)).start += offset;
        (*regions.offset(k as isize)).last += offset;
        k += 1;
    }
    free_firstpass_stats_buffers(temp_regions, filt_intra_err, filt_coded_err, grad_coded);
    return 0;
}
unsafe extern "C-unwind" fn find_regions_index(
    regions: *const REGIONS,
    num_regions: i32,
    frame_idx: i32,
) -> i32 {
    let mut k: i32 = 0;
    while k < num_regions {
        if (*regions.offset(k as isize)).start <= frame_idx
            && (*regions.offset(k as isize)).last >= frame_idx
        {
            return k;
        }
        k += 1;
    }
    return -1;
}
unsafe extern "C-unwind" fn calculate_gf_length(
    cpi: *mut AV1_COMP,
    max_gop_length: i32,
    mut max_intervals: i32,
) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let mut next_frame: FIRSTPASS_STATS = FIRSTPASS_STATS {
        frame: 0.,
        weight: 0.,
        intra_error: 0.,
        frame_avg_wavelet_energy: 0.,
        coded_error: 0.,
        sr_coded_error: 0.,
        lt_coded_error: 0.,
        pcnt_inter: 0.,
        pcnt_motion: 0.,
        pcnt_second_ref: 0.,
        pcnt_neutral: 0.,
        intra_skip_pct: 0.,
        inactive_zone_rows: 0.,
        inactive_zone_cols: 0.,
        MVr: 0.,
        mvr_abs: 0.,
        MVc: 0.,
        mvc_abs: 0.,
        MVrv: 0.,
        MVcv: 0.,
        mv_in_out_count: 0.,
        new_mv_count: 0.,
        duration: 0.,
        count: 0.,
        raw_error_stdev: 0.,
        is_flash: 0,
        noise_var: 0.,
        cor_coeff: 0.,
        log_intra_error: 0.,
        log_coded_error: 0.,
    };
    let start_pos: *const FIRSTPASS_STATS = (*cpi).twopass_frame.stats_in;
    let stats: *const FIRSTPASS_STATS =
        start_pos.offset(-(((*rc).frames_since_key == 0) as i32 as isize));
    let f_w: i32 = (*cpi).common.width;
    let f_h: i32 = (*cpi).common.height;
    let mut i: i32 = 0;
    let mut flash_detected: i32 = 0;
    memset(
        &raw mut next_frame as *mut FIRSTPASS_STATS as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<FIRSTPASS_STATS>() as usize,
    );
    if has_no_stats_stage(cpi) != 0 {
        i = 0;
        while i < MAX_NUM_GF_INTERVALS {
            (*p_rc).gf_intervals[i as usize] = if (*rc).max_gf_interval < max_gop_length {
                (*rc).max_gf_interval
            } else {
                max_gop_length
            };
            i += 1;
        }
        (*p_rc).cur_gf_index = 0;
        (*rc).intervals_till_gf_calculate_due = MAX_NUM_GF_INTERVALS;
        return;
    }
    let active_min_gf_interval: i32 = (*rc).min_gf_interval;
    let active_max_gf_interval: i32 = if (*rc).max_gf_interval < max_gop_length {
        (*rc).max_gf_interval
    } else {
        max_gop_length
    };
    let min_shrink_int: i32 = if 6 > active_min_gf_interval {
        6
    } else {
        active_min_gf_interval
    };
    i = ((*rc).frames_since_key == 0) as i32;
    max_intervals = if (*(*cpi).ppi).lap_enabled != 0 {
        1
    } else {
        max_intervals
    };
    let mut count_cuts: i32 = 1;
    let mut cur_start: i32 = -1 + ((*(*cpi).ppi).gf_state.arf_gf_boost_lst == 0) as i32;
    let mut cur_last: i32 = 0;
    let mut cut_pos: [i32; 16] = [-1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let mut cut_here: i32 = 0;
    let mut gf_stats: GF_GROUP_STATS = GF_GROUP_STATS {
        gf_group_err: 0.,
        gf_group_raw_error: 0.,
        gf_group_skip_pct: 0.,
        gf_group_inactive_zone_rows: 0.,
        mv_ratio_accumulator: 0.,
        decay_accumulator: 0.,
        zero_motion_accumulator: 0.,
        loop_decay_rate: 0.,
        last_loop_decay_rate: 0.,
        this_frame_mv_in_out: 0.,
        mv_in_out_accumulator: 0.,
        abs_mv_in_out_accumulator: 0.,
        avg_sr_coded_error: 0.,
        avg_pcnt_second_ref: 0.,
        avg_new_mv_count: 0.,
        avg_wavelet_energy: 0.,
        avg_raw_err_stdev: 0.,
        non_zero_stdev_count: 0,
    };
    init_gf_stats(&raw mut gf_stats);
    while count_cuts < max_intervals + 1 {
        if i >= (*rc).frames_to_key {
            cut_here = 2;
        } else if i - cur_start >= (*rc).static_scene_max_gf_interval {
            cut_here = 1;
        } else if libc::EOF
            == input_stats(twopass, &raw mut (*cpi).twopass_frame, &raw mut next_frame)
        {
            cut_here = 2;
        } else {
            flash_detected = detect_flash(twopass, &raw mut (*cpi).twopass_frame, 0);
            accumulate_next_frame_stats(
                &raw mut next_frame,
                flash_detected,
                (*rc).frames_since_key,
                i,
                &raw mut gf_stats,
                f_w,
                f_h,
            );
            cut_here = detect_gf_cut(
                cpi,
                i,
                cur_start,
                flash_detected,
                active_max_gf_interval,
                active_min_gf_interval,
                &raw mut gf_stats,
            );
        }
        if cut_here != 0 {
            cur_last = i - 1;
            let ori_last: i32 = cur_last;
            let offset: i32 = (*rc).frames_since_key - (*p_rc).regions_offset;
            let regions: *mut REGIONS = ((*p_rc).regions).as_mut_ptr();
            let num_regions: i32 = (*p_rc).num_regions;
            let mut scenecut_idx: i32 = -1;
            if cur_last - cur_start <= active_max_gf_interval && cur_last > cur_start {
                let mut k_start: i32 = find_regions_index(regions, num_regions, cur_start + offset);
                let k_last: i32 = find_regions_index(regions, num_regions, cur_last + offset);
                if cur_start + offset == 0 {
                    k_start = 0;
                }
                let mut r: i32 = k_start + 1;
                while r <= k_last {
                    if (*regions.offset(r as isize)).type_0 as u32 == SCENECUT_REGION as i32 as u32
                        && (*regions.offset(r as isize)).last - offset - cur_start
                            > active_min_gf_interval
                    {
                        scenecut_idx = r;
                        break;
                    } else {
                        r += 1;
                    }
                }
                if (*regions.offset((num_regions - 1) as isize)).last
                    - (*regions.offset(scenecut_idx as isize)).last
                    < 4
                {
                    scenecut_idx = -1;
                }
                if scenecut_idx != -1 {
                    let is_minor_sc: i32 = ((*regions.offset(scenecut_idx as isize)).avg_cor_coeff
                        * (1 as f64
                            - (*stats.offset(
                                ((*regions.offset(scenecut_idx as isize)).start - offset) as isize,
                            ))
                            .noise_var
                                / (*regions.offset(scenecut_idx as isize)).avg_intra_err)
                        > 0.6f64) as i32;
                    cur_last = (*regions.offset(scenecut_idx as isize)).last
                        - offset
                        - (is_minor_sc == 0) as i32;
                } else {
                    let is_last_analysed: i32 = (k_last == num_regions - 1
                        && cur_last + offset == (*regions.offset(k_last as isize)).last)
                        as i32;
                    let not_enough_regions: i32 = (k_last - k_start
                        <= 1 + ((*regions.offset(k_start as isize)).type_0 as u32
                            == SCENECUT_REGION as i32 as u32) as i32)
                        as i32;
                    if !(is_last_analysed != 0 && not_enough_regions != 0) {
                        let arf_length_factor: f64 = 0.1f64;
                        let mut best_score: f64 = 0 as f64;
                        let mut best_j: i32 = -1;
                        let first_frame: i32 = (*regions.offset(0)).start - offset;
                        let last_frame: i32 =
                            (*regions.offset((num_regions - 1) as isize)).last - offset;
                        let mut base_score: f64 = 0.0f64;
                        let mut count_base: i32 = 0;
                        let mut static_frames: bool = 0 != 0;
                        let mut j: i32 = cur_start + 1;
                        while j < cur_start + min_shrink_int {
                            if stats.offset(j as isize)
                                >= (*(*twopass).stats_buf_ctx).stats_in_end
                                    as *const FIRSTPASS_STATS
                            {
                                break;
                            }
                            base_score =
                                (base_score + 1.0f64) * (*stats.offset(j as isize)).cor_coeff;
                            count_base += 1;
                            j += 1;
                        }
                        if count_base != 0 && base_score / count_base as f64 > 0.992f64 {
                            static_frames = 1 != 0;
                        }
                        let mut met_blending: i32 = 0;
                        let mut last_blending: i32 = 0;
                        let mut j_0: i32 = cur_start + min_shrink_int;
                        while j_0 <= cur_last {
                            if stats.offset(j_0 as isize)
                                >= (*(*twopass).stats_buf_ctx).stats_in_end
                                    as *const FIRSTPASS_STATS
                            {
                                break;
                            }
                            base_score =
                                (base_score + 1.0f64) * (*stats.offset(j_0 as isize)).cor_coeff;
                            let this_reg: i32 =
                                find_regions_index(regions, num_regions, j_0 + offset);
                            if !(this_reg < 0) {
                                if (*regions.offset(this_reg as isize)).type_0 as u32
                                    == BLENDING_REGION as i32 as u32
                                {
                                    last_blending = 1;
                                    if met_blending != 0 {
                                        break;
                                    }
                                    base_score = 0 as f64;
                                } else {
                                    if last_blending != 0 {
                                        met_blending = 1;
                                    }
                                    last_blending = 0;
                                    let mut this_score: f64 = arf_length_factor * base_score;
                                    let mut temp_accu_coeff: f64 = 1.0f64;
                                    let mut count_f: i32 = 0;
                                    let mut n: i32 = j_0 + 1;
                                    while n <= j_0 + 3 && n <= last_frame {
                                        if stats.offset(n as isize)
                                            >= (*(*twopass).stats_buf_ctx).stats_in_end
                                                as *const FIRSTPASS_STATS
                                        {
                                            break;
                                        }
                                        temp_accu_coeff *= (*stats.offset(n as isize)).cor_coeff;
                                        this_score += temp_accu_coeff
                                            * sqrt(
                                                if 0.5f64
                                                    > 1 as f64
                                                        - (*stats.offset(n as isize)).noise_var
                                                            / (if (*stats.offset(n as isize))
                                                                .intra_error
                                                                > 0.001f64
                                                            {
                                                                (*stats.offset(n as isize))
                                                                    .intra_error
                                                            } else {
                                                                0.001f64
                                                            })
                                                {
                                                    0.5f64
                                                } else {
                                                    1 as f64
                                                        - (*stats.offset(n as isize)).noise_var
                                                            / (if (*stats.offset(n as isize))
                                                                .intra_error
                                                                > 0.001f64
                                                            {
                                                                (*stats.offset(n as isize))
                                                                    .intra_error
                                                            } else {
                                                                0.001f64
                                                            })
                                                },
                                            );
                                        count_f += 1;
                                        n += 1;
                                    }
                                    temp_accu_coeff = 1.0f64;
                                    let mut n_0: i32 = j_0;
                                    while n_0 > j_0 - 3 * 2 + count_f && n_0 > first_frame {
                                        if stats.offset(n_0 as isize)
                                            < (*(*twopass).stats_buf_ctx).stats_in_start
                                                as *const FIRSTPASS_STATS
                                        {
                                            break;
                                        }
                                        temp_accu_coeff *= (*stats.offset(n_0 as isize)).cor_coeff;
                                        this_score += temp_accu_coeff
                                            * sqrt(
                                                if 0.5f64
                                                    > 1 as f64
                                                        - (*stats.offset(n_0 as isize)).noise_var
                                                            / (if (*stats.offset(n_0 as isize))
                                                                .intra_error
                                                                > 0.001f64
                                                            {
                                                                (*stats.offset(n_0 as isize))
                                                                    .intra_error
                                                            } else {
                                                                0.001f64
                                                            })
                                                {
                                                    0.5f64
                                                } else {
                                                    1 as f64
                                                        - (*stats.offset(n_0 as isize)).noise_var
                                                            / (if (*stats.offset(n_0 as isize))
                                                                .intra_error
                                                                > 0.001f64
                                                            {
                                                                (*stats.offset(n_0 as isize))
                                                                    .intra_error
                                                            } else {
                                                                0.001f64
                                                            })
                                                },
                                            );
                                        n_0 -= 1;
                                    }
                                    if this_score
                                        + (if static_frames as i32 != 0 {
                                            0.5f64
                                        } else {
                                            0 as f64
                                        })
                                        > best_score
                                    {
                                        best_score = this_score;
                                        best_j = j_0;
                                    }
                                }
                            }
                            j_0 += 1;
                        }
                        let best_reg: i32 =
                            find_regions_index(regions, num_regions, best_j + offset);
                        if best_reg < num_regions - 1 && best_reg > 0 {
                            if (*regions.offset((best_reg - 1) as isize)).type_0 as u32
                                == BLENDING_REGION as i32 as u32
                                && (*regions.offset((best_reg + 1) as isize)).type_0 as u32
                                    == BLENDING_REGION as i32 as u32
                            {
                                if best_j + offset == (*regions.offset(best_reg as isize)).start
                                    && best_j + offset < (*regions.offset(best_reg as isize)).last
                                {
                                    best_j += 1;
                                } else if best_j + offset
                                    == (*regions.offset(best_reg as isize)).last
                                    && best_j + offset > (*regions.offset(best_reg as isize)).start
                                {
                                    best_j -= 1;
                                }
                            }
                        }
                        if cur_last - best_j < 2 {
                            best_j = cur_last;
                        }
                        if best_j > 0 && best_score > 0.1f64 {
                            cur_last = best_j;
                        }
                    }
                }
            }
            cut_pos[count_cuts as usize] = cur_last;
            count_cuts += 1;
            (*cpi).twopass_frame.stats_in = start_pos.offset(cur_last as isize);
            cur_start = cur_last;
            let cur_region_idx: i32 =
                find_regions_index(regions, num_regions, cur_start + 1 + offset);
            if cur_region_idx >= 0 {
                if (*regions.offset(cur_region_idx as isize)).type_0 as u32
                    == SCENECUT_REGION as i32 as u32
                {
                    cur_start += 1;
                }
            }
            i = cur_last;
            if cut_here > 1 && cur_last == ori_last {
                break;
            }
            init_gf_stats(&raw mut gf_stats);
        }
        i += 1;
    }
    (*rc).intervals_till_gf_calculate_due = count_cuts - 1;
    let mut n_1: i32 = 1;
    while n_1 < count_cuts {
        (*p_rc).gf_intervals[(n_1 - 1) as usize] =
            cut_pos[n_1 as usize] - cut_pos[(n_1 - 1) as usize];
        n_1 += 1;
    }
    (*p_rc).cur_gf_index = 0;
    (*cpi).twopass_frame.stats_in = start_pos;
}
unsafe extern "C-unwind" fn correct_frames_to_key(cpi: *mut AV1_COMP) {
    let lookahead_size: i32 = av1_lookahead_depth((*(*cpi).ppi).lookahead, (*cpi).compressor_stage);
    if lookahead_size < av1_lookahead_pop_sz((*(*cpi).ppi).lookahead, (*cpi).compressor_stage) {
        if cfg!(debug_assertions) as i32 != 0
            && !(!((*cpi).oxcf.pass as u32 != AOM_RC_ONE_PASS as i32 as u32
                && (*(*cpi).ppi).frames_left > 0)
                || lookahead_size == (*(*cpi).ppi).frames_left)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES(cpi->oxcf.pass != AOM_RC_ONE_PASS && cpi->ppi->frames_left > 0, lookahead_size == cpi->ppi->frames_left)\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/pass2_strategy.c\0" as *const u8
                    as *const core::ffi::c_char,
                2242 as u32,
                (::core::mem::transmute::<
                    [u8; 22],
                    [core::ffi::c_char; 22],
                >(*b"correct_frames_to_key\0"))
                    .as_ptr(),
            );
        } else {
        };
        (*cpi).rc.frames_to_key = if (*cpi).rc.frames_to_key < lookahead_size {
            (*cpi).rc.frames_to_key
        } else {
            lookahead_size
        };
    } else if (*(*cpi).ppi).frames_left > 0 {
        (*cpi).rc.frames_to_key = if (*cpi).rc.frames_to_key < (*(*cpi).ppi).frames_left {
            (*cpi).rc.frames_to_key
        } else {
            (*(*cpi).ppi).frames_left
        };
    }
}
unsafe extern "C-unwind" fn define_gf_group_pass0(cpi: *mut AV1_COMP, is_final_pass: i32) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let gf_cfg: *const GFConfig = &(*oxcf).gf_cfg;
    let mut target: i32 = 0;
    (*p_rc).baseline_gf_interval = (*p_rc).gf_intervals[(*p_rc).cur_gf_index as usize];
    (*rc).intervals_till_gf_calculate_due -= 1;
    (*p_rc).cur_gf_index += 1;
    correct_frames_to_key(cpi);
    if (*p_rc).baseline_gf_interval > (*rc).frames_to_key {
        (*p_rc).baseline_gf_interval = (*rc).frames_to_key;
    }
    (*p_rc).gfu_boost = DEFAULT_GF_BOOST;
    (*p_rc).constrained_gf_group = if (*p_rc).baseline_gf_interval >= (*rc).frames_to_key {
        1
    } else {
        0
    };
    if (*oxcf).gf_cfg.gf_max_pyr_height == 0 || (*oxcf).gf_cfg.gf_min_pyr_height == 0 {
        (*gf_group).max_layer_depth_allowed = 1;
    } else {
        (*gf_group).max_layer_depth_allowed = (*oxcf).gf_cfg.gf_max_pyr_height;
    }
    let thresh_sad: u64 = (8 * 64 * 64) as u64;
    if (*p_rc).baseline_gf_interval > (*gf_cfg).lag_in_frames
        || is_altref_enabled((*gf_cfg).lag_in_frames, (*gf_cfg).enable_auto_arf) == 0
        || (*p_rc).baseline_gf_interval < (*rc).min_gf_interval
        || (*rc).frame_source_sad_lag[0] > thresh_sad
    {
        (*gf_group).max_layer_depth_allowed = 0;
    }
    av1_gop_setup_structure(cpi as *mut AV1_COMP, is_final_pass);
    let mut cur_index: i32 = 0;
    while cur_index < (*gf_group).size {
        let cur_update_type: FRAME_UPDATE_TYPE = (*gf_group).update_type[cur_index as usize];
        if (*oxcf).rc_cfg.mode as u32 == AOM_CBR as i32 as u32 {
            if cur_update_type as i32 == KF_UPDATE as i32 {
                target = av1_calc_iframe_target_size_one_pass_cbr(cpi);
            } else {
                target = av1_calc_pframe_target_size_one_pass_cbr(cpi, cur_update_type);
            }
        } else if cur_update_type as i32 == KF_UPDATE as i32 {
            target = av1_calc_iframe_target_size_one_pass_vbr(cpi);
        } else {
            target = av1_calc_pframe_target_size_one_pass_vbr(cpi, cur_update_type);
        }
        (*gf_group).bit_allocation[cur_index as usize] = target;
        cur_index += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn set_baseline_gf_interval(
    p_rc: *mut PRIMARY_RATE_CONTROL,
    arf_position: i32,
) {
    (*p_rc).baseline_gf_interval = arf_position;
}
unsafe extern "C-unwind" fn init_gf_stats(gf_stats: *mut GF_GROUP_STATS) {
    (*gf_stats).gf_group_err = 0.0f64;
    (*gf_stats).gf_group_raw_error = 0.0f64;
    (*gf_stats).gf_group_skip_pct = 0.0f64;
    (*gf_stats).gf_group_inactive_zone_rows = 0.0f64;
    (*gf_stats).mv_ratio_accumulator = 0.0f64;
    (*gf_stats).decay_accumulator = 1.0f64;
    (*gf_stats).zero_motion_accumulator = 1.0f64;
    (*gf_stats).loop_decay_rate = 1.0f64;
    (*gf_stats).last_loop_decay_rate = 1.0f64;
    (*gf_stats).this_frame_mv_in_out = 0.0f64;
    (*gf_stats).mv_in_out_accumulator = 0.0f64;
    (*gf_stats).abs_mv_in_out_accumulator = 0.0f64;
    (*gf_stats).avg_sr_coded_error = 0.0f64;
    (*gf_stats).avg_pcnt_second_ref = 0.0f64;
    (*gf_stats).avg_new_mv_count = 0.0f64;
    (*gf_stats).avg_wavelet_energy = 0.0f64;
    (*gf_stats).avg_raw_err_stdev = 0.0f64;
    (*gf_stats).non_zero_stdev_count = 0;
}
unsafe extern "C-unwind" fn accumulate_gop_stats(
    cpi: *mut AV1_COMP,
    is_intra_only: i32,
    f_w: i32,
    f_h: i32,
    next_frame: *mut FIRSTPASS_STATS,
    start_pos: *const FIRSTPASS_STATS,
    gf_stats: *mut GF_GROUP_STATS,
    idx: *mut i32,
) {
    let mut i: i32 = 0;
    let mut flash_detected: i32 = 0;
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let frame_info: *mut FRAME_INFO = &raw mut (*cpi).frame_info;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    init_gf_stats(gf_stats);
    memset(
        next_frame as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<FIRSTPASS_STATS>() as usize,
    );
    i = is_intra_only;
    while i < (*p_rc).gf_intervals[(*p_rc).cur_gf_index as usize] {
        if libc::EOF == input_stats(twopass, &raw mut (*cpi).twopass_frame, next_frame) {
            break;
        }
        let mod_frame_err: f64 = calculate_modified_err(frame_info, twopass, oxcf, next_frame);
        accumulate_this_frame_stats(next_frame, mod_frame_err, gf_stats);
        i += 1;
    }
    reset_fpf_position(&raw mut (*cpi).twopass_frame, start_pos);
    i = is_intra_only;
    input_stats(twopass, &raw mut (*cpi).twopass_frame, next_frame);
    while i < (*p_rc).gf_intervals[(*p_rc).cur_gf_index as usize] {
        if libc::EOF == input_stats(twopass, &raw mut (*cpi).twopass_frame, next_frame) {
            break;
        }
        flash_detected = detect_flash(twopass, &raw mut (*cpi).twopass_frame, 0);
        accumulate_next_frame_stats(
            next_frame,
            flash_detected,
            (*rc).frames_since_key,
            i,
            gf_stats,
            f_w,
            f_h,
        );
        i += 1;
    }
    i = (*p_rc).gf_intervals[(*p_rc).cur_gf_index as usize];
    average_gf_stats(i, gf_stats);
    *idx = i;
}
unsafe extern "C-unwind" fn update_gop_length(
    rc: *mut RATE_CONTROL,
    p_rc: *mut PRIMARY_RATE_CONTROL,
    idx: i32,
    is_final_pass: i32,
) {
    if is_final_pass != 0 {
        (*rc).intervals_till_gf_calculate_due -= 1;
        (*p_rc).cur_gf_index += 1;
    }
    (*p_rc).constrained_gf_group = if idx >= (*rc).frames_to_key { 1 } else { 0 };
    set_baseline_gf_interval(p_rc, idx);
    (*rc).frames_till_gf_update_due = (*p_rc).baseline_gf_interval;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_gop_bit_allocation"
)]
pub unsafe extern "C-unwind" fn av1_gop_bit_allocation(
    cpi: *const AV1_COMP,
    rc: *mut RATE_CONTROL,
    gf_group: *mut GF_GROUP,
    is_key_frame: i32,
    use_arf: i32,
    gf_group_bits: i64,
) {
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let mut gf_arf_bits: i32 = calculate_boost_bits(
        (*p_rc).baseline_gf_interval - ((*rc).frames_since_key == 0) as i32,
        (*p_rc).gfu_boost,
        gf_group_bits,
    );
    gf_arf_bits = adjust_boost_bits_for_target_level(cpi, rc, gf_arf_bits, gf_group_bits, 1);
    allocate_gf_group_bits(
        gf_group,
        p_rc,
        rc,
        gf_group_bits,
        gf_arf_bits,
        is_key_frame,
        use_arf,
    );
}
pub const REDUCE_GF_LENGTH_THRESH: i32 = 4;
pub const REDUCE_GF_LENGTH_TO_KEY_THRESH: i32 = 9;
pub const REDUCE_GF_LENGTH_BY: i32 = 1;
unsafe extern "C-unwind" fn set_gop_bits_boost(
    cpi: *mut AV1_COMP,
    i: i32,
    is_intra_only: i32,
    is_final_pass: i32,
    use_alt_ref: i32,
    alt_offset: i32,
    start_pos: *const FIRSTPASS_STATS,
    gf_stats: *mut GF_GROUP_STATS,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let frame_info: *mut FRAME_INFO = &raw mut (*cpi).frame_info;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let rc_cfg: *const RateControlCfg = &(*oxcf).rc_cfg;
    if (*cpi).oxcf.mode as i32 != REALTIME as i32 {
        let stats_in_backup: TWO_PASS_FRAME = (*cpi).twopass_frame;
        let mut gfu_boost_sum: i32 = 0;
        let mut gfu_count: i32 = 0;
        let mut accumulate_i: i32 = 0;
        if (*rc).frames_since_key == 0 {
            let mut k: i32 = 0;
            while k < MAX_NUM_GF_INTERVALS {
                if (*p_rc).gf_intervals[k as usize] == 0 {
                    break;
                }
                let new_i: i32 = (*p_rc).gf_intervals[k as usize];
                let ext_len_new: i32 = new_i - (if k == 0 { is_intra_only } else { 0 });
                if use_alt_ref != 0 {
                    if accumulate_i >= (*rc).frames_to_key {
                        break;
                    }
                    let forward_frames: i32 =
                        if (*rc).frames_to_key - accumulate_i - new_i >= ext_len_new {
                            ext_len_new
                        } else if 0 > (*rc).frames_to_key - accumulate_i - new_i {
                            0
                        } else {
                            (*rc).frames_to_key - accumulate_i - new_i
                        };
                    if k != 0 {
                        (*cpi).twopass_frame.stats_in =
                            ((*cpi).twopass_frame.stats_in).offset(new_i as isize);
                        if (*cpi).twopass_frame.stats_in
                            >= (*(*twopass).stats_buf_ctx).stats_in_end as *const FIRSTPASS_STATS
                        {
                            (*cpi).twopass_frame.stats_in =
                                (*(*twopass).stats_buf_ctx).stats_in_end;
                        }
                    }
                    reset_fpf_position(
                        &raw mut (*cpi).twopass_frame,
                        (*cpi).twopass_frame.stats_in,
                    );
                    let gfu_boost_tmp: i32 = av1_calc_arf_boost(
                        twopass,
                        &raw mut (*cpi).twopass_frame,
                        p_rc,
                        frame_info,
                        alt_offset,
                        forward_frames,
                        ext_len_new,
                        &raw mut (*p_rc).num_stats_used_for_gfu_boost,
                        &raw mut (*p_rc).num_stats_required_for_gfu_boost,
                        (*(*cpi).ppi).lap_enabled,
                        0 != 0,
                    );
                    gfu_boost_sum += gfu_boost_tmp;
                }
                gfu_count += 1;
                accumulate_i += new_i;
                k += 1;
            }
            if cfg!(debug_assertions) as i32 != 0 && !(gfu_count > 0) {
                crate::platform::ferrisma_assert_fail(
                    b"gfu_count > 0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/pass2_strategy.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2534 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"set_gop_bits_boost\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*p_rc).gfu_boost_average = gfu_boost_sum / gfu_count;
        }
        (*cpi).twopass_frame = stats_in_backup;
    }
    let ext_len: i32 = i - is_intra_only;
    let scale_max_boost: bool = (*cpi).oxcf.mode as i32 != REALTIME as i32;
    if use_alt_ref != 0 {
        let forward_frames_0: i32 = if (*rc).frames_to_key - i >= ext_len {
            ext_len
        } else if 0 > (*rc).frames_to_key - i {
            0
        } else {
            (*rc).frames_to_key - i
        };
        (*p_rc).gfu_boost = av1_calc_arf_boost(
            twopass,
            &raw mut (*cpi).twopass_frame,
            p_rc,
            frame_info,
            alt_offset,
            forward_frames_0,
            ext_len,
            &raw mut (*p_rc).num_stats_used_for_gfu_boost,
            &raw mut (*p_rc).num_stats_required_for_gfu_boost,
            (*(*cpi).ppi).lap_enabled,
            scale_max_boost,
        );
    } else {
        reset_fpf_position(&raw mut (*cpi).twopass_frame, start_pos);
        (*p_rc).gfu_boost = if 5400
            < av1_calc_arf_boost(
                twopass,
                &raw mut (*cpi).twopass_frame,
                p_rc,
                frame_info,
                alt_offset,
                ext_len,
                0,
                &raw mut (*p_rc).num_stats_used_for_gfu_boost,
                &raw mut (*p_rc).num_stats_required_for_gfu_boost,
                (*(*cpi).ppi).lap_enabled,
                scale_max_boost,
            ) {
            5400
        } else {
            av1_calc_arf_boost(
                twopass,
                &raw mut (*cpi).twopass_frame,
                p_rc,
                frame_info,
                alt_offset,
                ext_len,
                0,
                &raw mut (*p_rc).num_stats_used_for_gfu_boost,
                &raw mut (*p_rc).num_stats_required_for_gfu_boost,
                (*(*cpi).ppi).lap_enabled,
                scale_max_boost,
            )
        };
    }
    (*p_rc).arf_boost_factor = 1.0f32;
    if use_alt_ref != 0 && is_lossless_requested(rc_cfg) == 0 {
        if (*rc).frames_to_key - ext_len == REDUCE_GF_LENGTH_BY
            || (*rc).frames_to_key - ext_len == 0
        {
            (*p_rc).arf_boost_factor = LAST_ALR_BOOST_FACTOR as float_t;
        }
    }
    reset_fpf_position(&raw mut (*cpi).twopass_frame, start_pos);
    if (*(*cpi).ppi).lap_enabled != 0 {
        (*gf_stats).gf_group_err = (*p_rc).baseline_gf_interval as f64;
    }
    (*p_rc).gf_group_bits = calculate_total_gf_group_bits(cpi, (*gf_stats).gf_group_err);
    if (*rc_cfg).mode as u32 != AOM_Q as i32 as u32
        && (*p_rc).baseline_gf_interval > 1
        && is_final_pass != 0
    {
        let vbr_group_bits_per_frame: i32 =
            ((*p_rc).gf_group_bits / (*p_rc).baseline_gf_interval as i64) as i32;
        let group_av_err: f64 =
            (*gf_stats).gf_group_raw_error / (*p_rc).baseline_gf_interval as f64;
        let group_av_skip_pct: f64 =
            (*gf_stats).gf_group_skip_pct / (*p_rc).baseline_gf_interval as f64;
        let group_av_inactive_zone: f64 = (*gf_stats).gf_group_inactive_zone_rows * 2 as f64
            / ((*p_rc).baseline_gf_interval as f64 * (*cm).mi_params.mb_rows as f64);
        let mut tmp_q: i32 = 0;
        tmp_q = get_twopass_worst_quality(
            cpi,
            group_av_err,
            group_av_skip_pct + group_av_inactive_zone,
            vbr_group_bits_per_frame,
        );
        (*rc).active_worst_quality = if tmp_q > (*rc).active_worst_quality >> 1 {
            tmp_q
        } else {
            (*rc).active_worst_quality >> 1
        };
    }
    if is_final_pass != 0 {
        (*twopass).kf_group_error_left -= (*gf_stats).gf_group_err;
    }
    reset_fpf_position(&raw mut (*cpi).twopass_frame, start_pos);
    if (*rc).frames_since_key != 0 {
        (*twopass).section_intra_rating = calculate_section_intra_ratio(
            start_pos,
            (*(*twopass).stats_buf_ctx).stats_in_end,
            (*p_rc).baseline_gf_interval,
        ) as u32;
    }
    av1_gop_bit_allocation(
        cpi,
        rc,
        gf_group,
        ((*rc).frames_since_key == 0) as i32,
        use_alt_ref,
        (*p_rc).gf_group_bits,
    );
    if is_final_pass != 0 {
        (*(*cpi).ppi).gf_state.arf_gf_boost_lst = use_alt_ref;
        (*twopass).rolling_arf_group_target_bits = 1;
        (*twopass).rolling_arf_group_actual_bits = 1;
    }
}
pub const LAST_ALR_BOOST_FACTOR: f32 = 0.2f32;
unsafe extern "C-unwind" fn define_gf_group(
    cpi: *mut AV1_COMP,
    frame_params: *mut EncodeFrameParams,
    is_final_pass: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let mut next_frame: FIRSTPASS_STATS = FIRSTPASS_STATS {
        frame: 0.,
        weight: 0.,
        intra_error: 0.,
        frame_avg_wavelet_energy: 0.,
        coded_error: 0.,
        sr_coded_error: 0.,
        lt_coded_error: 0.,
        pcnt_inter: 0.,
        pcnt_motion: 0.,
        pcnt_second_ref: 0.,
        pcnt_neutral: 0.,
        intra_skip_pct: 0.,
        inactive_zone_rows: 0.,
        inactive_zone_cols: 0.,
        MVr: 0.,
        mvr_abs: 0.,
        MVc: 0.,
        mvc_abs: 0.,
        MVrv: 0.,
        MVcv: 0.,
        mv_in_out_count: 0.,
        new_mv_count: 0.,
        duration: 0.,
        count: 0.,
        raw_error_stdev: 0.,
        is_flash: 0,
        noise_var: 0.,
        cor_coeff: 0.,
        log_intra_error: 0.,
        log_coded_error: 0.,
    };
    let start_pos: *const FIRSTPASS_STATS = (*cpi).twopass_frame.stats_in;
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let gf_cfg: *const GFConfig = &(*oxcf).gf_cfg;
    let rc_cfg: *const RateControlCfg = &(*oxcf).rc_cfg;
    let f_w: i32 = (*cm).width;
    let f_h: i32 = (*cm).height;
    let mut i: i32 = 0;
    let is_intra_only: i32 = ((*rc).frames_since_key == 0) as i32;
    (*(*cpi).ppi).internal_altref_allowed = ((*gf_cfg).gf_max_pyr_height > 1) as i32;
    if is_intra_only == 0 {
        memset(
            &raw mut (*(*cpi).ppi).gf_group as *mut GF_GROUP as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<GF_GROUP>() as usize,
        );
        (*cpi).gf_frame_index = 0 as u8;
    }
    if has_no_stats_stage(cpi) != 0 {
        define_gf_group_pass0(cpi, is_final_pass);
        return;
    }
    if (*(*cpi).ppi).lap_enabled != 0 {
        correct_frames_to_key(cpi);
    }
    let mut gf_stats: GF_GROUP_STATS = GF_GROUP_STATS {
        gf_group_err: 0.,
        gf_group_raw_error: 0.,
        gf_group_skip_pct: 0.,
        gf_group_inactive_zone_rows: 0.,
        mv_ratio_accumulator: 0.,
        decay_accumulator: 0.,
        zero_motion_accumulator: 0.,
        loop_decay_rate: 0.,
        last_loop_decay_rate: 0.,
        this_frame_mv_in_out: 0.,
        mv_in_out_accumulator: 0.,
        abs_mv_in_out_accumulator: 0.,
        avg_sr_coded_error: 0.,
        avg_pcnt_second_ref: 0.,
        avg_new_mv_count: 0.,
        avg_wavelet_energy: 0.,
        avg_raw_err_stdev: 0.,
        non_zero_stdev_count: 0,
    };
    accumulate_gop_stats(
        cpi,
        is_intra_only,
        f_w,
        f_h,
        &raw mut next_frame,
        start_pos,
        &raw mut gf_stats,
        &raw mut i,
    );
    let can_disable_arf: i32 = ((*gf_cfg).gf_min_pyr_height == 0) as i32;
    let active_min_gf_interval: i32 = (*rc).min_gf_interval;
    let can_disable_internal_arfs: i32 = ((*gf_cfg).gf_min_pyr_height <= 1) as i32;
    if can_disable_internal_arfs != 0
        && gf_stats.zero_motion_accumulator > MIN_ZERO_MOTION
        && gf_stats.avg_sr_coded_error < MAX_SR_CODED_ERROR as f64
        && gf_stats.avg_raw_err_stdev < MAX_RAW_ERR_VAR as f64
    {
        (*(*cpi).ppi).internal_altref_allowed = 0;
    }
    let mut use_alt_ref: i32 = 0;
    if can_disable_arf != 0 {
        use_alt_ref = ((*p_rc).use_arf_in_this_kf_group != 0
            && i < (*gf_cfg).lag_in_frames
            && i >= MIN_GF_INTERVAL
            && ((*cpi).oxcf.mode as i32 != REALTIME as i32
                || is_almost_static(
                    gf_stats.zero_motion_accumulator,
                    (*twopass).kf_zeromotion_pct,
                    (*(*cpi).ppi).lap_enabled,
                ) == 0)) as i32;
    } else {
        use_alt_ref =
            ((*p_rc).use_arf_in_this_kf_group != 0 && i < (*gf_cfg).lag_in_frames && i > 2) as i32;
    }
    if use_alt_ref != 0 {
        (*gf_group).max_layer_depth_allowed = (*gf_cfg).gf_max_pyr_height;
    } else {
        (*gf_group).max_layer_depth_allowed = 0;
    }
    let mut alt_offset: i32 = 0;
    let allow_gf_length_reduction: i32 = (((*rc_cfg).mode as u32 == AOM_Q as i32 as u32
        && (*rc_cfg).cq_level <= 128
        || (*(*cpi).ppi).internal_altref_allowed == 0)
        && is_lossless_requested(rc_cfg) == 0) as i32;
    if allow_gf_length_reduction != 0 && use_alt_ref != 0 {
        let next_gf_len: i32 = (*rc).frames_to_key - i;
        let single_overlay_left: i32 = (next_gf_len == 0 && i > REDUCE_GF_LENGTH_THRESH) as i32;
        let unbalanced_gf: i32 = (i > REDUCE_GF_LENGTH_TO_KEY_THRESH
            && (next_gf_len + 1) < REDUCE_GF_LENGTH_TO_KEY_THRESH
            && next_gf_len + 1 >= (*rc).min_gf_interval) as i32;
        if single_overlay_left != 0 || unbalanced_gf != 0 {
            let roll_back: i32 = REDUCE_GF_LENGTH_BY;
            if i - roll_back >= active_min_gf_interval + 1 {
                alt_offset = -roll_back;
                i -= roll_back;
                if is_final_pass != 0 {
                    (*rc).intervals_till_gf_calculate_due = 0;
                }
                (*p_rc).gf_intervals[(*p_rc).cur_gf_index as usize] -= roll_back;
                reset_fpf_position(&raw mut (*cpi).twopass_frame, start_pos);
                accumulate_gop_stats(
                    cpi,
                    is_intra_only,
                    f_w,
                    f_h,
                    &raw mut next_frame,
                    start_pos,
                    &raw mut gf_stats,
                    &raw mut i,
                );
            }
        }
    }
    update_gop_length(rc, p_rc, i, is_final_pass);
    av1_gop_setup_structure(cpi as *mut AV1_COMP, is_final_pass);
    set_gop_bits_boost(
        cpi,
        i,
        is_intra_only,
        is_final_pass,
        use_alt_ref,
        alt_offset,
        start_pos,
        &raw mut gf_stats,
    );
    (*frame_params).frame_type = (if (*rc).frames_since_key == 0 {
        KEY_FRAME as i32
    } else {
        INTER_FRAME as i32
    }) as FRAME_TYPE;
    (*frame_params).show_frame = !((*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32
        == ARF_UPDATE as i32
        || (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32
            == INTNL_ARF_UPDATE as i32) as i32;
}
pub const MIN_INTRA_LEVEL: f64 = 0.25f64;
pub const INTRA_VS_INTER_THRESH: f64 = 2.0f64;
pub const VERY_LOW_INTER_THRESH: f64 = 0.05f64;
pub const KF_II_ERR_THRESHOLD: f64 = 1.9f64;
pub const ERR_CHANGE_THRESHOLD: f64 = 0.4f64;
pub const II_IMPROVEMENT_THRESHOLD: f64 = 3.5f64;
pub const KF_II_MAX: f64 = 128.0f64;
pub const VERY_LOW_II: f64 = 1.5f64;
pub const ERROR_SPIKE: f64 = 5.0f64;
unsafe extern "C-unwind" fn slide_transition(
    this_frame: *const FIRSTPASS_STATS,
    last_frame: *const FIRSTPASS_STATS,
    next_frame: *const FIRSTPASS_STATS,
) -> i32 {
    return ((*this_frame).intra_error < (*this_frame).coded_error * VERY_LOW_II
        && (*this_frame).coded_error > (*last_frame).coded_error * ERROR_SPIKE
        && (*this_frame).coded_error > (*next_frame).coded_error * ERROR_SPIKE) as i32;
}
extern "C-unwind" fn get_second_ref_usage_thresh(frame_count_so_far: i32) -> f64 {
    let adapt_upto: i32 = 32;
    let min_second_ref_usage_thresh: f64 = 0.085f64;
    let second_ref_usage_thresh_max_delta: f64 = 0.035f64;
    if frame_count_so_far >= adapt_upto {
        return min_second_ref_usage_thresh + second_ref_usage_thresh_max_delta;
    }
    return min_second_ref_usage_thresh
        + frame_count_so_far as f64 / (adapt_upto - 1) as f64 * second_ref_usage_thresh_max_delta;
}
unsafe extern "C-unwind" fn test_candidate_kf(
    firstpass_info: *const FIRSTPASS_INFO,
    this_stats_index: i32,
    frame_count_so_far: i32,
    rc_mode: aom_rc_mode,
    scenecut_mode: i32,
    num_mbs: i32,
) -> i32 {
    let last_stats: *const FIRSTPASS_STATS =
        av1_firstpass_info_peek(firstpass_info, this_stats_index - 1);
    let this_stats: *const FIRSTPASS_STATS =
        av1_firstpass_info_peek(firstpass_info, this_stats_index);
    let next_stats: *const FIRSTPASS_STATS =
        av1_firstpass_info_peek(firstpass_info, this_stats_index + 1);
    if last_stats.is_null() || this_stats.is_null() || next_stats.is_null() {
        return 0;
    }
    let mut is_viable_kf: i32 = 0;
    let pcnt_intra: f64 = 1.0f64 - (*this_stats).pcnt_inter;
    let modified_pcnt_inter: f64 = (*this_stats).pcnt_inter - (*this_stats).pcnt_neutral;
    let second_ref_usage_thresh: f64 = get_second_ref_usage_thresh(frame_count_so_far) as f64;
    let mut frames_to_test_after_candidate_key: i32 = SCENE_CUT_KEY_TEST_INTERVAL;
    let mut count_for_tolerable_prediction: i32 = 3;
    let stats_after_this_stats: i32 =
        av1_firstpass_info_future_count(firstpass_info, this_stats_index) - 1;
    if scenecut_mode == ENABLE_SCENECUT_MODE_1 as i32 {
        if stats_after_this_stats < 3 {
            return 0;
        } else {
            frames_to_test_after_candidate_key = 3;
            count_for_tolerable_prediction = 1;
        }
    }
    frames_to_test_after_candidate_key =
        if frames_to_test_after_candidate_key < stats_after_this_stats {
            frames_to_test_after_candidate_key
        } else {
            stats_after_this_stats
        };
    if (!(rc_mode as u32 == AOM_Q as i32 as u32) || frame_count_so_far >= 3)
        && (*this_stats).pcnt_second_ref < second_ref_usage_thresh
        && (*next_stats).pcnt_second_ref < second_ref_usage_thresh
        && ((*this_stats).pcnt_inter < VERY_LOW_INTER_THRESH
            || slide_transition(this_stats, last_stats, next_stats) != 0
            || pcnt_intra > MIN_INTRA_LEVEL
                && pcnt_intra > INTRA_VS_INTER_THRESH * modified_pcnt_inter
                && (*this_stats).intra_error
                    / (if (*this_stats).coded_error < 0 as f64 {
                        (*this_stats).coded_error - 0.000001f64
                    } else {
                        (*this_stats).coded_error + 0.000001f64
                    })
                    < KF_II_ERR_THRESHOLD
                && (fabs((*last_stats).coded_error - (*this_stats).coded_error)
                    / (if (*this_stats).coded_error < 0 as f64 {
                        (*this_stats).coded_error - 0.000001f64
                    } else {
                        (*this_stats).coded_error + 0.000001f64
                    })
                    > ERR_CHANGE_THRESHOLD
                    || fabs((*last_stats).intra_error - (*this_stats).intra_error)
                        / (if (*this_stats).intra_error < 0 as f64 {
                            (*this_stats).intra_error - 0.000001f64
                        } else {
                            (*this_stats).intra_error + 0.000001f64
                        })
                        > ERR_CHANGE_THRESHOLD
                    || (*next_stats).intra_error
                        / (if (*next_stats).coded_error < 0 as f64 {
                            (*next_stats).coded_error - 0.000001f64
                        } else {
                            (*next_stats).coded_error + 0.000001f64
                        })
                        > II_IMPROVEMENT_THRESHOLD))
    {
        let mut i: i32 = 0;
        let mut boost_score: f64 = 0.0f64;
        let mut old_boost_score: f64 = 0.0f64;
        let mut decay_accumulator: f64 = 1.0f64;
        i = 1;
        while i <= frames_to_test_after_candidate_key {
            let local_next_frame: *const FIRSTPASS_STATS =
                av1_firstpass_info_peek(firstpass_info, this_stats_index + i);
            if ((*local_next_frame).intra_error - (*this_stats).intra_error)
                / (if (*this_stats).intra_error < 0 as f64 {
                    (*this_stats).intra_error - 0.000001f64
                } else {
                    (*this_stats).intra_error + 0.000001f64
                })
                > 0.1f64
                && (*this_stats).coded_error > (*local_next_frame).coded_error * 6 as f64
            {
                break;
            }
            let mut next_iiratio: f64 = BOOST_FACTOR * (*local_next_frame).intra_error
                / (if (*local_next_frame).coded_error < 0 as f64 {
                    (*local_next_frame).coded_error - 0.000001f64
                } else {
                    (*local_next_frame).coded_error + 0.000001f64
                });
            if next_iiratio > KF_II_MAX {
                next_iiratio = KF_II_MAX;
            }
            if (*local_next_frame).pcnt_inter > 0.85f64 {
                decay_accumulator *= (*local_next_frame).pcnt_inter;
            } else {
                decay_accumulator *= (0.85f64 + (*local_next_frame).pcnt_inter) / 2.0f64;
            }
            boost_score += decay_accumulator * next_iiratio;
            if (*local_next_frame).pcnt_inter < 0.05f64
                || next_iiratio < 1.5f64
                || (*local_next_frame).pcnt_inter - (*local_next_frame).pcnt_neutral < 0.20f64
                    && next_iiratio < 3.0f64
                || boost_score - old_boost_score < 3.0f64
                || (*local_next_frame).intra_error < 200.0f64 / num_mbs as f64
            {
                break;
            }
            old_boost_score = boost_score;
            i += 1;
        }
        if boost_score > 30.0f64 && i > count_for_tolerable_prediction {
            is_viable_kf = 1;
        } else {
            is_viable_kf = 0;
        }
    }
    return is_viable_kf;
}
pub const FRAMES_TO_CHECK_DECAY: i32 = 8;
pub const KF_MIN_FRAME_BOOST: f64 = 80.0f64;
pub const KF_MAX_FRAME_BOOST: f64 = 128.0f64;
unsafe extern "C-unwind" fn detect_app_forced_key(cpi: *mut AV1_COMP) -> i32 {
    let num_frames_to_app_forced_key: i32 = is_forced_keyframe_pending(
        (*(*cpi).ppi).lookahead,
        (*(*(*cpi).ppi).lookahead).max_sz,
        (*cpi).compressor_stage,
    );
    return num_frames_to_app_forced_key;
}
unsafe extern "C-unwind" fn get_projected_kf_boost(cpi: *mut AV1_COMP) -> i32 {
    if (*(*cpi).ppi).p_rc.num_stats_used_for_kf_boost >= (*cpi).rc.frames_to_key {
        return (*(*cpi).ppi).p_rc.kf_boost;
    }
    let tpl_factor: f64 = av1_get_kf_boost_projection_factor((*cpi).rc.frames_to_key);
    let tpl_factor_num_stats: f64 =
        av1_get_kf_boost_projection_factor((*(*cpi).ppi).p_rc.num_stats_used_for_kf_boost);
    let projected_kf_boost: i32 =
        rint(tpl_factor * (*(*cpi).ppi).p_rc.kf_boost as f64 / tpl_factor_num_stats) as i32;
    return projected_kf_boost;
}
unsafe extern "C-unwind" fn define_kf_interval(
    cpi: *mut AV1_COMP,
    firstpass_info: *const FIRSTPASS_INFO,
    mut num_frames_to_detect_scenecut: i32,
    search_start_idx: i32,
) -> i32 {
    let twopass: *const TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let rc: *const RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let kf_cfg: *const KeyFrameCfg = &(*oxcf).kf_cfg;
    let mut recent_loop_decay: [f64; 8] = [0.; 8];
    let mut decay_accumulator: f64 = 1.0f64;
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut frames_to_key: i32 = search_start_idx;
    let mut frames_since_key: i32 = (*rc).frames_since_key + 1;
    let mut scenecut_detected: i32 = 0;
    let num_frames_to_next_key: i32 = detect_app_forced_key(cpi);
    if num_frames_to_detect_scenecut == 0 {
        if num_frames_to_next_key != -1 {
            return num_frames_to_next_key;
        } else {
            return (*rc).frames_to_key;
        }
    }
    if num_frames_to_next_key != -1 {
        num_frames_to_detect_scenecut = if num_frames_to_detect_scenecut < num_frames_to_next_key {
            num_frames_to_detect_scenecut
        } else {
            num_frames_to_next_key
        };
    }
    j = 0;
    while j < FRAMES_TO_CHECK_DECAY {
        recent_loop_decay[j as usize] = 1.0f64;
        j += 1;
    }
    i = 0;
    let num_mbs: i32 = if (*oxcf).resize_cfg.resize_mode as i32 != RESIZE_NONE as i32 {
        (*cpi).initial_mbs
    } else {
        (*cpi).common.mi_params.MBs
    };
    let future_stats_count: i32 = av1_firstpass_info_future_count(firstpass_info, 0) as i32;
    while frames_to_key < future_stats_count && frames_to_key < num_frames_to_detect_scenecut {
        if (*(*cpi).ppi).p_rc.enable_scenecut_detection > 0
            && (*kf_cfg).auto_key as i32 != 0
            && (frames_to_key + 1) < future_stats_count
        {
            let mut loop_decay_rate: f64 = 0.;
            if frames_since_key >= (*kf_cfg).key_freq_min {
                scenecut_detected = test_candidate_kf(
                    &(*twopass).firstpass_info,
                    frames_to_key,
                    frames_since_key,
                    (*oxcf).rc_cfg.mode,
                    (*(*cpi).ppi).p_rc.enable_scenecut_detection,
                    num_mbs,
                );
                if scenecut_detected != 0 {
                    let mut test_next_gop: i32 = 0;
                    let mut idx: i32 = 0;
                    while idx < 32 {
                        let next_stats: *const FIRSTPASS_STATS =
                            av1_firstpass_info_peek(firstpass_info, frames_to_key + idx);
                        if !next_stats.is_null() {
                            if ((*cpi).common.current_frame.frame_number)
                                .wrapping_add(frames_to_key as u32)
                                .wrapping_add(idx as u32)
                                > 2 as u32
                                && (*next_stats).lt_coded_error * 2.5f64 < (*next_stats).coded_error
                            {
                                test_next_gop = 1;
                            }
                        }
                        idx += 1;
                    }
                    if test_next_gop == 0 {
                        break;
                    }
                }
            }
            let next_stats_0: *const FIRSTPASS_STATS =
                av1_firstpass_info_peek(firstpass_info, frames_to_key + 1);
            loop_decay_rate = get_prediction_decay_rate(next_stats_0);
            recent_loop_decay[(i % FRAMES_TO_CHECK_DECAY) as usize] = loop_decay_rate;
            decay_accumulator = 1.0f64;
            j = 0;
            while j < FRAMES_TO_CHECK_DECAY {
                decay_accumulator *= recent_loop_decay[j as usize];
                j += 1;
            }
            if frames_since_key >= (*kf_cfg).key_freq_min {
                scenecut_detected = detect_transition_to_still(
                    firstpass_info,
                    frames_to_key + 1,
                    (*rc).min_gf_interval,
                    i,
                    (*kf_cfg).key_freq_max - i,
                    loop_decay_rate,
                    decay_accumulator,
                );
                if scenecut_detected != 0 {
                    (*p_rc).use_arf_in_this_kf_group = 0;
                    break;
                }
            }
            frames_to_key += 1;
            frames_since_key += 1;
            if frames_to_key >= 2 * (*kf_cfg).key_freq_max {
                break;
            }
        } else {
            frames_to_key += 1;
            frames_since_key += 1;
        }
        i += 1;
    }
    if (*(*cpi).ppi).lap_enabled != 0 && scenecut_detected == 0 {
        frames_to_key = num_frames_to_next_key;
    }
    return frames_to_key;
}
unsafe extern "C-unwind" fn get_kf_group_avg_error(
    twopass: *mut TWO_PASS,
    twopass_frame: *mut TWO_PASS_FRAME,
    first_frame: *const FIRSTPASS_STATS,
    start_position: *const FIRSTPASS_STATS,
    frames_to_key: i32,
) -> f64 {
    let mut cur_frame: FIRSTPASS_STATS = *first_frame;
    let mut num_frames: i32 = 0;
    let mut i: i32 = 0;
    let mut kf_group_avg_error: f64 = 0.0f64;
    reset_fpf_position(twopass_frame, start_position);
    i = 0;
    while i < frames_to_key {
        kf_group_avg_error += cur_frame.coded_error;
        if libc::EOF == input_stats(twopass, twopass_frame, &raw mut cur_frame) {
            break;
        }
        i += 1;
    }
    num_frames = i + 1;
    num_frames = if num_frames < frames_to_key {
        num_frames
    } else {
        frames_to_key
    };
    kf_group_avg_error = kf_group_avg_error / num_frames as f64;
    return kf_group_avg_error;
}
unsafe extern "C-unwind" fn get_kf_group_bits(
    cpi: *mut AV1_COMP,
    kf_group_err: f64,
    kf_group_avg_error: f64,
) -> i64 {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let mut kf_group_bits: i64 = 0;
    if (*(*cpi).ppi).lap_enabled != 0 {
        kf_group_bits = (*rc).frames_to_key as i64 * (*rc).avg_frame_bandwidth as i64;
        if (*cpi).oxcf.rc_cfg.vbr_corpus_complexity_lap != 0 {
            let vbr_corpus_complexity_lap: f64 =
                (*cpi).oxcf.rc_cfg.vbr_corpus_complexity_lap as f64 / 10.0f64;
            kf_group_bits =
                (kf_group_bits as f64 * (kf_group_avg_error / vbr_corpus_complexity_lap)) as i64;
        }
    } else {
        kf_group_bits =
            ((*twopass).bits_left as f64 * (kf_group_err / (*twopass).modified_error_left)) as i64;
    }
    return kf_group_bits;
}
unsafe extern "C-unwind" fn calc_avg_stats(
    cpi: *mut AV1_COMP,
    avg_frame_stat: *mut FIRSTPASS_STATS,
) -> i32 {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let mut cur_frame: FIRSTPASS_STATS = FIRSTPASS_STATS {
        frame: 0.,
        weight: 0.,
        intra_error: 0.,
        frame_avg_wavelet_energy: 0.,
        coded_error: 0.,
        sr_coded_error: 0.,
        lt_coded_error: 0.,
        pcnt_inter: 0.,
        pcnt_motion: 0.,
        pcnt_second_ref: 0.,
        pcnt_neutral: 0.,
        intra_skip_pct: 0.,
        inactive_zone_rows: 0.,
        inactive_zone_cols: 0.,
        MVr: 0.,
        mvr_abs: 0.,
        MVc: 0.,
        mvc_abs: 0.,
        MVrv: 0.,
        MVcv: 0.,
        mv_in_out_count: 0.,
        new_mv_count: 0.,
        duration: 0.,
        count: 0.,
        raw_error_stdev: 0.,
        is_flash: 0,
        noise_var: 0.,
        cor_coeff: 0.,
        log_intra_error: 0.,
        log_coded_error: 0.,
    };
    memset(
        &raw mut cur_frame as *mut FIRSTPASS_STATS as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<FIRSTPASS_STATS>() as usize,
    );
    let mut num_frames: i32 = 0;
    num_frames = 0;
    while num_frames < (*rc).frames_to_key - 1 {
        if libc::EOF == input_stats(twopass, &raw mut (*cpi).twopass_frame, &raw mut cur_frame) {
            break;
        }
        av1_accumulate_stats(avg_frame_stat, &raw mut cur_frame);
        num_frames += 1;
    }
    if num_frames < 2 {
        return num_frames;
    }
    (*avg_frame_stat).weight = (*avg_frame_stat).weight / num_frames as f64;
    (*avg_frame_stat).intra_error = (*avg_frame_stat).intra_error / num_frames as f64;
    (*avg_frame_stat).frame_avg_wavelet_energy =
        (*avg_frame_stat).frame_avg_wavelet_energy / num_frames as f64;
    (*avg_frame_stat).coded_error = (*avg_frame_stat).coded_error / num_frames as f64;
    (*avg_frame_stat).sr_coded_error = (*avg_frame_stat).sr_coded_error / num_frames as f64;
    (*avg_frame_stat).pcnt_inter = (*avg_frame_stat).pcnt_inter / num_frames as f64;
    (*avg_frame_stat).pcnt_motion = (*avg_frame_stat).pcnt_motion / num_frames as f64;
    (*avg_frame_stat).pcnt_second_ref = (*avg_frame_stat).pcnt_second_ref / num_frames as f64;
    (*avg_frame_stat).pcnt_neutral = (*avg_frame_stat).pcnt_neutral / num_frames as f64;
    (*avg_frame_stat).intra_skip_pct = (*avg_frame_stat).intra_skip_pct / num_frames as f64;
    (*avg_frame_stat).inactive_zone_rows = (*avg_frame_stat).inactive_zone_rows / num_frames as f64;
    (*avg_frame_stat).inactive_zone_cols = (*avg_frame_stat).inactive_zone_cols / num_frames as f64;
    (*avg_frame_stat).MVr = (*avg_frame_stat).MVr / num_frames as f64;
    (*avg_frame_stat).mvr_abs = (*avg_frame_stat).mvr_abs / num_frames as f64;
    (*avg_frame_stat).MVc = (*avg_frame_stat).MVc / num_frames as f64;
    (*avg_frame_stat).mvc_abs = (*avg_frame_stat).mvc_abs / num_frames as f64;
    (*avg_frame_stat).MVrv = (*avg_frame_stat).MVrv / num_frames as f64;
    (*avg_frame_stat).MVcv = (*avg_frame_stat).MVcv / num_frames as f64;
    (*avg_frame_stat).mv_in_out_count = (*avg_frame_stat).mv_in_out_count / num_frames as f64;
    (*avg_frame_stat).new_mv_count = (*avg_frame_stat).new_mv_count / num_frames as f64;
    (*avg_frame_stat).count = (*avg_frame_stat).count / num_frames as f64;
    (*avg_frame_stat).duration = (*avg_frame_stat).duration / num_frames as f64;
    return num_frames;
}
unsafe extern "C-unwind" fn get_kf_boost_score(
    cpi: *mut AV1_COMP,
    kf_raw_err: f64,
    zero_motion_accumulator: *mut f64,
    sr_accumulator: *mut f64,
    use_avg_stat: i32,
) -> f64 {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let frame_info: *mut FRAME_INFO = &raw mut (*cpi).frame_info;
    let mut frame_stat: FIRSTPASS_STATS = FIRSTPASS_STATS {
        frame: 0.,
        weight: 0.,
        intra_error: 0.,
        frame_avg_wavelet_energy: 0.,
        coded_error: 0.,
        sr_coded_error: 0.,
        lt_coded_error: 0.,
        pcnt_inter: 0.,
        pcnt_motion: 0.,
        pcnt_second_ref: 0.,
        pcnt_neutral: 0.,
        intra_skip_pct: 0.,
        inactive_zone_rows: 0.,
        inactive_zone_cols: 0.,
        MVr: 0.,
        mvr_abs: 0.,
        MVc: 0.,
        mvc_abs: 0.,
        MVrv: 0.,
        MVcv: 0.,
        mv_in_out_count: 0.,
        new_mv_count: 0.,
        duration: 0.,
        count: 0.,
        raw_error_stdev: 0.,
        is_flash: 0,
        noise_var: 0.,
        cor_coeff: 0.,
        log_intra_error: 0.,
        log_coded_error: 0.,
    };
    memset(
        &raw mut frame_stat as *mut FIRSTPASS_STATS as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<FIRSTPASS_STATS>() as usize,
    );
    let mut i: i32 = 0;
    let mut num_stat_used: i32 = 0;
    let mut boost_score: f64 = 0.0f64;
    let kf_max_boost: f64 = if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_Q as i32 as u32 {
        fclamp(
            (*rc).frames_to_key as f64 * 2.0f64,
            KF_MIN_FRAME_BOOST,
            KF_MAX_FRAME_BOOST,
        ) as f64
    } else {
        KF_MAX_FRAME_BOOST
    };
    if use_avg_stat != 0 {
        num_stat_used = calc_avg_stats(cpi, &raw mut frame_stat);
    }
    i = num_stat_used;
    while i < (*rc).frames_to_key - 1 {
        if use_avg_stat == 0
            && libc::EOF == input_stats(twopass, &raw mut (*cpi).twopass_frame, &raw mut frame_stat)
        {
            break;
        }
        if i > 0 {
            *zero_motion_accumulator =
                if *zero_motion_accumulator < get_zero_motion_factor(&raw mut frame_stat) {
                    *zero_motion_accumulator
                } else {
                    get_zero_motion_factor(&raw mut frame_stat)
                };
        } else {
            *zero_motion_accumulator = frame_stat.pcnt_inter - frame_stat.pcnt_motion;
        }
        if *sr_accumulator < kf_raw_err * 1.50f64 && i <= (*rc).max_gf_interval * 2 {
            let mut frame_boost: f64 = 0.;
            let mut zm_factor: f64 = 0.;
            zm_factor = 0.75f64 + *zero_motion_accumulator / 2.0f64;
            if i < 2 {
                *sr_accumulator = 0.0f64;
            }
            frame_boost = calc_kf_frame_boost(
                &raw mut (*(*cpi).ppi).p_rc,
                frame_info,
                &raw mut frame_stat,
                sr_accumulator,
                kf_max_boost,
            );
            boost_score += frame_boost * zm_factor;
        }
        i += 1;
    }
    return boost_score;
}
pub const MAX_KF_BITS_INTERVAL_SINGLE_PASS: i32 = 5;
unsafe extern "C-unwind" fn find_next_key_frame(
    cpi: *mut AV1_COMP,
    this_frame: *mut FIRSTPASS_STATS,
) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let frame_info: *mut FRAME_INFO = &raw mut (*cpi).frame_info;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let current_frame: *mut CurrentFrame = &raw mut (*cm).current_frame;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let kf_cfg: *const KeyFrameCfg = &(*oxcf).kf_cfg;
    let first_frame: FIRSTPASS_STATS = *this_frame;
    let mut next_frame: FIRSTPASS_STATS = FIRSTPASS_STATS {
        frame: 0.,
        weight: 0.,
        intra_error: 0.,
        frame_avg_wavelet_energy: 0.,
        coded_error: 0.,
        sr_coded_error: 0.,
        lt_coded_error: 0.,
        pcnt_inter: 0.,
        pcnt_motion: 0.,
        pcnt_second_ref: 0.,
        pcnt_neutral: 0.,
        intra_skip_pct: 0.,
        inactive_zone_rows: 0.,
        inactive_zone_cols: 0.,
        MVr: 0.,
        mvr_abs: 0.,
        MVc: 0.,
        mvc_abs: 0.,
        MVrv: 0.,
        MVcv: 0.,
        mv_in_out_count: 0.,
        new_mv_count: 0.,
        duration: 0.,
        count: 0.,
        raw_error_stdev: 0.,
        is_flash: 0,
        noise_var: 0.,
        cor_coeff: 0.,
        log_intra_error: 0.,
        log_coded_error: 0.,
    };
    let firstpass_info: *const FIRSTPASS_INFO = &raw mut (*twopass).firstpass_info;
    memset(
        &raw mut next_frame as *mut FIRSTPASS_STATS as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<FIRSTPASS_STATS>() as usize,
    );
    (*rc).frames_since_key = 0;
    (*p_rc).use_arf_in_this_kf_group =
        is_altref_enabled((*oxcf).gf_cfg.lag_in_frames, (*oxcf).gf_cfg.enable_auto_arf);
    memset(
        gf_group as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<GF_GROUP>() as usize,
    );
    (*cpi).gf_frame_index = 0 as u8;
    (*rc).frames_till_gf_update_due = 0;
    if has_no_stats_stage(cpi) != 0 {
        let num_frames_to_app_forced_key: i32 = detect_app_forced_key(cpi);
        (*p_rc).this_key_frame_forced =
            ((*current_frame).frame_number != 0 as u32 && (*rc).frames_to_key == 0) as i32;
        if num_frames_to_app_forced_key != -1 {
            (*rc).frames_to_key = num_frames_to_app_forced_key;
        } else {
            (*rc).frames_to_key = if 1 > (*kf_cfg).key_freq_max {
                1
            } else {
                (*kf_cfg).key_freq_max
            };
        }
        correct_frames_to_key(cpi);
        (*p_rc).kf_boost = DEFAULT_KF_BOOST;
        (*gf_group).update_type[0] = KF_UPDATE as i32 as FRAME_UPDATE_TYPE;
        return;
    }
    let mut i: i32 = 0;
    let start_position: *const FIRSTPASS_STATS = (*cpi).twopass_frame.stats_in;
    let mut kf_bits: i32 = 0;
    let mut zero_motion_accumulator: f64 = 1.0f64;
    let mut boost_score: f64 = 0.0f64;
    let mut kf_raw_err: f64 = 0.0f64;
    let mut kf_mod_err: f64 = 0.0f64;
    let mut sr_accumulator: f64 = 0.0f64;
    let mut kf_group_avg_error: f64 = 0.0f64;
    let mut frames_to_key: i32 = 0;
    let mut frames_to_key_clipped: i32 = i32::MAX;
    let mut kf_group_bits_clipped: i64 = i64::MAX as i64;
    (*p_rc).this_key_frame_forced = (*p_rc).next_key_frame_forced;
    (*twopass).kf_group_bits = 0 as i64;
    (*twopass).kf_group_error_left = 0 as f64;
    kf_raw_err = (*this_frame).intra_error;
    kf_mod_err = calculate_modified_err(frame_info, twopass, oxcf, this_frame);
    if (*cpi).ext_ratectrl.ready != 0
        && (*cpi).ext_ratectrl.funcs.rc_type as u32 & AOM_RC_GOP as i32 as u32 != 0 as u32
        && ((*cpi).ext_ratectrl.funcs.get_key_frame_decision).is_some()
    {
        let mut key_frame_decision: aom_rc_key_frame_decision_t = aom_rc_key_frame_decision {
            key_frame_show_index: 0,
            key_frame_group_size: 0,
        };
        let codec_status: aom_codec_err_t = av1_extrc_get_key_frame_decision(
            &raw mut (*cpi).ext_ratectrl,
            &raw mut key_frame_decision,
        );
        if codec_status as u32 == AOM_CODEC_OK as i32 as u32 {
            (*rc).frames_to_key = key_frame_decision.key_frame_group_size;
        } else {
            aom_internal_error(
                (*cpi).common.error,
                codec_status,
                b"av1_extrc_get_key_frame_decision() failed\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    } else {
        frames_to_key = define_kf_interval(cpi, firstpass_info, (*kf_cfg).key_freq_max, 1);
        if frames_to_key != -1 {
            (*rc).frames_to_key = if (*kf_cfg).key_freq_max < frames_to_key {
                (*kf_cfg).key_freq_max
            } else {
                frames_to_key
            };
        } else {
            (*rc).frames_to_key = (*kf_cfg).key_freq_max;
        }
    }
    if (*(*cpi).ppi).lap_enabled != 0 {
        correct_frames_to_key(cpi);
    }
    if (*kf_cfg).auto_key as i32 != 0 && (*rc).frames_to_key > (*kf_cfg).key_freq_max {
        let mut tmp_frame: FIRSTPASS_STATS = first_frame;
        (*rc).frames_to_key /= 2;
        reset_fpf_position(&raw mut (*cpi).twopass_frame, start_position);
        i = 0;
        while i < (*rc).frames_to_key {
            if libc::EOF == input_stats(twopass, &raw mut (*cpi).twopass_frame, &raw mut tmp_frame)
            {
                break;
            }
            i += 1;
        }
        (*p_rc).next_key_frame_forced = 1;
    } else if (*cpi).twopass_frame.stats_in
        == (*(*twopass).stats_buf_ctx).stats_in_end as *const FIRSTPASS_STATS
        && is_stat_consumption_stage_twopass(cpi) != 0
        || (*rc).frames_to_key >= (*kf_cfg).key_freq_max
    {
        (*p_rc).next_key_frame_forced = 1;
    } else {
        (*p_rc).next_key_frame_forced = 0;
    }
    let mut kf_group_err: f64 = 0 as f64;
    i = 0;
    while i < (*rc).frames_to_key {
        let this_stats: *const FIRSTPASS_STATS =
            av1_firstpass_info_peek(&raw mut (*twopass).firstpass_info, i);
        if !this_stats.is_null() {
            kf_group_err += calculate_modified_err_new(
                frame_info,
                &(*firstpass_info).total_stats,
                this_stats,
                (*oxcf).rc_cfg.vbrbias,
                (*twopass).modified_error_min,
                (*twopass).modified_error_max,
            );
            (*p_rc).num_stats_used_for_kf_boost += 1;
        }
        i += 1;
    }
    if (*twopass).bits_left > 0 as i64 && (*twopass).modified_error_left > 0.0f64
        || (*(*cpi).ppi).lap_enabled != 0 && (*oxcf).rc_cfg.mode as u32 != AOM_Q as i32 as u32
    {
        let max_bits: i32 = frame_max_bits(rc, oxcf) as i32;
        let mut max_grp_bits: i64 = 0;
        if (*oxcf).rc_cfg.vbr_corpus_complexity_lap != 0 {
            kf_group_avg_error = get_kf_group_avg_error(
                twopass,
                &raw mut (*cpi).twopass_frame,
                &first_frame,
                start_position,
                (*rc).frames_to_key,
            );
        }
        (*twopass).kf_group_bits = get_kf_group_bits(cpi, kf_group_err, kf_group_avg_error);
        max_grp_bits = max_bits as i64 * (*rc).frames_to_key as i64;
        if (*twopass).kf_group_bits > max_grp_bits {
            (*twopass).kf_group_bits = max_grp_bits;
        }
    } else {
        (*twopass).kf_group_bits = 0 as i64;
    }
    (*twopass).kf_group_bits = if 0 as i64 > (*twopass).kf_group_bits {
        0 as i64
    } else {
        (*twopass).kf_group_bits
    };
    if (*(*cpi).ppi).lap_enabled != 0 {
        frames_to_key_clipped = (MAX_KF_BITS_INTERVAL_SINGLE_PASS as f64 * (*cpi).framerate) as i32;
        if (*rc).frames_to_key > frames_to_key_clipped {
            kf_group_bits_clipped = ((*twopass).kf_group_bits as f64 * frames_to_key_clipped as f64
                / (*rc).frames_to_key as f64) as i64;
        }
    }
    reset_fpf_position(&raw mut (*cpi).twopass_frame, start_position);
    boost_score = get_kf_boost_score(
        cpi,
        kf_raw_err,
        &raw mut zero_motion_accumulator,
        &raw mut sr_accumulator,
        0,
    );
    reset_fpf_position(&raw mut (*cpi).twopass_frame, start_position);
    (*twopass).kf_zeromotion_pct = (zero_motion_accumulator * 100.0f64) as i32;
    (*twopass).section_intra_rating = calculate_section_intra_ratio(
        start_position,
        (*(*twopass).stats_buf_ctx).stats_in_end,
        (*rc).frames_to_key,
    ) as u32;
    (*p_rc).kf_boost = boost_score as i32;
    if (*(*cpi).ppi).lap_enabled != 0 {
        if (*oxcf).rc_cfg.mode as u32 == AOM_Q as i32 as u32 {
            (*p_rc).kf_boost = get_projected_kf_boost(cpi);
        } else {
            boost_score = get_kf_boost_score(
                cpi,
                kf_raw_err,
                &raw mut zero_motion_accumulator,
                &raw mut sr_accumulator,
                1,
            );
            reset_fpf_position(&raw mut (*cpi).twopass_frame, start_position);
            (*p_rc).kf_boost += boost_score as i32;
        }
    }
    if zero_motion_accumulator > STATIC_KF_GROUP_FLOAT_THRESH && (*rc).frames_to_key > 8 {
        (*p_rc).kf_boost = if (*p_rc).kf_boost > 5400 {
            (*p_rc).kf_boost
        } else {
            5400
        };
    } else {
        (*p_rc).kf_boost = if (*p_rc).kf_boost > (*rc).frames_to_key * 3 {
            (*p_rc).kf_boost
        } else {
            (*rc).frames_to_key * 3
        };
        (*p_rc).kf_boost = if (*p_rc).kf_boost > 600 {
            (*p_rc).kf_boost
        } else {
            600
        };
    }
    kf_bits = calculate_boost_bits(
        (if (*rc).frames_to_key < frames_to_key_clipped {
            (*rc).frames_to_key
        } else {
            frames_to_key_clipped
        }) - 1,
        (*p_rc).kf_boost,
        if (*twopass).kf_group_bits < kf_group_bits_clipped {
            (*twopass).kf_group_bits
        } else {
            kf_group_bits_clipped
        },
    );
    kf_bits = adjust_boost_bits_for_target_level(cpi, rc, kf_bits, (*twopass).kf_group_bits, 0);
    (*twopass).kf_group_bits -= kf_bits as i64;
    (*gf_group).bit_allocation[0] = kf_bits;
    (*gf_group).update_type[0] = KF_UPDATE as i32 as FRAME_UPDATE_TYPE;
    if (*(*cpi).ppi).lap_enabled != 0 {
        (*twopass).kf_group_error_left = ((*rc).frames_to_key - 1) as f64;
    } else {
        (*twopass).kf_group_error_left = kf_group_err - kf_mod_err;
    }
    (*twopass).modified_error_left -= kf_group_err;
}
unsafe extern "C-unwind" fn get_section_target_bandwidth(cpi: *mut AV1_COMP) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let current_frame: *mut CurrentFrame = &raw mut (*cm).current_frame;
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let mut section_target_bandwidth: i64 = 0;
    let frames_left: i32 = ((*(*(*twopass).stats_buf_ctx).total_stats).count
        - (*current_frame).frame_number as f64) as i32;
    if (*(*cpi).ppi).lap_enabled != 0 {
        section_target_bandwidth = (*rc).avg_frame_bandwidth as i64;
    } else {
        section_target_bandwidth = (*twopass).bits_left / frames_left as i64;
        section_target_bandwidth = if section_target_bandwidth < 2147483647 as i64 {
            section_target_bandwidth
        } else {
            2147483647 as i64
        };
    }
    return section_target_bandwidth as i32;
}
#[inline]
unsafe extern "C-unwind" fn set_twopass_params_based_on_fp_stats(
    cpi: *mut AV1_COMP,
    this_frame_ptr: *const FIRSTPASS_STATS,
) {
    if this_frame_ptr.is_null() {
        return;
    }
    let twopass_frame: *mut TWO_PASS_FRAME = &raw mut (*cpi).twopass_frame;
    (*twopass_frame).mb_av_energy = log1p((*this_frame_ptr).intra_error);
    let total_stats: *const FIRSTPASS_STATS = (*(*(*cpi).ppi).twopass.stats_buf_ctx).total_stats;
    if is_fp_wavelet_energy_invalid(total_stats) == 0 {
        (*twopass_frame).frame_avg_haar_energy = log1p((*this_frame_ptr).frame_avg_wavelet_energy);
    }
    if (*this_frame_ptr).intra_skip_pct >= FC_ANIMATION_THRESH {
        (*twopass_frame).fr_content_type = FC_GRAPHICS_ANIMATION as i32 as FRAME_CONTENT_TYPE;
    } else {
        (*twopass_frame).fr_content_type = FC_NORMAL as i32 as FRAME_CONTENT_TYPE;
    };
}
unsafe extern "C-unwind" fn process_first_pass_stats(
    cpi: *mut AV1_COMP,
    this_frame: *mut FIRSTPASS_STATS,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let current_frame: *mut CurrentFrame = &raw mut (*cm).current_frame;
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let total_stats: *mut FIRSTPASS_STATS = (*(*twopass).stats_buf_ctx).total_stats;
    if (*cpi).oxcf.rc_cfg.mode as u32 != AOM_Q as i32 as u32
        && (*current_frame).frame_number == 0 as u32
        && (*cpi).gf_frame_index as i32 == 0
        && !total_stats.is_null()
        && !((*(*twopass).stats_buf_ctx).total_left_stats).is_null()
    {
        if (*(*cpi).ppi).lap_enabled != 0 {
            *(*(*twopass).stats_buf_ctx).total_left_stats = *total_stats;
        }
        let section_target_bandwidth: i32 = get_section_target_bandwidth(cpi) as i32;
        let section_length: f64 = (*(*(*twopass).stats_buf_ctx).total_left_stats).count;
        let section_error: f64 =
            (*(*(*twopass).stats_buf_ctx).total_left_stats).coded_error / section_length;
        let section_intra_skip: f64 =
            (*(*(*twopass).stats_buf_ctx).total_left_stats).intra_skip_pct / section_length;
        let section_inactive_zone: f64 =
            (*(*(*twopass).stats_buf_ctx).total_left_stats).inactive_zone_rows * 2 as f64
                / ((*cm).mi_params.mb_rows as f64 * section_length);
        let tmp_q: i32 = get_twopass_worst_quality(
            cpi,
            section_error,
            section_intra_skip + section_inactive_zone,
            section_target_bandwidth,
        ) as i32;
        (*rc).active_worst_quality = tmp_q;
        (*rc).ni_av_qi = tmp_q;
        (*p_rc).last_q[INTER_FRAME as i32 as usize] = tmp_q;
        (*p_rc).avg_q = av1_convert_qindex_to_q(tmp_q, (*(*cm).seq_params).bit_depth);
        (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] = tmp_q;
        (*p_rc).last_q[KEY_FRAME as i32 as usize] = (tmp_q + (*cpi).oxcf.rc_cfg.best_allowed_q) / 2;
        (*p_rc).avg_frame_qindex[KEY_FRAME as i32 as usize] =
            (*p_rc).last_q[KEY_FRAME as i32 as usize];
    }
    if (*cpi).twopass_frame.stats_in
        < (*(*twopass).stats_buf_ctx).stats_in_end as *const FIRSTPASS_STATS
    {
        *this_frame = *(*cpi).twopass_frame.stats_in;
        (*cpi).twopass_frame.stats_in = ((*cpi).twopass_frame.stats_in).offset(1);
    }
    set_twopass_params_based_on_fp_stats(cpi, this_frame);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_setup_target_rate")]
pub unsafe extern "C-unwind" fn av1_setup_target_rate(cpi: *mut AV1_COMP) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let target_rate: i32 = (*gf_group).bit_allocation[(*cpi).gf_frame_index as usize];
    if has_no_stats_stage(cpi) != 0 {
        av1_rc_set_frame_target(
            cpi as *mut AV1_COMP,
            target_rate,
            (*cpi).common.width,
            (*cpi).common.height,
        );
    }
    (*rc).base_frame_target = target_rate;
}
unsafe extern "C-unwind" fn mark_flashes(
    first_stats: *mut FIRSTPASS_STATS,
    last_stats: *mut FIRSTPASS_STATS,
) {
    let mut this_stats: *mut FIRSTPASS_STATS = first_stats;
    let mut next_stats: *mut FIRSTPASS_STATS = 0 as *mut FIRSTPASS_STATS;
    while this_stats < last_stats.offset(-(1 as isize)) {
        next_stats = this_stats.offset(1);
        if (*next_stats).pcnt_second_ref > (*next_stats).pcnt_inter
            && (*next_stats).pcnt_second_ref >= 0.5f64
        {
            (*this_stats).is_flash = 1 as i64;
        } else {
            (*this_stats).is_flash = 0 as i64;
        }
        this_stats = next_stats;
    }
    if last_stats.offset(-(1 as isize)) >= first_stats {
        (*last_stats.offset(-(1 as isize))).is_flash = 0 as i64;
    }
}
unsafe extern "C-unwind" fn smooth_filter_noise(
    first_stats: *mut FIRSTPASS_STATS,
    last_stats: *mut FIRSTPASS_STATS,
) -> i32 {
    let len: i32 = last_stats.offset_from(first_stats) as isize as i32;
    let smooth_noise: *mut f64 =
        aom_malloc((len as usize).wrapping_mul(::core::mem::size_of::<f64>() as usize)) as *mut f64;
    if smooth_noise.is_null() {
        return -1;
    }
    let mut i: i32 = 0;
    while i < len {
        let mut total_noise: f64 = 0 as f64;
        let mut total_wt: f64 = 0 as f64;
        let mut j: i32 = -HALF_FILT_LEN;
        while j <= HALF_FILT_LEN {
            let idx: i32 = clamp(i + j, 0, len - 1);
            if !((*first_stats.offset(idx as isize)).is_flash != 0) {
                total_noise += (*first_stats.offset(idx as isize)).noise_var;
                total_wt += 1.0f64;
            }
            j += 1;
        }
        if total_wt > 0.01f64 {
            total_noise /= total_wt;
        } else {
            total_noise = (*first_stats.offset(i as isize)).noise_var;
        }
        *smooth_noise.offset(i as isize) = total_noise;
        i += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < len {
        (*first_stats.offset(i_0 as isize)).noise_var = *smooth_noise.offset(i_0 as isize);
        i_0 += 1;
    }
    aom_free(smooth_noise as *mut core::ffi::c_void);
    return 0;
}
unsafe extern "C-unwind" fn estimate_noise(
    first_stats: *mut FIRSTPASS_STATS,
    last_stats: *mut FIRSTPASS_STATS,
    error_info: *mut aom_internal_error_info,
) {
    let mut this_stats: *mut FIRSTPASS_STATS = 0 as *mut FIRSTPASS_STATS;
    let mut next_stats: *mut FIRSTPASS_STATS = 0 as *mut FIRSTPASS_STATS;
    let mut C1: f64 = 0.;
    let mut C2: f64 = 0.;
    let mut C3: f64 = 0.;
    let mut noise: f64 = 0.;
    this_stats = first_stats.offset(2);
    while this_stats < last_stats {
        (*this_stats).noise_var = 0.0f64;
        if !((*this_stats).is_flash != 0
            || (*this_stats.offset(-(1 as isize))).is_flash != 0
            || (*this_stats.offset(-(2 as isize))).is_flash != 0)
        {
            C1 = (*this_stats.offset(-(1 as isize))).intra_error
                * ((*this_stats).intra_error - (*this_stats).coded_error);
            C2 = (*this_stats.offset(-(2 as isize))).intra_error
                * ((*this_stats.offset(-(1 as isize))).intra_error
                    - (*this_stats.offset(-(1 as isize))).coded_error);
            C3 = (*this_stats.offset(-(2 as isize))).intra_error
                * ((*this_stats).intra_error - (*this_stats).sr_coded_error);
            if !(C1 <= 0 as f64 || C2 <= 0 as f64 || C3 <= 0 as f64) {
                C1 = sqrt(C1);
                C2 = sqrt(C2);
                C3 = sqrt(C3);
                noise = (*this_stats.offset(-(1 as isize))).intra_error - C1 * C2 / C3;
                noise = if noise > 0.01f64 { noise } else { 0.01f64 };
                (*this_stats).noise_var = noise;
            }
        }
        this_stats = this_stats.offset(1);
    }
    this_stats = first_stats.offset(2);
    while this_stats < last_stats {
        if !((*this_stats).is_flash != 0
            || (*this_stats.offset(-(1 as isize))).is_flash != 0
            || (*this_stats.offset(-(2 as isize))).is_flash != 0)
        {
            if (*this_stats).noise_var < 1.0f64 {
                let mut found: i32 = 0;
                next_stats = this_stats.offset(1);
                while next_stats < last_stats {
                    if (*next_stats).is_flash != 0
                        || (*next_stats.offset(-(1 as isize))).is_flash != 0
                        || (*next_stats.offset(-(2 as isize))).is_flash != 0
                        || (*next_stats).noise_var < 1.0f64
                    {
                        next_stats = next_stats.offset(1);
                    } else {
                        found = 1;
                        (*this_stats).noise_var = (*next_stats).noise_var;
                        break;
                    }
                }
                if !(found != 0) {
                    next_stats = this_stats.offset(-(1 as isize));
                    while next_stats >= first_stats.offset(2) {
                        if (*next_stats).is_flash != 0
                            || (*next_stats.offset(-(1 as isize))).is_flash != 0
                            || (*next_stats.offset(-(2 as isize))).is_flash != 0
                            || (*next_stats).noise_var < 1.0f64
                        {
                            next_stats = next_stats.offset(-1);
                        } else {
                            (*this_stats).noise_var = (*next_stats).noise_var;
                            break;
                        }
                    }
                }
            }
        }
        this_stats = this_stats.offset(1);
    }
    this_stats = first_stats.offset(2);
    while this_stats < last_stats {
        if (*this_stats).is_flash != 0
            || (*this_stats.offset(-(1 as isize))).is_flash != 0
            || (*this_stats.offset(-(2 as isize))).is_flash != 0
        {
            let mut found_0: i32 = 0;
            next_stats = this_stats.offset(1);
            while next_stats < last_stats {
                if (*next_stats).is_flash != 0
                    || (*next_stats.offset(-(1 as isize))).is_flash != 0
                    || (*next_stats.offset(-(2 as isize))).is_flash != 0
                {
                    next_stats = next_stats.offset(1);
                } else {
                    found_0 = 1;
                    (*this_stats).noise_var = (*next_stats).noise_var;
                    break;
                }
            }
            if !(found_0 != 0) {
                next_stats = this_stats.offset(-(1 as isize));
                while next_stats >= first_stats.offset(2) {
                    if (*next_stats).is_flash != 0
                        || (*next_stats.offset(-(1 as isize))).is_flash != 0
                        || (*next_stats.offset(-(2 as isize))).is_flash != 0
                    {
                        next_stats = next_stats.offset(-1);
                    } else {
                        (*this_stats).noise_var = (*next_stats).noise_var;
                        break;
                    }
                }
            }
        }
        this_stats = this_stats.offset(1);
    }
    this_stats = first_stats;
    while this_stats < first_stats.offset(2) && first_stats.offset(2) < last_stats {
        (*this_stats).noise_var = (*first_stats.offset(2)).noise_var;
        this_stats = this_stats.offset(1);
    }
    if smooth_filter_noise(first_stats, last_stats) == -1 {
        aom_internal_error(
            error_info,
            AOM_CODEC_MEM_ERROR,
            b"Error allocating buffers in smooth_filter_noise()\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
}
unsafe extern "C-unwind" fn estimate_coeff(
    first_stats: *mut FIRSTPASS_STATS,
    last_stats: *mut FIRSTPASS_STATS,
) {
    let mut this_stats: *mut FIRSTPASS_STATS = 0 as *mut FIRSTPASS_STATS;
    this_stats = first_stats.offset(1);
    while this_stats < last_stats {
        let C: f64 = sqrt(
            if (*this_stats.offset(-(1 as isize))).intra_error
                * ((*this_stats).intra_error - (*this_stats).coded_error)
                > 0.001f64
            {
                (*this_stats.offset(-(1 as isize))).intra_error
                    * ((*this_stats).intra_error - (*this_stats).coded_error)
            } else {
                0.001f64
            },
        ) as f64;
        let cor_coeff: f64 = C
            / (if (*this_stats.offset(-(1 as isize))).intra_error - (*this_stats).noise_var
                > 0.001f64
            {
                (*this_stats.offset(-(1 as isize))).intra_error - (*this_stats).noise_var
            } else {
                0.001f64
            });
        (*this_stats).cor_coeff = cor_coeff
            * sqrt(
                (if (*this_stats.offset(-(1 as isize))).intra_error - (*this_stats).noise_var
                    > 0.001f64
                {
                    (*this_stats.offset(-(1 as isize))).intra_error - (*this_stats).noise_var
                } else {
                    0.001f64
                }) / (if (*this_stats).intra_error - (*this_stats).noise_var > 0.001f64 {
                    (*this_stats).intra_error - (*this_stats).noise_var
                } else {
                    0.001f64
                }),
            );
        (*this_stats).cor_coeff = fclamp((*this_stats).cor_coeff, 0.0f64, 1.0f64);
        this_stats = this_stats.offset(1);
    }
    (*first_stats).cor_coeff = 1.0f64;
}
unsafe extern "C-unwind" fn get_one_pass_rt_lag_params(
    cpi: *mut AV1_COMP,
    mut frame_flags: u32,
    frame_params: *mut EncodeFrameParams,
) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let frames_to_next_forced_key: i32 = detect_app_forced_key(cpi) as i32;
    if frames_to_next_forced_key == 0 {
        (*rc).frames_to_key = 0;
        frame_flags &= FRAMEFLAGS_KEY as i32 as u32;
    } else if frames_to_next_forced_key > 0 && frames_to_next_forced_key < (*rc).frames_to_key {
        (*rc).frames_to_key = frames_to_next_forced_key;
    }
    (*frame_params).frame_type = (*gf_group).frame_type[(*cpi).gf_frame_index as usize];
    if ((*cpi).gf_frame_index as i32) < (*gf_group).size
        && frame_flags & FRAMEFLAGS_KEY as i32 as u32 == 0
    {
        av1_setup_target_rate(cpi);
    }
    if (*rc).frames_to_key <= 0 {
        let kf_cfg: *const KeyFrameCfg = &(*oxcf).kf_cfg;
        if cfg!(debug_assertions) as i32 != 0 && !((*rc).frames_to_key == 0) {
            crate::platform::ferrisma_assert_fail(
                b"rc->frames_to_key == 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/pass2_strategy.c\0" as *const u8
                    as *const core::ffi::c_char,
                3926 as u32,
                (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                    *b"get_one_pass_rt_lag_params\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*frame_params).frame_type = KEY_FRAME as i32 as FRAME_TYPE;
        (*rc).frames_since_key = 0;
        (*p_rc).use_arf_in_this_kf_group =
            is_altref_enabled((*oxcf).gf_cfg.lag_in_frames, (*oxcf).gf_cfg.enable_auto_arf);
        memset(
            gf_group as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<GF_GROUP>() as usize,
        );
        (*cpi).gf_frame_index = 0 as u8;
        (*rc).frames_till_gf_update_due = 0;
        let num_frames_to_app_forced_key: i32 = detect_app_forced_key(cpi);
        (*p_rc).this_key_frame_forced = ((*cpi).common.current_frame.frame_number != 0 as u32
            && (*rc).frames_to_key == 0) as i32;
        if num_frames_to_app_forced_key != -1 {
            (*rc).frames_to_key = num_frames_to_app_forced_key;
        } else {
            (*rc).frames_to_key = if 1 > (*kf_cfg).key_freq_max {
                1
            } else {
                (*kf_cfg).key_freq_max
            };
        }
        correct_frames_to_key(cpi);
        (*p_rc).kf_boost = DEFAULT_KF_BOOST;
        (*gf_group).update_type[0] = KF_UPDATE as i32 as FRAME_UPDATE_TYPE;
    }
    if (*cpi).gf_frame_index as i32 == (*gf_group).size {
        let mut max_gop_length: i32 = if (*oxcf).gf_cfg.lag_in_frames >= 32 {
            if 32 < (*oxcf).gf_cfg.lag_in_frames - (*oxcf).algo_cfg.arnr_max_frames / 2 {
                32
            } else {
                (*oxcf).gf_cfg.lag_in_frames - (*oxcf).algo_cfg.arnr_max_frames / 2
            }
        } else {
            MAX_GF_LENGTH_LAP
        };
        max_gop_length = if max_gop_length < (*rc).frames_to_key {
            max_gop_length
        } else {
            (*rc).frames_to_key
        };
        let mut num_frames: i32 = 1;
        let mut scene_change_gop_frame_index: i32 = 0;
        (*rc).frame_source_sad_lag[0] = 0 as u64;
        (*rc).avg_source_sad = 0 as u64;
        let mut i: i32 = 1;
        while i < max_gop_length {
            let mut frame_input: EncodeFrameInput = EncodeFrameInput {
                source: 0 as *mut YV12_BUFFER_CONFIG,
                last_source: 0 as *mut YV12_BUFFER_CONFIG,
                ts_duration: 0,
            };
            memset(
                &raw mut frame_input as *mut EncodeFrameInput as *mut core::ffi::c_void,
                0,
                ::core::mem::size_of::<EncodeFrameInput>() as usize,
            );
            let e: *mut lookahead_entry =
                av1_lookahead_peek((*(*cpi).ppi).lookahead, i, (*cpi).compressor_stage);
            let e_prev: *mut lookahead_entry =
                av1_lookahead_peek((*(*cpi).ppi).lookahead, i - 1, (*cpi).compressor_stage);
            if !e.is_null() && !e_prev.is_null() {
                frame_input.source = &raw mut (*e).img;
                frame_input.last_source = &raw mut (*e_prev).img;
                (*rc).high_source_sad_lag[i as usize] = -1;
                (*rc).frame_source_sad_lag[i as usize] = 0 as u64;
                av1_rc_scene_detection_onepass_rt(cpi as *mut AV1_COMP, &raw mut frame_input);
                (*rc).high_source_sad_lag[i as usize] = (*rc).high_source_sad;
                (*rc).frame_source_sad_lag[i as usize] = (*rc).frame_source_sad;
                if (*rc).high_source_sad_lag[i as usize] == 1 && i > 1 {
                    scene_change_gop_frame_index = i;
                    break;
                } else {
                    num_frames += 1;
                    (*rc).frame_source_sad_lag[0] = ((*rc).frame_source_sad_lag[0])
                        .wrapping_add((*rc).frame_source_sad_lag[i as usize]);
                }
            }
            i += 1;
        }
        if scene_change_gop_frame_index > 0 {
            max_gop_length = if max_gop_length < scene_change_gop_frame_index {
                max_gop_length
            } else {
                scene_change_gop_frame_index
            };
        }
        (*rc).frame_source_sad_lag[0] =
            ((*rc).frame_source_sad_lag[0]).wrapping_div(num_frames as u64);
        calculate_gf_length(cpi, max_gop_length, MAX_NUM_GF_INTERVALS);
        define_gf_group(cpi, frame_params, 0);
        (*rc).frames_till_gf_update_due = (*p_rc).baseline_gf_interval;
        (*frame_params).frame_type = (*gf_group).frame_type[(*cpi).gf_frame_index as usize];
        av1_setup_target_rate(cpi);
        (*rc).high_source_sad = 0;
        (*rc).frame_source_sad = u64::MAX as u64;
        (*rc).avg_source_sad = 0 as u64;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_second_pass_params"
)]
pub unsafe extern "C-unwind" fn av1_get_second_pass_params(
    cpi: *mut AV1_COMP,
    frame_params: *mut EncodeFrameParams,
    mut frame_flags: u32,
) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    if is_one_pass_rt_lag_params(cpi) != 0 {
        get_one_pass_rt_lag_params(cpi, frame_flags, frame_params);
        return;
    }
    if (*cpi).ext_ratectrl.ready != 0
        && (*cpi).ext_ratectrl.funcs.rc_type as u32 & AOM_RC_GOP as i32 as u32 != 0 as u32
        && ((*cpi).ext_ratectrl.funcs.get_gop_decision).is_some()
    {
        (*frame_params).show_frame =
            !((*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32 == ARF_UPDATE as i32
                || (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32
                    == INTNL_ARF_UPDATE as i32) as i32;
    }
    if (*cpi).use_ducky_encode != 0
        && (*cpi).ducky_encode_info.frame_info.gop_mode as i32 == DUCKY_ENCODE_GOP_MODE_RCL as i32
    {
        (*frame_params).frame_type = (*gf_group).frame_type[(*cpi).gf_frame_index as usize];
        (*frame_params).show_frame =
            !((*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32 == ARF_UPDATE as i32
                || (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32
                    == INTNL_ARF_UPDATE as i32) as i32;
        if (*cpi).gf_frame_index as i32 == 0 {
            av1_tf_info_reset(&raw mut (*(*cpi).ppi).tf_info);
            av1_tf_info_filtering(
                &raw mut (*(*cpi).ppi).tf_info,
                cpi as *mut AV1_COMP,
                gf_group,
            );
        }
        return;
    }
    if (*cpi).common.current_frame.frame_number == 0 as u32
        && ((*cpi).ext_ratectrl.funcs.send_firstpass_stats).is_some()
    {
        let codec_status: aom_codec_err_t = av1_extrc_send_firstpass_stats(
            &raw mut (*cpi).ext_ratectrl,
            &raw mut (*(*cpi).ppi).twopass.firstpass_info,
        ) as aom_codec_err_t;
        if codec_status as u32 != AOM_CODEC_OK as i32 as u32 {
            aom_internal_error(
                (*cpi).common.error,
                codec_status,
                b"av1_extrc_send_firstpass_stats() failed\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    let start_pos: *const FIRSTPASS_STATS = (*cpi).twopass_frame.stats_in;
    let mut update_total_stats: i32 = 0;
    if is_stat_consumption_stage(cpi) != 0 && ((*cpi).twopass_frame.stats_in).is_null() {
        return;
    }
    let frames_to_next_forced_key: i32 = detect_app_forced_key(cpi) as i32;
    if frames_to_next_forced_key == 0 {
        (*rc).frames_to_key = 0;
        frame_flags &= FRAMEFLAGS_KEY as i32 as u32;
    } else if frames_to_next_forced_key > 0 && frames_to_next_forced_key < (*rc).frames_to_key {
        (*rc).frames_to_key = frames_to_next_forced_key;
    }
    if cfg!(debug_assertions) as i32 != 0 && ((*cpi).twopass_frame.stats_in).is_null() {
        crate::platform::ferrisma_assert_fail(
            b"cpi->twopass_frame.stats_in != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pass2_strategy.c\0" as *const u8 as *const core::ffi::c_char,
            4063 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"av1_get_second_pass_params\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let update_type: i32 = (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32;
    (*frame_params).frame_type = (*gf_group).frame_type[(*cpi).gf_frame_index as usize];
    if ((*cpi).gf_frame_index as i32) < (*gf_group).size
        && frame_flags & FRAMEFLAGS_KEY as i32 as u32 == 0
    {
        if cfg!(debug_assertions) as i32 != 0
            && !(((*cpi).gf_frame_index as i32) < (*gf_group).size)
        {
            crate::platform::ferrisma_assert_fail(
                b"cpi->gf_frame_index < gf_group->size\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/pass2_strategy.c\0" as *const u8
                    as *const core::ffi::c_char,
                4068 as u32,
                (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                    *b"av1_get_second_pass_params\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        av1_setup_target_rate(cpi);
        if update_type == ARF_UPDATE as i32 || update_type == INTNL_ARF_UPDATE as i32 {
            let this_frame_ptr: *const FIRSTPASS_STATS = read_frame_stats(
                twopass,
                &raw mut (*cpi).twopass_frame,
                (*gf_group).arf_src_offset[(*cpi).gf_frame_index as usize] as i32,
            ) as *const FIRSTPASS_STATS;
            set_twopass_params_based_on_fp_stats(cpi, this_frame_ptr);
            return;
        }
    }
    if (*oxcf).rc_cfg.mode as u32 == AOM_Q as i32 as u32 {
        (*rc).active_worst_quality = (*oxcf).rc_cfg.cq_level;
    }
    if (*cpi).gf_frame_index as i32 == (*gf_group).size {
        if (*(*cpi).ppi).lap_enabled != 0 && (*(*cpi).ppi).p_rc.enable_scenecut_detection != 0 {
            let num_frames_to_detect_scenecut: i32 = MAX_GF_LENGTH_LAP + 1;
            let frames_to_key: i32 = define_kf_interval(
                cpi,
                &raw mut (*twopass).firstpass_info,
                num_frames_to_detect_scenecut,
                0,
            ) as i32;
            if frames_to_key != -1 {
                (*rc).frames_to_key = if (*rc).frames_to_key < frames_to_key {
                    (*rc).frames_to_key
                } else {
                    frames_to_key
                };
            }
        }
    }
    let mut this_frame: FIRSTPASS_STATS = FIRSTPASS_STATS {
        frame: 0.,
        weight: 0.,
        intra_error: 0.,
        frame_avg_wavelet_energy: 0.,
        coded_error: 0.,
        sr_coded_error: 0.,
        lt_coded_error: 0.,
        pcnt_inter: 0.,
        pcnt_motion: 0.,
        pcnt_second_ref: 0.,
        pcnt_neutral: 0.,
        intra_skip_pct: 0.,
        inactive_zone_rows: 0.,
        inactive_zone_cols: 0.,
        MVr: 0.,
        mvr_abs: 0.,
        MVc: 0.,
        mvc_abs: 0.,
        MVrv: 0.,
        MVcv: 0.,
        mv_in_out_count: 0.,
        new_mv_count: 0.,
        duration: 0.,
        count: 0.,
        raw_error_stdev: 0.,
        is_flash: 0,
        noise_var: 0.,
        cor_coeff: 0.,
        log_intra_error: 0.,
        log_coded_error: 0.,
    };
    memset(
        &raw mut this_frame as *mut FIRSTPASS_STATS as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<FIRSTPASS_STATS>() as usize,
    );
    if is_stat_consumption_stage(cpi) != 0 {
        if ((*cpi).gf_frame_index as i32) < (*gf_group).size || (*rc).frames_to_key == 0 {
            process_first_pass_stats(cpi, &raw mut this_frame);
            update_total_stats = 1;
        }
    } else {
        (*rc).active_worst_quality = (*oxcf).rc_cfg.cq_level;
    }
    let mut this_frame_copy: FIRSTPASS_STATS = FIRSTPASS_STATS {
        frame: 0.,
        weight: 0.,
        intra_error: 0.,
        frame_avg_wavelet_energy: 0.,
        coded_error: 0.,
        sr_coded_error: 0.,
        lt_coded_error: 0.,
        pcnt_inter: 0.,
        pcnt_motion: 0.,
        pcnt_second_ref: 0.,
        pcnt_neutral: 0.,
        intra_skip_pct: 0.,
        inactive_zone_rows: 0.,
        inactive_zone_cols: 0.,
        MVr: 0.,
        mvr_abs: 0.,
        MVc: 0.,
        mvc_abs: 0.,
        MVrv: 0.,
        MVcv: 0.,
        mv_in_out_count: 0.,
        new_mv_count: 0.,
        duration: 0.,
        count: 0.,
        raw_error_stdev: 0.,
        is_flash: 0,
        noise_var: 0.,
        cor_coeff: 0.,
        log_intra_error: 0.,
        log_coded_error: 0.,
    };
    this_frame_copy = this_frame;
    if (*rc).frames_to_key <= 0 {
        if cfg!(debug_assertions) as i32 != 0 && !((*rc).frames_to_key == 0) {
            crate::platform::ferrisma_assert_fail(
                b"rc->frames_to_key == 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/pass2_strategy.c\0" as *const u8
                    as *const core::ffi::c_char,
                4113 as u32,
                (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                    *b"av1_get_second_pass_params\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*frame_params).frame_type = KEY_FRAME as i32 as FRAME_TYPE;
        find_next_key_frame(cpi, &raw mut this_frame);
        this_frame = this_frame_copy;
        (*(*cpi).ppi).tpl_data.prev_gop_arf_disp_order = -1 as i64;
    }
    if (*rc).frames_to_fwd_kf <= 0 {
        (*rc).frames_to_fwd_kf = (*oxcf).kf_cfg.fwd_kf_dist;
    }
    if (*cpi).gf_frame_index as i32 == (*gf_group).size {
        av1_tf_info_reset(&raw mut (*(*cpi).ppi).tf_info);
        let mut max_gop_length: i32 = if (*oxcf).gf_cfg.lag_in_frames >= 32 {
            if 32 < (*oxcf).gf_cfg.lag_in_frames - (*oxcf).algo_cfg.arnr_max_frames / 2 {
                32
            } else {
                (*oxcf).gf_cfg.lag_in_frames - (*oxcf).algo_cfg.arnr_max_frames / 2
            }
        } else {
            MAX_GF_LENGTH_LAP
        };
        if (*oxcf).kf_cfg.fwd_kf_dist > 0 {
            max_gop_length = if ((*rc).frames_to_fwd_kf + 1) < max_gop_length {
                (*rc).frames_to_fwd_kf + 1
            } else {
                max_gop_length
            };
        }
        if (*oxcf).gf_cfg.lag_in_frames == 0 {
            max_gop_length = (*rc).max_gf_interval;
        }
        max_gop_length = if max_gop_length < (*rc).frames_to_key {
            max_gop_length
        } else {
            (*rc).frames_to_key
        };
        if (*rc).frames_since_key == 0
            || (*rc).frames_since_key == 1
            || (*p_rc).frames_till_regions_update - (*rc).frames_since_key < (*rc).frames_to_key
                && (*p_rc).frames_till_regions_update - (*rc).frames_since_key < max_gop_length + 1
        {
            let mut rest_frames: i32 = if (*rc).frames_to_key < 150 {
                (*rc).frames_to_key
            } else {
                150
            };
            let mut available_frames: i32 = ((*(*twopass).stats_buf_ctx).stats_in_end)
                .offset_from((*cpi).twopass_frame.stats_in)
                as isize as i32;
            if (*(*cpi).ppi).lap_enabled == 0 {
                available_frames += ((*rc).frames_since_key == 0) as i32;
            }
            rest_frames = if rest_frames < available_frames {
                rest_frames
            } else {
                available_frames
            };
            (*p_rc).frames_till_regions_update = rest_frames;
            let mut ret: i32 = 0;
            if (*(*cpi).ppi).lap_enabled != 0 {
                mark_flashes(
                    (*(*twopass).stats_buf_ctx).stats_in_start,
                    (*(*twopass).stats_buf_ctx).stats_in_end,
                );
                estimate_noise(
                    (*(*twopass).stats_buf_ctx).stats_in_start,
                    (*(*twopass).stats_buf_ctx).stats_in_end,
                    (*cpi).common.error,
                );
                estimate_coeff(
                    (*(*twopass).stats_buf_ctx).stats_in_start,
                    (*(*twopass).stats_buf_ctx).stats_in_end,
                );
                ret = identify_regions(
                    (*cpi).twopass_frame.stats_in,
                    rest_frames,
                    0,
                    ((*p_rc).regions).as_mut_ptr(),
                    &raw mut (*p_rc).num_regions,
                );
            } else {
                ret = identify_regions(
                    ((*cpi).twopass_frame.stats_in)
                        .offset(-(((*rc).frames_since_key == 0) as i32 as isize)),
                    rest_frames,
                    0,
                    ((*p_rc).regions).as_mut_ptr(),
                    &raw mut (*p_rc).num_regions,
                );
            }
            if ret == -1 {
                aom_internal_error(
                    (*cpi).common.error,
                    AOM_CODEC_MEM_ERROR,
                    b"Error allocating buffers in identify_regions\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        let cur_region_idx: i32 = find_regions_index(
            ((*p_rc).regions).as_mut_ptr(),
            (*p_rc).num_regions,
            (*rc).frames_since_key - (*p_rc).regions_offset,
        );
        if cur_region_idx >= 0
            && (*p_rc).regions[cur_region_idx as usize].type_0 as u32
                == SCENECUT_REGION as i32 as u32
            || (*rc).frames_since_key == 0
        {
            (*(*cpi).ppi).gf_state.arf_gf_boost_lst = 0;
        }
        let need_gf_len: i32 = 1;
        if need_gf_len != 0 {
            if (*rc).intervals_till_gf_calculate_due == 0 || 1 != 0 {
                calculate_gf_length(cpi, max_gop_length, MAX_NUM_GF_INTERVALS);
            }
            if max_gop_length > 16
                && (*oxcf).algo_cfg.enable_tpl_model as i32 != 0
                && (*oxcf).gf_cfg.lag_in_frames >= 32
                && (*cpi).sf.tpl_sf.gop_length_decision_method != 3
            {
                let this_idx: i32 = (*rc).frames_since_key
                    + (*p_rc).gf_intervals[(*p_rc).cur_gf_index as usize]
                    - (*p_rc).regions_offset
                    - 1;
                let this_region: i32 = find_regions_index(
                    ((*p_rc).regions).as_mut_ptr(),
                    (*p_rc).num_regions,
                    this_idx,
                );
                let next_region: i32 = find_regions_index(
                    ((*p_rc).regions).as_mut_ptr(),
                    (*p_rc).num_regions,
                    this_idx + 1,
                );
                let is_last_scenecut: i32 =
                    ((*p_rc).gf_intervals[(*p_rc).cur_gf_index as usize] >= (*rc).frames_to_key
                        || this_region != -1
                            && (*p_rc).regions[this_region as usize].type_0 as u32
                                == SCENECUT_REGION as i32 as u32
                        || next_region != -1
                            && (*p_rc).regions[next_region as usize].type_0 as u32
                                == SCENECUT_REGION as i32 as u32) as i32;
                let ori_gf_int: i32 = (*p_rc).gf_intervals[(*p_rc).cur_gf_index as usize];
                if (*p_rc).gf_intervals[(*p_rc).cur_gf_index as usize] > 16
                    && (*rc).min_gf_interval <= 16
                {
                    define_gf_group(cpi, frame_params, 0);
                    av1_tf_info_filtering(
                        &raw mut (*(*cpi).ppi).tf_info,
                        cpi as *mut AV1_COMP,
                        gf_group,
                    );
                    this_frame = this_frame_copy;
                    if is_shorter_gf_interval_better(cpi, frame_params) != 0 {
                        max_gop_length = 16;
                        calculate_gf_length(cpi, max_gop_length, 1);
                        if is_last_scenecut != 0
                            && ori_gf_int - (*p_rc).gf_intervals[(*p_rc).cur_gf_index as usize] < 4
                        {
                            (*p_rc).gf_intervals[(*p_rc).cur_gf_index as usize] = ori_gf_int;
                        }
                    }
                }
            }
        }
        define_gf_group(cpi, frame_params, 0);
        if (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32 != ARF_UPDATE as i32
            && (*rc).frames_since_key > 0
        {
            process_first_pass_stats(cpi, &raw mut this_frame);
        }
        define_gf_group(cpi, frame_params, 1);
        av1_tf_info_filtering(
            &raw mut (*(*cpi).ppi).tf_info,
            cpi as *mut AV1_COMP,
            gf_group,
        );
        (*rc).frames_till_gf_update_due = (*p_rc).baseline_gf_interval;
        if cfg!(debug_assertions) as i32 != 0 && !((*cpi).gf_frame_index as i32 == 0) {
            crate::platform::ferrisma_assert_fail(
                b"cpi->gf_frame_index == 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/pass2_strategy.c\0" as *const u8
                    as *const core::ffi::c_char,
                4300 as u32,
                (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                    *b"av1_get_second_pass_params\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if cfg!(debug_assertions) as i32 != 0 && !(((*cpi).gf_frame_index as i32) < (*gf_group).size) {
        crate::platform::ferrisma_assert_fail(
            b"cpi->gf_frame_index < gf_group->size\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pass2_strategy.c\0" as *const u8 as *const core::ffi::c_char,
            4315 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"av1_get_second_pass_params\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32 == ARF_UPDATE as i32
        || (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32 == INTNL_ARF_UPDATE as i32
    {
        reset_fpf_position(&raw mut (*cpi).twopass_frame, start_pos);
        let this_frame_ptr_0: *const FIRSTPASS_STATS = read_frame_stats(
            twopass,
            &raw mut (*cpi).twopass_frame,
            (*gf_group).arf_src_offset[(*cpi).gf_frame_index as usize] as i32,
        ) as *const FIRSTPASS_STATS;
        set_twopass_params_based_on_fp_stats(cpi, this_frame_ptr_0);
    } else {
        (*cpi).twopass_frame.this_frame = if update_total_stats != 0 {
            start_pos
        } else {
            0 as *const FIRSTPASS_STATS
        };
    }
    (*frame_params).frame_type = (*gf_group).frame_type[(*cpi).gf_frame_index as usize];
    av1_setup_target_rate(cpi);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_init_second_pass")]
pub unsafe extern "C-unwind" fn av1_init_second_pass(cpi: *mut AV1_COMP) {
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let frame_info: *mut FRAME_INFO = &raw mut (*cpi).frame_info;
    let mut frame_rate: f64 = 0.;
    let mut stats: *mut FIRSTPASS_STATS = 0 as *mut FIRSTPASS_STATS;
    if ((*(*twopass).stats_buf_ctx).stats_in_end).is_null() {
        return;
    }
    mark_flashes(
        (*(*twopass).stats_buf_ctx).stats_in_start,
        (*(*twopass).stats_buf_ctx).stats_in_end,
    );
    estimate_noise(
        (*(*twopass).stats_buf_ctx).stats_in_start,
        (*(*twopass).stats_buf_ctx).stats_in_end,
        (*cpi).common.error,
    );
    estimate_coeff(
        (*(*twopass).stats_buf_ctx).stats_in_start,
        (*(*twopass).stats_buf_ctx).stats_in_end,
    );
    stats = (*(*twopass).stats_buf_ctx).total_stats;
    *stats = *(*(*twopass).stats_buf_ctx).stats_in_end;
    *(*(*twopass).stats_buf_ctx).total_left_stats = *stats;
    frame_rate = 10000000.0f64 * (*stats).count / (*stats).duration;
    av1_new_framerate(cpi, frame_rate);
    (*twopass).bits_left =
        ((*stats).duration * (*oxcf).rc_cfg.target_bandwidth as f64 / 10000000.0f64) as i64;
    (*twopass).sr_update_lag = 1;
    let avg_error: f64 = (*stats).coded_error
        / (if (*stats).count < 0 as f64 {
            (*stats).count - 0.000001f64
        } else {
            (*stats).count + 0.000001f64
        });
    let mut s: *const FIRSTPASS_STATS = (*cpi).twopass_frame.stats_in;
    let mut modified_error_total: f64 = 0.0f64;
    (*twopass).modified_error_min = avg_error * (*oxcf).rc_cfg.vbrmin_section as f64 / 100 as f64;
    (*twopass).modified_error_max = avg_error * (*oxcf).rc_cfg.vbrmax_section as f64 / 100 as f64;
    while s < (*(*twopass).stats_buf_ctx).stats_in_end as *const FIRSTPASS_STATS {
        modified_error_total += calculate_modified_err(frame_info, twopass, oxcf, s);
        s = s.offset(1);
    }
    (*twopass).modified_error_left = modified_error_total;
    (*(*cpi).ppi).p_rc.vbr_bits_off_target = 0 as i64;
    (*(*cpi).ppi).p_rc.vbr_bits_off_target_fast = 0 as i64;
    (*(*cpi).ppi).p_rc.rate_error_estimate = 0;
    (*twopass).kf_zeromotion_pct = 100;
    (*twopass).last_kfgroup_zeromotion_pct = 100;
    (*twopass).bpm_factor = 1.0f64;
    (*twopass).rolling_arf_group_target_bits = 1;
    (*twopass).rolling_arf_group_actual_bits = 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_init_single_pass_lap"
)]
pub unsafe extern "C-unwind" fn av1_init_single_pass_lap(cpi: *mut AV1_COMP) {
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    if ((*(*twopass).stats_buf_ctx).stats_in_end).is_null() {
        return;
    }
    (*twopass).sr_update_lag = 1;
    (*twopass).bits_left = 0 as i64;
    (*twopass).modified_error_min = 0.0f64;
    (*twopass).modified_error_max = 0.0f64;
    (*twopass).modified_error_left = 0.0f64;
    (*(*cpi).ppi).p_rc.vbr_bits_off_target = 0 as i64;
    (*(*cpi).ppi).p_rc.vbr_bits_off_target_fast = 0 as i64;
    (*(*cpi).ppi).p_rc.rate_error_estimate = 0;
    (*twopass).kf_zeromotion_pct = 100;
    (*twopass).last_kfgroup_zeromotion_pct = 100;
    (*twopass).bpm_factor = 1.0f64;
    (*twopass).rolling_arf_group_target_bits = 1;
    (*twopass).rolling_arf_group_actual_bits = 1;
}
pub const MINQ_ADJ_LIMIT: i32 = 48;
pub const MINQ_ADJ_LIMIT_CQ: i32 = 20;
pub const HIGH_UNDERSHOOT_RATIO: i32 = 2;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_twopass_postencode_update"
)]
pub unsafe extern "C-unwind" fn av1_twopass_postencode_update(cpi: *mut AV1_COMP) {
    let twopass: *mut TWO_PASS = &raw mut (*(*cpi).ppi).twopass;
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let rc_cfg: *const RateControlCfg = &raw mut (*cpi).oxcf.rc_cfg;
    if is_stat_consumption_stage(cpi) != 0
        && !((*cpi).use_ducky_encode != 0
            && (*cpi).ducky_encode_info.frame_info.gop_mode as i32
                == DUCKY_ENCODE_GOP_MODE_RCL as i32)
        && (((*cpi).gf_frame_index as i32) < (*(*cpi).ppi).gf_group.size
            || (*rc).frames_to_key == 0)
    {
        let update_type: i32 =
            (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize] as i32;
        if update_type != ARF_UPDATE as i32 && update_type != INTNL_ARF_UPDATE as i32 {
            let mut this_frame: FIRSTPASS_STATS = FIRSTPASS_STATS {
                frame: 0.,
                weight: 0.,
                intra_error: 0.,
                frame_avg_wavelet_energy: 0.,
                coded_error: 0.,
                sr_coded_error: 0.,
                lt_coded_error: 0.,
                pcnt_inter: 0.,
                pcnt_motion: 0.,
                pcnt_second_ref: 0.,
                pcnt_neutral: 0.,
                intra_skip_pct: 0.,
                inactive_zone_rows: 0.,
                inactive_zone_cols: 0.,
                MVr: 0.,
                mvr_abs: 0.,
                MVc: 0.,
                mvc_abs: 0.,
                MVrv: 0.,
                MVcv: 0.,
                mv_in_out_count: 0.,
                new_mv_count: 0.,
                duration: 0.,
                count: 0.,
                raw_error_stdev: 0.,
                is_flash: 0,
                noise_var: 0.,
                cor_coeff: 0.,
                log_intra_error: 0.,
                log_coded_error: 0.,
            };
            if cfg!(debug_assertions) as i32 != 0
                && !((*cpi).twopass_frame.stats_in
                    > (*(*twopass).stats_buf_ctx).stats_in_start as *const FIRSTPASS_STATS)
            {
                crate::platform::ferrisma_assert_fail(
                    b"cpi->twopass_frame.stats_in > twopass->stats_buf_ctx->stats_in_start\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/pass2_strategy.c\0" as *const u8
                        as *const core::ffi::c_char,
                    4464 as u32,
                    (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                        *b"av1_twopass_postencode_update\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*cpi).twopass_frame.stats_in = ((*cpi).twopass_frame.stats_in).offset(-1);
            if (*(*cpi).ppi).lap_enabled != 0 {
                input_stats_lap(twopass, &raw mut (*cpi).twopass_frame, &raw mut this_frame);
            } else {
                input_stats(twopass, &raw mut (*cpi).twopass_frame, &raw mut this_frame);
            }
        } else if (*(*cpi).ppi).lap_enabled != 0 {
            (*cpi).twopass_frame.stats_in = (*(*twopass).stats_buf_ctx).stats_in_start;
        }
    }
    (*p_rc).vbr_bits_off_target += ((*rc).base_frame_target - (*rc).projected_frame_size) as i64;
    (*twopass).bits_left = if (*twopass).bits_left - (*rc).base_frame_target as i64 > 0 as i64 {
        (*twopass).bits_left - (*rc).base_frame_target as i64
    } else {
        0 as i64
    };
    if (*cpi).do_update_vbr_bits_off_target_fast != 0 {
        (*p_rc).vbr_bits_off_target_fast -= (*rc).frame_level_fast_extra_bits as i64;
        (*rc).frame_level_fast_extra_bits = 0;
    }
    if (*twopass).rolling_arf_group_target_bits > i32::MAX - (*rc).base_frame_target {
        (*twopass).rolling_arf_group_target_bits = i32::MAX;
    } else {
        (*twopass).rolling_arf_group_target_bits += (*rc).base_frame_target;
    }
    (*twopass).rolling_arf_group_actual_bits += (*rc).projected_frame_size;
    if (*p_rc).total_actual_bits != 0 {
        (*p_rc).rate_error_estimate =
            ((*p_rc).vbr_bits_off_target * 100 as i64 / (*p_rc).total_actual_bits) as i32;
        (*p_rc).rate_error_estimate = clamp((*p_rc).rate_error_estimate, -100, 100);
    } else {
        (*p_rc).rate_error_estimate = 0;
    }
    if (*rc).is_src_frame_alt_ref == 0 {
        let pyramid_level: i32 = (*(*cpi).ppi).gf_group.layer_depth[(*cpi).gf_frame_index as usize];
        let mut i: i32 = 0;
        i = pyramid_level;
        while i <= MAX_ARF_LAYERS {
            (*p_rc).active_best_quality[i as usize] = (*cpi).common.quant_params.base_qindex;
            i += 1;
        }
    }
    if (*cpi).common.current_frame.frame_type as i32 != KEY_FRAME as i32 {
        (*twopass).kf_group_bits -= (*rc).base_frame_target as i64;
        (*twopass).last_kfgroup_zeromotion_pct = (*twopass).kf_zeromotion_pct;
    }
    (*twopass).kf_group_bits = if (*twopass).kf_group_bits > 0 as i64 {
        (*twopass).kf_group_bits
    } else {
        0 as i64
    };
    if (*rc_cfg).mode as u32 != AOM_Q as i32 as u32
        && (*cpi).rc.is_src_frame_alt_ref == 0
        && (*p_rc).rolling_target_bits > 0
    {
        let mut minq_adj_limit: i32 = 0;
        let mut maxq_adj_limit: i32 = 0;
        minq_adj_limit = if (*rc_cfg).mode as u32 == AOM_CQ as i32 as u32 {
            MINQ_ADJ_LIMIT_CQ
        } else {
            MINQ_ADJ_LIMIT
        };
        maxq_adj_limit = (*rc).worst_quality - (*rc).active_worst_quality;
        if (*rc_cfg).under_shoot_pct < 100
            && (*p_rc).rolling_actual_bits < (*p_rc).rolling_target_bits
        {
            let pct_error: i32 = ((*p_rc).rolling_target_bits - (*p_rc).rolling_actual_bits) * 100
                / (*p_rc).rolling_target_bits;
            if pct_error >= (*rc_cfg).under_shoot_pct && (*p_rc).rate_error_estimate > 0 {
                (*twopass).extend_minq += 1;
            }
            (*twopass).extend_maxq -= 1;
        } else if (*rc_cfg).over_shoot_pct < 100
            && (*p_rc).rolling_actual_bits > (*p_rc).rolling_target_bits
        {
            let mut pct_error_0: i32 = ((*p_rc).rolling_actual_bits - (*p_rc).rolling_target_bits)
                * 100
                / (*p_rc).rolling_target_bits;
            pct_error_0 = clamp(pct_error_0, 0, 100);
            if pct_error_0 >= (*rc_cfg).over_shoot_pct && (*p_rc).rate_error_estimate < 0 {
                (*twopass).extend_maxq += 1;
            }
            (*twopass).extend_minq -= 1;
        } else if (*rc).projected_frame_size > 2 * (*rc).base_frame_target
            && (*rc).projected_frame_size > 2 * (*rc).avg_frame_bandwidth
        {
            (*twopass).extend_maxq += 1;
        } else if (*p_rc).rolling_target_bits > (*p_rc).rolling_actual_bits {
            (*twopass).extend_maxq -= 1;
        }
        (*twopass).extend_minq = clamp((*twopass).extend_minq, -minq_adj_limit, minq_adj_limit);
        (*twopass).extend_maxq = clamp((*twopass).extend_maxq, 0, maxq_adj_limit);
        if frame_is_kf_gf_arf(cpi) == 0 && (*cpi).rc.is_src_frame_alt_ref == 0 {
            let fast_extra_thresh: i32 = (*rc).base_frame_target / HIGH_UNDERSHOOT_RATIO;
            if (*rc).projected_frame_size < fast_extra_thresh {
                (*p_rc).vbr_bits_off_target_fast +=
                    (fast_extra_thresh - (*rc).projected_frame_size) as i64;
                (*p_rc).vbr_bits_off_target_fast = if (*p_rc).vbr_bits_off_target_fast
                    < 4 as i64 * (*rc).avg_frame_bandwidth as i64
                {
                    (*p_rc).vbr_bits_off_target_fast
                } else {
                    4 as i64 * (*rc).avg_frame_bandwidth as i64
                };
            }
        }
    }
    let frame_probs: *mut FrameProbInfo = &raw mut (*(*cpi).ppi).frame_probs;
    let mut i_0: i32 = 0;
    let mut j: i32 = 0;
    let mut loop_0: i32 = 0;
    loop_0 = 0;
    while loop_0 <= (*cpi).num_frame_recode {
        if (*cpi).do_update_frame_probs_txtype[loop_0 as usize] != 0
            && (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0
        {
            let update_type_0: FRAME_UPDATE_TYPE = get_frame_update_type(
                &raw mut (*(*cpi).ppi).gf_group,
                (*cpi).gf_frame_index as i32,
            ) as FRAME_UPDATE_TYPE;
            i_0 = 0;
            while i_0 < TX_SIZES_ALL as i32 {
                let mut left: i32 = 1024;
                j = TX_TYPES as i32 - 1;
                while j >= 0 {
                    let new_prob: i32 = (*cpi).frame_new_probs[loop_0 as usize].tx_type_probs
                        [update_type_0 as usize][i_0 as usize][j as usize];
                    let mut prob: i32 = (*frame_probs).tx_type_probs[update_type_0 as usize]
                        [i_0 as usize][j as usize]
                        + new_prob
                        >> 1;
                    left -= prob;
                    if j == 0 {
                        prob += left;
                    }
                    (*frame_probs).tx_type_probs[update_type_0 as usize][i_0 as usize]
                        [j as usize] = prob;
                    j -= 1;
                }
                i_0 += 1;
            }
        }
        if (*cpi).do_update_frame_probs_obmc[loop_0 as usize] != 0
            && (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0
        {
            let update_type_1: FRAME_UPDATE_TYPE = get_frame_update_type(
                &raw mut (*(*cpi).ppi).gf_group,
                (*cpi).gf_frame_index as i32,
            ) as FRAME_UPDATE_TYPE;
            i_0 = 0;
            while i_0 < BLOCK_SIZES_ALL as i32 {
                let new_prob_0: i32 = (*cpi).frame_new_probs[loop_0 as usize].obmc_probs
                    [update_type_1 as usize][i_0 as usize];
                (*frame_probs).obmc_probs[update_type_1 as usize][i_0 as usize] =
                    (*frame_probs).obmc_probs[update_type_1 as usize][i_0 as usize] + new_prob_0
                        >> 1;
                i_0 += 1;
            }
        }
        if (*cpi).do_update_frame_probs_warp[loop_0 as usize] != 0
            && (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0
        {
            let update_type_2: FRAME_UPDATE_TYPE = get_frame_update_type(
                &raw mut (*(*cpi).ppi).gf_group,
                (*cpi).gf_frame_index as i32,
            ) as FRAME_UPDATE_TYPE;
            let new_prob_1: i32 =
                (*cpi).frame_new_probs[loop_0 as usize].warped_probs[update_type_2 as usize];
            (*frame_probs).warped_probs[update_type_2 as usize] =
                (*frame_probs).warped_probs[update_type_2 as usize] + new_prob_1 >> 1;
        }
        if (*cpi).do_update_frame_probs_interpfilter[loop_0 as usize] != 0
            && (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0
        {
            let update_type_3: FRAME_UPDATE_TYPE = get_frame_update_type(
                &raw mut (*(*cpi).ppi).gf_group,
                (*cpi).gf_frame_index as i32,
            ) as FRAME_UPDATE_TYPE;
            i_0 = 0;
            while i_0 < (SWITCHABLE_FILTERS as i32 + 1) * 4 {
                let mut left_0: i32 = 1536;
                j = SWITCHABLE_FILTERS as i32 - 1;
                while j >= 0 {
                    let new_prob_2: i32 = (*cpi).frame_new_probs[loop_0 as usize]
                        .switchable_interp_probs[update_type_3 as usize][i_0 as usize]
                        [j as usize];
                    let mut prob_0: i32 = (*frame_probs).switchable_interp_probs
                        [update_type_3 as usize][i_0 as usize][j as usize]
                        + new_prob_2
                        >> 1;
                    left_0 -= prob_0;
                    if j == 0 {
                        prob_0 += left_0;
                    }
                    (*frame_probs).switchable_interp_probs[update_type_3 as usize][i_0 as usize]
                        [j as usize] = prob_0;
                    j -= 1;
                }
                i_0 += 1;
            }
        }
        loop_0 += 1;
    }
    if (*cpi).common.show_frame != 0
        && (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0
    {
        (*cpi).framerate = (*cpi).new_framerate;
    }
}
