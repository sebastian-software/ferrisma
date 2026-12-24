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

// Mechanically translated from upstream/dav1d/src/cdef_tmpl.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use super::types::*;
use crate::common::tables::dav1d_cdef_directions;
use crate::types::*;

extern "C" {
    fn abs(_: i32) -> i32;
}
#[inline]
unsafe extern "C" fn clz(mask: u32) -> i32 {
    return mask.leading_zeros() as i32;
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
#[inline]
unsafe extern "C" fn apply_sign(v: i32, s: i32) -> i32 {
    return if s < 0 { -v } else { v };
}
#[inline]
unsafe extern "C" fn ulog2(v: u32) -> i32 {
    return 31 ^ clz(v);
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
unsafe extern "C" fn constrain(diff: i32, threshold: i32, shift: i32) -> i32 {
    let adiff: i32 = abs(diff) as i32;
    return apply_sign(imin(adiff, imax(0, threshold - (adiff >> shift))), diff);
}
#[inline]
unsafe extern "C" fn fill(mut tmp: *mut i16, stride: isize, w: i32, h: i32) {
    let mut y: i32 = 0;
    while y < h {
        let mut x: i32 = 0;
        while x < w {
            *tmp.offset(x as isize) = (i16::MIN as i32) as i16;
            x += 1;
        }
        tmp = tmp.offset(stride as isize);
        y += 1;
    }
}
unsafe extern "C" fn padding(
    mut tmp: *mut i16,
    tmp_stride: isize,
    mut src: *const pixel,
    src_stride: isize,
    mut left: *const [pixel; 2],
    mut top: *const pixel,
    mut bottom: *const pixel,
    w: i32,
    h: i32,
    edges: CdefEdgeFlags,
) {
    let mut x_start: i32 = -2;
    let mut x_end: i32 = w + 2;
    let mut y_start: i32 = -2;
    let mut y_end: i32 = h + 2;
    if edges as u32 & CDEF_HAVE_TOP as i32 as u32 == 0 {
        fill(
            tmp.offset(-(2 as isize))
                .offset(-((2 as isize * tmp_stride) as isize)),
            tmp_stride,
            w + 4,
            2,
        );
        y_start = 0;
    }
    if edges as u32 & CDEF_HAVE_BOTTOM as i32 as u32 == 0 {
        fill(
            tmp.offset((h as isize * tmp_stride) as isize)
                .offset(-(2 as isize)),
            tmp_stride,
            w + 4,
            2,
        );
        y_end -= 2;
    }
    if edges as u32 & CDEF_HAVE_LEFT as i32 as u32 == 0 {
        fill(
            tmp.offset((y_start as isize * tmp_stride) as isize)
                .offset(-(2 as isize)),
            tmp_stride,
            2,
            y_end - y_start,
        );
        x_start = 0;
    }
    if edges as u32 & CDEF_HAVE_RIGHT as i32 as u32 == 0 {
        fill(
            tmp.offset((y_start as isize * tmp_stride) as isize)
                .offset(w as isize),
            tmp_stride,
            2,
            y_end - y_start,
        );
        x_end -= 2;
    }
    let mut y: i32 = y_start;
    while y < 0 {
        let mut x: i32 = x_start;
        while x < x_end {
            *tmp.offset((x as isize + y as isize * tmp_stride) as isize) =
                *top.offset(x as isize) as i16;
            x += 1;
        }
        top = top.offset(PXSTRIDE(src_stride) as isize);
        y += 1;
    }
    let mut y_0: i32 = 0;
    while y_0 < h {
        let mut x_0: i32 = x_start;
        while x_0 < 0 {
            *tmp.offset((x_0 as isize + y_0 as isize * tmp_stride) as isize) =
                (*left.offset(y_0 as isize))[(2 + x_0) as usize] as i16;
            x_0 += 1;
        }
        y_0 += 1;
    }
    let mut y_1: i32 = 0;
    while y_1 < h {
        let mut x_1: i32 = if y_1 < h { 0 } else { x_start };
        while x_1 < x_end {
            *tmp.offset(x_1 as isize) = *src.offset(x_1 as isize) as i16;
            x_1 += 1;
        }
        src = src.offset(PXSTRIDE(src_stride) as isize);
        tmp = tmp.offset(tmp_stride as isize);
        y_1 += 1;
    }
    let mut y_2: i32 = h;
    while y_2 < y_end {
        let mut x_2: i32 = x_start;
        while x_2 < x_end {
            *tmp.offset(x_2 as isize) = *bottom.offset(x_2 as isize) as i16;
            x_2 += 1;
        }
        bottom = bottom.offset(PXSTRIDE(src_stride) as isize);
        tmp = tmp.offset(tmp_stride as isize);
        y_2 += 1;
    }
}
#[inline(never)]
unsafe extern "C" fn cdef_filter_block_c(
    mut dst: *mut pixel,
    dst_stride: isize,
    mut left: *const [pixel; 2],
    top: *const pixel,
    bottom: *const pixel,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    damping: i32,
    w: i32,
    mut h: i32,
    edges: CdefEdgeFlags,
    bitdepth_max: i32,
) {
    let tmp_stride: isize = 12 as isize;
    if !((w == 4 || w == 8) && (h == 4 || h == 8)) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"cdef_filter_block_c\0",
            ))
            .as_ptr(),
            b"cdef_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            113,
            b"(w == 4 || w == 8) && (h == 4 || h == 8)\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let mut tmp_buf: [i16; 144] = [0; 144];
    let mut tmp: *mut i16 = tmp_buf
        .as_mut_ptr()
        .offset((2 as isize * tmp_stride) as isize)
        .offset(2);
    let cdef_dirs: *const [i8; 2] =
        &*dav1d_cdef_directions.as_ptr().offset(dir as isize) as *const [i8; 2];
    padding(
        tmp, tmp_stride, dst, dst_stride, left, top, bottom, w, h, edges,
    );
    if pri_strength != 0 {
        let bitdepth_min_8: i32 = 32 - clz(bitdepth_max as u32) as i32 - 8;
        let pri_tap: i32 = 4 - (pri_strength >> bitdepth_min_8 & 1);
        let pri_shift: i32 = imax(0, damping - ulog2(pri_strength as u32)) as i32;
        if sec_strength != 0 {
            let sec_shift: i32 = damping - ulog2(sec_strength as u32) as i32;
            loop {
                let mut x: i32 = 0;
                while x < w {
                    let px: i32 = *dst.offset(x as isize) as i32;
                    let mut sum: i32 = 0;
                    let mut max: i32 = px;
                    let mut min: i32 = px;
                    let mut pri_tap_k: i32 = pri_tap;
                    let mut k: i32 = 0;
                    while k < 2 {
                        let off1: i32 = (*cdef_dirs.offset(2))[k as usize] as i32;
                        let p0: i32 = *tmp.offset((x + off1) as isize) as i32;
                        let p1: i32 = *tmp.offset((x - off1) as isize) as i32;
                        sum += pri_tap_k * constrain(p0 - px, pri_strength, pri_shift);
                        sum += pri_tap_k * constrain(p1 - px, pri_strength, pri_shift);
                        pri_tap_k = pri_tap_k & 3 | 2;
                        min = umin(p0 as u32, min as u32) as i32;
                        max = imax(p0, max);
                        min = umin(p1 as u32, min as u32) as i32;
                        max = imax(p1, max);
                        let off2: i32 = (*cdef_dirs.offset(4))[k as usize] as i32;
                        let off3: i32 = (*cdef_dirs.offset(0))[k as usize] as i32;
                        let s0: i32 = *tmp.offset((x + off2) as isize) as i32;
                        let s1: i32 = *tmp.offset((x - off2) as isize) as i32;
                        let s2: i32 = *tmp.offset((x + off3) as isize) as i32;
                        let s3: i32 = *tmp.offset((x - off3) as isize) as i32;
                        let sec_tap: i32 = 2 - k;
                        sum += sec_tap * constrain(s0 - px, sec_strength, sec_shift);
                        sum += sec_tap * constrain(s1 - px, sec_strength, sec_shift);
                        sum += sec_tap * constrain(s2 - px, sec_strength, sec_shift);
                        sum += sec_tap * constrain(s3 - px, sec_strength, sec_shift);
                        min = umin(s0 as u32, min as u32) as i32;
                        max = imax(s0, max);
                        min = umin(s1 as u32, min as u32) as i32;
                        max = imax(s1, max);
                        min = umin(s2 as u32, min as u32) as i32;
                        max = imax(s2, max);
                        min = umin(s3 as u32, min as u32) as i32;
                        max = imax(s3, max);
                        k += 1;
                    }
                    *dst.offset(x as isize) =
                        iclip(px + (sum - (sum < 0) as i32 + 8 >> 4), min, max) as pixel;
                    x += 1;
                }
                dst = dst.offset(PXSTRIDE(dst_stride) as isize);
                tmp = tmp.offset(tmp_stride as isize);
                h -= 1;
                if !(h != 0) {
                    break;
                }
            }
        } else {
            loop {
                let mut x_0: i32 = 0;
                while x_0 < w {
                    let px_0: i32 = *dst.offset(x_0 as isize) as i32;
                    let mut sum_0: i32 = 0;
                    let mut pri_tap_k_0: i32 = pri_tap;
                    let mut k_0: i32 = 0;
                    while k_0 < 2 {
                        let off: i32 = (*cdef_dirs.offset(2))[k_0 as usize] as i32;
                        let p0_0: i32 = *tmp.offset((x_0 + off) as isize) as i32;
                        let p1_0: i32 = *tmp.offset((x_0 - off) as isize) as i32;
                        sum_0 += pri_tap_k_0 * constrain(p0_0 - px_0, pri_strength, pri_shift);
                        sum_0 += pri_tap_k_0 * constrain(p1_0 - px_0, pri_strength, pri_shift);
                        pri_tap_k_0 = pri_tap_k_0 & 3 | 2;
                        k_0 += 1;
                    }
                    *dst.offset(x_0 as isize) =
                        (px_0 + (sum_0 - (sum_0 < 0) as i32 + 8 >> 4)) as pixel;
                    x_0 += 1;
                }
                dst = dst.offset(PXSTRIDE(dst_stride) as isize);
                tmp = tmp.offset(tmp_stride as isize);
                h -= 1;
                if !(h != 0) {
                    break;
                }
            }
        }
    } else {
        if (sec_strength == 0) as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"cdef_filter_block_c\0",
                ))
                .as_ptr(),
                b"cdef_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
                191,
                b"sec_strength\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
        let sec_shift_0: i32 = damping - ulog2(sec_strength as u32) as i32;
        loop {
            let mut x_1: i32 = 0;
            while x_1 < w {
                let px_1: i32 = *dst.offset(x_1 as isize) as i32;
                let mut sum_1: i32 = 0;
                let mut k_1: i32 = 0;
                while k_1 < 2 {
                    let off1_0: i32 = (*cdef_dirs.offset(4))[k_1 as usize] as i32;
                    let off2_0: i32 = (*cdef_dirs.offset(0))[k_1 as usize] as i32;
                    let s0_0: i32 = *tmp.offset((x_1 + off1_0) as isize) as i32;
                    let s1_0: i32 = *tmp.offset((x_1 - off1_0) as isize) as i32;
                    let s2_0: i32 = *tmp.offset((x_1 + off2_0) as isize) as i32;
                    let s3_0: i32 = *tmp.offset((x_1 - off2_0) as isize) as i32;
                    let sec_tap_0: i32 = 2 - k_1;
                    sum_1 += sec_tap_0 * constrain(s0_0 - px_1, sec_strength, sec_shift_0);
                    sum_1 += sec_tap_0 * constrain(s1_0 - px_1, sec_strength, sec_shift_0);
                    sum_1 += sec_tap_0 * constrain(s2_0 - px_1, sec_strength, sec_shift_0);
                    sum_1 += sec_tap_0 * constrain(s3_0 - px_1, sec_strength, sec_shift_0);
                    k_1 += 1;
                }
                *dst.offset(x_1 as isize) = (px_1 + (sum_1 - (sum_1 < 0) as i32 + 8 >> 4)) as pixel;
                x_1 += 1;
            }
            dst = dst.offset(PXSTRIDE(dst_stride) as isize);
            tmp = tmp.offset(tmp_stride as isize);
            h -= 1;
            if !(h != 0) {
                break;
            }
        }
    };
}
unsafe extern "C" fn cdef_filter_block_4x4_c(
    dst: *mut pixel,
    stride: isize,
    mut left: *const [pixel; 2],
    top: *const pixel,
    bottom: *const pixel,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    damping: i32,
    edges: CdefEdgeFlags,
    bitdepth_max: i32,
) {
    cdef_filter_block_c(
        dst,
        stride,
        left,
        top,
        bottom,
        pri_strength,
        sec_strength,
        dir,
        damping,
        4,
        4,
        edges,
        bitdepth_max,
    );
}
unsafe extern "C" fn cdef_filter_block_4x8_c(
    dst: *mut pixel,
    stride: isize,
    mut left: *const [pixel; 2],
    top: *const pixel,
    bottom: *const pixel,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    damping: i32,
    edges: CdefEdgeFlags,
    bitdepth_max: i32,
) {
    cdef_filter_block_c(
        dst,
        stride,
        left,
        top,
        bottom,
        pri_strength,
        sec_strength,
        dir,
        damping,
        4,
        8,
        edges,
        bitdepth_max,
    );
}
unsafe extern "C" fn cdef_filter_block_8x8_c(
    dst: *mut pixel,
    stride: isize,
    mut left: *const [pixel; 2],
    top: *const pixel,
    bottom: *const pixel,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    damping: i32,
    edges: CdefEdgeFlags,
    bitdepth_max: i32,
) {
    cdef_filter_block_c(
        dst,
        stride,
        left,
        top,
        bottom,
        pri_strength,
        sec_strength,
        dir,
        damping,
        8,
        8,
        edges,
        bitdepth_max,
    );
}
unsafe extern "C" fn cdef_find_dir_c(
    mut img: *const pixel,
    stride: isize,
    var: *mut u32,
    bitdepth_max: i32,
) -> i32 {
    let bitdepth_min_8: i32 = 32 - clz(bitdepth_max as u32) as i32 - 8;
    let mut partial_sum_hv: [[i32; 8]; 2] = [[0; 8], [0; 8]];
    let mut partial_sum_diag: [[i32; 15]; 2] = [[0; 15], [0; 15]];
    let mut partial_sum_alt: [[i32; 11]; 4] = [[0; 11], [0; 11], [0; 11], [0; 11]];
    let mut y: i32 = 0;
    while y < 8 {
        let mut x: i32 = 0;
        while x < 8 {
            let px: i32 = (*img.offset(x as isize) as i32 >> bitdepth_min_8) - 128;
            partial_sum_diag[0][(y + x) as usize] += px;
            partial_sum_alt[0][(y + (x >> 1)) as usize] += px;
            partial_sum_hv[0][y as usize] += px;
            partial_sum_alt[1][(3 + y - (x >> 1)) as usize] += px;
            partial_sum_diag[1][(7 + y - x) as usize] += px;
            partial_sum_alt[2][(3 - (y >> 1) + x) as usize] += px;
            partial_sum_hv[1][x as usize] += px;
            partial_sum_alt[3][((y >> 1) + x) as usize] += px;
            x += 1;
        }
        img = img.offset(PXSTRIDE(stride) as isize);
        y += 1;
    }
    let mut cost: [u32; 8] = [0 as u32, 0, 0, 0, 0, 0, 0, 0];
    let mut n: i32 = 0;
    while n < 8 {
        cost[2] = (cost[2])
            .wrapping_add((partial_sum_hv[0][n as usize] * partial_sum_hv[0][n as usize]) as u32);
        cost[6] = (cost[6])
            .wrapping_add((partial_sum_hv[1][n as usize] * partial_sum_hv[1][n as usize]) as u32);
        n += 1;
    }
    cost[2] = (cost[2]).wrapping_mul(105 as u32);
    cost[6] = (cost[6]).wrapping_mul(105 as u32);
    static div_table: [u16; 7] = [840, 420, 280, 210, 168, 140, 120];
    let mut n_0: i32 = 0;
    while n_0 < 7 {
        let d: i32 = div_table[n_0 as usize] as i32;
        cost[0] = (cost[0]).wrapping_add(
            ((partial_sum_diag[0][n_0 as usize] * partial_sum_diag[0][n_0 as usize]
                + partial_sum_diag[0][(14 - n_0) as usize]
                    * partial_sum_diag[0][(14 - n_0) as usize])
                * d) as u32,
        );
        cost[4] = (cost[4]).wrapping_add(
            ((partial_sum_diag[1][n_0 as usize] * partial_sum_diag[1][n_0 as usize]
                + partial_sum_diag[1][(14 - n_0) as usize]
                    * partial_sum_diag[1][(14 - n_0) as usize])
                * d) as u32,
        );
        n_0 += 1;
    }
    cost[0] =
        (cost[0]).wrapping_add((partial_sum_diag[0][7] * partial_sum_diag[0][7] * 105) as u32);
    cost[4] =
        (cost[4]).wrapping_add((partial_sum_diag[1][7] * partial_sum_diag[1][7] * 105) as u32);
    let mut n_1: i32 = 0;
    while n_1 < 4 {
        let cost_ptr: *mut u32 =
            &raw mut *cost.as_mut_ptr().offset((n_1 * 2 + 1) as isize) as *mut u32;
        let mut m: i32 = 0;
        while m < 5 {
            *cost_ptr = (*cost_ptr).wrapping_add(
                (partial_sum_alt[n_1 as usize][(3 + m) as usize]
                    * partial_sum_alt[n_1 as usize][(3 + m) as usize]) as u32,
            );
            m += 1;
        }
        *cost_ptr = (*cost_ptr).wrapping_mul(105 as u32);
        let mut m_0: i32 = 0;
        while m_0 < 3 {
            let d_0: i32 = div_table[(2 * m_0 + 1) as usize] as i32;
            *cost_ptr = (*cost_ptr).wrapping_add(
                ((partial_sum_alt[n_1 as usize][m_0 as usize]
                    * partial_sum_alt[n_1 as usize][m_0 as usize]
                    + partial_sum_alt[n_1 as usize][(10 - m_0) as usize]
                        * partial_sum_alt[n_1 as usize][(10 - m_0) as usize])
                    * d_0) as u32,
            );
            m_0 += 1;
        }
        n_1 += 1;
    }
    let mut best_dir: i32 = 0;
    let mut best_cost: u32 = cost[0];
    let mut n_2: i32 = 1;
    while n_2 < 8 {
        if cost[n_2 as usize] > best_cost {
            best_cost = cost[n_2 as usize];
            best_dir = n_2;
        }
        n_2 += 1;
    }
    *var = best_cost.wrapping_sub(cost[(best_dir ^ 4) as usize]) >> 10;
    return best_dir;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_cdef_dsp_init_16bpc"
)]
#[cold]
pub unsafe extern "C" fn dav1d_cdef_dsp_init_16bpc(c: *mut Dav1dCdefDSPContext) {
    (*c).dir = Some(cdef_find_dir_c);
    (*c).fb[0] = Some(cdef_filter_block_8x8_c);
    (*c).fb[1] = Some(cdef_filter_block_4x8_c);
    (*c).fb[2] = Some(cdef_filter_block_4x4_c);
    #[cfg(target_arch = "aarch64")]
    crate::simd::arm::cdef::cdef_dsp_init_arm_16bpc(c.cast()); // dav1d-dispatch
    #[cfg(target_arch = "x86_64")]
    crate::simd::x86::cdef::cdef_dsp_init_x86_16bpc(c.cast()); // dav1d-dispatch
}
