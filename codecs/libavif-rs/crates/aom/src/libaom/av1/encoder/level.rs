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

// Ported from upstream/aom/av1/encoder/level.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use core::ffi::CStr;
use core::mem::MaybeUninit;

use crate::aom::aom_codec::aom_internal_error;
use crate::av1::encoder::encoder::av1_get_compression_ratio;
use crate::av1::encoder::types::*;
use crate::types::*;

pub type TARGET_LEVEL_FAIL_ID = u32;
pub const TARGET_LEVEL_OK: TARGET_LEVEL_FAIL_ID = 21;
pub const TARGET_LEVEL_FAIL_IDS: TARGET_LEVEL_FAIL_ID = 20;
pub const DECODER_MODEL_FAIL: TARGET_LEVEL_FAIL_ID = 19;
pub const BITRATE_TOO_HIGH: TARGET_LEVEL_FAIL_ID = 18;
pub const TILE_SIZE_HEADER_RATE_TOO_HIGH: TARGET_LEVEL_FAIL_ID = 17;
pub const CR_TOO_SMALL: TARGET_LEVEL_FAIL_ID = 16;
pub const DECODE_RATE_TOO_HIGH: TARGET_LEVEL_FAIL_ID = 15;
pub const DISPLAY_RATE_TOO_HIGH: TARGET_LEVEL_FAIL_ID = 14;
pub const FRAME_HEADER_RATE_TOO_HIGH: TARGET_LEVEL_FAIL_ID = 13;
pub const TILE_WIDTH_INVALID: TARGET_LEVEL_FAIL_ID = 12;
pub const CROPPED_TILE_HEIGHT_TOO_SMALL: TARGET_LEVEL_FAIL_ID = 11;
pub const CROPPED_TILE_WIDTH_TOO_SMALL: TARGET_LEVEL_FAIL_ID = 10;
pub const SUPERRES_TILE_WIDTH_TOO_LARGE: TARGET_LEVEL_FAIL_ID = 9;
pub const TILE_TOO_LARGE: TARGET_LEVEL_FAIL_ID = 8;
pub const TILE_RATE_TOO_HIGH: TARGET_LEVEL_FAIL_ID = 7;
pub const TOO_MANY_TILES: TARGET_LEVEL_FAIL_ID = 6;
pub const TOO_MANY_TILE_COLUMNS: TARGET_LEVEL_FAIL_ID = 5;
pub const LUMA_PIC_V_SIZE_TOO_SMALL: TARGET_LEVEL_FAIL_ID = 4;
pub const LUMA_PIC_H_SIZE_TOO_SMALL: TARGET_LEVEL_FAIL_ID = 3;
pub const LUMA_PIC_V_SIZE_TOO_LARGE: TARGET_LEVEL_FAIL_ID = 2;
pub const LUMA_PIC_H_SIZE_TOO_LARGE: TARGET_LEVEL_FAIL_ID = 1;
pub const LUMA_PIC_SIZE_TOO_LARGE: TARGET_LEVEL_FAIL_ID = 0;

pub const INVALID_TIME: f64 = -1.0f64;
pub const MAX_TIME: f64 = 1e16f64;
pub const MIN_CROPPED_TILE_WIDTH: i32 = 8;
pub const MIN_CROPPED_TILE_HEIGHT: i32 = 8;
pub const MIN_FRAME_WIDTH: i32 = 16;
pub const MIN_FRAME_HEIGHT: i32 = 16;
pub const MAX_TILE_SIZE_HEADER_RATE_PRODUCT: i32 = 588251136;

const EMPTY_LEVEL_SPEC: AV1LevelSpec = AV1LevelSpec {
    level: SEQ_LEVEL_MAX as AV1_LEVEL,
    max_picture_size: 0,
    max_h_size: 0,
    max_v_size: 0,
    max_header_rate: 0,
    max_tile_rate: 0,
    max_tiles: 0,
    max_tile_cols: 0,
    max_display_rate: 0,
    max_decode_rate: 0,
    main_mbps: 0.0,
    high_mbps: 0.0,
    main_cr: 0.0,
    high_cr: 0.0,
};

static AV1_LEVEL_DEFS: [AV1LevelSpec; 28] = [
    AV1LevelSpec {
        level: SEQ_LEVEL_2_0 as AV1_LEVEL,
        max_picture_size: 147456,
        max_h_size: 2048,
        max_v_size: 1152,
        max_header_rate: 150,
        max_tile_rate: 0,
        max_tiles: 8,
        max_tile_cols: 4,
        max_display_rate: 4423680,
        max_decode_rate: 5529600,
        main_mbps: 1.5,
        high_mbps: 0.0,
        main_cr: 2.0,
        high_cr: 0.0,
    },
    AV1LevelSpec {
        level: SEQ_LEVEL_2_1 as AV1_LEVEL,
        max_picture_size: 278784,
        max_h_size: 2816,
        max_v_size: 1584,
        max_header_rate: 150,
        max_tile_rate: 0,
        max_tiles: 8,
        max_tile_cols: 4,
        max_display_rate: 8363520,
        max_decode_rate: 10454400,
        main_mbps: 3.0,
        high_mbps: 0.0,
        main_cr: 2.0,
        high_cr: 0.0,
    },
    EMPTY_LEVEL_SPEC,
    EMPTY_LEVEL_SPEC,
    AV1LevelSpec {
        level: SEQ_LEVEL_3_0 as AV1_LEVEL,
        max_picture_size: 665856,
        max_h_size: 4352,
        max_v_size: 2448,
        max_header_rate: 150,
        max_tile_rate: 0,
        max_tiles: 16,
        max_tile_cols: 6,
        max_display_rate: 19975680,
        max_decode_rate: 24969600,
        main_mbps: 6.0,
        high_mbps: 0.0,
        main_cr: 2.0,
        high_cr: 0.0,
    },
    AV1LevelSpec {
        level: SEQ_LEVEL_3_1 as AV1_LEVEL,
        max_picture_size: 1065024,
        max_h_size: 5504,
        max_v_size: 3096,
        max_header_rate: 150,
        max_tile_rate: 0,
        max_tiles: 16,
        max_tile_cols: 6,
        max_display_rate: 31950720,
        max_decode_rate: 39938400,
        main_mbps: 10.0,
        high_mbps: 0.0,
        main_cr: 2.0,
        high_cr: 0.0,
    },
    EMPTY_LEVEL_SPEC,
    EMPTY_LEVEL_SPEC,
    AV1LevelSpec {
        level: SEQ_LEVEL_4_0 as AV1_LEVEL,
        max_picture_size: 2359296,
        max_h_size: 6144,
        max_v_size: 3456,
        max_header_rate: 300,
        max_tile_rate: 0,
        max_tiles: 32,
        max_tile_cols: 8,
        max_display_rate: 70778880,
        max_decode_rate: 77856768,
        main_mbps: 12.0,
        high_mbps: 30.0,
        main_cr: 4.0,
        high_cr: 4.0,
    },
    AV1LevelSpec {
        level: SEQ_LEVEL_4_1 as AV1_LEVEL,
        max_picture_size: 2359296,
        max_h_size: 6144,
        max_v_size: 3456,
        max_header_rate: 300,
        max_tile_rate: 0,
        max_tiles: 32,
        max_tile_cols: 8,
        max_display_rate: 141557760,
        max_decode_rate: 155713536,
        main_mbps: 20.0,
        high_mbps: 50.0,
        main_cr: 4.0,
        high_cr: 4.0,
    },
    EMPTY_LEVEL_SPEC,
    EMPTY_LEVEL_SPEC,
    AV1LevelSpec {
        level: SEQ_LEVEL_5_0 as AV1_LEVEL,
        max_picture_size: 8912896,
        max_h_size: 8192,
        max_v_size: 4352,
        max_header_rate: 300,
        max_tile_rate: 0,
        max_tiles: 64,
        max_tile_cols: 8,
        max_display_rate: 267386880,
        max_decode_rate: 273715200,
        main_mbps: 30.0,
        high_mbps: 100.0,
        main_cr: 6.0,
        high_cr: 4.0,
    },
    AV1LevelSpec {
        level: SEQ_LEVEL_5_1 as AV1_LEVEL,
        max_picture_size: 8912896,
        max_h_size: 8192,
        max_v_size: 4352,
        max_header_rate: 300,
        max_tile_rate: 0,
        max_tiles: 64,
        max_tile_cols: 8,
        max_display_rate: 534773760,
        max_decode_rate: 547430400,
        main_mbps: 40.0,
        high_mbps: 160.0,
        main_cr: 8.0,
        high_cr: 4.0,
    },
    AV1LevelSpec {
        level: SEQ_LEVEL_5_2 as AV1_LEVEL,
        max_picture_size: 8912896,
        max_h_size: 8192,
        max_v_size: 4352,
        max_header_rate: 300,
        max_tile_rate: 0,
        max_tiles: 64,
        max_tile_cols: 8,
        max_display_rate: 1069547520,
        max_decode_rate: 1094860800,
        main_mbps: 60.0,
        high_mbps: 240.0,
        main_cr: 8.0,
        high_cr: 4.0,
    },
    AV1LevelSpec {
        level: SEQ_LEVEL_5_3 as AV1_LEVEL,
        max_picture_size: 8912896,
        max_h_size: 8192,
        max_v_size: 4352,
        max_header_rate: 300,
        max_tile_rate: 0,
        max_tiles: 64,
        max_tile_cols: 8,
        max_display_rate: 1069547520,
        max_decode_rate: 1176502272,
        main_mbps: 60.0,
        high_mbps: 240.0,
        main_cr: 8.0,
        high_cr: 4.0,
    },
    AV1LevelSpec {
        level: SEQ_LEVEL_6_0 as AV1_LEVEL,
        max_picture_size: 35651584,
        max_h_size: 16384,
        max_v_size: 8704,
        max_header_rate: 300,
        max_tile_rate: 0,
        max_tiles: 128,
        max_tile_cols: 16,
        max_display_rate: 1069547520,
        max_decode_rate: 1176502272,
        main_mbps: 60.0,
        high_mbps: 240.0,
        main_cr: 8.0,
        high_cr: 4.0,
    },
    AV1LevelSpec {
        level: SEQ_LEVEL_6_1 as AV1_LEVEL,
        max_picture_size: 35651584,
        max_h_size: 16384,
        max_v_size: 8704,
        max_header_rate: 300,
        max_tile_rate: 0,
        max_tiles: 128,
        max_tile_cols: 16,
        max_display_rate: 2139095040,
        max_decode_rate: 2189721600,
        main_mbps: 100.0,
        high_mbps: 480.0,
        main_cr: 8.0,
        high_cr: 4.0,
    },
    AV1LevelSpec {
        level: SEQ_LEVEL_6_2 as AV1_LEVEL,
        max_picture_size: 35651584,
        max_h_size: 16384,
        max_v_size: 8704,
        max_header_rate: 300,
        max_tile_rate: 0,
        max_tiles: 128,
        max_tile_cols: 16,
        max_display_rate: 4278190080,
        max_decode_rate: 4379443200,
        main_mbps: 160.0,
        high_mbps: 800.0,
        main_cr: 8.0,
        high_cr: 4.0,
    },
    AV1LevelSpec {
        level: SEQ_LEVEL_6_3 as AV1_LEVEL,
        max_picture_size: 35651584,
        max_h_size: 16384,
        max_v_size: 8704,
        max_header_rate: 300,
        max_tile_rate: 0,
        max_tiles: 128,
        max_tile_cols: 16,
        max_display_rate: 4278190080,
        max_decode_rate: 4706009088,
        main_mbps: 160.0,
        high_mbps: 800.0,
        main_cr: 8.0,
        high_cr: 4.0,
    },
    EMPTY_LEVEL_SPEC,
    EMPTY_LEVEL_SPEC,
    EMPTY_LEVEL_SPEC,
    EMPTY_LEVEL_SPEC,
    EMPTY_LEVEL_SPEC,
    EMPTY_LEVEL_SPEC,
    EMPTY_LEVEL_SPEC,
    EMPTY_LEVEL_SPEC,
];

