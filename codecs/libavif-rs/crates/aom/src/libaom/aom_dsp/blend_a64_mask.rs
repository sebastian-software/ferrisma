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

// Ported from upstream/aom/aom_dsp/blend_a64_mask.c.

use crate::aom_dsp::aom_convolve::{BlendPlanes, Plane2DMut};
use crate::aom_dsp::variance::Plane2D;
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use ::core::mem::MaybeUninit;

    use crate::aom_dsp::aom_convolve::{BlendPlanes, Plane2DMut};
    use crate::aom_dsp::aom_dsp_common::{clip_pixel, negative_to_zero};
    use crate::aom_dsp::blend_a64_hmask::core::{blend_a64_pixel, BlendPixel};
    use crate::aom_dsp::variance::Plane2D;
    use crate::platform::c_assert;
    use crate::types::*;

    pub(super) trait D16Output: Copy {
        fn finalize_d16(shifted: i32, saturation_value: u32) -> Self;
    }

    impl D16Output for u8 {
        #[inline(always)]
        fn finalize_d16(shifted: i32, _saturation_value: u32) -> Self {
            clip_pixel(shifted)
        }
    }

    impl D16Output for u16 {
        #[inline(always)]
        fn finalize_d16(shifted: i32, saturation_value: u32) -> Self {
            let v = negative_to_zero(shifted);
            v.min(saturation_value) as u16
        }
    }

    #[derive(Copy, Clone)]
    pub(super) struct D16RoundParams {
        pub(super) round_offset: i32,
        pub(super) round_bits: i32,
        pub(super) round_add: i32,
        pub(super) saturation_value: u32,
    }

    #[inline]
    pub(super) fn d16_round_params(round_0: i32, round_1: i32, bd: i32) -> D16RoundParams {
        let offset_bits = bd + 2 * FILTER_BITS - round_0;
        let round_offset = (1 << (offset_bits - round_1)) + (1 << (offset_bits - round_1 - 1));
        let round_bits = 2 * FILTER_BITS - round_0 - round_1;
        let round_add = (1 << round_bits) >> 1;
        let saturation_value = match bd {
            10 => 1023,
            12 => 4095,
            _ => 255,
        };
        D16RoundParams {
            round_offset,
            round_bits,
            round_add,
            saturation_value,
        }
    }

    #[inline(always)]
    fn blend_d16_pixel<T: D16Output>(
        s0: CONV_BUF_TYPE,
        s1: CONV_BUF_TYPE,
        m: i32,
        rp: D16RoundParams,
    ) -> T {
        let res = ((m * i32::from(s0) + (AOM_BLEND_A64_MAX_ALPHA - m) * i32::from(s1))
            >> AOM_BLEND_A64_ROUND_BITS)
            - rp.round_offset;
        T::finalize_d16((res + rp.round_add) >> rp.round_bits, rp.saturation_value)
    }

    #[inline]
    pub(super) fn validate_lowbd_d16(
        eq0: bool,
        eq1: bool,
        dst_stride: u32,
        src0_stride: u32,
        src1_stride: u32,
        w: i32,
        h: i32,
    ) {
        c_assert!(
            !eq0 || src0_stride == dst_stride,
            c"IMPLIES((void *)src0 == dst, src0_stride == dst_stride)",
            c"upstream/aom/aom_dsp/blend_a64_mask.c",
            49,
            c"aom_lowbd_blend_a64_d16_mask_c"
        );
        c_assert!(
            !eq1 || src1_stride == dst_stride,
            c"IMPLIES((void *)src1 == dst, src1_stride == dst_stride)",
            c"upstream/aom/aom_dsp/blend_a64_mask.c",
            50,
            c"aom_lowbd_blend_a64_d16_mask_c"
        );
        c_assert!(
            h >= 4,
            c"h >= 4",
            c"upstream/aom/aom_dsp/blend_a64_mask.c",
            52,
            c"aom_lowbd_blend_a64_d16_mask_c"
        );
        c_assert!(
            w >= 4,
            c"w >= 4",
            c"upstream/aom/aom_dsp/blend_a64_mask.c",
            53,
            c"aom_lowbd_blend_a64_d16_mask_c"
        );
        c_assert!(
            h & (h - 1) == 0,
            c"IS_POWER_OF_TWO(h)",
            c"upstream/aom/aom_dsp/blend_a64_mask.c",
            54,
            c"aom_lowbd_blend_a64_d16_mask_c"
        );
        c_assert!(
            w & (w - 1) == 0,
            c"IS_POWER_OF_TWO(w)",
            c"upstream/aom/aom_dsp/blend_a64_mask.c",
            55,
            c"aom_lowbd_blend_a64_d16_mask_c"
        );
    }

    #[inline]
    pub(super) fn validate_highbd_d16(
        eq0: bool,
        eq1: bool,
        dst_stride: u32,
        src0_stride: u32,
        src1_stride: u32,
        w: i32,
        h: i32,
    ) {
        c_assert!(
            !eq0 || src0_stride == dst_stride,
            c"IMPLIES(src0 == dst, src0_stride == dst_stride)",
            c"upstream/aom/aom_dsp/blend_a64_mask.c",
            136,
            c"aom_highbd_blend_a64_d16_mask_c"
        );
        c_assert!(
            !eq1 || src1_stride == dst_stride,
            c"IMPLIES(src1 == dst, src1_stride == dst_stride)",
            c"upstream/aom/aom_dsp/blend_a64_mask.c",
            137,
            c"aom_highbd_blend_a64_d16_mask_c"
        );
        c_assert!(
            h >= 1,
            c"h >= 1",
            c"upstream/aom/aom_dsp/blend_a64_mask.c",
            139,
            c"aom_highbd_blend_a64_d16_mask_c"
        );
        c_assert!(
            w >= 1,
            c"w >= 1",
            c"upstream/aom/aom_dsp/blend_a64_mask.c",
            140,
            c"aom_highbd_blend_a64_d16_mask_c"
        );
        c_assert!(
            h & (h - 1) == 0,
            c"IS_POWER_OF_TWO(h)",
            c"upstream/aom/aom_dsp/blend_a64_mask.c",
            141,
            c"aom_highbd_blend_a64_d16_mask_c"
        );
        c_assert!(
            w & (w - 1) == 0,
            c"IS_POWER_OF_TWO(w)",
            c"upstream/aom/aom_dsp/blend_a64_mask.c",
            142,
            c"aom_highbd_blend_a64_d16_mask_c"
        );
    }

    #[inline]
    pub(super) fn validate_mask_args(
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
                c"upstream/aom/aom_dsp/blend_a64_mask.c",
                298,
                c"aom_highbd_blend_a64_mask_c"
            );
            c_assert!(
                !eq1 || src1_stride == dst_stride,
                c"IMPLIES(src1 == dst, src1_stride == dst_stride)",
                c"upstream/aom/aom_dsp/blend_a64_mask.c",
                299,
                c"aom_highbd_blend_a64_mask_c"
            );
            c_assert!(
                h >= 1,
                c"h >= 1",
                c"upstream/aom/aom_dsp/blend_a64_mask.c",
                301,
                c"aom_highbd_blend_a64_mask_c"
            );
            c_assert!(
                w >= 1,
                c"w >= 1",
                c"upstream/aom/aom_dsp/blend_a64_mask.c",
                302,
                c"aom_highbd_blend_a64_mask_c"
            );
            c_assert!(
                h & (h - 1) == 0,
                c"IS_POWER_OF_TWO(h)",
                c"upstream/aom/aom_dsp/blend_a64_mask.c",
                303,
                c"aom_highbd_blend_a64_mask_c"
            );
            c_assert!(
                w & (w - 1) == 0,
                c"IS_POWER_OF_TWO(w)",
                c"upstream/aom/aom_dsp/blend_a64_mask.c",
                304,
                c"aom_highbd_blend_a64_mask_c"
            );
            c_assert!(
                bd == 8 || bd == 10 || bd == 12,
                c"bd == 8 || bd == 10 || bd == 12",
                c"upstream/aom/aom_dsp/blend_a64_mask.c",
                306,
                c"aom_highbd_blend_a64_mask_c"
            );
        } else {
            c_assert!(
                !eq0 || src0_stride == dst_stride,
                c"IMPLIES(src0 == dst, src0_stride == dst_stride)",
                c"upstream/aom/aom_dsp/blend_a64_mask.c",
                236,
                c"aom_blend_a64_mask_c"
            );
            c_assert!(
                !eq1 || src1_stride == dst_stride,
                c"IMPLIES(src1 == dst, src1_stride == dst_stride)",
                c"upstream/aom/aom_dsp/blend_a64_mask.c",
                237,
                c"aom_blend_a64_mask_c"
            );
            c_assert!(
                h >= 1,
                c"h >= 1",
                c"upstream/aom/aom_dsp/blend_a64_mask.c",
                239,
                c"aom_blend_a64_mask_c"
            );
            c_assert!(
                w >= 1,
                c"w >= 1",
                c"upstream/aom/aom_dsp/blend_a64_mask.c",
                240,
                c"aom_blend_a64_mask_c"
            );
            c_assert!(
                h & (h - 1) == 0,
                c"IS_POWER_OF_TWO(h)",
                c"upstream/aom/aom_dsp/blend_a64_mask.c",
                241,
                c"aom_blend_a64_mask_c"
            );
            c_assert!(
                w & (w - 1) == 0,
                c"IS_POWER_OF_TWO(w)",
                c"upstream/aom/aom_dsp/blend_a64_mask.c",
                242,
                c"aom_blend_a64_mask_c"
            );
        }
    }

    #[derive(Copy, Clone)]
    pub(super) enum MaskSubsampling {
        Sub00,
        Sub11,
        Sub10,
        Sub01,
    }

    impl MaskSubsampling {
        #[inline]
        pub(super) fn from_flags(subw: i32, subh: i32) -> Self {
            if subw == 0 && subh == 0 {
                Self::Sub00
            } else if subw == 1 && subh == 1 {
                Self::Sub11
            } else if subw == 1 && subh == 0 {
                Self::Sub10
            } else {
                Self::Sub01
            }
        }

        #[inline]
        pub(super) fn mask_dims(self, w: usize, h: usize) -> (usize, usize) {
            match self {
                Self::Sub00 => (w, h),
                Self::Sub11 => (2 * w, 2 * h),
                Self::Sub10 => (2 * w, h),
                Self::Sub01 => (w, 2 * h),
            }
        }

        #[inline]
        fn y_step(self) -> usize {
            match self {
                Self::Sub11 | Self::Sub01 => 2,
                Self::Sub00 | Self::Sub10 => 1,
            }
        }
    }

    #[inline]
    pub(super) fn blend_d16_row_00<T: D16Output>(
        dst: &mut [MaybeUninit<T>],
        src0: &[CONV_BUF_TYPE],
        src1: &[CONV_BUF_TYPE],
        mask0: &[u8],
        rp: D16RoundParams,
    ) {
        for (((d, &s0), &s1), &m) in dst.iter_mut().zip(src0).zip(src1).zip(mask0) {
            d.write(blend_d16_pixel(s0, s1, i32::from(m), rp));
        }
    }

    #[inline]
    pub(super) fn blend_d16_row_11<T: D16Output>(
        dst: &mut [MaybeUninit<T>],
        src0: &[CONV_BUF_TYPE],
        src1: &[CONV_BUF_TYPE],
        mask0: &[u8],
        mask1: &[u8],
        rp: D16RoundParams,
    ) {
        for ((((d, &s0), &s1), m0), m1) in dst
            .iter_mut()
            .zip(src0)
            .zip(src1)
            .zip(mask0.chunks_exact(2))
            .zip(mask1.chunks_exact(2))
        {
            let m = (i32::from(m0[0]) + i32::from(m1[0]) + i32::from(m0[1]) + i32::from(m1[1]) + 2)
                >> 2;
            d.write(blend_d16_pixel(s0, s1, m, rp));
        }
    }

    #[inline]
    pub(super) fn blend_d16_row_10<T: D16Output>(
        dst: &mut [MaybeUninit<T>],
        src0: &[CONV_BUF_TYPE],
        src1: &[CONV_BUF_TYPE],
        mask0: &[u8],
        rp: D16RoundParams,
    ) {
        for (((d, &s0), &s1), m0) in dst
            .iter_mut()
            .zip(src0)
            .zip(src1)
            .zip(mask0.chunks_exact(2))
        {
            let m = (i32::from(m0[0]) + i32::from(m0[1]) + 1) >> 1;
            d.write(blend_d16_pixel(s0, s1, m, rp));
        }
    }

    #[inline]
    pub(super) fn blend_d16_row_01<T: D16Output>(
        dst: &mut [MaybeUninit<T>],
        src0: &[CONV_BUF_TYPE],
        src1: &[CONV_BUF_TYPE],
        mask0: &[u8],
        mask1: &[u8],
        rp: D16RoundParams,
    ) {
        for ((((d, &s0), &s1), &m0), &m1) in
            dst.iter_mut().zip(src0).zip(src1).zip(mask0).zip(mask1)
        {
            let m = (i32::from(m0) + i32::from(m1) + 1) >> 1;
            d.write(blend_d16_pixel(s0, s1, m, rp));
        }
    }

    #[inline]
    pub(super) fn blend_d16_disjoint<T: D16Output>(
        mut dst: Plane2DMut<'_, MaybeUninit<T>>,
        src0: Plane2D<'_, CONV_BUF_TYPE>,
        src1: Plane2D<'_, CONV_BUF_TYPE>,
        mask: Plane2D<'_, u8>,
        sub: MaskSubsampling,
        rp: D16RoundParams,
    ) {
        let h = dst.height();
        match sub {
            MaskSubsampling::Sub00 => {
                for i in 0..h {
                    blend_d16_row_00(dst.row_mut(i), src0.row(i), src1.row(i), mask.row(i), rp);
                }
            }
            MaskSubsampling::Sub11 => {
                for i in 0..h {
                    blend_d16_row_11(
                        dst.row_mut(i),
                        src0.row(i),
                        src1.row(i),
                        mask.row(2 * i),
                        mask.row(2 * i + 1),
                        rp,
                    );
                }
            }
            MaskSubsampling::Sub10 => {
                for i in 0..h {
                    blend_d16_row_10(dst.row_mut(i), src0.row(i), src1.row(i), mask.row(i), rp);
                }
            }
            MaskSubsampling::Sub01 => {
                for i in 0..h {
                    blend_d16_row_01(
                        dst.row_mut(i),
                        src0.row(i),
                        src1.row(i),
                        mask.row(2 * i),
                        mask.row(2 * i + 1),
                        rp,
                    );
                }
            }
        }
    }

    #[inline]
    pub(super) fn blend_d16_u16_row_in_place(
        dst: &mut [u16],
        other: Option<&[u16]>,
        dst_is_src0: bool,
        mask0: &[u8],
        mask1: Option<&[u8]>,
        sub: MaskSubsampling,
        rp: D16RoundParams,
    ) {
        let w = dst.len();
        let mut apply = |j: usize, m: i32| {
            let (s0, s1) = match (other, dst_is_src0) {
                (Some(o), true) => (dst[j], o[j]),
                (Some(o), false) => (o[j], dst[j]),
                (None, _) => (dst[j], dst[j]),
            };
            dst[j] = blend_d16_pixel(s0, s1, m, rp);
        };
        match sub {
            MaskSubsampling::Sub00 => {
                for (j, &m) in mask0.iter().enumerate().take(w) {
                    apply(j, i32::from(m));
                }
            }
            MaskSubsampling::Sub11 => {
                let m1 = mask1.expect("sub11 requires two mask rows");
                for (j, (c0, c1)) in mask0
                    .chunks_exact(2)
                    .zip(m1.chunks_exact(2))
                    .enumerate()
                    .take(w)
                {
                    let m = (i32::from(c0[0])
                        + i32::from(c1[0])
                        + i32::from(c0[1])
                        + i32::from(c1[1])
                        + 2)
                        >> 2;
                    apply(j, m);
                }
            }
            MaskSubsampling::Sub10 => {
                for (j, c0) in mask0.chunks_exact(2).enumerate().take(w) {
                    let m = (i32::from(c0[0]) + i32::from(c0[1]) + 1) >> 1;
                    apply(j, m);
                }
            }
            MaskSubsampling::Sub01 => {
                let m1 = mask1.expect("sub01 requires two mask rows");
                for (j, (&a, &b)) in mask0.iter().zip(m1).enumerate().take(w) {
                    let m = (i32::from(a) + i32::from(b) + 1) >> 1;
                    apply(j, m);
                }
            }
        }
    }

    #[inline]
    pub(super) fn blend_d16_u16(
        planes: BlendPlanes<'_, u16>,
        mask: Plane2D<'_, u8>,
        sub: MaskSubsampling,
        rp: D16RoundParams,
    ) {
        match planes {
            BlendPlanes::Disjoint { dst, src0, src1 } => {
                blend_d16_disjoint(dst, src0, src1, mask, sub, rp);
            }
            BlendPlanes::InPlaceSrc0 { mut dst, src1 } => {
                let step = sub.y_step();
                for i in 0..dst.height() {
                    let m1 = (step == 2).then(|| mask.row(2 * i + 1));
                    blend_d16_u16_row_in_place(
                        dst.row_mut(i),
                        Some(src1.row(i)),
                        true,
                        mask.row(i * step),
                        m1,
                        sub,
                        rp,
                    );
                }
            }
            BlendPlanes::InPlaceSrc1 { mut dst, src0 } => {
                let step = sub.y_step();
                for i in 0..dst.height() {
                    let m1 = (step == 2).then(|| mask.row(2 * i + 1));
                    blend_d16_u16_row_in_place(
                        dst.row_mut(i),
                        Some(src0.row(i)),
                        false,
                        mask.row(i * step),
                        m1,
                        sub,
                        rp,
                    );
                }
            }
            BlendPlanes::InPlaceBoth { mut dst } => {
                let step = sub.y_step();
                for i in 0..dst.height() {
                    let m1 = (step == 2).then(|| mask.row(2 * i + 1));
                    blend_d16_u16_row_in_place(
                        dst.row_mut(i),
                        None,
                        true,
                        mask.row(i * step),
                        m1,
                        sub,
                        rp,
                    );
                }
            }
        }
    }

    #[inline]
    fn blend_mask_row_00<T: BlendPixel>(
        dst: &mut [MaybeUninit<T>],
        src0: &[T],
        src1: &[T],
        mask0: &[u8],
    ) {
        for (((d, &s0), &s1), &m) in dst.iter_mut().zip(src0).zip(src1).zip(mask0) {
            d.write(blend_a64_pixel(s0, s1, i32::from(m)));
        }
    }

    #[inline]
    fn blend_mask_row_11<T: BlendPixel>(
        dst: &mut [MaybeUninit<T>],
        src0: &[T],
        src1: &[T],
        mask0: &[u8],
        mask1: &[u8],
    ) {
        for ((((d, &s0), &s1), m0), m1) in dst
            .iter_mut()
            .zip(src0)
            .zip(src1)
            .zip(mask0.chunks_exact(2))
            .zip(mask1.chunks_exact(2))
        {
            let m = (i32::from(m0[0]) + i32::from(m1[0]) + i32::from(m0[1]) + i32::from(m1[1]) + 2)
                >> 2;
            d.write(blend_a64_pixel(s0, s1, m));
        }
    }

    #[inline]
    fn blend_mask_row_10<T: BlendPixel>(
        dst: &mut [MaybeUninit<T>],
        src0: &[T],
        src1: &[T],
        mask0: &[u8],
    ) {
        for (((d, &s0), &s1), m0) in dst
            .iter_mut()
            .zip(src0)
            .zip(src1)
            .zip(mask0.chunks_exact(2))
        {
            let m = (i32::from(m0[0]) + i32::from(m0[1]) + 1) >> 1;
            d.write(blend_a64_pixel(s0, s1, m));
        }
    }

    #[inline]
    fn blend_mask_row_01<T: BlendPixel>(
        dst: &mut [MaybeUninit<T>],
        src0: &[T],
        src1: &[T],
        mask0: &[u8],
        mask1: &[u8],
    ) {
        for ((((d, &s0), &s1), &m0), &m1) in
            dst.iter_mut().zip(src0).zip(src1).zip(mask0).zip(mask1)
        {
            let m = (i32::from(m0) + i32::from(m1) + 1) >> 1;
            d.write(blend_a64_pixel(s0, s1, m));
        }
    }

    #[inline]
    fn blend_mask_row_in_place<T: BlendPixel>(
        dst: &mut [T],
        other: Option<&[T]>,
        dst_is_src0: bool,
        mask0: &[u8],
        mask1: Option<&[u8]>,
        sub: MaskSubsampling,
    ) {
        let w = dst.len();
        let mut apply = |j: usize, m: i32| {
            let (s0, s1) = match (other, dst_is_src0) {
                (Some(o), true) => (dst[j], o[j]),
                (Some(o), false) => (o[j], dst[j]),
                (None, _) => (dst[j], dst[j]),
            };
            dst[j] = blend_a64_pixel(s0, s1, m);
        };
        match sub {
            MaskSubsampling::Sub00 => {
                for (j, &m) in mask0.iter().enumerate().take(w) {
                    apply(j, i32::from(m));
                }
            }
            MaskSubsampling::Sub11 => {
                let m1 = mask1.expect("sub11 requires two mask rows");
                for (j, (c0, c1)) in mask0
                    .chunks_exact(2)
                    .zip(m1.chunks_exact(2))
                    .enumerate()
                    .take(w)
                {
                    let m = (i32::from(c0[0])
                        + i32::from(c1[0])
                        + i32::from(c0[1])
                        + i32::from(c1[1])
                        + 2)
                        >> 2;
                    apply(j, m);
                }
            }
            MaskSubsampling::Sub10 => {
                for (j, c0) in mask0.chunks_exact(2).enumerate().take(w) {
                    let m = (i32::from(c0[0]) + i32::from(c0[1]) + 1) >> 1;
                    apply(j, m);
                }
            }
            MaskSubsampling::Sub01 => {
                let m1 = mask1.expect("sub01 requires two mask rows");
                for (j, (&a, &b)) in mask0.iter().zip(m1).enumerate().take(w) {
                    let m = (i32::from(a) + i32::from(b) + 1) >> 1;
                    apply(j, m);
                }
            }
        }
    }

    #[inline]
    pub(super) fn blend_mask<T: BlendPixel>(
        planes: BlendPlanes<'_, T>,
        mask: Plane2D<'_, u8>,
        sub: MaskSubsampling,
    ) {
        match planes {
            BlendPlanes::Disjoint {
                mut dst,
                src0,
                src1,
            } => {
                let h = dst.height();
                match sub {
                    MaskSubsampling::Sub00 => {
                        for i in 0..h {
                            blend_mask_row_00(
                                dst.row_mut(i),
                                src0.row(i),
                                src1.row(i),
                                mask.row(i),
                            );
                        }
                    }
                    MaskSubsampling::Sub11 => {
                        for i in 0..h {
                            blend_mask_row_11(
                                dst.row_mut(i),
                                src0.row(i),
                                src1.row(i),
                                mask.row(2 * i),
                                mask.row(2 * i + 1),
                            );
                        }
                    }
                    MaskSubsampling::Sub10 => {
                        for i in 0..h {
                            blend_mask_row_10(
                                dst.row_mut(i),
                                src0.row(i),
                                src1.row(i),
                                mask.row(i),
                            );
                        }
                    }
                    MaskSubsampling::Sub01 => {
                        for i in 0..h {
                            blend_mask_row_01(
                                dst.row_mut(i),
                                src0.row(i),
                                src1.row(i),
                                mask.row(2 * i),
                                mask.row(2 * i + 1),
                            );
                        }
                    }
                }
            }
            BlendPlanes::InPlaceSrc0 { mut dst, src1 } => {
                let step = sub.y_step();
                for i in 0..dst.height() {
                    let m1 = (step == 2).then(|| mask.row(2 * i + 1));
                    blend_mask_row_in_place(
                        dst.row_mut(i),
                        Some(src1.row(i)),
                        true,
                        mask.row(i * step),
                        m1,
                        sub,
                    );
                }
            }
            BlendPlanes::InPlaceSrc1 { mut dst, src0 } => {
                let step = sub.y_step();
                for i in 0..dst.height() {
                    let m1 = (step == 2).then(|| mask.row(2 * i + 1));
                    blend_mask_row_in_place(
                        dst.row_mut(i),
                        Some(src0.row(i)),
                        false,
                        mask.row(i * step),
                        m1,
                        sub,
                    );
                }
            }
            BlendPlanes::InPlaceBoth { mut dst } => {
                let step = sub.y_step();
                for i in 0..dst.height() {
                    let m1 = (step == 2).then(|| mask.row(2 * i + 1));
                    blend_mask_row_in_place(
                        dst.row_mut(i),
                        None,
                        true,
                        mask.row(i * step),
                        m1,
                        sub,
                    );
                }
            }
        }
    }
    #[derive(Clone, Copy)]
    pub(super) struct MaskPrep {
        pub w: usize,
        pub h: usize,
        pub mw: usize,
        pub mh: usize,
        pub sub: MaskSubsampling,
        pub rp: D16RoundParams,
    }

    #[inline]
    pub(super) fn prep_d16(
        eq: (bool, bool),
        strides: (u32, u32, u32),
        dims: (i32, i32, i32, i32),
        rounds: (i32, i32),
        bd: Option<i32>,
    ) -> MaskPrep {
        match bd {
            None => validate_lowbd_d16(eq.0, eq.1, strides.0, strides.1, strides.2, dims.0, dims.1),
            Some(_) => {
                validate_highbd_d16(eq.0, eq.1, strides.0, strides.1, strides.2, dims.0, dims.1)
            }
        }
        let sub = MaskSubsampling::from_flags(dims.2, dims.3);
        let (w, h) = (dims.0 as usize, dims.1 as usize);
        let (mw, mh) = sub.mask_dims(w, h);
        MaskPrep {
            w,
            h,
            mw,
            mh,
            sub,
            rp: d16_round_params(rounds.0, rounds.1, bd.unwrap_or(8)),
        }
    }

    #[inline]
    pub(super) fn prep_mask(
        eq: (bool, bool),
        strides: (u32, u32, u32),
        dims: (i32, i32, i32, i32),
        bd: Option<i32>,
    ) -> MaskPrep {
        validate_mask_args(
            eq.0, eq.1, strides.0, strides.1, strides.2, dims.0, dims.1, bd,
        );
        let sub = MaskSubsampling::from_flags(dims.2, dims.3);
        let (w, h) = (dims.0 as usize, dims.1 as usize);
        let (mw, mh) = sub.mask_dims(w, h);
        MaskPrep {
            w,
            h,
            mw,
            mh,
            sub,
            rp: d16_round_params(0, 0, 8),
        }
    }
    #[inline]
    pub(super) fn run_d16_lowbd(
        dst: Plane2DMut<'_, MaybeUninit<u8>>,
        s0: Plane2D<'_, CONV_BUF_TYPE>,
        s1: Plane2D<'_, CONV_BUF_TYPE>,
        mask: Plane2D<'_, u8>,
        p: MaskPrep,
    ) {
        blend_d16_disjoint(dst, s0, s1, mask, p.sub, p.rp);
    }

    #[inline]
    pub(super) fn run_d16_highbd(pl: BlendPlanes<'_, u16>, mask: Plane2D<'_, u8>, p: MaskPrep) {
        blend_d16_u16(pl, mask, p.sub, p.rp);
    }
}

