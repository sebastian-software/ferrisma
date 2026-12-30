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

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::av1_inv_txfm2d::{
    add_residual_row, highbd_iwht4x4_16_residual, highbd_iwht4x4_1_residual, inv_txfm2d_add_raw,
};
use crate::av1::common::av1_rtcd::{av1_highbd_inv_txfm_add, av1_inv_txfm_add};
use crate::av1::common::blockd::{
    av1_ext_tx_used, av1_get_ext_tx_set_type, av1_get_max_eob, is_cur_buf_hbd, is_inter_block,
};
use crate::av1::common::common_data::{tx_size_2d, tx_size_high, tx_size_wide};
use crate::platform::c_assert;
use crate::types::*;

#[inline(always)]
pub(crate) fn cast_to_int32(input: *const tran_low_t) -> *const i32 {
    input as *const i32
}

pub extern "C-unwind" fn av1_get_tx_scale(tx_size: TX_SIZE) -> i32 {
    let pels = tx_size_2d[tx_size as usize];
    i32::from(pels > 256) + i32::from(pels > 1024)
}

#[inline]
fn copy_u8_to_u16_row(src: &[u8], dst: &mut [u16]) {
    for (d, &s) in dst.iter_mut().zip(src) {
        *d = u16::from(s);
    }
}

#[inline]
fn copy_u16_to_u8_row(src: &[u16], dst: &mut [u8]) {
    for (d, &s) in dst.iter_mut().zip(src) {
        *d = s as u8;
    }
}

#[inline]
fn validate_highbd_txfm_param(param: &TxfmParam) -> bool {
    c_assert!(
        av1_ext_tx_used[param.tx_set_type as usize][param.tx_type as usize] != 0,
        c"av1_ext_tx_used[txfm_param->tx_set_type][txfm_param->tx_type]",
        c"upstream/aom/av1/common/idct.c",
        229,
        c"av1_highbd_inv_txfm_add_c"
    );
    if u32::from(param.tx_size) == TX_4X4 && param.lossless != 0 {
        c_assert!(
            u32::from(param.tx_type) == DCT_DCT,
            c"tx_type == DCT_DCT",
            c"upstream/aom/av1/common/idct.c",
            51,
            c"highbd_inv_txfm_add_4x4_c"
        );
        return true;
    }
    if u32::from(param.tx_size) == TX_64X64 {
        c_assert!(
            u32::from(param.tx_type) == DCT_DCT,
            c"tx_type == DCT_DCT",
            c"upstream/aom/av1/common/idct.c",
            208,
            c"highbd_inv_txfm_add_64x64_c"
        );
    }
    false
}

#[inline]
fn build_txfm_param(
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    eob: i32,
    lossless: i32,
    bd: i32,
    is_hbd: i32,
    is_inter: i32,
    reduced_tx_set: i32,
) -> TxfmParam {
    let tx_set_type = av1_get_ext_tx_set_type(tx_size, is_inter, reduced_tx_set);
    TxfmParam {
        tx_type,
        tx_size,
        lossless,
        bd,
        is_hbd,
        tx_set_type,
        eob,
    }
}

// SAFETY: caller guarantees `input` points to 16 readable `tran_low_t`
// coefficients when `eob > 1` (or 1 when `eob <= 1`), and `dest` is a
// `CONVERT_TO_BYTEPTR`-encoded pointer to 4 readable and writable rows of 4
// `u16` pixels at `stride`.
pub unsafe extern "C-unwind" fn av1_highbd_iwht4x4_add(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    eob: i32,
    bd: i32,
) {
    let residual = if eob > 1 {
        let coeffs = input.cast::<[tran_low_t; 16]>().read();
        highbd_iwht4x4_16_residual(&coeffs)
    } else {
        highbd_iwht4x4_1_residual(input.read())
    };
    let dest16 = CONVERT_TO_SHORTPTR(dest);
    let stride = stride as isize;
    for r in 0..4usize {
        let row = core::slice::from_raw_parts_mut(dest16.offset(r as isize * stride), 4);
        add_residual_row(row, &residual[r], bd);
    }
}

