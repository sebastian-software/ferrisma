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

// Ported from upstream/aom/aom_dsp/variance.c.
// Safe Rust cores with minimal `extern "C-unwind"` RTCD shims.

use core::marker::PhantomData;
use core::mem::MaybeUninit;

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;

/// A read-only 2D strided plane view of `height` rows, each `width` elements wide.
///
/// Unlike a flat `&[T]`, `Plane2D` supports arbitrary signed strides (including
/// zero, `< width`, or negative) without forming references over inter-row
/// padding or trailing padding past the final row.
#[derive(Clone, Copy)]
pub(crate) struct Plane2D<'a, T> {
    base: *const T,
    stride: isize,
    width: usize,
    height: usize,
    _marker: PhantomData<&'a T>,
}

impl<'a, T> Plane2D<'a, T> {
    /// Constructs a `Plane2D` from a contiguous slice of at least `width * height` elements.
    #[inline(always)]
    #[allow(dead_code)]
    pub(crate) fn from_slice(slice: &'a [T], width: usize, height: usize) -> Self {
        assert!(slice.len() >= width * height);
        Self {
            base: slice.as_ptr(),
            stride: width as isize,
            width,
            height,
            _marker: PhantomData,
        }
    }

    // SAFETY: caller guarantees that for every `y in 0..height`,
    // `base.offset((y as isize) * stride)` is properly aligned and points to
    // `width` initialized, readable `T` elements valid for `'a`, and that
    // `(y as isize) * stride` does not overflow `isize`.
    #[inline(always)]
    pub(crate) unsafe fn from_raw(
        base: *const T,
        stride: isize,
        width: usize,
        height: usize,
    ) -> Self {
        debug_assert!(height == 0 || width == 0 || !base.is_null());
        Self {
            base,
            stride,
            width,
            height,
            _marker: PhantomData,
        }
    }

    #[inline(always)]
    pub(crate) fn width(&self) -> usize {
        self.width
    }

    #[inline(always)]
    pub(crate) fn height(&self) -> usize {
        self.height
    }

    /// Returns row `y` as a slice of `self.width` elements.
    #[inline(always)]
    pub(crate) fn row(&self, y: usize) -> &'a [T] {
        assert!(y < self.height);
        if self.width == 0 {
            return &[];
        }
        // SAFETY: `y < self.height` is checked above; `Plane2D::from_raw` (or
        // `from_slice`) guarantees that `base.offset((y as isize) * stride)`
        // points to `self.width` initialized, aligned, readable elements for `'a`.
        unsafe {
            let ptr = self.base.offset((y as isize) * self.stride);
            core::slice::from_raw_parts(ptr, self.width)
        }
    }
}

#[forbid(unsafe_code)]
mod core_impl {
    use core::mem::MaybeUninit;

    use super::Plane2D;

    pub(super) const BILINEAR_FILTERS_2T: [[u8; 2]; 8] = [
        [128, 0],
        [112, 16],
        [96, 32],
        [80, 48],
        [64, 64],
        [48, 80],
        [32, 96],
        [16, 112],
    ];

    const GAU_FILTER: [[i32; 3]; 3] = [[1, 2, 1], [2, 4, 2], [1, 2, 1]];

    #[inline]
    pub(super) fn get_mb_ss(a: &[i16; 256]) -> u32 {
        let mut sum = 0u32;
        for &v in a {
            let x = v as i32;
            sum = sum.wrapping_add((x * x) as u32);
        }
        sum
    }

    #[inline]
    pub(super) fn variance_dyn(a: Plane2D<'_, u8>, b: Plane2D<'_, u8>) -> (u32, i32) {
        let w = a.width();
        let h = a.height();
        let mut tsum = 0i32;
        let mut tsse = 0u32;
        for y in 0..h {
            let ar = a.row(y);
            let br = b.row(y);
            for j in 0..w {
                let diff = ar[j] as i32 - br[j] as i32;
                tsum = tsum.wrapping_add(diff);
                tsse = tsse.wrapping_add((diff * diff) as u32);
            }
        }
        (tsse, tsum)
    }

    #[inline]
    pub(super) fn variance_block_stats<const W: usize, const H: usize>(
        a: Plane2D<'_, u8>,
        b: Plane2D<'_, u8>,
    ) -> (u32, i32) {
        let mut tsum = 0i32;
        let mut tsse = 0u32;
        for y in 0..H {
            let ar = &a.row(y)[..W];
            let br = &b.row(y)[..W];
            for j in 0..W {
                let diff = ar[j] as i32 - br[j] as i32;
                tsum = tsum.wrapping_add(diff);
                tsse = tsse.wrapping_add((diff * diff) as u32);
            }
        }
        (tsse, tsum)
    }

    #[inline]
    pub(super) fn variance_block<const W: usize, const H: usize>(
        a: Plane2D<'_, u8>,
        b: Plane2D<'_, u8>,
    ) -> (u32, u32) {
        let (sse, sum) = variance_block_stats::<W, H>(a, b);
        let var = sse.wrapping_sub(((sum as i64 * sum as i64) / (W * H) as i64) as u32);
        (var, sse)
    }

    #[inline]
    pub(super) fn var_sse_sum_8x8_quad(
        a: Plane2D<'_, u8>,
        b: Plane2D<'_, u8>,
    ) -> ([u32; 4], [i32; 4], [u32; 4], u32, i32) {
        let mut sse = [0u32; 4];
        let mut sum = [0i32; 4];
        let mut var = [0u32; 4];
        for k in 0..4 {
            let col = k * 8;
            let mut tsum = 0i32;
            let mut tsse = 0u32;
            for y in 0..8 {
                let ar = &a.row(y)[col..col + 8];
                let br = &b.row(y)[col..col + 8];
                for j in 0..8 {
                    let diff = ar[j] as i32 - br[j] as i32;
                    tsum = tsum.wrapping_add(diff);
                    tsse = tsse.wrapping_add((diff * diff) as u32);
                }
            }
            sse[k] = tsse;
            sum[k] = tsum;
            var[k] = tsse.wrapping_sub(((tsum as i64 * tsum as i64) >> 6) as u32);
        }
        let delta_sse = sse[0]
            .wrapping_add(sse[1])
            .wrapping_add(sse[2])
            .wrapping_add(sse[3]);
        let delta_sum = sum[0]
            .wrapping_add(sum[1])
            .wrapping_add(sum[2])
            .wrapping_add(sum[3]);
        (sse, sum, var, delta_sse, delta_sum)
    }

    #[inline]
    pub(super) fn var_sse_sum_16x16_dual(
        a: Plane2D<'_, u8>,
        b: Plane2D<'_, u8>,
    ) -> ([u32; 2], [u32; 2], u32, i32) {
        let mut sse = [0u32; 2];
        let mut sum = [0i32; 2];
        let mut var = [0u32; 2];
        for k in 0..2 {
            let col = k * 16;
            let mut tsum = 0i32;
            let mut tsse = 0u32;
            for y in 0..16 {
                let ar = &a.row(y)[col..col + 16];
                let br = &b.row(y)[col..col + 16];
                for j in 0..16 {
                    let diff = ar[j] as i32 - br[j] as i32;
                    tsum = tsum.wrapping_add(diff);
                    tsse = tsse.wrapping_add((diff * diff) as u32);
                }
            }
            sse[k] = tsse;
            sum[k] = tsum;
            var[k] = tsse.wrapping_sub(((tsum as i64 * tsum as i64) >> 8) as u32);
        }
        let delta_sse = sse[0].wrapping_add(sse[1]);
        let delta_sum = sum[0].wrapping_add(sum[1]);
        (sse, var, delta_sse, delta_sum)
    }

    #[inline(always)]
    fn bil_horiz_row_u8<const W: usize>(src_row: &[u8], out: &mut [u16; W], f0: i32, f1: i32) {
        let s0 = &src_row[..W];
        let s1 = &src_row[1..W + 1];
        for j in 0..W {
            out[j] = ((s0[j] as i32 * f0 + s1[j] as i32 * f1 + 64) >> 7) as u16;
        }
    }

    #[inline(always)]
    fn bil_vert_row_u8<const W: usize>(
        top: &[u16; W],
        bot: &[u16; W],
        out: &mut [u8; W],
        f0: i32,
        f1: i32,
    ) {
        for j in 0..W {
            out[j] = ((top[j] as i32 * f0 + bot[j] as i32 * f1 + 64) >> 7) as u8;
        }
    }

    #[inline(always)]
    fn bil_horiz_row_u16<const W: usize>(src_row: &[u16], out: &mut [u16; W], f0: i32, f1: i32) {
        let s0 = &src_row[..W];
        let s1 = &src_row[1..W + 1];
        for j in 0..W {
            out[j] = ((s0[j] as i32 * f0 + s1[j] as i32 * f1 + 64) >> 7) as u16;
        }
    }

    #[inline(always)]
    fn bil_vert_row_u16<const W: usize>(
        top: &[u16; W],
        bot: &[u16; W],
        out: &mut [u16; W],
        f0: i32,
        f1: i32,
    ) {
        for j in 0..W {
            out[j] = ((top[j] as i32 * f0 + bot[j] as i32 * f1 + 64) >> 7) as u16;
        }
    }

    #[inline]
    pub(super) fn highbd_bil_pass_planes(
        a0: Plane2D<'_, u16>,
        a1: Plane2D<'_, u16>,
        out: &mut [MaybeUninit<u16>],
        filter: [u8; 2],
    ) {
        let w = a0.width();
        let h = a0.height();
        let f0 = filter[0] as i32;
        let f1 = filter[1] as i32;
        for y in 0..h {
            let r0 = a0.row(y);
            let r1 = a1.row(y);
            let dst = &mut out[y * w..(y + 1) * w];
            for j in 0..w {
                dst[j].write(((r0[j] as i32 * f0 + r1[j] as i32 * f1 + 64) >> 7) as u16);
            }
        }
    }

    #[inline]
    pub(super) fn sub_pixel_variance_block<const W: usize, const H: usize>(
        a: Plane2D<'_, u8>,
        xoffset: usize,
        yoffset: usize,
        b: Plane2D<'_, u8>,
    ) -> (u32, u32) {
        let [xf0, xf1] = BILINEAR_FILTERS_2T[xoffset];
        let [yf0, yf1] = BILINEAR_FILTERS_2T[yoffset];
        let (xf0, xf1, yf0, yf1) = (xf0 as i32, xf1 as i32, yf0 as i32, yf1 as i32);

        let mut prev = [0u16; W];
        let mut curr = [0u16; W];
        let mut filt = [0u8; W];
        bil_horiz_row_u8::<W>(a.row(0), &mut prev, xf0, xf1);

        let mut tsum = 0i32;
        let mut tsse = 0u32;
        for y in 0..H {
            bil_horiz_row_u8::<W>(a.row(y + 1), &mut curr, xf0, xf1);
            bil_vert_row_u8::<W>(&prev, &curr, &mut filt, yf0, yf1);
            let br = &b.row(y)[..W];
            for j in 0..W {
                let diff = filt[j] as i32 - br[j] as i32;
                tsum = tsum.wrapping_add(diff);
                tsse = tsse.wrapping_add((diff * diff) as u32);
            }
            core::mem::swap(&mut prev, &mut curr);
        }
        let var = tsse.wrapping_sub(((tsum as i64 * tsum as i64) / (W * H) as i64) as u32);
        (var, tsse)
    }

    #[inline]
    pub(super) fn sub_pixel_avg_variance_block<const W: usize, const H: usize>(
        a: Plane2D<'_, u8>,
        xoffset: usize,
        yoffset: usize,
        b: Plane2D<'_, u8>,
        second_pred: &[u8],
    ) -> (u32, u32) {
        let [xf0, xf1] = BILINEAR_FILTERS_2T[xoffset];
        let [yf0, yf1] = BILINEAR_FILTERS_2T[yoffset];
        let (xf0, xf1, yf0, yf1) = (xf0 as i32, xf1 as i32, yf0 as i32, yf1 as i32);

        let mut prev = [0u16; W];
        let mut curr = [0u16; W];
        let mut filt = [0u8; W];
        bil_horiz_row_u8::<W>(a.row(0), &mut prev, xf0, xf1);

        let mut tsum = 0i32;
        let mut tsse = 0u32;
        for y in 0..H {
            bil_horiz_row_u8::<W>(a.row(y + 1), &mut curr, xf0, xf1);
            bil_vert_row_u8::<W>(&prev, &curr, &mut filt, yf0, yf1);
            let sp = &second_pred[y * W..(y + 1) * W];
            let br = &b.row(y)[..W];
            for j in 0..W {
                let avg = ((sp[j] as i32 + filt[j] as i32 + 1) >> 1) as u8;
                let diff = avg as i32 - br[j] as i32;
                tsum = tsum.wrapping_add(diff);
                tsse = tsse.wrapping_add((diff * diff) as u32);
            }
            core::mem::swap(&mut prev, &mut curr);
        }
        let var = tsse.wrapping_sub(((tsum as i64 * tsum as i64) / (W * H) as i64) as u32);
        (var, tsse)
    }

