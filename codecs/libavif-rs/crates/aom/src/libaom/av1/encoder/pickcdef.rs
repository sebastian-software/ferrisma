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

// Ported from upstream/aom/av1/encoder/pickcdef.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_dsp_rtcd::{
    aom_mse_16xh_16bit, aom_mse_wxh_16bit, aom_mse_wxh_16bit_highbd, aom_sse,
};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc};
use crate::av1::common::cdef::{
    av1_cdef_compute_sb_list, av1_cdef_copy_sb8_16_highbd, av1_cdef_copy_sb8_16_lowbd,
};
use crate::av1::common::cdef_block::av1_cdef_filter_fb;
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::quant_common::av1_ac_quant_QTX;
use crate::av1::common::reconinter::av1_setup_dst_planes;
use crate::av1::encoder::ethread::av1_cdef_mse_calc_frame_mt;
use crate::av1::encoder::types::*;
use crate::platform::libm::roundf;
use crate::types::*;
use libc::{memcpy, memset};

#[inline]
extern "C-unwind" fn clamp(value: i32, low: i32, high: i32) -> i32 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
static mi_size_wide_log2: [u8; 22] = [
    0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 0, 2, 1, 3, 2, 4,
];
static mi_size_high_log2: [u8; 22] = [
    0, 1, 0, 1, 2, 1, 2, 3, 2, 3, 4, 3, 4, 5, 4, 5, 2, 0, 3, 1, 4, 2,
];
static block_size_wide: [u8; 22] = [
    4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64, 128, 128, 4, 16, 8, 32, 16, 64,
];
static block_size_high: [u8; 22] = [
    4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 64, 32, 64, 128, 64, 128, 16, 4, 32, 8, 64, 16,
];
#[inline]
unsafe extern "C-unwind" fn get_msb(n: u32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(n != 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"n != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_ports/bitops.h\0" as *const u8 as *const core::ffi::c_char,
            43 as u32,
            (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"get_msb\0")).as_ptr(),
        );
    } else {
    };
    return 31 ^ n.leading_zeros() as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_plane_block_size(
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) -> BLOCK_SIZE {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1194 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_x >= 0 && subsampling_x < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_x >= 0 && subsampling_x < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1195 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(subsampling_y >= 0 && subsampling_y < 2) {
        crate::platform::ferrisma_assert_fail(
            b"subsampling_y >= 0 && subsampling_y < 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1196 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"get_plane_block_size\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return av1_ss_size_lookup[bsize as usize][subsampling_x as usize][subsampling_y as usize];
}
#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
unsafe extern "C-unwind" fn fill_rect(dst: *mut u16, dstride: i32, v: i32, h: i32, x: u16) {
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
static priconv_lvl1: [i32; 8] = [0, 1, 2, 3, 5, 7, 10, 13];
static priconv_lvl2: [i32; 5] = [0, 2, 4, 8, 14];
static priconv_lvl4: [i32; 2] = [0, 11];
static priconv_lvl5: [i32; 2] = [0, 5];
static secconv_lvl3: [i32; 2] = [0, 2];
static secconv_lvl5: [i32; 1] = [0];
static nb_cdef_strengths: [i32; 7] = [
    TOTAL_STRENGTHS,
    REDUCED_TOTAL_STRENGTHS_LVL1,
    REDUCED_TOTAL_STRENGTHS_LVL2,
    REDUCED_TOTAL_STRENGTHS_LVL3,
    REDUCED_TOTAL_STRENGTHS_LVL4,
    REDUCED_TOTAL_STRENGTHS_LVL5,
    TOTAL_STRENGTHS,
];
#[inline]
unsafe extern "C-unwind" fn sb_all_skip(
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let maxr: i32 = if (*mi_params).mi_rows - mi_row < 64 >> 2 {
        (*mi_params).mi_rows - mi_row
    } else {
        64 >> 2
    };
    let maxc: i32 = if (*mi_params).mi_cols - mi_col < 64 >> 2 {
        (*mi_params).mi_cols - mi_col
    } else {
        64 >> 2
    };
    let stride: i32 = (*mi_params).mi_stride;
    let mut mbmi: *mut *mut MB_MODE_INFO = ((*mi_params).mi_grid_base)
        .offset((mi_row * stride) as isize)
        .offset(mi_col as isize);
    let mut r: i32 = 0;
    while r < maxr {
        let mut c: i32 = 0;
        while c < maxc {
            if (**mbmi.offset(c as isize)).skip_txfm == 0 {
                return 0;
            }
            c += 1;
        }
        r += 1;
        mbmi = mbmi.offset(stride as isize);
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn cdef_sb_skip(
    mi_params: *const CommonModeInfoParams,
    fbr: i32,
    fbc: i32,
) -> i32 {
    let mbmi: *const MB_MODE_INFO = *((*mi_params).mi_grid_base)
        .offset((MI_SIZE_64X64 * fbr * (*mi_params).mi_stride + MI_SIZE_64X64 * fbc) as isize);
    if sb_all_skip(mi_params, fbr * MI_SIZE_64X64, fbc * MI_SIZE_64X64) != 0 {
        return 1;
    }
    if fbc & 1 != 0
        && ((*mbmi).bsize as i32 == BLOCK_128X128 as i32
            || (*mbmi).bsize as i32 == BLOCK_128X64 as i32)
        || fbr & 1 != 0
            && ((*mbmi).bsize as i32 == BLOCK_128X128 as i32
                || (*mbmi).bsize as i32 == BLOCK_64X128 as i32)
    {
        return 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn get_cdef_filter_strengths(
    pick_method: CDEF_PICK_METHOD,
    pri_strength: *mut i32,
    sec_strength: *mut i32,
    strength_idx: i32,
) {
    let tot_sec_filter: i32 = if pick_method as u32 == CDEF_FAST_SEARCH_LVL5 as i32 as u32 {
        REDUCED_SEC_STRENGTHS_LVL5
    } else if pick_method as u32 >= CDEF_FAST_SEARCH_LVL3 as i32 as u32 {
        REDUCED_SEC_STRENGTHS_LVL3
    } else {
        CDEF_SEC_STRENGTHS
    };
    let pri_idx: i32 = strength_idx / tot_sec_filter;
    let sec_idx: i32 = strength_idx % tot_sec_filter;
    *pri_strength = pri_idx;
    *sec_strength = sec_idx;
    if pick_method as u32 == CDEF_FULL_SEARCH as i32 as u32 {
        return;
    }
    match pick_method as u32 {
        1 => {
            if cfg!(debug_assertions) as i32 != 0 && !(pri_idx < 8) {
                crate::platform::ferrisma_assert_fail(
                    b"pri_idx < REDUCED_PRI_STRENGTHS_LVL1\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8
                        as *const core::ffi::c_char,
                    46 as u32,
                    (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                        *b"get_cdef_filter_strengths\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            *pri_strength = priconv_lvl1[pri_idx as usize];
        }
        2 => {
            if cfg!(debug_assertions) as i32 != 0 && !(pri_idx < 5) {
                crate::platform::ferrisma_assert_fail(
                    b"pri_idx < REDUCED_PRI_STRENGTHS_LVL2\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8
                        as *const core::ffi::c_char,
                    50 as u32,
                    (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                        *b"get_cdef_filter_strengths\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            *pri_strength = priconv_lvl2[pri_idx as usize];
        }
        3 => {
            if cfg!(debug_assertions) as i32 != 0 && !(pri_idx < 5) {
                crate::platform::ferrisma_assert_fail(
                    b"pri_idx < REDUCED_PRI_STRENGTHS_LVL2\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8
                        as *const core::ffi::c_char,
                    54 as u32,
                    (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                        *b"get_cdef_filter_strengths\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0 && !(sec_idx < 2) {
                crate::platform::ferrisma_assert_fail(
                    b"sec_idx < REDUCED_SEC_STRENGTHS_LVL3\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8
                        as *const core::ffi::c_char,
                    55 as u32,
                    (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                        *b"get_cdef_filter_strengths\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            *pri_strength = priconv_lvl2[pri_idx as usize];
            *sec_strength = secconv_lvl3[sec_idx as usize];
        }
        4 => {
            if cfg!(debug_assertions) as i32 != 0 && !(pri_idx < 2) {
                crate::platform::ferrisma_assert_fail(
                    b"pri_idx < REDUCED_PRI_STRENGTHS_LVL4\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8
                        as *const core::ffi::c_char,
                    60 as u32,
                    (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                        *b"get_cdef_filter_strengths\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0 && !(sec_idx < 2) {
                crate::platform::ferrisma_assert_fail(
                    b"sec_idx < REDUCED_SEC_STRENGTHS_LVL3\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8
                        as *const core::ffi::c_char,
                    61 as u32,
                    (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                        *b"get_cdef_filter_strengths\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            *pri_strength = priconv_lvl4[pri_idx as usize];
            *sec_strength = secconv_lvl3[sec_idx as usize];
        }
        5 => {
            if cfg!(debug_assertions) as i32 != 0 && !(pri_idx < 2) {
                crate::platform::ferrisma_assert_fail(
                    b"pri_idx < REDUCED_PRI_STRENGTHS_LVL4\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8
                        as *const core::ffi::c_char,
                    66 as u32,
                    (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                        *b"get_cdef_filter_strengths\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0 && !(sec_idx < 1) {
                crate::platform::ferrisma_assert_fail(
                    b"sec_idx < REDUCED_SEC_STRENGTHS_LVL5\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8
                        as *const core::ffi::c_char,
                    67 as u32,
                    (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                        *b"get_cdef_filter_strengths\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            *pri_strength = priconv_lvl5[pri_idx as usize];
            *sec_strength = secconv_lvl5[sec_idx as usize];
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid CDEF search method\"\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8
                        as *const core::ffi::c_char,
                    71 as u32,
                    (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                        *b"get_cdef_filter_strengths\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    };
}
unsafe extern "C-unwind" fn search_one(
    lev: *mut i32,
    nb_strengths: i32,
    mse: *mut [u64; 64],
    sb_count: i32,
    pick_method: CDEF_PICK_METHOD,
) -> u64 {
    let mut tot_mse: [u64; 64] = [0; 64];
    let total_strengths: i32 = nb_cdef_strengths[pick_method as usize];
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut best_tot_mse: u64 = (1 as u64) << 63;
    let mut best_id: i32 = 0;
    memset(
        tot_mse.as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[u64; 64]>() as usize,
    );
    i = 0;
    while i < sb_count {
        let mut gi: i32 = 0;
        let mut best_mse: u64 = (1 as u64) << 63;
        gi = 0;
        while gi < nb_strengths {
            if (*mse.offset(i as isize))[*lev.offset(gi as isize) as usize] < best_mse {
                best_mse = (*mse.offset(i as isize))[*lev.offset(gi as isize) as usize];
            }
            gi += 1;
        }
        j = 0;
        while j < total_strengths {
            let mut best: u64 = best_mse;
            if (*mse.offset(i as isize))[j as usize] < best {
                best = (*mse.offset(i as isize))[j as usize];
            }
            tot_mse[j as usize] = (tot_mse[j as usize]).wrapping_add(best);
            j += 1;
        }
        i += 1;
    }
    j = 0;
    while j < total_strengths {
        if tot_mse[j as usize] < best_tot_mse {
            best_tot_mse = tot_mse[j as usize];
            best_id = j;
        }
        j += 1;
    }
    *lev.offset(nb_strengths as isize) = best_id;
    return best_tot_mse;
}
unsafe extern "C-unwind" fn search_one_dual(
    lev0: *mut i32,
    lev1: *mut i32,
    nb_strengths: i32,
    mse: *mut *mut [u64; 64],
    sb_count: i32,
    pick_method: CDEF_PICK_METHOD,
) -> u64 {
    let mut tot_mse: [[u64; 64]; 64] = [[0; 64]; 64];
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut best_tot_mse: u64 = (1 as u64) << 63;
    let mut best_id0: i32 = 0;
    let mut best_id1: i32 = 0;
    let total_strengths: i32 = nb_cdef_strengths[pick_method as usize];
    memset(
        tot_mse.as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[u64; 64]; 64]>() as usize,
    );
    i = 0;
    while i < sb_count {
        let mut gi: i32 = 0;
        let mut best_mse: u64 = (1 as u64) << 63;
        gi = 0;
        while gi < nb_strengths {
            let mut curr: u64 =
                (*(*mse.offset(0)).offset(i as isize))[*lev0.offset(gi as isize) as usize];
            curr = curr.wrapping_add(
                (*(*mse.offset(1)).offset(i as isize))[*lev1.offset(gi as isize) as usize],
            );
            if curr < best_mse {
                best_mse = curr;
            }
            gi += 1;
        }
        j = 0;
        while j < total_strengths {
            let mut k: i32 = 0;
            k = 0;
            while k < total_strengths {
                let mut best: u64 = best_mse;
                let mut curr_0: u64 = (*(*mse.offset(0)).offset(i as isize))[j as usize];
                curr_0 = curr_0.wrapping_add((*(*mse.offset(1)).offset(i as isize))[k as usize]);
                if curr_0 < best {
                    best = curr_0;
                }
                tot_mse[j as usize][k as usize] =
                    (tot_mse[j as usize][k as usize]).wrapping_add(best);
                k += 1;
            }
            j += 1;
        }
        i += 1;
    }
    j = 0;
    while j < total_strengths {
        let mut k_0: i32 = 0;
        k_0 = 0;
        while k_0 < total_strengths {
            if tot_mse[j as usize][k_0 as usize] < best_tot_mse {
                best_tot_mse = tot_mse[j as usize][k_0 as usize];
                best_id0 = j;
                best_id1 = k_0;
            }
            k_0 += 1;
        }
        j += 1;
    }
    *lev0.offset(nb_strengths as isize) = best_id0;
    *lev1.offset(nb_strengths as isize) = best_id1;
    return best_tot_mse;
}
unsafe extern "C-unwind" fn joint_strength_search(
    best_lev: *mut i32,
    nb_strengths: i32,
    mse: *mut [u64; 64],
    sb_count: i32,
    pick_method: CDEF_PICK_METHOD,
) -> u64 {
    let mut best_tot_mse: u64 = 0;
    let fast: i32 = (pick_method as u32 >= CDEF_FAST_SEARCH_LVL1 as i32 as u32
        && pick_method as u32 <= CDEF_FAST_SEARCH_LVL5 as i32 as u32) as i32;
    let mut i: i32 = 0;
    best_tot_mse = (1 as u64) << 63;
    i = 0;
    while i < nb_strengths {
        best_tot_mse = search_one(best_lev, i, mse, sb_count, pick_method);
        i += 1;
    }
    if fast == 0 {
        i = 0;
        while i < 4 * nb_strengths {
            let mut j: i32 = 0;
            j = 0;
            while j < nb_strengths - 1 {
                *best_lev.offset(j as isize) = *best_lev.offset((j + 1) as isize);
                j += 1;
            }
            best_tot_mse = search_one(best_lev, nb_strengths - 1, mse, sb_count, pick_method);
            i += 1;
        }
    }
    return best_tot_mse;
}
unsafe extern "C-unwind" fn joint_strength_search_dual(
    best_lev0: *mut i32,
    best_lev1: *mut i32,
    nb_strengths: i32,
    mse: *mut *mut [u64; 64],
    sb_count: i32,
    pick_method: CDEF_PICK_METHOD,
) -> u64 {
    let mut best_tot_mse: u64 = 0;
    let mut i: i32 = 0;
    best_tot_mse = (1 as u64) << 63;
    i = 0;
    while i < nb_strengths {
        best_tot_mse = search_one_dual(best_lev0, best_lev1, i, mse, sb_count, pick_method);
        i += 1;
    }
    i = 0;
    while i < 4 * nb_strengths {
        let mut j: i32 = 0;
        j = 0;
        while j < nb_strengths - 1 {
            *best_lev0.offset(j as isize) = *best_lev0.offset((j + 1) as isize);
            *best_lev1.offset(j as isize) = *best_lev1.offset((j + 1) as isize);
            j += 1;
        }
        best_tot_mse = search_one_dual(
            best_lev0,
            best_lev1,
            nb_strengths - 1,
            mse,
            sb_count,
            pick_method,
        );
        i += 1;
    }
    return best_tot_mse;
}
#[inline]
unsafe extern "C-unwind" fn init_src_params(
    src_stride: *mut i32,
    width: *mut i32,
    height: *mut i32,
    width_log2: *mut i32,
    height_log2: *mut i32,
    bsize: BLOCK_SIZE,
) {
    *src_stride = block_size_wide[bsize as usize] as i32;
    *width = block_size_wide[bsize as usize] as i32;
    *height = block_size_high[bsize as usize] as i32;
    *width_log2 = MI_SIZE_LOG2 + mi_size_wide_log2[bsize as usize] as i32;
    *height_log2 = MI_SIZE_LOG2 + mi_size_high_log2[bsize as usize] as i32;
}
unsafe extern "C-unwind" fn compute_cdef_dist_highbd(
    dst: *mut core::ffi::c_void,
    dstride: i32,
    src: *mut u16,
    dlist: *mut cdef_list,
    cdef_count: i32,
    bsize: BLOCK_SIZE,
    coeff_shift: i32,
    row: i32,
    col: i32,
) -> u64 {
    if cfg!(debug_assertions) as i32 != 0
        && !(bsize as i32 == BLOCK_4X4 as i32
            || bsize as i32 == BLOCK_4X8 as i32
            || bsize as i32 == BLOCK_8X4 as i32
            || bsize as i32 == BLOCK_8X8 as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"bsize == BLOCK_4X4 || bsize == BLOCK_4X8 || bsize == BLOCK_8X4 || bsize == BLOCK_8X8\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8
                as *const core::ffi::c_char,
            242 as u32,
            (::core::mem::transmute::<
                [u8; 25],
                [core::ffi::c_char; 25],
            >(*b"compute_cdef_dist_highbd\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut sum: u64 = 0 as u64;
    let mut bi: i32 = 0;
    let mut bx: i32 = 0;
    let mut by: i32 = 0;
    let dst16: *mut u16 = ((dst as *mut u8 as usize) << 1) as *mut u16;
    let dst_buff: *mut u16 = &raw mut *dst16.offset((row * dstride + col) as isize) as *mut u16;
    let mut src_stride: i32 = 0;
    let mut width: i32 = 0;
    let mut height: i32 = 0;
    let mut width_log2: i32 = 0;
    let mut height_log2: i32 = 0;
    init_src_params(
        &raw mut src_stride,
        &raw mut width,
        &raw mut height,
        &raw mut width_log2,
        &raw mut height_log2,
        bsize,
    );
    bi = 0;
    while bi < cdef_count {
        by = (*dlist.offset(bi as isize)).by as i32;
        bx = (*dlist.offset(bi as isize)).bx as i32;
        sum = sum.wrapping_add(
            aom_mse_wxh_16bit_highbd.expect("non-null function pointer")(
                &raw mut *dst_buff
                    .offset(((by << height_log2) * dstride + (bx << width_log2)) as isize),
                dstride,
                &raw mut *src.offset((bi << height_log2 + width_log2) as isize),
                src_stride,
                width,
                height,
            ),
        );
        bi += 1;
    }
    return sum >> 2 * coeff_shift;
}
#[inline]
unsafe extern "C-unwind" fn is_dual_or_quad_applicable(
    dlist: *mut cdef_list,
    width: i32,
    cdef_count: i32,
    bi: i32,
    iter: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(width == 8 || width == 4) {
        crate::platform::ferrisma_assert_fail(
            b"width == 8 || width == 4\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8 as *const core::ffi::c_char,
            265 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"is_dual_or_quad_applicable\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let blk_offset: i32 = if width == 8 { 1 } else { 3 };
    if iter + blk_offset >= cdef_count {
        return 0;
    }
    if (*dlist.offset(bi as isize)).by as i32
        == (*dlist.offset((bi + blk_offset) as isize)).by as i32
        && (*dlist.offset(bi as isize)).bx as i32 + blk_offset
            == (*dlist.offset((bi + blk_offset) as isize)).bx as i32
    {
        return 1;
    }
    return 0;
}
unsafe extern "C-unwind" fn compute_cdef_dist(
    dst: *mut core::ffi::c_void,
    dstride: i32,
    src: *mut u16,
    dlist: *mut cdef_list,
    cdef_count: i32,
    bsize: BLOCK_SIZE,
    coeff_shift: i32,
    row: i32,
    col: i32,
) -> u64 {
    if cfg!(debug_assertions) as i32 != 0
        && !(bsize as i32 == BLOCK_4X4 as i32
            || bsize as i32 == BLOCK_4X8 as i32
            || bsize as i32 == BLOCK_8X4 as i32
            || bsize as i32 == BLOCK_8X8 as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"bsize == BLOCK_4X4 || bsize == BLOCK_4X8 || bsize == BLOCK_8X4 || bsize == BLOCK_8X8\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8
                as *const core::ffi::c_char,
            281 as u32,
            (::core::mem::transmute::<
                [u8; 18],
                [core::ffi::c_char; 18],
            >(*b"compute_cdef_dist\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut sum: u64 = 0 as u64;
    let mut bi: i32 = 0;
    let mut bx: i32 = 0;
    let mut by: i32 = 0;
    let mut iter: i32 = 0;
    let mut inc: i32 = 1;
    let dst8: *mut u8 = dst as *mut u8;
    let dst_buff: *mut u8 = &raw mut *dst8.offset((row * dstride + col) as isize) as *mut u8;
    let mut src_stride: i32 = 0;
    let mut width: i32 = 0;
    let mut height: i32 = 0;
    let mut width_log2: i32 = 0;
    let mut height_log2: i32 = 0;
    init_src_params(
        &raw mut src_stride,
        &raw mut width,
        &raw mut height,
        &raw mut width_log2,
        &raw mut height_log2,
        bsize,
    );
    let num_blks: i32 = 16 / width;
    bi = 0;
    while bi < cdef_count {
        by = (*dlist.offset(bi as isize)).by as i32;
        bx = (*dlist.offset(bi as isize)).bx as i32;
        let src_tmp: *mut u16 =
            &raw mut *src.offset((bi << height_log2 + width_log2) as isize) as *mut u16;
        let dst_tmp: *mut u8 = &raw mut *dst_buff
            .offset(((by << height_log2) * dstride + (bx << width_log2)) as isize)
            as *mut u8;
        if is_dual_or_quad_applicable(dlist, width, cdef_count, bi, iter) != 0 {
            sum = sum.wrapping_add(aom_mse_16xh_16bit.expect("non-null function pointer")(
                dst_tmp, dstride, src_tmp, width, height,
            ));
            iter += num_blks;
            inc = num_blks;
        } else {
            sum = sum.wrapping_add(aom_mse_wxh_16bit.expect("non-null function pointer")(
                dst_tmp, dstride, src_tmp, src_stride, width, height,
            ));
            iter += 1;
            inc = 1;
        }
        bi += inc;
    }
    return sum >> 2 * coeff_shift;
}
#[inline]
unsafe extern "C-unwind" fn fill_borders_for_fbs_on_frame_boundary(
    inbuf: *mut u16,
    hfilt_size: i32,
    vfilt_size: i32,
    is_fb_on_frm_left_boundary: bool,
    is_fb_on_frm_right_boundary: bool,
    is_fb_on_frm_top_boundary: bool,
    is_fb_on_frm_bottom_boundary: bool,
) {
    if !is_fb_on_frm_left_boundary
        && !is_fb_on_frm_right_boundary
        && !is_fb_on_frm_top_boundary
        && !is_fb_on_frm_bottom_boundary
    {
        return;
    }
    if is_fb_on_frm_bottom_boundary {
        let buf_offset: i32 = (vfilt_size + CDEF_VBORDER) * CDEF_BSTRIDE + CDEF_HBORDER;
        fill_rect(
            &raw mut *inbuf.offset(buf_offset as isize),
            CDEF_BSTRIDE,
            CDEF_VBORDER,
            hfilt_size,
            CDEF_VERY_LARGE as u16,
        );
    }
    if is_fb_on_frm_bottom_boundary as i32 != 0 || is_fb_on_frm_left_boundary as i32 != 0 {
        let buf_offset_0: i32 = (vfilt_size + CDEF_VBORDER) * CDEF_BSTRIDE;
        fill_rect(
            &raw mut *inbuf.offset(buf_offset_0 as isize),
            CDEF_BSTRIDE,
            CDEF_VBORDER,
            CDEF_HBORDER,
            CDEF_VERY_LARGE as u16,
        );
    }
    if is_fb_on_frm_bottom_boundary as i32 != 0 || is_fb_on_frm_right_boundary as i32 != 0 {
        let buf_offset_1: i32 =
            (vfilt_size + CDEF_VBORDER) * CDEF_BSTRIDE + hfilt_size + CDEF_HBORDER;
        fill_rect(
            &raw mut *inbuf.offset(buf_offset_1 as isize),
            CDEF_BSTRIDE,
            CDEF_VBORDER,
            CDEF_HBORDER,
            CDEF_VERY_LARGE as u16,
        );
    }
    if is_fb_on_frm_top_boundary {
        fill_rect(
            &raw mut *inbuf.offset(CDEF_HBORDER as isize),
            CDEF_BSTRIDE,
            CDEF_VBORDER,
            hfilt_size,
            CDEF_VERY_LARGE as u16,
        );
    }
    if is_fb_on_frm_top_boundary as i32 != 0 || is_fb_on_frm_left_boundary as i32 != 0 {
        fill_rect(
            inbuf,
            CDEF_BSTRIDE,
            CDEF_VBORDER,
            CDEF_HBORDER,
            CDEF_VERY_LARGE as u16,
        );
    }
    if is_fb_on_frm_top_boundary as i32 != 0 || is_fb_on_frm_right_boundary as i32 != 0 {
        let buf_offset_2: i32 = hfilt_size + CDEF_HBORDER;
        fill_rect(
            &raw mut *inbuf.offset(buf_offset_2 as isize),
            CDEF_BSTRIDE,
            CDEF_VBORDER,
            CDEF_HBORDER,
            CDEF_VERY_LARGE as u16,
        );
    }
    if is_fb_on_frm_left_boundary {
        let buf_offset_3: i32 = CDEF_VBORDER * CDEF_BSTRIDE;
        fill_rect(
            &raw mut *inbuf.offset(buf_offset_3 as isize),
            CDEF_BSTRIDE,
            vfilt_size,
            CDEF_HBORDER,
            CDEF_VERY_LARGE as u16,
        );
    }
    if is_fb_on_frm_right_boundary {
        let buf_offset_4: i32 = CDEF_VBORDER * CDEF_BSTRIDE;
        fill_rect(
            &raw mut *inbuf.offset((buf_offset_4 + hfilt_size + CDEF_HBORDER) as isize),
            CDEF_BSTRIDE,
            vfilt_size,
            CDEF_HBORDER,
            CDEF_VERY_LARGE as u16,
        );
    }
}
#[inline(always)]
unsafe extern "C-unwind" fn get_error_calc_width_in_filt_units(
    dlist: *mut cdef_list,
    cdef_count: i32,
    bi: i32,
    subsampling_x: i32,
    subsampling_y: i32,
) -> i32 {
    if subsampling_x != subsampling_y {
        return 1;
    }
    if (bi + 3) < cdef_count
        && (*dlist.offset(bi as isize)).by as i32 == (*dlist.offset((bi + 3) as isize)).by as i32
        && (*dlist.offset(bi as isize)).bx as i32 + 3
            == (*dlist.offset((bi + 3) as isize)).bx as i32
    {
        return 4;
    }
    if (bi + 1) < cdef_count
        && (*dlist.offset(bi as isize)).by as i32 == (*dlist.offset((bi + 1) as isize)).by as i32
        && (*dlist.offset(bi as isize)).bx as i32 + 1
            == (*dlist.offset((bi + 1) as isize)).bx as i32
    {
        return 2;
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn get_filt_error(
    cdef_search_ctx: *const CdefSearchCtx,
    pd: *const macroblockd_plane,
    dlist: *mut cdef_list,
    dir: *mut [i32; 16],
    dirinit: *mut i32,
    var: *mut [i32; 16],
    in_0: *mut u16,
    ref_buffer: *mut u8,
    ref_stride: i32,
    row: i32,
    col: i32,
    pri_strength: i32,
    sec_strength: i32,
    cdef_count: i32,
    pli: i32,
    coeff_shift: i32,
    bs: BLOCK_SIZE,
) -> u64 {
    let mut curr_sse: u64 = 0 as u64;
    let plane_bsize: BLOCK_SIZE =
        get_plane_block_size(bs, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
    let bw_log2: i32 = 3 - (*pd).subsampling_x;
    let bh_log2: i32 = 3 - (*pd).subsampling_y;
    if !(*cdef_search_ctx).use_highbitdepth {
        let tot_blk_count: i32 = block_size_wide[plane_bsize as usize] as i32
            * block_size_high[plane_bsize as usize] as i32
            >> bw_log2 + bh_log2;
        if cdef_count == tot_blk_count {
            let buf_offset: isize = row as isize * ref_stride as isize + col as isize;
            let dst_offset: isize = row as isize * (*pd).dst.stride as isize + col as isize;
            if pri_strength == 0 && sec_strength == 0 {
                curr_sse = aom_sse.expect("non-null function pointer")(
                    &raw mut *ref_buffer.offset(buf_offset as isize),
                    ref_stride,
                    &raw mut *((*pd).dst.buf).offset(dst_offset as isize),
                    (*pd).dst.stride,
                    block_size_wide[plane_bsize as usize] as i32,
                    block_size_high[plane_bsize as usize] as i32,
                ) as u64;
            } else {
                let mut tmp_dst8 =
                    crate::platform::Aligned32(core::mem::MaybeUninit::<[u8; 16384]>::uninit());
                av1_cdef_filter_fb(
                    tmp_dst8.0.as_mut_ptr() as *mut u8,
                    0 as *mut u16,
                    1 << MAX_SB_SIZE_LOG2,
                    in_0,
                    (*cdef_search_ctx).xdec[pli as usize],
                    (*cdef_search_ctx).ydec[pli as usize],
                    dir,
                    dirinit,
                    var,
                    pli,
                    dlist,
                    cdef_count,
                    pri_strength,
                    sec_strength + (sec_strength == 3) as i32,
                    (*cdef_search_ctx).damping,
                    coeff_shift,
                );
                curr_sse = aom_sse.expect("non-null function pointer")(
                    &raw mut *ref_buffer.offset(buf_offset as isize),
                    ref_stride,
                    tmp_dst8.0.as_ptr() as *const u8,
                    1 << MAX_SB_SIZE_LOG2,
                    block_size_wide[plane_bsize as usize] as i32,
                    block_size_high[plane_bsize as usize] as i32,
                ) as u64;
            }
        } else if pri_strength == 0 && sec_strength == 0 {
            let mut num_error_calc_filt_units: i32 = 1;
            let mut bi: i32 = 0;
            while bi < cdef_count {
                let by: u8 = (*dlist.offset(bi as isize)).by;
                let bx: u8 = (*dlist.offset(bi as isize)).bx;
                let by_pos: i32 = (by as i32) << bh_log2;
                let bx_pos: i32 = (bx as i32) << bw_log2;
                let buf_offset_0: isize =
                    (row + by_pos) as isize * ref_stride as isize + (col + bx_pos) as isize;
                let dst_offset_0: isize =
                    (row + by_pos) as isize * (*pd).dst.stride as isize + (col + bx_pos) as isize;
                num_error_calc_filt_units = get_error_calc_width_in_filt_units(
                    dlist,
                    cdef_count,
                    bi,
                    (*pd).subsampling_x,
                    (*pd).subsampling_y,
                );
                curr_sse = curr_sse.wrapping_add(aom_sse.expect("non-null function pointer")(
                    &raw mut *ref_buffer.offset(buf_offset_0 as isize),
                    ref_stride,
                    &raw mut *((*pd).dst.buf).offset(dst_offset_0 as isize),
                    (*pd).dst.stride,
                    num_error_calc_filt_units * (1 << bw_log2),
                    1 << bh_log2,
                ) as u64);
                bi = bi + num_error_calc_filt_units;
            }
        } else {
            let mut tmp_dst8_0 =
                crate::platform::Aligned32(core::mem::MaybeUninit::<[u8; 16384]>::uninit());
            av1_cdef_filter_fb(
                tmp_dst8_0.0.as_mut_ptr() as *mut u8,
                0 as *mut u16,
                1 << MAX_SB_SIZE_LOG2,
                in_0,
                (*cdef_search_ctx).xdec[pli as usize],
                (*cdef_search_ctx).ydec[pli as usize],
                dir,
                dirinit,
                var,
                pli,
                dlist,
                cdef_count,
                pri_strength,
                sec_strength + (sec_strength == 3) as i32,
                (*cdef_search_ctx).damping,
                coeff_shift,
            );
            let mut num_error_calc_filt_units_0: i32 = 1;
            let mut bi_0: i32 = 0;
            while bi_0 < cdef_count {
                let by_0: u8 = (*dlist.offset(bi_0 as isize)).by;
                let bx_0: u8 = (*dlist.offset(bi_0 as isize)).bx;
                let by_pos_0: i32 = (by_0 as i32) << bh_log2;
                let bx_pos_0: i32 = (bx_0 as i32) << bw_log2;
                let buf_offset_1: isize =
                    (row + by_pos_0) as isize * ref_stride as isize + (col + bx_pos_0) as isize;
                let tmp_buf_offset: isize =
                    (by_pos_0 * (1 << MAX_SB_SIZE_LOG2) + bx_pos_0) as isize;
                num_error_calc_filt_units_0 = get_error_calc_width_in_filt_units(
                    dlist,
                    cdef_count,
                    bi_0,
                    (*pd).subsampling_x,
                    (*pd).subsampling_y,
                );
                curr_sse = curr_sse.wrapping_add(aom_sse.expect("non-null function pointer")(
                    &raw mut *ref_buffer.offset(buf_offset_1 as isize),
                    ref_stride,
                    (tmp_dst8_0.0.as_ptr() as *const u8).offset(tmp_buf_offset as isize),
                    1 << MAX_SB_SIZE_LOG2,
                    num_error_calc_filt_units_0 * (1 << bw_log2),
                    1 << bh_log2,
                ) as u64);
                bi_0 = bi_0 + num_error_calc_filt_units_0;
            }
        }
    } else {
        let mut tmp_dst =
            crate::platform::Aligned32(core::mem::MaybeUninit::<[u16; 16384]>::uninit());
        av1_cdef_filter_fb(
            0 as *mut u8,
            tmp_dst.0.as_mut_ptr() as *mut u16,
            CDEF_BSTRIDE,
            in_0,
            (*cdef_search_ctx).xdec[pli as usize],
            (*cdef_search_ctx).ydec[pli as usize],
            dir,
            dirinit,
            var,
            pli,
            dlist,
            cdef_count,
            pri_strength,
            sec_strength + (sec_strength == 3) as i32,
            (*cdef_search_ctx).damping,
            coeff_shift,
        );
        curr_sse = ((*cdef_search_ctx).compute_cdef_dist_fn).expect("non-null function pointer")(
            ref_buffer as *mut core::ffi::c_void,
            ref_stride,
            tmp_dst.0.as_mut_ptr() as *mut u16,
            dlist,
            cdef_count,
            (*cdef_search_ctx).bsize[pli as usize] as BLOCK_SIZE,
            coeff_shift,
            row,
            col,
        );
    }
    return curr_sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cdef_mse_calc_block"
)]
pub unsafe extern "C-unwind" fn av1_cdef_mse_calc_block(
    cdef_search_ctx: *mut CdefSearchCtx,
    error_info: *mut aom_internal_error_info,
    fbr: i32,
    fbc: i32,
    sb_count: i32,
    adaptive_cdef_mode: i32,
) {
    let mi_params: *const CommonModeInfoParams = (*cdef_search_ctx).mi_params;
    let ref_0: *const YV12_BUFFER_CONFIG = (*cdef_search_ctx).ref_0;
    let coeff_shift: i32 = (*cdef_search_ctx).coeff_shift;
    let mi_wide_l2: *const i32 = ((*cdef_search_ctx).mi_wide_l2).as_mut_ptr();
    let mi_high_l2: *const i32 = ((*cdef_search_ctx).mi_high_l2).as_mut_ptr();
    let mut inbuf = crate::platform::Aligned32(core::mem::MaybeUninit::<[u16; 19008]>::uninit());
    let mut dlist = core::mem::MaybeUninit::<[cdef_list; 1024]>::uninit();
    let mut dir: [[i32; 16]; 16] = [
        [0; 16], [0; 16], [0; 16], [0; 16], [0; 16], [0; 16], [0; 16], [0; 16], [0; 16], [0; 16],
        [0; 16], [0; 16], [0; 16], [0; 16], [0; 16], [0; 16],
    ];
    let mut var: [[i32; 16]; 16] = [
        [0; 16], [0; 16], [0; 16], [0; 16], [0; 16], [0; 16], [0; 16], [0; 16], [0; 16], [0; 16],
        [0; 16], [0; 16], [0; 16], [0; 16], [0; 16], [0; 16],
    ];
    let in_0: *mut u16 = (inbuf.0.as_mut_ptr() as *mut u16)
        .offset((CDEF_VBORDER * CDEF_BSTRIDE) as isize)
        .offset(CDEF_HBORDER as isize);
    let mut nhb: i32 = if (64 >> 2) < (*mi_params).mi_cols - (64 >> 2) * fbc {
        64 >> 2
    } else {
        (*mi_params).mi_cols - (64 >> 2) * fbc
    };
    let mut nvb: i32 = if (64 >> 2) < (*mi_params).mi_rows - (64 >> 2) * fbr {
        64 >> 2
    } else {
        (*mi_params).mi_rows - (64 >> 2) * fbr
    };
    let mut hb_step: i32 = 1;
    let mut vb_step: i32 = 1;
    let mut bs: BLOCK_SIZE = BLOCK_4X4;
    let mbmi: *const MB_MODE_INFO = *((*mi_params).mi_grid_base)
        .offset((MI_SIZE_64X64 * fbr * (*mi_params).mi_stride + MI_SIZE_64X64 * fbc) as isize);
    let ref_buffer: [*mut u8; 3] = [
        (*ref_0).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
        (*ref_0).c2rust_unnamed_4.c2rust_unnamed.u_buffer,
        (*ref_0).c2rust_unnamed_4.c2rust_unnamed.v_buffer,
    ];
    let ref_stride: [i32; 3] = [
        (*ref_0).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*ref_0).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*ref_0).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
    ];
    if (*mbmi).bsize as i32 == BLOCK_128X128 as i32
        || (*mbmi).bsize as i32 == BLOCK_128X64 as i32
        || (*mbmi).bsize as i32 == BLOCK_64X128 as i32
    {
        bs = (*mbmi).bsize;
        if bs as i32 == BLOCK_128X128 as i32 || bs as i32 == BLOCK_128X64 as i32 {
            nhb = if (128 >> 2) < (*mi_params).mi_cols - (64 >> 2) * fbc {
                128 >> 2
            } else {
                (*mi_params).mi_cols - (64 >> 2) * fbc
            };
            hb_step = 2;
        }
        if bs as i32 == BLOCK_128X128 as i32 || bs as i32 == BLOCK_64X128 as i32 {
            nvb = if (128 >> 2) < (*mi_params).mi_rows - (64 >> 2) * fbr {
                128 >> 2
            } else {
                (*mi_params).mi_rows - (64 >> 2) * fbr
            };
            vb_step = 2;
        }
    } else {
        bs = BLOCK_64X64;
    }
    let cdef_count: i32 = av1_cdef_compute_sb_list(
        mi_params,
        fbr * MI_SIZE_64X64,
        fbc * MI_SIZE_64X64,
        dlist.as_mut_ptr() as *mut cdef_list,
        bs,
    ) as i32;
    let is_fb_on_frm_left_boundary: bool = fbc == 0;
    let is_fb_on_frm_right_boundary: bool = fbc + hb_step == (*cdef_search_ctx).nhfb;
    let is_fb_on_frm_top_boundary: bool = fbr == 0;
    let is_fb_on_frm_bottom_boundary: bool = fbr + vb_step == (*cdef_search_ctx).nvfb;
    let yoff: i32 = CDEF_VBORDER * !is_fb_on_frm_top_boundary as i32;
    let xoff: i32 = CDEF_HBORDER * !is_fb_on_frm_left_boundary as i32;
    let mut dirinit: i32 = 0;
    let mut pli: i32 = 0;
    while pli < (*cdef_search_ctx).num_planes {
        if adaptive_cdef_mode > 0 && pli > 0 {
            (*((*cdef_search_ctx).mse[pli as usize]).offset(sb_count as isize))[0] = 0 as u64;
            let mut gi: i32 = 1;
            while gi < (*cdef_search_ctx).total_strengths {
                (*((*cdef_search_ctx).mse[pli as usize]).offset(sb_count as isize))[gi as usize] =
                    1 as u64;
                gi += 1;
            }
            break;
        } else {
            let hfilt_size: i32 = nhb << *mi_wide_l2.offset(pli as isize);
            let vfilt_size: i32 = nvb << *mi_high_l2.offset(pli as isize);
            let ysize: i32 =
                vfilt_size + CDEF_VBORDER * !is_fb_on_frm_bottom_boundary as i32 + yoff;
            let xsize: i32 = hfilt_size + CDEF_HBORDER * !is_fb_on_frm_right_boundary as i32 + xoff;
            let row: i32 = fbr * MI_SIZE_64X64 << *mi_high_l2.offset(pli as isize);
            let col: i32 = fbc * MI_SIZE_64X64 << *mi_wide_l2.offset(pli as isize);
            let mut pd: macroblockd_plane = (*cdef_search_ctx).plane[pli as usize];
            ((*cdef_search_ctx).copy_fn).expect("non-null function pointer")(
                &raw mut *in_0.offset((-yoff * CDEF_BSTRIDE - xoff) as isize),
                CDEF_BSTRIDE,
                pd.dst.buf,
                row - yoff,
                col - xoff,
                pd.dst.stride,
                ysize,
                xsize,
            );
            fill_borders_for_fbs_on_frame_boundary(
                inbuf.0.as_mut_ptr() as *mut u16,
                hfilt_size,
                vfilt_size,
                is_fb_on_frm_left_boundary,
                is_fb_on_frm_right_boundary,
                is_fb_on_frm_top_boundary,
                is_fb_on_frm_bottom_boundary,
            );
            let mut gi_0: i32 = 0;
            while gi_0 < (*cdef_search_ctx).total_strengths {
                let mut pri_strength: i32 = 0;
                let mut sec_strength: i32 = 0;
                get_cdef_filter_strengths(
                    (*cdef_search_ctx).pick_method as CDEF_PICK_METHOD,
                    &raw mut pri_strength,
                    &raw mut sec_strength,
                    gi_0,
                );
                let curr_mse: u64 = get_filt_error(
                    cdef_search_ctx,
                    &raw mut pd,
                    dlist.as_mut_ptr() as *mut cdef_list,
                    dir.as_mut_ptr(),
                    &raw mut dirinit,
                    var.as_mut_ptr(),
                    in_0,
                    ref_buffer[pli as usize],
                    ref_stride[pli as usize],
                    row,
                    col,
                    pri_strength,
                    sec_strength,
                    cdef_count,
                    pli,
                    coeff_shift,
                    bs,
                ) as u64;
                if pli < 2 {
                    (*((*cdef_search_ctx).mse[pli as usize]).offset(sb_count as isize))
                        [gi_0 as usize] = curr_mse;
                } else {
                    let fresh0 = &raw mut (*((*cdef_search_ctx).mse[1]).offset(sb_count as isize))
                        [gi_0 as usize];
                    *fresh0 = (*fresh0).wrapping_add(curr_mse);
                }
                gi_0 += 1;
            }
            pli += 1;
        }
    }
    *((*cdef_search_ctx).sb_index).offset(sb_count as isize) =
        MI_SIZE_64X64 * fbr * (*mi_params).mi_stride + MI_SIZE_64X64 * fbc;
}
unsafe extern "C-unwind" fn cdef_mse_calc_frame(
    cdef_search_ctx: *mut CdefSearchCtx,
    error_info: *mut aom_internal_error_info,
    adaptive_cdef_mode: i32,
) {
    let mut fbr: i32 = 0;
    while fbr < (*cdef_search_ctx).nvfb {
        let mut fbc: i32 = 0;
        while fbc < (*cdef_search_ctx).nhfb {
            if !(cdef_sb_skip((*cdef_search_ctx).mi_params, fbr, fbc) != 0) {
                av1_cdef_mse_calc_block(
                    cdef_search_ctx,
                    error_info,
                    fbr,
                    fbc,
                    (*cdef_search_ctx).sb_count,
                    adaptive_cdef_mode,
                );
                (*cdef_search_ctx).sb_count += 1;
            }
            fbc += 1;
        }
        fbr += 1;
    }
}
unsafe extern "C-unwind" fn cdef_alloc_data(
    cm: *mut AV1_COMMON,
    cdef_search_ctx: *mut CdefSearchCtx,
) {
    let nvfb: i32 = (*cdef_search_ctx).nvfb;
    let nhfb: i32 = (*cdef_search_ctx).nhfb;
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8 as *const core::ffi::c_char,
            660 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"cdef_alloc_data\0"))
                .as_ptr(),
        );
    } else {
    };
    (*cdef_search_ctx).sb_index =
        aom_malloc(((nvfb * nhfb) as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize))
            as *mut i32;
    if ((*cdef_search_ctx).sb_index).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cdef_search_ctx->sb_index at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8 as *const core::ffi::c_char,
                660,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cdef_search_ctx->sb_index\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    (*cdef_search_ctx).sb_count = 0;
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8 as *const core::ffi::c_char,
            663 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"cdef_alloc_data\0"))
                .as_ptr(),
        );
    } else {
    };
    (*cdef_search_ctx).mse[0] = aom_malloc(
        (::core::mem::size_of::<[u64; 64]>() as usize)
            .wrapping_mul(nvfb as usize)
            .wrapping_mul(nhfb as usize),
    ) as *mut [u64; 64];
    if ((*cdef_search_ctx).mse[0]).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cdef_search_ctx->mse[0] at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8 as *const core::ffi::c_char,
                663,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cdef_search_ctx->mse[0]\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8 as *const core::ffi::c_char,
            665 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"cdef_alloc_data\0"))
                .as_ptr(),
        );
    } else {
    };
    (*cdef_search_ctx).mse[1] = aom_malloc(
        (::core::mem::size_of::<[u64; 64]>() as usize)
            .wrapping_mul(nvfb as usize)
            .wrapping_mul(nhfb as usize),
    ) as *mut [u64; 64];
    if ((*cdef_search_ctx).mse[1]).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cdef_search_ctx->mse[1] at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8 as *const core::ffi::c_char,
                665,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cdef_search_ctx->mse[1]\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_cdef_dealloc_data")]
pub unsafe extern "C-unwind" fn av1_cdef_dealloc_data(cdef_search_ctx: *mut CdefSearchCtx) {
    if !cdef_search_ctx.is_null() {
        aom_free((*cdef_search_ctx).mse[0] as *mut core::ffi::c_void);
        (*cdef_search_ctx).mse[0] = 0 as *mut [u64; 64];
        aom_free((*cdef_search_ctx).mse[1] as *mut core::ffi::c_void);
        (*cdef_search_ctx).mse[1] = 0 as *mut [u64; 64];
        aom_free((*cdef_search_ctx).sb_index as *mut core::ffi::c_void);
        (*cdef_search_ctx).sb_index = 0 as *mut i32;
    }
}
#[inline]
unsafe extern "C-unwind" fn cdef_params_init(
    frame: *const YV12_BUFFER_CONFIG,
    ref_0: *const YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    cdef_search_ctx: *mut CdefSearchCtx,
    pick_method: CDEF_PICK_METHOD,
) {
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    (*cdef_search_ctx).mi_params = &raw mut (*cm).mi_params;
    (*cdef_search_ctx).ref_0 = ref_0;
    (*cdef_search_ctx).nvfb = ((*mi_params).mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    (*cdef_search_ctx).nhfb = ((*mi_params).mi_cols + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    (*cdef_search_ctx).coeff_shift =
        (if ((*(*cm).seq_params).bit_depth as u32).wrapping_sub(8 as u32) > 0 as u32 {
            ((*(*cm).seq_params).bit_depth as u32).wrapping_sub(8 as u32)
        } else {
            0 as u32
        }) as i32;
    (*cdef_search_ctx).damping = 3 + ((*cm).quant_params.base_qindex >> 6);
    (*cdef_search_ctx).total_strengths = nb_cdef_strengths[pick_method as usize];
    (*cdef_search_ctx).num_planes = num_planes;
    (*cdef_search_ctx).pick_method = pick_method as i32;
    (*cdef_search_ctx).sb_count = 0;
    (*cdef_search_ctx).use_highbitdepth = (*(*cm).seq_params).use_highbitdepth != 0;
    av1_setup_dst_planes(
        ((*xd).plane).as_mut_ptr(),
        (*(*cm).seq_params).sb_size,
        frame,
        0,
        0,
        0,
        num_planes,
    );
    let mut pli: i32 = 0;
    while pli < num_planes {
        (*cdef_search_ctx).xdec[pli as usize] = (*xd).plane[pli as usize].subsampling_x;
        (*cdef_search_ctx).ydec[pli as usize] = (*xd).plane[pli as usize].subsampling_y;
        (*cdef_search_ctx).bsize[pli as usize] = if (*cdef_search_ctx).ydec[pli as usize] != 0 {
            if (*cdef_search_ctx).xdec[pli as usize] != 0 {
                BLOCK_4X4 as i32
            } else {
                BLOCK_8X4 as i32
            }
        } else if (*cdef_search_ctx).xdec[pli as usize] != 0 {
            BLOCK_4X8 as i32
        } else {
            BLOCK_8X8 as i32
        };
        (*cdef_search_ctx).mi_wide_l2[pli as usize] =
            MI_SIZE_LOG2 - (*xd).plane[pli as usize].subsampling_x;
        (*cdef_search_ctx).mi_high_l2[pli as usize] =
            MI_SIZE_LOG2 - (*xd).plane[pli as usize].subsampling_y;
        (*cdef_search_ctx).plane[pli as usize] = (*xd).plane[pli as usize];
        pli += 1;
    }
    if (*(*cm).seq_params).use_highbitdepth != 0 {
        (*cdef_search_ctx).copy_fn = Some(av1_cdef_copy_sb8_16_highbd);
        (*cdef_search_ctx).compute_cdef_dist_fn = Some(compute_cdef_dist_highbd);
    } else {
        (*cdef_search_ctx).copy_fn = Some(av1_cdef_copy_sb8_16_lowbd);
        (*cdef_search_ctx).compute_cdef_dist_fn = Some(compute_cdef_dist);
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_pick_cdef_from_qp")]
pub unsafe extern "C-unwind" fn av1_pick_cdef_from_qp(
    cm: *mut AV1_COMMON,
    skip_cdef: i32,
    is_screen_content: i32,
    avoid_uv_cdef: bool,
) {
    let bd: i32 = (*(*cm).seq_params).bit_depth as i32;
    let q: i32 =
        av1_ac_quant_QTX((*cm).quant_params.base_qindex, 0, bd as aom_bit_depth_t) as i32 >> bd - 8;
    let cdef_info: *mut CdefInfo = &raw mut (*cm).cdef_info;
    if skip_cdef != 0 {
        (*cdef_info).cdef_bits = 1;
        (*cdef_info).nb_cdef_strengths = 2;
    } else {
        (*cdef_info).cdef_bits = 0;
        (*cdef_info).nb_cdef_strengths = 1;
    }
    (*cdef_info).cdef_damping = 3 + ((*cm).quant_params.base_qindex >> 6);
    let mut predicted_y_f1: i32 = 0;
    let mut predicted_y_f2: i32 = 0;
    let mut predicted_uv_f1: i32 = 0;
    let mut predicted_uv_f2: i32 = 0;
    if is_screen_content != 0 {
        predicted_y_f1 = (5.88217781e-06f64 * q as f64 * q as f64
            + 6.10391455e-03f64 * q as f64
            + 9.95043102e-02f64) as i32;
        predicted_y_f2 = (-7.79934857e-06f64 * q as f64 * q as f64
            + 6.58957830e-03f64 * q as f64
            + 8.81045025e-01f64) as i32;
        predicted_uv_f1 = (-6.79500136e-06f64 * q as f64 * q as f64
            + 1.02695586e-02f64 * q as f64
            + 1.36126802e-01f64) as i32;
        predicted_uv_f2 = (-9.99613695e-08f64 * q as f64 * q as f64 - 1.79361339e-05f64 * q as f64
            + 1.17022324e+0f64) as i32;
        predicted_y_f1 = clamp(predicted_y_f1, 0, 15);
        predicted_y_f2 = clamp(predicted_y_f2, 0, 3);
        predicted_uv_f1 = clamp(predicted_uv_f1, 0, 15);
        predicted_uv_f2 = clamp(predicted_uv_f2, 0, 3);
    } else if frame_is_intra_only(cm) == 0 {
        predicted_y_f1 = clamp(
            roundf(
                (q * q) as f32 * -0.0000023593946f32 + q as f32 * 0.0068615186f32 + 0.02709886f32,
            ) as i32,
            0,
            15,
        );
        predicted_y_f2 = clamp(
            roundf(
                (q * q) as f32 * -0.00000057629734f32 + q as f32 * 0.0013993345f32 + 0.03831067f32,
            ) as i32,
            0,
            3,
        );
        predicted_uv_f1 = clamp(
            roundf(
                (q * q) as f32 * -0.0000007095069f32 + q as f32 * 0.0034628846f32 + 0.00887099f32,
            ) as i32,
            0,
            15,
        );
        predicted_uv_f2 = clamp(
            roundf(
                (q * q) as f32 * 0.00000023874085f32 + q as f32 * 0.00028223585f32 + 0.05576307f32,
            ) as i32,
            0,
            3,
        );
    } else {
        predicted_y_f1 = clamp(
            roundf((q * q) as f32 * 0.0000033731974f32 + q as f32 * 0.008070594f32 + 0.0187634f32)
                as i32,
            0,
            15,
        );
        predicted_y_f2 = clamp(
            roundf((q * q) as f32 * 0.0000029167343f32 + q as f32 * 0.0027798624f32 + 0.0079405f32)
                as i32,
            0,
            3,
        );
        predicted_uv_f1 = clamp(
            roundf((q * q) as f32 * -0.0000130790995f32 + q as f32 * 0.012892405f32 - 0.00748388f32)
                as i32,
            0,
            15,
        );
        predicted_uv_f2 = clamp(
            roundf(
                (q * q) as f32 * 0.0000032651783f32 + q as f32 * 0.00035520183f32 + 0.00228092f32,
            ) as i32,
            0,
            3,
        );
    }
    (*cdef_info).cdef_strengths[0] = predicted_y_f1 * CDEF_SEC_STRENGTHS + predicted_y_f2;
    (*cdef_info).cdef_uv_strengths[0] = if avoid_uv_cdef as i32 != 0 {
        0
    } else {
        predicted_uv_f1 * CDEF_SEC_STRENGTHS + predicted_uv_f2
    };
    if skip_cdef != 0 {
        (*cdef_info).cdef_strengths[1] = 0;
        (*cdef_info).cdef_uv_strengths[1] = 0;
        return;
    }
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let nvfb: i32 = ((*mi_params).mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    let nhfb: i32 = ((*mi_params).mi_cols + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    let mut mbmi: *mut *mut MB_MODE_INFO = (*mi_params).mi_grid_base;
    if mbmi.is_null() {
        return;
    }
    let mut r: i32 = 0;
    while r < nvfb {
        let mut c: i32 = 0;
        while c < nhfb {
            let current_mbmi: *mut MB_MODE_INFO = *mbmi.offset((MI_SIZE_64X64 * c) as isize);
            (*current_mbmi).set_cdef_strength(0 as i8 as i8);
            c += 1;
        }
        mbmi = mbmi.offset((MI_SIZE_64X64 * (*mi_params).mi_stride) as isize);
        r += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_cdef_search")]
pub unsafe extern "C-unwind" fn av1_cdef_search(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let cdef_control: CDEF_CONTROL = (*cpi).oxcf.tool_cfg.cdef_control;
    let apply_adaptive_cdef: bool = cdef_control as u32 == CDEF_ADAPTIVE as i32 as u32
        && ((*cpi).oxcf.rc_cfg.mode as u32 == AOM_Q as i32 as u32
            || (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CQ as i32 as u32);
    if cfg!(debug_assertions) as i32 != 0 && !(cdef_control as u32 != CDEF_NONE as i32 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"cdef_control != CDEF_NONE\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8 as *const core::ffi::c_char,
            845 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"av1_cdef_search\0"))
                .as_ptr(),
        );
    } else {
    };
    if cdef_control as u32 == CDEF_REFERENCE as i32 as u32
        && (*(*cpi).ppi).rtc_ref.non_reference_frame != 0
        || apply_adaptive_cdef as i32 != 0 && (*cpi).oxcf.rc_cfg.cq_level <= 32
    {
        let cdef_info: *mut CdefInfo = &raw mut (*cm).cdef_info;
        (*cdef_info).nb_cdef_strengths = 1;
        (*cdef_info).cdef_bits = 0;
        (*cdef_info).cdef_strengths[0] = 0;
        (*cdef_info).cdef_uv_strengths[0] = 0;
        return;
    }
    let rtc_ext_rc: i32 = (*cpi).rc.rtc_external_ratectrl;
    if rtc_ext_rc != 0 {
        av1_pick_cdef_from_qp(cm, 0, 0, 0 != 0);
        return;
    }
    let pick_method: CDEF_PICK_METHOD = (*cpi).sf.lpf_sf.cdef_pick_method;
    if pick_method as u32 == CDEF_PICK_FROM_Q as i32 as u32 {
        let use_screen_content_model: i32 = ((*cm).quant_params.base_qindex
            > (if (*cpi).sf.rt_sf.screen_content_cdef_filter_qindex_thresh
                > (*cpi).rc.best_quality + 5
            {
                (*cpi).sf.rt_sf.screen_content_cdef_filter_qindex_thresh
            } else {
                (*cpi).rc.best_quality + 5
            })
            && (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32)
            as i32;
        let avoid_uv_cdef: bool = apply_adaptive_cdef;
        av1_pick_cdef_from_qp(
            cm,
            ((*cpi).sf.rt_sf.skip_cdef_sb != 0) as i32,
            use_screen_content_model,
            avoid_uv_cdef,
        );
        return;
    }
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let damping: i32 = 3 + ((*cm).quant_params.base_qindex >> 6);
    let fast: i32 = (pick_method as u32 >= CDEF_FAST_SEARCH_LVL1 as i32 as u32
        && pick_method as u32 <= CDEF_FAST_SEARCH_LVL5 as i32 as u32) as i32;
    let adaptive_cdef_mode: i32 = (*cpi).sf.lpf_sf.adaptive_cdef_mode;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*cpi).td.mb.e_mbd;
    if ((*cpi).cdef_search_ctx).is_null() {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8 as *const core::ffi::c_char,
                893 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"av1_cdef_search\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*cpi).cdef_search_ctx =
            aom_calloc(1 as usize, ::core::mem::size_of::<CdefSearchCtx>() as usize)
                as *mut CdefSearchCtx;
        if ((*cpi).cdef_search_ctx).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->cdef_search_ctx at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/pickcdef.c\0" as *const u8
                        as *const core::ffi::c_char,
                    893,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->cdef_search_ctx\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
    }
    let cdef_search_ctx: *mut CdefSearchCtx = (*cpi).cdef_search_ctx;
    cdef_params_init(
        &raw mut (*(*cm).cur_frame).buf,
        (*cpi).source,
        cm,
        xd,
        cdef_search_ctx,
        pick_method,
    );
    cdef_alloc_data(cm, cdef_search_ctx);
    if (*cpi).mt_info.num_workers > 1 {
        av1_cdef_mse_calc_frame_mt(cpi);
    } else {
        cdef_mse_calc_frame(cdef_search_ctx, (*cm).error, adaptive_cdef_mode);
    }
    let mut nb_strength_bits: i32 = 0;
    let mut best_rd: u64 = u64::MAX as u64;
    let cdef_info_0: *mut CdefInfo = &raw mut (*cm).cdef_info;
    let sb_count: i32 = (*cdef_search_ctx).sb_count;
    let mut mse: [*mut [u64; 64]; 2] = [0 as *mut [u64; 64]; 2];
    mse[0] = (*cdef_search_ctx).mse[0];
    mse[1] = (*cdef_search_ctx).mse[1];
    let total_strengths: i32 = nb_cdef_strengths[pick_method as usize];
    let joint_strengths: i32 = if num_planes > 1 {
        total_strengths * total_strengths
    } else {
        total_strengths
    };
    let max_signaling_bits: i32 = if joint_strengths == 1 {
        0
    } else {
        get_msb((joint_strengths - 1) as u32) as i32 + 1
    };
    let rdmult: i32 = (*cpi).td.mb.rdmult;
    let should_reduce_cdef_strengths: bool =
        apply_adaptive_cdef as i32 != 0 && (*cpi).oxcf.rc_cfg.cq_level <= 220;
    let should_zero_cdef_strengths: bool = should_reduce_cdef_strengths as i32 != 0
        && (*cpi).sf.lpf_sf.zero_low_cdef_strengths as i32 != 0;
    let min_signaling_bits: i32 =
        if should_zero_cdef_strengths as i32 != 0 && max_signaling_bits > 0 {
            1
        } else {
            0
        };
    let mut i: i32 = min_signaling_bits;
    while i <= 3 {
        if i > max_signaling_bits {
            break;
        }
        let mut best_lev0: [i32; 16] = [0; 16];
        let mut best_lev1: [i32; 16] = [0; 16];
        let nb_strengths: i32 = 1 << i;
        let mut tot_mse: u64 = 0;
        if num_planes > 1 {
            tot_mse = joint_strength_search_dual(
                best_lev0.as_mut_ptr(),
                best_lev1.as_mut_ptr(),
                nb_strengths,
                mse.as_mut_ptr(),
                sb_count,
                pick_method,
            );
        } else {
            tot_mse = joint_strength_search(
                best_lev0.as_mut_ptr(),
                nb_strengths,
                mse[0],
                sb_count,
                pick_method,
            );
        }
        let total_bits: i32 =
            sb_count * i + nb_strengths * CDEF_STRENGTH_BITS * (if num_planes > 1 { 2 } else { 1 });
        let rate_cost: i32 = total_bits * (1 << AV1_PROB_COST_SHIFT);
        let dist: u64 = tot_mse.wrapping_mul(16 as u64);
        let rd: u64 = ((rate_cost as i64 * rdmult as i64 + (1 << 9 >> 1) as i64 >> 9) as u64)
            .wrapping_add(dist.wrapping_mul((1 << RDDIV_BITS) as u64));
        if rd < best_rd {
            best_rd = rd;
            nb_strength_bits = i;
            memcpy(
                ((*cdef_info_0).cdef_strengths).as_mut_ptr() as *mut core::ffi::c_void,
                best_lev0.as_mut_ptr() as *const core::ffi::c_void,
                (nb_strengths as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
            );
            if num_planes > 1 {
                memcpy(
                    ((*cdef_info_0).cdef_uv_strengths).as_mut_ptr() as *mut core::ffi::c_void,
                    best_lev1.as_mut_ptr() as *const core::ffi::c_void,
                    (nb_strengths as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
                );
            }
        }
        i += 1;
    }
    (*cdef_info_0).cdef_bits = nb_strength_bits;
    (*cdef_info_0).nb_cdef_strengths = 1 << nb_strength_bits;
    let mut tot_best_mse_y: u64 = 0 as u64;
    let mut tot_zero_mse_y: u64 = 0 as u64;
    let mut i_0: i32 = 0;
    while i_0 < sb_count {
        let mut best_mse: u64 = u64::MAX as u64;
        let mut best_gi: i32 = 0;
        tot_zero_mse_y = tot_zero_mse_y.wrapping_add((*(mse[0]).offset(i_0 as isize))[0]);
        let mut gi: i32 = 0;
        while gi < (*cdef_info_0).nb_cdef_strengths {
            let mut curr: u64 = (*(mse[0]).offset(i_0 as isize))
                [(*cdef_info_0).cdef_strengths[gi as usize] as usize];
            if num_planes > 1 {
                curr = curr.wrapping_add(
                    (*(mse[1]).offset(i_0 as isize))
                        [(*cdef_info_0).cdef_uv_strengths[gi as usize] as usize],
                );
            }
            if curr < best_mse {
                best_gi = gi;
                best_mse = curr;
            }
            gi += 1;
        }
        tot_best_mse_y = tot_best_mse_y.wrapping_add(best_mse);
        let fresh1 = &raw mut **((*mi_params).mi_grid_base)
            .offset(*((*cdef_search_ctx).sb_index).offset(i_0 as isize) as isize);
        (*fresh1).set_cdef_strength(best_gi as i8 as i8);
        i_0 += 1;
    }
    if (*cm).current_frame.pyramid_level > 1 as u32
        && (*cpi).sf.lpf_sf.adaptive_cdef_mode > 0
        && sb_count > 0
    {
        let cdef_mse_pct_imp_thresh: f64 = 4.0f64;
        let mut luma_mse_gain_pct: f64 = 0.0f64;
        luma_mse_gain_pct =
            tot_zero_mse_y.wrapping_sub(tot_best_mse_y) as f64 * 100.0f64 / tot_zero_mse_y as f64;
        if luma_mse_gain_pct < cdef_mse_pct_imp_thresh {
            (*cdef_info_0).nb_cdef_strengths = 1;
            (*cdef_info_0).cdef_bits = 0;
            (*cdef_info_0).cdef_strengths[0] = 0;
            (*cdef_info_0).cdef_uv_strengths[0] = 0;
            let mut i_1: i32 = 0;
            while i_1 < sb_count {
                let fresh2 = &raw mut **((*mi_params).mi_grid_base)
                    .offset(*((*cdef_search_ctx).sb_index).offset(i_1 as isize) as isize);
                (*fresh2).set_cdef_strength(0 as i8 as i8);
                i_1 += 1;
            }
        }
    }
    if fast != 0 {
        let mut j: i32 = 0;
        while j < (*cdef_info_0).nb_cdef_strengths {
            let luma_strength: i32 = (*cdef_info_0).cdef_strengths[j as usize];
            let mut pri_strength: i32 = 0;
            let mut sec_strength: i32 = 0;
            get_cdef_filter_strengths(
                pick_method,
                &raw mut pri_strength,
                &raw mut sec_strength,
                luma_strength,
            );
            (*cdef_info_0).cdef_strengths[j as usize] =
                pri_strength * CDEF_SEC_STRENGTHS + sec_strength;
            if num_planes > 1 {
                let chroma_strength: i32 = (*cdef_info_0).cdef_uv_strengths[j as usize];
                get_cdef_filter_strengths(
                    pick_method,
                    &raw mut pri_strength,
                    &raw mut sec_strength,
                    chroma_strength,
                );
                (*cdef_info_0).cdef_uv_strengths[j as usize] =
                    pri_strength * CDEF_SEC_STRENGTHS + sec_strength;
            }
            j += 1;
        }
    }
    if should_reduce_cdef_strengths {
        let mut j_0: i32 = 0;
        while j_0 < (*cdef_info_0).nb_cdef_strengths {
            let luma_strength_0: i32 = (*cdef_info_0).cdef_strengths[j_0 as usize];
            let new_pri_luma_strength: i32 = luma_strength_0 / CDEF_SEC_STRENGTHS >> 1;
            let new_sec_luma_strength: i32 = luma_strength_0 % CDEF_SEC_STRENGTHS >> 1;
            (*cdef_info_0).cdef_strengths[j_0 as usize] =
                new_pri_luma_strength * CDEF_SEC_STRENGTHS + new_sec_luma_strength;
            let mut new_pri_chroma_strength: i32 = 0;
            let mut new_sec_chroma_strength: i32 = 0;
            if num_planes > 1 {
                let chroma_strength_0: i32 = (*cdef_info_0).cdef_uv_strengths[j_0 as usize];
                new_pri_chroma_strength = chroma_strength_0 / CDEF_SEC_STRENGTHS >> 1;
                new_sec_chroma_strength = chroma_strength_0 % CDEF_SEC_STRENGTHS >> 1;
                (*cdef_info_0).cdef_uv_strengths[j_0 as usize] =
                    new_pri_chroma_strength * CDEF_SEC_STRENGTHS + new_sec_chroma_strength;
            }
            if should_zero_cdef_strengths {
                let is_low_luma_strength: bool =
                    new_pri_luma_strength <= 4 && new_sec_luma_strength <= 1;
                if is_low_luma_strength {
                    (*cdef_info_0).cdef_strengths[j_0 as usize] = 0;
                }
                if num_planes > 1 {
                    let is_low_chroma_strength: bool =
                        new_pri_chroma_strength <= 4 && new_sec_chroma_strength <= 1;
                    if is_low_luma_strength as i32 != 0 || is_low_chroma_strength as i32 != 0 {
                        (*cdef_info_0).cdef_uv_strengths[j_0 as usize] = 0;
                    }
                }
            }
            j_0 += 1;
        }
    }
    (*cdef_info_0).cdef_damping = damping;
    av1_cdef_dealloc_data(cdef_search_ctx);
}
