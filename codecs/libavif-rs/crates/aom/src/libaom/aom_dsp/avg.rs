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

// Ported from upstream/aom/aom_dsp/avg.c.

use core::mem::MaybeUninit;

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::platform::c_assert;
use crate::types::*;

#[inline]
fn minmax_row<T: Copy + Into<i32>>(s: &[T], d: &[T], min: &mut i32, max: &mut i32) {
    for (&sv, &dv) in s.iter().zip(d) {
        let si: i32 = sv.into();
        let di: i32 = dv.into();
        let diff = (si - di).abs();
        if diff < *min {
            *min = diff;
        }
        if diff > *max {
            *max = diff;
        }
    }
}

#[inline]
fn sum_row<T: Copy + Into<i32>>(s: &[T]) -> i32 {
    let mut sum: i32 = 0;
    for &v in s {
        let vi: i32 = v.into();
        sum = sum.wrapping_add(vi);
    }
    sum
}

#[inline]
fn quad_block_offset(x16_idx: i32, y16_idx: i32, p: i32, k: i32) -> isize {
    let x8_idx = x16_idx as isize + ((k & 1) << 3) as isize;
    let y8_idx = y16_idx as isize + ((k >> 1) << 3) as isize;
    y8_idx * p as isize + x8_idx
}

#[inline]
fn hadamard_col4(x0: i16, x1: i16, x2: i16, x3: i16) -> [i16; 4] {
    let b0 = ((i32::from(x0) + i32::from(x1)) >> 1) as i16;
    let b1 = ((i32::from(x0) - i32::from(x1)) >> 1) as i16;
    let b2 = ((i32::from(x2) + i32::from(x3)) >> 1) as i16;
    let b3 = ((i32::from(x2) - i32::from(x3)) >> 1) as i16;
    [
        (i32::from(b0) + i32::from(b2)) as i16,
        (i32::from(b1) + i32::from(b3)) as i16,
        (i32::from(b0) - i32::from(b2)) as i16,
        (i32::from(b1) - i32::from(b3)) as i16,
    ]
}

#[inline]
fn hadamard_col8_i16(x: [i16; 8]) -> [i16; 8] {
    let b0 = (i32::from(x[0]) + i32::from(x[1])) as i16;
    let b1 = (i32::from(x[0]) - i32::from(x[1])) as i16;
    let b2 = (i32::from(x[2]) + i32::from(x[3])) as i16;
    let b3 = (i32::from(x[2]) - i32::from(x[3])) as i16;
    let b4 = (i32::from(x[4]) + i32::from(x[5])) as i16;
    let b5 = (i32::from(x[4]) - i32::from(x[5])) as i16;
    let b6 = (i32::from(x[6]) + i32::from(x[7])) as i16;
    let b7 = (i32::from(x[6]) - i32::from(x[7])) as i16;
    let c0 = (i32::from(b0) + i32::from(b2)) as i16;
    let c1 = (i32::from(b1) + i32::from(b3)) as i16;
    let c2 = (i32::from(b0) - i32::from(b2)) as i16;
    let c3 = (i32::from(b1) - i32::from(b3)) as i16;
    let c4 = (i32::from(b4) + i32::from(b6)) as i16;
    let c5 = (i32::from(b5) + i32::from(b7)) as i16;
    let c6 = (i32::from(b4) - i32::from(b6)) as i16;
    let c7 = (i32::from(b5) - i32::from(b7)) as i16;
    [
        (i32::from(c0) + i32::from(c4)) as i16,
        (i32::from(c2) - i32::from(c6)) as i16,
        (i32::from(c0) - i32::from(c4)) as i16,
        (i32::from(c2) + i32::from(c6)) as i16,
        (i32::from(c3) + i32::from(c7)) as i16,
        (i32::from(c3) - i32::from(c7)) as i16,
        (i32::from(c1) - i32::from(c5)) as i16,
        (i32::from(c1) + i32::from(c5)) as i16,
    ]
}