    #[inline]
    pub(super) fn masked_sub_pixel_variance_block<const W: usize, const H: usize>(
        src: Plane2D<'_, u8>,
        xoffset: usize,
        yoffset: usize,
        ref_plane: Plane2D<'_, u8>,
        second_pred: &[u8],
        msk: Plane2D<'_, u8>,
        invert_mask: bool,
    ) -> (u32, u32) {
        let [xf0, xf1] = BILINEAR_FILTERS_2T[xoffset];
        let [yf0, yf1] = BILINEAR_FILTERS_2T[yoffset];
        let (xf0, xf1, yf0, yf1) = (xf0 as i32, xf1 as i32, yf0 as i32, yf1 as i32);

        let mut prev = [0u16; W];
        let mut curr = [0u16; W];
        let mut filt = [0u8; W];
        bil_horiz_row_u8::<W>(src.row(0), &mut prev, xf0, xf1);

        let mut tsum = 0i32;
        let mut tsse = 0u32;
        for y in 0..H {
            bil_horiz_row_u8::<W>(src.row(y + 1), &mut curr, xf0, xf1);
            bil_vert_row_u8::<W>(&prev, &curr, &mut filt, yf0, yf1);
            let sp = &second_pred[y * W..(y + 1) * W];
            let mr = &msk.row(y)[..W];
            let rr = &ref_plane.row(y)[..W];
            for j in 0..W {
                let m = mr[j] as i32;
                let (s0, s1) = if invert_mask {
                    (sp[j] as i32, filt[j] as i32)
                } else {
                    (filt[j] as i32, sp[j] as i32)
                };
                let pred = ((m * s0 + (64 - m) * s1 + 32) >> 6) as u8;
                let diff = pred as i32 - rr[j] as i32;
                tsum = tsum.wrapping_add(diff);
                tsse = tsse.wrapping_add((diff * diff) as u32);
            }
            core::mem::swap(&mut prev, &mut curr);
        }
        let var = tsse.wrapping_sub(((tsum as i64 * tsum as i64) / (W * H) as i64) as u32);
        (var, tsse)
    }

    #[inline]
    pub(super) fn comp_avg_pred_out(
        comp_pred: &mut [MaybeUninit<u8>],
        pred: &[u8],
        ref_plane: Plane2D<'_, u8>,
    ) {
        let w = ref_plane.width();
        let h = ref_plane.height();
        for y in 0..h {
            let pr = &pred[y * w..(y + 1) * w];
            let rr = ref_plane.row(y);
            let dst = &mut comp_pred[y * w..(y + 1) * w];
            for j in 0..w {
                dst[j].write(((pr[j] as i32 + rr[j] as i32 + 1) >> 1) as u8);
            }
        }
    }

    #[inline]
    pub(super) fn comp_avg_pred_in_place(comp_pred: &mut [u8], pred: &[u8]) {
        for (dst, &p) in comp_pred.iter_mut().zip(pred.iter()) {
            *dst = ((p as i32 + *dst as i32 + 1) >> 1) as u8;
        }
    }

    #[inline]
    pub(super) fn highbd_comp_avg_pred_out(
        comp_pred: &mut [MaybeUninit<u16>],
        pred: &[u16],
        ref_plane: Plane2D<'_, u16>,
    ) {
        let w = ref_plane.width();
        let h = ref_plane.height();
        for y in 0..h {
            let pr = &pred[y * w..(y + 1) * w];
            let rr = ref_plane.row(y);
            let dst = &mut comp_pred[y * w..(y + 1) * w];
            for j in 0..w {
                dst[j].write(((pr[j] as i32 + rr[j] as i32 + 1) >> 1) as u16);
            }
        }
    }

    #[inline]
    pub(super) fn highbd_comp_avg_pred_in_place(comp_pred: &mut [u16], pred: &[u16]) {
        for (dst, &p) in comp_pred.iter_mut().zip(pred.iter()) {
            *dst = ((p as i32 + *dst as i32 + 1) >> 1) as u16;
        }
    }

    #[inline]
    pub(super) fn comp_mask_pred_out(
        comp_pred: &mut [MaybeUninit<u8>],
        pred: &[u8],
        ref_plane: Plane2D<'_, u8>,
        mask: Plane2D<'_, u8>,
        invert_mask: bool,
    ) {
        let w = ref_plane.width();
        let h = ref_plane.height();
        for y in 0..h {
            let pr = &pred[y * w..(y + 1) * w];
            let rr = ref_plane.row(y);
            let mr = mask.row(y);
            let dst = &mut comp_pred[y * w..(y + 1) * w];
            if invert_mask {
                for j in 0..w {
                    let m = mr[j] as i32;
                    dst[j].write(((m * pr[j] as i32 + (64 - m) * rr[j] as i32 + 32) >> 6) as u8);
                }
            } else {
                for j in 0..w {
                    let m = mr[j] as i32;
                    dst[j].write(((m * rr[j] as i32 + (64 - m) * pr[j] as i32 + 32) >> 6) as u8);
                }
            }
        }
    }

    #[inline]
    pub(super) fn comp_mask_pred_in_place(
        comp_pred: &mut [u8],
        pred: &[u8],
        mask: Plane2D<'_, u8>,
        invert_mask: bool,
    ) {
        let w = mask.width();
        let h = mask.height();
        for y in 0..h {
            let pr = &pred[y * w..(y + 1) * w];
            let mr = mask.row(y);
            let dst = &mut comp_pred[y * w..(y + 1) * w];
            if invert_mask {
                for j in 0..w {
                    let m = mr[j] as i32;
                    dst[j] = ((m * pr[j] as i32 + (64 - m) * dst[j] as i32 + 32) >> 6) as u8;
                }
            } else {
                for j in 0..w {
                    let m = mr[j] as i32;
                    dst[j] = ((m * dst[j] as i32 + (64 - m) * pr[j] as i32 + 32) >> 6) as u8;
                }
            }
        }
    }

    #[inline]
    pub(super) fn highbd_comp_mask_pred_out(
        comp_pred: &mut [MaybeUninit<u16>],
        pred: &[u16],
        ref_plane: Plane2D<'_, u16>,
        mask: Plane2D<'_, u8>,
        invert_mask: bool,
    ) {
        let w = ref_plane.width();
        let h = ref_plane.height();
        for y in 0..h {
            let pr = &pred[y * w..(y + 1) * w];
            let rr = ref_plane.row(y);
            let mr = mask.row(y);
            let dst = &mut comp_pred[y * w..(y + 1) * w];
            if invert_mask {
                for j in 0..w {
                    let m = mr[j] as i32;
                    dst[j].write(((m * pr[j] as i32 + (64 - m) * rr[j] as i32 + 32) >> 6) as u16);
                }
            } else {
                for j in 0..w {
                    let m = mr[j] as i32;
                    dst[j].write(((m * rr[j] as i32 + (64 - m) * pr[j] as i32 + 32) >> 6) as u16);
                }
            }
        }
    }

    #[inline]
    pub(super) fn highbd_comp_mask_pred_in_place(
        comp_pred: &mut [u16],
        pred: &[u16],
        mask: Plane2D<'_, u8>,
        invert_mask: bool,
    ) {
        let w = mask.width();
        let h = mask.height();
        for y in 0..h {
            let pr = &pred[y * w..(y + 1) * w];
            let mr = mask.row(y);
            let dst = &mut comp_pred[y * w..(y + 1) * w];
            if invert_mask {
                for j in 0..w {
                    let m = mr[j] as i32;
                    dst[j] = ((m * pr[j] as i32 + (64 - m) * dst[j] as i32 + 32) >> 6) as u16;
                }
            } else {
                for j in 0..w {
                    let m = mr[j] as i32;
                    dst[j] = ((m * dst[j] as i32 + (64 - m) * pr[j] as i32 + 32) >> 6) as u16;
                }
            }
        }
    }

    #[inline(always)]
    fn scale_highbd_stats<const BD: u32>(sse64: u64, sum64: i64) -> (u32, i32) {
        match BD {
            8 => (sse64 as u32, sum64 as i32),
            10 => (
                (sse64.wrapping_add(1 << 3) >> 4) as u32,
                (sum64.wrapping_add(1 << 1) >> 2) as i32,
            ),
            12 => (
                (sse64.wrapping_add(1 << 7) >> 8) as u32,
                (sum64.wrapping_add(1 << 3) >> 4) as i32,
            ),
            _ => unreachable!(),
        }
    }

    #[inline(always)]
    fn finalize_highbd_var<const BD: u32>(sse: u32, sum: i32, area: i64) -> u32 {
        let mean_sq = (sum as i64 * sum as i64) / area;
        if BD == 8 {
            sse.wrapping_sub(mean_sq as u32)
        } else {
            let var = sse as i64 - mean_sq;
            if var >= 0 {
                var as u32
            } else {
                0
            }
        }
    }

    #[inline]
    pub(super) fn highbd_variance64_dyn(a: Plane2D<'_, u16>, b: Plane2D<'_, u16>) -> (u64, i64) {
        let w = a.width();
        let h = a.height();
        let mut tsum = 0i64;
        let mut tsse = 0u64;
        for y in 0..h {
            let ar = a.row(y);
            let br = b.row(y);
            let mut lsum = 0i32;
            for j in 0..w {
                let diff = ar[j] as i32 - br[j] as i32;
                lsum = lsum.wrapping_add(diff);
                tsse = tsse.wrapping_add(diff.wrapping_mul(diff) as u32 as u64);
            }
            tsum = tsum.wrapping_add(lsum as i64);
        }
        (tsse, tsum)
    }

    #[inline]
    pub(super) fn highbd_variance_block_stats<const W: usize, const H: usize, const BD: u32>(
        a: Plane2D<'_, u16>,
        b: Plane2D<'_, u16>,
    ) -> (u32, i32) {
        let mut tsum = 0i64;
        let mut tsse = 0u64;
        for y in 0..H {
            let ar = &a.row(y)[..W];
            let br = &b.row(y)[..W];
            let mut lsum = 0i32;
            for j in 0..W {
                let diff = ar[j] as i32 - br[j] as i32;
                lsum = lsum.wrapping_add(diff);
                tsse = tsse.wrapping_add(diff.wrapping_mul(diff) as u32 as u64);
            }
            tsum = tsum.wrapping_add(lsum as i64);
        }
        scale_highbd_stats::<BD>(tsse, tsum)
    }

    #[inline]
    pub(super) fn highbd_variance_block<const W: usize, const H: usize, const BD: u32>(
        a: Plane2D<'_, u16>,
        b: Plane2D<'_, u16>,
    ) -> (u32, u32) {
        let (sse, sum) = highbd_variance_block_stats::<W, H, BD>(a, b);
        let var = finalize_highbd_var::<BD>(sse, sum, (W * H) as i64);
        (var, sse)
    }

    #[inline]
    pub(super) fn highbd_sub_pixel_variance_block<const W: usize, const H: usize, const BD: u32>(
        src: Plane2D<'_, u16>,
        xoffset: usize,
        yoffset: usize,
        dst: Plane2D<'_, u16>,
    ) -> (u32, u32) {
        let [xf0, xf1] = BILINEAR_FILTERS_2T[xoffset];
        let [yf0, yf1] = BILINEAR_FILTERS_2T[yoffset];
        let (xf0, xf1, yf0, yf1) = (xf0 as i32, xf1 as i32, yf0 as i32, yf1 as i32);

        let mut prev = [0u16; W];
        let mut curr = [0u16; W];
        let mut filt = [0u16; W];
        bil_horiz_row_u16::<W>(src.row(0), &mut prev, xf0, xf1);

        let mut tsum = 0i64;
        let mut tsse = 0u64;
        for y in 0..H {
            bil_horiz_row_u16::<W>(src.row(y + 1), &mut curr, xf0, xf1);
            bil_vert_row_u16::<W>(&prev, &curr, &mut filt, yf0, yf1);
            let dr = &dst.row(y)[..W];
            let mut lsum = 0i32;
            for j in 0..W {
                let diff = filt[j] as i32 - dr[j] as i32;
                lsum = lsum.wrapping_add(diff);
                tsse = tsse.wrapping_add(diff.wrapping_mul(diff) as u32 as u64);
            }
            tsum = tsum.wrapping_add(lsum as i64);
            core::mem::swap(&mut prev, &mut curr);
        }
        let (sse, sum) = scale_highbd_stats::<BD>(tsse, tsum);
        let var = finalize_highbd_var::<BD>(sse, sum, (W * H) as i64);
        (var, sse)
    }

    #[inline]
    pub(super) fn highbd_sub_pixel_avg_variance_block<
        const W: usize,
        const H: usize,
        const BD: u32,
    >(
        src: Plane2D<'_, u16>,
        xoffset: usize,
        yoffset: usize,
        dst: Plane2D<'_, u16>,
        second_pred: &[u16],
    ) -> (u32, u32) {
        let [xf0, xf1] = BILINEAR_FILTERS_2T[xoffset];
        let [yf0, yf1] = BILINEAR_FILTERS_2T[yoffset];
        let (xf0, xf1, yf0, yf1) = (xf0 as i32, xf1 as i32, yf0 as i32, yf1 as i32);

        let mut prev = [0u16; W];
        let mut curr = [0u16; W];
        let mut filt = [0u16; W];
        bil_horiz_row_u16::<W>(src.row(0), &mut prev, xf0, xf1);

        let mut tsum = 0i64;
        let mut tsse = 0u64;
        for y in 0..H {
            bil_horiz_row_u16::<W>(src.row(y + 1), &mut curr, xf0, xf1);
            bil_vert_row_u16::<W>(&prev, &curr, &mut filt, yf0, yf1);
            let sp = &second_pred[y * W..(y + 1) * W];
            let dr = &dst.row(y)[..W];
            let mut lsum = 0i32;
            for j in 0..W {
                let avg = ((sp[j] as i32 + filt[j] as i32 + 1) >> 1) as u16;
                let diff = avg as i32 - dr[j] as i32;
                lsum = lsum.wrapping_add(diff);
                tsse = tsse.wrapping_add(diff.wrapping_mul(diff) as u32 as u64);
            }
            tsum = tsum.wrapping_add(lsum as i64);
            core::mem::swap(&mut prev, &mut curr);
        }
        let (sse, sum) = scale_highbd_stats::<BD>(tsse, tsum);
        let var = finalize_highbd_var::<BD>(sse, sum, (W * H) as i64);
        (var, sse)
    }

