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

// Mechanically translated from upstream/dav1d/src/ipred_tmpl.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use super::types::*;
use crate::common::tables::{dav1d_dr_intra_derivative, dav1d_filter_intra_taps, dav1d_sm_weights};
use crate::types::*;
use libc::memcpy;

extern "C" {
    fn abs(_: i32) -> i32;
}
#[inline]
unsafe extern "C" fn ctz(mask: u32) -> i32 {
    return mask.trailing_zeros() as i32;
}
#[inline]
unsafe extern "C" fn imax(a: i32, b: i32) -> i32 {
    return if a > b { a } else { b };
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
unsafe extern "C" fn apply_sign(v: i32, s: i32) -> i32 {
    return if s < 0 { -v } else { v };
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
#[inline(never)]
unsafe extern "C" fn splat_dc(
    mut dst: *mut pixel,
    stride: isize,
    width: i32,
    height: i32,
    dc: i32,
    bitdepth_max: i32,
) {
    if !(dc <= bitdepth_max) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"splat_dc\0")).as_ptr(),
            b"ipred_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            61,
            b"dc <= bitdepth_max\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let dcN: u64 = (dc as u64).wrapping_mul(0x1000100010001 as u64);
    let mut y: i32 = 0;
    while y < height {
        let mut x: i32 = 0;
        while x < width {
            *(&raw mut *dst.offset(x as isize) as *mut pixel as *mut u64) = dcN;
            x = (x as core::ffi::c_ulong)
                .wrapping_add((::core::mem::size_of::<u64>() as usize >> 1) as core::ffi::c_ulong)
                as i32 as i32;
        }
        dst = dst.offset(PXSTRIDE(stride) as isize);
        y += 1;
    }
}
#[inline(never)]
unsafe extern "C" fn cfl_pred(
    mut dst: *mut pixel,
    stride: isize,
    width: i32,
    height: i32,
    dc: i32,
    mut ac: *const i16,
    alpha: i32,
    bitdepth_max: i32,
) {
    let mut y: i32 = 0;
    while y < height {
        let mut x: i32 = 0;
        while x < width {
            let diff: i32 = alpha * *ac.offset(x as isize) as i32;
            *dst.offset(x as isize) =
                iclip(dc + apply_sign(abs(diff) + 32 >> 6, diff), 0, bitdepth_max) as pixel;
            x += 1;
        }
        ac = ac.offset(width as isize);
        dst = dst.offset(PXSTRIDE(stride) as isize);
        y += 1;
    }
}
unsafe extern "C" fn dc_gen_top(topleft: *const pixel, width: i32) -> u32 {
    let mut dc: u32 = (width >> 1) as u32;
    let mut i: i32 = 0;
    while i < width {
        dc = dc.wrapping_add(*topleft.offset((1 + i) as isize) as u32);
        i += 1;
    }
    return dc >> ctz(width as u32);
}
unsafe extern "C" fn ipred_dc_top_c(
    mut dst: *mut pixel,
    stride: isize,
    topleft: *const pixel,
    width: i32,
    height: i32,
    a: i32,
    max_width: i32,
    max_height: i32,
    bitdepth_max: i32,
) {
    splat_dc(
        dst,
        stride,
        width,
        height,
        dc_gen_top(topleft, width) as i32,
        bitdepth_max,
    );
}
unsafe extern "C" fn ipred_cfl_top_c(
    mut dst: *mut pixel,
    stride: isize,
    topleft: *const pixel,
    width: i32,
    height: i32,
    mut ac: *const i16,
    alpha: i32,
    bitdepth_max: i32,
) {
    cfl_pred(
        dst,
        stride,
        width,
        height,
        dc_gen_top(topleft, width) as i32,
        ac,
        alpha,
        bitdepth_max,
    );
}
unsafe extern "C" fn dc_gen_left(topleft: *const pixel, height: i32) -> u32 {
    let mut dc: u32 = (height >> 1) as u32;
    let mut i: i32 = 0;
    while i < height {
        dc = dc.wrapping_add(*topleft.offset(-(1 + i) as isize) as u32);
        i += 1;
    }
    return dc >> ctz(height as u32);
}
unsafe extern "C" fn ipred_dc_left_c(
    mut dst: *mut pixel,
    stride: isize,
    topleft: *const pixel,
    width: i32,
    height: i32,
    a: i32,
    max_width: i32,
    max_height: i32,
    bitdepth_max: i32,
) {
    splat_dc(
        dst,
        stride,
        width,
        height,
        dc_gen_left(topleft, height) as i32,
        bitdepth_max,
    );
}
unsafe extern "C" fn ipred_cfl_left_c(
    mut dst: *mut pixel,
    stride: isize,
    topleft: *const pixel,
    width: i32,
    height: i32,
    mut ac: *const i16,
    alpha: i32,
    bitdepth_max: i32,
) {
    let dc: u32 = dc_gen_left(topleft, height) as u32;
    cfl_pred(
        dst,
        stride,
        width,
        height,
        dc as i32,
        ac,
        alpha,
        bitdepth_max,
    );
}
pub const MULTIPLIER_1x2: i32 = 0xaaab;
pub const MULTIPLIER_1x4: i32 = 0x6667;
pub const BASE_SHIFT: i32 = 17;
unsafe extern "C" fn dc_gen(topleft: *const pixel, width: i32, height: i32) -> u32 {
    let mut dc: u32 = (width + height >> 1) as u32;
    let mut i: i32 = 0;
    while i < width {
        dc = dc.wrapping_add(*topleft.offset((i + 1) as isize) as u32);
        i += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < height {
        dc = dc.wrapping_add(*topleft.offset(-(i_0 + 1) as isize) as u32);
        i_0 += 1;
    }
    dc >>= ctz((width + height) as u32);
    if width != height {
        dc = dc.wrapping_mul(
            (if width > height * 2 || height > width * 2 {
                MULTIPLIER_1x4
            } else {
                MULTIPLIER_1x2
            }) as u32,
        );
        dc >>= BASE_SHIFT;
    }
    return dc;
}
unsafe extern "C" fn ipred_dc_c(
    mut dst: *mut pixel,
    stride: isize,
    topleft: *const pixel,
    width: i32,
    height: i32,
    a: i32,
    max_width: i32,
    max_height: i32,
    bitdepth_max: i32,
) {
    splat_dc(
        dst,
        stride,
        width,
        height,
        dc_gen(topleft, width, height) as i32,
        bitdepth_max,
    );
}
unsafe extern "C" fn ipred_cfl_c(
    mut dst: *mut pixel,
    stride: isize,
    topleft: *const pixel,
    width: i32,
    height: i32,
    mut ac: *const i16,
    alpha: i32,
    bitdepth_max: i32,
) {
    let dc: u32 = dc_gen(topleft, width, height) as u32;
    cfl_pred(
        dst,
        stride,
        width,
        height,
        dc as i32,
        ac,
        alpha,
        bitdepth_max,
    );
}
unsafe extern "C" fn ipred_dc_128_c(
    mut dst: *mut pixel,
    stride: isize,
    topleft: *const pixel,
    width: i32,
    height: i32,
    a: i32,
    max_width: i32,
    max_height: i32,
    bitdepth_max: i32,
) {
    let dc: i32 = bitdepth_max + 1 >> 1;
    splat_dc(dst, stride, width, height, dc, bitdepth_max);
}
unsafe extern "C" fn ipred_cfl_128_c(
    mut dst: *mut pixel,
    stride: isize,
    topleft: *const pixel,
    width: i32,
    height: i32,
    mut ac: *const i16,
    alpha: i32,
    bitdepth_max: i32,
) {
    let dc: i32 = bitdepth_max + 1 >> 1;
    cfl_pred(dst, stride, width, height, dc, ac, alpha, bitdepth_max);
}
unsafe extern "C" fn ipred_v_c(
    mut dst: *mut pixel,
    stride: isize,
    topleft: *const pixel,
    width: i32,
    height: i32,
    a: i32,
    max_width: i32,
    max_height: i32,
    bitdepth_max: i32,
) {
    let mut y: i32 = 0;
    while y < height {
        memcpy(
            dst as *mut core::ffi::c_void,
            topleft.offset(1) as *const core::ffi::c_void,
            (width << 1) as usize,
        );
        dst = dst.offset(PXSTRIDE(stride) as isize);
        y += 1;
    }
}
unsafe extern "C" fn ipred_h_c(
    mut dst: *mut pixel,
    stride: isize,
    topleft: *const pixel,
    width: i32,
    height: i32,
    a: i32,
    max_width: i32,
    max_height: i32,
    bitdepth_max: i32,
) {
    let mut y: i32 = 0;
    while y < height {
        pixel_set(dst, *topleft.offset(-(1 + y) as isize) as i32, width);
        dst = dst.offset(PXSTRIDE(stride) as isize);
        y += 1;
    }
}
unsafe extern "C" fn ipred_paeth_c(
    mut dst: *mut pixel,
    stride: isize,
    tl_ptr: *const pixel,
    width: i32,
    height: i32,
    a: i32,
    max_width: i32,
    max_height: i32,
    bitdepth_max: i32,
) {
    let topleft: i32 = *tl_ptr.offset(0) as i32;
    let mut y: i32 = 0;
    while y < height {
        let left: i32 = *tl_ptr.offset(-(y + 1) as isize) as i32;
        let mut x: i32 = 0;
        while x < width {
            let top: i32 = *tl_ptr.offset((1 + x) as isize) as i32;
            let base: i32 = left + top - topleft;
            let ldiff: i32 = abs(left - base) as i32;
            let tdiff: i32 = abs(top - base) as i32;
            let tldiff: i32 = abs(topleft - base) as i32;
            *dst.offset(x as isize) = (if ldiff <= tdiff && ldiff <= tldiff {
                left
            } else if tdiff <= tldiff {
                top
            } else {
                topleft
            }) as pixel;
            x += 1;
        }
        dst = dst.offset(PXSTRIDE(stride) as isize);
        y += 1;
    }
}
unsafe extern "C" fn ipred_smooth_c(
    mut dst: *mut pixel,
    stride: isize,
    topleft: *const pixel,
    width: i32,
    height: i32,
    a: i32,
    max_width: i32,
    max_height: i32,
    bitdepth_max: i32,
) {
    let weights_hor: *const u8 = &*dav1d_sm_weights.0.as_ptr().offset(width as isize) as *const u8;
    let weights_ver: *const u8 = &*dav1d_sm_weights.0.as_ptr().offset(height as isize) as *const u8;
    let right: i32 = *topleft.offset(width as isize) as i32;
    let bottom: i32 = *topleft.offset(-height as isize) as i32;
    let mut y: i32 = 0;
    while y < height {
        let mut x: i32 = 0;
        while x < width {
            let pred: i32 = *weights_ver.offset(y as isize) as i32
                * *topleft.offset((1 + x) as isize) as i32
                + (256 - *weights_ver.offset(y as isize) as i32) * bottom
                + *weights_hor.offset(x as isize) as i32
                    * *topleft.offset(-(1 + y) as isize) as i32
                + (256 - *weights_hor.offset(x as isize) as i32) * right;
            *dst.offset(x as isize) = (pred + 256 >> 9) as pixel;
            x += 1;
        }
        dst = dst.offset(PXSTRIDE(stride) as isize);
        y += 1;
    }
}
unsafe extern "C" fn ipred_smooth_v_c(
    mut dst: *mut pixel,
    stride: isize,
    topleft: *const pixel,
    width: i32,
    height: i32,
    a: i32,
    max_width: i32,
    max_height: i32,
    bitdepth_max: i32,
) {
    let weights_ver: *const u8 = &*dav1d_sm_weights.0.as_ptr().offset(height as isize) as *const u8;
    let bottom: i32 = *topleft.offset(-height as isize) as i32;
    let mut y: i32 = 0;
    while y < height {
        let mut x: i32 = 0;
        while x < width {
            let pred: i32 = *weights_ver.offset(y as isize) as i32
                * *topleft.offset((1 + x) as isize) as i32
                + (256 - *weights_ver.offset(y as isize) as i32) * bottom;
            *dst.offset(x as isize) = (pred + 128 >> 8) as pixel;
            x += 1;
        }
        dst = dst.offset(PXSTRIDE(stride) as isize);
        y += 1;
    }
}
unsafe extern "C" fn ipred_smooth_h_c(
    mut dst: *mut pixel,
    stride: isize,
    topleft: *const pixel,
    width: i32,
    height: i32,
    a: i32,
    max_width: i32,
    max_height: i32,
    bitdepth_max: i32,
) {
    let weights_hor: *const u8 = &*dav1d_sm_weights.0.as_ptr().offset(width as isize) as *const u8;
    let right: i32 = *topleft.offset(width as isize) as i32;
    let mut y: i32 = 0;
    while y < height {
        let mut x: i32 = 0;
        while x < width {
            let pred: i32 = *weights_hor.offset(x as isize) as i32
                * *topleft.offset(-(y + 1) as isize) as i32
                + (256 - *weights_hor.offset(x as isize) as i32) * right;
            *dst.offset(x as isize) = (pred + 128 >> 8) as pixel;
            x += 1;
        }
        dst = dst.offset(PXSTRIDE(stride) as isize);
        y += 1;
    }
}
#[inline(never)]
unsafe extern "C" fn get_filter_strength(wh: i32, angle: i32, is_sm: i32) -> i32 {
    if is_sm != 0 {
        if wh <= 8 {
            if angle >= 64 {
                return 2;
            }
            if angle >= 40 {
                return 1;
            }
        } else if wh <= 16 {
            if angle >= 48 {
                return 2;
            }
            if angle >= 20 {
                return 1;
            }
        } else if wh <= 24 {
            if angle >= 4 {
                return 3;
            }
        } else {
            return 3;
        }
    } else if wh <= 8 {
        if angle >= 56 {
            return 1;
        }
    } else if wh <= 16 {
        if angle >= 40 {
            return 1;
        }
    } else if wh <= 24 {
        if angle >= 32 {
            return 3;
        }
        if angle >= 16 {
            return 2;
        }
        if angle >= 8 {
            return 1;
        }
    } else if wh <= 32 {
        if angle >= 32 {
            return 3;
        }
        if angle >= 4 {
            return 2;
        }
        return 1;
    } else {
        return 3;
    }
    return 0;
}
#[inline(never)]
unsafe extern "C" fn filter_edge(
    out: *mut pixel,
    sz: i32,
    lim_from: i32,
    lim_to: i32,
    in_0: *const pixel,
    from: i32,
    to: i32,
    strength: i32,
) {
    static kernel: [[u8; 5]; 3] = [[0, 4, 8, 4, 0], [0, 5, 6, 5, 0], [2, 4, 4, 4, 2]];
    if !(strength > 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"filter_edge\0"))
                .as_ptr(),
            b"ipred_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            373,
            b"strength > 0\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let mut i: i32 = 0;
    while i < imin(sz, lim_from) {
        *out.offset(i as isize) = *in_0.offset(iclip(i, from, to - 1) as isize);
        i += 1;
    }
    while i < imin(lim_to, sz) {
        let mut s: i32 = 0;
        let mut j: i32 = 0;
        while j < 5 {
            s += *in_0.offset(iclip(i - 2 + j, from, to - 1) as isize) as i32
                * kernel[(strength - 1) as usize][j as usize] as i32;
            j += 1;
        }
        *out.offset(i as isize) = (s + 8 >> 4) as pixel;
        i += 1;
    }
    while i < sz {
        *out.offset(i as isize) = *in_0.offset(iclip(i, from, to - 1) as isize);
        i += 1;
    }
}
#[inline]
unsafe extern "C" fn get_upsample(wh: i32, angle: i32, is_sm: i32) -> i32 {
    return (angle < 40 && wh <= 16 >> is_sm) as i32;
}
#[inline(never)]
unsafe extern "C" fn upsample_edge(
    out: *mut pixel,
    hsz: i32,
    in_0: *const pixel,
    from: i32,
    to: i32,
    bitdepth_max: i32,
) {
    static kernel: [i8; 4] = [-1, 9, 9, -1];
    let mut i: i32 = 0;
    i = 0;
    while i < hsz - 1 {
        *out.offset((i * 2) as isize) = *in_0.offset(iclip(i, from, to - 1) as isize);
        let mut s: i32 = 0;
        let mut j: i32 = 0;
        while j < 4 {
            s += *in_0.offset(iclip(i + j - 1, from, to - 1) as isize) as i32
                * kernel[j as usize] as i32;
            j += 1;
        }
        *out.offset((i * 2 + 1) as isize) = iclip(s + 8 >> 4, 0, bitdepth_max) as pixel;
        i += 1;
    }
    *out.offset((i * 2) as isize) = *in_0.offset(iclip(i, from, to - 1) as isize);
}
unsafe extern "C" fn ipred_z1_c(
    mut dst: *mut pixel,
    stride: isize,
    topleft_in: *const pixel,
    width: i32,
    height: i32,
    mut angle: i32,
    max_width: i32,
    max_height: i32,
    bitdepth_max: i32,
) {
    let is_sm: i32 = angle >> 9 & 0x1;
    let enable_intra_edge_filter: i32 = angle >> 10;
    angle &= 511;
    if !(angle < 90) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"ipred_z1_c\0"))
                .as_ptr(),
            b"ipred_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            417,
            b"angle < 90\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let mut dx: i32 = dav1d_dr_intra_derivative[(angle >> 1) as usize] as i32;
    let mut top_out: [pixel; 128] = [0; 128];
    let mut top: *const pixel = 0 as *const pixel;
    let mut max_base_x: i32 = 0;
    let upsample_above: i32 = if enable_intra_edge_filter != 0 {
        get_upsample(width + height, 90 - angle, is_sm) as i32
    } else {
        0
    };
    if upsample_above != 0 {
        upsample_edge(
            top_out.as_mut_ptr(),
            width + height,
            &*topleft_in.offset(1),
            -1,
            width + imin(width, height),
            bitdepth_max,
        );
        top = top_out.as_mut_ptr();
        max_base_x = 2 * (width + height) - 2;
        dx <<= 1;
    } else {
        let filter_strength: i32 = if enable_intra_edge_filter != 0 {
            get_filter_strength(width + height, 90 - angle, is_sm) as i32
        } else {
            0
        };
        if filter_strength != 0 {
            filter_edge(
                top_out.as_mut_ptr(),
                width + height,
                0,
                width + height,
                &*topleft_in.offset(1),
                -1,
                width + imin(width, height),
                filter_strength,
            );
            top = top_out.as_mut_ptr();
            max_base_x = width + height - 1;
        } else {
            top = &*topleft_in.offset(1) as *const pixel;
            max_base_x = width + imin(width, height) - 1;
        }
    }
    let base_inc: i32 = 1 + upsample_above;
    let mut y: i32 = 0;
    let mut xpos: i32 = dx;
    while y < height {
        let frac: i32 = xpos & 0x3e;
        let mut x: i32 = 0;
        let mut base: i32 = xpos >> 6;
        while x < width {
            if base < max_base_x {
                let v: i32 = *top.offset(base as isize) as i32 * (64 - frac)
                    + *top.offset((base + 1) as isize) as i32 * frac;
                *dst.offset(x as isize) = (v + 32 >> 6) as pixel;
                x += 1;
                base += base_inc;
            } else {
                pixel_set(
                    &raw mut *dst.offset(x as isize),
                    *top.offset(max_base_x as isize) as i32,
                    width - x,
                );
                break;
            }
        }
        y += 1;
        dst = dst.offset(PXSTRIDE(stride) as isize);
        xpos += dx;
    }
}
unsafe extern "C" fn ipred_z2_c(
    mut dst: *mut pixel,
    stride: isize,
    topleft_in: *const pixel,
    width: i32,
    height: i32,
    mut angle: i32,
    max_width: i32,
    max_height: i32,
    bitdepth_max: i32,
) {
    let is_sm: i32 = angle >> 9 & 0x1;
    let enable_intra_edge_filter: i32 = angle >> 10;
    angle &= 511;
    if !(angle > 90 && angle < 180) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"ipred_z2_c\0"))
                .as_ptr(),
            b"ipred_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            471,
            b"angle > 90 && angle < 180\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let mut dy: i32 = dav1d_dr_intra_derivative[(angle - 90 >> 1) as usize] as i32;
    let mut dx: i32 = dav1d_dr_intra_derivative[(180 - angle >> 1) as usize] as i32;
    let upsample_left: i32 = if enable_intra_edge_filter != 0 {
        get_upsample(width + height, 180 - angle, is_sm) as i32
    } else {
        0
    };
    let upsample_above: i32 = if enable_intra_edge_filter != 0 {
        get_upsample(width + height, angle - 90, is_sm) as i32
    } else {
        0
    };
    let mut edge: [pixel; 129] = [0; 129];
    let topleft: *mut pixel = &raw mut *edge.as_mut_ptr().offset(64) as *mut pixel;
    if upsample_above != 0 {
        upsample_edge(topleft, width + 1, topleft_in, 0, width + 1, bitdepth_max);
        dx <<= 1;
    } else {
        let filter_strength: i32 = if enable_intra_edge_filter != 0 {
            get_filter_strength(width + height, angle - 90, is_sm) as i32
        } else {
            0
        };
        if filter_strength != 0 {
            filter_edge(
                &raw mut *topleft.offset(1),
                width,
                0,
                max_width,
                &*topleft_in.offset(1),
                -1,
                width,
                filter_strength,
            );
        } else {
            memcpy(
                &raw mut *topleft.offset(1) as *mut pixel as *mut core::ffi::c_void,
                &*topleft_in.offset(1) as *const pixel as *const core::ffi::c_void,
                (width << 1) as usize,
            );
        }
    }
    if upsample_left != 0 {
        upsample_edge(
            &raw mut *topleft.offset((-height * 2) as isize),
            height + 1,
            &*topleft_in.offset(-height as isize),
            0,
            height + 1,
            bitdepth_max,
        );
        dy <<= 1;
    } else {
        let filter_strength_0: i32 = if enable_intra_edge_filter != 0 {
            get_filter_strength(width + height, 180 - angle, is_sm) as i32
        } else {
            0
        };
        if filter_strength_0 != 0 {
            filter_edge(
                &raw mut *topleft.offset(-height as isize),
                height,
                height - max_height,
                height,
                &*topleft_in.offset(-height as isize),
                0,
                height + 1,
                filter_strength_0,
            );
        } else {
            memcpy(
                &raw mut *topleft.offset(-height as isize) as *mut pixel as *mut core::ffi::c_void,
                &*topleft_in.offset(-height as isize) as *const pixel as *const core::ffi::c_void,
                (height << 1) as usize,
            );
        }
    }
    *topleft = *topleft_in;
    let base_inc_x: i32 = 1 + upsample_above;
    let left: *const pixel = &raw mut *topleft.offset(-(1 + upsample_left) as isize) as *mut pixel;
    let mut y: i32 = 0;
    let mut xpos: i32 = (1 + upsample_above << 6) - dx;
    while y < height {
        let mut base_x: i32 = xpos >> 6;
        let frac_x: i32 = xpos & 0x3e;
        let mut x: i32 = 0;
        let mut ypos: i32 = (y << 6 + upsample_left) - dy;
        while x < width {
            let mut v: i32 = 0;
            if base_x >= 0 {
                v = *topleft.offset(base_x as isize) as i32 * (64 - frac_x)
                    + *topleft.offset((base_x + 1) as isize) as i32 * frac_x;
            } else {
                let base_y: i32 = ypos >> 6;
                if !(base_y >= -(1 + upsample_left)) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(
                            *b"ipred_z2_c\0",
                        ))
                        .as_ptr(),
                        b"ipred_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                        532,
                        b"base_y >= -(1 + upsample_left)\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                } else {
                };
                let frac_y: i32 = ypos & 0x3e;
                v = *left.offset(-base_y as isize) as i32 * (64 - frac_y)
                    + *left.offset(-(base_y + 1) as isize) as i32 * frac_y;
            }
            *dst.offset(x as isize) = (v + 32 >> 6) as pixel;
            x += 1;
            base_x += base_inc_x;
            ypos -= dy;
        }
        y += 1;
        xpos -= dx;
        dst = dst.offset(PXSTRIDE(stride) as isize);
    }
}
unsafe extern "C" fn ipred_z3_c(
    mut dst: *mut pixel,
    stride: isize,
    topleft_in: *const pixel,
    width: i32,
    height: i32,
    mut angle: i32,
    max_width: i32,
    max_height: i32,
    bitdepth_max: i32,
) {
    let is_sm: i32 = angle >> 9 & 0x1;
    let enable_intra_edge_filter: i32 = angle >> 10;
    angle &= 511;
    if !(angle > 180) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"ipred_z3_c\0"))
                .as_ptr(),
            b"ipred_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            551,
            b"angle > 180\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let mut dy: i32 = dav1d_dr_intra_derivative[(270 - angle >> 1) as usize] as i32;
    let mut left_out: [pixel; 128] = [0; 128];
    let mut left: *const pixel = 0 as *const pixel;
    let mut max_base_y: i32 = 0;
    let upsample_left: i32 = if enable_intra_edge_filter != 0 {
        get_upsample(width + height, angle - 180, is_sm) as i32
    } else {
        0
    };
    if upsample_left != 0 {
        upsample_edge(
            left_out.as_mut_ptr(),
            width + height,
            &*topleft_in.offset(-(width + height) as isize),
            imax(width - height, 0),
            width + height + 1,
            bitdepth_max,
        );
        left = &raw mut *left_out
            .as_mut_ptr()
            .offset((2 * (width + height) - 2) as isize) as *mut pixel;
        max_base_y = 2 * (width + height) - 2;
        dy <<= 1;
    } else {
        let filter_strength: i32 = if enable_intra_edge_filter != 0 {
            get_filter_strength(width + height, angle - 180, is_sm) as i32
        } else {
            0
        };
        if filter_strength != 0 {
            filter_edge(
                left_out.as_mut_ptr(),
                width + height,
                0,
                width + height,
                &*topleft_in.offset(-(width + height) as isize),
                imax(width - height, 0),
                width + height + 1,
                filter_strength,
            );
            left =
                &raw mut *left_out.as_mut_ptr().offset((width + height - 1) as isize) as *mut pixel;
            max_base_y = width + height - 1;
        } else {
            left = &*topleft_in.offset(-1 as isize) as *const pixel;
            max_base_y = height + imin(width, height) - 1;
        }
    }
    let base_inc: i32 = 1 + upsample_left;
    let mut x: i32 = 0;
    let mut ypos: i32 = dy;
    while x < width {
        let frac: i32 = ypos & 0x3e;
        let mut y: i32 = 0;
        let mut base: i32 = ypos >> 6;
        while y < height {
            if base < max_base_y {
                let v: i32 = *left.offset(-base as isize) as i32 * (64 - frac)
                    + *left.offset(-(base + 1) as isize) as i32 * frac;
                *dst.offset((y as isize * PXSTRIDE(stride) + x as isize) as isize) =
                    (v + 32 >> 6) as pixel;
                y += 1;
                base += base_inc;
            } else {
                loop {
                    *dst.offset((y as isize * PXSTRIDE(stride) + x as isize) as isize) =
                        *left.offset(-max_base_y as isize);
                    y += 1;
                    if !(y < height) {
                        break;
                    }
                }
                break;
            }
        }
        x += 1;
        ypos += dy;
    }
}
#[cfg(target_arch = "x86_64")]
pub const FLT_INCR: i32 = 2;
#[cfg(not(target_arch = "x86_64"))]
pub const FLT_INCR: i32 = 1;
unsafe extern "C" fn ipred_filter_c(
    mut dst: *mut pixel,
    stride: isize,
    topleft_in: *const pixel,
    width: i32,
    height: i32,
    mut filt_idx: i32,
    max_width: i32,
    max_height: i32,
    bitdepth_max: i32,
) {
    filt_idx &= 511;
    if !(filt_idx < 5) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"ipred_filter_c\0"))
                .as_ptr(),
            b"ipred_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            625,
            b"filt_idx < 5\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let filter: *const i8 = (dav1d_filter_intra_taps.0[filt_idx as usize]).as_ptr();
    let mut top: *const pixel = &*topleft_in.offset(1) as *const pixel;
    let mut y: i32 = 0;
    while y < height {
        let mut topleft: *const pixel = &*topleft_in.offset(-y as isize) as *const pixel;
        let mut left: *const pixel = &*topleft.offset(-1 as isize) as *const pixel;
        let mut left_stride: isize = -1 as isize;
        let mut x: i32 = 0;
        while x < width {
            let p0: i32 = *topleft as i32;
            let p1: i32 = *top.offset(0) as i32;
            let p2: i32 = *top.offset(1) as i32;
            let p3: i32 = *top.offset(2) as i32;
            let p4: i32 = *top.offset(3) as i32;
            let p5: i32 = *left.offset((0 as isize * left_stride) as isize) as i32;
            let p6: i32 = *left.offset((1 as isize * left_stride) as isize) as i32;
            let mut ptr: *mut pixel = &raw mut *dst.offset(x as isize) as *mut pixel;
            let mut flt_ptr: *const i8 = filter;
            let mut yy: i32 = 0;
            while yy < 2 {
                let mut xx: i32 = 0;
                while xx < 4 {
                    let (o1, o3, o5): (isize, isize, isize) = if cfg!(target_arch = "x86_64") {
                        (1, 17, 33)
                    } else {
                        (8, 24, 40)
                    };
                    let acc: i32 = *flt_ptr.offset(0) as i32 * p0
                        + *flt_ptr.offset(o1) as i32 * p1
                        + *flt_ptr.offset(16) as i32 * p2
                        + *flt_ptr.offset(o3) as i32 * p3
                        + *flt_ptr.offset(32) as i32 * p4
                        + *flt_ptr.offset(o5) as i32 * p5
                        + *flt_ptr.offset(48) as i32 * p6;
                    *ptr.offset(xx as isize) = iclip(acc + 8 >> 4, 0, bitdepth_max) as pixel;
                    xx += 1;
                    flt_ptr = flt_ptr.offset(FLT_INCR as isize);
                }
                ptr = ptr.offset(PXSTRIDE(stride) as isize);
                yy += 1;
            }
            left = &raw mut *dst.offset((x + 4 - 1) as isize) as *mut pixel;
            left_stride = PXSTRIDE(stride);
            top = top.offset(4);
            topleft = &*top.offset(-1 as isize) as *const pixel;
            x += 4;
        }
        top = &raw mut *dst
            .offset((PXSTRIDE as unsafe extern "C" fn(isize) -> isize)(stride) as isize)
            as *mut pixel;
        dst = &raw mut *dst.offset(
            ((PXSTRIDE as unsafe extern "C" fn(isize) -> isize)(stride) * 2 as isize) as isize,
        ) as *mut pixel;
        y += 2;
    }
}
#[inline(never)]
unsafe extern "C" fn cfl_ac_c(
    mut ac: *mut i16,
    mut ypx: *const pixel,
    stride: isize,
    w_pad: i32,
    h_pad: i32,
    width: i32,
    height: i32,
    ss_hor: i32,
    ss_ver: i32,
) {
    let mut y: i32 = 0;
    let mut x: i32 = 0;
    let ac_orig: *mut i16 = ac;
    if !(w_pad >= 0 && (w_pad * 4) < width) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"cfl_ac_c\0")).as_ptr(),
            b"ipred_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            665,
            b"w_pad >= 0 && w_pad * 4 < width\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if !(h_pad >= 0 && (h_pad * 4) < height) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"cfl_ac_c\0")).as_ptr(),
            b"ipred_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            666,
            b"h_pad >= 0 && h_pad * 4 < height\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    y = 0;
    while y < height - 4 * h_pad {
        x = 0;
        while x < width - 4 * w_pad {
            let mut ac_sum: i32 = *ypx.offset((x << ss_hor) as isize) as i32;
            if ss_hor != 0 {
                ac_sum += *ypx.offset((x * 2 + 1) as isize) as i32;
            }
            if ss_ver != 0 {
                ac_sum += *ypx.offset(((x << ss_hor) as isize + PXSTRIDE(stride)) as isize) as i32;
                if ss_hor != 0 {
                    ac_sum +=
                        *ypx.offset(((x * 2 + 1) as isize + PXSTRIDE(stride)) as isize) as i32;
                }
            }
            *ac.offset(x as isize) =
                (ac_sum << 1 + (ss_ver == 0) as i32 + (ss_hor == 0) as i32) as i16;
            x += 1;
        }
        while x < width {
            *ac.offset(x as isize) = *ac.offset((x - 1) as isize);
            x += 1;
        }
        ac = ac.offset(width as isize);
        ypx = ypx.offset((PXSTRIDE(stride) << ss_ver) as isize);
        y += 1;
    }
    while y < height {
        memcpy(
            ac as *mut core::ffi::c_void,
            &raw mut *ac.offset(-width as isize) as *mut i16 as *const core::ffi::c_void,
            (width as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize),
        );
        ac = ac.offset(width as isize);
        y += 1;
    }
    let log2sz: i32 = ctz(width as u32) as i32 + ctz(height as u32) as i32;
    let mut sum: i32 = 1 << log2sz >> 1;
    ac = ac_orig;
    y = 0;
    while y < height {
        x = 0;
        while x < width {
            sum += *ac.offset(x as isize) as i32;
            x += 1;
        }
        ac = ac.offset(width as isize);
        y += 1;
    }
    sum >>= log2sz;
    ac = ac_orig;
    y = 0;
    while y < height {
        x = 0;
        while x < width {
            let fresh1 = &raw mut *ac.offset(x as isize);
            *fresh1 = (*fresh1 as i32 - sum) as i16;
            x += 1;
        }
        ac = ac.offset(width as isize);
        y += 1;
    }
}
unsafe extern "C" fn cfl_ac_420_c(
    ac: *mut i16,
    ypx: *const pixel,
    stride: isize,
    w_pad: i32,
    h_pad: i32,
    cw: i32,
    ch: i32,
) {
    cfl_ac_c(ac, ypx, stride, w_pad, h_pad, cw, ch, 1, 1);
}
unsafe extern "C" fn cfl_ac_422_c(
    ac: *mut i16,
    ypx: *const pixel,
    stride: isize,
    w_pad: i32,
    h_pad: i32,
    cw: i32,
    ch: i32,
) {
    cfl_ac_c(ac, ypx, stride, w_pad, h_pad, cw, ch, 1, 0);
}
unsafe extern "C" fn cfl_ac_444_c(
    ac: *mut i16,
    ypx: *const pixel,
    stride: isize,
    w_pad: i32,
    h_pad: i32,
    cw: i32,
    ch: i32,
) {
    cfl_ac_c(ac, ypx, stride, w_pad, h_pad, cw, ch, 0, 0);
}
unsafe extern "C" fn pal_pred_c(
    mut dst: *mut pixel,
    stride: isize,
    pal: *const pixel,
    mut idx: *const u8,
    w: i32,
    h: i32,
) {
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        while x < w {
            let fresh0 = idx;
            idx = idx.offset(1);
            let i: i32 = *fresh0 as i32;
            if (i & 0x88 != 0) as i32 as core::ffi::c_long != 0 {
                crate::platform::assertion(
                    (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"pal_pred_c\0"))
                        .as_ptr(),
                    b"ipred_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                    724,
                    b"!(i & 0x88)\0" as *const u8 as *const core::ffi::c_char,
                );
            } else {
            };
            *dst.offset((x + 0) as isize) = *pal.offset((i & 7) as isize);
            *dst.offset((x + 1) as isize) = *pal.offset((i >> 4) as isize);
            x += 2;
        }
        dst = dst.offset(PXSTRIDE(stride) as isize);
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_intra_pred_dsp_init_16bpc"
)]
#[cold]
pub unsafe extern "C" fn dav1d_intra_pred_dsp_init_16bpc(c: *mut Dav1dIntraPredDSPContext) {
    (*c).intra_pred[DC_PRED as i32 as usize] = Some(ipred_dc_c);
    (*c).intra_pred[DC_128_PRED as i32 as usize] = Some(ipred_dc_128_c);
    (*c).intra_pred[TOP_DC_PRED as i32 as usize] = Some(ipred_dc_top_c);
    (*c).intra_pred[LEFT_DC_PRED as i32 as usize] = Some(ipred_dc_left_c);
    (*c).intra_pred[HOR_PRED as i32 as usize] = Some(ipred_h_c);
    (*c).intra_pred[VERT_PRED as i32 as usize] = Some(ipred_v_c);
    (*c).intra_pred[PAETH_PRED as i32 as usize] = Some(ipred_paeth_c);
    (*c).intra_pred[SMOOTH_PRED as i32 as usize] = Some(ipred_smooth_c);
    (*c).intra_pred[SMOOTH_V_PRED as i32 as usize] = Some(ipred_smooth_v_c);
    (*c).intra_pred[SMOOTH_H_PRED as i32 as usize] = Some(ipred_smooth_h_c);
    (*c).intra_pred[Z1_PRED as i32 as usize] = Some(ipred_z1_c);
    (*c).intra_pred[Z2_PRED as i32 as usize] = Some(ipred_z2_c);
    (*c).intra_pred[Z3_PRED as i32 as usize] = Some(ipred_z3_c);
    (*c).intra_pred[FILTER_PRED as i32 as usize] = Some(ipred_filter_c);
    (*c).cfl_ac[(DAV1D_PIXEL_LAYOUT_I420 as i32 - 1) as usize] = Some(cfl_ac_420_c);
    (*c).cfl_ac[(DAV1D_PIXEL_LAYOUT_I422 as i32 - 1) as usize] = Some(cfl_ac_422_c);
    (*c).cfl_ac[(DAV1D_PIXEL_LAYOUT_I444 as i32 - 1) as usize] = Some(cfl_ac_444_c);
    (*c).cfl_pred[DC_PRED as i32 as usize] = Some(ipred_cfl_c);
    (*c).cfl_pred[DC_128_PRED as i32 as usize] = Some(ipred_cfl_128_c);
    (*c).cfl_pred[TOP_DC_PRED as i32 as usize] = Some(ipred_cfl_top_c);
    (*c).cfl_pred[LEFT_DC_PRED as i32 as usize] = Some(ipred_cfl_left_c);
    (*c).pal_pred = Some(pal_pred_c);
    #[cfg(target_arch = "aarch64")]
    crate::simd::arm::ipred::intra_pred_dsp_init_arm_16bpc(c.cast()); // dav1d-dispatch
    #[cfg(target_arch = "x86_64")]
    crate::simd::x86::ipred::intra_pred_dsp_init_x86_16bpc(c.cast()); // dav1d-dispatch
}
