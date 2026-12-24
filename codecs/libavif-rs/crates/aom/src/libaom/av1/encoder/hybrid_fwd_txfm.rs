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

// Ported from upstream/aom/av1/encoder/hybrid_fwd_txfm.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::aom_dsp_rtcd::{
    aom_hadamard_16x16, aom_hadamard_32x32, aom_hadamard_4x4, aom_hadamard_8x8,
    aom_highbd_hadamard_16x16, aom_highbd_hadamard_32x32, aom_highbd_hadamard_8x8,
};
use crate::av1::common::av1_rtcd::{
    av1_fwd_txfm2d_16x16, av1_fwd_txfm2d_16x32, av1_fwd_txfm2d_16x4, av1_fwd_txfm2d_16x64,
    av1_fwd_txfm2d_16x8, av1_fwd_txfm2d_32x16, av1_fwd_txfm2d_32x32, av1_fwd_txfm2d_32x64,
    av1_fwd_txfm2d_32x8, av1_fwd_txfm2d_4x16, av1_fwd_txfm2d_4x4, av1_fwd_txfm2d_4x8,
    av1_fwd_txfm2d_64x16, av1_fwd_txfm2d_64x32, av1_fwd_txfm2d_64x64, av1_fwd_txfm2d_8x16,
    av1_fwd_txfm2d_8x32, av1_fwd_txfm2d_8x4, av1_fwd_txfm2d_8x8, av1_fwht4x4, av1_lowbd_fwd_txfm,
};
use crate::types::*;

