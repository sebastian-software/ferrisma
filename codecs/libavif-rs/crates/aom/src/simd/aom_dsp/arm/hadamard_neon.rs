/*
 * Copyright (c) 2019, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/aom_dsp/arm/hadamard_neon.c (ADR 0056).
// Function names, helper structure and intrinsic sequences follow the
// original.
#![allow(unused_mut, clippy::all)]

use crate::types::tran_low_t;
use core::arch::aarch64::*;

use crate::simd::aom_dsp__arm__mem_neon::{
    expect_dims, load_s16x4, load_s16x8, row_arr, row_arr_at, st_s16_to_tran_low_uninit,
    store_s16q_to_tran_low_uninit, store_s16x8, store_s32x4, Plane2D,
};
use core::mem::MaybeUninit;

#[inline]
#[target_feature(enable = "neon")]
fn transpose_s16_4x4_inplace(a: &mut [int16x4_t; 4]) {
    let b0 = vtrn_s16(a[0], a[1]);
    let b1 = vtrn_s16(a[2], a[3]);
    let c0 = vtrn_s32(vreinterpret_s32_s16(b0.0), vreinterpret_s32_s16(b1.0));
    let c1 = vtrn_s32(vreinterpret_s32_s16(b0.1), vreinterpret_s32_s16(b1.1));
    a[0] = vreinterpret_s16_s32(c0.0);
    a[1] = vreinterpret_s16_s32(c1.0);
    a[2] = vreinterpret_s16_s32(c0.1);
    a[3] = vreinterpret_s16_s32(c1.1);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn transpose_s16_8x8_inplace(a: &mut [int16x8_t; 8]) {
    let b0 = vtrnq_s16(a[0], a[1]);
    let b1 = vtrnq_s16(a[2], a[3]);
    let b2 = vtrnq_s16(a[4], a[5]);
    let b3 = vtrnq_s16(a[6], a[7]);

    let c0 = vtrnq_s32(vreinterpretq_s32_s16(b0.0), vreinterpretq_s32_s16(b1.0));
    let c1 = vtrnq_s32(vreinterpretq_s32_s16(b0.1), vreinterpretq_s32_s16(b1.1));
    let c2 = vtrnq_s32(vreinterpretq_s32_s16(b2.0), vreinterpretq_s32_s16(b3.0));
    let c3 = vtrnq_s32(vreinterpretq_s32_s16(b2.1), vreinterpretq_s32_s16(b3.1));

    a[0] = vreinterpretq_s16_s64(vtrn1q_s64(
        vreinterpretq_s64_s32(c0.0),
        vreinterpretq_s64_s32(c2.0),
    ));
    a[1] = vreinterpretq_s16_s64(vtrn1q_s64(
        vreinterpretq_s64_s32(c1.0),
        vreinterpretq_s64_s32(c3.0),
    ));
    a[2] = vreinterpretq_s16_s64(vtrn1q_s64(
        vreinterpretq_s64_s32(c0.1),
        vreinterpretq_s64_s32(c2.1),
    ));
    a[3] = vreinterpretq_s16_s64(vtrn1q_s64(
        vreinterpretq_s64_s32(c1.1),
        vreinterpretq_s64_s32(c3.1),
    ));
    a[4] = vreinterpretq_s16_s64(vtrn2q_s64(
        vreinterpretq_s64_s32(c0.0),
        vreinterpretq_s64_s32(c2.0),
    ));
    a[5] = vreinterpretq_s16_s64(vtrn2q_s64(
        vreinterpretq_s64_s32(c1.0),
        vreinterpretq_s64_s32(c3.0),
    ));
    a[6] = vreinterpretq_s16_s64(vtrn2q_s64(
        vreinterpretq_s64_s32(c0.1),
        vreinterpretq_s64_s32(c2.1),
    ));
    a[7] = vreinterpretq_s16_s64(vtrn2q_s64(
        vreinterpretq_s64_s32(c1.1),
        vreinterpretq_s64_s32(c3.1),
    ));
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_4x4_one_pass(a: &mut [int16x4_t; 4]) {
    let b0: int16x4_t = vhadd_s16(a[0], a[1]);
    let b1: int16x4_t = vhsub_s16(a[0], a[1]);
    let b2: int16x4_t = vhadd_s16(a[2], a[3]);
    let b3: int16x4_t = vhsub_s16(a[2], a[3]);

    a[0] = vadd_s16(b0, b2);
    a[1] = vadd_s16(b1, b3);
    a[2] = vsub_s16(b0, b2);
    a[3] = vsub_s16(b1, b3);
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_4x4_core(mut a: [int16x4_t; 4]) -> [int16x4_t; 4] {
    hadamard_4x4_one_pass(&mut a);
    transpose_s16_4x4_inplace(&mut a);
    hadamard_4x4_one_pass(&mut a);
    a
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_4x4_plane(src: Plane2D<'_, i16>, coeff: &mut [MaybeUninit<tran_low_t>; 16]) {
    expect_dims(&src, 4, 4);
    let a = hadamard_4x4_core(core::array::from_fn(|r| load_s16x4(row_arr(&src, r))));
    for (d, &v) in coeff.as_chunks_mut::<4>().0.iter_mut().zip(a.iter()) {
        st_s16_to_tran_low_uninit(d, v);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard8x8_one_pass(a: &mut [int16x8_t; 8]) {
    let b0: int16x8_t = vaddq_s16(a[0], a[1]);
    let b1: int16x8_t = vsubq_s16(a[0], a[1]);
    let b2: int16x8_t = vaddq_s16(a[2], a[3]);
    let b3: int16x8_t = vsubq_s16(a[2], a[3]);
    let b4: int16x8_t = vaddq_s16(a[4], a[5]);
    let b5: int16x8_t = vsubq_s16(a[4], a[5]);
    let b6: int16x8_t = vaddq_s16(a[6], a[7]);
    let b7: int16x8_t = vsubq_s16(a[6], a[7]);

    let c0: int16x8_t = vaddq_s16(b0, b2);
    let c1: int16x8_t = vaddq_s16(b1, b3);
    let c2: int16x8_t = vsubq_s16(b0, b2);
    let c3: int16x8_t = vsubq_s16(b1, b3);
    let c4: int16x8_t = vaddq_s16(b4, b6);
    let c5: int16x8_t = vaddq_s16(b5, b7);
    let c6: int16x8_t = vsubq_s16(b4, b6);
    let c7: int16x8_t = vsubq_s16(b5, b7);

    a[0] = vaddq_s16(c0, c4);
    a[1] = vsubq_s16(c2, c6);
    a[2] = vsubq_s16(c0, c4);
    a[3] = vaddq_s16(c2, c6);
    a[4] = vaddq_s16(c3, c7);
    a[5] = vsubq_s16(c3, c7);
    a[6] = vsubq_s16(c1, c5);
    a[7] = vaddq_s16(c1, c5);
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_8x8_core(mut a: [int16x8_t; 8]) -> [int16x8_t; 8] {
    hadamard8x8_one_pass(&mut a);
    transpose_s16_8x8_inplace(&mut a);
    hadamard8x8_one_pass(&mut a);
    // Skip the second transpose because it is not required.
    a
}

/// Loads the 8x8 block of `src` at `(row, col)`.
#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_s16_8x8(src: &Plane2D<'_, i16>, row: usize, col: usize) -> [int16x8_t; 8] {
    core::array::from_fn(|r| load_s16x8(row_arr_at(src, row + r, col)))
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_8x8_plane(src: Plane2D<'_, i16>, coeff: &mut [MaybeUninit<tran_low_t>; 64]) {
    expect_dims(&src, 8, 8);
    let a = hadamard_8x8_core(load_s16_8x8(&src, 0, 0));
    for (d, &v) in coeff.as_chunks_mut::<8>().0.iter_mut().zip(a.iter()) {
        store_s16q_to_tran_low_uninit(d, v);
    }
}

/// 8x8 transform widened to the 32-bit coefficient type.
#[inline]
#[target_feature(enable = "neon")]
fn hadamard_8x8_widened(src: &Plane2D<'_, i16>, row: usize, col: usize) -> [int32x4_t; 16] {
    let a = hadamard_8x8_core(load_s16_8x8(src, row, col));
    core::array::from_fn(|i| {
        let v = a[i / 2];
        vmovl_s16(if i % 2 == 0 { vget_low_s16(v) } else { vget_high_s16(v) })
    })
}

#[inline]
#[target_feature(enable = "neon")]
fn store_hadamard_lp_8x8(a: [int16x8_t; 8], coeff: &mut [MaybeUninit<i16>]) {
    for (d, &v) in coeff.as_chunks_mut::<8>().0.iter_mut().zip(a.iter()) {
        store_s16x8(d, v);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_lp_8x8_plane(src: Plane2D<'_, i16>, coeff: &mut [MaybeUninit<i16>; 64]) {
    expect_dims(&src, 8, 8);
    store_hadamard_lp_8x8(hadamard_8x8_core(load_s16_8x8(&src, 0, 0)), coeff);
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_lp_8x8_dual_plane(src: Plane2D<'_, i16>, coeff: &mut [MaybeUninit<i16>; 128]) {
    expect_dims(&src, 16, 8);
    let (lo, hi) = coeff.split_at_mut(64);
    store_hadamard_lp_8x8(hadamard_8x8_core(load_s16_8x8(&src, 0, 0)), lo);
    store_hadamard_lp_8x8(hadamard_8x8_core(load_s16_8x8(&src, 0, 8)), hi);
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_lp_16x16_plane(src: Plane2D<'_, i16>, coeff: &mut [MaybeUninit<i16>; 256]) {
    expect_dims(&src, 16, 16);
    let q = [
        hadamard_8x8_core(load_s16_8x8(&src, 0, 0)),
        hadamard_8x8_core(load_s16_8x8(&src, 0, 8)),
        hadamard_8x8_core(load_s16_8x8(&src, 8, 0)),
        hadamard_8x8_core(load_s16_8x8(&src, 8, 8)),
    ];
    let out = coeff.as_chunks_mut::<8>().0;
    for i in 0..8 {
        let b0 = vhaddq_s16(q[0][i], q[1][i]);
        let b1 = vhsubq_s16(q[0][i], q[1][i]);
        let b2 = vhaddq_s16(q[2][i], q[3][i]);
        let b3 = vhsubq_s16(q[2][i], q[3][i]);
        store_s16x8(&mut out[i], vaddq_s16(b0, b2));
        store_s16x8(&mut out[i + 8], vaddq_s16(b1, b3));
        store_s16x8(&mut out[i + 16], vsubq_s16(b0, b2));
        store_s16x8(&mut out[i + 24], vsubq_s16(b1, b3));
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_16x16_combine_step(
    a0: int32x4_t,
    a1: int32x4_t,
    a2: int32x4_t,
    a3: int32x4_t,
) -> [int32x4_t; 4] {
    let b0: int32x4_t = vhaddq_s32(a0, a1);
    let b1: int32x4_t = vhsubq_s32(a0, a1);
    let b2: int32x4_t = vhaddq_s32(a2, a3);
    let b3: int32x4_t = vhsubq_s32(a2, a3);
    [
        vaddq_s32(b0, b2),
        vaddq_s32(b1, b3),
        vsubq_s32(b0, b2),
        vsubq_s32(b1, b3),
    ]
}

/// 16x16 transform of the block at `(row, col)`; `store(i, v)` receives the
/// coefficient vector `i`, which covers coefficients `4 * i..4 * i + 4`.
#[inline]
#[target_feature(enable = "neon")]
fn hadamard_16x16_core(
    src: &Plane2D<'_, i16>,
    row: usize,
    col: usize,
    mut store: impl FnMut(usize, int32x4_t),
) {
    let q = [
        hadamard_8x8_widened(src, row, col),
        hadamard_8x8_widened(src, row, col + 8),
        hadamard_8x8_widened(src, row + 8, col),
        hadamard_8x8_widened(src, row + 8, col + 8),
    ];
    // Each iteration of the loop operates on entire rows (16 samples each)
    // because we need to swap the second and third quarters of every row in the
    // output to match AVX2 output (i.e., aom_hadamard_16x16_avx2). See the for
    // loop at the end of aom_hadamard_16x16_c.
    for i in 0..4 {
        let k = 4 * i;
        let [q0, q1, q2, q3] = &q;
        let c0 = hadamard_16x16_combine_step(q0[k], q1[k], q2[k], q3[k]);
        let c1 = hadamard_16x16_combine_step(q0[k + 1], q1[k + 1], q2[k + 1], q3[k + 1]);
        let c2 = hadamard_16x16_combine_step(q0[k + 2], q1[k + 2], q2[k + 2], q3[k + 2]);
        let c3 = hadamard_16x16_combine_step(q0[k + 3], q1[k + 3], q2[k + 3], q3[k + 3]);
        for n in 0..4 {
            store(16 * n + k, c0[n]);
            store(16 * n + k + 1, c2[n]);
            store(16 * n + k + 2, c1[n]);
            store(16 * n + k + 3, c3[n]);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_16x16_plane(src: Plane2D<'_, i16>, coeff: &mut [MaybeUninit<tran_low_t>; 256]) {
    expect_dims(&src, 16, 16);
    let out = coeff.as_chunks_mut::<4>().0;
    hadamard_16x16_core(&src, 0, 0, |i, v| store_s32x4(&mut out[i], v));
}

/// Combines the four 16x16 quadrants of a 32x32 transform.
#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn hadamard_32x32_combine(
    q: &[[int32x4_t; 64]; 4],
    coeff: &mut [MaybeUninit<tran_low_t>; 1024],
) {
    let out = coeff.as_chunks_mut::<4>().0;
    for i in 0..64 {
        let (a0, a1, a2, a3) = (q[0][i], q[1][i], q[2][i], q[3][i]);

        let b0: int32x4_t = vshrq_n_s32::<2>(vaddq_s32(a0, a1));
        let b1: int32x4_t = vshrq_n_s32::<2>(vsubq_s32(a0, a1));
        let b2: int32x4_t = vshrq_n_s32::<2>(vaddq_s32(a2, a3));
        let b3: int32x4_t = vshrq_n_s32::<2>(vsubq_s32(a2, a3));

        store_s32x4(&mut out[i], vaddq_s32(b0, b2));
        store_s32x4(&mut out[i + 64], vaddq_s32(b1, b3));
        store_s32x4(&mut out[i + 128], vsubq_s32(b0, b2));
        store_s32x4(&mut out[i + 192], vsubq_s32(b1, b3));
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_32x32_plane(src: Plane2D<'_, i16>, coeff: &mut [MaybeUninit<tran_low_t>; 1024]) {
    expect_dims(&src, 32, 32);
    let mut q = [[vdupq_n_s32(0); 64]; 4];
    for (n, quad) in q.iter_mut().enumerate() {
        hadamard_16x16_core(&src, 16 * (n / 2), 16 * (n % 2), |i, v| quad[i] = v);
    }
    hadamard_32x32_combine(&q, coeff);
}

#[inline]
#[target_feature(enable = "neon")]
fn fdct4x4_plane(input: Plane2D<'_, i16>, out: &mut [MaybeUninit<tran_low_t>; 16]) {
    expect_dims(&input, 4, 4);
    let rows = core::array::from_fn(|r| *row_arr(&input, r));
    out.write_copy_of_slice(&crate::fast_paths::fdct4x4_neon(rows));
}

macro_rules! hadamard_entry {
    ($name:ident, $out_ty:ty, $rows:literal, $cols:literal, $out_len:literal, $func:ident) => {
        // SAFETY: caller guarantees `src_diff` points to `$rows` readable rows
        // of `$cols` `i16` elements separated by `src_stride` and `coeff`
        // points to `$out_len` writable (possibly uninitialized) elements.
        pub unsafe extern "C-unwind" fn $name(
            src_diff: *const i16,
            src_stride: isize,
            coeff: *mut $out_ty,
        ) {
            let src = Plane2D::from_raw(src_diff, src_stride, $cols, $rows);
            $func(src, &mut *coeff.cast::<[MaybeUninit<$out_ty>; $out_len]>());
        }
    };
}

hadamard_entry!(aom_hadamard_4x4_neon, tran_low_t, 4, 4, 16, hadamard_4x4_plane);
hadamard_entry!(aom_hadamard_8x8_neon, tran_low_t, 8, 8, 64, hadamard_8x8_plane);
hadamard_entry!(aom_hadamard_lp_8x8_neon, i16, 8, 8, 64, hadamard_lp_8x8_plane);
hadamard_entry!(aom_hadamard_lp_8x8_dual_neon, i16, 8, 16, 128, hadamard_lp_8x8_dual_plane);
hadamard_entry!(aom_hadamard_lp_16x16_neon, i16, 16, 16, 256, hadamard_lp_16x16_plane);
hadamard_entry!(aom_hadamard_16x16_neon, tran_low_t, 16, 16, 256, hadamard_16x16_plane);
hadamard_entry!(aom_hadamard_32x32_neon, tran_low_t, 32, 32, 1024, hadamard_32x32_plane);

// SAFETY: `input` points to 4 rows of 4 `i16` values separated by `stride`
// elements and `final_output` points to 16 writable `tran_low_t` elements,
// matching the C ABI of `aom_fdct4x4` in `aom_dsp_rtcd_defs.pl`.
pub unsafe extern "C-unwind" fn aom_fdct4x4_neon(
    input: *const i16,
    final_output: *mut tran_low_t,
    stride: i32,
) {
    fdct4x4_plane(Plane2D::from_raw(input, stride as isize, 4, 4), &mut *final_output.cast());
}