#[inline]
fn hadamard_col8_i32(x: [i16; 8]) -> [i32; 8] {
    let b0 = i32::from(x[0]) + i32::from(x[1]);
    let b1 = i32::from(x[0]) - i32::from(x[1]);
    let b2 = i32::from(x[2]) + i32::from(x[3]);
    let b3 = i32::from(x[2]) - i32::from(x[3]);
    let b4 = i32::from(x[4]) + i32::from(x[5]);
    let b5 = i32::from(x[4]) - i32::from(x[5]);
    let b6 = i32::from(x[6]) + i32::from(x[7]);
    let b7 = i32::from(x[6]) - i32::from(x[7]);
    let c0 = b0 + b2;
    let c1 = b1 + b3;
    let c2 = b0 - b2;
    let c3 = b1 - b3;
    let c4 = b4 + b6;
    let c5 = b5 + b7;
    let c6 = b4 - b6;
    let c7 = b5 - b7;
    [
        c0 + c4,
        c2 - c6,
        c0 - c4,
        c2 + c6,
        c3 + c7,
        c3 - c7,
        c1 - c5,
        c1 + c5,
    ]
}

fn hadamard_4x4(input: &[[i16; 4]; 4], coeff: &mut [MaybeUninit<tran_low_t>; 16]) {
    let mut buffer = [[0i16; 4]; 4];
    for idx in 0..4 {
        buffer[idx] = hadamard_col4(input[0][idx], input[1][idx], input[2][idx], input[3][idx]);
    }
    let mut buffer2 = [[0i16; 4]; 4];
    for idx in 0..4 {
        buffer2[idx] = hadamard_col4(
            buffer[0][idx],
            buffer[1][idx],
            buffer[2][idx],
            buffer[3][idx],
        );
    }
    for i in 0..4 {
        for j in 0..4 {
            coeff[i * 4 + j].write(tran_low_t::from(buffer2[j][i]));
        }
    }
}

fn hadamard_8x8_passes(input: &[[i16; 8]; 8]) -> [[i16; 8]; 8] {
    let mut buffer = [[0i16; 8]; 8];
    for idx in 0..8 {
        buffer[idx] = hadamard_col8_i16([
            input[0][idx],
            input[1][idx],
            input[2][idx],
            input[3][idx],
            input[4][idx],
            input[5][idx],
            input[6][idx],
            input[7][idx],
        ]);
    }
    let mut buffer2 = [[0i16; 8]; 8];
    for idx in 0..8 {
        buffer2[idx] = hadamard_col8_i16([
            buffer[0][idx],
            buffer[1][idx],
            buffer[2][idx],
            buffer[3][idx],
            buffer[4][idx],
            buffer[5][idx],
            buffer[6][idx],
            buffer[7][idx],
        ]);
    }
    buffer2
}

fn hadamard_8x8(input: &[[i16; 8]; 8], coeff: &mut [MaybeUninit<tran_low_t>; 64]) {
    let buffer2 = hadamard_8x8_passes(input);
    for i in 0..8 {
        for j in 0..8 {
            coeff[i * 8 + j].write(tran_low_t::from(buffer2[j][i]));
        }
    }
}

fn hadamard_lp_8x8(input: &[[i16; 8]; 8], coeff: &mut [MaybeUninit<i16>; 64]) {
    let buffer2 = hadamard_8x8_passes(input);
    for i in 0..8 {
        for j in 0..8 {
            coeff[i * 8 + j].write(buffer2[j][i]);
        }
    }
}

fn highbd_hadamard_8x8(input: &[[i16; 8]; 8], coeff: &mut [MaybeUninit<tran_low_t>; 64]) {
    let mut buffer = [[0i16; 8]; 8];
    for idx in 0..8 {
        buffer[idx] = hadamard_col8_i16([
            input[0][idx],
            input[1][idx],
            input[2][idx],
            input[3][idx],
            input[4][idx],
            input[5][idx],
            input[6][idx],
            input[7][idx],
        ]);
    }
    for idx in 0..8 {
        let out = hadamard_col8_i32([
            buffer[0][idx],
            buffer[1][idx],
            buffer[2][idx],
            buffer[3][idx],
            buffer[4][idx],
            buffer[5][idx],
            buffer[6][idx],
            buffer[7][idx],
        ]);
        for j in 0..8 {
            coeff[idx * 8 + j].write(out[j]);
        }
    }
}

