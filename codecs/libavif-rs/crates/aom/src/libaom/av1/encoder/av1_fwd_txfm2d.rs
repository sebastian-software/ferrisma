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

use core::mem::MaybeUninit;

use crate::av1::common::av1_txfm::{
    av1_txfm_stage_num_list, av1_txfm_type_ls, flip_cfg, get_rect_tx_log_ratio, get_txh_idx,
    get_txw_idx, round_shift, round_shift_array, NewSqrt2,
};
use crate::av1::common::common_data::{htx_tab, tx_size_high, tx_size_wide, vtx_tab};
use crate::av1::encoder::av1_fwd_txfm1d::{
    fadst16, fadst4, fadst8, fdct16, fdct32, fdct4, fdct64, fdct8, fidentity16, fidentity32,
    fidentity4, fidentity8,
};
use crate::platform::c_assert;
use crate::types::*;

type SafeTxfm1dFn = fn(&[i32], &mut [i32], i8, &[i8]);

#[derive(Clone, Copy)]
pub(crate) struct FwdTxfm2dCfg {
    pub tx_size: TX_SIZE,
    pub ud_flip: bool,
    pub lr_flip: bool,
    pub shift: [i8; 3],
    pub cos_bit_col: i8,
    pub cos_bit_row: i8,
    pub stage_range_col: [i8; 12],
    pub stage_range_row: [i8; 12],
    pub txfm_type_col: TXFM_TYPE,
    pub txfm_type_row: TXFM_TYPE,
    pub stage_num_col: usize,
    pub stage_num_row: usize,
}

static FWD_TXFM_SHIFT_LS: [[i8; 3]; 19] = [
    [2, 0, 0],   // TX_4X4
    [2, -1, 0],  // TX_8X8
    [2, -2, 0],  // TX_16X16
    [2, -4, 0],  // TX_32X32
    [0, -2, -2], // TX_64X64
    [2, -1, 0],  // TX_4X8
    [2, -1, 0],  // TX_8X4
    [2, -2, 0],  // TX_8X16
    [2, -2, 0],  // TX_16X8
    [2, -4, 0],  // TX_16X32
    [2, -4, 0],  // TX_32X16
    [0, -2, -2], // TX_32X64
    [2, -4, -2], // TX_64X32
    [2, -1, 0],  // TX_4X16
    [2, -1, 0],  // TX_16X4
    [2, -2, 0],  // TX_8X32
    [2, -2, 0],  // TX_32X8
    [0, -2, 0],  // TX_16X64
    [2, -4, 0],  // TX_64X16
];

// Kept for SIMD forward-transform kernels that index `av1_fwd_txfm_shift_ls[tx_size]`.
pub static mut av1_fwd_txfm_shift_ls: [*const i8; 19] = [
    FWD_TXFM_SHIFT_LS[0].as_ptr(),
    FWD_TXFM_SHIFT_LS[1].as_ptr(),
    FWD_TXFM_SHIFT_LS[2].as_ptr(),
    FWD_TXFM_SHIFT_LS[3].as_ptr(),
    FWD_TXFM_SHIFT_LS[4].as_ptr(),
    FWD_TXFM_SHIFT_LS[5].as_ptr(),
    FWD_TXFM_SHIFT_LS[6].as_ptr(),
    FWD_TXFM_SHIFT_LS[7].as_ptr(),
    FWD_TXFM_SHIFT_LS[8].as_ptr(),
    FWD_TXFM_SHIFT_LS[9].as_ptr(),
    FWD_TXFM_SHIFT_LS[10].as_ptr(),
    FWD_TXFM_SHIFT_LS[11].as_ptr(),
    FWD_TXFM_SHIFT_LS[12].as_ptr(),
    FWD_TXFM_SHIFT_LS[13].as_ptr(),
    FWD_TXFM_SHIFT_LS[14].as_ptr(),
    FWD_TXFM_SHIFT_LS[15].as_ptr(),
    FWD_TXFM_SHIFT_LS[16].as_ptr(),
    FWD_TXFM_SHIFT_LS[17].as_ptr(),
    FWD_TXFM_SHIFT_LS[18].as_ptr(),
];

pub static av1_fwd_cos_bit_col: [[i8; 5]; 5] = [
    [13, 13, 13, 0, 0],
    [13, 13, 13, 12, 0],
    [13, 13, 13, 12, 13],
    [0, 13, 13, 12, 13],
    [0, 0, 13, 12, 13],
];

