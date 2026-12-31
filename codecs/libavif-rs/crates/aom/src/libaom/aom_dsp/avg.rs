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

use crate::aom_dsp::variance::Plane2D;
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::platform::c_assert;
use crate::types::*;

#[inline]
fn minmax_8x8<T: Copy + Into<i32>>(
    s: Plane2D<'_, T>,
    d: Plane2D<'_, T>,
    init_min: i32,
) -> (i32, i32) {
    let mut min = init_min;
    let mut max = 0i32;
    for i in 0..8 {
        for (&sv, &dv) in s.row(i).iter().zip(d.row(i)) {
            let diff = (sv.into() - dv.into()).abs();
            if diff < min {
                min = diff;
            }
            if diff > max {
                max = diff;
            }
        }
    }
    (min, max)
}

#[inline]
fn avg_block<T: Copy + Into<i32>, const N: usize, const SHIFT: u32>(s: Plane2D<'_, T>) -> u32 {
    let mut sum: i32 = 0;
    for i in 0..N {
        for &v in s.row(i) {
            sum = sum.wrapping_add(v.into());
        }
    }
    ((sum + (1 << (SHIFT - 1))) >> SHIFT) as u32
}

#[inline]
fn avg_8x8_quad(s: Plane2D<'_, u8>, avg: &mut [MaybeUninit<i32>; 4]) {
    for k in 0..4usize {
        let y0 = (k >> 1) * 8;
        let x0 = (k & 1) * 8;
        let mut sum: i32 = 0;
        for i in 0..8 {
            for &v in &s.row(y0 + i)[x0..x0 + 8] {
                sum = sum.wrapping_add(i32::from(v));
            }
        }
        avg[k].write(((sum + 32) >> 6) as i32);
    }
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

#[inline]
fn read_block<const N: usize>(src: Plane2D<'_, i16>, r0: usize, c0: usize) -> [[i16; N]; N] {
    let mut block = [[0i16; N]; N];
    for r in 0..N {
        block[r].copy_from_slice(&src.row(r0 + r)[c0..c0 + N]);
    }
    block
}

fn hadamard_4x4_plane(src: Plane2D<'_, i16>, coeff: &mut [MaybeUninit<tran_low_t>; 16]) {
    let input = read_block::<4>(src, 0, 0);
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

fn hadamard_8x8_into(src: Plane2D<'_, i16>, r0: usize, c0: usize, out: &mut [tran_low_t]) {
    let block = read_block::<8>(src, r0, c0);
    let buffer2 = hadamard_8x8_passes(&block);
    for i in 0..8 {
        for j in 0..8 {
            out[i * 8 + j] = tran_low_t::from(buffer2[j][i]);
        }
    }
}

fn hadamard_8x8_plane(src: Plane2D<'_, i16>, coeff: &mut [MaybeUninit<tran_low_t>; 64]) {
    let block = read_block::<8>(src, 0, 0);
    let buffer2 = hadamard_8x8_passes(&block);
    for i in 0..8 {
        for j in 0..8 {
            coeff[i * 8 + j].write(tran_low_t::from(buffer2[j][i]));
        }
    }
}

fn hadamard_lp_8x8_into(src: Plane2D<'_, i16>, r0: usize, c0: usize, out: &mut [i16]) {
    let block = read_block::<8>(src, r0, c0);
    let buffer2 = hadamard_8x8_passes(&block);
    for i in 0..8 {
        for j in 0..8 {
            out[i * 8 + j] = buffer2[j][i];
        }
    }
}

fn hadamard_lp_8x8_plane(src: Plane2D<'_, i16>, coeff: &mut [MaybeUninit<i16>; 64]) {
    let block = read_block::<8>(src, 0, 0);
    let buffer2 = hadamard_8x8_passes(&block);
    for i in 0..8 {
        for j in 0..8 {
            coeff[i * 8 + j].write(buffer2[j][i]);
        }
    }
}

fn hadamard_lp_8x8_dual_plane(src: Plane2D<'_, i16>, coeff: &mut [MaybeUninit<i16>; 128]) {
    for q in 0..2 {
        let block = read_block::<8>(src, 0, q * 8);
        let buffer2 = hadamard_8x8_passes(&block);
        for i in 0..8 {
            for j in 0..8 {
                coeff[q * 64 + i * 8 + j].write(buffer2[j][i]);
            }
        }
    }
}

fn highbd_hadamard_8x8_into(src: Plane2D<'_, i16>, r0: usize, c0: usize, out: &mut [tran_low_t]) {
    let input = read_block::<8>(src, r0, c0);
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
        let res = hadamard_col8_i32([
            buffer[0][idx],
            buffer[1][idx],
            buffer[2][idx],
            buffer[3][idx],
            buffer[4][idx],
            buffer[5][idx],
            buffer[6][idx],
            buffer[7][idx],
        ]);
        out[idx * 8..idx * 8 + 8].copy_from_slice(&res);
    }
}

fn highbd_hadamard_8x8_plane(src: Plane2D<'_, i16>, coeff: &mut [MaybeUninit<tran_low_t>; 64]) {
    let mut tmp = [0 as tran_low_t; 64];
    highbd_hadamard_8x8_into(src, 0, 0, &mut tmp);
    for (d, &s) in coeff.iter_mut().zip(&tmp) {
        d.write(s);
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

fn hadamard_16x16_into(
    src: Plane2D<'_, i16>,
    r0: usize,
    c0: usize,
    out: &mut [tran_low_t; 256],
    highbd: bool,
) {
    for idx in 0..4 {
        let r = r0 + (idx >> 1) * 8;
        let c = c0 + (idx & 1) * 8;
        if highbd {
            highbd_hadamard_8x8_into(src, r, c, &mut out[idx * 64..(idx + 1) * 64]);
        } else {
            hadamard_8x8_into(src, r, c, &mut out[idx * 64..(idx + 1) * 64]);
        }
    }
    hadamard_16x16_butterfly(out, !highbd);
}

fn hadamard_16x16_plane(
    src: Plane2D<'_, i16>,
    coeff: &mut [MaybeUninit<tran_low_t>; 256],
    highbd: bool,
) {
    let mut tmp = [0 as tran_low_t; 256];
    hadamard_16x16_into(src, 0, 0, &mut tmp, highbd);
    for (d, &s) in coeff.iter_mut().zip(&tmp) {
        d.write(s);
    }
}

fn hadamard_lp_16x16_plane(src: Plane2D<'_, i16>, coeff: &mut [MaybeUninit<i16>; 256]) {
    let mut tmp = [0i16; 256];
    for idx in 0..4 {
        hadamard_lp_8x8_into(
            src,
            (idx >> 1) * 8,
            (idx & 1) * 8,
            &mut tmp[idx * 64..(idx + 1) * 64],
        );
    }
    for idx in 0..64 {
        let a0 = i32::from(tmp[idx]);
        let a1 = i32::from(tmp[idx + 64]);
        let a2 = i32::from(tmp[idx + 128]);
        let a3 = i32::from(tmp[idx + 192]);
        let b0 = ((a0 + a1) >> 1) as i16;
        let b1 = ((a0 - a1) >> 1) as i16;
        let b2 = ((a2 + a3) >> 1) as i16;
        let b3 = ((a2 - a3) >> 1) as i16;
        tmp[idx] = (i32::from(b0) + i32::from(b2)) as i16;
        tmp[idx + 64] = (i32::from(b1) + i32::from(b3)) as i16;
        tmp[idx + 128] = (i32::from(b0) - i32::from(b2)) as i16;
        tmp[idx + 192] = (i32::from(b1) - i32::from(b3)) as i16;
    }
    for (d, &s) in coeff.iter_mut().zip(&tmp) {
        d.write(s);
    }
}

fn hadamard_32x32_plane(
    src: Plane2D<'_, i16>,
    coeff: &mut [MaybeUninit<tran_low_t>; 1024],
    highbd: bool,
) {
    let mut tmp = [0 as tran_low_t; 1024];
    for idx in 0..4 {
        let sub: &mut [tran_low_t; 256] =
            (&mut tmp[idx * 256..(idx + 1) * 256]).try_into().unwrap();
        hadamard_16x16_into(src, (idx >> 1) * 16, (idx & 1) * 16, sub, highbd);
    }
    for idx in 0..256 {
        let a0 = tmp[idx];
        let a1 = tmp[idx + 256];
        let a2 = tmp[idx + 512];
        let a3 = tmp[idx + 768];
        let b0 = a0.wrapping_add(a1) >> 2;
        let b1 = a0.wrapping_sub(a1) >> 2;
        let b2 = a2.wrapping_add(a3) >> 2;
        let b3 = a2.wrapping_sub(a3) >> 2;
        tmp[idx] = b0.wrapping_add(b2);
        tmp[idx + 256] = b1.wrapping_add(b3);
        tmp[idx + 512] = b0.wrapping_sub(b2);
        tmp[idx + 768] = b1.wrapping_sub(b3);
    }
    for (d, &s) in coeff.iter_mut().zip(&tmp) {
        d.write(s);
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
fn int_pro_row_plane(
    hbuf: &mut [MaybeUninit<i16>],
    src: Plane2D<'_, u8>,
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
    if hbuf.is_empty() {
        return;
    }
    let mut stack_acc = [0i16; 128];
    let mut heap_acc = Vec::new();
    let acc: &mut [i16] = if hbuf.len() <= stack_acc.len() {
        &mut stack_acc[..hbuf.len()]
    } else {
        heap_acc.resize(hbuf.len(), 0);
        &mut heap_acc
    };
    for i in 0..src.height() {
        for (a, &px) in acc.iter_mut().zip(src.row(i)) {
            *a = (i32::from(*a) + i32::from(px)) as i16;
        }
    }
    for (dst, &a) in hbuf.iter_mut().zip(acc.iter()) {
        dst.write((i32::from(a) >> norm_factor) as i16);
    }
}

#[inline]
fn int_pro_col_plane(vbuf: &mut [MaybeUninit<i16>], src: Plane2D<'_, u8>, norm_factor: i32) {
    for (ht, dst) in vbuf.iter_mut().enumerate() {
        let mut sum: i16 = 0;
        for &px in src.row(ht) {
            sum = (i32::from(sum) + i32::from(px)) as i16;
        }
        dst.write((i32::from(sum) >> norm_factor) as i16);
    }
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

use core::slice::{from_raw_parts as sl, from_raw_parts_mut as slm};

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
    let sp = Plane2D::from_raw(s, p as isize, 8, 8);
    let dp = Plane2D::from_raw(d, dp as isize, 8, 8);
    let (mn, mx) = minmax_8x8(sp, dp, 255);
    min.write(mn);
    max.write(mx);
}

// SAFETY: caller guarantees `s` points to 4 readable rows of 4 `u8` samples at
// stride `p`.
pub unsafe extern "C-unwind" fn aom_avg_4x4_c(s: *const u8, p: i32) -> u32 {
    avg_block::<u8, 4, 4>(Plane2D::from_raw(s, p as isize, 4, 4))
}

// SAFETY: caller guarantees `s` points to 8 readable rows of 8 `u8` samples at
// stride `p`.
pub unsafe extern "C-unwind" fn aom_avg_8x8_c(s: *const u8, p: i32) -> u32 {
    avg_block::<u8, 8, 6>(Plane2D::from_raw(s, p as isize, 8, 8))
}

// SAFETY: caller guarantees `s` covers the 16x16 region at `(x16_idx, y16_idx)`
// with stride `p`, and `avg` points to 4 writable (possibly uninitialized)
// `i32` slots.
pub unsafe extern "C-unwind" fn aom_avg_8x8_quad_c(
    s: *const u8,
    p: i32,
    x16: i32,
    y16: i32,
    avg: *mut i32,
) {
    let pl = Plane2D::from_raw(
        s.offset(quad_block_offset(x16, y16, p, 0)),
        p as isize,
        16,
        16,
    );
    avg_8x8_quad(pl, &mut *avg.cast());
}

// SAFETY: caller guarantees `s8` is a `CONVERT_TO_BYTEPTR`-encoded pointer to
// 8 readable rows of 8 `u16` samples at stride `p`.
pub unsafe extern "C-unwind" fn aom_highbd_avg_8x8_c(s8: *const u8, p: i32) -> u32 {
    avg_block::<u16, 8, 6>(Plane2D::from_raw(CONVERT_TO_SHORTPTR(s8), p as isize, 8, 8))
}

// SAFETY: caller guarantees `s8` is a `CONVERT_TO_BYTEPTR`-encoded pointer to
// 4 readable rows of 4 `u16` samples at stride `p`.
pub unsafe extern "C-unwind" fn aom_highbd_avg_4x4_c(s8: *const u8, p: i32) -> u32 {
    avg_block::<u16, 4, 4>(Plane2D::from_raw(CONVERT_TO_SHORTPTR(s8), p as isize, 4, 4))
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
    let sp = Plane2D::from_raw(CONVERT_TO_SHORTPTR(s8), p as isize, 8, 8);
    let dp = Plane2D::from_raw(CONVERT_TO_SHORTPTR(d8), dp as isize, 8, 8);
    let (mn, mx) = minmax_8x8(sp, dp, 65535);
    min.write(mn);
    max.write(mx);
}

// SAFETY: caller guarantees `src_diff` points to 4 readable rows of 4 `i16`
// values at `src_stride`, and `coeff` points to 16 writable (possibly
// uninitialized) `tran_low_t` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_hadamard_4x4_c(s: *const i16, ss: isize, c: *mut tran_low_t) {
    hadamard_4x4_plane(Plane2D::from_raw(s, ss, 4, 4), &mut *c.cast());
}

// SAFETY: caller guarantees `src_diff` points to 8 readable rows of 8 `i16`
// values at `src_stride`, and `coeff` points to 64 writable (possibly
// uninitialized) `tran_low_t` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_hadamard_8x8_c(s: *const i16, ss: isize, c: *mut tran_low_t) {
    hadamard_8x8_plane(Plane2D::from_raw(s, ss, 8, 8), &mut *c.cast());
}

// SAFETY: caller guarantees `src_diff` points to 8 readable rows of 8 `i16`
// values at `src_stride`, and `coeff` points to 64 writable (possibly
// uninitialized) `i16` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_hadamard_lp_8x8_c(s: *const i16, ss: isize, c: *mut i16) {
    hadamard_lp_8x8_plane(Plane2D::from_raw(s, ss, 8, 8), &mut *c.cast());
}

// SAFETY: caller guarantees `src_diff` points to 8 readable rows of 16 `i16`
// values at `src_stride`, and `coeff` points to 128 writable (possibly
// uninitialized) `i16` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_hadamard_lp_8x8_dual_c(s: *const i16, ss: isize, c: *mut i16) {
    hadamard_lp_8x8_dual_plane(Plane2D::from_raw(s, ss, 16, 8), &mut *c.cast());
}

// SAFETY: caller guarantees `src_diff` points to 16 readable rows of 16 `i16`
// values at `src_stride`, and `coeff` points to 256 writable (possibly
// uninitialized) `tran_low_t` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_hadamard_16x16_c(s: *const i16, ss: isize, c: *mut tran_low_t) {
    hadamard_16x16_plane(Plane2D::from_raw(s, ss, 16, 16), &mut *c.cast(), false);
}