static LEVEL_FAIL_MESSAGES: [&CStr; 20] = [
    c"The picture size is too large.",
    c"The picture width is too large.",
    c"The picture height is too large.",
    c"The picture width is too small.",
    c"The picture height is too small.",
    c"Too many tile columns are used.",
    c"Too many tiles are used.",
    c"The tile rate is too high.",
    c"The tile size is too large.",
    c"The superres tile width is too large.",
    c"The cropped tile width is less than 8.",
    c"The cropped tile height is less than 8.",
    c"The tile width is invalid.",
    c"The frame header rate is too high.",
    c"The display luma sample rate is too high.",
    c"The decoded luma sample rate is too high.",
    c"The compression ratio is too small.",
    c"The product of max tile size and header rate is too high.",
    c"The bitrate is too high.",
    c"The decoder model fails.",
];

#[forbid(unsafe_code)]
pub(crate) mod core_impl {
    use core::mem::MaybeUninit;

    use crate::av1::common::av1_common_int::is_valid_seq_level_idx;
    use crate::platform::c_assert;

    use super::*;

    #[derive(Clone, Copy)]
    pub(crate) struct DecoderModelInitInput {
        pub tier: i32,
        pub profile: BITSTREAM_PROFILE,
        pub timing_info_present: bool,
        pub num_ticks_per_picture: u32,
        pub num_units_in_display_tick: u32,
        pub time_scale: u32,
        pub framerate: f64,
        pub initial_display_delay: i32,
    }

    #[derive(Clone, Copy)]
    pub(crate) struct FrameDecodeInput {
        pub superres_upscaled_width: i32,
        pub height: i32,
        pub max_frame_width: i32,
        pub max_frame_height: i32,
        pub frame_type: FRAME_TYPE,
        pub show_frame: bool,
        pub show_existing_frame: bool,
        pub existing_fb_idx_to_show: usize,
        pub refresh_frame_flags: i32,
    }

    #[derive(Clone, Copy)]
    pub(crate) struct TileStats {
        pub max_tile_size: i32,
        pub max_superres_tile_width: i32,
        pub min_cropped_tile_width: i32,
        pub min_cropped_tile_height: i32,
        pub tile_width_is_valid: i32,
    }

    #[derive(Clone, Copy)]
    pub(crate) struct FrameLevelUpdate {
        pub size: usize,
        pub ts_start: i64,
        pub ts_end: i64,
        pub prev_ts_start: i64,
        pub prev_ts_end: i64,
        pub upscaled_width: i32,
        pub width: i32,
        pub height: i32,
        pub tile_cols: i32,
        pub tile_rows: i32,
        pub frame_header_count: i32,
        pub show_frame: i32,
        pub show_existing_frame: i32,
        pub tile_stats: TileStats,
        pub compression_ratio: f64,
        pub decode_input: FrameDecodeInput,
    }

    pub(crate) fn get_max_bitrate(
        level_spec: &AV1LevelSpec,
        mut tier: i32,
        profile: BITSTREAM_PROFILE,
    ) -> f64 {
        if (level_spec.level as i32) < (SEQ_LEVEL_4_0 as i32) {
            tier = 0;
        }
        let bitrate_basis = if tier != 0 {
            level_spec.high_mbps
        } else {
            level_spec.main_mbps
        } * 1e6;
        let bitrate_profile_factor = if i32::from(profile) == PROFILE_0 as i32 {
            1.0
        } else if i32::from(profile) == PROFILE_1 as i32 {
            2.0
        } else {
            3.0
        };
        bitrate_basis * bitrate_profile_factor
    }

    pub(crate) fn get_max_bitrate_for_level(
        level_index: AV1_LEVEL,
        tier: i32,
        profile: BITSTREAM_PROFILE,
    ) -> f64 {
        c_assert!(
            is_valid_seq_level_idx(level_index) != 0,
            c"is_valid_seq_level_idx(level_index)",
            c"upstream/aom/av1/encoder/level.c",
            397,
            c"av1_get_max_bitrate_for_level"
        );
        get_max_bitrate(&AV1_LEVEL_DEFS[level_index as usize], tier, profile)
    }

    pub(crate) fn get_max_tiles_for_level(level_index: AV1_LEVEL) -> (i32, i32) {
        c_assert!(
            is_valid_seq_level_idx(level_index) != 0,
            c"is_valid_seq_level_idx(level_index)",
            c"upstream/aom/av1/encoder/level.c",
            403,
            c"av1_get_max_tiles_for_level"
        );
        let spec = &AV1_LEVEL_DEFS[level_index as usize];
        (spec.max_tiles, spec.max_tile_cols)
    }

    pub(crate) fn release_buffer(decoder_model: &mut DECODER_MODEL, idx: usize) {
        c_assert!(
            idx < BUFFER_POOL_MAX_SIZE as usize,
            c"idx >= 0 && idx < BUFFER_POOL_MAX_SIZE",
            c"upstream/aom/av1/encoder/level.c",
            415,
            c"release_buffer"
        );
        let buf = &mut decoder_model.frame_buffer_pool[idx];
        buf.decoder_ref_count = 0;
        buf.player_ref_count = 0;
        buf.display_index = -1;
        buf.presentation_time = INVALID_TIME;
    }

    pub(crate) fn initialize_buffer_pool(decoder_model: &mut DECODER_MODEL) {
        for i in 0..(BUFFER_POOL_MAX_SIZE as usize) {
            release_buffer(decoder_model, i);
        }
        decoder_model.vbi.fill(-1);
    }

    pub(crate) fn get_free_buffer(decoder_model: &DECODER_MODEL) -> i32 {
        for (i, buf) in decoder_model.frame_buffer_pool.iter().enumerate() {
            if buf.decoder_ref_count == 0 && buf.player_ref_count == 0 {
                return i as i32;
            }
        }
        -1
    }

    pub(crate) fn update_ref_buffers(
        decoder_model: &mut DECODER_MODEL,
        idx: i32,
        refresh_frame_flags: i32,
    ) {
        for i in 0..(REF_FRAMES as usize) {
            if (refresh_frame_flags & (1 << i)) != 0 {
                let pre_idx = decoder_model.vbi[i];
                if pre_idx != -1 {
                    decoder_model.frame_buffer_pool[pre_idx as usize].decoder_ref_count -= 1;
                }
                decoder_model.vbi[i] = idx;
                decoder_model.frame_buffer_pool[idx as usize].decoder_ref_count += 1;
            }
        }
    }

    pub(crate) fn time_to_decode_frame(frame: &FrameDecodeInput, max_decode_rate: i64) -> f64 {
        if frame.show_existing_frame {
            return 0.0;
        }
        let luma_samples = if u32::from(frame.frame_type) == KEY_FRAME
            || u32::from(frame.frame_type) == INTRA_ONLY_FRAME
        {
            frame.superres_upscaled_width * frame.height
        } else {
            frame.max_frame_width * frame.max_frame_height
        };
        luma_samples as f64 / max_decode_rate as f64
    }