// SAFETY: caller guarantees `conv_params` is valid and readable, `w` and `h`
// are powers of two >= 4, `dst` points to `h` writable (possibly uninitialized)
// rows of `w` `u8` samples at `dst_stride` not aliasing `src0`, `src1`, or
// `mask`, `src0` and `src1` point to `h` initialized readable rows of `w`
// `CONV_BUF_TYPE` values at their strides, and `mask` points to `(h << subh)`
// rows of `(w << subw)` initialized `u8` weights at `mask_stride`.
pub unsafe extern "C-unwind" fn aom_lowbd_blend_a64_d16_mask_c(
    d: *mut u8,
    ds: u32,
    s0: *const CONV_BUF_TYPE,
    s0s: u32,
    s1: *const CONV_BUF_TYPE,
    s1s: u32,
    m: *const u8,
    ms: u32,
    w: i32,
    h: i32,
    sw: i32,
    sh: i32,
    cp: *mut ConvolveParams,
) {
    let eq = (s0.cast() == d.cast_const(), s1.cast() == d.cast_const());
    let p = core::prep_d16(
        eq,
        (ds, s0s, s1s),
        (w, h, sw, sh),
        ((*cp).round_0, (*cp).round_1),
        None,
    );
    let dp = Plane2DMut::from_raw(d.cast(), ds as isize, p.w, p.h);
    let p0 = Plane2D::from_raw(s0, s0s as isize, p.w, p.h);
    let p1 = Plane2D::from_raw(s1, s1s as isize, p.w, p.h);
    let mp = Plane2D::from_raw(m, ms as isize, p.mw, p.mh);
    core::run_d16_lowbd(dp, p0, p1, mp, p);
}

