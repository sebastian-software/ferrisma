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

// Ported from upstream/aom/aom_dsp/aom_convolve.c.

use ::core::marker::PhantomData;
use ::core::mem::MaybeUninit;

use crate::aom_dsp::variance::Plane2D;
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::types::*;

/// A mutable 2D strided plane view of `height` rows, each `width` elements wide.
///
/// Unlike a flat `&mut [T]`, `Plane2DMut` supports arbitrary signed strides
/// without forming references over inter-row padding or trailing padding past
/// the final row, and works with both initialized `T` and `MaybeUninit<T>`.
pub(crate) struct Plane2DMut<'a, T>(*mut T, isize, usize, usize, PhantomData<&'a mut T>);

impl<'a, T> Plane2DMut<'a, T> {
    // SAFETY: caller guarantees that for every `y in 0..height`,
    // `base.offset((y as isize) * stride)` is properly aligned for `T` and
    // points to `width` valid writable `T` elements exclusively accessible for
    // `'a`, and that `(y as isize) * stride` does not overflow `isize` (with
    // `height <= isize::MAX as usize`).
    #[inline(always)]
    pub(crate) unsafe fn from_raw(b: *mut T, s: isize, w: usize, h: usize) -> Self {
        Self(b, s, w, h, PhantomData)
    }

    #[inline(always)]
    pub(crate) fn width(&self) -> usize {
        self.2
    }

    #[inline(always)]
    pub(crate) fn height(&self) -> usize {
        self.3
    }

    /// Returns row `y` as a mutable slice of `self.width` elements.
    #[inline(always)]
    pub(crate) fn row_mut(&mut self, y: usize) -> &mut [T] {
        assert!(y < self.3);
        if self.2 == 0 {
            return &mut [];
        }
        debug_assert!(!self.0.is_null());
        let ptr = self.0.wrapping_offset((y as isize) * self.1);
        // SAFETY: `y < self.height` is checked above; `Plane2DMut::from_raw`
        // guarantees that `base.offset((y as isize) * stride)` is aligned and
        // points to `self.width` exclusively writable `T` elements, and `&mut self`
        // prevents aliasing across concurrent row borrows.
        unsafe { ::core::slice::from_raw_parts_mut(ptr, self.2) }
    }
}

/// Alias-safe 2D plane views for 3-operand blend kernels (`dst`, `src0`, `src1`).
pub(crate) enum BlendPlanes<'a, T> {
    Disjoint {
        dst: Plane2DMut<'a, MaybeUninit<T>>,
        src0: Plane2D<'a, T>,
        src1: Plane2D<'a, T>,
    },
    InPlaceSrc0 {
        dst: Plane2DMut<'a, T>,
        src1: Plane2D<'a, T>,
    },
    InPlaceSrc1 {
        dst: Plane2DMut<'a, T>,
        src0: Plane2D<'a, T>,
    },
    InPlaceBoth {
        dst: Plane2DMut<'a, T>,
    },
}

impl<'a, T> BlendPlanes<'a, T> {
    // SAFETY: caller guarantees `dst` has `h` writable rows of `w` `T` samples
    // at `dst_stride` (initialized if `src0 == dst` or `src1 == dst`, with
    // matching stride), `src0` and `src1` have `h` initialized readable rows
    // of `w` `T` samples at their strides, and any pointer unequal to `dst`
    // does not overlap `dst`.
    #[inline(always)]
    pub(crate) unsafe fn from_raw(
        d: (*mut T, u32),
        s0: (*const T, u32),
        s1: (*const T, u32),
        w: usize,
        h: usize,
    ) -> Self {
        let (ds, a, b) = (d.1 as isize, s0.1 as isize, s1.1 as isize);
        match (s0.0 == d.0, s1.0 == d.0) {
            (false, false) => {
                let dst = Plane2DMut::from_raw(d.0.cast(), ds, w, h);
                let src0 = Plane2D::from_raw(s0.0, a, w, h);
                let src1 = Plane2D::from_raw(s1.0, b, w, h);
                Self::Disjoint { dst, src0, src1 }
            }
            (true, false) => {
                let dst = Plane2DMut::from_raw(d.0, ds, w, h);
                Self::InPlaceSrc0 {
                    dst,
                    src1: Plane2D::from_raw(s1.0, b, w, h),
                }
            }
            (false, true) => {
                let dst = Plane2DMut::from_raw(d.0, ds, w, h);
                Self::InPlaceSrc1 {
                    dst,
                    src0: Plane2D::from_raw(s0.0, a, w, h),
                }
            }
            (true, true) => Self::InPlaceBoth {
                dst: Plane2DMut::from_raw(d.0, ds, w, h),
            },
        }
    }
}