    #[inline]
    pub(super) fn highbd_masked_sub_pixel_variance_block<
        const W: usize,
        const H: usize,
        const BD: u32,
    >(
        src: Plane2D<'_, u16>,
        xoffset: usize,
        yoffset: usize,
        ref_plane: Plane2D<'_, u16>,
        second_pred: &[u16],
        msk: Plane2D<'_, u8>,
        invert_mask: bool,
    ) -> (u32, u32) {
        let [xf0, xf1] = BILINEAR_FILTERS_2T[xoffset];
        let [yf0, yf1] = BILINEAR_FILTERS_2T[yoffset];
        let (xf0, xf1, yf0, yf1) = (xf0 as i32, xf1 as i32, yf0 as i32, yf1 as i32);

        let mut prev = [0u16; W];
        let mut curr = [0u16; W];
        let mut filt = [0u16; W];
        bil_horiz_row_u16::<W>(src.row(0), &mut prev, xf0, xf1);

        let mut tsum = 0i64;
        let mut tsse = 0u64;
        for y in 0..H {
            bil_horiz_row_u16::<W>(src.row(y + 1), &mut curr, xf0, xf1);
            bil_vert_row_u16::<W>(&prev, &curr, &mut filt, yf0, yf1);
            let sp = &second_pred[y * W..(y + 1) * W];
            let mr = &msk.row(y)[..W];
            let rr = &ref_plane.row(y)[..W];
            let mut lsum = 0i32;
            for j in 0..W {
                let m = mr[j] as i32;
                let (s0, s1) = if invert_mask {
                    (sp[j] as i32, filt[j] as i32)
                } else {
                    (filt[j] as i32, sp[j] as i32)
                };
                let pred = ((m * s0 + (64 - m) * s1 + 32) >> 6) as u16;
                let diff = pred as i32 - rr[j] as i32;
                lsum = lsum.wrapping_add(diff);
                tsse = tsse.wrapping_add(diff.wrapping_mul(diff) as u32 as u64);
            }
            tsum = tsum.wrapping_add(lsum as i64);
            core::mem::swap(&mut prev, &mut curr);
        }
        let (sse, sum) = scale_highbd_stats::<BD>(tsse, tsum);
        let var = finalize_highbd_var::<BD>(sse, sum, (W * H) as i64);
        (var, sse)
    }

    #[inline(always)]
    fn round_shift_signed_12(val: i32) -> i32 {
        if val < 0 {
            -((val.wrapping_neg().wrapping_add(1 << 11)) >> 12)
        } else {
            val.wrapping_add(1 << 11) >> 12
        }
    }

    #[inline]
    pub(super) fn obmc_variance_block<const W: usize, const H: usize>(
        pre: Plane2D<'_, u8>,
        wsrc: &[i32],
        mask: &[i32],
    ) -> (u32, u32) {
        let mut tsum = 0i32;
        let mut tsse = 0u32;
        for y in 0..H {
            let pr = &pre.row(y)[..W];
            let wr = &wsrc[y * W..(y + 1) * W];
            let mr = &mask[y * W..(y + 1) * W];
            for j in 0..W {
                let raw = wr[j].wrapping_sub((pr[j] as i32).wrapping_mul(mr[j]));
                let diff = round_shift_signed_12(raw);
                tsum = tsum.wrapping_add(diff);
                tsse = tsse.wrapping_add(diff.wrapping_mul(diff) as u32);
            }
        }
        let var = tsse.wrapping_sub(((tsum as i64 * tsum as i64) / (W * H) as i64) as u32);
        (var, tsse)
    }

    #[inline]
    pub(super) fn obmc_sub_pixel_variance_block<const W: usize, const H: usize>(
        pre: Plane2D<'_, u8>,
        xoffset: usize,
        yoffset: usize,
        wsrc: &[i32],
        mask: &[i32],
    ) -> (u32, u32) {
        let [xf0, xf1] = BILINEAR_FILTERS_2T[xoffset];
        let [yf0, yf1] = BILINEAR_FILTERS_2T[yoffset];
        let (xf0, xf1, yf0, yf1) = (xf0 as i32, xf1 as i32, yf0 as i32, yf1 as i32);

        let mut prev = [0u16; W];
        let mut curr = [0u16; W];
        let mut filt = [0u8; W];
        bil_horiz_row_u8::<W>(pre.row(0), &mut prev, xf0, xf1);

        let mut tsum = 0i32;
        let mut tsse = 0u32;
        for y in 0..H {
            bil_horiz_row_u8::<W>(pre.row(y + 1), &mut curr, xf0, xf1);
            bil_vert_row_u8::<W>(&prev, &curr, &mut filt, yf0, yf1);
            let wr = &wsrc[y * W..(y + 1) * W];
            let mr = &mask[y * W..(y + 1) * W];
            for j in 0..W {
                let raw = wr[j].wrapping_sub((filt[j] as i32).wrapping_mul(mr[j]));
                let diff = round_shift_signed_12(raw);
                tsum = tsum.wrapping_add(diff);
                tsse = tsse.wrapping_add(diff.wrapping_mul(diff) as u32);
            }
            core::mem::swap(&mut prev, &mut curr);
        }
        let var = tsse.wrapping_sub(((tsum as i64 * tsum as i64) / (W * H) as i64) as u32);
        (var, tsse)
    }

    #[inline]
    pub(super) fn highbd_obmc_variance_block<const W: usize, const H: usize, const BD: u32>(
        pre: Plane2D<'_, u16>,
        wsrc: &[i32],
        mask: &[i32],
    ) -> (u32, u32) {
        let mut tsum = 0i64;
        let mut tsse = 0u64;
        for y in 0..H {
            let pr = &pre.row(y)[..W];
            let wr = &wsrc[y * W..(y + 1) * W];
            let mr = &mask[y * W..(y + 1) * W];
            for j in 0..W {
                let raw = wr[j].wrapping_sub((pr[j] as i32).wrapping_mul(mr[j]));
                let diff = round_shift_signed_12(raw);
                tsum = tsum.wrapping_add(diff as i64);
                tsse = tsse.wrapping_add(diff.wrapping_mul(diff) as u64);
            }
        }
        let (sse, sum) = scale_highbd_stats::<BD>(tsse, tsum);
        let var = finalize_highbd_var::<BD>(sse, sum, (W * H) as i64);
        (var, sse)
    }

    #[inline]
    pub(super) fn highbd_obmc_sub_pixel_variance_block<
        const W: usize,
        const H: usize,
        const BD: u32,
    >(
        pre: Plane2D<'_, u16>,
        xoffset: usize,
        yoffset: usize,
        wsrc: &[i32],
        mask: &[i32],
    ) -> (u32, u32) {
        let [xf0, xf1] = BILINEAR_FILTERS_2T[xoffset];
        let [yf0, yf1] = BILINEAR_FILTERS_2T[yoffset];
        let (xf0, xf1, yf0, yf1) = (xf0 as i32, xf1 as i32, yf0 as i32, yf1 as i32);

        let mut prev = [0u16; W];
        let mut curr = [0u16; W];
        let mut filt = [0u16; W];
        bil_horiz_row_u16::<W>(pre.row(0), &mut prev, xf0, xf1);

        let mut tsum = 0i64;
        let mut tsse = 0u64;
        for y in 0..H {
            bil_horiz_row_u16::<W>(pre.row(y + 1), &mut curr, xf0, xf1);
            bil_vert_row_u16::<W>(&prev, &curr, &mut filt, yf0, yf1);
            let wr = &wsrc[y * W..(y + 1) * W];
            let mr = &mask[y * W..(y + 1) * W];
            for j in 0..W {
                let raw = wr[j].wrapping_sub((filt[j] as i32).wrapping_mul(mr[j]));
                let diff = round_shift_signed_12(raw);
                tsum = tsum.wrapping_add(diff as i64);
                tsse = tsse.wrapping_add(diff.wrapping_mul(diff) as u64);
            }
            core::mem::swap(&mut prev, &mut curr);
        }
        let (sse, sum) = scale_highbd_stats::<BD>(tsse, tsum);
        let var = finalize_highbd_var::<BD>(sse, sum, (W * H) as i64);
        (var, sse)
    }

    #[inline]
    pub(super) fn mse_wxh_16bit(dst: Plane2D<'_, u8>, src: Plane2D<'_, u16>) -> u64 {
        let w = dst.width();
        let h = dst.height();
        let mut sum = 0u64;
        for y in 0..h {
            let dr = dst.row(y);
            let sr = src.row(y);
            for j in 0..w {
                let e = dr[j] as i32 - sr[j] as i32;
                sum = sum.wrapping_add(e.wrapping_mul(e) as u64);
            }
        }
        sum
    }

    #[inline]
    pub(super) fn mse_16xh_16bit(dst: Plane2D<'_, u8>, src: &[u16], w: usize, h: usize) -> u64 {
        let num_blks = 16 / w;
        let blk_size = w * h;
        let mut sum = 0u64;
        for blk in 0..num_blks {
            let col = blk * w;
            let sblk = &src[blk * blk_size..(blk + 1) * blk_size];
            for y in 0..h {
                let dr = &dst.row(y)[col..col + w];
                let sr = &sblk[y * w..(y + 1) * w];
                for j in 0..w {
                    let e = dr[j] as i32 - sr[j] as i32;
                    sum = sum.wrapping_add(e.wrapping_mul(e) as u64);
                }
            }
        }
        sum
    }

    #[inline]
    pub(super) fn mse_wxh_16bit_highbd(dst: Plane2D<'_, u16>, src: Plane2D<'_, u16>) -> u64 {
        let w = dst.width();
        let h = dst.height();
        let mut sum = 0u64;
        for y in 0..h {
            let dr = dst.row(y);
            let sr = src.row(y);
            for j in 0..w {
                let e = dr[j] as i32 - sr[j] as i32;
                sum = sum.wrapping_add(e.wrapping_mul(e) as u64);
            }
        }
        sum
    }

    #[inline]
    pub(super) fn calc_variance_stat<T: Copy + Default + Into<i32>>(src: Plane2D<'_, T>) -> i64 {
        let bw = src.width();
        let bh = src.height();
        if bw == 0 || bh == 0 {
            return 0;
        }
        let mut dclevel = [T::default(); 16900];
        let pstride = bw + 2;
        for row in 0..bh + 2 {
            let sy = if row == 0 {
                0
            } else if row == bh + 1 {
                bh - 1
            } else {
                row - 1
            };
            let srow = src.row(sy);
            let dst = &mut dclevel[row * pstride..(row + 1) * pstride];
            dst[0] = srow[0];
            dst[1..=bw].copy_from_slice(&srow[..bw]);
            dst[bw + 1] = srow[bw - 1];
        }
        let mut var_stats = 0i64;
        for y in 0..bh {
            let r0 = &dclevel[y * pstride..];
            let r1 = &dclevel[(y + 1) * pstride..];
            let r2 = &dclevel[(y + 2) * pstride..];
            for x in 0..bw {
                let sum = (r0[x].into() * GAU_FILTER[0][0]
                    + r0[x + 1].into() * GAU_FILTER[0][1]
                    + r0[x + 2].into() * GAU_FILTER[0][2]
                    + r1[x].into() * GAU_FILTER[1][0]
                    + r1[x + 1].into() * GAU_FILTER[1][1]
                    + r1[x + 2].into() * GAU_FILTER[1][2]
                    + r2[x].into() * GAU_FILTER[2][0]
                    + r2[x + 1].into() * GAU_FILTER[2][1]
                    + r2[x + 2].into() * GAU_FILTER[2][2])
                    >> 4;
                let diff = (r1[x + 1].into() - sum) as i64;
                var_stats += diff * diff;
            }
        }
        var_stats << 4
    }
}

// SAFETY: caller guarantees `a` points to 256 initialized, readable, aligned `i16` values.
pub unsafe extern "C-unwind" fn aom_get_mb_ss_c(a: *const i16) -> u32 {
    let slice: &[i16; 256] = &*(a as *const [i16; 256]);
    core_impl::get_mb_ss(slice)
}

// SAFETY: caller guarantees `a` and `b` point to valid strided 2D buffers of `w x h` bytes.
pub unsafe extern "C-unwind" fn aom_sse_odd_size(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    w: i32,
    h: i32,
) -> u32 {
    if w <= 0 || h <= 0 {
        return 0;
    }
    let (w, h) = (w as usize, h as usize);
    let pa = Plane2D::from_raw(a, a_stride as isize, w, h);
    let pb = Plane2D::from_raw(b, b_stride as isize, w, h);
    core_impl::variance_dyn(pa, pb).0
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x8 strided byte buffers,
// `sse8x8`, `sum8x8`, and `var8x8` each point to 4 writable elements, and `tot_sse`
// and `tot_sum` point to initialized, writable accumulators.
pub unsafe extern "C-unwind" fn aom_get_var_sse_sum_8x8_quad_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse8x8: *mut u32,
    sum8x8: *mut i32,
    tot_sse: *mut u32,
    tot_sum: *mut i32,
    var8x8: *mut u32,
) {
    let pa = Plane2D::from_raw(a, a_stride as isize, 32, 8);
    let pb = Plane2D::from_raw(b, b_stride as isize, 32, 8);
    let (sse, sum, var, delta_sse, delta_sum) = core_impl::var_sse_sum_8x8_quad(pa, pb);
    for i in 0..4 {
        sse8x8.add(i).write(sse[i]);
        sum8x8.add(i).write(sum[i]);
        var8x8.add(i).write(var[i]);
    }
    *tot_sse = (*tot_sse).wrapping_add(delta_sse);
    *tot_sum = (*tot_sum).wrapping_add(delta_sum);
}

// SAFETY: caller guarantees `src_ptr` and `ref_ptr` point to valid 32x16 strided byte
// buffers, `sse16x16` and `var16x16` each point to 2 writable elements, and `tot_sse`
// and `tot_sum` point to initialized, writable accumulators.
pub unsafe extern "C-unwind" fn aom_get_var_sse_sum_16x16_dual_c(
    src_ptr: *const u8,
    source_stride: i32,
    ref_ptr: *const u8,
    ref_stride: i32,
    sse16x16: *mut u32,
    tot_sse: *mut u32,
    tot_sum: *mut i32,
    var16x16: *mut u32,
) {
    let pa = Plane2D::from_raw(src_ptr, source_stride as isize, 32, 16);
    let pb = Plane2D::from_raw(ref_ptr, ref_stride as isize, 32, 16);
    let (sse, var, delta_sse, delta_sum) = core_impl::var_sse_sum_16x16_dual(pa, pb);
    for i in 0..2 {
        sse16x16.add(i).write(sse[i]);
        var16x16.add(i).write(var[i]);
    }
    *tot_sse = (*tot_sse).wrapping_add(delta_sse);
    *tot_sum = (*tot_sum).wrapping_add(delta_sum);
}

