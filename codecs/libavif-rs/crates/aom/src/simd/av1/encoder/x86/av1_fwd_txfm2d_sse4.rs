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

use crate::simd::aom_dsp__x86__intrapred_avx2::ptr_ops::*;
use core::arch::x86_64::*;

use crate::av1::common::common_data::tx_size_wide;
use crate::av1::encoder::av1_fwd_txfm2d::av1_get_fwd_txfm_cfg;
use crate::simd::av1__common__x86__av1_txfm_sse4::av1_round_shift_array_32_sse4_1;
use crate::simd::av1__encoder__x86__av1_txfm1d_sse4::{
    av1_fdct32_sse4_1, av1_fdct64_sse4_1, av1_idtx32_sse4_1, transpose_32,
};
use crate::types::TXFM_2D_FLIP_CFG;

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
fn run_txfm_1d(
    txfm_type: TXFM_TYPE,
    cos_bit: i8,
    dst_is_buf: bool,
    run_1d: &impl Fn(u8, bool, isize, i32, i32, i32),
) {
    match txfm_type {
        TXFM_TYPE_DCT32 => {
            for col in 0..8 {
                run_1d(0, dst_is_buf, col, cos_bit as i32, 8, 0);
            }
        }
        TXFM_TYPE_DCT64 => {
            for col in 0..16 {
                run_1d(1, dst_is_buf, col, cos_bit as i32, 16, 16);
            }
        }
        TXFM_TYPE_IDENTITY32 => {
            for i in 0..8 {
                run_1d(2, dst_is_buf, i * 32, cos_bit as i32, 1, 0);
            }
        }
        _ => debug_assert!(false),
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn fwd_txfm2d_sse4_1_body(
    (stride, tx_size, shifts, cos_bit_col, cos_bit_row, txfm_type_col, txfm_type_row): (
        i32,
        TX_SIZE,
        [i8; 3],
        i8,
        i8,
        TXFM_TYPE,
        TXFM_TYPE,
    ),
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
    (stride, tx_size, shift1, shift2, cos_bit_col, cos_bit_row, txfm_type_col): (
        i32,
        TX_SIZE,
        i8,
        i8,
        i8,
        i8,
        TXFM_TYPE,
    ),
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
        buf_op(
            1,
            false,
            col as isize,
            cos_bit_row as i32,
            col_num,
            col_num >> 1,
        );
        col += 1;
    }

    txfm2d_size_128 = (col_num >> 1) * (txfm_size >> 1);
    buf_op(3, false, 0, txfm2d_size_128, -(shift2 as i32), 0);
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn run_txfm_buf_op(
    buf_128: *mut __m128i,
    out_128: *mut __m128i,
    op: u8,
    db: bool,
    o: isize,
    a: i32,
    b: i32,
    c: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available and `buf_128`/`out_128` cover the transform block.
    let (i, d) = if db {
        (out_128.offset(o), buf_128.offset(o))
    } else {
        (buf_128.offset(o), out_128.offset(o))
    };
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
    let (bp, b128, o128) = (
        txfm_buf.0.as_mut_ptr(),
        txfm_buf.0.as_mut_ptr() as *mut __m128i,
        output as *mut __m128i,
    );
    let s = [*cfg.shift.add(0), *cfg.shift.add(1), *cfg.shift.add(2)];
    fwd_txfm2d_sse4_1_body(
        (
            stride,
            cfg.tx_size,
            s,
            cfg.cos_bit_col,
            cfg.cos_bit_row,
            cfg.txfm_type_col,
            cfg.txfm_type_row,
        ),
        _rd(input),
        _wr(bp),
        |op, db, o, a, b, c| unsafe { run_txfm_buf_op(b128, o128, op, db, o, a, b, c) },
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
    let (b128, o128) = (
        txfm_buf.0.as_mut_ptr() as *mut __m128i,
        output as *mut __m128i,
    );
    fwd_txfm2d_64x64_sse4_1_body(
        (
            stride,
            cfg.tx_size,
            *cfg.shift.add(1),
            *cfg.shift.add(2),
            cfg.cos_bit_col,
            cfg.cos_bit_row,
            cfg.txfm_type_col,
        ),
        _rd(input),
        _wr(output),
        |op, db, o, a, b, c| unsafe { run_txfm_buf_op(b128, o128, op, db, o, a, b, c) },
    );
}

// ---------------------------------------------------------------------------
// The low-bitdepth functions of av1_fwd_txfm2d_sse4.c (lowbd_fwd_txfm2d_*_sse4_1 and
// av1_lowbd_fwd_txfm_sse4_1), transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).

use crate::aom_dsp::aom_dsp_common::AOMMIN;
use crate::av1::common::av1_txfm::{get_flip_cfg, get_rect_tx_log_ratio, get_txh_idx, get_txw_idx};
use crate::av1::common::common_data::tx_size_high;
use crate::av1::encoder::av1_fwd_txfm2d::{
    av1_fwd_cos_bit_col, av1_fwd_cos_bit_row, av1_fwd_txfm_shift_ls,
};
use crate::av1::encoder::hybrid_fwd_txfm::av1_lowbd_fwd_txfm_c;
use crate::simd::aom_dsp__x86__transpose_sse2::*;
use crate::simd::av1__common__x86__av1_inv_txfm_ssse3::{
    NewSqrt2, DCT_DCT, TX_32X64, TX_4X4, TX_64X32, TX_SIZES_ALL,
};
use crate::simd::av1__common__x86__av1_txfm_sse2::*;
use crate::simd::av1__common__x86__av1_txfm_sse4::av1_round_shift_rect_array_32_sse4_1;
use crate::simd::av1__encoder__x86__av1_fwd_txfm_sse2::*;
use crate::types::TxfmParam;

type FwdTxfm2dFunc = Option<unsafe fn(*const i16, *mut i32, i32, u8, i32)>;

#[inline]
#[target_feature(enable = "sse4.1")]
fn store_output_32bit_w8_body(
    (stride, out_size): (i32, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
    _op2: impl Fn(isize) -> __m128i,
) {
    for i in 0..out_size {
        _op1(((stride * i) as isize) * 4_isize, _op0(i as isize));
        _op1(
            (((stride * i) as isize) + 4_isize) * 4_isize,
            _op2(i as isize),
        );
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn lowbd_fwd_txfm2d_64x64_sse4_1_body<
    _F0: Fn(usize, isize) -> __m128i,
    _F1: Fn(usize, isize) -> i8,
    _F2: Fn(isize, isize),
    _F3: Fn(isize, __m128i),
    _F4: Fn(usize, isize, __m128i),
    _F5: Fn(transform_1d_sse2, isize, isize, i8),
>(
    (_op3, tx_type): (_F0, u8),
    (_op2, stride, bd): (_F1, i32, i32),
    (_op5, _op14): (_F2, _F3),
    (_op1, _op4): (_F4, _F5),
    _op0: impl Fn(isize) -> __m128i,
    _op9: impl Fn(usize, i8, i32, i32),
    _op11: impl Fn(usize, i32, i32),
) {
    let _ = bd;
    let _ = tx_type;
    debug_assert!((tx_type as i32) == DCT_DCT);
    let tx_size: u8 = TX_64X64 as u8;
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let cos_bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let cos_bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let width: i32 = tx_size_wide[tx_size as usize];
    let height: i32 = tx_size_high[tx_size as usize];
    let col_txfm: transform_1d_sse2 = Some(av1_fdct8x64_new_sse2);
    let width_div8: i32 = width >> 3;
    let height_div8: i32 = height >> 3;
    for i in 0..width_div8 {
        crate::simd::av1__common__x86__av1_txfm_sse2::load_buffer_16bit_to_16bit_body(
            (stride, height),
            |o| _op0((((8 * i) as isize) * 2_isize) + o),
            |_r0, _r1| _op1(0, _r0, _r1),
        );
        crate::simd::av1__common__x86__av1_txfm_sse2::round_shift_16bit_body(
            (height, _op2(_shift_ti, shift) as i32),
            |_r0| _op3(0, _r0),
            |_r0, _r1| _op1(0, _r0, _r1),
        );
        _op4(col_txfm, 0_isize, 0_isize, cos_bit_col as i8);
        crate::simd::av1__common__x86__av1_txfm_sse2::round_shift_16bit_body(
            (height, _op2(_shift_ti, shift + 1_isize) as i32),
            |_r0| _op3(0, _r0),
            |_r0, _r1| _op1(0, _r0, _r1),
        );
        {
            let mut j: i32 = 0;
            while j < AOMMIN(4, height_div8) {
                _op5(
                    (j * 8) as isize,
                    ((j * width) as isize) + ((8 * i) as isize),
                );
                j += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        while i < AOMMIN(4, height_div8) {
            let mut buf: isize = (width * i) as isize;
            for j in 0..width {
                _op1(
                    1,
                    j as isize,
                    _mm_cvtepi16_epi32(_op3(1, buf + (j as isize))),
                );
                _op1(
                    2,
                    j as isize,
                    _mm_cvtepi16_epi32(_mm_unpackhi_epi64(
                        _op3(1, buf + (j as isize)),
                        _op3(1, buf + (j as isize)),
                    )),
                );
            }
            _op9(0, cos_bit_row as i8, 1, 1);
            _op9(1, cos_bit_row as i8, 1, 1);
            _op11(0, 32, -(_op2(_shift_ti, shift + 2_isize) as i32));
            _op11(1, 32, -(_op2(_shift_ti, shift + 2_isize) as i32));
            store_output_32bit_w8_body(
                (32, 32),
                |_r0| _op3(2, _r0),
                |o, v| _op14((((i * 8) as isize) * 4_isize) + o, v),
                |_r0| _op3(3, _r0),
            );
            i += 1;
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn lowbd_fwd_txfm2d_64x64_sse4_1(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_fwd_txfm2d_64x64_sse4_1`.
    let (mut buf0, mut buf1) = ([_mm_setzero_si128(); 64], [_mm_setzero_si128(); 512]);
    let (mut bufA, mut bufB) = ([_mm_setzero_si128(); 64], [_mm_setzero_si128(); 64]);
    let (_p_buf0, _p_buf1) = (buf0.as_mut_ptr(), buf1.as_mut_ptr());
    let (_p_bufA, _p_bufB) = (bufA.as_mut_ptr(), bufB.as_mut_ptr());
    lowbd_fwd_txfm2d_64x64_sse4_1_body(
        (_rdm_n([_p_buf0, _p_buf1, _p_bufA, _p_bufB]), tx_type),
        (_rd_tab(&raw const av1_fwd_txfm_shift_ls), stride, bd),
        (_tr8x8(_p_buf0.cast_const(), _p_buf1), _wra_b(output)),
        (_wr_n([_p_buf0, _p_bufA, _p_bufB]), _fn_tx3(_p_buf0)),
        _rda_b(input),
        |i: usize, a2, a3, a4| unsafe {
            av1_fdct64_sse4_1([_p_bufA, _p_bufB][i], [_p_bufA, _p_bufB][i], a2, a3, a4)
        },
        |i: usize, a2, a3| unsafe {
            av1_round_shift_array_32_sse4_1(
                [_p_bufA, _p_bufB][i] as *const _,
                [_p_bufA, _p_bufB][i],
                a2,
                a3,
            )
        },
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn lowbd_fwd_txfm2d_64x32_sse4_1_body<
    _F0: Fn(usize, isize) -> __m128i,
    _F1: Fn(usize, isize) -> i8,
    _F2: Fn(isize, isize),
    _F3: Fn(isize, __m128i),
    _F4: Fn(usize, isize, __m128i),
    _F5: Fn(transform_1d_sse2, isize, isize, i8),
>(
    (_op3, tx_type): (_F0, u8),
    (_op2, stride, bd): (_F1, i32, i32),
    (_op5, _op14): (_F2, _F3),
    (_op1, _op4): (_F4, _F5),
    _op0: impl Fn(isize) -> __m128i,
    _op9: impl Fn(usize, i8, i32, i32),
    _op11: impl Fn(usize, i32, i32, i32),
) {
    let _ = bd;
    let tx_size: u8 = TX_64X32 as u8;
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let cos_bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let cos_bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let width: i32 = tx_size_wide[tx_size as usize];
    let height: i32 = tx_size_high[tx_size as usize];
    let col_txfm: transform_1d_sse2 = col_txfm8x32_arr[tx_type as usize];
    let width_div8: i32 = width >> 3;
    let height_div8: i32 = height >> 3;
    for i in 0..width_div8 {
        crate::simd::av1__common__x86__av1_txfm_sse2::load_buffer_16bit_to_16bit_body(
            (stride, height),
            |o| _op0((((8 * i) as isize) * 2_isize) + o),
            |_r0, _r1| _op1(0, _r0, _r1),
        );
        crate::simd::av1__common__x86__av1_txfm_sse2::round_shift_16bit_body(
            (height, _op2(_shift_ti, shift) as i32),
            |_r0| _op3(0, _r0),
            |_r0, _r1| _op1(0, _r0, _r1),
        );
        _op4(col_txfm, 0_isize, 0_isize, cos_bit_col as i8);
        crate::simd::av1__common__x86__av1_txfm_sse2::round_shift_16bit_body(
            (height, _op2(_shift_ti, shift + 1_isize) as i32),
            |_r0| _op3(0, _r0),
            |_r0, _r1| _op1(0, _r0, _r1),
        );
        {
            let mut j: i32 = 0;
            while j < AOMMIN(4, height_div8) {
                _op5(
                    (j * 8) as isize,
                    ((j * width) as isize) + ((8 * i) as isize),
                );
                j += 1;
            }
        }
    }
    debug_assert!((tx_type as i32) == DCT_DCT);
    {
        let mut i: i32 = 0;
        while i < AOMMIN(4, height_div8) {
            let mut buf: isize = (width * i) as isize;
            for j in 0..width {
                _op1(
                    1,
                    j as isize,
                    _mm_cvtepi16_epi32(_op3(1, buf + (j as isize))),
                );
                _op1(
                    2,
                    j as isize,
                    _mm_cvtepi16_epi32(_mm_unpackhi_epi64(
                        _op3(1, buf + (j as isize)),
                        _op3(1, buf + (j as isize)),
                    )),
                );
            }
            _op9(0, cos_bit_row as i8, 1, 1);
            _op9(1, cos_bit_row as i8, 1, 1);
            _op11(0, 32, -(_op2(_shift_ti, shift + 2_isize) as i32), NewSqrt2);
            _op11(1, 32, -(_op2(_shift_ti, shift + 2_isize) as i32), NewSqrt2);
            store_output_32bit_w8_body(
                (32, 32),
                |_r0| _op3(2, _r0),
                |o, v| _op14((((i * 8) as isize) * 4_isize) + o, v),
                |_r0| _op3(3, _r0),
            );
            i += 1;
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn lowbd_fwd_txfm2d_64x32_sse4_1(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_fwd_txfm2d_64x32_sse4_1`.
    let (mut buf0, mut buf1) = ([_mm_setzero_si128(); 64], [_mm_setzero_si128(); 256]);
    let (mut bufA, mut bufB) = ([_mm_setzero_si128(); 64], [_mm_setzero_si128(); 64]);
    let (_p_buf0, _p_buf1) = (buf0.as_mut_ptr(), buf1.as_mut_ptr());
    let (_p_bufA, _p_bufB) = (bufA.as_mut_ptr(), bufB.as_mut_ptr());
    lowbd_fwd_txfm2d_64x32_sse4_1_body(
        (_rdm_n([_p_buf0, _p_buf1, _p_bufA, _p_bufB]), tx_type),
        (_rd_tab(&raw const av1_fwd_txfm_shift_ls), stride, bd),
        (_tr8x8(_p_buf0.cast_const(), _p_buf1), _wra_b(output)),
        (_wr_n([_p_buf0, _p_bufA, _p_bufB]), _fn_tx3(_p_buf0)),
        _rda_b(input),
        |i: usize, a2, a3, a4| unsafe {
            av1_fdct64_sse4_1([_p_bufA, _p_bufB][i], [_p_bufA, _p_bufB][i], a2, a3, a4)
        },
        |i: usize, a2, a3, a4| unsafe {
            av1_round_shift_rect_array_32_sse4_1(
                [_p_bufA, _p_bufB][i] as *const _,
                [_p_bufA, _p_bufB][i],
                a2,
                a3,
                a4,
            )
        },
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn lowbd_fwd_txfm2d_32x64_sse4_1_body<
    _F0: Fn(usize, isize) -> __m128i,
    _F1: Fn(usize, isize) -> i8,
    _F2: Fn(isize, isize),
    _F3: Fn(isize, __m128i),
    _F4: Fn(usize, isize, __m128i),
    _F5: Fn(transform_1d_sse2, isize, isize, i8),
>(
    (_op3, tx_type): (_F0, u8),
    (_op2, stride, bd): (_F1, i32, i32),
    (_op5, _op14): (_F2, _F3),
    (_op1, _op4): (_F4, _F5),
    _op0: impl Fn(isize) -> __m128i,
    _op9: impl Fn(usize, i32, i32),
    _op11: impl Fn(usize, i32, i32, i32),
) {
    let _ = bd;
    let _ = tx_type;
    debug_assert!((tx_type as i32) == DCT_DCT);
    let tx_size: u8 = TX_32X64 as u8;
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let cos_bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let cos_bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let width: i32 = tx_size_wide[tx_size as usize];
    let height: i32 = tx_size_high[tx_size as usize];
    let col_txfm: transform_1d_sse2 = Some(av1_fdct8x64_new_sse2);
    let width_div8: i32 = width >> 3;
    let height_div8: i32 = height >> 3;
    for i in 0..width_div8 {
        crate::simd::av1__common__x86__av1_txfm_sse2::load_buffer_16bit_to_16bit_body(
            (stride, height),
            |o| _op0((((8 * i) as isize) * 2_isize) + o),
            |_r0, _r1| _op1(0, _r0, _r1),
        );
        crate::simd::av1__common__x86__av1_txfm_sse2::round_shift_16bit_body(
            (height, _op2(_shift_ti, shift) as i32),
            |_r0| _op3(0, _r0),
            |_r0, _r1| _op1(0, _r0, _r1),
        );
        _op4(col_txfm, 0_isize, 0_isize, cos_bit_col as i8);
        crate::simd::av1__common__x86__av1_txfm_sse2::round_shift_16bit_body(
            (height, _op2(_shift_ti, shift + 1_isize) as i32),
            |_r0| _op3(0, _r0),
            |_r0, _r1| _op1(0, _r0, _r1),
        );
        {
            let mut j: i32 = 0;
            while j < AOMMIN(4, height_div8) {
                _op5(
                    (j * 8) as isize,
                    ((j * width) as isize) + ((8 * i) as isize),
                );
                j += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        while i < AOMMIN(4, height_div8) {
            let mut buf: isize = (width * i) as isize;
            for j in 0..width {
                _op1(
                    1,
                    j as isize,
                    _mm_cvtepi16_epi32(_op3(1, buf + (j as isize))),
                );
                _op1(
                    2,
                    j as isize,
                    _mm_cvtepi16_epi32(_mm_unpackhi_epi64(
                        _op3(1, buf + (j as isize)),
                        _op3(1, buf + (j as isize)),
                    )),
                );
            }
            _op9(0, cos_bit_row, 1);
            _op9(1, cos_bit_row, 1);
            _op11(0, 32, -(_op2(_shift_ti, shift + 2_isize) as i32), NewSqrt2);
            _op11(1, 32, -(_op2(_shift_ti, shift + 2_isize) as i32), NewSqrt2);
            store_output_32bit_w8_body(
                (32, 32),
                |_r0| _op3(2, _r0),
                |o, v| _op14((((i * 8) as isize) * 4_isize) + o, v),
                |_r0| _op3(3, _r0),
            );
            i += 1;
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn lowbd_fwd_txfm2d_32x64_sse4_1(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_fwd_txfm2d_32x64_sse4_1`.
    let (mut buf0, mut buf1) = ([_mm_setzero_si128(); 64], [_mm_setzero_si128(); 256]);
    let (mut bufA, mut bufB) = ([_mm_setzero_si128(); 32], [_mm_setzero_si128(); 32]);
    let (_p_buf0, _p_buf1) = (buf0.as_mut_ptr(), buf1.as_mut_ptr());
    let (_p_bufA, _p_bufB) = (bufA.as_mut_ptr(), bufB.as_mut_ptr());
    lowbd_fwd_txfm2d_32x64_sse4_1_body(
        (_rdm_n([_p_buf0, _p_buf1, _p_bufA, _p_bufB]), tx_type),
        (_rd_tab(&raw const av1_fwd_txfm_shift_ls), stride, bd),
        (_tr8x8(_p_buf0.cast_const(), _p_buf1), _wra_b(output)),
        (_wr_n([_p_buf0, _p_bufA, _p_bufB]), _fn_tx3(_p_buf0)),
        _rda_b(input),
        |i: usize, a2, a3| unsafe {
            av1_fdct32_sse4_1([_p_bufA, _p_bufB][i], [_p_bufA, _p_bufB][i], a2, a3)
        },
        |i: usize, a2, a3, a4| unsafe {
            av1_round_shift_rect_array_32_sse4_1(
                [_p_bufA, _p_bufB][i] as *const _,
                [_p_bufA, _p_bufB][i],
                a2,
                a3,
                a4,
            )
        },
    );
}

static fwd_txfm2d_func_ls: [FwdTxfm2dFunc; (TX_SIZES_ALL) as usize] = [
    Some(av1_lowbd_fwd_txfm2d_4x4_sse2),
    Some(av1_lowbd_fwd_txfm2d_8x8_sse2),
    Some(av1_lowbd_fwd_txfm2d_16x16_sse2),
    Some(av1_lowbd_fwd_txfm2d_32x32_sse2),
    Some(lowbd_fwd_txfm2d_64x64_sse4_1),
    Some(av1_lowbd_fwd_txfm2d_4x8_sse2),
    Some(av1_lowbd_fwd_txfm2d_8x4_sse2),
    Some(av1_lowbd_fwd_txfm2d_8x16_sse2),
    Some(av1_lowbd_fwd_txfm2d_16x8_sse2),
    Some(av1_lowbd_fwd_txfm2d_16x32_sse2),
    Some(av1_lowbd_fwd_txfm2d_32x16_sse2),
    Some(lowbd_fwd_txfm2d_32x64_sse4_1),
    Some(lowbd_fwd_txfm2d_64x32_sse4_1),
    Some(av1_lowbd_fwd_txfm2d_4x16_sse2),
    Some(av1_lowbd_fwd_txfm2d_16x4_sse2),
    Some(av1_lowbd_fwd_txfm2d_8x32_sse2),
    Some(av1_lowbd_fwd_txfm2d_32x8_sse2),
    Some(av1_lowbd_fwd_txfm2d_16x64_sse2),
    Some(av1_lowbd_fwd_txfm2d_64x16_sse2),
];

// 4x4 transform
// 8x8 transform
// 16x16 transform
// 32x32 transform
// 64x64 transform
// 4x8 transform
// 8x4 transform
// 8x16 transform
// 16x8 transform
// 16x32 transform
// 32x16 transform
// 32x64 transform
// 64x32 transform
// 4x16 transform
// 16x4 transform
// 8x32 transform
// 32x8 transform
// 16x64 transform
// 64x16 transform
#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_lowbd_fwd_txfm_sse4_1_body(
    diff_stride: i32,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> i32,
    _op2: impl Fn(i32),
    _op3: impl Fn(isize) -> u8,
    _op4: impl Fn(isize) -> i32,
    _op5: impl Fn(FwdTxfm2dFunc, i32, u8, i32),
) {
    let mut fwd_txfm2d_func: FwdTxfm2dFunc = fwd_txfm2d_func_ls[_op0(0_isize) as usize];
    if _op1(0_isize) != 0 && (_op0(0_isize) as i32) == TX_4X4 {
        _op2(diff_stride);
    } else {
        _op5(fwd_txfm2d_func, diff_stride, _op3(0_isize), _op4(0_isize));
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_lowbd_fwd_txfm_sse4_1(
    src_diff: *const i16,
    coeff: *mut i32,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`src_diff`, `coeff`, `txfm_param`) are valid for the region and alignment accessed by `av1_lowbd_fwd_txfm_sse4_1`.
    av1_lowbd_fwd_txfm_sse4_1_body(
        diff_stride,
        |o| unsafe { (*txfm_param.offset(o)).tx_size },
        |o| unsafe { (*txfm_param.offset(o)).lossless },
        |a2| unsafe { av1_lowbd_fwd_txfm_c(src_diff, coeff, a2, txfm_param) },
        |o| unsafe { (*txfm_param.offset(o)).tx_type },
        |o| unsafe { (*txfm_param.offset(o)).bd },
        |f, a2, a3, a4| unsafe { f.unwrap()(src_diff, coeff, a2, a3, a4) },
    );
}