static av1_ext_tx_used: [[i32; 16]; 6] = [
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwht4x4_c")]
pub unsafe extern "C-unwind" fn av1_fwht4x4_c(
    input: *const i16,
    output: *mut tran_low_t,
    stride: i32,
) {
    let mut i: i32 = 0;
    let mut a1: tran_high_t = 0;
    let mut b1: tran_high_t = 0;
    let mut c1: tran_high_t = 0;
    let mut d1: tran_high_t = 0;
    let mut e1: tran_high_t = 0;
    let mut ip_pass0: *const i16 = input;
    let mut ip: *const tran_low_t = 0 as *const tran_low_t;
    let mut op: *mut tran_low_t = output;
    i = 0;
    while i < 4 {
        a1 = *ip_pass0.offset((0 * stride) as isize) as tran_high_t;
        b1 = *ip_pass0.offset((1 * stride) as isize) as tran_high_t;
        c1 = *ip_pass0.offset((2 * stride) as isize) as tran_high_t;
        d1 = *ip_pass0.offset((3 * stride) as isize) as tran_high_t;
        a1 += b1;
        d1 = d1 - c1;
        e1 = a1 - d1 >> 1;
        b1 = e1 - b1;
        c1 = e1 - c1;
        a1 -= c1;
        d1 += b1;
        *op.offset(0) = a1 as tran_low_t;
        *op.offset(1) = c1 as tran_low_t;
        *op.offset(2) = d1 as tran_low_t;
        *op.offset(3) = b1 as tran_low_t;
        ip_pass0 = ip_pass0.offset(1);
        op = op.offset(4);
        i += 1;
    }
    ip = output;
    op = output;
    i = 0;
    while i < 4 {
        a1 = *ip.offset((4 * 0) as isize) as tran_high_t;
        b1 = *ip.offset((4 * 1) as isize) as tran_high_t;
        c1 = *ip.offset((4 * 2) as isize) as tran_high_t;
        d1 = *ip.offset((4 * 3) as isize) as tran_high_t;
        a1 += b1;
        d1 -= c1;
        e1 = a1 - d1 >> 1;
        b1 = e1 - b1;
        c1 = e1 - c1;
        a1 -= c1;
        d1 += b1;
        *op.offset((4 * 0) as isize) = (a1 * UNIT_QUANT_FACTOR as tran_high_t) as tran_low_t;
        *op.offset((4 * 1) as isize) = (c1 * UNIT_QUANT_FACTOR as tran_high_t) as tran_low_t;
        *op.offset((4 * 2) as isize) = (d1 * UNIT_QUANT_FACTOR as tran_high_t) as tran_low_t;
        *op.offset((4 * 3) as isize) = (b1 * UNIT_QUANT_FACTOR as tran_high_t) as tran_low_t;
        ip = ip.offset(1);
        op = op.offset(1);
        i += 1;
    }
}
unsafe extern "C-unwind" fn highbd_fwd_txfm_4x4(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    let dst_coeff: *mut i32 = coeff as *mut i32;
    let tx_type: TX_TYPE = (*txfm_param).tx_type;
    let bd: i32 = (*txfm_param).bd;
    if (*txfm_param).lossless != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !(tx_type as i32 == DCT_DCT as i32) {
            crate::platform::ferrisma_assert_fail(
                b"tx_type == DCT_DCT\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/hybrid_fwd_txfm.c\0" as *const u8
                    as *const core::ffi::c_char,
                84 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"highbd_fwd_txfm_4x4\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        av1_fwht4x4.expect("non-null function pointer")(src_diff, coeff, diff_stride);
        return;
    }
    av1_fwd_txfm2d_4x4.expect("non-null function pointer")(
        src_diff,
        dst_coeff,
        diff_stride,
        tx_type,
        bd,
    );
}
unsafe extern "C-unwind" fn highbd_fwd_txfm_4x8(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    let dst_coeff: *mut i32 = coeff as *mut i32;
    av1_fwd_txfm2d_4x8.expect("non-null function pointer")(
        src_diff,
        dst_coeff,
        diff_stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_fwd_txfm_8x4(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    let dst_coeff: *mut i32 = coeff as *mut i32;
    av1_fwd_txfm2d_8x4.expect("non-null function pointer")(
        src_diff,
        dst_coeff,
        diff_stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_fwd_txfm_8x16(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    let dst_coeff: *mut i32 = coeff as *mut i32;
    let tx_type: TX_TYPE = (*txfm_param).tx_type;
    let bd: i32 = (*txfm_param).bd;
    av1_fwd_txfm2d_8x16.expect("non-null function pointer")(
        src_diff,
        dst_coeff,
        diff_stride,
        tx_type,
        bd,
    );
}
unsafe extern "C-unwind" fn highbd_fwd_txfm_16x8(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    let dst_coeff: *mut i32 = coeff as *mut i32;
    let tx_type: TX_TYPE = (*txfm_param).tx_type;
    let bd: i32 = (*txfm_param).bd;
    av1_fwd_txfm2d_16x8.expect("non-null function pointer")(
        src_diff,
        dst_coeff,
        diff_stride,
        tx_type,
        bd,
    );
}
unsafe extern "C-unwind" fn highbd_fwd_txfm_16x32(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    let dst_coeff: *mut i32 = coeff as *mut i32;
    av1_fwd_txfm2d_16x32.expect("non-null function pointer")(
        src_diff,
        dst_coeff,
        diff_stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_fwd_txfm_32x16(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    let dst_coeff: *mut i32 = coeff as *mut i32;
    av1_fwd_txfm2d_32x16.expect("non-null function pointer")(
        src_diff,
        dst_coeff,
        diff_stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_fwd_txfm_16x4(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    let dst_coeff: *mut i32 = coeff as *mut i32;
    av1_fwd_txfm2d_16x4.expect("non-null function pointer")(
        src_diff,
        dst_coeff,
        diff_stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_fwd_txfm_4x16(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    let dst_coeff: *mut i32 = coeff as *mut i32;
    av1_fwd_txfm2d_4x16.expect("non-null function pointer")(
        src_diff,
        dst_coeff,
        diff_stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_fwd_txfm_32x8(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    let dst_coeff: *mut i32 = coeff as *mut i32;
    av1_fwd_txfm2d_32x8.expect("non-null function pointer")(
        src_diff,
        dst_coeff,
        diff_stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_fwd_txfm_8x32(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    let dst_coeff: *mut i32 = coeff as *mut i32;
    av1_fwd_txfm2d_8x32.expect("non-null function pointer")(
        src_diff,
        dst_coeff,
        diff_stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_fwd_txfm_8x8(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    let dst_coeff: *mut i32 = coeff as *mut i32;
    let tx_type: TX_TYPE = (*txfm_param).tx_type;
    let bd: i32 = (*txfm_param).bd;
    av1_fwd_txfm2d_8x8.expect("non-null function pointer")(
        src_diff,
        dst_coeff,
        diff_stride,
        tx_type,
        bd,
    );
}
unsafe extern "C-unwind" fn highbd_fwd_txfm_16x16(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    let dst_coeff: *mut i32 = coeff as *mut i32;
    let tx_type: TX_TYPE = (*txfm_param).tx_type;
    let bd: i32 = (*txfm_param).bd;
    av1_fwd_txfm2d_16x16.expect("non-null function pointer")(
        src_diff,
        dst_coeff,
        diff_stride,
        tx_type,
        bd,
    );
}
unsafe extern "C-unwind" fn highbd_fwd_txfm_32x32(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    let dst_coeff: *mut i32 = coeff as *mut i32;
    let tx_type: TX_TYPE = (*txfm_param).tx_type;
    let bd: i32 = (*txfm_param).bd;
    av1_fwd_txfm2d_32x32.expect("non-null function pointer")(
        src_diff,
        dst_coeff,
        diff_stride,
        tx_type,
        bd,
    );
}
unsafe extern "C-unwind" fn highbd_fwd_txfm_32x64(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((*txfm_param).tx_type as i32 == DCT_DCT as i32) {
        crate::platform::ferrisma_assert_fail(
            b"txfm_param->tx_type == DCT_DCT\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/hybrid_fwd_txfm.c\0" as *const u8
                as *const core::ffi::c_char,
            191 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"highbd_fwd_txfm_32x64\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let dst_coeff: *mut i32 = coeff as *mut i32;
    let bd: i32 = (*txfm_param).bd;
    av1_fwd_txfm2d_32x64.expect("non-null function pointer")(
        src_diff,
        dst_coeff,
        diff_stride,
        (*txfm_param).tx_type,
        bd,
    );
}
unsafe extern "C-unwind" fn highbd_fwd_txfm_64x32(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((*txfm_param).tx_type as i32 == DCT_DCT as i32) {
        crate::platform::ferrisma_assert_fail(
            b"txfm_param->tx_type == DCT_DCT\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/hybrid_fwd_txfm.c\0" as *const u8
                as *const core::ffi::c_char,
            200 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"highbd_fwd_txfm_64x32\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let dst_coeff: *mut i32 = coeff as *mut i32;
    let bd: i32 = (*txfm_param).bd;
    av1_fwd_txfm2d_64x32.expect("non-null function pointer")(
        src_diff,
        dst_coeff,
        diff_stride,
        (*txfm_param).tx_type,
        bd,
    );
}
unsafe extern "C-unwind" fn highbd_fwd_txfm_16x64(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((*txfm_param).tx_type as i32 == DCT_DCT as i32) {
        crate::platform::ferrisma_assert_fail(
            b"txfm_param->tx_type == DCT_DCT\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/hybrid_fwd_txfm.c\0" as *const u8
                as *const core::ffi::c_char,
            210 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"highbd_fwd_txfm_16x64\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let dst_coeff: *mut i32 = coeff as *mut i32;
    let bd: i32 = (*txfm_param).bd;
    av1_fwd_txfm2d_16x64.expect("non-null function pointer")(
        src_diff,
        dst_coeff,
        diff_stride,
        DCT_DCT as i32 as TX_TYPE,
        bd,
    );
}
unsafe extern "C-unwind" fn highbd_fwd_txfm_64x16(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((*txfm_param).tx_type as i32 == DCT_DCT as i32) {
        crate::platform::ferrisma_assert_fail(
            b"txfm_param->tx_type == DCT_DCT\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/hybrid_fwd_txfm.c\0" as *const u8
                as *const core::ffi::c_char,
            218 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"highbd_fwd_txfm_64x16\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let dst_coeff: *mut i32 = coeff as *mut i32;
    let bd: i32 = (*txfm_param).bd;
    av1_fwd_txfm2d_64x16.expect("non-null function pointer")(
        src_diff,
        dst_coeff,
        diff_stride,
        DCT_DCT as i32 as TX_TYPE,
        bd,
    );
}
unsafe extern "C-unwind" fn highbd_fwd_txfm_64x64(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((*txfm_param).tx_type as i32 == DCT_DCT as i32) {
        crate::platform::ferrisma_assert_fail(
            b"txfm_param->tx_type == DCT_DCT\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/hybrid_fwd_txfm.c\0" as *const u8
                as *const core::ffi::c_char,
            227 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"highbd_fwd_txfm_64x64\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let dst_coeff: *mut i32 = coeff as *mut i32;
    let bd: i32 = (*txfm_param).bd;
    av1_fwd_txfm2d_64x64.expect("non-null function pointer")(
        src_diff,
        dst_coeff,
        diff_stride,
        DCT_DCT as i32 as TX_TYPE,
        bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fwd_txfm")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    if (*txfm_param).bd == 8 {
        av1_lowbd_fwd_txfm.expect("non-null function pointer")(
            src_diff,
            coeff,
            diff_stride,
            txfm_param,
        );
    } else {
        av1_highbd_fwd_txfm(src_diff, coeff, diff_stride, txfm_param);
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_lowbd_fwd_txfm_c")]
pub unsafe extern "C-unwind" fn av1_lowbd_fwd_txfm_c(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    av1_highbd_fwd_txfm(src_diff, coeff, diff_stride, txfm_param);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_highbd_fwd_txfm")]
pub unsafe extern "C-unwind" fn av1_highbd_fwd_txfm(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    if cfg!(debug_assertions) as i32 != 0
        && av1_ext_tx_used[(*txfm_param).tx_set_type as usize][(*txfm_param).tx_type as usize] == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_ext_tx_used[txfm_param->tx_set_type][txfm_param->tx_type]\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/hybrid_fwd_txfm.c\0" as *const u8
                as *const core::ffi::c_char,
            248 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"av1_highbd_fwd_txfm\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let tx_size: TX_SIZE = (*txfm_param).tx_size;
    match tx_size as i32 {
        4 => {
            highbd_fwd_txfm_64x64(src_diff, coeff, diff_stride, txfm_param);
        }
        11 => {
            highbd_fwd_txfm_32x64(src_diff, coeff, diff_stride, txfm_param);
        }
        12 => {
            highbd_fwd_txfm_64x32(src_diff, coeff, diff_stride, txfm_param);
        }
        3 => {
            highbd_fwd_txfm_32x32(src_diff, coeff, diff_stride, txfm_param);
        }
        2 => {
            highbd_fwd_txfm_16x16(src_diff, coeff, diff_stride, txfm_param);
        }
        1 => {
            highbd_fwd_txfm_8x8(src_diff, coeff, diff_stride, txfm_param);
        }
        5 => {
            highbd_fwd_txfm_4x8(src_diff, coeff, diff_stride, txfm_param);
        }
        6 => {
            highbd_fwd_txfm_8x4(src_diff, coeff, diff_stride, txfm_param);
        }
        7 => {
            highbd_fwd_txfm_8x16(src_diff, coeff, diff_stride, txfm_param);
        }
        8 => {
            highbd_fwd_txfm_16x8(src_diff, coeff, diff_stride, txfm_param);
        }
        9 => {
            highbd_fwd_txfm_16x32(src_diff, coeff, diff_stride, txfm_param);
        }
        10 => {
            highbd_fwd_txfm_32x16(src_diff, coeff, diff_stride, txfm_param);
        }
        0 => {
            highbd_fwd_txfm_4x4(src_diff, coeff, diff_stride, txfm_param);
        }
        13 => {
            highbd_fwd_txfm_4x16(src_diff, coeff, diff_stride, txfm_param);
        }
        14 => {
            highbd_fwd_txfm_16x4(src_diff, coeff, diff_stride, txfm_param);
        }
        15 => {
            highbd_fwd_txfm_8x32(src_diff, coeff, diff_stride, txfm_param);
        }
        16 => {
            highbd_fwd_txfm_32x8(src_diff, coeff, diff_stride, txfm_param);
        }
        17 => {
            highbd_fwd_txfm_16x64(src_diff, coeff, diff_stride, txfm_param);
        }
        18 => {
            highbd_fwd_txfm_64x16(src_diff, coeff, diff_stride, txfm_param);
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/hybrid_fwd_txfm.c\0" as *const u8
                        as *const core::ffi::c_char,
                    311 as u32,
                    (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                        *b"av1_highbd_fwd_txfm\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn highbd_wht_fwd_txfm(
    tx_size: TX_SIZE,
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut tran_low_t,
) {
    match tx_size as i32 {
        0 => {
            aom_hadamard_4x4.expect("non-null function pointer")(src_diff, src_stride, coeff);
        }
        1 => {
            aom_highbd_hadamard_8x8.expect("non-null function pointer")(
                src_diff, src_stride, coeff,
            );
        }
        2 => {
            aom_highbd_hadamard_16x16.expect("non-null function pointer")(
                src_diff, src_stride, coeff,
            );
        }
        3 => {
            aom_highbd_hadamard_32x32.expect("non-null function pointer")(
                src_diff, src_stride, coeff,
            );
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/hybrid_fwd_txfm.c\0" as *const u8
                        as *const core::ffi::c_char,
                    331 as u32,
                    (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                        *b"highbd_wht_fwd_txfm\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn wht_fwd_txfm(
    tx_size: TX_SIZE,
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut tran_low_t,
) {
    match tx_size as i32 {
        0 => {
            aom_hadamard_4x4.expect("non-null function pointer")(src_diff, src_stride, coeff);
        }
        1 => {
            aom_hadamard_8x8.expect("non-null function pointer")(src_diff, src_stride, coeff);
        }
        2 => {
            aom_hadamard_16x16.expect("non-null function pointer")(src_diff, src_stride, coeff);
        }
        3 => {
            aom_hadamard_32x32.expect("non-null function pointer")(src_diff, src_stride, coeff);
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/hybrid_fwd_txfm.c\0" as *const u8
                        as *const core::ffi::c_char,
                    343 as u32,
                    (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                        *b"wht_fwd_txfm\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_quick_txfm")]
pub unsafe extern "C-unwind" fn av1_quick_txfm(
    use_hadamard: i32,
    tx_size: TX_SIZE,
    bd_info: BitDepthInfo,
    src_diff: *const i16,
    src_stride: i32,
    coeff: *mut tran_low_t,
) {
    if use_hadamard != 0 {
        if bd_info.use_highbitdepth_buf != 0 {
            highbd_wht_fwd_txfm(tx_size, src_diff, src_stride as isize, coeff);
        } else {
            wht_fwd_txfm(tx_size, src_diff, src_stride as isize, coeff);
        }
    } else {
        let mut txfm_param: TxfmParam = txfm_param {
            tx_type: 0,
            tx_size: 0,
            lossless: 0,
            bd: 0,
            is_hbd: 0,
            tx_set_type: 0,
            eob: 0,
        };
        txfm_param.tx_type = DCT_DCT as i32 as TX_TYPE;
        txfm_param.tx_size = tx_size;
        txfm_param.lossless = 0;
        txfm_param.bd = bd_info.bit_depth;
        txfm_param.is_hbd = bd_info.use_highbitdepth_buf;
        txfm_param.tx_set_type = EXT_TX_SET_ALL16 as i32 as TxSetType;
        av1_fwd_txfm(src_diff, coeff, src_stride, &raw mut txfm_param);
    };
}