#[forbid(unsafe_code)]
mod core {
    use ::core::mem::MaybeUninit;

    use crate::aom_dsp::aom_dsp_common::{clip_pixel, clip_pixel_highbd};
    use crate::aom_dsp::variance::Plane2D;
    use crate::platform::c_assert;
    use crate::types::*;

    use super::Plane2DMut;

    pub(super) const HALF_TAPS: isize = (SUBPEL_TAPS / 2 - 1) as isize;
    pub(super) const TAPS: usize = SUBPEL_TAPS as usize;

    pub(super) trait ConvPixel: Copy {
        fn to_i32(self) -> i32;
        fn clip(v: i32, bd: i32) -> Self;
    }

    impl ConvPixel for u8 {
        #[inline(always)]
        fn to_i32(self) -> i32 {
            i32::from(self)
        }

        #[inline(always)]
        fn clip(v: i32, _bd: i32) -> Self {
            clip_pixel(v)
        }
    }

    impl ConvPixel for u16 {
        #[inline(always)]
        fn to_i32(self) -> i32 {
            i32::from(self)
        }

        #[inline(always)]
        fn clip(v: i32, bd: i32) -> Self {
            clip_pixel_highbd(v, bd)
        }
    }

    #[inline(always)]
    fn round_shift7(sum: i32) -> i32 {
        (sum + ((1 << 7) >> 1)) >> 7
    }

    #[inline]
    pub(super) fn horiz_col_bounds(x0_q4: i32, x_step_q4: i32, w: i32) -> (isize, usize) {
        if w <= 0 {
            return (0, 0);
        }
        let first_col = (x0_q4 >> SUBPEL_BITS) as isize - HALF_TAPS;
        let last_col = ((x0_q4 + (w - 1) * x_step_q4) >> SUBPEL_BITS) as isize - HALF_TAPS;
        let min_col = first_col.min(last_col);
        let max_col = first_col.max(last_col) + TAPS as isize;
        (min_col, (max_col - min_col) as usize)
    }

    #[inline]
    pub(super) fn vert_row_bounds(y0_q4: i32, y_step_q4: i32, h: i32) -> (isize, usize) {
        if h <= 0 {
            return (0, 0);
        }
        let first_row = (y0_q4 >> SUBPEL_BITS) as isize - HALF_TAPS;
        let last_row = ((y0_q4 + (h - 1) * y_step_q4) >> SUBPEL_BITS) as isize - HALF_TAPS;
        let min_row = first_row.min(last_row);
        let max_row = first_row.max(last_row) + TAPS as isize;
        (min_row, (max_row - min_row) as usize)
    }

    #[inline]
    pub(super) fn convolve_horiz_row<T: ConvPixel>(
        src_row: &[T],
        min_col: isize,
        dst_row: &mut [MaybeUninit<T>],
        x_filters: &[InterpKernel; 16],
        x0_q4: i32,
        x_step_q4: i32,
        bd: i32,
    ) {
        let mut x_q4 = x0_q4;
        for dst_px in dst_row.iter_mut() {
            let col = ((x_q4 >> SUBPEL_BITS) as isize - HALF_TAPS - min_col) as usize;
            let x_filter = &x_filters[(x_q4 & SUBPEL_MASK) as usize];
            let win = &src_row[col..col + TAPS];
            let mut sum = 0i32;
            for (&s, &f) in win.iter().zip(x_filter) {
                sum += s.to_i32() * i32::from(f);
            }
            dst_px.write(T::clip(round_shift7(sum), bd));
            x_q4 += x_step_q4;
        }
    }