// SAFETY: caller guarantees `pred` points to `width * height` readable bytes, `ref_0`
// points to a `width x height` strided byte buffer, and `comp_pred` points to
// `width * height` writable bytes (either disjoint from `pred`/`ref_0`, or equal to
// `ref_0` with `ref_stride == width` for in-place averaging).
pub unsafe extern "C-unwind" fn aom_comp_avg_pred_c(
    comp_pred: *mut u8,
    pred: *const u8,
    width: i32,
    height: i32,
    ref_0: *const u8,
    ref_stride: i32,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let (w, h) = (width as usize, height as usize);
    let pred_s = core::slice::from_raw_parts(pred, w * h);
    if core::ptr::eq(comp_pred, ref_0) && ref_stride == width {
        let dst = core::slice::from_raw_parts_mut(comp_pred, w * h);
        core_impl::comp_avg_pred_in_place(dst, pred_s);
    } else {
        let ref_p = Plane2D::from_raw(ref_0, ref_stride as isize, w, h);
        let dst = core::slice::from_raw_parts_mut(comp_pred.cast::<MaybeUninit<u8>>(), w * h);
        core_impl::comp_avg_pred_out(dst, pred_s, ref_p);
    }
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` high-bitdepth
// handles covering `w x h` `u16` samples at strides `a_stride` and `b_stride`.
pub unsafe extern "C-unwind" fn aom_highbd_sse_odd_size(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    w: i32,
    h: i32,
) -> u64 {
    if w <= 0 || h <= 0 {
        return 0;
    }
    let (w, h) = (w as usize, h as usize);
    let pa = Plane2D::from_raw(CONVERT_TO_SHORTPTR(a), a_stride as isize, w, h);
    let pb = Plane2D::from_raw(CONVERT_TO_SHORTPTR(b), b_stride as isize, w, h);
    core_impl::highbd_variance64_dyn(pa, pb).0
}

// SAFETY: caller guarantees `src_ptr8` is a valid `CONVERT_TO_BYTEPTR` high-bitdepth
// handle readable at both `src` and `src.offset(pixel_step)` over `output_width x output_height`
// with row stride `src_pixels_per_line`, `output_ptr` points to `output_width * output_height`
// writable `u16`s disjoint from `src`, and `filter` points to 2 readable bytes.
pub unsafe extern "C-unwind" fn aom_highbd_var_filter_block2d_bil_first_pass(
    src_ptr8: *const u8,
    output_ptr: *mut u16,
    src_pixels_per_line: u32,
    pixel_step: i32,
    output_height: u32,
    output_width: u32,
    filter: *const u8,
) {
    let (w, h) = (output_width as usize, output_height as usize);
    if w == 0 || h == 0 {
        return;
    }
    let src = CONVERT_TO_SHORTPTR(src_ptr8) as *const u16;
    let stride = src_pixels_per_line as isize;
    let a0 = Plane2D::from_raw(src, stride, w, h);
    let a1 = Plane2D::from_raw(src.offset(pixel_step as isize), stride, w, h);
    let out = core::slice::from_raw_parts_mut(output_ptr.cast::<MaybeUninit<u16>>(), w * h);
    let f = [*filter, *filter.add(1)];
    core_impl::highbd_bil_pass_planes(a0, a1, out, f);
}

// SAFETY: caller guarantees `src_ptr` is readable at both `src_ptr` and
// `src_ptr.offset(pixel_step)` over `output_width x output_height` with row stride
// `src_pixels_per_line`, `output_ptr` points to `output_width * output_height`
// writable `u16`s disjoint from `src_ptr`, and `filter` points to 2 readable bytes.
pub unsafe extern "C-unwind" fn aom_highbd_var_filter_block2d_bil_second_pass(
    src_ptr: *const u16,
    output_ptr: *mut u16,
    src_pixels_per_line: u32,
    pixel_step: u32,
    output_height: u32,
    output_width: u32,
    filter: *const u8,
) {
    let (w, h) = (output_width as usize, output_height as usize);
    if w == 0 || h == 0 {
        return;
    }
    let stride = src_pixels_per_line as isize;
    let a0 = Plane2D::from_raw(src_ptr, stride, w, h);
    let a1 = Plane2D::from_raw(src_ptr.offset(pixel_step as isize), stride, w, h);
    let out = core::slice::from_raw_parts_mut(output_ptr.cast::<MaybeUninit<u16>>(), w * h);
    let f = [*filter, *filter.add(1)];
    core_impl::highbd_bil_pass_planes(a0, a1, out, f);
}

// SAFETY: caller guarantees `comp_pred8`, `pred8`, and `ref8` are valid
// `CONVERT_TO_BYTEPTR` high-bitdepth handles for `width x height` `u16` blocks,
// with `comp_pred8` either disjoint from `pred8`/`ref8` or equal to `ref8` with
// `ref_stride == width`.
pub unsafe extern "C-unwind" fn aom_highbd_comp_avg_pred_c(
    comp_pred8: *mut u8,
    pred8: *const u8,
    width: i32,
    height: i32,
    ref8: *const u8,
    ref_stride: i32,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let (w, h) = (width as usize, height as usize);
    let comp_pred = CONVERT_TO_SHORTPTR(comp_pred8);
    let pred = CONVERT_TO_SHORTPTR(pred8) as *const u16;
    let ref_0 = CONVERT_TO_SHORTPTR(ref8) as *const u16;
    let pred_s = core::slice::from_raw_parts(pred, w * h);
    if core::ptr::eq(comp_pred, ref_0) && ref_stride == width {
        let dst = core::slice::from_raw_parts_mut(comp_pred, w * h);
        core_impl::highbd_comp_avg_pred_in_place(dst, pred_s);
    } else {
        let ref_p = Plane2D::from_raw(ref_0, ref_stride as isize, w, h);
        let dst = core::slice::from_raw_parts_mut(comp_pred.cast::<MaybeUninit<u16>>(), w * h);
        core_impl::highbd_comp_avg_pred_out(dst, pred_s, ref_p);
    }
}

// SAFETY: caller guarantees `pred`, `ref_0`, and `mask` cover `width x height` readable
// bytes at their respective strides, and `comp_pred` points to `width * height` writable
// bytes (either disjoint from the inputs, or equal to `ref_0` with `ref_stride == width`
// for in-place blending as used by `reconinter_enc`).
pub unsafe extern "C-unwind" fn aom_comp_mask_pred_c(
    comp_pred: *mut u8,
    pred: *const u8,
    width: i32,
    height: i32,
    ref_0: *const u8,
    ref_stride: i32,
    mask: *const u8,
    mask_stride: i32,
    invert_mask: i32,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let (w, h) = (width as usize, height as usize);
    let pred_s = core::slice::from_raw_parts(pred, w * h);
    let mask_p = Plane2D::from_raw(mask, mask_stride as isize, w, h);
    let inv = invert_mask != 0;
    if core::ptr::eq(comp_pred, ref_0) && ref_stride == width {
        let dst = core::slice::from_raw_parts_mut(comp_pred, w * h);
        core_impl::comp_mask_pred_in_place(dst, pred_s, mask_p, inv);
    } else {
        let ref_p = Plane2D::from_raw(ref_0, ref_stride as isize, w, h);
        let dst = core::slice::from_raw_parts_mut(comp_pred.cast::<MaybeUninit<u8>>(), w * h);
        core_impl::comp_mask_pred_out(dst, pred_s, ref_p, mask_p, inv);
    }
}

// SAFETY: caller guarantees `comp_pred8`, `pred8`, and `ref8` are valid
// `CONVERT_TO_BYTEPTR` high-bitdepth handles and `mask` covers `width x height` bytes
// at `mask_stride`, with `comp_pred8` either disjoint from the inputs or equal to `ref8`
// with `ref_stride == width` for in-place blending.
pub unsafe extern "C-unwind" fn aom_highbd_comp_mask_pred_c(
    comp_pred8: *mut u8,
    pred8: *const u8,
    width: i32,
    height: i32,
    ref8: *const u8,
    ref_stride: i32,
    mask: *const u8,
    mask_stride: i32,
    invert_mask: i32,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let (w, h) = (width as usize, height as usize);
    let comp_pred = CONVERT_TO_SHORTPTR(comp_pred8);
    let pred = CONVERT_TO_SHORTPTR(pred8) as *const u16;
    let ref_0 = CONVERT_TO_SHORTPTR(ref8) as *const u16;
    let pred_s = core::slice::from_raw_parts(pred, w * h);
    let mask_p = Plane2D::from_raw(mask, mask_stride as isize, w, h);
    let inv = invert_mask != 0;
    if core::ptr::eq(comp_pred, ref_0) && ref_stride == width {
        let dst = core::slice::from_raw_parts_mut(comp_pred, w * h);
        core_impl::highbd_comp_mask_pred_in_place(dst, pred_s, mask_p, inv);
    } else {
        let ref_p = Plane2D::from_raw(ref_0, ref_stride as isize, w, h);
        let dst = core::slice::from_raw_parts_mut(comp_pred.cast::<MaybeUninit<u16>>(), w * h);
        core_impl::highbd_comp_mask_pred_out(dst, pred_s, ref_p, mask_p, inv);
    }
}

// SAFETY: caller guarantees `dst` and `src` point to valid `w x h` strided buffers.
pub unsafe extern "C-unwind" fn aom_mse_wxh_16bit_c(
    dst: *mut u8,
    dstride: i32,
    src: *mut u16,
    sstride: i32,
    w: i32,
    h: i32,
) -> u64 {
    if w <= 0 || h <= 0 {
        return 0;
    }
    let (w, h) = (w as usize, h as usize);
    let pd = Plane2D::from_raw(dst as *const u8, dstride as isize, w, h);
    let ps = Plane2D::from_raw(src as *const u16, sstride as isize, w, h);
    core_impl::mse_wxh_16bit(pd, ps)
}

// SAFETY: caller guarantees `dst` covers `(16 / w) * w` columns by `h` rows at `dstride`,
// and `src` points to `(16 / w) * w * h` readable `u16` elements.
pub unsafe extern "C-unwind" fn aom_mse_16xh_16bit_c(
    dst: *mut u8,
    dstride: i32,
    src: *mut u16,
    w: i32,
    h: i32,
) -> u64 {
    if w <= 0 || h <= 0 {
        return 0;
    }
    let (w, h) = (w as usize, h as usize);
    let num_blks = 16 / w;
    if num_blks == 0 {
        return 0;
    }
    let pd = Plane2D::from_raw(dst as *const u8, dstride as isize, num_blks * w, h);
    let ps = core::slice::from_raw_parts(src as *const u16, num_blks * w * h);
    core_impl::mse_16xh_16bit(pd, ps, w, h)
}

// SAFETY: caller guarantees `dst` and `src` point to valid `w x h` strided `u16` buffers.
pub unsafe extern "C-unwind" fn aom_mse_wxh_16bit_highbd_c(
    dst: *mut u16,
    dstride: i32,
    src: *mut u16,
    sstride: i32,
    w: i32,
    h: i32,
) -> u64 {
    if w <= 0 || h <= 0 {
        return 0;
    }
    let (w, h) = (w as usize, h as usize);
    let pd = Plane2D::from_raw(dst as *const u16, dstride as isize, w, h);
    let ps = Plane2D::from_raw(src as *const u16, sstride as isize, w, h);
    core_impl::mse_wxh_16bit_highbd(pd, ps)
}

// SAFETY: caller guarantees `src` points to a valid `bw x bh` strided byte buffer
// with `bw <= 128` and `bh <= 128`.
pub unsafe extern "C-unwind" fn aom_calc_variance_stat_c(
    src: *const u8,
    stride: i32,
    bw: i32,
    bh: i32,
) -> i64 {
    if bw <= 0 || bh <= 0 {
        return 0;
    }
    let ps = Plane2D::from_raw(src, stride as isize, bw as usize, bh as usize);
    core_impl::calc_variance_stat(ps)
}

// SAFETY: caller guarantees `src` points to a valid `bw x bh` strided `u16` buffer
// with `bw <= 128` and `bh <= 128`.
pub unsafe extern "C-unwind" fn aom_highbd_calc_variance_stat_c(
    src: *const u16,
    stride: i32,
    bw: i32,
    bh: i32,
) -> i64 {
    if bw <= 0 || bh <= 0 {
        return 0;
    }
    let ps = Plane2D::from_raw(src, stride as isize, bw as usize, bh as usize);
    core_impl::calc_variance_stat(ps)
}

// SAFETY: caller guarantees `a` and `b` point to valid `W x H` strided byte buffers
// and `sse` is valid for a single `u32` write.
#[inline(always)]
unsafe fn variance_lbd_shim<const W: usize, const H: usize>(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let pa = Plane2D::from_raw(a, a_stride as isize, W, H);
    let pb = Plane2D::from_raw(b, b_stride as isize, W, H);
    let (var, sse_val) = core_impl::variance_block::<W, H>(pa, pb);
    sse.write(sse_val);
    var
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` high-bitdepth
// handles covering `W x H` `u16`s at their strides and `sse` is valid for a `u32` write.
#[inline(always)]
unsafe fn variance_hbd_shim<const W: usize, const H: usize, const BD: u32>(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let pa = Plane2D::from_raw(CONVERT_TO_SHORTPTR(a), a_stride as isize, W, H);
    let pb = Plane2D::from_raw(CONVERT_TO_SHORTPTR(b), b_stride as isize, W, H);
    let (var, sse_val) = core_impl::highbd_variance_block::<W, H, BD>(pa, pb);
    sse.write(sse_val);
    var
}

// SAFETY: caller guarantees `a` and `b` point to valid `W x H` strided byte buffers
// and `sse` is valid for a single `u32` write.
#[inline(always)]
unsafe fn mse_lbd_shim<const W: usize, const H: usize>(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    let pa = Plane2D::from_raw(a, a_stride as isize, W, H);
    let pb = Plane2D::from_raw(b, b_stride as isize, W, H);
    let sse_val = core_impl::variance_block_stats::<W, H>(pa, pb).0;
    sse.write(sse_val);
    sse_val
}

// SAFETY: caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR`
// high-bitdepth handles covering `W x H` `u16`s and `sse` is valid for a `u32` write.
#[inline(always)]
unsafe fn mse_hbd_shim<const W: usize, const H: usize, const BD: u32>(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    let ps = Plane2D::from_raw(CONVERT_TO_SHORTPTR(src), src_stride as isize, W, H);
    let pr = Plane2D::from_raw(CONVERT_TO_SHORTPTR(ref_0), ref_stride as isize, W, H);
    let sse_val = core_impl::highbd_variance_block_stats::<W, H, BD>(ps, pr).0;
    sse.write(sse_val);
    sse_val
}

// SAFETY: caller guarantees `a` and `b` point to valid 128x128 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance128x128_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<128, 128>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 128x64 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance128x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<128, 64>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x128 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance64x128_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<64, 128>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x64 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance64x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<64, 64>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x32 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance64x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<64, 32>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x64 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance32x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<32, 64>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x32 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance32x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<32, 32>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x16 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance32x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<32, 16>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x32 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance16x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<16, 32>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x16 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance16x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<16, 16>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x8 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance16x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<16, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x16 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance8x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<8, 16>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x8 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance8x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<8, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x4 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance8x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<8, 4>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 4x8 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance4x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<4, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 4x4 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance4x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<4, 4>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 4x16 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance4x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<4, 16>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x4 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance16x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<16, 4>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x32 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance8x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<8, 32>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 32x8 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance32x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<32, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x64 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance16x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<16, 64>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 64x16 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_variance64x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_lbd_shim::<64, 16>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 128x128 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance128x128_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<128, 128, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 128x64 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance128x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<128, 64, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 64x128 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance64x128_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<64, 128, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 64x64 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance64x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<64, 64, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 64x32 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance64x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<64, 32, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 32x64 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance32x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<32, 64, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 32x32 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance32x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<32, 32, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 32x16 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance32x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<32, 16, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 16x32 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance16x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<16, 32, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 16x16 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance16x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<16, 16, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 16x8 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance16x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<16, 8, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 8x16 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance8x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<8, 16, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 8x8 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance8x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<8, 8, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 8x4 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance8x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<8, 4, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 4x8 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance4x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<4, 8, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 4x4 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance4x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<4, 4, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 4x16 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance4x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<4, 16, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 16x4 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance16x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<16, 4, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 8x32 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance8x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<8, 32, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 32x8 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance32x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<32, 8, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 16x64 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance16x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<16, 64, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 8-bit handles
// covering 64x16 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_variance64x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<64, 16, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 128x128 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance128x128_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<128, 128, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 128x64 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance128x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<128, 64, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 64x128 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance64x128_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<64, 128, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 64x64 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance64x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<64, 64, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 64x32 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance64x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<64, 32, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 32x64 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance32x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<32, 64, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 32x32 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance32x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<32, 32, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 32x16 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance32x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<32, 16, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 16x32 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance16x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<16, 32, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 16x16 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance16x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<16, 16, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 16x8 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance16x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<16, 8, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 8x16 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance8x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<8, 16, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 8x8 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance8x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<8, 8, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 8x4 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance8x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<8, 4, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 4x8 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance4x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<4, 8, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 4x4 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance4x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<4, 4, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 4x16 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance4x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<4, 16, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 16x4 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance16x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<16, 4, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 8x32 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance8x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<8, 32, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 32x8 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance32x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<32, 8, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 16x64 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance16x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<16, 64, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 10-bit handles
// covering 64x16 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_variance64x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<64, 16, 10>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 128x128 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance128x128_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<128, 128, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 128x64 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance128x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<128, 64, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 64x128 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance64x128_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<64, 128, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 64x64 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance64x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<64, 64, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 64x32 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance64x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<64, 32, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 32x64 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance32x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<32, 64, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 32x32 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance32x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<32, 32, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 32x16 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance32x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<32, 16, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 16x32 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance16x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<16, 32, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 16x16 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance16x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<16, 16, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 16x8 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance16x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<16, 8, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 8x16 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance8x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<8, 16, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 8x8 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance8x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<8, 8, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 8x4 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance8x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<8, 4, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 4x8 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance4x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<4, 8, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 4x4 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance4x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<4, 4, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 4x16 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance4x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<4, 16, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 16x4 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance16x4_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<16, 4, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 8x32 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance8x32_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<8, 32, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 32x8 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance32x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<32, 8, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 16x64 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance16x64_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<16, 64, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` are valid `CONVERT_TO_BYTEPTR` 12-bit handles
// covering 64x16 `u16`s at their strides and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_variance64x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    variance_hbd_shim::<64, 16, 12>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x16 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_mse16x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    mse_lbd_shim::<16, 16>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 16x8 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_mse16x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    mse_lbd_shim::<16, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x16 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_mse8x16_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    mse_lbd_shim::<8, 16>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `a` and `b` point to valid 8x8 strided byte buffers
// and `sse` is valid for a single `u32` write.
pub unsafe extern "C-unwind" fn aom_mse8x8_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    sse: *mut u32,
) -> u32 {
    mse_lbd_shim::<8, 8>(a, a_stride, b, b_stride, sse)
}

