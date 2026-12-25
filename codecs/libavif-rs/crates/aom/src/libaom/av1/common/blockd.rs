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

// Ported from upstream/aom/av1/common/blockd.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::common::av1_common_int::{max_block_high, max_block_wide};
use crate::av1::common::common_data::{
    av1_ss_size_lookup, block_size_high, block_size_wide, max_txsize_lookup,
    max_txsize_rect_lookup, mi_size_high, mi_size_wide, subsize_lookup, tx_mode_to_biggest_tx_size,
    tx_size_2d, tx_size_high_unit, tx_size_wide_unit, txsize_sqr_map, txsize_sqr_up_map,
};
use crate::av1::common::restoration::{set_default_sgrproj, set_default_wiener};
use crate::av1::common::scale::av1_is_scaled;
use crate::types::*;
use libc::memset;

#[inline]
pub(crate) unsafe extern "C-unwind" fn is_intrabc_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (*mbmi).use_intrabc() as i32;
}
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_inter_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_intrabc_block(mbmi) != 0 || (*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32)
        as i32;
}
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_plane_block_size(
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
pub(crate) extern "C-unwind" fn get_plane_type(plane: i32) -> PLANE_TYPE {
    return (if plane == 0 {
        PLANE_TYPE_Y as i32
    } else {
        PLANE_TYPE_UV as i32
    }) as PLANE_TYPE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_left_block_mode")]
pub unsafe extern "C-unwind" fn av1_left_block_mode(
    left_mi: *const MB_MODE_INFO,
) -> PREDICTION_MODE {
    if left_mi.is_null() {
        return DC_PRED as i32 as PREDICTION_MODE;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(is_inter_block(left_mi) == 0 || is_intrabc_block(left_mi) != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"!is_inter_block(left_mi) || is_intrabc_block(left_mi)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.c\0" as *const u8 as *const core::ffi::c_char,
            19 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"av1_left_block_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return (*left_mi).mode;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_above_block_mode")]
pub unsafe extern "C-unwind" fn av1_above_block_mode(
    above_mi: *const MB_MODE_INFO,
) -> PREDICTION_MODE {
    if above_mi.is_null() {
        return DC_PRED as i32 as PREDICTION_MODE;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(is_inter_block(above_mi) == 0 || is_intrabc_block(above_mi) != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"!is_inter_block(above_mi) || is_intrabc_block(above_mi)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.c\0" as *const u8 as *const core::ffi::c_char,
            25 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_above_block_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return (*above_mi).mode;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_entropy_contexts"
)]
pub unsafe extern "C-unwind" fn av1_set_entropy_contexts(
    xd: *const MACROBLOCKD,
    pd: *mut macroblockd_plane,
    plane: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    has_eob: i32,
    aoff: i32,
    loff: i32,
) {
    let a: *mut ENTROPY_CONTEXT = ((*pd).above_entropy_context).offset(aoff as isize);
    let l: *mut ENTROPY_CONTEXT = ((*pd).left_entropy_context).offset(loff as isize);
    let txs_wide: i32 = tx_size_wide_unit[tx_size as usize];
    let txs_high: i32 = tx_size_high_unit[tx_size as usize];
    if has_eob != 0 && (*xd).mb_to_right_edge < 0 {
        let blocks_wide: i32 = max_block_wide(xd, plane_bsize, plane) as i32;
        let above_contexts: i32 = if txs_wide < blocks_wide - aoff {
            txs_wide
        } else {
            blocks_wide - aoff
        };
        memset(
            a as *mut core::ffi::c_void,
            has_eob,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize)
                .wrapping_mul(above_contexts as usize),
        );
        memset(
            a.offset(above_contexts as isize) as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize)
                .wrapping_mul((txs_wide - above_contexts) as usize),
        );
    } else {
        memset(
            a as *mut core::ffi::c_void,
            has_eob,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize).wrapping_mul(txs_wide as usize),
        );
    }
    if has_eob != 0 && (*xd).mb_to_bottom_edge < 0 {
        let blocks_high: i32 = max_block_high(xd, plane_bsize, plane) as i32;
        let left_contexts: i32 = if txs_high < blocks_high - loff {
            txs_high
        } else {
            blocks_high - loff
        };
        memset(
            l as *mut core::ffi::c_void,
            has_eob,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize)
                .wrapping_mul(left_contexts as usize),
        );
        memset(
            l.offset(left_contexts as isize) as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize)
                .wrapping_mul((txs_high - left_contexts) as usize),
        );
    } else {
        memset(
            l as *mut core::ffi::c_void,
            has_eob,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize).wrapping_mul(txs_high as usize),
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_reset_entropy_context"
)]
pub unsafe extern "C-unwind" fn av1_reset_entropy_context(
    xd: *mut MACROBLOCKD,
    bsize: BLOCK_SIZE,
    num_planes: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.c\0" as *const u8 as *const core::ffi::c_char,
            60 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"av1_reset_entropy_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let nplanes: i32 = 1 + (num_planes - 1) * (*xd).is_chroma_ref as i32;
    let mut i: i32 = 0;
    while i < nplanes {
        let pd: *mut macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(i as isize) as *mut macroblockd_plane;
        let plane_bsize: BLOCK_SIZE =
            get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
        let txs_wide: i32 = mi_size_wide[plane_bsize as usize] as i32;
        let txs_high: i32 = mi_size_high[plane_bsize as usize] as i32;
        memset(
            (*pd).above_entropy_context as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize).wrapping_mul(txs_wide as usize),
        );
        memset(
            (*pd).left_entropy_context as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize).wrapping_mul(txs_high as usize),
        );
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_reset_loop_filter_delta"
)]
pub unsafe extern "C-unwind" fn av1_reset_loop_filter_delta(xd: *mut MACROBLOCKD, num_planes: i32) {
    (*xd).delta_lf_from_base = 0 as i8;
    let frame_lf_count: i32 = if num_planes > 1 {
        FRAME_LF_COUNT
    } else {
        FRAME_LF_COUNT - 2
    };
    let mut lf_id: i32 = 0;
    while lf_id < frame_lf_count {
        (*xd).delta_lf[lf_id as usize] = 0 as i8;
        lf_id += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_reset_loop_restoration"
)]
pub unsafe extern "C-unwind" fn av1_reset_loop_restoration(xd: *mut MACROBLOCKD, num_planes: i32) {
    let mut p: i32 = 0;
    while p < num_planes {
        set_default_wiener(((*xd).wiener_info).as_mut_ptr().offset(p as isize));
        set_default_sgrproj(((*xd).sgrproj_info).as_mut_ptr().offset(p as isize));
        p += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_setup_block_planes"
)]
pub unsafe extern "C-unwind" fn av1_setup_block_planes(
    xd: *mut MACROBLOCKD,
    ss_x: i32,
    ss_y: i32,
    num_planes: i32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < num_planes {
        (*xd).plane[i as usize].plane_type = get_plane_type(i);
        (*xd).plane[i as usize].subsampling_x = if i != 0 { ss_x } else { 0 };
        (*xd).plane[i as usize].subsampling_y = if i != 0 { ss_y } else { 0 };
        i += 1;
    }
    i = num_planes;
    while i < MAX_MB_PLANE {
        (*xd).plane[i as usize].subsampling_x = 1;
        (*xd).plane[i as usize].subsampling_y = 1;
        i += 1;
    }
}