    pub(crate) fn release_processed_frames(decoder_model: &mut DECODER_MODEL, removal_time: f64) {
        for i in 0..(BUFFER_POOL_MAX_SIZE as usize) {
            let should_release = {
                let buf = &mut decoder_model.frame_buffer_pool[i];
                if buf.player_ref_count > 0
                    && buf.presentation_time >= 0.0
                    && buf.presentation_time <= removal_time
                {
                    buf.player_ref_count = 0;
                    buf.decoder_ref_count == 0
                } else {
                    false
                }
            };
            if should_release {
                release_buffer(decoder_model, i);
            }
        }
    }

    pub(crate) fn frames_in_buffer_pool(decoder_model: &DECODER_MODEL) -> i32 {
        decoder_model
            .frame_buffer_pool
            .iter()
            .filter(|buf| buf.decoder_ref_count > 0 || buf.player_ref_count > 0)
            .count() as i32
    }

    pub(crate) fn get_presentation_time(decoder_model: &DECODER_MODEL, display_index: i32) -> f64 {
        if u32::from(decoder_model.mode) == SCHEDULE_MODE {
            c_assert!(
                false,
                c"0 && \"SCHEDULE_MODE NOT SUPPORTED\"",
                c"upstream/aom/av1/encoder/level.c",
                516,
                c"get_presentation_time"
            );
            return INVALID_TIME;
        }
        let initial_presentation_delay = decoder_model.initial_presentation_delay;
        if initial_presentation_delay < 0.0 {
            return INVALID_TIME;
        }
        initial_presentation_delay
            + (display_index * decoder_model.num_ticks_per_picture) as f64
                * decoder_model.display_clock_tick
    }

    pub(crate) fn time_next_buffer_is_free(
        num_decoded_frame: i32,
        decoder_buffer_delay: i32,
        frame_buffer_pool: &[FRAME_BUFFER; BUFFER_POOL_MAX_SIZE as usize],
        current_time: f64,
    ) -> f64 {
        if num_decoded_frame == 0 {
            return decoder_buffer_delay as f64 / 90000.0;
        }
        let mut buf_free_time = MAX_TIME;
        for buf in frame_buffer_pool {
            if buf.decoder_ref_count == 0 {
                if buf.player_ref_count == 0 {
                    return current_time;
                }
                let presentation_time = buf.presentation_time;
                if presentation_time >= 0.0 && presentation_time < buf_free_time {
                    buf_free_time = presentation_time;
                }
            }
        }
        if buf_free_time < MAX_TIME {
            buf_free_time
        } else {
            INVALID_TIME
        }
    }

    pub(crate) fn get_removal_time(
        mode: DECODER_MODEL_MODE,
        num_decoded_frame: i32,
        decoder_buffer_delay: i32,
        frame_buffer_pool: &[FRAME_BUFFER; BUFFER_POOL_MAX_SIZE as usize],
        current_time: f64,
    ) -> f64 {
        if u32::from(mode) == SCHEDULE_MODE {
            c_assert!(
                false,
                c"0 && \"SCHEDULE_MODE IS NOT SUPPORTED YET\"",
                c"upstream/aom/av1/encoder/level.c",
                562,
                c"get_removal_time"
            );
            return INVALID_TIME;
        }
        time_next_buffer_is_free(
            num_decoded_frame,
            decoder_buffer_delay,
            frame_buffer_pool,
            current_time,
        )
    }

    pub(crate) fn decoder_model_init(
        input: &DecoderModelInitInput,
        level: AV1_LEVEL,
        decoder_model: &mut DECODER_MODEL,
    ) {
        let level_spec = &AV1_LEVEL_DEFS[level as usize];
        decoder_model.status = DECODER_MODEL_OK as DECODER_MODEL_STATUS;
        decoder_model.level = level;
        decoder_model.bit_rate = get_max_bitrate(level_spec, input.tier, input.profile);
        decoder_model.mode = RESOURCE_MODE as DECODER_MODEL_MODE;
        decoder_model.encoder_buffer_delay = 20000;
        decoder_model.decoder_buffer_delay = 70000;
        decoder_model.is_low_delay_mode = false;
        decoder_model.first_bit_arrival_time = 0.0;
        decoder_model.last_bit_arrival_time = 0.0;
        decoder_model.coded_bits = 0;
        decoder_model.removal_time = INVALID_TIME;
        decoder_model.presentation_time = INVALID_TIME;
        decoder_model.decode_samples = 0;
        decoder_model.display_samples = 0;
        decoder_model.max_decode_rate = 0.0;
        decoder_model.max_display_rate = 0.0;
        decoder_model.num_frame = -1;
        decoder_model.num_decoded_frame = -1;
        decoder_model.num_shown_frame = -1;
        decoder_model.current_time = 0.0;
        initialize_buffer_pool(decoder_model);
        decoder_model.dfg_interval_queue.total_interval = 0.0;
        decoder_model.dfg_interval_queue.head = 0;
        decoder_model.dfg_interval_queue.size = 0;
        if input.timing_info_present {
            decoder_model.num_ticks_per_picture = input.num_ticks_per_picture as i32;
            decoder_model.display_clock_tick = input
                .num_units_in_display_tick
                .wrapping_div(input.time_scale)
                as f64;
        } else {
            decoder_model.num_ticks_per_picture = 1;
            decoder_model.display_clock_tick = 1.0 / input.framerate;
        }
        decoder_model.initial_display_delay = input.initial_display_delay;
        decoder_model.initial_presentation_delay = INVALID_TIME;
        decoder_model.decode_rate = level_spec.max_decode_rate;
    }

    pub(crate) fn decoder_model_try_smooth_buf(
        show_existing_frame: bool,
        coded_bits: usize,
        decoder_model: &DECODER_MODEL,
    ) -> DECODER_MODEL_STATUS {
        if u32::from(decoder_model.status) != DECODER_MODEL_OK {
            return DECODER_MODEL_OK as DECODER_MODEL_STATUS;
        }
        if show_existing_frame {
            return DECODER_MODEL_OK as DECODER_MODEL_STATUS;
        }
        let cur_coded_bits = decoder_model.coded_bits.wrapping_add(coded_bits);
        let num_decoded_frame = decoder_model.num_decoded_frame + 1;
        let removal_time = get_removal_time(
            decoder_model.mode,
            num_decoded_frame,
            decoder_model.decoder_buffer_delay,
            &decoder_model.frame_buffer_pool,
            decoder_model.current_time,
        );
        if removal_time < 0.0 {
            return DECODE_FRAME_BUF_UNAVAILABLE as DECODER_MODEL_STATUS;
        }
        let buffer_delay = (decoder_model.encoder_buffer_delay + decoder_model.decoder_buffer_delay)
            as f64
            / 90000.0;
        let latest_arrival_time = removal_time - buffer_delay;
        let first_bit_arrival_time = decoder_model.last_bit_arrival_time.max(latest_arrival_time);
        let last_bit_arrival_time =
            first_bit_arrival_time + cur_coded_bits as f64 / decoder_model.bit_rate;
        if last_bit_arrival_time > removal_time && !decoder_model.is_low_delay_mode {
            return SMOOTHING_BUFFER_UNDERFLOW as DECODER_MODEL_STATUS;
        }
        let queue = &decoder_model.dfg_interval_queue;
        if queue.size >= DFG_INTERVAL_QUEUE_SIZE {
            c_assert!(
                false,
                c"0",
                c"upstream/aom/av1/encoder/level.c",
                701,
                c"av1_decoder_model_try_smooth_buf"
            );
        }
        let mut total_interval = queue.total_interval;
        let mut qhead = queue.head;
        let mut qsize = queue.size;
        while qsize > 0 && queue.buf[qhead as usize].removal_time <= last_bit_arrival_time {
            let entry = &queue.buf[qhead as usize];
            if entry.removal_time - first_bit_arrival_time + total_interval > 1.0 {
                return SMOOTHING_BUFFER_OVERFLOW as DECODER_MODEL_STATUS;
            }
            total_interval -= entry.last_bit_arrival_time - entry.first_bit_arrival_time;
            qhead = (qhead + 1) % DFG_INTERVAL_QUEUE_SIZE;
            qsize -= 1;
        }
        total_interval += last_bit_arrival_time - first_bit_arrival_time;
        if total_interval > 1.0 {
            return SMOOTHING_BUFFER_OVERFLOW as DECODER_MODEL_STATUS;
        }
        DECODER_MODEL_OK as DECODER_MODEL_STATUS
    }

