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
fn fwd_txfm2d_big_body(
    big: bool,
    stride: i32,
    cfg: &TXFM_2D_FLIP_CFG,
    shifts: [i8; 3],
    load_in: impl Fn(isize) -> i16,
    store_init: impl Fn(isize, i32),
    buf_op: impl Fn(u8, bool, isize, i32, i32, i32),
) {
    debug_assert!(cfg.tx_size < TX_SIZES);
    let txfm_size: i32 = tx_size_wide[cfg.tx_size as usize];
    let mut txfm2d_size_128: i32 = txfm_size * txfm_size / 4;
    int16_array_with_stride_to_int32_array_without_stride(stride, txfm_size, load_in, store_init);
    if !big {
        buf_op(3, true, 0, txfm2d_size_128, -(shifts[0] as i32), 0);
        run_txfm_1d(cfg.txfm_type_col, cfg.cos_bit_col, true, &buf_op);
        buf_op(3, true, 0, txfm2d_size_128, -(shifts[1] as i32), 0);
        buf_op(4, false, 0, txfm_size, 0, 0);
        run_txfm_1d(cfg.txfm_type_row, cfg.cos_bit_row, false, &buf_op);
        buf_op(3, false, 0, txfm2d_size_128, -(shifts[2] as i32), 0);
        return;
    }
    let col_num: i32 = txfm_size / 4;
    run_txfm_1d(cfg.txfm_type_col, cfg.cos_bit_col, true, &buf_op);
    buf_op(3, true, 0, txfm2d_size_128, -(shifts[1] as i32), 0);
    buf_op(4, false, 0, txfm_size, 0, 0);
    for col in 0..(col_num >> 1) {
        buf_op(1, false, col as isize, cfg.cos_bit_row as i32, col_num, col_num >> 1);
    }
    txfm2d_size_128 = (col_num >> 1) * (txfm_size >> 1);
    buf_op(3, false, 0, txfm2d_size_128, -(shifts[2] as i32), 0);
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn run_txfm_buf_op(b: *mut __m128i, o128: *mut __m128i, op: u8, db: bool, o: isize, a: i32, p: i32, c: i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `b`/`o128` cover the transform block.
    let (i, d) = if db { (o128.offset(o), b.offset(o)) } else { (b.offset(o), o128.offset(o)) };
    match op {
        0 => av1_fdct32_sse4_1(i, d, a, p),
        1 => av1_fdct64_sse4_1(i, d, a as i8, p, c),
        2 => av1_idtx32_sse4_1(i, d, a, p),
        3 => av1_round_shift_array_32_sse4_1(if db { b } else { o128 }, o128, a, p),
        _ => transpose_32(a, o128, b),
    }
}

macro_rules! fwd_txfm2d_big_sse4 {
    ($name:ident, $n:expr, $tx:expr, $big:expr) => {
        #[target_feature(enable = "sse4.1")]
        pub unsafe extern "C-unwind" fn $name(
            input: *const i16, output: *mut i32, stride: i32, tx_type: TX_TYPE, _bd: i32,
        ) {
            // SAFETY: Caller guarantees SSE4.1 is available and `input`/`output` cover the `$tx` block.
            let mut txfm_buf = Aligned16([0i32; $n]);
            let mut cfg = core::mem::zeroed::<TXFM_2D_FLIP_CFG>();
            av1_get_fwd_txfm_cfg(tx_type, $tx, &raw mut cfg);
            let (bp, o128) = (txfm_buf.0.as_mut_ptr(), output.cast::<__m128i>());
            let b128 = bp.cast::<__m128i>();
            let op = |op, db, o, a, b, c| unsafe { run_txfm_buf_op(b128, o128, op, db, o, a, b, c) };
            let s = [*cfg.shift, *cfg.shift.add(1), *cfg.shift.add(2)];
            let dst = if $big { output } else { bp };
            fwd_txfm2d_big_body($big, stride, &cfg, s, _rd(input), _wr(dst), op);
        }
    };
}

fwd_txfm2d_big_sse4!(av1_fwd_txfm2d_32x32_sse4_1, 1024, TX_32X32, false);
fwd_txfm2d_big_sse4!(av1_fwd_txfm2d_64x64_sse4_1, 4096, TX_64X64, true);
