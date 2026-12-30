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

use ::core::mem::MaybeUninit;

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use ::core::mem::MaybeUninit;

    use crate::aom_dsp::aom_dsp_common::{clip_pixel, clip_pixel_highbd};
    use crate::platform::c_assert;
    use crate::types::*;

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
        let first_col = (x0_q4 >> SUBPEL_BITS) as isize - HALF_TAPS;
        let last_col = ((x0_q4 + (w - 1) * x_step_q4) >> SUBPEL_BITS) as isize - HALF_TAPS;
        let min_col = first_col.min(last_col);
        let max_col = first_col.max(last_col) + TAPS as isize;
        (min_col, (max_col - min_col) as usize)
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
    pub(super) fn scaled_intermediate_height(h: i32, y0_q4: i32, y_step_q4: i32) -> i32 {
        (((h - 1) * y_step_q4 + y0_q4) >> SUBPEL_BITS) + SUBPEL_TAPS
    }

    #[inline]
    pub(super) fn convolve_vert_packed_row(
        temp: &[u8],
        w: usize,
        dst_row: &mut [MaybeUninit<u8>],
        y_filters: &[InterpKernel; 16],
        y_q4: i32,
    ) {
        let base_row = (y_q4 >> SUBPEL_BITS) as usize;
        let y_filter = &y_filters[(y_q4 & SUBPEL_MASK) as usize];
        let src_rows: [&[u8]; 8] = ::core::array::from_fn(|k| {
            let start = (base_row + k) * w;
            &temp[start..start + w]
        });
        convolve_vert_row(&src_rows, dst_row, y_filter, 8);
    }
}

// SAFETY: caller guarantees `src` points to `h` readable rows covering columns
// `[min_col, min_col + row_len)` at `src_stride` (where `min_col`/`row_len`
// match `core::horiz_col_bounds(x0_q4, x_step_q4, w)`), `dst` points to `h`
// writable (possibly uninitialized) rows of `w` `T` samples at `dst_stride`
// not aliasing `src`, and `x_filters` points to 16 readable `InterpKernel`s.
#[allow(clippy::too_many_arguments)]
unsafe fn convolve_horiz_raw<T: core::ConvPixel>(
    src: *const T,
    src_stride: isize,
    dst: *mut T,
    dst_stride: isize,
    x_filters: *const InterpKernel,
    x0_q4: i32,
    x_step_q4: i32,
    w: i32,
    h: i32,
    bd: i32,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let filters = &*x_filters.cast::<[InterpKernel; 16]>();
    let (min_col, row_len) = core::horiz_col_bounds(x0_q4, x_step_q4, w);
    let w_usize = w as usize;
    for y in 0..h as isize {
        let src_row = ::core::slice::from_raw_parts(src.offset(y * src_stride + min_col), row_len);
        let dst_row = ::core::slice::from_raw_parts_mut(
            dst.offset(y * dst_stride).cast::<MaybeUninit<T>>(),
            w_usize,
        );
        core::convolve_horiz_row(src_row, min_col, dst_row, filters, x0_q4, x_step_q4, bd);
    }
}

// SAFETY: caller guarantees `src` points to readable rows covering
// `((y0_q4 + y * y_step_q4) >> SUBPEL_BITS) - 3 .. +8` of width `w` at
// `src_stride` for every `0 <= y < h`, `dst` points to `h` writable (possibly
// uninitialized) rows of `w` `T` samples at `dst_stride` not aliasing `src`,
// and `y_filters` points to 16 readable `InterpKernel`s.
#[allow(clippy::too_many_arguments)]
unsafe fn convolve_vert_raw<T: core::ConvPixel>(
    src: *const T,
    src_stride: isize,
    dst: *mut T,
    dst_stride: isize,
    y_filters: *const InterpKernel,
    y0_q4: i32,
    y_step_q4: i32,
    w: i32,
    h: i32,
    bd: i32,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let filters = &*y_filters.cast::<[InterpKernel; 16]>();
    let w_usize = w as usize;
    let mut y_q4 = y0_q4;
    for y in 0..h as isize {
        let base_row = (y_q4 >> SUBPEL_BITS) as isize - core::HALF_TAPS;
        let y_filter = &filters[(y_q4 & SUBPEL_MASK) as usize];
        let src_rows: [&[T]; 8] = ::core::array::from_fn(|k| {
            ::core::slice::from_raw_parts(src.offset((base_row + k as isize) * src_stride), w_usize)
        });
        let dst_row = ::core::slice::from_raw_parts_mut(
            dst.offset(y * dst_stride).cast::<MaybeUninit<T>>(),
            w_usize,
        );
        core::convolve_vert_row(&src_rows, dst_row, y_filter, bd);
        y_q4 += y_step_q4;
    }
}

