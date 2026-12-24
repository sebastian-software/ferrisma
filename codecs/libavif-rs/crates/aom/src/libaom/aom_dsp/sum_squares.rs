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

// Ported from upstream/aom/aom_dsp/sum_squares.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sum_squares_2d_i16_c"
)]
pub unsafe extern "C-unwind" fn aom_sum_squares_2d_i16_c(
    mut src: *const i16,
    src_stride: i32,
    width: i32,
    height: i32,
) -> u64 {
    let mut r: i32 = 0;
    let mut c: i32 = 0;
    let mut ss: u64 = 0 as u64;
    r = 0;
    while r < height {
        c = 0;
        while c < width {
            let v: i16 = *src.offset(c as isize);
            ss = ss.wrapping_add((v as i32 * v as i32) as u64);
            c += 1;
        }
        src = src.offset(src_stride as isize);
        r += 1;
    }
    return ss;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sum_squares_i16_c")]
pub unsafe extern "C-unwind" fn aom_sum_squares_i16_c(mut src: *const i16, mut n: u32) -> u64 {
    let mut ss: u64 = 0 as u64;
    loop {
        let fresh0 = src;
        src = src.offset(1);
        let v: i16 = *fresh0;
        ss = ss.wrapping_add((v as i32 * v as i32) as u64);
        n = n.wrapping_sub(1);
        if !(n != 0) {
            break;
        }
    }
    return ss;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_var_2d_u8_c")]
pub unsafe extern "C-unwind" fn aom_var_2d_u8_c(
    mut src: *mut u8,
    src_stride: i32,
    width: i32,
    height: i32,
) -> u64 {
    let mut r: i32 = 0;
    let mut c: i32 = 0;
    let mut ss: u64 = 0 as u64;
    let mut s: u64 = 0 as u64;
    r = 0;
    while r < height {
        c = 0;
        while c < width {
            let v: u8 = *src.offset(c as isize);
            ss = ss.wrapping_add((v as i32 * v as i32) as u64);
            s = s.wrapping_add(v as u64);
            c += 1;
        }
        src = src.offset(src_stride as isize);
        r += 1;
    }
    return ss.wrapping_sub(s.wrapping_mul(s).wrapping_div((width * height) as u64));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_var_2d_u16_c")]
pub unsafe extern "C-unwind" fn aom_var_2d_u16_c(
    src: *mut u8,
    src_stride: i32,
    width: i32,
    height: i32,
) -> u64 {
    let mut srcp: *mut u16 = ((src as usize) << 1) as *mut u16;
    let mut r: i32 = 0;
    let mut c: i32 = 0;
    let mut ss: u64 = 0 as u64;
    let mut s: u64 = 0 as u64;
    r = 0;
    while r < height {
        c = 0;
        while c < width {
            let v: u16 = *srcp.offset(c as isize);
            ss = ss.wrapping_add((v as i32 * v as i32) as u64);
            s = s.wrapping_add(v as u64);
            c += 1;
        }
        srcp = srcp.offset(src_stride as isize);
        r += 1;
    }
    return ss.wrapping_sub(s.wrapping_mul(s).wrapping_div((width * height) as u64));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sum_sse_2d_i16_c")]
pub unsafe extern "C-unwind" fn aom_sum_sse_2d_i16_c(
    src: *const i16,
    src_stride: i32,
    width: i32,
    height: i32,
    sum: *mut i32,
) -> u64 {
    let mut r: i32 = 0;
    let mut c: i32 = 0;
    let mut srcp: *mut i16 = src as *mut i16;
    let mut ss: i64 = 0 as i64;
    r = 0;
    while r < height {
        c = 0;
        while c < width {
            let v: i16 = *srcp.offset(c as isize);
            ss += (v as i32 * v as i32) as i64;
            *sum += v as i32;
            c += 1;
        }
        srcp = srcp.offset(src_stride as isize);
        r += 1;
    }
    return ss as u64;
}