    pub(crate) fn decoder_model_process_frame(
        frame: &FrameDecodeInput,
        coded_bits: usize,
        decoder_model: &mut DECODER_MODEL,
    ) {
        if u32::from(decoder_model.status) != DECODER_MODEL_OK {
            return;
        }
        let luma_pic_size = frame.superres_upscaled_width * frame.height;
        let show_frame = frame.show_frame || frame.show_existing_frame;
        decoder_model.num_frame += 1;
        if !frame.show_existing_frame {
            decoder_model.num_decoded_frame += 1;
        }
        if show_frame {
            decoder_model.num_shown_frame += 1;
        }
        decoder_model.coded_bits = decoder_model.coded_bits.wrapping_add(coded_bits);

        let display_idx: i32;
        if frame.show_existing_frame {
            display_idx = decoder_model.vbi[frame.existing_fb_idx_to_show];
            if display_idx < 0 {
                decoder_model.status = DECODE_EXISTING_FRAME_BUF_EMPTY as DECODER_MODEL_STATUS;
                return;
            }
            if u32::from(decoder_model.frame_buffer_pool[display_idx as usize].frame_type)
                == KEY_FRAME
            {
                update_ref_buffers(decoder_model, display_idx, 0xff);
            }
        } else {
            let removal_time = get_removal_time(
                decoder_model.mode,
                decoder_model.num_decoded_frame,
                decoder_model.decoder_buffer_delay,
                &decoder_model.frame_buffer_pool,
                decoder_model.current_time,
            );
            if removal_time < 0.0 {
                decoder_model.status = DECODE_FRAME_BUF_UNAVAILABLE as DECODER_MODEL_STATUS;
                return;
            }
            let previous_decode_samples = decoder_model.decode_samples;
            let previous_removal_time = decoder_model.removal_time;
            c_assert!(
                previous_removal_time < removal_time,
                c"previous_removal_time < removal_time",
                c"upstream/aom/av1/encoder/level.c",
                769,
                c"decoder_model_process_frame"
            );
            decoder_model.removal_time = removal_time;
            decoder_model.decode_samples = luma_pic_size;
            let this_decode_rate =
                previous_decode_samples as f64 / (removal_time - previous_removal_time);
            if this_decode_rate > decoder_model.max_decode_rate {
                decoder_model.max_decode_rate = this_decode_rate;
            }
            let buffer_delay = (decoder_model.encoder_buffer_delay
                + decoder_model.decoder_buffer_delay) as f64
                / 90000.0;
            let latest_arrival_time = removal_time - buffer_delay;
            decoder_model.first_bit_arrival_time =
                if decoder_model.last_bit_arrival_time > latest_arrival_time {
                    decoder_model.last_bit_arrival_time
                } else {
                    latest_arrival_time
                };
            decoder_model.last_bit_arrival_time = decoder_model.first_bit_arrival_time
                + decoder_model.coded_bits as f64 / decoder_model.bit_rate;
            if decoder_model.last_bit_arrival_time > removal_time
                && !decoder_model.is_low_delay_mode
            {
                decoder_model.status = SMOOTHING_BUFFER_UNDERFLOW as DECODER_MODEL_STATUS;
                return;
            }
            decoder_model.coded_bits = 0;

            let first_bit_arrival_time = decoder_model.first_bit_arrival_time;
            let last_bit_arrival_time = decoder_model.last_bit_arrival_time;
            let queue = &mut decoder_model.dfg_interval_queue;
            if queue.size >= DFG_INTERVAL_QUEUE_SIZE {
                c_assert!(
                    false,
                    c"0",
                    c"upstream/aom/av1/encoder/level.c",
                    801,
                    c"decoder_model_process_frame"
                );
            }
            while queue.size > 0
                && queue.buf[queue.head as usize].removal_time <= last_bit_arrival_time
            {
                let entry = &queue.buf[queue.head as usize];
                if entry.removal_time - first_bit_arrival_time + queue.total_interval > 1.0 {
                    decoder_model.status = SMOOTHING_BUFFER_OVERFLOW as DECODER_MODEL_STATUS;
                    return;
                }
                queue.total_interval -= entry.last_bit_arrival_time - entry.first_bit_arrival_time;
                queue.head = (queue.head + 1) % DFG_INTERVAL_QUEUE_SIZE;
                queue.size -= 1;
            }
            let prev_size = queue.size;
            queue.size += 1;
            let queue_index = ((queue.head + prev_size) % DFG_INTERVAL_QUEUE_SIZE) as usize;
            queue.buf[queue_index].first_bit_arrival_time = first_bit_arrival_time;
            queue.buf[queue_index].last_bit_arrival_time = last_bit_arrival_time;
            queue.buf[queue_index].removal_time = removal_time;
            queue.total_interval += last_bit_arrival_time - first_bit_arrival_time;
            if queue.total_interval > 1.0 {
                decoder_model.status = SMOOTHING_BUFFER_OVERFLOW as DECODER_MODEL_STATUS;
                return;
            }

            release_processed_frames(decoder_model, removal_time);
            decoder_model.current_time =
                removal_time + time_to_decode_frame(frame, decoder_model.decode_rate);
            let cfbi = get_free_buffer(decoder_model);
            if cfbi < 0 {
                decoder_model.status = DECODE_FRAME_BUF_UNAVAILABLE as DECODER_MODEL_STATUS;
                return;
            }
            decoder_model.frame_buffer_pool[cfbi as usize].frame_type = frame.frame_type;
            display_idx = cfbi;
            update_ref_buffers(decoder_model, cfbi, frame.refresh_frame_flags);
            if decoder_model.initial_presentation_delay < 0.0
                && frames_in_buffer_pool(decoder_model) >= decoder_model.initial_display_delay - 1
            {
                decoder_model.initial_presentation_delay = decoder_model.current_time;
                for i in 0..(BUFFER_POOL_MAX_SIZE as usize) {
                    if decoder_model.frame_buffer_pool[i].player_ref_count != 0 {
                        let d_idx = decoder_model.frame_buffer_pool[i].display_index;
                        c_assert!(
                            d_idx >= 0,
                            c"this_buffer->display_index >= 0",
                            c"upstream/aom/av1/encoder/level.c",
                            858,
                            c"decoder_model_process_frame"
                        );
                        decoder_model.frame_buffer_pool[i].presentation_time =
                            get_presentation_time(decoder_model, d_idx);
                    }
                }
            }
        }

        if show_frame {
            c_assert!(
                (0..BUFFER_POOL_MAX_SIZE).contains(&display_idx),
                c"display_idx >= 0 && display_idx < BUFFER_POOL_MAX_SIZE",
                c"upstream/aom/av1/encoder/level.c",
                868,
                c"decoder_model_process_frame"
            );
            let num_shown_frame = decoder_model.num_shown_frame;
            decoder_model.frame_buffer_pool[display_idx as usize].player_ref_count += 1;
            decoder_model.frame_buffer_pool[display_idx as usize].display_index = num_shown_frame;
            let presentation_time = get_presentation_time(decoder_model, num_shown_frame);
            decoder_model.frame_buffer_pool[display_idx as usize].presentation_time =
                presentation_time;
            if presentation_time >= 0.0 && decoder_model.current_time > presentation_time {
                decoder_model.status = DISPLAY_FRAME_LATE as DECODER_MODEL_STATUS;
                return;
            }
            let previous_display_samples = decoder_model.display_samples;
            let previous_presentation_time = decoder_model.presentation_time;
            decoder_model.display_samples = luma_pic_size;
            decoder_model.presentation_time = presentation_time;
            if presentation_time >= 0.0 && previous_presentation_time >= 0.0 {
                c_assert!(
                    previous_presentation_time < presentation_time,
                    c"previous_presentation_time < presentation_time",
                    c"upstream/aom/av1/encoder/level.c",
                    887,
                    c"decoder_model_process_frame"
                );
                let this_display_rate = previous_display_samples as f64
                    / (presentation_time - previous_presentation_time);
                if this_display_rate > decoder_model.max_display_rate {
                    decoder_model.max_display_rate = this_display_rate;
                }
            }
        }
    }

    pub(crate) fn init_level_info_entry(
        info: &mut AV1LevelInfo,
        upscaled_width: i32,
        height: i32,
        input: &DecoderModelInitInput,
    ) {
        info.level_spec.level = SEQ_LEVEL_MAX as AV1_LEVEL;
        info.level_stats.min_cropped_tile_width = i32::MAX;
        info.level_stats.min_cropped_tile_height = i32::MAX;
        info.level_stats.min_frame_width = i32::MAX;
        info.level_stats.min_frame_height = i32::MAX;
        info.level_stats.tile_width_is_valid = 1;
        info.level_stats.min_cr = 1e8;
        info.frame_window_buffer.num = 0;
        info.frame_window_buffer.start = 0;

        let pic_size = upscaled_width * height;
        for level in (SEQ_LEVEL_2_0 as usize)..(SEQ_LEVELS as usize) {
            let spec = &AV1_LEVEL_DEFS[level];
            let model = &mut info.decoder_models[level];
            if upscaled_width > spec.max_h_size
                || height > spec.max_v_size
                || pic_size > spec.max_picture_size
            {
                model.status = DECODER_MODEL_DISABLED as DECODER_MODEL_STATUS;
            } else {
                decoder_model_init(input, level as AV1_LEVEL, model);
            }
        }
    }

    pub(crate) fn get_min_cr(
        level_spec: &AV1LevelSpec,
        mut tier: i32,
        is_still_picture: i32,
        decoded_sample_rate: i64,
    ) -> f64 {
        if is_still_picture != 0 {
            return 0.8;
        }
        if (level_spec.level as i32) < (SEQ_LEVEL_4_0 as i32) {
            tier = 0;
        }
        let min_cr_basis = if tier != 0 {
            level_spec.high_cr
        } else {
            level_spec.main_cr
        };
        let speed_adj = decoded_sample_rate as f64 / level_spec.max_display_rate as f64;
        let cr = min_cr_basis * speed_adj;
        if cr > 0.8 {
            cr
        } else {
            0.8
        }
    }

