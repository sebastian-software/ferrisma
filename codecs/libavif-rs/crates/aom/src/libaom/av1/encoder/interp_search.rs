/*
 * Copyright (c) 2020, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/interp_search.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::aom_dsp_rtcd::{aom_highbd_sse, aom_sse};
use crate::aom_dsp::variance::{aom_highbd_sse_odd_size, aom_sse_odd_size};
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::pred_common::av1_get_pred_context_switchable_interp;
use crate::av1::encoder::rd::{av1_model_rd_curvfit, av1_model_rd_from_var_lapndz};
use crate::av1::encoder::reconinter_enc::av1_enc_build_inter_predictor;
use crate::av1::encoder::types::*;
use crate::platform::libm::log2;
use crate::types::*;
use libc::abs;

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
#[inline]
extern "C-unwind" fn av1_broadcast_interp_filter(filter: InterpFilter) -> int_interpfilters {
    let mut filters: int_interpfilters = int_interpfilters { as_int: 0 };
    filters.as_filters.x_filter = filter as u16;
    filters.as_filters.y_filter = filter as u16;
    return filters;
}
#[inline]
extern "C-unwind" fn av1_unswitchable_filter(filter: InterpFilter) -> InterpFilter {
    return (if filter as i32 == SWITCHABLE as i32 {
        EIGHTTAP_REGULAR as i32
    } else {
        filter as i32
    }) as InterpFilter;
}
static av1_interp_dual_filt_mask: [[u16; 3]; 2] = [
    [
        (1 << REG_REG as i32 | 1 << SMOOTH_REG as i32 | 1 << SHARP_REG as i32) as u16,
        (1 << REG_SMOOTH as i32 | 1 << SMOOTH_SMOOTH as i32 | 1 << SHARP_SMOOTH as i32) as u16,
        (1 << REG_SHARP as i32 | 1 << SMOOTH_SHARP as i32 | 1 << SHARP_SHARP as i32) as u16,
    ],
    [
        (1 << REG_REG as i32 | 1 << REG_SMOOTH as i32 | 1 << REG_SHARP as i32) as u16,
        (1 << SMOOTH_REG as i32 | 1 << SMOOTH_SMOOTH as i32 | 1 << SMOOTH_SHARP as i32) as u16,
        (1 << SHARP_REG as i32 | 1 << SHARP_SMOOTH as i32 | 1 << SHARP_SHARP as i32) as u16,
    ],
];
#[inline]
unsafe extern "C-unwind" fn reset_interp_filter_allowed_mask(
    allow_interp_mask: *mut u16,
    filt_type: DUAL_FILTER_TYPE,
) {
    let tmp: u16 = (!(1 << filt_type as i32) & 0xffff) as u16;
    *allow_interp_mask =
        (*allow_interp_mask as i32 & (tmp as i32 & ALLOW_ALL_INTERP_FILT_MASK)) as u16;
}
#[inline]
unsafe extern "C-unwind" fn set_interp_filter_allowed_mask(
    allow_interp_mask: *mut u16,
    filt_type: DUAL_FILTER_TYPE,
) {
    *allow_interp_mask = (*allow_interp_mask as i32 | 1 << filt_type as i32) as u16;
}
#[inline]
extern "C-unwind" fn get_interp_filter_allowed_mask(
    allow_interp_mask: u16,
    filt_type: DUAL_FILTER_TYPE,
) -> u8 {
    return (allow_interp_mask as i32 >> filt_type as i32 & 1) as u8;
}
static mi_size_wide_log2: [u8; 22] = [
    0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 0, 2, 1, 3, 2, 4,
];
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
unsafe extern "C-unwind" fn clamp_mv(mv: *mut MV, mv_limits: *const SubpelMvLimits) {
    (*mv).col = clamp((*mv).col as i32, (*mv_limits).col_min, (*mv_limits).col_max) as i16;
    (*mv).row = clamp((*mv).row as i32, (*mv_limits).row_min, (*mv_limits).row_max) as i16;
}
#[inline]
unsafe extern "C-unwind" fn av1_is_valid_scale(sf: *const scale_factors) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && sf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"sf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/scale.h\0" as *const u8 as *const core::ffi::c_char,
            65 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_is_valid_scale\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*sf).x_scale_fp != REF_INVALID_SCALE && (*sf).y_scale_fp != REF_INVALID_SCALE) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_is_scaled(sf: *const scale_factors) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && sf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"sf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/scale.h\0" as *const u8 as *const core::ffi::c_char,
            71 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"av1_is_scaled\0"))
                .as_ptr(),
        );
    } else {
    };
    return (av1_is_valid_scale(sf) != 0
        && ((*sf).x_scale_fp != REF_NO_SCALE || (*sf).y_scale_fp != REF_NO_SCALE))
        as i32;
}
#[inline]
extern "C-unwind" fn is_inter_singleref_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= SINGLE_INTER_MODE_START as i32
        && (mode as i32) < SINGLE_INTER_MODE_END as i32) as i32;
}
#[inline]
extern "C-unwind" fn is_inter_compound_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= COMP_INTER_MODE_START as i32
        && (mode as i32) < COMP_INTER_MODE_END as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn compound_ref0_mode(mode: PREDICTION_MODE) -> PREDICTION_MODE {
    static lut: [PREDICTION_MODE; 25] = [
        DC_PRED as i32 as PREDICTION_MODE,
        V_PRED as i32 as PREDICTION_MODE,
        H_PRED as i32 as PREDICTION_MODE,
        D45_PRED as i32 as PREDICTION_MODE,
        D135_PRED as i32 as PREDICTION_MODE,
        D113_PRED as i32 as PREDICTION_MODE,
        D157_PRED as i32 as PREDICTION_MODE,
        D203_PRED as i32 as PREDICTION_MODE,
        D67_PRED as i32 as PREDICTION_MODE,
        SMOOTH_PRED as i32 as PREDICTION_MODE,
        SMOOTH_V_PRED as i32 as PREDICTION_MODE,
        SMOOTH_H_PRED as i32 as PREDICTION_MODE,
        PAETH_PRED as i32 as PREDICTION_MODE,
        NEARESTMV as i32 as PREDICTION_MODE,
        NEARMV as i32 as PREDICTION_MODE,
        GLOBALMV as i32 as PREDICTION_MODE,
        NEWMV as i32 as PREDICTION_MODE,
        NEARESTMV as i32 as PREDICTION_MODE,
        NEARMV as i32 as PREDICTION_MODE,
        NEARESTMV as i32 as PREDICTION_MODE,
        NEWMV as i32 as PREDICTION_MODE,
        NEARMV as i32 as PREDICTION_MODE,
        NEWMV as i32 as PREDICTION_MODE,
        GLOBALMV as i32 as PREDICTION_MODE,
        NEWMV as i32 as PREDICTION_MODE,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[PREDICTION_MODE; 25]>() as usize)
            .wrapping_div(::core::mem::size_of::<PREDICTION_MODE>() as usize) as i32
            == MB_MODE_COUNT as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == MB_MODE_COUNT\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            113 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"compound_ref0_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(is_inter_compound_mode(mode) != 0 || is_inter_singleref_mode(mode) != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"is_inter_compound_mode(mode) || is_inter_singleref_mode(mode)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            114 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"compound_ref0_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    return lut[mode as usize];
}
#[inline]
unsafe extern "C-unwind" fn compound_ref1_mode(mode: PREDICTION_MODE) -> PREDICTION_MODE {
    static lut: [PREDICTION_MODE; 25] = [
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        MB_MODE_COUNT as i32 as PREDICTION_MODE,
        NEARESTMV as i32 as PREDICTION_MODE,
        NEARMV as i32 as PREDICTION_MODE,
        NEWMV as i32 as PREDICTION_MODE,
        NEARESTMV as i32 as PREDICTION_MODE,
        NEWMV as i32 as PREDICTION_MODE,
        NEARMV as i32 as PREDICTION_MODE,
        GLOBALMV as i32 as PREDICTION_MODE,
        NEWMV as i32 as PREDICTION_MODE,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[PREDICTION_MODE; 25]>() as usize)
            .wrapping_div(::core::mem::size_of::<PREDICTION_MODE>() as usize) as i32
            == MB_MODE_COUNT as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == MB_MODE_COUNT\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            146 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"compound_ref1_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && is_inter_compound_mode(mode) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"is_inter_compound_mode(mode)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            147 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"compound_ref1_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    return lut[mode as usize];
}
#[inline]
extern "C-unwind" fn have_newmv_in_inter_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 == NEWMV as i32
        || mode as i32 == NEW_NEWMV as i32
        || mode as i32 == NEAREST_NEWMV as i32
        || mode as i32 == NEW_NEARESTMV as i32
        || mode as i32 == NEAR_NEWMV as i32
        || mode as i32 == NEW_NEARMV as i32) as i32;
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
unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        1
    } else {
        0
    };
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
unsafe extern "C-unwind" fn is_nontrans_global_motion(
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
) -> i32 {
    let mut ref_0: i32 = 0;
    if (*mbmi).mode as i32 != GLOBALMV as i32 && (*mbmi).mode as i32 != GLOBAL_GLOBALMV as i32 {
        return 0;
    }
    if (if (mi_size_wide[(*mbmi).bsize as usize] as i32)
        < mi_size_high[(*mbmi).bsize as usize] as i32
    {
        mi_size_wide[(*mbmi).bsize as usize] as i32
    } else {
        mi_size_high[(*mbmi).bsize as usize] as i32
    }) < 2
    {
        return 0;
    }
    ref_0 = 0;
    while ref_0 < 1 + has_second_ref(mbmi) {
        if (*((*xd).global_motion).offset((*mbmi).ref_frame[ref_0 as usize] as isize)).wmtype as i32
            == TRANSLATION as i32
        {
            return 0;
        }
        ref_0 += 1;
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_map_idx(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> i32 {
    return if ref_frame as i32 >= LAST_FRAME as i32 && ref_frame as i32 <= EXTREF_FRAME as i32 {
        (*cm).remapped_ref_idx[(ref_frame as i32 - LAST_FRAME as i32) as usize]
    } else {
        INVALID_IDX
    };
}
#[inline]
unsafe extern "C-unwind" fn get_ref_scale_factors_const(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *const scale_factors {
    let map_idx: i32 = get_ref_frame_map_idx(cm, ref_frame) as i32;
    return if map_idx != INVALID_IDX {
        &*((*cm).ref_scale_factors).as_ptr().offset(map_idx as isize) as *const scale_factors
    } else {
        0 as *const scale_factors
    };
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
unsafe extern "C-unwind" fn av1_init_rd_stats(rd_stats: *mut RD_STATS) {
    (*rd_stats).rate = 0;
    (*rd_stats).dist = 0 as i64;
    (*rd_stats).rdcost = 0 as i64;
    (*rd_stats).sse = 0 as i64;
    (*rd_stats).skip_txfm = 1 as u8;
    (*rd_stats).zero_rate = 0;
}
#[inline]
unsafe extern "C-unwind" fn av1_invalid_rd_stats(rd_stats: *mut RD_STATS) {
    (*rd_stats).rate = i32::MAX;
    (*rd_stats).dist = i64::MAX as i64;
    (*rd_stats).rdcost = i64::MAX as i64;
    (*rd_stats).sse = i64::MAX as i64;
    (*rd_stats).skip_txfm = 0 as u8;
    (*rd_stats).zero_rate = 0;
}
#[inline]
unsafe extern "C-unwind" fn av1_merge_rd_stats(
    rd_stats_dst: *mut RD_STATS,
    rd_stats_src: *const RD_STATS,
) {
    if (*rd_stats_dst).rate == i32::MAX || (*rd_stats_src).rate == i32::MAX {
        av1_invalid_rd_stats(rd_stats_dst);
        return;
    }
    (*rd_stats_dst).rate =
        (if ((*rd_stats_dst).rate as i64 + (*rd_stats_src).rate as i64) < 2147483647 as i64 {
            (*rd_stats_dst).rate as i64 + (*rd_stats_src).rate as i64
        } else {
            2147483647 as i64
        }) as i32;
    if (*rd_stats_dst).zero_rate == 0 {
        (*rd_stats_dst).zero_rate = (*rd_stats_src).zero_rate;
    }
    (*rd_stats_dst).dist += (*rd_stats_src).dist;
    if (*rd_stats_dst).sse < i64::MAX as i64 && (*rd_stats_src).sse < i64::MAX as i64 {
        (*rd_stats_dst).sse += (*rd_stats_src).sse;
    }
    (*rd_stats_dst).skip_txfm =
        ((*rd_stats_dst).skip_txfm as i32 & (*rd_stats_src).skip_txfm as i32) as u8;
}
#[inline]
extern "C-unwind" fn get_chessboard_index(frame_index: i32) -> i32 {
    return frame_index & 0x1;
}
#[inline]
unsafe extern "C-unwind" fn get_frame_update_type(
    gf_group: *const GF_GROUP,
    gf_frame_index: i32,
) -> FRAME_UPDATE_TYPE {
    return (*gf_group).update_type[gf_frame_index as usize];
}
#[inline]
unsafe extern "C-unwind" fn restore_dst_buf(
    xd: *mut MACROBLOCKD,
    dst: BUFFER_SET,
    num_planes: i32,
) {
    let mut i: i32 = 0;
    while i < num_planes {
        (*xd).plane[i as usize].dst.buf = dst.plane[i as usize];
        (*xd).plane[i as usize].dst.stride = dst.stride[i as usize];
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn swap_dst_buf(
    xd: *mut MACROBLOCKD,
    dst_bufs: *mut *const BUFFER_SET,
    num_planes: i32,
) {
    let buf0: *const BUFFER_SET = *dst_bufs.offset(0);
    let fresh0 = &raw mut *dst_bufs.offset(0);
    *fresh0 = *dst_bufs.offset(1);
    let fresh1 = &raw mut *dst_bufs.offset(1);
    *fresh1 = buf0;
    restore_dst_buf(xd, **dst_bufs.offset(0), num_planes);
}
#[inline]
unsafe extern "C-unwind" fn get_visible_dimensions(
    x: *const MACROBLOCK,
    plane: i32,
    plane_bsize: BLOCK_SIZE,
    blk_col: i32,
    blk_row: i32,
    cols: i32,
    rows: i32,
    clip_dims: bool,
    visible_cols: *mut i32,
    visible_rows: *mut i32,
) -> i32 {
    if (*x).pix_to_bottom_edge >= 0 && (*x).pix_to_right_edge >= 0 || !clip_dims {
        if !visible_cols.is_null() && !visible_rows.is_null() {
            *visible_rows = rows;
            *visible_cols = cols;
        }
        return 0;
    }
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let pd: *const macroblockd_plane =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
    let mut valid_cols: i32 = 0;
    let mut valid_rows: i32 = 0;
    if (*x).pix_to_bottom_edge >= 0 {
        valid_rows = rows;
    } else {
        let block_height: i32 = block_size_high[plane_bsize as usize] as i32;
        let block_rows: i32 = -(-(*x).pix_to_bottom_edge + (1 << (*pd).subsampling_y >> 1)
            >> (*pd).subsampling_y)
            + block_height;
        valid_rows = clamp(block_rows - (blk_row << MI_SIZE_LOG2), 0, rows);
    }
    if (*x).pix_to_right_edge >= 0 {
        valid_cols = cols;
    } else {
        let block_width: i32 = block_size_wide[plane_bsize as usize] as i32;
        let block_cols: i32 = -(-(*x).pix_to_right_edge + (1 << (*pd).subsampling_x >> 1)
            >> (*pd).subsampling_x)
            + block_width;
        valid_cols = clamp(block_cols - (blk_col << MI_SIZE_LOG2), 0, cols);
    }
    if !visible_cols.is_null() && !visible_rows.is_null() {
        *visible_cols = valid_cols;
        *visible_rows = valid_rows;
    }
    return (valid_cols < cols || valid_rows < rows) as i32;
}
static filter_sets: [int_interpfilters; 9] = [
    int_interpfilters { as_int: 0 },
    int_interpfilters { as_int: 0x10000 },
    int_interpfilters { as_int: 0x20000 },
    int_interpfilters { as_int: 0x1 },
    int_interpfilters { as_int: 0x10001 },
    int_interpfilters { as_int: 0x20001 },
    int_interpfilters { as_int: 0x2 },
    int_interpfilters { as_int: 0x10002 },
    int_interpfilters { as_int: 0x20002 },
];
unsafe extern "C-unwind" fn calculate_sse(
    xd: *mut MACROBLOCKD,
    p: *const macroblock_plane,
    pd: *mut macroblockd_plane,
    bw: i32,
    bh: i32,
) -> i64 {
    let mut sse: i64 = 0 as i64;
    let shift: i32 = (*xd).bd - 8;
    if is_cur_buf_hbd(xd) != 0 {
        sse = aom_highbd_sse.expect("non-null function pointer")(
            (*p).src.buf,
            (*p).src.stride,
            (*pd).dst.buf,
            (*pd).dst.stride,
            bw,
            bh,
        );
    } else {
        sse = aom_sse.expect("non-null function pointer")(
            (*p).src.buf,
            (*p).src.stride,
            (*pd).dst.buf,
            (*pd).dst.stride,
            bw,
            bh,
        );
    }
    sse = sse + (1 << shift * 2 >> 1) as i64 >> shift * 2;
    return sse;
}
unsafe extern "C-unwind" fn pixel_dist_visible_only(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    src: *const u8,
    src_stride: i32,
    dst: *const u8,
    dst_stride: i32,
    tx_bsize: BLOCK_SIZE,
    txb_rows: i32,
    txb_cols: i32,
    visible_rows: i32,
    visible_cols: i32,
) -> u32 {
    if visible_rows == 0 || visible_cols == 0 {
        return 0 as u32;
    }
    let mut sse: u32 = 0;
    if txb_rows == visible_rows && txb_cols == visible_cols {
        ((*(*cpi).ppi).fn_ptr[tx_bsize as usize].vf).expect("non-null function pointer")(
            src,
            src_stride,
            dst,
            dst_stride,
            &raw mut sse,
        );
        return sse;
    }
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    if is_cur_buf_hbd(xd) != 0 {
        let mut sse64: u64 = 0;
        if visible_rows % 4 == 0 && visible_cols % 4 == 0 {
            sse64 = aom_highbd_sse.expect("non-null function pointer")(
                src,
                src_stride,
                dst,
                dst_stride,
                visible_cols,
                visible_rows,
            ) as u64;
        } else {
            sse64 = aom_highbd_sse_odd_size(
                src,
                src_stride,
                dst,
                dst_stride,
                visible_cols,
                visible_rows,
            );
        }
        return (sse64.wrapping_add((1 << ((*xd).bd - 8) * 2 >> 1) as u64) >> ((*xd).bd - 8) * 2)
            as u32;
    }
    if visible_rows % 4 == 0 && visible_cols % 4 == 0 {
        sse = aom_sse.expect("non-null function pointer")(
            src,
            src_stride,
            dst,
            dst_stride,
            visible_cols,
            visible_rows,
        ) as u32;
    } else {
        sse = aom_sse_odd_size(src, src_stride, dst, dst_stride, visible_cols, visible_rows) as u32;
    }
    return sse;
}
#[inline]
unsafe extern "C-unwind" fn model_rd_from_sse(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    sse: i64,
    num_samples: i32,
    rate: *mut i32,
    dist: *mut i64,
) {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let p: *const macroblock_plane =
        &*((*x).plane).as_ptr().offset(plane as isize) as *const macroblock_plane;
    let dequant_shift: i32 = if is_cur_buf_hbd(xd) != 0 {
        (*xd).bd - 5
    } else {
        3
    };
    if (*cpi).sf.rd_sf.simple_model_rd_from_var != 0 {
        let square_error: i64 = sse;
        let quantizer: i32 = *((*p).dequant_QTX).offset(1) as i32 >> dequant_shift;
        if quantizer < 120 {
            *rate = (if (square_error * (280 - quantizer) as i64 >> 16 - 9) < 2147483647 as i64 {
                square_error * (280 - quantizer) as i64 >> 16 - 9
            } else {
                2147483647 as i64
            }) as i32;
        } else {
            *rate = 0;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(*rate >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*rate >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/model_rd.h\0" as *const u8 as *const core::ffi::c_char,
                150 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"model_rd_from_sse\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        *dist = square_error * quantizer as i64 >> 8;
    } else {
        av1_model_rd_from_var_lapndz(
            sse,
            num_pels_log2_lookup[plane_bsize as usize] as u32,
            (*((*p).dequant_QTX).offset(1) as i32 >> dequant_shift) as u32,
            rate,
            dist,
        );
    }
    *dist <<= 4;
}
#[inline]
unsafe extern "C-unwind" fn model_rd_with_curvfit(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    plane_bsize: BLOCK_SIZE,
    plane: i32,
    sse: i64,
    num_samples: i32,
    rate: *mut i32,
    dist: *mut i64,
) {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let p: *const macroblock_plane =
        &*((*x).plane).as_ptr().offset(plane as isize) as *const macroblock_plane;
    let dequant_shift: i32 = if is_cur_buf_hbd(xd) != 0 {
        (*xd).bd - 5
    } else {
        3
    };
    let qstep: i32 = if *((*p).dequant_QTX).offset(1) as i32 >> dequant_shift > 1 {
        *((*p).dequant_QTX).offset(1) as i32 >> dequant_shift
    } else {
        1
    };
    if sse == 0 as i64 {
        if !rate.is_null() {
            *rate = 0;
        }
        if !dist.is_null() {
            *dist = 0 as i64;
        }
        return;
    }
    let sse_norm: f64 = sse as f64 / num_samples as f64;
    let qstepsqr: f64 = qstep as f64 * qstep as f64;
    let xqr: f64 = log2(sse_norm / qstepsqr) as f64;
    let mut rate_dist_f: [f64; 2] = [0.; 2];
    av1_model_rd_curvfit(plane_bsize, sse_norm, xqr, rate_dist_f.as_mut_ptr());
    let dist_f: f64 = rate_dist_f[1] * sse_norm;
    let mut rate_i: i32 = ((if 0.0f64 > rate_dist_f[0] * num_samples as f64 {
        0.0f64
    } else {
        rate_dist_f[0] * num_samples as f64
    }) + 0.5f64) as i32;
    let mut dist_i: i64 = ((if 0.0f64 > dist_f * num_samples as f64 {
        0.0f64
    } else {
        dist_f * num_samples as f64
    }) + 0.5f64) as i64;
    if rate_i == 0 {
        dist_i = sse << 4;
    } else if (rate_i as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + dist_i * (1 << RDDIV_BITS) as i64
        >= (0 as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (sse << 4) * (1 << RDDIV_BITS) as i64
    {
        rate_i = 0;
        dist_i = sse << 4;
    }
    if !rate.is_null() {
        *rate = rate_i;
    }
    if !dist.is_null() {
        *dist = dist_i;
    }
}
#[inline]
unsafe extern "C-unwind" fn model_rd_for_sb(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    plane_from: i32,
    plane_to: i32,
    out_rate_sum: *mut i32,
    out_dist_sum: *mut i64,
    skip_txfm_sb: *mut u8,
    skip_sse_sb: *mut i64,
    plane_rate: *mut i32,
    plane_sse: *mut i64,
    plane_dist: *mut i64,
) {
    let mut plane: i32 = 0;
    let ref_0: i32 = (**((*xd).mi).offset(0)).ref_frame[0] as i32;
    let mut rate_sum: i64 = 0 as i64;
    let mut dist_sum: i64 = 0 as i64;
    let mut total_sse: i64 = 0 as i64;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/model_rd.h\0" as *const u8 as *const core::ffi::c_char,
            219 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"model_rd_for_sb\0"))
                .as_ptr(),
        );
    } else {
    };
    plane = plane_from;
    while plane <= plane_to {
        if plane != 0 && !(*xd).is_chroma_ref {
            break;
        }
        let p: *mut macroblock_plane =
            &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
        let pd: *mut macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
        let plane_bsize: BLOCK_SIZE =
            get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
        if cfg!(debug_assertions) as i32 != 0 && !((plane_bsize as i32) < BLOCK_SIZES_ALL as i32) {
            crate::platform::ferrisma_assert_fail(
                b"plane_bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/model_rd.h\0" as *const u8 as *const core::ffi::c_char,
                227 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"model_rd_for_sb\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let bw: i32 = block_size_wide[plane_bsize as usize] as i32;
        let bh: i32 = block_size_high[plane_bsize as usize] as i32;
        let mut sse: i64 = 0;
        let mut rate: i32 = 0;
        let mut dist: i64 = 0;
        sse = calculate_sse(xd, p, pd, bw, bh);
        model_rd_from_sse(
            cpi,
            x,
            plane_bsize,
            plane,
            sse,
            bw * bh,
            &raw mut rate,
            &raw mut dist,
        );
        if plane == 0 {
            (*x).pred_sse[ref_0 as usize] = (if sse
                < (2147483647 as u32)
                    .wrapping_mul(2 as u32)
                    .wrapping_add(1 as u32) as i64
            {
                sse
            } else {
                (2147483647 as u32)
                    .wrapping_mul(2 as u32)
                    .wrapping_add(1 as u32) as i64
            }) as u32;
        }
        total_sse += sse;
        rate_sum += rate as i64;
        dist_sum += dist;
        if !plane_rate.is_null() {
            *plane_rate.offset(plane as isize) = rate;
        }
        if !plane_sse.is_null() {
            *plane_sse.offset(plane as isize) = sse;
        }
        if !plane_dist.is_null() {
            *plane_dist.offset(plane as isize) = dist;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(rate_sum >= 0 as i64) {
            crate::platform::ferrisma_assert_fail(
                b"rate_sum >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/model_rd.h\0" as *const u8 as *const core::ffi::c_char,
                246 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"model_rd_for_sb\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        plane += 1;
    }
    if !skip_txfm_sb.is_null() {
        *skip_txfm_sb = (total_sse == 0 as i64) as i32 as u8;
    }
    if !skip_sse_sb.is_null() {
        *skip_sse_sb = total_sse << 4;
    }
    rate_sum = if rate_sum < 2147483647 as i64 {
        rate_sum
    } else {
        2147483647 as i64
    };
    *out_rate_sum = rate_sum as i32;
    *out_dist_sum = dist_sum;
}
#[inline]
unsafe extern "C-unwind" fn model_rd_for_sb_with_curvfit(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    plane_from: i32,
    plane_to: i32,
    out_rate_sum: *mut i32,
    out_dist_sum: *mut i64,
    skip_txfm_sb: *mut u8,
    skip_sse_sb: *mut i64,
    plane_rate: *mut i32,
    plane_sse: *mut i64,
    plane_dist: *mut i64,
) {
    let ref_0: i32 = (**((*xd).mi).offset(0)).ref_frame[0] as i32;
    let mut rate_sum: i64 = 0 as i64;
    let mut dist_sum: i64 = 0 as i64;
    let mut total_sse: i64 = 0 as i64;
    let mut plane: i32 = plane_from;
    while plane <= plane_to {
        if plane != 0 && !(*xd).is_chroma_ref {
            break;
        }
        let pd: *mut macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
        let plane_bsize: BLOCK_SIZE =
            get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
        let mut dist: i64 = 0;
        let mut sse: i64 = 0;
        let mut rate: i32 = 0;
        let mut bw: i32 = 0;
        let mut bh: i32 = 0;
        let p: *const macroblock_plane =
            &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
        let block_width: i32 = block_size_wide[plane_bsize as usize] as i32;
        let block_height: i32 = block_size_high[plane_bsize as usize] as i32;
        get_visible_dimensions(
            x,
            plane,
            plane_bsize,
            0,
            0,
            block_width,
            block_height,
            1 != 0,
            &raw mut bw,
            &raw mut bh,
        );
        sse = pixel_dist_visible_only(
            cpi,
            x,
            (*p).src.buf,
            (*p).src.stride,
            (*pd).dst.buf,
            (*pd).dst.stride,
            plane_bsize,
            block_height,
            block_width,
            bh,
            bw,
        ) as i64;
        model_rd_with_curvfit(
            cpi,
            x,
            plane_bsize,
            plane,
            sse,
            bw * bh,
            &raw mut rate,
            &raw mut dist,
        );
        if plane == 0 {
            (*x).pred_sse[ref_0 as usize] = (if sse
                < (2147483647 as u32)
                    .wrapping_mul(2 as u32)
                    .wrapping_add(1 as u32) as i64
            {
                sse
            } else {
                (2147483647 as u32)
                    .wrapping_mul(2 as u32)
                    .wrapping_add(1 as u32) as i64
            }) as u32;
        }
        total_sse += sse;
        rate_sum += rate as i64;
        dist_sum += dist;
        if !plane_rate.is_null() {
            *plane_rate.offset(plane as isize) = rate;
        }
        if !plane_sse.is_null() {
            *plane_sse.offset(plane as isize) = sse;
        }
        if !plane_dist.is_null() {
            *plane_dist.offset(plane as isize) = dist;
        }
        plane += 1;
    }
    if !skip_txfm_sb.is_null() {
        *skip_txfm_sb = (rate_sum == 0 as i64) as i32 as u8;
    }
    if !skip_sse_sb.is_null() {
        *skip_sse_sb = total_sse << 4;
    }
    *out_rate_sum = rate_sum as i32;
    *out_dist_sum = dist_sum;
}
static model_rd_sb_fn: [model_rd_for_sb_type; 2] =
    [Some(model_rd_for_sb), Some(model_rd_for_sb_with_curvfit)];
#[inline]
unsafe extern "C-unwind" fn clamp_mv_to_umv_border_sb(
    xd: *const MACROBLOCKD,
    src_mv: *const MV,
    bw: i32,
    bh: i32,
    ss_x: i32,
    ss_y: i32,
) -> MV {
    let spel_left: i32 = AOM_INTERP_EXTEND + bw << SUBPEL_BITS;
    let spel_right: i32 = spel_left - SUBPEL_SHIFTS;
    let spel_top: i32 = AOM_INTERP_EXTEND + bh << SUBPEL_BITS;
    let spel_bottom: i32 = spel_top - SUBPEL_SHIFTS;
    let mut clamped_mv: MV = {
        let init = mv {
            row: ((*src_mv).row as i32 * (1 << 1 - ss_y)) as i16,
            col: ((*src_mv).col as i32 * (1 << 1 - ss_x)) as i16,
        };
        init
    };
    if cfg!(debug_assertions) as i32 != 0 && !(ss_x <= 1) {
        crate::platform::ferrisma_assert_fail(
            b"ss_x <= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconinter.h\0" as *const u8 as *const core::ffi::c_char,
            360 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"clamp_mv_to_umv_border_sb\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(ss_y <= 1) {
        crate::platform::ferrisma_assert_fail(
            b"ss_y <= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/reconinter.h\0" as *const u8 as *const core::ffi::c_char,
            361 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"clamp_mv_to_umv_border_sb\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mv_limits: SubpelMvLimits = {
        let init = SubpelMvLimits {
            col_min: (*xd).mb_to_left_edge * (1 << 1 - ss_x) - spel_left,
            col_max: (*xd).mb_to_right_edge * (1 << 1 - ss_x) + spel_right,
            row_min: (*xd).mb_to_top_edge * (1 << 1 - ss_y) - spel_top,
            row_max: (*xd).mb_to_bottom_edge * (1 << 1 - ss_y) + spel_bottom,
        };
        init
    };
    clamp_mv(&raw mut clamped_mv, &mv_limits);
    return clamped_mv;
}
#[inline]
unsafe extern "C-unwind" fn set_default_interp_filters(
    mbmi: *mut MB_MODE_INFO,
    frame_interp_filter: InterpFilter,
) {
    (*mbmi).interp_filters =
        av1_broadcast_interp_filter(av1_unswitchable_filter(frame_interp_filter));
}
#[inline]
unsafe extern "C-unwind" fn av1_is_interp_needed(xd: *const MACROBLOCKD) -> i32 {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    if (*mbmi).skip_mode() != 0 {
        return 0;
    }
    if (*mbmi).motion_mode as i32 == WARPED_CAUSAL as i32 {
        return 0;
    }
    if is_nontrans_global_motion(xd, *((*xd).mi).offset(0)) != 0 {
        return 0;
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn is_interp_filter_good_match(
    st: *const INTERPOLATION_FILTER_STATS,
    mi: *mut MB_MODE_INFO,
    skip_level: i32,
) -> i32 {
    let is_comp: i32 = has_second_ref(mi) as i32;
    let mut i: i32 = 0;
    i = 0;
    while i < 1 + is_comp {
        if (*st).ref_frames[i as usize] as i32 != (*mi).ref_frame[i as usize] as i32 {
            return i32::MAX;
        }
        i += 1;
    }
    if skip_level == 1 && is_comp != 0 {
        if (*st).comp_type as i32 != (*mi).interinter_comp.type_0 as i32 {
            return i32::MAX;
        }
        if (*st).compound_idx != (*mi).compound_idx() as i32 {
            return i32::MAX;
        }
    }
    let mut mv_diff: i32 = 0;
    i = 0;
    while i < 1 + is_comp {
        mv_diff += abs(
            (*st).mv[i as usize].as_mv.row as i32 - (*mi).mv[i as usize].as_mv.row as i32
        ) + abs(
            (*st).mv[i as usize].as_mv.col as i32 - (*mi).mv[i as usize].as_mv.col as i32
        );
        i += 1;
    }
    return mv_diff;
}
#[inline]
unsafe extern "C-unwind" fn save_interp_filter_search_stat(
    mbmi: *mut MB_MODE_INFO,
    rd: i64,
    pred_sse: u32,
    interp_filter_stats: *mut INTERPOLATION_FILTER_STATS,
    mut interp_filter_stats_idx: i32,
) -> i32 {
    if interp_filter_stats_idx < MAX_INTERP_FILTER_STATS {
        let stat: INTERPOLATION_FILTER_STATS = {
            let init = INTERPOLATION_FILTER_STATS {
                filters: (*mbmi).interp_filters,
                mv: [(*mbmi).mv[0], (*mbmi).mv[1]],
                ref_frames: [(*mbmi).ref_frame[0], (*mbmi).ref_frame[1]],
                comp_type: (*mbmi).interinter_comp.type_0,
                compound_idx: (*mbmi).compound_idx() as i32,
                rd: rd,
                pred_sse: pred_sse,
            };
            init
        };
        *interp_filter_stats.offset(interp_filter_stats_idx as isize) = stat;
        interp_filter_stats_idx += 1;
    }
    return interp_filter_stats_idx;
}
#[inline]
unsafe extern "C-unwind" fn find_interp_filter_in_stats(
    mbmi: *mut MB_MODE_INFO,
    interp_filter_stats: *mut INTERPOLATION_FILTER_STATS,
    interp_filter_stats_idx: i32,
    skip_level: i32,
) -> i32 {
    let thr: [[i32; 2]; 2] = [[0, 0], [3, 7]];
    let is_comp: i32 = has_second_ref(mbmi) as i32;
    let mut best: i32 = i32::MAX;
    let mut match_0: i32 = -1;
    let mut j: i32 = 0;
    while j < interp_filter_stats_idx {
        let st: *const INTERPOLATION_FILTER_STATS =
            &raw mut *interp_filter_stats.offset(j as isize) as *mut INTERPOLATION_FILTER_STATS;
        let mv_diff: i32 = is_interp_filter_good_match(st, mbmi, skip_level) as i32;
        if mv_diff == 0 {
            match_0 = j;
            break;
        } else {
            if mv_diff < best && mv_diff <= thr[(skip_level - 1) as usize][is_comp as usize] {
                best = mv_diff;
                match_0 = j;
            }
            j += 1;
        }
    }
    if match_0 != -1 {
        (*mbmi).interp_filters = (*interp_filter_stats.offset(match_0 as isize)).filters;
        return match_0;
    }
    return -1;
}
unsafe extern "C-unwind" fn find_interp_filter_match(
    mbmi: *mut MB_MODE_INFO,
    cpi: *const AV1_COMP,
    assign_filter: InterpFilter,
    need_search: i32,
    interp_filter_stats: *mut INTERPOLATION_FILTER_STATS,
    interp_filter_stats_idx: i32,
) -> i32 {
    let mut match_found_idx: i32 = -1;
    if (*cpi).sf.interp_sf.use_interp_filter != 0 && need_search != 0 {
        match_found_idx = find_interp_filter_in_stats(
            mbmi,
            interp_filter_stats,
            interp_filter_stats_idx,
            (*cpi).sf.interp_sf.use_interp_filter,
        );
    }
    if need_search == 0 || match_found_idx == -1 {
        set_default_interp_filters(mbmi, assign_filter);
    }
    return match_found_idx;
}
#[inline]
unsafe extern "C-unwind" fn get_switchable_rate(
    x: *mut MACROBLOCK,
    filters: int_interpfilters,
    ctx: *const i32,
    dual_filter: i32,
) -> i32 {
    let filter0: InterpFilter = filters.as_filters.y_filter as InterpFilter;
    let mut inter_filter_cost: i32 =
        (*x).mode_costs.switchable_interp_costs[*ctx.offset(0) as usize][filter0 as usize];
    if dual_filter != 0 {
        let filter1: InterpFilter = filters.as_filters.x_filter as InterpFilter;
        inter_filter_cost +=
            (*x).mode_costs.switchable_interp_costs[*ctx.offset(1) as usize][filter1 as usize];
    }
    return SWITCHABLE_INTERP_RATE_FACTOR * inter_filter_cost;
}
#[inline]
unsafe extern "C-unwind" fn interp_model_rd_eval(
    x: *mut MACROBLOCK,
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    orig_dst: *const BUFFER_SET,
    plane_from: i32,
    plane_to: i32,
    rd_stats: *mut RD_STATS,
    is_skip_build_pred: i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mut tmp_rd_stats: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_init_rd_stats(&raw mut tmp_rd_stats);
    if is_skip_build_pred == 0 {
        let mi_row: i32 = (*xd).mi_row;
        let mi_col: i32 = (*xd).mi_col;
        av1_enc_build_inter_predictor(
            cm, xd, mi_row, mi_col, orig_dst, bsize, plane_from, plane_to,
        );
    }
    (model_rd_sb_fn[(if (*cpi).sf.rt_sf.use_simple_rd_model != 0 {
        MODELRD_LEGACY as i32
    } else {
        MODELRD_TYPE_INTERP_FILTER
    }) as usize])
        .expect("non-null function pointer")(
        cpi,
        bsize,
        x,
        xd,
        plane_from,
        plane_to,
        &raw mut tmp_rd_stats.rate,
        &raw mut tmp_rd_stats.dist,
        &raw mut tmp_rd_stats.skip_txfm,
        &raw mut tmp_rd_stats.sse,
        0 as *mut i32,
        0 as *mut i64,
        0 as *mut i64,
    );
    av1_merge_rd_stats(rd_stats, &raw mut tmp_rd_stats);
}
#[inline]
unsafe extern "C-unwind" fn interpolation_filter_rd(
    x: *mut MACROBLOCK,
    cpi: *const AV1_COMP,
    tile_data: *const TileDataEnc,
    bsize: BLOCK_SIZE,
    orig_dst: *const BUFFER_SET,
    rd: *mut i64,
    rd_stats_luma: *mut RD_STATS,
    rd_stats: *mut RD_STATS,
    switchable_rate: *mut i32,
    dst_bufs: *mut *const BUFFER_SET,
    filter_idx: i32,
    switchable_ctx: *const i32,
    skip_pred: i32,
) -> i64 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let interp_search_flags: *const InterpSearchFlags = &(*cpi).interp_search_flags;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mut this_rd_stats_luma: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut this_rd_stats: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_init_rd_stats(&raw mut this_rd_stats_luma);
    this_rd_stats = *rd_stats_luma;
    let last_best: int_interpfilters = (*mbmi).interp_filters;
    (*mbmi).interp_filters = filter_sets[filter_idx as usize];
    let is_sharp: i32 = ((*mbmi).interp_filters.as_filters.x_filter as i32 == MULTITAP_SHARP as i32
        || (*mbmi).interp_filters.as_filters.y_filter as i32 == MULTITAP_SHARP as i32)
        as i32;
    let mul: i32 = if is_sharp != 0 && (*cpi).sf.interp_sf.use_more_sharp_interp != 0 {
        90
    } else {
        100
    };
    let tmp_rs: i32 = get_switchable_rate(
        x,
        (*mbmi).interp_filters,
        switchable_ctx,
        (*(*cm).seq_params).enable_dual_filter as i32,
    ) as i32;
    let min_rd: i64 = (tmp_rs as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + (0 * (1 << RDDIV_BITS)) as i64;
    if min_rd * mul as i64 / 100 as i64 > *rd {
        (*mbmi).interp_filters = last_best;
        return 0 as i64;
    }
    if cfg!(debug_assertions) as i32 != 0 && !((*rd_stats_luma).rate >= 0 && (*rd_stats).rate >= 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"(rd_stats_luma->rate >= 0) && (rd_stats->rate >= 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8 as *const core::ffi::c_char,
            191 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"interpolation_filter_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*rd_stats_luma).dist >= 0 as i64 && (*rd_stats).dist >= 0 as i64)
    {
        crate::platform::ferrisma_assert_fail(
            b"(rd_stats_luma->dist >= 0) && (rd_stats->dist >= 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8 as *const core::ffi::c_char,
            192 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"interpolation_filter_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*rd_stats_luma).sse >= 0 as i64 && (*rd_stats).sse >= 0 as i64)
    {
        crate::platform::ferrisma_assert_fail(
            b"(rd_stats_luma->sse >= 0) && (rd_stats->sse >= 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8 as *const core::ffi::c_char,
            193 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"interpolation_filter_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*rd_stats_luma).skip_txfm as i32 == 0 || (*rd_stats_luma).skip_txfm as i32 == 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"(rd_stats_luma->skip_txfm == 0) || (rd_stats_luma->skip_txfm == 1)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8 as *const core::ffi::c_char,
            194 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"interpolation_filter_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*rd_stats).skip_txfm as i32 == 0 || (*rd_stats).skip_txfm as i32 == 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"(rd_stats->skip_txfm == 0) || (rd_stats->skip_txfm == 1)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8 as *const core::ffi::c_char,
            195 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"interpolation_filter_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(skip_pred >= 0 && skip_pred <= (*interp_search_flags).default_interp_skip_flags)
    {
        crate::platform::ferrisma_assert_fail(
            b"(skip_pred >= 0) && (skip_pred <= interp_search_flags->default_interp_skip_flags)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8 as *const core::ffi::c_char,
            197 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"interpolation_filter_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let tmp_skip_pred: i32 = if skip_pred == (*interp_search_flags).default_interp_skip_flags {
        INTERP_SKIP_LUMA_SKIP_CHROMA as i32
    } else {
        skip_pred
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(!(tmp_skip_pred == INTERP_EVAL_LUMA_SKIP_CHROMA as i32)
            || (*cpi).sf.interp_sf.skip_model_rd_uv != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(tmp_skip_pred == INTERP_EVAL_LUMA_SKIP_CHROMA, cpi->sf.interp_sf.skip_model_rd_uv)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8
                as *const core::ffi::c_char,
            211 as u32,
            (::core::mem::transmute::<
                [u8; 24],
                [core::ffi::c_char; 24],
            >(*b"interpolation_filter_rd\0"))
                .as_ptr(),
        );
    } else {
    };
    if tmp_skip_pred == INTERP_SKIP_LUMA_SKIP_CHROMA as i32 {
        this_rd_stats = *rd_stats;
    } else {
        if tmp_skip_pred == INTERP_EVAL_LUMA_EVAL_CHROMA as i32
            || tmp_skip_pred == INTERP_EVAL_LUMA_SKIP_CHROMA as i32
        {
            interp_model_rd_eval(
                x,
                cpi,
                bsize,
                orig_dst,
                AOM_PLANE_Y,
                AOM_PLANE_Y,
                &raw mut this_rd_stats_luma,
                0,
            );
            this_rd_stats = this_rd_stats_luma;
        }
        if tmp_skip_pred == INTERP_EVAL_LUMA_EVAL_CHROMA as i32
            || tmp_skip_pred == INTERP_SKIP_LUMA_EVAL_CHROMA as i32
        {
            let mut plane: i32 = 1;
            while plane < num_planes {
                let tmp_rd: i64 = ((tmp_rs + this_rd_stats.rate) as i64 * (*x).rdmult as i64
                    + (1 << 9 >> 1) as i64
                    >> 9)
                    + this_rd_stats.dist * (1 << RDDIV_BITS) as i64;
                if tmp_rd * mul as i64 / 100 as i64 >= *rd {
                    (*mbmi).interp_filters = last_best;
                    return 0 as i64;
                }
                interp_model_rd_eval(
                    x,
                    cpi,
                    bsize,
                    orig_dst,
                    plane,
                    plane,
                    &raw mut this_rd_stats,
                    0,
                );
                plane += 1;
            }
        }
    }
    let tmp_rd_0: i64 =
        ((tmp_rs + this_rd_stats.rate) as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + this_rd_stats.dist * (1 << RDDIV_BITS) as i64;
    if (tmp_rd_0 * mul as i64 / 100 as i64) < *rd {
        *rd = tmp_rd_0;
        *switchable_rate = tmp_rs;
        if skip_pred != (*interp_search_flags).default_interp_skip_flags {
            if skip_pred == INTERP_EVAL_LUMA_EVAL_CHROMA as i32 {
                *rd_stats_luma = this_rd_stats_luma;
                *rd_stats = this_rd_stats;
                (*x).recalc_luma_mc_data = 0;
            } else if skip_pred == INTERP_SKIP_LUMA_EVAL_CHROMA as i32 {
                *rd_stats = this_rd_stats;
                (*x).recalc_luma_mc_data ^= 1;
            }
            swap_dst_buf(xd, dst_bufs, num_planes);
        }
        return 1 as i64;
    }
    (*mbmi).interp_filters = last_best;
    return 0 as i64;
}
#[inline]
unsafe extern "C-unwind" fn is_pred_filter_search_allowed(
    cpi: *const AV1_COMP,
    xd: *mut MACROBLOCKD,
    bsize: BLOCK_SIZE,
    af: *mut int_interpfilters,
    lf: *mut int_interpfilters,
) -> INTERP_PRED_TYPE {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let above_mbmi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mbmi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let bsl: i32 = mi_size_wide_log2[bsize as usize] as i32;
    let mut is_horiz_eq: i32 = 0;
    let mut is_vert_eq: i32 = 0;
    if !above_mbmi.is_null() && is_inter_block(above_mbmi) != 0 {
        *af = (*above_mbmi).interp_filters;
    }
    if !left_mbmi.is_null() && is_inter_block(left_mbmi) != 0 {
        *lf = (*left_mbmi).interp_filters;
    }
    if (*af).as_filters.x_filter as i32 != INTERP_INVALID as i32 {
        is_horiz_eq = ((*af).as_filters.x_filter as i32 == (*lf).as_filters.x_filter as i32) as i32;
    }
    if (*af).as_filters.y_filter as i32 != INTERP_INVALID as i32 {
        is_vert_eq = ((*af).as_filters.y_filter as i32 == (*lf).as_filters.y_filter as i32) as i32;
    }
    let pred_filter_type: INTERP_PRED_TYPE = ((is_vert_eq << 1) + is_horiz_eq) as INTERP_PRED_TYPE;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mut pred_filter_enable: i32 = if (*cpi).sf.interp_sf.cb_pred_filter_search != 0 {
        (mi_row + mi_col >> bsl) + get_chessboard_index((*cm).current_frame.frame_number as i32)
            & 0x1
    } else {
        0
    };
    pred_filter_enable &= (is_horiz_eq != 0 || is_vert_eq != 0) as i32;
    return (pred_filter_enable * pred_filter_type as i32) as INTERP_PRED_TYPE;
}
unsafe extern "C-unwind" fn find_best_interp_rd_facade(
    x: *mut MACROBLOCK,
    cpi: *const AV1_COMP,
    tile_data: *const TileDataEnc,
    bsize: BLOCK_SIZE,
    orig_dst: *const BUFFER_SET,
    rd: *mut i64,
    rd_stats_y: *mut RD_STATS,
    rd_stats: *mut RD_STATS,
    switchable_rate: *mut i32,
    dst_bufs: *mut *const BUFFER_SET,
    switchable_ctx: *const i32,
    skip_pred: i32,
    allow_interp_mask: u16,
    is_w4_or_h4: i32,
) -> DUAL_FILTER_TYPE {
    let mut tmp_skip_pred: i32 = skip_pred;
    let mut best_filt_type: DUAL_FILTER_TYPE = REG_REG as i32 as DUAL_FILTER_TYPE;
    if allow_interp_mask as i32 == 0 {
        return best_filt_type;
    }
    tmp_skip_pred = if is_w4_or_h4 != 0 {
        (*cpi).interp_search_flags.default_interp_skip_flags
    } else {
        skip_pred
    };
    let mut filt_type: i32 = SHARP_SHARP as i32;
    while filt_type >= REG_REG as i32 {
        let is_filter_allowed: i32 =
            get_interp_filter_allowed_mask(allow_interp_mask, filt_type as DUAL_FILTER_TYPE) as i32;
        if is_filter_allowed != 0 {
            if interpolation_filter_rd(
                x,
                cpi,
                tile_data,
                bsize,
                orig_dst,
                rd,
                rd_stats_y,
                rd_stats,
                switchable_rate,
                dst_bufs,
                filt_type,
                switchable_ctx,
                tmp_skip_pred,
            ) != 0
            {
                best_filt_type = filt_type as DUAL_FILTER_TYPE;
            }
        }
        tmp_skip_pred = skip_pred;
        filt_type -= 1;
    }
    return best_filt_type;
}
#[inline]
unsafe extern "C-unwind" fn pred_dual_interp_filter_rd(
    x: *mut MACROBLOCK,
    cpi: *const AV1_COMP,
    tile_data: *const TileDataEnc,
    bsize: BLOCK_SIZE,
    orig_dst: *const BUFFER_SET,
    rd: *mut i64,
    rd_stats_y: *mut RD_STATS,
    rd_stats: *mut RD_STATS,
    switchable_rate: *mut i32,
    dst_bufs: *mut *const BUFFER_SET,
    switchable_ctx: *const i32,
    skip_pred: i32,
    pred_filt_type: INTERP_PRED_TYPE,
    af: *mut int_interpfilters,
    lf: *mut int_interpfilters,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !(pred_filt_type as i32 > INTERP_HORZ_NEQ_VERT_NEQ as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"pred_filt_type > INTERP_HORZ_NEQ_VERT_NEQ\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8 as *const core::ffi::c_char,
            355 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"pred_dual_interp_filter_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((pred_filt_type as i32) < INTERP_PRED_TYPE_ALL as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"pred_filt_type < INTERP_PRED_TYPE_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8 as *const core::ffi::c_char,
            356 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"pred_dual_interp_filter_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut allowed_interp_mask: u16 = 0 as u16;
    if pred_filt_type as i32 == INTERP_HORZ_EQ_VERT_NEQ as i32 {
        allowed_interp_mask = av1_interp_dual_filt_mask[(pred_filt_type as i32 - 1) as usize]
            [(*af).as_filters.x_filter as usize];
    } else if pred_filt_type as i32 == INTERP_HORZ_NEQ_VERT_EQ as i32 {
        allowed_interp_mask = av1_interp_dual_filt_mask[(pred_filt_type as i32 - 1) as usize]
            [(*af).as_filters.y_filter as usize];
    } else {
        let filt_type: i32 = (*af).as_filters.x_filter as i32
            + (*af).as_filters.y_filter as i32 * SWITCHABLE_FILTERS as i32;
        set_interp_filter_allowed_mask(&raw mut allowed_interp_mask, filt_type as DUAL_FILTER_TYPE);
    }
    reset_interp_filter_allowed_mask(
        &raw mut allowed_interp_mask,
        REG_REG as i32 as DUAL_FILTER_TYPE,
    );
    find_best_interp_rd_facade(
        x,
        cpi,
        tile_data,
        bsize,
        orig_dst,
        rd,
        rd_stats_y,
        rd_stats,
        switchable_rate,
        dst_bufs,
        switchable_ctx,
        skip_pred,
        allowed_interp_mask,
        0,
    );
}
#[inline]
unsafe extern "C-unwind" fn fast_dual_interp_filter_rd(
    x: *mut MACROBLOCK,
    cpi: *const AV1_COMP,
    tile_data: *const TileDataEnc,
    bsize: BLOCK_SIZE,
    orig_dst: *const BUFFER_SET,
    rd: *mut i64,
    rd_stats_y: *mut RD_STATS,
    rd_stats: *mut RD_STATS,
    switchable_rate: *mut i32,
    dst_bufs: *mut *const BUFFER_SET,
    switchable_ctx: *const i32,
    skip_hor: i32,
    skip_ver: i32,
) {
    let interp_search_flags: *const InterpSearchFlags = &(*cpi).interp_search_flags;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mut pred_filter_type: INTERP_PRED_TYPE =
        INTERP_HORZ_NEQ_VERT_NEQ as i32 as INTERP_PRED_TYPE;
    let mut af: int_interpfilters = av1_broadcast_interp_filter(INTERP_INVALID);
    let mut lf: int_interpfilters = af;
    if have_newmv_in_inter_mode((*mbmi).mode) == 0 {
        pred_filter_type = is_pred_filter_search_allowed(cpi, xd, bsize, &raw mut af, &raw mut lf);
    }
    if pred_filter_type != 0 {
        pred_dual_interp_filter_rd(
            x,
            cpi,
            tile_data,
            bsize,
            orig_dst,
            rd,
            rd_stats_y,
            rd_stats,
            switchable_rate,
            dst_bufs,
            switchable_ctx,
            skip_hor & skip_ver,
            pred_filter_type,
            &raw mut af,
            &raw mut lf,
        );
    } else {
        let bw: i32 = block_size_wide[bsize as usize] as i32;
        let bh: i32 = block_size_high[bsize as usize] as i32;
        let mut best_dual_mode: i32 = 0;
        let mut skip_pred: i32 = if bw <= 4 {
            (*interp_search_flags).default_interp_skip_flags
        } else {
            skip_hor
        };
        let mut i: i32 = SWITCHABLE_FILTERS as i32 - 1;
        while i >= 1 {
            if interpolation_filter_rd(
                x,
                cpi,
                tile_data,
                bsize,
                orig_dst,
                rd,
                rd_stats_y,
                rd_stats,
                switchable_rate,
                dst_bufs,
                i,
                switchable_ctx,
                skip_pred,
            ) != 0
            {
                best_dual_mode = i;
            }
            skip_pred = skip_hor;
            i -= 1;
        }
        skip_pred = if bh <= 4 {
            (*interp_search_flags).default_interp_skip_flags
        } else {
            skip_ver
        };
        let mut i_0: i32 = best_dual_mode + SWITCHABLE_FILTERS as i32 * 2;
        while i_0 >= best_dual_mode + SWITCHABLE_FILTERS as i32 {
            interpolation_filter_rd(
                x,
                cpi,
                tile_data,
                bsize,
                orig_dst,
                rd,
                rd_stats_y,
                rd_stats,
                switchable_rate,
                dst_bufs,
                i_0,
                switchable_ctx,
                skip_pred,
            );
            skip_pred = skip_ver;
            i_0 -= SWITCHABLE_FILTERS as i32;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn find_best_non_dual_interp_filter(
    x: *mut MACROBLOCK,
    cpi: *const AV1_COMP,
    tile_data: *const TileDataEnc,
    bsize: BLOCK_SIZE,
    orig_dst: *const BUFFER_SET,
    rd: *mut i64,
    rd_stats_y: *mut RD_STATS,
    rd_stats: *mut RD_STATS,
    switchable_rate: *mut i32,
    dst_bufs: *mut *const BUFFER_SET,
    switchable_ctx: *const i32,
    skip_ver: i32,
    skip_hor: i32,
) {
    let interp_search_flags: *const InterpSearchFlags = &(*cpi).interp_search_flags;
    let mut i: i8 = 0;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mut interp_filter_search_mask: u16 = (*interp_search_flags).interp_filter_search_mask;
    if (*cpi).sf.interp_sf.adaptive_interp_filter_search == 2 {
        let update_type: FRAME_UPDATE_TYPE = get_frame_update_type(
            &raw mut (*(*cpi).ppi).gf_group,
            (*cpi).gf_frame_index as i32,
        ) as FRAME_UPDATE_TYPE;
        let ctx0: i32 = av1_get_pred_context_switchable_interp(xd, 0) as i32;
        let ctx1: i32 = av1_get_pred_context_switchable_interp(xd, 1) as i32;
        let use_actual_frame_probs: i32 = 1;
        let mut switchable_interp_p0: *const i32 = 0 as *const i32;
        let mut switchable_interp_p1: *const i32 = 0 as *const i32;
        if use_actual_frame_probs != 0 {
            switchable_interp_p0 = ((*(*cpi).ppi).frame_probs.switchable_interp_probs
                [update_type as usize][ctx0 as usize])
                .as_mut_ptr();
            switchable_interp_p1 = ((*(*cpi).ppi).frame_probs.switchable_interp_probs
                [update_type as usize][ctx1 as usize])
                .as_mut_ptr();
        }
        static thr: [i32; 7] = [0, 8, 8, 8, 8, 0, 8];
        let thresh: i32 = thr[update_type as usize];
        i = 0 as i8;
        while (i as i32) < SWITCHABLE_FILTERS as i32 {
            if cfg!(debug_assertions) as i32 != 0
                && !(*switchable_interp_p0.offset(i as isize)
                    == *switchable_interp_p1.offset(i as isize))
            {
                crate::platform::ferrisma_assert_fail(
                    b"switchable_interp_p0[i] == switchable_interp_p1[i]\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    479 as u32,
                    (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                        *b"find_best_non_dual_interp_filter\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if *switchable_interp_p0.offset(i as isize) < thresh
                && *switchable_interp_p1.offset(i as isize) < thresh
            {
                let filt_type: DUAL_FILTER_TYPE =
                    (i as i32 + SWITCHABLE_FILTERS as i32 * i as i32) as DUAL_FILTER_TYPE;
                reset_interp_filter_allowed_mask(&raw mut interp_filter_search_mask, filt_type);
            }
            if (*cpi).oxcf.algo_cfg.sharpness == 3 && i as i32 == EIGHTTAP_SMOOTH as i32 {
                let filt_type_0: DUAL_FILTER_TYPE =
                    (i as i32 + SWITCHABLE_FILTERS as i32 * i as i32) as DUAL_FILTER_TYPE;
                reset_interp_filter_allowed_mask(&raw mut interp_filter_search_mask, filt_type_0);
            }
            i += 1;
        }
    }
    if cfg!(debug_assertions) as i32 != 0
        && !((**((*x).e_mbd.mi).offset(0)).interp_filters.as_int == filter_sets[0].as_int)
    {
        crate::platform::ferrisma_assert_fail(
            b"x->e_mbd.mi[0]->interp_filters.as_int == filter_sets[0].as_int\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8 as *const core::ffi::c_char,
            495 as u32,
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"find_best_non_dual_interp_filter\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if skip_hor & skip_ver != (*interp_search_flags).default_interp_skip_flags {
        let mut pred_filter_type: INTERP_PRED_TYPE =
            INTERP_HORZ_NEQ_VERT_NEQ as i32 as INTERP_PRED_TYPE;
        let mut af: int_interpfilters = av1_broadcast_interp_filter(INTERP_INVALID);
        let mut lf: int_interpfilters = af;
        pred_filter_type = is_pred_filter_search_allowed(cpi, xd, bsize, &raw mut af, &raw mut lf);
        if pred_filter_type != 0 {
            if cfg!(debug_assertions) as i32 != 0
                && !(af.as_filters.x_filter as i32 != INTERP_INVALID as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"af.as_filters.x_filter != INTERP_INVALID\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    503 as u32,
                    (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                        *b"find_best_non_dual_interp_filter\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let filter_idx: i32 = SWITCHABLE as i32 * af.as_filters.x_filter as i32;
            if cfg!(debug_assertions) as i32 != 0
                && !(filter_sets[filter_idx as usize].as_filters.x_filter as i32
                    == filter_sets[filter_idx as usize].as_filters.y_filter as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"filter_sets[filter_idx].as_filters.x_filter == filter_sets[filter_idx].as_filters.y_filter\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    507 as u32,
                    (::core::mem::transmute::<
                        [u8; 33],
                        [core::ffi::c_char; 33],
                    >(*b"find_best_non_dual_interp_filter\0"))
                        .as_ptr(),
                );
            } else {
            };
            if (*cpi).sf.interp_sf.adaptive_interp_filter_search != 0
                && get_interp_filter_allowed_mask(
                    interp_filter_search_mask,
                    filter_idx as DUAL_FILTER_TYPE,
                ) == 0
            {
                return;
            }
            if filter_idx != 0 {
                interpolation_filter_rd(
                    x,
                    cpi,
                    tile_data,
                    bsize,
                    orig_dst,
                    rd,
                    rd_stats_y,
                    rd_stats,
                    switchable_rate,
                    dst_bufs,
                    filter_idx,
                    switchable_ctx,
                    skip_hor & skip_ver,
                );
            }
            return;
        }
    }
    if bsize as i32 == BLOCK_4X4 as i32
        || block_size_wide[bsize as usize] as i32 == 4
            && skip_ver == (*interp_search_flags).default_interp_skip_flags
        || block_size_high[bsize as usize] as i32 == 4
            && skip_hor == (*interp_search_flags).default_interp_skip_flags
    {
        let skip_pred: i32 = skip_hor & skip_ver;
        let mut allowed_interp_mask: u16 = 0 as u16;
        set_interp_filter_allowed_mask(
            &raw mut allowed_interp_mask,
            SHARP_SHARP as i32 as DUAL_FILTER_TYPE,
        );
        set_interp_filter_allowed_mask(
            &raw mut allowed_interp_mask,
            SMOOTH_SMOOTH as i32 as DUAL_FILTER_TYPE,
        );
        if (*cpi).sf.interp_sf.adaptive_interp_filter_search != 0 {
            allowed_interp_mask =
                (allowed_interp_mask as i32 & interp_filter_search_mask as i32) as u16;
        }
        find_best_interp_rd_facade(
            x,
            cpi,
            tile_data,
            bsize,
            orig_dst,
            rd,
            rd_stats_y,
            rd_stats,
            switchable_rate,
            dst_bufs,
            switchable_ctx,
            skip_pred,
            allowed_interp_mask,
            1,
        );
    } else {
        let skip_pred_0: i32 = skip_hor & skip_ver;
        i = (SWITCHABLE_FILTERS as i32 + 1) as i8;
        while (i as i32) < SWITCHABLE_FILTERS as i32 * SWITCHABLE_FILTERS as i32 {
            if cfg!(debug_assertions) as i32 != 0
                && !(filter_sets[i as usize].as_filters.x_filter as i32
                    == filter_sets[i as usize].as_filters.y_filter as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"filter_sets[i].as_filters.x_filter == filter_sets[i].as_filters.y_filter\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    556 as u32,
                    (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                        *b"find_best_non_dual_interp_filter\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if !((*cpi).sf.interp_sf.adaptive_interp_filter_search != 0
                && get_interp_filter_allowed_mask(interp_filter_search_mask, i as DUAL_FILTER_TYPE)
                    == 0)
            {
                interpolation_filter_rd(
                    x,
                    cpi,
                    tile_data,
                    bsize,
                    orig_dst,
                    rd,
                    rd_stats_y,
                    rd_stats,
                    switchable_rate,
                    dst_bufs,
                    i as i32,
                    switchable_ctx,
                    skip_pred_0,
                );
                if (*cpi).sf.interp_sf.skip_sharp_interp_filter_search != 0
                    && skip_pred_0 != (*interp_search_flags).default_interp_skip_flags
                {
                    if (*mbmi).interp_filters.as_int
                        == filter_sets[SMOOTH_SMOOTH as i32 as usize].as_int
                    {
                        break;
                    }
                }
            }
            i = (i as i32 + (SWITCHABLE_FILTERS as i32 + 1)) as i8;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn calc_interp_skip_pred_flag(
    x: *mut MACROBLOCK,
    cpi: *const AV1_COMP,
    skip_hor: *mut i32,
    skip_ver: *mut i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let is_compound: i32 = has_second_ref(mbmi) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(is_intrabc_block(mbmi) == 0) {
        crate::platform::ferrisma_assert_fail(
            b"is_intrabc_block(mbmi) == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8 as *const core::ffi::c_char,
            586 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"calc_interp_skip_pred_flag\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut ref_0: i32 = 0;
    while ref_0 < 1 + is_compound {
        let sf: *const scale_factors =
            get_ref_scale_factors_const(cm, (*mbmi).ref_frame[ref_0 as usize])
                as *const scale_factors;
        if av1_is_scaled(sf) != 0 {
            *skip_hor = 0;
            *skip_ver = 0;
            break;
        } else {
            let mv: MV = (*mbmi).mv[ref_0 as usize].as_mv;
            let mut skip_hor_plane: i32 = 0;
            let mut skip_ver_plane: i32 = 0;
            let mut plane_idx: i32 = 0;
            while plane_idx
                < (if 1 > num_planes - 1 {
                    1
                } else {
                    num_planes - 1
                })
            {
                let pd: *mut macroblockd_plane =
                    &raw mut *((*xd).plane).as_mut_ptr().offset(plane_idx as isize)
                        as *mut macroblockd_plane;
                let bw: i32 = (*pd).width as i32;
                let bh: i32 = (*pd).height as i32;
                let mv_q4: MV = clamp_mv_to_umv_border_sb(
                    xd,
                    &mv,
                    bw,
                    bh,
                    (*pd).subsampling_x,
                    (*pd).subsampling_y,
                ) as MV;
                let sub_x: i32 = (mv_q4.col as i32 & SUBPEL_MASK) << SCALE_EXTRA_BITS;
                let sub_y: i32 = (mv_q4.row as i32 & SUBPEL_MASK) << SCALE_EXTRA_BITS;
                skip_hor_plane |= ((sub_x == 0) as i32) << plane_idx;
                skip_ver_plane |= ((sub_y == 0) as i32) << plane_idx;
                plane_idx += 1;
            }
            *skip_hor &= skip_hor_plane;
            *skip_ver &= skip_ver_plane;
            if cfg!(debug_assertions) as i32 != 0 && !(*skip_hor != 2) {
                crate::platform::ferrisma_assert_fail(
                    b"*skip_hor != 2\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    614 as u32,
                    (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                        *b"calc_interp_skip_pred_flag\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0 && !(*skip_ver != 2) {
                crate::platform::ferrisma_assert_fail(
                    b"*skip_ver != 2\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8
                        as *const core::ffi::c_char,
                    615 as u32,
                    (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                        *b"calc_interp_skip_pred_flag\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            ref_0 += 1;
        }
    }
    if is_compound != 0
        && (*mbmi).compound_idx() as i32 == 1
        && (*mbmi).interinter_comp.type_0 as i32 == COMPOUND_DIFFWTD as i32
    {
        if cfg!(debug_assertions) as i32 != 0 && !((*mbmi).comp_group_idx() as i32 == 1) {
            crate::platform::ferrisma_assert_fail(
                b"mbmi->comp_group_idx == 1\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                625 as u32,
                (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                    *b"calc_interp_skip_pred_flag\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if *skip_hor == 0 && *skip_ver == 1 {
            *skip_ver = 0;
        }
    }
    if (*cpi).sf.interp_sf.skip_model_rd_uv != 0 && num_planes > 1 {
        *skip_hor |= INTERP_EVAL_LUMA_SKIP_CHROMA as i32;
        *skip_ver |= INTERP_EVAL_LUMA_SKIP_CHROMA as i32;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_interpolation_filter_search"
)]
pub unsafe extern "C-unwind" fn av1_interpolation_filter_search(
    x: *mut MACROBLOCK,
    cpi: *const AV1_COMP,
    tile_data: *const TileDataEnc,
    bsize: BLOCK_SIZE,
    tmp_dst: *const BUFFER_SET,
    orig_dst: *const BUFFER_SET,
    rd: *mut i64,
    switchable_rate: *mut i32,
    skip_build_pred: *mut i32,
    args: *mut HandleInterModeArgs,
    ref_best_rd: i64,
) -> i64 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let interp_search_flags: *const InterpSearchFlags = &(*cpi).interp_search_flags;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let need_search: i32 = av1_is_interp_needed(xd) as i32;
    let ref_frame: i32 = (**((*xd).mi).offset(0)).ref_frame[0] as i32;
    let skip_model_rd_uv: i32 = (*cpi).sf.interp_sf.skip_model_rd_uv;
    let mut rd_stats_luma: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut rd_stats: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_init_rd_stats(&raw mut rd_stats_luma);
    av1_init_rd_stats(&raw mut rd_stats);
    let mut match_found_idx: i32 = -1;
    let assign_filter: InterpFilter = (*cm).features.interp_filter;
    match_found_idx = find_interp_filter_match(
        mbmi,
        cpi,
        assign_filter,
        need_search,
        ((*args).interp_filter_stats).as_mut_ptr(),
        (*args).interp_filter_stats_idx,
    );
    if match_found_idx != -1 {
        *rd = (*args).interp_filter_stats[match_found_idx as usize].rd;
        (*x).pred_sse[ref_frame as usize] =
            (*args).interp_filter_stats[match_found_idx as usize].pred_sse;
        *skip_build_pred = INTERP_EVAL_LUMA_EVAL_CHROMA as i32;
        return 0 as i64;
    }
    let mut switchable_ctx: [i32; 2] = [0; 2];
    switchable_ctx[0] = av1_get_pred_context_switchable_interp(xd, 0);
    switchable_ctx[1] = av1_get_pred_context_switchable_interp(xd, 1);
    *switchable_rate = get_switchable_rate(
        x,
        (*mbmi).interp_filters,
        switchable_ctx.as_mut_ptr() as *const i32,
        (*(*cm).seq_params).enable_dual_filter as i32,
    );
    interp_model_rd_eval(
        x,
        cpi,
        bsize,
        orig_dst,
        AOM_PLANE_Y,
        AOM_PLANE_Y,
        &raw mut rd_stats_luma,
        *skip_build_pred,
    );
    if num_planes > 1 && skip_model_rd_uv == 0 {
        interp_model_rd_eval(
            x,
            cpi,
            bsize,
            orig_dst,
            AOM_PLANE_U,
            AOM_PLANE_V,
            &raw mut rd_stats,
            *skip_build_pred,
        );
    }
    *skip_build_pred = if num_planes > 1 && skip_model_rd_uv != 0 {
        INTERP_SKIP_LUMA_EVAL_CHROMA as i32
    } else {
        INTERP_SKIP_LUMA_SKIP_CHROMA as i32
    };
    av1_merge_rd_stats(&raw mut rd_stats, &raw mut rd_stats_luma);
    if cfg!(debug_assertions) as i32 != 0 && !(rd_stats.rate >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"rd_stats.rate >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8 as *const core::ffi::c_char,
            737 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"av1_interpolation_filter_search\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    *rd = ((*switchable_rate + rd_stats.rate) as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
        >> 9)
        + rd_stats.dist * (1 << RDDIV_BITS) as i64;
    (*x).pred_sse[ref_frame as usize] = (rd_stats_luma.sse >> 4) as u32;
    if assign_filter as i32 != SWITCHABLE as i32 || match_found_idx != -1 {
        return 0 as i64;
    }
    if need_search == 0 {
        let filters: int_interpfilters = av1_broadcast_interp_filter(EIGHTTAP_REGULAR);
        if cfg!(debug_assertions) as i32 != 0 && !((*mbmi).interp_filters.as_int == filters.as_int)
        {
            crate::platform::ferrisma_assert_fail(
                b"mbmi->interp_filters.as_int == filters.as_int\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                747 as u32,
                (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                    *b"av1_interpolation_filter_search\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return 0 as i64;
    }
    if !((*args).modelled_rd).is_null() {
        if has_second_ref(mbmi) != 0 {
            let ref_mv_idx: i32 = (*mbmi).ref_mv_idx() as i32;
            let refs: *mut MV_REFERENCE_FRAME = ((*mbmi).ref_frame).as_mut_ptr();
            let mode0: i32 = compound_ref0_mode((*mbmi).mode) as i32;
            let mode1: i32 = compound_ref1_mode((*mbmi).mode) as i32;
            let mrd: i64 = if (*((*args).modelled_rd).offset(mode0 as isize))[ref_mv_idx as usize]
                [*refs.offset(0) as usize]
                < (*((*args).modelled_rd).offset(mode1 as isize))[ref_mv_idx as usize]
                    [*refs.offset(1) as usize]
            {
                (*((*args).modelled_rd).offset(mode0 as isize))[ref_mv_idx as usize]
                    [*refs.offset(0) as usize]
            } else {
                (*((*args).modelled_rd).offset(mode1 as isize))[ref_mv_idx as usize]
                    [*refs.offset(1) as usize]
            };
            if *rd >> 1 > mrd && ref_best_rd < i64::MAX as i64 {
                return i64::MAX as i64;
            }
        }
    }
    (*x).recalc_luma_mc_data = 0;
    let mut skip_hor: i32 = (*interp_search_flags).default_interp_skip_flags;
    let mut skip_ver: i32 = (*interp_search_flags).default_interp_skip_flags;
    calc_interp_skip_pred_flag(x, cpi, &raw mut skip_hor, &raw mut skip_ver);
    restore_dst_buf(xd, *tmp_dst, num_planes);
    let mut dst_bufs: [*const BUFFER_SET; 2] = [tmp_dst, orig_dst];
    if (*(*cm).seq_params).enable_dual_filter != 0 {
        if (*cpi).sf.interp_sf.use_fast_interpolation_filter_search != 0 {
            fast_dual_interp_filter_rd(
                x,
                cpi,
                tile_data,
                bsize,
                orig_dst,
                rd,
                &raw mut rd_stats_luma,
                &raw mut rd_stats,
                switchable_rate,
                dst_bufs.as_mut_ptr(),
                switchable_ctx.as_mut_ptr() as *const i32,
                skip_hor,
                skip_ver,
            );
        } else {
            let mut allowed_interp_mask: u16 = ALLOW_ALL_INTERP_FILT_MASK as u16;
            reset_interp_filter_allowed_mask(
                &raw mut allowed_interp_mask,
                REG_REG as i32 as DUAL_FILTER_TYPE,
            );
            find_best_interp_rd_facade(
                x,
                cpi,
                tile_data,
                bsize,
                orig_dst,
                rd,
                &raw mut rd_stats_luma,
                &raw mut rd_stats,
                switchable_rate,
                dst_bufs.as_mut_ptr(),
                switchable_ctx.as_mut_ptr() as *const i32,
                skip_hor & skip_ver,
                allowed_interp_mask,
                0,
            );
        }
    } else {
        find_best_non_dual_interp_filter(
            x,
            cpi,
            tile_data,
            bsize,
            orig_dst,
            rd,
            &raw mut rd_stats_luma,
            &raw mut rd_stats,
            switchable_rate,
            dst_bufs.as_mut_ptr(),
            switchable_ctx.as_mut_ptr() as *const i32,
            skip_ver,
            skip_hor,
        );
    }
    swap_dst_buf(xd, dst_bufs.as_mut_ptr(), num_planes);
    if (*x).recalc_luma_mc_data == 1 {
        if cfg!(debug_assertions) as i32 != 0 && !(skip_hor == 1 || skip_ver == 1) {
            crate::platform::ferrisma_assert_fail(
                b"(skip_hor == 1) || (skip_ver == 1)\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                809 as u32,
                (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                    *b"av1_interpolation_filter_search\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let mi_row: i32 = (*xd).mi_row;
        let mi_col: i32 = (*xd).mi_col;
        av1_enc_build_inter_predictor(
            cm,
            xd,
            mi_row,
            mi_col,
            orig_dst,
            bsize,
            AOM_PLANE_Y,
            AOM_PLANE_Y,
        );
    }
    (*x).pred_sse[ref_frame as usize] = (rd_stats_luma.sse >> 4) as u32;
    if (*cpi).sf.interp_sf.use_interp_filter != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !(match_found_idx == -1) {
            crate::platform::ferrisma_assert_fail(
                b"match_found_idx == -1\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/interp_search.c\0" as *const u8
                    as *const core::ffi::c_char,
                819 as u32,
                (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                    *b"av1_interpolation_filter_search\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*args).interp_filter_stats_idx = save_interp_filter_search_stat(
            mbmi,
            *rd,
            (*x).pred_sse[ref_frame as usize],
            ((*args).interp_filter_stats).as_mut_ptr(),
            (*args).interp_filter_stats_idx,
        );
    }
    return 0 as i64;
}
