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
use crate::av1::common::blockd::av1_ext_tx_used;
use crate::platform::c_assert;
use crate::types::*;

/// Safe 4x4 forward Walsh-Hadamard transform (lossless mode).
/// Takes 4 row-major rows of 4 `i16` residuals and returns 16 `tran_low_t`
/// coefficients scaled by `UNIT_QUANT_FACTOR`.
pub(crate) fn fwht4x4(input: &[[i16; 4]; 4]) -> [tran_low_t; 16] {
    let mut tmp = [0 as tran_low_t; 16];
    for i in 0..4 {
        let mut a1 = i64::from(input[0][i]);
        let mut b1 = i64::from(input[1][i]);
        let mut c1 = i64::from(input[2][i]);
        let mut d1 = i64::from(input[3][i]);
        a1 += b1;
        d1 -= c1;
        let e1 = (a1 - d1) >> 1;
        b1 = e1 - b1;
        c1 = e1 - c1;
        a1 -= c1;
        d1 += b1;
        tmp[4 * i] = a1 as tran_low_t;
        tmp[4 * i + 1] = c1 as tran_low_t;
        tmp[4 * i + 2] = d1 as tran_low_t;
        tmp[4 * i + 3] = b1 as tran_low_t;
    }

    let mut out = [0 as tran_low_t; 16];
    for i in 0..4 {
        let mut a1 = i64::from(tmp[i]);
        let mut b1 = i64::from(tmp[4 + i]);
        let mut c1 = i64::from(tmp[8 + i]);
        let mut d1 = i64::from(tmp[12 + i]);
        a1 += b1;
        d1 -= c1;
        let e1 = (a1 - d1) >> 1;
        b1 = e1 - b1;
        c1 = e1 - c1;
        a1 -= c1;
        d1 += b1;
        out[i] = (a1 * i64::from(UNIT_QUANT_FACTOR)) as tran_low_t;
        out[4 + i] = (c1 * i64::from(UNIT_QUANT_FACTOR)) as tran_low_t;
        out[8 + i] = (d1 * i64::from(UNIT_QUANT_FACTOR)) as tran_low_t;
        out[12 + i] = (b1 * i64::from(UNIT_QUANT_FACTOR)) as tran_low_t;
    }
    out
}

#[inline]
fn validate_highbd_fwd_txfm_param(param: &TxfmParam) {
    c_assert!(
        av1_ext_tx_used[param.tx_set_type as usize][param.tx_type as usize] != 0,
        c"av1_ext_tx_used[txfm_param->tx_set_type][txfm_param->tx_type]",
        c"upstream/aom/av1/encoder/hybrid_fwd_txfm.c",
        248,
        c"av1_highbd_fwd_txfm"
    );
    match u32::from(param.tx_size) {
        TX_4X4 if param.lossless != 0 => {
            c_assert!(
                u32::from(param.tx_type) == DCT_DCT,
                c"tx_type == DCT_DCT",
                c"upstream/aom/av1/encoder/hybrid_fwd_txfm.c",
                84,
                c"highbd_fwd_txfm_4x4"
            );
        }
        TX_32X64 => {
            c_assert!(
                u32::from(param.tx_type) == DCT_DCT,
                c"txfm_param->tx_type == DCT_DCT",
                c"upstream/aom/av1/encoder/hybrid_fwd_txfm.c",
                191,
                c"highbd_fwd_txfm_32x64"
            );
        }
        TX_64X32 => {
            c_assert!(
                u32::from(param.tx_type) == DCT_DCT,
                c"txfm_param->tx_type == DCT_DCT",
                c"upstream/aom/av1/encoder/hybrid_fwd_txfm.c",
                200,
                c"highbd_fwd_txfm_64x32"
            );
        }
        TX_16X64 => {
            c_assert!(
                u32::from(param.tx_type) == DCT_DCT,
                c"txfm_param->tx_type == DCT_DCT",
                c"upstream/aom/av1/encoder/hybrid_fwd_txfm.c",
                210,
                c"highbd_fwd_txfm_16x64"
            );
        }
        TX_64X16 => {
            c_assert!(
                u32::from(param.tx_type) == DCT_DCT,
                c"txfm_param->tx_type == DCT_DCT",
                c"upstream/aom/av1/encoder/hybrid_fwd_txfm.c",
                218,
                c"highbd_fwd_txfm_64x16"
            );
        }
        TX_64X64 => {
            c_assert!(
                u32::from(param.tx_type) == DCT_DCT,
                c"txfm_param->tx_type == DCT_DCT",
                c"upstream/aom/av1/encoder/hybrid_fwd_txfm.c",
                227,
                c"highbd_fwd_txfm_64x64"
            );
        }
        _ => {}
    }
}

