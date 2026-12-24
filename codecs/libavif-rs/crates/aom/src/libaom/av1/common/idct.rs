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

// Ported from upstream/aom/av1/common/idct.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::common::av1_inv_txfm2d::{
    av1_highbd_iwht4x4_16_add_c, av1_highbd_iwht4x4_1_add_c, av1_inv_txfm2d_add_16x16_c,
    av1_inv_txfm2d_add_16x32_c, av1_inv_txfm2d_add_16x4_c, av1_inv_txfm2d_add_16x64_c,
    av1_inv_txfm2d_add_16x8_c, av1_inv_txfm2d_add_32x16_c, av1_inv_txfm2d_add_32x32_c,
    av1_inv_txfm2d_add_32x64_c, av1_inv_txfm2d_add_32x8_c, av1_inv_txfm2d_add_4x16_c,
    av1_inv_txfm2d_add_4x4_c, av1_inv_txfm2d_add_4x8_c, av1_inv_txfm2d_add_64x16_c,
    av1_inv_txfm2d_add_64x32_c, av1_inv_txfm2d_add_64x64_c, av1_inv_txfm2d_add_8x16_c,
    av1_inv_txfm2d_add_8x32_c, av1_inv_txfm2d_add_8x4_c, av1_inv_txfm2d_add_8x8_c,
};
use crate::av1::common::av1_rtcd::{av1_highbd_inv_txfm_add, av1_inv_txfm_add};
use crate::types::*;

