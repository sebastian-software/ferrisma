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

use core::mem::MaybeUninit;

use crate::aom_dsp::aom_dsp_common::clamp;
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
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::blockd::{
    av1_get_max_uv_txsize, av1_get_txb_size_index, get_plane_block_size,
};
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, mi_size_high, mi_size_wide, tx_size_high, tx_size_high_unit,
    tx_size_wide, tx_size_wide_unit,
};
use crate::platform::c_assert;
use crate::types::*;

pub type USE_FILTER_TYPE = u8;
pub const USE_SINGLE: u32 = 0;
pub const USE_DUAL: u32 = 1;
pub const USE_QUAD: u32 = 2;

static tx_size_wide_unit_log2: [i32; 19] =
    [0, 1, 2, 3, 4, 0, 1, 1, 2, 2, 3, 3, 4, 0, 2, 1, 3, 2, 4];
static tx_size_high_unit_log2: [i32; 19] =
    [0, 1, 2, 3, 4, 1, 0, 2, 1, 3, 2, 4, 3, 2, 0, 3, 1, 4, 2];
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
static tx_dim_to_filter_length: [i32; 5] = [4, 8, 14, 14, 14];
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

/// Read-only projection of loop-filter parameters from `AV1_COMMON` and `MACROBLOCKD`.
/// Projecting only immutable fields avoids creating `&*cm` or `&*xd` across worker threads.
struct LpfContext<'a> {
    delta_lf_present_flag: i32,
    delta_lf_multi: i32,
    lf: &'a loopfilter,
    lfi: &'a loop_filter_info_n,
    seg: &'a segmentation,
    lossless: Option<&'a [i32; MAX_SEGMENTS as usize]>,
}

#[inline]
fn seg_feature_active(seg: &segmentation, segment_id: u8, feature_id: SEG_LVL_FEATURES) -> bool {
    seg.enabled != 0 && (seg.feature_mask[segment_id as usize] & (1u32 << (feature_id as i32))) != 0
}

#[inline]
fn seg_data(seg: &segmentation, segment_id: usize, feature_id: SEG_LVL_FEATURES) -> i32 {
    seg.feature_data[segment_id][feature_id as usize] as i32
}

#[inline]
fn mbmi_is_inter(mbmi: &MB_MODE_INFO) -> bool {
    mbmi.use_intrabc() != 0 || (mbmi.ref_frame[0] as i32) > (INTRA_FRAME as i32)
}

fn update_sharpness_safe(lfi: &mut loop_filter_info_n, sharpness_lvl: i32) {
    let shift = (sharpness_lvl > 0) as i32 + (sharpness_lvl > 4) as i32;
    for lvl in 0..=MAX_LOOP_FILTER {
        let mut block_inside_limit = lvl >> shift;
        if sharpness_lvl > 0 && block_inside_limit > 9 - sharpness_lvl {
            block_inside_limit = 9 - sharpness_lvl;
        }
        if block_inside_limit < 1 {
            block_inside_limit = 1;
        }
        let thr = &mut lfi.lfthr[lvl as usize];
        thr.lim[..SIMD_WIDTH as usize].fill(block_inside_limit as u8);
        thr.mblim[..SIMD_WIDTH as usize].fill((2 * (lvl + 2) + block_inside_limit) as u8);
    }
}

fn loop_filter_init_safe(lfi: &mut loop_filter_info_n, sharpness_level: i32) {
    c_assert!(
        MB_MODE_COUNT as usize == mode_lf_lut.len(),
        c"MB_MODE_COUNT == NELEMENTS(mode_lf_lut)",
        c"upstream/aom/av1/common/av1_loopfilter.c",
        111,
        c"av1_loop_filter_init"
    );
    update_sharpness_safe(lfi, sharpness_level);
    for lvl in 0..=MAX_LOOP_FILTER {
        lfi.lfthr[lvl as usize].hev_thr[..SIMD_WIDTH as usize].fill((lvl >> 4) as u8);
    }
}

fn loop_filter_frame_init_safe(
    lfi: &mut loop_filter_info_n,
    lf: &loopfilter,
    seg: &segmentation,
    plane_start: i32,
    plane_end: i32,
) {
    update_sharpness_safe(lfi, lf.sharpness_level);
    let filt_lvl = [lf.filter_level[0], lf.filter_level_u, lf.filter_level_v];
    let filt_lvl_r = [lf.filter_level[1], lf.filter_level_u, lf.filter_level_v];
    c_assert!(
        plane_start >= 0,
        c"plane_start >= AOM_PLANE_Y",
        c"upstream/aom/av1/common/av1_loopfilter.c",
        150,
        c"av1_loop_filter_frame_init"
    );
    c_assert!(
        plane_end <= 3,
        c"plane_end <= MAX_MB_PLANE",
        c"upstream/aom/av1/common/av1_loopfilter.c",
        151,
        c"av1_loop_filter_frame_init"
    );
    for plane in plane_start..plane_end {
        if plane == 0 && filt_lvl[0] == 0 && filt_lvl_r[0] == 0 {
            break;
        }
        if (plane == 1 && filt_lvl[1] == 0) || (plane == 2 && filt_lvl[2] == 0) {
            continue;
        }
        let p = plane as usize;
        for seg_id in 0..(MAX_SEGMENTS as usize) {
            for dir in 0..2usize {
                let mut lvl_seg = if dir == 0 { filt_lvl[p] } else { filt_lvl_r[p] };
                let seg_lf_feature_id = seg_lvl_lf_lut[p][dir];
                if seg_feature_active(seg, seg_id as u8, seg_lf_feature_id) {
                    let data = seg_data(seg, seg_id, seg_lf_feature_id);
                    lvl_seg = clamp(lvl_seg + data, 0, MAX_LOOP_FILTER);
                }
                if lf.mode_ref_delta_enabled == 0 {
                    for ref_arr in &mut lfi.lvl[p][seg_id][dir] {
                        ref_arr.fill(lvl_seg as u8);
                    }
                } else {
                    let scale = 1 << (lvl_seg >> 5);
                    let intra_lvl = lvl_seg + (lf.ref_deltas[INTRA_FRAME as usize] as i32) * scale;
                    lfi.lvl[p][seg_id][dir][INTRA_FRAME as usize][0] =
                        clamp(intra_lvl, 0, MAX_LOOP_FILTER) as u8;
                    for ref_idx in (LAST_FRAME as usize)..(REF_FRAMES as usize) {
                        for mode in 0..(MAX_MODE_LF_DELTAS as usize) {
                            let inter_lvl = lvl_seg
                                + (lf.ref_deltas[ref_idx] as i32) * scale
                                + (lf.mode_deltas[mode] as i32) * scale;
                            lfi.lvl[p][seg_id][dir][ref_idx][mode] =
                                clamp(inter_lvl, 0, MAX_LOOP_FILTER) as u8;
                        }
                    }
                }
            }
        }
    }
}

#[inline]
fn compute_filter_level(ctx: &LpfContext<'_>, dir_idx: i32, plane: i32, mbmi: &MB_MODE_INFO) -> u8 {
    let segment_id = mbmi.segment_id() as usize;
    if ctx.delta_lf_present_flag != 0 {
        let delta_lf = if ctx.delta_lf_multi != 0 {
            let delta_lf_idx = delta_lf_id_lut[plane as usize][dir_idx as usize];
            mbmi.delta_lf[delta_lf_idx as usize]
        } else {
            mbmi.delta_lf_from_base
        };
        let base_level = if plane == 0 {
            ctx.lf.filter_level[dir_idx as usize]
        } else if plane == 1 {
            ctx.lf.filter_level_u
        } else {
            ctx.lf.filter_level_v
        };
        let mut lvl_seg = clamp(delta_lf as i32 + base_level, 0, MAX_LOOP_FILTER);
        c_assert!(
            (0..=2).contains(&plane),
            c"plane >= 0 && plane <= 2",
            c"upstream/aom/av1/common/av1_loopfilter.c",
            89,
            c"get_filter_level"
        );
        let seg_lf_feature_id = seg_lvl_lf_lut[plane as usize][dir_idx as usize];
        if seg_feature_active(ctx.seg, segment_id as u8, seg_lf_feature_id) {
            let data = seg_data(ctx.seg, segment_id, seg_lf_feature_id);
            lvl_seg = clamp(lvl_seg + data, 0, MAX_LOOP_FILTER);
        }
        if ctx.lf.mode_ref_delta_enabled != 0 {
            let scale = 1 << (lvl_seg >> 5);
            lvl_seg += (ctx.lf.ref_deltas[mbmi.ref_frame[0] as usize] as i32) * scale;
            if (mbmi.ref_frame[0] as i32) > (INTRA_FRAME as i32) {
                lvl_seg +=
                    (ctx.lf.mode_deltas[mode_lf_lut[mbmi.mode as usize] as usize] as i32) * scale;
            }
            lvl_seg = clamp(lvl_seg, 0, MAX_LOOP_FILTER);
        }
        lvl_seg as u8
    } else {
        ctx.lfi.lvl[plane as usize][segment_id][dir_idx as usize][mbmi.ref_frame[0] as usize]
            [mode_lf_lut[mbmi.mode as usize] as usize]
    }
}