#[inline]
fn build_quick_txfm_param(tx_size: TX_SIZE, bd_info: BitDepthInfo) -> TxfmParam {
    TxfmParam {
        tx_type: DCT_DCT as TX_TYPE,
        tx_size,
        lossless: 0,
        bd: bd_info.bit_depth,
        is_hbd: bd_info.use_highbitdepth_buf,
        tx_set_type: EXT_TX_SET_ALL16 as TxSetType,
        eob: 0,
    }
}

// SAFETY: caller guarantees `input` points to 4 readable rows of 4 `i16`
// residuals at `stride` and `output` points to 16 writable (possibly
// uninitialized) `tran_low_t` values.
#[inline]
unsafe fn fwht4x4_raw(input: *const i16, output: *mut tran_low_t, stride: i32) {
    let stride = stride as isize;
    let mut rows = [[0i16; 4]; 4];
    for (r, row) in rows.iter_mut().enumerate() {
        *row = input.offset(r as isize * stride).cast::<[i16; 4]>().read();
    }
    output.cast::<[tran_low_t; 16]>().write(fwht4x4(&rows));
}

// SAFETY: caller upholds `fwht4x4_raw`'s buffer contract.
pub unsafe extern "C-unwind" fn av1_fwht4x4_c(
    input: *const i16,
    output: *mut tran_low_t,
    stride: i32,
) {
    fwht4x4_raw(input, output, stride);
}

// SAFETY: caller guarantees `txfm_param` points to a valid `TxfmParam`,
// `src_diff` points to `tx_size_high` readable rows of `tx_size_wide` `i16`
// residuals at `diff_stride`, `coeff` is 32-byte aligned (as required by
// dispatched x86 AVX2 / 16-byte SSE2/SSE4.1 SIMD kernels) and points to enough
// writable (possibly uninitialized) `tran_low_t` entries for
// `txfm_param.tx_size`, and RTCD function pointers are initialized.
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
    }
}

// SAFETY: caller upholds `av1_highbd_fwd_txfm`'s buffer and RTCD contract.
pub unsafe extern "C-unwind" fn av1_lowbd_fwd_txfm_c(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    av1_highbd_fwd_txfm(src_diff, coeff, diff_stride, txfm_param);
}

