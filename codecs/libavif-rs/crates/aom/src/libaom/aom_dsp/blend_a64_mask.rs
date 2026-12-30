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

use ::core::mem::MaybeUninit;

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::platform::c_assert;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use ::core::mem::MaybeUninit;

    use crate::aom_dsp::aom_dsp_common::{clip_pixel, negative_to_zero};
    use crate::aom_dsp::blend_a64_hmask::core::{blend_a64_pixel, BlendPixel};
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
    pub(super) fn validate_lowbd_d16_dims(w: i32, h: i32) {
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
    pub(super) fn validate_highbd_d16_dims(w: i32, h: i32) {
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
    pub(super) fn validate_mask_dims(w: i32, h: i32, bd: Option<i32>) {
        if let Some(bd) = bd {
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
    }

    // ---- Row helpers for d16 blend (disjoint output) ----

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

    // ---- Row helpers for 8-bit / highbd direct pixel blend ----

    #[inline]
    pub(super) fn blend_mask_row_00<T: BlendPixel>(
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
    pub(super) fn blend_mask_row_11<T: BlendPixel>(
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
    pub(super) fn blend_mask_row_10<T: BlendPixel>(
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
    pub(super) fn blend_mask_row_01<T: BlendPixel>(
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
    pub(super) fn blend_mask_row_in_place<T: BlendPixel>(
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
}

macro_rules! dispatch_d16_disjoint_rows {
    ($T:ty, $dst:expr, $dst_stride:expr, $src0:expr, $src0_stride:expr, $src1:expr, $src1_stride:expr, $mask:expr, $mask_stride:expr, $w:expr, $h:expr, $sub:expr, $rp:expr) => {{
        let dst_stride = $dst_stride as usize;
        let src0_stride = $src0_stride as usize;
        let src1_stride = $src1_stride as usize;
        let mask_stride = $mask_stride as usize;
        match $sub {
            core::MaskSubsampling::Sub00 => {
                for i in 0..$h {
                    let d = ::core::slice::from_raw_parts_mut(
                        $dst.add(i * dst_stride).cast::<MaybeUninit<$T>>(),
                        $w,
                    );
                    let s0 = ::core::slice::from_raw_parts($src0.add(i * src0_stride), $w);
                    let s1 = ::core::slice::from_raw_parts($src1.add(i * src1_stride), $w);
                    let m0 = ::core::slice::from_raw_parts($mask.add(i * mask_stride), $w);
                    core::blend_d16_row_00(d, s0, s1, m0, $rp);
                }
            }
            core::MaskSubsampling::Sub11 => {
                for i in 0..$h {
                    let d = ::core::slice::from_raw_parts_mut(
                        $dst.add(i * dst_stride).cast::<MaybeUninit<$T>>(),
                        $w,
                    );
                    let s0 = ::core::slice::from_raw_parts($src0.add(i * src0_stride), $w);
                    let s1 = ::core::slice::from_raw_parts($src1.add(i * src1_stride), $w);
                    let m0 =
                        ::core::slice::from_raw_parts($mask.add((2 * i) * mask_stride), 2 * $w);
                    let m1 =
                        ::core::slice::from_raw_parts($mask.add((2 * i + 1) * mask_stride), 2 * $w);
                    core::blend_d16_row_11(d, s0, s1, m0, m1, $rp);
                }
            }
            core::MaskSubsampling::Sub10 => {
                for i in 0..$h {
                    let d = ::core::slice::from_raw_parts_mut(
                        $dst.add(i * dst_stride).cast::<MaybeUninit<$T>>(),
                        $w,
                    );
                    let s0 = ::core::slice::from_raw_parts($src0.add(i * src0_stride), $w);
                    let s1 = ::core::slice::from_raw_parts($src1.add(i * src1_stride), $w);
                    let m0 = ::core::slice::from_raw_parts($mask.add(i * mask_stride), 2 * $w);
                    core::blend_d16_row_10(d, s0, s1, m0, $rp);
                }
            }
            core::MaskSubsampling::Sub01 => {
                for i in 0..$h {
                    let d = ::core::slice::from_raw_parts_mut(
                        $dst.add(i * dst_stride).cast::<MaybeUninit<$T>>(),
                        $w,
                    );
                    let s0 = ::core::slice::from_raw_parts($src0.add(i * src0_stride), $w);
                    let s1 = ::core::slice::from_raw_parts($src1.add(i * src1_stride), $w);
                    let m0 = ::core::slice::from_raw_parts($mask.add((2 * i) * mask_stride), $w);
                    let m1 =
                        ::core::slice::from_raw_parts($mask.add((2 * i + 1) * mask_stride), $w);
                    core::blend_d16_row_01(d, s0, s1, m0, m1, $rp);
                }
            }
        }
    }};
}

macro_rules! dispatch_blend_mask_rows {
    ($T:ty, $dst:expr, $dst_stride:expr, $src0:expr, $src0_stride:expr, $src1:expr, $src1_stride:expr, $mask:expr, $mask_stride:expr, $w:expr, $h:expr, $sub:expr) => {{
        let dst_stride = $dst_stride as usize;
        let src0_stride = $src0_stride as usize;
        let src1_stride = $src1_stride as usize;
        let mask_stride = $mask_stride as usize;
        let eq0 = $src0 == $dst.cast_const();
        let eq1 = $src1 == $dst.cast_const();
        if !eq0 && !eq1 {
            match $sub {
                core::MaskSubsampling::Sub00 => {
                    for i in 0..$h {
                        let d = ::core::slice::from_raw_parts_mut(
                            $dst.add(i * dst_stride).cast::<MaybeUninit<$T>>(),
                            $w,
                        );
                        let s0 = ::core::slice::from_raw_parts($src0.add(i * src0_stride), $w);
                        let s1 = ::core::slice::from_raw_parts($src1.add(i * src1_stride), $w);
                        let m0 = ::core::slice::from_raw_parts($mask.add(i * mask_stride), $w);
                        core::blend_mask_row_00(d, s0, s1, m0);
                    }
                }
                core::MaskSubsampling::Sub11 => {
                    for i in 0..$h {
                        let d = ::core::slice::from_raw_parts_mut(
                            $dst.add(i * dst_stride).cast::<MaybeUninit<$T>>(),
                            $w,
                        );
                        let s0 = ::core::slice::from_raw_parts($src0.add(i * src0_stride), $w);
                        let s1 = ::core::slice::from_raw_parts($src1.add(i * src1_stride), $w);
                        let m0 =
                            ::core::slice::from_raw_parts($mask.add((2 * i) * mask_stride), 2 * $w);
                        let m1 = ::core::slice::from_raw_parts(
                            $mask.add((2 * i + 1) * mask_stride),
                            2 * $w,
                        );
                        core::blend_mask_row_11(d, s0, s1, m0, m1);
                    }
                }
                core::MaskSubsampling::Sub10 => {
                    for i in 0..$h {
                        let d = ::core::slice::from_raw_parts_mut(
                            $dst.add(i * dst_stride).cast::<MaybeUninit<$T>>(),
                            $w,
                        );
                        let s0 = ::core::slice::from_raw_parts($src0.add(i * src0_stride), $w);
                        let s1 = ::core::slice::from_raw_parts($src1.add(i * src1_stride), $w);
                        let m0 = ::core::slice::from_raw_parts($mask.add(i * mask_stride), 2 * $w);
                        core::blend_mask_row_10(d, s0, s1, m0);
                    }
                }
                core::MaskSubsampling::Sub01 => {
                    for i in 0..$h {
                        let d = ::core::slice::from_raw_parts_mut(
                            $dst.add(i * dst_stride).cast::<MaybeUninit<$T>>(),
                            $w,
                        );
                        let s0 = ::core::slice::from_raw_parts($src0.add(i * src0_stride), $w);
                        let s1 = ::core::slice::from_raw_parts($src1.add(i * src1_stride), $w);
                        let m0 =
                            ::core::slice::from_raw_parts($mask.add((2 * i) * mask_stride), $w);
                        let m1 =
                            ::core::slice::from_raw_parts($mask.add((2 * i + 1) * mask_stride), $w);
                        core::blend_mask_row_01(d, s0, s1, m0, m1);
                    }
                }
            }
        } else {
            let mask_w = match $sub {
                core::MaskSubsampling::Sub11 | core::MaskSubsampling::Sub10 => 2 * $w,
                core::MaskSubsampling::Sub00 | core::MaskSubsampling::Sub01 => $w,
            };
            let mask_y_step = match $sub {
                core::MaskSubsampling::Sub11 | core::MaskSubsampling::Sub01 => 2,
                core::MaskSubsampling::Sub00 | core::MaskSubsampling::Sub10 => 1,
            };
            for i in 0..$h {
                let d = ::core::slice::from_raw_parts_mut($dst.add(i * dst_stride), $w);
                let other = match (eq0, eq1) {
                    (true, false) => Some(::core::slice::from_raw_parts(
                        $src1.add(i * src1_stride),
                        $w,
                    )),
                    (false, true) => Some(::core::slice::from_raw_parts(
                        $src0.add(i * src0_stride),
                        $w,
                    )),
                    _ => None,
                };
                let m0 = ::core::slice::from_raw_parts(
                    $mask.add((i * mask_y_step) * mask_stride),
                    mask_w,
                );
                let m1 = if mask_y_step == 2 {
                    Some(::core::slice::from_raw_parts(
                        $mask.add((i * 2 + 1) * mask_stride),
                        mask_w,
                    ))
                } else {
                    None
                };
                core::blend_mask_row_in_place(d, other, eq0, m0, m1, $sub);
            }
        }
    }};
}

// SAFETY: caller guarantees `conv_params` is valid and readable, `w` and `h`
// are powers of two >= 4, `dst` points to `h` writable (possibly uninitialized)
// rows of `w` `u8` samples at `dst_stride` not aliasing `src0`, `src1`, or
// `mask`, `src0` and `src1` point to `h` initialized readable rows of `w`
// `CONV_BUF_TYPE` values at their strides, and `mask` points to `(h << subh)`
// rows of `(w << subw)` initialized `u8` weights at `mask_stride`.
pub unsafe extern "C-unwind" fn aom_lowbd_blend_a64_d16_mask_c(
    dst: *mut u8,
    dst_stride: u32,
    src0: *const CONV_BUF_TYPE,
    src0_stride: u32,
    src1: *const CONV_BUF_TYPE,
    src1_stride: u32,
    mask: *const u8,
    mask_stride: u32,
    w: i32,
    h: i32,
    subw: i32,
    subh: i32,
    conv_params: *mut ConvolveParams,
) {
    let round_0 = *(&raw const (*conv_params).round_0);
    let round_1 = *(&raw const (*conv_params).round_1);
    let rp = core::d16_round_params(round_0, round_1, 8);
    c_assert!(
        src0.cast::<::core::ffi::c_void>() != dst.cast::<::core::ffi::c_void>()
            || src0_stride == dst_stride,
        c"IMPLIES((void *)src0 == dst, src0_stride == dst_stride)",
        c"upstream/aom/aom_dsp/blend_a64_mask.c",
        49,
        c"aom_lowbd_blend_a64_d16_mask_c"
    );
    c_assert!(
        src1.cast::<::core::ffi::c_void>() != dst.cast::<::core::ffi::c_void>()
            || src1_stride == dst_stride,
        c"IMPLIES((void *)src1 == dst, src1_stride == dst_stride)",
        c"upstream/aom/aom_dsp/blend_a64_mask.c",
        50,
        c"aom_lowbd_blend_a64_d16_mask_c"
    );
    core::validate_lowbd_d16_dims(w, h);
    let sub = core::MaskSubsampling::from_flags(subw, subh);
    dispatch_d16_disjoint_rows!(
        u8,
        dst,
        dst_stride,
        src0,
        src0_stride,
        src1,
        src1_stride,
        mask,
        mask_stride,
        w as usize,
        h as usize,
        sub,
        rp
    );
}

// SAFETY: caller guarantees `conv_params` is valid and readable, `dst_8` is a
// `CONVERT_TO_BYTEPTR`-encoded pointer to a 2-byte-aligned `u16` buffer with
// `h` writable rows of `w` elements at `dst_stride` (initialized if equal to
// `src0` or `src1`, with matching stride), `w` and `h` are positive powers of
// two, `src0` and `src1` point to `h` initialized readable rows of `w`
// `CONV_BUF_TYPE` values, and `mask` points to `(h << subh)` rows of
// `(w << subw)` initialized `u8` weights not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_blend_a64_d16_mask_c(
    dst_8: *mut u8,
    dst_stride: u32,
    src0: *const CONV_BUF_TYPE,
    src0_stride: u32,
    src1: *const CONV_BUF_TYPE,
    src1_stride: u32,
    mask: *const u8,
    mask_stride: u32,
    w: i32,
    h: i32,
    subw: i32,
    subh: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let round_0 = *(&raw const (*conv_params).round_0);
    let round_1 = *(&raw const (*conv_params).round_1);
    let rp = core::d16_round_params(round_0, round_1, bd);
    let dst = CONVERT_TO_SHORTPTR(dst_8);
    c_assert!(
        src0 != dst.cast_const() || src0_stride == dst_stride,
        c"IMPLIES(src0 == dst, src0_stride == dst_stride)",
        c"upstream/aom/aom_dsp/blend_a64_mask.c",
        136,
        c"aom_highbd_blend_a64_d16_mask_c"
    );
    c_assert!(
        src1 != dst.cast_const() || src1_stride == dst_stride,
        c"IMPLIES(src1 == dst, src1_stride == dst_stride)",
        c"upstream/aom/aom_dsp/blend_a64_mask.c",
        137,
        c"aom_highbd_blend_a64_d16_mask_c"
    );
    core::validate_highbd_d16_dims(w, h);
    let sub = core::MaskSubsampling::from_flags(subw, subh);
    let w_usize = w as usize;
    let h_usize = h as usize;
    let eq0 = src0 == dst.cast_const();
    let eq1 = src1 == dst.cast_const();
    if !eq0 && !eq1 {
        dispatch_d16_disjoint_rows!(
            u16,
            dst,
            dst_stride,
            src0,
            src0_stride,
            src1,
            src1_stride,
            mask,
            mask_stride,
            w_usize,
            h_usize,
            sub,
            rp
        );
        return;
    }
    let dst_stride = dst_stride as usize;
    let src0_stride = src0_stride as usize;
    let src1_stride = src1_stride as usize;
    let mask_stride = mask_stride as usize;
    let mask_w = match sub {
        core::MaskSubsampling::Sub11 | core::MaskSubsampling::Sub10 => 2 * w_usize,
        core::MaskSubsampling::Sub00 | core::MaskSubsampling::Sub01 => w_usize,
    };
    let mask_y_step = match sub {
        core::MaskSubsampling::Sub11 | core::MaskSubsampling::Sub01 => 2,
        core::MaskSubsampling::Sub00 | core::MaskSubsampling::Sub10 => 1,
    };
    for i in 0..h_usize {
        let d = ::core::slice::from_raw_parts_mut(dst.add(i * dst_stride), w_usize);
        let other = match (eq0, eq1) {
            (true, false) => Some(::core::slice::from_raw_parts(
                src1.add(i * src1_stride),
                w_usize,
            )),
            (false, true) => Some(::core::slice::from_raw_parts(
                src0.add(i * src0_stride),
                w_usize,
            )),
            _ => None,
        };
        let m0 = ::core::slice::from_raw_parts(mask.add((i * mask_y_step) * mask_stride), mask_w);
        let m1 = if mask_y_step == 2 {
            Some(::core::slice::from_raw_parts(
                mask.add((i * 2 + 1) * mask_stride),
                mask_w,
            ))
        } else {
            None
        };
        core::blend_d16_u16_row_in_place(d, other, eq0, m0, m1, sub, rp);
    }
}

// SAFETY: caller guarantees `w` and `h` are positive powers of two, `dst` has
// `h` writable rows of `w` `u8` samples at `dst_stride` (initialized if equal
// to `src0` or `src1`, with matching stride), `src0` and `src1` have `h`
// initialized readable rows of `w` `u8` samples at their strides, and `mask`
// has `(h << subh)` rows of `(w << subw)` initialized `u8` weights not
// overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_blend_a64_mask_c(
    dst: *mut u8,
    dst_stride: u32,
    src0: *const u8,
    src0_stride: u32,
    src1: *const u8,
    src1_stride: u32,
    mask: *const u8,
    mask_stride: u32,
    w: i32,
    h: i32,
    subw: i32,
    subh: i32,
) {
    c_assert!(
        src0 != dst.cast_const() || src0_stride == dst_stride,
        c"IMPLIES(src0 == dst, src0_stride == dst_stride)",
        c"upstream/aom/aom_dsp/blend_a64_mask.c",
        236,
        c"aom_blend_a64_mask_c"
    );
    c_assert!(
        src1 != dst.cast_const() || src1_stride == dst_stride,
        c"IMPLIES(src1 == dst, src1_stride == dst_stride)",
        c"upstream/aom/aom_dsp/blend_a64_mask.c",
        237,
        c"aom_blend_a64_mask_c"
    );
    core::validate_mask_dims(w, h, None);
    let sub = core::MaskSubsampling::from_flags(subw, subh);
    dispatch_blend_mask_rows!(
        u8,
        dst,
        dst_stride,
        src0,
        src0_stride,
        src1,
        src1_stride,
        mask,
        mask_stride,
        w as usize,
        h as usize,
        sub
    );
}

// SAFETY: caller guarantees `dst_8`, `src0_8`, and `src1_8` are
// `CONVERT_TO_BYTEPTR`-encoded pointers to 2-byte-aligned `u16` buffers with
// `h` rows of `w` elements at their strides (`dst` initialized if equal to
// `src0` or `src1`, with matching stride), `w` and `h` are positive powers of
// two, `bd` is 8/10/12, and `mask` has `(h << subh)` rows of `(w << subw)`
// initialized `u8` weights not overlapping `dst`.
pub unsafe extern "C-unwind" fn aom_highbd_blend_a64_mask_c(
    dst_8: *mut u8,
    dst_stride: u32,
    src0_8: *const u8,
    src0_stride: u32,
    src1_8: *const u8,
    src1_stride: u32,
    mask: *const u8,
    mask_stride: u32,
    w: i32,
    h: i32,
    subw: i32,
    subh: i32,
    bd: i32,
) {
    let dst = CONVERT_TO_SHORTPTR(dst_8);
    let src0 = CONVERT_TO_SHORTPTR(src0_8).cast_const();
    let src1 = CONVERT_TO_SHORTPTR(src1_8).cast_const();
    c_assert!(
        src0 != dst.cast_const() || src0_stride == dst_stride,
        c"IMPLIES(src0 == dst, src0_stride == dst_stride)",
        c"upstream/aom/aom_dsp/blend_a64_mask.c",
        298,
        c"aom_highbd_blend_a64_mask_c"
    );
    c_assert!(
        src1 != dst.cast_const() || src1_stride == dst_stride,
        c"IMPLIES(src1 == dst, src1_stride == dst_stride)",
        c"upstream/aom/aom_dsp/blend_a64_mask.c",
        299,
        c"aom_highbd_blend_a64_mask_c"
    );
    core::validate_mask_dims(w, h, Some(bd));
    let sub = core::MaskSubsampling::from_flags(subw, subh);
    dispatch_blend_mask_rows!(
        u16,
        dst,
        dst_stride,
        src0,
        src0_stride,
        src1,
        src1_stride,
        mask,
        mask_stride,
        w as usize,
        h as usize,
        sub
    );
}

#[cfg(test)]
mod tests {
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