    #[inline]
    pub(super) fn convolve_horiz<T: ConvPixel>(
        src: Plane2D<'_, T>,
        min_col: isize,
        mut dst: Plane2DMut<'_, MaybeUninit<T>>,
        x_filters: &[InterpKernel; 16],
        x0_q4: i32,
        x_step_q4: i32,
        bd: i32,
    ) {
        for y in 0..dst.height() {
            convolve_horiz_row(
                src.row(y),
                min_col,
                dst.row_mut(y),
                x_filters,
                x0_q4,
                x_step_q4,
                bd,
            );
        }
    }

    #[inline]
    pub(super) fn convolve_vert_row<T: ConvPixel>(
        src_rows: &[&[T]; 8],
        dst_row: &mut [MaybeUninit<T>],
        y_filter: &InterpKernel,
        bd: i32,
    ) {
        let f0 = i32::from(y_filter[0]);
        let f1 = i32::from(y_filter[1]);
        let f2 = i32::from(y_filter[2]);
        let f3 = i32::from(y_filter[3]);
        let f4 = i32::from(y_filter[4]);
        let f5 = i32::from(y_filter[5]);
        let f6 = i32::from(y_filter[6]);
        let f7 = i32::from(y_filter[7]);
        let r0 = src_rows[0];
        let r1 = src_rows[1];
        let r2 = src_rows[2];
        let r3 = src_rows[3];
        let r4 = src_rows[4];
        let r5 = src_rows[5];
        let r6 = src_rows[6];
        let r7 = src_rows[7];
        for (x, dst_px) in dst_row.iter_mut().enumerate() {
            let sum = r0[x].to_i32() * f0
                + r1[x].to_i32() * f1
                + r2[x].to_i32() * f2
                + r3[x].to_i32() * f3
                + r4[x].to_i32() * f4
                + r5[x].to_i32() * f5
                + r6[x].to_i32() * f6
                + r7[x].to_i32() * f7;
            dst_px.write(T::clip(round_shift7(sum), bd));
        }
    }

    #[inline]
    pub(super) fn convolve_vert<T: ConvPixel>(
        src: Plane2D<'_, T>,
        min_row: isize,
        mut dst: Plane2DMut<'_, MaybeUninit<T>>,
        y_filters: &[InterpKernel; 16],
        y0_q4: i32,
        y_step_q4: i32,
        bd: i32,
    ) {
        let mut y_q4 = y0_q4;
        for y in 0..dst.height() {
            let base_row = ((y_q4 >> SUBPEL_BITS) as isize - HALF_TAPS - min_row) as usize;
            let y_filter = &y_filters[(y_q4 & SUBPEL_MASK) as usize];
            let src_rows: [&[T]; 8] = ::core::array::from_fn(|k| src.row(base_row + k));
            convolve_vert_row(&src_rows, dst.row_mut(y), y_filter, bd);
            y_q4 += y_step_q4;
        }
    }

    #[inline]
    pub(super) fn validate_scaled_2d(w: i32, h: i32, x_step_q4: i32, y_step_q4: i32) {
        c_assert!(
            w <= 64,
            c"w <= 64",
            c"upstream/aom/aom_dsp/aom_convolve.c",
            137,
            c"aom_scaled_2d_c"
        );
        c_assert!(
            h <= 64,
            c"h <= 64",
            c"upstream/aom/aom_dsp/aom_convolve.c",
            138,
            c"aom_scaled_2d_c"
        );
        c_assert!(
            y_step_q4 <= 32 || (y_step_q4 <= 64 && h <= 32),
            c"y_step_q4 <= 32 || (y_step_q4 <= 64 && h <= 32)",
            c"upstream/aom/aom_dsp/aom_convolve.c",
            139,
            c"aom_scaled_2d_c"
        );
        c_assert!(
            x_step_q4 <= 64,
            c"x_step_q4 <= 64",
            c"upstream/aom/aom_dsp/aom_convolve.c",
            140,
            c"aom_scaled_2d_c"
        );
    }

    #[inline]
    pub(super) fn scaled_2d_bounds(
        x0_q4: i32,
        x_step_q4: i32,
        y0_q4: i32,
        y_step_q4: i32,
        w: i32,
        h: i32,
    ) -> (isize, usize, usize) {
        let (min_col, row_len) = horiz_col_bounds(x0_q4, x_step_q4, w);
        let im_h = ((((h - 1) * y_step_q4 + y0_q4) >> SUBPEL_BITS) + SUBPEL_TAPS) as usize;
        (min_col, row_len, im_h)
    }

