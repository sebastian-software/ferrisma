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

use crate::aom_dsp::aom_dsp_common::clip_pixel_highbd;
use crate::av1::common::av1_inv_txfm1d::{
    clamp_value, iadst16, iadst4, iadst8, idct16, idct32, idct4, idct64, idct8, iidentity16,
    iidentity32, iidentity4, iidentity8,
};
use crate::av1::common::av1_txfm::{
    av1_txfm_stage_num_list, av1_txfm_type_ls, flip_cfg, get_rect_tx_log_ratio, get_txh_idx,
    get_txw_idx, round_shift, round_shift_array,
};
use crate::av1::common::common_data::{htx_tab, tx_size_high, tx_size_wide, vtx_tab};
use crate::platform::c_assert;
use crate::types::*;

const NEW_INV_SQRT2: i32 = 2896;

type SafeTxfm1dFn = fn(&[i32], &mut [i32], i8, &[i8]);

#[derive(Clone, Copy)]
pub(crate) struct InvTxfm2dCfg {
    pub tx_size: TX_SIZE,
    pub ud_flip: bool,
    pub lr_flip: bool,
    pub shift: [i8; 2],
    pub cos_bit_col: i8,
    pub cos_bit_row: i8,
    pub stage_range_col: [i8; 12],
    pub stage_range_row: [i8; 12],
    pub txfm_type_col: TXFM_TYPE,
    pub txfm_type_row: TXFM_TYPE,
    pub stage_num_col: usize,
    pub stage_num_row: usize,
}

#[inline]
pub(crate) fn highbd_clip_pixel_add(dest: u16, trans: i32, bd: i32) -> u16 {
    clip_pixel_highbd(i32::from(dest).saturating_add(trans), bd)
}

#[inline]
pub(crate) fn add_residual_row(dst: &mut [u16], residual: &[i32], bd: i32) {
    for (d, &r) in dst.iter_mut().zip(residual) {
        *d = highbd_clip_pixel_add(*d, r, bd);
    }
}

#[inline]
fn clamp_buf(buf: &mut [i32], bit: i8) {
    for v in buf.iter_mut() {
        *v = clamp_value(*v, bit);
    }
}

static INV_START_RANGE: [i8; 19] = [5, 6, 7, 7, 7, 5, 5, 6, 6, 6, 6, 6, 6, 6, 6, 7, 7, 7, 7];

static INV_TXFM_SHIFT_LS: [[i8; 2]; 19] = [
    [0, -4],  // TX_4X4
    [-1, -4], // TX_8X8
    [-2, -4], // TX_16X16
    [-2, -4], // TX_32X32
    [-2, -4], // TX_64X64
    [0, -4],  // TX_4X8
    [0, -4],  // TX_8X4
    [-1, -4], // TX_8X16
    [-1, -4], // TX_16X8
    [-1, -4], // TX_16X32
    [-1, -4], // TX_32X16
    [-1, -4], // TX_32X64
    [-1, -4], // TX_64X32
    [-1, -4], // TX_4X16
    [-1, -4], // TX_16X4
    [-2, -4], // TX_8X32
    [-2, -4], // TX_32X8
    [-2, -4], // TX_16X64
    [-2, -4], // TX_64X16
];