pub static av1_fwd_cos_bit_row: [[i8; 5]; 5] = [
    [13, 13, 12, 0, 0],
    [13, 13, 13, 12, 0],
    [13, 13, 12, 13, 12],
    [0, 12, 13, 12, 11],
    [0, 0, 12, 11, 10],
];

const FDCT4_RANGE_MULT2: [i8; 4] = [0, 2, 3, 3];
const FDCT8_RANGE_MULT2: [i8; 6] = [0, 2, 4, 5, 5, 5];
const FDCT16_RANGE_MULT2: [i8; 8] = [0, 2, 4, 6, 7, 7, 7, 7];
const FDCT32_RANGE_MULT2: [i8; 10] = [0, 2, 4, 6, 8, 9, 9, 9, 9, 9];
const FDCT64_RANGE_MULT2: [i8; 12] = [0, 2, 4, 6, 8, 10, 11, 11, 11, 11, 11, 11];
const FADST4_RANGE_MULT2: [i8; 7] = [0, 2, 4, 3, 3, 3, 3];
const FADST8_RANGE_MULT2: [i8; 8] = [0, 0, 1, 3, 3, 5, 5, 5];
const FADST16_RANGE_MULT2: [i8; 10] = [0, 0, 1, 3, 3, 5, 5, 7, 7, 7];
const FIDTX4_RANGE_MULT2: [i8; 1] = [1];
const FIDTX8_RANGE_MULT2: [i8; 1] = [2];
const FIDTX16_RANGE_MULT2: [i8; 1] = [3];
const FIDTX32_RANGE_MULT2: [i8; 1] = [4];

const FWD_TXFM_RANGE_MULT2_LIST: [&[i8]; 12] = [
    &FDCT4_RANGE_MULT2,
    &FDCT8_RANGE_MULT2,
    &FDCT16_RANGE_MULT2,
    &FDCT32_RANGE_MULT2,
    &FDCT64_RANGE_MULT2,
    &FADST4_RANGE_MULT2,
    &FADST8_RANGE_MULT2,
    &FADST16_RANGE_MULT2,
    &FIDTX4_RANGE_MULT2,
    &FIDTX8_RANGE_MULT2,
    &FIDTX16_RANGE_MULT2,
    &FIDTX32_RANGE_MULT2,
];

#[inline]
fn fwd_txfm_type_to_func(txfm_type: TXFM_TYPE) -> SafeTxfm1dFn {
    match u32::from(txfm_type) {
        TXFM_TYPE_DCT4 => fdct4,
        TXFM_TYPE_DCT8 => fdct8,
        TXFM_TYPE_DCT16 => fdct16,
        TXFM_TYPE_DCT32 => fdct32,
        TXFM_TYPE_DCT64 => fdct64,
        TXFM_TYPE_ADST4 => fadst4,
        TXFM_TYPE_ADST8 => fadst8,
        TXFM_TYPE_ADST16 => fadst16,
        TXFM_TYPE_IDENTITY4 => fidentity4,
        TXFM_TYPE_IDENTITY8 => fidentity8,
        TXFM_TYPE_IDENTITY16 => fidentity16,
        TXFM_TYPE_IDENTITY32 => fidentity32,
        _ => {
            c_assert!(
                false,
                c"0",
                c"upstream/aom/av1/encoder/av1_fwd_txfm2d.c",
                37,
                c"fwd_txfm_type_to_func"
            );
            fdct4
        }
    }
}

