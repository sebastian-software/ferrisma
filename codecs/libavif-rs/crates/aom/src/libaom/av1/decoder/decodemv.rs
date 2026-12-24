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

// Ported from upstream/aom/av1/decoder/decodemv.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::{aom_internal_error, aom_merge_corrupted_flag};
use crate::aom_dsp::entdec::{od_ec_decode_bool_q15, od_ec_decode_cdf_q15};
use crate::av1::common::blockd::{av1_above_block_mode, av1_left_block_mode};
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::mvref_common::{
    av1_copy_frame_mvs, av1_findSamples, av1_find_best_ref_mvs, av1_find_mv_refs, av1_selectSamples,
};
use crate::av1::common::pred_common::{
    av1_get_comp_reference_type_context, av1_get_intra_inter_context, av1_get_palette_cache,
    av1_get_pred_context_comp_bwdref_p, av1_get_pred_context_comp_bwdref_p1,
    av1_get_pred_context_comp_ref_p, av1_get_pred_context_comp_ref_p1,
    av1_get_pred_context_comp_ref_p2, av1_get_pred_context_single_ref_p1,
    av1_get_pred_context_single_ref_p2, av1_get_pred_context_single_ref_p3,
    av1_get_pred_context_single_ref_p4, av1_get_pred_context_single_ref_p5,
    av1_get_pred_context_single_ref_p6, av1_get_pred_context_switchable_interp,
    av1_get_pred_context_uni_comp_ref_p, av1_get_pred_context_uni_comp_ref_p1,
    av1_get_pred_context_uni_comp_ref_p2, av1_get_reference_mode_context,
};
use crate::av1::common::reconinter::{av1_count_overlappable_neighbors, av1_wedge_params_lookup};
use crate::av1::common::warped_motion::av1_find_projection;
use crate::av1::decoder::types::*;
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
#[inline]
unsafe extern "C-unwind" fn aom_ceil_log2(n: i32) -> i32 {
    if n < 2 {
        return 0;
    }
    return get_msb((n - 1) as u32) + 1;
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
static size_group_lookup: [u8; 22] = [
    0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 0, 0, 1, 1, 2, 2,
];
static num_pels_log2_lookup: [u8; 22] = [
    4, 5, 5, 6, 7, 7, 8, 9, 9, 10, 11, 11, 12, 13, 13, 14, 6, 6, 8, 8, 10, 10,
];
static txsize_sqr_map: [TX_SIZE; 19] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
];
static txsize_sqr_up_map: [TX_SIZE; 19] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
];
static intra_mode_context: [i32; 13] = [0, 1, 2, 3, 4, 4, 4, 4, 3, 0, 1, 2, 0];
#[inline]
unsafe extern "C-unwind" fn update_cdf(cdf: *mut aom_cdf_prob, val: i8, nsymbs: i32) {
    if cfg!(debug_assertions) as i32 != 0 && !(nsymbs < 17) {
        crate::platform::ferrisma_assert_fail(
            b"nsymbs < 17\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/prob.h\0" as *const u8 as *const core::ffi::c_char,
            111 as u32,
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"update_cdf\0"))
                .as_ptr(),
        );
    } else {
    };
    let count: i32 = *cdf.offset(nsymbs as isize) as i32;
    let rate: i32 = 4 + (count >> 4) + (nsymbs > 3) as i32;
    let mut i: i32 = 0;
    loop {
        if i < val as i32 {
            let fresh0 = &raw mut *cdf.offset(i as isize);
            *fresh0 = (*fresh0 as i32 + (CDF_PROB_TOP - *cdf.offset(i as isize) as i32 >> rate))
                as aom_cdf_prob;
        } else {
            let fresh1 = &raw mut *cdf.offset(i as isize);
            *fresh1 = (*fresh1 as i32 - (*cdf.offset(i as isize) as i32 >> rate)) as aom_cdf_prob;
        }
        i += 1;
        if !(i < nsymbs - 1) {
            break;
        }
    }
    let fresh2 = &raw mut *cdf.offset(nsymbs as isize);
    *fresh2 = (*fresh2 as i32 + (count < 32) as i32) as aom_cdf_prob;
}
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
static kZeroMv: MV = {
    let init = mv { row: 0, col: 0 };
    init
};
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
unsafe extern "C-unwind" fn convert_fullmv_to_mv(mv: *mut int_mv) {
    (*mv).as_mv = get_mv_from_fullmv(&raw mut (*mv).as_fullmv);
}
#[inline]
extern "C-unwind" fn block_center_x(mi_col: i32, bs: BLOCK_SIZE) -> i32 {
    let bw: i32 = block_size_wide[bs as usize] as i32;
    return mi_col * MI_SIZE + bw / 2 - 1;
}
#[inline]
extern "C-unwind" fn block_center_y(mi_row: i32, bs: BLOCK_SIZE) -> i32 {
    let bh: i32 = block_size_high[bs as usize] as i32;
    return mi_row * MI_SIZE + bh / 2 - 1;
}
#[inline]
extern "C-unwind" fn convert_to_trans_prec(allow_hp: i32, coor: i32) -> i32 {
    if allow_hp != 0 {
        return if coor < 0 {
            -(-coor + (1 << 16 - 3 >> 1) >> 16 - 3)
        } else {
            coor + (1 << 16 - 3 >> 1) >> 16 - 3
        };
    } else {
        return (if coor < 0 {
            -(-coor + (1 << 16 - 2 >> 1) >> 16 - 2)
        } else {
            coor + (1 << 16 - 2 >> 1) >> 16 - 2
        }) * 2;
    };
}
#[inline]
unsafe extern "C-unwind" fn integer_mv_precision(mv: *mut MV) {
    let mut mod_0: i32 = (*mv).row as i32 % 8;
    if mod_0 != 0 {
        (*mv).row = ((*mv).row as i32 - mod_0) as i16;
        if abs(mod_0) > 4 {
            if mod_0 > 0 {
                (*mv).row = ((*mv).row as i32 + 8) as i16;
            } else {
                (*mv).row = ((*mv).row as i32 - 8) as i16;
            }
        }
    }
    mod_0 = (*mv).col as i32 % 8;
    if mod_0 != 0 {
        (*mv).col = ((*mv).col as i32 - mod_0) as i16;
        if abs(mod_0) > 4 {
            if mod_0 > 0 {
                (*mv).col = ((*mv).col as i32 + 8) as i16;
            } else {
                (*mv).col = ((*mv).col as i32 - 8) as i16;
            }
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn gm_get_motion_vector(
    gm: *const WarpedMotionParams,
    allow_hp: i32,
    bsize: BLOCK_SIZE,
    mi_col: i32,
    mi_row: i32,
    is_integer: i32,
) -> int_mv {
    let mut res: int_mv = int_mv { as_int: 0 };
    if (*gm).wmtype as i32 == IDENTITY as i32 {
        res.as_int = 0 as u32;
        return res;
    }
    let mat: *const i32 = ((*gm).wmmat).as_ptr();
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    let mut tx: i32 = 0;
    let mut ty: i32 = 0;
    if (*gm).wmtype as i32 == TRANSLATION as i32 {
        res.as_mv.row = ((*gm).wmmat[0] >> GM_TRANS_ONLY_PREC_DIFF) as i16;
        res.as_mv.col = ((*gm).wmmat[1] >> GM_TRANS_ONLY_PREC_DIFF) as i16;
        if cfg!(debug_assertions) as i32 != 0
            && !(1 & (res.as_mv.row as i32 | res.as_mv.col as i32) == 0 || allow_hp != 0)
        {
            crate::platform::ferrisma_assert_fail(
                b"IMPLIES(1 & (res.as_mv.row | res.as_mv.col), allow_hp)\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/mv.h\0" as *const u8 as *const core::ffi::c_char,
                268 as u32,
                (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                    *b"gm_get_motion_vector\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if is_integer != 0 {
            integer_mv_precision(&raw mut res.as_mv);
        }
        return res;
    }
    x = block_center_x(mi_col, bsize);
    y = block_center_y(mi_row, bsize);
    if (*gm).wmtype as i32 == ROTZOOM as i32 {
        if cfg!(debug_assertions) as i32 != 0 && !((*gm).wmmat[5] == (*gm).wmmat[2]) {
            crate::platform::ferrisma_assert_fail(
                b"gm->wmmat[5] == gm->wmmat[2]\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/mv.h\0" as *const u8 as *const core::ffi::c_char,
                279 as u32,
                (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                    *b"gm_get_motion_vector\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !((*gm).wmmat[4] == -(*gm).wmmat[3]) {
            crate::platform::ferrisma_assert_fail(
                b"gm->wmmat[4] == -gm->wmmat[3]\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/mv.h\0" as *const u8 as *const core::ffi::c_char,
                280 as u32,
                (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                    *b"gm_get_motion_vector\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    let xc: i32 =
        (*mat.offset(2) - (1 << WARPEDMODEL_PREC_BITS)) * x + *mat.offset(3) * y + *mat.offset(0);
    let yc: i32 =
        *mat.offset(4) * x + (*mat.offset(5) - (1 << WARPEDMODEL_PREC_BITS)) * y + *mat.offset(1);
    tx = convert_to_trans_prec(allow_hp, xc);
    ty = convert_to_trans_prec(allow_hp, yc);
    res.as_mv.row = ty as i16;
    res.as_mv.col = tx as i16;
    if is_integer != 0 {
        integer_mv_precision(&raw mut res.as_mv);
    }
    return res;
}
#[inline]
extern "C-unwind" fn mv_joint_vertical(type_0: MV_JOINT_TYPE) -> i32 {
    return (type_0 as i32 == MV_JOINT_HZVNZ as i32 || type_0 as i32 == MV_JOINT_HNZVNZ as i32)
        as i32;
}
#[inline]
extern "C-unwind" fn mv_joint_horizontal(type_0: MV_JOINT_TYPE) -> i32 {
    return (type_0 as i32 == MV_JOINT_HNZVZ as i32 || type_0 as i32 == MV_JOINT_HNZVNZ as i32)
        as i32;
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
static av1_ext_tx_inv: [[i32; 16]; 6] = [
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [9, 0, 3, 1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [9, 0, 10, 11, 3, 1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [9, 10, 11, 0, 1, 2, 4, 5, 3, 6, 7, 8, 0, 0, 0, 0],
    [9, 10, 11, 12, 13, 14, 15, 0, 1, 2, 4, 5, 3, 6, 7, 8],
];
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
extern "C-unwind" fn is_comp_ref_allowed(bsize: BLOCK_SIZE) -> i32 {
    return ((if (block_size_wide[bsize as usize] as i32) < block_size_high[bsize as usize] as i32 {
        block_size_wide[bsize as usize] as i32
    } else {
        block_size_high[bsize as usize] as i32
    }) >= 8) as i32;
}
#[inline]
extern "C-unwind" fn is_inter_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= INTER_MODE_START as i32 && (mode as i32) < INTER_MODE_END as i32)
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
extern "C-unwind" fn have_nearmv_in_inter_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 == NEARMV as i32
        || mode as i32 == NEAR_NEARMV as i32
        || mode as i32 == NEAR_NEWMV as i32
        || mode as i32 == NEW_NEARMV as i32) as i32;
}
#[inline]
extern "C-unwind" fn is_masked_compound_type(type_0: COMPOUND_TYPE) -> i32 {
    return (type_0 as i32 == COMPOUND_WEDGE as i32 || type_0 as i32 == COMPOUND_DIFFWTD as i32)
        as i32;
}
static fimode_to_intradir: [PREDICTION_MODE; 5] = [
    DC_PRED as i32 as PREDICTION_MODE,
    V_PRED as i32 as PREDICTION_MODE,
    H_PRED as i32 as PREDICTION_MODE,
    D157_PRED as i32 as PREDICTION_MODE,
    DC_PRED as i32 as PREDICTION_MODE,
];
#[inline]
unsafe extern "C-unwind" fn is_intrabc_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (*mbmi).use_intrabc() as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_uv_mode(mode: UV_PREDICTION_MODE) -> PREDICTION_MODE {
    if cfg!(debug_assertions) as i32 != 0 && !((mode as i32) < UV_INTRA_MODES as i32) {
        crate::platform::ferrisma_assert_fail(
            b"mode < UV_INTRA_MODES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            350 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"get_uv_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    static uv2y: [PREDICTION_MODE; 16] = [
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
        DC_PRED as i32 as PREDICTION_MODE,
        INTRA_INVALID as i32 as PREDICTION_MODE,
        INTRA_INVALID as i32 as PREDICTION_MODE,
    ];
    return uv2y[mode as usize];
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
unsafe extern "C-unwind" fn comp_ref0(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static lut: [MV_REFERENCE_FRAME; 9] = [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[MV_REFERENCE_FRAME; 9]>() as usize)
            .wrapping_div(::core::mem::size_of::<MV_REFERENCE_FRAME>() as usize)
            as i32
            == TOTAL_UNIDIR_COMP_REFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            397 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"comp_ref0\0")).as_ptr(),
        );
    } else {
    };
    return lut[ref_idx as usize];
}
#[inline]
unsafe extern "C-unwind" fn comp_ref1(ref_idx: i32) -> MV_REFERENCE_FRAME {
    static lut: [MV_REFERENCE_FRAME; 9] = [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((::core::mem::size_of::<[MV_REFERENCE_FRAME; 9]>() as usize)
            .wrapping_div(::core::mem::size_of::<MV_REFERENCE_FRAME>() as usize)
            as i32
            == TOTAL_UNIDIR_COMP_REFS as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"NELEMENTS(lut) == TOTAL_UNIDIR_COMP_REFS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            413 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"comp_ref1\0")).as_ptr(),
        );
    } else {
    };
    return lut[ref_idx as usize];
}
#[inline]
unsafe extern "C-unwind" fn is_global_mv_block(
    mbmi: *const MB_MODE_INFO,
    type_0: TransformationType,
) -> i32 {
    let mode: PREDICTION_MODE = (*mbmi).mode;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let block_size_allowed: i32 =
        ((if (block_size_wide[bsize as usize] as i32) < block_size_high[bsize as usize] as i32 {
            block_size_wide[bsize as usize] as i32
        } else {
            block_size_high[bsize as usize] as i32
        }) >= 8) as i32;
    return ((mode as i32 == GLOBALMV as i32 || mode as i32 == GLOBAL_GLOBALMV as i32)
        && type_0 as i32 > TRANSLATION as i32
        && block_size_allowed != 0) as i32;
}
static av1_num_ext_tx_set: [i32; 6] = [1, 2, 5, 7, 12, 16];
static av1_ext_tx_set_lookup: [[TxSetType; 2]; 2] = [
    [
        EXT_TX_SET_DTT4_IDTX_1DDCT as i32 as TxSetType,
        EXT_TX_SET_DTT4_IDTX as i32 as TxSetType,
    ],
    [
        EXT_TX_SET_ALL16 as i32 as TxSetType,
        EXT_TX_SET_DTT9_IDTX_1DDCT as i32 as TxSetType,
    ],
];
#[inline]
extern "C-unwind" fn av1_get_ext_tx_set_type(
    tx_size: TX_SIZE,
    is_inter: i32,
    use_reduced_set: i32,
) -> TxSetType {
    let tx_size_sqr_up: TX_SIZE = txsize_sqr_up_map[tx_size as usize];
    if tx_size_sqr_up as i32 > TX_32X32 as i32 {
        return EXT_TX_SET_DCTONLY as i32 as TxSetType;
    }
    if tx_size_sqr_up as i32 == TX_32X32 as i32 {
        return (if is_inter != 0 {
            EXT_TX_SET_DCT_IDTX as i32
        } else {
            EXT_TX_SET_DCTONLY as i32
        }) as TxSetType;
    }
    if use_reduced_set != 0 {
        return (if is_inter != 0 {
            EXT_TX_SET_DCT_IDTX as i32
        } else {
            EXT_TX_SET_DTT4_IDTX as i32
        }) as TxSetType;
    }
    let tx_size_sqr: TX_SIZE = txsize_sqr_map[tx_size as usize];
    return av1_ext_tx_set_lookup[is_inter as usize]
        [(tx_size_sqr as i32 == TX_16X16 as i32) as i32 as usize];
}
static ext_tx_set_index: [[i32; 6]; 2] = [[0, -1, 2, 1, -1, -1], [0, 3, -1, -1, 2, 1]];
#[inline]
extern "C-unwind" fn get_ext_tx_set(tx_size: TX_SIZE, is_inter: i32, use_reduced_set: i32) -> i32 {
    let set_type: TxSetType =
        av1_get_ext_tx_set_type(tx_size, is_inter, use_reduced_set) as TxSetType;
    return ext_tx_set_index[is_inter as usize][set_type as usize];
}
#[inline]
extern "C-unwind" fn get_ext_tx_types(
    tx_size: TX_SIZE,
    is_inter: i32,
    use_reduced_set: i32,
) -> i32 {
    let set_type: i32 = av1_get_ext_tx_set_type(tx_size, is_inter, use_reduced_set) as i32;
    return av1_num_ext_tx_set[set_type as usize];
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
extern "C-unwind" fn is_interintra_allowed_bsize(bsize: BLOCK_SIZE) -> i32 {
    return (bsize as i32 >= BLOCK_8X8 as i32 && bsize as i32 <= BLOCK_32X32 as i32) as i32;
}
#[inline]
extern "C-unwind" fn is_interintra_allowed_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= SINGLE_INTER_MODE_START as i32
        && (mode as i32) < SINGLE_INTER_MODE_END as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_interintra_allowed_ref(rf: *const MV_REFERENCE_FRAME) -> i32 {
    return (*rf.offset(0) as i32 > INTRA_FRAME as i32 && *rf.offset(1) as i32 <= INTRA_FRAME as i32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_interintra_allowed(mbmi: *const MB_MODE_INFO) -> i32 {
    return (is_interintra_allowed_bsize((*mbmi).bsize) != 0
        && is_interintra_allowed_mode((*mbmi).mode) != 0
        && is_interintra_allowed_ref(((*mbmi).ref_frame).as_ptr()) != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_motion_variation_allowed_bsize(bsize: BLOCK_SIZE) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1461 as u32,
            (::core::mem::transmute::<[u8; 34], [core::ffi::c_char; 34]>(
                *b"is_motion_variation_allowed_bsize\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return ((if (block_size_wide[bsize as usize] as i32) < block_size_high[bsize as usize] as i32 {
        block_size_wide[bsize as usize] as i32
    } else {
        block_size_high[bsize as usize] as i32
    }) >= 8) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_motion_variation_allowed_compound(mbmi: *const MB_MODE_INFO) -> i32 {
    return (has_second_ref(mbmi) == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn check_num_overlappable_neighbors(mbmi: *const MB_MODE_INFO) -> i32 {
    return ((*mbmi).overlappable_neighbors as i32 != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn motion_mode_allowed(
    gm_params: *const WarpedMotionParams,
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
    allow_warped_motion: i32,
) -> MOTION_MODE {
    if check_num_overlappable_neighbors(mbmi) == 0 {
        return SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    }
    if (*xd).cur_frame_force_integer_mv == 0 {
        let gm_type: TransformationType = (*gm_params.offset((*mbmi).ref_frame[0] as isize)).wmtype;
        if is_global_mv_block(mbmi, gm_type) != 0 {
            return SIMPLE_TRANSLATION as i32 as MOTION_MODE;
        }
    }
    if is_motion_variation_allowed_bsize((*mbmi).bsize) != 0
        && is_inter_mode((*mbmi).mode) != 0
        && (*mbmi).ref_frame[1] as i32 != INTRA_FRAME as i32
        && is_motion_variation_allowed_compound(mbmi) != 0
    {
        if cfg!(debug_assertions) as i32 != 0 && has_second_ref(mbmi) != 0 {
            crate::platform::ferrisma_assert_fail(
                b"!has_second_ref(mbmi)\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1488 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"motion_mode_allowed\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if (*mbmi).num_proj_ref as i32 >= 1
            && allow_warped_motion != 0
            && (*xd).cur_frame_force_integer_mv == 0
            && av1_is_scaled((*xd).block_ref_scale_factors[0]) == 0
        {
            return WARPED_CAUSAL as i32 as MOTION_MODE;
        }
        return OBMC_CAUSAL as i32 as MOTION_MODE;
    }
    return SIMPLE_TRANSLATION as i32 as MOTION_MODE;
}
#[inline]
unsafe extern "C-unwind" fn av1_allow_palette(
    allow_screen_content_tools: i32,
    sb_type: BLOCK_SIZE,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((sb_type as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"sb_type < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1505 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_allow_palette\0"))
                .as_ptr(),
        );
    } else {
    };
    return (allow_screen_content_tools != 0
        && block_size_wide[sb_type as usize] as i32 <= MAX_PALETTE_BLOCK_WIDTH
        && block_size_high[sb_type as usize] as i32 <= MAX_PALETTE_BLOCK_HEIGHT
        && sb_type as i32 >= BLOCK_8X8 as i32) as i32;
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
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
unsafe extern "C-unwind" fn get_y_mode_cdf(
    tile_ctx: *mut FRAME_CONTEXT,
    above_mi: *const MB_MODE_INFO,
    left_mi: *const MB_MODE_INFO,
) -> *mut aom_cdf_prob {
    let above: PREDICTION_MODE = av1_above_block_mode(above_mi) as PREDICTION_MODE;
    let left: PREDICTION_MODE = av1_left_block_mode(left_mi) as PREDICTION_MODE;
    let above_ctx: i32 = intra_mode_context[above as usize];
    let left_ctx: i32 = intra_mode_context[left as usize];
    return ((*tile_ctx).kf_y_cdf[above_ctx as usize][left_ctx as usize]).as_mut_ptr();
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
unsafe extern "C-unwind" fn is_cfl_allowed(xd: *const MACROBLOCKD) -> CFL_ALLOWED_TYPE {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/cfl.h\0" as *const u8 as *const core::ffi::c_char,
            22 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"is_cfl_allowed\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*xd).lossless[(*mbmi).segment_id() as usize] != 0 {
        let ssx: i32 = (*xd).plane[AOM_PLANE_U as usize].subsampling_x;
        let ssy: i32 = (*xd).plane[AOM_PLANE_U as usize].subsampling_y;
        let plane_bsize: i32 = get_plane_block_size(bsize, ssx, ssy) as i32;
        return (plane_bsize == BLOCK_4X4 as i32) as i32 as CFL_ALLOWED_TYPE;
    }
    return (block_size_wide[bsize as usize] as i32 <= 32
        && block_size_high[bsize as usize] as i32 <= 32) as i32 as CFL_ALLOWED_TYPE;
}
#[inline]
unsafe extern "C-unwind" fn store_cfl_required(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
) -> CFL_ALLOWED_TYPE {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    if (*(*cm).seq_params).monochrome != 0 {
        return CFL_DISALLOWED as i32 as CFL_ALLOWED_TYPE;
    }
    if !(*xd).is_chroma_ref {
        return CFL_ALLOWED as i32 as CFL_ALLOWED_TYPE;
    }
    return (is_inter_block(mbmi) == 0 && (*mbmi).uv_mode as i32 == UV_CFL_PRED as i32) as i32
        as CFL_ALLOWED_TYPE;
}
#[inline]
unsafe extern "C-unwind" fn get_relative_dist(oh: *const OrderHintInfo, a: i32, b: i32) -> i32 {
    if (*oh).enable_order_hint == 0 {
        return 0;
    }
    let bits: i32 = (*oh).order_hint_bits_minus_1 + 1;
    if cfg!(debug_assertions) as i32 != 0 && !(bits >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"bits >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.h\0" as *const u8 as *const core::ffi::c_char,
            42 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"get_relative_dist\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(a >= 0 && a < 1 << bits) {
        crate::platform::ferrisma_assert_fail(
            b"a >= 0 && a < (1 << bits)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.h\0" as *const u8 as *const core::ffi::c_char,
            43 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"get_relative_dist\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(b >= 0 && b < 1 << bits) {
        crate::platform::ferrisma_assert_fail(
            b"b >= 0 && b < (1 << bits)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/mvref_common.h\0" as *const u8 as *const core::ffi::c_char,
            44 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"get_relative_dist\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut diff: i32 = a - b;
    let m: i32 = 1 << bits - 1;
    diff = (diff & m - 1) - (diff & m);
    return diff;
}
#[inline]
unsafe extern "C-unwind" fn lower_mv_precision(mv: *mut MV, allow_hp: i32, is_integer: i32) {
    if is_integer != 0 {
        integer_mv_precision(mv);
    } else if allow_hp == 0 {
        if (*mv).row as i32 & 1 != 0 {
            (*mv).row = ((*mv).row as i32 + if (*mv).row as i32 > 0 { -1 } else { 1 }) as i16;
        }
        if (*mv).col as i32 & 1 != 0 {
            (*mv).col = ((*mv).col as i32 + if (*mv).col as i32 > 0 { -1 } else { 1 }) as i16;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn get_uni_comp_ref_idx(rf: *const MV_REFERENCE_FRAME) -> i8 {
    if *rf.offset(1) as i32 <= INTRA_FRAME as i32 {
        return -1 as i8;
    }
    if (*rf.offset(0) as i32) < BWDREF_FRAME as i32 && *rf.offset(1) as i32 >= BWDREF_FRAME as i32 {
        return -1 as i8;
    }
    let mut ref_idx: i8 = 0 as i8;
    while (ref_idx as i32) < TOTAL_UNIDIR_COMP_REFS as i32 {
        if *rf.offset(0) as i32 == comp_ref0(ref_idx as i32) as i32
            && *rf.offset(1) as i32 == comp_ref1(ref_idx as i32) as i32
        {
            return ref_idx;
        }
        ref_idx += 1;
    }
    return -1 as i8;
}
#[inline]
unsafe extern "C-unwind" fn av1_ref_frame_type(rf: *const MV_REFERENCE_FRAME) -> i8 {
    if *rf.offset(1) as i32 > INTRA_FRAME as i32 {
        let uni_comp_ref_idx: i8 = get_uni_comp_ref_idx(rf) as i8;
        if uni_comp_ref_idx as i32 >= 0 {
            if cfg!(debug_assertions) as i32 != 0
                && !((REF_FRAMES as i32
                    + FWD_REFS as i32 * BWD_REFS as i32
                    + uni_comp_ref_idx as i32)
                    < REF_FRAMES as i32
                        + (FWD_REFS as i32 * BWD_REFS as i32 + TOTAL_UNIDIR_COMP_REFS as i32))
            {
                crate::platform::ferrisma_assert_fail(
                    b"(REF_FRAMES + FWD_REFS * BWD_REFS + uni_comp_ref_idx) < MODE_CTX_REF_FRAMES\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/mvref_common.h\0" as *const u8
                        as *const core::ffi::c_char,
                    118 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"av1_ref_frame_type\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return (REF_FRAMES as i32 + FWD_REFS as i32 * BWD_REFS as i32 + uni_comp_ref_idx as i32)
                as i8;
        } else {
            return (REF_FRAMES as i32
                + (*rf.offset(0) as i32 - LAST_FRAME as i32)
                + (*rf.offset(1) as i32 - BWDREF_FRAME as i32) * FWD_REFS as i32)
                as i8;
        }
    }
    return *rf.offset(0);
}
static compound_mode_ctx_map: [[u16; 5]; 3] = [[0, 1, 1, 1, 1], [1, 2, 3, 4, 4], [4, 4, 5, 6, 7]];
#[inline]
unsafe extern "C-unwind" fn av1_mode_context_analyzer(
    mode_context: *const i16,
    rf: *const MV_REFERENCE_FRAME,
) -> i16 {
    let ref_frame: i8 = av1_ref_frame_type(rf) as i8;
    if *rf.offset(1) as i32 <= INTRA_FRAME as i32 {
        return *mode_context.offset(ref_frame as isize);
    }
    let newmv_ctx: i16 = (*mode_context.offset(ref_frame as isize) as i32 & NEWMV_CTX_MASK) as i16;
    let refmv_ctx: i16 =
        (*mode_context.offset(ref_frame as isize) as i32 >> REFMV_OFFSET & REFMV_CTX_MASK) as i16;
    let comp_ctx: i16 =
        compound_mode_ctx_map[(refmv_ctx as i32 >> 1) as usize][(if (newmv_ctx as i32) < 5 - 1 {
            newmv_ctx as i32
        } else {
            5 - 1
        }) as usize] as i16;
    return comp_ctx;
}
#[inline]
unsafe extern "C-unwind" fn av1_drl_ctx(ref_mv_weight: *const u16, ref_idx: i32) -> u8 {
    if *ref_mv_weight.offset(ref_idx as isize) as i32 >= REF_CAT_LEVEL
        && *ref_mv_weight.offset((ref_idx + 1) as isize) as i32 >= REF_CAT_LEVEL
    {
        return 0 as u8;
    }
    if *ref_mv_weight.offset(ref_idx as isize) as i32 >= REF_CAT_LEVEL
        && (*ref_mv_weight.offset((ref_idx + 1) as isize) as i32) < REF_CAT_LEVEL
    {
        return 1 as u8;
    }
    if (*ref_mv_weight.offset(ref_idx as isize) as i32) < REF_CAT_LEVEL
        && (*ref_mv_weight.offset((ref_idx + 1) as isize) as i32) < REF_CAT_LEVEL
    {
        return 2 as u8;
    }
    return 0 as u8;
}
#[inline]
unsafe extern "C-unwind" fn av1_collect_neighbors_ref_counts(xd: *mut MACROBLOCKD) {
    memset(
        &raw mut (*xd).neighbors_ref_counts as *mut [u8; 8] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[u8; 8]>() as usize,
    );
    let ref_counts: *mut u8 = ((*xd).neighbors_ref_counts).as_mut_ptr();
    let above_mbmi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mbmi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let above_in_image: i32 = (*xd).up_available as i32;
    let left_in_image: i32 = (*xd).left_available as i32;
    if above_in_image != 0 && is_inter_block(above_mbmi) != 0 {
        let fresh3 = &raw mut *ref_counts.offset((*above_mbmi).ref_frame[0] as isize);
        *fresh3 = (*fresh3).wrapping_add(1);
        if has_second_ref(above_mbmi) != 0 {
            let fresh4 = &raw mut *ref_counts.offset((*above_mbmi).ref_frame[1] as isize);
            *fresh4 = (*fresh4).wrapping_add(1);
        }
    }
    if left_in_image != 0 && is_inter_block(left_mbmi) != 0 {
        let fresh5 = &raw mut *ref_counts.offset((*left_mbmi).ref_frame[0] as isize);
        *fresh5 = (*fresh5).wrapping_add(1);
        if has_second_ref(left_mbmi) != 0 {
            let fresh6 = &raw mut *ref_counts.offset((*left_mbmi).ref_frame[1] as isize);
            *fresh6 = (*fresh6).wrapping_add(1);
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn av1_find_ref_dv(
    ref_dv: *mut int_mv,
    tile: *const TileInfo,
    mib_size: i32,
    mi_row: i32,
) {
    if mi_row - mib_size < (*tile).mi_row_start {
        (*ref_dv).as_fullmv.row = 0 as i16;
        (*ref_dv).as_fullmv.col = (-MI_SIZE * mib_size - INTRABC_DELAY_PIXELS) as i16;
    } else {
        (*ref_dv).as_fullmv.row = (-MI_SIZE * mib_size) as i16;
        (*ref_dv).as_fullmv.col = 0 as i16;
    }
    convert_fullmv_to_mv(ref_dv);
}
#[inline]
unsafe extern "C-unwind" fn av1_is_dv_valid(
    dv: MV,
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    mib_size_log2: i32,
) -> i32 {
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let bh: i32 = block_size_high[bsize as usize] as i32;
    let SCALE_PX_TO_MV: i32 = 8;
    if dv.row as i32 & SCALE_PX_TO_MV - 1 != 0 || dv.col as i32 & SCALE_PX_TO_MV - 1 != 0 {
        return 0;
    }
    let tile: *const TileInfo = &(*xd).tile;
    let src_top_edge: i32 = mi_row * MI_SIZE * SCALE_PX_TO_MV + dv.row as i32;
    let tile_top_edge: i32 = (*tile).mi_row_start * MI_SIZE * SCALE_PX_TO_MV;
    if src_top_edge < tile_top_edge {
        return 0;
    }
    let src_left_edge: i32 = mi_col * MI_SIZE * SCALE_PX_TO_MV + dv.col as i32;
    let tile_left_edge: i32 = (*tile).mi_col_start * MI_SIZE * SCALE_PX_TO_MV;
    if src_left_edge < tile_left_edge {
        return 0;
    }
    let src_bottom_edge: i32 = (mi_row * MI_SIZE + bh) * SCALE_PX_TO_MV + dv.row as i32;
    let tile_bottom_edge: i32 = (*tile).mi_row_end * MI_SIZE * SCALE_PX_TO_MV;
    if src_bottom_edge > tile_bottom_edge {
        return 0;
    }
    let src_right_edge: i32 = (mi_col * MI_SIZE + bw) * SCALE_PX_TO_MV + dv.col as i32;
    let tile_right_edge: i32 = (*tile).mi_col_end * MI_SIZE * SCALE_PX_TO_MV;
    if src_right_edge > tile_right_edge {
        return 0;
    }
    if (*xd).is_chroma_ref as i32 != 0 && av1_num_planes(cm) > 1 {
        let pd: *const macroblockd_plane =
            &*((*xd).plane).as_ptr().offset(1) as *const macroblockd_plane;
        if bw < 8 && (*pd).subsampling_x != 0 {
            if src_left_edge < tile_left_edge + 4 * SCALE_PX_TO_MV {
                return 0;
            }
        }
        if bh < 8 && (*pd).subsampling_y != 0 {
            if src_top_edge < tile_top_edge + 4 * SCALE_PX_TO_MV {
                return 0;
            }
        }
    }
    let max_mib_size: i32 = 1 << mib_size_log2;
    let active_sb_row: i32 = mi_row >> mib_size_log2;
    let active_sb64_col: i32 = mi_col * MI_SIZE >> 6;
    let sb_size: i32 = max_mib_size * MI_SIZE;
    let src_sb_row: i32 = ((src_bottom_edge >> 3) - 1) / sb_size;
    let src_sb64_col: i32 = (src_right_edge >> 3) - 1 >> 6;
    let total_sb64_per_row: i32 = ((*tile).mi_col_end - (*tile).mi_col_start - 1 >> 4) + 1;
    let active_sb64: i32 = active_sb_row * total_sb64_per_row + active_sb64_col;
    let src_sb64: i32 = src_sb_row * total_sb64_per_row + src_sb64_col;
    if src_sb64 >= active_sb64 - INTRABC_DELAY_SB64 {
        return 0;
    }
    let gradient: i32 = 1 + INTRABC_DELAY_SB64 + (sb_size > 64) as i32;
    let wf_offset: i32 = gradient * (active_sb_row - src_sb_row);
    if src_sb_row > active_sb_row
        || src_sb64_col >= active_sb64_col - INTRABC_DELAY_SB64 + wf_offset
    {
        return 0;
    }
    return 1;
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
unsafe extern "C-unwind" fn av1_get_pred_context_seg_id(xd: *const MACROBLOCKD) -> u8 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let above_sip: i32 = if !above_mi.is_null() {
        (*above_mi).seg_id_predicted() as i32
    } else {
        0
    };
    let left_sip: i32 = if !left_mi.is_null() {
        (*left_mi).seg_id_predicted() as i32
    } else {
        0
    };
    return (above_sip + left_sip) as u8;
}
#[inline]
unsafe extern "C-unwind" fn get_comp_index_context(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
) -> i32 {
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let bck_buf: *const RefCntBuffer = get_ref_frame_buf(cm, (*mbmi).ref_frame[0]);
    let fwd_buf: *const RefCntBuffer = get_ref_frame_buf(cm, (*mbmi).ref_frame[1]);
    let mut bck_frame_index: i32 = 0;
    let mut fwd_frame_index: i32 = 0;
    let cur_frame_index: i32 = (*(*cm).cur_frame).order_hint as i32;
    if !bck_buf.is_null() {
        bck_frame_index = (*bck_buf).order_hint as i32;
    }
    if !fwd_buf.is_null() {
        fwd_frame_index = (*fwd_buf).order_hint as i32;
    }
    let fwd: i32 = abs(get_relative_dist(
        &raw mut (*(*cm).seq_params).order_hint_info,
        fwd_frame_index,
        cur_frame_index,
    ));
    let bck: i32 = abs(get_relative_dist(
        &raw mut (*(*cm).seq_params).order_hint_info,
        cur_frame_index,
        bck_frame_index,
    ));
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let mut above_ctx: i32 = 0;
    let mut left_ctx: i32 = 0;
    let offset: i32 = (fwd == bck) as i32;
    if !above_mi.is_null() {
        if has_second_ref(above_mi) != 0 {
            above_ctx = (*above_mi).compound_idx() as i32;
        } else if (*above_mi).ref_frame[0] as i32 == ALTREF_FRAME as i32 {
            above_ctx = 1;
        }
    }
    if !left_mi.is_null() {
        if has_second_ref(left_mi) != 0 {
            left_ctx = (*left_mi).compound_idx() as i32;
        } else if (*left_mi).ref_frame[0] as i32 == ALTREF_FRAME as i32 {
            left_ctx = 1;
        }
    }
    return above_ctx + left_ctx + 3 * offset;
}
#[inline]
unsafe extern "C-unwind" fn get_comp_group_idx_context(xd: *const MACROBLOCKD) -> i32 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let mut above_ctx: i32 = 0;
    let mut left_ctx: i32 = 0;
    if !above_mi.is_null() {
        if has_second_ref(above_mi) != 0 {
            above_ctx = (*above_mi).comp_group_idx() as i32;
        } else if (*above_mi).ref_frame[0] as i32 == ALTREF_FRAME as i32 {
            above_ctx = 3;
        }
    }
    if !left_mi.is_null() {
        if has_second_ref(left_mi) != 0 {
            left_ctx = (*left_mi).comp_group_idx() as i32;
        } else if (*left_mi).ref_frame[0] as i32 == ALTREF_FRAME as i32 {
            left_ctx = 3;
        }
    }
    return if 5 < above_ctx + left_ctx {
        5
    } else {
        above_ctx + left_ctx
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_get_skip_mode_context(xd: *const MACROBLOCKD) -> i32 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let above_skip_mode: i32 = if !above_mi.is_null() {
        (*above_mi).skip_mode() as i32
    } else {
        0
    };
    let left_skip_mode: i32 = if !left_mi.is_null() {
        (*left_mi).skip_mode() as i32
    } else {
        0
    };
    return above_skip_mode + left_skip_mode;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_skip_txfm_context(xd: *const MACROBLOCKD) -> i32 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let above_skip_txfm: i32 = if !above_mi.is_null() {
        (*above_mi).skip_txfm as i32
    } else {
        0
    };
    let left_skip_txfm: i32 = if !left_mi.is_null() {
        (*left_mi).skip_txfm as i32
    } else {
        0
    };
    return above_skip_txfm + left_skip_txfm;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_palette_bsize_ctx(bsize: BLOCK_SIZE) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/pred_common.h\0" as *const u8 as *const core::ffi::c_char,
            193 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"av1_get_palette_bsize_ctx\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return num_pels_log2_lookup[bsize as usize] as i32
        - num_pels_log2_lookup[BLOCK_8X8 as i32 as usize] as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_palette_mode_ctx(xd: *const MACROBLOCKD) -> i32 {
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let mut ctx: i32 = 0;
    if !above_mi.is_null() {
        ctx += ((*above_mi).palette_mode_info.palette_size[0] as i32 > 0) as i32;
    }
    if !left_mi.is_null() {
        ctx += ((*left_mi).palette_mode_info.palette_size[0] as i32 > 0) as i32;
    }
    return ctx;
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_uni_comp_ref_p(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_uni_comp_ref_p(xd) as i32;
    return ((*(*xd).tile_ctx).uni_comp_ref_cdf[pred_context as usize][0]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_uni_comp_ref_p1(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_uni_comp_ref_p1(xd) as i32;
    return ((*(*xd).tile_ctx).uni_comp_ref_cdf[pred_context as usize][1]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_uni_comp_ref_p2(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_uni_comp_ref_p2(xd) as i32;
    return ((*(*xd).tile_ctx).uni_comp_ref_cdf[pred_context as usize][2]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_ref_p(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_comp_ref_p(xd) as i32;
    return ((*(*xd).tile_ctx).comp_ref_cdf[pred_context as usize][0]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_ref_p1(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_comp_ref_p1(xd) as i32;
    return ((*(*xd).tile_ctx).comp_ref_cdf[pred_context as usize][1]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_ref_p2(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_comp_ref_p2(xd) as i32;
    return ((*(*xd).tile_ctx).comp_ref_cdf[pred_context as usize][2]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_bwdref_p(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_comp_bwdref_p(xd) as i32;
    return ((*(*xd).tile_ctx).comp_bwdref_cdf[pred_context as usize][0]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_comp_bwdref_p1(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    let pred_context: i32 = av1_get_pred_context_comp_bwdref_p1(xd) as i32;
    return ((*(*xd).tile_ctx).comp_bwdref_cdf[pred_context as usize][1]).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p1(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).single_ref_cdf[av1_get_pred_context_single_ref_p1(xd) as usize][0])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p2(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).single_ref_cdf[av1_get_pred_context_single_ref_p2(xd) as usize][1])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p3(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).single_ref_cdf[av1_get_pred_context_single_ref_p3(xd) as usize][2])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p4(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).single_ref_cdf[av1_get_pred_context_single_ref_p4(xd) as usize][3])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p5(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).single_ref_cdf[av1_get_pred_context_single_ref_p5(xd) as usize][4])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_pred_cdf_single_ref_p6(
    xd: *const MACROBLOCKD,
) -> *mut aom_cdf_prob {
    return ((*(*xd).tile_ctx).single_ref_cdf[av1_get_pred_context_single_ref_p6(xd) as usize][5])
        .as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn is_interinter_compound_used(
    type_0: COMPOUND_TYPE,
    sb_type: BLOCK_SIZE,
) -> i32 {
    let comp_allowed: i32 = is_comp_ref_allowed(sb_type) as i32;
    match type_0 as i32 {
        0 | 1 | 3 => return comp_allowed,
        2 => {
            return (comp_allowed != 0 && av1_wedge_params_lookup[sb_type as usize].wedge_types > 0)
                as i32;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/reconinter.h\0" as *const u8
                        as *const core::ffi::c_char,
                    313 as u32,
                    (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                        *b"is_interinter_compound_used\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return 0;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn is_any_masked_compound_used(sb_type: BLOCK_SIZE) -> i32 {
    let mut comp_type: COMPOUND_TYPE = 0;
    let mut i: i32 = 0;
    if is_comp_ref_allowed(sb_type) == 0 {
        return 0;
    }
    i = 0;
    while i < COMPOUND_TYPES as i32 {
        comp_type = i as COMPOUND_TYPE;
        if is_masked_compound_type(comp_type) != 0
            && is_interinter_compound_used(comp_type, sb_type) != 0
        {
            return 1;
        }
        i += 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn av1_is_wedge_used(sb_type: BLOCK_SIZE) -> i32 {
    return (av1_wedge_params_lookup[sb_type as usize].wedge_types > 0) as i32;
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
extern "C-unwind" fn av1_is_directional_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 >= V_PRED as i32 && mode as i32 <= D67_PRED as i32) as i32;
}
#[inline]
extern "C-unwind" fn av1_use_angle_delta(bsize: BLOCK_SIZE) -> i32 {
    return (bsize as i32 >= BLOCK_8X8 as i32) as i32;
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
#[inline]
unsafe extern "C-unwind" fn av1_filter_intra_allowed(
    cm: *const AV1_COMMON,
    mbmi: *const MB_MODE_INFO,
) -> i32 {
    return ((*mbmi).mode as i32 == DC_PRED as i32
        && (*mbmi).palette_mode_info.palette_size[0] as i32 == 0
        && av1_filter_intra_allowed_bsize(cm, (*mbmi).bsize) != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn aom_read_(r: *mut aom_reader, prob: i32) -> i32 {
    let p: i32 = 0x7fffff - (prob << 15) + prob >> 8;
    let bit: i32 = od_ec_decode_bool_q15(&raw mut (*r).ec, p as u32);
    return bit;
}
#[inline]
unsafe extern "C-unwind" fn aom_read_bit_(r: *mut aom_reader) -> i32 {
    let mut ret: i32 = 0;
    ret = aom_read_(r, 128);
    return ret;
}
#[inline]
unsafe extern "C-unwind" fn aom_read_literal_(r: *mut aom_reader, bits: i32) -> i32 {
    let mut literal: i32 = 0;
    let mut bit: i32 = 0;
    bit = bits - 1;
    while bit >= 0 {
        literal |= aom_read_bit_(r) << bit;
        bit -= 1;
    }
    return literal;
}
#[inline]
unsafe extern "C-unwind" fn aom_read_cdf_(
    r: *mut aom_reader,
    cdf: *const aom_cdf_prob,
    nsymbs: i32,
) -> i32 {
    let mut symb: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && cdf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"cdf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/bitreader.h\0" as *const u8 as *const core::ffi::c_char,
            171 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"aom_read_cdf_\0"))
                .as_ptr(),
        );
    } else {
    };
    symb = od_ec_decode_cdf_q15(&raw mut (*r).ec, cdf as *const u16, nsymbs);
    return symb;
}
#[inline]
unsafe extern "C-unwind" fn aom_read_symbol_(
    r: *mut aom_reader,
    cdf: *mut aom_cdf_prob,
    nsymbs: i32,
) -> i32 {
    let mut ret: i32 = 0;
    ret = aom_read_cdf_(r, cdf, nsymbs);
    if (*r).allow_update_cdf != 0 {
        update_cdf(cdf, ret as i8, nsymbs);
    }
    return ret;
}
unsafe extern "C-unwind" fn read_intra_mode(
    r: *mut aom_reader,
    cdf: *mut aom_cdf_prob,
) -> PREDICTION_MODE {
    return aom_read_symbol_(r, cdf, INTRA_MODES as i32) as PREDICTION_MODE;
}
unsafe extern "C-unwind" fn read_cdef(
    cm: *mut AV1_COMMON,
    r: *mut aom_reader,
    xd: *mut MACROBLOCKD,
) {
    let skip_txfm: i32 = (**((*xd).mi).offset(0)).skip_txfm as i32;
    if (*cm).features.coded_lossless {
        return;
    }
    if (*cm).features.allow_intrabc {
        if cfg!(debug_assertions) as i32 != 0 && !((*cm).cdef_info.cdef_bits == 0) {
            crate::platform::ferrisma_assert_fail(
                b"cm->cdef_info.cdef_bits == 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8 as *const core::ffi::c_char,
                44 as u32,
                (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"read_cdef\0"))
                    .as_ptr(),
            );
        } else {
        };
        return;
    }
    let sb_mask: i32 = (*(*cm).seq_params).mib_size - 1;
    let mi_row_in_sb: i32 = (*xd).mi_row & sb_mask;
    let mi_col_in_sb: i32 = (*xd).mi_col & sb_mask;
    if mi_row_in_sb == 0 && mi_col_in_sb == 0 {
        (*xd).cdef_transmitted[3] = 0 != 0;
        (*xd).cdef_transmitted[2] = (*xd).cdef_transmitted[3];
        (*xd).cdef_transmitted[1] = (*xd).cdef_transmitted[2];
        (*xd).cdef_transmitted[0] = (*xd).cdef_transmitted[1];
    }
    let cdef_size: i32 = 1 << 6 - MI_SIZE_LOG2;
    let index_mask: i32 = cdef_size;
    let cdef_unit_row_in_sb: i32 = ((*xd).mi_row & index_mask != 0) as i32;
    let cdef_unit_col_in_sb: i32 = ((*xd).mi_col & index_mask != 0) as i32;
    let index: i32 = if (*(*cm).seq_params).sb_size as i32 == BLOCK_128X128 as i32 {
        cdef_unit_col_in_sb + 2 * cdef_unit_row_in_sb
    } else {
        0
    };
    if !(*xd).cdef_transmitted[index as usize] && skip_txfm == 0 {
        let first_block_mask: i32 = !(cdef_size - 1);
        let mi_params: *mut CommonModeInfoParams = &raw mut (*cm).mi_params;
        let grid_idx: i32 = get_mi_grid_idx(
            mi_params,
            (*xd).mi_row & first_block_mask,
            (*xd).mi_col & first_block_mask,
        ) as i32;
        let mbmi: *mut MB_MODE_INFO = *((*mi_params).mi_grid_base).offset(grid_idx as isize);
        (*mbmi).set_cdef_strength(aom_read_literal_(r, (*cm).cdef_info.cdef_bits) as i8 as i8);
        (*xd).cdef_transmitted[index as usize] = 1 != 0;
    }
}
unsafe extern "C-unwind" fn read_delta_qindex(
    cm: *mut AV1_COMMON,
    xd: *const MACROBLOCKD,
    r: *mut aom_reader,
    mbmi: *mut MB_MODE_INFO,
) -> i32 {
    let mut sign: i32 = 0;
    let mut abs_0: i32 = 0;
    let mut reduced_delta_qindex: i32 = 0;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let b_col: i32 = (*xd).mi_col & (*(*cm).seq_params).mib_size - 1;
    let b_row: i32 = (*xd).mi_row & (*(*cm).seq_params).mib_size - 1;
    let read_delta_q_flag: i32 = (b_col == 0 && b_row == 0) as i32;
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    if (bsize as i32 != (*(*cm).seq_params).sb_size as i32 || (*mbmi).skip_txfm as i32 == 0)
        && read_delta_q_flag != 0
    {
        abs_0 = aom_read_symbol_(r, ((*ec_ctx).delta_q_cdf).as_mut_ptr(), 3 + 1);
        let smallval: i32 = (abs_0 < DELTA_Q_SMALL) as i32;
        if smallval == 0 {
            let rem_bits: i32 = aom_read_literal_(r, 3) as i32 + 1;
            let thr: i32 = (1 << rem_bits) + 1;
            abs_0 = aom_read_literal_(r, rem_bits) + thr;
        }
        if abs_0 != 0 {
            sign = aom_read_bit_(r);
        } else {
            sign = 1;
        }
        reduced_delta_qindex = if sign != 0 { -abs_0 } else { abs_0 };
    }
    return reduced_delta_qindex;
}
unsafe extern "C-unwind" fn read_delta_lflevel(
    cm: *const AV1_COMMON,
    r: *mut aom_reader,
    cdf: *mut aom_cdf_prob,
    mbmi: *const MB_MODE_INFO,
    mi_col: i32,
    mi_row: i32,
) -> i32 {
    let mut reduced_delta_lflevel: i32 = 0;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let b_col: i32 = mi_col & (*(*cm).seq_params).mib_size - 1;
    let b_row: i32 = mi_row & (*(*cm).seq_params).mib_size - 1;
    let read_delta_lf_flag: i32 = (b_col == 0 && b_row == 0) as i32;
    if (bsize as i32 != (*(*cm).seq_params).sb_size as i32 || (*mbmi).skip_txfm as i32 == 0)
        && read_delta_lf_flag != 0
    {
        let mut abs_0: i32 = aom_read_symbol_(r, cdf, 3 + 1);
        let smallval: i32 = (abs_0 < DELTA_LF_SMALL) as i32;
        if smallval == 0 {
            let rem_bits: i32 = aom_read_literal_(r, 3) as i32 + 1;
            let thr: i32 = (1 << rem_bits) + 1;
            abs_0 = aom_read_literal_(r, rem_bits) + thr;
        }
        let sign: i32 = if abs_0 != 0 {
            aom_read_bit_(r) as i32
        } else {
            1
        };
        reduced_delta_lflevel = if sign != 0 { -abs_0 } else { abs_0 };
    }
    return reduced_delta_lflevel;
}
unsafe extern "C-unwind" fn read_intra_mode_uv(
    ec_ctx: *mut FRAME_CONTEXT,
    r: *mut aom_reader,
    cfl_allowed: CFL_ALLOWED_TYPE,
    y_mode: PREDICTION_MODE,
) -> UV_PREDICTION_MODE {
    let uv_mode: UV_PREDICTION_MODE = aom_read_symbol_(
        r,
        ((*ec_ctx).uv_mode_cdf[cfl_allowed as usize][y_mode as usize]).as_mut_ptr(),
        UV_INTRA_MODES as i32 - (cfl_allowed == 0) as i32,
    ) as UV_PREDICTION_MODE;
    return uv_mode;
}
unsafe extern "C-unwind" fn read_cfl_alphas(
    ec_ctx: *mut FRAME_CONTEXT,
    r: *mut aom_reader,
    signs_out: *mut i8,
) -> u8 {
    let joint_sign: i8 = aom_read_symbol_(
        r,
        ((*ec_ctx).cfl_sign_cdf).as_mut_ptr(),
        CFL_SIGNS as i32 * CFL_SIGNS as i32 - 1,
    ) as i8;
    let mut idx: u8 = 0 as u8;
    if (joint_sign as i32 + 1) * 11 >> 5 != CFL_SIGN_ZERO as i32 {
        let cdf_u: *mut aom_cdf_prob = ((*ec_ctx).cfl_alpha_cdf
            [(joint_sign as i32 + 1 - CFL_SIGNS as i32) as usize])
            .as_mut_ptr();
        idx = ((aom_read_symbol_(r, cdf_u, 1 << 4) as u8 as i32) << CFL_ALPHABET_SIZE_LOG2) as u8;
    }
    if joint_sign as i32 + 1 - CFL_SIGNS as i32 * ((joint_sign as i32 + 1) * 11 >> 5)
        != CFL_SIGN_ZERO as i32
    {
        let cdf_v: *mut aom_cdf_prob = ((*ec_ctx).cfl_alpha_cdf[((joint_sign as i32 + 1
            - CFL_SIGNS as i32 * ((joint_sign as i32 + 1) * 11 >> 5))
            * CFL_SIGNS as i32
            + ((joint_sign as i32 + 1) * 11 >> 5)
            - CFL_SIGNS as i32)
            as usize])
            .as_mut_ptr();
        idx = (idx as i32 + aom_read_symbol_(r, cdf_v, 1 << 4) as u8 as i32) as u8;
    }
    *signs_out = joint_sign;
    return idx;
}
unsafe extern "C-unwind" fn read_interintra_mode(
    xd: *mut MACROBLOCKD,
    r: *mut aom_reader,
    size_group: i32,
) -> INTERINTRA_MODE {
    let ii_mode: INTERINTRA_MODE = aom_read_symbol_(
        r,
        ((*(*xd).tile_ctx).interintra_mode_cdf[size_group as usize]).as_mut_ptr(),
        INTERINTRA_MODES as i32,
    ) as INTERINTRA_MODE;
    return ii_mode;
}
unsafe extern "C-unwind" fn read_inter_mode(
    ec_ctx: *mut FRAME_CONTEXT,
    r: *mut aom_reader,
    ctx: i16,
) -> PREDICTION_MODE {
    let mut mode_ctx: i16 = (ctx as i32 & NEWMV_CTX_MASK) as i16;
    let mut is_newmv: i32 = 0;
    let mut is_zeromv: i32 = 0;
    let mut is_refmv: i32 = 0;
    is_newmv =
        (aom_read_symbol_(r, ((*ec_ctx).newmv_cdf[mode_ctx as usize]).as_mut_ptr(), 2) == 0) as i32;
    if is_newmv != 0 {
        return NEWMV as i32 as PREDICTION_MODE;
    }
    mode_ctx = (ctx as i32 >> GLOBALMV_OFFSET & GLOBALMV_CTX_MASK) as i16;
    is_zeromv = (aom_read_symbol_(r, ((*ec_ctx).zeromv_cdf[mode_ctx as usize]).as_mut_ptr(), 2)
        == 0) as i32;
    if is_zeromv != 0 {
        return GLOBALMV as i32 as PREDICTION_MODE;
    }
    mode_ctx = (ctx as i32 >> REFMV_OFFSET & REFMV_CTX_MASK) as i16;
    is_refmv =
        (aom_read_symbol_(r, ((*ec_ctx).refmv_cdf[mode_ctx as usize]).as_mut_ptr(), 2) == 0) as i32;
    if is_refmv != 0 {
        return NEARESTMV as i32 as PREDICTION_MODE;
    } else {
        return NEARMV as i32 as PREDICTION_MODE;
    };
}
unsafe extern "C-unwind" fn read_drl_idx(
    ec_ctx: *mut FRAME_CONTEXT,
    dcb: *mut DecoderCodingBlock,
    mbmi: *mut MB_MODE_INFO,
    r: *mut aom_reader,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    let ref_frame_type: u8 = av1_ref_frame_type(((*mbmi).ref_frame).as_mut_ptr()) as u8;
    (*mbmi).set_ref_mv_idx(0 as u8 as u8);
    if (*mbmi).mode as i32 == NEWMV as i32 || (*mbmi).mode as i32 == NEW_NEWMV as i32 {
        let mut idx: i32 = 0;
        while idx < 2 {
            if (*dcb).ref_mv_count[ref_frame_type as usize] as i32 > idx + 1 {
                let drl_ctx: u8 =
                    av1_drl_ctx(((*xd).weight[ref_frame_type as usize]).as_mut_ptr(), idx);
                let drl_idx: i32 =
                    aom_read_symbol_(r, ((*ec_ctx).drl_cdf[drl_ctx as usize]).as_mut_ptr(), 2);
                (*mbmi).set_ref_mv_idx((idx + drl_idx) as u8 as u8);
                if drl_idx == 0 {
                    return;
                }
            }
            idx += 1;
        }
    }
    if have_nearmv_in_inter_mode((*mbmi).mode) != 0 {
        let mut idx_0: i32 = 1;
        while idx_0 < 3 {
            if (*dcb).ref_mv_count[ref_frame_type as usize] as i32 > idx_0 + 1 {
                let drl_ctx_0: u8 =
                    av1_drl_ctx(((*xd).weight[ref_frame_type as usize]).as_mut_ptr(), idx_0);
                let drl_idx_0: i32 =
                    aom_read_symbol_(r, ((*ec_ctx).drl_cdf[drl_ctx_0 as usize]).as_mut_ptr(), 2);
                (*mbmi).set_ref_mv_idx((idx_0 + drl_idx_0 - 1) as u8 as u8);
                if drl_idx_0 == 0 {
                    return;
                }
            }
            idx_0 += 1;
        }
    }
}
unsafe extern "C-unwind" fn read_motion_mode(
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    mbmi: *mut MB_MODE_INFO,
    r: *mut aom_reader,
) -> MOTION_MODE {
    if (*cm).features.switchable_motion_mode as i32 == 0 {
        return SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    }
    if (*mbmi).skip_mode() != 0 {
        return SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    }
    let last_motion_mode_allowed: MOTION_MODE = motion_mode_allowed(
        (*xd).global_motion,
        xd,
        mbmi,
        (*cm).features.allow_warped_motion as i32,
    ) as MOTION_MODE;
    let mut motion_mode: i32 = 0;
    if last_motion_mode_allowed as i32 == SIMPLE_TRANSLATION as i32 {
        return SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    }
    if last_motion_mode_allowed as i32 == OBMC_CAUSAL as i32 {
        motion_mode = aom_read_symbol_(
            r,
            ((*(*xd).tile_ctx).obmc_cdf[(*mbmi).bsize as usize]).as_mut_ptr(),
            2,
        );
        return (SIMPLE_TRANSLATION as i32 + motion_mode) as MOTION_MODE;
    } else {
        motion_mode = aom_read_symbol_(
            r,
            ((*(*xd).tile_ctx).motion_mode_cdf[(*mbmi).bsize as usize]).as_mut_ptr(),
            MOTION_MODES as i32,
        );
        return (SIMPLE_TRANSLATION as i32 + motion_mode) as MOTION_MODE;
    };
}
unsafe extern "C-unwind" fn read_inter_compound_mode(
    xd: *mut MACROBLOCKD,
    r: *mut aom_reader,
    ctx: i16,
) -> PREDICTION_MODE {
    let mode: i32 = aom_read_symbol_(
        r,
        ((*(*xd).tile_ctx).inter_compound_mode_cdf[ctx as usize]).as_mut_ptr(),
        1 + NEW_NEWMV as i32 - NEAREST_NEARESTMV as i32,
    ) as i32;
    if cfg!(debug_assertions) as i32 != 0
        && is_inter_compound_mode((NEAREST_NEARESTMV as i32 + mode) as PREDICTION_MODE) == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"is_inter_compound_mode(NEAREST_NEARESTMV + mode)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8 as *const core::ffi::c_char,
            254 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"read_inter_compound_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return (NEAREST_NEARESTMV as i32 + mode) as PREDICTION_MODE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_neg_deinterleave")]
pub extern "C-unwind" fn av1_neg_deinterleave(diff: i32, ref_0: i32, max: i32) -> i32 {
    if ref_0 == 0 {
        return diff;
    }
    if ref_0 >= max - 1 {
        return max - diff - 1;
    }
    if 2 * ref_0 < max {
        if diff <= 2 * ref_0 {
            if diff & 1 != 0 {
                return ref_0 + (diff + 1 >> 1);
            } else {
                return ref_0 - (diff >> 1);
            }
        }
        return diff;
    } else {
        if diff <= 2 * (max - ref_0 - 1) {
            if diff & 1 != 0 {
                return ref_0 + (diff + 1 >> 1);
            } else {
                return ref_0 - (diff >> 1);
            }
        }
        return max - (diff + 1);
    };
}
unsafe extern "C-unwind" fn read_segment_id(
    cm: *mut AV1_COMMON,
    xd: *const MACROBLOCKD,
    r: *mut aom_reader,
    skip: i32,
) -> i32 {
    let mut cdf_num: i32 = 0;
    let pred: u8 = av1_get_spatial_seg_pred(cm, xd, &raw mut cdf_num, 0) as u8;
    if skip != 0 {
        return pred as i32;
    }
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    let seg: *mut segmentation = &raw mut (*cm).seg;
    let segp: *mut segmentation_probs = &raw mut (*ec_ctx).seg;
    let pred_cdf: *mut aom_cdf_prob = ((*segp).spatial_pred_seg_cdf[cdf_num as usize]).as_mut_ptr();
    let coded_id: i32 = aom_read_symbol_(r, pred_cdf, 8) as i32;
    let segment_id: i32 =
        av1_neg_deinterleave(coded_id, pred as i32, (*seg).last_active_segid + 1) as i32;
    if segment_id < 0 || segment_id > (*seg).last_active_segid {
        aom_internal_error(
            (*xd).error_info as *mut aom_internal_error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Corrupted segment_ids\0" as *const u8 as *const core::ffi::c_char,
        );
    }
    return segment_id;
}
unsafe extern "C-unwind" fn dec_get_segment_id(
    cm: *const AV1_COMMON,
    segment_ids: *const u8,
    mi_offset: i32,
    x_mis: i32,
    y_mis: i32,
) -> i32 {
    let mut segment_id: i32 = i32::MAX;
    let mut y: i32 = 0;
    while y < y_mis {
        let mut x: i32 = 0;
        while x < x_mis {
            segment_id = if segment_id
                < *segment_ids.offset((mi_offset + y * (*cm).mi_params.mi_cols + x) as isize) as i32
            {
                segment_id
            } else {
                *segment_ids.offset((mi_offset + y * (*cm).mi_params.mi_cols + x) as isize) as i32
            };
            x += 1;
        }
        y += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(segment_id >= 0 && segment_id < 8) {
        crate::platform::ferrisma_assert_fail(
            b"segment_id >= 0 && segment_id < MAX_SEGMENTS\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8 as *const core::ffi::c_char,
            310 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"dec_get_segment_id\0"))
                .as_ptr(),
        );
    } else {
    };
    return segment_id;
}
unsafe extern "C-unwind" fn read_intra_segment_id(
    cm: *mut AV1_COMMON,
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    r: *mut aom_reader,
    skip: i32,
) -> i32 {
    let seg: *mut segmentation = &raw mut (*cm).seg;
    if (*seg).enabled == 0 {
        return 0;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !((*seg).update_map as i32 != 0 && (*seg).temporal_update == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"seg->update_map && !seg->temporal_update\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8 as *const core::ffi::c_char,
            319 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"read_intra_segment_id\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mi_stride: i32 = (*cm).mi_params.mi_cols;
    let mi_offset: i32 = mi_row * mi_stride + mi_col;
    let bw: i32 = mi_size_wide[bsize as usize] as i32;
    let bh: i32 = mi_size_high[bsize as usize] as i32;
    let x_mis: i32 = if (*mi_params).mi_cols - mi_col < bw {
        (*mi_params).mi_cols - mi_col
    } else {
        bw
    };
    let y_mis: i32 = if (*mi_params).mi_rows - mi_row < bh {
        (*mi_params).mi_rows - mi_row
    } else {
        bh
    };
    let segment_id: i32 = read_segment_id(cm, xd, r, skip) as i32;
    set_segment_id(
        (*(*cm).cur_frame).seg_map,
        mi_offset,
        x_mis,
        y_mis,
        mi_stride,
        segment_id as u8,
    );
    return segment_id;
}
unsafe extern "C-unwind" fn copy_segment_id(
    mi_params: *const CommonModeInfoParams,
    last_segment_ids: *const u8,
    current_segment_ids: *mut u8,
    mi_offset: i32,
    x_mis: i32,
    y_mis: i32,
) {
    let stride: i32 = (*mi_params).mi_cols;
    if !last_segment_ids.is_null() {
        if cfg!(debug_assertions) as i32 != 0
            && !(last_segment_ids != current_segment_ids as *const u8)
        {
            crate::platform::ferrisma_assert_fail(
                b"last_segment_ids != current_segment_ids\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8 as *const core::ffi::c_char,
                342 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"copy_segment_id\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let mut y: i32 = 0;
        while y < y_mis {
            memcpy(
                &raw mut *current_segment_ids.offset((mi_offset + y * stride) as isize) as *mut u8
                    as *mut core::ffi::c_void,
                &*last_segment_ids.offset((mi_offset + y * stride) as isize) as *const u8
                    as *const core::ffi::c_void,
                (::core::mem::size_of::<u8>() as usize).wrapping_mul(x_mis as usize),
            );
            y += 1;
        }
    } else {
        let mut y_0: i32 = 0;
        while y_0 < y_mis {
            memset(
                &raw mut *current_segment_ids.offset((mi_offset + y_0 * stride) as isize) as *mut u8
                    as *mut core::ffi::c_void,
                0,
                (::core::mem::size_of::<u8>() as usize).wrapping_mul(x_mis as usize),
            );
            y_0 += 1;
        }
    };
}
unsafe extern "C-unwind" fn get_predicted_segment_id(
    cm: *mut AV1_COMMON,
    mi_offset: i32,
    x_mis: i32,
    y_mis: i32,
) -> i32 {
    return if !((*cm).last_frame_seg_map).is_null() {
        dec_get_segment_id(cm, (*cm).last_frame_seg_map, mi_offset, x_mis, y_mis)
    } else {
        0
    };
}
unsafe extern "C-unwind" fn read_inter_segment_id(
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    preskip: i32,
    r: *mut aom_reader,
) -> i32 {
    let seg: *mut segmentation = &raw mut (*cm).seg;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mi_offset: i32 = mi_row * (*mi_params).mi_cols + mi_col;
    let bw: i32 = mi_size_wide[(*mbmi).bsize as usize] as i32;
    let bh: i32 = mi_size_high[(*mbmi).bsize as usize] as i32;
    let x_mis: i32 = if (*mi_params).mi_cols - mi_col < bw {
        (*mi_params).mi_cols - mi_col
    } else {
        bw
    };
    let y_mis: i32 = if (*mi_params).mi_rows - mi_row < bh {
        (*mi_params).mi_rows - mi_row
    } else {
        bh
    };
    if (*seg).enabled == 0 {
        return 0;
    }
    if (*seg).update_map == 0 {
        copy_segment_id(
            mi_params,
            (*cm).last_frame_seg_map,
            (*(*cm).cur_frame).seg_map,
            mi_offset,
            x_mis,
            y_mis,
        );
        return get_predicted_segment_id(cm, mi_offset, x_mis, y_mis);
    }
    let mut segment_id: u8 = 0;
    let mi_stride: i32 = (*cm).mi_params.mi_cols;
    if preskip != 0 {
        if (*seg).segid_preskip == 0 {
            return 0;
        }
    } else if (*mbmi).skip_txfm != 0 {
        if (*seg).temporal_update != 0 {
            (*mbmi).set_seg_id_predicted(0 as u8 as u8);
        }
        segment_id = read_segment_id(cm, xd, r, 1) as u8;
        set_segment_id(
            (*(*cm).cur_frame).seg_map,
            mi_offset,
            x_mis,
            y_mis,
            mi_stride,
            segment_id,
        );
        return segment_id as i32;
    }
    if (*seg).temporal_update != 0 {
        let ctx: u8 = av1_get_pred_context_seg_id(xd) as u8;
        let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
        let segp: *mut segmentation_probs = &raw mut (*ec_ctx).seg;
        let pred_cdf: *mut aom_cdf_prob = ((*segp).pred_cdf[ctx as usize]).as_mut_ptr();
        (*mbmi).set_seg_id_predicted(aom_read_symbol_(r, pred_cdf, 2) as u8 as u8);
        if (*mbmi).seg_id_predicted() != 0 {
            segment_id = get_predicted_segment_id(cm, mi_offset, x_mis, y_mis) as u8;
        } else {
            segment_id = read_segment_id(cm, xd, r, 0) as u8;
        }
    } else {
        segment_id = read_segment_id(cm, xd, r, 0) as u8;
    }
    set_segment_id(
        (*(*cm).cur_frame).seg_map,
        mi_offset,
        x_mis,
        y_mis,
        mi_stride,
        segment_id,
    );
    return segment_id as i32;
}
unsafe extern "C-unwind" fn read_skip_mode(
    cm: *mut AV1_COMMON,
    xd: *const MACROBLOCKD,
    segment_id: i32,
    r: *mut aom_reader,
) -> i32 {
    if (*cm).current_frame.skip_mode_info.skip_mode_flag == 0 {
        return 0;
    }
    if segfeature_active(
        &raw mut (*cm).seg,
        segment_id as u8,
        SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
    ) != 0
    {
        return 0;
    }
    if is_comp_ref_allowed((**((*xd).mi).offset(0)).bsize) == 0 {
        return 0;
    }
    if segfeature_active(
        &raw mut (*cm).seg,
        segment_id as u8,
        SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
    ) != 0
        || segfeature_active(
            &raw mut (*cm).seg,
            segment_id as u8,
            SEG_LVL_GLOBALMV as i32 as SEG_LVL_FEATURES,
        ) != 0
    {
        return 0;
    }
    let ctx: i32 = av1_get_skip_mode_context(xd) as i32;
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    let skip_mode: i32 =
        aom_read_symbol_(r, ((*ec_ctx).skip_mode_cdfs[ctx as usize]).as_mut_ptr(), 2) as i32;
    return skip_mode;
}
unsafe extern "C-unwind" fn read_skip_txfm(
    cm: *mut AV1_COMMON,
    xd: *const MACROBLOCKD,
    segment_id: i32,
    r: *mut aom_reader,
) -> i32 {
    if segfeature_active(
        &raw mut (*cm).seg,
        segment_id as u8,
        SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
    ) != 0
    {
        return 1;
    } else {
        let ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
        let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
        let skip_txfm: i32 =
            aom_read_symbol_(r, ((*ec_ctx).skip_txfm_cdfs[ctx as usize]).as_mut_ptr(), 2) as i32;
        return skip_txfm;
    };
}
unsafe extern "C-unwind" fn merge_colors(
    colors: *mut u16,
    cached_colors: *mut u16,
    n_colors: i32,
    n_cached_colors: i32,
) {
    if n_cached_colors == 0 {
        return;
    }
    let mut cache_idx: i32 = 0;
    let mut trans_idx: i32 = n_cached_colors;
    let mut i: i32 = 0;
    while i < n_colors {
        if cache_idx < n_cached_colors
            && (trans_idx >= n_colors
                || *cached_colors.offset(cache_idx as isize) as i32
                    <= *colors.offset(trans_idx as isize) as i32)
        {
            let fresh9 = cache_idx;
            cache_idx = cache_idx + 1;
            *colors.offset(i as isize) = *cached_colors.offset(fresh9 as isize);
        } else {
            if cfg!(debug_assertions) as i32 != 0 && !(trans_idx < n_colors) {
                crate::platform::ferrisma_assert_fail(
                    b"trans_idx < n_colors\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8
                        as *const core::ffi::c_char,
                    472 as u32,
                    (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                        *b"merge_colors\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let fresh10 = trans_idx;
            trans_idx = trans_idx + 1;
            *colors.offset(i as isize) = *colors.offset(fresh10 as isize);
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn read_palette_colors_y(
    xd: *mut MACROBLOCKD,
    bit_depth: i32,
    pmi: *mut PALETTE_MODE_INFO,
    r: *mut aom_reader,
) {
    let mut color_cache: [u16; 16] = [0; 16];
    let mut cached_colors: [u16; 8] = [0; 8];
    let n_cache: i32 = av1_get_palette_cache(xd, 0, color_cache.as_mut_ptr()) as i32;
    let n: i32 = (*pmi).palette_size[0] as i32;
    let mut idx: i32 = 0;
    let mut i: i32 = 0;
    while i < n_cache && idx < n {
        if aom_read_bit_(r) != 0 {
            let fresh11 = idx;
            idx = idx + 1;
            cached_colors[fresh11 as usize] = color_cache[i as usize];
        }
        i += 1;
    }
    if idx < n {
        let n_cached_colors: i32 = idx;
        let fresh12 = idx;
        idx = idx + 1;
        (*pmi).palette_colors[fresh12 as usize] = aom_read_literal_(r, bit_depth) as u16;
        if idx < n {
            let min_bits: i32 = bit_depth - 3;
            let mut bits: i32 = min_bits + aom_read_literal_(r, 2);
            let mut range: i32 =
                (1 << bit_depth) - (*pmi).palette_colors[(idx - 1) as usize] as i32 - 1;
            while idx < n {
                if cfg!(debug_assertions) as i32 != 0 && !(range >= 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"range >= 0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8
                            as *const core::ffi::c_char,
                        495 as u32,
                        (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                            *b"read_palette_colors_y\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                let delta: i32 = aom_read_literal_(r, bits) as i32 + 1;
                (*pmi).palette_colors[idx as usize] = clamp(
                    (*pmi).palette_colors[(idx - 1) as usize] as i32 + delta,
                    0,
                    (1 << bit_depth) - 1,
                ) as u16;
                range -= (*pmi).palette_colors[idx as usize] as i32
                    - (*pmi).palette_colors[(idx - 1) as usize] as i32;
                bits = if bits < aom_ceil_log2(range) {
                    bits
                } else {
                    aom_ceil_log2(range)
                };
                idx += 1;
            }
        }
        merge_colors(
            ((*pmi).palette_colors).as_mut_ptr(),
            cached_colors.as_mut_ptr(),
            n,
            n_cached_colors,
        );
    } else {
        memcpy(
            ((*pmi).palette_colors).as_mut_ptr() as *mut core::ffi::c_void,
            cached_colors.as_mut_ptr() as *const core::ffi::c_void,
            (n as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
        );
    };
}
unsafe extern "C-unwind" fn read_palette_colors_uv(
    xd: *mut MACROBLOCKD,
    bit_depth: i32,
    pmi: *mut PALETTE_MODE_INFO,
    r: *mut aom_reader,
) {
    let n: i32 = (*pmi).palette_size[1] as i32;
    let mut color_cache: [u16; 16] = [0; 16];
    let mut cached_colors: [u16; 8] = [0; 8];
    let n_cache: i32 = av1_get_palette_cache(xd, 1, color_cache.as_mut_ptr()) as i32;
    let mut idx: i32 = 0;
    let mut i: i32 = 0;
    while i < n_cache && idx < n {
        if aom_read_bit_(r) != 0 {
            let fresh7 = idx;
            idx = idx + 1;
            cached_colors[fresh7 as usize] = color_cache[i as usize];
        }
        i += 1;
    }
    if idx < n {
        let n_cached_colors: i32 = idx;
        idx += PALETTE_MAX_SIZE;
        let fresh8 = idx;
        idx = idx + 1;
        (*pmi).palette_colors[fresh8 as usize] = aom_read_literal_(r, bit_depth) as u16;
        if idx < PALETTE_MAX_SIZE + n {
            let min_bits: i32 = bit_depth - 3;
            let mut bits: i32 = min_bits + aom_read_literal_(r, 2);
            let mut range: i32 =
                (1 << bit_depth) - (*pmi).palette_colors[(idx - 1) as usize] as i32;
            while idx < PALETTE_MAX_SIZE + n {
                if cfg!(debug_assertions) as i32 != 0 && !(range >= 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"range >= 0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8
                            as *const core::ffi::c_char,
                        529 as u32,
                        (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                            *b"read_palette_colors_uv\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                let delta: i32 = aom_read_literal_(r, bits) as i32;
                (*pmi).palette_colors[idx as usize] = clamp(
                    (*pmi).palette_colors[(idx - 1) as usize] as i32 + delta,
                    0,
                    (1 << bit_depth) - 1,
                ) as u16;
                range -= (*pmi).palette_colors[idx as usize] as i32
                    - (*pmi).palette_colors[(idx - 1) as usize] as i32;
                bits = if bits < aom_ceil_log2(range) {
                    bits
                } else {
                    aom_ceil_log2(range)
                };
                idx += 1;
            }
        }
        merge_colors(
            ((*pmi).palette_colors)
                .as_mut_ptr()
                .offset(PALETTE_MAX_SIZE as isize),
            cached_colors.as_mut_ptr(),
            n,
            n_cached_colors,
        );
    } else {
        memcpy(
            ((*pmi).palette_colors)
                .as_mut_ptr()
                .offset(PALETTE_MAX_SIZE as isize) as *mut core::ffi::c_void,
            cached_colors.as_mut_ptr() as *const core::ffi::c_void,
            (n as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
        );
    }
    if aom_read_bit_(r) != 0 {
        let min_bits_v: i32 = bit_depth - 4;
        let max_val: i32 = 1 << bit_depth;
        let bits_0: i32 = min_bits_v + aom_read_literal_(r, 2);
        (*pmi).palette_colors[(2 * PALETTE_MAX_SIZE) as usize] =
            aom_read_literal_(r, bit_depth) as u16;
        let mut i_0: i32 = 1;
        while i_0 < n {
            let mut delta_0: i32 = aom_read_literal_(r, bits_0);
            if delta_0 != 0 && aom_read_bit_(r) != 0 {
                delta_0 = -delta_0;
            }
            let mut val: i32 =
                (*pmi).palette_colors[(2 * PALETTE_MAX_SIZE + i_0 - 1) as usize] as i32 + delta_0;
            if val < 0 {
                val += max_val;
            }
            if val >= max_val {
                val -= max_val;
            }
            (*pmi).palette_colors[(2 * PALETTE_MAX_SIZE + i_0) as usize] = val as u16;
            i_0 += 1;
        }
    } else {
        let mut i_1: i32 = 0;
        while i_1 < n {
            (*pmi).palette_colors[(2 * PALETTE_MAX_SIZE + i_1) as usize] =
                aom_read_literal_(r, bit_depth) as u16;
            i_1 += 1;
        }
    };
}
unsafe extern "C-unwind" fn read_palette_mode_info(
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    r: *mut aom_reader,
) {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    if cfg!(debug_assertions) as i32 != 0
        && av1_allow_palette((*cm).features.allow_screen_content_tools as i32, bsize) == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_allow_palette(cm->features.allow_screen_content_tools, bsize)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8 as *const core::ffi::c_char,
            572 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"read_palette_mode_info\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let pmi: *mut PALETTE_MODE_INFO = &raw mut (*mbmi).palette_mode_info;
    let bsize_ctx: i32 = av1_get_palette_bsize_ctx(bsize) as i32;
    if (*mbmi).mode as i32 == DC_PRED as i32 {
        let palette_mode_ctx: i32 = av1_get_palette_mode_ctx(xd) as i32;
        let modev: i32 = aom_read_symbol_(
            r,
            ((*(*xd).tile_ctx).palette_y_mode_cdf[bsize_ctx as usize][palette_mode_ctx as usize])
                .as_mut_ptr(),
            2,
        ) as i32;
        if modev != 0 {
            (*pmi).palette_size[0] = (aom_read_symbol_(
                r,
                ((*(*xd).tile_ctx).palette_y_size_cdf[bsize_ctx as usize]).as_mut_ptr(),
                PALETTE_SIZES as i32,
            ) + 2) as u8;
            read_palette_colors_y(xd, (*(*cm).seq_params).bit_depth as i32, pmi, r);
        }
    }
    if num_planes > 1
        && (*mbmi).uv_mode as i32 == UV_DC_PRED as i32
        && (*xd).is_chroma_ref as i32 != 0
    {
        let palette_uv_mode_ctx: i32 = ((*pmi).palette_size[0] as i32 > 0) as i32;
        let modev_0: i32 = aom_read_symbol_(
            r,
            ((*(*xd).tile_ctx).palette_uv_mode_cdf[palette_uv_mode_ctx as usize]).as_mut_ptr(),
            2,
        ) as i32;
        if modev_0 != 0 {
            (*pmi).palette_size[1] = (aom_read_symbol_(
                r,
                ((*(*xd).tile_ctx).palette_uv_size_cdf[bsize_ctx as usize]).as_mut_ptr(),
                PALETTE_SIZES as i32,
            ) + 2) as u8;
            read_palette_colors_uv(xd, (*(*cm).seq_params).bit_depth as i32, pmi, r);
        }
    }
}
unsafe extern "C-unwind" fn read_angle_delta(r: *mut aom_reader, cdf: *mut aom_cdf_prob) -> i32 {
    let sym: i32 = aom_read_symbol_(r, cdf, 2 * 3 + 1) as i32;
    return sym - MAX_ANGLE_DELTA;
}
unsafe extern "C-unwind" fn read_filter_intra_mode_info(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    r: *mut aom_reader,
) {
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let filter_intra_mode_info: *mut FILTER_INTRA_MODE_INFO =
        &raw mut (*mbmi).filter_intra_mode_info;
    if av1_filter_intra_allowed(cm, mbmi) != 0 {
        (*filter_intra_mode_info).use_filter_intra = aom_read_symbol_(
            r,
            ((*(*xd).tile_ctx).filter_intra_cdfs[(*mbmi).bsize as usize]).as_mut_ptr(),
            2,
        ) as u8;
        if (*filter_intra_mode_info).use_filter_intra != 0 {
            (*filter_intra_mode_info).filter_intra_mode = aom_read_symbol_(
                r,
                ((*(*xd).tile_ctx).filter_intra_mode_cdf).as_mut_ptr(),
                FILTER_INTRA_MODES as i32,
            ) as FILTER_INTRA_MODE;
        }
    } else {
        (*filter_intra_mode_info).use_filter_intra = 0 as u8;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_read_tx_type")]
pub unsafe extern "C-unwind" fn av1_read_tx_type(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    blk_row: i32,
    blk_col: i32,
    tx_size: TX_SIZE,
    r: *mut aom_reader,
) {
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let tx_type: *mut u8 = &raw mut *((*xd).tx_type_map)
        .offset((blk_row * (*xd).tx_type_map_stride + blk_col) as isize)
        as *mut u8;
    *tx_type = DCT_DCT as i32 as u8;
    if (*mbmi).skip_txfm as i32 != 0
        || segfeature_active(
            &(*cm).seg,
            (*mbmi).segment_id(),
            SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
        ) != 0
    {
        return;
    }
    let qindex: i32 = (*xd).qindex[(*mbmi).segment_id() as usize];
    if qindex == 0 {
        return;
    }
    let inter_block: i32 = is_inter_block(mbmi) as i32;
    if get_ext_tx_types(
        tx_size,
        inter_block,
        (*cm).features.reduced_tx_set_used as i32,
    ) > 1
    {
        let tx_set_type: TxSetType = av1_get_ext_tx_set_type(
            tx_size,
            inter_block,
            (*cm).features.reduced_tx_set_used as i32,
        ) as TxSetType;
        let eset: i32 = get_ext_tx_set(
            tx_size,
            inter_block,
            (*cm).features.reduced_tx_set_used as i32,
        ) as i32;
        if cfg!(debug_assertions) as i32 != 0 && !(eset != 0) {
            crate::platform::ferrisma_assert_fail(
                b"eset != 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8 as *const core::ffi::c_char,
                651 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"av1_read_tx_type\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let square_tx_size: TX_SIZE = txsize_sqr_map[tx_size as usize];
        let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
        if inter_block != 0 {
            *tx_type = av1_ext_tx_inv[tx_set_type as usize][aom_read_symbol_(
                r,
                ((*ec_ctx).inter_ext_tx_cdf[eset as usize][square_tx_size as usize]).as_mut_ptr(),
                av1_num_ext_tx_set[tx_set_type as usize],
            ) as usize] as u8;
        } else {
            let intra_mode: PREDICTION_MODE =
                (if (*mbmi).filter_intra_mode_info.use_filter_intra as i32 != 0 {
                    fimode_to_intradir[(*mbmi).filter_intra_mode_info.filter_intra_mode as usize]
                        as i32
                } else {
                    (*mbmi).mode as i32
                }) as PREDICTION_MODE;
            *tx_type = av1_ext_tx_inv[tx_set_type as usize][aom_read_symbol_(
                r,
                ((*ec_ctx).intra_ext_tx_cdf[eset as usize][square_tx_size as usize]
                    [intra_mode as usize])
                    .as_mut_ptr(),
                av1_num_ext_tx_set[tx_set_type as usize],
            ) as usize] as u8;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn assign_dv(
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    mv: *mut int_mv,
    ref_mv: *const int_mv,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    r: *mut aom_reader,
) -> i32 {
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    read_mv(
        r,
        &raw mut (*mv).as_mv,
        &(*ref_mv).as_mv,
        &raw mut (*ec_ctx).ndvc,
        MV_SUBPEL_NONE as i32 as MvSubpelPrecision,
    );
    if cfg!(debug_assertions) as i32 != 0 && !((*mv).as_mv.col as i32 & 7 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"(mv->as_mv.col & 7) == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8 as *const core::ffi::c_char,
            683 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"assign_dv\0")).as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*mv).as_mv.row as i32 & 7 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"(mv->as_mv.row & 7) == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8 as *const core::ffi::c_char,
            684 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"assign_dv\0")).as_ptr(),
        );
    } else {
    };
    (*mv).as_mv.col = (((*mv).as_mv.col as i32 >> 3) * 8) as i16;
    (*mv).as_mv.row = (((*mv).as_mv.row as i32 >> 3) * 8) as i16;
    let valid: i32 = (is_mv_valid(&raw mut (*mv).as_mv) != 0
        && av1_is_dv_valid(
            (*mv).as_mv,
            cm,
            xd,
            mi_row,
            mi_col,
            bsize,
            (*(*cm).seq_params).mib_size_log2,
        ) != 0) as i32;
    return valid;
}
unsafe extern "C-unwind" fn read_intrabc_info(
    cm: *mut AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    r: *mut aom_reader,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    (*mbmi)
        .set_use_intrabc(aom_read_symbol_(r, ((*ec_ctx).intrabc_cdf).as_mut_ptr(), 2) as u8 as u8);
    if (*mbmi).use_intrabc() != 0 {
        let bsize: BLOCK_SIZE = (*mbmi).bsize;
        (*mbmi).mode = DC_PRED as i32 as PREDICTION_MODE;
        (*mbmi).uv_mode = UV_DC_PRED as i32 as UV_PREDICTION_MODE;
        (*mbmi).interp_filters = av1_broadcast_interp_filter(BILINEAR);
        (*mbmi).motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
        let mut inter_mode_ctx: [i16; 29] = [0; 29];
        let mut ref_mvs: [[int_mv; 2]; 1] = [[int_mv { as_int: 0 }; 2]; 1];
        av1_find_mv_refs(
            cm,
            xd,
            mbmi,
            INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
            ((*dcb).ref_mv_count).as_mut_ptr(),
            ((*xd).ref_mv_stack).as_mut_ptr(),
            ((*xd).weight).as_mut_ptr(),
            ref_mvs.as_mut_ptr(),
            0 as *mut int_mv,
            inter_mode_ctx.as_mut_ptr(),
        );
        let mut nearestmv: int_mv = int_mv { as_int: 0 };
        let mut nearmv: int_mv = int_mv { as_int: 0 };
        av1_find_best_ref_mvs(
            0,
            (ref_mvs[INTRA_FRAME as i32 as usize]).as_mut_ptr(),
            &raw mut nearestmv,
            &raw mut nearmv,
            0,
        );
        let mut dv_ref: int_mv = if nearestmv.as_int == 0 as u32 {
            nearmv
        } else {
            nearestmv
        };
        if dv_ref.as_int == 0 as u32 {
            av1_find_ref_dv(
                &raw mut dv_ref,
                &raw mut (*xd).tile,
                (*(*cm).seq_params).mib_size,
                (*xd).mi_row,
            );
        }
        let mut valid_dv: i32 =
            (dv_ref.as_mv.col as i32 & 7 == 0 && dv_ref.as_mv.row as i32 & 7 == 0) as i32;
        dv_ref.as_mv.col = ((dv_ref.as_mv.col as i32 >> 3) * 8) as i16;
        dv_ref.as_mv.row = ((dv_ref.as_mv.row as i32 >> 3) * 8) as i16;
        valid_dv = (valid_dv != 0
            && assign_dv(
                cm,
                xd,
                &raw mut *((*mbmi).mv).as_mut_ptr().offset(0),
                &raw mut dv_ref,
                (*xd).mi_row,
                (*xd).mi_col,
                bsize,
                r,
            ) != 0) as i32;
        if valid_dv == 0 {
            aom_internal_error(
                (*xd).error_info as *mut aom_internal_error_info,
                AOM_CODEC_CORRUPT_FRAME,
                b"Invalid intrabc dv\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
}
unsafe extern "C-unwind" fn read_delta_q_params(
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    r: *mut aom_reader,
) {
    let delta_q_info: *mut DeltaQInfo = &raw mut (*cm).delta_q_info;
    if (*delta_q_info).delta_q_present_flag != 0 {
        let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
        (*xd).current_base_qindex +=
            read_delta_qindex(cm, xd, r, mbmi) * (*delta_q_info).delta_q_res;
        (*xd).current_base_qindex = clamp((*xd).current_base_qindex, 1, MAXQ);
        let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
        if (*delta_q_info).delta_lf_present_flag != 0 {
            let mi_row: i32 = (*xd).mi_row;
            let mi_col: i32 = (*xd).mi_col;
            if (*delta_q_info).delta_lf_multi != 0 {
                let frame_lf_count: i32 = if av1_num_planes(cm) > 1 {
                    FRAME_LF_COUNT
                } else {
                    FRAME_LF_COUNT - 2
                };
                let mut lf_id: i32 = 0;
                while lf_id < frame_lf_count {
                    let tmp_lvl: i32 = (*xd).delta_lf[lf_id as usize] as i32
                        + read_delta_lflevel(
                            cm,
                            r,
                            ((*ec_ctx).delta_lf_multi_cdf[lf_id as usize]).as_mut_ptr(),
                            mbmi,
                            mi_col,
                            mi_row,
                        ) as i32
                            * (*delta_q_info).delta_lf_res;
                    (*xd).delta_lf[lf_id as usize] =
                        clamp(tmp_lvl, -MAX_LOOP_FILTER, MAX_LOOP_FILTER) as i8;
                    (*mbmi).delta_lf[lf_id as usize] = (*xd).delta_lf[lf_id as usize];
                    lf_id += 1;
                }
            } else {
                let tmp_lvl_0: i32 = (*xd).delta_lf_from_base as i32
                    + read_delta_lflevel(
                        cm,
                        r,
                        ((*ec_ctx).delta_lf_cdf).as_mut_ptr(),
                        mbmi,
                        mi_col,
                        mi_row,
                    ) as i32
                        * (*delta_q_info).delta_lf_res;
                (*xd).delta_lf_from_base =
                    clamp(tmp_lvl_0, -MAX_LOOP_FILTER, MAX_LOOP_FILTER) as i8;
                (*mbmi).delta_lf_from_base = (*xd).delta_lf_from_base;
            }
        }
    }
}
unsafe extern "C-unwind" fn read_intra_frame_mode_info(
    cm: *mut AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    r: *mut aom_reader,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let seg: *mut segmentation = &raw mut (*cm).seg;
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    if (*seg).segid_preskip != 0 {
        (*mbmi).set_segment_id(read_intra_segment_id(cm, xd, bsize, r, 0) as u8 as u8);
    }
    (*mbmi).skip_txfm = read_skip_txfm(cm, xd, (*mbmi).segment_id() as i32, r) as u8;
    if (*seg).segid_preskip == 0 {
        (*mbmi).set_segment_id(
            read_intra_segment_id(cm, xd, bsize, r, (*mbmi).skip_txfm as i32) as u8 as u8,
        );
    }
    read_cdef(cm, r, xd);
    read_delta_q_params(cm, xd, r);
    (*mbmi).current_qindex = (*xd).current_base_qindex;
    (*mbmi).ref_frame[0] = INTRA_FRAME as i32 as MV_REFERENCE_FRAME;
    (*mbmi).ref_frame[1] = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
    (*mbmi).palette_mode_info.palette_size[0] = 0 as u8;
    (*mbmi).palette_mode_info.palette_size[1] = 0 as u8;
    (*mbmi).filter_intra_mode_info.use_filter_intra = 0 as u8;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    (*xd).above_txfm_context =
        (*((*cm).above_contexts.txfm).offset((*xd).tile.tile_row as isize)).offset(mi_col as isize);
    (*xd).left_txfm_context = ((*xd).left_txfm_context_buffer)
        .as_mut_ptr()
        .offset((mi_row & MAX_MIB_MASK) as isize);
    if av1_allow_intrabc(cm) != 0 {
        read_intrabc_info(cm, dcb, r);
        if is_intrabc_block(mbmi) != 0 {
            return;
        }
    }
    (*mbmi).mode = read_intra_mode(r, get_y_mode_cdf(ec_ctx, above_mi, left_mi));
    let use_angle_delta: i32 = av1_use_angle_delta(bsize) as i32;
    (*mbmi).angle_delta[PLANE_TYPE_Y as i32 as usize] =
        (if use_angle_delta != 0 && av1_is_directional_mode((*mbmi).mode) != 0 {
            read_angle_delta(
                r,
                ((*ec_ctx).angle_delta_cdf[((*mbmi).mode as i32 - V_PRED as i32) as usize])
                    .as_mut_ptr(),
            )
        } else {
            0
        }) as i8;
    if (*(*cm).seq_params).monochrome == 0 && (*xd).is_chroma_ref as i32 != 0 {
        (*mbmi).uv_mode = read_intra_mode_uv(ec_ctx, r, is_cfl_allowed(xd), (*mbmi).mode);
        if (*mbmi).uv_mode as i32 == UV_CFL_PRED as i32 {
            (*mbmi).cfl_alpha_idx = read_cfl_alphas(ec_ctx, r, &raw mut (*mbmi).cfl_alpha_signs);
        }
        let intra_mode: PREDICTION_MODE = get_uv_mode((*mbmi).uv_mode) as PREDICTION_MODE;
        (*mbmi).angle_delta[PLANE_TYPE_UV as i32 as usize] =
            (if use_angle_delta != 0 && av1_is_directional_mode(intra_mode) != 0 {
                read_angle_delta(
                    r,
                    ((*ec_ctx).angle_delta_cdf[(intra_mode as i32 - V_PRED as i32) as usize])
                        .as_mut_ptr(),
                )
            } else {
                0
            }) as i8;
    } else {
        (*mbmi).uv_mode = UV_DC_PRED as i32 as UV_PREDICTION_MODE;
    }
    (*xd).cfl.store_y = store_cfl_required(cm, xd) as i32;
    if av1_allow_palette((*cm).features.allow_screen_content_tools as i32, bsize) != 0 {
        read_palette_mode_info(cm, xd, r);
    }
    read_filter_intra_mode_info(cm, xd, r);
}
unsafe extern "C-unwind" fn read_mv_component(
    r: *mut aom_reader,
    mvcomp: *mut nmv_component,
    use_subpel: i32,
    usehp: i32,
) -> i32 {
    let mut mag: i32 = 0;
    let mut d: i32 = 0;
    let mut fr: i32 = 0;
    let mut hp: i32 = 0;
    let sign: i32 = aom_read_symbol_(r, ((*mvcomp).sign_cdf).as_mut_ptr(), 2) as i32;
    let mv_class: i32 = aom_read_symbol_(r, ((*mvcomp).classes_cdf).as_mut_ptr(), 11) as i32;
    let class0: i32 = (mv_class == MV_CLASS_0 as i32) as i32;
    if class0 != 0 {
        d = aom_read_symbol_(r, ((*mvcomp).class0_cdf).as_mut_ptr(), 1 << 1);
        mag = 0;
    } else {
        let n: i32 = mv_class + CLASS0_BITS - 1;
        d = 0;
        let mut i: i32 = 0;
        while i < n {
            d |= aom_read_symbol_(r, ((*mvcomp).bits_cdf[i as usize]).as_mut_ptr(), 2) << i;
            i += 1;
        }
        mag = CLASS0_SIZE << mv_class + 2;
    }
    if use_subpel != 0 {
        fr = aom_read_symbol_(
            r,
            if class0 != 0 {
                ((*mvcomp).class0_fp_cdf[d as usize]).as_mut_ptr()
            } else {
                ((*mvcomp).fp_cdf).as_mut_ptr()
            },
            4,
        );
        hp = if usehp != 0 {
            aom_read_symbol_(
                r,
                if class0 != 0 {
                    ((*mvcomp).class0_hp_cdf).as_mut_ptr()
                } else {
                    ((*mvcomp).hp_cdf).as_mut_ptr()
                },
                2,
            )
        } else {
            1
        };
    } else {
        fr = 3;
        hp = 1;
    }
    mag += (d << 3 | fr << 1 | hp) + 1;
    return if sign != 0 { -mag } else { mag };
}
#[inline]
unsafe extern "C-unwind" fn read_mv(
    r: *mut aom_reader,
    mv: *mut MV,
    ref_0: *const MV,
    ctx: *mut nmv_context,
    precision: MvSubpelPrecision,
) {
    let mut diff: MV = kZeroMv;
    let joint_type: MV_JOINT_TYPE =
        aom_read_symbol_(r, ((*ctx).joints_cdf).as_mut_ptr(), 4) as MV_JOINT_TYPE;
    if mv_joint_vertical(joint_type) != 0 {
        diff.row = read_mv_component(
            r,
            &raw mut *((*ctx).comps).as_mut_ptr().offset(0),
            (precision as i32 > MV_SUBPEL_NONE as i32) as i32,
            (precision as i32 > MV_SUBPEL_LOW_PRECISION as i32) as i32,
        ) as i16;
    }
    if mv_joint_horizontal(joint_type) != 0 {
        diff.col = read_mv_component(
            r,
            &raw mut *((*ctx).comps).as_mut_ptr().offset(1),
            (precision as i32 > MV_SUBPEL_NONE as i32) as i32,
            (precision as i32 > MV_SUBPEL_LOW_PRECISION as i32) as i32,
        ) as i16;
    }
    (*mv).row = ((*ref_0).row as i32 + diff.row as i32) as i16;
    (*mv).col = ((*ref_0).col as i32 + diff.col as i32) as i16;
}
unsafe extern "C-unwind" fn read_block_reference_mode(
    cm: *mut AV1_COMMON,
    xd: *const MACROBLOCKD,
    r: *mut aom_reader,
) -> REFERENCE_MODE {
    if is_comp_ref_allowed((**((*xd).mi).offset(0)).bsize) == 0 {
        return SINGLE_REFERENCE as i32 as REFERENCE_MODE;
    }
    if (*cm).current_frame.reference_mode as i32 == REFERENCE_MODE_SELECT as i32 {
        let ctx: i32 = av1_get_reference_mode_context(xd) as i32;
        let mode: REFERENCE_MODE = aom_read_symbol_(
            r,
            ((*(*xd).tile_ctx).comp_inter_cdf[ctx as usize]).as_mut_ptr(),
            2,
        ) as REFERENCE_MODE;
        return mode;
    } else {
        if cfg!(debug_assertions) as i32 != 0
            && !((*cm).current_frame.reference_mode as i32 == SINGLE_REFERENCE as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"cm->current_frame.reference_mode == SINGLE_REFERENCE\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8 as *const core::ffi::c_char,
                914 as u32,
                (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                    *b"read_block_reference_mode\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return (*cm).current_frame.reference_mode;
    };
}
unsafe extern "C-unwind" fn read_comp_reference_type(
    xd: *const MACROBLOCKD,
    r: *mut aom_reader,
) -> COMP_REFERENCE_TYPE {
    let ctx: i32 = av1_get_comp_reference_type_context(xd) as i32;
    let comp_ref_type: COMP_REFERENCE_TYPE = aom_read_symbol_(
        r,
        ((*(*xd).tile_ctx).comp_ref_type_cdf[ctx as usize]).as_mut_ptr(),
        2,
    ) as COMP_REFERENCE_TYPE;
    return comp_ref_type;
}
unsafe extern "C-unwind" fn set_ref_frames_for_skip_mode(
    cm: *mut AV1_COMMON,
    ref_frame: *mut MV_REFERENCE_FRAME,
) {
    *ref_frame.offset(0) = (LAST_FRAME as i32 + (*cm).current_frame.skip_mode_info.ref_frame_idx_0)
        as MV_REFERENCE_FRAME;
    *ref_frame.offset(1) = (LAST_FRAME as i32 + (*cm).current_frame.skip_mode_info.ref_frame_idx_1)
        as MV_REFERENCE_FRAME;
}
unsafe extern "C-unwind" fn read_ref_frames(
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    r: *mut aom_reader,
    segment_id: i32,
    ref_frame: *mut MV_REFERENCE_FRAME,
) {
    if (**((*xd).mi).offset(0)).skip_mode() != 0 {
        set_ref_frames_for_skip_mode(cm, ref_frame);
        return;
    }
    if segfeature_active(
        &raw mut (*cm).seg,
        segment_id as u8,
        SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
    ) != 0
    {
        *ref_frame.offset(0) = get_segdata(
            &raw mut (*cm).seg,
            segment_id,
            SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
        ) as MV_REFERENCE_FRAME;
        *ref_frame.offset(1) = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
    } else if segfeature_active(
        &raw mut (*cm).seg,
        segment_id as u8,
        SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
    ) != 0
        || segfeature_active(
            &raw mut (*cm).seg,
            segment_id as u8,
            SEG_LVL_GLOBALMV as i32 as SEG_LVL_FEATURES,
        ) != 0
    {
        *ref_frame.offset(0) = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
        *ref_frame.offset(1) = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
    } else {
        let mode: REFERENCE_MODE = read_block_reference_mode(cm, xd, r) as REFERENCE_MODE;
        if mode as i32 == COMPOUND_REFERENCE as i32 {
            let comp_ref_type: COMP_REFERENCE_TYPE =
                read_comp_reference_type(xd, r) as COMP_REFERENCE_TYPE;
            if comp_ref_type as i32 == UNIDIR_COMP_REFERENCE as i32 {
                let bit: i32 = aom_read_symbol_(r, av1_get_pred_cdf_uni_comp_ref_p(xd), 2) as i32;
                if bit != 0 {
                    *ref_frame.offset(0) = BWDREF_FRAME as i32 as MV_REFERENCE_FRAME;
                    *ref_frame.offset(1) = ALTREF_FRAME as i32 as MV_REFERENCE_FRAME;
                } else {
                    let bit1: i32 =
                        aom_read_symbol_(r, av1_get_pred_cdf_uni_comp_ref_p1(xd), 2) as i32;
                    if bit1 != 0 {
                        let bit2: i32 =
                            aom_read_symbol_(r, av1_get_pred_cdf_uni_comp_ref_p2(xd), 2) as i32;
                        if bit2 != 0 {
                            *ref_frame.offset(0) = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
                            *ref_frame.offset(1) = GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME;
                        } else {
                            *ref_frame.offset(0) = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
                            *ref_frame.offset(1) = LAST3_FRAME as i32 as MV_REFERENCE_FRAME;
                        }
                    } else {
                        *ref_frame.offset(0) = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
                        *ref_frame.offset(1) = LAST2_FRAME as i32 as MV_REFERENCE_FRAME;
                    }
                }
                return;
            }
            if cfg!(debug_assertions) as i32 != 0
                && !(comp_ref_type as i32 == BIDIR_COMP_REFERENCE as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"comp_ref_type == BIDIR_COMP_REFERENCE\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8
                        as *const core::ffi::c_char,
                    985 as u32,
                    (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                        *b"read_ref_frames\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let idx: i32 = 1;
            let bit_0: i32 = aom_read_symbol_(r, av1_get_pred_cdf_comp_ref_p(xd), 2) as i32;
            if bit_0 == 0 {
                let bit1_0: i32 = aom_read_symbol_(r, av1_get_pred_cdf_comp_ref_p1(xd), 2) as i32;
                *ref_frame.offset((idx == 0) as i32 as isize) = (if bit1_0 != 0 {
                    LAST2_FRAME as i32
                } else {
                    LAST_FRAME as i32
                })
                    as MV_REFERENCE_FRAME;
            } else {
                let bit2_0: i32 = aom_read_symbol_(r, av1_get_pred_cdf_comp_ref_p2(xd), 2) as i32;
                *ref_frame.offset((idx == 0) as i32 as isize) = (if bit2_0 != 0 {
                    GOLDEN_FRAME as i32
                } else {
                    LAST3_FRAME as i32
                })
                    as MV_REFERENCE_FRAME;
            }
            let bit_bwd: i32 = aom_read_symbol_(r, av1_get_pred_cdf_comp_bwdref_p(xd), 2) as i32;
            if bit_bwd == 0 {
                let bit1_bwd: i32 =
                    aom_read_symbol_(r, av1_get_pred_cdf_comp_bwdref_p1(xd), 2) as i32;
                *ref_frame.offset(idx as isize) = (if bit1_bwd != 0 {
                    ALTREF2_FRAME as i32
                } else {
                    BWDREF_FRAME as i32
                }) as MV_REFERENCE_FRAME;
            } else {
                *ref_frame.offset(idx as isize) = ALTREF_FRAME as i32 as MV_REFERENCE_FRAME;
            }
        } else if mode as i32 == SINGLE_REFERENCE as i32 {
            let bit0: i32 = aom_read_symbol_(r, av1_get_pred_cdf_single_ref_p1(xd), 2) as i32;
            if bit0 != 0 {
                let bit1_1: i32 = aom_read_symbol_(r, av1_get_pred_cdf_single_ref_p2(xd), 2) as i32;
                if bit1_1 == 0 {
                    let bit5: i32 =
                        aom_read_symbol_(r, av1_get_pred_cdf_single_ref_p6(xd), 2) as i32;
                    *ref_frame.offset(0) = (if bit5 != 0 {
                        ALTREF2_FRAME as i32
                    } else {
                        BWDREF_FRAME as i32
                    }) as MV_REFERENCE_FRAME;
                } else {
                    *ref_frame.offset(0) = ALTREF_FRAME as i32 as MV_REFERENCE_FRAME;
                }
            } else {
                let bit2_1: i32 = aom_read_symbol_(r, av1_get_pred_cdf_single_ref_p3(xd), 2) as i32;
                if bit2_1 != 0 {
                    let bit4: i32 =
                        aom_read_symbol_(r, av1_get_pred_cdf_single_ref_p5(xd), 2) as i32;
                    *ref_frame.offset(0) = (if bit4 != 0 {
                        GOLDEN_FRAME as i32
                    } else {
                        LAST3_FRAME as i32
                    }) as MV_REFERENCE_FRAME;
                } else {
                    let bit3: i32 =
                        aom_read_symbol_(r, av1_get_pred_cdf_single_ref_p4(xd), 2) as i32;
                    *ref_frame.offset(0) = (if bit3 != 0 {
                        LAST2_FRAME as i32
                    } else {
                        LAST_FRAME as i32
                    }) as MV_REFERENCE_FRAME;
                }
            }
            *ref_frame.offset(1) = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
        } else {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid prediction mode.\"\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1029 as u32,
                    (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                        *b"read_ref_frames\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn read_mb_interp_filter(
    xd: *const MACROBLOCKD,
    interp_filter: InterpFilter,
    enable_dual_filter: bool,
    mbmi: *mut MB_MODE_INFO,
    r: *mut aom_reader,
) {
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    if av1_is_interp_needed(xd) == 0 {
        set_default_interp_filters(mbmi, interp_filter);
        return;
    }
    if interp_filter as i32 != SWITCHABLE as i32 {
        (*mbmi).interp_filters = av1_broadcast_interp_filter(interp_filter);
    } else {
        let mut ref0_filter: [InterpFilter; 2] = [EIGHTTAP_REGULAR, EIGHTTAP_REGULAR];
        let mut dir: i32 = 0;
        while dir < 2 {
            let ctx: i32 = av1_get_pred_context_switchable_interp(xd, dir) as i32;
            ref0_filter[dir as usize] = aom_read_symbol_(
                r,
                ((*ec_ctx).switchable_interp_cdf[ctx as usize]).as_mut_ptr(),
                SWITCHABLE_FILTERS as i32,
            ) as InterpFilter;
            if !enable_dual_filter {
                ref0_filter[1] = ref0_filter[0];
                break;
            } else {
                dir += 1;
            }
        }
        (*mbmi).interp_filters.as_filters.x_filter = ref0_filter[1] as u16;
        (*mbmi).interp_filters.as_filters.y_filter = ref0_filter[0] as u16;
    };
}
unsafe extern "C-unwind" fn read_intra_block_mode_info(
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    mbmi: *mut MB_MODE_INFO,
    r: *mut aom_reader,
) {
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let use_angle_delta: i32 = av1_use_angle_delta(bsize) as i32;
    (*mbmi).ref_frame[0] = INTRA_FRAME as i32 as MV_REFERENCE_FRAME;
    (*mbmi).ref_frame[1] = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    (*mbmi).mode = read_intra_mode(
        r,
        ((*ec_ctx).y_mode_cdf[size_group_lookup[bsize as usize] as usize]).as_mut_ptr(),
    );
    (*mbmi).angle_delta[PLANE_TYPE_Y as i32 as usize] =
        (if use_angle_delta != 0 && av1_is_directional_mode((*mbmi).mode) != 0 {
            read_angle_delta(
                r,
                ((*ec_ctx).angle_delta_cdf[((*mbmi).mode as i32 - V_PRED as i32) as usize])
                    .as_mut_ptr(),
            )
        } else {
            0
        }) as i8;
    if (*(*cm).seq_params).monochrome == 0 && (*xd).is_chroma_ref as i32 != 0 {
        (*mbmi).uv_mode = read_intra_mode_uv(ec_ctx, r, is_cfl_allowed(xd), (*mbmi).mode);
        if (*mbmi).uv_mode as i32 == UV_CFL_PRED as i32 {
            (*mbmi).cfl_alpha_idx =
                read_cfl_alphas((*xd).tile_ctx, r, &raw mut (*mbmi).cfl_alpha_signs);
        }
        let intra_mode: PREDICTION_MODE = get_uv_mode((*mbmi).uv_mode) as PREDICTION_MODE;
        (*mbmi).angle_delta[PLANE_TYPE_UV as i32 as usize] =
            (if use_angle_delta != 0 && av1_is_directional_mode(intra_mode) != 0 {
                read_angle_delta(
                    r,
                    ((*ec_ctx).angle_delta_cdf[(intra_mode as i32 - V_PRED as i32) as usize])
                        .as_mut_ptr(),
                )
            } else {
                0
            }) as i8;
    } else {
        (*mbmi).uv_mode = UV_DC_PRED as i32 as UV_PREDICTION_MODE;
    }
    (*xd).cfl.store_y = store_cfl_required(cm, xd) as i32;
    (*mbmi).palette_mode_info.palette_size[0] = 0 as u8;
    (*mbmi).palette_mode_info.palette_size[1] = 0 as u8;
    if av1_allow_palette((*cm).features.allow_screen_content_tools as i32, bsize) != 0 {
        read_palette_mode_info(cm, xd, r);
    }
    read_filter_intra_mode_info(cm, xd, r);
}
#[inline]
unsafe extern "C-unwind" fn is_mv_valid(mv: *const MV) -> i32 {
    return ((*mv).row as i32 > MV_LOW
        && ((*mv).row as i32) < MV_UPP
        && (*mv).col as i32 > MV_LOW
        && ((*mv).col as i32) < MV_UPP) as i32;
}
#[inline]
unsafe extern "C-unwind" fn assign_mv(
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    mode: PREDICTION_MODE,
    ref_frame: *mut MV_REFERENCE_FRAME,
    mv: *mut int_mv,
    ref_mv: *mut int_mv,
    nearest_mv: *mut int_mv,
    near_mv: *mut int_mv,
    is_compound: i32,
    mut allow_hp: i32,
    r: *mut aom_reader,
) -> i32 {
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let features: *mut FeatureFlags = &raw mut (*cm).features;
    if (*features).cur_frame_force_integer_mv {
        allow_hp = MV_SUBPEL_NONE as i32;
    }
    match mode as i32 {
        16 => {
            let nmvc: *mut nmv_context = &raw mut (*ec_ctx).nmvc;
            read_mv(
                r,
                &raw mut (*mv.offset(0)).as_mv,
                &raw mut (*ref_mv.offset(0)).as_mv,
                nmvc,
                allow_hp as MvSubpelPrecision,
            );
        }
        13 => {
            (*mv.offset(0)).as_int = (*nearest_mv.offset(0)).as_int;
        }
        14 => {
            (*mv.offset(0)).as_int = (*near_mv.offset(0)).as_int;
        }
        15 => {
            (*mv.offset(0)).as_int = (gm_get_motion_vector(
                &raw mut *((*cm).global_motion)
                    .as_mut_ptr()
                    .offset(*ref_frame.offset(0) as isize),
                (*features).allow_high_precision_mv as i32,
                bsize,
                (*xd).mi_col,
                (*xd).mi_row,
                (*features).cur_frame_force_integer_mv as i32,
            ))
            .as_int;
        }
        24 => {
            if cfg!(debug_assertions) as i32 != 0 && is_compound == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"is_compound\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1150 as u32,
                    (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"assign_mv\0"))
                        .as_ptr(),
                );
            } else {
            };
            let mut i: i32 = 0;
            while i < 2 {
                let nmvc_0: *mut nmv_context = &raw mut (*ec_ctx).nmvc;
                read_mv(
                    r,
                    &raw mut (*mv.offset(i as isize)).as_mv,
                    &raw mut (*ref_mv.offset(i as isize)).as_mv,
                    nmvc_0,
                    allow_hp as MvSubpelPrecision,
                );
                i += 1;
            }
        }
        17 => {
            if cfg!(debug_assertions) as i32 != 0 && is_compound == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"is_compound\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1158 as u32,
                    (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"assign_mv\0"))
                        .as_ptr(),
                );
            } else {
            };
            (*mv.offset(0)).as_int = (*nearest_mv.offset(0)).as_int;
            (*mv.offset(1)).as_int = (*nearest_mv.offset(1)).as_int;
        }
        18 => {
            if cfg!(debug_assertions) as i32 != 0 && is_compound == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"is_compound\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1164 as u32,
                    (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"assign_mv\0"))
                        .as_ptr(),
                );
            } else {
            };
            (*mv.offset(0)).as_int = (*near_mv.offset(0)).as_int;
            (*mv.offset(1)).as_int = (*near_mv.offset(1)).as_int;
        }
        20 => {
            let nmvc_1: *mut nmv_context = &raw mut (*ec_ctx).nmvc;
            read_mv(
                r,
                &raw mut (*mv.offset(0)).as_mv,
                &raw mut (*ref_mv.offset(0)).as_mv,
                nmvc_1,
                allow_hp as MvSubpelPrecision,
            );
            if cfg!(debug_assertions) as i32 != 0 && is_compound == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"is_compound\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1172 as u32,
                    (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"assign_mv\0"))
                        .as_ptr(),
                );
            } else {
            };
            (*mv.offset(1)).as_int = (*nearest_mv.offset(1)).as_int;
        }
        19 => {
            let nmvc_2: *mut nmv_context = &raw mut (*ec_ctx).nmvc;
            (*mv.offset(0)).as_int = (*nearest_mv.offset(0)).as_int;
            read_mv(
                r,
                &raw mut (*mv.offset(1)).as_mv,
                &raw mut (*ref_mv.offset(1)).as_mv,
                nmvc_2,
                allow_hp as MvSubpelPrecision,
            );
            if cfg!(debug_assertions) as i32 != 0 && is_compound == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"is_compound\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1180 as u32,
                    (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"assign_mv\0"))
                        .as_ptr(),
                );
            } else {
            };
        }
        21 => {
            let nmvc_3: *mut nmv_context = &raw mut (*ec_ctx).nmvc;
            (*mv.offset(0)).as_int = (*near_mv.offset(0)).as_int;
            read_mv(
                r,
                &raw mut (*mv.offset(1)).as_mv,
                &raw mut (*ref_mv.offset(1)).as_mv,
                nmvc_3,
                allow_hp as MvSubpelPrecision,
            );
            if cfg!(debug_assertions) as i32 != 0 && is_compound == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"is_compound\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1187 as u32,
                    (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"assign_mv\0"))
                        .as_ptr(),
                );
            } else {
            };
        }
        22 => {
            let nmvc_4: *mut nmv_context = &raw mut (*ec_ctx).nmvc;
            read_mv(
                r,
                &raw mut (*mv.offset(0)).as_mv,
                &raw mut (*ref_mv.offset(0)).as_mv,
                nmvc_4,
                allow_hp as MvSubpelPrecision,
            );
            if cfg!(debug_assertions) as i32 != 0 && is_compound == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"is_compound\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1193 as u32,
                    (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"assign_mv\0"))
                        .as_ptr(),
                );
            } else {
            };
            (*mv.offset(1)).as_int = (*near_mv.offset(1)).as_int;
        }
        23 => {
            if cfg!(debug_assertions) as i32 != 0 && is_compound == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"is_compound\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1198 as u32,
                    (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"assign_mv\0"))
                        .as_ptr(),
                );
            } else {
            };
            (*mv.offset(0)).as_int = (gm_get_motion_vector(
                &raw mut *((*cm).global_motion)
                    .as_mut_ptr()
                    .offset(*ref_frame.offset(0) as isize),
                (*features).allow_high_precision_mv as i32,
                bsize,
                (*xd).mi_col,
                (*xd).mi_row,
                (*features).cur_frame_force_integer_mv as i32,
            ))
            .as_int;
            (*mv.offset(1)).as_int = (gm_get_motion_vector(
                &raw mut *((*cm).global_motion)
                    .as_mut_ptr()
                    .offset(*ref_frame.offset(1) as isize),
                (*features).allow_high_precision_mv as i32,
                bsize,
                (*xd).mi_col,
                (*xd).mi_row,
                (*features).cur_frame_force_integer_mv as i32,
            ))
            .as_int;
        }
        _ => return 0,
    }
    let mut ret: i32 = is_mv_valid(&raw mut (*mv.offset(0)).as_mv);
    if is_compound != 0 {
        ret = (ret != 0 && is_mv_valid(&raw mut (*mv.offset(1)).as_mv) != 0) as i32;
    }
    return ret;
}
unsafe extern "C-unwind" fn read_is_inter_block(
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    segment_id: i32,
    r: *mut aom_reader,
) -> i32 {
    if segfeature_active(
        &raw mut (*cm).seg,
        segment_id as u8,
        SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
    ) != 0
    {
        let frame: i32 = get_segdata(
            &raw mut (*cm).seg,
            segment_id,
            SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
        ) as i32;
        if frame < LAST_FRAME as i32 {
            return 0;
        }
        return (frame != INTRA_FRAME as i32) as i32;
    }
    if segfeature_active(
        &raw mut (*cm).seg,
        segment_id as u8,
        SEG_LVL_GLOBALMV as i32 as SEG_LVL_FEATURES,
    ) != 0
    {
        return 1;
    }
    let ctx: i32 = av1_get_intra_inter_context(xd) as i32;
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    let is_inter: i32 =
        aom_read_symbol_(r, ((*ec_ctx).intra_inter_cdf[ctx as usize]).as_mut_ptr(), 2) as i32;
    return is_inter;
}
unsafe extern "C-unwind" fn read_inter_block_mode_info(
    pbi: *mut AV1Decoder,
    dcb: *mut DecoderCodingBlock,
    mbmi: *mut MB_MODE_INFO,
    r: *mut aom_reader,
) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let features: *mut FeatureFlags = &raw mut (*cm).features;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let allow_hp: i32 = (*features).allow_high_precision_mv as i32;
    let mut nearestmv: [int_mv; 2] = [int_mv { as_int: 0 }; 2];
    let mut nearmv: [int_mv; 2] = [int_mv { as_int: 0 }; 2];
    let mut ref_mvs: [[int_mv; 2]; 29] = [
        [int_mv { as_int: 0 as u32 }, int_mv { as_int: 0 }],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
        [int_mv { as_int: 0 }; 2],
    ];
    let mut inter_mode_ctx: [i16; 29] = [0; 29];
    let mut pts: [i32; 16] = [0; 16];
    let mut pts_inref: [i32; 16] = [0; 16];
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    let ec_ctx: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    (*mbmi).uv_mode = UV_DC_PRED as i32 as UV_PREDICTION_MODE;
    (*mbmi).palette_mode_info.palette_size[0] = 0 as u8;
    (*mbmi).palette_mode_info.palette_size[1] = 0 as u8;
    av1_collect_neighbors_ref_counts(xd);
    read_ref_frames(
        cm,
        xd,
        r,
        (*mbmi).segment_id() as i32,
        ((*mbmi).ref_frame).as_mut_ptr(),
    );
    let is_compound: i32 = has_second_ref(mbmi) as i32;
    let ref_frame: MV_REFERENCE_FRAME =
        av1_ref_frame_type(((*mbmi).ref_frame).as_mut_ptr()) as MV_REFERENCE_FRAME;
    av1_find_mv_refs(
        cm,
        xd,
        mbmi,
        ref_frame,
        ((*dcb).ref_mv_count).as_mut_ptr(),
        ((*xd).ref_mv_stack).as_mut_ptr(),
        ((*xd).weight).as_mut_ptr(),
        ref_mvs.as_mut_ptr(),
        0 as *mut int_mv,
        inter_mode_ctx.as_mut_ptr(),
    );
    (*mbmi).set_ref_mv_idx(0 as u8 as u8);
    if (*mbmi).skip_mode() != 0 {
        if cfg!(debug_assertions) as i32 != 0 && is_compound == 0 {
            crate::platform::ferrisma_assert_fail(
                b"is_compound\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8 as *const core::ffi::c_char,
                1304 as u32,
                (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                    *b"read_inter_block_mode_info\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*mbmi).mode = NEAREST_NEARESTMV as i32 as PREDICTION_MODE;
    } else if segfeature_active(
        &raw mut (*cm).seg,
        (*mbmi).segment_id(),
        SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
    ) != 0
        || segfeature_active(
            &raw mut (*cm).seg,
            (*mbmi).segment_id(),
            SEG_LVL_GLOBALMV as i32 as SEG_LVL_FEATURES,
        ) != 0
    {
        (*mbmi).mode = GLOBALMV as i32 as PREDICTION_MODE;
    } else {
        let mode_ctx: i32 = av1_mode_context_analyzer(
            inter_mode_ctx.as_mut_ptr(),
            ((*mbmi).ref_frame).as_mut_ptr(),
        ) as i32;
        if is_compound != 0 {
            (*mbmi).mode = read_inter_compound_mode(xd, r, mode_ctx as i16);
        } else {
            (*mbmi).mode = read_inter_mode(ec_ctx, r, mode_ctx as i16);
        }
        if (*mbmi).mode as i32 == NEWMV as i32
            || (*mbmi).mode as i32 == NEW_NEWMV as i32
            || have_nearmv_in_inter_mode((*mbmi).mode) != 0
        {
            read_drl_idx(ec_ctx, dcb, mbmi, r);
        }
    }
    if is_compound != is_inter_compound_mode((*mbmi).mode) {
        aom_internal_error(
            (*xd).error_info as *mut aom_internal_error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Prediction mode %d invalid with ref frame %d %d\0" as *const u8
                as *const core::ffi::c_char,
            (*mbmi).mode as i32,
            (*mbmi).ref_frame[0] as i32,
            (*mbmi).ref_frame[1] as i32,
        );
    }
    if is_compound == 0 && (*mbmi).mode as i32 != GLOBALMV as i32 {
        av1_find_best_ref_mvs(
            allow_hp,
            (ref_mvs[(*mbmi).ref_frame[0] as usize]).as_mut_ptr(),
            &raw mut *nearestmv.as_mut_ptr().offset(0),
            &raw mut *nearmv.as_mut_ptr().offset(0),
            (*features).cur_frame_force_integer_mv as i32,
        );
    }
    if is_compound != 0 && (*mbmi).mode as i32 != GLOBAL_GLOBALMV as i32 {
        let ref_mv_idx: i32 = (*mbmi).ref_mv_idx() as i32 + 1;
        nearestmv[0] = (*xd).ref_mv_stack[ref_frame as usize][0].this_mv;
        nearestmv[1] = (*xd).ref_mv_stack[ref_frame as usize][0].comp_mv;
        nearmv[0] = (*xd).ref_mv_stack[ref_frame as usize][ref_mv_idx as usize].this_mv;
        nearmv[1] = (*xd).ref_mv_stack[ref_frame as usize][ref_mv_idx as usize].comp_mv;
        lower_mv_precision(
            &raw mut (*nearestmv.as_mut_ptr().offset(0)).as_mv,
            allow_hp,
            (*features).cur_frame_force_integer_mv as i32,
        );
        lower_mv_precision(
            &raw mut (*nearestmv.as_mut_ptr().offset(1)).as_mv,
            allow_hp,
            (*features).cur_frame_force_integer_mv as i32,
        );
        lower_mv_precision(
            &raw mut (*nearmv.as_mut_ptr().offset(0)).as_mv,
            allow_hp,
            (*features).cur_frame_force_integer_mv as i32,
        );
        lower_mv_precision(
            &raw mut (*nearmv.as_mut_ptr().offset(1)).as_mv,
            allow_hp,
            (*features).cur_frame_force_integer_mv as i32,
        );
    } else if (*mbmi).ref_mv_idx() as i32 > 0 && (*mbmi).mode as i32 == NEARMV as i32 {
        nearmv[0] = (*xd).ref_mv_stack[(*mbmi).ref_frame[0] as usize]
            [(1 + (*mbmi).ref_mv_idx() as i32) as usize]
            .this_mv;
    }
    let mut ref_mv: [int_mv; 2] = [nearestmv[0], nearestmv[1]];
    if is_compound != 0 {
        let mut ref_mv_idx_0: i32 = (*mbmi).ref_mv_idx() as i32;
        if (*mbmi).mode as i32 == NEAR_NEWMV as i32 || (*mbmi).mode as i32 == NEW_NEARMV as i32 {
            ref_mv_idx_0 = 1 + (*mbmi).ref_mv_idx() as i32;
        }
        if compound_ref0_mode((*mbmi).mode) as i32 == NEWMV as i32 {
            ref_mv[0] = (*xd).ref_mv_stack[ref_frame as usize][ref_mv_idx_0 as usize].this_mv;
        }
        if compound_ref1_mode((*mbmi).mode) as i32 == NEWMV as i32 {
            ref_mv[1] = (*xd).ref_mv_stack[ref_frame as usize][ref_mv_idx_0 as usize].comp_mv;
        }
    } else if (*mbmi).mode as i32 == NEWMV as i32 {
        if (*dcb).ref_mv_count[ref_frame as usize] as i32 > 1 {
            ref_mv[0] =
                (*xd).ref_mv_stack[ref_frame as usize][(*mbmi).ref_mv_idx() as usize].this_mv;
        }
    }
    if (*mbmi).skip_mode() != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !((*mbmi).mode as i32 == NEAREST_NEARESTMV as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"mbmi->mode == NEAREST_NEARESTMV\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8 as *const core::ffi::c_char,
                1376 as u32,
                (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                    *b"read_inter_block_mode_info\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    let mv_corrupted_flag: i32 = (assign_mv(
        cm,
        xd,
        (*mbmi).mode,
        ((*mbmi).ref_frame).as_mut_ptr(),
        ((*mbmi).mv).as_mut_ptr(),
        ref_mv.as_mut_ptr(),
        nearestmv.as_mut_ptr(),
        nearmv.as_mut_ptr(),
        is_compound,
        allow_hp,
        r,
    ) == 0) as i32;
    aom_merge_corrupted_flag(&raw mut (*dcb).corrupted, mv_corrupted_flag);
    (*mbmi).set_use_wedge_interintra(0 as u8 as u8);
    if (*(*cm).seq_params).enable_interintra_compound as i32 != 0
        && (*mbmi).skip_mode() == 0
        && is_interintra_allowed(mbmi) != 0
    {
        let bsize_group: i32 = size_group_lookup[bsize as usize] as i32;
        let interintra: i32 = aom_read_symbol_(
            r,
            ((*ec_ctx).interintra_cdf[bsize_group as usize]).as_mut_ptr(),
            2,
        ) as i32;
        if cfg!(debug_assertions) as i32 != 0 && !((*mbmi).ref_frame[1] as i32 == NONE_FRAME as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"mbmi->ref_frame[1] == NONE_FRAME\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8 as *const core::ffi::c_char,
                1389 as u32,
                (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                    *b"read_inter_block_mode_info\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if interintra != 0 {
            let interintra_mode: INTERINTRA_MODE =
                read_interintra_mode(xd, r, bsize_group) as INTERINTRA_MODE;
            (*mbmi).ref_frame[1] = INTRA_FRAME as i32 as MV_REFERENCE_FRAME;
            (*mbmi).interintra_mode = interintra_mode;
            (*mbmi).angle_delta[PLANE_TYPE_Y as i32 as usize] = 0 as i8;
            (*mbmi).angle_delta[PLANE_TYPE_UV as i32 as usize] = 0 as i8;
            (*mbmi).filter_intra_mode_info.use_filter_intra = 0 as u8;
            if av1_is_wedge_used(bsize) != 0 {
                (*mbmi).set_use_wedge_interintra(aom_read_symbol_(
                    r,
                    ((*ec_ctx).wedge_interintra_cdf[bsize as usize]).as_mut_ptr(),
                    2,
                ) as u8 as u8);
                if (*mbmi).use_wedge_interintra() != 0 {
                    (*mbmi).interintra_wedge_index = aom_read_symbol_(
                        r,
                        ((*ec_ctx).wedge_idx_cdf[bsize as usize]).as_mut_ptr(),
                        16,
                    ) as i8;
                }
            }
        }
    }
    let mut ref_0: i32 = 0;
    while ref_0 < 1 + has_second_ref(mbmi) {
        let frame: MV_REFERENCE_FRAME = (*mbmi).ref_frame[ref_0 as usize];
        (*xd).block_ref_scale_factors[ref_0 as usize] = get_ref_scale_factors_const(cm, frame);
        ref_0 += 1;
    }
    (*mbmi).motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    if is_motion_variation_allowed_bsize((*mbmi).bsize) != 0
        && (*mbmi).skip_mode() == 0
        && has_second_ref(mbmi) == 0
    {
        (*mbmi).num_proj_ref = av1_findSamples(cm, xd, pts.as_mut_ptr(), pts_inref.as_mut_ptr());
    }
    av1_count_overlappable_neighbors(cm, xd);
    if (*mbmi).ref_frame[1] as i32 != INTRA_FRAME as i32 {
        (*mbmi).motion_mode = read_motion_mode(cm, xd, mbmi, r);
    }
    (*mbmi).set_comp_group_idx(0 as u8 as u8);
    (*mbmi).set_compound_idx(1 as u8 as u8);
    (*mbmi).interinter_comp.type_0 = COMPOUND_AVERAGE as i32 as COMPOUND_TYPE;
    if has_second_ref(mbmi) != 0 && (*mbmi).skip_mode() == 0 {
        let masked_compound_used: i32 = (is_any_masked_compound_used(bsize) != 0
            && (*(*cm).seq_params).enable_masked_compound as i32 != 0)
            as i32;
        if masked_compound_used != 0 {
            let ctx_comp_group_idx: i32 = get_comp_group_idx_context(xd) as i32;
            (*mbmi).set_comp_group_idx(aom_read_symbol_(
                r,
                ((*ec_ctx).comp_group_idx_cdf[ctx_comp_group_idx as usize]).as_mut_ptr(),
                2,
            ) as u8 as u8);
        }
        if (*mbmi).comp_group_idx() as i32 == 0 {
            if (*(*cm).seq_params).order_hint_info.enable_dist_wtd_comp != 0 {
                let comp_index_ctx: i32 = get_comp_index_context(cm, xd) as i32;
                (*mbmi).set_compound_idx(aom_read_symbol_(
                    r,
                    ((*ec_ctx).compound_index_cdf[comp_index_ctx as usize]).as_mut_ptr(),
                    2,
                ) as u8 as u8);
                (*mbmi).interinter_comp.type_0 = (if (*mbmi).compound_idx() as i32 != 0 {
                    COMPOUND_AVERAGE as i32
                } else {
                    COMPOUND_DISTWTD as i32
                }) as COMPOUND_TYPE;
            } else {
                (*mbmi).set_compound_idx(1 as u8 as u8);
                (*mbmi).interinter_comp.type_0 = COMPOUND_AVERAGE as i32 as COMPOUND_TYPE;
            }
        } else {
            if cfg!(debug_assertions) as i32 != 0
                && !((*cm).current_frame.reference_mode as i32 != SINGLE_REFERENCE as i32
                    && is_inter_compound_mode((*mbmi).mode) != 0
                    && (*mbmi).motion_mode as i32 == SIMPLE_TRANSLATION as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"cm->current_frame.reference_mode != SINGLE_REFERENCE && is_inter_compound_mode(mbmi->mode) && mbmi->motion_mode == SIMPLE_TRANSLATION\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1455 as u32,
                    (::core::mem::transmute::<
                        [u8; 27],
                        [core::ffi::c_char; 27],
                    >(*b"read_inter_block_mode_info\0"))
                        .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0 && masked_compound_used == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"masked_compound_used\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1456 as u32,
                    (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                        *b"read_inter_block_mode_info\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if is_interinter_compound_used(COMPOUND_WEDGE as i32 as COMPOUND_TYPE, bsize) != 0 {
                (*mbmi).interinter_comp.type_0 = (COMPOUND_WEDGE as i32
                    + aom_read_symbol_(
                        r,
                        ((*ec_ctx).compound_type_cdf[bsize as usize]).as_mut_ptr(),
                        MASKED_COMPOUND_TYPES as i32,
                    )) as COMPOUND_TYPE;
            } else {
                (*mbmi).interinter_comp.type_0 = COMPOUND_DIFFWTD as i32 as COMPOUND_TYPE;
            }
            if (*mbmi).interinter_comp.type_0 as i32 == COMPOUND_WEDGE as i32 {
                if cfg!(debug_assertions) as i32 != 0
                    && is_interinter_compound_used(COMPOUND_WEDGE as i32 as COMPOUND_TYPE, bsize)
                        == 0
                {
                    crate::platform::ferrisma_assert_fail(
                        b"is_interinter_compound_used(COMPOUND_WEDGE, bsize)\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1469 as u32,
                        (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                            *b"read_inter_block_mode_info\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*mbmi).interinter_comp.wedge_index = aom_read_symbol_(
                    r,
                    ((*ec_ctx).wedge_idx_cdf[bsize as usize]).as_mut_ptr(),
                    16,
                ) as i8;
                (*mbmi).interinter_comp.wedge_sign = aom_read_bit_(r) as i8;
            } else {
                if cfg!(debug_assertions) as i32 != 0
                    && !((*mbmi).interinter_comp.type_0 as i32 == COMPOUND_DIFFWTD as i32)
                {
                    crate::platform::ferrisma_assert_fail(
                        b"mbmi->interinter_comp.type == COMPOUND_DIFFWTD\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/decoder/decodemv.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1474 as u32,
                        (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                            *b"read_inter_block_mode_info\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*mbmi).interinter_comp.mask_type = aom_read_literal_(r, 1) as DIFFWTD_MASK_TYPE;
            }
        }
    }
    read_mb_interp_filter(
        xd,
        (*features).interp_filter,
        (*(*cm).seq_params).enable_dual_filter != 0,
        mbmi,
        r,
    );
    if (*mbmi).motion_mode as i32 == WARPED_CAUSAL as i32 {
        let mi_row: i32 = (*xd).mi_row;
        let mi_col: i32 = (*xd).mi_col;
        (*mbmi).wm_params.wmtype = AFFINE as i32 as TransformationType;
        (*mbmi).wm_params.invalid = 0 as i8;
        if (*mbmi).num_proj_ref as i32 > 1 {
            (*mbmi).num_proj_ref = av1_selectSamples(
                &raw mut (*((*mbmi).mv).as_mut_ptr().offset(0)).as_mv,
                pts.as_mut_ptr(),
                pts_inref.as_mut_ptr(),
                (*mbmi).num_proj_ref as i32,
                bsize,
            );
        }
        if av1_find_projection(
            (*mbmi).num_proj_ref as i32,
            pts.as_mut_ptr(),
            pts_inref.as_mut_ptr(),
            bsize,
            (*mbmi).mv[0].as_mv.row as i32,
            (*mbmi).mv[0].as_mv.col as i32,
            &raw mut (*mbmi).wm_params,
            mi_row,
            mi_col,
        ) != 0
        {
            (*mbmi).wm_params.invalid = 1 as i8;
        }
    }
    (*xd).cfl.store_y = store_cfl_required(cm, xd) as i32;
}
unsafe extern "C-unwind" fn read_inter_frame_mode_info(
    pbi: *mut AV1Decoder,
    dcb: *mut DecoderCodingBlock,
    r: *mut aom_reader,
) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mut inter_block: i32 = 1;
    (*mbmi).mv[0].as_int = 0 as u32;
    (*mbmi).mv[1].as_int = 0 as u32;
    (*mbmi).set_segment_id(read_inter_segment_id(cm, xd, 1, r) as u8 as u8);
    (*mbmi).set_skip_mode(read_skip_mode(cm, xd, (*mbmi).segment_id() as i32, r) as u8 as u8);
    if (*mbmi).skip_mode() != 0 {
        (*mbmi).skip_txfm = 1 as u8;
    } else {
        (*mbmi).skip_txfm = read_skip_txfm(cm, xd, (*mbmi).segment_id() as i32, r) as u8;
    }
    if (*cm).seg.segid_preskip == 0 {
        (*mbmi).set_segment_id(read_inter_segment_id(cm, xd, 0, r) as u8 as u8);
    }
    read_cdef(cm, r, xd);
    read_delta_q_params(cm, xd, r);
    if (*mbmi).skip_mode() == 0 {
        inter_block = read_is_inter_block(cm, xd, (*mbmi).segment_id() as i32, r);
    }
    (*mbmi).current_qindex = (*xd).current_base_qindex;
    (*xd).above_txfm_context = (*((*cm).above_contexts.txfm).offset((*xd).tile.tile_row as isize))
        .offset((*xd).mi_col as isize);
    (*xd).left_txfm_context = ((*xd).left_txfm_context_buffer)
        .as_mut_ptr()
        .offset(((*xd).mi_row & MAX_MIB_MASK) as isize);
    if inter_block != 0 {
        read_inter_block_mode_info(pbi, dcb, mbmi, r);
    } else {
        read_intra_block_mode_info(cm, xd, mbmi, r);
    };
}
unsafe extern "C-unwind" fn intra_copy_frame_mvs(
    cm: *mut AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    mut x_mis: i32,
    mut y_mis: i32,
) {
    let frame_mvs_stride: i32 = (*cm).mi_params.mi_cols + (1 << 1 >> 1) >> 1;
    let mut frame_mvs: *mut MV_REF = ((*(*cm).cur_frame).mvs)
        .offset(((mi_row >> 1) * frame_mvs_stride) as isize)
        .offset((mi_col >> 1) as isize);
    x_mis = x_mis + (1 << 1 >> 1) >> 1;
    y_mis = y_mis + (1 << 1 >> 1) >> 1;
    let mut h: i32 = 0;
    while h < y_mis {
        let mut mv: *mut MV_REF = frame_mvs;
        let mut w: i32 = 0;
        while w < x_mis {
            (*mv).ref_frame = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
            mv = mv.offset(1);
            w += 1;
        }
        frame_mvs = frame_mvs.offset(frame_mvs_stride as isize);
        h += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_read_mode_info")]
pub unsafe extern "C-unwind" fn av1_read_mode_info(
    pbi: *mut AV1Decoder,
    dcb: *mut DecoderCodingBlock,
    r: *mut aom_reader,
    x_mis: i32,
    y_mis: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*dcb).xd;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    (*mi).set_use_intrabc(0 as u8 as u8);
    if frame_is_intra_only(cm) != 0 {
        read_intra_frame_mode_info(cm, dcb, r);
        if (*(*cm).seq_params).order_hint_info.enable_ref_frame_mvs != 0 {
            intra_copy_frame_mvs(cm, (*xd).mi_row, (*xd).mi_col, x_mis, y_mis);
        }
    } else {
        read_inter_frame_mode_info(pbi, dcb, r);
        if (*(*cm).seq_params).order_hint_info.enable_ref_frame_mvs != 0 {
            av1_copy_frame_mvs(cm, mi, (*xd).mi_row, (*xd).mi_col, x_mis, y_mis);
        }
    };
}

#[cfg(feature = "port-test-bridges")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_port_aom_inline_aom_ceil_log2"
)]
pub unsafe extern "C-unwind" fn port_aom_inline_aom_ceil_log2(n: i32) -> i32 {
    aom_ceil_log2(n)
}

#[cfg(feature = "port-test-bridges")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_port_aom_inline_av1_is_dv_valid"
)]
pub unsafe extern "C-unwind" fn port_aom_inline_av1_is_dv_valid(
    dv: MV,
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    mib_size_log2: i32,
) -> i32 {
    av1_is_dv_valid(dv, cm, xd, mi_row, mi_col, bsize, mib_size_log2)
}
