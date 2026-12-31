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
    hadamard_32x32_combine, transpose_s16_8x8_inplace,
};
use crate::simd::aom_dsp__arm__mem_neon::{
    ld_s16x8_at, ld_s32x4_at, plane_span, st_s32x4_at, st_s32x4_uninit_at,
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
fn hadamard_highbd_8x8_core(mut s: [int16x8_t; 8]) -> ([int32x4_t; 8], [int32x4_t; 8]) {
    // For the first pass we can stay in 16-bit elements (4095*8 = 32760).
    hadamard_highbd_col8_first_pass(&mut s);
    transpose_s16_8x8_inplace(&mut s);

    // For the second pass we need to widen to 32-bit elements, so we're
    // processing 4 columns at a time.
    // Skip the second transpose because it is not required.
    let lo = hadamard_highbd_col4_second_pass(core::array::from_fn(|r| vget_low_s16(s[r])));
    let hi = hadamard_highbd_col4_second_pass(core::array::from_fn(|r| vget_high_s16(s[r])));
    (lo, hi)
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_hadamard_8x8_slice(
    src: &[i16],
    off: usize,
    stride: usize,
    coeff: &mut [MaybeUninit<tran_low_t>; 64],
) {
    let s = core::array::from_fn(|r| ld_s16x8_at(src, off + r * stride));
    let (lo, hi) = hadamard_highbd_8x8_core(s);
    for r in 0..8 {
        st_s32x4_uninit_at(coeff, r * 4, lo[r]);
    }
    for r in 0..8 {
        st_s32x4_uninit_at(coeff, 32 + r * 4, hi[r]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_hadamard_8x8_into_init(src: &[i16], off: usize, stride: usize, coeff: &mut [tran_low_t]) {
    let s = core::array::from_fn(|r| ld_s16x8_at(src, off + r * stride));
    let (lo, hi) = hadamard_highbd_8x8_core(s);
    for r in 0..8 {
        st_s32x4_at(coeff, r * 4, lo[r]);
    }
    for r in 0..8 {
        st_s32x4_at(coeff, 32 + r * 4, hi[r]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn hadamard_highbd_16x16_combine(
    mut load: impl FnMut(isize) -> int32x4_t,
    mut store: impl FnMut(isize, int32x4_t),
) {
    for i in 0..16isize {
        let base = 4 * i;
        let a0: int32x4_t = load(base);
        let a1: int32x4_t = load(base + 64);
        let a2: int32x4_t = load(base + 128);
        let a3: int32x4_t = load(base + 192);

        let b0: int32x4_t = vhaddq_s32(a0, a1);
        let b1: int32x4_t = vhsubq_s32(a0, a1);
        let b2: int32x4_t = vhaddq_s32(a2, a3);
        let b3: int32x4_t = vhsubq_s32(a2, a3);

        let c0: int32x4_t = vaddq_s32(b0, b2);
        let c1: int32x4_t = vaddq_s32(b1, b3);
        let c2: int32x4_t = vsubq_s32(b0, b2);
        let c3: int32x4_t = vsubq_s32(b1, b3);

        store(base, c0);
        store(base + 64, c1);
        store(base + 128, c2);
        store(base + 192, c3);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_hadamard_16x16_into_init(
    src: &[i16],
    off: usize,
    stride: usize,
    coeff: &mut [tran_low_t],
) {
    let mut tmp = [0i32; 256];
    highbd_hadamard_8x8_into_init(src, off, stride, &mut tmp[0..64]);
    highbd_hadamard_8x8_into_init(src, off + 8, stride, &mut tmp[64..128]);
    highbd_hadamard_8x8_into_init(src, off + 8 * stride, stride, &mut tmp[128..192]);
    highbd_hadamard_8x8_into_init(src, off + 8 * stride + 8, stride, &mut tmp[192..256]);
    hadamard_highbd_16x16_combine(
        |o| ld_s32x4_at(&tmp, o as usize),
        |o, v| st_s32x4_at(coeff, o as usize, v),
    );
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_hadamard_16x16_slice(
    src: &[i16],
    stride: usize,
    coeff: &mut [MaybeUninit<tran_low_t>; 256],
) {
    let mut tmp = [0i32; 256];
    highbd_hadamard_8x8_into_init(src, 0, stride, &mut tmp[0..64]);
    highbd_hadamard_8x8_into_init(src, 8, stride, &mut tmp[64..128]);
    highbd_hadamard_8x8_into_init(src, 8 * stride, stride, &mut tmp[128..192]);
    highbd_hadamard_8x8_into_init(src, 8 * stride + 8, stride, &mut tmp[192..256]);
    hadamard_highbd_16x16_combine(
        |o| ld_s32x4_at(&tmp, o as usize),
        |o, v| st_s32x4_uninit_at(coeff, o as usize, v),
    );
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_hadamard_32x32_slice(
    src: &[i16],
    stride: usize,
    coeff: &mut [MaybeUninit<tran_low_t>; 1024],
) {
    let mut tmp = [0i32; 1024];
    highbd_hadamard_16x16_into_init(src, 0, stride, &mut tmp[0..256]);
    highbd_hadamard_16x16_into_init(src, 16, stride, &mut tmp[256..512]);
    highbd_hadamard_16x16_into_init(src, 16 * stride, stride, &mut tmp[512..768]);
    highbd_hadamard_16x16_into_init(src, 16 * stride + 16, stride, &mut tmp[768..1024]);
    hadamard_32x32_combine(
        |o| ld_s32x4_at(&tmp, o as usize),
        |o, v| st_s32x4_uninit_at(coeff, o as usize, v),
    );
}

macro_rules! highbd_hadamard_entry {
    ($name:ident, $n:literal, $out_len:literal, $func:expr) => {
        // SAFETY: caller guarantees `src_diff` points to `$n` readable rows of
        // `$n` `i16` elements separated by `src_stride` and `coeff` points to
        // `$out_len` writable (possibly uninitialized) `tran_low_t` elements.
        pub unsafe extern "C-unwind" fn $name(
            src_diff: *const i16,
            src_stride: isize,
            coeff: *mut tran_low_t,
        ) {
            let s = src_stride as usize;
            let src = core::slice::from_raw_parts(src_diff, plane_span($n, s, $n));
            let dst = &mut *coeff.cast::<[MaybeUninit<tran_low_t>; $out_len]>();
            $func(src, s, dst);
        }
    };
}

highbd_hadamard_entry!(aom_highbd_hadamard_8x8_neon, 8, 64, |src, s, dst| highbd_hadamard_8x8_slice(src, 0, s, dst));
highbd_hadamard_entry!(aom_highbd_hadamard_16x16_neon, 16, 256, highbd_hadamard_16x16_slice);
highbd_hadamard_entry!(aom_highbd_hadamard_32x32_neon, 32, 1024, highbd_hadamard_32x32_slice);