pub(crate) fn get_fwd_txfm_cfg(tx_type: TX_TYPE, tx_size: TX_SIZE) -> FwdTxfm2dCfg {
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    let tx_type_1d_col = vtx_tab[tx_type as usize];
    let tx_type_1d_row = htx_tab[tx_type as usize];
    let txw_idx = get_txw_idx(tx_size) as usize;
    let txh_idx = get_txh_idx(tx_size) as usize;
    let txfm_type_col = av1_txfm_type_ls[txh_idx][tx_type_1d_col as usize];
    c_assert!(
        u32::from(txfm_type_col) != TXFM_TYPE_INVALID,
        c"cfg->txfm_type_col != TXFM_TYPE_INVALID",
        c"upstream/aom/av1/encoder/av1_fwd_txfm2d.c",
        423,
        c"av1_get_fwd_txfm_cfg"
    );
    let txfm_type_row = av1_txfm_type_ls[txw_idx][tx_type_1d_row as usize];
    c_assert!(
        u32::from(txfm_type_row) != TXFM_TYPE_INVALID,
        c"cfg->txfm_type_row != TXFM_TYPE_INVALID",
        c"upstream/aom/av1/encoder/av1_fwd_txfm2d.c",
        425,
        c"av1_get_fwd_txfm_cfg"
    );

    let stage_num_col = av1_txfm_stage_num_list[txfm_type_col as usize] as usize;
    let stage_num_row = av1_txfm_stage_num_list[txfm_type_row as usize] as usize;

    let mut stage_range_col = [0i8; 12];
    let mut stage_range_row = [0i8; 12];
    let range_mult2_col = FWD_TXFM_RANGE_MULT2_LIST[txfm_type_col as usize];
    let range_mult2_row = FWD_TXFM_RANGE_MULT2_LIST[txfm_type_row as usize];
    let max_stages = MAX_TXFM_STAGE_NUM as usize;

    for i in 0..stage_num_col.min(max_stages) {
        stage_range_col[i] = ((i32::from(range_mult2_col[i]) + 1) >> 1) as i8;
    }
    let col_last = i32::from(range_mult2_col[stage_num_col - 1]);
    for i in 0..stage_num_row.min(max_stages) {
        stage_range_row[i] = ((col_last + i32::from(range_mult2_row[i]) + 1) >> 1) as i8;
    }

    FwdTxfm2dCfg {
        tx_size,
        ud_flip: ud_flip != 0,
        lr_flip: lr_flip != 0,
        shift: FWD_TXFM_SHIFT_LS[tx_size as usize],
        cos_bit_col: av1_fwd_cos_bit_col[txw_idx][txh_idx],
        cos_bit_row: av1_fwd_cos_bit_row[txw_idx][txh_idx],
        stage_range_col,
        stage_range_row,
        txfm_type_col,
        txfm_type_row,
        stage_num_col,
        stage_num_row,
    }
}

pub(crate) fn gen_fwd_stage_range(cfg: &FwdTxfm2dCfg, bd: i32) -> ([i8; 12], [i8; 12]) {
    let mut stage_range_col = [0i8; 12];
    let mut stage_range_row = [0i8; 12];
    let max_stages = MAX_TXFM_STAGE_NUM as usize;
    let shift0 = i32::from(cfg.shift[0]);
    let shift1 = i32::from(cfg.shift[1]);
    for i in 0..cfg.stage_num_col.min(max_stages) {
        stage_range_col[i] = (i32::from(cfg.stage_range_col[i]) + shift0 + bd + 1) as i8;
    }
    for i in 0..cfg.stage_num_row.min(max_stages) {
        stage_range_row[i] = (i32::from(cfg.stage_range_row[i]) + shift0 + shift1 + bd + 1) as i8;
    }
    (stage_range_col, stage_range_row)
}

/// Safe 2D forward transform core: reads an `h x w` block of `i16` residuals
/// from `input` at `stride` and writes `min(w, 32) * min(h, 32)` column-major
/// coefficients into `output` (zeroing/truncating frequencies >= 32 per AV1).
fn fwd_txfm2d_compute_with_buf(
    input: &[i16],
    stride: usize,
    output: &mut [MaybeUninit<i32>],
    buf: &mut [i32],
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    bd: i32,
) {
    let cfg = get_fwd_txfm_cfg(tx_type, tx_size);
    let w = tx_size_wide[cfg.tx_size as usize] as usize;
    let h = tx_size_high[cfg.tx_size as usize] as usize;
    let out_w = w.min(32);
    let out_h = h.min(32);
    let rect_type = get_rect_tx_log_ratio(w as i32, h as i32);

    c_assert!(
        cfg.stage_num_col <= MAX_TXFM_STAGE_NUM as usize,
        c"cfg->stage_num_col <= MAX_TXFM_STAGE_NUM",
        c"upstream/aom/av1/encoder/av1_fwd_txfm2d.c",
        73,
        c"fwd_txfm2d_c"
    );
    c_assert!(
        cfg.stage_num_row <= MAX_TXFM_STAGE_NUM as usize,
        c"cfg->stage_num_row <= MAX_TXFM_STAGE_NUM",
        c"upstream/aom/av1/encoder/av1_fwd_txfm2d.c",
        74,
        c"fwd_txfm2d_c"
    );

    let (stage_range_col, stage_range_row) = gen_fwd_stage_range(&cfg, bd);
    let txfm_func_col = fwd_txfm_type_to_func(cfg.txfm_type_col);
    let txfm_func_row = fwd_txfm_type_to_func(cfg.txfm_type_row);

    let shift0 = -i32::from(cfg.shift[0]);
    let shift1 = -i32::from(cfg.shift[1]);
    let shift2 = -i32::from(cfg.shift[2]);
    let scale_rect = rect_type.abs() == 1;

    let mut temp_in = [0i32; 64];
    let mut temp_out = [0i32; 64];

    // Column transforms: apply `ud_flip` on load and `lr_flip` on store into
    // row-major intermediate `buf` (only rows `0..out_h` survive AV1 32x32 truncation).
    for c in 0..w {
        if !cfg.ud_flip {
            for r in 0..h {
                temp_in[r] = i32::from(input[r * stride + c]);
            }
        } else {
            for r in 0..h {
                temp_in[r] = i32::from(input[(h - 1 - r) * stride + c]);
            }
        }
        round_shift_array(&mut temp_in[..h], shift0);
        txfm_func_col(
            &temp_in[..h],
            &mut temp_out[..h],
            cfg.cos_bit_col,
            &stage_range_col,
        );
        round_shift_array(&mut temp_out[..h], shift1);
        let dst_c = if cfg.lr_flip { w - 1 - c } else { c };
        for r in 0..out_h {
            buf[r * w + dst_c] = temp_out[r];
        }
    }

    // Row transforms: only the top `out_h` rows contribute to the compacted
    // `out_w x out_h` column-major output.
    let mut row_buffer = [0i32; 64];
    for r in 0..out_h {
        let row_in = &buf[r * w..(r + 1) * w];
        txfm_func_row(
            row_in,
            &mut row_buffer[..w],
            cfg.cos_bit_row,
            &stage_range_row,
        );
        round_shift_array(&mut row_buffer[..out_w], shift2);
        if scale_rect {
            for v in &mut row_buffer[..out_w] {
                *v = round_shift(i64::from(*v) * i64::from(NewSqrt2), NewSqrt2Bits);
            }
        }
        for c in 0..out_w {
            output[c * out_h + r].write(row_buffer[c]);
        }
    }
}