// SAFETY: caller guarantees `txfm_param` points to a valid `TxfmParam`,
// `src_diff` points to `tx_size_high` readable rows of `tx_size_wide` `i16`
// residuals at `diff_stride`, `coeff` is 32-byte aligned (as required by
// dispatched x86 AVX2 / 16-byte SSE2/SSE4.1 SIMD kernels) and points to enough
// writable (possibly uninitialized) `tran_low_t` entries for
// `txfm_param.tx_size`, and RTCD forward-transform pointers are initialized.
pub unsafe extern "C-unwind" fn av1_highbd_fwd_txfm(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    let param = *txfm_param;
    validate_highbd_fwd_txfm_param(&param);

    let dst_coeff = coeff as *mut i32;
    let tx_type = param.tx_type;
    let bd = param.bd;

    match u32::from(param.tx_size) {
        TX_4X4 => {
            if param.lossless != 0 {
                av1_fwht4x4.expect("non-null function pointer")(src_diff, coeff, diff_stride);
            } else {
                av1_fwd_txfm2d_4x4.expect("non-null function pointer")(
                    src_diff,
                    dst_coeff,
                    diff_stride,
                    tx_type,
                    bd,
                );
            }
        }
        TX_8X8 => {
            av1_fwd_txfm2d_8x8.expect("non-null function pointer")(
                src_diff,
                dst_coeff,
                diff_stride,
                tx_type,
                bd,
            );
        }
        TX_16X16 => {
            av1_fwd_txfm2d_16x16.expect("non-null function pointer")(
                src_diff,
                dst_coeff,
                diff_stride,
                tx_type,
                bd,
            );
        }
        TX_32X32 => {
            av1_fwd_txfm2d_32x32.expect("non-null function pointer")(
                src_diff,
                dst_coeff,
                diff_stride,
                tx_type,
                bd,
            );
        }
        TX_64X64 => {
            av1_fwd_txfm2d_64x64.expect("non-null function pointer")(
                src_diff,
                dst_coeff,
                diff_stride,
                DCT_DCT as TX_TYPE,
                bd,
            );
        }
        TX_4X8 => {
            av1_fwd_txfm2d_4x8.expect("non-null function pointer")(
                src_diff,
                dst_coeff,
                diff_stride,
                tx_type,
                bd,
            );
        }
        TX_8X4 => {
            av1_fwd_txfm2d_8x4.expect("non-null function pointer")(
                src_diff,
                dst_coeff,
                diff_stride,
                tx_type,
                bd,
            );
        }
        TX_8X16 => {
            av1_fwd_txfm2d_8x16.expect("non-null function pointer")(
                src_diff,
                dst_coeff,
                diff_stride,
                tx_type,
                bd,
            );
        }
        TX_16X8 => {
            av1_fwd_txfm2d_16x8.expect("non-null function pointer")(
                src_diff,
                dst_coeff,
                diff_stride,
                tx_type,
                bd,
            );
        }
        TX_16X32 => {
            av1_fwd_txfm2d_16x32.expect("non-null function pointer")(
                src_diff,
                dst_coeff,
                diff_stride,
                tx_type,
                bd,
            );
        }
        TX_32X16 => {
            av1_fwd_txfm2d_32x16.expect("non-null function pointer")(
                src_diff,
                dst_coeff,
                diff_stride,
                tx_type,
                bd,
            );
        }
        TX_32X64 => {
            av1_fwd_txfm2d_32x64.expect("non-null function pointer")(
                src_diff,
                dst_coeff,
                diff_stride,
                tx_type,
                bd,
            );
        }
        TX_64X32 => {
            av1_fwd_txfm2d_64x32.expect("non-null function pointer")(
                src_diff,
                dst_coeff,
                diff_stride,
                tx_type,
                bd,
            );
        }
        TX_4X16 => {
            av1_fwd_txfm2d_4x16.expect("non-null function pointer")(
                src_diff,
                dst_coeff,
                diff_stride,
                tx_type,
                bd,
            );
        }
        TX_16X4 => {
            av1_fwd_txfm2d_16x4.expect("non-null function pointer")(
                src_diff,
                dst_coeff,
                diff_stride,
                tx_type,
                bd,
            );
        }
        TX_8X32 => {
            av1_fwd_txfm2d_8x32.expect("non-null function pointer")(
                src_diff,
                dst_coeff,
                diff_stride,
                tx_type,
                bd,
            );
        }
        TX_32X8 => {
            av1_fwd_txfm2d_32x8.expect("non-null function pointer")(
                src_diff,
                dst_coeff,
                diff_stride,
                tx_type,
                bd,
            );
        }
        TX_16X64 => {
            av1_fwd_txfm2d_16x64.expect("non-null function pointer")(
                src_diff,
                dst_coeff,
                diff_stride,
                DCT_DCT as TX_TYPE,
                bd,
            );
        }
        TX_64X16 => {
            av1_fwd_txfm2d_64x16.expect("non-null function pointer")(
                src_diff,
                dst_coeff,
                diff_stride,
                DCT_DCT as TX_TYPE,
                bd,
            );
        }
        _ => {
            c_assert!(
                false,
                c"0",
                c"upstream/aom/av1/encoder/hybrid_fwd_txfm.c",
                311,
                c"av1_highbd_fwd_txfm"
            );
        }
    }
}