// SAFETY: caller guarantees `src_diff` points to 16 readable rows of 16 `i16`
// values at `src_stride`, and `coeff` points to 256 writable (possibly
// uninitialized) `i16` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_hadamard_lp_16x16_c(s: *const i16, ss: isize, c: *mut i16) {
    hadamard_lp_16x16_plane(Plane2D::from_raw(s, ss, 16, 16), &mut *c.cast());
}

// SAFETY: caller guarantees `src_diff` points to 32 readable rows of 32 `i16`
// values at `src_stride`, and `coeff` points to 1024 writable (possibly
// uninitialized) `tran_low_t` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_hadamard_32x32_c(s: *const i16, ss: isize, c: *mut tran_low_t) {
    hadamard_32x32_plane(Plane2D::from_raw(s, ss, 32, 32), &mut *c.cast(), false);
}

// SAFETY: caller guarantees `src_diff` points to 8 readable rows of 8 `i16`
// values at `src_stride`, and `coeff` points to 64 writable (possibly
// uninitialized) `tran_low_t` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_highbd_hadamard_8x8_c(
    s: *const i16,
    ss: isize,
    c: *mut tran_low_t,
) {
    highbd_hadamard_8x8_plane(Plane2D::from_raw(s, ss, 8, 8), &mut *c.cast());
}