    pub(crate) fn get_min_cr_for_level(
        level_index: AV1_LEVEL,
        tier: i32,
        is_still_picture: i32,
    ) -> f64 {
        c_assert!(
            is_valid_seq_level_idx(level_index) != 0,
            c"is_valid_seq_level_idx(level_index)",
            c"upstream/aom/av1/encoder/level.c",
            949,
            c"av1_get_min_cr_for_level"
        );
        let spec = &AV1_LEVEL_DEFS[level_index as usize];
        get_min_cr(spec, tier, is_still_picture, spec.max_decode_rate)
    }

    fn get_temporal_parallel_params(scalability_mode_idc: i32) -> (i32, i32) {
        if scalability_mode_idc < 0 {
            return (1, 1);
        }
        (0, 0)
    }

    pub(crate) fn check_level_constraints(
        level_info: &AV1LevelInfo,
        level: AV1_LEVEL,
        tier: i32,
        is_still_picture: i32,
        profile: BITSTREAM_PROFILE,
        check_bitrate: bool,
    ) -> TARGET_LEVEL_FAIL_ID {
        let decoder_model = &level_info.decoder_models[level as usize];
        if u32::from(decoder_model.status) != DECODER_MODEL_OK
            && u32::from(decoder_model.status) != DECODER_MODEL_DISABLED
        {
            return DECODER_MODEL_FAIL;
        }
        let level_spec = &level_info.level_spec;
        let target_level_spec = &AV1_LEVEL_DEFS[level as usize];
        let level_stats = &level_info.level_stats;

        if level_spec.max_picture_size > target_level_spec.max_picture_size {
            return LUMA_PIC_SIZE_TOO_LARGE;
        }
        if level_spec.max_h_size > target_level_spec.max_h_size {
            return LUMA_PIC_H_SIZE_TOO_LARGE;
        }
        if level_spec.max_v_size > target_level_spec.max_v_size {
            return LUMA_PIC_V_SIZE_TOO_LARGE;
        }
        if level_spec.max_tile_cols > target_level_spec.max_tile_cols {
            return TOO_MANY_TILE_COLUMNS;
        }
        if level_spec.max_tiles > target_level_spec.max_tiles {
            return TOO_MANY_TILES;
        }
        if level_spec.max_header_rate > target_level_spec.max_header_rate {
            return FRAME_HEADER_RATE_TOO_HIGH;
        }
        if decoder_model.max_display_rate > target_level_spec.max_display_rate as f64 {
            return DISPLAY_RATE_TOO_HIGH;
        }
        if level_spec.max_decode_rate > target_level_spec.max_decode_rate {
            return DECODE_RATE_TOO_HIGH;
        }
        if level_spec.max_tile_rate > target_level_spec.max_tiles * 120 {
            return TILE_RATE_TOO_HIGH;
        }
        if level_stats.max_tile_size > MAX_TILE_AREA {
            return TILE_TOO_LARGE;
        }
        if level_stats.max_superres_tile_width > MAX_TILE_WIDTH {
            return SUPERRES_TILE_WIDTH_TOO_LARGE;
        }
        if level_stats.min_cropped_tile_width < MIN_CROPPED_TILE_WIDTH {
            return CROPPED_TILE_WIDTH_TOO_SMALL;
        }
        if level_stats.min_cropped_tile_height < MIN_CROPPED_TILE_HEIGHT {
            return CROPPED_TILE_HEIGHT_TOO_SMALL;
        }
        if level_stats.min_frame_width < MIN_FRAME_WIDTH {
            return LUMA_PIC_H_SIZE_TOO_SMALL;
        }
        if level_stats.min_frame_height < MIN_FRAME_HEIGHT {
            return LUMA_PIC_V_SIZE_TOO_SMALL;
        }
        if level_stats.tile_width_is_valid == 0 {
            return TILE_WIDTH_INVALID;
        }

        let min_cr = get_min_cr(
            target_level_spec,
            tier,
            is_still_picture,
            level_spec.max_decode_rate,
        );
        if level_stats.min_cr < min_cr {
            return CR_TOO_SMALL;
        }

        if check_bitrate {
            let bitrate_limit = get_max_bitrate(target_level_spec, tier, profile);
            let avg_bitrate =
                level_stats.total_compressed_size * 8.0 / level_stats.total_time_encoded;
            if avg_bitrate > bitrate_limit {
                return BITRATE_TOO_HIGH;
            }
        }

        if (target_level_spec.level as i32) > (SEQ_LEVEL_5_1 as i32) {
            let (temporal_parallel_num, temporal_parallel_denom) = get_temporal_parallel_params(-1);
            let val =
                level_stats.max_tile_size * level_spec.max_header_rate * temporal_parallel_denom
                    / temporal_parallel_num;
            if val > MAX_TILE_SIZE_HEADER_RATE_PRODUCT {
                return TILE_SIZE_HEADER_RATE_TOO_HIGH;
            }
        }

        TARGET_LEVEL_OK
    }

    pub(crate) fn compute_tile_stats(
        tile_infos: impl Iterator<Item = TileInfo>,
        width: i32,
        height: i32,
        mi_cols: i32,
        superres_scale_denominator: i32,
        superres_scaled: bool,
    ) -> TileStats {
        let mut stats = TileStats {
            max_tile_size: 0,
            max_superres_tile_width: 0,
            min_cropped_tile_width: i32::MAX,
            min_cropped_tile_height: i32::MAX,
            tile_width_is_valid: 1,
        };
        let min_non_rightmost_width = if superres_scaled { 128 } else { 64 };
        for tile_info in tile_infos {
            let tile_width = (tile_info.mi_col_end - tile_info.mi_col_start) * MI_SIZE;
            let tile_height = (tile_info.mi_row_end - tile_info.mi_row_start) * MI_SIZE;
            let tile_size = tile_width * tile_height;
            stats.max_tile_size = stats.max_tile_size.max(tile_size);
            let superres_tile_width = tile_width * superres_scale_denominator / SCALE_NUMERATOR;
            stats.max_superres_tile_width = stats.max_superres_tile_width.max(superres_tile_width);
            let cropped_tile_width = width - tile_info.mi_col_start * MI_SIZE;
            let cropped_tile_height = height - tile_info.mi_row_start * MI_SIZE;
            stats.min_cropped_tile_width = stats.min_cropped_tile_width.min(cropped_tile_width);
            stats.min_cropped_tile_height = stats.min_cropped_tile_height.min(cropped_tile_height);
            if tile_info.mi_col_end != mi_cols {
                stats.tile_width_is_valid &= i32::from(tile_width >= min_non_rightmost_width);
            }
        }
        stats
    }

    pub(crate) fn store_frame_record(
        record_in: FrameRecord,
        buffer: &mut FrameWindowBuffer,
    ) -> i32 {
        if buffer.num < FRAME_WINDOW_SIZE {
            buffer.num += 1;
        } else {
            buffer.start = (buffer.start + 1) % FRAME_WINDOW_SIZE;
        }
        let new_idx = (buffer.start + buffer.num - 1) % FRAME_WINDOW_SIZE;
        buffer.buf[new_idx as usize] = record_in;
        new_idx
    }

    pub(crate) fn count_frames(buffer: &FrameWindowBuffer, duration: i64) -> i32 {
        let current_idx = (buffer.start + buffer.num - 1) % FRAME_WINDOW_SIZE;
        c_assert!(
            buffer.buf[current_idx as usize].show_frame != 0,
            c"buffer->buf[current_idx].show_frame",
            c"upstream/aom/av1/encoder/level.c",
            1197,
            c"count_frames"
        );
        let current_time = buffer.buf[current_idx as usize].ts_end;
        let time_limit = (current_time - duration).max(0);
        let mut num_frames = 1;
        let mut index = current_idx - 1;
        for _ in 0..(buffer.num - 1) {
            if index < 0 {
                index = FRAME_WINDOW_SIZE - 1;
            }
            let record = &buffer.buf[index as usize];
            if record.show_frame != 0 && record.ts_start < time_limit {
                break;
            }
            index -= 1;
            num_frames += 1;
        }
        num_frames
    }

    pub(crate) fn scan_past_frames(
        buffer: &FrameWindowBuffer,
        num_frames_to_scan: i32,
        level_spec: &mut AV1LevelSpec,
        level_stats: &mut AV1LevelStats,
    ) {
        let num_frames_in_buffer = buffer.num;
        let mut index = (buffer.start + num_frames_in_buffer - 1) % FRAME_WINDOW_SIZE;
        let mut frame_headers = 0i32;
        let mut tiles = 0i32;
        let mut display_samples = 0i64;
        let mut decoded_samples = 0i64;
        let mut encoded_size_in_bytes = 0usize;

        let count = num_frames_in_buffer.min(num_frames_to_scan);
        for _ in 0..count {
            let record = &buffer.buf[index as usize];
            if record.show_existing_frame == 0 {
                frame_headers += record.frame_header_count;
                decoded_samples += i64::from(record.pic_size);
            }
            if record.show_frame != 0 {
                display_samples += i64::from(record.pic_size);
            }
            tiles += record.tiles;
            encoded_size_in_bytes =
                encoded_size_in_bytes.wrapping_add(record.encoded_size_in_bytes);
            index -= 1;
            if index < 0 {
                index = FRAME_WINDOW_SIZE - 1;
            }
        }

        level_spec.max_header_rate = level_spec.max_header_rate.max(frame_headers);
        level_spec.max_display_rate = level_spec.max_display_rate.max(display_samples);
        level_spec.max_decode_rate = level_spec.max_decode_rate.max(decoded_samples);
        level_spec.max_tile_rate = level_spec.max_tile_rate.max(tiles);
        let max_bits = encoded_size_in_bytes.wrapping_mul(8).min(i32::MAX as usize) as i32;
        level_stats.max_bitrate = level_stats.max_bitrate.max(max_bits);
    }

