/*
 * Copyright (c) 2018, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/dwt.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use libc::{abs, memcpy};

unsafe extern "C-unwind" fn analysis_53_row(
    length: i32,
    mut x: *mut tran_low_t,
    lowpass: *mut tran_low_t,
    highpass: *mut tran_low_t,
) {
    let mut n: i32 = 0;
    let mut r: tran_low_t = 0;
    let mut a: *mut tran_low_t = 0 as *mut tran_low_t;
    let mut b: *mut tran_low_t = 0 as *mut tran_low_t;
    n = length >> 1;
    b = highpass;
    a = lowpass;
    loop {
        n -= 1;
        if !(n != 0) {
            break;
        }
        let fresh7 = x;
        x = x.offset(1);
        r = *fresh7;
        let fresh8 = a;
        a = a.offset(1);
        *fresh8 = r * 2 as tran_low_t;
        let fresh9 = b;
        b = b.offset(1);
        *fresh9 = *x - (r + *x.offset(1) + 1 as tran_low_t >> 1);
        x = x.offset(1);
    }
    let fresh10 = x;
    x = x.offset(1);
    r = *fresh10;
    *a = r * 2 as tran_low_t;
    *b = *x - r;
    n = length >> 1;
    b = highpass;
    a = lowpass;
    r = *highpass;
    loop {
        let fresh11 = n;
        n = n - 1;
        if !(fresh11 != 0) {
            break;
        }
        let fresh12 = a;
        a = a.offset(1);
        *fresh12 = (*fresh12 as i32 + (r + *b + 1 as tran_low_t >> 1) as i32) as tran_low_t;
        let fresh13 = b;
        b = b.offset(1);
        r = *fresh13;
    }
}
unsafe extern "C-unwind" fn analysis_53_col(
    length: i32,
    mut x: *mut tran_low_t,
    lowpass: *mut tran_low_t,
    highpass: *mut tran_low_t,
) {
    let mut n: i32 = 0;
    let mut r: tran_low_t = 0;
    let mut a: *mut tran_low_t = 0 as *mut tran_low_t;
    let mut b: *mut tran_low_t = 0 as *mut tran_low_t;
    n = length >> 1;
    b = highpass;
    a = lowpass;
    loop {
        n -= 1;
        if !(n != 0) {
            break;
        }
        let fresh0 = x;
        x = x.offset(1);
        r = *fresh0;
        let fresh1 = a;
        a = a.offset(1);
        *fresh1 = r;
        let fresh2 = b;
        b = b.offset(1);
        *fresh2 = *x * 2 as tran_low_t - (r + *x.offset(1)) + 2 as tran_low_t >> 2;
        x = x.offset(1);
    }
    let fresh3 = x;
    x = x.offset(1);
    r = *fresh3;
    *a = r;
    *b = *x - r + 1 as tran_low_t >> 1;
    n = length >> 1;
    b = highpass;
    a = lowpass;
    r = *highpass;
    loop {
        let fresh4 = n;
        n = n - 1;
        if !(fresh4 != 0) {
            break;
        }
        let fresh5 = a;
        a = a.offset(1);
        *fresh5 = (*fresh5 as i32 + (r + *b + 1 as tran_low_t >> 1) as i32) as tran_low_t;
        let fresh6 = b;
        b = b.offset(1);
        r = *fresh6;
    }
}
unsafe extern "C-unwind" fn dyadic_analyze_53_uint8_input(
    levels: i32,
    width: i32,
    height: i32,
    x: *const u8,
    pitch_x: i32,
    c: *mut tran_low_t,
    pitch_c: i32,
    dwt_scale_bits: i32,
    hbd: i32,
) {
    let mut lv: i32 = 0;
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut nh: i32 = 0;
    let mut nw: i32 = 0;
    let mut hh: i32 = height;
    let mut hw: i32 = width;
    let mut buffer: [tran_low_t; 128] = [0; 128];
    if hbd != 0 {
        let x16: *const u16 = ((x as usize) << 1) as *mut u16;
        i = 0;
        while i < height {
            j = 0;
            while j < width {
                *c.offset((i * pitch_c + j) as isize) =
                    ((*x16.offset((i * pitch_x + j) as isize) as i32) << dwt_scale_bits)
                        as tran_low_t;
                j += 1;
            }
            i += 1;
        }
    } else {
        i = 0;
        while i < height {
            j = 0;
            while j < width {
                *c.offset((i * pitch_c + j) as isize) =
                    ((*x.offset((i * pitch_x + j) as isize) as i32) << dwt_scale_bits)
                        as tran_low_t;
                j += 1;
            }
            i += 1;
        }
    }
    lv = 0;
    while lv < levels {
        nh = hh;
        hh = hh + 1 >> 1;
        nw = hw;
        hw = hw + 1 >> 1;
        if nh < 2 || nw < 2 {
            return;
        }
        i = 0;
        while i < nh {
            memcpy(
                buffer.as_mut_ptr() as *mut core::ffi::c_void,
                &raw mut *c.offset((i * pitch_c) as isize) as *mut tran_low_t
                    as *const core::ffi::c_void,
                (nw as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
            );
            analysis_53_row(
                nw,
                buffer.as_mut_ptr(),
                &raw mut *c.offset((i * pitch_c) as isize),
                (&raw mut *c.offset((i * pitch_c) as isize) as *mut tran_low_t).offset(hw as isize),
            );
            i += 1;
        }
        j = 0;
        while j < nw {
            i = 0;
            while i < nh {
                buffer[(i + nh) as usize] = *c.offset((i * pitch_c + j) as isize);
                i += 1;
            }
            analysis_53_col(
                nh,
                buffer.as_mut_ptr().offset(nh as isize),
                buffer.as_mut_ptr(),
                buffer.as_mut_ptr().offset(hh as isize),
            );
            i = 0;
            while i < nh {
                *c.offset((i * pitch_c + j) as isize) = buffer[i as usize];
                i += 1;
            }
            j += 1;
        }
        lv += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_fdwt8x8_uint8_input_c"
)]
pub unsafe extern "C-unwind" fn av1_fdwt8x8_uint8_input_c(
    input: *const u8,
    output: *mut tran_low_t,
    stride: i32,
    hbd: i32,
) {
    dyadic_analyze_53_uint8_input(4, 8, 8, input, stride, output, 8, 2, hbd);
}
unsafe extern "C-unwind" fn haar_ac_sad(
    output: *const tran_low_t,
    bw: i32,
    bh: i32,
    stride: i32,
) -> i32 {
    let mut acsad: i32 = 0;
    let mut r: i32 = 0;
    while r < bh {
        let mut c: i32 = 0;
        while c < bw {
            if r >= bh / 2 || c >= bw / 2 {
                acsad += abs(*output.offset((r * stride + c) as isize));
            }
            c += 1;
        }
        r += 1;
    }
    return acsad;
}
unsafe extern "C-unwind" fn haar_ac_sad_8x8_uint8_input(
    input: *const u8,
    stride: i32,
    hbd: i32,
) -> i32 {
    let mut output: [tran_low_t; 64] = [0; 64];
    av1_fdwt8x8_uint8_input_c(input, output.as_mut_ptr(), stride, hbd);
    return haar_ac_sad(output.as_mut_ptr(), 8, 8, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_haar_ac_sad_mxn_uint8_input"
)]
pub unsafe extern "C-unwind" fn av1_haar_ac_sad_mxn_uint8_input(
    input: *const u8,
    stride: i32,
    hbd: i32,
    num_8x8_rows: i32,
    num_8x8_cols: i32,
) -> i64 {
    let mut wavelet_energy: i64 = 0 as i64;
    let mut r8: i32 = 0;
    while r8 < num_8x8_rows {
        let mut c8: i32 = 0;
        while c8 < num_8x8_cols {
            wavelet_energy += haar_ac_sad_8x8_uint8_input(
                input
                    .offset((c8 * 8) as isize)
                    .offset((r8 * 8 * stride) as isize),
                stride,
                hbd,
            ) as i64;
            c8 += 1;
        }
        r8 += 1;
    }
    return wavelet_energy;
}
