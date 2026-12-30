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

// Ported from upstream/aom/aom_dsp/sad.c.
// Safe Rust cores with minimal `extern "C-unwind"` RTCD shims.

use crate::aom_dsp::variance::Plane2D;
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;

#[forbid(unsafe_code)]
mod core_impl {
    use super::Plane2D;

    #[inline]
    pub(super) fn sad_u8<const W: usize, const H: usize>(
        a: Plane2D<'_, u8>,
        b: Plane2D<'_, u8>,
    ) -> u32 {
        let mut sad = 0u32;
        for y in 0..H {
            let ar = &a.row(y)[..W];
            let br = &b.row(y)[..W];
            for x in 0..W {
                sad = sad.wrapping_add(ar[x].abs_diff(br[x]) as u32);
            }
        }
        sad
    }

    #[inline]
    pub(super) fn sad_avg_u8<const W: usize, const H: usize>(
        src: Plane2D<'_, u8>,
        ref_plane: Plane2D<'_, u8>,
        second_pred: &[u8],
    ) -> u32 {
        let mut sad = 0u32;
        for y in 0..H {
            let sr = &src.row(y)[..W];
            let rr = &ref_plane.row(y)[..W];
            let sp = &second_pred[y * W..(y + 1) * W];
            for x in 0..W {
                let comp = ((sp[x] as i32 + rr[x] as i32 + 1) >> 1) as u8;
                sad = sad.wrapping_add(sr[x].abs_diff(comp) as u32);
            }
        }
        sad
    }