/// Safe slice-based 2D forward transform writing `min(w, 32) * min(h, 32)`
/// column-major coefficients into `output`.
#[cfg(test)]
pub(crate) fn fwd_txfm2d_slice(
    input: &[i16],
    stride: usize,
    output: &mut [MaybeUninit<i32>],
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    bd: i32,
) {
    let w = tx_size_wide[tx_size as usize] as usize;
    let out_h = (tx_size_high[tx_size as usize] as usize).min(32);
    let mut buf = [0i32; 2048];
    fwd_txfm2d_compute_with_buf(
        input,
        stride,
        output,
        &mut buf[..w * out_h],
        tx_type,
        tx_size,
        bd,
    );
}

fn gen_fwd_stage_range_slices(
    stage_range_col: &mut [MaybeUninit<i8>],
    stage_range_row: &mut [MaybeUninit<i8>],
    shift: [i8; 2],
    cfg_col: &[i8],
    cfg_row: &[i8],
    bd: i32,
) {
    let shift0 = i32::from(shift[0]);
    let shift1 = i32::from(shift[1]);
    for (dst, &src) in stage_range_col.iter_mut().zip(cfg_col) {
        dst.write((i32::from(src) + shift0 + bd + 1) as i8);
    }
    for (dst, &src) in stage_range_row.iter_mut().zip(cfg_row) {
        dst.write((i32::from(src) + shift0 + shift1 + bd + 1) as i8);
    }
}

fn build_raw_fwd_txfm_cfg(tx_type: TX_TYPE, tx_size: TX_SIZE) -> TXFM_2D_FLIP_CFG {
    let safe_cfg = get_fwd_txfm_cfg(tx_type, tx_size);
    TXFM_2D_FLIP_CFG {
        tx_size: safe_cfg.tx_size,
        ud_flip: i32::from(safe_cfg.ud_flip),
        lr_flip: i32::from(safe_cfg.lr_flip),
        shift: FWD_TXFM_SHIFT_LS[tx_size as usize].as_ptr(),
        cos_bit_col: safe_cfg.cos_bit_col,
        cos_bit_row: safe_cfg.cos_bit_row,
        stage_range_col: safe_cfg.stage_range_col,
        stage_range_row: safe_cfg.stage_range_row,
        txfm_type_col: safe_cfg.txfm_type_col,
        txfm_type_row: safe_cfg.txfm_type_row,
        stage_num_col: safe_cfg.stage_num_col as i32,
        stage_num_row: safe_cfg.stage_num_row as i32,
    }
}

#[inline(always)]
fn assert_cfg_non_null(non_null: bool) {
    c_assert!(
        non_null,
        c"cfg != NULL",
        c"upstream/aom/av1/encoder/av1_fwd_txfm2d.c",
        412,
        c"av1_get_fwd_txfm_cfg"
    );
}

