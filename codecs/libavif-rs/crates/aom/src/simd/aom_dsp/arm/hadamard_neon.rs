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
    array_mut, ld_s16x4_at, ld_s16x8_at, ld_s32x4_at, plane_span, st_s16_to_tran_low_uninit,
    st_s16x8_at, st_s16x8_uninit_at, st_s32x4_at, st_s32x4_uninit_at,
    store_s16q_to_tran_low_uninit,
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
fn hadamard_4x4_slice(
    src: &[i16],
    stride: usize,
    coeff: &mut [MaybeUninit<tran_low_t>; 16],
) {
    let a = hadamard_4x4_core(core::array::from_fn(|r| ld_s16x4_at(src, r * stride)));
    for (r, &v) in a.iter().enumerate() {
        st_s16_to_tran_low_uninit(array_mut(coeff, r * 4), v);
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

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_8x8_slice(
    src: &[i16],
    off: usize,
    stride: usize,
    coeff: &mut [MaybeUninit<tran_low_t>],
) {
    let a = hadamard_8x8_core(core::array::from_fn(|r| ld_s16x8_at(src, off + r * stride)));
    for (r, &v) in a.iter().enumerate() {
        store_s16q_to_tran_low_uninit(array_mut(coeff, r * 8), v);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_8x8_into_init(src: &[i16], off: usize, stride: usize, coeff: &mut [tran_low_t]) {
    let a = hadamard_8x8_core(core::array::from_fn(|r| ld_s16x8_at(src, off + r * stride)));
    for (r, &v) in a.iter().enumerate() {
        st_s32x4_at(coeff, r * 8, vmovl_s16(vget_low_s16(v)));
        st_s32x4_at(coeff, r * 8 + 4, vmovl_s16(vget_high_s16(v)));
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_lp_8x8_slice(
    src: &[i16],
    off: usize,
    stride: usize,
    coeff: &mut [MaybeUninit<i16>],
) {
    let a = hadamard_8x8_core(core::array::from_fn(|r| ld_s16x8_at(src, off + r * stride)));
    for (r, &v) in a.iter().enumerate() {
        st_s16x8_uninit_at(coeff, r * 8, v);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_lp_8x8_into_init(src: &[i16], off: usize, stride: usize, coeff: &mut [i16]) {
    let a = hadamard_8x8_core(core::array::from_fn(|r| ld_s16x8_at(src, off + r * stride)));
    for (r, &v) in a.iter().enumerate() {
        st_s16x8_at(coeff, r * 8, v);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_lp_8x8_dual_slice(
    src: &[i16],
    stride: usize,
    coeff: &mut [MaybeUninit<i16>; 128],
) {
    hadamard_lp_8x8_slice(src, 0, stride, &mut coeff[..64]);
    hadamard_lp_8x8_slice(src, 8, stride, &mut coeff[64..]);
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_lp_16x16_slice(
    src: &[i16],
    stride: usize,
    coeff: &mut [MaybeUninit<i16>; 256],
) {
    let mut tmp = [0i16; 256];
    hadamard_lp_8x8_into_init(src, 0, stride, &mut tmp[0..64]);
    hadamard_lp_8x8_into_init(src, 8, stride, &mut tmp[64..128]);
    hadamard_lp_8x8_into_init(src, 8 * stride, stride, &mut tmp[128..192]);
    hadamard_lp_8x8_into_init(src, 8 + 8 * stride, stride, &mut tmp[192..256]);
    let mut i = 0usize;
    while i < 64 {
        let a0 = ld_s16x8_at(&tmp, i);
        let a1 = ld_s16x8_at(&tmp, i + 64);
        let a2 = ld_s16x8_at(&tmp, i + 128);
        let a3 = ld_s16x8_at(&tmp, i + 192);
        let b0 = vhaddq_s16(a0, a1);
        let b1 = vhsubq_s16(a0, a1);
        let b2 = vhaddq_s16(a2, a3);
        let b3 = vhsubq_s16(a2, a3);
        st_s16x8_uninit_at(coeff, i, vaddq_s16(b0, b2));
        st_s16x8_uninit_at(coeff, i + 64, vaddq_s16(b1, b3));
        st_s16x8_uninit_at(coeff, i + 128, vsubq_s16(b0, b2));
        st_s16x8_uninit_at(coeff, i + 192, vsubq_s16(b1, b3));
        i += 8;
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

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_16x16_into_init(src: &[i16], off: usize, stride: usize, out: &mut [tran_low_t]) {
    let mut tmp = [0i32; 256];
    hadamard_8x8_into_init(src, off, stride, &mut tmp[0..64]);
    hadamard_8x8_into_init(src, off + 8, stride, &mut tmp[64..128]);
    hadamard_8x8_into_init(src, off + 8 * stride, stride, &mut tmp[128..192]);
    hadamard_8x8_into_init(src, off + 8 + 8 * stride, stride, &mut tmp[192..256]);
    hadamard_16x16_combine(
        |o| ld_s32x4_at(&tmp, o as usize),
        |o, v| st_s32x4_at(out, o as usize, v),
    );
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_16x16_slice(
    src: &[i16],
    stride: usize,
    coeff: &mut [MaybeUninit<tran_low_t>; 256],
) {
    let mut tmp = [0i32; 256];
    hadamard_8x8_into_init(src, 0, stride, &mut tmp[0..64]);
    hadamard_8x8_into_init(src, 8, stride, &mut tmp[64..128]);
    hadamard_8x8_into_init(src, 8 * stride, stride, &mut tmp[128..192]);
    hadamard_8x8_into_init(src, 8 + 8 * stride, stride, &mut tmp[192..256]);
    hadamard_16x16_combine(
        |o| ld_s32x4_at(&tmp, o as usize),
        |o, v| st_s32x4_uninit_at(coeff, o as usize, v),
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

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_32x32_slice(
    src: &[i16],
    stride: usize,
    coeff: &mut [MaybeUninit<tran_low_t>; 1024],
) {
    let mut tmp = [0i32; 1024];
    hadamard_16x16_into_init(src, 0, stride, &mut tmp[0..256]);
    hadamard_16x16_into_init(src, 16, stride, &mut tmp[256..512]);
    hadamard_16x16_into_init(src, 16 * stride, stride, &mut tmp[512..768]);
    hadamard_16x16_into_init(src, 16 + 16 * stride, stride, &mut tmp[768..1024]);
    hadamard_32x32_combine(
        |o| ld_s32x4_at(&tmp, o as usize),
        |o, v| st_s32x4_uninit_at(coeff, o as usize, v),
    );
}

#[inline]
#[target_feature(enable = "neon")]
fn fdct4x4_slice(input: &[i16], stride: usize, out: &mut [MaybeUninit<tran_low_t>; 16]) {
    let rows = core::array::from_fn(|r| core::array::from_fn(|c| input[r * stride + c]));
    out.write_copy_of_slice(&crate::fast_paths::fdct4x4_neon(rows));
}

macro_rules! hadamard_entry {
    ($name:ident, $out_ty:ty, $rows:literal, $cols:literal, $out_len:literal, $func:expr) => {
        // SAFETY: caller guarantees `src_diff` points to `$rows` readable rows
        // of `$cols` `i16` elements separated by `src_stride` and `coeff`
        // points to `$out_len` writable (possibly uninitialized) elements.
        pub unsafe extern "C-unwind" fn $name(
            src_diff: *const i16,
            src_stride: isize,
            coeff: *mut $out_ty,
        ) {
            let s = src_stride as usize;
            let src = core::slice::from_raw_parts(src_diff, plane_span($rows, s, $cols));
            let dst = &mut *coeff.cast::<[MaybeUninit<$out_ty>; $out_len]>();
            $func(src, s, dst);
        }
    };
}

hadamard_entry!(aom_hadamard_4x4_neon, tran_low_t, 4, 4, 16, hadamard_4x4_slice);
hadamard_entry!(aom_hadamard_8x8_neon, tran_low_t, 8, 8, 64, |src, s, dst| hadamard_8x8_slice(src, 0, s, dst));
hadamard_entry!(aom_hadamard_lp_8x8_neon, i16, 8, 8, 64, |src, s, dst| hadamard_lp_8x8_slice(src, 0, s, dst));
hadamard_entry!(aom_hadamard_lp_8x8_dual_neon, i16, 8, 16, 128, hadamard_lp_8x8_dual_slice);
hadamard_entry!(aom_hadamard_lp_16x16_neon, i16, 16, 16, 256, hadamard_lp_16x16_slice);
hadamard_entry!(aom_hadamard_16x16_neon, tran_low_t, 16, 16, 256, hadamard_16x16_slice);
hadamard_entry!(aom_hadamard_32x32_neon, tran_low_t, 32, 32, 1024, hadamard_32x32_slice);

// SAFETY: `input` points to 4 rows of 4 `i16` values separated by `stride`
// elements and `final_output` points to 16 writable `tran_low_t` elements,
// matching the C ABI of `aom_fdct4x4` in `aom_dsp_rtcd_defs.pl`.
pub unsafe extern "C-unwind" fn aom_fdct4x4_neon(
    input: *const i16,
    final_output: *mut tran_low_t,
    stride: i32,
) {
    let s = stride as usize;
    fdct4x4_slice(core::slice::from_raw_parts(input, plane_span(4, s, 4)), s, &mut *final_output.cast());
}