fn hadamard_16x16_butterfly(coeff: &mut [tran_low_t; 256], swap_mid: bool) {
    for idx in 0..64 {
        let a0 = coeff[idx];
        let a1 = coeff[idx + 64];
        let a2 = coeff[idx + 128];
        let a3 = coeff[idx + 192];
        let b0 = a0.wrapping_add(a1) >> 1;
        let b1 = a0.wrapping_sub(a1) >> 1;
        let b2 = a2.wrapping_add(a3) >> 1;
        let b3 = a2.wrapping_sub(a3) >> 1;
        coeff[idx] = b0.wrapping_add(b2);
        coeff[idx + 64] = b1.wrapping_add(b3);
        coeff[idx + 128] = b0.wrapping_sub(b2);
        coeff[idx + 192] = b1.wrapping_sub(b3);
    }
    if swap_mid {
        for i in 0..16 {
            for j in 0..4 {
                coeff.swap(i * 16 + 4 + j, i * 16 + 8 + j);
            }
        }
    }
}

fn hadamard_lp_16x16_butterfly(coeff: &mut [i16; 256]) {
    for idx in 0..64 {
        let a0 = i32::from(coeff[idx]);
        let a1 = i32::from(coeff[idx + 64]);
        let a2 = i32::from(coeff[idx + 128]);
        let a3 = i32::from(coeff[idx + 192]);
        let b0 = ((a0 + a1) >> 1) as i16;
        let b1 = ((a0 - a1) >> 1) as i16;
        let b2 = ((a2 + a3) >> 1) as i16;
        let b3 = ((a2 - a3) >> 1) as i16;
        coeff[idx] = (i32::from(b0) + i32::from(b2)) as i16;
        coeff[idx + 64] = (i32::from(b1) + i32::from(b3)) as i16;
        coeff[idx + 128] = (i32::from(b0) - i32::from(b2)) as i16;
        coeff[idx + 192] = (i32::from(b1) - i32::from(b3)) as i16;
    }
}

fn hadamard_32x32_butterfly(coeff: &mut [tran_low_t; 1024]) {
    for idx in 0..256 {
        let a0 = coeff[idx];
        let a1 = coeff[idx + 256];
        let a2 = coeff[idx + 512];
        let a3 = coeff[idx + 768];
        let b0 = a0.wrapping_add(a1) >> 2;
        let b1 = a0.wrapping_sub(a1) >> 2;
        let b2 = a2.wrapping_add(a3) >> 2;
        let b3 = a2.wrapping_sub(a3) >> 2;
        coeff[idx] = b0.wrapping_add(b2);
        coeff[idx + 256] = b1.wrapping_add(b3);
        coeff[idx + 512] = b0.wrapping_sub(b2);
        coeff[idx + 768] = b1.wrapping_sub(b3);
    }
}

#[inline]
fn satd_i32(coeff: &[tran_low_t]) -> i32 {
    let mut satd: i32 = 0;
    for &c in coeff {
        satd = satd.wrapping_add(c.wrapping_abs());
    }
    satd
}

#[inline]
fn satd_i16(coeff: &[i16]) -> i32 {
    let mut satd: i32 = 0;
    for &c in coeff {
        satd = satd.wrapping_add(i32::from(c).abs());
    }
    satd
}

#[inline]
fn int_pro_row_accum(hbuf: &mut [i16], row: &[u8]) {
    for (acc, &px) in hbuf.iter_mut().zip(row) {
        *acc = (i32::from(*acc) + i32::from(px)) as i16;
    }
}

#[inline]
fn int_pro_row_shift(hbuf: &mut [i16], norm_factor: i32) {
    for acc in hbuf.iter_mut() {
        *acc = (i32::from(*acc) >> norm_factor) as i16;
    }
}