#[inline(always)]
fn compute_transform_size(
    lossless: Option<&[i32; MAX_SEGMENTS as usize]>,
    mbmi: &MB_MODE_INFO,
    mi_row: i32,
    mi_col: i32,
    plane: i32,
    ss_x: i32,
    ss_y: i32,
) -> TX_SIZE {
    if let Some(lossless) = lossless {
        if lossless[mbmi.segment_id() as usize] != 0 {
            return TX_4X4 as i32 as TX_SIZE;
        }
    }
    let mut tx_size: TX_SIZE = if plane == AOM_PLANE_Y {
        mbmi.tx_size
    } else {
        av1_get_max_uv_txsize(mbmi.bsize, ss_x, ss_y)
    };
    c_assert!(
        (tx_size as i32) < TX_SIZES_ALL as i32,
        c"tx_size < TX_SIZES_ALL",
        c"upstream/aom/av1/common/av1_loopfilter.c",
        206,
        c"get_transform_size"
    );
    if plane == AOM_PLANE_Y && mbmi_is_inter(mbmi) && mbmi.skip_txfm == 0 {
        let sb_type = mbmi.bsize;
        let blk_row = mi_row & (mi_size_high[sb_type as usize] as i32 - 1);
        let blk_col = mi_col & (mi_size_wide[sb_type as usize] as i32 - 1);
        let mb_tx_size =
            mbmi.inter_tx_size[av1_get_txb_size_index(sb_type, blk_row, blk_col) as usize];
        c_assert!(
            (mb_tx_size as i32) < TX_SIZES_ALL as i32,
            c"mb_tx_size < TX_SIZES_ALL",
            c"upstream/aom/av1/common/av1_loopfilter.c",
            213,
            c"get_transform_size"
        );
        tx_size = mb_tx_size;
    }
    tx_size
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn compute_lpf_edge_level_and_len(
    ctx: &LpfContext<'_>,
    edge_dir: EDGE_DIR,
    coord: u32,
    plane: i32,
    scale_horz: i32,
    scale_vert: i32,
    mi_row: i32,
    mi_col: i32,
    mbmi: &MB_MODE_INFO,
    ts: TX_SIZE,
    mi_prev: &MB_MODE_INFO,
) -> Option<(u8, usize)> {
    let is_vert = edge_dir as i32 == VERT_EDGE as i32;
    let curr_level = compute_filter_level(ctx, edge_dir as i32, plane, mbmi) as u32;
    let curr_skipped = mbmi.skip_txfm != 0 && mbmi_is_inter(mbmi);
    let pv_row = if is_vert {
        mi_row
    } else {
        mi_row - (1 << scale_vert)
    };
    let pv_col = if is_vert {
        mi_col - (1 << scale_horz)
    } else {
        mi_col
    };
    let pv_ts = compute_transform_size(
        ctx.lossless,
        mi_prev,
        pv_row,
        pv_col,
        plane,
        scale_horz,
        scale_vert,
    );
    let pv_lvl = compute_filter_level(ctx, edge_dir as i32, plane, mi_prev) as u32;
    let pv_skip_txfm = mi_prev.skip_txfm != 0 && mbmi_is_inter(mi_prev);
    let bsize = get_plane_block_size(mbmi.bsize, scale_horz, scale_vert);
    c_assert!(
        (bsize as i32) < BLOCK_SIZES_ALL as i32,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/common/av1_loopfilter.c",
        291,
        c"set_lpf_parameters"
    );
    let prediction_mask = if is_vert {
        block_size_wide[bsize as usize] as i32 - 1
    } else {
        block_size_high[bsize as usize] as i32 - 1
    };
    let pu_edge = (coord & prediction_mask as u32) == 0;
    if (curr_level != 0 || pv_lvl != 0) && (!pv_skip_txfm || !curr_skipped || pu_edge) {
        let dim = if is_vert {
            tx_size_wide_unit_log2[ts as usize].min(tx_size_wide_unit_log2[pv_ts as usize])
        } else {
            tx_size_high_unit_log2[ts as usize].min(tx_size_high_unit_log2[pv_ts as usize])
        };
        let filter_length = if plane != 0 {
            if dim == 0 {
                4
            } else {
                6
            }
        } else {
            c_assert!(
                dim < TX_SIZES as i32,
                c"dim < TX_SIZES",
                c"upstream/aom/av1/common/av1_loopfilter.c",
                308,
                c"set_lpf_parameters"
            );
            c_assert!(
                dim >= 0,
                c"dim >= 0",
                c"upstream/aom/av1/common/av1_loopfilter.c",
                309,
                c"set_lpf_parameters"
            );
            tx_dim_to_filter_length[dim as usize] as u8
        };
        let level = if curr_level != 0 { curr_level } else { pv_lvl } as usize;
        Some((filter_length, level))
    } else {
        None
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn compute_line_param_luma(
    ctx: &LpfContext<'_>,
    edge_dir: EDGE_DIR,
    mi_col: u32,
    mi_row: u32,
    coord: i32,
    is_first_block: bool,
    prev_tx_size: TX_SIZE,
    mbmi: &MB_MODE_INFO,
    prev: Option<(&MB_MODE_INFO, bool)>,
    min_dim: &mut i32,
) -> (TX_SIZE, Option<(u8, usize)>) {
    let is_vert = edge_dir as i32 == VERT_EDGE as i32;
    let ts = compute_transform_size(
        ctx.lossless,
        mbmi,
        mi_row as i32,
        mi_col as i32,
        AOM_PLANE_Y,
        0,
        0,
    );
    #[cfg(debug_assertions)]
    {
        let transform_mask = (if is_vert {
            tx_size_wide[ts as usize] - 1
        } else {
            tx_size_high[ts as usize] - 1
        }) as u32;
        c_assert!(
            ((coord * MI_SIZE) as u32 & transform_mask) == 0,
            c"tu_edge",
            c"upstream/aom/av1/common/av1_loopfilter.c",
            672,
            c"set_one_param_for_line_luma"
        );
    }
    let _ = coord;
    let mut active = None;
    if let Some((mi_prev, pu_edge)) = prev {
        let pv_row = if is_vert {
            mi_row as i32
        } else {
            mi_row.wrapping_sub(1) as i32
        };
        let pv_col = if is_vert {
            mi_col.wrapping_sub(1) as i32
        } else {
            mi_col as i32
        };
        let pv_ts = if is_first_block {
            compute_transform_size(ctx.lossless, mi_prev, pv_row, pv_col, AOM_PLANE_Y, 0, 0)
        } else {
            prev_tx_size
        };
        if is_first_block {
            *min_dim = if is_vert {
                block_size_high[mi_prev.bsize as usize] as i32
            } else {
                block_size_wide[mi_prev.bsize as usize] as i32
            };
        }
        let mut level = compute_filter_level(ctx, edge_dir as i32, AOM_PLANE_Y, mbmi);
        if level == 0 {
            level = compute_filter_level(ctx, edge_dir as i32, AOM_PLANE_Y, mi_prev);
        }
        c_assert!(
            !(!pu_edge
                && (mbmi.bsize as i32 >= BLOCK_8X16 as i32
                    && mbmi.bsize as i32 <= BLOCK_16X16 as i32))
                || pv_ts as i32 == ts as i32,
            c"IMPLIES( !pu_edge && (mbmi->bsize >= BLOCK_8X16 && mbmi->bsize <= BLOCK_16X16), pv_ts == ts)",
            c"upstream/aom/av1/common/av1_loopfilter.c",
            705,
            c"set_one_param_for_line_luma"
        );
        let curr_skipped = !pu_edge && mbmi.skip_txfm != 0 && mbmi_is_inter(mbmi);
        if (pu_edge || !curr_skipped) && level != 0 {
            let filter_length = if is_vert {
                vert_filter_length_luma[ts as usize][pv_ts as usize]
            } else {
                horz_filter_length_luma[ts as usize][pv_ts as usize]
            } as u8;
            active = Some((filter_length, level as usize));
        }
    }
    let block_dim = if is_vert {
        block_size_high[mbmi.bsize as usize] as i32
    } else {
        block_size_wide[mbmi.bsize as usize] as i32
    };
    *min_dim = (*min_dim).min(block_dim);
    (ts, active)
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn compute_line_param_chroma(
    ctx: &LpfContext<'_>,
    edge_dir: EDGE_DIR,
    mi_col: u32,
    mi_row: u32,
    coord: i32,
    is_first_block: bool,
    prev_tx_size: TX_SIZE,
    scale_horz: i32,
    scale_vert: i32,
    plane: i32,
    joint_filter_chroma: bool,
    mbmi: &MB_MODE_INFO,
    prev: Option<(&MB_MODE_INFO, bool)>,
    min_dim: &mut i32,
) -> (TX_SIZE, Option<(u8, usize)>) {
    let is_vert = edge_dir as i32 == VERT_EDGE as i32;
    let ts = compute_transform_size(
        ctx.lossless,
        mbmi,
        mi_row as i32,
        mi_col as i32,
        plane,
        scale_horz,
        scale_vert,
    );
    #[cfg(debug_assertions)]
    {
        let transform_mask = (if is_vert {
            tx_size_wide[ts as usize] - 1
        } else {
            tx_size_high[ts as usize] - 1
        }) as u32;
        c_assert!(
            ((coord * MI_SIZE) as u32 & transform_mask) == 0,
            c"tu_edge",
            c"upstream/aom/av1/common/av1_loopfilter.c",
            805,
            c"set_one_param_for_line_chroma"
        );
    }
    let _ = (coord, joint_filter_chroma);
    let mut active = None;
    if let Some((mi_prev, pu_edge)) = prev {
        let pv_row = if is_vert {
            mi_row as i32
        } else {
            mi_row.wrapping_sub((1 << scale_vert) as u32) as i32
        };
        let pv_col = if is_vert {
            mi_col.wrapping_sub((1 << scale_horz) as u32) as i32
        } else {
            mi_col as i32
        };
        let pv_ts = if is_first_block {
            compute_transform_size(
                ctx.lossless,
                mi_prev,
                pv_row,
                pv_col,
                plane,
                scale_horz,
                scale_vert,
            )
        } else {
            prev_tx_size
        };
        if is_first_block {
            *min_dim = if is_vert {
                tx_size_high[pv_ts as usize]
            } else {
                tx_size_wide[pv_ts as usize]
            };
        }
        let mut level = compute_filter_level(ctx, edge_dir as i32, plane, mbmi);
        if level == 0 {
            level = compute_filter_level(ctx, edge_dir as i32, plane, mi_prev);
        }
        #[cfg(debug_assertions)]
        if joint_filter_chroma {
            let mut v_level = compute_filter_level(ctx, edge_dir as i32, AOM_PLANE_V, mbmi);
            if v_level == 0 {
                v_level = compute_filter_level(ctx, edge_dir as i32, AOM_PLANE_V, mi_prev);
            }
            c_assert!(
                level == v_level,
                c"level == v_level",
                c"upstream/aom/av1/common/av1_loopfilter.c",
                838,
                c"set_one_param_for_line_chroma"
            );
        }
        let curr_skipped = !pu_edge && mbmi.skip_txfm != 0 && mbmi_is_inter(mbmi);
        if (!curr_skipped || pu_edge) && level != 0 {
            let filter_length = if is_vert {
                vert_filter_length_chroma[ts as usize][pv_ts as usize]
            } else {
                horz_filter_length_chroma[ts as usize][pv_ts as usize]
            } as u8;
            active = Some((filter_length, level as usize));
        }
    }
    let tx_dim = if is_vert {
        tx_size_high[ts as usize]
    } else {
        tx_size_wide[ts as usize]
    };
    *min_dim = (*min_dim).min(tx_dim);
    (ts, active)
}

#[inline]
fn compute_plane_mi_range(plane_mi_total: i32, mi_start_shifted: u32, unit_limit: i32) -> i32 {
    let rem = (plane_mi_total as u32).wrapping_sub(mi_start_shifted) as i32;
    rem.min(unit_limit)
}

#[inline]
fn select_luma_filter_type(idx: i32, range: i32, min_block_dim: i32) -> (USE_FILTER_TYPE, i32) {
    if (idx & 3) == 0 && (idx + 3) < range && min_block_dim >= 16 {
        (USE_QUAD as USE_FILTER_TYPE, 3)
    } else if (idx + 1) < range && min_block_dim >= 8 {
        (USE_DUAL as USE_FILTER_TYPE, 1)
    } else {
        (USE_SINGLE as USE_FILTER_TYPE, 0)
    }
}

#[inline]
fn select_chroma_filter_type(idx: i32, range: i32, min_tx_dim: i32) -> (USE_FILTER_TYPE, i32) {
    if (idx & 3) == 0 && (idx + 3) < range && min_tx_dim >= 16 {
        (USE_QUAD as USE_FILTER_TYPE, 3)
    } else if (idx % 2) == 0 && (idx + 1) < range && min_tx_dim >= 8 {
        (USE_DUAL as USE_FILTER_TYPE, 1)
    } else {
        (USE_SINGLE as USE_FILTER_TYPE, 0)
    }
}

#[inline]
fn mi_elem_offset(y: i32, x: i32, dst_stride: i32) -> isize {
    (y as isize) * (MI_SIZE as isize) * (dst_stride as isize) + (x as isize) * (MI_SIZE as isize)
}

type LbdSingleFn = unsafe extern "C-unwind" fn(*mut u8, i32, *const u8, *const u8, *const u8);
type LbdDualFn = unsafe extern "C-unwind" fn(
    *mut u8,
    i32,
    *const u8,
    *const u8,
    *const u8,
    *const u8,
    *const u8,
    *const u8,
);
type HbdSingleFn = unsafe extern "C-unwind" fn(*mut u16, i32, *const u8, *const u8, *const u8, i32);
type HbdDualFn = unsafe extern "C-unwind" fn(
    *mut u16,
    i32,
    *const u8,
    *const u8,
    *const u8,
    *const u8,
    *const u8,
    *const u8,
    i32,
);

enum LpfKernel {
    LbdSingle(LbdSingleFn),
    LbdDual(LbdDualFn),
    HbdSingle(HbdSingleFn),
    HbdDual { func: HbdDualFn, quad: bool },
}

#[inline]
fn select_lpf_kernel(
    is_vert: bool,
    use_highbitdepth: bool,
    filter_type: u32,
    filter_length: i32,
) -> Option<LpfKernel> {
    if use_highbitdepth {
        if filter_type == USE_QUAD || filter_type == USE_DUAL {
            let func = if is_vert {
                match filter_length {
                    4 => *aom_highbd_lpf_vertical_4_dual,
                    6 => *aom_highbd_lpf_vertical_6_dual,
                    8 => *aom_highbd_lpf_vertical_8_dual,
                    14 => *aom_highbd_lpf_vertical_14_dual,
                    _ => return None,
                }
            } else {
                match filter_length {
                    4 => *aom_highbd_lpf_horizontal_4_dual,
                    6 => *aom_highbd_lpf_horizontal_6_dual,
                    8 => *aom_highbd_lpf_horizontal_8_dual,
                    14 => *aom_highbd_lpf_horizontal_14_dual,
                    _ => return None,
                }
            }
            .expect("non-null function pointer");
            Some(LpfKernel::HbdDual {
                func,
                quad: filter_type == USE_QUAD,
            })
        } else {
            c_assert!(
                filter_type == USE_SINGLE,
                c"use_filter_type == USE_SINGLE",
                c"upstream/aom/av1/common/av1_loopfilter.c",
                if is_vert { 997 } else { 1599 },
                if is_vert {
                    c"filter_vert"
                } else {
                    c"filter_horz"
                }
            );
            let func = if is_vert {
                match filter_length {
                    4 => *aom_highbd_lpf_vertical_4,
                    6 => *aom_highbd_lpf_vertical_6,
                    8 => *aom_highbd_lpf_vertical_8,
                    14 => *aom_highbd_lpf_vertical_14,
                    _ => return None,
                }
            } else {
                match filter_length {
                    4 => *aom_highbd_lpf_horizontal_4,
                    6 => *aom_highbd_lpf_horizontal_6,
                    8 => *aom_highbd_lpf_horizontal_8,
                    14 => *aom_highbd_lpf_horizontal_14,
                    _ => return None,
                }
            }
            .expect("non-null function pointer");
            Some(LpfKernel::HbdSingle(func))
        }
    } else if filter_type == USE_QUAD {
        let func = if is_vert {
            match filter_length {
                4 => *aom_lpf_vertical_4_quad,
                6 => *aom_lpf_vertical_6_quad,
                8 => *aom_lpf_vertical_8_quad,
                14 => *aom_lpf_vertical_14_quad,
                _ => return None,
            }
        } else {
            match filter_length {
                4 => *aom_lpf_horizontal_4_quad,
                6 => *aom_lpf_horizontal_6_quad,
                8 => *aom_lpf_horizontal_8_quad,
                14 => *aom_lpf_horizontal_14_quad,
                _ => return None,
            }
        }
        .expect("non-null function pointer");
        Some(LpfKernel::LbdSingle(func))
    } else if filter_type == USE_DUAL {
        let func = if is_vert {
            match filter_length {
                4 => *aom_lpf_vertical_4_dual,
                6 => *aom_lpf_vertical_6_dual,
                8 => *aom_lpf_vertical_8_dual,
                14 => *aom_lpf_vertical_14_dual,
                _ => return None,
            }
        } else {
            match filter_length {
                4 => *aom_lpf_horizontal_4_dual,
                6 => *aom_lpf_horizontal_6_dual,
                8 => *aom_lpf_horizontal_8_dual,
                14 => *aom_lpf_horizontal_14_dual,
                _ => return None,
            }
        }
        .expect("non-null function pointer");
        Some(LpfKernel::LbdDual(func))
    } else {
        c_assert!(
            filter_type == USE_SINGLE,
            c"use_filter_type == USE_SINGLE",
            c"upstream/aom/av1/common/av1_loopfilter.c",
            if is_vert { 1082 } else { 1684 },
            if is_vert {
                c"filter_vert"
            } else {
                c"filter_horz"
            }
        );
        let func = if is_vert {
            match filter_length {
                4 => *aom_lpf_vertical_4,
                6 => *aom_lpf_vertical_6,
                8 => *aom_lpf_vertical_8,
                14 => *aom_lpf_vertical_14,
                _ => return None,
            }
        } else {
            match filter_length {
                4 => *aom_lpf_horizontal_4,
                6 => *aom_lpf_horizontal_6,
                8 => *aom_lpf_horizontal_8,
                14 => *aom_lpf_horizontal_14,
                _ => return None,
            }
        }
        .expect("non-null function pointer");
        Some(LpfKernel::LbdSingle(func))
    }
}

mod raw_lpf {
    use super::*;

    pub(super) struct LpfPlaneEnv<'a> {
        ctx: LpfContext<'a>,
        mi_grid_base: *const *mut MB_MODE_INFO,
        mi_stride: isize,
        mi_rows: i32,
        mi_cols: i32,
        mi_row_start: i32,
        mi_col_start: i32,
        y_mi_limit: i32,
        x_mi_limit: i32,
        u_base: *mut u8,
        v_base: *mut u8,
        dst_stride: i32,
        dst_width: i32,
        dst_height: i32,
        scale_horz: u32,
        scale_vert: u32,
        use_highbitdepth: bool,
        bit_depth: i32,
    }

    impl<'a> LpfPlaneEnv<'a> {
        // SAFETY: `cm` must provide valid, immutable read-only frame metadata (`delta_q_info`,
        // `lf`, `lf_info`, `seg`, `mi_params`, `seq_params`) for `'a` with `mi_grid_base`
        // readable across `mi_rows x mi_cols` at `mi_stride`; `xd`, if non-null, must provide an
        // immutable `lossless` array for `'a`; `plane_ptr` must point to a valid
        // `MACROBLOCKD_PLANE` (and `plane_ptr.add(1)` when `joint_filter_chroma` is true) whose
        // `dst.buf` covers the remaining plane extent from `(mi_row, mi_col)` with exclusive
        // access to the filtered region (and already-decoded prefix up to `(mi_row, mi_col)`).
        // Only disjoint fields are projected via raw pointers so no whole-struct `&*cm` or `&*xd`
        // reference is formed on MT paths.
        #[inline]
        pub(super) unsafe fn new(
            cm: *const AV1_COMMON,
            xd: *const MACROBLOCKD,
            plane_ptr: *const MACROBLOCKD_PLANE,
            joint_filter_chroma: bool,
            mi_row: u32,
            mi_col: u32,
        ) -> Self {
            let ctx = LpfContext {
                delta_lf_present_flag: *(&raw const (*cm).delta_q_info.delta_lf_present_flag),
                delta_lf_multi: *(&raw const (*cm).delta_q_info.delta_lf_multi),
                lf: &*(&raw const (*cm).lf),
                lfi: &*(&raw const (*cm).lf_info),
                seg: &*(&raw const (*cm).seg),
                lossless: (!xd.is_null()).then(|| &*(&raw const (*xd).lossless)),
            };
            let seq = *(&raw const (*cm).seq_params);
            let mi = (
                *(&raw const (*cm).mi_params.mi_grid_base) as *const *mut MB_MODE_INFO,
                *(&raw const (*cm).mi_params.mi_stride) as isize,
                *(&raw const (*cm).mi_params.mi_rows),
                *(&raw const (*cm).mi_params.mi_cols),
            );
            let pd = (
                (*plane_ptr).dst.buf,
                if joint_filter_chroma {
                    (*plane_ptr.add(1)).dst.buf
                } else {
                    core::ptr::null_mut()
                },
                (*plane_ptr).dst.stride,
                (*plane_ptr).dst.width,
                (*plane_ptr).dst.height,
                (*plane_ptr).subsampling_x as u32,
                (*plane_ptr).subsampling_y as u32,
            );
            let seq_bd = (
                *(&raw const (*seq).use_highbitdepth) != 0,
                *(&raw const (*seq).bit_depth) as i32,
            );
            Self::from_parts(ctx, mi, pd, seq_bd, mi_row, mi_col)
        }

        #[inline]
        fn from_parts(
            ctx: LpfContext<'a>,
            mi: (*const *mut MB_MODE_INFO, isize, i32, i32),
            pd: (*mut u8, *mut u8, i32, i32, i32, u32, u32),
            seq_bd: (bool, i32),
            mi_row: u32,
            mi_col: u32,
        ) -> Self {
            let (dst_w, dst_h, sh, sv) = (pd.3, pd.4, pd.5, pd.6);
            let plane_mi_rows = (mi.2 + ((1 << sv) >> 1)) >> sv;
            let plane_mi_cols = (mi.3 + ((1 << sh) >> 1)) >> sh;
            let mi_row_start = (mi_row >> sv) as i32;
            let mi_col_start = (mi_col >> sh) as i32;
            Self {
                ctx,
                mi_grid_base: mi.0,
                mi_stride: mi.1,
                mi_rows: mi.2,
                mi_cols: mi.3,
                mi_row_start,
                mi_col_start,
                y_mi_limit: (plane_mi_rows - mi_row_start).max(0),
                x_mi_limit: (plane_mi_cols - mi_col_start).max(0),
                u_base: pd.0,
                v_base: pd.1,
                dst_stride: pd.2,
                dst_width: dst_w,
                dst_height: dst_h,
                scale_horz: sh,
                scale_vert: sv,
                use_highbitdepth: seq_bd.0,
                bit_depth: seq_bd.1,
            }
        }

        #[inline]
        pub(super) fn ctx(&self) -> &LpfContext<'a> {
            &self.ctx
        }

        #[inline]
        pub(super) fn lfthr_ptr(&self, level: usize) -> *const loop_filter_thresh {
            &raw const self.ctx.lfi.lfthr[level]
        }

        #[inline]
        pub(super) fn dst_width(&self) -> i32 {
            self.dst_width
        }

        #[inline]
        pub(super) fn dst_height(&self) -> i32 {
            self.dst_height
        }

        #[inline]
        pub(super) fn scale_horz(&self) -> u32 {
            self.scale_horz
        }

        #[inline]
        pub(super) fn scale_vert(&self) -> u32 {
            self.scale_vert
        }

        #[inline]
        pub(super) fn mi_rows(&self) -> i32 {
            self.mi_rows
        }

        #[inline]
        pub(super) fn mi_cols(&self) -> i32 {
            self.mi_cols
        }

        #[inline]
        pub(super) fn get_mi(&self, mi_row: i32, mi_col: i32) -> Option<(&'a MB_MODE_INFO, usize)> {
            assert!(
                !self.mi_grid_base.is_null()
                    && mi_row >= 0
                    && mi_col >= 0
                    && mi_row < self.mi_rows
                    && mi_col < self.mi_cols
            );
            let off = (mi_row as isize) * self.mi_stride + (mi_col as isize);
            // SAFETY: `!mi_grid_base.is_null()` and `0 <= mi_row < mi_rows`, `0 <= mi_col < mi_cols`
            // were asserted above; all `MB_MODE_INFO` entries are immutable during loop filtering.
            unsafe {
                let p: *const MB_MODE_INFO = *self.mi_grid_base.offset(off);
                (!p.is_null()).then(|| (&*p, p.addr()))
            }
        }

        #[inline]
        #[allow(clippy::too_many_arguments)]
        pub(super) fn apply_lpf(
            &mut self,
            is_vert: bool,
            use_v: bool,
            y: i32,
            x: i32,
            filter_length: u8,
            level: usize,
            use_filter_type: USE_FILTER_TYPE,
        ) {
            if filter_length == 0 {
                return;
            }
            let span = match use_filter_type as u32 {
                USE_QUAD => 4,
                USE_DUAL => 2,
                USE_SINGLE => 1,
                _ => panic!("invalid LPF filter type"),
            };
            let hlen = i32::from(filter_length) / 2;
            let (y64, x64, span64, hlen64) =
                (i64::from(y), i64::from(x), i64::from(span), i64::from(hlen));
            let (yl, xl) = (i64::from(self.y_mi_limit), i64::from(self.x_mi_limit));
            let (rs, cs, ms) = (
                i64::from(self.mi_row_start),
                i64::from(self.mi_col_start),
                i64::from(MI_SIZE),
            );
            assert!(y >= 0 && x >= 0 && level <= MAX_LOOP_FILTER as usize);
            if is_vert {
                assert!(
                    y64 + span64 <= yl
                        && x64 < xl
                        && (cs + x64) * ms >= hlen64
                        && (xl - x64) * ms >= hlen64
                );
            } else {
                assert!(
                    x64 + span64 <= xl
                        && y64 < yl
                        && (rs + y64) * ms >= hlen64
                        && (yl - y64) * ms >= hlen64
                );
            }
            let base = if use_v { self.v_base } else { self.u_base };
            assert!(!base.is_null());
            let Some(kernel) = select_lpf_kernel(
                is_vert,
                self.use_highbitdepth,
                use_filter_type as u32,
                filter_length as i32,
            ) else {
                return;
            };
            let limits = &self.ctx.lfi.lfthr[level];
            let (m, l, h) = (
                limits.mblim.as_ptr(),
                limits.lim.as_ptr(),
                limits.hev_thr.as_ptr(),
            );
            let (ds, bd) = (self.dst_stride, self.bit_depth);
            let off = mi_elem_offset(y, x, ds);
            let qstep = if is_vert {
                2 * (MI_SIZE as isize) * (ds as isize)
            } else {
                (2 * MI_SIZE) as isize
            };
            // SAFETY: `!base.is_null()`, `(y, x)` plus `span` and `hlen` were bounds-checked above
            // against the plane extents established by `LpfPlaneEnv::new`, and `m`/`l`/`h` come
            // from the validated `lfthr[level]` entry.
            unsafe {
                match kernel {
                    LpfKernel::LbdSingle(f) => f(base.offset(off), ds, m, l, h),
                    LpfKernel::LbdDual(f) => f(base.offset(off), ds, m, l, h, m, l, h),
                    LpfKernel::HbdSingle(f) => {
                        f(CONVERT_TO_SHORTPTR(base).offset(off), ds, m, l, h, bd);
                    }
                    LpfKernel::HbdDual { func: f, quad } => {
                        let p = CONVERT_TO_SHORTPTR(base).offset(off);
                        f(p, ds, m, l, h, m, l, h, bd);
                        if quad {
                            f(p.offset(qstep), ds, m, l, h, m, l, h, bd);
                        }
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn set_lpf_parameters_safe(
    env: &raw_lpf::LpfPlaneEnv<'_>,
    edge_dir: EDGE_DIR,
    x: u32,
    y: u32,
    plane: i32,
) -> (TX_SIZE, Option<(u8, usize)>) {
    let width = env.dst_width() as u32;
    let height = env.dst_height() as u32;
    if width <= x || height <= y {
        return (TX_4X4 as i32 as TX_SIZE, None);
    }
    let scale_horz = env.scale_horz();
    let scale_vert = env.scale_vert();
    let mi_row = (scale_vert | ((y << scale_vert) >> MI_SIZE_LOG2)) as i32;
    let mi_col = (scale_horz | ((x << scale_horz) >> MI_SIZE_LOG2)) as i32;
    let Some((mbmi_ref, _)) = env.get_mi(mi_row, mi_col) else {
        return (TX_INVALID as i32 as TX_SIZE, None);
    };
    let ts = compute_transform_size(
        env.ctx().lossless,
        mbmi_ref,
        mi_row,
        mi_col,
        plane,
        scale_horz as i32,
        scale_vert as i32,
    );
    let is_vert = edge_dir as i32 == VERT_EDGE as i32;
    let coord = if is_vert { x } else { y };
    let transform_mask = (if is_vert {
        tx_size_wide[ts as usize] - 1
    } else {
        tx_size_high[ts as usize] - 1
    }) as u32;
    if (coord & transform_mask) != 0 || coord == 0 {
        return (ts, None);
    }
    let (pv_row, pv_col) = if is_vert {
        (mi_row, mi_col - (1 << scale_horz))
    } else {
        (mi_row - (1 << scale_vert), mi_col)
    };
    let Some((mi_prev_ref, _)) = env.get_mi(pv_row, pv_col) else {
        return (TX_INVALID as i32 as TX_SIZE, None);
    };
    let active = compute_lpf_edge_level_and_len(
        env.ctx(),
        edge_dir,
        coord,
        plane,
        scale_horz as i32,
        scale_vert as i32,
        mi_row,
        mi_col,
        mbmi_ref,
        ts,
        mi_prev_ref,
    );
    (ts, active)
}

#[allow(clippy::too_many_arguments)]
fn set_lpf_parameters_for_line_luma_safe(
    env: &raw_lpf::LpfPlaneEnv<'_>,
    params_buf: &mut [MaybeUninit<AV1_DEBLOCKING_PARAMETERS>],
    tx_buf: &mut [MaybeUninit<TX_SIZE>],
    meta_buf: &mut [(u8, u8, TX_SIZE)],
    edge_dir: EDGE_DIR,
    mut mi_col: u32,
    mut mi_row: u32,
    mi_range: u32,
    min_dim: &mut i32,
) {
    let is_vert = edge_dir as i32 == VERT_EDGE as i32;
    let dst_width = env.dst_width() as u32;
    let dst_height = env.dst_height() as u32;
    let mut idx: usize = 0;
    let mut prev_tx_size = TX_INVALID as i32 as TX_SIZE;
    let mut is_first_block = true;
    loop {
        let coord = if is_vert { mi_col } else { mi_row } as i32;
        c_assert!(
            (mi_col << 2) < dst_width && (mi_row << 2) < dst_height,
            c"mi_col << MI_SIZE_LOG2 < (uint32_t)plane_ptr->dst.width && mi_row << MI_SIZE_LOG2 < (uint32_t)plane_ptr->dst.height",
            c"upstream/aom/av1/common/av1_loopfilter.c",
            655,
            c"set_one_param_for_line_luma"
        );
        let mbmi_opt = env.get_mi(mi_row as i32, mi_col as i32);
        c_assert!(
            mbmi_opt.is_some(),
            c"mbmi",
            c"upstream/aom/av1/common/av1_loopfilter.c",
            663,
            c"set_one_param_for_line_luma"
        );
        let (mbmi, mbmi_addr) = mbmi_opt.expect("non-null mbmi");
        let prev = if !is_first_block || coord != 0 {
            let (pv_r, pv_c) = if is_vert {
                (mi_row as i32, mi_col as i32 - 1)
            } else {
                (mi_row as i32 - 1, mi_col as i32)
            };
            let prev_opt = env.get_mi(pv_r, pv_c);
            c_assert!(
                prev_opt.is_some(),
                c"mi_prev",
                c"upstream/aom/av1/common/av1_loopfilter.c",
                691,
                c"set_one_param_for_line_luma"
            );
            let (mi_prev, prev_addr) = prev_opt.expect("non-null mi_prev");
            Some((mi_prev, prev_addr != mbmi_addr))
        } else {
            None
        };
        let (ts, active) = compute_line_param_luma(
            env.ctx(),
            edge_dir,
            mi_col,
            mi_row,
            coord,
            is_first_block,
            prev_tx_size,
            mbmi,
            prev,
            min_dim,
        );
        let (param, meta) = match active {
            Some((filter_length, level)) => (
                AV1_DEBLOCKING_PARAMETERS {
                    filter_length,
                    lfthr: env.lfthr_ptr(level),
                },
                (filter_length, level as u8),
            ),
            None => (
                AV1_DEBLOCKING_PARAMETERS {
                    filter_length: 0,
                    lfthr: core::ptr::null(),
                },
                (0, 0),
            ),
        };
        params_buf[idx].write(param);
        tx_buf[idx].write(ts);
        meta_buf[idx] = (meta.0, meta.1, ts);

        let advance_units = if is_vert {
            tx_size_wide_unit[ts as usize]
        } else {
            tx_size_high_unit[ts as usize]
        };
        prev_tx_size = ts;
        is_first_block = false;
        if is_vert {
            mi_col = mi_col.wrapping_add(advance_units as u32);
            if mi_col >= mi_range {
                break;
            }
        } else {
            mi_row = mi_row.wrapping_add(advance_units as u32);
            if mi_row >= mi_range {
                break;
            }
        }
        idx += advance_units as usize;
    }
}

#[allow(clippy::too_many_arguments)]
fn set_lpf_parameters_for_line_chroma_safe(
    env: &raw_lpf::LpfPlaneEnv<'_>,
    params_buf: &mut [MaybeUninit<AV1_DEBLOCKING_PARAMETERS>],
    tx_buf: &mut [MaybeUninit<TX_SIZE>],
    meta_buf: &mut [(u8, u8, TX_SIZE)],
    edge_dir: EDGE_DIR,
    mut mi_col: u32,
    mut mi_row: u32,
    mi_range: u32,
    min_dim: &mut i32,
    plane: i32,
    joint_filter_chroma: bool,
) {
    let is_vert = edge_dir as i32 == VERT_EDGE as i32;
    let scale_horz = env.scale_horz() as i32;
    let scale_vert = env.scale_vert() as i32;
    let scale = (if is_vert { scale_horz } else { scale_vert }) as u32;
    let dst_width_luma = (env.dst_width() << scale_horz) as u32;
    let dst_height_luma = (env.dst_height() << scale_vert) as u32;
    let mut idx: usize = 0;
    let mut prev_tx_size = TX_INVALID as i32 as TX_SIZE;
    let mut is_first_block = true;
    loop {
        let coord = if is_vert { mi_col } else { mi_row } as i32;
        c_assert!(
            (mi_col << 2) < dst_width_luma && (mi_row << 2) < dst_height_luma,
            c"(mi_col << MI_SIZE_LOG2) < (uint32_t)(plane_ptr->dst.width << scale_horz) && (mi_row << MI_SIZE_LOG2) < (uint32_t)(plane_ptr->dst.height << scale_vert)",
            c"upstream/aom/av1/common/av1_loopfilter.c",
            782,
            c"set_one_param_for_line_chroma"
        );
        let eff_row = mi_row | (scale_vert as u32);
        let eff_col = mi_col | (scale_horz as u32);
        let mbmi_opt = env.get_mi(eff_row as i32, eff_col as i32);
        c_assert!(
            mbmi_opt.is_some(),
            c"mbmi",
            c"upstream/aom/av1/common/av1_loopfilter.c",
            795,
            c"set_one_param_for_line_chroma"
        );
        let (mbmi, mbmi_addr) = mbmi_opt.expect("non-null mbmi");
        let prev = if !is_first_block || coord != 0 {
            let (pv_r, pv_c) = if is_vert {
                (eff_row as i32, eff_col as i32 - (1 << scale_horz))
            } else {
                (eff_row as i32 - (1 << scale_vert), eff_col as i32)
            };
            let prev_opt = env.get_mi(pv_r, pv_c);
            c_assert!(
                prev_opt.is_some(),
                c"mi_prev",
                c"upstream/aom/av1/common/av1_loopfilter.c",
                815,
                c"set_one_param_for_line_chroma"
            );
            let (mi_prev, prev_addr) = prev_opt.expect("non-null mi_prev");
            Some((mi_prev, prev_addr != mbmi_addr))
        } else {
            None
        };
        let (ts, active) = compute_line_param_chroma(
            env.ctx(),
            edge_dir,
            eff_col,
            eff_row,
            coord,
            is_first_block,
            prev_tx_size,
            scale_horz,
            scale_vert,
            plane,
            joint_filter_chroma,
            mbmi,
            prev,
            min_dim,
        );
        let (param, meta) = match active {
            Some((filter_length, level)) => (
                AV1_DEBLOCKING_PARAMETERS {
                    filter_length,
                    lfthr: env.lfthr_ptr(level),
                },
                (filter_length, level as u8),
            ),
            None => (
                AV1_DEBLOCKING_PARAMETERS {
                    filter_length: 0,
                    lfthr: core::ptr::null(),
                },
                (0, 0),
            ),
        };
        params_buf[idx].write(param);
        tx_buf[idx].write(ts);
        meta_buf[idx] = (meta.0, meta.1, ts);

        let advance_units = if is_vert {
            tx_size_wide_unit[ts as usize]
        } else {
            tx_size_high_unit[ts as usize]
        };
        prev_tx_size = ts;
        is_first_block = false;
        if is_vert {
            mi_col = mi_col.wrapping_add((advance_units << scale) as u32);
            if mi_col >= mi_range {
                break;
            }
        } else {
            mi_row = mi_row.wrapping_add((advance_units << scale) as u32);
            if mi_row >= mi_range {
                break;
            }
        }
        idx += advance_units as usize;
    }
}

fn filter_block_plane_safe(
    env: &mut raw_lpf::LpfPlaneEnv<'_>,
    is_vert: bool,
    plane: i32,
    mi_row: u32,
    mi_col: u32,
) {
    let scale_horz = env.scale_horz();
    let scale_vert = env.scale_vert();
    let plane_mi_rows = (env.mi_rows() + ((1 << scale_vert) >> 1)) >> scale_vert;
    let plane_mi_cols = (env.mi_cols() + ((1 << scale_horz) >> 1)) >> scale_horz;
    let y_range =
        compute_plane_mi_range(plane_mi_rows, mi_row >> scale_vert, (1 << 5) >> scale_vert);
    let x_range =
        compute_plane_mi_range(plane_mi_cols, mi_col >> scale_horz, (1 << 5) >> scale_horz);
    let edge_dir = if is_vert {
        VERT_EDGE as i32 as EDGE_DIR
    } else {
        HORZ_EDGE as i32 as EDGE_DIR
    };
    if is_vert {
        for y in 0..y_range {
            let mut x = 0;
            while x < x_range {
                let curr_x = ((mi_col.wrapping_mul(MI_SIZE as u32)) >> scale_horz)
                    .wrapping_add((x * MI_SIZE) as u32);
                let curr_y = ((mi_row.wrapping_mul(MI_SIZE as u32)) >> scale_vert)
                    .wrapping_add((y * MI_SIZE) as u32);
                let (mut tx_size, mut active) =
                    set_lpf_parameters_safe(env, edge_dir, curr_x, curr_y, plane);
                if tx_size as i32 == TX_INVALID as i32 {
                    active = None;
                    tx_size = TX_4X4 as i32 as TX_SIZE;
                }
                if let Some((flen, lvl)) = active {
                    env.apply_lpf(true, false, y, x, flen, lvl, USE_SINGLE as USE_FILTER_TYPE);
                }
                x += tx_size_wide_unit[tx_size as usize];
            }
        }
    } else {
        for x in 0..x_range {
            let mut y = 0;
            while y < y_range {
                let curr_x = ((mi_col.wrapping_mul(MI_SIZE as u32)) >> scale_horz)
                    .wrapping_add((x * MI_SIZE) as u32);
                let curr_y = ((mi_row.wrapping_mul(MI_SIZE as u32)) >> scale_vert)
                    .wrapping_add((y * MI_SIZE) as u32);
                let (mut tx_size, mut active) =
                    set_lpf_parameters_safe(env, edge_dir, curr_x, curr_y, plane);
                if tx_size as i32 == TX_INVALID as i32 {
                    active = None;
                    tx_size = TX_4X4 as i32 as TX_SIZE;
                }
                if let Some((flen, lvl)) = active {
                    env.apply_lpf(false, false, y, x, flen, lvl, USE_SINGLE as USE_FILTER_TYPE);
                }
                y += tx_size_high_unit[tx_size as usize];
            }
        }
    }
}

#[inline]
fn chroma_opt_line_len(
    env: &raw_lpf::LpfPlaneEnv<'_>,
    is_vert: bool,
    mi_row: u32,
    mi_col: u32,
    num_mis_in_lpf_unit_height_log2: i32,
) -> usize {
    let sh = env.scale_horz();
    let sv = env.scale_vert();
    if is_vert {
        let mi_cols = ((env.dst_width() << sh) + MI_SIZE - 1) >> MI_SIZE_LOG2;
        let plane_mi_cols = (mi_cols + ((1 << sh) >> 1)) >> sh;
        compute_plane_mi_range(plane_mi_cols, mi_col >> sh, (1 << 5) >> sh).max(0) as usize
    } else {
        let mi_rows = ((env.dst_height() << sv) + MI_SIZE - 1) >> MI_SIZE_LOG2;
        let plane_mi_rows = (mi_rows + ((1 << sv) >> 1)) >> sv;
        compute_plane_mi_range(
            plane_mi_rows,
            mi_row >> sv,
            (1 << num_mis_in_lpf_unit_height_log2) >> sv,
        )
        .max(0) as usize
    }
}

#[allow(clippy::too_many_arguments)]
fn filter_block_plane_opt_luma_safe(
    env: &mut raw_lpf::LpfPlaneEnv<'_>,
    is_vert: bool,
    mi_row: u32,
    mi_col: u32,
    params_buf: &mut [MaybeUninit<AV1_DEBLOCKING_PARAMETERS>],
    tx_buf: &mut [MaybeUninit<TX_SIZE>],
    num_mis_in_lpf_unit_height_log2: i32,
) {
    let plane_mi_cols = (env.dst_width() + (1 << 2) - 1) >> 2;
    let plane_mi_rows = (env.dst_height() + (1 << 2) - 1) >> 2;
    let y_range =
        compute_plane_mi_range(plane_mi_rows, mi_row, 1 << num_mis_in_lpf_unit_height_log2);
    let x_range = compute_plane_mi_range(plane_mi_cols, mi_col, 1 << 5);
    let mut meta_arr = [(0u8, 0u8, TX_4X4 as i32 as TX_SIZE); MAX_MIB_SIZE as usize];
    if is_vert {
        let mut y = 0;
        while y < y_range {
            let curr_y = mi_row.wrapping_add(y as u32);
            let x_end = mi_col.wrapping_add(x_range as u32);
            let mut min_block_height = block_size_high[BLOCK_128X128 as usize] as i32;
            set_lpf_parameters_for_line_luma_safe(
                env,
                params_buf,
                tx_buf,
                &mut meta_arr,
                VERT_EDGE as i32 as EDGE_DIR,
                mi_col,
                curr_y,
                x_end,
                &mut min_block_height,
            );
            let (use_filter_type, y_inc) = select_luma_filter_type(y, y_range, min_block_height);
            let mut x = 0;
            while x < x_range {
                let (mut flen, lvl, mut tx_size) = meta_arr[x as usize];
                if tx_size as i32 == TX_INVALID as i32 {
                    flen = 0;
                    tx_size = TX_4X4 as i32 as TX_SIZE;
                }
                env.apply_lpf(true, false, y, x, flen, lvl as usize, use_filter_type);
                x += tx_size_wide_unit[tx_size as usize];
            }
            y += y_inc + 1;
        }
    } else {
        let mut x = 0;
        while x < x_range {
            let curr_x = mi_col.wrapping_add(x as u32);
            let y_end = mi_row.wrapping_add(y_range as u32);
            let mut min_block_width = block_size_high[BLOCK_128X128 as usize] as i32;
            set_lpf_parameters_for_line_luma_safe(
                env,
                params_buf,
                tx_buf,
                &mut meta_arr,
                HORZ_EDGE as i32 as EDGE_DIR,
                curr_x,
                mi_row,
                y_end,
                &mut min_block_width,
            );
            let (filter_type, x_inc) = select_luma_filter_type(x, x_range, min_block_width);
            let mut y = 0;
            while y < y_range {
                let (mut flen, lvl, mut tx_size) = meta_arr[y as usize];
                if tx_size as i32 == TX_INVALID as i32 {
                    flen = 0;
                    tx_size = TX_4X4 as i32 as TX_SIZE;
                }
                env.apply_lpf(false, false, y, x, flen, lvl as usize, filter_type);
                y += tx_size_high_unit[tx_size as usize];
            }
            x += x_inc + 1;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn filter_block_plane_opt_chroma_safe(
    env: &mut raw_lpf::LpfPlaneEnv<'_>,
    is_vert: bool,
    mi_row: u32,
    mi_col: u32,
    params_buf: &mut [MaybeUninit<AV1_DEBLOCKING_PARAMETERS>],
    tx_buf: &mut [MaybeUninit<TX_SIZE>],
    plane: i32,
    joint_filter_chroma: bool,
    num_mis_in_lpf_unit_height_log2: i32,
) {
    let scale_horz = env.scale_horz();
    let scale_vert = env.scale_vert();
    let mi_cols = ((env.dst_width() << scale_horz) + MI_SIZE - 1) >> MI_SIZE_LOG2;
    let mi_rows = ((env.dst_height() << scale_vert) + MI_SIZE - 1) >> MI_SIZE_LOG2;
    let plane_mi_rows = (mi_rows + ((1 << scale_vert) >> 1)) >> scale_vert;
    let plane_mi_cols = (mi_cols + ((1 << scale_horz) >> 1)) >> scale_horz;
    let y_range = compute_plane_mi_range(
        plane_mi_rows,
        mi_row >> scale_vert,
        (1 << num_mis_in_lpf_unit_height_log2) >> scale_vert,
    );
    let x_range =
        compute_plane_mi_range(plane_mi_cols, mi_col >> scale_horz, (1 << 5) >> scale_horz);
    let mut meta_arr = [(0u8, 0u8, TX_4X4 as i32 as TX_SIZE); MAX_MIB_SIZE as usize];
    if is_vert {
        let mut y = 0;
        while y < y_range {
            let curr_y = mi_row.wrapping_add((y << scale_vert) as u32);
            let x_end = mi_col.wrapping_add((x_range << scale_horz) as u32);
            let mut min_height = tx_size_high[TX_64X64 as usize];
            set_lpf_parameters_for_line_chroma_safe(
                env,
                params_buf,
                tx_buf,
                &mut meta_arr,
                VERT_EDGE as i32 as EDGE_DIR,
                mi_col,
                curr_y,
                x_end,
                &mut min_height,
                plane,
                joint_filter_chroma,
            );
            let (use_filter_type, y_inc) = select_chroma_filter_type(y, y_range, min_height);
            let mut x = 0;
            while x < x_range {
                let (mut flen, lvl, mut tx_size) = meta_arr[x as usize];
                if tx_size as i32 == TX_INVALID as i32 {
                    flen = 0;
                    tx_size = TX_4X4 as i32 as TX_SIZE;
                }
                if joint_filter_chroma {
                    if flen == 8 || flen == 14 {
                        c_assert!(
                            false,
                            c"0",
                            c"upstream/aom/av1/common/av1_loopfilter.c",
                            1165,
                            c"filter_vert_chroma"
                        );
                    } else {
                        env.apply_lpf(true, false, y, x, flen, lvl as usize, use_filter_type);
                        env.apply_lpf(true, true, y, x, flen, lvl as usize, use_filter_type);
                    }
                } else {
                    env.apply_lpf(true, false, y, x, flen, lvl as usize, use_filter_type);
                }
                x += tx_size_wide_unit[tx_size as usize];
            }
            y += y_inc + 1;
        }
    } else {
        let mut x = 0;
        while x < x_range {
            let curr_x = mi_col.wrapping_add((x << scale_horz) as u32);
            let y_end = mi_row.wrapping_add((y_range << scale_vert) as u32);
            let mut min_width = tx_size_wide[TX_64X64 as usize];
            set_lpf_parameters_for_line_chroma_safe(
                env,
                params_buf,
                tx_buf,
                &mut meta_arr,
                HORZ_EDGE as i32 as EDGE_DIR,
                curr_x,
                mi_row,
                y_end,
                &mut min_width,
                plane,
                joint_filter_chroma,
            );
            let (use_filter_type, x_inc) = select_chroma_filter_type(x, x_range, min_width);
            let mut y = 0;
            while y < y_range {
                let (mut flen, lvl, mut tx_size) = meta_arr[y as usize];
                if tx_size as i32 == TX_INVALID as i32 {
                    flen = 0;
                    tx_size = TX_4X4 as i32 as TX_SIZE;
                }
                if joint_filter_chroma {
                    if flen == 8 || flen == 14 {
                        c_assert!(
                            false,
                            c"0",
                            c"upstream/aom/av1/common/av1_loopfilter.c",
                            1767,
                            c"filter_horz_chroma"
                        );
                    } else {
                        env.apply_lpf(false, false, y, x, flen, lvl as usize, use_filter_type);
                        env.apply_lpf(false, true, y, x, flen, lvl as usize, use_filter_type);
                    }
                } else {
                    env.apply_lpf(false, false, y, x, flen, lvl as usize, use_filter_type);
                }
                y += tx_size_high_unit[tx_size as usize];
            }
            x += x_inc + 1;
        }
    }
}

// ---------------------------------------------------------------------------
// Raw-pointer shims and RTCD dispatch
// ---------------------------------------------------------------------------

// SAFETY: `cm` must point to a valid, exclusively accessible `AV1_COMMON` during frame/codec init.
// Only the disjoint fields `lf_info` (mutable) and `lf` (shared) are projected.
pub unsafe extern "C-unwind" fn av1_loop_filter_init(cm: *mut AV1_COMMON) {
    let lfi = &mut *(&raw mut (*cm).lf_info);
    let sharpness_level = (*(&raw const (*cm).lf)).sharpness_level;
    loop_filter_init_safe(lfi, sharpness_level);
}

// SAFETY: `cm` must point to a valid, exclusively accessible `AV1_COMMON` during frame init.
// Disjoint fields `lf_info` (mutable), `lf` (shared), and `seg` (shared) are projected via raw
// pointers so no overlapping references to `cm` are formed.
pub unsafe extern "C-unwind" fn av1_loop_filter_frame_init(
    cm: *mut AV1_COMMON,
    plane_start: i32,
    plane_end: i32,
) {
    let lfi = &mut *(&raw mut (*cm).lf_info);
    let lf = &*(&raw const (*cm).lf);
    let seg = &*(&raw const (*cm).seg);
    loop_filter_frame_init_safe(lfi, lf, seg, plane_start, plane_end);
}

// SAFETY: `cm` and `xd` (if non-null) must satisfy `LpfPlaneEnv::new` preconditions with
// immutable frame metadata; `plane_ptr` must point to a valid `MACROBLOCKD_PLANE` whose `dst.buf`
// covers the vertical-edge filtering region for `(mi_row, mi_col)` without concurrent writes to
// overlapping pixels.
pub unsafe extern "C-unwind" fn av1_filter_block_plane_vert(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    plane: i32,
    plane_ptr: *const MACROBLOCKD_PLANE,
    mi_row: u32,
    mi_col: u32,
) {
    let mut env = raw_lpf::LpfPlaneEnv::new(cm, xd, plane_ptr, false, mi_row, mi_col);
    filter_block_plane_safe(&mut env, true, plane, mi_row, mi_col);
}

// SAFETY: `cm` and `xd` (if non-null) must provide valid immutable frame metadata; `plane_ptr`
// must be a valid luma `MACROBLOCKD_PLANE` with exclusive access to the filtered region;
// `params_buf` and `tx_buf` must be writable for at least `x_range` entries.
#[allow(clippy::too_many_arguments)]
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
    let mut env = raw_lpf::LpfPlaneEnv::new(cm, xd, plane_ptr, false, mi_row, mi_col);
    let n = compute_plane_mi_range((env.dst_width() + 3) >> 2, mi_col, 1 << 5).max(0) as usize;
    let pb = core::slice::from_raw_parts_mut(params_buf.cast(), n);
    let tb = core::slice::from_raw_parts_mut(tx_buf.cast(), n);
    filter_block_plane_opt_luma_safe(
        &mut env,
        true,
        mi_row,
        mi_col,
        pb,
        tb,
        num_mis_in_lpf_unit_height_log2,
    );
}

// SAFETY: `cm` and `xd` (if non-null) must provide valid immutable frame metadata; `plane_ptr`
// must point to a valid chroma `MACROBLOCKD_PLANE` (and `plane_ptr.add(1)` must also be valid when
// `joint_filter_chroma` is true) with exclusive access to the filtered region; `params_buf` and
// `tx_buf` must be writable for at least `x_range` entries.
#[allow(clippy::too_many_arguments)]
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
    let mut env = raw_lpf::LpfPlaneEnv::new(cm, xd, plane_ptr, joint_filter_chroma, mi_row, mi_col);
    let n = chroma_opt_line_len(&env, true, mi_row, mi_col, num_mis_in_lpf_unit_height_log2);
    let pb = core::slice::from_raw_parts_mut(params_buf.cast(), n);
    let tb = core::slice::from_raw_parts_mut(tx_buf.cast(), n);
    filter_block_plane_opt_chroma_safe(
        &mut env,
        true,
        mi_row,
        mi_col,
        pb,
        tb,
        plane,
        joint_filter_chroma,
        num_mis_in_lpf_unit_height_log2,
    );
}

// SAFETY: `cm` and `xd` (if non-null) must satisfy `LpfPlaneEnv::new` preconditions with
// immutable frame metadata; `plane_ptr` must point to a valid `MACROBLOCKD_PLANE` whose `dst.buf`
// covers the horizontal-edge filtering region for `(mi_row, mi_col)` without concurrent writes to
// overlapping pixels.
pub unsafe extern "C-unwind" fn av1_filter_block_plane_horz(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    plane: i32,
    plane_ptr: *const MACROBLOCKD_PLANE,
    mi_row: u32,
    mi_col: u32,
) {
    let mut env = raw_lpf::LpfPlaneEnv::new(cm, xd, plane_ptr, false, mi_row, mi_col);
    filter_block_plane_safe(&mut env, false, plane, mi_row, mi_col);
}

// SAFETY: `cm` and `xd` (if non-null) must provide valid immutable frame metadata; `plane_ptr`
// must be a valid luma `MACROBLOCKD_PLANE` with exclusive access to the filtered region;
// `params_buf` and `tx_buf` must be writable for at least `y_range` entries.
#[allow(clippy::too_many_arguments)]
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
    let mut env = raw_lpf::LpfPlaneEnv::new(cm, xd, plane_ptr, false, mi_row, mi_col);
    let n = compute_plane_mi_range(
        (env.dst_height() + 3) >> 2,
        mi_row,
        1 << num_mis_in_lpf_unit_height_log2,
    )
    .max(0) as usize;
    let pb = core::slice::from_raw_parts_mut(params_buf.cast(), n);
    let tb = core::slice::from_raw_parts_mut(tx_buf.cast(), n);
    filter_block_plane_opt_luma_safe(
        &mut env,
        false,
        mi_row,
        mi_col,
        pb,
        tb,
        num_mis_in_lpf_unit_height_log2,
    );
}

// SAFETY: `cm` and `xd` (if non-null) must provide valid immutable frame metadata; `plane_ptr`
// must point to a valid chroma `MACROBLOCKD_PLANE` (and `plane_ptr.add(1)` must also be valid when
// `joint_filter_chroma` is true) with exclusive access to the filtered region; `params_buf` and
// `tx_buf` must be writable for at least `y_range` entries.
#[allow(clippy::too_many_arguments)]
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
    let mut env = raw_lpf::LpfPlaneEnv::new(cm, xd, plane_ptr, joint_filter_chroma, mi_row, mi_col);
    let n = chroma_opt_line_len(&env, false, mi_row, mi_col, num_mis_in_lpf_unit_height_log2);
    let pb = core::slice::from_raw_parts_mut(params_buf.cast(), n);
    let tb = core::slice::from_raw_parts_mut(tx_buf.cast(), n);
    filter_block_plane_opt_chroma_safe(
        &mut env,
        false,
        mi_row,
        mi_col,
        pb,
        tb,
        plane,
        joint_filter_chroma,
        num_mis_in_lpf_unit_height_log2,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aom_dsp::aom_dsp_rtcd::aom_dsp_rtcd;

    #[test]
    fn loop_filter_init_and_frame_init_populate_thresholds_and_levels() {
        // SAFETY: zero-initialized boxed POD `AV1_COMMON`.
        let mut cm: Box<AV1_COMMON> = unsafe { Box::new(core::mem::zeroed()) };
        cm.lf.sharpness_level = 3;
        cm.lf.filter_level = [20, 24];
        cm.lf.filter_level_u = 16;
        cm.lf.filter_level_v = 12;
        cm.lf.mode_ref_delta_enabled = 1;
        cm.lf.ref_deltas[INTRA_FRAME as usize] = 2;
        cm.lf.ref_deltas[LAST_FRAME as usize] = -1;
        cm.lf.mode_deltas[0] = 1;
        cm.lf.mode_deltas[1] = -2;
        cm.seg.enabled = 1;
        cm.seg.feature_mask[1] = 1 << (SEG_LVL_ALT_LF_Y_V as i32);
        cm.seg.feature_data[1][SEG_LVL_ALT_LF_Y_V as usize] = 6;

        // SAFETY: `cm` is exclusively owned and initialized.
        unsafe {
            av1_loop_filter_init(&raw mut *cm);
            av1_loop_filter_frame_init(&raw mut *cm, 0, 3);
        }

        // Sharpness 3 caps `lim` at `9 - 3 = 6`.
        assert_eq!(cm.lf_info.lfthr[20].lim[0], 6);
        assert_eq!(cm.lf_info.lfthr[20].mblim[0], (2 * (20 + 2) + 6) as u8);
        assert_eq!(cm.lf_info.lfthr[20].hev_thr[0], (20 >> 4) as u8);

        // Segment 0 luma vert intra = 20 + 2 * 1 = 22.
        assert_eq!(cm.lf_info.lvl[0][0][0][INTRA_FRAME as usize][0], 22);
        // Segment 1 luma vert has +6 alt-LF -> base 26, intra = 28.
        assert_eq!(cm.lf_info.lvl[0][1][0][INTRA_FRAME as usize][0], 28);
        // Segment 0 luma vert LAST_FRAME mode 1 = 20 - 1 - 2 = 17.
        assert_eq!(cm.lf_info.lvl[0][0][0][LAST_FRAME as usize][1], 17);
        // Chroma U plane populated.
        assert_eq!(cm.lf_info.lvl[1][0][0][INTRA_FRAME as usize][0], 18);
    }

    #[test]
    fn filter_block_plane_vert_and_horz_smooth_step_edge_and_negative_stride() {
        aom_dsp_rtcd();
        // SAFETY: zero-initialized boxed POD structs.
        let mut cm: Box<AV1_COMMON> = unsafe { Box::new(core::mem::zeroed()) };
        let mut seq: Box<SequenceHeader> = unsafe { Box::new(core::mem::zeroed()) };
        seq.bit_depth = AOM_BITS_8;
        seq.use_highbitdepth = 0;
        cm.seq_params = &raw mut *seq;
        cm.lf.filter_level = [30, 30];
        cm.mi_params.mi_rows = 4;
        cm.mi_params.mi_cols = 4;
        cm.mi_params.mi_stride = 4;

        let mut mbmi_left: MB_MODE_INFO = unsafe { core::mem::zeroed() };
        mbmi_left.bsize = BLOCK_8X8 as BLOCK_SIZE;
        mbmi_left.tx_size = TX_8X8 as TX_SIZE;
        mbmi_left.ref_frame[0] = INTRA_FRAME as MV_REFERENCE_FRAME;
        let mut mbmi_right: MB_MODE_INFO = mbmi_left;

        let mut grid = [core::ptr::null_mut::<MB_MODE_INFO>(); 16];
        for r in 0..4 {
            for c in 0..4 {
                grid[r * 4 + c] = if c < 2 {
                    &raw mut mbmi_left
                } else {
                    &raw mut mbmi_right
                };
            }
        }
        cm.mi_params.mi_grid_base = grid.as_mut_ptr();

        // SAFETY: `cm` is exclusively owned.
        unsafe {
            av1_loop_filter_init(&raw mut *cm);
            av1_loop_filter_frame_init(&raw mut *cm, 0, 1);
        }

        // 16x16 luma image with a mild step edge at column 8 (left=100, right=116)
        // and horizontal step at row 8 (top=+0, bottom=+12).
        const STRIDE: usize = 24;
        let mut buf_pos = [0u8; 16 * STRIDE];
        let mut buf_neg = [0u8; 16 * STRIDE];
        for r in 0..16 {
            for c in 0..16 {
                let v = (100 + if c >= 8 { 16 } else { 0 } + if r >= 8 { 12 } else { 0 }) as u8;
                buf_pos[r * STRIDE + c] = v;
                buf_neg[(15 - r) * STRIDE + c] = v;
            }
        }

        let mut plane_pos: MACROBLOCKD_PLANE = unsafe { core::mem::zeroed() };
        plane_pos.dst.buf = buf_pos.as_mut_ptr();
        plane_pos.dst.stride = STRIDE as i32;
        plane_pos.dst.width = 16;
        plane_pos.dst.height = 16;

        let mut plane_neg: MACROBLOCKD_PLANE = unsafe { core::mem::zeroed() };
        // SAFETY: starts at row 15 with negative stride `-STRIDE`.
        plane_neg.dst.buf = unsafe { buf_neg.as_mut_ptr().add(15 * STRIDE) };
        plane_neg.dst.stride = -(STRIDE as i32);
        plane_neg.dst.width = 16;
        plane_neg.dst.height = 16;

        // SAFETY: `cm`, `plane_pos`, and `plane_neg` point to valid initialized 16x16 buffers
        // and 4x4 MI grids.
        unsafe {
            av1_filter_block_plane_vert(
                &raw const *cm,
                core::ptr::null(),
                0,
                &raw const plane_pos,
                0,
                0,
            );
            av1_filter_block_plane_vert(
                &raw const *cm,
                core::ptr::null(),
                0,
                &raw const plane_neg,
                0,
                0,
            );
            av1_filter_block_plane_horz(
                &raw const *cm,
                core::ptr::null(),
                0,
                &raw const plane_pos,
                0,
                0,
            );
            av1_filter_block_plane_horz(
                &raw const *cm,
                core::ptr::null(),
                0,
                &raw const plane_neg,
                0,
                0,
            );
        }

        // Edge pixels at column 7/8 and row 7/8 must be smoothed, and positive vs negative stride
        // must produce bit-identical row-reversed outputs.
        assert!(buf_pos[2 * STRIDE + 7] > 100);
        assert!(buf_pos[2 * STRIDE + 8] < 116);
        assert!(buf_pos[7 * STRIDE + 2] > 100);
        assert!(buf_pos[8 * STRIDE + 2] < 112);
        for r in 0..16 {
            assert_eq!(
                &buf_pos[r * STRIDE..r * STRIDE + 16],
                &buf_neg[(15 - r) * STRIDE..(15 - r) * STRIDE + 16],
                "row={r}"
            );
        }
    }

    #[test]
    #[should_panic]
    fn lpf_plane_env_rejects_oob_mi_lookup() {
        // SAFETY: `AV1_COMMON`, `SequenceHeader`, and `MACROBLOCKD_PLANE` are POD.
        let mut cm: Box<AV1_COMMON> = unsafe { Box::new_zeroed().assume_init() };
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        seq.bit_depth = AOM_BITS_8;
        cm.seq_params = &raw mut seq;
        cm.mi_params.mi_rows = 4;
        cm.mi_params.mi_cols = 4;
        cm.mi_params.mi_stride = 4;
        let mut grid = [core::ptr::null_mut::<MB_MODE_INFO>(); 16];
        cm.mi_params.mi_grid_base = grid.as_mut_ptr();
        let mut plane: MACROBLOCKD_PLANE = unsafe { core::mem::zeroed() };
        plane.dst.width = 16;
        plane.dst.height = 16;
        // SAFETY: `cm` and `plane` point to initialized test structs.
        let env = unsafe {
            raw_lpf::LpfPlaneEnv::new(
                &raw const *cm,
                core::ptr::null(),
                &raw const plane,
                false,
                0,
                0,
            )
        };
        // Exact boundary `mi_row == mi_rows` must panic (strict `< mi_rows`).
        let _ = env.get_mi(4, 0);
    }

    #[test]
    #[should_panic]
    fn lpf_plane_env_rejects_oob_apply_lpf() {
        aom_dsp_rtcd();
        // SAFETY: `AV1_COMMON`, `SequenceHeader`, and `MACROBLOCKD_PLANE` are POD.
        let mut cm: Box<AV1_COMMON> = unsafe { Box::new_zeroed().assume_init() };
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        seq.bit_depth = AOM_BITS_8;
        cm.seq_params = &raw mut seq;
        cm.mi_params.mi_rows = 4;
        cm.mi_params.mi_cols = 4;
        cm.mi_params.mi_stride = 4;
        let mut grid = [core::ptr::null_mut::<MB_MODE_INFO>(); 16];
        cm.mi_params.mi_grid_base = grid.as_mut_ptr();
        let mut buf = [0u8; 16 * 16];
        let mut plane: MACROBLOCKD_PLANE = unsafe { core::mem::zeroed() };
        plane.dst.buf = buf.as_mut_ptr();
        plane.dst.stride = 16;
        plane.dst.width = 16;
        plane.dst.height = 16;
        // SAFETY: `cm` and `plane` point to initialized test structs.
        let mut env = unsafe {
            raw_lpf::LpfPlaneEnv::new(
                &raw const *cm,
                core::ptr::null(),
                &raw const plane,
                false,
                0,
                0,
            )
        };
        // `y = 3` with `USE_DUAL` (`span = 2`) exceeds `y_mi_limit = 4`.
        env.apply_lpf(true, false, 3, 2, 4, 10, USE_DUAL as USE_FILTER_TYPE);
    }

    #[test]
    #[should_panic]
    fn lpf_plane_env_rejects_i32_max_wraparound_in_apply_lpf() {
        aom_dsp_rtcd();
        // SAFETY: `AV1_COMMON`, `SequenceHeader`, and `MACROBLOCKD_PLANE` are POD.
        let mut cm: Box<AV1_COMMON> = unsafe { Box::new_zeroed().assume_init() };
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        seq.bit_depth = AOM_BITS_8;
        cm.seq_params = &raw mut seq;
        cm.mi_params.mi_rows = 4;
        cm.mi_params.mi_cols = 4;
        cm.mi_params.mi_stride = 4;
        let mut grid = [core::ptr::null_mut::<MB_MODE_INFO>(); 16];
        cm.mi_params.mi_grid_base = grid.as_mut_ptr();
        let mut buf = [0u8; 16 * 16];
        let mut plane: MACROBLOCKD_PLANE = unsafe { core::mem::zeroed() };
        plane.dst.buf = buf.as_mut_ptr();
        plane.dst.stride = 16;
        plane.dst.width = 16;
        plane.dst.height = 16;
        // SAFETY: `cm` and `plane` point to initialized test structs.
        let mut env = unsafe {
            raw_lpf::LpfPlaneEnv::new(
                &raw const *cm,
                core::ptr::null(),
                &raw const plane,
                false,
                0,
                0,
            )
        };
        // `y = i32::MAX` must not wrap `y + span` negative in release (`overflow-checks = false`).
        env.apply_lpf(true, false, i32::MAX, 2, 4, 10, USE_DUAL as USE_FILTER_TYPE);
    }
}