// SAFETY: caller guarantees that when `w > 0 && h > 0`, `src` points to `h`
// readable rows of `w` `T` elements at `src_stride` and `dst` points to `h`
// writable (possibly uninitialized) rows of `w` `T` elements at `dst_stride`
// (overlapping `src` and `dst` is permitted per upstream `memmove` semantics).
unsafe fn convolve_copy_raw<T: Copy>(
    src: *const T,
    src_stride: isize,
    dst: *mut T,
    dst_stride: isize,
    w: i32,
    h: i32,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let w_usize = w as usize;
    for y in 0..h as isize {
        ::core::ptr::copy(
            src.offset(y * src_stride),
            dst.offset(y * dst_stride),
            w_usize,
        );
    }
}

pub(crate) extern "C-unwind" fn get_filter_base(filter: *const i16) -> *const InterpKernel {
    filter.map_addr(|addr| addr & !0xff).cast::<InterpKernel>()
}

// SAFETY: caller guarantees `f` and `base` lie in the same 256-byte-aligned
// `[InterpKernel; 16]` table allocation, with `f` aligned to `InterpKernel`.
pub(crate) unsafe extern "C-unwind" fn get_filter_offset(
    f: *const i16,
    base: *const InterpKernel,
) -> i32 {
    f.cast::<InterpKernel>().offset_from(base) as i32
}

// SAFETY: caller guarantees `filter_x` points into a 256-byte-aligned
// `[InterpKernel; 16]` table and `src`/`dst` satisfy `convolve_horiz_raw::<u8>`
// preconditions.
pub unsafe extern "C-unwind" fn aom_convolve8_horiz_c(
    src: *const u8,
    src_stride: isize,
    dst: *mut u8,
    dst_stride: isize,
    filter_x: *const i16,
    x_step_q4: i32,
    _filter_y: *const i16,
    _y_step_q4: i32,
    w: i32,
    h: i32,
) {
    let filters_x = get_filter_base(filter_x);
    let x0_q4 = get_filter_offset(filter_x, filters_x);
    convolve_horiz_raw(
        src, src_stride, dst, dst_stride, filters_x, x0_q4, x_step_q4, w, h, 8,
    );
}

// SAFETY: caller guarantees `filter_y` points into a 256-byte-aligned
// `[InterpKernel; 16]` table and `src`/`dst` satisfy `convolve_vert_raw::<u8>`
// preconditions.
pub unsafe extern "C-unwind" fn aom_convolve8_vert_c(
    src: *const u8,
    src_stride: isize,
    dst: *mut u8,
    dst_stride: isize,
    _filter_x: *const i16,
    _x_step_q4: i32,
    filter_y: *const i16,
    y_step_q4: i32,
    w: i32,
    h: i32,
) {
    let filters_y = get_filter_base(filter_y);
    let y0_q4 = get_filter_offset(filter_y, filters_y);
    convolve_vert_raw(
        src, src_stride, dst, dst_stride, filters_y, y0_q4, y_step_q4, w, h, 8,
    );
}

// SAFETY: caller guarantees `w <= 64`, `h <= 64`, `x_step_q4 <= 64`,
// `y_step_q4 <= 32 || (y_step_q4 <= 64 && h <= 32)`, `filter` points to 16
// readable `InterpKernel`s, `src` has readable horizontal and vertical tap
// borders around the scaled footprint at `src_stride`, and `dst` points to `h`
// writable (possibly uninitialized) rows of `w` `u8` samples at `dst_stride`
// not aliasing `src`.
pub unsafe extern "C-unwind" fn aom_scaled_2d_c(
    src: *const u8,
    src_stride: isize,
    dst: *mut u8,
    dst_stride: isize,
    filter: *const InterpKernel,
    x0_q4: i32,
    x_step_q4: i32,
    y0_q4: i32,
    y_step_q4: i32,
    w: i32,
    h: i32,
) {
    core::validate_scaled_2d(w, h, x_step_q4, y_step_q4);
    if w <= 0 || h <= 0 {
        return;
    }
    let intermediate_height = core::scaled_intermediate_height(h, y0_q4, y_step_q4);
    let w_usize = w as usize;
    let im_h_usize = intermediate_height as usize;
    let filters = &*filter.cast::<[InterpKernel; 16]>();
    let (min_col, row_len) = core::horiz_col_bounds(x0_q4, x_step_q4, w);

    // Pack the intermediate block tightly at stride `w` so the entire active
    // prefix `0..im_h_usize * w_usize` is initialized with zero stack zeroing.
    let mut temp = [MaybeUninit::<u8>::uninit(); 64 * 135];
    let src_top = src.offset(-src_stride * core::HALF_TAPS);
    for y in 0..im_h_usize {
        let src_row = ::core::slice::from_raw_parts(
            src_top.offset(y as isize * src_stride + min_col),
            row_len,
        );
        let dst_row = &mut temp[y * w_usize..(y + 1) * w_usize];
        core::convolve_horiz_row(src_row, min_col, dst_row, filters, x0_q4, x_step_q4, 8);
    }

    // All `im_h_usize * w_usize` elements of `temp` were written above.
    let temp_init = ::core::slice::from_raw_parts(temp.as_ptr().cast::<u8>(), im_h_usize * w_usize);
    let mut y_q4 = y0_q4;
    for y in 0..h as isize {
        let dst_row = ::core::slice::from_raw_parts_mut(
            dst.offset(y * dst_stride).cast::<MaybeUninit<u8>>(),
            w_usize,
        );
        core::convolve_vert_packed_row(temp_init, w_usize, dst_row, filters, y_q4);
        y_q4 += y_step_q4;
    }
}

