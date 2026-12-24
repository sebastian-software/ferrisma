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

// Mechanically translated from upstream/dav1d/src/loopfilter_tmpl.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use super::types::*;
use crate::types::*;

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
unsafe extern "C" fn loop_filter(
    mut dst: *mut pixel,
    mut E: i32,
    mut I: i32,
    mut H: i32,
    stridea: isize,
    strideb: isize,
    wd: i32,
    bitdepth_max: i32,
) {
    let bitdepth_min_8: i32 = 32 - clz(bitdepth_max as u32) as i32 - 8;
    let F: i32 = 1 << bitdepth_min_8;
    E <<= bitdepth_min_8;
    I <<= bitdepth_min_8;
    H <<= bitdepth_min_8;
    let mut i: i32 = 0;
    while i < 4 {
        let mut p6: i32 = 0;
        let mut p5: i32 = 0;
        let mut p4: i32 = 0;
        let mut p3: i32 = 0;
        let mut p2: i32 = 0;
        let mut p1: i32 = *dst.offset((strideb * -2 as isize) as isize) as i32;
        let mut p0: i32 = *dst.offset((strideb * -1 as isize) as isize) as i32;
        let mut q0: i32 = *dst.offset((strideb * 0 as isize) as isize) as i32;
        let mut q1: i32 = *dst.offset((strideb * 1 as isize) as isize) as i32;
        let mut q2: i32 = 0;
        let mut q3: i32 = 0;
        let mut q4: i32 = 0;
        let mut q5: i32 = 0;
        let mut q6: i32 = 0;
        let mut fm: i32 = 0;
        let mut flat8out: i32 = 0;
        let mut flat8in: i32 = 0;
        fm = (abs(p1 - p0) <= I && abs(q1 - q0) <= I && abs(p0 - q0) * 2 + (abs(p1 - q1) >> 1) <= E)
            as i32;
        if wd > 4 {
            p2 = *dst.offset((strideb * -3 as isize) as isize) as i32;
            q2 = *dst.offset((strideb * 2 as isize) as isize) as i32;
            fm &= (abs(p2 - p1) <= I && abs(q2 - q1) <= I) as i32;
            if wd > 6 {
                p3 = *dst.offset((strideb * -4 as isize) as isize) as i32;
                q3 = *dst.offset((strideb * 3 as isize) as isize) as i32;
                fm &= (abs(p3 - p2) <= I && abs(q3 - q2) <= I) as i32;
            }
        }
        if !(fm == 0) {
            if wd >= 16 {
                p6 = *dst.offset((strideb * -7 as isize) as isize) as i32;
                p5 = *dst.offset((strideb * -6 as isize) as isize) as i32;
                p4 = *dst.offset((strideb * -5 as isize) as isize) as i32;
                q4 = *dst.offset((strideb * 4 as isize) as isize) as i32;
                q5 = *dst.offset((strideb * 5 as isize) as isize) as i32;
                q6 = *dst.offset((strideb * 6 as isize) as isize) as i32;
                flat8out = (abs(p6 - p0) <= F
                    && abs(p5 - p0) <= F
                    && abs(p4 - p0) <= F
                    && abs(q4 - q0) <= F
                    && abs(q5 - q0) <= F
                    && abs(q6 - q0) <= F) as i32;
            }
            if wd >= 6 {
                flat8in = (abs(p2 - p0) <= F
                    && abs(p1 - p0) <= F
                    && abs(q1 - q0) <= F
                    && abs(q2 - q0) <= F) as i32;
            }
            if wd >= 8 {
                flat8in &= (abs(p3 - p0) <= F && abs(q3 - q0) <= F) as i32;
            }
            if wd >= 16 && flat8out & flat8in != 0 {
                *dst.offset((strideb * -6 as isize) as isize) =
                    (p6 + p6 + p6 + p6 + p6 + p6 * 2 + p5 * 2 + p4 * 2 + p3 + p2 + p1 + p0 + q0 + 8
                        >> 4) as pixel;
                *dst.offset((strideb * -5 as isize) as isize) =
                    (p6 + p6 + p6 + p6 + p6 + p5 * 2 + p4 * 2 + p3 * 2 + p2 + p1 + p0 + q0 + q1 + 8
                        >> 4) as pixel;
                *dst.offset((strideb * -4 as isize) as isize) =
                    (p6 + p6 + p6 + p6 + p5 + p4 * 2 + p3 * 2 + p2 * 2 + p1 + p0 + q0 + q1 + q2 + 8
                        >> 4) as pixel;
                *dst.offset((strideb * -3 as isize) as isize) =
                    (p6 + p6 + p6 + p5 + p4 + p3 * 2 + p2 * 2 + p1 * 2 + p0 + q0 + q1 + q2 + q3 + 8
                        >> 4) as pixel;
                *dst.offset((strideb * -2 as isize) as isize) =
                    (p6 + p6 + p5 + p4 + p3 + p2 * 2 + p1 * 2 + p0 * 2 + q0 + q1 + q2 + q3 + q4 + 8
                        >> 4) as pixel;
                *dst.offset((strideb * -1 as isize) as isize) =
                    (p6 + p5 + p4 + p3 + p2 + p1 * 2 + p0 * 2 + q0 * 2 + q1 + q2 + q3 + q4 + q5 + 8
                        >> 4) as pixel;
                *dst.offset((strideb * 0 as isize) as isize) =
                    (p5 + p4 + p3 + p2 + p1 + p0 * 2 + q0 * 2 + q1 * 2 + q2 + q3 + q4 + q5 + q6 + 8
                        >> 4) as pixel;
                *dst.offset((strideb * 1 as isize) as isize) =
                    (p4 + p3 + p2 + p1 + p0 + q0 * 2 + q1 * 2 + q2 * 2 + q3 + q4 + q5 + q6 + q6 + 8
                        >> 4) as pixel;
                *dst.offset((strideb * 2 as isize) as isize) =
                    (p3 + p2 + p1 + p0 + q0 + q1 * 2 + q2 * 2 + q3 * 2 + q4 + q5 + q6 + q6 + q6 + 8
                        >> 4) as pixel;
                *dst.offset((strideb * 3 as isize) as isize) =
                    (p2 + p1 + p0 + q0 + q1 + q2 * 2 + q3 * 2 + q4 * 2 + q5 + q6 + q6 + q6 + q6 + 8
                        >> 4) as pixel;
                *dst.offset((strideb * 4 as isize) as isize) =
                    (p1 + p0 + q0 + q1 + q2 + q3 * 2 + q4 * 2 + q5 * 2 + q6 + q6 + q6 + q6 + q6 + 8
                        >> 4) as pixel;
                *dst.offset((strideb * 5 as isize) as isize) =
                    (p0 + q0 + q1 + q2 + q3 + q4 * 2 + q5 * 2 + q6 * 2 + q6 + q6 + q6 + q6 + q6 + 8
                        >> 4) as pixel;
            } else if wd >= 8 && flat8in != 0 {
                *dst.offset((strideb * -3 as isize) as isize) =
                    (p3 + p3 + p3 + 2 * p2 + p1 + p0 + q0 + 4 >> 3) as pixel;
                *dst.offset((strideb * -2 as isize) as isize) =
                    (p3 + p3 + p2 + 2 * p1 + p0 + q0 + q1 + 4 >> 3) as pixel;
                *dst.offset((strideb * -1 as isize) as isize) =
                    (p3 + p2 + p1 + 2 * p0 + q0 + q1 + q2 + 4 >> 3) as pixel;
                *dst.offset((strideb * 0 as isize) as isize) =
                    (p2 + p1 + p0 + 2 * q0 + q1 + q2 + q3 + 4 >> 3) as pixel;
                *dst.offset((strideb * 1 as isize) as isize) =
                    (p1 + p0 + q0 + 2 * q1 + q2 + q3 + q3 + 4 >> 3) as pixel;
                *dst.offset((strideb * 2 as isize) as isize) =
                    (p0 + q0 + q1 + 2 * q2 + q3 + q3 + q3 + 4 >> 3) as pixel;
            } else if wd == 6 && flat8in != 0 {
                *dst.offset((strideb * -2 as isize) as isize) =
                    (p2 + 2 * p2 + 2 * p1 + 2 * p0 + q0 + 4 >> 3) as pixel;
                *dst.offset((strideb * -1 as isize) as isize) =
                    (p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4 >> 3) as pixel;
                *dst.offset((strideb * 0 as isize) as isize) =
                    (p1 + 2 * p0 + 2 * q0 + 2 * q1 + q2 + 4 >> 3) as pixel;
                *dst.offset((strideb * 1 as isize) as isize) =
                    (p0 + 2 * q0 + 2 * q1 + 2 * q2 + q2 + 4 >> 3) as pixel;
            } else {
                let hev: i32 = (abs(p1 - p0) > H || abs(q1 - q0) > H) as i32;
                if hev != 0 {
                    let mut f: i32 = iclip(
                        p1 - q1,
                        -128 * (1 << bitdepth_min_8),
                        128 * (1 << bitdepth_min_8) - 1,
                    );
                    let mut f1: i32 = 0;
                    let mut f2: i32 = 0;
                    f = iclip(
                        3 * (q0 - p0) + f,
                        -128 * (1 << bitdepth_min_8),
                        128 * (1 << bitdepth_min_8) - 1,
                    );
                    f1 = imin(f + 4, (128 << bitdepth_min_8) - 1) >> 3;
                    f2 = imin(f + 3, (128 << bitdepth_min_8) - 1) >> 3;
                    *dst.offset((strideb * -1 as isize) as isize) =
                        iclip(p0 + f2, 0, bitdepth_max) as pixel;
                    *dst.offset((strideb * 0 as isize) as isize) =
                        iclip(q0 - f1, 0, bitdepth_max) as pixel;
                } else {
                    let mut f_0: i32 = iclip(
                        3 * (q0 - p0),
                        -128 * (1 << bitdepth_min_8),
                        128 * (1 << bitdepth_min_8) - 1,
                    );
                    let f1_0: i32 = imin(f_0 + 4, (128 << bitdepth_min_8) - 1) as i32 >> 3;
                    let f2_0: i32 = imin(f_0 + 3, (128 << bitdepth_min_8) - 1) as i32 >> 3;
                    *dst.offset((strideb * -1 as isize) as isize) =
                        iclip(p0 + f2_0, 0, bitdepth_max) as pixel;
                    *dst.offset((strideb * 0 as isize) as isize) =
                        iclip(q0 - f1_0, 0, bitdepth_max) as pixel;
                    f_0 = f1_0 + 1 >> 1;
                    *dst.offset((strideb * -2 as isize) as isize) =
                        iclip(p1 + f_0, 0, bitdepth_max) as pixel;
                    *dst.offset((strideb * 1 as isize) as isize) =
                        iclip(q1 - f_0, 0, bitdepth_max) as pixel;
                }
            }
        }
        i += 1;
        dst = dst.offset(stridea as isize);
    }
}
unsafe extern "C" fn loop_filter_h_sb128y_c(
    mut dst: *mut pixel,
    stride: isize,
    vmask: *const u32,
    mut l: *const [u8; 4],
    mut b4_stride: isize,
    mut lut: *const Av1FilterLUT,
    h: i32,
    bitdepth_max: i32,
) {
    let vm: u32 = *vmask.offset(0) | *vmask.offset(1) | *vmask.offset(2);
    let mut y: u32 = 1 as u32;
    while vm & !y.wrapping_sub(1 as u32) != 0 {
        if vm & y != 0 {
            let L: i32 = if (*l.offset(0))[0] as i32 != 0 {
                (*l.offset(0 as isize))[0] as i32
            } else {
                (*l.offset(-1 as isize))[0] as i32
            };
            if !(L == 0) {
                let H: i32 = L >> 4;
                let E: i32 = (*lut).e[L as usize] as i32;
                let I: i32 = (*lut).i[L as usize] as i32;
                let idx: i32 = if *vmask.offset(2) & y as u32 != 0 {
                    2
                } else {
                    (*vmask.offset(1) & y as u32 != 0) as i32
                };
                loop_filter(
                    dst,
                    E,
                    I,
                    H,
                    PXSTRIDE(stride),
                    1 as isize,
                    4 << idx,
                    bitdepth_max,
                );
            }
        }
        y <<= 1;
        dst = dst.offset((4 as isize * PXSTRIDE(stride)) as isize);
        l = l.offset(b4_stride as isize);
    }
}
unsafe extern "C" fn loop_filter_v_sb128y_c(
    mut dst: *mut pixel,
    stride: isize,
    vmask: *const u32,
    mut l: *const [u8; 4],
    mut b4_stride: isize,
    mut lut: *const Av1FilterLUT,
    w: i32,
    bitdepth_max: i32,
) {
    let vm: u32 = *vmask.offset(0) | *vmask.offset(1) | *vmask.offset(2);
    let mut x: u32 = 1 as u32;
    while vm & !x.wrapping_sub(1 as u32) != 0 {
        if vm & x != 0 {
            let L: i32 = if (*l.offset(0))[0] as i32 != 0 {
                (*l.offset(0 as isize))[0] as i32
            } else {
                (*l.offset(-b4_stride as isize))[0] as i32
            };
            if !(L == 0) {
                let H: i32 = L >> 4;
                let E: i32 = (*lut).e[L as usize] as i32;
                let I: i32 = (*lut).i[L as usize] as i32;
                let idx: i32 = if *vmask.offset(2) & x as u32 != 0 {
                    2
                } else {
                    (*vmask.offset(1) & x as u32 != 0) as i32
                };
                loop_filter(
                    dst,
                    E,
                    I,
                    H,
                    1 as isize,
                    PXSTRIDE(stride),
                    4 << idx,
                    bitdepth_max,
                );
            }
        }
        x <<= 1;
        dst = dst.offset(4);
        l = l.offset(1);
    }
}
unsafe extern "C" fn loop_filter_h_sb128uv_c(
    mut dst: *mut pixel,
    stride: isize,
    vmask: *const u32,
    mut l: *const [u8; 4],
    mut b4_stride: isize,
    mut lut: *const Av1FilterLUT,
    h: i32,
    bitdepth_max: i32,
) {
    let vm: u32 = *vmask.offset(0) | *vmask.offset(1);
    let mut y: u32 = 1 as u32;
    while vm & !y.wrapping_sub(1 as u32) != 0 {
        if vm & y != 0 {
            let L: i32 = if (*l.offset(0))[0] as i32 != 0 {
                (*l.offset(0 as isize))[0] as i32
            } else {
                (*l.offset(-1 as isize))[0] as i32
            };
            if !(L == 0) {
                let H: i32 = L >> 4;
                let E: i32 = (*lut).e[L as usize] as i32;
                let I: i32 = (*lut).i[L as usize] as i32;
                let idx: i32 = (*vmask.offset(1) & y as u32 != 0) as i32;
                loop_filter(
                    dst,
                    E,
                    I,
                    H,
                    PXSTRIDE(stride),
                    1 as isize,
                    4 + 2 * idx,
                    bitdepth_max,
                );
            }
        }
        y <<= 1;
        dst = dst.offset((4 as isize * PXSTRIDE(stride)) as isize);
        l = l.offset(b4_stride as isize);
    }
}
unsafe extern "C" fn loop_filter_v_sb128uv_c(
    mut dst: *mut pixel,
    stride: isize,
    vmask: *const u32,
    mut l: *const [u8; 4],
    mut b4_stride: isize,
    mut lut: *const Av1FilterLUT,
    w: i32,
    bitdepth_max: i32,
) {
    let vm: u32 = *vmask.offset(0) | *vmask.offset(1);
    let mut x: u32 = 1 as u32;
    while vm & !x.wrapping_sub(1 as u32) != 0 {
        if vm & x != 0 {
            let L: i32 = if (*l.offset(0))[0] as i32 != 0 {
                (*l.offset(0 as isize))[0] as i32
            } else {
                (*l.offset(-b4_stride as isize))[0] as i32
            };
            if !(L == 0) {
                let H: i32 = L >> 4;
                let E: i32 = (*lut).e[L as usize] as i32;
                let I: i32 = (*lut).i[L as usize] as i32;
                let idx: i32 = (*vmask.offset(1) & x as u32 != 0) as i32;
                loop_filter(
                    dst,
                    E,
                    I,
                    H,
                    1 as isize,
                    PXSTRIDE(stride),
                    4 + 2 * idx,
                    bitdepth_max,
                );
            }
        }
        x <<= 1;
        dst = dst.offset(4);
        l = l.offset(1);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_loop_filter_dsp_init_16bpc"
)]
#[cold]
pub unsafe extern "C" fn dav1d_loop_filter_dsp_init_16bpc(c: *mut Dav1dLoopFilterDSPContext) {
    (*c).loop_filter_sb[0][0] = Some(loop_filter_h_sb128y_c);
    (*c).loop_filter_sb[0][1] = Some(loop_filter_v_sb128y_c);
    (*c).loop_filter_sb[1][0] = Some(loop_filter_h_sb128uv_c);
    (*c).loop_filter_sb[1][1] = Some(loop_filter_v_sb128uv_c);
    #[cfg(target_arch = "aarch64")]
    crate::simd::arm::loopfilter::loop_filter_dsp_init_arm_16bpc(c.cast()); // dav1d-dispatch
    #[cfg(target_arch = "x86_64")]
    crate::simd::x86::loopfilter::loop_filter_dsp_init_x86_16bpc(c.cast()); // dav1d-dispatch
}
