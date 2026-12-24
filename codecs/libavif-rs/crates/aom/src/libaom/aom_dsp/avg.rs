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

// Ported from upstream/aom/aom_dsp/avg.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use libc::abs;

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_minmax_8x8_c")]
pub unsafe extern "C-unwind" fn aom_minmax_8x8_c(
    mut s: *const u8,
    p: i32,
    mut d: *const u8,
    dp: i32,
    min: *mut i32,
    max: *mut i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    *min = 255;
    *max = 0;
    i = 0;
    while i < 8 {
        j = 0;
        while j < 8 {
            let diff: i32 = abs(*s.offset(j as isize) as i32 - *d.offset(j as isize) as i32);
            *min = if diff < *min { diff } else { *min };
            *max = if diff > *max { diff } else { *max };
            j += 1;
        }
        i += 1;
        s = s.offset(p as isize);
        d = d.offset(dp as isize);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_avg_4x4_c")]
pub unsafe extern "C-unwind" fn aom_avg_4x4_c(mut s: *const u8, p: i32) -> u32 {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut sum: i32 = 0;
    i = 0;
    while i < 4 {
        j = 0;
        while j < 4 {
            sum += *s.offset(j as isize) as i32;
            j += 1;
        }
        i += 1;
        s = s.offset(p as isize);
    }
    return (sum + 8 >> 4) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_avg_8x8_c")]
pub unsafe extern "C-unwind" fn aom_avg_8x8_c(mut s: *const u8, p: i32) -> u32 {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut sum: i32 = 0;
    i = 0;
    while i < 8 {
        j = 0;
        while j < 8 {
            sum += *s.offset(j as isize) as i32;
            j += 1;
        }
        i += 1;
        s = s.offset(p as isize);
    }
    return (sum + 32 >> 6) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_avg_8x8_quad_c")]
pub unsafe extern "C-unwind" fn aom_avg_8x8_quad_c(
    s: *const u8,
    p: i32,
    x16_idx: i32,
    y16_idx: i32,
    avg: *mut i32,
) {
    let mut k: i32 = 0;
    while k < 4 {
        let x8_idx: i32 = x16_idx + ((k & 1) << 3);
        let y8_idx: i32 = y16_idx + ((k >> 1) << 3);
        let s_tmp: *const u8 = s.offset((y8_idx * p) as isize).offset(x8_idx as isize);
        *avg.offset(k as isize) = aom_avg_8x8_c(s_tmp, p) as i32;
        k += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_avg_8x8_c")]
pub unsafe extern "C-unwind" fn aom_highbd_avg_8x8_c(s8: *const u8, p: i32) -> u32 {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut sum: i32 = 0;
    let mut s: *const u16 = ((s8 as usize) << 1) as *mut u16;
    i = 0;
    while i < 8 {
        j = 0;
        while j < 8 {
            sum += *s.offset(j as isize) as i32;
            j += 1;
        }
        i += 1;
        s = s.offset(p as isize);
    }
    return (sum + 32 >> 6) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_avg_4x4_c")]
pub unsafe extern "C-unwind" fn aom_highbd_avg_4x4_c(s8: *const u8, p: i32) -> u32 {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut sum: i32 = 0;
    let mut s: *const u16 = ((s8 as usize) << 1) as *mut u16;
    i = 0;
    while i < 4 {
        j = 0;
        while j < 4 {
            sum += *s.offset(j as isize) as i32;
            j += 1;
        }
        i += 1;
        s = s.offset(p as isize);
    }
    return (sum + 8 >> 4) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_minmax_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_minmax_8x8_c(
    s8: *const u8,
    p: i32,
    d8: *const u8,
    dp: i32,
    min: *mut i32,
    max: *mut i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut s: *const u16 = ((s8 as usize) << 1) as *mut u16;
    let mut d: *const u16 = ((d8 as usize) << 1) as *mut u16;
    *min = 65535;
    *max = 0;
    i = 0;
    while i < 8 {
        j = 0;
        while j < 8 {
            let diff: i32 = abs(*s.offset(j as isize) as i32 - *d.offset(j as isize) as i32);
            *min = if diff < *min { diff } else { *min };
            *max = if diff > *max { diff } else { *max };
            j += 1;
        }
        i += 1;
        s = s.offset(p as isize);
        d = d.offset(dp as isize);
    }
}
unsafe extern "C-unwind" fn hadamard_col4(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut i16,
) {
    let b0: i16 = (*src_diff.offset((0 as isize * src_stride) as isize) as i32
        + *src_diff.offset((1 as isize * src_stride) as isize) as i32
        >> 1) as i16;
    let b1: i16 = (*src_diff.offset((0 as isize * src_stride) as isize) as i32
        - *src_diff.offset((1 as isize * src_stride) as isize) as i32
        >> 1) as i16;
    let b2: i16 = (*src_diff.offset((2 as isize * src_stride) as isize) as i32
        + *src_diff.offset((3 as isize * src_stride) as isize) as i32
        >> 1) as i16;
    let b3: i16 = (*src_diff.offset((2 as isize * src_stride) as isize) as i32
        - *src_diff.offset((3 as isize * src_stride) as isize) as i32
        >> 1) as i16;
    *coeff.offset(0) = (b0 as i32 + b2 as i32) as i16;
    *coeff.offset(1) = (b1 as i32 + b3 as i32) as i16;
    *coeff.offset(2) = (b0 as i32 - b2 as i32) as i16;
    *coeff.offset(3) = (b1 as i32 - b3 as i32) as i16;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_hadamard_4x4_c")]
pub unsafe extern "C-unwind" fn aom_hadamard_4x4_c(
    mut src_diff: *const i16,
    src_stride: isize,
    coeff: *mut tran_low_t,
) {
    let mut idx: i32 = 0;
    let mut buffer: [i16; 16] = [0; 16];
    let mut buffer2: [i16; 16] = [0; 16];
    let mut tmp_buf: *mut i16 = &raw mut *buffer.as_mut_ptr().offset(0) as *mut i16;
    idx = 0;
    while idx < 4 {
        hadamard_col4(src_diff, src_stride, tmp_buf);
        tmp_buf = tmp_buf.offset(4);
        src_diff = src_diff.offset(1);
        idx += 1;
    }
    tmp_buf = &raw mut *buffer.as_mut_ptr().offset(0) as *mut i16;
    idx = 0;
    while idx < 4 {
        hadamard_col4(
            tmp_buf,
            4 as isize,
            buffer2.as_mut_ptr().offset((4 * idx) as isize),
        );
        tmp_buf = tmp_buf.offset(1);
        idx += 1;
    }
    let mut i: i32 = 0;
    while i < 4 {
        let mut j: i32 = 0;
        while j < 4 {
            *coeff.offset((i * 4 + j) as isize) = buffer2[(j * 4 + i) as usize] as tran_low_t;
            j += 1;
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn hadamard_col8(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut i16,
) {
    let b0: i16 = (*src_diff.offset((0 as isize * src_stride) as isize) as i32
        + *src_diff.offset((1 as isize * src_stride) as isize) as i32) as i16;
    let b1: i16 = (*src_diff.offset((0 as isize * src_stride) as isize) as i32
        - *src_diff.offset((1 as isize * src_stride) as isize) as i32) as i16;
    let b2: i16 = (*src_diff.offset((2 as isize * src_stride) as isize) as i32
        + *src_diff.offset((3 as isize * src_stride) as isize) as i32) as i16;
    let b3: i16 = (*src_diff.offset((2 as isize * src_stride) as isize) as i32
        - *src_diff.offset((3 as isize * src_stride) as isize) as i32) as i16;
    let b4: i16 = (*src_diff.offset((4 as isize * src_stride) as isize) as i32
        + *src_diff.offset((5 as isize * src_stride) as isize) as i32) as i16;
    let b5: i16 = (*src_diff.offset((4 as isize * src_stride) as isize) as i32
        - *src_diff.offset((5 as isize * src_stride) as isize) as i32) as i16;
    let b6: i16 = (*src_diff.offset((6 as isize * src_stride) as isize) as i32
        + *src_diff.offset((7 as isize * src_stride) as isize) as i32) as i16;
    let b7: i16 = (*src_diff.offset((6 as isize * src_stride) as isize) as i32
        - *src_diff.offset((7 as isize * src_stride) as isize) as i32) as i16;
    let c0: i16 = (b0 as i32 + b2 as i32) as i16;
    let c1: i16 = (b1 as i32 + b3 as i32) as i16;
    let c2: i16 = (b0 as i32 - b2 as i32) as i16;
    let c3: i16 = (b1 as i32 - b3 as i32) as i16;
    let c4: i16 = (b4 as i32 + b6 as i32) as i16;
    let c5: i16 = (b5 as i32 + b7 as i32) as i16;
    let c6: i16 = (b4 as i32 - b6 as i32) as i16;
    let c7: i16 = (b5 as i32 - b7 as i32) as i16;
    *coeff.offset(0) = (c0 as i32 + c4 as i32) as i16;
    *coeff.offset(7) = (c1 as i32 + c5 as i32) as i16;
    *coeff.offset(3) = (c2 as i32 + c6 as i32) as i16;
    *coeff.offset(4) = (c3 as i32 + c7 as i32) as i16;
    *coeff.offset(2) = (c0 as i32 - c4 as i32) as i16;
    *coeff.offset(6) = (c1 as i32 - c5 as i32) as i16;
    *coeff.offset(1) = (c2 as i32 - c6 as i32) as i16;
    *coeff.offset(5) = (c3 as i32 - c7 as i32) as i16;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_hadamard_8x8_c")]
pub unsafe extern "C-unwind" fn aom_hadamard_8x8_c(
    mut src_diff: *const i16,
    src_stride: isize,
    coeff: *mut tran_low_t,
) {
    let mut idx: i32 = 0;
    let mut buffer: [i16; 64] = [0; 64];
    let mut buffer2: [i16; 64] = [0; 64];
    let mut tmp_buf: *mut i16 = &raw mut *buffer.as_mut_ptr().offset(0) as *mut i16;
    idx = 0;
    while idx < 8 {
        hadamard_col8(src_diff, src_stride, tmp_buf);
        tmp_buf = tmp_buf.offset(8);
        src_diff = src_diff.offset(1);
        idx += 1;
    }
    tmp_buf = &raw mut *buffer.as_mut_ptr().offset(0) as *mut i16;
    idx = 0;
    while idx < 8 {
        hadamard_col8(
            tmp_buf,
            8 as isize,
            buffer2.as_mut_ptr().offset((8 * idx) as isize),
        );
        tmp_buf = tmp_buf.offset(1);
        idx += 1;
    }
    let mut i: i32 = 0;
    while i < 8 {
        let mut j: i32 = 0;
        while j < 8 {
            *coeff.offset((i * 8 + j) as isize) = buffer2[(j * 8 + i) as usize] as tran_low_t;
            j += 1;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_hadamard_lp_8x8_c")]
pub unsafe extern "C-unwind" fn aom_hadamard_lp_8x8_c(
    mut src_diff: *const i16,
    src_stride: isize,
    coeff: *mut i16,
) {
    let mut buffer: [i16; 64] = [0; 64];
    let mut buffer2: [i16; 64] = [0; 64];
    let mut tmp_buf: *mut i16 = &raw mut *buffer.as_mut_ptr().offset(0) as *mut i16;
    let mut idx: i32 = 0;
    while idx < 8 {
        hadamard_col8(src_diff, src_stride, tmp_buf);
        tmp_buf = tmp_buf.offset(8);
        src_diff = src_diff.offset(1);
        idx += 1;
    }
    tmp_buf = &raw mut *buffer.as_mut_ptr().offset(0) as *mut i16;
    let mut idx_0: i32 = 0;
    while idx_0 < 8 {
        hadamard_col8(
            tmp_buf,
            8 as isize,
            buffer2.as_mut_ptr().offset((8 * idx_0) as isize),
        );
        tmp_buf = tmp_buf.offset(1);
        idx_0 += 1;
    }
    let mut idx_1: i32 = 0;
    while idx_1 < 64 {
        *coeff.offset(idx_1 as isize) = buffer2[idx_1 as usize];
        idx_1 += 1;
    }
    let mut i: i32 = 0;
    while i < 8 {
        let mut j: i32 = 0;
        while j < 8 {
            *coeff.offset((i * 8 + j) as isize) = buffer2[(j * 8 + i) as usize];
            j += 1;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_hadamard_lp_8x8_dual_c"
)]
pub unsafe extern "C-unwind" fn aom_hadamard_lp_8x8_dual_c(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut i16,
) {
    let mut i: i32 = 0;
    while i < 2 {
        aom_hadamard_lp_8x8_c(
            src_diff.offset((i * 8) as isize),
            src_stride,
            coeff.offset((i * 64) as isize),
        );
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_hadamard_16x16_c")]
pub unsafe extern "C-unwind" fn aom_hadamard_16x16_c(
    src_diff: *const i16,
    src_stride: isize,
    mut coeff: *mut tran_low_t,
) {
    let mut idx: i32 = 0;
    idx = 0;
    while idx < 4 {
        let src_ptr: *const i16 = src_diff
            .offset((((idx >> 1) * 8) as isize * src_stride) as isize)
            .offset(((idx & 0x1) * 8) as isize);
        aom_hadamard_8x8_c(src_ptr, src_stride, coeff.offset((idx * 64) as isize));
        idx += 1;
    }
    idx = 0;
    while idx < 64 {
        let a0: tran_low_t = *coeff.offset(0);
        let a1: tran_low_t = *coeff.offset(64);
        let a2: tran_low_t = *coeff.offset(128);
        let a3: tran_low_t = *coeff.offset(192);
        let b0: tran_low_t = a0 + a1 >> 1;
        let b1: tran_low_t = a0 - a1 >> 1;
        let b2: tran_low_t = a2 + a3 >> 1;
        let b3: tran_low_t = a2 - a3 >> 1;
        *coeff.offset(0) = b0 + b2;
        *coeff.offset(64) = b1 + b3;
        *coeff.offset(128) = b0 - b2;
        *coeff.offset(192) = b1 - b3;
        coeff = coeff.offset(1);
        idx += 1;
    }
    coeff = coeff.offset(-(64 as isize));
    let mut i: i32 = 0;
    while i < 16 {
        let mut j: i32 = 0;
        while j < 4 {
            let temp: tran_low_t = *coeff.offset((i * 16 + 4 + j) as isize);
            *coeff.offset((i * 16 + 4 + j) as isize) = *coeff.offset((i * 16 + 8 + j) as isize);
            *coeff.offset((i * 16 + 8 + j) as isize) = temp;
            j += 1;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_hadamard_lp_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_hadamard_lp_16x16_c(
    src_diff: *const i16,
    src_stride: isize,
    mut coeff: *mut i16,
) {
    let mut idx: i32 = 0;
    while idx < 4 {
        let src_ptr: *const i16 = src_diff
            .offset((((idx >> 1) * 8) as isize * src_stride) as isize)
            .offset(((idx & 0x1) * 8) as isize);
        aom_hadamard_lp_8x8_c(src_ptr, src_stride, coeff.offset((idx * 64) as isize));
        idx += 1;
    }
    let mut idx_0: i32 = 0;
    while idx_0 < 64 {
        let a0: i16 = *coeff.offset(0);
        let a1: i16 = *coeff.offset(64);
        let a2: i16 = *coeff.offset(128);
        let a3: i16 = *coeff.offset(192);
        let b0: i16 = (a0 as i32 + a1 as i32 >> 1) as i16;
        let b1: i16 = (a0 as i32 - a1 as i32 >> 1) as i16;
        let b2: i16 = (a2 as i32 + a3 as i32 >> 1) as i16;
        let b3: i16 = (a2 as i32 - a3 as i32 >> 1) as i16;
        *coeff.offset(0) = (b0 as i32 + b2 as i32) as i16;
        *coeff.offset(64) = (b1 as i32 + b3 as i32) as i16;
        *coeff.offset(128) = (b0 as i32 - b2 as i32) as i16;
        *coeff.offset(192) = (b1 as i32 - b3 as i32) as i16;
        coeff = coeff.offset(1);
        idx_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_hadamard_32x32_c")]
pub unsafe extern "C-unwind" fn aom_hadamard_32x32_c(
    src_diff: *const i16,
    src_stride: isize,
    mut coeff: *mut tran_low_t,
) {
    let mut idx: i32 = 0;
    idx = 0;
    while idx < 4 {
        let src_ptr: *const i16 = src_diff
            .offset((((idx >> 1) * 16) as isize * src_stride) as isize)
            .offset(((idx & 0x1) * 16) as isize);
        aom_hadamard_16x16_c(src_ptr, src_stride, coeff.offset((idx * 256) as isize));
        idx += 1;
    }
    idx = 0;
    while idx < 256 {
        let a0: tran_low_t = *coeff.offset(0);
        let a1: tran_low_t = *coeff.offset(256);
        let a2: tran_low_t = *coeff.offset(512);
        let a3: tran_low_t = *coeff.offset(768);
        let b0: tran_low_t = a0 + a1 >> 2;
        let b1: tran_low_t = a0 - a1 >> 2;
        let b2: tran_low_t = a2 + a3 >> 2;
        let b3: tran_low_t = a2 - a3 >> 2;
        *coeff.offset(0) = b0 + b2;
        *coeff.offset(256) = b1 + b3;
        *coeff.offset(512) = b0 - b2;
        *coeff.offset(768) = b1 - b3;
        coeff = coeff.offset(1);
        idx += 1;
    }
}
unsafe extern "C-unwind" fn hadamard_highbd_col8_first_pass(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut i16,
) {
    let b0: i16 = (*src_diff.offset((0 as isize * src_stride) as isize) as i32
        + *src_diff.offset((1 as isize * src_stride) as isize) as i32) as i16;
    let b1: i16 = (*src_diff.offset((0 as isize * src_stride) as isize) as i32
        - *src_diff.offset((1 as isize * src_stride) as isize) as i32) as i16;
    let b2: i16 = (*src_diff.offset((2 as isize * src_stride) as isize) as i32
        + *src_diff.offset((3 as isize * src_stride) as isize) as i32) as i16;
    let b3: i16 = (*src_diff.offset((2 as isize * src_stride) as isize) as i32
        - *src_diff.offset((3 as isize * src_stride) as isize) as i32) as i16;
    let b4: i16 = (*src_diff.offset((4 as isize * src_stride) as isize) as i32
        + *src_diff.offset((5 as isize * src_stride) as isize) as i32) as i16;
    let b5: i16 = (*src_diff.offset((4 as isize * src_stride) as isize) as i32
        - *src_diff.offset((5 as isize * src_stride) as isize) as i32) as i16;
    let b6: i16 = (*src_diff.offset((6 as isize * src_stride) as isize) as i32
        + *src_diff.offset((7 as isize * src_stride) as isize) as i32) as i16;
    let b7: i16 = (*src_diff.offset((6 as isize * src_stride) as isize) as i32
        - *src_diff.offset((7 as isize * src_stride) as isize) as i32) as i16;
    let c0: i16 = (b0 as i32 + b2 as i32) as i16;
    let c1: i16 = (b1 as i32 + b3 as i32) as i16;
    let c2: i16 = (b0 as i32 - b2 as i32) as i16;
    let c3: i16 = (b1 as i32 - b3 as i32) as i16;
    let c4: i16 = (b4 as i32 + b6 as i32) as i16;
    let c5: i16 = (b5 as i32 + b7 as i32) as i16;
    let c6: i16 = (b4 as i32 - b6 as i32) as i16;
    let c7: i16 = (b5 as i32 - b7 as i32) as i16;
    *coeff.offset(0) = (c0 as i32 + c4 as i32) as i16;
    *coeff.offset(7) = (c1 as i32 + c5 as i32) as i16;
    *coeff.offset(3) = (c2 as i32 + c6 as i32) as i16;
    *coeff.offset(4) = (c3 as i32 + c7 as i32) as i16;
    *coeff.offset(2) = (c0 as i32 - c4 as i32) as i16;
    *coeff.offset(6) = (c1 as i32 - c5 as i32) as i16;
    *coeff.offset(1) = (c2 as i32 - c6 as i32) as i16;
    *coeff.offset(5) = (c3 as i32 - c7 as i32) as i16;
}
unsafe extern "C-unwind" fn hadamard_highbd_col8_second_pass(
    src_diff: *const i16,
    src_stride: isize,
    coeff: *mut i32,
) {
    let b0: i32 = *src_diff.offset((0 as isize * src_stride) as isize) as i32
        + *src_diff.offset((1 as isize * src_stride) as isize) as i32;
    let b1: i32 = *src_diff.offset((0 as isize * src_stride) as isize) as i32
        - *src_diff.offset((1 as isize * src_stride) as isize) as i32;
    let b2: i32 = *src_diff.offset((2 as isize * src_stride) as isize) as i32
        + *src_diff.offset((3 as isize * src_stride) as isize) as i32;
    let b3: i32 = *src_diff.offset((2 as isize * src_stride) as isize) as i32
        - *src_diff.offset((3 as isize * src_stride) as isize) as i32;
    let b4: i32 = *src_diff.offset((4 as isize * src_stride) as isize) as i32
        + *src_diff.offset((5 as isize * src_stride) as isize) as i32;
    let b5: i32 = *src_diff.offset((4 as isize * src_stride) as isize) as i32
        - *src_diff.offset((5 as isize * src_stride) as isize) as i32;
    let b6: i32 = *src_diff.offset((6 as isize * src_stride) as isize) as i32
        + *src_diff.offset((7 as isize * src_stride) as isize) as i32;
    let b7: i32 = *src_diff.offset((6 as isize * src_stride) as isize) as i32
        - *src_diff.offset((7 as isize * src_stride) as isize) as i32;
    let c0: i32 = b0 + b2;
    let c1: i32 = b1 + b3;
    let c2: i32 = b0 - b2;
    let c3: i32 = b1 - b3;
    let c4: i32 = b4 + b6;
    let c5: i32 = b5 + b7;
    let c6: i32 = b4 - b6;
    let c7: i32 = b5 - b7;
    *coeff.offset(0) = c0 + c4;
    *coeff.offset(7) = c1 + c5;
    *coeff.offset(3) = c2 + c6;
    *coeff.offset(4) = c3 + c7;
    *coeff.offset(2) = c0 - c4;
    *coeff.offset(6) = c1 - c5;
    *coeff.offset(1) = c2 - c6;
    *coeff.offset(5) = c3 - c7;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_hadamard_8x8_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_hadamard_8x8_c(
    mut src_diff: *const i16,
    src_stride: isize,
    coeff: *mut tran_low_t,
) {
    let mut idx: i32 = 0;
    let mut buffer: [i16; 64] = [0; 64];
    let mut buffer2: [i32; 64] = [0; 64];
    let mut tmp_buf: *mut i16 = &raw mut *buffer.as_mut_ptr().offset(0) as *mut i16;
    idx = 0;
    while idx < 8 {
        hadamard_highbd_col8_first_pass(src_diff, src_stride, tmp_buf);
        tmp_buf = tmp_buf.offset(8);
        src_diff = src_diff.offset(1);
        idx += 1;
    }
    tmp_buf = &raw mut *buffer.as_mut_ptr().offset(0) as *mut i16;
    idx = 0;
    while idx < 8 {
        hadamard_highbd_col8_second_pass(
            tmp_buf,
            8 as isize,
            buffer2.as_mut_ptr().offset((8 * idx) as isize),
        );
        tmp_buf = tmp_buf.offset(1);
        idx += 1;
    }
    idx = 0;
    while idx < 64 {
        *coeff.offset(idx as isize) = buffer2[idx as usize];
        idx += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_hadamard_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_hadamard_16x16_c(
    src_diff: *const i16,
    src_stride: isize,
    mut coeff: *mut tran_low_t,
) {
    let mut idx: i32 = 0;
    idx = 0;
    while idx < 4 {
        let src_ptr: *const i16 = src_diff
            .offset((((idx >> 1) * 8) as isize * src_stride) as isize)
            .offset(((idx & 0x1) * 8) as isize);
        aom_highbd_hadamard_8x8_c(src_ptr, src_stride, coeff.offset((idx * 64) as isize));
        idx += 1;
    }
    idx = 0;
    while idx < 64 {
        let a0: tran_low_t = *coeff.offset(0);
        let a1: tran_low_t = *coeff.offset(64);
        let a2: tran_low_t = *coeff.offset(128);
        let a3: tran_low_t = *coeff.offset(192);
        let b0: tran_low_t = a0 + a1 >> 1;
        let b1: tran_low_t = a0 - a1 >> 1;
        let b2: tran_low_t = a2 + a3 >> 1;
        let b3: tran_low_t = a2 - a3 >> 1;
        *coeff.offset(0) = b0 + b2;
        *coeff.offset(64) = b1 + b3;
        *coeff.offset(128) = b0 - b2;
        *coeff.offset(192) = b1 - b3;
        coeff = coeff.offset(1);
        idx += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_hadamard_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_hadamard_32x32_c(
    src_diff: *const i16,
    src_stride: isize,
    mut coeff: *mut tran_low_t,
) {
    let mut idx: i32 = 0;
    idx = 0;
    while idx < 4 {
        let src_ptr: *const i16 = src_diff
            .offset((((idx >> 1) * 16) as isize * src_stride) as isize)
            .offset(((idx & 0x1) * 16) as isize);
        aom_highbd_hadamard_16x16_c(src_ptr, src_stride, coeff.offset((idx * 256) as isize));
        idx += 1;
    }
    idx = 0;
    while idx < 256 {
        let a0: tran_low_t = *coeff.offset(0);
        let a1: tran_low_t = *coeff.offset(256);
        let a2: tran_low_t = *coeff.offset(512);
        let a3: tran_low_t = *coeff.offset(768);
        let b0: tran_low_t = a0 + a1 >> 2;
        let b1: tran_low_t = a0 - a1 >> 2;
        let b2: tran_low_t = a2 + a3 >> 2;
        let b3: tran_low_t = a2 - a3 >> 2;
        *coeff.offset(0) = b0 + b2;
        *coeff.offset(256) = b1 + b3;
        *coeff.offset(512) = b0 - b2;
        *coeff.offset(768) = b1 - b3;
        coeff = coeff.offset(1);
        idx += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_satd_c")]
pub unsafe extern "C-unwind" fn aom_satd_c(coeff: *const tran_low_t, length: i32) -> i32 {
    let mut i: i32 = 0;
    let mut satd: i32 = 0;
    i = 0;
    while i < length {
        satd += abs(*coeff.offset(i as isize));
        i += 1;
    }
    return satd;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_satd_lp_c")]
pub unsafe extern "C-unwind" fn aom_satd_lp_c(coeff: *const i16, length: i32) -> i32 {
    let mut satd: i32 = 0;
    let mut i: i32 = 0;
    while i < length {
        satd += abs(*coeff.offset(i as isize) as i32);
        i += 1;
    }
    return satd;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_int_pro_row_c")]
pub unsafe extern "C-unwind" fn aom_int_pro_row_c(
    hbuf: *mut i16,
    mut ref_0: *const u8,
    ref_stride: i32,
    width: i32,
    height: i32,
    norm_factor: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(height >= 2) {
        crate::platform::ferrisma_assert_fail(
            b"height >= 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/avg.c\0" as *const u8 as *const core::ffi::c_char,
            532 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"aom_int_pro_row_c\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut idx: i32 = 0;
    while idx < width {
        *hbuf.offset(idx as isize) = 0 as i16;
        let mut i: i32 = 0;
        while i < height {
            let fresh0 = &raw mut *hbuf.offset(idx as isize);
            *fresh0 = (*fresh0 as i32 + *ref_0.offset((i * ref_stride) as isize) as i32) as i16;
            i += 1;
        }
        let fresh1 = &raw mut *hbuf.offset(idx as isize);
        *fresh1 = (*fresh1 as i32 >> norm_factor) as i16;
        ref_0 = ref_0.offset(1);
        idx += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_int_pro_col_c")]
pub unsafe extern "C-unwind" fn aom_int_pro_col_c(
    vbuf: *mut i16,
    mut ref_0: *const u8,
    ref_stride: i32,
    width: i32,
    height: i32,
    norm_factor: i32,
) {
    let mut ht: i32 = 0;
    while ht < height {
        let mut sum: i16 = 0 as i16;
        let mut idx: i32 = 0;
        while idx < width {
            sum = (sum as i32 + *ref_0.offset(idx as isize) as i32) as i16;
            idx += 1;
        }
        *vbuf.offset(ht as isize) = (sum as i32 >> norm_factor) as i16;
        ref_0 = ref_0.offset(ref_stride as isize);
        ht += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_vector_var_c")]
pub unsafe extern "C-unwind" fn aom_vector_var_c(
    ref_0: *const i16,
    src: *const i16,
    bwl: i32,
) -> i32 {
    let mut i: i32 = 0;
    let width: i32 = 4 << bwl;
    let mut sse: i32 = 0;
    let mut mean: i32 = 0;
    let mut var: i32 = 0;
    i = 0;
    while i < width {
        let diff: i32 = *ref_0.offset(i as isize) as i32 - *src.offset(i as isize) as i32;
        mean += diff;
        sse += diff * diff;
        i += 1;
    }
    let mean_abs: u32 = abs(mean) as u32;
    var = (sse as u32).wrapping_sub(mean_abs.wrapping_mul(mean_abs) >> bwl + 2) as i32;
    return var;
}