// SAFETY: caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 8-bit
// handles covering 16x16 `u16`s at their strides and `sse` is valid for a `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_mse16x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    mse_hbd_shim::<16, 16, 8>(src, src_stride, ref_0, ref_stride, sse)
}

// SAFETY: caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 8-bit
// handles covering 16x8 `u16`s at their strides and `sse` is valid for a `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_mse16x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    mse_hbd_shim::<16, 8, 8>(src, src_stride, ref_0, ref_stride, sse)
}

// SAFETY: caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 8-bit
// handles covering 8x16 `u16`s at their strides and `sse` is valid for a `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_mse8x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    mse_hbd_shim::<8, 16, 8>(src, src_stride, ref_0, ref_stride, sse)
}

// SAFETY: caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 8-bit
// handles covering 8x8 `u16`s at their strides and `sse` is valid for a `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_8_mse8x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    mse_hbd_shim::<8, 8, 8>(src, src_stride, ref_0, ref_stride, sse)
}

// SAFETY: caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 10-bit
// handles covering 16x16 `u16`s at their strides and `sse` is valid for a `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_mse16x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    mse_hbd_shim::<16, 16, 10>(src, src_stride, ref_0, ref_stride, sse)
}

// SAFETY: caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 10-bit
// handles covering 16x8 `u16`s at their strides and `sse` is valid for a `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_mse16x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    mse_hbd_shim::<16, 8, 10>(src, src_stride, ref_0, ref_stride, sse)
}

// SAFETY: caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 10-bit
// handles covering 8x16 `u16`s at their strides and `sse` is valid for a `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_mse8x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    mse_hbd_shim::<8, 16, 10>(src, src_stride, ref_0, ref_stride, sse)
}

// SAFETY: caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 10-bit
// handles covering 8x8 `u16`s at their strides and `sse` is valid for a `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_10_mse8x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    mse_hbd_shim::<8, 8, 10>(src, src_stride, ref_0, ref_stride, sse)
}

// SAFETY: caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 12-bit
// handles covering 16x16 `u16`s at their strides and `sse` is valid for a `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_mse16x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    mse_hbd_shim::<16, 16, 12>(src, src_stride, ref_0, ref_stride, sse)
}

// SAFETY: caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 12-bit
// handles covering 16x8 `u16`s at their strides and `sse` is valid for a `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_mse16x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    mse_hbd_shim::<16, 8, 12>(src, src_stride, ref_0, ref_stride, sse)
}

// SAFETY: caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 12-bit
// handles covering 8x16 `u16`s at their strides and `sse` is valid for a `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_mse8x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    mse_hbd_shim::<8, 16, 12>(src, src_stride, ref_0, ref_stride, sse)
}

// SAFETY: caller guarantees `src` and `ref_0` are valid `CONVERT_TO_BYTEPTR` 12-bit
// handles covering 8x8 `u16`s at their strides and `sse` is valid for a `u32` write.
pub unsafe extern "C-unwind" fn aom_highbd_12_mse8x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    sse: *mut u32,
) -> u32 {
    mse_hbd_shim::<8, 8, 12>(src, src_stride, ref_0, ref_stride, sse)
}

macro_rules! define_subpel_obmc_lbd {
    ($(($sub_fn:ident, $sub_avg_fn:ident, $masked_fn:ident, $obmc_fn:ident, $obmc_sub_fn:ident, $w:expr, $h:expr)),* $(,)?) => {
        $(
            // SAFETY: caller guarantees `a` covers `($w + 1) x ($h + 1)` bytes at `a_stride`,
            // `b` covers `$w x $h` bytes at `b_stride`, `xoffset`/`yoffset` are in `0..8`,
            // and `sse` is valid for a single `u32` write.
            pub unsafe extern "C-unwind" fn $sub_fn(
                a: *const u8,
                a_stride: i32,
                xoffset: i32,
                yoffset: i32,
                b: *const u8,
                b_stride: i32,
                sse: *mut u32,
            ) -> u32 {
                let pa = Plane2D::from_raw(a, a_stride as isize, $w + 1, $h + 1);
                let pb = Plane2D::from_raw(b, b_stride as isize, $w, $h);
                let (var, sse_val) = core_impl::sub_pixel_variance_block::<$w, $h>(
                    pa,
                    xoffset as usize,
                    yoffset as usize,
                    pb,
                );
                sse.write(sse_val);
                var
            }

            // SAFETY: caller guarantees `a` covers `($w + 1) x ($h + 1)` bytes at `a_stride`,
            // `b` covers `$w x $h` bytes at `b_stride`, `second_pred` covers `$w * $h` bytes,
            // `xoffset`/`yoffset` are in `0..8`, and `sse` is valid for a single `u32` write.
            pub unsafe extern "C-unwind" fn $sub_avg_fn(
                a: *const u8,
                a_stride: i32,
                xoffset: i32,
                yoffset: i32,
                b: *const u8,
                b_stride: i32,
                sse: *mut u32,
                second_pred: *const u8,
            ) -> u32 {
                let pa = Plane2D::from_raw(a, a_stride as isize, $w + 1, $h + 1);
                let pb = Plane2D::from_raw(b, b_stride as isize, $w, $h);
                let sp = core::slice::from_raw_parts(second_pred, $w * $h);
                let (var, sse_val) = core_impl::sub_pixel_avg_variance_block::<$w, $h>(
                    pa,
                    xoffset as usize,
                    yoffset as usize,
                    pb,
                    sp,
                );
                sse.write(sse_val);
                var
            }

            // SAFETY: caller guarantees `src` covers `($w + 1) x ($h + 1)` bytes at `src_stride`,
            // `ref_0` and `msk` cover `$w x $h` bytes at their strides, `second_pred` covers
            // `$w * $h` bytes, `xoffset`/`yoffset` are in `0..8`, and `sse` is writable.
            pub unsafe extern "C-unwind" fn $masked_fn(
                src: *const u8,
                src_stride: i32,
                xoffset: i32,
                yoffset: i32,
                ref_0: *const u8,
                ref_stride: i32,
                second_pred: *const u8,
                msk: *const u8,
                msk_stride: i32,
                invert_mask: i32,
                sse: *mut u32,
            ) -> u32 {
                let ps = Plane2D::from_raw(src, src_stride as isize, $w + 1, $h + 1);
                let pr = Plane2D::from_raw(ref_0, ref_stride as isize, $w, $h);
                let pm = Plane2D::from_raw(msk, msk_stride as isize, $w, $h);
                let sp = core::slice::from_raw_parts(second_pred, $w * $h);
                let (var, sse_val) = core_impl::masked_sub_pixel_variance_block::<$w, $h>(
                    ps,
                    xoffset as usize,
                    yoffset as usize,
                    pr,
                    sp,
                    pm,
                    invert_mask != 0,
                );
                sse.write(sse_val);
                var
            }

            // SAFETY: caller guarantees `pre` covers `$w x $h` bytes at `pre_stride`,
            // `wsrc` and `mask` each point to `$w * $h` readable `i32`s, and `sse` is writable.
            pub unsafe extern "C-unwind" fn $obmc_fn(
                pre: *const u8,
                pre_stride: i32,
                wsrc: *const i32,
                mask: *const i32,
                sse: *mut u32,
            ) -> u32 {
                let pp = Plane2D::from_raw(pre, pre_stride as isize, $w, $h);
                let ws = core::slice::from_raw_parts(wsrc, $w * $h);
                let ms = core::slice::from_raw_parts(mask, $w * $h);
                let (var, sse_val) = core_impl::obmc_variance_block::<$w, $h>(pp, ws, ms);
                sse.write(sse_val);
                var
            }

            // SAFETY: caller guarantees `pre` covers `($w + 1) x ($h + 1)` bytes at `pre_stride`,
            // `wsrc` and `mask` each point to `$w * $h` readable `i32`s, `xoffset`/`yoffset`
            // are in `0..8`, and `sse` is valid for a single `u32` write.
            pub unsafe extern "C-unwind" fn $obmc_sub_fn(
                pre: *const u8,
                pre_stride: i32,
                xoffset: i32,
                yoffset: i32,
                wsrc: *const i32,
                mask: *const i32,
                sse: *mut u32,
            ) -> u32 {
                let pp = Plane2D::from_raw(pre, pre_stride as isize, $w + 1, $h + 1);
                let ws = core::slice::from_raw_parts(wsrc, $w * $h);
                let ms = core::slice::from_raw_parts(mask, $w * $h);
                let (var, sse_val) = core_impl::obmc_sub_pixel_variance_block::<$w, $h>(
                    pp,
                    xoffset as usize,
                    yoffset as usize,
                    ws,
                    ms,
                );
                sse.write(sse_val);
                var
            }
        )*
    };
}