// SAFETY: caller guarantees `conv_params` is valid and readable, `dst_8` is a
// `CONVERT_TO_BYTEPTR`-encoded pointer to a 2-byte-aligned `u16` buffer with
// `h` writable rows of `w` elements at `dst_stride` (initialized if equal to
// `src0` or `src1`, with matching stride), `w` and `h` are positive powers of
// two, `src0` and `src1` point to `h` initialized readable rows of `w`
// `CONV_BUF_TYPE` values, and `mask` points to `(h << subh)` rows of
// `(w << subw)` initialized `u8` weights not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_blend_a64_d16_mask_c(
    d8: *mut u8,
    ds: u32,
    s0: *const CONV_BUF_TYPE,
    s0s: u32,
    s1: *const CONV_BUF_TYPE,
    s1s: u32,
    m: *const u8,
    ms: u32,
    w: i32,
    h: i32,
    sw: i32,
    sh: i32,
    cp: *mut ConvolveParams,
    bd: i32,
) {
    let d = CONVERT_TO_SHORTPTR(d8);
    let r = ((*cp).round_0, (*cp).round_1);
    let p = core::prep_d16(
        (s0 == d, s1 == d),
        (ds, s0s, s1s),
        (w, h, sw, sh),
        r,
        Some(bd),
    );
    let pl = BlendPlanes::from_raw((d, ds), (s0, s0s), (s1, s1s), p.w, p.h);
    let mp = Plane2D::from_raw(m, ms as isize, p.mw, p.mh);
    core::run_d16_highbd(pl, mp, p);
}