// SAFETY: caller guarantees `txfm_param` points to a valid `TxfmParam`, `input`
// points to enough readable `tran_low_t` coefficients for `txfm_param.tx_size`
// (or 1 for lossless `eob <= 1`), and `dest` is a `CONVERT_TO_BYTEPTR`-encoded
// pointer to `tx_size_high` readable and writable rows of `tx_size_wide` `u16`
// pixels at `stride`.
pub unsafe extern "C-unwind" fn av1_highbd_inv_txfm_add_c(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let param = *txfm_param;
    if validate_highbd_txfm_param(&param) {
        av1_highbd_iwht4x4_add(input, dest, stride, param.eob, param.bd);
        return;
    }
    let src = cast_to_int32(input);
    let dst16 = CONVERT_TO_SHORTPTR(dest);
    let tx_type = param.tx_type;
    let tx_size = param.tx_size;
    let bd = param.bd;
    match u32::from(tx_size) {
        TX_4X4 => inv_txfm2d_add_raw::<4, 4, 16>(src, dst16, stride, tx_type, tx_size, bd),
        TX_8X8 => inv_txfm2d_add_raw::<8, 8, 64>(src, dst16, stride, tx_type, tx_size, bd),
        TX_16X16 => inv_txfm2d_add_raw::<16, 16, 256>(src, dst16, stride, tx_type, tx_size, bd),
        TX_32X32 => inv_txfm2d_add_raw::<32, 32, 1024>(src, dst16, stride, tx_type, tx_size, bd),
        TX_64X64 => inv_txfm2d_add_raw::<64, 64, 4096>(src, dst16, stride, tx_type, tx_size, bd),
        TX_4X8 => inv_txfm2d_add_raw::<4, 8, 32>(src, dst16, stride, tx_type, tx_size, bd),
        TX_8X4 => inv_txfm2d_add_raw::<8, 4, 32>(src, dst16, stride, tx_type, tx_size, bd),
        TX_8X16 => inv_txfm2d_add_raw::<8, 16, 128>(src, dst16, stride, tx_type, tx_size, bd),
        TX_16X8 => inv_txfm2d_add_raw::<16, 8, 128>(src, dst16, stride, tx_type, tx_size, bd),
        TX_16X32 => inv_txfm2d_add_raw::<16, 32, 512>(src, dst16, stride, tx_type, tx_size, bd),
        TX_32X16 => inv_txfm2d_add_raw::<32, 16, 512>(src, dst16, stride, tx_type, tx_size, bd),
        TX_32X64 => inv_txfm2d_add_raw::<32, 64, 2048>(src, dst16, stride, tx_type, tx_size, bd),
        TX_64X32 => inv_txfm2d_add_raw::<64, 32, 2048>(src, dst16, stride, tx_type, tx_size, bd),
        TX_4X16 => inv_txfm2d_add_raw::<4, 16, 64>(src, dst16, stride, tx_type, tx_size, bd),
        TX_16X4 => inv_txfm2d_add_raw::<16, 4, 64>(src, dst16, stride, tx_type, tx_size, bd),
        TX_8X32 => inv_txfm2d_add_raw::<8, 32, 256>(src, dst16, stride, tx_type, tx_size, bd),
        TX_32X8 => inv_txfm2d_add_raw::<32, 8, 256>(src, dst16, stride, tx_type, tx_size, bd),
        TX_16X64 => inv_txfm2d_add_raw::<16, 64, 1024>(src, dst16, stride, tx_type, tx_size, bd),
        TX_64X16 => inv_txfm2d_add_raw::<64, 16, 1024>(src, dst16, stride, tx_type, tx_size, bd),
        _ => {
            c_assert!(
                false,
                c"0 && \"Invalid transform size\"",
                c"upstream/aom/av1/common/idct.c",
                292,
                c"av1_highbd_inv_txfm_add_c"
            );
        }
    }
}

// SAFETY: caller guarantees `txfm_param` points to a valid `TxfmParam` with
// `bd == 8`, `dqcoeff` points to enough readable `tran_low_t` coefficients for
// `txfm_param.tx_size`, `dst` points to `tx_size_high` readable and writable
// rows of `tx_size_wide` `u8` pixels at `stride`, and `av1_highbd_inv_txfm_add`
// has been initialized by RTCD setup.
pub unsafe extern "C-unwind" fn av1_inv_txfm_add_c(
    dqcoeff: *const tran_low_t,
    dst: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let tx_size = (*txfm_param).tx_size;
    let mut tmp: crate::platform::Aligned32<[u16; 4096]> = crate::platform::Aligned32([0; 4096]);
    let tmp_stride = MAX_TX_SIZE as usize;
    let w = tx_size_wide[tx_size as usize] as usize;
    let h = tx_size_high[tx_size as usize] as usize;
    let stride = stride as isize;
    for r in 0..h {
        let src_row = core::slice::from_raw_parts(dst.offset(r as isize * stride), w);
        copy_u8_to_u16_row(src_row, &mut tmp.0[r * tmp_stride..r * tmp_stride + w]);
    }
    av1_highbd_inv_txfm_add.expect("non-null function pointer")(
        dqcoeff,
        ((tmp.0.as_mut_ptr() as usize) >> 1) as *mut u8,
        MAX_TX_SIZE,
        txfm_param,
    );
    for r in 0..h {
        let dst_row = core::slice::from_raw_parts_mut(dst.offset(r as isize * stride), w);
        copy_u16_to_u8_row(&tmp.0[r * tmp_stride..r * tmp_stride + w], dst_row);
    }
}

