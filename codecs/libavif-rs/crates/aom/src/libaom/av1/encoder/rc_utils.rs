/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/rc_utils.h: the functions and tables that more than one module uses.

use crate::av1::encoder::svc_layercontext::av1_svc_check_reset_layer_rc_flag;
use crate::av1::encoder::types::*;
use crate::platform::libm::sqrt;

#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_gfu_boost_projection_factor(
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
pub(crate) unsafe extern "C-unwind" fn check_reset_rc_flag(cpi: *mut AV1_COMP) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    if (*cpi).common.current_frame.frame_number > (*cpi).svc.number_spatial_layers as u32 {
        if (*(*cpi).ppi).use_svc != 0 {
            av1_svc_check_reset_layer_rc_flag(cpi as *mut AV1_COMP);
        } else if (*rc).avg_frame_bandwidth / 3 > (*rc).prev_avg_frame_bandwidth >> 1
            || (*rc).avg_frame_bandwidth < (*rc).prev_avg_frame_bandwidth >> 1
        {
            (*rc).rc_1_frame = 0;
            (*rc).rc_2_frame = 0;
            (*p_rc).bits_off_target = (*p_rc).optimal_buffer_level;
            (*p_rc).buffer_level = (*p_rc).optimal_buffer_level;
        }
    }
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn set_primary_rc_buffer_sizes(
    oxcf: *const AV1EncoderConfig,
    ppi: *mut AV1_PRIMARY,
) {
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*ppi).p_rc;
    let rc_cfg: *const RateControlCfg = &(*oxcf).rc_cfg;
    let bandwidth: i64 = (*rc_cfg).target_bandwidth;
    let starting: i64 = (*rc_cfg).starting_buffer_level_ms;
    let optimal: i64 = (*rc_cfg).optimal_buffer_level_ms;
    let maximum: i64 = (*rc_cfg).maximum_buffer_size_ms;
    (*p_rc).starting_buffer_level = starting * bandwidth / 1000 as i64;
    (*p_rc).optimal_buffer_level = if optimal == 0 as i64 {
        bandwidth / 8 as i64
    } else {
        optimal * bandwidth / 1000 as i64
    };
    (*p_rc).maximum_buffer_size = if maximum == 0 as i64 {
        bandwidth / 8 as i64
    } else {
        maximum * bandwidth / 1000 as i64
    };
    (*p_rc).bits_off_target = if (*p_rc).bits_off_target < (*p_rc).maximum_buffer_size {
        (*p_rc).bits_off_target
    } else {
        (*p_rc).maximum_buffer_size
    };
    (*p_rc).buffer_level = if (*p_rc).buffer_level < (*p_rc).maximum_buffer_size {
        (*p_rc).buffer_level
    } else {
        (*p_rc).maximum_buffer_size
    };
}
