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

use crate::aom_dsp::aom_convolve::Plane2DMut;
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
fn copy_plane_u8_to_u16(mut src: Plane2DMut<'_, u8>, dst: &mut [u16; 4096]) {
    let tmp_stride = MAX_TX_SIZE as usize;
    let w = src.width();
    for r in 0..src.height() {
        for (d, &s) in dst[r * tmp_stride..r * tmp_stride + w]
            .iter_mut()
            .zip(src.row_mut(r).iter())
        {
            *d = u16::from(s);
        }
    }
}

#[inline]
fn copy_u16_to_plane_u8(src: &[u16; 4096], mut dst: Plane2DMut<'_, u8>) {
    let tmp_stride = MAX_TX_SIZE as usize;
    let w = dst.width();
    for r in 0..dst.height() {
        for (d, &s) in dst
            .row_mut(r)
            .iter_mut()
            .zip(&src[r * tmp_stride..r * tmp_stride + w])
        {
            *d = s as u8;
        }
    }
}

#[inline]
fn add_residual_4x4_plane(mut dst: Plane2DMut<'_, u16>, residual: &[[tran_low_t; 4]; 4], bd: i32) {
    for r in 0..4 {
        add_residual_row(dst.row_mut(r), &residual[r], bd);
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

type InvTxfm2dAddFn = unsafe fn(*const i32, *mut u16, i32, TX_TYPE, TX_SIZE, i32);

#[inline]
fn select_inv_txfm2d_add(tx_size: TX_SIZE) -> Option<InvTxfm2dAddFn> {
    match u32::from(tx_size) {
        TX_4X4 => Some(inv_txfm2d_add_raw::<4, 4, 16>),
        TX_8X8 => Some(inv_txfm2d_add_raw::<8, 8, 64>),
        TX_16X16 => Some(inv_txfm2d_add_raw::<16, 16, 256>),
        TX_32X32 => Some(inv_txfm2d_add_raw::<32, 32, 1024>),
        TX_64X64 => Some(inv_txfm2d_add_raw::<64, 64, 4096>),
        TX_4X8 => Some(inv_txfm2d_add_raw::<4, 8, 32>),
        TX_8X4 => Some(inv_txfm2d_add_raw::<8, 4, 32>),
        TX_8X16 => Some(inv_txfm2d_add_raw::<8, 16, 128>),
        TX_16X8 => Some(inv_txfm2d_add_raw::<16, 8, 128>),
        TX_16X32 => Some(inv_txfm2d_add_raw::<16, 32, 512>),
        TX_32X16 => Some(inv_txfm2d_add_raw::<32, 16, 512>),
        TX_32X64 => Some(inv_txfm2d_add_raw::<32, 64, 2048>),
        TX_64X32 => Some(inv_txfm2d_add_raw::<64, 32, 2048>),
        TX_4X16 => Some(inv_txfm2d_add_raw::<4, 16, 64>),
        TX_16X4 => Some(inv_txfm2d_add_raw::<16, 4, 64>),
        TX_8X32 => Some(inv_txfm2d_add_raw::<8, 32, 256>),
        TX_32X8 => Some(inv_txfm2d_add_raw::<32, 8, 256>),
        TX_16X64 => Some(inv_txfm2d_add_raw::<16, 64, 1024>),
        TX_64X16 => Some(inv_txfm2d_add_raw::<64, 16, 1024>),
        _ => {
            c_assert!(
                false,
                c"0 && \"Invalid transform size\"",
                c"upstream/aom/av1/common/idct.c",
                292,
                c"av1_highbd_inv_txfm_add_c"
            );
            None
        }
    }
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

#[inline]
fn prepare_inv_txfm_block(
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    eob: i32,
    lossless: i32,
    bd: i32,
    is_hbd: i32,
    is_inter: i32,
    reduced_tx_set: i32,
) -> TxfmParam {
    c_assert!(
        eob <= av1_get_max_eob(tx_size),
        c"eob <= av1_get_max_eob(tx_size)",
        c"upstream/aom/av1/common/idct.c",
        325,
        c"av1_inverse_transform_block"
    );
    let param = build_txfm_param(
        tx_size,
        tx_type,
        eob,
        lossless,
        bd,
        is_hbd,
        is_inter,
        reduced_tx_set,
    );
    c_assert!(
        av1_ext_tx_used[param.tx_set_type as usize][param.tx_type as usize] != 0,
        c"av1_ext_tx_used[txfm_param.tx_set_type][txfm_param.tx_type]",
        c"upstream/aom/av1/common/idct.c",
        330,
        c"av1_inverse_transform_block"
    );
    param
}

#[inline]
fn tx_dims(tx_size: TX_SIZE) -> (usize, usize) {
    (
        tx_size_wide[tx_size as usize] as usize,
        tx_size_high[tx_size as usize] as usize,
    )
}

#[inline]
fn prepare_inv_txfm_from_xd(
    xd: &MACROBLOCKD,
    mi0: &MB_MODE_INFO,
    tx_size: TX_SIZE,
    tx_type: TX_TYPE,
    eob: i32,
    is_hbd: i32,
    is_inter: i32,
    reduced_tx_set: i32,
) -> TxfmParam {
    prepare_inv_txfm_block(
        tx_size,
        tx_type,
        eob,
        xd.lossless[mi0.segment_id() as usize],
        xd.bd,
        is_hbd,
        is_inter,
        reduced_tx_set,
    )
}

// SAFETY: caller guarantees `input` points to 16 readable `tran_low_t`
// coefficients when `eob > 1` (or 1 when `eob <= 1`), and `dest` is a
// `CONVERT_TO_BYTEPTR`-encoded pointer to 4 readable and writable rows of 4
// `u16` pixels at `stride`.
pub unsafe extern "C-unwind" fn av1_highbd_iwht4x4_add(
    inp: *const tran_low_t,
    dest: *mut u8,
    st: i32,
    eob: i32,
    bd: i32,
) {
    let r = (eob > 1)
        .then(|| highbd_iwht4x4_16_residual(&*inp.cast()))
        .unwrap_or_else(|| highbd_iwht4x4_1_residual(inp.read()));
    let pl = Plane2DMut::from_raw(CONVERT_TO_SHORTPTR(dest), st as isize, 4, 4);
    add_residual_4x4_plane(pl, &r, bd);
}

// SAFETY: caller guarantees `txfm_param` points to a valid `TxfmParam`, `input`
// points to enough readable `tran_low_t` coefficients for `txfm_param.tx_size`
// (or 1 for lossless `eob <= 1`), and `dest` is a `CONVERT_TO_BYTEPTR`-encoded
// pointer to `tx_size_high` readable and writable rows of `tx_size_wide` `u16`
// pixels at `stride`.
pub unsafe extern "C-unwind" fn av1_highbd_inv_txfm_add_c(
    inp: *const tran_low_t,
    dest: *mut u8,
    st: i32,
    tp: *const TxfmParam,
) {
    let p = *tp;
    if validate_highbd_txfm_param(&p) {
        av1_highbd_iwht4x4_add(inp, dest, st, p.eob, p.bd);
    } else if let Some(f) = select_inv_txfm2d_add(p.tx_size) {
        f(
            cast_to_int32(inp),
            CONVERT_TO_SHORTPTR(dest),
            st,
            p.tx_type,
            p.tx_size,
            p.bd,
        );
    }
}

// SAFETY: caller guarantees `txfm_param` points to a valid `TxfmParam` with
// `bd == 8`, `dqcoeff` points to enough readable `tran_low_t` coefficients for
// `txfm_param.tx_size`, `dst` points to `tx_size_high` readable and writable
// rows of `tx_size_wide` `u8` pixels at `stride`, and `av1_highbd_inv_txfm_add`
// has been initialized by RTCD setup.
pub unsafe extern "C-unwind" fn av1_inv_txfm_add_c(
    dq: *const tran_low_t,
    dst: *mut u8,
    st: i32,
    tp: *const TxfmParam,
) {
    let ((w, h), mut tmp) = (
        tx_dims((*tp).tx_size),
        crate::platform::Aligned32([0u16; 4096]),
    );
    copy_plane_u8_to_u16(Plane2DMut::from_raw(dst, st as isize, w, h), &mut tmp.0);
    let bp = ((tmp.0.as_mut_ptr() as usize) >> 1) as *mut u8;
    av1_highbd_inv_txfm_add.unwrap()(dq, bp, MAX_TX_SIZE, tp);
    copy_u16_to_plane_u8(&tmp.0, Plane2DMut::from_raw(dst, st as isize, w, h));
}

// SAFETY: caller guarantees `xd` points to a valid `MACROBLOCKD` whose `mi[0]`
// and `cur_buf` are valid, `dqcoeff` points to enough readable `tran_low_t`
// coefficients for `tx_size`, `dst` points to `tx_size_high` readable and
// writable rows of `tx_size_wide` pixels (`u8`, or `CONVERT_TO_BYTEPTR`-encoded
// `u16` when high-bitdepth) at `stride`, and RTCD pointers are initialized.
pub unsafe extern "C-unwind" fn av1_inverse_transform_block(
    xd: *const MACROBLOCKD,
    dq: *const tran_low_t,
    _plane: i32,
    tt: TX_TYPE,
    ts: TX_SIZE,
    dst: *mut u8,
    st: i32,
    eob: i32,
    red: i32,
) {
    if eob == 0 {
        return;
    }
    let m = *(*xd).mi;
    let (hbd, inter) = (is_cur_buf_hbd(xd), is_inter_block(m));
    let tp = prepare_inv_txfm_from_xd(&*xd, &*m, ts, tt, eob, hbd, inter, red);
    let f = if tp.is_hbd != 0 {
        *av1_highbd_inv_txfm_add
    } else {
        *av1_inv_txfm_add
    };
    f.unwrap()(dq, dst, st, &raw const tp);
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
        av1_rtcd();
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
