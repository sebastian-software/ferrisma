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

#![forbid(unsafe_code)]

use crate::types::*;

pub const UNDEFINED_RATE: i32 = 1 << 21;
pub const INVALID_RATE: i32 = 0;

static MAIN_KBPS: [i32; 32] = [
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

static HIGH_KBPS: [i32; 32] = [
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

static BITRATE_PROFILE_FACTOR: [i32; 8] = [1, 2, 3, 0, 0, 0, 0, 0];

pub extern "C-unwind" fn av1_max_level_bitrate(
    seq_profile: BITSTREAM_PROFILE,
    seq_level_idx: i32,
    seq_tier: i32,
) -> i64 {
    let kbps = if seq_tier != 0 {
        HIGH_KBPS[seq_level_idx as usize]
    } else {
        MAIN_KBPS[seq_level_idx as usize]
    };
    let bitrate = i64::from(kbps) * i64::from(BITRATE_PROFILE_FACTOR[seq_profile as usize]);
    bitrate * 1000
}

pub fn av1_set_aom_dec_model_info(decoder_model: &mut aom_dec_model_info_t) {
    decoder_model.encoder_decoder_buffer_delay_length = 16;
    decoder_model.buffer_removal_time_length = 10;
    decoder_model.frame_presentation_time_length = 10;
}

pub fn av1_set_dec_model_op_parameters(op_params: &mut aom_dec_model_op_parameters_t) {
    op_params.decoder_model_param_present_flag = 1;
    op_params.decoder_buffer_delay = 90000 >> 1;
    op_params.encoder_buffer_delay = 90000 >> 1;
    op_params.low_delay_mode_flag = 0;
    op_params.display_model_param_present_flag = 1;
    op_params.initial_display_delay = 8;
}

pub fn av1_set_resource_availability_parameters(op_params: &mut aom_dec_model_op_parameters_t) {
    op_params.decoder_model_param_present_flag = 0;
    op_params.decoder_buffer_delay = 70000;
    op_params.encoder_buffer_delay = 20000;
    op_params.low_delay_mode_flag = 0;
    op_params.display_model_param_present_flag = 1;
    op_params.initial_display_delay = 8;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_level_bitrate_table() {
        // Level 2.0 main tier: 1500 kbps * profile factor * 1000
        assert_eq!(
            av1_max_level_bitrate(PROFILE_0 as BITSTREAM_PROFILE, SEQ_LEVEL_2_0 as i32, 0),
            1_500_000
        );
        assert_eq!(
            av1_max_level_bitrate(PROFILE_1 as BITSTREAM_PROFILE, SEQ_LEVEL_2_0 as i32, 0),
            3_000_000
        );
        assert_eq!(
            av1_max_level_bitrate(PROFILE_2 as BITSTREAM_PROFILE, SEQ_LEVEL_2_0 as i32, 0),
            4_500_000
        );
        // Level 2.0 high tier: INVALID_RATE (0)
        assert_eq!(
            av1_max_level_bitrate(PROFILE_0 as BITSTREAM_PROFILE, SEQ_LEVEL_2_0 as i32, 1),
            0
        );
        // Level 4.0 high tier: 30000 kbps
        assert_eq!(
            av1_max_level_bitrate(PROFILE_0 as BITSTREAM_PROFILE, SEQ_LEVEL_4_0 as i32, 1),
            30_000_000
        );
        assert_eq!(
            av1_max_level_bitrate(PROFILE_1 as BITSTREAM_PROFILE, SEQ_LEVEL_4_0 as i32, 1),
            60_000_000
        );
    }

    #[test]
    fn decoder_model_defaults() {
        let mut info = aom_dec_model_info_t {
            num_units_in_decoding_tick: 0,
            encoder_decoder_buffer_delay_length: 0,
            buffer_removal_time_length: 0,
            frame_presentation_time_length: 0,
        };
        av1_set_aom_dec_model_info(&mut info);
        assert_eq!(info.encoder_decoder_buffer_delay_length, 16);
        assert_eq!(info.buffer_removal_time_length, 10);
        assert_eq!(info.frame_presentation_time_length, 10);

        let mut op = aom_dec_model_op_parameters_t {
            decoder_model_param_present_flag: 0,
            bitrate: 0,
            buffer_size: 0,
            decoder_buffer_delay: 0,
            encoder_buffer_delay: 0,
            low_delay_mode_flag: 1,
            display_model_param_present_flag: 0,
            initial_display_delay: 0,
        };
        av1_set_dec_model_op_parameters(&mut op);
        assert_eq!(op.decoder_model_param_present_flag, 1);
        assert_eq!(op.decoder_buffer_delay, 45000);
        assert_eq!(op.encoder_buffer_delay, 45000);
        assert_eq!(op.low_delay_mode_flag, 0);
        assert_eq!(op.display_model_param_present_flag, 1);
        assert_eq!(op.initial_display_delay, 8);

        av1_set_resource_availability_parameters(&mut op);
        assert_eq!(op.decoder_model_param_present_flag, 0);
        assert_eq!(op.decoder_buffer_delay, 70000);
        assert_eq!(op.encoder_buffer_delay, 20000);
        assert_eq!(op.low_delay_mode_flag, 0);
        assert_eq!(op.display_model_param_present_flag, 1);
        assert_eq!(op.initial_display_delay, 8);
    }
}
