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

// Ported from upstream/aom/av1/common/av1_loopfilter.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::aom_dsp_rtcd::{
    aom_highbd_lpf_horizontal_14, aom_highbd_lpf_horizontal_14_dual, aom_highbd_lpf_horizontal_4,
    aom_highbd_lpf_horizontal_4_dual, aom_highbd_lpf_horizontal_6,
    aom_highbd_lpf_horizontal_6_dual, aom_highbd_lpf_horizontal_8,
    aom_highbd_lpf_horizontal_8_dual, aom_highbd_lpf_vertical_14, aom_highbd_lpf_vertical_14_dual,
    aom_highbd_lpf_vertical_4, aom_highbd_lpf_vertical_4_dual, aom_highbd_lpf_vertical_6,
    aom_highbd_lpf_vertical_6_dual, aom_highbd_lpf_vertical_8, aom_highbd_lpf_vertical_8_dual,
    aom_lpf_horizontal_14, aom_lpf_horizontal_14_dual, aom_lpf_horizontal_14_quad,
    aom_lpf_horizontal_4, aom_lpf_horizontal_4_dual, aom_lpf_horizontal_4_quad,
    aom_lpf_horizontal_6, aom_lpf_horizontal_6_dual, aom_lpf_horizontal_6_quad,
    aom_lpf_horizontal_8, aom_lpf_horizontal_8_dual, aom_lpf_horizontal_8_quad,
    aom_lpf_vertical_14, aom_lpf_vertical_14_dual, aom_lpf_vertical_14_quad, aom_lpf_vertical_4,
    aom_lpf_vertical_4_dual, aom_lpf_vertical_4_quad, aom_lpf_vertical_6, aom_lpf_vertical_6_dual,
    aom_lpf_vertical_6_quad, aom_lpf_vertical_8, aom_lpf_vertical_8_dual, aom_lpf_vertical_8_quad,
};
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::types::*;
use libc::memset;

pub type USE_FILTER_TYPE = u8;
pub const USE_SINGLE: u32 = 0;
pub const USE_DUAL: u32 = 1;
pub const USE_QUAD: u32 = 2;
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
static max_txsize_rect_lookup: [TX_SIZE; 22] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X8 as i32 as TX_SIZE,
    TX_8X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X16 as i32 as TX_SIZE,
    TX_16X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X32 as i32 as TX_SIZE,
    TX_32X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X64 as i32 as TX_SIZE,
    TX_64X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_4X16 as i32 as TX_SIZE,
    TX_16X4 as i32 as TX_SIZE,
    TX_8X32 as i32 as TX_SIZE,
    TX_32X8 as i32 as TX_SIZE,
    TX_16X64 as i32 as TX_SIZE,
    TX_64X16 as i32 as TX_SIZE,
];
static tx_size_wide: [i32; 19] = [
    4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64,
];
static tx_size_high: [i32; 19] = [
    4, 8, 16, 32, 64, 8, 4, 16, 8, 32, 16, 64, 32, 16, 4, 32, 8, 64, 16,
];
static tx_size_wide_unit: [i32; 19] = [1, 2, 4, 8, 16, 1, 2, 2, 4, 4, 8, 8, 16, 1, 4, 2, 8, 4, 16];
static tx_size_high_unit: [i32; 19] = [1, 2, 4, 8, 16, 2, 1, 4, 2, 8, 4, 16, 8, 4, 1, 8, 2, 16, 4];
static tx_size_wide_unit_log2: [i32; 19] =
    [0, 1, 2, 3, 4, 0, 1, 1, 2, 2, 3, 3, 4, 0, 2, 1, 3, 2, 4];
static tx_size_high_unit_log2: [i32; 19] =
    [0, 1, 2, 3, 4, 1, 0, 2, 1, 3, 2, 4, 3, 2, 0, 3, 1, 4, 2];