// SAFETY: caller guarantees `cfg` points to a readable `TXFM_2D_FLIP_CFG`
// whose `shift` points to at least 2 readable `i8` values, `stage_range_col`
// points to at least `cfg.stage_num_col.min(MAX_TXFM_STAGE_NUM)` writable
// (possibly uninitialized) `i8` values, and `stage_range_row` points to at
// least `cfg.stage_num_row.min(MAX_TXFM_STAGE_NUM)` writable `i8` values.
pub unsafe extern "C-unwind" fn av1_gen_fwd_stage_range(
    stage_range_col: *mut i8,
    stage_range_row: *mut i8,
    cfg: *const TXFM_2D_FLIP_CFG,
    bd: i32,
) {
    let (c, m) = (&*cfg, MAX_TXFM_STAGE_NUM);
    let nc = c.stage_num_col.clamp(0, m) as usize;
    let nr = c.stage_num_row.clamp(0, m) as usize;
    let dc = core::slice::from_raw_parts_mut(stage_range_col.cast(), nc);
    let dr = core::slice::from_raw_parts_mut(stage_range_row.cast(), nr);
    let sh = c.shift.cast::<[i8; 2]>().read();
    gen_fwd_stage_range_slices(dc, dr, sh, &c.stage_range_col, &c.stage_range_row, bd);
}

// SAFETY: caller guarantees `cfg` is a non-null, writable (possibly
// uninitialized) pointer to `TXFM_2D_FLIP_CFG`.
pub unsafe extern "C-unwind" fn av1_get_fwd_txfm_cfg(
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    cfg: *mut TXFM_2D_FLIP_CFG,
) {
    assert_cfg_non_null(!cfg.is_null());
    cfg.write(build_raw_fwd_txfm_cfg(tx_type, tx_size));
}

// SAFETY: caller guarantees `input` points to `H` readable rows of `W` `i16`
// residuals at `stride`, `output` points to `W.min(32) * H.min(32)` writable
// (possibly uninitialized) `i32` coefficients, and `tx_size` has dimensions
// `W x H`.
#[inline]
unsafe fn fwd_txfm2d_raw<const W: usize, const H: usize, const N: usize, const BUF_N: usize>(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    bd: i32,
) {
    let (mut src, mut buf) = ([0i16; N], [0i32; BUF_N]);
    for r in 0..H {
        let p = input.offset(r as isize * stride as isize);
        src[r * W..(r + 1) * W].copy_from_slice(core::slice::from_raw_parts(p, W));
    }
    let out = core::slice::from_raw_parts_mut(output.cast(), W.min(32) * H.min(32));
    fwd_txfm2d_compute_with_buf(&src, W, out, &mut buf, tx_type, tx_size, bd);
}

