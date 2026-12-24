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

// Ported from upstream/aom/av1/encoder/aq_complexity.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::common::quant_common::av1_ac_quant_QTX;
use crate::av1::common::seg_common::{
    av1_clearall_segfeatures, av1_enable_segfeature, av1_set_segdata,
};
use crate::av1::encoder::aq_variance::av1_log_block_var;
use crate::av1::encoder::encodeframe::av1_setup_src_planes;
use crate::av1::encoder::ratectrl::av1_compute_qdelta_by_rate;
use crate::av1::encoder::segmentation::{
    av1_disable_segfeature, av1_disable_segmentation, av1_enable_segmentation,
};
use crate::av1::encoder::types::*;
use crate::platform::libm::exp;
use crate::types::*;
use libc::memset;

static mi_size_wide: [u8; 22] = [
    1, 1, 2, 2, 2, 4, 4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 1, 4, 2, 8, 4, 16,
];
static mi_size_high: [u8; 22] = [
    1, 2, 1, 2, 4, 2, 4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 4, 1, 8, 2, 16, 4,
];
#[inline]
unsafe extern "C-unwind" fn set_segment_id(
    mut segment_ids: *mut u8,
    mi_offset: i32,
    x_mis: i32,
    y_mis: i32,
    mi_stride: i32,
    segment_id: u8,
) {
    segment_ids = segment_ids.offset(mi_offset as isize);
    let mut y: i32 = 0;
    while y < y_mis {
        memset(
            &raw mut *segment_ids.offset((y * mi_stride) as isize) as *mut u8
                as *mut core::ffi::c_void,
            segment_id as i32,
            (x_mis as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
        );
        y += 1;
    }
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
unsafe extern "C-unwind" fn is_stat_consumption_stage_twopass(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).oxcf.pass as u32 >= AOM_RC_SECOND_PASS as i32 as u32) as i32;
}
pub const AQ_C_SEGMENTS: i32 = 5;
pub const DEFAULT_AQ2_SEG: i32 = 3;
static aq_c_q_adj_factor: [[f64; 5]; 3] = [
    [1.75f64, 1.25f64, 1.05f64, 1.00f64, 0.90f64],
    [2.00f64, 1.50f64, 1.15f64, 1.00f64, 0.85f64],
    [2.50f64, 1.75f64, 1.25f64, 1.00f64, 0.80f64],
];
static aq_c_transitions: [[f64; 5]; 3] = [
    [0.15f64, 0.30f64, 0.55f64, 2.00f64, 100.0f64],
    [0.20f64, 0.40f64, 0.65f64, 2.00f64, 100.0f64],
    [0.25f64, 0.50f64, 0.75f64, 2.00f64, 100.0f64],
];
static aq_c_var_thresholds: [[f64; 5]; 3] = [
    [-4.0f64, -3.0f64, -2.0f64, 100.00f64, 100.0f64],
    [-3.5f64, -2.5f64, -1.5f64, 100.00f64, 100.0f64],
    [-3.0f64, -2.0f64, -1.0f64, 100.00f64, 100.0f64],
];
unsafe extern "C-unwind" fn get_aq_c_strength(q_index: i32, bit_depth: aom_bit_depth_t) -> i32 {
    let base_quant: i32 = av1_ac_quant_QTX(q_index, 0, bit_depth) as i32 / 4;
    return (base_quant > 10) as i32 + (base_quant > 25) as i32;
}
unsafe extern "C-unwind" fn is_frame_aq_enabled(cpi: *const AV1_COMP) -> bool {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let refresh_frame: *const RefreshFrameInfo = &(*cpi).refresh_frame;
    return frame_is_intra_only(cm) != 0
        || (*cm).features.error_resilient_mode as i32 != 0
        || (*refresh_frame).alt_ref_frame as i32 != 0
        || (*refresh_frame).golden_frame as i32 != 0 && (*cpi).rc.is_src_frame_alt_ref == 0;
}
unsafe extern "C-unwind" fn is_sb_aq_enabled(cpi: *const AV1_COMP) -> bool {
    return (*cpi).rc.sb64_target_rate >= 256;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_setup_in_frame_q_adj"
)]
pub unsafe extern "C-unwind" fn av1_setup_in_frame_q_adj(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let base_qindex: i32 = (*cm).quant_params.base_qindex;
    let seg: *mut segmentation = &raw mut (*cm).seg;
    let resolution_change: i32 = (!((*cm).prev_frame).is_null()
        && ((*cm).width != (*(*cm).prev_frame).width || (*cm).height != (*(*cm).prev_frame).height))
        as i32;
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
    if is_frame_aq_enabled(cpi) {
        let mut segment: i32 = 0;
        let aq_strength: i32 = get_aq_c_strength(base_qindex, (*(*cm).seq_params).bit_depth) as i32;
        memset(
            (*cpi).enc_seg.map as *mut core::ffi::c_void,
            DEFAULT_AQ2_SEG,
            ((*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols) as usize,
        );
        av1_clearall_segfeatures(seg);
        if !is_sb_aq_enabled(cpi) {
            av1_disable_segmentation(seg);
            return;
        }
        av1_enable_segmentation(seg);
        av1_disable_segfeature(
            seg,
            DEFAULT_AQ2_SEG,
            SEG_LVL_ALT_Q as i32 as SEG_LVL_FEATURES,
        );
        segment = 0;
        while segment < AQ_C_SEGMENTS {
            let mut qindex_delta: i32 = 0;
            if !(segment == DEFAULT_AQ2_SEG) {
                qindex_delta = av1_compute_qdelta_by_rate(
                    cpi,
                    (*cm).current_frame.frame_type,
                    base_qindex,
                    aq_c_q_adj_factor[aq_strength as usize][segment as usize],
                );
                if base_qindex != 0 && base_qindex + qindex_delta == 0 {
                    qindex_delta = -base_qindex + 1;
                }
                if base_qindex + qindex_delta > 0 {
                    av1_enable_segfeature(seg, segment, SEG_LVL_ALT_Q as i32 as SEG_LVL_FEATURES);
                    av1_set_segdata(
                        seg,
                        segment,
                        SEG_LVL_ALT_Q as i32 as SEG_LVL_FEATURES,
                        qindex_delta,
                    );
                }
            }
            segment += 1;
        }
    }
}
pub const DEFAULT_LV_THRESH: f64 = 10.0f64;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_caq_select_segment"
)]
pub unsafe extern "C-unwind" fn av1_caq_select_segment(
    cpi: *const AV1_COMP,
    mb: *mut MACROBLOCK,
    bs: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    projected_rate: i32,
) {
    if !is_frame_aq_enabled(cpi) || !is_sb_aq_enabled(cpi) {
        return;
    }
    let cm: *const AV1_COMMON = &(*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mi_offset: i32 = mi_row * (*cm).mi_params.mi_cols + mi_col;
    let xmis: i32 = if (*cm).mi_params.mi_cols - mi_col < mi_size_wide[bs as usize] as i32 {
        (*cm).mi_params.mi_cols - mi_col
    } else {
        mi_size_wide[bs as usize] as i32
    };
    let ymis: i32 = if (*cm).mi_params.mi_rows - mi_row < mi_size_high[bs as usize] as i32 {
        (*cm).mi_params.mi_rows - mi_row
    } else {
        mi_size_high[bs as usize] as i32
    };
    let mut i: i32 = 0;
    let mut segment: u8 = 0;
    let num: i64 = (((*cpi).rc.sb64_target_rate * xmis * ymis) as i64) << AV1_PROB_COST_SHIFT;
    let denom: i32 = (*(*cm).seq_params).mib_size * (*(*cm).seq_params).mib_size;
    let target_rate: i32 = (num / denom as i64) as i32;
    let mut logvar: f64 = 0.;
    let mut low_var_thresh: f64 = 0.;
    let aq_strength: i32 = get_aq_c_strength(
        (*cm).quant_params.base_qindex,
        (*(*cm).seq_params).bit_depth,
    ) as i32;
    low_var_thresh = if is_stat_consumption_stage_twopass(cpi) != 0 {
        if exp((*cpi).twopass_frame.mb_av_energy) > 8.0f64 {
            exp((*cpi).twopass_frame.mb_av_energy)
        } else {
            8.0f64
        }
    } else {
        DEFAULT_LV_THRESH
    };
    av1_setup_src_planes(
        mb as *mut macroblock,
        (*cpi).source,
        mi_row,
        mi_col,
        num_planes,
        bs,
    );
    logvar = av1_log_block_var(cpi, mb, bs) as f64;
    segment = (AQ_C_SEGMENTS - 1) as u8;
    i = 0;
    while i < AQ_C_SEGMENTS {
        if (projected_rate as f64)
            < target_rate as f64 * aq_c_transitions[aq_strength as usize][i as usize]
            && logvar < low_var_thresh + aq_c_var_thresholds[aq_strength as usize][i as usize]
        {
            segment = i as u8;
            break;
        } else {
            i += 1;
        }
    }
    let mi_stride: i32 = (*cm).mi_params.mi_cols;
    set_segment_id(
        (*cpi).enc_seg.map,
        mi_offset,
        xmis,
        ymis,
        mi_stride,
        segment as u8,
    );
}