pub(crate) static av1_ext_tx_set_lookup: [[TxSetType; 2]; 2] = [
    [
        EXT_TX_SET_DTT4_IDTX_1DDCT as i32 as TxSetType,
        EXT_TX_SET_DTT4_IDTX as i32 as TxSetType,
    ],
    [
        EXT_TX_SET_ALL16 as i32 as TxSetType,
        EXT_TX_SET_DTT9_IDTX_1DDCT as i32 as TxSetType,
    ],
];

pub(crate) static av1_ext_tx_used: [[i32; 16]; 6] = [
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
];

pub(crate) static av1_num_ext_tx_set: [i32; 6] = [1, 2, 5, 7, 12, 16];

pub(crate) static ext_tx_set_index: [[i32; 6]; 2] = [[0, -1, 2, 1, -1, -1], [0, 3, -1, -1, 2, 1]];

pub(crate) static fimode_to_intradir: [PREDICTION_MODE; 5] = [
    DC_PRED as i32 as PREDICTION_MODE,
    V_PRED as i32 as PREDICTION_MODE,
    H_PRED as i32 as PREDICTION_MODE,
    D157_PRED as i32 as PREDICTION_MODE,
    DC_PRED as i32 as PREDICTION_MODE,
];

pub(crate) static max_neighbor_obmc: [i32; 6] = [0, 1, 2, 3, 4, 4];