// SAFETY: caller guarantees `src_diff` points to 16 readable rows of 16 `i16`
// values at `src_stride`, and `coeff` points to 256 writable (possibly
// uninitialized) `tran_low_t` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_highbd_hadamard_16x16_c(
    s: *const i16,
    ss: isize,
    c: *mut tran_low_t,
) {
    hadamard_16x16_plane(Plane2D::from_raw(s, ss, 16, 16), &mut *c.cast(), true);
}

// SAFETY: caller guarantees `src_diff` points to 32 readable rows of 32 `i16`
// values at `src_stride`, and `coeff` points to 1024 writable (possibly
// uninitialized) `tran_low_t` values not aliasing `src_diff`.
pub unsafe extern "C-unwind" fn aom_highbd_hadamard_32x32_c(
    s: *const i16,
    ss: isize,
    c: *mut tran_low_t,
) {
    hadamard_32x32_plane(Plane2D::from_raw(s, ss, 32, 32), &mut *c.cast(), true);
}

// SAFETY: caller guarantees that when `length > 0`, `coeff` points to `length`
// readable `tran_low_t` values.
pub unsafe extern "C-unwind" fn aom_satd_c(c: *const tran_low_t, n: i32) -> i32 {
    (n > 0).then(|| satd_i32(sl(c, n as usize))).unwrap_or(0)
}

