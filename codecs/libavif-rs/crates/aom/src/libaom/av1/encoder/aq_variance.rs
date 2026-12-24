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

// Ported from upstream/aom/av1/encoder/aq_variance.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::common::seg_common::{
    av1_clearall_segfeatures, av1_enable_segfeature, av1_set_segdata,
};
use crate::av1::encoder::dwt::av1_haar_ac_sad_mxn_uint8_input;
use crate::av1::encoder::ratectrl::av1_compute_qdelta_by_rate;
use crate::av1::encoder::segmentation::{av1_disable_segmentation, av1_enable_segmentation};
use crate::av1::encoder::types::*;
use crate::platform::libm::{log1p, qsort, round};
use crate::types::*;
use libc::memset;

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
static mi_size_wide: [u8; 22] = [
    1, 1, 2, 2, 2, 4, 4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 1, 4, 2, 8, 4, 16,
];
static mi_size_high: [u8; 22] = [
    1, 2, 1, 2, 4, 2, 4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 4, 1, 8, 2, 16, 4,
];
static block_size_wide: [u8; 22] = [
    4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64, 128, 128, 4, 16, 8, 32, 16, 64,
];
static block_size_high: [u8; 22] = [
    4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 64, 32, 64, 128, 64, 128, 16, 4, 32, 8, 64, 16,
];
static num_pels_log2_lookup: [u8; 22] = [
    4, 5, 5, 6, 7, 7, 8, 9, 9, 10, 11, 11, 12, 13, 13, 14, 6, 6, 8, 8, 10, 10,
];
#[inline]
unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        1
    } else {
        0
    };
}
#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_consumption_stage_twopass(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).oxcf.pass as u32 >= AOM_RC_SECOND_PASS as i32 as u32) as i32;
}
static rate_ratio: [f64; 8] = [
    2.2f64, 1.7f64, 1.3f64, 1.0f64, 0.9f64, 0.8f64, 0.7f64, 0.6f64,
];
static deltaq_rate_ratio: [f64; 8] = [
    2.5f64, 2.0f64, 1.5f64, 1.0f64, 0.75f64, 1.0f64, 1.0f64, 1.0f64,
];
pub const ENERGY_MIN: i32 = -4;
pub const ENERGY_MAX: i32 = 1;
static segment_id: [i32; 6] = [0, 1, 1, 2, 3, 4];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_vaq_frame_setup")]
pub unsafe extern "C-unwind" fn av1_vaq_frame_setup(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let refresh_frame: *const RefreshFrameInfo = &raw mut (*cpi).refresh_frame;
    let base_qindex: i32 = (*cm).quant_params.base_qindex;
    let seg: *mut segmentation = &raw mut (*cm).seg;
    let mut i: i32 = 0;
    let resolution_change: i32 = (!((*cm).prev_frame).is_null()
        && ((*cm).width != (*(*cm).prev_frame).width || (*cm).height != (*(*cm).prev_frame).height))
        as i32;
    let mut avg_energy: i32 = ((*cpi).twopass_frame.mb_av_energy - 2 as f64) as i32;
    let mut avg_ratio: f64 = 0.;
    if avg_energy > 7 {
        avg_energy = 7;
    }
    if avg_energy < 0 {
        avg_energy = 0;
    }
    avg_ratio = rate_ratio[avg_energy as usize];
    if resolution_change != 0 {
        memset(
            (*cpi).enc_seg.map as *mut core::ffi::c_void,
            0,
            ((*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols) as usize,
        );
        av1_clearall_segfeatures(seg);
        av1_disable_segmentation(seg);
        return;
    }
    if frame_is_intra_only(cm) != 0
        || (*cm).features.error_resilient_mode as i32 != 0
        || (*refresh_frame).alt_ref_frame as i32 != 0
        || (*refresh_frame).golden_frame as i32 != 0 && (*cpi).rc.is_src_frame_alt_ref == 0
    {
        (*cpi).vaq_refresh = 1;
        av1_enable_segmentation(seg);
        av1_clearall_segfeatures(seg);
        i = 0;
        while i < MAX_SEGMENTS {
            let mut qindex_delta: i32 = av1_compute_qdelta_by_rate(
                cpi,
                (*cm).current_frame.frame_type,
                base_qindex,
                rate_ratio[i as usize] / avg_ratio,
            );
            if base_qindex != 0 && base_qindex + qindex_delta == 0 {
                qindex_delta = -base_qindex + 1;
            }
            av1_set_segdata(
                seg,
                i,
                SEG_LVL_ALT_Q as i32 as SEG_LVL_FEATURES,
                qindex_delta,
            );
            av1_enable_segfeature(seg, i, SEG_LVL_ALT_Q as i32 as SEG_LVL_FEATURES);
            i += 1;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_log_block_avg")]
pub unsafe extern "C-unwind" fn av1_log_block_avg(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bs: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let mut sum: u32 = 0;
    let mut avg: u32 = 0;
    let mut num_pix: u32 = 0;
    let mut r: i32 = 0;
    let mut c: i32 = 0;
    let pic_w: i32 = (*cpi).common.width;
    let pic_h: i32 = (*cpi).common.height;
    let bw: i32 = MI_SIZE * mi_size_wide[bs as usize] as i32;
    let bh: i32 = MI_SIZE * mi_size_high[bs as usize] as i32;
    let x16: *const u16 = (((*x).plane[0].src.buf as usize) << 1) as *mut u16;
    sum = 0 as u32;
    num_pix = 0 as u32;
    avg = 0 as u32;
    let row: i32 = mi_row << MI_SIZE_LOG2;
    let col: i32 = mi_col << MI_SIZE_LOG2;
    r = row;
    while r < row + bh && r < pic_h {
        c = col;
        while c < col + bw && c < pic_w {
            sum = sum.wrapping_add(
                *x16.offset((r * (*x).plane[0].src.stride) as isize)
                    .offset(c as isize) as u32,
            );
            num_pix = num_pix.wrapping_add(1);
            c += 1;
        }
        r += 1;
    }
    if num_pix != 0 as u32 {
        avg = sum.wrapping_div(num_pix);
    }
    return avg as i32;
}
pub const DEFAULT_E_MIDPOINT: f64 = 10.0f64;
unsafe extern "C-unwind" fn haar_ac_energy(x: *const MACROBLOCK, bs: BLOCK_SIZE) -> u32 {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let stride: i32 = (*x).plane[0].src.stride;
    let buf: *const u8 = (*x).plane[0].src.buf;
    let num_8x8_cols: i32 = block_size_wide[bs as usize] as i32 / 8;
    let num_8x8_rows: i32 = block_size_high[bs as usize] as i32 / 8;
    let hbd: i32 = is_cur_buf_hbd(xd) as i32;
    let var: i64 = av1_haar_ac_sad_mxn_uint8_input(buf, stride, hbd, num_8x8_rows, num_8x8_cols);
    return (var as u64).wrapping_mul(256 as u64) as u32
        >> num_pels_log2_lookup[bs as usize] as i32;
}
unsafe extern "C-unwind" fn log_block_wavelet_energy(x: *const MACROBLOCK, bs: BLOCK_SIZE) -> f64 {
    let haar_sad: u32 = haar_ac_energy(x, bs);
    return log1p(haar_sad as f64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_block_wavelet_energy_level"
)]
pub unsafe extern "C-unwind" fn av1_block_wavelet_energy_level(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bs: BLOCK_SIZE,
) -> i32 {
    let mut energy: f64 = 0.;
    let mut energy_midpoint: f64 = 0.;
    energy_midpoint = if is_stat_consumption_stage_twopass(cpi) != 0 {
        (*cpi).twopass_frame.frame_avg_haar_energy
    } else {
        DEFAULT_E_MIDPOINT
    };
    energy = log_block_wavelet_energy(x, bs) - energy_midpoint;
    return clamp(round(energy) as i32, ENERGY_MIN, ENERGY_MAX);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_compute_q_from_energy_level_deltaq_mode"
)]
pub unsafe extern "C-unwind" fn av1_compute_q_from_energy_level_deltaq_mode(
    cpi: *const AV1_COMP,
    block_var_level: i32,
) -> i32 {
    let mut rate_level: i32 = 0;
    let cm: *const AV1_COMMON = &(*cpi).common;
    if DELTA_Q_PERCEPTUAL_MODULATION == 1 {
        if cfg!(debug_assertions) as i32 != 0 && !(block_var_level >= -4 && block_var_level <= 1) {
            crate::platform::ferrisma_assert_fail(
                b"(block_var_level) >= ENERGY_MIN && (block_var_level) <= ENERGY_MAX\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/aq_variance.c\0" as *const u8
                    as *const core::ffi::c_char,
                159 as u32,
                (::core::mem::transmute::<[u8; 44], [core::ffi::c_char; 44]>(
                    *b"av1_compute_q_from_energy_level_deltaq_mode\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        rate_level = segment_id[(block_var_level - ENERGY_MIN) as usize];
    } else {
        rate_level = block_var_level;
    }
    let base_qindex: i32 = (*cm).quant_params.base_qindex;
    let mut qindex_delta: i32 = av1_compute_qdelta_by_rate(
        cpi as *const AV1_COMP,
        (*cm).current_frame.frame_type,
        base_qindex,
        deltaq_rate_ratio[rate_level as usize],
    );
    if base_qindex != 0 && base_qindex + qindex_delta == 0 {
        qindex_delta = -base_qindex + 1;
    }
    return base_qindex + qindex_delta;
}
unsafe extern "C-unwind" fn comp_unsigned_int(
    a: *const core::ffi::c_void,
    b: *const core::ffi::c_void,
) -> i32 {
    let arg1: u32 = *(a as *const u32);
    let arg2: u32 = *(b as *const u32);
    return (arg1 > arg2) as i32 - (arg1 < arg2) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_variance_boost_block_variance"
)]
pub unsafe extern "C-unwind" fn av1_get_variance_boost_block_variance(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
) -> u32 {
    static av1_highbd_all_zeros: crate::platform::Aligned16<[u16; 8]> =
        crate::platform::Aligned16([0 as u16, 0, 0, 0, 0, 0, 0, 0]);
    static av1_all_zeros: crate::platform::Aligned16<[u8; 8]> =
        crate::platform::Aligned16([0 as u8, 0, 0, 0, 0, 0, 0, 0]);
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mut sse: u32 = 0;
    let octile: i32 = 5;
    let all_zeros: *const u8 = if is_cur_buf_hbd(xd) != 0 {
        (core::ptr::addr_of!(av1_highbd_all_zeros.0).cast::<u16>() as usize >> 1) as *mut u8
            as *const u8
    } else {
        core::ptr::addr_of!(av1_all_zeros.0).cast::<u8>()
    };
    let mut variances: [u32; 64] = [0; 64];
    let vf: aom_variance_fn_t = (*(*cpi).ppi).fn_ptr[BLOCK_8X8 as i32 as usize].vf;
    let mut subb_i: i32 = 0;
    while subb_i < SUBBLOCKS_IN_SB_DIM {
        let i: i32 = subb_i * SUBBLOCK_SIZE;
        let mut subb_j: i32 = 0;
        while subb_j < SUBBLOCKS_IN_SB_DIM {
            let j: i32 = subb_j * SUBBLOCK_SIZE;
            variances[(subb_i * SUBBLOCKS_IN_SB_DIM + subb_j) as usize] = (vf
                .expect("non-null function pointer")(
                ((*x).plane[0].src.buf)
                    .offset((i * (*x).plane[0].src.stride) as isize)
                    .offset(j as isize),
                (*x).plane[0].src.stride,
                all_zeros,
                0,
                &raw mut sse,
            ))
            .wrapping_div(64 as u32);
            subb_j += 1;
        }
        subb_i += 1;
    }
    qsort(
        variances.as_mut_ptr() as *mut core::ffi::c_void,
        SUBBLOCKS_IN_SB as usize,
        ::core::mem::size_of::<u32>() as usize,
        Some(comp_unsigned_int),
    );
    if cfg!(debug_assertions) as i32 != 0 && !(octile >= 1 && octile <= 8) {
        crate::platform::ferrisma_assert_fail(
            b"octile >= 1 && octile <= 8\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/aq_variance.c\0" as *const u8 as *const core::ffi::c_char,
            232 as u32,
            (::core::mem::transmute::<[u8; 38], [core::ffi::c_char; 38]>(
                *b"av1_get_variance_boost_block_variance\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let middle_index: i32 = octile * SUBBLOCKS_IN_OCTILE - 1;
    let lower_index: i32 = if 64 / 8 * (64 / 8) / 8 - 1 > middle_index - 64 / 8 * (64 / 8) / 8 {
        64 / 8 * (64 / 8) / 8 - 1
    } else {
        middle_index - 64 / 8 * (64 / 8) / 8
    };
    let upper_index: i32 = if (64 / 8 * (64 / 8) - 1) < middle_index + 64 / 8 * (64 / 8) / 8 {
        64 / 8 * (64 / 8) - 1
    } else {
        middle_index + 64 / 8 * (64 / 8) / 8
    };
    let variance: u32 = (variances[lower_index as usize])
        .wrapping_add((variances[middle_index as usize]).wrapping_mul(2 as u32))
        .wrapping_add(variances[upper_index as usize])
        .wrapping_add(2 as u32)
        .wrapping_div(4 as u32);
    return variance;
}
pub const SUPERBLOCK_SIZE: i32 = 64;
pub const SUBBLOCK_SIZE: i32 = 8;
pub const SUBBLOCKS_IN_SB_DIM: i32 = SUPERBLOCK_SIZE / SUBBLOCK_SIZE;
pub const SUBBLOCKS_IN_SB: i32 = SUBBLOCKS_IN_SB_DIM * SUBBLOCKS_IN_SB_DIM;
pub const SUBBLOCKS_IN_OCTILE: i32 = SUBBLOCKS_IN_SB / 8;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_log_block_var")]
pub unsafe extern "C-unwind" fn av1_log_block_var(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bs: BLOCK_SIZE,
) -> i32 {
    static av1_highbd_all_zeros: crate::platform::Aligned16<[u16; 128]> =
        crate::platform::Aligned16([
            0 as u16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ]);
    static av1_all_zeros: crate::platform::Aligned16<[u8; 128]> = crate::platform::Aligned16([
        0 as u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ]);
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mut var: f64 = 0 as f64;
    let mut sse: u32 = 0;
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let right_overflow: i32 = if (*xd).mb_to_right_edge < 0 {
        -(*xd).mb_to_right_edge >> 3
    } else {
        0
    };
    let bottom_overflow: i32 = if (*xd).mb_to_bottom_edge < 0 {
        -(*xd).mb_to_bottom_edge >> 3
    } else {
        0
    };
    let bw: i32 = MI_SIZE * mi_size_wide[bs as usize] as i32 - right_overflow;
    let bh: i32 = MI_SIZE * mi_size_high[bs as usize] as i32 - bottom_overflow;
    let vf: aom_variance_fn_t = (*(*cpi).ppi).fn_ptr[BLOCK_4X4 as i32 as usize].vf;
    i = 0;
    while i < bh {
        j = 0;
        while j < bw {
            if is_cur_buf_hbd(xd) != 0 {
                var += log1p(
                    vf.expect("non-null function pointer")(
                        ((*x).plane[0].src.buf)
                            .offset((i * (*x).plane[0].src.stride) as isize)
                            .offset(j as isize),
                        (*x).plane[0].src.stride,
                        (core::ptr::addr_of!(av1_highbd_all_zeros.0).cast::<u16>() as usize >> 1)
                            as *mut u8,
                        0,
                        &raw mut sse,
                    ) as f64
                        / 16.0f64,
                );
            } else {
                var += log1p(
                    vf.expect("non-null function pointer")(
                        ((*x).plane[0].src.buf)
                            .offset((i * (*x).plane[0].src.stride) as isize)
                            .offset(j as isize),
                        (*x).plane[0].src.stride,
                        core::ptr::addr_of!(av1_all_zeros.0).cast::<u8>(),
                        0,
                        &raw mut sse,
                    ) as f64
                        / 16.0f64,
                );
            }
            j += 4;
        }
        i += 4;
    }
    var /= (bw / 4 * bh / 4) as f64;
    if var > 7 as f64 {
        var = 7 as f64;
    }
    return var as i32;
}
