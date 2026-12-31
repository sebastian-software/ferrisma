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

// Ported from upstream/aom/aom_dsp/blend_a64_hmask.c.

use crate::aom_dsp::aom_convolve::BlendPlanes;
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;

#[forbid(unsafe_code)]
pub(crate) mod core {
    use ::core::mem::MaybeUninit;

    use crate::aom_dsp::aom_convolve::BlendPlanes;
    use crate::platform::c_assert;

    pub(crate) trait BlendPixel: Copy {
        fn to_i32(self) -> i32;
        fn from_i32(v: i32) -> Self;
    }

    impl BlendPixel for u8 {
        #[inline(always)]
        fn to_i32(self) -> i32 {
            i32::from(self)
        }

        #[inline(always)]
        fn from_i32(v: i32) -> Self {
            v as u8
        }
    }

    impl BlendPixel for u16 {
        #[inline(always)]
        fn to_i32(self) -> i32 {
            i32::from(self)
        }

        #[inline(always)]
        fn from_i32(v: i32) -> Self {
            v as u16
        }
    }

    #[inline(always)]
    pub(crate) fn blend_a64_pixel<T: BlendPixel>(s0: T, s1: T, m: i32) -> T {
        T::from_i32((m * s0.to_i32() + ((1 << 6) - m) * s1.to_i32() + ((1 << 6) >> 1)) >> 6)
    }

    #[inline]
    pub(super) fn validate_args(
        eq0: bool,
        eq1: bool,
        dst_stride: u32,
        src0_stride: u32,
        src1_stride: u32,
        w: i32,
        h: i32,
        bd: Option<i32>,
    ) {
        if let Some(bd) = bd {
            c_assert!(
                !eq0 || src0_stride == dst_stride,
                c"IMPLIES(src0 == dst, src0_stride == dst_stride)",
                c"upstream/aom/aom_dsp/blend_a64_hmask.c",
                54,
                c"aom_highbd_blend_a64_hmask_c"
            );
            c_assert!(
                !eq1 || src1_stride == dst_stride,
                c"IMPLIES(src1 == dst, src1_stride == dst_stride)",
                c"upstream/aom/aom_dsp/blend_a64_hmask.c",
                55,
                c"aom_highbd_blend_a64_hmask_c"
            );
            c_assert!(
                h >= 1,
                c"h >= 1",
                c"upstream/aom/aom_dsp/blend_a64_hmask.c",
                57,
                c"aom_highbd_blend_a64_hmask_c"
            );
            c_assert!(
                w >= 1,
                c"w >= 1",
                c"upstream/aom/aom_dsp/blend_a64_hmask.c",
                58,
                c"aom_highbd_blend_a64_hmask_c"
            );
            c_assert!(
                h & (h - 1) == 0,
                c"IS_POWER_OF_TWO(h)",
                c"upstream/aom/aom_dsp/blend_a64_hmask.c",
                59,
                c"aom_highbd_blend_a64_hmask_c"
            );
            c_assert!(
                w & (w - 1) == 0,
                c"IS_POWER_OF_TWO(w)",
                c"upstream/aom/aom_dsp/blend_a64_hmask.c",
                60,
                c"aom_highbd_blend_a64_hmask_c"
            );
            c_assert!(
                bd == 8 || bd == 10 || bd == 12,
                c"bd == 8 || bd == 10 || bd == 12",
                c"upstream/aom/aom_dsp/blend_a64_hmask.c",
                62,
                c"aom_highbd_blend_a64_hmask_c"
            );
        } else {
            c_assert!(
                !eq0 || src0_stride == dst_stride,
                c"IMPLIES(src0 == dst, src0_stride == dst_stride)",
                c"upstream/aom/aom_dsp/blend_a64_hmask.c",
                27,
                c"aom_blend_a64_hmask_c"
            );
            c_assert!(
                !eq1 || src1_stride == dst_stride,
                c"IMPLIES(src1 == dst, src1_stride == dst_stride)",
                c"upstream/aom/aom_dsp/blend_a64_hmask.c",
                28,
                c"aom_blend_a64_hmask_c"
            );
            c_assert!(
                h >= 1,
                c"h >= 1",
                c"upstream/aom/aom_dsp/blend_a64_hmask.c",
                30,
                c"aom_blend_a64_hmask_c"
            );
            c_assert!(
                w >= 1,
                c"w >= 1",
                c"upstream/aom/aom_dsp/blend_a64_hmask.c",
                31,
                c"aom_blend_a64_hmask_c"
            );
            c_assert!(
                h & (h - 1) == 0,
                c"IS_POWER_OF_TWO(h)",
                c"upstream/aom/aom_dsp/blend_a64_hmask.c",
                32,
                c"aom_blend_a64_hmask_c"
            );
            c_assert!(
                w & (w - 1) == 0,
                c"IS_POWER_OF_TWO(w)",
                c"upstream/aom/aom_dsp/blend_a64_hmask.c",
                33,
                c"aom_blend_a64_hmask_c"
            );
        }
    }

