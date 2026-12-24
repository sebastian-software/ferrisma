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

// Ported from upstream/aom/av1/encoder/rd.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_mem::aom_mem::aom_malloc;
#[cfg(target_arch = "x86_64")]
use crate::av1::common::av1_rtcd::av1_interp_cubic_rate_dist;
use crate::av1::common::pred_common::av1_get_pred_context_switchable_interp;
use crate::av1::common::quant_common::{av1_dc_quant_QTX, av1_get_qindex};
use crate::av1::common::reconinter::av1_wedge_params_lookup;
use crate::av1::encoder::cost::av1_cost_tokens_from_cdf;
use crate::av1::encoder::encodemv::{av1_build_nmv_cost_table, av1_get_ref_mv_from_stack};
use crate::av1::encoder::ratectrl::av1_convert_qindex_to_q;
use crate::av1::encoder::types::*;
use crate::platform::libm::{floor, pow, rint, sqrt};
use crate::types::*;
use libc::{abs, memcpy, memset};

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
unsafe extern "C-unwind" fn aom_once(func: Option<unsafe extern "C-unwind" fn() -> ()>) {
    static LOCK: std::sync::Once = std::sync::Once::new();
    LOCK.call_once(|| {
        if let Some(routine) = func {
            unsafe { routine() }
        }
    });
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
#[inline]
unsafe extern "C-unwind" fn clamp_mv(mv: *mut MV, mv_limits: *const SubpelMvLimits) {
    (*mv).col = clamp((*mv).col as i32, (*mv_limits).col_min, (*mv_limits).col_max) as i16;
    (*mv).row = clamp((*mv).row as i32, (*mv_limits).row_min, (*mv_limits).row_max) as i16;
}
#[inline]
unsafe extern "C-unwind" fn av1_extract_interp_filter(
    filters: int_interpfilters,
    dir: i32,
) -> InterpFilter {
    return (if dir != 0 {
        filters.as_filters.x_filter as i32
    } else {
        filters.as_filters.y_filter as i32
    }) as InterpFilter;
}
static av1_ext_tx_inv: [[i32; 16]; 6] = [
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [9, 0, 3, 1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [9, 0, 10, 11, 3, 1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [9, 10, 11, 0, 1, 2, 4, 5, 3, 6, 7, 8, 0, 0, 0, 0],
    [9, 10, 11, 12, 13, 14, 15, 0, 1, 2, 4, 5, 3, 6, 7, 8],
];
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
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_is_wedge_used(sb_type: BLOCK_SIZE) -> i32 {
    return (av1_wedge_params_lookup[sb_type as usize].wedge_types > 0) as i32;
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
unsafe extern "C-unwind" fn av1_allow_intrabc(cm: *const AV1_COMMON) -> i32 {
    return (frame_is_intra_only(cm) != 0
        && (*cm).features.allow_screen_content_tools as i32 != 0
        && (*cm).features.allow_intrabc as i32 != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_filter_intra_allowed_bsize(
    cm: *const AV1_COMMON,
    bs: BLOCK_SIZE,
) -> i32 {
    if (*(*cm).seq_params).enable_filter_intra == 0 || bs as i32 == BLOCK_INVALID as i32 {
        return 0;
    }
    return (block_size_wide[bs as usize] as i32 <= 32 && block_size_high[bs as usize] as i32 <= 32)
        as i32;
}
static real_time_ref_combos: [[MV_REFERENCE_FRAME; 2]; 4] = [
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        NONE_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
        NONE_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        NONE_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
        NONE_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
];
#[inline]
unsafe extern "C-unwind" fn mode_offset(mode: PREDICTION_MODE) -> i32 {
    if mode as i32 >= NEARESTMV as i32 {
        return mode as i32 - NEARESTMV as i32;
    } else {
        match mode as i32 {
            0 => return 0,
            1 => return 1,
            2 => return 2,
            9 => return 3,
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/rd.h\0" as *const u8 as *const core::ffi::c_char,
                        87 as u32,
                        (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(
                            *b"mode_offset\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                return -1;
            }
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_set_error_per_bit(errorperbit: *mut i32, rdmult: i32) {
    *errorperbit = if rdmult >> 6 > 1 { rdmult >> 6 } else { 1 };
}
#[inline]
unsafe extern "C-unwind" fn is_stat_generation_stage(cpi: *const AV1_COMP) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*cpi).compressor_stage as i32 == LAP_STAGE as i32)
            || (*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
                && (*(*cpi).ppi).lap_enabled != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->compressor_stage == LAP_STAGE, cpi->oxcf.pass == AOM_RC_ONE_PASS && cpi->ppi->lap_enabled)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8
                as *const core::ffi::c_char,
            4142 as u32,
            (::core::mem::transmute::<
                [u8; 25],
                [core::ffi::c_char; 25],
            >(*b"is_stat_generation_stage\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*cpi).oxcf.pass as u32 == AOM_RC_FIRST_PASS as i32 as u32
        || (*cpi).compressor_stage as i32 == LAP_STAGE as i32) as i32;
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
unsafe extern "C-unwind" fn av1_need_dv_costs(cpi: *const AV1_COMP) -> bool {
    return ((*cpi).sf.rt_sf.use_nonrd_pick_mode == 0 || (*cpi).sf.rt_sf.rt_use_intrabc != 0)
        && av1_allow_intrabc(&(*cpi).common) != 0
        && is_stat_generation_stage(cpi) == 0;
}
#[inline]
unsafe extern "C-unwind" fn is_frame_resize_pending(cpi: *const AV1_COMP) -> i32 {
    let resize_pending_params: *const ResizePendingParams = &(*cpi).resize_pending_params;
    return ((*resize_pending_params).width != 0
        && (*resize_pending_params).height != 0
        && ((*cpi).common.width != (*resize_pending_params).width
            || (*cpi).common.height != (*resize_pending_params).height)) as i32;
}
static intra_mode_list: [PREDICTION_MODE; 4] = [
    DC_PRED as i32 as PREDICTION_MODE,
    V_PRED as i32 as PREDICTION_MODE,
    H_PRED as i32 as PREDICTION_MODE,
    SMOOTH_PRED as i32 as PREDICTION_MODE,
];
static inter_mode_list: [PREDICTION_MODE; 4] = [
    NEARESTMV as i32 as PREDICTION_MODE,
    NEARMV as i32 as PREDICTION_MODE,
    GLOBALMV as i32 as PREDICTION_MODE,
    NEWMV as i32 as PREDICTION_MODE,
];
static mode_idx: [[THR_MODES; 4]; 8] = [
    [
        THR_DC as i32 as THR_MODES,
        THR_V_PRED as i32 as THR_MODES,
        THR_H_PRED as i32 as THR_MODES,
        THR_SMOOTH as i32 as THR_MODES,
    ],
    [
        THR_NEARESTMV as i32 as THR_MODES,
        THR_NEARMV as i32 as THR_MODES,
        THR_GLOBALMV as i32 as THR_MODES,
        THR_NEWMV as i32 as THR_MODES,
    ],
    [
        THR_NEARESTL2 as i32 as THR_MODES,
        THR_NEARL2 as i32 as THR_MODES,
        THR_GLOBALL2 as i32 as THR_MODES,
        THR_NEWL2 as i32 as THR_MODES,
    ],
    [
        THR_NEARESTL3 as i32 as THR_MODES,
        THR_NEARL3 as i32 as THR_MODES,
        THR_GLOBALL3 as i32 as THR_MODES,
        THR_NEWL3 as i32 as THR_MODES,
    ],
    [
        THR_NEARESTG as i32 as THR_MODES,
        THR_NEARG as i32 as THR_MODES,
        THR_GLOBALG as i32 as THR_MODES,
        THR_NEWG as i32 as THR_MODES,
    ],
    [
        THR_NEARESTB as i32 as THR_MODES,
        THR_NEARB as i32 as THR_MODES,
        THR_GLOBALB as i32 as THR_MODES,
        THR_NEWB as i32 as THR_MODES,
    ],
    [
        THR_NEARESTA2 as i32 as THR_MODES,
        THR_NEARA2 as i32 as THR_MODES,
        THR_GLOBALA2 as i32 as THR_MODES,
        THR_NEWA2 as i32 as THR_MODES,
    ],
    [
        THR_NEARESTA as i32 as THR_MODES,
        THR_NEARA as i32 as THR_MODES,
        THR_GLOBALA as i32 as THR_MODES,
        THR_NEWA as i32 as THR_MODES,
    ],
];
static rd_thresh_block_size_factor: [u8; 22] = [
    2, 3, 3, 4, 6, 6, 8, 12, 12, 16, 24, 24, 32, 48, 48, 64, 4, 4, 8, 8, 16, 16,
];
static use_intra_ext_tx_for_txsize: [[i32; 4]; 3] = [[1, 1, 1, 1], [1, 1, 0, 0], [0, 0, 1, 0]];
static use_inter_ext_tx_for_txsize: [[i32; 4]; 4] =
    [[1, 1, 1, 1], [1, 1, 0, 0], [0, 0, 1, 0], [0, 1, 1, 1]];
static av1_ext_tx_set_idx_to_type: [[i32; 4]; 2] = [
    [
        EXT_TX_SET_DCTONLY as i32,
        EXT_TX_SET_DTT4_IDTX_1DDCT as i32,
        EXT_TX_SET_DTT4_IDTX as i32,
        0,
    ],
    [
        EXT_TX_SET_DCTONLY as i32,
        EXT_TX_SET_ALL16 as i32,
        EXT_TX_SET_DTT9_IDTX_1DDCT as i32,
        EXT_TX_SET_DCT_IDTX as i32,
    ],
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fill_mode_rates")]
pub unsafe extern "C-unwind" fn av1_fill_mode_rates(
    cm: *mut AV1_COMMON,
    mode_costs: *mut ModeCosts,
    fc: *mut FRAME_CONTEXT,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    i = 0;
    while i < PARTITION_CONTEXTS {
        av1_cost_tokens_from_cdf(
            ((*mode_costs).partition_cost[i as usize]).as_mut_ptr(),
            ((*fc).partition_cdf[i as usize]).as_mut_ptr(),
            0 as *const i32,
        );
        i += 1;
    }
    if (*cm).current_frame.skip_mode_info.skip_mode_flag != 0 {
        i = 0;
        while i < SKIP_MODE_CONTEXTS {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).skip_mode_cost[i as usize]).as_mut_ptr(),
                ((*fc).skip_mode_cdfs[i as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            i += 1;
        }
    } else {
        memset(
            &raw mut (*mode_costs).skip_mode_cost as *mut [[i32; 2]; 3] as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<[[i32; 2]; 3]>() as usize,
        );
    }
    i = 0;
    while i < SKIP_CONTEXTS {
        av1_cost_tokens_from_cdf(
            ((*mode_costs).skip_txfm_cost[i as usize]).as_mut_ptr(),
            ((*fc).skip_txfm_cdfs[i as usize]).as_mut_ptr(),
            0 as *const i32,
        );
        i += 1;
    }
    i = 0;
    while i < KF_MODE_CONTEXTS {
        j = 0;
        while j < KF_MODE_CONTEXTS {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).y_mode_costs[i as usize][j as usize]).as_mut_ptr(),
                ((*fc).kf_y_cdf[i as usize][j as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            j += 1;
        }
        i += 1;
    }
    i = 0;
    while i < BLOCK_SIZE_GROUPS {
        av1_cost_tokens_from_cdf(
            ((*mode_costs).mbmode_cost[i as usize]).as_mut_ptr(),
            ((*fc).y_mode_cdf[i as usize]).as_mut_ptr(),
            0 as *const i32,
        );
        i += 1;
    }
    i = 0;
    while i < CFL_ALLOWED_TYPES as i32 {
        j = 0;
        while j < INTRA_MODES as i32 {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).intra_uv_mode_cost[i as usize][j as usize]).as_mut_ptr(),
                ((*fc).uv_mode_cdf[i as usize][j as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            j += 1;
        }
        i += 1;
    }
    av1_cost_tokens_from_cdf(
        ((*mode_costs).filter_intra_mode_cost).as_mut_ptr(),
        ((*fc).filter_intra_mode_cdf).as_mut_ptr(),
        0 as *const i32,
    );
    i = 0;
    while i < BLOCK_SIZES_ALL as i32 {
        if av1_filter_intra_allowed_bsize(cm, i as BLOCK_SIZE) != 0 {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).filter_intra_cost[i as usize]).as_mut_ptr(),
                ((*fc).filter_intra_cdfs[i as usize]).as_mut_ptr(),
                0 as *const i32,
            );
        }
        i += 1;
    }
    i = 0;
    while i < (SWITCHABLE_FILTERS as i32 + 1) * 4 {
        av1_cost_tokens_from_cdf(
            ((*mode_costs).switchable_interp_costs[i as usize]).as_mut_ptr(),
            ((*fc).switchable_interp_cdf[i as usize]).as_mut_ptr(),
            0 as *const i32,
        );
        i += 1;
    }
    i = 0;
    while i < PALATTE_BSIZE_CTXS {
        av1_cost_tokens_from_cdf(
            ((*mode_costs).palette_y_size_cost[i as usize]).as_mut_ptr(),
            ((*fc).palette_y_size_cdf[i as usize]).as_mut_ptr(),
            0 as *const i32,
        );
        av1_cost_tokens_from_cdf(
            ((*mode_costs).palette_uv_size_cost[i as usize]).as_mut_ptr(),
            ((*fc).palette_uv_size_cdf[i as usize]).as_mut_ptr(),
            0 as *const i32,
        );
        j = 0;
        while j < PALETTE_Y_MODE_CONTEXTS {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).palette_y_mode_cost[i as usize][j as usize]).as_mut_ptr(),
                ((*fc).palette_y_mode_cdf[i as usize][j as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            j += 1;
        }
        i += 1;
    }
    i = 0;
    while i < PALETTE_UV_MODE_CONTEXTS {
        av1_cost_tokens_from_cdf(
            ((*mode_costs).palette_uv_mode_cost[i as usize]).as_mut_ptr(),
            ((*fc).palette_uv_mode_cdf[i as usize]).as_mut_ptr(),
            0 as *const i32,
        );
        i += 1;
    }
    i = 0;
    while i < PALETTE_SIZES as i32 {
        j = 0;
        while j < PALETTE_COLOR_INDEX_CONTEXTS {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).palette_y_color_cost[i as usize][j as usize]).as_mut_ptr(),
                ((*fc).palette_y_color_index_cdf[i as usize][j as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            av1_cost_tokens_from_cdf(
                ((*mode_costs).palette_uv_color_cost[i as usize][j as usize]).as_mut_ptr(),
                ((*fc).palette_uv_color_index_cdf[i as usize][j as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            j += 1;
        }
        i += 1;
    }
    let mut sign_cost: [i32; 8] = [0; 8];
    av1_cost_tokens_from_cdf(
        sign_cost.as_mut_ptr(),
        ((*fc).cfl_sign_cdf).as_mut_ptr(),
        0 as *const i32,
    );
    let mut joint_sign: i32 = 0;
    while joint_sign < CFL_SIGNS as i32 * CFL_SIGNS as i32 - 1 {
        let cost_u: *mut i32 =
            ((*mode_costs).cfl_cost[joint_sign as usize][CFL_PRED_U as i32 as usize]).as_mut_ptr();
        let cost_v: *mut i32 =
            ((*mode_costs).cfl_cost[joint_sign as usize][CFL_PRED_V as i32 as usize]).as_mut_ptr();
        if (joint_sign + 1) * 11 >> 5 == CFL_SIGN_ZERO as i32 {
            memset(
                cost_u as *mut core::ffi::c_void,
                0,
                (CFL_ALPHABET_SIZE as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
            );
        } else {
            let cdf_u: *const aom_cdf_prob =
                ((*fc).cfl_alpha_cdf[(joint_sign + 1 - CFL_SIGNS as i32) as usize]).as_mut_ptr();
            av1_cost_tokens_from_cdf(cost_u, cdf_u, 0 as *const i32);
        }
        if joint_sign + 1 - CFL_SIGNS as i32 * ((joint_sign + 1) * 11 >> 5) == CFL_SIGN_ZERO as i32
        {
            memset(
                cost_v as *mut core::ffi::c_void,
                0,
                (CFL_ALPHABET_SIZE as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
            );
        } else {
            let cdf_v: *const aom_cdf_prob = ((*fc).cfl_alpha_cdf[((joint_sign + 1
                - CFL_SIGNS as i32 * ((joint_sign + 1) * 11 >> 5))
                * CFL_SIGNS as i32
                + ((joint_sign + 1) * 11 >> 5)
                - CFL_SIGNS as i32)
                as usize])
                .as_mut_ptr();
            av1_cost_tokens_from_cdf(cost_v, cdf_v, 0 as *const i32);
        }
        let mut u: i32 = 0;
        while u < CFL_ALPHABET_SIZE {
            *cost_u.offset(u as isize) += sign_cost[joint_sign as usize];
            u += 1;
        }
        joint_sign += 1;
    }
    i = 0;
    while i < TX_SIZES as i32 - (TX_4X4 as i32 + 1) {
        j = 0;
        while j < TX_SIZE_CONTEXTS {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).tx_size_cost[i as usize][j as usize]).as_mut_ptr(),
                ((*fc).tx_size_cdf[i as usize][j as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            j += 1;
        }
        i += 1;
    }
    i = 0;
    while i < (TX_SIZES as i32 - TX_8X8 as i32) * 6 - 3 {
        av1_cost_tokens_from_cdf(
            ((*mode_costs).txfm_partition_cost[i as usize]).as_mut_ptr(),
            ((*fc).txfm_partition_cdf[i as usize]).as_mut_ptr(),
            0 as *const i32,
        );
        i += 1;
    }
    i = TX_4X4 as i32;
    while i < EXT_TX_SIZES {
        let mut s: i32 = 0;
        s = 1;
        while s < EXT_TX_SETS_INTER {
            if use_inter_ext_tx_for_txsize[s as usize][i as usize] != 0 {
                av1_cost_tokens_from_cdf(
                    ((*mode_costs).inter_tx_type_costs[s as usize][i as usize]).as_mut_ptr(),
                    ((*fc).inter_ext_tx_cdf[s as usize][i as usize]).as_mut_ptr(),
                    (av1_ext_tx_inv[av1_ext_tx_set_idx_to_type[1][s as usize] as usize]).as_ptr(),
                );
            }
            s += 1;
        }
        s = 1;
        while s < EXT_TX_SETS_INTRA {
            if use_intra_ext_tx_for_txsize[s as usize][i as usize] != 0 {
                j = 0;
                while j < INTRA_MODES as i32 {
                    av1_cost_tokens_from_cdf(
                        ((*mode_costs).intra_tx_type_costs[s as usize][i as usize][j as usize])
                            .as_mut_ptr(),
                        ((*fc).intra_ext_tx_cdf[s as usize][i as usize][j as usize]).as_mut_ptr(),
                        (av1_ext_tx_inv[av1_ext_tx_set_idx_to_type[0][s as usize] as usize])
                            .as_ptr(),
                    );
                    j += 1;
                }
            }
            s += 1;
        }
        i += 1;
    }
    i = 0;
    while i < DIRECTIONAL_MODES {
        av1_cost_tokens_from_cdf(
            ((*mode_costs).angle_delta_cost[i as usize]).as_mut_ptr(),
            ((*fc).angle_delta_cdf[i as usize]).as_mut_ptr(),
            0 as *const i32,
        );
        i += 1;
    }
    av1_cost_tokens_from_cdf(
        ((*mode_costs).intrabc_cost).as_mut_ptr(),
        ((*fc).intrabc_cdf).as_mut_ptr(),
        0 as *const i32,
    );
    i = 0;
    while i < SPATIAL_PREDICTION_PROBS {
        av1_cost_tokens_from_cdf(
            ((*mode_costs).spatial_pred_cost[i as usize]).as_mut_ptr(),
            ((*fc).seg.spatial_pred_seg_cdf[i as usize]).as_mut_ptr(),
            0 as *const i32,
        );
        i += 1;
    }
    i = 0;
    while i < SEG_TEMPORAL_PRED_CTXS {
        av1_cost_tokens_from_cdf(
            ((*mode_costs).tmp_pred_cost[i as usize]).as_mut_ptr(),
            ((*fc).seg.pred_cdf[i as usize]).as_mut_ptr(),
            0 as *const i32,
        );
        i += 1;
    }
    if frame_is_intra_only(cm) == 0 {
        i = 0;
        while i < COMP_INTER_CONTEXTS {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).comp_inter_cost[i as usize]).as_mut_ptr(),
                ((*fc).comp_inter_cdf[i as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            i += 1;
        }
        i = 0;
        while i < REF_CONTEXTS {
            j = 0;
            while j < SINGLE_REFS as i32 - 1 {
                av1_cost_tokens_from_cdf(
                    ((*mode_costs).single_ref_cost[i as usize][j as usize]).as_mut_ptr(),
                    ((*fc).single_ref_cdf[i as usize][j as usize]).as_mut_ptr(),
                    0 as *const i32,
                );
                j += 1;
            }
            i += 1;
        }
        i = 0;
        while i < COMP_REF_TYPE_CONTEXTS {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).comp_ref_type_cost[i as usize]).as_mut_ptr(),
                ((*fc).comp_ref_type_cdf[i as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            i += 1;
        }
        i = 0;
        while i < UNI_COMP_REF_CONTEXTS {
            j = 0;
            while j < UNIDIR_COMP_REFS as i32 - 1 {
                av1_cost_tokens_from_cdf(
                    ((*mode_costs).uni_comp_ref_cost[i as usize][j as usize]).as_mut_ptr(),
                    ((*fc).uni_comp_ref_cdf[i as usize][j as usize]).as_mut_ptr(),
                    0 as *const i32,
                );
                j += 1;
            }
            i += 1;
        }
        i = 0;
        while i < REF_CONTEXTS {
            j = 0;
            while j < FWD_REFS as i32 - 1 {
                av1_cost_tokens_from_cdf(
                    ((*mode_costs).comp_ref_cost[i as usize][j as usize]).as_mut_ptr(),
                    ((*fc).comp_ref_cdf[i as usize][j as usize]).as_mut_ptr(),
                    0 as *const i32,
                );
                j += 1;
            }
            i += 1;
        }
        i = 0;
        while i < REF_CONTEXTS {
            j = 0;
            while j < BWD_REFS as i32 - 1 {
                av1_cost_tokens_from_cdf(
                    ((*mode_costs).comp_bwdref_cost[i as usize][j as usize]).as_mut_ptr(),
                    ((*fc).comp_bwdref_cdf[i as usize][j as usize]).as_mut_ptr(),
                    0 as *const i32,
                );
                j += 1;
            }
            i += 1;
        }
        i = 0;
        while i < INTRA_INTER_CONTEXTS {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).intra_inter_cost[i as usize]).as_mut_ptr(),
                ((*fc).intra_inter_cdf[i as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            i += 1;
        }
        i = 0;
        while i < NEWMV_MODE_CONTEXTS {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).newmv_mode_cost[i as usize]).as_mut_ptr(),
                ((*fc).newmv_cdf[i as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            i += 1;
        }
        i = 0;
        while i < GLOBALMV_MODE_CONTEXTS {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).zeromv_mode_cost[i as usize]).as_mut_ptr(),
                ((*fc).zeromv_cdf[i as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            i += 1;
        }
        i = 0;
        while i < REFMV_MODE_CONTEXTS {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).refmv_mode_cost[i as usize]).as_mut_ptr(),
                ((*fc).refmv_cdf[i as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            i += 1;
        }
        i = 0;
        while i < DRL_MODE_CONTEXTS {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).drl_mode_cost0[i as usize]).as_mut_ptr(),
                ((*fc).drl_cdf[i as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            i += 1;
        }
        i = 0;
        while i < INTER_MODE_CONTEXTS {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).inter_compound_mode_cost[i as usize]).as_mut_ptr(),
                ((*fc).inter_compound_mode_cdf[i as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            i += 1;
        }
        i = 0;
        while i < BLOCK_SIZES_ALL as i32 {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).compound_type_cost[i as usize]).as_mut_ptr(),
                ((*fc).compound_type_cdf[i as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            i += 1;
        }
        i = 0;
        while i < BLOCK_SIZES_ALL as i32 {
            if av1_is_wedge_used(i as BLOCK_SIZE) != 0 {
                av1_cost_tokens_from_cdf(
                    ((*mode_costs).wedge_idx_cost[i as usize]).as_mut_ptr(),
                    ((*fc).wedge_idx_cdf[i as usize]).as_mut_ptr(),
                    0 as *const i32,
                );
            }
            i += 1;
        }
        i = 0;
        while i < BLOCK_SIZE_GROUPS {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).interintra_cost[i as usize]).as_mut_ptr(),
                ((*fc).interintra_cdf[i as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            av1_cost_tokens_from_cdf(
                ((*mode_costs).interintra_mode_cost[i as usize]).as_mut_ptr(),
                ((*fc).interintra_mode_cdf[i as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            i += 1;
        }
        i = 0;
        while i < BLOCK_SIZES_ALL as i32 {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).wedge_interintra_cost[i as usize]).as_mut_ptr(),
                ((*fc).wedge_interintra_cdf[i as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            i += 1;
        }
        i = BLOCK_8X8 as i32;
        while i < BLOCK_SIZES_ALL as i32 {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).motion_mode_cost[i as usize]).as_mut_ptr(),
                ((*fc).motion_mode_cdf[i as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            i += 1;
        }
        i = BLOCK_8X8 as i32;
        while i < BLOCK_SIZES_ALL as i32 {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).motion_mode_cost1[i as usize]).as_mut_ptr(),
                ((*fc).obmc_cdf[i as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            i += 1;
        }
        i = 0;
        while i < COMP_INDEX_CONTEXTS {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).comp_idx_cost[i as usize]).as_mut_ptr(),
                ((*fc).compound_index_cdf[i as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            i += 1;
        }
        i = 0;
        while i < COMP_GROUP_IDX_CONTEXTS {
            av1_cost_tokens_from_cdf(
                ((*mode_costs).comp_group_idx_cost[i as usize]).as_mut_ptr(),
                ((*fc).comp_group_idx_cdf[i as usize]).as_mut_ptr(),
                0 as *const i32,
            );
            i += 1;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fill_lr_rates")]
pub unsafe extern "C-unwind" fn av1_fill_lr_rates(
    mode_costs: *mut ModeCosts,
    fc: *mut FRAME_CONTEXT,
) {
    av1_cost_tokens_from_cdf(
        ((*mode_costs).switchable_restore_cost).as_mut_ptr(),
        ((*fc).switchable_restore_cdf).as_mut_ptr(),
        0 as *const i32,
    );
    av1_cost_tokens_from_cdf(
        ((*mode_costs).wiener_restore_cost).as_mut_ptr(),
        ((*fc).wiener_restore_cdf).as_mut_ptr(),
        0 as *const i32,
    );
    av1_cost_tokens_from_cdf(
        ((*mode_costs).sgrproj_restore_cost).as_mut_ptr(),
        ((*fc).sgrproj_restore_cdf).as_mut_ptr(),
        0 as *const i32,
    );
}
static mut sad_per_bit_lut_8: [i32; 256] = [0; 256];
static mut sad_per_bit_lut_10: [i32; 256] = [0; 256];
static mut sad_per_bit_lut_12: [i32; 256] = [0; 256];
unsafe extern "C-unwind" fn init_me_luts_bd(
    bit16lut: *mut i32,
    range: i32,
    bit_depth: aom_bit_depth_t,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < range {
        let q: f64 = av1_convert_qindex_to_q(i, bit_depth) as f64;
        *bit16lut.offset(i as isize) = (0.0418f64 * q + 2.4107f64) as i32;
        i += 1;
    }
}
unsafe extern "C-unwind" fn init_me_luts() {
    init_me_luts_bd(
        core::ptr::addr_of_mut!(sad_per_bit_lut_8).cast::<i32>(),
        QINDEX_RANGE,
        AOM_BITS_8,
    );
    init_me_luts_bd(
        core::ptr::addr_of_mut!(sad_per_bit_lut_10).cast::<i32>(),
        QINDEX_RANGE,
        AOM_BITS_10,
    );
    init_me_luts_bd(
        core::ptr::addr_of_mut!(sad_per_bit_lut_12).cast::<i32>(),
        QINDEX_RANGE,
        AOM_BITS_12,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_init_me_luts")]
pub unsafe extern "C-unwind" fn av1_init_me_luts() {
    aom_once(Some(init_me_luts));
}
static rd_boost_factor: [i32; 16] = [64, 32, 32, 32, 24, 16, 12, 12, 8, 8, 4, 4, 2, 2, 1, 0];
static rd_layer_depth_factor: [i32; 7] = [160, 160, 160, 160, 192, 208, 224];
extern "C-unwind" fn def_inter_rd_multiplier(qindex: i32) -> f64 {
    return 3.2f64 + 0.0015f64 * qindex as f64;
}
extern "C-unwind" fn def_arf_rd_multiplier(qindex: i32) -> f64 {
    return 3.25f64 + 0.0015f64 * qindex as f64;
}
extern "C-unwind" fn def_kf_rd_multiplier(qindex: i32) -> f64 {
    return 3.3f64 + 0.0015f64 * qindex as f64;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_compute_rd_mult_based_on_qindex"
)]
pub unsafe extern "C-unwind" fn av1_compute_rd_mult_based_on_qindex(
    bit_depth: aom_bit_depth_t,
    update_type: FRAME_UPDATE_TYPE,
    qindex: i32,
    tuning: aom_tune_metric,
    mode: MODE,
) -> i32 {
    let q: i32 = av1_dc_quant_QTX(qindex, 0, bit_depth) as i32;
    let mut rdmult: i64 = (q * q) as i64;
    if update_type as i32 == KF_UPDATE as i32 {
        let def_rd_q_mult: f64 = def_kf_rd_multiplier(q);
        rdmult = (rdmult as f64 * def_rd_q_mult) as i64;
    } else if update_type as i32 == GF_UPDATE as i32 || update_type as i32 == ARF_UPDATE as i32 {
        let def_rd_q_mult_0: f64 = def_arf_rd_multiplier(q);
        rdmult = (rdmult as f64 * def_rd_q_mult_0) as i64;
    } else {
        let def_rd_q_mult_1: f64 = def_inter_rd_multiplier(q);
        rdmult = (rdmult as f64 * def_rd_q_mult_1) as i64;
    }
    if tuning as u32 == AOM_TUNE_IQ as i32 as u32
        || tuning as u32 == AOM_TUNE_SSIMULACRA2 as i32 as u32
    {
        let mut weight: i32 = 0;
        if mode as i32 == REALTIME as i32 {
            weight = 32;
        } else {
            weight = clamp((255 - qindex) * 3 / 4, 0, 72) + 128;
        }
        rdmult = (rdmult as f64 * weight as f64 / 128.0f64) as i64;
    }
    match bit_depth as u32 {
        8 => {}
        10 => {
            rdmult = rdmult + (1 << 4 >> 1) as i64 >> 4;
        }
        12 => {
            rdmult = rdmult + (1 << 8 >> 1) as i64 >> 8;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10 or AOM_BITS_12\"\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/rd.c\0" as *const u8 as *const core::ffi::c_char,
                    441 as u32,
                    (::core::mem::transmute::<[u8; 36], [core::ffi::c_char; 36]>(
                        *b"av1_compute_rd_mult_based_on_qindex\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return -1;
        }
    }
    return if rdmult > 0 as i64 {
        (if rdmult < 2147483647 as i64 {
            rdmult
        } else {
            2147483647 as i64
        }) as i32
    } else {
        1
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_compute_rd_mult")]
pub unsafe extern "C-unwind" fn av1_compute_rd_mult(
    qindex: i32,
    bit_depth: aom_bit_depth_t,
    update_type: FRAME_UPDATE_TYPE,
    layer_depth: i32,
    boost_index: i32,
    frame_type: FRAME_TYPE,
    use_fixed_qp_offsets: i32,
    is_stat_consumption_stage_0: i32,
    tuning: aom_tune_metric,
    mode: MODE,
) -> i32 {
    let mut rdmult: i64 =
        av1_compute_rd_mult_based_on_qindex(bit_depth, update_type, qindex, tuning, mode) as i64;
    if is_stat_consumption_stage_0 != 0
        && use_fixed_qp_offsets == 0
        && frame_type as i32 != KEY_FRAME as i32
    {
        rdmult = rdmult * rd_layer_depth_factor[layer_depth as usize] as i64 >> 7;
        rdmult += rdmult * rd_boost_factor[boost_index as usize] as i64 >> 7;
    }
    return if rdmult > 0 as i64 {
        (if rdmult < 2147483647 as i64 {
            rdmult
        } else {
            2147483647 as i64
        }) as i32
    } else {
        1
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_deltaq_offset")]
pub unsafe extern "C-unwind" fn av1_get_deltaq_offset(
    bit_depth: aom_bit_depth_t,
    mut qindex: i32,
    beta: f64,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(beta > 0.0f64) {
        crate::platform::ferrisma_assert_fail(
            b"beta > 0.0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rd.c\0" as *const u8 as *const core::ffi::c_char,
            467 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_get_deltaq_offset\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut q: i32 = av1_dc_quant_QTX(qindex, 0, bit_depth) as i32;
    let newq: i32 = rint(q as f64 / sqrt(beta)) as i32;
    let orig_qindex: i32 = qindex;
    if newq == q {
        return 0;
    }
    if newq < q {
        while qindex > 0 {
            qindex -= 1;
            q = av1_dc_quant_QTX(qindex, 0, bit_depth) as i32;
            if newq >= q {
                break;
            }
        }
    } else {
        while qindex < MAXQ {
            qindex += 1;
            q = av1_dc_quant_QTX(qindex, 0, bit_depth) as i32;
            if newq <= q {
                break;
            }
        }
    }
    return qindex - orig_qindex;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_adjust_q_from_delta_q_res"
)]
pub unsafe extern "C-unwind" fn av1_adjust_q_from_delta_q_res(
    delta_q_res: i32,
    prev_qindex: i32,
    mut curr_qindex: i32,
) -> i32 {
    curr_qindex = clamp(curr_qindex, delta_q_res, 256 - delta_q_res);
    let sign_deltaq_index: i32 = if curr_qindex - prev_qindex >= 0 {
        1
    } else {
        -1
    };
    let deltaq_deadzone: i32 = delta_q_res / 4;
    let qmask: i32 = !(delta_q_res - 1);
    let mut abs_deltaq_index: i32 = abs(curr_qindex - prev_qindex);
    abs_deltaq_index = abs_deltaq_index + deltaq_deadzone & qmask;
    let mut adjust_qindex: i32 = prev_qindex + sign_deltaq_index * abs_deltaq_index;
    adjust_qindex = if adjust_qindex > 0 + 1 {
        adjust_qindex
    } else {
        0 + 1
    };
    return adjust_qindex;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_adaptive_rdmult"
)]
pub unsafe extern "C-unwind" fn av1_get_adaptive_rdmult(cpi: *const AV1_COMP, beta: f64) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(beta > 0.0f64) {
        crate::platform::ferrisma_assert_fail(
            b"beta > 0.0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rd.c\0" as *const u8 as *const core::ffi::c_char,
            509 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"av1_get_adaptive_rdmult\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let cm: *const AV1_COMMON = &(*cpi).common;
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
    let qindex_rdmult: i32 = (*cm).quant_params.base_qindex;
    return (av1_compute_rd_mult(
        qindex_rdmult,
        (*(*cm).seq_params).bit_depth,
        (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize],
        layer_depth,
        boost_index,
        frame_type,
        (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
        is_stat_consumption_stage(cpi),
        (*cpi).oxcf.tune_cfg.tuning,
        (*cpi).oxcf.mode,
    ) as f64
        / beta) as i32;
}
unsafe extern "C-unwind" fn compute_rd_thresh_factor(
    qindex: i32,
    bit_depth: aom_bit_depth_t,
) -> i32 {
    let mut q: f64 = 0.;
    match bit_depth as u32 {
        8 => {
            q = av1_dc_quant_QTX(qindex, 0, AOM_BITS_8) as i32 as f64 / 4.0f64;
        }
        10 => {
            q = av1_dc_quant_QTX(qindex, 0, AOM_BITS_10) as i32 as f64 / 16.0f64;
        }
        12 => {
            q = av1_dc_quant_QTX(qindex, 0, AOM_BITS_12) as i32 as f64 / 64.0f64;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10 or AOM_BITS_12\"\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/rd.c\0" as *const u8 as *const core::ffi::c_char,
                    540 as u32,
                    (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                        *b"compute_rd_thresh_factor\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return -1;
        }
    }
    return if (pow(q, 1.25f64) * 5.12f64) as i32 > 8 {
        (pow(q, 1.25f64) * 5.12f64) as i32
    } else {
        8
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_set_sad_per_bit")]
pub unsafe extern "C-unwind" fn av1_set_sad_per_bit(
    cpi: *const AV1_COMP,
    sadperbit: *mut i32,
    qindex: i32,
) {
    match (*(*cpi).common.seq_params).bit_depth as u32 {
        8 => {
            *sadperbit = sad_per_bit_lut_8[qindex as usize];
        }
        10 => {
            *sadperbit = sad_per_bit_lut_10[qindex as usize];
        }
        12 => {
            *sadperbit = sad_per_bit_lut_12[qindex as usize];
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10 or AOM_BITS_12\"\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/rd.c\0" as *const u8 as *const core::ffi::c_char,
                    553 as u32,
                    (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                        *b"av1_set_sad_per_bit\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    };
}
unsafe extern "C-unwind" fn set_block_thresholds(
    cm: *const AV1_COMMON,
    rd: *mut RD_OPT,
    use_nonrd_pick_mode: i32,
) {
    let mut i: i32 = 0;
    let mut bsize: i32 = 0;
    let mut segment_id: i32 = 0;
    let mut mode_indices: [THR_MODES; 16] =
        [0 as THR_MODES, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let mut num_modes_count: i32 = if use_nonrd_pick_mode != 0 {
        0
    } else {
        MAX_MODES as i32
    };
    if use_nonrd_pick_mode != 0 {
        let mut r_idx: i32 = 0;
        while r_idx < RTC_REFS {
            let ref_0: MV_REFERENCE_FRAME = real_time_ref_combos[r_idx as usize][0];
            if ref_0 as i32 != INTRA_FRAME as i32 {
                i = 0;
                while i < RTC_INTER_MODES {
                    let fresh0 = num_modes_count;
                    num_modes_count = num_modes_count + 1;
                    mode_indices[fresh0 as usize] =
                        mode_idx[ref_0 as usize][mode_offset(inter_mode_list[i as usize]) as usize];
                    i += 1;
                }
            } else {
                i = 0;
                while i < RTC_INTRA_MODES {
                    let fresh1 = num_modes_count;
                    num_modes_count = num_modes_count + 1;
                    mode_indices[fresh1 as usize] =
                        mode_idx[ref_0 as usize][mode_offset(intra_mode_list[i as usize]) as usize];
                    i += 1;
                }
            }
            r_idx += 1;
        }
    }
    segment_id = 0;
    while segment_id < MAX_SEGMENTS {
        let qindex: i32 = clamp(
            av1_get_qindex(&(*cm).seg, segment_id, (*cm).quant_params.base_qindex)
                + (*cm).quant_params.y_dc_delta_q,
            0,
            MAXQ,
        ) as i32;
        let q: i32 = compute_rd_thresh_factor(qindex, (*(*cm).seq_params).bit_depth) as i32;
        bsize = 0;
        while bsize < BLOCK_SIZES_ALL as i32 {
            let t: i32 = q * rd_thresh_block_size_factor[bsize as usize] as i32;
            let thresh_max: i32 = i32::MAX / t;
            i = 0;
            while i < num_modes_count {
                let mode_index: i32 = if use_nonrd_pick_mode != 0 {
                    mode_indices[i as usize] as i32
                } else {
                    i
                };
                (*rd).threshes[segment_id as usize][bsize as usize][mode_index as usize] =
                    if (*rd).thresh_mult[mode_index as usize] < thresh_max {
                        (*rd).thresh_mult[mode_index as usize] * t / 4
                    } else {
                        i32::MAX
                    };
                i += 1;
            }
            bsize += 1;
        }
        segment_id += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fill_coeff_costs")]
pub unsafe extern "C-unwind" fn av1_fill_coeff_costs(
    coeff_costs: *mut CoeffCosts,
    fc: *mut FRAME_CONTEXT,
    num_planes: i32,
) {
    let nplanes: i32 = if num_planes < PLANE_TYPES as i32 {
        num_planes
    } else {
        PLANE_TYPES as i32 as i32
    };
    let mut eob_multi_size: i32 = 0;
    while eob_multi_size < 7 {
        let mut plane: i32 = 0;
        while plane < nplanes {
            let pcost: *mut LV_MAP_EOB_COST = &raw mut *(*((*coeff_costs).eob_costs)
                .as_mut_ptr()
                .offset(eob_multi_size as isize))
            .as_mut_ptr()
            .offset(plane as isize)
                as *mut LV_MAP_EOB_COST;
            let mut ctx: i32 = 0;
            while ctx < 2 {
                let mut pcdf: *mut aom_cdf_prob = 0 as *mut aom_cdf_prob;
                match eob_multi_size {
                    0 => {
                        pcdf = ((*fc).eob_flag_cdf16[plane as usize][ctx as usize]).as_mut_ptr();
                    }
                    1 => {
                        pcdf = ((*fc).eob_flag_cdf32[plane as usize][ctx as usize]).as_mut_ptr();
                    }
                    2 => {
                        pcdf = ((*fc).eob_flag_cdf64[plane as usize][ctx as usize]).as_mut_ptr();
                    }
                    3 => {
                        pcdf = ((*fc).eob_flag_cdf128[plane as usize][ctx as usize]).as_mut_ptr();
                    }
                    4 => {
                        pcdf = ((*fc).eob_flag_cdf256[plane as usize][ctx as usize]).as_mut_ptr();
                    }
                    5 => {
                        pcdf = ((*fc).eob_flag_cdf512[plane as usize][ctx as usize]).as_mut_ptr();
                    }
                    6 | _ => {
                        pcdf = ((*fc).eob_flag_cdf1024[plane as usize][ctx as usize]).as_mut_ptr();
                    }
                }
                av1_cost_tokens_from_cdf(
                    ((*pcost).eob_cost[ctx as usize]).as_mut_ptr(),
                    pcdf,
                    0 as *const i32,
                );
                ctx += 1;
            }
            plane += 1;
        }
        eob_multi_size += 1;
    }
    let mut tx_size: i32 = 0;
    while tx_size < TX_SIZES as i32 {
        let mut plane_0: i32 = 0;
        while plane_0 < nplanes {
            let pcost_0: *mut LV_MAP_COEFF_COST = &raw mut *(*((*coeff_costs).coeff_costs)
                .as_mut_ptr()
                .offset(tx_size as isize))
            .as_mut_ptr()
            .offset(plane_0 as isize)
                as *mut LV_MAP_COEFF_COST;
            let mut ctx_0: i32 = 0;
            while ctx_0 < TXB_SKIP_CONTEXTS {
                av1_cost_tokens_from_cdf(
                    ((*pcost_0).txb_skip_cost[ctx_0 as usize]).as_mut_ptr(),
                    ((*fc).txb_skip_cdf[tx_size as usize][ctx_0 as usize]).as_mut_ptr(),
                    0 as *const i32,
                );
                ctx_0 += 1;
            }
            let mut ctx_1: i32 = 0;
            while ctx_1 < SIG_COEF_CONTEXTS_EOB {
                av1_cost_tokens_from_cdf(
                    ((*pcost_0).base_eob_cost[ctx_1 as usize]).as_mut_ptr(),
                    ((*fc).coeff_base_eob_cdf[tx_size as usize][plane_0 as usize][ctx_1 as usize])
                        .as_mut_ptr(),
                    0 as *const i32,
                );
                ctx_1 += 1;
            }
            let mut ctx_2: i32 = 0;
            while ctx_2 < SIG_COEF_CONTEXTS {
                av1_cost_tokens_from_cdf(
                    ((*pcost_0).base_cost[ctx_2 as usize]).as_mut_ptr(),
                    ((*fc).coeff_base_cdf[tx_size as usize][plane_0 as usize][ctx_2 as usize])
                        .as_mut_ptr(),
                    0 as *const i32,
                );
                ctx_2 += 1;
            }
            let mut ctx_3: i32 = 0;
            while ctx_3 < SIG_COEF_CONTEXTS {
                (*pcost_0).base_cost[ctx_3 as usize][4] = 0;
                (*pcost_0).base_cost[ctx_3 as usize][5] = (*pcost_0).base_cost[ctx_3 as usize][1]
                    + 1 * (1 << AV1_PROB_COST_SHIFT)
                    - (*pcost_0).base_cost[ctx_3 as usize][0];
                (*pcost_0).base_cost[ctx_3 as usize][6] = (*pcost_0).base_cost[ctx_3 as usize][2]
                    - (*pcost_0).base_cost[ctx_3 as usize][1];
                (*pcost_0).base_cost[ctx_3 as usize][7] = (*pcost_0).base_cost[ctx_3 as usize][3]
                    - (*pcost_0).base_cost[ctx_3 as usize][2];
                ctx_3 += 1;
            }
            let mut ctx_4: i32 = 0;
            while ctx_4 < EOB_COEF_CONTEXTS {
                av1_cost_tokens_from_cdf(
                    ((*pcost_0).eob_extra_cost[ctx_4 as usize]).as_mut_ptr(),
                    ((*fc).eob_extra_cdf[tx_size as usize][plane_0 as usize][ctx_4 as usize])
                        .as_mut_ptr(),
                    0 as *const i32,
                );
                ctx_4 += 1;
            }
            let mut ctx_5: i32 = 0;
            while ctx_5 < DC_SIGN_CONTEXTS {
                av1_cost_tokens_from_cdf(
                    ((*pcost_0).dc_sign_cost[ctx_5 as usize]).as_mut_ptr(),
                    ((*fc).dc_sign_cdf[plane_0 as usize][ctx_5 as usize]).as_mut_ptr(),
                    0 as *const i32,
                );
                ctx_5 += 1;
            }
            let mut ctx_6: i32 = 0;
            while ctx_6 < LEVEL_CONTEXTS {
                let mut br_rate: [i32; 4] = [0; 4];
                let mut prev_cost: i32 = 0;
                let mut i: i32 = 0;
                let mut j: i32 = 0;
                av1_cost_tokens_from_cdf(
                    br_rate.as_mut_ptr(),
                    ((*fc).coeff_br_cdf[(if tx_size < TX_32X32 as i32 {
                        tx_size
                    } else {
                        TX_32X32 as i32
                    }) as usize][plane_0 as usize][ctx_6 as usize])
                        .as_mut_ptr(),
                    0 as *const i32,
                );
                i = 0;
                while i < COEFF_BASE_RANGE {
                    j = 0;
                    while j < BR_CDF_SIZE - 1 {
                        (*pcost_0).lps_cost[ctx_6 as usize][(i + j) as usize] =
                            prev_cost + br_rate[j as usize];
                        j += 1;
                    }
                    prev_cost += br_rate[j as usize];
                    i += BR_CDF_SIZE - 1;
                }
                (*pcost_0).lps_cost[ctx_6 as usize][i as usize] = prev_cost;
                ctx_6 += 1;
            }
            let mut ctx_7: i32 = 0;
            while ctx_7 < LEVEL_CONTEXTS {
                (*pcost_0).lps_cost[ctx_7 as usize][(0 + COEFF_BASE_RANGE + 1) as usize] =
                    (*pcost_0).lps_cost[ctx_7 as usize][0];
                let mut i_0: i32 = 1;
                while i_0 <= COEFF_BASE_RANGE {
                    (*pcost_0).lps_cost[ctx_7 as usize][(i_0 + COEFF_BASE_RANGE + 1) as usize] =
                        (*pcost_0).lps_cost[ctx_7 as usize][i_0 as usize]
                            - (*pcost_0).lps_cost[ctx_7 as usize][(i_0 - 1) as usize];
                    i_0 += 1;
                }
                ctx_7 += 1;
            }
            plane_0 += 1;
        }
        tx_size += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fill_mv_costs")]
pub unsafe extern "C-unwind" fn av1_fill_mv_costs(
    nmvc: *const nmv_context,
    integer_mv: i32,
    usehp: i32,
    mv_costs: *mut MvCosts,
) {
    if mv_costs.is_null() {
        return;
    }
    (*mv_costs).nmv_cost[0] = &raw mut *(*((*mv_costs).nmv_cost_alloc).as_mut_ptr().offset(0))
        .as_mut_ptr()
        .offset(MV_MAX as isize) as *mut i32;
    (*mv_costs).nmv_cost[1] = &raw mut *(*((*mv_costs).nmv_cost_alloc).as_mut_ptr().offset(1))
        .as_mut_ptr()
        .offset(MV_MAX as isize) as *mut i32;
    (*mv_costs).nmv_cost_hp[0] = &raw mut *(*((*mv_costs).nmv_cost_hp_alloc).as_mut_ptr().offset(0))
        .as_mut_ptr()
        .offset(MV_MAX as isize) as *mut i32;
    (*mv_costs).nmv_cost_hp[1] = &raw mut *(*((*mv_costs).nmv_cost_hp_alloc).as_mut_ptr().offset(1))
        .as_mut_ptr()
        .offset(MV_MAX as isize) as *mut i32;
    if integer_mv != 0 {
        (*mv_costs).mv_cost_stack =
            &raw mut (*mv_costs).nmv_cost as *mut [*mut i32; 2] as *mut *mut i32;
        av1_build_nmv_cost_table(
            ((*mv_costs).nmv_joint_cost).as_mut_ptr(),
            (*mv_costs).mv_cost_stack as *mut *mut i32,
            nmvc,
            MV_SUBPEL_NONE as i32 as MvSubpelPrecision,
        );
    } else {
        (*mv_costs).mv_cost_stack = if usehp != 0 {
            ((*mv_costs).nmv_cost_hp).as_mut_ptr()
        } else {
            ((*mv_costs).nmv_cost).as_mut_ptr()
        };
        av1_build_nmv_cost_table(
            ((*mv_costs).nmv_joint_cost).as_mut_ptr(),
            (*mv_costs).mv_cost_stack as *mut *mut i32,
            nmvc,
            usehp as MvSubpelPrecision,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_fill_dv_costs")]
pub unsafe extern "C-unwind" fn av1_fill_dv_costs(
    ndvc: *const nmv_context,
    dv_costs: *mut IntraBCMVCosts,
) {
    (*dv_costs).dv_costs[0] = &raw mut *(*((*dv_costs).dv_costs_alloc).as_mut_ptr().offset(0))
        .as_mut_ptr()
        .offset(MV_MAX as isize) as *mut i32;
    (*dv_costs).dv_costs[1] = &raw mut *(*((*dv_costs).dv_costs_alloc).as_mut_ptr().offset(1))
        .as_mut_ptr()
        .offset(MV_MAX as isize) as *mut i32;
    av1_build_nmv_cost_table(
        ((*dv_costs).joint_mv).as_mut_ptr(),
        ((*dv_costs).dv_costs).as_mut_ptr(),
        ndvc,
        MV_SUBPEL_NONE as i32 as MvSubpelPrecision,
    );
}
#[inline]
unsafe extern "C-unwind" fn populate_unified_cost_update_freq(
    cost_upd_freq: CostUpdateFreq,
    sf: *mut SPEED_FEATURES,
) {
    let inter_sf: *mut INTER_MODE_SPEED_FEATURES = &raw mut (*sf).inter_sf;
    static map_cost_upd_to_internal_cost_upd: [INTERNAL_COST_UPDATE_TYPE; 4] = [
        INTERNAL_COST_UPD_SB,
        INTERNAL_COST_UPD_SBROW,
        INTERNAL_COST_UPD_TILE,
        INTERNAL_COST_UPD_OFF,
    ];
    (*inter_sf).mv_cost_upd_level = (if ((*inter_sf).mv_cost_upd_level as u32)
        < map_cost_upd_to_internal_cost_upd[cost_upd_freq.mv as usize] as u32
    {
        (*inter_sf).mv_cost_upd_level as u32
    } else {
        map_cost_upd_to_internal_cost_upd[cost_upd_freq.mv as usize] as u32
    }) as INTERNAL_COST_UPDATE_TYPE;
    (*inter_sf).coeff_cost_upd_level = (if ((*inter_sf).coeff_cost_upd_level as u32)
        < map_cost_upd_to_internal_cost_upd[cost_upd_freq.coeff as usize] as u32
    {
        (*inter_sf).coeff_cost_upd_level as u32
    } else {
        map_cost_upd_to_internal_cost_upd[cost_upd_freq.coeff as usize] as u32
    }) as INTERNAL_COST_UPDATE_TYPE;
    (*inter_sf).mode_cost_upd_level = (if ((*inter_sf).mode_cost_upd_level as u32)
        < map_cost_upd_to_internal_cost_upd[cost_upd_freq.mode as usize] as u32
    {
        (*inter_sf).mode_cost_upd_level as u32
    } else {
        map_cost_upd_to_internal_cost_upd[cost_upd_freq.mode as usize] as u32
    }) as INTERNAL_COST_UPDATE_TYPE;
    (*sf).intra_sf.dv_cost_upd_level = (if ((*sf).intra_sf.dv_cost_upd_level as u32)
        < map_cost_upd_to_internal_cost_upd[cost_upd_freq.dv as usize] as u32
    {
        (*sf).intra_sf.dv_cost_upd_level as u32
    } else {
        map_cost_upd_to_internal_cost_upd[cost_upd_freq.dv as usize] as u32
    }) as INTERNAL_COST_UPDATE_TYPE;
}
#[inline]
unsafe extern "C-unwind" fn is_frame_level_cost_upd_freq_set(
    cm: *const AV1_COMMON,
    cost_upd_level: INTERNAL_COST_UPDATE_TYPE,
    use_nonrd_pick_mode: i32,
    frames_since_key: i32,
) -> i32 {
    let fill_costs: i32 = (frame_is_intra_only(cm) != 0
        || (if use_nonrd_pick_mode != 0 {
            (frames_since_key < 2) as i32
        } else {
            ((*cm).current_frame.frame_number & 0x7 as u32 == 1 as u32) as i32
        }) != 0) as i32;
    return (use_nonrd_pick_mode == 0
        && cost_upd_level as u32 != INTERNAL_COST_UPD_OFF as i32 as u32
        || cost_upd_level as u32 == INTERNAL_COST_UPD_TILE as i32 as u32
        || fill_costs != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn should_force_mode_cost_update(cpi: *const AV1_COMP) -> i32 {
    let rt_sf: *const REAL_TIME_SPEED_FEATURES = &(*cpi).sf.rt_sf;
    if !(*rt_sf).frame_level_mode_cost_update {
        return 0;
    }
    if (*cpi).oxcf.algo_cfg.cdf_update_mode as i32 == 2 {
        return ((*cpi).frames_since_last_update == 1) as i32;
    } else if (*cpi).oxcf.algo_cfg.cdf_update_mode as i32 == 1 {
        if (*cpi).svc.number_spatial_layers == 1 && (*cpi).svc.number_temporal_layers == 1 {
            let cm: *const AV1_COMMON = &(*cpi).common;
            let rc: *const RATE_CONTROL = &(*cpi).rc;
            return (frame_is_intra_only(cm) != 0
                || is_frame_resize_pending(cpi) != 0
                || (*rc).high_source_sad != 0
                || (*rc).frames_since_key < 10
                || (*(*cpi).cyclic_refresh).counter_encode_maxq_scene_change < 10
                || ((*cm).current_frame.frame_number).wrapping_rem(8 as u32) == 0 as u32)
                as i32;
        } else if (*cpi).svc.number_temporal_layers > 1 {
            return ((*cpi).svc.temporal_layer_id != (*cpi).svc.number_temporal_layers - 1) as i32;
        }
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_initialize_rd_consts"
)]
pub unsafe extern "C-unwind" fn av1_initialize_rd_consts(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let x: *mut MACROBLOCK = &raw mut (*cpi).td.mb;
    let sf: *mut SPEED_FEATURES = &raw mut (*cpi).sf;
    let rd: *mut RD_OPT = &raw mut (*cpi).rd;
    let use_nonrd_pick_mode: i32 = (*cpi).sf.rt_sf.use_nonrd_pick_mode;
    let frames_since_key: i32 = (*cpi).rc.frames_since_key;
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
    let qindex_rdmult: i32 = (*cm).quant_params.base_qindex + (*cm).quant_params.y_dc_delta_q;
    (*rd).RDMULT = av1_compute_rd_mult(
        qindex_rdmult,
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
    av1_set_error_per_bit(&raw mut (*x).errorperbit, (*rd).RDMULT);
    set_block_thresholds(cm, rd, (*cpi).sf.rt_sf.use_nonrd_pick_mode);
    populate_unified_cost_update_freq((*cpi).oxcf.cost_upd_freq, sf);
    let inter_sf: *const INTER_MODE_SPEED_FEATURES = &raw mut (*cpi).sf.inter_sf;
    if is_frame_level_cost_upd_freq_set(
        cm,
        (*inter_sf).mv_cost_upd_level,
        use_nonrd_pick_mode,
        frames_since_key,
    ) != 0
    {
        av1_fill_mv_costs(
            &raw mut (*(*cm).fc).nmvc,
            (*cm).features.cur_frame_force_integer_mv as i32,
            (*cm).features.allow_high_precision_mv as i32,
            (*x).mv_costs,
        );
    }
    if is_frame_level_cost_upd_freq_set(
        cm,
        (*inter_sf).coeff_cost_upd_level,
        use_nonrd_pick_mode,
        frames_since_key,
    ) != 0
    {
        av1_fill_coeff_costs(&raw mut (*x).coeff_costs, (*cm).fc, av1_num_planes(cm));
    }
    if should_force_mode_cost_update(cpi) != 0
        || is_frame_level_cost_upd_freq_set(
            cm,
            (*inter_sf).mode_cost_upd_level,
            use_nonrd_pick_mode,
            frames_since_key,
        ) != 0
    {
        av1_fill_mode_rates(cm, &raw mut (*x).mode_costs, (*cm).fc);
    }
    if av1_need_dv_costs(cpi) {
        if ((*cpi).td.dv_costs_alloc).is_null() {
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/rd.c\0" as *const u8 as *const core::ffi::c_char,
                    848 as u32,
                    (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                        *b"av1_initialize_rd_consts\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*cpi).td.dv_costs_alloc = aom_malloc(::core::mem::size_of::<IntraBCMVCosts>() as usize)
                as *mut IntraBCMVCosts;
            if ((*cpi).td.dv_costs_alloc).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cpi->td.dv_costs_alloc at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/rd.c\0" as *const u8 as *const core::ffi::c_char,
                        848,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cpi->td.dv_costs_alloc\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            (*cpi).td.mb.dv_costs = (*cpi).td.dv_costs_alloc;
        }
        av1_fill_dv_costs(&raw mut (*(*cm).fc).ndvc, (*x).dv_costs);
    }
}
unsafe extern "C-unwind" fn model_rd_norm(xsq_q10: i32, r_q10: *mut i32, d_q10: *mut i32) {
    static rate_tab_q10: [i32; 104] = [
        65536, 6086, 5574, 5275, 5063, 4899, 4764, 4651, 4553, 4389, 4255, 4142, 4044, 3958, 3881,
        3811, 3748, 3635, 3538, 3453, 3376, 3307, 3244, 3186, 3133, 3037, 2952, 2877, 2809, 2747,
        2690, 2638, 2589, 2501, 2423, 2353, 2290, 2232, 2179, 2130, 2084, 2001, 1928, 1862, 1802,
        1748, 1698, 1651, 1608, 1530, 1460, 1398, 1342, 1290, 1243, 1199, 1159, 1086, 1021, 963,
        911, 864, 821, 781, 745, 680, 623, 574, 530, 490, 455, 424, 395, 345, 304, 269, 239, 213,
        190, 171, 154, 126, 104, 87, 73, 61, 52, 44, 38, 28, 21, 16, 12, 10, 8, 6, 5, 3, 2, 1, 1,
        1, 0, 0,
    ];
    static dist_tab_q10: [i32; 104] = [
        0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 4, 5, 5, 6, 7, 7, 8, 9, 11, 12, 13, 15, 16, 17, 18, 21, 24,
        26, 29, 31, 34, 36, 39, 44, 49, 54, 59, 64, 69, 73, 78, 88, 97, 106, 115, 124, 133, 142,
        151, 167, 184, 200, 215, 231, 245, 260, 274, 301, 327, 351, 375, 397, 418, 439, 458, 495,
        528, 559, 587, 613, 637, 659, 680, 717, 749, 777, 801, 823, 842, 859, 874, 899, 919, 936,
        949, 960, 969, 977, 983, 994, 1001, 1006, 1010, 1013, 1015, 1017, 1018, 1020, 1022, 1022,
        1023, 1023, 1023, 1024,
    ];
    static xsq_iq_q10: [i32; 104] = [
        0, 4, 8, 12, 16, 20, 24, 28, 32, 40, 48, 56, 64, 72, 80, 88, 96, 112, 128, 144, 160, 176,
        192, 208, 224, 256, 288, 320, 352, 384, 416, 448, 480, 544, 608, 672, 736, 800, 864, 928,
        992, 1120, 1248, 1376, 1504, 1632, 1760, 1888, 2016, 2272, 2528, 2784, 3040, 3296, 3552,
        3808, 4064, 4576, 5088, 5600, 6112, 6624, 7136, 7648, 8160, 9184, 10208, 11232, 12256,
        13280, 14304, 15328, 16352, 18400, 20448, 22496, 24544, 26592, 28640, 30688, 32736, 36832,
        40928, 45024, 49120, 53216, 57312, 61408, 65504, 73696, 81888, 90080, 98272, 106464,
        114656, 122848, 131040, 147424, 163808, 180192, 196576, 212960, 229344, 245728,
    ];
    let tmp: i32 = (xsq_q10 >> 2) + 8;
    let k: i32 = get_msb(tmp as u32) as i32 - 3;
    let xq: i32 = (k << 3) + (tmp >> k & 0x7);
    let one_q10: i32 = 1 << 10;
    let a_q10: i32 = xsq_q10 - xsq_iq_q10[xq as usize] << 10 >> 2 + k;
    let b_q10: i32 = one_q10 - a_q10;
    *r_q10 = rate_tab_q10[xq as usize] * b_q10 + rate_tab_q10[(xq + 1) as usize] * a_q10 >> 10;
    *d_q10 = dist_tab_q10[xq as usize] * b_q10 + dist_tab_q10[(xq + 1) as usize] * a_q10 >> 10;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_model_rd_from_var_lapndz"
)]
pub unsafe extern "C-unwind" fn av1_model_rd_from_var_lapndz(
    var: i64,
    n_log2: u32,
    qstep: u32,
    rate: *mut i32,
    dist: *mut i64,
) {
    if var == 0 as i64 {
        *rate = 0;
        *dist = 0 as i64;
    } else {
        let mut d_q10: i32 = 0;
        let mut r_q10: i32 = 0;
        static MAX_XSQ_Q10: u32 = 245727 as u32;
        let xsq_q10_64: u64 = ((qstep as u64).wrapping_mul(qstep as u64)
            << n_log2.wrapping_add(10 as u32))
        .wrapping_add((var >> 1) as u64)
        .wrapping_div(var as u64);
        let xsq_q10: i32 = (if xsq_q10_64 < MAX_XSQ_Q10 as u64 {
            xsq_q10_64
        } else {
            MAX_XSQ_Q10 as u64
        }) as i32;
        model_rd_norm(xsq_q10, &raw mut r_q10, &raw mut d_q10);
        *rate = (r_q10 << n_log2) + (1 << 10 - 9 >> 1) >> 10 - 9;
        *dist = var * d_q10 as i64 + 512 as i64 >> 10;
    };
}
unsafe extern "C-unwind" fn interp_cubic(p: *const f64, x: f64) -> f64 {
    return *p.offset(1)
        + 0.5f64
            * x
            * (*p.offset(2) - *p.offset(0)
                + x * (2.0f64 * *p.offset(0) - 5.0f64 * *p.offset(1) + 4.0f64 * *p.offset(2)
                    - *p.offset(3)
                    + x * (3.0f64 * (*p.offset(1) - *p.offset(2)) + *p.offset(3) - *p.offset(0))));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_interp_cubic_rate_dist_c"
)]
pub unsafe extern "C-unwind" fn av1_interp_cubic_rate_dist_c(
    p1: *const f64,
    p2: *const f64,
    x: f64,
    rate_dist_f: *mut f64,
) {
    *rate_dist_f.offset(0) = interp_cubic(p1, x);
    *rate_dist_f.offset(1) = interp_cubic(p2, x);
}
static bsize_curvfit_model_cat_lookup: [u8; 22] = [
    0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 1, 1, 2, 2, 3, 3,
];
extern "C-unwind" fn sse_norm_curvfit_model_cat_lookup(sse_norm: f64) -> i32 {
    return (sse_norm > 16.0f64) as i32;
}
static interp_rgrid_curv: [[f64; 65]; 4] = [
    [
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        118.257702f64,
        120.210658f64,
        121.434853f64,
        122.100487f64,
        122.377758f64,
        122.436865f64,
        72.290102f64,
        96.974289f64,
        101.652727f64,
        126.830141f64,
        140.417377f64,
        157.644879f64,
        184.315291f64,
        215.823873f64,
        262.300169f64,
        335.919859f64,
        420.624173f64,
        519.185032f64,
        619.854243f64,
        726.053595f64,
        827.663369f64,
        933.127475f64,
        1037.988755f64,
        1138.839609f64,
        1233.342933f64,
        1333.508064f64,
        1428.760126f64,
        1533.396364f64,
        1616.952052f64,
        1744.539319f64,
        1803.413586f64,
        1951.466618f64,
        1994.227838f64,
        2086.031680f64,
        2148.635443f64,
        2239.068450f64,
        2222.590637f64,
        2338.859809f64,
        2402.929011f64,
        2418.727875f64,
        2435.342670f64,
        2471.159469f64,
        2523.187446f64,
        2591.183827f64,
        2674.905840f64,
        2774.110714f64,
        2888.555675f64,
        3017.997952f64,
        3162.194773f64,
        3320.903365f64,
        3493.880956f64,
        3680.884773f64,
        3881.672045f64,
        4096.000000f64,
    ],
    [
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        13.087244f64,
        15.919735f64,
        25.930313f64,
        24.412411f64,
        28.567417f64,
        29.924194f64,
        30.857010f64,
        32.742979f64,
        36.382570f64,
        39.210386f64,
        42.265690f64,
        47.378572f64,
        57.014850f64,
        82.740067f64,
        137.346562f64,
        219.968084f64,
        316.781856f64,
        415.643773f64,
        516.706538f64,
        614.914364f64,
        714.303763f64,
        815.512135f64,
        911.210485f64,
        1008.501528f64,
        1109.787854f64,
        1213.772279f64,
        1322.922561f64,
        1414.752579f64,
        1510.505641f64,
        1615.741888f64,
        1697.989032f64,
        1780.123933f64,
        1847.453790f64,
        1913.742309f64,
        1960.828122f64,
        2047.500168f64,
        2085.454095f64,
        2129.230668f64,
        2158.171824f64,
        2182.231724f64,
        2217.684864f64,
        2269.589211f64,
        2337.264824f64,
        2420.618694f64,
        2519.557814f64,
        2633.989178f64,
        2763.819779f64,
        2908.956609f64,
        3069.306660f64,
        3244.776927f64,
        3435.274401f64,
        3640.706076f64,
        3860.978945f64,
        4096.000000f64,
    ],
    [
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        4.656893f64,
        5.123633f64,
        5.594132f64,
        6.162376f64,
        6.918433f64,
        7.768444f64,
        8.739415f64,
        10.105862f64,
        11.477328f64,
        13.236604f64,
        15.421030f64,
        19.093623f64,
        25.801871f64,
        46.724612f64,
        98.841054f64,
        181.113466f64,
        272.586364f64,
        359.499769f64,
        445.546343f64,
        525.944439f64,
        605.188743f64,
        681.793483f64,
        756.668359f64,
        838.486885f64,
        926.950356f64,
        1015.482542f64,
        1113.353926f64,
        1204.897193f64,
        1288.871992f64,
        1373.464145f64,
        1455.746628f64,
        1527.796460f64,
        1588.475066f64,
        1658.144771f64,
        1710.302500f64,
        1807.563351f64,
        1863.197608f64,
        1927.281616f64,
        1964.450872f64,
        2022.719898f64,
        2100.041145f64,
        2185.205712f64,
        2280.993936f64,
        2387.616216f64,
        2505.282950f64,
        2634.204540f64,
        2774.591385f64,
        2926.653884f64,
        3090.602436f64,
        3266.647443f64,
        3454.999303f64,
        3655.868416f64,
        3869.465182f64,
        4096.000000f64,
    ],
    [
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.000000f64,
        0.337370f64,
        0.391916f64,
        0.468839f64,
        0.566334f64,
        0.762564f64,
        1.069225f64,
        1.384361f64,
        1.787581f64,
        2.293948f64,
        3.251909f64,
        4.412991f64,
        8.050068f64,
        11.606073f64,
        27.668092f64,
        65.227758f64,
        128.463938f64,
        202.097653f64,
        262.715851f64,
        312.464873f64,
        355.601398f64,
        400.609054f64,
        447.201352f64,
        495.761568f64,
        552.871938f64,
        619.067625f64,
        691.984883f64,
        773.753288f64,
        860.628503f64,
        946.262808f64,
        1019.805896f64,
        1106.061360f64,
        1178.422145f64,
        1244.852258f64,
        1302.173987f64,
        1399.650266f64,
        1548.092912f64,
        1545.928652f64,
        1670.817500f64,
        1694.523823f64,
        1779.195362f64,
        1882.155494f64,
        1990.662097f64,
        2108.325181f64,
        2235.456119f64,
        2372.366287f64,
        2519.367059f64,
        2676.769812f64,
        2844.885918f64,
        3024.026754f64,
        3214.503695f64,
        3416.628115f64,
        3630.711389f64,
        3857.064892f64,
        4096.000000f64,
    ],
];
static interp_dgrid_curv: [[f64; 65]; 3] = [
    [
        16.000000f64,
        15.962891f64,
        15.925174f64,
        15.886888f64,
        15.848074f64,
        15.808770f64,
        15.769015f64,
        15.728850f64,
        15.688313f64,
        15.647445f64,
        15.606284f64,
        15.564870f64,
        15.525918f64,
        15.483820f64,
        15.373330f64,
        15.126844f64,
        14.637442f64,
        14.184387f64,
        13.560070f64,
        12.880717f64,
        12.165995f64,
        11.378144f64,
        10.438769f64,
        9.130790f64,
        7.487633f64,
        5.688649f64,
        4.267515f64,
        3.196300f64,
        2.434201f64,
        1.834064f64,
        1.369920f64,
        1.035921f64,
        0.775279f64,
        0.574895f64,
        0.427232f64,
        0.314123f64,
        0.233236f64,
        0.171440f64,
        0.128188f64,
        0.092762f64,
        0.067569f64,
        0.049324f64,
        0.036330f64,
        0.027008f64,
        0.019853f64,
        0.015539f64,
        0.011093f64,
        0.008733f64,
        0.007624f64,
        0.008105f64,
        0.005427f64,
        0.004065f64,
        0.003427f64,
        0.002848f64,
        0.002328f64,
        0.001865f64,
        0.001457f64,
        0.001103f64,
        0.000801f64,
        0.000550f64,
        0.000348f64,
        0.000193f64,
        0.000085f64,
        0.000021f64,
        0.000000f64,
    ],
    [
        16.000000f64,
        15.996116f64,
        15.984769f64,
        15.966413f64,
        15.941505f64,
        15.910501f64,
        15.873856f64,
        15.832026f64,
        15.785466f64,
        15.734633f64,
        15.679981f64,
        15.621967f64,
        15.560961f64,
        15.460157f64,
        15.288367f64,
        15.052462f64,
        14.466922f64,
        13.921212f64,
        13.073692f64,
        12.222005f64,
        11.237799f64,
        9.985848f64,
        8.898823f64,
        7.423519f64,
        5.995325f64,
        4.773152f64,
        3.744032f64,
        2.938217f64,
        2.294526f64,
        1.762412f64,
        1.327145f64,
        1.020728f64,
        0.765535f64,
        0.570548f64,
        0.425833f64,
        0.313825f64,
        0.232959f64,
        0.171324f64,
        0.128174f64,
        0.092750f64,
        0.067558f64,
        0.049319f64,
        0.036330f64,
        0.027008f64,
        0.019853f64,
        0.015539f64,
        0.011093f64,
        0.008733f64,
        0.007624f64,
        0.008105f64,
        0.005427f64,
        0.004065f64,
        0.003427f64,
        0.002848f64,
        0.002328f64,
        0.001865f64,
        0.001457f64,
        0.001103f64,
        0.000801f64,
        0.000550f64,
        0.000348f64,
        0.000193f64,
        0.000085f64,
        0.000021f64,
        -0.000000f64,
    ],
    [0.; 65],
];
#[cfg(target_arch = "aarch64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_model_rd_curvfit")]
pub unsafe extern "C-unwind" fn av1_model_rd_curvfit(
    bsize: BLOCK_SIZE,
    sse_norm: f64,
    mut xqr: f64,
    rate_dist_f: *mut f64,
) {
    let x_start: f64 = -15.5f64;
    let x_end: f64 = 16.5f64;
    let x_step: f64 = 0.5f64;
    let epsilon: f64 = 1e-6f64;
    let rcat: i32 = bsize_curvfit_model_cat_lookup[bsize as usize] as i32;
    let dcat: i32 = sse_norm_curvfit_model_cat_lookup(sse_norm) as i32;
    xqr = if xqr > x_start + x_step + epsilon {
        xqr
    } else {
        x_start + x_step + epsilon
    };
    xqr = if xqr < x_end - x_step - epsilon {
        xqr
    } else {
        x_end - x_step - epsilon
    };
    let x: f64 = (xqr - x_start) / x_step;
    let xi: i32 = floor(x) as i32;
    let xo: f64 = x - xi as f64;
    if cfg!(debug_assertions) as i32 != 0 && !(xi > 0) {
        crate::platform::ferrisma_assert_fail(
            b"xi > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rd.c\0" as *const u8 as *const core::ffi::c_char,
            1086 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_model_rd_curvfit\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let prate: *const f64 = &*(*core::ptr::addr_of!(interp_rgrid_curv)
        .cast::<[f64; 65]>()
        .offset(rcat as isize))
    .as_ptr()
    .offset((xi - 1) as isize) as *const f64;
    let pdist: *const f64 = &*(*core::ptr::addr_of!(interp_dgrid_curv)
        .cast::<[f64; 65]>()
        .offset(dcat as isize))
    .as_ptr()
    .offset((xi - 1) as isize) as *const f64;
    av1_interp_cubic_rate_dist_c(prate, pdist, xo, rate_dist_f);
}
#[cfg(target_arch = "x86_64")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_model_rd_curvfit")]
pub unsafe extern "C-unwind" fn av1_model_rd_curvfit(
    bsize: BLOCK_SIZE,
    sse_norm: f64,
    mut xqr: f64,
    rate_dist_f: *mut f64,
) {
    let x_start: f64 = -15.5f64;
    let x_end: f64 = 16.5f64;
    let x_step: f64 = 0.5f64;
    let epsilon: f64 = 1e-6f64;
    let rcat: i32 = bsize_curvfit_model_cat_lookup[bsize as usize] as i32;
    let dcat: i32 = sse_norm_curvfit_model_cat_lookup(sse_norm) as i32;
    xqr = if xqr > x_start + x_step + epsilon {
        xqr
    } else {
        x_start + x_step + epsilon
    };
    xqr = if xqr < x_end - x_step - epsilon {
        xqr
    } else {
        x_end - x_step - epsilon
    };
    let x: f64 = (xqr - x_start) / x_step;
    let xi: i32 = floor(x) as i32;
    let xo: f64 = x - xi as f64;
    if cfg!(debug_assertions) as i32 != 0 && !(xi > 0) {
        crate::platform::ferrisma_assert_fail(
            b"xi > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rd.c\0" as *const u8 as *const core::ffi::c_char,
            1086 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_model_rd_curvfit\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let prate: *const f64 = &*(*core::ptr::addr_of!(interp_rgrid_curv)
        .cast::<[f64; 65]>()
        .offset(rcat as isize))
    .as_ptr()
    .offset((xi - 1) as isize) as *const f64;
    let pdist: *const f64 = &*(*core::ptr::addr_of!(interp_dgrid_curv)
        .cast::<[f64; 65]>()
        .offset(dcat as isize))
    .as_ptr()
    .offset((xi - 1) as isize) as *const f64;
    av1_interp_cubic_rate_dist.expect("non-null function pointer")(prate, pdist, xo, rate_dist_f);
}
unsafe extern "C-unwind" fn get_entropy_contexts_plane(
    plane_bsize: BLOCK_SIZE,
    pd: *const macroblockd_plane,
    t_above: *mut ENTROPY_CONTEXT,
    t_left: *mut ENTROPY_CONTEXT,
) {
    let num_4x4_w: i32 = mi_size_wide[plane_bsize as usize] as i32;
    let num_4x4_h: i32 = mi_size_high[plane_bsize as usize] as i32;
    let above: *const ENTROPY_CONTEXT = (*pd).above_entropy_context;
    let left: *const ENTROPY_CONTEXT = (*pd).left_entropy_context;
    memcpy(
        t_above as *mut core::ffi::c_void,
        above as *const core::ffi::c_void,
        (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize).wrapping_mul(num_4x4_w as usize),
    );
    memcpy(
        t_left as *mut core::ffi::c_void,
        left as *const core::ffi::c_void,
        (::core::mem::size_of::<ENTROPY_CONTEXT>() as usize).wrapping_mul(num_4x4_h as usize),
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_entropy_contexts"
)]
pub unsafe extern "C-unwind" fn av1_get_entropy_contexts(
    plane_bsize: BLOCK_SIZE,
    pd: *const macroblockd_plane,
    t_above: *mut ENTROPY_CONTEXT,
    t_left: *mut ENTROPY_CONTEXT,
) {
    if cfg!(debug_assertions) as i32 != 0 && !((plane_bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"plane_bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rd.c\0" as *const u8 as *const core::ffi::c_char,
            1110 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_entropy_contexts\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    get_entropy_contexts_plane(plane_bsize, pd, t_above, t_left);
}
#[inline]
unsafe extern "C-unwind" fn enc_clamp_mv(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    mv: *mut MV,
) {
    let bw: i32 = ((*xd).width as i32) << MI_SIZE_LOG2;
    let bh: i32 = ((*xd).height as i32) << MI_SIZE_LOG2;
    let px_to_left_edge: i32 = (*xd).mi_col << MI_SIZE_LOG2;
    let px_to_right_edge: i32 = (*cm).mi_params.mi_cols - (*xd).mi_col << MI_SIZE_LOG2;
    let px_to_top_edge: i32 = (*xd).mi_row << MI_SIZE_LOG2;
    let px_to_bottom_edge: i32 = (*cm).mi_params.mi_rows - (*xd).mi_row << MI_SIZE_LOG2;
    let mv_limits: SubpelMvLimits = {
        let init = SubpelMvLimits {
            col_min: -((px_to_left_edge + bw + 4) * 8),
            col_max: (px_to_right_edge + 4) * 8,
            row_min: -((px_to_top_edge + bh + 4) * 8),
            row_max: (px_to_bottom_edge + 4) * 8,
        };
        init
    };
    clamp_mv(mv, &mv_limits);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_mv_pred")]
pub unsafe extern "C-unwind" fn av1_mv_pred(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    ref_y_buffer: *mut u8,
    ref_y_stride: i32,
    ref_frame: i32,
    block_size: BLOCK_SIZE,
) {
    let ref_frames: [MV_REFERENCE_FRAME; 2] = [
        ref_frame as MV_REFERENCE_FRAME,
        NONE_FRAME as i32 as MV_REFERENCE_FRAME,
    ];
    let ref_mv: int_mv =
        av1_get_ref_mv_from_stack(0, ref_frames.as_ptr(), 0, &raw mut (*x).mbmi_ext) as int_mv;
    let ref_mv1: int_mv =
        av1_get_ref_mv_from_stack(0, ref_frames.as_ptr(), 1, &raw mut (*x).mbmi_ext) as int_mv;
    let mut pred_mv: [MV; 3] = [mv { row: 0, col: 0 }; 3];
    let mut num_mv_refs: i32 = 0;
    let fresh2 = num_mv_refs;
    num_mv_refs = num_mv_refs + 1;
    pred_mv[fresh2 as usize] = ref_mv.as_mv;
    if ref_mv.as_int != ref_mv1.as_int {
        let fresh3 = num_mv_refs;
        num_mv_refs = num_mv_refs + 1;
        pred_mv[fresh3 as usize] = ref_mv1.as_mv;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(num_mv_refs
            <= (::core::mem::size_of::<[MV; 3]>() as usize)
                .wrapping_div(::core::mem::size_of::<MV>() as usize) as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"num_mv_refs <= (int)(sizeof(pred_mv) / sizeof(pred_mv[0]))\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rd.c\0" as *const u8 as *const core::ffi::c_char,
            1168 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"av1_mv_pred\0"))
                .as_ptr(),
        );
    } else {
    };
    let src_y_ptr: *const u8 = (*x).plane[0].src.buf;
    let mut zero_seen: i32 = 0;
    let mut best_sad: i32 = i32::MAX;
    let mut max_mv: i32 = 0;
    let mut i: i32 = 0;
    while i < num_mv_refs {
        let this_mv: *mut MV = &raw mut *pred_mv.as_mut_ptr().offset(i as isize) as *mut MV;
        enc_clamp_mv(&(*cpi).common, &raw mut (*x).e_mbd, this_mv);
        let fp_row: i32 = (*this_mv).row as i32 + 3 + ((*this_mv).row as i32 >= 0) as i32 >> 3;
        let fp_col: i32 = (*this_mv).col as i32 + 3 + ((*this_mv).col as i32 >= 0) as i32 >> 3;
        max_mv = if max_mv
            > (if abs((*this_mv).row as i32) > abs((*this_mv).col as i32) {
                abs((*this_mv).row as i32)
            } else {
                abs((*this_mv).col as i32)
            }) >> 3
        {
            max_mv
        } else {
            (if abs((*this_mv).row as i32) > abs((*this_mv).col as i32) {
                abs((*this_mv).row as i32)
            } else {
                abs((*this_mv).col as i32)
            }) >> 3
        };
        if !(fp_row == 0 && fp_col == 0 && zero_seen != 0) {
            zero_seen |= (fp_row == 0 && fp_col == 0) as i32;
            let ref_y_ptr: *const u8 =
                &raw mut *ref_y_buffer.offset((ref_y_stride * fp_row + fp_col) as isize) as *mut u8;
            let this_sad: i32 = ((*(*cpi).ppi).fn_ptr[block_size as usize].sdf)
                .expect("non-null function pointer")(
                src_y_ptr,
                (*x).plane[0].src.stride,
                ref_y_ptr,
                ref_y_stride,
            ) as i32;
            if this_sad < best_sad {
                best_sad = this_sad;
            }
            if i == 0 {
                (*x).pred_mv0_sad[ref_frame as usize] = this_sad;
            } else if i == 1 {
                (*x).pred_mv1_sad[ref_frame as usize] = this_sad;
            }
        }
        i += 1;
    }
    (*x).max_mv_context[ref_frame as usize] = max_mv as u32;
    (*x).pred_mv_sad[ref_frame as usize] = best_sad;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_setup_pred_block")]
pub unsafe extern "C-unwind" fn av1_setup_pred_block(
    xd: *const MACROBLOCKD,
    dst: *mut buf_2d,
    src: *const YV12_BUFFER_CONFIG,
    scale: *const scale_factors,
    scale_uv: *const scale_factors,
    num_planes: i32,
) {
    let fresh4 = &raw mut (*dst.offset(0)).buf;
    *fresh4 = (*src).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    (*dst.offset(0)).stride = (*src).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let fresh5 = &raw mut (*dst.offset(1)).buf;
    *fresh5 = (*src).c2rust_unnamed_4.c2rust_unnamed.u_buffer;
    let fresh6 = &raw mut (*dst.offset(2)).buf;
    *fresh6 = (*src).c2rust_unnamed_4.c2rust_unnamed.v_buffer;
    let fresh7 = &raw mut (*dst.offset(2)).stride;
    *fresh7 = (*src).c2rust_unnamed_3.c2rust_unnamed.uv_stride;
    (*dst.offset(1)).stride = *fresh7;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mut i: i32 = 0;
    while i < num_planes {
        setup_pred_plane(
            dst.offset(i as isize),
            (**((*xd).mi).offset(0)).bsize,
            (*dst.offset(i as isize)).buf,
            if i != 0 {
                (*src).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width
            } else {
                (*src).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
            },
            if i != 0 {
                (*src).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height
            } else {
                (*src).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
            },
            (*dst.offset(i as isize)).stride,
            mi_row,
            mi_col,
            if i != 0 { scale_uv } else { scale },
            (*xd).plane[i as usize].subsampling_x,
            (*xd).plane[i as usize].subsampling_y,
        );
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_scaled_ref_frame"
)]
pub unsafe extern "C-unwind" fn av1_get_scaled_ref_frame(
    cpi: *const AV1_COMP,
    ref_frame: i32,
) -> *mut YV12_BUFFER_CONFIG {
    if cfg!(debug_assertions) as i32 != 0
        && !(ref_frame >= LAST_FRAME as i32 && ref_frame <= ALTREF_FRAME as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"ref_frame >= LAST_FRAME && ref_frame <= ALTREF_FRAME\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rd.c\0" as *const u8 as *const core::ffi::c_char,
            1231 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_scaled_ref_frame\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let scaled_buf: *mut RefCntBuffer = (*cpi).scaled_ref_buf[(ref_frame - 1) as usize];
    let ref_buf: *const RefCntBuffer =
        get_ref_frame_buf(&(*cpi).common, ref_frame as MV_REFERENCE_FRAME);
    return if scaled_buf != ref_buf as *mut RefCntBuffer && !scaled_buf.is_null() {
        &raw mut (*scaled_buf).buf
    } else {
        0 as *mut YV12_BUFFER_CONFIG
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_switchable_rate"
)]
pub unsafe extern "C-unwind" fn av1_get_switchable_rate(
    x: *const MACROBLOCK,
    xd: *const MACROBLOCKD,
    interp_filter: InterpFilter,
    dual_filter: i32,
) -> i32 {
    if interp_filter as i32 == SWITCHABLE as i32 {
        let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
        let mut inter_filter_cost: i32 = 0;
        let mut dir: i32 = 0;
        while dir < 2 {
            if dir != 0 && dual_filter == 0 {
                break;
            }
            let ctx: i32 = av1_get_pred_context_switchable_interp(xd, dir) as i32;
            let filter: InterpFilter =
                av1_extract_interp_filter((*mbmi).interp_filters, dir) as InterpFilter;
            inter_filter_cost +=
                (*x).mode_costs.switchable_interp_costs[ctx as usize][filter as usize];
            dir += 1;
        }
        return SWITCHABLE_INTERP_RATE_FACTOR * inter_filter_cost;
    } else {
        return 0;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_rd_speed_thresholds"
)]
pub unsafe extern "C-unwind" fn av1_set_rd_speed_thresholds(cpi: *mut AV1_COMP) {
    let rd: *mut RD_OPT = &raw mut (*cpi).rd;
    memset(
        &raw mut (*rd).thresh_mult as *mut [i32; 169] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 169]>() as usize,
    );
    (*rd).thresh_mult[THR_NEARESTMV as i32 as usize] = 300;
    (*rd).thresh_mult[THR_NEARESTL2 as i32 as usize] = 300;
    (*rd).thresh_mult[THR_NEARESTL3 as i32 as usize] = 300;
    (*rd).thresh_mult[THR_NEARESTB as i32 as usize] = 300;
    (*rd).thresh_mult[THR_NEARESTA2 as i32 as usize] = 300;
    (*rd).thresh_mult[THR_NEARESTA as i32 as usize] = 300;
    (*rd).thresh_mult[THR_NEARESTG as i32 as usize] = 300;
    (*rd).thresh_mult[THR_NEWMV as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_NEWL2 as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_NEWL3 as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_NEWB as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_NEWA2 as i32 as usize] = 1100;
    (*rd).thresh_mult[THR_NEWA as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_NEWG as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_NEARMV as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_NEARL2 as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_NEARL3 as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_NEARB as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_NEARA2 as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_NEARA as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_NEARG as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_GLOBALMV as i32 as usize] = 2200;
    (*rd).thresh_mult[THR_GLOBALL2 as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_GLOBALL3 as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_GLOBALB as i32 as usize] = 2400;
    (*rd).thresh_mult[THR_GLOBALA2 as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_GLOBALG as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_GLOBALA as i32 as usize] = 2400;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEARESTLA as i32 as usize] = 1100;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEARESTL2A as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEARESTL3A as i32 as usize] = 800;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEARESTGA as i32 as usize] = 900;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEARESTLB as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEARESTL2B as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEARESTL3B as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEARESTGB as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEARESTLA2 as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEARESTL2A2 as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEARESTL3A2 as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEARESTGA2 as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEARESTLL2 as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEARESTLL3 as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEARESTLG as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEARESTBA as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_COMP_NEAR_NEARLA as i32 as usize] = 1200;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEWLA as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEW_NEARESTLA as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEAR_NEWLA as i32 as usize] = 1530;
    (*rd).thresh_mult[THR_COMP_NEW_NEARLA as i32 as usize] = 1870;
    (*rd).thresh_mult[THR_COMP_NEW_NEWLA as i32 as usize] = 2400;
    (*rd).thresh_mult[THR_COMP_GLOBAL_GLOBALLA as i32 as usize] = 2750;
    (*rd).thresh_mult[THR_COMP_NEAR_NEARL2A as i32 as usize] = 1200;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEWL2A as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEW_NEARESTL2A as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEAR_NEWL2A as i32 as usize] = 1870;
    (*rd).thresh_mult[THR_COMP_NEW_NEARL2A as i32 as usize] = 1700;
    (*rd).thresh_mult[THR_COMP_NEW_NEWL2A as i32 as usize] = 1800;
    (*rd).thresh_mult[THR_COMP_GLOBAL_GLOBALL2A as i32 as usize] = 2500;
    (*rd).thresh_mult[THR_COMP_NEAR_NEARL3A as i32 as usize] = 1200;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEWL3A as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEW_NEARESTL3A as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEAR_NEWL3A as i32 as usize] = 1700;
    (*rd).thresh_mult[THR_COMP_NEW_NEARL3A as i32 as usize] = 1700;
    (*rd).thresh_mult[THR_COMP_NEW_NEWL3A as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_COMP_GLOBAL_GLOBALL3A as i32 as usize] = 3000;
    (*rd).thresh_mult[THR_COMP_NEAR_NEARGA as i32 as usize] = 1320;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEWGA as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEW_NEARESTGA as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEAR_NEWGA as i32 as usize] = 2040;
    (*rd).thresh_mult[THR_COMP_NEW_NEARGA as i32 as usize] = 1700;
    (*rd).thresh_mult[THR_COMP_NEW_NEWGA as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_COMP_GLOBAL_GLOBALGA as i32 as usize] = 2250;
    (*rd).thresh_mult[THR_COMP_NEAR_NEARLB as i32 as usize] = 1200;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEWLB as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEW_NEARESTLB as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEAR_NEWLB as i32 as usize] = 1360;
    (*rd).thresh_mult[THR_COMP_NEW_NEARLB as i32 as usize] = 1700;
    (*rd).thresh_mult[THR_COMP_NEW_NEWLB as i32 as usize] = 2400;
    (*rd).thresh_mult[THR_COMP_GLOBAL_GLOBALLB as i32 as usize] = 2250;
    (*rd).thresh_mult[THR_COMP_NEAR_NEARL2B as i32 as usize] = 1200;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEWL2B as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEW_NEARESTL2B as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEAR_NEWL2B as i32 as usize] = 1700;
    (*rd).thresh_mult[THR_COMP_NEW_NEARL2B as i32 as usize] = 1700;
    (*rd).thresh_mult[THR_COMP_NEW_NEWL2B as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_COMP_GLOBAL_GLOBALL2B as i32 as usize] = 2500;
    (*rd).thresh_mult[THR_COMP_NEAR_NEARL3B as i32 as usize] = 1200;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEWL3B as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEW_NEARESTL3B as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEAR_NEWL3B as i32 as usize] = 1870;
    (*rd).thresh_mult[THR_COMP_NEW_NEARL3B as i32 as usize] = 1700;
    (*rd).thresh_mult[THR_COMP_NEW_NEWL3B as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_COMP_GLOBAL_GLOBALL3B as i32 as usize] = 2500;
    (*rd).thresh_mult[THR_COMP_NEAR_NEARGB as i32 as usize] = 1200;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEWGB as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEW_NEARESTGB as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEAR_NEWGB as i32 as usize] = 1700;
    (*rd).thresh_mult[THR_COMP_NEW_NEARGB as i32 as usize] = 1700;
    (*rd).thresh_mult[THR_COMP_NEW_NEWGB as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_COMP_GLOBAL_GLOBALGB as i32 as usize] = 2500;
    (*rd).thresh_mult[THR_COMP_NEAR_NEARLA2 as i32 as usize] = 1200;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEWLA2 as i32 as usize] = 1800;
    (*rd).thresh_mult[THR_COMP_NEW_NEARESTLA2 as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEAR_NEWLA2 as i32 as usize] = 1700;
    (*rd).thresh_mult[THR_COMP_NEW_NEARLA2 as i32 as usize] = 1700;
    (*rd).thresh_mult[THR_COMP_NEW_NEWLA2 as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_COMP_GLOBAL_GLOBALLA2 as i32 as usize] = 2500;
    (*rd).thresh_mult[THR_COMP_NEAR_NEARL2A2 as i32 as usize] = 1200;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEWL2A2 as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEW_NEARESTL2A2 as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEAR_NEWL2A2 as i32 as usize] = 1700;
    (*rd).thresh_mult[THR_COMP_NEW_NEARL2A2 as i32 as usize] = 1700;
    (*rd).thresh_mult[THR_COMP_NEW_NEWL2A2 as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_COMP_GLOBAL_GLOBALL2A2 as i32 as usize] = 2500;
    (*rd).thresh_mult[THR_COMP_NEAR_NEARL3A2 as i32 as usize] = 1440;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEWL3A2 as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEW_NEARESTL3A2 as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEAR_NEWL3A2 as i32 as usize] = 1700;
    (*rd).thresh_mult[THR_COMP_NEW_NEARL3A2 as i32 as usize] = 1700;
    (*rd).thresh_mult[THR_COMP_NEW_NEWL3A2 as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_COMP_GLOBAL_GLOBALL3A2 as i32 as usize] = 2500;
    (*rd).thresh_mult[THR_COMP_NEAR_NEARGA2 as i32 as usize] = 1200;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEWGA2 as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEW_NEARESTGA2 as i32 as usize] = 1500;
    (*rd).thresh_mult[THR_COMP_NEAR_NEWGA2 as i32 as usize] = 1700;
    (*rd).thresh_mult[THR_COMP_NEW_NEARGA2 as i32 as usize] = 1700;
    (*rd).thresh_mult[THR_COMP_NEW_NEWGA2 as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_COMP_GLOBAL_GLOBALGA2 as i32 as usize] = 2750;
    (*rd).thresh_mult[THR_COMP_NEAR_NEARLL2 as i32 as usize] = 1600;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEWLL2 as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_COMP_NEW_NEARESTLL2 as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_COMP_NEAR_NEWLL2 as i32 as usize] = 2640;
    (*rd).thresh_mult[THR_COMP_NEW_NEARLL2 as i32 as usize] = 2200;
    (*rd).thresh_mult[THR_COMP_NEW_NEWLL2 as i32 as usize] = 2400;
    (*rd).thresh_mult[THR_COMP_GLOBAL_GLOBALLL2 as i32 as usize] = 3200;
    (*rd).thresh_mult[THR_COMP_NEAR_NEARLL3 as i32 as usize] = 1600;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEWLL3 as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_COMP_NEW_NEARESTLL3 as i32 as usize] = 1800;
    (*rd).thresh_mult[THR_COMP_NEAR_NEWLL3 as i32 as usize] = 2200;
    (*rd).thresh_mult[THR_COMP_NEW_NEARLL3 as i32 as usize] = 2200;
    (*rd).thresh_mult[THR_COMP_NEW_NEWLL3 as i32 as usize] = 2400;
    (*rd).thresh_mult[THR_COMP_GLOBAL_GLOBALLL3 as i32 as usize] = 3200;
    (*rd).thresh_mult[THR_COMP_NEAR_NEARLG as i32 as usize] = 1760;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEWLG as i32 as usize] = 2400;
    (*rd).thresh_mult[THR_COMP_NEW_NEARESTLG as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_COMP_NEAR_NEWLG as i32 as usize] = 1760;
    (*rd).thresh_mult[THR_COMP_NEW_NEARLG as i32 as usize] = 2640;
    (*rd).thresh_mult[THR_COMP_NEW_NEWLG as i32 as usize] = 2400;
    (*rd).thresh_mult[THR_COMP_GLOBAL_GLOBALLG as i32 as usize] = 3200;
    (*rd).thresh_mult[THR_COMP_NEAR_NEARBA as i32 as usize] = 1600;
    (*rd).thresh_mult[THR_COMP_NEAREST_NEWBA as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_COMP_NEW_NEARESTBA as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_COMP_NEAR_NEWBA as i32 as usize] = 2200;
    (*rd).thresh_mult[THR_COMP_NEW_NEARBA as i32 as usize] = 1980;
    (*rd).thresh_mult[THR_COMP_NEW_NEWBA as i32 as usize] = 2640;
    (*rd).thresh_mult[THR_COMP_GLOBAL_GLOBALBA as i32 as usize] = 3200;
    (*rd).thresh_mult[THR_DC as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_PAETH as i32 as usize] = 1000;
    (*rd).thresh_mult[THR_SMOOTH as i32 as usize] = 2200;
    (*rd).thresh_mult[THR_SMOOTH_V as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_SMOOTH_H as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_H_PRED as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_V_PRED as i32 as usize] = 1800;
    (*rd).thresh_mult[THR_D135_PRED as i32 as usize] = 2500;
    (*rd).thresh_mult[THR_D203_PRED as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_D157_PRED as i32 as usize] = 2500;
    (*rd).thresh_mult[THR_D67_PRED as i32 as usize] = 2000;
    (*rd).thresh_mult[THR_D113_PRED as i32 as usize] = 2500;
    (*rd).thresh_mult[THR_D45_PRED as i32 as usize] = 2500;
}
#[inline]
unsafe extern "C-unwind" fn update_thr_fact(
    factor_buf: *mut [i32; 169],
    best_mode_index: THR_MODES,
    mode_start: THR_MODES,
    mode_end: THR_MODES,
    min_size: BLOCK_SIZE,
    max_size: BLOCK_SIZE,
    max_rd_thresh_factor: i32,
) {
    let mut mode: THR_MODES = mode_start;
    while (mode as i32) < mode_end as i32 {
        let mut bs: BLOCK_SIZE = min_size;
        while bs as i32 <= max_size as i32 {
            let fact: *mut i32 = &raw mut *(*factor_buf.offset(bs as isize))
                .as_mut_ptr()
                .offset(mode as isize) as *mut i32;
            if mode as i32 == best_mode_index as i32 {
                *fact -= *fact >> RD_THRESH_LOG_DEC_FACTOR;
            } else {
                *fact = if (*fact + 1) < max_rd_thresh_factor {
                    *fact + 1
                } else {
                    max_rd_thresh_factor
                };
            }
            bs += 1;
        }
        mode = mode.wrapping_add(1);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_update_rd_thresh_fact"
)]
pub unsafe extern "C-unwind" fn av1_update_rd_thresh_fact(
    cm: *const AV1_COMMON,
    factor_buf: *mut [i32; 169],
    use_adaptive_rd_thresh: i32,
    bsize: BLOCK_SIZE,
    best_mode_index: THR_MODES,
    inter_mode_start: THR_MODES,
    inter_mode_end: THR_MODES,
    intra_mode_start: THR_MODES,
    intra_mode_end: THR_MODES,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(use_adaptive_rd_thresh > 0) {
        crate::platform::ferrisma_assert_fail(
            b"use_adaptive_rd_thresh > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rd.c\0" as *const u8 as *const core::ffi::c_char,
            1478 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"av1_update_rd_thresh_fact\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let max_rd_thresh_factor: i32 = use_adaptive_rd_thresh * RD_THRESH_MAX_FACT;
    let bsize_is_1_to_4: i32 = (bsize as i32 > (*(*cm).seq_params).sb_size as i32) as i32;
    let mut min_size: BLOCK_SIZE = BLOCK_4X4;
    let mut max_size: BLOCK_SIZE = BLOCK_4X4;
    if bsize_is_1_to_4 != 0 {
        min_size = bsize;
        max_size = bsize;
    } else {
        min_size = (if bsize as i32 - 2 > BLOCK_4X4 as i32 {
            bsize as i32 - 2
        } else {
            BLOCK_4X4 as i32
        }) as BLOCK_SIZE;
        max_size = (if (bsize as i32 + 2) < (*(*cm).seq_params).sb_size as i32 {
            bsize as i32 + 2
        } else {
            (*(*cm).seq_params).sb_size as i32
        }) as BLOCK_SIZE;
    }
    update_thr_fact(
        factor_buf,
        best_mode_index,
        inter_mode_start,
        inter_mode_end,
        min_size,
        max_size,
        max_rd_thresh_factor,
    );
    update_thr_fact(
        factor_buf,
        best_mode_index,
        intra_mode_start,
        intra_mode_end,
        min_size,
        max_size,
        max_rd_thresh_factor,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_intra_cost_penalty"
)]
pub unsafe extern "C-unwind" fn av1_get_intra_cost_penalty(
    qindex: i32,
    qdelta: i32,
    bit_depth: aom_bit_depth_t,
) -> i32 {
    let q: i32 = av1_dc_quant_QTX(qindex, qdelta, bit_depth) as i32;
    match bit_depth as u32 {
        8 => return 20 * q,
        10 => return 5 * q,
        12 => {
            return 5 * q + (1 << 2 >> 1) >> 2;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10 or AOM_BITS_12\"\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/rd.c\0" as *const u8 as *const core::ffi::c_char,
                    1507 as u32,
                    (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                        *b"av1_get_intra_cost_penalty\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return -1;
        }
    };
}