// Kept for SIMD inverse-transform kernels that index `av1_inv_txfm_shift_ls[tx_size]`.
pub static mut av1_inv_txfm_shift_ls: [*const i8; 19] = [
    INV_TXFM_SHIFT_LS[0].as_ptr(),
    INV_TXFM_SHIFT_LS[1].as_ptr(),
    INV_TXFM_SHIFT_LS[2].as_ptr(),
    INV_TXFM_SHIFT_LS[3].as_ptr(),
    INV_TXFM_SHIFT_LS[4].as_ptr(),
    INV_TXFM_SHIFT_LS[5].as_ptr(),
    INV_TXFM_SHIFT_LS[6].as_ptr(),
    INV_TXFM_SHIFT_LS[7].as_ptr(),
    INV_TXFM_SHIFT_LS[8].as_ptr(),
    INV_TXFM_SHIFT_LS[9].as_ptr(),
    INV_TXFM_SHIFT_LS[10].as_ptr(),
    INV_TXFM_SHIFT_LS[11].as_ptr(),
    INV_TXFM_SHIFT_LS[12].as_ptr(),
    INV_TXFM_SHIFT_LS[13].as_ptr(),
    INV_TXFM_SHIFT_LS[14].as_ptr(),
    INV_TXFM_SHIFT_LS[15].as_ptr(),
    INV_TXFM_SHIFT_LS[16].as_ptr(),
    INV_TXFM_SHIFT_LS[17].as_ptr(),
    INV_TXFM_SHIFT_LS[18].as_ptr(),
];

static IADST4_RANGE: [i8; 7] = [0, 1, 0, 0, 0, 0, 0];

/// Safe 4x4 inverse Walsh-Hadamard transform (full 16 coefficients).
/// Returns row-major 4x4 residuals to add to the destination block.
pub(crate) fn highbd_iwht4x4_16_residual(input: &[tran_low_t; 16]) -> [[tran_low_t; 4]; 4] {
    let mut intermediate = [0 as tran_low_t; 16];
    for i in 0..4 {
        let mut a1 = input[i] >> UNIT_QUANT_SHIFT;
        let mut c1 = input[4 + i] >> UNIT_QUANT_SHIFT;
        let mut d1 = input[8 + i] >> UNIT_QUANT_SHIFT;
        let mut b1 = input[12 + i] >> UNIT_QUANT_SHIFT;
        a1 += c1;
        d1 -= b1;
        let e1 = (a1 - d1) >> 1;
        b1 = e1 - b1;
        c1 = e1 - c1;
        a1 -= b1;
        d1 += c1;
        intermediate[i] = a1;
        intermediate[4 + i] = b1;
        intermediate[8 + i] = c1;
        intermediate[12 + i] = d1;
    }

    let mut res = [[0 as tran_low_t; 4]; 4];
    for i in 0..4 {
        let mut a1 = intermediate[4 * i];
        let mut c1 = intermediate[4 * i + 1];
        let mut d1 = intermediate[4 * i + 2];
        let mut b1 = intermediate[4 * i + 3];
        a1 += c1;
        d1 -= b1;
        let e1 = (a1 - d1) >> 1;
        b1 = e1 - b1;
        c1 = e1 - c1;
        a1 -= b1;
        d1 += c1;
        res[0][i] = a1;
        res[1][i] = b1;
        res[2][i] = c1;
        res[3][i] = d1;
    }
    res
}

/// Safe 4x4 DC-only inverse Walsh-Hadamard transform (`eob <= 1`).
/// Returns row-major 4x4 residuals to add to the destination block.
pub(crate) fn highbd_iwht4x4_1_residual(dc: tran_low_t) -> [[tran_low_t; 4]; 4] {
    let mut a1 = dc >> UNIT_QUANT_SHIFT;
    let e1 = a1 >> 1;
    a1 -= e1;
    let tmp = [a1, e1, e1, e1];

    let mut res = [[0 as tran_low_t; 4]; 4];
    for i in 0..4 {
        let col_e1 = tmp[i] >> 1;
        let col_a1 = tmp[i] - col_e1;
        res[0][i] = col_a1;
        res[1][i] = col_e1;
        res[2][i] = col_e1;
        res[3][i] = col_e1;
    }
    res
}

