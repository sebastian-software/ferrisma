/*
 * Copyright © 2018, Niklas Haas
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

// Mechanically translated from upstream/dav1d/src/filmgrain_tmpl.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use super::types::*;
use crate::common::tables::dav1d_gaussian_sequence;
use crate::types::*;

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
pub const SUB_GRAIN_WIDTH: i32 = 44;
pub const SUB_GRAIN_HEIGHT: i32 = 38;
#[inline]
unsafe extern "C" fn get_random_number(bits: i32, state: *mut u32) -> i32 {
    let r: i32 = *state as i32;
    let mut bit: u32 = ((r >> 0 ^ r >> 1 ^ r >> 3 ^ r >> 12) & 1) as u32;
    *state = (r >> 1) as u32 | bit << 15;
    return (*state >> 16 - bits & ((1 << bits) - 1) as u32) as i32;
}
#[inline]
unsafe extern "C" fn round2(x: i32, shift: u64) -> i32 {
    return x + (1 << shift >> 1) >> shift;
}
unsafe extern "C" fn generate_grain_y_c(
    mut buf: *mut [entry; 82],
    data: *const Dav1dFilmGrainData,
    bitdepth_max: i32,
) {
    let bitdepth_min_8: i32 = 32 - clz(bitdepth_max as u32) as i32 - 8;
    let mut seed: u32 = (*data).seed;
    let shift: i32 = 4 - bitdepth_min_8 + (*data).grain_scale_shift;
    let grain_ctr: i32 = 128 << bitdepth_min_8;
    let grain_min: i32 = -grain_ctr;
    let grain_max: i32 = grain_ctr - 1;
    let mut y: i32 = 0;
    while y < GRAIN_HEIGHT {
        let mut x: i32 = 0;
        while x < GRAIN_WIDTH {
            let value: i32 = get_random_number(11, &raw mut seed) as i32;
            (*buf.offset(y as isize))[x as usize] =
                round2(dav1d_gaussian_sequence[value as usize] as i32, shift as u64) as entry;
            x += 1;
        }
        y += 1;
    }
    let ar_pad: i32 = 3;
    let ar_lag: i32 = (*data).ar_coeff_lag;
    let mut y_0: i32 = ar_pad;
    while y_0 < GRAIN_HEIGHT {
        let mut x_0: i32 = ar_pad;
        while x_0 < GRAIN_WIDTH - ar_pad {
            let mut coeff: *const i8 = ((*data).ar_coeffs_y).as_ptr();
            let mut sum: i32 = 0;
            let mut dy: i32 = -ar_lag;
            while dy <= 0 {
                let mut dx: i32 = -ar_lag;
                while dx <= ar_lag {
                    if dx == 0 && dy == 0 {
                        break;
                    }
                    let fresh1 = coeff;
                    coeff = coeff.offset(1);
                    sum += *fresh1 as i32
                        * (*buf.offset((y_0 + dy) as isize))[(x_0 + dx) as usize] as i32;
                    dx += 1;
                }
                dy += 1;
            }
            let grain: i32 = (*buf.offset(y_0 as isize))[x_0 as usize] as i32
                + round2(sum, (*data).ar_coeff_shift) as i32;
            (*buf.offset(y_0 as isize))[x_0 as usize] = iclip(grain, grain_min, grain_max) as entry;
            x_0 += 1;
        }
        y_0 += 1;
    }
}
#[inline(never)]
unsafe extern "C" fn generate_grain_uv_c(
    mut buf: *mut [entry; 82],
    mut buf_y: *const [entry; 82],
    data: *const Dav1dFilmGrainData,
    uv: isize,
    subx: i32,
    suby: i32,
    bitdepth_max: i32,
) {
    let bitdepth_min_8: i32 = 32 - clz(bitdepth_max as u32) as i32 - 8;
    let mut seed: u32 = (*data).seed ^ (if uv != 0 { 0x49d8 } else { 0xb524 }) as u32;
    let shift: i32 = 4 - bitdepth_min_8 + (*data).grain_scale_shift;
    let grain_ctr: i32 = 128 << bitdepth_min_8;
    let grain_min: i32 = -grain_ctr;
    let grain_max: i32 = grain_ctr - 1;
    let chromaW: i32 = if subx != 0 {
        SUB_GRAIN_WIDTH
    } else {
        GRAIN_WIDTH
    };
    let chromaH: i32 = if suby != 0 {
        SUB_GRAIN_HEIGHT
    } else {
        GRAIN_HEIGHT
    };
    let mut y: i32 = 0;
    while y < chromaH {
        let mut x: i32 = 0;
        while x < chromaW {
            let value: i32 = get_random_number(11, &raw mut seed) as i32;
            (*buf.offset(y as isize))[x as usize] =
                round2(dav1d_gaussian_sequence[value as usize] as i32, shift as u64) as entry;
            x += 1;
        }
        y += 1;
    }
    let ar_pad: i32 = 3;
    let ar_lag: i32 = (*data).ar_coeff_lag;
    let mut y_0: i32 = ar_pad;
    while y_0 < chromaH {
        let mut x_0: i32 = ar_pad;
        while x_0 < chromaW - ar_pad {
            let mut coeff: *const i8 = ((*data).ar_coeffs_uv[uv as usize]).as_ptr();
            let mut sum: i32 = 0;
            let mut dy: i32 = -ar_lag;
            while dy <= 0 {
                let mut dx: i32 = -ar_lag;
                while dx <= ar_lag {
                    if dx == 0 && dy == 0 {
                        if (*data).num_y_points == 0 {
                            break;
                        }
                        let mut luma: i32 = 0;
                        let lumaX: i32 = (x_0 - ar_pad << subx) + ar_pad;
                        let lumaY: i32 = (y_0 - ar_pad << suby) + ar_pad;
                        let mut i: i32 = 0;
                        while i <= suby {
                            let mut j: i32 = 0;
                            while j <= subx {
                                luma += (*buf_y.offset((lumaY + i) as isize))[(lumaX + j) as usize]
                                    as i32;
                                j += 1;
                            }
                            i += 1;
                        }
                        luma = round2(luma, (subx + suby) as u64);
                        sum += luma * *coeff as i32;
                        break;
                    } else {
                        let fresh0 = coeff;
                        coeff = coeff.offset(1);
                        sum += *fresh0 as i32
                            * (*buf.offset((y_0 + dy) as isize))[(x_0 + dx) as usize] as i32;
                        dx += 1;
                    }
                }
                dy += 1;
            }
            let grain: i32 = (*buf.offset(y_0 as isize))[x_0 as usize] as i32
                + round2(sum, (*data).ar_coeff_shift) as i32;
            (*buf.offset(y_0 as isize))[x_0 as usize] = iclip(grain, grain_min, grain_max) as entry;
            x_0 += 1;
        }
        y_0 += 1;
    }
}
unsafe extern "C" fn generate_grain_uv_420_c(
    mut buf: *mut [entry; 82],
    mut buf_y: *const [entry; 82],
    data: *const Dav1dFilmGrainData,
    uv: isize,
    bitdepth_max: i32,
) {
    generate_grain_uv_c(buf, buf_y, data, uv, 1, 1, bitdepth_max);
}
unsafe extern "C" fn generate_grain_uv_422_c(
    mut buf: *mut [entry; 82],
    mut buf_y: *const [entry; 82],
    data: *const Dav1dFilmGrainData,
    uv: isize,
    bitdepth_max: i32,
) {
    generate_grain_uv_c(buf, buf_y, data, uv, 1, 0, bitdepth_max);
}
unsafe extern "C" fn generate_grain_uv_444_c(
    mut buf: *mut [entry; 82],
    mut buf_y: *const [entry; 82],
    data: *const Dav1dFilmGrainData,
    uv: isize,
    bitdepth_max: i32,
) {
    generate_grain_uv_c(buf, buf_y, data, uv, 0, 0, bitdepth_max);
}
#[inline]
unsafe extern "C" fn sample_lut(
    mut grain_lut: *const [entry; 82],
    mut offsets: *const [i32; 2],
    subx: i32,
    suby: i32,
    bx: i32,
    by: i32,
    x: i32,
    y: i32,
) -> entry {
    let randval: i32 = (*offsets.offset(bx as isize))[by as usize];
    let offx: i32 = 3 + (2 >> subx) * (3 + (randval >> 4));
    let offy: i32 = 3 + (2 >> suby) * (3 + (randval & 0xf));
    return (*grain_lut.offset((offy + y + (FG_BLOCK_SIZE >> suby) * by) as isize))
        [(offx + x + (FG_BLOCK_SIZE >> subx) * bx) as usize];
}
unsafe extern "C" fn fgy_32x32xn_c(
    dst_row: *mut pixel,
    src_row: *const pixel,
    stride: isize,
    data: *const Dav1dFilmGrainData,
    pw: usize,
    mut scaling: *const u8,
    mut grain_lut: *const [entry; 82],
    bh: i32,
    row_num: i32,
    bitdepth_max: i32,
) {
    let rows: i32 = 1 + ((*data).overlap_flag != 0 && row_num > 0) as i32;
    let bitdepth_min_8: i32 = 32 - clz(bitdepth_max as u32) as i32 - 8;
    let grain_ctr: i32 = 128 << bitdepth_min_8;
    let grain_min: i32 = -grain_ctr;
    let grain_max: i32 = grain_ctr - 1;
    let mut min_value: i32 = 0;
    let mut max_value: i32 = 0;
    if (*data).clip_to_restricted_range != 0 {
        min_value = 16 << bitdepth_min_8;
        max_value = 235 << bitdepth_min_8;
    } else {
        min_value = 0;
        max_value = bitdepth_max;
    }
    let mut seed: [u32; 2] = [0; 2];
    let mut i: i32 = 0;
    while i < rows {
        seed[i as usize] = (*data).seed;
        seed[i as usize] ^= (((row_num - i) * 37 + 178 & 0xff) << 8) as u32;
        seed[i as usize] ^= ((row_num - i) * 173 + 105 & 0xff) as u32;
        i += 1;
    }
    if !((stride as usize)
        .wrapping_rem((32 as usize).wrapping_mul(::core::mem::size_of::<pixel>() as usize))
        == 0 as usize) as i32 as core::ffi::c_long
        != 0
    {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"fgy_32x32xn_c\0"))
                .as_ptr(),
            b"filmgrain_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            198,
            b"stride % (FG_BLOCK_SIZE * sizeof(pixel)) == 0\0" as *const u8
                as *const core::ffi::c_char,
        );
    } else {
    };
    let mut offsets: [[i32; 2]; 2] = [[0; 2]; 2];
    let mut bx: u32 = 0 as u32;
    while (bx as usize) < pw {
        let bw: i32 = imin(FG_BLOCK_SIZE, (pw as i32 as u32).wrapping_sub(bx) as i32) as i32;
        if (*data).overlap_flag != 0 && bx != 0 {
            let mut i_0: i32 = 0;
            while i_0 < rows {
                offsets[1][i_0 as usize] = offsets[0][i_0 as usize];
                i_0 += 1;
            }
        }
        let mut i_1: i32 = 0;
        while i_1 < rows {
            offsets[0][i_1 as usize] =
                get_random_number(8, &raw mut *seed.as_mut_ptr().offset(i_1 as isize));
            i_1 += 1;
        }
        let ystart: i32 = if (*data).overlap_flag != 0 && row_num != 0 {
            imin(2, bh) as i32
        } else {
            0
        };
        let xstart: i32 = if (*data).overlap_flag != 0 && bx != 0 {
            imin(2, bw) as i32
        } else {
            0
        };
        static w: [[i32; 2]; 2] = [[27, 17], [17, 27]];
        let mut y: i32 = ystart;
        while y < bh {
            let mut x: i32 = xstart;
            while x < bw {
                let mut grain: i32 = sample_lut(
                    grain_lut,
                    offsets.as_mut_ptr() as *const [i32; 2],
                    0,
                    0,
                    0,
                    0,
                    x,
                    y,
                ) as i32;
                let src: *const pixel = src_row
                    .offset((y as isize * PXSTRIDE(stride)) as isize)
                    .offset(x as isize)
                    .offset(bx as isize);
                let dst: *mut pixel = dst_row
                    .offset((y as isize * PXSTRIDE(stride)) as isize)
                    .offset(x as isize)
                    .offset(bx as isize);
                let noise: i32 = round2(
                    *scaling.offset(*src as isize) as i32 * grain,
                    (*data).scaling_shift as u64,
                ) as i32;
                *dst = iclip(*src as i32 + noise, min_value, max_value) as pixel;
                x += 1;
            }
            let mut x_0: i32 = 0;
            while x_0 < xstart {
                let mut grain_0: i32 = sample_lut(
                    grain_lut,
                    offsets.as_mut_ptr() as *const [i32; 2],
                    0,
                    0,
                    0,
                    0,
                    x_0,
                    y,
                ) as i32;
                let mut old: i32 = sample_lut(
                    grain_lut,
                    offsets.as_mut_ptr() as *const [i32; 2],
                    0,
                    0,
                    1,
                    0,
                    x_0,
                    y,
                ) as i32;
                grain_0 = round2(
                    old * w[x_0 as usize][0] + grain_0 * w[x_0 as usize][1],
                    5 as u64,
                );
                grain_0 = iclip(grain_0, grain_min, grain_max);
                let src_0: *const pixel = src_row
                    .offset((y as isize * PXSTRIDE(stride)) as isize)
                    .offset(x_0 as isize)
                    .offset(bx as isize);
                let dst_0: *mut pixel = dst_row
                    .offset((y as isize * PXSTRIDE(stride)) as isize)
                    .offset(x_0 as isize)
                    .offset(bx as isize);
                let noise_0: i32 = round2(
                    *scaling.offset(*src_0 as isize) as i32 * grain_0,
                    (*data).scaling_shift as u64,
                ) as i32;
                *dst_0 = iclip(*src_0 as i32 + noise_0, min_value, max_value) as pixel;
                x_0 += 1;
            }
            y += 1;
        }
        let mut y_0: i32 = 0;
        while y_0 < ystart {
            let mut x_1: i32 = xstart;
            while x_1 < bw {
                let mut grain_1: i32 = sample_lut(
                    grain_lut,
                    offsets.as_mut_ptr() as *const [i32; 2],
                    0,
                    0,
                    0,
                    0,
                    x_1,
                    y_0,
                ) as i32;
                let mut old_0: i32 = sample_lut(
                    grain_lut,
                    offsets.as_mut_ptr() as *const [i32; 2],
                    0,
                    0,
                    0,
                    1,
                    x_1,
                    y_0,
                ) as i32;
                grain_1 = round2(
                    old_0 * w[y_0 as usize][0] + grain_1 * w[y_0 as usize][1],
                    5 as u64,
                );
                grain_1 = iclip(grain_1, grain_min, grain_max);
                let src_1: *const pixel = src_row
                    .offset((y_0 as isize * PXSTRIDE(stride)) as isize)
                    .offset(x_1 as isize)
                    .offset(bx as isize);
                let dst_1: *mut pixel = dst_row
                    .offset((y_0 as isize * PXSTRIDE(stride)) as isize)
                    .offset(x_1 as isize)
                    .offset(bx as isize);
                let noise_1: i32 = round2(
                    *scaling.offset(*src_1 as isize) as i32 * grain_1,
                    (*data).scaling_shift as u64,
                ) as i32;
                *dst_1 = iclip(*src_1 as i32 + noise_1, min_value, max_value) as pixel;
                x_1 += 1;
            }
            let mut x_2: i32 = 0;
            while x_2 < xstart {
                let mut top: i32 = sample_lut(
                    grain_lut,
                    offsets.as_mut_ptr() as *const [i32; 2],
                    0,
                    0,
                    0,
                    1,
                    x_2,
                    y_0,
                ) as i32;
                let mut old_1: i32 = sample_lut(
                    grain_lut,
                    offsets.as_mut_ptr() as *const [i32; 2],
                    0,
                    0,
                    1,
                    1,
                    x_2,
                    y_0,
                ) as i32;
                top = round2(
                    old_1 * w[x_2 as usize][0] + top * w[x_2 as usize][1],
                    5 as u64,
                );
                top = iclip(top, grain_min, grain_max);
                let mut grain_2: i32 = sample_lut(
                    grain_lut,
                    offsets.as_mut_ptr() as *const [i32; 2],
                    0,
                    0,
                    0,
                    0,
                    x_2,
                    y_0,
                ) as i32;
                old_1 = sample_lut(
                    grain_lut,
                    offsets.as_mut_ptr() as *const [i32; 2],
                    0,
                    0,
                    1,
                    0,
                    x_2,
                    y_0,
                ) as i32;
                grain_2 = round2(
                    old_1 * w[x_2 as usize][0] + grain_2 * w[x_2 as usize][1],
                    5 as u64,
                );
                grain_2 = iclip(grain_2, grain_min, grain_max);
                grain_2 = round2(
                    top * w[y_0 as usize][0] + grain_2 * w[y_0 as usize][1],
                    5 as u64,
                );
                grain_2 = iclip(grain_2, grain_min, grain_max);
                let src_2: *const pixel = src_row
                    .offset((y_0 as isize * PXSTRIDE(stride)) as isize)
                    .offset(x_2 as isize)
                    .offset(bx as isize);
                let dst_2: *mut pixel = dst_row
                    .offset((y_0 as isize * PXSTRIDE(stride)) as isize)
                    .offset(x_2 as isize)
                    .offset(bx as isize);
                let noise_2: i32 = round2(
                    *scaling.offset(*src_2 as isize) as i32 * grain_2,
                    (*data).scaling_shift as u64,
                ) as i32;
                *dst_2 = iclip(*src_2 as i32 + noise_2, min_value, max_value) as pixel;
                x_2 += 1;
            }
            y_0 += 1;
        }
        bx = bx.wrapping_add(FG_BLOCK_SIZE as u32);
    }
}
#[inline(never)]
unsafe extern "C" fn fguv_32x32xn_c(
    dst_row: *mut pixel,
    src_row: *const pixel,
    stride: isize,
    data: *const Dav1dFilmGrainData,
    pw: usize,
    mut scaling: *const u8,
    mut grain_lut: *const [entry; 82],
    bh: i32,
    row_num: i32,
    luma_row: *const pixel,
    luma_stride: isize,
    uv: i32,
    is_id: i32,
    sx: i32,
    sy: i32,
    bitdepth_max: i32,
) {
    let rows: i32 = 1 + ((*data).overlap_flag != 0 && row_num > 0) as i32;
    let bitdepth_min_8: i32 = 32 - clz(bitdepth_max as u32) as i32 - 8;
    let grain_ctr: i32 = 128 << bitdepth_min_8;
    let grain_min: i32 = -grain_ctr;
    let grain_max: i32 = grain_ctr - 1;
    let mut min_value: i32 = 0;
    let mut max_value: i32 = 0;
    if (*data).clip_to_restricted_range != 0 {
        min_value = 16 << bitdepth_min_8;
        max_value = (if is_id != 0 { 235 } else { 240 }) << bitdepth_min_8;
    } else {
        min_value = 0;
        max_value = bitdepth_max;
    }
    let mut seed: [u32; 2] = [0; 2];
    let mut i: i32 = 0;
    while i < rows {
        seed[i as usize] = (*data).seed;
        seed[i as usize] ^= (((row_num - i) * 37 + 178 & 0xff) << 8) as u32;
        seed[i as usize] ^= ((row_num - i) * 173 + 105 & 0xff) as u32;
        i += 1;
    }
    if !((stride as usize)
        .wrapping_rem((32 as usize).wrapping_mul(::core::mem::size_of::<pixel>() as usize))
        == 0 as usize) as i32 as core::ffi::c_long
        != 0
    {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"fguv_32x32xn_c\0"))
                .as_ptr(),
            b"filmgrain_tmpl.c\0" as *const u8 as *const core::ffi::c_char,
            309,
            b"stride % (FG_BLOCK_SIZE * sizeof(pixel)) == 0\0" as *const u8
                as *const core::ffi::c_char,
        );
    } else {
    };
    let mut offsets: [[i32; 2]; 2] = [[0; 2]; 2];
    let mut bx: u32 = 0 as u32;
    while (bx as usize) < pw {
        let bw: i32 = imin(FG_BLOCK_SIZE >> sx, pw.wrapping_sub(bx as usize) as i32) as i32;
        if (*data).overlap_flag != 0 && bx != 0 {
            let mut i_0: i32 = 0;
            while i_0 < rows {
                offsets[1][i_0 as usize] = offsets[0][i_0 as usize];
                i_0 += 1;
            }
        }
        let mut i_1: i32 = 0;
        while i_1 < rows {
            offsets[0][i_1 as usize] =
                get_random_number(8, &raw mut *seed.as_mut_ptr().offset(i_1 as isize));
            i_1 += 1;
        }
        let ystart: i32 = if (*data).overlap_flag != 0 && row_num != 0 {
            imin(2 >> sy, bh) as i32
        } else {
            0
        };
        let xstart: i32 = if (*data).overlap_flag != 0 && bx != 0 {
            imin(2 >> sx, bw) as i32
        } else {
            0
        };
        static w: [[[i32; 2]; 2]; 2] = [[[27, 17], [17, 27]], [[23, 22], [0; 2]]];
        let mut y: i32 = ystart;
        while y < bh {
            let mut x: i32 = xstart;
            while x < bw {
                let mut grain: i32 = sample_lut(
                    grain_lut,
                    offsets.as_mut_ptr() as *const [i32; 2],
                    sx,
                    sy,
                    0,
                    0,
                    x,
                    y,
                ) as i32;
                let lx: i32 = (bx.wrapping_add(x as u32) << sx) as i32;
                let ly: i32 = y << sy;
                let luma: *const pixel = luma_row
                    .offset((ly as isize * PXSTRIDE(luma_stride)) as isize)
                    .offset(lx as isize);
                let mut avg: pixel = *luma.offset(0);
                if sx != 0 {
                    avg = (avg as i32 + *luma.offset(1) as i32 + 1 >> 1) as pixel;
                }
                let src: *const pixel = src_row
                    .offset((y as isize * PXSTRIDE(stride)) as isize)
                    .offset(bx.wrapping_add(x as u32) as isize);
                let dst: *mut pixel = dst_row
                    .offset((y as isize * PXSTRIDE(stride)) as isize)
                    .offset(bx.wrapping_add(x as u32) as isize);
                let mut val: i32 = avg as i32;
                if (*data).chroma_scaling_from_luma == 0 {
                    let combined: i32 = avg as i32 * (*data).uv_luma_mult[uv as usize]
                        + *src as i32 * (*data).uv_mult[uv as usize];
                    val = iclip(
                        (combined >> 6) + (*data).uv_offset[uv as usize] * (1 << bitdepth_min_8),
                        0,
                        bitdepth_max,
                    );
                }
                let noise: i32 = round2(
                    *scaling.offset(val as isize) as i32 * grain,
                    (*data).scaling_shift as u64,
                ) as i32;
                *dst = iclip(*src as i32 + noise, min_value, max_value) as pixel;
                x += 1;
            }
            let mut x_0: i32 = 0;
            while x_0 < xstart {
                let mut grain_0: i32 = sample_lut(
                    grain_lut,
                    offsets.as_mut_ptr() as *const [i32; 2],
                    sx,
                    sy,
                    0,
                    0,
                    x_0,
                    y,
                ) as i32;
                let mut old: i32 = sample_lut(
                    grain_lut,
                    offsets.as_mut_ptr() as *const [i32; 2],
                    sx,
                    sy,
                    1,
                    0,
                    x_0,
                    y,
                ) as i32;
                grain_0 = round2(
                    old * w[sx as usize][x_0 as usize][0]
                        + grain_0 * w[sx as usize][x_0 as usize][1],
                    5 as u64,
                );
                grain_0 = iclip(grain_0, grain_min, grain_max);
                let lx_0: i32 = (bx.wrapping_add(x_0 as u32) << sx) as i32;
                let ly_0: i32 = y << sy;
                let luma_0: *const pixel = luma_row
                    .offset((ly_0 as isize * PXSTRIDE(luma_stride)) as isize)
                    .offset(lx_0 as isize);
                let mut avg_0: pixel = *luma_0.offset(0);
                if sx != 0 {
                    avg_0 = (avg_0 as i32 + *luma_0.offset(1) as i32 + 1 >> 1) as pixel;
                }
                let src_0: *const pixel = src_row
                    .offset((y as isize * PXSTRIDE(stride)) as isize)
                    .offset(bx.wrapping_add(x_0 as u32) as isize);
                let dst_0: *mut pixel = dst_row
                    .offset((y as isize * PXSTRIDE(stride)) as isize)
                    .offset(bx.wrapping_add(x_0 as u32) as isize);
                let mut val_0: i32 = avg_0 as i32;
                if (*data).chroma_scaling_from_luma == 0 {
                    let combined_0: i32 = avg_0 as i32 * (*data).uv_luma_mult[uv as usize]
                        + *src_0 as i32 * (*data).uv_mult[uv as usize];
                    val_0 = iclip(
                        (combined_0 >> 6) + (*data).uv_offset[uv as usize] * (1 << bitdepth_min_8),
                        0,
                        bitdepth_max,
                    );
                }
                let noise_0: i32 = round2(
                    *scaling.offset(val_0 as isize) as i32 * grain_0,
                    (*data).scaling_shift as u64,
                ) as i32;
                *dst_0 = iclip(*src_0 as i32 + noise_0, min_value, max_value) as pixel;
                x_0 += 1;
            }
            y += 1;
        }
        let mut y_0: i32 = 0;
        while y_0 < ystart {
            let mut x_1: i32 = xstart;
            while x_1 < bw {
                let mut grain_1: i32 = sample_lut(
                    grain_lut,
                    offsets.as_mut_ptr() as *const [i32; 2],
                    sx,
                    sy,
                    0,
                    0,
                    x_1,
                    y_0,
                ) as i32;
                let mut old_0: i32 = sample_lut(
                    grain_lut,
                    offsets.as_mut_ptr() as *const [i32; 2],
                    sx,
                    sy,
                    0,
                    1,
                    x_1,
                    y_0,
                ) as i32;
                grain_1 = round2(
                    old_0 * w[sy as usize][y_0 as usize][0]
                        + grain_1 * w[sy as usize][y_0 as usize][1],
                    5 as u64,
                );
                grain_1 = iclip(grain_1, grain_min, grain_max);
                let lx_1: i32 = (bx.wrapping_add(x_1 as u32) << sx) as i32;
                let ly_1: i32 = y_0 << sy;
                let luma_1: *const pixel = luma_row
                    .offset((ly_1 as isize * PXSTRIDE(luma_stride)) as isize)
                    .offset(lx_1 as isize);
                let mut avg_1: pixel = *luma_1.offset(0);
                if sx != 0 {
                    avg_1 = (avg_1 as i32 + *luma_1.offset(1) as i32 + 1 >> 1) as pixel;
                }
                let src_1: *const pixel = src_row
                    .offset((y_0 as isize * PXSTRIDE(stride)) as isize)
                    .offset(bx.wrapping_add(x_1 as u32) as isize);
                let dst_1: *mut pixel = dst_row
                    .offset((y_0 as isize * PXSTRIDE(stride)) as isize)
                    .offset(bx.wrapping_add(x_1 as u32) as isize);
                let mut val_1: i32 = avg_1 as i32;
                if (*data).chroma_scaling_from_luma == 0 {
                    let combined_1: i32 = avg_1 as i32 * (*data).uv_luma_mult[uv as usize]
                        + *src_1 as i32 * (*data).uv_mult[uv as usize];
                    val_1 = iclip(
                        (combined_1 >> 6) + (*data).uv_offset[uv as usize] * (1 << bitdepth_min_8),
                        0,
                        bitdepth_max,
                    );
                }
                let noise_1: i32 = round2(
                    *scaling.offset(val_1 as isize) as i32 * grain_1,
                    (*data).scaling_shift as u64,
                ) as i32;
                *dst_1 = iclip(*src_1 as i32 + noise_1, min_value, max_value) as pixel;
                x_1 += 1;
            }
            let mut x_2: i32 = 0;
            while x_2 < xstart {
                let mut top: i32 = sample_lut(
                    grain_lut,
                    offsets.as_mut_ptr() as *const [i32; 2],
                    sx,
                    sy,
                    0,
                    1,
                    x_2,
                    y_0,
                ) as i32;
                let mut old_1: i32 = sample_lut(
                    grain_lut,
                    offsets.as_mut_ptr() as *const [i32; 2],
                    sx,
                    sy,
                    1,
                    1,
                    x_2,
                    y_0,
                ) as i32;
                top = round2(
                    old_1 * w[sx as usize][x_2 as usize][0] + top * w[sx as usize][x_2 as usize][1],
                    5 as u64,
                );
                top = iclip(top, grain_min, grain_max);
                let mut grain_2: i32 = sample_lut(
                    grain_lut,
                    offsets.as_mut_ptr() as *const [i32; 2],
                    sx,
                    sy,
                    0,
                    0,
                    x_2,
                    y_0,
                ) as i32;
                old_1 = sample_lut(
                    grain_lut,
                    offsets.as_mut_ptr() as *const [i32; 2],
                    sx,
                    sy,
                    1,
                    0,
                    x_2,
                    y_0,
                ) as i32;
                grain_2 = round2(
                    old_1 * w[sx as usize][x_2 as usize][0]
                        + grain_2 * w[sx as usize][x_2 as usize][1],
                    5 as u64,
                );
                grain_2 = iclip(grain_2, grain_min, grain_max);
                grain_2 = round2(
                    top * w[sy as usize][y_0 as usize][0]
                        + grain_2 * w[sy as usize][y_0 as usize][1],
                    5 as u64,
                );
                grain_2 = iclip(grain_2, grain_min, grain_max);
                let lx_2: i32 = (bx.wrapping_add(x_2 as u32) << sx) as i32;
                let ly_2: i32 = y_0 << sy;
                let luma_2: *const pixel = luma_row
                    .offset((ly_2 as isize * PXSTRIDE(luma_stride)) as isize)
                    .offset(lx_2 as isize);
                let mut avg_2: pixel = *luma_2.offset(0);
                if sx != 0 {
                    avg_2 = (avg_2 as i32 + *luma_2.offset(1) as i32 + 1 >> 1) as pixel;
                }
                let src_2: *const pixel = src_row
                    .offset((y_0 as isize * PXSTRIDE(stride)) as isize)
                    .offset(bx.wrapping_add(x_2 as u32) as isize);
                let dst_2: *mut pixel = dst_row
                    .offset((y_0 as isize * PXSTRIDE(stride)) as isize)
                    .offset(bx.wrapping_add(x_2 as u32) as isize);
                let mut val_2: i32 = avg_2 as i32;
                if (*data).chroma_scaling_from_luma == 0 {
                    let combined_2: i32 = avg_2 as i32 * (*data).uv_luma_mult[uv as usize]
                        + *src_2 as i32 * (*data).uv_mult[uv as usize];
                    val_2 = iclip(
                        (combined_2 >> 6) + (*data).uv_offset[uv as usize] * (1 << bitdepth_min_8),
                        0,
                        bitdepth_max,
                    );
                }
                let noise_2: i32 = round2(
                    *scaling.offset(val_2 as isize) as i32 * grain_2,
                    (*data).scaling_shift as u64,
                ) as i32;
                *dst_2 = iclip(*src_2 as i32 + noise_2, min_value, max_value) as pixel;
                x_2 += 1;
            }
            y_0 += 1;
        }
        bx = bx.wrapping_add((FG_BLOCK_SIZE >> sx) as u32);
    }
}
unsafe extern "C" fn fguv_32x32xn_420_c(
    mut dst_row: *mut pixel,
    mut src_row: *const pixel,
    mut stride: isize,
    mut data: *const Dav1dFilmGrainData,
    mut pw: usize,
    mut scaling: *const u8,
    mut grain_lut: *const [entry; 82],
    mut bh: i32,
    mut row_num: i32,
    mut luma_row: *const pixel,
    mut luma_stride: isize,
    mut uv_pl: i32,
    mut is_id: i32,
    bitdepth_max: i32,
) {
    fguv_32x32xn_c(
        dst_row,
        src_row,
        stride,
        data,
        pw,
        scaling,
        grain_lut,
        bh,
        row_num,
        luma_row,
        luma_stride,
        uv_pl,
        is_id,
        1,
        1,
        bitdepth_max,
    );
}
unsafe extern "C" fn fguv_32x32xn_422_c(
    mut dst_row: *mut pixel,
    mut src_row: *const pixel,
    mut stride: isize,
    mut data: *const Dav1dFilmGrainData,
    mut pw: usize,
    mut scaling: *const u8,
    mut grain_lut: *const [entry; 82],
    mut bh: i32,
    mut row_num: i32,
    mut luma_row: *const pixel,
    mut luma_stride: isize,
    mut uv_pl: i32,
    mut is_id: i32,
    bitdepth_max: i32,
) {
    fguv_32x32xn_c(
        dst_row,
        src_row,
        stride,
        data,
        pw,
        scaling,
        grain_lut,
        bh,
        row_num,
        luma_row,
        luma_stride,
        uv_pl,
        is_id,
        1,
        0,
        bitdepth_max,
    );
}
unsafe extern "C" fn fguv_32x32xn_444_c(
    mut dst_row: *mut pixel,
    mut src_row: *const pixel,
    mut stride: isize,
    mut data: *const Dav1dFilmGrainData,
    mut pw: usize,
    mut scaling: *const u8,
    mut grain_lut: *const [entry; 82],
    mut bh: i32,
    mut row_num: i32,
    mut luma_row: *const pixel,
    mut luma_stride: isize,
    mut uv_pl: i32,
    mut is_id: i32,
    bitdepth_max: i32,
) {
    fguv_32x32xn_c(
        dst_row,
        src_row,
        stride,
        data,
        pw,
        scaling,
        grain_lut,
        bh,
        row_num,
        luma_row,
        luma_stride,
        uv_pl,
        is_id,
        0,
        0,
        bitdepth_max,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_film_grain_dsp_init_16bpc"
)]
#[cold]
pub unsafe extern "C" fn dav1d_film_grain_dsp_init_16bpc(c: *mut Dav1dFilmGrainDSPContext) {
    (*c).generate_grain_y = Some(generate_grain_y_c);
    (*c).generate_grain_uv[(DAV1D_PIXEL_LAYOUT_I420 as i32 - 1) as usize] =
        Some(generate_grain_uv_420_c);
    (*c).generate_grain_uv[(DAV1D_PIXEL_LAYOUT_I422 as i32 - 1) as usize] =
        Some(generate_grain_uv_422_c);
    (*c).generate_grain_uv[(DAV1D_PIXEL_LAYOUT_I444 as i32 - 1) as usize] =
        Some(generate_grain_uv_444_c);
    (*c).fgy_32x32xn = Some(fgy_32x32xn_c);
    (*c).fguv_32x32xn[(DAV1D_PIXEL_LAYOUT_I420 as i32 - 1) as usize] = Some(fguv_32x32xn_420_c);
    (*c).fguv_32x32xn[(DAV1D_PIXEL_LAYOUT_I422 as i32 - 1) as usize] = Some(fguv_32x32xn_422_c);
    (*c).fguv_32x32xn[(DAV1D_PIXEL_LAYOUT_I444 as i32 - 1) as usize] = Some(fguv_32x32xn_444_c);
}
