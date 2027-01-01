/*
 * Copyright (c) 2023, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/aom_dsp/arm/highbd_hadamard_neon.c
// (ADR 0056). Function names, helper structure and intrinsic sequences follow
// the original.
#![allow(unused_mut, clippy::all)]

use crate::simd::aom_dsp__arm__hadamard_neon::{
    hadamard_32x32_combine, load_s16_8x8, transpose_s16_8x8_inplace,
};
use crate::simd::aom_dsp__arm__mem_neon::{
    expect_dims, store_s32x4, Plane2D,
};
use crate::types::tran_low_t;
use core::arch::aarch64::*;
use core::mem::MaybeUninit;

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_highbd_col8_first_pass(a: &mut [int16x8_t; 8]) {
    let b0: int16x8_t = vaddq_s16(a[0], a[1]);
    let b1: int16x8_t = vsubq_s16(a[0], a[1]);
    let b2: int16x8_t = vaddq_s16(a[2], a[3]);
    let b3: int16x8_t = vsubq_s16(a[2], a[3]);
    let b4: int16x8_t = vaddq_s16(a[4], a[5]);
    let b5: int16x8_t = vsubq_s16(a[4], a[5]);
    let b6: int16x8_t = vaddq_s16(a[6], a[7]);
    let b7: int16x8_t = vsubq_s16(a[6], a[7]);

    let c0: int16x8_t = vaddq_s16(b0, b2);
    let c2: int16x8_t = vsubq_s16(b0, b2);
    let c1: int16x8_t = vaddq_s16(b1, b3);
    let c3: int16x8_t = vsubq_s16(b1, b3);
    let c4: int16x8_t = vaddq_s16(b4, b6);
    let c6: int16x8_t = vsubq_s16(b4, b6);
    let c5: int16x8_t = vaddq_s16(b5, b7);
    let c7: int16x8_t = vsubq_s16(b5, b7);

    a[0] = vaddq_s16(c0, c4);
    a[2] = vsubq_s16(c0, c4);
    a[7] = vaddq_s16(c1, c5);
    a[6] = vsubq_s16(c1, c5);
    a[3] = vaddq_s16(c2, c6);
    a[1] = vsubq_s16(c2, c6);
    a[4] = vaddq_s16(c3, c7);
    a[5] = vsubq_s16(c3, c7);
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_highbd_col4_second_pass(a: [int16x4_t; 8]) -> [int32x4_t; 8] {
    let b0: int32x4_t = vaddl_s16(a[0], a[1]);
    let b1: int32x4_t = vsubl_s16(a[0], a[1]);
    let b2: int32x4_t = vaddl_s16(a[2], a[3]);
    let b3: int32x4_t = vsubl_s16(a[2], a[3]);
    let b4: int32x4_t = vaddl_s16(a[4], a[5]);
    let b5: int32x4_t = vsubl_s16(a[4], a[5]);
    let b6: int32x4_t = vaddl_s16(a[6], a[7]);
    let b7: int32x4_t = vsubl_s16(a[6], a[7]);

    let c0: int32x4_t = vaddq_s32(b0, b2);
    let c2: int32x4_t = vsubq_s32(b0, b2);
    let c1: int32x4_t = vaddq_s32(b1, b3);
    let c3: int32x4_t = vsubq_s32(b1, b3);
    let c4: int32x4_t = vaddq_s32(b4, b6);
    let c6: int32x4_t = vsubq_s32(b4, b6);
    let c5: int32x4_t = vaddq_s32(b5, b7);
    let c7: int32x4_t = vsubq_s32(b5, b7);

    let d0: int32x4_t = vaddq_s32(c0, c4);
    let d2: int32x4_t = vsubq_s32(c0, c4);
    let d7: int32x4_t = vaddq_s32(c1, c5);
    let d6: int32x4_t = vsubq_s32(c1, c5);
    let d3: int32x4_t = vaddq_s32(c2, c6);
    let d1: int32x4_t = vsubq_s32(c2, c6);
    let d4: int32x4_t = vaddq_s32(c3, c7);
    let d5: int32x4_t = vsubq_s32(c3, c7);

    [d0, d1, d2, d3, d4, d5, d6, d7]
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_highbd_8x8_core(src: &Plane2D<'_, i16>, row: usize, col: usize) -> [[int32x4_t; 8]; 2] {
    let mut s = load_s16_8x8(src, row, col);
    // For the first pass we can stay in 16-bit elements (4095*8 = 32760).
    hadamard_highbd_col8_first_pass(&mut s);
    transpose_s16_8x8_inplace(&mut s);

    // For the second pass we need to widen to 32-bit elements, so we're
    // processing 4 columns at a time.
    // Skip the second transpose because it is not required.
    let lo = hadamard_highbd_col4_second_pass(core::array::from_fn(|r| vget_low_s16(s[r])));
    let hi = hadamard_highbd_col4_second_pass(core::array::from_fn(|r| vget_high_s16(s[r])));
    [lo, hi]
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_hadamard_8x8_plane(src: Plane2D<'_, i16>, coeff: &mut [MaybeUninit<tran_low_t>; 64]) {
    expect_dims(&src, 8, 8);
    let out = hadamard_highbd_8x8_core(&src, 0, 0);
    for (d, &v) in coeff.as_chunks_mut::<4>().0.iter_mut().zip(out.as_flattened()) {
        store_s32x4(d, v);
    }
}

/// 16x16 transform of the block at `(row, col)`; `store(i, v)` receives the
/// coefficient vector `i`, which covers coefficients `4 * i..4 * i + 4`.
#[inline]
#[target_feature(enable = "neon")]
fn hadamard_highbd_16x16_core(
    src: &Plane2D<'_, i16>,
    row: usize,
    col: usize,
    mut store: impl FnMut(usize, int32x4_t),
) {
    let q = [
        hadamard_highbd_8x8_core(src, row, col),
        hadamard_highbd_8x8_core(src, row, col + 8),
        hadamard_highbd_8x8_core(src, row + 8, col),
        hadamard_highbd_8x8_core(src, row + 8, col + 8),
    ];
    for i in 0..16 {
        let (half, k) = (i / 8, i % 8);
        let a0 = q[0][half][k];
        let a1 = q[1][half][k];
        let a2 = q[2][half][k];
        let a3 = q[3][half][k];

        let b0: int32x4_t = vhaddq_s32(a0, a1);
        let b1: int32x4_t = vhsubq_s32(a0, a1);
        let b2: int32x4_t = vhaddq_s32(a2, a3);
        let b3: int32x4_t = vhsubq_s32(a2, a3);

        store(i, vaddq_s32(b0, b2));
        store(i + 16, vaddq_s32(b1, b3));
        store(i + 32, vsubq_s32(b0, b2));
        store(i + 48, vsubq_s32(b1, b3));
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_hadamard_16x16_plane(
    src: Plane2D<'_, i16>,
    coeff: &mut [MaybeUninit<tran_low_t>; 256],
) {
    expect_dims(&src, 16, 16);
    let out = coeff.as_chunks_mut::<4>().0;
    hadamard_highbd_16x16_core(&src, 0, 0, |i, v| store_s32x4(&mut out[i], v));
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_hadamard_32x32_plane(
    src: Plane2D<'_, i16>,
    coeff: &mut [MaybeUninit<tran_low_t>; 1024],
) {
    expect_dims(&src, 32, 32);
    let mut q = [[vdupq_n_s32(0); 64]; 4];
    for (n, quad) in q.iter_mut().enumerate() {
        hadamard_highbd_16x16_core(&src, 16 * (n / 2), 16 * (n % 2), |i, v| quad[i] = v);
    }
    hadamard_32x32_combine(&q, coeff);
}

macro_rules! highbd_hadamard_entry {
    ($name:ident, $n:literal, $out_len:literal, $func:ident) => {
        // SAFETY: caller guarantees `src_diff` points to `$n` readable rows of
        // `$n` `i16` elements separated by `src_stride` and `coeff` points to
        // `$out_len` writable (possibly uninitialized) `tran_low_t` elements.
        pub unsafe extern "C-unwind" fn $name(
            src_diff: *const i16,
            src_stride: isize,
            coeff: *mut tran_low_t,
        ) {
            let src = Plane2D::from_raw(src_diff, src_stride, $n, $n);
            $func(src, &mut *coeff.cast::<[MaybeUninit<tran_low_t>; $out_len]>());
        }
    };
}

highbd_hadamard_entry!(aom_highbd_hadamard_8x8_neon, 8, 64, highbd_hadamard_8x8_plane);
highbd_hadamard_entry!(aom_highbd_hadamard_16x16_neon, 16, 256, highbd_hadamard_16x16_plane);
highbd_hadamard_entry!(aom_highbd_hadamard_32x32_neon, 32, 1024, highbd_hadamard_32x32_plane);