// SAFETY: caller guarantees `input` points to 8 readable rows of 4 `i16`
// residuals at `stride` and `output` points to 32 writable (possibly
// uninitialized) `i32` coefficients.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_4x8_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    fwd_txfm2d_raw::<4, 8, 32, 32>(input, output, stride, tx_type, TX_4X8 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 4 readable rows of 8 `i16`
// residuals at `stride` and `output` points to 32 writable (possibly
// uninitialized) `i32` coefficients.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x4_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    fwd_txfm2d_raw::<8, 4, 32, 32>(input, output, stride, tx_type, TX_8X4 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 16 readable rows of 8 `i16`
// residuals at `stride` and `output` points to 128 writable (possibly
// uninitialized) `i32` coefficients.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x16_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    fwd_txfm2d_raw::<8, 16, 128, 128>(input, output, stride, tx_type, TX_8X16 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 8 readable rows of 16 `i16`
// residuals at `stride` and `output` points to 128 writable (possibly
// uninitialized) `i32` coefficients.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x8_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    fwd_txfm2d_raw::<16, 8, 128, 128>(input, output, stride, tx_type, TX_16X8 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 32 readable rows of 16 `i16`
// residuals at `stride` and `output` points to 512 writable (possibly
// uninitialized) `i32` coefficients.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x32_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    fwd_txfm2d_raw::<16, 32, 512, 512>(input, output, stride, tx_type, TX_16X32 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 16 readable rows of 32 `i16`
// residuals at `stride` and `output` points to 512 writable (possibly
// uninitialized) `i32` coefficients.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x16_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    fwd_txfm2d_raw::<32, 16, 512, 512>(input, output, stride, tx_type, TX_32X16 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 16 readable rows of 4 `i16`
// residuals at `stride` and `output` points to 64 writable (possibly
// uninitialized) `i32` coefficients.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_4x16_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    fwd_txfm2d_raw::<4, 16, 64, 64>(input, output, stride, tx_type, TX_4X16 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 4 readable rows of 16 `i16`
// residuals at `stride` and `output` points to 64 writable (possibly
// uninitialized) `i32` coefficients.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x4_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    fwd_txfm2d_raw::<16, 4, 64, 64>(input, output, stride, tx_type, TX_16X4 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 32 readable rows of 8 `i16`
// residuals at `stride` and `output` points to 256 writable (possibly
// uninitialized) `i32` coefficients.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x32_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    fwd_txfm2d_raw::<8, 32, 256, 256>(input, output, stride, tx_type, TX_8X32 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 8 readable rows of 32 `i16`
// residuals at `stride` and `output` points to 256 writable (possibly
// uninitialized) `i32` coefficients.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x8_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    fwd_txfm2d_raw::<32, 8, 256, 256>(input, output, stride, tx_type, TX_32X8 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 4 readable rows of 4 `i16`
// residuals at `stride` and `output` points to 16 writable (possibly
// uninitialized) `i32` coefficients.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_4x4_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    fwd_txfm2d_raw::<4, 4, 16, 16>(input, output, stride, tx_type, TX_4X4 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 8 readable rows of 8 `i16`
// residuals at `stride` and `output` points to 64 writable (possibly
// uninitialized) `i32` coefficients.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x8_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    fwd_txfm2d_raw::<8, 8, 64, 64>(input, output, stride, tx_type, TX_8X8 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 16 readable rows of 16 `i16`
// residuals at `stride` and `output` points to 256 writable (possibly
// uninitialized) `i32` coefficients.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x16_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    fwd_txfm2d_raw::<16, 16, 256, 256>(input, output, stride, tx_type, TX_16X16 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 32 readable rows of 32 `i16`
// residuals at `stride` and `output` points to 1024 writable (possibly
// uninitialized) `i32` coefficients.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x32_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    fwd_txfm2d_raw::<32, 32, 1024, 1024>(input, output, stride, tx_type, TX_32X32 as TX_SIZE, bd);
}

// The five 64-point sizes below apply AV1's 32x32 high-frequency zero-out by
// writing only the compacted top-left `min(W, 32) * min(H, 32)` column-major
// coefficients (matching the NEON 64-point kernels). Unlike upstream C's
// redundant tail `memset` on 64x64/64x32/64x16, elements beyond the compacted
// `av1_get_max_eob(tx_size)` count are left untouched because AV1 callers and
// tests only read the compacted coefficient region.

