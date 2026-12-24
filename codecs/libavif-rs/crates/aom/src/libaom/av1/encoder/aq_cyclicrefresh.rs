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

// Ported from upstream/aom/av1/encoder/aq_cyclicrefresh.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::av1::common::seg_common::{
    av1_clearall_segfeatures, av1_enable_segfeature, av1_set_segdata,
};
use crate::av1::encoder::ratectrl::{
    av1_compute_qdelta_by_rate, av1_convert_qindex_to_q, av1_estimate_bits_at_q, av1_rc_bits_per_mb,
};
use crate::av1::encoder::rd::av1_compute_rd_mult;
use crate::av1::encoder::segmentation::{
    av1_disable_segfeature, av1_disable_segmentation, av1_enable_segmentation,
};
use crate::av1::encoder::types::*;
use crate::platform::libm::round;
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
unsafe extern "C-unwind" fn is_intrabc_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (*mbmi).use_intrabc() as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_inter_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_intrabc_block(mbmi) != 0 || (*mbmi).ref_frame[0] as i32 > INTRA_FRAME as i32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn has_second_ref(mbmi: *const MB_MODE_INFO) -> i32 {
    return ((*mbmi).ref_frame[1] as i32 > INTRA_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_segment_id(
    mi_params: *const CommonModeInfoParams,
    segment_ids: *const u8,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> u8 {
    let mi_offset: i32 = mi_row * (*mi_params).mi_cols + mi_col;
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    let xmis: i32 = if (*mi_params).mi_cols - mi_col < bw {
        (*mi_params).mi_cols - mi_col
    } else {
        bw
    };
    let ymis: i32 = if (*mi_params).mi_rows - mi_row < bh {
        (*mi_params).mi_rows - mi_row
    } else {
        bh
    };
    let seg_stride: i32 = (*mi_params).mi_cols;
    let mut segment_id: u8 = MAX_SEGMENTS as u8;
    let mut y: i32 = 0;
    while y < ymis {
        let mut x: i32 = 0;
        while x < xmis {
            segment_id = (if (segment_id as i32)
                < *segment_ids.offset((mi_offset + y * seg_stride + x) as isize) as i32
            {
                segment_id as i32
            } else {
                *segment_ids.offset((mi_offset + y * seg_stride + x) as isize) as i32
            }) as u8;
            x += 1;
        }
        y += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !((segment_id as i32) < 8) {
        crate::platform::ferrisma_assert_fail(
            b"segment_id < MAX_SEGMENTS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.h\0" as *const u8 as *const core::ffi::c_char,
            44 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"get_segment_id\0"))
                .as_ptr(),
        );
    } else {
    };
    return segment_id;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_spatial_seg_pred(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    cdf_index: *mut i32,
    skip_over4x4: i32,
) -> u8 {
    let step_size: i32 = if skip_over4x4 != 0 { 2 } else { 1 };
    let mut prev_ul: u8 = (u8::MAX as i32) as u8;
    let mut prev_l: u8 = (u8::MAX as i32) as u8;
    let mut prev_u: u8 = (u8::MAX as i32) as u8;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    let seg_map: *const u8 = (*(*cm).cur_frame).seg_map;
    if (*xd).up_available as i32 != 0 && (*xd).left_available as i32 != 0 {
        prev_ul = get_segment_id(
            mi_params,
            seg_map,
            BLOCK_4X4,
            mi_row - step_size,
            mi_col - step_size,
        );
    }
    if (*xd).up_available {
        prev_u = get_segment_id(
            mi_params,
            seg_map,
            BLOCK_4X4,
            mi_row - step_size,
            mi_col - 0,
        );
    }
    if (*xd).left_available {
        prev_l = get_segment_id(
            mi_params,
            seg_map,
            BLOCK_4X4,
            mi_row - 0,
            mi_col - step_size,
        );
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(!(prev_ul as i32 != 255) || prev_u as i32 != 255 && prev_l as i32 != 255)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(prev_ul != UINT8_MAX, prev_u != UINT8_MAX && prev_l != UINT8_MAX)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.h\0" as *const u8 as *const core::ffi::c_char,
            73 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_spatial_seg_pred\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if prev_ul as i32 == (u8::MAX as i32) {
        *cdf_index = 0;
    } else if prev_ul as i32 == prev_u as i32 && prev_ul as i32 == prev_l as i32 {
        *cdf_index = 2;
    } else if prev_ul as i32 == prev_u as i32
        || prev_ul as i32 == prev_l as i32
        || prev_u as i32 == prev_l as i32
    {
        *cdf_index = 1;
    } else {
        *cdf_index = 0;
    }
    if prev_u as i32 == (u8::MAX as i32) {
        return (if prev_l as i32 == (u8::MAX as i32) {
            0
        } else {
            prev_l as i32
        }) as u8;
    }
    if prev_l as i32 == (u8::MAX as i32) {
        return prev_u;
    }
    return (if prev_ul as i32 == prev_u as i32 {
        prev_u as i32
    } else {
        prev_l as i32
    }) as u8;
}
#[inline]
extern "C-unwind" fn cyclic_refresh_segment_id_boosted(segment_id: i32) -> i32 {
    return (segment_id == CR_SEGMENT_ID_BOOST1 || segment_id == CR_SEGMENT_ID_BOOST2) as i32;
}
#[inline]
extern "C-unwind" fn cyclic_refresh_segment_id(segment_id: i32) -> i32 {
    if segment_id == CR_SEGMENT_ID_BOOST1 {
        return CR_SEGMENT_ID_BOOST1;
    } else if segment_id == CR_SEGMENT_ID_BOOST2 {
        return CR_SEGMENT_ID_BOOST2;
    } else {
        return CR_SEGMENT_ID_BASE;
    };
}
#[inline]
unsafe extern "C-unwind" fn is_lossless_requested(rc_cfg: *const RateControlCfg) -> i32 {
    return ((*rc_cfg).best_allowed_q == 0 && (*rc_cfg).worst_allowed_q == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_consumption_stage_twopass(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).oxcf.pass as u32 >= AOM_RC_SECOND_PASS as i32 as u32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_stat_consumption_stage(cpi: *const AV1_COMP) -> i32 {
    return (is_stat_consumption_stage_twopass(cpi) != 0
        || (*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
            && (*cpi).compressor_stage as i32 == ENCODE_STAGE as i32
            && (*(*cpi).ppi).lap_enabled != 0
            && (*cpi).oxcf.mode as i32 != REALTIME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_one_pass_rt_lag_params(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
        && (*cpi).oxcf.gf_cfg.lag_in_frames > 0
        && (*cpi).oxcf.mode as i32 == REALTIME as i32) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cyclic_refresh_alloc"
)]
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_alloc(
    mi_rows: i32,
    mi_cols: i32,
) -> *mut CYCLIC_REFRESH {
    let cr: *mut CYCLIC_REFRESH = aom_calloc(
        1 as usize,
        ::core::mem::size_of::<CYCLIC_REFRESH>() as usize,
    ) as *mut CYCLIC_REFRESH;
    if cr.is_null() {
        return 0 as *mut CYCLIC_REFRESH;
    }
    (*cr).map = aom_calloc(
        (mi_rows * mi_cols) as usize,
        ::core::mem::size_of::<i8>() as usize,
    ) as *mut i8;
    (*cr).counter_encode_maxq_scene_change = 0;
    (*cr).percent_refresh_adjustment = 5;
    (*cr).rate_ratio_qdelta_adjustment = 0.25f64;
    if ((*cr).map).is_null() {
        av1_cyclic_refresh_free(cr);
        return 0 as *mut CYCLIC_REFRESH;
    }
    return cr;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cyclic_refresh_free"
)]
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_free(cr: *mut CYCLIC_REFRESH) {
    if !cr.is_null() {
        aom_free((*cr).map as *mut core::ffi::c_void);
        aom_free(cr as *mut core::ffi::c_void);
    }
}
unsafe extern "C-unwind" fn candidate_refresh_aq(
    cr: *const CYCLIC_REFRESH,
    mbmi: *const MB_MODE_INFO,
    rate: i64,
    dist: i64,
    bsize: BLOCK_SIZE,
    noise_level: i32,
) -> i32 {
    let mv: MV = (*mbmi).mv[0].as_mv;
    let is_compound: i32 = has_second_ref(mbmi);
    if is_compound == 0
        && dist > (*cr).thresh_dist_sb
        && (mv.row as i32 > (*cr).motion_thresh as i32
            || (mv.row as i32) < -((*cr).motion_thresh as i32)
            || mv.col as i32 > (*cr).motion_thresh as i32
            || (mv.col as i32) < -((*cr).motion_thresh as i32)
            || is_inter_block(mbmi) == 0)
    {
        return CR_SEGMENT_ID_BASE;
    } else if is_compound != 0 && noise_level < kMedium as i32
        || bsize as i32 >= BLOCK_16X16 as i32
            && rate < (*cr).thresh_rate_sb
            && is_inter_block(mbmi) != 0
            && (*mbmi).mv[0].as_int == 0 as u32
            && (*cr).rate_boost_fac > 10
    {
        return CR_SEGMENT_ID_BOOST2;
    } else {
        return CR_SEGMENT_ID_BOOST1;
    };
}
unsafe extern "C-unwind" fn compute_deltaq(cpi: *const AV1_COMP, q: i32, rate_factor: f64) -> i32 {
    let cr: *const CYCLIC_REFRESH = (*cpi).cyclic_refresh;
    let mut deltaq: i32 = av1_compute_qdelta_by_rate(
        cpi as *const AV1_COMP,
        (*cpi).common.current_frame.frame_type,
        q,
        rate_factor,
    );
    if -deltaq > (*cr).max_qdelta_perc * q / 100 {
        deltaq = -(*cr).max_qdelta_perc * q / 100;
    }
    return deltaq;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cyclic_refresh_estimate_bits_at_q"
)]
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_estimate_bits_at_q(
    cpi: *const AV1_COMP,
    correction_factor: f64,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let base_qindex: i32 = (*cm).quant_params.base_qindex;
    let cr: *const CYCLIC_REFRESH = (*cpi).cyclic_refresh;
    let mbs: i32 = (*cm).mi_params.MBs;
    let num4x4bl: i32 = mbs << 4;
    let mut weight_segment1: f64 = (*cr).actual_num_seg1_blocks as f64 / num4x4bl as f64;
    let mut weight_segment2: f64 = (*cr).actual_num_seg2_blocks as f64 / num4x4bl as f64;
    if (*cpi).rc.rtc_external_ratectrl != 0 {
        weight_segment1 =
            ((*cr).percent_refresh * (*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols / 100)
                as f64
                / num4x4bl as f64;
        weight_segment2 = 0 as f64;
    }
    let estimated_bits: i32 = round(
        (1.0f64 - weight_segment1 - weight_segment2)
            * av1_estimate_bits_at_q(cpi as *const AV1_COMP, base_qindex, correction_factor) as f64
            + weight_segment1
                * av1_estimate_bits_at_q(
                    cpi as *const AV1_COMP,
                    base_qindex + (*cr).qindex_delta[1],
                    correction_factor,
                ) as f64
            + weight_segment2
                * av1_estimate_bits_at_q(
                    cpi as *const AV1_COMP,
                    base_qindex + (*cr).qindex_delta[2],
                    correction_factor,
                ) as f64,
    ) as i32;
    return estimated_bits;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cyclic_refresh_rc_bits_per_mb"
)]
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_rc_bits_per_mb(
    cpi: *const AV1_COMP,
    i: i32,
    correction_factor: f64,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let cr: *mut CYCLIC_REFRESH = (*cpi).cyclic_refresh;
    let mut bits_per_mb: i32 = 0;
    let num4x4bl: i32 = (*cm).mi_params.MBs << 4;
    let mut weight_segment: f64 =
        ((*cr).target_num_seg_blocks + (*cr).actual_num_seg1_blocks + (*cr).actual_num_seg2_blocks
            >> 1) as f64
            / num4x4bl as f64;
    if (*cpi).rc.rtc_external_ratectrl != 0 {
        weight_segment = ((*cr).target_num_seg_blocks
            + (*cr).percent_refresh * (*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols / 100
            >> 1) as f64
            / num4x4bl as f64;
    }
    let deltaq: i32 = compute_deltaq(cpi, i, (*cr).rate_ratio_qdelta);
    let accurate_estimate: i32 = (*cpi).sf.hl_sf.accurate_bit_estimate;
    bits_per_mb = round(
        (1.0f64 - weight_segment)
            * av1_rc_bits_per_mb(
                cpi as *const AV1_COMP,
                (*cm).current_frame.frame_type,
                i,
                correction_factor,
                accurate_estimate,
            ) as f64
            + weight_segment
                * av1_rc_bits_per_mb(
                    cpi as *const AV1_COMP,
                    (*cm).current_frame.frame_type,
                    i + deltaq,
                    correction_factor,
                    accurate_estimate,
                ) as f64,
    ) as i32;
    return bits_per_mb;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cyclic_reset_segment_skip"
)]
pub unsafe extern "C-unwind" fn av1_cyclic_reset_segment_skip(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    dry_run: RUN_TYPE,
) {
    let mut cdf_num: i32 = 0;
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let prev_segment_id: i32 = (*mbmi).segment_id() as i32;
    let cr: *mut CYCLIC_REFRESH = (*cpi).cyclic_refresh;
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    let xmis: i32 = if (*cm).mi_params.mi_cols - mi_col < bw {
        (*cm).mi_params.mi_cols - mi_col
    } else {
        bw
    };
    let ymis: i32 = if (*cm).mi_params.mi_rows - mi_row < bh {
        (*cm).mi_params.mi_rows - mi_row
    } else {
        bh
    };
    if cfg!(debug_assertions) as i32 != 0 && (*cm).seg.enabled == 0 {
        crate::platform::ferrisma_assert_fail(
            b"cm->seg.enabled\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/aq_cyclicrefresh.c\0" as *const u8
                as *const core::ffi::c_char,
            166 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"av1_cyclic_reset_segment_skip\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*cr).skip_over4x4 == 0 && (*cpi).roi.reference_enabled == 0 {
        (*mbmi).set_segment_id(av1_get_spatial_seg_pred(
            cm,
            xd,
            &raw mut cdf_num,
            (*cr).skip_over4x4,
        ) as u8);
        if prev_segment_id != (*mbmi).segment_id() as i32 {
            let block_index: i32 = mi_row * (*cm).mi_params.mi_cols + mi_col;
            let mi_stride: i32 = (*cm).mi_params.mi_cols;
            let segment_id: u8 = (*mbmi).segment_id();
            let mut mi_y: i32 = 0;
            while mi_y < ymis {
                let map_offset: i32 = block_index + mi_y * mi_stride;
                memset(
                    &raw mut *((*cr).map).offset(map_offset as isize) as *mut i8
                        as *mut core::ffi::c_void,
                    0,
                    xmis as usize,
                );
                memset(
                    &raw mut *((*cpi).enc_seg.map).offset(map_offset as isize) as *mut u8
                        as *mut core::ffi::c_void,
                    segment_id as i32,
                    xmis as usize,
                );
                memset(
                    &raw mut *((*(*cm).cur_frame).seg_map).offset(map_offset as isize) as *mut u8
                        as *mut core::ffi::c_void,
                    segment_id as i32,
                    xmis as usize,
                );
                mi_y += 1;
            }
        }
    }
    if dry_run == 0 {
        if cyclic_refresh_segment_id(prev_segment_id) == CR_SEGMENT_ID_BOOST1 {
            (*x).actual_num_seg1_blocks -= xmis * ymis;
        } else if cyclic_refresh_segment_id(prev_segment_id) == CR_SEGMENT_ID_BOOST2 {
            (*x).actual_num_seg2_blocks -= xmis * ymis;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cyclic_refresh_update_segment"
)]
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_update_segment(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    rate: i64,
    dist: i64,
    skip: i32,
    dry_run: RUN_TYPE,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let cr: *mut CYCLIC_REFRESH = (*cpi).cyclic_refresh;
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    let xmis: i32 = if (*cm).mi_params.mi_cols - mi_col < bw {
        (*cm).mi_params.mi_cols - mi_col
    } else {
        bw
    };
    let ymis: i32 = if (*cm).mi_params.mi_rows - mi_row < bh {
        (*cm).mi_params.mi_rows - mi_row
    } else {
        bh
    };
    let block_index: i32 = mi_row * (*cm).mi_params.mi_cols + mi_col;
    let mut noise_level: i32 = 0;
    if (*cpi).noise_estimate.enabled != 0 {
        noise_level = (*cpi).noise_estimate.level as i32;
    }
    let refresh_this_block: i32 =
        candidate_refresh_aq(cr, mbmi, rate, dist, bsize, noise_level) as i32;
    let sh: i32 = if (*(*cpi).cyclic_refresh).skip_over4x4 != 0 {
        2
    } else {
        1
    };
    let mut new_map_value: i32 = *((*cr).map).offset(block_index as isize) as i32;
    if cyclic_refresh_segment_id_boosted((*mbmi).segment_id() as i32) != 0 {
        (*mbmi).set_segment_id(refresh_this_block as u8 as u8);
        if skip != 0 {
            (*mbmi).set_segment_id(CR_SEGMENT_ID_BASE as u8 as u8);
        }
    }
    let segment_id: u8 = (*mbmi).segment_id();
    if cyclic_refresh_segment_id_boosted(segment_id as i32) != 0 {
        new_map_value = -(*cr).time_for_refresh;
    } else if refresh_this_block != 0 {
        if *((*cr).map).offset(block_index as isize) as i32 == 1 {
            new_map_value = 0;
        }
    } else {
        new_map_value = 1;
    }
    let mi_stride: i32 = (*cm).mi_params.mi_cols;
    let mut mi_y: i32 = 0;
    while mi_y < ymis {
        let map_offset: i32 = block_index + mi_y * mi_stride;
        memset(
            &raw mut *((*cr).map).offset(map_offset as isize) as *mut i8 as *mut core::ffi::c_void,
            new_map_value,
            xmis as usize,
        );
        memset(
            &raw mut *((*cpi).enc_seg.map).offset(map_offset as isize) as *mut u8
                as *mut core::ffi::c_void,
            segment_id as i32,
            xmis as usize,
        );
        memset(
            &raw mut *((*(*cm).cur_frame).seg_map).offset(map_offset as isize) as *mut u8
                as *mut core::ffi::c_void,
            segment_id as i32,
            xmis as usize,
        );
        mi_y += sh;
    }
    if dry_run == 0 {
        if cyclic_refresh_segment_id(segment_id as i32) == CR_SEGMENT_ID_BOOST1 {
            (*x).actual_num_seg1_blocks += xmis * ymis;
        } else if cyclic_refresh_segment_id(segment_id as i32) == CR_SEGMENT_ID_BOOST2 {
            (*x).actual_num_seg2_blocks += xmis * ymis;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_init_cyclic_refresh_counters"
)]
pub unsafe extern "C-unwind" fn av1_init_cyclic_refresh_counters(x: *mut MACROBLOCK) {
    (*x).actual_num_seg1_blocks = 0;
    (*x).actual_num_seg2_blocks = 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_accumulate_cyclic_refresh_counters"
)]
pub unsafe extern "C-unwind" fn av1_accumulate_cyclic_refresh_counters(
    cyclic_refresh: *mut CYCLIC_REFRESH,
    x: *const MACROBLOCK,
) {
    (*cyclic_refresh).actual_num_seg1_blocks += (*x).actual_num_seg1_blocks;
    (*cyclic_refresh).actual_num_seg2_blocks += (*x).actual_num_seg2_blocks;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cyclic_refresh_set_golden_update"
)]
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_set_golden_update(cpi: *mut AV1_COMP) {
    let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let cr: *mut CYCLIC_REFRESH = (*cpi).cyclic_refresh;
    let gf_length_mult: [i32; 2] = [8, 4];
    if (*cr).percent_refresh > 0 {
        (*p_rc).baseline_gf_interval = if gf_length_mult[(*cpi).sf.rt_sf.gf_length_lvl as usize]
            * (100 / (*cr).percent_refresh)
            < 160
        {
            gf_length_mult[(*cpi).sf.rt_sf.gf_length_lvl as usize] * (100 / (*cr).percent_refresh)
        } else {
            160
        };
    } else {
        (*p_rc).baseline_gf_interval = FIXED_GF_INTERVAL_RT;
    }
    if (*rc).avg_frame_low_motion != 0 && (*rc).avg_frame_low_motion < 40 {
        (*p_rc).baseline_gf_interval = 16;
    }
}
unsafe extern "C-unwind" fn cyclic_refresh_update_map(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let cr: *mut CYCLIC_REFRESH = (*cpi).cyclic_refresh;
    let seg_map: *mut u8 = (*cpi).enc_seg.map as *mut u8;
    let active_map_4x4: *mut u8 = (*cpi).active_map.map;
    let mut i: i32 = 0;
    let mut block_count: i32 = 0;
    let mut bl_index: i32 = 0;
    let mut sb_rows: i32 = 0;
    let mut sb_cols: i32 = 0;
    let mut sbs_in_frame: i32 = 0;
    let mut xmis: i32 = 0;
    let mut ymis: i32 = 0;
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    let mut sb_sad: u64 = 0 as u64;
    let mut thresh_sad_low: u64 = 0 as u64;
    let mut thresh_sad: u64 = i64::MAX as u64;
    let mi_rows: i32 = (*mi_params).mi_rows;
    let mi_cols: i32 = (*mi_params).mi_cols;
    let mi_stride: i32 = mi_cols;
    if (*cpi).active_map.enabled == 0 {
        memset(
            seg_map as *mut core::ffi::c_void,
            CR_SEGMENT_ID_BASE,
            (mi_rows * mi_cols) as usize,
        );
    }
    sb_cols = (mi_cols + (*(*cm).seq_params).mib_size - 1) / (*(*cm).seq_params).mib_size;
    sb_rows = (mi_rows + (*(*cm).seq_params).mib_size - 1) / (*(*cm).seq_params).mib_size;
    sbs_in_frame = sb_cols * sb_rows;
    block_count = (*cr).percent_refresh * mi_rows * mi_cols / 100;
    if (*cr).sb_index >= sbs_in_frame {
        (*cr).sb_index = 0;
    }
    if cfg!(debug_assertions) as i32 != 0 && !((*cr).sb_index < sbs_in_frame) {
        crate::platform::ferrisma_assert_fail(
            b"cr->sb_index < sbs_in_frame\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/aq_cyclicrefresh.c\0" as *const u8
                as *const core::ffi::c_char,
            322 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"cyclic_refresh_update_map\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    i = (*cr).sb_index;
    (*cr).last_sb_index = (*cr).sb_index;
    (*cr).target_num_seg_blocks = 0;
    loop {
        let mut sum_map: i32 = 0;
        let sb_row_index: i32 = i / sb_cols;
        let sb_col_index: i32 = i - sb_row_index * sb_cols;
        let mi_row: i32 = sb_row_index * (*(*cm).seq_params).mib_size;
        let mi_col: i32 = sb_col_index * (*(*cm).seq_params).mib_size;
        if cfg!(debug_assertions) as i32 != 0 && !(mi_row >= 0 && mi_row < mi_rows) {
            crate::platform::ferrisma_assert_fail(
                b"mi_row >= 0 && mi_row < mi_rows\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/aq_cyclicrefresh.c\0" as *const u8
                    as *const core::ffi::c_char,
                333 as u32,
                (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                    *b"cyclic_refresh_update_map\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !(mi_col >= 0 && mi_col < mi_cols) {
            crate::platform::ferrisma_assert_fail(
                b"mi_col >= 0 && mi_col < mi_cols\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/aq_cyclicrefresh.c\0" as *const u8
                    as *const core::ffi::c_char,
                334 as u32,
                (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                    *b"cyclic_refresh_update_map\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        bl_index = mi_row * mi_stride + mi_col;
        xmis = if mi_cols - mi_col < (*(*cm).seq_params).mib_size {
            mi_cols - mi_col
        } else {
            (*(*cm).seq_params).mib_size
        };
        ymis = if mi_rows - mi_row < (*(*cm).seq_params).mib_size {
            mi_rows - mi_row
        } else {
            (*(*cm).seq_params).mib_size
        };
        if (*cr).use_block_sad_scene_det != 0
            && (*cpi).rc.frames_since_key > 30
            && (*cr).counter_encode_maxq_scene_change > 30
            && !((*cpi).src_sad_blk_64x64).is_null()
            && (*cpi).svc.spatial_layer_id == (*cpi).svc.number_spatial_layers - 1
        {
            sb_sad = *((*cpi).src_sad_blk_64x64)
                .offset((sb_col_index + sb_cols * sb_row_index) as isize);
            let scale: i32 = if (*cm).width * (*cm).height < 640 * 360 {
                6
            } else {
                8
            };
            let scale_low: i32 = 2;
            thresh_sad = (scale * 64 * 64) as u64;
            thresh_sad_low = (scale_low * 64 * 64) as u64;
            if (*cpi).svc.number_temporal_layers > 1 && (*cpi).svc.temporal_layer_id == 0 {
                thresh_sad <<= 4;
                thresh_sad_low <<= 2;
            }
        }
        y = 0;
        while y < ymis {
            x = 0;
            while x < xmis {
                let bl_index2: i32 = bl_index + y * mi_stride + x;
                if (*((*cr).map).offset(bl_index2 as isize) as i32 == 0 || sb_sad < thresh_sad_low)
                    && ((*cpi).active_map.enabled == 0
                        || *active_map_4x4.offset(bl_index2 as isize) as i32
                            == AM_SEGMENT_ID_ACTIVE)
                {
                    sum_map += 4;
                } else if (*((*cr).map).offset(bl_index2 as isize) as i32) < 0 {
                    let fresh0 = &raw mut *((*cr).map).offset(bl_index2 as isize);
                    *fresh0 += 1;
                }
                x += 2;
            }
            y += 2;
        }
        if sum_map >= xmis * ymis >> 1 && sb_sad < thresh_sad {
            set_segment_id(
                seg_map as *mut u8,
                bl_index,
                xmis,
                ymis,
                mi_stride,
                CR_SEGMENT_ID_BOOST1 as u8,
            );
            (*cr).target_num_seg_blocks += xmis * ymis;
        }
        i += 1;
        if i == sbs_in_frame {
            i = 0;
        }
        if !((*cr).target_num_seg_blocks < block_count && i != (*cr).sb_index) {
            break;
        }
    }
    (*cr).sb_index = i;
    if (*cr).target_num_seg_blocks == 0 {
        if (*cpi).active_map.enabled == 0 {
            av1_disable_segmentation(&raw mut (*cm).seg);
        }
    }
}
unsafe extern "C-unwind" fn is_scene_change_detected(cpi: *mut AV1_COMP) -> i32 {
    return (*cpi).rc.high_source_sad;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cyclic_refresh_update_parameters"
)]
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_update_parameters(cpi: *mut AV1_COMP) {
    let rc: *const RATE_CONTROL = &raw mut (*cpi).rc;
    let p_rc: *const PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let cr: *mut CYCLIC_REFRESH = (*cpi).cyclic_refresh;
    let svc: *mut SVC = &raw mut (*cpi).svc;
    let qp_thresh: i32 = if 16 > (*rc).best_quality + 4 {
        16
    } else {
        (*rc).best_quality + 4
    };
    let qp_max_thresh: i32 = 118 * MAXQ >> 7;
    let scene_change_detected: i32 = is_scene_change_detected(cpi) as i32;
    let is_screen_content: i32 =
        ((*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32) as i32;
    let frames_since_scene_change: i32 = if (*(*cpi).ppi).use_svc != 0 || is_screen_content == 0 {
        (*cpi).rc.frames_since_key
    } else if (*cpi).rc.frames_since_key < (*cr).counter_encode_maxq_scene_change {
        (*cpi).rc.frames_since_key
    } else {
        (*cr).counter_encode_maxq_scene_change
    };
    if frame_is_intra_only(cm) != 0
        || scene_change_detected != 0
        || (*(*cpi).ppi).rtc_ref.bias_recovery_frame as i32 != 0
    {
        (*cr).percent_refresh_adjustment = 5;
        (*cr).rate_ratio_qdelta_adjustment = 0.25f64;
    }
    (*cr).skip_over4x4 = if (*cpi).oxcf.speed > 9 && (*cpi).roi.enabled == 0 {
        1
    } else {
        0
    };
    (*cr).apply_cyclic_refresh = 1;
    if frame_is_intra_only(cm) != 0
        || is_lossless_requested(&raw mut (*cpi).oxcf.rc_cfg) != 0
        || is_one_pass_rt_lag_params(cpi) != 0
            && ((*cpi).refresh_frame.alt_ref_frame as i32 != 0
                || (*cpi).rc.is_src_frame_alt_ref != 0)
        || (*cpi).roi.enabled as i32 != 0
        || (*cpi).rc.high_motion_content_screen_rtc != 0
        || scene_change_detected != 0
        || (*svc).temporal_layer_id > 0
        || (*svc).prev_number_spatial_layers != (*svc).number_spatial_layers
        || (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] < qp_thresh
        || (*svc).number_spatial_layers > 1
            && (*((*svc).layer_context).offset((*svc).temporal_layer_id as isize)).is_key_frame != 0
        || frames_since_scene_change > 20
            && (*p_rc).avg_frame_qindex[INTER_FRAME as i32 as usize] > qp_max_thresh
        || (*rc).avg_frame_low_motion != 0
            && (*rc).avg_frame_low_motion < 30
            && frames_since_scene_change > 40
        || (*(*cpi).ppi).rtc_ref.bias_recovery_frame as i32 != 0
    {
        (*cr).apply_cyclic_refresh = 0;
        return;
    }
    if (*svc).number_temporal_layers > 2 {
        (*cr).percent_refresh = 15;
    } else {
        (*cr).percent_refresh = 10 + (*cr).percent_refresh_adjustment;
    }
    if (*cpi).active_map.enabled != 0 {
        (*cr).percent_refresh =
            (*cr).percent_refresh * (100 - (*cpi).rc.percent_blocks_inactive) / 100;
        if (*cr).percent_refresh == 0 {
            (*cr).apply_cyclic_refresh = 0;
        }
    }
    (*cr).max_qdelta_perc = 60;
    (*cr).time_for_refresh = 0;
    (*cr).use_block_sad_scene_det = if (*cpi).oxcf.tune_cfg.content as u32
        != AOM_CONTENT_SCREEN as i32 as u32
        && (*(*cm).seq_params).sb_size as i32 == BLOCK_64X64 as i32
    {
        1
    } else {
        0
    };
    (*cr).motion_thresh = 32 as i16;
    (*cr).rate_boost_fac =
        if (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32 {
            10
        } else {
            15
        };
    if (*cr).percent_refresh > 0 {
        if (*(*cpi).ppi).use_svc != 0 || is_screen_content == 0 {
            if frames_since_scene_change
                < 4 * (*svc).number_temporal_layers * (100 / (*cr).percent_refresh)
            {
                (*cr).rate_ratio_qdelta = 3.0f64 + (*cr).rate_ratio_qdelta_adjustment;
            } else {
                (*cr).rate_ratio_qdelta = 2.25f64 + (*cr).rate_ratio_qdelta_adjustment;
            }
        } else {
            let distance_from_sc_factor: f64 =
                if 0.75f64 < (frames_since_scene_change / 10) as f64 * 0.1f64 {
                    0.75f64
                } else {
                    (frames_since_scene_change / 10) as f64 * 0.1f64
                };
            (*cr).rate_ratio_qdelta =
                3.0f64 + (*cr).rate_ratio_qdelta_adjustment - distance_from_sc_factor;
            if frames_since_scene_change < 10
                && ((*cpi).rc.rc_1_frame < 0 || (*cpi).rc.rc_2_frame < 0)
            {
                (*cr).rate_ratio_qdelta -= 0.25f64;
            }
        }
    } else {
        (*cr).rate_ratio_qdelta = 2.25f64 + (*cr).rate_ratio_qdelta_adjustment;
    }
    if (*cm).width * (*cm).height <= 352 * 288 {
        if (*cpi).svc.number_temporal_layers > 1 {
            (*cr).motion_thresh = 32 as i16;
            (*cr).rate_boost_fac = 13;
        } else if (*rc).avg_frame_bandwidth < 3000 {
            (*cr).motion_thresh = 16 as i16;
            (*cr).rate_boost_fac = 13;
        } else {
            (*cr).max_qdelta_perc = 50;
            (*cr).rate_ratio_qdelta = if (*cr).rate_ratio_qdelta > 2.0f64 {
                (*cr).rate_ratio_qdelta
            } else {
                2.0f64
            };
        }
    }
    if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_VBR as i32 as u32 {
        (*cr).percent_refresh = 10;
        (*cr).rate_ratio_qdelta = 1.5f64;
        (*cr).rate_boost_fac = 10;
        if (*cpi).refresh_frame.golden_frame {
            (*cr).percent_refresh = 0;
            (*cr).rate_ratio_qdelta = 1.0f64;
        }
    }
    if (*rc).rtc_external_ratectrl != 0 {
        (*cr).actual_num_seg1_blocks =
            (*cr).percent_refresh * (*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols / 100;
        (*cr).actual_num_seg2_blocks = 0;
    }
}
unsafe extern "C-unwind" fn cyclic_refresh_reset_resize(cpi: *mut AV1_COMP) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let cr: *mut CYCLIC_REFRESH = (*cpi).cyclic_refresh;
    memset(
        (*cr).map as *mut core::ffi::c_void,
        0,
        ((*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols) as usize,
    );
    (*cr).sb_index = 0;
    (*cr).last_sb_index = 0;
    (*cpi).refresh_frame.golden_frame = 1 != 0;
    (*cr).apply_cyclic_refresh = 0;
    (*cr).counter_encode_maxq_scene_change = 0;
    (*cr).percent_refresh_adjustment = 5;
    (*cr).rate_ratio_qdelta_adjustment = 0.25f64;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cyclic_refresh_setup"
)]
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_setup(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let rc: *const RATE_CONTROL = &raw mut (*cpi).rc;
    let cr: *mut CYCLIC_REFRESH = (*cpi).cyclic_refresh;
    let seg: *mut segmentation = &raw mut (*cm).seg;
    let scene_change_detected: i32 = is_scene_change_detected(cpi) as i32;
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let boost_index: i32 = if 15 < (*(*cpi).ppi).p_rc.gfu_boost / 100 {
        15
    } else {
        (*(*cpi).ppi).p_rc.gfu_boost / 100
    };
    let layer_depth: i32 = if (*gf_group).layer_depth[(*cpi).gf_frame_index as usize] < 6 {
        (*gf_group).layer_depth[(*cpi).gf_frame_index as usize]
    } else {
        6
    };
    let frame_type: FRAME_TYPE = (*cm).current_frame.frame_type;
    let resolution_change: i32 = ((*cpi).rc.rtc_external_ratectrl == 0
        && !((*cm).prev_frame).is_null()
        && (*cpi).svc.number_spatial_layers == 1
        && ((*cm).width != (*(*cm).prev_frame).width || (*cm).height != (*(*cm).prev_frame).height))
        as i32;
    if resolution_change != 0 && (*cpi).svc.temporal_layer_id == 0 {
        cyclic_refresh_reset_resize(cpi);
    }
    if (*cr).apply_cyclic_refresh == 0 {
        if (*cpi).active_map.enabled == 0 || (*cpi).rc.percent_blocks_inactive == 100 {
            let seg_map: *mut u8 = (*cpi).enc_seg.map as *mut u8;
            memset(
                seg_map as *mut core::ffi::c_void,
                0,
                ((*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols) as usize,
            );
            av1_disable_segmentation(&raw mut (*cm).seg);
        }
        if frame_is_intra_only(cm) != 0
            || scene_change_detected != 0
            || (*(*cpi).ppi).rtc_ref.bias_recovery_frame as i32 != 0
        {
            (*cr).sb_index = 0;
            (*cr).last_sb_index = 0;
            (*cr).counter_encode_maxq_scene_change = 0;
            (*cr).actual_num_seg1_blocks = 0;
            (*cr).actual_num_seg2_blocks = 0;
        }
        return;
    } else {
        (*cr).counter_encode_maxq_scene_change += 1;
        let q: f64 = av1_convert_qindex_to_q(
            (*cm).quant_params.base_qindex,
            (*(*cm).seq_params).bit_depth,
        ) as f64;
        (*cr).thresh_rate_sb = (((*rc).sb64_target_rate as i64) << 8) << 2;
        (*cr).thresh_dist_sb = ((q * q) as i64) << 2;
        if (*cpi).oxcf.speed <= 7 || (*cm).width * (*cm).height < 640 * 360 {
            (*cr).thresh_dist_sb = 0 as i64;
            (*cr).thresh_rate_sb = i64::MAX as i64;
        }
        av1_enable_segmentation(&raw mut (*cm).seg);
        if (*cpi).active_map.enabled == 0 {
            av1_clearall_segfeatures(seg);
        }
        av1_disable_segfeature(
            seg,
            CR_SEGMENT_ID_BASE,
            SEG_LVL_ALT_Q as i32 as SEG_LVL_FEATURES,
        );
        av1_enable_segfeature(
            seg,
            CR_SEGMENT_ID_BOOST1,
            SEG_LVL_ALT_Q as i32 as SEG_LVL_FEATURES,
        );
        av1_enable_segfeature(
            seg,
            CR_SEGMENT_ID_BOOST2,
            SEG_LVL_ALT_Q as i32 as SEG_LVL_FEATURES,
        );
        let quant_params: *const CommonQuantParams = &raw mut (*cm).quant_params;
        let mut qindex_delta: i32 =
            compute_deltaq(cpi, (*quant_params).base_qindex, (*cr).rate_ratio_qdelta);
        (*cr).qindex_delta[1] = qindex_delta;
        let qindex2: i32 = clamp(
            (*quant_params).base_qindex + (*quant_params).y_dc_delta_q + qindex_delta,
            0,
            MAXQ,
        ) as i32;
        (*cr).rdmult = av1_compute_rd_mult(
            qindex2,
            (*(*cm).seq_params).bit_depth,
            (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize],
            layer_depth,
            boost_index,
            frame_type,
            (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
            is_stat_consumption_stage(cpi),
            (*cpi).oxcf.tune_cfg.tuning,
            (*cpi).oxcf.mode,
        );
        av1_set_segdata(
            seg,
            CR_SEGMENT_ID_BOOST1,
            SEG_LVL_ALT_Q as i32 as SEG_LVL_FEATURES,
            qindex_delta,
        );
        qindex_delta = compute_deltaq(
            cpi,
            (*quant_params).base_qindex,
            if 4.0f64 < 0.1f64 * (*cr).rate_boost_fac as f64 * (*cr).rate_ratio_qdelta {
                4.0f64
            } else {
                0.1f64 * (*cr).rate_boost_fac as f64 * (*cr).rate_ratio_qdelta
            },
        );
        (*cr).qindex_delta[2] = qindex_delta;
        av1_set_segdata(
            seg,
            CR_SEGMENT_ID_BOOST2,
            SEG_LVL_ALT_Q as i32 as SEG_LVL_FEATURES,
            qindex_delta,
        );
        cyclic_refresh_update_map(cpi);
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cyclic_refresh_get_rdmult"
)]
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_get_rdmult(cr: *const CYCLIC_REFRESH) -> i32 {
    return (*cr).rdmult;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cyclic_refresh_disable_lf_cdef"
)]
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_disable_lf_cdef(cpi: *mut AV1_COMP) -> i32 {
    let cr: *mut CYCLIC_REFRESH = (*cpi).cyclic_refresh;
    let qindex: i32 = (*cpi).common.quant_params.base_qindex;
    if (*cpi).active_map.enabled != 0
        && (*cpi).rc.percent_blocks_inactive > (*cpi).sf.rt_sf.thresh_active_maps_skip_lf_cdef
    {
        return 1;
    }
    if (*cpi).rc.frames_since_key > 30
        && (*cr).percent_refresh > 0
        && (*cr).counter_encode_maxq_scene_change > 300 / (*cr).percent_refresh
        && (*cpi).rc.frame_source_sad < 1000 as u64
        && qindex < 7 * ((*cpi).rc.worst_quality >> 3)
    {
        return 1;
    } else if (*cpi).sf.rt_sf.skip_lf_screen > 1
        && (*cpi).rc.high_source_sad == 0
        && (*cpi).rc.frame_source_sad < 50000 as u64
        && qindex < (*cpi).rc.worst_quality
    {
        return 1;
    }
    return 0;
}
