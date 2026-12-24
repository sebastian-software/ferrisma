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

// Ported from upstream/aom/av1/encoder/av1_fwd_txfm2d.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::common::av1_rtcd::av1_round_shift_array;
use crate::av1::common::av1_txfm::{av1_txfm_stage_num_list, av1_txfm_type_ls};
use crate::av1::encoder::av1_fwd_txfm1d::{
    av1_fadst16, av1_fadst4, av1_fadst8, av1_fdct16, av1_fdct32, av1_fdct4, av1_fdct64, av1_fdct8,
    av1_fidentity16_c, av1_fidentity32_c, av1_fidentity4_c, av1_fidentity8_c,
};
use crate::types::*;
use libc::{abs, memcpy, memset};

static vtx_tab: [TX_TYPE_1D; 16] = [
    DCT_1D as i32 as TX_TYPE_1D,
    ADST_1D as i32 as TX_TYPE_1D,
    DCT_1D as i32 as TX_TYPE_1D,
    ADST_1D as i32 as TX_TYPE_1D,
    FLIPADST_1D as i32 as TX_TYPE_1D,
    DCT_1D as i32 as TX_TYPE_1D,
    FLIPADST_1D as i32 as TX_TYPE_1D,
    ADST_1D as i32 as TX_TYPE_1D,
    FLIPADST_1D as i32 as TX_TYPE_1D,
    IDTX_1D as i32 as TX_TYPE_1D,
    DCT_1D as i32 as TX_TYPE_1D,
    IDTX_1D as i32 as TX_TYPE_1D,
    ADST_1D as i32 as TX_TYPE_1D,
    IDTX_1D as i32 as TX_TYPE_1D,
    FLIPADST_1D as i32 as TX_TYPE_1D,
    IDTX_1D as i32 as TX_TYPE_1D,
];
static htx_tab: [TX_TYPE_1D; 16] = [
    DCT_1D as i32 as TX_TYPE_1D,
    DCT_1D as i32 as TX_TYPE_1D,
    ADST_1D as i32 as TX_TYPE_1D,
    ADST_1D as i32 as TX_TYPE_1D,
    DCT_1D as i32 as TX_TYPE_1D,
    FLIPADST_1D as i32 as TX_TYPE_1D,
    FLIPADST_1D as i32 as TX_TYPE_1D,
    FLIPADST_1D as i32 as TX_TYPE_1D,
    ADST_1D as i32 as TX_TYPE_1D,
    IDTX_1D as i32 as TX_TYPE_1D,
    IDTX_1D as i32 as TX_TYPE_1D,
    DCT_1D as i32 as TX_TYPE_1D,
    IDTX_1D as i32 as TX_TYPE_1D,
    ADST_1D as i32 as TX_TYPE_1D,
    IDTX_1D as i32 as TX_TYPE_1D,
    FLIPADST_1D as i32 as TX_TYPE_1D,
];
static tx_size_wide: [i32; 19] = [
    4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64,
];
static tx_size_high: [i32; 19] = [
    4, 8, 16, 32, 64, 8, 4, 16, 8, 32, 16, 64, 32, 16, 4, 32, 8, 64, 16,
];
static tx_size_wide_log2: [i32; 19] = [2, 3, 4, 5, 6, 2, 3, 3, 4, 4, 5, 5, 6, 2, 4, 3, 5, 4, 6];
static tx_size_high_log2: [i32; 19] = [2, 3, 4, 5, 6, 3, 2, 4, 3, 5, 4, 6, 5, 4, 2, 5, 3, 6, 4];
static NewSqrt2: i32 = 5793;
#[inline]
unsafe extern "C-unwind" fn round_shift(value: i64, bit: i32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(bit >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"bit >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_txfm.h\0" as *const u8 as *const core::ffi::c_char,
            119 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"round_shift\0"))
                .as_ptr(),
        );
    } else {
    };
    return (value + ((1 as i64) << bit - 1) >> bit) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_flip_cfg(tx_type: TX_TYPE, ud_flip: *mut i32, lr_flip: *mut i32) {
    match tx_type as i32 {
        0 | 1 | 2 | 3 => {
            *ud_flip = 0;
            *lr_flip = 0;
        }
        9 | 10 | 11 | 12 | 13 => {
            *ud_flip = 0;
            *lr_flip = 0;
        }
        4 | 8 | 14 => {
            *ud_flip = 1;
            *lr_flip = 0;
        }
        5 | 7 | 15 => {
            *ud_flip = 0;
            *lr_flip = 1;
        }
        6 => {
            *ud_flip = 1;
            *lr_flip = 1;
        }
        _ => {
            *ud_flip = 0;
            *lr_flip = 0;
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_txfm.h\0" as *const u8
                        as *const core::ffi::c_char,
                    244 as u32,
                    (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                        *b"get_flip_cfg\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn set_flip_cfg(tx_type: TX_TYPE, cfg: *mut TXFM_2D_FLIP_CFG) {
    get_flip_cfg(tx_type, &raw mut (*cfg).ud_flip, &raw mut (*cfg).lr_flip);
}
#[inline]
unsafe extern "C-unwind" fn get_rect_tx_log_ratio(col: i32, row: i32) -> i32 {
    if col == row {
        return 0;
    }
    if col > row {
        if col == row * 2 {
            return 1;
        }
        if col == row * 4 {
            return 2;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"Unsupported transform size\"\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_txfm.h\0" as *const u8 as *const core::ffi::c_char,
                259 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"get_rect_tx_log_ratio\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    } else {
        if row == col * 2 {
            return -1;
        }
        if row == col * 4 {
            return -2;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"Unsupported transform size\"\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_txfm.h\0" as *const u8 as *const core::ffi::c_char,
                263 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"get_rect_tx_log_ratio\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    return 0;
}
#[inline]
extern "C-unwind" fn get_txw_idx(tx_size: TX_SIZE) -> i32 {
    return tx_size_wide_log2[tx_size as usize] - tx_size_wide_log2[0];
}
#[inline]
extern "C-unwind" fn get_txh_idx(tx_size: TX_SIZE) -> i32 {
    return tx_size_high_log2[tx_size as usize] - tx_size_high_log2[0];
}
#[inline]
unsafe extern "C-unwind" fn fwd_txfm_type_to_func(txfm_type: TXFM_TYPE) -> TxfmFunc {
    match txfm_type as i32 {
        0 => {
            return Some(av1_fdct4);
        }
        1 => {
            return Some(av1_fdct8);
        }
        2 => {
            return Some(av1_fdct16);
        }
        3 => {
            return Some(av1_fdct32);
        }
        4 => {
            return Some(av1_fdct64);
        }
        5 => {
            return Some(av1_fadst4);
        }
        6 => {
            return Some(av1_fadst8);
        }
        7 => {
            return Some(av1_fadst16);
        }
        8 => {
            return Some(av1_fidentity4_c);
        }
        9 => {
            return Some(av1_fidentity8_c);
        }
        10 => {
            return Some(av1_fidentity16_c);
        }
        11 => {
            return Some(av1_fidentity32_c);
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/av1_fwd_txfm2d.c\0" as *const u8
                        as *const core::ffi::c_char,
                    37 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"fwd_txfm_type_to_func\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return None;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_gen_fwd_stage_range"
)]
pub unsafe extern "C-unwind" fn av1_gen_fwd_stage_range(
    stage_range_col: *mut i8,
    stage_range_row: *mut i8,
    cfg: *const TXFM_2D_FLIP_CFG,
    bd: i32,
) {
    let shift: *const i8 = (*cfg).shift;
    let mut i: i32 = 0;
    while i < (*cfg).stage_num_col && i < MAX_TXFM_STAGE_NUM {
        *stage_range_col.offset(i as isize) =
            ((*cfg).stage_range_col[i as usize] as i32 + *shift.offset(0) as i32 + bd + 1) as i8;
        i += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < (*cfg).stage_num_row && i_0 < MAX_TXFM_STAGE_NUM {
        *stage_range_row.offset(i_0 as isize) = ((*cfg).stage_range_row[i_0 as usize] as i32
            + *shift.offset(0) as i32
            + *shift.offset(1) as i32
            + bd
            + 1) as i8;
        i_0 += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn fwd_txfm2d_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    cfg: *const TXFM_2D_FLIP_CFG,
    buf: *mut i32,
    bd: i32,
) {
    let mut c: i32 = 0;
    let mut r: i32 = 0;
    let txfm_size_col: i32 = tx_size_wide[(*cfg).tx_size as usize];
    let txfm_size_row: i32 = tx_size_high[(*cfg).tx_size as usize];
    let shift: *const i8 = (*cfg).shift;
    let rect_type: i32 = get_rect_tx_log_ratio(txfm_size_col, txfm_size_row) as i32;
    let mut stage_range_col: [i8; 12] = [0; 12];
    let mut stage_range_row: [i8; 12] = [0; 12];
    if cfg!(debug_assertions) as i32 != 0 && !((*cfg).stage_num_col <= 12) {
        crate::platform::ferrisma_assert_fail(
            b"cfg->stage_num_col <= MAX_TXFM_STAGE_NUM\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/av1_fwd_txfm2d.c\0" as *const u8 as *const core::ffi::c_char,
            73 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"fwd_txfm2d_c\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*cfg).stage_num_row <= 12) {
        crate::platform::ferrisma_assert_fail(
            b"cfg->stage_num_row <= MAX_TXFM_STAGE_NUM\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/av1_fwd_txfm2d.c\0" as *const u8 as *const core::ffi::c_char,
            74 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"fwd_txfm2d_c\0"))
                .as_ptr(),
        );
    } else {
    };
    av1_gen_fwd_stage_range(
        stage_range_col.as_mut_ptr(),
        stage_range_row.as_mut_ptr(),
        cfg,
        bd,
    );
    let cos_bit_col: i8 = (*cfg).cos_bit_col;
    let cos_bit_row: i8 = (*cfg).cos_bit_row;
    let txfm_func_col: TxfmFunc = fwd_txfm_type_to_func((*cfg).txfm_type_col) as TxfmFunc;
    let txfm_func_row: TxfmFunc = fwd_txfm_type_to_func((*cfg).txfm_type_row) as TxfmFunc;
    let temp_in: *mut i32 = output;
    let temp_out: *mut i32 = output.offset(txfm_size_row as isize);
    c = 0;
    while c < txfm_size_col {
        if (*cfg).ud_flip == 0 {
            r = 0;
            while r < txfm_size_row {
                *temp_in.offset(r as isize) = *input.offset((r * stride + c) as isize) as i32;
                r += 1;
            }
        } else {
            r = 0;
            while r < txfm_size_row {
                *temp_in.offset(r as isize) =
                    *input.offset(((txfm_size_row - r - 1) * stride + c) as isize) as i32;
                r += 1;
            }
        }
        av1_round_shift_array.expect("non-null function pointer")(
            temp_in,
            txfm_size_row,
            -(*shift.offset(0) as i32),
        );
        txfm_func_col.expect("non-null function pointer")(
            temp_in,
            temp_out,
            cos_bit_col,
            stage_range_col.as_mut_ptr(),
        );
        av1_round_shift_array.expect("non-null function pointer")(
            temp_out,
            txfm_size_row,
            -(*shift.offset(1) as i32),
        );
        if (*cfg).lr_flip == 0 {
            r = 0;
            while r < txfm_size_row {
                *buf.offset((r * txfm_size_col + c) as isize) = *temp_out.offset(r as isize);
                r += 1;
            }
        } else {
            r = 0;
            while r < txfm_size_row {
                *buf.offset((r * txfm_size_col + (txfm_size_col - c - 1)) as isize) =
                    *temp_out.offset(r as isize);
                r += 1;
            }
        }
        c += 1;
    }
    let mut row_buffer: crate::platform::Aligned16<[i32; 64]> = crate::platform::Aligned16([0; 64]);
    r = 0;
    while r < txfm_size_row {
        txfm_func_row.expect("non-null function pointer")(
            buf.offset((r * txfm_size_col) as isize),
            row_buffer.0.as_mut_ptr(),
            cos_bit_row,
            stage_range_row.as_mut_ptr(),
        );
        av1_round_shift_array.expect("non-null function pointer")(
            row_buffer.0.as_mut_ptr(),
            txfm_size_col,
            -(*shift.offset(2) as i32),
        );
        if abs(rect_type) == 1 {
            c = 0;
            while c < txfm_size_col {
                row_buffer.0[c as usize] = round_shift(
                    row_buffer.0[c as usize] as i64 * NewSqrt2 as i64,
                    NewSqrt2Bits as i32,
                );
                c += 1;
            }
        }
        c = 0;
        while c < txfm_size_col {
            *output.offset((c * txfm_size_row + r) as isize) = row_buffer.0[c as usize];
            c += 1;
        }
        r += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_4x8_c")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_4x8_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 32]> = crate::platform::Aligned32([0; 32]);
    let mut cfg: TXFM_2D_FLIP_CFG = TXFM_2D_FLIP_CFG {
        tx_size: 0,
        ud_flip: 0,
        lr_flip: 0,
        shift: 0 as *const i8,
        cos_bit_col: 0,
        cos_bit_row: 0,
        stage_range_col: [0; 12],
        stage_range_row: [0; 12],
        txfm_type_col: 0,
        txfm_type_row: 0,
        stage_num_col: 0,
        stage_num_row: 0,
    };
    av1_get_fwd_txfm_cfg(tx_type, TX_4X8 as i32 as TX_SIZE, &raw mut cfg);
    fwd_txfm2d_c(
        input,
        output,
        stride,
        &raw mut cfg,
        txfm_buf.0.as_mut_ptr(),
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_8x4_c")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x4_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: [i32; 32] = [0; 32];
    let mut cfg: TXFM_2D_FLIP_CFG = TXFM_2D_FLIP_CFG {
        tx_size: 0,
        ud_flip: 0,
        lr_flip: 0,
        shift: 0 as *const i8,
        cos_bit_col: 0,
        cos_bit_row: 0,
        stage_range_col: [0; 12],
        stage_range_row: [0; 12],
        txfm_type_col: 0,
        txfm_type_row: 0,
        stage_num_col: 0,
        stage_num_row: 0,
    };
    av1_get_fwd_txfm_cfg(tx_type, TX_8X4 as i32 as TX_SIZE, &raw mut cfg);
    fwd_txfm2d_c(
        input,
        output,
        stride,
        &raw mut cfg,
        txfm_buf.as_mut_ptr(),
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_8x16_c")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x16_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 128]> = crate::platform::Aligned32([0; 128]);
    let mut cfg: TXFM_2D_FLIP_CFG = TXFM_2D_FLIP_CFG {
        tx_size: 0,
        ud_flip: 0,
        lr_flip: 0,
        shift: 0 as *const i8,
        cos_bit_col: 0,
        cos_bit_row: 0,
        stage_range_col: [0; 12],
        stage_range_row: [0; 12],
        txfm_type_col: 0,
        txfm_type_row: 0,
        stage_num_col: 0,
        stage_num_row: 0,
    };
    av1_get_fwd_txfm_cfg(tx_type, TX_8X16 as i32 as TX_SIZE, &raw mut cfg);
    fwd_txfm2d_c(
        input,
        output,
        stride,
        &raw mut cfg,
        txfm_buf.0.as_mut_ptr(),
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_16x8_c")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x8_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: [i32; 128] = [0; 128];
    let mut cfg: TXFM_2D_FLIP_CFG = TXFM_2D_FLIP_CFG {
        tx_size: 0,
        ud_flip: 0,
        lr_flip: 0,
        shift: 0 as *const i8,
        cos_bit_col: 0,
        cos_bit_row: 0,
        stage_range_col: [0; 12],
        stage_range_row: [0; 12],
        txfm_type_col: 0,
        txfm_type_row: 0,
        stage_num_col: 0,
        stage_num_row: 0,
    };
    av1_get_fwd_txfm_cfg(tx_type, TX_16X8 as i32 as TX_SIZE, &raw mut cfg);
    fwd_txfm2d_c(
        input,
        output,
        stride,
        &raw mut cfg,
        txfm_buf.as_mut_ptr(),
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_fwd_txfm2d_16x32_c"
)]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x32_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 512]> = crate::platform::Aligned32([0; 512]);
    let mut cfg: TXFM_2D_FLIP_CFG = TXFM_2D_FLIP_CFG {
        tx_size: 0,
        ud_flip: 0,
        lr_flip: 0,
        shift: 0 as *const i8,
        cos_bit_col: 0,
        cos_bit_row: 0,
        stage_range_col: [0; 12],
        stage_range_row: [0; 12],
        txfm_type_col: 0,
        txfm_type_row: 0,
        stage_num_col: 0,
        stage_num_row: 0,
    };
    av1_get_fwd_txfm_cfg(tx_type, TX_16X32 as i32 as TX_SIZE, &raw mut cfg);
    fwd_txfm2d_c(
        input,
        output,
        stride,
        &raw mut cfg,
        txfm_buf.0.as_mut_ptr(),
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_fwd_txfm2d_32x16_c"
)]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x16_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: [i32; 512] = [0; 512];
    let mut cfg: TXFM_2D_FLIP_CFG = TXFM_2D_FLIP_CFG {
        tx_size: 0,
        ud_flip: 0,
        lr_flip: 0,
        shift: 0 as *const i8,
        cos_bit_col: 0,
        cos_bit_row: 0,
        stage_range_col: [0; 12],
        stage_range_row: [0; 12],
        txfm_type_col: 0,
        txfm_type_row: 0,
        stage_num_col: 0,
        stage_num_row: 0,
    };
    av1_get_fwd_txfm_cfg(tx_type, TX_32X16 as i32 as TX_SIZE, &raw mut cfg);
    fwd_txfm2d_c(
        input,
        output,
        stride,
        &raw mut cfg,
        txfm_buf.as_mut_ptr(),
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_4x16_c")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_4x16_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 64]> = crate::platform::Aligned32([0; 64]);
    let mut cfg: TXFM_2D_FLIP_CFG = TXFM_2D_FLIP_CFG {
        tx_size: 0,
        ud_flip: 0,
        lr_flip: 0,
        shift: 0 as *const i8,
        cos_bit_col: 0,
        cos_bit_row: 0,
        stage_range_col: [0; 12],
        stage_range_row: [0; 12],
        txfm_type_col: 0,
        txfm_type_row: 0,
        stage_num_col: 0,
        stage_num_row: 0,
    };
    av1_get_fwd_txfm_cfg(tx_type, TX_4X16 as i32 as TX_SIZE, &raw mut cfg);
    fwd_txfm2d_c(
        input,
        output,
        stride,
        &raw mut cfg,
        txfm_buf.0.as_mut_ptr(),
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_16x4_c")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x4_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: [i32; 64] = [0; 64];
    let mut cfg: TXFM_2D_FLIP_CFG = TXFM_2D_FLIP_CFG {
        tx_size: 0,
        ud_flip: 0,
        lr_flip: 0,
        shift: 0 as *const i8,
        cos_bit_col: 0,
        cos_bit_row: 0,
        stage_range_col: [0; 12],
        stage_range_row: [0; 12],
        txfm_type_col: 0,
        txfm_type_row: 0,
        stage_num_col: 0,
        stage_num_row: 0,
    };
    av1_get_fwd_txfm_cfg(tx_type, TX_16X4 as i32 as TX_SIZE, &raw mut cfg);
    fwd_txfm2d_c(
        input,
        output,
        stride,
        &raw mut cfg,
        txfm_buf.as_mut_ptr(),
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_8x32_c")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x32_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 256]> = crate::platform::Aligned32([0; 256]);
    let mut cfg: TXFM_2D_FLIP_CFG = TXFM_2D_FLIP_CFG {
        tx_size: 0,
        ud_flip: 0,
        lr_flip: 0,
        shift: 0 as *const i8,
        cos_bit_col: 0,
        cos_bit_row: 0,
        stage_range_col: [0; 12],
        stage_range_row: [0; 12],
        txfm_type_col: 0,
        txfm_type_row: 0,
        stage_num_col: 0,
        stage_num_row: 0,
    };
    av1_get_fwd_txfm_cfg(tx_type, TX_8X32 as i32 as TX_SIZE, &raw mut cfg);
    fwd_txfm2d_c(
        input,
        output,
        stride,
        &raw mut cfg,
        txfm_buf.0.as_mut_ptr(),
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_32x8_c")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x8_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: [i32; 256] = [0; 256];
    let mut cfg: TXFM_2D_FLIP_CFG = TXFM_2D_FLIP_CFG {
        tx_size: 0,
        ud_flip: 0,
        lr_flip: 0,
        shift: 0 as *const i8,
        cos_bit_col: 0,
        cos_bit_row: 0,
        stage_range_col: [0; 12],
        stage_range_row: [0; 12],
        txfm_type_col: 0,
        txfm_type_row: 0,
        stage_num_col: 0,
        stage_num_row: 0,
    };
    av1_get_fwd_txfm_cfg(tx_type, TX_32X8 as i32 as TX_SIZE, &raw mut cfg);
    fwd_txfm2d_c(
        input,
        output,
        stride,
        &raw mut cfg,
        txfm_buf.as_mut_ptr(),
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_4x4_c")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_4x4_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: [i32; 16] = [0; 16];
    let mut cfg: TXFM_2D_FLIP_CFG = TXFM_2D_FLIP_CFG {
        tx_size: 0,
        ud_flip: 0,
        lr_flip: 0,
        shift: 0 as *const i8,
        cos_bit_col: 0,
        cos_bit_row: 0,
        stage_range_col: [0; 12],
        stage_range_row: [0; 12],
        txfm_type_col: 0,
        txfm_type_row: 0,
        stage_num_col: 0,
        stage_num_row: 0,
    };
    av1_get_fwd_txfm_cfg(tx_type, TX_4X4 as i32 as TX_SIZE, &raw mut cfg);
    fwd_txfm2d_c(
        input,
        output,
        stride,
        &raw mut cfg,
        txfm_buf.as_mut_ptr(),
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm2d_8x8_c")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x8_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: [i32; 64] = [0; 64];
    let mut cfg: TXFM_2D_FLIP_CFG = TXFM_2D_FLIP_CFG {
        tx_size: 0,
        ud_flip: 0,
        lr_flip: 0,
        shift: 0 as *const i8,
        cos_bit_col: 0,
        cos_bit_row: 0,
        stage_range_col: [0; 12],
        stage_range_row: [0; 12],
        txfm_type_col: 0,
        txfm_type_row: 0,
        stage_num_col: 0,
        stage_num_row: 0,
    };
    av1_get_fwd_txfm_cfg(tx_type, TX_8X8 as i32 as TX_SIZE, &raw mut cfg);
    fwd_txfm2d_c(
        input,
        output,
        stride,
        &raw mut cfg,
        txfm_buf.as_mut_ptr(),
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_fwd_txfm2d_16x16_c"
)]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x16_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: [i32; 256] = [0; 256];
    let mut cfg: TXFM_2D_FLIP_CFG = TXFM_2D_FLIP_CFG {
        tx_size: 0,
        ud_flip: 0,
        lr_flip: 0,
        shift: 0 as *const i8,
        cos_bit_col: 0,
        cos_bit_row: 0,
        stage_range_col: [0; 12],
        stage_range_row: [0; 12],
        txfm_type_col: 0,
        txfm_type_row: 0,
        stage_num_col: 0,
        stage_num_row: 0,
    };
    av1_get_fwd_txfm_cfg(tx_type, TX_16X16 as i32 as TX_SIZE, &raw mut cfg);
    fwd_txfm2d_c(
        input,
        output,
        stride,
        &raw mut cfg,
        txfm_buf.as_mut_ptr(),
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_fwd_txfm2d_32x32_c"
)]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x32_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: [i32; 1024] = [0; 1024];
    let mut cfg: TXFM_2D_FLIP_CFG = TXFM_2D_FLIP_CFG {
        tx_size: 0,
        ud_flip: 0,
        lr_flip: 0,
        shift: 0 as *const i8,
        cos_bit_col: 0,
        cos_bit_row: 0,
        stage_range_col: [0; 12],
        stage_range_row: [0; 12],
        txfm_type_col: 0,
        txfm_type_row: 0,
        stage_num_col: 0,
        stage_num_row: 0,
    };
    av1_get_fwd_txfm_cfg(tx_type, TX_32X32 as i32 as TX_SIZE, &raw mut cfg);
    fwd_txfm2d_c(
        input,
        output,
        stride,
        &raw mut cfg,
        txfm_buf.as_mut_ptr(),
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_fwd_txfm2d_64x64_c"
)]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_64x64_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: [i32; 4096] = [0; 4096];
    let mut cfg: TXFM_2D_FLIP_CFG = TXFM_2D_FLIP_CFG {
        tx_size: 0,
        ud_flip: 0,
        lr_flip: 0,
        shift: 0 as *const i8,
        cos_bit_col: 0,
        cos_bit_row: 0,
        stage_range_col: [0; 12],
        stage_range_row: [0; 12],
        txfm_type_col: 0,
        txfm_type_row: 0,
        stage_num_col: 0,
        stage_num_row: 0,
    };
    av1_get_fwd_txfm_cfg(tx_type, TX_64X64 as i32 as TX_SIZE, &raw mut cfg);
    fwd_txfm2d_c(
        input,
        output,
        stride,
        &raw mut cfg,
        txfm_buf.as_mut_ptr(),
        bd,
    );
    let mut col: i32 = 0;
    while col < 32 {
        memset(
            output.offset((col * 64) as isize).offset(32) as *mut core::ffi::c_void,
            0,
            (32 as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
        col += 1;
    }
    memset(
        output.offset((32 * 64) as isize) as *mut core::ffi::c_void,
        0,
        ((32 * 64) as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
    let mut col_0: i32 = 1;
    while col_0 < 32 {
        memcpy(
            output.offset((col_0 * 32) as isize) as *mut core::ffi::c_void,
            output.offset((col_0 * 64) as isize) as *const core::ffi::c_void,
            (32 as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
        col_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_fwd_txfm2d_32x64_c"
)]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x64_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 2048]> =
        crate::platform::Aligned32([0; 2048]);
    let mut cfg: TXFM_2D_FLIP_CFG = TXFM_2D_FLIP_CFG {
        tx_size: 0,
        ud_flip: 0,
        lr_flip: 0,
        shift: 0 as *const i8,
        cos_bit_col: 0,
        cos_bit_row: 0,
        stage_range_col: [0; 12],
        stage_range_row: [0; 12],
        txfm_type_col: 0,
        txfm_type_row: 0,
        stage_num_col: 0,
        stage_num_row: 0,
    };
    av1_get_fwd_txfm_cfg(tx_type, TX_32X64 as i32 as TX_SIZE, &raw mut cfg);
    fwd_txfm2d_c(
        input,
        output,
        stride,
        &raw mut cfg,
        txfm_buf.0.as_mut_ptr(),
        bd,
    );
    let mut col: i32 = 0;
    while col < 32 {
        memset(
            output.offset((col * 64) as isize).offset(32) as *mut core::ffi::c_void,
            0,
            (32 as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
        col += 1;
    }
    let mut col_0: i32 = 1;
    while col_0 < 32 {
        memcpy(
            output.offset((col_0 * 32) as isize) as *mut core::ffi::c_void,
            output.offset((col_0 * 64) as isize) as *const core::ffi::c_void,
            (32 as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
        col_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_fwd_txfm2d_64x32_c"
)]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_64x32_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: [i32; 2048] = [0; 2048];
    let mut cfg: TXFM_2D_FLIP_CFG = TXFM_2D_FLIP_CFG {
        tx_size: 0,
        ud_flip: 0,
        lr_flip: 0,
        shift: 0 as *const i8,
        cos_bit_col: 0,
        cos_bit_row: 0,
        stage_range_col: [0; 12],
        stage_range_row: [0; 12],
        txfm_type_col: 0,
        txfm_type_row: 0,
        stage_num_col: 0,
        stage_num_row: 0,
    };
    av1_get_fwd_txfm_cfg(tx_type, TX_64X32 as i32 as TX_SIZE, &raw mut cfg);
    fwd_txfm2d_c(
        input,
        output,
        stride,
        &raw mut cfg,
        txfm_buf.as_mut_ptr(),
        bd,
    );
    memset(
        output.offset((32 * 32) as isize) as *mut core::ffi::c_void,
        0,
        ((32 * 32) as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_fwd_txfm2d_16x64_c"
)]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x64_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 1024]> =
        crate::platform::Aligned32([0; 1024]);
    let mut cfg: TXFM_2D_FLIP_CFG = TXFM_2D_FLIP_CFG {
        tx_size: 0,
        ud_flip: 0,
        lr_flip: 0,
        shift: 0 as *const i8,
        cos_bit_col: 0,
        cos_bit_row: 0,
        stage_range_col: [0; 12],
        stage_range_row: [0; 12],
        txfm_type_col: 0,
        txfm_type_row: 0,
        stage_num_col: 0,
        stage_num_row: 0,
    };
    av1_get_fwd_txfm_cfg(tx_type, TX_16X64 as i32 as TX_SIZE, &raw mut cfg);
    fwd_txfm2d_c(
        input,
        output,
        stride,
        &raw mut cfg,
        txfm_buf.0.as_mut_ptr(),
        bd,
    );
    let mut row: i32 = 0;
    while row < 16 {
        memset(
            output.offset((row * 64) as isize).offset(32) as *mut core::ffi::c_void,
            0,
            (32 as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
        row += 1;
    }
    let mut row_0: i32 = 1;
    while row_0 < 16 {
        memcpy(
            output.offset((row_0 * 32) as isize) as *mut core::ffi::c_void,
            output.offset((row_0 * 64) as isize) as *const core::ffi::c_void,
            (32 as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
        row_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_fwd_txfm2d_64x16_c"
)]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_64x16_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: [i32; 1024] = [0; 1024];
    let mut cfg: TXFM_2D_FLIP_CFG = TXFM_2D_FLIP_CFG {
        tx_size: 0,
        ud_flip: 0,
        lr_flip: 0,
        shift: 0 as *const i8,
        cos_bit_col: 0,
        cos_bit_row: 0,
        stage_range_col: [0; 12],
        stage_range_row: [0; 12],
        txfm_type_col: 0,
        txfm_type_row: 0,
        stage_num_col: 0,
        stage_num_row: 0,
    };
    av1_get_fwd_txfm_cfg(tx_type, TX_64X16 as i32 as TX_SIZE, &raw mut cfg);
    fwd_txfm2d_c(
        input,
        output,
        stride,
        &raw mut cfg,
        txfm_buf.as_mut_ptr(),
        bd,
    );
    memset(
        output.offset((16 * 32) as isize) as *mut core::ffi::c_void,
        0,
        ((16 * 32) as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
}
static fwd_shift_4x4: [i8; 3] = [2, 0, 0];
static fwd_shift_8x8: [i8; 3] = [2, -1, 0];
static fwd_shift_16x16: [i8; 3] = [2, -2, 0];
static fwd_shift_32x32: [i8; 3] = [2, -4, 0];
static fwd_shift_64x64: [i8; 3] = [0, -2, -2];
static fwd_shift_4x8: [i8; 3] = [2, -1, 0];
static fwd_shift_8x4: [i8; 3] = [2, -1, 0];
static fwd_shift_8x16: [i8; 3] = [2, -2, 0];
static fwd_shift_16x8: [i8; 3] = [2, -2, 0];
static fwd_shift_16x32: [i8; 3] = [2, -4, 0];
static fwd_shift_32x16: [i8; 3] = [2, -4, 0];
static fwd_shift_32x64: [i8; 3] = [0, -2, -2];
static fwd_shift_64x32: [i8; 3] = [2, -4, -2];
static fwd_shift_4x16: [i8; 3] = [2, -1, 0];
static fwd_shift_16x4: [i8; 3] = [2, -1, 0];
static fwd_shift_8x32: [i8; 3] = [2, -2, 0];
static fwd_shift_32x8: [i8; 3] = [2, -2, 0];
static fwd_shift_16x64: [i8; 3] = [0, -2, 0];
static fwd_shift_64x16: [i8; 3] = [2, -4, 0];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm_shift_ls")]
pub static mut av1_fwd_txfm_shift_ls: [*const i8; 19] = [
    core::ptr::addr_of!(fwd_shift_4x4).cast::<i8>(),
    core::ptr::addr_of!(fwd_shift_8x8).cast::<i8>(),
    core::ptr::addr_of!(fwd_shift_16x16).cast::<i8>(),
    core::ptr::addr_of!(fwd_shift_32x32).cast::<i8>(),
    core::ptr::addr_of!(fwd_shift_64x64).cast::<i8>(),
    core::ptr::addr_of!(fwd_shift_4x8).cast::<i8>(),
    core::ptr::addr_of!(fwd_shift_8x4).cast::<i8>(),
    core::ptr::addr_of!(fwd_shift_8x16).cast::<i8>(),
    core::ptr::addr_of!(fwd_shift_16x8).cast::<i8>(),
    core::ptr::addr_of!(fwd_shift_16x32).cast::<i8>(),
    core::ptr::addr_of!(fwd_shift_32x16).cast::<i8>(),
    core::ptr::addr_of!(fwd_shift_32x64).cast::<i8>(),
    core::ptr::addr_of!(fwd_shift_64x32).cast::<i8>(),
    core::ptr::addr_of!(fwd_shift_4x16).cast::<i8>(),
    core::ptr::addr_of!(fwd_shift_16x4).cast::<i8>(),
    core::ptr::addr_of!(fwd_shift_8x32).cast::<i8>(),
    core::ptr::addr_of!(fwd_shift_32x8).cast::<i8>(),
    core::ptr::addr_of!(fwd_shift_16x64).cast::<i8>(),
    core::ptr::addr_of!(fwd_shift_64x16).cast::<i8>(),
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_cos_bit_col")]
pub static av1_fwd_cos_bit_col: [[i8; 5]; 5] = [
    [13, 13, 13, 0, 0],
    [13, 13, 13, 12, 0],
    [13, 13, 13, 12, 13],
    [0, 13, 13, 12, 13],
    [0, 0, 13, 12, 13],
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_cos_bit_row")]
pub static av1_fwd_cos_bit_row: [[i8; 5]; 5] = [
    [13, 13, 12, 0, 0],
    [13, 13, 13, 12, 0],
    [13, 13, 12, 13, 12],
    [0, 12, 13, 12, 11],
    [0, 0, 12, 11, 10],
];
static fdct4_range_mult2: [i8; 4] = [0, 2, 3, 3];
static fdct8_range_mult2: [i8; 6] = [0, 2, 4, 5, 5, 5];
static fdct16_range_mult2: [i8; 8] = [0, 2, 4, 6, 7, 7, 7, 7];
static fdct32_range_mult2: [i8; 10] = [0, 2, 4, 6, 8, 9, 9, 9, 9, 9];
static fdct64_range_mult2: [i8; 12] = [0, 2, 4, 6, 8, 10, 11, 11, 11, 11, 11, 11];
static fadst4_range_mult2: [i8; 7] = [0, 2, 4, 3, 3, 3, 3];
static fadst8_range_mult2: [i8; 8] = [0, 0, 1, 3, 3, 5, 5, 5];
static fadst16_range_mult2: [i8; 10] = [0, 0, 1, 3, 3, 5, 5, 7, 7, 7];
static fidtx4_range_mult2: [i8; 1] = [1];
static fidtx8_range_mult2: [i8; 1] = [2];
static fidtx16_range_mult2: [i8; 1] = [3];
static fidtx32_range_mult2: [i8; 1] = [4];
static mut fwd_txfm_range_mult2_list: [*const i8; 12] = [
    core::ptr::addr_of!(fdct4_range_mult2).cast::<i8>(),
    core::ptr::addr_of!(fdct8_range_mult2).cast::<i8>(),
    core::ptr::addr_of!(fdct16_range_mult2).cast::<i8>(),
    core::ptr::addr_of!(fdct32_range_mult2).cast::<i8>(),
    core::ptr::addr_of!(fdct64_range_mult2).cast::<i8>(),
    core::ptr::addr_of!(fadst4_range_mult2).cast::<i8>(),
    core::ptr::addr_of!(fadst8_range_mult2).cast::<i8>(),
    core::ptr::addr_of!(fadst16_range_mult2).cast::<i8>(),
    core::ptr::addr_of!(fidtx4_range_mult2).cast::<i8>(),
    core::ptr::addr_of!(fidtx8_range_mult2).cast::<i8>(),
    core::ptr::addr_of!(fidtx16_range_mult2).cast::<i8>(),
    core::ptr::addr_of!(fidtx32_range_mult2).cast::<i8>(),
];
#[inline]
unsafe extern "C-unwind" fn set_fwd_txfm_non_scale_range(cfg: *mut TXFM_2D_FLIP_CFG) {
    memset(
        &raw mut (*cfg).stage_range_col as *mut [i8; 12] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i8; 12]>() as usize,
    );
    memset(
        &raw mut (*cfg).stage_range_row as *mut [i8; 12] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i8; 12]>() as usize,
    );
    let range_mult2_col: *const i8 = fwd_txfm_range_mult2_list[(*cfg).txfm_type_col as usize];
    let stage_num_col: i32 = (*cfg).stage_num_col;
    let mut i: i32 = 0;
    while i < stage_num_col && i < MAX_TXFM_STAGE_NUM {
        (*cfg).stage_range_col[i as usize] =
            (*range_mult2_col.offset(i as isize) as i32 + 1 >> 1) as i8;
        i += 1;
    }
    let range_mult2_row: *const i8 = fwd_txfm_range_mult2_list[(*cfg).txfm_type_row as usize];
    let stage_num_row: i32 = (*cfg).stage_num_row;
    let mut i_0: i32 = 0;
    while i_0 < stage_num_row && i_0 < MAX_TXFM_STAGE_NUM {
        (*cfg).stage_range_row[i_0 as usize] =
            (*range_mult2_col.offset((stage_num_col - 1) as isize) as i32
                + *range_mult2_row.offset(i_0 as isize) as i32
                + 1
                >> 1) as i8;
        i_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_fwd_txfm_cfg")]
pub unsafe extern "C-unwind" fn av1_get_fwd_txfm_cfg(
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    cfg: *mut TXFM_2D_FLIP_CFG,
) {
    if cfg!(debug_assertions) as i32 != 0 && cfg.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"cfg != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/av1_fwd_txfm2d.c\0" as *const u8 as *const core::ffi::c_char,
            412 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_get_fwd_txfm_cfg\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*cfg).tx_size = tx_size;
    set_flip_cfg(tx_type, cfg);
    let tx_type_1d_col: TX_TYPE_1D = vtx_tab[tx_type as usize];
    let tx_type_1d_row: TX_TYPE_1D = htx_tab[tx_type as usize];
    let txw_idx: i32 = get_txw_idx(tx_size) as i32;
    let txh_idx: i32 = get_txh_idx(tx_size) as i32;
    (*cfg).shift = av1_fwd_txfm_shift_ls[tx_size as usize];
    (*cfg).cos_bit_col = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize];
    (*cfg).cos_bit_row = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize];
    (*cfg).txfm_type_col = av1_txfm_type_ls[txh_idx as usize][tx_type_1d_col as usize];
    if cfg!(debug_assertions) as i32 != 0
        && !((*cfg).txfm_type_col as i32 != TXFM_TYPE_INVALID as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"cfg->txfm_type_col != TXFM_TYPE_INVALID\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/av1_fwd_txfm2d.c\0" as *const u8 as *const core::ffi::c_char,
            423 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_get_fwd_txfm_cfg\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*cfg).txfm_type_row = av1_txfm_type_ls[txw_idx as usize][tx_type_1d_row as usize];
    if cfg!(debug_assertions) as i32 != 0
        && !((*cfg).txfm_type_row as i32 != TXFM_TYPE_INVALID as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"cfg->txfm_type_row != TXFM_TYPE_INVALID\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/av1_fwd_txfm2d.c\0" as *const u8 as *const core::ffi::c_char,
            425 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_get_fwd_txfm_cfg\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*cfg).stage_num_col = av1_txfm_stage_num_list[(*cfg).txfm_type_col as usize] as i32;
    (*cfg).stage_num_row = av1_txfm_stage_num_list[(*cfg).txfm_type_row as usize] as i32;
    set_fwd_txfm_non_scale_range(cfg);
}