#[inline]
fn int_pro_col_row(row: &[u8], norm_factor: i32) -> i16 {
    let mut sum: i16 = 0;
    for &px in row {
        sum = (i32::from(sum) + i32::from(px)) as i16;
    }
    (i32::from(sum) >> norm_factor) as i16
}

fn vector_var(ref_s: &[i16], src_s: &[i16], bwl: i32) -> i32 {
    let mut sse: i32 = 0;
    let mut mean: i32 = 0;
    for (&r, &s) in ref_s.iter().zip(src_s) {
        let diff = i32::from(r) - i32::from(s);
        mean = mean.wrapping_add(diff);
        sse = sse.wrapping_add(diff.wrapping_mul(diff));
    }
    let mean_abs = mean.unsigned_abs();
    (sse as u32).wrapping_sub(mean_abs.wrapping_mul(mean_abs) >> (bwl + 2)) as i32
}

// SAFETY: caller guarantees `s` and `d` point to 8 readable rows of 8 `u8`
// samples at strides `p` and `dp`, and `min`/`max` are valid for writes.
pub unsafe extern "C-unwind" fn aom_minmax_8x8_c(
    s: *const u8,
    p: i32,
    d: *const u8,
    dp: i32,
    min: *mut i32,
    max: *mut i32,
) {
    let mut min_v = 255i32;
    let mut max_v = 0i32;
    for i in 0..8isize {
        let sr = core::slice::from_raw_parts(s.offset(i * p as isize), 8);
        let dr = core::slice::from_raw_parts(d.offset(i * dp as isize), 8);
        minmax_row(sr, dr, &mut min_v, &mut max_v);
    }
    min.write(min_v);
    max.write(max_v);
}

// SAFETY: caller guarantees `s` points to 4 readable rows of 4 `u8` samples at
// stride `p`.
pub unsafe extern "C-unwind" fn aom_avg_4x4_c(s: *const u8, p: i32) -> u32 {
    let mut sum = 0i32;
    for i in 0..4isize {
        sum = sum.wrapping_add(sum_row(core::slice::from_raw_parts(
            s.offset(i * p as isize),
            4,
        )));
    }
    ((sum + 8) >> 4) as u32
}

// SAFETY: caller guarantees `s` points to 8 readable rows of 8 `u8` samples at
// stride `p`.
pub unsafe extern "C-unwind" fn aom_avg_8x8_c(s: *const u8, p: i32) -> u32 {
    let mut sum = 0i32;
    for i in 0..8isize {
        sum = sum.wrapping_add(sum_row(core::slice::from_raw_parts(
            s.offset(i * p as isize),
            8,
        )));
    }
    ((sum + 32) >> 6) as u32
}

// SAFETY: caller guarantees `s` covers the 16x16 region at `(x16_idx, y16_idx)`
// with stride `p`, and `avg` points to 4 writable (possibly uninitialized)
// `i32` slots.
pub unsafe extern "C-unwind" fn aom_avg_8x8_quad_c(
    s: *const u8,
    p: i32,
    x16_idx: i32,
    y16_idx: i32,
    avg: *mut i32,
) {
    for k in 0..4i32 {
        let s_tmp = s.offset(quad_block_offset(x16_idx, y16_idx, p, k));
        avg.offset(k as isize).write(aom_avg_8x8_c(s_tmp, p) as i32);
    }
}

// SAFETY: caller guarantees `s8` is a `CONVERT_TO_BYTEPTR`-encoded pointer to
// 8 readable rows of 8 `u16` samples at stride `p`.
pub unsafe extern "C-unwind" fn aom_highbd_avg_8x8_c(s8: *const u8, p: i32) -> u32 {
    let s = CONVERT_TO_SHORTPTR(s8).cast_const();
    let mut sum = 0i32;
    for i in 0..8isize {
        sum = sum.wrapping_add(sum_row(core::slice::from_raw_parts(
            s.offset(i * p as isize),
            8,
        )));
    }
    ((sum + 32) >> 6) as u32
}

