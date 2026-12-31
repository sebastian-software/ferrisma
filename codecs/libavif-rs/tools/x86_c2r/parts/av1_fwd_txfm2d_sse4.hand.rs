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

// Translated from the high-bitdepth part of
// upstream/aom/av1/encoder/x86/av1_fwd_txfm2d_sse4.c (ADR 0056, ADR 0058).
// Upstream compiles this file with -msse4.1. Function names, helper structure,
// and intrinsic sequences follow the original; every function carries
// `#[target_feature(enable = "sse4.1")]`.
// The straight-line function bodies were transliterated with statement-
// rewriting scripts (not C2Rust) and then compared with the C function by
// function: identifiers, constants and operators in order (ADR 0058).
//
// Translation notes:
// - Only av1_fwd_txfm2d_32x32_sse4_1 and av1_fwd_txfm2d_64x64_sse4_1 and the
//   helpers they use are translated. The rest of the file (the low-bitdepth
//   lowbd_fwd_txfm2d_*_sse4_1 functions and the RTCD function
//   av1_lowbd_fwd_txfm_sse4_1, which depend on av1_fwd_txfm_sse2.c) is outside
//   the port's kernel set, as av1_lowbd_fwd_txfm_neon is on Arm.
// - TxfmFuncSSE2 becomes an `Option<unsafe fn ..>` alias; fwd_txfm_type_to_func
//   returns None where C returns NULL after `assert(0)`, and the caller's
//   unconditional call becomes `.unwrap()`.
// - TXFM_2D_FLIP_CFG and av1_get_fwd_txfm_cfg come from the translated C
//   (av1/encoder/av1_fwd_txfm2d.c). The uninitialized C `cfg` and
//   DECLARE_ALIGNED buffers are zero-initialized; av1_get_fwd_txfm_cfg fills
//   every field read here, and the buffers are written before they are read.
// - The int8_t shift entries are promoted to `int` before negation, as in C.
// - Array parameters stay raw pointers, so the in-place
//   av1_round_shift_array_32_sse4_1(out_128, out_128, ...) keeps the C
//   aliasing.
#![allow(clippy::all)]

use core::arch::x86_64::*;

use crate::av1::common::common_data::tx_size_wide;
use crate::av1::encoder::av1_fwd_txfm2d::av1_get_fwd_txfm_cfg;
use crate::types::TXFM_2D_FLIP_CFG;
use crate::simd::av1__common__x86__av1_txfm_sse4::av1_round_shift_array_32_sse4_1;
use crate::simd::av1__encoder__x86__av1_txfm1d_sse4::{av1_fdct32_sse4_1, av1_fdct64_sse4_1,
                                                       av1_idtx32_sse4_1, transpose_32};

// From aom_dsp/txfm_common.h and av1/common/enums.h.
pub type TX_TYPE = u8;
type TX_SIZE = u8;
const TX_32X32: TX_SIZE = 3;
const TX_64X64: TX_SIZE = 4;
const TX_SIZES: TX_SIZE = 5;

// From av1/common/av1_txfm.h.
type TXFM_TYPE = u8;
const TXFM_TYPE_DCT32: TXFM_TYPE = 3;
const TXFM_TYPE_DCT64: TXFM_TYPE = 4;
const TXFM_TYPE_IDENTITY32: TXFM_TYPE = 11;

#[repr(C, align(16))]
struct Aligned16<T>(T);