// SAFETY: caller guarantees `xd` points to a valid `MACROBLOCKD` whose `mi[0]`
// and `cur_buf` are valid, `dqcoeff` points to enough readable `tran_low_t`
// coefficients for `tx_size`, `dst` points to `tx_size_high` readable and
// writable rows of `tx_size_wide` pixels (`u8`, or `CONVERT_TO_BYTEPTR`-encoded
// `u16` when high-bitdepth) at `stride`, and RTCD pointers are initialized.
pub unsafe extern "C-unwind" fn av1_inverse_transform_block(
    xd: *const MACROBLOCKD,
    dqcoeff: *const tran_low_t,
    _plane: i32,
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
    c_assert!(
        eob <= av1_get_max_eob(tx_size),
        c"eob <= av1_get_max_eob(tx_size)",
        c"upstream/aom/av1/common/idct.c",
        325,
        c"av1_inverse_transform_block"
    );
    let mi0 = *(*xd).mi.offset(0);
    let lossless = (*xd).lossless[(*mi0).segment_id() as usize];
    let txfm_param = build_txfm_param(
        tx_size,
        tx_type,
        eob,
        lossless,
        (*xd).bd,
        is_cur_buf_hbd(xd),
        is_inter_block(mi0),
        reduced_tx_set,
    );
    c_assert!(
        av1_ext_tx_used[txfm_param.tx_set_type as usize][txfm_param.tx_type as usize] != 0,
        c"av1_ext_tx_used[txfm_param.tx_set_type][txfm_param.tx_type]",
        c"upstream/aom/av1/common/idct.c",
        330,
        c"av1_inverse_transform_block"
    );
    if txfm_param.is_hbd != 0 {
        av1_highbd_inv_txfm_add.expect("non-null function pointer")(
            dqcoeff,
            dst,
            stride,
            &raw const txfm_param,
        );
    } else {
        av1_inv_txfm_add.expect("non-null function pointer")(
            dqcoeff,
            dst,
            stride,
            &raw const txfm_param,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::av1::common::av1_inv_txfm2d::inv_txfm2d_add_slice;
    use crate::av1::common::av1_rtcd::av1_rtcd;

    #[test]
    fn get_tx_scale_matches_block_area_thresholds() {
        assert_eq!(av1_get_tx_scale(TX_4X4 as TX_SIZE), 0);
        assert_eq!(av1_get_tx_scale(TX_16X16 as TX_SIZE), 0);
        assert_eq!(av1_get_tx_scale(TX_16X32 as TX_SIZE), 1);
        assert_eq!(av1_get_tx_scale(TX_32X32 as TX_SIZE), 1);
        assert_eq!(av1_get_tx_scale(TX_32X64 as TX_SIZE), 2);
        assert_eq!(av1_get_tx_scale(TX_64X64 as TX_SIZE), 2);
    }

    #[test]
    fn highbd_iwht4x4_add_handles_dc_full_and_negative_stride() {
        for bd in [8, 10, 12] {
            let max_pel = ((1u32 << bd) - 1) as u16;
            let mut dst = crate::platform::Aligned32([100u16; 64]);
            let mut coeffs = [0 as tran_low_t; 16];
            coeffs[0] = 40 << UNIT_QUANT_SHIFT;
            // SAFETY: `dst.0` is 32-byte aligned and holds 4 rows of 4 `u16` at stride 8.
            unsafe {
                av1_highbd_iwht4x4_add(
                    coeffs.as_ptr(),
                    ((dst.0.as_mut_ptr() as usize) >> 1) as *mut u8,
                    8,
                    1,
                    bd,
                );
            }
            for r in 0..4 {
                for c in 0..4 {
                    assert_eq!(dst.0[r * 8 + c], 110.min(max_pel));
                }
            }

            // Full 16-coeff WHT with positive vs negative stride.
            for (i, slot) in coeffs.iter_mut().enumerate() {
                *slot = (((i as i32 * 13) % 29) - 14) << UNIT_QUANT_SHIFT;
            }
            let mut pos_dst = crate::platform::Aligned32([120u16; 4 * 8]);
            let mut neg_dst = crate::platform::Aligned32([120u16; 4 * 8]);
            // SAFETY: both buffers are 32-byte aligned with 4 rows of 8 `u16`; negative
            // stride starts at row 3.
            unsafe {
                av1_highbd_iwht4x4_add(
                    coeffs.as_ptr(),
                    ((pos_dst.0.as_mut_ptr() as usize) >> 1) as *mut u8,
                    8,
                    16,
                    bd,
                );
                av1_highbd_iwht4x4_add(
                    coeffs.as_ptr(),
                    ((neg_dst.0.as_mut_ptr().add(3 * 8) as usize) >> 1) as *mut u8,
                    -8,
                    16,
                    bd,
                );
            }
            for r in 0..4 {
                assert_eq!(
                    &pos_dst.0[r * 8..r * 8 + 4],
                    &neg_dst.0[(3 - r) * 8..(3 - r) * 8 + 4]
                );
            }
        }
    }

    #[test]
    fn dispatched_inv_txfm_matches_safe_core_across_bitdepths() {
        // SAFETY: idempotent RTCD table initialization.
        unsafe {
            av1_rtcd();
        }
        let mut lossy_coeffs = [0 as tran_low_t; 32];
        for (i, slot) in lossy_coeffs.iter_mut().enumerate() {
            *slot = ((i as i32 * 37) % 211) - 105;
        }
        for bd in [8, 10, 12] {
            let mut dst_rtcd = crate::platform::Aligned32([200u16; 64]);
            let mut dst_safe = [200u16; 64];
            let param = build_txfm_param(
                TX_8X4 as TX_SIZE,
                ADST_FLIPADST as TX_TYPE,
                32,
                0,
                bd,
                1,
                1,
                0,
            );
            assert!(!validate_highbd_txfm_param(&param));
            inv_txfm2d_add_slice(
                &lossy_coeffs,
                &mut dst_safe,
                8,
                ADST_FLIPADST as TX_TYPE,
                TX_8X4 as TX_SIZE,
                bd,
            );
            // SAFETY: `dst_rtcd.0` is 32-byte aligned and holds 4 rows of 8 `u16` at stride 8.
            unsafe {
                av1_highbd_inv_txfm_add.expect("rtcd initialized")(
                    lossy_coeffs.as_ptr(),
                    ((dst_rtcd.0.as_mut_ptr() as usize) >> 1) as *mut u8,
                    8,
                    &raw const param,
                );
            }
            assert_eq!(dst_rtcd.0, dst_safe, "bd={bd}");
        }

        // Low-bitdepth 8-bit dispatch matches safe slice core and clips to 0..=255.
        let mut lbd_coeffs = [0 as tran_low_t; 16];
        lbd_coeffs[0] = 800;
        lbd_coeffs[1] = -300;
        lbd_coeffs[4] = 250;
        lbd_coeffs[5] = -120;
        let param = build_txfm_param(TX_4X4 as TX_SIZE, FLIPADST_DCT as TX_TYPE, 6, 0, 8, 0, 1, 0);
        let mut dst_u8 = [128u8; 4 * 8];
        let mut dst_u16 = [128u16; 4 * 8];
        inv_txfm2d_add_slice(
            &lbd_coeffs,
            &mut dst_u16,
            8,
            FLIPADST_DCT as TX_TYPE,
            TX_4X4 as TX_SIZE,
            8,
        );
        // SAFETY: `dst_u8` holds 4 rows of 8 `u8` pixels at stride 8.
        unsafe {
            av1_inv_txfm_add.expect("rtcd initialized")(
                lbd_coeffs.as_ptr(),
                dst_u8.as_mut_ptr(),
                8,
                &raw const param,
            );
        }
        for r in 0..4 {
            for c in 0..4 {
                assert_eq!(u16::from(dst_u8[r * 8 + c]), dst_u16[r * 8 + c]);
            }
        }
    }
}