// SAFETY: caller guarantees that when `length > 0`, `coeff` points to `length`
// readable `i16` values.
pub unsafe extern "C-unwind" fn aom_satd_lp_c(c: *const i16, n: i32) -> i32 {
    (n > 0).then(|| satd_i16(sl(c, n as usize))).unwrap_or(0)
}

// SAFETY: caller guarantees `height >= 2`, and when `width > 0`, `hbuf` points
// to `width` writable (possibly uninitialized) `i16` entries and `ref_0` points
// to `height` readable rows of `width` `u8` samples at `ref_stride`, not
// aliasing `hbuf`.
pub unsafe extern "C-unwind" fn aom_int_pro_row_c(
    hbuf: *mut i16,
    r: *const u8,
    rs: i32,
    w: i32,
    h: i32,
    nf: i32,
) {
    let (wu, hu) = (w.max(0) as usize, h.max(0) as usize);
    let out = (wu > 0).then(|| slm(hbuf.cast(), wu)).unwrap_or(&mut []);
    int_pro_row_plane(out, Plane2D::from_raw(r, rs as isize, wu, hu), h, nf);
}

// SAFETY: caller guarantees that when `height > 0`, `vbuf` points to `height`
// writable (possibly uninitialized) `i16` entries and, when `width > 0`,
// `ref_0` points to `height` readable rows of `width` `u8` samples at
// `ref_stride`, not aliasing `vbuf`.
pub unsafe extern "C-unwind" fn aom_int_pro_col_c(
    vbuf: *mut i16,
    r: *const u8,
    rs: i32,
    w: i32,
    h: i32,
    nf: i32,
) {
    let (wu, hu) = (w.max(0) as usize, h.max(0) as usize);
    let out = (hu > 0).then(|| slm(vbuf.cast(), hu)).unwrap_or(&mut []);
    int_pro_col_plane(out, Plane2D::from_raw(r, rs as isize, wu, hu), nf);
}

// SAFETY: caller guarantees `bwl >= 0` and `ref_0` and `src` each point to
// `4 << bwl` readable `i16` values.
pub unsafe extern "C-unwind" fn aom_vector_var_c(r: *const i16, s: *const i16, bwl: i32) -> i32 {
    let w = 4usize << (bwl as u32);
    vector_var(sl(r, w), sl(s, w), bwl)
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
