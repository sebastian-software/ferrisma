/*
 * Copyright (c) 2019, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/var_based_part.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::avg::{
    aom_avg_4x4_c, aom_avg_8x8_c, aom_avg_8x8_quad_c, aom_highbd_avg_4x4_c, aom_highbd_avg_8x8_c,
    aom_highbd_minmax_8x8_c, aom_minmax_8x8_c,
};
use crate::aom_mem::aom_mem::{aom_free, aom_malloc};
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::quant_common::{av1_ac_quant_QTX, av1_get_qindex};
use crate::av1::common::reconinter::av1_setup_pre_planes;
use crate::av1::common::scale::av1_setup_scale_factors_for_frame;
use crate::av1::encoder::av1_noise_estimate::av1_noise_estimate_extract_level;
use crate::av1::encoder::encodeframe::av1_get_perpixel_variance_facade;
use crate::av1::encoder::encodeframe_utils::av1_set_fixed_partitioning;
use crate::av1::encoder::mcomp::av1_int_pro_motion_estimation;
use crate::av1::encoder::rd::av1_get_scaled_ref_frame;
use crate::av1::encoder::reconinter_enc::av1_enc_build_inter_predictor;
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::{abs, memset};

pub type PART_EVAL_STATUS = u8;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct variance_node {
    pub part_variances: *mut VPVariance,
    pub split: [*mut VPartVar; 4],
}
pub const PART_EVAL_ONLY_SPLIT: u32 = 1;
pub const PART_EVAL_ONLY_NONE: u32 = 2;
pub const PART_EVAL_ALL: u32 = 0;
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
static subsize_lookup: [[BLOCK_SIZE; 6]; 10] = [
    [
        BLOCK_4X4,
        BLOCK_8X8,
        BLOCK_16X16,
        BLOCK_32X32,
        BLOCK_64X64,
        BLOCK_128X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_8X4,
        BLOCK_16X8,
        BLOCK_32X16,
        BLOCK_64X32,
        BLOCK_128X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_4X8,
        BLOCK_8X16,
        BLOCK_16X32,
        BLOCK_32X64,
        BLOCK_64X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_4X4,
        BLOCK_8X8,
        BLOCK_16X16,
        BLOCK_32X32,
        BLOCK_64X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_16X8,
        BLOCK_32X16,
        BLOCK_64X32,
        BLOCK_128X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_16X8,
        BLOCK_32X16,
        BLOCK_64X32,
        BLOCK_128X64,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_8X16,
        BLOCK_16X32,
        BLOCK_32X64,
        BLOCK_64X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_8X16,
        BLOCK_16X32,
        BLOCK_32X64,
        BLOCK_64X128,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_16X4,
        BLOCK_32X8,
        BLOCK_64X16,
        BLOCK_INVALID,
    ],
    [
        BLOCK_INVALID,
        BLOCK_INVALID,
        BLOCK_4X16,
        BLOCK_8X32,
        BLOCK_16X64,
        BLOCK_INVALID,
    ],
];
static kZeroMv: MV = {
    let init = mv { row: 0, col: 0 };
    init
};
static kZeroFullMv: FULLPEL_MV = {
    let init = fullpel_mv { row: 0, col: 0 };
    init
};
#[inline]
unsafe extern "C-unwind" fn get_fullmv_from_mv(subpel_mv: *const MV) -> FULLPEL_MV {
    let full_mv: FULLPEL_MV = {
        let init = fullpel_mv {
            row: ((*subpel_mv).row as i32 + 3 + ((*subpel_mv).row as i32 >= 0) as i32 >> 3) as i16,
            col: ((*subpel_mv).col as i32 + 3 + ((*subpel_mv).col as i32 >= 0) as i32 >> 3) as i16,
        };
        init
    };
    return full_mv;
}
#[inline]
unsafe extern "C-unwind" fn get_mv_from_fullmv(full_mv: *const FULLPEL_MV) -> MV {
    let subpel_mv: MV = {
        let init = mv {
            row: ((*full_mv).row as i32 * 8) as i16,
            col: ((*full_mv).col as i32 * 8) as i16,
        };
        init
    };
    return subpel_mv;
}
#[inline]
unsafe extern "C-unwind" fn clamp_mv(mv: *mut MV, mv_limits: *const SubpelMvLimits) {
    (*mv).col = clamp((*mv).col as i32, (*mv_limits).col_min, (*mv_limits).col_max) as i16;
    (*mv).row = clamp((*mv).row as i32, (*mv_limits).row_min, (*mv_limits).row_max) as i16;
}
#[inline]
extern "C-unwind" fn av1_broadcast_interp_filter(filter: InterpFilter) -> int_interpfilters {
    let mut filters: int_interpfilters = int_interpfilters { as_int: 0 };
    filters.as_filters.x_filter = filter as u16;
    filters.as_filters.y_filter = filter as u16;
    return filters;
}
#[inline]
unsafe extern "C-unwind" fn av1_scaled_x(val: i32, sf: *const scale_factors) -> i32 {
    let off: i32 = ((*sf).x_scale_fp - (1 << REF_SCALE_SHIFT)) * (1 << SUBPEL_BITS - 1);
    let tval: i64 = val as i64 * (*sf).x_scale_fp as i64 + off as i64;
    return (if tval < 0 as i64 {
        -(-tval + ((1 as i64) << 14 - (10 - 4) >> 1) >> 14 - (10 - 4))
    } else {
        tval + ((1 as i64) << 14 - (10 - 4) >> 1) >> 14 - (10 - 4)
    }) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_scaled_y(val: i32, sf: *const scale_factors) -> i32 {
    let off: i32 = ((*sf).y_scale_fp - (1 << REF_SCALE_SHIFT)) * (1 << SUBPEL_BITS - 1);
    let tval: i64 = val as i64 * (*sf).y_scale_fp as i64 + off as i64;
    return (if tval < 0 as i64 {
        -(-tval + ((1 as i64) << 14 - (10 - 4) >> 1) >> 14 - (10 - 4))
    } else {
        tval + ((1 as i64) << 14 - (10 - 4) >> 1) >> 14 - (10 - 4)
    }) as i32;
}
#[inline]
extern "C-unwind" fn av1_unscaled_value(val: i32, sf: *const scale_factors) -> i32 {
    return val * (1 << SCALE_EXTRA_BITS);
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
unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        1
    } else {
        0
    };
}
#[inline]
extern "C-unwind" fn get_sqr_bsize_idx(bsize: BLOCK_SIZE) -> i32 {
    match bsize as i32 {
        0 => return 0,
        3 => return 1,
        6 => return 2,
        9 => return 3,
        12 => return 4,
        15 => return 5,
        _ => return SQR_BLOCK_SIZES,
    };
}
#[inline]
extern "C-unwind" fn get_partition_subsize(
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
) -> BLOCK_SIZE {
    if partition as i32 == PARTITION_INVALID as i32 {
        return BLOCK_INVALID;
    } else {
        let sqr_bsize_idx: i32 = get_sqr_bsize_idx(bsize) as i32;
        return (if sqr_bsize_idx >= SQR_BLOCK_SIZES {
            BLOCK_INVALID as i32
        } else {
            subsize_lookup[partition as usize][sqr_bsize_idx as usize] as i32
        }) as BLOCK_SIZE;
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
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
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
unsafe extern "C-unwind" fn get_ref_frame_buf(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *mut RefCntBuffer {
    let map_idx: i32 = get_ref_frame_map_idx(cm, ref_frame) as i32;
    return if map_idx != INVALID_IDX {
        (*cm).ref_frame_map[map_idx as usize]
    } else {
        0 as *mut RefCntBuffer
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
unsafe extern "C-unwind" fn get_ref_scale_factors(
    cm: *mut AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *mut scale_factors {
    let map_idx: i32 = get_ref_frame_map_idx(cm, ref_frame) as i32;
    return if map_idx != INVALID_IDX {
        &raw mut *((*cm).ref_scale_factors)
            .as_mut_ptr()
            .offset(map_idx as isize) as *mut scale_factors
    } else {
        0 as *mut scale_factors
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
unsafe extern "C-unwind" fn get_mi_grid_idx(
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    return mi_row * (*mi_params).mi_stride + mi_col;
}
#[inline]
unsafe extern "C-unwind" fn get_alloc_mi_idx(
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let mi_alloc_size_1d: i32 = mi_size_wide[(*mi_params).mi_alloc_bsize as usize] as i32;
    let mi_alloc_row: i32 = mi_row / mi_alloc_size_1d;
    let mi_alloc_col: i32 = mi_col / mi_alloc_size_1d;
    return mi_alloc_row * (*mi_params).mi_alloc_stride + mi_alloc_col;
}
#[inline]
unsafe extern "C-unwind" fn scaled_buffer_offset(
    x_offset: i32,
    y_offset: i32,
    stride: i32,
    sf: *const scale_factors,
) -> i64 {
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    if sf.is_null() {
        x = x_offset;
        y = y_offset;
    } else if av1_is_scaled(sf) != 0 {
        x = av1_scaled_x(x_offset, sf) >> SCALE_EXTRA_BITS;
        y = av1_scaled_y(y_offset, sf) >> SCALE_EXTRA_BITS;
    } else {
        x = av1_unscaled_value(x_offset, sf) >> SCALE_EXTRA_BITS;
        y = av1_unscaled_value(y_offset, sf) >> SCALE_EXTRA_BITS;
    }
    return y as i64 * stride as i64 + x as i64;
}
#[inline]
unsafe extern "C-unwind" fn setup_pred_plane(
    dst: *mut buf_2d,
    bsize: BLOCK_SIZE,
    src: *mut u8,
    width: i32,
    height: i32,
    stride: i32,
    mut mi_row: i32,
    mut mi_col: i32,
    scale: *const scale_factors,
    subsampling_x: i32,
    subsampling_y: i32,
) {
    if subsampling_y != 0 && mi_row & 0x1 != 0 && mi_size_high[bsize as usize] as i32 == 1 {
        mi_row -= 1;
    }
    if subsampling_x != 0 && mi_col & 0x1 != 0 && mi_size_wide[bsize as usize] as i32 == 1 {
        mi_col -= 1;
    }
    let x: i32 = MI_SIZE * mi_col >> subsampling_x;
    let y: i32 = MI_SIZE * mi_row >> subsampling_y;
    (*dst).buf = src.offset(scaled_buffer_offset(x, y, stride, scale) as isize);
    (*dst).buf0 = src;
    (*dst).width = width;
    (*dst).height = height;
    (*dst).stride = stride;
}
#[inline]
extern "C-unwind" fn cyclic_refresh_segment_id_boosted(segment_id: i32) -> i32 {
    return (segment_id == CR_SEGMENT_ID_BOOST1 || segment_id == CR_SEGMENT_ID_BOOST2) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_set_subpel_mv_search_range(
    subpel_limits: *mut SubpelMvLimits,
    mv_limits: *const FullMvLimits,
    ref_mv: *const MV,
) {
    let max_mv: i32 = ((1 << 11 - 1) - 1) * 8;
    let minc: i32 = if (*mv_limits).col_min * 8 > (*ref_mv).col as i32 - max_mv {
        (*mv_limits).col_min * 8
    } else {
        (*ref_mv).col as i32 - max_mv
    };
    let mut maxc: i32 = if ((*mv_limits).col_max * 8) < (*ref_mv).col as i32 + max_mv {
        (*mv_limits).col_max * 8
    } else {
        (*ref_mv).col as i32 + max_mv
    };
    let minr: i32 = if (*mv_limits).row_min * 8 > (*ref_mv).row as i32 - max_mv {
        (*mv_limits).row_min * 8
    } else {
        (*ref_mv).row as i32 - max_mv
    };
    let mut maxr: i32 = if ((*mv_limits).row_max * 8) < (*ref_mv).row as i32 + max_mv {
        (*mv_limits).row_max * 8
    } else {
        (*ref_mv).row as i32 + max_mv
    };
    maxc = if minc > maxc { minc } else { maxc };
    maxr = if minr > maxr { minr } else { maxr };
    (*subpel_limits).col_min = if -(1 << 14) + 1 > minc {
        -(1 << 14) + 1
    } else {
        minc
    };
    (*subpel_limits).col_max = if ((1 << 14) - 1) < maxc {
        (1 << 14) - 1
    } else {
        maxc
    };
    (*subpel_limits).row_min = if -(1 << 14) + 1 > minr {
        -(1 << 14) + 1
    } else {
        minr
    };
    (*subpel_limits).row_max = if ((1 << 14) - 1) < maxr {
        (1 << 14) - 1
    } else {
        maxr
    };
}
#[inline]
unsafe extern "C-unwind" fn get_offset_from_fullmv(mv: *const FULLPEL_MV, stride: i32) -> i32 {
    return (*mv).row as i32 * stride + (*mv).col as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_buf_from_fullmv(
    buf: *const buf_2d,
    mv: *const FULLPEL_MV,
) -> *const u8 {
    return &raw mut *((*buf).buf).offset((get_offset_from_fullmv
        as unsafe extern "C-unwind" fn(*const FULLPEL_MV, i32) -> i32)(
        mv, (*buf).stride
    ) as isize) as *mut u8;
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_yv12_buf(
    cm: *const AV1_COMMON,
    ref_frame: MV_REFERENCE_FRAME,
) -> *const YV12_BUFFER_CONFIG {
    let buf: *const RefCntBuffer = get_ref_frame_buf(cm, ref_frame);
    return if !buf.is_null() {
        &(*buf).buf
    } else {
        0 as *const YV12_BUFFER_CONFIG
    };
}
#[inline]
unsafe extern "C-unwind" fn set_ref_ptrs(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    ref0: MV_REFERENCE_FRAME,
    ref1: MV_REFERENCE_FRAME,
) {
    (*xd).block_ref_scale_factors[0] = get_ref_scale_factors_const(
        cm,
        (if ref0 as i32 >= LAST_FRAME as i32 {
            ref0 as i32
        } else {
            1
        }) as MV_REFERENCE_FRAME,
    );
    (*xd).block_ref_scale_factors[1] = get_ref_scale_factors_const(
        cm,
        (if ref1 as i32 >= LAST_FRAME as i32 {
            ref1 as i32
        } else {
            1
        }) as MV_REFERENCE_FRAME,
    );
}
#[inline]
unsafe extern "C-unwind" fn tree_to_node(
    data: *mut core::ffi::c_void,
    bsize: BLOCK_SIZE,
    node: *mut variance_node,
) {
    (*node).part_variances = 0 as *mut VPVariance;
    match bsize as i32 {
        15 => {
            let vt: *mut VP128x128 = data as *mut VP128x128;
            (*node).part_variances = &raw mut (*vt).part_variances;
            let mut split_idx: i32 = 0;
            while split_idx < 4 {
                (*node).split[split_idx as usize] = &raw mut (*((*vt).split)
                    .offset(split_idx as isize))
                .part_variances
                .none;
                split_idx += 1;
            }
        }
        12 => {
            let vt_0: *mut VP64x64 = data as *mut VP64x64;
            (*node).part_variances = &raw mut (*vt_0).part_variances;
            let mut split_idx_0: i32 = 0;
            while split_idx_0 < 4 {
                (*node).split[split_idx_0 as usize] =
                    &raw mut (*((*vt_0).split).as_mut_ptr().offset(split_idx_0 as isize))
                        .part_variances
                        .none;
                split_idx_0 += 1;
            }
        }
        9 => {
            let vt_1: *mut VP32x32 = data as *mut VP32x32;
            (*node).part_variances = &raw mut (*vt_1).part_variances;
            let mut split_idx_1: i32 = 0;
            while split_idx_1 < 4 {
                (*node).split[split_idx_1 as usize] =
                    &raw mut (*((*vt_1).split).as_mut_ptr().offset(split_idx_1 as isize))
                        .part_variances
                        .none;
                split_idx_1 += 1;
            }
        }
        6 => {
            let vt_2: *mut VP16x16 = data as *mut VP16x16;
            (*node).part_variances = &raw mut (*vt_2).part_variances;
            let mut split_idx_2: i32 = 0;
            while split_idx_2 < 4 {
                (*node).split[split_idx_2 as usize] =
                    &raw mut (*((*vt_2).split).as_mut_ptr().offset(split_idx_2 as isize))
                        .part_variances
                        .none;
                split_idx_2 += 1;
            }
        }
        3 => {
            let vt_3: *mut VP8x8 = data as *mut VP8x8;
            (*node).part_variances = &raw mut (*vt_3).part_variances;
            let mut split_idx_3: i32 = 0;
            while split_idx_3 < 4 {
                (*node).split[split_idx_3 as usize] =
                    &raw mut (*((*vt_3).split).as_mut_ptr().offset(split_idx_3 as isize))
                        .part_variances
                        .none;
                split_idx_3 += 1;
            }
        }
        _ => {
            let vt_4: *mut VP4x4 = data as *mut VP4x4;
            if cfg!(debug_assertions) as i32 != 0 && !(bsize as i32 == BLOCK_4X4 as i32) {
                crate::platform::ferrisma_assert_fail(
                    b"bsize == BLOCK_4X4\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/var_based_part.c\0" as *const u8
                        as *const core::ffi::c_char,
                    93 as u32,
                    (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                        *b"tree_to_node\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*node).part_variances = &raw mut (*vt_4).part_variances;
            let mut split_idx_4: i32 = 0;
            while split_idx_4 < 4 {
                (*node).split[split_idx_4 as usize] =
                    &raw mut *((*vt_4).split).as_mut_ptr().offset(split_idx_4 as isize)
                        as *mut VPartVar;
                split_idx_4 += 1;
            }
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn fill_variance(s2: u32, s: i32, c: i32, v: *mut VPartVar) {
    (*v).sum_square_error = s2;
    (*v).sum_error = s;
    (*v).log2_count = c;
}
#[inline]
unsafe extern "C-unwind" fn get_variance(v: *mut VPartVar) {
    (*v).variance =
        ((256 as u32).wrapping_mul(((*v).sum_square_error).wrapping_sub(
            ((*v).sum_error as i64 * (*v).sum_error as i64 >> (*v).log2_count) as u32,
        )) >> (*v).log2_count) as i32;
}
#[inline]
unsafe extern "C-unwind" fn sum_2_variances(
    a: *const VPartVar,
    b: *const VPartVar,
    r: *mut VPartVar,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((*a).log2_count == (*b).log2_count) {
        crate::platform::ferrisma_assert_fail(
            b"a->log2_count == b->log2_count\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/var_based_part.c\0" as *const u8 as *const core::ffi::c_char,
            119 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"sum_2_variances\0"))
                .as_ptr(),
        );
    } else {
    };
    fill_variance(
        ((*a).sum_square_error).wrapping_add((*b).sum_square_error),
        (*a).sum_error + (*b).sum_error,
        (*a).log2_count + 1,
        r,
    );
}
#[inline]
unsafe extern "C-unwind" fn fill_variance_tree(data: *mut core::ffi::c_void, bsize: BLOCK_SIZE) {
    let mut node: variance_node = variance_node {
        part_variances: 0 as *mut VPVariance,
        split: [0 as *mut VPartVar; 4],
    };
    memset(
        &raw mut node as *mut variance_node as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<variance_node>() as usize,
    );
    tree_to_node(data, bsize, &raw mut node);
    sum_2_variances(
        node.split[0],
        node.split[1],
        &raw mut *((*node.part_variances).horz).as_mut_ptr().offset(0),
    );
    sum_2_variances(
        node.split[2],
        node.split[3],
        &raw mut *((*node.part_variances).horz).as_mut_ptr().offset(1),
    );
    sum_2_variances(
        node.split[0],
        node.split[2],
        &raw mut *((*node.part_variances).vert).as_mut_ptr().offset(0),
    );
    sum_2_variances(
        node.split[1],
        node.split[3],
        &raw mut *((*node.part_variances).vert).as_mut_ptr().offset(1),
    );
    sum_2_variances(
        &raw mut *((*node.part_variances).vert).as_mut_ptr().offset(0),
        &raw mut *((*node.part_variances).vert).as_mut_ptr().offset(1),
        &raw mut (*node.part_variances).none,
    );
}
#[inline]
unsafe extern "C-unwind" fn set_block_size(
    cpi: *mut AV1_COMP,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) {
    if (*cpi).common.mi_params.mi_cols > mi_col && (*cpi).common.mi_params.mi_rows > mi_row {
        let mi_params: *mut CommonModeInfoParams = &raw mut (*cpi).common.mi_params;
        let mi_grid_idx: i32 = get_mi_grid_idx(mi_params, mi_row, mi_col) as i32;
        let mi_alloc_idx: i32 = get_alloc_mi_idx(mi_params, mi_row, mi_col) as i32;
        let fresh0 = &raw mut *((*mi_params).mi_grid_base).offset(mi_grid_idx as isize);
        *fresh0 =
            &raw mut *((*mi_params).mi_alloc).offset(mi_alloc_idx as isize) as *mut MB_MODE_INFO;
        let mi: *mut MB_MODE_INFO = *fresh0;
        (*mi).bsize = bsize;
    }
}
unsafe extern "C-unwind" fn set_vt_partitioning(
    cpi: *mut AV1_COMP,
    xd: *mut MACROBLOCKD,
    tile: *const TileInfo,
    data: *mut core::ffi::c_void,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    threshold: i64,
    bsize_min: BLOCK_SIZE,
    force_split: PART_EVAL_STATUS,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mut vt: variance_node = variance_node {
        part_variances: 0 as *mut VPVariance,
        split: [0 as *mut VPartVar; 4],
    };
    let block_width: i32 = mi_size_wide[bsize as usize] as i32;
    let block_height: i32 = mi_size_high[bsize as usize] as i32;
    let mut bs_width_check: i32 = block_width;
    let mut bs_height_check: i32 = block_height;
    let mut bs_width_vert_check: i32 = block_width >> 1;
    let mut bs_height_horiz_check: i32 = block_height >> 1;
    if (*(*cm).seq_params).sb_size as i32 == BLOCK_64X64 as i32 {
        if (*tile).mi_col_end == (*cm).mi_params.mi_cols {
            bs_width_check = (block_width >> 1) + 1;
            bs_width_vert_check = (block_width >> 2) + 1;
        }
        if (*tile).mi_row_end == (*cm).mi_params.mi_rows {
            bs_height_check = (block_height >> 1) + 1;
            bs_height_horiz_check = (block_height >> 2) + 1;
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && !(block_height == block_width) {
        crate::platform::ferrisma_assert_fail(
            b"block_height == block_width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/var_based_part.c\0" as *const u8 as *const core::ffi::c_char,
            176 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"set_vt_partitioning\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    tree_to_node(data, bsize, &raw mut vt);
    if mi_col + bs_width_check <= (*tile).mi_col_end
        && mi_row + bs_height_check <= (*tile).mi_row_end
        && force_split as i32 == PART_EVAL_ONLY_NONE as i32
    {
        set_block_size(cpi, mi_row, mi_col, bsize);
        return 1;
    }
    if force_split as i32 == PART_EVAL_ONLY_SPLIT as i32 {
        return 0;
    }
    if bsize as i32 == bsize_min as i32 {
        if frame_is_intra_only(cm) != 0 {
            get_variance(&raw mut (*vt.part_variances).none);
        }
        if mi_col + bs_width_check <= (*tile).mi_col_end
            && mi_row + bs_height_check <= (*tile).mi_row_end
            && ((*vt.part_variances).none.variance as i64) < threshold
        {
            set_block_size(cpi, mi_row, mi_col, bsize);
            return 1;
        }
        return 0;
    } else if bsize as i32 > bsize_min as i32 {
        if frame_is_intra_only(cm) != 0 {
            get_variance(&raw mut (*vt.part_variances).none);
        }
        if frame_is_intra_only(cm) != 0
            && (bsize as i32 > BLOCK_32X32 as i32
                || (*vt.part_variances).none.variance as i64 > threshold << 4)
        {
            return 0;
        }
        if mi_col + bs_width_check <= (*tile).mi_col_end
            && mi_row + bs_height_check <= (*tile).mi_row_end
            && ((*vt.part_variances).none.variance as i64) < threshold
        {
            set_block_size(cpi, mi_row, mi_col, bsize);
            return 1;
        }
        if mi_row + bs_height_check <= (*tile).mi_row_end
            && mi_col + bs_width_vert_check <= (*tile).mi_col_end
        {
            let subsize: BLOCK_SIZE =
                get_partition_subsize(bsize, PARTITION_VERT as i32 as PARTITION_TYPE);
            let plane_bsize: BLOCK_SIZE = get_plane_block_size(
                subsize,
                (*xd).plane[AOM_PLANE_U as usize].subsampling_x,
                (*xd).plane[AOM_PLANE_U as usize].subsampling_y,
            );
            get_variance(&raw mut *((*vt.part_variances).vert).as_mut_ptr().offset(0));
            get_variance(&raw mut *((*vt.part_variances).vert).as_mut_ptr().offset(1));
            if ((*vt.part_variances).vert[0].variance as i64) < threshold
                && ((*vt.part_variances).vert[1].variance as i64) < threshold
                && (plane_bsize as i32) < BLOCK_INVALID as i32
            {
                set_block_size(cpi, mi_row, mi_col, subsize);
                set_block_size(cpi, mi_row, mi_col + block_width / 2, subsize);
                return 1;
            }
        }
        if mi_col + bs_width_check <= (*tile).mi_col_end
            && mi_row + bs_height_horiz_check <= (*tile).mi_row_end
        {
            let subsize_0: BLOCK_SIZE =
                get_partition_subsize(bsize, PARTITION_HORZ as i32 as PARTITION_TYPE);
            let plane_bsize_0: BLOCK_SIZE = get_plane_block_size(
                subsize_0,
                (*xd).plane[AOM_PLANE_U as usize].subsampling_x,
                (*xd).plane[AOM_PLANE_U as usize].subsampling_y,
            );
            get_variance(&raw mut *((*vt.part_variances).horz).as_mut_ptr().offset(0));
            get_variance(&raw mut *((*vt.part_variances).horz).as_mut_ptr().offset(1));
            if ((*vt.part_variances).horz[0].variance as i64) < threshold
                && ((*vt.part_variances).horz[1].variance as i64) < threshold
                && (plane_bsize_0 as i32) < BLOCK_INVALID as i32
            {
                set_block_size(cpi, mi_row, mi_col, subsize_0);
                set_block_size(cpi, mi_row + block_height / 2, mi_col, subsize_0);
                return 1;
            }
        }
        return 0;
    }
    return 0;
}
#[inline]
extern "C-unwind" fn all_blks_inside(
    x16_idx: i32,
    y16_idx: i32,
    pixels_wide: i32,
    pixels_high: i32,
) -> i32 {
    let mut all_inside: i32 = 1;
    let mut idx: i32 = 0;
    while idx < 4 {
        all_inside &= (x16_idx + ((idx & 0x1) << 3) < pixels_wide) as i32;
        all_inside &= (y16_idx + ((idx >> 0x1) << 3) < pixels_high) as i32;
        idx += 1;
    }
    return all_inside;
}
#[inline]
unsafe extern "C-unwind" fn fill_variance_8x8avg_highbd(
    src_buf: *const u8,
    src_stride: i32,
    dst_buf: *const u8,
    dst_stride: i32,
    x16_idx: i32,
    y16_idx: i32,
    vst: *mut VP16x16,
    pixels_wide: i32,
    pixels_high: i32,
) {
    let mut idx: i32 = 0;
    while idx < 4 {
        let x8_idx: i32 = x16_idx + ((idx & 0x1) << 3);
        let y8_idx: i32 = y16_idx + ((idx >> 0x1) << 3);
        let mut sse: u32 = 0 as u32;
        let mut sum: i32 = 0;
        if x8_idx < pixels_wide && y8_idx < pixels_high {
            let src_avg: i32 = aom_highbd_avg_8x8_c(
                src_buf
                    .offset((y8_idx * src_stride) as isize)
                    .offset(x8_idx as isize),
                src_stride,
            ) as i32;
            let dst_avg: i32 = aom_highbd_avg_8x8_c(
                dst_buf
                    .offset((y8_idx * dst_stride) as isize)
                    .offset(x8_idx as isize),
                dst_stride,
            ) as i32;
            sum = src_avg - dst_avg;
            sse = (sum * sum) as u32;
        }
        fill_variance(
            sse as u32,
            sum as i32,
            0,
            &raw mut (*((*vst).split).as_mut_ptr().offset(idx as isize))
                .part_variances
                .none,
        );
        idx += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn fill_variance_8x8avg_lowbd(
    src_buf: *const u8,
    src_stride: i32,
    dst_buf: *const u8,
    dst_stride: i32,
    x16_idx: i32,
    y16_idx: i32,
    vst: *mut VP16x16,
    pixels_wide: i32,
    pixels_high: i32,
) {
    let mut sse: [u32; 4] = [0 as u32, 0, 0, 0];
    let mut sum: [i32; 4] = [0; 4];
    if all_blks_inside(x16_idx, y16_idx, pixels_wide, pixels_high) != 0 {
        let mut src_avg: [i32; 4] = [0; 4];
        let mut dst_avg: [i32; 4] = [0; 4];
        aom_avg_8x8_quad_c(src_buf, src_stride, x16_idx, y16_idx, src_avg.as_mut_ptr());
        aom_avg_8x8_quad_c(dst_buf, dst_stride, x16_idx, y16_idx, dst_avg.as_mut_ptr());
        let mut idx: i32 = 0;
        while idx < 4 {
            sum[idx as usize] = src_avg[idx as usize] - dst_avg[idx as usize];
            sse[idx as usize] = (sum[idx as usize] * sum[idx as usize]) as u32;
            idx += 1;
        }
    } else {
        let mut idx_0: i32 = 0;
        while idx_0 < 4 {
            let x8_idx: i32 = x16_idx + ((idx_0 & 0x1) << 3);
            let y8_idx: i32 = y16_idx + ((idx_0 >> 0x1) << 3);
            if x8_idx < pixels_wide && y8_idx < pixels_high {
                let src_avg_0: i32 = aom_avg_8x8_c(
                    src_buf
                        .offset((y8_idx * src_stride) as isize)
                        .offset(x8_idx as isize),
                    src_stride,
                ) as i32;
                let dst_avg_0: i32 = aom_avg_8x8_c(
                    dst_buf
                        .offset((y8_idx * dst_stride) as isize)
                        .offset(x8_idx as isize),
                    dst_stride,
                ) as i32;
                sum[idx_0 as usize] = src_avg_0 - dst_avg_0;
                sse[idx_0 as usize] = (sum[idx_0 as usize] * sum[idx_0 as usize]) as u32;
            }
            idx_0 += 1;
        }
    }
    let mut idx_1: i32 = 0;
    while idx_1 < 4 {
        fill_variance(
            sse[idx_1 as usize],
            sum[idx_1 as usize],
            0,
            &raw mut (*((*vst).split).as_mut_ptr().offset(idx_1 as isize))
                .part_variances
                .none,
        );
        idx_1 += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn fill_variance_8x8avg(
    src_buf: *const u8,
    src_stride: i32,
    dst_buf: *const u8,
    dst_stride: i32,
    x16_idx: i32,
    y16_idx: i32,
    vst: *mut VP16x16,
    highbd_flag: i32,
    pixels_wide: i32,
    pixels_high: i32,
) {
    if highbd_flag != 0 {
        fill_variance_8x8avg_highbd(
            src_buf,
            src_stride,
            dst_buf,
            dst_stride,
            x16_idx,
            y16_idx,
            vst,
            pixels_wide,
            pixels_high,
        );
        return;
    }
    fill_variance_8x8avg_lowbd(
        src_buf,
        src_stride,
        dst_buf,
        dst_stride,
        x16_idx,
        y16_idx,
        vst,
        pixels_wide,
        pixels_high,
    );
}
unsafe extern "C-unwind" fn compute_minmax_8x8(
    src_buf: *const u8,
    src_stride: i32,
    dst_buf: *const u8,
    dst_stride: i32,
    x16_idx: i32,
    y16_idx: i32,
    highbd_flag: i32,
    pixels_wide: i32,
    pixels_high: i32,
) -> i32 {
    let mut minmax_max: i32 = 0;
    let mut minmax_min: i32 = 255;
    let mut idx: i32 = 0;
    while idx < 4 {
        let x8_idx: i32 = x16_idx + ((idx & 0x1) << 3);
        let y8_idx: i32 = y16_idx + ((idx >> 0x1) << 3);
        let mut min: i32 = 0;
        let mut max: i32 = 0;
        if x8_idx < pixels_wide && y8_idx < pixels_high {
            if highbd_flag & YV12_FLAG_HIGHBITDEPTH != 0 {
                aom_highbd_minmax_8x8_c(
                    src_buf
                        .offset((y8_idx * src_stride) as isize)
                        .offset(x8_idx as isize),
                    src_stride,
                    dst_buf
                        .offset((y8_idx * dst_stride) as isize)
                        .offset(x8_idx as isize),
                    dst_stride,
                    &raw mut min,
                    &raw mut max,
                );
            } else {
                aom_minmax_8x8_c(
                    src_buf
                        .offset((y8_idx * src_stride) as isize)
                        .offset(x8_idx as isize),
                    src_stride,
                    dst_buf
                        .offset((y8_idx * dst_stride) as isize)
                        .offset(x8_idx as isize),
                    dst_stride,
                    &raw mut min,
                    &raw mut max,
                );
            }
            if max - min > minmax_max {
                minmax_max = max - min;
            }
            if max - min < minmax_min {
                minmax_min = max - min;
            }
        }
        idx += 1;
    }
    return minmax_max - minmax_min;
}
#[inline]
unsafe extern "C-unwind" fn fill_variance_4x4avg(
    src_buf: *const u8,
    src_stride: i32,
    x8_idx: i32,
    y8_idx: i32,
    vst: *mut VP8x8,
    highbd_flag: i32,
    pixels_wide: i32,
    pixels_high: i32,
    border_offset_4x4: i32,
) {
    let mut idx: i32 = 0;
    while idx < 4 {
        let x4_idx: i32 = x8_idx + ((idx & 0x1) << 2);
        let y4_idx: i32 = y8_idx + ((idx >> 0x1) << 2);
        let mut sse: u32 = 0 as u32;
        let mut sum: i32 = 0;
        if x4_idx < pixels_wide - border_offset_4x4 && y4_idx < pixels_high - border_offset_4x4 {
            let mut src_avg: i32 = 0;
            let dst_avg: i32 = 128;
            if highbd_flag & YV12_FLAG_HIGHBITDEPTH != 0 {
                src_avg = aom_highbd_avg_4x4_c(
                    src_buf
                        .offset((y4_idx * src_stride) as isize)
                        .offset(x4_idx as isize),
                    src_stride,
                ) as i32;
            } else {
                src_avg = aom_avg_4x4_c(
                    src_buf
                        .offset((y4_idx * src_stride) as isize)
                        .offset(x4_idx as isize),
                    src_stride,
                ) as i32;
            }
            sum = src_avg - dst_avg;
            sse = (sum * sum) as u32;
        }
        fill_variance(
            sse as u32,
            sum as i32,
            0,
            &raw mut (*((*vst).split).as_mut_ptr().offset(idx as isize))
                .part_variances
                .none,
        );
        idx += 1;
    }
}
extern "C-unwind" fn scale_part_thresh_content(
    threshold_base: i64,
    speed: i32,
    non_reference_frame: i32,
    is_static: i32,
) -> i64 {
    let mut threshold: i64 = threshold_base;
    if non_reference_frame != 0 && is_static == 0 {
        threshold = 3 as i64 * threshold >> 1;
    }
    if speed >= 8 {
        return 5 as i64 * threshold >> 2;
    }
    return threshold;
}
#[inline]
unsafe extern "C-unwind" fn tune_thresh_based_on_qindex(
    cpi: *mut AV1_COMP,
    thresholds: *mut i64,
    block_sad: u64,
    current_qindex: i32,
    num_pixels: i32,
    is_segment_id_boosted: bool,
    source_sad_nonrd: i32,
    lighting_change: i32,
) {
    let mut weight: f64 = 0.;
    if (*cpi).sf.rt_sf.prefer_large_partition_blocks >= 3 {
        let win: i32 = 20;
        if current_qindex < QINDEX_LARGE_BLOCK_THR - win {
            weight = 1.0f64;
        } else if current_qindex > QINDEX_LARGE_BLOCK_THR + win {
            weight = 0.0f64;
        } else {
            weight = 1.0f64 - ((current_qindex - QINDEX_LARGE_BLOCK_THR + win) / (2 * win)) as f64;
        }
        if num_pixels > RESOLUTION_480P {
            let mut i: i32 = 0;
            while i < 4 {
                *thresholds.offset(i as isize) <<= 1;
                i += 1;
            }
        }
        if num_pixels <= RESOLUTION_288P {
            *thresholds.offset(3) = i64::MAX as i64;
            if is_segment_id_boosted as i32 == 0 {
                *thresholds.offset(1) <<= 2;
                *thresholds.offset(2) <<= if source_sad_nonrd <= kLowSad as i32 {
                    5
                } else {
                    4
                };
            } else {
                *thresholds.offset(1) <<= 1;
                *thresholds.offset(2) <<= 3;
            }
            let mut avg_source_sad_thresh: u64 = 25000 as u64;
            let block_sad_low: u64 = 25000 as u64;
            let mut block_sad_high: u64 = 50000 as u64;
            if (*cpi).svc.temporal_layer_id == 0 && (*cpi).svc.number_temporal_layers > 1 {
                avg_source_sad_thresh = 40000 as u64;
                block_sad_high = 70000 as u64;
            }
            if is_segment_id_boosted as i32 == 0
                && (*cpi).rc.avg_source_sad < avg_source_sad_thresh
                && block_sad > block_sad_low
                && block_sad < block_sad_high
                && lighting_change == 0
            {
                *thresholds.offset(2) = 3 as i64 * *thresholds.offset(2) >> 2;
                *thresholds.offset(3) = *thresholds.offset(2) << 3;
            }
        } else if num_pixels > RESOLUTION_480P
            && is_segment_id_boosted as i32 == 0
            && (source_sad_nonrd != kHighSad as i32 || (*cpi).rc.avg_source_sad > 50000 as u64)
        {
            *thresholds.offset(0) = 3 as i64 * *thresholds.offset(0) >> 1;
            *thresholds.offset(3) = i64::MAX as i64;
            if current_qindex > QINDEX_LARGE_BLOCK_THR {
                *thresholds.offset(1) = ((1 as f64 - weight) * (*thresholds.offset(1) << 1) as f64
                    + weight * *thresholds.offset(1) as f64)
                    as i32 as i64;
                *thresholds.offset(2) = ((1 as f64 - weight) * (*thresholds.offset(2) << 1) as f64
                    + weight * *thresholds.offset(2) as f64)
                    as i32 as i64;
            }
        } else if current_qindex > QINDEX_LARGE_BLOCK_THR
            && is_segment_id_boosted as i32 == 0
            && (source_sad_nonrd != kHighSad as i32 || (*cpi).rc.avg_source_sad > 50000 as u64)
        {
            *thresholds.offset(1) = ((1 as f64 - weight) * (*thresholds.offset(1) << 2) as f64
                + weight * *thresholds.offset(1) as f64) as i32
                as i64;
            *thresholds.offset(2) = ((1 as f64 - weight) * (*thresholds.offset(2) << 4) as f64
                + weight * *thresholds.offset(2) as f64) as i32
                as i64;
            *thresholds.offset(3) = i64::MAX as i64;
        }
    } else if (*cpi).sf.rt_sf.prefer_large_partition_blocks >= 2 {
        *thresholds.offset(1) <<= if source_sad_nonrd <= kLowSad as i32 {
            2
        } else {
            0
        };
        *thresholds.offset(2) = if source_sad_nonrd <= kLowSad as i32 {
            3 as i64 * *thresholds.offset(2)
        } else {
            *thresholds.offset(2)
        };
    } else if (*cpi).sf.rt_sf.prefer_large_partition_blocks >= 1 {
        let fac: i32 = if source_sad_nonrd <= kLowSad as i32 {
            2
        } else {
            1
        };
        if current_qindex < QINDEX_LARGE_BLOCK_THR - 45 {
            weight = 1.0f64;
        } else if current_qindex > QINDEX_LARGE_BLOCK_THR + 45 {
            weight = 0.0f64;
        } else {
            weight = 1.0f64 - ((current_qindex - QINDEX_LARGE_BLOCK_THR + 45) / (2 * 45)) as f64;
        }
        *thresholds.offset(1) = ((1 as f64 - weight) * (*thresholds.offset(1) << 1) as f64
            + weight * *thresholds.offset(1) as f64) as i32 as i64;
        *thresholds.offset(2) = ((1 as f64 - weight) * (*thresholds.offset(2) << 1) as f64
            + weight * *thresholds.offset(2) as f64) as i32 as i64;
        *thresholds.offset(3) = ((1 as f64 - weight) * (*thresholds.offset(3) << fac) as f64
            + weight * *thresholds.offset(3) as f64) as i32 as i64;
    }
    if (*cpi).sf.part_sf.disable_8x8_part_based_on_qidx != 0 && current_qindex < 128 {
        *thresholds.offset(3) = i64::MAX as i64;
    }
}
unsafe extern "C-unwind" fn set_vbp_thresholds_key_frame(
    cpi: *mut AV1_COMP,
    thresholds: *mut i64,
    mut threshold_base: i64,
    threshold_left_shift: i32,
    num_pixels: i32,
) {
    if (*cpi).sf.rt_sf.force_large_partition_blocks_intra != 0 {
        let shift_steps: i32 = threshold_left_shift
            - (if (*cpi).oxcf.mode as i32 == ALLINTRA as i32 {
                7
            } else {
                8
            });
        if cfg!(debug_assertions) as i32 != 0 && !(shift_steps >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"shift_steps >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/var_based_part.c\0" as *const u8
                    as *const core::ffi::c_char,
                542 as u32,
                (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                    *b"set_vbp_thresholds_key_frame\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        threshold_base <<= shift_steps;
    }
    *thresholds.offset(0) = threshold_base;
    *thresholds.offset(1) = threshold_base;
    if num_pixels < RESOLUTION_720P {
        *thresholds.offset(2) = threshold_base / 3 as i64;
        *thresholds.offset(3) = threshold_base >> 1;
    } else {
        let mut shift_val: i32 = 2;
        if (*cpi).sf.rt_sf.force_large_partition_blocks_intra != 0 {
            shift_val = if (*cpi).oxcf.mode as i32 == ALLINTRA as i32 {
                1
            } else {
                0
            };
        }
        *thresholds.offset(2) = threshold_base >> shift_val;
        *thresholds.offset(3) = threshold_base >> shift_val;
    }
    *thresholds.offset(4) = threshold_base << 2;
}
#[inline]
unsafe extern "C-unwind" fn tune_thresh_based_on_resolution(
    cpi: *mut AV1_COMP,
    thresholds: *mut i64,
    mut threshold_base: i64,
    current_qindex: i32,
    source_sad_rd: i32,
    num_pixels: i32,
) {
    if num_pixels >= RESOLUTION_720P {
        *thresholds.offset(3) = *thresholds.offset(3) << 1;
    }
    if num_pixels <= RESOLUTION_288P {
        let qindex_thr: [[i32; 2]; 5] =
            [[200, 220], [140, 170], [120, 150], [200, 210], [170, 220]];
        let mut th_idx: i32 = 0;
        if (*cpi).sf.rt_sf.var_part_based_on_qidx >= 1 {
            th_idx = if source_sad_rd <= kLowSad as i32 {
                (*cpi).sf.rt_sf.var_part_based_on_qidx
            } else {
                0
            };
        }
        if (*cpi).sf.rt_sf.var_part_based_on_qidx >= 3 {
            th_idx = (*cpi).sf.rt_sf.var_part_based_on_qidx;
        }
        let qindex_low_thr: i32 = qindex_thr[th_idx as usize][0];
        let qindex_high_thr: i32 = qindex_thr[th_idx as usize][1];
        if current_qindex >= qindex_high_thr {
            threshold_base = 5 as i64 * threshold_base >> 1;
            *thresholds.offset(1) = threshold_base >> 3;
            *thresholds.offset(2) = threshold_base << 2;
            *thresholds.offset(3) = threshold_base << 5;
        } else if current_qindex < qindex_low_thr {
            *thresholds.offset(1) = threshold_base >> 3;
            *thresholds.offset(2) = threshold_base >> 1;
            *thresholds.offset(3) = threshold_base << 3;
        } else {
            let qi_diff_low: i64 = (current_qindex - qindex_low_thr) as i64;
            let qi_diff_high: i64 = (qindex_high_thr - current_qindex) as i64;
            let mut threshold_diff: i64 = (qindex_high_thr - qindex_low_thr) as i64;
            let threshold_base_high: i64 = 5 as i64 * threshold_base >> 1;
            threshold_diff = if threshold_diff > 0 as i64 {
                threshold_diff
            } else {
                1 as i64
            };
            threshold_base = (qi_diff_low * threshold_base_high + qi_diff_high * threshold_base)
                / threshold_diff;
            *thresholds.offset(1) = threshold_base >> 3;
            *thresholds.offset(2) = (qi_diff_low * threshold_base
                + qi_diff_high * (threshold_base >> 1))
                / threshold_diff;
            *thresholds.offset(3) = (qi_diff_low * (threshold_base << 5)
                + qi_diff_high * (threshold_base << 3))
                / threshold_diff;
        }
    } else if num_pixels < RESOLUTION_720P {
        *thresholds.offset(2) = 5 as i64 * threshold_base >> 2;
    } else if num_pixels < RESOLUTION_1080P {
        *thresholds.offset(2) = threshold_base << 1;
    } else if (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32 {
        if num_pixels < RESOLUTION_1440P {
            *thresholds.offset(2) = 5 as i64 * threshold_base >> 1;
        } else {
            *thresholds.offset(2) = 7 as i64 * threshold_base >> 1;
        }
    } else if (*cpi).oxcf.speed > 7 {
        *thresholds.offset(2) = 6 as i64 * threshold_base;
    } else {
        *thresholds.offset(2) = 3 as i64 * threshold_base;
    };
}
#[inline]
unsafe extern "C-unwind" fn tune_base_thresh_content(
    cpi: *mut AV1_COMP,
    threshold_base: i64,
    content_lowsumdiff: i32,
    source_sad_nonrd: i32,
    num_pixels: i32,
) -> i64 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mut updated_thresh_base: i64 = threshold_base;
    if (*cpi).noise_estimate.enabled != 0
        && content_lowsumdiff != 0
        && num_pixels > RESOLUTION_480P
        && (*cm).current_frame.frame_number > 60 as u32
    {
        let noise_level: NOISE_LEVEL =
            av1_noise_estimate_extract_level(&raw mut (*cpi).noise_estimate);
        if noise_level as u32 == kHigh as i32 as u32 {
            updated_thresh_base = 5 as i64 * updated_thresh_base >> 1;
        } else if noise_level as u32 == kMedium as i32 as u32
            && (*cpi).sf.rt_sf.prefer_large_partition_blocks == 0
        {
            updated_thresh_base = 5 as i64 * updated_thresh_base >> 2;
        }
    }
    updated_thresh_base = scale_part_thresh_content(
        updated_thresh_base,
        (*cpi).oxcf.speed,
        (*(*cpi).ppi).rtc_ref.non_reference_frame,
        ((*cpi).rc.frame_source_sad == 0 as u64) as i32,
    );
    if (*cpi).oxcf.speed >= 11
        && source_sad_nonrd > kLowSad as i32
        && (*cpi).rc.high_motion_content_screen_rtc != 0
    {
        updated_thresh_base = updated_thresh_base << 4;
    }
    return updated_thresh_base;
}
#[inline]
unsafe extern "C-unwind" fn set_vbp_thresholds(
    cpi: *mut AV1_COMP,
    thresholds: *mut i64,
    blk_sad: u64,
    qindex: i32,
    content_lowsumdiff: i32,
    source_sad_nonrd: i32,
    source_sad_rd: i32,
    is_segment_id_boosted: bool,
    lighting_change: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let is_key_frame: i32 = frame_is_intra_only(cm) as i32;
    let threshold_multiplier: i32 = if is_key_frame != 0 { 120 } else { 1 };
    let ac_q: i32 = av1_ac_quant_QTX(qindex, 0, (*(*cm).seq_params).bit_depth) as i32;
    let mut threshold_base: i64 = (threshold_multiplier * ac_q) as i64;
    let current_qindex: i32 = (*cm).quant_params.base_qindex;
    let threshold_left_shift: i32 = (*cpi).sf.rt_sf.var_part_split_threshold_shift;
    let num_pixels: i32 = (*cm).width * (*cm).height;
    if is_key_frame != 0 {
        set_vbp_thresholds_key_frame(
            cpi,
            thresholds,
            threshold_base,
            threshold_left_shift,
            num_pixels,
        );
        return;
    }
    threshold_base = tune_base_thresh_content(
        cpi,
        threshold_base,
        content_lowsumdiff,
        source_sad_nonrd,
        num_pixels,
    );
    *thresholds.offset(0) = threshold_base >> 1;
    *thresholds.offset(1) = threshold_base;
    *thresholds.offset(3) = threshold_base << threshold_left_shift;
    tune_thresh_based_on_resolution(
        cpi,
        thresholds,
        threshold_base,
        current_qindex,
        source_sad_rd,
        num_pixels,
    );
    tune_thresh_based_on_qindex(
        cpi,
        thresholds,
        blk_sad,
        current_qindex,
        num_pixels,
        is_segment_id_boosted,
        source_sad_nonrd,
        lighting_change,
    );
}
#[inline]
unsafe extern "C-unwind" fn set_low_temp_var_flag_64x64(
    mi_params: *mut CommonModeInfoParams,
    part_info: *mut PartitionSearchInfo,
    xd: *mut MACROBLOCKD,
    vt: *mut VP64x64,
    thresholds: *const i64,
    mi_col: i32,
    mi_row: i32,
) {
    if (**((*xd).mi).offset(0)).bsize as i32 == BLOCK_64X64 as i32 {
        if ((*vt).part_variances.none.variance as i64) < *thresholds.offset(0) >> 1 {
            (*part_info).variance_low[0] = 1 as u8;
        }
    } else if (**((*xd).mi).offset(0)).bsize as i32 == BLOCK_64X32 as i32 {
        let mut part_idx: i32 = 0;
        while part_idx < 2 {
            if ((*vt).part_variances.horz[part_idx as usize].variance as i64)
                < *thresholds.offset(0) >> 2
            {
                (*part_info).variance_low[(part_idx + 1) as usize] = 1 as u8;
            }
            part_idx += 1;
        }
    } else if (**((*xd).mi).offset(0)).bsize as i32 == BLOCK_32X64 as i32 {
        let mut part_idx_0: i32 = 0;
        while part_idx_0 < 2 {
            if ((*vt).part_variances.vert[part_idx_0 as usize].variance as i64)
                < *thresholds.offset(0) >> 2
            {
                (*part_info).variance_low[(part_idx_0 + 3) as usize] = 1 as u8;
            }
            part_idx_0 += 1;
        }
    } else {
        static idx: [[i32; 2]; 4] = [[0, 0], [0, 8], [8, 0], [8, 8]];
        let mut lvl1_idx: i32 = 0;
        while lvl1_idx < 4 {
            let idx_str: i32 = (*mi_params).mi_stride * (mi_row + idx[lvl1_idx as usize][0])
                + mi_col
                + idx[lvl1_idx as usize][1];
            let this_mi: *mut *mut MB_MODE_INFO =
                ((*mi_params).mi_grid_base).offset(idx_str as isize);
            if !((*mi_params).mi_cols <= mi_col + idx[lvl1_idx as usize][1]
                || (*mi_params).mi_rows <= mi_row + idx[lvl1_idx as usize][0])
            {
                if !(*this_mi).is_null() {
                    if (**this_mi).bsize as i32 == BLOCK_32X32 as i32 {
                        let threshold_32x32: i64 = 5 as i64 * *thresholds.offset(1) >> 3;
                        if ((*vt).split[lvl1_idx as usize].part_variances.none.variance as i64)
                            < threshold_32x32
                        {
                            (*part_info).variance_low[(lvl1_idx + 5) as usize] = 1 as u8;
                        }
                    } else if (**this_mi).bsize as i32 == BLOCK_16X16 as i32
                        || (**this_mi).bsize as i32 == BLOCK_32X16 as i32
                        || (**this_mi).bsize as i32 == BLOCK_16X32 as i32
                    {
                        let mut lvl2_idx: i32 = 0;
                        while lvl2_idx < 4 {
                            if ((*vt).split[lvl1_idx as usize].split[lvl2_idx as usize]
                                .part_variances
                                .none
                                .variance as i64)
                                < *thresholds.offset(2) >> 8
                            {
                                (*part_info).variance_low
                                    [((lvl1_idx << 2) + lvl2_idx + 9) as usize] = 1 as u8;
                            }
                            lvl2_idx += 1;
                        }
                    }
                }
            }
            lvl1_idx += 1;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn set_low_temp_var_flag_128x128(
    mi_params: *mut CommonModeInfoParams,
    part_info: *mut PartitionSearchInfo,
    xd: *mut MACROBLOCKD,
    vt: *mut VP128x128,
    thresholds: *const i64,
    mi_col: i32,
    mi_row: i32,
) {
    if (**((*xd).mi).offset(0)).bsize as i32 == BLOCK_128X128 as i32 {
        if ((*vt).part_variances.none.variance as i64) < *thresholds.offset(0) >> 1 {
            (*part_info).variance_low[0] = 1 as u8;
        }
    } else if (**((*xd).mi).offset(0)).bsize as i32 == BLOCK_128X64 as i32 {
        let mut part_idx: i32 = 0;
        while part_idx < 2 {
            if ((*vt).part_variances.horz[part_idx as usize].variance as i64)
                < *thresholds.offset(0) >> 2
            {
                (*part_info).variance_low[(part_idx + 1) as usize] = 1 as u8;
            }
            part_idx += 1;
        }
    } else if (**((*xd).mi).offset(0)).bsize as i32 == BLOCK_64X128 as i32 {
        let mut part_idx_0: i32 = 0;
        while part_idx_0 < 2 {
            if ((*vt).part_variances.vert[part_idx_0 as usize].variance as i64)
                < *thresholds.offset(0) >> 2
            {
                (*part_info).variance_low[(part_idx_0 + 3) as usize] = 1 as u8;
            }
            part_idx_0 += 1;
        }
    } else {
        static idx64: [[i32; 2]; 4] = [[0, 0], [0, 16], [16, 0], [16, 16]];
        static idx32: [[i32; 2]; 4] = [[0, 0], [0, 8], [8, 0], [8, 8]];
        let mut lvl1_idx: i32 = 0;
        while lvl1_idx < 4 {
            let idx_str: i32 = (*mi_params).mi_stride * (mi_row + idx64[lvl1_idx as usize][0])
                + mi_col
                + idx64[lvl1_idx as usize][1];
            let mi_64: *mut *mut MB_MODE_INFO =
                ((*mi_params).mi_grid_base).offset(idx_str as isize);
            if !(*mi_64).is_null() {
                if !((*mi_params).mi_cols <= mi_col + idx64[lvl1_idx as usize][1]
                    || (*mi_params).mi_rows <= mi_row + idx64[lvl1_idx as usize][0])
                {
                    let threshold_64x64: i64 = 5 as i64 * *thresholds.offset(1) >> 3;
                    if (**mi_64).bsize as i32 == BLOCK_64X64 as i32 {
                        if ((*((*vt).split).offset(lvl1_idx as isize))
                            .part_variances
                            .none
                            .variance as i64)
                            < threshold_64x64
                        {
                            (*part_info).variance_low[(5 + lvl1_idx) as usize] = 1 as u8;
                        }
                    } else if (**mi_64).bsize as i32 == BLOCK_64X32 as i32 {
                        let mut part_idx_1: i32 = 0;
                        while part_idx_1 < 2 {
                            if ((*((*vt).split).offset(lvl1_idx as isize))
                                .part_variances
                                .horz[part_idx_1 as usize]
                                .variance as i64)
                                < threshold_64x64 >> 1
                            {
                                (*part_info).variance_low
                                    [(9 + (lvl1_idx << 1) + part_idx_1) as usize] = 1 as u8;
                            }
                            part_idx_1 += 1;
                        }
                    } else if (**mi_64).bsize as i32 == BLOCK_32X64 as i32 {
                        let mut part_idx_2: i32 = 0;
                        while part_idx_2 < 2 {
                            if ((*((*vt).split).offset(lvl1_idx as isize))
                                .part_variances
                                .vert[part_idx_2 as usize]
                                .variance as i64)
                                < threshold_64x64 >> 1
                            {
                                (*part_info).variance_low
                                    [(17 + (lvl1_idx << 1) + part_idx_2) as usize] = 1 as u8;
                            }
                            part_idx_2 += 1;
                        }
                    } else {
                        let mut lvl2_idx: i32 = 0;
                        while lvl2_idx < 4 {
                            let idx_str1: i32 = (*mi_params).mi_stride
                                * idx32[lvl2_idx as usize][0]
                                + idx32[lvl2_idx as usize][1];
                            let mi_32: *mut *mut MB_MODE_INFO = ((*mi_params).mi_grid_base)
                                .offset(idx_str as isize)
                                .offset(idx_str1 as isize);
                            if !(*mi_32).is_null() {
                                if !((*mi_params).mi_cols
                                    <= mi_col
                                        + idx64[lvl1_idx as usize][1]
                                        + idx32[lvl2_idx as usize][1]
                                    || (*mi_params).mi_rows
                                        <= mi_row
                                            + idx64[lvl1_idx as usize][0]
                                            + idx32[lvl2_idx as usize][0])
                                {
                                    let threshold_32x32: i64 =
                                        5 as i64 * *thresholds.offset(2) >> 3;
                                    if (**mi_32).bsize as i32 == BLOCK_32X32 as i32 {
                                        if ((*((*vt).split).offset(lvl1_idx as isize)).split
                                            [lvl2_idx as usize]
                                            .part_variances
                                            .none
                                            .variance
                                            as i64)
                                            < threshold_32x32
                                        {
                                            (*part_info).variance_low
                                                [(25 + (lvl1_idx << 2) + lvl2_idx) as usize] =
                                                1 as u8;
                                        }
                                    } else if (**mi_32).bsize as i32 == BLOCK_16X16 as i32
                                        || (**mi_32).bsize as i32 == BLOCK_32X16 as i32
                                        || (**mi_32).bsize as i32 == BLOCK_16X32 as i32
                                    {
                                        let mut lvl3_idx: i32 = 0;
                                        while lvl3_idx < 4 {
                                            let none_var: *mut VPartVar =
                                                &raw mut (*((*((*((*vt).split)
                                                    .offset(lvl1_idx as isize))
                                                .split)
                                                    .as_mut_ptr()
                                                    .offset(lvl2_idx as isize))
                                                .split)
                                                    .as_mut_ptr()
                                                    .offset(lvl3_idx as isize))
                                                .part_variances
                                                .none;
                                            if ((*none_var).variance as i64)
                                                < *thresholds.offset(3) >> 8
                                            {
                                                (*part_info).variance_low[(41
                                                    + (lvl1_idx << 4)
                                                    + (lvl2_idx << 2)
                                                    + lvl3_idx)
                                                    as usize] = 1 as u8;
                                            }
                                            lvl3_idx += 1;
                                        }
                                    }
                                }
                            }
                            lvl2_idx += 1;
                        }
                    }
                }
            }
            lvl1_idx += 1;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn set_low_temp_var_flag(
    cpi: *mut AV1_COMP,
    part_info: *mut PartitionSearchInfo,
    xd: *mut MACROBLOCKD,
    vt: *mut VP128x128,
    thresholds: *mut i64,
    ref_frame_partition: MV_REFERENCE_FRAME,
    mi_col: i32,
    mi_row: i32,
    is_small_sb: bool,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if ref_frame_partition as i32 == LAST_FRAME as i32 {
        if is_small_sb {
            set_low_temp_var_flag_64x64(
                &raw mut (*cm).mi_params,
                part_info,
                xd,
                &raw mut *((*vt).split).offset(0),
                thresholds as *const i64,
                mi_col,
                mi_row,
            );
        } else {
            set_low_temp_var_flag_128x128(
                &raw mut (*cm).mi_params,
                part_info,
                xd,
                vt,
                thresholds as *const i64,
                mi_col,
                mi_row,
            );
        }
    }
}
static pos_shift_16x16: [[i32; 4]; 4] = [
    [9, 10, 13, 14],
    [11, 12, 15, 16],
    [17, 18, 21, 22],
    [19, 20, 23, 24],
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_force_skip_low_temp_var_small_sb"
)]
pub unsafe extern "C-unwind" fn av1_get_force_skip_low_temp_var_small_sb(
    variance_low: *const u8,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) -> i32 {
    let mi_x: i32 = mi_row & 0xf;
    let mi_y: i32 = mi_col & 0xf;
    let i: i32 = mi_x >> 2;
    let j: i32 = mi_y >> 2;
    let mut force_skip_low_temp_var: i32 = 0;
    match bsize as i32 {
        12 => {
            force_skip_low_temp_var = *variance_low.offset(0) as i32;
        }
        11 => {
            if mi_y == 0 && mi_x == 0 {
                force_skip_low_temp_var = *variance_low.offset(1) as i32;
            } else if mi_y == 0 && mi_x != 0 {
                force_skip_low_temp_var = *variance_low.offset(2) as i32;
            }
        }
        10 => {
            if mi_y == 0 && mi_x == 0 {
                force_skip_low_temp_var = *variance_low.offset(3) as i32;
            } else if mi_y != 0 && mi_x == 0 {
                force_skip_low_temp_var = *variance_low.offset(4) as i32;
            }
        }
        9 => {
            if mi_y == 0 && mi_x == 0 {
                force_skip_low_temp_var = *variance_low.offset(5) as i32;
            } else if mi_y != 0 && mi_x == 0 {
                force_skip_low_temp_var = *variance_low.offset(6) as i32;
            } else if mi_y == 0 && mi_x != 0 {
                force_skip_low_temp_var = *variance_low.offset(7) as i32;
            } else if mi_y != 0 && mi_x != 0 {
                force_skip_low_temp_var = *variance_low.offset(8) as i32;
            }
        }
        8 | 7 | 6 => {
            force_skip_low_temp_var =
                *variance_low.offset(pos_shift_16x16[i as usize][j as usize] as isize) as i32;
        }
        _ => {}
    }
    return force_skip_low_temp_var;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_force_skip_low_temp_var"
)]
pub unsafe extern "C-unwind" fn av1_get_force_skip_low_temp_var(
    variance_low: *const u8,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) -> i32 {
    let mut force_skip_low_temp_var: i32 = 0;
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    x = (mi_col & 0x1f) >> 4;
    y = (mi_row & 0x17) >> 3;
    let idx64: i32 = y + x;
    x = (mi_col & 0xf) >> 3;
    y = (mi_row & 0xb) >> 2;
    let idx32: i32 = y + x;
    x = (mi_col & 0x7) >> 2;
    y = (mi_row & 0x5) >> 1;
    let idx16: i32 = y + x;
    let mut idx64x32: i32 = 0;
    let mut idx32x64: i32 = 0;
    match bsize as i32 {
        15 => {
            force_skip_low_temp_var = *variance_low.offset(0) as i32;
        }
        14 => {
            if cfg!(debug_assertions) as i32 != 0 && !(mi_col & 0x1f == 0) {
                crate::platform::ferrisma_assert_fail(
                    b"(mi_col & 0x1F) == 0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/var_based_part.c\0" as *const u8
                        as *const core::ffi::c_char,
                    926 as u32,
                    (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                        *b"av1_get_force_skip_low_temp_var\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            force_skip_low_temp_var =
                *variance_low.offset((1 + (mi_row & 0x1f != 0) as i32) as isize) as i32;
        }
        13 => {
            if cfg!(debug_assertions) as i32 != 0 && !(mi_row & 0x1f == 0) {
                crate::platform::ferrisma_assert_fail(
                    b"(mi_row & 0x1F) == 0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/var_based_part.c\0" as *const u8
                        as *const core::ffi::c_char,
                    930 as u32,
                    (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                        *b"av1_get_force_skip_low_temp_var\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            force_skip_low_temp_var =
                *variance_low.offset((3 + (mi_col & 0x1f != 0) as i32) as isize) as i32;
        }
        12 => {
            force_skip_low_temp_var = *variance_low.offset((5 + idx64) as isize) as i32;
        }
        11 => {
            x = (mi_col & 0x1f) >> 4;
            y = (mi_row & 0x1f) >> 3;
            idx64x32 = (x << 1) + y % 2 + ((y >> 1) << 2);
            force_skip_low_temp_var = *variance_low.offset((9 + idx64x32) as isize) as i32;
        }
        10 => {
            x = (mi_col & 0x1f) >> 3;
            y = (mi_row & 0x1f) >> 4;
            idx32x64 = (y << 2) + x;
            force_skip_low_temp_var = *variance_low.offset((17 + idx32x64) as isize) as i32;
        }
        9 => {
            force_skip_low_temp_var =
                *variance_low.offset((25 + (idx64 << 2) + idx32) as isize) as i32;
        }
        8 | 7 | 6 => {
            force_skip_low_temp_var =
                *variance_low.offset((41 + (idx64 << 4) + (idx32 << 2) + idx16) as isize) as i32;
        }
        _ => {}
    }
    return force_skip_low_temp_var;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_variance_partition_thresholds"
)]
pub unsafe extern "C-unwind" fn av1_set_variance_partition_thresholds(
    cpi: *mut AV1_COMP,
    qindex: i32,
    content_lowsumdiff: i32,
) {
    let sf: *mut SPEED_FEATURES = &raw mut (*cpi).sf;
    if (*sf).part_sf.partition_search_type as i32 != VAR_BASED_PARTITION as i32 {
        return;
    } else {
        set_vbp_thresholds(
            cpi,
            ((*cpi).vbp_info.thresholds).as_mut_ptr(),
            0 as u64,
            qindex,
            content_lowsumdiff,
            0,
            0,
            0 != 0,
            0,
        );
        (*cpi).vbp_info.threshold_minmax = (15 + (qindex >> 3)) as i64;
    };
}
#[inline]
unsafe extern "C-unwind" fn chroma_check(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    y_sad: u32,
    y_sad_g: u32,
    y_sad_alt: u32,
    is_key_frame: bool,
    zero_motion: bool,
    uv_sad: *mut u32,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let source_sad_nonrd: i32 = (*x).content_state_sb.source_sad_nonrd as i32;
    let mut shift_upper_limit: i32 = 1;
    let mut shift_lower_limit: i32 = 3;
    let mut fac_uv: i32 = 6;
    if is_key_frame as i32 != 0 || (*cpi).oxcf.tool_cfg.enable_monochrome as i32 != 0 {
        return;
    }
    if (*cpi).oxcf.tune_cfg.content as u32 != AOM_CONTENT_SCREEN as i32 as u32 {
        if (*cpi).common.width * (*cpi).common.height >= RESOLUTION_1080P {
            fac_uv = 3;
        } else {
            fac_uv = 5;
        }
    }
    if (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32
        && (*cpi).rc.high_source_sad != 0
    {
        shift_lower_limit = 7;
    } else if (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32
        && (*cpi).rc.percent_blocks_with_motion > 90
        && (*cpi).rc.frame_source_sad > 10000 as u64
        && source_sad_nonrd > kLowSad as i32
    {
        shift_lower_limit = 8;
        shift_upper_limit = 3;
    } else if source_sad_nonrd >= kMedSad as i32
        && (*x).source_variance > 500 as u32
        && (*cpi).common.width * (*cpi).common.height >= 640 * 360
    {
        shift_upper_limit = 2;
        shift_lower_limit = if source_sad_nonrd > kMedSad as i32 {
            5
        } else {
            4
        };
    }
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let yv12: *const YV12_BUFFER_CONFIG =
        get_ref_frame_yv12_buf(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME);
    let yv12_g: *const YV12_BUFFER_CONFIG =
        get_ref_frame_yv12_buf(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME);
    let yv12_alt: *const YV12_BUFFER_CONFIG =
        get_ref_frame_yv12_buf(cm, ALTREF_FRAME as i32 as MV_REFERENCE_FRAME);
    let sf: *const scale_factors =
        get_ref_scale_factors_const(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME)
            as *const scale_factors;
    let sf_g: *const scale_factors =
        get_ref_scale_factors_const(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME)
            as *const scale_factors;
    let sf_alt: *const scale_factors =
        get_ref_scale_factors_const(cm, ALTREF_FRAME as i32 as MV_REFERENCE_FRAME)
            as *const scale_factors;
    let mut dst: buf_2d = buf_2d {
        buf: 0 as *mut u8,
        buf0: 0 as *mut u8,
        width: 0,
        height: 0,
        stride: 0,
    };
    let mut uv_sad_g: u32 = 0 as u32;
    let mut uv_sad_alt: u32 = 0 as u32;
    let mut plane: i32 = AOM_PLANE_U;
    while plane < MAX_MB_PLANE {
        let p: *mut macroblock_plane =
            &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
        let pd: *mut macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
        let bs: BLOCK_SIZE =
            get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
        if bs as i32 != BLOCK_INVALID as i32 {
            if zero_motion {
                if (*mi).ref_frame[0] as i32 == LAST_FRAME as i32 {
                    *uv_sad.offset((plane - 1) as isize) = ((*(*cpi).ppi).fn_ptr[bs as usize].sdf)
                        .expect("non-null function pointer")(
                        (*p).src.buf,
                        (*p).src.stride,
                        (*pd).pre[0].buf,
                        (*pd).pre[0].stride,
                    );
                } else {
                    let src: *mut u8 = if plane == 1 {
                        (*yv12).c2rust_unnamed_4.c2rust_unnamed.u_buffer
                    } else {
                        (*yv12).c2rust_unnamed_4.c2rust_unnamed.v_buffer
                    };
                    setup_pred_plane(
                        &raw mut dst,
                        (**((*xd).mi).offset(0)).bsize,
                        src,
                        (*yv12).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
                        (*yv12).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
                        (*yv12).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
                        (*xd).mi_row,
                        (*xd).mi_col,
                        sf,
                        (*xd).plane[plane as usize].subsampling_x,
                        (*xd).plane[plane as usize].subsampling_y,
                    );
                    *uv_sad.offset((plane - 1) as isize) = ((*(*cpi).ppi).fn_ptr[bs as usize].sdf)
                        .expect("non-null function pointer")(
                        (*p).src.buf,
                        (*p).src.stride,
                        dst.buf,
                        dst.stride,
                    );
                }
            } else {
                *uv_sad.offset((plane - 1) as isize) = ((*(*cpi).ppi).fn_ptr[bs as usize].sdf)
                    .expect("non-null function pointer")(
                    (*p).src.buf,
                    (*p).src.stride,
                    (*pd).dst.buf,
                    (*pd).dst.stride,
                );
            }
            if y_sad_g != u32::MAX {
                let src_0: *mut u8 = if plane == 1 {
                    (*yv12_g).c2rust_unnamed_4.c2rust_unnamed.u_buffer
                } else {
                    (*yv12_g).c2rust_unnamed_4.c2rust_unnamed.v_buffer
                };
                setup_pred_plane(
                    &raw mut dst,
                    (**((*xd).mi).offset(0)).bsize,
                    src_0,
                    (*yv12_g).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
                    (*yv12_g).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
                    (*yv12_g).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
                    (*xd).mi_row,
                    (*xd).mi_col,
                    sf_g,
                    (*xd).plane[plane as usize].subsampling_x,
                    (*xd).plane[plane as usize].subsampling_y,
                );
                uv_sad_g = ((*(*cpi).ppi).fn_ptr[bs as usize].sdf)
                    .expect("non-null function pointer")(
                    (*p).src.buf,
                    (*p).src.stride,
                    dst.buf,
                    dst.stride,
                );
            }
            if y_sad_alt != u32::MAX {
                let src_1: *mut u8 = if plane == 1 {
                    (*yv12_alt).c2rust_unnamed_4.c2rust_unnamed.u_buffer
                } else {
                    (*yv12_alt).c2rust_unnamed_4.c2rust_unnamed.v_buffer
                };
                setup_pred_plane(
                    &raw mut dst,
                    (**((*xd).mi).offset(0)).bsize,
                    src_1,
                    (*yv12_alt).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
                    (*yv12_alt).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
                    (*yv12_alt).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
                    (*xd).mi_row,
                    (*xd).mi_col,
                    sf_alt,
                    (*xd).plane[plane as usize].subsampling_x,
                    (*xd).plane[plane as usize].subsampling_y,
                );
                uv_sad_alt = ((*(*cpi).ppi).fn_ptr[bs as usize].sdf)
                    .expect("non-null function pointer")(
                    (*p).src.buf,
                    (*p).src.stride,
                    dst.buf,
                    dst.stride,
                );
            }
        }
        if *uv_sad.offset((plane - 1) as isize) > y_sad >> shift_upper_limit {
            (*x).color_sensitivity_sb[(plane - 1) as usize] = 1 as u8;
        } else if *uv_sad.offset((plane - 1) as isize) < y_sad >> shift_lower_limit {
            (*x).color_sensitivity_sb[(plane - 1) as usize] = 0 as u8;
        } else {
            (*x).color_sensitivity_sb[(plane - 1) as usize] = 2 as u8;
        }
        (*x).color_sensitivity_sb_g[(plane - 1) as usize] =
            (uv_sad_g > y_sad_g.wrapping_div(fac_uv as u32)) as i32 as u8;
        (*x).color_sensitivity_sb_alt[(plane - 1) as usize] =
            (uv_sad_alt > y_sad_alt.wrapping_div(fac_uv as u32)) as i32 as u8;
        plane += 1;
    }
}
unsafe extern "C-unwind" fn fill_variance_tree_leaves(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    vt: *mut VP128x128,
    force_split: *mut PART_EVAL_STATUS,
    avg_16x16: *mut [i32; 4],
    maxvar_16x16: *mut [i32; 4],
    minvar_16x16: *mut [i32; 4],
    thresholds: *mut i64,
    src_buf: *const u8,
    src_stride: i32,
    dst_buf: *const u8,
    dst_stride: i32,
    is_key_frame: bool,
    is_small_sb: bool,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let num_64x64_blocks: i32 = if is_small_sb as i32 != 0 { 1 } else { 4 };
    let compute_minmax_variance: i32 = 0;
    let segment_id: i32 = (**((*xd).mi).offset(0)).segment_id() as i32;
    let mut pixels_wide: i32 = 128;
    let mut pixels_high: i32 = 128;
    let mut border_offset_4x4: i32 = 0;
    let temporal_denoising: i32 = (*cpi).sf.rt_sf.use_rtc_tf;
    if cfg!(debug_assertions) as i32 != 0 && !(!is_key_frame || dst_buf.is_null()) {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(is_key_frame, dst_buf == NULL)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/var_based_part.c\0" as *const u8 as *const core::ffi::c_char,
            1120 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"fill_variance_tree_leaves\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if is_small_sb {
        pixels_wide = 64;
        pixels_high = 64;
    }
    if (*xd).mb_to_right_edge < 0 {
        pixels_wide += (*xd).mb_to_right_edge >> 3;
    }
    if (*xd).mb_to_bottom_edge < 0 {
        pixels_high += (*xd).mb_to_bottom_edge >> 3;
    }
    if !is_key_frame && temporal_denoising != 0 {
        border_offset_4x4 = 4;
    }
    let mut blk64_idx: i32 = 0;
    while blk64_idx < num_64x64_blocks {
        let x64_idx: i32 = (blk64_idx & 0x1) << 6;
        let y64_idx: i32 = (blk64_idx >> 0x1) << 6;
        let blk64_scale_idx: i32 = blk64_idx << 2;
        *force_split.offset((blk64_idx + 1) as isize) = PART_EVAL_ALL as i32 as PART_EVAL_STATUS;
        let mut lvl1_idx: i32 = 0;
        while lvl1_idx < 4 {
            let x32_idx: i32 = x64_idx + ((lvl1_idx & 0x1) << 5);
            let y32_idx: i32 = y64_idx + ((lvl1_idx >> 0x1) << 5);
            let lvl1_scale_idx: i32 = blk64_scale_idx + lvl1_idx << 2;
            *force_split.offset((5 + blk64_scale_idx + lvl1_idx) as isize) =
                PART_EVAL_ALL as i32 as PART_EVAL_STATUS;
            (*avg_16x16.offset(blk64_idx as isize))[lvl1_idx as usize] = 0;
            (*maxvar_16x16.offset(blk64_idx as isize))[lvl1_idx as usize] = 0;
            (*minvar_16x16.offset(blk64_idx as isize))[lvl1_idx as usize] = i32::MAX;
            let mut lvl2_idx: i32 = 0;
            while lvl2_idx < 4 {
                let x16_idx: i32 = x32_idx + ((lvl2_idx & 0x1) << 4);
                let y16_idx: i32 = y32_idx + ((lvl2_idx >> 0x1) << 4);
                let split_index: i32 = 21 + lvl1_scale_idx + lvl2_idx;
                let vst: *mut VP16x16 =
                    &raw mut *((*((*((*vt).split).offset(blk64_idx as isize)).split)
                        .as_mut_ptr()
                        .offset(lvl1_idx as isize))
                    .split)
                        .as_mut_ptr()
                        .offset(lvl2_idx as isize) as *mut VP16x16;
                *force_split.offset(split_index as isize) =
                    PART_EVAL_ALL as i32 as PART_EVAL_STATUS;
                if is_key_frame {
                    let mut lvl3_idx: i32 = 0;
                    while lvl3_idx < 4 {
                        let x8_idx: i32 = x16_idx + ((lvl3_idx & 0x1) << 3);
                        let y8_idx: i32 = y16_idx + ((lvl3_idx >> 0x1) << 3);
                        let vst2: *mut VP8x8 =
                            &raw mut *((*vst).split).as_mut_ptr().offset(lvl3_idx as isize)
                                as *mut VP8x8;
                        fill_variance_4x4avg(
                            src_buf,
                            src_stride,
                            x8_idx,
                            y8_idx,
                            vst2,
                            (*(*xd).cur_buf).flags,
                            pixels_wide,
                            pixels_high,
                            border_offset_4x4,
                        );
                        lvl3_idx += 1;
                    }
                } else {
                    fill_variance_8x8avg(
                        src_buf,
                        src_stride,
                        dst_buf,
                        dst_stride,
                        x16_idx,
                        y16_idx,
                        vst,
                        is_cur_buf_hbd(xd),
                        pixels_wide,
                        pixels_high,
                    );
                    fill_variance_tree(vst as *mut core::ffi::c_void, BLOCK_16X16);
                    let none_var: *mut VPartVar =
                        &raw mut (*((*((*((*vt).split).offset(blk64_idx as isize)).split)
                            .as_mut_ptr()
                            .offset(lvl1_idx as isize))
                        .split)
                            .as_mut_ptr()
                            .offset(lvl2_idx as isize))
                        .part_variances
                        .none;
                    get_variance(none_var);
                    let val_none_var: i32 = (*none_var).variance;
                    (*avg_16x16.offset(blk64_idx as isize))[lvl1_idx as usize] += val_none_var;
                    (*minvar_16x16.offset(blk64_idx as isize))[lvl1_idx as usize] =
                        if (*minvar_16x16.offset(blk64_idx as isize))[lvl1_idx as usize]
                            < val_none_var
                        {
                            (*minvar_16x16.offset(blk64_idx as isize))[lvl1_idx as usize]
                        } else {
                            val_none_var
                        };
                    (*maxvar_16x16.offset(blk64_idx as isize))[lvl1_idx as usize] =
                        if (*maxvar_16x16.offset(blk64_idx as isize))[lvl1_idx as usize]
                            > val_none_var
                        {
                            (*maxvar_16x16.offset(blk64_idx as isize))[lvl1_idx as usize]
                        } else {
                            val_none_var
                        };
                    if val_none_var as i64 > *thresholds.offset(3) {
                        *force_split.offset(split_index as isize) =
                            PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
                        *force_split.offset((5 + blk64_scale_idx + lvl1_idx) as isize) =
                            PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
                        *force_split.offset((blk64_idx + 1) as isize) =
                            PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
                        *force_split.offset(0) = PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
                    } else if cyclic_refresh_segment_id_boosted(segment_id) == 0
                        && compute_minmax_variance != 0
                        && val_none_var as i64 > *thresholds.offset(2)
                    {
                        let minmax: i32 = compute_minmax_8x8(
                            src_buf,
                            src_stride,
                            dst_buf,
                            dst_stride,
                            x16_idx,
                            y16_idx,
                            (*(*xd).cur_buf).flags,
                            pixels_wide,
                            pixels_high,
                        );
                        let thresh_minmax: i32 = (*cpi).vbp_info.threshold_minmax as i32;
                        if minmax > thresh_minmax {
                            *force_split.offset(split_index as isize) =
                                PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
                            *force_split.offset((5 + blk64_scale_idx + lvl1_idx) as isize) =
                                PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
                            *force_split.offset((blk64_idx + 1) as isize) =
                                PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
                            *force_split.offset(0) =
                                PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
                        }
                    }
                }
                lvl2_idx += 1;
            }
            lvl1_idx += 1;
        }
        blk64_idx += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn set_ref_frame_for_partition(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    ref_frame_partition: *mut MV_REFERENCE_FRAME,
    mi: *mut MB_MODE_INFO,
    y_sad: *mut u32,
    y_sad_g: *mut u32,
    y_sad_alt: *mut u32,
    yv12_g: *const YV12_BUFFER_CONFIG,
    yv12_alt: *const YV12_BUFFER_CONFIG,
    mi_row: i32,
    mi_col: i32,
    num_planes: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let fac: f64 = if (*cpi).svc.spatial_layer_id > 0 && (*cpi).svc.has_lower_quality_layer != 0 {
        1.0f64
    } else {
        0.9f64
    };
    let is_set_golden_ref_frame: bool =
        (*y_sad_g as f64) < fac * *y_sad as f64 && *y_sad_g < *y_sad_alt;
    let is_set_altref_ref_frame: bool =
        (*y_sad_alt as f64) < fac * *y_sad as f64 && *y_sad_alt < *y_sad_g;
    if is_set_golden_ref_frame {
        av1_setup_pre_planes(
            xd,
            0,
            yv12_g,
            mi_row,
            mi_col,
            get_ref_scale_factors(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME),
            num_planes,
        );
        (*mi).ref_frame[0] = GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME;
        (*mi).mv[0].as_int = 0 as u32;
        *y_sad = *y_sad_g;
        *ref_frame_partition = GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME;
        (*x).nonrd_prune_ref_frame_search = 0;
        (*x).sb_me_partition = 0;
    } else if is_set_altref_ref_frame {
        av1_setup_pre_planes(
            xd,
            0,
            yv12_alt,
            mi_row,
            mi_col,
            get_ref_scale_factors(cm, ALTREF_FRAME as i32 as MV_REFERENCE_FRAME),
            num_planes,
        );
        (*mi).ref_frame[0] = ALTREF_FRAME as i32 as MV_REFERENCE_FRAME;
        (*mi).mv[0].as_int = 0 as u32;
        *y_sad = *y_sad_alt;
        *ref_frame_partition = ALTREF_FRAME as i32 as MV_REFERENCE_FRAME;
        (*x).nonrd_prune_ref_frame_search = 0;
        (*x).sb_me_partition = 0;
    } else {
        *ref_frame_partition = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
        (*x).nonrd_prune_ref_frame_search = (*cpi).sf.rt_sf.nonrd_prune_ref_frame_search;
    };
}
#[inline(always)]
unsafe extern "C-unwind" fn mv_distance(mv0: *const FULLPEL_MV, mv1: *const FULLPEL_MV) -> i32 {
    return abs((*mv0).row as i32 - (*mv1).row as i32) + abs((*mv0).col as i32 - (*mv1).col as i32);
}
#[inline]
unsafe extern "C-unwind" fn evaluate_neighbour_mvs(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    y_sad: *mut u32,
    is_small_sb: bool,
    est_motion: i32,
) {
    let source_sad_nonrd: i32 = (*x).content_state_sb.source_sad_nonrd as i32;
    if est_motion > 2 && source_sad_nonrd > kMedSad as i32 {
        return;
    }
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let bsize: BLOCK_SIZE = (if is_small_sb as i32 != 0 {
        BLOCK_64X64 as i32
    } else {
        BLOCK_128X128 as i32
    }) as BLOCK_SIZE;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mut above_y_sad: u32 = u32::MAX;
    let mut left_y_sad: u32 = u32::MAX;
    let mut above_mv: FULLPEL_MV = kZeroFullMv;
    let mut left_mv: FULLPEL_MV = kZeroFullMv;
    let mut subpel_mv_limits: SubpelMvLimits = SubpelMvLimits {
        col_min: 0,
        col_max: 0,
        row_min: 0,
        row_max: 0,
    };
    let dummy_mv: MV = {
        let init = mv {
            row: 0 as i16,
            col: 0 as i16,
        };
        init
    };
    av1_set_subpel_mv_search_range(
        &raw mut subpel_mv_limits,
        &raw mut (*x).mv_limits,
        &dummy_mv,
    );
    let mut best_mv: FULLPEL_MV =
        get_fullmv_from_mv(&raw mut (*((*mi).mv).as_mut_ptr().offset(0)).as_mv);
    let multi: i32 = if est_motion > 2 && source_sad_nonrd > kLowSad as i32 {
        7
    } else {
        8
    };
    if (*xd).up_available {
        let above_mbmi: *const MB_MODE_INFO = (*xd).above_mbmi;
        if (*above_mbmi).mode as i32 >= INTRA_MODE_END as i32
            && (*above_mbmi).ref_frame[0] as i32 == LAST_FRAME as i32
        {
            let mut temp: MV = (*above_mbmi).mv[0].as_mv;
            clamp_mv(&raw mut temp, &raw mut subpel_mv_limits);
            above_mv = get_fullmv_from_mv(&raw mut temp);
            if mv_distance(&raw mut best_mv, &raw mut above_mv) > 0 {
                let ref_buf: *const u8 = get_buf_from_fullmv(
                    &raw mut *((*((*xd).plane).as_mut_ptr().offset(0)).pre)
                        .as_mut_ptr()
                        .offset(0),
                    &raw mut above_mv,
                );
                above_y_sad = ((*(*cpi).ppi).fn_ptr[bsize as usize].sdf)
                    .expect("non-null function pointer")(
                    (*x).plane[0].src.buf,
                    (*x).plane[0].src.stride,
                    ref_buf,
                    (*xd).plane[0].pre[0].stride,
                );
            }
        }
    }
    if (*xd).left_available {
        let left_mbmi: *const MB_MODE_INFO = (*xd).left_mbmi;
        if (*left_mbmi).mode as i32 >= INTRA_MODE_END as i32
            && (*left_mbmi).ref_frame[0] as i32 == LAST_FRAME as i32
        {
            let mut temp_0: MV = (*left_mbmi).mv[0].as_mv;
            clamp_mv(&raw mut temp_0, &raw mut subpel_mv_limits);
            left_mv = get_fullmv_from_mv(&raw mut temp_0);
            if mv_distance(&raw mut best_mv, &raw mut left_mv) > 0
                && mv_distance(&raw mut above_mv, &raw mut left_mv) > 0
            {
                let ref_buf_0: *const u8 = get_buf_from_fullmv(
                    &raw mut *((*((*xd).plane).as_mut_ptr().offset(0)).pre)
                        .as_mut_ptr()
                        .offset(0),
                    &raw mut left_mv,
                );
                left_y_sad = ((*(*cpi).ppi).fn_ptr[bsize as usize].sdf)
                    .expect("non-null function pointer")(
                    (*x).plane[0].src.buf,
                    (*x).plane[0].src.stride,
                    ref_buf_0,
                    (*xd).plane[0].pre[0].stride,
                );
            }
        }
    }
    if above_y_sad < (multi as u32).wrapping_mul(*y_sad) >> 3 && above_y_sad < left_y_sad {
        *y_sad = above_y_sad;
        (*mi).mv[0].as_mv = get_mv_from_fullmv(&raw mut above_mv);
        clamp_mv(
            &raw mut (*((*mi).mv).as_mut_ptr().offset(0)).as_mv,
            &raw mut subpel_mv_limits,
        );
    }
    if left_y_sad < (multi as u32).wrapping_mul(*y_sad) >> 3 && left_y_sad < above_y_sad {
        *y_sad = left_y_sad;
        (*mi).mv[0].as_mv = get_mv_from_fullmv(&raw mut left_mv);
        clamp_mv(
            &raw mut (*((*mi).mv).as_mut_ptr().offset(0)).as_mv,
            &raw mut subpel_mv_limits,
        );
    }
}
unsafe extern "C-unwind" fn do_int_pro_motion_estimation(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    y_sad: *mut u32,
    mi_row: i32,
    mi_col: i32,
    source_sad_nonrd: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let large_search: i32 = ((*cpi).oxcf.tune_cfg.content as u32
        == AOM_CONTENT_SCREEN as i32 as u32
        || source_sad_nonrd > kMedSad as i32
            && (*cm).width * (*cm).height > 1280 * 720
            && (*cpi).rc.high_motion_content_screen_rtc == 0) as i32;
    let max_sw: i32 = if (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32 {
        512
    } else {
        256
    };
    let increase_col_sw: i32 =
        (source_sad_nonrd > kMedSad as i32 && (*cpi).rc.high_motion_content_screen_rtc == 0) as i32;
    let mut me_search_size_col: i32 = if large_search != 0 {
        if increase_col_sw != 0 {
            max_sw
        } else {
            96
        }
    } else {
        block_size_wide[(*(*cm).seq_params).sb_size as usize] as i32 >> 1
    };
    let mut me_search_size_row: i32 = if large_search != 0 {
        if source_sad_nonrd > kMedSad as i32 {
            max_sw
        } else {
            192
        }
    } else {
        block_size_high[(*(*cm).seq_params).sb_size as usize] as i32 >> 1
    };
    if (*cm).width * (*cm).height >= 3840 * 2160 {
        me_search_size_row = me_search_size_row << 1;
        me_search_size_col = me_search_size_col << 1;
    }
    let mut y_sad_zero: u32 = 0;
    *y_sad = av1_int_pro_motion_estimation(
        cpi,
        x,
        (*(*cm).seq_params).sb_size,
        mi_row,
        mi_col,
        &raw const kZeroMv,
        &raw mut y_sad_zero,
        me_search_size_col,
        me_search_size_row,
        1,
        large_search,
    );
    if large_search != 0 {
        let thresh_sad: u32 = (if (*(*cm).seq_params).sb_size as i32 == BLOCK_128X128 as i32 {
            50000
        } else {
            20000
        }) as u32;
        if *y_sad < y_sad_zero >> 1 && *y_sad < thresh_sad {
            (*x).sb_me_partition = 1;
            (*x).sb_me_mv.as_int = (*mi).mv[0].as_int;
            if (*cpi).svc.temporal_layer_id == 0 {
                if abs((*mi).mv[0].as_mv.col as i32) > 16 && abs((*mi).mv[0].as_mv.row as i32) == 0
                {
                    (*x).sb_col_scroll += 1;
                } else if abs((*mi).mv[0].as_mv.row as i32) > 16
                    && abs((*mi).mv[0].as_mv.col as i32) == 0
                {
                    (*x).sb_row_scroll += 1;
                }
            }
        } else {
            (*x).sb_me_partition = 0;
            *y_sad = y_sad_zero;
            (*mi).mv[0].as_int = 0 as u32;
        }
    }
}
unsafe extern "C-unwind" fn setup_planes(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    y_sad: *mut u32,
    y_sad_g: *mut u32,
    y_sad_alt: *mut u32,
    y_sad_last: *mut u32,
    ref_frame_partition: *mut MV_REFERENCE_FRAME,
    sf_no_scale: *mut scale_factors,
    mi_row: i32,
    mi_col: i32,
    is_small_sb: bool,
    scaled_ref_last: bool,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut scaled_ref_golden: bool = 0 != 0;
    let mut scaled_ref_alt: bool = 0 != 0;
    let bsize: BLOCK_SIZE = (if is_small_sb as i32 != 0 {
        BLOCK_64X64 as i32
    } else {
        BLOCK_128X128 as i32
    }) as BLOCK_SIZE;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let yv12: *const YV12_BUFFER_CONFIG = if scaled_ref_last as i32 != 0 {
        av1_get_scaled_ref_frame(cpi, LAST_FRAME as i32) as *const YV12_BUFFER_CONFIG
    } else {
        get_ref_frame_yv12_buf(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME)
    };
    if cfg!(debug_assertions) as i32 != 0 && yv12.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"yv12 != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/var_based_part.c\0" as *const u8 as *const core::ffi::c_char,
            1405 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"setup_planes\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut yv12_g: *const YV12_BUFFER_CONFIG = 0 as *const YV12_BUFFER_CONFIG;
    let mut yv12_alt: *const YV12_BUFFER_CONFIG = 0 as *const YV12_BUFFER_CONFIG;
    let use_last_ref: i32 = ((*cpi).ref_frame_flags & AOM_LAST_FLAG as i32 != 0
        || (*cpi).svc.number_spatial_layers > 1) as i32;
    let use_golden_ref: i32 = (*cpi).ref_frame_flags & AOM_GOLD_FLAG as i32;
    let use_alt_ref: i32 = ((*(*cpi).ppi).rtc_ref.set_ref_frame_config != 0
        || (*cpi).sf.rt_sf.use_nonrd_altref_frame != 0
        || (*cpi).sf.rt_sf.use_comp_ref_nonrd != 0 && (*cpi).sf.rt_sf.ref_frame_comp_nonrd[2] == 1)
        as i32;
    if ((*cpi).svc.number_spatial_layers == 1 || (*cpi).svc.has_lower_quality_layer != 0)
        && use_golden_ref != 0
        && ((*x).content_state_sb.source_sad_nonrd as u32 != kZeroSad as i32 as u32
            || use_last_ref == 0)
    {
        yv12_g = get_ref_frame_yv12_buf(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME);
        if !yv12_g.is_null()
            && ((*yv12_g).c2rust_unnamed_2.c2rust_unnamed.y_crop_height != (*cm).height
                || (*yv12_g).c2rust_unnamed_1.c2rust_unnamed.y_crop_width != (*cm).width)
        {
            yv12_g = av1_get_scaled_ref_frame(cpi, GOLDEN_FRAME as i32);
            scaled_ref_golden = 1 != 0;
        }
        if !yv12_g.is_null() && (yv12_g != yv12 || use_last_ref == 0) {
            av1_setup_pre_planes(
                xd,
                0,
                yv12_g,
                mi_row,
                mi_col,
                if scaled_ref_golden as i32 != 0 {
                    0 as *mut scale_factors
                } else {
                    get_ref_scale_factors(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME)
                },
                num_planes,
            );
            *y_sad_g = ((*(*cpi).ppi).fn_ptr[bsize as usize].sdf)
                .expect("non-null function pointer")(
                (*x).plane[AOM_PLANE_Y as usize].src.buf,
                (*x).plane[AOM_PLANE_Y as usize].src.stride,
                (*xd).plane[AOM_PLANE_Y as usize].pre[0].buf,
                (*xd).plane[AOM_PLANE_Y as usize].pre[0].stride,
            );
        }
    }
    if ((*cpi).svc.number_spatial_layers == 1 || (*cpi).svc.has_lower_quality_layer != 0)
        && use_alt_ref != 0
        && (*cpi).ref_frame_flags & AOM_ALT_FLAG as i32 != 0
        && ((*x).content_state_sb.source_sad_nonrd as u32 != kZeroSad as i32 as u32
            || use_last_ref == 0)
    {
        yv12_alt = get_ref_frame_yv12_buf(cm, ALTREF_FRAME as i32 as MV_REFERENCE_FRAME);
        if !yv12_alt.is_null()
            && ((*yv12_alt).c2rust_unnamed_2.c2rust_unnamed.y_crop_height != (*cm).height
                || (*yv12_alt).c2rust_unnamed_1.c2rust_unnamed.y_crop_width != (*cm).width)
        {
            yv12_alt = av1_get_scaled_ref_frame(cpi, ALTREF_FRAME as i32);
            scaled_ref_alt = 1 != 0;
        }
        if !yv12_alt.is_null() && (yv12_alt != yv12 || use_last_ref == 0) {
            av1_setup_pre_planes(
                xd,
                0,
                yv12_alt,
                mi_row,
                mi_col,
                if scaled_ref_alt as i32 != 0 {
                    0 as *mut scale_factors
                } else {
                    get_ref_scale_factors(cm, ALTREF_FRAME as i32 as MV_REFERENCE_FRAME)
                },
                num_planes,
            );
            *y_sad_alt = ((*(*cpi).ppi).fn_ptr[bsize as usize].sdf)
                .expect("non-null function pointer")(
                (*x).plane[AOM_PLANE_Y as usize].src.buf,
                (*x).plane[AOM_PLANE_Y as usize].src.stride,
                (*xd).plane[AOM_PLANE_Y as usize].pre[0].buf,
                (*xd).plane[AOM_PLANE_Y as usize].pre[0].stride,
            );
        }
    }
    if use_last_ref != 0 {
        let source_sad_nonrd: i32 = (*x).content_state_sb.source_sad_nonrd as i32;
        av1_setup_pre_planes(
            xd,
            0,
            yv12,
            mi_row,
            mi_col,
            if scaled_ref_last as i32 != 0 {
                0 as *mut scale_factors
            } else {
                get_ref_scale_factors(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME)
            },
            num_planes,
        );
        (*mi).ref_frame[0] = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
        (*mi).ref_frame[1] = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
        (*mi).bsize = (*(*cm).seq_params).sb_size;
        (*mi).mv[0].as_int = 0 as u32;
        (*mi).interp_filters = av1_broadcast_interp_filter(BILINEAR);
        let mut est_motion: i32 = (*cpi).sf.rt_sf.estimate_motion_for_var_based_partition;
        if est_motion > 2 && source_sad_nonrd > kMedSad as i32 {
            est_motion = 2;
        }
        if (est_motion == 1 || est_motion == 2)
            && (*xd).mb_to_right_edge >= 0
            && (*xd).mb_to_bottom_edge >= 0
            && (*x).source_variance > 100 as u32
            && source_sad_nonrd > kLowSad as i32
        {
            do_int_pro_motion_estimation(cpi, x, y_sad, mi_row, mi_col, source_sad_nonrd);
        }
        if *y_sad == u32::MAX {
            *y_sad = ((*(*cpi).ppi).fn_ptr[bsize as usize].sdf).expect("non-null function pointer")(
                (*x).plane[AOM_PLANE_Y as usize].src.buf,
                (*x).plane[AOM_PLANE_Y as usize].src.stride,
                (*xd).plane[AOM_PLANE_Y as usize].pre[0].buf,
                (*xd).plane[AOM_PLANE_Y as usize].pre[0].stride,
            );
        }
        if est_motion >= 2 && ((*xd).up_available as i32 != 0 || (*xd).left_available as i32 != 0) {
            evaluate_neighbour_mvs(cpi, x, y_sad, is_small_sb, est_motion);
        }
        *y_sad_last = *y_sad;
    }
    set_ref_frame_for_partition(
        cpi,
        x,
        xd,
        ref_frame_partition,
        mi,
        y_sad,
        y_sad_g,
        y_sad_alt,
        yv12_g,
        yv12_alt,
        mi_row,
        mi_col,
        num_planes,
    );
    if (*mi).mv[0].as_int != 0 as u32 {
        if !scaled_ref_last {
            set_ref_ptrs(cm, xd, (*mi).ref_frame[0], (*mi).ref_frame[1]);
        } else {
            (*xd).block_ref_scale_factors[0] = sf_no_scale;
            (*xd).block_ref_scale_factors[1] = sf_no_scale;
        }
        av1_enc_build_inter_predictor(
            cm,
            xd,
            mi_row,
            mi_col,
            0 as *const BUFFER_SET,
            (*(*cm).seq_params).sb_size,
            AOM_PLANE_Y,
            num_planes - 1,
        );
    }
}
#[inline]
unsafe extern "C-unwind" fn get_part_eval_based_on_sub_blk_var(
    var_16x16_info: *mut VP16x16,
    threshold16: i64,
) -> PART_EVAL_STATUS {
    let mut max_8x8_var: i32 = 0;
    let mut min_8x8_var: i32 = i32::MAX;
    let mut split_idx: i32 = 0;
    while split_idx < 4 {
        get_variance(
            &raw mut (*((*var_16x16_info).split)
                .as_mut_ptr()
                .offset(split_idx as isize))
            .part_variances
            .none,
        );
        let this_8x8_var: i32 = (*var_16x16_info).split[split_idx as usize]
            .part_variances
            .none
            .variance;
        max_8x8_var = if this_8x8_var > max_8x8_var {
            this_8x8_var
        } else {
            max_8x8_var
        };
        min_8x8_var = if this_8x8_var < min_8x8_var {
            this_8x8_var
        } else {
            min_8x8_var
        };
        split_idx += 1;
    }
    return (if (max_8x8_var - min_8x8_var) as i64 > threshold16 << 2 {
        PART_EVAL_ONLY_SPLIT as i32
    } else {
        PART_EVAL_ONLY_NONE as i32
    }) as PART_EVAL_STATUS;
}
#[inline]
extern "C-unwind" fn is_set_force_zeromv_skip_based_on_src_sad(
    set_zeromv_skip_based_on_source_sad: i32,
    source_sad_nonrd: SOURCE_SAD,
) -> bool {
    if set_zeromv_skip_based_on_source_sad == 0 {
        return 0 != 0;
    }
    if set_zeromv_skip_based_on_source_sad >= 3 {
        return source_sad_nonrd as u32 <= kLowSad as i32 as u32;
    } else if set_zeromv_skip_based_on_source_sad >= 2 {
        return source_sad_nonrd as u32 <= kVeryLowSad as i32 as u32;
    } else if set_zeromv_skip_based_on_source_sad >= 1 {
        return source_sad_nonrd as u32 == kZeroSad as i32 as u32;
    }
    return 0 != 0;
}
#[inline]
unsafe extern "C-unwind" fn set_force_zeromv_skip_for_sb(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    tile: *const TileInfo,
    vt: *mut VP128x128,
    uv_sad: *mut u32,
    mi_row: i32,
    mi_col: i32,
    y_sad: u32,
    bsize: BLOCK_SIZE,
) -> bool {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if !is_set_force_zeromv_skip_based_on_src_sad(
        (*cpi).sf.rt_sf.set_zeromv_skip_based_on_source_sad,
        (*x).content_state_sb.source_sad_nonrd,
    ) {
        return 0 != 0;
    }
    let shift: i32 = if (*cpi).sf.rt_sf.increase_source_sad_thresh != 0 {
        1
    } else {
        0
    };
    let block_width: i32 = mi_size_wide[(*(*cm).seq_params).sb_size as usize] as i32;
    let block_height: i32 = mi_size_high[(*(*cm).seq_params).sb_size as usize] as i32;
    let thresh_exit_part_y: u32 = (*cpi).zeromv_skip_thresh_exit_part[bsize as usize] << shift;
    let mut thresh_exit_part_uv: u32 = ((3 as u32).wrapping_mul(thresh_exit_part_y) >> 2) << shift;
    if (*x).content_state_sb.source_sad_nonrd as u32 >= kVeryLowSad as i32 as u32
        && (*cpi).sf.rt_sf.part_early_exit_zeromv == 1
    {
        thresh_exit_part_uv = thresh_exit_part_uv >> 3;
    }
    if mi_col + block_width <= (*tile).mi_col_end
        && mi_row + block_height <= (*tile).mi_row_end
        && y_sad < thresh_exit_part_y
        && *uv_sad.offset(0) < thresh_exit_part_uv
        && *uv_sad.offset(1) < thresh_exit_part_uv
    {
        set_block_size(cpi, mi_row, mi_col, bsize);
        (*x).force_zeromv_skip_for_sb = 1;
        aom_free(vt as *mut core::ffi::c_void);
        return 1 != 0;
    } else if (*x).content_state_sb.source_sad_nonrd as u32 == kZeroSad as i32 as u32
        && (*cpi).sf.rt_sf.part_early_exit_zeromv >= 2
    {
        (*x).force_zeromv_skip_for_sb = 2;
    }
    return 0 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_choose_var_based_partitioning"
)]
pub unsafe extern "C-unwind" fn av1_choose_var_based_partitioning(
    cpi: *mut AV1_COMP,
    tile: *const TileInfo,
    td: *mut ThreadData,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let vbp_thresholds: *const i64 = ((*cpi).vbp_info.thresholds).as_mut_ptr();
    let mut force_split: [PART_EVAL_STATUS; 85] = [0; 85];
    let mut avg_64x64: i32 = 0;
    let mut max_var_32x32: [i32; 4] = [0; 4];
    let mut min_var_32x32: [i32; 4] = [0; 4];
    let mut var_32x32: i32 = 0;
    let mut var_64x64: i32 = 0;
    let mut min_var_64x64: i32 = i32::MAX;
    let mut max_var_64x64: i32 = 0;
    let mut avg_16x16: [[i32; 4]; 4] = [[0; 4]; 4];
    let mut maxvar_16x16: [[i32; 4]; 4] = [[0; 4]; 4];
    let mut minvar_16x16: [[i32; 4]; 4] = [[0; 4]; 4];
    let mut src_buf: *const u8 = 0 as *const u8;
    let mut dst_buf: *const u8 = 0 as *const u8;
    let mut dst_stride: i32 = 0;
    let mut uv_sad: [u32; 2] = [0; 2];
    let mut noise_level: NOISE_LEVEL = kLow;
    let mut is_zero_motion: bool = 1 != 0;
    let mut scaled_ref_last: bool = 0 != 0;
    let mut sf_no_scale: scale_factors = scale_factors {
        x_scale_fp: 0,
        y_scale_fp: 0,
        x_step_q4: 0,
        y_step_q4: 0,
    };
    av1_setup_scale_factors_for_frame(
        &raw mut sf_no_scale,
        (*cm).width,
        (*cm).height,
        (*cm).width,
        (*cm).height,
    );
    let mut is_key_frame: bool = frame_is_intra_only(cm) != 0
        || (*(*cpi).ppi).use_svc != 0
            && (*((*cpi).svc.layer_context).offset((*cpi).svc.temporal_layer_id as isize))
                .is_key_frame
                != 0;
    if cfg!(debug_assertions) as i32 != 0
        && !((*(*cm).seq_params).sb_size as i32 == BLOCK_64X64 as i32
            || (*(*cm).seq_params).sb_size as i32 == BLOCK_128X128 as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"cm->seq_params->sb_size == BLOCK_64X64 || cm->seq_params->sb_size == BLOCK_128X128\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/var_based_part.c\0" as *const u8 as *const core::ffi::c_char,
            1638 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"av1_choose_var_based_partitioning\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let is_small_sb: bool = (*(*cm).seq_params).sb_size as i32 == BLOCK_64X64 as i32;
    let num_64x64_blocks: i32 = if is_small_sb as i32 != 0 { 1 } else { 4 };
    let mut y_sad: u32 = u32::MAX;
    let mut y_sad_g: u32 = u32::MAX;
    let mut y_sad_alt: u32 = u32::MAX;
    let mut y_sad_last: u32 = u32::MAX;
    let bsize: BLOCK_SIZE = (if is_small_sb as i32 != 0 {
        BLOCK_64X64 as i32
    } else {
        BLOCK_128X128 as i32
    }) as BLOCK_SIZE;
    if (*cpi).sf.rt_sf.skip_encoding_non_reference_slide_change != 0
        && (*cpi).rc.high_source_sad != 0
        && (*(*cpi).ppi).rtc_ref.non_reference_frame != 0
    {
        let mi: *mut *mut MB_MODE_INFO = ((*cm).mi_params.mi_grid_base).offset(get_mi_grid_idx(
            &raw mut (*cm).mi_params,
            mi_row,
            mi_col,
        ) as isize);
        av1_set_fixed_partitioning(cpi, tile, mi, mi_row, mi_col, bsize);
        (*x).force_zeromv_skip_for_sb = 1;
        return 0;
    }
    let mut ref_frame_partition: MV_REFERENCE_FRAME = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
    let mut thresholds: [i64; 5] = [
        *vbp_thresholds.offset(0),
        *vbp_thresholds.offset(1),
        *vbp_thresholds.offset(2),
        *vbp_thresholds.offset(3),
        *vbp_thresholds.offset(4),
    ];
    let segment_id: i32 = (**((*xd).mi).offset(0)).segment_id() as i32;
    let mut blk_sad: u64 = 0 as u64;
    if !((*cpi).src_sad_blk_64x64).is_null()
        && (*cpi).svc.spatial_layer_id == (*cpi).svc.number_spatial_layers - 1
    {
        let sb_size_by_mb: i32 = if (*(*cm).seq_params).sb_size as i32 == BLOCK_128X128 as i32 {
            (*(*cm).seq_params).mib_size >> 1
        } else {
            (*(*cm).seq_params).mib_size
        };
        let sb_cols: i32 = ((*cm).mi_params.mi_cols + sb_size_by_mb - 1) / sb_size_by_mb;
        let sbi_col: i32 = mi_col / sb_size_by_mb;
        let sbi_row: i32 = mi_row / sb_size_by_mb;
        blk_sad = *((*cpi).src_sad_blk_64x64).offset((sbi_col + sbi_row * sb_cols) as isize);
    }
    let is_segment_id_boosted: bool = (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
        && (*cm).seg.enabled as i32 != 0
        && cyclic_refresh_segment_id_boosted(segment_id) != 0;
    let sb_qindex: i32 = clamp(
        if (*cm).delta_q_info.delta_q_present_flag != 0 {
            (*cm).quant_params.base_qindex + (*x).delta_qindex
        } else {
            (*cm).quant_params.base_qindex
        },
        0,
        QINDEX_RANGE - 1,
    ) as i32;
    let qindex: i32 = if is_segment_id_boosted as i32 != 0 || (*cpi).roi.delta_qp_enabled != 0 {
        av1_get_qindex(&raw mut (*cm).seg, segment_id, sb_qindex) as i32
    } else {
        sb_qindex
    };
    set_vbp_thresholds(
        cpi,
        thresholds.as_mut_ptr(),
        blk_sad,
        qindex,
        (*x).content_state_sb.low_sumdiff,
        (*x).content_state_sb.source_sad_nonrd as i32,
        (*x).content_state_sb.source_sad_rd as i32,
        is_segment_id_boosted,
        (*x).content_state_sb.lighting_change,
    );
    src_buf = (*x).plane[AOM_PLANE_Y as usize].src.buf;
    let src_stride: i32 = (*x).plane[AOM_PLANE_Y as usize].src.stride;
    force_split[0] = PART_EVAL_ALL as i32 as PART_EVAL_STATUS;
    memset(
        ((*x).part_search_info.variance_low).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[u8; 105]>() as usize,
    );
    if frame_is_intra_only(cm) == 0 {
        let ref_0: *const YV12_BUFFER_CONFIG =
            get_ref_frame_yv12_buf(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME);
        if ref_0.is_null() {
            is_key_frame = 1 != 0;
        } else if (*ref_0).c2rust_unnamed_2.c2rust_unnamed.y_crop_height != (*cm).height
            || (*ref_0).c2rust_unnamed_1.c2rust_unnamed.y_crop_width != (*cm).width
        {
            scaled_ref_last = 1 != 0;
            let ref_scaled: *const YV12_BUFFER_CONFIG =
                av1_get_scaled_ref_frame(cpi, LAST_FRAME as i32);
            if ref_scaled.is_null() {
                is_key_frame = 1 != 0;
            }
        }
    }
    (*x).source_variance = u32::MAX;
    if (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0
        && (*x).content_state_sb.source_sad_nonrd as u32 > kLowSad as i32 as u32
    {
        (*x).source_variance = av1_get_perpixel_variance_facade(
            cpi,
            xd,
            &raw mut (*((*x).plane).as_mut_ptr().offset(0)).src,
            (*(*cm).seq_params).sb_size,
            AOM_PLANE_Y,
        );
    }
    if !is_key_frame {
        setup_planes(
            cpi,
            x,
            &raw mut y_sad,
            &raw mut y_sad_g,
            &raw mut y_sad_alt,
            &raw mut y_sad_last,
            &raw mut ref_frame_partition,
            &raw mut sf_no_scale,
            mi_row,
            mi_col,
            is_small_sb,
            scaled_ref_last,
        );
        let mi_0: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
        if (*mi_0).mv[0].as_int != 0 as u32 {
            dst_buf = (*xd).plane[AOM_PLANE_Y as usize].dst.buf;
            dst_stride = (*xd).plane[AOM_PLANE_Y as usize].dst.stride;
            is_zero_motion = 0 != 0;
        } else {
            dst_buf = (*xd).plane[AOM_PLANE_Y as usize].pre[0].buf;
            dst_stride = (*xd).plane[AOM_PLANE_Y as usize].pre[0].stride;
        }
    } else {
        dst_buf = 0 as *const u8;
        dst_stride = 0;
    }
    memset(
        &raw mut uv_sad as *mut [u32; 2] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[u32; 2]>() as usize,
    );
    chroma_check(
        cpi,
        x,
        bsize,
        y_sad_last,
        y_sad_g,
        y_sad_alt,
        is_key_frame,
        is_zero_motion,
        uv_sad.as_mut_ptr(),
    );
    (*x).force_zeromv_skip_for_sb = 0;
    let mut vt: *mut VP128x128 = 0 as *mut VP128x128;
    if cfg!(debug_assertions) as i32 != 0 && (*(*xd).error_info).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(xd->error_info)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/var_based_part.c\0" as *const u8 as *const core::ffi::c_char,
            1761 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"av1_choose_var_based_partitioning\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    vt = aom_malloc(::core::mem::size_of::<VP128x128>() as usize) as *mut VP128x128;
    if vt.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*xd).error_info as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate vt at %s:%d\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/var_based_part.c\0" as *const u8
                    as *const core::ffi::c_char,
                1761,
            );
        } else {
            aom_internal_error(
                (*xd).error_info as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate vt\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    (*vt).split = (*td).vt64x64;
    if !is_key_frame
        && (*cpi).sf.rt_sf.part_early_exit_zeromv != 0
        && (*cpi).rc.frames_since_key > 30
        && segment_id == CR_SEGMENT_ID_BASE
        && ref_frame_partition as i32 == LAST_FRAME as i32
        && (**((*xd).mi).offset(0)).mv[0].as_int == 0 as u32
    {
        if set_force_zeromv_skip_for_sb(
            cpi,
            x,
            tile,
            vt,
            uv_sad.as_mut_ptr(),
            mi_row,
            mi_col,
            y_sad,
            bsize,
        ) {
            return 0;
        }
    }
    if (*cpi).noise_estimate.enabled != 0 {
        noise_level = av1_noise_estimate_extract_level(&raw mut (*cpi).noise_estimate);
    }
    fill_variance_tree_leaves(
        cpi,
        x,
        vt,
        force_split.as_mut_ptr(),
        avg_16x16.as_mut_ptr(),
        maxvar_16x16.as_mut_ptr(),
        minvar_16x16.as_mut_ptr(),
        thresholds.as_mut_ptr(),
        src_buf,
        src_stride,
        dst_buf,
        dst_stride,
        is_key_frame,
        is_small_sb,
    );
    avg_64x64 = 0;
    let mut blk64_idx: i32 = 0;
    while blk64_idx < num_64x64_blocks {
        max_var_32x32[blk64_idx as usize] = 0;
        min_var_32x32[blk64_idx as usize] = i32::MAX;
        let blk64_scale_idx: i32 = blk64_idx << 2;
        let mut lvl1_idx: i32 = 0;
        while lvl1_idx < 4 {
            let lvl1_scale_idx: i32 = blk64_scale_idx + lvl1_idx << 2;
            let mut lvl2_idx: i32 = 0;
            while lvl2_idx < 4 {
                if is_key_frame {
                    let vtemp: *mut VP16x16 =
                        &raw mut *((*((*((*vt).split).offset(blk64_idx as isize)).split)
                            .as_mut_ptr()
                            .offset(lvl1_idx as isize))
                        .split)
                            .as_mut_ptr()
                            .offset(lvl2_idx as isize) as *mut VP16x16;
                    let mut lvl3_idx: i32 = 0;
                    while lvl3_idx < 4 {
                        fill_variance_tree(
                            &raw mut *((*vtemp).split).as_mut_ptr().offset(lvl3_idx as isize)
                                as *mut VP8x8 as *mut core::ffi::c_void,
                            BLOCK_8X8,
                        );
                        lvl3_idx += 1;
                    }
                    fill_variance_tree(vtemp as *mut core::ffi::c_void, BLOCK_16X16);
                    get_variance(&raw mut (*vtemp).part_variances.none);
                    if (*vtemp).part_variances.none.variance as i64 > thresholds[3] {
                        let split_index: i32 = 21 + lvl1_scale_idx + lvl2_idx;
                        force_split[split_index as usize] = (if (*cpi)
                            .sf
                            .rt_sf
                            .vbp_prune_16x16_split_using_min_max_sub_blk_var
                            as i32
                            != 0
                        {
                            get_part_eval_based_on_sub_blk_var(vtemp, thresholds[3]) as i32
                        } else {
                            PART_EVAL_ONLY_SPLIT as i32
                        })
                            as PART_EVAL_STATUS;
                        force_split[(5 + blk64_scale_idx + lvl1_idx) as usize] =
                            PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
                        force_split[(blk64_idx + 1) as usize] =
                            PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
                        force_split[0] = PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
                    }
                }
                lvl2_idx += 1;
            }
            fill_variance_tree(
                &raw mut *((*((*vt).split).offset(blk64_idx as isize)).split)
                    .as_mut_ptr()
                    .offset(lvl1_idx as isize) as *mut VP32x32
                    as *mut core::ffi::c_void,
                BLOCK_32X32,
            );
            let mut frame_sad_thresh: u64 = 20000 as u64;
            let is_360p_or_smaller: i32 = ((*cm).width * (*cm).height <= RESOLUTION_360P) as i32;
            if (*cpi).svc.number_temporal_layers > 2 && (*cpi).svc.temporal_layer_id == 0 {
                frame_sad_thresh = frame_sad_thresh << 1;
            }
            if force_split[(5 + blk64_scale_idx + lvl1_idx) as usize] as i32 == PART_EVAL_ALL as i32
            {
                get_variance(
                    &raw mut (*((*((*vt).split).offset(blk64_idx as isize)).split)
                        .as_mut_ptr()
                        .offset(lvl1_idx as isize))
                    .part_variances
                    .none,
                );
                var_32x32 = (*((*vt).split).offset(blk64_idx as isize)).split[lvl1_idx as usize]
                    .part_variances
                    .none
                    .variance;
                max_var_32x32[blk64_idx as usize] = if var_32x32 > max_var_32x32[blk64_idx as usize]
                {
                    var_32x32
                } else {
                    max_var_32x32[blk64_idx as usize]
                };
                min_var_32x32[blk64_idx as usize] = if var_32x32 < min_var_32x32[blk64_idx as usize]
                {
                    var_32x32
                } else {
                    min_var_32x32[blk64_idx as usize]
                };
                let max_min_var_16X16_diff: i32 = maxvar_16x16[blk64_idx as usize]
                    [lvl1_idx as usize]
                    - minvar_16x16[blk64_idx as usize][lvl1_idx as usize];
                if var_32x32 as i64 > thresholds[2]
                    || !is_key_frame
                        && var_32x32 as i64 > thresholds[2] >> 1
                        && var_32x32 > avg_16x16[blk64_idx as usize][lvl1_idx as usize] >> 1
                {
                    force_split[(5 + blk64_scale_idx + lvl1_idx) as usize] =
                        PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
                    force_split[(blk64_idx + 1) as usize] =
                        PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
                    force_split[0] = PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
                } else if !is_key_frame
                    && is_360p_or_smaller != 0
                    && (max_min_var_16X16_diff as i64 > thresholds[2] >> 1
                        && maxvar_16x16[blk64_idx as usize][lvl1_idx as usize] as i64
                            > thresholds[2]
                        || (*cpi).sf.rt_sf.prefer_large_partition_blocks != 0
                            && (*x).content_state_sb.source_sad_nonrd as u32
                                > kLowSad as i32 as u32
                            && (*cpi).rc.frame_source_sad < frame_sad_thresh
                            && maxvar_16x16[blk64_idx as usize][lvl1_idx as usize] as i64
                                > thresholds[2] >> 4
                            && maxvar_16x16[blk64_idx as usize][lvl1_idx as usize]
                                > minvar_16x16[blk64_idx as usize][lvl1_idx as usize] << 2)
                {
                    force_split[(5 + blk64_scale_idx + lvl1_idx) as usize] =
                        PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
                    force_split[(blk64_idx + 1) as usize] =
                        PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
                    force_split[0] = PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
                }
            }
            lvl1_idx += 1;
        }
        if force_split[(1 + blk64_idx) as usize] as i32 == PART_EVAL_ALL as i32 {
            fill_variance_tree(
                &raw mut *((*vt).split).offset(blk64_idx as isize) as *mut VP64x64
                    as *mut core::ffi::c_void,
                BLOCK_64X64,
            );
            get_variance(
                &raw mut (*((*vt).split).offset(blk64_idx as isize))
                    .part_variances
                    .none,
            );
            var_64x64 = (*((*vt).split).offset(blk64_idx as isize))
                .part_variances
                .none
                .variance;
            max_var_64x64 = if var_64x64 > max_var_64x64 {
                var_64x64
            } else {
                max_var_64x64
            };
            min_var_64x64 = if var_64x64 < min_var_64x64 {
                var_64x64
            } else {
                min_var_64x64
            };
            let max_min_var_32x32_diff: i32 =
                max_var_32x32[blk64_idx as usize] - min_var_32x32[blk64_idx as usize];
            let check_max_var: i32 =
                (max_var_32x32[blk64_idx as usize] as i64 > thresholds[1] >> 1) as i32;
            let check_noise_lvl: bool = noise_level as u32 >= kMedium as i32 as u32
                || (*(*cpi).ppi).use_svc != 0
                || (*cpi).sf.rt_sf.prefer_large_partition_blocks != 0;
            let set_threshold: i64 = 3 as i64 * (thresholds[1] >> 3);
            if !is_key_frame
                && max_min_var_32x32_diff as i64 > set_threshold
                && check_max_var != 0
                && check_noise_lvl as i32 != 0
            {
                force_split[(1 + blk64_idx) as usize] =
                    PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
                force_split[0] = PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
            }
            avg_64x64 += var_64x64;
        }
        if is_small_sb {
            force_split[0] = PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
        }
        blk64_idx += 1;
    }
    if force_split[0] as i32 == PART_EVAL_ALL as i32 {
        fill_variance_tree(vt as *mut core::ffi::c_void, BLOCK_128X128);
        get_variance(&raw mut (*vt).part_variances.none);
        let set_avg_64x64: i32 = 9 * avg_64x64 >> 5;
        if !is_key_frame && (*vt).part_variances.none.variance > set_avg_64x64 {
            force_split[0] = PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
        }
        if !is_key_frame
            && (max_var_64x64 - min_var_64x64) as i64 > 3 as i64 * (thresholds[0] >> 3)
            && max_var_64x64 as i64 > thresholds[0] >> 1
        {
            force_split[0] = PART_EVAL_ONLY_SPLIT as i32 as PART_EVAL_STATUS;
        }
    }
    if mi_col + 32 > (*tile).mi_col_end
        || mi_row + 32 > (*tile).mi_row_end
        || set_vt_partitioning(
            cpi,
            xd,
            tile,
            vt as *mut core::ffi::c_void,
            BLOCK_128X128,
            mi_row,
            mi_col,
            thresholds[0],
            BLOCK_16X16,
            force_split[0],
        ) == 0
    {
        let mut blk64_idx_0: i32 = 0;
        while blk64_idx_0 < num_64x64_blocks {
            let x64_idx: i32 = (blk64_idx_0 & 0x1) << 4;
            let y64_idx: i32 = (blk64_idx_0 >> 0x1) << 4;
            let blk64_scale_idx_0: i32 = blk64_idx_0 << 2;
            if !(set_vt_partitioning(
                cpi,
                xd,
                tile,
                &raw mut *((*vt).split).offset(blk64_idx_0 as isize) as *mut VP64x64
                    as *mut core::ffi::c_void,
                BLOCK_64X64,
                mi_row + y64_idx,
                mi_col + x64_idx,
                thresholds[1],
                BLOCK_16X16,
                force_split[(1 + blk64_idx_0) as usize],
            ) != 0)
            {
                let mut lvl1_idx_0: i32 = 0;
                while lvl1_idx_0 < 4 {
                    let x32_idx: i32 = (lvl1_idx_0 & 0x1) << 3;
                    let y32_idx: i32 = (lvl1_idx_0 >> 0x1) << 3;
                    let lvl1_scale_idx_0: i32 = blk64_scale_idx_0 + lvl1_idx_0 << 2;
                    if !(set_vt_partitioning(
                        cpi,
                        xd,
                        tile,
                        &raw mut *((*((*vt).split).offset(blk64_idx_0 as isize)).split)
                            .as_mut_ptr()
                            .offset(lvl1_idx_0 as isize) as *mut VP32x32
                            as *mut core::ffi::c_void,
                        BLOCK_32X32,
                        mi_row + y64_idx + y32_idx,
                        mi_col + x64_idx + x32_idx,
                        thresholds[2],
                        BLOCK_16X16,
                        force_split[(5 + blk64_scale_idx_0 + lvl1_idx_0) as usize],
                    ) != 0)
                    {
                        let mut lvl2_idx_0: i32 = 0;
                        while lvl2_idx_0 < 4 {
                            let x16_idx: i32 = (lvl2_idx_0 & 0x1) << 2;
                            let y16_idx: i32 = (lvl2_idx_0 >> 0x1) << 2;
                            let split_index_0: i32 = 21 + lvl1_scale_idx_0 + lvl2_idx_0;
                            let vtemp_0: *mut VP16x16 =
                                &raw mut *((*((*((*vt).split).offset(blk64_idx_0 as isize)).split)
                                    .as_mut_ptr()
                                    .offset(lvl1_idx_0 as isize))
                                .split)
                                    .as_mut_ptr()
                                    .offset(lvl2_idx_0 as isize)
                                    as *mut VP16x16;
                            if !(set_vt_partitioning(
                                cpi,
                                xd,
                                tile,
                                vtemp_0 as *mut core::ffi::c_void,
                                BLOCK_16X16,
                                mi_row + y64_idx + y32_idx + y16_idx,
                                mi_col + x64_idx + x32_idx + x16_idx,
                                thresholds[3],
                                BLOCK_8X8,
                                force_split[split_index_0 as usize],
                            ) != 0)
                            {
                                let mut lvl3_idx_0: i32 = 0;
                                while lvl3_idx_0 < 4 {
                                    let x8_idx: i32 = (lvl3_idx_0 & 0x1) << 1;
                                    let y8_idx: i32 = (lvl3_idx_0 >> 0x1) << 1;
                                    set_block_size(
                                        cpi,
                                        mi_row + y64_idx + y32_idx + y16_idx + y8_idx,
                                        mi_col + x64_idx + x32_idx + x16_idx + x8_idx,
                                        BLOCK_8X8,
                                    );
                                    lvl3_idx_0 += 1;
                                }
                            }
                            lvl2_idx_0 += 1;
                        }
                    }
                    lvl1_idx_0 += 1;
                }
            }
            blk64_idx_0 += 1;
        }
    }
    if (*cpi).sf.rt_sf.short_circuit_low_temp_var != 0 {
        set_low_temp_var_flag(
            cpi,
            &raw mut (*x).part_search_info,
            xd,
            vt,
            thresholds.as_mut_ptr(),
            ref_frame_partition,
            mi_col,
            mi_row,
            is_small_sb,
        );
    }
    aom_free(vt as *mut core::ffi::c_void);
    return 0;
}