macro_rules! define_subpel_obmc_hbd {
    ($bd:expr; $(($highbd_sub_fn:ident, $highbd_sub_avg_fn:ident, $highbd_masked_fn:ident, $highbd_obmc_fn:ident, $highbd_obmc_sub_fn:ident, $w:expr, $h:expr)),* $(,)?) => {
        $(
            // SAFETY: caller guarantees `src` and `dst` are valid `CONVERT_TO_BYTEPTR` handles
            // covering `($w + 1) x ($h + 1)` and `$w x $h` `u16`s respectively, `xoffset`/`yoffset`
            // are in `0..8`, and `sse` is valid for a single `u32` write.
            pub unsafe extern "C-unwind" fn $highbd_sub_fn(
                src: *const u8,
                src_stride: i32,
                xoffset: i32,
                yoffset: i32,
                dst: *const u8,
                dst_stride: i32,
                sse: *mut u32,
            ) -> u32 {
                let ps =
                    Plane2D::from_raw(CONVERT_TO_SHORTPTR(src), src_stride as isize, $w + 1, $h + 1);
                let pd = Plane2D::from_raw(CONVERT_TO_SHORTPTR(dst), dst_stride as isize, $w, $h);
                let (var, sse_val) = core_impl::highbd_sub_pixel_variance_block::<$w, $h, $bd>(
                    ps,
                    xoffset as usize,
                    yoffset as usize,
                    pd,
                );
                sse.write(sse_val);
                var
            }

            // SAFETY: caller guarantees `src`, `dst`, and `second_pred` are valid
            // `CONVERT_TO_BYTEPTR` handles covering their required `u16` extents,
            // `xoffset`/`yoffset` are in `0..8`, and `sse` is valid for a single `u32` write.
            pub unsafe extern "C-unwind" fn $highbd_sub_avg_fn(
                src: *const u8,
                src_stride: i32,
                xoffset: i32,
                yoffset: i32,
                dst: *const u8,
                dst_stride: i32,
                sse: *mut u32,
                second_pred: *const u8,
            ) -> u32 {
                let ps =
                    Plane2D::from_raw(CONVERT_TO_SHORTPTR(src), src_stride as isize, $w + 1, $h + 1);
                let pd = Plane2D::from_raw(CONVERT_TO_SHORTPTR(dst), dst_stride as isize, $w, $h);
                let sp = core::slice::from_raw_parts(
                    CONVERT_TO_SHORTPTR(second_pred) as *const u16,
                    $w * $h,
                );
                let (var, sse_val) = core_impl::highbd_sub_pixel_avg_variance_block::<$w, $h, $bd>(
                    ps,
                    xoffset as usize,
                    yoffset as usize,
                    pd,
                    sp,
                );
                sse.write(sse_val);
                var
            }

            // SAFETY: caller guarantees `src`, `ref_0`, and `second_pred` are valid
            // `CONVERT_TO_BYTEPTR` handles, `msk` covers `$w x $h` bytes at `msk_stride`,
            // `xoffset`/`yoffset` are in `0..8`, and `sse` is valid for a single `u32` write.
            pub unsafe extern "C-unwind" fn $highbd_masked_fn(
                src: *const u8,
                src_stride: i32,
                xoffset: i32,
                yoffset: i32,
                ref_0: *const u8,
                ref_stride: i32,
                second_pred: *const u8,
                msk: *const u8,
                msk_stride: i32,
                invert_mask: i32,
                sse: *mut u32,
            ) -> u32 {
                let ps =
                    Plane2D::from_raw(CONVERT_TO_SHORTPTR(src), src_stride as isize, $w + 1, $h + 1);
                let pr = Plane2D::from_raw(CONVERT_TO_SHORTPTR(ref_0), ref_stride as isize, $w, $h);
                let pm = Plane2D::from_raw(msk, msk_stride as isize, $w, $h);
                let sp = core::slice::from_raw_parts(
                    CONVERT_TO_SHORTPTR(second_pred) as *const u16,
                    $w * $h,
                );
                let (var, sse_val) =
                    core_impl::highbd_masked_sub_pixel_variance_block::<$w, $h, $bd>(
                        ps,
                        xoffset as usize,
                        yoffset as usize,
                        pr,
                        sp,
                        pm,
                        invert_mask != 0,
                    );
                sse.write(sse_val);
                var
            }

            // SAFETY: caller guarantees `pre` is a valid `CONVERT_TO_BYTEPTR` handle covering
            // `$w x $h` `u16`s at `pre_stride`, `wsrc` and `mask` each point to `$w * $h`
            // readable `i32`s, and `sse` is valid for a single `u32` write.
            pub unsafe extern "C-unwind" fn $highbd_obmc_fn(
                pre: *const u8,
                pre_stride: i32,
                wsrc: *const i32,
                mask: *const i32,
                sse: *mut u32,
            ) -> u32 {
                let pp = Plane2D::from_raw(CONVERT_TO_SHORTPTR(pre), pre_stride as isize, $w, $h);
                let ws = core::slice::from_raw_parts(wsrc, $w * $h);
                let ms = core::slice::from_raw_parts(mask, $w * $h);
                let (var, sse_val) = core_impl::highbd_obmc_variance_block::<$w, $h, $bd>(pp, ws, ms);
                sse.write(sse_val);
                var
            }

            // SAFETY: caller guarantees `pre` is a valid `CONVERT_TO_BYTEPTR` handle covering
            // `($w + 1) x ($h + 1)` `u16`s at `pre_stride`, `wsrc` and `mask` each point to
            // `$w * $h` readable `i32`s, `xoffset`/`yoffset` are in `0..8`, and `sse` is writable.
            pub unsafe extern "C-unwind" fn $highbd_obmc_sub_fn(
                pre: *const u8,
                pre_stride: i32,
                xoffset: i32,
                yoffset: i32,
                wsrc: *const i32,
                mask: *const i32,
                sse: *mut u32,
            ) -> u32 {
                let pp =
                    Plane2D::from_raw(CONVERT_TO_SHORTPTR(pre), pre_stride as isize, $w + 1, $h + 1);
                let ws = core::slice::from_raw_parts(wsrc, $w * $h);
                let ms = core::slice::from_raw_parts(mask, $w * $h);
                let (var, sse_val) =
                    core_impl::highbd_obmc_sub_pixel_variance_block::<$w, $h, $bd>(
                        pp,
                        xoffset as usize,
                        yoffset as usize,
                        ws,
                        ms,
                    );
                sse.write(sse_val);
                var
            }
        )*
    };
}

define_subpel_obmc_lbd!(
    (
        aom_sub_pixel_variance128x128_c,
        aom_sub_pixel_avg_variance128x128_c,
        aom_masked_sub_pixel_variance128x128_c,
        aom_obmc_variance128x128_c,
        aom_obmc_sub_pixel_variance128x128_c,
        128,
        128
    ),
    (
        aom_sub_pixel_variance128x64_c,
        aom_sub_pixel_avg_variance128x64_c,
        aom_masked_sub_pixel_variance128x64_c,
        aom_obmc_variance128x64_c,
        aom_obmc_sub_pixel_variance128x64_c,
        128,
        64
    ),
    (
        aom_sub_pixel_variance64x128_c,
        aom_sub_pixel_avg_variance64x128_c,
        aom_masked_sub_pixel_variance64x128_c,
        aom_obmc_variance64x128_c,
        aom_obmc_sub_pixel_variance64x128_c,
        64,
        128
    ),
    (
        aom_sub_pixel_variance64x64_c,
        aom_sub_pixel_avg_variance64x64_c,
        aom_masked_sub_pixel_variance64x64_c,
        aom_obmc_variance64x64_c,
        aom_obmc_sub_pixel_variance64x64_c,
        64,
        64
    ),
    (
        aom_sub_pixel_variance64x32_c,
        aom_sub_pixel_avg_variance64x32_c,
        aom_masked_sub_pixel_variance64x32_c,
        aom_obmc_variance64x32_c,
        aom_obmc_sub_pixel_variance64x32_c,
        64,
        32
    ),
    (
        aom_sub_pixel_variance32x64_c,
        aom_sub_pixel_avg_variance32x64_c,
        aom_masked_sub_pixel_variance32x64_c,
        aom_obmc_variance32x64_c,
        aom_obmc_sub_pixel_variance32x64_c,
        32,
        64
    ),
    (
        aom_sub_pixel_variance32x32_c,
        aom_sub_pixel_avg_variance32x32_c,
        aom_masked_sub_pixel_variance32x32_c,
        aom_obmc_variance32x32_c,
        aom_obmc_sub_pixel_variance32x32_c,
        32,
        32
    ),
    (
        aom_sub_pixel_variance32x16_c,
        aom_sub_pixel_avg_variance32x16_c,
        aom_masked_sub_pixel_variance32x16_c,
        aom_obmc_variance32x16_c,
        aom_obmc_sub_pixel_variance32x16_c,
        32,
        16
    ),
    (
        aom_sub_pixel_variance16x32_c,
        aom_sub_pixel_avg_variance16x32_c,
        aom_masked_sub_pixel_variance16x32_c,
        aom_obmc_variance16x32_c,
        aom_obmc_sub_pixel_variance16x32_c,
        16,
        32
    ),
    (
        aom_sub_pixel_variance16x16_c,
        aom_sub_pixel_avg_variance16x16_c,
        aom_masked_sub_pixel_variance16x16_c,
        aom_obmc_variance16x16_c,
        aom_obmc_sub_pixel_variance16x16_c,
        16,
        16
    ),
    (
        aom_sub_pixel_variance16x8_c,
        aom_sub_pixel_avg_variance16x8_c,
        aom_masked_sub_pixel_variance16x8_c,
        aom_obmc_variance16x8_c,
        aom_obmc_sub_pixel_variance16x8_c,
        16,
        8
    ),
    (
        aom_sub_pixel_variance8x16_c,
        aom_sub_pixel_avg_variance8x16_c,
        aom_masked_sub_pixel_variance8x16_c,
        aom_obmc_variance8x16_c,
        aom_obmc_sub_pixel_variance8x16_c,
        8,
        16
    ),
    (
        aom_sub_pixel_variance8x8_c,
        aom_sub_pixel_avg_variance8x8_c,
        aom_masked_sub_pixel_variance8x8_c,
        aom_obmc_variance8x8_c,
        aom_obmc_sub_pixel_variance8x8_c,
        8,
        8
    ),
    (
        aom_sub_pixel_variance8x4_c,
        aom_sub_pixel_avg_variance8x4_c,
        aom_masked_sub_pixel_variance8x4_c,
        aom_obmc_variance8x4_c,
        aom_obmc_sub_pixel_variance8x4_c,
        8,
        4
    ),
    (
        aom_sub_pixel_variance4x8_c,
        aom_sub_pixel_avg_variance4x8_c,
        aom_masked_sub_pixel_variance4x8_c,
        aom_obmc_variance4x8_c,
        aom_obmc_sub_pixel_variance4x8_c,
        4,
        8
    ),
    (
        aom_sub_pixel_variance4x4_c,
        aom_sub_pixel_avg_variance4x4_c,
        aom_masked_sub_pixel_variance4x4_c,
        aom_obmc_variance4x4_c,
        aom_obmc_sub_pixel_variance4x4_c,
        4,
        4
    ),
    (
        aom_sub_pixel_variance4x16_c,
        aom_sub_pixel_avg_variance4x16_c,
        aom_masked_sub_pixel_variance4x16_c,
        aom_obmc_variance4x16_c,
        aom_obmc_sub_pixel_variance4x16_c,
        4,
        16
    ),
    (
        aom_sub_pixel_variance16x4_c,
        aom_sub_pixel_avg_variance16x4_c,
        aom_masked_sub_pixel_variance16x4_c,
        aom_obmc_variance16x4_c,
        aom_obmc_sub_pixel_variance16x4_c,
        16,
        4
    ),
    (
        aom_sub_pixel_variance8x32_c,
        aom_sub_pixel_avg_variance8x32_c,
        aom_masked_sub_pixel_variance8x32_c,
        aom_obmc_variance8x32_c,
        aom_obmc_sub_pixel_variance8x32_c,
        8,
        32
    ),
    (
        aom_sub_pixel_variance32x8_c,
        aom_sub_pixel_avg_variance32x8_c,
        aom_masked_sub_pixel_variance32x8_c,
        aom_obmc_variance32x8_c,
        aom_obmc_sub_pixel_variance32x8_c,
        32,
        8
    ),
    (
        aom_sub_pixel_variance16x64_c,
        aom_sub_pixel_avg_variance16x64_c,
        aom_masked_sub_pixel_variance16x64_c,
        aom_obmc_variance16x64_c,
        aom_obmc_sub_pixel_variance16x64_c,
        16,
        64
    ),
    (
        aom_sub_pixel_variance64x16_c,
        aom_sub_pixel_avg_variance64x16_c,
        aom_masked_sub_pixel_variance64x16_c,
        aom_obmc_variance64x16_c,
        aom_obmc_sub_pixel_variance64x16_c,
        64,
        16
    ),
);

