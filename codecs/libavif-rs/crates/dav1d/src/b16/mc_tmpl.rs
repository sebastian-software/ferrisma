/*
 * Copyright © 2018, VideoLAN and dav1d authors
 * Copyright © 2018, Two Orioles, LLC
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *
 * 1. Redistributions of source code must retain the above copyright notice, this
 *    list of conditions and the following disclaimer.
 *
 * 2. Redistributions in binary form must reproduce the above copyright notice,
 *    this list of conditions and the following disclaimer in the documentation
 *    and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
 * ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
 * ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

// Mechanically translated from upstream/dav1d/src/mc_tmpl.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use super::types::*;
use crate::common::tables::{
    dav1d_mc_subpel_filters, dav1d_mc_warp_filter, dav1d_obmc_masks, dav1d_resize_filter,
};
use crate::types::*;
use libc::memcpy;

extern "C" {
    fn abs(_: i32) -> i32;
}
#[inline]
unsafe extern "C" fn clz(mask: u32) -> i32 {
    return mask.leading_zeros() as i32;
}
#[inline]
unsafe extern "C" fn imin(a: i32, b: i32) -> i32 {
    return if a < b { a } else { b };
}
#[inline]
unsafe extern "C" fn iclip(v: i32, min: i32, max: i32) -> i32 {
    return if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    };
}
#[inline]
unsafe extern "C" fn pixel_set(dst: *mut pixel, val: i32, num: i32) {
    let mut n: i32 = 0;
    while n < num {
        *dst.offset(n as isize) = val as pixel;
        n += 1;
    }
}
#[inline]
unsafe extern "C" fn PXSTRIDE(x: isize) -> isize {
    if (x & 1 as isize != 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"PXSTRIDE\0")).as_ptr(),
            b"bitdepth.h\0" as *const u8 as *const core::ffi::c_char,
            80,
            b"!(x & 1)\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    return x >> 1;
}
pub const PREP_BIAS: i32 = 8192;
#[inline(never)]
unsafe extern "C" fn put_c(
    mut dst: *mut pixel,
    dst_stride: isize,
    mut src: *const pixel,
    src_stride: isize,
    w: i32,
    mut h: i32,
) {
    loop {
        memcpy(
            dst as *mut core::ffi::c_void,
            src as *const core::ffi::c_void,
            (w << 1) as usize,
        );
        dst = dst.offset(dst_stride as isize);
        src = src.offset(src_stride as isize);
        h -= 1;
        if !(h != 0) {
            break;
        }
    }
}
#[inline(never)]
unsafe extern "C" fn prep_c(
    mut tmp: *mut i16,
    mut src: *const pixel,
    src_stride: isize,
    w: i32,
    mut h: i32,
    bitdepth_max: i32,
) {
    let intermediate_bits: i32 = 14 - (32 - clz(bitdepth_max as u32) as i32);
    loop {
        let mut x: i32 = 0;
        while x < w {
            *tmp.offset(x as isize) =
                (((*src.offset(x as isize) as i32) << intermediate_bits) - PREP_BIAS) as i16;
            x += 1;
        }
        tmp = tmp.offset(w as isize);
        src = src.offset(src_stride as isize);
        h -= 1;
        if !(h != 0) {
            break;
        }
    }
}
#[inline(never)]
unsafe extern "C" fn put_8tap_c(
    mut dst: *mut pixel,
    mut dst_stride: isize,
    mut src: *const pixel,
    mut src_stride: isize,
    w: i32,
    mut h: i32,
    mx: i32,
    my: i32,
    filter_type: i32,
    bitdepth_max: i32,
) {
    let intermediate_bits: i32 = 14 - (32 - clz(bitdepth_max as u32) as i32);
    let intermediate_rnd: i32 = 32 + (1 << 6 - intermediate_bits >> 1);
    let fh: *const i8 = if mx == 0 {
        0 as *const i8
    } else if w > 4 {
        (dav1d_mc_subpel_filters.0[(filter_type & 3) as usize][(mx - 1) as usize]).as_ptr()
    } else {
        (dav1d_mc_subpel_filters.0[(3 + (filter_type & 1)) as usize][(mx - 1) as usize]).as_ptr()
    };
    let fv: *const i8 = if my == 0 {
        0 as *const i8
    } else if h > 4 {
        (dav1d_mc_subpel_filters.0[(filter_type >> 2) as usize][(my - 1) as usize]).as_ptr()
    } else {
        (dav1d_mc_subpel_filters.0[(3 + (filter_type >> 2 & 1)) as usize][(my - 1) as usize])
            .as_ptr()
    };
    dst_stride = PXSTRIDE(dst_stride);
    src_stride = PXSTRIDE(src_stride);
    if !fh.is_null() {
        if !fv.is_null() {
            let mut tmp_h: i32 = h + 7;
            let mut mid: [i16; 17280] = [0; 17280];
            let mut mid_ptr: *mut i16 = mid.as_mut_ptr();
            src = src.offset(-((src_stride * 3 as isize) as isize));
            loop {
                let mut x: i32 = 0;
                while x < w {
                    *mid_ptr.offset(x as isize) =
                        (*fh.offset(0) as i32 * *src.offset((x + -3 * 1) as isize) as i32
                            + *fh.offset(1) as i32 * *src.offset((x + -2 * 1) as isize) as i32
                            + *fh.offset(2) as i32 * *src.offset((x + -1 * 1) as isize) as i32
                            + *fh.offset(3) as i32 * *src.offset((x + 0 * 1) as isize) as i32
                            + *fh.offset(4) as i32 * *src.offset((x + 1 * 1) as isize) as i32
                            + *fh.offset(5) as i32 * *src.offset((x + 2 * 1) as isize) as i32
                            + *fh.offset(6) as i32 * *src.offset((x + 3 * 1) as isize) as i32
                            + *fh.offset(7) as i32 * *src.offset((x + 4 * 1) as isize) as i32
                            + (1 << 6 - intermediate_bits >> 1)
                            >> 6 - intermediate_bits) as i16;
                    x += 1;
                }
                mid_ptr = mid_ptr.offset(128);
                src = src.offset(src_stride as isize);
                tmp_h -= 1;
                if !(tmp_h != 0) {
                    break;
                }
            }
            mid_ptr = mid.as_mut_ptr().offset((128 * 3) as isize);
            loop {
                let mut x_0: i32 = 0;
                while x_0 < w {
                    *dst.offset(x_0 as isize) = iclip(
                        *fv.offset(0) as i32 * *mid_ptr.offset((x_0 + -3 * 128) as isize) as i32
                            + *fv.offset(1) as i32
                                * *mid_ptr.offset((x_0 + -2 * 128) as isize) as i32
                            + *fv.offset(2) as i32
                                * *mid_ptr.offset((x_0 + -1 * 128) as isize) as i32
                            + *fv.offset(3) as i32
                                * *mid_ptr.offset((x_0 + 0 * 128) as isize) as i32
                            + *fv.offset(4) as i32
                                * *mid_ptr.offset((x_0 + 1 * 128) as isize) as i32
                            + *fv.offset(5) as i32
                                * *mid_ptr.offset((x_0 + 2 * 128) as isize) as i32
                            + *fv.offset(6) as i32
                                * *mid_ptr.offset((x_0 + 3 * 128) as isize) as i32
                            + *fv.offset(7) as i32
                                * *mid_ptr.offset((x_0 + 4 * 128) as isize) as i32
                            + (1 << 6 + intermediate_bits >> 1)
                            >> 6 + intermediate_bits,
                        0,
                        bitdepth_max,
                    ) as pixel;
                    x_0 += 1;
                }
                mid_ptr = mid_ptr.offset(128);
                dst = dst.offset(dst_stride as isize);
                h -= 1;
                if !(h != 0) {
                    break;
                }
            }
        } else {
            loop {
                let mut x_1: i32 = 0;
                while x_1 < w {
                    *dst.offset(x_1 as isize) = iclip(
                        *fh.offset(0) as i32 * *src.offset((x_1 + -3 * 1) as isize) as i32
                            + *fh.offset(1) as i32 * *src.offset((x_1 + -2 * 1) as isize) as i32
                            + *fh.offset(2) as i32 * *src.offset((x_1 + -1 * 1) as isize) as i32
                            + *fh.offset(3) as i32 * *src.offset((x_1 + 0 * 1) as isize) as i32
                            + *fh.offset(4) as i32 * *src.offset((x_1 + 1 * 1) as isize) as i32
                            + *fh.offset(5) as i32 * *src.offset((x_1 + 2 * 1) as isize) as i32
                            + *fh.offset(6) as i32 * *src.offset((x_1 + 3 * 1) as isize) as i32
                            + *fh.offset(7) as i32 * *src.offset((x_1 + 4 * 1) as isize) as i32
                            + intermediate_rnd
                            >> 6,
                        0,
                        bitdepth_max,
                    ) as pixel;
                    x_1 += 1;
                }
                dst = dst.offset(dst_stride as isize);
                src = src.offset(src_stride as isize);
                h -= 1;
                if !(h != 0) {
                    break;
                }
            }
        }
    } else if !fv.is_null() {
        loop {
            let mut x_2: i32 = 0;
            while x_2 < w {
                *dst.offset(x_2 as isize) = iclip(
                    *fv.offset(0) as i32
                        * *src.offset((x_2 as isize + -3 as isize * src_stride) as isize) as i32
                        + *fv.offset(1) as i32
                            * *src.offset((x_2 as isize + -2 as isize * src_stride) as isize)
                                as i32
                        + *fv.offset(2) as i32
                            * *src.offset((x_2 as isize + -1 as isize * src_stride) as isize)
                                as i32
                        + *fv.offset(3) as i32
                            * *src.offset((x_2 as isize + 0 as isize * src_stride) as isize) as i32
                        + *fv.offset(4) as i32
                            * *src.offset((x_2 as isize + 1 as isize * src_stride) as isize) as i32
                        + *fv.offset(5) as i32
                            * *src.offset((x_2 as isize + 2 as isize * src_stride) as isize) as i32
                        + *fv.offset(6) as i32
                            * *src.offset((x_2 as isize + 3 as isize * src_stride) as isize) as i32
                        + *fv.offset(7) as i32
                            * *src.offset((x_2 as isize + 4 as isize * src_stride) as isize) as i32
                        + (1 << 6 >> 1)
                        >> 6,
                    0,
                    bitdepth_max,
                ) as pixel;
                x_2 += 1;
            }
            dst = dst.offset(dst_stride as isize);
            src = src.offset(src_stride as isize);
            h -= 1;
            if !(h != 0) {
                break;
            }
        }
    } else {
        put_c(dst, dst_stride, src, src_stride, w, h);
    };
}
#[inline(never)]
unsafe extern "C" fn put_8tap_scaled_c(
    mut dst: *mut pixel,
    dst_stride: isize,
    mut src: *const pixel,
    mut src_stride: isize,
    w: i32,
    mut h: i32,
    mx: i32,
    mut my: i32,
    dx: i32,
    dy: i32,
    filter_type: i32,
    bitdepth_max: i32,
) {
    let intermediate_bits: i32 = 14 - (32 - clz(bitdepth_max as u32) as i32);
    let intermediate_rnd: i32 = 1 << intermediate_bits >> 1;
    let mut mid: [i16; 1024] = [0; 1024];
    let mut mid_ptrs: [*mut i16; 8] = [0 as *mut i16; 8];
    let mut in_y: i32 = -8;
    src_stride = PXSTRIDE(src_stride);
    let mut i: i32 = 0;
    while i < 8 {
        mid_ptrs[i as usize] = &raw mut *mid.as_mut_ptr().offset((128 * i) as isize) as *mut i16;
        i += 1;
    }
    src = src.offset(-((src_stride * 3 as isize) as isize));
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        let mut src_y: i32 = my >> 10;
        let fv: *const i8 = if (my & 0x3ff) >> 6 == 0 {
            0 as *const i8
        } else if h > 4 {
            (dav1d_mc_subpel_filters.0[(filter_type >> 2) as usize]
                [(((my & 0x3ff) >> 6) - 1) as usize])
                .as_ptr()
        } else {
            (dav1d_mc_subpel_filters.0[(3 + (filter_type >> 2 & 1)) as usize]
                [(((my & 0x3ff) >> 6) - 1) as usize])
                .as_ptr()
        };
        while in_y < src_y {
            let mut imx: i32 = mx;
            let mut ioff: i32 = 0;
            let mut mid_ptr: *mut i16 = mid_ptrs[0];
            let mut i_0: i32 = 0;
            while i_0 < 7 {
                mid_ptrs[i_0 as usize] = mid_ptrs[(i_0 + 1) as usize];
                i_0 += 1;
            }
            mid_ptrs[7] = mid_ptr;
            x = 0;
            while x < w {
                let fh: *const i8 = if imx >> 6 == 0 {
                    0 as *const i8
                } else if w > 4 {
                    (dav1d_mc_subpel_filters.0[(filter_type & 3) as usize]
                        [((imx >> 6) - 1) as usize])
                        .as_ptr()
                } else {
                    (dav1d_mc_subpel_filters.0[(3 + (filter_type & 1)) as usize]
                        [((imx >> 6) - 1) as usize])
                        .as_ptr()
                };
                *mid_ptr.offset(x as isize) = (if !fh.is_null() {
                    *fh.offset(0) as i32 * *src.offset((ioff + -3 * 1) as isize) as i32
                        + *fh.offset(1) as i32 * *src.offset((ioff + -2 * 1) as isize) as i32
                        + *fh.offset(2) as i32 * *src.offset((ioff + -1 * 1) as isize) as i32
                        + *fh.offset(3) as i32 * *src.offset((ioff + 0 * 1) as isize) as i32
                        + *fh.offset(4) as i32 * *src.offset((ioff + 1 * 1) as isize) as i32
                        + *fh.offset(5) as i32 * *src.offset((ioff + 2 * 1) as isize) as i32
                        + *fh.offset(6) as i32 * *src.offset((ioff + 3 * 1) as isize) as i32
                        + *fh.offset(7) as i32 * *src.offset((ioff + 4 * 1) as isize) as i32
                        + (1 << 6 - intermediate_bits >> 1)
                        >> 6 - intermediate_bits
                } else {
                    (*src.offset(ioff as isize) as i32) << intermediate_bits
                }) as i16;
                imx += dx;
                ioff += imx >> 10;
                imx &= 0x3ff;
                x += 1;
            }
            src = src.offset(src_stride as isize);
            in_y += 1;
        }
        x = 0;
        while x < w {
            *dst.offset(x as isize) = (if !fv.is_null() {
                iclip(
                    *fv.offset(0) as i32 * *(mid_ptrs[0]).offset(x as isize) as i32
                        + *fv.offset(1) as i32 * *(mid_ptrs[1]).offset(x as isize) as i32
                        + *fv.offset(2) as i32 * *(mid_ptrs[2]).offset(x as isize) as i32
                        + *fv.offset(3) as i32 * *(mid_ptrs[3]).offset(x as isize) as i32
                        + *fv.offset(4) as i32 * *(mid_ptrs[4]).offset(x as isize) as i32
                        + *fv.offset(5) as i32 * *(mid_ptrs[5]).offset(x as isize) as i32
                        + *fv.offset(6) as i32 * *(mid_ptrs[6]).offset(x as isize) as i32
                        + *fv.offset(7) as i32 * *(mid_ptrs[7]).offset(x as isize) as i32
                        + (1 << 6 + intermediate_bits >> 1)
                        >> 6 + intermediate_bits,
                    0,
                    bitdepth_max,
                )
            } else {
                iclip(
                    *(mid_ptrs[3]).offset(x as isize) as i32 + intermediate_rnd
                        >> intermediate_bits,
                    0,
                    bitdepth_max,
                )
            }) as pixel;
            x += 1;
        }
        my += dy;
        dst = dst.offset(PXSTRIDE(dst_stride) as isize);
        y += 1;
    }
}
#[inline(never)]
unsafe extern "C" fn prep_8tap_c(
    mut tmp: *mut i16,
    mut src: *const pixel,
    mut src_stride: isize,
    w: i32,
    mut h: i32,
    mx: i32,
    my: i32,
    filter_type: i32,
    bitdepth_max: i32,
) {
    let intermediate_bits: i32 = 14 - (32 - clz(bitdepth_max as u32) as i32);
    let fh: *const i8 = if mx == 0 {
        0 as *const i8
    } else if w > 4 {
        (dav1d_mc_subpel_filters.0[(filter_type & 3) as usize][(mx - 1) as usize]).as_ptr()
    } else {
        (dav1d_mc_subpel_filters.0[(3 + (filter_type & 1)) as usize][(mx - 1) as usize]).as_ptr()
    };
    let fv: *const i8 = if my == 0 {
        0 as *const i8
    } else if h > 4 {
        (dav1d_mc_subpel_filters.0[(filter_type >> 2) as usize][(my - 1) as usize]).as_ptr()
    } else {
        (dav1d_mc_subpel_filters.0[(3 + (filter_type >> 2 & 1)) as usize][(my - 1) as usize])
            .as_ptr()
    };
    src_stride = PXSTRIDE(src_stride);
    if !fh.is_null() {
        if !fv.is_null() {
            let mut tmp_h: i32 = h + 7;
            let mut mid: [i16; 17280] = [0; 17280];
            let mut mid_ptr: *mut i16 = mid.as_mut_ptr();
            src = src.offset(-((src_stride * 3 as isize) as isize));
            loop {
                let mut x: i32 = 0;
                while x < w {
                    *mid_ptr.offset(x as isize) =
                        (*fh.offset(0) as i32 * *src.offset((x + -3 * 1) as isize) as i32
                            + *fh.offset(1) as i32 * *src.offset((x + -2 * 1) as isize) as i32
                            + *fh.offset(2) as i32 * *src.offset((x + -1 * 1) as isize) as i32
                            + *fh.offset(3) as i32 * *src.offset((x + 0 * 1) as isize) as i32
                            + *fh.offset(4) as i32 * *src.offset((x + 1 * 1) as isize) as i32
                            + *fh.offset(5) as i32 * *src.offset((x + 2 * 1) as isize) as i32
                            + *fh.offset(6) as i32 * *src.offset((x + 3 * 1) as isize) as i32
                            + *fh.offset(7) as i32 * *src.offset((x + 4 * 1) as isize) as i32
                            + (1 << 6 - intermediate_bits >> 1)
                            >> 6 - intermediate_bits) as i16;
                    x += 1;
                }
                mid_ptr = mid_ptr.offset(128);
                src = src.offset(src_stride as isize);
                tmp_h -= 1;
                if !(tmp_h != 0) {
                    break;
                }
            }
            mid_ptr = mid.as_mut_ptr().offset((128 * 3) as isize);
            loop {
                let mut x_0: i32 = 0;
                while x_0 < w {
                    let mut t: i32 = (*fv.offset(0) as i32
                        * *mid_ptr.offset((x_0 + -3 * 128) as isize) as i32
                        + *fv.offset(1) as i32 * *mid_ptr.offset((x_0 + -2 * 128) as isize) as i32
                        + *fv.offset(2) as i32 * *mid_ptr.offset((x_0 + -1 * 128) as isize) as i32
                        + *fv.offset(3) as i32 * *mid_ptr.offset((x_0 + 0 * 128) as isize) as i32
                        + *fv.offset(4) as i32 * *mid_ptr.offset((x_0 + 1 * 128) as isize) as i32
                        + *fv.offset(5) as i32 * *mid_ptr.offset((x_0 + 2 * 128) as isize) as i32
                        + *fv.offset(6) as i32 * *mid_ptr.offset((x_0 + 3 * 128) as isize) as i32
                        + *fv.offset(7) as i32 * *mid_ptr.offset((x_0 + 4 * 128) as isize) as i32
                        + (1 << 6 >> 1)
                        >> 6)
                        - PREP_BIAS;
                    if !(t >= -32768 && t <= 32767) as i32 as core::ffi::c_long != 0 {
                        crate::platform::assertion(
                            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(
                                *b"prep_8tap_c\0",
                            ))
                            .as_ptr(),
                            b"mc_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                            275,
                            b"t >= INT16_MIN && t <= INT16_MAX\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    } else {
                    };
                    *tmp.offset(x_0 as isize) = t as i16;
                    x_0 += 1;
                }
                mid_ptr = mid_ptr.offset(128);
                tmp = tmp.offset(w as isize);
                h -= 1;
                if !(h != 0) {
                    break;
                }
            }
        } else {
            loop {
                let mut x_1: i32 = 0;
                while x_1 < w {
                    *tmp.offset(x_1 as isize) = ((*fh.offset(0) as i32
                        * *src.offset((x_1 + -3 * 1) as isize) as i32
                        + *fh.offset(1) as i32 * *src.offset((x_1 + -2 * 1) as isize) as i32
                        + *fh.offset(2) as i32 * *src.offset((x_1 + -1 * 1) as isize) as i32
                        + *fh.offset(3) as i32 * *src.offset((x_1 + 0 * 1) as isize) as i32
                        + *fh.offset(4) as i32 * *src.offset((x_1 + 1 * 1) as isize) as i32
                        + *fh.offset(5) as i32 * *src.offset((x_1 + 2 * 1) as isize) as i32
                        + *fh.offset(6) as i32 * *src.offset((x_1 + 3 * 1) as isize) as i32
                        + *fh.offset(7) as i32 * *src.offset((x_1 + 4 * 1) as isize) as i32
                        + (1 << 6 - intermediate_bits >> 1)
                        >> 6 - intermediate_bits)
                        - PREP_BIAS) as i16;
                    x_1 += 1;
                }
                tmp = tmp.offset(w as isize);
                src = src.offset(src_stride as isize);
                h -= 1;
                if !(h != 0) {
                    break;
                }
            }
        }
    } else if !fv.is_null() {
        loop {
            let mut x_2: i32 = 0;
            while x_2 < w {
                *tmp.offset(x_2 as isize) = ((*fv.offset(0) as i32
                    * *src.offset((x_2 as isize + -3 as isize * src_stride) as isize) as i32
                    + *fv.offset(1) as i32
                        * *src.offset((x_2 as isize + -2 as isize * src_stride) as isize) as i32
                    + *fv.offset(2) as i32
                        * *src.offset((x_2 as isize + -1 as isize * src_stride) as isize) as i32
                    + *fv.offset(3) as i32
                        * *src.offset((x_2 as isize + 0 as isize * src_stride) as isize) as i32
                    + *fv.offset(4) as i32
                        * *src.offset((x_2 as isize + 1 as isize * src_stride) as isize) as i32
                    + *fv.offset(5) as i32
                        * *src.offset((x_2 as isize + 2 as isize * src_stride) as isize) as i32
                    + *fv.offset(6) as i32
                        * *src.offset((x_2 as isize + 3 as isize * src_stride) as isize) as i32
                    + *fv.offset(7) as i32
                        * *src.offset((x_2 as isize + 4 as isize * src_stride) as isize) as i32
                    + (1 << 6 - intermediate_bits >> 1)
                    >> 6 - intermediate_bits)
                    - PREP_BIAS) as i16;
                x_2 += 1;
            }
            tmp = tmp.offset(w as isize);
            src = src.offset(src_stride as isize);
            h -= 1;
            if !(h != 0) {
                break;
            }
        }
    } else {
        prep_c(tmp, src, src_stride, w, h, bitdepth_max);
    };
}
#[inline(never)]
unsafe extern "C" fn prep_8tap_scaled_c(
    mut tmp: *mut i16,
    mut src: *const pixel,
    mut src_stride: isize,
    w: i32,
    mut h: i32,
    mx: i32,
    mut my: i32,
    dx: i32,
    dy: i32,
    filter_type: i32,
    bitdepth_max: i32,
) {
    let intermediate_bits: i32 = 14 - (32 - clz(bitdepth_max as u32) as i32);
    let mut mid: [i16; 1024] = [0; 1024];
    let mut mid_ptrs: [*mut i16; 8] = [0 as *mut i16; 8];
    let mut in_y: i32 = -8;
    src_stride = PXSTRIDE(src_stride);
    let mut i: i32 = 0;
    while i < 8 {
        mid_ptrs[i as usize] = &raw mut *mid.as_mut_ptr().offset((128 * i) as isize) as *mut i16;
        i += 1;
    }
    src = src.offset(-((src_stride * 3 as isize) as isize));
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        let mut src_y: i32 = my >> 10;
        let fv: *const i8 = if (my & 0x3ff) >> 6 == 0 {
            0 as *const i8
        } else if h > 4 {
            (dav1d_mc_subpel_filters.0[(filter_type >> 2) as usize]
                [(((my & 0x3ff) >> 6) - 1) as usize])
                .as_ptr()
        } else {
            (dav1d_mc_subpel_filters.0[(3 + (filter_type >> 2 & 1)) as usize]
                [(((my & 0x3ff) >> 6) - 1) as usize])
                .as_ptr()
        };
        while in_y < src_y {
            let mut imx: i32 = mx;
            let mut ioff: i32 = 0;
            let mut mid_ptr: *mut i16 = mid_ptrs[0];
            let mut i_0: i32 = 0;
            while i_0 < 7 {
                mid_ptrs[i_0 as usize] = mid_ptrs[(i_0 + 1) as usize];
                i_0 += 1;
            }
            mid_ptrs[7] = mid_ptr;
            x = 0;
            while x < w {
                let fh: *const i8 = if imx >> 6 == 0 {
                    0 as *const i8
                } else if w > 4 {
                    (dav1d_mc_subpel_filters.0[(filter_type & 3) as usize]
                        [((imx >> 6) - 1) as usize])
                        .as_ptr()
                } else {
                    (dav1d_mc_subpel_filters.0[(3 + (filter_type & 1)) as usize]
                        [((imx >> 6) - 1) as usize])
                        .as_ptr()
                };
                *mid_ptr.offset(x as isize) = (if !fh.is_null() {
                    *fh.offset(0) as i32 * *src.offset((ioff + -3 * 1) as isize) as i32
                        + *fh.offset(1) as i32 * *src.offset((ioff + -2 * 1) as isize) as i32
                        + *fh.offset(2) as i32 * *src.offset((ioff + -1 * 1) as isize) as i32
                        + *fh.offset(3) as i32 * *src.offset((ioff + 0 * 1) as isize) as i32
                        + *fh.offset(4) as i32 * *src.offset((ioff + 1 * 1) as isize) as i32
                        + *fh.offset(5) as i32 * *src.offset((ioff + 2 * 1) as isize) as i32
                        + *fh.offset(6) as i32 * *src.offset((ioff + 3 * 1) as isize) as i32
                        + *fh.offset(7) as i32 * *src.offset((ioff + 4 * 1) as isize) as i32
                        + (1 << 6 - intermediate_bits >> 1)
                        >> 6 - intermediate_bits
                } else {
                    (*src.offset(ioff as isize) as i32) << intermediate_bits
                }) as i16;
                imx += dx;
                ioff += imx >> 10;
                imx &= 0x3ff;
                x += 1;
            }
            src = src.offset(src_stride as isize);
            in_y += 1;
        }
        x = 0;
        while x < w {
            *tmp.offset(x as isize) = ((if !fv.is_null() {
                *fv.offset(0) as i32 * *(mid_ptrs[0]).offset(x as isize) as i32
                    + *fv.offset(1) as i32 * *(mid_ptrs[1]).offset(x as isize) as i32
                    + *fv.offset(2) as i32 * *(mid_ptrs[2]).offset(x as isize) as i32
                    + *fv.offset(3) as i32 * *(mid_ptrs[3]).offset(x as isize) as i32
                    + *fv.offset(4) as i32 * *(mid_ptrs[4]).offset(x as isize) as i32
                    + *fv.offset(5) as i32 * *(mid_ptrs[5]).offset(x as isize) as i32
                    + *fv.offset(6) as i32 * *(mid_ptrs[6]).offset(x as isize) as i32
                    + *fv.offset(7) as i32 * *(mid_ptrs[7]).offset(x as isize) as i32
                    + (1 << 6 >> 1)
                    >> 6
            } else {
                *(mid_ptrs[3]).offset(x as isize) as i32
            }) - PREP_BIAS) as i16;
            x += 1;
        }
        my += dy;
        tmp = tmp.offset(w as isize);
        y += 1;
    }
}
unsafe extern "C" fn prep_8tap_regular_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    prep_8tap_c(
        tmp,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        DAV1D_FILTER_8TAP_REGULAR as i32 | (DAV1D_FILTER_8TAP_REGULAR as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn put_8tap_regular_scaled_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    put_8tap_scaled_c(
        dst,
        dst_stride,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        dx,
        dy,
        DAV1D_FILTER_8TAP_REGULAR as i32 | (DAV1D_FILTER_8TAP_REGULAR as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn put_8tap_regular_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    put_8tap_c(
        dst,
        dst_stride,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        DAV1D_FILTER_8TAP_REGULAR as i32 | (DAV1D_FILTER_8TAP_REGULAR as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn prep_8tap_regular_scaled_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    prep_8tap_scaled_c(
        tmp,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        dx,
        dy,
        DAV1D_FILTER_8TAP_REGULAR as i32 | (DAV1D_FILTER_8TAP_REGULAR as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn put_8tap_regular_sharp_scaled_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    put_8tap_scaled_c(
        dst,
        dst_stride,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        dx,
        dy,
        DAV1D_FILTER_8TAP_REGULAR as i32 | (DAV1D_FILTER_8TAP_SHARP as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn put_8tap_regular_sharp_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    put_8tap_c(
        dst,
        dst_stride,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        DAV1D_FILTER_8TAP_REGULAR as i32 | (DAV1D_FILTER_8TAP_SHARP as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn prep_8tap_regular_sharp_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    prep_8tap_c(
        tmp,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        DAV1D_FILTER_8TAP_REGULAR as i32 | (DAV1D_FILTER_8TAP_SHARP as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn prep_8tap_regular_sharp_scaled_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    prep_8tap_scaled_c(
        tmp,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        dx,
        dy,
        DAV1D_FILTER_8TAP_REGULAR as i32 | (DAV1D_FILTER_8TAP_SHARP as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn put_8tap_regular_smooth_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    put_8tap_c(
        dst,
        dst_stride,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        DAV1D_FILTER_8TAP_REGULAR as i32 | (DAV1D_FILTER_8TAP_SMOOTH as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn prep_8tap_regular_smooth_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    prep_8tap_c(
        tmp,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        DAV1D_FILTER_8TAP_REGULAR as i32 | (DAV1D_FILTER_8TAP_SMOOTH as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn put_8tap_regular_smooth_scaled_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    put_8tap_scaled_c(
        dst,
        dst_stride,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        dx,
        dy,
        DAV1D_FILTER_8TAP_REGULAR as i32 | (DAV1D_FILTER_8TAP_SMOOTH as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn prep_8tap_regular_smooth_scaled_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    prep_8tap_scaled_c(
        tmp,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        dx,
        dy,
        DAV1D_FILTER_8TAP_REGULAR as i32 | (DAV1D_FILTER_8TAP_SMOOTH as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn prep_8tap_smooth_scaled_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    prep_8tap_scaled_c(
        tmp,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        dx,
        dy,
        DAV1D_FILTER_8TAP_SMOOTH as i32 | (DAV1D_FILTER_8TAP_SMOOTH as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn prep_8tap_smooth_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    prep_8tap_c(
        tmp,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        DAV1D_FILTER_8TAP_SMOOTH as i32 | (DAV1D_FILTER_8TAP_SMOOTH as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn put_8tap_smooth_scaled_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    put_8tap_scaled_c(
        dst,
        dst_stride,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        dx,
        dy,
        DAV1D_FILTER_8TAP_SMOOTH as i32 | (DAV1D_FILTER_8TAP_SMOOTH as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn put_8tap_smooth_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    put_8tap_c(
        dst,
        dst_stride,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        DAV1D_FILTER_8TAP_SMOOTH as i32 | (DAV1D_FILTER_8TAP_SMOOTH as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn put_8tap_smooth_regular_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    put_8tap_c(
        dst,
        dst_stride,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        DAV1D_FILTER_8TAP_SMOOTH as i32 | (DAV1D_FILTER_8TAP_REGULAR as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn prep_8tap_smooth_regular_scaled_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    prep_8tap_scaled_c(
        tmp,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        dx,
        dy,
        DAV1D_FILTER_8TAP_SMOOTH as i32 | (DAV1D_FILTER_8TAP_REGULAR as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn prep_8tap_smooth_regular_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    prep_8tap_c(
        tmp,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        DAV1D_FILTER_8TAP_SMOOTH as i32 | (DAV1D_FILTER_8TAP_REGULAR as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn put_8tap_smooth_regular_scaled_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    put_8tap_scaled_c(
        dst,
        dst_stride,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        dx,
        dy,
        DAV1D_FILTER_8TAP_SMOOTH as i32 | (DAV1D_FILTER_8TAP_REGULAR as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn put_8tap_smooth_sharp_scaled_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    put_8tap_scaled_c(
        dst,
        dst_stride,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        dx,
        dy,
        DAV1D_FILTER_8TAP_SMOOTH as i32 | (DAV1D_FILTER_8TAP_SHARP as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn put_8tap_smooth_sharp_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    put_8tap_c(
        dst,
        dst_stride,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        DAV1D_FILTER_8TAP_SMOOTH as i32 | (DAV1D_FILTER_8TAP_SHARP as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn prep_8tap_smooth_sharp_scaled_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    prep_8tap_scaled_c(
        tmp,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        dx,
        dy,
        DAV1D_FILTER_8TAP_SMOOTH as i32 | (DAV1D_FILTER_8TAP_SHARP as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn prep_8tap_smooth_sharp_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    prep_8tap_c(
        tmp,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        DAV1D_FILTER_8TAP_SMOOTH as i32 | (DAV1D_FILTER_8TAP_SHARP as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn prep_8tap_sharp_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    prep_8tap_c(
        tmp,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        DAV1D_FILTER_8TAP_SHARP as i32 | (DAV1D_FILTER_8TAP_SHARP as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn put_8tap_sharp_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    put_8tap_c(
        dst,
        dst_stride,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        DAV1D_FILTER_8TAP_SHARP as i32 | (DAV1D_FILTER_8TAP_SHARP as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn prep_8tap_sharp_scaled_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    prep_8tap_scaled_c(
        tmp,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        dx,
        dy,
        DAV1D_FILTER_8TAP_SHARP as i32 | (DAV1D_FILTER_8TAP_SHARP as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn put_8tap_sharp_scaled_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    put_8tap_scaled_c(
        dst,
        dst_stride,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        dx,
        dy,
        DAV1D_FILTER_8TAP_SHARP as i32 | (DAV1D_FILTER_8TAP_SHARP as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn put_8tap_sharp_regular_scaled_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    put_8tap_scaled_c(
        dst,
        dst_stride,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        dx,
        dy,
        DAV1D_FILTER_8TAP_SHARP as i32 | (DAV1D_FILTER_8TAP_REGULAR as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn put_8tap_sharp_regular_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    put_8tap_c(
        dst,
        dst_stride,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        DAV1D_FILTER_8TAP_SHARP as i32 | (DAV1D_FILTER_8TAP_REGULAR as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn prep_8tap_sharp_regular_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    prep_8tap_c(
        tmp,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        DAV1D_FILTER_8TAP_SHARP as i32 | (DAV1D_FILTER_8TAP_REGULAR as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn prep_8tap_sharp_regular_scaled_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    prep_8tap_scaled_c(
        tmp,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        dx,
        dy,
        DAV1D_FILTER_8TAP_SHARP as i32 | (DAV1D_FILTER_8TAP_REGULAR as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn put_8tap_sharp_smooth_scaled_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    put_8tap_scaled_c(
        dst,
        dst_stride,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        dx,
        dy,
        DAV1D_FILTER_8TAP_SHARP as i32 | (DAV1D_FILTER_8TAP_SMOOTH as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn prep_8tap_sharp_smooth_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    prep_8tap_c(
        tmp,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        DAV1D_FILTER_8TAP_SHARP as i32 | (DAV1D_FILTER_8TAP_SMOOTH as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn prep_8tap_sharp_smooth_scaled_c(
    tmp: *mut i16,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    prep_8tap_scaled_c(
        tmp,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        dx,
        dy,
        DAV1D_FILTER_8TAP_SHARP as i32 | (DAV1D_FILTER_8TAP_SMOOTH as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn put_8tap_sharp_smooth_c(
    dst: *mut pixel,
    dst_stride: isize,
    src: *const pixel,
    src_stride: isize,
    w: i32,
    h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    put_8tap_c(
        dst,
        dst_stride,
        src,
        src_stride,
        w,
        h,
        mx,
        my,
        DAV1D_FILTER_8TAP_SHARP as i32 | (DAV1D_FILTER_8TAP_SMOOTH as i32) << 2,
        bitdepth_max,
    );
}
unsafe extern "C" fn put_bilin_c(
    mut dst: *mut pixel,
    mut dst_stride: isize,
    mut src: *const pixel,
    mut src_stride: isize,
    w: i32,
    mut h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    let intermediate_bits: i32 = 14 - (32 - clz(bitdepth_max as u32) as i32);
    let intermediate_rnd: i32 = 1 << intermediate_bits >> 1;
    dst_stride = PXSTRIDE(dst_stride);
    src_stride = PXSTRIDE(src_stride);
    if mx != 0 {
        if my != 0 {
            let mut mid: [i16; 16512] = [0; 16512];
            let mut mid_ptr: *mut i16 = mid.as_mut_ptr();
            let mut tmp_h: i32 = h + 1;
            loop {
                let mut x: i32 = 0;
                while x < w {
                    *mid_ptr.offset(x as isize) = (16 * *src.offset(x as isize) as i32
                        + mx * (*src.offset((x + 1) as isize) as i32
                            - *src.offset(x as isize) as i32)
                        + (1 << 4 - intermediate_bits >> 1)
                        >> 4 - intermediate_bits)
                        as i16;
                    x += 1;
                }
                mid_ptr = mid_ptr.offset(128);
                src = src.offset(src_stride as isize);
                tmp_h -= 1;
                if !(tmp_h != 0) {
                    break;
                }
            }
            mid_ptr = mid.as_mut_ptr();
            loop {
                let mut x_0: i32 = 0;
                while x_0 < w {
                    *dst.offset(x_0 as isize) = iclip(
                        16 * *mid_ptr.offset(x_0 as isize) as i32
                            + my * (*mid_ptr.offset((x_0 + 128) as isize) as i32
                                - *mid_ptr.offset(x_0 as isize) as i32)
                            + (1 << 4 + intermediate_bits >> 1)
                            >> 4 + intermediate_bits,
                        0,
                        bitdepth_max,
                    ) as pixel;
                    x_0 += 1;
                }
                mid_ptr = mid_ptr.offset(128);
                dst = dst.offset(dst_stride as isize);
                h -= 1;
                if !(h != 0) {
                    break;
                }
            }
        } else {
            loop {
                let mut x_1: i32 = 0;
                while x_1 < w {
                    let px: i32 = 16 * *src.offset(x_1 as isize) as i32
                        + mx * (*src.offset((x_1 + 1) as isize) as i32
                            - *src.offset(x_1 as isize) as i32)
                        + (1 << 4 - intermediate_bits >> 1)
                        >> 4 - intermediate_bits;
                    *dst.offset(x_1 as isize) =
                        iclip(px + intermediate_rnd >> intermediate_bits, 0, bitdepth_max) as pixel;
                    x_1 += 1;
                }
                dst = dst.offset(dst_stride as isize);
                src = src.offset(src_stride as isize);
                h -= 1;
                if !(h != 0) {
                    break;
                }
            }
        }
    } else if my != 0 {
        loop {
            let mut x_2: i32 = 0;
            while x_2 < w {
                *dst.offset(x_2 as isize) = iclip(
                    16 * *src.offset(x_2 as isize) as i32
                        + my * (*src.offset((x_2 as isize + src_stride) as isize) as i32
                            - *src.offset(x_2 as isize) as i32)
                        + (1 << 4 >> 1)
                        >> 4,
                    0,
                    bitdepth_max,
                ) as pixel;
                x_2 += 1;
            }
            dst = dst.offset(dst_stride as isize);
            src = src.offset(src_stride as isize);
            h -= 1;
            if !(h != 0) {
                break;
            }
        }
    } else {
        put_c(dst, dst_stride, src, src_stride, w, h);
    };
}
unsafe extern "C" fn put_bilin_scaled_c(
    mut dst: *mut pixel,
    mut dst_stride: isize,
    mut src: *const pixel,
    mut src_stride: isize,
    w: i32,
    mut h: i32,
    mx: i32,
    mut my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    let intermediate_bits: i32 = 14 - (32 - clz(bitdepth_max as u32) as i32);
    let mut mid: [i16; 256] = [0; 256];
    let mut in_y: i32 = -2;
    loop {
        let mut x: i32 = 0;
        let mut y: i32 = my >> 10;
        let mut mid1: *mut i16 =
            &raw mut *mid.as_mut_ptr().offset(((y & 1) * 128) as isize) as *mut i16;
        let mut mid2: *mut i16 =
            &raw mut *mid.as_mut_ptr().offset(((y + 1 & 1) * 128) as isize) as *mut i16;
        let mut dmy: i32 = my & 0x3ff;
        while in_y < y {
            let mut imx: i32 = mx;
            let mut ioff: i32 = 0;
            let mut mid_ptr: *mut i16 =
                &raw mut *mid.as_mut_ptr().offset(((in_y & 1) * 128) as isize) as *mut i16;
            x = 0;
            while x < w {
                *mid_ptr.offset(x as isize) = (16 * *src.offset(ioff as isize) as i32
                    + (imx >> 6)
                        * (*src.offset((ioff + 1) as isize) as i32
                            - *src.offset(ioff as isize) as i32)
                    + (1 << 4 - intermediate_bits >> 1)
                    >> 4 - intermediate_bits) as i16;
                imx += dx;
                ioff += imx >> 10;
                imx &= 0x3ff;
                x += 1;
            }
            src = src.offset(PXSTRIDE(src_stride) as isize);
            in_y += 1;
        }
        x = 0;
        while x < w {
            *dst.offset(x as isize) = iclip(
                16 * *mid1.offset(x as isize) as i32
                    + (dmy >> 6)
                        * (*mid2.offset(x as isize) as i32 - *mid1.offset(x as isize) as i32)
                    + (1 << 4 + intermediate_bits >> 1)
                    >> 4 + intermediate_bits,
                0,
                bitdepth_max,
            ) as pixel;
            x += 1;
        }
        my += dy;
        dst = dst.offset(PXSTRIDE(dst_stride) as isize);
        h -= 1;
        if !(h != 0) {
            break;
        }
    }
}
unsafe extern "C" fn prep_bilin_c(
    mut tmp: *mut i16,
    mut src: *const pixel,
    mut src_stride: isize,
    w: i32,
    mut h: i32,
    mx: i32,
    my: i32,
    bitdepth_max: i32,
) {
    let intermediate_bits: i32 = 14 - (32 - clz(bitdepth_max as u32) as i32);
    src_stride = PXSTRIDE(src_stride);
    if mx != 0 {
        if my != 0 {
            let mut mid: [i16; 16512] = [0; 16512];
            let mut mid_ptr: *mut i16 = mid.as_mut_ptr();
            let mut tmp_h: i32 = h + 1;
            loop {
                let mut x: i32 = 0;
                while x < w {
                    *mid_ptr.offset(x as isize) = (16 * *src.offset(x as isize) as i32
                        + mx * (*src.offset((x + 1) as isize) as i32
                            - *src.offset(x as isize) as i32)
                        + (1 << 4 - intermediate_bits >> 1)
                        >> 4 - intermediate_bits)
                        as i16;
                    x += 1;
                }
                mid_ptr = mid_ptr.offset(128);
                src = src.offset(src_stride as isize);
                tmp_h -= 1;
                if !(tmp_h != 0) {
                    break;
                }
            }
            mid_ptr = mid.as_mut_ptr();
            loop {
                let mut x_0: i32 = 0;
                while x_0 < w {
                    *tmp.offset(x_0 as isize) = ((16 * *mid_ptr.offset(x_0 as isize) as i32
                        + my * (*mid_ptr.offset((x_0 + 128) as isize) as i32
                            - *mid_ptr.offset(x_0 as isize) as i32)
                        + (1 << 4 >> 1)
                        >> 4)
                        - PREP_BIAS) as i16;
                    x_0 += 1;
                }
                mid_ptr = mid_ptr.offset(128);
                tmp = tmp.offset(w as isize);
                h -= 1;
                if !(h != 0) {
                    break;
                }
            }
        } else {
            loop {
                let mut x_1: i32 = 0;
                while x_1 < w {
                    *tmp.offset(x_1 as isize) = ((16 * *src.offset(x_1 as isize) as i32
                        + mx * (*src.offset((x_1 + 1) as isize) as i32
                            - *src.offset(x_1 as isize) as i32)
                        + (1 << 4 - intermediate_bits >> 1)
                        >> 4 - intermediate_bits)
                        - PREP_BIAS) as i16;
                    x_1 += 1;
                }
                tmp = tmp.offset(w as isize);
                src = src.offset(src_stride as isize);
                h -= 1;
                if !(h != 0) {
                    break;
                }
            }
        }
    } else if my != 0 {
        loop {
            let mut x_2: i32 = 0;
            while x_2 < w {
                *tmp.offset(x_2 as isize) = ((16 * *src.offset(x_2 as isize) as i32
                    + my * (*src.offset((x_2 as isize + src_stride) as isize) as i32
                        - *src.offset(x_2 as isize) as i32)
                    + (1 << 4 - intermediate_bits >> 1)
                    >> 4 - intermediate_bits)
                    - PREP_BIAS) as i16;
                x_2 += 1;
            }
            tmp = tmp.offset(w as isize);
            src = src.offset(src_stride as isize);
            h -= 1;
            if !(h != 0) {
                break;
            }
        }
    } else {
        prep_c(tmp, src, src_stride, w, h, bitdepth_max);
    };
}
unsafe extern "C" fn prep_bilin_scaled_c(
    mut tmp: *mut i16,
    mut src: *const pixel,
    mut src_stride: isize,
    w: i32,
    mut h: i32,
    mx: i32,
    mut my: i32,
    dx: i32,
    dy: i32,
    bitdepth_max: i32,
) {
    let intermediate_bits: i32 = 14 - (32 - clz(bitdepth_max as u32) as i32);
    let mut mid: [i16; 256] = [0; 256];
    let mut in_y: i32 = -2;
    loop {
        let mut x: i32 = 0;
        let mut y: i32 = my >> 10;
        let mut mid1: *mut i16 =
            &raw mut *mid.as_mut_ptr().offset(((y & 1) * 128) as isize) as *mut i16;
        let mut mid2: *mut i16 =
            &raw mut *mid.as_mut_ptr().offset(((y + 1 & 1) * 128) as isize) as *mut i16;
        let mut dmy: i32 = my & 0x3ff;
        while in_y < y {
            let mut imx: i32 = mx;
            let mut ioff: i32 = 0;
            let mut mid_ptr: *mut i16 =
                &raw mut *mid.as_mut_ptr().offset(((in_y & 1) * 128) as isize) as *mut i16;
            x = 0;
            while x < w {
                *mid_ptr.offset(x as isize) = (16 * *src.offset(ioff as isize) as i32
                    + (imx >> 6)
                        * (*src.offset((ioff + 1) as isize) as i32
                            - *src.offset(ioff as isize) as i32)
                    + (1 << 4 - intermediate_bits >> 1)
                    >> 4 - intermediate_bits) as i16;
                imx += dx;
                ioff += imx >> 10;
                imx &= 0x3ff;
                x += 1;
            }
            src = src.offset(PXSTRIDE(src_stride) as isize);
            in_y += 1;
        }
        x = 0;
        while x < w {
            *tmp.offset(x as isize) = ((16 * *mid1.offset(x as isize) as i32
                + (dmy >> 6) * (*mid2.offset(x as isize) as i32 - *mid1.offset(x as isize) as i32)
                + (1 << 4 >> 1)
                >> 4)
                - PREP_BIAS) as i16;
            x += 1;
        }
        my += dy;
        tmp = tmp.offset(w as isize);
        h -= 1;
        if !(h != 0) {
            break;
        }
    }
}
unsafe extern "C" fn avg_c(
    mut dst: *mut pixel,
    dst_stride: isize,
    mut tmp1: *const i16,
    mut tmp2: *const i16,
    w: i32,
    mut h: i32,
    bitdepth_max: i32,
) {
    let intermediate_bits: i32 = 14 - (32 - clz(bitdepth_max as u32) as i32);
    let sh: i32 = intermediate_bits + 1;
    let rnd: i32 = (1 << intermediate_bits) + PREP_BIAS * 2;
    loop {
        let mut x: i32 = 0;
        while x < w {
            *dst.offset(x as isize) = iclip(
                *tmp1.offset(x as isize) as i32 + *tmp2.offset(x as isize) as i32 + rnd >> sh,
                0,
                bitdepth_max,
            ) as pixel;
            x += 1;
        }
        tmp1 = tmp1.offset(w as isize);
        tmp2 = tmp2.offset(w as isize);
        dst = dst.offset(PXSTRIDE(dst_stride) as isize);
        h -= 1;
        if !(h != 0) {
            break;
        }
    }
}
unsafe extern "C" fn w_avg_c(
    mut dst: *mut pixel,
    dst_stride: isize,
    mut tmp1: *const i16,
    mut tmp2: *const i16,
    w: i32,
    mut h: i32,
    weight: i32,
    bitdepth_max: i32,
) {
    let intermediate_bits: i32 = 14 - (32 - clz(bitdepth_max as u32) as i32);
    let sh: i32 = intermediate_bits + 4;
    let rnd: i32 = (8 << intermediate_bits) + PREP_BIAS * 16;
    loop {
        let mut x: i32 = 0;
        while x < w {
            *dst.offset(x as isize) = iclip(
                *tmp1.offset(x as isize) as i32 * weight
                    + *tmp2.offset(x as isize) as i32 * (16 - weight)
                    + rnd
                    >> sh,
                0,
                bitdepth_max,
            ) as pixel;
            x += 1;
        }
        tmp1 = tmp1.offset(w as isize);
        tmp2 = tmp2.offset(w as isize);
        dst = dst.offset(PXSTRIDE(dst_stride) as isize);
        h -= 1;
        if !(h != 0) {
            break;
        }
    }
}
unsafe extern "C" fn mask_c(
    mut dst: *mut pixel,
    dst_stride: isize,
    mut tmp1: *const i16,
    mut tmp2: *const i16,
    w: i32,
    mut h: i32,
    mut mask: *const u8,
    bitdepth_max: i32,
) {
    let intermediate_bits: i32 = 14 - (32 - clz(bitdepth_max as u32) as i32);
    let sh: i32 = intermediate_bits + 6;
    let rnd: i32 = (32 << intermediate_bits) + PREP_BIAS * 64;
    loop {
        let mut x: i32 = 0;
        while x < w {
            *dst.offset(x as isize) = iclip(
                *tmp1.offset(x as isize) as i32 * *mask.offset(x as isize) as i32
                    + *tmp2.offset(x as isize) as i32 * (64 - *mask.offset(x as isize) as i32)
                    + rnd
                    >> sh,
                0,
                bitdepth_max,
            ) as pixel;
            x += 1;
        }
        tmp1 = tmp1.offset(w as isize);
        tmp2 = tmp2.offset(w as isize);
        mask = mask.offset(w as isize);
        dst = dst.offset(PXSTRIDE(dst_stride) as isize);
        h -= 1;
        if !(h != 0) {
            break;
        }
    }
}
unsafe extern "C" fn blend_c(
    mut dst: *mut pixel,
    dst_stride: isize,
    mut tmp: *const pixel,
    w: i32,
    mut h: i32,
    mut mask: *const u8,
) {
    loop {
        let mut x: i32 = 0;
        while x < w {
            *dst.offset(x as isize) = (*dst.offset(x as isize) as i32
                * (64 - *mask.offset(x as isize) as i32)
                + *tmp.offset(x as isize) as i32 * *mask.offset(x as isize) as i32
                + 32
                >> 6) as pixel;
            x += 1;
        }
        dst = dst.offset(PXSTRIDE(dst_stride) as isize);
        tmp = tmp.offset(w as isize);
        mask = mask.offset(w as isize);
        h -= 1;
        if !(h != 0) {
            break;
        }
    }
}
unsafe extern "C" fn blend_v_c(
    mut dst: *mut pixel,
    dst_stride: isize,
    mut tmp: *const pixel,
    w: i32,
    mut h: i32,
) {
    let mask: *const u8 = &*dav1d_obmc_masks.0.as_ptr().offset(w as isize) as *const u8;
    loop {
        let mut x: i32 = 0;
        while x < w * 3 >> 2 {
            *dst.offset(x as isize) = (*dst.offset(x as isize) as i32
                * (64 - *mask.offset(x as isize) as i32)
                + *tmp.offset(x as isize) as i32 * *mask.offset(x as isize) as i32
                + 32
                >> 6) as pixel;
            x += 1;
        }
        dst = dst.offset(PXSTRIDE(dst_stride) as isize);
        tmp = tmp.offset(w as isize);
        h -= 1;
        if !(h != 0) {
            break;
        }
    }
}
unsafe extern "C" fn blend_h_c(
    mut dst: *mut pixel,
    dst_stride: isize,
    mut tmp: *const pixel,
    w: i32,
    mut h: i32,
) {
    let mut mask: *const u8 = &*dav1d_obmc_masks.0.as_ptr().offset(h as isize) as *const u8;
    h = h * 3 >> 2;
    loop {
        let fresh0 = mask;
        mask = mask.offset(1);
        let m: i32 = *fresh0 as i32;
        let mut x: i32 = 0;
        while x < w {
            *dst.offset(x as isize) = (*dst.offset(x as isize) as i32 * (64 - m)
                + *tmp.offset(x as isize) as i32 * m
                + 32
                >> 6) as pixel;
            x += 1;
        }
        dst = dst.offset(PXSTRIDE(dst_stride) as isize);
        tmp = tmp.offset(w as isize);
        h -= 1;
        if !(h != 0) {
            break;
        }
    }
}
unsafe extern "C" fn w_mask_c(
    mut dst: *mut pixel,
    dst_stride: isize,
    mut tmp1: *const i16,
    mut tmp2: *const i16,
    w: i32,
    mut h: i32,
    mut mask: *mut u8,
    sign: i32,
    ss_hor: i32,
    ss_ver: i32,
    bitdepth_max: i32,
) {
    let intermediate_bits: i32 = 14 - (32 - clz(bitdepth_max as u32) as i32);
    let bitdepth: i32 = 32 - clz(bitdepth_max as u32) as i32;
    let sh: i32 = intermediate_bits + 6;
    let rnd: i32 = (32 << intermediate_bits) + PREP_BIAS * 64;
    let mask_sh: i32 = bitdepth + intermediate_bits - 4;
    let mask_rnd: i32 = 1 << mask_sh - 5;
    loop {
        let mut x: i32 = 0;
        while x < w {
            let tmpdiff: i32 = *tmp1.offset(x as isize) as i32 - *tmp2.offset(x as isize) as i32;
            let m: i32 = imin(38 + (abs(tmpdiff) + mask_rnd >> mask_sh), 64) as i32;
            *dst.offset(x as isize) = iclip(
                tmpdiff * m + *tmp2.offset(x as isize) as i32 * 64 + rnd >> sh,
                0,
                bitdepth_max,
            ) as pixel;
            if ss_hor != 0 {
                x += 1;
                let tmpdiff_0: i32 =
                    *tmp1.offset(x as isize) as i32 - *tmp2.offset(x as isize) as i32;
                let n: i32 = imin(38 + (abs(tmpdiff_0) + mask_rnd >> mask_sh), 64) as i32;
                *dst.offset(x as isize) = iclip(
                    tmpdiff_0 * n + *tmp2.offset(x as isize) as i32 * 64 + rnd >> sh,
                    0,
                    bitdepth_max,
                ) as pixel;
                if h & ss_ver != 0 {
                    *mask.offset((x >> 1) as isize) =
                        (m + n + *mask.offset((x >> 1) as isize) as i32 + 2 - sign >> 2) as u8;
                } else if ss_ver != 0 {
                    *mask.offset((x >> 1) as isize) = (m + n) as u8;
                } else {
                    *mask.offset((x >> 1) as isize) = (m + n + 1 - sign >> 1) as u8;
                }
            } else {
                *mask.offset(x as isize) = m as u8;
            }
            x += 1;
        }
        tmp1 = tmp1.offset(w as isize);
        tmp2 = tmp2.offset(w as isize);
        dst = dst.offset(PXSTRIDE(dst_stride) as isize);
        if ss_ver == 0 || h & 1 != 0 {
            mask = mask.offset((w >> ss_hor) as isize);
        }
        h -= 1;
        if !(h != 0) {
            break;
        }
    }
}
unsafe extern "C" fn w_mask_444_c(
    dst: *mut pixel,
    dst_stride: isize,
    tmp1: *const i16,
    tmp2: *const i16,
    w: i32,
    h: i32,
    mut mask: *mut u8,
    sign: i32,
    bitdepth_max: i32,
) {
    w_mask_c(
        dst,
        dst_stride,
        tmp1,
        tmp2,
        w,
        h,
        mask,
        sign,
        0,
        0,
        bitdepth_max,
    );
}
unsafe extern "C" fn w_mask_422_c(
    dst: *mut pixel,
    dst_stride: isize,
    tmp1: *const i16,
    tmp2: *const i16,
    w: i32,
    h: i32,
    mut mask: *mut u8,
    sign: i32,
    bitdepth_max: i32,
) {
    w_mask_c(
        dst,
        dst_stride,
        tmp1,
        tmp2,
        w,
        h,
        mask,
        sign,
        1,
        0,
        bitdepth_max,
    );
}
unsafe extern "C" fn w_mask_420_c(
    dst: *mut pixel,
    dst_stride: isize,
    tmp1: *const i16,
    tmp2: *const i16,
    w: i32,
    h: i32,
    mut mask: *mut u8,
    sign: i32,
    bitdepth_max: i32,
) {
    w_mask_c(
        dst,
        dst_stride,
        tmp1,
        tmp2,
        w,
        h,
        mask,
        sign,
        1,
        1,
        bitdepth_max,
    );
}
unsafe extern "C" fn warp_affine_8x8_c(
    mut dst: *mut pixel,
    dst_stride: isize,
    mut src: *const pixel,
    src_stride: isize,
    abcd: *const i16,
    mut mx: i32,
    mut my: i32,
    bitdepth_max: i32,
) {
    let intermediate_bits: i32 = 14 - (32 - clz(bitdepth_max as u32) as i32);
    let mut mid: [i16; 120] = [0; 120];
    let mut mid_ptr: *mut i16 = mid.as_mut_ptr();
    src = src.offset(-((3 as isize * PXSTRIDE(src_stride)) as isize));
    let mut y: i32 = 0;
    while y < 15 {
        let mut x: i32 = 0;
        let mut tmx: i32 = mx;
        while x < 8 {
            let filter: *const i8 =
                (dav1d_mc_warp_filter.0[(64 + (tmx + 512 >> 10)) as usize]).as_ptr();
            *mid_ptr.offset(x as isize) = (*filter.offset(0) as i32
                * *src.offset((x - 3 * 1) as isize) as i32
                + *filter.offset(1) as i32 * *src.offset((x - 2 * 1) as isize) as i32
                + *filter.offset(2) as i32 * *src.offset((x - 1 * 1) as isize) as i32
                + *filter.offset(3) as i32 * *src.offset((x + 0 * 1) as isize) as i32
                + *filter.offset(4) as i32 * *src.offset((x + 1 * 1) as isize) as i32
                + *filter.offset(5) as i32 * *src.offset((x + 2 * 1) as isize) as i32
                + *filter.offset(6) as i32 * *src.offset((x + 3 * 1) as isize) as i32
                + *filter.offset(7) as i32 * *src.offset((x + 4 * 1) as isize) as i32
                + (1 << 7 - intermediate_bits >> 1)
                >> 7 - intermediate_bits) as i16;
            x += 1;
            tmx += *abcd.offset(0) as i32;
        }
        src = src.offset(PXSTRIDE(src_stride) as isize);
        mid_ptr = mid_ptr.offset(8);
        y += 1;
        mx += *abcd.offset(1) as i32;
    }
    mid_ptr = &raw mut *mid.as_mut_ptr().offset((3 * 8) as isize) as *mut i16;
    let mut y_0: i32 = 0;
    while y_0 < 8 {
        let mut x_0: i32 = 0;
        let mut tmy: i32 = my;
        while x_0 < 8 {
            let filter_0: *const i8 =
                (dav1d_mc_warp_filter.0[(64 + (tmy + 512 >> 10)) as usize]).as_ptr();
            *dst.offset(x_0 as isize) = iclip(
                *filter_0.offset(0) as i32 * *mid_ptr.offset((x_0 - 3 * 8) as isize) as i32
                    + *filter_0.offset(1) as i32 * *mid_ptr.offset((x_0 - 2 * 8) as isize) as i32
                    + *filter_0.offset(2) as i32 * *mid_ptr.offset((x_0 - 1 * 8) as isize) as i32
                    + *filter_0.offset(3) as i32 * *mid_ptr.offset((x_0 + 0 * 8) as isize) as i32
                    + *filter_0.offset(4) as i32 * *mid_ptr.offset((x_0 + 1 * 8) as isize) as i32
                    + *filter_0.offset(5) as i32 * *mid_ptr.offset((x_0 + 2 * 8) as isize) as i32
                    + *filter_0.offset(6) as i32 * *mid_ptr.offset((x_0 + 3 * 8) as isize) as i32
                    + *filter_0.offset(7) as i32 * *mid_ptr.offset((x_0 + 4 * 8) as isize) as i32
                    + (1 << 7 + intermediate_bits >> 1)
                    >> 7 + intermediate_bits,
                0,
                bitdepth_max,
            ) as pixel;
            x_0 += 1;
            tmy += *abcd.offset(2) as i32;
        }
        mid_ptr = mid_ptr.offset(8);
        dst = dst.offset(PXSTRIDE(dst_stride) as isize);
        y_0 += 1;
        my += *abcd.offset(3) as i32;
    }
}
unsafe extern "C" fn warp_affine_8x8t_c(
    mut tmp: *mut i16,
    tmp_stride: isize,
    mut src: *const pixel,
    src_stride: isize,
    abcd: *const i16,
    mut mx: i32,
    mut my: i32,
    bitdepth_max: i32,
) {
    let intermediate_bits: i32 = 14 - (32 - clz(bitdepth_max as u32) as i32);
    let mut mid: [i16; 120] = [0; 120];
    let mut mid_ptr: *mut i16 = mid.as_mut_ptr();
    src = src.offset(-((3 as isize * PXSTRIDE(src_stride)) as isize));
    let mut y: i32 = 0;
    while y < 15 {
        let mut x: i32 = 0;
        let mut tmx: i32 = mx;
        while x < 8 {
            let filter: *const i8 =
                (dav1d_mc_warp_filter.0[(64 + (tmx + 512 >> 10)) as usize]).as_ptr();
            *mid_ptr.offset(x as isize) = (*filter.offset(0) as i32
                * *src.offset((x - 3 * 1) as isize) as i32
                + *filter.offset(1) as i32 * *src.offset((x - 2 * 1) as isize) as i32
                + *filter.offset(2) as i32 * *src.offset((x - 1 * 1) as isize) as i32
                + *filter.offset(3) as i32 * *src.offset((x + 0 * 1) as isize) as i32
                + *filter.offset(4) as i32 * *src.offset((x + 1 * 1) as isize) as i32
                + *filter.offset(5) as i32 * *src.offset((x + 2 * 1) as isize) as i32
                + *filter.offset(6) as i32 * *src.offset((x + 3 * 1) as isize) as i32
                + *filter.offset(7) as i32 * *src.offset((x + 4 * 1) as isize) as i32
                + (1 << 7 - intermediate_bits >> 1)
                >> 7 - intermediate_bits) as i16;
            x += 1;
            tmx += *abcd.offset(0) as i32;
        }
        src = src.offset(PXSTRIDE(src_stride) as isize);
        mid_ptr = mid_ptr.offset(8);
        y += 1;
        mx += *abcd.offset(1) as i32;
    }
    mid_ptr = &raw mut *mid.as_mut_ptr().offset((3 * 8) as isize) as *mut i16;
    let mut y_0: i32 = 0;
    while y_0 < 8 {
        let mut x_0: i32 = 0;
        let mut tmy: i32 = my;
        while x_0 < 8 {
            let filter_0: *const i8 =
                (dav1d_mc_warp_filter.0[(64 + (tmy + 512 >> 10)) as usize]).as_ptr();
            *tmp.offset(x_0 as isize) = ((*filter_0.offset(0) as i32
                * *mid_ptr.offset((x_0 - 3 * 8) as isize) as i32
                + *filter_0.offset(1) as i32 * *mid_ptr.offset((x_0 - 2 * 8) as isize) as i32
                + *filter_0.offset(2) as i32 * *mid_ptr.offset((x_0 - 1 * 8) as isize) as i32
                + *filter_0.offset(3) as i32 * *mid_ptr.offset((x_0 + 0 * 8) as isize) as i32
                + *filter_0.offset(4) as i32 * *mid_ptr.offset((x_0 + 1 * 8) as isize) as i32
                + *filter_0.offset(5) as i32 * *mid_ptr.offset((x_0 + 2 * 8) as isize) as i32
                + *filter_0.offset(6) as i32 * *mid_ptr.offset((x_0 + 3 * 8) as isize) as i32
                + *filter_0.offset(7) as i32 * *mid_ptr.offset((x_0 + 4 * 8) as isize) as i32
                + (1 << 7 >> 1)
                >> 7)
                - PREP_BIAS) as i16;
            x_0 += 1;
            tmy += *abcd.offset(2) as i32;
        }
        mid_ptr = mid_ptr.offset(8);
        tmp = tmp.offset(tmp_stride as isize);
        y_0 += 1;
        my += *abcd.offset(3) as i32;
    }
}
unsafe extern "C" fn emu_edge_c(
    bw: isize,
    bh: isize,
    iw: isize,
    ih: isize,
    x: isize,
    y: isize,
    mut dst: *mut pixel,
    dst_stride: isize,
    mut ref_0: *const pixel,
    ref_stride: isize,
) {
    ref_0 = ref_0.offset(
        (iclip(y as i32, 0, ih as i32 - 1) as isize * PXSTRIDE(ref_stride)
            + iclip(x as i32, 0, iw as i32 - 1) as isize) as isize,
    );
    let left_ext: i32 = iclip(-x as i32, 0, bw as i32 - 1) as i32;
    let right_ext: i32 = iclip((x + bw - iw) as i32, 0, bw as i32 - 1) as i32;
    if !(((left_ext + right_ext) as isize) < bw) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"emu_edge_c\0"))
                .as_ptr(),
            b"mc_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            881,
            b"left_ext + right_ext < bw\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let top_ext: i32 = iclip(-y as i32, 0, bh as i32 - 1) as i32;
    let bottom_ext: i32 = iclip((y + bh - ih) as i32, 0, bh as i32 - 1) as i32;
    if !(((top_ext + bottom_ext) as isize) < bh) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"emu_edge_c\0"))
                .as_ptr(),
            b"mc_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            884,
            b"top_ext + bottom_ext < bh\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let mut blk: *mut pixel = dst.offset((top_ext as isize * PXSTRIDE(dst_stride)) as isize);
    let center_w: i32 = (bw - left_ext as isize - right_ext as isize) as i32;
    let center_h: i32 = (bh - top_ext as isize - bottom_ext as isize) as i32;
    let mut y_0: i32 = 0;
    while y_0 < center_h {
        memcpy(
            blk.offset(left_ext as isize) as *mut core::ffi::c_void,
            ref_0 as *const core::ffi::c_void,
            (center_w << 1) as usize,
        );
        if left_ext != 0 {
            pixel_set(blk, *blk.offset(left_ext as isize) as i32, left_ext);
        }
        if right_ext != 0 {
            pixel_set(
                blk.offset(left_ext as isize).offset(center_w as isize),
                *blk.offset((left_ext + center_w - 1) as isize) as i32,
                right_ext,
            );
        }
        ref_0 = ref_0.offset(PXSTRIDE(ref_stride) as isize);
        blk = blk.offset(PXSTRIDE(dst_stride) as isize);
        y_0 += 1;
    }
    blk = dst.offset((top_ext as isize * PXSTRIDE(dst_stride)) as isize);
    let mut y_1: i32 = 0;
    while y_1 < top_ext {
        memcpy(
            dst as *mut core::ffi::c_void,
            blk as *const core::ffi::c_void,
            (bw << 1) as usize,
        );
        dst = dst.offset(PXSTRIDE(dst_stride) as isize);
        y_1 += 1;
    }
    dst = dst.offset((center_h as isize * PXSTRIDE(dst_stride)) as isize);
    let mut y_2: i32 = 0;
    while y_2 < bottom_ext {
        memcpy(
            dst as *mut core::ffi::c_void,
            &raw mut *dst
                .offset(-(PXSTRIDE as unsafe extern "C" fn(isize) -> isize)(dst_stride) as isize)
                as *mut pixel as *const core::ffi::c_void,
            (bw << 1) as usize,
        );
        dst = dst.offset(PXSTRIDE(dst_stride) as isize);
        y_2 += 1;
    }
}
unsafe extern "C" fn resize_c(
    mut dst: *mut pixel,
    dst_stride: isize,
    mut src: *const pixel,
    src_stride: isize,
    dst_w: i32,
    mut h: i32,
    src_w: i32,
    dx: i32,
    mx0: i32,
    bitdepth_max: i32,
) {
    loop {
        let mut mx: i32 = mx0;
        let mut src_x: i32 = -1;
        let mut x: i32 = 0;
        while x < dst_w {
            let F: *const i8 = (dav1d_resize_filter.0[(mx >> 8) as usize]).as_ptr();
            *dst.offset(x as isize) = iclip(
                -(*F.offset(0) as i32
                    * *src.offset(iclip(src_x - 3, 0, src_w - 1) as isize) as i32
                    + *F.offset(1) as i32
                        * *src.offset(iclip(src_x - 2, 0, src_w - 1) as isize) as i32
                    + *F.offset(2) as i32
                        * *src.offset(iclip(src_x - 1, 0, src_w - 1) as isize) as i32
                    + *F.offset(3) as i32
                        * *src.offset(iclip(src_x + 0, 0, src_w - 1) as isize) as i32
                    + *F.offset(4) as i32
                        * *src.offset(iclip(src_x + 1, 0, src_w - 1) as isize) as i32
                    + *F.offset(5) as i32
                        * *src.offset(iclip(src_x + 2, 0, src_w - 1) as isize) as i32
                    + *F.offset(6) as i32
                        * *src.offset(iclip(src_x + 3, 0, src_w - 1) as isize) as i32
                    + *F.offset(7) as i32
                        * *src.offset(iclip(src_x + 4, 0, src_w - 1) as isize) as i32)
                    + 64
                    >> 7,
                0,
                bitdepth_max,
            ) as pixel;
            mx += dx;
            src_x += mx >> 14;
            mx &= 0x3fff;
            x += 1;
        }
        dst = dst.offset(PXSTRIDE(dst_stride) as isize);
        src = src.offset(PXSTRIDE(src_stride) as isize);
        h -= 1;
        if !(h != 0) {
            break;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_mc_dsp_init_16bpc"
)]
#[cold]
pub unsafe extern "C" fn dav1d_mc_dsp_init_16bpc(c: *mut Dav1dMCDSPContext) {
    (*c).mc[FILTER_2D_8TAP_REGULAR as i32 as usize] = Some(put_8tap_regular_c);
    (*c).mc_scaled[FILTER_2D_8TAP_REGULAR as i32 as usize] = Some(put_8tap_regular_scaled_c);
    (*c).mct[FILTER_2D_8TAP_REGULAR as i32 as usize] = Some(prep_8tap_regular_c);
    (*c).mct_scaled[FILTER_2D_8TAP_REGULAR as i32 as usize] = Some(prep_8tap_regular_scaled_c);
    (*c).mc[FILTER_2D_8TAP_REGULAR_SMOOTH as i32 as usize] = Some(put_8tap_regular_smooth_c);
    (*c).mc_scaled[FILTER_2D_8TAP_REGULAR_SMOOTH as i32 as usize] =
        Some(put_8tap_regular_smooth_scaled_c);
    (*c).mct[FILTER_2D_8TAP_REGULAR_SMOOTH as i32 as usize] = Some(prep_8tap_regular_smooth_c);
    (*c).mct_scaled[FILTER_2D_8TAP_REGULAR_SMOOTH as i32 as usize] =
        Some(prep_8tap_regular_smooth_scaled_c);
    (*c).mc[FILTER_2D_8TAP_REGULAR_SHARP as i32 as usize] = Some(put_8tap_regular_sharp_c);
    (*c).mc_scaled[FILTER_2D_8TAP_REGULAR_SHARP as i32 as usize] =
        Some(put_8tap_regular_sharp_scaled_c);
    (*c).mct[FILTER_2D_8TAP_REGULAR_SHARP as i32 as usize] = Some(prep_8tap_regular_sharp_c);
    (*c).mct_scaled[FILTER_2D_8TAP_REGULAR_SHARP as i32 as usize] =
        Some(prep_8tap_regular_sharp_scaled_c);
    (*c).mc[FILTER_2D_8TAP_SHARP_REGULAR as i32 as usize] = Some(put_8tap_sharp_regular_c);
    (*c).mc_scaled[FILTER_2D_8TAP_SHARP_REGULAR as i32 as usize] =
        Some(put_8tap_sharp_regular_scaled_c);
    (*c).mct[FILTER_2D_8TAP_SHARP_REGULAR as i32 as usize] = Some(prep_8tap_sharp_regular_c);
    (*c).mct_scaled[FILTER_2D_8TAP_SHARP_REGULAR as i32 as usize] =
        Some(prep_8tap_sharp_regular_scaled_c);
    (*c).mc[FILTER_2D_8TAP_SHARP_SMOOTH as i32 as usize] = Some(put_8tap_sharp_smooth_c);
    (*c).mc_scaled[FILTER_2D_8TAP_SHARP_SMOOTH as i32 as usize] =
        Some(put_8tap_sharp_smooth_scaled_c);
    (*c).mct[FILTER_2D_8TAP_SHARP_SMOOTH as i32 as usize] = Some(prep_8tap_sharp_smooth_c);
    (*c).mct_scaled[FILTER_2D_8TAP_SHARP_SMOOTH as i32 as usize] =
        Some(prep_8tap_sharp_smooth_scaled_c);
    (*c).mc[FILTER_2D_8TAP_SHARP as i32 as usize] = Some(put_8tap_sharp_c);
    (*c).mc_scaled[FILTER_2D_8TAP_SHARP as i32 as usize] = Some(put_8tap_sharp_scaled_c);
    (*c).mct[FILTER_2D_8TAP_SHARP as i32 as usize] = Some(prep_8tap_sharp_c);
    (*c).mct_scaled[FILTER_2D_8TAP_SHARP as i32 as usize] = Some(prep_8tap_sharp_scaled_c);
    (*c).mc[FILTER_2D_8TAP_SMOOTH_REGULAR as i32 as usize] = Some(put_8tap_smooth_regular_c);
    (*c).mc_scaled[FILTER_2D_8TAP_SMOOTH_REGULAR as i32 as usize] =
        Some(put_8tap_smooth_regular_scaled_c);
    (*c).mct[FILTER_2D_8TAP_SMOOTH_REGULAR as i32 as usize] = Some(prep_8tap_smooth_regular_c);
    (*c).mct_scaled[FILTER_2D_8TAP_SMOOTH_REGULAR as i32 as usize] =
        Some(prep_8tap_smooth_regular_scaled_c);
    (*c).mc[FILTER_2D_8TAP_SMOOTH as i32 as usize] = Some(put_8tap_smooth_c);
    (*c).mc_scaled[FILTER_2D_8TAP_SMOOTH as i32 as usize] = Some(put_8tap_smooth_scaled_c);
    (*c).mct[FILTER_2D_8TAP_SMOOTH as i32 as usize] = Some(prep_8tap_smooth_c);
    (*c).mct_scaled[FILTER_2D_8TAP_SMOOTH as i32 as usize] = Some(prep_8tap_smooth_scaled_c);
    (*c).mc[FILTER_2D_8TAP_SMOOTH_SHARP as i32 as usize] = Some(put_8tap_smooth_sharp_c);
    (*c).mc_scaled[FILTER_2D_8TAP_SMOOTH_SHARP as i32 as usize] =
        Some(put_8tap_smooth_sharp_scaled_c);
    (*c).mct[FILTER_2D_8TAP_SMOOTH_SHARP as i32 as usize] = Some(prep_8tap_smooth_sharp_c);
    (*c).mct_scaled[FILTER_2D_8TAP_SMOOTH_SHARP as i32 as usize] =
        Some(prep_8tap_smooth_sharp_scaled_c);
    (*c).mc[FILTER_2D_BILINEAR as i32 as usize] = Some(put_bilin_c);
    (*c).mc_scaled[FILTER_2D_BILINEAR as i32 as usize] = Some(put_bilin_scaled_c);
    (*c).mct[FILTER_2D_BILINEAR as i32 as usize] = Some(prep_bilin_c);
    (*c).mct_scaled[FILTER_2D_BILINEAR as i32 as usize] = Some(prep_bilin_scaled_c);
    (*c).avg = Some(avg_c);
    (*c).w_avg = Some(w_avg_c);
    (*c).mask = Some(mask_c);
    (*c).blend = Some(blend_c);
    (*c).blend_v = Some(blend_v_c);
    (*c).blend_h = Some(blend_h_c);
    (*c).w_mask[0] = Some(w_mask_444_c);
    (*c).w_mask[1] = Some(w_mask_422_c);
    (*c).w_mask[2] = Some(w_mask_420_c);
    (*c).warp8x8 = Some(warp_affine_8x8_c);
    (*c).warp8x8t = Some(warp_affine_8x8t_c);
    (*c).emu_edge = Some(emu_edge_c);
    (*c).resize = Some(resize_c);
}