static tx_size_wide: [i32; 19] = [
    4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64,
];
static tx_size_high: [i32; 19] = [
    4, 8, 16, 32, 64, 8, 4, 16, 8, 32, 16, 64, 32, 16, 4, 32, 8, 64, 16,
];
static tx_size_2d: [i32; 20] = [
    16, 64, 256, 1024, 4096, 32, 32, 128, 128, 512, 512, 2048, 2048, 64, 64, 256, 256, 1024, 1024,
    0,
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
#[inline]
unsafe extern "C-unwind" fn is_intrabc_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (*mbmi).use_intrabc() as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_inter_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_intrabc_block(mbmi) != 0 || (*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        1
    } else {
        0
    };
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
extern "C-unwind" fn cast_to_int32(input: *const tran_low_t) -> *const i32 {
    return input as *const i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_tx_scale")]
pub extern "C-unwind" fn av1_get_tx_scale(tx_size: TX_SIZE) -> i32 {
    let pels: i32 = tx_size_2d[tx_size as usize];
    return (pels > 256) as i32 + (pels > 1024) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_iwht4x4_add"
)]
pub unsafe extern "C-unwind" fn av1_highbd_iwht4x4_add(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    eob: i32,
    bd: i32,
) {
    if eob > 1 {
        av1_highbd_iwht4x4_16_add_c(input, dest, stride, bd);
    } else {
        av1_highbd_iwht4x4_1_add_c(input, dest, stride, bd);
    };
}
unsafe extern "C-unwind" fn highbd_inv_txfm_add_4x4_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    if cfg!(debug_assertions) as i32 != 0
        && av1_ext_tx_used[(*txfm_param).tx_set_type as usize][(*txfm_param).tx_type as usize] == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_ext_tx_used[txfm_param->tx_set_type][txfm_param->tx_type]\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/idct.c\0" as *const u8 as *const core::ffi::c_char,
            44 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"highbd_inv_txfm_add_4x4_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let eob: i32 = (*txfm_param).eob;
    let bd: i32 = (*txfm_param).bd;
    let lossless: i32 = (*txfm_param).lossless;
    let src: *const i32 = cast_to_int32(input);
    let tx_type: TX_TYPE = (*txfm_param).tx_type;
    if lossless != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !(tx_type as i32 == DCT_DCT as i32) {
            crate::platform::ferrisma_assert_fail(
                b"tx_type == DCT_DCT\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/idct.c\0" as *const u8 as *const core::ffi::c_char,
                51 as u32,
                (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                    *b"highbd_inv_txfm_add_4x4_c\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        av1_highbd_iwht4x4_add(input, dest, stride, eob, bd);
        return;
    }
    av1_inv_txfm2d_add_4x4_c(src, ((dest as usize) << 1) as *mut u16, stride, tx_type, bd);
}
unsafe extern "C-unwind" fn highbd_inv_txfm_add_4x8_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    if cfg!(debug_assertions) as i32 != 0
        && av1_ext_tx_used[(*txfm_param).tx_set_type as usize][(*txfm_param).tx_type as usize] == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_ext_tx_used[txfm_param->tx_set_type][txfm_param->tx_type]\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/idct.c\0" as *const u8 as *const core::ffi::c_char,
            61 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"highbd_inv_txfm_add_4x8_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let src: *const i32 = cast_to_int32(input);
    av1_inv_txfm2d_add_4x8_c(
        src,
        ((dest as usize) << 1) as *mut u16,
        stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_inv_txfm_add_8x4_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    if cfg!(debug_assertions) as i32 != 0
        && av1_ext_tx_used[(*txfm_param).tx_set_type as usize][(*txfm_param).tx_type as usize] == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_ext_tx_used[txfm_param->tx_set_type][txfm_param->tx_type]\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/idct.c\0" as *const u8 as *const core::ffi::c_char,
            69 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"highbd_inv_txfm_add_8x4_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let src: *const i32 = cast_to_int32(input);
    av1_inv_txfm2d_add_8x4_c(
        src,
        ((dest as usize) << 1) as *mut u16,
        stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_inv_txfm_add_16x32_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let src: *const i32 = cast_to_int32(input);
    av1_inv_txfm2d_add_16x32_c(
        src,
        ((dest as usize) << 1) as *mut u16,
        stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_inv_txfm_add_32x16_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let src: *const i32 = cast_to_int32(input);
    av1_inv_txfm2d_add_32x16_c(
        src,
        ((dest as usize) << 1) as *mut u16,
        stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_inv_txfm_add_16x4_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let src: *const i32 = cast_to_int32(input);
    av1_inv_txfm2d_add_16x4_c(
        src,
        ((dest as usize) << 1) as *mut u16,
        stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_inv_txfm_add_4x16_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let src: *const i32 = cast_to_int32(input);
    av1_inv_txfm2d_add_4x16_c(
        src,
        ((dest as usize) << 1) as *mut u16,
        stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_inv_txfm_add_32x8_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let src: *const i32 = cast_to_int32(input);
    av1_inv_txfm2d_add_32x8_c(
        src,
        ((dest as usize) << 1) as *mut u16,
        stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_inv_txfm_add_8x32_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let src: *const i32 = cast_to_int32(input);
    av1_inv_txfm2d_add_8x32_c(
        src,
        ((dest as usize) << 1) as *mut u16,
        stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_inv_txfm_add_32x64_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let src: *const i32 = cast_to_int32(input);
    av1_inv_txfm2d_add_32x64_c(
        src,
        ((dest as usize) << 1) as *mut u16,
        stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_inv_txfm_add_64x32_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let src: *const i32 = cast_to_int32(input);
    av1_inv_txfm2d_add_64x32_c(
        src,
        ((dest as usize) << 1) as *mut u16,
        stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_inv_txfm_add_16x64_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let src: *const i32 = cast_to_int32(input);
    av1_inv_txfm2d_add_16x64_c(
        src,
        ((dest as usize) << 1) as *mut u16,
        stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_inv_txfm_add_64x16_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let src: *const i32 = cast_to_int32(input);
    av1_inv_txfm2d_add_64x16_c(
        src,
        ((dest as usize) << 1) as *mut u16,
        stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_inv_txfm_add_8x8_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let bd: i32 = (*txfm_param).bd;
    let tx_type: TX_TYPE = (*txfm_param).tx_type;
    let src: *const i32 = cast_to_int32(input);
    av1_inv_txfm2d_add_8x8_c(src, ((dest as usize) << 1) as *mut u16, stride, tx_type, bd);
}
unsafe extern "C-unwind" fn highbd_inv_txfm_add_16x16_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let bd: i32 = (*txfm_param).bd;
    let tx_type: TX_TYPE = (*txfm_param).tx_type;
    let src: *const i32 = cast_to_int32(input);
    av1_inv_txfm2d_add_16x16_c(src, ((dest as usize) << 1) as *mut u16, stride, tx_type, bd);
}
unsafe extern "C-unwind" fn highbd_inv_txfm_add_8x16_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let src: *const i32 = cast_to_int32(input);
    av1_inv_txfm2d_add_8x16_c(
        src,
        ((dest as usize) << 1) as *mut u16,
        stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_inv_txfm_add_16x8_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let src: *const i32 = cast_to_int32(input);
    av1_inv_txfm2d_add_16x8_c(
        src,
        ((dest as usize) << 1) as *mut u16,
        stride,
        (*txfm_param).tx_type,
        (*txfm_param).bd,
    );
}
unsafe extern "C-unwind" fn highbd_inv_txfm_add_32x32_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let bd: i32 = (*txfm_param).bd;
    let tx_type: TX_TYPE = (*txfm_param).tx_type;
    let src: *const i32 = cast_to_int32(input);
    av1_inv_txfm2d_add_32x32_c(src, ((dest as usize) << 1) as *mut u16, stride, tx_type, bd);
}
unsafe extern "C-unwind" fn highbd_inv_txfm_add_64x64_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let bd: i32 = (*txfm_param).bd;
    let tx_type: TX_TYPE = (*txfm_param).tx_type;
    let src: *const i32 = cast_to_int32(input);
    if cfg!(debug_assertions) as i32 != 0 && !(tx_type as i32 == DCT_DCT as i32) {
        crate::platform::ferrisma_assert_fail(
            b"tx_type == DCT_DCT\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/idct.c\0" as *const u8 as *const core::ffi::c_char,
            208 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"highbd_inv_txfm_add_64x64_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    av1_inv_txfm2d_add_64x64_c(src, ((dest as usize) << 1) as *mut u16, stride, tx_type, bd);
}
unsafe extern "C-unwind" fn init_txfm_param(
    xd: *const MACROBLOCKD,
    plane: i32,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    eob: i32,
    reduced_tx_set: i32,
    txfm_param: *mut TxfmParam,
) {
    (*txfm_param).tx_type = tx_type;
    (*txfm_param).tx_size = tx_size;
    (*txfm_param).eob = eob;
    (*txfm_param).lossless = (*xd).lossless[(**((*xd).mi).offset(0)).segment_id() as usize];
    (*txfm_param).bd = (*xd).bd;
    (*txfm_param).is_hbd = is_cur_buf_hbd(xd);
    (*txfm_param).tx_set_type = av1_get_ext_tx_set_type(
        (*txfm_param).tx_size,
        is_inter_block(*((*xd).mi).offset(0)),
        reduced_tx_set,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_inv_txfm_add_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_inv_txfm_add_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    if cfg!(debug_assertions) as i32 != 0
        && av1_ext_tx_used[(*txfm_param).tx_set_type as usize][(*txfm_param).tx_type as usize] == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_ext_tx_used[txfm_param->tx_set_type][txfm_param->tx_type]\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/idct.c\0" as *const u8 as *const core::ffi::c_char,
            229 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"av1_highbd_inv_txfm_add_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let tx_size: TX_SIZE = (*txfm_param).tx_size;
    match tx_size as i32 {
        3 => {
            highbd_inv_txfm_add_32x32_c(input, dest, stride, txfm_param);
        }
        2 => {
            highbd_inv_txfm_add_16x16_c(input, dest, stride, txfm_param);
        }
        1 => {
            highbd_inv_txfm_add_8x8_c(input, dest, stride, txfm_param);
        }
        5 => {
            highbd_inv_txfm_add_4x8_c(input, dest, stride, txfm_param);
        }
        6 => {
            highbd_inv_txfm_add_8x4_c(input, dest, stride, txfm_param);
        }
        7 => {
            highbd_inv_txfm_add_8x16_c(input, dest, stride, txfm_param);
        }
        8 => {
            highbd_inv_txfm_add_16x8_c(input, dest, stride, txfm_param);
        }
        9 => {
            highbd_inv_txfm_add_16x32_c(input, dest, stride, txfm_param);
        }
        10 => {
            highbd_inv_txfm_add_32x16_c(input, dest, stride, txfm_param);
        }
        4 => {
            highbd_inv_txfm_add_64x64_c(input, dest, stride, txfm_param);
        }
        11 => {
            highbd_inv_txfm_add_32x64_c(input, dest, stride, txfm_param);
        }
        12 => {
            highbd_inv_txfm_add_64x32_c(input, dest, stride, txfm_param);
        }
        17 => {
            highbd_inv_txfm_add_16x64_c(input, dest, stride, txfm_param);
        }
        18 => {
            highbd_inv_txfm_add_64x16_c(input, dest, stride, txfm_param);
        }
        0 => {
            highbd_inv_txfm_add_4x4_c(input, dest, stride, txfm_param);
        }
        14 => {
            highbd_inv_txfm_add_16x4_c(input, dest, stride, txfm_param);
        }
        13 => {
            highbd_inv_txfm_add_4x16_c(input, dest, stride, txfm_param);
        }
        15 => {
            highbd_inv_txfm_add_8x32_c(input, dest, stride, txfm_param);
        }
        16 => {
            highbd_inv_txfm_add_32x8_c(input, dest, stride, txfm_param);
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid transform size\"\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/idct.c\0" as *const u8 as *const core::ffi::c_char,
                    292 as u32,
                    (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                        *b"av1_highbd_inv_txfm_add_c\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_inv_txfm_add_c")]
pub unsafe extern "C-unwind" fn av1_inv_txfm_add_c(
    dqcoeff: *const tran_low_t,
    dst: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let tx_size: TX_SIZE = (*txfm_param).tx_size;
    let mut tmp: crate::platform::Aligned32<[u16; 4096]> = crate::platform::Aligned32([0; 4096]);
    let tmp_stride: i32 = MAX_TX_SIZE;
    let w: i32 = tx_size_wide[tx_size as usize];
    let h: i32 = tx_size_high[tx_size as usize];
    let mut r: i32 = 0;
    while r < h {
        let mut c: i32 = 0;
        while c < w {
            tmp.0[(r * tmp_stride + c) as usize] = *dst.offset((r * stride + c) as isize) as u16;
            c += 1;
        }
        r += 1;
    }
    av1_highbd_inv_txfm_add.expect("non-null function pointer")(
        dqcoeff,
        (tmp.0.as_mut_ptr() as usize >> 1) as *mut u8,
        tmp_stride,
        txfm_param,
    );
    let mut r_0: i32 = 0;
    while r_0 < h {
        let mut c_0: i32 = 0;
        while c_0 < w {
            *dst.offset((r_0 * stride + c_0) as isize) =
                tmp.0[(r_0 * tmp_stride + c_0) as usize] as u8;
            c_0 += 1;
        }
        r_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inverse_transform_block"
)]
pub unsafe extern "C-unwind" fn av1_inverse_transform_block(
    xd: *const MACROBLOCKD,
    dqcoeff: *const tran_low_t,
    plane: i32,
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    dst: *mut u8,
    stride: i32,
    eob: i32,
    reduced_tx_set: i32,
) {
    if eob == 0 {
        return;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(eob <= av1_get_max_eob(tx_size)) {
        crate::platform::ferrisma_assert_fail(
            b"eob <= av1_get_max_eob(tx_size)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/idct.c\0" as *const u8 as *const core::ffi::c_char,
            325 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"av1_inverse_transform_block\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut txfm_param: TxfmParam = txfm_param {
        tx_type: 0,
        tx_size: 0,
        lossless: 0,
        bd: 0,
        is_hbd: 0,
        tx_set_type: 0,
        eob: 0,
    };
    init_txfm_param(
        xd,
        plane,
        tx_size,
        tx_type,
        eob,
        reduced_tx_set,
        &raw mut txfm_param,
    );
    if cfg!(debug_assertions) as i32 != 0
        && av1_ext_tx_used[txfm_param.tx_set_type as usize][txfm_param.tx_type as usize] == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_ext_tx_used[txfm_param.tx_set_type][txfm_param.tx_type]\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/idct.c\0" as *const u8 as *const core::ffi::c_char,
            330 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"av1_inverse_transform_block\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if txfm_param.is_hbd != 0 {
        av1_highbd_inv_txfm_add.expect("non-null function pointer")(
            dqcoeff,
            dst,
            stride,
            &raw mut txfm_param,
        );
    } else {
        av1_inv_txfm_add.expect("non-null function pointer")(
            dqcoeff,
            dst,
            stride,
            &raw mut txfm_param,
        );
    };
}