define_subpel_obmc_hbd!(
    8;

    (aom_highbd_8_sub_pixel_variance128x128_c, aom_highbd_8_sub_pixel_avg_variance128x128_c, aom_highbd_8_masked_sub_pixel_variance128x128_c, aom_highbd_8_obmc_variance128x128_c, aom_highbd_8_obmc_sub_pixel_variance128x128_c, 128, 128),

    (aom_highbd_8_sub_pixel_variance128x64_c, aom_highbd_8_sub_pixel_avg_variance128x64_c, aom_highbd_8_masked_sub_pixel_variance128x64_c, aom_highbd_8_obmc_variance128x64_c, aom_highbd_8_obmc_sub_pixel_variance128x64_c, 128, 64),

    (aom_highbd_8_sub_pixel_variance64x128_c, aom_highbd_8_sub_pixel_avg_variance64x128_c, aom_highbd_8_masked_sub_pixel_variance64x128_c, aom_highbd_8_obmc_variance64x128_c, aom_highbd_8_obmc_sub_pixel_variance64x128_c, 64, 128),

    (aom_highbd_8_sub_pixel_variance64x64_c, aom_highbd_8_sub_pixel_avg_variance64x64_c, aom_highbd_8_masked_sub_pixel_variance64x64_c, aom_highbd_8_obmc_variance64x64_c, aom_highbd_8_obmc_sub_pixel_variance64x64_c, 64, 64),

    (aom_highbd_8_sub_pixel_variance64x32_c, aom_highbd_8_sub_pixel_avg_variance64x32_c, aom_highbd_8_masked_sub_pixel_variance64x32_c, aom_highbd_8_obmc_variance64x32_c, aom_highbd_8_obmc_sub_pixel_variance64x32_c, 64, 32),

    (aom_highbd_8_sub_pixel_variance32x64_c, aom_highbd_8_sub_pixel_avg_variance32x64_c, aom_highbd_8_masked_sub_pixel_variance32x64_c, aom_highbd_8_obmc_variance32x64_c, aom_highbd_8_obmc_sub_pixel_variance32x64_c, 32, 64),

    (aom_highbd_8_sub_pixel_variance32x32_c, aom_highbd_8_sub_pixel_avg_variance32x32_c, aom_highbd_8_masked_sub_pixel_variance32x32_c, aom_highbd_8_obmc_variance32x32_c, aom_highbd_8_obmc_sub_pixel_variance32x32_c, 32, 32),

    (aom_highbd_8_sub_pixel_variance32x16_c, aom_highbd_8_sub_pixel_avg_variance32x16_c, aom_highbd_8_masked_sub_pixel_variance32x16_c, aom_highbd_8_obmc_variance32x16_c, aom_highbd_8_obmc_sub_pixel_variance32x16_c, 32, 16),

    (aom_highbd_8_sub_pixel_variance16x32_c, aom_highbd_8_sub_pixel_avg_variance16x32_c, aom_highbd_8_masked_sub_pixel_variance16x32_c, aom_highbd_8_obmc_variance16x32_c, aom_highbd_8_obmc_sub_pixel_variance16x32_c, 16, 32),

    (aom_highbd_8_sub_pixel_variance16x16_c, aom_highbd_8_sub_pixel_avg_variance16x16_c, aom_highbd_8_masked_sub_pixel_variance16x16_c, aom_highbd_8_obmc_variance16x16_c, aom_highbd_8_obmc_sub_pixel_variance16x16_c, 16, 16),

    (aom_highbd_8_sub_pixel_variance16x8_c, aom_highbd_8_sub_pixel_avg_variance16x8_c, aom_highbd_8_masked_sub_pixel_variance16x8_c, aom_highbd_8_obmc_variance16x8_c, aom_highbd_8_obmc_sub_pixel_variance16x8_c, 16, 8),

    (aom_highbd_8_sub_pixel_variance8x16_c, aom_highbd_8_sub_pixel_avg_variance8x16_c, aom_highbd_8_masked_sub_pixel_variance8x16_c, aom_highbd_8_obmc_variance8x16_c, aom_highbd_8_obmc_sub_pixel_variance8x16_c, 8, 16),

    (aom_highbd_8_sub_pixel_variance8x8_c, aom_highbd_8_sub_pixel_avg_variance8x8_c, aom_highbd_8_masked_sub_pixel_variance8x8_c, aom_highbd_8_obmc_variance8x8_c, aom_highbd_8_obmc_sub_pixel_variance8x8_c, 8, 8),

    (aom_highbd_8_sub_pixel_variance8x4_c, aom_highbd_8_sub_pixel_avg_variance8x4_c, aom_highbd_8_masked_sub_pixel_variance8x4_c, aom_highbd_8_obmc_variance8x4_c, aom_highbd_8_obmc_sub_pixel_variance8x4_c, 8, 4),

    (aom_highbd_8_sub_pixel_variance4x8_c, aom_highbd_8_sub_pixel_avg_variance4x8_c, aom_highbd_8_masked_sub_pixel_variance4x8_c, aom_highbd_8_obmc_variance4x8_c, aom_highbd_8_obmc_sub_pixel_variance4x8_c, 4, 8),

    (aom_highbd_8_sub_pixel_variance4x4_c, aom_highbd_8_sub_pixel_avg_variance4x4_c, aom_highbd_8_masked_sub_pixel_variance4x4_c, aom_highbd_8_obmc_variance4x4_c, aom_highbd_8_obmc_sub_pixel_variance4x4_c, 4, 4),

    (aom_highbd_8_sub_pixel_variance4x16_c, aom_highbd_8_sub_pixel_avg_variance4x16_c, aom_highbd_8_masked_sub_pixel_variance4x16_c, aom_highbd_8_obmc_variance4x16_c, aom_highbd_8_obmc_sub_pixel_variance4x16_c, 4, 16),

    (aom_highbd_8_sub_pixel_variance16x4_c, aom_highbd_8_sub_pixel_avg_variance16x4_c, aom_highbd_8_masked_sub_pixel_variance16x4_c, aom_highbd_8_obmc_variance16x4_c, aom_highbd_8_obmc_sub_pixel_variance16x4_c, 16, 4),

    (aom_highbd_8_sub_pixel_variance8x32_c, aom_highbd_8_sub_pixel_avg_variance8x32_c, aom_highbd_8_masked_sub_pixel_variance8x32_c, aom_highbd_8_obmc_variance8x32_c, aom_highbd_8_obmc_sub_pixel_variance8x32_c, 8, 32),

    (aom_highbd_8_sub_pixel_variance32x8_c, aom_highbd_8_sub_pixel_avg_variance32x8_c, aom_highbd_8_masked_sub_pixel_variance32x8_c, aom_highbd_8_obmc_variance32x8_c, aom_highbd_8_obmc_sub_pixel_variance32x8_c, 32, 8),

    (aom_highbd_8_sub_pixel_variance16x64_c, aom_highbd_8_sub_pixel_avg_variance16x64_c, aom_highbd_8_masked_sub_pixel_variance16x64_c, aom_highbd_8_obmc_variance16x64_c, aom_highbd_8_obmc_sub_pixel_variance16x64_c, 16, 64),

    (aom_highbd_8_sub_pixel_variance64x16_c, aom_highbd_8_sub_pixel_avg_variance64x16_c, aom_highbd_8_masked_sub_pixel_variance64x16_c, aom_highbd_8_obmc_variance64x16_c, aom_highbd_8_obmc_sub_pixel_variance64x16_c, 64, 16),

);

define_subpel_obmc_hbd!(
    10;

    (aom_highbd_10_sub_pixel_variance128x128_c, aom_highbd_10_sub_pixel_avg_variance128x128_c, aom_highbd_10_masked_sub_pixel_variance128x128_c, aom_highbd_10_obmc_variance128x128_c, aom_highbd_10_obmc_sub_pixel_variance128x128_c, 128, 128),

    (aom_highbd_10_sub_pixel_variance128x64_c, aom_highbd_10_sub_pixel_avg_variance128x64_c, aom_highbd_10_masked_sub_pixel_variance128x64_c, aom_highbd_10_obmc_variance128x64_c, aom_highbd_10_obmc_sub_pixel_variance128x64_c, 128, 64),

    (aom_highbd_10_sub_pixel_variance64x128_c, aom_highbd_10_sub_pixel_avg_variance64x128_c, aom_highbd_10_masked_sub_pixel_variance64x128_c, aom_highbd_10_obmc_variance64x128_c, aom_highbd_10_obmc_sub_pixel_variance64x128_c, 64, 128),

    (aom_highbd_10_sub_pixel_variance64x64_c, aom_highbd_10_sub_pixel_avg_variance64x64_c, aom_highbd_10_masked_sub_pixel_variance64x64_c, aom_highbd_10_obmc_variance64x64_c, aom_highbd_10_obmc_sub_pixel_variance64x64_c, 64, 64),

    (aom_highbd_10_sub_pixel_variance64x32_c, aom_highbd_10_sub_pixel_avg_variance64x32_c, aom_highbd_10_masked_sub_pixel_variance64x32_c, aom_highbd_10_obmc_variance64x32_c, aom_highbd_10_obmc_sub_pixel_variance64x32_c, 64, 32),

    (aom_highbd_10_sub_pixel_variance32x64_c, aom_highbd_10_sub_pixel_avg_variance32x64_c, aom_highbd_10_masked_sub_pixel_variance32x64_c, aom_highbd_10_obmc_variance32x64_c, aom_highbd_10_obmc_sub_pixel_variance32x64_c, 32, 64),

    (aom_highbd_10_sub_pixel_variance32x32_c, aom_highbd_10_sub_pixel_avg_variance32x32_c, aom_highbd_10_masked_sub_pixel_variance32x32_c, aom_highbd_10_obmc_variance32x32_c, aom_highbd_10_obmc_sub_pixel_variance32x32_c, 32, 32),

    (aom_highbd_10_sub_pixel_variance32x16_c, aom_highbd_10_sub_pixel_avg_variance32x16_c, aom_highbd_10_masked_sub_pixel_variance32x16_c, aom_highbd_10_obmc_variance32x16_c, aom_highbd_10_obmc_sub_pixel_variance32x16_c, 32, 16),

    (aom_highbd_10_sub_pixel_variance16x32_c, aom_highbd_10_sub_pixel_avg_variance16x32_c, aom_highbd_10_masked_sub_pixel_variance16x32_c, aom_highbd_10_obmc_variance16x32_c, aom_highbd_10_obmc_sub_pixel_variance16x32_c, 16, 32),

    (aom_highbd_10_sub_pixel_variance16x16_c, aom_highbd_10_sub_pixel_avg_variance16x16_c, aom_highbd_10_masked_sub_pixel_variance16x16_c, aom_highbd_10_obmc_variance16x16_c, aom_highbd_10_obmc_sub_pixel_variance16x16_c, 16, 16),

    (aom_highbd_10_sub_pixel_variance16x8_c, aom_highbd_10_sub_pixel_avg_variance16x8_c, aom_highbd_10_masked_sub_pixel_variance16x8_c, aom_highbd_10_obmc_variance16x8_c, aom_highbd_10_obmc_sub_pixel_variance16x8_c, 16, 8),

    (aom_highbd_10_sub_pixel_variance8x16_c, aom_highbd_10_sub_pixel_avg_variance8x16_c, aom_highbd_10_masked_sub_pixel_variance8x16_c, aom_highbd_10_obmc_variance8x16_c, aom_highbd_10_obmc_sub_pixel_variance8x16_c, 8, 16),

    (aom_highbd_10_sub_pixel_variance8x8_c, aom_highbd_10_sub_pixel_avg_variance8x8_c, aom_highbd_10_masked_sub_pixel_variance8x8_c, aom_highbd_10_obmc_variance8x8_c, aom_highbd_10_obmc_sub_pixel_variance8x8_c, 8, 8),

    (aom_highbd_10_sub_pixel_variance8x4_c, aom_highbd_10_sub_pixel_avg_variance8x4_c, aom_highbd_10_masked_sub_pixel_variance8x4_c, aom_highbd_10_obmc_variance8x4_c, aom_highbd_10_obmc_sub_pixel_variance8x4_c, 8, 4),

    (aom_highbd_10_sub_pixel_variance4x8_c, aom_highbd_10_sub_pixel_avg_variance4x8_c, aom_highbd_10_masked_sub_pixel_variance4x8_c, aom_highbd_10_obmc_variance4x8_c, aom_highbd_10_obmc_sub_pixel_variance4x8_c, 4, 8),

    (aom_highbd_10_sub_pixel_variance4x4_c, aom_highbd_10_sub_pixel_avg_variance4x4_c, aom_highbd_10_masked_sub_pixel_variance4x4_c, aom_highbd_10_obmc_variance4x4_c, aom_highbd_10_obmc_sub_pixel_variance4x4_c, 4, 4),

    (aom_highbd_10_sub_pixel_variance4x16_c, aom_highbd_10_sub_pixel_avg_variance4x16_c, aom_highbd_10_masked_sub_pixel_variance4x16_c, aom_highbd_10_obmc_variance4x16_c, aom_highbd_10_obmc_sub_pixel_variance4x16_c, 4, 16),

    (aom_highbd_10_sub_pixel_variance16x4_c, aom_highbd_10_sub_pixel_avg_variance16x4_c, aom_highbd_10_masked_sub_pixel_variance16x4_c, aom_highbd_10_obmc_variance16x4_c, aom_highbd_10_obmc_sub_pixel_variance16x4_c, 16, 4),

    (aom_highbd_10_sub_pixel_variance8x32_c, aom_highbd_10_sub_pixel_avg_variance8x32_c, aom_highbd_10_masked_sub_pixel_variance8x32_c, aom_highbd_10_obmc_variance8x32_c, aom_highbd_10_obmc_sub_pixel_variance8x32_c, 8, 32),

    (aom_highbd_10_sub_pixel_variance32x8_c, aom_highbd_10_sub_pixel_avg_variance32x8_c, aom_highbd_10_masked_sub_pixel_variance32x8_c, aom_highbd_10_obmc_variance32x8_c, aom_highbd_10_obmc_sub_pixel_variance32x8_c, 32, 8),

    (aom_highbd_10_sub_pixel_variance16x64_c, aom_highbd_10_sub_pixel_avg_variance16x64_c, aom_highbd_10_masked_sub_pixel_variance16x64_c, aom_highbd_10_obmc_variance16x64_c, aom_highbd_10_obmc_sub_pixel_variance16x64_c, 16, 64),

    (aom_highbd_10_sub_pixel_variance64x16_c, aom_highbd_10_sub_pixel_avg_variance64x16_c, aom_highbd_10_masked_sub_pixel_variance64x16_c, aom_highbd_10_obmc_variance64x16_c, aom_highbd_10_obmc_sub_pixel_variance64x16_c, 64, 16),

);

