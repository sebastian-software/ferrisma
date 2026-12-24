/*
 * Copyright (c) 2021, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/txb_rdopt.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::common::av1_rtcd::{av1_get_nz_map_contexts, av1_txb_init_levels};
use crate::av1::common::idct::av1_get_tx_scale;
use crate::av1::common::quant_common::{av1_get_iqmatrix, av1_get_qmatrix};
use crate::av1::common::scan::av1_scan_orders;
use crate::av1::common::txb_common::{av1_eob_offset_bits, av1_nz_map_ctx_offset};
use crate::av1::encoder::encodetxb::{av1_get_eob_pos_token, av1_get_txb_entropy_context};
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::abs;

static tx_size_wide: [i32; 19] = [
    4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64,
];
static tx_size_high: [i32; 19] = [
    4, 8, 16, 32, 64, 8, 4, 16, 8, 32, 16, 64, 32, 16, 4, 32, 8, 64, 16,
];
static tx_size_high_log2: [i32; 19] = [2, 3, 4, 5, 6, 3, 2, 4, 3, 5, 4, 6, 5, 4, 2, 5, 3, 6, 4];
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
extern "C-unwind" fn get_txsize_entropy_ctx(txsize: TX_SIZE) -> TX_SIZE {
    return (txsize_sqr_map[txsize as usize] as i32 + txsize_sqr_up_map[txsize as usize] as i32 + 1
        >> 1) as TX_SIZE;
}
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
unsafe extern "C-unwind" fn is_inter_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_intrabc_block(mbmi) != 0 || (*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32)
        as i32;
}
static av1_num_ext_tx_set: [i32; 6] = [1, 2, 5, 7, 12, 16];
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
unsafe extern "C-unwind" fn get_lower_levels_ctx_general(
    is_last: i32,
    scan_idx: i32,
    bhl: i32,
    width: i32,
    levels: *const u8,
    coeff_idx: i32,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
) -> i32 {
    if is_last != 0 {
        if scan_idx == 0 {
            return 0;
        }
        if scan_idx <= width << bhl >> 3 {
            return 1;
        }
        if scan_idx <= width << bhl >> 2 {
            return 2;
        }
        return 3;
    }
    return get_lower_levels_ctx(levels, coeff_idx, bhl, tx_size, tx_class);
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
static plane_rd_mult_chroma: [[i32; 2]; 2] = [[17, 13], [16, 10]];
static plane_rd_mult: [[i32; 2]; 2] = [[17, 20], [16, 20]];
static golomb_bits_cost: [i32; 32] = [
    0,
    512,
    512 * 3,
    512 * 3,
    512 * 5,
    512 * 5,
    512 * 5,
    512 * 5,
    512 * 7,
    512 * 7,
    512 * 7,
    512 * 7,
    512 * 7,
    512 * 7,
    512 * 7,
    512 * 7,
    512 * 9,
    512 * 9,
    512 * 9,
    512 * 9,
    512 * 9,
    512 * 9,
    512 * 9,
    512 * 9,
    512 * 9,
    512 * 9,
    512 * 9,
    512 * 9,
    512 * 9,
    512 * 9,
    512 * 9,
    512 * 9,
];
static golomb_cost_diff: [i32; 32] = [
    0,
    512,
    512 * 2,
    0,
    512 * 2,
    0,
    0,
    0,
    512 * 2,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    512 * 2,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
];
static costLUT: [i32; 15] = [
    -1143, 53, 545, 825, 1031, 1209, 1393, 1577, 1763, 1947, 2132, 2317, 2501, 2686, 2871,
];
static const_term: i32 = 1 << AV1_PROB_COST_SHIFT;
static loge_par: i32 = ((14427 << AV1_PROB_COST_SHIFT) + 5000) / 10000;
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
unsafe extern "C-unwind" fn get_coeff_dist(
    tcoeff: tran_low_t,
    dqcoeff: tran_low_t,
    shift: i32,
    qmatrix: *const qm_val_t,
    coeff_idx: i32,
) -> i64 {
    let mut diff: i64 = ((tcoeff - dqcoeff) * ((1 as tran_low_t) << shift)) as i64;
    if qmatrix.is_null() {
        return diff * diff;
    }
    diff *= *qmatrix.offset(coeff_idx as isize) as i64;
    let error: i64 = diff * diff + (1 << 2 * AOM_QM_BITS - 1) as i64 >> 2 * AOM_QM_BITS;
    return error;
}
unsafe extern "C-unwind" fn get_eob_cost(
    eob: i32,
    txb_eob_costs: *const LV_MAP_EOB_COST,
    txb_costs: *const LV_MAP_COEFF_COST,
    tx_class: TX_CLASS,
) -> i32 {
    let mut eob_extra: i32 = 0;
    let eob_pt: i32 = av1_get_eob_pos_token(eob, &raw mut eob_extra) as i32;
    let mut eob_cost: i32 = 0;
    let eob_multi_ctx: i32 = if tx_class as i32 == TX_CLASS_2D as i32 {
        0
    } else {
        1
    };
    eob_cost = (*txb_eob_costs).eob_cost[eob_multi_ctx as usize][(eob_pt - 1) as usize];
    if av1_eob_offset_bits[eob_pt as usize] as i32 > 0 {
        let eob_ctx: i32 = eob_pt - 3;
        let eob_shift: i32 = av1_eob_offset_bits[eob_pt as usize] as i32 - 1;
        let bit: i32 = if eob_extra & 1 << eob_shift != 0 {
            1
        } else {
            0
        };
        eob_cost += (*txb_costs).eob_extra_cost[eob_ctx as usize][bit as usize];
        let offset_bits: i32 = av1_eob_offset_bits[eob_pt as usize] as i32;
        if offset_bits > 1 {
            eob_cost += (offset_bits - 1) * (1 << AV1_PROB_COST_SHIFT);
        }
    }
    return eob_cost;
}
#[inline]
unsafe extern "C-unwind" fn get_golomb_cost(abs_qc: i32) -> i32 {
    if abs_qc >= 1 + NUM_BASE_LEVELS + COEFF_BASE_RANGE {
        let r: i32 = abs_qc - COEFF_BASE_RANGE - NUM_BASE_LEVELS;
        let length: i32 = get_msb(r as u32) as i32 + 1;
        return (2 * length - 1) * (1 << AV1_PROB_COST_SHIFT);
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn get_br_cost(level: tran_low_t, coeff_lps: *const i32) -> i32 {
    let base_range: i32 = if (level - 1 as tran_low_t - 2 as tran_low_t)
        < 4 as tran_low_t * (4 as tran_low_t - 1 as tran_low_t)
    {
        level as i32 - 1 - 2
    } else {
        4 * (4 - 1)
    };
    return *coeff_lps.offset(base_range as isize) + get_golomb_cost(level as i32);
}
#[inline]
unsafe extern "C-unwind" fn get_br_cost_with_diff(
    level: tran_low_t,
    coeff_lps: *const i32,
    diff: *mut i32,
) -> i32 {
    let base_range: i32 = if (level - 1 as tran_low_t - 2 as tran_low_t)
        < 4 as tran_low_t * (4 as tran_low_t - 1 as tran_low_t)
    {
        level as i32 - 1 - 2
    } else {
        4 * (4 - 1)
    };
    let mut golomb_bits: i32 = 0;
    if level <= COEFF_BASE_RANGE as tran_low_t + 1 as tran_low_t + NUM_BASE_LEVELS as tran_low_t {
        *diff += *coeff_lps.offset((base_range + COEFF_BASE_RANGE + 1) as isize);
    }
    if level >= COEFF_BASE_RANGE as tran_low_t + 1 as tran_low_t + NUM_BASE_LEVELS as tran_low_t {
        let r: i32 = level as i32 - COEFF_BASE_RANGE - NUM_BASE_LEVELS;
        if r < 32 {
            golomb_bits = golomb_bits_cost[r as usize];
            *diff += golomb_cost_diff[r as usize];
        } else {
            golomb_bits = get_golomb_cost(level as i32);
            *diff += if r & r - 1 == 0 { 1024 } else { 0 };
        }
    }
    return *coeff_lps.offset(base_range as isize) + golomb_bits;
}
#[inline(always)]
unsafe extern "C-unwind" fn get_two_coeff_cost_simple(
    ci: i32,
    abs_qc: tran_low_t,
    coeff_ctx: i32,
    txb_costs: *const LV_MAP_COEFF_COST,
    bhl: i32,
    tx_class: TX_CLASS,
    levels: *const u8,
    cost_low: *mut i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(ci > 0) {
        crate::platform::ferrisma_assert_fail(
            b"ci > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/txb_rdopt_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            126 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"get_two_coeff_cost_simple\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut cost: i32 = (*txb_costs).base_cost[coeff_ctx as usize][(if abs_qc < 3 as tran_low_t {
        abs_qc
    } else {
        3 as tran_low_t
    }) as usize];
    let mut diff: i32 = 0;
    if abs_qc <= 3 as tran_low_t {
        diff = (*txb_costs).base_cost[coeff_ctx as usize][(abs_qc + 4 as tran_low_t) as usize];
    }
    if abs_qc != 0 {
        cost += 1 * (1 << AV1_PROB_COST_SHIFT);
        if abs_qc > NUM_BASE_LEVELS as tran_low_t {
            let br_ctx: i32 = get_br_ctx(levels, ci, bhl, tx_class) as i32;
            let mut brcost_diff: i32 = 0;
            cost += get_br_cost_with_diff(
                abs_qc,
                ((*txb_costs).lps_cost[br_ctx as usize]).as_ptr(),
                &raw mut brcost_diff,
            );
            diff += brcost_diff;
        }
    }
    *cost_low = cost - diff;
    return cost;
}
#[inline]
unsafe extern "C-unwind" fn get_coeff_cost_eob(
    ci: i32,
    abs_qc: tran_low_t,
    sign: i32,
    coeff_ctx: i32,
    dc_sign_ctx: i32,
    txb_costs: *const LV_MAP_COEFF_COST,
    bhl: i32,
    tx_class: TX_CLASS,
) -> i32 {
    let mut cost: i32 = 0;
    cost += (*txb_costs).base_eob_cost[coeff_ctx as usize][((if abs_qc < 3 as tran_low_t {
        abs_qc
    } else {
        3 as tran_low_t
    }) - 1 as tran_low_t) as usize];
    if abs_qc != 0 as tran_low_t {
        if ci == 0 {
            cost += (*txb_costs).dc_sign_cost[dc_sign_ctx as usize][sign as usize];
        } else {
            cost += 1 * (1 << AV1_PROB_COST_SHIFT);
        }
        if abs_qc > NUM_BASE_LEVELS as tran_low_t {
            let mut br_ctx: i32 = 0;
            br_ctx = get_br_ctx_eob(ci, bhl, tx_class);
            cost += get_br_cost(abs_qc, ((*txb_costs).lps_cost[br_ctx as usize]).as_ptr());
        }
    }
    return cost;
}
#[inline]
unsafe extern "C-unwind" fn get_coeff_cost_general(
    is_last: i32,
    ci: i32,
    abs_qc: tran_low_t,
    sign: i32,
    coeff_ctx: i32,
    dc_sign_ctx: i32,
    txb_costs: *const LV_MAP_COEFF_COST,
    bhl: i32,
    tx_class: TX_CLASS,
    levels: *const u8,
) -> i32 {
    let mut cost: i32 = 0;
    if is_last != 0 {
        cost += (*txb_costs).base_eob_cost[coeff_ctx as usize][((if abs_qc < 3 as tran_low_t {
            abs_qc
        } else {
            3 as tran_low_t
        }) - 1 as tran_low_t)
            as usize];
    } else {
        cost += (*txb_costs).base_cost[coeff_ctx as usize][(if abs_qc < 3 as tran_low_t {
            abs_qc
        } else {
            3 as tran_low_t
        }) as usize];
    }
    if abs_qc != 0 as tran_low_t {
        if ci == 0 {
            cost += (*txb_costs).dc_sign_cost[dc_sign_ctx as usize][sign as usize];
        } else {
            cost += 1 * (1 << AV1_PROB_COST_SHIFT);
        }
        if abs_qc > NUM_BASE_LEVELS as tran_low_t {
            let mut br_ctx: i32 = 0;
            if is_last != 0 {
                br_ctx = get_br_ctx_eob(ci, bhl, tx_class);
            } else {
                br_ctx = get_br_ctx(levels, ci, bhl, tx_class);
            }
            cost += get_br_cost(abs_qc, ((*txb_costs).lps_cost[br_ctx as usize]).as_ptr());
        }
    }
    return cost;
}
#[inline]
unsafe extern "C-unwind" fn get_qc_dqc_low(
    abs_qc: tran_low_t,
    sign: i32,
    dqv: i32,
    shift: i32,
    qc_low: *mut tran_low_t,
    dqc_low: *mut tran_low_t,
) {
    let abs_qc_low: tran_low_t = abs_qc - 1 as tran_low_t;
    *qc_low = (-(sign as tran_low_t) ^ abs_qc_low) + sign as tran_low_t;
    if cfg!(debug_assertions) as i32 != 0
        && !((if sign != 0 { -abs_qc_low } else { abs_qc_low }) == *qc_low)
    {
        crate::platform::ferrisma_assert_fail(
            b"(sign ? -abs_qc_low : abs_qc_low) == *qc_low\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/txb_rdopt_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            201 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"get_qc_dqc_low\0"))
                .as_ptr(),
        );
    } else {
    };
    let abs_dqc_low: tran_low_t = abs_qc_low * dqv as tran_low_t >> shift;
    *dqc_low = (-(sign as tran_low_t) ^ abs_dqc_low) + sign as tran_low_t;
    if cfg!(debug_assertions) as i32 != 0
        && !((if sign != 0 { -abs_dqc_low } else { abs_dqc_low }) == *dqc_low)
    {
        crate::platform::ferrisma_assert_fail(
            b"(sign ? -abs_dqc_low : abs_dqc_low) == *dqc_low\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/txb_rdopt_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            204 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"get_qc_dqc_low\0"))
                .as_ptr(),
        );
    } else {
    };
}
#[inline]
unsafe extern "C-unwind" fn update_coeff_eob_fast(
    eob: *mut i32,
    shift: i32,
    dequant_ptr: *const i16,
    scan: *const i16,
    coeff_ptr: *const tran_low_t,
    qcoeff_ptr: *mut tran_low_t,
    dqcoeff_ptr: *mut tran_low_t,
) {
    let mut eob_out: i32 = *eob;
    let zbin: [i32; 2] = [
        *dequant_ptr.offset(0) as i32 + (*dequant_ptr.offset(0) as i32 * 70 + (1 << 7 >> 1) >> 7),
        *dequant_ptr.offset(1) as i32 + (*dequant_ptr.offset(1) as i32 * 70 + (1 << 7 >> 1) >> 7),
    ];
    let mut i: i32 = *eob - 1;
    while i >= 0 {
        let rc: i32 = *scan.offset(i as isize) as i32;
        let qcoeff: i32 = *qcoeff_ptr.offset(rc as isize);
        let coeff: i32 = *coeff_ptr.offset(rc as isize);
        let coeff_sign: i32 = if coeff < 0 { -1 } else { 0 };
        let abs_coeff: i64 = ((coeff ^ coeff_sign) - coeff_sign) as i64;
        if !(abs_coeff << 1 + shift < zbin[(rc != 0) as i32 as usize] as i64 || qcoeff == 0) {
            break;
        }
        eob_out -= 1;
        *qcoeff_ptr.offset(rc as isize) = 0 as tran_low_t;
        *dqcoeff_ptr.offset(rc as isize) = 0 as tran_low_t;
        i -= 1;
    }
    *eob = eob_out;
}
#[inline]
unsafe extern "C-unwind" fn update_coeff_general(
    accu_rate: *mut i32,
    accu_dist: *mut i64,
    si: i32,
    eob: i32,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
    bhl: i32,
    width: i32,
    rdmult: i64,
    shift: i32,
    dc_sign_ctx: i32,
    dequant: *const i16,
    scan: *const i16,
    txb_costs: *const LV_MAP_COEFF_COST,
    tcoeff: *const tran_low_t,
    qcoeff: *mut tran_low_t,
    dqcoeff: *mut tran_low_t,
    levels: *mut u8,
    iqmatrix: *const qm_val_t,
    qmatrix: *const qm_val_t,
) {
    let ci: i32 = *scan.offset(si as isize) as i32;
    let qc: tran_low_t = *qcoeff.offset(ci as isize);
    let is_last: i32 = (si == eob - 1) as i32;
    let coeff_ctx: i32 =
        get_lower_levels_ctx_general(is_last, si, bhl, width, levels, ci, tx_size, tx_class) as i32;
    if qc == 0 as tran_low_t {
        *accu_rate += (*txb_costs).base_cost[coeff_ctx as usize][0];
    } else {
        let sign: i32 = if qc < 0 as tran_low_t { 1 } else { 0 };
        let abs_qc: tran_low_t = abs(qc as i32) as tran_low_t;
        let tqc: tran_low_t = *tcoeff.offset(ci as isize);
        let dqc: tran_low_t = *dqcoeff.offset(ci as isize);
        let rate: i32 = get_coeff_cost_general(
            is_last,
            ci,
            abs_qc,
            sign,
            coeff_ctx,
            dc_sign_ctx,
            txb_costs,
            bhl,
            tx_class,
            levels,
        ) as i32;
        let mut qc_low: tran_low_t = 0 as tran_low_t;
        let mut dqc_low: tran_low_t = 0 as tran_low_t;
        let mut abs_qc_low: tran_low_t = 0 as tran_low_t;
        let mut rate_low: i32 = 0;
        if abs_qc == 1 as tran_low_t {
            rate_low = (*txb_costs).base_cost[coeff_ctx as usize][0];
        } else {
            let dqv: i32 = get_dqv(dequant, *scan.offset(si as isize) as i32, iqmatrix) as i32;
            get_qc_dqc_low(abs_qc, sign, dqv, shift, &raw mut qc_low, &raw mut dqc_low);
            abs_qc_low = abs_qc - 1 as tran_low_t;
            rate_low = get_coeff_cost_general(
                is_last,
                ci,
                abs_qc_low,
                sign,
                coeff_ctx,
                dc_sign_ctx,
                txb_costs,
                bhl,
                tx_class,
                levels,
            );
        }
        let mut dist_diff_0: i64 = 0;
        let mut dist_diff_low_0: i64 = 0;
        if qmatrix.is_null() {
            let tqc2: i64 = tqc as i64 * 2 as i64;
            dist_diff_0 = dqc as i64 * (dqc as i64 - tqc2) * ((1 as i64) << 2 * shift);
            dist_diff_low_0 = if abs_qc == 1 as tran_low_t {
                0 as i64
            } else {
                dqc_low as i64 * (dqc_low as i64 - tqc2) * ((1 as i64) << 2 * shift)
            };
        } else {
            let dist0: i64 = get_coeff_dist(tqc, 0 as tran_low_t, shift, qmatrix, ci) as i64;
            dist_diff_0 = get_coeff_dist(tqc, dqc, shift, qmatrix, ci) - dist0;
            dist_diff_low_0 = if abs_qc == 1 as tran_low_t {
                0 as i64
            } else {
                get_coeff_dist(tqc, dqc_low, shift, qmatrix, ci) - dist0
            };
        }
        let rd: i64 = (rate as i64 * rdmult + (1 << 9 >> 1) as i64 >> 9)
            + dist_diff_0 * (1 << RDDIV_BITS) as i64;
        let rd_low: i64 = (rate_low as i64 * rdmult + (1 << 9 >> 1) as i64 >> 9)
            + dist_diff_low_0 * (1 << RDDIV_BITS) as i64;
        if rd_low < rd {
            *qcoeff.offset(ci as isize) = qc_low;
            *dqcoeff.offset(ci as isize) = dqc_low;
            *levels.offset(get_padded_idx(ci, bhl) as isize) = (if abs_qc_low < 127 as tran_low_t {
                abs_qc_low
            } else {
                127 as tran_low_t
            }) as u8;
            *accu_rate += rate_low;
            *accu_dist += dist_diff_low_0;
        } else {
            *accu_rate += rate;
            *accu_dist += dist_diff_0;
        }
    };
}
#[inline(always)]
unsafe extern "C-unwind" fn update_coeff_simple(
    accu_rate: *mut i32,
    si: i32,
    eob: i32,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
    bhl: i32,
    rdmult: i64,
    shift: i32,
    dequant: *const i16,
    scan: *const i16,
    txb_costs: *const LV_MAP_COEFF_COST,
    tcoeff: *const tran_low_t,
    qcoeff: *mut tran_low_t,
    dqcoeff: *mut tran_low_t,
    levels: *mut u8,
    sharpness: i32,
    iqmatrix: *const qm_val_t,
    qmatrix: *const qm_val_t,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(si != eob - 1) {
        crate::platform::ferrisma_assert_fail(
            b"si != eob - 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/txb_rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            98 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"update_coeff_simple\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(si > 0) {
        crate::platform::ferrisma_assert_fail(
            b"si > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/txb_rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            99 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"update_coeff_simple\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let ci: i32 = *scan.offset(si as isize) as i32;
    let qc: tran_low_t = *qcoeff.offset(ci as isize);
    let coeff_ctx: i32 = get_lower_levels_ctx(levels, ci, bhl, tx_size, tx_class) as i32;
    if qc == 0 as tran_low_t {
        *accu_rate += (*txb_costs).base_cost[coeff_ctx as usize][0];
    } else {
        let abs_qc: tran_low_t = abs(qc as i32) as tran_low_t;
        let abs_tqc: tran_low_t = abs(*tcoeff.offset(ci as isize)) as tran_low_t;
        let abs_dqc: tran_low_t = abs(*dqcoeff.offset(ci as isize)) as tran_low_t;
        if abs_qc == 1 as tran_low_t {
            let base_cost: *const i32 = ((*txb_costs).base_cost[coeff_ctx as usize]).as_ptr();
            let rate: i32 = *base_cost.offset(1) + 1 * (1 << AV1_PROB_COST_SHIFT);
            if abs_dqc < abs_tqc {
                *accu_rate += rate;
                return;
            }
            let allow_lower_qc: i32 = if sharpness != 0 { 0 } else { 1 };
            if allow_lower_qc != 0 {
                let mut dist_diff_0: i64 = 0;
                if qmatrix.is_null() {
                    dist_diff_0 = abs_dqc as i64
                        * (abs_dqc as i64 - abs_tqc as i64 * 2 as i64)
                        * ((1 as i64) << 2 * shift);
                } else {
                    let dist0: i64 =
                        get_coeff_dist(abs_tqc, 0 as tran_low_t, shift, qmatrix, ci) as i64;
                    dist_diff_0 = get_coeff_dist(abs_tqc, abs_dqc, shift, qmatrix, ci) - dist0;
                }
                let rate_low: i32 = rate - *base_cost.offset(5);
                let rd: i64 = (rate as i64 * rdmult + (1 << 9 >> 1) as i64 >> 9)
                    + dist_diff_0 * (1 << RDDIV_BITS) as i64;
                let rd_low: i64 = (rate_low as i64 * rdmult + (1 << 9 >> 1) as i64 >> 9)
                    + (0 * (1 << RDDIV_BITS)) as i64;
                if rd_low < rd {
                    *qcoeff.offset(ci as isize) = 0 as tran_low_t;
                    *dqcoeff.offset(ci as isize) = 0 as tran_low_t;
                    *levels.offset(get_padded_idx(ci, bhl) as isize) = 0 as u8;
                    *accu_rate += rate_low;
                    return;
                }
            }
            *accu_rate += rate;
        } else {
            let mut rate_low_0: i32 = 0;
            let rate_0: i32 = get_two_coeff_cost_simple(
                ci,
                abs_qc,
                coeff_ctx,
                txb_costs,
                bhl,
                tx_class,
                levels,
                &raw mut rate_low_0,
            ) as i32;
            if abs_dqc < abs_tqc {
                *accu_rate += rate_0;
                return;
            }
            let allow_lower_qc_0: i32 = if sharpness != 0 {
                (abs_qc > 1 as tran_low_t) as i32
            } else {
                1
            };
            if allow_lower_qc_0 != 0 {
                let dqv: i32 = get_dqv(dequant, *scan.offset(si as isize) as i32, iqmatrix) as i32;
                let abs_qc_low: tran_low_t = abs_qc - 1 as tran_low_t;
                let abs_dqc_low: tran_low_t = abs_qc_low * dqv as tran_low_t >> shift;
                let mut dist_diff_0_0: i64 = 0;
                let mut dist_diff_low_0: i64 = 0;
                if qmatrix.is_null() {
                    let abs_tqc2: i64 = (abs_tqc as i64) << 1;
                    dist_diff_0_0 =
                        abs_dqc as i64 * (abs_dqc as i64 - abs_tqc2) * ((1 as i64) << 2 * shift);
                    dist_diff_low_0 = abs_dqc_low as i64
                        * (abs_dqc_low as i64 - abs_tqc2)
                        * ((1 as i64) << 2 * shift);
                } else {
                    let dist0_0: i64 =
                        get_coeff_dist(abs_tqc, 0 as tran_low_t, shift, qmatrix, ci) as i64;
                    dist_diff_0_0 = get_coeff_dist(abs_tqc, abs_dqc, shift, qmatrix, ci) - dist0_0;
                    dist_diff_low_0 =
                        get_coeff_dist(abs_tqc, abs_dqc_low, shift, qmatrix, ci) - dist0_0;
                }
                let rd_0: i64 = (rate_0 as i64 * rdmult + (1 << 9 >> 1) as i64 >> 9)
                    + dist_diff_0_0 * (1 << RDDIV_BITS) as i64;
                let rd_low_0: i64 = (rate_low_0 as i64 * rdmult + (1 << 9 >> 1) as i64 >> 9)
                    + dist_diff_low_0 * (1 << RDDIV_BITS) as i64;
                if rd_low_0 < rd_0 {
                    let sign: i32 = if qc < 0 as tran_low_t { 1 } else { 0 };
                    *qcoeff.offset(ci as isize) =
                        (-(sign as tran_low_t) ^ abs_qc_low) + sign as tran_low_t;
                    *dqcoeff.offset(ci as isize) =
                        (-(sign as tran_low_t) ^ abs_dqc_low) + sign as tran_low_t;
                    *levels.offset(get_padded_idx(ci, bhl) as isize) =
                        (if abs_qc_low < 127 as tran_low_t {
                            abs_qc_low
                        } else {
                            127 as tran_low_t
                        }) as u8;
                    *accu_rate += rate_low_0;
                    return;
                }
            }
            *accu_rate += rate_0;
        }
    };
}
#[inline(always)]
unsafe extern "C-unwind" fn update_coeff_eob(
    accu_rate: *mut i32,
    accu_dist: *mut i64,
    eob: *mut i32,
    nz_num: *mut i32,
    nz_ci: *mut i32,
    si: i32,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
    bhl: i32,
    width: i32,
    dc_sign_ctx: i32,
    rdmult: i64,
    shift: i32,
    dequant: *const i16,
    scan: *const i16,
    txb_eob_costs: *const LV_MAP_EOB_COST,
    txb_costs: *const LV_MAP_COEFF_COST,
    tcoeff: *const tran_low_t,
    qcoeff: *mut tran_low_t,
    dqcoeff: *mut tran_low_t,
    levels: *mut u8,
    sharpness: i32,
    iqmatrix: *const qm_val_t,
    qmatrix: *const qm_val_t,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(si != *eob - 1) {
        crate::platform::ferrisma_assert_fail(
            b"si != *eob - 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/txb_rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            194 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"update_coeff_eob\0"))
                .as_ptr(),
        );
    } else {
    };
    let ci: i32 = *scan.offset(si as isize) as i32;
    let qc: tran_low_t = *qcoeff.offset(ci as isize);
    let coeff_ctx: i32 = get_lower_levels_ctx(levels, ci, bhl, tx_size, tx_class) as i32;
    if qc == 0 as tran_low_t {
        *accu_rate += (*txb_costs).base_cost[coeff_ctx as usize][0];
    } else {
        let dqv: i32 = get_dqv(dequant, *scan.offset(si as isize) as i32, iqmatrix) as i32;
        let mut lower_level: i32 = 0;
        let abs_qc: tran_low_t = abs(qc as i32) as tran_low_t;
        let tqc: tran_low_t = *tcoeff.offset(ci as isize);
        let dqc: tran_low_t = *dqcoeff.offset(ci as isize);
        let sign: i32 = if qc < 0 as tran_low_t { 1 } else { 0 };
        let mut qc_low: tran_low_t = 0 as tran_low_t;
        let mut dqc_low: tran_low_t = 0 as tran_low_t;
        let mut abs_qc_low: tran_low_t = 0 as tran_low_t;
        let mut rate_low: i32 = 0;
        if abs_qc == 1 as tran_low_t {
            rate_low = (*txb_costs).base_cost[coeff_ctx as usize][0];
        } else {
            get_qc_dqc_low(abs_qc, sign, dqv, shift, &raw mut qc_low, &raw mut dqc_low);
            abs_qc_low = abs_qc - 1 as tran_low_t;
            rate_low = get_coeff_cost_general(
                0,
                ci,
                abs_qc_low,
                sign,
                coeff_ctx,
                dc_sign_ctx,
                txb_costs,
                bhl,
                tx_class,
                levels,
            );
        }
        let mut dist: i64 = 0;
        let mut dist_low: i64 = 0;
        if qmatrix.is_null() {
            let tqc2: i64 = tqc as i64 * 2 as i64;
            dist = dqc as i64 * (dqc as i64 - tqc2) * ((1 as i64) << 2 * shift);
            dist_low = if abs_qc == 1 as tran_low_t {
                0 as i64
            } else {
                dqc_low as i64 * (dqc_low as i64 - tqc2) * ((1 as i64) << 2 * shift)
            };
        } else {
            let dist0: i64 = get_coeff_dist(tqc, 0 as tran_low_t, shift, qmatrix, ci) as i64;
            dist = get_coeff_dist(tqc, dqc, shift, qmatrix, ci) - dist0;
            dist_low = if abs_qc == 1 as tran_low_t {
                0 as i64
            } else {
                get_coeff_dist(tqc, dqc_low, shift, qmatrix, ci) - dist0
            };
        }
        let mut rate: i32 = get_coeff_cost_general(
            0,
            ci,
            abs_qc,
            sign,
            coeff_ctx,
            dc_sign_ctx,
            txb_costs,
            bhl,
            tx_class,
            levels,
        );
        let mut rd: i64 = ((*accu_rate + rate) as i64 * rdmult + (1 << 9 >> 1) as i64 >> 9)
            + (*accu_dist + dist) * (1 << RDDIV_BITS) as i64;
        let rd_low: i64 = ((*accu_rate + rate_low) as i64 * rdmult + (1 << 9 >> 1) as i64 >> 9)
            + (*accu_dist + dist_low) * (1 << RDDIV_BITS) as i64;
        let mut lower_level_new_eob: i32 = 0;
        let new_eob: i32 = si + 1;
        let coeff_ctx_new_eob: i32 = get_lower_levels_ctx_eob(bhl, width, si) as i32;
        let new_eob_cost: i32 = get_eob_cost(new_eob, txb_eob_costs, txb_costs, tx_class) as i32;
        let mut rate_coeff_eob: i32 = new_eob_cost
            + get_coeff_cost_eob(
                ci,
                abs_qc,
                sign,
                coeff_ctx_new_eob,
                dc_sign_ctx,
                txb_costs,
                bhl,
                tx_class,
            );
        let mut dist_new_eob: i64 = dist;
        let mut rd_new_eob: i64 = (rate_coeff_eob as i64 * rdmult + (1 << 9 >> 1) as i64 >> 9)
            + dist_new_eob * (1 << RDDIV_BITS) as i64;
        if abs_qc_low > 0 as tran_low_t {
            let rate_coeff_eob_low: i32 = new_eob_cost
                + get_coeff_cost_eob(
                    ci,
                    abs_qc_low,
                    sign,
                    coeff_ctx_new_eob,
                    dc_sign_ctx,
                    txb_costs,
                    bhl,
                    tx_class,
                ) as i32;
            let dist_new_eob_low: i64 = dist_low;
            let rd_new_eob_low: i64 = (rate_coeff_eob_low as i64 * rdmult + (1 << 9 >> 1) as i64
                >> 9)
                + dist_new_eob_low * (1 << RDDIV_BITS) as i64;
            if rd_new_eob_low < rd_new_eob {
                lower_level_new_eob = 1;
                rd_new_eob = rd_new_eob_low;
                rate_coeff_eob = rate_coeff_eob_low;
                dist_new_eob = dist_new_eob_low;
            }
        }
        let qc_threshold: i32 = if si <= 5 { 2 } else { 1 };
        let allow_lower_qc: i32 = if sharpness != 0 {
            (abs_qc > qc_threshold as tran_low_t) as i32
        } else {
            1
        };
        if allow_lower_qc != 0 {
            if rd_low < rd {
                lower_level = 1;
                rd = rd_low;
                rate = rate_low;
                dist = dist_low;
            }
        }
        if (sharpness == 0 || new_eob >= 5) && rd_new_eob < rd {
            let mut ni: i32 = 0;
            while ni < *nz_num {
                let last_ci: i32 = *nz_ci.offset(ni as isize);
                *levels.offset(get_padded_idx(last_ci, bhl) as isize) = 0 as u8;
                *qcoeff.offset(last_ci as isize) = 0 as tran_low_t;
                *dqcoeff.offset(last_ci as isize) = 0 as tran_low_t;
                ni += 1;
            }
            *eob = new_eob;
            *nz_num = 0;
            *accu_rate = rate_coeff_eob;
            *accu_dist = dist_new_eob;
            lower_level = lower_level_new_eob;
        } else {
            *accu_rate += rate;
            *accu_dist += dist;
        }
        if lower_level != 0 {
            *qcoeff.offset(ci as isize) = qc_low;
            *dqcoeff.offset(ci as isize) = dqc_low;
            *levels.offset(get_padded_idx(ci, bhl) as isize) = (if abs_qc_low < 127 as tran_low_t {
                abs_qc_low
            } else {
                127 as tran_low_t
            }) as u8;
        }
        if *qcoeff.offset(ci as isize) != 0 {
            *nz_ci.offset(*nz_num as isize) = ci;
            *nz_num += 1;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn update_skip(
    accu_rate: *mut i32,
    accu_dist: i64,
    eob: *mut i32,
    nz_num: i32,
    nz_ci: *mut i32,
    rdmult: i64,
    skip_cost: i32,
    non_skip_cost: i32,
    qcoeff: *mut tran_low_t,
    dqcoeff: *mut tran_low_t,
) {
    let rd: i64 = ((*accu_rate + non_skip_cost) as i64 * rdmult + (1 << 9 >> 1) as i64 >> 9)
        + accu_dist * (1 << RDDIV_BITS) as i64;
    let rd_new_eob: i64 =
        (skip_cost as i64 * rdmult + (1 << 9 >> 1) as i64 >> 9) + (0 * (1 << RDDIV_BITS)) as i64;
    if rd_new_eob < rd {
        let mut i: i32 = 0;
        while i < nz_num {
            let ci: i32 = *nz_ci.offset(i as isize);
            *qcoeff.offset(ci as isize) = 0 as tran_low_t;
            *dqcoeff.offset(ci as isize) = 0 as tran_low_t;
            i += 1;
        }
        *accu_rate = 0;
        *eob = 0;
    }
}
unsafe extern "C-unwind" fn get_tx_type_cost(
    x: *const MACROBLOCK,
    xd: *const MACROBLOCKD,
    plane: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    reduced_tx_set_used: i32,
) -> i32 {
    if plane > 0 {
        return 0;
    }
    let square_tx_size: TX_SIZE = txsize_sqr_map[tx_size as usize];
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let is_inter: i32 = is_inter_block(mbmi) as i32;
    let set_type: TxSetType =
        av1_get_ext_tx_set_type(tx_size, is_inter, reduced_tx_set_used) as TxSetType;
    if av1_num_ext_tx_set[set_type as usize] > 1
        && (*xd).lossless[(**((*xd).mi).offset(0)).segment_id() as usize] == 0
    {
        let ext_tx_set: i32 = ext_tx_set_index[is_inter as usize][set_type as usize];
        if is_inter != 0 {
            if ext_tx_set > 0 {
                return (*x).mode_costs.inter_tx_type_costs[ext_tx_set as usize]
                    [square_tx_size as usize][tx_type as usize];
            }
        } else if ext_tx_set > 0 {
            let mut intra_dir: PREDICTION_MODE = 0;
            if (*mbmi).filter_intra_mode_info.use_filter_intra != 0 {
                intra_dir =
                    fimode_to_intradir[(*mbmi).filter_intra_mode_info.filter_intra_mode as usize];
            } else {
                intra_dir = (*mbmi).mode;
            }
            return (*x).mode_costs.intra_tx_type_costs[ext_tx_set as usize]
                [square_tx_size as usize][intra_dir as usize][tx_type as usize];
        }
    }
    return 0;
}
#[inline(always)]
unsafe extern "C-unwind" fn update_coeff_eob_facade(
    accu_rate: *mut i32,
    accu_dist: *mut i64,
    eob: *mut i32,
    nz_num: *mut i32,
    nz_ci: *mut i32,
    si: *mut i32,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
    bhl: i32,
    width: i32,
    dc_sign_ctx: i32,
    rdmult: i64,
    shift: i32,
    dequant: *const i16,
    scan: *const i16,
    txb_eob_costs: *const LV_MAP_EOB_COST,
    txb_costs: *const LV_MAP_COEFF_COST,
    tcoeff: *const tran_low_t,
    qcoeff: *mut tran_low_t,
    dqcoeff: *mut tran_low_t,
    levels: *mut u8,
    sharpness: i32,
    iqmatrix: *const qm_val_t,
    qmatrix: *const qm_val_t,
    max_nz_num: i32,
) {
    while *si >= 0 && *nz_num <= max_nz_num {
        update_coeff_eob(
            accu_rate,
            accu_dist,
            eob,
            nz_num,
            nz_ci,
            *si,
            tx_size,
            tx_class,
            bhl,
            width,
            dc_sign_ctx,
            rdmult,
            shift,
            dequant,
            scan,
            txb_eob_costs,
            txb_costs,
            tcoeff,
            qcoeff,
            dqcoeff,
            levels,
            sharpness,
            iqmatrix,
            qmatrix,
        );
        *si -= 1;
    }
}
#[inline(always)]
unsafe extern "C-unwind" fn update_coeff_simple_facade(
    accu_rate: *mut i32,
    si: *mut i32,
    eob: i32,
    tx_size: TX_SIZE,
    tx_class: TX_CLASS,
    bhl: i32,
    rdmult: i64,
    shift: i32,
    dequant: *const i16,
    scan: *const i16,
    txb_costs: *const LV_MAP_COEFF_COST,
    tcoeff: *const tran_low_t,
    qcoeff: *mut tran_low_t,
    dqcoeff: *mut tran_low_t,
    levels: *mut u8,
    sharpness: i32,
    iqmatrix: *const qm_val_t,
    qmatrix: *const qm_val_t,
) {
    while *si >= 1 {
        update_coeff_simple(
            accu_rate, *si, eob, tx_size, tx_class, bhl, rdmult, shift, dequant, scan, txb_costs,
            tcoeff, qcoeff, dqcoeff, levels, sharpness, iqmatrix, qmatrix,
        );
        *si -= 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_optimize_txb")]
pub unsafe extern "C-unwind" fn av1_optimize_txb(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    txb_ctx: *const TXB_CTX,
    rate_cost: *mut i32,
    sharpness: i32,
) -> i32 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let p: *const macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
    let scan_order: *const SCAN_ORDER = get_scan(tx_size, tx_type);
    let scan: *const i16 = (*scan_order).scan;
    let shift: i32 = av1_get_tx_scale(tx_size) as i32;
    let mut eob: i32 = *((*p).eobs).offset(block as isize) as i32;
    let dequant: *const i16 = (*p).dequant_QTX;
    let iqmatrix: *const qm_val_t =
        av1_get_iqmatrix(&(*cpi).common.quant_params, xd, plane, tx_size, tx_type);
    let qmatrix: *const qm_val_t =
        if (*cpi).oxcf.tune_cfg.dist_metric as u32 == AOM_DIST_METRIC_QM_PSNR as i32 as u32 {
            av1_get_qmatrix(&(*cpi).common.quant_params, xd, plane, tx_size, tx_type)
        } else {
            0 as *const qm_val_t
        };
    let block_offset: i32 = block << 4;
    let qcoeff: *mut tran_low_t = ((*p).qcoeff).offset(block_offset as isize);
    let dqcoeff: *mut tran_low_t = ((*p).dqcoeff).offset(block_offset as isize);
    let tcoeff: *const tran_low_t = ((*p).coeff).offset(block_offset as isize);
    let coeff_costs: *const CoeffCosts = &raw mut (*x).coeff_costs;
    if cfg!(debug_assertions) as i32 != 0 && !(eob > 0) {
        crate::platform::ferrisma_assert_fail(
            b"eob > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/txb_rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            425 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_optimize_txb\0"))
                .as_ptr(),
        );
    } else {
    };
    let cm: *const AV1_COMMON = &(*cpi).common;
    let plane_type: PLANE_TYPE = get_plane_type(plane) as PLANE_TYPE;
    let txs_ctx: TX_SIZE = get_txsize_entropy_ctx(tx_size) as TX_SIZE;
    let tx_class: TX_CLASS = tx_type_to_class[tx_type as usize];
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let bhl: i32 = get_txb_bhl(tx_size) as i32;
    let width: i32 = get_txb_wide(tx_size) as i32;
    let height: i32 = get_txb_high(tx_size) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(height == 1 << bhl) {
        crate::platform::ferrisma_assert_fail(
            b"height == (1 << bhl)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/txb_rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            435 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_optimize_txb\0"))
                .as_ptr(),
        );
    } else {
    };
    let is_inter: i32 = is_inter_block(mbmi) as i32;
    let txb_costs: *const LV_MAP_COEFF_COST = &*(*((*coeff_costs).coeff_costs)
        .as_ptr()
        .offset(txs_ctx as isize))
    .as_ptr()
    .offset(plane_type as isize)
        as *const LV_MAP_COEFF_COST;
    let eob_multi_size: i32 = txsize_log2_minus4[tx_size as usize] as i32;
    let txb_eob_costs: *const LV_MAP_EOB_COST = &*(*((*coeff_costs).eob_costs)
        .as_ptr()
        .offset(eob_multi_size as isize))
    .as_ptr()
    .offset(plane_type as isize)
        as *const LV_MAP_EOB_COST;
    let rshift: i32 = if (*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_IQ as i32 as u32
        || (*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_SSIMULACRA2 as i32 as u32
    {
        7
    } else {
        5
    };
    let trellis_rd_mult: *const [i32; 2] = if (*cpi).sf.tx_sf.use_chroma_trellis_rd_mult != 0 {
        core::ptr::addr_of!(plane_rd_mult_chroma).cast::<[i32; 2]>() as *const [i32; 2]
    } else {
        core::ptr::addr_of!(plane_rd_mult).cast::<[i32; 2]>() as *const [i32; 2]
    };
    let rdmult: i64 = (*x).rdmult as i64
        * (8 - sharpness) as i64
        * ((*trellis_rd_mult.offset(is_inter as isize))[plane_type as usize] << 2 * ((*xd).bd - 8))
            as i64
        + (1 << rshift >> 1) as i64
        >> rshift;
    let mut levels_buf = core::mem::MaybeUninit::<[u8; 1312]>::uninit();
    let levels: *mut u8 = set_levels(levels_buf.as_mut_ptr() as *mut u8, height) as *mut u8;
    if eob > 1 {
        av1_txb_init_levels.expect("non-null function pointer")(qcoeff, width, height, levels);
    }
    let non_skip_cost: i32 = (*txb_costs).txb_skip_cost[(*txb_ctx).txb_skip_ctx as usize][0];
    let skip_cost: i32 = (*txb_costs).txb_skip_cost[(*txb_ctx).txb_skip_ctx as usize][1];
    let eob_cost: i32 = get_eob_cost(eob, txb_eob_costs, txb_costs, tx_class) as i32;
    let mut accu_rate: i32 = eob_cost;
    let mut accu_dist: i64 = 0 as i64;
    let mut si: i32 = eob - 1;
    let ci: i32 = *scan.offset(si as isize) as i32;
    let qc: tran_low_t = *qcoeff.offset(ci as isize);
    let abs_qc: tran_low_t = abs(qc as i32) as tran_low_t;
    let sign: i32 = (qc < 0 as tran_low_t) as i32;
    let max_nz_num: i32 = 2;
    let mut nz_num: i32 = 1;
    let mut nz_ci: [i32; 3] = [ci, 0, 0];
    if abs_qc >= 2 as tran_low_t {
        update_coeff_general(
            &raw mut accu_rate,
            &raw mut accu_dist,
            si,
            eob,
            tx_size,
            tx_class,
            bhl,
            width,
            rdmult,
            shift,
            (*txb_ctx).dc_sign_ctx,
            dequant,
            scan,
            txb_costs,
            tcoeff,
            qcoeff,
            dqcoeff,
            levels,
            iqmatrix,
            qmatrix,
        );
        si -= 1;
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(abs_qc == 1 as tran_low_t) {
            crate::platform::ferrisma_assert_fail(
                b"abs_qc == 1\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/txb_rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                489 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"av1_optimize_txb\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let coeff_ctx: i32 = get_lower_levels_ctx_eob(bhl, width, si) as i32;
        accu_rate += get_coeff_cost_eob(
            ci,
            abs_qc,
            sign,
            coeff_ctx,
            (*txb_ctx).dc_sign_ctx,
            txb_costs,
            bhl,
            tx_class,
        );
        let tqc: tran_low_t = *tcoeff.offset(ci as isize);
        let dqc: tran_low_t = *dqcoeff.offset(ci as isize);
        let dist: i64 = get_coeff_dist(tqc, dqc, shift, qmatrix, ci) as i64;
        let dist0: i64 = get_coeff_dist(tqc, 0 as tran_low_t, shift, qmatrix, ci) as i64;
        accu_dist += dist - dist0;
        si -= 1;
    }
    match tx_class as i32 {
        0 => {
            update_coeff_eob_facade(
                &raw mut accu_rate,
                &raw mut accu_dist,
                &raw mut eob,
                &raw mut nz_num,
                nz_ci.as_mut_ptr(),
                &raw mut si,
                tx_size,
                TX_CLASS_2D as i32 as TX_CLASS,
                bhl,
                width,
                (*txb_ctx).dc_sign_ctx,
                rdmult,
                shift,
                dequant,
                scan,
                txb_eob_costs,
                txb_costs,
                tcoeff,
                qcoeff,
                dqcoeff,
                levels,
                sharpness,
                iqmatrix,
                qmatrix,
                max_nz_num,
            );
        }
        1 => {
            update_coeff_eob_facade(
                &raw mut accu_rate,
                &raw mut accu_dist,
                &raw mut eob,
                &raw mut nz_num,
                nz_ci.as_mut_ptr(),
                &raw mut si,
                tx_size,
                TX_CLASS_HORIZ as i32 as TX_CLASS,
                bhl,
                width,
                (*txb_ctx).dc_sign_ctx,
                rdmult,
                shift,
                dequant,
                scan,
                txb_eob_costs,
                txb_costs,
                tcoeff,
                qcoeff,
                dqcoeff,
                levels,
                sharpness,
                iqmatrix,
                qmatrix,
                max_nz_num,
            );
        }
        2 => {
            update_coeff_eob_facade(
                &raw mut accu_rate,
                &raw mut accu_dist,
                &raw mut eob,
                &raw mut nz_num,
                nz_ci.as_mut_ptr(),
                &raw mut si,
                tx_size,
                TX_CLASS_VERT as i32 as TX_CLASS,
                bhl,
                width,
                (*txb_ctx).dc_sign_ctx,
                rdmult,
                shift,
                dequant,
                scan,
                txb_eob_costs,
                txb_costs,
                tcoeff,
                qcoeff,
                dqcoeff,
                levels,
                sharpness,
                iqmatrix,
                qmatrix,
                max_nz_num,
            );
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"false\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/txb_rdopt.c\0" as *const u8
                        as *const core::ffi::c_char,
                    515 as u32,
                    (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                        *b"av1_optimize_txb\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    if si == -1 && nz_num <= max_nz_num && sharpness == 0 {
        update_skip(
            &raw mut accu_rate,
            accu_dist,
            &raw mut eob,
            nz_num,
            nz_ci.as_mut_ptr(),
            rdmult,
            skip_cost,
            non_skip_cost,
            qcoeff,
            dqcoeff,
        );
    }
    match tx_class as i32 {
        0 => {
            update_coeff_simple_facade(
                &raw mut accu_rate,
                &raw mut si,
                eob,
                tx_size,
                TX_CLASS_2D as i32 as TX_CLASS,
                bhl,
                rdmult,
                shift,
                dequant,
                scan,
                txb_costs,
                tcoeff,
                qcoeff,
                dqcoeff,
                levels,
                sharpness,
                iqmatrix,
                qmatrix,
            );
        }
        1 => {
            update_coeff_simple_facade(
                &raw mut accu_rate,
                &raw mut si,
                eob,
                tx_size,
                TX_CLASS_HORIZ as i32 as TX_CLASS,
                bhl,
                rdmult,
                shift,
                dequant,
                scan,
                txb_costs,
                tcoeff,
                qcoeff,
                dqcoeff,
                levels,
                sharpness,
                iqmatrix,
                qmatrix,
            );
        }
        2 => {
            update_coeff_simple_facade(
                &raw mut accu_rate,
                &raw mut si,
                eob,
                tx_size,
                TX_CLASS_VERT as i32 as TX_CLASS,
                bhl,
                rdmult,
                shift,
                dequant,
                scan,
                txb_costs,
                tcoeff,
                qcoeff,
                dqcoeff,
                levels,
                sharpness,
                iqmatrix,
                qmatrix,
            );
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"false\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/txb_rdopt.c\0" as *const u8
                        as *const core::ffi::c_char,
                    535 as u32,
                    (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                        *b"av1_optimize_txb\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    if si == 0 {
        let mut dummy_dist: i64 = 0 as i64;
        update_coeff_general(
            &raw mut accu_rate,
            &raw mut dummy_dist,
            si,
            eob,
            tx_size,
            tx_class,
            bhl,
            width,
            rdmult,
            shift,
            (*txb_ctx).dc_sign_ctx,
            dequant,
            scan,
            txb_costs,
            tcoeff,
            qcoeff,
            dqcoeff,
            levels,
            iqmatrix,
            qmatrix,
        );
    }
    let tx_type_cost: i32 = get_tx_type_cost(
        x,
        xd,
        plane,
        tx_size,
        tx_type,
        (*cm).features.reduced_tx_set_used as i32,
    ) as i32;
    if eob == 0 {
        accu_rate += skip_cost;
    } else {
        accu_rate += non_skip_cost + tx_type_cost;
    }
    *((*p).eobs).offset(block as isize) = eob as u16;
    *((*p).txb_entropy_ctx).offset(block as isize) = av1_get_txb_entropy_context(
        qcoeff,
        scan_order,
        *((*p).eobs).offset(block as isize) as i32,
    );
    *rate_cost = accu_rate;
    return eob;
}
#[inline(always)]
unsafe extern "C-unwind" fn warehouse_efficients_txb(
    x: *const MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    txb_ctx: *const TXB_CTX,
    p: *const macroblock_plane,
    eob: i32,
    plane_type: PLANE_TYPE,
    coeff_costs: *const LV_MAP_COEFF_COST,
    xd: *const MACROBLOCKD,
    tx_type: TX_TYPE,
    tx_class: TX_CLASS,
    reduced_tx_set_used: i32,
) -> i32 {
    let qcoeff: *const tran_low_t = ((*p).qcoeff).offset((block << 4) as isize);
    let txb_skip_ctx: i32 = (*txb_ctx).txb_skip_ctx;
    let bhl: i32 = get_txb_bhl(tx_size) as i32;
    let width: i32 = get_txb_wide(tx_size) as i32;
    let height: i32 = get_txb_high(tx_size) as i32;
    let scan_order: *const SCAN_ORDER = get_scan(tx_size, tx_type) as *const SCAN_ORDER;
    let scan: *const i16 = (*scan_order).scan;
    let mut levels_buf = core::mem::MaybeUninit::<[u8; 1312]>::uninit();
    let levels: *mut u8 = set_levels(levels_buf.as_mut_ptr() as *mut u8, height) as *mut u8;
    let mut coeff_contexts =
        crate::platform::Aligned16(core::mem::MaybeUninit::<[i8; 4096]>::uninit());
    let eob_multi_size: i32 = txsize_log2_minus4[tx_size as usize] as i32;
    let eob_costs: *const LV_MAP_EOB_COST = &*(*((*x).coeff_costs.eob_costs)
        .as_ptr()
        .offset(eob_multi_size as isize))
    .as_ptr()
    .offset(plane_type as isize)
        as *const LV_MAP_EOB_COST;
    let mut cost: i32 = (*coeff_costs).txb_skip_cost[txb_skip_ctx as usize][0];
    if eob > 1 {
        av1_txb_init_levels.expect("non-null function pointer")(qcoeff, width, height, levels);
    }
    cost += get_tx_type_cost(x, xd, plane, tx_size, tx_type, reduced_tx_set_used);
    cost += get_eob_cost(eob, eob_costs, coeff_costs, tx_class);
    av1_get_nz_map_contexts.expect("non-null function pointer")(
        levels,
        scan,
        eob,
        tx_size,
        tx_class,
        coeff_contexts.0.as_mut_ptr() as *mut i8,
    );
    let lps_cost: *const [i32; 26] = ((*coeff_costs).lps_cost).as_ptr() as *const [i32; 26];
    let mut c: i32 = eob - 1;
    let pos: i32 = *scan.offset(c as isize) as i32;
    let v: tran_low_t = *qcoeff.offset(pos as isize);
    if v != 0 {
        let sign: i32 = if v < 0 as tran_low_t { -1 } else { 0 };
        let level: i32 = (v as i32 ^ sign) - sign;
        let coeff_ctx: i32 = *(coeff_contexts.0.as_ptr() as *const i8).offset(pos as isize) as i32;
        cost += (*coeff_costs).base_eob_cost[coeff_ctx as usize]
            [((if level < 3 { level } else { 3 }) - 1) as usize];
        if level > NUM_BASE_LEVELS {
            let ctx: i32 = get_br_ctx_eob(pos, bhl, tx_class) as i32;
            cost += get_br_cost(
                level as tran_low_t,
                (*lps_cost.offset(ctx as isize)).as_ptr(),
            );
        }
        if c != 0 {
            cost += 1 * (1 << AV1_PROB_COST_SHIFT);
        } else {
            let sign01: i32 = (sign ^ sign) - sign;
            let dc_sign_ctx: i32 = (*txb_ctx).dc_sign_ctx;
            cost += (*coeff_costs).dc_sign_cost[dc_sign_ctx as usize][sign01 as usize];
            return cost;
        }
    }
    let base_cost: *const [i32; 8] = ((*coeff_costs).base_cost).as_ptr() as *const [i32; 8];
    c = eob - 2;
    while c >= 1 {
        let pos_0: i32 = *scan.offset(c as isize) as i32;
        let coeff_ctx_0: i32 =
            *(coeff_contexts.0.as_ptr() as *const i8).offset(pos_0 as isize) as i32;
        let v_0: tran_low_t = *qcoeff.offset(pos_0 as isize);
        if v_0 == 0 {
            cost += (*base_cost.offset(coeff_ctx_0 as isize))[0];
        } else {
            let level_0: i32 = abs(v_0 as i32) as i32;
            cost += (*base_cost.offset(coeff_ctx_0 as isize))
                [(if level_0 < 3 { level_0 } else { 3 }) as usize];
            cost += 1 * (1 << AV1_PROB_COST_SHIFT);
            if level_0 > NUM_BASE_LEVELS {
                let ctx_0: i32 = get_br_ctx(levels, pos_0, bhl, tx_class) as i32;
                cost += get_br_cost(
                    level_0 as tran_low_t,
                    (*lps_cost.offset(ctx_0 as isize)).as_ptr(),
                );
            }
        }
        c -= 1;
    }
    let pos_1: i32 = *scan.offset(c as isize) as i32;
    let v_1: tran_low_t = *qcoeff.offset(pos_1 as isize);
    let coeff_ctx_1: i32 = *(coeff_contexts.0.as_ptr() as *const i8).offset(pos_1 as isize) as i32;
    if v_1 == 0 {
        cost += (*base_cost.offset(coeff_ctx_1 as isize))[0];
    } else {
        let sign_0: i32 = if v_1 < 0 as tran_low_t { -1 } else { 0 };
        let level_1: i32 = (v_1 as i32 ^ sign_0) - sign_0;
        cost += (*base_cost.offset(coeff_ctx_1 as isize))
            [(if level_1 < 3 { level_1 } else { 3 }) as usize];
        let sign01_0: i32 = (sign_0 ^ sign_0) - sign_0;
        let dc_sign_ctx_0: i32 = (*txb_ctx).dc_sign_ctx;
        cost += (*coeff_costs).dc_sign_cost[dc_sign_ctx_0 as usize][sign01_0 as usize];
        if level_1 > NUM_BASE_LEVELS {
            let ctx_1: i32 = get_br_ctx(levels, pos_1, bhl, tx_class) as i32;
            cost += get_br_cost(
                level_1 as tran_low_t,
                (*lps_cost.offset(ctx_1 as isize)).as_ptr(),
            );
        }
    }
    return cost;
}
unsafe extern "C-unwind" fn av1_cost_coeffs_txb_estimate(
    x: *const MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(plane == 0) {
        crate::platform::ferrisma_assert_fail(
            b"plane == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/txb_rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            694 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"av1_cost_coeffs_txb_estimate\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut cost: i32 = 0;
    let p: *const macroblock_plane =
        &*((*x).plane).as_ptr().offset(plane as isize) as *const macroblock_plane;
    let scan_order: *const SCAN_ORDER = get_scan(tx_size, tx_type);
    let scan: *const i16 = (*scan_order).scan;
    let qcoeff: *mut tran_low_t = ((*p).qcoeff).offset((block << 4) as isize);
    let eob: i32 = *((*p).eobs).offset(block as isize) as i32;
    let mut c: i32 = eob - 1;
    let pos: i32 = *scan.offset(c as isize) as i32;
    let v: tran_low_t = abs(*qcoeff.offset(pos as isize)) as tran_low_t - 1 as tran_low_t;
    cost += (v << AV1_PROB_COST_SHIFT + 2) as i32;
    c = eob - 2;
    while c >= 0 {
        let pos_0: i32 = *scan.offset(c as isize) as i32;
        let v_0: tran_low_t = abs(*qcoeff.offset(pos_0 as isize)) as tran_low_t;
        let idx: i32 = if v_0 < 14 as tran_low_t {
            v_0 as i32
        } else {
            14
        };
        cost += costLUT[idx as usize];
        c -= 1;
    }
    cost += (const_term + loge_par) * (eob - 1);
    return cost;
}
#[inline(always)]
unsafe extern "C-unwind" fn warehouse_efficients_txb_laplacian(
    x: *const MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    txb_ctx: *const TXB_CTX,
    eob: i32,
    plane_type: PLANE_TYPE,
    coeff_costs: *const LV_MAP_COEFF_COST,
    xd: *const MACROBLOCKD,
    tx_type: TX_TYPE,
    tx_class: TX_CLASS,
    reduced_tx_set_used: i32,
) -> i32 {
    let txb_skip_ctx: i32 = (*txb_ctx).txb_skip_ctx;
    let eob_multi_size: i32 = txsize_log2_minus4[tx_size as usize] as i32;
    let eob_costs: *const LV_MAP_EOB_COST = &*(*((*x).coeff_costs.eob_costs)
        .as_ptr()
        .offset(eob_multi_size as isize))
    .as_ptr()
    .offset(plane_type as isize)
        as *const LV_MAP_EOB_COST;
    let mut cost: i32 = (*coeff_costs).txb_skip_cost[txb_skip_ctx as usize][0];
    cost += get_tx_type_cost(x, xd, plane, tx_size, tx_type, reduced_tx_set_used);
    cost += get_eob_cost(eob, eob_costs, coeff_costs, tx_class);
    cost += av1_cost_coeffs_txb_estimate(x, plane, block, tx_size, tx_type);
    return cost;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_cost_coeffs_txb")]
pub unsafe extern "C-unwind" fn av1_cost_coeffs_txb(
    x: *const MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    txb_ctx: *const TXB_CTX,
    reduced_tx_set_used: i32,
) -> i32 {
    let p: *const macroblock_plane =
        &*((*x).plane).as_ptr().offset(plane as isize) as *const macroblock_plane;
    let eob: i32 = *((*p).eobs).offset(block as isize) as i32;
    let txs_ctx: TX_SIZE = get_txsize_entropy_ctx(tx_size) as TX_SIZE;
    let plane_type: PLANE_TYPE = get_plane_type(plane) as PLANE_TYPE;
    let coeff_costs: *const LV_MAP_COEFF_COST = &*(*((*x).coeff_costs.coeff_costs)
        .as_ptr()
        .offset(txs_ctx as isize))
    .as_ptr()
    .offset(plane_type as isize)
        as *const LV_MAP_COEFF_COST;
    if eob == 0 {
        return (*coeff_costs).txb_skip_cost[(*txb_ctx).txb_skip_ctx as usize][1];
    }
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let tx_class: TX_CLASS = tx_type_to_class[tx_type as usize];
    match tx_class as i32 {
        0 => {
            return warehouse_efficients_txb(
                x,
                plane,
                block,
                tx_size,
                txb_ctx,
                p,
                eob,
                plane_type,
                coeff_costs,
                xd,
                tx_type,
                TX_CLASS_2D as i32 as TX_CLASS,
                reduced_tx_set_used,
            );
        }
        2 => {
            return warehouse_efficients_txb(
                x,
                plane,
                block,
                tx_size,
                txb_ctx,
                p,
                eob,
                plane_type,
                coeff_costs,
                xd,
                tx_type,
                TX_CLASS_VERT as i32 as TX_CLASS,
                reduced_tx_set_used,
            );
        }
        1 => {
            return warehouse_efficients_txb(
                x,
                plane,
                block,
                tx_size,
                txb_ctx,
                p,
                eob,
                plane_type,
                coeff_costs,
                xd,
                tx_type,
                TX_CLASS_HORIZ as i32 as TX_CLASS,
                reduced_tx_set_used,
            );
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid TX_CLASS\"\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/txb_rdopt.c\0" as *const u8
                        as *const core::ffi::c_char,
                    781 as u32,
                    (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                        *b"av1_cost_coeffs_txb\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return 0;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cost_coeffs_txb_laplacian"
)]
pub unsafe extern "C-unwind" fn av1_cost_coeffs_txb_laplacian(
    x: *const MACROBLOCK,
    plane: i32,
    block: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    txb_ctx: *const TXB_CTX,
    reduced_tx_set_used: i32,
    adjust_eob: i32,
) -> i32 {
    let p: *const macroblock_plane =
        &*((*x).plane).as_ptr().offset(plane as isize) as *const macroblock_plane;
    let mut eob: i32 = *((*p).eobs).offset(block as isize) as i32;
    if adjust_eob != 0 {
        let scan_order: *const SCAN_ORDER = get_scan(tx_size, tx_type);
        let scan: *const i16 = (*scan_order).scan;
        let tcoeff: *mut tran_low_t = ((*p).coeff).offset((block << 4) as isize);
        let qcoeff: *mut tran_low_t = ((*p).qcoeff).offset((block << 4) as isize);
        let dqcoeff: *mut tran_low_t = ((*p).dqcoeff).offset((block << 4) as isize);
        update_coeff_eob_fast(
            &raw mut eob,
            av1_get_tx_scale(tx_size),
            (*p).dequant_QTX,
            scan,
            tcoeff,
            qcoeff,
            dqcoeff,
        );
        *((*p).eobs).offset(block as isize) = eob as u16;
    }
    let txs_ctx: TX_SIZE = get_txsize_entropy_ctx(tx_size) as TX_SIZE;
    let plane_type: PLANE_TYPE = get_plane_type(plane) as PLANE_TYPE;
    let coeff_costs: *const LV_MAP_COEFF_COST = &*(*((*x).coeff_costs.coeff_costs)
        .as_ptr()
        .offset(txs_ctx as isize))
    .as_ptr()
    .offset(plane_type as isize)
        as *const LV_MAP_COEFF_COST;
    if eob == 0 {
        return (*coeff_costs).txb_skip_cost[(*txb_ctx).txb_skip_ctx as usize][1];
    }
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let tx_class: TX_CLASS = tx_type_to_class[tx_type as usize];
    return warehouse_efficients_txb_laplacian(
        x,
        plane,
        block,
        tx_size,
        txb_ctx,
        eob,
        plane_type,
        coeff_costs,
        xd,
        tx_type,
        tx_class,
        reduced_tx_set_used,
    );
}