#[inline]
unsafe extern "C-unwind" fn segfeature_active(
    seg: *const segmentation,
    segment_id: u8,
    feature_id: SEG_LVL_FEATURES,
) -> i32 {
    return ((*seg).enabled as i32 != 0
        && (*seg).feature_mask[segment_id as usize] & (1 << feature_id as i32) as u32 != 0)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_segdata(
    seg: *const segmentation,
    segment_id: i32,
    feature_id: SEG_LVL_FEATURES,
) -> i32 {
    return (*seg).feature_data[segment_id as usize][feature_id as usize] as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_intrabc_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (*mbmi).use_intrabc() as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_inter_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_intrabc_block(mbmi) != 0 || (*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32)
        as i32;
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
unsafe extern "C-unwind" fn av1_get_txb_size_index(
    bsize: BLOCK_SIZE,
    blk_row: i32,
    blk_col: i32,
) -> i32 {
    static tw_w_log2_table: [u8; 22] = [
        0 as u8, 0 as u8, 0 as u8, 0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8,
        3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 0 as u8, 1 as u8, 1 as u8, 2 as u8,
        2 as u8, 3 as u8,
    ];
    static tw_h_log2_table: [u8; 22] = [
        0 as u8, 0 as u8, 0 as u8, 0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8,
        3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 3 as u8, 1 as u8, 0 as u8, 2 as u8, 1 as u8,
        3 as u8, 2 as u8,
    ];
    static stride_log2_table: [u8; 22] = [
        0 as u8, 0 as u8, 1 as u8, 1 as u8, 0 as u8, 1 as u8, 1 as u8, 0 as u8, 1 as u8, 1 as u8,
        0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 0 as u8, 1 as u8, 0 as u8, 1 as u8,
        0 as u8, 1 as u8,
    ];
    let index: i32 = ((blk_row >> tw_h_log2_table[bsize as usize] as i32)
        << stride_log2_table[bsize as usize] as i32)
        + (blk_col >> tw_w_log2_table[bsize as usize] as i32);
    if cfg!(debug_assertions) as i32 != 0 && !(index < 16) {
        crate::platform::ferrisma_assert_fail(
            b"index < INTER_TX_SIZE_BUF_LEN\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1225 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_get_txb_size_index\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return index;
}
#[inline]
extern "C-unwind" fn av1_get_adjusted_tx_size(tx_size: TX_SIZE) -> TX_SIZE {
    match tx_size as i32 {
        4 | 12 | 11 => return TX_32X32 as i32 as TX_SIZE,
        18 => return TX_32X16 as i32 as TX_SIZE,
        17 => return TX_16X32 as i32 as TX_SIZE,
        _ => return tx_size,
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_get_max_uv_txsize(
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) -> TX_SIZE {
    let plane_bsize: BLOCK_SIZE =
        get_plane_block_size(bsize, subsampling_x, subsampling_y) as BLOCK_SIZE;
    if cfg!(debug_assertions) as i32 != 0 && !((plane_bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"plane_bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1381 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_get_max_uv_txsize\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let uv_tx: TX_SIZE = max_txsize_rect_lookup[plane_bsize as usize];
    return av1_get_adjusted_tx_size(uv_tx);
}
static seg_lvl_lf_lut: [[SEG_LVL_FEATURES; 2]; 3] = [
    [
        SEG_LVL_ALT_LF_Y_V as i32 as SEG_LVL_FEATURES,
        SEG_LVL_ALT_LF_Y_H as i32 as SEG_LVL_FEATURES,
    ],
    [
        SEG_LVL_ALT_LF_U as i32 as SEG_LVL_FEATURES,
        SEG_LVL_ALT_LF_U as i32 as SEG_LVL_FEATURES,
    ],
    [
        SEG_LVL_ALT_LF_V as i32 as SEG_LVL_FEATURES,
        SEG_LVL_ALT_LF_V as i32 as SEG_LVL_FEATURES,
    ],
];
static delta_lf_id_lut: [[i32; 2]; 3] = [[0, 1], [2, 2], [3, 3]];
static mode_lf_lut: [i32; 25] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 1, 1, 1, 1, 1, 1, 1, 0, 1,
];
unsafe extern "C-unwind" fn update_sharpness(lfi: *mut loop_filter_info_n, sharpness_lvl: i32) {
    let mut lvl: i32 = 0;
    lvl = 0;
    while lvl <= MAX_LOOP_FILTER {
        let mut block_inside_limit: i32 =
            lvl >> (sharpness_lvl > 0) as i32 + (sharpness_lvl > 4) as i32;
        if sharpness_lvl > 0 {
            if block_inside_limit > 9 - sharpness_lvl {
                block_inside_limit = 9 - sharpness_lvl;
            }
        }
        if block_inside_limit < 1 {
            block_inside_limit = 1;
        }
        memset(
            ((*lfi).lfthr[lvl as usize].lim).as_mut_ptr() as *mut core::ffi::c_void,
            block_inside_limit,
            SIMD_WIDTH as usize,
        );
        memset(
            ((*lfi).lfthr[lvl as usize].mblim).as_mut_ptr() as *mut core::ffi::c_void,
            2 * (lvl + 2) + block_inside_limit,
            SIMD_WIDTH as usize,
        );
        lvl += 1;
    }
}
unsafe extern "C-unwind" fn get_filter_level(
    cm: *const AV1_COMMON,
    lfi_n: *const loop_filter_info_n,
    dir_idx: i32,
    plane: i32,
    mbmi: *const MB_MODE_INFO,
) -> u8 {
    let segment_id: i32 = (*mbmi).segment_id() as i32;
    if (*cm).delta_q_info.delta_lf_present_flag != 0 {
        let mut delta_lf: i8 = 0;
        if (*cm).delta_q_info.delta_lf_multi != 0 {
            let delta_lf_idx: i32 = delta_lf_id_lut[plane as usize][dir_idx as usize];
            delta_lf = (*mbmi).delta_lf[delta_lf_idx as usize];
        } else {
            delta_lf = (*mbmi).delta_lf_from_base;
        }
        let mut base_level: i32 = 0;
        if plane == 0 {
            base_level = (*cm).lf.filter_level[dir_idx as usize];
        } else if plane == 1 {
            base_level = (*cm).lf.filter_level_u;
        } else {
            base_level = (*cm).lf.filter_level_v;
        }
        let mut lvl_seg: i32 = clamp(delta_lf as i32 + base_level, 0, MAX_LOOP_FILTER);
        if cfg!(debug_assertions) as i32 != 0 && !(plane >= 0 && plane <= 2) {
            crate::platform::ferrisma_assert_fail(
                b"plane >= 0 && plane <= 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                    as *const core::ffi::c_char,
                89 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"get_filter_level\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let seg_lf_feature_id: i32 = seg_lvl_lf_lut[plane as usize][dir_idx as usize] as i32;
        if segfeature_active(
            &(*cm).seg,
            segment_id as u8,
            seg_lf_feature_id as SEG_LVL_FEATURES,
        ) != 0
        {
            let data: i32 = get_segdata(
                &(*cm).seg,
                segment_id,
                seg_lf_feature_id as SEG_LVL_FEATURES,
            ) as i32;
            lvl_seg = clamp(lvl_seg + data, 0, MAX_LOOP_FILTER);
        }
        if (*cm).lf.mode_ref_delta_enabled != 0 {
            let scale: i32 = 1 << (lvl_seg >> 5);
            lvl_seg += (*cm).lf.ref_deltas[(*mbmi).ref_frame[0] as usize] as i32 * scale;
            if (*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32 {
                lvl_seg += (*cm).lf.mode_deltas[mode_lf_lut[(*mbmi).mode as usize] as usize] as i32
                    * scale;
            }
            lvl_seg = clamp(lvl_seg, 0, MAX_LOOP_FILTER);
        }
        return lvl_seg as u8;
    } else {
        return (*lfi_n).lvl[plane as usize][segment_id as usize][dir_idx as usize]
            [(*mbmi).ref_frame[0] as usize][mode_lf_lut[(*mbmi).mode as usize] as usize];
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_loop_filter_init")]
pub unsafe extern "C-unwind" fn av1_loop_filter_init(cm: *mut AV1_COMMON) {
    if cfg!(debug_assertions) as i32 != 0
        && !(MB_MODE_COUNT as i32
            == (::core::mem::size_of::<[i32; 25]>() as usize)
                .wrapping_div(::core::mem::size_of::<i32>() as usize) as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"MB_MODE_COUNT == NELEMENTS(mode_lf_lut)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8 as *const core::ffi::c_char,
            111 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_loop_filter_init\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let lfi: *mut loop_filter_info_n = &raw mut (*cm).lf_info;
    let lf: *mut loopfilter = &raw mut (*cm).lf;
    let mut lvl: i32 = 0;
    update_sharpness(lfi, (*lf).sharpness_level);
    lvl = 0;
    while lvl <= MAX_LOOP_FILTER {
        memset(
            ((*lfi).lfthr[lvl as usize].hev_thr).as_mut_ptr() as *mut core::ffi::c_void,
            lvl >> 4,
            SIMD_WIDTH as usize,
        );
        lvl += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_loop_filter_frame_init"
)]
pub unsafe extern "C-unwind" fn av1_loop_filter_frame_init(
    cm: *mut AV1_COMMON,
    plane_start: i32,
    plane_end: i32,
) {
    let mut filt_lvl: [i32; 3] = [0; 3];
    let mut filt_lvl_r: [i32; 3] = [0; 3];
    let mut plane: i32 = 0;
    let mut seg_id: i32 = 0;
    let lfi: *mut loop_filter_info_n = &raw mut (*cm).lf_info;
    let lf: *mut loopfilter = &raw mut (*cm).lf;
    let seg: *const segmentation = &raw mut (*cm).seg;
    update_sharpness(lfi, (*lf).sharpness_level);
    filt_lvl[0] = (*cm).lf.filter_level[0];
    filt_lvl[1] = (*cm).lf.filter_level_u;
    filt_lvl[2] = (*cm).lf.filter_level_v;
    filt_lvl_r[0] = (*cm).lf.filter_level[1];
    filt_lvl_r[1] = (*cm).lf.filter_level_u;
    filt_lvl_r[2] = (*cm).lf.filter_level_v;
    if cfg!(debug_assertions) as i32 != 0 && !(plane_start >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"plane_start >= AOM_PLANE_Y\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8 as *const core::ffi::c_char,
            150 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"av1_loop_filter_frame_init\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(plane_end <= 3) {
        crate::platform::ferrisma_assert_fail(
            b"plane_end <= MAX_MB_PLANE\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8 as *const core::ffi::c_char,
            151 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"av1_loop_filter_frame_init\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    plane = plane_start;
    while plane < plane_end {
        if plane == 0 && filt_lvl[0] == 0 && filt_lvl_r[0] == 0 {
            break;
        }
        if !(plane == 1 && filt_lvl[1] == 0) {
            if !(plane == 2 && filt_lvl[2] == 0) {
                seg_id = 0;
                while seg_id < MAX_SEGMENTS {
                    let mut dir: i32 = 0;
                    while dir < 2 {
                        let mut lvl_seg: i32 = if dir == 0 {
                            filt_lvl[plane as usize]
                        } else {
                            filt_lvl_r[plane as usize]
                        };
                        let seg_lf_feature_id: i32 =
                            seg_lvl_lf_lut[plane as usize][dir as usize] as i32;
                        if segfeature_active(
                            seg,
                            seg_id as u8,
                            seg_lf_feature_id as SEG_LVL_FEATURES,
                        ) != 0
                        {
                            let data: i32 = get_segdata(
                                &raw mut (*cm).seg,
                                seg_id,
                                seg_lf_feature_id as SEG_LVL_FEATURES,
                            ) as i32;
                            lvl_seg = clamp(lvl_seg + data, 0, MAX_LOOP_FILTER);
                        }
                        if (*lf).mode_ref_delta_enabled == 0 {
                            memset(
                                ((*lfi).lvl[plane as usize][seg_id as usize][dir as usize])
                                    .as_mut_ptr()
                                    as *mut core::ffi::c_void,
                                lvl_seg,
                                ::core::mem::size_of::<[[u8; 2]; 8]>() as usize,
                            );
                        } else {
                            let mut ref_0: i32 = 0;
                            let mut mode: i32 = 0;
                            let scale: i32 = 1 << (lvl_seg >> 5);
                            let intra_lvl: i32 = lvl_seg
                                + (*lf).ref_deltas[INTRA_FRAME as i32 as usize] as i32 * scale;
                            (*lfi).lvl[plane as usize][seg_id as usize][dir as usize]
                                [INTRA_FRAME as i32 as usize][0] =
                                clamp(intra_lvl, 0, MAX_LOOP_FILTER) as u8;
                            ref_0 = LAST_FRAME as i32;
                            while ref_0 < REF_FRAMES as i32 {
                                mode = 0;
                                while mode < MAX_MODE_LF_DELTAS {
                                    let inter_lvl: i32 = lvl_seg
                                        + (*lf).ref_deltas[ref_0 as usize] as i32 * scale
                                        + (*lf).mode_deltas[mode as usize] as i32 * scale;
                                    (*lfi).lvl[plane as usize][seg_id as usize][dir as usize]
                                        [ref_0 as usize][mode as usize] =
                                        clamp(inter_lvl, 0, MAX_LOOP_FILTER) as u8;
                                    mode += 1;
                                }
                                ref_0 += 1;
                            }
                        }
                        dir += 1;
                    }
                    seg_id += 1;
                }
            }
        }
        plane += 1;
    }
}
#[inline(always)]
unsafe extern "C-unwind" fn get_transform_size(
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
    mi_row: i32,
    mi_col: i32,
    plane: i32,
    ss_x: i32,
    ss_y: i32,
) -> TX_SIZE {
    if cfg!(debug_assertions) as i32 != 0 && mbmi.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"mbmi != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8 as *const core::ffi::c_char,
            200 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"get_transform_size\0"))
                .as_ptr(),
        );
    } else {
    };
    if !xd.is_null() && (*xd).lossless[(*mbmi).segment_id() as usize] != 0 {
        return TX_4X4 as i32 as TX_SIZE;
    }
    let mut tx_size: TX_SIZE = (if plane == AOM_PLANE_Y {
        (*mbmi).tx_size as i32
    } else {
        av1_get_max_uv_txsize((*mbmi).bsize, ss_x, ss_y) as i32
    }) as TX_SIZE;
    if cfg!(debug_assertions) as i32 != 0 && !((tx_size as i32) < TX_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"tx_size < TX_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8 as *const core::ffi::c_char,
            206 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"get_transform_size\0"))
                .as_ptr(),
        );
    } else {
    };
    if plane == AOM_PLANE_Y && is_inter_block(mbmi) != 0 && (*mbmi).skip_txfm == 0 {
        let sb_type: BLOCK_SIZE = (*mbmi).bsize;
        let blk_row: i32 = mi_row & mi_size_high[sb_type as usize] as i32 - 1;
        let blk_col: i32 = mi_col & mi_size_wide[sb_type as usize] as i32 - 1;
        let mb_tx_size: TX_SIZE =
            (*mbmi).inter_tx_size[av1_get_txb_size_index(sb_type, blk_row, blk_col) as usize];
        if cfg!(debug_assertions) as i32 != 0 && !((mb_tx_size as i32) < TX_SIZES_ALL as i32) {
            crate::platform::ferrisma_assert_fail(
                b"mb_tx_size < TX_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                    as *const core::ffi::c_char,
                213 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"get_transform_size\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        tx_size = mb_tx_size;
    }
    return tx_size;
}
static tx_dim_to_filter_length: [i32; 5] = [4, 8, 14, 14, 14];
unsafe extern "C-unwind" fn set_lpf_parameters(
    params: *mut AV1_DEBLOCKING_PARAMETERS,
    mode_step: isize,
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    edge_dir: EDGE_DIR,
    x: u32,
    y: u32,
    plane: i32,
    plane_ptr: *const macroblockd_plane,
) -> TX_SIZE {
    (*params).filter_length = 0 as u8;
    let width: u32 = (*plane_ptr).dst.width as u32;
    let height: u32 = (*plane_ptr).dst.height as u32;
    if width <= x || height <= y {
        return TX_4X4 as i32 as TX_SIZE;
    }
    let scale_horz: u32 = (*plane_ptr).subsampling_x as u32;
    let scale_vert: u32 = (*plane_ptr).subsampling_y as u32;
    let mi_row: i32 = (scale_vert | y << scale_vert >> MI_SIZE_LOG2) as i32;
    let mi_col: i32 = (scale_horz | x << scale_horz >> MI_SIZE_LOG2) as i32;
    let mi: *mut *mut MB_MODE_INFO = ((*cm).mi_params.mi_grid_base)
        .offset((mi_row * (*cm).mi_params.mi_stride) as isize)
        .offset(mi_col as isize);
    let mbmi: *const MB_MODE_INFO = *mi.offset(0);
    if mbmi.is_null() {
        return TX_INVALID as i32 as TX_SIZE;
    }
    let ts: TX_SIZE = get_transform_size(
        xd,
        *mi.offset(0),
        mi_row,
        mi_col,
        plane,
        scale_horz as i32,
        scale_vert as i32,
    ) as TX_SIZE;
    let coord: u32 = if VERT_EDGE as i32 == edge_dir as i32 {
        x
    } else {
        y
    };
    let transform_masks: u32 = (if edge_dir as i32 == VERT_EDGE as i32 {
        tx_size_wide[ts as usize] - 1
    } else {
        tx_size_high[ts as usize] - 1
    }) as u32;
    let tu_edge: i32 = if coord & transform_masks != 0 { 0 } else { 1 };
    if tu_edge == 0 {
        return ts;
    }
    let curr_level: u32 = get_filter_level(cm, &(*cm).lf_info, edge_dir as i32, plane, mbmi) as u32;
    let curr_skipped: i32 = ((*mbmi).skip_txfm as i32 != 0 && is_inter_block(mbmi) != 0) as i32;
    let mut level: u32 = curr_level;
    if coord != 0 {
        let mi_prev: *const MB_MODE_INFO = *mi.offset(-(mode_step as isize));
        if mi_prev.is_null() {
            return TX_INVALID as i32 as TX_SIZE;
        }
        let pv_row: i32 = if VERT_EDGE as i32 == edge_dir as i32 {
            mi_row
        } else {
            mi_row - (1 << scale_vert)
        };
        let pv_col: i32 = if VERT_EDGE as i32 == edge_dir as i32 {
            mi_col - (1 << scale_horz)
        } else {
            mi_col
        };
        let pv_ts: TX_SIZE = get_transform_size(
            xd,
            mi_prev,
            pv_row,
            pv_col,
            plane,
            scale_horz as i32,
            scale_vert as i32,
        ) as TX_SIZE;
        let pv_lvl: u32 =
            get_filter_level(cm, &(*cm).lf_info, edge_dir as i32, plane, mi_prev) as u32;
        let pv_skip_txfm: i32 =
            ((*mi_prev).skip_txfm as i32 != 0 && is_inter_block(mi_prev) != 0) as i32;
        let bsize: BLOCK_SIZE = get_plane_block_size(
            (*mbmi).bsize,
            (*plane_ptr).subsampling_x,
            (*plane_ptr).subsampling_y,
        ) as BLOCK_SIZE;
        if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
            crate::platform::ferrisma_assert_fail(
                b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                    as *const core::ffi::c_char,
                291 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"set_lpf_parameters\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let prediction_masks: i32 = if edge_dir as i32 == VERT_EDGE as i32 {
            block_size_wide[bsize as usize] as i32 - 1
        } else {
            block_size_high[bsize as usize] as i32 - 1
        };
        let pu_edge: i32 = (coord & prediction_masks as u32 == 0) as i32;
        if (curr_level != 0 || pv_lvl != 0)
            && (pv_skip_txfm == 0 || curr_skipped == 0 || pu_edge != 0)
        {
            let dim: i32 = if VERT_EDGE as i32 == edge_dir as i32 {
                if tx_size_wide_unit_log2[ts as usize] < tx_size_wide_unit_log2[pv_ts as usize] {
                    tx_size_wide_unit_log2[ts as usize]
                } else {
                    tx_size_wide_unit_log2[pv_ts as usize]
                }
            } else if tx_size_high_unit_log2[ts as usize] < tx_size_high_unit_log2[pv_ts as usize] {
                tx_size_high_unit_log2[ts as usize]
            } else {
                tx_size_high_unit_log2[pv_ts as usize]
            };
            if plane != 0 {
                (*params).filter_length = (if dim == 0 { 4 } else { 6 }) as u8;
            } else {
                if cfg!(debug_assertions) as i32 != 0 && !(dim < TX_SIZES as i32) {
                    crate::platform::ferrisma_assert_fail(
                        b"dim < TX_SIZES\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                            as *const core::ffi::c_char,
                        308 as u32,
                        (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                            *b"set_lpf_parameters\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                if cfg!(debug_assertions) as i32 != 0 && !(dim >= 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"dim >= 0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                            as *const core::ffi::c_char,
                        309 as u32,
                        (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                            *b"set_lpf_parameters\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*params).filter_length = tx_dim_to_filter_length[dim as usize] as u8;
            }
            level = if curr_level != 0 { curr_level } else { pv_lvl };
        }
    }
    if (*params).filter_length != 0 {
        let limits: *const loop_filter_thresh =
            ((*cm).lf_info.lfthr).as_ptr().offset(level as isize);
        (*params).lfthr = limits;
    }
    return ts;
}
static vert_filter_length_luma: [[u32; 19]; 19] = [
    [4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4],
    [4, 8, 8, 8, 8, 4, 8, 8, 8, 8, 8, 8, 8, 4, 8, 8, 8, 8, 8],
    [
        4, 8, 14, 14, 14, 4, 8, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14, 14,
    ],
    [
        4, 8, 14, 14, 14, 4, 8, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14, 14,
    ],
    [
        4, 8, 14, 14, 14, 4, 8, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14, 14,
    ],
    [4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4],
    [4, 8, 8, 8, 8, 4, 8, 8, 8, 8, 8, 8, 8, 4, 8, 8, 8, 8, 8],
    [4, 8, 8, 8, 8, 4, 8, 8, 8, 8, 8, 8, 8, 4, 8, 8, 8, 8, 8],
    [
        4, 8, 14, 14, 14, 4, 8, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14, 14,
    ],
    [
        4, 8, 14, 14, 14, 4, 8, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14, 14,
    ],
    [
        4, 8, 14, 14, 14, 4, 8, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14, 14,
    ],
    [
        4, 8, 14, 14, 14, 4, 8, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14, 14,
    ],
    [
        4, 8, 14, 14, 14, 4, 8, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14, 14,
    ],
    [4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4],
    [
        4, 8, 14, 14, 14, 4, 8, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14, 14,
    ],
    [4, 8, 8, 8, 8, 4, 8, 8, 8, 8, 8, 8, 8, 4, 8, 8, 8, 8, 8],
    [
        4, 8, 14, 14, 14, 4, 8, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14, 14,
    ],
    [
        4, 8, 14, 14, 14, 4, 8, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14, 14,
    ],
    [
        4, 8, 14, 14, 14, 4, 8, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14, 14,
    ],
];
static horz_filter_length_luma: [[u32; 19]; 19] = [
    [4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4],
    [4, 8, 8, 8, 8, 8, 4, 8, 8, 8, 8, 8, 8, 8, 4, 8, 8, 8, 8],
    [
        4, 8, 14, 14, 14, 8, 4, 14, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14,
    ],
    [
        4, 8, 14, 14, 14, 8, 4, 14, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14,
    ],
    [
        4, 8, 14, 14, 14, 8, 4, 14, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14,
    ],
    [4, 8, 8, 8, 8, 8, 4, 8, 8, 8, 8, 8, 8, 8, 4, 8, 8, 8, 8],
    [4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4],
    [
        4, 8, 14, 14, 14, 8, 4, 14, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14,
    ],
    [4, 8, 8, 8, 8, 8, 4, 8, 8, 8, 8, 8, 8, 8, 4, 8, 8, 8, 8],
    [
        4, 8, 14, 14, 14, 8, 4, 14, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14,
    ],
    [
        4, 8, 14, 14, 14, 8, 4, 14, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14,
    ],
    [
        4, 8, 14, 14, 14, 8, 4, 14, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14,
    ],
    [
        4, 8, 14, 14, 14, 8, 4, 14, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14,
    ],
    [
        4, 8, 14, 14, 14, 8, 4, 14, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14,
    ],
    [4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4],
    [
        4, 8, 14, 14, 14, 8, 4, 14, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14,
    ],
    [4, 8, 8, 8, 8, 8, 4, 8, 8, 8, 8, 8, 8, 8, 4, 8, 8, 8, 8],
    [
        4, 8, 14, 14, 14, 8, 4, 14, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14,
    ],
    [
        4, 8, 14, 14, 14, 8, 4, 14, 8, 14, 14, 14, 14, 14, 4, 14, 8, 14, 14,
    ],
];
static vert_filter_length_chroma: [[u32; 19]; 19] = [
    [4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4],
    [4, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6],
    [4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4],
    [4, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6],
    [4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4],
    [4, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6],
];
static horz_filter_length_chroma: [[u32; 19]; 19] = [
    [4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4],
    [4, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6],
    [4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4],
    [4, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6],
    [4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4],
    [4, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6],
    [4, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6],
];
#[inline(always)]
unsafe extern "C-unwind" fn set_one_param_for_line_luma(
    params: *mut AV1_DEBLOCKING_PARAMETERS,
    tx_size: *mut TX_SIZE,
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    edge_dir: EDGE_DIR,
    mi_col: u32,
    mi_row: u32,
    plane_ptr: *const macroblockd_plane,
    coord: i32,
    is_first_block: bool,
    prev_tx_size: TX_SIZE,
    mode_step: isize,
    min_dim: *mut i32,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !((mi_col << 2) < (*plane_ptr).dst.width as u32
            && (mi_row << 2) < (*plane_ptr).dst.height as u32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi_col << MI_SIZE_LOG2 < (uint32_t)plane_ptr->dst.width && mi_row << MI_SIZE_LOG2 < (uint32_t)plane_ptr->dst.height\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                as *const core::ffi::c_char,
            655 as u32,
            (::core::mem::transmute::<
                [u8; 28],
                [core::ffi::c_char; 28],
            >(*b"set_one_param_for_line_luma\0"))
                .as_ptr(),
        );
    } else {
    };
    let is_vert: i32 = (edge_dir as i32 == VERT_EDGE as i32) as i32;
    (*params).filter_length = 0 as u8;
    let mi: *mut *mut MB_MODE_INFO = ((*cm).mi_params.mi_grid_base)
        .offset(mi_row.wrapping_mul((*cm).mi_params.mi_stride as u32) as isize)
        .offset(mi_col as isize);
    let mbmi: *const MB_MODE_INFO = *mi.offset(0);
    if cfg!(debug_assertions) as i32 != 0 && mbmi.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"mbmi\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8 as *const core::ffi::c_char,
            663 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"set_one_param_for_line_luma\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let ts: TX_SIZE = get_transform_size(
        xd,
        *mi.offset(0),
        mi_row as i32,
        mi_col as i32,
        AOM_PLANE_Y,
        0,
        0,
    ) as TX_SIZE;
    #[cfg(debug_assertions)]
    {
        let transform_masks: u32 = (if is_vert != 0 {
            tx_size_wide[ts as usize] - 1
        } else {
            tx_size_high[ts as usize] - 1
        }) as u32;
        let tu_edge: i32 = if (coord * MI_SIZE) as u32 & transform_masks != 0 {
            0
        } else {
            1
        };
        if cfg!(debug_assertions) as i32 != 0 && tu_edge == 0 {
            crate::platform::ferrisma_assert_fail(
                b"tu_edge\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                    as *const core::ffi::c_char,
                672 as u32,
                (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                    *b"set_one_param_for_line_luma\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    let mut curr_skipped: bool = 0 != 0;
    if !is_first_block || coord != 0 {
        let mi_prev: *const MB_MODE_INFO = *mi.offset(-(mode_step as isize));
        let pv_row: i32 = (if is_vert != 0 {
            mi_row
        } else {
            mi_row.wrapping_sub(1 as u32)
        }) as i32;
        let pv_col: i32 = (if is_vert != 0 {
            mi_col.wrapping_sub(1 as u32)
        } else {
            mi_col
        }) as i32;
        let pv_ts: TX_SIZE = (if is_first_block as i32 != 0 {
            get_transform_size(xd, mi_prev, pv_row, pv_col, AOM_PLANE_Y, 0, 0) as i32
        } else {
            prev_tx_size as i32
        }) as TX_SIZE;
        if is_first_block {
            *min_dim = if is_vert != 0 {
                block_size_high[(*mi_prev).bsize as usize] as i32
            } else {
                block_size_wide[(*mi_prev).bsize as usize] as i32
            };
        }
        if cfg!(debug_assertions) as i32 != 0 && mi_prev.is_null() {
            crate::platform::ferrisma_assert_fail(
                b"mi_prev\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                    as *const core::ffi::c_char,
                691 as u32,
                (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                    *b"set_one_param_for_line_luma\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let mut level: u8 =
            get_filter_level(cm, &(*cm).lf_info, edge_dir as i32, AOM_PLANE_Y, mbmi);
        if level == 0 {
            level = get_filter_level(cm, &(*cm).lf_info, edge_dir as i32, AOM_PLANE_Y, mi_prev);
        }
        let pu_edge: i32 = (mi_prev != mbmi) as i32;
        if cfg!(debug_assertions) as i32 != 0
            && !(!(pu_edge == 0
                && ((*mbmi).bsize as i32 >= BLOCK_8X16 as i32
                    && (*mbmi).bsize as i32 <= BLOCK_16X16 as i32))
                || pv_ts as i32 == ts as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES( !pu_edge && (mbmi->bsize >= BLOCK_8X16 && mbmi->bsize <= BLOCK_16X16), pv_ts == ts)\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                    as *const core::ffi::c_char,
                705 as u32,
                (::core::mem::transmute::<
                    [u8; 28],
                    [core::ffi::c_char; 28],
                >(*b"set_one_param_for_line_luma\0"))
                    .as_ptr(),
            );
        } else {
        };
        if pu_edge == 0 {
            curr_skipped = (*mbmi).skip_txfm as i32 != 0 && is_inter_block(mbmi) != 0;
        }
        if (pu_edge != 0 || !curr_skipped) && level as i32 != 0 {
            (*params).filter_length = (if is_vert != 0 {
                vert_filter_length_luma[ts as usize][pv_ts as usize]
            } else {
                horz_filter_length_luma[ts as usize][pv_ts as usize]
            }) as u8;
            let limits: *const loop_filter_thresh =
                ((*cm).lf_info.lfthr).as_ptr().offset(level as i32 as isize);
            (*params).lfthr = limits;
        }
    }
    let block_dim: i32 = if is_vert != 0 {
        block_size_high[(*mbmi).bsize as usize] as i32
    } else {
        block_size_wide[(*mbmi).bsize as usize] as i32
    };
    *min_dim = if *min_dim < block_dim {
        *min_dim
    } else {
        block_dim
    };
    *tx_size = ts;
}
#[inline(always)]
unsafe extern "C-unwind" fn set_lpf_parameters_for_line_luma(
    params_buf: *mut AV1_DEBLOCKING_PARAMETERS,
    tx_buf: *mut TX_SIZE,
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    edge_dir: EDGE_DIR,
    mut mi_col: u32,
    mut mi_row: u32,
    plane_ptr: *const macroblockd_plane,
    mi_range: u32,
    mode_step: isize,
    min_dim: *mut i32,
) {
    let is_vert: i32 = (edge_dir as i32 == VERT_EDGE as i32) as i32;
    let mut params: *mut AV1_DEBLOCKING_PARAMETERS = params_buf;
    let mut tx_size: *mut TX_SIZE = tx_buf;
    let counter_ptr: *mut u32 = if is_vert != 0 {
        &raw mut mi_col
    } else {
        &raw mut mi_row
    };
    let mut prev_tx_size: TX_SIZE = TX_INVALID as i32 as TX_SIZE;
    set_one_param_for_line_luma(
        params,
        tx_size,
        cm,
        xd,
        edge_dir,
        mi_col,
        mi_row,
        plane_ptr,
        *counter_ptr as i32,
        1 != 0,
        prev_tx_size,
        mode_step,
        min_dim,
    );
    let mut advance_units: i32 = if is_vert != 0 {
        tx_size_wide_unit[*tx_size as usize]
    } else {
        tx_size_high_unit[*tx_size as usize]
    };
    prev_tx_size = *tx_size;
    *counter_ptr = (*counter_ptr).wrapping_add(advance_units as u32);
    params = params.offset(advance_units as isize);
    tx_size = tx_size.offset(advance_units as isize);
    while *counter_ptr < mi_range {
        set_one_param_for_line_luma(
            params,
            tx_size,
            cm,
            xd,
            edge_dir,
            mi_col,
            mi_row,
            plane_ptr,
            *counter_ptr as i32,
            0 != 0,
            prev_tx_size,
            mode_step,
            min_dim,
        );
        advance_units = if is_vert != 0 {
            tx_size_wide_unit[*tx_size as usize]
        } else {
            tx_size_high_unit[*tx_size as usize]
        };
        prev_tx_size = *tx_size;
        *counter_ptr = (*counter_ptr).wrapping_add(advance_units as u32);
        params = params.offset(advance_units as isize);
        tx_size = tx_size.offset(advance_units as isize);
    }
}
#[inline(always)]
unsafe extern "C-unwind" fn set_one_param_for_line_chroma(
    params: *mut AV1_DEBLOCKING_PARAMETERS,
    tx_size: *mut TX_SIZE,
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    edge_dir: EDGE_DIR,
    mut mi_col: u32,
    mut mi_row: u32,
    coord: i32,
    is_first_block: bool,
    prev_tx_size: TX_SIZE,
    plane_ptr: *const macroblockd_plane,
    mode_step: isize,
    scale_horz: i32,
    scale_vert: i32,
    min_dim: *mut i32,
    plane: i32,
    joint_filter_chroma: i32,
) {
    let is_vert: i32 = (edge_dir as i32 == VERT_EDGE as i32) as i32;
    if cfg!(debug_assertions) as i32 != 0
        && !((mi_col << 2) < ((*plane_ptr).dst.width << scale_horz) as u32
            && (mi_row << 2) < ((*plane_ptr).dst.height << scale_vert) as u32)
    {
        crate::platform::ferrisma_assert_fail(
            b"(mi_col << MI_SIZE_LOG2) < (uint32_t)(plane_ptr->dst.width << scale_horz) && (mi_row << MI_SIZE_LOG2) < (uint32_t)(plane_ptr->dst.height << scale_vert)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                as *const core::ffi::c_char,
            782 as u32,
            (::core::mem::transmute::<
                [u8; 30],
                [core::ffi::c_char; 30],
            >(*b"set_one_param_for_line_chroma\0"))
                .as_ptr(),
        );
    } else {
    };
    (*params).filter_length = 0 as u8;
    mi_row |= scale_vert as u32;
    mi_col |= scale_horz as u32;
    let mi: *mut *mut MB_MODE_INFO = ((*cm).mi_params.mi_grid_base)
        .offset(mi_row.wrapping_mul((*cm).mi_params.mi_stride as u32) as isize)
        .offset(mi_col as isize);
    let mbmi: *const MB_MODE_INFO = *mi.offset(0);
    if cfg!(debug_assertions) as i32 != 0 && mbmi.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"mbmi\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8 as *const core::ffi::c_char,
            795 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"set_one_param_for_line_chroma\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let ts: TX_SIZE = get_transform_size(
        xd,
        *mi.offset(0),
        mi_row as i32,
        mi_col as i32,
        plane,
        scale_horz,
        scale_vert,
    ) as TX_SIZE;
    *tx_size = ts;
    #[cfg(debug_assertions)]
    {
        let transform_masks: u32 = (if is_vert != 0 {
            tx_size_wide[ts as usize] - 1
        } else {
            tx_size_high[ts as usize] - 1
        }) as u32;
        let tu_edge: i32 = if (coord * MI_SIZE) as u32 & transform_masks != 0 {
            0
        } else {
            1
        };
        if cfg!(debug_assertions) as i32 != 0 && tu_edge == 0 {
            crate::platform::ferrisma_assert_fail(
                b"tu_edge\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                    as *const core::ffi::c_char,
                805 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"set_one_param_for_line_chroma\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    let mut curr_skipped: bool = 0 != 0;
    if !is_first_block || coord != 0 {
        let mi_prev: *const MB_MODE_INFO = *mi.offset(-(mode_step as isize));
        if cfg!(debug_assertions) as i32 != 0 && mi_prev.is_null() {
            crate::platform::ferrisma_assert_fail(
                b"mi_prev\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                    as *const core::ffi::c_char,
                815 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"set_one_param_for_line_chroma\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let pv_row: i32 = (if is_vert != 0 {
            mi_row
        } else {
            mi_row.wrapping_sub((1 << scale_vert) as u32)
        }) as i32;
        let pv_col: i32 = (if is_vert != 0 {
            mi_col.wrapping_sub((1 << scale_horz) as u32)
        } else {
            mi_col
        }) as i32;
        let pv_ts: TX_SIZE = (if is_first_block as i32 != 0 {
            get_transform_size(xd, mi_prev, pv_row, pv_col, plane, scale_horz, scale_vert) as i32
        } else {
            prev_tx_size as i32
        }) as TX_SIZE;
        if is_first_block {
            *min_dim = if is_vert != 0 {
                tx_size_high[pv_ts as usize]
            } else {
                tx_size_wide[pv_ts as usize]
            };
        }
        let mut level: u8 = get_filter_level(cm, &(*cm).lf_info, edge_dir as i32, plane, mbmi);
        if level == 0 {
            level = get_filter_level(cm, &(*cm).lf_info, edge_dir as i32, plane, mi_prev);
        }
        #[cfg(debug_assertions)]
        {
            if joint_filter_chroma != 0 {
                let mut v_level: u8 =
                    get_filter_level(cm, &(*cm).lf_info, edge_dir as i32, AOM_PLANE_V, mbmi);
                if v_level == 0 {
                    v_level =
                        get_filter_level(cm, &(*cm).lf_info, edge_dir as i32, AOM_PLANE_V, mi_prev);
                }
                if cfg!(debug_assertions) as i32 != 0 && !(level as i32 == v_level as i32) {
                    crate::platform::ferrisma_assert_fail(
                        b"level == v_level\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                            as *const core::ffi::c_char,
                        838 as u32,
                        (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                            *b"set_one_param_for_line_chroma\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
        }
        let pu_edge: i32 = (mi_prev != mbmi) as i32;
        if pu_edge == 0 {
            curr_skipped = (*mbmi).skip_txfm as i32 != 0 && is_inter_block(mbmi) != 0;
        }
        if (!curr_skipped || pu_edge != 0) && level as i32 != 0 {
            (*params).filter_length = (if is_vert != 0 {
                vert_filter_length_chroma[ts as usize][pv_ts as usize]
            } else {
                horz_filter_length_chroma[ts as usize][pv_ts as usize]
            }) as u8;
            let limits: *const loop_filter_thresh = ((*cm).lf_info.lfthr).as_ptr();
            (*params).lfthr = limits.offset(level as i32 as isize);
        }
    }
    let tx_dim: i32 = if is_vert != 0 {
        tx_size_high[ts as usize]
    } else {
        tx_size_wide[ts as usize]
    };
    *min_dim = if *min_dim < tx_dim { *min_dim } else { tx_dim };
}
#[inline(always)]
unsafe extern "C-unwind" fn set_lpf_parameters_for_line_chroma(
    params_buf: *mut AV1_DEBLOCKING_PARAMETERS,
    tx_buf: *mut TX_SIZE,
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    edge_dir: EDGE_DIR,
    mut mi_col: u32,
    mut mi_row: u32,
    plane_ptr: *const macroblockd_plane,
    mi_range: u32,
    mode_step: isize,
    scale_horz: i32,
    scale_vert: i32,
    min_dim: *mut i32,
    plane: i32,
    joint_filter_chroma: i32,
) {
    let is_vert: i32 = (edge_dir as i32 == VERT_EDGE as i32) as i32;
    let mut params: *mut AV1_DEBLOCKING_PARAMETERS = params_buf;
    let mut tx_size: *mut TX_SIZE = tx_buf;
    let counter_ptr: *mut u32 = if is_vert != 0 {
        &raw mut mi_col
    } else {
        &raw mut mi_row
    };
    let scale: u32 = (if is_vert != 0 { scale_horz } else { scale_vert }) as u32;
    let mut prev_tx_size: TX_SIZE = TX_INVALID as i32 as TX_SIZE;
    set_one_param_for_line_chroma(
        params,
        tx_size,
        cm,
        xd,
        edge_dir,
        mi_col,
        mi_row,
        *counter_ptr as i32,
        1 != 0,
        prev_tx_size,
        plane_ptr,
        mode_step,
        scale_horz,
        scale_vert,
        min_dim,
        plane,
        joint_filter_chroma,
    );
    let mut advance_units: i32 = if is_vert != 0 {
        tx_size_wide_unit[*tx_size as usize]
    } else {
        tx_size_high_unit[*tx_size as usize]
    };
    prev_tx_size = *tx_size;
    *counter_ptr = (*counter_ptr).wrapping_add((advance_units << scale) as u32);
    params = params.offset(advance_units as isize);
    tx_size = tx_size.offset(advance_units as isize);
    while *counter_ptr < mi_range {
        set_one_param_for_line_chroma(
            params,
            tx_size,
            cm,
            xd,
            edge_dir,
            mi_col,
            mi_row,
            *counter_ptr as i32,
            0 != 0,
            prev_tx_size,
            plane_ptr,
            mode_step,
            scale_horz,
            scale_vert,
            min_dim,
            plane,
            joint_filter_chroma,
        );
        advance_units = if is_vert != 0 {
            tx_size_wide_unit[*tx_size as usize]
        } else {
            tx_size_high_unit[*tx_size as usize]
        };
        prev_tx_size = *tx_size;
        *counter_ptr = (*counter_ptr).wrapping_add((advance_units << scale) as u32);
        params = params.offset(advance_units as isize);
        tx_size = tx_size.offset(advance_units as isize);
    }
}
#[inline]
unsafe extern "C-unwind" fn filter_vert(
    dst: *mut u8,
    dst_stride: i32,
    params: *const AV1_DEBLOCKING_PARAMETERS,
    seq_params: *const SequenceHeader,
    use_filter_type: USE_FILTER_TYPE,
) {
    let limits: *const loop_filter_thresh = (*params).lfthr;
    let use_highbitdepth: i32 = (*seq_params).use_highbitdepth as i32;
    let bit_depth: aom_bit_depth_t = (*seq_params).bit_depth;
    if use_highbitdepth != 0 {
        let dst_shortptr: *mut u16 = ((dst as usize) << 1) as *mut u16;
        if use_filter_type as i32 == USE_QUAD as i32 {
            match (*params).filter_length as i32 {
                4 => {
                    aom_highbd_lpf_vertical_4_dual.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_vertical_4_dual.expect("non-null function pointer")(
                        dst_shortptr.offset((2 * MI_SIZE * dst_stride) as isize),
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                6 => {
                    aom_highbd_lpf_vertical_6_dual.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_vertical_6_dual.expect("non-null function pointer")(
                        dst_shortptr.offset((2 * MI_SIZE * dst_stride) as isize),
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                8 => {
                    aom_highbd_lpf_vertical_8_dual.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_vertical_8_dual.expect("non-null function pointer")(
                        dst_shortptr.offset((2 * MI_SIZE * dst_stride) as isize),
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                14 => {
                    aom_highbd_lpf_vertical_14_dual.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_vertical_14_dual.expect("non-null function pointer")(
                        dst_shortptr.offset((2 * MI_SIZE * dst_stride) as isize),
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                _ => {}
            }
        } else if use_filter_type as i32 == USE_DUAL as i32 {
            match (*params).filter_length as i32 {
                4 => {
                    aom_highbd_lpf_vertical_4_dual.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                6 => {
                    aom_highbd_lpf_vertical_6_dual.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                8 => {
                    aom_highbd_lpf_vertical_8_dual.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                14 => {
                    aom_highbd_lpf_vertical_14_dual.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                _ => {}
            }
        } else {
            if cfg!(debug_assertions) as i32 != 0 && !(use_filter_type as i32 == USE_SINGLE as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"use_filter_type == USE_SINGLE\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                        as *const core::ffi::c_char,
                    997 as u32,
                    (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(
                        *b"filter_vert\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            match (*params).filter_length as i32 {
                4 => {
                    aom_highbd_lpf_vertical_4.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                6 => {
                    aom_highbd_lpf_vertical_6.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                8 => {
                    aom_highbd_lpf_vertical_8.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                14 => {
                    aom_highbd_lpf_vertical_14.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                _ => {}
            }
        }
        return;
    }
    if use_filter_type as i32 == USE_QUAD as i32 {
        match (*params).filter_length as i32 {
            4 => {
                aom_lpf_vertical_4_quad.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            6 => {
                aom_lpf_vertical_6_quad.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            8 => {
                aom_lpf_vertical_8_quad.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            14 => {
                aom_lpf_vertical_14_quad.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            _ => {}
        }
    } else if use_filter_type as i32 == USE_DUAL as i32 {
        match (*params).filter_length as i32 {
            4 => {
                aom_lpf_vertical_4_dual.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            6 => {
                aom_lpf_vertical_6_dual.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            8 => {
                aom_lpf_vertical_8_dual.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            14 => {
                aom_lpf_vertical_14_dual.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            _ => {}
        }
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(use_filter_type as i32 == USE_SINGLE as i32) {
            crate::platform::ferrisma_assert_fail(
                b"use_filter_type == USE_SINGLE\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                    as *const core::ffi::c_char,
                1082 as u32,
                (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"filter_vert\0"))
                    .as_ptr(),
            );
        } else {
        };
        match (*params).filter_length as i32 {
            4 => {
                aom_lpf_vertical_4.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            6 => {
                aom_lpf_vertical_6.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            8 => {
                aom_lpf_vertical_8.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            14 => {
                aom_lpf_vertical_14.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            _ => {}
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn filter_vert_chroma(
    u_dst: *mut u8,
    v_dst: *mut u8,
    dst_stride: i32,
    params: *const AV1_DEBLOCKING_PARAMETERS,
    seq_params: *const SequenceHeader,
    use_filter_type: USE_FILTER_TYPE,
) {
    let u_limits: *const loop_filter_thresh = (*params).lfthr;
    let v_limits: *const loop_filter_thresh = (*params).lfthr;
    let use_highbitdepth: i32 = (*seq_params).use_highbitdepth as i32;
    let bit_depth: aom_bit_depth_t = (*seq_params).bit_depth;
    if use_highbitdepth != 0 {
        let u_dst_shortptr: *mut u16 = ((u_dst as usize) << 1) as *mut u16;
        let v_dst_shortptr: *mut u16 = ((v_dst as usize) << 1) as *mut u16;
        if use_filter_type as i32 == USE_QUAD as i32 {
            match (*params).filter_length as i32 {
                4 => {
                    aom_highbd_lpf_vertical_4_dual.expect("non-null function pointer")(
                        u_dst_shortptr,
                        dst_stride,
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_vertical_4_dual.expect("non-null function pointer")(
                        u_dst_shortptr.offset((2 * MI_SIZE * dst_stride) as isize),
                        dst_stride,
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_vertical_4_dual.expect("non-null function pointer")(
                        v_dst_shortptr,
                        dst_stride,
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_vertical_4_dual.expect("non-null function pointer")(
                        v_dst_shortptr.offset((2 * MI_SIZE * dst_stride) as isize),
                        dst_stride,
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                6 => {
                    aom_highbd_lpf_vertical_6_dual.expect("non-null function pointer")(
                        u_dst_shortptr,
                        dst_stride,
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_vertical_6_dual.expect("non-null function pointer")(
                        u_dst_shortptr.offset((2 * MI_SIZE * dst_stride) as isize),
                        dst_stride,
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_vertical_6_dual.expect("non-null function pointer")(
                        v_dst_shortptr,
                        dst_stride,
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_vertical_6_dual.expect("non-null function pointer")(
                        v_dst_shortptr.offset((2 * MI_SIZE * dst_stride) as isize),
                        dst_stride,
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                8 | 14 => {
                    if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"0\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1165 as u32,
                            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                                *b"filter_vert_chroma\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                }
                _ => {}
            }
        } else if use_filter_type as i32 == USE_DUAL as i32 {
            match (*params).filter_length as i32 {
                4 => {
                    aom_highbd_lpf_vertical_4_dual.expect("non-null function pointer")(
                        u_dst_shortptr,
                        dst_stride,
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_vertical_4_dual.expect("non-null function pointer")(
                        v_dst_shortptr,
                        dst_stride,
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                6 => {
                    aom_highbd_lpf_vertical_6_dual.expect("non-null function pointer")(
                        u_dst_shortptr,
                        dst_stride,
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_vertical_6_dual.expect("non-null function pointer")(
                        v_dst_shortptr,
                        dst_stride,
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                8 | 14 => {
                    if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"0\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1193 as u32,
                            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                                *b"filter_vert_chroma\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                }
                _ => {}
            }
        } else {
            if cfg!(debug_assertions) as i32 != 0 && !(use_filter_type as i32 == USE_SINGLE as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"use_filter_type == USE_SINGLE\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1198 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"filter_vert_chroma\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            match (*params).filter_length as i32 {
                4 => {
                    aom_highbd_lpf_vertical_4.expect("non-null function pointer")(
                        u_dst_shortptr,
                        dst_stride,
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_vertical_4.expect("non-null function pointer")(
                        v_dst_shortptr,
                        dst_stride,
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                6 => {
                    aom_highbd_lpf_vertical_6.expect("non-null function pointer")(
                        u_dst_shortptr,
                        dst_stride,
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_vertical_6.expect("non-null function pointer")(
                        v_dst_shortptr,
                        dst_stride,
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                8 | 14 => {
                    if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"0\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1218 as u32,
                            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                                *b"filter_vert_chroma\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                }
                _ => {}
            }
        }
        return;
    }
    if use_filter_type as i32 == USE_QUAD as i32 {
        match (*params).filter_length as i32 {
            4 => {
                aom_lpf_vertical_4_quad.expect("non-null function pointer")(
                    u_dst,
                    dst_stride,
                    ((*u_limits).mblim).as_ptr(),
                    ((*u_limits).lim).as_ptr(),
                    ((*u_limits).hev_thr).as_ptr(),
                );
                aom_lpf_vertical_4_quad.expect("non-null function pointer")(
                    v_dst,
                    dst_stride,
                    ((*v_limits).mblim).as_ptr(),
                    ((*v_limits).lim).as_ptr(),
                    ((*v_limits).hev_thr).as_ptr(),
                );
            }
            6 => {
                aom_lpf_vertical_6_quad.expect("non-null function pointer")(
                    u_dst,
                    dst_stride,
                    ((*u_limits).mblim).as_ptr(),
                    ((*u_limits).lim).as_ptr(),
                    ((*u_limits).hev_thr).as_ptr(),
                );
                aom_lpf_vertical_6_quad.expect("non-null function pointer")(
                    v_dst,
                    dst_stride,
                    ((*v_limits).mblim).as_ptr(),
                    ((*v_limits).lim).as_ptr(),
                    ((*v_limits).hev_thr).as_ptr(),
                );
            }
            8 | 14 => {
                if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1246 as u32,
                        (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                            *b"filter_vert_chroma\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
            _ => {}
        }
    } else if use_filter_type as i32 == USE_DUAL as i32 {
        match (*params).filter_length as i32 {
            4 => {
                aom_lpf_vertical_4_dual.expect("non-null function pointer")(
                    u_dst,
                    dst_stride,
                    ((*u_limits).mblim).as_ptr(),
                    ((*u_limits).lim).as_ptr(),
                    ((*u_limits).hev_thr).as_ptr(),
                    ((*u_limits).mblim).as_ptr(),
                    ((*u_limits).lim).as_ptr(),
                    ((*u_limits).hev_thr).as_ptr(),
                );
                aom_lpf_vertical_4_dual.expect("non-null function pointer")(
                    v_dst,
                    dst_stride,
                    ((*v_limits).mblim).as_ptr(),
                    ((*v_limits).lim).as_ptr(),
                    ((*v_limits).hev_thr).as_ptr(),
                    ((*v_limits).mblim).as_ptr(),
                    ((*v_limits).lim).as_ptr(),
                    ((*v_limits).hev_thr).as_ptr(),
                );
            }
            6 => {
                aom_lpf_vertical_6_dual.expect("non-null function pointer")(
                    u_dst,
                    dst_stride,
                    ((*u_limits).mblim).as_ptr(),
                    ((*u_limits).lim).as_ptr(),
                    ((*u_limits).hev_thr).as_ptr(),
                    ((*u_limits).mblim).as_ptr(),
                    ((*u_limits).lim).as_ptr(),
                    ((*u_limits).hev_thr).as_ptr(),
                );
                aom_lpf_vertical_6_dual.expect("non-null function pointer")(
                    v_dst,
                    dst_stride,
                    ((*v_limits).mblim).as_ptr(),
                    ((*v_limits).lim).as_ptr(),
                    ((*v_limits).hev_thr).as_ptr(),
                    ((*v_limits).mblim).as_ptr(),
                    ((*v_limits).lim).as_ptr(),
                    ((*v_limits).hev_thr).as_ptr(),
                );
            }
            8 | 14 => {
                if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1274 as u32,
                        (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                            *b"filter_vert_chroma\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
            _ => {}
        }
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(use_filter_type as i32 == USE_SINGLE as i32) {
            crate::platform::ferrisma_assert_fail(
                b"use_filter_type == USE_SINGLE\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                    as *const core::ffi::c_char,
                1279 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"filter_vert_chroma\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        match (*params).filter_length as i32 {
            4 => {
                aom_lpf_vertical_4.expect("non-null function pointer")(
                    u_dst,
                    dst_stride,
                    ((*u_limits).mblim).as_ptr(),
                    ((*u_limits).lim).as_ptr(),
                    ((*u_limits).hev_thr).as_ptr(),
                );
                aom_lpf_vertical_4.expect("non-null function pointer")(
                    v_dst,
                    dst_stride,
                    ((*v_limits).mblim).as_ptr(),
                    ((*v_limits).lim).as_ptr(),
                    ((*u_limits).hev_thr).as_ptr(),
                );
            }
            6 => {
                aom_lpf_vertical_6.expect("non-null function pointer")(
                    u_dst,
                    dst_stride,
                    ((*u_limits).mblim).as_ptr(),
                    ((*u_limits).lim).as_ptr(),
                    ((*u_limits).hev_thr).as_ptr(),
                );
                aom_lpf_vertical_6.expect("non-null function pointer")(
                    v_dst,
                    dst_stride,
                    ((*v_limits).mblim).as_ptr(),
                    ((*v_limits).lim).as_ptr(),
                    ((*v_limits).hev_thr).as_ptr(),
                );
            }
            8 | 14 => {
                if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1295 as u32,
                        (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                            *b"filter_vert_chroma\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
            _ => {}
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_filter_block_plane_vert"
)]
pub unsafe extern "C-unwind" fn av1_filter_block_plane_vert(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    plane: i32,
    plane_ptr: *const MACROBLOCKD_PLANE,
    mi_row: u32,
    mi_col: u32,
) {
    let scale_horz: u32 = (*plane_ptr).subsampling_x as u32;
    let scale_vert: u32 = (*plane_ptr).subsampling_y as u32;
    let dst_ptr: *mut u8 = (*plane_ptr).dst.buf;
    let dst_stride: i32 = (*plane_ptr).dst.stride;
    let plane_mi_rows: i32 = (*cm).mi_params.mi_rows + (1 << scale_vert >> 1) >> scale_vert;
    let plane_mi_cols: i32 = (*cm).mi_params.mi_cols + (1 << scale_horz >> 1) >> scale_horz;
    let y_range: i32 = if ((plane_mi_rows as u32).wrapping_sub(mi_row >> scale_vert) as i32)
        < 1 << 7 - 2 >> scale_vert
    {
        (plane_mi_rows as u32).wrapping_sub(mi_row >> scale_vert) as i32
    } else {
        1 << 7 - 2 >> scale_vert
    };
    let x_range: i32 = if ((plane_mi_cols as u32).wrapping_sub(mi_col >> scale_horz) as i32)
        < 1 << 7 - 2 >> scale_horz
    {
        (plane_mi_cols as u32).wrapping_sub(mi_col >> scale_horz) as i32
    } else {
        1 << 7 - 2 >> scale_horz
    };
    let mut y: i32 = 0;
    while y < y_range {
        let mut p: *mut u8 = dst_ptr.offset((y * MI_SIZE * dst_stride) as isize);
        let mut x: i32 = 0;
        while x < x_range {
            let curr_x: u32 = (mi_col.wrapping_mul(MI_SIZE as u32) >> scale_horz)
                .wrapping_add((x * MI_SIZE) as u32);
            let curr_y: u32 = (mi_row.wrapping_mul(MI_SIZE as u32) >> scale_vert)
                .wrapping_add((y * MI_SIZE) as u32);
            let mut advance_units: u32 = 0;
            let mut tx_size: TX_SIZE = 0;
            let mut params: AV1_DEBLOCKING_PARAMETERS = AV1_DEBLOCKING_PARAMETERS {
                filter_length: 0,
                lfthr: 0 as *const loop_filter_thresh,
            };
            memset(
                &raw mut params as *mut AV1_DEBLOCKING_PARAMETERS as *mut core::ffi::c_void,
                0,
                ::core::mem::size_of::<AV1_DEBLOCKING_PARAMETERS>() as usize,
            );
            tx_size = set_lpf_parameters(
                &raw mut params,
                (1 as isize) << scale_horz,
                cm,
                xd,
                VERT_EDGE as i32 as EDGE_DIR,
                curr_x,
                curr_y,
                plane,
                plane_ptr as *const macroblockd_plane,
            );
            if tx_size as i32 == TX_INVALID as i32 {
                params.filter_length = 0 as u8;
                tx_size = TX_4X4 as i32 as TX_SIZE;
            }
            filter_vert(
                p,
                dst_stride,
                &raw mut params,
                (*cm).seq_params,
                USE_SINGLE as i32 as USE_FILTER_TYPE,
            );
            advance_units = tx_size_wide_unit[tx_size as usize] as u32;
            x = (x as u32).wrapping_add(advance_units) as i32 as i32;
            p = p.offset(advance_units.wrapping_mul(MI_SIZE as u32) as isize);
        }
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_filter_block_plane_vert_opt"
)]
pub unsafe extern "C-unwind" fn av1_filter_block_plane_vert_opt(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    plane_ptr: *const MACROBLOCKD_PLANE,
    mi_row: u32,
    mi_col: u32,
    params_buf: *mut AV1_DEBLOCKING_PARAMETERS,
    tx_buf: *mut TX_SIZE,
    num_mis_in_lpf_unit_height_log2: i32,
) {
    let dst_ptr: *mut u8 = (*plane_ptr).dst.buf;
    let dst_stride: i32 = (*plane_ptr).dst.stride;
    let plane_mi_cols: i32 = (*plane_ptr).dst.width + (1 << 2) - 1 >> 2;
    let plane_mi_rows: i32 = (*plane_ptr).dst.height + (1 << 2) - 1 >> 2;
    let y_range: i32 = if ((plane_mi_rows as u32).wrapping_sub(mi_row) as i32)
        < 1 << num_mis_in_lpf_unit_height_log2
    {
        (plane_mi_rows as u32).wrapping_sub(mi_row) as i32
    } else {
        1 << num_mis_in_lpf_unit_height_log2
    };
    let x_range: i32 = if ((plane_mi_cols as u32).wrapping_sub(mi_col) as i32) < 1 << 7 - 2 {
        (plane_mi_cols as u32).wrapping_sub(mi_col) as i32
    } else {
        1 << 7 - 2
    };
    let mode_step: isize = 1 as isize;
    let mut y: i32 = 0;
    while y < y_range {
        let curr_y: u32 = mi_row.wrapping_add(y as u32);
        let x_start: u32 = mi_col;
        let x_end: u32 = mi_col.wrapping_add(x_range as u32);
        let mut min_block_height: i32 = block_size_high[BLOCK_128X128 as i32 as usize] as i32;
        set_lpf_parameters_for_line_luma(
            params_buf,
            tx_buf,
            cm,
            xd,
            VERT_EDGE as i32 as EDGE_DIR,
            x_start,
            curr_y,
            plane_ptr as *const macroblockd_plane,
            x_end,
            mode_step,
            &raw mut min_block_height,
        );
        let mut params: *mut AV1_DEBLOCKING_PARAMETERS = params_buf;
        let mut tx_size: *mut TX_SIZE = tx_buf;
        let mut use_filter_type: USE_FILTER_TYPE = USE_SINGLE as i32 as USE_FILTER_TYPE;
        let mut p: *mut u8 = dst_ptr.offset((y * MI_SIZE * dst_stride) as isize);
        if y & 3 == 0 && (y + 3) < y_range && min_block_height >= 16 {
            use_filter_type = USE_QUAD as i32 as USE_FILTER_TYPE;
            y += 3;
        } else if (y + 1) < y_range && min_block_height >= 8 {
            use_filter_type = USE_DUAL as i32 as USE_FILTER_TYPE;
            y += 1;
        }
        let mut x: i32 = 0;
        while x < x_range {
            if *tx_size as i32 == TX_INVALID as i32 {
                (*params).filter_length = 0 as u8;
                *tx_size = TX_4X4 as i32 as TX_SIZE;
            }
            filter_vert(p, dst_stride, params, (*cm).seq_params, use_filter_type);
            let advance_units: u32 = tx_size_wide_unit[*tx_size as usize] as u32;
            x = (x as u32).wrapping_add(advance_units) as i32 as i32;
            p = p.offset(advance_units.wrapping_mul(MI_SIZE as u32) as isize);
            params = params.offset(advance_units as isize);
            tx_size = tx_size.offset(advance_units as isize);
        }
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_filter_block_plane_vert_opt_chroma"
)]
pub unsafe extern "C-unwind" fn av1_filter_block_plane_vert_opt_chroma(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    plane_ptr: *const MACROBLOCKD_PLANE,
    mi_row: u32,
    mi_col: u32,
    params_buf: *mut AV1_DEBLOCKING_PARAMETERS,
    tx_buf: *mut TX_SIZE,
    plane: i32,
    joint_filter_chroma: bool,
    num_mis_in_lpf_unit_height_log2: i32,
) {
    let scale_horz: u32 = (*plane_ptr).subsampling_x as u32;
    let scale_vert: u32 = (*plane_ptr).subsampling_y as u32;
    let dst_stride: i32 = (*plane_ptr).dst.stride;
    let mi_cols: i32 = ((*plane_ptr).dst.width << scale_horz) + MI_SIZE - 1 >> MI_SIZE_LOG2;
    let mi_rows: i32 = ((*plane_ptr).dst.height << scale_vert) + MI_SIZE - 1 >> MI_SIZE_LOG2;
    let plane_mi_rows: i32 = mi_rows + (1 << scale_vert >> 1) >> scale_vert;
    let plane_mi_cols: i32 = mi_cols + (1 << scale_horz >> 1) >> scale_horz;
    let y_range: i32 = if ((plane_mi_rows as u32).wrapping_sub(mi_row >> scale_vert) as i32)
        < 1 << num_mis_in_lpf_unit_height_log2 >> scale_vert
    {
        (plane_mi_rows as u32).wrapping_sub(mi_row >> scale_vert) as i32
    } else {
        1 << num_mis_in_lpf_unit_height_log2 >> scale_vert
    };
    let x_range: i32 = if ((plane_mi_cols as u32).wrapping_sub(mi_col >> scale_horz) as i32)
        < 1 << 7 - 2 >> scale_horz
    {
        (plane_mi_cols as u32).wrapping_sub(mi_col >> scale_horz) as i32
    } else {
        1 << 7 - 2 >> scale_horz
    };
    let mode_step: isize = (1 as isize) << scale_horz;
    let mut y: i32 = 0;
    while y < y_range {
        let curr_y: u32 = mi_row.wrapping_add((y << scale_vert) as u32);
        let x_start: u32 = mi_col.wrapping_add((0 << scale_horz) as u32);
        let x_end: u32 = mi_col.wrapping_add((x_range << scale_horz) as u32);
        let mut min_height: i32 = tx_size_high[TX_64X64 as i32 as usize];
        set_lpf_parameters_for_line_chroma(
            params_buf,
            tx_buf,
            cm,
            xd,
            VERT_EDGE as i32 as EDGE_DIR,
            x_start,
            curr_y,
            plane_ptr as *const macroblockd_plane,
            x_end,
            mode_step,
            scale_horz as i32,
            scale_vert as i32,
            &raw mut min_height,
            plane,
            joint_filter_chroma as i32,
        );
        let mut params: *mut AV1_DEBLOCKING_PARAMETERS = params_buf;
        let mut tx_size: *mut TX_SIZE = tx_buf;
        let mut use_filter_type: i32 = USE_SINGLE as i32;
        let mut y_inc: i32 = 0;
        if y & 3 == 0 && (y + 3) < y_range && min_height >= 16 {
            use_filter_type = USE_QUAD as i32;
            y_inc = 3;
        } else if y % 2 == 0 && (y + 1) < y_range && min_height >= 8 {
            use_filter_type = USE_DUAL as i32;
            y_inc = 1;
        }
        let mut x: i32 = 0;
        while x < x_range {
            if *tx_size as i32 == TX_INVALID as i32 {
                (*params).filter_length = 0 as u8;
                *tx_size = TX_4X4 as i32 as TX_SIZE;
            }
            let offset: i32 = y * MI_SIZE * dst_stride + x * MI_SIZE;
            if joint_filter_chroma {
                let u_dst: *mut u8 = ((*plane_ptr.offset(0)).dst.buf).offset(offset as isize);
                let v_dst: *mut u8 = ((*plane_ptr.offset(1)).dst.buf).offset(offset as isize);
                filter_vert_chroma(
                    u_dst,
                    v_dst,
                    dst_stride,
                    params,
                    (*cm).seq_params,
                    use_filter_type as USE_FILTER_TYPE,
                );
            } else {
                let dst_ptr: *mut u8 = ((*plane_ptr).dst.buf).offset(offset as isize);
                filter_vert(
                    dst_ptr,
                    dst_stride,
                    params,
                    (*cm).seq_params,
                    use_filter_type as USE_FILTER_TYPE,
                );
            }
            let advance_units: u32 = tx_size_wide_unit[*tx_size as usize] as u32;
            x = (x as u32).wrapping_add(advance_units) as i32 as i32;
            params = params.offset(advance_units as isize);
            tx_size = tx_size.offset(advance_units as isize);
        }
        y += y_inc;
        y += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn filter_horz(
    dst: *mut u8,
    dst_stride: i32,
    params: *const AV1_DEBLOCKING_PARAMETERS,
    seq_params: *const SequenceHeader,
    use_filter_type: USE_FILTER_TYPE,
) {
    let limits: *const loop_filter_thresh = (*params).lfthr;
    let use_highbitdepth: i32 = (*seq_params).use_highbitdepth as i32;
    let bit_depth: aom_bit_depth_t = (*seq_params).bit_depth;
    if use_highbitdepth != 0 {
        let dst_shortptr: *mut u16 = ((dst as usize) << 1) as *mut u16;
        if use_filter_type as i32 == USE_QUAD as i32 {
            match (*params).filter_length as i32 {
                4 => {
                    aom_highbd_lpf_horizontal_4_dual.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_horizontal_4_dual.expect("non-null function pointer")(
                        dst_shortptr.offset((2 * MI_SIZE) as isize),
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                6 => {
                    aom_highbd_lpf_horizontal_6_dual.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_horizontal_6_dual.expect("non-null function pointer")(
                        dst_shortptr.offset((2 * MI_SIZE) as isize),
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                8 => {
                    aom_highbd_lpf_horizontal_8_dual.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_horizontal_8_dual.expect("non-null function pointer")(
                        dst_shortptr.offset((2 * MI_SIZE) as isize),
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                14 => {
                    aom_highbd_lpf_horizontal_14_dual.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_horizontal_14_dual.expect("non-null function pointer")(
                        dst_shortptr.offset((2 * MI_SIZE) as isize),
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                _ => {}
            }
        } else if use_filter_type as i32 == USE_DUAL as i32 {
            match (*params).filter_length as i32 {
                4 => {
                    aom_highbd_lpf_horizontal_4_dual.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                6 => {
                    aom_highbd_lpf_horizontal_6_dual.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                8 => {
                    aom_highbd_lpf_horizontal_8_dual.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                14 => {
                    aom_highbd_lpf_horizontal_14_dual.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                _ => {}
            }
        } else {
            if cfg!(debug_assertions) as i32 != 0 && !(use_filter_type as i32 == USE_SINGLE as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"use_filter_type == USE_SINGLE\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1599 as u32,
                    (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(
                        *b"filter_horz\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            match (*params).filter_length as i32 {
                4 => {
                    aom_highbd_lpf_horizontal_4.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                6 => {
                    aom_highbd_lpf_horizontal_6.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                8 => {
                    aom_highbd_lpf_horizontal_8.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                14 => {
                    aom_highbd_lpf_horizontal_14.expect("non-null function pointer")(
                        dst_shortptr,
                        dst_stride,
                        ((*limits).mblim).as_ptr(),
                        ((*limits).lim).as_ptr(),
                        ((*limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                _ => {}
            }
        }
        return;
    }
    if use_filter_type as i32 == USE_QUAD as i32 {
        match (*params).filter_length as i32 {
            4 => {
                aom_lpf_horizontal_4_quad.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            6 => {
                aom_lpf_horizontal_6_quad.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            8 => {
                aom_lpf_horizontal_8_quad.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            14 => {
                aom_lpf_horizontal_14_quad.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            _ => {}
        }
    } else if use_filter_type as i32 == USE_DUAL as i32 {
        match (*params).filter_length as i32 {
            4 => {
                aom_lpf_horizontal_4_dual.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            6 => {
                aom_lpf_horizontal_6_dual.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            8 => {
                aom_lpf_horizontal_8_dual.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            14 => {
                aom_lpf_horizontal_14_dual.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            _ => {}
        }
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(use_filter_type as i32 == USE_SINGLE as i32) {
            crate::platform::ferrisma_assert_fail(
                b"use_filter_type == USE_SINGLE\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                    as *const core::ffi::c_char,
                1684 as u32,
                (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"filter_horz\0"))
                    .as_ptr(),
            );
        } else {
        };
        match (*params).filter_length as i32 {
            4 => {
                aom_lpf_horizontal_4.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            6 => {
                aom_lpf_horizontal_6.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            8 => {
                aom_lpf_horizontal_8.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            14 => {
                aom_lpf_horizontal_14.expect("non-null function pointer")(
                    dst,
                    dst_stride,
                    ((*limits).mblim).as_ptr(),
                    ((*limits).lim).as_ptr(),
                    ((*limits).hev_thr).as_ptr(),
                );
            }
            _ => {}
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn filter_horz_chroma(
    u_dst: *mut u8,
    v_dst: *mut u8,
    dst_stride: i32,
    params: *const AV1_DEBLOCKING_PARAMETERS,
    seq_params: *const SequenceHeader,
    use_filter_type: USE_FILTER_TYPE,
) {
    let u_limits: *const loop_filter_thresh = (*params).lfthr;
    let v_limits: *const loop_filter_thresh = (*params).lfthr;
    let use_highbitdepth: i32 = (*seq_params).use_highbitdepth as i32;
    let bit_depth: aom_bit_depth_t = (*seq_params).bit_depth;
    if use_highbitdepth != 0 {
        let u_dst_shortptr: *mut u16 = ((u_dst as usize) << 1) as *mut u16;
        let v_dst_shortptr: *mut u16 = ((v_dst as usize) << 1) as *mut u16;
        if use_filter_type as i32 == USE_QUAD as i32 {
            match (*params).filter_length as i32 {
                4 => {
                    aom_highbd_lpf_horizontal_4_dual.expect("non-null function pointer")(
                        u_dst_shortptr,
                        dst_stride,
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_horizontal_4_dual.expect("non-null function pointer")(
                        u_dst_shortptr.offset((2 * MI_SIZE) as isize),
                        dst_stride,
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_horizontal_4_dual.expect("non-null function pointer")(
                        v_dst_shortptr,
                        dst_stride,
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_horizontal_4_dual.expect("non-null function pointer")(
                        v_dst_shortptr.offset((2 * MI_SIZE) as isize),
                        dst_stride,
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                6 => {
                    aom_highbd_lpf_horizontal_6_dual.expect("non-null function pointer")(
                        u_dst_shortptr,
                        dst_stride,
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_horizontal_6_dual.expect("non-null function pointer")(
                        u_dst_shortptr.offset((2 * MI_SIZE) as isize),
                        dst_stride,
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_horizontal_6_dual.expect("non-null function pointer")(
                        v_dst_shortptr,
                        dst_stride,
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_horizontal_6_dual.expect("non-null function pointer")(
                        v_dst_shortptr.offset((2 * MI_SIZE) as isize),
                        dst_stride,
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                8 | 14 => {
                    if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"0\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1767 as u32,
                            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                                *b"filter_horz_chroma\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                }
                _ => {}
            }
        } else if use_filter_type as i32 == USE_DUAL as i32 {
            match (*params).filter_length as i32 {
                4 => {
                    aom_highbd_lpf_horizontal_4_dual.expect("non-null function pointer")(
                        u_dst_shortptr,
                        dst_stride,
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_horizontal_4_dual.expect("non-null function pointer")(
                        v_dst_shortptr,
                        dst_stride,
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                6 => {
                    aom_highbd_lpf_horizontal_6_dual.expect("non-null function pointer")(
                        u_dst_shortptr,
                        dst_stride,
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_horizontal_6_dual.expect("non-null function pointer")(
                        v_dst_shortptr,
                        dst_stride,
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                8 | 14 => {
                    if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"0\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1795 as u32,
                            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                                *b"filter_horz_chroma\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                }
                _ => {}
            }
        } else {
            if cfg!(debug_assertions) as i32 != 0 && !(use_filter_type as i32 == USE_SINGLE as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"use_filter_type == USE_SINGLE\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1800 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"filter_horz_chroma\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            match (*params).filter_length as i32 {
                4 => {
                    aom_highbd_lpf_horizontal_4.expect("non-null function pointer")(
                        u_dst_shortptr,
                        dst_stride,
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_horizontal_4.expect("non-null function pointer")(
                        v_dst_shortptr,
                        dst_stride,
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                6 => {
                    aom_highbd_lpf_horizontal_6.expect("non-null function pointer")(
                        u_dst_shortptr,
                        dst_stride,
                        ((*u_limits).mblim).as_ptr(),
                        ((*u_limits).lim).as_ptr(),
                        ((*u_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                    aom_highbd_lpf_horizontal_6.expect("non-null function pointer")(
                        v_dst_shortptr,
                        dst_stride,
                        ((*v_limits).mblim).as_ptr(),
                        ((*v_limits).lim).as_ptr(),
                        ((*v_limits).hev_thr).as_ptr(),
                        bit_depth as i32,
                    );
                }
                8 | 14 => {
                    if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"0\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1820 as u32,
                            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                                *b"filter_horz_chroma\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                }
                _ => {}
            }
        }
        return;
    }
    if use_filter_type as i32 == USE_QUAD as i32 {
        match (*params).filter_length as i32 {
            4 => {
                aom_lpf_horizontal_4_quad.expect("non-null function pointer")(
                    u_dst,
                    dst_stride,
                    ((*u_limits).mblim).as_ptr(),
                    ((*u_limits).lim).as_ptr(),
                    ((*u_limits).hev_thr).as_ptr(),
                );
                aom_lpf_horizontal_4_quad.expect("non-null function pointer")(
                    v_dst,
                    dst_stride,
                    ((*v_limits).mblim).as_ptr(),
                    ((*v_limits).lim).as_ptr(),
                    ((*v_limits).hev_thr).as_ptr(),
                );
            }
            6 => {
                aom_lpf_horizontal_6_quad.expect("non-null function pointer")(
                    u_dst,
                    dst_stride,
                    ((*u_limits).mblim).as_ptr(),
                    ((*u_limits).lim).as_ptr(),
                    ((*u_limits).hev_thr).as_ptr(),
                );
                aom_lpf_horizontal_6_quad.expect("non-null function pointer")(
                    v_dst,
                    dst_stride,
                    ((*v_limits).mblim).as_ptr(),
                    ((*v_limits).lim).as_ptr(),
                    ((*v_limits).hev_thr).as_ptr(),
                );
            }
            8 | 14 => {
                if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1848 as u32,
                        (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                            *b"filter_horz_chroma\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
            _ => {}
        }
    } else if use_filter_type as i32 == USE_DUAL as i32 {
        match (*params).filter_length as i32 {
            4 => {
                aom_lpf_horizontal_4_dual.expect("non-null function pointer")(
                    u_dst,
                    dst_stride,
                    ((*u_limits).mblim).as_ptr(),
                    ((*u_limits).lim).as_ptr(),
                    ((*u_limits).hev_thr).as_ptr(),
                    ((*u_limits).mblim).as_ptr(),
                    ((*u_limits).lim).as_ptr(),
                    ((*u_limits).hev_thr).as_ptr(),
                );
                aom_lpf_horizontal_4_dual.expect("non-null function pointer")(
                    v_dst,
                    dst_stride,
                    ((*v_limits).mblim).as_ptr(),
                    ((*v_limits).lim).as_ptr(),
                    ((*v_limits).hev_thr).as_ptr(),
                    ((*v_limits).mblim).as_ptr(),
                    ((*v_limits).lim).as_ptr(),
                    ((*v_limits).hev_thr).as_ptr(),
                );
            }
            6 => {
                aom_lpf_horizontal_6_dual.expect("non-null function pointer")(
                    u_dst,
                    dst_stride,
                    ((*u_limits).mblim).as_ptr(),
                    ((*u_limits).lim).as_ptr(),
                    ((*u_limits).hev_thr).as_ptr(),
                    ((*u_limits).mblim).as_ptr(),
                    ((*u_limits).lim).as_ptr(),
                    ((*u_limits).hev_thr).as_ptr(),
                );
                aom_lpf_horizontal_6_dual.expect("non-null function pointer")(
                    v_dst,
                    dst_stride,
                    ((*v_limits).mblim).as_ptr(),
                    ((*v_limits).lim).as_ptr(),
                    ((*v_limits).hev_thr).as_ptr(),
                    ((*v_limits).mblim).as_ptr(),
                    ((*v_limits).lim).as_ptr(),
                    ((*v_limits).hev_thr).as_ptr(),
                );
            }
            8 | 14 => {
                if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1876 as u32,
                        (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                            *b"filter_horz_chroma\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
            _ => {}
        }
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(use_filter_type as i32 == USE_SINGLE as i32) {
            crate::platform::ferrisma_assert_fail(
                b"use_filter_type == USE_SINGLE\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                    as *const core::ffi::c_char,
                1881 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"filter_horz_chroma\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        match (*params).filter_length as i32 {
            4 => {
                aom_lpf_horizontal_4.expect("non-null function pointer")(
                    u_dst,
                    dst_stride,
                    ((*u_limits).mblim).as_ptr(),
                    ((*u_limits).lim).as_ptr(),
                    ((*u_limits).hev_thr).as_ptr(),
                );
                aom_lpf_horizontal_4.expect("non-null function pointer")(
                    v_dst,
                    dst_stride,
                    ((*v_limits).mblim).as_ptr(),
                    ((*v_limits).lim).as_ptr(),
                    ((*u_limits).hev_thr).as_ptr(),
                );
            }
            6 => {
                aom_lpf_horizontal_6.expect("non-null function pointer")(
                    u_dst,
                    dst_stride,
                    ((*u_limits).mblim).as_ptr(),
                    ((*u_limits).lim).as_ptr(),
                    ((*u_limits).hev_thr).as_ptr(),
                );
                aom_lpf_horizontal_6.expect("non-null function pointer")(
                    v_dst,
                    dst_stride,
                    ((*v_limits).mblim).as_ptr(),
                    ((*v_limits).lim).as_ptr(),
                    ((*v_limits).hev_thr).as_ptr(),
                );
            }
            8 | 14 => {
                if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/av1_loopfilter.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1897 as u32,
                        (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                            *b"filter_horz_chroma\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
            _ => {}
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_filter_block_plane_horz"
)]
pub unsafe extern "C-unwind" fn av1_filter_block_plane_horz(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    plane: i32,
    plane_ptr: *const MACROBLOCKD_PLANE,
    mi_row: u32,
    mi_col: u32,
) {
    let scale_horz: u32 = (*plane_ptr).subsampling_x as u32;
    let scale_vert: u32 = (*plane_ptr).subsampling_y as u32;
    let dst_ptr: *mut u8 = (*plane_ptr).dst.buf;
    let dst_stride: i32 = (*plane_ptr).dst.stride;
    let plane_mi_rows: i32 = (*cm).mi_params.mi_rows + (1 << scale_vert >> 1) >> scale_vert;
    let plane_mi_cols: i32 = (*cm).mi_params.mi_cols + (1 << scale_horz >> 1) >> scale_horz;
    let y_range: i32 = if ((plane_mi_rows as u32).wrapping_sub(mi_row >> scale_vert) as i32)
        < 1 << 7 - 2 >> scale_vert
    {
        (plane_mi_rows as u32).wrapping_sub(mi_row >> scale_vert) as i32
    } else {
        1 << 7 - 2 >> scale_vert
    };
    let x_range: i32 = if ((plane_mi_cols as u32).wrapping_sub(mi_col >> scale_horz) as i32)
        < 1 << 7 - 2 >> scale_horz
    {
        (plane_mi_cols as u32).wrapping_sub(mi_col >> scale_horz) as i32
    } else {
        1 << 7 - 2 >> scale_horz
    };
    let mut x: i32 = 0;
    while x < x_range {
        let mut p: *mut u8 = dst_ptr.offset((x * MI_SIZE) as isize);
        let mut y: i32 = 0;
        while y < y_range {
            let curr_x: u32 = (mi_col.wrapping_mul(MI_SIZE as u32) >> scale_horz)
                .wrapping_add((x * MI_SIZE) as u32);
            let curr_y: u32 = (mi_row.wrapping_mul(MI_SIZE as u32) >> scale_vert)
                .wrapping_add((y * MI_SIZE) as u32);
            let mut advance_units: u32 = 0;
            let mut tx_size: TX_SIZE = 0;
            let mut params: AV1_DEBLOCKING_PARAMETERS = AV1_DEBLOCKING_PARAMETERS {
                filter_length: 0,
                lfthr: 0 as *const loop_filter_thresh,
            };
            memset(
                &raw mut params as *mut AV1_DEBLOCKING_PARAMETERS as *mut core::ffi::c_void,
                0,
                ::core::mem::size_of::<AV1_DEBLOCKING_PARAMETERS>() as usize,
            );
            tx_size = set_lpf_parameters(
                &raw mut params,
                ((*cm).mi_params.mi_stride << scale_vert) as isize,
                cm,
                xd,
                HORZ_EDGE as i32 as EDGE_DIR,
                curr_x,
                curr_y,
                plane,
                plane_ptr as *const macroblockd_plane,
            );
            if tx_size as i32 == TX_INVALID as i32 {
                params.filter_length = 0 as u8;
                tx_size = TX_4X4 as i32 as TX_SIZE;
            }
            filter_horz(
                p,
                dst_stride,
                &raw mut params,
                (*cm).seq_params,
                USE_SINGLE as i32 as USE_FILTER_TYPE,
            );
            advance_units = tx_size_high_unit[tx_size as usize] as u32;
            y = (y as u32).wrapping_add(advance_units) as i32 as i32;
            p = p.offset(
                advance_units
                    .wrapping_mul(dst_stride as u32)
                    .wrapping_mul(MI_SIZE as u32) as isize,
            );
        }
        x += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_filter_block_plane_horz_opt"
)]
pub unsafe extern "C-unwind" fn av1_filter_block_plane_horz_opt(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    plane_ptr: *const MACROBLOCKD_PLANE,
    mi_row: u32,
    mi_col: u32,
    params_buf: *mut AV1_DEBLOCKING_PARAMETERS,
    tx_buf: *mut TX_SIZE,
    num_mis_in_lpf_unit_height_log2: i32,
) {
    let dst_ptr: *mut u8 = (*plane_ptr).dst.buf;
    let dst_stride: i32 = (*plane_ptr).dst.stride;
    let plane_mi_cols: i32 = (*plane_ptr).dst.width + (1 << 2) - 1 >> 2;
    let plane_mi_rows: i32 = (*plane_ptr).dst.height + (1 << 2) - 1 >> 2;
    let y_range: i32 = if ((plane_mi_rows as u32).wrapping_sub(mi_row) as i32)
        < 1 << num_mis_in_lpf_unit_height_log2
    {
        (plane_mi_rows as u32).wrapping_sub(mi_row) as i32
    } else {
        1 << num_mis_in_lpf_unit_height_log2
    };
    let x_range: i32 = if ((plane_mi_cols as u32).wrapping_sub(mi_col) as i32) < 1 << 7 - 2 {
        (plane_mi_cols as u32).wrapping_sub(mi_col) as i32
    } else {
        1 << 7 - 2
    };
    let mode_step: isize = (*cm).mi_params.mi_stride as isize;
    let mut x: i32 = 0;
    while x < x_range {
        let curr_x: u32 = mi_col.wrapping_add(x as u32);
        let y_start: u32 = mi_row;
        let y_end: u32 = mi_row.wrapping_add(y_range as u32);
        let mut min_block_width: i32 = block_size_high[BLOCK_128X128 as i32 as usize] as i32;
        set_lpf_parameters_for_line_luma(
            params_buf,
            tx_buf,
            cm,
            xd,
            HORZ_EDGE as i32 as EDGE_DIR,
            curr_x,
            y_start,
            plane_ptr as *const macroblockd_plane,
            y_end,
            mode_step,
            &raw mut min_block_width,
        );
        let mut params: *mut AV1_DEBLOCKING_PARAMETERS = params_buf;
        let mut tx_size: *mut TX_SIZE = tx_buf;
        let mut filter_type: USE_FILTER_TYPE = USE_SINGLE as i32 as USE_FILTER_TYPE;
        let mut p: *mut u8 = dst_ptr.offset((x * MI_SIZE) as isize);
        if x & 3 == 0 && (x + 3) < x_range && min_block_width >= 16 {
            filter_type = USE_QUAD as i32 as USE_FILTER_TYPE;
            x += 3;
        } else if (x + 1) < x_range && min_block_width >= 8 {
            filter_type = USE_DUAL as i32 as USE_FILTER_TYPE;
            x += 1;
        }
        let mut y: i32 = 0;
        while y < y_range {
            if *tx_size as i32 == TX_INVALID as i32 {
                (*params).filter_length = 0 as u8;
                *tx_size = TX_4X4 as i32 as TX_SIZE;
            }
            filter_horz(p, dst_stride, params, (*cm).seq_params, filter_type);
            let advance_units: u32 = tx_size_high_unit[*tx_size as usize] as u32;
            y = (y as u32).wrapping_add(advance_units) as i32 as i32;
            p = p.offset(
                advance_units
                    .wrapping_mul(dst_stride as u32)
                    .wrapping_mul(MI_SIZE as u32) as isize,
            );
            params = params.offset(advance_units as isize);
            tx_size = tx_size.offset(advance_units as isize);
        }
        x += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_filter_block_plane_horz_opt_chroma"
)]
pub unsafe extern "C-unwind" fn av1_filter_block_plane_horz_opt_chroma(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    plane_ptr: *const MACROBLOCKD_PLANE,
    mi_row: u32,
    mi_col: u32,
    params_buf: *mut AV1_DEBLOCKING_PARAMETERS,
    tx_buf: *mut TX_SIZE,
    plane: i32,
    joint_filter_chroma: bool,
    num_mis_in_lpf_unit_height_log2: i32,
) {
    let scale_horz: u32 = (*plane_ptr).subsampling_x as u32;
    let scale_vert: u32 = (*plane_ptr).subsampling_y as u32;
    let dst_stride: i32 = (*plane_ptr).dst.stride;
    let mi_cols: i32 = ((*plane_ptr).dst.width << scale_horz) + MI_SIZE - 1 >> MI_SIZE_LOG2;
    let mi_rows: i32 = ((*plane_ptr).dst.height << scale_vert) + MI_SIZE - 1 >> MI_SIZE_LOG2;
    let plane_mi_rows: i32 = mi_rows + (1 << scale_vert >> 1) >> scale_vert;
    let plane_mi_cols: i32 = mi_cols + (1 << scale_horz >> 1) >> scale_horz;
    let y_range: i32 = if ((plane_mi_rows as u32).wrapping_sub(mi_row >> scale_vert) as i32)
        < 1 << num_mis_in_lpf_unit_height_log2 >> scale_vert
    {
        (plane_mi_rows as u32).wrapping_sub(mi_row >> scale_vert) as i32
    } else {
        1 << num_mis_in_lpf_unit_height_log2 >> scale_vert
    };
    let x_range: i32 = if ((plane_mi_cols as u32).wrapping_sub(mi_col >> scale_horz) as i32)
        < 1 << 7 - 2 >> scale_horz
    {
        (plane_mi_cols as u32).wrapping_sub(mi_col >> scale_horz) as i32
    } else {
        1 << 7 - 2 >> scale_horz
    };
    let mode_step: isize = ((*cm).mi_params.mi_stride << scale_vert) as isize;
    let mut x: i32 = 0;
    while x < x_range {
        let y_start: u32 = mi_row.wrapping_add((0 << scale_vert) as u32);
        let curr_x: u32 = mi_col.wrapping_add((x << scale_horz) as u32);
        let y_end: u32 = mi_row.wrapping_add((y_range << scale_vert) as u32);
        let mut min_width: i32 = tx_size_wide[TX_64X64 as i32 as usize];
        set_lpf_parameters_for_line_chroma(
            params_buf,
            tx_buf,
            cm,
            xd,
            HORZ_EDGE as i32 as EDGE_DIR,
            curr_x,
            y_start,
            plane_ptr as *const macroblockd_plane,
            y_end,
            mode_step,
            scale_horz as i32,
            scale_vert as i32,
            &raw mut min_width,
            plane,
            joint_filter_chroma as i32,
        );
        let mut params: *mut AV1_DEBLOCKING_PARAMETERS = params_buf;
        let mut tx_size: *mut TX_SIZE = tx_buf;
        let mut use_filter_type: USE_FILTER_TYPE = USE_SINGLE as i32 as USE_FILTER_TYPE;
        let mut x_inc: i32 = 0;
        if x & 3 == 0 && (x + 3) < x_range && min_width >= 16 {
            use_filter_type = USE_QUAD as i32 as USE_FILTER_TYPE;
            x_inc = 3;
        } else if x % 2 == 0 && (x + 1) < x_range && min_width >= 8 {
            use_filter_type = USE_DUAL as i32 as USE_FILTER_TYPE;
            x_inc = 1;
        }
        let mut y: i32 = 0;
        while y < y_range {
            if *tx_size as i32 == TX_INVALID as i32 {
                (*params).filter_length = 0 as u8;
                *tx_size = TX_4X4 as i32 as TX_SIZE;
            }
            let offset: i32 = y * MI_SIZE * dst_stride + x * MI_SIZE;
            if joint_filter_chroma {
                let u_dst: *mut u8 = ((*plane_ptr.offset(0)).dst.buf).offset(offset as isize);
                let v_dst: *mut u8 = ((*plane_ptr.offset(1)).dst.buf).offset(offset as isize);
                filter_horz_chroma(
                    u_dst,
                    v_dst,
                    dst_stride,
                    params,
                    (*cm).seq_params,
                    use_filter_type,
                );
            } else {
                let dst_ptr: *mut u8 = ((*plane_ptr).dst.buf).offset(offset as isize);
                filter_horz(
                    dst_ptr,
                    dst_stride,
                    params,
                    (*cm).seq_params,
                    use_filter_type,
                );
            }
            let advance_units: i32 = tx_size_high_unit[*tx_size as usize];
            y += advance_units;
            params = params.offset(advance_units as isize);
            tx_size = tx_size.offset(advance_units as isize);
        }
        x += x_inc;
        x += 1;
    }
}