    pub(crate) fn update_operating_point_level_info(
        level_info: &mut AV1LevelInfo,
        update: &FrameLevelUpdate,
        target_level: AV1_LEVEL,
        strict_level_conformance: bool,
        tier: i32,
        is_still_picture: i32,
        profile: BITSTREAM_PROFILE,
    ) -> Option<(AV1_LEVEL, TARGET_LEVEL_FAIL_ID)> {
        let tiles = update.tile_cols * update.tile_rows;
        let luma_pic_size = update.upscaled_width * update.height;

        let stats = &mut level_info.level_stats;
        stats.max_tile_size = stats.max_tile_size.max(update.tile_stats.max_tile_size);
        stats.max_superres_tile_width = stats
            .max_superres_tile_width
            .max(update.tile_stats.max_superres_tile_width);
        stats.min_cropped_tile_width = stats
            .min_cropped_tile_width
            .min(update.tile_stats.min_cropped_tile_width);
        stats.min_cropped_tile_height = stats
            .min_cropped_tile_height
            .min(update.tile_stats.min_cropped_tile_height);
        stats.tile_width_is_valid &= update.tile_stats.tile_width_is_valid;
        stats.min_frame_width = stats.min_frame_width.min(update.width);
        stats.min_frame_height = stats.min_frame_height.min(update.height);
        if update.compression_ratio < stats.min_cr {
            stats.min_cr = update.compression_ratio;
        }
        stats.total_compressed_size += update.size as f64;

        let spec = &mut level_info.level_spec;
        spec.max_picture_size = spec.max_picture_size.max(luma_pic_size);
        spec.max_h_size = spec.max_h_size.max(update.upscaled_width);
        spec.max_v_size = spec.max_v_size.max(update.height);
        spec.max_tile_cols = spec.max_tile_cols.max(update.tile_cols);
        spec.max_tiles = spec.max_tiles.max(tiles);

        store_frame_record(
            FrameRecord {
                ts_start: update.ts_start,
                ts_end: update.ts_end,
                encoded_size_in_bytes: update.size,
                pic_size: luma_pic_size,
                frame_header_count: update.frame_header_count,
                tiles,
                show_frame: update.show_frame,
                show_existing_frame: update.show_existing_frame,
            },
            &mut level_info.frame_window_buffer,
        );

        if update.show_frame != 0 {
            let encoded_frames_in_last_second =
                count_frames(&level_info.frame_window_buffer, TICKS_PER_SEC);
            scan_past_frames(
                &level_info.frame_window_buffer,
                encoded_frames_in_last_second,
                &mut level_info.level_spec,
                &mut level_info.level_stats,
            );
            level_info.level_stats.total_time_encoded +=
                (update.prev_ts_end - update.prev_ts_start) as f64 / TICKS_PER_SEC as f64;
        }

        for model in &mut level_info.decoder_models[..(SEQ_LEVELS as usize)] {
            decoder_model_process_frame(&update.decode_input, update.size << 3, model);
        }

        if (target_level as i32) < (SEQ_LEVELS as i32) && strict_level_conformance {
            c_assert!(
                is_valid_seq_level_idx(target_level) != 0,
                c"is_valid_seq_level_idx(target_level)",
                c"upstream/aom/av1/encoder/level.c",
                1350,
                c"av1_update_level_info"
            );
            let fail_id = check_level_constraints(
                level_info,
                target_level,
                tier,
                is_still_picture,
                profile,
                false,
            );
            if fail_id != TARGET_LEVEL_OK {
                return Some((target_level, fail_id));
            }
        }
        None
    }

    pub(crate) fn select_seq_level_idx(
        level_info: &AV1LevelInfo,
        tier: i32,
        is_still_picture: i32,
        profile: BITSTREAM_PROFILE,
    ) -> i32 {
        for level in 0..(SEQ_LEVELS as i32) {
            if is_valid_seq_level_idx(level as AV1_LEVEL) == 0 {
                continue;
            }
            let fail_id = check_level_constraints(
                level_info,
                level as AV1_LEVEL,
                tier,
                is_still_picture,
                profile,
                true,
            );
            if fail_id == TARGET_LEVEL_OK {
                return level;
            }
        }
        SEQ_LEVEL_MAX as i32
    }

    pub(crate) fn fill_target_seq_level_idx(
        op_count: usize,
        keep_level_stats: u32,
        target_seq_level_idx_in: &[AV1_LEVEL],
        out: &mut [MaybeUninit<i32>],
    ) {
        for op in 0..op_count {
            let val = if ((keep_level_stats >> op) & 1) == 0 {
                SEQ_LEVEL_MAX as i32
            } else {
                target_seq_level_idx_in[op] as i32
            };
            out[op].write(val);
        }
    }

    pub(super) fn assert_level_info_non_null(non_null: bool, line: u32, func: &core::ffi::CStr) {
        c_assert!(
            non_null,
            c"level_info != NULL",
            c"upstream/aom/av1/encoder/level.c",
            line,
            func
        );
    }

