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

// Ported from upstream/aom/av1/encoder/encodetxb.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::entenc::{od_ec_encode_bool_q15, od_ec_encode_cdf_q15};
use crate::aom_mem::aom_mem::{aom_free, aom_malloc, aom_memalign};
use crate::av1::common::av1_rtcd::{av1_get_nz_map_contexts, av1_txb_init_levels};
use crate::av1::common::blockd::{av1_reset_entropy_context, av1_set_entropy_contexts};
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::scan::av1_scan_orders;
use crate::av1::common::txb_common::{
    av1_eob_group_start, av1_eob_offset_bits, av1_nz_map_ctx_offset,
};
use crate::av1::encoder::bitstream::av1_write_tx_type;
use crate::av1::encoder::encodemb::av1_foreach_transformed_block_in_plane;
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::{abs, memcpy, memset};

pub const INT8_MAX: i32 = 127;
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
static tx_size_wide: [i32; 19] = [
    4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64,
];
static tx_size_high: [i32; 19] = [
    4, 8, 16, 32, 64, 8, 4, 16, 8, 32, 16, 64, 32, 16, 4, 32, 8, 64, 16,
];
static tx_size_wide_unit: [i32; 19] = [1, 2, 4, 8, 16, 1, 2, 2, 4, 4, 8, 8, 16, 1, 4, 2, 8, 4, 16];
static tx_size_high_unit: [i32; 19] = [1, 2, 4, 8, 16, 2, 1, 4, 2, 8, 4, 16, 8, 4, 1, 8, 2, 16, 4];
static tx_size_high_log2: [i32; 19] = [2, 3, 4, 5, 6, 3, 2, 4, 3, 5, 4, 6, 5, 4, 2, 5, 3, 6, 4];
static tx_size_2d: [i32; 20] = [
    16, 64, 256, 1024, 4096, 32, 32, 128, 128, 512, 512, 2048, 2048, 64, 64, 256, 256, 1024, 1024,
    0,
];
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
unsafe extern "C-unwind" fn segfeature_active(
    seg: *const segmentation,
    segment_id: u8,
    feature_id: SEG_LVL_FEATURES,
) -> i32 {
    return ((*seg).enabled as i32 != 0
        && (*seg).feature_mask[segment_id as usize] & (1 << feature_id as i32) as u32 != 0)
        as i32;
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
static av1_ext_tx_ind: [[i32; 16]; 6] = [
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 3, 4, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 5, 6, 4, 0, 0, 0, 0, 0, 0, 2, 3, 0, 0, 0, 0],
    [3, 4, 5, 8, 6, 7, 9, 10, 11, 0, 1, 2, 0, 0, 0, 0],
    [7, 8, 9, 12, 10, 11, 13, 14, 15, 0, 1, 2, 3, 4, 5, 6],
];
static fimode_to_intradir: [PREDICTION_MODE; 5] = [
    DC_PRED as i32 as PREDICTION_MODE,
    V_PRED as i32 as PREDICTION_MODE,
    H_PRED as i32 as PREDICTION_MODE,
    D157_PRED as i32 as PREDICTION_MODE,
    DC_PRED as i32 as PREDICTION_MODE,
];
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
static av1_num_ext_tx_set: [i32; 6] = [1, 2, 5, 7, 12, 16];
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
static ext_tx_set_index: [[i32; 6]; 2] = [[0, -1, 2, 1, -1, -1], [0, 3, -1, -1, 2, 1]];
#[inline]
extern "C-unwind" fn get_ext_tx_set(tx_size: TX_SIZE, is_inter: i32, use_reduced_set: i32) -> i32 {
    let set_type: TxSetType =
        av1_get_ext_tx_set_type(tx_size, is_inter, use_reduced_set) as TxSetType;
    return ext_tx_set_index[is_inter as usize][set_type as usize];
}
#[inline]
extern "C-unwind" fn get_ext_tx_types(
    tx_size: TX_SIZE,
    is_inter: i32,
    use_reduced_set: i32,
) -> i32 {
    let set_type: i32 = av1_get_ext_tx_set_type(tx_size, is_inter, use_reduced_set) as i32;
    return av1_num_ext_tx_set[set_type as usize];
}
#[inline]
unsafe extern "C-unwind" fn get_default_tx_type(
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
extern "C-unwind" fn get_plane_type(plane: i32) -> PLANE_TYPE {
    return (if plane == 0 {
        PLANE_TYPE_Y as i32
    } else {
        PLANE_TYPE_UV as i32
    }) as PLANE_TYPE;
}
#[inline]
extern "C-unwind" fn av1_get_max_eob(tx_size: TX_SIZE) -> i32 {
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
unsafe extern "C-unwind" fn aom_write(w: *mut aom_writer, bit: i32, probability: i32) {
    let p: i32 = 0x7fffff - (probability << 15) + probability >> 8;
    od_ec_encode_bool_q15(&raw mut (*w).ec, bit, p as u32);
}
#[inline]
unsafe extern "C-unwind" fn aom_write_bit(w: *mut aom_writer, bit: i32) {
    aom_write(w, bit, 128);
}
#[inline]
unsafe extern "C-unwind" fn aom_write_cdf(
    w: *mut aom_writer,
    symb: i32,
    cdf: *const aom_cdf_prob,
    nsymbs: i32,
) {
    od_ec_encode_cdf_q15(&raw mut (*w).ec, symb, cdf as *const u16, nsymbs);
}
#[inline]
unsafe extern "C-unwind" fn aom_write_symbol(
    w: *mut aom_writer,
    symb: i32,
    cdf: *mut aom_cdf_prob,
    nsymbs: i32,
) {
    aom_write_cdf(w, symb, cdf, nsymbs);
    if (*w).allow_update_cdf != 0 {
        update_cdf(cdf, symb as i8, nsymbs);
    }
}
#[inline]
unsafe extern "C-unwind" fn av1_get_tx_eob(
    seg: *const segmentation,
    segment_id: i32,
    tx_size: TX_SIZE,
) -> i32 {
    let eob_max: i32 = av1_get_max_eob(tx_size) as i32;
    return if segfeature_active(
        seg,
        segment_id as u8,
        SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
    ) != 0
    {
        0
    } else {
        eob_max
    };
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
#[inline]
extern "C-unwind" fn size_in_mi(size: i32) -> i32 {
    let aligned_size: i32 = size + ((1 << 3) - 1) & !((1 << 3) - 1);
    return aligned_size >> MI_SIZE_LOG2;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_alloc_txb_buf")]
pub unsafe extern "C-unwind" fn av1_alloc_txb_buf(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let coeff_buf_pool: *mut CoeffBufferPool = &raw mut (*cpi).coeff_buffer_pool;
    let mut mi_rows: i32 = (*cm).mi_params.mi_rows;
    let mut mi_cols: i32 = (*cm).mi_params.mi_cols;
    if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_width != 0 {
        mi_cols = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_width);
    }
    if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_height != 0 {
        mi_rows = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_height);
    }
    let num_sb_rows: i32 =
        mi_rows + (1 << (*(*cm).seq_params).mib_size_log2) - 1 >> (*(*cm).seq_params).mib_size_log2;
    let num_sb_cols: i32 =
        mi_cols + (1 << (*(*cm).seq_params).mib_size_log2) - 1 >> (*(*cm).seq_params).mib_size_log2;
    let size: i32 = num_sb_rows * num_sb_cols;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let subsampling_x: i32 = (*(*cm).seq_params).subsampling_x;
    let subsampling_y: i32 = (*(*cm).seq_params).subsampling_y;
    let luma_max_sb_square: i32 =
        1 << num_pels_log2_lookup[(*(*cm).seq_params).sb_size as usize] as i32;
    let chroma_max_sb_square: i32 = luma_max_sb_square >> subsampling_x + subsampling_y;
    let total_max_sb_square: i32 = luma_max_sb_square + (num_planes - 1) * chroma_max_sb_square;
    if size as usize > (usize::MAX as usize).wrapping_div(total_max_sb_square as usize) {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            b"A multiplication would overflow size_t\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    let num_tcoeffs: usize = (size as usize).wrapping_mul(total_max_sb_square as usize);
    let txb_unit_size: i32 = TX_SIZE_W_MIN * TX_SIZE_H_MIN;
    av1_free_txb_buf(cpi);
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
            64 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_alloc_txb_buf\0"))
                .as_ptr(),
        );
    } else {
    };
    (*cpi).coeff_buffer_base = aom_malloc(
        (::core::mem::size_of::<CB_COEFF_BUFFER>() as usize).wrapping_mul(size as usize),
    ) as *mut CB_COEFF_BUFFER;
    if ((*cpi).coeff_buffer_base).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cpi->coeff_buffer_base at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
                64,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cpi->coeff_buffer_base\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    if ::core::mem::size_of::<tran_low_t>() as usize
        > (usize::MAX as usize).wrapping_div(num_tcoeffs)
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            b"A multiplication would overflow size_t\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
            71 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_alloc_txb_buf\0"))
                .as_ptr(),
        );
    } else {
    };
    (*coeff_buf_pool).tcoeff = aom_memalign(
        32 as usize,
        (::core::mem::size_of::<tran_low_t>() as usize).wrapping_mul(num_tcoeffs),
    ) as *mut tran_low_t;
    if ((*coeff_buf_pool).tcoeff).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate coeff_buf_pool->tcoeff at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
                71,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate coeff_buf_pool->tcoeff\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    if ::core::mem::size_of::<u16>() as usize > (usize::MAX as usize).wrapping_div(num_tcoeffs) {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            b"A multiplication would overflow size_t\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
            78 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_alloc_txb_buf\0"))
                .as_ptr(),
        );
    } else {
    };
    (*coeff_buf_pool).eobs = aom_malloc(
        (::core::mem::size_of::<u16>() as usize)
            .wrapping_mul(num_tcoeffs)
            .wrapping_div(txb_unit_size as usize),
    ) as *mut u16;
    if ((*coeff_buf_pool).eobs).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate coeff_buf_pool->eobs at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
                78,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate coeff_buf_pool->eobs\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    if ::core::mem::size_of::<u8>() as usize > (usize::MAX as usize).wrapping_div(num_tcoeffs) {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_ERROR,
            b"A multiplication would overflow size_t\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
            85 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_alloc_txb_buf\0"))
                .as_ptr(),
        );
    } else {
    };
    (*coeff_buf_pool).entropy_ctx = aom_malloc(
        (::core::mem::size_of::<u8>() as usize)
            .wrapping_mul(num_tcoeffs)
            .wrapping_div(txb_unit_size as usize),
    ) as *mut u8;
    if ((*coeff_buf_pool).entropy_ctx).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate coeff_buf_pool->entropy_ctx at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
                85,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate coeff_buf_pool->entropy_ctx\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    let mut tcoeff_ptr: *mut tran_low_t = (*coeff_buf_pool).tcoeff;
    let mut eob_ptr: *mut u16 = (*coeff_buf_pool).eobs;
    let mut entropy_ctx_ptr: *mut u8 = (*coeff_buf_pool).entropy_ctx;
    let mut i: i32 = 0;
    while i < size {
        let mut plane: i32 = 0;
        while plane < num_planes {
            let max_sb_square: i32 = if plane == AOM_PLANE_Y {
                luma_max_sb_square
            } else {
                chroma_max_sb_square
            };
            let fresh5 =
                &raw mut (*((*cpi).coeff_buffer_base).offset(i as isize)).tcoeff[plane as usize];
            *fresh5 = tcoeff_ptr;
            let fresh6 =
                &raw mut (*((*cpi).coeff_buffer_base).offset(i as isize)).eobs[plane as usize];
            *fresh6 = eob_ptr;
            let fresh7 = &raw mut (*((*cpi).coeff_buffer_base).offset(i as isize)).entropy_ctx
                [plane as usize];
            *fresh7 = entropy_ctx_ptr;
            tcoeff_ptr = tcoeff_ptr.offset(max_sb_square as isize);
            eob_ptr = eob_ptr.offset((max_sb_square / txb_unit_size) as isize);
            entropy_ctx_ptr = entropy_ctx_ptr.offset((max_sb_square / txb_unit_size) as isize);
            plane += 1;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_free_txb_buf")]
pub unsafe extern "C-unwind" fn av1_free_txb_buf(cpi: *mut AV1_COMP) {
    let coeff_buf_pool: *mut CoeffBufferPool = &raw mut (*cpi).coeff_buffer_pool;
    aom_free((*cpi).coeff_buffer_base as *mut core::ffi::c_void);
    (*cpi).coeff_buffer_base = 0 as *mut CB_COEFF_BUFFER;
    aom_free((*coeff_buf_pool).tcoeff as *mut core::ffi::c_void);
    (*coeff_buf_pool).tcoeff = 0 as *mut tran_low_t;
    aom_free((*coeff_buf_pool).eobs as *mut core::ffi::c_void);
    (*coeff_buf_pool).eobs = 0 as *mut u16;
    aom_free((*coeff_buf_pool).entropy_ctx as *mut core::ffi::c_void);
    (*coeff_buf_pool).entropy_ctx = 0 as *mut u8;
}
unsafe extern "C-unwind" fn write_golomb(w: *mut aom_writer, level: i32) {
    let x: i32 = level + 1;
    let mut i: i32 = x;
    let mut length: i32 = 0;
    while i != 0 {
        i >>= 1;
        length += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(length > 0) {
        crate::platform::ferrisma_assert_fail(
            b"length > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
            125 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"write_golomb\0"))
                .as_ptr(),
        );
    } else {
    };
    i = 0;
    while i < length - 1 {
        aom_write_bit(w, 0);
        i += 1;
    }
    i = length - 1;
    while i >= 0 {
        aom_write_bit(w, x >> i & 0x1);
        i -= 1;
    }
}
static eob_to_pos_small: [i8; 33] = [
    0, 1, 2, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 5, 5, 5, 5, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6,
    6,
];
static eob_to_pos_large: [i8; 17] = [6, 7, 8, 8, 9, 9, 9, 9, 10, 10, 10, 10, 10, 10, 10, 10, 11];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_eob_pos_token")]
pub unsafe extern "C-unwind" fn av1_get_eob_pos_token(eob: i32, extra: *mut i32) -> i32 {
    let mut t: i32 = 0;
    if eob < 33 {
        t = eob_to_pos_small[eob as usize] as i32;
    } else {
        let e: i32 = if (eob - 1 >> 5) < 16 {
            eob - 1 >> 5
        } else {
            16
        };
        t = eob_to_pos_large[e as usize] as i32;
    }
    *extra = eob - av1_eob_group_start[t as usize] as i32;
    return t;
}
unsafe extern "C-unwind" fn update_eob_context(
    eob: i32,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
    plane: PLANE_TYPE,
    ec_ctx: *mut FRAME_CONTEXT,
    allow_update_cdf: u8,
) {
    let mut eob_extra: i32 = 0;
    let eob_pt: i32 = av1_get_eob_pos_token(eob, &raw mut eob_extra) as i32;
    let txs_ctx: TX_SIZE = get_txsize_entropy_ctx(tx_size);
    let eob_multi_size: i32 = txsize_log2_minus4[tx_size as usize] as i32;
    let eob_multi_ctx: i32 = if tx_class as i32 == TX_CLASS_2D as i32 {
        0
    } else {
        1
    };
    match eob_multi_size {
        0 => {
            if allow_update_cdf != 0 {
                update_cdf(
                    ((*ec_ctx).eob_flag_cdf16[plane as usize][eob_multi_ctx as usize]).as_mut_ptr(),
                    (eob_pt - 1) as i8,
                    5,
                );
            }
        }
        1 => {
            if allow_update_cdf != 0 {
                update_cdf(
                    ((*ec_ctx).eob_flag_cdf32[plane as usize][eob_multi_ctx as usize]).as_mut_ptr(),
                    (eob_pt - 1) as i8,
                    6,
                );
            }
        }
        2 => {
            if allow_update_cdf != 0 {
                update_cdf(
                    ((*ec_ctx).eob_flag_cdf64[plane as usize][eob_multi_ctx as usize]).as_mut_ptr(),
                    (eob_pt - 1) as i8,
                    7,
                );
            }
        }
        3 => {
            if allow_update_cdf != 0 {
                update_cdf(
                    ((*ec_ctx).eob_flag_cdf128[plane as usize][eob_multi_ctx as usize])
                        .as_mut_ptr(),
                    (eob_pt - 1) as i8,
                    8,
                );
            }
        }
        4 => {
            if allow_update_cdf != 0 {
                update_cdf(
                    ((*ec_ctx).eob_flag_cdf256[plane as usize][eob_multi_ctx as usize])
                        .as_mut_ptr(),
                    (eob_pt - 1) as i8,
                    9,
                );
            }
        }
        5 => {
            if allow_update_cdf != 0 {
                update_cdf(
                    ((*ec_ctx).eob_flag_cdf512[plane as usize][eob_multi_ctx as usize])
                        .as_mut_ptr(),
                    (eob_pt - 1) as i8,
                    10,
                );
            }
        }
        6 | _ => {
            if allow_update_cdf != 0 {
                update_cdf(
                    ((*ec_ctx).eob_flag_cdf1024[plane as usize][eob_multi_ctx as usize])
                        .as_mut_ptr(),
                    (eob_pt - 1) as i8,
                    11,
                );
            }
        }
    }
    if av1_eob_offset_bits[eob_pt as usize] as i32 > 0 {
        let eob_ctx: i32 = eob_pt - 3;
        let eob_shift: i32 = av1_eob_offset_bits[eob_pt as usize] as i32 - 1;
        let bit: i32 = if eob_extra & 1 << eob_shift != 0 {
            1
        } else {
            0
        };
        if allow_update_cdf != 0 {
            update_cdf(
                ((*ec_ctx).eob_extra_cdf[txs_ctx as usize][plane as usize][eob_ctx as usize])
                    .as_mut_ptr(),
                bit as i8,
                2,
            );
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn get_nz_map_ctx(
    levels: *const u8,
    coeff_idx: i32,
    bhl: i32,
    width: i32,
    scan_idx: i32,
    is_eob: i32,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
) -> i32 {
    if is_eob != 0 {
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
    let stats: i32 = get_nz_mag(
        levels.offset(get_padded_idx(coeff_idx, bhl) as isize),
        bhl,
        tx_class,
    ) as i32;
    return get_nz_map_ctx_from_stats(stats, coeff_idx, bhl, tx_size, tx_class);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_txb_init_levels_c")]
pub unsafe extern "C-unwind" fn av1_txb_init_levels_c(
    coeff: *const tran_low_t,
    width: i32,
    height: i32,
    levels: *mut u8,
) {
    let stride: i32 = height + TX_PAD_HOR;
    let mut ls: *mut u8 = levels;
    memset(
        levels.offset((stride * width) as isize) as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<u8>() as usize)
            .wrapping_mul((TX_PAD_BOTTOM * stride + TX_PAD_END) as usize),
    );
    let mut i: i32 = 0;
    while i < width {
        let mut j: i32 = 0;
        while j < height {
            let fresh3 = ls;
            ls = ls.offset(1);
            *fresh3 = clamp(abs(*coeff.offset((i * height + j) as isize)), 0, INT8_MAX) as u8;
            j += 1;
        }
        let mut j_0: i32 = 0;
        while j_0 < TX_PAD_HOR {
            let fresh4 = ls;
            ls = ls.offset(1);
            *fresh4 = 0 as u8;
            j_0 += 1;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_nz_map_contexts_c"
)]
pub unsafe extern "C-unwind" fn av1_get_nz_map_contexts_c(
    levels: *const u8,
    scan: *const i16,
    eob: i32,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
    coeff_contexts: *mut i8,
) {
    let bhl: i32 = get_txb_bhl(tx_size) as i32;
    let width: i32 = get_txb_wide(tx_size) as i32;
    let mut i: i32 = 0;
    while i < eob {
        let pos: i32 = *scan.offset(i as isize) as i32;
        *coeff_contexts.offset(pos as isize) = get_nz_map_ctx(
            levels,
            pos,
            bhl,
            width,
            i,
            (i == eob - 1) as i32,
            tx_size,
            tx_class,
        ) as i8;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_write_coeffs_txb")]
pub unsafe extern "C-unwind" fn av1_write_coeffs_txb(
    cm: *const AV1_COMMON,
    x: *mut MACROBLOCK,
    w: *mut aom_writer,
    blk_row: i32,
    blk_col: i32,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let cb_coef_buff: *const CB_COEFF_BUFFER = (*x).cb_coef_buff;
    let plane_type: PLANE_TYPE = get_plane_type(plane) as PLANE_TYPE;
    let txb_offset: i32 = (*(*x).mbmi_ext_frame).cb_offset[plane_type as usize] as i32
        / (TX_SIZE_W_MIN * TX_SIZE_H_MIN);
    let eob_txb: *const u16 = ((*cb_coef_buff).eobs[plane as usize]).offset(txb_offset as isize);
    let eob: u16 = *eob_txb.offset(block as isize);
    let entropy_ctx: *const u8 =
        ((*cb_coef_buff).entropy_ctx[plane as usize]).offset(txb_offset as isize);
    let txb_skip_ctx: i32 = *entropy_ctx.offset(block as isize) as i32 & TXB_SKIP_CTX_MASK;
    let txs_ctx: TX_SIZE = get_txsize_entropy_ctx(tx_size) as TX_SIZE;
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    aom_write_symbol(
        w,
        (eob as i32 == 0) as i32,
        ((*ec_ctx).txb_skip_cdf[txs_ctx as usize][txb_skip_ctx as usize]).as_mut_ptr(),
        2,
    );
    if eob as i32 == 0 {
        return;
    }
    let tx_type: TX_TYPE = av1_get_tx_type(
        xd,
        plane_type,
        blk_row,
        blk_col,
        tx_size,
        (*cm).features.reduced_tx_set_used as i32,
    ) as TX_TYPE;
    if plane == 0 {
        av1_write_tx_type(cm, xd, tx_type, tx_size, w);
    }
    let mut eob_extra: i32 = 0;
    let eob_pt: i32 = av1_get_eob_pos_token(eob as i32, &raw mut eob_extra) as i32;
    let eob_multi_size: i32 = txsize_log2_minus4[tx_size as usize] as i32;
    let tx_class: TX_CLASS = tx_type_to_class[tx_type as usize];
    let eob_multi_ctx: i32 = if tx_class as i32 == TX_CLASS_2D as i32 {
        0
    } else {
        1
    };
    match eob_multi_size {
        0 => {
            aom_write_symbol(
                w,
                eob_pt - 1,
                ((*ec_ctx).eob_flag_cdf16[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                5,
            );
        }
        1 => {
            aom_write_symbol(
                w,
                eob_pt - 1,
                ((*ec_ctx).eob_flag_cdf32[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                6,
            );
        }
        2 => {
            aom_write_symbol(
                w,
                eob_pt - 1,
                ((*ec_ctx).eob_flag_cdf64[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                7,
            );
        }
        3 => {
            aom_write_symbol(
                w,
                eob_pt - 1,
                ((*ec_ctx).eob_flag_cdf128[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                8,
            );
        }
        4 => {
            aom_write_symbol(
                w,
                eob_pt - 1,
                ((*ec_ctx).eob_flag_cdf256[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                9,
            );
        }
        5 => {
            aom_write_symbol(
                w,
                eob_pt - 1,
                ((*ec_ctx).eob_flag_cdf512[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                10,
            );
        }
        _ => {
            aom_write_symbol(
                w,
                eob_pt - 1,
                ((*ec_ctx).eob_flag_cdf1024[plane_type as usize][eob_multi_ctx as usize])
                    .as_mut_ptr(),
                11,
            );
        }
    }
    let eob_offset_bits: i32 = av1_eob_offset_bits[eob_pt as usize] as i32;
    if eob_offset_bits > 0 {
        let eob_ctx: i32 = eob_pt - 3;
        let mut eob_shift: i32 = eob_offset_bits - 1;
        let mut bit: i32 = if eob_extra & 1 << eob_shift != 0 {
            1
        } else {
            0
        };
        aom_write_symbol(
            w,
            bit,
            ((*ec_ctx).eob_extra_cdf[txs_ctx as usize][plane_type as usize][eob_ctx as usize])
                .as_mut_ptr(),
            2,
        );
        let mut i: i32 = 1;
        while i < eob_offset_bits {
            eob_shift = eob_offset_bits - 1 - i;
            bit = if eob_extra & 1 << eob_shift != 0 {
                1
            } else {
                0
            };
            aom_write_bit(w, bit);
            i += 1;
        }
    }
    let width: i32 = get_txb_wide(tx_size) as i32;
    let height: i32 = get_txb_high(tx_size) as i32;
    let mut levels_buf = core::mem::MaybeUninit::<[u8; 1312]>::uninit();
    let levels: *mut u8 = set_levels(levels_buf.as_mut_ptr() as *mut u8, height) as *mut u8;
    let tcoeff_txb: *const tran_low_t = ((*cb_coef_buff).tcoeff[plane as usize])
        .offset((*(*x).mbmi_ext_frame).cb_offset[plane_type as usize] as i32 as isize);
    let tcoeff: *const tran_low_t = tcoeff_txb.offset((block << 4) as isize);
    av1_txb_init_levels.expect("non-null function pointer")(tcoeff, width, height, levels);
    let scan_order: *const SCAN_ORDER = get_scan(tx_size, tx_type) as *const SCAN_ORDER;
    let scan: *const i16 = (*scan_order).scan;
    let mut coeff_contexts =
        crate::platform::Aligned16(core::mem::MaybeUninit::<[i8; 4096]>::uninit());
    av1_get_nz_map_contexts.expect("non-null function pointer")(
        levels,
        scan,
        eob as i32,
        tx_size,
        tx_class,
        coeff_contexts.0.as_mut_ptr() as *mut i8,
    );
    let bhl: i32 = get_txb_bhl(tx_size) as i32;
    let mut c: i32 = eob as i32 - 1;
    while c >= 0 {
        let pos: i32 = *scan.offset(c as isize) as i32;
        let coeff_ctx: i32 = *(coeff_contexts.0.as_ptr() as *const i8).offset(pos as isize) as i32;
        let v: tran_low_t = *tcoeff.offset(pos as isize);
        let level: tran_low_t = abs(v as i32) as tran_low_t;
        if c == eob as i32 - 1 {
            aom_write_symbol(
                w,
                (if level < 3 as tran_low_t {
                    level as i32
                } else {
                    3
                }) - 1,
                ((*ec_ctx).coeff_base_eob_cdf[txs_ctx as usize][plane_type as usize]
                    [coeff_ctx as usize])
                    .as_mut_ptr(),
                3,
            );
        } else {
            aom_write_symbol(
                w,
                if level < 3 as tran_low_t {
                    level as i32
                } else {
                    3
                },
                ((*ec_ctx).coeff_base_cdf[txs_ctx as usize][plane_type as usize]
                    [coeff_ctx as usize])
                    .as_mut_ptr(),
                4,
            );
        }
        if level > NUM_BASE_LEVELS as tran_low_t {
            let base_range: i32 = level as i32 - 1 - NUM_BASE_LEVELS;
            let br_ctx: i32 = get_br_ctx(levels, pos, bhl, tx_class) as i32;
            let cdf: *mut aom_cdf_prob =
                ((*ec_ctx).coeff_br_cdf[(if (txs_ctx as i32) < TX_32X32 as i32 {
                    txs_ctx as i32
                } else {
                    TX_32X32 as i32
                }) as usize][plane_type as usize][br_ctx as usize])
                    .as_mut_ptr();
            let mut idx: i32 = 0;
            while idx < COEFF_BASE_RANGE {
                let k: i32 = if base_range - idx < 4 - 1 {
                    base_range - idx
                } else {
                    4 - 1
                };
                aom_write_symbol(w, k, cdf, BR_CDF_SIZE);
                if k < BR_CDF_SIZE - 1 {
                    break;
                }
                idx += BR_CDF_SIZE - 1;
            }
        }
        c -= 1;
    }
    let mut c_0: i32 = 0;
    while c_0 < eob as i32 {
        let v_0: tran_low_t = *tcoeff.offset(*scan.offset(c_0 as isize) as isize);
        let level_0: tran_low_t = abs(v_0 as i32) as tran_low_t;
        let sign: i32 = if v_0 < 0 as tran_low_t { 1 } else { 0 };
        if level_0 != 0 {
            if c_0 == 0 {
                let dc_sign_ctx: i32 = *entropy_ctx.offset(block as isize) as i32
                    >> DC_SIGN_CTX_SHIFT
                    & DC_SIGN_CTX_MASK;
                aom_write_symbol(
                    w,
                    sign,
                    ((*ec_ctx).dc_sign_cdf[plane_type as usize][dc_sign_ctx as usize]).as_mut_ptr(),
                    2,
                );
            } else {
                aom_write_bit(w, sign);
            }
            if level_0 > COEFF_BASE_RANGE as tran_low_t + NUM_BASE_LEVELS as tran_low_t {
                write_golomb(w, level_0 as i32 - COEFF_BASE_RANGE - 1 - NUM_BASE_LEVELS);
            }
        }
        c_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_write_intra_coeffs_mb"
)]
pub unsafe extern "C-unwind" fn av1_write_intra_coeffs_mb(
    cm: *const AV1_COMMON,
    x: *mut MACROBLOCK,
    w: *mut aom_writer,
    bsize: BLOCK_SIZE,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut block: [i32; 3] = [0; 3];
    let mut row: i32 = 0;
    let mut col: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0
        && !(bsize as i32
            == get_plane_block_size(
                bsize,
                (*xd).plane[0].subsampling_x,
                (*xd).plane[0].subsampling_y,
            ) as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"bsize == get_plane_block_size(bsize, xd->plane[0].subsampling_x, xd->plane[0].subsampling_y)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8
                as *const core::ffi::c_char,
            447 as u32,
            (::core::mem::transmute::<
                [u8; 26],
                [core::ffi::c_char; 26],
            >(*b"av1_write_intra_coeffs_mb\0"))
                .as_ptr(),
        );
    } else {
    };
    let max_blocks_wide: i32 = max_block_wide(xd, bsize, 0) as i32;
    let max_blocks_high: i32 = max_block_high(xd, bsize, 0) as i32;
    let max_unit_bsize: BLOCK_SIZE = BLOCK_64X64;
    let mut mu_blocks_wide: i32 = mi_size_wide[max_unit_bsize as usize] as i32;
    let mut mu_blocks_high: i32 = mi_size_high[max_unit_bsize as usize] as i32;
    mu_blocks_wide = if max_blocks_wide < mu_blocks_wide {
        max_blocks_wide
    } else {
        mu_blocks_wide
    };
    mu_blocks_high = if max_blocks_high < mu_blocks_high {
        max_blocks_high
    } else {
        mu_blocks_high
    };
    row = 0;
    while row < max_blocks_high {
        col = 0;
        while col < max_blocks_wide {
            let mut plane: i32 = 0;
            while plane < num_planes {
                if plane != 0 && !(*xd).is_chroma_ref {
                    break;
                }
                let tx_size: TX_SIZE = av1_get_tx_size(plane, xd) as TX_SIZE;
                let stepr: i32 = tx_size_high_unit[tx_size as usize];
                let stepc: i32 = tx_size_wide_unit[tx_size as usize];
                let step: i32 = stepr * stepc;
                let pd: *const macroblockd_plane =
                    &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize)
                        as *mut macroblockd_plane;
                let unit_height: i32 = (if mu_blocks_high + row < max_blocks_high {
                    mu_blocks_high + row
                } else {
                    max_blocks_high
                }) + (1 << (*pd).subsampling_y >> 1)
                    >> (*pd).subsampling_y;
                let unit_width: i32 = (if mu_blocks_wide + col < max_blocks_wide {
                    mu_blocks_wide + col
                } else {
                    max_blocks_wide
                }) + (1 << (*pd).subsampling_x >> 1)
                    >> (*pd).subsampling_x;
                let mut blk_row: i32 = row >> (*pd).subsampling_y;
                while blk_row < unit_height {
                    let mut blk_col: i32 = col >> (*pd).subsampling_x;
                    while blk_col < unit_width {
                        av1_write_coeffs_txb(
                            cm,
                            x,
                            w,
                            blk_row,
                            blk_col,
                            plane,
                            block[plane as usize],
                            tx_size,
                        );
                        block[plane as usize] += step;
                        blk_col += stepc;
                    }
                    blk_row += stepr;
                }
                plane += 1;
            }
            col += mu_blocks_wide;
        }
        row += mu_blocks_high;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_txb_entropy_context"
)]
pub unsafe extern "C-unwind" fn av1_get_txb_entropy_context(
    qcoeff: *const tran_low_t,
    scan_order: *const SCAN_ORDER,
    eob: i32,
) -> u8 {
    let scan: *const i16 = (*scan_order).scan;
    let mut cul_level: i32 = 0;
    let mut c: i32 = 0;
    if eob == 0 {
        return 0 as u8;
    }
    c = 0;
    while c < eob {
        let v: i32 = *qcoeff.offset(*scan.offset(c as isize) as isize);
        if !(v == 0) {
            cul_level += abs(v as i32);
            if cul_level > COEFF_CONTEXT_MASK {
                break;
            }
        }
        c += 1;
    }
    cul_level = if ((1 << 3) - 1) < cul_level {
        (1 << 3) - 1
    } else {
        cul_level
    };
    set_dc_sign(&raw mut cul_level, *qcoeff.offset(0));
    return cul_level as u8;
}
unsafe extern "C-unwind" fn update_tx_type_count(
    cpi: *const AV1_COMP,
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    blk_row: i32,
    blk_col: i32,
    plane: i32,
    tx_size: TX_SIZE,
    counts: *mut FRAME_COUNTS,
    allow_update_cdf: u8,
) {
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let is_inter: i32 = is_inter_block(mbmi);
    let reduced_tx_set_used: i32 = (*cm).features.reduced_tx_set_used as i32;
    let fc: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    if plane > 0 {
        return;
    }
    let tx_type: TX_TYPE = av1_get_tx_type(
        xd,
        PLANE_TYPE_Y as i32 as PLANE_TYPE,
        blk_row,
        blk_col,
        tx_size,
        reduced_tx_set_used,
    ) as TX_TYPE;
    if is_inter != 0 {
        if (*cpi).oxcf.txfm_cfg.use_inter_dct_only {
            if cfg!(debug_assertions) as i32 != 0 && !(tx_type as i32 == DCT_DCT as i32) {
                crate::platform::ferrisma_assert_fail(
                    b"tx_type == DCT_DCT\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8
                        as *const core::ffi::c_char,
                    522 as u32,
                    (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                        *b"update_tx_type_count\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    } else if (*cpi).oxcf.txfm_cfg.use_intra_dct_only {
        if cfg!(debug_assertions) as i32 != 0 && !(tx_type as i32 == DCT_DCT as i32) {
            crate::platform::ferrisma_assert_fail(
                b"tx_type == DCT_DCT\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
                526 as u32,
                (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                    *b"update_tx_type_count\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    } else if (*cpi).oxcf.txfm_cfg.use_intra_default_tx_only {
        let default_type: TX_TYPE = get_default_tx_type(
            PLANE_TYPE_Y as i32 as PLANE_TYPE,
            xd,
            tx_size,
            (*cpi).use_screen_content_tools,
        ) as TX_TYPE;
        if cfg!(debug_assertions) as i32 != 0
            && !(tx_type as i32 == default_type as i32
                || (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0
                || (*cpi).oxcf.mode as i32 == REALTIME as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"tx_type == default_type || cpi->sf.rt_sf.use_nonrd_pick_mode || cpi->oxcf.mode == REALTIME\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8
                    as *const core::ffi::c_char,
                538 as u32,
                (::core::mem::transmute::<
                    [u8; 21],
                    [core::ffi::c_char; 21],
                >(*b"update_tx_type_count\0"))
                    .as_ptr(),
            );
        } else {
        };
    }
    if get_ext_tx_types(tx_size, is_inter, reduced_tx_set_used) > 1
        && (*cm).quant_params.base_qindex > 0
        && (*mbmi).skip_txfm == 0
        && segfeature_active(
            &(*cm).seg,
            (*mbmi).segment_id(),
            SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
        ) == 0
    {
        let eset: i32 = get_ext_tx_set(tx_size, is_inter, reduced_tx_set_used) as i32;
        if eset > 0 {
            let tx_set_type: TxSetType =
                av1_get_ext_tx_set_type(tx_size, is_inter, reduced_tx_set_used) as TxSetType;
            if is_inter != 0 {
                if allow_update_cdf != 0 {
                    update_cdf(
                        ((*fc).inter_ext_tx_cdf[eset as usize]
                            [txsize_sqr_map[tx_size as usize] as usize])
                            .as_mut_ptr(),
                        av1_ext_tx_ind[tx_set_type as usize][tx_type as usize] as i8,
                        av1_num_ext_tx_set[tx_set_type as usize],
                    );
                }
            } else {
                let mut intra_dir: PREDICTION_MODE = 0;
                if (*mbmi).filter_intra_mode_info.use_filter_intra != 0 {
                    intra_dir = fimode_to_intradir
                        [(*mbmi).filter_intra_mode_info.filter_intra_mode as usize];
                } else {
                    intra_dir = (*mbmi).mode;
                }
                if allow_update_cdf != 0 {
                    update_cdf(
                        ((*fc).intra_ext_tx_cdf[eset as usize]
                            [txsize_sqr_map[tx_size as usize] as usize]
                            [intra_dir as usize])
                            .as_mut_ptr(),
                        av1_ext_tx_ind[tx_set_type as usize][tx_type as usize] as i8,
                        av1_num_ext_tx_set[tx_set_type as usize],
                    );
                }
            }
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_update_and_record_txb_context"
)]
pub unsafe extern "C-unwind" fn av1_update_and_record_txb_context(
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    arg: *mut core::ffi::c_void,
) {
    let args: *mut tokenize_b_args = arg as *mut tokenize_b_args;
    let cpi: *const AV1_COMP = (*args).cpi as *const AV1_COMP;
    let cm: *const AV1_COMMON = &(*cpi).common;
    let td: *mut ThreadData = (*args).td as *mut ThreadData;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let eob: i32 = *((*p).eobs).offset(block as isize) as i32;
    let block_offset: i32 = block << 4;
    let qcoeff: *mut tran_low_t = ((*p).qcoeff).offset(block_offset as isize);
    let plane_type: PLANE_TYPE = (*pd).plane_type;
    let tx_type: TX_TYPE = av1_get_tx_type(
        xd,
        plane_type,
        blk_row,
        blk_col,
        tx_size,
        (*cm).features.reduced_tx_set_used as i32,
    ) as TX_TYPE;
    let scan_order: *const SCAN_ORDER = get_scan(tx_size, tx_type) as *const SCAN_ORDER;
    let mut tcoeff: *mut tran_low_t = 0 as *mut tran_low_t;
    if cfg!(debug_assertions) as i32 != 0 && !((*args).dry_run as i32 != DRY_RUN_COSTCOEFFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"args->dry_run != DRY_RUN_COSTCOEFFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
            601 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"av1_update_and_record_txb_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*args).dry_run as i32 == OUTPUT_ENABLED as i32 {
        let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
        let mut txb_ctx: TXB_CTX = txb_ctx {
            txb_skip_ctx: 0,
            dc_sign_ctx: 0,
        };
        get_txb_ctx(
            plane_bsize,
            tx_size,
            plane,
            ((*pd).above_entropy_context).offset(blk_col as isize),
            ((*pd).left_entropy_context).offset(blk_row as isize),
            &raw mut txb_ctx,
        );
        let bhl: i32 = get_txb_bhl(tx_size) as i32;
        let width: i32 = get_txb_wide(tx_size) as i32;
        let height: i32 = get_txb_high(tx_size) as i32;
        let allow_update_cdf: u8 = (*args).allow_update_cdf;
        let txsize_ctx: TX_SIZE = get_txsize_entropy_ctx(tx_size) as TX_SIZE;
        let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
        if allow_update_cdf != 0 {
            update_cdf(
                ((*ec_ctx).txb_skip_cdf[txsize_ctx as usize][txb_ctx.txb_skip_ctx as usize])
                    .as_mut_ptr(),
                (eob == 0) as i32 as i8,
                2,
            );
        }
        let cb_coef_buff: *mut CB_COEFF_BUFFER = (*x).cb_coef_buff;
        let txb_offset: i32 = (*(*x).mbmi_ext_frame).cb_offset[plane_type as usize] as i32
            / (TX_SIZE_W_MIN * TX_SIZE_H_MIN);
        let eob_txb: *mut u16 = ((*cb_coef_buff).eobs[plane as usize]).offset(txb_offset as isize);
        let entropy_ctx: *mut u8 =
            ((*cb_coef_buff).entropy_ctx[plane as usize]).offset(txb_offset as isize);
        *entropy_ctx.offset(block as isize) = txb_ctx.txb_skip_ctx as u8;
        *eob_txb.offset(block as isize) = eob as u16;
        if eob == 0 {
            av1_set_entropy_contexts(xd, pd, plane, plane_bsize, tx_size, 0, blk_col, blk_row);
            return;
        }
        let segment_id: i32 = (*mbmi).segment_id() as i32;
        let seg_eob: i32 = av1_get_tx_eob(&(*cpi).common.seg, segment_id, tx_size) as i32;
        let tcoeff_txb: *mut tran_low_t = ((*cb_coef_buff).tcoeff[plane as usize])
            .offset((*(*x).mbmi_ext_frame).cb_offset[plane_type as usize] as i32 as isize);
        tcoeff = tcoeff_txb.offset(block_offset as isize);
        memcpy(
            tcoeff as *mut core::ffi::c_void,
            qcoeff as *const core::ffi::c_void,
            (::core::mem::size_of::<tran_low_t>() as usize).wrapping_mul(seg_eob as usize),
        );
        let mut levels_buf = core::mem::MaybeUninit::<[u8; 1312]>::uninit();
        let levels: *mut u8 = set_levels(levels_buf.as_mut_ptr() as *mut u8, height) as *mut u8;
        av1_txb_init_levels.expect("non-null function pointer")(tcoeff, width, height, levels);
        update_tx_type_count(
            cpi,
            cm,
            xd,
            blk_row,
            blk_col,
            plane,
            tx_size,
            (*td).counts,
            allow_update_cdf,
        );
        let tx_class: TX_CLASS = tx_type_to_class[tx_type as usize];
        let scan: *const i16 = (*scan_order).scan;
        (*td).rd_counts.tx_type_used[tx_size as usize][tx_type as usize] += 1;
        update_eob_context(eob, tx_size, tx_class, plane_type, ec_ctx, allow_update_cdf);
        let mut coeff_contexts =
            crate::platform::Aligned16(core::mem::MaybeUninit::<[i8; 4096]>::uninit());
        av1_get_nz_map_contexts.expect("non-null function pointer")(
            levels,
            scan,
            eob,
            tx_size,
            tx_class,
            coeff_contexts.0.as_mut_ptr() as *mut i8,
        );
        let mut c: i32 = eob - 1;
        while c >= 0 {
            let pos: i32 = *scan.offset(c as isize) as i32;
            let coeff_ctx: i32 =
                *(coeff_contexts.0.as_ptr() as *const i8).offset(pos as isize) as i32;
            let v: tran_low_t = *qcoeff.offset(pos as isize);
            let level: tran_low_t = abs(v as i32) as tran_low_t;
            if (*cpi).mt_info.pack_bs_mt_enabled {
                (*td).abs_sum_level = ((*td).abs_sum_level).wrapping_add(level as u64);
            }
            if allow_update_cdf != 0 {
                if c == eob - 1 {
                    if cfg!(debug_assertions) as i32 != 0 && !(coeff_ctx < 4) {
                        crate::platform::ferrisma_assert_fail(
                            b"coeff_ctx < 4\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8
                                as *const core::ffi::c_char,
                            679 as u32,
                            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                                *b"av1_update_and_record_txb_context\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    update_cdf(
                        ((*ec_ctx).coeff_base_eob_cdf[txsize_ctx as usize][plane_type as usize]
                            [coeff_ctx as usize])
                            .as_mut_ptr(),
                        ((if level < 3 as tran_low_t {
                            level
                        } else {
                            3 as tran_low_t
                        }) - 1 as tran_low_t) as i8,
                        3,
                    );
                } else {
                    update_cdf(
                        ((*ec_ctx).coeff_base_cdf[txsize_ctx as usize][plane_type as usize]
                            [coeff_ctx as usize])
                            .as_mut_ptr(),
                        (if level < 3 as tran_low_t {
                            level
                        } else {
                            3 as tran_low_t
                        }) as i8,
                        4,
                    );
                }
            }
            if c == eob - 1 {
                if cfg!(debug_assertions) as i32 != 0 && !(coeff_ctx < 4) {
                    crate::platform::ferrisma_assert_fail(
                        b"coeff_ctx < 4\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8
                            as *const core::ffi::c_char,
                        689 as u32,
                        (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                            *b"av1_update_and_record_txb_context\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
            if level > NUM_BASE_LEVELS as tran_low_t {
                let base_range: i32 = level as i32 - 1 - NUM_BASE_LEVELS;
                let br_ctx: i32 = get_br_ctx(levels, pos, bhl, tx_class) as i32;
                let mut idx: i32 = 0;
                while idx < COEFF_BASE_RANGE {
                    let k: i32 = if base_range - idx < 4 - 1 {
                        base_range - idx
                    } else {
                        4 - 1
                    };
                    if allow_update_cdf != 0 {
                        update_cdf(
                            ((*ec_ctx).coeff_br_cdf[(if (txsize_ctx as i32) < TX_32X32 as i32 {
                                txsize_ctx as i32
                            } else {
                                TX_32X32 as i32
                            }) as usize][plane_type as usize][br_ctx as usize])
                                .as_mut_ptr(),
                            k as i8,
                            BR_CDF_SIZE,
                        );
                    }
                    let mut lps: i32 = 0;
                    while lps < BR_CDF_SIZE - 1 {
                        if lps == k {
                            break;
                        }
                        lps += 1;
                    }
                    if k < BR_CDF_SIZE - 1 {
                        break;
                    }
                    idx += BR_CDF_SIZE - 1;
                }
            }
            c -= 1;
        }
        if *tcoeff.offset(0) != 0 as tran_low_t {
            let dc_sign: i32 = if *tcoeff.offset(0) < 0 as tran_low_t {
                1
            } else {
                0
            };
            let dc_sign_ctx: i32 = txb_ctx.dc_sign_ctx;
            if allow_update_cdf != 0 {
                update_cdf(
                    ((*ec_ctx).dc_sign_cdf[plane_type as usize][dc_sign_ctx as usize]).as_mut_ptr(),
                    dc_sign as i8,
                    2,
                );
            }
            let fresh9 = &raw mut *entropy_ctx.offset(block as isize);
            *fresh9 = (*fresh9 as i32 | dc_sign_ctx << DC_SIGN_CTX_SHIFT) as u8;
        }
    } else {
        tcoeff = qcoeff;
    }
    let cul_level: u8 = av1_get_txb_entropy_context(tcoeff, scan_order, eob) as u8;
    av1_set_entropy_contexts(
        xd,
        pd,
        plane,
        plane_bsize,
        tx_size,
        cul_level as i32,
        blk_col,
        blk_row,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_record_txb_context"
)]
pub unsafe extern "C-unwind" fn av1_record_txb_context(
    plane: i32,
    block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    arg: *mut core::ffi::c_void,
) {
    let args: *mut tokenize_b_args = arg as *mut tokenize_b_args;
    let cpi: *const AV1_COMP = (*args).cpi as *const AV1_COMP;
    let cm: *const AV1_COMMON = &(*cpi).common;
    let td: *mut ThreadData = (*args).td as *mut ThreadData;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
    let eob: i32 = *((*p).eobs).offset(block as isize) as i32;
    let block_offset: i32 = block << 4;
    let qcoeff: *mut tran_low_t = ((*p).qcoeff).offset(block_offset as isize);
    let plane_type: PLANE_TYPE = (*pd).plane_type;
    let tx_type: TX_TYPE = av1_get_tx_type(
        xd,
        plane_type,
        blk_row,
        blk_col,
        tx_size,
        (*cm).features.reduced_tx_set_used as i32,
    ) as TX_TYPE;
    let scan_order: *const SCAN_ORDER = get_scan(tx_size, tx_type) as *const SCAN_ORDER;
    let mut tcoeff: *mut tran_low_t = 0 as *mut tran_low_t;
    if cfg!(debug_assertions) as i32 != 0 && !((*args).dry_run as i32 != DRY_RUN_COSTCOEFFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"args->dry_run != DRY_RUN_COSTCOEFFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodetxb.c\0" as *const u8 as *const core::ffi::c_char,
            763 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_record_txb_context\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*args).dry_run as i32 == OUTPUT_ENABLED as i32 {
        let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
        let mut txb_ctx: TXB_CTX = txb_ctx {
            txb_skip_ctx: 0,
            dc_sign_ctx: 0,
        };
        get_txb_ctx(
            plane_bsize,
            tx_size,
            plane,
            ((*pd).above_entropy_context).offset(blk_col as isize),
            ((*pd).left_entropy_context).offset(blk_row as isize),
            &raw mut txb_ctx,
        );
        let cb_coef_buff: *mut CB_COEFF_BUFFER = (*x).cb_coef_buff;
        let txb_offset: i32 = (*(*x).mbmi_ext_frame).cb_offset[plane_type as usize] as i32
            / (TX_SIZE_W_MIN * TX_SIZE_H_MIN);
        let eob_txb: *mut u16 = ((*cb_coef_buff).eobs[plane as usize]).offset(txb_offset as isize);
        let entropy_ctx: *mut u8 =
            ((*cb_coef_buff).entropy_ctx[plane as usize]).offset(txb_offset as isize);
        *entropy_ctx.offset(block as isize) = txb_ctx.txb_skip_ctx as u8;
        *eob_txb.offset(block as isize) = eob as u16;
        if eob == 0 {
            av1_set_entropy_contexts(xd, pd, plane, plane_bsize, tx_size, 0, blk_col, blk_row);
            return;
        }
        let segment_id: i32 = (*mbmi).segment_id() as i32;
        let seg_eob: i32 = av1_get_tx_eob(&(*cpi).common.seg, segment_id, tx_size) as i32;
        let tcoeff_txb: *mut tran_low_t = ((*cb_coef_buff).tcoeff[plane as usize])
            .offset((*(*x).mbmi_ext_frame).cb_offset[plane_type as usize] as i32 as isize);
        tcoeff = tcoeff_txb.offset(block_offset as isize);
        memcpy(
            tcoeff as *mut core::ffi::c_void,
            qcoeff as *const core::ffi::c_void,
            (::core::mem::size_of::<tran_low_t>() as usize).wrapping_mul(seg_eob as usize),
        );
        let do_coeff_scan: bool = (*cpi).mt_info.pack_bs_mt_enabled;
        let scan: *const i16 = (*scan_order).scan;
        (*td).rd_counts.tx_type_used[tx_size as usize][tx_type as usize] += 1;
        let mut c: i32 = eob - 1;
        while c >= 0 && do_coeff_scan as i32 != 0 {
            let pos: i32 = *scan.offset(c as isize) as i32;
            let v: tran_low_t = *qcoeff.offset(pos as isize);
            let level: tran_low_t = abs(v as i32) as tran_low_t;
            if (*cpi).mt_info.pack_bs_mt_enabled {
                (*td).abs_sum_level = ((*td).abs_sum_level).wrapping_add(level as u64);
            }
            c -= 1;
        }
        if *tcoeff.offset(0) != 0 as tran_low_t {
            let dc_sign_ctx: i32 = txb_ctx.dc_sign_ctx;
            let fresh8 = &raw mut *entropy_ctx.offset(block as isize);
            *fresh8 = (*fresh8 as i32 | dc_sign_ctx << DC_SIGN_CTX_SHIFT) as u8;
        }
    } else {
        tcoeff = qcoeff;
    }
    let cul_level: u8 = av1_get_txb_entropy_context(tcoeff, scan_order, eob) as u8;
    av1_set_entropy_contexts(
        xd,
        pd,
        plane,
        plane_bsize,
        tx_size,
        cul_level as i32,
        blk_col,
        blk_row,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_update_intra_mb_txb_context"
)]
pub unsafe extern "C-unwind" fn av1_update_intra_mb_txb_context(
    cpi: *const AV1_COMP,
    td: *mut ThreadData,
    dry_run: RUN_TYPE,
    bsize: BLOCK_SIZE,
    allow_update_cdf: u8,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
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
    let visit: foreach_transformed_block_visitor = if allow_update_cdf as i32 != 0 {
        Some(
            av1_update_and_record_txb_context
                as unsafe extern "C-unwind" fn(
                    i32,
                    i32,
                    i32,
                    i32,
                    BLOCK_SIZE,
                    TX_SIZE,
                    *mut core::ffi::c_void,
                ) -> (),
        )
    } else {
        Some(
            av1_record_txb_context
                as unsafe extern "C-unwind" fn(
                    i32,
                    i32,
                    i32,
                    i32,
                    BLOCK_SIZE,
                    TX_SIZE,
                    *mut core::ffi::c_void,
                ) -> (),
        )
    };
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
        av1_foreach_transformed_block_in_plane(
            xd,
            plane_bsize,
            plane,
            visit,
            &raw mut arg as *mut tokenize_b_args as *mut core::ffi::c_void,
        );
        plane += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_cb_coeff_buffer"
)]
pub unsafe extern "C-unwind" fn av1_get_cb_coeff_buffer(
    cpi: *const AV1_COMP,
    mi_row: i32,
    mi_col: i32,
) -> *mut CB_COEFF_BUFFER {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mib_size_log2: i32 = (*(*cm).seq_params).mib_size_log2;
    let mut mi_cols: i32 = (*cm).mi_params.mi_cols;
    if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_width != 0 {
        mi_cols = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_width);
    }
    let stride: i32 =
        mi_cols + (1 << (*(*cm).seq_params).mib_size_log2) - 1 >> (*(*cm).seq_params).mib_size_log2;
    let offset: i32 = (mi_row >> mib_size_log2) * stride + (mi_col >> mib_size_log2);
    return ((*cpi).coeff_buffer_base).offset(offset as isize);
}