// SAFETY: caller guarantees `s8` is a `CONVERT_TO_BYTEPTR`-encoded pointer to
// 4 readable rows of 4 `u16` samples at stride `p`.
pub unsafe extern "C-unwind" fn aom_highbd_avg_4x4_c(s8: *const u8, p: i32) -> u32 {
    let s = CONVERT_TO_SHORTPTR(s8).cast_const();
    let mut sum = 0i32;
    for i in 0..4isize {
        sum = sum.wrapping_add(sum_row(core::slice::from_raw_parts(
            s.offset(i * p as isize),
            4,
        )));
    }
    ((sum + 8) >> 4) as u32
}

// SAFETY: caller guarantees `s8` and `d8` are `CONVERT_TO_BYTEPTR`-encoded
// pointers to 8 readable rows of 8 `u16` samples at strides `p` and `dp`, and
// `min`/`max` are valid for writes.
pub unsafe extern "C-unwind" fn aom_highbd_minmax_8x8_c(
    s8: *const u8,
    p: i32,
    d8: *const u8,
    dp: i32,
    min: *mut i32,
    max: *mut i32,
) {
    let s = CONVERT_TO_SHORTPTR(s8).cast_const();
    let d = CONVERT_TO_SHORTPTR(d8).cast_const();
    let mut min_v = 65535i32;
    let mut max_v = 0i32;
    for i in 0..8isize {
        let sr = core::slice::from_raw_parts(s.offset(i * p as isize), 8);
        let dr = core::slice::from_raw_parts(d.offset(i * dp as isize), 8);
        minmax_row(sr, dr, &mut min_v, &mut max_v);
    }
    min.write(min_v);
    max.write(max_v);
}

// SAFETY: caller guarantees `src_diff` points to 4 readable rows of 4 `i16`
// values at `src_stride`, and `coeff` points to 16 writable (possibly
// uninitialized) `tran_low_t` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_hadamard_4x4_c(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut tran_low_t,
) {
    let mut block = [[0i16; 4]; 4];
    for r in 0..4usize {
        block[r].copy_from_slice(core::slice::from_raw_parts(
            src_diff.offset(r as isize * src_stride),
            4,
        ));
    }
    let out = &mut *(coeff.cast::<[MaybeUninit<tran_low_t>; 16]>());
    hadamard_4x4(&block, out);
}

// SAFETY: caller guarantees `src_diff` points to 8 readable rows of 8 `i16`
// values at `src_stride`, and `coeff` points to 64 writable (possibly
// uninitialized) `tran_low_t` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_hadamard_8x8_c(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut tran_low_t,
) {
    let mut block = [[0i16; 8]; 8];
    for r in 0..8usize {
        block[r].copy_from_slice(core::slice::from_raw_parts(
            src_diff.offset(r as isize * src_stride),
            8,
        ));
    }
    let out = &mut *(coeff.cast::<[MaybeUninit<tran_low_t>; 64]>());
    hadamard_8x8(&block, out);
}

// SAFETY: caller guarantees `src_diff` points to 8 readable rows of 8 `i16`
// values at `src_stride`, and `coeff` points to 64 writable (possibly
// uninitialized) `i16` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_hadamard_lp_8x8_c(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut i16,
) {
    let mut block = [[0i16; 8]; 8];
    for r in 0..8usize {
        block[r].copy_from_slice(core::slice::from_raw_parts(
            src_diff.offset(r as isize * src_stride),
            8,
        ));
    }
    let out = &mut *(coeff.cast::<[MaybeUninit<i16>; 64]>());
    hadamard_lp_8x8(&block, out);
}

// SAFETY: caller guarantees `src_diff` points to 8 readable rows of 16 `i16`
// values at `src_stride`, and `coeff` points to 128 writable (possibly
// uninitialized) `i16` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_hadamard_lp_8x8_dual_c(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut i16,
) {
    for i in 0..2isize {
        aom_hadamard_lp_8x8_c(src_diff.offset(i * 8), src_stride, coeff.offset(i * 64));
    }
}