// SAFETY: caller guarantees `input` points to 64 readable rows of 64 `i16`
// residuals at `stride` and `output` points to 1024 writable (possibly
// uninitialized) `i32` coefficients (upper-left 32x32 quadrant).
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_64x64_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    fwd_txfm2d_raw::<64, 64, 4096, 2048>(input, output, stride, tx_type, TX_64X64 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 64 readable rows of 32 `i16`
// residuals at `stride` and `output` points to 1024 writable (possibly
// uninitialized) `i32` coefficients (top 32x32 half).
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x64_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    fwd_txfm2d_raw::<32, 64, 2048, 1024>(input, output, stride, tx_type, TX_32X64 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 32 readable rows of 64 `i16`
// residuals at `stride` and `output` points to 1024 writable (possibly
// uninitialized) `i32` coefficients (left 32x32 half).
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_64x32_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    fwd_txfm2d_raw::<64, 32, 2048, 2048>(input, output, stride, tx_type, TX_64X32 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 64 readable rows of 16 `i16`
// residuals at `stride` and `output` points to 512 writable (possibly
// uninitialized) `i32` coefficients (top 16x32 half).
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x64_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    fwd_txfm2d_raw::<16, 64, 1024, 512>(input, output, stride, tx_type, TX_16X64 as TX_SIZE, bd);
}

// SAFETY: caller guarantees `input` points to 16 readable rows of 64 `i16`
// residuals at `stride` and `output` points to 512 writable (possibly
// uninitialized) `i32` coefficients (left 32x16 half).
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_64x16_c(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    fwd_txfm2d_raw::<64, 16, 1024, 1024>(input, output, stride, tx_type, TX_64X16 as TX_SIZE, bd);
}

#[cfg(test)]
mod tests {
    use super::*;

    type RawFwd2dFn = unsafe fn(*const i16, *mut i32, i32, TX_TYPE, TX_SIZE, i32);

    const ALL_RAW_FWD2D: [(TX_SIZE, RawFwd2dFn); 19] = [
        (TX_4X4 as TX_SIZE, fwd_txfm2d_raw::<4, 4, 16, 16>),
        (TX_8X8 as TX_SIZE, fwd_txfm2d_raw::<8, 8, 64, 64>),
        (TX_16X16 as TX_SIZE, fwd_txfm2d_raw::<16, 16, 256, 256>),
        (TX_32X32 as TX_SIZE, fwd_txfm2d_raw::<32, 32, 1024, 1024>),
        (TX_64X64 as TX_SIZE, fwd_txfm2d_raw::<64, 64, 4096, 2048>),
        (TX_4X8 as TX_SIZE, fwd_txfm2d_raw::<4, 8, 32, 32>),
        (TX_8X4 as TX_SIZE, fwd_txfm2d_raw::<8, 4, 32, 32>),
        (TX_8X16 as TX_SIZE, fwd_txfm2d_raw::<8, 16, 128, 128>),
        (TX_16X8 as TX_SIZE, fwd_txfm2d_raw::<16, 8, 128, 128>),
        (TX_16X32 as TX_SIZE, fwd_txfm2d_raw::<16, 32, 512, 512>),
        (TX_32X16 as TX_SIZE, fwd_txfm2d_raw::<32, 16, 512, 512>),
        (TX_32X64 as TX_SIZE, fwd_txfm2d_raw::<32, 64, 2048, 1024>),
        (TX_64X32 as TX_SIZE, fwd_txfm2d_raw::<64, 32, 2048, 2048>),
        (TX_4X16 as TX_SIZE, fwd_txfm2d_raw::<4, 16, 64, 64>),
        (TX_16X4 as TX_SIZE, fwd_txfm2d_raw::<16, 4, 64, 64>),
        (TX_8X32 as TX_SIZE, fwd_txfm2d_raw::<8, 32, 256, 256>),
        (TX_32X8 as TX_SIZE, fwd_txfm2d_raw::<32, 8, 256, 256>),
        (TX_16X64 as TX_SIZE, fwd_txfm2d_raw::<16, 64, 1024, 512>),
        (TX_64X16 as TX_SIZE, fwd_txfm2d_raw::<64, 16, 1024, 1024>),
    ];

    #[test]
    fn fwd_txfm2d_all_19_sizes_and_bitdepths_uninit_output_and_dc() {
        let mut input = vec![0i16; 64 * 64];
        for bd in [8, 10, 12] {
            let val = ((1i32 << (bd - 1)) - 1) as i16;
            for &(tx_size, raw_fn) in &ALL_RAW_FWD2D {
                let w = tx_size_wide[tx_size as usize] as usize;
                let h = tx_size_high[tx_size as usize] as usize;
                let out_len = w.min(32) * h.min(32);

                input.fill(val);
                let mut raw_out = vec![MaybeUninit::<i32>::uninit(); out_len];
                // SAFETY: `input` has 64x64 elements at stride 64, and `raw_out` has `out_len` elements.
                unsafe {
                    raw_fn(
                        input.as_ptr(),
                        raw_out.as_mut_ptr().cast::<i32>(),
                        64,
                        DCT_DCT as TX_TYPE,
                        tx_size,
                        bd,
                    );
                }
                let mut slice_out = vec![MaybeUninit::<i32>::uninit(); out_len];
                fwd_txfm2d_slice(&input, 64, &mut slice_out, DCT_DCT as TX_TYPE, tx_size, bd);

                // SAFETY: both buffers are fully initialized over `0..out_len`.
                let raw_init: Vec<i32> =
                    raw_out.iter().map(|v| unsafe { v.assume_init() }).collect();
                let slice_init: Vec<i32> = slice_out
                    .iter()
                    .map(|v| unsafe { v.assume_init() })
                    .collect();
                assert_eq!(raw_init, slice_init, "bd={bd} size={w}x{h}");
                assert!(raw_init[0] > 0, "DC must be positive bd={bd} size={w}x{h}");
                assert!(
                    raw_init[1..].iter().all(|&c| c == 0),
                    "constant input must produce zero AC bd={bd} size={w}x{h}"
                );
            }
        }
    }

    #[test]
    fn fwd_txfm2d_flip_symmetries_across_bitdepths() {
        let mut src = [0i16; 16 * 16];
        for (i, slot) in src.iter_mut().enumerate() {
            *slot = ((i as i32 * 53 + 17) % 255 - 127) as i16;
        }
        for bd in [8, 10, 12] {
            for (tx_size, w, h) in [
                (TX_4X4 as TX_SIZE, 4usize, 4usize),
                (TX_4X8 as TX_SIZE, 4, 8),
                (TX_8X4 as TX_SIZE, 8, 4),
            ] {
                let mut ud_src = [0i16; 16 * 16];
                let mut lr_src = [0i16; 16 * 16];
                let mut both_src = [0i16; 16 * 16];
                for r in 0..h {
                    for c in 0..w {
                        ud_src[r * w + c] = src[(h - 1 - r) * w + c];
                        lr_src[r * w + c] = src[r * w + (w - 1 - c)];
                        both_src[r * w + c] = src[(h - 1 - r) * w + (w - 1 - c)];
                    }
                }
                let run = |buf: &[i16], tx_type: u32| -> Vec<i32> {
                    let mut out = vec![MaybeUninit::<i32>::uninit(); w * h];
                    fwd_txfm2d_slice(buf, w, &mut out, tx_type as TX_TYPE, tx_size, bd);
                    // SAFETY: `fwd_txfm2d_slice` initializes all `w * h` elements.
                    out.iter().map(|v| unsafe { v.assume_init() }).collect()
                };
                assert_eq!(run(&src, FLIPADST_DCT), run(&ud_src, ADST_DCT));
                assert_eq!(run(&src, DCT_FLIPADST), run(&lr_src, DCT_ADST));
                assert_eq!(run(&src, FLIPADST_FLIPADST), run(&both_src, ADST_ADST));
            }
        }
    }

    #[test]
    fn fwd_txfm2d_raw_supports_negative_stride_and_uninit_cfg_stage_range() {
        let mut buf = [0i16; 8 * 8];
        for (i, slot) in buf.iter_mut().enumerate() {
            *slot = ((i as i32 * 29) % 199 - 99) as i16;
        }
        let mut rev = [0i16; 8 * 8];
        for r in 0..8 {
            rev[r * 8..(r + 1) * 8].copy_from_slice(&buf[(7 - r) * 8..(8 - r) * 8]);
        }

        let mut pos_out = [MaybeUninit::<i32>::uninit(); 32];
        let mut neg_out = [MaybeUninit::<i32>::uninit(); 32];
        // SAFETY: `rev` and `buf` hold 8 rows of 8 `i16` values; starting at row 7
        // with stride -8 reads rows 7..=0 in bounds.
        unsafe {
            fwd_txfm2d_raw::<4, 8, 32, 32>(
                rev.as_ptr(),
                pos_out.as_mut_ptr().cast::<i32>(),
                8,
                ADST_DCT as TX_TYPE,
                TX_4X8 as TX_SIZE,
                10,
            );
            fwd_txfm2d_raw::<4, 8, 32, 32>(
                buf.as_ptr().add(7 * 8),
                neg_out.as_mut_ptr().cast::<i32>(),
                -8,
                ADST_DCT as TX_TYPE,
                TX_4X8 as TX_SIZE,
                10,
            );
        }
        for i in 0..32 {
            // SAFETY: both outputs are initialized by `fwd_txfm2d_raw`.
            unsafe {
                assert_eq!(pos_out[i].assume_init(), neg_out[i].assume_init());
            }
        }

        // Uninitialized `TXFM_2D_FLIP_CFG` and stage-range buffers.
        let mut cfg = MaybeUninit::<TXFM_2D_FLIP_CFG>::uninit();
        let mut sr_col = [MaybeUninit::<i8>::uninit(); 12];
        let mut sr_row = [MaybeUninit::<i8>::uninit(); 12];
        // SAFETY: `cfg` is valid for writes; `sr_col`/`sr_row` have 12 writable bytes.
        unsafe {
            av1_get_fwd_txfm_cfg(
                FLIPADST_ADST as TX_TYPE,
                TX_8X16 as TX_SIZE,
                cfg.as_mut_ptr(),
            );
            let cfg_ref = cfg.assume_init_ref();
            av1_gen_fwd_stage_range(
                sr_col.as_mut_ptr().cast::<i8>(),
                sr_row.as_mut_ptr().cast::<i8>(),
                cfg_ref,
                12,
            );
            let safe_cfg = get_fwd_txfm_cfg(FLIPADST_ADST as TX_TYPE, TX_8X16 as TX_SIZE);
            let (exp_col, exp_row) = gen_fwd_stage_range(&safe_cfg, 12);
            for i in 0..safe_cfg.stage_num_col {
                assert_eq!(sr_col[i].assume_init(), exp_col[i]);
            }
            for i in 0..safe_cfg.stage_num_row {
                assert_eq!(sr_row[i].assume_init(), exp_row[i]);
            }
        }
    }
}
