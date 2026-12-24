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

// Ported from upstream/aom/av1/encoder/tokenize.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::common::blockd::av1_reset_entropy_context;
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::entropymode::av1_palette_color_index_context_lookup;
use crate::av1::encoder::encodetxb::{av1_record_txb_context, av1_update_and_record_txb_context};
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::memset;

#[inline]
unsafe extern "C-unwind" fn update_cdf(cdf: *mut aom_cdf_prob, val: i8, nsymbs: i32) {
    if cfg!(debug_assertions) as i32 != 0 && !(nsymbs < 17) {
        crate::platform::ferrisma_assert_fail(
            b"nsymbs < 17\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/prob.h\0" as *const u8 as *const core::ffi::c_char,
            111 as u32,
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"update_cdf\0"))
                .as_ptr(),
        );
    } else {
    };
    let count: i32 = *cdf.offset(nsymbs as isize) as i32;
    let rate: i32 = 4 + (count >> 4) + (nsymbs > 3) as i32;
    let mut i: i32 = 0;
    loop {
        if i < val as i32 {
            let fresh0 = &raw mut *cdf.offset(i as isize);
            *fresh0 = (*fresh0 as i32 + (CDF_PROB_TOP - *cdf.offset(i as isize) as i32 >> rate))
                as aom_cdf_prob;
        } else {
            let fresh1 = &raw mut *cdf.offset(i as isize);
            *fresh1 = (*fresh1 as i32 - (*cdf.offset(i as isize) as i32 >> rate)) as aom_cdf_prob;
        }
        i += 1;
        if !(i < nsymbs - 1) {
            break;
        }
    }
    let fresh2 = &raw mut *cdf.offset(nsymbs as isize);
    *fresh2 = (*fresh2 as i32 + (count < 32) as i32) as aom_cdf_prob;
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
static tx_size_wide_unit: [i32; 19] = [1, 2, 4, 8, 16, 1, 2, 2, 4, 4, 8, 8, 16, 1, 4, 2, 8, 4, 16];
static tx_size_high_unit: [i32; 19] = [1, 2, 4, 8, 16, 2, 1, 4, 2, 8, 4, 16, 8, 4, 1, 8, 2, 16, 4];
static txsize_to_bsize: [BLOCK_SIZE; 19] = [
    BLOCK_4X4,
    BLOCK_8X8,
    BLOCK_16X16,
    BLOCK_32X32,
    BLOCK_64X64,
    BLOCK_4X8,
    BLOCK_8X4,
    BLOCK_8X16,
    BLOCK_16X8,
    BLOCK_16X32,
    BLOCK_32X16,
    BLOCK_32X64,
    BLOCK_64X32,
    BLOCK_4X16,
    BLOCK_16X4,
    BLOCK_8X32,
    BLOCK_32X8,
    BLOCK_16X64,
    BLOCK_64X16,
];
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
unsafe extern "C-unwind" fn av1_get_txb_size_index(
    bsize: BLOCK_SIZE,
    blk_row: i32,
    blk_col: i32,
) -> i32 {
    static tw_w_log2_table: [u8; 22] = [
        0 as u8, 0 as u8, 0 as u8, 0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8,
        3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 0 as u8, 1 as u8, 1 as u8, 2 as u8,
        2 as u8, 3 as u8,
    ];
    static tw_h_log2_table: [u8; 22] = [
        0 as u8, 0 as u8, 0 as u8, 0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8,
        3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 1 as u8, 0 as u8, 2 as u8, 1 as u8,
        3 as u8, 2 as u8,
    ];
    static stride_log2_table: [u8; 22] = [
        0 as u8, 0 as u8, 1 as u8, 1 as u8, 0 as u8, 1 as u8, 1 as u8, 0 as u8, 1 as u8, 1 as u8,
        0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 0 as u8, 1 as u8, 0 as u8, 1 as u8,
        0 as u8, 1 as u8,
    ];
    let index: i32 = ((blk_row >> tw_h_log2_table[bsize as usize] as i32)
        << stride_log2_table[bsize as usize] as i32)
        + (blk_col >> tw_w_log2_table[bsize as usize] as i32);
    if cfg!(debug_assertions) as i32 != 0 && !(index < 16) {
        crate::platform::ferrisma_assert_fail(
            b"index < INTER_TX_SIZE_BUF_LEN\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1225 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_get_txb_size_index\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return index;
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
unsafe extern "C-unwind" fn get_vartx_max_txsize(
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> i32 {
    if (*xd).lossless[(**((*xd).mi).offset(0)).segment_id() as usize] != 0 {
        return TX_4X4 as i32;
    }
    let max_txsize: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    if plane == 0 {
        return max_txsize as i32;
    }
    return av1_get_adjusted_tx_size(max_txsize) as i32;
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
unsafe extern "C-unwind" fn av1_fast_palette_color_index_context_on_edge(
    color_map: *const u8,
    stride: i32,
    r: i32,
    c: i32,
    color_idx: *mut i32,
) -> i32 {
    let has_left: bool = c - 1 >= 0;
    let has_above: bool = r - 1 >= 0;
    if cfg!(debug_assertions) as i32 != 0 && !(r > 0 || c > 0) {
        crate::platform::ferrisma_assert_fail(
            b"r > 0 || c > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tokenize.c\0" as *const u8 as *const core::ffi::c_char,
            34 as u32,
            (::core::mem::transmute::<[u8; 45], [core::ffi::c_char; 45]>(
                *b"av1_fast_palette_color_index_context_on_edge\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && has_above as i32 ^ has_left as i32 == 0 {
        crate::platform::ferrisma_assert_fail(
            b"has_above ^ has_left\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tokenize.c\0" as *const u8 as *const core::ffi::c_char,
            35 as u32,
            (::core::mem::transmute::<[u8; 45], [core::ffi::c_char; 45]>(
                *b"av1_fast_palette_color_index_context_on_edge\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && color_idx.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"color_idx\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tokenize.c\0" as *const u8 as *const core::ffi::c_char,
            36 as u32,
            (::core::mem::transmute::<[u8; 45], [core::ffi::c_char; 45]>(
                *b"av1_fast_palette_color_index_context_on_edge\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let color_neighbor: u8 = (if has_above as i32 != 0 {
        *color_map.offset(((r - 1) * stride + (c - 0)) as isize) as i32
    } else {
        *color_map.offset(((r - 0) * stride + (c - 1)) as isize) as i32
    }) as u8;
    *color_idx = *color_map.offset((r * stride + c) as isize) as i32;
    let current_color: u8 = *color_idx as u8;
    if color_neighbor as i32 > current_color as i32 {
        *color_idx += 1;
    } else if color_neighbor as i32 == current_color as i32 {
        *color_idx = 0;
    }
    let color_score: u8 = 2 as u8;
    let hash_multiplier: u8 = 1 as u8;
    let color_index_ctx_hash: u8 = (color_score as i32 * hash_multiplier as i32) as u8;
    let color_index_ctx: i32 =
        av1_palette_color_index_context_lookup[color_index_ctx_hash as usize];
    if cfg!(debug_assertions) as i32 != 0 && !(color_index_ctx == 0) {
        crate::platform::ferrisma_assert_fail(
            b"color_index_ctx == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tokenize.c\0" as *const u8 as *const core::ffi::c_char,
            60 as u32,
            (::core::mem::transmute::<[u8; 45], [core::ffi::c_char; 45]>(
                *b"av1_fast_palette_color_index_context_on_edge\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return 0;
}
pub const INVALID_COLOR_IDX: i32 = 255;
#[inline]
unsafe extern "C-unwind" fn av1_fast_palette_color_index_context(
    color_map: *const u8,
    stride: i32,
    r: i32,
    c: i32,
    color_idx: *mut i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(r > 0 || c > 0) {
        crate::platform::ferrisma_assert_fail(
            b"r > 0 || c > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tokenize.c\0" as *const u8 as *const core::ffi::c_char,
            81 as u32,
            (::core::mem::transmute::<[u8; 37], [core::ffi::c_char; 37]>(
                *b"av1_fast_palette_color_index_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let has_above: bool = r - 1 >= 0;
    let has_left: bool = c - 1 >= 0;
    if cfg!(debug_assertions) as i32 != 0 && !(has_above as i32 != 0 || has_left as i32 != 0) {
        crate::platform::ferrisma_assert_fail(
            b"has_above || has_left\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tokenize.c\0" as *const u8 as *const core::ffi::c_char,
            85 as u32,
            (::core::mem::transmute::<[u8; 37], [core::ffi::c_char; 37]>(
                *b"av1_fast_palette_color_index_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if has_above as i32 ^ has_left as i32 != 0 {
        return av1_fast_palette_color_index_context_on_edge(color_map, stride, r, c, color_idx);
    }
    let mut color_neighbors: [u8; 3] = [0; 3];
    color_neighbors[0] = *color_map.offset(((r - 0) * stride + (c - 1)) as isize);
    color_neighbors[1] = *color_map.offset(((r - 1) * stride + (c - 0)) as isize);
    color_neighbors[2] = *color_map.offset(((r - 1) * stride + (c - 1)) as isize);
    let mut scores: [u8; 3] = [2 as u8, 2 as u8, 1 as u8];
    let mut num_invalid_colors: u8 = 0 as u8;
    if color_neighbors[0] as i32 == color_neighbors[1] as i32 {
        scores[0] = (scores[0] as i32 + scores[1] as i32) as u8;
        color_neighbors[1] = INVALID_COLOR_IDX as u8;
        num_invalid_colors = (num_invalid_colors as i32 + 1) as u8;
        if color_neighbors[0] as i32 == color_neighbors[2] as i32 {
            scores[0] = (scores[0] as i32 + scores[2] as i32) as u8;
            num_invalid_colors = (num_invalid_colors as i32 + 1) as u8;
        }
    } else if color_neighbors[0] as i32 == color_neighbors[2] as i32 {
        scores[0] = (scores[0] as i32 + scores[2] as i32) as u8;
        num_invalid_colors = (num_invalid_colors as i32 + 1) as u8;
    } else if color_neighbors[1] as i32 == color_neighbors[2] as i32 {
        scores[1] = (scores[1] as i32 + scores[2] as i32) as u8;
        num_invalid_colors = (num_invalid_colors as i32 + 1) as u8;
    }
    let num_valid_colors: u8 = (NUM_PALETTE_NEIGHBORS - num_invalid_colors as i32) as u8;
    let color_rank: *mut u8 = color_neighbors.as_mut_ptr();
    let score_rank: *mut u8 = scores.as_mut_ptr();
    if num_valid_colors as i32 > 1 {
        if color_neighbors[1] as i32 == INVALID_COLOR_IDX {
            scores[1] = scores[2];
            color_neighbors[1] = color_neighbors[2];
        }
        if (*score_rank.offset(0) as i32) < *score_rank.offset(1) as i32
            || *score_rank.offset(0) as i32 == *score_rank.offset(1) as i32
                && *color_rank.offset(0) as i32 > *color_rank.offset(1) as i32
        {
            let tmp_score: u8 = *score_rank.offset(0);
            let tmp_color: u8 = *color_rank.offset(0);
            *score_rank.offset(0) = *score_rank.offset(1);
            *color_rank.offset(0) = *color_rank.offset(1);
            *score_rank.offset(1) = tmp_score;
            *color_rank.offset(1) = tmp_color;
        }
        if num_valid_colors as i32 > 2 {
            if (*score_rank.offset(0) as i32) < *score_rank.offset(2) as i32 {
                let tmp_score_0: u8 = *score_rank.offset(0);
                let tmp_color_0: u8 = *color_rank.offset(0);
                *score_rank.offset(0) = *score_rank.offset(2);
                *color_rank.offset(0) = *color_rank.offset(2);
                *score_rank.offset(2) = tmp_score_0;
                *color_rank.offset(2) = tmp_color_0;
            }
            if (*score_rank.offset(1) as i32) < *score_rank.offset(2) as i32 {
                let tmp_score_1: u8 = *score_rank.offset(1);
                let tmp_color_1: u8 = *color_rank.offset(1);
                *score_rank.offset(1) = *score_rank.offset(2);
                *color_rank.offset(1) = *color_rank.offset(2);
                *score_rank.offset(2) = tmp_score_1;
                *color_rank.offset(2) = tmp_color_1;
            }
        }
    }
    *color_idx = *color_map.offset((r * stride + c) as isize) as i32;
    let current_color: u8 = *color_idx as u8;
    let mut idx: i32 = 0;
    while idx < num_valid_colors as i32 {
        if *color_rank.offset(idx as isize) as i32 > current_color as i32 {
            *color_idx += 1;
        } else if *color_rank.offset(idx as isize) as i32 == current_color as i32 {
            *color_idx = idx;
            break;
        }
        idx += 1;
    }
    let mut color_index_ctx_hash: u8 = 0 as u8;
    static hash_multipliers: [u8; 3] = [1 as u8, 2 as u8, 2 as u8];
    let mut idx_0: i32 = 0;
    while idx_0 < num_valid_colors as i32 {
        color_index_ctx_hash = (color_index_ctx_hash as i32
            + *score_rank.offset(idx_0 as isize) as i32 * hash_multipliers[idx_0 as usize] as i32)
            as u8;
        idx_0 += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(color_index_ctx_hash as i32 > 0) {
        crate::platform::ferrisma_assert_fail(
            b"color_index_ctx_hash > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tokenize.c\0" as *const u8 as *const core::ffi::c_char,
            168 as u32,
            (::core::mem::transmute::<[u8; 37], [core::ffi::c_char; 37]>(
                *b"av1_fast_palette_color_index_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(color_index_ctx_hash as i32 <= 8) {
        crate::platform::ferrisma_assert_fail(
            b"color_index_ctx_hash <= MAX_COLOR_CONTEXT_HASH\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tokenize.c\0" as *const u8 as *const core::ffi::c_char,
            169 as u32,
            (::core::mem::transmute::<[u8; 37], [core::ffi::c_char; 37]>(
                *b"av1_fast_palette_color_index_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let color_index_ctx: i32 = 9 - color_index_ctx_hash as i32;
    if cfg!(debug_assertions) as i32 != 0
        && !(color_index_ctx
            == av1_palette_color_index_context_lookup[color_index_ctx_hash as usize])
    {
        crate::platform::ferrisma_assert_fail(
            b"color_index_ctx == av1_palette_color_index_context_lookup[color_index_ctx_hash]\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tokenize.c\0" as *const u8 as *const core::ffi::c_char,
            174 as u32,
            (::core::mem::transmute::<[u8; 37], [core::ffi::c_char; 37]>(
                *b"av1_fast_palette_color_index_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(color_index_ctx >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"color_index_ctx >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tokenize.c\0" as *const u8 as *const core::ffi::c_char,
            175 as u32,
            (::core::mem::transmute::<[u8; 37], [core::ffi::c_char; 37]>(
                *b"av1_fast_palette_color_index_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(color_index_ctx < 5) {
        crate::platform::ferrisma_assert_fail(
            b"color_index_ctx < PALETTE_COLOR_INDEX_CONTEXTS\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tokenize.c\0" as *const u8 as *const core::ffi::c_char,
            176 as u32,
            (::core::mem::transmute::<[u8; 37], [core::ffi::c_char; 37]>(
                *b"av1_fast_palette_color_index_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return color_index_ctx;
}
unsafe extern "C-unwind" fn cost_and_tokenize_map(
    param: *mut Av1ColorMapParam,
    t: *mut *mut TokenExtra,
    plane: i32,
    calc_rate: i32,
    allow_update_cdf: i32,
    counts: *mut FRAME_COUNTS,
) -> i32 {
    let color_map: *const u8 = (*param).color_map;
    let map_cdf: MapCdf = (*param).map_cdf;
    let color_cost: ColorCost = (*param).color_cost;
    let plane_block_width: i32 = (*param).plane_width;
    let rows: i32 = (*param).rows;
    let cols: i32 = (*param).cols;
    let n: i32 = (*param).n_colors;
    let palette_size_idx: i32 = n - PALETTE_MIN_SIZE;
    let mut this_rate: i32 = 0;
    let mut k: i32 = 1;
    while k < rows + cols - 1 {
        let mut j: i32 = if k < cols - 1 { k } else { cols - 1 };
        while j >= (if 0 > k - rows + 1 { 0 } else { k - rows + 1 }) {
            let i: i32 = k - j;
            let mut color_new_idx: i32 = 0;
            let color_ctx: i32 = av1_fast_palette_color_index_context(
                color_map,
                plane_block_width,
                i,
                j,
                &raw mut color_new_idx,
            ) as i32;
            if cfg!(debug_assertions) as i32 != 0 && !(color_new_idx >= 0 && color_new_idx < n) {
                crate::platform::ferrisma_assert_fail(
                    b"color_new_idx >= 0 && color_new_idx < n\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tokenize.c\0" as *const u8
                        as *const core::ffi::c_char,
                    204 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"cost_and_tokenize_map\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if calc_rate != 0 {
                this_rate += (*color_cost.offset(palette_size_idx as isize))[color_ctx as usize]
                    [color_new_idx as usize];
            } else {
                (**t).set_token(color_new_idx as u8 as u8);
                (**t).set_color_ctx(color_ctx as i8 as i8);
                *t = (*t).offset(1);
                if allow_update_cdf != 0 {
                    update_cdf(
                        ((*map_cdf.offset(palette_size_idx as isize))[color_ctx as usize])
                            .as_mut_ptr(),
                        color_new_idx as i8,
                        n,
                    );
                }
            }
            j -= 1;
        }
        k += 1;
    }
    if calc_rate != 0 {
        return this_rate;
    }
    return 0;
}
unsafe extern "C-unwind" fn get_palette_params(
    x: *const MACROBLOCK,
    plane: i32,
    bsize: BLOCK_SIZE,
    params: *mut Av1ColorMapParam,
) {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let pmi: *const PALETTE_MODE_INFO = &(*mbmi).palette_mode_info;
    (*params).color_map = (*xd).plane[plane as usize].color_index_map;
    (*params).map_cdf = (if plane != 0 {
        ((*(*xd).tile_ctx).palette_uv_color_index_cdf).as_mut_ptr()
    } else {
        ((*(*xd).tile_ctx).palette_y_color_index_cdf).as_mut_ptr()
    }) as MapCdf;
    (*params).color_cost = (if plane != 0 {
        ((*x).mode_costs.palette_uv_color_cost).as_ptr()
    } else {
        ((*x).mode_costs.palette_y_color_cost).as_ptr()
    }) as ColorCost;
    (*params).n_colors = (*pmi).palette_size[plane as usize] as i32;
    av1_get_block_dimensions(
        bsize,
        plane,
        xd,
        &raw mut (*params).plane_width,
        0 as *mut i32,
        &raw mut (*params).rows,
        &raw mut (*params).cols,
    );
}
unsafe extern "C-unwind" fn get_color_map_params(
    x: *const MACROBLOCK,
    plane: i32,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    type_0: COLOR_MAP_TYPE,
    params: *mut Av1ColorMapParam,
) {
    memset(
        params as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<Av1ColorMapParam>() as usize,
    );
    match type_0 as i32 {
        0 => {
            get_palette_params(x, plane, bsize, params);
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid color map type\"\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tokenize.c\0" as *const u8
                        as *const core::ffi::c_char,
                    253 as u32,
                    (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                        *b"get_color_map_params\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_cost_color_map")]
pub unsafe extern "C-unwind" fn av1_cost_color_map(
    x: *const MACROBLOCK,
    plane: i32,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    type_0: COLOR_MAP_TYPE,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(plane == 0 || plane == 1) {
        crate::platform::ferrisma_assert_fail(
            b"plane == 0 || plane == 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tokenize.c\0" as *const u8 as *const core::ffi::c_char,
            259 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_cost_color_map\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut color_map_params: Av1ColorMapParam = Av1ColorMapParam {
        rows: 0,
        cols: 0,
        n_colors: 0,
        plane_width: 0,
        plane_height: 0,
        color_map: 0 as *mut u8,
        map_cdf: 0 as *mut [[aom_cdf_prob; 9]; 5],
        color_cost: 0 as *const [[i32; 8]; 5],
    };
    get_color_map_params(x, plane, bsize, tx_size, type_0, &raw mut color_map_params);
    return cost_and_tokenize_map(
        &raw mut color_map_params,
        0 as *mut *mut TokenExtra,
        plane,
        1,
        0,
        0 as *mut FRAME_COUNTS,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_tokenize_color_map"
)]
pub unsafe extern "C-unwind" fn av1_tokenize_color_map(
    x: *const MACROBLOCK,
    plane: i32,
    t: *mut *mut TokenExtra,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    type_0: COLOR_MAP_TYPE,
    allow_update_cdf: i32,
    counts: *mut FRAME_COUNTS,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(plane == 0 || plane == 1) {
        crate::platform::ferrisma_assert_fail(
            b"plane == 0 || plane == 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tokenize.c\0" as *const u8 as *const core::ffi::c_char,
            269 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_tokenize_color_map\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut color_map_params: Av1ColorMapParam = Av1ColorMapParam {
        rows: 0,
        cols: 0,
        n_colors: 0,
        plane_width: 0,
        plane_height: 0,
        color_map: 0 as *mut u8,
        map_cdf: 0 as *mut [[aom_cdf_prob; 9]; 5],
        color_cost: 0 as *const [[i32; 8]; 5],
    };
    get_color_map_params(x, plane, bsize, tx_size, type_0, &raw mut color_map_params);
    (**t).set_token(*(color_map_params.color_map).offset(0) as u8);
    (**t).set_color_ctx(-1 as i8 as i8);
    *t = (*t).offset(1);
    cost_and_tokenize_map(
        &raw mut color_map_params,
        t,
        plane,
        0,
        allow_update_cdf,
        counts,
    );
}
unsafe extern "C-unwind" fn tokenize_vartx(
    td: *mut ThreadData,
    tx_size: TX_SIZE,
    mut plane_bsize: BLOCK_SIZE,
    blk_row: i32,
    blk_col: i32,
    mut block: i32,
    plane: i32,
    arg: *mut core::ffi::c_void,
) {
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let pd: *const macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let max_blocks_high: i32 = max_block_high(xd, plane_bsize, plane) as i32;
    let max_blocks_wide: i32 = max_block_wide(xd, plane_bsize, plane) as i32;
    if blk_row >= max_blocks_high || blk_col >= max_blocks_wide {
        return;
    }
    let plane_tx_size: TX_SIZE = (if plane != 0 {
        av1_get_max_uv_txsize((*mbmi).bsize, (*pd).subsampling_x, (*pd).subsampling_y) as i32
    } else {
        (*mbmi).inter_tx_size[av1_get_txb_size_index(plane_bsize, blk_row, blk_col) as usize] as i32
    }) as TX_SIZE;
    if tx_size as i32 == plane_tx_size as i32 || plane != 0 {
        plane_bsize = get_plane_block_size((*mbmi).bsize, (*pd).subsampling_x, (*pd).subsampling_y);
        let args: *mut tokenize_b_args = arg as *mut tokenize_b_args;
        if (*args).allow_update_cdf != 0 {
            av1_update_and_record_txb_context(
                plane,
                block,
                blk_row,
                blk_col,
                plane_bsize,
                tx_size,
                arg,
            );
        } else {
            av1_record_txb_context(plane, block, blk_row, blk_col, plane_bsize, tx_size, arg);
        }
    } else {
        let sub_txs: TX_SIZE = sub_tx_size_map[tx_size as usize];
        let bsw: i32 = tx_size_wide_unit[sub_txs as usize];
        let bsh: i32 = tx_size_high_unit[sub_txs as usize];
        let step: i32 = bsw * bsh;
        let row_end: i32 = if tx_size_high_unit[tx_size as usize] < max_blocks_high - blk_row {
            tx_size_high_unit[tx_size as usize]
        } else {
            max_blocks_high - blk_row
        };
        let col_end: i32 = if tx_size_wide_unit[tx_size as usize] < max_blocks_wide - blk_col {
            tx_size_wide_unit[tx_size as usize]
        } else {
            max_blocks_wide - blk_col
        };
        if cfg!(debug_assertions) as i32 != 0 && !(bsw > 0 && bsh > 0) {
            crate::platform::ferrisma_assert_fail(
                b"bsw > 0 && bsh > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tokenize.c\0" as *const u8 as *const core::ffi::c_char,
                321 as u32,
                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"tokenize_vartx\0"))
                    .as_ptr(),
            );
        } else {
        };
        let mut row: i32 = 0;
        while row < row_end {
            let offsetr: i32 = blk_row + row;
            let mut col: i32 = 0;
            while col < col_end {
                let offsetc: i32 = blk_col + col;
                tokenize_vartx(
                    td,
                    sub_txs,
                    plane_bsize,
                    offsetr,
                    offsetc,
                    block,
                    plane,
                    arg,
                );
                block += step;
                col += bsw;
            }
            row += bsh;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tokenize_sb_vartx")]
pub unsafe extern "C-unwind" fn av1_tokenize_sb_vartx(
    cpi: *const AV1_COMP,
    td: *mut ThreadData,
    dry_run: RUN_TYPE,
    bsize: BLOCK_SIZE,
    rate: *mut i32,
    allow_update_cdf: u8,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tokenize.c\0" as *const u8 as *const core::ffi::c_char,
            339 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_tokenize_sb_vartx\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let cm: *const AV1_COMMON = &(*cpi).common;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    if mi_row >= (*cm).mi_params.mi_rows || mi_col >= (*cm).mi_params.mi_cols {
        return;
    }
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mut arg: tokenize_b_args = {
        let init = tokenize_b_args {
            cpi: cpi as *const AV1_COMP,
            td: td as *mut ThreadData,
            this_rate: 0,
            allow_update_cdf: allow_update_cdf,
            dry_run: dry_run,
        };
        init
    };
    if (*mbmi).skip_txfm != 0 {
        av1_reset_entropy_context(xd, bsize, num_planes);
        return;
    }
    let mut plane: i32 = 0;
    while plane < num_planes {
        if plane != 0 && !(*xd).is_chroma_ref {
            break;
        }
        let pd: *const macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
        let ss_x: i32 = (*pd).subsampling_x;
        let ss_y: i32 = (*pd).subsampling_y;
        let plane_bsize: BLOCK_SIZE = get_plane_block_size(bsize, ss_x, ss_y) as BLOCK_SIZE;
        if cfg!(debug_assertions) as i32 != 0 && !((plane_bsize as i32) < BLOCK_SIZES_ALL as i32) {
            crate::platform::ferrisma_assert_fail(
                b"plane_bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tokenize.c\0" as *const u8 as *const core::ffi::c_char,
                363 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"av1_tokenize_sb_vartx\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let mi_width: i32 = mi_size_wide[plane_bsize as usize] as i32;
        let mi_height: i32 = mi_size_high[plane_bsize as usize] as i32;
        let max_tx_size: TX_SIZE = get_vartx_max_txsize(xd, plane_bsize, plane) as TX_SIZE;
        let txb_size: BLOCK_SIZE = txsize_to_bsize[max_tx_size as usize];
        let bw: i32 = mi_size_wide[txb_size as usize] as i32;
        let bh: i32 = mi_size_high[txb_size as usize] as i32;
        let mut block: i32 = 0;
        let step: i32 =
            tx_size_wide_unit[max_tx_size as usize] * tx_size_high_unit[max_tx_size as usize];
        let max_unit_bsize: BLOCK_SIZE =
            get_plane_block_size(BLOCK_64X64, ss_x, ss_y) as BLOCK_SIZE;
        let mut mu_blocks_wide: i32 = mi_size_wide[max_unit_bsize as usize] as i32;
        let mut mu_blocks_high: i32 = mi_size_high[max_unit_bsize as usize] as i32;
        mu_blocks_wide = if mi_width < mu_blocks_wide {
            mi_width
        } else {
            mu_blocks_wide
        };
        mu_blocks_high = if mi_height < mu_blocks_high {
            mi_height
        } else {
            mu_blocks_high
        };
        let mut idy: i32 = 0;
        while idy < mi_height {
            let mut idx: i32 = 0;
            while idx < mi_width {
                let unit_height: i32 = if mu_blocks_high + idy < mi_height {
                    mu_blocks_high + idy
                } else {
                    mi_height
                };
                let unit_width: i32 = if mu_blocks_wide + idx < mi_width {
                    mu_blocks_wide + idx
                } else {
                    mi_width
                };
                let mut blk_row: i32 = idy;
                while blk_row < unit_height {
                    let mut blk_col: i32 = idx;
                    while blk_col < unit_width {
                        tokenize_vartx(
                            td,
                            max_tx_size,
                            plane_bsize,
                            blk_row,
                            blk_col,
                            block,
                            plane,
                            &raw mut arg as *mut tokenize_b_args as *mut core::ffi::c_void,
                        );
                        block += step;
                        blk_col += bw;
                    }
                    blk_row += bh;
                }
                idx += mu_blocks_wide;
            }
            idy += mu_blocks_high;
        }
        plane += 1;
    }
    if !rate.is_null() {
        *rate += arg.this_rate;
    }
}
