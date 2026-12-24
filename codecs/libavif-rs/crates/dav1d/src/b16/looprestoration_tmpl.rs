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

// Mechanically translated from upstream/dav1d/src/looprestoration_tmpl.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use super::types::*;
use crate::common::tables::dav1d_sgr_x_by_x;
use crate::types::*;
use libc::memcpy;

#[inline]
unsafe extern "C" fn clz(mask: u32) -> i32 {
    return mask.leading_zeros() as i32;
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
#[inline]
unsafe extern "C" fn imax(a: i32, b: i32) -> i32 {
    return if a > b { a } else { b };
}
#[inline]
unsafe extern "C" fn umin(a: u32, b: u32) -> u32 {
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
pub const REST_UNIT_STRIDE: i32 = 390;
unsafe extern "C" fn wiener_filter_h(
    mut dst: *mut u16,
    mut left: *const [pixel; 4],
    mut src: *const pixel,
    mut fh: *const i16,
    w: i32,
    edges: LrEdgeFlags,
    bitdepth_max: i32,
) {
    let bitdepth: i32 = 32 - clz(bitdepth_max as u32) as i32;
    let round_bits_h: i32 = 3 + (bitdepth == 12) as i32 * 2;
    let rounding_off_h: i32 = 1 << round_bits_h - 1;
    let clip_limit: i32 = 1 << bitdepth + 1 + 7 - round_bits_h;
    if w < 6 {
        let mut x: i32 = 0;
        while x < w {
            let mut sum: i32 = 1 << bitdepth + 6;
            let mut i: i32 = 0;
            while i < 7 {
                let mut idx: i32 = x + i - 3;
                if idx < 0 {
                    if edges as u32 & LR_HAVE_LEFT as i32 as u32 == 0 {
                        sum += *src.offset(0) as i32 * *fh.offset(i as isize) as i32;
                    } else if !left.is_null() {
                        sum += (*left.offset(0 as isize))[(4 + idx) as usize] as i32
                            * *fh.offset(i as isize) as i32;
                    } else {
                        sum += *src.offset(idx as isize) as i32 * *fh.offset(i as isize) as i32;
                    }
                } else if idx >= w && edges as u32 & LR_HAVE_RIGHT as i32 as u32 == 0 {
                    sum += *src.offset((w - 1) as isize) as i32 * *fh.offset(i as isize) as i32;
                } else {
                    sum += *src.offset(idx as isize) as i32 * *fh.offset(i as isize) as i32;
                }
                i += 1;
            }
            sum = iclip(sum + rounding_off_h >> round_bits_h, 0, clip_limit - 1);
            *dst.offset(x as isize) = sum as u16;
            x += 1;
        }
        return;
    }
    let mut start: i32 = 3;
    if edges as u32 & LR_HAVE_LEFT as i32 as u32 == 0 {
        let mut x_0: i32 = 0;
        while x_0 < 3 {
            let mut sum_0: i32 = 1 << bitdepth + 6;
            let mut i_0: i32 = 0;
            while i_0 < 7 {
                let mut idx_0: i32 = x_0 + i_0 - 3;
                if idx_0 < 0 {
                    sum_0 += *src.offset(0) as i32 * *fh.offset(i_0 as isize) as i32;
                } else {
                    sum_0 += *src.offset(idx_0 as isize) as i32 * *fh.offset(i_0 as isize) as i32;
                }
                i_0 += 1;
            }
            sum_0 = iclip(sum_0 + rounding_off_h >> round_bits_h, 0, clip_limit - 1);
            *dst.offset(x_0 as isize) = sum_0 as u16;
            x_0 += 1;
        }
    } else if !left.is_null() {
        let mut x_1: i32 = 0;
        while x_1 < 3 {
            let mut sum_1: i32 = 1 << bitdepth + 6;
            let mut i_1: i32 = 0;
            while i_1 < 7 {
                let mut idx_1: i32 = x_1 + i_1 - 3;
                if idx_1 < 0 {
                    sum_1 += (*left.offset(0 as isize))[(4 + idx_1) as usize] as i32
                        * *fh.offset(i_1 as isize) as i32;
                } else {
                    sum_1 += *src.offset(idx_1 as isize) as i32 * *fh.offset(i_1 as isize) as i32;
                }
                i_1 += 1;
            }
            sum_1 = iclip(sum_1 + rounding_off_h >> round_bits_h, 0, clip_limit - 1);
            *dst.offset(x_1 as isize) = sum_1 as u16;
            x_1 += 1;
        }
    } else {
        start = 0;
    }
    let mut end: i32 = w - 3;
    if edges as u32 & LR_HAVE_RIGHT as i32 as u32 != 0 {
        end = w;
    }
    let mut x_2: i32 = start;
    while x_2 < end {
        let mut sum_2: i32 = 1 << bitdepth + 6;
        let mut i_2: i32 = 0;
        while i_2 < 7 {
            let mut idx_2: i32 = x_2 + i_2 - 3;
            sum_2 += *src.offset(idx_2 as isize) as i32 * *fh.offset(i_2 as isize) as i32;
            i_2 += 1;
        }
        sum_2 = iclip(sum_2 + rounding_off_h >> round_bits_h, 0, clip_limit - 1);
        *dst.offset(x_2 as isize) = sum_2 as u16;
        x_2 += 1;
    }
    let mut x_3: i32 = end;
    while x_3 < w {
        let mut sum_3: i32 = 1 << bitdepth + 6;
        let mut i_3: i32 = 0;
        while i_3 < 7 {
            let mut idx_3: i32 = x_3 + i_3 - 3;
            if idx_3 >= w {
                sum_3 += *src.offset((w - 1) as isize) as i32 * *fh.offset(i_3 as isize) as i32;
            } else {
                sum_3 += *src.offset(idx_3 as isize) as i32 * *fh.offset(i_3 as isize) as i32;
            }
            i_3 += 1;
        }
        sum_3 = iclip(sum_3 + rounding_off_h >> round_bits_h, 0, clip_limit - 1);
        *dst.offset(x_3 as isize) = sum_3 as u16;
        x_3 += 1;
    }
}
unsafe extern "C" fn wiener_filter_v(
    mut p: *mut pixel,
    mut ptrs: *mut *mut u16,
    mut fv: *const i16,
    w: i32,
    bitdepth_max: i32,
) {
    let bitdepth: i32 = 32 - clz(bitdepth_max as u32) as i32;
    let round_bits_v: i32 = 11 - (bitdepth == 12) as i32 * 2;
    let rounding_off_v: i32 = 1 << round_bits_v - 1;
    let round_offset: i32 = 1 << bitdepth + (round_bits_v - 1);
    let mut i: i32 = 0;
    while i < w {
        let mut sum: i32 = -round_offset;
        let mut k: i32 = 0;
        while k < 6 {
            sum += *(*ptrs.offset(k as isize)).offset(i as isize) as i32
                * *fv.offset(k as isize) as i32;
            k += 1;
        }
        sum += *(*ptrs.offset(5)).offset(i as isize) as i32 * *fv.offset(6) as i32;
        *p.offset(i as isize) =
            iclip(sum + rounding_off_v >> round_bits_v, 0, bitdepth_max) as pixel;
        i += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < 5 {
        let fresh8 = &raw mut *ptrs.offset(i_0 as isize);
        *fresh8 = *ptrs.offset((i_0 + 1) as isize);
        i_0 += 1;
    }
}
unsafe extern "C" fn wiener_filter_hv(
    mut p: *mut pixel,
    mut ptrs: *mut *mut u16,
    mut left: *const [pixel; 4],
    mut src: *const pixel,
    mut filter: *const [i16; 8],
    w: i32,
    edges: LrEdgeFlags,
    bitdepth_max: i32,
) {
    let bitdepth: i32 = 32 - clz(bitdepth_max as u32) as i32;
    let round_bits_v: i32 = 11 - (bitdepth == 12) as i32 * 2;
    let rounding_off_v: i32 = 1 << round_bits_v - 1;
    let round_offset: i32 = 1 << bitdepth + (round_bits_v - 1);
    let mut fh: *const i16 = (*filter.offset(0)).as_ptr();
    let mut fv: *const i16 = (*filter.offset(1)).as_ptr();
    let mut tmp: [u16; 390] = [0; 390];
    wiener_filter_h(
        tmp.as_mut_ptr(),
        left,
        src,
        fh as *const i16,
        w,
        edges,
        bitdepth_max,
    );
    let mut i: i32 = 0;
    while i < w {
        let mut sum: i32 = -round_offset;
        let mut k: i32 = 0;
        while k < 6 {
            sum += *(*ptrs.offset(k as isize)).offset(i as isize) as i32
                * *fv.offset(k as isize) as i32;
            k += 1;
        }
        sum += tmp[i as usize] as i32 * *fv.offset(6) as i32;
        *p.offset(i as isize) =
            iclip(sum + rounding_off_v >> round_bits_v, 0, bitdepth_max) as pixel;
        i += 1;
    }
    memcpy(
        *ptrs.offset(6) as *mut core::ffi::c_void,
        tmp.as_mut_ptr() as *const core::ffi::c_void,
        (::core::mem::size_of::<u16>() as usize).wrapping_mul(REST_UNIT_STRIDE as usize),
    );
    let mut i_0: i32 = 0;
    while i_0 < 6 {
        let fresh9 = &raw mut *ptrs.offset(i_0 as isize);
        *fresh9 = *ptrs.offset((i_0 + 1) as isize);
        i_0 += 1;
    }
    let fresh10 = &raw mut *ptrs.offset(6);
    *fresh10 = *ptrs.offset(0);
}
unsafe extern "C" fn wiener_c(
    mut p: *mut pixel,
    stride: isize,
    mut left: *const [pixel; 4],
    mut lpf: *const pixel,
    w: i32,
    mut h: i32,
    params: *const LooprestorationParams,
    edges: LrEdgeFlags,
    bitdepth_max: i32,
) {
    let mut current_block: u64;
    let mut hor: [u16; 2340] = [0; 2340];
    let mut ptrs: [*mut u16; 7] = [0 as *mut u16; 7];
    let mut rows: [*mut u16; 6] = [0 as *mut u16; 6];
    let mut i: i32 = 0;
    while i < 6 {
        rows[i as usize] =
            &raw mut *hor.as_mut_ptr().offset((i * REST_UNIT_STRIDE) as isize) as *mut u16;
        i += 1;
    }
    let filter: *const [i16; 8] = ((*params).filter).as_ptr() as *const [i16; 8];
    let mut fh: *const i16 = ((*params).filter[0]).as_ptr();
    let mut fv: *const i16 = ((*params).filter[1]).as_ptr();
    let mut lpf_bottom: *const pixel = lpf.offset((6 as isize * PXSTRIDE(stride)) as isize);
    let mut src: *const pixel = p;
    if edges as u32 & LR_HAVE_TOP as i32 as u32 != 0 {
        ptrs[0] = rows[0];
        ptrs[1] = rows[0];
        ptrs[2] = rows[1];
        ptrs[3] = rows[2];
        ptrs[4] = rows[2];
        ptrs[5] = rows[2];
        wiener_filter_h(
            rows[0],
            0 as *const [pixel; 4],
            lpf,
            fh as *const i16,
            w,
            edges,
            bitdepth_max,
        );
        lpf = lpf.offset(PXSTRIDE(stride) as isize);
        wiener_filter_h(
            rows[1],
            0 as *const [pixel; 4],
            lpf,
            fh as *const i16,
            w,
            edges,
            bitdepth_max,
        );
        wiener_filter_h(rows[2], left, src, fh as *const i16, w, edges, bitdepth_max);
        left = left.offset(1);
        src = src.offset(PXSTRIDE(stride) as isize);
        h -= 1;
        if h <= 0 {
            current_block = 0;
        } else {
            ptrs[5] = rows[3];
            ptrs[4] = ptrs[5];
            wiener_filter_h(rows[3], left, src, fh as *const i16, w, edges, bitdepth_max);
            left = left.offset(1);
            src = src.offset(PXSTRIDE(stride) as isize);
            h -= 1;
            if h <= 0 {
                current_block = 1;
            } else {
                ptrs[5] = rows[4];
                wiener_filter_h(rows[4], left, src, fh as *const i16, w, edges, bitdepth_max);
                left = left.offset(1);
                src = src.offset(PXSTRIDE(stride) as isize);
                h -= 1;
                if h <= 0 {
                    current_block = 2;
                } else {
                    current_block = 3;
                }
            }
        }
    } else {
        ptrs[0] = rows[0];
        ptrs[1] = rows[0];
        ptrs[2] = rows[0];
        ptrs[3] = rows[0];
        ptrs[4] = rows[0];
        ptrs[5] = rows[0];
        wiener_filter_h(rows[0], left, src, fh as *const i16, w, edges, bitdepth_max);
        left = left.offset(1);
        src = src.offset(PXSTRIDE(stride) as isize);
        h -= 1;
        if h <= 0 {
            current_block = 0;
        } else {
            ptrs[5] = rows[1];
            ptrs[4] = ptrs[5];
            wiener_filter_h(rows[1], left, src, fh as *const i16, w, edges, bitdepth_max);
            left = left.offset(1);
            src = src.offset(PXSTRIDE(stride) as isize);
            h -= 1;
            if h <= 0 {
                current_block = 1;
            } else {
                ptrs[5] = rows[2];
                wiener_filter_h(rows[2], left, src, fh as *const i16, w, edges, bitdepth_max);
                left = left.offset(1);
                src = src.offset(PXSTRIDE(stride) as isize);
                h -= 1;
                if h <= 0 {
                    current_block = 2;
                } else {
                    ptrs[6] = rows[3];
                    wiener_filter_hv(
                        p,
                        ptrs.as_mut_ptr(),
                        left,
                        src,
                        filter as *const [i16; 8],
                        w,
                        edges,
                        bitdepth_max,
                    );
                    left = left.offset(1);
                    src = src.offset(PXSTRIDE(stride) as isize);
                    p = p.offset(PXSTRIDE(stride) as isize);
                    h -= 1;
                    if h <= 0 {
                        current_block = 2;
                    } else {
                        ptrs[6] = rows[4];
                        wiener_filter_hv(
                            p,
                            ptrs.as_mut_ptr(),
                            left,
                            src,
                            filter as *const [i16; 8],
                            w,
                            edges,
                            bitdepth_max,
                        );
                        left = left.offset(1);
                        src = src.offset(PXSTRIDE(stride) as isize);
                        p = p.offset(PXSTRIDE(stride) as isize);
                        h -= 1;
                        if h <= 0 {
                            current_block = 2;
                        } else {
                            current_block = 3;
                        }
                    }
                }
            }
        }
    }
    match current_block {
        3 => {
            ptrs[6] = (ptrs[5]).offset(REST_UNIT_STRIDE as isize);
            loop {
                wiener_filter_hv(
                    p,
                    ptrs.as_mut_ptr(),
                    left,
                    src,
                    filter as *const [i16; 8],
                    w,
                    edges,
                    bitdepth_max,
                );
                left = left.offset(1);
                src = src.offset(PXSTRIDE(stride) as isize);
                p = p.offset(PXSTRIDE(stride) as isize);
                h -= 1;
                if !(h > 0) {
                    break;
                }
            }
            if edges as u32 & LR_HAVE_BOTTOM as i32 as u32 == 0 {
                current_block = 2;
            } else {
                wiener_filter_hv(
                    p,
                    ptrs.as_mut_ptr(),
                    0 as *const [pixel; 4],
                    lpf_bottom,
                    filter as *const [i16; 8],
                    w,
                    edges,
                    bitdepth_max,
                );
                lpf_bottom = lpf_bottom.offset(PXSTRIDE(stride) as isize);
                p = p.offset(PXSTRIDE(stride) as isize);
                wiener_filter_hv(
                    p,
                    ptrs.as_mut_ptr(),
                    0 as *const [pixel; 4],
                    lpf_bottom,
                    filter as *const [i16; 8],
                    w,
                    edges,
                    bitdepth_max,
                );
                p = p.offset(PXSTRIDE(stride) as isize);
                current_block = 0;
            }
        }
        _ => {}
    }
    match current_block {
        2 => {
            wiener_filter_v(p, ptrs.as_mut_ptr(), fv as *const i16, w, bitdepth_max);
            p = p.offset(PXSTRIDE(stride) as isize);
            current_block = 1;
        }
        _ => {}
    }
    match current_block {
        1 => {
            wiener_filter_v(p, ptrs.as_mut_ptr(), fv as *const i16, w, bitdepth_max);
            p = p.offset(PXSTRIDE(stride) as isize);
        }
        _ => {}
    }
    wiener_filter_v(p, ptrs.as_mut_ptr(), fv as *const i16, w, bitdepth_max);
}
#[inline(never)]
unsafe extern "C" fn rotate(
    mut sumsq_ptrs: *mut *mut i32,
    mut sum_ptrs: *mut *mut coef,
    mut n: i32,
) {
    let mut tmp32: *mut i32 = *sumsq_ptrs.offset(0);
    let mut tmpc: *mut coef = *sum_ptrs.offset(0);
    let mut i: i32 = 0;
    while i < n - 1 {
        let fresh0 = &raw mut *sumsq_ptrs.offset(i as isize);
        *fresh0 = *sumsq_ptrs.offset((i + 1) as isize);
        let fresh1 = &raw mut *sum_ptrs.offset(i as isize);
        *fresh1 = *sum_ptrs.offset((i + 1) as isize);
        i += 1;
    }
    let fresh2 = &raw mut *sumsq_ptrs.offset((n - 1) as isize);
    *fresh2 = tmp32;
    let fresh3 = &raw mut *sum_ptrs.offset((n - 1) as isize);
    *fresh3 = tmpc;
}
#[inline(never)]
unsafe extern "C" fn rotate5_x2(mut sumsq_ptrs: *mut *mut i32, mut sum_ptrs: *mut *mut coef) {
    let mut tmp32: [*mut i32; 2] = [0 as *mut i32; 2];
    let mut tmpc: [*mut coef; 2] = [0 as *mut coef; 2];
    let mut i: i32 = 0;
    while i < 2 {
        tmp32[i as usize] = *sumsq_ptrs.offset(i as isize);
        tmpc[i as usize] = *sum_ptrs.offset(i as isize);
        i += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < 3 {
        let fresh4 = &raw mut *sumsq_ptrs.offset(i_0 as isize);
        *fresh4 = *sumsq_ptrs.offset((i_0 + 2) as isize);
        let fresh5 = &raw mut *sum_ptrs.offset(i_0 as isize);
        *fresh5 = *sum_ptrs.offset((i_0 + 2) as isize);
        i_0 += 1;
    }
    let mut i_1: i32 = 0;
    while i_1 < 2 {
        let fresh6 = &raw mut *sumsq_ptrs.offset((3 + i_1) as isize);
        *fresh6 = tmp32[i_1 as usize];
        let fresh7 = &raw mut *sum_ptrs.offset((3 + i_1) as isize);
        *fresh7 = tmpc[i_1 as usize];
        i_1 += 1;
    }
}
#[inline(never)]
unsafe extern "C" fn sgr_box3_row_h(
    mut sumsq: *mut i32,
    mut sum: *mut coef,
    mut left: *const [pixel; 4],
    mut src: *const pixel,
    w: i32,
    edges: LrEdgeFlags,
) {
    sumsq = sumsq.offset(1);
    sum = sum.offset(1);
    let mut a: i32 = if edges as u32 & LR_HAVE_LEFT as i32 as u32 != 0 {
        if !left.is_null() {
            (*left.offset(0))[2] as i32
        } else {
            *src.offset(-2 as isize) as i32
        }
    } else {
        *src.offset(0) as i32
    };
    let mut b: i32 = if edges as u32 & LR_HAVE_LEFT as i32 as u32 != 0 {
        if !left.is_null() {
            (*left.offset(0))[3] as i32
        } else {
            *src.offset(-1 as isize) as i32
        }
    } else {
        *src.offset(0) as i32
    };
    let mut x: i32 = -1;
    while x < w + 1 {
        let mut c: i32 = if (x + 1) < w || edges as u32 & LR_HAVE_RIGHT as i32 as u32 != 0 {
            *src.offset((x + 1) as isize) as i32
        } else {
            *src.offset((w - 1) as isize) as i32
        };
        *sum.offset(x as isize) = (a + b + c) as coef;
        *sumsq.offset(x as isize) = (a * a + b * b + c * c) as i32;
        a = b;
        b = c;
        x += 1;
    }
}
#[inline(never)]
unsafe extern "C" fn sgr_box5_row_h(
    mut sumsq: *mut i32,
    mut sum: *mut coef,
    mut left: *const [pixel; 4],
    mut src: *const pixel,
    w: i32,
    edges: LrEdgeFlags,
) {
    sumsq = sumsq.offset(1);
    sum = sum.offset(1);
    let mut a: i32 = if edges as u32 & LR_HAVE_LEFT as i32 as u32 != 0 {
        if !left.is_null() {
            (*left.offset(0))[1] as i32
        } else {
            *src.offset(-3 as isize) as i32
        }
    } else {
        *src.offset(0) as i32
    };
    let mut b: i32 = if edges as u32 & LR_HAVE_LEFT as i32 as u32 != 0 {
        if !left.is_null() {
            (*left.offset(0))[2] as i32
        } else {
            *src.offset(-2 as isize) as i32
        }
    } else {
        *src.offset(0) as i32
    };
    let mut c: i32 = if edges as u32 & LR_HAVE_LEFT as i32 as u32 != 0 {
        if !left.is_null() {
            (*left.offset(0))[3] as i32
        } else {
            *src.offset(-1 as isize) as i32
        }
    } else {
        *src.offset(0) as i32
    };
    let mut d: i32 = *src.offset(0) as i32;
    let mut x: i32 = -1;
    while x < w + 1 {
        let mut e: i32 = if (x + 2) < w || edges as u32 & LR_HAVE_RIGHT as i32 as u32 != 0 {
            *src.offset((x + 2) as isize) as i32
        } else {
            *src.offset((w - 1) as isize) as i32
        };
        *sum.offset(x as isize) = (a + b + c + d + e) as coef;
        *sumsq.offset(x as isize) = (a * a + b * b + c * c + d * d + e * e) as i32;
        a = b;
        b = c;
        c = d;
        d = e;
        x += 1;
    }
}
unsafe extern "C" fn sgr_box35_row_h(
    mut sumsq3: *mut i32,
    mut sum3: *mut coef,
    mut sumsq5: *mut i32,
    mut sum5: *mut coef,
    mut left: *const [pixel; 4],
    mut src: *const pixel,
    w: i32,
    edges: LrEdgeFlags,
) {
    sgr_box3_row_h(sumsq3, sum3, left, src, w, edges);
    sgr_box5_row_h(sumsq5, sum5, left, src, w, edges);
}
#[inline(never)]
unsafe extern "C" fn sgr_box3_row_v(
    mut sumsq: *mut *mut i32,
    mut sum: *mut *mut coef,
    mut sumsq_out: *mut i32,
    mut sum_out: *mut coef,
    w: i32,
) {
    let mut x: i32 = 0;
    while x < w + 2 {
        let mut sq_a: i32 = *(*sumsq.offset(0)).offset(x as isize);
        let mut sq_b: i32 = *(*sumsq.offset(1)).offset(x as isize);
        let mut sq_c: i32 = *(*sumsq.offset(2)).offset(x as isize);
        let mut s_a: i32 = *(*sum.offset(0)).offset(x as isize);
        let mut s_b: i32 = *(*sum.offset(1)).offset(x as isize);
        let mut s_c: i32 = *(*sum.offset(2)).offset(x as isize);
        *sumsq_out.offset(x as isize) = (sq_a + sq_b + sq_c) as i32;
        *sum_out.offset(x as isize) = (s_a + s_b + s_c) as coef;
        x += 1;
    }
}
#[inline(never)]
unsafe extern "C" fn sgr_box5_row_v(
    mut sumsq: *mut *mut i32,
    mut sum: *mut *mut coef,
    mut sumsq_out: *mut i32,
    mut sum_out: *mut coef,
    w: i32,
) {
    let mut x: i32 = 0;
    while x < w + 2 {
        let mut sq_a: i32 = *(*sumsq.offset(0)).offset(x as isize);
        let mut sq_b: i32 = *(*sumsq.offset(1)).offset(x as isize);
        let mut sq_c: i32 = *(*sumsq.offset(2)).offset(x as isize);
        let mut sq_d: i32 = *(*sumsq.offset(3)).offset(x as isize);
        let mut sq_e: i32 = *(*sumsq.offset(4)).offset(x as isize);
        let mut s_a: i32 = *(*sum.offset(0)).offset(x as isize);
        let mut s_b: i32 = *(*sum.offset(1)).offset(x as isize);
        let mut s_c: i32 = *(*sum.offset(2)).offset(x as isize);
        let mut s_d: i32 = *(*sum.offset(3)).offset(x as isize);
        let mut s_e: i32 = *(*sum.offset(4)).offset(x as isize);
        *sumsq_out.offset(x as isize) = (sq_a + sq_b + sq_c + sq_d + sq_e) as i32;
        *sum_out.offset(x as isize) = (s_a + s_b + s_c + s_d + s_e) as coef;
        x += 1;
    }
}
#[inline(never)]
unsafe extern "C" fn sgr_calc_row_ab(
    mut AA: *mut i32,
    mut BB: *mut coef,
    mut w: i32,
    mut s: i32,
    mut bitdepth_max: i32,
    mut n: i32,
    mut sgr_one_by_x: i32,
) {
    let bitdepth_min_8: i32 = 32 - clz(bitdepth_max as u32) as i32 - 8;
    let mut i: i32 = 0;
    while i < w + 2 {
        let a: i32 = *AA.offset(i as isize) + (1 << 2 * bitdepth_min_8 >> 1) >> 2 * bitdepth_min_8;
        let b: i32 = *BB.offset(i as isize) + (1 << bitdepth_min_8 >> 1) >> bitdepth_min_8;
        let p: u32 = imax(a * n - b * b, 0) as u32;
        let z: u32 = p.wrapping_mul(s as u32).wrapping_add((1 << 19) as u32) >> 20;
        let x: u32 = dav1d_sgr_x_by_x.0[umin(z, 255 as u32) as usize] as u32;
        *AA.offset(i as isize) = (x
            .wrapping_mul(*BB.offset(i as isize) as u32)
            .wrapping_mul(sgr_one_by_x as u32)
            .wrapping_add((1 << 11) as u32)
            >> 12) as i32;
        *BB.offset(i as isize) = x as coef;
        i += 1;
    }
}
unsafe extern "C" fn sgr_box3_vert(
    mut sumsq: *mut *mut i32,
    mut sum: *mut *mut coef,
    mut sumsq_out: *mut i32,
    mut sum_out: *mut coef,
    w: i32,
    s: i32,
    bitdepth_max: i32,
) {
    sgr_box3_row_v(sumsq, sum, sumsq_out, sum_out, w);
    sgr_calc_row_ab(sumsq_out, sum_out, w, s, bitdepth_max, 9, 455);
    rotate(sumsq, sum, 3);
}
unsafe extern "C" fn sgr_box5_vert(
    mut sumsq: *mut *mut i32,
    mut sum: *mut *mut coef,
    mut sumsq_out: *mut i32,
    mut sum_out: *mut coef,
    w: i32,
    s: i32,
    bitdepth_max: i32,
) {
    sgr_box5_row_v(sumsq, sum, sumsq_out, sum_out, w);
    sgr_calc_row_ab(sumsq_out, sum_out, w, s, bitdepth_max, 25, 164);
    rotate5_x2(sumsq, sum);
}
unsafe extern "C" fn sgr_box3_hv(
    mut sumsq: *mut *mut i32,
    mut sum: *mut *mut coef,
    mut AA: *mut i32,
    mut BB: *mut coef,
    mut left: *const [pixel; 4],
    mut src: *const pixel,
    w: i32,
    s: i32,
    edges: LrEdgeFlags,
    bitdepth_max: i32,
) {
    sgr_box3_row_h(*sumsq.offset(2), *sum.offset(2), left, src, w, edges);
    sgr_box3_vert(sumsq, sum, AA, BB, w, s, bitdepth_max);
}
#[inline(never)]
unsafe extern "C" fn sgr_finish_filter_row1(
    mut tmp: *mut coef,
    mut src: *const pixel,
    mut A_ptrs: *mut *mut i32,
    mut B_ptrs: *mut *mut coef,
    w: i32,
) {
    let mut i: i32 = 0;
    while i < w {
        let a: i32 = (*(*B_ptrs.offset(1)).offset((i + 1) as isize)
            + *(*B_ptrs.offset(1)).offset((i + 1 - 1) as isize)
            + *(*B_ptrs.offset(1)).offset((i + 1 + 1) as isize)
            + *(*B_ptrs.offset(0)).offset((i + 1) as isize)
            + *(*B_ptrs.offset(2)).offset((i + 1) as isize))
            * 4
            + (*(*B_ptrs.offset(0)).offset((i + 1 - 1) as isize)
                + *(*B_ptrs.offset(2)).offset((i + 1 - 1) as isize)
                + *(*B_ptrs.offset(0)).offset((i + 1 + 1) as isize)
                + *(*B_ptrs.offset(2)).offset((i + 1 + 1) as isize))
                * 3;
        let b: i32 = (*(*A_ptrs.offset(1)).offset((i + 1) as isize)
            + *(*A_ptrs.offset(1)).offset((i + 1 - 1) as isize)
            + *(*A_ptrs.offset(1)).offset((i + 1 + 1) as isize)
            + *(*A_ptrs.offset(0)).offset((i + 1) as isize)
            + *(*A_ptrs.offset(2)).offset((i + 1) as isize))
            * 4
            + (*(*A_ptrs.offset(0)).offset((i + 1 - 1) as isize)
                + *(*A_ptrs.offset(2)).offset((i + 1 - 1) as isize)
                + *(*A_ptrs.offset(0)).offset((i + 1 + 1) as isize)
                + *(*A_ptrs.offset(2)).offset((i + 1 + 1) as isize))
                * 3;
        *tmp.offset(i as isize) = (b - a * *src.offset(i as isize) as i32 + (1 << 8) >> 9) as coef;
        i += 1;
    }
}
pub const FILTER_OUT_STRIDE: i32 = 384;
#[inline(never)]
unsafe extern "C" fn sgr_finish_filter2(
    mut tmp: *mut coef,
    mut src: *const pixel,
    src_stride: isize,
    mut A_ptrs: *mut *mut i32,
    mut B_ptrs: *mut *mut coef,
    w: i32,
    h: i32,
) {
    let mut i: i32 = 0;
    while i < w {
        let a: i32 = (*(*B_ptrs.offset(0)).offset((i + 1) as isize)
            + *(*B_ptrs.offset(1)).offset((i + 1) as isize))
            * 6
            + (*(*B_ptrs.offset(0)).offset((i + 1 - 1) as isize)
                + *(*B_ptrs.offset(1)).offset((i + 1 - 1) as isize)
                + *(*B_ptrs.offset(0)).offset((i + 1 + 1) as isize)
                + *(*B_ptrs.offset(1)).offset((i + 1 + 1) as isize))
                * 5;
        let b: i32 = (*(*A_ptrs.offset(0)).offset((i + 1) as isize)
            + *(*A_ptrs.offset(1)).offset((i + 1) as isize))
            * 6
            + (*(*A_ptrs.offset(0)).offset((i + 1 - 1) as isize)
                + *(*A_ptrs.offset(1)).offset((i + 1 - 1) as isize)
                + *(*A_ptrs.offset(0)).offset((i + 1 + 1) as isize)
                + *(*A_ptrs.offset(1)).offset((i + 1 + 1) as isize))
                * 5;
        *tmp.offset(i as isize) = (b - a * *src.offset(i as isize) as i32 + (1 << 8) >> 9) as coef;
        i += 1;
    }
    if h <= 1 {
        return;
    }
    tmp = tmp.offset(FILTER_OUT_STRIDE as isize);
    src = src.offset(PXSTRIDE(src_stride) as isize);
    let mut A: *const i32 = &raw mut *(*A_ptrs.offset(1)).offset(1) as *mut i32;
    let mut B: *const coef = &raw mut *(*B_ptrs.offset(1)).offset(1) as *mut coef;
    let mut i_0: i32 = 0;
    while i_0 < w {
        let a_0: i32 = *B.offset(i_0 as isize) * 6
            + (*B.offset((i_0 - 1) as isize) + *B.offset((i_0 + 1) as isize)) * 5;
        let b_0: i32 = *A.offset(i_0 as isize) * 6
            + (*A.offset((i_0 - 1) as isize) + *A.offset((i_0 + 1) as isize)) * 5;
        *tmp.offset(i_0 as isize) =
            (b_0 - a_0 * *src.offset(i_0 as isize) as i32 + (1 << 7) >> 8) as coef;
        i_0 += 1;
    }
}
#[inline(never)]
unsafe extern "C" fn sgr_weighted_row1(
    mut dst: *mut pixel,
    mut t1: *const coef,
    w: i32,
    w1: i32,
    bitdepth_max: i32,
) {
    let mut i: i32 = 0;
    while i < w {
        let v: i32 = w1 * *t1.offset(i as isize);
        *dst.offset(i as isize) = iclip(
            *dst.offset(i as isize) as i32 + (v + (1 << 10) >> 11),
            0,
            bitdepth_max,
        ) as pixel;
        i += 1;
    }
}
#[inline(never)]
unsafe extern "C" fn sgr_weighted2(
    mut dst: *mut pixel,
    dst_stride: isize,
    mut t1: *const coef,
    mut t2: *const coef,
    w: i32,
    h: i32,
    w0: i32,
    w1: i32,
    bitdepth_max: i32,
) {
    let mut j: i32 = 0;
    while j < h {
        let mut i: i32 = 0;
        while i < w {
            let v: i32 = w0 * *t1.offset(i as isize) + w1 * *t2.offset(i as isize);
            *dst.offset(i as isize) = iclip(
                *dst.offset(i as isize) as i32 + (v + (1 << 10) >> 11),
                0,
                bitdepth_max,
            ) as pixel;
            i += 1;
        }
        dst = dst.offset(PXSTRIDE(dst_stride) as isize);
        t1 = t1.offset(FILTER_OUT_STRIDE as isize);
        t2 = t2.offset(FILTER_OUT_STRIDE as isize);
        j += 1;
    }
}
#[inline(never)]
unsafe extern "C" fn sgr_finish1(
    mut dst: *mut *mut pixel,
    stride: isize,
    mut A_ptrs: *mut *mut i32,
    mut B_ptrs: *mut *mut coef,
    w: i32,
    w1: i32,
    bitdepth_max: i32,
) {
    let mut tmp: crate::platform::Aligned16<[coef; 384]> = crate::platform::Aligned16([0; 384]);
    sgr_finish_filter_row1(tmp.0.as_mut_ptr(), *dst, A_ptrs, B_ptrs, w);
    sgr_weighted_row1(*dst, tmp.0.as_mut_ptr(), w, w1, bitdepth_max);
    *dst = (*dst).offset(PXSTRIDE(stride) as isize);
    rotate(A_ptrs, B_ptrs, 3);
}
#[inline(never)]
unsafe extern "C" fn sgr_finish2(
    mut dst: *mut *mut pixel,
    stride: isize,
    mut A_ptrs: *mut *mut i32,
    mut B_ptrs: *mut *mut coef,
    w: i32,
    h: i32,
    w1: i32,
    bitdepth_max: i32,
) {
    let mut tmp: crate::platform::Aligned16<[coef; 768]> = crate::platform::Aligned16([0; 768]);
    sgr_finish_filter2(tmp.0.as_mut_ptr(), *dst, stride, A_ptrs, B_ptrs, w, h);
    sgr_weighted_row1(*dst, tmp.0.as_mut_ptr(), w, w1, bitdepth_max);
    *dst = (*dst).offset(PXSTRIDE(stride) as isize);
    if h > 1 {
        sgr_weighted_row1(
            *dst,
            tmp.0.as_mut_ptr().offset(FILTER_OUT_STRIDE as isize),
            w,
            w1,
            bitdepth_max,
        );
        *dst = (*dst).offset(PXSTRIDE(stride) as isize);
    }
    rotate(A_ptrs, B_ptrs, 2);
}
#[inline(never)]
unsafe extern "C" fn sgr_finish_mix(
    mut dst: *mut *mut pixel,
    stride: isize,
    mut A5_ptrs: *mut *mut i32,
    mut B5_ptrs: *mut *mut coef,
    mut A3_ptrs: *mut *mut i32,
    mut B3_ptrs: *mut *mut coef,
    w: i32,
    h: i32,
    w0: i32,
    w1: i32,
    bitdepth_max: i32,
) {
    let mut tmp5: crate::platform::Aligned16<[coef; 768]> = crate::platform::Aligned16([0; 768]);
    let mut tmp3: crate::platform::Aligned16<[coef; 768]> = crate::platform::Aligned16([0; 768]);
    sgr_finish_filter2(tmp5.0.as_mut_ptr(), *dst, stride, A5_ptrs, B5_ptrs, w, h);
    sgr_finish_filter_row1(tmp3.0.as_mut_ptr(), *dst, A3_ptrs, B3_ptrs, w);
    if h > 1 {
        sgr_finish_filter_row1(
            tmp3.0.as_mut_ptr().offset(FILTER_OUT_STRIDE as isize),
            (*dst).offset(PXSTRIDE(stride) as isize),
            &raw mut *A3_ptrs.offset(1),
            &raw mut *B3_ptrs.offset(1),
            w,
        );
    }
    sgr_weighted2(
        *dst,
        stride,
        tmp5.0.as_mut_ptr(),
        tmp3.0.as_mut_ptr(),
        w,
        h,
        w0,
        w1,
        bitdepth_max,
    );
    *dst = (*dst).offset((h as isize * PXSTRIDE(stride)) as isize);
    rotate(A5_ptrs, B5_ptrs, 2);
    rotate(A3_ptrs, B3_ptrs, 4);
}
unsafe extern "C" fn sgr_3x3_c(
    mut dst: *mut pixel,
    stride: isize,
    mut left: *const [pixel; 4],
    mut lpf: *const pixel,
    w: i32,
    mut h: i32,
    params: *const LooprestorationParams,
    edges: LrEdgeFlags,
    bitdepth_max: i32,
) {
    let mut current_block: u64;
    let mut sumsq_buf: crate::platform::Aligned16<[i32; 1216]> =
        crate::platform::Aligned16([0; 1216]);
    let mut sum_buf: crate::platform::Aligned16<[coef; 1216]> =
        crate::platform::Aligned16([0; 1216]);
    let mut sumsq_ptrs: [*mut i32; 3] = [0 as *mut i32; 3];
    let mut sumsq_rows: [*mut i32; 3] = [0 as *mut i32; 3];
    let mut sum_ptrs: [*mut coef; 3] = [0 as *mut coef; 3];
    let mut sum_rows: [*mut coef; 3] = [0 as *mut coef; 3];
    let mut i: i32 = 0;
    while i < 3 {
        sumsq_rows[i as usize] =
            &raw mut *sumsq_buf.0.as_mut_ptr().offset((i * BUF_STRIDE) as isize) as *mut i32;
        sum_rows[i as usize] =
            &raw mut *sum_buf.0.as_mut_ptr().offset((i * BUF_STRIDE) as isize) as *mut coef;
        i += 1;
    }
    let mut A_buf: crate::platform::Aligned16<[i32; 1216]> = crate::platform::Aligned16([0; 1216]);
    let mut B_buf: crate::platform::Aligned16<[coef; 1216]> = crate::platform::Aligned16([0; 1216]);
    let mut A_ptrs: [*mut i32; 3] = [0 as *mut i32; 3];
    let mut B_ptrs: [*mut coef; 3] = [0 as *mut coef; 3];
    let mut i_0: i32 = 0;
    while i_0 < 3 {
        A_ptrs[i_0 as usize] =
            &raw mut *A_buf.0.as_mut_ptr().offset((i_0 * BUF_STRIDE) as isize) as *mut i32;
        B_ptrs[i_0 as usize] =
            &raw mut *B_buf.0.as_mut_ptr().offset((i_0 * BUF_STRIDE) as isize) as *mut coef;
        i_0 += 1;
    }
    let mut src: *const pixel = dst;
    let mut lpf_bottom: *const pixel = lpf.offset((6 as isize * PXSTRIDE(stride)) as isize);
    if edges as u32 & LR_HAVE_TOP as i32 as u32 != 0 {
        sumsq_ptrs[0] = sumsq_rows[0];
        sumsq_ptrs[1] = sumsq_rows[1];
        sumsq_ptrs[2] = sumsq_rows[2];
        sum_ptrs[0] = sum_rows[0];
        sum_ptrs[1] = sum_rows[1];
        sum_ptrs[2] = sum_rows[2];
        sgr_box3_row_h(
            sumsq_rows[0],
            sum_rows[0],
            0 as *const [pixel; 4],
            lpf,
            w,
            edges,
        );
        lpf = lpf.offset(PXSTRIDE(stride) as isize);
        sgr_box3_row_h(
            sumsq_rows[1],
            sum_rows[1],
            0 as *const [pixel; 4],
            lpf,
            w,
            edges,
        );
        sgr_box3_hv(
            sumsq_ptrs.as_mut_ptr(),
            sum_ptrs.as_mut_ptr(),
            A_ptrs[2],
            B_ptrs[2],
            left,
            src,
            w,
            (*params).sgr.s1 as i32,
            edges,
            bitdepth_max,
        );
        left = left.offset(1);
        src = src.offset(PXSTRIDE(stride) as isize);
        rotate(A_ptrs.as_mut_ptr(), B_ptrs.as_mut_ptr(), 3);
        h -= 1;
        if h <= 0 {
            current_block = 4;
        } else {
            sgr_box3_hv(
                sumsq_ptrs.as_mut_ptr(),
                sum_ptrs.as_mut_ptr(),
                A_ptrs[2],
                B_ptrs[2],
                left,
                src,
                w,
                (*params).sgr.s1 as i32,
                edges,
                bitdepth_max,
            );
            left = left.offset(1);
            src = src.offset(PXSTRIDE(stride) as isize);
            rotate(A_ptrs.as_mut_ptr(), B_ptrs.as_mut_ptr(), 3);
            h -= 1;
            if h <= 0 {
                current_block = 5;
            } else {
                current_block = 6;
            }
        }
    } else {
        sumsq_ptrs[0] = sumsq_rows[0];
        sumsq_ptrs[1] = sumsq_rows[0];
        sumsq_ptrs[2] = sumsq_rows[0];
        sum_ptrs[0] = sum_rows[0];
        sum_ptrs[1] = sum_rows[0];
        sum_ptrs[2] = sum_rows[0];
        sgr_box3_row_h(sumsq_rows[0], sum_rows[0], left, src, w, edges);
        left = left.offset(1);
        src = src.offset(PXSTRIDE(stride) as isize);
        sgr_box3_vert(
            sumsq_ptrs.as_mut_ptr(),
            sum_ptrs.as_mut_ptr(),
            A_ptrs[2],
            B_ptrs[2],
            w,
            (*params).sgr.s1 as i32,
            bitdepth_max,
        );
        rotate(A_ptrs.as_mut_ptr(), B_ptrs.as_mut_ptr(), 3);
        h -= 1;
        if h <= 0 {
            current_block = 4;
        } else {
            sumsq_ptrs[2] = sumsq_rows[1];
            sum_ptrs[2] = sum_rows[1];
            sgr_box3_hv(
                sumsq_ptrs.as_mut_ptr(),
                sum_ptrs.as_mut_ptr(),
                A_ptrs[2],
                B_ptrs[2],
                left,
                src,
                w,
                (*params).sgr.s1 as i32,
                edges,
                bitdepth_max,
            );
            left = left.offset(1);
            src = src.offset(PXSTRIDE(stride) as isize);
            rotate(A_ptrs.as_mut_ptr(), B_ptrs.as_mut_ptr(), 3);
            h -= 1;
            if h <= 0 {
                current_block = 5;
            } else {
                sumsq_ptrs[2] = sumsq_rows[2];
                sum_ptrs[2] = sum_rows[2];
                current_block = 6;
            }
        }
    }
    match current_block {
        6 => {
            loop {
                sgr_box3_hv(
                    sumsq_ptrs.as_mut_ptr(),
                    sum_ptrs.as_mut_ptr(),
                    A_ptrs[2],
                    B_ptrs[2],
                    left,
                    src,
                    w,
                    (*params).sgr.s1 as i32,
                    edges,
                    bitdepth_max,
                );
                left = left.offset(1);
                src = src.offset(PXSTRIDE(stride) as isize);
                sgr_finish1(
                    &raw mut dst,
                    stride,
                    A_ptrs.as_mut_ptr(),
                    B_ptrs.as_mut_ptr(),
                    w,
                    (*params).sgr.w1 as i32,
                    bitdepth_max,
                );
                h -= 1;
                if !(h > 0) {
                    break;
                }
            }
            if edges as u32 & LR_HAVE_BOTTOM as i32 as u32 == 0 {
                current_block = 5;
            } else {
                sgr_box3_hv(
                    sumsq_ptrs.as_mut_ptr(),
                    sum_ptrs.as_mut_ptr(),
                    A_ptrs[2],
                    B_ptrs[2],
                    0 as *const [pixel; 4],
                    lpf_bottom,
                    w,
                    (*params).sgr.s1 as i32,
                    edges,
                    bitdepth_max,
                );
                lpf_bottom = lpf_bottom.offset(PXSTRIDE(stride) as isize);
                sgr_finish1(
                    &raw mut dst,
                    stride,
                    A_ptrs.as_mut_ptr(),
                    B_ptrs.as_mut_ptr(),
                    w,
                    (*params).sgr.w1 as i32,
                    bitdepth_max,
                );
                sgr_box3_hv(
                    sumsq_ptrs.as_mut_ptr(),
                    sum_ptrs.as_mut_ptr(),
                    A_ptrs[2],
                    B_ptrs[2],
                    0 as *const [pixel; 4],
                    lpf_bottom,
                    w,
                    (*params).sgr.s1 as i32,
                    edges,
                    bitdepth_max,
                );
                sgr_finish1(
                    &raw mut dst,
                    stride,
                    A_ptrs.as_mut_ptr(),
                    B_ptrs.as_mut_ptr(),
                    w,
                    (*params).sgr.w1 as i32,
                    bitdepth_max,
                );
                return;
            }
        }
        4 => {
            sumsq_ptrs[2] = sumsq_ptrs[1];
            sum_ptrs[2] = sum_ptrs[1];
            sgr_box3_vert(
                sumsq_ptrs.as_mut_ptr(),
                sum_ptrs.as_mut_ptr(),
                A_ptrs[2],
                B_ptrs[2],
                w,
                (*params).sgr.s1 as i32,
                bitdepth_max,
            );
            rotate(A_ptrs.as_mut_ptr(), B_ptrs.as_mut_ptr(), 3);
            current_block = 7;
        }
        _ => {}
    }
    match current_block {
        5 => {
            sumsq_ptrs[2] = sumsq_ptrs[1];
            sum_ptrs[2] = sum_ptrs[1];
            sgr_box3_vert(
                sumsq_ptrs.as_mut_ptr(),
                sum_ptrs.as_mut_ptr(),
                A_ptrs[2],
                B_ptrs[2],
                w,
                (*params).sgr.s1 as i32,
                bitdepth_max,
            );
            sgr_finish1(
                &raw mut dst,
                stride,
                A_ptrs.as_mut_ptr(),
                B_ptrs.as_mut_ptr(),
                w,
                (*params).sgr.w1 as i32,
                bitdepth_max,
            );
        }
        _ => {}
    }
    sumsq_ptrs[2] = sumsq_ptrs[1];
    sum_ptrs[2] = sum_ptrs[1];
    sgr_box3_vert(
        sumsq_ptrs.as_mut_ptr(),
        sum_ptrs.as_mut_ptr(),
        A_ptrs[2],
        B_ptrs[2],
        w,
        (*params).sgr.s1 as i32,
        bitdepth_max,
    );
    sgr_finish1(
        &raw mut dst,
        stride,
        A_ptrs.as_mut_ptr(),
        B_ptrs.as_mut_ptr(),
        w,
        (*params).sgr.w1 as i32,
        bitdepth_max,
    );
}
pub const BUF_STRIDE: i32 = 384 + 16;
unsafe extern "C" fn sgr_5x5_c(
    mut dst: *mut pixel,
    stride: isize,
    mut left: *const [pixel; 4],
    mut lpf: *const pixel,
    w: i32,
    mut h: i32,
    params: *const LooprestorationParams,
    edges: LrEdgeFlags,
    bitdepth_max: i32,
) {
    let mut current_block: u64;
    let mut sumsq_buf: crate::platform::Aligned16<[i32; 2016]> =
        crate::platform::Aligned16([0; 2016]);
    let mut sum_buf: crate::platform::Aligned16<[coef; 2016]> =
        crate::platform::Aligned16([0; 2016]);
    let mut sumsq_ptrs: [*mut i32; 5] = [0 as *mut i32; 5];
    let mut sumsq_rows: [*mut i32; 5] = [0 as *mut i32; 5];
    let mut sum_ptrs: [*mut coef; 5] = [0 as *mut coef; 5];
    let mut sum_rows: [*mut coef; 5] = [0 as *mut coef; 5];
    let mut i: i32 = 0;
    while i < 5 {
        sumsq_rows[i as usize] =
            &raw mut *sumsq_buf.0.as_mut_ptr().offset((i * BUF_STRIDE) as isize) as *mut i32;
        sum_rows[i as usize] =
            &raw mut *sum_buf.0.as_mut_ptr().offset((i * BUF_STRIDE) as isize) as *mut coef;
        i += 1;
    }
    let mut A_buf: crate::platform::Aligned16<[i32; 816]> = crate::platform::Aligned16([0; 816]);
    let mut B_buf: crate::platform::Aligned16<[coef; 816]> = crate::platform::Aligned16([0; 816]);
    let mut A_ptrs: [*mut i32; 2] = [0 as *mut i32; 2];
    let mut B_ptrs: [*mut coef; 2] = [0 as *mut coef; 2];
    let mut i_0: i32 = 0;
    while i_0 < 2 {
        A_ptrs[i_0 as usize] =
            &raw mut *A_buf.0.as_mut_ptr().offset((i_0 * BUF_STRIDE) as isize) as *mut i32;
        B_ptrs[i_0 as usize] =
            &raw mut *B_buf.0.as_mut_ptr().offset((i_0 * BUF_STRIDE) as isize) as *mut coef;
        i_0 += 1;
    }
    let mut src: *const pixel = dst;
    let mut lpf_bottom: *const pixel = lpf.offset((6 as isize * PXSTRIDE(stride)) as isize);
    if edges as u32 & LR_HAVE_TOP as i32 as u32 != 0 {
        sumsq_ptrs[0] = sumsq_rows[0];
        sumsq_ptrs[1] = sumsq_rows[0];
        sumsq_ptrs[2] = sumsq_rows[1];
        sumsq_ptrs[3] = sumsq_rows[2];
        sumsq_ptrs[4] = sumsq_rows[3];
        sum_ptrs[0] = sum_rows[0];
        sum_ptrs[1] = sum_rows[0];
        sum_ptrs[2] = sum_rows[1];
        sum_ptrs[3] = sum_rows[2];
        sum_ptrs[4] = sum_rows[3];
        sgr_box5_row_h(
            sumsq_rows[0],
            sum_rows[0],
            0 as *const [pixel; 4],
            lpf,
            w,
            edges,
        );
        lpf = lpf.offset(PXSTRIDE(stride) as isize);
        sgr_box5_row_h(
            sumsq_rows[1],
            sum_rows[1],
            0 as *const [pixel; 4],
            lpf,
            w,
            edges,
        );
        sgr_box5_row_h(sumsq_rows[2], sum_rows[2], left, src, w, edges);
        left = left.offset(1);
        src = src.offset(PXSTRIDE(stride) as isize);
        h -= 1;
        if h <= 0 {
            current_block = 8;
        } else {
            sgr_box5_row_h(sumsq_rows[3], sum_rows[3], left, src, w, edges);
            left = left.offset(1);
            src = src.offset(PXSTRIDE(stride) as isize);
            sgr_box5_vert(
                sumsq_ptrs.as_mut_ptr(),
                sum_ptrs.as_mut_ptr(),
                A_ptrs[1],
                B_ptrs[1],
                w,
                (*params).sgr.s0 as i32,
                bitdepth_max,
            );
            rotate(A_ptrs.as_mut_ptr(), B_ptrs.as_mut_ptr(), 2);
            h -= 1;
            if h <= 0 {
                current_block = 9;
            } else {
                sumsq_ptrs[3] = sumsq_rows[4];
                sum_ptrs[3] = sum_rows[4];
                current_block = 10;
            }
        }
    } else {
        sumsq_ptrs[0] = sumsq_rows[0];
        sumsq_ptrs[1] = sumsq_rows[0];
        sumsq_ptrs[2] = sumsq_rows[0];
        sumsq_ptrs[3] = sumsq_rows[0];
        sumsq_ptrs[4] = sumsq_rows[0];
        sum_ptrs[0] = sum_rows[0];
        sum_ptrs[1] = sum_rows[0];
        sum_ptrs[2] = sum_rows[0];
        sum_ptrs[3] = sum_rows[0];
        sum_ptrs[4] = sum_rows[0];
        sgr_box5_row_h(sumsq_rows[0], sum_rows[0], left, src, w, edges);
        left = left.offset(1);
        src = src.offset(PXSTRIDE(stride) as isize);
        h -= 1;
        if h <= 0 {
            current_block = 8;
        } else {
            sumsq_ptrs[4] = sumsq_rows[1];
            sum_ptrs[4] = sum_rows[1];
            sgr_box5_row_h(sumsq_rows[1], sum_rows[1], left, src, w, edges);
            left = left.offset(1);
            src = src.offset(PXSTRIDE(stride) as isize);
            sgr_box5_vert(
                sumsq_ptrs.as_mut_ptr(),
                sum_ptrs.as_mut_ptr(),
                A_ptrs[1],
                B_ptrs[1],
                w,
                (*params).sgr.s0 as i32,
                bitdepth_max,
            );
            rotate(A_ptrs.as_mut_ptr(), B_ptrs.as_mut_ptr(), 2);
            h -= 1;
            if h <= 0 {
                current_block = 9;
            } else {
                sumsq_ptrs[3] = sumsq_rows[2];
                sumsq_ptrs[4] = sumsq_rows[3];
                sum_ptrs[3] = sum_rows[2];
                sum_ptrs[4] = sum_rows[3];
                sgr_box5_row_h(sumsq_rows[2], sum_rows[2], left, src, w, edges);
                left = left.offset(1);
                src = src.offset(PXSTRIDE(stride) as isize);
                h -= 1;
                if h <= 0 {
                    current_block = 11;
                } else {
                    sgr_box5_row_h(sumsq_rows[3], sum_rows[3], left, src, w, edges);
                    left = left.offset(1);
                    src = src.offset(PXSTRIDE(stride) as isize);
                    sgr_box5_vert(
                        sumsq_ptrs.as_mut_ptr(),
                        sum_ptrs.as_mut_ptr(),
                        A_ptrs[1],
                        B_ptrs[1],
                        w,
                        (*params).sgr.s0 as i32,
                        bitdepth_max,
                    );
                    sgr_finish2(
                        &raw mut dst,
                        stride,
                        A_ptrs.as_mut_ptr(),
                        B_ptrs.as_mut_ptr(),
                        w,
                        2,
                        (*params).sgr.w0 as i32,
                        bitdepth_max,
                    );
                    h -= 1;
                    if h <= 0 {
                        current_block = 9;
                    } else {
                        sumsq_ptrs[3] = sumsq_rows[4];
                        sum_ptrs[3] = sum_rows[4];
                        current_block = 10;
                    }
                }
            }
        }
    }
    match current_block {
        10 => {
            loop {
                sgr_box5_row_h(sumsq_ptrs[3], sum_ptrs[3], left, src, w, edges);
                left = left.offset(1);
                src = src.offset(PXSTRIDE(stride) as isize);
                h -= 1;
                if h <= 0 {
                    current_block = 11;
                    break;
                }
                sgr_box5_row_h(sumsq_ptrs[4], sum_ptrs[4], left, src, w, edges);
                left = left.offset(1);
                src = src.offset(PXSTRIDE(stride) as isize);
                sgr_box5_vert(
                    sumsq_ptrs.as_mut_ptr(),
                    sum_ptrs.as_mut_ptr(),
                    A_ptrs[1],
                    B_ptrs[1],
                    w,
                    (*params).sgr.s0 as i32,
                    bitdepth_max,
                );
                sgr_finish2(
                    &raw mut dst,
                    stride,
                    A_ptrs.as_mut_ptr(),
                    B_ptrs.as_mut_ptr(),
                    w,
                    2,
                    (*params).sgr.w0 as i32,
                    bitdepth_max,
                );
                h -= 1;
                if !(h > 0) {
                    current_block = 12;
                    break;
                }
            }
            match current_block {
                11 => {}
                _ => {
                    if edges as u32 & LR_HAVE_BOTTOM as i32 as u32 == 0 {
                        current_block = 9;
                    } else {
                        sgr_box5_row_h(
                            sumsq_ptrs[3],
                            sum_ptrs[3],
                            0 as *const [pixel; 4],
                            lpf_bottom,
                            w,
                            edges,
                        );
                        lpf_bottom = lpf_bottom.offset(PXSTRIDE(stride) as isize);
                        sgr_box5_row_h(
                            sumsq_ptrs[4],
                            sum_ptrs[4],
                            0 as *const [pixel; 4],
                            lpf_bottom,
                            w,
                            edges,
                        );
                        current_block = 13;
                    }
                }
            }
        }
        8 => {
            sumsq_ptrs[4] = sumsq_ptrs[3];
            sum_ptrs[4] = sum_ptrs[3];
            sgr_box5_vert(
                sumsq_ptrs.as_mut_ptr(),
                sum_ptrs.as_mut_ptr(),
                A_ptrs[1],
                B_ptrs[1],
                w,
                (*params).sgr.s0 as i32,
                bitdepth_max,
            );
            rotate(A_ptrs.as_mut_ptr(), B_ptrs.as_mut_ptr(), 2);
            current_block = 14;
        }
        _ => {}
    }
    match current_block {
        11 => {
            sumsq_ptrs[4] = sumsq_ptrs[3];
            sum_ptrs[4] = sum_ptrs[3];
            sgr_box5_vert(
                sumsq_ptrs.as_mut_ptr(),
                sum_ptrs.as_mut_ptr(),
                A_ptrs[1],
                B_ptrs[1],
                w,
                (*params).sgr.s0 as i32,
                bitdepth_max,
            );
            sgr_finish2(
                &raw mut dst,
                stride,
                A_ptrs.as_mut_ptr(),
                B_ptrs.as_mut_ptr(),
                w,
                2,
                (*params).sgr.w0 as i32,
                bitdepth_max,
            );
            current_block = 14;
        }
        9 => {
            sumsq_ptrs[3] = sumsq_ptrs[2];
            sumsq_ptrs[4] = sumsq_ptrs[2];
            sum_ptrs[3] = sum_ptrs[2];
            sum_ptrs[4] = sum_ptrs[2];
            current_block = 13;
        }
        _ => {}
    }
    match current_block {
        14 => {
            sumsq_ptrs[3] = sumsq_ptrs[2];
            sumsq_ptrs[4] = sumsq_ptrs[2];
            sum_ptrs[3] = sum_ptrs[2];
            sum_ptrs[4] = sum_ptrs[2];
            sgr_box5_vert(
                sumsq_ptrs.as_mut_ptr(),
                sum_ptrs.as_mut_ptr(),
                A_ptrs[1],
                B_ptrs[1],
                w,
                (*params).sgr.s0 as i32,
                bitdepth_max,
            );
            sgr_finish2(
                &raw mut dst,
                stride,
                A_ptrs.as_mut_ptr(),
                B_ptrs.as_mut_ptr(),
                w,
                1,
                (*params).sgr.w0 as i32,
                bitdepth_max,
            );
            return;
        }
        _ => {
            sgr_box5_vert(
                sumsq_ptrs.as_mut_ptr(),
                sum_ptrs.as_mut_ptr(),
                A_ptrs[1],
                B_ptrs[1],
                w,
                (*params).sgr.s0 as i32,
                bitdepth_max,
            );
            sgr_finish2(
                &raw mut dst,
                stride,
                A_ptrs.as_mut_ptr(),
                B_ptrs.as_mut_ptr(),
                w,
                2,
                (*params).sgr.w0 as i32,
                bitdepth_max,
            );
            return;
        }
    };
}
unsafe extern "C" fn sgr_mix_c(
    mut dst: *mut pixel,
    stride: isize,
    mut left: *const [pixel; 4],
    mut lpf: *const pixel,
    w: i32,
    mut h: i32,
    params: *const LooprestorationParams,
    edges: LrEdgeFlags,
    bitdepth_max: i32,
) {
    let mut current_block: u64;
    let mut sumsq5_buf: crate::platform::Aligned16<[i32; 2016]> =
        crate::platform::Aligned16([0; 2016]);
    let mut sum5_buf: crate::platform::Aligned16<[coef; 2016]> =
        crate::platform::Aligned16([0; 2016]);
    let mut sumsq5_ptrs: [*mut i32; 5] = [0 as *mut i32; 5];
    let mut sumsq5_rows: [*mut i32; 5] = [0 as *mut i32; 5];
    let mut sum5_ptrs: [*mut coef; 5] = [0 as *mut coef; 5];
    let mut sum5_rows: [*mut coef; 5] = [0 as *mut coef; 5];
    let mut i: i32 = 0;
    while i < 5 {
        sumsq5_rows[i as usize] =
            &raw mut *sumsq5_buf.0.as_mut_ptr().offset((i * BUF_STRIDE) as isize) as *mut i32;
        sum5_rows[i as usize] =
            &raw mut *sum5_buf.0.as_mut_ptr().offset((i * BUF_STRIDE) as isize) as *mut coef;
        i += 1;
    }
    let mut sumsq3_buf: crate::platform::Aligned16<[i32; 1216]> =
        crate::platform::Aligned16([0; 1216]);
    let mut sum3_buf: crate::platform::Aligned16<[coef; 1216]> =
        crate::platform::Aligned16([0; 1216]);
    let mut sumsq3_ptrs: [*mut i32; 3] = [0 as *mut i32; 3];
    let mut sumsq3_rows: [*mut i32; 3] = [0 as *mut i32; 3];
    let mut sum3_ptrs: [*mut coef; 3] = [0 as *mut coef; 3];
    let mut sum3_rows: [*mut coef; 3] = [0 as *mut coef; 3];
    let mut i_0: i32 = 0;
    while i_0 < 3 {
        sumsq3_rows[i_0 as usize] = &raw mut *sumsq3_buf
            .0
            .as_mut_ptr()
            .offset((i_0 * BUF_STRIDE) as isize) as *mut i32;
        sum3_rows[i_0 as usize] =
            &raw mut *sum3_buf.0.as_mut_ptr().offset((i_0 * BUF_STRIDE) as isize) as *mut coef;
        i_0 += 1;
    }
    let mut A5_buf: crate::platform::Aligned16<[i32; 816]> = crate::platform::Aligned16([0; 816]);
    let mut B5_buf: crate::platform::Aligned16<[coef; 816]> = crate::platform::Aligned16([0; 816]);
    let mut A5_ptrs: [*mut i32; 2] = [0 as *mut i32; 2];
    let mut B5_ptrs: [*mut coef; 2] = [0 as *mut coef; 2];
    let mut i_1: i32 = 0;
    while i_1 < 2 {
        A5_ptrs[i_1 as usize] =
            &raw mut *A5_buf.0.as_mut_ptr().offset((i_1 * BUF_STRIDE) as isize) as *mut i32;
        B5_ptrs[i_1 as usize] =
            &raw mut *B5_buf.0.as_mut_ptr().offset((i_1 * BUF_STRIDE) as isize) as *mut coef;
        i_1 += 1;
    }
    let mut A3_buf: crate::platform::Aligned16<[i32; 1616]> = crate::platform::Aligned16([0; 1616]);
    let mut B3_buf: crate::platform::Aligned16<[coef; 1616]> =
        crate::platform::Aligned16([0; 1616]);
    let mut A3_ptrs: [*mut i32; 4] = [0 as *mut i32; 4];
    let mut B3_ptrs: [*mut coef; 4] = [0 as *mut coef; 4];
    let mut i_2: i32 = 0;
    while i_2 < 4 {
        A3_ptrs[i_2 as usize] =
            &raw mut *A3_buf.0.as_mut_ptr().offset((i_2 * BUF_STRIDE) as isize) as *mut i32;
        B3_ptrs[i_2 as usize] =
            &raw mut *B3_buf.0.as_mut_ptr().offset((i_2 * BUF_STRIDE) as isize) as *mut coef;
        i_2 += 1;
    }
    let mut src: *const pixel = dst;
    let mut lpf_bottom: *const pixel = lpf.offset((6 as isize * PXSTRIDE(stride)) as isize);
    if edges as u32 & LR_HAVE_TOP as i32 as u32 != 0 {
        sumsq5_ptrs[0] = sumsq5_rows[0];
        sumsq5_ptrs[1] = sumsq5_rows[0];
        sumsq5_ptrs[2] = sumsq5_rows[1];
        sumsq5_ptrs[3] = sumsq5_rows[2];
        sumsq5_ptrs[4] = sumsq5_rows[3];
        sum5_ptrs[0] = sum5_rows[0];
        sum5_ptrs[1] = sum5_rows[0];
        sum5_ptrs[2] = sum5_rows[1];
        sum5_ptrs[3] = sum5_rows[2];
        sum5_ptrs[4] = sum5_rows[3];
        sumsq3_ptrs[0] = sumsq3_rows[0];
        sumsq3_ptrs[1] = sumsq3_rows[1];
        sumsq3_ptrs[2] = sumsq3_rows[2];
        sum3_ptrs[0] = sum3_rows[0];
        sum3_ptrs[1] = sum3_rows[1];
        sum3_ptrs[2] = sum3_rows[2];
        sgr_box35_row_h(
            sumsq3_rows[0],
            sum3_rows[0],
            sumsq5_rows[0],
            sum5_rows[0],
            0 as *const [pixel; 4],
            lpf,
            w,
            edges,
        );
        lpf = lpf.offset(PXSTRIDE(stride) as isize);
        sgr_box35_row_h(
            sumsq3_rows[1],
            sum3_rows[1],
            sumsq5_rows[1],
            sum5_rows[1],
            0 as *const [pixel; 4],
            lpf,
            w,
            edges,
        );
        sgr_box35_row_h(
            sumsq3_rows[2],
            sum3_rows[2],
            sumsq5_rows[2],
            sum5_rows[2],
            left,
            src,
            w,
            edges,
        );
        left = left.offset(1);
        src = src.offset(PXSTRIDE(stride) as isize);
        sgr_box3_vert(
            sumsq3_ptrs.as_mut_ptr(),
            sum3_ptrs.as_mut_ptr(),
            A3_ptrs[3],
            B3_ptrs[3],
            w,
            (*params).sgr.s1 as i32,
            bitdepth_max,
        );
        rotate(A3_ptrs.as_mut_ptr(), B3_ptrs.as_mut_ptr(), 4);
        h -= 1;
        if h <= 0 {
            current_block = 15;
        } else {
            sgr_box35_row_h(
                sumsq3_ptrs[2],
                sum3_ptrs[2],
                sumsq5_rows[3],
                sum5_rows[3],
                left,
                src,
                w,
                edges,
            );
            left = left.offset(1);
            src = src.offset(PXSTRIDE(stride) as isize);
            sgr_box5_vert(
                sumsq5_ptrs.as_mut_ptr(),
                sum5_ptrs.as_mut_ptr(),
                A5_ptrs[1],
                B5_ptrs[1],
                w,
                (*params).sgr.s0 as i32,
                bitdepth_max,
            );
            rotate(A5_ptrs.as_mut_ptr(), B5_ptrs.as_mut_ptr(), 2);
            sgr_box3_vert(
                sumsq3_ptrs.as_mut_ptr(),
                sum3_ptrs.as_mut_ptr(),
                A3_ptrs[3],
                B3_ptrs[3],
                w,
                (*params).sgr.s1 as i32,
                bitdepth_max,
            );
            rotate(A3_ptrs.as_mut_ptr(), B3_ptrs.as_mut_ptr(), 4);
            h -= 1;
            if h <= 0 {
                current_block = 16;
            } else {
                sumsq5_ptrs[3] = sumsq5_rows[4];
                sum5_ptrs[3] = sum5_rows[4];
                current_block = 17;
            }
        }
    } else {
        sumsq5_ptrs[0] = sumsq5_rows[0];
        sumsq5_ptrs[1] = sumsq5_rows[0];
        sumsq5_ptrs[2] = sumsq5_rows[0];
        sumsq5_ptrs[3] = sumsq5_rows[0];
        sumsq5_ptrs[4] = sumsq5_rows[0];
        sum5_ptrs[0] = sum5_rows[0];
        sum5_ptrs[1] = sum5_rows[0];
        sum5_ptrs[2] = sum5_rows[0];
        sum5_ptrs[3] = sum5_rows[0];
        sum5_ptrs[4] = sum5_rows[0];
        sumsq3_ptrs[0] = sumsq3_rows[0];
        sumsq3_ptrs[1] = sumsq3_rows[0];
        sumsq3_ptrs[2] = sumsq3_rows[0];
        sum3_ptrs[0] = sum3_rows[0];
        sum3_ptrs[1] = sum3_rows[0];
        sum3_ptrs[2] = sum3_rows[0];
        sgr_box35_row_h(
            sumsq3_rows[0],
            sum3_rows[0],
            sumsq5_rows[0],
            sum5_rows[0],
            left,
            src,
            w,
            edges,
        );
        left = left.offset(1);
        src = src.offset(PXSTRIDE(stride) as isize);
        sgr_box3_vert(
            sumsq3_ptrs.as_mut_ptr(),
            sum3_ptrs.as_mut_ptr(),
            A3_ptrs[3],
            B3_ptrs[3],
            w,
            (*params).sgr.s1 as i32,
            bitdepth_max,
        );
        rotate(A3_ptrs.as_mut_ptr(), B3_ptrs.as_mut_ptr(), 4);
        h -= 1;
        if h <= 0 {
            current_block = 15;
        } else {
            sumsq5_ptrs[4] = sumsq5_rows[1];
            sum5_ptrs[4] = sum5_rows[1];
            sumsq3_ptrs[2] = sumsq3_rows[1];
            sum3_ptrs[2] = sum3_rows[1];
            sgr_box35_row_h(
                sumsq3_rows[1],
                sum3_rows[1],
                sumsq5_rows[1],
                sum5_rows[1],
                left,
                src,
                w,
                edges,
            );
            left = left.offset(1);
            src = src.offset(PXSTRIDE(stride) as isize);
            sgr_box5_vert(
                sumsq5_ptrs.as_mut_ptr(),
                sum5_ptrs.as_mut_ptr(),
                A5_ptrs[1],
                B5_ptrs[1],
                w,
                (*params).sgr.s0 as i32,
                bitdepth_max,
            );
            rotate(A5_ptrs.as_mut_ptr(), B5_ptrs.as_mut_ptr(), 2);
            sgr_box3_vert(
                sumsq3_ptrs.as_mut_ptr(),
                sum3_ptrs.as_mut_ptr(),
                A3_ptrs[3],
                B3_ptrs[3],
                w,
                (*params).sgr.s1 as i32,
                bitdepth_max,
            );
            rotate(A3_ptrs.as_mut_ptr(), B3_ptrs.as_mut_ptr(), 4);
            h -= 1;
            if h <= 0 {
                current_block = 16;
            } else {
                sumsq5_ptrs[3] = sumsq5_rows[2];
                sumsq5_ptrs[4] = sumsq5_rows[3];
                sum5_ptrs[3] = sum5_rows[2];
                sum5_ptrs[4] = sum5_rows[3];
                sumsq3_ptrs[2] = sumsq3_rows[2];
                sum3_ptrs[2] = sum3_rows[2];
                sgr_box35_row_h(
                    sumsq3_rows[2],
                    sum3_rows[2],
                    sumsq5_rows[2],
                    sum5_rows[2],
                    left,
                    src,
                    w,
                    edges,
                );
                left = left.offset(1);
                src = src.offset(PXSTRIDE(stride) as isize);
                sgr_box3_vert(
                    sumsq3_ptrs.as_mut_ptr(),
                    sum3_ptrs.as_mut_ptr(),
                    A3_ptrs[3],
                    B3_ptrs[3],
                    w,
                    (*params).sgr.s1 as i32,
                    bitdepth_max,
                );
                rotate(A3_ptrs.as_mut_ptr(), B3_ptrs.as_mut_ptr(), 4);
                h -= 1;
                if h <= 0 {
                    current_block = 18;
                } else {
                    sgr_box35_row_h(
                        sumsq3_ptrs[2],
                        sum3_ptrs[2],
                        sumsq5_rows[3],
                        sum5_rows[3],
                        left,
                        src,
                        w,
                        edges,
                    );
                    left = left.offset(1);
                    src = src.offset(PXSTRIDE(stride) as isize);
                    sgr_box5_vert(
                        sumsq5_ptrs.as_mut_ptr(),
                        sum5_ptrs.as_mut_ptr(),
                        A5_ptrs[1],
                        B5_ptrs[1],
                        w,
                        (*params).sgr.s0 as i32,
                        bitdepth_max,
                    );
                    sgr_box3_vert(
                        sumsq3_ptrs.as_mut_ptr(),
                        sum3_ptrs.as_mut_ptr(),
                        A3_ptrs[3],
                        B3_ptrs[3],
                        w,
                        (*params).sgr.s1 as i32,
                        bitdepth_max,
                    );
                    sgr_finish_mix(
                        &raw mut dst,
                        stride,
                        A5_ptrs.as_mut_ptr(),
                        B5_ptrs.as_mut_ptr(),
                        A3_ptrs.as_mut_ptr(),
                        B3_ptrs.as_mut_ptr(),
                        w,
                        2,
                        (*params).sgr.w0 as i32,
                        (*params).sgr.w1 as i32,
                        bitdepth_max,
                    );
                    h -= 1;
                    if h <= 0 {
                        current_block = 16;
                    } else {
                        sumsq5_ptrs[3] = sumsq5_rows[4];
                        sum5_ptrs[3] = sum5_rows[4];
                        current_block = 17;
                    }
                }
            }
        }
    }
    match current_block {
        17 => {
            loop {
                sgr_box35_row_h(
                    sumsq3_ptrs[2],
                    sum3_ptrs[2],
                    sumsq5_ptrs[3],
                    sum5_ptrs[3],
                    left,
                    src,
                    w,
                    edges,
                );
                left = left.offset(1);
                src = src.offset(PXSTRIDE(stride) as isize);
                sgr_box3_vert(
                    sumsq3_ptrs.as_mut_ptr(),
                    sum3_ptrs.as_mut_ptr(),
                    A3_ptrs[3],
                    B3_ptrs[3],
                    w,
                    (*params).sgr.s1 as i32,
                    bitdepth_max,
                );
                rotate(A3_ptrs.as_mut_ptr(), B3_ptrs.as_mut_ptr(), 4);
                h -= 1;
                if h <= 0 {
                    current_block = 18;
                    break;
                }
                sgr_box35_row_h(
                    sumsq3_ptrs[2],
                    sum3_ptrs[2],
                    sumsq5_ptrs[4],
                    sum5_ptrs[4],
                    left,
                    src,
                    w,
                    edges,
                );
                left = left.offset(1);
                src = src.offset(PXSTRIDE(stride) as isize);
                sgr_box5_vert(
                    sumsq5_ptrs.as_mut_ptr(),
                    sum5_ptrs.as_mut_ptr(),
                    A5_ptrs[1],
                    B5_ptrs[1],
                    w,
                    (*params).sgr.s0 as i32,
                    bitdepth_max,
                );
                sgr_box3_vert(
                    sumsq3_ptrs.as_mut_ptr(),
                    sum3_ptrs.as_mut_ptr(),
                    A3_ptrs[3],
                    B3_ptrs[3],
                    w,
                    (*params).sgr.s1 as i32,
                    bitdepth_max,
                );
                sgr_finish_mix(
                    &raw mut dst,
                    stride,
                    A5_ptrs.as_mut_ptr(),
                    B5_ptrs.as_mut_ptr(),
                    A3_ptrs.as_mut_ptr(),
                    B3_ptrs.as_mut_ptr(),
                    w,
                    2,
                    (*params).sgr.w0 as i32,
                    (*params).sgr.w1 as i32,
                    bitdepth_max,
                );
                h -= 1;
                if !(h > 0) {
                    current_block = 19;
                    break;
                }
            }
            match current_block {
                18 => {}
                _ => {
                    if edges as u32 & LR_HAVE_BOTTOM as i32 as u32 == 0 {
                        current_block = 16;
                    } else {
                        sgr_box35_row_h(
                            sumsq3_ptrs[2],
                            sum3_ptrs[2],
                            sumsq5_ptrs[3],
                            sum5_ptrs[3],
                            0 as *const [pixel; 4],
                            lpf_bottom,
                            w,
                            edges,
                        );
                        lpf_bottom = lpf_bottom.offset(PXSTRIDE(stride) as isize);
                        sgr_box3_vert(
                            sumsq3_ptrs.as_mut_ptr(),
                            sum3_ptrs.as_mut_ptr(),
                            A3_ptrs[3],
                            B3_ptrs[3],
                            w,
                            (*params).sgr.s1 as i32,
                            bitdepth_max,
                        );
                        rotate(A3_ptrs.as_mut_ptr(), B3_ptrs.as_mut_ptr(), 4);
                        sgr_box35_row_h(
                            sumsq3_ptrs[2],
                            sum3_ptrs[2],
                            sumsq5_ptrs[4],
                            sum5_ptrs[4],
                            0 as *const [pixel; 4],
                            lpf_bottom,
                            w,
                            edges,
                        );
                        current_block = 20;
                    }
                }
            }
        }
        15 => {
            sumsq5_ptrs[4] = sumsq5_ptrs[3];
            sum5_ptrs[4] = sum5_ptrs[3];
            sumsq3_ptrs[2] = sumsq3_ptrs[1];
            sum3_ptrs[2] = sum3_ptrs[1];
            sgr_box5_vert(
                sumsq5_ptrs.as_mut_ptr(),
                sum5_ptrs.as_mut_ptr(),
                A5_ptrs[1],
                B5_ptrs[1],
                w,
                (*params).sgr.s0 as i32,
                bitdepth_max,
            );
            rotate(A5_ptrs.as_mut_ptr(), B5_ptrs.as_mut_ptr(), 2);
            sgr_box3_vert(
                sumsq3_ptrs.as_mut_ptr(),
                sum3_ptrs.as_mut_ptr(),
                A3_ptrs[3],
                B3_ptrs[3],
                w,
                (*params).sgr.s1 as i32,
                bitdepth_max,
            );
            rotate(A3_ptrs.as_mut_ptr(), B3_ptrs.as_mut_ptr(), 4);
            current_block = 21;
        }
        _ => {}
    }
    match current_block {
        18 => {
            sumsq5_ptrs[4] = sumsq5_ptrs[3];
            sum5_ptrs[4] = sum5_ptrs[3];
            sumsq3_ptrs[2] = sumsq3_ptrs[1];
            sum3_ptrs[2] = sum3_ptrs[1];
            sgr_box5_vert(
                sumsq5_ptrs.as_mut_ptr(),
                sum5_ptrs.as_mut_ptr(),
                A5_ptrs[1],
                B5_ptrs[1],
                w,
                (*params).sgr.s0 as i32,
                bitdepth_max,
            );
            sgr_box3_vert(
                sumsq3_ptrs.as_mut_ptr(),
                sum3_ptrs.as_mut_ptr(),
                A3_ptrs[3],
                B3_ptrs[3],
                w,
                (*params).sgr.s1 as i32,
                bitdepth_max,
            );
            sgr_finish_mix(
                &raw mut dst,
                stride,
                A5_ptrs.as_mut_ptr(),
                B5_ptrs.as_mut_ptr(),
                A3_ptrs.as_mut_ptr(),
                B3_ptrs.as_mut_ptr(),
                w,
                2,
                (*params).sgr.w0 as i32,
                (*params).sgr.w1 as i32,
                bitdepth_max,
            );
            current_block = 21;
        }
        16 => {
            sumsq5_ptrs[3] = sumsq5_ptrs[2];
            sumsq5_ptrs[4] = sumsq5_ptrs[2];
            sum5_ptrs[3] = sum5_ptrs[2];
            sum5_ptrs[4] = sum5_ptrs[2];
            sumsq3_ptrs[2] = sumsq3_ptrs[1];
            sum3_ptrs[2] = sum3_ptrs[1];
            sgr_box3_vert(
                sumsq3_ptrs.as_mut_ptr(),
                sum3_ptrs.as_mut_ptr(),
                A3_ptrs[3],
                B3_ptrs[3],
                w,
                (*params).sgr.s1 as i32,
                bitdepth_max,
            );
            rotate(A3_ptrs.as_mut_ptr(), B3_ptrs.as_mut_ptr(), 4);
            sumsq3_ptrs[2] = sumsq3_ptrs[1];
            sum3_ptrs[2] = sum3_ptrs[1];
            current_block = 20;
        }
        _ => {}
    }
    match current_block {
        21 => {
            sumsq5_ptrs[3] = sumsq5_ptrs[2];
            sumsq5_ptrs[4] = sumsq5_ptrs[2];
            sum5_ptrs[3] = sum5_ptrs[2];
            sum5_ptrs[4] = sum5_ptrs[2];
            sumsq3_ptrs[2] = sumsq3_ptrs[1];
            sum3_ptrs[2] = sum3_ptrs[1];
            sgr_box5_vert(
                sumsq5_ptrs.as_mut_ptr(),
                sum5_ptrs.as_mut_ptr(),
                A5_ptrs[1],
                B5_ptrs[1],
                w,
                (*params).sgr.s0 as i32,
                bitdepth_max,
            );
            sgr_box3_vert(
                sumsq3_ptrs.as_mut_ptr(),
                sum3_ptrs.as_mut_ptr(),
                A3_ptrs[3],
                B3_ptrs[3],
                w,
                (*params).sgr.s1 as i32,
                bitdepth_max,
            );
            rotate(A3_ptrs.as_mut_ptr(), B3_ptrs.as_mut_ptr(), 4);
            sgr_finish_mix(
                &raw mut dst,
                stride,
                A5_ptrs.as_mut_ptr(),
                B5_ptrs.as_mut_ptr(),
                A3_ptrs.as_mut_ptr(),
                B3_ptrs.as_mut_ptr(),
                w,
                1,
                (*params).sgr.w0 as i32,
                (*params).sgr.w1 as i32,
                bitdepth_max,
            );
            return;
        }
        _ => {
            sgr_box5_vert(
                sumsq5_ptrs.as_mut_ptr(),
                sum5_ptrs.as_mut_ptr(),
                A5_ptrs[1],
                B5_ptrs[1],
                w,
                (*params).sgr.s0 as i32,
                bitdepth_max,
            );
            sgr_box3_vert(
                sumsq3_ptrs.as_mut_ptr(),
                sum3_ptrs.as_mut_ptr(),
                A3_ptrs[3],
                B3_ptrs[3],
                w,
                (*params).sgr.s1 as i32,
                bitdepth_max,
            );
            sgr_finish_mix(
                &raw mut dst,
                stride,
                A5_ptrs.as_mut_ptr(),
                B5_ptrs.as_mut_ptr(),
                A3_ptrs.as_mut_ptr(),
                B3_ptrs.as_mut_ptr(),
                w,
                2,
                (*params).sgr.w0 as i32,
                (*params).sgr.w1 as i32,
                bitdepth_max,
            );
            return;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_loop_restoration_dsp_init_16bpc"
)]
#[cold]
pub unsafe extern "C" fn dav1d_loop_restoration_dsp_init_16bpc(
    c: *mut Dav1dLoopRestorationDSPContext,
    bpc: i32,
) {
    (*c).wiener[1] = Some(wiener_c);
    (*c).wiener[0] = (*c).wiener[1];
    (*c).sgr[0] = Some(sgr_5x5_c);
    (*c).sgr[1] = Some(sgr_3x3_c);
    (*c).sgr[2] = Some(sgr_mix_c);
    #[cfg(target_arch = "aarch64")]
    crate::simd::arm::looprestoration::loop_restoration_dsp_init_arm_16bpc(c.cast(), bpc);
    // dav1d-dispatch
}
