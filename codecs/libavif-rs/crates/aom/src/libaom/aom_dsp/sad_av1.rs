/*
 * Copyright (c) 2017, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_dsp/sad_av1.c.
// Safe Rust cores with minimal `extern "C-unwind"` RTCD shims.

use crate::aom_dsp::variance::Plane2D;
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;

#[forbid(unsafe_code)]
mod core_impl {
    use super::Plane2D;

    #[inline]
    pub(super) fn masked_sad_u8<const W: usize, const H: usize>(
        src: Plane2D<'_, u8>,
        ref_plane: Plane2D<'_, u8>,
        second_pred: &[u8],
        msk: Plane2D<'_, u8>,
        invert_mask: bool,
    ) -> u32 {
        let mut sad = 0u32;
        for y in 0..H {
            let sr = &src.row(y)[..W];
            let rr = &ref_plane.row(y)[..W];
            let sp = &second_pred[y * W..(y + 1) * W];
            let mr = &msk.row(y)[..W];
            if invert_mask {
                for x in 0..W {
                    let m = mr[x] as i32;
                    let pred = ((m * sp[x] as i32 + (64 - m) * rr[x] as i32 + 32) >> 6) as i16;
                    sad = sad.wrapping_add((pred as i32 - sr[x] as i32).unsigned_abs());
                }
            } else {
                for x in 0..W {
                    let m = mr[x] as i32;
                    let pred = ((m * rr[x] as i32 + (64 - m) * sp[x] as i32 + 32) >> 6) as i16;
                    sad = sad.wrapping_add((pred as i32 - sr[x] as i32).unsigned_abs());
                }
            }
        }
        sad
    }

    #[inline]
    pub(super) fn masked_sad_u16<const W: usize, const H: usize>(
        src: Plane2D<'_, u16>,
        ref_plane: Plane2D<'_, u16>,
        second_pred: &[u16],
        msk: Plane2D<'_, u8>,
        invert_mask: bool,
    ) -> u32 {
        let mut sad = 0u32;
        for y in 0..H {
            let sr = &src.row(y)[..W];
            let rr = &ref_plane.row(y)[..W];
            let sp = &second_pred[y * W..(y + 1) * W];
            let mr = &msk.row(y)[..W];
            if invert_mask {
                for x in 0..W {
                    let m = mr[x] as i32;
                    let pred = ((m * sp[x] as i32 + (64 - m) * rr[x] as i32 + 32) >> 6) as u16;
                    sad = sad.wrapping_add(pred.abs_diff(sr[x]) as u32);
                }
            } else {
                for x in 0..W {
                    let m = mr[x] as i32;
                    let pred = ((m * rr[x] as i32 + (64 - m) * sp[x] as i32 + 32) >> 6) as u16;
                    sad = sad.wrapping_add(pred.abs_diff(sr[x]) as u32);
                }
            }
        }
        sad
    }

    #[inline]
    pub(super) fn obmc_sad_block<T: Copy + Into<i32>, const W: usize, const H: usize>(
        pre: Plane2D<'_, T>,
        wsrc: &[i32],
        mask: &[i32],
    ) -> u32 {
        let mut sad = 0u32;
        for y in 0..H {
            let pr = &pre.row(y)[..W];
            let wr = &wsrc[y * W..(y + 1) * W];
            let mr = &mask[y * W..(y + 1) * W];
            for x in 0..W {
                let diff = wr[x].wrapping_sub(pr[x].into().wrapping_mul(mr[x]));
                sad = sad.wrapping_add(diff.unsigned_abs().wrapping_add(1 << 11) >> 12);
            }
        }
        sad
    }
}

macro_rules! define_sad_av1 {
    ($(($masked_fn:ident, $highbd_masked_fn:ident, $obmc_fn:ident, $highbd_obmc_fn:ident, $w:expr, $h:expr)),* $(,)?) => {
        $(
            // SAFETY: caller guarantees `src`, `ref_0`, and `msk` point to valid `$w x $h`
            // strided byte buffers and `second_pred` points to `$w * $h` readable bytes.
            pub unsafe extern "C-unwind" fn $masked_fn(
                src: *const u8,
                src_stride: i32,
                ref_0: *const u8,
                ref_stride: i32,
                second_pred: *const u8,
                msk: *const u8,
                msk_stride: i32,
                invert_mask: i32,
            ) -> u32 {
                let ps = Plane2D::from_raw(src, src_stride as isize, $w, $h);
                let pr = Plane2D::from_raw(ref_0, ref_stride as isize, $w, $h);
                let pm = Plane2D::from_raw(msk, msk_stride as isize, $w, $h);
                let sp = core::slice::from_raw_parts(second_pred, $w * $h);
                core_impl::masked_sad_u8::<$w, $h>(ps, pr, sp, pm, invert_mask != 0)
            }

            // SAFETY: caller guarantees `src8`, `ref8`, and `second_pred8` are valid
            // `CONVERT_TO_BYTEPTR` high-bitdepth handles covering `$w x $h` `u16` samples,
            // and `msk` covers `$w x $h` bytes at `msk_stride`.
            pub unsafe extern "C-unwind" fn $highbd_masked_fn(
                src8: *const u8,
                src_stride: i32,
                ref8: *const u8,
                ref_stride: i32,
                second_pred8: *const u8,
                msk: *const u8,
                msk_stride: i32,
                invert_mask: i32,
            ) -> u32 {
                let ps = Plane2D::from_raw(CONVERT_TO_SHORTPTR(src8), src_stride as isize, $w, $h);
                let pr = Plane2D::from_raw(CONVERT_TO_SHORTPTR(ref8), ref_stride as isize, $w, $h);
                let pm = Plane2D::from_raw(msk, msk_stride as isize, $w, $h);
                let sp = core::slice::from_raw_parts(
                    CONVERT_TO_SHORTPTR(second_pred8) as *const u16,
                    $w * $h,
                );
                core_impl::masked_sad_u16::<$w, $h>(ps, pr, sp, pm, invert_mask != 0)
            }

            // SAFETY: caller guarantees `ref_0` covers `$w x $h` bytes at `ref_stride`,
            // and `wsrc` and `mask` each point to `$w * $h` readable `i32` elements.
            pub unsafe extern "C-unwind" fn $obmc_fn(
                ref_0: *const u8,
                ref_stride: i32,
                wsrc: *const i32,
                mask: *const i32,
            ) -> u32 {
                let pr = Plane2D::from_raw(ref_0, ref_stride as isize, $w, $h);
                let ws = core::slice::from_raw_parts(wsrc, $w * $h);
                let ms = core::slice::from_raw_parts(mask, $w * $h);
                core_impl::obmc_sad_block::<u8, $w, $h>(pr, ws, ms)
            }

            // SAFETY: caller guarantees `ref_0` is a valid `CONVERT_TO_BYTEPTR` handle
            // covering `$w x $h` `u16` samples at `ref_stride`, and `wsrc` and `mask` each
            // point to `$w * $h` readable `i32` elements.
            pub unsafe extern "C-unwind" fn $highbd_obmc_fn(
                ref_0: *const u8,
                ref_stride: i32,
                wsrc: *const i32,
                mask: *const i32,
            ) -> u32 {
                let pr = Plane2D::from_raw(CONVERT_TO_SHORTPTR(ref_0), ref_stride as isize, $w, $h);
                let ws = core::slice::from_raw_parts(wsrc, $w * $h);
                let ms = core::slice::from_raw_parts(mask, $w * $h);
                core_impl::obmc_sad_block::<u16, $w, $h>(pr, ws, ms)
            }
        )*
    };
}

define_sad_av1!(
    (
        aom_masked_sad128x128_c,
        aom_highbd_masked_sad128x128_c,
        aom_obmc_sad128x128_c,
        aom_highbd_obmc_sad128x128_c,
        128,
        128
    ),
    (
        aom_masked_sad128x64_c,
        aom_highbd_masked_sad128x64_c,
        aom_obmc_sad128x64_c,
        aom_highbd_obmc_sad128x64_c,
        128,
        64
    ),
    (
        aom_masked_sad64x128_c,
        aom_highbd_masked_sad64x128_c,
        aom_obmc_sad64x128_c,
        aom_highbd_obmc_sad64x128_c,
        64,
        128
    ),
    (
        aom_masked_sad64x64_c,
        aom_highbd_masked_sad64x64_c,
        aom_obmc_sad64x64_c,
        aom_highbd_obmc_sad64x64_c,
        64,
        64
    ),
    (
        aom_masked_sad64x32_c,
        aom_highbd_masked_sad64x32_c,
        aom_obmc_sad64x32_c,
        aom_highbd_obmc_sad64x32_c,
        64,
        32
    ),
    (
        aom_masked_sad32x64_c,
        aom_highbd_masked_sad32x64_c,
        aom_obmc_sad32x64_c,
        aom_highbd_obmc_sad32x64_c,
        32,
        64
    ),
    (
        aom_masked_sad32x32_c,
        aom_highbd_masked_sad32x32_c,
        aom_obmc_sad32x32_c,
        aom_highbd_obmc_sad32x32_c,
        32,
        32
    ),
    (
        aom_masked_sad32x16_c,
        aom_highbd_masked_sad32x16_c,
        aom_obmc_sad32x16_c,
        aom_highbd_obmc_sad32x16_c,
        32,
        16
    ),
    (
        aom_masked_sad16x32_c,
        aom_highbd_masked_sad16x32_c,
        aom_obmc_sad16x32_c,
        aom_highbd_obmc_sad16x32_c,
        16,
        32
    ),
    (
        aom_masked_sad16x16_c,
        aom_highbd_masked_sad16x16_c,
        aom_obmc_sad16x16_c,
        aom_highbd_obmc_sad16x16_c,
        16,
        16
    ),
    (
        aom_masked_sad16x8_c,
        aom_highbd_masked_sad16x8_c,
        aom_obmc_sad16x8_c,
        aom_highbd_obmc_sad16x8_c,
        16,
        8
    ),
    (
        aom_masked_sad8x16_c,
        aom_highbd_masked_sad8x16_c,
        aom_obmc_sad8x16_c,
        aom_highbd_obmc_sad8x16_c,
        8,
        16
    ),
    (
        aom_masked_sad8x8_c,
        aom_highbd_masked_sad8x8_c,
        aom_obmc_sad8x8_c,
        aom_highbd_obmc_sad8x8_c,
        8,
        8
    ),
    (
        aom_masked_sad8x4_c,
        aom_highbd_masked_sad8x4_c,
        aom_obmc_sad8x4_c,
        aom_highbd_obmc_sad8x4_c,
        8,
        4
    ),
    (
        aom_masked_sad4x8_c,
        aom_highbd_masked_sad4x8_c,
        aom_obmc_sad4x8_c,
        aom_highbd_obmc_sad4x8_c,
        4,
        8
    ),
    (
        aom_masked_sad4x4_c,
        aom_highbd_masked_sad4x4_c,
        aom_obmc_sad4x4_c,
        aom_highbd_obmc_sad4x4_c,
        4,
        4
    ),
    (
        aom_masked_sad4x16_c,
        aom_highbd_masked_sad4x16_c,
        aom_obmc_sad4x16_c,
        aom_highbd_obmc_sad4x16_c,
        4,
        16
    ),
    (
        aom_masked_sad16x4_c,
        aom_highbd_masked_sad16x4_c,
        aom_obmc_sad16x4_c,
        aom_highbd_obmc_sad16x4_c,
        16,
        4
    ),
    (
        aom_masked_sad8x32_c,
        aom_highbd_masked_sad8x32_c,
        aom_obmc_sad8x32_c,
        aom_highbd_obmc_sad8x32_c,
        8,
        32
    ),
    (
        aom_masked_sad32x8_c,
        aom_highbd_masked_sad32x8_c,
        aom_obmc_sad32x8_c,
        aom_highbd_obmc_sad32x8_c,
        32,
        8
    ),
    (
        aom_masked_sad16x64_c,
        aom_highbd_masked_sad16x64_c,
        aom_obmc_sad16x64_c,
        aom_highbd_obmc_sad16x64_c,
        16,
        64
    ),
    (
        aom_masked_sad64x16_c,
        aom_highbd_masked_sad64x16_c,
        aom_obmc_sad64x16_c,
        aom_highbd_obmc_sad64x16_c,
        64,
        16
    ),
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masked_and_obmc_sad_invert_and_negative_stride() {
        let src: [u8; 16] = [100; 16];
        let r: [u8; 16] = [200; 16];
        let sp: [u8; 16] = [0; 16];
        let msk: [u8; 16] = [64; 16];
        assert_eq!(
            unsafe {
                aom_masked_sad4x4_c(
                    src.as_ptr().add(12),
                    -4,
                    r.as_ptr().add(12),
                    -4,
                    sp.as_ptr(),
                    msk.as_ptr(),
                    0,
                    0,
                )
            },
            1600
        );
        assert_eq!(
            unsafe {
                aom_masked_sad4x4_c(
                    src.as_ptr(),
                    4,
                    r.as_ptr(),
                    4,
                    sp.as_ptr(),
                    msk.as_ptr(),
                    4,
                    1,
                )
            },
            1600
        );
        let wsrc = [4096 * 150i32; 16];
        let mask = [4096i32; 16];
        assert_eq!(
            unsafe { aom_obmc_sad4x4_c(src.as_ptr().add(12), -4, wsrc.as_ptr(), mask.as_ptr()) },
            50 * 16
        );
    }

    fn byte_ptr(p: *const u16) -> *const u8 {
        ((p as usize) >> 1) as *const u8
    }

    #[test]
    fn masked_and_obmc_sad_match_reference_across_representative_sizes() {
        type MaskedFn = unsafe extern "C-unwind" fn(
            *const u8,
            i32,
            *const u8,
            i32,
            *const u8,
            *const u8,
            i32,
            i32,
        ) -> u32;
        type ObmcFn = unsafe extern "C-unwind" fn(*const u8, i32, *const i32, *const i32) -> u32;

        let cases: [(usize, usize, MaskedFn, MaskedFn, ObmcFn, ObmcFn); 6] = [
            (
                4,
                8,
                aom_masked_sad4x8_c,
                aom_highbd_masked_sad4x8_c,
                aom_obmc_sad4x8_c,
                aom_highbd_obmc_sad4x8_c,
            ),
            (
                8,
                4,
                aom_masked_sad8x4_c,
                aom_highbd_masked_sad8x4_c,
                aom_obmc_sad8x4_c,
                aom_highbd_obmc_sad8x4_c,
            ),
            (
                8,
                16,
                aom_masked_sad8x16_c,
                aom_highbd_masked_sad8x16_c,
                aom_obmc_sad8x16_c,
                aom_highbd_obmc_sad8x16_c,
            ),
            (
                16,
                16,
                aom_masked_sad16x16_c,
                aom_highbd_masked_sad16x16_c,
                aom_obmc_sad16x16_c,
                aom_highbd_obmc_sad16x16_c,
            ),
            (
                32,
                32,
                aom_masked_sad32x32_c,
                aom_highbd_masked_sad32x32_c,
                aom_obmc_sad32x32_c,
                aom_highbd_obmc_sad32x32_c,
            ),
            (
                64,
                64,
                aom_masked_sad64x64_c,
                aom_highbd_masked_sad64x64_c,
                aom_obmc_sad64x64_c,
                aom_highbd_obmc_sad64x64_c,
            ),
        ];

        for (w, h, masked8, masked16, obmc8, obmc16) in cases {
            let sstride = w + 5;
            let rstride = w + 9;
            let mstride = w + 3;
            let src8: Vec<u8> = (0..h * sstride)
                .map(|i| ((i * 41 + 13) & 0xff) as u8)
                .collect();
            let ref8: Vec<u8> = (0..h * rstride)
                .map(|i| ((i * 23 + 7) & 0xff) as u8)
                .collect();
            let sp8: Vec<u8> = (0..w * h).map(|i| ((i * 17 + 31) & 0xff) as u8).collect();
            let msk: Vec<u8> = (0..h * mstride).map(|i| ((i * 13) % 65) as u8).collect();
            let wsrc: Vec<i32> = (0..w * h)
                .map(|i| ((i as i32 * 97 - 500) % 4096) * 4096)
                .collect();
            let obmc_mask: Vec<i32> = (0..w * h).map(|i| ((i * 31) % 4097) as i32).collect();

            let src16: Vec<u16> = (0..h * sstride)
                .map(|i| ((i * 271 + 19) & 0x0fff) as u16)
                .collect();
            let ref16: Vec<u16> = (0..h * rstride)
                .map(|i| ((i * 149 + 5) & 0x0fff) as u16)
                .collect();
            let sp16: Vec<u16> = (0..w * h)
                .map(|i| ((i * 199 + 11) & 0x0fff) as u16)
                .collect();

            for inv in [0, 1] {
                let mut exp8 = 0u32;
                let mut exp16 = 0u32;
                for y in 0..h {
                    for x in 0..w {
                        let m = msk[y * mstride + x] as i32;
                        let (a8, b8) = if inv == 0 {
                            (ref8[y * rstride + x] as i32, sp8[y * w + x] as i32)
                        } else {
                            (sp8[y * w + x] as i32, ref8[y * rstride + x] as i32)
                        };
                        let p8 = ((m * a8 + (64 - m) * b8 + 32) >> 6) as i16;
                        exp8 += (p8 as i32 - src8[y * sstride + x] as i32).unsigned_abs();

                        let (a16, b16) = if inv == 0 {
                            (ref16[y * rstride + x] as i32, sp16[y * w + x] as i32)
                        } else {
                            (sp16[y * w + x] as i32, ref16[y * rstride + x] as i32)
                        };
                        let p16 = ((m * a16 + (64 - m) * b16 + 32) >> 6) as u16;
                        exp16 += p16.abs_diff(src16[y * sstride + x]) as u32;
                    }
                }
                assert_eq!(
                    unsafe {
                        masked8(
                            src8.as_ptr(),
                            sstride as i32,
                            ref8.as_ptr(),
                            rstride as i32,
                            sp8.as_ptr(),
                            msk.as_ptr(),
                            mstride as i32,
                            inv,
                        )
                    },
                    exp8
                );
                assert_eq!(
                    unsafe {
                        masked16(
                            byte_ptr(src16.as_ptr()),
                            sstride as i32,
                            byte_ptr(ref16.as_ptr()),
                            rstride as i32,
                            byte_ptr(sp16.as_ptr()),
                            msk.as_ptr(),
                            mstride as i32,
                            inv,
                        )
                    },
                    exp16
                );
            }

            let mut exp_obmc8 = 0u32;
            let mut exp_obmc16 = 0u32;
            for y in 0..h {
                for x in 0..w {
                    let ws = wsrc[y * w + x];
                    let mk = obmc_mask[y * w + x];
                    let d8 = ws - ref8[y * rstride + x] as i32 * mk;
                    exp_obmc8 += (d8.unsigned_abs() + 2048) >> 12;
                    let d16 = ws - ref16[y * rstride + x] as i32 * mk;
                    exp_obmc16 += (d16.unsigned_abs() + 2048) >> 12;
                }
            }
            assert_eq!(
                unsafe {
                    obmc8(
                        ref8.as_ptr(),
                        rstride as i32,
                        wsrc.as_ptr(),
                        obmc_mask.as_ptr(),
                    )
                },
                exp_obmc8
            );
            assert_eq!(
                unsafe {
                    obmc16(
                        byte_ptr(ref16.as_ptr()),
                        rstride as i32,
                        wsrc.as_ptr(),
                        obmc_mask.as_ptr(),
                    )
                },
                exp_obmc16
            );
        }
    }
}