    #[inline]
    pub(super) fn blend_hmask_row<T: BlendPixel>(
        dst: &mut [MaybeUninit<T>],
        src0: &[T],
        src1: &[T],
        mask: &[u8],
    ) {
        for (((d, &s0), &s1), &m) in dst.iter_mut().zip(src0).zip(src1).zip(mask) {
            d.write(blend_a64_pixel(s0, s1, i32::from(m)));
        }
    }

    #[inline]
    pub(super) fn blend_hmask_row_in_place_src0<T: BlendPixel>(
        dst: &mut [T],
        src1: &[T],
        mask: &[u8],
    ) {
        for ((d, &s1), &m) in dst.iter_mut().zip(src1).zip(mask) {
            *d = blend_a64_pixel(*d, s1, i32::from(m));
        }
    }

    #[inline]
    pub(super) fn blend_hmask_row_in_place_src1<T: BlendPixel>(
        dst: &mut [T],
        src0: &[T],
        mask: &[u8],
    ) {
        for ((d, &s0), &m) in dst.iter_mut().zip(src0).zip(mask) {
            *d = blend_a64_pixel(s0, *d, i32::from(m));
        }
    }

    #[inline]
    pub(super) fn blend_hmask_row_in_place_both<T: BlendPixel>(dst: &mut [T], mask: &[u8]) {
        for (d, &m) in dst.iter_mut().zip(mask) {
            *d = blend_a64_pixel(*d, *d, i32::from(m));
        }
    }

    #[inline]
    pub(super) fn blend_hmask<T: BlendPixel>(planes: BlendPlanes<'_, T>, mask: &[u8]) {
        match planes {
            BlendPlanes::Disjoint {
                mut dst,
                src0,
                src1,
            } => {
                for i in 0..dst.height() {
                    blend_hmask_row(dst.row_mut(i), src0.row(i), src1.row(i), mask);
                }
            }
            BlendPlanes::InPlaceSrc0 { mut dst, src1 } => {
                for i in 0..dst.height() {
                    blend_hmask_row_in_place_src0(dst.row_mut(i), src1.row(i), mask);
                }
            }
            BlendPlanes::InPlaceSrc1 { mut dst, src0 } => {
                for i in 0..dst.height() {
                    blend_hmask_row_in_place_src1(dst.row_mut(i), src0.row(i), mask);
                }
            }
            BlendPlanes::InPlaceBoth { mut dst } => {
                for i in 0..dst.height() {
                    blend_hmask_row_in_place_both(dst.row_mut(i), mask);
                }
            }
        }
    }
    #[inline]
    pub(super) fn prep_hmask(
        eq: (bool, bool),
        strides: (u32, u32, u32),
        w: i32,
        h: i32,
        bd: Option<i32>,
    ) -> (usize, usize) {
        validate_args(eq.0, eq.1, strides.0, strides.1, strides.2, w, h, bd);
        (w as usize, h as usize)
    }
}

use ::core::slice::from_raw_parts as sl;

// SAFETY: caller guarantees `w` and `h` are positive powers of two, `dst` has
// `h` writable rows of `w` `u8` samples at `dst_stride` (initialized if equal
// to `src0` or `src1`, with matching stride), `src0` and `src1` have `h`
// initialized readable rows of `w` `u8` samples at their strides, and `mask`
// has `w` initialized weights not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_blend_a64_hmask_c(
    d: *mut u8,
    ds: u32,
    s0: *const u8,
    s0s: u32,
    s1: *const u8,
    s1s: u32,
    m: *const u8,
    w: i32,
    h: i32,
) {
    let (w, h) = core::prep_hmask((s0 == d, s1 == d), (ds, s0s, s1s), w, h, None);
    let p = BlendPlanes::from_raw((d, ds), (s0, s0s), (s1, s1s), w, h);
    core::blend_hmask(p, sl(m, w));
}