    #[inline]
    pub(super) fn scaled_2d(
        src: Plane2D<'_, u8>,
        min_col: isize,
        mut dst: Plane2DMut<'_, MaybeUninit<u8>>,
        filters: &[InterpKernel; 16],
        x0_q4: i32,
        x_step_q4: i32,
        y0_q4: i32,
        y_step_q4: i32,
    ) {
        let w = dst.width();
        let h = dst.height();
        let im_h = src.height();
        let mut temp = [0u8; 64 * 135];
        for y in 0..im_h {
            let src_row = src.row(y);
            let mut x_q4 = x0_q4;
            for dst_px in &mut temp[y * w..(y + 1) * w] {
                let col = ((x_q4 >> SUBPEL_BITS) as isize - HALF_TAPS - min_col) as usize;
                let x_filter = &filters[(x_q4 & SUBPEL_MASK) as usize];
                let mut sum = 0i32;
                for (&s, &f) in src_row[col..col + TAPS].iter().zip(x_filter) {
                    sum += i32::from(s) * i32::from(f);
                }
                *dst_px = clip_pixel(round_shift7(sum));
                x_q4 += x_step_q4;
            }
        }
        let mut y_q4 = y0_q4;
        for y in 0..h {
            let base_row = (y_q4 >> SUBPEL_BITS) as usize;
            let y_filter = &filters[(y_q4 & SUBPEL_MASK) as usize];
            let src_rows: [&[u8]; 8] = ::core::array::from_fn(|k| {
                let start = (base_row + k) * w;
                &temp[start..start + w]
            });
            convolve_vert_row(&src_rows, dst.row_mut(y), y_filter, 8);
            y_q4 += y_step_q4;
        }
    }
    #[derive(Clone, Copy)]
    pub(super) struct HorizSetup {
        pub filters: *const [InterpKernel; 16],
        pub min_col: isize,
        pub row_len: usize,
        pub w: usize,
        pub h: usize,
        pub x0_q4: i32,
        pub x_step_q4: i32,
        pub bd: i32,
    }

    #[derive(Clone, Copy)]
    pub(super) struct VertSetup {
        pub filters: *const [InterpKernel; 16],
        pub min_row: isize,
        pub row_cnt: usize,
        pub w: usize,
        pub h: usize,
        pub y0_q4: i32,
        pub y_step_q4: i32,
        pub bd: i32,
    }

    #[derive(Clone, Copy)]
    pub(super) struct ScaledSetup {
        pub src_off: isize,
        pub min_col: isize,
        pub row_len: usize,
        pub im_h: usize,
        pub w: usize,
        pub h: usize,
        pub x0_q4: i32,
        pub x_step_q4: i32,
        pub y0_q4: i32,
        pub y_step_q4: i32,
    }

    #[inline]
    pub(super) fn prep_horiz(
        filter_x: *const i16,
        x_step_q4: i32,
        w: i32,
        h: i32,
        bd: i32,
    ) -> Option<HorizSetup> {
        if w <= 0 || h <= 0 {
            return None;
        }
        let base = super::get_filter_base(filter_x);
        let x0_q4 = super::get_filter_offset(filter_x, base);
        let (min_col, row_len) = horiz_col_bounds(x0_q4, x_step_q4, w);
        Some(HorizSetup {
            filters: base.cast(),
            min_col,
            row_len,
            w: w as usize,
            h: h as usize,
            x0_q4,
            x_step_q4,
            bd,
        })
    }