    pub(super) fn init_level_info_for_op(
        info: &mut AV1LevelInfo,
        upscaled_width: i32,
        height: i32,
        timing: &aom_timing_info_t,
        timing_info_present: bool,
        profile: BITSTREAM_PROFILE,
        framerate: f64,
        tier: u8,
        initial_display_delay: i32,
    ) {
        let input = DecoderModelInitInput {
            tier: i32::from(tier),
            profile,
            timing_info_present,
            num_ticks_per_picture: timing.num_ticks_per_picture,
            num_units_in_display_tick: timing.num_units_in_display_tick,
            time_scale: timing.time_scale,
            framerate,
            initial_display_delay,
        };
        init_level_info_entry(info, upscaled_width, height, &input);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn build_frame_level_update(
        size: usize,
        ts_start: i64,
        ts_end: i64,
        ts: &TimeStamps,
        upscaled_width: i32,
        width: i32,
        height: i32,
        tiles: &CommonTileParams,
        frame_header_count: i32,
        show_frame: i32,
        show_existing_frame: i32,
        tile_stats: TileStats,
        compression_ratio: f64,
        max_dims: (i32, i32),
        cur_frame: &CurrentFrame,
        existing_fb_idx_to_show: usize,
    ) -> FrameLevelUpdate {
        FrameLevelUpdate {
            size,
            ts_start,
            ts_end,
            prev_ts_start: ts.prev_ts_start,
            prev_ts_end: ts.prev_ts_end,
            upscaled_width,
            width,
            height,
            tile_cols: tiles.cols,
            tile_rows: tiles.rows,
            frame_header_count,
            show_frame,
            show_existing_frame,
            tile_stats,
            compression_ratio,
            decode_input: FrameDecodeInput {
                superres_upscaled_width: upscaled_width,
                height,
                max_frame_width: max_dims.0,
                max_frame_height: max_dims.1,
                frame_type: cur_frame.frame_type,
                show_frame: show_frame != 0,
                show_existing_frame: show_existing_frame != 0,
                existing_fb_idx_to_show,
                refresh_frame_flags: cur_frame.refresh_frame_flags,
            },
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn build_frame_level_update_pack(
        size: usize,
        ts_pair: [i64; 2],
        ts: &TimeStamps,
        dims: [i32; 8],
        tiles: &CommonTileParams,
        tile_stats: TileStats,
        cr: f64,
        cf: &CurrentFrame,
        efb: usize,
    ) -> FrameLevelUpdate {
        let [uw, w, h, fhc, sf, sef, mw, mh] = dims;
        build_frame_level_update(
            size,
            ts_pair[0],
            ts_pair[1],
            ts,
            uw,
            w,
            h,
            tiles,
            fhc,
            sf,
            sef,
            tile_stats,
            cr,
            (mw, mh),
            cf,
            efb,
        )
    }

    pub(super) fn level_fail_parts(
        lvl: AV1_LEVEL,
        fail_id: TARGET_LEVEL_FAIL_ID,
    ) -> (i32, i32, *const core::ffi::c_char) {
        (
            2 + (lvl as i32 >> 2),
            lvl as i32 & 3,
            LEVEL_FAIL_MESSAGES[fail_id as usize].as_ptr(),
        )
    }
}

#[inline]
pub(crate) extern "C-unwind" fn is_in_operating_point(
    operating_point: i32,
    temporal_layer_id: i32,
    spatial_layer_id: i32,
) -> i32 {
    if operating_point == 0 {
        return 1;
    }
    i32::from(
        ((operating_point >> temporal_layer_id) & 1) != 0
            && ((operating_point >> (spatial_layer_id + 8)) & 1) != 0,
    )
}

pub extern "C-unwind" fn av1_get_max_bitrate_for_level(
    level_index: AV1_LEVEL,
    tier: i32,
    profile: BITSTREAM_PROFILE,
) -> f64 {
    core_impl::get_max_bitrate_for_level(level_index, tier, profile)
}

struct SeqLevelFields<'a> {
    cnt: usize,
    idc: &'a [i32; 32],
    tier: &'a [u8; 32],
    still: i32,
    profile: BITSTREAM_PROFILE,
}

#[allow(clippy::too_many_arguments)]
fn build_level_upd(
    size: usize,
    ts_se: [i64; 2],
    ts: &TimeStamps,
    d: [i32; 10],
    efb: usize,
    tiles: &CommonTileParams,
    tis: impl Iterator<Item = TileInfo>,
    cr: f64,
    cf: &CurrentFrame,
) -> core_impl::FrameLevelUpdate {
    let [uw, w, h, fhc, sf, sef, mc, sd, mfw, mfh] = d;
    let tst = core_impl::compute_tile_stats(tis, w, h, mc, sd, w != uw);
    let pack = [uw, w, h, fhc, sf, sef, mfw, mfh];
    core_impl::build_frame_level_update_pack(size, ts_se, ts, pack, tiles, tst, cr, cf, efb)
}

fn update_op_level_from_sp(
    info: &mut AV1LevelInfo,
    upd: &core_impl::FrameLevelUpdate,
    sp: &SeqLevelFields<'_>,
    tlvl: AV1_LEVEL,
    strict: bool,
    op: usize,
) -> Option<(i32, i32, *const core::ffi::c_char)> {
    let tr = i32::from(sp.tier[op]);
    core_impl::update_operating_point_level_info(info, upd, tlvl, strict, tr, sp.still, sp.profile)
        .map(|(l, f)| core_impl::level_fail_parts(l, f))
}

fn op_is_active(sp: &SeqLevelFields<'_>, keep: u32, tl: i32, sl: i32, i: usize) -> bool {
    is_in_operating_point(sp.idc[i], tl, sl) != 0 && ((keep >> i) & 1) != 0
}

fn update_active_ops<'a>(
    sp: &SeqLevelFields<'_>,
    keep: u32,
    tl: i32,
    sl: i32,
    upd: &core_impl::FrameLevelUpdate,
    strict: bool,
    mut on_op: impl FnMut(usize) -> Option<(AV1_LEVEL, &'a mut AV1LevelInfo)>,
) -> Option<(i32, i32, *const core::ffi::c_char)> {
    for i in 0..sp.cnt {
        if !op_is_active(sp, keep, tl, sl, i) {
            continue;
        }
        let Some((tlvl, info)) = on_op(i) else {
            core_impl::assert_level_info_non_null(false, 1297, c"av1_update_level_info");
            continue;
        };
        if let Some(fail) = update_op_level_from_sp(info, upd, sp, tlvl, strict, i) {
            return Some(fail);
        }
    }
    None
}

fn fill_seq_levels<'a>(
    tier: &[u8; 32],
    still: i32,
    profile: BITSTREAM_PROFILE,
    keep: u32,
    out: &mut [MaybeUninit<i32>],
    mut get_info: impl FnMut(usize) -> Option<&'a AV1LevelInfo>,
) {
    for (op, s) in out.iter_mut().enumerate() {
        if ((keep >> op) & 1) == 0 {
            s.write(SEQ_LEVEL_MAX as i32);
        } else {
            let info = get_info(op);
            core_impl::assert_level_info_non_null(info.is_some(), 1376, c"av1_get_seq_level_idx");
            let v =
                core_impl::select_seq_level_idx(info.unwrap(), i32::from(tier[op]), still, profile);
            s.write(v);
        }
    }
}

// SAFETY: caller guarantees `max_tiles` and `max_tile_cols` point to writable
// (possibly uninitialized) `i32` slots.
pub unsafe extern "C-unwind" fn av1_get_max_tiles_for_level(
    level_index: AV1_LEVEL,
    max_tiles: *mut i32,
    max_tile_cols: *mut i32,
) {
    let (t, tc) = core_impl::get_max_tiles_for_level(level_index);
    (max_tiles.write(t), max_tile_cols.write(tc));
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` and `decoder_model`
// is either null or points to a readable `DECODER_MODEL`.
pub unsafe extern "C-unwind" fn av1_decoder_model_try_smooth_buf(
    cpi: *const AV1_COMP,
    coded_bits: usize,
    decoder_model: *const DECODER_MODEL,
) -> DECODER_MODEL_STATUS {
    let Some(dm) = decoder_model.as_ref() else {
        return DECODER_MODEL_OK as DECODER_MODEL_STATUS;
    };
    let sef = *(&raw const (*cpi).common.show_existing_frame) != 0;
    core_impl::decoder_model_try_smooth_buf(sef, coded_bits, dm)
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid
// `common.seq_params` and `ppi`, and each non-null `ppi.level_params.level_info[i]`
// points to an exclusively owned `AV1LevelInfo` allocation (which may be uninitialized).
pub unsafe extern "C-unwind" fn av1_init_level_info(cpi: *mut AV1_COMP) {
    let (cm, ppi) = (&raw const (*cpi).common, *(&raw const (*cpi).ppi));
    let sp = *(&raw const (*cm).seq_params);
    let ti = &*(&raw const (*sp).timing_info);
    let (tip, prof) = (
        *(&raw const (*sp).timing_info_present) != 0,
        *(&raw const (*sp).profile),
    );
    let (uw, h, fr) = (
        *(&raw const (*cm).superres_upscaled_width),
        *(&raw const (*cm).height),
        *(&raw const (*cpi).framerate),
    );
    for op in 0..(MAX_NUM_OPERATING_POINTS as usize) {
        let p = *(&raw const (*ppi).level_params.level_info[op]);
        if !p.is_null() {
            core::ptr::write_bytes(p, 0, 1);
            let tr = *(&raw const (*sp).tier[op]);
            let idd = *(&raw const (*sp).op_params[op].initial_display_delay);
            core_impl::init_level_info_for_op(&mut *p, uw, h, ti, tip, prof, fr, tr, idd);
        }
    }
}

pub extern "C-unwind" fn av1_get_min_cr_for_level(
    level_index: AV1_LEVEL,
    tier: i32,
    is_still_picture: i32,
) -> f64 {
    core_impl::get_min_cr_for_level(level_index, tier, is_still_picture)
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid
// `common`, `common.seq_params`, `ppi`, `tile_data` covering `tiles.rows * tiles.cols`
// entries, and exclusively owned `level_info[i]` pointers for all active operating points.
pub unsafe extern "C-unwind" fn av1_update_level_info(
    cpi: *mut AV1_COMP,
    size: usize,
    ts_start: i64,
    ts_end: i64,
) {
    let (cm, ppi) = (&raw const (*cpi).common, *(&raw const (*cpi).ppi));
    let (lp, sp) = (
        &raw const (*ppi).level_params,
        *(&raw const (*cm).seq_params),
    );
    let (tiles, tdb) = (&*(&raw const (*cm).tiles), *(&raw const (*cpi).tile_data));
    let tn = (tiles.rows * tiles.cols).max(0) as usize;
    let tis = (0..tn).map(|i| *(&raw const (*tdb.add(i)).tile_info));
    let d = [
        *(&raw const (*cm).superres_upscaled_width),
        *(&raw const (*cm).width),
        *(&raw const (*cm).height),
        *(&raw const (*cpi).frame_header_count),
        *(&raw const (*cm).show_frame),
        *(&raw const (*cm).show_existing_frame),
        *(&raw const (*cm).mi_params.mi_cols),
        i32::from(*(&raw const (*cm).superres_scale_denominator)),
        *(&raw const (*sp).max_frame_width),
        *(&raw const (*sp).max_frame_height),
    ];
    let (ts, cf) = (
        &*(&raw const (*cpi).time_stamps),
        &*(&raw const (*cm).current_frame),
    );
    let cr = av1_get_compression_ratio(cm, size);
    let efb = *(&raw const (*cpi).existing_fb_idx_to_show) as usize;
    let upd = build_level_upd(size, [ts_start, ts_end], ts, d, efb, tiles, tis, cr, cf);
    let sf = SeqLevelFields {
        cnt: (*(&raw const (*sp).operating_points_cnt_minus_1) + 1) as usize,
        idc: &*(&raw const (*sp).operating_point_idc),
        tier: &*(&raw const (*sp).tier),
        still: i32::from(*(&raw const (*sp).still_picture)),
        profile: *(&raw const (*sp).profile),
    };
    let (tl, sl) = (
        *(&raw const (*cm).temporal_layer_id),
        *(&raw const (*cm).spatial_layer_id),
    );
    let strict = *(&raw const (*cpi).oxcf.strict_level_conformance) != 0;
    let keep = *(&raw const (*lp).keep_level_stats);
    let on_op = |i: usize| {
        let p = *(&raw const (*lp).level_info[i]);
        (!p.is_null()).then(|| (*(&raw const (*lp).target_seq_level_idx[i]), &mut *p))
    };
    if let Some((mj, mn, msg)) = update_active_ops(&sf, keep, tl, sl, &upd, strict, on_op) {
        let fmt = c"Failed to encode to the target level %d_%d. %s".as_ptr();
        aom_internal_error(*(&raw const (*cm).error), AOM_CODEC_ERROR, fmt, mj, mn, msg);
    }
}

// SAFETY: caller guarantees `seq_params` and `level_params` point to valid structs,
// `level_params.level_info[op]` is valid whenever bit `op` of `keep_level_stats` is set,
// and `seq_level_idx` points to at least `operating_points_cnt_minus_1 + 1` writable
// (possibly uninitialized) `i32` entries.
pub unsafe extern "C-unwind" fn av1_get_seq_level_idx(
    seq_params: *const SequenceHeader,
    level_params: *const AV1LevelParams,
    seq_level_idx: *mut i32,
) -> aom_codec_err_t {
    let n = (*(&raw const (*seq_params).operating_points_cnt_minus_1) + 1) as usize;
    let tier = &*(&raw const (*seq_params).tier);
    let still = i32::from(*(&raw const (*seq_params).still_picture));
    let profile = *(&raw const (*seq_params).profile);
    let keep = *(&raw const (*level_params).keep_level_stats);
    let out = core::slice::from_raw_parts_mut(seq_level_idx.cast::<MaybeUninit<i32>>(), n);
    fill_seq_levels(tier, still, profile, keep, out, |op| {
        (*(&raw const (*level_params).level_info[op])).as_ref()
    });
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `seq_params` and `level_params` point to valid structs
// and `target_seq_level_idx` points to at least `operating_points_cnt_minus_1 + 1`
// writable (possibly uninitialized) `i32` entries.
pub unsafe extern "C-unwind" fn av1_get_target_seq_level_idx(
    seq_params: *const SequenceHeader,
    level_params: *const AV1LevelParams,
    target_seq_level_idx: *mut i32,
) -> aom_codec_err_t {
    let n = (*(&raw const (*seq_params).operating_points_cnt_minus_1) + 1) as usize;
    let out = core::slice::from_raw_parts_mut(target_seq_level_idx.cast::<MaybeUninit<i32>>(), n);
    let keep = *(&raw const (*level_params).keep_level_stats);
    let tgt = &*(&raw const (*level_params).target_seq_level_idx);
    core_impl::fill_target_seq_level_idx(n, keep, tgt, out);
    AOM_CODEC_OK
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;

    fn sample_decoder_model_input() -> core_impl::DecoderModelInitInput {
        core_impl::DecoderModelInitInput {
            tier: 0,
            profile: PROFILE_0 as BITSTREAM_PROFILE,
            timing_info_present: false,
            num_ticks_per_picture: 1,
            num_units_in_display_tick: 1,
            time_scale: 30,
            framerate: 30.0,
            initial_display_delay: 0,
        }
    }

    #[test]
    fn level_tables_bitrate_tiles_and_min_cr() {
        // Below level 4.0, high tier clamps to main tier.
        assert_eq!(
            av1_get_max_bitrate_for_level(
                SEQ_LEVEL_3_1 as AV1_LEVEL,
                0,
                PROFILE_0 as BITSTREAM_PROFILE
            ),
            av1_get_max_bitrate_for_level(
                SEQ_LEVEL_3_1 as AV1_LEVEL,
                1,
                PROFILE_0 as BITSTREAM_PROFILE
            )
        );
        // At level 4.0+, high tier allows higher bitrate than main tier.
        let main_40 = av1_get_max_bitrate_for_level(
            SEQ_LEVEL_4_0 as AV1_LEVEL,
            0,
            PROFILE_0 as BITSTREAM_PROFILE,
        );
        let high_40 = av1_get_max_bitrate_for_level(
            SEQ_LEVEL_4_0 as AV1_LEVEL,
            1,
            PROFILE_0 as BITSTREAM_PROFILE,
        );
        assert!(high_40 > main_40);
        // Profile 1 doubles Profile 0 bitrate.
        let p1_40 = av1_get_max_bitrate_for_level(
            SEQ_LEVEL_4_0 as AV1_LEVEL,
            0,
            PROFILE_1 as BITSTREAM_PROFILE,
        );
        assert_eq!(p1_40, main_40 * 2.0);

        let (max_tiles, max_tile_cols) =
            core_impl::get_max_tiles_for_level(SEQ_LEVEL_5_0 as AV1_LEVEL);
        assert_eq!(max_tiles, 64);
        assert_eq!(max_tile_cols, 8);

        assert!(av1_get_min_cr_for_level(SEQ_LEVEL_5_0 as AV1_LEVEL, 0, 0) > 0.0);
        assert_eq!(
            av1_get_min_cr_for_level(SEQ_LEVEL_2_0 as AV1_LEVEL, 0, 1),
            0.8
        );
    }

    #[test]
    fn frame_window_buffer_wraparound_and_scan() {
        let mut buf: FrameWindowBuffer = unsafe { core::mem::zeroed() };
        for i in 0..5i64 {
            core_impl::store_frame_record(
                FrameRecord {
                    ts_start: i * 1_000_000,
                    ts_end: (i + 1) * 1_000_000,
                    encoded_size_in_bytes: 1000,
                    pic_size: 64 * 64,
                    frame_header_count: 1,
                    tiles: 1,
                    show_frame: 1,
                    show_existing_frame: 0,
                },
                &mut buf,
            );
        }
        assert_eq!(buf.num, 5);
        assert_eq!(core_impl::count_frames(&buf, 2_500_000), 2);
        assert_eq!(core_impl::count_frames(&buf, 3_000_000), 3);

        let mut info: AV1LevelInfo = unsafe { core::mem::zeroed() };
        core_impl::init_level_info_entry(&mut info, 64, 64, &sample_decoder_model_input());
        core_impl::scan_past_frames(&buf, 3, &mut info.level_spec, &mut info.level_stats);
        assert_eq!(info.level_spec.max_display_rate, 3 * 64 * 64);
        assert_eq!(info.level_spec.max_decode_rate, 3 * 64 * 64);
    }

    #[test]
    fn tile_stats_and_target_level_fill() {
        // Leave `TileDataEnc.inter_mode_rd_models` uninitialized (as happens when
        // `use_nonrd_pick_mode != 0`) and project only `tile_info` via raw pointers
        // to verify Miri `-Zmiri-recursive-validation` cleanliness.
        let mut tiles = [const { MaybeUninit::<TileDataEnc>::uninit() }; 4];
        let coords = [
            (0, 16, 0, 16),
            (16, 32, 0, 16),
            (0, 16, 16, 32),
            (16, 32, 16, 32),
        ];
        for (slot, (c0, c1, r0, r1)) in tiles.iter_mut().zip(coords) {
            let td = slot.as_mut_ptr();
            // SAFETY: writing only the `tile_info` field of a valid `MaybeUninit<TileDataEnc>`.
            unsafe {
                (&raw mut (*td).tile_info).write(TileInfo {
                    mi_row_start: r0,
                    mi_row_end: r1,
                    mi_col_start: c0,
                    mi_col_end: c1,
                    tile_row: 0,
                    tile_col: 0,
                });
            }
        }
        let tile_ptr = tiles.as_ptr().cast::<TileDataEnc>();
        let tile_infos = (0..4).map(|i| {
            // SAFETY: `tile_info` was initialized in every element `0..4`.
            unsafe { *(&raw const (*tile_ptr.add(i)).tile_info) }
        });
        let stats = core_impl::compute_tile_stats(tile_infos, 128, 128, 32, SCALE_NUMERATOR, false);
        assert_eq!(stats.max_tile_size, 64 * 64);
        assert_eq!(stats.max_superres_tile_width, 64);
        assert_eq!(stats.min_cropped_tile_width, 64);
        assert_eq!(stats.min_cropped_tile_height, 64);
        assert_eq!(stats.tile_width_is_valid, 1);

        let mut target = [SEQ_LEVEL_MAX as AV1_LEVEL; MAX_NUM_OPERATING_POINTS as usize];
        target[0] = SEQ_LEVEL_4_0 as AV1_LEVEL;
        target[1] = SEQ_LEVEL_5_1 as AV1_LEVEL;
        let mut out = [MaybeUninit::<i32>::uninit(); 2];
        core_impl::fill_target_seq_level_idx(2, 0b01, &target, &mut out);
        // SAFETY: both slots were initialized by `fill_target_seq_level_idx`.
        unsafe {
            assert_eq!(out[0].assume_init(), SEQ_LEVEL_4_0 as i32);
            assert_eq!(out[1].assume_init(), SEQ_LEVEL_MAX as i32);
        }
    }

    #[test]
    fn decoder_model_normal_and_select_level() {
        let input = sample_decoder_model_input();
        let mut dm: DECODER_MODEL = unsafe { core::mem::zeroed() };
        core_impl::decoder_model_init(&input, SEQ_LEVEL_4_0 as AV1_LEVEL, &mut dm);
        assert_eq!(u32::from(dm.status), DECODER_MODEL_OK);

        let frame = core_impl::FrameDecodeInput {
            superres_upscaled_width: 320,
            height: 240,
            max_frame_width: 320,
            max_frame_height: 240,
            frame_type: KEY_FRAME as FRAME_TYPE,
            show_frame: true,
            show_existing_frame: false,
            existing_fb_idx_to_show: 0,
            refresh_frame_flags: 0xFF,
        };
        assert_eq!(
            u32::from(core_impl::decoder_model_try_smooth_buf(false, 16_000, &dm)),
            DECODER_MODEL_OK
        );
        core_impl::decoder_model_process_frame(&frame, 16_000, &mut dm);
        assert_eq!(u32::from(dm.status), DECODER_MODEL_OK);
        assert_eq!(dm.num_frame, 0);

        let mut info: AV1LevelInfo = unsafe { core::mem::zeroed() };
        core_impl::init_level_info_entry(&mut info, 320, 240, &input);
        let lvl = core_impl::select_seq_level_idx(&info, 0, 1, PROFILE_0 as BITSTREAM_PROFILE);
        assert_eq!(lvl, SEQ_LEVEL_2_0 as i32);
    }
}
