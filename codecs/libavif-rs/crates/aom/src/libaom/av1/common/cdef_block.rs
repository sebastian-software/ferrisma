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

// Ported from upstream/aom/av1/common/cdef_block.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::aom_dsp_common::clamp;
use crate::aom_ports::bitops::get_msb;
use crate::av1::common::av1_rtcd::{
    cdef_filter_16_0, cdef_filter_16_1, cdef_filter_16_2, cdef_filter_16_3, cdef_filter_8_0,
    cdef_filter_8_1, cdef_filter_8_2, cdef_filter_8_3, cdef_find_dir, cdef_find_dir_dual,
};
use crate::types::*;
use libc::{abs, memcpy};

#[inline]
extern "C-unwind" fn sign(i: i32) -> i32 {
    return if i < 0 { -1 } else { 1 };
}
#[inline]
unsafe extern "C-unwind" fn constrain(diff: i32, threshold: i32, damping: i32) -> i32 {
    if threshold == 0 {
        return 0;
    }
    let mut shift: i32 = damping - get_msb(threshold as u32);
    shift = if 0 > shift { 0 } else { shift };
    return sign(diff) * clamp(threshold - (abs(diff) >> shift), 0, abs(diff));
}
static cdef_directions_padded: crate::platform::Aligned16<[[i32; 2]; 12]> =
    crate::platform::Aligned16([
        [1 * CDEF_BSTRIDE + 0, 2 * CDEF_BSTRIDE + 0],
        [1 * CDEF_BSTRIDE + 0, 2 * CDEF_BSTRIDE - 1],
        [-1 * CDEF_BSTRIDE + 1, -2 * CDEF_BSTRIDE + 2],
        [0 * CDEF_BSTRIDE + 1, -1 * CDEF_BSTRIDE + 2],
        [0 * CDEF_BSTRIDE + 1, 0 * CDEF_BSTRIDE + 2],
        [0 * CDEF_BSTRIDE + 1, 1 * CDEF_BSTRIDE + 2],
        [1 * CDEF_BSTRIDE + 1, 2 * CDEF_BSTRIDE + 2],
        [1 * CDEF_BSTRIDE + 0, 2 * CDEF_BSTRIDE + 1],
        [1 * CDEF_BSTRIDE + 0, 2 * CDEF_BSTRIDE + 0],
        [1 * CDEF_BSTRIDE + 0, 2 * CDEF_BSTRIDE - 1],
        [-1 * CDEF_BSTRIDE + 1, -2 * CDEF_BSTRIDE + 2],
        [0 * CDEF_BSTRIDE + 1, -1 * CDEF_BSTRIDE + 2],
    ]);
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_directions")]
pub static mut cdef_directions: *const [i32; 2] = 0 as *const [i32; 2];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_find_dir_c")]
pub unsafe extern "C-unwind" fn cdef_find_dir_c(
    img: *const u16,
    stride: i32,
    var: *mut i32,
    coeff_shift: i32,
) -> i32 {
    let mut i: i32 = 0;
    let mut cost: [i32; 8] = [0; 8];
    let mut partial: [[i32; 15]; 8] = [
        [0; 15], [0; 15], [0; 15], [0; 15], [0; 15], [0; 15], [0; 15], [0; 15],
    ];
    let mut best_cost: i32 = 0;
    let mut best_dir: i32 = 0;
    static div_table: [i32; 9] = [0, 840, 420, 280, 210, 168, 140, 120, 105];
    i = 0;
    while i < 8 {
        let mut j: i32 = 0;
        j = 0;
        while j < 8 {
            let mut x: i32 = 0;
            x = (*img.offset((i * stride + j) as isize) as i32 >> coeff_shift) - 128;
            partial[0][(i + j) as usize] += x;
            partial[1][(i + j / 2) as usize] += x;
            partial[2][i as usize] += x;
            partial[3][(3 + i - j / 2) as usize] += x;
            partial[4][(7 + i - j) as usize] += x;
            partial[5][(3 - i / 2 + j) as usize] += x;
            partial[6][j as usize] += x;
            partial[7][(i / 2 + j) as usize] += x;
            j += 1;
        }
        i += 1;
    }
    i = 0;
    while i < 8 {
        cost[2] = (cost[2] as i32 + partial[2][i as usize] * partial[2][i as usize]) as i32;
        cost[6] = (cost[6] as i32 + partial[6][i as usize] * partial[6][i as usize]) as i32;
        i += 1;
    }
    cost[2] = (cost[2] as i32 * div_table[8]) as i32;
    cost[6] = (cost[6] as i32 * div_table[8]) as i32;
    i = 0;
    while i < 7 {
        cost[0] = (cost[0] as i32
            + (partial[0][i as usize] * partial[0][i as usize]
                + partial[0][(14 - i) as usize] * partial[0][(14 - i) as usize])
                * div_table[(i + 1) as usize]) as i32;
        cost[4] = (cost[4] as i32
            + (partial[4][i as usize] * partial[4][i as usize]
                + partial[4][(14 - i) as usize] * partial[4][(14 - i) as usize])
                * div_table[(i + 1) as usize]) as i32;
        i += 1;
    }
    cost[0] = (cost[0] as i32 + partial[0][7] * partial[0][7] * div_table[8]) as i32;
    cost[4] = (cost[4] as i32 + partial[4][7] * partial[4][7] * div_table[8]) as i32;
    i = 1;
    while i < 8 {
        let mut j_0: i32 = 0;
        j_0 = 0;
        while j_0 < 4 + 1 {
            cost[i as usize] = (cost[i as usize] as i32
                + partial[i as usize][(3 + j_0) as usize] * partial[i as usize][(3 + j_0) as usize])
                as i32;
            j_0 += 1;
        }
        cost[i as usize] = (cost[i as usize] as i32 * div_table[8]) as i32;
        j_0 = 0;
        while j_0 < 4 - 1 {
            cost[i as usize] = (cost[i as usize] as i32
                + (partial[i as usize][j_0 as usize] * partial[i as usize][j_0 as usize]
                    + partial[i as usize][(10 - j_0) as usize]
                        * partial[i as usize][(10 - j_0) as usize])
                    * div_table[(2 * j_0 + 2) as usize]) as i32;
            j_0 += 1;
        }
        i += 2;
    }
    i = 0;
    while i < 8 {
        if cost[i as usize] > best_cost {
            best_cost = cost[i as usize];
            best_dir = i;
        }
        i += 1;
    }
    *var = best_cost - cost[(best_dir + 4 & 7) as usize];
    *var >>= 10;
    return best_dir;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_find_dir_dual_c")]
pub unsafe extern "C-unwind" fn cdef_find_dir_dual_c(
    img1: *const u16,
    img2: *const u16,
    stride: i32,
    var1: *mut i32,
    var2: *mut i32,
    coeff_shift: i32,
    out1: *mut i32,
    out2: *mut i32,
) {
    *out1 = cdef_find_dir_c(img1, stride, var1, coeff_shift);
    *out2 = cdef_find_dir_c(img2, stride, var2, coeff_shift);
}
/// `cdef_directions[i][j]`, for the SIMD kernels: `i` may range over -2..=9,
/// because the pointer is two entries into `cdef_directions_padded`.
///
/// # Safety
///
/// `i` is in that range.
#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
#[inline(always)]
pub(crate) unsafe fn cdef_dir(i: i32, j: usize) -> i32 {
    (*cdef_directions.offset(i as isize))[j]
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_pri_taps")]
pub static cdef_pri_taps: [[i32; 2]; 2] = [[4, 2], [3, 3]];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_sec_taps")]
pub static cdef_sec_taps: [i32; 2] = [2, 1];
unsafe extern "C-unwind" fn cdef_filter_block_internal(
    dst8: *mut u8,
    dst16: *mut u16,
    dstride: i32,
    in_0: *const u16,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: i32,
    block_height: i32,
    enable_primary: i32,
    enable_secondary: i32,
) {
    let clipping_required: i32 = (enable_primary != 0 && enable_secondary != 0) as i32;
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut k: i32 = 0;
    let s: i32 = CDEF_BSTRIDE;
    let pri_taps: *const i32 = (cdef_pri_taps[(pri_strength >> coeff_shift & 1) as usize]).as_ptr();
    let sec_taps: *const i32 = cdef_sec_taps.as_ptr();
    i = 0;
    while i < block_height {
        j = 0;
        while j < block_width {
            let mut sum: i16 = 0 as i16;
            let mut y: i16 = 0;
            let x: i16 = *in_0.offset((i * s + j) as isize) as i16;
            let mut max: i32 = x as i32;
            let mut min: i32 = x as i32;
            k = 0;
            while k < 2 {
                if enable_primary != 0 {
                    let p0: i16 = *in_0.offset(
                        (i * s + j + (*cdef_directions.offset(dir as isize))[k as usize]) as isize,
                    ) as i16;
                    let p1: i16 = *in_0.offset(
                        (i * s + j - (*cdef_directions.offset(dir as isize))[k as usize]) as isize,
                    ) as i16;
                    sum = (sum as i32
                        + *pri_taps.offset(k as isize)
                            * constrain(p0 as i32 - x as i32, pri_strength, pri_damping))
                        as i16;
                    sum = (sum as i32
                        + *pri_taps.offset(k as isize)
                            * constrain(p1 as i32 - x as i32, pri_strength, pri_damping))
                        as i16;
                    if clipping_required != 0 {
                        if p0 as i32 != CDEF_VERY_LARGE {
                            max = if p0 as i32 > max { p0 as i32 } else { max };
                        }
                        if p1 as i32 != CDEF_VERY_LARGE {
                            max = if p1 as i32 > max { p1 as i32 } else { max };
                        }
                        min = if (p0 as i32) < min { p0 as i32 } else { min };
                        min = if (p1 as i32) < min { p1 as i32 } else { min };
                    }
                }
                if enable_secondary != 0 {
                    let s0: i16 = *in_0.offset(
                        (i * s + j + (*cdef_directions.offset((dir + 2) as isize))[k as usize])
                            as isize,
                    ) as i16;
                    let s1: i16 = *in_0.offset(
                        (i * s + j - (*cdef_directions.offset((dir + 2) as isize))[k as usize])
                            as isize,
                    ) as i16;
                    let s2: i16 = *in_0.offset(
                        (i * s + j + (*cdef_directions.offset((dir - 2) as isize))[k as usize])
                            as isize,
                    ) as i16;
                    let s3: i16 = *in_0.offset(
                        (i * s + j - (*cdef_directions.offset((dir - 2) as isize))[k as usize])
                            as isize,
                    ) as i16;
                    if clipping_required != 0 {
                        if s0 as i32 != CDEF_VERY_LARGE {
                            max = if s0 as i32 > max { s0 as i32 } else { max };
                        }
                        if s1 as i32 != CDEF_VERY_LARGE {
                            max = if s1 as i32 > max { s1 as i32 } else { max };
                        }
                        if s2 as i32 != CDEF_VERY_LARGE {
                            max = if s2 as i32 > max { s2 as i32 } else { max };
                        }
                        if s3 as i32 != CDEF_VERY_LARGE {
                            max = if s3 as i32 > max { s3 as i32 } else { max };
                        }
                        min = if (s0 as i32) < min { s0 as i32 } else { min };
                        min = if (s1 as i32) < min { s1 as i32 } else { min };
                        min = if (s2 as i32) < min { s2 as i32 } else { min };
                        min = if (s3 as i32) < min { s3 as i32 } else { min };
                    }
                    sum = (sum as i32
                        + *sec_taps.offset(k as isize)
                            * constrain(s0 as i32 - x as i32, sec_strength, sec_damping))
                        as i16;
                    sum = (sum as i32
                        + *sec_taps.offset(k as isize)
                            * constrain(s1 as i32 - x as i32, sec_strength, sec_damping))
                        as i16;
                    sum = (sum as i32
                        + *sec_taps.offset(k as isize)
                            * constrain(s2 as i32 - x as i32, sec_strength, sec_damping))
                        as i16;
                    sum = (sum as i32
                        + *sec_taps.offset(k as isize)
                            * constrain(s3 as i32 - x as i32, sec_strength, sec_damping))
                        as i16;
                }
                k += 1;
            }
            y = (x as i32 + (8 + sum as i32 - ((sum as i32) < 0) as i32 >> 4)) as i16;
            if clipping_required != 0 {
                y = clamp(y as i32, min, max) as i16;
            }
            if !dst8.is_null() {
                *dst8.offset((i * dstride + j) as isize) = y as u8;
            } else {
                *dst16.offset((i * dstride + j) as isize) = y as u16;
            }
            j += 1;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_filter_8_0_c")]
pub unsafe extern "C-unwind" fn cdef_filter_8_0_c(
    dst8: *mut core::ffi::c_void,
    dstride: i32,
    in_0: *const u16,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: i32,
    block_height: i32,
) {
    cdef_filter_block_internal(
        dst8 as *mut u8,
        0 as *mut u16,
        dstride,
        in_0,
        pri_strength,
        sec_strength,
        dir,
        pri_damping,
        sec_damping,
        coeff_shift,
        block_width,
        block_height,
        1,
        1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_filter_8_1_c")]
pub unsafe extern "C-unwind" fn cdef_filter_8_1_c(
    dst8: *mut core::ffi::c_void,
    dstride: i32,
    in_0: *const u16,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: i32,
    block_height: i32,
) {
    cdef_filter_block_internal(
        dst8 as *mut u8,
        0 as *mut u16,
        dstride,
        in_0,
        pri_strength,
        sec_strength,
        dir,
        pri_damping,
        sec_damping,
        coeff_shift,
        block_width,
        block_height,
        1,
        0,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_filter_8_2_c")]
pub unsafe extern "C-unwind" fn cdef_filter_8_2_c(
    dst8: *mut core::ffi::c_void,
    dstride: i32,
    in_0: *const u16,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: i32,
    block_height: i32,
) {
    cdef_filter_block_internal(
        dst8 as *mut u8,
        0 as *mut u16,
        dstride,
        in_0,
        pri_strength,
        sec_strength,
        dir,
        pri_damping,
        sec_damping,
        coeff_shift,
        block_width,
        block_height,
        0,
        1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_filter_8_3_c")]
pub unsafe extern "C-unwind" fn cdef_filter_8_3_c(
    dst8: *mut core::ffi::c_void,
    dstride: i32,
    in_0: *const u16,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: i32,
    block_height: i32,
) {
    cdef_filter_block_internal(
        dst8 as *mut u8,
        0 as *mut u16,
        dstride,
        in_0,
        pri_strength,
        sec_strength,
        dir,
        pri_damping,
        sec_damping,
        coeff_shift,
        block_width,
        block_height,
        0,
        0,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_filter_16_0_c")]
pub unsafe extern "C-unwind" fn cdef_filter_16_0_c(
    dst16: *mut core::ffi::c_void,
    dstride: i32,
    in_0: *const u16,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: i32,
    block_height: i32,
) {
    cdef_filter_block_internal(
        0 as *mut u8,
        dst16 as *mut u16,
        dstride,
        in_0,
        pri_strength,
        sec_strength,
        dir,
        pri_damping,
        sec_damping,
        coeff_shift,
        block_width,
        block_height,
        1,
        1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_filter_16_1_c")]
pub unsafe extern "C-unwind" fn cdef_filter_16_1_c(
    dst16: *mut core::ffi::c_void,
    dstride: i32,
    in_0: *const u16,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: i32,
    block_height: i32,
) {
    cdef_filter_block_internal(
        0 as *mut u8,
        dst16 as *mut u16,
        dstride,
        in_0,
        pri_strength,
        sec_strength,
        dir,
        pri_damping,
        sec_damping,
        coeff_shift,
        block_width,
        block_height,
        1,
        0,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_filter_16_2_c")]
pub unsafe extern "C-unwind" fn cdef_filter_16_2_c(
    dst16: *mut core::ffi::c_void,
    dstride: i32,
    in_0: *const u16,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: i32,
    block_height: i32,
) {
    cdef_filter_block_internal(
        0 as *mut u8,
        dst16 as *mut u16,
        dstride,
        in_0,
        pri_strength,
        sec_strength,
        dir,
        pri_damping,
        sec_damping,
        coeff_shift,
        block_width,
        block_height,
        0,
        1,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_cdef_filter_16_3_c")]
pub unsafe extern "C-unwind" fn cdef_filter_16_3_c(
    dst16: *mut core::ffi::c_void,
    dstride: i32,
    in_0: *const u16,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: i32,
    block_height: i32,
) {
    cdef_filter_block_internal(
        0 as *mut u8,
        dst16 as *mut u16,
        dstride,
        in_0,
        pri_strength,
        sec_strength,
        dir,
        pri_damping,
        sec_damping,
        coeff_shift,
        block_width,
        block_height,
        0,
        0,
    );
}
#[inline]
extern "C-unwind" fn adjust_strength(strength: i32, var: i32) -> i32 {
    let i: i32 = if var >> 6 != 0 {
        if get_msb((var >> 6) as u32) < 12 {
            get_msb((var >> 6) as u32) as i32
        } else {
            12
        }
    } else {
        0
    };
    return if var != 0 {
        strength * (4 + i) + 8 >> 4
    } else {
        0
    };
}
#[inline]
unsafe extern "C-unwind" fn aom_cdef_find_dir(
    in_0: *const u16,
    dlist: *mut cdef_list,
    var: *mut [i32; 16],
    cdef_count: i32,
    coeff_shift: i32,
    dir: *mut [i32; 16],
) {
    let mut bi: i32 = 0;
    bi = 0;
    while bi < cdef_count - 1 {
        let by: i32 = (*dlist.offset(bi as isize)).by as i32;
        let bx: i32 = (*dlist.offset(bi as isize)).bx as i32;
        let by2: i32 = (*dlist.offset((bi + 1) as isize)).by as i32;
        let bx2: i32 = (*dlist.offset((bi + 1) as isize)).bx as i32;
        let pos1: i32 = 8 * by * CDEF_BSTRIDE + 8 * bx;
        let pos2: i32 = 8 * by2 * CDEF_BSTRIDE + 8 * bx2;
        cdef_find_dir_dual.expect("non-null function pointer")(
            &*in_0.offset(pos1 as isize),
            &*in_0.offset(pos2 as isize),
            CDEF_BSTRIDE,
            &raw mut *(*var.offset(by as isize)).as_mut_ptr().offset(bx as isize),
            &raw mut *(*var.offset(by2 as isize))
                .as_mut_ptr()
                .offset(bx2 as isize),
            coeff_shift,
            &raw mut *(*dir.offset(by as isize)).as_mut_ptr().offset(bx as isize),
            &raw mut *(*dir.offset(by2 as isize))
                .as_mut_ptr()
                .offset(bx2 as isize),
        );
        bi += 2;
    }
    if cdef_count % 2 != 0 {
        let by_0: i32 = (*dlist.offset(bi as isize)).by as i32;
        let bx_0: i32 = (*dlist.offset(bi as isize)).bx as i32;
        (*dir.offset(by_0 as isize))[bx_0 as usize] = cdef_find_dir
            .expect("non-null function pointer")(
            &*in_0.offset((8 * by_0 * CDEF_BSTRIDE + 8 * bx_0) as isize),
            CDEF_BSTRIDE,
            &raw mut *(*var.offset(by_0 as isize))
                .as_mut_ptr()
                .offset(bx_0 as isize),
            coeff_shift,
        );
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_cdef_filter_fb")]
pub unsafe extern "C-unwind" fn av1_cdef_filter_fb(
    dst8: *mut u8,
    dst16: *mut u16,
    dstride: i32,
    in_0: *const u16,
    xdec: i32,
    ydec: i32,
    dir: *mut [i32; 16],
    dirinit: *mut i32,
    var: *mut [i32; 16],
    pli: i32,
    dlist: *mut cdef_list,
    cdef_count: i32,
    level: i32,
    mut sec_strength: i32,
    mut damping: i32,
    coeff_shift: i32,
) {
    let mut bi: i32 = 0;
    let mut bx: i32 = 0;
    let mut by: i32 = 0;
    let pri_strength: i32 = level << coeff_shift;
    sec_strength <<= coeff_shift;
    damping += coeff_shift - (pli != AOM_PLANE_Y) as i32;
    let bw_log2: i32 = 3 - xdec;
    let bh_log2: i32 = 3 - ydec;
    if !dirinit.is_null() && pri_strength == 0 && sec_strength == 0 {
        bi = 0;
        while bi < cdef_count {
            by = (*dlist.offset(bi as isize)).by as i32;
            bx = (*dlist.offset(bi as isize)).bx as i32;
            let mut iy: i32 = 0;
            while iy < 1 << bh_log2 {
                memcpy(
                    &raw mut *dst16.offset(((bi << bw_log2 + bh_log2) + (iy << bw_log2)) as isize)
                        as *mut u16 as *mut core::ffi::c_void,
                    &*in_0
                        .offset((((by << bh_log2) + iy) * CDEF_BSTRIDE + (bx << bw_log2)) as isize)
                        as *const u16 as *const core::ffi::c_void,
                    ((1 as usize) << bw_log2).wrapping_mul(::core::mem::size_of::<u16>() as usize),
                );
                iy += 1;
            }
            bi += 1;
        }
        return;
    }
    if pli == 0 {
        if dirinit.is_null() || *dirinit == 0 {
            aom_cdef_find_dir(in_0, dlist, var, cdef_count, coeff_shift, dir);
            if !dirinit.is_null() {
                *dirinit = 1;
            }
        }
    }
    if pli == 1 && xdec != ydec {
        bi = 0;
        while bi < cdef_count {
            static conv422: [i32; 8] = [7, 0, 2, 4, 5, 6, 6, 6];
            static conv440: [i32; 8] = [1, 2, 2, 2, 3, 4, 6, 0];
            by = (*dlist.offset(bi as isize)).by as i32;
            bx = (*dlist.offset(bi as isize)).bx as i32;
            (*dir.offset(by as isize))[bx as usize] = *if xdec != 0 {
                core::ptr::addr_of!(conv422).cast::<i32>()
            } else {
                core::ptr::addr_of!(conv440).cast::<i32>()
            }
            .offset((*dir.offset(by as isize))[bx as usize] as isize);
            bi += 1;
        }
    }
    if !dst8.is_null() {
        let block_width: i32 = 8 >> xdec;
        let block_height: i32 = 8 >> ydec;
        let cdef_filter_fn: [cdef_filter_block_func; 4] = [
            cdef_filter_8_0,
            cdef_filter_8_1,
            cdef_filter_8_2,
            cdef_filter_8_3,
        ];
        bi = 0;
        while bi < cdef_count {
            by = (*dlist.offset(bi as isize)).by as i32;
            bx = (*dlist.offset(bi as isize)).bx as i32;
            let t: i32 = if pli != 0 {
                pri_strength
            } else {
                adjust_strength(pri_strength, (*var.offset(by as isize))[bx as usize]) as i32
            };
            let strength_index: i32 = (sec_strength == 0) as i32 | ((t == 0) as i32) << 1;
            (cdef_filter_fn[strength_index as usize]).expect("non-null function pointer")(
                &raw mut *dst8.offset(((by << bh_log2) * dstride + (bx << bw_log2)) as isize)
                    as *mut u8 as *mut core::ffi::c_void,
                dstride,
                &*in_0.offset(((by * CDEF_BSTRIDE << bh_log2) + (bx << bw_log2)) as isize),
                t,
                sec_strength,
                if pri_strength != 0 {
                    (*dir.offset(by as isize))[bx as usize]
                } else {
                    0
                },
                damping,
                damping,
                coeff_shift,
                block_width,
                block_height,
            );
            bi += 1;
        }
    } else {
        let block_width_0: i32 = 8 >> xdec;
        let block_height_0: i32 = 8 >> ydec;
        let cdef_filter_fn_0: [cdef_filter_block_func; 4] = [
            cdef_filter_16_0,
            cdef_filter_16_1,
            cdef_filter_16_2,
            cdef_filter_16_3,
        ];
        bi = 0;
        while bi < cdef_count {
            by = (*dlist.offset(bi as isize)).by as i32;
            bx = (*dlist.offset(bi as isize)).bx as i32;
            let t_0: i32 = if pli != 0 {
                pri_strength
            } else {
                adjust_strength(pri_strength, (*var.offset(by as isize))[bx as usize]) as i32
            };
            let strength_index_0: i32 = (sec_strength == 0) as i32 | ((t_0 == 0) as i32) << 1;
            (cdef_filter_fn_0[strength_index_0 as usize]).expect("non-null function pointer")(
                &raw mut *dst16.offset(
                    (if !dirinit.is_null() {
                        bi << bw_log2 + bh_log2
                    } else {
                        (by << bh_log2) * dstride + (bx << bw_log2)
                    }) as isize,
                ) as *mut u16 as *mut core::ffi::c_void,
                if !dirinit.is_null() {
                    1 << bw_log2
                } else {
                    dstride
                },
                &*in_0.offset(((by * CDEF_BSTRIDE << bh_log2) + (bx << bw_log2)) as isize),
                t_0,
                sec_strength,
                if pri_strength != 0 {
                    (*dir.offset(by as isize))[bx as usize]
                } else {
                    0
                },
                damping,
                damping,
                coeff_shift,
                block_width_0,
                block_height_0,
            );
            bi += 1;
        }
    };
}
unsafe extern "C-unwind" fn run_static_initializers() {
    cdef_directions = core::ptr::addr_of!(cdef_directions_padded.0)
        .cast::<[i32; 2]>()
        .offset(2);
}
#[used]
#[cfg_attr(target_os = "linux", link_section = ".init_array")]
#[cfg_attr(target_os = "windows", link_section = ".CRT$XCU")]
#[cfg_attr(target_os = "macos", link_section = "__DATA,__mod_init_func")]
#[cfg_attr(libavif_rs_asan, sanitize(address = "off"))]
static INIT_ARRAY: [unsafe extern "C-unwind" fn(); 1] = [run_static_initializers];

#[inline]
pub(crate) unsafe extern "C-unwind" fn fill_rect(
    dst: *mut u16,
    dstride: i32,
    v: i32,
    h: i32,
    x: u16,
) {
    let mut i: i32 = 0;
    while i < v {
        let mut j: i32 = 0;
        while j < h {
            *dst.offset((i * dstride + j) as isize) = x;
            j += 1;
        }
        i += 1;
    }
}