    #[inline]
    pub(super) fn prep_vert(
        filter_y: *const i16,
        y_step_q4: i32,
        w: i32,
        h: i32,
        bd: i32,
    ) -> Option<VertSetup> {
        if w <= 0 || h <= 0 {
            return None;
        }
        let base = super::get_filter_base(filter_y);
        let y0_q4 = super::get_filter_offset(filter_y, base);
        let (min_row, row_cnt) = vert_row_bounds(y0_q4, y_step_q4, h);
        Some(VertSetup {
            filters: base.cast(),
            min_row,
            row_cnt,
            w: w as usize,
            h: h as usize,
            y0_q4,
            y_step_q4,
            bd,
        })
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn prep_scaled(
        src_stride: isize,
        x0_q4: i32,
        x_step_q4: i32,
        y0_q4: i32,
        y_step_q4: i32,
        w: i32,
        h: i32,
    ) -> Option<ScaledSetup> {
        validate_scaled_2d(w, h, x_step_q4, y_step_q4);
        if w <= 0 || h <= 0 {
            return None;
        }
        let (min_col, row_len, im_h) = scaled_2d_bounds(x0_q4, x_step_q4, y0_q4, y_step_q4, w, h);
        Some(ScaledSetup {
            src_off: -src_stride * HALF_TAPS + min_col,
            min_col,
            row_len,
            im_h,
            w: w as usize,
            h: h as usize,
            x0_q4,
            x_step_q4,
            y0_q4,
            y_step_q4,
        })
    }

    #[inline]
    pub(super) fn run_horiz<T: ConvPixel>(
        src: Plane2D<'_, T>,
        dst: Plane2DMut<'_, MaybeUninit<T>>,
        filters: &[InterpKernel; 16],
        p: HorizSetup,
    ) {
        convolve_horiz(src, p.min_col, dst, filters, p.x0_q4, p.x_step_q4, p.bd);
    }

    #[inline]
    pub(super) fn run_vert<T: ConvPixel>(
        src: Plane2D<'_, T>,
        dst: Plane2DMut<'_, MaybeUninit<T>>,
        filters: &[InterpKernel; 16],
        p: VertSetup,
    ) {
        convolve_vert(src, p.min_row, dst, filters, p.y0_q4, p.y_step_q4, p.bd);
    }

    #[inline]
    pub(super) fn run_scaled(
        src: Plane2D<'_, u8>,
        dst: Plane2DMut<'_, MaybeUninit<u8>>,
        filters: &[InterpKernel; 16],
        p: ScaledSetup,
    ) {
        scaled_2d(
            src,
            p.min_col,
            dst,
            filters,
            p.x0_q4,
            p.x_step_q4,
            p.y0_q4,
            p.y_step_q4,
        );
    }
}

pub(crate) extern "C-unwind" fn get_filter_base(filter: *const i16) -> *const InterpKernel {
    filter.map_addr(|addr| addr & !0xff).cast::<InterpKernel>()
}

pub(crate) extern "C-unwind" fn get_filter_offset(f: *const i16, base: *const InterpKernel) -> i32 {
    (f.addr().wrapping_sub(base.addr()) as isize / ::core::mem::size_of::<InterpKernel>() as isize)
        as i32
}

// SAFETY: caller guarantees `filter_x` points into a 256-byte-aligned
// `[InterpKernel; 16]` table, `src` has `h` readable rows covering horizontal
// tap bounds at `src_stride`, and `dst` has `h` writable rows of `w` `u8`
// samples at `dst_stride` not aliasing `src`.
pub unsafe extern "C-unwind" fn aom_convolve8_horiz_c(
    src: *const u8,
    ss: isize,
    dst: *mut u8,
    ds: isize,
    fx: *const i16,
    xs: i32,
    _fy: *const i16,
    _ys: i32,
    w: i32,
    h: i32,
) {
    if let Some(p) = core::prep_horiz(fx, xs, w, h, 8) {
        let sp = Plane2D::from_raw(src.offset(p.min_col), ss, p.row_len, p.h);
        let dp = Plane2DMut::from_raw(dst.cast(), ds, p.w, p.h);
        core::run_horiz(sp, dp, &*p.filters, p);
    }
}

// SAFETY: caller guarantees `filter_y` points into a 256-byte-aligned
// `[InterpKernel; 16]` table, `src` has readable rows covering vertical tap
// bounds of width `w` at `src_stride`, and `dst` has `h` writable rows of `w`
// `u8` samples at `dst_stride` not aliasing `src`.
pub unsafe extern "C-unwind" fn aom_convolve8_vert_c(
    src: *const u8,
    ss: isize,
    dst: *mut u8,
    ds: isize,
    _fx: *const i16,
    _xs: i32,
    fy: *const i16,
    ys: i32,
    w: i32,
    h: i32,
) {
    if let Some(p) = core::prep_vert(fy, ys, w, h, 8) {
        let sp = Plane2D::from_raw(src.offset(p.min_row * ss), ss, p.w, p.row_cnt);
        let dp = Plane2DMut::from_raw(dst.cast(), ds, p.w, p.h);
        core::run_vert(sp, dp, &*p.filters, p);
    }
}

// SAFETY: caller guarantees `w <= 64`, `h <= 64`, `x_step_q4 <= 64`,
// `y_step_q4 <= 32 || (y_step_q4 <= 64 && h <= 32)`, `filter` points to 16
// readable `InterpKernel`s, `src` has readable horizontal and vertical tap
// borders around the scaled footprint at `src_stride`, and `dst` points to `h`
// writable (possibly uninitialized) rows of `w` `u8` samples at `dst_stride`
// not aliasing `src`.
pub unsafe extern "C-unwind" fn aom_scaled_2d_c(
    src: *const u8,
    ss: isize,
    dst: *mut u8,
    ds: isize,
    f: *const InterpKernel,
    x0: i32,
    xs: i32,
    y0: i32,
    ys: i32,
    w: i32,
    h: i32,
) {
    if let Some(p) = core::prep_scaled(ss, x0, xs, y0, ys, w, h) {
        let sp = Plane2D::from_raw(src.offset(p.src_off), ss, p.row_len, p.im_h);
        let dp = Plane2DMut::from_raw(dst.cast(), ds, p.w, p.h);
        core::run_scaled(sp, dp, &*f.cast(), p);
    }
}

// SAFETY: caller guarantees that when `w > 0 && h > 0`, `src` points to `h`
// readable rows of `w` `u8` samples at `src_stride` and `dst` points to `h`
// writable (possibly uninitialized) rows of `w` `u8` samples at `dst_stride`
// (overlapping `src` and `dst` is permitted per upstream `memmove` semantics).
pub unsafe extern "C-unwind" fn aom_convolve_copy_c(
    src: *const u8,
    ss: isize,
    dst: *mut u8,
    ds: isize,
    w: i32,
    h: i32,
) {
    for y in 0..if w > 0 { h.max(0) as isize } else { 0 } {
        ::core::ptr::copy(src.offset(y * ss), dst.offset(y * ds), w as usize);
    }
}

// SAFETY: caller guarantees `src` and `dst` are `CONVERT_TO_BYTEPTR`-encoded
// pointers to 2-byte-aligned `u16` buffers with readable tap bounds and `h`
// writable rows of `w` samples not aliasing `src`, and `filter_x` points into
// a 256-byte-aligned `[InterpKernel; 16]` table.
pub unsafe extern "C-unwind" fn aom_highbd_convolve8_horiz_c(
    src: *const u8,
    ss: isize,
    dst: *mut u8,
    ds: isize,
    fx: *const i16,
    xs: i32,
    _fy: *const i16,
    _ys: i32,
    w: i32,
    h: i32,
    bd: i32,
) {
    if let Some(p) = core::prep_horiz(fx, xs, w, h, bd) {
        let s = CONVERT_TO_SHORTPTR(src).offset(p.min_col);
        let sp = Plane2D::from_raw(s, ss, p.row_len, p.h);
        let dp = Plane2DMut::from_raw(CONVERT_TO_SHORTPTR(dst).cast(), ds, p.w, p.h);
        core::run_horiz(sp, dp, &*p.filters, p);
    }
}

// SAFETY: caller guarantees `src` and `dst` are `CONVERT_TO_BYTEPTR`-encoded
// pointers to 2-byte-aligned `u16` buffers with readable vertical tap bounds
// and `h` writable rows of `w` samples not aliasing `src`, and `filter_y`
// points into a 256-byte-aligned `[InterpKernel; 16]` table.
pub unsafe extern "C-unwind" fn aom_highbd_convolve8_vert_c(
    src: *const u8,
    ss: isize,
    dst: *mut u8,
    ds: isize,
    _fx: *const i16,
    _xs: i32,
    fy: *const i16,
    ys: i32,
    w: i32,
    h: i32,
    bd: i32,
) {
    if let Some(p) = core::prep_vert(fy, ys, w, h, bd) {
        let s = CONVERT_TO_SHORTPTR(src).offset(p.min_row * ss);
        let sp = Plane2D::from_raw(s, ss, p.w, p.row_cnt);
        let dp = Plane2DMut::from_raw(CONVERT_TO_SHORTPTR(dst).cast(), ds, p.w, p.h);
        core::run_vert(sp, dp, &*p.filters, p);
    }
}

// SAFETY: caller guarantees that when `w > 0 && h > 0`, `src` points to `h`
// readable rows of `w` `u16` samples at `src_stride` and `dst` points to `h`
// writable (possibly uninitialized) rows of `w` `u16` samples at `dst_stride`
// (overlapping `src` and `dst` is permitted per upstream `memmove` semantics).
pub unsafe extern "C-unwind" fn aom_highbd_convolve_copy_c(
    src: *const u16,
    ss: isize,
    dst: *mut u16,
    ds: isize,
    w: i32,
    h: i32,
) {
    for y in 0..if w > 0 { h.max(0) as isize } else { 0 } {
        ::core::ptr::copy(src.offset(y * ss), dst.offset(y * ds), w as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::Aligned256;

    const IDENTITY_TABLE: Aligned256<[InterpKernel; 16]> =
        Aligned256([[0, 0, 0, 128, 0, 0, 0, 0]; 16]);
    const HALF_AVG_TABLE: Aligned256<[InterpKernel; 16]> =
        Aligned256([[0, 0, 0, 64, 64, 0, 0, 0]; 16]);

    #[test]
    fn filter_base_and_offset_preserve_provenance() {
        let base_ptr = IDENTITY_TABLE.0.as_ptr();
        for idx in 0..16isize {
            // SAFETY: `idx` is inside the 16-entry aligned filter table.
            let f_ptr = unsafe { base_ptr.offset(idx).cast::<i16>() };
            let got_base = get_filter_base(f_ptr);
            assert_eq!(got_base, base_ptr);
            assert_eq!(get_filter_offset(f_ptr, got_base), idx as i32);
        }
    }

    #[test]
    fn convolve_copy_horiz_vert_and_scaled_2d_under_miri() {
        const W: usize = 8;
        const H: usize = 8;
        const PAD: usize = 8;
        const SSTRIDE: usize = W + 2 * PAD;
        const DSTRIDE: usize = 12;

        let mut src = [0u8; (H + 2 * PAD) * SSTRIDE];
        for r in 0..(H + 2 * PAD) {
            for c in 0..SSTRIDE {
                src[r * SSTRIDE + c] = ((r * 13 + c * 7 + 5) & 0xff) as u8;
            }
        }

        // 1. Copy (both positive and negative strides, plus overlapping in-place).
        let mut copy_out = [MaybeUninit::<u8>::uninit(); H * DSTRIDE];
        // SAFETY: valid 8x8 source and uninitialized 8x8 output at strides.
        unsafe {
            aom_convolve_copy_c(
                src.as_ptr().add(PAD * SSTRIDE + PAD),
                SSTRIDE as isize,
                copy_out.as_mut_ptr().cast(),
                DSTRIDE as isize,
                W as i32,
                H as i32,
            );
        }
        for r in 0..H {
            for c in 0..W {
                // SAFETY: initialized above.
                assert_eq!(
                    unsafe { copy_out[r * DSTRIDE + c].assume_init() },
                    src[(PAD + r) * SSTRIDE + PAD + c]
                );
            }
        }

        // 2. Horizontal and vertical identity + averaging filters.
        let mut h_out = [MaybeUninit::<u8>::uninit(); H * DSTRIDE];
        let mut v_out = [MaybeUninit::<u8>::uninit(); H * DSTRIDE];
        let mut s2d_out = [MaybeUninit::<u8>::uninit(); H * DSTRIDE];
        // SAFETY: `src` has 8px padding on all sides; filter tables are 256-byte aligned.
        unsafe {
            let s_ptr = src.as_ptr().add(PAD * SSTRIDE + PAD);
            let f_id = IDENTITY_TABLE.0.as_ptr().add(3).cast::<i16>();
            let f_avg = HALF_AVG_TABLE.0.as_ptr().cast::<i16>();
            aom_convolve8_horiz_c(
                s_ptr,
                SSTRIDE as isize,
                h_out.as_mut_ptr().cast(),
                DSTRIDE as isize,
                f_id,
                16,
                f_id,
                16,
                W as i32,
                H as i32,
            );
            aom_convolve8_vert_c(
                s_ptr,
                SSTRIDE as isize,
                v_out.as_mut_ptr().cast(),
                DSTRIDE as isize,
                f_avg,
                16,
                f_avg,
                16,
                W as i32,
                H as i32,
            );
            aom_scaled_2d_c(
                s_ptr,
                SSTRIDE as isize,
                s2d_out.as_mut_ptr().cast(),
                DSTRIDE as isize,
                IDENTITY_TABLE.0.as_ptr(),
                0,
                16,
                0,
                16,
                W as i32,
                H as i32,
            );
        }
        for r in 0..H {
            for c in 0..W {
                let s0 = src[(PAD + r) * SSTRIDE + PAD + c];
                let s1 = src[(PAD + r + 1) * SSTRIDE + PAD + c];
                let avg = ((i32::from(s0) + i32::from(s1) + 1) >> 1) as u8;
                // SAFETY: initialized above.
                unsafe {
                    assert_eq!(h_out[r * DSTRIDE + c].assume_init(), s0);
                    assert_eq!(v_out[r * DSTRIDE + c].assume_init(), avg);
                    assert_eq!(s2d_out[r * DSTRIDE + c].assume_init(), s0);
                }
            }
        }

        // 3. Highbd typed raw helpers + copy (Miri-safe).
        let mut src16 = [0u16; (H + 2 * PAD) * SSTRIDE];
        for r in 0..(H + 2 * PAD) {
            for c in 0..SSTRIDE {
                src16[r * SSTRIDE + c] = ((r * 57 + c * 31) & 0x3ff) as u16;
            }
        }
        let mut h16 = [MaybeUninit::<u16>::uninit(); H * DSTRIDE];
        let mut v16 = [MaybeUninit::<u16>::uninit(); H * DSTRIDE];
        let mut c16 = [MaybeUninit::<u16>::uninit(); H * DSTRIDE];
        // SAFETY: `src16` has 8px padding and outputs cover `H x W` at `DSTRIDE`.
        unsafe {
            let s16 = src16.as_ptr().add(PAD * SSTRIDE + PAD);
            let (min_col, row_len) = core::horiz_col_bounds(0, 16, W as i32);
            let src_h = Plane2D::from_raw(s16.offset(min_col), SSTRIDE as isize, row_len, H);
            let dst_h = Plane2DMut::from_raw(h16.as_mut_ptr(), DSTRIDE as isize, W, H);
            core::convolve_horiz(src_h, min_col, dst_h, &IDENTITY_TABLE.0, 0, 16, 10);

            let (min_row, row_cnt) = core::vert_row_bounds(0, 16, H as i32);
            let src_v = Plane2D::from_raw(
                s16.offset(min_row * SSTRIDE as isize),
                SSTRIDE as isize,
                W,
                row_cnt,
            );
            let dst_v = Plane2DMut::from_raw(v16.as_mut_ptr(), DSTRIDE as isize, W, H);
            core::convolve_vert(src_v, min_row, dst_v, &HALF_AVG_TABLE.0, 0, 16, 10);

            aom_highbd_convolve_copy_c(
                s16,
                SSTRIDE as isize,
                c16.as_mut_ptr().cast(),
                DSTRIDE as isize,
                W as i32,
                H as i32,
            );
        }
        for r in 0..H {
            for c in 0..W {
                let s0 = src16[(PAD + r) * SSTRIDE + PAD + c];
                let s1 = src16[(PAD + r + 1) * SSTRIDE + PAD + c];
                let avg = ((i32::from(s0) + i32::from(s1) + 1) >> 1) as u16;
                // SAFETY: initialized above.
                unsafe {
                    assert_eq!(h16[r * DSTRIDE + c].assume_init(), s0);
                    assert_eq!(v16[r * DSTRIDE + c].assume_init(), avg);
                    assert_eq!(c16[r * DSTRIDE + c].assume_init(), s0);
                }
            }
        }
    }
}
