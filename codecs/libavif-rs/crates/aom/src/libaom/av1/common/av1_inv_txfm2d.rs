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

// Ported from upstream/aom/av1/common/av1_inv_txfm2d.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::common::av1_inv_txfm1d::{
    av1_iadst16, av1_iadst4, av1_iadst8, av1_idct16, av1_idct32, av1_idct4, av1_idct64, av1_idct8,
    av1_iidentity16_c, av1_iidentity32_c, av1_iidentity4_c, av1_iidentity8_c,
};
use crate::av1::common::av1_rtcd::av1_round_shift_array;
use crate::av1::common::av1_txfm::{av1_txfm_stage_num_list, av1_txfm_type_ls};
use crate::types::*;
use libc::{abs, memcpy, memset};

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
extern "C-unwind" fn clamp64(value: i64, low: i64, high: i64) -> i64 {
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
static NewInvSqrt2: i32 = 2896;
#[inline]
extern "C-unwind" fn range_check_value(value: i32, bit: i8) -> i32 {
    return value;
}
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
extern "C-unwind" fn highbd_clip_pixel_add(dest: u16, trans: tran_high_t, bd: i32) -> u16 {
    return clip_pixel_highbd(dest as i32 + trans as i32, bd);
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
extern "C-unwind" fn clamp_value(value: i32, bit: i8) -> i32 {
    if bit as i32 <= 0 {
        return value;
    }
    let max_value: i64 = ((1 as i64) << bit as i32 - 1) - 1 as i64;
    let min_value: i64 = -((1 as i64) << bit as i32 - 1);
    return clamp64(value as i64, min_value, max_value) as i32;
}
#[inline]
unsafe extern "C-unwind" fn clamp_buf(buf: *mut i32, size: i32, bit: i8) {
    let mut i: i32 = 0;
    while (i as i32) < size {
        *buf.offset(i as isize) = clamp_value(*buf.offset(i as isize), bit);
        i += 1;
    }
}
static inv_start_range: [i8; 19] = [5, 6, 7, 7, 7, 5, 5, 6, 6, 6, 6, 6, 6, 6, 6, 7, 7, 7, 7];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_iwht4x4_16_add_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_iwht4x4_16_add_c(
    input: *const tran_low_t,
    dest8: *mut u8,
    stride: i32,
    bd: i32,
) {
    let mut i: i32 = 0;
    let mut output: [tran_low_t; 16] = [0; 16];
    let mut a1: tran_low_t = 0;
    let mut b1: tran_low_t = 0;
    let mut c1: tran_low_t = 0;
    let mut d1: tran_low_t = 0;
    let mut e1: tran_low_t = 0;
    let mut ip: *const tran_low_t = input;
    let mut op: *mut tran_low_t = output.as_mut_ptr();
    let mut dest: *mut u16 = ((dest8 as usize) << 1) as *mut u16;
    i = 0;
    while i < 4 {
        a1 = *ip.offset((4 * 0) as isize) >> UNIT_QUANT_SHIFT;
        c1 = *ip.offset((4 * 1) as isize) >> UNIT_QUANT_SHIFT;
        d1 = *ip.offset((4 * 2) as isize) >> UNIT_QUANT_SHIFT;
        b1 = *ip.offset((4 * 3) as isize) >> UNIT_QUANT_SHIFT;
        a1 += c1;
        d1 -= b1;
        e1 = a1 - d1 >> 1;
        b1 = e1 - b1;
        c1 = e1 - c1;
        a1 -= b1;
        d1 += c1;
        *op.offset((4 * 0) as isize) = a1;
        *op.offset((4 * 1) as isize) = b1;
        *op.offset((4 * 2) as isize) = c1;
        *op.offset((4 * 3) as isize) = d1;
        ip = ip.offset(1);
        op = op.offset(1);
        i += 1;
    }
    ip = output.as_mut_ptr();
    i = 0;
    while i < 4 {
        a1 = *ip.offset(0);
        c1 = *ip.offset(1);
        d1 = *ip.offset(2);
        b1 = *ip.offset(3);
        a1 += c1;
        d1 -= b1;
        e1 = a1 - d1 >> 1;
        b1 = e1 - b1;
        c1 = e1 - c1;
        a1 -= b1;
        d1 += c1;
        range_check_value(a1 as i32, (bd + 1) as i8);
        range_check_value(b1 as i32, (bd + 1) as i8);
        range_check_value(c1 as i32, (bd + 1) as i8);
        range_check_value(d1 as i32, (bd + 1) as i8);
        *dest.offset((stride * 0) as isize) =
            highbd_clip_pixel_add(*dest.offset((stride * 0) as isize), a1 as tran_high_t, bd);
        *dest.offset((stride * 1) as isize) =
            highbd_clip_pixel_add(*dest.offset((stride * 1) as isize), b1 as tran_high_t, bd);
        *dest.offset((stride * 2) as isize) =
            highbd_clip_pixel_add(*dest.offset((stride * 2) as isize), c1 as tran_high_t, bd);
        *dest.offset((stride * 3) as isize) =
            highbd_clip_pixel_add(*dest.offset((stride * 3) as isize), d1 as tran_high_t, bd);
        ip = ip.offset(4);
        dest = dest.offset(1);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_iwht4x4_1_add_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_iwht4x4_1_add_c(
    in_0: *const tran_low_t,
    dest8: *mut u8,
    dest_stride: i32,
    bd: i32,
) {
    let mut i: i32 = 0;
    let mut a1: tran_low_t = 0;
    let mut e1: tran_low_t = 0;
    let mut tmp: [tran_low_t; 4] = [0; 4];
    let mut ip: *const tran_low_t = in_0;
    let op: *mut tran_low_t = tmp.as_mut_ptr();
    let mut dest: *mut u16 = ((dest8 as usize) << 1) as *mut u16;
    a1 = *ip.offset((0 * 4) as isize) >> UNIT_QUANT_SHIFT;
    e1 = a1 >> 1;
    a1 -= e1;
    *op.offset(0) = a1;
    let fresh0 = &raw mut *op.offset(3);
    *fresh0 = e1;
    let fresh1 = &raw mut *op.offset(2);
    *fresh1 = *fresh0;
    *op.offset(1) = *fresh1;
    ip = tmp.as_mut_ptr();
    i = 0;
    while i < 4 {
        e1 = *ip.offset(0) >> 1;
        a1 = *ip.offset(0) - e1;
        *dest.offset((dest_stride * 0) as isize) = highbd_clip_pixel_add(
            *dest.offset((dest_stride * 0) as isize),
            a1 as tran_high_t,
            bd,
        );
        *dest.offset((dest_stride * 1) as isize) = highbd_clip_pixel_add(
            *dest.offset((dest_stride * 1) as isize),
            e1 as tran_high_t,
            bd,
        );
        *dest.offset((dest_stride * 2) as isize) = highbd_clip_pixel_add(
            *dest.offset((dest_stride * 2) as isize),
            e1 as tran_high_t,
            bd,
        );
        *dest.offset((dest_stride * 3) as isize) = highbd_clip_pixel_add(
            *dest.offset((dest_stride * 3) as isize),
            e1 as tran_high_t,
            bd,
        );
        ip = ip.offset(1);
        dest = dest.offset(1);
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn inv_txfm_type_to_func(txfm_type: TXFM_TYPE) -> TxfmFunc {
    match txfm_type as i32 {
        0 => {
            return Some(av1_idct4);
        }
        1 => {
            return Some(av1_idct8);
        }
        2 => {
            return Some(av1_idct16);
        }
        3 => {
            return Some(av1_idct32);
        }
        4 => {
            return Some(av1_idct64);
        }
        5 => {
            return Some(av1_iadst4);
        }
        6 => {
            return Some(av1_iadst8);
        }
        7 => {
            return Some(av1_iadst16);
        }
        8 => {
            return Some(av1_iidentity4_c);
        }
        9 => {
            return Some(av1_iidentity8_c);
        }
        10 => {
            return Some(av1_iidentity16_c);
        }
        11 => {
            return Some(av1_iidentity32_c);
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_inv_txfm2d.c\0" as *const u8
                        as *const core::ffi::c_char,
                    130 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"inv_txfm_type_to_func\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return None;
        }
    };
}
static inv_shift_4x4: [i8; 2] = [0, -4];
static inv_shift_8x8: [i8; 2] = [-1, -4];
static inv_shift_16x16: [i8; 2] = [-2, -4];
static inv_shift_32x32: [i8; 2] = [-2, -4];
static inv_shift_64x64: [i8; 2] = [-2, -4];
static inv_shift_4x8: [i8; 2] = [0, -4];
static inv_shift_8x4: [i8; 2] = [0, -4];
static inv_shift_8x16: [i8; 2] = [-1, -4];
static inv_shift_16x8: [i8; 2] = [-1, -4];
static inv_shift_16x32: [i8; 2] = [-1, -4];
static inv_shift_32x16: [i8; 2] = [-1, -4];
static inv_shift_32x64: [i8; 2] = [-1, -4];
static inv_shift_64x32: [i8; 2] = [-1, -4];
static inv_shift_4x16: [i8; 2] = [-1, -4];
static inv_shift_16x4: [i8; 2] = [-1, -4];
static inv_shift_8x32: [i8; 2] = [-2, -4];
static inv_shift_32x8: [i8; 2] = [-2, -4];
static inv_shift_16x64: [i8; 2] = [-2, -4];
static inv_shift_64x16: [i8; 2] = [-2, -4];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_inv_txfm_shift_ls")]
pub static mut av1_inv_txfm_shift_ls: [*const i8; 19] = [
    core::ptr::addr_of!(inv_shift_4x4).cast::<i8>(),
    core::ptr::addr_of!(inv_shift_8x8).cast::<i8>(),
    core::ptr::addr_of!(inv_shift_16x16).cast::<i8>(),
    core::ptr::addr_of!(inv_shift_32x32).cast::<i8>(),
    core::ptr::addr_of!(inv_shift_64x64).cast::<i8>(),
    core::ptr::addr_of!(inv_shift_4x8).cast::<i8>(),
    core::ptr::addr_of!(inv_shift_8x4).cast::<i8>(),
    core::ptr::addr_of!(inv_shift_8x16).cast::<i8>(),
    core::ptr::addr_of!(inv_shift_16x8).cast::<i8>(),
    core::ptr::addr_of!(inv_shift_16x32).cast::<i8>(),
    core::ptr::addr_of!(inv_shift_32x16).cast::<i8>(),
    core::ptr::addr_of!(inv_shift_32x64).cast::<i8>(),
    core::ptr::addr_of!(inv_shift_64x32).cast::<i8>(),
    core::ptr::addr_of!(inv_shift_4x16).cast::<i8>(),
    core::ptr::addr_of!(inv_shift_16x4).cast::<i8>(),
    core::ptr::addr_of!(inv_shift_8x32).cast::<i8>(),
    core::ptr::addr_of!(inv_shift_32x8).cast::<i8>(),
    core::ptr::addr_of!(inv_shift_16x64).cast::<i8>(),
    core::ptr::addr_of!(inv_shift_64x16).cast::<i8>(),
];
static iadst4_range: [i8; 7] = [0, 1, 0, 0, 0, 0, 0];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_inv_txfm_cfg")]
pub unsafe extern "C-unwind" fn av1_get_inv_txfm_cfg(
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    cfg: *mut TXFM_2D_FLIP_CFG,
) {
    if cfg!(debug_assertions) as i32 != 0 && cfg.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"cfg != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_inv_txfm2d.c\0" as *const u8 as *const core::ffi::c_char,
            166 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_get_inv_txfm_cfg\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*cfg).tx_size = tx_size;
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
    set_flip_cfg(tx_type, cfg);
    let tx_type_1d_col: TX_TYPE_1D = vtx_tab[tx_type as usize];
    let tx_type_1d_row: TX_TYPE_1D = htx_tab[tx_type as usize];
    (*cfg).shift = av1_inv_txfm_shift_ls[tx_size as usize];
    let txw_idx: i32 = get_txw_idx(tx_size) as i32;
    let txh_idx: i32 = get_txh_idx(tx_size) as i32;
    (*cfg).cos_bit_col = INV_COS_BIT as i8;
    (*cfg).cos_bit_row = INV_COS_BIT as i8;
    (*cfg).txfm_type_col = av1_txfm_type_ls[txh_idx as usize][tx_type_1d_col as usize];
    if (*cfg).txfm_type_col as i32 == TXFM_TYPE_ADST4 as i32 {
        memcpy(
            ((*cfg).stage_range_col).as_mut_ptr() as *mut core::ffi::c_void,
            core::ptr::addr_of!(iadst4_range).cast::<i8>() as *const core::ffi::c_void,
            ::core::mem::size_of::<[i8; 7]>() as usize,
        );
    }
    (*cfg).txfm_type_row = av1_txfm_type_ls[txw_idx as usize][tx_type_1d_row as usize];
    if (*cfg).txfm_type_row as i32 == TXFM_TYPE_ADST4 as i32 {
        memcpy(
            ((*cfg).stage_range_row).as_mut_ptr() as *mut core::ffi::c_void,
            core::ptr::addr_of!(iadst4_range).cast::<i8>() as *const core::ffi::c_void,
            ::core::mem::size_of::<[i8; 7]>() as usize,
        );
    }
    (*cfg).stage_num_col = av1_txfm_stage_num_list[(*cfg).txfm_type_col as usize] as i32;
    (*cfg).stage_num_row = av1_txfm_stage_num_list[(*cfg).txfm_type_row as usize] as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_gen_inv_stage_range"
)]
pub unsafe extern "C-unwind" fn av1_gen_inv_stage_range(
    stage_range_col: *mut i8,
    stage_range_row: *mut i8,
    cfg: *const TXFM_2D_FLIP_CFG,
    tx_size: TX_SIZE,
    bd: i32,
) {
    let fwd_shift: i32 = inv_start_range[tx_size as usize] as i32;
    let shift: *const i8 = (*cfg).shift;
    let mut opt_range_row: i8 = 0;
    let mut opt_range_col: i8 = 0;
    if bd == 8 {
        opt_range_row = 16 as i8;
        opt_range_col = 16 as i8;
    } else if bd == 10 {
        opt_range_row = 18 as i8;
        opt_range_col = 16 as i8;
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(bd == 12) {
            crate::platform::ferrisma_assert_fail(
                b"bd == 12\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_inv_txfm2d.c\0" as *const u8
                    as *const core::ffi::c_char,
                203 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"av1_gen_inv_stage_range\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        opt_range_row = 20 as i8;
        opt_range_col = 18 as i8;
    }
    let mut i: i32 = 0;
    while i < (*cfg).stage_num_row && i < MAX_TXFM_STAGE_NUM {
        let real_range_row: i32 = (*cfg).stage_range_row[i as usize] as i32 + fwd_shift + bd + 1;
        if (*cfg).txfm_type_row as i32 == TXFM_TYPE_ADST4 as i32 && i == 1 {
            *stage_range_row.offset(i as isize) = opt_range_row;
        } else {
            if cfg!(debug_assertions) as i32 != 0 && !(opt_range_row as i32 >= real_range_row) {
                crate::platform::ferrisma_assert_fail(
                    b"opt_range_row >= real_range_row\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_inv_txfm2d.c\0" as *const u8
                        as *const core::ffi::c_char,
                    216 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"av1_gen_inv_stage_range\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            *stage_range_row.offset(i as isize) = opt_range_row;
        }
        i += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < (*cfg).stage_num_col && i_0 < MAX_TXFM_STAGE_NUM {
        let real_range_col: i32 = (*cfg).stage_range_col[i_0 as usize] as i32
            + fwd_shift
            + *shift.offset(0) as i32
            + bd
            + 1;
        if (*cfg).txfm_type_col as i32 == TXFM_TYPE_ADST4 as i32 && i_0 == 1 {
            *stage_range_col.offset(i_0 as isize) = opt_range_col;
        } else {
            if cfg!(debug_assertions) as i32 != 0 && !(opt_range_col as i32 >= real_range_col) {
                crate::platform::ferrisma_assert_fail(
                    b"opt_range_col >= real_range_col\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_inv_txfm2d.c\0" as *const u8
                        as *const core::ffi::c_char,
                    230 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"av1_gen_inv_stage_range\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            *stage_range_col.offset(i_0 as isize) = opt_range_col;
        }
        i_0 += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn inv_txfm2d_add_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    cfg: *mut TXFM_2D_FLIP_CFG,
    txfm_buf: *mut i32,
    tx_size: TX_SIZE,
    bd: i32,
) {
    let txfm_size_col: i32 = tx_size_wide[(*cfg).tx_size as usize];
    let txfm_size_row: i32 = tx_size_high[(*cfg).tx_size as usize];
    let shift: *const i8 = (*cfg).shift;
    let rect_type: i32 = get_rect_tx_log_ratio(txfm_size_col, txfm_size_row) as i32;
    let mut stage_range_row: [i8; 12] = [0; 12];
    let mut stage_range_col: [i8; 12] = [0; 12];
    if cfg!(debug_assertions) as i32 != 0 && !((*cfg).stage_num_row <= 12) {
        crate::platform::ferrisma_assert_fail(
            b"cfg->stage_num_row <= MAX_TXFM_STAGE_NUM\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_inv_txfm2d.c\0" as *const u8 as *const core::ffi::c_char,
            253 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"inv_txfm2d_add_c\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*cfg).stage_num_col <= 12) {
        crate::platform::ferrisma_assert_fail(
            b"cfg->stage_num_col <= MAX_TXFM_STAGE_NUM\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_inv_txfm2d.c\0" as *const u8 as *const core::ffi::c_char,
            254 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"inv_txfm2d_add_c\0"))
                .as_ptr(),
        );
    } else {
    };
    av1_gen_inv_stage_range(
        stage_range_col.as_mut_ptr(),
        stage_range_row.as_mut_ptr(),
        cfg,
        tx_size,
        bd,
    );
    let cos_bit_col: i8 = (*cfg).cos_bit_col;
    let cos_bit_row: i8 = (*cfg).cos_bit_row;
    let txfm_func_col: TxfmFunc = inv_txfm_type_to_func((*cfg).txfm_type_col) as TxfmFunc;
    let txfm_func_row: TxfmFunc = inv_txfm_type_to_func((*cfg).txfm_type_row) as TxfmFunc;
    let buf_offset: i32 = if txfm_size_row > txfm_size_col {
        txfm_size_row
    } else {
        txfm_size_col
    };
    let temp_in: *mut i32 = txfm_buf;
    let temp_out: *mut i32 = temp_in.offset(buf_offset as isize);
    let buf: *mut i32 = temp_out.offset(buf_offset as isize);
    let mut buf_ptr: *mut i32 = buf;
    let mut c: i32 = 0;
    let mut r: i32 = 0;
    r = 0;
    while r < txfm_size_row {
        if abs(rect_type) == 1 {
            c = 0;
            while c < txfm_size_col {
                *temp_in.offset(c as isize) = round_shift(
                    *input.offset((c * txfm_size_row + r) as isize) as i64 * NewInvSqrt2 as i64,
                    NewSqrt2Bits as i32,
                );
                c += 1;
            }
            clamp_buf(temp_in, txfm_size_col as i32, (bd + 8) as i8);
            txfm_func_row.expect("non-null function pointer")(
                temp_in,
                buf_ptr,
                cos_bit_row,
                stage_range_row.as_mut_ptr(),
            );
        } else {
            c = 0;
            while c < txfm_size_col {
                *temp_in.offset(c as isize) = *input.offset((c * txfm_size_row + r) as isize);
                c += 1;
            }
            clamp_buf(temp_in, txfm_size_col as i32, (bd + 8) as i8);
            txfm_func_row.expect("non-null function pointer")(
                temp_in,
                buf_ptr,
                cos_bit_row,
                stage_range_row.as_mut_ptr(),
            );
        }
        av1_round_shift_array.expect("non-null function pointer")(
            buf_ptr,
            txfm_size_col,
            -(*shift.offset(0) as i32),
        );
        buf_ptr = buf_ptr.offset(txfm_size_col as isize);
        r += 1;
    }
    c = 0;
    while c < txfm_size_col {
        if (*cfg).lr_flip == 0 {
            r = 0;
            while r < txfm_size_row {
                *temp_in.offset(r as isize) = *buf.offset((r * txfm_size_col + c) as isize);
                r += 1;
            }
        } else {
            r = 0;
            while r < txfm_size_row {
                *temp_in.offset(r as isize) =
                    *buf.offset((r * txfm_size_col + (txfm_size_col - c - 1)) as isize);
                r += 1;
            }
        }
        clamp_buf(
            temp_in,
            txfm_size_row as i32,
            (if bd + 6 > 16 { bd + 6 } else { 16 }) as i8,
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
        if (*cfg).ud_flip == 0 {
            r = 0;
            while r < txfm_size_row {
                *output.offset((r * stride + c) as isize) = highbd_clip_pixel_add(
                    *output.offset((r * stride + c) as isize),
                    *temp_out.offset(r as isize) as tran_high_t,
                    bd,
                );
                r += 1;
            }
        } else {
            r = 0;
            while r < txfm_size_row {
                *output.offset((r * stride + c) as isize) = highbd_clip_pixel_add(
                    *output.offset((r * stride + c) as isize),
                    *temp_out.offset((txfm_size_row - r - 1) as isize) as tran_high_t,
                    bd,
                );
                r += 1;
            }
        }
        c += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn inv_txfm2d_add_facade(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    txfm_buf: *mut i32,
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    bd: i32,
) {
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
    av1_get_inv_txfm_cfg(tx_type, tx_size, &raw mut cfg);
    inv_txfm2d_add_c(input, output, stride, &raw mut cfg, txfm_buf, tx_size, bd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inv_txfm2d_add_4x8_c"
)]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_4x8_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 48]> = crate::platform::Aligned32([0; 48]);
    inv_txfm2d_add_facade(
        input,
        output,
        stride,
        txfm_buf.0.as_mut_ptr() as *mut i32,
        tx_type,
        TX_4X8 as i32 as TX_SIZE,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inv_txfm2d_add_8x4_c"
)]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_8x4_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 48]> = crate::platform::Aligned32([0; 48]);
    inv_txfm2d_add_facade(
        input,
        output,
        stride,
        txfm_buf.0.as_mut_ptr() as *mut i32,
        tx_type,
        TX_8X4 as i32 as TX_SIZE,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inv_txfm2d_add_8x16_c"
)]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_8x16_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 160]> = crate::platform::Aligned32([0; 160]);
    inv_txfm2d_add_facade(
        input,
        output,
        stride,
        txfm_buf.0.as_mut_ptr() as *mut i32,
        tx_type,
        TX_8X16 as i32 as TX_SIZE,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inv_txfm2d_add_16x8_c"
)]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_16x8_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 160]> = crate::platform::Aligned32([0; 160]);
    inv_txfm2d_add_facade(
        input,
        output,
        stride,
        txfm_buf.0.as_mut_ptr() as *mut i32,
        tx_type,
        TX_16X8 as i32 as TX_SIZE,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inv_txfm2d_add_16x32_c"
)]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_16x32_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 576]> = crate::platform::Aligned32([0; 576]);
    inv_txfm2d_add_facade(
        input,
        output,
        stride,
        txfm_buf.0.as_mut_ptr() as *mut i32,
        tx_type,
        TX_16X32 as i32 as TX_SIZE,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inv_txfm2d_add_32x16_c"
)]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_32x16_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 576]> = crate::platform::Aligned32([0; 576]);
    inv_txfm2d_add_facade(
        input,
        output,
        stride,
        txfm_buf.0.as_mut_ptr() as *mut i32,
        tx_type,
        TX_32X16 as i32 as TX_SIZE,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inv_txfm2d_add_4x4_c"
)]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_4x4_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 24]> = crate::platform::Aligned32([0; 24]);
    inv_txfm2d_add_facade(
        input,
        output,
        stride,
        txfm_buf.0.as_mut_ptr() as *mut i32,
        tx_type,
        TX_4X4 as i32 as TX_SIZE,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inv_txfm2d_add_8x8_c"
)]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_8x8_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 80]> = crate::platform::Aligned32([0; 80]);
    inv_txfm2d_add_facade(
        input,
        output,
        stride,
        txfm_buf.0.as_mut_ptr() as *mut i32,
        tx_type,
        TX_8X8 as i32 as TX_SIZE,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inv_txfm2d_add_16x16_c"
)]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_16x16_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 288]> = crate::platform::Aligned32([0; 288]);
    inv_txfm2d_add_facade(
        input,
        output,
        stride,
        txfm_buf.0.as_mut_ptr() as *mut i32,
        tx_type,
        TX_16X16 as i32 as TX_SIZE,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inv_txfm2d_add_32x32_c"
)]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_32x32_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 1088]> =
        crate::platform::Aligned32([0; 1088]);
    inv_txfm2d_add_facade(
        input,
        output,
        stride,
        txfm_buf.0.as_mut_ptr() as *mut i32,
        tx_type,
        TX_32X32 as i32 as TX_SIZE,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inv_txfm2d_add_64x64_c"
)]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_64x64_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut mod_input: [i32; 4096] = [0; 4096];
    let mut col: i32 = 0;
    while col < 32 {
        memcpy(
            mod_input.as_mut_ptr().offset((col * 64) as isize) as *mut core::ffi::c_void,
            input.offset((col * 32) as isize) as *const core::ffi::c_void,
            (32 as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
        memset(
            mod_input
                .as_mut_ptr()
                .offset((col * 64) as isize)
                .offset(32) as *mut core::ffi::c_void,
            0,
            (32 as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
        col += 1;
    }
    memset(
        mod_input.as_mut_ptr().offset((32 * 64) as isize) as *mut core::ffi::c_void,
        0,
        ((32 * 64) as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
    let mut txfm_buf: crate::platform::Aligned32<[i32; 4224]> =
        crate::platform::Aligned32([0; 4224]);
    inv_txfm2d_add_facade(
        mod_input.as_mut_ptr(),
        output,
        stride,
        txfm_buf.0.as_mut_ptr() as *mut i32,
        tx_type,
        TX_64X64 as i32 as TX_SIZE,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inv_txfm2d_add_64x32_c"
)]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_64x32_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut mod_input: [i32; 2048] = [0; 2048];
    memcpy(
        mod_input.as_mut_ptr() as *mut core::ffi::c_void,
        input as *const core::ffi::c_void,
        ((32 * 32) as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
    memset(
        mod_input.as_mut_ptr().offset((32 * 32) as isize) as *mut core::ffi::c_void,
        0,
        ((32 * 32) as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
    let mut txfm_buf: crate::platform::Aligned32<[i32; 2176]> =
        crate::platform::Aligned32([0; 2176]);
    inv_txfm2d_add_facade(
        mod_input.as_mut_ptr(),
        output,
        stride,
        txfm_buf.0.as_mut_ptr() as *mut i32,
        tx_type,
        TX_64X32 as i32 as TX_SIZE,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inv_txfm2d_add_32x64_c"
)]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_32x64_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut mod_input: [i32; 2048] = [0; 2048];
    let mut col: i32 = 0;
    while col < 32 {
        memcpy(
            mod_input.as_mut_ptr().offset((col * 64) as isize) as *mut core::ffi::c_void,
            input.offset((col * 32) as isize) as *const core::ffi::c_void,
            (32 as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
        memset(
            mod_input
                .as_mut_ptr()
                .offset((col * 64) as isize)
                .offset(32) as *mut core::ffi::c_void,
            0,
            (32 as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
        col += 1;
    }
    let mut txfm_buf: crate::platform::Aligned32<[i32; 2176]> =
        crate::platform::Aligned32([0; 2176]);
    inv_txfm2d_add_facade(
        mod_input.as_mut_ptr(),
        output,
        stride,
        txfm_buf.0.as_mut_ptr() as *mut i32,
        tx_type,
        TX_32X64 as i32 as TX_SIZE,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inv_txfm2d_add_16x64_c"
)]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_16x64_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut mod_input: [i32; 1024] = [0; 1024];
    let mut col: i32 = 0;
    while col < 16 {
        memcpy(
            mod_input.as_mut_ptr().offset((col * 64) as isize) as *mut core::ffi::c_void,
            input.offset((col * 32) as isize) as *const core::ffi::c_void,
            (32 as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
        memset(
            mod_input
                .as_mut_ptr()
                .offset((col * 64) as isize)
                .offset(32) as *mut core::ffi::c_void,
            0,
            (32 as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
        col += 1;
    }
    let mut txfm_buf: crate::platform::Aligned32<[i32; 1152]> =
        crate::platform::Aligned32([0; 1152]);
    inv_txfm2d_add_facade(
        mod_input.as_mut_ptr(),
        output,
        stride,
        txfm_buf.0.as_mut_ptr() as *mut i32,
        tx_type,
        TX_16X64 as i32 as TX_SIZE,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inv_txfm2d_add_64x16_c"
)]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_64x16_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut mod_input: [i32; 1024] = [0; 1024];
    memcpy(
        mod_input.as_mut_ptr() as *mut core::ffi::c_void,
        input as *const core::ffi::c_void,
        ((16 * 32) as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
    memset(
        mod_input.as_mut_ptr().offset((16 * 32) as isize) as *mut core::ffi::c_void,
        0,
        ((16 * 32) as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
    let mut txfm_buf: crate::platform::Aligned32<[i32; 1152]> =
        crate::platform::Aligned32([0; 1152]);
    inv_txfm2d_add_facade(
        mod_input.as_mut_ptr(),
        output,
        stride,
        txfm_buf.0.as_mut_ptr() as *mut i32,
        tx_type,
        TX_64X16 as i32 as TX_SIZE,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inv_txfm2d_add_4x16_c"
)]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_4x16_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 96]> = crate::platform::Aligned32([0; 96]);
    inv_txfm2d_add_facade(
        input,
        output,
        stride,
        txfm_buf.0.as_mut_ptr() as *mut i32,
        tx_type,
        TX_4X16 as i32 as TX_SIZE,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inv_txfm2d_add_16x4_c"
)]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_16x4_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 96]> = crate::platform::Aligned32([0; 96]);
    inv_txfm2d_add_facade(
        input,
        output,
        stride,
        txfm_buf.0.as_mut_ptr() as *mut i32,
        tx_type,
        TX_16X4 as i32 as TX_SIZE,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inv_txfm2d_add_8x32_c"
)]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_8x32_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 320]> = crate::platform::Aligned32([0; 320]);
    inv_txfm2d_add_facade(
        input,
        output,
        stride,
        txfm_buf.0.as_mut_ptr() as *mut i32,
        tx_type,
        TX_8X32 as i32 as TX_SIZE,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inv_txfm2d_add_32x8_c"
)]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_32x8_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut txfm_buf: crate::platform::Aligned32<[i32; 320]> = crate::platform::Aligned32([0; 320]);
    inv_txfm2d_add_facade(
        input,
        output,
        stride,
        txfm_buf.0.as_mut_ptr() as *mut i32,
        tx_type,
        TX_32X8 as i32 as TX_SIZE,
        bd,
    );
}
