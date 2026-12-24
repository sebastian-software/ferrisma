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

// Ported from upstream/aom/av1/encoder/intra_mode_search.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::avg::aom_satd_c;
use crate::av1::common::av1_rtcd::av1_nn_predict;
use crate::av1::common::blockd::{av1_above_block_mode, av1_left_block_mode};
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::pred_common::av1_get_palette_cache;
use crate::av1::common::reconintra::av1_predict_intra_block_facade;
use crate::av1::encoder::encodeframe::av1_get_perpixel_variance_facade;
use crate::av1::encoder::encodemb::{av1_encode_intra_block_plane, av1_subtract_block};
use crate::av1::encoder::hybrid_fwd_txfm::av1_quick_txfm;
use crate::av1::encoder::palette::{
    av1_palette_color_cost_uv, av1_palette_color_cost_y, av1_rd_pick_palette_intra_sbuv,
    av1_rd_pick_palette_intra_sby,
};
use crate::av1::encoder::tokenize::av1_cost_color_map;
use crate::av1::encoder::tx_search::{
    av1_pick_uniform_tx_size_type_yrd, av1_txfm_rd_in_plane, av1_txfm_uvrd,
};
use crate::av1::encoder::types::*;
use crate::platform::libm::log1p;
use crate::types::*;
use libc::{abs, memcpy, memmove, memset};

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
static mi_size_wide: [u8; 22] = [
    1, 1, 2, 2, 2, 4, 4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 1, 4, 2, 8, 4, 16,
];
static mi_size_high: [u8; 22] = [
    1, 2, 1, 2, 4, 2, 4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 4, 1, 8, 2, 16, 4,
];
static block_size_wide: [u8; 22] = [
    4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64, 128, 128, 4, 16, 8, 32, 16, 64,
];
static block_size_high: [u8; 22] = [
    4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 64, 32, 64, 128, 64, 128, 16, 4, 32, 8, 64, 16,
];
static size_group_lookup: [u8; 22] = [
    0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 0, 0, 1, 1, 2, 2,
];
static num_pels_log2_lookup: [u8; 22] = [
    4, 5, 5, 6, 7, 7, 8, 9, 9, 10, 11, 11, 12, 13, 13, 14, 6, 6, 8, 8, 10, 10,
];
static max_txsize_lookup: [TX_SIZE; 22] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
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
static tx_size_wide_unit: [i32; 19] = [1, 2, 4, 8, 16, 1, 2, 2, 4, 4, 8, 8, 16, 1, 4, 2, 8, 4, 16];
static tx_size_high_unit: [i32; 19] = [1, 2, 4, 8, 16, 2, 1, 4, 2, 8, 4, 16, 8, 4, 1, 8, 2, 16, 4];
static tx_size_2d: [i32; 20] = [
    16, 64, 256, 1024, 4096, 32, 32, 128, 128, 512, 512, 2048, 2048, 64, 64, 256, 256, 1024, 1024,
    0,
];
static txsize_sqr_up_map: [TX_SIZE; 19] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
];
static intra_mode_context: [i32; 13] = [0, 1, 2, 3, 4, 4, 4, 4, 3, 0, 1, 2, 0];
#[inline]
unsafe extern "C-unwind" fn get_unsigned_bits(num_values: u32) -> i32 {
    return if num_values > 0 as u32 {
        get_msb(num_values) + 1
    } else {
        0
    };
}
#[inline]
extern "C-unwind" fn is_inter_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= INTER_MODE_START as i32 && (mode as i32) < INTER_MODE_END as i32)
        as i32;
}
#[inline]
extern "C-unwind" fn have_newmv_in_inter_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 == NEWMV as i32
        || mode as i32 == NEW_NEWMV as i32
        || mode as i32 == NEAREST_NEWMV as i32
        || mode as i32 == NEW_NEARESTMV as i32
        || mode as i32 == NEAR_NEWMV as i32
        || mode as i32 == NEW_NEARMV as i32) as i32;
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
unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        1
    } else {
        0
    };
}
#[inline]
unsafe extern "C-unwind" fn get_bit_depth_info(xd: *const MACROBLOCKD) -> BitDepthInfo {
    let mut bit_depth_info: BitDepthInfo = BitDepthInfo {
        bit_depth: 0,
        use_highbitdepth_buf: 0,
    };
    bit_depth_info.bit_depth = (*xd).bd;
    bit_depth_info.use_highbitdepth_buf = is_cur_buf_hbd(xd);
    if cfg!(debug_assertions) as i32 != 0
        && !(bit_depth_info.use_highbitdepth_buf != 0 || bit_depth_info.bit_depth == 8)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(!bit_depth_info.use_highbitdepth_buf, bit_depth_info.bit_depth == 8)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            972 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"get_bit_depth_info\0"))
                .as_ptr(),
        );
    } else {
    };
    return bit_depth_info;
}
#[inline]
extern "C-unwind" fn block_signals_txsize(bsize: BLOCK_SIZE) -> i32 {
    return (bsize as i32 > BLOCK_4X4 as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_plane_block_size(
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) -> BLOCK_SIZE {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1194 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_x >= 0 && subsampling_x < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_x >= 0 && subsampling_x < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1195 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_y >= 0 && subsampling_y < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_y >= 0 && subsampling_y < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1196 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return av1_ss_size_lookup[bsize as usize][subsampling_x as usize][subsampling_y as usize];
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
extern "C-unwind" fn av1_get_adjusted_tx_size(tx_size: TX_SIZE) -> TX_SIZE {
    match tx_size as i32 {
        4 | 12 | 11 => return TX_32X32 as i32 as TX_SIZE,
        18 => return TX_32X16 as i32 as TX_SIZE,
        17 => return TX_16X32 as i32 as TX_SIZE,
        _ => return tx_size,
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_get_max_uv_txsize(
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) -> TX_SIZE {
    let plane_bsize: BLOCK_SIZE =
        get_plane_block_size(bsize, subsampling_x, subsampling_y) as BLOCK_SIZE;
    if cfg!(debug_assertions) as i32 != 0 && !((plane_bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"plane_bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1381 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_get_max_uv_txsize\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let uv_tx: TX_SIZE = max_txsize_rect_lookup[plane_bsize as usize];
    return av1_get_adjusted_tx_size(uv_tx);
}
#[inline]
unsafe extern "C-unwind" fn av1_get_tx_size(plane: i32, xd: *const MACROBLOCKD) -> TX_SIZE {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    if (*xd).lossless[(*mbmi).segment_id() as usize] != 0 {
        return TX_4X4 as i32 as TX_SIZE;
    }
    if plane == 0 {
        return (*mbmi).tx_size;
    }
    let pd: *const MACROBLOCKD_PLANE =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const MACROBLOCKD_PLANE;
    return av1_get_max_uv_txsize((*mbmi).bsize, (*pd).subsampling_x, (*pd).subsampling_y);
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
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
unsafe extern "C-unwind" fn max_block_wide(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8 as *const core::ffi::c_char,
            1569 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"max_block_wide\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut max_blocks_wide: i32 = block_size_wide[bsize as usize] as i32;
    if (*xd).mb_to_right_edge < 0 {
        let pd: *const macroblockd_plane =
            &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
        max_blocks_wide += (*xd).mb_to_right_edge >> 3 + (*pd).subsampling_x;
    }
    return max_blocks_wide >> MI_SIZE_LOG2;
}
#[inline]
unsafe extern "C-unwind" fn max_block_high(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    let mut max_blocks_high: i32 = block_size_high[bsize as usize] as i32;
    if (*xd).mb_to_bottom_edge < 0 {
        let pd: *const macroblockd_plane =
            &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
        max_blocks_high += (*xd).mb_to_bottom_edge >> 3 + (*pd).subsampling_y;
    }
    return max_blocks_high >> MI_SIZE_LOG2;
}
#[inline]
unsafe extern "C-unwind" fn is_cfl_allowed(xd: *const MACROBLOCKD) -> CFL_ALLOWED_TYPE {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.h\0" as *const u8 as *const core::ffi::c_char,
            22 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"is_cfl_allowed\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*xd).lossless[(*mbmi).segment_id() as usize] != 0 {
        let ssx: i32 = (*xd).plane[AOM_PLANE_U as usize].subsampling_x;
        let ssy: i32 = (*xd).plane[AOM_PLANE_U as usize].subsampling_y;
        let plane_bsize: i32 = get_plane_block_size(bsize, ssx, ssy) as i32;
        return (plane_bsize == BLOCK_4X4 as i32) as i32 as CFL_ALLOWED_TYPE;
    }
    return (block_size_wide[bsize as usize] as i32 <= 32
        && block_size_high[bsize as usize] as i32 <= 32) as i32 as CFL_ALLOWED_TYPE;
}
#[inline]
unsafe extern "C-unwind" fn get_cfl_pred_type(plane: i32) -> CFL_PRED_TYPE {
    if cfg!(debug_assertions) as i32 != 0 && !(plane > 0) {
        crate::platform::ferrisma_assert_fail(
            b"plane > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.h\0" as *const u8 as *const core::ffi::c_char,
            65 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"get_cfl_pred_type\0"))
                .as_ptr(),
        );
    } else {
    };
    return (plane - 1) as CFL_PRED_TYPE;
}
#[inline]
unsafe extern "C-unwind" fn clear_cfl_dc_pred_cache_flags(cfl: *mut CFL_CTX) {
    (*cfl).use_dc_pred_cache = 0 != 0;
    (*cfl).dc_pred_is_cached[CFL_PRED_U as i32 as usize] = 0 != 0;
    (*cfl).dc_pred_is_cached[CFL_PRED_V as i32 as usize] = 0 != 0;
}
#[inline]
extern "C-unwind" fn av1_is_directional_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= V_PRED as i32 && mode as i32 <= D67_PRED as i32) as i32;
}
#[inline]
extern "C-unwind" fn av1_is_diagonal_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= D45_PRED as i32 && mode as i32 <= D67_PRED as i32) as i32;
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
unsafe extern "C-unwind" fn zero_winner_mode_stats(
    bsize: BLOCK_SIZE,
    n_stats: i32,
    stats: *mut WinnerModeStats,
) {
    if stats.is_null() {
        return;
    }
    let block_height: i32 = block_size_high[bsize as usize] as i32;
    let block_width: i32 = block_size_wide[bsize as usize] as i32;
    let mut i: i32 = 0;
    while i < n_stats {
        let stat: *mut WinnerModeStats = &raw mut *stats.offset(i as isize) as *mut WinnerModeStats;
        memset(
            &raw mut (*stat).mbmi as *mut MB_MODE_INFO as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<MB_MODE_INFO>() as usize,
        );
        memset(
            &raw mut (*stat).rd_cost as *mut RD_STATS as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<RD_STATS>() as usize,
        );
        memset(
            &raw mut (*stat).rd as *mut i64 as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<i64>() as usize,
        );
        memset(
            &raw mut (*stat).rate_y as *mut i32 as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<i32>() as usize,
        );
        memset(
            &raw mut (*stat).rate_uv as *mut i32 as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<i32>() as usize,
        );
        memset(
            &raw mut (*stat).color_index_map as *mut [u8; 16384] as *mut core::ffi::c_void,
            0,
            ((block_width * block_height) as usize)
                .wrapping_mul(::core::mem::size_of::<u8>() as usize),
        );
        memset(
            &raw mut (*stat).mode_index as *mut THR_MODES as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<THR_MODES>() as usize,
        );
        i += 1;
    }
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
unsafe extern "C-unwind" fn av1_init_rd_stats(rd_stats: *mut RD_STATS) {
    (*rd_stats).rate = 0;
    (*rd_stats).dist = 0 as i64;
    (*rd_stats).rdcost = 0 as i64;
    (*rd_stats).sse = 0 as i64;
    (*rd_stats).skip_txfm = 1 as u8;
    (*rd_stats).zero_rate = 0;
}
#[inline]
unsafe extern "C-unwind" fn av1_invalid_rd_stats(rd_stats: *mut RD_STATS) {
    (*rd_stats).rate = i32::MAX;
    (*rd_stats).dist = i64::MAX as i64;
    (*rd_stats).rdcost = i64::MAX as i64;
    (*rd_stats).sse = i64::MAX as i64;
    (*rd_stats).skip_txfm = 0 as u8;
    (*rd_stats).zero_rate = 0;
}
#[inline]
unsafe extern "C-unwind" fn av1_merge_rd_stats(
    rd_stats_dst: *mut RD_STATS,
    rd_stats_src: *const RD_STATS,
) {
    if (*rd_stats_dst).rate == i32::MAX || (*rd_stats_src).rate == i32::MAX {
        av1_invalid_rd_stats(rd_stats_dst);
        return;
    }
    (*rd_stats_dst).rate =
        (if ((*rd_stats_dst).rate as i64 + (*rd_stats_src).rate as i64) < 2147483647 as i64 {
            (*rd_stats_dst).rate as i64 + (*rd_stats_src).rate as i64
        } else {
            2147483647 as i64
        }) as i32;
    if (*rd_stats_dst).zero_rate == 0 {
        (*rd_stats_dst).zero_rate = (*rd_stats_src).zero_rate;
    }
    (*rd_stats_dst).dist += (*rd_stats_src).dist;
    if (*rd_stats_dst).sse < i64::MAX as i64 && (*rd_stats_src).sse < i64::MAX as i64 {
        (*rd_stats_dst).sse += (*rd_stats_src).sse;
    }
    (*rd_stats_dst).skip_txfm =
        ((*rd_stats_dst).skip_txfm as i32 & (*rd_stats_src).skip_txfm as i32) as u8;
}
#[inline]
unsafe extern "C-unwind" fn av1_calculate_rd_cost(mult: i32, rate: i32, dist: i64) -> i64 {
    if cfg!(debug_assertions) as i32 != 0 && !(mult >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"mult >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rd.h\0" as *const u8 as *const core::ffi::c_char,
            220 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_calculate_rd_cost\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if rate >= 0 {
        return (rate as i64 * mult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + dist * (1 << RDDIV_BITS) as i64;
    }
    return dist * (1 << RDDIV_BITS) as i64
        - (-rate as i64 * mult as i64 + (1 << 9 >> 1) as i64 >> 9);
}
#[inline]
unsafe extern "C-unwind" fn av1_rd_cost_update(mult: i32, rd_cost: *mut RD_STATS) {
    if (*rd_cost).rate < i32::MAX
        && (*rd_cost).dist < i64::MAX as i64
        && (*rd_cost).rdcost < i64::MAX as i64
    {
        (*rd_cost).rdcost = av1_calculate_rd_cost(mult, (*rd_cost).rate, (*rd_cost).dist);
    } else {
        av1_invalid_rd_stats(rd_cost);
    };
}
#[inline]
unsafe extern "C-unwind" fn get_rd_opt_coeff_thresh(
    coeff_opt_threshold: *const [u32; 2],
    txfm_params: *mut TxfmSearchParams,
    enable_winner_mode_for_coeff_opt: i32,
    is_winner_mode: i32,
) {
    if enable_winner_mode_for_coeff_opt == 0 {
        (*txfm_params).coeff_opt_thresholds[0] =
            (*coeff_opt_threshold.offset(DEFAULT_EVAL as i32 as isize))[0] as u32;
        (*txfm_params).coeff_opt_thresholds[1] =
            (*coeff_opt_threshold.offset(DEFAULT_EVAL as i32 as isize))[1] as u32;
        return;
    }
    if is_winner_mode != 0 {
        (*txfm_params).coeff_opt_thresholds[0] =
            (*coeff_opt_threshold.offset(WINNER_MODE_EVAL as i32 as isize))[0] as u32;
        (*txfm_params).coeff_opt_thresholds[1] =
            (*coeff_opt_threshold.offset(WINNER_MODE_EVAL as i32 as isize))[1] as u32;
    } else {
        (*txfm_params).coeff_opt_thresholds[0] =
            (*coeff_opt_threshold.offset(MODE_EVAL as i32 as isize))[0] as u32;
        (*txfm_params).coeff_opt_thresholds[1] =
            (*coeff_opt_threshold.offset(MODE_EVAL as i32 as isize))[1] as u32;
    };
}
#[inline]
unsafe extern "C-unwind" fn reset_mb_rd_record(mb_rd_record: *mut MB_RD_RECORD) {
    if mb_rd_record.is_null() {
        return;
    }
    (*mb_rd_record).index_start = 0;
    (*mb_rd_record).num = (*mb_rd_record).index_start;
}
#[inline]
unsafe extern "C-unwind" fn init_intra_mode_search_state(
    intra_search_state: *mut IntraModeSearchState,
) {
    memset(
        intra_search_state as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<IntraModeSearchState>() as usize,
    );
    (*intra_search_state).rate_uv_intra = i32::MAX;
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
unsafe extern "C-unwind" fn select_tx_mode(
    cm: *const AV1_COMMON,
    tx_size_search_method: TX_SIZE_SEARCH_METHOD,
) -> TX_MODE {
    if (*cm).features.coded_lossless {
        return ONLY_4X4 as i32 as TX_MODE;
    }
    if tx_size_search_method as i32 == USE_LARGESTALL as i32 {
        return TX_MODE_LARGEST as i32 as TX_MODE;
    } else {
        if cfg!(debug_assertions) as i32 != 0
            && !(tx_size_search_method as i32 == USE_FULL_RD as i32
                || tx_size_search_method as i32 == USE_FAST_RD as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"tx_size_search_method == USE_FULL_RD || tx_size_search_method == USE_FAST_RD\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8
                    as *const core::ffi::c_char,
                458 as u32,
                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"select_tx_mode\0"))
                    .as_ptr(),
            );
        } else {
        };
        return TX_MODE_SELECT as i32 as TX_MODE;
    };
}
#[inline]
unsafe extern "C-unwind" fn bypass_winner_mode_processing(
    x: *const MACROBLOCK,
    sf: *const SPEED_FEATURES,
    use_txfm_skip: i32,
    actual_txfm_skip: i32,
    best_mode: PREDICTION_MODE,
) -> i32 {
    let prune_winner_mode_eval_level: i32 = (*sf).winner_mode_sf.prune_winner_mode_eval_level;
    if prune_winner_mode_eval_level == 1 {
        let src_var_thresh: u32 = (64 - 48 * (*x).qindex / (MAXQ + 1)) as u32;
        if (*x).source_variance < src_var_thresh {
            return 1;
        }
    } else if prune_winner_mode_eval_level == 2 {
        if have_newmv_in_inter_mode(best_mode) == 0 && actual_txfm_skip != 0 {
            return 1;
        }
    } else if prune_winner_mode_eval_level == 3 {
        let is_txfm_skip: i32 = if (*x).qindex > 127 {
            actual_txfm_skip
        } else {
            (actual_txfm_skip != 0 || use_txfm_skip != 0) as i32
        };
        if have_newmv_in_inter_mode(best_mode) == 0 && is_txfm_skip != 0 {
            return 1;
        }
    } else if prune_winner_mode_eval_level >= 4 {
        if (*sf).rd_sf.perform_coeff_opt >= 5 && (*x).qindex <= 70 {
            return 0;
        }
        if use_txfm_skip != 0 || actual_txfm_skip != 0 {
            return 1;
        }
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn is_winner_mode_processing_enabled(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    mbmi: *mut MB_MODE_INFO,
    actual_txfm_skip: i32,
) -> i32 {
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    let best_mode: PREDICTION_MODE = (*mbmi).mode;
    if bypass_winner_mode_processing(x, sf, (*mbmi).skip_txfm as i32, actual_txfm_skip, best_mode)
        != 0
    {
        return 0;
    }
    if is_inter_block(mbmi) != 0 {
        if is_inter_mode(best_mode) != 0
            && (*sf).tx_sf.tx_type_search.fast_inter_tx_type_prob_thresh != i32::MAX
            && !(*cpi).oxcf.txfm_cfg.use_inter_dct_only
        {
            return 1;
        }
    } else if (*sf).tx_sf.tx_type_search.fast_intra_tx_type_search != 0
        && !(*cpi).oxcf.txfm_cfg.use_intra_default_tx_only
        && !(*cpi).oxcf.txfm_cfg.use_intra_dct_only
    {
        return 1;
    }
    if (*sf).winner_mode_sf.enable_winner_mode_for_coeff_opt != 0
        && (*cpi).optimize_seg_arr[(*mbmi).segment_id() as usize] as i32 != NO_TRELLIS_OPT as i32
        && (*cpi).optimize_seg_arr[(*mbmi).segment_id() as usize] as i32
            != FINAL_PASS_TRELLIS_OPT as i32
    {
        return 1;
    }
    if (*sf).winner_mode_sf.enable_winner_mode_for_tx_size_srch != 0 {
        return 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn set_tx_size_search_method(
    cm: *const AV1_COMMON,
    winner_mode_params: *const WinnerModeParams,
    txfm_params: *mut TxfmSearchParams,
    enable_winner_mode_for_tx_size_srch: i32,
    is_winner_mode: i32,
) {
    (*txfm_params).tx_size_search_method =
        (*winner_mode_params).tx_size_search_methods[DEFAULT_EVAL as i32 as usize];
    if enable_winner_mode_for_tx_size_srch != 0 {
        if is_winner_mode != 0 {
            (*txfm_params).tx_size_search_method =
                (*winner_mode_params).tx_size_search_methods[WINNER_MODE_EVAL as i32 as usize];
        } else {
            (*txfm_params).tx_size_search_method =
                (*winner_mode_params).tx_size_search_methods[MODE_EVAL as i32 as usize];
        }
    }
    (*txfm_params).tx_mode_search_type = select_tx_mode(cm, (*txfm_params).tx_size_search_method);
}
#[inline]
unsafe extern "C-unwind" fn set_tx_type_prune(
    sf: *const SPEED_FEATURES,
    txfm_params: *mut TxfmSearchParams,
    winner_mode_tx_type_pruning: i32,
    is_winner_mode: i32,
) {
    (*txfm_params).prune_2d_txfm_mode = (*sf).tx_sf.tx_type_search.prune_2d_txfm_mode as i32;
    if winner_mode_tx_type_pruning == 0 {
        return;
    }
    let prune_mode: [[i32; 2]; 4] = [
        [TX_TYPE_PRUNE_3 as i32, TX_TYPE_PRUNE_0 as i32],
        [TX_TYPE_PRUNE_4 as i32, TX_TYPE_PRUNE_0 as i32],
        [TX_TYPE_PRUNE_5 as i32, TX_TYPE_PRUNE_2 as i32],
        [TX_TYPE_PRUNE_5 as i32, TX_TYPE_PRUNE_3 as i32],
    ];
    (*txfm_params).prune_2d_txfm_mode =
        prune_mode[(winner_mode_tx_type_pruning - 1) as usize][is_winner_mode as usize];
}
#[inline]
unsafe extern "C-unwind" fn set_tx_domain_dist_params(
    winner_mode_params: *const WinnerModeParams,
    txfm_params: *mut TxfmSearchParams,
    enable_winner_mode_for_tx_domain_dist: i32,
    is_winner_mode: i32,
) {
    if (*txfm_params).use_qm_dist_metric != 0 {
        (*txfm_params).use_transform_domain_distortion = 1 as u32;
        (*txfm_params).tx_domain_dist_threshold = 0 as u32;
        return;
    }
    if enable_winner_mode_for_tx_domain_dist == 0 {
        (*txfm_params).use_transform_domain_distortion =
            (*winner_mode_params).use_transform_domain_distortion[DEFAULT_EVAL as i32 as usize];
        (*txfm_params).tx_domain_dist_threshold =
            (*winner_mode_params).tx_domain_dist_threshold[DEFAULT_EVAL as i32 as usize];
        return;
    }
    if is_winner_mode != 0 {
        (*txfm_params).use_transform_domain_distortion =
            (*winner_mode_params).use_transform_domain_distortion[WINNER_MODE_EVAL as i32 as usize];
        (*txfm_params).tx_domain_dist_threshold =
            (*winner_mode_params).tx_domain_dist_threshold[WINNER_MODE_EVAL as i32 as usize];
    } else {
        (*txfm_params).use_transform_domain_distortion =
            (*winner_mode_params).use_transform_domain_distortion[MODE_EVAL as i32 as usize];
        (*txfm_params).tx_domain_dist_threshold =
            (*winner_mode_params).tx_domain_dist_threshold[MODE_EVAL as i32 as usize];
    };
}
#[inline]
unsafe extern "C-unwind" fn set_mode_eval_params(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mode_eval_type: MODE_EVAL_TYPE,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    let winner_mode_params: *const WinnerModeParams = &(*cpi).winner_mode_params;
    let txfm_params: *mut TxfmSearchParams = &raw mut (*x).txfm_search_params;
    (*txfm_params).use_qm_dist_metric =
        ((*cpi).oxcf.tune_cfg.dist_metric as u32 == AOM_DIST_METRIC_QM_PSNR as i32 as u32) as i32;
    match mode_eval_type as i32 {
        0 => {
            (*txfm_params).default_inter_tx_type_prob_thresh = i32::MAX;
            (*txfm_params).use_default_intra_tx_type = 0;
            (*txfm_params).use_derived_intra_tx_type_set = 0;
            (*txfm_params).skip_txfm_level =
                (*winner_mode_params).skip_txfm_level[DEFAULT_EVAL as i32 as usize];
            (*txfm_params).predict_dc_level =
                (*winner_mode_params).predict_dc_level[DEFAULT_EVAL as i32 as usize];
            set_tx_domain_dist_params(winner_mode_params, txfm_params, 0, 0);
            get_rd_opt_coeff_thresh(
                ((*winner_mode_params).coeff_opt_thresholds).as_ptr() as *const [u32; 2],
                txfm_params,
                0,
                0,
            );
            set_tx_size_search_method(cm, winner_mode_params, txfm_params, 0, 0);
            set_tx_type_prune(sf, txfm_params, 0, 0);
        }
        1 => {
            (*txfm_params).use_default_intra_tx_type =
                ((*cpi).sf.tx_sf.tx_type_search.fast_intra_tx_type_search == 2
                    || (*cpi).oxcf.txfm_cfg.use_intra_default_tx_only as i32 != 0)
                    as i32;
            (*txfm_params).use_derived_intra_tx_type_set =
                ((*cpi).sf.tx_sf.tx_type_search.fast_intra_tx_type_search == 1) as i32;
            (*txfm_params).default_inter_tx_type_prob_thresh = (*cpi)
                .sf
                .tx_sf
                .tx_type_search
                .fast_inter_tx_type_prob_thresh;
            (*txfm_params).skip_txfm_level =
                (*winner_mode_params).skip_txfm_level[MODE_EVAL as i32 as usize];
            (*txfm_params).predict_dc_level =
                (*winner_mode_params).predict_dc_level[MODE_EVAL as i32 as usize];
            set_tx_domain_dist_params(
                winner_mode_params,
                txfm_params,
                (*sf)
                    .winner_mode_sf
                    .enable_winner_mode_for_use_tx_domain_dist,
                0,
            );
            get_rd_opt_coeff_thresh(
                ((*winner_mode_params).coeff_opt_thresholds).as_ptr() as *const [u32; 2],
                txfm_params,
                (*sf).winner_mode_sf.enable_winner_mode_for_coeff_opt,
                0,
            );
            set_tx_size_search_method(
                cm,
                winner_mode_params,
                txfm_params,
                (*sf).winner_mode_sf.enable_winner_mode_for_tx_size_srch,
                0,
            );
            set_tx_type_prune(
                sf,
                txfm_params,
                (*sf).tx_sf.tx_type_search.winner_mode_tx_type_pruning,
                0,
            );
        }
        2 => {
            (*txfm_params).default_inter_tx_type_prob_thresh = i32::MAX;
            (*txfm_params).use_default_intra_tx_type = 0;
            (*txfm_params).use_derived_intra_tx_type_set = 0;
            (*txfm_params).skip_txfm_level =
                (*winner_mode_params).skip_txfm_level[WINNER_MODE_EVAL as i32 as usize];
            (*txfm_params).predict_dc_level =
                (*winner_mode_params).predict_dc_level[WINNER_MODE_EVAL as i32 as usize];
            set_tx_domain_dist_params(
                winner_mode_params,
                txfm_params,
                (*sf)
                    .winner_mode_sf
                    .enable_winner_mode_for_use_tx_domain_dist,
                1,
            );
            get_rd_opt_coeff_thresh(
                ((*winner_mode_params).coeff_opt_thresholds).as_ptr() as *const [u32; 2],
                txfm_params,
                (*sf).winner_mode_sf.enable_winner_mode_for_coeff_opt,
                1,
            );
            set_tx_size_search_method(
                cm,
                winner_mode_params,
                txfm_params,
                (*sf).winner_mode_sf.enable_winner_mode_for_tx_size_srch,
                1,
            );
            set_tx_type_prune(
                sf,
                txfm_params,
                (*sf).tx_sf.tx_type_search.winner_mode_tx_type_pruning,
                1,
            );
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8
                        as *const core::ffi::c_char,
                    700 as u32,
                    (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                        *b"set_mode_eval_params\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    if (*txfm_params).mode_eval_type != mode_eval_type as i32 {
        reset_mb_rd_record((*x).txfm_search_info.mb_rd_record);
    }
    (*txfm_params).mode_eval_type = mode_eval_type as i32;
}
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
unsafe extern "C-unwind" fn store_cfl_required_rdo(
    cm: *const AV1_COMMON,
    x: *const MACROBLOCK,
) -> CFL_ALLOWED_TYPE {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    if (*(*cm).seq_params).monochrome as i32 != 0 || !(*xd).is_chroma_ref {
        return CFL_DISALLOWED as i32 as CFL_ALLOWED_TYPE;
    }
    if !(*xd).is_chroma_ref {
        return CFL_ALLOWED as i32 as CFL_ALLOWED_TYPE;
    }
    return is_cfl_allowed(xd);
}
#[inline]
unsafe extern "C-unwind" fn init_sbuv_mode(mbmi: *mut MB_MODE_INFO) {
    (*mbmi).uv_mode = UV_DC_PRED as i32 as UV_PREDICTION_MODE;
    (*mbmi).palette_mode_info.palette_size[1] = 0 as u8;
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
static av1_intra_hog_model_bias: [f32; 8] = [
    0.450578f32,
    0.695518f32,
    -0.717944f32,
    -0.639894f32,
    -0.602019f32,
    -0.453454f32,
    0.055857f32,
    -0.465480f32,
];
static av1_intra_hog_model_weights: [f32; 256] = [
    -3.076402f32,
    -3.757063f32,
    -3.275266f32,
    -3.180665f32,
    -3.452105f32,
    -3.216593f32,
    -2.871212f32,
    -3.134296f32,
    -1.822324f32,
    -2.401411f32,
    -1.541016f32,
    -1.195322f32,
    -0.434156f32,
    0.322868f32,
    2.260546f32,
    3.368715f32,
    3.989290f32,
    3.308487f32,
    2.277893f32,
    0.923793f32,
    0.026412f32,
    -0.385174f32,
    -0.718622f32,
    -1.408867f32,
    -1.050558f32,
    -2.323941f32,
    -2.225827f32,
    -2.585453f32,
    -3.054283f32,
    -2.875087f32,
    -2.985709f32,
    -3.447155f32,
    3.758139f32,
    3.204353f32,
    2.170998f32,
    0.826587f32,
    -0.269665f32,
    -0.702068f32,
    -1.085776f32,
    -2.175249f32,
    -1.623180f32,
    -2.975142f32,
    -2.779629f32,
    -3.190799f32,
    -3.521900f32,
    -3.375480f32,
    -3.319355f32,
    -3.897389f32,
    -3.172334f32,
    -3.594528f32,
    -2.879132f32,
    -2.547777f32,
    -2.921023f32,
    -2.281844f32,
    -1.818988f32,
    -2.041771f32,
    -0.618268f32,
    -1.396458f32,
    -0.567153f32,
    -0.285868f32,
    -0.088058f32,
    0.753494f32,
    2.092413f32,
    3.215266f32,
    -3.300277f32,
    -2.748658f32,
    -2.315784f32,
    -2.423671f32,
    -2.257283f32,
    -2.269583f32,
    -2.196660f32,
    -2.301076f32,
    -2.646516f32,
    -2.271319f32,
    -2.254366f32,
    -2.300102f32,
    -2.217960f32,
    -2.473300f32,
    -2.116866f32,
    -2.528246f32,
    -3.314712f32,
    -1.701010f32,
    -0.589040f32,
    -0.088077f32,
    0.813112f32,
    1.702213f32,
    2.653045f32,
    3.351749f32,
    3.243554f32,
    3.199409f32,
    2.437856f32,
    1.468854f32,
    0.533039f32,
    -0.099065f32,
    -0.622643f32,
    -2.200732f32,
    -4.228861f32,
    -2.875263f32,
    -1.273956f32,
    -0.433280f32,
    0.803771f32,
    1.975043f32,
    3.179528f32,
    3.939064f32,
    3.454379f32,
    3.689386f32,
    3.116411f32,
    1.970991f32,
    0.798406f32,
    -0.628514f32,
    -1.252546f32,
    -2.825176f32,
    -4.090178f32,
    -3.777448f32,
    -3.227314f32,
    -3.479403f32,
    -3.320569f32,
    -3.159372f32,
    -2.729202f32,
    -2.722341f32,
    -3.054913f32,
    -2.742923f32,
    -2.612703f32,
    -2.662632f32,
    -2.907314f32,
    -3.117794f32,
    -3.102660f32,
    -3.970972f32,
    -4.891357f32,
    -3.935582f32,
    -3.347758f32,
    -2.721924f32,
    -2.219011f32,
    -1.702391f32,
    -0.866529f32,
    -0.153743f32,
    0.107733f32,
    1.416882f32,
    2.572884f32,
    3.607755f32,
    3.974820f32,
    3.997783f32,
    2.970459f32,
    0.791687f32,
    -1.478921f32,
    -1.228154f32,
    -1.216955f32,
    -1.765932f32,
    -1.951003f32,
    -1.985301f32,
    -1.975881f32,
    -1.985593f32,
    -2.422371f32,
    -2.419978f32,
    -2.531288f32,
    -2.951853f32,
    -3.071380f32,
    -3.277027f32,
    -3.373539f32,
    -4.462010f32,
    -0.967888f32,
    0.805524f32,
    2.794130f32,
    3.685984f32,
    3.745195f32,
    3.252444f32,
    2.316108f32,
    1.399146f32,
    -0.136519f32,
    -0.162811f32,
    -1.004357f32,
    -1.667911f32,
    -1.964662f32,
    -2.937579f32,
    -3.019533f32,
    -3.942766f32,
    -5.102767f32,
    -3.882073f32,
    -3.532027f32,
    -3.451956f32,
    -2.944015f32,
    -2.643064f32,
    -2.529872f32,
    -2.077290f32,
    -2.809965f32,
    -1.803734f32,
    -1.783593f32,
    -1.662585f32,
    -1.415484f32,
    -1.392673f32,
    -0.788794f32,
    -1.204819f32,
    -1.998864f32,
    -1.182102f32,
    -0.892110f32,
    -1.317415f32,
    -1.359112f32,
    -1.522867f32,
    -1.468552f32,
    -1.779072f32,
    -2.332959f32,
    -2.160346f32,
    -2.329387f32,
    -2.631259f32,
    -2.744936f32,
    -3.052494f32,
    -2.787363f32,
    -3.442548f32,
    -4.245075f32,
    -3.032172f32,
    -2.061609f32,
    -1.768116f32,
    -1.286072f32,
    -0.706587f32,
    -0.192413f32,
    0.386938f32,
    0.716997f32,
    1.481393f32,
    2.216702f32,
    2.737986f32,
    3.109809f32,
    3.226084f32,
    2.490098f32,
    -0.095827f32,
    -3.864816f32,
    -3.507248f32,
    -3.128925f32,
    -2.908251f32,
    -2.883836f32,
    -2.881411f32,
    -2.524377f32,
    -2.624478f32,
    -2.399573f32,
    -2.367718f32,
    -1.918255f32,
    -1.926277f32,
    -1.694584f32,
    -1.723790f32,
    -0.966491f32,
    -1.183115f32,
    -1.430687f32,
    0.872896f32,
    2.766550f32,
    3.610080f32,
    3.578041f32,
    3.334928f32,
    2.586680f32,
    1.895721f32,
    1.122195f32,
    0.488519f32,
    -0.140689f32,
    -0.799076f32,
    -1.222860f32,
    -1.502437f32,
    -1.900969f32,
    -3.206816f32,
];
static mut av1_intra_hog_model_nnconfig: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: BINS,
        num_outputs: DIRECTIONAL_MODES,
        num_hidden_layers: 0,
        num_hidden_nodes: [0; 10],
        weights: [
            core::ptr::addr_of!(av1_intra_hog_model_weights).cast::<f32>(),
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
        ],
        bias: [
            core::ptr::addr_of!(av1_intra_hog_model_bias).cast::<f32>(),
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
        ],
    };
    init
};
#[inline]
unsafe extern "C-unwind" fn get_hist_bin_idx(dx: i32, dy: i32) -> i32 {
    let ratio: i32 = dy as i32 * (1 << FIX_PREC_BITS) / dx as i32;
    static thresholds: [i32; 32] = [
        -1334015,
        -441798,
        -261605,
        -183158,
        -138560,
        -109331,
        -88359,
        -72303,
        -59392,
        -48579,
        -39272,
        -30982,
        -23445,
        -16400,
        -9715,
        -3194,
        3227,
        9748,
        16433,
        23478,
        31015,
        39305,
        48611,
        59425,
        72336,
        88392,
        109364,
        138593,
        183191,
        261638,
        441831,
        i32::MAX,
    ];
    let mut lo_idx: i32 = 0;
    let mut hi_idx: i32 = BINS - 1;
    if ratio <= thresholds[7] {
        lo_idx = 0;
        hi_idx = 7;
    } else if ratio <= thresholds[15] {
        lo_idx = 8;
        hi_idx = 15;
    } else if ratio <= thresholds[23] {
        lo_idx = 16;
        hi_idx = 23;
    } else {
        lo_idx = 24;
        hi_idx = 31;
    }
    let mut idx: i32 = lo_idx;
    while idx <= hi_idx {
        if ratio <= thresholds[idx as usize] {
            return idx;
        }
        idx += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
        crate::platform::ferrisma_assert_fail(
            b"0 && \"No valid histogram bin found!\"\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            139 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"get_hist_bin_idx\0"))
                .as_ptr(),
        );
    } else {
    };
    return BINS - 1;
}
#[inline]
unsafe extern "C-unwind" fn normalize_hog(total: f32, hist: *mut f32) {
    let mut i: i32 = 0;
    while i < BINS {
        *hist.offset(i as isize) /= total;
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn lowbd_generate_hog(
    mut src: *const u8,
    stride: i32,
    rows: i32,
    cols: i32,
    hist: *mut f32,
) {
    let mut total: f32 = 0.1f32;
    src = src.offset(stride as isize);
    let mut r: i32 = 1;
    while r < rows - 1 {
        let mut c: i32 = 1;
        while c < cols - 1 {
            let above: *const u8 = &*src.offset((c - stride) as isize) as *const u8;
            let below: *const u8 = &*src.offset((c + stride) as isize) as *const u8;
            let left: *const u8 = &*src.offset((c - 1) as isize) as *const u8;
            let right: *const u8 = &*src.offset((c + 1) as isize) as *const u8;
            let dx: i32 = *right.offset(-stride as isize) as i32
                + 2 * *right.offset(0) as i32
                + *right.offset(stride as isize) as i32
                - (*left.offset(-stride as isize) as i32
                    + 2 * *left.offset(0) as i32
                    + *left.offset(stride as isize) as i32);
            let dy: i32 = *below.offset(-1 as isize) as i32
                + 2 * *below.offset(0) as i32
                + *below.offset(1) as i32
                - (*above.offset(-1 as isize) as i32
                    + 2 * *above.offset(0) as i32
                    + *above.offset(1) as i32);
            if !(dx == 0 && dy == 0) {
                let temp: i32 = abs(dx) as i32 + abs(dy) as i32;
                if !(temp == 0) {
                    total += temp as f32;
                    if dx == 0 {
                        *hist.offset(0) += (temp / 2) as f32;
                        *hist.offset((BINS - 1) as isize) += (temp / 2) as f32;
                    } else {
                        let idx: i32 = get_hist_bin_idx(dx, dy) as i32;
                        if cfg!(debug_assertions) as i32 != 0 && !(idx >= 0 && idx < 32) {
                            crate::platform::ferrisma_assert_fail(
                                b"idx >= 0 && idx < BINS\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/intra_mode_search_utils.h\0" as *const u8
                                    as *const core::ffi::c_char,
                                173 as u32,
                                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                                    *b"lowbd_generate_hog\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        *hist.offset(idx as isize) += temp as f32;
                    }
                }
            }
            c += 1;
        }
        src = src.offset(stride as isize);
        r += 1;
    }
    normalize_hog(total, hist);
}
#[inline]
unsafe extern "C-unwind" fn highbd_generate_hog(
    src8: *const u8,
    stride: i32,
    rows: i32,
    cols: i32,
    hist: *mut f32,
) {
    let mut total: f32 = 0.1f32;
    let mut src: *const u16 = ((src8 as usize) << 1) as *mut u16;
    src = src.offset(stride as isize);
    let mut r: i32 = 1;
    while r < rows - 1 {
        let mut c: i32 = 1;
        while c < cols - 1 {
            let above: *const u16 = &*src.offset((c - stride) as isize) as *const u16;
            let below: *const u16 = &*src.offset((c + stride) as isize) as *const u16;
            let left: *const u16 = &*src.offset((c - 1) as isize) as *const u16;
            let right: *const u16 = &*src.offset((c + 1) as isize) as *const u16;
            let dx: i32 = *right.offset(-stride as isize) as i32
                + 2 * *right.offset(0) as i32
                + *right.offset(stride as isize) as i32
                - (*left.offset(-stride as isize) as i32
                    + 2 * *left.offset(0) as i32
                    + *left.offset(stride as isize) as i32);
            let dy: i32 = *below.offset(-1 as isize) as i32
                + 2 * *below.offset(0) as i32
                + *below.offset(1) as i32
                - (*above.offset(-1 as isize) as i32
                    + 2 * *above.offset(0) as i32
                    + *above.offset(1) as i32);
            if !(dx == 0 && dy == 0) {
                let temp: i32 = abs(dx) as i32 + abs(dy) as i32;
                if !(temp == 0) {
                    total += temp as f32;
                    if dx == 0 {
                        *hist.offset(0) += (temp / 2) as f32;
                        *hist.offset((BINS - 1) as isize) += (temp / 2) as f32;
                    } else {
                        let idx: i32 = get_hist_bin_idx(dx, dy) as i32;
                        if cfg!(debug_assertions) as i32 != 0 && !(idx >= 0 && idx < 32) {
                            crate::platform::ferrisma_assert_fail(
                                b"idx >= 0 && idx < BINS\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/intra_mode_search_utils.h\0" as *const u8
                                    as *const core::ffi::c_char,
                                244 as u32,
                                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                                    *b"highbd_generate_hog\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        *hist.offset(idx as isize) += temp as f32;
                    }
                }
            }
            c += 1;
        }
        src = src.offset(stride as isize);
        r += 1;
    }
    normalize_hog(total, hist);
}
#[inline]
unsafe extern "C-unwind" fn generate_hog(
    src8: *const u8,
    stride: i32,
    rows: i32,
    cols: i32,
    hist: *mut f32,
    highbd: i32,
) {
    if highbd != 0 {
        highbd_generate_hog(src8, stride, rows, cols, hist);
        return;
    }
    lowbd_generate_hog(src8, stride, rows, cols, hist);
}
#[inline]
unsafe extern "C-unwind" fn generate_hog_using_gradient_cache(
    x: *const MACROBLOCK,
    rows: i32,
    cols: i32,
    sb_size: BLOCK_SIZE,
    plane: PLANE_TYPE,
    hist: *mut f32,
) {
    let mut total: f32 = 0.1f32;
    let ss_x: i32 = (*x).e_mbd.plane[plane as usize].subsampling_x;
    let ss_y: i32 = (*x).e_mbd.plane[plane as usize].subsampling_y;
    let sb_width: i32 = block_size_wide[sb_size as usize] as i32 >> ss_x;
    let mi_row_in_sb: i32 = (*x).e_mbd.mi_row & mi_size_high[sb_size as usize] as i32 - 1;
    let mi_col_in_sb: i32 = (*x).e_mbd.mi_col & mi_size_wide[sb_size as usize] as i32 - 1;
    let block_offset_in_grad_cache: i32 =
        sb_width * (mi_row_in_sb << MI_SIZE_LOG2 - ss_y) + (mi_col_in_sb << MI_SIZE_LOG2 - ss_x);
    let grad_info_blk: *const PixelLevelGradientInfo = ((*x).pixel_gradient_info)
        .offset((plane as i32 * MAX_SB_SQUARE) as isize)
        .offset(block_offset_in_grad_cache as isize);
    let mut r: i32 = 1;
    while r < rows - 1 {
        let mut c: i32 = 1;
        while c < cols - 1 {
            let abs_dx_abs_dy_sum: u16 =
                (*grad_info_blk.offset((r * sb_width + c) as isize)).abs_dx_abs_dy_sum;
            if !(abs_dx_abs_dy_sum == 0) {
                total += abs_dx_abs_dy_sum as i32 as f32;
                let is_dx_zero: bool =
                    (*grad_info_blk.offset((r * sb_width + c) as isize)).is_dx_zero;
                if is_dx_zero {
                    *hist.offset(0) += (abs_dx_abs_dy_sum as i32 >> 1) as f32;
                    *hist.offset((BINS - 1) as isize) += (abs_dx_abs_dy_sum as i32 >> 1) as f32;
                } else {
                    let idx: i8 = (*grad_info_blk.offset((r * sb_width + c) as isize)).hist_bin_idx;
                    if cfg!(debug_assertions) as i32 != 0 && !(idx as i32 >= 0 && (idx as i32) < 32)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"idx >= 0 && idx < BINS\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/intra_mode_search_utils.h\0" as *const u8
                                as *const core::ffi::c_char,
                            398 as u32,
                            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                                *b"generate_hog_using_gradient_cache\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    *hist.offset(idx as isize) += abs_dx_abs_dy_sum as i32 as f32;
                }
            }
            c += 1;
        }
        r += 1;
    }
    normalize_hog(total, hist);
}
#[inline]
unsafe extern "C-unwind" fn collect_hog_data(
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    sb_size: BLOCK_SIZE,
    plane: i32,
    hog: *mut f32,
) {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let pd: *const macroblockd_plane =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
    let ss_x: i32 = (*pd).subsampling_x;
    let ss_y: i32 = (*pd).subsampling_y;
    let bh: i32 = block_size_high[bsize as usize] as i32;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let rows: i32 = (if (*xd).mb_to_bottom_edge >= 0 {
        bh
    } else {
        ((*xd).mb_to_bottom_edge >> 3) + bh
    }) >> ss_y;
    let cols: i32 = (if (*xd).mb_to_right_edge >= 0 {
        bw
    } else {
        ((*xd).mb_to_right_edge >> 3) + bw
    }) >> ss_x;
    if (*x).is_sb_gradient_cached[plane as usize] {
        generate_hog_using_gradient_cache(x, rows, cols, sb_size, plane as PLANE_TYPE, hog);
    } else {
        let src: *const u8 = (*x).plane[plane as usize].src.buf;
        let src_stride: i32 = (*x).plane[plane as usize].src.stride;
        generate_hog(src, src_stride, rows, cols, hog, is_cur_buf_hbd(xd));
    }
    let mut b: i32 = 0;
    while b < BINS {
        *hog.offset(b as isize) *= ((1 + ss_x) * (1 + ss_y)) as f32;
        b += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn prune_intra_mode_with_hog(
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    sb_size: BLOCK_SIZE,
    th: f32,
    directional_mode_skip_mask: *mut u8,
    is_chroma: i32,
) {
    let plane: i32 = if is_chroma != 0 {
        AOM_PLANE_U
    } else {
        AOM_PLANE_Y
    };
    let mut hist: [f32; 32] = [
        0.0f32, 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0.,
        0., 0., 0., 0., 0., 0., 0., 0., 0., 0.,
    ];
    collect_hog_data(x, bsize, sb_size, plane, hist.as_mut_ptr());
    let mut scores: [f32; 8] = [0.0f32, 0., 0., 0., 0., 0., 0., 0.];
    av1_nn_predict.expect("non-null function pointer")(
        hist.as_mut_ptr(),
        &raw const av1_intra_hog_model_nnconfig,
        1,
        scores.as_mut_ptr(),
    );
    let mut uv_mode: UV_PREDICTION_MODE = UV_V_PRED as i32 as UV_PREDICTION_MODE;
    while uv_mode as i32 <= UV_D67_PRED as i32 {
        if scores[(uv_mode as i32 - UV_V_PRED as i32) as usize] <= th {
            *directional_mode_skip_mask.offset(uv_mode as isize) = 1 as u8;
        }
        uv_mode = uv_mode.wrapping_add(1);
    }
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
unsafe extern "C-unwind" fn intra_model_rd(
    cm: *const AV1_COMMON,
    x: *mut MACROBLOCK,
    plane: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    use_hadamard: i32,
    do_border_pad: bool,
) -> i64 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let bd_info: BitDepthInfo = get_bit_depth_info(xd) as BitDepthInfo;
    let mut row: i32 = 0;
    let mut col: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && is_inter_block(*((*xd).mi).offset(0)) != 0 {
        crate::platform::ferrisma_assert_fail(
            b"!is_inter_block(xd->mi[0])\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            629 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"intra_model_rd\0"))
                .as_ptr(),
        );
    } else {
    };
    let stepr: i32 = tx_size_high_unit[tx_size as usize];
    let stepc: i32 = tx_size_wide_unit[tx_size as usize];
    let txbw: i32 = tx_size_wide[tx_size as usize];
    let txbh: i32 = tx_size_high[tx_size as usize];
    let max_blocks_wide: i32 = max_block_wide(xd, plane_bsize, plane) as i32;
    let max_blocks_high: i32 = max_block_high(xd, plane_bsize, plane) as i32;
    let mut satd_cost: i64 = 0 as i64;
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    row = 0;
    while row < max_blocks_high {
        col = 0;
        while col < max_blocks_wide {
            av1_predict_intra_block_facade(cm, xd, plane, col, row, tx_size);
            av1_subtract_block(
                x,
                txbh,
                txbw,
                (*p).src_diff,
                block_size_wide[plane_bsize as usize] as isize,
                ((*p).src.buf).offset((row * (*p).src.stride + col << 2) as isize),
                (*p).src.stride as isize,
                ((*pd).dst.buf).offset((row * (*pd).dst.stride + col << 2) as isize),
                (*pd).dst.stride as isize,
                plane,
                plane_bsize,
                col,
                row,
                DCT_DCT as i32 as TX_TYPE,
                do_border_pad,
            );
            av1_quick_txfm(
                use_hadamard,
                tx_size,
                bd_info,
                (*p).src_diff,
                block_size_wide[plane_bsize as usize] as i32,
                (*p).coeff,
            );
            satd_cost += aom_satd_c((*p).coeff, tx_size_2d[tx_size as usize]) as i64;
            col += stepc;
        }
        row += stepr;
    }
    return satd_cost;
}
#[inline]
unsafe extern "C-unwind" fn model_intra_yrd_and_prune(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    best_model_rd: *mut i64,
) -> i32 {
    let tx_size: TX_SIZE = (if (TX_32X32 as i32) < max_txsize_lookup[bsize as usize] as i32 {
        TX_32X32 as i32
    } else {
        max_txsize_lookup[bsize as usize] as i32
    }) as TX_SIZE;
    let plane: i32 = 0;
    let cm: *const AV1_COMMON = &(*cpi).common;
    let this_model_rd: i64 =
        intra_model_rd(cm, x, plane, bsize, tx_size, 1, (*cpi).do_border_pad) as i64;
    if *best_model_rd != i64::MAX as i64 && this_model_rd > *best_model_rd + (*best_model_rd >> 2) {
        return 1;
    } else if this_model_rd < *best_model_rd {
        *best_model_rd = this_model_rd;
    }
    return 0;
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
pub const SIZE_OF_ANGLE_DELTA_RD_COST_ARRAY: i32 = 2 * MAX_ANGLE_DELTA + 3;
static luma_delta_angles_order: [i8; 6] = [-2, 2, -3, -1, 1, 3];
static intra_rd_search_mode_order: [PREDICTION_MODE; 13] = [
    DC_PRED as i32 as PREDICTION_MODE,
    H_PRED as i32 as PREDICTION_MODE,
    V_PRED as i32 as PREDICTION_MODE,
    SMOOTH_PRED as i32 as PREDICTION_MODE,
    PAETH_PRED as i32 as PREDICTION_MODE,
    SMOOTH_V_PRED as i32 as PREDICTION_MODE,
    SMOOTH_H_PRED as i32 as PREDICTION_MODE,
    D135_PRED as i32 as PREDICTION_MODE,
    D203_PRED as i32 as PREDICTION_MODE,
    D157_PRED as i32 as PREDICTION_MODE,
    D67_PRED as i32 as PREDICTION_MODE,
    D113_PRED as i32 as PREDICTION_MODE,
    D45_PRED as i32 as PREDICTION_MODE,
];
static uv_rd_search_mode_order: [UV_PREDICTION_MODE; 14] = [
    UV_DC_PRED as i32 as UV_PREDICTION_MODE,
    UV_CFL_PRED as i32 as UV_PREDICTION_MODE,
    UV_H_PRED as i32 as UV_PREDICTION_MODE,
    UV_V_PRED as i32 as UV_PREDICTION_MODE,
    UV_SMOOTH_PRED as i32 as UV_PREDICTION_MODE,
    UV_PAETH_PRED as i32 as UV_PREDICTION_MODE,
    UV_SMOOTH_V_PRED as i32 as UV_PREDICTION_MODE,
    UV_SMOOTH_H_PRED as i32 as UV_PREDICTION_MODE,
    UV_D135_PRED as i32 as UV_PREDICTION_MODE,
    UV_D203_PRED as i32 as UV_PREDICTION_MODE,
    UV_D157_PRED as i32 as UV_PREDICTION_MODE,
    UV_D67_PRED as i32 as UV_PREDICTION_MODE,
    UV_D113_PRED as i32 as UV_PREDICTION_MODE,
    UV_D45_PRED as i32 as UV_PREDICTION_MODE,
];
static av1_derived_filter_intra_mode_used_flag: [u8; 13] = [
    0x1, 0x3, 0x5, 0x1, 0x1, 0x1, 0x9, 0x1, 0x1, 0x1, 0x1, 0x1, 0x11,
];
static av1_derived_chroma_intra_mode_used_flag: [u16; 13] = [
    0x2201, 0x2203, 0x2205, 0x2209, 0x2211, 0x2221, 0x2241, 0x2281, 0x2301, 0x2201, 0x2601, 0x2a01,
    0x3201,
];
static all_zeros: crate::platform::Aligned16<[u8; 128]> = crate::platform::Aligned16([
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
]);
static highbd_all_zeros: crate::platform::Aligned16<[u16; 128]> = crate::platform::Aligned16([
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
]);
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_calc_normalized_variance"
)]
pub unsafe extern "C-unwind" fn av1_calc_normalized_variance(
    vf: aom_variance_fn_t,
    buf: *const u8,
    stride: i32,
    is_hbd: i32,
) -> i32 {
    let mut sse: u32 = 0;
    if is_hbd != 0 {
        return vf.expect("non-null function pointer")(
            buf,
            stride,
            (core::ptr::addr_of!(highbd_all_zeros.0).cast::<u16>() as usize >> 1) as *mut u8,
            0,
            &raw mut sse,
        ) as i32;
    } else {
        return vf.expect("non-null function pointer")(
            buf,
            stride,
            core::ptr::addr_of!(all_zeros.0).cast::<u8>(),
            0,
            &raw mut sse,
        ) as i32;
    };
}
unsafe extern "C-unwind" fn compute_avg_log_variance(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bs: BLOCK_SIZE,
    avg_log_src_variance: *mut f64,
    avg_log_recon_variance: *mut f64,
) {
    let xd: *const MACROBLOCKD = &raw mut (*x).e_mbd;
    let sb_size: BLOCK_SIZE = (*(*cpi).common.seq_params).sb_size;
    let mi_row_in_sb: i32 = (*x).e_mbd.mi_row & mi_size_high[sb_size as usize] as i32 - 1;
    let mi_col_in_sb: i32 = (*x).e_mbd.mi_col & mi_size_wide[sb_size as usize] as i32 - 1;
    let right_overflow: i32 = if (*xd).mb_to_right_edge < 0 {
        -(*xd).mb_to_right_edge >> 3
    } else {
        0
    };
    let bottom_overflow: i32 = if (*xd).mb_to_bottom_edge < 0 {
        -(*xd).mb_to_bottom_edge >> 3
    } else {
        0
    };
    let bw: i32 = MI_SIZE * mi_size_wide[bs as usize] as i32 - right_overflow;
    let bh: i32 = MI_SIZE * mi_size_high[bs as usize] as i32 - bottom_overflow;
    let is_hbd: i32 = is_cur_buf_hbd(xd) as i32;
    let vf: aom_variance_fn_t = (*(*cpi).ppi).fn_ptr[BLOCK_4X4 as i32 as usize].vf;
    let mut i: i32 = 0;
    while i < bh {
        let r: i32 = mi_row_in_sb + (i >> MI_SIZE_LOG2);
        let mut j: i32 = 0;
        while j < bw {
            let c: i32 = mi_col_in_sb + (j >> MI_SIZE_LOG2);
            let mi_offset: i32 = r * mi_size_wide[sb_size as usize] as i32 + c;
            let block_4x4_var_info: *mut Block4x4VarInfo =
                &raw mut *((*x).src_var_info_of_4x4_sub_blocks).offset(mi_offset as isize)
                    as *mut Block4x4VarInfo;
            let mut src_var: i32 = (*block_4x4_var_info).var;
            let mut log_src_var: f64 = (*block_4x4_var_info).log_var;
            if src_var < 0 {
                src_var = av1_calc_normalized_variance(
                    vf,
                    ((*x).plane[0].src.buf)
                        .offset((i * (*x).plane[0].src.stride) as isize)
                        .offset(j as isize),
                    (*x).plane[0].src.stride,
                    is_hbd,
                );
                (*block_4x4_var_info).var = src_var;
                log_src_var = log1p(src_var as f64 / 16.0f64);
                (*block_4x4_var_info).log_var = log_src_var;
            } else if log_src_var < 0 as f64 {
                log_src_var = log1p(src_var as f64 / 16.0f64);
                (*block_4x4_var_info).log_var = log_src_var;
            }
            *avg_log_src_variance += log_src_var;
            let recon_var: i32 = av1_calc_normalized_variance(
                vf,
                ((*xd).plane[0].dst.buf)
                    .offset((i * (*xd).plane[0].dst.stride) as isize)
                    .offset(j as isize),
                (*xd).plane[0].dst.stride,
                is_hbd,
            ) as i32;
            *avg_log_recon_variance += log1p(recon_var as f64 / 16.0f64);
            j += MI_SIZE;
        }
        i += MI_SIZE;
    }
    let blocks: i32 = bw * bh / 16;
    *avg_log_src_variance /= blocks as f64;
    *avg_log_recon_variance /= blocks as f64;
}
unsafe extern "C-unwind" fn intra_rd_variance_factor(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bs: BLOCK_SIZE,
) -> f64 {
    let threshold: f64 = 1.0f64 - 0.25f64 * (*cpi).oxcf.speed as f64;
    if threshold <= 0 as f64 {
        return 1.0f64;
    }
    let mut variance_rd_factor: f64 = 1.0f64;
    let mut avg_log_src_variance: f64 = 0.0f64;
    let mut avg_log_recon_variance: f64 = 0.0f64;
    let mut var_diff: f64 = 0.0f64;
    compute_avg_log_variance(
        cpi,
        x,
        bs,
        &raw mut avg_log_src_variance,
        &raw mut avg_log_recon_variance,
    );
    avg_log_src_variance += 0.000001f64;
    avg_log_recon_variance += 0.000001f64;
    if avg_log_src_variance >= avg_log_recon_variance {
        var_diff = avg_log_src_variance - avg_log_recon_variance;
        if var_diff > 0.5f64 && avg_log_recon_variance < threshold {
            variance_rd_factor = 1.0f64 + var_diff * 2 as f64 / avg_log_src_variance;
        }
    } else {
        var_diff = avg_log_recon_variance - avg_log_src_variance;
        if var_diff > 0.5f64 && avg_log_src_variance < threshold {
            variance_rd_factor = 1.0f64 + var_diff / (2 as f64 * avg_log_src_variance);
        }
    }
    variance_rd_factor = if 3.0f64 < variance_rd_factor {
        3.0f64
    } else {
        variance_rd_factor
    };
    return variance_rd_factor;
}
unsafe extern "C-unwind" fn rd_pick_filter_intra_sby(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rate: *mut i32,
    rate_tokenonly: *mut i32,
    distortion: *mut i64,
    skippable: *mut u8,
    bsize: BLOCK_SIZE,
    mode_cost: i32,
    best_mode_so_far: PREDICTION_MODE,
    best_rd: *mut i64,
    best_model_rd: *mut i64,
    ctx: *mut PICK_MODE_CONTEXT,
) -> i32 {
    if (*cpi).sf.intra_sf.prune_filter_intra_level == 2 {
        return 0;
    }
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mut filter_intra_selected_flag: i32 = 0;
    let mut mode: FILTER_INTRA_MODE = 0;
    let mut best_tx_size: TX_SIZE = TX_8X8 as i32 as TX_SIZE;
    let mut filter_intra_mode_info: FILTER_INTRA_MODE_INFO = FILTER_INTRA_MODE_INFO {
        filter_intra_mode: 0,
        use_filter_intra: 0,
    };
    let mut best_tx_type_map = core::mem::MaybeUninit::<[u8; 1024]>::uninit();
    memset(
        &raw mut filter_intra_mode_info as *mut FILTER_INTRA_MODE_INFO as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<FILTER_INTRA_MODE_INFO>() as usize,
    );
    (*mbmi).filter_intra_mode_info.use_filter_intra = 1 as u8;
    (*mbmi).mode = DC_PRED as i32 as PREDICTION_MODE;
    (*mbmi).palette_mode_info.palette_size[0] = 0 as u8;
    if (*x).use_mb_mode_cache != 0
        && (*(*x).mb_mode_cache)
            .filter_intra_mode_info
            .use_filter_intra
            == 0
    {
        return 0;
    }
    mode = 0 as FILTER_INTRA_MODE;
    while (mode as i32) < FILTER_INTRA_MODES as i32 {
        let mut this_rd: i64 = 0;
        let mut tokenonly_rd_stats: RD_STATS = RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        };
        (*mbmi).filter_intra_mode_info.filter_intra_mode = mode;
        if !((*cpi).sf.intra_sf.prune_filter_intra_level == 1
            && av1_derived_filter_intra_mode_used_flag[best_mode_so_far as usize] as i32
                & 1 << mode as i32
                == 0)
        {
            if !((*x).use_mb_mode_cache != 0
                && mode as i32
                    != (*(*x).mb_mode_cache)
                        .filter_intra_mode_info
                        .filter_intra_mode as i32)
            {
                if !(model_intra_yrd_and_prune(cpi, x, bsize, best_model_rd) != 0) {
                    av1_pick_uniform_tx_size_type_yrd(
                        cpi,
                        x,
                        &raw mut tokenonly_rd_stats,
                        bsize,
                        *best_rd,
                    );
                    if !(tokenonly_rd_stats.rate == i32::MAX) {
                        let this_rate: i32 = tokenonly_rd_stats.rate
                            + intra_mode_info_cost_y(cpi, x, mbmi, bsize, mode_cost, 0) as i32;
                        this_rd = (this_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
                            >> 9)
                            + tokenonly_rd_stats.dist * (1 << RDDIV_BITS) as i64;
                        if (*cpi).oxcf.mode as i32 == ALLINTRA as i32 && this_rd != i64::MAX as i64
                        {
                            this_rd =
                                (this_rd as f64 * intra_rd_variance_factor(cpi, x, bsize)) as i64;
                        }
                        let txfm_search_done: i32 = 1;
                        store_winner_mode_stats(
                            cpi,
                            x,
                            mbmi,
                            0 as *mut RD_STATS,
                            0 as *mut RD_STATS,
                            0 as *mut RD_STATS,
                            0 as THR_MODES,
                            0 as *mut u8,
                            bsize,
                            this_rd,
                            (*cpi).sf.winner_mode_sf.multi_winner_mode_type as i32,
                            txfm_search_done,
                        );
                        if this_rd < *best_rd {
                            *best_rd = this_rd;
                            best_tx_size = (*mbmi).tx_size;
                            filter_intra_mode_info = (*mbmi).filter_intra_mode_info;
                            memcpy(
                                best_tx_type_map.as_mut_ptr() as *mut core::ffi::c_void,
                                (*xd).tx_type_map as *const core::ffi::c_void,
                                ((*ctx).num_4x4_blk as usize)
                                    .wrapping_mul(::core::mem::size_of::<u8>() as usize),
                            );
                            *rate = this_rate;
                            *rate_tokenonly = tokenonly_rd_stats.rate;
                            *distortion = tokenonly_rd_stats.dist;
                            *skippable = tokenonly_rd_stats.skip_txfm;
                            filter_intra_selected_flag = 1;
                        }
                    }
                }
            }
        }
        mode = mode.wrapping_add(1);
    }
    if filter_intra_selected_flag != 0 {
        (*mbmi).mode = DC_PRED as i32 as PREDICTION_MODE;
        (*mbmi).tx_size = best_tx_size;
        (*mbmi).filter_intra_mode_info = filter_intra_mode_info;
        memcpy(
            (*ctx).tx_type_map as *mut core::ffi::c_void,
            best_tx_type_map.as_mut_ptr() as *const core::ffi::c_void,
            ((*ctx).num_4x4_blk as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
        );
        return 1;
    } else {
        return 0;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_count_colors")]
pub unsafe extern "C-unwind" fn av1_count_colors(
    src: *const u8,
    stride: i32,
    rows: i32,
    cols: i32,
    val_count: *mut i32,
    num_colors: *mut i32,
) {
    let max_pix_val: i32 = 1 << 8;
    memset(
        val_count as *mut core::ffi::c_void,
        0,
        (max_pix_val as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
    let mut r: i32 = 0;
    while r < rows {
        let mut c: i32 = 0;
        while c < cols {
            let this_val: i32 = *src.offset((r * stride + c) as isize) as i32;
            if cfg!(debug_assertions) as i32 != 0 && !(this_val < max_pix_val) {
                crate::platform::ferrisma_assert_fail(
                    b"this_val < max_pix_val\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/intra_mode_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    327 as u32,
                    (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                        *b"av1_count_colors\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let fresh0 = &raw mut *val_count.offset(this_val as isize);
            *fresh0 += 1;
            c += 1;
        }
        r += 1;
    }
    let mut n: i32 = 0;
    let mut i: i32 = 0;
    while i < max_pix_val {
        if *val_count.offset(i as isize) != 0 {
            n += 1;
        }
        i += 1;
    }
    *num_colors = n;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_count_colors_highbd"
)]
pub unsafe extern "C-unwind" fn av1_count_colors_highbd(
    src8: *const u8,
    stride: i32,
    rows: i32,
    cols: i32,
    bit_depth: i32,
    val_count: *mut i32,
    bin_val_count: *mut i32,
    num_color_bins: *mut i32,
    num_colors: *mut i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(bit_depth <= 12) {
        crate::platform::ferrisma_assert_fail(
            b"bit_depth <= 12\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search.c\0" as *const u8
                as *const core::ffi::c_char,
            342 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"av1_count_colors_highbd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let max_bin_val: i32 = 1 << 8;
    let max_pix_val: i32 = 1 << bit_depth;
    let src: *const u16 = ((src8 as usize) << 1) as *mut u16;
    memset(
        bin_val_count as *mut core::ffi::c_void,
        0,
        (max_bin_val as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
    if !val_count.is_null() {
        memset(
            val_count as *mut core::ffi::c_void,
            0,
            (max_pix_val as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
    }
    let mut r: i32 = 0;
    while r < rows {
        let mut c: i32 = 0;
        while c < cols {
            let this_val: i32 = *src.offset((r * stride + c) as isize) as i32 >> bit_depth - 8;
            if cfg!(debug_assertions) as i32 != 0 && !(this_val < max_bin_val) {
                crate::platform::ferrisma_assert_fail(
                    b"this_val < max_bin_val\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/intra_mode_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    358 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"av1_count_colors_highbd\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if !(this_val >= max_bin_val) {
                let fresh1 = &raw mut *bin_val_count.offset(this_val as isize);
                *fresh1 += 1;
                if !val_count.is_null() {
                    let fresh2 =
                        &raw mut *val_count.offset(*src.offset((r * stride + c) as isize) as isize);
                    *fresh2 += 1;
                }
            }
            c += 1;
        }
        r += 1;
    }
    let mut n: i32 = 0;
    let mut i: i32 = 0;
    while i < max_bin_val {
        if *bin_val_count.offset(i as isize) != 0 {
            n += 1;
        }
        i += 1;
    }
    *num_color_bins = n;
    n = 0;
    if !val_count.is_null() {
        let mut i_0: i32 = 0;
        while i_0 < max_pix_val {
            if *val_count.offset(i_0 as isize) != 0 {
                n += 1;
            }
            i_0 += 1;
        }
        *num_colors = n;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_count_colors_with_threshold"
)]
pub unsafe extern "C-unwind" fn av1_count_colors_with_threshold(
    src: *const u8,
    stride: i32,
    rows: i32,
    cols: i32,
    num_colors_threshold: i32,
    num_colors: *mut i32,
) -> bool {
    let mut has_color: [bool; 256] = [
        0 != 0,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
    ];
    *num_colors = 0;
    let mut r: i32 = 0;
    while r < rows {
        let mut c: i32 = 0;
        while c < cols {
            let this_val: i32 = *src.offset((r * stride + c) as isize) as i32;
            if !has_color[this_val as usize] {
                has_color[this_val as usize] = 1 != 0;
                *num_colors += 1;
                if *num_colors > num_colors_threshold {
                    return 0 != 0;
                }
            }
            c += 1;
        }
        r += 1;
    }
    return 1 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_set_y_mode_and_delta_angle"
)]
pub unsafe extern "C-unwind" fn set_y_mode_and_delta_angle(
    mode_idx: i32,
    mbmi: *mut MB_MODE_INFO,
    reorder_delta_angle_eval: i32,
) {
    if mode_idx < INTRA_MODE_END as i32 {
        (*mbmi).mode = intra_rd_search_mode_order[mode_idx as usize];
        (*mbmi).angle_delta[PLANE_TYPE_Y as i32 as usize] = 0 as i8;
    } else {
        (*mbmi).mode = ((mode_idx - INTRA_MODE_END as i32) / (MAX_ANGLE_DELTA * 2) + V_PRED as i32)
            as PREDICTION_MODE;
        let delta_angle_eval_idx: i32 = (mode_idx - INTRA_MODE_END as i32) % (MAX_ANGLE_DELTA * 2);
        if reorder_delta_angle_eval != 0 {
            (*mbmi).angle_delta[PLANE_TYPE_Y as i32 as usize] =
                luma_delta_angles_order[delta_angle_eval_idx as usize];
        } else {
            (*mbmi).angle_delta[PLANE_TYPE_Y as i32 as usize] = (if delta_angle_eval_idx < 3 {
                delta_angle_eval_idx - 3
            } else {
                delta_angle_eval_idx - 2
            }) as i8;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn get_model_rd_index_for_pruning(
    x: *const MACROBLOCK,
    intra_sf: *const INTRA_MODE_SPEED_FEATURES,
) -> i32 {
    let top_intra_model_count_allowed: i32 = (*intra_sf).top_intra_model_count_allowed;
    if (*intra_sf).adapt_top_model_rd_count_using_neighbors == 0 {
        return top_intra_model_count_allowed - 1;
    }
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mode: PREDICTION_MODE = (**((*xd).mi).offset(0)).mode;
    let mut model_rd_index_for_pruning: i32 = top_intra_model_count_allowed - 1;
    let mut is_left_mode_neq_cur_mode: i32 = 0;
    let mut is_above_mode_neq_cur_mode: i32 = 0;
    if (*xd).left_available {
        is_left_mode_neq_cur_mode = ((*(*xd).left_mbmi).mode as i32 != mode as i32) as i32;
    }
    if (*xd).up_available {
        is_above_mode_neq_cur_mode = ((*(*xd).above_mbmi).mode as i32 != mode as i32) as i32;
    }
    if (*x).qindex <= 127 {
        if is_left_mode_neq_cur_mode != 0 || is_above_mode_neq_cur_mode != 0 {
            model_rd_index_for_pruning = if model_rd_index_for_pruning - 1 > 0 {
                model_rd_index_for_pruning - 1
            } else {
                0
            };
        }
    } else if is_left_mode_neq_cur_mode != 0 && is_above_mode_neq_cur_mode != 0 {
        model_rd_index_for_pruning = if model_rd_index_for_pruning - 1 > 0 {
            model_rd_index_for_pruning - 1
        } else {
            0
        };
    }
    return model_rd_index_for_pruning;
}
unsafe extern "C-unwind" fn prune_intra_y_mode(
    this_model_rd: i64,
    best_model_rd: *mut i64,
    top_intra_model_rd: *mut i64,
    max_model_cnt_allowed: i32,
    model_rd_index_for_pruning: i32,
) -> i32 {
    let thresh_best: f64 = 1.50f64;
    let thresh_top: f64 = 1.00f64;
    let mut i: i32 = 0;
    while i < max_model_cnt_allowed {
        if this_model_rd < *top_intra_model_rd.offset(i as isize) {
            let mut j: i32 = max_model_cnt_allowed - 1;
            while j > i {
                *top_intra_model_rd.offset(j as isize) =
                    *top_intra_model_rd.offset((j - 1) as isize);
                j -= 1;
            }
            *top_intra_model_rd.offset(i as isize) = this_model_rd;
            break;
        } else {
            i += 1;
        }
    }
    if *top_intra_model_rd.offset(model_rd_index_for_pruning as isize) != i64::MAX as i64
        && this_model_rd as f64
            > thresh_top * *top_intra_model_rd.offset(model_rd_index_for_pruning as isize) as f64
    {
        return 1;
    }
    if this_model_rd != i64::MAX as i64
        && this_model_rd as f64 > thresh_best * *best_model_rd as f64
    {
        return 1;
    }
    if this_model_rd < *best_model_rd {
        *best_model_rd = this_model_rd;
    }
    return 0;
}
unsafe extern "C-unwind" fn pick_intra_angle_routine_sbuv(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    rate_overhead: i32,
    best_rd_in: i64,
    rate: *mut i32,
    rd_stats: *mut RD_STATS,
    best_angle_delta: *mut i32,
    best_rd: *mut i64,
) -> i64 {
    let mbmi: *mut MB_MODE_INFO = *((*x).e_mbd.mi).offset(0);
    if cfg!(debug_assertions) as i32 != 0 && is_inter_block(mbmi) != 0 {
        crate::platform::ferrisma_assert_fail(
            b"!is_inter_block(mbmi)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search.c\0" as *const u8
                as *const core::ffi::c_char,
            501 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"pick_intra_angle_routine_sbuv\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut this_rate: i32 = 0;
    let mut this_rd: i64 = 0;
    let mut tokenonly_rd_stats: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    if av1_txfm_uvrd(cpi, x, &raw mut tokenonly_rd_stats, bsize, best_rd_in) == 0 {
        return i64::MAX as i64;
    }
    this_rate =
        tokenonly_rd_stats.rate + intra_mode_info_cost_uv(cpi, x, mbmi, bsize, rate_overhead);
    this_rd = (this_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + tokenonly_rd_stats.dist * (1 << RDDIV_BITS) as i64;
    if this_rd < *best_rd {
        *best_rd = this_rd;
        *best_angle_delta = (*mbmi).angle_delta[PLANE_TYPE_UV as i32 as usize] as i32;
        *rate = this_rate;
        (*rd_stats).rate = tokenonly_rd_stats.rate;
        (*rd_stats).dist = tokenonly_rd_stats.dist;
        (*rd_stats).skip_txfm = tokenonly_rd_stats.skip_txfm;
    }
    return this_rd;
}
unsafe extern "C-unwind" fn rd_pick_intra_angle_sbuv(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    rate_overhead: i32,
    mut best_rd: i64,
    rate: *mut i32,
    rd_stats: *mut RD_STATS,
) -> i32 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    if cfg!(debug_assertions) as i32 != 0 && is_inter_block(mbmi) != 0 {
        crate::platform::ferrisma_assert_fail(
            b"!is_inter_block(mbmi)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search.c\0" as *const u8
                as *const core::ffi::c_char,
            537 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"rd_pick_intra_angle_sbuv\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut i: i32 = 0;
    let mut angle_delta: i32 = 0;
    let mut best_angle_delta: i32 = 0;
    let mut this_rd: i64 = 0;
    let mut best_rd_in: i64 = 0;
    let mut rd_cost: [i64; 10] = [0; 10];
    (*rd_stats).rate = i32::MAX;
    (*rd_stats).skip_txfm = 0 as u8;
    (*rd_stats).dist = i64::MAX as i64;
    i = 0;
    while i < 2 * (MAX_ANGLE_DELTA + 2) {
        rd_cost[i as usize] = i64::MAX as i64;
        i += 1;
    }
    angle_delta = 0;
    while angle_delta <= MAX_ANGLE_DELTA {
        i = 0;
        while i < 2 {
            best_rd_in = if best_rd == i64::MAX as i64 {
                i64::MAX as i64
            } else {
                best_rd + (best_rd >> (if angle_delta == 0 { 3 } else { 5 }))
            };
            (*mbmi).angle_delta[PLANE_TYPE_UV as i32 as usize] = ((1 - 2 * i) * angle_delta) as i8;
            this_rd = pick_intra_angle_routine_sbuv(
                cpi,
                x,
                bsize,
                rate_overhead,
                best_rd_in,
                rate,
                rd_stats,
                &raw mut best_angle_delta,
                &raw mut best_rd,
            );
            rd_cost[(2 * angle_delta + i) as usize] = this_rd;
            if angle_delta == 0 {
                if this_rd == i64::MAX as i64 {
                    return 0;
                }
                rd_cost[1] = this_rd;
                break;
            } else {
                i += 1;
            }
        }
        angle_delta += 2;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(best_rd != 9223372036854775807 as i64) {
        crate::platform::ferrisma_assert_fail(
            b"best_rd != INT64_MAX\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search.c\0" as *const u8
                as *const core::ffi::c_char,
            564 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"rd_pick_intra_angle_sbuv\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    angle_delta = 1;
    while angle_delta <= MAX_ANGLE_DELTA {
        let mut rd_thresh: i64 = 0;
        i = 0;
        while i < 2 {
            let mut skip_search: i32 = 0;
            rd_thresh = best_rd + (best_rd >> 5);
            if rd_cost[(2 * (angle_delta + 1) + i) as usize] > rd_thresh
                && rd_cost[(2 * (angle_delta - 1) + i) as usize] > rd_thresh
            {
                skip_search = 1;
            }
            if skip_search == 0 {
                (*mbmi).angle_delta[PLANE_TYPE_UV as i32 as usize] =
                    ((1 - 2 * i) * angle_delta) as i8;
                pick_intra_angle_routine_sbuv(
                    cpi,
                    x,
                    bsize,
                    rate_overhead,
                    best_rd,
                    rate,
                    rd_stats,
                    &raw mut best_angle_delta,
                    &raw mut best_rd,
                );
            }
            i += 1;
        }
        angle_delta += 2;
    }
    (*mbmi).angle_delta[PLANE_TYPE_UV as i32 as usize] = best_angle_delta as i8;
    return ((*rd_stats).rate != i32::MAX) as i32;
}
unsafe extern "C-unwind" fn cfl_idx_to_sign_and_alpha(
    cfl_idx: i32,
    cfl_sign: *mut CFL_SIGN_TYPE,
    cfl_alpha: *mut i32,
) {
    let cfl_linear_idx: i32 = cfl_idx - CFL_INDEX_ZERO;
    if cfl_linear_idx == 0 {
        *cfl_sign = CFL_SIGN_ZERO as i32 as CFL_SIGN_TYPE;
        *cfl_alpha = 0;
    } else {
        *cfl_sign = (if cfl_linear_idx > 0 {
            CFL_SIGN_POS as i32
        } else {
            CFL_SIGN_NEG as i32
        }) as CFL_SIGN_TYPE;
        *cfl_alpha = abs(cfl_linear_idx) - 1;
    };
}
unsafe extern "C-unwind" fn cfl_compute_rd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    plane: i32,
    tx_size: TX_SIZE,
    plane_bsize: BLOCK_SIZE,
    cfl_idx: i32,
    fast_mode: i32,
    rd_stats: *mut RD_STATS,
) -> i64 {
    if cfg!(debug_assertions) as i32 != 0 && !(fast_mode == 0 || rd_stats.is_null()) {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(fast_mode, rd_stats == NULL)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search.c\0" as *const u8
                as *const core::ffi::c_char,
            605 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"cfl_compute_rd\0"))
                .as_ptr(),
        );
    } else {
    };
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let cfl_plane: i32 = get_cfl_pred_type(plane) as i32;
    let mut cfl_sign: CFL_SIGN_TYPE = 0;
    let mut cfl_alpha: i32 = 0;
    cfl_idx_to_sign_and_alpha(cfl_idx, &raw mut cfl_sign, &raw mut cfl_alpha);
    let dummy_sign: i32 = CFL_SIGN_NEG as i32;
    let orig_cfl_alpha_signs: i8 = (*mbmi).cfl_alpha_signs;
    let orig_cfl_alpha_idx: u8 = (*mbmi).cfl_alpha_idx;
    (*mbmi).cfl_alpha_signs = (if cfl_plane == CFL_PRED_U as i32 {
        cfl_sign as i32 * CFL_SIGNS as i32 + dummy_sign - 1
    } else {
        dummy_sign * CFL_SIGNS as i32 + cfl_sign as i32 - 1
    }) as i8;
    (*mbmi).cfl_alpha_idx = ((cfl_alpha << CFL_ALPHABET_SIZE_LOG2) + cfl_alpha) as u8;
    let mut cfl_cost: i64 = 0;
    if fast_mode != 0 {
        cfl_cost = intra_model_rd(cm, x, plane, plane_bsize, tx_size, 0, (*cpi).do_border_pad);
    } else {
        av1_init_rd_stats(rd_stats);
        av1_txfm_rd_in_plane(
            x,
            cpi,
            rd_stats,
            i64::MAX as i64,
            0 as i64,
            plane,
            plane_bsize,
            tx_size,
            FTXS_NONE as i32 as FAST_TX_SEARCH_MODE,
        );
        av1_rd_cost_update((*x).rdmult, rd_stats);
        cfl_cost = (*rd_stats).rdcost;
    }
    (*mbmi).cfl_alpha_signs = orig_cfl_alpha_signs;
    (*mbmi).cfl_alpha_idx = orig_cfl_alpha_idx;
    return cfl_cost;
}
static cfl_dir_ls: [i32; 2] = [1, -1];
unsafe extern "C-unwind" fn cfl_pick_plane_parameter(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    plane: i32,
    tx_size: TX_SIZE,
    cfl_search_range: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !(cfl_search_range >= 1 && cfl_search_range <= (2 << 4) + 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"cfl_search_range >= 1 && cfl_search_range <= CFL_MAGS_SIZE\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search.c\0" as *const u8
                as *const core::ffi::c_char,
            643 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"cfl_pick_plane_parameter\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfl_search_range == CFL_MAGS_SIZE {
        return CFL_INDEX_ZERO;
    }
    let xd: *const MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    if cfg!(debug_assertions) as i32 != 0 && !((*mbmi).uv_mode as i32 == UV_CFL_PRED as i32) {
        crate::platform::ferrisma_assert_fail(
            b"mbmi->uv_mode == UV_CFL_PRED\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search.c\0" as *const u8
                as *const core::ffi::c_char,
            649 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"cfl_pick_plane_parameter\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let pd: *const MACROBLOCKD_PLANE =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const MACROBLOCKD_PLANE;
    let plane_bsize: BLOCK_SIZE =
        get_plane_block_size((*mbmi).bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
    let mut est_best_cfl_idx: i32 = CFL_INDEX_ZERO;
    let fast_mode: i32 = 1;
    let start_cfl_idx: i32 = CFL_INDEX_ZERO;
    let mut best_cfl_cost: i64 = cfl_compute_rd(
        cpi,
        x,
        plane,
        tx_size,
        plane_bsize,
        start_cfl_idx,
        fast_mode,
        0 as *mut RD_STATS,
    );
    let mut si: i32 = 0;
    while si < 2 {
        let dir: i32 = cfl_dir_ls[si as usize];
        let mut i: i32 = 1;
        while i < CFL_MAGS_SIZE {
            let cfl_idx: i32 = start_cfl_idx + dir * i;
            if cfl_idx < 0 || cfl_idx >= CFL_MAGS_SIZE {
                break;
            }
            let cfl_cost: i64 = cfl_compute_rd(
                cpi,
                x,
                plane,
                tx_size,
                plane_bsize,
                cfl_idx,
                fast_mode,
                0 as *mut RD_STATS,
            );
            if !(cfl_cost < best_cfl_cost) {
                break;
            }
            best_cfl_cost = cfl_cost;
            est_best_cfl_idx = cfl_idx;
            i += 1;
        }
        si += 1;
    }
    return est_best_cfl_idx;
}
#[inline]
unsafe extern "C-unwind" fn set_invalid_cfl_parameters(
    best_cfl_alpha_idx: *mut u8,
    best_cfl_alpha_signs: *mut i8,
) {
    *best_cfl_alpha_idx = 0 as u8;
    *best_cfl_alpha_signs = 0 as i8;
}
unsafe extern "C-unwind" fn cfl_pick_plane_rd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    plane: i32,
    tx_size: TX_SIZE,
    cfl_search_range: i32,
    cfl_rd_arr: *mut RD_STATS,
    est_best_cfl_idx: i32,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !(cfl_search_range >= 1 && cfl_search_range <= (2 << 4) + 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"cfl_search_range >= 1 && cfl_search_range <= CFL_MAGS_SIZE\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search.c\0" as *const u8
                as *const core::ffi::c_char,
            687 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"cfl_pick_plane_rd\0"))
                .as_ptr(),
        );
    } else {
    };
    let xd: *const MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    if cfg!(debug_assertions) as i32 != 0 && !((*mbmi).uv_mode as i32 == UV_CFL_PRED as i32) {
        crate::platform::ferrisma_assert_fail(
            b"mbmi->uv_mode == UV_CFL_PRED\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search.c\0" as *const u8
                as *const core::ffi::c_char,
            690 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"cfl_pick_plane_rd\0"))
                .as_ptr(),
        );
    } else {
    };
    let pd: *const MACROBLOCKD_PLANE =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const MACROBLOCKD_PLANE;
    let plane_bsize: BLOCK_SIZE =
        get_plane_block_size((*mbmi).bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
    let mut cfl_idx: i32 = 0;
    while cfl_idx < CFL_MAGS_SIZE {
        av1_invalid_rd_stats(&raw mut *cfl_rd_arr.offset(cfl_idx as isize));
        cfl_idx += 1;
    }
    let fast_mode: i32 = 0;
    let start_cfl_idx: i32 = est_best_cfl_idx;
    cfl_compute_rd(
        cpi,
        x,
        plane,
        tx_size,
        plane_bsize,
        start_cfl_idx,
        fast_mode,
        &raw mut *cfl_rd_arr.offset(start_cfl_idx as isize),
    );
    if cfl_search_range == 1 {
        return;
    }
    let mut si: i32 = 0;
    while si < 2 {
        let dir: i32 = cfl_dir_ls[si as usize];
        let mut i: i32 = 1;
        while i < cfl_search_range {
            let cfl_idx_0: i32 = start_cfl_idx + dir * i;
            if cfl_idx_0 < 0 || cfl_idx_0 >= CFL_MAGS_SIZE {
                break;
            }
            cfl_compute_rd(
                cpi,
                x,
                plane,
                tx_size,
                plane_bsize,
                cfl_idx_0,
                fast_mode,
                &raw mut *cfl_rd_arr.offset(cfl_idx_0 as isize),
            );
            i += 1;
        }
        si += 1;
    }
}
unsafe extern "C-unwind" fn cfl_rd_pick_alpha(
    x: *mut MACROBLOCK,
    cpi: *const AV1_COMP,
    tx_size: TX_SIZE,
    ref_best_rd: i64,
    cfl_search_range: i32,
    best_rd_stats: *mut RD_STATS,
    best_cfl_alpha_idx: *mut u8,
    best_cfl_alpha_signs: *mut i8,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !(cfl_search_range >= 1 && cfl_search_range <= (2 << 4) + 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"cfl_search_range >= 1 && cfl_search_range <= CFL_MAGS_SIZE\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search.c\0" as *const u8
                as *const core::ffi::c_char,
            750 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"cfl_rd_pick_alpha\0"))
                .as_ptr(),
        );
    } else {
    };
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let mut cfl_rd_arr_u: [RD_STATS; 33] = [RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    }; 33];
    let mut cfl_rd_arr_v: [RD_STATS; 33] = [RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    }; 33];
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mut est_best_cfl_idx_u: i32 = 0;
    let mut est_best_cfl_idx_v: i32 = 0;
    av1_invalid_rd_stats(best_rd_stats);
    (*xd).cfl.use_dc_pred_cache = 1 != 0;
    est_best_cfl_idx_u = cfl_pick_plane_parameter(cpi, x, 1, tx_size, cfl_search_range);
    est_best_cfl_idx_v = cfl_pick_plane_parameter(cpi, x, 2, tx_size, cfl_search_range);
    if cfl_search_range == 1 {
        if est_best_cfl_idx_u == CFL_INDEX_ZERO && est_best_cfl_idx_v == CFL_INDEX_ZERO {
            set_invalid_cfl_parameters(best_cfl_alpha_idx, best_cfl_alpha_signs);
            clear_cfl_dc_pred_cache_flags(&raw mut (*xd).cfl);
            return 0;
        }
        let mut cfl_alpha_u: i32 = 0;
        let mut cfl_alpha_v: i32 = 0;
        let mut cfl_sign_u: CFL_SIGN_TYPE = 0;
        let mut cfl_sign_v: CFL_SIGN_TYPE = 0;
        let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
        cfl_idx_to_sign_and_alpha(
            est_best_cfl_idx_u,
            &raw mut cfl_sign_u,
            &raw mut cfl_alpha_u,
        );
        cfl_idx_to_sign_and_alpha(
            est_best_cfl_idx_v,
            &raw mut cfl_sign_v,
            &raw mut cfl_alpha_v,
        );
        let joint_sign: i32 = cfl_sign_u as i32 * CFL_SIGNS as i32 as i32 + cfl_sign_v as i32 - 1;
        let rate_overhead: i32 = (*mode_costs).cfl_cost[joint_sign as usize]
            [CFL_PRED_U as i32 as usize][cfl_alpha_u as usize]
            + (*mode_costs).cfl_cost[joint_sign as usize][CFL_PRED_V as i32 as usize]
                [cfl_alpha_v as usize]
            + (*mode_costs).intra_uv_mode_cost[is_cfl_allowed(xd) as usize][(*mbmi).mode as usize]
                [UV_CFL_PRED as i32 as usize];
        if (rate_overhead as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (0 * (1 << RDDIV_BITS)) as i64
            > ref_best_rd
        {
            set_invalid_cfl_parameters(best_cfl_alpha_idx, best_cfl_alpha_signs);
            clear_cfl_dc_pred_cache_flags(&raw mut (*xd).cfl);
            return 0;
        }
    }
    cfl_pick_plane_rd(
        cpi,
        x,
        1,
        tx_size,
        cfl_search_range,
        cfl_rd_arr_u.as_mut_ptr(),
        est_best_cfl_idx_u,
    );
    cfl_pick_plane_rd(
        cpi,
        x,
        2,
        tx_size,
        cfl_search_range,
        cfl_rd_arr_v.as_mut_ptr(),
        est_best_cfl_idx_v,
    );
    clear_cfl_dc_pred_cache_flags(&raw mut (*xd).cfl);
    let mut ui: i32 = 0;
    while ui < CFL_MAGS_SIZE {
        if !(cfl_rd_arr_u[ui as usize].rate == i32::MAX) {
            let mut cfl_alpha_u_0: i32 = 0;
            let mut cfl_sign_u_0: CFL_SIGN_TYPE = 0;
            cfl_idx_to_sign_and_alpha(ui, &raw mut cfl_sign_u_0, &raw mut cfl_alpha_u_0);
            let mut vi: i32 = 0;
            while vi < CFL_MAGS_SIZE {
                if !(cfl_rd_arr_v[vi as usize].rate == i32::MAX) {
                    let mut cfl_alpha_v_0: i32 = 0;
                    let mut cfl_sign_v_0: CFL_SIGN_TYPE = 0;
                    cfl_idx_to_sign_and_alpha(vi, &raw mut cfl_sign_v_0, &raw mut cfl_alpha_v_0);
                    if !(cfl_sign_u_0 as i32 == CFL_SIGN_ZERO as i32
                        && cfl_sign_v_0 as i32 == CFL_SIGN_ZERO as i32)
                    {
                        let joint_sign_0: i32 =
                            cfl_sign_u_0 as i32 * CFL_SIGNS as i32 + cfl_sign_v_0 as i32 - 1;
                        let mut rd_stats: RD_STATS = cfl_rd_arr_u[ui as usize];
                        av1_merge_rd_stats(
                            &raw mut rd_stats,
                            &raw mut *cfl_rd_arr_v.as_mut_ptr().offset(vi as isize),
                        );
                        if rd_stats.rate != i32::MAX {
                            rd_stats.rate += (*mode_costs).cfl_cost[joint_sign_0 as usize]
                                [CFL_PRED_U as i32 as usize]
                                [cfl_alpha_u_0 as usize];
                            rd_stats.rate += (*mode_costs).cfl_cost[joint_sign_0 as usize]
                                [CFL_PRED_V as i32 as usize]
                                [cfl_alpha_v_0 as usize];
                        }
                        av1_rd_cost_update((*x).rdmult, &raw mut rd_stats);
                        if rd_stats.rdcost < (*best_rd_stats).rdcost {
                            *best_rd_stats = rd_stats;
                            *best_cfl_alpha_idx =
                                ((cfl_alpha_u_0 << CFL_ALPHABET_SIZE_LOG2) + cfl_alpha_v_0) as u8;
                            *best_cfl_alpha_signs = joint_sign_0 as i8;
                        }
                    }
                }
                vi += 1;
            }
        }
        ui += 1;
    }
    if (*best_rd_stats).rdcost >= ref_best_rd {
        av1_invalid_rd_stats(best_rd_stats);
        set_invalid_cfl_parameters(best_cfl_alpha_idx, best_cfl_alpha_signs);
        return 0;
    }
    return 1;
}
unsafe extern "C-unwind" fn should_prune_chroma_smooth_pred_based_on_source_variance(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
) -> bool {
    if !(*cpi).sf.intra_sf.prune_smooth_intra_mode_for_chroma {
        return 0 != 0;
    }
    let mut i: i32 = AOM_PLANE_U;
    while i < av1_num_planes(&(*cpi).common) {
        let variance: u32 = av1_get_perpixel_variance_facade(
            cpi as *const AV1_COMP,
            &(*x).e_mbd,
            &(*((*x).plane).as_ptr().offset(i as isize)).src,
            bsize,
            i,
        ) as u32;
        if variance >= 20 as u32 {
            return 0 != 0;
        }
        i += 1;
    }
    return 1 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_rd_pick_intra_sbuv_mode"
)]
pub unsafe extern "C-unwind" fn av1_rd_pick_intra_sbuv_mode(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rate: *mut i32,
    rate_tokenonly: *mut i32,
    distortion: *mut i64,
    skippable: *mut u8,
    bsize: BLOCK_SIZE,
    max_tx_size: TX_SIZE,
) -> i64 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    if cfg!(debug_assertions) as i32 != 0 && is_inter_block(mbmi) != 0 {
        crate::platform::ferrisma_assert_fail(
            b"!is_inter_block(mbmi)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search.c\0" as *const u8
                as *const core::ffi::c_char,
            871 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"av1_rd_pick_intra_sbuv_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut best_mbmi: MB_MODE_INFO = *mbmi;
    let mut best_rd: i64 = i64::MAX as i64;
    let mut this_rd: i64 = 0;
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let intra_mode_cfg: *const IntraModeCfg = &(*cpi).oxcf.intra_mode_cfg;
    init_sbuv_mode(mbmi);
    if !(*xd).is_chroma_ref {
        *rate = 0;
        *rate_tokenonly = 0;
        *distortion = 0 as i64;
        *skippable = 1 as u8;
        return i64::MAX as i64;
    }
    (*xd).cfl.store_y = store_cfl_required_rdo(cm, x) as i32;
    if (*xd).cfl.store_y != 0 {
        av1_encode_intra_block_plane(
            cpi as *const AV1_COMP,
            x,
            (*mbmi).bsize,
            AOM_PLANE_Y,
            DRY_RUN_NORMAL as i32 as RUN_TYPE,
            (*cpi).optimize_seg_arr[(*mbmi).segment_id() as usize],
        );
        (*xd).cfl.store_y = 0;
    }
    let mut intra_search_state: IntraModeSearchState = IntraModeSearchState {
        best_intra_mode: 0,
        skip_intra_modes: 0,
        directional_mode_skip_mask: [0; 13],
        dir_mode_skip_mask_ready: 0,
        rate_uv_intra: 0,
        rate_uv_tokenonly: 0,
        dist_uvs: 0,
        skip_uvs: 0,
        mode_uv: 0,
        pmi_uv: PALETTE_MODE_INFO {
            palette_colors: [0; 24],
            palette_size: [0; 2],
        },
        uv_angle_delta: 0,
    };
    init_intra_mode_search_state(&raw mut intra_search_state);
    let cfl_allowed: CFL_ALLOWED_TYPE = is_cfl_allowed(xd) as CFL_ALLOWED_TYPE;
    let mut current_block_32: u64;
    let mut mode_idx: i32 = 0;
    while mode_idx < UV_INTRA_MODES as i32 {
        let mut this_rate: i32 = 0;
        let mut tokenonly_rd_stats: RD_STATS = RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        };
        let uv_mode: UV_PREDICTION_MODE = uv_rd_search_mode_order[mode_idx as usize];
        let mode_rate: i32 = (*mode_costs).intra_uv_mode_cost[cfl_allowed as usize]
            [(*mbmi).mode as usize][uv_mode as usize];
        if !((mode_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (0 * (1 << RDDIV_BITS)) as i64
            > best_rd)
        {
            let intra_mode: PREDICTION_MODE = get_uv_mode(uv_mode);
            let is_diagonal_mode: i32 = av1_is_diagonal_mode(intra_mode) as i32;
            let is_directional_mode: i32 = av1_is_directional_mode(intra_mode) as i32;
            if !(is_diagonal_mode != 0 && !(*cpi).oxcf.intra_mode_cfg.enable_diagonal_intra) {
                if !(is_directional_mode != 0
                    && !(*cpi).oxcf.intra_mode_cfg.enable_directional_intra)
                {
                    if !((*cpi).sf.intra_sf.intra_uv_mode_mask
                        [txsize_sqr_up_map[max_tx_size as usize] as usize]
                        & 1 << uv_mode as i32
                        == 0)
                    {
                        if !(!(*intra_mode_cfg).enable_smooth_intra
                            && uv_mode as i32 >= UV_SMOOTH_PRED as i32
                            && uv_mode as i32 <= UV_SMOOTH_H_PRED as i32)
                        {
                            if !(!(*intra_mode_cfg).enable_paeth_intra
                                && uv_mode as i32 == UV_PAETH_PRED as i32)
                            {
                                if cfg!(debug_assertions) as i32 != 0
                                    && !(((*mbmi).mode as i32) < INTRA_MODES as i32)
                                {
                                    crate::platform::ferrisma_assert_fail(
                                        b"mbmi->mode < INTRA_MODES\0" as *const u8
                                            as *const core::ffi::c_char,
                                        b"upstream/aom/av1/encoder/intra_mode_search.c\0"
                                            as *const u8 as *const core::ffi::c_char,
                                        938 as u32,
                                        (::core::mem::transmute::<
                                            [u8; 28],
                                            [core::ffi::c_char; 28],
                                        >(*b"av1_rd_pick_intra_sbuv_mode\0"))
                                            .as_ptr(),
                                    );
                                } else {
                                };
                                if !((*cpi).sf.intra_sf.prune_chroma_modes_using_luma_winner != 0
                                    && av1_derived_chroma_intra_mode_used_flag
                                        [(*mbmi).mode as usize]
                                        as i32
                                        & 1 << uv_mode as i32
                                        == 0)
                                {
                                    (*mbmi).uv_mode = uv_mode;
                                    let sf: *const SPEED_FEATURES = &(*cpi).sf;
                                    (*mbmi).angle_delta[PLANE_TYPE_UV as i32 as usize] = 0 as i8;
                                    if uv_mode as i32 == UV_CFL_PRED as i32 {
                                        if cfl_allowed == 0 || !(*intra_mode_cfg).enable_cfl_intra {
                                            current_block_32 = 0;
                                        } else {
                                            if cfg!(debug_assertions) as i32 != 0
                                                && is_directional_mode != 0
                                            {
                                                crate::platform::ferrisma_assert_fail(
                                                    b"!is_directional_mode\0" as *const u8
                                                        as *const core::ffi::c_char,
                                                    b"upstream/aom/av1/encoder/intra_mode_search.c\0"
                                                        as *const u8 as *const core::ffi::c_char,
                                                    950 as u32,
                                                    (::core::mem::transmute::<
                                                        [u8; 28],
                                                        [core::ffi::c_char; 28],
                                                    >(*b"av1_rd_pick_intra_sbuv_mode\0"))
                                                        .as_ptr(),
                                                );
                                            } else {
                                            };
                                            let uv_tx_size: TX_SIZE =
                                                av1_get_tx_size(AOM_PLANE_U, xd) as TX_SIZE;
                                            if cfl_rd_pick_alpha(
                                                x,
                                                cpi,
                                                uv_tx_size,
                                                best_rd,
                                                (*sf).intra_sf.cfl_search_range,
                                                &raw mut tokenonly_rd_stats,
                                                &raw mut (*mbmi).cfl_alpha_idx,
                                                &raw mut (*mbmi).cfl_alpha_signs,
                                            ) == 0
                                            {
                                                current_block_32 = 0;
                                            } else {
                                                current_block_32 = 1;
                                            }
                                        }
                                    } else if is_directional_mode != 0
                                        && av1_use_angle_delta((*mbmi).bsize) != 0
                                        && (*intra_mode_cfg).enable_angle_delta as i32 != 0
                                    {
                                        if (*sf).intra_sf.chroma_intra_pruning_with_hog != 0
                                            && intra_search_state.dir_mode_skip_mask_ready == 0
                                        {
                                            static thresh: [[f32; 4]; 2] = [
                                                [-1.2f32, 0.0f32, 0.0f32, 1.2f32],
                                                [-1.2f32, -1.2f32, -0.6f32, 0.4f32],
                                            ];
                                            let is_chroma: i32 = 1;
                                            let is_intra_frame: i32 =
                                                frame_is_intra_only(cm) as i32;
                                            prune_intra_mode_with_hog(
                                                x,
                                                bsize,
                                                (*(*cm).seq_params).sb_size,
                                                thresh[is_intra_frame as usize][((*sf)
                                                    .intra_sf
                                                    .chroma_intra_pruning_with_hog
                                                    - 1)
                                                    as usize],
                                                (intra_search_state.directional_mode_skip_mask)
                                                    .as_mut_ptr(),
                                                is_chroma,
                                            );
                                            intra_search_state.dir_mode_skip_mask_ready = 1;
                                        }
                                        if intra_search_state.directional_mode_skip_mask
                                            [uv_mode as usize]
                                            != 0
                                        {
                                            current_block_32 = 0;
                                        } else {
                                            let rate_overhead: i32 = (*mode_costs)
                                                .intra_uv_mode_cost
                                                [cfl_allowed as usize]
                                                [(*mbmi).mode as usize]
                                                [uv_mode as usize];
                                            if rd_pick_intra_angle_sbuv(
                                                cpi,
                                                x,
                                                bsize,
                                                rate_overhead,
                                                best_rd,
                                                &raw mut this_rate,
                                                &raw mut tokenonly_rd_stats,
                                            ) == 0
                                            {
                                                current_block_32 = 0;
                                            } else {
                                                current_block_32 = 1;
                                            }
                                        }
                                    } else if uv_mode as i32 == UV_SMOOTH_PRED as i32
                                        && should_prune_chroma_smooth_pred_based_on_source_variance(
                                            cpi, x, bsize,
                                        ) as i32
                                            != 0
                                    {
                                        current_block_32 = 0;
                                    } else if av1_txfm_uvrd(
                                        cpi,
                                        x,
                                        &raw mut tokenonly_rd_stats,
                                        bsize,
                                        best_rd,
                                    ) == 0
                                    {
                                        current_block_32 = 0;
                                    } else {
                                        current_block_32 = 1;
                                    }
                                    match current_block_32 {
                                        0 => {}
                                        _ => {
                                            let mode_cost: i32 = (*mode_costs).intra_uv_mode_cost
                                                [cfl_allowed as usize]
                                                [(*mbmi).mode as usize]
                                                [uv_mode as usize];
                                            this_rate = tokenonly_rd_stats.rate
                                                + intra_mode_info_cost_uv(
                                                    cpi, x, mbmi, bsize, mode_cost,
                                                );
                                            this_rd = (this_rate as i64 * (*x).rdmult as i64
                                                + (1 << 9 >> 1) as i64
                                                >> 9)
                                                + tokenonly_rd_stats.dist
                                                    * (1 << RDDIV_BITS) as i64;
                                            if this_rd < best_rd {
                                                best_mbmi = *mbmi;
                                                best_rd = this_rd;
                                                *rate = this_rate;
                                                *rate_tokenonly = tokenonly_rd_stats.rate;
                                                *distortion = tokenonly_rd_stats.dist;
                                                *skippable = tokenonly_rd_stats.skip_txfm;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        mode_idx += 1;
    }
    let try_palette: i32 = ((*cpi).oxcf.tool_cfg.enable_palette as i32 != 0
        && av1_allow_palette(
            (*cpi).common.features.allow_screen_content_tools as i32,
            (*mbmi).bsize,
        ) != 0) as i32;
    if try_palette != 0 {
        let best_palette_color_map: *mut u8 =
            ((*(*x).palette_buffer).best_palette_color_map).as_mut_ptr();
        av1_rd_pick_palette_intra_sbuv(
            cpi as *const AV1_COMP,
            x as *mut macroblock,
            (*mode_costs).intra_uv_mode_cost[cfl_allowed as usize][(*mbmi).mode as usize]
                [UV_DC_PRED as i32 as usize],
            best_palette_color_map,
            &raw mut best_mbmi,
            &raw mut best_rd,
            rate,
            rate_tokenonly,
            distortion,
            skippable,
        );
    }
    *mbmi = best_mbmi;
    if cfg!(debug_assertions) as i32 != 0 && !(best_rd < 9223372036854775807 as i64) {
        crate::platform::ferrisma_assert_fail(
            b"best_rd < INT64_MAX\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search.c\0" as *const u8
                as *const core::ffi::c_char,
            1027 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"av1_rd_pick_intra_sbuv_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return best_rd;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_search_palette_mode"
)]
pub unsafe extern "C-unwind" fn av1_search_palette_mode(
    intra_search_state: *mut IntraModeSearchState,
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    ref_frame_cost: u32,
    ctx: *mut PICK_MODE_CONTEXT,
    this_rd_cost: *mut RD_STATS,
    best_rd: i64,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mbmi: *mut MB_MODE_INFO = *((*x).e_mbd.mi).offset(0);
    let pmi: *mut PALETTE_MODE_INFO = &raw mut (*mbmi).palette_mode_info;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mut rate2: i32 = 0;
    let mut distortion2: i64 = 0 as i64;
    let mut best_rd_palette: i64 = best_rd;
    let mut this_rd: i64 = 0;
    let mut skippable: i32 = 0;
    let best_palette_color_map: *mut u8 =
        ((*(*x).palette_buffer).best_palette_color_map).as_mut_ptr();
    let color_map: *mut u8 = (*xd).plane[0].color_index_map;
    let mut best_mbmi_palette: MB_MODE_INFO = *mbmi;
    let mut best_tx_type_map = core::mem::MaybeUninit::<[u8; 1024]>::uninit();
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let intra_mode_cost: *const i32 =
        ((*mode_costs).mbmode_cost[size_group_lookup[bsize as usize] as usize]).as_ptr();
    let rows: i32 = block_size_high[bsize as usize] as i32;
    let cols: i32 = block_size_wide[bsize as usize] as i32;
    (*mbmi).mode = DC_PRED as i32 as PREDICTION_MODE;
    (*mbmi).uv_mode = UV_DC_PRED as i32 as UV_PREDICTION_MODE;
    (*mbmi).ref_frame[0] = INTRA_FRAME as i32 as MV_REFERENCE_FRAME;
    (*mbmi).ref_frame[1] = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
    memset(
        &raw mut (*pmi).palette_size as *mut [u8; 2] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[u8; 2]>() as usize,
    );
    let mut rd_stats_y: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_invalid_rd_stats(&raw mut rd_stats_y);
    av1_rd_pick_palette_intra_sby(
        cpi as *const AV1_COMP,
        x as *mut macroblock,
        bsize,
        *intra_mode_cost.offset(DC_PRED as i32 as isize),
        &raw mut best_mbmi_palette,
        best_palette_color_map,
        &raw mut best_rd_palette,
        &raw mut rd_stats_y.rate,
        0 as *mut i32,
        &raw mut rd_stats_y.dist,
        &raw mut rd_stats_y.skip_txfm,
        0 as *mut i32,
        ctx as *mut PICK_MODE_CONTEXT,
        best_tx_type_map.as_mut_ptr() as *mut u8,
    );
    if rd_stats_y.rate == i32::MAX || (*pmi).palette_size[0] as i32 == 0 {
        (*this_rd_cost).rdcost = i64::MAX as i64;
        return skippable;
    }
    memcpy(
        (*xd).tx_type_map as *mut core::ffi::c_void,
        best_tx_type_map.as_mut_ptr() as *const core::ffi::c_void,
        ((*ctx).num_4x4_blk as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
    memcpy(
        color_map as *mut core::ffi::c_void,
        best_palette_color_map as *const core::ffi::c_void,
        ((rows * cols) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
    skippable = rd_stats_y.skip_txfm as i32;
    distortion2 = rd_stats_y.dist;
    rate2 = (rd_stats_y.rate as u32).wrapping_add(ref_frame_cost) as i32;
    if num_planes > 1 {
        if (*intra_search_state).rate_uv_intra == i32::MAX {
            let uv_tx: TX_SIZE = av1_get_tx_size(AOM_PLANE_U, xd);
            av1_rd_pick_intra_sbuv_mode(
                cpi,
                x,
                &raw mut (*intra_search_state).rate_uv_intra,
                &raw mut (*intra_search_state).rate_uv_tokenonly,
                &raw mut (*intra_search_state).dist_uvs,
                &raw mut (*intra_search_state).skip_uvs,
                bsize,
                uv_tx,
            );
            (*intra_search_state).mode_uv = (*mbmi).uv_mode;
            (*intra_search_state).pmi_uv = *pmi;
            (*intra_search_state).uv_angle_delta =
                (*mbmi).angle_delta[PLANE_TYPE_UV as i32 as usize];
        }
        (*mbmi).uv_mode = (*intra_search_state).mode_uv;
        (*pmi).palette_size[1] = (*intra_search_state).pmi_uv.palette_size[1];
        if (*pmi).palette_size[1] as i32 > 0 {
            memcpy(
                ((*pmi).palette_colors)
                    .as_mut_ptr()
                    .offset(PALETTE_MAX_SIZE as isize) as *mut core::ffi::c_void,
                ((*intra_search_state).pmi_uv.palette_colors)
                    .as_mut_ptr()
                    .offset(PALETTE_MAX_SIZE as isize) as *const core::ffi::c_void,
                ((2 * PALETTE_MAX_SIZE) as usize)
                    .wrapping_mul(::core::mem::size_of::<u16>() as usize),
            );
        }
        (*mbmi).angle_delta[PLANE_TYPE_UV as i32 as usize] = (*intra_search_state).uv_angle_delta;
        skippable = (skippable != 0 && (*intra_search_state).skip_uvs as i32 != 0) as i32;
        distortion2 += (*intra_search_state).dist_uvs;
        rate2 += (*intra_search_state).rate_uv_intra;
    }
    if skippable != 0 {
        rate2 -= rd_stats_y.rate;
        if num_planes > 1 {
            rate2 -= (*intra_search_state).rate_uv_tokenonly;
        }
        rate2 += (*mode_costs).skip_txfm_cost[av1_get_skip_txfm_context(xd) as usize][1];
    } else {
        rate2 += (*mode_costs).skip_txfm_cost[av1_get_skip_txfm_context(xd) as usize][0];
    }
    this_rd = (rate2 as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + distortion2 * (1 << RDDIV_BITS) as i64;
    (*this_rd_cost).rate = rate2;
    (*this_rd_cost).dist = distortion2;
    (*this_rd_cost).rdcost = this_rd;
    return skippable;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_search_palette_mode_luma"
)]
pub unsafe extern "C-unwind" fn av1_search_palette_mode_luma(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    ref_frame_cost: u32,
    ctx: *mut PICK_MODE_CONTEXT,
    this_rd_cost: *mut RD_STATS,
    best_rd: i64,
) {
    let mbmi: *mut MB_MODE_INFO = *((*x).e_mbd.mi).offset(0);
    let pmi: *mut PALETTE_MODE_INFO = &raw mut (*mbmi).palette_mode_info;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mut best_rd_palette: i64 = best_rd;
    let mut this_rd: i64 = 0;
    let best_palette_color_map: *mut u8 =
        ((*(*x).palette_buffer).best_palette_color_map).as_mut_ptr();
    let color_map: *mut u8 = (*xd).plane[0].color_index_map;
    let mut best_mbmi_palette: MB_MODE_INFO = *mbmi;
    let mut best_tx_type_map = core::mem::MaybeUninit::<[u8; 1024]>::uninit();
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let intra_mode_cost: *const i32 =
        ((*mode_costs).mbmode_cost[size_group_lookup[bsize as usize] as usize]).as_ptr();
    let rows: i32 = block_size_high[bsize as usize] as i32;
    let cols: i32 = block_size_wide[bsize as usize] as i32;
    (*mbmi).mode = DC_PRED as i32 as PREDICTION_MODE;
    (*mbmi).uv_mode = UV_DC_PRED as i32 as UV_PREDICTION_MODE;
    (*mbmi).ref_frame[0] = INTRA_FRAME as i32 as MV_REFERENCE_FRAME;
    (*mbmi).ref_frame[1] = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
    memset(
        &raw mut (*pmi).palette_size as *mut [u8; 2] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[u8; 2]>() as usize,
    );
    let mut rd_stats_y: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_invalid_rd_stats(&raw mut rd_stats_y);
    av1_rd_pick_palette_intra_sby(
        cpi as *const AV1_COMP,
        x as *mut macroblock,
        bsize,
        *intra_mode_cost.offset(DC_PRED as i32 as isize),
        &raw mut best_mbmi_palette,
        best_palette_color_map,
        &raw mut best_rd_palette,
        &raw mut rd_stats_y.rate,
        0 as *mut i32,
        &raw mut rd_stats_y.dist,
        &raw mut rd_stats_y.skip_txfm,
        0 as *mut i32,
        ctx as *mut PICK_MODE_CONTEXT,
        best_tx_type_map.as_mut_ptr() as *mut u8,
    );
    if rd_stats_y.rate == i32::MAX || (*pmi).palette_size[0] as i32 == 0 {
        (*this_rd_cost).rdcost = i64::MAX as i64;
        return;
    }
    memcpy(
        (*xd).tx_type_map as *mut core::ffi::c_void,
        best_tx_type_map.as_mut_ptr() as *const core::ffi::c_void,
        ((*ctx).num_4x4_blk as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
    memcpy(
        color_map as *mut core::ffi::c_void,
        best_palette_color_map as *const core::ffi::c_void,
        ((rows * cols) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
    rd_stats_y.rate = (rd_stats_y.rate as u32).wrapping_add(ref_frame_cost) as i32 as i32;
    if rd_stats_y.skip_txfm != 0 {
        rd_stats_y.rate = ref_frame_cost.wrapping_add(
            (*mode_costs).skip_txfm_cost[av1_get_skip_txfm_context(xd) as usize][1] as u32,
        ) as i32;
    } else {
        rd_stats_y.rate += (*mode_costs).skip_txfm_cost[av1_get_skip_txfm_context(xd) as usize][0];
    }
    this_rd = (rd_stats_y.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + rd_stats_y.dist * (1 << RDDIV_BITS) as i64;
    (*this_rd_cost).rate = rd_stats_y.rate;
    (*this_rd_cost).dist = rd_stats_y.dist;
    (*this_rd_cost).rdcost = this_rd;
    (*this_rd_cost).skip_txfm = rd_stats_y.skip_txfm;
}
#[inline]
unsafe extern "C-unwind" fn intra_block_yrd(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    bmode_costs: *const i32,
    best_rd: *mut i64,
    rate: *mut i32,
    rate_tokenonly: *mut i32,
    distortion: *mut i64,
    skippable: *mut u8,
    best_mbmi: *mut MB_MODE_INFO,
    ctx: *mut PICK_MODE_CONTEXT,
) -> i32 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mut rd_stats: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let ref_best_rd: i64 = if (*cpi).sf.tx_sf.use_rd_based_breakout_for_intra_tx_search as i32 != 0
    {
        *best_rd
    } else {
        i64::MAX as i64
    };
    av1_pick_uniform_tx_size_type_yrd(cpi, x, &raw mut rd_stats, bsize, ref_best_rd);
    if rd_stats.rate == i32::MAX {
        return 0;
    }
    let mut this_rate_tokenonly: i32 = rd_stats.rate;
    if (*xd).lossless[(*mbmi).segment_id() as usize] == 0
        && block_signals_txsize((*mbmi).bsize) != 0
    {
        this_rate_tokenonly -= tx_size_cost(x, bsize, (*mbmi).tx_size);
    }
    let this_rate: i32 = rd_stats.rate
        + intra_mode_info_cost_y(
            cpi,
            x,
            mbmi,
            bsize,
            *bmode_costs.offset((*mbmi).mode as isize),
            0,
        ) as i32;
    let this_rd: i64 = (this_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + rd_stats.dist * (1 << RDDIV_BITS) as i64;
    if this_rd < *best_rd {
        *best_mbmi = *mbmi;
        *best_rd = this_rd;
        *rate = this_rate;
        *rate_tokenonly = this_rate_tokenonly;
        *distortion = rd_stats.dist;
        *skippable = rd_stats.skip_txfm;
        memcpy(
            (*ctx).tx_type_map as *mut core::ffi::c_void,
            (*xd).tx_type_map as *const core::ffi::c_void,
            ((*ctx).num_4x4_blk as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
        );
        return 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn handle_filter_intra_mode(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    ctx: *const PICK_MODE_CONTEXT,
    rd_stats_y: *mut RD_STATS,
    mode_cost: i32,
    best_rd: i64,
    mut best_rd_so_far: i64,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    if cfg!(debug_assertions) as i32 != 0
        && !((*mbmi).mode as i32 == DC_PRED as i32
            && av1_filter_intra_allowed_bsize(&(*cpi).common, bsize) != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"mbmi->mode == DC_PRED && av1_filter_intra_allowed_bsize(&cpi->common, bsize)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search.c\0" as *const u8
                as *const core::ffi::c_char,
            1247 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"handle_filter_intra_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut rd_stats_y_fi: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut filter_intra_selected_flag: i32 = 0;
    let mut best_tx_size: TX_SIZE = (*mbmi).tx_size;
    let mut best_fi_mode: FILTER_INTRA_MODE = FILTER_DC_PRED as i32 as FILTER_INTRA_MODE;
    let mut best_tx_type_map = core::mem::MaybeUninit::<[u8; 1024]>::uninit();
    memcpy(
        best_tx_type_map.as_mut_ptr() as *mut core::ffi::c_void,
        (*xd).tx_type_map as *const core::ffi::c_void,
        ((*ctx).num_4x4_blk as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
    (*mbmi).filter_intra_mode_info.use_filter_intra = 1 as u8;
    let mut fi_mode: FILTER_INTRA_MODE = FILTER_DC_PRED as i32 as FILTER_INTRA_MODE;
    while (fi_mode as i32) < FILTER_INTRA_MODES as i32 {
        (*mbmi).filter_intra_mode_info.filter_intra_mode = fi_mode;
        av1_pick_uniform_tx_size_type_yrd(cpi, x, &raw mut rd_stats_y_fi, bsize, best_rd);
        if !(rd_stats_y_fi.rate == i32::MAX) {
            let this_rate_tmp: i32 = rd_stats_y_fi.rate
                + intra_mode_info_cost_y(cpi, x, mbmi, bsize, mode_cost, 0) as i32;
            let this_rd_tmp: i64 =
                (this_rate_tmp as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                    + rd_stats_y_fi.dist * (1 << RDDIV_BITS) as i64;
            if this_rd_tmp != i64::MAX as i64 && this_rd_tmp / 2 as i64 > best_rd {
                break;
            }
            if this_rd_tmp < best_rd_so_far {
                best_tx_size = (*mbmi).tx_size;
                memcpy(
                    best_tx_type_map.as_mut_ptr() as *mut core::ffi::c_void,
                    (*xd).tx_type_map as *const core::ffi::c_void,
                    ((*ctx).num_4x4_blk as usize)
                        .wrapping_mul(::core::mem::size_of::<u8>() as usize),
                );
                best_fi_mode = fi_mode;
                *rd_stats_y = rd_stats_y_fi;
                filter_intra_selected_flag = 1;
                best_rd_so_far = this_rd_tmp;
            }
        }
        fi_mode = fi_mode.wrapping_add(1);
    }
    (*mbmi).tx_size = best_tx_size;
    memcpy(
        (*xd).tx_type_map as *mut core::ffi::c_void,
        best_tx_type_map.as_mut_ptr() as *const core::ffi::c_void,
        ((*ctx).num_4x4_blk as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
    if filter_intra_selected_flag != 0 {
        (*mbmi).filter_intra_mode_info.use_filter_intra = 1 as u8;
        (*mbmi).filter_intra_mode_info.filter_intra_mode = best_fi_mode;
    } else {
        (*mbmi).filter_intra_mode_info.use_filter_intra = 0 as u8;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_handle_intra_y_mode"
)]
pub unsafe extern "C-unwind" fn av1_handle_intra_y_mode(
    intra_search_state: *mut IntraModeSearchState,
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    ref_frame_cost: u32,
    ctx: *const PICK_MODE_CONTEXT,
    rd_stats_y: *mut RD_STATS,
    best_rd: i64,
    mode_cost_y: *mut i32,
    rd_y: *mut i64,
    best_model_rd: *mut i64,
    top_intra_model_rd: *mut i64,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let intra_sf: *const INTRA_MODE_SPEED_FEATURES = &(*cpi).sf.intra_sf;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    if cfg!(debug_assertions) as i32 != 0 && !((*mbmi).ref_frame[0] as i32 == INTRA_FRAME as i32) {
        crate::platform::ferrisma_assert_fail(
            b"mbmi->ref_frame[0] == INTRA_FRAME\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search.c\0" as *const u8
                as *const core::ffi::c_char,
            1303 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"av1_handle_intra_y_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mode: PREDICTION_MODE = (*mbmi).mode;
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let mode_cost: i32 = ((*mode_costs).mbmode_cost[size_group_lookup[bsize as usize] as usize]
        [mode as usize] as u32)
        .wrapping_add(ref_frame_cost) as i32;
    let skip_ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
    let known_rate: i32 = mode_cost + (*mode_costs).skip_txfm_cost[skip_ctx as usize][0];
    let known_rd: i64 = (known_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + (0 * (1 << RDDIV_BITS)) as i64;
    if known_rd > best_rd {
        (*intra_search_state).skip_intra_modes = 1;
        return 0;
    }
    let is_directional_mode: i32 = av1_is_directional_mode(mode) as i32;
    if is_directional_mode != 0
        && av1_use_angle_delta(bsize) != 0
        && (*cpi).oxcf.intra_mode_cfg.enable_angle_delta as i32 != 0
    {
        if (*intra_sf).intra_pruning_with_hog != 0
            && (*intra_search_state).dir_mode_skip_mask_ready == 0
        {
            let thresh: [f32; 4] = [-1.2f32, 0.0f32, 0.0f32, 1.2f32];
            let is_chroma: i32 = 0;
            prune_intra_mode_with_hog(
                x,
                bsize,
                (*(*cm).seq_params).sb_size,
                thresh[((*intra_sf).intra_pruning_with_hog - 1) as usize],
                ((*intra_search_state).directional_mode_skip_mask).as_mut_ptr(),
                is_chroma,
            );
            (*intra_search_state).dir_mode_skip_mask_ready = 1;
        }
        if (*intra_search_state).directional_mode_skip_mask[mode as usize] != 0 {
            return 0;
        }
    }
    let tx_size: TX_SIZE = (if (TX_32X32 as i32) < max_txsize_lookup[bsize as usize] as i32 {
        TX_32X32 as i32
    } else {
        max_txsize_lookup[bsize as usize] as i32
    }) as TX_SIZE;
    let this_model_rd: i64 = intra_model_rd(
        &(*cpi).common,
        x,
        0,
        bsize,
        tx_size,
        1,
        (*cpi).do_border_pad,
    ) as i64;
    let model_rd_index_for_pruning: i32 = get_model_rd_index_for_pruning(x, intra_sf) as i32;
    if prune_intra_y_mode(
        this_model_rd,
        best_model_rd,
        top_intra_model_rd,
        (*intra_sf).top_intra_model_count_allowed,
        model_rd_index_for_pruning,
    ) != 0
    {
        return 0;
    }
    av1_init_rd_stats(rd_stats_y);
    av1_pick_uniform_tx_size_type_yrd(cpi, x, rd_stats_y, bsize, best_rd);
    if mode as i32 == DC_PRED as i32 && av1_filter_intra_allowed_bsize(cm, bsize) != 0 {
        let mut try_filter_intra: i32 = 1;
        let mut best_rd_so_far: i64 = i64::MAX as i64;
        if (*rd_stats_y).rate != i32::MAX {
            (*mbmi).filter_intra_mode_info.use_filter_intra = 0 as u8;
            let tmp_rate: i32 = (*rd_stats_y).rate
                + intra_mode_info_cost_y(cpi, x, mbmi, bsize, mode_cost, 0) as i32;
            best_rd_so_far = (tmp_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                + (*rd_stats_y).dist * (1 << RDDIV_BITS) as i64;
            try_filter_intra = (best_rd_so_far / 2 as i64 <= best_rd) as i32;
        } else if (*intra_sf).skip_filter_intra_in_inter_frames >= 1 {
            try_filter_intra = 0;
        }
        if try_filter_intra != 0 {
            handle_filter_intra_mode(
                cpi,
                x,
                bsize,
                ctx,
                rd_stats_y,
                mode_cost,
                best_rd,
                best_rd_so_far,
            );
        }
    }
    if (*rd_stats_y).rate == i32::MAX {
        return 0;
    }
    *mode_cost_y = intra_mode_info_cost_y(cpi, x, mbmi, bsize, mode_cost, 0);
    let rate_y: i32 = if (*rd_stats_y).skip_txfm as i32 != 0 {
        (*mode_costs).skip_txfm_cost[skip_ctx as usize][1]
    } else {
        (*rd_stats_y).rate
    };
    *rd_y = ((rate_y + *mode_cost_y) as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + (*rd_stats_y).dist * (1 << RDDIV_BITS) as i64;
    if best_rd < i64::MAX as i64 / 2 as i64 && *rd_y > best_rd + (best_rd >> 2) {
        (*intra_search_state).skip_intra_modes = 1;
        return 0;
    }
    return 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_search_intra_uv_modes_in_interframe"
)]
pub unsafe extern "C-unwind" fn av1_search_intra_uv_modes_in_interframe(
    intra_search_state: *mut IntraModeSearchState,
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    rd_stats: *mut RD_STATS,
    rd_stats_y: *const RD_STATS,
    rd_stats_uv: *mut RD_STATS,
    best_rd: i64,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    if cfg!(debug_assertions) as i32 != 0 && !((*mbmi).ref_frame[0] as i32 == INTRA_FRAME as i32) {
        crate::platform::ferrisma_assert_fail(
            b"mbmi->ref_frame[0] == INTRA_FRAME\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search.c\0" as *const u8
                as *const core::ffi::c_char,
            1393 as u32,
            (::core::mem::transmute::<[u8; 40], [core::ffi::c_char; 40]>(
                *b"av1_search_intra_uv_modes_in_interframe\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let pmi: *mut PALETTE_MODE_INFO = &raw mut (*mbmi).palette_mode_info;
    let try_palette: i32 = ((*cpi).oxcf.tool_cfg.enable_palette as i32 != 0
        && av1_allow_palette(
            (*cm).features.allow_screen_content_tools as i32,
            (*mbmi).bsize,
        ) != 0) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !((*intra_search_state).rate_uv_intra == 2147483647) {
        crate::platform::ferrisma_assert_fail(
            b"intra_search_state->rate_uv_intra == INT_MAX\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search.c\0" as *const u8
                as *const core::ffi::c_char,
            1401 as u32,
            (::core::mem::transmute::<[u8; 40], [core::ffi::c_char; 40]>(
                *b"av1_search_intra_uv_modes_in_interframe\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let uv_tx: TX_SIZE = av1_get_tx_size(AOM_PLANE_U, xd) as TX_SIZE;
    av1_rd_pick_intra_sbuv_mode(
        cpi,
        x,
        &raw mut (*intra_search_state).rate_uv_intra,
        &raw mut (*intra_search_state).rate_uv_tokenonly,
        &raw mut (*intra_search_state).dist_uvs,
        &raw mut (*intra_search_state).skip_uvs,
        bsize,
        uv_tx,
    );
    (*intra_search_state).mode_uv = (*mbmi).uv_mode;
    if try_palette != 0 {
        (*intra_search_state).pmi_uv = *pmi;
    }
    (*intra_search_state).uv_angle_delta = (*mbmi).angle_delta[PLANE_TYPE_UV as i32 as usize];
    let uv_rate: i32 = (*intra_search_state).rate_uv_tokenonly;
    let uv_dist: i64 = (*intra_search_state).dist_uvs;
    let uv_rd: i64 = (uv_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + uv_dist * (1 << RDDIV_BITS) as i64;
    if uv_rd > best_rd {
        (*intra_search_state).skip_intra_modes = 1;
        return 0;
    }
    (*rd_stats_uv).rate = (*intra_search_state).rate_uv_tokenonly;
    (*rd_stats_uv).dist = (*intra_search_state).dist_uvs;
    (*rd_stats_uv).skip_txfm = (*intra_search_state).skip_uvs;
    (*rd_stats).skip_txfm =
        ((*rd_stats_y).skip_txfm as i32 != 0 && (*rd_stats_uv).skip_txfm as i32 != 0) as i32 as u8;
    (*mbmi).uv_mode = (*intra_search_state).mode_uv;
    if try_palette != 0 {
        (*pmi).palette_size[1] = (*intra_search_state).pmi_uv.palette_size[1];
        memcpy(
            ((*pmi).palette_colors)
                .as_mut_ptr()
                .offset(PALETTE_MAX_SIZE as isize) as *mut core::ffi::c_void,
            ((*intra_search_state).pmi_uv.palette_colors)
                .as_mut_ptr()
                .offset(PALETTE_MAX_SIZE as isize) as *const core::ffi::c_void,
            ((2 * PALETTE_MAX_SIZE) as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
        );
    }
    (*mbmi).angle_delta[PLANE_TYPE_UV as i32 as usize] = (*intra_search_state).uv_angle_delta;
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn prune_luma_odd_delta_angles_using_rd_cost(
    mbmi: *const MB_MODE_INFO,
    intra_modes_rd_cost: *const i64,
    best_rd: i64,
    prune_luma_odd_delta_angles_in_intra: i32,
) -> i32 {
    let luma_delta_angle: i32 = (*mbmi).angle_delta[PLANE_TYPE_Y as i32 as usize] as i32;
    if prune_luma_odd_delta_angles_in_intra == 0
        || av1_is_directional_mode((*mbmi).mode) == 0
        || abs(luma_delta_angle) & 1 == 0
        || best_rd == i64::MAX as i64
    {
        return 0;
    }
    let rd_thresh: i64 = best_rd + (best_rd >> 3);
    return (*intra_modes_rd_cost.offset((luma_delta_angle + MAX_ANGLE_DELTA) as isize) > rd_thresh
        && *intra_modes_rd_cost.offset((luma_delta_angle + MAX_ANGLE_DELTA + 2) as isize)
            > rd_thresh) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_rd_pick_intra_sby_mode"
)]
pub unsafe extern "C-unwind" fn av1_rd_pick_intra_sby_mode(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rate: *mut i32,
    rate_tokenonly: *mut i32,
    distortion: *mut i64,
    skippable: *mut u8,
    bsize: BLOCK_SIZE,
    mut best_rd: i64,
    ctx: *mut PICK_MODE_CONTEXT,
) -> i64 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    if cfg!(debug_assertions) as i32 != 0 && is_inter_block(mbmi) != 0 {
        crate::platform::ferrisma_assert_fail(
            b"!is_inter_block(mbmi)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search.c\0" as *const u8
                as *const core::ffi::c_char,
            1476 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"av1_rd_pick_intra_sby_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut best_model_rd: i64 = i64::MAX as i64;
    let mut is_directional_mode: i32 = 0;
    let mut directional_mode_skip_mask: [u8; 13] = [0 as u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let mut beat_best_rd: i32 = 0;
    let mut bmode_costs: *const i32 = 0 as *const i32;
    let intra_mode_cfg: *const IntraModeCfg = &(*cpi).oxcf.intra_mode_cfg;
    let pmi: *mut PALETTE_MODE_INFO = &raw mut (*mbmi).palette_mode_info;
    let try_palette: i32 = ((*cpi).oxcf.tool_cfg.enable_palette as i32 != 0
        && av1_allow_palette(
            (*cpi).common.features.allow_screen_content_tools as i32,
            (*mbmi).bsize,
        ) != 0) as i32;
    let best_palette_color_map: *mut u8 = if try_palette != 0 {
        ((*(*x).palette_buffer).best_palette_color_map).as_mut_ptr()
    } else {
        0 as *mut u8
    };
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let A: PREDICTION_MODE = av1_above_block_mode(above_mi) as PREDICTION_MODE;
    let L: PREDICTION_MODE = av1_left_block_mode(left_mi) as PREDICTION_MODE;
    let above_ctx: i32 = intra_mode_context[A as usize];
    let left_ctx: i32 = intra_mode_context[L as usize];
    bmode_costs =
        ((*x).mode_costs.y_mode_costs[above_ctx as usize][left_ctx as usize]).as_mut_ptr();
    (*mbmi).angle_delta[PLANE_TYPE_Y as i32 as usize] = 0 as i8;
    let intra_sf: *const INTRA_MODE_SPEED_FEATURES = &(*cpi).sf.intra_sf;
    if (*intra_sf).intra_pruning_with_hog != 0 {
        let thresh: [f32; 4] = [-1.2f32, -1.2f32, -0.6f32, 0.4f32];
        let is_chroma: i32 = 0;
        prune_intra_mode_with_hog(
            x,
            bsize,
            (*(*cpi).common.seq_params).sb_size,
            thresh[((*intra_sf).intra_pruning_with_hog - 1) as usize],
            directional_mode_skip_mask.as_mut_ptr(),
            is_chroma,
        );
    }
    (*mbmi).filter_intra_mode_info.use_filter_intra = 0 as u8;
    (*pmi).palette_size[0] = 0 as u8;
    set_mode_eval_params(
        cpi as *const AV1_COMP,
        x,
        MODE_EVAL as i32 as MODE_EVAL_TYPE,
    );
    let mut best_mbmi: MB_MODE_INFO = *mbmi;
    let max_winner_mode_count: i32 =
        winner_mode_count_allowed[(*cpi).sf.winner_mode_sf.multi_winner_mode_type as usize];
    zero_winner_mode_stats(bsize, max_winner_mode_count, (*x).winner_mode_stats);
    (*x).winner_mode_count = 0;
    let mut top_intra_model_rd: [i64; 4] = [0; 4];
    let mut i: i32 = 0;
    while i < TOP_INTRA_MODEL_COUNT {
        top_intra_model_rd[i as usize] = i64::MAX as i64;
        i += 1;
    }
    let mut intra_modes_rd_cost: [[i64; 9]; 13] = [[0; 9]; 13];
    let mut i_0: i32 = 0;
    while i_0 < INTRA_MODE_END as i32 {
        let mut j: i32 = 0;
        while j < SIZE_OF_ANGLE_DELTA_RD_COST_ARRAY {
            intra_modes_rd_cost[i_0 as usize][j as usize] = i64::MAX as i64;
            j += 1;
        }
        i_0 += 1;
    }
    let mut mode_idx: i32 = INTRA_MODE_START as i32;
    while mode_idx < PAETH_PRED as i32 - DC_PRED as i32 + 1 + 6 * 8 {
        set_y_mode_and_delta_angle(
            mode_idx,
            mbmi,
            (*intra_sf).prune_luma_odd_delta_angles_in_intra,
        );
        let mut this_rd_stats: RD_STATS = RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        };
        let mut this_rate: i32 = 0;
        let mut this_rate_tokenonly: i32 = 0;
        let mut s: i32 = 0;
        let mut is_diagonal_mode: i32 = 0;
        let mut this_distortion: i64 = 0;
        let mut this_rd: i64 = 0;
        let luma_delta_angle: i32 = (*mbmi).angle_delta[PLANE_TYPE_Y as i32 as usize] as i32;
        is_diagonal_mode = av1_is_diagonal_mode((*mbmi).mode);
        if !(is_diagonal_mode != 0 && !(*intra_mode_cfg).enable_diagonal_intra) {
            if !(av1_is_directional_mode((*mbmi).mode) != 0
                && !(*intra_mode_cfg).enable_directional_intra)
            {
                if !((!(*intra_mode_cfg).enable_smooth_intra
                    || (*intra_sf).disable_smooth_intra != 0)
                    && ((*mbmi).mode as i32 == SMOOTH_H_PRED as i32
                        || (*mbmi).mode as i32 == SMOOTH_V_PRED as i32))
                {
                    if !(!(*intra_mode_cfg).enable_smooth_intra
                        && (*mbmi).mode as i32 == SMOOTH_PRED as i32)
                    {
                        if !((*intra_sf).disable_smooth_intra != 0
                            && (*intra_sf).prune_filter_intra_level == 0
                            && (*mbmi).mode as i32 == SMOOTH_PRED as i32)
                        {
                            if !(!(*intra_mode_cfg).enable_paeth_intra
                                && (*mbmi).mode as i32 == PAETH_PRED as i32)
                            {
                                if !((*x).use_mb_mode_cache != 0
                                    && (*mbmi).mode as i32 != (*(*x).mb_mode_cache).mode as i32)
                                {
                                    is_directional_mode = av1_is_directional_mode((*mbmi).mode);
                                    if !(is_directional_mode != 0
                                        && directional_mode_skip_mask[(*mbmi).mode as usize] as i32
                                            != 0)
                                    {
                                        if !(is_directional_mode != 0
                                            && !(av1_use_angle_delta(bsize) != 0
                                                && (*intra_mode_cfg).enable_angle_delta as i32
                                                    != 0)
                                            && luma_delta_angle != 0)
                                        {
                                            if !((*intra_sf).intra_y_mode_mask
                                                [max_txsize_lookup[bsize as usize] as usize]
                                                & 1 << (*mbmi).mode as i32
                                                == 0)
                                            {
                                                if !(prune_luma_odd_delta_angles_using_rd_cost(
                                                    mbmi,
                                                    (intra_modes_rd_cost[(*mbmi).mode as usize])
                                                        .as_mut_ptr(),
                                                    best_rd,
                                                    (*intra_sf)
                                                        .prune_luma_odd_delta_angles_in_intra,
                                                ) != 0)
                                                {
                                                    let tx_size: TX_SIZE = (if (TX_32X32 as i32)
                                                        < max_txsize_lookup[bsize as usize] as i32
                                                    {
                                                        TX_32X32 as i32
                                                    } else {
                                                        max_txsize_lookup[bsize as usize] as i32
                                                    })
                                                        as TX_SIZE;
                                                    let this_model_rd: i64 = intra_model_rd(
                                                        &(*cpi).common,
                                                        x,
                                                        0,
                                                        bsize,
                                                        tx_size,
                                                        1,
                                                        (*cpi).do_border_pad,
                                                    )
                                                        as i64;
                                                    let model_rd_index_for_pruning: i32 =
                                                        get_model_rd_index_for_pruning(x, intra_sf)
                                                            as i32;
                                                    if !(prune_intra_y_mode(
                                                        this_model_rd,
                                                        &raw mut best_model_rd,
                                                        top_intra_model_rd.as_mut_ptr(),
                                                        (*intra_sf).top_intra_model_count_allowed,
                                                        model_rd_index_for_pruning,
                                                    ) != 0)
                                                    {
                                                        av1_pick_uniform_tx_size_type_yrd(
                                                            cpi,
                                                            x,
                                                            &raw mut this_rd_stats,
                                                            bsize,
                                                            best_rd,
                                                        );
                                                        this_rate_tokenonly = this_rd_stats.rate;
                                                        this_distortion = this_rd_stats.dist;
                                                        s = this_rd_stats.skip_txfm as i32;
                                                        if !(this_rate_tokenonly == i32::MAX) {
                                                            if (*xd).lossless
                                                                [(*mbmi).segment_id() as usize]
                                                                == 0
                                                                && block_signals_txsize(
                                                                    (*mbmi).bsize,
                                                                ) != 0
                                                            {
                                                                this_rate_tokenonly -= tx_size_cost(
                                                                    x,
                                                                    bsize,
                                                                    (*mbmi).tx_size,
                                                                );
                                                            }
                                                            this_rate = this_rd_stats.rate
                                                                + intra_mode_info_cost_y(
                                                                    cpi,
                                                                    x,
                                                                    mbmi,
                                                                    bsize,
                                                                    *bmode_costs.offset(
                                                                        (*mbmi).mode as isize,
                                                                    ),
                                                                    0,
                                                                );
                                                            this_rd = (this_rate as i64
                                                                * (*x).rdmult as i64
                                                                + (1 << 9 >> 1) as i64
                                                                >> 9)
                                                                + this_distortion
                                                                    * (1 << RDDIV_BITS) as i64;
                                                            if (*cpi).oxcf.mode as i32
                                                                == ALLINTRA as i32
                                                                && this_rd != i64::MAX as i64
                                                            {
                                                                this_rd = (this_rd as f64
                                                                    * intra_rd_variance_factor(
                                                                        cpi, x, bsize,
                                                                    ))
                                                                    as i64;
                                                            }
                                                            intra_modes_rd_cost
                                                                [(*mbmi).mode as usize]
                                                                [(luma_delta_angle
                                                                    + MAX_ANGLE_DELTA
                                                                    + 1)
                                                                    as usize] = this_rd;
                                                            let txfm_search_done: i32 = 1;
                                                            store_winner_mode_stats(
                                                                cpi,
                                                                x,
                                                                mbmi,
                                                                0 as *mut RD_STATS,
                                                                0 as *mut RD_STATS,
                                                                0 as *mut RD_STATS,
                                                                0 as THR_MODES,
                                                                0 as *mut u8,
                                                                bsize,
                                                                this_rd,
                                                                (*cpi)
                                                                    .sf
                                                                    .winner_mode_sf
                                                                    .multi_winner_mode_type
                                                                    as i32,
                                                                txfm_search_done,
                                                            );
                                                            if this_rd < best_rd {
                                                                best_mbmi = *mbmi;
                                                                best_rd = this_rd;
                                                                beat_best_rd = 1;
                                                                *rate = this_rate;
                                                                *rate_tokenonly =
                                                                    this_rate_tokenonly;
                                                                *distortion = this_distortion;
                                                                *skippable = s as u8;
                                                                memcpy(
                                                                    (*ctx).tx_type_map as *mut core::ffi::c_void,
                                                                    (*xd).tx_type_map as *const core::ffi::c_void,
                                                                    ((*ctx).num_4x4_blk as usize)
                                                                        .wrapping_mul(::core::mem::size_of::<u8>() as usize),
                                                                );
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        mode_idx += 1;
    }
    if try_palette != 0 {
        av1_rd_pick_palette_intra_sby(
            cpi as *const AV1_COMP,
            x as *mut macroblock,
            bsize,
            *bmode_costs.offset(DC_PRED as i32 as isize),
            &raw mut best_mbmi,
            best_palette_color_map,
            &raw mut best_rd,
            rate,
            rate_tokenonly,
            distortion,
            skippable,
            &raw mut beat_best_rd,
            ctx as *mut PICK_MODE_CONTEXT,
            (*ctx).tx_type_map,
        );
    }
    if beat_best_rd != 0 && av1_filter_intra_allowed_bsize(&(*cpi).common, bsize) != 0 {
        if rd_pick_filter_intra_sby(
            cpi,
            x,
            rate,
            rate_tokenonly,
            distortion,
            skippable,
            bsize,
            *bmode_costs.offset(DC_PRED as i32 as isize),
            best_mbmi.mode,
            &raw mut best_rd,
            &raw mut best_model_rd,
            ctx,
        ) != 0
        {
            best_mbmi = *mbmi;
        }
    }
    if beat_best_rd == 0 {
        return i64::MAX as i64;
    }
    if (*cpi).sf.winner_mode_sf.multi_winner_mode_type != 0 {
        let mut best_mode_idx: i32 = 0;
        let mut block_width: i32 = 0;
        let mut block_height: i32 = 0;
        let color_map_dst: *mut u8 = (*xd).plane[PLANE_TYPE_Y as i32 as usize].color_index_map;
        av1_get_block_dimensions(
            bsize,
            AOM_PLANE_Y,
            xd,
            &raw mut block_width,
            &raw mut block_height,
            0 as *mut i32,
            0 as *mut i32,
        );
        let mut mode_idx_0: i32 = 0;
        while mode_idx_0 < (*x).winner_mode_count {
            *mbmi = (*((*x).winner_mode_stats).offset(mode_idx_0 as isize)).mbmi;
            if is_winner_mode_processing_enabled(cpi as *const AV1_COMP, x, mbmi, 0) != 0 {
                if (*mbmi).palette_mode_info.palette_size[0] as i32 > 0 {
                    let color_map_src: *mut u8 =
                        ((*((*x).winner_mode_stats).offset(mode_idx_0 as isize)).color_index_map)
                            .as_mut_ptr();
                    memcpy(
                        color_map_dst as *mut core::ffi::c_void,
                        color_map_src as *const core::ffi::c_void,
                        ((block_width * block_height) as usize)
                            .wrapping_mul(::core::mem::size_of::<u8>() as usize),
                    );
                }
                set_mode_eval_params(
                    cpi as *const AV1_COMP,
                    x,
                    WINNER_MODE_EVAL as i32 as MODE_EVAL_TYPE,
                );
                if intra_block_yrd(
                    cpi,
                    x,
                    bsize,
                    bmode_costs,
                    &raw mut best_rd,
                    rate,
                    rate_tokenonly,
                    distortion,
                    skippable,
                    &raw mut best_mbmi,
                    ctx,
                ) != 0
                {
                    best_mode_idx = mode_idx_0;
                }
            }
            mode_idx_0 += 1;
        }
        if best_mbmi.palette_mode_info.palette_size[0] as i32 > 0 {
            let color_map_src_0: *mut u8 =
                ((*((*x).winner_mode_stats).offset(best_mode_idx as isize)).color_index_map)
                    .as_mut_ptr();
            memcpy(
                color_map_dst as *mut core::ffi::c_void,
                color_map_src_0 as *const core::ffi::c_void,
                ((block_width * block_height) as usize)
                    .wrapping_mul(::core::mem::size_of::<u8>() as usize),
            );
        }
    } else if is_winner_mode_processing_enabled(cpi as *const AV1_COMP, x, mbmi, 0) != 0 {
        set_mode_eval_params(
            cpi as *const AV1_COMP,
            x,
            WINNER_MODE_EVAL as i32 as MODE_EVAL_TYPE,
        );
        *mbmi = best_mbmi;
        intra_block_yrd(
            cpi,
            x,
            bsize,
            bmode_costs,
            &raw mut best_rd,
            rate,
            rate_tokenonly,
            distortion,
            skippable,
            &raw mut best_mbmi,
            ctx,
        );
    }
    *mbmi = best_mbmi;
    memcpy(
        (*xd).tx_type_map as *mut core::ffi::c_void,
        (*ctx).tx_type_map as *const core::ffi::c_void,
        ((*ctx).num_4x4_blk as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
    return best_rd;
}