// SAFETY: caller guarantees `src_diff` points to 16 readable rows of 16 `i16`
// values at `src_stride`, and `coeff` points to 256 writable (possibly
// uninitialized) `tran_low_t` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_hadamard_16x16_c(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut tran_low_t,
) {
    for idx in 0..4isize {
        let src_ptr = src_diff
            .offset((idx >> 1) * 8 * src_stride)
            .offset((idx & 1) * 8);
        aom_hadamard_8x8_c(src_ptr, src_stride, coeff.offset(idx * 64));
    }
    let out = &mut *(coeff.cast::<[tran_low_t; 256]>());
    hadamard_16x16_butterfly(out, true);
}

// SAFETY: caller guarantees `src_diff` points to 16 readable rows of 16 `i16`
// values at `src_stride`, and `coeff` points to 256 writable (possibly
// uninitialized) `i16` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_hadamard_lp_16x16_c(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut i16,
) {
    for idx in 0..4isize {
        let src_ptr = src_diff
            .offset((idx >> 1) * 8 * src_stride)
            .offset((idx & 1) * 8);
        aom_hadamard_lp_8x8_c(src_ptr, src_stride, coeff.offset(idx * 64));
    }
    let out = &mut *(coeff.cast::<[i16; 256]>());
    hadamard_lp_16x16_butterfly(out);
}

// SAFETY: caller guarantees `src_diff` points to 32 readable rows of 32 `i16`
// values at `src_stride`, and `coeff` points to 1024 writable (possibly
// uninitialized) `tran_low_t` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_hadamard_32x32_c(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut tran_low_t,
) {
    for idx in 0..4isize {
        let src_ptr = src_diff
            .offset((idx >> 1) * 16 * src_stride)
            .offset((idx & 1) * 16);
        aom_hadamard_16x16_c(src_ptr, src_stride, coeff.offset(idx * 256));
    }
    let out = &mut *(coeff.cast::<[tran_low_t; 1024]>());
    hadamard_32x32_butterfly(out);
}

// SAFETY: caller guarantees `src_diff` points to 8 readable rows of 8 `i16`
// values at `src_stride`, and `coeff` points to 64 writable (possibly
// uninitialized) `tran_low_t` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_highbd_hadamard_8x8_c(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut tran_low_t,
) {
    let mut block = [[0i16; 8]; 8];
    for r in 0..8usize {
        block[r].copy_from_slice(core::slice::from_raw_parts(
            src_diff.offset(r as isize * src_stride),
            8,
        ));
    }
    let out = &mut *(coeff.cast::<[MaybeUninit<tran_low_t>; 64]>());
    highbd_hadamard_8x8(&block, out);
}

// SAFETY: caller guarantees `src_diff` points to 16 readable rows of 16 `i16`
// values at `src_stride`, and `coeff` points to 256 writable (possibly
// uninitialized) `tran_low_t` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_highbd_hadamard_16x16_c(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut tran_low_t,
) {
    for idx in 0..4isize {
        let src_ptr = src_diff
            .offset((idx >> 1) * 8 * src_stride)
            .offset((idx & 1) * 8);
        aom_highbd_hadamard_8x8_c(src_ptr, src_stride, coeff.offset(idx * 64));
    }
    let out = &mut *(coeff.cast::<[tran_low_t; 256]>());
    hadamard_16x16_butterfly(out, false);
}

// SAFETY: caller guarantees `src_diff` points to 32 readable rows of 32 `i16`
// values at `src_stride`, and `coeff` points to 1024 writable (possibly
// uninitialized) `tran_low_t` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_highbd_hadamard_32x32_c(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut tran_low_t,
) {
    for idx in 0..4isize {
        let src_ptr = src_diff
            .offset((idx >> 1) * 16 * src_stride)
            .offset((idx & 1) * 16);
        aom_highbd_hadamard_16x16_c(src_ptr, src_stride, coeff.offset(idx * 256));
    }
    let out = &mut *(coeff.cast::<[tran_low_t; 1024]>());
    hadamard_32x32_butterfly(out);
}