#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_allow_palette(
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
pub(crate) extern "C-unwind" fn av1_get_adjusted_tx_size(tx_size: TX_SIZE) -> TX_SIZE {
    match tx_size as i32 {
        4 | 12 | 11 => return TX_32X32 as i32 as TX_SIZE,
        18 => return TX_32X16 as i32 as TX_SIZE,
        17 => return TX_16X32 as i32 as TX_SIZE,
        _ => return tx_size,
    };
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_block_dimensions(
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
pub(crate) extern "C-unwind" fn av1_get_ext_tx_set_type(
    tx_size: TX_SIZE,
    is_inter: i32,
    use_reduced_set: i32,
) -> TxSetType {
    let tx_size_sqr_up: TX_SIZE = txsize_sqr_up_map[tx_size as usize];
    if tx_size_sqr_up as i32 > TX_32X32 as i32 {
        return EXT_TX_SET_DCTONLY as i32 as TxSetType;
    }
    if tx_size_sqr_up as i32 == TX_32X32 as i32 {
        return (if is_inter != 0 {
            EXT_TX_SET_DCT_IDTX as i32
        } else {
            EXT_TX_SET_DCTONLY as i32
        }) as TxSetType;
    }
    if use_reduced_set != 0 {
        return (if is_inter != 0 {
            EXT_TX_SET_DCT_IDTX as i32
        } else {
            EXT_TX_SET_DTT4_IDTX as i32
        }) as TxSetType;
    }
    let tx_size_sqr: TX_SIZE = txsize_sqr_map[tx_size as usize];
    return av1_ext_tx_set_lookup[is_inter as usize]
        [(tx_size_sqr as i32 == TX_16X16 as i32) as i32 as usize];
}

#[inline]
pub(crate) extern "C-unwind" fn av1_get_max_eob(tx_size: TX_SIZE) -> i32 {
    if tx_size as i32 == TX_64X64 as i32
        || tx_size as i32 == TX_64X32 as i32
        || tx_size as i32 == TX_32X64 as i32
    {
        return 1024;
    }
    if tx_size as i32 == TX_16X64 as i32 || tx_size as i32 == TX_64X16 as i32 {
        return 512;
    }
    return tx_size_2d[tx_size as usize];
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_max_uv_txsize(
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
pub(crate) unsafe extern "C-unwind" fn av1_get_tx_size(
    plane: i32,
    xd: *const MACROBLOCKD,
) -> TX_SIZE {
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
pub(crate) unsafe extern "C-unwind" fn av1_get_tx_type(
    xd: *const MACROBLOCKD,
    plane_type: PLANE_TYPE,
    mut blk_row: i32,
    mut blk_col: i32,
    tx_size: TX_SIZE,
    reduced_tx_set: i32,
) -> TX_TYPE {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    if (*xd).lossless[(*mbmi).segment_id() as usize] != 0
        || txsize_sqr_up_map[tx_size as usize] as i32 > TX_32X32 as i32
    {
        return DCT_DCT as i32 as TX_TYPE;
    }
    let mut tx_type: TX_TYPE = 0;
    if plane_type as i32 == PLANE_TYPE_Y as i32 {
        tx_type = *((*xd).tx_type_map)
            .offset((blk_row * (*xd).tx_type_map_stride + blk_col) as isize)
            as TX_TYPE;
    } else {
        if is_inter_block(mbmi) != 0 {
            let pd: *const macroblockd_plane =
                &*((*xd).plane).as_ptr().offset(plane_type as isize) as *const macroblockd_plane;
            blk_row <<= (*pd).subsampling_y;
            blk_col <<= (*pd).subsampling_x;
            tx_type = *((*xd).tx_type_map)
                .offset((blk_row * (*xd).tx_type_map_stride + blk_col) as isize)
                as TX_TYPE;
        } else {
            tx_type = intra_mode_to_tx_type(mbmi, PLANE_TYPE_UV as i32 as PLANE_TYPE);
        }
        let tx_set_type: TxSetType =
            av1_get_ext_tx_set_type(tx_size, is_inter_block(mbmi), reduced_tx_set) as TxSetType;
        if av1_ext_tx_used[tx_set_type as usize][tx_type as usize] == 0 {
            tx_type = DCT_DCT as i32 as TX_TYPE;
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && !((tx_type as i32) < TX_TYPES as i32) {
        crate::platform::ferrisma_assert_fail(
            b"tx_type < TX_TYPES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1311 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"av1_get_tx_type\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && av1_ext_tx_used
            [av1_get_ext_tx_set_type(tx_size, is_inter_block(mbmi), reduced_tx_set) as usize]
            [tx_type as usize]
            == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_ext_tx_used[av1_get_ext_tx_set_type(tx_size, is_inter_block(mbmi), reduced_tx_set)][tx_type]\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8
                as *const core::ffi::c_char,
            1313 as u32,
            (::core::mem::transmute::<
                [u8; 16],
                [core::ffi::c_char; 16],
            >(*b"av1_get_tx_type\0"))
                .as_ptr(),
        );
    } else {
    };
    return tx_type;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_get_txb_size_index(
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
pub(crate) extern "C-unwind" fn block_signals_txsize(bsize: BLOCK_SIZE) -> i32 {
    return (bsize as i32 > BLOCK_4X4 as i32) as i32;
}

#[inline]
pub(crate) extern "C-unwind" fn bsize_to_max_depth(bsize: BLOCK_SIZE) -> i32 {
    static bsize_to_max_depth_table: [u8; 22] = [
        0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8,
        2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8, 2 as u8,
        2 as u8, 2 as u8,
    ];
    return bsize_to_max_depth_table[bsize as usize] as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn bsize_to_tx_size_cat(bsize: BLOCK_SIZE) -> i32 {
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
pub(crate) unsafe extern "C-unwind" fn check_num_overlappable_neighbors(
    mbmi: *const MB_MODE_INFO,
) -> i32 {
    return ((*mbmi).overlappable_neighbors as i32 != 0) as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn comp_ref0(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static lut: [MV_REFERENCE_FRAME; 9] = [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[MV_REFERENCE_FRAME; 9]>() as usize)
            .wrapping_div(::core::mem::size_of::<MV_REFERENCE_FRAME>() as usize)
            as i32
            == TOTAL_UNIDIR_COMP_REFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            397 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"comp_ref0\0")).as_ptr(),
        );
    } else {
    };
    return lut[ref_idx as usize];
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn comp_ref1(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static lut: [MV_REFERENCE_FRAME; 9] = [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[MV_REFERENCE_FRAME; 9]>() as usize)
            .wrapping_div(::core::mem::size_of::<MV_REFERENCE_FRAME>() as usize)
            as i32
            == TOTAL_UNIDIR_COMP_REFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            413 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"comp_ref1\0")).as_ptr(),
        );
    } else {
    };
    return lut[ref_idx as usize];
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn compound_ref0_mode(
    mode: PREDICTION_MODE,
) -> PREDICTION_MODE {
    static lut: [PREDICTION_MODE; 25] = [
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
        NEARESTMV as i32 as PREDICTION_MODE,
        NEARMV as i32 as PREDICTION_MODE,
        GLOBALMV as i32 as PREDICTION_MODE,
        NEWMV as i32 as PREDICTION_MODE,
        NEARESTMV as i32 as PREDICTION_MODE,
        NEARMV as i32 as PREDICTION_MODE,
        NEARESTMV as i32 as PREDICTION_MODE,
        NEWMV as i32 as PREDICTION_MODE,
        NEARMV as i32 as PREDICTION_MODE,
        NEWMV as i32 as PREDICTION_MODE,
        GLOBALMV as i32 as PREDICTION_MODE,
        NEWMV as i32 as PREDICTION_MODE,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[PREDICTION_MODE; 25]>() as usize)
            .wrapping_div(::core::mem::size_of::<PREDICTION_MODE>() as usize) as i32
            == MB_MODE_COUNT as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == MB_MODE_COUNT\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            113 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"compound_ref0_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(is_inter_compound_mode(mode) != 0 || is_inter_singleref_mode(mode) != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"is_inter_compound_mode(mode) || is_inter_singleref_mode(mode)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            114 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"compound_ref0_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    return lut[mode as usize];
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn compound_ref1_mode(
    mode: PREDICTION_MODE,
) -> PREDICTION_MODE {
    static lut: [PREDICTION_MODE; 25] = [
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        NEARESTMV as i32 as PREDICTION_MODE,
        NEARMV as i32 as PREDICTION_MODE,
        NEWMV as i32 as PREDICTION_MODE,
        NEARESTMV as i32 as PREDICTION_MODE,
        NEWMV as i32 as PREDICTION_MODE,
        NEARMV as i32 as PREDICTION_MODE,
        GLOBALMV as i32 as PREDICTION_MODE,
        NEWMV as i32 as PREDICTION_MODE,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[PREDICTION_MODE; 25]>() as usize)
            .wrapping_div(::core::mem::size_of::<PREDICTION_MODE>() as usize) as i32
            == MB_MODE_COUNT as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == MB_MODE_COUNT\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            146 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"compound_ref1_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && is_inter_compound_mode(mode) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"is_inter_compound_mode(mode)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            147 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"compound_ref1_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    return lut[mode as usize];
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn get_bit_depth_info(xd: *const MACROBLOCKD) -> BitDepthInfo {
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
pub(crate) unsafe extern "C-unwind" fn get_buf_by_bd(
    xd: *const MACROBLOCKD,
    buf16: *mut u8,
) -> *mut u8 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        (buf16 as usize >> 1) as *mut u8
    } else {
        buf16
    };
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn get_default_tx_type(
    plane_type: PLANE_TYPE,
    xd: *const MACROBLOCKD,
    tx_size: TX_SIZE,
    use_screen_content_tools: i32,
) -> TX_TYPE {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    if is_inter_block(mbmi) != 0
        || plane_type as i32 != PLANE_TYPE_Y as i32
        || (*xd).lossless[(*mbmi).segment_id() as usize] != 0
        || tx_size as i32 >= TX_32X32 as i32
        || use_screen_content_tools != 0
    {
        return DCT_DCT as i32 as TX_TYPE;
    }
    return intra_mode_to_tx_type(mbmi, plane_type);
}

#[inline]
pub(crate) extern "C-unwind" fn get_ext_tx_set(
    tx_size: TX_SIZE,
    is_inter: i32,
    use_reduced_set: i32,
) -> i32 {
    let set_type: TxSetType =
        av1_get_ext_tx_set_type(tx_size, is_inter, use_reduced_set) as TxSetType;
    return ext_tx_set_index[is_inter as usize][set_type as usize];
}

#[inline]
pub(crate) extern "C-unwind" fn get_ext_tx_types(
    tx_size: TX_SIZE,
    is_inter: i32,
    use_reduced_set: i32,
) -> i32 {
    let set_type: i32 = av1_get_ext_tx_set_type(tx_size, is_inter, use_reduced_set) as i32;
    return av1_num_ext_tx_set[set_type as usize];
}

#[inline]
pub(crate) extern "C-unwind" fn get_partition_subsize(
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
) -> BLOCK_SIZE {
    if partition as i32 == PARTITION_INVALID as i32 {
        return BLOCK_INVALID;
    } else {
        let sqr_bsize_idx: i32 = get_sqr_bsize_idx(bsize) as i32;
        return (if sqr_bsize_idx >= SQR_BLOCK_SIZES {
            BLOCK_INVALID as i32
        } else {
            subsize_lookup[partition as usize][sqr_bsize_idx as usize] as i32
        }) as BLOCK_SIZE;
    };
}

#[inline]
pub(crate) extern "C-unwind" fn get_sqr_bsize_idx(bsize: BLOCK_SIZE) -> i32 {
    match bsize as i32 {
        0 => return 0,
        3 => return 1,
        6 => return 2,
        9 => return 3,
        12 => return 4,
        15 => return 5,
        _ => return SQR_BLOCK_SIZES,
    };
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn get_uv_mode(mode: UV_PREDICTION_MODE) -> PREDICTION_MODE {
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
pub(crate) unsafe extern "C-unwind" fn get_vartx_max_txsize(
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
pub(crate) unsafe extern "C-unwind" fn has_second_ref(mbmi: *const MB_MODE_INFO) -> i32 {
    return ((*mbmi).ref_frame[1] as i32 > INTRA_FRAME as i32) as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn has_uni_comp_refs(mbmi: *const MB_MODE_INFO) -> i32 {
    return (has_second_ref(mbmi) != 0
        && ((*mbmi).ref_frame[0] as i32 >= BWDREF_FRAME as i32) as i32
            ^ ((*mbmi).ref_frame[1] as i32 >= BWDREF_FRAME as i32) as i32
            == 0) as i32;
}

#[inline]
pub(crate) extern "C-unwind" fn have_nearmv_in_inter_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 == NEARMV as i32
        || mode as i32 == NEAR_NEARMV as i32
        || mode as i32 == NEAR_NEWMV as i32
        || mode as i32 == NEW_NEARMV as i32) as i32;
}

#[inline]
pub(crate) extern "C-unwind" fn have_newmv_in_inter_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 == NEWMV as i32
        || mode as i32 == NEW_NEWMV as i32
        || mode as i32 == NEAREST_NEWMV as i32
        || mode as i32 == NEW_NEARESTMV as i32
        || mode as i32 == NEAR_NEWMV as i32
        || mode as i32 == NEW_NEARMV as i32) as i32;
}

pub(crate) unsafe extern "C-unwind" fn intra_mode_to_tx_type(
    mbmi: *const MB_MODE_INFO,
    plane_type: PLANE_TYPE,
) -> TX_TYPE {
    static _intra_mode_to_tx_type: [TX_TYPE; 13] = [
        DCT_DCT as i32 as TX_TYPE,
        ADST_DCT as i32 as TX_TYPE,
        DCT_ADST as i32 as TX_TYPE,
        DCT_DCT as i32 as TX_TYPE,
        ADST_ADST as i32 as TX_TYPE,
        ADST_DCT as i32 as TX_TYPE,
        DCT_ADST as i32 as TX_TYPE,
        DCT_ADST as i32 as TX_TYPE,
        ADST_DCT as i32 as TX_TYPE,
        ADST_ADST as i32 as TX_TYPE,
        ADST_DCT as i32 as TX_TYPE,
        DCT_ADST as i32 as TX_TYPE,
        ADST_ADST as i32 as TX_TYPE,
    ];
    let mode: PREDICTION_MODE = (if plane_type as i32 == PLANE_TYPE_Y as i32 {
        (*mbmi).mode as i32
    } else {
        get_uv_mode((*mbmi).uv_mode) as i32
    }) as PREDICTION_MODE;
    if cfg!(debug_assertions) as i32 != 0 && !((mode as i32) < INTRA_MODES as i32) {
        crate::platform::ferrisma_assert_fail(
            b"mode < INTRA_MODES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1026 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"intra_mode_to_tx_type\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return _intra_mode_to_tx_type[mode as usize];
}

#[inline]
pub(crate) extern "C-unwind" fn is_comp_ref_allowed(bsize: BLOCK_SIZE) -> i32 {
    return ((if (block_size_wide[bsize as usize] as i32) < block_size_high[bsize as usize] as i32 {
        block_size_wide[bsize as usize] as i32
    } else {
        block_size_high[bsize as usize] as i32
    }) >= 8) as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        1
    } else {
        0
    };
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn is_global_mv_block(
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
pub(crate) extern "C-unwind" fn is_inter_compound_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= COMP_INTER_MODE_START as i32
        && (mode as i32) < COMP_INTER_MODE_END as i32) as i32;
}

#[inline]
pub(crate) extern "C-unwind" fn is_inter_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= INTER_MODE_START as i32 && (mode as i32) < INTER_MODE_END as i32)
        as i32;
}

#[inline]
pub(crate) extern "C-unwind" fn is_inter_singleref_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= SINGLE_INTER_MODE_START as i32
        && (mode as i32) < SINGLE_INTER_MODE_END as i32) as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn is_interintra_allowed(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_interintra_allowed_bsize((*mbmi).bsize) != 0
        && is_interintra_allowed_mode((*mbmi).mode) != 0
        && is_interintra_allowed_ref(((*mbmi).ref_frame).as_ptr()) != 0) as i32;
}

#[inline]
pub(crate) extern "C-unwind" fn is_interintra_allowed_bsize(bsize: BLOCK_SIZE) -> i32 {
    return (bsize as i32 >= BLOCK_8X8 as i32 && bsize as i32 <= BLOCK_32X32 as i32) as i32;
}

#[inline]
pub(crate) extern "C-unwind" fn is_interintra_allowed_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= SINGLE_INTER_MODE_START as i32
        && (mode as i32) < SINGLE_INTER_MODE_END as i32) as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn is_interintra_allowed_ref(
    rf: *const MV_REFERENCE_FRAME,
) -> i32 {
    return (*rf.offset(0) as i32 > INTRA_FRAME as i32 && *rf.offset(1) as i32 <= INTRA_FRAME as i32)
        as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn is_interintra_pred(mbmi: *const MB_MODE_INFO) -> i32 {
    return ((*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32
        && (*mbmi).ref_frame[1] as i32 == INTRA_FRAME as i32
        && is_interintra_allowed(mbmi) != 0) as i32;
}

#[inline]
pub(crate) extern "C-unwind" fn is_masked_compound_type(type_0: COMPOUND_TYPE) -> i32 {
    return (type_0 as i32 == COMPOUND_WEDGE as i32 || type_0 as i32 == COMPOUND_DIFFWTD as i32)
        as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn is_motion_variation_allowed_bsize(bsize: BLOCK_SIZE) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1461 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"is_motion_variation_allowed_bsize\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return ((if (block_size_wide[bsize as usize] as i32) < block_size_high[bsize as usize] as i32 {
        block_size_wide[bsize as usize] as i32
    } else {
        block_size_high[bsize as usize] as i32
    }) >= 8) as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn is_motion_variation_allowed_compound(
    mbmi: *const MB_MODE_INFO,
) -> i32 {
    return (has_second_ref(mbmi) == 0) as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn is_neighbor_overlappable(mbmi: *const MB_MODE_INFO) -> i32 {
    return is_inter_block(mbmi);
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn is_nontrans_global_motion(
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
) -> i32 {
    let mut ref_0: i32 = 0;
    if (*mbmi).mode as i32 != GLOBALMV as i32 && (*mbmi).mode as i32 != GLOBAL_GLOBALMV as i32 {
        return 0;
    }
    if (if (mi_size_wide[(*mbmi).bsize as usize] as i32)
        < mi_size_high[(*mbmi).bsize as usize] as i32
    {
        mi_size_wide[(*mbmi).bsize as usize] as i32
    } else {
        mi_size_high[(*mbmi).bsize as usize] as i32
    }) < 2
    {
        return 0;
    }
    ref_0 = 0;
    while ref_0 < 1 + has_second_ref(mbmi) {
        if (*((*xd).global_motion).offset((*mbmi).ref_frame[ref_0 as usize] as isize)).wmtype as i32
            == TRANSLATION as i32
        {
            return 0;
        }
        ref_0 += 1;
    }
    return 1;
}

#[inline]
pub(crate) extern "C-unwind" fn is_rect_tx(tx_size: TX_SIZE) -> i32 {
    return (tx_size as i32 >= TX_SIZES as i32) as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn motion_mode_allowed(
    gm_params: *const WarpedMotionParams,
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
    allow_warped_motion: i32,
) -> MOTION_MODE {
    if check_num_overlappable_neighbors(mbmi) == 0 {
        return SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    }
    if (*xd).cur_frame_force_integer_mv == 0 {
        let gm_type: TransformationType = (*gm_params.offset((*mbmi).ref_frame[0] as isize)).wmtype;
        if is_global_mv_block(mbmi, gm_type) != 0 {
            return SIMPLE_TRANSLATION as i32 as MOTION_MODE;
        }
    }
    if is_motion_variation_allowed_bsize((*mbmi).bsize) != 0
        && is_inter_mode((*mbmi).mode) != 0
        && (*mbmi).ref_frame[1] as i32 != INTRA_FRAME as i32
        && is_motion_variation_allowed_compound(mbmi) != 0
    {
        if cfg!(debug_assertions) as i32 != 0 && has_second_ref(mbmi) != 0 {
            crate::platform::ferrisma_assert_fail(
                b"!has_second_ref(mbmi)\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1488 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"motion_mode_allowed\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if (*mbmi).num_proj_ref as i32 >= 1
            && allow_warped_motion != 0
            && (*xd).cur_frame_force_integer_mv == 0
            && av1_is_scaled((*xd).block_ref_scale_factors[0]) == 0
        {
            return WARPED_CAUSAL as i32 as MOTION_MODE;
        }
        return OBMC_CAUSAL as i32 as MOTION_MODE;
    }
    return SIMPLE_TRANSLATION as i32 as MOTION_MODE;
}

#[inline]
pub(crate) extern "C-unwind" fn tx_size_from_tx_mode(
    bsize: BLOCK_SIZE,
    tx_mode: TX_MODE,
) -> TX_SIZE {
    let largest_tx_size: TX_SIZE = tx_mode_to_biggest_tx_size[tx_mode as usize];
    let max_rect_tx_size: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    if bsize as i32 == BLOCK_4X4 as i32 {
        return (if (max_txsize_lookup[bsize as usize] as i32) < largest_tx_size as i32 {
            max_txsize_lookup[bsize as usize] as i32
        } else {
            largest_tx_size as i32
        }) as TX_SIZE;
    }
    if txsize_sqr_map[max_rect_tx_size as usize] as i32 <= largest_tx_size as i32 {
        return max_rect_tx_size;
    } else {
        return largest_tx_size;
    };
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn update_txk_array(
    xd: *mut MACROBLOCKD,
    blk_row: i32,
    blk_col: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
) {
    let stride: i32 = (*xd).tx_type_map_stride;
    *((*xd).tx_type_map).offset((blk_row * stride + blk_col) as isize) = tx_type as u8;
    let txw: i32 = tx_size_wide_unit[tx_size as usize];
    let txh: i32 = tx_size_high_unit[tx_size as usize];
    if txw == tx_size_wide_unit[TX_64X64 as i32 as usize]
        || txh == tx_size_high_unit[TX_64X64 as i32 as usize]
    {
        let tx_unit: i32 = tx_size_wide_unit[TX_16X16 as i32 as usize];
        let mut idy: i32 = 0;
        while idy < txh {
            let mut idx: i32 = 0;
            while idx < txw {
                *((*xd).tx_type_map).offset(((blk_row + idy) * stride + blk_col + idx) as isize) =
                    tx_type as u8;
                idx += tx_unit;
            }
            idy += tx_unit;
        }
    }
}