#[inline]
#[target_feature(enable = "sse4.1")]
fn int16_array_with_stride_to_int32_array_without_stride(
    stride: i32,
    txfm1d_size: i32,
    load_in: impl Fn(isize) -> i16,
    store_out: impl Fn(isize, i32),
) {
    let mut r: i32 = 0;
    while r < txfm1d_size {
        let mut c: i32 = 0;
        while c < txfm1d_size {
            store_out(
                (r * txfm1d_size + c) as isize,
                load_in((r * stride + c) as isize) as i32,
            );
            c += 1;
        }
        r += 1;
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn run_txfm_1d(txfm_type: TXFM_TYPE, cos_bit: i8, dst_is_buf: bool, run_1d: &impl Fn(u8, bool, isize, i32, i32, i32)) {
    match txfm_type {
        TXFM_TYPE_DCT32 => for col in 0..8 { run_1d(0, dst_is_buf, col, cos_bit as i32, 8, 0); },
        TXFM_TYPE_DCT64 => for col in 0..16 { run_1d(1, dst_is_buf, col, cos_bit as i32, 16, 16); },
        TXFM_TYPE_IDENTITY32 => for i in 0..8 { run_1d(2, dst_is_buf, i * 32, cos_bit as i32, 1, 0); },
        _ => debug_assert!(false),
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn fwd_txfm2d_sse4_1_body(
    (stride, tx_size, shifts, cos_bit_col, cos_bit_row, txfm_type_col, txfm_type_row): (i32, TX_SIZE, [i8; 3], i8, i8, TXFM_TYPE, TXFM_TYPE),
    load_in: impl Fn(isize) -> i16,
    store_buf: impl Fn(isize, i32),
    buf_op: impl Fn(u8, bool, isize, i32, i32, i32),
) {
    debug_assert!(tx_size < TX_SIZES);
    let txfm_size: i32 = tx_size_wide[tx_size as usize];
    let txfm2d_size_128: i32 = txfm_size * txfm_size / 4;

    int16_array_with_stride_to_int32_array_without_stride(stride, txfm_size, load_in, store_buf);
    buf_op(3, true, 0, txfm2d_size_128, -(shifts[0] as i32), 0);
    run_txfm_1d(txfm_type_col, cos_bit_col, true, &buf_op);
    buf_op(3, true, 0, txfm2d_size_128, -(shifts[1] as i32), 0);
    buf_op(4, false, 0, txfm_size, 0, 0);
    run_txfm_1d(txfm_type_row, cos_bit_row, false, &buf_op);
    buf_op(3, false, 0, txfm2d_size_128, -(shifts[2] as i32), 0);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn fwd_txfm2d_64x64_sse4_1_body(
    (stride, tx_size, shift1, shift2, cos_bit_col, cos_bit_row, txfm_type_col): (i32, TX_SIZE, i8, i8, i8, i8, TXFM_TYPE),
    load_in: impl Fn(isize) -> i16,
    store_out: impl Fn(isize, i32),
    buf_op: impl Fn(u8, bool, isize, i32, i32, i32),
) {
    debug_assert!(tx_size < TX_SIZES);
    let txfm_size: i32 = tx_size_wide[tx_size as usize];
    let mut txfm2d_size_128: i32 = txfm_size * txfm_size / 4;
    let col_num: i32 = txfm_size / 4;

    int16_array_with_stride_to_int32_array_without_stride(stride, txfm_size, load_in, store_out);
    /*col wise transform*/
    run_txfm_1d(txfm_type_col, cos_bit_col, true, &buf_op);
    buf_op(3, true, 0, txfm2d_size_128, -(shift1 as i32), 0);
    buf_op(4, false, 0, txfm_size, 0, 0);

    /*row wise transform*/
    let mut col: i32 = 0;
    while col < (col_num >> 1) {
        buf_op(1, false, col as isize, cos_bit_row as i32, col_num, col_num >> 1);
        col += 1;
    }

    txfm2d_size_128 = (col_num >> 1) * (txfm_size >> 1);
    buf_op(3, false, 0, txfm2d_size_128, -(shift2 as i32), 0);
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn run_txfm_buf_op(buf_128: *mut __m128i, out_128: *mut __m128i, op: u8, db: bool, o: isize, a: i32, b: i32, c: i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `buf_128`/`out_128` cover the transform block.
    let (i, d) = if db { (out_128.offset(o), buf_128.offset(o)) } else { (buf_128.offset(o), out_128.offset(o)) };
    match op {
        0 => av1_fdct32_sse4_1(i, d, a, b),
        1 => av1_fdct64_sse4_1(i, d, a as i8, b, c),
        2 => av1_idtx32_sse4_1(i, d, a, b),
        3 => av1_round_shift_array_32_sse4_1(if db { buf_128 } else { out_128 }, out_128, a, b),
        _ => transpose_32(a, out_128, buf_128),
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x32_sse4_1(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available, `input` is valid for a 32x32
    // block with `stride`, and `output` is valid for 1024 aligned `i32` coefficients.
    let mut txfm_buf: Aligned16<[i32; 1024]> = Aligned16([0; 1024]);
    let mut cfg: TXFM_2D_FLIP_CFG = core::mem::zeroed();
    av1_get_fwd_txfm_cfg(tx_type, TX_32X32, &raw mut cfg);
    let (bp, b128, o128) = (txfm_buf.0.as_mut_ptr(), txfm_buf.0.as_mut_ptr() as *mut __m128i, output as *mut __m128i);
    let s = [*cfg.shift.add(0), *cfg.shift.add(1), *cfg.shift.add(2)];
    fwd_txfm2d_sse4_1_body(
        (stride, cfg.tx_size, s, cfg.cos_bit_col, cfg.cos_bit_row, cfg.txfm_type_col, cfg.txfm_type_row),
        _rd(input), _wr(bp), |op, db, o, a, b, c| unsafe { run_txfm_buf_op(b128, o128, op, db, o, a, b, c) },
    );
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_64x64_sse4_1(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available, `input` is valid for a 64x64
    // block with `stride`, and `output` is valid for 4096 aligned `i32` coefficients.
    let mut txfm_buf: Aligned16<[i32; 4096]> = Aligned16([0; 4096]);
    let mut cfg: TXFM_2D_FLIP_CFG = core::mem::zeroed();
    av1_get_fwd_txfm_cfg(tx_type, TX_64X64, &raw mut cfg);
    let (b128, o128) = (txfm_buf.0.as_mut_ptr() as *mut __m128i, output as *mut __m128i);
    fwd_txfm2d_64x64_sse4_1_body(
        (stride, cfg.tx_size, *cfg.shift.add(1), *cfg.shift.add(2), cfg.cos_bit_col, cfg.cos_bit_row, cfg.txfm_type_col),
        _rd(input), _wr(output), |op, db, o, a, b, c| unsafe { run_txfm_buf_op(b128, o128, op, db, o, a, b, c) },
    );
}