// SAFETY: caller guarantees `src_diff` points to `tx_size_high` readable rows
// of `tx_size_wide` `i16` residuals at `src_stride`, `coeff` is 32-byte
// aligned (as required by dispatched x86 AVX2 / 16-byte SSE2/SSE4.1 Hadamard
// and forward-transform SIMD kernels) and points to enough writable (possibly
// uninitialized) `tran_low_t` entries for `tx_size`, and RTCD Hadamard and
// forward-transform function pointers are initialized.
pub unsafe extern "C-unwind" fn av1_quick_txfm(
    use_hadamard: i32,
    tx_size: TX_SIZE,
    bd_info: BitDepthInfo,
    src_diff: *const i16,
    src_stride: i32,
    coeff: *mut tran_low_t,
) {
    if use_hadamard != 0 {
        let stride = src_stride as isize;
        if bd_info.use_highbitdepth_buf != 0 {
            match u32::from(tx_size) {
                TX_4X4 => {
                    aom_hadamard_4x4.expect("non-null function pointer")(src_diff, stride, coeff);
                }
                TX_8X8 => {
                    aom_highbd_hadamard_8x8.expect("non-null function pointer")(
                        src_diff, stride, coeff,
                    );
                }
                TX_16X16 => {
                    aom_highbd_hadamard_16x16.expect("non-null function pointer")(
                        src_diff, stride, coeff,
                    );
                }
                TX_32X32 => {
                    aom_highbd_hadamard_32x32.expect("non-null function pointer")(
                        src_diff, stride, coeff,
                    );
                }
                _ => {
                    c_assert!(
                        false,
                        c"0",
                        c"upstream/aom/av1/encoder/hybrid_fwd_txfm.c",
                        331,
                        c"highbd_wht_fwd_txfm"
                    );
                }
            }
        } else {
            match u32::from(tx_size) {
                TX_4X4 => {
                    aom_hadamard_4x4.expect("non-null function pointer")(src_diff, stride, coeff);
                }
                TX_8X8 => {
                    aom_hadamard_8x8.expect("non-null function pointer")(src_diff, stride, coeff);
                }
                TX_16X16 => {
                    aom_hadamard_16x16.expect("non-null function pointer")(src_diff, stride, coeff);
                }
                TX_32X32 => {
                    aom_hadamard_32x32.expect("non-null function pointer")(src_diff, stride, coeff);
                }
                _ => {
                    c_assert!(
                        false,
                        c"0",
                        c"upstream/aom/av1/encoder/hybrid_fwd_txfm.c",
                        343,
                        c"wht_fwd_txfm"
                    );
                }
            }
        }
    } else {
        let mut txfm_param = build_quick_txfm_param(tx_size, bd_info);
        av1_fwd_txfm(src_diff, coeff, src_stride, &raw mut txfm_param);
    }
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;
    use crate::aom_dsp::aom_dsp_rtcd::aom_dsp_rtcd;
    use crate::av1::common::av1_inv_txfm2d::highbd_iwht4x4_16_residual;
    use crate::av1::common::av1_rtcd::av1_rtcd;

    #[test]
    fn fwht4x4_lossless_roundtrip_and_negative_stride_uninit_output() {
        let block: [[i16; 4]; 4] = [
            [12, -34, 56, -78],
            [90, -11, 22, -33],
            [-44, 55, -66, 77],
            [88, -99, 100, -101],
        ];
        let coeff = fwht4x4(&block);
        let recon = highbd_iwht4x4_16_residual(&coeff);
        for r in 0..4 {
            for c in 0..4 {
                assert_eq!(recon[r][c], i32::from(block[r][c]), "({r},{c})");
            }
        }

        // Raw shim with uninitialized output and negative stride.
        let mut padded = [0i16; 4 * 8];
        for r in 0..4 {
            padded[(3 - r) * 8..(3 - r) * 8 + 4].copy_from_slice(&block[r]);
        }
        let mut raw_out = [MaybeUninit::<tran_low_t>::uninit(); 16];
        // SAFETY: `padded` holds 4 rows of 8 `i16`; starting at row 3 with stride -8
        // reads rows 3, 2, 1, 0 in bounds, and `raw_out` holds 16 writable entries.
        unsafe {
            fwht4x4_raw(
                padded.as_ptr().add(3 * 8),
                raw_out.as_mut_ptr().cast::<tran_low_t>(),
                -8,
            );
        }
        for i in 0..16 {
            // SAFETY: `fwht4x4_raw` initialized all 16 entries.
            assert_eq!(unsafe { raw_out[i].assume_init() }, coeff[i]);
        }
    }

    #[test]
    fn hybrid_fwd_txfm_dispatches_lossless_and_quick_txfm() {
        // SAFETY: RTCD setup is idempotent and initializes all dispatch tables.
        unsafe {
            aom_dsp_rtcd();
            av1_rtcd();
        }
        let block = crate::platform::Aligned32([
            10i16, -20, 30, -40, 50, -60, 70, -80, 90, -100, 110, -120, 130, -140, 150, -160,
        ]);
        let mut param = TxfmParam {
            tx_type: DCT_DCT as TX_TYPE,
            tx_size: TX_4X4 as TX_SIZE,
            lossless: 1,
            bd: 10,
            is_hbd: 1,
            tx_set_type: EXT_TX_SET_ALL16 as TxSetType,
            eob: 0,
        };
        let mut out_lossless =
            crate::platform::Aligned32([MaybeUninit::<tran_low_t>::uninit(); 16]);
        // SAFETY: 32-byte-aligned 4x4 input and 16-element output buffers match `TX_4X4`.
        unsafe {
            av1_fwd_txfm(
                block.0.as_ptr(),
                out_lossless.0.as_mut_ptr().cast::<tran_low_t>(),
                4,
                &raw mut param,
            );
        }
        let rows: [[i16; 4]; 4] = [
            block.0[0..4].try_into().unwrap(),
            block.0[4..8].try_into().unwrap(),
            block.0[8..12].try_into().unwrap(),
            block.0[12..16].try_into().unwrap(),
        ];
        let expected = fwht4x4(&rows);
        for i in 0..16 {
            // SAFETY: lossless `av1_fwd_txfm` initialized all 16 entries.
            assert_eq!(unsafe { out_lossless.0[i].assume_init() }, expected[i]);
        }

        // `av1_quick_txfm` in both Hadamard and DCT modes.
        let bd_info = BitDepthInfo {
            bit_depth: 8,
            use_highbitdepth_buf: 0,
        };
        let mut out_had = crate::platform::Aligned32([MaybeUninit::<tran_low_t>::uninit(); 16]);
        let mut out_dct = crate::platform::Aligned32([MaybeUninit::<tran_low_t>::uninit(); 16]);
        // SAFETY: 32-byte-aligned 4x4 buffers at stride 4 with initialized RTCD tables.
        unsafe {
            av1_quick_txfm(
                1,
                TX_4X4 as TX_SIZE,
                bd_info,
                block.0.as_ptr(),
                4,
                out_had.0.as_mut_ptr().cast::<tran_low_t>(),
            );
            av1_quick_txfm(
                0,
                TX_4X4 as TX_SIZE,
                bd_info,
                block.0.as_ptr(),
                4,
                out_dct.0.as_mut_ptr().cast::<tran_low_t>(),
            );
        }
        // SAFETY: both `av1_quick_txfm` calls initialized all 16 outputs.
        assert_ne!(unsafe { out_had.0[0].assume_init() }, 0);
        assert_ne!(unsafe { out_dct.0[0].assume_init() }, 0);
    }
}
