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

use crate::simd::aom_dsp__arm__mem_neon::{store_s16_to_tran_low, store_s16q_to_tran_low};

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

// SAFETY: caller guarantees `src_diff` points to 4 readable rows of 4 `i16`
// elements separated by `src_stride` and `coeff` points to 16 writable
// `tran_low_t` elements.
pub unsafe extern "C-unwind" fn aom_hadamard_4x4_neon(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut tran_low_t,
) {
    let a = hadamard_4x4_core([
        vld1_s16(src_diff),
        vld1_s16(src_diff.offset(src_stride)),
        vld1_s16(src_diff.offset(2 * src_stride)),
        vld1_s16(src_diff.offset(3 * src_stride)),
    ]);
    store_s16_to_tran_low(coeff, a[0]);
    store_s16_to_tran_low(coeff.offset(4), a[1]);
    store_s16_to_tran_low(coeff.offset(8), a[2]);
    store_s16_to_tran_low(coeff.offset(12), a[3]);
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

// SAFETY: caller guarantees `src_diff` points to 8 readable rows of 8 `i16`
// elements separated by `src_stride` and `coeff` points to 64 writable
// `tran_low_t` elements.
pub unsafe extern "C-unwind" fn aom_hadamard_8x8_neon(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut tran_low_t,
) {
    let a = hadamard_8x8_core(core::array::from_fn(|r| {
        vld1q_s16(src_diff.offset(r as isize * src_stride))
    }));
    for r in 0..8 {
        store_s16q_to_tran_low(coeff.offset((r * 8) as isize), a[r]);
    }
}

// SAFETY: caller guarantees `src_diff` points to 8 readable rows of 8 `i16`
// elements separated by `src_stride` and `coeff` points to 64 writable `i16`
// elements.
pub unsafe extern "C-unwind" fn aom_hadamard_lp_8x8_neon(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut i16,
) {
    let a = hadamard_8x8_core(core::array::from_fn(|r| {
        vld1q_s16(src_diff.offset(r as isize * src_stride))
    }));
    for r in 0..8 {
        vst1q_s16(coeff.offset((r * 8) as isize), a[r]);
    }
}

// SAFETY: caller guarantees `src_diff` points to 8 readable rows of 16 `i16`
// elements separated by `src_stride` and `coeff` points to 128 writable `i16`
// elements.
pub unsafe extern "C-unwind" fn aom_hadamard_lp_8x8_dual_neon(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut i16,
) {
    for i in 0..2isize {
        aom_hadamard_lp_8x8_neon(src_diff.offset(i * 8), src_stride, coeff.offset(i * 64));
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_lp_16x16_combine(
    mut load: impl FnMut(isize) -> int16x8_t,
    mut store: impl FnMut(isize, int16x8_t),
) {
    let mut i: isize = 0;
    while i < 64 {
        let a0: int16x8_t = load(i);
        let a1: int16x8_t = load(i + 64);
        let a2: int16x8_t = load(i + 128);
        let a3: int16x8_t = load(i + 192);

        let b0: int16x8_t = vhaddq_s16(a0, a1);
        let b1: int16x8_t = vhsubq_s16(a0, a1);
        let b2: int16x8_t = vhaddq_s16(a2, a3);
        let b3: int16x8_t = vhsubq_s16(a2, a3);

        let c0: int16x8_t = vaddq_s16(b0, b2);
        let c1: int16x8_t = vaddq_s16(b1, b3);
        let c2: int16x8_t = vsubq_s16(b0, b2);
        let c3: int16x8_t = vsubq_s16(b1, b3);

        store(i, c0);
        store(i + 64, c1);
        store(i + 128, c2);
        store(i + 192, c3);

        i += 8;
    }
}

// SAFETY: caller guarantees `src_diff` points to 16 readable rows of 16 `i16`
// elements separated by `src_stride` and `coeff` points to 256 writable `i16`
// elements.
pub unsafe extern "C-unwind" fn aom_hadamard_lp_16x16_neon(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut i16,
) {
    // Rearrange 16x16 to 8x32 and remove stride.
    aom_hadamard_lp_8x8_neon(src_diff, src_stride, coeff);
    aom_hadamard_lp_8x8_neon(src_diff.offset(8), src_stride, coeff.offset(64));
    aom_hadamard_lp_8x8_neon(src_diff.offset(8 * src_stride), src_stride, coeff.offset(128));
    aom_hadamard_lp_8x8_neon(
        src_diff.offset(8 + 8 * src_stride),
        src_stride,
        coeff.offset(192),
    );
    hadamard_lp_16x16_combine(
        |off| vld1q_s16(coeff.offset(off)),
        |off, v| vst1q_s16(coeff.offset(off), v),
    );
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

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_16x16_combine(
    mut load: impl FnMut(isize) -> int32x4_t,
    mut store: impl FnMut(isize, int32x4_t),
) {
    // Each iteration of the loop operates on entire rows (16 samples each)
    // because we need to swap the second and third quarters of every row in the
    // output to match AVX2 output (i.e., aom_hadamard_16x16_avx2). See the for
    // loop at the end of aom_hadamard_16x16_c.
    let mut i: isize = 0;
    while i < 64 {
        let c0 = hadamard_16x16_combine_step(
            load(i + 0),
            load(i + 64),
            load(i + 128),
            load(i + 192),
        );
        let c1 = hadamard_16x16_combine_step(
            load(i + 4),
            load(i + 68),
            load(i + 132),
            load(i + 196),
        );
        let c2 = hadamard_16x16_combine_step(
            load(i + 8),
            load(i + 72),
            load(i + 136),
            load(i + 200),
        );
        let c3 = hadamard_16x16_combine_step(
            load(i + 12),
            load(i + 76),
            load(i + 140),
            load(i + 204),
        );

        for q in 0..4usize {
            let base = i + (q as isize) * 64;
            store(base + 0, c0[q]);
            store(base + 4, c2[q]);
            store(base + 8, c1[q]);
            store(base + 12, c3[q]);
        }

        i += 16;
    }
}

// SAFETY: caller guarantees `src_diff` points to 16 readable rows of 16 `i16`
// elements separated by `src_stride` and `coeff` points to 256 writable
// `tran_low_t` elements.
pub unsafe extern "C-unwind" fn aom_hadamard_16x16_neon(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut tran_low_t,
) {
    // Rearrange 16x16 to 8x32 and remove stride.
    aom_hadamard_8x8_neon(src_diff, src_stride, coeff);
    aom_hadamard_8x8_neon(src_diff.offset(8), src_stride, coeff.offset(64));
    aom_hadamard_8x8_neon(src_diff.offset(8 * src_stride), src_stride, coeff.offset(128));
    aom_hadamard_8x8_neon(
        src_diff.offset(8 + 8 * src_stride),
        src_stride,
        coeff.offset(192),
    );
    hadamard_16x16_combine(
        |off| vld1q_s32(coeff.offset(off)),
        |off, v| vst1q_s32(coeff.offset(off), v),
    );
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn hadamard_32x32_combine(
    mut load: impl FnMut(isize) -> int32x4_t,
    mut store: impl FnMut(isize, int32x4_t),
) {
    let mut i: isize = 0;
    while i < 256 {
        let a0: int32x4_t = load(i);
        let a1: int32x4_t = load(i + 256);
        let a2: int32x4_t = load(i + 512);
        let a3: int32x4_t = load(i + 768);

        let b0: int32x4_t = vshrq_n_s32::<2>(vaddq_s32(a0, a1));
        let b1: int32x4_t = vshrq_n_s32::<2>(vsubq_s32(a0, a1));
        let b2: int32x4_t = vshrq_n_s32::<2>(vaddq_s32(a2, a3));
        let b3: int32x4_t = vshrq_n_s32::<2>(vsubq_s32(a2, a3));

        let c0: int32x4_t = vaddq_s32(b0, b2);
        let c1: int32x4_t = vaddq_s32(b1, b3);
        let c2: int32x4_t = vsubq_s32(b0, b2);
        let c3: int32x4_t = vsubq_s32(b1, b3);

        store(i, c0);
        store(i + 256, c1);
        store(i + 512, c2);
        store(i + 768, c3);

        i += 4;
    }
}

// SAFETY: caller guarantees `src_diff` points to 32 readable rows of 32 `i16`
// elements separated by `src_stride` and `coeff` points to 1024 writable
// `tran_low_t` elements.
pub unsafe extern "C-unwind" fn aom_hadamard_32x32_neon(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut tran_low_t,
) {
    aom_hadamard_16x16_neon(src_diff, src_stride, coeff);
    aom_hadamard_16x16_neon(src_diff.offset(16), src_stride, coeff.offset(256));
    aom_hadamard_16x16_neon(src_diff.offset(16 * src_stride), src_stride, coeff.offset(512));
    aom_hadamard_16x16_neon(
        src_diff.offset(16 + 16 * src_stride),
        src_stride,
        coeff.offset(768),
    );
    hadamard_32x32_combine(
        |off| vld1q_s32(coeff.offset(off)),
        |off, v| vst1q_s32(coeff.offset(off), v),
    );
}

// SAFETY: `input` points to 4 rows of 4 `i16` values separated by `stride`
// elements and `final_output` points to 16 writable `tran_low_t` elements,
// matching the C ABI of `aom_fdct4x4` in `aom_dsp_rtcd_defs.pl`.
pub unsafe extern "C-unwind" fn aom_fdct4x4_neon(
    input: *const i16,
    final_output: *mut tran_low_t,
    stride: i32,
) {
    let s = stride as isize;
    let rows = core::array::from_fn(|r| {
        let row_ptr = input.offset((r as isize) * s);
        core::array::from_fn(|c| *row_ptr.add(c))
    });
    let out = crate::fast_paths::fdct4x4_neon(rows);
    core::ptr::copy_nonoverlapping(out.as_ptr(), final_output, 16);
}