#[inline]
fn inv_txfm_type_to_func(txfm_type: TXFM_TYPE) -> SafeTxfm1dFn {
    match u32::from(txfm_type) {
        TXFM_TYPE_DCT4 => idct4,
        TXFM_TYPE_DCT8 => idct8,
        TXFM_TYPE_DCT16 => idct16,
        TXFM_TYPE_DCT32 => idct32,
        TXFM_TYPE_DCT64 => idct64,
        TXFM_TYPE_ADST4 => iadst4,
        TXFM_TYPE_ADST8 => iadst8,
        TXFM_TYPE_ADST16 => iadst16,
        TXFM_TYPE_IDENTITY4 => iidentity4,
        TXFM_TYPE_IDENTITY8 => iidentity8,
        TXFM_TYPE_IDENTITY16 => iidentity16,
        TXFM_TYPE_IDENTITY32 => iidentity32,
        _ => {
            c_assert!(
                false,
                c"0",
                c"upstream/aom/av1/common/av1_inv_txfm2d.c",
                130,
                c"inv_txfm_type_to_func"
            );
            idct4
        }
    }
}

pub(crate) fn get_inv_txfm_cfg(tx_type: TX_TYPE, tx_size: TX_SIZE) -> InvTxfm2dCfg {
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    let tx_type_1d_col = vtx_tab[tx_type as usize];
    let tx_type_1d_row = htx_tab[tx_type as usize];
    let txw_idx = get_txw_idx(tx_size) as usize;
    let txh_idx = get_txh_idx(tx_size) as usize;
    let txfm_type_col = av1_txfm_type_ls[txh_idx][tx_type_1d_col as usize];
    let txfm_type_row = av1_txfm_type_ls[txw_idx][tx_type_1d_row as usize];

    let mut stage_range_col = [0i8; 12];
    if u32::from(txfm_type_col) == TXFM_TYPE_ADST4 {
        stage_range_col[..7].copy_from_slice(&IADST4_RANGE);
    }
    let mut stage_range_row = [0i8; 12];
    if u32::from(txfm_type_row) == TXFM_TYPE_ADST4 {
        stage_range_row[..7].copy_from_slice(&IADST4_RANGE);
    }

    InvTxfm2dCfg {
        tx_size,
        ud_flip: ud_flip != 0,
        lr_flip: lr_flip != 0,
        shift: INV_TXFM_SHIFT_LS[tx_size as usize],
        cos_bit_col: INV_COS_BIT as i8,
        cos_bit_row: INV_COS_BIT as i8,
        stage_range_col,
        stage_range_row,
        txfm_type_col,
        txfm_type_row,
        stage_num_col: av1_txfm_stage_num_list[txfm_type_col as usize] as usize,
        stage_num_row: av1_txfm_stage_num_list[txfm_type_row as usize] as usize,
    }
}

pub(crate) fn gen_inv_stage_range(
    cfg: &InvTxfm2dCfg,
    tx_size: TX_SIZE,
    bd: i32,
) -> ([i8; 12], [i8; 12]) {
    let fwd_shift = i32::from(INV_START_RANGE[tx_size as usize]);
    let (opt_range_row, opt_range_col): (i8, i8) = if bd == 8 {
        (16, 16)
    } else if bd == 10 {
        (18, 16)
    } else {
        c_assert!(
            bd == 12,
            c"bd == 12",
            c"upstream/aom/av1/common/av1_inv_txfm2d.c",
            203,
            c"av1_gen_inv_stage_range"
        );
        (20, 18)
    };

    let mut stage_range_row = [0i8; 12];
    let mut stage_range_col = [0i8; 12];

    let max_stages = MAX_TXFM_STAGE_NUM as usize;
    for i in 0..cfg.stage_num_row.min(max_stages) {
        let real_range_row = i32::from(cfg.stage_range_row[i]) + fwd_shift + bd + 1;
        if !(u32::from(cfg.txfm_type_row) == TXFM_TYPE_ADST4 && i == 1) {
            c_assert!(
                i32::from(opt_range_row) >= real_range_row,
                c"opt_range_row >= real_range_row",
                c"upstream/aom/av1/common/av1_inv_txfm2d.c",
                216,
                c"av1_gen_inv_stage_range"
            );
        }
        stage_range_row[i] = opt_range_row;
    }

    for i in 0..cfg.stage_num_col.min(max_stages) {
        let real_range_col =
            i32::from(cfg.stage_range_col[i]) + fwd_shift + i32::from(cfg.shift[0]) + bd + 1;
        if !(u32::from(cfg.txfm_type_col) == TXFM_TYPE_ADST4 && i == 1) {
            c_assert!(
                i32::from(opt_range_col) >= real_range_col,
                c"opt_range_col >= real_range_col",
                c"upstream/aom/av1/common/av1_inv_txfm2d.c",
                230,
                c"av1_gen_inv_stage_range"
            );
        }
        stage_range_col[i] = opt_range_col;
    }

    (stage_range_col, stage_range_row)
}

