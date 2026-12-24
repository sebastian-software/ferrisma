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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use libc::memmove;

#[inline]
extern "C-unwind" fn clip_pixel(val: i32) -> u8 {
    return (if val > 255 {
        255
    } else if val < 0 {
        0
    } else {
        val
    }) as u8;
}
#[inline]
extern "C-unwind" fn clamp(value: i32, low: i32, high: i32) -> i32 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
#[inline]
extern "C-unwind" fn clip_pixel_highbd(val: i32, bd: i32) -> u16 {
    match bd {
        10 => {
            return clamp(val, 0, 1023) as u16;
        }
        12 => {
            return clamp(val, 0, 4095) as u16;
        }
        8 | _ => {
            return clamp(val, 0, 255) as u16;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn horz_scalar_product(a: *const u8, b: *const i16) -> i32 {
    let mut sum: i32 = 0;
    let mut k: i32 = 0;
    while k < SUBPEL_TAPS {
        sum += *a.offset(k as isize) as i32 * *b.offset(k as isize) as i32;
        k += 1;
    }
    return sum;
}
#[inline]
unsafe extern "C-unwind" fn vert_scalar_product(
    a: *const u8,
    a_stride: isize,
    b: *const i16,
) -> i32 {
    let mut sum: i32 = 0;
    let mut k: i32 = 0;
    while k < SUBPEL_TAPS {
        sum += *a.offset((k as isize * a_stride) as isize) as i32 * *b.offset(k as isize) as i32;
        k += 1;
    }
    return sum;
}
unsafe extern "C-unwind" fn convolve_horiz(
    mut src: *const u8,
    src_stride: isize,
    mut dst: *mut u8,
    dst_stride: isize,
    x_filters: *const InterpKernel,
    x0_q4: i32,
    x_step_q4: i32,
    w: i32,
    h: i32,
) {
    src = src.offset(-((SUBPEL_TAPS / 2 - 1) as isize));
    let mut y: i32 = 0;
    while y < h {
        let mut x_q4: i32 = x0_q4;
        let mut x: i32 = 0;
        while x < w {
            let src_x: *const u8 = &*src.offset((x_q4 >> SUBPEL_BITS) as isize) as *const u8;
            let x_filter: *const i16 = (*x_filters.offset((x_q4 & SUBPEL_MASK) as isize)).as_ptr();
            let sum: i32 = horz_scalar_product(src_x, x_filter) as i32;
            *dst.offset(x as isize) = clip_pixel(sum + (1 << 7 >> 1) >> 7);
            x_q4 += x_step_q4;
            x += 1;
        }
        src = src.offset(src_stride as isize);
        dst = dst.offset(dst_stride as isize);
        y += 1;
    }
}
unsafe extern "C-unwind" fn convolve_vert(
    mut src: *const u8,
    src_stride: isize,
    mut dst: *mut u8,
    dst_stride: isize,
    y_filters: *const InterpKernel,
    y0_q4: i32,
    y_step_q4: i32,
    w: i32,
    h: i32,
) {
    src = src.offset(-((src_stride * (SUBPEL_TAPS / 2 - 1) as isize) as isize));
    let mut x: i32 = 0;
    while x < w {
        let mut y_q4: i32 = y0_q4;
        let mut y: i32 = 0;
        while y < h {
            let src_y: *const u8 =
                &*src.offset(((y_q4 >> SUBPEL_BITS) as isize * src_stride) as isize) as *const u8;
            let y_filter: *const i16 = (*y_filters.offset((y_q4 & SUBPEL_MASK) as isize)).as_ptr();
            let sum: i32 = vert_scalar_product(src_y as *const u8, src_stride, y_filter) as i32;
            *dst.offset((y as isize * dst_stride) as isize) = clip_pixel(sum + (1 << 7 >> 1) >> 7);
            y_q4 += y_step_q4;
            y += 1;
        }
        src = src.offset(1);
        dst = dst.offset(1);
        x += 1;
    }
}
extern "C-unwind" fn get_filter_base(filter: *const i16) -> *const InterpKernel {
    return (filter as isize & !(0xff as isize)) as *const InterpKernel;
}
unsafe extern "C-unwind" fn get_filter_offset(f: *const i16, base: *const InterpKernel) -> i32 {
    return (f as isize as *const InterpKernel).offset_from(base) as isize as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_convolve8_horiz_c")]
pub unsafe extern "C-unwind" fn aom_convolve8_horiz_c(
    src: *const u8,
    src_stride: isize,
    dst: *mut u8,
    dst_stride: isize,
    filter_x: *const i16,
    x_step_q4: i32,
    filter_y: *const i16,
    y_step_q4: i32,
    w: i32,
    h: i32,
) {
    let filters_x: *const InterpKernel = get_filter_base(filter_x) as *const InterpKernel;
    let x0_q4: i32 = get_filter_offset(filter_x, filters_x) as i32;
    convolve_horiz(
        src, src_stride, dst, dst_stride, filters_x, x0_q4, x_step_q4, w, h,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_convolve8_vert_c")]
pub unsafe extern "C-unwind" fn aom_convolve8_vert_c(
    src: *const u8,
    src_stride: isize,
    dst: *mut u8,
    dst_stride: isize,
    filter_x: *const i16,
    x_step_q4: i32,
    filter_y: *const i16,
    y_step_q4: i32,
    w: i32,
    h: i32,
) {
    let filters_y: *const InterpKernel = get_filter_base(filter_y) as *const InterpKernel;
    let y0_q4: i32 = get_filter_offset(filter_y, filters_y) as i32;
    convolve_vert(
        src, src_stride, dst, dst_stride, filters_y, y0_q4, y_step_q4, w, h,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_scaled_2d_c")]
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
    let mut temp: [u8; 8640] = [0; 8640];
    let intermediate_height: i32 = ((h - 1) * y_step_q4 + y0_q4 >> SUBPEL_BITS) + SUBPEL_TAPS;
    if cfg!(debug_assertions) as i32 != 0 && !(w <= 64) {
        crate::platform::ferrisma_assert_fail(
            b"w <= 64\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/aom_convolve.c\0" as *const u8 as *const core::ffi::c_char,
            137 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"aom_scaled_2d_c\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(h <= 64) {
        crate::platform::ferrisma_assert_fail(
            b"h <= 64\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/aom_convolve.c\0" as *const u8 as *const core::ffi::c_char,
            138 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"aom_scaled_2d_c\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(y_step_q4 <= 32 || y_step_q4 <= 64 && h <= 32) {
        crate::platform::ferrisma_assert_fail(
            b"y_step_q4 <= 32 || (y_step_q4 <= 64 && h <= 32)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/aom_convolve.c\0" as *const u8 as *const core::ffi::c_char,
            139 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"aom_scaled_2d_c\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(x_step_q4 <= 64) {
        crate::platform::ferrisma_assert_fail(
            b"x_step_q4 <= 64\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/aom_convolve.c\0" as *const u8 as *const core::ffi::c_char,
            140 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"aom_scaled_2d_c\0"))
                .as_ptr(),
        );
    } else {
    };
    convolve_horiz(
        src.offset(-((src_stride * (SUBPEL_TAPS / 2 - 1) as isize) as isize)),
        src_stride,
        temp.as_mut_ptr(),
        64 as isize,
        filter,
        x0_q4,
        x_step_q4,
        w,
        intermediate_height,
    );
    convolve_vert(
        temp.as_mut_ptr()
            .offset((64 * (SUBPEL_TAPS / 2 - 1)) as isize),
        64 as isize,
        dst,
        dst_stride,
        filter,
        y0_q4,
        y_step_q4,
        w,
        h,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_convolve_copy_c")]
pub unsafe extern "C-unwind" fn aom_convolve_copy_c(
    mut src: *const u8,
    src_stride: isize,
    mut dst: *mut u8,
    dst_stride: isize,
    w: i32,
    h: i32,
) {
    let mut r: i32 = h;
    while r > 0 {
        memmove(
            dst as *mut core::ffi::c_void,
            src as *const core::ffi::c_void,
            w as usize,
        );
        src = src.offset(src_stride as isize);
        dst = dst.offset(dst_stride as isize);
        r -= 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn highbd_vert_scalar_product(
    a: *const u16,
    a_stride: isize,
    b: *const i16,
) -> i32 {
    let mut sum: i32 = 0;
    let mut k: i32 = 0;
    while k < SUBPEL_TAPS {
        sum += *a.offset((k as isize * a_stride) as isize) as i32 * *b.offset(k as isize) as i32;
        k += 1;
    }
    return sum;
}
#[inline]
unsafe extern "C-unwind" fn highbd_horz_scalar_product(a: *const u16, b: *const i16) -> i32 {
    let mut sum: i32 = 0;
    let mut k: i32 = 0;
    while k < SUBPEL_TAPS {
        sum += *a.offset(k as isize) as i32 * *b.offset(k as isize) as i32;
        k += 1;
    }
    return sum;
}
unsafe extern "C-unwind" fn highbd_convolve_horiz(
    src8: *const u8,
    src_stride: isize,
    dst8: *mut u8,
    dst_stride: isize,
    x_filters: *const InterpKernel,
    x0_q4: i32,
    x_step_q4: i32,
    w: i32,
    h: i32,
    bd: i32,
) {
    let mut src: *mut u16 = ((src8 as usize) << 1) as *mut u16;
    let mut dst: *mut u16 = ((dst8 as usize) << 1) as *mut u16;
    src = src.offset(-((SUBPEL_TAPS / 2 - 1) as isize));
    let mut y: i32 = 0;
    while y < h {
        let mut x_q4: i32 = x0_q4;
        let mut x: i32 = 0;
        while x < w {
            let src_x: *const u16 =
                &raw mut *src.offset((x_q4 >> SUBPEL_BITS) as isize) as *mut u16;
            let x_filter: *const i16 = (*x_filters.offset((x_q4 & SUBPEL_MASK) as isize)).as_ptr();
            let sum: i32 = highbd_horz_scalar_product(src_x, x_filter) as i32;
            *dst.offset(x as isize) = clip_pixel_highbd(sum + (1 << 7 >> 1) >> 7, bd);
            x_q4 += x_step_q4;
            x += 1;
        }
        src = src.offset(src_stride as isize);
        dst = dst.offset(dst_stride as isize);
        y += 1;
    }
}
unsafe extern "C-unwind" fn highbd_convolve_vert(
    src8: *const u8,
    src_stride: isize,
    dst8: *mut u8,
    dst_stride: isize,
    y_filters: *const InterpKernel,
    y0_q4: i32,
    y_step_q4: i32,
    w: i32,
    h: i32,
    bd: i32,
) {
    let mut src: *mut u16 = ((src8 as usize) << 1) as *mut u16;
    let mut dst: *mut u16 = ((dst8 as usize) << 1) as *mut u16;
    src = src.offset(-((src_stride * (SUBPEL_TAPS / 2 - 1) as isize) as isize));
    let mut x: i32 = 0;
    while x < w {
        let mut y_q4: i32 = y0_q4;
        let mut y: i32 = 0;
        while y < h {
            let src_y: *const u16 = &raw mut *src
                .offset(((y_q4 >> SUBPEL_BITS) as isize * src_stride) as isize)
                as *mut u16;
            let y_filter: *const i16 = (*y_filters.offset((y_q4 & SUBPEL_MASK) as isize)).as_ptr();
            let sum: i32 = highbd_vert_scalar_product(src_y, src_stride, y_filter) as i32;
            *dst.offset((y as isize * dst_stride) as isize) =
                clip_pixel_highbd(sum + (1 << 7 >> 1) >> 7, bd);
            y_q4 += y_step_q4;
            y += 1;
        }
        src = src.offset(1);
        dst = dst.offset(1);
        x += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_convolve8_horiz_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_convolve8_horiz_c(
    src: *const u8,
    src_stride: isize,
    dst: *mut u8,
    dst_stride: isize,
    filter_x: *const i16,
    x_step_q4: i32,
    filter_y: *const i16,
    y_step_q4: i32,
    w: i32,
    h: i32,
    bd: i32,
) {
    let filters_x: *const InterpKernel = get_filter_base(filter_x) as *const InterpKernel;
    let x0_q4: i32 = get_filter_offset(filter_x, filters_x) as i32;
    highbd_convolve_horiz(
        src, src_stride, dst, dst_stride, filters_x, x0_q4, x_step_q4, w, h, bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_convolve8_vert_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_convolve8_vert_c(
    src: *const u8,
    src_stride: isize,
    dst: *mut u8,
    dst_stride: isize,
    filter_x: *const i16,
    x_step_q4: i32,
    filter_y: *const i16,
    y_step_q4: i32,
    w: i32,
    h: i32,
    bd: i32,
) {
    let filters_y: *const InterpKernel = get_filter_base(filter_y) as *const InterpKernel;
    let y0_q4: i32 = get_filter_offset(filter_y, filters_y) as i32;
    highbd_convolve_vert(
        src, src_stride, dst, dst_stride, filters_y, y0_q4, y_step_q4, w, h, bd,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_convolve_copy_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_convolve_copy_c(
    mut src: *const u16,
    src_stride: isize,
    mut dst: *mut u16,
    dst_stride: isize,
    w: i32,
    h: i32,
) {
    let mut y: i32 = 0;
    while y < h {
        memmove(
            dst as *mut core::ffi::c_void,
            src as *const core::ffi::c_void,
            (w as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
        );
        src = src.offset(src_stride as isize);
        dst = dst.offset(dst_stride as isize);
        y += 1;
    }
}
