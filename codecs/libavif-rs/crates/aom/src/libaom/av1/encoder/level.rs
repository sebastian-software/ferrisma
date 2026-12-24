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

use crate::aom::aom_codec::aom_internal_error;
use crate::av1::encoder::encoder::av1_get_compression_ratio;
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::memset;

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
unsafe extern "C-unwind" fn av1_superres_scaled(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).width != (*cm).superres_upscaled_width) as i32;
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
static av1_level_defs: [AV1LevelSpec; 28] = [
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_2_0 as i32 as AV1_LEVEL,
            max_picture_size: 147456,
            max_h_size: 2048,
            max_v_size: 1152,
            max_header_rate: 150,
            max_tile_rate: 0,
            max_tiles: 8,
            max_tile_cols: 4,
            max_display_rate: 4423680,
            max_decode_rate: 5529600,
            main_mbps: 1.5f64,
            high_mbps: 0 as f64,
            main_cr: 2.0f64,
            high_cr: 0 as f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_2_1 as i32 as AV1_LEVEL,
            max_picture_size: 278784,
            max_h_size: 2816,
            max_v_size: 1584,
            max_header_rate: 150,
            max_tile_rate: 0,
            max_tiles: 8,
            max_tile_cols: 4,
            max_display_rate: 8363520,
            max_decode_rate: 10454400,
            main_mbps: 3.0f64,
            high_mbps: 0 as f64,
            main_cr: 2.0f64,
            high_cr: 0 as f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            max_picture_size: 0,
            max_h_size: 0,
            max_v_size: 0,
            max_header_rate: 0,
            max_tile_rate: 0,
            max_tiles: 0,
            max_tile_cols: 0,
            max_display_rate: 0,
            max_decode_rate: 0,
            main_mbps: 0 as f64,
            high_mbps: 0 as f64,
            main_cr: 0 as f64,
            high_cr: 0 as f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            max_picture_size: 0,
            max_h_size: 0,
            max_v_size: 0,
            max_header_rate: 0,
            max_tile_rate: 0,
            max_tiles: 0,
            max_tile_cols: 0,
            max_display_rate: 0,
            max_decode_rate: 0,
            main_mbps: 0 as f64,
            high_mbps: 0 as f64,
            main_cr: 0 as f64,
            high_cr: 0 as f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_3_0 as i32 as AV1_LEVEL,
            max_picture_size: 665856,
            max_h_size: 4352,
            max_v_size: 2448,
            max_header_rate: 150,
            max_tile_rate: 0,
            max_tiles: 16,
            max_tile_cols: 6,
            max_display_rate: 19975680,
            max_decode_rate: 24969600,
            main_mbps: 6.0f64,
            high_mbps: 0 as f64,
            main_cr: 2.0f64,
            high_cr: 0 as f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_3_1 as i32 as AV1_LEVEL,
            max_picture_size: 1065024,
            max_h_size: 5504,
            max_v_size: 3096,
            max_header_rate: 150,
            max_tile_rate: 0,
            max_tiles: 16,
            max_tile_cols: 6,
            max_display_rate: 31950720,
            max_decode_rate: 39938400,
            main_mbps: 10.0f64,
            high_mbps: 0 as f64,
            main_cr: 2.0f64,
            high_cr: 0 as f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            max_picture_size: 0,
            max_h_size: 0,
            max_v_size: 0,
            max_header_rate: 0,
            max_tile_rate: 0,
            max_tiles: 0,
            max_tile_cols: 0,
            max_display_rate: 0,
            max_decode_rate: 0,
            main_mbps: 0 as f64,
            high_mbps: 0 as f64,
            main_cr: 0 as f64,
            high_cr: 0 as f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            max_picture_size: 0,
            max_h_size: 0,
            max_v_size: 0,
            max_header_rate: 0,
            max_tile_rate: 0,
            max_tiles: 0,
            max_tile_cols: 0,
            max_display_rate: 0,
            max_decode_rate: 0,
            main_mbps: 0 as f64,
            high_mbps: 0 as f64,
            main_cr: 0 as f64,
            high_cr: 0 as f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_4_0 as i32 as AV1_LEVEL,
            max_picture_size: 2359296,
            max_h_size: 6144,
            max_v_size: 3456,
            max_header_rate: 300,
            max_tile_rate: 0,
            max_tiles: 32,
            max_tile_cols: 8,
            max_display_rate: 70778880,
            max_decode_rate: 77856768,
            main_mbps: 12.0f64,
            high_mbps: 30.0f64,
            main_cr: 4.0f64,
            high_cr: 4.0f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_4_1 as i32 as AV1_LEVEL,
            max_picture_size: 2359296,
            max_h_size: 6144,
            max_v_size: 3456,
            max_header_rate: 300,
            max_tile_rate: 0,
            max_tiles: 32,
            max_tile_cols: 8,
            max_display_rate: 141557760,
            max_decode_rate: 155713536,
            main_mbps: 20.0f64,
            high_mbps: 50.0f64,
            main_cr: 4.0f64,
            high_cr: 4.0f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            max_picture_size: 0,
            max_h_size: 0,
            max_v_size: 0,
            max_header_rate: 0,
            max_tile_rate: 0,
            max_tiles: 0,
            max_tile_cols: 0,
            max_display_rate: 0,
            max_decode_rate: 0,
            main_mbps: 0 as f64,
            high_mbps: 0 as f64,
            main_cr: 0 as f64,
            high_cr: 0 as f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            max_picture_size: 0,
            max_h_size: 0,
            max_v_size: 0,
            max_header_rate: 0,
            max_tile_rate: 0,
            max_tiles: 0,
            max_tile_cols: 0,
            max_display_rate: 0,
            max_decode_rate: 0,
            main_mbps: 0 as f64,
            high_mbps: 0 as f64,
            main_cr: 0 as f64,
            high_cr: 0 as f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_5_0 as i32 as AV1_LEVEL,
            max_picture_size: 8912896,
            max_h_size: 8192,
            max_v_size: 4352,
            max_header_rate: 300,
            max_tile_rate: 0,
            max_tiles: 64,
            max_tile_cols: 8,
            max_display_rate: 267386880,
            max_decode_rate: 273715200,
            main_mbps: 30.0f64,
            high_mbps: 100.0f64,
            main_cr: 6.0f64,
            high_cr: 4.0f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_5_1 as i32 as AV1_LEVEL,
            max_picture_size: 8912896,
            max_h_size: 8192,
            max_v_size: 4352,
            max_header_rate: 300,
            max_tile_rate: 0,
            max_tiles: 64,
            max_tile_cols: 8,
            max_display_rate: 534773760,
            max_decode_rate: 547430400,
            main_mbps: 40.0f64,
            high_mbps: 160.0f64,
            main_cr: 8.0f64,
            high_cr: 4.0f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_5_2 as i32 as AV1_LEVEL,
            max_picture_size: 8912896,
            max_h_size: 8192,
            max_v_size: 4352,
            max_header_rate: 300,
            max_tile_rate: 0,
            max_tiles: 64,
            max_tile_cols: 8,
            max_display_rate: 1069547520,
            max_decode_rate: 1094860800,
            main_mbps: 60.0f64,
            high_mbps: 240.0f64,
            main_cr: 8.0f64,
            high_cr: 4.0f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_5_3 as i32 as AV1_LEVEL,
            max_picture_size: 8912896,
            max_h_size: 8192,
            max_v_size: 4352,
            max_header_rate: 300,
            max_tile_rate: 0,
            max_tiles: 64,
            max_tile_cols: 8,
            max_display_rate: 1069547520,
            max_decode_rate: 1176502272,
            main_mbps: 60.0f64,
            high_mbps: 240.0f64,
            main_cr: 8.0f64,
            high_cr: 4.0f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_6_0 as i32 as AV1_LEVEL,
            max_picture_size: 35651584,
            max_h_size: 16384,
            max_v_size: 8704,
            max_header_rate: 300,
            max_tile_rate: 0,
            max_tiles: 128,
            max_tile_cols: 16,
            max_display_rate: 1069547520,
            max_decode_rate: 1176502272,
            main_mbps: 60.0f64,
            high_mbps: 240.0f64,
            main_cr: 8.0f64,
            high_cr: 4.0f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_6_1 as i32 as AV1_LEVEL,
            max_picture_size: 35651584,
            max_h_size: 16384,
            max_v_size: 8704,
            max_header_rate: 300,
            max_tile_rate: 0,
            max_tiles: 128,
            max_tile_cols: 16,
            max_display_rate: 2139095040,
            max_decode_rate: 2189721600,
            main_mbps: 100.0f64,
            high_mbps: 480.0f64,
            main_cr: 8.0f64,
            high_cr: 4.0f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_6_2 as i32 as AV1_LEVEL,
            max_picture_size: 35651584,
            max_h_size: 16384,
            max_v_size: 8704,
            max_header_rate: 300,
            max_tile_rate: 0,
            max_tiles: 128,
            max_tile_cols: 16,
            max_display_rate: 4278190080,
            max_decode_rate: 4379443200,
            main_mbps: 160.0f64,
            high_mbps: 800.0f64,
            main_cr: 8.0f64,
            high_cr: 4.0f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_6_3 as i32 as AV1_LEVEL,
            max_picture_size: 35651584,
            max_h_size: 16384,
            max_v_size: 8704,
            max_header_rate: 300,
            max_tile_rate: 0,
            max_tiles: 128,
            max_tile_cols: 16,
            max_display_rate: 4278190080,
            max_decode_rate: 4706009088,
            main_mbps: 160.0f64,
            high_mbps: 800.0f64,
            main_cr: 8.0f64,
            high_cr: 4.0f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            max_picture_size: 0,
            max_h_size: 0,
            max_v_size: 0,
            max_header_rate: 0,
            max_tile_rate: 0,
            max_tiles: 0,
            max_tile_cols: 0,
            max_display_rate: 0,
            max_decode_rate: 0,
            main_mbps: 0 as f64,
            high_mbps: 0 as f64,
            main_cr: 0 as f64,
            high_cr: 0 as f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            max_picture_size: 0,
            max_h_size: 0,
            max_v_size: 0,
            max_header_rate: 0,
            max_tile_rate: 0,
            max_tiles: 0,
            max_tile_cols: 0,
            max_display_rate: 0,
            max_decode_rate: 0,
            main_mbps: 0 as f64,
            high_mbps: 0 as f64,
            main_cr: 0 as f64,
            high_cr: 0 as f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            max_picture_size: 0,
            max_h_size: 0,
            max_v_size: 0,
            max_header_rate: 0,
            max_tile_rate: 0,
            max_tiles: 0,
            max_tile_cols: 0,
            max_display_rate: 0,
            max_decode_rate: 0,
            main_mbps: 0 as f64,
            high_mbps: 0 as f64,
            main_cr: 0 as f64,
            high_cr: 0 as f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            max_picture_size: 0,
            max_h_size: 0,
            max_v_size: 0,
            max_header_rate: 0,
            max_tile_rate: 0,
            max_tiles: 0,
            max_tile_cols: 0,
            max_display_rate: 0,
            max_decode_rate: 0,
            main_mbps: 0 as f64,
            high_mbps: 0 as f64,
            main_cr: 0 as f64,
            high_cr: 0 as f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            max_picture_size: 0,
            max_h_size: 0,
            max_v_size: 0,
            max_header_rate: 0,
            max_tile_rate: 0,
            max_tiles: 0,
            max_tile_cols: 0,
            max_display_rate: 0,
            max_decode_rate: 0,
            main_mbps: 0 as f64,
            high_mbps: 0 as f64,
            main_cr: 0 as f64,
            high_cr: 0 as f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            max_picture_size: 0,
            max_h_size: 0,
            max_v_size: 0,
            max_header_rate: 0,
            max_tile_rate: 0,
            max_tiles: 0,
            max_tile_cols: 0,
            max_display_rate: 0,
            max_decode_rate: 0,
            main_mbps: 0 as f64,
            high_mbps: 0 as f64,
            main_cr: 0 as f64,
            high_cr: 0 as f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            max_picture_size: 0,
            max_h_size: 0,
            max_v_size: 0,
            max_header_rate: 0,
            max_tile_rate: 0,
            max_tiles: 0,
            max_tile_cols: 0,
            max_display_rate: 0,
            max_decode_rate: 0,
            main_mbps: 0 as f64,
            high_mbps: 0 as f64,
            main_cr: 0 as f64,
            high_cr: 0 as f64,
        };
        init
    },
    {
        let init = AV1LevelSpec {
            level: SEQ_LEVEL_MAX as i32 as AV1_LEVEL,
            max_picture_size: 0,
            max_h_size: 0,
            max_v_size: 0,
            max_header_rate: 0,
            max_tile_rate: 0,
            max_tiles: 0,
            max_tile_cols: 0,
            max_display_rate: 0,
            max_decode_rate: 0,
            main_mbps: 0 as f64,
            high_mbps: 0 as f64,
            main_cr: 0 as f64,
            high_cr: 0 as f64,
        };
        init
    },
];
static mut level_fail_messages: [*const core::ffi::c_char; 20] = [
    b"The picture size is too large.\0" as *const u8 as *const core::ffi::c_char,
    b"The picture width is too large.\0" as *const u8 as *const core::ffi::c_char,
    b"The picture height is too large.\0" as *const u8 as *const core::ffi::c_char,
    b"The picture width is too small.\0" as *const u8 as *const core::ffi::c_char,
    b"The picture height is too small.\0" as *const u8 as *const core::ffi::c_char,
    b"Too many tile columns are used.\0" as *const u8 as *const core::ffi::c_char,
    b"Too many tiles are used.\0" as *const u8 as *const core::ffi::c_char,
    b"The tile rate is too high.\0" as *const u8 as *const core::ffi::c_char,
    b"The tile size is too large.\0" as *const u8 as *const core::ffi::c_char,
    b"The superres tile width is too large.\0" as *const u8 as *const core::ffi::c_char,
    b"The cropped tile width is less than 8.\0" as *const u8 as *const core::ffi::c_char,
    b"The cropped tile height is less than 8.\0" as *const u8 as *const core::ffi::c_char,
    b"The tile width is invalid.\0" as *const u8 as *const core::ffi::c_char,
    b"The frame header rate is too high.\0" as *const u8 as *const core::ffi::c_char,
    b"The display luma sample rate is too high.\0" as *const u8 as *const core::ffi::c_char,
    b"The decoded luma sample rate is too high.\0" as *const u8 as *const core::ffi::c_char,
    b"The compression ratio is too small.\0" as *const u8 as *const core::ffi::c_char,
    b"The product of max tile size and header rate is too high.\0" as *const u8
        as *const core::ffi::c_char,
    b"The bitrate is too high.\0" as *const u8 as *const core::ffi::c_char,
    b"The decoder model fails.\0" as *const u8 as *const core::ffi::c_char,
];
unsafe extern "C-unwind" fn get_max_bitrate(
    level_spec: *const AV1LevelSpec,
    mut tier: i32,
    profile: BITSTREAM_PROFILE,
) -> f64 {
    if ((*level_spec).level as i32) < SEQ_LEVEL_4_0 as i32 {
        tier = 0;
    }
    let bitrate_basis: f64 = (if tier != 0 {
        (*level_spec).high_mbps
    } else {
        (*level_spec).main_mbps
    }) * 1e6f64;
    let bitrate_profile_factor: f64 = if profile as i32 == PROFILE_0 as i32 {
        1.0f64
    } else if profile as i32 == PROFILE_1 as i32 {
        2.0f64
    } else {
        3.0f64
    };
    return bitrate_basis * bitrate_profile_factor;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_max_bitrate_for_level"
)]
pub unsafe extern "C-unwind" fn av1_get_max_bitrate_for_level(
    level_index: AV1_LEVEL,
    tier: i32,
    profile: BITSTREAM_PROFILE,
) -> f64 {
    if cfg!(debug_assertions) as i32 != 0 && is_valid_seq_level_idx(level_index) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"is_valid_seq_level_idx(level_index)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/level.c\0" as *const u8 as *const core::ffi::c_char,
            397 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"av1_get_max_bitrate_for_level\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return get_max_bitrate(
        &*core::ptr::addr_of!(av1_level_defs)
            .cast::<AV1LevelSpec>()
            .offset(level_index as isize),
        tier,
        profile,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_max_tiles_for_level"
)]
pub unsafe extern "C-unwind" fn av1_get_max_tiles_for_level(
    level_index: AV1_LEVEL,
    max_tiles: *mut i32,
    max_tile_cols: *mut i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && is_valid_seq_level_idx(level_index) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"is_valid_seq_level_idx(level_index)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/level.c\0" as *const u8 as *const core::ffi::c_char,
            403 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"av1_get_max_tiles_for_level\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let level_spec: *const AV1LevelSpec = &*core::ptr::addr_of!(av1_level_defs)
        .cast::<AV1LevelSpec>()
        .offset(level_index as isize)
        as *const AV1LevelSpec;
    *max_tiles = (*level_spec).max_tiles;
    *max_tile_cols = (*level_spec).max_tile_cols;
}
pub const INVALID_TIME: f64 = -1.0f64;
unsafe extern "C-unwind" fn release_buffer(decoder_model: *mut DECODER_MODEL, idx: i32) {
    if cfg!(debug_assertions) as i32 != 0 && !(idx >= 0 && idx < 10) {
        crate::platform::ferrisma_assert_fail(
            b"idx >= 0 && idx < BUFFER_POOL_MAX_SIZE\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/level.c\0" as *const u8 as *const core::ffi::c_char,
            415 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"release_buffer\0"))
                .as_ptr(),
        );
    } else {
    };
    let this_buffer: *mut FRAME_BUFFER = &raw mut *((*decoder_model).frame_buffer_pool)
        .as_mut_ptr()
        .offset(idx as isize) as *mut FRAME_BUFFER;
    (*this_buffer).decoder_ref_count = 0;
    (*this_buffer).player_ref_count = 0;
    (*this_buffer).display_index = -1;
    (*this_buffer).presentation_time = INVALID_TIME;
}
unsafe extern "C-unwind" fn initialize_buffer_pool(decoder_model: *mut DECODER_MODEL) {
    let mut i: i32 = 0;
    while i < BUFFER_POOL_MAX_SIZE {
        release_buffer(decoder_model, i);
        i += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < REF_FRAMES as i32 {
        (*decoder_model).vbi[i_0 as usize] = -1;
        i_0 += 1;
    }
}
unsafe extern "C-unwind" fn get_free_buffer(decoder_model: *mut DECODER_MODEL) -> i32 {
    let mut i: i32 = 0;
    while i < BUFFER_POOL_MAX_SIZE {
        let this_buffer: *const FRAME_BUFFER = &raw mut *((*decoder_model).frame_buffer_pool)
            .as_mut_ptr()
            .offset(i as isize) as *mut FRAME_BUFFER;
        if (*this_buffer).decoder_ref_count == 0 && (*this_buffer).player_ref_count == 0 {
            return i;
        }
        i += 1;
    }
    return -1;
}
unsafe extern "C-unwind" fn update_ref_buffers(
    decoder_model: *mut DECODER_MODEL,
    idx: i32,
    refresh_frame_flags: i32,
) {
    let this_buffer: *mut FRAME_BUFFER = &raw mut *((*decoder_model).frame_buffer_pool)
        .as_mut_ptr()
        .offset(idx as isize) as *mut FRAME_BUFFER;
    let mut i: i32 = 0;
    while i < REF_FRAMES as i32 {
        if refresh_frame_flags & 1 << i != 0 {
            let pre_idx: i32 = (*decoder_model).vbi[i as usize];
            if pre_idx != -1 {
                (*decoder_model).frame_buffer_pool[pre_idx as usize].decoder_ref_count -= 1;
            }
            (*decoder_model).vbi[i as usize] = idx;
            (*this_buffer).decoder_ref_count += 1;
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn time_to_decode_frame(
    cm: *const AV1_COMMON,
    max_decode_rate: i64,
) -> f64 {
    if (*cm).show_existing_frame != 0 {
        return 0.0f64;
    }
    let frame_type: FRAME_TYPE = (*cm).current_frame.frame_type;
    let mut luma_samples: i32 = 0;
    if frame_type as i32 == KEY_FRAME as i32 || frame_type as i32 == INTRA_ONLY_FRAME as i32 {
        luma_samples = (*cm).superres_upscaled_width * (*cm).height;
    } else {
        let spatial_layer_dimensions_present_flag: i32 = 0;
        if spatial_layer_dimensions_present_flag != 0 {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Spatial layer dimensions not supported yet.\"\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/level.c\0" as *const u8 as *const core::ffi::c_char,
                    470 as u32,
                    (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                        *b"time_to_decode_frame\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        } else {
            let seq_params: *const SequenceHeader = (*cm).seq_params;
            let max_frame_width: i32 = (*seq_params).max_frame_width;
            let max_frame_height: i32 = (*seq_params).max_frame_height;
            luma_samples = max_frame_width * max_frame_height;
        }
    }
    return luma_samples as f64 / max_decode_rate as f64;
}
unsafe extern "C-unwind" fn release_processed_frames(
    decoder_model: *mut DECODER_MODEL,
    removal_time: f64,
) {
    let mut i: i32 = 0;
    while i < BUFFER_POOL_MAX_SIZE {
        let this_buffer: *mut FRAME_BUFFER = &raw mut *((*decoder_model).frame_buffer_pool)
            .as_mut_ptr()
            .offset(i as isize) as *mut FRAME_BUFFER;
        if (*this_buffer).player_ref_count > 0 {
            if (*this_buffer).presentation_time >= 0.0f64
                && (*this_buffer).presentation_time <= removal_time
            {
                (*this_buffer).player_ref_count = 0;
                if (*this_buffer).decoder_ref_count == 0 {
                    release_buffer(decoder_model, i);
                }
            }
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn frames_in_buffer_pool(decoder_model: *const DECODER_MODEL) -> i32 {
    let mut frames_in_pool: i32 = 0;
    let mut i: i32 = 0;
    while i < BUFFER_POOL_MAX_SIZE {
        let this_buffer: *const FRAME_BUFFER = &*((*decoder_model).frame_buffer_pool)
            .as_ptr()
            .offset(i as isize)
            as *const FRAME_BUFFER;
        if (*this_buffer).decoder_ref_count > 0 || (*this_buffer).player_ref_count > 0 {
            frames_in_pool += 1;
        }
        i += 1;
    }
    return frames_in_pool;
}
unsafe extern "C-unwind" fn get_presentation_time(
    decoder_model: *const DECODER_MODEL,
    display_index: i32,
) -> f64 {
    if (*decoder_model).mode as i32 == SCHEDULE_MODE as i32 {
        if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"SCHEDULE_MODE NOT SUPPORTED\"\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/level.c\0" as *const u8 as *const core::ffi::c_char,
                516 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"get_presentation_time\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return INVALID_TIME;
    } else {
        let initial_presentation_delay: f64 = (*decoder_model).initial_presentation_delay;
        if initial_presentation_delay < 0.0f64 {
            return INVALID_TIME;
        }
        return initial_presentation_delay
            + (display_index * (*decoder_model).num_ticks_per_picture) as f64
                * (*decoder_model).display_clock_tick;
    };
}
pub const MAX_TIME: f64 = 1e16f64;
unsafe extern "C-unwind" fn time_next_buffer_is_free(
    num_decoded_frame: i32,
    decoder_buffer_delay: i32,
    frame_buffer_pool: *const FRAME_BUFFER,
    current_time: f64,
) -> f64 {
    if num_decoded_frame == 0 {
        return decoder_buffer_delay as f64 / 90000.0f64;
    }
    let mut buf_free_time: f64 = MAX_TIME;
    let mut i: i32 = 0;
    while i < BUFFER_POOL_MAX_SIZE {
        let this_buffer: *const FRAME_BUFFER =
            &*frame_buffer_pool.offset(i as isize) as *const FRAME_BUFFER;
        if (*this_buffer).decoder_ref_count == 0 {
            if (*this_buffer).player_ref_count == 0 {
                return current_time;
            }
            let presentation_time: f64 = (*this_buffer).presentation_time;
            if presentation_time >= 0.0f64 && presentation_time < buf_free_time {
                buf_free_time = presentation_time;
            }
        }
        i += 1;
    }
    return if buf_free_time < MAX_TIME {
        buf_free_time
    } else {
        INVALID_TIME
    };
}
unsafe extern "C-unwind" fn get_removal_time(
    mode: i32,
    num_decoded_frame: i32,
    decoder_buffer_delay: i32,
    frame_buffer_pool: *const FRAME_BUFFER,
    current_time: f64,
) -> f64 {
    if mode == SCHEDULE_MODE as i32 {
        if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"SCHEDULE_MODE IS NOT SUPPORTED YET\"\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/level.c\0" as *const u8 as *const core::ffi::c_char,
                562 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"get_removal_time\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return INVALID_TIME;
    } else {
        return time_next_buffer_is_free(
            num_decoded_frame,
            decoder_buffer_delay,
            frame_buffer_pool,
            current_time,
        );
    };
}
unsafe extern "C-unwind" fn decoder_model_init(
    cpi: *const AV1_COMP,
    level: AV1_LEVEL,
    op_index: i32,
    decoder_model: *mut DECODER_MODEL,
) {
    (*decoder_model).status = DECODER_MODEL_OK as i32 as DECODER_MODEL_STATUS;
    (*decoder_model).level = level;
    let cm: *const AV1_COMMON = &(*cpi).common;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    (*decoder_model).bit_rate = get_max_bitrate(
        core::ptr::addr_of!(av1_level_defs)
            .cast::<AV1LevelSpec>()
            .offset(level as i32 as isize),
        (*seq_params).tier[op_index as usize] as i32,
        (*seq_params).profile,
    );
    (*decoder_model).mode = RESOURCE_MODE as i32 as DECODER_MODEL_MODE;
    (*decoder_model).encoder_buffer_delay = 20000;
    (*decoder_model).decoder_buffer_delay = 70000;
    (*decoder_model).is_low_delay_mode = 0 != 0;
    (*decoder_model).first_bit_arrival_time = 0.0f64;
    (*decoder_model).last_bit_arrival_time = 0.0f64;
    (*decoder_model).coded_bits = 0 as usize;
    (*decoder_model).removal_time = INVALID_TIME;
    (*decoder_model).presentation_time = INVALID_TIME;
    (*decoder_model).decode_samples = 0;
    (*decoder_model).display_samples = 0;
    (*decoder_model).max_decode_rate = 0.0f64;
    (*decoder_model).max_display_rate = 0.0f64;
    (*decoder_model).num_frame = -1;
    (*decoder_model).num_decoded_frame = -1;
    (*decoder_model).num_shown_frame = -1;
    (*decoder_model).current_time = 0.0f64;
    initialize_buffer_pool(decoder_model);
    let dfg_interval_queue: *mut DFG_INTERVAL_QUEUE = &raw mut (*decoder_model).dfg_interval_queue;
    (*dfg_interval_queue).total_interval = 0.0f64;
    (*dfg_interval_queue).head = 0;
    (*dfg_interval_queue).size = 0;
    if (*seq_params).timing_info_present != 0 {
        (*decoder_model).num_ticks_per_picture =
            (*seq_params).timing_info.num_ticks_per_picture as i32;
        (*decoder_model).display_clock_tick = ((*seq_params).timing_info.num_units_in_display_tick)
            .wrapping_div((*seq_params).timing_info.time_scale)
            as f64;
    } else {
        (*decoder_model).num_ticks_per_picture = 1;
        (*decoder_model).display_clock_tick = 1.0f64 / (*cpi).framerate;
    }
    (*decoder_model).initial_display_delay =
        (*seq_params).op_params[op_index as usize].initial_display_delay;
    (*decoder_model).initial_presentation_delay = INVALID_TIME;
    (*decoder_model).decode_rate = av1_level_defs[level as usize].max_decode_rate;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_decoder_model_try_smooth_buf"
)]
pub unsafe extern "C-unwind" fn av1_decoder_model_try_smooth_buf(
    cpi: *const AV1_COMP,
    coded_bits: usize,
    decoder_model: *const DECODER_MODEL,
) -> DECODER_MODEL_STATUS {
    let mut status: DECODER_MODEL_STATUS = DECODER_MODEL_OK as i32 as DECODER_MODEL_STATUS;
    if decoder_model.is_null() || (*decoder_model).status as i32 != DECODER_MODEL_OK as i32 {
        return status;
    }
    let cm: *const AV1_COMMON = &(*cpi).common;
    let show_existing_frame: i32 = (*cm).show_existing_frame;
    let cur_coded_bits: usize = ((*decoder_model).coded_bits).wrapping_add(coded_bits);
    let mut num_decoded_frame: i32 = (*decoder_model).num_decoded_frame;
    if show_existing_frame == 0 {
        num_decoded_frame += 1;
    }
    if show_existing_frame != 0 {
        return status;
    } else {
        let removal_time: f64 = get_removal_time(
            (*decoder_model).mode as i32,
            num_decoded_frame,
            (*decoder_model).decoder_buffer_delay,
            ((*decoder_model).frame_buffer_pool).as_ptr(),
            (*decoder_model).current_time,
        ) as f64;
        if removal_time < 0.0f64 {
            status = DECODE_FRAME_BUF_UNAVAILABLE as i32 as DECODER_MODEL_STATUS;
            return status;
        }
        let buffer_delay: f64 = ((*decoder_model).encoder_buffer_delay
            + (*decoder_model).decoder_buffer_delay) as f64
            / 90000.0f64;
        let latest_arrival_time: f64 = removal_time - buffer_delay;
        let first_bit_arrival_time: f64 =
            if (*decoder_model).last_bit_arrival_time > latest_arrival_time {
                (*decoder_model).last_bit_arrival_time
            } else {
                latest_arrival_time
            };
        let last_bit_arrival_time: f64 =
            first_bit_arrival_time + cur_coded_bits as f64 / (*decoder_model).bit_rate;
        if last_bit_arrival_time > removal_time && !(*decoder_model).is_low_delay_mode {
            status = SMOOTHING_BUFFER_UNDERFLOW as i32 as DECODER_MODEL_STATUS;
            return status;
        }
        let queue: *const DFG_INTERVAL_QUEUE = &(*decoder_model).dfg_interval_queue;
        if (*queue).size >= DFG_INTERVAL_QUEUE_SIZE {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/level.c\0" as *const u8 as *const core::ffi::c_char,
                    701 as u32,
                    (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                        *b"av1_decoder_model_try_smooth_buf\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
        let mut total_interval: f64 = (*queue).total_interval;
        let mut qhead: i32 = (*queue).head;
        let mut qsize: i32 = (*queue).size;
        while (*queue).buf[qhead as usize].removal_time <= last_bit_arrival_time && qsize > 0 {
            if (*queue).buf[qhead as usize].removal_time - first_bit_arrival_time + total_interval
                > 1.0f64
            {
                status = SMOOTHING_BUFFER_OVERFLOW as i32 as DECODER_MODEL_STATUS;
                return status;
            }
            total_interval -= (*queue).buf[qhead as usize].last_bit_arrival_time
                - (*queue).buf[qhead as usize].first_bit_arrival_time;
            qhead = (qhead + 1) % DFG_INTERVAL_QUEUE_SIZE;
            qsize -= 1;
        }
        total_interval += last_bit_arrival_time - first_bit_arrival_time;
        if total_interval > 1.0f64 {
            status = SMOOTHING_BUFFER_OVERFLOW as i32 as DECODER_MODEL_STATUS;
            return status;
        }
        return status;
    };
}
unsafe extern "C-unwind" fn decoder_model_process_frame(
    cpi: *const AV1_COMP,
    coded_bits: usize,
    decoder_model: *mut DECODER_MODEL,
) {
    if decoder_model.is_null() || (*decoder_model).status as i32 != DECODER_MODEL_OK as i32 {
        return;
    }
    let cm: *const AV1_COMMON = &(*cpi).common;
    let luma_pic_size: i32 = (*cm).superres_upscaled_width * (*cm).height;
    let show_existing_frame: i32 = (*cm).show_existing_frame;
    let show_frame: i32 = ((*cm).show_frame != 0 || show_existing_frame != 0) as i32;
    (*decoder_model).num_frame += 1;
    if show_existing_frame == 0 {
        (*decoder_model).num_decoded_frame += 1;
    }
    if show_frame != 0 {
        (*decoder_model).num_shown_frame += 1;
    }
    (*decoder_model).coded_bits = ((*decoder_model).coded_bits).wrapping_add(coded_bits);
    let mut display_idx: i32 = -1;
    if show_existing_frame != 0 {
        display_idx = (*decoder_model).vbi[(*cpi).existing_fb_idx_to_show as usize];
        if display_idx < 0 {
            (*decoder_model).status =
                DECODE_EXISTING_FRAME_BUF_EMPTY as i32 as DECODER_MODEL_STATUS;
            return;
        }
        if (*decoder_model).frame_buffer_pool[display_idx as usize].frame_type as i32
            == KEY_FRAME as i32
        {
            update_ref_buffers(decoder_model, display_idx, 0xff);
        }
    } else {
        let removal_time: f64 = get_removal_time(
            (*decoder_model).mode as i32,
            (*decoder_model).num_decoded_frame,
            (*decoder_model).decoder_buffer_delay,
            ((*decoder_model).frame_buffer_pool).as_mut_ptr(),
            (*decoder_model).current_time,
        ) as f64;
        if removal_time < 0.0f64 {
            (*decoder_model).status = DECODE_FRAME_BUF_UNAVAILABLE as i32 as DECODER_MODEL_STATUS;
            return;
        }
        let previous_decode_samples: i32 = (*decoder_model).decode_samples;
        let previous_removal_time: f64 = (*decoder_model).removal_time;
        if cfg!(debug_assertions) as i32 != 0 && !(previous_removal_time < removal_time) {
            crate::platform::ferrisma_assert_fail(
                b"previous_removal_time < removal_time\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/level.c\0" as *const u8 as *const core::ffi::c_char,
                769 as u32,
                (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                    *b"decoder_model_process_frame\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*decoder_model).removal_time = removal_time;
        (*decoder_model).decode_samples = luma_pic_size;
        let this_decode_rate: f64 =
            previous_decode_samples as f64 / (removal_time - previous_removal_time);
        (*decoder_model).max_decode_rate = if (*decoder_model).max_decode_rate > this_decode_rate {
            (*decoder_model).max_decode_rate
        } else {
            this_decode_rate
        };
        let buffer_delay: f64 = ((*decoder_model).encoder_buffer_delay
            + (*decoder_model).decoder_buffer_delay) as f64
            / 90000.0f64;
        let latest_arrival_time: f64 = removal_time - buffer_delay;
        (*decoder_model).first_bit_arrival_time =
            if (*decoder_model).last_bit_arrival_time > latest_arrival_time {
                (*decoder_model).last_bit_arrival_time
            } else {
                latest_arrival_time
            };
        (*decoder_model).last_bit_arrival_time = (*decoder_model).first_bit_arrival_time
            + (*decoder_model).coded_bits as f64 / (*decoder_model).bit_rate;
        if (*decoder_model).last_bit_arrival_time > removal_time
            && !(*decoder_model).is_low_delay_mode
        {
            (*decoder_model).status = SMOOTHING_BUFFER_UNDERFLOW as i32 as DECODER_MODEL_STATUS;
            return;
        }
        (*decoder_model).coded_bits = 0 as usize;
        let queue: *mut DFG_INTERVAL_QUEUE = &raw mut (*decoder_model).dfg_interval_queue;
        if (*queue).size >= DFG_INTERVAL_QUEUE_SIZE {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/level.c\0" as *const u8 as *const core::ffi::c_char,
                    801 as u32,
                    (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                        *b"decoder_model_process_frame\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
        let first_bit_arrival_time: f64 = (*decoder_model).first_bit_arrival_time;
        let last_bit_arrival_time: f64 = (*decoder_model).last_bit_arrival_time;
        while (*queue).buf[(*queue).head as usize].removal_time <= last_bit_arrival_time
            && (*queue).size > 0
        {
            if (*queue).buf[(*queue).head as usize].removal_time - first_bit_arrival_time
                + (*queue).total_interval
                > 1.0f64
            {
                (*decoder_model).status = SMOOTHING_BUFFER_OVERFLOW as i32 as DECODER_MODEL_STATUS;
                return;
            }
            (*queue).total_interval -= (*queue).buf[(*queue).head as usize].last_bit_arrival_time
                - (*queue).buf[(*queue).head as usize].first_bit_arrival_time;
            (*queue).head = ((*queue).head + 1) % DFG_INTERVAL_QUEUE_SIZE;
            (*queue).size -= 1;
        }
        let fresh0 = (*queue).size;
        (*queue).size = (*queue).size + 1;
        let queue_index: i32 = ((*queue).head + fresh0) % DFG_INTERVAL_QUEUE_SIZE;
        (*queue).buf[queue_index as usize].first_bit_arrival_time = first_bit_arrival_time;
        (*queue).buf[queue_index as usize].last_bit_arrival_time = last_bit_arrival_time;
        (*queue).buf[queue_index as usize].removal_time = removal_time;
        (*queue).total_interval += last_bit_arrival_time - first_bit_arrival_time;
        if (*queue).total_interval > 1.0f64 {
            (*decoder_model).status = SMOOTHING_BUFFER_OVERFLOW as i32 as DECODER_MODEL_STATUS;
            return;
        }
        release_processed_frames(decoder_model, removal_time);
        (*decoder_model).current_time =
            removal_time + time_to_decode_frame(cm, (*decoder_model).decode_rate);
        let cfbi: i32 = get_free_buffer(decoder_model) as i32;
        if cfbi < 0 {
            (*decoder_model).status = DECODE_FRAME_BUF_UNAVAILABLE as i32 as DECODER_MODEL_STATUS;
            return;
        }
        let current_frame: *const CurrentFrame = &(*cm).current_frame;
        (*decoder_model).frame_buffer_pool[cfbi as usize].frame_type =
            (*cm).current_frame.frame_type;
        display_idx = cfbi;
        update_ref_buffers(decoder_model, cfbi, (*current_frame).refresh_frame_flags);
        if (*decoder_model).initial_presentation_delay < 0.0f64 {
            if frames_in_buffer_pool(decoder_model) >= (*decoder_model).initial_display_delay - 1 {
                (*decoder_model).initial_presentation_delay = (*decoder_model).current_time;
                let mut i: i32 = 0;
                while i < BUFFER_POOL_MAX_SIZE {
                    let this_buffer: *mut FRAME_BUFFER =
                        &raw mut *((*decoder_model).frame_buffer_pool)
                            .as_mut_ptr()
                            .offset(i as isize) as *mut FRAME_BUFFER;
                    if !((*this_buffer).player_ref_count == 0) {
                        if cfg!(debug_assertions) as i32 != 0
                            && !((*this_buffer).display_index >= 0)
                        {
                            crate::platform::ferrisma_assert_fail(
                                b"this_buffer->display_index >= 0\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/level.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                858 as u32,
                                (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                                    *b"decoder_model_process_frame\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        (*this_buffer).presentation_time =
                            get_presentation_time(decoder_model, (*this_buffer).display_index);
                    }
                    i += 1;
                }
            }
        }
    }
    if show_frame != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !(display_idx >= 0 && display_idx < 10) {
            crate::platform::ferrisma_assert_fail(
                b"display_idx >= 0 && display_idx < BUFFER_POOL_MAX_SIZE\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/level.c\0" as *const u8 as *const core::ffi::c_char,
                868 as u32,
                (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                    *b"decoder_model_process_frame\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let this_buffer_0: *mut FRAME_BUFFER = &raw mut *((*decoder_model).frame_buffer_pool)
            .as_mut_ptr()
            .offset(display_idx as isize)
            as *mut FRAME_BUFFER;
        (*this_buffer_0).player_ref_count += 1;
        (*this_buffer_0).display_index = (*decoder_model).num_shown_frame;
        let presentation_time: f64 =
            get_presentation_time(decoder_model, (*this_buffer_0).display_index) as f64;
        (*this_buffer_0).presentation_time = presentation_time;
        if presentation_time >= 0.0f64 && (*decoder_model).current_time > presentation_time {
            (*decoder_model).status = DISPLAY_FRAME_LATE as i32 as DECODER_MODEL_STATUS;
            return;
        }
        let previous_display_samples: i32 = (*decoder_model).display_samples;
        let previous_presentation_time: f64 = (*decoder_model).presentation_time;
        (*decoder_model).display_samples = luma_pic_size;
        (*decoder_model).presentation_time = presentation_time;
        if presentation_time >= 0.0f64 && previous_presentation_time >= 0.0f64 {
            if cfg!(debug_assertions) as i32 != 0
                && !(previous_presentation_time < presentation_time)
            {
                crate::platform::ferrisma_assert_fail(
                    b"previous_presentation_time < presentation_time\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/level.c\0" as *const u8 as *const core::ffi::c_char,
                    887 as u32,
                    (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                        *b"decoder_model_process_frame\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let this_display_rate: f64 =
                previous_display_samples as f64 / (presentation_time - previous_presentation_time);
            (*decoder_model).max_display_rate =
                if (*decoder_model).max_display_rate > this_display_rate {
                    (*decoder_model).max_display_rate
                } else {
                    this_display_rate
                };
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_init_level_info")]
pub unsafe extern "C-unwind" fn av1_init_level_info(cpi: *mut AV1_COMP) {
    let mut op_index: i32 = 0;
    while op_index < MAX_NUM_OPERATING_POINTS {
        let this_level_info: *mut AV1LevelInfo =
            (*(*cpi).ppi).level_params.level_info[op_index as usize];
        if !this_level_info.is_null() {
            memset(
                this_level_info as *mut core::ffi::c_void,
                0,
                ::core::mem::size_of::<AV1LevelInfo>() as usize,
            );
            let level_spec: *mut AV1LevelSpec = &raw mut (*this_level_info).level_spec;
            (*level_spec).level = SEQ_LEVEL_MAX as i32 as AV1_LEVEL;
            let level_stats: *mut AV1LevelStats = &raw mut (*this_level_info).level_stats;
            (*level_stats).min_cropped_tile_width = i32::MAX;
            (*level_stats).min_cropped_tile_height = i32::MAX;
            (*level_stats).min_frame_width = i32::MAX;
            (*level_stats).min_frame_height = i32::MAX;
            (*level_stats).tile_width_is_valid = 1;
            (*level_stats).min_cr = 1e8f64;
            let frame_window_buffer: *mut FrameWindowBuffer =
                &raw mut (*this_level_info).frame_window_buffer;
            (*frame_window_buffer).num = 0;
            (*frame_window_buffer).start = 0;
            let cm: *const AV1_COMMON = &raw mut (*cpi).common;
            let upscaled_width: i32 = (*cm).superres_upscaled_width;
            let height: i32 = (*cm).height;
            let pic_size: i32 = upscaled_width * height;
            let mut level: AV1_LEVEL = SEQ_LEVEL_2_0 as i32 as AV1_LEVEL;
            while (level as i32) < SEQ_LEVELS as i32 {
                let this_model: *mut DECODER_MODEL = &raw mut *((*this_level_info).decoder_models)
                    .as_mut_ptr()
                    .offset(level as isize)
                    as *mut DECODER_MODEL;
                let spec: *const AV1LevelSpec = &*core::ptr::addr_of!(av1_level_defs)
                    .cast::<AV1LevelSpec>()
                    .offset(level as isize)
                    as *const AV1LevelSpec;
                if upscaled_width > (*spec).max_h_size
                    || height > (*spec).max_v_size
                    || pic_size > (*spec).max_picture_size
                {
                    (*this_model).status = DECODER_MODEL_DISABLED as i32 as DECODER_MODEL_STATUS;
                } else {
                    decoder_model_init(cpi, level, op_index, this_model);
                }
                level = level.wrapping_add(1);
            }
        }
        op_index += 1;
    }
}
unsafe extern "C-unwind" fn get_min_cr(
    level_spec: *const AV1LevelSpec,
    mut tier: i32,
    is_still_picture: i32,
    decoded_sample_rate: i64,
) -> f64 {
    if is_still_picture != 0 {
        return 0.8f64;
    }
    if ((*level_spec).level as i32) < SEQ_LEVEL_4_0 as i32 {
        tier = 0;
    }
    let min_cr_basis: f64 = if tier != 0 {
        (*level_spec).high_cr
    } else {
        (*level_spec).main_cr
    };
    let speed_adj: f64 = decoded_sample_rate as f64 / (*level_spec).max_display_rate as f64;
    return if min_cr_basis * speed_adj > 0.8f64 {
        min_cr_basis * speed_adj
    } else {
        0.8f64
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_min_cr_for_level"
)]
pub unsafe extern "C-unwind" fn av1_get_min_cr_for_level(
    level_index: AV1_LEVEL,
    tier: i32,
    is_still_picture: i32,
) -> f64 {
    if cfg!(debug_assertions) as i32 != 0 && is_valid_seq_level_idx(level_index) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"is_valid_seq_level_idx(level_index)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/level.c\0" as *const u8 as *const core::ffi::c_char,
            949 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_min_cr_for_level\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let level_spec: *const AV1LevelSpec = &*core::ptr::addr_of!(av1_level_defs)
        .cast::<AV1LevelSpec>()
        .offset(level_index as isize)
        as *const AV1LevelSpec;
    return get_min_cr(
        level_spec,
        tier,
        is_still_picture,
        (*level_spec).max_decode_rate,
    );
}
unsafe extern "C-unwind" fn get_temporal_parallel_params(
    scalability_mode_idc: i32,
    temporal_parallel_num: *mut i32,
    temporal_parallel_denom: *mut i32,
) {
    if scalability_mode_idc < 0 {
        *temporal_parallel_num = 1;
        *temporal_parallel_denom = 1;
        return;
    }
}
pub const MIN_CROPPED_TILE_WIDTH: i32 = 8;
pub const MIN_CROPPED_TILE_HEIGHT: i32 = 8;
pub const MIN_FRAME_WIDTH: i32 = 16;
pub const MIN_FRAME_HEIGHT: i32 = 16;
pub const MAX_TILE_SIZE_HEADER_RATE_PRODUCT: i32 = 588251136;
unsafe extern "C-unwind" fn check_level_constraints(
    level_info: *const AV1LevelInfo,
    level: AV1_LEVEL,
    tier: i32,
    is_still_picture: i32,
    profile: BITSTREAM_PROFILE,
    check_bitrate: i32,
) -> TARGET_LEVEL_FAIL_ID {
    let decoder_model: *const DECODER_MODEL = &*((*level_info).decoder_models)
        .as_ptr()
        .offset(level as isize)
        as *const DECODER_MODEL;
    let decoder_model_status: DECODER_MODEL_STATUS = (*decoder_model).status;
    if decoder_model_status as i32 != DECODER_MODEL_OK as i32
        && decoder_model_status as i32 != DECODER_MODEL_DISABLED as i32
    {
        return DECODER_MODEL_FAIL;
    }
    let level_spec: *const AV1LevelSpec = &(*level_info).level_spec;
    let target_level_spec: *const AV1LevelSpec = &*core::ptr::addr_of!(av1_level_defs)
        .cast::<AV1LevelSpec>()
        .offset(level as isize)
        as *const AV1LevelSpec;
    let level_stats: *const AV1LevelStats = &(*level_info).level_stats;
    let mut fail_id: TARGET_LEVEL_FAIL_ID = TARGET_LEVEL_OK;
    let current_block_22: u64;
    if (*level_spec).max_picture_size > (*target_level_spec).max_picture_size {
        fail_id = LUMA_PIC_SIZE_TOO_LARGE;
    } else if (*level_spec).max_h_size > (*target_level_spec).max_h_size {
        fail_id = LUMA_PIC_H_SIZE_TOO_LARGE;
    } else if (*level_spec).max_v_size > (*target_level_spec).max_v_size {
        fail_id = LUMA_PIC_V_SIZE_TOO_LARGE;
    } else if (*level_spec).max_tile_cols > (*target_level_spec).max_tile_cols {
        fail_id = TOO_MANY_TILE_COLUMNS;
    } else if (*level_spec).max_tiles > (*target_level_spec).max_tiles {
        fail_id = TOO_MANY_TILES;
    } else if (*level_spec).max_header_rate > (*target_level_spec).max_header_rate {
        fail_id = FRAME_HEADER_RATE_TOO_HIGH;
    } else if (*decoder_model).max_display_rate > (*target_level_spec).max_display_rate as f64 {
        fail_id = DISPLAY_RATE_TOO_HIGH;
    } else if (*level_spec).max_decode_rate > (*target_level_spec).max_decode_rate {
        fail_id = DECODE_RATE_TOO_HIGH;
    } else if (*level_spec).max_tile_rate > (*target_level_spec).max_tiles * 120 {
        fail_id = TILE_RATE_TOO_HIGH;
    } else if (*level_stats).max_tile_size > MAX_TILE_AREA {
        fail_id = TILE_TOO_LARGE;
    } else if (*level_stats).max_superres_tile_width > MAX_TILE_WIDTH {
        fail_id = SUPERRES_TILE_WIDTH_TOO_LARGE;
    } else if (*level_stats).min_cropped_tile_width < MIN_CROPPED_TILE_WIDTH {
        fail_id = CROPPED_TILE_WIDTH_TOO_SMALL;
    } else if (*level_stats).min_cropped_tile_height < MIN_CROPPED_TILE_HEIGHT {
        fail_id = CROPPED_TILE_HEIGHT_TOO_SMALL;
    } else if (*level_stats).min_frame_width < MIN_FRAME_WIDTH {
        fail_id = LUMA_PIC_H_SIZE_TOO_SMALL;
    } else if (*level_stats).min_frame_height < MIN_FRAME_HEIGHT {
        fail_id = LUMA_PIC_V_SIZE_TOO_SMALL;
    } else if (*level_stats).tile_width_is_valid == 0 {
        fail_id = TILE_WIDTH_INVALID;
    } else {
        let min_cr: f64 = get_min_cr(
            target_level_spec,
            tier,
            is_still_picture,
            (*level_spec).max_decode_rate,
        ) as f64;
        if (*level_stats).min_cr < min_cr {
            fail_id = CR_TOO_SMALL;
        } else {
            if check_bitrate != 0 {
                let bitrate_limit: f64 = get_max_bitrate(target_level_spec, tier, profile) as f64;
                let avg_bitrate: f64 = (*level_stats).total_compressed_size * 8.0f64
                    / (*level_stats).total_time_encoded;
                if avg_bitrate > bitrate_limit {
                    fail_id = BITRATE_TOO_HIGH;
                    current_block_22 = 0;
                } else {
                    current_block_22 = 1;
                }
            } else {
                current_block_22 = 1;
            }
            match current_block_22 {
                0 => {}
                _ => {
                    if (*target_level_spec).level as i32 > SEQ_LEVEL_5_1 as i32 {
                        let mut temporal_parallel_num: i32 = 0;
                        let mut temporal_parallel_denom: i32 = 0;
                        let scalability_mode_idc: i32 = -1;
                        get_temporal_parallel_params(
                            scalability_mode_idc,
                            &raw mut temporal_parallel_num,
                            &raw mut temporal_parallel_denom,
                        );
                        let val: i32 = (*level_stats).max_tile_size
                            * (*level_spec).max_header_rate
                            * temporal_parallel_denom
                            / temporal_parallel_num;
                        if val > MAX_TILE_SIZE_HEADER_RATE_PRODUCT {
                            fail_id = TILE_SIZE_HEADER_RATE_TOO_HIGH;
                        }
                    }
                }
            }
        }
    }
    return fail_id;
}
unsafe extern "C-unwind" fn get_tile_stats(
    cm: *const AV1_COMMON,
    tile_data: *const TileDataEnc,
    max_tile_size: *mut i32,
    max_superres_tile_width: *mut i32,
    min_cropped_tile_width: *mut i32,
    min_cropped_tile_height: *mut i32,
    tile_width_valid: *mut i32,
) {
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    let superres_scale_denominator: i32 = (*cm).superres_scale_denominator as i32;
    *max_tile_size = 0;
    *max_superres_tile_width = 0;
    *min_cropped_tile_width = i32::MAX;
    *min_cropped_tile_height = i32::MAX;
    *tile_width_valid = 1;
    let mut tile_row: i32 = 0;
    while tile_row < tile_rows {
        let mut tile_col: i32 = 0;
        while tile_col < tile_cols {
            let tile_info: *const TileInfo =
                &(*tile_data.offset((tile_row * (*cm).tiles.cols + tile_col) as isize)).tile_info;
            let tile_width: i32 = ((*tile_info).mi_col_end - (*tile_info).mi_col_start) * MI_SIZE;
            let tile_height: i32 = ((*tile_info).mi_row_end - (*tile_info).mi_row_start) * MI_SIZE;
            let tile_size: i32 = tile_width * tile_height;
            *max_tile_size = if *max_tile_size > tile_size {
                *max_tile_size
            } else {
                tile_size
            };
            let supperres_tile_width: i32 =
                tile_width * superres_scale_denominator / SCALE_NUMERATOR;
            *max_superres_tile_width = if *max_superres_tile_width > supperres_tile_width {
                *max_superres_tile_width
            } else {
                supperres_tile_width
            };
            let cropped_tile_width: i32 = (*cm).width - (*tile_info).mi_col_start * MI_SIZE;
            let cropped_tile_height: i32 = (*cm).height - (*tile_info).mi_row_start * MI_SIZE;
            *min_cropped_tile_width = if *min_cropped_tile_width < cropped_tile_width {
                *min_cropped_tile_width
            } else {
                cropped_tile_width
            };
            *min_cropped_tile_height = if *min_cropped_tile_height < cropped_tile_height {
                *min_cropped_tile_height
            } else {
                cropped_tile_height
            };
            let is_right_most_tile: i32 =
                ((*tile_info).mi_col_end == (*cm).mi_params.mi_cols) as i32;
            if is_right_most_tile == 0 {
                if av1_superres_scaled(cm) != 0 {
                    *tile_width_valid &= (tile_width >= 128) as i32;
                } else {
                    *tile_width_valid &= (tile_width >= 64) as i32;
                }
            }
            tile_col += 1;
        }
        tile_row += 1;
    }
}
unsafe extern "C-unwind" fn store_frame_record(
    ts_start: i64,
    ts_end: i64,
    encoded_size: usize,
    pic_size: i32,
    frame_header_count: i32,
    tiles: i32,
    show_frame: i32,
    show_existing_frame: i32,
    buffer: *mut FrameWindowBuffer,
) -> i32 {
    if (*buffer).num < FRAME_WINDOW_SIZE {
        (*buffer).num += 1;
    } else {
        (*buffer).start = ((*buffer).start + 1) % FRAME_WINDOW_SIZE;
    }
    let new_idx: i32 = ((*buffer).start + (*buffer).num - 1) % FRAME_WINDOW_SIZE;
    let record: *mut FrameRecord =
        &raw mut *((*buffer).buf).as_mut_ptr().offset(new_idx as isize) as *mut FrameRecord;
    (*record).ts_start = ts_start;
    (*record).ts_end = ts_end;
    (*record).encoded_size_in_bytes = encoded_size;
    (*record).pic_size = pic_size;
    (*record).frame_header_count = frame_header_count;
    (*record).tiles = tiles;
    (*record).show_frame = show_frame;
    (*record).show_existing_frame = show_existing_frame;
    return new_idx;
}
unsafe extern "C-unwind" fn count_frames(buffer: *const FrameWindowBuffer, duration: i64) -> i32 {
    let current_idx: i32 = ((*buffer).start + (*buffer).num - 1) % FRAME_WINDOW_SIZE;
    if cfg!(debug_assertions) as i32 != 0 && (*buffer).buf[current_idx as usize].show_frame == 0 {
        crate::platform::ferrisma_assert_fail(
            b"buffer->buf[current_idx].show_frame\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/level.c\0" as *const u8 as *const core::ffi::c_char,
            1197 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"count_frames\0"))
                .as_ptr(),
        );
    } else {
    };
    let current_time: i64 = (*buffer).buf[current_idx as usize].ts_end;
    let time_limit: i64 = if current_time - duration > 0 as i64 {
        current_time - duration
    } else {
        0 as i64
    };
    let mut num_frames: i32 = 1;
    let mut index: i32 = current_idx - 1;
    let mut i: i32 = (*buffer).num - 2;
    while i >= 0 {
        if index < 0 {
            index = FRAME_WINDOW_SIZE - 1;
        }
        let record: *const FrameRecord =
            &*((*buffer).buf).as_ptr().offset(index as isize) as *const FrameRecord;
        if !((*record).show_frame == 0) {
            let ts_start: i64 = (*record).ts_start;
            if ts_start < time_limit {
                break;
            }
        }
        i -= 1;
        index -= 1;
        num_frames += 1;
    }
    return num_frames;
}
unsafe extern "C-unwind" fn scan_past_frames(
    buffer: *const FrameWindowBuffer,
    num_frames_to_scan: i32,
    level_spec: *mut AV1LevelSpec,
    level_stats: *mut AV1LevelStats,
) {
    let num_frames_in_buffer: i32 = (*buffer).num;
    let mut index: i32 = ((*buffer).start + num_frames_in_buffer - 1) % FRAME_WINDOW_SIZE;
    let mut frame_headers: i32 = 0;
    let mut tiles: i32 = 0;
    let mut display_samples: i64 = 0 as i64;
    let mut decoded_samples: i64 = 0 as i64;
    let mut encoded_size_in_bytes: usize = 0 as usize;
    let mut i: i32 = 0;
    while i
        < (if num_frames_in_buffer < num_frames_to_scan {
            num_frames_in_buffer
        } else {
            num_frames_to_scan
        })
    {
        let record: *const FrameRecord =
            &*((*buffer).buf).as_ptr().offset(index as isize) as *const FrameRecord;
        if (*record).show_existing_frame == 0 {
            frame_headers += (*record).frame_header_count;
            decoded_samples += (*record).pic_size as i64;
        }
        if (*record).show_frame != 0 {
            display_samples += (*record).pic_size as i64;
        }
        tiles += (*record).tiles;
        encoded_size_in_bytes = encoded_size_in_bytes.wrapping_add((*record).encoded_size_in_bytes);
        index -= 1;
        if index < 0 {
            index = FRAME_WINDOW_SIZE - 1;
        }
        i += 1;
    }
    (*level_spec).max_header_rate = if (*level_spec).max_header_rate > frame_headers {
        (*level_spec).max_header_rate
    } else {
        frame_headers
    };
    (*level_spec).max_display_rate = if (*level_spec).max_display_rate > display_samples {
        (*level_spec).max_display_rate
    } else {
        display_samples
    };
    (*level_spec).max_decode_rate = if (*level_spec).max_decode_rate > decoded_samples {
        (*level_spec).max_decode_rate
    } else {
        decoded_samples
    };
    (*level_spec).max_tile_rate = if (*level_spec).max_tile_rate > tiles {
        (*level_spec).max_tile_rate
    } else {
        tiles
    };
    (*level_stats).max_bitrate = if (*level_stats).max_bitrate
        > (if encoded_size_in_bytes.wrapping_mul(8 as usize) < 2147483647 as usize {
            encoded_size_in_bytes.wrapping_mul(8 as usize)
        } else {
            2147483647 as usize
        }) as i32
    {
        (*level_stats).max_bitrate
    } else {
        (if encoded_size_in_bytes.wrapping_mul(8 as usize) < 2147483647 as usize {
            encoded_size_in_bytes.wrapping_mul(8 as usize)
        } else {
            2147483647 as usize
        }) as i32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_update_level_info")]
pub unsafe extern "C-unwind" fn av1_update_level_info(
    cpi: *mut AV1_COMP,
    size: usize,
    ts_start: i64,
    ts_end: i64,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let level_params: *const AV1LevelParams = &raw mut (*(*cpi).ppi).level_params;
    let upscaled_width: i32 = (*cm).superres_upscaled_width;
    let width: i32 = (*cm).width;
    let height: i32 = (*cm).height;
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    let tiles: i32 = tile_cols * tile_rows;
    let luma_pic_size: i32 = upscaled_width * height;
    let frame_header_count: i32 = (*cpi).frame_header_count;
    let show_frame: i32 = (*cm).show_frame;
    let show_existing_frame: i32 = (*cm).show_existing_frame;
    let mut max_tile_size: i32 = 0;
    let mut min_cropped_tile_width: i32 = 0;
    let mut min_cropped_tile_height: i32 = 0;
    let mut max_superres_tile_width: i32 = 0;
    let mut tile_width_is_valid: i32 = 0;
    get_tile_stats(
        cm,
        (*cpi).tile_data,
        &raw mut max_tile_size,
        &raw mut max_superres_tile_width,
        &raw mut min_cropped_tile_width,
        &raw mut min_cropped_tile_height,
        &raw mut tile_width_is_valid,
    );
    let compression_ratio: f64 = av1_get_compression_ratio(cm, size) as f64;
    let temporal_layer_id: i32 = (*cm).temporal_layer_id;
    let spatial_layer_id: i32 = (*cm).spatial_layer_id;
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let profile: BITSTREAM_PROFILE = (*seq_params).profile;
    let is_still_picture: i32 = (*seq_params).still_picture as i32;
    let mut i: i32 = 0;
    while i < (*seq_params).operating_points_cnt_minus_1 + 1 {
        if !(is_in_operating_point(
            (*seq_params).operating_point_idc[i as usize],
            temporal_layer_id,
            spatial_layer_id,
        ) == 0
            || (*level_params).keep_level_stats >> i & 1 as u32 == 0)
        {
            let level_info: *mut AV1LevelInfo = (*level_params).level_info[i as usize];
            if cfg!(debug_assertions) as i32 != 0 && level_info.is_null() {
                crate::platform::ferrisma_assert_fail(
                    b"level_info != NULL\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/level.c\0" as *const u8 as *const core::ffi::c_char,
                    1297 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"av1_update_level_info\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let level_stats: *mut AV1LevelStats = &raw mut (*level_info).level_stats;
            (*level_stats).max_tile_size = if (*level_stats).max_tile_size > max_tile_size {
                (*level_stats).max_tile_size
            } else {
                max_tile_size
            };
            (*level_stats).max_superres_tile_width =
                if (*level_stats).max_superres_tile_width > max_superres_tile_width {
                    (*level_stats).max_superres_tile_width
                } else {
                    max_superres_tile_width
                };
            (*level_stats).min_cropped_tile_width =
                if (*level_stats).min_cropped_tile_width < min_cropped_tile_width {
                    (*level_stats).min_cropped_tile_width
                } else {
                    min_cropped_tile_width
                };
            (*level_stats).min_cropped_tile_height =
                if (*level_stats).min_cropped_tile_height < min_cropped_tile_height {
                    (*level_stats).min_cropped_tile_height
                } else {
                    min_cropped_tile_height
                };
            (*level_stats).tile_width_is_valid &= tile_width_is_valid;
            (*level_stats).min_frame_width = if (*level_stats).min_frame_width < width {
                (*level_stats).min_frame_width
            } else {
                width
            };
            (*level_stats).min_frame_height = if (*level_stats).min_frame_height < height {
                (*level_stats).min_frame_height
            } else {
                height
            };
            (*level_stats).min_cr = if (*level_stats).min_cr < compression_ratio {
                (*level_stats).min_cr
            } else {
                compression_ratio
            };
            (*level_stats).total_compressed_size += size as f64;
            let level_spec: *mut AV1LevelSpec = &raw mut (*level_info).level_spec;
            (*level_spec).max_picture_size = if (*level_spec).max_picture_size > luma_pic_size {
                (*level_spec).max_picture_size
            } else {
                luma_pic_size
            };
            (*level_spec).max_h_size = if (*level_spec).max_h_size > (*cm).superres_upscaled_width {
                (*level_spec).max_h_size
            } else {
                (*cm).superres_upscaled_width
            };
            (*level_spec).max_v_size = if (*level_spec).max_v_size > height {
                (*level_spec).max_v_size
            } else {
                height
            };
            (*level_spec).max_tile_cols = if (*level_spec).max_tile_cols > tile_cols {
                (*level_spec).max_tile_cols
            } else {
                tile_cols
            };
            (*level_spec).max_tiles = if (*level_spec).max_tiles > tiles {
                (*level_spec).max_tiles
            } else {
                tiles
            };
            let buffer: *mut FrameWindowBuffer = &raw mut (*level_info).frame_window_buffer;
            store_frame_record(
                ts_start,
                ts_end,
                size,
                luma_pic_size,
                frame_header_count,
                tiles,
                show_frame,
                show_existing_frame,
                buffer,
            );
            if show_frame != 0 {
                let encoded_frames_in_last_second: i32 = if show_frame != 0 {
                    count_frames(buffer, TICKS_PER_SEC as i64) as i32
                } else {
                    0
                };
                scan_past_frames(
                    buffer,
                    encoded_frames_in_last_second,
                    level_spec,
                    level_stats,
                );
                (*level_stats).total_time_encoded +=
                    ((*cpi).time_stamps.prev_ts_end - (*cpi).time_stamps.prev_ts_start) as f64
                        / TICKS_PER_SEC as f64;
            }
            let decoder_models: *mut DECODER_MODEL = ((*level_info).decoder_models).as_mut_ptr();
            let mut level: AV1_LEVEL = SEQ_LEVEL_2_0 as i32 as AV1_LEVEL;
            while (level as i32) < SEQ_LEVELS as i32 {
                decoder_model_process_frame(
                    cpi,
                    size << 3,
                    &raw mut *decoder_models.offset(level as isize),
                );
                level = level.wrapping_add(1);
            }
            let target_level: AV1_LEVEL = (*level_params).target_seq_level_idx[i as usize];
            if (target_level as i32) < SEQ_LEVELS as i32
                && (*cpi).oxcf.strict_level_conformance != 0
            {
                if cfg!(debug_assertions) as i32 != 0 && is_valid_seq_level_idx(target_level) == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"is_valid_seq_level_idx(target_level)\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/level.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1350 as u32,
                        (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                            *b"av1_update_level_info\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                let tier: i32 = (*seq_params).tier[i as usize] as i32;
                let fail_id: TARGET_LEVEL_FAIL_ID = check_level_constraints(
                    level_info,
                    target_level,
                    tier,
                    is_still_picture,
                    profile,
                    0,
                ) as TARGET_LEVEL_FAIL_ID;
                if fail_id as u32 != TARGET_LEVEL_OK as i32 as u32 {
                    let target_level_major: i32 = 2 + (target_level as i32 >> 2);
                    let target_level_minor: i32 = target_level as i32 & 3;
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_ERROR,
                        b"Failed to encode to the target level %d_%d. %s\0" as *const u8
                            as *const core::ffi::c_char,
                        target_level_major,
                        target_level_minor,
                        level_fail_messages[fail_id as usize],
                    );
                }
            }
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_seq_level_idx")]
pub unsafe extern "C-unwind" fn av1_get_seq_level_idx(
    seq_params: *const SequenceHeader,
    level_params: *const AV1LevelParams,
    seq_level_idx: *mut i32,
) -> aom_codec_err_t {
    let is_still_picture: i32 = (*seq_params).still_picture as i32;
    let profile: BITSTREAM_PROFILE = (*seq_params).profile;
    let mut op: i32 = 0;
    while op < (*seq_params).operating_points_cnt_minus_1 + 1 {
        *seq_level_idx.offset(op as isize) = SEQ_LEVEL_MAX as i32;
        if !((*level_params).keep_level_stats >> op & 1 as u32 == 0) {
            let tier: i32 = (*seq_params).tier[op as usize] as i32;
            let level_info: *const AV1LevelInfo = (*level_params).level_info[op as usize];
            if cfg!(debug_assertions) as i32 != 0 && level_info.is_null() {
                crate::platform::ferrisma_assert_fail(
                    b"level_info != NULL\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/level.c\0" as *const u8 as *const core::ffi::c_char,
                    1376 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"av1_get_seq_level_idx\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let mut level: i32 = 0;
            while level < SEQ_LEVELS as i32 {
                if !(is_valid_seq_level_idx(level as AV1_LEVEL) == 0) {
                    let fail_id: TARGET_LEVEL_FAIL_ID = check_level_constraints(
                        level_info,
                        level as AV1_LEVEL,
                        tier,
                        is_still_picture,
                        profile,
                        1,
                    )
                        as TARGET_LEVEL_FAIL_ID;
                    if fail_id as u32 == TARGET_LEVEL_OK as i32 as u32 {
                        *seq_level_idx.offset(op as isize) = level;
                        break;
                    }
                }
                level += 1;
            }
        }
        op += 1;
    }
    return AOM_CODEC_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_target_seq_level_idx"
)]
pub unsafe extern "C-unwind" fn av1_get_target_seq_level_idx(
    seq_params: *const SequenceHeader,
    level_params: *const AV1LevelParams,
    target_seq_level_idx: *mut i32,
) -> aom_codec_err_t {
    let mut op: i32 = 0;
    while op < (*seq_params).operating_points_cnt_minus_1 + 1 {
        *target_seq_level_idx.offset(op as isize) = SEQ_LEVEL_MAX as i32;
        if !((*level_params).keep_level_stats >> op & 1 as u32 == 0) {
            *target_seq_level_idx.offset(op as isize) =
                (*level_params).target_seq_level_idx[op as usize] as i32;
        }
        op += 1;
    }
    return AOM_CODEC_OK;
}