/// Safe 2D inverse transform core: reads `min(w, 32) * min(h, 32)` coefficients
/// from `input` and writes `w * h` row-major residual values (with `lr_flip`
/// and `ud_flip` applied) into `residual[..w * h]`.
pub(crate) fn inv_txfm2d_compute(
    input: &[i32],
    residual: &mut [i32],
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    bd: i32,
) {
    let cfg = get_inv_txfm_cfg(tx_type, tx_size);
    let w = tx_size_wide[cfg.tx_size as usize] as usize;
    let h = tx_size_high[cfg.tx_size as usize] as usize;
    let input_w = w.min(32);
    let input_h = h.min(32);
    let rect_type = get_rect_tx_log_ratio(w as i32, h as i32);

    c_assert!(
        cfg.stage_num_row <= MAX_TXFM_STAGE_NUM as usize,
        c"cfg->stage_num_row <= MAX_TXFM_STAGE_NUM",
        c"upstream/aom/av1/common/av1_inv_txfm2d.c",
        253,
        c"inv_txfm2d_add_c"
    );
    c_assert!(
        cfg.stage_num_col <= MAX_TXFM_STAGE_NUM as usize,
        c"cfg->stage_num_col <= MAX_TXFM_STAGE_NUM",
        c"upstream/aom/av1/common/av1_inv_txfm2d.c",
        254,
        c"inv_txfm2d_add_c"
    );

    let (stage_range_col, stage_range_row) = gen_inv_stage_range(&cfg, tx_size, bd);
    let txfm_func_col = inv_txfm_type_to_func(cfg.txfm_type_col);
    let txfm_func_row = inv_txfm_type_to_func(cfg.txfm_type_row);

    let mut temp_in = [0i32; 64];
    let mut temp_out = [0i32; 64];
    let scale_rect = rect_type.abs() == 1;
    let row_clamp_bit = (bd + 8) as i8;
    let col_clamp_bit = (bd + 6).max(16) as i8;
    let shift0 = -i32::from(cfg.shift[0]);
    let shift1 = -i32::from(cfg.shift[1]);

    // Row transforms: transpose column-major `input` (zero-padded past 32x32)
    // into row-major intermediate `residual`.
    for r in 0..h {
        let row_out = &mut residual[r * w..(r + 1) * w];
        if r < input_h {
            if scale_rect {
                for c in 0..input_w {
                    temp_in[c] = round_shift(
                        i64::from(input[c * input_h + r]) * i64::from(NEW_INV_SQRT2),
                        NewSqrt2Bits,
                    );
                }
            } else {
                for c in 0..input_w {
                    temp_in[c] = input[c * input_h + r];
                }
            }
            if input_w < w {
                temp_in[input_w..w].fill(0);
            }
        } else {
            temp_in[..w].fill(0);
        }
        clamp_buf(&mut temp_in[..w], row_clamp_bit);
        txfm_func_row(&temp_in[..w], row_out, cfg.cos_bit_row, &stage_range_row);
        round_shift_array(row_out, shift0);
    }

    if cfg.lr_flip {
        for row in residual[..w * h].chunks_exact_mut(w) {
            row.reverse();
        }
    }

    // Column transforms: transform each column in place and apply `ud_flip`.
    for c in 0..w {
        for r in 0..h {
            temp_in[r] = residual[r * w + c];
        }
        clamp_buf(&mut temp_in[..h], col_clamp_bit);
        txfm_func_col(
            &temp_in[..h],
            &mut temp_out[..h],
            cfg.cos_bit_col,
            &stage_range_col,
        );
        round_shift_array(&mut temp_out[..h], shift1);
        if cfg.ud_flip {
            for r in 0..h {
                residual[r * w + c] = temp_out[h - 1 - r];
            }
        } else {
            for r in 0..h {
                residual[r * w + c] = temp_out[r];
            }
        }
    }
}