    #[inline]
    pub(super) fn sad_4d_u8<const W: usize, const H: usize>(
        src: Plane2D<'_, u8>,
        refs: [Plane2D<'_, u8>; 4],
    ) -> [u32; 4] {
        [
            sad_u8::<W, H>(src, refs[0]),
            sad_u8::<W, H>(src, refs[1]),
            sad_u8::<W, H>(src, refs[2]),
            sad_u8::<W, H>(src, refs[3]),
        ]
    }

    #[inline]
    pub(super) fn sad_skip_4d_u8<const W: usize, const HALF_H: usize>(
        src: Plane2D<'_, u8>,
        refs: [Plane2D<'_, u8>; 4],
    ) -> [u32; 4] {
        [
            sad_u8::<W, HALF_H>(src, refs[0]).wrapping_mul(2),
            sad_u8::<W, HALF_H>(src, refs[1]).wrapping_mul(2),
            sad_u8::<W, HALF_H>(src, refs[2]).wrapping_mul(2),
            sad_u8::<W, HALF_H>(src, refs[3]).wrapping_mul(2),
        ]
    }

    #[inline]
    pub(super) fn sad_u16<const W: usize, const H: usize>(
        a: Plane2D<'_, u16>,
        b: Plane2D<'_, u16>,
    ) -> u32 {
        let mut sad = 0u32;
        for y in 0..H {
            let ar = &a.row(y)[..W];
            let br = &b.row(y)[..W];
            for x in 0..W {
                sad = sad.wrapping_add(ar[x].abs_diff(br[x]) as u32);
            }
        }
        sad
    }

    #[inline]
    pub(super) fn sad_avg_u16<const W: usize, const H: usize>(
        src: Plane2D<'_, u16>,
        ref_plane: Plane2D<'_, u16>,
        second_pred: &[u16],
    ) -> u32 {
        let mut sad = 0u32;
        for y in 0..H {
            let sr = &src.row(y)[..W];
            let rr = &ref_plane.row(y)[..W];
            let sp = &second_pred[y * W..(y + 1) * W];
            for x in 0..W {
                let comp = ((sp[x] as i32 + rr[x] as i32 + 1) >> 1) as u16;
                sad = sad.wrapping_add(sr[x].abs_diff(comp) as u32);
            }
        }
        sad
    }

    #[inline]
    pub(super) fn sad_4d_u16<const W: usize, const H: usize>(
        src: Plane2D<'_, u16>,
        refs: [Plane2D<'_, u16>; 4],
    ) -> [u32; 4] {
        [
            sad_u16::<W, H>(src, refs[0]),
            sad_u16::<W, H>(src, refs[1]),
            sad_u16::<W, H>(src, refs[2]),
            sad_u16::<W, H>(src, refs[3]),
        ]
    }

    #[inline]
    pub(super) fn sad_skip_4d_u16<const W: usize, const HALF_H: usize>(
        src: Plane2D<'_, u16>,
        refs: [Plane2D<'_, u16>; 4],
    ) -> [u32; 4] {
        [
            sad_u16::<W, HALF_H>(src, refs[0]).wrapping_mul(2),
            sad_u16::<W, HALF_H>(src, refs[1]).wrapping_mul(2),
            sad_u16::<W, HALF_H>(src, refs[2]).wrapping_mul(2),
            sad_u16::<W, HALF_H>(src, refs[3]).wrapping_mul(2),
        ]
    }
}

macro_rules! define_sad_lbd {
    ($(($sad_fn:ident, $sad_4d_fn:ident, $sad_3d_fn:ident, $w:expr, $h:expr)),* $(,)?) => {
        $(
            // SAFETY: caller guarantees `src` and `ref_0` point to valid `$w x $h`
            // strided byte buffers.
            pub unsafe extern "C-unwind" fn $sad_fn(
                src: *const u8,
                src_stride: i32,
                ref_0: *const u8,
                ref_stride: i32,
            ) -> u32 {
                let ps = Plane2D::from_raw(src, src_stride as isize, $w, $h);
                let pr = Plane2D::from_raw(ref_0, ref_stride as isize, $w, $h);
                core_impl::sad_u8::<$w, $h>(ps, pr)
            }

            // SAFETY: caller guarantees `src` points to a `$w x $h` strided byte buffer,
            // `ref_array` points to 4 pointers each covering a `$w x $h` strided byte buffer,
            // and `sad_array` points to 4 writable `u32` elements.
            pub unsafe extern "C-unwind" fn $sad_4d_fn(
                src: *const u8,
                src_stride: i32,
                ref_array: *const *const u8,
                ref_stride: i32,
                sad_array: *mut u32,
            ) {
                let ps = Plane2D::from_raw(src, src_stride as isize, $w, $h);
                let rstride = ref_stride as isize;
                let refs = [
                    Plane2D::from_raw(*ref_array.add(0), rstride, $w, $h),
                    Plane2D::from_raw(*ref_array.add(1), rstride, $w, $h),
                    Plane2D::from_raw(*ref_array.add(2), rstride, $w, $h),
                    Plane2D::from_raw(*ref_array.add(3), rstride, $w, $h),
                ];
                let out = core_impl::sad_4d_u8::<$w, $h>(ps, refs);
                for i in 0..4 {
                    sad_array.add(i).write(out[i]);
                }
            }

            // SAFETY: delegates directly to `$sad_4d_fn` (matching the prior translated C
            // implementation); caller guarantees the same 4-entry `ref_array` and `sad_array`
            // preconditions.
            pub unsafe extern "C-unwind" fn $sad_3d_fn(
                src: *const u8,
                src_stride: i32,
                ref_array: *const *const u8,
                ref_stride: i32,
                sad_array: *mut u32,
            ) {
                $sad_4d_fn(src, src_stride, ref_array, ref_stride, sad_array);
            }
        )*
    };
}

macro_rules! define_sad_avg_lbd {
    ($(($sad_avg_fn:ident, $w:expr, $h:expr)),* $(,)?) => {
        $(
            // SAFETY: caller guarantees `src` and `ref_0` point to valid `$w x $h`
            // strided byte buffers and `second_pred` points to `$w * $h` readable bytes.
            pub unsafe extern "C-unwind" fn $sad_avg_fn(
                src: *const u8,
                src_stride: i32,
                ref_0: *const u8,
                ref_stride: i32,
                second_pred: *const u8,
            ) -> u32 {
                let ps = Plane2D::from_raw(src, src_stride as isize, $w, $h);
                let pr = Plane2D::from_raw(ref_0, ref_stride as isize, $w, $h);
                let sp = core::slice::from_raw_parts(second_pred, $w * $h);
                core_impl::sad_avg_u8::<$w, $h>(ps, pr, sp)
            }
        )*
    };
}

macro_rules! define_sad_skip_lbd {
    ($(($sad_skip_fn:ident, $sad_skip_4d_fn:ident, $w:expr, $half_h:expr)),* $(,)?) => {
        $(
            // SAFETY: caller guarantees `src` and `ref_0` point to valid strided byte
            // buffers covering `$half_h` even rows at double stride (`2 * stride`).
            pub unsafe extern "C-unwind" fn $sad_skip_fn(
                src: *const u8,
                src_stride: i32,
                ref_0: *const u8,
                ref_stride: i32,
            ) -> u32 {
                let ps = Plane2D::from_raw(src, (src_stride as isize) * 2, $w, $half_h);
                let pr = Plane2D::from_raw(ref_0, (ref_stride as isize) * 2, $w, $half_h);
                core_impl::sad_u8::<$w, $half_h>(ps, pr).wrapping_mul(2)
            }

            // SAFETY: caller guarantees `src` and the 4 entries of `ref_array` point to
            // valid strided byte buffers covering `$half_h` even rows at double stride,
            // and `sad_array` points to 4 writable `u32` elements.
            pub unsafe extern "C-unwind" fn $sad_skip_4d_fn(
                src: *const u8,
                src_stride: i32,
                ref_array: *const *const u8,
                ref_stride: i32,
                sad_array: *mut u32,
            ) {
                let ps = Plane2D::from_raw(src, (src_stride as isize) * 2, $w, $half_h);
                let rstride = (ref_stride as isize) * 2;
                let refs = [
                    Plane2D::from_raw(*ref_array.add(0), rstride, $w, $half_h),
                    Plane2D::from_raw(*ref_array.add(1), rstride, $w, $half_h),
                    Plane2D::from_raw(*ref_array.add(2), rstride, $w, $half_h),
                    Plane2D::from_raw(*ref_array.add(3), rstride, $w, $half_h),
                ];
                let out = core_impl::sad_skip_4d_u8::<$w, $half_h>(ps, refs);
                for i in 0..4 {
                    sad_array.add(i).write(out[i]);
                }
            }
        )*
    };
}

macro_rules! define_sad_hbd {
    ($(($highbd_sad_fn:ident, $highbd_sad_4d_fn:ident, $highbd_sad_3d_fn:ident, $w:expr, $h:expr)),* $(,)?) => {
        $(
            // SAFETY: caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR`
            // high-bitdepth handles covering `$w x $h` `u16` samples at their strides.
            pub unsafe extern "C-unwind" fn $highbd_sad_fn(
                src: *const u8,
                src_stride: i32,
                ref_0: *const u8,
                ref_stride: i32,
            ) -> u32 {
                let ps = Plane2D::from_raw(CONVERT_TO_SHORTPTR(src), src_stride as isize, $w, $h);
                let pr = Plane2D::from_raw(CONVERT_TO_SHORTPTR(ref_0), ref_stride as isize, $w, $h);
                core_impl::sad_u16::<$w, $h>(ps, pr)
            }

            // SAFETY: caller guarantees `src` and the 4 entries of `ref_array` are valid
            // `CONVERT_TO_BYTEPTR` handles covering `$w x $h` `u16`s, and `sad_array`
            // points to 4 writable `u32` elements.
            pub unsafe extern "C-unwind" fn $highbd_sad_4d_fn(
                src: *const u8,
                src_stride: i32,
                ref_array: *const *const u8,
                ref_stride: i32,
                sad_array: *mut u32,
            ) {
                let ps = Plane2D::from_raw(CONVERT_TO_SHORTPTR(src), src_stride as isize, $w, $h);
                let rstride = ref_stride as isize;
                let refs = [
                    Plane2D::from_raw(CONVERT_TO_SHORTPTR(*ref_array.add(0)), rstride, $w, $h),
                    Plane2D::from_raw(CONVERT_TO_SHORTPTR(*ref_array.add(1)), rstride, $w, $h),
                    Plane2D::from_raw(CONVERT_TO_SHORTPTR(*ref_array.add(2)), rstride, $w, $h),
                    Plane2D::from_raw(CONVERT_TO_SHORTPTR(*ref_array.add(3)), rstride, $w, $h),
                ];
                let out = core_impl::sad_4d_u16::<$w, $h>(ps, refs);
                for i in 0..4 {
                    sad_array.add(i).write(out[i]);
                }
            }

            // SAFETY: delegates directly to `$highbd_sad_4d_fn` (matching the prior translated C
            // implementation); caller guarantees the same 4-entry `ref_array` and `sad_array`
            // preconditions.
            pub unsafe extern "C-unwind" fn $highbd_sad_3d_fn(
                src: *const u8,
                src_stride: i32,
                ref_array: *const *const u8,
                ref_stride: i32,
                sad_array: *mut u32,
            ) {
                $highbd_sad_4d_fn(src, src_stride, ref_array, ref_stride, sad_array);
            }
        )*
    };
}

macro_rules! define_sad_avg_hbd {
    ($(($highbd_sad_avg_fn:ident, $w:expr, $h:expr)),* $(,)?) => {
        $(
            // SAFETY: caller guarantees `src`, `ref_0`, and `second_pred` are valid
            // `CONVERT_TO_BYTEPTR` high-bitdepth handles covering `$w x $h` `u16` samples.
            pub unsafe extern "C-unwind" fn $highbd_sad_avg_fn(
                src: *const u8,
                src_stride: i32,
                ref_0: *const u8,
                ref_stride: i32,
                second_pred: *const u8,
            ) -> u32 {
                let ps = Plane2D::from_raw(CONVERT_TO_SHORTPTR(src), src_stride as isize, $w, $h);
                let pr = Plane2D::from_raw(CONVERT_TO_SHORTPTR(ref_0), ref_stride as isize, $w, $h);
                let sp = core::slice::from_raw_parts(
                    CONVERT_TO_SHORTPTR(second_pred) as *const u16,
                    $w * $h,
                );
                core_impl::sad_avg_u16::<$w, $h>(ps, pr, sp)
            }
        )*
    };
}

macro_rules! define_sad_skip_hbd {
    ($(($highbd_sad_skip_fn:ident, $highbd_sad_skip_4d_fn:ident, $w:expr, $half_h:expr)),* $(,)?) => {
        $(
            // SAFETY: caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR`
            // handles covering `$half_h` even rows of `u16` samples at double stride.
            pub unsafe extern "C-unwind" fn $highbd_sad_skip_fn(
                src: *const u8,
                src_stride: i32,
                ref_0: *const u8,
                ref_stride: i32,
            ) -> u32 {
                let ps = Plane2D::from_raw(
                    CONVERT_TO_SHORTPTR(src),
                    (src_stride as isize) * 2,
                    $w,
                    $half_h,
                );
                let pr = Plane2D::from_raw(
                    CONVERT_TO_SHORTPTR(ref_0),
                    (ref_stride as isize) * 2,
                    $w,
                    $half_h,
                );
                core_impl::sad_u16::<$w, $half_h>(ps, pr).wrapping_mul(2)
            }

            // SAFETY: caller guarantees `src` and the 4 entries of `ref_array` are valid
            // `CONVERT_TO_BYTEPTR` handles covering `$half_h` even rows at double stride,
            // and `sad_array` points to 4 writable `u32` elements.
            pub unsafe extern "C-unwind" fn $highbd_sad_skip_4d_fn(
                src: *const u8,
                src_stride: i32,
                ref_array: *const *const u8,
                ref_stride: i32,
                sad_array: *mut u32,
            ) {
                let ps = Plane2D::from_raw(
                    CONVERT_TO_SHORTPTR(src),
                    (src_stride as isize) * 2,
                    $w,
                    $half_h,
                );
                let rstride = (ref_stride as isize) * 2;
                let refs = [
                    Plane2D::from_raw(CONVERT_TO_SHORTPTR(*ref_array.add(0)), rstride, $w, $half_h),
                    Plane2D::from_raw(CONVERT_TO_SHORTPTR(*ref_array.add(1)), rstride, $w, $half_h),
                    Plane2D::from_raw(CONVERT_TO_SHORTPTR(*ref_array.add(2)), rstride, $w, $half_h),
                    Plane2D::from_raw(CONVERT_TO_SHORTPTR(*ref_array.add(3)), rstride, $w, $half_h),
                ];
                let out = core_impl::sad_skip_4d_u16::<$w, $half_h>(ps, refs);
                for i in 0..4 {
                    sad_array.add(i).write(out[i]);
                }
            }
        )*
    };
}

define_sad_lbd!(
    (
        aom_sad128x128_c,
        aom_sad128x128x4d_c,
        aom_sad128x128x3d_c,
        128,
        128
    ),
    (
        aom_sad128x64_c,
        aom_sad128x64x4d_c,
        aom_sad128x64x3d_c,
        128,
        64
    ),
    (
        aom_sad64x128_c,
        aom_sad64x128x4d_c,
        aom_sad64x128x3d_c,
        64,
        128
    ),
    (aom_sad64x64_c, aom_sad64x64x4d_c, aom_sad64x64x3d_c, 64, 64),
    (aom_sad64x32_c, aom_sad64x32x4d_c, aom_sad64x32x3d_c, 64, 32),
    (aom_sad32x64_c, aom_sad32x64x4d_c, aom_sad32x64x3d_c, 32, 64),
    (aom_sad32x32_c, aom_sad32x32x4d_c, aom_sad32x32x3d_c, 32, 32),
    (aom_sad32x16_c, aom_sad32x16x4d_c, aom_sad32x16x3d_c, 32, 16),
    (aom_sad16x32_c, aom_sad16x32x4d_c, aom_sad16x32x3d_c, 16, 32),
    (aom_sad16x16_c, aom_sad16x16x4d_c, aom_sad16x16x3d_c, 16, 16),
    (aom_sad16x8_c, aom_sad16x8x4d_c, aom_sad16x8x3d_c, 16, 8),
    (aom_sad8x16_c, aom_sad8x16x4d_c, aom_sad8x16x3d_c, 8, 16),
    (aom_sad8x8_c, aom_sad8x8x4d_c, aom_sad8x8x3d_c, 8, 8),
    (aom_sad8x4_c, aom_sad8x4x4d_c, aom_sad8x4x3d_c, 8, 4),
    (aom_sad4x8_c, aom_sad4x8x4d_c, aom_sad4x8x3d_c, 4, 8),
    (aom_sad4x4_c, aom_sad4x4x4d_c, aom_sad4x4x3d_c, 4, 4),
    (aom_sad4x16_c, aom_sad4x16x4d_c, aom_sad4x16x3d_c, 4, 16),
    (aom_sad16x4_c, aom_sad16x4x4d_c, aom_sad16x4x3d_c, 16, 4),
    (aom_sad8x32_c, aom_sad8x32x4d_c, aom_sad8x32x3d_c, 8, 32),
    (aom_sad32x8_c, aom_sad32x8x4d_c, aom_sad32x8x3d_c, 32, 8),
    (aom_sad16x64_c, aom_sad16x64x4d_c, aom_sad16x64x3d_c, 16, 64),
    (aom_sad64x16_c, aom_sad64x16x4d_c, aom_sad64x16x3d_c, 64, 16),
);

define_sad_avg_lbd!(
    (aom_sad128x128_avg_c, 128, 128),
    (aom_sad128x64_avg_c, 128, 64),
    (aom_sad64x128_avg_c, 64, 128),
    (aom_sad64x64_avg_c, 64, 64),
    (aom_sad64x32_avg_c, 64, 32),
    (aom_sad32x64_avg_c, 32, 64),
    (aom_sad32x32_avg_c, 32, 32),
    (aom_sad32x16_avg_c, 32, 16),
    (aom_sad16x32_avg_c, 16, 32),
    (aom_sad16x16_avg_c, 16, 16),
    (aom_sad16x8_avg_c, 16, 8),
    (aom_sad8x16_avg_c, 8, 16),
    (aom_sad8x8_avg_c, 8, 8),
    (aom_sad8x32_avg_c, 8, 32),
    (aom_sad32x8_avg_c, 32, 8),
    (aom_sad16x64_avg_c, 16, 64),
    (aom_sad64x16_avg_c, 64, 16),
);

define_sad_skip_lbd!(
    (aom_sad_skip_128x128_c, aom_sad_skip_128x128x4d_c, 128, 64),
    (aom_sad_skip_128x64_c, aom_sad_skip_128x64x4d_c, 128, 32),
    (aom_sad_skip_64x128_c, aom_sad_skip_64x128x4d_c, 64, 64),
    (aom_sad_skip_64x64_c, aom_sad_skip_64x64x4d_c, 64, 32),
    (aom_sad_skip_64x32_c, aom_sad_skip_64x32x4d_c, 64, 16),
    (aom_sad_skip_32x64_c, aom_sad_skip_32x64x4d_c, 32, 32),
    (aom_sad_skip_32x32_c, aom_sad_skip_32x32x4d_c, 32, 16),
    (aom_sad_skip_32x16_c, aom_sad_skip_32x16x4d_c, 32, 8),
    (aom_sad_skip_16x32_c, aom_sad_skip_16x32x4d_c, 16, 16),
    (aom_sad_skip_16x16_c, aom_sad_skip_16x16x4d_c, 16, 8),
    (aom_sad_skip_8x16_c, aom_sad_skip_8x16x4d_c, 8, 8),
    (aom_sad_skip_4x16_c, aom_sad_skip_4x16x4d_c, 4, 8),
    (aom_sad_skip_8x32_c, aom_sad_skip_8x32x4d_c, 8, 16),
    (aom_sad_skip_16x64_c, aom_sad_skip_16x64x4d_c, 16, 32),
    (aom_sad_skip_64x16_c, aom_sad_skip_64x16x4d_c, 64, 8),
);

define_sad_hbd!(
    (
        aom_highbd_sad128x128_c,
        aom_highbd_sad128x128x4d_c,
        aom_highbd_sad128x128x3d_c,
        128,
        128
    ),
    (
        aom_highbd_sad128x64_c,
        aom_highbd_sad128x64x4d_c,
        aom_highbd_sad128x64x3d_c,
        128,
        64
    ),
    (
        aom_highbd_sad64x128_c,
        aom_highbd_sad64x128x4d_c,
        aom_highbd_sad64x128x3d_c,
        64,
        128
    ),
    (
        aom_highbd_sad64x64_c,
        aom_highbd_sad64x64x4d_c,
        aom_highbd_sad64x64x3d_c,
        64,
        64
    ),
    (
        aom_highbd_sad64x32_c,
        aom_highbd_sad64x32x4d_c,
        aom_highbd_sad64x32x3d_c,
        64,
        32
    ),
    (
        aom_highbd_sad32x64_c,
        aom_highbd_sad32x64x4d_c,
        aom_highbd_sad32x64x3d_c,
        32,
        64
    ),
    (
        aom_highbd_sad32x32_c,
        aom_highbd_sad32x32x4d_c,
        aom_highbd_sad32x32x3d_c,
        32,
        32
    ),
    (
        aom_highbd_sad32x16_c,
        aom_highbd_sad32x16x4d_c,
        aom_highbd_sad32x16x3d_c,
        32,
        16
    ),
    (
        aom_highbd_sad16x32_c,
        aom_highbd_sad16x32x4d_c,
        aom_highbd_sad16x32x3d_c,
        16,
        32
    ),
    (
        aom_highbd_sad16x16_c,
        aom_highbd_sad16x16x4d_c,
        aom_highbd_sad16x16x3d_c,
        16,
        16
    ),
    (
        aom_highbd_sad16x8_c,
        aom_highbd_sad16x8x4d_c,
        aom_highbd_sad16x8x3d_c,
        16,
        8
    ),
    (
        aom_highbd_sad8x16_c,
        aom_highbd_sad8x16x4d_c,
        aom_highbd_sad8x16x3d_c,
        8,
        16
    ),
    (
        aom_highbd_sad8x8_c,
        aom_highbd_sad8x8x4d_c,
        aom_highbd_sad8x8x3d_c,
        8,
        8
    ),
    (
        aom_highbd_sad8x4_c,
        aom_highbd_sad8x4x4d_c,
        aom_highbd_sad8x4x3d_c,
        8,
        4
    ),
    (
        aom_highbd_sad4x8_c,
        aom_highbd_sad4x8x4d_c,
        aom_highbd_sad4x8x3d_c,
        4,
        8
    ),
    (
        aom_highbd_sad4x4_c,
        aom_highbd_sad4x4x4d_c,
        aom_highbd_sad4x4x3d_c,
        4,
        4
    ),
    (
        aom_highbd_sad4x16_c,
        aom_highbd_sad4x16x4d_c,
        aom_highbd_sad4x16x3d_c,
        4,
        16
    ),
    (
        aom_highbd_sad16x4_c,
        aom_highbd_sad16x4x4d_c,
        aom_highbd_sad16x4x3d_c,
        16,
        4
    ),
    (
        aom_highbd_sad8x32_c,
        aom_highbd_sad8x32x4d_c,
        aom_highbd_sad8x32x3d_c,
        8,
        32
    ),
    (
        aom_highbd_sad32x8_c,
        aom_highbd_sad32x8x4d_c,
        aom_highbd_sad32x8x3d_c,
        32,
        8
    ),
    (
        aom_highbd_sad16x64_c,
        aom_highbd_sad16x64x4d_c,
        aom_highbd_sad16x64x3d_c,
        16,
        64
    ),
    (
        aom_highbd_sad64x16_c,
        aom_highbd_sad64x16x4d_c,
        aom_highbd_sad64x16x3d_c,
        64,
        16
    ),
);

define_sad_avg_hbd!(
    (aom_highbd_sad128x128_avg_c, 128, 128),
    (aom_highbd_sad128x64_avg_c, 128, 64),
    (aom_highbd_sad64x128_avg_c, 64, 128),
    (aom_highbd_sad64x64_avg_c, 64, 64),
    (aom_highbd_sad64x32_avg_c, 64, 32),
    (aom_highbd_sad32x64_avg_c, 32, 64),
    (aom_highbd_sad32x32_avg_c, 32, 32),
    (aom_highbd_sad32x16_avg_c, 32, 16),
    (aom_highbd_sad16x32_avg_c, 16, 32),
    (aom_highbd_sad16x16_avg_c, 16, 16),
    (aom_highbd_sad16x8_avg_c, 16, 8),
    (aom_highbd_sad8x16_avg_c, 8, 16),
    (aom_highbd_sad8x8_avg_c, 8, 8),
    (aom_highbd_sad8x32_avg_c, 8, 32),
    (aom_highbd_sad32x8_avg_c, 32, 8),
    (aom_highbd_sad16x64_avg_c, 16, 64),
    (aom_highbd_sad64x16_avg_c, 64, 16),
);

define_sad_skip_hbd!(
    (
        aom_highbd_sad_skip_128x128_c,
        aom_highbd_sad_skip_128x128x4d_c,
        128,
        64
    ),
    (
        aom_highbd_sad_skip_128x64_c,
        aom_highbd_sad_skip_128x64x4d_c,
        128,
        32
    ),
    (
        aom_highbd_sad_skip_64x128_c,
        aom_highbd_sad_skip_64x128x4d_c,
        64,
        64
    ),
    (
        aom_highbd_sad_skip_64x64_c,
        aom_highbd_sad_skip_64x64x4d_c,
        64,
        32
    ),
    (
        aom_highbd_sad_skip_64x32_c,
        aom_highbd_sad_skip_64x32x4d_c,
        64,
        16
    ),
    (
        aom_highbd_sad_skip_32x64_c,
        aom_highbd_sad_skip_32x64x4d_c,
        32,
        32
    ),
    (
        aom_highbd_sad_skip_32x32_c,
        aom_highbd_sad_skip_32x32x4d_c,
        32,
        16
    ),
    (
        aom_highbd_sad_skip_32x16_c,
        aom_highbd_sad_skip_32x16x4d_c,
        32,
        8
    ),
    (
        aom_highbd_sad_skip_16x32_c,
        aom_highbd_sad_skip_16x32x4d_c,
        16,
        16
    ),
    (
        aom_highbd_sad_skip_16x16_c,
        aom_highbd_sad_skip_16x16x4d_c,
        16,
        8
    ),
    (
        aom_highbd_sad_skip_8x16_c,
        aom_highbd_sad_skip_8x16x4d_c,
        8,
        8
    ),
    (
        aom_highbd_sad_skip_4x16_c,
        aom_highbd_sad_skip_4x16x4d_c,
        4,
        8
    ),
    (
        aom_highbd_sad_skip_8x32_c,
        aom_highbd_sad_skip_8x32x4d_c,
        8,
        16
    ),
    (
        aom_highbd_sad_skip_16x64_c,
        aom_highbd_sad_skip_16x64x4d_c,
        16,
        32
    ),
    (
        aom_highbd_sad_skip_64x16_c,
        aom_highbd_sad_skip_64x16x4d_c,
        64,
        8
    ),
);

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn sad4d_uninit_output_and_negative_or_zero_strides() {
        let src: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
        let r0 = [0u8; 16];
        let r1 = [10u8; 16];
        let r2 = [255u8; 16];
        let r3 = src;
        let mut out = [MaybeUninit::<u32>::uninit(); 4];
        unsafe {
            let refs_neg = [
                r0.as_ptr().add(12),
                r1.as_ptr().add(12),
                r2.as_ptr().add(12),
                r3.as_ptr().add(12),
            ];
            aom_sad4x4x4d_c(
                src.as_ptr().add(12),
                -4,
                refs_neg.as_ptr(),
                -4,
                out.as_mut_ptr().cast(),
            );
        }
        let sads: [u32; 4] = out.map(|v| unsafe { v.assume_init() });
        assert_eq!(sads[0], (1..=16u32).sum::<u32>());
        assert_eq!(sads[2], (1..=16u32).map(|v| 255 - v).sum::<u32>());
        assert_eq!(sads[3], 0);

        let refs_zero = [r0.as_ptr(), r1.as_ptr(), r2.as_ptr(), src.as_ptr()];
        let mut out2 = [MaybeUninit::<u32>::uninit(); 4];
        unsafe {
            aom_sad4x4x4d_c(
                src.as_ptr(),
                4,
                refs_zero.as_ptr(),
                0,
                out2.as_mut_ptr().cast(),
            );
        }
        let sads2: [u32; 4] = out2.map(|v| unsafe { v.assume_init() });
        assert_eq!(sads2[0], (1..=16u32).sum::<u32>());
        assert_eq!(sads2[2], (1..=16u32).map(|v| 255 - v).sum::<u32>());
    }

    fn byte_ptr(p: *const u16) -> *const u8 {
        ((p as usize) >> 1) as *const u8
    }

    fn ref_sad_u8(
        src: &[u8],
        sstride: usize,
        r: &[u8],
        rstride: usize,
        w: usize,
        h: usize,
        step: usize,
    ) -> u32 {
        let mut sum = 0u32;
        for y in (0..h).step_by(step) {
            for x in 0..w {
                sum += src[y * sstride + x].abs_diff(r[y * rstride + x]) as u32;
            }
        }
        sum * step as u32
    }

    fn ref_sad_avg_u8(
        src: &[u8],
        sstride: usize,
        r: &[u8],
        rstride: usize,
        sp: &[u8],
        w: usize,
        h: usize,
    ) -> u32 {
        let mut sum = 0u32;
        for y in 0..h {
            for x in 0..w {
                let comp = ((sp[y * w + x] as u32 + r[y * rstride + x] as u32 + 1) >> 1) as u8;
                sum += src[y * sstride + x].abs_diff(comp) as u32;
            }
        }
        sum
    }

    fn ref_sad_u16(
        src: &[u16],
        sstride: usize,
        r: &[u16],
        rstride: usize,
        w: usize,
        h: usize,
        step: usize,
    ) -> u32 {
        let mut sum = 0u32;
        for y in (0..h).step_by(step) {
            for x in 0..w {
                sum += src[y * sstride + x].abs_diff(r[y * rstride + x]) as u32;
            }
        }
        sum * step as u32
    }

    fn ref_sad_avg_u16(
        src: &[u16],
        sstride: usize,
        r: &[u16],
        rstride: usize,
        sp: &[u16],
        w: usize,
        h: usize,
    ) -> u32 {
        let mut sum = 0u32;
        for y in 0..h {
            for x in 0..w {
                let comp = ((sp[y * w + x] as u32 + r[y * rstride + x] as u32 + 1) >> 1) as u16;
                sum += src[y * sstride + x].abs_diff(comp) as u32;
            }
        }
        sum
    }

    #[test]
    fn sad_families_match_reference_across_representative_sizes() {
        type SadFn = unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32) -> u32;
        type SadAvgFn =
            unsafe extern "C-unwind" fn(*const u8, i32, *const u8, i32, *const u8) -> u32;
        type SadXdFn = unsafe extern "C-unwind" fn(*const u8, i32, *const *const u8, i32, *mut u32);

        struct Case {
            w: usize,
            h: usize,
            sad: SadFn,
            sad4d: SadXdFn,
            sad3d: SadXdFn,
            avg: Option<SadAvgFn>,
            skip: Option<(SadFn, SadXdFn)>,
            hsad: SadFn,
            hsad4d: SadXdFn,
            hsad3d: SadXdFn,
            havg: Option<SadAvgFn>,
            hskip: Option<(SadFn, SadXdFn)>,
        }

        let cases = [
            Case {
                w: 4,
                h: 8,
                sad: aom_sad4x8_c,
                sad4d: aom_sad4x8x4d_c,
                sad3d: aom_sad4x8x3d_c,
                avg: None,
                skip: None,
                hsad: aom_highbd_sad4x8_c,
                hsad4d: aom_highbd_sad4x8x4d_c,
                hsad3d: aom_highbd_sad4x8x3d_c,
                havg: None,
                hskip: None,
            },
            Case {
                w: 8,
                h: 4,
                sad: aom_sad8x4_c,
                sad4d: aom_sad8x4x4d_c,
                sad3d: aom_sad8x4x3d_c,
                avg: None,
                skip: None,
                hsad: aom_highbd_sad8x4_c,
                hsad4d: aom_highbd_sad8x4x4d_c,
                hsad3d: aom_highbd_sad8x4x3d_c,
                havg: None,
                hskip: None,
            },
            Case {
                w: 8,
                h: 16,
                sad: aom_sad8x16_c,
                sad4d: aom_sad8x16x4d_c,
                sad3d: aom_sad8x16x3d_c,
                avg: Some(aom_sad8x16_avg_c),
                skip: Some((aom_sad_skip_8x16_c, aom_sad_skip_8x16x4d_c)),
                hsad: aom_highbd_sad8x16_c,
                hsad4d: aom_highbd_sad8x16x4d_c,
                hsad3d: aom_highbd_sad8x16x3d_c,
                havg: Some(aom_highbd_sad8x16_avg_c),
                hskip: Some((aom_highbd_sad_skip_8x16_c, aom_highbd_sad_skip_8x16x4d_c)),
            },
            Case {
                w: 16,
                h: 16,
                sad: aom_sad16x16_c,
                sad4d: aom_sad16x16x4d_c,
                sad3d: aom_sad16x16x3d_c,
                avg: Some(aom_sad16x16_avg_c),
                skip: Some((aom_sad_skip_16x16_c, aom_sad_skip_16x16x4d_c)),
                hsad: aom_highbd_sad16x16_c,
                hsad4d: aom_highbd_sad16x16x4d_c,
                hsad3d: aom_highbd_sad16x16x3d_c,
                havg: Some(aom_highbd_sad16x16_avg_c),
                hskip: Some((aom_highbd_sad_skip_16x16_c, aom_highbd_sad_skip_16x16x4d_c)),
            },
            Case {
                w: 32,
                h: 32,
                sad: aom_sad32x32_c,
                sad4d: aom_sad32x32x4d_c,
                sad3d: aom_sad32x32x3d_c,
                avg: Some(aom_sad32x32_avg_c),
                skip: Some((aom_sad_skip_32x32_c, aom_sad_skip_32x32x4d_c)),
                hsad: aom_highbd_sad32x32_c,
                hsad4d: aom_highbd_sad32x32x4d_c,
                hsad3d: aom_highbd_sad32x32x3d_c,
                havg: Some(aom_highbd_sad32x32_avg_c),
                hskip: Some((aom_highbd_sad_skip_32x32_c, aom_highbd_sad_skip_32x32x4d_c)),
            },
            Case {
                w: 64,
                h: 64,
                sad: aom_sad64x64_c,
                sad4d: aom_sad64x64x4d_c,
                sad3d: aom_sad64x64x3d_c,
                avg: Some(aom_sad64x64_avg_c),
                skip: Some((aom_sad_skip_64x64_c, aom_sad_skip_64x64x4d_c)),
                hsad: aom_highbd_sad64x64_c,
                hsad4d: aom_highbd_sad64x64x4d_c,
                hsad3d: aom_highbd_sad64x64x3d_c,
                havg: Some(aom_highbd_sad64x64_avg_c),
                hskip: Some((aom_highbd_sad_skip_64x64_c, aom_highbd_sad_skip_64x64x4d_c)),
            },
        ];

        for c in cases {
            let sstride = c.w + 7;
            let rstride = c.w + 13;
            let src8: Vec<u8> = (0..c.h * sstride)
                .map(|i| ((i * 37 + 11) & 0xff) as u8)
                .collect();
            let refs8: Vec<Vec<u8>> = (0..4)
                .map(|k| {
                    (0..c.h * rstride)
                        .map(|i| ((i * (19 + k * 6) + k * 53 + 3) & 0xff) as u8)
                        .collect()
                })
                .collect();
            let sp8: Vec<u8> = (0..c.w * c.h)
                .map(|i| ((i * 29 + 7) & 0xff) as u8)
                .collect();
            let ref_ptrs8: [*const u8; 4] = [
                refs8[0].as_ptr(),
                refs8[1].as_ptr(),
                refs8[2].as_ptr(),
                refs8[3].as_ptr(),
            ];

            let exp4: [u32; 4] = core::array::from_fn(|k| {
                ref_sad_u8(&src8, sstride, &refs8[k], rstride, c.w, c.h, 1)
            });
            assert_eq!(
                unsafe {
                    (c.sad)(
                        src8.as_ptr(),
                        sstride as i32,
                        refs8[0].as_ptr(),
                        rstride as i32,
                    )
                },
                exp4[0]
            );
            let (mut out4, mut out3) = ([0u32; 4], [0u32; 4]);
            unsafe {
                (c.sad4d)(
                    src8.as_ptr(),
                    sstride as i32,
                    ref_ptrs8.as_ptr(),
                    rstride as i32,
                    out4.as_mut_ptr(),
                );
                (c.sad3d)(
                    src8.as_ptr(),
                    sstride as i32,
                    ref_ptrs8.as_ptr(),
                    rstride as i32,
                    out3.as_mut_ptr(),
                );
            }
            assert_eq!(out4, exp4);
            assert_eq!(out3, exp4);

            if let Some(avg) = c.avg {
                assert_eq!(
                    unsafe {
                        avg(
                            src8.as_ptr(),
                            sstride as i32,
                            refs8[1].as_ptr(),
                            rstride as i32,
                            sp8.as_ptr(),
                        )
                    },
                    ref_sad_avg_u8(&src8, sstride, &refs8[1], rstride, &sp8, c.w, c.h)
                );
            }
            if let Some((skip, skip4d)) = c.skip {
                let exp_skip: [u32; 4] = core::array::from_fn(|k| {
                    ref_sad_u8(&src8, sstride, &refs8[k], rstride, c.w, c.h, 2)
                });
                assert_eq!(
                    unsafe {
                        skip(
                            src8.as_ptr(),
                            sstride as i32,
                            refs8[0].as_ptr(),
                            rstride as i32,
                        )
                    },
                    exp_skip[0]
                );
                let mut out_skip = [0u32; 4];
                unsafe {
                    skip4d(
                        src8.as_ptr(),
                        sstride as i32,
                        ref_ptrs8.as_ptr(),
                        rstride as i32,
                        out_skip.as_mut_ptr(),
                    );
                }
                assert_eq!(out_skip, exp_skip);
            }

            let src16: Vec<u16> = (0..c.h * sstride)
                .map(|i| ((i * 257 + 19) & 0x0fff) as u16)
                .collect();
            let refs16: Vec<Vec<u16>> = (0..4)
                .map(|k| {
                    (0..c.h * rstride)
                        .map(|i| ((i * (131 + k * 29) + k * 401 + 5) & 0x0fff) as u16)
                        .collect()
                })
                .collect();
            let sp16: Vec<u16> = (0..c.w * c.h)
                .map(|i| ((i * 193 + 17) & 0x0fff) as u16)
                .collect();
            let ref_ptrs16: [*const u8; 4] = [
                byte_ptr(refs16[0].as_ptr()),
                byte_ptr(refs16[1].as_ptr()),
                byte_ptr(refs16[2].as_ptr()),
                byte_ptr(refs16[3].as_ptr()),
            ];

            let hexp4: [u32; 4] = core::array::from_fn(|k| {
                ref_sad_u16(&src16, sstride, &refs16[k], rstride, c.w, c.h, 1)
            });
            assert_eq!(
                unsafe {
                    (c.hsad)(
                        byte_ptr(src16.as_ptr()),
                        sstride as i32,
                        ref_ptrs16[0],
                        rstride as i32,
                    )
                },
                hexp4[0]
            );
            let (mut hout4, mut hout3) = ([0u32; 4], [0u32; 4]);
            unsafe {
                (c.hsad4d)(
                    byte_ptr(src16.as_ptr()),
                    sstride as i32,
                    ref_ptrs16.as_ptr(),
                    rstride as i32,
                    hout4.as_mut_ptr(),
                );
                (c.hsad3d)(
                    byte_ptr(src16.as_ptr()),
                    sstride as i32,
                    ref_ptrs16.as_ptr(),
                    rstride as i32,
                    hout3.as_mut_ptr(),
                );
            }
            assert_eq!(hout4, hexp4);
            assert_eq!(hout3, hexp4);

            if let Some(havg) = c.havg {
                assert_eq!(
                    unsafe {
                        havg(
                            byte_ptr(src16.as_ptr()),
                            sstride as i32,
                            ref_ptrs16[2],
                            rstride as i32,
                            byte_ptr(sp16.as_ptr()),
                        )
                    },
                    ref_sad_avg_u16(&src16, sstride, &refs16[2], rstride, &sp16, c.w, c.h)
                );
            }
            if let Some((hskip, hskip4d)) = c.hskip {
                let hexp_skip: [u32; 4] = core::array::from_fn(|k| {
                    ref_sad_u16(&src16, sstride, &refs16[k], rstride, c.w, c.h, 2)
                });
                assert_eq!(
                    unsafe {
                        hskip(
                            byte_ptr(src16.as_ptr()),
                            sstride as i32,
                            ref_ptrs16[0],
                            rstride as i32,
                        )
                    },
                    hexp_skip[0]
                );
                let mut hout_skip = [0u32; 4];
                unsafe {
                    hskip4d(
                        byte_ptr(src16.as_ptr()),
                        sstride as i32,
                        ref_ptrs16.as_ptr(),
                        rstride as i32,
                        hout_skip.as_mut_ptr(),
                    );
                }
                assert_eq!(hout_skip, hexp_skip);
            }
        }
    }
}
