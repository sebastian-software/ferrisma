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

// Ported from upstream/aom/av1/common/timing.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

pub const UNDEFINED_RATE: i32 = 1 << 21;
pub const INVALID_RATE: i32 = 0;
static main_kbps: [i32; 32] = [
    1500,
    3000,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    6000,
    10000,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    12000,
    20000,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    30000,
    40000,
    60000,
    60000,
    60000,
    100000,
    160000,
    160000,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
];
static high_kbps: [i32; 32] = [
    INVALID_RATE,
    INVALID_RATE,
    INVALID_RATE,
    INVALID_RATE,
    INVALID_RATE,
    INVALID_RATE,
    INVALID_RATE,
    INVALID_RATE,
    30000,
    50000,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    100000,
    160000,
    240000,
    240000,
    240000,
    480000,
    800000,
    800000,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
    UNDEFINED_RATE,
];
static bitrate_profile_factor: [i32; 8] = [1, 2, 3, 0, 0, 0, 0, 0];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_max_level_bitrate")]
pub extern "C-unwind" fn av1_max_level_bitrate(
    seq_profile: BITSTREAM_PROFILE,
    seq_level_idx: i32,
    seq_tier: i32,
) -> i64 {
    let mut bitrate: i64 = 0;
    if seq_tier != 0 {
        bitrate = (high_kbps[seq_level_idx as usize] * bitrate_profile_factor[seq_profile as usize])
            as i64;
    } else {
        bitrate = (main_kbps[seq_level_idx as usize] * bitrate_profile_factor[seq_profile as usize])
            as i64;
    }
    return bitrate * 1000 as i64;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_aom_dec_model_info"
)]
pub unsafe extern "C-unwind" fn av1_set_aom_dec_model_info(
    decoder_model: *mut aom_dec_model_info_t,
) {
    (*decoder_model).encoder_decoder_buffer_delay_length = 16;
    (*decoder_model).buffer_removal_time_length = 10;
    (*decoder_model).frame_presentation_time_length = 10;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_dec_model_op_parameters"
)]
pub unsafe extern "C-unwind" fn av1_set_dec_model_op_parameters(
    op_params: *mut aom_dec_model_op_parameters_t,
) {
    (*op_params).decoder_model_param_present_flag = 1;
    (*op_params).decoder_buffer_delay = (90000 >> 1) as u32;
    (*op_params).encoder_buffer_delay = (90000 >> 1) as u32;
    (*op_params).low_delay_mode_flag = 0;
    (*op_params).display_model_param_present_flag = 1;
    (*op_params).initial_display_delay = 8;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_resource_availability_parameters"
)]
pub unsafe extern "C-unwind" fn av1_set_resource_availability_parameters(
    op_params: *mut aom_dec_model_op_parameters_t,
) {
    (*op_params).decoder_model_param_present_flag = 0;
    (*op_params).decoder_buffer_delay = 70000 as u32;
    (*op_params).encoder_buffer_delay = 20000 as u32;
    (*op_params).low_delay_mode_flag = 0;
    (*op_params).display_model_param_present_flag = 1;
    (*op_params).initial_display_delay = 8;
}