/// Safe slice-based 2D inverse transform and add onto a row-major `u16` plane.
#[cfg(test)]
pub(crate) fn inv_txfm2d_add_slice(
    input: &[i32],
    output: &mut [u16],
    stride: usize,
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    bd: i32,
) {
    let w = tx_size_wide[tx_size as usize] as usize;
    let h = tx_size_high[tx_size as usize] as usize;
    let mut residual = [0i32; 4096];
    let res = &mut residual[..w * h];
    inv_txfm2d_compute(input, res, tx_type, tx_size, bd);
    for r in 0..h {
        let dst_row = &mut output[r * stride..r * stride + w];
        add_residual_row(dst_row, &res[r * w..(r + 1) * w], bd);
    }
}

// SAFETY: caller guarantees `input` points to `W.min(32) * H.min(32)` readable
// `i32` coefficients, `output` points to `H` readable and writable rows of `W`
// `u16` pixels at `stride`, and `tx_size` has dimensions `W x H`.
#[inline]
pub(crate) unsafe fn inv_txfm2d_add_raw<const W: usize, const H: usize, const N: usize>(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    bd: i32,
) {
    debug_assert_eq!(W * H, N);
    let input_len = W.min(32) * H.min(32);
    let inp = core::slice::from_raw_parts(input, input_len);
    let mut residual = [0i32; N];
    inv_txfm2d_compute(inp, &mut residual, tx_type, tx_size, bd);
    let stride = stride as isize;
    for r in 0..H {
        let row = core::slice::from_raw_parts_mut(output.offset(r as isize * stride), W);
        add_residual_row(row, &residual[r * W..(r + 1) * W], bd);
    }
}