// SAFETY: caller guarantees `w` and `h` are positive powers of two, `dst` has
// `h` writable rows of `w` `u8` samples at `dst_stride` (initialized if equal
// to `src0` or `src1`, with matching stride), `src0` and `src1` have `h`
// initialized readable rows of `w` `u8` samples at their strides, and `mask`
// has `(h << subh)` rows of `(w << subw)` initialized `u8` weights not
// overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_blend_a64_mask_c(
    d: *mut u8,
    ds: u32,
    s0: *const u8,
    s0s: u32,
    s1: *const u8,
    s1s: u32,
    m: *const u8,
    ms: u32,
    w: i32,
    h: i32,
    sw: i32,
    sh: i32,
) {
    let p = core::prep_mask((s0 == d, s1 == d), (ds, s0s, s1s), (w, h, sw, sh), None);
    let pl = BlendPlanes::from_raw((d, ds), (s0, s0s), (s1, s1s), p.w, p.h);
    let mp = Plane2D::from_raw(m, ms as isize, p.mw, p.mh);
    core::blend_mask(pl, mp, p.sub);
}

// SAFETY: caller guarantees `dst_8`, `src0_8`, and `src1_8` are
// `CONVERT_TO_BYTEPTR`-encoded pointers to 2-byte-aligned `u16` buffers with
// `h` rows of `w` elements at their strides (`dst` initialized if equal to
// `src0` or `src1`, with matching stride), `w` and `h` are positive powers of
// two, `bd` is 8/10/12, and `mask` has `(h << subh)` rows of `(w << subw)`
// initialized `u8` weights not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_blend_a64_mask_c(
    d8: *mut u8,
    ds: u32,
    s0_8: *const u8,
    s0s: u32,
    s1_8: *const u8,
    s1s: u32,
    m: *const u8,
    ms: u32,
    w: i32,
    h: i32,
    sw: i32,
    sh: i32,
    bd: i32,
) {
    let d = CONVERT_TO_SHORTPTR(d8);
    let s0 = CONVERT_TO_SHORTPTR(s0_8);
    let s1 = CONVERT_TO_SHORTPTR(s1_8);
    let p = core::prep_mask((s0 == d, s1 == d), (ds, s0s, s1s), (w, h, sw, sh), Some(bd));
    let pl = BlendPlanes::from_raw((d, ds), (s0, s0s), (s1, s1s), p.w, p.h);
    let mp = Plane2D::from_raw(m, ms as isize, p.mw, p.mh);
    core::blend_mask(pl, mp, p.sub);
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn blend_mask_all_subsampling_modes_and_in_place() {
        let src0 = [20u8; 16];
        let src1 = [180u8; 16];
        // 8x8 mask where every 2x2 block averages to 32.
        let mut mask = [0u8; 64];
        for r in 0..8 {
            for c in 0..8 {
                mask[r * 8 + c] = if (r + c) % 2 == 0 { 16 } else { 48 };
            }
        }
        for &(subw, subh) in &[(0, 0), (1, 1), (1, 0), (0, 1)] {
            let mut dst = [MaybeUninit::<u8>::uninit(); 16];
            // SAFETY: 4x4 block; mask is 8x8 covering all subsampling modes.
            unsafe {
                aom_blend_a64_mask_c(
                    dst.as_mut_ptr().cast(),
                    4,
                    src0.as_ptr(),
                    4,
                    src1.as_ptr(),
                    4,
                    mask.as_ptr(),
                    8,
                    4,
                    4,
                    subw,
                    subh,
                );
            }
            let mut in_place = src0;
            // SAFETY: `dst == src0` with matching stride 4.
            unsafe {
                aom_blend_a64_mask_c(
                    in_place.as_mut_ptr(),
                    4,
                    in_place.as_ptr(),
                    4,
                    src1.as_ptr(),
                    4,
                    mask.as_ptr(),
                    8,
                    4,
                    4,
                    subw,
                    subh,
                );
            }
            for i in 0..16 {
                // SAFETY: initialized above.
                let val = unsafe { dst[i].assume_init() };
                assert_eq!(val, in_place[i]);
                if subw != 0 || subh != 0 {
                    // Average of {16, 48} is 32 -> midpoint of 20 and 180 = 100.
                    assert_eq!(val, 100);
                }
            }
        }
    }

    #[test]
    fn blend_d16_lowbd_and_highbd_core_under_miri() {
        // SAFETY: zeroed `ConvolveParams` is valid for `round_0`/`round_1`.
        let mut cp: ConvolveParams = unsafe { ::core::mem::zeroed() };
        cp.round_0 = 3;
        cp.round_1 = 7;

        let rp8 = core::d16_round_params(cp.round_0, cp.round_1, 8);
        let s0_val = (rp8.round_offset + (100 << rp8.round_bits)) as u16;
        let s1_val = (rp8.round_offset + (200 << rp8.round_bits)) as u16;
        let src0 = [s0_val; 16];
        let src1 = [s1_val; 16];
        let mask = [32u8; 64];

        let mut dst8 = [MaybeUninit::<u8>::uninit(); 16];
        // SAFETY: 4x4 disjoint buffers and valid `cp`.
        unsafe {
            aom_lowbd_blend_a64_d16_mask_c(
                dst8.as_mut_ptr().cast(),
                4,
                src0.as_ptr(),
                4,
                src1.as_ptr(),
                4,
                mask.as_ptr(),
                8,
                4,
                4,
                1,
                1,
                &raw mut cp,
            );
        }
        for slot in &dst8 {
            // SAFETY: initialized above.
            assert_eq!(unsafe { slot.assume_init() }, 150);
        }

        // Highbd 10-bit safe row kernels (disjoint + in-place, Miri-safe).
        let rp10 = core::d16_round_params(3, 7, 10);
        let h0 = [(rp10.round_offset + (600 << rp10.round_bits)) as u16; 4];
        let h1 = [(rp10.round_offset + (1000 << rp10.round_bits)) as u16; 4];
        let mut dst16 = [MaybeUninit::<u16>::uninit(); 4];
        core::blend_d16_row_10(&mut dst16, &h0, &h1, &mask[..8], rp10);
        for slot in &dst16 {
            // SAFETY: initialized above.
            assert_eq!(unsafe { slot.assume_init() }, 800);
        }

        let mut in_place16 = h0;
        core::blend_d16_u16_row_in_place(
            &mut in_place16,
            Some(&h1),
            true,
            &mask[..4],
            Some(&mask[8..12]),
            core::MaskSubsampling::Sub01,
            rp10,
        );
        assert_eq!(in_place16, [800u16; 4]);
    }
}