// SAFETY: caller guarantees that when `w > 0 && h > 0`, `src` points to `h`
// readable rows of `w` `u8` samples at `src_stride` and `dst` points to `h`
// writable (possibly uninitialized) rows of `w` `u8` samples at `dst_stride`.
pub unsafe extern "C-unwind" fn aom_convolve_copy_c(
    src: *const u8,
    src_stride: isize,
    dst: *mut u8,
    dst_stride: isize,
    w: i32,
    h: i32,
) {
    convolve_copy_raw(src, src_stride, dst, dst_stride, w, h);
}

// SAFETY: caller guarantees `src` and `dst` are `CONVERT_TO_BYTEPTR`-encoded
// pointers to 2-byte-aligned `u16` buffers satisfying `convolve_horiz_raw::<u16>`
// preconditions, and `filter_x` points into a 256-byte-aligned
// `[InterpKernel; 16]` table.
pub unsafe extern "C-unwind" fn aom_highbd_convolve8_horiz_c(
    src: *const u8,
    src_stride: isize,
    dst: *mut u8,
    dst_stride: isize,
    filter_x: *const i16,
    x_step_q4: i32,
    _filter_y: *const i16,
    _y_step_q4: i32,
    w: i32,
    h: i32,
    bd: i32,
) {
    let filters_x = get_filter_base(filter_x);
    let x0_q4 = get_filter_offset(filter_x, filters_x);
    convolve_horiz_raw(
        CONVERT_TO_SHORTPTR(src).cast_const(),
        src_stride,
        CONVERT_TO_SHORTPTR(dst),
        dst_stride,
        filters_x,
        x0_q4,
        x_step_q4,
        w,
        h,
        bd,
    );
}

// SAFETY: caller guarantees `src` and `dst` are `CONVERT_TO_BYTEPTR`-encoded
// pointers to 2-byte-aligned `u16` buffers satisfying `convolve_vert_raw::<u16>`
// preconditions, and `filter_y` points into a 256-byte-aligned
// `[InterpKernel; 16]` table.
pub unsafe extern "C-unwind" fn aom_highbd_convolve8_vert_c(
    src: *const u8,
    src_stride: isize,
    dst: *mut u8,
    dst_stride: isize,
    _filter_x: *const i16,
    _x_step_q4: i32,
    filter_y: *const i16,
    y_step_q4: i32,
    w: i32,
    h: i32,
    bd: i32,
) {
    let filters_y = get_filter_base(filter_y);
    let y0_q4 = get_filter_offset(filter_y, filters_y);
    convolve_vert_raw(
        CONVERT_TO_SHORTPTR(src).cast_const(),
        src_stride,
        CONVERT_TO_SHORTPTR(dst),
        dst_stride,
        filters_y,
        y0_q4,
        y_step_q4,
        w,
        h,
        bd,
    );
}

// SAFETY: caller guarantees that when `w > 0 && h > 0`, `src` points to `h`
// readable rows of `w` `u16` samples at `src_stride` and `dst` points to `h`
// writable (possibly uninitialized) rows of `w` `u16` samples at `dst_stride`.
pub unsafe extern "C-unwind" fn aom_highbd_convolve_copy_c(
    src: *const u16,
    src_stride: isize,
    dst: *mut u16,
    dst_stride: isize,
    w: i32,
    h: i32,
) {
    convolve_copy_raw(src, src_stride, dst, dst_stride, w, h);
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
            // SAFETY: `f_ptr` and `got_base` lie in `IDENTITY_TABLE`.
            assert_eq!(unsafe { get_filter_offset(f_ptr, got_base) }, idx as i32);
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
            convolve_horiz_raw(
                s16,
                SSTRIDE as isize,
                h16.as_mut_ptr().cast(),
                DSTRIDE as isize,
                IDENTITY_TABLE.0.as_ptr(),
                0,
                16,
                W as i32,
                H as i32,
                10,
            );
            convolve_vert_raw(
                s16,
                SSTRIDE as isize,
                v16.as_mut_ptr().cast(),
                DSTRIDE as isize,
                HALF_AVG_TABLE.0.as_ptr(),
                0,
                16,
                W as i32,
                H as i32,
                10,
            );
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