define_subpel_obmc_hbd!(
    12;

    (aom_highbd_12_sub_pixel_variance128x128_c, aom_highbd_12_sub_pixel_avg_variance128x128_c, aom_highbd_12_masked_sub_pixel_variance128x128_c, aom_highbd_12_obmc_variance128x128_c, aom_highbd_12_obmc_sub_pixel_variance128x128_c, 128, 128),

    (aom_highbd_12_sub_pixel_variance128x64_c, aom_highbd_12_sub_pixel_avg_variance128x64_c, aom_highbd_12_masked_sub_pixel_variance128x64_c, aom_highbd_12_obmc_variance128x64_c, aom_highbd_12_obmc_sub_pixel_variance128x64_c, 128, 64),

    (aom_highbd_12_sub_pixel_variance64x128_c, aom_highbd_12_sub_pixel_avg_variance64x128_c, aom_highbd_12_masked_sub_pixel_variance64x128_c, aom_highbd_12_obmc_variance64x128_c, aom_highbd_12_obmc_sub_pixel_variance64x128_c, 64, 128),

    (aom_highbd_12_sub_pixel_variance64x64_c, aom_highbd_12_sub_pixel_avg_variance64x64_c, aom_highbd_12_masked_sub_pixel_variance64x64_c, aom_highbd_12_obmc_variance64x64_c, aom_highbd_12_obmc_sub_pixel_variance64x64_c, 64, 64),

    (aom_highbd_12_sub_pixel_variance64x32_c, aom_highbd_12_sub_pixel_avg_variance64x32_c, aom_highbd_12_masked_sub_pixel_variance64x32_c, aom_highbd_12_obmc_variance64x32_c, aom_highbd_12_obmc_sub_pixel_variance64x32_c, 64, 32),

    (aom_highbd_12_sub_pixel_variance32x64_c, aom_highbd_12_sub_pixel_avg_variance32x64_c, aom_highbd_12_masked_sub_pixel_variance32x64_c, aom_highbd_12_obmc_variance32x64_c, aom_highbd_12_obmc_sub_pixel_variance32x64_c, 32, 64),

    (aom_highbd_12_sub_pixel_variance32x32_c, aom_highbd_12_sub_pixel_avg_variance32x32_c, aom_highbd_12_masked_sub_pixel_variance32x32_c, aom_highbd_12_obmc_variance32x32_c, aom_highbd_12_obmc_sub_pixel_variance32x32_c, 32, 32),

    (aom_highbd_12_sub_pixel_variance32x16_c, aom_highbd_12_sub_pixel_avg_variance32x16_c, aom_highbd_12_masked_sub_pixel_variance32x16_c, aom_highbd_12_obmc_variance32x16_c, aom_highbd_12_obmc_sub_pixel_variance32x16_c, 32, 16),

    (aom_highbd_12_sub_pixel_variance16x32_c, aom_highbd_12_sub_pixel_avg_variance16x32_c, aom_highbd_12_masked_sub_pixel_variance16x32_c, aom_highbd_12_obmc_variance16x32_c, aom_highbd_12_obmc_sub_pixel_variance16x32_c, 16, 32),

    (aom_highbd_12_sub_pixel_variance16x16_c, aom_highbd_12_sub_pixel_avg_variance16x16_c, aom_highbd_12_masked_sub_pixel_variance16x16_c, aom_highbd_12_obmc_variance16x16_c, aom_highbd_12_obmc_sub_pixel_variance16x16_c, 16, 16),

    (aom_highbd_12_sub_pixel_variance16x8_c, aom_highbd_12_sub_pixel_avg_variance16x8_c, aom_highbd_12_masked_sub_pixel_variance16x8_c, aom_highbd_12_obmc_variance16x8_c, aom_highbd_12_obmc_sub_pixel_variance16x8_c, 16, 8),

    (aom_highbd_12_sub_pixel_variance8x16_c, aom_highbd_12_sub_pixel_avg_variance8x16_c, aom_highbd_12_masked_sub_pixel_variance8x16_c, aom_highbd_12_obmc_variance8x16_c, aom_highbd_12_obmc_sub_pixel_variance8x16_c, 8, 16),

    (aom_highbd_12_sub_pixel_variance8x8_c, aom_highbd_12_sub_pixel_avg_variance8x8_c, aom_highbd_12_masked_sub_pixel_variance8x8_c, aom_highbd_12_obmc_variance8x8_c, aom_highbd_12_obmc_sub_pixel_variance8x8_c, 8, 8),

    (aom_highbd_12_sub_pixel_variance8x4_c, aom_highbd_12_sub_pixel_avg_variance8x4_c, aom_highbd_12_masked_sub_pixel_variance8x4_c, aom_highbd_12_obmc_variance8x4_c, aom_highbd_12_obmc_sub_pixel_variance8x4_c, 8, 4),

    (aom_highbd_12_sub_pixel_variance4x8_c, aom_highbd_12_sub_pixel_avg_variance4x8_c, aom_highbd_12_masked_sub_pixel_variance4x8_c, aom_highbd_12_obmc_variance4x8_c, aom_highbd_12_obmc_sub_pixel_variance4x8_c, 4, 8),

    (aom_highbd_12_sub_pixel_variance4x4_c, aom_highbd_12_sub_pixel_avg_variance4x4_c, aom_highbd_12_masked_sub_pixel_variance4x4_c, aom_highbd_12_obmc_variance4x4_c, aom_highbd_12_obmc_sub_pixel_variance4x4_c, 4, 4),

    (aom_highbd_12_sub_pixel_variance4x16_c, aom_highbd_12_sub_pixel_avg_variance4x16_c, aom_highbd_12_masked_sub_pixel_variance4x16_c, aom_highbd_12_obmc_variance4x16_c, aom_highbd_12_obmc_sub_pixel_variance4x16_c, 4, 16),

    (aom_highbd_12_sub_pixel_variance16x4_c, aom_highbd_12_sub_pixel_avg_variance16x4_c, aom_highbd_12_masked_sub_pixel_variance16x4_c, aom_highbd_12_obmc_variance16x4_c, aom_highbd_12_obmc_sub_pixel_variance16x4_c, 16, 4),

    (aom_highbd_12_sub_pixel_variance8x32_c, aom_highbd_12_sub_pixel_avg_variance8x32_c, aom_highbd_12_masked_sub_pixel_variance8x32_c, aom_highbd_12_obmc_variance8x32_c, aom_highbd_12_obmc_sub_pixel_variance8x32_c, 8, 32),

    (aom_highbd_12_sub_pixel_variance32x8_c, aom_highbd_12_sub_pixel_avg_variance32x8_c, aom_highbd_12_masked_sub_pixel_variance32x8_c, aom_highbd_12_obmc_variance32x8_c, aom_highbd_12_obmc_sub_pixel_variance32x8_c, 32, 8),

    (aom_highbd_12_sub_pixel_variance16x64_c, aom_highbd_12_sub_pixel_avg_variance16x64_c, aom_highbd_12_masked_sub_pixel_variance16x64_c, aom_highbd_12_obmc_variance16x64_c, aom_highbd_12_obmc_sub_pixel_variance16x64_c, 16, 64),

    (aom_highbd_12_sub_pixel_variance64x16_c, aom_highbd_12_sub_pixel_avg_variance64x16_c, aom_highbd_12_masked_sub_pixel_variance64x16_c, aom_highbd_12_obmc_variance64x16_c, aom_highbd_12_obmc_sub_pixel_variance64x16_c, 64, 16),

);

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;

    fn to_byte_ptr_const(p: *const u16) -> *const u8 {
        ((p as usize) >> 1) as *const u8
    }

    fn to_byte_ptr_mut(p: *mut u16) -> *mut u8 {
        ((p as usize) >> 1) as *mut u8
    }

    #[test]
    fn variance_negative_and_zero_strides_and_uninit_sse() {
        let a_rows = [
            [10u8, 20, 30, 40],
            [50, 60, 70, 80],
            [90, 100, 110, 120],
            [130, 140, 150, 160],
        ];
        let flat_a: [u8; 16] = [
            10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160,
        ];
        // Reversed rows read via negative stride (-4) from row 3.
        let mut sse_uninit = MaybeUninit::<u32>::uninit();
        let var = unsafe {
            aom_variance4x4_c(
                flat_a.as_ptr().add(12),
                -4,
                a_rows[0].as_ptr(),
                0,
                sse_uninit.as_mut_ptr(),
            )
        };
        let sse = unsafe { sse_uninit.assume_init() };
        // Compare against manual sum/sse of reversed `a_rows` vs repeated `a_rows[0]`.
        let mut exp_sum = 0i32;
        let mut exp_sse = 0u32;
        for y in 0..4 {
            for x in 0..4 {
                let d = a_rows[3 - y][x] as i32 - a_rows[0][x] as i32;
                exp_sum += d;
                exp_sse += (d * d) as u32;
            }
        }
        let exp_var = exp_sse - ((exp_sum as i64 * exp_sum as i64) / 16) as u32;
        assert_eq!(sse, exp_sse);
        assert_eq!(var, exp_var);
    }

    #[test]
    fn comp_mask_and_avg_pred_in_place_matches_out_of_place() {
        let pred: [u8; 16] = [
            10, 30, 50, 70, 90, 110, 130, 150, 170, 190, 210, 230, 250, 20, 40, 60,
        ];
        let ref_buf: [u8; 16] = [
            200, 180, 160, 140, 120, 100, 80, 60, 40, 20, 0, 255, 128, 64, 32, 16,
        ];
        let mask: [u8; 16] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 12, 28, 44, 60, 4, 20, 36];

        for inv in [0, 1] {
            let mut out = [MaybeUninit::<u8>::uninit(); 16];
            let mut in_place = ref_buf;
            unsafe {
                aom_comp_mask_pred_c(
                    out.as_mut_ptr().cast(),
                    pred.as_ptr(),
                    4,
                    4,
                    ref_buf.as_ptr(),
                    4,
                    mask.as_ptr(),
                    4,
                    inv,
                );
                aom_comp_mask_pred_c(
                    in_place.as_mut_ptr(),
                    pred.as_ptr(),
                    4,
                    4,
                    in_place.as_ptr(),
                    4,
                    mask.as_ptr(),
                    4,
                    inv,
                );
            }
            let out_init: [u8; 16] = out.map(|v| unsafe { v.assume_init() });
            assert_eq!(in_place, out_init);
        }

        let pred16: [u16; 16] = pred.map(|v| (v as u16) * 16);
        let ref16: [u16; 16] = ref_buf.map(|v| (v as u16) * 16);
        for inv in [0, 1] {
            let mut out16 = [MaybeUninit::<u16>::uninit(); 16];
            let mut in_place16 = ref16;
            unsafe {
                aom_highbd_comp_mask_pred_c(
                    to_byte_ptr_mut(out16.as_mut_ptr().cast()),
                    to_byte_ptr_const(pred16.as_ptr()),
                    4,
                    4,
                    to_byte_ptr_const(ref16.as_ptr()),
                    4,
                    mask.as_ptr(),
                    4,
                    inv,
                );
                aom_highbd_comp_mask_pred_c(
                    to_byte_ptr_mut(in_place16.as_mut_ptr()),
                    to_byte_ptr_const(pred16.as_ptr()),
                    4,
                    4,
                    to_byte_ptr_const(in_place16.as_ptr()),
                    4,
                    mask.as_ptr(),
                    4,
                    inv,
                );
            }
            let out_init: [u16; 16] = out16.map(|v| unsafe { v.assume_init() });
            assert_eq!(in_place16, out_init);
        }
    }

    #[test]
    fn highbd_obmc_and_calc_variance_stat_edges() {
        let pre16: [u16; 16] = [4095; 16];
        let wsrc = [-4096 * 100i32; 16];
        let mask = [4096i32; 16];
        let mut sse = MaybeUninit::<u32>::uninit();
        let var = unsafe {
            aom_highbd_12_obmc_variance4x4_c(
                to_byte_ptr_const(pre16.as_ptr()),
                4,
                wsrc.as_ptr(),
                mask.as_ptr(),
                sse.as_mut_ptr(),
            )
        };
        let sse = unsafe { sse.assume_init() };
        // diff = -4195 per pixel => sse64 = 16 * 4195^2 = 281_568_400, sum64 = -67_120.
        // 12-bit scaling: sse = (281_568_400 + 128) >> 8 = 1_099_877, sum = -4195,
        // var = 1_099_877 - (4195^2 / 16) = 1.
        assert_eq!(sse, 1_099_877);
        assert_eq!(var, 1);

        let flat_u8 = [100u8; 16];
        let stat_u8 = unsafe { aom_calc_variance_stat_c(flat_u8.as_ptr(), 4, 4, 4) };
        assert_eq!(stat_u8, 0);
        let flat_u16 = [2048u16; 16];
        let stat_u16 = unsafe { aom_highbd_calc_variance_stat_c(flat_u16.as_ptr(), 4, 4, 4) };
        assert_eq!(stat_u16, 0);

        // Zero / non-positive dimensions return 0 without dereferencing.
        assert_eq!(
            unsafe { aom_sse_odd_size(core::ptr::null(), 0, core::ptr::null(), 0, 0, 4) },
            0
        );
        assert_eq!(
            unsafe { aom_highbd_sse_odd_size(core::ptr::null(), 0, core::ptr::null(), 0, -1, 4) },
            0
        );
        assert_eq!(
            unsafe { aom_calc_variance_stat_c(core::ptr::null(), 0, 0, 0) },
            0
        );
    }
}