// SAFETY: caller guarantees that when `length > 0`, `coeff` points to `length`
// readable `tran_low_t` values.
pub unsafe extern "C-unwind" fn aom_satd_c(coeff: *const tran_low_t, length: i32) -> i32 {
    if length <= 0 {
        return 0;
    }
    satd_i32(core::slice::from_raw_parts(coeff, length as usize))
}

// SAFETY: caller guarantees that when `length > 0`, `coeff` points to `length`
// readable `i16` values.
pub unsafe extern "C-unwind" fn aom_satd_lp_c(coeff: *const i16, length: i32) -> i32 {
    if length <= 0 {
        return 0;
    }
    satd_i16(core::slice::from_raw_parts(coeff, length as usize))
}

// SAFETY: caller guarantees `height >= 2`, and when `width > 0`, `hbuf` points
// to `width` writable (possibly uninitialized) `i16` entries and `ref_0` points
// to `height` readable rows of `width` `u8` samples at `ref_stride`, not
// aliasing `hbuf`.
pub unsafe extern "C-unwind" fn aom_int_pro_row_c(
    hbuf: *mut i16,
    ref_0: *const u8,
    ref_stride: i32,
    width: i32,
    height: i32,
    norm_factor: i32,
) {
    c_assert!(
        height >= 2,
        c"height >= 2",
        c"upstream/aom/aom_dsp/avg.c",
        532,
        c"aom_int_pro_row_c"
    );
    if width <= 0 {
        return;
    }
    let w = width as usize;
    let out_uninit = core::slice::from_raw_parts_mut(hbuf.cast::<MaybeUninit<i16>>(), w);
    out_uninit.fill(MaybeUninit::new(0));
    let out = core::slice::from_raw_parts_mut(hbuf, w);
    for i in 0..height as isize {
        let row = core::slice::from_raw_parts(ref_0.offset(i * ref_stride as isize), w);
        int_pro_row_accum(out, row);
    }
    int_pro_row_shift(out, norm_factor);
}

// SAFETY: caller guarantees that when `height > 0`, `vbuf` points to `height`
// writable (possibly uninitialized) `i16` entries and, when `width > 0`,
// `ref_0` points to `height` readable rows of `width` `u8` samples at
// `ref_stride`, not aliasing `vbuf`.
pub unsafe extern "C-unwind" fn aom_int_pro_col_c(
    vbuf: *mut i16,
    ref_0: *const u8,
    ref_stride: i32,
    width: i32,
    height: i32,
    norm_factor: i32,
) {
    if height <= 0 {
        return;
    }
    let w = width.max(0) as usize;
    for ht in 0..height as isize {
        let val = if w == 0 {
            0
        } else {
            let row = core::slice::from_raw_parts(ref_0.offset(ht * ref_stride as isize), w);
            int_pro_col_row(row, norm_factor)
        };
        vbuf.offset(ht).write(val);
    }
}

// SAFETY: caller guarantees `bwl >= 0` and `ref_0` and `src` each point to
// `4 << bwl` readable `i16` values.
pub unsafe extern "C-unwind" fn aom_vector_var_c(
    ref_0: *const i16,
    src: *const i16,
    bwl: i32,
) -> i32 {
    let width = 4usize << (bwl as u32);
    let r = core::slice::from_raw_parts(ref_0, width);
    let s = core::slice::from_raw_parts(src, width);
    vector_var(r, s, bwl)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quad_block_offset_widens_to_isize_without_i32_overflow() {
        assert_eq!(quad_block_offset(4608, 22904, 93760, 0), 2_147_483_648isize);
        assert_eq!(quad_block_offset(4608, 22904, 93760, 1), 2_147_483_656isize);
        assert_eq!(
            quad_block_offset(4608, 22904, 93760, 2),
            2_147_483_648isize + 8 * 93760
        );
        assert_eq!(
            quad_block_offset(4608, 22904, 93760, 3),
            2_147_483_656isize + 8 * 93760
        );
    }
}
