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

// Ported from upstream/aom/av1/encoder/palette.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::common::pred_common::av1_get_palette_cache;
use crate::av1::encoder::intra_mode_search::{av1_count_colors, av1_count_colors_highbd};
use crate::av1::encoder::tokenize::av1_cost_color_map;
use crate::av1::encoder::tx_search::{av1_pick_uniform_tx_size_type_yrd, av1_txfm_uvrd};
use crate::av1::encoder::types::*;
use crate::platform::libm::qsort;
use crate::types::*;
use libc::{abs, memcmp, memcpy, memmove, memset};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct ColorCount {
    pub index: i32,
    pub count: i32,
}
#[inline]
extern "C-unwind" fn clip_pixel(val: i32) -> u8 {
    return (if val > 255 {
        255
    } else if val < 0 {
        0
    } else {
        val
    }) as u8;
}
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
extern "C-unwind" fn clip_pixel_highbd(val: i32, bd: i32) -> u16 {
    match bd {
        10 => {
            return clamp(val, 0, 1023) as u16;
        }
        12 => {
            return clamp(val, 0, 4095) as u16;
        }
        8 | _ => {
            return clamp(val, 0, 255) as u16;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn get_msb(n: u32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(n != 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"n != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_ports/bitops.h\0" as *const u8 as *const core::ffi::c_char,
            43 as u32,
            (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"get_msb\0")).as_ptr(),
        );
    } else {
    };
    return 31 ^ n.leading_zeros() as i32;
}
#[inline]
unsafe extern "C-unwind" fn aom_ceil_log2(n: i32) -> i32 {
    if n < 2 {
        return 0;
    }
    return get_msb((n - 1) as u32) + 1;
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
static num_pels_log2_lookup: [u8; 22] = [
    4, 5, 5, 6, 7, 7, 8, 9, 9, 10, 11, 11, 12, 13, 13, 14, 6, 6, 8, 8, 10, 10,
];
static max_txsize_rect_lookup: [TX_SIZE; 22] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X8 as i32 as TX_SIZE,
    TX_8X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X16 as i32 as TX_SIZE,
    TX_16X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X32 as i32 as TX_SIZE,
    TX_32X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X64 as i32 as TX_SIZE,
    TX_64X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_4X16 as i32 as TX_SIZE,
    TX_16X4 as i32 as TX_SIZE,
    TX_8X32 as i32 as TX_SIZE,
    TX_32X8 as i32 as TX_SIZE,
    TX_16X64 as i32 as TX_SIZE,
    TX_64X16 as i32 as TX_SIZE,
];
static sub_tx_size_map: [TX_SIZE; 19] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_4X8 as i32 as TX_SIZE,
    TX_8X4 as i32 as TX_SIZE,
    TX_8X16 as i32 as TX_SIZE,
    TX_16X8 as i32 as TX_SIZE,
    TX_16X32 as i32 as TX_SIZE,
    TX_32X16 as i32 as TX_SIZE,
];
static tx_size_wide: [i32; 19] = [
    4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64,
];
static tx_size_high: [i32; 19] = [
    4, 8, 16, 32, 64, 8, 4, 16, 8, 32, 16, 64, 32, 16, 4, 32, 8, 64, 16,
];
#[inline]
unsafe extern "C-unwind" fn get_unsigned_bits(num_values: u32) -> i32 {
    return if num_values > 0 as u32 {
        get_msb(num_values) + 1
    } else {
        0
    };
}
#[inline]
unsafe extern "C-unwind" fn is_intrabc_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (*mbmi).use_intrabc() as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_uv_mode(mode: UV_PREDICTION_MODE) -> PREDICTION_MODE {
    if cfg!(debug_assertions) as i32 != 0 && !((mode as i32) < UV_INTRA_MODES as i32) {
        crate::platform::ferrisma_assert_fail(
            b"mode < UV_INTRA_MODES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            350 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"get_uv_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    static uv2y: [PREDICTION_MODE; 16] = [
        DC_PRED as i32 as PREDICTION_MODE,
        V_PRED as i32 as PREDICTION_MODE,
        H_PRED as i32 as PREDICTION_MODE,
        D45_PRED as i32 as PREDICTION_MODE,
        D135_PRED as i32 as PREDICTION_MODE,
        D113_PRED as i32 as PREDICTION_MODE,
        D157_PRED as i32 as PREDICTION_MODE,
        D203_PRED as i32 as PREDICTION_MODE,
        D67_PRED as i32 as PREDICTION_MODE,
        SMOOTH_PRED as i32 as PREDICTION_MODE,
        SMOOTH_V_PRED as i32 as PREDICTION_MODE,
        SMOOTH_H_PRED as i32 as PREDICTION_MODE,
        PAETH_PRED as i32 as PREDICTION_MODE,
        DC_PRED as i32 as PREDICTION_MODE,
        INTRA_INVALID as i32 as PREDICTION_MODE,
        INTRA_INVALID as i32 as PREDICTION_MODE,
    ];
    return uv2y[mode as usize];
}
#[inline]
unsafe extern "C-unwind" fn is_inter_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_intrabc_block(mbmi) != 0 || (*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn has_second_ref(mbmi: *const MB_MODE_INFO) -> i32 {
    return ((*mbmi).ref_frame[1] as i32 > INTRA_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_global_mv_block(
    mbmi: *const MB_MODE_INFO,
    type_0: TransformationType,
) -> i32 {
    let mode: PREDICTION_MODE = (*mbmi).mode;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let block_size_allowed: i32 =
        ((if (block_size_wide[bsize as usize] as i32) < block_size_high[bsize as usize] as i32 {
            block_size_wide[bsize as usize] as i32
        } else {
            block_size_high[bsize as usize] as i32
        }) >= 8) as i32;
    return ((mode as i32 == GLOBALMV as i32 || mode as i32 == GLOBAL_GLOBALMV as i32)
        && type_0 as i32 > TRANSLATION as i32
        && block_size_allowed != 0) as i32;
}
#[inline]
extern "C-unwind" fn block_signals_txsize(bsize: BLOCK_SIZE) -> i32 {
    return (bsize as i32 > BLOCK_4X4 as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn bsize_to_tx_size_cat(bsize: BLOCK_SIZE) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1350 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"bsize_to_tx_size_cat\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    static bsize_to_tx_size_depth_table: [u8; 22] = [
        0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8, 3 as u8, 3 as u8, 3 as u8,
        4 as u8, 4 as u8, 4 as u8, 4 as u8, 4 as u8, 4 as u8, 2 as u8, 2 as u8, 3 as u8, 3 as u8,
        4 as u8, 4 as u8,
    ];
    let depth: i32 = bsize_to_tx_size_depth_table[bsize as usize] as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(depth <= TX_SIZES as i32 - (TX_4X4 as i32 + 1)) {
        crate::platform::ferrisma_assert_fail(
            b"depth <= MAX_TX_CATS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1355 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"bsize_to_tx_size_cat\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return depth - 1;
}
#[inline]
unsafe extern "C-unwind" fn av1_allow_palette(
    allow_screen_content_tools: i32,
    sb_type: BLOCK_SIZE,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((sb_type as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"sb_type < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1505 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_allow_palette\0"))
                .as_ptr(),
        );
    } else {
    };
    return (allow_screen_content_tools != 0
        && block_size_wide[sb_type as usize] as i32 <= MAX_PALETTE_BLOCK_WIDTH
        && block_size_high[sb_type as usize] as i32 <= MAX_PALETTE_BLOCK_HEIGHT
        && sb_type as i32 >= BLOCK_8X8 as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_block_dimensions(
    bsize: BLOCK_SIZE,
    plane: i32,
    xd: *const MACROBLOCKD,
    width: *mut i32,
    height: *mut i32,
    rows_within_bounds: *mut i32,
    cols_within_bounds: *mut i32,
) {
    let block_height: i32 = block_size_high[bsize as usize] as i32;
    let block_width: i32 = block_size_wide[bsize as usize] as i32;
    let block_rows: i32 = if (*xd).mb_to_bottom_edge >= 0 {
        block_height
    } else {
        ((*xd).mb_to_bottom_edge >> 3) + block_height
    };
    let block_cols: i32 = if (*xd).mb_to_right_edge >= 0 {
        block_width
    } else {
        ((*xd).mb_to_right_edge >> 3) + block_width
    };
    let pd: *const macroblockd_plane =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
    if cfg!(debug_assertions) as i32 != 0
        && !(!(plane == PLANE_TYPE_Y as i32) || (*pd).subsampling_x == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(plane == PLANE_TYPE_Y, pd->subsampling_x == 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1531 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(!(plane == PLANE_TYPE_Y as i32) || (*pd).subsampling_y == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(plane == PLANE_TYPE_Y, pd->subsampling_y == 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1532 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(block_width >= block_cols) {
        crate::platform::ferrisma_assert_fail(
            b"block_width >= block_cols\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1533 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(block_height >= block_rows) {
        crate::platform::ferrisma_assert_fail(
            b"block_height >= block_rows\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1534 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let plane_block_width: i32 = block_width >> (*pd).subsampling_x;
    let plane_block_height: i32 = block_height >> (*pd).subsampling_y;
    let is_chroma_sub8_x: i32 = (plane > 0 && plane_block_width < 4) as i32;
    let is_chroma_sub8_y: i32 = (plane > 0 && plane_block_height < 4) as i32;
    if !width.is_null() {
        *width = plane_block_width + 2 * is_chroma_sub8_x;
        if cfg!(debug_assertions) as i32 != 0 && !(*width >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*width >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1542 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if !height.is_null() {
        *height = plane_block_height + 2 * is_chroma_sub8_y;
        if cfg!(debug_assertions) as i32 != 0 && !(*height >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*height >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1546 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if !rows_within_bounds.is_null() {
        *rows_within_bounds = (block_rows >> (*pd).subsampling_y) + 2 * is_chroma_sub8_y;
        if cfg!(debug_assertions) as i32 != 0 && !(*rows_within_bounds >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*rows_within_bounds >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1551 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if !cols_within_bounds.is_null() {
        *cols_within_bounds = (block_cols >> (*pd).subsampling_x) + 2 * is_chroma_sub8_x;
        if cfg!(debug_assertions) as i32 != 0 && !(*cols_within_bounds >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*cols_within_bounds >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1556 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
}
#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_skip_txfm_context(xd: *const MACROBLOCKD) -> i32 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let above_skip_txfm: i32 = if !above_mi.is_null() {
        (*above_mi).skip_txfm as i32
    } else {
        0
    };
    let left_skip_txfm: i32 = if !left_mi.is_null() {
        (*left_mi).skip_txfm as i32
    } else {
        0
    };
    return above_skip_txfm + left_skip_txfm;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_palette_bsize_ctx(bsize: BLOCK_SIZE) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.h\0" as *const u8 as *const core::ffi::c_char,
            193 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"av1_get_palette_bsize_ctx\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return num_pels_log2_lookup[bsize as usize] as i32
        - num_pels_log2_lookup[BLOCK_8X8 as i32 as usize] as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_palette_mode_ctx(xd: *const MACROBLOCKD) -> i32 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let mut ctx: i32 = 0;
    if !above_mi.is_null() {
        ctx += ((*above_mi).palette_mode_info.palette_size[0] as i32 > 0) as i32;
    }
    if !left_mi.is_null() {
        ctx += ((*left_mi).palette_mode_info.palette_size[0] as i32 > 0) as i32;
    }
    return ctx;
}
#[inline]
unsafe extern "C-unwind" fn get_tx_size_context(xd: *const MACROBLOCKD) -> i32 {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let above_mbmi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mbmi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let max_tx_size: TX_SIZE = max_txsize_rect_lookup[(*mbmi).bsize as usize];
    let max_tx_wide: i32 = tx_size_wide[max_tx_size as usize];
    let max_tx_high: i32 = tx_size_high[max_tx_size as usize];
    let has_above: i32 = (*xd).up_available as i32;
    let has_left: i32 = (*xd).left_available as i32;
    let mut above: i32 = (*((*xd).above_txfm_context).offset(0) as i32 >= max_tx_wide) as i32;
    let mut left: i32 = (*((*xd).left_txfm_context).offset(0) as i32 >= max_tx_high) as i32;
    if has_above != 0 {
        if is_inter_block(above_mbmi) != 0 {
            above = (block_size_wide[(*above_mbmi).bsize as usize] as i32 >= max_tx_wide) as i32;
        }
    }
    if has_left != 0 {
        if is_inter_block(left_mbmi) != 0 {
            left = (block_size_high[(*left_mbmi).bsize as usize] as i32 >= max_tx_high) as i32;
        }
    }
    if has_above != 0 && has_left != 0 {
        return above + left;
    } else if has_above != 0 {
        return above;
    } else if has_left != 0 {
        return left;
    } else {
        return 0;
    };
}
#[inline]
unsafe extern "C-unwind" fn tx_size_to_depth(tx_size: TX_SIZE, bsize: BLOCK_SIZE) -> i32 {
    let mut ctx_size: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    let mut depth: i32 = 0;
    while tx_size as i32 != ctx_size as i32 {
        depth += 1;
        ctx_size = sub_tx_size_map[ctx_size as usize];
        if cfg!(debug_assertions) as i32 != 0 && !(depth <= 2) {
            crate::platform::ferrisma_assert_fail(
                b"depth <= MAX_TX_DEPTH\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/block.h\0" as *const u8 as *const core::ffi::c_char,
                1527 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"tx_size_to_depth\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    return depth;
}
#[inline]
extern "C-unwind" fn av1_is_directional_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= V_PRED as i32 && mode as i32 <= D67_PRED as i32) as i32;
}
#[inline]
extern "C-unwind" fn av1_use_angle_delta(bsize: BLOCK_SIZE) -> i32 {
    return (bsize as i32 >= BLOCK_8X8 as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_allow_intrabc(cm: *const AV1_COMMON) -> i32 {
    return (frame_is_intra_only(cm) != 0
        && (*cm).features.allow_screen_content_tools as i32 != 0
        && (*cm).features.allow_intrabc as i32 != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_filter_intra_allowed_bsize(
    cm: *const AV1_COMMON,
    bs: BLOCK_SIZE,
) -> i32 {
    if (*(*cm).seq_params).enable_filter_intra == 0 || bs as i32 == BLOCK_INVALID as i32 {
        return 0;
    }
    return (block_size_wide[bs as usize] as i32 <= 32 && block_size_high[bs as usize] as i32 <= 32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_filter_intra_allowed(
    cm: *const AV1_COMMON,
    mbmi: *const MB_MODE_INFO,
) -> i32 {
    return ((*mbmi).mode as i32 == DC_PRED as i32
        && (*mbmi).palette_mode_info.palette_size[0] as i32 == 0
        && av1_filter_intra_allowed_bsize(cm, (*mbmi).bsize) != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn lcg_next(state: *mut u32) -> u32 {
    *state = (*state as u64)
        .wrapping_mul(1103515245 as u64)
        .wrapping_add(12345 as u64) as u32;
    return *state;
}
static av1_mode_defs: [MODE_DEFINITION; 169] = [
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: DC_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: PAETH_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: SMOOTH_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: SMOOTH_V_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: SMOOTH_H_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: H_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: V_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: D135_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: D203_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: D157_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: D67_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: D113_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: D45_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
];
static winner_mode_count_allowed: [i32; 3] = [1, 2, 3];
#[inline]
unsafe extern "C-unwind" fn get_global_mv_mode_bias(
    cpi: *const AV1_COMP,
    mbmi: *const MB_MODE_INFO,
) -> f32 {
    if (*cpi).sf.inter_sf.bias_gm_mode_rd_scale_pct <= 0.0f32 {
        return 0.0f32;
    }
    if (*cpi).common.features.cur_frame_force_integer_mv {
        return 0.0f32;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !((*mbmi).mode as i32 == GLOBALMV as i32
            || (*mbmi).mode as i32 == GLOBAL_GLOBALMV as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mbmi->mode == GLOBALMV || mbmi->mode == GLOBAL_GLOBALMV\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8 as *const core::ffi::c_char,
            719 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"get_global_mv_mode_bias\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut ref_trans_type: TransformationType =
        (*cpi).common.global_motion[(*mbmi).ref_frame[0] as usize].wmtype;
    if is_global_mv_block(mbmi, ref_trans_type) != 0 {
        return (*cpi).sf.inter_sf.bias_gm_mode_rd_scale_pct / 100.0f32;
    }
    if has_second_ref(mbmi) != 0 {
        ref_trans_type = (*cpi).common.global_motion[(*mbmi).ref_frame[1] as usize].wmtype;
        if is_global_mv_block(mbmi, ref_trans_type) != 0 {
            return (*cpi).sf.inter_sf.bias_gm_mode_rd_scale_pct / 100.0f32;
        }
    }
    return 0.0f32;
}
#[inline]
unsafe extern "C-unwind" fn increase_motion_mode_rate(
    cpi: *const AV1_COMP,
    this_mbmi: *const MB_MODE_INFO,
    rate: i32,
) -> i32 {
    let inter_sf: *const INTER_MODE_SPEED_FEATURES = &(*cpi).sf.inter_sf;
    let mut rd_bias_scale: f64 = 0.0f64;
    if (*this_mbmi).motion_mode as i32 == WARPED_CAUSAL as i32 {
        rd_bias_scale = (*inter_sf).bias_warp_mode_rd_scale_pct as f64 / 100.0f64;
    } else if (*this_mbmi).motion_mode as i32 == OBMC_CAUSAL as i32 {
        rd_bias_scale = (*inter_sf).bias_obmc_mode_rd_scale_pct as f64 / 100.0f64;
    } else if (*this_mbmi).mode as i32 == GLOBALMV as i32
        || (*this_mbmi).mode as i32 == GLOBAL_GLOBALMV as i32
    {
        rd_bias_scale = get_global_mv_mode_bias(cpi, this_mbmi) as f64;
    }
    if rd_bias_scale <= 0.0f64 {
        return rate;
    }
    let mut scaled_rate: i32 = rate;
    scaled_rate += (rd_bias_scale * rate as f64 + 0.5f64) as i32;
    return scaled_rate;
}
#[inline]
unsafe extern "C-unwind" fn store_winner_mode_stats(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mbmi: *const MB_MODE_INFO,
    rd_cost: *mut RD_STATS,
    rd_cost_y: *mut RD_STATS,
    rd_cost_uv: *mut RD_STATS,
    mode_index: THR_MODES,
    color_map: *mut u8,
    bsize: BLOCK_SIZE,
    this_rd: i64,
    multi_winner_mode_type: i32,
    txfm_search_done: i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let winner_mode_stats: *mut WinnerModeStats = (*x).winner_mode_stats;
    let mut mode_idx: i32 = 0;
    let is_palette_mode: i32 =
        ((*mbmi).palette_mode_info.palette_size[PLANE_TYPE_Y as i32 as usize] as i32 > 0) as i32;
    if multi_winner_mode_type == MULTI_WINNER_MODE_OFF as i32 {
        return;
    }
    if this_rd == i64::MAX as i64 {
        return;
    }
    if frame_is_intra_only(cm) == 0 && is_palette_mode != 0 {
        return;
    }
    let max_winner_mode_count: i32 = winner_mode_count_allowed[multi_winner_mode_type as usize];
    if cfg!(debug_assertions) as i32 != 0
        && !((*x).winner_mode_count >= 0 && (*x).winner_mode_count <= max_winner_mode_count)
    {
        crate::platform::ferrisma_assert_fail(
            b"x->winner_mode_count >= 0 && x->winner_mode_count <= max_winner_mode_count\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8 as *const core::ffi::c_char,
            804 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"store_winner_mode_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*x).winner_mode_count != 0 {
        mode_idx = 0;
        while mode_idx < (*x).winner_mode_count {
            if (*winner_mode_stats.offset(mode_idx as isize)).rd > this_rd {
                break;
            }
            mode_idx += 1;
        }
        if mode_idx == max_winner_mode_count {
            return;
        } else if mode_idx < max_winner_mode_count - 1 {
            memmove(
                &raw mut *winner_mode_stats.offset((mode_idx + 1) as isize) as *mut WinnerModeStats
                    as *mut core::ffi::c_void,
                &raw mut *winner_mode_stats.offset(mode_idx as isize) as *mut WinnerModeStats
                    as *const core::ffi::c_void,
                ((max_winner_mode_count - mode_idx - 1) as usize)
                    .wrapping_mul(::core::mem::size_of::<WinnerModeStats>() as usize),
            );
        }
    }
    (*winner_mode_stats.offset(mode_idx as isize)).mbmi = *mbmi;
    (*winner_mode_stats.offset(mode_idx as isize)).rd = this_rd;
    (*winner_mode_stats.offset(mode_idx as isize)).mode_index = mode_index;
    if frame_is_intra_only(cm) == 0
        && !rd_cost.is_null()
        && !rd_cost_y.is_null()
        && !rd_cost_uv.is_null()
    {
        let xd: *const MACROBLOCKD = &raw mut (*x).e_mbd;
        let skip_ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
        let is_intra_mode: i32 =
            ((av1_mode_defs[mode_index as usize].mode as i32) < INTRA_MODE_END as i32) as i32;
        let skip_txfm: i32 = ((*mbmi).skip_txfm as i32 != 0 && is_intra_mode == 0) as i32;
        (*winner_mode_stats.offset(mode_idx as isize)).rd_cost = *rd_cost;
        if txfm_search_done != 0 {
            let skip_rate: i32 = (*x).mode_costs.skip_txfm_cost[skip_ctx as usize]
                [((*rd_cost).skip_txfm as i32 != 0 || skip_txfm != 0) as i32 as usize];
            let scaled_skip_rate: i32 = increase_motion_mode_rate(cpi, mbmi, skip_rate) as i32;
            (*winner_mode_stats.offset(mode_idx as isize)).rate_y =
                (*rd_cost_y).rate + scaled_skip_rate;
            (*winner_mode_stats.offset(mode_idx as isize)).rate_uv = (*rd_cost_uv).rate;
        }
    }
    if !color_map.is_null() {
        let xd_0: *const MACROBLOCKD = &raw mut (*x).e_mbd;
        let mut block_width: i32 = 0;
        let mut block_height: i32 = 0;
        av1_get_block_dimensions(
            bsize,
            AOM_PLANE_Y,
            xd_0,
            &raw mut block_width,
            &raw mut block_height,
            0 as *mut i32,
            0 as *mut i32,
        );
        memcpy(
            ((*winner_mode_stats.offset(mode_idx as isize)).color_index_map).as_mut_ptr()
                as *mut core::ffi::c_void,
            color_map as *const core::ffi::c_void,
            ((block_width * block_height) as usize)
                .wrapping_mul(::core::mem::size_of::<u8>() as usize),
        );
    }
    (*x).winner_mode_count = if ((*x).winner_mode_count + 1) < max_winner_mode_count {
        (*x).winner_mode_count + 1
    } else {
        max_winner_mode_count
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_calc_indices(
    data: *const i16,
    centroids: *const i16,
    indices: *mut u8,
    n: i32,
    k: i32,
    dim: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(n > 0) {
        crate::platform::ferrisma_assert_fail(
            b"n > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.h\0" as *const u8 as *const core::ffi::c_char,
            57 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_calc_indices\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(k > 0) {
        crate::platform::ferrisma_assert_fail(
            b"k > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.h\0" as *const u8 as *const core::ffi::c_char,
            58 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_calc_indices\0"))
                .as_ptr(),
        );
    } else {
    };
    if dim == 1 {
        av1_calc_indices_dim1_c(data, centroids, indices, 0 as *mut i64, n, k);
    } else if dim == 2 {
        av1_calc_indices_dim2_c(data, centroids, indices, 0 as *mut i64, n, k);
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"Untemplated k means dimension\"\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/palette.h\0" as *const u8 as *const core::ffi::c_char,
                64 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"av1_calc_indices\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_k_means(
    data: *const i16,
    centroids: *mut i16,
    indices: *mut u8,
    n: i32,
    k: i32,
    dim: i32,
    max_itr: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(n > 0) {
        crate::platform::ferrisma_assert_fail(
            b"n > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.h\0" as *const u8 as *const core::ffi::c_char,
            91 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"av1_k_means\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(k > 0) {
        crate::platform::ferrisma_assert_fail(
            b"k > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.h\0" as *const u8 as *const core::ffi::c_char,
            92 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"av1_k_means\0"))
                .as_ptr(),
        );
    } else {
    };
    if dim == 1 {
        av1_k_means_dim1(data, centroids, indices, n, k, max_itr);
    } else if dim == 2 {
        av1_k_means_dim2(data, centroids, indices, n, k, max_itr);
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"Untemplated k means dimension\"\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/palette.h\0" as *const u8 as *const core::ffi::c_char,
                98 as u32,
                (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"av1_k_means\0"))
                    .as_ptr(),
            );
        } else {
        };
    };
}
pub const AV1_K_MEANS_DIM: i32 = 1;
pub const AV1_K_MEANS_DIM_0: i32 = 2;
unsafe extern "C-unwind" fn int16_comparer(
    a: *const core::ffi::c_void,
    b: *const core::ffi::c_void,
) -> i32 {
    return *(a as *mut i16) as i32 - *(b as *mut i16) as i32;
}
unsafe extern "C-unwind" fn remove_duplicates(centroids: *mut i16, num_centroids: i32) -> i32 {
    let mut num_unique: i32 = 0;
    let mut i: i32 = 0;
    qsort(
        centroids as *mut core::ffi::c_void,
        num_centroids as usize,
        ::core::mem::size_of::<i16>() as usize,
        Some(int16_comparer),
    );
    num_unique = 1;
    i = 1;
    while i < num_centroids {
        if *centroids.offset(i as isize) as i32 != *centroids.offset((i - 1) as isize) as i32 {
            let fresh1 = num_unique;
            num_unique = num_unique + 1;
            *centroids.offset(fresh1 as isize) = *centroids.offset(i as isize);
        }
        i += 1;
    }
    return num_unique;
}
unsafe extern "C-unwind" fn delta_encode_cost(
    colors: *const i32,
    num: i32,
    bit_depth: i32,
    min_val: i32,
) -> i32 {
    if num <= 0 {
        return 0;
    }
    let mut bits_cost: i32 = bit_depth;
    if num == 1 {
        return bits_cost;
    }
    bits_cost += 2;
    let mut max_delta: i32 = 0;
    let mut deltas: [i32; 8] = [0; 8];
    let min_bits: i32 = bit_depth - 3;
    let mut i: i32 = 1;
    while i < num {
        let delta: i32 = *colors.offset(i as isize) - *colors.offset((i - 1) as isize);
        deltas[(i - 1) as usize] = delta;
        if cfg!(debug_assertions) as i32 != 0 && !(delta >= min_val) {
            crate::platform::ferrisma_assert_fail(
                b"delta >= min_val\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/palette.c\0" as *const u8 as *const core::ffi::c_char,
                77 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"delta_encode_cost\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if delta > max_delta {
            max_delta = delta;
        }
        i += 1;
    }
    let mut bits_per_delta: i32 = if aom_ceil_log2(max_delta + 1 - min_val) > min_bits {
        aom_ceil_log2(max_delta + 1 - min_val)
    } else {
        min_bits
    };
    if cfg!(debug_assertions) as i32 != 0 && !(bits_per_delta <= bit_depth) {
        crate::platform::ferrisma_assert_fail(
            b"bits_per_delta <= bit_depth\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8 as *const core::ffi::c_char,
            81 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"delta_encode_cost\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut range: i32 = (1 << bit_depth) - *colors.offset(0) - min_val;
    let mut i_0: i32 = 0;
    while i_0 < num - 1 {
        bits_cost += bits_per_delta;
        range -= deltas[i_0 as usize];
        bits_per_delta = if bits_per_delta < aom_ceil_log2(range) {
            bits_per_delta
        } else {
            aom_ceil_log2(range)
        };
        i_0 += 1;
    }
    return bits_cost;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_index_color_cache")]
pub unsafe extern "C-unwind" fn av1_index_color_cache(
    color_cache: *const u16,
    n_cache: i32,
    colors: *const u16,
    n_colors: i32,
    cache_color_found: *mut u8,
    out_cache_colors: *mut i32,
) -> i32 {
    if n_cache <= 0 {
        let mut i: i32 = 0;
        while i < n_colors {
            *out_cache_colors.offset(i as isize) = *colors.offset(i as isize) as i32;
            i += 1;
        }
        return n_colors;
    }
    memset(
        cache_color_found as *mut core::ffi::c_void,
        0,
        (n_cache as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
    let mut n_in_cache: i32 = 0;
    let mut in_cache_flags: [i32; 8] = [0; 8];
    memset(
        in_cache_flags.as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 8]>() as usize,
    );
    let mut i_0: i32 = 0;
    while i_0 < n_cache && n_in_cache < n_colors {
        let mut j: i32 = 0;
        while j < n_colors {
            if *colors.offset(j as isize) as i32 == *color_cache.offset(i_0 as isize) as i32 {
                in_cache_flags[j as usize] = 1;
                *cache_color_found.offset(i_0 as isize) = 1 as u8;
                n_in_cache += 1;
                break;
            } else {
                j += 1;
            }
        }
        i_0 += 1;
    }
    let mut j_0: i32 = 0;
    let mut i_1: i32 = 0;
    while i_1 < n_colors {
        if in_cache_flags[i_1 as usize] == 0 {
            let fresh0 = j_0;
            j_0 = j_0 + 1;
            *out_cache_colors.offset(fresh0 as isize) = *colors.offset(i_1 as isize) as i32;
        }
        i_1 += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(j_0 == n_colors - n_in_cache) {
        crate::platform::ferrisma_assert_fail(
            b"j == n_colors - n_in_cache\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8 as *const core::ffi::c_char,
            115 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_index_color_cache\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return j_0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_palette_delta_bits_v"
)]
pub unsafe extern "C-unwind" fn av1_get_palette_delta_bits_v(
    pmi: *const PALETTE_MODE_INFO,
    bit_depth: i32,
    zero_count: *mut i32,
    min_bits: *mut i32,
) -> i32 {
    let n: i32 = (*pmi).palette_size[1] as i32;
    let max_val: i32 = 1 << bit_depth;
    let mut max_d: i32 = 0;
    *min_bits = bit_depth - 4;
    *zero_count = 0;
    let mut i: i32 = 1;
    while i < n {
        let delta: i32 = (*pmi).palette_colors[(2 * PALETTE_MAX_SIZE + i) as usize] as i32
            - (*pmi).palette_colors[(2 * PALETTE_MAX_SIZE + i - 1) as usize] as i32;
        let v: i32 = abs(delta) as i32;
        let d: i32 = if v < max_val - v { v } else { max_val - v };
        if d > max_d {
            max_d = d;
        }
        if d == 0 {
            *zero_count += 1;
        }
        i += 1;
    }
    return if aom_ceil_log2(max_d + 1) > *min_bits {
        aom_ceil_log2(max_d + 1)
    } else {
        *min_bits
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_palette_color_cost_y"
)]
pub unsafe extern "C-unwind" fn av1_palette_color_cost_y(
    pmi: *const PALETTE_MODE_INFO,
    color_cache: *const u16,
    n_cache: i32,
    bit_depth: i32,
) -> i32 {
    let n: i32 = (*pmi).palette_size[0] as i32;
    let mut out_cache_colors: [i32; 8] = [0; 8];
    let mut cache_color_found: [u8; 16] = [0; 16];
    let n_out_cache: i32 = av1_index_color_cache(
        color_cache,
        n_cache,
        ((*pmi).palette_colors).as_ptr(),
        n,
        cache_color_found.as_mut_ptr(),
        out_cache_colors.as_mut_ptr(),
    ) as i32;
    let total_bits: i32 = n_cache
        + delta_encode_cost(out_cache_colors.as_mut_ptr(), n_out_cache, bit_depth, 1) as i32;
    return total_bits * (1 << AV1_PROB_COST_SHIFT);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_palette_color_cost_uv"
)]
pub unsafe extern "C-unwind" fn av1_palette_color_cost_uv(
    pmi: *const PALETTE_MODE_INFO,
    color_cache: *const u16,
    n_cache: i32,
    bit_depth: i32,
) -> i32 {
    let n: i32 = (*pmi).palette_size[1] as i32;
    let mut total_bits: i32 = 0;
    let mut out_cache_colors: [i32; 8] = [0; 8];
    let mut cache_color_found: [u8; 16] = [0; 16];
    let n_out_cache: i32 = av1_index_color_cache(
        color_cache,
        n_cache,
        ((*pmi).palette_colors)
            .as_ptr()
            .offset(PALETTE_MAX_SIZE as isize),
        n,
        cache_color_found.as_mut_ptr(),
        out_cache_colors.as_mut_ptr(),
    ) as i32;
    total_bits +=
        n_cache + delta_encode_cost(out_cache_colors.as_mut_ptr(), n_out_cache, bit_depth, 0);
    let mut zero_count: i32 = 0;
    let mut min_bits_v: i32 = 0;
    let bits_v: i32 =
        av1_get_palette_delta_bits_v(pmi, bit_depth, &raw mut zero_count, &raw mut min_bits_v)
            as i32;
    let bits_using_delta: i32 = 2 + bit_depth + (bits_v + 1) * (n - 1) - zero_count;
    let bits_using_raw: i32 = bit_depth * n;
    total_bits += 1
        + (if bits_using_delta < bits_using_raw {
            bits_using_delta
        } else {
            bits_using_raw
        });
    return total_bits * (1 << AV1_PROB_COST_SHIFT);
}
#[inline]
unsafe extern "C-unwind" fn extend_palette_color_map(
    color_map: *mut u8,
    orig_width: i32,
    orig_height: i32,
    new_width: i32,
    new_height: i32,
) {
    let mut j: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !(new_width >= orig_width) {
        crate::platform::ferrisma_assert_fail(
            b"new_width >= orig_width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8 as *const core::ffi::c_char,
            184 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"extend_palette_color_map\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(new_height >= orig_height) {
        crate::platform::ferrisma_assert_fail(
            b"new_height >= orig_height\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8 as *const core::ffi::c_char,
            185 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"extend_palette_color_map\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if new_width == orig_width && new_height == orig_height {
        return;
    }
    j = orig_height - 1;
    while j >= 0 {
        memmove(
            color_map.offset((j * new_width) as isize) as *mut core::ffi::c_void,
            color_map.offset((j * orig_width) as isize) as *const core::ffi::c_void,
            orig_width as usize,
        );
        memset(
            color_map
                .offset((j * new_width) as isize)
                .offset(orig_width as isize) as *mut core::ffi::c_void,
            *color_map.offset((j * new_width + orig_width - 1) as isize) as i32,
            (new_width - orig_width) as usize,
        );
        j -= 1;
    }
    j = orig_height;
    while j < new_height {
        memcpy(
            color_map.offset((j * new_width) as isize) as *mut core::ffi::c_void,
            color_map.offset(((orig_height - 1) * new_width) as isize) as *const core::ffi::c_void,
            new_width as usize,
        );
        j += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn optimize_palette_colors(
    color_cache: *mut u16,
    n_cache: i32,
    n_colors: i32,
    stride: i32,
    centroids: *mut i16,
    bit_depth: i32,
) {
    if n_cache <= 0 {
        return;
    }
    let mut i: i32 = 0;
    while i < n_colors * stride {
        let mut min_diff: i32 =
            abs(*centroids.offset(i as isize) as i32 - *color_cache.offset(0) as i32);
        let mut idx: i32 = 0;
        let mut j: i32 = 1;
        while j < n_cache {
            let this_diff: i32 =
                abs(*centroids.offset(i as isize) as i32 - *color_cache.offset(j as isize) as i32)
                    as i32;
            if this_diff < min_diff {
                min_diff = this_diff;
                idx = j;
            }
            j += 1;
        }
        let min_threshold: i32 = 4 << bit_depth - 8;
        if min_diff <= min_threshold {
            *centroids.offset(i as isize) = *color_cache.offset(idx as isize) as i16;
        }
        i += stride;
    }
}
#[inline]
unsafe extern "C-unwind" fn palette_rd_y(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mbmi: *mut MB_MODE_INFO,
    bsize: BLOCK_SIZE,
    dc_mode_cost: i32,
    data: *const i16,
    centroids: *mut i16,
    n: i32,
    color_cache: *mut u16,
    n_cache: i32,
    do_header_rd_based_gating: bool,
    best_mbmi: *mut MB_MODE_INFO,
    best_palette_color_map: *mut u8,
    best_rd: *mut i64,
    rate: *mut i32,
    rate_tokenonly: *mut i32,
    distortion: *mut i64,
    skippable: *mut u8,
    beat_best_rd: *mut i32,
    ctx: *mut PICK_MODE_CONTEXT,
    tx_type_map: *mut u8,
    beat_best_palette_rd: *mut i32,
    do_header_rd_based_breakout: *mut bool,
    discount_color_cost: i32,
) {
    if !do_header_rd_based_breakout.is_null() {
        *do_header_rd_based_breakout = 0 != 0;
    }
    optimize_palette_colors(
        color_cache,
        n_cache,
        n,
        1,
        centroids,
        (*(*cpi).common.seq_params).bit_depth as i32,
    );
    let num_unique_colors: i32 = remove_duplicates(centroids, n) as i32;
    if num_unique_colors < PALETTE_MIN_SIZE {
        return;
    }
    let pmi: *mut PALETTE_MODE_INFO = &raw mut (*mbmi).palette_mode_info;
    if (*(*cpi).common.seq_params).use_highbitdepth != 0 {
        let mut i: i32 = 0;
        while i < num_unique_colors {
            (*pmi).palette_colors[i as usize] = clip_pixel_highbd(
                *centroids.offset(i as isize) as i32,
                (*(*cpi).common.seq_params).bit_depth as i32,
            );
            i += 1;
        }
    } else {
        let mut i_0: i32 = 0;
        while i_0 < num_unique_colors {
            (*pmi).palette_colors[i_0 as usize] =
                clip_pixel(*centroids.offset(i_0 as isize) as i32) as u16;
            i_0 += 1;
        }
    }
    (*pmi).palette_size[0] = num_unique_colors as u8;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let color_map: *mut u8 = (*xd).plane[0].color_index_map;
    let mut block_width: i32 = 0;
    let mut block_height: i32 = 0;
    let mut rows: i32 = 0;
    let mut cols: i32 = 0;
    av1_get_block_dimensions(
        bsize,
        0,
        xd,
        &raw mut block_width,
        &raw mut block_height,
        &raw mut rows,
        &raw mut cols,
    );
    av1_calc_indices(
        data,
        centroids,
        color_map,
        rows * cols,
        num_unique_colors,
        1,
    );
    extend_palette_color_map(color_map, cols, rows, block_width, block_height);
    let mut tokenonly_rd_stats: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut this_rate: i32 = 0;
    if do_header_rd_based_gating {
        if cfg!(debug_assertions) as i32 != 0 && do_header_rd_based_breakout.is_null() {
            crate::platform::ferrisma_assert_fail(
                b"do_header_rd_based_breakout != NULL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/palette.c\0" as *const u8 as *const core::ffi::c_char,
                272 as u32,
                (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"palette_rd_y\0"))
                    .as_ptr(),
            );
        } else {
        };
        let palette_mode_rate: i32 =
            intra_mode_info_cost_y(cpi, x, mbmi, bsize, dc_mode_cost, discount_color_cost) as i32;
        let header_rd: i64 = (palette_mode_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
            >> 9)
            + (0 * (1 << RDDIV_BITS)) as i64;
        let header_rd_shift: i32 = if (*cpi).sf.intra_sf.prune_luma_palette_size_search_level == 1 {
            1
        } else {
            0
        };
        if header_rd >> header_rd_shift > *best_rd {
            *do_header_rd_based_breakout = 1 != 0;
            return;
        }
        av1_pick_uniform_tx_size_type_yrd(cpi, x, &raw mut tokenonly_rd_stats, bsize, *best_rd);
        if tokenonly_rd_stats.rate == i32::MAX {
            return;
        }
        this_rate = tokenonly_rd_stats.rate + palette_mode_rate;
    } else {
        av1_pick_uniform_tx_size_type_yrd(cpi, x, &raw mut tokenonly_rd_stats, bsize, *best_rd);
        if tokenonly_rd_stats.rate == i32::MAX {
            return;
        }
        this_rate = tokenonly_rd_stats.rate
            + intra_mode_info_cost_y(cpi, x, mbmi, bsize, dc_mode_cost, discount_color_cost);
    }
    let this_rd: i64 = (this_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + tokenonly_rd_stats.dist * (1 << RDDIV_BITS) as i64;
    if (*xd).lossless[(*mbmi).segment_id() as usize] == 0
        && block_signals_txsize((*mbmi).bsize) != 0
    {
        tokenonly_rd_stats.rate -= tx_size_cost(x, bsize, (*mbmi).tx_size);
    }
    let txfm_search_done: i32 = 1;
    store_winner_mode_stats(
        cpi,
        x,
        mbmi,
        0 as *mut RD_STATS,
        0 as *mut RD_STATS,
        0 as *mut RD_STATS,
        THR_DC as i32 as THR_MODES,
        color_map,
        bsize,
        this_rd,
        (*cpi).sf.winner_mode_sf.multi_winner_mode_type as i32,
        txfm_search_done,
    );
    if this_rd < *best_rd {
        *best_rd = this_rd;
        if !beat_best_rd.is_null() {
            *beat_best_rd = 1;
        }
        memcpy(
            best_palette_color_map as *mut core::ffi::c_void,
            color_map as *const core::ffi::c_void,
            ((block_width * block_height) as usize)
                .wrapping_mul(::core::mem::size_of::<u8>() as usize),
        );
        *best_mbmi = *mbmi;
        memcpy(
            tx_type_map as *mut core::ffi::c_void,
            (*xd).tx_type_map as *const core::ffi::c_void,
            ((*ctx).num_4x4_blk as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
        );
        if !rate.is_null() {
            *rate = this_rate;
        }
        if !rate_tokenonly.is_null() {
            *rate_tokenonly = tokenonly_rd_stats.rate;
        }
        if !distortion.is_null() {
            *distortion = tokenonly_rd_stats.dist;
        }
        if !skippable.is_null() {
            *skippable = tokenonly_rd_stats.skip_txfm;
        }
        if !beat_best_palette_rd.is_null() {
            *beat_best_palette_rd = 1;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn is_iter_over(curr_idx: i32, end_idx: i32, step_size: i32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(step_size != 0) {
        crate::platform::ferrisma_assert_fail(
            b"step_size != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8 as *const core::ffi::c_char,
            327 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"is_iter_over\0"))
                .as_ptr(),
        );
    } else {
    };
    return if step_size > 0 {
        (curr_idx >= end_idx) as i32
    } else {
        (curr_idx <= end_idx) as i32
    };
}
#[inline]
unsafe extern "C-unwind" fn perform_top_color_palette_search(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mbmi: *mut MB_MODE_INFO,
    bsize: BLOCK_SIZE,
    dc_mode_cost: i32,
    data: *const i16,
    top_colors: *mut i16,
    start_n: i32,
    end_n: i32,
    step_size: i32,
    do_header_rd_based_gating: bool,
    last_n_searched: *mut i32,
    color_cache: *mut u16,
    n_cache: i32,
    best_mbmi: *mut MB_MODE_INFO,
    best_palette_color_map: *mut u8,
    best_rd: *mut i64,
    rate: *mut i32,
    rate_tokenonly: *mut i32,
    distortion: *mut i64,
    skippable: *mut u8,
    beat_best_rd: *mut i32,
    ctx: *mut PICK_MODE_CONTEXT,
    tx_type_map: *mut u8,
    discount_color_cost: i32,
) -> i32 {
    let mut centroids: [i16; 8] = [0; 8];
    let mut n: i32 = start_n;
    let mut top_color_winner: i32 = end_n;
    if cfg!(debug_assertions) as i32 != 0 && !(!(step_size < 0) || start_n > end_n) {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(step_size < 0, start_n > end_n)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8 as *const core::ffi::c_char,
            348 as u32,
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"perform_top_color_palette_search\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(!(step_size > 0) || start_n < end_n) {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(step_size > 0, start_n < end_n)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8 as *const core::ffi::c_char,
            350 as u32,
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"perform_top_color_palette_search\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    while is_iter_over(n, end_n, step_size) == 0 {
        let mut beat_best_palette_rd: i32 = 0;
        let mut do_header_rd_based_breakout: bool = 0 != 0;
        memcpy(
            centroids.as_mut_ptr() as *mut core::ffi::c_void,
            top_colors as *const core::ffi::c_void,
            (n as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize),
        );
        palette_rd_y(
            cpi,
            x,
            mbmi,
            bsize,
            dc_mode_cost,
            data,
            centroids.as_mut_ptr(),
            n,
            color_cache,
            n_cache,
            do_header_rd_based_gating,
            best_mbmi,
            best_palette_color_map,
            best_rd,
            rate,
            rate_tokenonly,
            distortion,
            skippable,
            beat_best_rd,
            ctx,
            tx_type_map,
            &raw mut beat_best_palette_rd,
            &raw mut do_header_rd_based_breakout,
            discount_color_cost,
        );
        *last_n_searched = n;
        if do_header_rd_based_breakout {
            *last_n_searched = end_n;
            break;
        } else {
            if beat_best_palette_rd != 0 {
                top_color_winner = n;
            } else if (*cpi).sf.intra_sf.prune_palette_search_level == 2 {
                return top_color_winner;
            }
            n += step_size;
        }
    }
    return top_color_winner;
}
#[inline]
unsafe extern "C-unwind" fn perform_k_means_palette_search(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mbmi: *mut MB_MODE_INFO,
    bsize: BLOCK_SIZE,
    dc_mode_cost: i32,
    data: *const i16,
    lower_bound: i32,
    upper_bound: i32,
    start_n: i32,
    end_n: i32,
    step_size: i32,
    do_header_rd_based_gating: bool,
    last_n_searched: *mut i32,
    color_cache: *mut u16,
    n_cache: i32,
    best_mbmi: *mut MB_MODE_INFO,
    best_palette_color_map: *mut u8,
    best_rd: *mut i64,
    rate: *mut i32,
    rate_tokenonly: *mut i32,
    distortion: *mut i64,
    skippable: *mut u8,
    beat_best_rd: *mut i32,
    ctx: *mut PICK_MODE_CONTEXT,
    tx_type_map: *mut u8,
    color_map: *mut u8,
    data_points: i32,
    discount_color_cost: i32,
) -> i32 {
    let mut centroids: [i16; 8] = [0; 8];
    let max_itr: i32 = 50;
    let mut n: i32 = start_n;
    let mut top_color_winner: i32 = end_n;
    if cfg!(debug_assertions) as i32 != 0 && !(!(step_size < 0) || start_n > end_n) {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(step_size < 0, start_n > end_n)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8 as *const core::ffi::c_char,
            397 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"perform_k_means_palette_search\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(!(step_size > 0) || start_n < end_n) {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(step_size > 0, start_n < end_n)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8 as *const core::ffi::c_char,
            399 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"perform_k_means_palette_search\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    while is_iter_over(n, end_n, step_size) == 0 {
        let mut beat_best_palette_rd: i32 = 0;
        let mut do_header_rd_based_breakout: bool = 0 != 0;
        let mut i: i32 = 0;
        while i < n {
            centroids[i as usize] =
                (lower_bound + (2 * i + 1) * (upper_bound - lower_bound) / n / 2) as i16;
            i += 1;
        }
        av1_k_means(
            data,
            centroids.as_mut_ptr(),
            color_map,
            data_points,
            n,
            1,
            max_itr,
        );
        palette_rd_y(
            cpi,
            x,
            mbmi,
            bsize,
            dc_mode_cost,
            data,
            centroids.as_mut_ptr(),
            n,
            color_cache,
            n_cache,
            do_header_rd_based_gating,
            best_mbmi,
            best_palette_color_map,
            best_rd,
            rate,
            rate_tokenonly,
            distortion,
            skippable,
            beat_best_rd,
            ctx,
            tx_type_map,
            &raw mut beat_best_palette_rd,
            &raw mut do_header_rd_based_breakout,
            discount_color_cost,
        );
        *last_n_searched = n;
        if do_header_rd_based_breakout {
            *last_n_searched = end_n;
            break;
        } else {
            if beat_best_palette_rd != 0 {
                top_color_winner = n;
            } else if (*cpi).sf.intra_sf.prune_palette_search_level == 2 {
                return top_color_winner;
            }
            n += step_size;
        }
    }
    return top_color_winner;
}
#[inline]
unsafe extern "C-unwind" fn set_stage2_params(
    min_n: *mut i32,
    max_n: *mut i32,
    step_size: *mut i32,
    winner: i32,
    end_n: i32,
) {
    *min_n = if winner == PALETTE_MIN_SIZE {
        PALETTE_MIN_SIZE + 1
    } else if winner - 1 > 2 {
        winner - 1
    } else {
        2
    };
    *max_n = if winner == end_n {
        winner - 1
    } else if (winner + 1) < 8 {
        winner + 1
    } else {
        8
    };
    *step_size = if 1 > *max_n - *min_n {
        1
    } else {
        *max_n - *min_n
    };
}
#[inline]
unsafe extern "C-unwind" fn fill_data_and_get_bounds(
    mut src: *const u8,
    src_stride: i32,
    rows: i32,
    cols: i32,
    is_high_bitdepth: i32,
    mut data: *mut i16,
    lower_bound: *mut i32,
    upper_bound: *mut i32,
) {
    if is_high_bitdepth != 0 {
        let mut src_ptr: *const u16 = ((src as usize) << 1) as *mut u16;
        *upper_bound = *src_ptr.offset(0) as i32;
        *lower_bound = *upper_bound;
        let mut r: i32 = 0;
        while r < rows {
            let mut c: i32 = 0;
            while c < cols {
                let val: i32 = *src_ptr.offset(c as isize) as i32;
                *data.offset(c as isize) = val as i16;
                *lower_bound = if *lower_bound < val {
                    *lower_bound
                } else {
                    val
                };
                *upper_bound = if *upper_bound > val {
                    *upper_bound
                } else {
                    val
                };
                c += 1;
            }
            src_ptr = src_ptr.offset(src_stride as isize);
            data = data.offset(cols as isize);
            r += 1;
        }
        return;
    }
    *upper_bound = *src.offset(0) as i32;
    *lower_bound = *upper_bound;
    let mut r_0: i32 = 0;
    while r_0 < rows {
        let mut c_0: i32 = 0;
        while c_0 < cols {
            let val_0: i32 = *src.offset(c_0 as isize) as i32;
            *data.offset(c_0 as isize) = val_0 as i16;
            *lower_bound = if *lower_bound < val_0 {
                *lower_bound
            } else {
                val_0
            };
            *upper_bound = if *upper_bound > val_0 {
                *upper_bound
            } else {
                val_0
            };
            c_0 += 1;
        }
        src = src.offset(src_stride as isize);
        data = data.offset(cols as isize);
        r_0 += 1;
    }
}
unsafe extern "C-unwind" fn color_count_comp(
    c1: *const core::ffi::c_void,
    c2: *const core::ffi::c_void,
) -> i32 {
    let color_count1: *const ColorCount = c1 as *const ColorCount;
    let color_count2: *const ColorCount = c2 as *const ColorCount;
    if (*color_count1).count > (*color_count2).count {
        return -1;
    }
    if (*color_count1).count < (*color_count2).count {
        return 1;
    }
    if (*color_count1).index < (*color_count2).index {
        return -1;
    }
    return 1;
}
unsafe extern "C-unwind" fn find_top_colors(
    count_buf: *const i32,
    bit_depth: i32,
    n_colors: i32,
    top_colors: *mut i16,
) {
    let mut top_color_counts: [ColorCount; 8] = [
        {
            let init = ColorCount { index: 0, count: 0 };
            init
        },
        ColorCount { index: 0, count: 0 },
        ColorCount { index: 0, count: 0 },
        ColorCount { index: 0, count: 0 },
        ColorCount { index: 0, count: 0 },
        ColorCount { index: 0, count: 0 },
        ColorCount { index: 0, count: 0 },
        ColorCount { index: 0, count: 0 },
    ];
    let mut n_color_count: i32 = 0;
    let mut i: i32 = 0;
    while i < 1 << bit_depth {
        if *count_buf.offset(i as isize) > 0 {
            if n_color_count < n_colors {
                top_color_counts[n_color_count as usize].index = i;
                top_color_counts[n_color_count as usize].count = *count_buf.offset(i as isize);
                n_color_count += 1;
                if n_color_count == n_colors {
                    qsort(
                        top_color_counts.as_mut_ptr() as *mut core::ffi::c_void,
                        n_colors as usize,
                        ::core::mem::size_of::<ColorCount>() as usize,
                        Some(color_count_comp),
                    );
                }
            } else if *count_buf.offset(i as isize)
                > top_color_counts[(n_colors - 1) as usize].count
            {
                let mut j: i32 = n_colors - 1;
                while j >= 1
                    && *count_buf.offset(i as isize) > top_color_counts[(j - 1) as usize].count
                {
                    j -= 1;
                }
                memmove(
                    top_color_counts.as_mut_ptr().offset(j as isize).offset(1)
                        as *mut core::ffi::c_void,
                    top_color_counts.as_mut_ptr().offset(j as isize) as *const core::ffi::c_void,
                    ((n_colors - j - 1) as usize)
                        .wrapping_mul(::core::mem::size_of::<ColorCount>() as usize),
                );
                top_color_counts[j as usize].index = i;
                top_color_counts[j as usize].count = *count_buf.offset(i as isize);
            }
        }
        i += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(n_color_count == n_colors) {
        crate::platform::ferrisma_assert_fail(
            b"n_color_count == n_colors\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8 as *const core::ffi::c_char,
            533 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"find_top_colors\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut i_0: i32 = 0;
    while i_0 < n_colors {
        *top_colors.offset(i_0 as isize) = top_color_counts[i_0 as usize].index as i16;
        i_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_rd_pick_palette_intra_sby"
)]
pub unsafe extern "C-unwind" fn av1_rd_pick_palette_intra_sby(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    dc_mode_cost: i32,
    best_mbmi: *mut MB_MODE_INFO,
    best_palette_color_map: *mut u8,
    best_rd: *mut i64,
    rate: *mut i32,
    rate_tokenonly: *mut i32,
    distortion: *mut i64,
    skippable: *mut u8,
    beat_best_rd: *mut i32,
    ctx: *mut PICK_MODE_CONTEXT,
    tx_type_map: *mut u8,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    if cfg!(debug_assertions) as i32 != 0 && is_inter_block(mbmi) != 0 {
        crate::platform::ferrisma_assert_fail(
            b"!is_inter_block(mbmi)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8 as *const core::ffi::c_char,
            547 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"av1_rd_pick_palette_intra_sby\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && av1_allow_palette(
            (*cpi).common.features.allow_screen_content_tools as i32,
            bsize,
        ) == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_allow_palette(cpi->common.features.allow_screen_content_tools, bsize)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8 as *const core::ffi::c_char,
            549 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"av1_rd_pick_palette_intra_sby\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(8 == 8) {
        crate::platform::ferrisma_assert_fail(
            b"PALETTE_MAX_SIZE == 8\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8 as *const core::ffi::c_char,
            550 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"av1_rd_pick_palette_intra_sby\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(2 == 2) {
        crate::platform::ferrisma_assert_fail(
            b"PALETTE_MIN_SIZE == 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8 as *const core::ffi::c_char,
            551 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"av1_rd_pick_palette_intra_sby\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let src_stride: i32 = (*x).plane[0].src.stride;
    let src: *const u8 = (*x).plane[0].src.buf;
    let mut block_width: i32 = 0;
    let mut block_height: i32 = 0;
    let mut rows: i32 = 0;
    let mut cols: i32 = 0;
    av1_get_block_dimensions(
        bsize,
        0,
        xd,
        &raw mut block_width,
        &raw mut block_height,
        &raw mut rows,
        &raw mut cols,
    );
    let seq_params: *const SequenceHeader = (*cpi).common.seq_params;
    let is_hbd: i32 = (*seq_params).use_highbitdepth as i32;
    let bit_depth: i32 = (*seq_params).bit_depth as i32;
    let discount_color_cost: i32 = (*cpi).sf.rt_sf.discount_color_cost;
    let mut unused: i32 = 0;
    let mut count_buf = core::mem::MaybeUninit::<[i32; 4096]>::uninit();
    let mut colors: i32 = 0;
    let mut colors_threshold: i32 = 0;
    if is_hbd != 0 {
        let mut count_buf_8bit = core::mem::MaybeUninit::<[i32; 256]>::uninit();
        av1_count_colors_highbd(
            src,
            src_stride,
            rows,
            cols,
            bit_depth,
            count_buf.as_mut_ptr() as *mut i32,
            count_buf_8bit.as_mut_ptr() as *mut i32,
            &raw mut colors_threshold,
            &raw mut colors,
        );
    } else {
        av1_count_colors(
            src,
            src_stride,
            rows,
            cols,
            count_buf.as_mut_ptr() as *mut i32,
            &raw mut colors,
        );
        colors_threshold = colors;
    }
    let color_map: *mut u8 = (*xd).plane[0].color_index_map;
    let mut color_thresh_palette: i32 = (*x).color_palette_thresh;
    if (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0
        && (*cpi).sf.rt_sf.increase_color_thresh_palette as i32 != 0
        && (*cpi).rc.high_source_sad != 0
        && (*x).source_variance > 50 as u32
    {
        let mut norm_color_dist: i64 = 0 as i64;
        if (*x).color_sensitivity[0] as i32 != 0 || (*x).color_sensitivity[1] as i32 != 0 {
            norm_color_dist = (*x).min_dist_inter_uv
                >> mi_size_wide_log2[bsize as usize] as i32
                    + mi_size_high_log2[bsize as usize] as i32;
            if (*x).color_sensitivity[0] as i32 != 0 && (*x).color_sensitivity[1] as i32 != 0 {
                norm_color_dist = norm_color_dist >> 1;
            }
        }
        if norm_color_dist < 8000 as i64 {
            color_thresh_palette += 20;
        }
    }
    if colors_threshold > 1 && colors_threshold <= color_thresh_palette {
        let data: *mut i16 = ((*(*x).palette_buffer).kmeans_data_buf).as_mut_ptr();
        let mut centroids: [i16; 8] = [0; 8];
        let mut lower_bound: i32 = 0;
        let mut upper_bound: i32 = 0;
        fill_data_and_get_bounds(
            src,
            src_stride,
            rows,
            cols,
            is_hbd,
            data,
            &raw mut lower_bound,
            &raw mut upper_bound,
        );
        (*mbmi).mode = DC_PRED as i32 as PREDICTION_MODE;
        (*mbmi).filter_intra_mode_info.use_filter_intra = 0 as u8;
        let mut color_cache: [u16; 16] = [0; 16];
        let n_cache: i32 = av1_get_palette_cache(xd, 0, color_cache.as_mut_ptr()) as i32;
        let mut top_colors: [i16; 8] = [0 as i16, 0, 0, 0, 0, 0, 0, 0];
        find_top_colors(
            count_buf.as_ptr() as *const i32,
            bit_depth,
            if colors < 8 { colors } else { 8 },
            top_colors.as_mut_ptr(),
        );
        let do_header_rd_based_gating: bool =
            (*cpi).sf.intra_sf.prune_luma_palette_size_search_level != 0;
        if (*cpi).sf.intra_sf.prune_palette_search_level == 1 && colors > PALETTE_MIN_SIZE {
            let start_n_lookup_table: [u8; 9] = [
                0 as u8, 0 as u8, 0 as u8, 3 as u8, 3 as u8, 2 as u8, 3 as u8, 3 as u8, 2 as u8,
            ];
            let step_size_lookup_table: [u8; 9] = [
                0 as u8, 0 as u8, 0 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8,
            ];
            let max_n: i32 = if colors < 8 { colors } else { 8 };
            let min_n: i32 = start_n_lookup_table[max_n as usize] as i32;
            let step_size: i32 = step_size_lookup_table[max_n as usize] as i32;
            if cfg!(debug_assertions) as i32 != 0 && !(min_n >= 2) {
                crate::platform::ferrisma_assert_fail(
                    b"min_n >= PALETTE_MIN_SIZE\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                        as *const core::ffi::c_char,
                    656 as u32,
                    (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                        *b"av1_rd_pick_palette_intra_sby\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let top_color_winner: i32 = perform_top_color_palette_search(
                cpi,
                x,
                mbmi,
                bsize,
                dc_mode_cost,
                data,
                top_colors.as_mut_ptr(),
                min_n,
                max_n + 1,
                step_size,
                do_header_rd_based_gating,
                &raw mut unused,
                color_cache.as_mut_ptr(),
                n_cache,
                best_mbmi,
                best_palette_color_map,
                best_rd,
                rate,
                rate_tokenonly,
                distortion,
                skippable,
                beat_best_rd,
                ctx,
                tx_type_map,
                discount_color_cost,
            ) as i32;
            if top_color_winner <= max_n {
                let mut stage2_min_n: i32 = 0;
                let mut stage2_max_n: i32 = 0;
                let mut stage2_step_size: i32 = 0;
                set_stage2_params(
                    &raw mut stage2_min_n,
                    &raw mut stage2_max_n,
                    &raw mut stage2_step_size,
                    top_color_winner,
                    max_n,
                );
                perform_top_color_palette_search(
                    cpi,
                    x,
                    mbmi,
                    bsize,
                    dc_mode_cost,
                    data,
                    top_colors.as_mut_ptr(),
                    stage2_min_n,
                    stage2_max_n + 1,
                    stage2_step_size,
                    0 != 0,
                    &raw mut unused,
                    color_cache.as_mut_ptr(),
                    n_cache,
                    best_mbmi,
                    best_palette_color_map,
                    best_rd,
                    rate,
                    rate_tokenonly,
                    distortion,
                    skippable,
                    beat_best_rd,
                    ctx,
                    tx_type_map,
                    discount_color_cost,
                );
            }
            let k_means_winner: i32 = perform_k_means_palette_search(
                cpi,
                x,
                mbmi,
                bsize,
                dc_mode_cost,
                data,
                lower_bound,
                upper_bound,
                min_n,
                max_n + 1,
                step_size,
                do_header_rd_based_gating,
                &raw mut unused,
                color_cache.as_mut_ptr(),
                n_cache,
                best_mbmi,
                best_palette_color_map,
                best_rd,
                rate,
                rate_tokenonly,
                distortion,
                skippable,
                beat_best_rd,
                ctx,
                tx_type_map,
                color_map,
                rows * cols,
                discount_color_cost,
            ) as i32;
            if k_means_winner <= max_n {
                let mut start_n_stage2: i32 = 0;
                let mut end_n_stage2: i32 = 0;
                let mut step_size_stage2: i32 = 0;
                set_stage2_params(
                    &raw mut start_n_stage2,
                    &raw mut end_n_stage2,
                    &raw mut step_size_stage2,
                    k_means_winner,
                    max_n,
                );
                perform_k_means_palette_search(
                    cpi,
                    x,
                    mbmi,
                    bsize,
                    dc_mode_cost,
                    data,
                    lower_bound,
                    upper_bound,
                    start_n_stage2,
                    end_n_stage2 + 1,
                    step_size_stage2,
                    0 != 0,
                    &raw mut unused,
                    color_cache.as_mut_ptr(),
                    n_cache,
                    best_mbmi,
                    best_palette_color_map,
                    best_rd,
                    rate,
                    rate_tokenonly,
                    distortion,
                    skippable,
                    beat_best_rd,
                    ctx,
                    tx_type_map,
                    color_map,
                    rows * cols,
                    discount_color_cost,
                );
            }
        } else {
            let max_n_0: i32 = if colors < 8 { colors } else { 8 };
            let min_n_0: i32 = PALETTE_MIN_SIZE;
            let mut last_n_searched: i32 = min_n_0;
            perform_top_color_palette_search(
                cpi,
                x,
                mbmi,
                bsize,
                dc_mode_cost,
                data,
                top_colors.as_mut_ptr(),
                min_n_0,
                max_n_0 + 1,
                1,
                do_header_rd_based_gating,
                &raw mut last_n_searched,
                color_cache.as_mut_ptr(),
                n_cache,
                best_mbmi,
                best_palette_color_map,
                best_rd,
                rate,
                rate_tokenonly,
                distortion,
                skippable,
                beat_best_rd,
                ctx,
                tx_type_map,
                discount_color_cost,
            );
            if last_n_searched < max_n_0 {
                perform_top_color_palette_search(
                    cpi,
                    x,
                    mbmi,
                    bsize,
                    dc_mode_cost,
                    data,
                    top_colors.as_mut_ptr(),
                    max_n_0,
                    last_n_searched,
                    -1,
                    0 != 0,
                    &raw mut unused,
                    color_cache.as_mut_ptr(),
                    n_cache,
                    best_mbmi,
                    best_palette_color_map,
                    best_rd,
                    rate,
                    rate_tokenonly,
                    distortion,
                    skippable,
                    beat_best_rd,
                    ctx,
                    tx_type_map,
                    discount_color_cost,
                );
            }
            if colors == PALETTE_MIN_SIZE {
                if cfg!(debug_assertions) as i32 != 0 && !(colors == 2) {
                    crate::platform::ferrisma_assert_fail(
                        b"colors == 2\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/palette.c\0" as *const u8
                            as *const core::ffi::c_char,
                        725 as u32,
                        (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                            *b"av1_rd_pick_palette_intra_sby\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                centroids[0] = lower_bound as i16;
                centroids[1] = upper_bound as i16;
                palette_rd_y(
                    cpi,
                    x,
                    mbmi,
                    bsize,
                    dc_mode_cost,
                    data,
                    centroids.as_mut_ptr(),
                    colors,
                    color_cache.as_mut_ptr(),
                    n_cache,
                    0 != 0,
                    best_mbmi,
                    best_palette_color_map,
                    best_rd,
                    rate,
                    rate_tokenonly,
                    distortion,
                    skippable,
                    beat_best_rd,
                    ctx,
                    tx_type_map,
                    0 as *mut i32,
                    0 as *mut bool,
                    discount_color_cost,
                );
            } else {
                last_n_searched = min_n_0;
                perform_k_means_palette_search(
                    cpi,
                    x,
                    mbmi,
                    bsize,
                    dc_mode_cost,
                    data,
                    lower_bound,
                    upper_bound,
                    min_n_0,
                    max_n_0 + 1,
                    1,
                    do_header_rd_based_gating,
                    &raw mut last_n_searched,
                    color_cache.as_mut_ptr(),
                    n_cache,
                    best_mbmi,
                    best_palette_color_map,
                    best_rd,
                    rate,
                    rate_tokenonly,
                    distortion,
                    skippable,
                    beat_best_rd,
                    ctx,
                    tx_type_map,
                    color_map,
                    rows * cols,
                    discount_color_cost,
                );
                if last_n_searched < max_n_0 {
                    perform_k_means_palette_search(
                        cpi,
                        x,
                        mbmi,
                        bsize,
                        dc_mode_cost,
                        data,
                        lower_bound,
                        upper_bound,
                        max_n_0,
                        last_n_searched,
                        -1,
                        0 != 0,
                        &raw mut unused,
                        color_cache.as_mut_ptr(),
                        n_cache,
                        best_mbmi,
                        best_palette_color_map,
                        best_rd,
                        rate,
                        rate_tokenonly,
                        distortion,
                        skippable,
                        beat_best_rd,
                        ctx,
                        tx_type_map,
                        color_map,
                        rows * cols,
                        discount_color_cost,
                    );
                }
            }
        }
    }
    if (*best_mbmi).palette_mode_info.palette_size[0] as i32 > 0 {
        memcpy(
            color_map as *mut core::ffi::c_void,
            best_palette_color_map as *const core::ffi::c_void,
            ((block_width * block_height) as usize)
                .wrapping_mul(::core::mem::size_of::<u8>() as usize),
        );
    }
    *mbmi = *best_mbmi;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_rd_pick_palette_intra_sbuv"
)]
pub unsafe extern "C-unwind" fn av1_rd_pick_palette_intra_sbuv(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    dc_mode_cost: i32,
    best_palette_color_map: *mut u8,
    best_mbmi: *mut MB_MODE_INFO,
    best_rd: *mut i64,
    rate: *mut i32,
    rate_tokenonly: *mut i32,
    distortion: *mut i64,
    skippable: *mut u8,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    if cfg!(debug_assertions) as i32 != 0 && is_inter_block(mbmi) != 0 {
        crate::platform::ferrisma_assert_fail(
            b"!is_inter_block(mbmi)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8 as *const core::ffi::c_char,
            772 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"av1_rd_pick_palette_intra_sbuv\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && av1_allow_palette(
            (*cpi).common.features.allow_screen_content_tools as i32,
            (*mbmi).bsize,
        ) == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_allow_palette(cpi->common.features.allow_screen_content_tools, mbmi->bsize)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/palette.c\0" as *const u8 as *const core::ffi::c_char,
            774 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"av1_rd_pick_palette_intra_sbuv\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let pmi: *mut PALETTE_MODE_INFO = &raw mut (*mbmi).palette_mode_info;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let seq_params: *const SequenceHeader = (*cpi).common.seq_params;
    let mut this_rate: i32 = 0;
    let mut this_rd: i64 = 0;
    let mut colors_u: i32 = 0;
    let mut colors_v: i32 = 0;
    let mut colors_threshold_u: i32 = 0;
    let mut colors_threshold_v: i32 = 0;
    let mut colors_threshold: i32 = 0;
    let src_stride: i32 = (*x).plane[1].src.stride;
    let src_u: *const u8 = (*x).plane[1].src.buf;
    let src_v: *const u8 = (*x).plane[2].src.buf;
    let color_map: *mut u8 = (*xd).plane[1].color_index_map;
    let mut tokenonly_rd_stats: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut plane_block_width: i32 = 0;
    let mut plane_block_height: i32 = 0;
    let mut rows: i32 = 0;
    let mut cols: i32 = 0;
    av1_get_block_dimensions(
        bsize,
        1,
        xd,
        &raw mut plane_block_width,
        &raw mut plane_block_height,
        &raw mut rows,
        &raw mut cols,
    );
    (*mbmi).uv_mode = UV_DC_PRED as i32 as UV_PREDICTION_MODE;
    if (*seq_params).use_highbitdepth != 0 {
        let mut count_buf = core::mem::MaybeUninit::<[i32; 4096]>::uninit();
        let mut count_buf_8bit = core::mem::MaybeUninit::<[i32; 256]>::uninit();
        av1_count_colors_highbd(
            src_u,
            src_stride,
            rows,
            cols,
            (*seq_params).bit_depth as i32,
            count_buf.as_mut_ptr() as *mut i32,
            count_buf_8bit.as_mut_ptr() as *mut i32,
            &raw mut colors_threshold_u,
            &raw mut colors_u,
        );
        av1_count_colors_highbd(
            src_v,
            src_stride,
            rows,
            cols,
            (*seq_params).bit_depth as i32,
            count_buf.as_mut_ptr() as *mut i32,
            count_buf_8bit.as_mut_ptr() as *mut i32,
            &raw mut colors_threshold_v,
            &raw mut colors_v,
        );
    } else {
        let mut count_buf_0 = core::mem::MaybeUninit::<[i32; 256]>::uninit();
        av1_count_colors(
            src_u,
            src_stride,
            rows,
            cols,
            count_buf_0.as_mut_ptr() as *mut i32,
            &raw mut colors_u,
        );
        av1_count_colors(
            src_v,
            src_stride,
            rows,
            cols,
            count_buf_0.as_mut_ptr() as *mut i32,
            &raw mut colors_v,
        );
        colors_threshold_u = colors_u;
        colors_threshold_v = colors_v;
    }
    let mut color_cache: [u16; 16] = [0; 16];
    let n_cache: i32 = av1_get_palette_cache(xd, 1, color_cache.as_mut_ptr()) as i32;
    colors_threshold = if colors_threshold_u > colors_threshold_v {
        colors_threshold_u
    } else {
        colors_threshold_v
    };
    if colors_threshold > 1 && colors_threshold <= 64 {
        let mut r: i32 = 0;
        let mut c: i32 = 0;
        let mut n: i32 = 0;
        let mut i: i32 = 0;
        let mut j: i32 = 0;
        let max_itr: i32 = 50;
        let mut lb_u: i32 = 0;
        let mut ub_u: i32 = 0;
        let mut val_u: i32 = 0;
        let mut lb_v: i32 = 0;
        let mut ub_v: i32 = 0;
        let mut val_v: i32 = 0;
        let data: *mut i16 = ((*(*x).palette_buffer).kmeans_data_buf).as_mut_ptr();
        let mut centroids: [i16; 16] = [0; 16];
        let src_u16: *mut u16 = ((src_u as usize) << 1) as *mut u16;
        let src_v16: *mut u16 = ((src_v as usize) << 1) as *mut u16;
        if (*seq_params).use_highbitdepth != 0 {
            lb_u = *src_u16.offset(0) as i32;
            ub_u = *src_u16.offset(0) as i32;
            lb_v = *src_v16.offset(0) as i32;
            ub_v = *src_v16.offset(0) as i32;
        } else {
            lb_u = *src_u.offset(0) as i32;
            ub_u = *src_u.offset(0) as i32;
            lb_v = *src_v.offset(0) as i32;
            ub_v = *src_v.offset(0) as i32;
        }
        r = 0;
        while r < rows {
            c = 0;
            while c < cols {
                if (*seq_params).use_highbitdepth != 0 {
                    val_u = *src_u16.offset((r * src_stride + c) as isize) as i32;
                    val_v = *src_v16.offset((r * src_stride + c) as isize) as i32;
                    *data.offset(((r * cols + c) * 2) as isize) = val_u as i16;
                    *data.offset(((r * cols + c) * 2 + 1) as isize) = val_v as i16;
                } else {
                    val_u = *src_u.offset((r * src_stride + c) as isize) as i32;
                    val_v = *src_v.offset((r * src_stride + c) as isize) as i32;
                    *data.offset(((r * cols + c) * 2) as isize) = val_u as i16;
                    *data.offset(((r * cols + c) * 2 + 1) as isize) = val_v as i16;
                }
                if val_u < lb_u {
                    lb_u = val_u;
                } else if val_u > ub_u {
                    ub_u = val_u;
                }
                if val_v < lb_v {
                    lb_v = val_v;
                } else if val_v > ub_v {
                    ub_v = val_v;
                }
                c += 1;
            }
            r += 1;
        }
        let colors: i32 = if colors_u > colors_v {
            colors_u
        } else {
            colors_v
        };
        let max_colors: i32 = if colors > PALETTE_MAX_SIZE {
            PALETTE_MAX_SIZE
        } else {
            colors
        };
        let mut current_block_95: u64;
        n = PALETTE_MIN_SIZE;
        while n <= max_colors {
            i = 0;
            while i < n {
                centroids[(i * 2) as usize] = (lb_u + (2 * i + 1) * (ub_u - lb_u) / n / 2) as i16;
                centroids[(i * 2 + 1) as usize] =
                    (lb_v + (2 * i + 1) * (ub_v - lb_v) / n / 2) as i16;
                i += 1;
            }
            av1_k_means(
                data,
                centroids.as_mut_ptr(),
                color_map,
                rows * cols,
                n,
                2,
                max_itr,
            );
            optimize_palette_colors(
                color_cache.as_mut_ptr(),
                n_cache,
                n,
                2,
                centroids.as_mut_ptr(),
                (*(*cpi).common.seq_params).bit_depth as i32,
            );
            i = 0;
            while i < 2 * (n - 1) {
                let mut min_idx: i32 = i;
                let mut min_val: i32 = centroids[i as usize] as i32;
                j = i + 2;
                while j < 2 * n {
                    if (centroids[j as usize] as i32) < min_val {
                        min_val = centroids[j as usize] as i32;
                        min_idx = j;
                    }
                    j += 2;
                }
                if min_idx != i {
                    let temp_u: i32 = centroids[i as usize] as i32;
                    let temp_v: i32 = centroids[(i + 1) as usize] as i32;
                    centroids[i as usize] = centroids[min_idx as usize];
                    centroids[(i + 1) as usize] = centroids[(min_idx + 1) as usize];
                    centroids[min_idx as usize] = temp_u as i16;
                    centroids[(min_idx + 1) as usize] = temp_v as i16;
                }
                i += 2;
            }
            av1_calc_indices(data, centroids.as_mut_ptr(), color_map, rows * cols, n, 2);
            extend_palette_color_map(color_map, cols, rows, plane_block_width, plane_block_height);
            (*pmi).palette_size[1] = n as u8;
            i = 1;
            while i < 3 {
                j = 0;
                while j < n {
                    if (*seq_params).use_highbitdepth != 0 {
                        (*pmi).palette_colors[(i * PALETTE_MAX_SIZE + j) as usize] =
                            clip_pixel_highbd(
                                centroids[(j * 2 + i - 1) as usize] as i32,
                                (*seq_params).bit_depth as i32,
                            );
                    } else {
                        (*pmi).palette_colors[(i * PALETTE_MAX_SIZE + j) as usize] =
                            clip_pixel(centroids[(j * 2 + i - 1) as usize] as i32) as u16;
                    }
                    j += 1;
                }
                i += 1;
            }
            if (*cpi).sf.intra_sf.early_term_chroma_palette_size_search != 0 {
                let palette_mode_rate: i32 =
                    intra_mode_info_cost_uv(cpi, x, mbmi, bsize, dc_mode_cost) as i32;
                let header_rd: i64 =
                    (palette_mode_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                        + (0 * (1 << RDDIV_BITS)) as i64;
                if header_rd >= *best_rd {
                    break;
                }
                av1_txfm_uvrd(cpi, x, &raw mut tokenonly_rd_stats, bsize, *best_rd);
                if tokenonly_rd_stats.rate == i32::MAX {
                    current_block_95 = 0;
                } else {
                    this_rate = tokenonly_rd_stats.rate + palette_mode_rate;
                    current_block_95 = 1;
                }
            } else {
                av1_txfm_uvrd(cpi, x, &raw mut tokenonly_rd_stats, bsize, *best_rd);
                if tokenonly_rd_stats.rate == i32::MAX {
                    current_block_95 = 0;
                } else {
                    this_rate = tokenonly_rd_stats.rate
                        + intra_mode_info_cost_uv(cpi, x, mbmi, bsize, dc_mode_cost);
                    current_block_95 = 1;
                }
            }
            match current_block_95 {
                1 => {
                    this_rd = (this_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                        + tokenonly_rd_stats.dist * (1 << RDDIV_BITS) as i64;
                    if this_rd < *best_rd {
                        *best_rd = this_rd;
                        *best_mbmi = *mbmi;
                        memcpy(
                            best_palette_color_map as *mut core::ffi::c_void,
                            color_map as *const core::ffi::c_void,
                            ((plane_block_width * plane_block_height) as usize)
                                .wrapping_mul(::core::mem::size_of::<u8>() as usize),
                        );
                        *rate = this_rate;
                        *distortion = tokenonly_rd_stats.dist;
                        *rate_tokenonly = tokenonly_rd_stats.rate;
                        *skippable = tokenonly_rd_stats.skip_txfm;
                    }
                }
                _ => {}
            }
            n += 1;
        }
    }
    if (*best_mbmi).palette_mode_info.palette_size[1] as i32 > 0 {
        memcpy(
            color_map as *mut core::ffi::c_void,
            best_palette_color_map as *const core::ffi::c_void,
            ((plane_block_width * plane_block_height) as usize)
                .wrapping_mul(::core::mem::size_of::<u8>() as usize),
        );
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_restore_uv_color_map"
)]
pub unsafe extern "C-unwind" fn av1_restore_uv_color_map(cpi: *const AV1_COMP, x: *mut MACROBLOCK) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let pmi: *mut PALETTE_MODE_INFO = &raw mut (*mbmi).palette_mode_info;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let src_stride: i32 = (*x).plane[1].src.stride;
    let src_u: *const u8 = (*x).plane[1].src.buf;
    let src_v: *const u8 = (*x).plane[2].src.buf;
    let data: *mut i16 = ((*(*x).palette_buffer).kmeans_data_buf).as_mut_ptr();
    let mut centroids: [i16; 16] = [0; 16];
    let color_map: *mut u8 = (*xd).plane[1].color_index_map;
    let mut r: i32 = 0;
    let mut c: i32 = 0;
    let src_u16: *const u16 = ((src_u as usize) << 1) as *mut u16;
    let src_v16: *const u16 = ((src_v as usize) << 1) as *mut u16;
    let mut plane_block_width: i32 = 0;
    let mut plane_block_height: i32 = 0;
    let mut rows: i32 = 0;
    let mut cols: i32 = 0;
    av1_get_block_dimensions(
        bsize,
        1,
        xd,
        &raw mut plane_block_width,
        &raw mut plane_block_height,
        &raw mut rows,
        &raw mut cols,
    );
    r = 0;
    while r < rows {
        c = 0;
        while c < cols {
            if (*(*cpi).common.seq_params).use_highbitdepth != 0 {
                *data.offset(((r * cols + c) * 2) as isize) =
                    *src_u16.offset((r * src_stride + c) as isize) as i16;
                *data.offset(((r * cols + c) * 2 + 1) as isize) =
                    *src_v16.offset((r * src_stride + c) as isize) as i16;
            } else {
                *data.offset(((r * cols + c) * 2) as isize) =
                    *src_u.offset((r * src_stride + c) as isize) as i16;
                *data.offset(((r * cols + c) * 2 + 1) as isize) =
                    *src_v.offset((r * src_stride + c) as isize) as i16;
            }
            c += 1;
        }
        r += 1;
    }
    r = 1;
    while r < 3 {
        c = 0;
        while c < (*pmi).palette_size[1] as i32 {
            centroids[(c * 2 + r - 1) as usize] =
                (*pmi).palette_colors[(r * PALETTE_MAX_SIZE + c) as usize] as i16;
            c += 1;
        }
        r += 1;
    }
    av1_calc_indices(
        data,
        centroids.as_mut_ptr(),
        color_map,
        rows * cols,
        (*pmi).palette_size[1] as i32,
        2,
    );
    extend_palette_color_map(color_map, cols, rows, plane_block_width, plane_block_height);
}
#[inline]
unsafe extern "C-unwind" fn write_uniform_cost(n: i32, v: i32) -> i32 {
    let l: i32 = get_unsigned_bits(n as u32) as i32;
    let m: i32 = (1 << l) - n;
    if l == 0 {
        return 0;
    }
    if v < m {
        return (l - 1) * (1 << AV1_PROB_COST_SHIFT);
    } else {
        return l * (1 << AV1_PROB_COST_SHIFT);
    };
}
#[inline]
unsafe extern "C-unwind" fn intra_mode_info_cost_y(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    mbmi: *const MB_MODE_INFO,
    bsize: BLOCK_SIZE,
    mode_cost: i32,
    discount_color_cost: i32,
) -> i32 {
    let mut total_rate: i32 = mode_cost;
    let mode_costs: *const ModeCosts = &(*x).mode_costs;
    let use_palette: i32 = ((*mbmi).palette_mode_info.palette_size[0] as i32 > 0) as i32;
    let use_filter_intra: i32 = (*mbmi).filter_intra_mode_info.use_filter_intra as i32;
    let use_intrabc: i32 = (*mbmi).use_intrabc() as i32;
    if cfg!(debug_assertions) as i32 != 0
        && !(((*mbmi).mode as i32 != DC_PRED as i32) as i32
            + use_palette
            + use_intrabc
            + use_filter_intra
            <= 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"((mbmi->mode != DC_PRED) + use_palette + use_intrabc + use_filter_intra) <= 1\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            516 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"intra_mode_info_cost_y\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let try_palette: i32 = av1_allow_palette(
        (*cpi).common.features.allow_screen_content_tools as i32,
        (*mbmi).bsize,
    ) as i32;
    if try_palette != 0 && (*mbmi).mode as i32 == DC_PRED as i32 {
        let xd: *const MACROBLOCKD = &(*x).e_mbd;
        let bsize_ctx: i32 = av1_get_palette_bsize_ctx(bsize) as i32;
        let mode_ctx: i32 = av1_get_palette_mode_ctx(xd) as i32;
        total_rate += (*mode_costs).palette_y_mode_cost[bsize_ctx as usize][mode_ctx as usize]
            [use_palette as usize];
        if use_palette != 0 {
            let color_map: *const u8 = (*xd).plane[0].color_index_map;
            let mut block_width: i32 = 0;
            let mut block_height: i32 = 0;
            let mut rows: i32 = 0;
            let mut cols: i32 = 0;
            av1_get_block_dimensions(
                bsize,
                0,
                xd,
                &raw mut block_width,
                &raw mut block_height,
                &raw mut rows,
                &raw mut cols,
            );
            let plt_size: i32 = (*mbmi).palette_mode_info.palette_size[0] as i32;
            let mut palette_mode_cost: i32 = (*mode_costs).palette_y_size_cost[bsize_ctx as usize]
                [(plt_size - PALETTE_MIN_SIZE) as usize]
                + write_uniform_cost(plt_size, *color_map.offset(0) as i32);
            let mut color_cache: [u16; 16] = [0; 16];
            let n_cache: i32 = av1_get_palette_cache(xd, 0, color_cache.as_mut_ptr()) as i32;
            palette_mode_cost += av1_palette_color_cost_y(
                &(*mbmi).palette_mode_info,
                color_cache.as_mut_ptr(),
                n_cache,
                (*(*cpi).common.seq_params).bit_depth as i32,
            );
            if discount_color_cost == 0 {
                palette_mode_cost += av1_cost_color_map(
                    x,
                    0,
                    bsize,
                    (*mbmi).tx_size,
                    PALETTE_MAP as i32 as COLOR_MAP_TYPE,
                );
            }
            total_rate += palette_mode_cost;
        }
    }
    if av1_filter_intra_allowed(&(*cpi).common, mbmi) != 0 {
        total_rate +=
            (*mode_costs).filter_intra_cost[(*mbmi).bsize as usize][use_filter_intra as usize];
        if use_filter_intra != 0 {
            total_rate += (*mode_costs).filter_intra_mode_cost
                [(*mbmi).filter_intra_mode_info.filter_intra_mode as usize];
        }
    }
    if av1_is_directional_mode((*mbmi).mode) != 0 {
        if av1_use_angle_delta(bsize) != 0 {
            total_rate += (*mode_costs).angle_delta_cost
                [((*mbmi).mode as i32 - V_PRED as i32) as usize][(MAX_ANGLE_DELTA
                + (*mbmi).angle_delta[PLANE_TYPE_Y as i32 as usize] as i32)
                as usize];
        }
    }
    if av1_allow_intrabc(&(*cpi).common) != 0 {
        total_rate += (*mode_costs).intrabc_cost[use_intrabc as usize];
    }
    return total_rate;
}
#[inline]
unsafe extern "C-unwind" fn intra_mode_info_cost_uv(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    mbmi: *const MB_MODE_INFO,
    bsize: BLOCK_SIZE,
    mode_cost: i32,
) -> i32 {
    let mut total_rate: i32 = mode_cost;
    let mode_costs: *const ModeCosts = &(*x).mode_costs;
    let use_palette: i32 = ((*mbmi).palette_mode_info.palette_size[1] as i32 > 0) as i32;
    let uv_mode: UV_PREDICTION_MODE = (*mbmi).uv_mode;
    if cfg!(debug_assertions) as i32 != 0
        && !((uv_mode as i32 != UV_DC_PRED as i32) as i32
            + use_palette
            + (*mbmi).use_intrabc() as i32
            <= 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"((uv_mode != UV_DC_PRED) + use_palette + mbmi->use_intrabc) <= 1\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            581 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"intra_mode_info_cost_uv\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let try_palette: i32 = av1_allow_palette(
        (*cpi).common.features.allow_screen_content_tools as i32,
        (*mbmi).bsize,
    ) as i32;
    if try_palette != 0 && uv_mode as i32 == UV_DC_PRED as i32 {
        let pmi: *const PALETTE_MODE_INFO = &(*mbmi).palette_mode_info;
        total_rate += (*mode_costs).palette_uv_mode_cost
            [((*pmi).palette_size[0] as i32 > 0) as i32 as usize][use_palette as usize];
        if use_palette != 0 {
            let bsize_ctx: i32 = av1_get_palette_bsize_ctx(bsize) as i32;
            let plt_size: i32 = (*pmi).palette_size[1] as i32;
            let xd: *const MACROBLOCKD = &(*x).e_mbd;
            let color_map: *const u8 = (*xd).plane[1].color_index_map;
            let mut palette_mode_cost: i32 = (*mode_costs).palette_uv_size_cost[bsize_ctx as usize]
                [(plt_size - PALETTE_MIN_SIZE) as usize]
                + write_uniform_cost(plt_size, *color_map.offset(0) as i32);
            let mut color_cache: [u16; 16] = [0; 16];
            let n_cache: i32 = av1_get_palette_cache(xd, 1, color_cache.as_mut_ptr()) as i32;
            palette_mode_cost += av1_palette_color_cost_uv(
                pmi,
                color_cache.as_mut_ptr(),
                n_cache,
                (*(*cpi).common.seq_params).bit_depth as i32,
            );
            palette_mode_cost += av1_cost_color_map(
                x,
                1,
                bsize,
                (*mbmi).tx_size,
                PALETTE_MAP as i32 as COLOR_MAP_TYPE,
            );
            total_rate += palette_mode_cost;
        }
    }
    let intra_mode: PREDICTION_MODE = get_uv_mode(uv_mode) as PREDICTION_MODE;
    if av1_is_directional_mode(intra_mode) != 0 {
        if av1_use_angle_delta(bsize) != 0 {
            total_rate +=
                (*mode_costs).angle_delta_cost[(intra_mode as i32 - V_PRED as i32) as usize]
                    [((*mbmi).angle_delta[PLANE_TYPE_UV as i32 as usize] as i32 + MAX_ANGLE_DELTA)
                        as usize];
        }
    }
    return total_rate;
}
#[inline]
unsafe extern "C-unwind" fn lcg_rand16(state: *mut u32) -> u32 {
    return (lcg_next(state))
        .wrapping_div(65536 as u32)
        .wrapping_rem(32768 as u32);
}
#[inline]
unsafe extern "C-unwind" fn tx_size_cost(
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !(bsize as i32 == (**((*x).e_mbd.mi).offset(0)).bsize as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"bsize == x->e_mbd.mi[0]->bsize\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.h\0" as *const u8 as *const core::ffi::c_char,
            38 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"tx_size_cost\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*x).txfm_search_params.tx_mode_search_type as i32 != TX_MODE_SELECT as i32
        || block_signals_txsize(bsize) == 0
    {
        return 0;
    }
    let tx_size_cat: i32 = bsize_to_tx_size_cat(bsize) as i32;
    let depth: i32 = tx_size_to_depth(tx_size, bsize) as i32;
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let tx_size_ctx: i32 = get_tx_size_context(xd) as i32;
    return (*x).mode_costs.tx_size_cost[tx_size_cat as usize][tx_size_ctx as usize]
        [depth as usize];
}
unsafe extern "C-unwind" fn calc_dist_dim1(p1: *const i16, p2: *const i16) -> i32 {
    return abs(*p1.offset(0) as i32 - *p2.offset(0) as i32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_calc_indices_dim1_c"
)]
pub unsafe extern "C-unwind" fn av1_calc_indices_dim1_c(
    data: *const i16,
    centroids: *const i16,
    indices: *mut u8,
    dist: *mut i64,
    n: i32,
    k: i32,
) {
    if !dist.is_null() {
        *dist = 0 as i64;
    }
    let mut i: i32 = 0;
    while i < n {
        let mut min_dist: i32 =
            calc_dist_dim1(data.offset((i * AV1_K_MEANS_DIM) as isize), centroids);
        *indices.offset(i as isize) = 0 as u8;
        let mut j: i32 = 1;
        while j < k {
            let this_dist: i32 = calc_dist_dim1(
                data.offset((i * AV1_K_MEANS_DIM) as isize),
                centroids.offset((j * AV1_K_MEANS_DIM) as isize),
            ) as i32;
            if this_dist < min_dist {
                min_dist = this_dist;
                *indices.offset(i as isize) = j as u8;
            }
            j += 1;
        }
        if !dist.is_null() {
            *dist += (min_dist * min_dist) as i64;
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn calc_centroids_dim1(
    data: *const i16,
    centroids: *mut i16,
    indices: *const u8,
    n: i32,
    k: i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut count: [i32; 8] = [0; 8];
    let mut centroids_sum: [i32; 8] = [0; 8];
    let mut rand_state: u32 = *data.offset(0) as u32;
    if cfg!(debug_assertions) as i32 != 0 && !(n <= 32768) {
        crate::platform::ferrisma_assert_fail(
            b"n <= 32768\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/k_means_template.h\0" as *const u8
                as *const core::ffi::c_char,
            79 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"calc_centroids_dim1\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    memset(
        centroids_sum.as_mut_ptr() as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<i32>() as usize)
            .wrapping_mul(k as usize)
            .wrapping_mul(AV1_K_MEANS_DIM as usize),
    );
    i = 0;
    while i < n {
        let index: i32 = *indices.offset(i as isize) as i32;
        if cfg!(debug_assertions) as i32 != 0 && !(index < k) {
            crate::platform::ferrisma_assert_fail(
                b"index < k\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/k_means_template.h\0" as *const u8
                    as *const core::ffi::c_char,
                84 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"calc_centroids_dim1\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        count[index as usize] += 1;
        j = 0;
        while j < AV1_K_MEANS_DIM {
            centroids_sum[(index * AV1_K_MEANS_DIM + j) as usize] +=
                *data.offset((i * AV1_K_MEANS_DIM + j) as isize) as i32;
            j += 1;
        }
        i += 1;
    }
    i = 0;
    while i < k {
        if count[i as usize] == 0 {
            memcpy(
                centroids.offset((i * AV1_K_MEANS_DIM) as isize) as *mut core::ffi::c_void,
                data.offset(
                    (lcg_rand16(&raw mut rand_state))
                        .wrapping_rem(n as u32)
                        .wrapping_mul(AV1_K_MEANS_DIM as u32) as isize,
                ) as *const core::ffi::c_void,
                (::core::mem::size_of::<i16>() as usize).wrapping_mul(AV1_K_MEANS_DIM as usize),
            );
        } else {
            j = 0;
            while j < AV1_K_MEANS_DIM {
                *centroids.offset((i * AV1_K_MEANS_DIM + j) as isize) =
                    ((centroids_sum[(i * 1 + j) as usize] + (count[i as usize] >> 1))
                        / count[i as usize]) as i16;
                j += 1;
            }
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_k_means_dim1")]
pub unsafe extern "C-unwind" fn av1_k_means_dim1(
    data: *const i16,
    centroids: *mut i16,
    indices: *mut u8,
    n: i32,
    k: i32,
    max_itr: i32,
) {
    let mut centroids_tmp: [i16; 8] = [0; 8];
    let mut indices_tmp = core::mem::MaybeUninit::<[u8; 4096]>::uninit();
    let meta_centroids: [*mut i16; 2] = [centroids, centroids_tmp.as_mut_ptr()];
    let meta_indices: [*mut u8; 2] = [indices, indices_tmp.as_mut_ptr() as *mut u8];
    let mut i: i32 = 0;
    let mut l: i32 = 0;
    let mut prev_l: i32 = 0;
    let mut best_l: i32 = 0;
    let mut this_dist: i64 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !(n <= 64 * 64) {
        crate::platform::ferrisma_assert_fail(
            b"n <= MAX_PALETTE_BLOCK_WIDTH * MAX_PALETTE_BLOCK_HEIGHT\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/k_means_template.h\0" as *const u8
                as *const core::ffi::c_char,
            115 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_k_means_dim1\0"))
                .as_ptr(),
        );
    } else {
    };
    av1_calc_indices_dim1_c(data, centroids, indices, &raw mut this_dist, n, k);
    i = 0;
    while i < max_itr {
        let prev_dist: i64 = this_dist;
        prev_l = l;
        l = if l == 1 { 0 } else { 1 };
        calc_centroids_dim1(
            data,
            meta_centroids[l as usize],
            meta_indices[prev_l as usize],
            n,
            k,
        );
        if memcmp(
            meta_centroids[l as usize] as *const core::ffi::c_void,
            meta_centroids[prev_l as usize] as *const core::ffi::c_void,
            (::core::mem::size_of::<i16>() as usize)
                .wrapping_mul(k as usize)
                .wrapping_mul(AV1_K_MEANS_DIM as usize),
        ) == 0
        {
            break;
        }
        av1_calc_indices_dim1_c(
            data,
            meta_centroids[l as usize],
            meta_indices[l as usize],
            &raw mut this_dist,
            n,
            k,
        );
        if this_dist > prev_dist {
            best_l = prev_l;
            break;
        } else {
            i += 1;
        }
    }
    if i == max_itr {
        best_l = l;
    }
    if best_l != 0 {
        memcpy(
            centroids as *mut core::ffi::c_void,
            meta_centroids[1] as *const core::ffi::c_void,
            (::core::mem::size_of::<i16>() as usize)
                .wrapping_mul(k as usize)
                .wrapping_mul(AV1_K_MEANS_DIM as usize),
        );
        memcpy(
            indices as *mut core::ffi::c_void,
            meta_indices[1] as *const core::ffi::c_void,
            (::core::mem::size_of::<u8>() as usize).wrapping_mul(n as usize),
        );
    }
}
unsafe extern "C-unwind" fn calc_dist_dim2(p1: *const i16, p2: *const i16) -> i32 {
    let mut dist: i32 = 0;
    let mut i: i32 = 0;
    while i < AV1_K_MEANS_DIM_0 {
        let diff: i32 = *p1.offset(i as isize) as i32 - *p2.offset(i as isize) as i32;
        dist += diff * diff;
        i += 1;
    }
    return dist;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_calc_indices_dim2_c"
)]
pub unsafe extern "C-unwind" fn av1_calc_indices_dim2_c(
    data: *const i16,
    centroids: *const i16,
    indices: *mut u8,
    dist: *mut i64,
    n: i32,
    k: i32,
) {
    if !dist.is_null() {
        *dist = 0 as i64;
    }
    let mut i: i32 = 0;
    while i < n {
        let mut min_dist: i32 =
            calc_dist_dim2(data.offset((i * AV1_K_MEANS_DIM_0) as isize), centroids);
        *indices.offset(i as isize) = 0 as u8;
        let mut j: i32 = 1;
        while j < k {
            let this_dist: i32 = calc_dist_dim2(
                data.offset((i * AV1_K_MEANS_DIM_0) as isize),
                centroids.offset((j * AV1_K_MEANS_DIM_0) as isize),
            ) as i32;
            if this_dist < min_dist {
                min_dist = this_dist;
                *indices.offset(i as isize) = j as u8;
            }
            j += 1;
        }
        if !dist.is_null() {
            *dist += min_dist as i64;
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn calc_centroids_dim2(
    data: *const i16,
    centroids: *mut i16,
    indices: *const u8,
    n: i32,
    k: i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut count: [i32; 8] = [0; 8];
    let mut centroids_sum: [i32; 16] = [0; 16];
    let mut rand_state: u32 = *data.offset(0) as u32;
    if cfg!(debug_assertions) as i32 != 0 && !(n <= 32768) {
        crate::platform::ferrisma_assert_fail(
            b"n <= 32768\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/k_means_template.h\0" as *const u8
                as *const core::ffi::c_char,
            79 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"calc_centroids_dim2\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    memset(
        centroids_sum.as_mut_ptr() as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<i32>() as usize)
            .wrapping_mul(k as usize)
            .wrapping_mul(AV1_K_MEANS_DIM_0 as usize),
    );
    i = 0;
    while i < n {
        let index: i32 = *indices.offset(i as isize) as i32;
        if cfg!(debug_assertions) as i32 != 0 && !(index < k) {
            crate::platform::ferrisma_assert_fail(
                b"index < k\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/k_means_template.h\0" as *const u8
                    as *const core::ffi::c_char,
                84 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"calc_centroids_dim2\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        count[index as usize] += 1;
        j = 0;
        while j < AV1_K_MEANS_DIM_0 {
            centroids_sum[(index * AV1_K_MEANS_DIM_0 + j) as usize] +=
                *data.offset((i * AV1_K_MEANS_DIM_0 + j) as isize) as i32;
            j += 1;
        }
        i += 1;
    }
    i = 0;
    while i < k {
        if count[i as usize] == 0 {
            memcpy(
                centroids.offset((i * AV1_K_MEANS_DIM_0) as isize) as *mut core::ffi::c_void,
                data.offset(
                    (lcg_rand16(&raw mut rand_state))
                        .wrapping_rem(n as u32)
                        .wrapping_mul(AV1_K_MEANS_DIM_0 as u32) as isize,
                ) as *const core::ffi::c_void,
                (::core::mem::size_of::<i16>() as usize).wrapping_mul(AV1_K_MEANS_DIM_0 as usize),
            );
        } else {
            j = 0;
            while j < AV1_K_MEANS_DIM_0 {
                *centroids.offset((i * AV1_K_MEANS_DIM_0 + j) as isize) =
                    ((centroids_sum[(i * 2 + j) as usize] + (count[i as usize] >> 1))
                        / count[i as usize]) as i16;
                j += 1;
            }
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_k_means_dim2")]
pub unsafe extern "C-unwind" fn av1_k_means_dim2(
    data: *const i16,
    centroids: *mut i16,
    indices: *mut u8,
    n: i32,
    k: i32,
    max_itr: i32,
) {
    let mut centroids_tmp: [i16; 16] = [0; 16];
    let mut indices_tmp = core::mem::MaybeUninit::<[u8; 4096]>::uninit();
    let meta_centroids: [*mut i16; 2] = [centroids, centroids_tmp.as_mut_ptr()];
    let meta_indices: [*mut u8; 2] = [indices, indices_tmp.as_mut_ptr() as *mut u8];
    let mut i: i32 = 0;
    let mut l: i32 = 0;
    let mut prev_l: i32 = 0;
    let mut best_l: i32 = 0;
    let mut this_dist: i64 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !(n <= 64 * 64) {
        crate::platform::ferrisma_assert_fail(
            b"n <= MAX_PALETTE_BLOCK_WIDTH * MAX_PALETTE_BLOCK_HEIGHT\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/k_means_template.h\0" as *const u8
                as *const core::ffi::c_char,
            115 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_k_means_dim2\0"))
                .as_ptr(),
        );
    } else {
    };
    av1_calc_indices_dim2_c(data, centroids, indices, &raw mut this_dist, n, k);
    i = 0;
    while i < max_itr {
        let prev_dist: i64 = this_dist;
        prev_l = l;
        l = if l == 1 { 0 } else { 1 };
        calc_centroids_dim2(
            data,
            meta_centroids[l as usize],
            meta_indices[prev_l as usize],
            n,
            k,
        );
        if memcmp(
            meta_centroids[l as usize] as *const core::ffi::c_void,
            meta_centroids[prev_l as usize] as *const core::ffi::c_void,
            (::core::mem::size_of::<i16>() as usize)
                .wrapping_mul(k as usize)
                .wrapping_mul(AV1_K_MEANS_DIM_0 as usize),
        ) == 0
        {
            break;
        }
        av1_calc_indices_dim2_c(
            data,
            meta_centroids[l as usize],
            meta_indices[l as usize],
            &raw mut this_dist,
            n,
            k,
        );
        if this_dist > prev_dist {
            best_l = prev_l;
            break;
        } else {
            i += 1;
        }
    }
    if i == max_itr {
        best_l = l;
    }
    if best_l != 0 {
        memcpy(
            centroids as *mut core::ffi::c_void,
            meta_centroids[1] as *const core::ffi::c_void,
            (::core::mem::size_of::<i16>() as usize)
                .wrapping_mul(k as usize)
                .wrapping_mul(AV1_K_MEANS_DIM_0 as usize),
        );
        memcpy(
            indices as *mut core::ffi::c_void,
            meta_indices[1] as *const core::ffi::c_void,
            (::core::mem::size_of::<u8>() as usize).wrapping_mul(n as usize),
        );
    }
}