// SAFETY: caller guarantees `dst_8`, `src0_8`, and `src1_8` are
// `CONVERT_TO_BYTEPTR`-encoded pointers to 2-byte-aligned `u16` buffers with
// `h` rows of `w` elements at their strides (`dst` initialized if equal to
// `src0` or `src1`, with matching stride), `w` and `h` are positive powers of
// two, `bd` is 8/10/12, and `mask` has `w` initialized weights not overlapping
// `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_blend_a64_hmask_c(
    d8: *mut u8,
    ds: u32,
    s0_8: *const u8,
    s0s: u32,
    s1_8: *const u8,
    s1s: u32,
    m: *const u8,
    w: i32,
    h: i32,
    bd: i32,
) {
    let (d, s0, s1) = (
        CONVERT_TO_SHORTPTR(d8),
        CONVERT_TO_SHORTPTR(s0_8),
        CONVERT_TO_SHORTPTR(s1_8),
    );
    let (w, h) = core::prep_hmask((s0 == d, s1 == d), (ds, s0s, s1s), w, h, Some(bd));
    let p = BlendPlanes::from_raw((d, ds), (s0, s0s), (s1, s1s), w, h);
    core::blend_hmask(p, sl(m, w));
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn blend_hmask_disjoint_and_in_place_variants() {
        let src0: [u8; 16] = [10, 20, 30, 40, 50, 60, 70, 80, 0, 0, 0, 0, 0, 0, 0, 0];
        let src1: [u8; 16] = [200, 180, 160, 140, 120, 100, 80, 60, 0, 0, 0, 0, 0, 0, 0, 0];
        let mask: [u8; 4] = [0, 32, 48, 64];

        // Disjoint output starting uninitialized.
        let mut dst_uninit = [MaybeUninit::<u8>::uninit(); 16];
        // SAFETY: 2 rows of 4 bytes at stride 8; mask has 4 bytes.
        unsafe {
            aom_blend_a64_hmask_c(
                dst_uninit.as_mut_ptr().cast(),
                8,
                src0.as_ptr(),
                4,
                src1.as_ptr(),
                4,
                mask.as_ptr(),
                4,
                2,
            );
        }
        let expected_r0 = [200u8, 100, 63, 40];
        let expected_r1 = [120u8, 80, 73, 80];
        for j in 0..4 {
            // SAFETY: initialized by `aom_blend_a64_hmask_c`.
            assert_eq!(unsafe { dst_uninit[j].assume_init() }, expected_r0[j]);
            assert_eq!(unsafe { dst_uninit[8 + j].assume_init() }, expected_r1[j]);
        }

        // In-place `dst == src0` (OBMC pattern).
        let mut in_place0 = src0;
        // SAFETY: `dst == src0` with matching stride 4.
        unsafe {
            aom_blend_a64_hmask_c(
                in_place0.as_mut_ptr(),
                4,
                in_place0.as_ptr(),
                4,
                src1.as_ptr(),
                4,
                mask.as_ptr(),
                4,
                2,
            );
        }
        assert_eq!(&in_place0[0..4], &expected_r0);
        assert_eq!(&in_place0[4..8], &expected_r1);

        // In-place `dst == src1`.
        let mut in_place1 = src1;
        // SAFETY: `dst == src1` with matching stride 4.
        unsafe {
            aom_blend_a64_hmask_c(
                in_place1.as_mut_ptr(),
                4,
                src0.as_ptr(),
                4,
                in_place1.as_ptr(),
                4,
                mask.as_ptr(),
                4,
                2,
            );
        }
        assert_eq!(&in_place1[0..4], &expected_r0);
        assert_eq!(&in_place1[4..8], &expected_r1);

        // Highbd `u16` safe row kernels (Miri-safe).
        let h0: [u16; 4] = [100, 1000, 2000, 4095];
        let h1: [u16; 4] = [4000, 3000, 2000, 0];
        let mut hd = [MaybeUninit::<u16>::uninit(); 4];
        core::blend_hmask_row(&mut hd, &h0, &h1, &mask);
        // SAFETY: initialized above.
        unsafe {
            assert_eq!(hd[0].assume_init(), 4000);
            assert_eq!(hd[1].assume_init(), 2000);
            assert_eq!(hd[2].assume_init(), 2000);
            assert_eq!(hd[3].assume_init(), 4095);
        }
        let mut h_ip = h0;
        core::blend_hmask_row_in_place_src0(&mut h_ip, &h1, &mask);
        assert_eq!(h_ip, [4000, 2000, 2000, 4095]);
    }
}
