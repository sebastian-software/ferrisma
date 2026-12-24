/*
 * Copyright (c) 2017, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/decoder/decodetxb.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::entdec::{od_ec_decode_bool_q15, od_ec_decode_cdf_q15};
use crate::av1::common::blockd::av1_set_entropy_contexts;
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::idct::av1_get_tx_scale;
use crate::av1::common::quant_common::av1_get_iqmatrix;
use crate::av1::common::scan::av1_scan_orders;
use crate::av1::common::txb_common::{
    av1_eob_group_start, av1_eob_offset_bits, av1_nz_map_ctx_offset,
};
use crate::av1::decoder::decodemv::av1_read_tx_type;
use crate::av1::decoder::types::*;
use crate::types::*;
use libc::memset;

pub type br_cdf_arr = *mut [aom_cdf_prob; 5];
pub type base_cdf_arr = *mut [aom_cdf_prob; 5];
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
static num_pels_log2_lookup: [u8; 22] = [
    4, 5, 5, 6, 7, 7, 8, 9, 9, 10, 11, 11, 12, 13, 13, 14, 6, 6, 8, 8, 10, 10,
];
static tx_size_wide: [i32; 19] = [
    4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64,
];
static tx_size_high: [i32; 19] = [
    4, 8, 16, 32, 64, 8, 4, 16, 8, 32, 16, 64, 32, 16, 4, 32, 8, 64, 16,
];
static tx_size_wide_unit: [i32; 19] = [1, 2, 4, 8, 16, 1, 2, 2, 4, 4, 8, 8, 16, 1, 4, 2, 8, 4, 16];
static tx_size_high_unit: [i32; 19] = [1, 2, 4, 8, 16, 2, 1, 4, 2, 8, 4, 16, 8, 4, 1, 8, 2, 16, 4];
static tx_size_high_log2: [i32; 19] = [2, 3, 4, 5, 6, 3, 2, 4, 3, 5, 4, 6, 5, 4, 2, 5, 3, 6, 4];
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
static txsize_sqr_map: [TX_SIZE; 19] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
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
static txsize_log2_minus4: [i8; 19] = [0, 2, 4, 6, 6, 1, 1, 3, 3, 5, 5, 6, 6, 2, 2, 4, 4, 5, 5];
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
#[inline]
extern "C-unwind" fn combine_entropy_contexts(a: ENTROPY_CONTEXT, b: ENTROPY_CONTEXT) -> i32 {
    return (a as i32 != 0) as i32 + (b as i32 != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_entropy_context(
    tx_size: TX_SIZE,
    a: *const ENTROPY_CONTEXT,
    l: *const ENTROPY_CONTEXT,
) -> i32 {
    let mut above_ec: ENTROPY_CONTEXT = 0 as ENTROPY_CONTEXT;
    let mut left_ec: ENTROPY_CONTEXT = 0 as ENTROPY_CONTEXT;
    match tx_size as i32 {
        0 => {
            above_ec = (*a.offset(0) as i32 != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*l.offset(0) as i32 != 0) as i32 as ENTROPY_CONTEXT;
        }
        5 => {
            above_ec = (*a.offset(0) as i32 != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u16) != 0) as i32 as ENTROPY_CONTEXT;
        }
        6 => {
            above_ec = (*(a as *const u16) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*l.offset(0) as i32 != 0) as i32 as ENTROPY_CONTEXT;
        }
        7 => {
            above_ec = (*(a as *const u16) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
        }
        8 => {
            above_ec = (*(a as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u16) != 0) as i32 as ENTROPY_CONTEXT;
        }
        9 => {
            above_ec = (*(a as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
        }
        10 => {
            above_ec = (*(a as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
        }
        1 => {
            above_ec = (*(a as *const u16) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u16) != 0) as i32 as ENTROPY_CONTEXT;
        }
        2 => {
            above_ec = (*(a as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
        }
        3 => {
            above_ec = (*(a as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
        }
        4 => {
            above_ec =
                (*(a as *const u64) | *(a.offset(8) as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec =
                (*(l as *const u64) | *(l.offset(8) as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
        }
        11 => {
            above_ec = (*(a as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec =
                (*(l as *const u64) | *(l.offset(8) as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
        }
        12 => {
            above_ec =
                (*(a as *const u64) | *(a.offset(8) as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
        }
        13 => {
            above_ec = (*a.offset(0) as i32 != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
        }
        14 => {
            above_ec = (*(a as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*l.offset(0) as i32 != 0) as i32 as ENTROPY_CONTEXT;
        }
        15 => {
            above_ec = (*(a as *const u16) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
        }
        16 => {
            above_ec = (*(a as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u16) != 0) as i32 as ENTROPY_CONTEXT;
        }
        17 => {
            above_ec = (*(a as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec =
                (*(l as *const u64) | *(l.offset(8) as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
        }
        18 => {
            above_ec =
                (*(a as *const u64) | *(a.offset(8) as *const u64) != 0) as i32 as ENTROPY_CONTEXT;
            left_ec = (*(l as *const u32) != 0) as i32 as ENTROPY_CONTEXT;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid transform size.\"\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/entropy.h\0" as *const u8 as *const core::ffi::c_char,
                    168 as u32,
                    (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                        *b"get_entropy_context\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    return combine_entropy_contexts(above_ec, left_ec);
}
#[inline]
extern "C-unwind" fn get_txsize_entropy_ctx(txsize: TX_SIZE) -> TX_SIZE {
    return (txsize_sqr_map[txsize as usize] as i32 + txsize_sqr_up_map[txsize as usize] as i32 + 1
        >> 1) as TX_SIZE;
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
unsafe extern "C-unwind" fn intra_mode_to_tx_type(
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
static av1_ext_tx_used: [[i32; 16]; 6] = [
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
];
static av1_ext_tx_set_lookup: [[TxSetType; 2]; 2] = [
    [
        EXT_TX_SET_DTT4_IDTX_1DDCT as i32 as TxSetType,
        EXT_TX_SET_DTT4_IDTX as i32 as TxSetType,
    ],
    [
        EXT_TX_SET_ALL16 as i32 as TxSetType,
        EXT_TX_SET_DTT9_IDTX_1DDCT as i32 as TxSetType,
    ],
];
#[inline]
extern "C-unwind" fn av1_get_ext_tx_set_type(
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
unsafe extern "C-unwind" fn av1_get_tx_type(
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
extern "C-unwind" fn av1_get_adjusted_tx_size(tx_size: TX_SIZE) -> TX_SIZE {
    match tx_size as i32 {
        4 | 12 | 11 => return TX_32X32 as i32 as TX_SIZE,
        18 => return TX_32X16 as i32 as TX_SIZE,
        17 => return TX_16X32 as i32 as TX_SIZE,
        _ => return tx_size,
    };
}
#[inline]
extern "C-unwind" fn get_plane_type(plane: i32) -> PLANE_TYPE {
    return (if plane == 0 {
        PLANE_TYPE_Y as i32
    } else {
        PLANE_TYPE_UV as i32
    }) as PLANE_TYPE;
}
#[inline]
unsafe extern "C-unwind" fn get_default_scan(
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
) -> *const SCAN_ORDER {
    return &*(*(&raw const av1_scan_orders)
        .cast::<[SCAN_ORDER; 16]>()
        .offset(tx_size as isize))
    .as_ptr()
    .offset(tx_type as isize) as *const SCAN_ORDER;
}
#[inline]
unsafe extern "C-unwind" fn get_scan(tx_size: TX_SIZE, tx_type: TX_TYPE) -> *const SCAN_ORDER {
    return get_default_scan(tx_size, tx_type);
}
static tx_type_to_class: [TX_CLASS; 16] = [
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_2D as i32 as TX_CLASS,
    TX_CLASS_VERT as i32 as TX_CLASS,
    TX_CLASS_HORIZ as i32 as TX_CLASS,
    TX_CLASS_VERT as i32 as TX_CLASS,
    TX_CLASS_HORIZ as i32 as TX_CLASS,
    TX_CLASS_VERT as i32 as TX_CLASS,
    TX_CLASS_HORIZ as i32 as TX_CLASS,
];
#[inline]
extern "C-unwind" fn get_txb_bhl(mut tx_size: TX_SIZE) -> i32 {
    tx_size = av1_get_adjusted_tx_size(tx_size);
    return tx_size_high_log2[tx_size as usize];
}
#[inline]
extern "C-unwind" fn get_txb_wide(mut tx_size: TX_SIZE) -> i32 {
    tx_size = av1_get_adjusted_tx_size(tx_size);
    return tx_size_wide[tx_size as usize];
}
#[inline]
extern "C-unwind" fn get_txb_high(mut tx_size: TX_SIZE) -> i32 {
    tx_size = av1_get_adjusted_tx_size(tx_size);
    return tx_size_high[tx_size as usize];
}
#[inline]
unsafe extern "C-unwind" fn set_levels(levels_buf: *mut u8, height: i32) -> *mut u8 {
    return levels_buf.offset((TX_PAD_TOP * (height + TX_PAD_HOR)) as isize);
}
#[inline]
extern "C-unwind" fn get_padded_idx(idx: i32, bhl: i32) -> i32 {
    return idx + (idx >> bhl << TX_PAD_HOR_LOG2);
}
#[inline]
unsafe extern "C-unwind" fn get_br_ctx_2d(levels: *const u8, c: i32, bhl: i32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(c > 0) {
        crate::platform::ferrisma_assert_fail(
            b"c > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
            76 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"get_br_ctx_2d\0"))
                .as_ptr(),
        );
    } else {
    };
    let col: i32 = c >> bhl;
    let row: i32 = c - (col << bhl);
    let stride: i32 = (1 << bhl) + TX_PAD_HOR;
    let pos: i32 = col * stride + row;
    let mut mag: i32 =
        (if (*levels.offset((pos + 1) as isize) as i32) < 4 * (4 - 1) + 2 + 1 {
            *levels.offset((pos + 1) as isize) as i32
        } else {
            4 * (4 - 1) + 2 + 1
        }) + (if (*levels.offset((pos + stride) as isize) as i32) < 4 * (4 - 1) + 2 + 1 {
            *levels.offset((pos + stride) as isize) as i32
        } else {
            4 * (4 - 1) + 2 + 1
        }) + (if (*levels.offset((pos + 1 + stride) as isize) as i32) < 4 * (4 - 1) + 2 + 1 {
            *levels.offset((pos + 1 + stride) as isize) as i32
        } else {
            4 * (4 - 1) + 2 + 1
        });
    mag = if (mag + 1 >> 1) < 6 { mag + 1 >> 1 } else { 6 };
    if row | col < 2 {
        return mag + 7;
    }
    return mag + 14;
}
#[inline(always)]
extern "C-unwind" fn get_br_ctx_eob(c: i32, bhl: i32, tx_class: TX_CLASS) -> i32 {
    let col: i32 = c >> bhl;
    let row: i32 = c - (col << bhl);
    if c == 0 {
        return 0;
    }
    if tx_class as i32 == TX_CLASS_2D as i32 && row < 2 && col < 2
        || tx_class as i32 == TX_CLASS_HORIZ as i32 && col == 0
        || tx_class as i32 == TX_CLASS_VERT as i32 && row == 0
    {
        return 7;
    }
    return 14;
}
#[inline(always)]
unsafe extern "C-unwind" fn get_br_ctx(
    levels: *const u8,
    c: i32,
    bhl: i32,
    tx_class: TX_CLASS,
) -> i32 {
    let col: i32 = c >> bhl;
    let row: i32 = c - (col << bhl);
    let stride: i32 = (1 << bhl) + TX_PAD_HOR;
    let pos: i32 = col * stride + row;
    let mut mag: i32 = *levels.offset((pos + 1) as isize) as i32;
    mag += *levels.offset((pos + stride) as isize) as i32;
    match tx_class as i32 {
        0 => {
            mag += *levels.offset((pos + stride + 1) as isize) as i32;
            mag = if (mag + 1 >> 1) < 6 { mag + 1 >> 1 } else { 6 };
            if c == 0 {
                return mag;
            }
            if row < 2 && col < 2 {
                return mag + 7;
            }
        }
        1 => {
            mag += *levels.offset((pos + (stride << 1)) as isize) as i32;
            mag = if (mag + 1 >> 1) < 6 { mag + 1 >> 1 } else { 6 };
            if c == 0 {
                return mag;
            }
            if col == 0 {
                return mag + 7;
            }
        }
        2 => {
            mag += *levels.offset((pos + 2) as isize) as i32;
            mag = if (mag + 1 >> 1) < 6 { mag + 1 >> 1 } else { 6 };
            if c == 0 {
                return mag;
            }
            if row == 0 {
                return mag + 7;
            }
        }
        _ => {}
    }
    return mag + 14;
}
static clip_max3: [u8; 256] = [
    0, 1, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
];
#[inline(always)]
unsafe extern "C-unwind" fn get_nz_mag(levels: *const u8, bhl: i32, tx_class: TX_CLASS) -> i32 {
    let mut mag: i32 = 0;
    mag = clip_max3[*levels.offset(((1 << bhl) + TX_PAD_HOR) as isize) as usize] as i32;
    mag += clip_max3[*levels.offset(1) as usize] as i32;
    if tx_class as i32 == TX_CLASS_2D as i32 {
        mag += clip_max3[*levels.offset(((1 << bhl) + TX_PAD_HOR + 1) as isize) as usize] as i32;
        mag += clip_max3[*levels.offset(((2 << bhl) + (2 << TX_PAD_HOR_LOG2)) as isize) as usize]
            as i32;
        mag += clip_max3[*levels.offset(2) as usize] as i32;
    } else if tx_class as i32 == TX_CLASS_VERT as i32 {
        mag += clip_max3[*levels.offset(2) as usize] as i32;
        mag += clip_max3[*levels.offset(3) as usize] as i32;
        mag += clip_max3[*levels.offset(4) as usize] as i32;
    } else {
        mag += clip_max3[*levels.offset(((2 << bhl) + (2 << TX_PAD_HOR_LOG2)) as isize) as usize]
            as i32;
        mag += clip_max3[*levels.offset(((3 << bhl) + (3 << TX_PAD_HOR_LOG2)) as isize) as usize]
            as i32;
        mag += clip_max3[*levels.offset(((4 << bhl) + (4 << TX_PAD_HOR_LOG2)) as isize) as usize]
            as i32;
    }
    return mag;
}
static nz_map_ctx_offset_1d: [i32; 32] = [
    NZ_MAP_CTX_0,
    NZ_MAP_CTX_5,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
    NZ_MAP_CTX_10,
];
#[inline(always)]
unsafe extern "C-unwind" fn get_nz_map_ctx_from_stats(
    stats: i32,
    coeff_idx: i32,
    bhl: i32,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
) -> i32 {
    if tx_class as i32 | coeff_idx == 0 {
        return 0;
    }
    let mut ctx: i32 = stats + 1 >> 1;
    ctx = if ctx < 4 { ctx } else { 4 };
    match tx_class as i32 {
        0 => {
            return ctx
                + *(av1_nz_map_ctx_offset[tx_size as usize]).offset(coeff_idx as isize) as i32;
        }
        1 => {
            let col: i32 = coeff_idx >> bhl;
            return ctx + nz_map_ctx_offset_1d[col as usize];
        }
        2 => {
            let col_0: i32 = coeff_idx >> bhl;
            let row: i32 = coeff_idx - (col_0 << bhl);
            return ctx + nz_map_ctx_offset_1d[row as usize];
        }
        _ => {}
    }
    return 0;
}
#[inline]
extern "C-unwind" fn get_lower_levels_ctx_eob(bhl: i32, width: i32, scan_idx: i32) -> i32 {
    if scan_idx == 0 {
        return 0;
    }
    if scan_idx <= (width << bhl) / 8 {
        return 1;
    }
    if scan_idx <= (width << bhl) / 4 {
        return 2;
    }
    return 3;
}
#[inline]
unsafe extern "C-unwind" fn get_lower_levels_ctx_2d(
    mut levels: *const u8,
    coeff_idx: i32,
    bhl: i32,
    tx_size: TX_SIZE,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(coeff_idx > 0) {
        crate::platform::ferrisma_assert_fail(
            b"coeff_idx > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
            238 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"get_lower_levels_ctx_2d\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut mag: i32 = 0;
    levels = levels.offset(get_padded_idx(coeff_idx, bhl) as isize);
    mag = if (*levels.offset(((1 << bhl) + 4) as isize) as i32) < 3 {
        *levels.offset(((1 << bhl) + 4) as isize) as i32
    } else {
        3
    };
    mag += if (*levels.offset(1) as i32) < 3 {
        *levels.offset(1) as i32
    } else {
        3
    };
    mag += if (*levels.offset(((1 << bhl) + 4 + 1) as isize) as i32) < 3 {
        *levels.offset(((1 << bhl) + 4 + 1) as isize) as i32
    } else {
        3
    };
    mag += if (*levels.offset(((2 << bhl) + (2 << 2)) as isize) as i32) < 3 {
        *levels.offset(((2 << bhl) + (2 << 2)) as isize) as i32
    } else {
        3
    };
    mag += if (*levels.offset(2) as i32) < 3 {
        *levels.offset(2) as i32
    } else {
        3
    };
    let ctx: i32 = if (mag + 1 >> 1) < 4 { mag + 1 >> 1 } else { 4 };
    return ctx + *(av1_nz_map_ctx_offset[tx_size as usize]).offset(coeff_idx as isize) as i32;
}
#[inline(always)]
unsafe extern "C-unwind" fn get_lower_levels_ctx(
    levels: *const u8,
    coeff_idx: i32,
    bhl: i32,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
) -> i32 {
    let stats: i32 = get_nz_mag(
        levels.offset(get_padded_idx(coeff_idx, bhl) as isize),
        bhl,
        tx_class,
    ) as i32;
    return get_nz_map_ctx_from_stats(stats, coeff_idx, bhl, tx_size, tx_class);
}
#[inline]
unsafe extern "C-unwind" fn set_dc_sign(cul_level: *mut i32, dc_val: i32) {
    if dc_val < 0 {
        *cul_level |= 1 << COEFF_CONTEXT_BITS;
    } else if dc_val > 0 {
        *cul_level += 2 << COEFF_CONTEXT_BITS;
    }
}
static kTxbCtxSigns: [i8; 3] = [0, -1, 1];
static kTxbCtxDcSignContexts: [i8; 65] = [
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    0, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    2,
];
static kTxbCtxSkipContexts: [[u8; 5]; 5] = [
    [1, 2, 2, 2, 3],
    [2, 4, 4, 4, 5],
    [2, 4, 4, 4, 5],
    [2, 4, 4, 4, 5],
    [3, 5, 5, 5, 6],
];
unsafe extern "C-unwind" fn get_txb_ctx_general(
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    plane: i32,
    a: *const ENTROPY_CONTEXT,
    l: *const ENTROPY_CONTEXT,
    txb_ctx: *mut TXB_CTX,
) {
    let txb_w_unit: i32 = tx_size_wide_unit[tx_size as usize];
    let txb_h_unit: i32 = tx_size_high_unit[tx_size as usize];
    let mut dc_sign: i32 = 0;
    let mut k: i32 = 0;
    loop {
        let sign: u32 = (*a.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                320 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"get_txb_ctx_general\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign as usize] as i32;
        k += 1;
        if !(k < txb_w_unit) {
            break;
        }
    }
    k = 0;
    loop {
        let sign_0: u32 = (*l.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign_0 <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                327 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"get_txb_ctx_general\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign_0 as usize] as i32;
        k += 1;
        if !(k < txb_h_unit) {
            break;
        }
    }
    (*txb_ctx).dc_sign_ctx =
        kTxbCtxDcSignContexts[(dc_sign + 2 * MAX_TX_SIZE_UNIT) as usize] as i32;
    if plane == 0 {
        if plane_bsize as i32 == txsize_to_bsize[tx_size as usize] as i32 {
            (*txb_ctx).txb_skip_ctx = 0;
        } else {
            let mut top: i32 = 0;
            let mut left: i32 = 0;
            k = 0;
            loop {
                top |= *a.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_w_unit) {
                    break;
                }
            }
            top &= COEFF_CONTEXT_MASK;
            top = if top < 4 { top } else { 4 };
            k = 0;
            loop {
                left |= *l.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_h_unit) {
                    break;
                }
            }
            left &= COEFF_CONTEXT_MASK;
            left = if left < 4 { left } else { 4 };
            (*txb_ctx).txb_skip_ctx = kTxbCtxSkipContexts[top as usize][left as usize] as i32;
        }
    } else {
        let ctx_base: i32 = get_entropy_context(tx_size, a, l) as i32;
        let ctx_offset: i32 = if num_pels_log2_lookup[plane_bsize as usize] as i32
            > num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize] as i32
        {
            10
        } else {
            7
        };
        (*txb_ctx).txb_skip_ctx = ctx_base + ctx_offset;
    };
}
unsafe extern "C-unwind" fn get_txb_ctx_4x4(
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    a: *const ENTROPY_CONTEXT,
    l: *const ENTROPY_CONTEXT,
    txb_ctx: *mut TXB_CTX,
) {
    let tx_size: TX_SIZE = TX_4X4 as i32 as TX_SIZE;
    let txb_w_unit: i32 = tx_size_wide_unit[tx_size as usize];
    let txb_h_unit: i32 = tx_size_high_unit[tx_size as usize];
    let mut dc_sign: i32 = 0;
    let mut k: i32 = 0;
    loop {
        let sign: u32 = (*a.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                431 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"get_txb_ctx_4x4\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign as usize] as i32;
        k += 1;
        if !(k < txb_w_unit) {
            break;
        }
    }
    k = 0;
    loop {
        let sign_0: u32 = (*l.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign_0 <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                431 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"get_txb_ctx_4x4\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign_0 as usize] as i32;
        k += 1;
        if !(k < txb_h_unit) {
            break;
        }
    }
    (*txb_ctx).dc_sign_ctx =
        kTxbCtxDcSignContexts[(dc_sign + 2 * MAX_TX_SIZE_UNIT) as usize] as i32;
    if plane == 0 {
        if plane_bsize as i32 == txsize_to_bsize[tx_size as usize] as i32 {
            (*txb_ctx).txb_skip_ctx = 0;
        } else {
            let mut top: i32 = 0;
            let mut left: i32 = 0;
            k = 0;
            loop {
                top |= *a.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_w_unit) {
                    break;
                }
            }
            top &= COEFF_CONTEXT_MASK;
            top = if top < 4 { top } else { 4 };
            k = 0;
            loop {
                left |= *l.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_h_unit) {
                    break;
                }
            }
            left &= COEFF_CONTEXT_MASK;
            left = if left < 4 { left } else { 4 };
            (*txb_ctx).txb_skip_ctx = kTxbCtxSkipContexts[top as usize][left as usize] as i32;
        }
    } else {
        let ctx_base: i32 = get_entropy_context(tx_size, a, l) as i32;
        let ctx_offset: i32 = if num_pels_log2_lookup[plane_bsize as usize] as i32
            > num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize] as i32
        {
            10
        } else {
            7
        };
        (*txb_ctx).txb_skip_ctx = ctx_base + ctx_offset;
    };
}
unsafe extern "C-unwind" fn get_txb_ctx_8x8(
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    a: *const ENTROPY_CONTEXT,
    l: *const ENTROPY_CONTEXT,
    txb_ctx: *mut TXB_CTX,
) {
    let tx_size: TX_SIZE = TX_8X8 as i32 as TX_SIZE;
    let txb_w_unit: i32 = tx_size_wide_unit[tx_size as usize];
    let txb_h_unit: i32 = tx_size_high_unit[tx_size as usize];
    let mut dc_sign: i32 = 0;
    let mut k: i32 = 0;
    loop {
        let sign: u32 = (*a.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                432 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"get_txb_ctx_8x8\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign as usize] as i32;
        k += 1;
        if !(k < txb_w_unit) {
            break;
        }
    }
    k = 0;
    loop {
        let sign_0: u32 = (*l.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign_0 <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                432 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"get_txb_ctx_8x8\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign_0 as usize] as i32;
        k += 1;
        if !(k < txb_h_unit) {
            break;
        }
    }
    (*txb_ctx).dc_sign_ctx =
        kTxbCtxDcSignContexts[(dc_sign + 2 * MAX_TX_SIZE_UNIT) as usize] as i32;
    if plane == 0 {
        if plane_bsize as i32 == txsize_to_bsize[tx_size as usize] as i32 {
            (*txb_ctx).txb_skip_ctx = 0;
        } else {
            let mut top: i32 = 0;
            let mut left: i32 = 0;
            k = 0;
            loop {
                top |= *a.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_w_unit) {
                    break;
                }
            }
            top &= COEFF_CONTEXT_MASK;
            top = if top < 4 { top } else { 4 };
            k = 0;
            loop {
                left |= *l.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_h_unit) {
                    break;
                }
            }
            left &= COEFF_CONTEXT_MASK;
            left = if left < 4 { left } else { 4 };
            (*txb_ctx).txb_skip_ctx = kTxbCtxSkipContexts[top as usize][left as usize] as i32;
        }
    } else {
        let ctx_base: i32 = get_entropy_context(tx_size, a, l) as i32;
        let ctx_offset: i32 = if num_pels_log2_lookup[plane_bsize as usize] as i32
            > num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize] as i32
        {
            10
        } else {
            7
        };
        (*txb_ctx).txb_skip_ctx = ctx_base + ctx_offset;
    };
}
unsafe extern "C-unwind" fn get_txb_ctx_16x16(
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    a: *const ENTROPY_CONTEXT,
    l: *const ENTROPY_CONTEXT,
    txb_ctx: *mut TXB_CTX,
) {
    let tx_size: TX_SIZE = TX_16X16 as i32 as TX_SIZE;
    let txb_w_unit: i32 = tx_size_wide_unit[tx_size as usize];
    let txb_h_unit: i32 = tx_size_high_unit[tx_size as usize];
    let mut dc_sign: i32 = 0;
    let mut k: i32 = 0;
    loop {
        let sign: u32 = (*a.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                433 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"get_txb_ctx_16x16\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign as usize] as i32;
        k += 1;
        if !(k < txb_w_unit) {
            break;
        }
    }
    k = 0;
    loop {
        let sign_0: u32 = (*l.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign_0 <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                433 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"get_txb_ctx_16x16\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign_0 as usize] as i32;
        k += 1;
        if !(k < txb_h_unit) {
            break;
        }
    }
    (*txb_ctx).dc_sign_ctx =
        kTxbCtxDcSignContexts[(dc_sign + 2 * MAX_TX_SIZE_UNIT) as usize] as i32;
    if plane == 0 {
        if plane_bsize as i32 == txsize_to_bsize[tx_size as usize] as i32 {
            (*txb_ctx).txb_skip_ctx = 0;
        } else {
            let mut top: i32 = 0;
            let mut left: i32 = 0;
            k = 0;
            loop {
                top |= *a.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_w_unit) {
                    break;
                }
            }
            top &= COEFF_CONTEXT_MASK;
            top = if top < 4 { top } else { 4 };
            k = 0;
            loop {
                left |= *l.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_h_unit) {
                    break;
                }
            }
            left &= COEFF_CONTEXT_MASK;
            left = if left < 4 { left } else { 4 };
            (*txb_ctx).txb_skip_ctx = kTxbCtxSkipContexts[top as usize][left as usize] as i32;
        }
    } else {
        let ctx_base: i32 = get_entropy_context(tx_size, a, l) as i32;
        let ctx_offset: i32 = if num_pels_log2_lookup[plane_bsize as usize] as i32
            > num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize] as i32
        {
            10
        } else {
            7
        };
        (*txb_ctx).txb_skip_ctx = ctx_base + ctx_offset;
    };
}
unsafe extern "C-unwind" fn get_txb_ctx_32x32(
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    a: *const ENTROPY_CONTEXT,
    l: *const ENTROPY_CONTEXT,
    txb_ctx: *mut TXB_CTX,
) {
    let tx_size: TX_SIZE = TX_32X32 as i32 as TX_SIZE;
    let txb_w_unit: i32 = tx_size_wide_unit[tx_size as usize];
    let txb_h_unit: i32 = tx_size_high_unit[tx_size as usize];
    let mut dc_sign: i32 = 0;
    let mut k: i32 = 0;
    loop {
        let sign: u32 = (*a.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                434 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"get_txb_ctx_32x32\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign as usize] as i32;
        k += 1;
        if !(k < txb_w_unit) {
            break;
        }
    }
    k = 0;
    loop {
        let sign_0: u32 = (*l.offset(k as isize) as u8 as i32 >> COEFF_CONTEXT_BITS) as u32;
        if cfg!(debug_assertions) as i32 != 0 && !(sign_0 <= 2 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"sign <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/txb_common.h\0" as *const u8 as *const core::ffi::c_char,
                434 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"get_txb_ctx_32x32\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        dc_sign += kTxbCtxSigns[sign_0 as usize] as i32;
        k += 1;
        if !(k < txb_h_unit) {
            break;
        }
    }
    (*txb_ctx).dc_sign_ctx =
        kTxbCtxDcSignContexts[(dc_sign + 2 * MAX_TX_SIZE_UNIT) as usize] as i32;
    if plane == 0 {
        if plane_bsize as i32 == txsize_to_bsize[tx_size as usize] as i32 {
            (*txb_ctx).txb_skip_ctx = 0;
        } else {
            let mut top: i32 = 0;
            let mut left: i32 = 0;
            k = 0;
            loop {
                top |= *a.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_w_unit) {
                    break;
                }
            }
            top &= COEFF_CONTEXT_MASK;
            top = if top < 4 { top } else { 4 };
            k = 0;
            loop {
                left |= *l.offset(k as isize) as i32;
                k += 1;
                if !(k < txb_h_unit) {
                    break;
                }
            }
            left &= COEFF_CONTEXT_MASK;
            left = if left < 4 { left } else { 4 };
            (*txb_ctx).txb_skip_ctx = kTxbCtxSkipContexts[top as usize][left as usize] as i32;
        }
    } else {
        let ctx_base: i32 = get_entropy_context(tx_size, a, l) as i32;
        let ctx_offset: i32 = if num_pels_log2_lookup[plane_bsize as usize] as i32
            > num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize] as i32
        {
            10
        } else {
            7
        };
        (*txb_ctx).txb_skip_ctx = ctx_base + ctx_offset;
    };
}
#[inline]
unsafe extern "C-unwind" fn get_txb_ctx(
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    plane: i32,
    a: *const ENTROPY_CONTEXT,
    l: *const ENTROPY_CONTEXT,
    txb_ctx: *mut TXB_CTX,
) {
    match tx_size as i32 {
        0 => {
            get_txb_ctx_4x4(plane_bsize, plane, a, l, txb_ctx);
        }
        1 => {
            get_txb_ctx_8x8(plane_bsize, plane, a, l, txb_ctx);
        }
        2 => {
            get_txb_ctx_16x16(plane_bsize, plane, a, l, txb_ctx);
        }
        3 => {
            get_txb_ctx_32x32(plane_bsize, plane, a, l, txb_ctx);
        }
        _ => {
            get_txb_ctx_general(plane_bsize, tx_size, plane, a, l, txb_ctx);
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn aom_read_(r: *mut aom_reader, prob: i32) -> i32 {
    let p: i32 = 0x7fffff - (prob << 15) + prob >> 8;
    let bit: i32 = od_ec_decode_bool_q15(&raw mut (*r).ec, p as u32);
    return bit;
}
#[inline]
unsafe extern "C-unwind" fn aom_read_bit_(r: *mut aom_reader) -> i32 {
    let mut ret: i32 = 0;
    ret = aom_read_(r, 128);
    return ret;
}
#[inline]
unsafe extern "C-unwind" fn aom_read_cdf_(
    r: *mut aom_reader,
    cdf: *const aom_cdf_prob,
    nsymbs: i32,
) -> i32 {
    let mut symb: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && cdf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"cdf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/bitreader.h\0" as *const u8 as *const core::ffi::c_char,
            171 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"aom_read_cdf_\0"))
                .as_ptr(),
        );
    } else {
    };
    symb = od_ec_decode_cdf_q15(&raw mut (*r).ec, cdf as *const u16, nsymbs);
    return symb;
}
#[inline]
unsafe extern "C-unwind" fn aom_read_symbol_(
    r: *mut aom_reader,
    cdf: *mut aom_cdf_prob,
    nsymbs: i32,
) -> i32 {
    let mut ret: i32 = 0;
    ret = aom_read_cdf_(r, cdf, nsymbs);
    if (*r).allow_update_cdf != 0 {
        update_cdf(cdf, ret as i8, nsymbs);
    }
    return ret;
}
unsafe extern "C-unwind" fn read_golomb(xd: *mut MACROBLOCKD, r: *mut aom_reader) -> i32 {
    let mut x: i32 = 1;
    let mut length: i32 = 0;
    let mut i: i32 = 0;
    while i == 0 {
        i = aom_read_bit_(r);
        length += 1;
        if length > 20 {
            aom_internal_error(
                (*xd).error_info as *mut aom_internal_error_info,
                AOM_CODEC_CORRUPT_FRAME,
                b"Invalid length in read_golomb\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    i = 0;
    while i < length - 1 {
        x <<= 1;
        x += aom_read_bit_(r);
        i += 1;
    }
    return x - 1;
}
#[inline]
extern "C-unwind" fn rec_eob_pos(eob_token: i32, extra: i32) -> i32 {
    let mut eob: i32 = av1_eob_group_start[eob_token as usize] as i32;
    if eob > 2 {
        eob += extra;
    }
    return eob;
}
#[inline]
unsafe extern "C-unwind" fn get_dqv(
    dequant: *const i16,
    coeff_idx: i32,
    iqmatrix: *const qm_val_t,
) -> i32 {
    let mut dqv: i32 = *dequant.offset((coeff_idx != 0) as i32 as isize) as i32;
    if !iqmatrix.is_null() {
        dqv = *iqmatrix.offset(coeff_idx as isize) as i32 * dqv + (1 << AOM_QM_BITS - 1)
            >> AOM_QM_BITS;
    }
    return dqv;
}
#[inline]
unsafe extern "C-unwind" fn read_coeffs_reverse_2d(
    r: *mut aom_reader,
    tx_size: TX_SIZE,
    start_si: i32,
    end_si: i32,
    scan: *const i16,
    bhl: i32,
    levels: *mut u8,
    base_cdf: base_cdf_arr,
    br_cdf: br_cdf_arr,
) {
    let mut c: i32 = end_si;
    while c >= start_si {
        let pos: i32 = *scan.offset(c as isize) as i32;
        let coeff_ctx: i32 = get_lower_levels_ctx_2d(levels, pos, bhl, tx_size) as i32;
        let nsymbs: i32 = 4;
        let mut level: i32 = aom_read_symbol_(
            r,
            (*base_cdf.offset(coeff_ctx as isize)).as_mut_ptr(),
            nsymbs,
        );
        if level > NUM_BASE_LEVELS {
            let br_ctx: i32 = get_br_ctx_2d(levels, pos, bhl) as i32;
            let cdf: *mut aom_cdf_prob = (*br_cdf.offset(br_ctx as isize)).as_mut_ptr();
            let mut idx: i32 = 0;
            while idx < COEFF_BASE_RANGE {
                let k: i32 = aom_read_symbol_(r, cdf, 4) as i32;
                level += k;
                if k < BR_CDF_SIZE - 1 {
                    break;
                }
                idx += BR_CDF_SIZE - 1;
            }
        }
        *levels.offset(get_padded_idx(pos, bhl) as isize) = level as u8;
        c -= 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn read_coeffs_reverse(
    r: *mut aom_reader,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
    start_si: i32,
    end_si: i32,
    scan: *const i16,
    bhl: i32,
    levels: *mut u8,
    base_cdf: base_cdf_arr,
    br_cdf: br_cdf_arr,
) {
    let mut c: i32 = end_si;
    while c >= start_si {
        let pos: i32 = *scan.offset(c as isize) as i32;
        let coeff_ctx: i32 = get_lower_levels_ctx(levels, pos, bhl, tx_size, tx_class) as i32;
        let nsymbs: i32 = 4;
        let mut level: i32 = aom_read_symbol_(
            r,
            (*base_cdf.offset(coeff_ctx as isize)).as_mut_ptr(),
            nsymbs,
        );
        if level > NUM_BASE_LEVELS {
            let br_ctx: i32 = get_br_ctx(levels, pos, bhl, tx_class) as i32;
            let cdf: *mut aom_cdf_prob = (*br_cdf.offset(br_ctx as isize)).as_mut_ptr();
            let mut idx: i32 = 0;
            while idx < COEFF_BASE_RANGE {
                let k: i32 = aom_read_symbol_(r, cdf, 4) as i32;
                level += k;
                if k < BR_CDF_SIZE - 1 {
                    break;
                }
                idx += BR_CDF_SIZE - 1;
            }
        }
        *levels.offset(get_padded_idx(pos, bhl) as isize) = level as u8;
        c -= 1;
    }
}
unsafe extern "C-unwind" fn read_coeffs_txb(
    cm: *const AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    r: *mut aom_reader,
    blk_row: i32,
    blk_col: i32,
    plane: i32,
    txb_ctx: *const TXB_CTX,
    tx_size: TX_SIZE,
) -> u8 {
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    let max_value: i32 = (1 << 7 + (*xd).bd) - 1;
    let min_value: i32 = -(1 << 7 + (*xd).bd);
    let txs_ctx: TX_SIZE = get_txsize_entropy_ctx(tx_size) as TX_SIZE;
    let plane_type: PLANE_TYPE = get_plane_type(plane) as PLANE_TYPE;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let dequant: *const i16 = ((*pd).seg_dequant_QTX[(*mbmi).segment_id() as usize]).as_mut_ptr();
    let tcoeffs: *mut tran_low_t = ((*dcb).dqcoeff_block[plane as usize])
        .offset((*dcb).cb_offset[plane as usize] as i32 as isize);
    let shift: i32 = av1_get_tx_scale(tx_size) as i32;
    let bhl: i32 = get_txb_bhl(tx_size) as i32;
    let width: i32 = get_txb_wide(tx_size) as i32;
    let height: i32 = get_txb_high(tx_size) as i32;
    let mut cul_level: i32 = 0;
    let mut dc_val: i32 = 0;
    let mut levels_buf: [u8; 1312] = [0; 1312];
    let levels: *mut u8 = set_levels(levels_buf.as_mut_ptr(), height) as *mut u8;
    let all_zero: i32 = aom_read_symbol_(
        r,
        ((*ec_ctx).txb_skip_cdf[txs_ctx as usize][(*txb_ctx).txb_skip_ctx as usize]).as_mut_ptr(),
        2,
    ) as i32;
    let eob_data: *mut eob_info =
        ((*dcb).eob_data[plane as usize]).offset((*dcb).txb_offset[plane as usize] as i32 as isize);
    let eob: *mut u16 = &raw mut (*eob_data).eob;
    let max_scan_line: *mut u16 = &raw mut (*eob_data).max_scan_line;
    *max_scan_line = 0 as u16;
    *eob = 0 as u16;
    if all_zero != 0 {
        *max_scan_line = 0 as u16;
        if plane == 0 {
            *((*xd).tx_type_map).offset((blk_row * (*xd).tx_type_map_stride + blk_col) as isize) =
                DCT_DCT as i32 as u8;
        }
        return 0 as u8;
    }
    if plane == AOM_PLANE_Y {
        av1_read_tx_type(cm, xd, blk_row, blk_col, tx_size, r);
    }
    let tx_type: TX_TYPE = av1_get_tx_type(
        xd,
        plane_type,
        blk_row,
        blk_col,
        tx_size,
        (*cm).features.reduced_tx_set_used as i32,
    ) as TX_TYPE;
    let tx_class: TX_CLASS = tx_type_to_class[tx_type as usize];
    let iqmatrix: *const qm_val_t =
        av1_get_iqmatrix(&(*cm).quant_params, xd, plane, tx_size, tx_type);
    let scan_order: *const SCAN_ORDER = get_scan(tx_size, tx_type) as *const SCAN_ORDER;
    let scan: *const i16 = (*scan_order).scan;
    let mut eob_extra: i32 = 0;
    let mut eob_pt: i32 = 1;
    let eob_multi_size: i32 = txsize_log2_minus4[tx_size as usize] as i32;
    let eob_multi_ctx: i32 = if tx_class as i32 == TX_CLASS_2D as i32 {
        0
    } else {
        1
    };
    match eob_multi_size {
        0 => {
            eob_pt = aom_read_symbol_(
                r,
                ((*ec_ctx).eob_flag_cdf16[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                5,
            ) + 1;
        }
        1 => {
            eob_pt = aom_read_symbol_(
                r,
                ((*ec_ctx).eob_flag_cdf32[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                6,
            ) + 1;
        }
        2 => {
            eob_pt = aom_read_symbol_(
                r,
                ((*ec_ctx).eob_flag_cdf64[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                7,
            ) + 1;
        }
        3 => {
            eob_pt = aom_read_symbol_(
                r,
                ((*ec_ctx).eob_flag_cdf128[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                8,
            ) + 1;
        }
        4 => {
            eob_pt = aom_read_symbol_(
                r,
                ((*ec_ctx).eob_flag_cdf256[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                9,
            ) + 1;
        }
        5 => {
            eob_pt = aom_read_symbol_(
                r,
                ((*ec_ctx).eob_flag_cdf512[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                10,
            ) + 1;
        }
        6 | _ => {
            eob_pt = aom_read_symbol_(
                r,
                ((*ec_ctx).eob_flag_cdf1024[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                11,
            ) + 1;
        }
    }
    let eob_offset_bits: i32 = av1_eob_offset_bits[eob_pt as usize] as i32;
    if eob_offset_bits > 0 {
        let eob_ctx: i32 = eob_pt - 3;
        let mut bit: i32 = aom_read_symbol_(
            r,
            ((*ec_ctx).eob_extra_cdf[txs_ctx as usize][plane_type as usize][eob_ctx as usize])
                .as_mut_ptr(),
            2,
        );
        if bit != 0 {
            eob_extra += 1 << eob_offset_bits - 1;
        }
        let mut i: i32 = 1;
        while i < eob_offset_bits {
            bit = aom_read_bit_(r);
            if bit != 0 {
                eob_extra += 1 << eob_offset_bits - 1 - i;
            }
            i += 1;
        }
    }
    *eob = rec_eob_pos(eob_pt, eob_extra) as u16;
    if *eob as i32 > 1 {
        memset(
            levels_buf.as_mut_ptr() as *mut core::ffi::c_void,
            0,
            (::core::mem::size_of::<u8>() as usize)
                .wrapping_mul(((height + TX_PAD_HOR) * (width + TX_PAD_VER) + TX_PAD_END) as usize),
        );
    }
    let c: i32 = *eob as i32 - 1;
    let pos: i32 = *scan.offset(c as isize) as i32;
    let coeff_ctx: i32 = get_lower_levels_ctx_eob(bhl, width, c) as i32;
    let nsymbs: i32 = 3;
    let mut cdf: *mut aom_cdf_prob = ((*ec_ctx).coeff_base_eob_cdf[txs_ctx as usize]
        [plane_type as usize][coeff_ctx as usize])
        .as_mut_ptr();
    let mut level: i32 = aom_read_symbol_(r, cdf, nsymbs) + 1;
    if level > NUM_BASE_LEVELS {
        let br_ctx: i32 = get_br_ctx_eob(pos, bhl, tx_class) as i32;
        cdf = ((*ec_ctx).coeff_br_cdf[(if (txs_ctx as i32) < TX_32X32 as i32 {
            txs_ctx as i32
        } else {
            TX_32X32 as i32
        }) as usize][plane_type as usize][br_ctx as usize])
            .as_mut_ptr();
        let mut idx: i32 = 0;
        while idx < COEFF_BASE_RANGE {
            let k: i32 = aom_read_symbol_(r, cdf, 4) as i32;
            level += k;
            if k < BR_CDF_SIZE - 1 {
                break;
            }
            idx += BR_CDF_SIZE - 1;
        }
    }
    *levels.offset(get_padded_idx(pos, bhl) as isize) = level as u8;
    if *eob as i32 > 1 {
        let base_cdf: base_cdf_arr = ((*ec_ctx).coeff_base_cdf[txs_ctx as usize]
            [plane_type as usize])
            .as_mut_ptr() as base_cdf_arr;
        let br_cdf: br_cdf_arr = ((*ec_ctx).coeff_br_cdf[(if (txs_ctx as i32) < TX_32X32 as i32 {
            txs_ctx as i32
        } else {
            TX_32X32 as i32
        }) as usize][plane_type as usize])
            .as_mut_ptr() as br_cdf_arr;
        if tx_class as i32 == TX_CLASS_2D as i32 {
            read_coeffs_reverse_2d(
                r,
                tx_size,
                1,
                *eob as i32 - 1 - 1,
                scan,
                bhl,
                levels,
                base_cdf,
                br_cdf,
            );
            read_coeffs_reverse(
                r, tx_size, tx_class, 0, 0, scan, bhl, levels, base_cdf, br_cdf,
            );
        } else {
            read_coeffs_reverse(
                r,
                tx_size,
                tx_class,
                0,
                *eob as i32 - 1 - 1,
                scan,
                bhl,
                levels,
                base_cdf,
                br_cdf,
            );
        }
    }
    let mut c_0: i32 = 0;
    while c_0 < *eob as i32 {
        let pos_0: i32 = *scan.offset(c_0 as isize) as i32;
        let mut sign: u8 = 0;
        let mut level_0: tran_low_t =
            *levels.offset(get_padded_idx(pos_0, bhl) as isize) as tran_low_t;
        if level_0 != 0 {
            *max_scan_line = (if *max_scan_line as i32 > pos_0 {
                *max_scan_line as i32
            } else {
                pos_0
            }) as u16;
            if c_0 == 0 {
                let dc_sign_ctx: i32 = (*txb_ctx).dc_sign_ctx;
                sign = aom_read_symbol_(
                    r,
                    ((*ec_ctx).dc_sign_cdf[plane_type as usize][dc_sign_ctx as usize]).as_mut_ptr(),
                    2,
                ) as u8;
            } else {
                sign = aom_read_bit_(r) as u8;
            }
            if level_0 >= MAX_BASE_BR_RANGE as tran_low_t {
                level_0 = (level_0 as i32 + read_golomb(xd, r)) as tran_low_t;
            }
            if c_0 == 0 {
                dc_val = (if sign as i32 != 0 { -level_0 } else { level_0 }) as i32;
            }
            level_0 = (level_0 as i32 & 0xfffff) as tran_low_t;
            cul_level += level_0 as i32;
            let mut dq_coeff: tran_low_t = 0;
            dq_coeff = (level_0 as i64
                * get_dqv(dequant, *scan.offset(c_0 as isize) as i32, iqmatrix) as i64
                & 0xffffff as i64) as tran_low_t;
            dq_coeff = dq_coeff >> shift;
            if sign != 0 {
                dq_coeff = -dq_coeff;
            }
            *tcoeffs.offset(pos_0 as isize) =
                clamp(dq_coeff as i32, min_value as i32, max_value as i32) as tran_low_t;
        }
        c_0 += 1;
    }
    cul_level = if ((1 << 3) - 1) < cul_level {
        (1 << 3) - 1
    } else {
        cul_level
    };
    set_dc_sign(&raw mut cul_level, dc_val);
    return cul_level as u8;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_read_coeffs_txb")]
pub unsafe extern "C-unwind" fn av1_read_coeffs_txb(
    cm: *const AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    r: *mut aom_reader,
    plane: i32,
    row: i32,
    col: i32,
    tx_size: TX_SIZE,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodetxb.c\0" as *const u8 as *const core::ffi::c_char,
            336 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"av1_read_coeffs_txb\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let plane_bsize: BLOCK_SIZE =
        get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
    let mut txb_ctx: TXB_CTX = txb_ctx {
        txb_skip_ctx: 0,
        dc_sign_ctx: 0,
    };
    get_txb_ctx(
        plane_bsize,
        tx_size,
        plane,
        ((*pd).above_entropy_context).offset(col as isize),
        ((*pd).left_entropy_context).offset(row as isize),
        &raw mut txb_ctx,
    );
    if cfg!(debug_assertions) as i32 != 0 && (*(*dcb).xd.error_info).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"dcb->xd.error_info->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodetxb.c\0" as *const u8 as *const core::ffi::c_char,
            344 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"av1_read_coeffs_txb\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let cul_level: u8 =
        read_coeffs_txb(cm, dcb, r, row, col, plane, &raw mut txb_ctx, tx_size) as u8;
    av1_set_entropy_contexts(
        xd,
        pd,
        plane,
        plane_bsize,
        tx_size,
        cul_level as i32,
        col,
        row,
    );
    if is_inter_block(mbmi) != 0 {
        let plane_type: PLANE_TYPE = get_plane_type(plane) as PLANE_TYPE;
        let tx_type: TX_TYPE = av1_get_tx_type(
            xd,
            plane_type,
            row,
            col,
            tx_size,
            (*cm).features.reduced_tx_set_used as i32,
        ) as TX_TYPE;
        if plane == 0 {
            let txw: i32 = tx_size_wide_unit[tx_size as usize];
            let txh: i32 = tx_size_high_unit[tx_size as usize];
            if txw == tx_size_wide_unit[TX_64X64 as i32 as usize]
                || txh == tx_size_high_unit[TX_64X64 as i32 as usize]
            {
                let tx_unit: i32 = tx_size_wide_unit[TX_16X16 as i32 as usize];
                let stride: i32 = (*xd).tx_type_map_stride;
                let mut idy: i32 = 0;
                while idy < txh {
                    let mut idx: i32 = 0;
                    while idx < txw {
                        *((*xd).tx_type_map).offset(((row + idy) * stride + col + idx) as isize) =
                            tx_type as u8;
                        idx += tx_unit;
                    }
                    idy += tx_unit;
                }
            }
        }
    }
}

#[cfg(feature = "port-test-bridges")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_port_aom_inline_get_default_scan"
)]
pub unsafe extern "C-unwind" fn port_aom_inline_get_default_scan(
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
) -> *const SCAN_ORDER {
    get_default_scan(tx_size, tx_type)
}