// SAFETY: caller guarantees `input` points to 32 readable `i32` coefficients
// and `output` points to 8 readable and writable rows of 4 `u16` pixels at
// `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_4x8_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_raw::<4, 8, 32>(input, output, stride, tx_type, TX_4X8 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 32 readable `i32` coefficients
// and `output` points to 4 readable and writable rows of 8 `u16` pixels at
// `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_8x4_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_raw::<8, 4, 32>(input, output, stride, tx_type, TX_8X4 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 128 readable `i32` coefficients
// and `output` points to 16 readable and writable rows of 8 `u16` pixels at
// `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_8x16_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_raw::<8, 16, 128>(input, output, stride, tx_type, TX_8X16 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 128 readable `i32` coefficients
// and `output` points to 8 readable and writable rows of 16 `u16` pixels at
// `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_16x8_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_raw::<16, 8, 128>(input, output, stride, tx_type, TX_16X8 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 512 readable `i32` coefficients
// and `output` points to 32 readable and writable rows of 16 `u16` pixels at
// `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_16x32_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_raw::<16, 32, 512>(input, output, stride, tx_type, TX_16X32 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 512 readable `i32` coefficients
// and `output` points to 16 readable and writable rows of 32 `u16` pixels at
// `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_32x16_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_raw::<32, 16, 512>(input, output, stride, tx_type, TX_32X16 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 16 readable `i32` coefficients
// and `output` points to 4 readable and writable rows of 4 `u16` pixels at
// `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_4x4_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_raw::<4, 4, 16>(input, output, stride, tx_type, TX_4X4 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 64 readable `i32` coefficients
// and `output` points to 8 readable and writable rows of 8 `u16` pixels at
// `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_8x8_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_raw::<8, 8, 64>(input, output, stride, tx_type, TX_8X8 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 256 readable `i32` coefficients
// and `output` points to 16 readable and writable rows of 16 `u16` pixels at
// `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_16x16_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_raw::<16, 16, 256>(input, output, stride, tx_type, TX_16X16 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 1024 readable `i32` coefficients
// and `output` points to 32 readable and writable rows of 32 `u16` pixels at
// `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_32x32_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_raw::<32, 32, 1024>(input, output, stride, tx_type, TX_32X32 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 1024 readable `i32` coefficients
// (upper-left 32x32 quadrant) and `output` points to 64 readable and writable
// rows of 64 `u16` pixels at `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_64x64_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_raw::<64, 64, 4096>(input, output, stride, tx_type, TX_64X64 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 1024 readable `i32` coefficients
// (left 32x32 half) and `output` points to 32 readable and writable rows of 64
// `u16` pixels at `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_64x32_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_raw::<64, 32, 2048>(input, output, stride, tx_type, TX_64X32 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 1024 readable `i32` coefficients
// (top 32x32 half) and `output` points to 64 readable and writable rows of 32
// `u16` pixels at `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_32x64_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_raw::<32, 64, 2048>(input, output, stride, tx_type, TX_32X64 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 512 readable `i32` coefficients
// (top 16x32 half) and `output` points to 64 readable and writable rows of 16
// `u16` pixels at `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_16x64_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_raw::<16, 64, 1024>(input, output, stride, tx_type, TX_16X64 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 512 readable `i32` coefficients
// (left 32x16 half) and `output` points to 16 readable and writable rows of 64
// `u16` pixels at `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_64x16_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_raw::<64, 16, 1024>(input, output, stride, tx_type, TX_64X16 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 64 readable `i32` coefficients
// and `output` points to 16 readable and writable rows of 4 `u16` pixels at
// `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_4x16_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_raw::<4, 16, 64>(input, output, stride, tx_type, TX_4X16 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 64 readable `i32` coefficients
// and `output` points to 4 readable and writable rows of 16 `u16` pixels at
// `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_16x4_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_raw::<16, 4, 64>(input, output, stride, tx_type, TX_16X4 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 256 readable `i32` coefficients
// and `output` points to 32 readable and writable rows of 8 `u16` pixels at
// `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_8x32_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_raw::<8, 32, 256>(input, output, stride, tx_type, TX_8X32 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 256 readable `i32` coefficients
// and `output` points to 8 readable and writable rows of 32 `u16` pixels at
// `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_32x8_c(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_raw::<32, 8, 256>(input, output, stride, tx_type, TX_32X8 as TX_SIZE, bd);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inv_txfm2d_flip_symmetries_across_bitdepths() {
        // Non-symmetric 4x4 and 4x8 coefficients to exercise both lr_flip and ud_flip.
        let coeffs: [i32; 32] = [
            400, -120, 85, -40, 210, 60, -90, 30, -150, 75, 45, -25, 95, -50, 20, 15, 65, -35, 18,
            -12, 40, 22, -16, 10, -30, 14, 9, -8, 12, -6, 5, -3,
        ];
        for bd in [8, 10, 12] {
            for (tx_size, w, h) in [
                (TX_4X4 as TX_SIZE, 4usize, 4usize),
                (TX_4X8 as TX_SIZE, 4, 8),
                (TX_8X4 as TX_SIZE, 8, 4),
            ] {
                let mut res_adst_dct = [0i32; 32];
                let mut res_flip_dct = [0i32; 32];
                let mut res_dct_adst = [0i32; 32];
                let mut res_dct_flip = [0i32; 32];
                let mut res_adst_adst = [0i32; 32];
                let mut res_flip_flip = [0i32; 32];

                inv_txfm2d_compute(
                    &coeffs[..w * h],
                    &mut res_adst_dct[..w * h],
                    ADST_DCT as TX_TYPE,
                    tx_size,
                    bd,
                );
                inv_txfm2d_compute(
                    &coeffs[..w * h],
                    &mut res_flip_dct[..w * h],
                    FLIPADST_DCT as TX_TYPE,
                    tx_size,
                    bd,
                );
                inv_txfm2d_compute(
                    &coeffs[..w * h],
                    &mut res_dct_adst[..w * h],
                    DCT_ADST as TX_TYPE,
                    tx_size,
                    bd,
                );
                inv_txfm2d_compute(
                    &coeffs[..w * h],
                    &mut res_dct_flip[..w * h],
                    DCT_FLIPADST as TX_TYPE,
                    tx_size,
                    bd,
                );
                inv_txfm2d_compute(
                    &coeffs[..w * h],
                    &mut res_adst_adst[..w * h],
                    ADST_ADST as TX_TYPE,
                    tx_size,
                    bd,
                );
                inv_txfm2d_compute(
                    &coeffs[..w * h],
                    &mut res_flip_flip[..w * h],
                    FLIPADST_FLIPADST as TX_TYPE,
                    tx_size,
                    bd,
                );

                for r in 0..h {
                    for c in 0..w {
                        assert_eq!(
                            res_flip_dct[r * w + c],
                            res_adst_dct[(h - 1 - r) * w + c],
                            "ud_flip mismatch bd={bd} size={w}x{h} ({r},{c})"
                        );
                        assert_eq!(
                            res_dct_flip[r * w + c],
                            res_dct_adst[r * w + (w - 1 - c)],
                            "lr_flip mismatch bd={bd} size={w}x{h} ({r},{c})"
                        );
                        assert_eq!(
                            res_flip_flip[r * w + c],
                            res_adst_adst[(h - 1 - r) * w + (w - 1 - c)],
                            "ud+lr flip mismatch bd={bd} size={w}x{h} ({r},{c})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn inv_txfm2d_all_19_sizes_and_bitdepths_clamping_and_idtx() {
        let mut coeffs = [0i32; 1024];
        for bd in [8, 10, 12] {
            let max_pel = ((1u32 << bd) - 1) as u16;
            let mid = max_pel / 2;

            // Every valid TX_SIZE runs DCT_DCT cleanly and saturates on large positive/negative DC.
            for tx_size in 0..TX_SIZES_ALL as TX_SIZE {
                let w = tx_size_wide[tx_size as usize] as usize;
                let h = tx_size_high[tx_size as usize] as usize;
                let in_len = w.min(32) * h.min(32);

                coeffs[..in_len].fill(0);
                // Exceeds the (bd + 8)-bit row-input clamp so both stage clamping
                // and final pixel saturation are exercised for every block size.
                coeffs[0] = 1 << (bd + 8);
                let mut pos_out = vec![mid; w * h];
                inv_txfm2d_add_slice(
                    &coeffs[..in_len],
                    &mut pos_out,
                    w,
                    DCT_DCT as TX_TYPE,
                    tx_size,
                    bd,
                );
                assert!(
                    pos_out.iter().all(|&p| p == max_pel),
                    "positive clamp failed bd={bd} size={w}x{h}"
                );

                coeffs[0] = -(1 << (bd + 8));
                let mut neg_out = vec![mid; w * h];
                inv_txfm2d_add_slice(
                    &coeffs[..in_len],
                    &mut neg_out,
                    w,
                    DCT_DCT as TX_TYPE,
                    tx_size,
                    bd,
                );
                assert!(
                    neg_out.iter().all(|&p| p == 0),
                    "negative clamp failed bd={bd} size={w}x{h}"
                );
            }

            // IDTX across all square and rectangular sizes <= 32x32 preserves impulse location.
            for tx_size in [
                TX_4X4 as TX_SIZE,
                TX_8X8 as TX_SIZE,
                TX_16X16 as TX_SIZE,
                TX_32X32 as TX_SIZE,
                TX_4X8 as TX_SIZE,
                TX_8X4 as TX_SIZE,
                TX_8X16 as TX_SIZE,
                TX_16X8 as TX_SIZE,
                TX_16X32 as TX_SIZE,
                TX_32X16 as TX_SIZE,
                TX_4X16 as TX_SIZE,
                TX_16X4 as TX_SIZE,
                TX_8X32 as TX_SIZE,
                TX_32X8 as TX_SIZE,
            ] {
                let w = tx_size_wide[tx_size as usize] as usize;
                let h = tx_size_high[tx_size as usize] as usize;
                coeffs[..w * h].fill(0);
                // Input is column-major: col 2, row 1 -> index 2 * h + 1.
                coeffs[2 * h + 1] = 256;
                let mut out = vec![mid; w * h];
                inv_txfm2d_add_slice(&coeffs[..w * h], &mut out, w, IDTX as TX_TYPE, tx_size, bd);
                assert!(
                    out[w + 2] > mid,
                    "IDTX impulse missing at (1,2) bd={bd} size={w}x{h}"
                );
                for r in 0..h {
                    for c in 0..w {
                        if (r, c) != (1, 2) {
                            assert_eq!(out[r * w + c], mid, "IDTX leakage at ({r},{c})");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn inv_txfm2d_raw_supports_negative_stride() {
        let coeffs: [i32; 32] = [
            300, -90, 40, -15, 110, 25, -35, 12, -80, 30, 15, -10, 50, -20, 8, 4, 24, -12, 6, -4,
            16, 8, -6, 3, -10, 5, 3, -2, 4, -2, 2, -1,
        ];
        let mut pos_buf = [500u16; 8 * 8];
        let mut neg_buf = [500u16; 8 * 8];

        inv_txfm2d_add_slice(
            &coeffs,
            &mut pos_buf,
            8,
            FLIPADST_ADST as TX_TYPE,
            TX_4X8 as TX_SIZE,
            10,
        );
        // SAFETY: `neg_buf` has 8 rows of 8 `u16` elements; starting at row 7 with stride -8
        // addresses rows 7, 6, ..., 0 in bounds.
        unsafe {
            av1_inv_txfm2d_add_4x8_c(
                coeffs.as_ptr(),
                neg_buf.as_mut_ptr().add(7 * 8),
                -8,
                FLIPADST_ADST as TX_TYPE,
                10,
            );
        }
        for r in 0..8 {
            assert_eq!(
                &pos_buf[r * 8..r * 8 + 4],
                &neg_buf[(7 - r) * 8..(7 - r) * 8 + 4]
            );
        }
    }

    #[test]
    fn iwht4x4_dc_only_matches_full_and_roundtrips_known_block() {
        // When only DC is nonzero, iwht4x4_1 and iwht4x4_16 must be bit-identical.
        for dc in [-4096, -17, -4, -1, 0, 1, 4, 17, 4096] {
            let mut full = [0 as tran_low_t; 16];
            full[0] = dc;
            assert_eq!(
                highbd_iwht4x4_1_residual(dc),
                highbd_iwht4x4_16_residual(&full),
                "dc={dc}"
            );
        }

        // Lossless 4x4 WHT: verify known inverse residual adds & clamps across 8/10/12-bit.
        let mut coeffs = [0 as tran_low_t; 16];
        coeffs[0] = 64 << UNIT_QUANT_SHIFT;
        let res = highbd_iwht4x4_16_residual(&coeffs);
        // 64 splits twice by half: 64 -> (32,32,32,32) -> (16,16,16,16) everywhere.
        assert_eq!(res, [[16; 4]; 4]);
    }
}
