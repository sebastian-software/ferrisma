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

// Ported from upstream/aom/av1/encoder/nonrd_pickmode.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::aom_convolve::aom_convolve_copy_c;
use crate::aom_dsp::aom_dsp_rtcd::{aom_get_var_sse_sum_16x16_dual, aom_get_var_sse_sum_8x8_quad};
use crate::av1::common::blockd::{av1_above_block_mode, av1_left_block_mode};
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::mvref_common::{av1_findSamples, av1_find_mv_refs, av1_selectSamples};
use crate::av1::common::pred_common::{
    av1_get_comp_reference_type_context, av1_get_intra_inter_context,
};
use crate::av1::common::reconinter::av1_count_overlappable_neighbors;
use crate::av1::common::scale::av1_setup_scale_factors_for_frame;
use crate::av1::common::warped_motion::av1_find_projection;
use crate::av1::encoder::av1_noise_estimate::av1_noise_estimate_extract_level;
use crate::av1::encoder::encodemb::av1_foreach_transformed_block_in_plane;
use crate::av1::encoder::encodemv::{av1_find_best_ref_mvs_from_stack, av1_get_ref_mv};
use crate::av1::encoder::intra_mode_search::av1_search_palette_mode_luma;
use crate::av1::encoder::mcomp::{
    av1_find_best_sub_pixel_tree_pruned_more, av1_full_pixel_search, av1_init_motion_compensation,
    av1_int_pro_motion_estimation, av1_intrabc_hash_search, av1_make_default_fullpel_ms_params,
    av1_make_default_subpel_ms_params, av1_mv_bit_cost, av1_refine_warped_mv,
    av1_set_ms_to_intra_mode,
};
use crate::av1::encoder::nonrd_opt::{
    av1_block_yrd, av1_block_yrd_idtx, av1_estimate_block_intra, av1_estimate_intra_mode,
    av1_model_rd_for_sb_uv,
};
use crate::av1::encoder::rd::{
    av1_get_scaled_ref_frame, av1_get_switchable_rate, av1_model_rd_curvfit, av1_mv_pred,
    av1_setup_pred_block,
};
use crate::av1::encoder::reconinter_enc::{
    av1_enc_build_inter_predictor, av1_enc_build_inter_predictor_y_nonrd,
};
use crate::av1::encoder::types::*;
use crate::av1::encoder::var_based_part::{
    av1_get_force_skip_low_temp_var, av1_get_force_skip_low_temp_var_small_sb,
};
use crate::platform::libm::log2;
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
static mi_size_wide_log2: [u8; 22] = [
    0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 0, 2, 1, 3, 2, 4,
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
static max_txsize_lookup: [TX_SIZE; 22] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
];
static txsize_to_bsize: [BLOCK_SIZE; 19] = [
    BLOCK_4X4,
    BLOCK_8X8,
    BLOCK_16X16,
    BLOCK_32X32,
    BLOCK_64X64,
    BLOCK_4X8,
    BLOCK_8X4,
    BLOCK_8X16,
    BLOCK_16X8,
    BLOCK_16X32,
    BLOCK_32X16,
    BLOCK_32X64,
    BLOCK_64X32,
    BLOCK_4X16,
    BLOCK_16X4,
    BLOCK_8X32,
    BLOCK_32X8,
    BLOCK_16X64,
    BLOCK_64X16,
];
static tx_mode_to_biggest_tx_size: [TX_SIZE; 3] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
    TX_64X64 as i32 as TX_SIZE,
];
static intra_mode_context: [i32; 13] = [0, 1, 2, 3, 4, 4, 4, 4, 3, 0, 1, 2, 0];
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
unsafe extern "C-unwind" fn convert_fullmv_to_mv(mv: *mut int_mv) {
    (*mv).as_mv = get_mv_from_fullmv(&raw mut (*mv).as_fullmv);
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
#[inline]
unsafe extern "C-unwind" fn get_conv_params_no_round(
    cmp_index: i32,
    plane: i32,
    dst: *mut CONV_BUF_TYPE,
    dst_stride: i32,
    is_compound: i32,
    bd: i32,
) -> ConvolveParams {
    let mut conv_params: ConvolveParams = ConvolveParams {
        do_average: 0,
        dst: 0 as *mut CONV_BUF_TYPE,
        dst_stride: 0,
        round_0: 0,
        round_1: 0,
        plane: 0,
        is_compound: 0,
        use_dist_wtd_comp_avg: 0,
        fwd_offset: 0,
        bck_offset: 0,
    };
    if cfg!(debug_assertions) as i32 != 0 && !(cmp_index == 0 || is_compound != 0) {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cmp_index, is_compound)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/convolve.h\0" as *const u8 as *const core::ffi::c_char,
            73 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"get_conv_params_no_round\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    conv_params.is_compound = is_compound;
    conv_params.use_dist_wtd_comp_avg = 0;
    conv_params.round_0 = ROUND0_BITS;
    conv_params.round_1 = if is_compound != 0 {
        COMPOUND_ROUND1_BITS
    } else {
        2 * FILTER_BITS - conv_params.round_0
    };
    let intbufrange: i32 = bd + FILTER_BITS - conv_params.round_0 + 2;
    if cfg!(debug_assertions) as i32 != 0 && !(!(bd < 12) || intbufrange <= 16) {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(bd < 12, intbufrange <= 16)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/convolve.h\0" as *const u8 as *const core::ffi::c_char,
            82 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"get_conv_params_no_round\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if intbufrange > 16 {
        conv_params.round_0 += intbufrange - 16;
        if is_compound == 0 {
            conv_params.round_1 -= intbufrange - 16;
        }
    }
    conv_params.dst = dst;
    conv_params.dst_stride = dst_stride;
    conv_params.plane = plane;
    conv_params.do_average = cmp_index;
    return conv_params;
}
#[inline]
unsafe extern "C-unwind" fn get_conv_params(
    do_average: i32,
    plane: i32,
    bd: i32,
) -> ConvolveParams {
    return get_conv_params_no_round(do_average, plane, 0 as *mut CONV_BUF_TYPE, 0, 0, bd);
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
unsafe extern "C-unwind" fn init_subpel_params(
    src_mv: *const MV,
    inter_pred_params: *mut InterPredParams,
    subpel_params: *mut SubpelParams,
    width: i32,
    height: i32,
) {
    let sf: *const scale_factors = (*inter_pred_params).scale_factors;
    let ssx: i32 = (*inter_pred_params).subsampling_x;
    let ssy: i32 = (*inter_pred_params).subsampling_y;
    let mut orig_pos_y: i32 = (*inter_pred_params).pix_row << SUBPEL_BITS;
    orig_pos_y += (*src_mv).row as i32 * (1 << 1 - ssy);
    let mut orig_pos_x: i32 = (*inter_pred_params).pix_col << SUBPEL_BITS;
    orig_pos_x += (*src_mv).col as i32 * (1 << 1 - ssx);
    let is_scaled: i32 = av1_is_scaled(sf) as i32;
    let mut pos_x: i32 = 0;
    let mut pos_y: i32 = 0;
    if (is_scaled == 0) as i32 as core::ffi::c_long != 0 {
        pos_y = av1_unscaled_value(orig_pos_y, sf);
        pos_x = av1_unscaled_value(orig_pos_x, sf);
    } else {
        pos_y = av1_scaled_y(orig_pos_y, sf);
        pos_x = av1_scaled_x(orig_pos_x, sf);
    }
    pos_x += SCALE_EXTRA_OFF;
    pos_y += SCALE_EXTRA_OFF;
    let bottom: i32 = height + AOM_INTERP_EXTEND << SCALE_SUBPEL_BITS;
    let right: i32 = width + AOM_INTERP_EXTEND << SCALE_SUBPEL_BITS;
    pos_y = clamp(pos_y, (*inter_pred_params).top, bottom);
    pos_x = clamp(pos_x, (*inter_pred_params).left, right);
    (*subpel_params).pos_x = pos_x;
    (*subpel_params).pos_y = pos_y;
    (*subpel_params).subpel_x = pos_x & SCALE_SUBPEL_MASK;
    (*subpel_params).subpel_y = pos_y & SCALE_SUBPEL_MASK;
    (*subpel_params).xs = (*sf).x_step_q4;
    (*subpel_params).ys = (*sf).y_step_q4;
}
#[inline]
unsafe extern "C-unwind" fn init_inter_mode_params(
    src_mv: *const MV,
    inter_pred_params: *mut InterPredParams,
    subpel_params: *mut SubpelParams,
    sf: *const scale_factors,
    width: i32,
    height: i32,
) {
    (*inter_pred_params).scale_factors = sf;
    init_subpel_params(src_mv, inter_pred_params, subpel_params, width, height);
}
#[inline]
unsafe extern "C-unwind" fn init_inter_block_params(
    inter_pred_params: *mut InterPredParams,
    block_width: i32,
    block_height: i32,
    pix_row: i32,
    pix_col: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    bit_depth: i32,
    use_hbd_buf: i32,
    is_intrabc: i32,
) {
    (*inter_pred_params).block_width = block_width;
    (*inter_pred_params).block_height = block_height;
    (*inter_pred_params).pix_row = pix_row;
    (*inter_pred_params).pix_col = pix_col;
    (*inter_pred_params).subsampling_x = subsampling_x;
    (*inter_pred_params).subsampling_y = subsampling_y;
    (*inter_pred_params).bit_depth = bit_depth;
    (*inter_pred_params).use_hbd_buf = use_hbd_buf;
    (*inter_pred_params).is_intrabc = is_intrabc;
    (*inter_pred_params).mode = TRANSLATION_PRED;
    (*inter_pred_params).comp_mode = UNIFORM_SINGLE;
    (*inter_pred_params).top =
        -((AOM_BORDER_IN_PIXELS >> subsampling_y) - AOM_INTERP_EXTEND << SCALE_SUBPEL_BITS);
    (*inter_pred_params).left =
        -((AOM_BORDER_IN_PIXELS >> subsampling_x) - AOM_INTERP_EXTEND << SCALE_SUBPEL_BITS);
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
unsafe extern "C-unwind" fn av1_allow_intrabc(cm: *const AV1_COMMON) -> i32 {
    return (frame_is_intra_only(cm) != 0
        && (*cm).features.allow_screen_content_tools as i32 != 0
        && (*cm).features.allow_intrabc as i32 != 0) as i32;
}
#[inline]
extern "C-unwind" fn cyclic_refresh_segment_id_boosted(segment_id: i32) -> i32 {
    return (segment_id == CR_SEGMENT_ID_BOOST1 || segment_id == CR_SEGMENT_ID_BOOST2) as i32;
}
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
extern "C-unwind" fn rd_less_than_thresh(best_rd: i64, thresh: i64, thresh_fact: i32) -> i32 {
    return (best_rd < thresh * thresh_fact as i64 >> 5 || thresh == i32::MAX as i64) as i32;
}
static search_method_lookup: [SEARCH_METHODS; 9] = [
    DIAMOND as i32 as SEARCH_METHODS,
    NSTEP as i32 as SEARCH_METHODS,
    NSTEP_8PT as i32 as SEARCH_METHODS,
    CLAMPED_DIAMOND as i32 as SEARCH_METHODS,
    HEX as i32 as SEARCH_METHODS,
    BIGDIA as i32 as SEARCH_METHODS,
    BIGDIA as i32 as SEARCH_METHODS,
    BIGDIA as i32 as SEARCH_METHODS,
    BIGDIA as i32 as SEARCH_METHODS,
];
#[inline]
unsafe extern "C-unwind" fn av1_refresh_search_site_config(
    ss_cfg_buf: *mut search_site_config,
    mut search_method: SEARCH_METHODS,
    ref_stride: i32,
) {
    let level: i32 = (search_method as i32 == NSTEP_8PT as i32
        || search_method as i32 == CLAMPED_DIAMOND as i32) as i32;
    search_method = search_method_lookup[search_method as usize];
    (av1_init_motion_compensation[search_method as usize]).expect("non-null function pointer")(
        &raw mut *ss_cfg_buf.offset(search_method as isize),
        ref_stride,
        level,
    );
}
#[inline]
unsafe extern "C-unwind" fn av1_is_subpelmv_in_range(
    mv_limits: *const SubpelMvLimits,
    mv: MV,
) -> i32 {
    return (mv.col as i32 >= (*mv_limits).col_min
        && mv.col as i32 <= (*mv_limits).col_max
        && mv.row as i32 >= (*mv_limits).row_min
        && mv.row as i32 <= (*mv_limits).row_max) as i32;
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
unsafe extern "C-unwind" fn is_lossless_requested(rc_cfg: *const RateControlCfg) -> i32 {
    return ((*rc_cfg).best_allowed_q == 0 && (*rc_cfg).worst_allowed_q == 0) as i32;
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
unsafe extern "C-unwind" fn is_one_pass_rt_lag_params(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
        && (*cpi).oxcf.gf_cfg.lag_in_frames > 0
        && (*cpi).oxcf.mode as i32 == REALTIME as i32) as i32;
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
extern "C-unwind" fn get_chessboard_index(frame_index: i32) -> i32 {
    return frame_index & 0x1;
}
#[inline]
unsafe extern "C-unwind" fn cond_cost_list(cpi: *const AV1_COMP, cost_list: *mut i32) -> *mut i32 {
    let use_cost_list: i32 = ((*cpi).sf.mv_sf.subpel_search_method as i32 != SUBPEL_TREE as i32
        && (*cpi).sf.mv_sf.use_fullpel_costlist != 0) as i32;
    return if use_cost_list != 0 {
        cost_list
    } else {
        0 as *mut i32
    };
}
#[inline]
unsafe extern "C-unwind" fn warped_motion_update_num_proj_ref(
    cpi: *const AV1_COMP,
    mi: *const MB_MODE_INFO,
) -> i32 {
    return ((*cpi).oxcf.motion_mode_cfg.allow_warped_motion as i32 != 0
        && is_inter_block(mi) != 0
        && (*mi).skip_mode() == 0
        && is_motion_variation_allowed_bsize((*mi).bsize) != 0
        && has_second_ref(mi) == 0) as i32;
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
extern "C-unwind" fn is_mode_intra(mode: PREDICTION_MODE) -> i32 {
    return ((mode as i32) < INTRA_MODE_END as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_copy_usable_ref_mv_stack_and_weight(
    xd: *const MACROBLOCKD,
    mbmi_ext: *mut MB_MODE_INFO_EXT,
    ref_frame: MV_REFERENCE_FRAME,
) {
    memcpy(
        ((*mbmi_ext).weight[ref_frame as usize]).as_mut_ptr() as *mut core::ffi::c_void,
        ((*xd).weight[ref_frame as usize]).as_ptr() as *const core::ffi::c_void,
        (USABLE_REF_MV_STACK_SIZE as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
    );
    memcpy(
        ((*mbmi_ext).ref_mv_stack[ref_frame as usize]).as_mut_ptr() as *mut core::ffi::c_void,
        ((*xd).ref_mv_stack[ref_frame as usize]).as_ptr() as *const core::ffi::c_void,
        (USABLE_REF_MV_STACK_SIZE as usize)
            .wrapping_mul(::core::mem::size_of::<CANDIDATE_MV>() as usize),
    );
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
unsafe extern "C-unwind" fn av1_get_search_site_config(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mut search_method: SEARCH_METHODS,
) -> *const search_site_config {
    let ref_stride: i32 = (*x).e_mbd.plane[0].pre[0].stride;
    let mv_search_params: *const MotionVectorSearchParams = &(*cpi).mv_search_params;
    if ref_stride
        == (*((*mv_search_params).search_site_cfg[SS_CFG_SRC as i32 as usize]).as_ptr()).stride
    {
        return ((*mv_search_params).search_site_cfg[SS_CFG_SRC as i32 as usize]).as_ptr();
    } else if ref_stride
        == (*((*mv_search_params).search_site_cfg[SS_CFG_LOOKAHEAD as i32 as usize]).as_ptr())
            .stride
    {
        return ((*mv_search_params).search_site_cfg[SS_CFG_LOOKAHEAD as i32 as usize]).as_ptr();
    }
    search_method = search_method_lookup[search_method as usize];
    if cfg!(debug_assertions) as i32 != 0
        && !(search_method_lookup[search_method as usize] as i32 == search_method as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"search_method_lookup[search_method] == search_method && \"The search_method_lookup table should be idempotent.\"\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/motion_search_facade.h\0" as *const u8
                as *const core::ffi::c_char,
            88 as u32,
            (::core::mem::transmute::<
                [u8; 27],
                [core::ffi::c_char; 27],
            >(*b"av1_get_search_site_config\0"))
                .as_ptr(),
        );
    } else {
    };
    if ref_stride != (*x).search_site_cfg_buf[search_method as usize].stride {
        av1_refresh_search_site_config(
            ((*x).search_site_cfg_buf).as_mut_ptr(),
            search_method,
            ref_stride,
        );
    }
    return ((*x).search_site_cfg_buf).as_mut_ptr();
}
#[inline]
unsafe extern "C-unwind" fn av1_get_faster_search_method(
    search_method: SEARCH_METHODS,
) -> SEARCH_METHODS {
    match search_method as i32 {
        1 => return DIAMOND as i32 as SEARCH_METHODS,
        2 => return DIAMOND as i32 as SEARCH_METHODS,
        0 => return BIGDIA as i32 as SEARCH_METHODS,
        3 => return BIGDIA as i32 as SEARCH_METHODS,
        5 => return HEX as i32 as SEARCH_METHODS,
        4 => return FAST_DIAMOND as i32 as SEARCH_METHODS,
        6 => return VFAST_DIAMOND as i32 as SEARCH_METHODS,
        7 => return FAST_BIGDIA as i32 as SEARCH_METHODS,
        8 => return VFAST_DIAMOND as i32 as SEARCH_METHODS,
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid search method!\"\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/motion_search_facade.h\0" as *const u8
                        as *const core::ffi::c_char,
                    115 as u32,
                    (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                        *b"av1_get_faster_search_method\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return DIAMOND as i32 as SEARCH_METHODS;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_get_default_mv_search_method(
    x: *const MACROBLOCK,
    mv_sf: *const MV_SPEED_FEATURES,
    bsize: BLOCK_SIZE,
) -> SEARCH_METHODS {
    let mut search_method: SEARCH_METHODS = (*mv_sf).search_method;
    let sf_blk_search_method: i32 = (*mv_sf).use_bsize_dependent_search_method;
    let min_dim: i32 =
        if (block_size_wide[bsize as usize] as i32) < block_size_high[bsize as usize] as i32 {
            block_size_wide[bsize as usize] as i32
        } else {
            block_size_high[bsize as usize] as i32
        };
    let qband: i32 = (*x).qindex >> QINDEX_BITS - 2;
    let min_dim_th: [i32; 4] = [128, 64, 32, 16];
    let mut use_faster_search_method: bool = 0 != 0;
    if sf_blk_search_method >= 1 && sf_blk_search_method <= 3 {
        use_faster_search_method = min_dim >= min_dim_th[(sf_blk_search_method - 1) as usize];
    } else if sf_blk_search_method == 4 {
        use_faster_search_method = min_dim >= min_dim_th[(sf_blk_search_method - 1) as usize]
            && (*x).content_state_sb.source_sad_nonrd as u32 <= kMedSad as i32 as u32
            && qband < 3;
    }
    if use_faster_search_method {
        search_method = av1_get_faster_search_method(search_method);
    }
    return search_method;
}
#[inline]
unsafe extern "C-unwind" fn av1_copy_mbmi_ext_to_mbmi_ext_frame(
    mbmi_ext_best: *mut MB_MODE_INFO_EXT_FRAME,
    mbmi_ext: *const MB_MODE_INFO_EXT,
    ref_frame_type: u8,
) {
    memcpy(
        ((*mbmi_ext_best).ref_mv_stack).as_mut_ptr() as *mut core::ffi::c_void,
        ((*mbmi_ext).ref_mv_stack[ref_frame_type as usize]).as_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[CANDIDATE_MV; 4]>() as usize,
    );
    memcpy(
        ((*mbmi_ext_best).weight).as_mut_ptr() as *mut core::ffi::c_void,
        ((*mbmi_ext).weight[ref_frame_type as usize]).as_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[u16; 4]>() as usize,
    );
    (*mbmi_ext_best).mode_context = (*mbmi_ext).mode_context[ref_frame_type as usize];
    (*mbmi_ext_best).ref_mv_count = (*mbmi_ext).ref_mv_count[ref_frame_type as usize];
    memcpy(
        ((*mbmi_ext_best).global_mvs).as_mut_ptr() as *mut core::ffi::c_void,
        ((*mbmi_ext).global_mvs).as_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[int_mv; 8]>() as usize,
    );
}
static b_width_log2_lookup: [u8; 16] = [0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5];
static b_height_log2_lookup: [u8; 16] = [0, 1, 0, 1, 2, 1, 2, 3, 2, 3, 4, 3, 4, 5, 4, 5];
static intra_mode_list: [PREDICTION_MODE; 4] = [
    DC_PRED as i32 as PREDICTION_MODE,
    V_PRED as i32 as PREDICTION_MODE,
    H_PRED as i32 as PREDICTION_MODE,
    SMOOTH_PRED as i32 as PREDICTION_MODE,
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
static ref_mode_set: [REF_MODE; 12] = [
    {
        let init = REF_MODE {
            ref_frame: LAST_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: LAST_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: LAST_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: LAST_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as i32 as PREDICTION_MODE,
        };
        init
    },
];
static ref_mode_set_full: [REF_MODE; 28] = [
    {
        let init = REF_MODE {
            ref_frame: LAST_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: LAST_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: LAST_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: LAST_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARESTMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEARMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: GLOBALMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = REF_MODE {
            ref_frame: ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            pred_mode: NEWMV as i32 as PREDICTION_MODE,
        };
        init
    },
];
static comp_ref_mode_set: [COMP_REF_MODE; 6] = [
    {
        let init = COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
            pred_mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
            pred_mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
            pred_mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
            pred_mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
            pred_mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
            pred_mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
        };
        init
    },
];
static comp_ref_mode_set_full: [COMP_REF_MODE; 10] = [
    {
        let init = COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
            pred_mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
            pred_mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
            pred_mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
            pred_mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
            pred_mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
            pred_mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
            pred_mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
            pred_mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
            pred_mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
        };
        init
    },
    {
        let init = COMP_REF_MODE {
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
            pred_mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
        };
        init
    },
];
static filters_ref_set: [int_interpfilters; 9] = [
    int_interpfilters {
        as_filters: {
            let init = InterpFilters {
                y_filter: EIGHTTAP_REGULAR as i32 as u16,
                x_filter: EIGHTTAP_REGULAR as i32 as u16,
            };
            init
        },
    },
    int_interpfilters {
        as_filters: {
            let init = InterpFilters {
                y_filter: EIGHTTAP_SMOOTH as i32 as u16,
                x_filter: EIGHTTAP_SMOOTH as i32 as u16,
            };
            init
        },
    },
    int_interpfilters {
        as_filters: {
            let init = InterpFilters {
                y_filter: EIGHTTAP_REGULAR as i32 as u16,
                x_filter: EIGHTTAP_SMOOTH as i32 as u16,
            };
            init
        },
    },
    int_interpfilters {
        as_filters: {
            let init = InterpFilters {
                y_filter: EIGHTTAP_SMOOTH as i32 as u16,
                x_filter: EIGHTTAP_REGULAR as i32 as u16,
            };
            init
        },
    },
    int_interpfilters {
        as_filters: {
            let init = InterpFilters {
                y_filter: MULTITAP_SHARP as i32 as u16,
                x_filter: MULTITAP_SHARP as i32 as u16,
            };
            init
        },
    },
    int_interpfilters {
        as_filters: {
            let init = InterpFilters {
                y_filter: EIGHTTAP_REGULAR as i32 as u16,
                x_filter: MULTITAP_SHARP as i32 as u16,
            };
            init
        },
    },
    int_interpfilters {
        as_filters: {
            let init = InterpFilters {
                y_filter: MULTITAP_SHARP as i32 as u16,
                x_filter: EIGHTTAP_REGULAR as i32 as u16,
            };
            init
        },
    },
    int_interpfilters {
        as_filters: {
            let init = InterpFilters {
                y_filter: EIGHTTAP_SMOOTH as i32 as u16,
                x_filter: MULTITAP_SHARP as i32 as u16,
            };
            init
        },
    },
    int_interpfilters {
        as_filters: {
            let init = InterpFilters {
                y_filter: MULTITAP_SHARP as i32 as u16,
                x_filter: EIGHTTAP_SMOOTH as i32 as u16,
            };
            init
        },
    },
];
#[inline]
unsafe extern "C-unwind" fn get_model_rd_flag(
    cpi: *const AV1_COMP,
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let large_block: i32 = (bsize as i32 >= BLOCK_32X32 as i32) as i32;
    return ((*cpi).oxcf.rc_cfg.mode as u32 == AOM_CBR as i32 as u32
        && large_block != 0
        && cyclic_refresh_segment_id_boosted((**((*xd).mi).offset(0)).segment_id() as i32) == 0
        && (*cm).quant_params.base_qindex != 0
        && !(*cpi).oxcf.use_highbitdepth) as i32;
}
#[inline]
unsafe extern "C-unwind" fn find_predictors(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    ref_frame: MV_REFERENCE_FRAME,
    frame_mv: *mut [int_mv; 8],
    yv12_mb: *mut [buf_2d; 3],
    bsize: BLOCK_SIZE,
    force_skip_low_temp_var: i32,
    skip_pred_mv: i32,
    use_scaled_ref_frame: *mut bool,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mbmi_ext: *mut MB_MODE_INFO_EXT = &raw mut (*x).mbmi_ext;
    let ref_0: *const YV12_BUFFER_CONFIG = get_ref_frame_yv12_buf(cm, ref_frame);
    let ref_is_scaled: bool = (*ref_0).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
        != (*cm).height
        || (*ref_0).c2rust_unnamed_1.c2rust_unnamed.y_crop_width != (*cm).width;
    let scaled_ref: *const YV12_BUFFER_CONFIG = av1_get_scaled_ref_frame(cpi, ref_frame as i32);
    let yv12: *const YV12_BUFFER_CONFIG = if ref_is_scaled as i32 != 0 && !scaled_ref.is_null() {
        scaled_ref
    } else {
        ref_0
    };
    let num_planes: i32 = av1_num_planes(cm) as i32;
    (*x).pred_mv_sad[ref_frame as usize] = i32::MAX;
    (*x).pred_mv0_sad[ref_frame as usize] = i32::MAX;
    (*x).pred_mv1_sad[ref_frame as usize] = i32::MAX;
    (*frame_mv.offset(NEWMV as i32 as isize))[ref_frame as usize].as_int = INVALID_MV as u32;
    if cfg!(debug_assertions) as i32 != 0 && yv12.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"yv12 != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_opt.h\0" as *const u8 as *const core::ffi::c_char,
            486 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"find_predictors\0"))
                .as_ptr(),
        );
    } else {
    };
    if !yv12.is_null() {
        let sf: *mut scale_factors = if !scaled_ref.is_null() {
            0 as *mut scale_factors
        } else {
            get_ref_scale_factors(cm, ref_frame) as *mut scale_factors
        };
        av1_setup_pred_block(
            xd,
            (*yv12_mb.offset(ref_frame as isize)).as_mut_ptr(),
            yv12,
            sf,
            sf,
            num_planes,
        );
        av1_find_mv_refs(
            cm,
            xd,
            mbmi,
            ref_frame,
            ((*mbmi_ext).ref_mv_count).as_mut_ptr(),
            ((*xd).ref_mv_stack).as_mut_ptr(),
            ((*xd).weight).as_mut_ptr(),
            0 as *mut [int_mv; 2],
            ((*mbmi_ext).global_mvs).as_mut_ptr(),
            ((*mbmi_ext).mode_context).as_mut_ptr(),
        );
        av1_copy_usable_ref_mv_stack_and_weight(xd, mbmi_ext, ref_frame);
        av1_find_best_ref_mvs_from_stack(
            (*cm).features.allow_high_precision_mv as i32,
            mbmi_ext,
            ref_frame,
            &raw mut *(*frame_mv.offset(NEARESTMV as i32 as isize))
                .as_mut_ptr()
                .offset(ref_frame as isize),
            &raw mut *(*frame_mv.offset(NEARMV as i32 as isize))
                .as_mut_ptr()
                .offset(ref_frame as isize),
            0,
        );
        (*frame_mv.offset(GLOBALMV as i32 as isize))[ref_frame as usize] =
            (*mbmi_ext).global_mvs[ref_frame as usize];
        if is_one_pass_rt_lag_params(cpi) == 0
            && !ref_is_scaled
            && bsize as i32 >= BLOCK_8X8 as i32
            && skip_pred_mv == 0
            && !(force_skip_low_temp_var != 0 && ref_frame as i32 != LAST_FRAME as i32)
        {
            av1_mv_pred(
                cpi,
                x,
                (*yv12_mb.offset(ref_frame as isize))[0].buf,
                (*yv12).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                ref_frame as i32,
                bsize,
            );
        }
    }
    if (*cm).features.switchable_motion_mode {
        av1_count_overlappable_neighbors(cm, xd);
    }
    (*mbmi).num_proj_ref = 1 as u8;
    *use_scaled_ref_frame = ref_is_scaled as i32 != 0 && !scaled_ref.is_null();
}
#[inline]
unsafe extern "C-unwind" fn init_mbmi_nonrd(
    mbmi: *mut MB_MODE_INFO,
    pred_mode: PREDICTION_MODE,
    ref_frame0: MV_REFERENCE_FRAME,
    ref_frame1: MV_REFERENCE_FRAME,
    cm: *const AV1_COMMON,
) {
    let pmi: *mut PALETTE_MODE_INFO = &raw mut (*mbmi).palette_mode_info;
    (*mbmi).set_ref_mv_idx(0 as u8 as u8);
    (*mbmi).mode = pred_mode;
    (*mbmi).uv_mode = UV_DC_PRED as i32 as UV_PREDICTION_MODE;
    (*mbmi).ref_frame[0] = ref_frame0;
    (*mbmi).ref_frame[1] = ref_frame1;
    (*pmi).palette_size[PLANE_TYPE_Y as i32 as usize] = 0 as u8;
    (*pmi).palette_size[PLANE_TYPE_UV as i32 as usize] = 0 as u8;
    (*mbmi).set_use_intrabc(0 as u8 as u8);
    (*mbmi).filter_intra_mode_info.use_filter_intra = 0 as u8;
    (*mbmi).mv[1].as_int = 0 as u32;
    (*mbmi).mv[0].as_int = (*mbmi).mv[1].as_int;
    (*mbmi).motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    (*mbmi).num_proj_ref = 1 as u8;
    (*mbmi).interintra_mode = 0 as INTERINTRA_MODE;
    set_default_interp_filters(mbmi, (*cm).features.interp_filter);
}
#[inline]
unsafe extern "C-unwind" fn init_estimate_block_intra_args(
    args: *mut estimate_block_intra_args,
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
) {
    (*args).cpi = cpi;
    (*args).x = x;
    (*args).mode = DC_PRED as i32 as PREDICTION_MODE;
    (*args).skippable = 1;
    (*args).rdc = 0 as *mut RD_STATS;
    (*args).best_sad = u32::MAX;
    (*args).prune_mode_based_on_sad = 0 != 0;
    (*args).prune_palette_sad = 0 != 0;
}
#[inline]
unsafe extern "C-unwind" fn get_pred_buffer(p: *mut PRED_BUFFER, len: i32) -> i32 {
    let mut buf_idx: i32 = 0;
    while buf_idx < len {
        if (*p.offset(buf_idx as isize)).in_use == 0 {
            (*p.offset(buf_idx as isize)).in_use = 1;
            return buf_idx;
        }
        buf_idx += 1;
    }
    return -1;
}
#[inline]
unsafe extern "C-unwind" fn prune_palette_testing_inter(
    cpi: *mut AV1_COMP,
    source_variance: u32,
) -> bool {
    return (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32
        && (*cpi).oxcf.speed >= 11
        && (*cpi).rc.high_source_sad != 0
        && ((*cpi).sf.rt_sf.prune_palette_search_nonrd > 2
            || (*cpi).sf.rt_sf.rc_compute_spatial_var_sc_kf != 0
                && (*cpi).rc.frame_spatial_variance < 1200 as u64
                && (*cpi).rc.perc_spatial_flat_blocks < 5
                && (*cpi).rc.percent_blocks_with_motion > 98
                && source_variance < 4000 as u32);
}
#[inline]
unsafe extern "C-unwind" fn free_pred_buffer(p: *mut PRED_BUFFER) {
    if !p.is_null() {
        (*p).in_use = 0;
    }
}
#[inline]
unsafe extern "C-unwind" fn store_coding_context_nonrd(
    x: *mut MACROBLOCK,
    ctx: *mut PICK_MODE_CONTEXT,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let txfm_info: *mut TxfmSearchInfo = &raw mut (*x).txfm_search_info;
    (*ctx).rd_stats.skip_txfm = (*txfm_info).skip_txfm;
    (*ctx).skippable = (*txfm_info).skip_txfm as i32;
    (*ctx).mic = **((*xd).mi).offset(0);
    (*ctx).skippable = (*txfm_info).skip_txfm as i32;
    av1_copy_mbmi_ext_to_mbmi_ext_frame(
        &raw mut (*ctx).mbmi_ext_best,
        &raw mut (*x).mbmi_ext,
        av1_ref_frame_type(((**((*xd).mi).offset(0)).ref_frame).as_mut_ptr()) as u8,
    );
}
#[inline]
unsafe extern "C-unwind" fn early_term_inter_search_with_sse(
    early_term_idx: i32,
    bsize: BLOCK_SIZE,
    this_sse: i64,
    best_sse: i64,
    this_mode: PREDICTION_MODE,
) -> i32 {
    static early_term_thresh: [[f64; 4]; 4] = [
        [0.65f64, 0.65f64, 0.65f64, 0.7f64],
        [0.6f64, 0.65f64, 0.85f64, 0.9f64],
        [0.5f64, 0.5f64, 0.55f64, 0.6f64],
        [0.6f64, 0.75f64, 0.85f64, 0.85f64],
    ];
    static early_term_thresh_newmv_nearestmv: [f64; 4] = [0.3f64, 0.3f64, 0.3f64, 0.3f64];
    let size_group: i32 = size_group_lookup[bsize as usize] as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(size_group < 4) {
        crate::platform::ferrisma_assert_fail(
            b"size_group < 4\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            48 as u32,
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"early_term_inter_search_with_sse\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(early_term_idx > 0 && early_term_idx < EARLY_TERM_INDICES as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"(early_term_idx > 0) && (early_term_idx < EARLY_TERM_INDICES)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            49 as u32,
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"early_term_inter_search_with_sse\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let threshold: f64 = if early_term_idx == EARLY_TERM_IDX_4 as i32
        && (this_mode as i32 == NEWMV as i32 || this_mode as i32 == NEARESTMV as i32)
    {
        early_term_thresh_newmv_nearestmv[size_group as usize]
    } else {
        early_term_thresh[(early_term_idx - 1) as usize][size_group as usize]
    };
    if early_term_idx > 0 && threshold * this_sse as f64 > best_sse as f64 {
        return 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn init_best_pickmode(bp: *mut BEST_PICKMODE) {
    (*bp).best_sse = i64::MAX as i64;
    (*bp).best_mode = NEARESTMV as i32 as PREDICTION_MODE;
    (*bp).best_ref_frame = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
    (*bp).best_second_ref_frame = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
    (*bp).best_tx_size = TX_8X8 as i32 as TX_SIZE;
    (*bp).tx_type = DCT_DCT as i32 as TX_TYPE;
    (*bp).best_pred_filter = av1_broadcast_interp_filter(EIGHTTAP_REGULAR);
    (*bp).best_mode_skip_txfm = 0 as u8;
    (*bp).best_mode_initial_skip_flag = 0 as u8;
    (*bp).best_pred = 0 as *mut PRED_BUFFER;
    (*bp).best_motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    (*bp).num_proj_ref = 0;
    memset(
        &raw mut (*bp).wm_params as *mut WarpedMotionParams as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<WarpedMotionParams>() as usize,
    );
    memset(
        &raw mut (*bp).pmi as *mut PALETTE_MODE_INFO as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<PALETTE_MODE_INFO>() as usize,
    );
}
#[inline]
unsafe extern "C-unwind" fn update_search_state_nonrd(
    search_state: *mut InterModeSearchStateNonrd,
    mi: *mut MB_MODE_INFO,
    txfm_info: *mut TxfmSearchInfo,
    nonskip_rdc: *mut RD_STATS,
    this_best_mode: PREDICTION_MODE,
    sse_y: i64,
) {
    let best_pickmode: *mut BEST_PICKMODE = &raw mut (*search_state).best_pickmode;
    (*best_pickmode).best_sse = sse_y;
    (*best_pickmode).best_mode = this_best_mode;
    (*best_pickmode).best_motion_mode = (*mi).motion_mode;
    (*best_pickmode).wm_params = (*mi).wm_params;
    (*best_pickmode).num_proj_ref = (*mi).num_proj_ref as i32;
    (*best_pickmode).best_pred_filter = (*mi).interp_filters;
    (*best_pickmode).best_tx_size = (*mi).tx_size;
    (*best_pickmode).best_ref_frame = (*mi).ref_frame[0];
    (*best_pickmode).best_second_ref_frame = (*mi).ref_frame[1];
    (*best_pickmode).best_mode_skip_txfm = (*search_state).this_rdc.skip_txfm;
    (*best_pickmode).best_mode_initial_skip_flag = ((*nonskip_rdc).rate == i32::MAX
        && (*search_state).this_rdc.skip_txfm as i32 != 0)
        as i32 as u8;
}
#[inline]
unsafe extern "C-unwind" fn subpel_select(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    mv: *mut int_mv,
    ref_mv: MV,
    start_mv: FULLPEL_MV,
    fullpel_performed_well: bool,
) -> i32 {
    let frame_lowmotion: i32 = (*cpi).rc.avg_frame_low_motion;
    let reduce_mv_pel_precision_highmotion: i32 =
        (*cpi).sf.rt_sf.reduce_mv_pel_precision_highmotion;
    if reduce_mv_pel_precision_highmotion >= 3 {
        let mut mv_thresh: i32 = 4;
        let is_low_resoln: i32 = ((*cpi).common.width * (*cpi).common.height <= 320 * 240) as i32;
        mv_thresh = if bsize as i32 > BLOCK_32X32 as i32 {
            2
        } else if bsize as i32 > BLOCK_16X16 as i32 {
            4
        } else {
            6
        };
        if frame_lowmotion > 0 && frame_lowmotion < 40 {
            mv_thresh = 12;
        }
        mv_thresh = if is_low_resoln != 0 {
            mv_thresh >> 1
        } else {
            mv_thresh
        };
        if abs((*mv).as_fullmv.row as i32) >= mv_thresh
            || abs((*mv).as_fullmv.col as i32) >= mv_thresh
        {
            return HALF_PEL as i32;
        }
    } else if reduce_mv_pel_precision_highmotion >= 1 {
        let mut mv_thresh_0: i32 = 0;
        let th_vals: [[i32; 3]; 2] = [[4, 8, 10], [4, 6, 8]];
        let th_idx: i32 = reduce_mv_pel_precision_highmotion - 1;
        if cfg!(debug_assertions) as i32 != 0 && !(th_idx >= 0 && th_idx < 2) {
            crate::platform::ferrisma_assert_fail(
                b"th_idx >= 0 && th_idx < 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8
                    as *const core::ffi::c_char,
                124 as u32,
                (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"subpel_select\0"))
                    .as_ptr(),
            );
        } else {
        };
        if frame_lowmotion > 0 && frame_lowmotion < 40 {
            mv_thresh_0 = 12;
        } else {
            mv_thresh_0 = if bsize as i32 >= BLOCK_32X32 as i32 {
                th_vals[th_idx as usize][0]
            } else if bsize as i32 >= BLOCK_16X16 as i32 {
                th_vals[th_idx as usize][1]
            } else {
                th_vals[th_idx as usize][2]
            };
        }
        if abs((*mv).as_fullmv.row as i32) >= mv_thresh_0 << 1
            || abs((*mv).as_fullmv.col as i32) >= mv_thresh_0 << 1
        {
            return FULL_PEL as i32;
        } else if abs((*mv).as_fullmv.row as i32) >= mv_thresh_0
            || abs((*mv).as_fullmv.col as i32) >= mv_thresh_0
        {
            return HALF_PEL as i32;
        }
    }
    if (*cpi).sf.rt_sf.reduce_mv_pel_precision_lowcomplex >= 2 {
        let qband: i32 = (*x).qindex >> QINDEX_BITS - 2;
        if cfg!(debug_assertions) as i32 != 0 && !(qband < 4) {
            crate::platform::ferrisma_assert_fail(
                b"qband < 4\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8
                    as *const core::ffi::c_char,
                142 as u32,
                (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"subpel_select\0"))
                    .as_ptr(),
            );
        } else {
        };
        if (*x).content_state_sb.source_sad_nonrd as u32 <= kVeryLowSad as i32 as u32
            && bsize as i32 > BLOCK_16X16 as i32
            && qband != 0
        {
            if (*x).source_variance < 500 as u32 {
                return FULL_PEL as i32;
            } else if (*x).source_variance < 5000 as u32 {
                return HALF_PEL as i32;
            }
        }
    } else if (*cpi).sf.rt_sf.reduce_mv_pel_precision_lowcomplex >= 1 {
        if fullpel_performed_well as i32 != 0
            && ref_mv.row as i32 == 0
            && ref_mv.col as i32 == 0
            && start_mv.row as i32 == 0
            && start_mv.col as i32 == 0
        {
            return HALF_PEL as i32;
        }
    }
    return (*cpi).sf.mv_sf.subpel_force_stop as i32;
}
unsafe extern "C-unwind" fn use_aggressive_subpel_search_method(
    x: *mut MACROBLOCK,
    use_adaptive_subpel_search: bool,
    fullpel_performed_well: bool,
) -> bool {
    if !use_adaptive_subpel_search {
        return 0 != 0;
    }
    let qband: i32 = (*x).qindex >> QINDEX_BITS - 2;
    if cfg!(debug_assertions) as i32 != 0 && !(qband < 4) {
        crate::platform::ferrisma_assert_fail(
            b"qband < 4\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            163 as u32,
            (::core::mem::transmute::<[u8; 36], [core::ffi::c_char; 36]>(
                *b"use_aggressive_subpel_search_method\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if qband > 0
        && (fullpel_performed_well as i32 != 0
            || (*x).content_state_sb.source_sad_nonrd as u32 <= kLowSad as i32 as u32
            || (*x).source_variance < 100 as u32)
    {
        return 1 != 0;
    }
    return 0 != 0;
}
unsafe extern "C-unwind" fn combined_motion_search(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    tmp_mv: *mut int_mv,
    rate_mv: *mut i32,
    best_rd_sofar: i64,
    use_base_mv: i32,
) -> i32 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let sf: *const SPEED_FEATURES = &raw mut (*cpi).sf;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let step_param: i32 = if (*sf).rt_sf.fullpel_search_step_param != 0 {
        (*sf).rt_sf.fullpel_search_step_param
    } else {
        (*cpi).mv_search_params.mv_step_param
    };
    let mut start_mv: FULLPEL_MV = fullpel_mv { row: 0, col: 0 };
    let ref_0: i32 = (*mi).ref_frame[0] as i32;
    let ref_mv: MV = (av1_get_ref_mv(x, (*mi).ref_mv_idx() as i32)).as_mv as MV;
    let mut center_mv: MV = mv { row: 0, col: 0 };
    let mut dis: i32 = 0;
    let mut rv: i32 = 0;
    let mut cost_list: [i32; 5] = [0; 5];
    let search_subpel: i32 = 1;
    if av1_is_scaled(get_ref_scale_factors_const(cm, ref_0 as MV_REFERENCE_FRAME)) != 0 {
        let scaled_ref: *const YV12_BUFFER_CONFIG = av1_get_scaled_ref_frame(cpi, ref_0);
        if cfg!(debug_assertions) as i32 != 0 && scaled_ref.is_null() {
            crate::platform::ferrisma_assert_fail(
                b"scaled_ref != NULL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8
                    as *const core::ffi::c_char,
                216 as u32,
                (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                    *b"combined_motion_search\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !((*scaled_ref).c2rust_unnamed_1.c2rust_unnamed.y_crop_width == (*cm).width
                && (*scaled_ref).c2rust_unnamed_2.c2rust_unnamed.y_crop_height == (*cm).height)
        {
            crate::platform::ferrisma_assert_fail(
                b"scaled_ref->y_crop_width == cm->width && scaled_ref->y_crop_height == cm->height\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8
                    as *const core::ffi::c_char,
                218 as u32,
                (::core::mem::transmute::<
                    [u8; 23],
                    [core::ffi::c_char; 23],
                >(*b"combined_motion_search\0"))
                    .as_ptr(),
            );
        } else {
        };
    }
    start_mv = get_fullmv_from_mv(&ref_mv);
    if use_base_mv == 0 {
        center_mv = ref_mv;
    } else {
        center_mv = (*tmp_mv).as_mv;
    }
    let search_method: SEARCH_METHODS =
        av1_get_default_mv_search_method(x, &raw mut (*cpi).sf.mv_sf, bsize) as SEARCH_METHODS;
    let src_search_sites: *const search_site_config =
        av1_get_search_site_config(cpi, x, search_method);
    let mut full_ms_params: FULLPEL_MOTION_SEARCH_PARAMS = FULLPEL_MOTION_SEARCH_PARAMS {
        bsize: BLOCK_4X4,
        vfp: 0 as *const aom_variance_fn_ptr_t,
        ms_buffers: MSBuffers {
            ref_0: 0 as *const buf_2d,
            src: 0 as *const buf_2d,
            second_pred: 0 as *const u8,
            mask: 0 as *const u8,
            mask_stride: 0,
            inv_mask: 0,
            wsrc: 0 as *const i32,
            obmc_mask: 0 as *const i32,
        },
        search_method: 0,
        search_sites: 0 as *const search_site_config,
        mv_limits: FullMvLimits {
            col_min: 0,
            col_max: 0,
            row_min: 0,
            row_max: 0,
        },
        run_mesh_search: 0,
        prune_mesh_search: 0,
        mesh_search_mv_diff_threshold: 0,
        force_mesh_thresh: 0,
        mesh_patterns: [0 as *const MESH_PATTERN; 2],
        fine_search_interval: 0,
        is_intra_mode: 0,
        fast_obmc_search: 0,
        mv_cost_params: MV_COST_PARAMS {
            ref_mv: 0 as *const MV,
            full_ref_mv: fullpel_mv { row: 0, col: 0 },
            mv_cost_type: 0,
            mvjcost: 0 as *const i32,
            mvcost: [0 as *const i32; 2],
            error_per_bit: 0,
            sad_per_bit: 0,
        },
        sdf: None,
        sdx4df: None,
        sdx3df: None,
    };
    let mut best_mv_stats: FULLPEL_MV_STATS = FULLPEL_MV_STATS {
        err_cost: 0,
        distortion: 0,
        sse: 0,
    };
    av1_make_default_fullpel_ms_params(
        &raw mut full_ms_params,
        cpi,
        x,
        bsize,
        &raw mut center_mv,
        start_mv,
        src_search_sites as *const search_site_config,
        search_method,
        0,
    );
    let full_var_rd: u32 = av1_full_pixel_search(
        start_mv,
        &raw mut full_ms_params,
        step_param,
        cond_cost_list(cpi, cost_list.as_mut_ptr()),
        &raw mut (*tmp_mv).as_fullmv,
        &raw mut best_mv_stats,
        0 as *mut FULLPEL_MV,
    ) as u32;
    let mut mvp_full: MV = get_mv_from_fullmv(&raw mut (*tmp_mv).as_fullmv);
    *rate_mv = av1_mv_bit_cost(
        &raw mut mvp_full,
        &ref_mv,
        ((*(*x).mv_costs).nmv_joint_cost).as_mut_ptr(),
        (*(*x).mv_costs).mv_cost_stack as *const *mut i32,
        MV_COST_WEIGHT,
    );
    rv = !((*rate_mv as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + (0 * (1 << RDDIV_BITS)) as i64
        > best_rd_sofar) as i32;
    if rv != 0 && search_subpel != 0 {
        let mut ms_params: SUBPEL_MOTION_SEARCH_PARAMS = SUBPEL_MOTION_SEARCH_PARAMS {
            allow_hp: 0,
            cost_list: 0 as *const i32,
            forced_stop: 0,
            iters_per_step: 0,
            mv_limits: SubpelMvLimits {
                col_min: 0,
                col_max: 0,
                row_min: 0,
                row_max: 0,
            },
            mv_cost_params: MV_COST_PARAMS {
                ref_mv: 0 as *const MV,
                full_ref_mv: fullpel_mv { row: 0, col: 0 },
                mv_cost_type: 0,
                mvjcost: 0 as *const i32,
                mvcost: [0 as *const i32; 2],
                error_per_bit: 0,
                sad_per_bit: 0,
            },
            var_params: SUBPEL_SEARCH_VAR_PARAMS {
                vfp: 0 as *const aom_variance_fn_ptr_t,
                subpel_search_type: 0,
                ms_buffers: MSBuffers {
                    ref_0: 0 as *const buf_2d,
                    src: 0 as *const buf_2d,
                    second_pred: 0 as *const u8,
                    mask: 0 as *const u8,
                    mask_stride: 0,
                    inv_mask: 0,
                    wsrc: 0 as *const i32,
                    obmc_mask: 0 as *const i32,
                },
                w: 0,
                h: 0,
            },
        };
        av1_make_default_subpel_ms_params(
            &raw mut ms_params,
            cpi,
            x,
            bsize,
            &ref_mv,
            cost_list.as_mut_ptr(),
        );
        let fullpel_performed_well: bool = bsize as i32 == BLOCK_64X64 as i32
            && full_var_rd.wrapping_mul(40 as u32) < (62267 * 7) as u32
            || bsize as i32 == BLOCK_32X32 as i32
                && full_var_rd.wrapping_mul(8 as u32) < 42380 as u32
            || bsize as i32 == BLOCK_16X16 as i32
                && full_var_rd.wrapping_mul(8 as u32) < 10127 as u32;
        if (*sf).rt_sf.reduce_mv_pel_precision_highmotion != 0
            || (*sf).rt_sf.reduce_mv_pel_precision_lowcomplex != 0
        {
            ms_params.forced_stop = subpel_select(
                cpi,
                x,
                bsize,
                tmp_mv,
                ref_mv,
                start_mv,
                fullpel_performed_well,
            ) as SUBPEL_FORCE_STOP;
        }
        let subpel_start_mv: MV = get_mv_from_fullmv(&raw mut (*tmp_mv).as_fullmv);
        if cfg!(debug_assertions) as i32 != 0
            && av1_is_subpelmv_in_range(&raw mut ms_params.mv_limits, subpel_start_mv) == 0
        {
            crate::platform::ferrisma_assert_fail(
                b"av1_is_subpelmv_in_range(&ms_params.mv_limits, subpel_start_mv)\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8
                    as *const core::ffi::c_char,
                265 as u32,
                (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                    *b"combined_motion_search\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if use_aggressive_subpel_search_method(
            x,
            (*sf).rt_sf.use_adaptive_subpel_search,
            fullpel_performed_well,
        ) {
            av1_find_best_sub_pixel_tree_pruned_more(
                xd,
                cm,
                &raw mut ms_params,
                subpel_start_mv,
                &raw mut best_mv_stats,
                &raw mut (*tmp_mv).as_mv,
                &raw mut dis,
                &raw mut *((*x).pred_sse).as_mut_ptr().offset(ref_0 as isize),
                0 as *mut int_mv,
            );
        } else {
            ((*cpi).mv_search_params.find_fractional_mv_step).expect("non-null function pointer")(
                xd,
                cm,
                &raw mut ms_params,
                subpel_start_mv,
                &raw mut best_mv_stats,
                &raw mut (*tmp_mv).as_mv,
                &raw mut dis,
                &raw mut *((*x).pred_sse).as_mut_ptr().offset(ref_0 as isize),
                0 as *mut int_mv,
            );
        }
        *rate_mv = av1_mv_bit_cost(
            &raw mut (*tmp_mv).as_mv,
            &ref_mv,
            ((*(*x).mv_costs).nmv_joint_cost).as_mut_ptr(),
            (*(*x).mv_costs).mv_cost_stack as *const *mut i32,
            MV_COST_WEIGHT,
        );
    }
    rv = ((*tmp_mv).as_mv.col as i32 != ref_mv.col as i32
        || (*tmp_mv).as_mv.row as i32 != ref_mv.row as i32) as i32;
    return rv;
}
unsafe extern "C-unwind" fn search_new_mv(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    frame_mv: *mut [int_mv; 8],
    ref_frame: MV_REFERENCE_FRAME,
    gf_temporal_ref: i32,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    rate_mv: *mut i32,
    best_rdc: *mut RD_STATS,
) -> i32 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let this_ref_frm_newmv: *mut int_mv = &raw mut *(*frame_mv.offset(NEWMV as i32 as isize))
        .as_mut_ptr()
        .offset(ref_frame as isize) as *mut int_mv;
    let mut y_sad_zero: u32 = 0;
    if ref_frame as i32 > LAST_FRAME as i32
        && (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CBR as i32 as u32
        && (*cpi).ref_frame_flags & AOM_LAST_FLAG as i32 != 0
        && gf_temporal_ref != 0
        && is_one_pass_rt_lag_params(cpi) == 0
    {
        let mut tmp_sad: i32 = 0;
        let mut dis: i32 = 0;
        if (bsize as i32) < BLOCK_16X16 as i32 {
            return -1;
        }
        let me_search_size_col: i32 = block_size_wide[bsize as usize] as i32 >> 1;
        let me_search_size_row: i32 = block_size_high[bsize as usize] as i32 >> 1;
        let mut ref_mv: MV = (av1_get_ref_mv(x, 0 as i32)).as_mv;
        tmp_sad = av1_int_pro_motion_estimation(
            cpi,
            x,
            bsize,
            mi_row,
            mi_col,
            &raw mut ref_mv,
            &raw mut y_sad_zero,
            me_search_size_col,
            me_search_size_row,
            0,
            0,
        ) as i32;
        if tmp_sad > (*x).pred_mv_sad[LAST_FRAME as i32 as usize] {
            return -1;
        }
        (*this_ref_frm_newmv).as_int = (*mi).mv[0].as_int;
        let mut best_mv: int_mv = (*mi).mv[0];
        best_mv.as_mv.row = (best_mv.as_mv.row as i32 >> 3) as i16;
        best_mv.as_mv.col = (best_mv.as_mv.col as i32 >> 3) as i16;
        (*this_ref_frm_newmv).as_mv.row = ((*this_ref_frm_newmv).as_mv.row as i32 >> 3) as i16;
        (*this_ref_frm_newmv).as_mv.col = ((*this_ref_frm_newmv).as_mv.col as i32 >> 3) as i16;
        let mut ms_params: SUBPEL_MOTION_SEARCH_PARAMS = SUBPEL_MOTION_SEARCH_PARAMS {
            allow_hp: 0,
            cost_list: 0 as *const i32,
            forced_stop: 0,
            iters_per_step: 0,
            mv_limits: SubpelMvLimits {
                col_min: 0,
                col_max: 0,
                row_min: 0,
                row_max: 0,
            },
            mv_cost_params: MV_COST_PARAMS {
                ref_mv: 0 as *const MV,
                full_ref_mv: fullpel_mv { row: 0, col: 0 },
                mv_cost_type: 0,
                mvjcost: 0 as *const i32,
                mvcost: [0 as *const i32; 2],
                error_per_bit: 0,
                sad_per_bit: 0,
            },
            var_params: SUBPEL_SEARCH_VAR_PARAMS {
                vfp: 0 as *const aom_variance_fn_ptr_t,
                subpel_search_type: 0,
                ms_buffers: MSBuffers {
                    ref_0: 0 as *const buf_2d,
                    src: 0 as *const buf_2d,
                    second_pred: 0 as *const u8,
                    mask: 0 as *const u8,
                    mask_stride: 0,
                    inv_mask: 0,
                    wsrc: 0 as *const i32,
                    obmc_mask: 0 as *const i32,
                },
                w: 0,
                h: 0,
            },
        };
        av1_make_default_subpel_ms_params(
            &raw mut ms_params,
            cpi,
            x,
            bsize,
            &raw mut ref_mv,
            0 as *const i32,
        );
        if (*cpi).sf.rt_sf.reduce_mv_pel_precision_highmotion != 0
            || (*cpi).sf.rt_sf.reduce_mv_pel_precision_lowcomplex != 0
        {
            let start_mv: FULLPEL_MV = {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 0 as i16,
                };
                init
            };
            ms_params.forced_stop =
                subpel_select(cpi, x, bsize, &raw mut best_mv, ref_mv, start_mv, 0 != 0)
                    as SUBPEL_FORCE_STOP;
        }
        let start_mv_0: MV = get_mv_from_fullmv(&raw mut best_mv.as_fullmv);
        if cfg!(debug_assertions) as i32 != 0
            && av1_is_subpelmv_in_range(&raw mut ms_params.mv_limits, start_mv_0) == 0
        {
            crate::platform::ferrisma_assert_fail(
                b"av1_is_subpelmv_in_range(&ms_params.mv_limits, start_mv)\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8
                    as *const core::ffi::c_char,
                357 as u32,
                (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"search_new_mv\0"))
                    .as_ptr(),
            );
        } else {
        };
        ((*cpi).mv_search_params.find_fractional_mv_step).expect("non-null function pointer")(
            xd,
            cm,
            &raw mut ms_params,
            start_mv_0,
            0 as *const FULLPEL_MV_STATS,
            &raw mut best_mv.as_mv,
            &raw mut dis,
            &raw mut *((*x).pred_sse).as_mut_ptr().offset(ref_frame as isize),
            0 as *mut int_mv,
        );
        (*this_ref_frm_newmv).as_int = best_mv.as_int;
        if (*this_ref_frm_newmv).as_mv.col as i32 == ref_mv.col as i32
            && (*this_ref_frm_newmv).as_mv.row as i32 == ref_mv.row as i32
        {
            return -1;
        }
        *rate_mv = av1_mv_bit_cost(
            &raw mut (*this_ref_frm_newmv).as_mv,
            &raw mut ref_mv,
            ((*(*x).mv_costs).nmv_joint_cost).as_mut_ptr(),
            (*(*x).mv_costs).mv_cost_stack as *const *mut i32,
            MV_COST_WEIGHT,
        );
    } else if combined_motion_search(
        cpi,
        x,
        bsize,
        &raw mut *(*frame_mv.offset(NEWMV as i32 as isize))
            .as_mut_ptr()
            .offset(ref_frame as isize),
        rate_mv,
        (*best_rdc).rdcost,
        0,
    ) == 0
    {
        return -1;
    }
    return 0;
}
unsafe extern "C-unwind" fn estimate_single_ref_frame_costs(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    mode_costs: *const ModeCosts,
    segment_id: i32,
    bsize: BLOCK_SIZE,
    ref_costs_single: *mut u32,
    is_one_pass_rt_lag: i32,
) {
    let seg_ref_active: i32 = segfeature_active(
        &(*cm).seg,
        segment_id as u8,
        SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
    );
    if seg_ref_active != 0 {
        memset(
            ref_costs_single as *mut core::ffi::c_void,
            0,
            (REF_FRAMES as i32 as usize).wrapping_mul(::core::mem::size_of::<u32>() as usize),
        );
    } else {
        let intra_inter_ctx: i32 = av1_get_intra_inter_context(xd);
        *ref_costs_single.offset(INTRA_FRAME as i32 as isize) =
            (*mode_costs).intra_inter_cost[intra_inter_ctx as usize][0] as u32;
        let mut base_cost: u32 = (*mode_costs).intra_inter_cost[intra_inter_ctx as usize][1] as u32;
        if (*cm).current_frame.reference_mode as i32 == REFERENCE_MODE_SELECT as i32
            && is_comp_ref_allowed(bsize) != 0
        {
            let comp_ref_type_ctx: i32 = av1_get_comp_reference_type_context(xd) as i32;
            base_cost = base_cost.wrapping_add(
                (*mode_costs).comp_ref_type_cost[comp_ref_type_ctx as usize][1] as u32,
            );
        }
        *ref_costs_single.offset(LAST_FRAME as i32 as isize) = base_cost;
        *ref_costs_single.offset(GOLDEN_FRAME as i32 as isize) = base_cost;
        *ref_costs_single.offset(ALTREF_FRAME as i32 as isize) = base_cost;
        let fresh0 = &raw mut *ref_costs_single.offset(LAST_FRAME as i32 as isize);
        *fresh0 = (*fresh0).wrapping_add((*mode_costs).single_ref_cost[0][0][0] as u32);
        let fresh1 = &raw mut *ref_costs_single.offset(GOLDEN_FRAME as i32 as isize);
        *fresh1 = (*fresh1).wrapping_add((*mode_costs).single_ref_cost[0][0][1] as u32);
        let fresh2 = &raw mut *ref_costs_single.offset(GOLDEN_FRAME as i32 as isize);
        *fresh2 = (*fresh2).wrapping_add((*mode_costs).single_ref_cost[0][1][0] as u32);
        let fresh3 = &raw mut *ref_costs_single.offset(ALTREF_FRAME as i32 as isize);
        *fresh3 = (*fresh3).wrapping_add((*mode_costs).single_ref_cost[0][0][1] as u32);
        let fresh4 = &raw mut *ref_costs_single.offset(ALTREF_FRAME as i32 as isize);
        *fresh4 = (*fresh4).wrapping_add((*mode_costs).single_ref_cost[0][2][0] as u32);
        if is_one_pass_rt_lag != 0 {
            *ref_costs_single.offset(ALTREF2_FRAME as i32 as isize) = base_cost;
            *ref_costs_single.offset(BWDREF_FRAME as i32 as isize) = base_cost;
            *ref_costs_single.offset(LAST2_FRAME as i32 as isize) = base_cost;
            *ref_costs_single.offset(LAST3_FRAME as i32 as isize) = base_cost;
            let fresh5 = &raw mut *ref_costs_single.offset(LAST2_FRAME as i32 as isize);
            *fresh5 = (*fresh5).wrapping_add((*mode_costs).single_ref_cost[0][0][0] as u32);
            let fresh6 = &raw mut *ref_costs_single.offset(LAST3_FRAME as i32 as isize);
            *fresh6 = (*fresh6).wrapping_add((*mode_costs).single_ref_cost[0][0][0] as u32);
            let fresh7 = &raw mut *ref_costs_single.offset(BWDREF_FRAME as i32 as isize);
            *fresh7 = (*fresh7).wrapping_add((*mode_costs).single_ref_cost[0][0][1] as u32);
            let fresh8 = &raw mut *ref_costs_single.offset(BWDREF_FRAME as i32 as isize);
            *fresh8 = (*fresh8).wrapping_add((*mode_costs).single_ref_cost[0][1][0] as u32);
            let fresh9 = &raw mut *ref_costs_single.offset(ALTREF2_FRAME as i32 as isize);
            *fresh9 = (*fresh9).wrapping_add((*mode_costs).single_ref_cost[0][0][1] as u32);
            let fresh10 = &raw mut *ref_costs_single.offset(ALTREF2_FRAME as i32 as isize);
            *fresh10 = (*fresh10).wrapping_add((*mode_costs).single_ref_cost[0][2][0] as u32);
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn set_force_skip_flag(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    sse: u32,
    force_skip: *mut i32,
) {
    if (*x).txfm_search_params.tx_mode_search_type as i32 == TX_MODE_SELECT as i32
        && (*cpi).sf.rt_sf.tx_size_level_based_on_qstep != 0
        && (*cpi).sf.rt_sf.tx_size_level_based_on_qstep >= 2
    {
        let qstep: i32 =
            *((*x).plane[AOM_PLANE_Y as usize].dequant_QTX).offset(1) as i32 >> (*x).e_mbd.bd - 5;
        let qstep_sq: u32 = (qstep * qstep) as u32;
        if sse < qstep_sq
            && (*x).source_variance < qstep_sq
            && (*x).color_sensitivity[(1 - 1) as usize] as i32 == 0
            && (*x).color_sensitivity[(2 - 1) as usize] as i32 == 0
        {
            *force_skip = 1;
        }
    }
}
unsafe extern "C-unwind" fn calculate_tx_size(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    x: *mut MACROBLOCK,
    var: u32,
    sse: u32,
    force_skip: *mut i32,
) -> TX_SIZE {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mut tx_size: TX_SIZE = 0;
    let txfm_params: *const TxfmSearchParams = &raw mut (*x).txfm_search_params;
    if (*txfm_params).tx_mode_search_type as i32 == TX_MODE_SELECT as i32 {
        let mut multiplier: i32 = 8;
        let mut var_thresh: u32 = 0 as u32;
        let mut is_high_var: u32 = 1 as u32;
        if (*cpi).sf.rt_sf.tx_size_level_based_on_qstep != 0 {
            let qband: i32 = (*x).qindex >> QINDEX_BITS - 2;
            let mult: [i32; 4] = [8, 7, 6, 5];
            if cfg!(debug_assertions) as i32 != 0 && !(qband < 4) {
                crate::platform::ferrisma_assert_fail(
                    b"qband < 4\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8
                        as *const core::ffi::c_char,
                    464 as u32,
                    (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                        *b"calculate_tx_size\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            multiplier = mult[qband as usize];
            let qstep: i32 =
                *((*x).plane[AOM_PLANE_Y as usize].dequant_QTX).offset(1) as i32 >> (*xd).bd - 5;
            let qstep_sq: u32 = (qstep * qstep) as u32;
            var_thresh = qstep_sq.wrapping_mul(2 as u32);
            if (*cpi).sf.rt_sf.tx_size_level_based_on_qstep >= 2 {
                if sse < qstep_sq
                    && (*x).source_variance < qstep_sq
                    && (*x).color_sensitivity[(1 - 1) as usize] as i32 == 0
                    && (*x).color_sensitivity[(2 - 1) as usize] as i32 == 0
                {
                    *force_skip = 1;
                }
                is_high_var = (var >= var_thresh) as i32 as u32;
            }
        }
        if sse > var.wrapping_mul(multiplier as u32) >> 2 || var < var_thresh {
            tx_size = (if (max_txsize_lookup[bsize as usize] as i32)
                < tx_mode_to_biggest_tx_size[(*txfm_params).tx_mode_search_type as usize] as i32
            {
                max_txsize_lookup[bsize as usize] as i32
            } else {
                tx_mode_to_biggest_tx_size[(*txfm_params).tx_mode_search_type as usize] as i32
            }) as TX_SIZE;
        } else {
            tx_size = TX_8X8 as i32 as TX_SIZE;
        }
        if (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
            && cyclic_refresh_segment_id_boosted((**((*xd).mi).offset(0)).segment_id() as i32) != 0
            && is_high_var != 0
        {
            tx_size = TX_8X8 as i32 as TX_SIZE;
        } else if tx_size as i32 > TX_16X16 as i32 {
            tx_size = TX_16X16 as i32 as TX_SIZE;
        }
    } else {
        tx_size = (if (max_txsize_lookup[bsize as usize] as i32)
            < tx_mode_to_biggest_tx_size[(*txfm_params).tx_mode_search_type as usize] as i32
        {
            max_txsize_lookup[bsize as usize] as i32
        } else {
            tx_mode_to_biggest_tx_size[(*txfm_params).tx_mode_search_type as usize] as i32
        }) as TX_SIZE;
    }
    if if (*txfm_params).tx_mode_search_type as i32 != ONLY_4X4 as i32
        && bsize as i32 > BLOCK_32X32 as i32
    {
        1
    } else {
        0
    } != 0
    {
        tx_size = TX_16X16 as i32 as TX_SIZE;
    }
    return (if (tx_size as i32) < TX_16X16 as i32 {
        tx_size as i32
    } else {
        TX_16X16 as i32
    }) as TX_SIZE;
}
unsafe extern "C-unwind" fn block_variance(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    w: i32,
    h: i32,
    sse: *mut u32,
    sum: *mut i32,
    block_size: i32,
    sse8x8: *mut u32,
    sum8x8: *mut i32,
    var8x8: *mut u32,
) {
    let mut k: i32 = 0;
    *sse = 0 as u32;
    *sum = 0;
    if cfg!(debug_assertions) as i32 != 0 && !(w >= 32) {
        crate::platform::ferrisma_assert_fail(
            b"w >= 32\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            522 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"block_variance\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(h >= 8) {
        crate::platform::ferrisma_assert_fail(
            b"h >= 8\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            523 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"block_variance\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut row: i32 = 0;
    while row < h {
        let mut col: i32 = 0;
        while col < w {
            aom_get_var_sse_sum_8x8_quad.expect("non-null function pointer")(
                src.offset((src_stride * row) as isize).offset(col as isize),
                src_stride,
                ref_0
                    .offset((ref_stride * row) as isize)
                    .offset(col as isize),
                ref_stride,
                &raw mut *sse8x8.offset(k as isize),
                &raw mut *sum8x8.offset(k as isize),
                sse,
                sum,
                &raw mut *var8x8.offset(k as isize),
            );
            k += 4;
            col += 32;
        }
        row += block_size;
    }
}
unsafe extern "C-unwind" fn block_variance_16x16_dual(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    w: i32,
    h: i32,
    sse: *mut u32,
    sum: *mut i32,
    block_size: i32,
    sse16x16: *mut u32,
    var16x16: *mut u32,
) {
    let mut k: i32 = 0;
    *sse = 0 as u32;
    *sum = 0;
    if cfg!(debug_assertions) as i32 != 0 && !(w >= 32) {
        crate::platform::ferrisma_assert_fail(
            b"w >= 32\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            547 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"block_variance_16x16_dual\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(h >= 16) {
        crate::platform::ferrisma_assert_fail(
            b"h >= 16\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            548 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"block_variance_16x16_dual\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut row: i32 = 0;
    while row < h {
        let mut col: i32 = 0;
        while col < w {
            aom_get_var_sse_sum_16x16_dual.expect("non-null function pointer")(
                src.offset((src_stride * row) as isize).offset(col as isize),
                src_stride,
                ref_0
                    .offset((ref_stride * row) as isize)
                    .offset(col as isize),
                ref_stride,
                &raw mut *sse16x16.offset(k as isize),
                sse,
                sum,
                &raw mut *var16x16.offset(k as isize),
            );
            k += 2;
            col += 32;
        }
        row += block_size;
    }
}
unsafe extern "C-unwind" fn calculate_variance(
    bw: i32,
    bh: i32,
    tx_size: TX_SIZE,
    sse_i: *mut u32,
    sum_i: *mut i32,
    var_o: *mut u32,
    sse_o: *mut u32,
    sum_o: *mut i32,
) {
    let unit_size: BLOCK_SIZE = txsize_to_bsize[tx_size as usize];
    let nw: i32 = 1 << bw - b_width_log2_lookup[unit_size as usize] as i32;
    let nh: i32 = 1 << bh - b_height_log2_lookup[unit_size as usize] as i32;
    let mut row: i32 = 0;
    let mut col: i32 = 0;
    let mut k: i32 = 0;
    row = 0;
    while row < nh {
        col = 0;
        while col < nw {
            *sse_o.offset(k as isize) = (*sse_i.offset((row * nw + col) as isize))
                .wrapping_add(*sse_i.offset((row * nw + col + 1) as isize))
                .wrapping_add(*sse_i.offset(((row + 1) * nw + col) as isize))
                .wrapping_add(*sse_i.offset(((row + 1) * nw + col + 1) as isize));
            *sum_o.offset(k as isize) = *sum_i.offset((row * nw + col) as isize)
                + *sum_i.offset((row * nw + col + 1) as isize)
                + *sum_i.offset(((row + 1) * nw + col) as isize)
                + *sum_i.offset(((row + 1) * nw + col + 1) as isize);
            *var_o.offset(k as isize) = (*sse_o.offset(k as isize)).wrapping_sub(
                (*sum_o.offset(k as isize) as i64 * *sum_o.offset(k as isize) as i64
                    >> b_width_log2_lookup[unit_size as usize] as i32
                        + b_height_log2_lookup[unit_size as usize] as i32
                        + 6) as u32,
            ) as u32;
            k += 1;
            col += 2;
        }
        row += 2;
    }
}
extern "C-unwind" fn ac_thr_factor(speed: i32, width: i32, height: i32, norm_sum: i32) -> i32 {
    if speed >= 8 && norm_sum < 5 {
        if width <= 640 && height <= 480 {
            return 4;
        } else {
            return 2;
        }
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn set_early_term_based_on_uv_plane(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
    early_term: *mut i32,
    num_blk: i32,
    sse_tx: *const u32,
    var_tx: *const u32,
    sum: i32,
    var: u32,
    sse: u32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblock_plane;
    let dc_quant: u32 = *((*p).dequant_QTX).offset(0) as u32;
    let ac_quant: u32 = *((*p).dequant_QTX).offset(1) as u32;
    let mut dc_thr: i64 = (dc_quant.wrapping_mul(dc_quant) >> 6) as i64;
    let mut ac_thr: i64 = (ac_quant.wrapping_mul(ac_quant) >> 6) as i64;
    let bw: i32 = b_width_log2_lookup[bsize as usize] as i32;
    let bh: i32 = b_height_log2_lookup[bsize as usize] as i32;
    let mut ac_test: i32 = 1;
    let mut dc_test: i32 = 1;
    let norm_sum: i32 = abs(sum) as i32 >> bw + bh;
    ac_thr *= ac_thr_factor((*cpi).oxcf.speed, (*cm).width, (*cm).height, norm_sum) as i64;
    if (*cpi).sf.rt_sf.increase_source_sad_thresh != 0 {
        dc_thr = dc_thr << 1;
        ac_thr = ac_thr << 2;
    }
    if (*cpi).common.width * (*cpi).common.height >= 1280 * 720
        && (*cpi).oxcf.tune_cfg.content as u32 != AOM_CONTENT_SCREEN as i32 as u32
        && (*x).content_state_sb.source_sad_nonrd as u32 > kLowSad as i32 as u32
        && sse >> bw + bh > 1000 as u32
    {
        dc_thr = dc_thr >> 4;
        ac_thr = ac_thr >> 4;
    }
    let mut k: i32 = 0;
    while k < num_blk {
        if !((*var_tx.offset(k as isize) as i64) < ac_thr || var == 0 as u32) {
            ac_test = 0;
            break;
        } else if !(((*sse_tx.offset(k as isize)).wrapping_sub(*var_tx.offset(k as isize)) as i64)
            < dc_thr
            || sse == var)
        {
            dc_test = 0;
            break;
        } else {
            k += 1;
        }
    }
    if ac_test != 0 && dc_test != 0 {
        let mut skip_uv: [i32; 2] = [0; 2];
        let mut var_uv: [u32; 2] = [0; 2];
        let mut sse_uv: [u32; 2] = [0; 2];
        let mut plane: i32 = AOM_PLANE_U;
        while plane <= AOM_PLANE_V {
            let j: i32 = plane - 1;
            skip_uv[j as usize] = 1;
            if (*x).color_sensitivity[(plane - 1) as usize] != 0 {
                skip_uv[j as usize] = 0;
                let puv: *mut macroblock_plane =
                    &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize)
                        as *mut macroblock_plane;
                let puvd: *mut macroblockd_plane =
                    &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize)
                        as *mut macroblockd_plane;
                let uv_bsize: BLOCK_SIZE =
                    get_plane_block_size(bsize, (*puvd).subsampling_x, (*puvd).subsampling_y)
                        as BLOCK_SIZE;
                let shift_ac: i32 = if (*cpi).sf.rt_sf.increase_source_sad_thresh != 0 {
                    5
                } else {
                    3
                };
                let shift_dc: i32 = if (*cpi).sf.rt_sf.increase_source_sad_thresh != 0 {
                    4
                } else {
                    3
                };
                let uv_dc_thr: i64 = (*((*puv).dequant_QTX).offset(0) as i32
                    * *((*puv).dequant_QTX).offset(0) as i32
                    >> shift_dc) as i64;
                let uv_ac_thr: i64 = (*((*puv).dequant_QTX).offset(1) as i32
                    * *((*puv).dequant_QTX).offset(1) as i32
                    >> shift_ac) as i64;
                av1_enc_build_inter_predictor(
                    cm,
                    xd,
                    mi_row,
                    mi_col,
                    0 as *const BUFFER_SET,
                    bsize,
                    plane,
                    plane,
                );
                var_uv[j as usize] = ((*(*cpi).ppi).fn_ptr[uv_bsize as usize].vf)
                    .expect("non-null function pointer")(
                    (*puv).src.buf,
                    (*puv).src.stride,
                    (*puvd).dst.buf,
                    (*puvd).dst.stride,
                    &raw mut *sse_uv.as_mut_ptr().offset(j as isize),
                );
                if !(((var_uv[j as usize] as i64) < uv_ac_thr || var_uv[j as usize] == 0 as u32)
                    && (((sse_uv[j as usize]).wrapping_sub(var_uv[j as usize]) as i64) < uv_dc_thr
                        || sse_uv[j as usize] == var_uv[j as usize]))
                {
                    break;
                }
                skip_uv[j as usize] = 1;
            }
            plane += 1;
        }
        if skip_uv[0] & skip_uv[1] != 0 {
            *early_term = 1;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn calc_rate_dist_block_param(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    rd_stats: *mut RD_STATS,
    calculate_rd: i32,
    early_term: *mut i32,
    bsize: BLOCK_SIZE,
    sse: u32,
) {
    if calculate_rd != 0 {
        if *early_term == 0 {
            let bw: i32 = block_size_wide[bsize as usize] as i32;
            let bh: i32 = block_size_high[bsize as usize] as i32;
            model_rd_with_curvfit(
                cpi,
                x,
                bsize,
                AOM_PLANE_Y,
                (*rd_stats).sse,
                bw * bh,
                &raw mut (*rd_stats).rate,
                &raw mut (*rd_stats).dist,
            );
        }
        if *early_term != 0 {
            (*rd_stats).rate = 0;
            (*rd_stats).dist = (sse << 4) as i64;
        }
    }
}
unsafe extern "C-unwind" fn model_skip_for_sb_y_large_64(
    cpi: *mut AV1_COMP,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    rd_stats: *mut RD_STATS,
    early_term: *mut i32,
    calculate_rd: i32,
    best_sse: i64,
    var_output: *mut u32,
    var_prune_threshold: u32,
) {
    let mut sse: u32 = 0;
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblock_plane;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblockd_plane;
    let mut test_skip: i32 = 1;
    let mut var: u32 = 0;
    let mut sum: i32 = 0;
    let bw: i32 = b_width_log2_lookup[bsize as usize] as i32;
    let bh: i32 = b_height_log2_lookup[bsize as usize] as i32;
    let mut sse16x16: [u32; 64] = [
        0 as u32, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0,
    ];
    let mut var16x16: [u32; 64] = [
        0 as u32, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0,
    ];
    if cfg!(debug_assertions) as i32 != 0
        && !((**((*xd).mi).offset(0)).tx_size as i32 == TX_16X16 as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"xd->mi[0]->tx_size == TX_16X16\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            729 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"model_skip_for_sb_y_large_64\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(bsize as i32 > BLOCK_32X32 as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize > BLOCK_32X32\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            730 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"model_skip_for_sb_y_large_64\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    block_variance_16x16_dual(
        (*p).src.buf,
        (*p).src.stride,
        (*pd).dst.buf,
        (*pd).dst.stride,
        4 << bw,
        4 << bh,
        &raw mut sse,
        &raw mut sum,
        16,
        sse16x16.as_mut_ptr() as *mut u32,
        var16x16.as_mut_ptr() as *mut u32,
    );
    var = sse.wrapping_sub((sum as i64 * sum as i64 >> bw + bh + 4) as u32);
    if !var_output.is_null() {
        *var_output = var;
        if *var_output > var_prune_threshold {
            return;
        }
    }
    (*rd_stats).sse = sse as i64;
    *early_term = 0;
    set_force_skip_flag(cpi, x, sse, early_term);
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    if calculate_rd == 0
        && (*cpi).sf.rt_sf.sse_early_term_inter_search as u32 != 0
        && early_term_inter_search_with_sse(
            (*cpi).sf.rt_sf.sse_early_term_inter_search as i32,
            bsize,
            sse as i64,
            best_sse,
            (*mi).mode,
        ) != 0
    {
        test_skip = 0;
    }
    if *early_term != 0 {
        test_skip = 0;
    }
    if test_skip != 0 {
        let sse_tx: *const u32 = sse16x16.as_mut_ptr();
        let var_tx: *const u32 = var16x16.as_mut_ptr();
        let num_block: u32 = (1 << bw + bh - 2 >> 2) as u32;
        set_early_term_based_on_uv_plane(
            cpi,
            x,
            bsize,
            xd,
            mi_row,
            mi_col,
            early_term,
            num_block as i32,
            sse_tx,
            var_tx,
            sum,
            var,
            sse,
        );
    }
    calc_rate_dist_block_param(cpi, x, rd_stats, calculate_rd, early_term, bsize, sse);
}
unsafe extern "C-unwind" fn model_skip_for_sb_y_large(
    cpi: *mut AV1_COMP,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    rd_stats: *mut RD_STATS,
    early_term: *mut i32,
    calculate_rd: i32,
    best_sse: i64,
    var_output: *mut u32,
    var_prune_threshold: u32,
) {
    if (*x).force_zeromv_skip_for_blk != 0 {
        *early_term = 1;
        (*rd_stats).rate = 0;
        (*rd_stats).dist = 0 as i64;
        (*rd_stats).sse = 0 as i64;
        return;
    }
    let txfm_params: *const TxfmSearchParams = &raw mut (*x).txfm_search_params;
    if if (*txfm_params).tx_mode_search_type as i32 != ONLY_4X4 as i32
        && bsize as i32 > BLOCK_32X32 as i32
    {
        1
    } else {
        0
    } != 0
    {
        (**((*xd).mi).offset(0)).tx_size = TX_16X16 as i32 as TX_SIZE;
        model_skip_for_sb_y_large_64(
            cpi,
            bsize,
            mi_row,
            mi_col,
            x,
            xd,
            rd_stats,
            early_term,
            calculate_rd,
            best_sse,
            var_output,
            var_prune_threshold,
        );
        return;
    }
    let mut sse: u32 = 0;
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblock_plane;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblockd_plane;
    let mut test_skip: i32 = 1;
    let mut var: u32 = 0;
    let mut sum: i32 = 0;
    let bw: i32 = b_width_log2_lookup[bsize as usize] as i32;
    let bh: i32 = b_height_log2_lookup[bsize as usize] as i32;
    let mut sse8x8: [u32; 256] = [
        0 as u32, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let mut sum8x8: [i32; 256] = [0; 256];
    let mut var8x8: [u32; 256] = [
        0 as u32, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let mut tx_size: TX_SIZE = 0;
    block_variance(
        (*p).src.buf,
        (*p).src.stride,
        (*pd).dst.buf,
        (*pd).dst.stride,
        4 << bw,
        4 << bh,
        &raw mut sse,
        &raw mut sum,
        8,
        sse8x8.as_mut_ptr() as *mut u32,
        sum8x8.as_mut_ptr(),
        var8x8.as_mut_ptr() as *mut u32,
    );
    var = sse.wrapping_sub((sum as i64 * sum as i64 >> bw + bh + 4) as u32);
    if !var_output.is_null() {
        *var_output = var;
        if *var_output > var_prune_threshold {
            return;
        }
    }
    (*rd_stats).sse = sse as i64;
    *early_term = 0;
    tx_size = calculate_tx_size(cpi, bsize, x, var, sse, early_term);
    if cfg!(debug_assertions) as i32 != 0 && !(tx_size as i32 <= TX_16X16 as i32) {
        crate::platform::ferrisma_assert_fail(
            b"tx_size <= TX_16X16\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            835 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"model_skip_for_sb_y_large\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (tx_size as i32) < TX_8X8 as i32 {
        tx_size = TX_8X8 as i32 as TX_SIZE;
    }
    (**((*xd).mi).offset(0)).tx_size = tx_size;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    if calculate_rd == 0
        && (*cpi).sf.rt_sf.sse_early_term_inter_search as u32 != 0
        && early_term_inter_search_with_sse(
            (*cpi).sf.rt_sf.sse_early_term_inter_search as i32,
            bsize,
            sse as i64,
            best_sse,
            (*mi).mode,
        ) != 0
    {
        test_skip = 0;
    }
    if *early_term != 0 {
        test_skip = 0;
    }
    if test_skip != 0 {
        let mut sse16x16: [u32; 64] = [
            0 as u32, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0,
        ];
        let mut sum16x16: [i32; 64] = [0; 64];
        let mut var16x16: [u32; 64] = [
            0 as u32, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0,
        ];
        let mut sse_tx: *const u32 = sse8x8.as_mut_ptr();
        let mut var_tx: *const u32 = var8x8.as_mut_ptr();
        let mut num_blks: u32 = (1 << bw + bh - 2) as u32;
        if tx_size as i32 >= TX_16X16 as i32 {
            calculate_variance(
                bw,
                bh,
                TX_8X8 as i32 as TX_SIZE,
                sse8x8.as_mut_ptr(),
                sum8x8.as_mut_ptr(),
                var16x16.as_mut_ptr(),
                sse16x16.as_mut_ptr(),
                sum16x16.as_mut_ptr(),
            );
            sse_tx = sse16x16.as_mut_ptr();
            var_tx = var16x16.as_mut_ptr();
            num_blks = num_blks >> 2;
        }
        set_early_term_based_on_uv_plane(
            cpi,
            x,
            bsize,
            xd,
            mi_row,
            mi_col,
            early_term,
            num_blks as i32,
            sse_tx,
            var_tx,
            sum,
            var,
            sse,
        );
    }
    calc_rate_dist_block_param(cpi, x, rd_stats, calculate_rd, early_term, bsize, sse);
}
unsafe extern "C-unwind" fn model_rd_for_sb_y(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    rd_stats: *mut RD_STATS,
    var_out: *mut u32,
    calculate_rd: i32,
    early_term: *mut i32,
) {
    if (*x).force_zeromv_skip_for_blk != 0 && !early_term.is_null() {
        *early_term = 1;
        (*rd_stats).rate = 0;
        (*rd_stats).dist = 0 as i64;
        (*rd_stats).sse = 0 as i64;
    }
    let ref_0: i32 = (**((*xd).mi).offset(0)).ref_frame[0] as i32;
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            890 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"model_rd_for_sb_y\0"))
                .as_ptr(),
        );
    } else {
    };
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblock_plane;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblockd_plane;
    let mut sse: u32 = 0;
    let mut rate: i32 = 0;
    let mut dist: i64 = 0;
    let var: u32 = ((*(*cpi).ppi).fn_ptr[bsize as usize].vf).expect("non-null function pointer")(
        (*p).src.buf,
        (*p).src.stride,
        (*pd).dst.buf,
        (*pd).dst.stride,
        &raw mut sse,
    );
    let mut force_skip: i32 = 0;
    (**((*xd).mi).offset(0)).tx_size =
        calculate_tx_size(cpi, bsize, x, var, sse, &raw mut force_skip);
    if !var_out.is_null() {
        *var_out = var;
    }
    if calculate_rd != 0 && (force_skip == 0 || ref_0 == INTRA_FRAME as i32) {
        let bwide: i32 = block_size_wide[bsize as usize] as i32;
        let bhigh: i32 = block_size_high[bsize as usize] as i32;
        model_rd_with_curvfit(
            cpi,
            x,
            bsize,
            AOM_PLANE_Y,
            sse as i64,
            bwide * bhigh,
            &raw mut rate,
            &raw mut dist,
        );
    } else {
        rate = i32::MAX;
        dist = i32::MAX as i64;
    }
    (*rd_stats).sse = sse as i64;
    (*x).pred_sse[ref_0 as usize] = if sse
        < (2147483647 as u32)
            .wrapping_mul(2 as u32)
            .wrapping_add(1 as u32)
    {
        sse
    } else {
        (2147483647 as u32)
            .wrapping_mul(2 as u32)
            .wrapping_add(1 as u32)
    };
    if force_skip != 0 && ref_0 > INTRA_FRAME as i32 {
        rate = 0;
        dist = (sse as i64) << 4;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(rate >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"rate >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            923 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"model_rd_for_sb_y\0"))
                .as_ptr(),
        );
    } else {
    };
    (*rd_stats).skip_txfm = (rate == 0) as i32 as u8;
    rate = if rate < 2147483647 { rate } else { 2147483647 };
    (*rd_stats).rate = rate;
    (*rd_stats).dist = dist;
}
#[inline]
unsafe extern "C-unwind" fn get_drl_cost(
    this_mode: PREDICTION_MODE,
    ref_mv_idx: i32,
    mbmi_ext: *const MB_MODE_INFO_EXT,
    drl_mode_cost0: *const [i32; 2],
    ref_frame_type: i8,
) -> i32 {
    let mut cost: i32 = 0;
    if this_mode as i32 == NEWMV as i32 || this_mode as i32 == NEW_NEWMV as i32 {
        let mut idx: i32 = 0;
        while idx < 2 {
            if (*mbmi_ext).ref_mv_count[ref_frame_type as usize] as i32 > idx + 1 {
                let drl_ctx: u8 =
                    av1_drl_ctx(((*mbmi_ext).weight[ref_frame_type as usize]).as_ptr(), idx);
                cost +=
                    (*drl_mode_cost0.offset(drl_ctx as isize))[(ref_mv_idx != idx) as i32 as usize];
                if ref_mv_idx == idx {
                    return cost;
                }
            }
            idx += 1;
        }
        return cost;
    }
    if have_nearmv_in_inter_mode(this_mode) != 0 {
        let mut idx_0: i32 = 1;
        while idx_0 < 3 {
            if (*mbmi_ext).ref_mv_count[ref_frame_type as usize] as i32 > idx_0 + 1 {
                let drl_ctx_0: u8 = av1_drl_ctx(
                    ((*mbmi_ext).weight[ref_frame_type as usize]).as_ptr(),
                    idx_0,
                );
                cost += (*drl_mode_cost0.offset(drl_ctx_0 as isize))
                    [(ref_mv_idx != idx_0 - 1) as i32 as usize];
                if ref_mv_idx == idx_0 - 1 {
                    return cost;
                }
            }
            idx_0 += 1;
        }
        return cost;
    }
    return cost;
}
unsafe extern "C-unwind" fn cost_mv_ref(
    mode_costs: *const ModeCosts,
    mode: PREDICTION_MODE,
    mode_context: i16,
) -> i32 {
    if is_inter_compound_mode(mode) != 0 {
        return (*mode_costs).inter_compound_mode_cost[mode_context as usize]
            [(mode as i32 - NEAREST_NEARESTMV as i32) as u8 as usize];
    }
    let mut mode_cost: i32 = 0;
    let mut mode_ctx: i16 = (mode_context as i32 & NEWMV_CTX_MASK) as i16;
    if cfg!(debug_assertions) as i32 != 0 && is_inter_mode(mode) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"is_inter_mode(mode)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            970 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"cost_mv_ref\0"))
                .as_ptr(),
        );
    } else {
    };
    if mode as i32 == NEWMV as i32 {
        mode_cost = (*mode_costs).newmv_mode_cost[mode_ctx as usize][0];
        return mode_cost;
    } else {
        mode_cost = (*mode_costs).newmv_mode_cost[mode_ctx as usize][1];
        mode_ctx = (mode_context as i32 >> GLOBALMV_OFFSET & GLOBALMV_CTX_MASK) as i16;
        if mode as i32 == GLOBALMV as i32 {
            mode_cost += (*mode_costs).zeromv_mode_cost[mode_ctx as usize][0];
            return mode_cost;
        } else {
            mode_cost += (*mode_costs).zeromv_mode_cost[mode_ctx as usize][1];
            mode_ctx = (mode_context as i32 >> REFMV_OFFSET & REFMV_CTX_MASK) as i16;
            mode_cost += (*mode_costs).refmv_mode_cost[mode_ctx as usize]
                [(mode as i32 != NEARESTMV as i32) as i32 as usize];
            return mode_cost;
        }
    };
}
unsafe extern "C-unwind" fn newmv_diff_bias(
    xd: *mut MACROBLOCKD,
    this_mode: PREDICTION_MODE,
    this_rdc: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    mv_row: i32,
    mv_col: i32,
    speed: i32,
    spatial_variance: u32,
    content_state_sb: CONTENT_STATE_SB,
) {
    if this_mode as i32 == NEWMV as i32 {
        let mut al_mv_average_row: i32 = 0;
        let mut al_mv_average_col: i32 = 0;
        let mut row_diff: i32 = 0;
        let mut col_diff: i32 = 0;
        let mut above_mv_valid: i32 = 0;
        let mut left_mv_valid: i32 = 0;
        let mut above_row: i32 = INVALID_MV_ROW_COL;
        let mut above_col: i32 = INVALID_MV_ROW_COL;
        let mut left_row: i32 = INVALID_MV_ROW_COL;
        let mut left_col: i32 = INVALID_MV_ROW_COL;
        if bsize as i32 >= BLOCK_64X64 as i32
            && content_state_sb.source_sad_nonrd as u32 != kHighSad as i32 as u32
            && spatial_variance < 300 as u32
            && (mv_row > 16 || mv_row < -16 || mv_col > 16 || mv_col < -16)
        {
            (*this_rdc).rdcost = (*this_rdc).rdcost << 2;
            return;
        }
        if !((*xd).above_mbmi).is_null() {
            above_mv_valid = ((*(*xd).above_mbmi).mv[0].as_int != INVALID_MV as u32) as i32;
            above_row = (*(*xd).above_mbmi).mv[0].as_mv.row as i32;
            above_col = (*(*xd).above_mbmi).mv[0].as_mv.col as i32;
        }
        if !((*xd).left_mbmi).is_null() {
            left_mv_valid = ((*(*xd).left_mbmi).mv[0].as_int != INVALID_MV as u32) as i32;
            left_row = (*(*xd).left_mbmi).mv[0].as_mv.row as i32;
            left_col = (*(*xd).left_mbmi).mv[0].as_mv.col as i32;
        }
        if above_mv_valid != 0 && left_mv_valid != 0 {
            al_mv_average_row = above_row + left_row + 1 >> 1;
            al_mv_average_col = above_col + left_col + 1 >> 1;
        } else if above_mv_valid != 0 {
            al_mv_average_row = above_row;
            al_mv_average_col = above_col;
        } else if left_mv_valid != 0 {
            al_mv_average_row = left_row;
            al_mv_average_col = left_col;
        } else {
            al_mv_average_col = 0;
            al_mv_average_row = al_mv_average_col;
        }
        row_diff = al_mv_average_row - mv_row;
        col_diff = al_mv_average_col - mv_col;
        if row_diff > 80 || row_diff < -80 || col_diff > 80 || col_diff < -80 {
            if bsize as i32 >= BLOCK_32X32 as i32 {
                (*this_rdc).rdcost = (*this_rdc).rdcost << 1;
            } else {
                (*this_rdc).rdcost = 5 as i64 * (*this_rdc).rdcost >> 2;
            }
        }
    } else if speed >= 8
        && spatial_variance < 150 as u32
        && (mv_row > 64 || mv_row < -64 || mv_col > 64 || mv_col < -64)
    {
        (*this_rdc).rdcost = 5 as i64 * (*this_rdc).rdcost >> 2;
    }
}
#[inline]
unsafe extern "C-unwind" fn update_thresh_freq_fact(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    ref_frame: MV_REFERENCE_FRAME,
    best_mode_idx: THR_MODES,
    mode: PREDICTION_MODE,
) {
    let thr_mode_idx: THR_MODES = mode_idx[ref_frame as usize][mode_offset(mode) as usize];
    let min_size: BLOCK_SIZE = (if bsize as i32 - 3 > BLOCK_4X4 as i32 {
        bsize as i32 - 3
    } else {
        BLOCK_4X4 as i32
    }) as BLOCK_SIZE;
    let max_size: BLOCK_SIZE = (if (bsize as i32 + 6) < BLOCK_128X128 as i32 {
        bsize as i32 + 6
    } else {
        BLOCK_128X128 as i32
    }) as BLOCK_SIZE;
    let mut bs: BLOCK_SIZE = min_size;
    while bs as i32 <= max_size as i32 {
        let freq_fact: *mut i32 =
            &raw mut *(*((*x).thresh_freq_fact).as_mut_ptr().offset(bs as isize))
                .as_mut_ptr()
                .offset(thr_mode_idx as isize) as *mut i32;
        if thr_mode_idx as i32 == best_mode_idx as i32 {
            *freq_fact -= *freq_fact >> 4;
        } else {
            *freq_fact =
                if (*freq_fact + 1) < (*cpi).sf.inter_sf.adaptive_rd_thresh * ((1 << 5) << 1) {
                    *freq_fact + 1
                } else {
                    (*cpi).sf.inter_sf.adaptive_rd_thresh * ((1 << 5) << 1)
                };
        }
        bs = (bs as i32 + 3) as BLOCK_SIZE;
    }
}
unsafe extern "C-unwind" fn search_filter_ref(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    this_rdc: *mut RD_STATS,
    inter_pred_params_sr: *mut InterPredParams,
    mi_row: i32,
    mi_col: i32,
    tmp_buffer: *mut PRED_BUFFER,
    bsize: BLOCK_SIZE,
    reuse_inter_pred: i32,
    this_mode_pred: *mut *mut PRED_BUFFER,
    this_early_term: *mut i32,
    var: *mut u32,
    use_model_yrd_large: i32,
    best_sse: i64,
    is_single_pred: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblockd_plane;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let dim_factor: i32 = if (*cpi).sf.interp_sf.disable_dual_filter == 0 {
        FILTER_SEARCH_SIZE
    } else {
        1
    };
    let mut pf_rd_stats: [RD_STATS; 4] = [
        {
            let init = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            init
        },
        RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        },
        RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        },
        RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        },
    ];
    let mut pf_tx_size: [TX_SIZE; 4] = [0 as TX_SIZE, 0, 0, 0];
    let mut current_pred: *mut PRED_BUFFER = *this_mode_pred;
    let mut best_skip: i32 = 0;
    let mut best_early_term: i32 = 0;
    let mut best_cost: i64 = i64::MAX as i64;
    let mut best_filter_index: i32 = -1;
    let mut subpel_params: SubpelParams = SubpelParams {
        xs: 0,
        ys: 0,
        subpel_x: 0,
        subpel_y: 0,
        pos_x: 0,
        pos_y: 0,
    };
    if is_single_pred != 0 {
        init_inter_mode_params(
            &raw mut (*((*mi).mv).as_mut_ptr().offset(0)).as_mv,
            inter_pred_params_sr,
            &raw mut subpel_params,
            (*xd).block_ref_scale_factors[0],
            (*((*pd).pre).as_mut_ptr()).width,
            (*((*pd).pre).as_mut_ptr()).height,
        );
    }
    let mut filter_idx: i32 = 0;
    while filter_idx < FILTER_SEARCH_SIZE * FILTER_SEARCH_SIZE {
        let mut cost: i64 = 0;
        if !((*cpi).sf.interp_sf.disable_dual_filter != 0
            && filters_ref_set[filter_idx as usize].as_filters.x_filter as i32
                != filters_ref_set[filter_idx as usize].as_filters.y_filter as i32)
        {
            (*mi).interp_filters.as_int = filters_ref_set[filter_idx as usize].as_int;
            if is_single_pred != 0 {
                av1_enc_build_inter_predictor_y_nonrd(
                    xd,
                    inter_pred_params_sr,
                    &raw mut subpel_params,
                );
            } else {
                av1_enc_build_inter_predictor(
                    cm,
                    xd,
                    mi_row,
                    mi_col,
                    0 as *const BUFFER_SET,
                    bsize,
                    AOM_PLANE_Y,
                    AOM_PLANE_Y,
                );
            }
            let mut curr_var: u32 = u32::MAX;
            if use_model_yrd_large != 0 {
                model_skip_for_sb_y_large(
                    cpi,
                    bsize,
                    mi_row,
                    mi_col,
                    x,
                    xd,
                    &raw mut *pf_rd_stats.as_mut_ptr().offset(filter_idx as isize),
                    this_early_term,
                    1,
                    best_sse,
                    &raw mut curr_var,
                    u32::MAX,
                );
            } else {
                model_rd_for_sb_y(
                    cpi,
                    bsize,
                    x,
                    xd,
                    &raw mut *pf_rd_stats.as_mut_ptr().offset(filter_idx as isize),
                    &raw mut curr_var,
                    1,
                    0 as *mut i32,
                );
            }
            pf_rd_stats[filter_idx as usize].rate += av1_get_switchable_rate(
                x,
                xd,
                (*cm).features.interp_filter,
                (*(*cm).seq_params).enable_dual_filter as i32,
            );
            cost = (pf_rd_stats[filter_idx as usize].rate as i64 * (*x).rdmult as i64
                + (1 << 9 >> 1) as i64
                >> 9)
                + pf_rd_stats[filter_idx as usize].dist * (1 << RDDIV_BITS) as i64;
            pf_tx_size[filter_idx as usize] = (*mi).tx_size;
            if cost < best_cost {
                *var = curr_var;
                best_filter_index = filter_idx;
                best_cost = cost;
                best_skip = pf_rd_stats[filter_idx as usize].skip_txfm as i32;
                best_early_term = *this_early_term;
                if reuse_inter_pred != 0 {
                    if *this_mode_pred != current_pred {
                        free_pred_buffer(*this_mode_pred);
                        *this_mode_pred = current_pred;
                    }
                    current_pred = &raw mut *tmp_buffer.offset((get_pred_buffer
                        as unsafe extern "C-unwind" fn(*mut PRED_BUFFER, i32) -> i32)(
                        tmp_buffer, 3
                    ) as isize) as *mut PRED_BUFFER;
                    (*pd).dst.buf = (*current_pred).data;
                    (*pd).dst.stride = bw;
                }
            }
        }
        filter_idx += 1;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(best_filter_index >= 0 && best_filter_index < dim_factor * 2)
    {
        crate::platform::ferrisma_assert_fail(
            b"best_filter_index >= 0 && best_filter_index < dim_factor * FILTER_SEARCH_SIZE\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            1272 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"search_filter_ref\0"))
                .as_ptr(),
        );
    } else {
    };
    if reuse_inter_pred != 0 && *this_mode_pred != current_pred {
        free_pred_buffer(current_pred);
    }
    (*mi).interp_filters.as_int = filters_ref_set[best_filter_index as usize].as_int;
    (*mi).tx_size = pf_tx_size[best_filter_index as usize];
    (*this_rdc).rate = pf_rd_stats[best_filter_index as usize].rate;
    (*this_rdc).dist = pf_rd_stats[best_filter_index as usize].dist;
    (*this_rdc).sse = pf_rd_stats[best_filter_index as usize].sse;
    (*this_rdc).skip_txfm = (best_skip != 0 || best_early_term != 0) as i32 as u8;
    *this_early_term = best_early_term;
    if reuse_inter_pred != 0 {
        (*pd).dst.buf = (**this_mode_pred).data;
        (*pd).dst.stride = (**this_mode_pred).stride;
    } else if best_filter_index < dim_factor * FILTER_SEARCH_SIZE - 1 {
        if is_single_pred != 0 {
            av1_enc_build_inter_predictor_y_nonrd(xd, inter_pred_params_sr, &raw mut subpel_params);
        } else {
            av1_enc_build_inter_predictor(
                cm,
                xd,
                mi_row,
                mi_col,
                0 as *const BUFFER_SET,
                bsize,
                AOM_PLANE_Y,
                AOM_PLANE_Y,
            );
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn is_warped_mode_allowed(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mbmi: *const MB_MODE_INFO,
) -> i32 {
    let features: *const FeatureFlags = &(*cpi).common.features;
    let xd: *const MACROBLOCKD = &raw mut (*x).e_mbd;
    if (*cpi).sf.inter_sf.extra_prune_warped != 0 {
        return 0;
    }
    if has_second_ref(mbmi) != 0 {
        return 0;
    }
    let mut last_motion_mode_allowed: MOTION_MODE = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    if (*features).switchable_motion_mode {
        last_motion_mode_allowed = motion_mode_allowed(
            (*xd).global_motion,
            xd,
            mbmi,
            (*features).allow_warped_motion as i32,
        );
    }
    if last_motion_mode_allowed as i32 == WARPED_CAUSAL as i32 {
        return 1;
    }
    return 0;
}
unsafe extern "C-unwind" fn calc_num_proj_ref(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    mi: *mut MB_MODE_INFO,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let features: *const FeatureFlags = &raw mut (*cm).features;
    (*mi).num_proj_ref = 1 as u8;
    let warp_sample_info: *mut WARP_SAMPLE_INFO = &raw mut *((*x).warp_sample_info)
        .as_mut_ptr()
        .offset(*((*mi).ref_frame).as_mut_ptr().offset(0) as isize)
        as *mut WARP_SAMPLE_INFO;
    let pts0: *mut i32 = ((*warp_sample_info).pts).as_mut_ptr();
    let pts_inref0: *mut i32 = ((*warp_sample_info).pts_inref).as_mut_ptr();
    let mut last_motion_mode_allowed: MOTION_MODE = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    if (*features).switchable_motion_mode {
        last_motion_mode_allowed = motion_mode_allowed(
            (*xd).global_motion,
            xd,
            mi,
            (*features).allow_warped_motion as i32,
        );
    }
    if last_motion_mode_allowed as i32 == WARPED_CAUSAL as i32 {
        if (*warp_sample_info).num < 0 {
            (*warp_sample_info).num = av1_findSamples(cm, xd, pts0, pts_inref0) as i32;
        }
        (*mi).num_proj_ref = (*warp_sample_info).num as u8;
    }
}
unsafe extern "C-unwind" fn search_motion_mode(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    this_rdc: *mut RD_STATS,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    this_early_term: *mut i32,
    use_model_yrd_large: i32,
    rate_mv: *mut i32,
    best_sse: i64,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let features: *const FeatureFlags = &raw mut (*cm).features;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mut pf_rd_stats: [RD_STATS; 2] = [
        {
            let init = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            init
        },
        RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        },
    ];
    let mut best_skip: i32 = 0;
    let mut best_early_term: i32 = 0;
    let mut best_cost: i64 = i64::MAX as i64;
    let mut best_mode_index: i32 = -1;
    let interp_filter: i32 = (*features).interp_filter as i32;
    let motion_modes: [MOTION_MODE; 2] = [
        SIMPLE_TRANSLATION as i32 as MOTION_MODE,
        WARPED_CAUSAL as i32 as MOTION_MODE,
    ];
    let mut mode_search_size: i32 = if is_warped_mode_allowed(cpi, x, mi) != 0 {
        2
    } else {
        1
    };
    let warp_sample_info: *mut WARP_SAMPLE_INFO = &raw mut *((*x).warp_sample_info)
        .as_mut_ptr()
        .offset(*((*mi).ref_frame).as_mut_ptr().offset(0) as isize)
        as *mut WARP_SAMPLE_INFO;
    let pts0: *mut i32 = ((*warp_sample_info).pts).as_mut_ptr();
    let pts_inref0: *mut i32 = ((*warp_sample_info).pts_inref).as_mut_ptr();
    let total_samples: i32 = (*mi).num_proj_ref as i32;
    if total_samples == 0 {
        mode_search_size = 1;
    }
    let base_mbmi: MB_MODE_INFO = *mi;
    let mut best_mbmi: MB_MODE_INFO = MB_MODE_INFO {
        bsize: BLOCK_4X4,
        partition: 0,
        mode: 0,
        uv_mode: 0,
        current_qindex: 0,
        mv: [int_mv { as_int: 0 }; 2],
        ref_frame: [0; 2],
        interp_filters: int_interpfilters { as_int: 0 },
        motion_mode: 0,
        num_proj_ref: 0,
        overlappable_neighbors: 0,
        wm_params: WarpedMotionParams {
            wmmat: [0; 6],
            alpha: 0,
            beta: 0,
            gamma: 0,
            delta: 0,
            wmtype: 0,
            invalid: 0,
        },
        interintra_mode: 0,
        interintra_wedge_index: 0,
        interinter_comp: INTERINTER_COMPOUND_DATA {
            seg_mask: 0 as *mut u8,
            wedge_index: 0,
            wedge_sign: 0,
            mask_type: 0,
            type_0: 0,
        },
        angle_delta: [0; 2],
        filter_intra_mode_info: FILTER_INTRA_MODE_INFO {
            filter_intra_mode: 0,
            use_filter_intra: 0,
        },
        cfl_alpha_signs: 0,
        cfl_alpha_idx: 0,
        palette_mode_info: PALETTE_MODE_INFO {
            palette_colors: [0; 24],
            palette_size: [0; 2],
        },
        skip_txfm: 0,
        tx_size: 0,
        inter_tx_size: [0; 16],
        delta_lf_from_base: 0,
        delta_lf: [0; 4],
        segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength: [0; 2],
        c2rust_padding: [0; 7],
    };
    let mut current_block_43: u64;
    let mut mode_index: i32 = 0;
    while mode_index < mode_search_size {
        let mut cost: i64 = i64::MAX as i64;
        let motion_mode: MOTION_MODE = motion_modes[mode_index as usize];
        *mi = base_mbmi;
        (*mi).motion_mode = motion_mode;
        if motion_mode as i32 == SIMPLE_TRANSLATION as i32 {
            (*mi).interp_filters = av1_broadcast_interp_filter(EIGHTTAP_REGULAR);
            av1_enc_build_inter_predictor(
                cm,
                xd,
                mi_row,
                mi_col,
                0 as *const BUFFER_SET,
                bsize,
                AOM_PLANE_Y,
                AOM_PLANE_Y,
            );
            if use_model_yrd_large != 0 {
                model_skip_for_sb_y_large(
                    cpi,
                    bsize,
                    mi_row,
                    mi_col,
                    x,
                    xd,
                    &raw mut *pf_rd_stats.as_mut_ptr().offset(mode_index as isize),
                    this_early_term,
                    1,
                    best_sse,
                    0 as *mut u32,
                    u32::MAX,
                );
            } else {
                model_rd_for_sb_y(
                    cpi,
                    bsize,
                    x,
                    xd,
                    &raw mut *pf_rd_stats.as_mut_ptr().offset(mode_index as isize),
                    0 as *mut u32,
                    1,
                    0 as *mut i32,
                );
            }
            pf_rd_stats[mode_index as usize].rate += av1_get_switchable_rate(
                x,
                xd,
                (*cm).features.interp_filter,
                (*(*cm).seq_params).enable_dual_filter as i32,
            );
            cost = (pf_rd_stats[mode_index as usize].rate as i64 * (*x).rdmult as i64
                + (1 << 9 >> 1) as i64
                >> 9)
                + pf_rd_stats[mode_index as usize].dist * (1 << RDDIV_BITS) as i64;
            current_block_43 = 0;
        } else if motion_mode as i32 == WARPED_CAUSAL as i32 {
            let mut pts: [i32; 16] = [0; 16];
            let mut pts_inref: [i32; 16] = [0; 16];
            let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
            (*mi).wm_params.wmtype = AFFINE as i32 as TransformationType;
            (*mi).interp_filters =
                av1_broadcast_interp_filter(av1_unswitchable_filter(interp_filter as InterpFilter));
            memcpy(
                pts.as_mut_ptr() as *mut core::ffi::c_void,
                pts0 as *const core::ffi::c_void,
                ((total_samples * 2) as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
            );
            memcpy(
                pts_inref.as_mut_ptr() as *mut core::ffi::c_void,
                pts_inref0 as *const core::ffi::c_void,
                ((total_samples * 2) as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
            );
            if (*mi).num_proj_ref as i32 > 1 {
                (*mi).num_proj_ref = av1_selectSamples(
                    &raw mut (*((*mi).mv).as_mut_ptr().offset(0)).as_mv,
                    pts.as_mut_ptr(),
                    pts_inref.as_mut_ptr(),
                    (*mi).num_proj_ref as i32,
                    bsize,
                );
            }
            if av1_find_projection(
                (*mi).num_proj_ref as i32,
                pts.as_mut_ptr(),
                pts_inref.as_mut_ptr(),
                bsize,
                (*mi).mv[0].as_mv.row as i32,
                (*mi).mv[0].as_mv.col as i32,
                &raw mut (*mi).wm_params,
                mi_row,
                mi_col,
            ) == 0
            {
                if (*mi).mode as i32 == NEWMV as i32 {
                    let mv0: int_mv = (*mi).mv[0];
                    let wm_params0: WarpedMotionParams = (*mi).wm_params;
                    let num_proj_ref0: i32 = (*mi).num_proj_ref as i32;
                    let ref_mv: int_mv = av1_get_ref_mv(x, 0) as int_mv;
                    let mut ms_params: SUBPEL_MOTION_SEARCH_PARAMS = SUBPEL_MOTION_SEARCH_PARAMS {
                        allow_hp: 0,
                        cost_list: 0 as *const i32,
                        forced_stop: 0,
                        iters_per_step: 0,
                        mv_limits: SubpelMvLimits {
                            col_min: 0,
                            col_max: 0,
                            row_min: 0,
                            row_max: 0,
                        },
                        mv_cost_params: MV_COST_PARAMS {
                            ref_mv: 0 as *const MV,
                            full_ref_mv: fullpel_mv { row: 0, col: 0 },
                            mv_cost_type: 0,
                            mvjcost: 0 as *const i32,
                            mvcost: [0 as *const i32; 2],
                            error_per_bit: 0,
                            sad_per_bit: 0,
                        },
                        var_params: SUBPEL_SEARCH_VAR_PARAMS {
                            vfp: 0 as *const aom_variance_fn_ptr_t,
                            subpel_search_type: 0,
                            ms_buffers: MSBuffers {
                                ref_0: 0 as *const buf_2d,
                                src: 0 as *const buf_2d,
                                second_pred: 0 as *const u8,
                                mask: 0 as *const u8,
                                mask_stride: 0,
                                inv_mask: 0,
                                wsrc: 0 as *const i32,
                                obmc_mask: 0 as *const i32,
                            },
                            w: 0,
                            h: 0,
                        },
                    };
                    av1_make_default_subpel_ms_params(
                        &raw mut ms_params,
                        cpi,
                        x,
                        bsize,
                        &ref_mv.as_mv,
                        0 as *const i32,
                    );
                    av1_refine_warped_mv(
                        xd,
                        cm,
                        &raw mut ms_params,
                        bsize,
                        pts0,
                        pts_inref0,
                        total_samples,
                        (*cpi).sf.mv_sf.warp_search_method,
                        (*cpi).sf.mv_sf.warp_search_iters,
                    );
                    if (*mi).mv[0].as_int == ref_mv.as_int {
                        current_block_43 = 1;
                    } else {
                        if mv0.as_int != (*mi).mv[0].as_int {
                            let tmp_rate_mv: i32 = av1_mv_bit_cost(
                                &raw mut (*((*mi).mv).as_mut_ptr().offset(0)).as_mv,
                                &ref_mv.as_mv,
                                ((*(*x).mv_costs).nmv_joint_cost).as_mut_ptr(),
                                (*(*x).mv_costs).mv_cost_stack as *const *mut i32,
                                MV_COST_WEIGHT,
                            );
                            *rate_mv = tmp_rate_mv;
                        } else {
                            (*mi).mv[0] = mv0;
                            (*mi).wm_params = wm_params0;
                            (*mi).num_proj_ref = num_proj_ref0 as u8;
                        }
                        current_block_43 = 2;
                    }
                } else {
                    current_block_43 = 2;
                }
                match current_block_43 {
                    1 => {}
                    _ => {
                        av1_enc_build_inter_predictor(
                            cm,
                            xd,
                            mi_row,
                            mi_col,
                            0 as *const BUFFER_SET,
                            bsize,
                            AOM_PLANE_Y,
                            av1_num_planes(cm) - 1,
                        );
                        if use_model_yrd_large != 0 {
                            model_skip_for_sb_y_large(
                                cpi,
                                bsize,
                                mi_row,
                                mi_col,
                                x,
                                xd,
                                &raw mut *pf_rd_stats.as_mut_ptr().offset(mode_index as isize),
                                this_early_term,
                                1,
                                best_sse,
                                0 as *mut u32,
                                u32::MAX,
                            );
                        } else {
                            model_rd_for_sb_y(
                                cpi,
                                bsize,
                                x,
                                xd,
                                &raw mut *pf_rd_stats.as_mut_ptr().offset(mode_index as isize),
                                0 as *mut u32,
                                1,
                                0 as *mut i32,
                            );
                        }
                        pf_rd_stats[mode_index as usize].rate += (*mode_costs).motion_mode_cost
                            [bsize as usize][(*mi).motion_mode as usize];
                        cost = (pf_rd_stats[mode_index as usize].rate as i64 * (*x).rdmult as i64
                            + (1 << 9 >> 1) as i64
                            >> 9)
                            + pf_rd_stats[mode_index as usize].dist * (1 << RDDIV_BITS) as i64;
                        current_block_43 = 0;
                    }
                }
            } else {
                cost = i64::MAX as i64;
                current_block_43 = 0;
            }
        } else {
            current_block_43 = 0;
        }
        match current_block_43 {
            0 => {
                if cost < best_cost {
                    best_mode_index = mode_index;
                    best_cost = cost;
                    best_skip = pf_rd_stats[mode_index as usize].skip_txfm as i32;
                    best_early_term = *this_early_term;
                    best_mbmi = *mi;
                }
            }
            _ => {}
        }
        mode_index += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(best_mode_index >= 0 && best_mode_index < 2) {
        crate::platform::ferrisma_assert_fail(
            b"best_mode_index >= 0 && best_mode_index < FILTER_SEARCH_SIZE\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            1483 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"search_motion_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    *mi = best_mbmi;
    (*this_rdc).rate = pf_rd_stats[best_mode_index as usize].rate;
    (*this_rdc).dist = pf_rd_stats[best_mode_index as usize].dist;
    (*this_rdc).sse = pf_rd_stats[best_mode_index as usize].sse;
    (*this_rdc).skip_txfm = (best_skip != 0 || best_early_term != 0) as i32 as u8;
    *this_early_term = best_early_term;
    if best_mode_index < FILTER_SEARCH_SIZE - 1 {
        av1_enc_build_inter_predictor(
            cm,
            xd,
            mi_row,
            mi_col,
            0 as *const BUFFER_SET,
            bsize,
            AOM_PLANE_Y,
            AOM_PLANE_Y,
        );
    }
}
unsafe extern "C-unwind" fn should_prune_intra_modes_using_neighbors(
    xd: *const MACROBLOCKD,
    enable_intra_mode_pruning_using_neighbors: bool,
    this_mode: PREDICTION_MODE,
    above_mode: PREDICTION_MODE,
    left_mode: PREDICTION_MODE,
) -> bool {
    if !enable_intra_mode_pruning_using_neighbors {
        return 0 != 0;
    }
    if this_mode as i32 == DC_PRED as i32 {
        return 0 != 0;
    }
    return (*xd).up_available as i32 != 0
        && this_mode as i32 != above_mode as i32
        && (*xd).left_available as i32 != 0
        && this_mode as i32 != left_mode as i32;
}
unsafe extern "C-unwind" fn av1_search_intrabc_nonrd(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    this_rdc: *mut RD_STATS,
    best_dv: *mut int_mv,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    (*this_rdc).rdcost = i64::MAX as i64;
    let mut ori_pre: [buf_2d; 3] = [buf_2d {
        buf: 0 as *mut u8,
        buf0: 0 as *mut u8,
        width: 0,
        height: 0,
        stride: 0,
    }; 3];
    let mut i: i32 = 0;
    while i < num_planes {
        ori_pre[i as usize] = (*xd).plane[i as usize].pre[0];
        i += 1;
    }
    let mut yv12_mb: [buf_2d; 3] = [buf_2d {
        buf: 0 as *mut u8,
        buf0: 0 as *mut u8,
        width: 0,
        height: 0,
        stride: 0,
    }; 3];
    av1_setup_pred_block(
        xd,
        yv12_mb.as_mut_ptr(),
        (*xd).cur_buf,
        0 as *const scale_factors,
        0 as *const scale_factors,
        num_planes,
    );
    let mut i_0: i32 = 0;
    while i_0 < num_planes {
        (*xd).plane[i_0 as usize].pre[0] = yv12_mb[i_0 as usize];
        i_0 += 1;
    }
    let mbmi_ext: *mut MB_MODE_INFO_EXT = &raw mut (*x).mbmi_ext;
    let ref_frame: MV_REFERENCE_FRAME = INTRA_FRAME as i32 as MV_REFERENCE_FRAME;
    av1_find_mv_refs(
        cm,
        xd,
        mi,
        ref_frame,
        ((*mbmi_ext).ref_mv_count).as_mut_ptr(),
        ((*xd).ref_mv_stack).as_mut_ptr(),
        ((*xd).weight).as_mut_ptr(),
        0 as *mut [int_mv; 2],
        ((*mbmi_ext).global_mvs).as_mut_ptr(),
        ((*mbmi_ext).mode_context).as_mut_ptr(),
    );
    av1_copy_usable_ref_mv_stack_and_weight(xd, mbmi_ext, ref_frame);
    let mut nearestmv: int_mv = int_mv { as_int: 0 };
    let mut nearmv: int_mv = int_mv { as_int: 0 };
    av1_find_best_ref_mvs_from_stack(
        0,
        mbmi_ext,
        ref_frame,
        &raw mut nearestmv,
        &raw mut nearmv,
        0,
    );
    if nearestmv.as_int == INVALID_MV as u32 {
        nearestmv.as_int = 0 as u32;
    }
    if nearmv.as_int == INVALID_MV as u32 {
        nearmv.as_int = 0 as u32;
    }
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
            mi_row,
        );
    }
    if cfg!(debug_assertions) as i32 != 0 && !(dv_ref.as_mv.col as i32 & 7 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"(dv_ref.as_mv.col & 7) == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            1629 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_search_intrabc_nonrd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(dv_ref.as_mv.row as i32 & 7 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"(dv_ref.as_mv.row & 7) == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            1630 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_search_intrabc_nonrd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*mbmi_ext).ref_mv_stack[INTRA_FRAME as i32 as usize][0].this_mv = dv_ref;
    let mut fullms_params: FULLPEL_MOTION_SEARCH_PARAMS = FULLPEL_MOTION_SEARCH_PARAMS {
        bsize: BLOCK_4X4,
        vfp: 0 as *const aom_variance_fn_ptr_t,
        ms_buffers: MSBuffers {
            ref_0: 0 as *const buf_2d,
            src: 0 as *const buf_2d,
            second_pred: 0 as *const u8,
            mask: 0 as *const u8,
            mask_stride: 0,
            inv_mask: 0,
            wsrc: 0 as *const i32,
            obmc_mask: 0 as *const i32,
        },
        search_method: 0,
        search_sites: 0 as *const search_site_config,
        mv_limits: FullMvLimits {
            col_min: 0,
            col_max: 0,
            row_min: 0,
            row_max: 0,
        },
        run_mesh_search: 0,
        prune_mesh_search: 0,
        mesh_search_mv_diff_threshold: 0,
        force_mesh_thresh: 0,
        mesh_patterns: [0 as *const MESH_PATTERN; 2],
        fine_search_interval: 0,
        is_intra_mode: 0,
        fast_obmc_search: 0,
        mv_cost_params: MV_COST_PARAMS {
            ref_mv: 0 as *const MV,
            full_ref_mv: fullpel_mv { row: 0, col: 0 },
            mv_cost_type: 0,
            mvjcost: 0 as *const i32,
            mvcost: [0 as *const i32; 2],
            error_per_bit: 0,
            sad_per_bit: 0,
        },
        sdf: None,
        sdx4df: None,
        sdx3df: None,
    };
    let search_method: SEARCH_METHODS =
        av1_get_default_mv_search_method(x, &raw mut (*cpi).sf.mv_sf, bsize) as SEARCH_METHODS;
    let src_search_sites: *const search_site_config =
        av1_get_search_site_config(cpi, x, search_method);
    let start_mv: FULLPEL_MV = get_fullmv_from_mv(&raw mut dv_ref.as_mv) as FULLPEL_MV;
    av1_make_default_fullpel_ms_params(
        &raw mut fullms_params,
        cpi,
        x,
        bsize,
        &raw mut dv_ref.as_mv,
        start_mv,
        src_search_sites as *const search_site_config,
        search_method,
        0,
    );
    av1_set_ms_to_intra_mode(&raw mut fullms_params, (*x).dv_costs);
    fullms_params.mv_limits.col_min = ((*xd).tile.mi_col_start - mi_col) * MI_SIZE;
    fullms_params.mv_limits.col_max =
        ((*xd).tile.mi_col_end - mi_col) * MI_SIZE - block_size_wide[bsize as usize] as i32;
    fullms_params.mv_limits.row_min = ((*xd).tile.mi_row_start - mi_row) * MI_SIZE;
    fullms_params.mv_limits.row_max =
        ((*xd).tile.mi_row_end - mi_row) * MI_SIZE - block_size_high[bsize as usize] as i32;
    let mut best_mv: int_mv = int_mv { as_int: 0 };
    let mut bestsme: i32 = i32::MAX;
    if (*cpi).sf.mv_sf.hash_max_8x8_intrabc_blocks == 0 || bsize as i32 <= BLOCK_8X8 as i32 {
        bestsme = av1_intrabc_hash_search(
            cpi,
            xd,
            &raw mut fullms_params,
            &raw mut (*x).intrabc_hash_info,
            &raw mut best_mv.as_fullmv,
        );
    }
    if bestsme == i32::MAX {
        let miss_mode: i32 = (*cpi).sf.rt_sf.rt_intrabc_miss_mode;
        if miss_mode == 0 {
            let mut best_mv_stats: FULLPEL_MV_STATS = FULLPEL_MV_STATS {
                err_cost: 0,
                distortion: 0,
                sse: 0,
            };
            bestsme = av1_full_pixel_search(
                start_mv,
                &raw mut fullms_params,
                (*cpi).mv_search_params.mv_step_param,
                0 as *mut i32,
                &raw mut best_mv.as_fullmv,
                &raw mut best_mv_stats,
                0 as *mut FULLPEL_MV,
            );
        } else if miss_mode == 1 || miss_mode == 2 {
            let mut cand_mv: FULLPEL_MV = start_mv;
            if cand_mv.col as i32 >= fullms_params.mv_limits.col_min
                && cand_mv.col as i32 <= fullms_params.mv_limits.col_max
                && cand_mv.row as i32 >= fullms_params.mv_limits.row_min
                && cand_mv.row as i32 <= fullms_params.mv_limits.row_max
            {
                let mut dv: MV = get_mv_from_fullmv(&raw mut cand_mv);
                if av1_is_dv_valid(
                    dv,
                    cm,
                    xd,
                    mi_row,
                    mi_col,
                    bsize,
                    (*(*cm).seq_params).mib_size_log2,
                ) != 0
                {
                    let src: *const buf_2d = fullms_params.ms_buffers.src;
                    let ref_0: *const buf_2d = fullms_params.ms_buffers.ref_0;
                    let sad: u32 = ((*fullms_params.vfp).sdf).expect("non-null function pointer")(
                        (*src).buf,
                        (*src).stride,
                        get_buf_from_fullmv(ref_0, &raw mut cand_mv),
                        (*ref_0).stride,
                    );
                    let rate: u32 = av1_mv_bit_cost(
                        &raw mut dv,
                        &raw mut dv_ref.as_mv,
                        ((*(*x).dv_costs).joint_mv).as_mut_ptr(),
                        ((*(*x).dv_costs).dv_costs).as_mut_ptr() as *const *mut i32,
                        MV_COST_WEIGHT,
                    ) as u32;
                    best_mv.as_fullmv = cand_mv;
                    bestsme = sad.wrapping_add(rate) as i32;
                }
            }
            if miss_mode == 2 {
                let row_offsets: [i32; 12] = [-1, 1, 0, 0, -2, 2, 0, 0, -1, -1, 1, 1];
                let col_offsets: [i32; 12] = [0, 0, -1, 1, 0, 0, -2, 2, -1, 1, -1, 1];
                let mut k: i32 = 0;
                while k < 12 {
                    let mut probe_mv: FULLPEL_MV = fullpel_mv { row: 0, col: 0 };
                    probe_mv.row = (start_mv.row as i32 + row_offsets[k as usize]) as i16;
                    probe_mv.col = (start_mv.col as i32 + col_offsets[k as usize]) as i16;
                    if probe_mv.col as i32 >= fullms_params.mv_limits.col_min
                        && probe_mv.col as i32 <= fullms_params.mv_limits.col_max
                        && probe_mv.row as i32 >= fullms_params.mv_limits.row_min
                        && probe_mv.row as i32 <= fullms_params.mv_limits.row_max
                    {
                        let mut dv_0: MV = get_mv_from_fullmv(&raw mut probe_mv);
                        if av1_is_dv_valid(
                            dv_0,
                            cm,
                            xd,
                            mi_row,
                            mi_col,
                            bsize,
                            (*(*cm).seq_params).mib_size_log2,
                        ) != 0
                        {
                            let src_0: *const buf_2d = fullms_params.ms_buffers.src;
                            let ref_1: *const buf_2d = fullms_params.ms_buffers.ref_0;
                            let sad_0: u32 = ((*fullms_params.vfp).sdf)
                                .expect("non-null function pointer")(
                                (*src_0).buf,
                                (*src_0).stride,
                                get_buf_from_fullmv(ref_1, &raw mut probe_mv),
                                (*ref_1).stride,
                            );
                            let rate_0: u32 = av1_mv_bit_cost(
                                &raw mut dv_0,
                                &raw mut dv_ref.as_mv,
                                ((*(*x).dv_costs).joint_mv).as_mut_ptr(),
                                ((*(*x).dv_costs).dv_costs).as_mut_ptr() as *const *mut i32,
                                MV_COST_WEIGHT,
                            ) as u32;
                            let cost: i32 = sad_0.wrapping_add(rate_0) as i32;
                            if cost < bestsme {
                                bestsme = cost;
                                best_mv.as_fullmv = probe_mv;
                            }
                        }
                    }
                    k += 1;
                }
            }
        } else {
            bestsme = i32::MAX;
        }
    }
    if bestsme != i32::MAX {
        let mut dv_1: MV = get_mv_from_fullmv(&raw mut best_mv.as_fullmv);
        if av1_is_dv_valid(
            dv_1,
            cm,
            xd,
            mi_row,
            mi_col,
            bsize,
            (*(*cm).seq_params).mib_size_log2,
        ) != 0
        {
            let ori_mi_use_intrabc: i8 = (*mi).use_intrabc() as i8;
            let ori_mi_mv0: int_mv = (*mi).mv[0];
            let ori_mi_mode: PREDICTION_MODE = (*mi).mode;
            let ori_ref0: MV_REFERENCE_FRAME = (*mi).ref_frame[0];
            (*mi).set_use_intrabc(1 as u8 as u8);
            (*mi).mv[0].as_mv = dv_1;
            (*mi).mode = DC_PRED as i32 as PREDICTION_MODE;
            (*mi).ref_frame[0] = INTRA_FRAME as i32 as MV_REFERENCE_FRAME;
            av1_enc_build_inter_predictor(
                cm,
                xd,
                mi_row,
                mi_col,
                0 as *const BUFFER_SET,
                bsize,
                0,
                0,
            );
            if num_planes > 1 {
                av1_enc_build_inter_predictor(
                    cm,
                    xd,
                    mi_row,
                    mi_col,
                    0 as *const BUFFER_SET,
                    bsize,
                    1,
                    1,
                );
                av1_enc_build_inter_predictor(
                    cm,
                    xd,
                    mi_row,
                    mi_col,
                    0 as *const BUFFER_SET,
                    bsize,
                    2,
                    2,
                );
            }
            (*this_rdc).rate = av1_mv_bit_cost(
                &raw mut dv_1,
                &raw mut dv_ref.as_mv,
                ((*(*x).dv_costs).joint_mv).as_mut_ptr(),
                ((*(*x).dv_costs).dv_costs).as_mut_ptr() as *const *mut i32,
                MV_COST_WEIGHT,
            );
            (*this_rdc).rate += (*x).mode_costs.intrabc_cost[1];
            (*this_rdc).dist = 0 as i64;
            let mut skippable: i32 = 0;
            av1_block_yrd(
                x,
                this_rdc,
                &raw mut skippable,
                bsize,
                (if ((*mi).tx_size as i32) < TX_16X16 as i32 {
                    (*mi).tx_size as i32
                } else {
                    TX_16X16 as i32
                }) as TX_SIZE,
            );
            if num_planes > 1 {
                let mut rdc_uv: RD_STATS = RD_STATS {
                    rate: 0,
                    zero_rate: 0,
                    dist: 0,
                    rdcost: 0,
                    sse: 0,
                    skip_txfm: 0,
                };
                av1_invalid_rd_stats(&raw mut rdc_uv);
                av1_model_rd_for_sb_uv(cpi, bsize, x, xd, &raw mut rdc_uv, 1, 2);
                (*this_rdc).rate += rdc_uv.rate;
                (*this_rdc).dist += rdc_uv.dist;
            }
            (*this_rdc).rdcost =
                ((*this_rdc).rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                    + (*this_rdc).dist * (1 << RDDIV_BITS) as i64;
            *best_dv = (*mi).mv[0];
            (*mi).set_use_intrabc(ori_mi_use_intrabc as u8 as u8);
            (*mi).mv[0] = ori_mi_mv0;
            (*mi).mode = ori_mi_mode;
            (*mi).ref_frame[0] = ori_ref0;
        }
    }
    let mut i_1: i32 = 0;
    while i_1 < num_planes {
        (*xd).plane[i_1 as usize].pre[0] = ori_pre[i_1 as usize];
        i_1 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_nonrd_pick_intra_mode"
)]
pub unsafe extern "C-unwind" fn av1_nonrd_pick_intra_mode(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    rd_cost: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mut this_rdc: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut best_rdc: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut args: estimate_block_intra_args = estimate_block_intra_args {
        cpi: 0 as *mut AV1_COMP,
        x: 0 as *mut MACROBLOCK,
        mode: 0,
        skippable: 0,
        rdc: 0 as *mut RD_STATS,
        best_sad: 0,
        prune_mode_based_on_sad: false,
        prune_palette_sad: false,
    };
    init_estimate_block_intra_args(&raw mut args, cpi, x);
    let txfm_params: *const TxfmSearchParams = &raw mut (*x).txfm_search_params;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    (*mi).tx_size = (if (max_txsize_lookup[bsize as usize] as i32)
        < tx_mode_to_biggest_tx_size[(*txfm_params).tx_mode_search_type as usize] as i32
    {
        max_txsize_lookup[bsize as usize] as i32
    } else {
        tx_mode_to_biggest_tx_size[(*txfm_params).tx_mode_search_type as usize] as i32
    }) as TX_SIZE;
    if (*cm).quant_params.base_qindex > 150
        && (*x).source_variance == 0 as u32
        && (mi_row == 0 || mi_col == 0)
        && (*mi).tx_size as i32 > TX_16X16 as i32
    {
        (*mi).tx_size = TX_16X16 as i32 as TX_SIZE;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !((*xd).lossless[(*mi).segment_id() as usize] == 0
            || (*mi).tx_size as i32 == TX_4X4 as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(xd->lossless[mi->segment_id], mi->tx_size == TX_4X4)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            1796 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"av1_nonrd_pick_intra_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let tx_bsize: BLOCK_SIZE = txsize_to_bsize[(*mi).tx_size as usize];
    if (*cpi).sf.rt_sf.prune_intra_mode_using_best_sad_so_far as i32 != 0
        && bsize as i32 == tx_bsize as i32
    {
        args.prune_mode_based_on_sad = 1 != 0;
    }
    let mut bmode_costs: *mut i32 = 0 as *mut i32;
    let mut best_mode: PREDICTION_MODE = DC_PRED as i32 as PREDICTION_MODE;
    let above_mi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let A: PREDICTION_MODE = av1_above_block_mode(above_mi) as PREDICTION_MODE;
    let L: PREDICTION_MODE = av1_left_block_mode(left_mi) as PREDICTION_MODE;
    let above_ctx: i32 = intra_mode_context[A as usize];
    let left_ctx: i32 = intra_mode_context[L as usize];
    let source_variance: u32 = (*x).source_variance;
    bmode_costs =
        ((*x).mode_costs.y_mode_costs[above_ctx as usize][left_ctx as usize]).as_mut_ptr();
    let flat_blocks_screen: bool = (*cpi).oxcf.tune_cfg.content as u32
        == AOM_CONTENT_SCREEN as i32 as u32
        && (*cpi).oxcf.mode as i32 == REALTIME as i32
        && (*x).source_variance == 0 as u32
        && bsize as i32 >= BLOCK_32X32 as i32;
    av1_invalid_rd_stats(&raw mut best_rdc);
    av1_invalid_rd_stats(&raw mut this_rdc);
    init_mbmi_nonrd(
        mi,
        DC_PRED as i32 as PREDICTION_MODE,
        INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
        NONE_FRAME as i32 as MV_REFERENCE_FRAME,
        cm,
    );
    (*mi).mv[1].as_int = INVALID_MV as u32;
    (*mi).mv[0].as_int = (*mi).mv[1].as_int;
    let mut allow_skip_nondc: bool = 1 != 0;
    let mut palette_selected: bool = 0 != 0;
    let mut current_block_33: u64;
    let mut mode_index: i32 = 0;
    while mode_index < RTC_INTRA_MODES {
        let this_mode: PREDICTION_MODE = intra_mode_list[mode_index as usize];
        if !((*x).source_variance == 0 as u32
            && mi_col == 0
            && mi_row == 0
            && bsize as i32 >= BLOCK_32X32 as i32
            && this_mode as i32 > 0)
        {
            if !((*cpi).sf.rt_sf.prune_h_pred_using_best_mode_so_far as i32 != 0
                && this_mode as i32 == H_PRED as i32
                && best_mode as i32 == V_PRED as i32
                && allow_skip_nondc as i32 != 0)
            {
                if should_prune_intra_modes_using_neighbors(
                    xd,
                    (*cpi).sf.rt_sf.enable_intra_mode_pruning_using_neighbors,
                    this_mode,
                    A,
                    L,
                ) {
                    if (this_mode as i32 == V_PRED as i32 || this_mode as i32 == H_PRED as i32)
                        && source_variance <= 50 as u32
                        && allow_skip_nondc as i32 != 0
                    {
                        current_block_33 = 3;
                    } else if best_mode as i32 == DC_PRED as i32
                        && this_mode as i32 == SMOOTH_PRED as i32
                        && allow_skip_nondc as i32 != 0
                    {
                        current_block_33 = 3;
                    } else {
                        current_block_33 = 4;
                    }
                } else {
                    current_block_33 = 4;
                }
                match current_block_33 {
                    3 => {}
                    _ => {
                        this_rdc.rate = 0;
                        this_rdc.dist = this_rdc.rate as i64;
                        args.mode = this_mode;
                        args.skippable = 1;
                        args.rdc = &raw mut this_rdc;
                        (*mi).mode = this_mode;
                        av1_foreach_transformed_block_in_plane(
                            xd,
                            bsize,
                            AOM_PLANE_Y,
                            Some(av1_estimate_block_intra),
                            &raw mut args as *mut estimate_block_intra_args
                                as *mut core::ffi::c_void,
                        );
                        if !(this_rdc.rate == i32::MAX) {
                            let skip_ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
                            if args.skippable != 0 {
                                this_rdc.rate =
                                    (*x).mode_costs.skip_txfm_cost[skip_ctx as usize][1];
                            } else {
                                this_rdc.rate +=
                                    (*x).mode_costs.skip_txfm_cost[skip_ctx as usize][0];
                            }
                            this_rdc.rate += *bmode_costs.offset(this_mode as isize);
                            this_rdc.rdcost = (this_rdc.rate as i64 * (*x).rdmult as i64
                                + (1 << 9 >> 1) as i64
                                >> 9)
                                + this_rdc.dist * (1 << RDDIV_BITS) as i64;
                            if this_rdc.rdcost < best_rdc.rdcost {
                                best_rdc = this_rdc;
                                best_mode = this_mode;
                            }
                            if this_mode as i32 == DC_PRED as i32 {
                                if flat_blocks_screen as i32 != 0
                                    && args.skippable != 0
                                    && this_rdc.dist > 0 as i64
                                {
                                    allow_skip_nondc = 0 != 0;
                                }
                            }
                        }
                    }
                }
            }
        }
        mode_index += 1;
    }
    let thresh_sad: u32 = (if (*cpi).sf.rt_sf.prune_palette_search_nonrd > 1 {
        100
    } else {
        20
    }) as u32;
    let best_sad_norm: u32 = args.best_sad
        >> b_width_log2_lookup[bsize as usize] as i32 + b_height_log2_lookup[bsize as usize] as i32;
    let mut try_palette: bool = (*cpi).oxcf.tool_cfg.enable_palette as i32 != 0
        && av1_allow_palette(
            (*cpi).common.features.allow_screen_content_tools as i32,
            (*mi).bsize,
        ) != 0;
    if (*cpi).sf.rt_sf.prune_palette_search_nonrd > 0 {
        let prune: bool = (!args.prune_mode_based_on_sad || best_sad_norm > thresh_sad)
            && bsize as i32 <= BLOCK_16X16 as i32
            && (*x).source_variance > 200 as u32;
        try_palette = (try_palette as i32 & prune as i32) != 0;
    }
    if try_palette {
        let intra_ref_frame_cost: u32 = 0 as u32;
        (*x).color_palette_thresh = if best_sad_norm < 500 as u32 { 32 } else { 64 };
        av1_search_palette_mode_luma(
            cpi,
            x,
            bsize,
            intra_ref_frame_cost,
            ctx,
            &raw mut this_rdc,
            best_rdc.rdcost,
        );
        if this_rdc.rdcost < best_rdc.rdcost {
            palette_selected = 1 != 0;
            best_mode = DC_PRED as i32 as PREDICTION_MODE;
            (*mi).mv[0].as_int = INVALID_MV as u32;
            (*mi).mv[1].as_int = INVALID_MV as u32;
            best_rdc.rate = this_rdc.rate;
            best_rdc.dist = this_rdc.dist;
            best_rdc.rdcost = this_rdc.rdcost;
            if *((*xd).tx_type_map).offset(0) as i32 != DCT_DCT as i32 {
                memcpy(
                    (*ctx).tx_type_map as *mut core::ffi::c_void,
                    (*xd).tx_type_map as *const core::ffi::c_void,
                    ((*ctx).num_4x4_blk as usize)
                        .wrapping_mul(::core::mem::size_of::<u8>() as usize),
                );
            }
        } else {
            memset(
                &raw mut (*mi).palette_mode_info as *mut PALETTE_MODE_INFO
                    as *mut core::ffi::c_void,
                0,
                ::core::mem::size_of::<PALETTE_MODE_INFO>() as usize,
            );
        }
    }
    let try_intrabc: bool = (*cpi).sf.rt_sf.rt_use_intrabc != 0
        && av1_allow_intrabc(cm) != 0
        && bsize as i32 <= BLOCK_16X16 as i32
        && ((*cpi).sf.rt_sf.rt_prune_intrabc_nonrd == 0 || palette_selected as i32 != 0);
    if try_intrabc {
        let mut best_dv: int_mv = int_mv { as_int: 0 };
        av1_search_intrabc_nonrd(cpi, x, bsize, &raw mut this_rdc, &raw mut best_dv);
        if this_rdc.rdcost < best_rdc.rdcost {
            best_rdc = this_rdc;
            best_mode = DC_PRED as i32 as PREDICTION_MODE;
            (*mi).set_use_intrabc(1 as u8 as u8);
            (*mi).mv[0] = best_dv;
            (*mi).uv_mode = UV_DC_PRED as i32 as UV_PREDICTION_MODE;
            (*mi).motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
            (*mi).interp_filters = av1_broadcast_interp_filter(BILINEAR);
            memset(
                &raw mut (*mi).palette_mode_info as *mut PALETTE_MODE_INFO
                    as *mut core::ffi::c_void,
                0,
                ::core::mem::size_of::<PALETTE_MODE_INFO>() as usize,
            );
            memset(
                ((*mi).inter_tx_size).as_mut_ptr() as *mut core::ffi::c_void,
                (*mi).tx_size as i32,
                ::core::mem::size_of::<[TX_SIZE; 16]>() as usize,
            );
        } else {
            (*mi).set_use_intrabc(0 as u8 as u8);
        }
    }
    (*mi).mode = best_mode;
    (*mi).uv_mode = UV_DC_PRED as i32 as UV_PREDICTION_MODE;
    *rd_cost = best_rdc;
    if is_lossless_requested(&raw mut (*cpi).oxcf.rc_cfg) != 0 {
        (*x).txfm_search_info.skip_txfm = 0 as u8;
    }
    store_coding_context_nonrd(x, ctx);
}
#[inline]
unsafe extern "C-unwind" fn is_same_gf_and_last_scale(cm: *mut AV1_COMMON) -> i32 {
    let sf_last: *mut scale_factors =
        get_ref_scale_factors(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME) as *mut scale_factors;
    let sf_golden: *mut scale_factors =
        get_ref_scale_factors(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME) as *mut scale_factors;
    return ((*sf_last).x_scale_fp == (*sf_golden).x_scale_fp
        && (*sf_last).y_scale_fp == (*sf_golden).y_scale_fp) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame_use_mask(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    mi: *mut MB_MODE_INFO,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    gf_temporal_ref: i32,
    use_ref_frame: *mut i32,
    force_skip_low_temp_var: *mut i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let seg: *const segmentation = &raw mut (*cm).seg;
    let is_small_sb: i32 = ((*(*cm).seq_params).sb_size as i32 == BLOCK_64X64 as i32) as i32;
    let mut use_alt_ref_frame: i32 = ((*(*cpi).ppi).rtc_ref.set_ref_frame_config != 0
        || (*cpi).sf.rt_sf.use_nonrd_altref_frame != 0) as i32;
    let mut use_golden_ref_frame: i32 = 1;
    let mut use_last_ref_frame: i32 = 1;
    if (*(*cpi).ppi).rtc_ref.set_ref_frame_config != 0 {
        use_last_ref_frame = if (*cpi).ref_frame_flags & AOM_LAST_FLAG as i32 != 0 {
            use_last_ref_frame
        } else {
            0
        };
    }
    if (*(*cpi).ppi).rtc_ref.set_ref_frame_config == 0
        && use_last_ref_frame != 0
        && (*cpi).rc.frames_since_golden == 0
        && gf_temporal_ref != 0
    {
        use_golden_ref_frame = 0;
    }
    if use_last_ref_frame != 0
        && (*cpi).sf.rt_sf.short_circuit_low_temp_var != 0
        && (*x).nonrd_prune_ref_frame_search != 0
    {
        if is_small_sb != 0 {
            *force_skip_low_temp_var = av1_get_force_skip_low_temp_var_small_sb(
                &raw mut *((*x).part_search_info.variance_low).as_mut_ptr().offset(0),
                mi_row,
                mi_col,
                bsize,
            );
        } else {
            *force_skip_low_temp_var = av1_get_force_skip_low_temp_var(
                &raw mut *((*x).part_search_info.variance_low).as_mut_ptr().offset(0),
                mi_row,
                mi_col,
                bsize,
            );
        }
        if *force_skip_low_temp_var != 0 {
            use_golden_ref_frame = 0;
            use_alt_ref_frame = 0;
        }
    }
    if use_last_ref_frame != 0
        && ((*x).nonrd_prune_ref_frame_search > 2
            || (*x).force_zeromv_skip_for_blk != 0
            || (*x).nonrd_prune_ref_frame_search > 1 && bsize as i32 > BLOCK_64X64 as i32)
    {
        use_golden_ref_frame = 0;
        use_alt_ref_frame = 0;
    }
    if segfeature_active(
        seg,
        (*mi).segment_id(),
        SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
    ) != 0
        && get_segdata(
            seg,
            (*mi).segment_id() as i32,
            SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
        ) == GOLDEN_FRAME as i32
    {
        *use_ref_frame.offset(GOLDEN_FRAME as i32 as isize) = 1;
        *use_ref_frame.offset(ALTREF_FRAME as i32 as isize) = 0;
        return;
    } else if segfeature_active(
        seg,
        (*mi).segment_id(),
        SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
    ) != 0
        && get_segdata(
            seg,
            (*mi).segment_id() as i32,
            SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
        ) == ALTREF_FRAME as i32
    {
        *use_ref_frame.offset(GOLDEN_FRAME as i32 as isize) = 0;
        *use_ref_frame.offset(ALTREF_FRAME as i32 as isize) = 1;
        return;
    }
    if use_last_ref_frame != 0
        && ((*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32
            && (*x).nonrd_prune_ref_frame_search != 0
            || (*x).source_variance < 200 as u32
                && (*x).content_state_sb.source_sad_nonrd as u32 >= kLowSad as i32 as u32)
    {
        if (*x).color_sensitivity_sb_g[(1 - 1) as usize] as i32 == 1
            || (*x).color_sensitivity_sb_g[(2 - 1) as usize] as i32 == 1
        {
            use_golden_ref_frame = 0;
        }
        if (*x).color_sensitivity_sb_alt[(1 - 1) as usize] as i32 == 1
            || (*x).color_sensitivity_sb_alt[(2 - 1) as usize] as i32 == 1
        {
            use_alt_ref_frame = 0;
        }
    }
    if (*cpi).oxcf.tune_cfg.content as u32 != AOM_CONTENT_SCREEN as i32 as u32
        && (*cpi).ref_frame_flags & AOM_LAST_FLAG as i32 != 0
        && use_golden_ref_frame == 0
        && use_alt_ref_frame == 0
        && (*x).pred_mv_sad[LAST_FRAME as i32 as usize] != i32::MAX
        && (*x).nonrd_prune_ref_frame_search > 2
        && (*x).color_sensitivity_sb_g[(1 - 1) as usize] as i32 == 0
        && (*x).color_sensitivity_sb_g[(2 - 1) as usize] as i32 == 0
    {
        let thr: i32 = if (*cm).width * (*cm).height > RESOLUTION_288P {
            100
        } else {
            150
        };
        let pred: i32 = (*x).pred_mv_sad[LAST_FRAME as i32 as usize]
            >> b_width_log2_lookup[bsize as usize] as i32
                + b_height_log2_lookup[bsize as usize] as i32;
        if pred > thr {
            use_golden_ref_frame = 1;
        }
    }
    use_alt_ref_frame = if (*cpi).ref_frame_flags & AOM_ALT_FLAG as i32 != 0 {
        use_alt_ref_frame
    } else {
        0
    };
    use_golden_ref_frame = if (*cpi).ref_frame_flags & AOM_GOLD_FLAG as i32 != 0 {
        use_golden_ref_frame
    } else {
        0
    };
    if (*cpi).svc.spatial_layer_id > 0
        && (*cpi).ref_frame_flags & AOM_GOLD_FLAG as i32 != 0
        && ((*x).content_state_sb.source_sad_nonrd as u32) < kHighSad as i32 as u32
    {
        let buffslot_golden: i32 =
            (*(*cpi).ppi).rtc_ref.ref_idx[(GOLDEN_FRAME as i32 - LAST_FRAME as i32) as usize];
        if (*(*cpi).ppi).rtc_ref.buffer_time_index[buffslot_golden as usize]
            == (*cpi).svc.current_superframe
        {
            use_golden_ref_frame = 1;
        }
    }
    *use_ref_frame.offset(ALTREF_FRAME as i32 as isize) = use_alt_ref_frame;
    *use_ref_frame.offset(GOLDEN_FRAME as i32 as isize) = use_golden_ref_frame;
    *use_ref_frame.offset(LAST_FRAME as i32 as isize) = use_last_ref_frame;
    if cfg!(debug_assertions) as i32 != 0
        && !(use_last_ref_frame != 0 || use_golden_ref_frame != 0 || use_alt_ref_frame != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"use_last_ref_frame || use_golden_ref_frame || use_alt_ref_frame\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            2113 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"get_ref_frame_use_mask\0",
            ))
            .as_ptr(),
        );
    } else {
    };
}
#[inline]
unsafe extern "C-unwind" fn is_filter_search_enabled_blk(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    segment_id: i32,
    cb_pred_filter_search: i32,
    filt_select: *mut InterpFilter,
) -> i32 {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    if (*cpi).sf.rt_sf.use_nonrd_filter_search == 0 {
        return 0;
    }
    if cb_pred_filter_search == 0 {
        return 1;
    }
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mut enable_interp_search: i32 = 0;
    if !(!((*xd).left_mbmi).is_null() && !((*xd).above_mbmi).is_null()) {
        enable_interp_search = 2;
    } else if !(is_inter_block((*xd).left_mbmi) != 0 && is_inter_block((*xd).above_mbmi) != 0) {
        enable_interp_search = 2;
    } else if (*(*xd).left_mbmi).interp_filters.as_int != (*(*xd).above_mbmi).interp_filters.as_int
    {
        enable_interp_search = 2;
    } else if cb_pred_filter_search == 1
        && (*(*xd).left_mbmi).interp_filters.as_filters.x_filter as i32 != EIGHTTAP_REGULAR as i32
    {
        enable_interp_search = 2;
    } else {
        if (*(*xd).left_mbmi).interp_filters.as_filters.x_filter as i32 == EIGHTTAP_SMOOTH as i32 {
            *filt_select = EIGHTTAP_SMOOTH;
        }
        let bsl: i32 = mi_size_wide_log2[bsize as usize] as i32;
        enable_interp_search = ((mi_row + mi_col >> bsl)
            + get_chessboard_index((*cm).current_frame.frame_number as i32)
            & 0x1
            != 0) as i32;
        if cyclic_refresh_segment_id_boosted(segment_id) != 0 {
            enable_interp_search = 1;
        }
    }
    return enable_interp_search;
}
#[inline]
unsafe extern "C-unwind" fn skip_mode_by_threshold(
    mode: PREDICTION_MODE,
    ref_frame: MV_REFERENCE_FRAME,
    mv: int_mv,
    frames_since_golden: i32,
    rd_threshes: *const i32,
    rd_thresh_freq_fact: *const i32,
    best_cost: i64,
    best_skip: i32,
    extra_shift: i32,
) -> i32 {
    let mut skip_this_mode: i32 = 0;
    let mode_index: THR_MODES =
        mode_idx[ref_frame as usize][(mode as i32 - NEARESTMV as i32) as usize];
    let mut mode_rd_thresh: i64 = if best_skip != 0 {
        (*rd_threshes.offset(mode_index as isize) as i64) << extra_shift + 1
    } else {
        (*rd_threshes.offset(mode_index as isize) as i64) << extra_shift
    };
    if ref_frame as i32 != LAST_FRAME as i32 {
        mode_rd_thresh = mode_rd_thresh << 1;
        if ref_frame as i32 == GOLDEN_FRAME as i32 && frames_since_golden > 4 {
            mode_rd_thresh = mode_rd_thresh << extra_shift + 1;
        }
    }
    if rd_less_than_thresh(
        best_cost,
        mode_rd_thresh,
        *rd_thresh_freq_fact.offset(mode_index as isize),
    ) != 0
    {
        if mv.as_int != 0 as u32 {
            skip_this_mode = 1;
        }
    }
    return skip_this_mode;
}
#[inline]
unsafe extern "C-unwind" fn skip_mode_by_low_temp(
    mode: PREDICTION_MODE,
    ref_frame: MV_REFERENCE_FRAME,
    bsize: BLOCK_SIZE,
    content_state_sb: CONTENT_STATE_SB,
    mv: int_mv,
    force_skip_low_temp_var: i32,
) -> i32 {
    if force_skip_low_temp_var != 0
        && ref_frame as i32 != LAST_FRAME as i32
        && mv.as_int != 0 as u32
    {
        return 1;
    }
    if content_state_sb.source_sad_nonrd as u32 != kHighSad as i32 as u32
        && bsize as i32 >= BLOCK_64X64 as i32
        && force_skip_low_temp_var != 0
        && mode as i32 == NEWMV as i32
    {
        return 1;
    }
    return 0;
}
#[inline]
extern "C-unwind" fn skip_mode_by_bsize_and_ref_frame(
    mode: PREDICTION_MODE,
    ref_frame: MV_REFERENCE_FRAME,
    bsize: BLOCK_SIZE,
    extra_prune: i32,
    sse_zeromv_norm: u32,
    more_prune: i32,
    skip_nearmv: i32,
) -> i32 {
    let thresh_skip_golden: u32 = 500 as u32;
    if ref_frame as i32 != LAST_FRAME as i32
        && sse_zeromv_norm < thresh_skip_golden
        && mode as i32 == NEWMV as i32
    {
        return 1;
    }
    if bsize as i32 == BLOCK_128X128 as i32 && mode as i32 == NEWMV as i32
        || skip_nearmv != 0 && mode as i32 == NEARMV as i32
    {
        return 1;
    }
    if extra_prune != 0 {
        if extra_prune > 1
            && ref_frame as i32 != LAST_FRAME as i32
            && (bsize as i32 > BLOCK_16X16 as i32 && mode as i32 == NEWMV as i32)
        {
            return 1;
        }
        if ref_frame as i32 != LAST_FRAME as i32 && mode as i32 == NEARMV as i32 {
            return 1;
        }
        if more_prune != 0 && bsize as i32 >= BLOCK_32X32 as i32 && mode as i32 == NEARMV as i32 {
            return 1;
        }
    }
    return 0;
}
unsafe extern "C-unwind" fn set_block_source_sad(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    yv12_mb: *mut buf_2d,
) {
    let p: *mut macroblock_plane =
        &raw mut *((*x).plane).as_mut_ptr().offset(0) as *mut macroblock_plane;
    let y_sad: i32 = ((*(*cpi).ppi).fn_ptr[bsize as usize].sdf).expect("non-null function pointer")(
        (*p).src.buf,
        (*p).src.stride,
        (*yv12_mb).buf,
        (*yv12_mb).stride,
    ) as i32;
    if y_sad == 0 {
        (*x).block_is_zero_sad = 1;
    }
}
unsafe extern "C-unwind" fn set_color_sensitivity(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    y_sad: i32,
    source_variance: u32,
    yv12_mb: *mut buf_2d,
) {
    let subsampling_x: i32 = (*(*cpi).common.seq_params).subsampling_x;
    let subsampling_y: i32 = (*(*cpi).common.seq_params).subsampling_y;
    let source_sad_nonrd: i32 = (*x).content_state_sb.source_sad_nonrd as i32;
    let high_res: i32 = ((*cpi).common.width * (*cpi).common.height >= 640 * 360) as i32;
    if bsize as i32 == (*(*cpi).common.seq_params).sb_size as i32
        && (*x).force_color_check_block_level == 0
    {
        if (*x).color_sensitivity[(1 - 1) as usize] as i32 == 2 {
            (*x).color_sensitivity[(1 - 1) as usize] = (if source_sad_nonrd >= kMedSad as i32 {
                1
            } else {
                0
            }) as u8;
        }
        if (*x).color_sensitivity[(2 - 1) as usize] as i32 == 2 {
            (*x).color_sensitivity[(2 - 1) as usize] = (if source_sad_nonrd >= kMedSad as i32 {
                1
            } else {
                0
            }) as u8;
        }
        return;
    }
    let mut shift: i32 = 3;
    let mut source_var_thr: u32 = 50 as u32;
    let mut norm_uv_sad_thresh: i32 = 100;
    let mut norm_uv_sad_thresh2: i32 = 40;
    if source_sad_nonrd >= kMedSad as i32 && (*x).source_variance > 0 as u32 && high_res != 0 {
        shift = 4;
    }
    if (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32 {
        if (*cpi).rc.high_source_sad != 0 {
            shift = 6;
        }
        if source_sad_nonrd > kMedSad as i32 {
            source_var_thr = 1200 as u32;
            norm_uv_sad_thresh = 10;
        }
        if (*cpi).rc.percent_blocks_with_motion > 90
            && (*cpi).rc.frame_source_sad > 10000 as u64
            && source_sad_nonrd > kLowSad as i32
        {
            shift = 10;
            norm_uv_sad_thresh = 0;
            norm_uv_sad_thresh2 = 0;
        }
    }
    let mut noise_level: NOISE_LEVEL = kLow;
    let norm_sad: i32 = y_sad
        >> b_width_log2_lookup[bsize as usize] as i32 + b_height_log2_lookup[bsize as usize] as i32;
    let thresh_spatial: u32 = (if (*cpi).common.width > 1920 {
        5000
    } else {
        1000
    }) as u32;
    if (*cpi).noise_estimate.enabled != 0 {
        noise_level = av1_noise_estimate_extract_level(&raw mut (*cpi).noise_estimate);
    }
    if noise_level as u32 == kLow as i32 as u32
        && source_variance > thresh_spatial
        && (*cpi).oxcf.tune_cfg.content as u32 != AOM_CONTENT_SCREEN as i32 as u32
        && norm_sad < 50
    {
        (*x).color_sensitivity[(1 - 1) as usize] = 0 as u8;
        (*x).color_sensitivity[(2 - 1) as usize] = 0 as u8;
        return;
    }
    let num_planes: i32 = av1_num_planes(&raw mut (*cpi).common) as i32;
    let mut plane: i32 = AOM_PLANE_U;
    while plane < num_planes {
        if (*x).color_sensitivity[(plane - 1) as usize] as i32 == 2
            || (*x).force_color_check_block_level != 0
            || (*x).color_sensitivity[(plane - 1) as usize] as i32 == 0
                && source_sad_nonrd >= kMedSad as i32
                && high_res != 0
        {
            let p: *mut macroblock_plane =
                &raw mut *((*x).plane).as_mut_ptr().offset(plane as isize) as *mut macroblock_plane;
            let bs: BLOCK_SIZE =
                get_plane_block_size(bsize, subsampling_x, subsampling_y) as BLOCK_SIZE;
            let uv_sad: i32 = ((*(*cpi).ppi).fn_ptr[bs as usize].sdf)
                .expect("non-null function pointer")(
                (*p).src.buf,
                (*p).src.stride,
                (*yv12_mb.offset(plane as isize)).buf,
                (*yv12_mb.offset(plane as isize)).stride,
            ) as i32;
            let norm_uv_sad: i32 = uv_sad
                >> b_width_log2_lookup[bs as usize] as i32
                    + b_height_log2_lookup[bs as usize] as i32;
            (*x).color_sensitivity[(plane - 1) as usize] =
                (uv_sad > y_sad >> shift && norm_uv_sad > norm_uv_sad_thresh2) as i32 as u8;
            if source_variance < source_var_thr && norm_uv_sad > norm_uv_sad_thresh {
                (*x).color_sensitivity[(plane - 1) as usize] = 1 as u8;
            }
        }
        plane += 1;
    }
}
unsafe extern "C-unwind" fn setup_compound_prediction(
    cm: *const AV1_COMMON,
    x: *mut MACROBLOCK,
    yv12_mb: *mut [buf_2d; 3],
    use_ref_frame_mask: *const i32,
    rf: *const MV_REFERENCE_FRAME,
    ref_mv_idx: *mut i32,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mbmi_ext: *mut MB_MODE_INFO_EXT = &raw mut (*x).mbmi_ext;
    let mut ref_frame_comp: MV_REFERENCE_FRAME = 0;
    if *use_ref_frame_mask.offset(*rf.offset(1) as isize) == 0 {
        let yv12: *const YV12_BUFFER_CONFIG = get_ref_frame_yv12_buf(cm, *rf.offset(1));
        let num_planes: i32 = av1_num_planes(cm) as i32;
        if !yv12.is_null() {
            let sf: *const scale_factors =
                get_ref_scale_factors_const(cm, *rf.offset(1)) as *const scale_factors;
            av1_setup_pred_block(
                xd,
                (*yv12_mb.offset(*rf.offset(1) as isize)).as_mut_ptr(),
                yv12,
                sf,
                sf,
                num_planes,
            );
        }
    }
    ref_frame_comp = av1_ref_frame_type(rf) as MV_REFERENCE_FRAME;
    (*mbmi_ext).mode_context[ref_frame_comp as usize] = 0 as i16;
    (*mbmi_ext).ref_mv_count[ref_frame_comp as usize] = (u8::MAX as i32) as u8;
    av1_find_mv_refs(
        cm,
        xd,
        mbmi,
        ref_frame_comp,
        ((*mbmi_ext).ref_mv_count).as_mut_ptr(),
        ((*xd).ref_mv_stack).as_mut_ptr(),
        ((*xd).weight).as_mut_ptr(),
        0 as *mut [int_mv; 2],
        ((*mbmi_ext).global_mvs).as_mut_ptr(),
        ((*mbmi_ext).mode_context).as_mut_ptr(),
    );
    av1_copy_usable_ref_mv_stack_and_weight(xd, mbmi_ext, ref_frame_comp);
    *ref_mv_idx = (*mbmi).ref_mv_idx() as i32 + 1;
}
unsafe extern "C-unwind" fn set_compound_mode(
    x: *mut MACROBLOCK,
    ref_frame: MV_REFERENCE_FRAME,
    ref_frame2: MV_REFERENCE_FRAME,
    ref_mv_idx: i32,
    frame_mv: *mut [int_mv; 8],
    this_mode: PREDICTION_MODE,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    (*mi).ref_frame[0] = ref_frame;
    (*mi).ref_frame[1] = ref_frame2;
    (*mi).set_compound_idx(1 as u8 as u8);
    (*mi).set_comp_group_idx(0 as u8 as u8);
    (*mi).interinter_comp.type_0 = COMPOUND_AVERAGE as i32 as COMPOUND_TYPE;
    let ref_frame_comp: MV_REFERENCE_FRAME =
        av1_ref_frame_type(((*mi).ref_frame).as_mut_ptr()) as MV_REFERENCE_FRAME;
    if this_mode as i32 == GLOBAL_GLOBALMV as i32 {
        (*frame_mv.offset(this_mode as isize))[ref_frame as usize].as_int = 0 as u32;
        (*frame_mv.offset(this_mode as isize))[ref_frame2 as usize].as_int = 0 as u32;
    } else if this_mode as i32 == NEAREST_NEARESTMV as i32 {
        (*frame_mv.offset(this_mode as isize))[ref_frame as usize].as_int = (*xd).ref_mv_stack
            [ref_frame_comp as usize][0]
            .this_mv
            .as_int;
        (*frame_mv.offset(this_mode as isize))[ref_frame2 as usize].as_int = (*xd).ref_mv_stack
            [ref_frame_comp as usize][0]
            .comp_mv
            .as_int;
    } else if this_mode as i32 == NEAR_NEARMV as i32 {
        (*frame_mv.offset(this_mode as isize))[ref_frame as usize].as_int = (*xd).ref_mv_stack
            [ref_frame_comp as usize][ref_mv_idx as usize]
            .this_mv
            .as_int;
        (*frame_mv.offset(this_mode as isize))[ref_frame2 as usize].as_int = (*xd).ref_mv_stack
            [ref_frame_comp as usize][ref_mv_idx as usize]
            .comp_mv
            .as_int;
    }
}
unsafe extern "C-unwind" fn skip_comp_based_on_var(
    single_vars: *const [u32; 8],
    bsize: BLOCK_SIZE,
) -> bool {
    let mut best_var: u32 = u32::MAX;
    let mut cur_mode_idx: i32 = 0;
    while cur_mode_idx < RTC_INTER_MODES {
        let mut ref_idx: i32 = 0;
        while ref_idx < REF_FRAMES as i32 {
            best_var = if best_var < (*single_vars.offset(cur_mode_idx as isize))[ref_idx as usize]
            {
                best_var
            } else {
                (*single_vars.offset(cur_mode_idx as isize))[ref_idx as usize]
            };
            ref_idx += 1;
        }
        cur_mode_idx += 1;
    }
    let thresh_64: u32 = (0.57356805f32 * 8659 as f32) as u32;
    let thresh_32: u32 = (0.23964763f32 * 4281 as f32) as u32;
    match bsize as i32 {
        15 => return best_var < (4 as u32).wrapping_mul(thresh_64),
        12 => return best_var < thresh_64,
        9 => return best_var < thresh_32,
        6 => return best_var < thresh_32.wrapping_div(4 as u32),
        _ => return 0 != 0,
    };
}
#[inline(always)]
unsafe extern "C-unwind" fn fill_single_inter_mode_costs(
    single_inter_mode_costs: *mut [i32; 8],
    num_inter_modes: i32,
    reference_mode_set: *const REF_MODE,
    mode_costs: *const ModeCosts,
    mode_context: *const i16,
) {
    let mut ref_frame_used: [bool; 8] = [0 != 0, false, false, false, false, false, false, false];
    let mut idx: i32 = 0;
    while idx < num_inter_modes {
        ref_frame_used[(*reference_mode_set.offset(idx as isize)).ref_frame as usize] = 1 != 0;
        idx += 1;
    }
    let mut this_ref_frame: i32 = LAST_FRAME as i32;
    while this_ref_frame < REF_FRAMES as i32 {
        if ref_frame_used[this_ref_frame as usize] {
            let rf: [MV_REFERENCE_FRAME; 2] = [
                this_ref_frame as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ];
            let mode_ctx: i16 = av1_mode_context_analyzer(mode_context, rf.as_ptr()) as i16;
            let mut this_mode: PREDICTION_MODE = NEARESTMV as i32 as PREDICTION_MODE;
            while this_mode as i32 <= NEWMV as i32 {
                (*single_inter_mode_costs.offset((this_mode as i32 - NEARESTMV as i32) as isize))
                    [this_ref_frame as usize] = cost_mv_ref(mode_costs, this_mode, mode_ctx);
                this_mode = this_mode.wrapping_add(1);
            }
        }
        this_ref_frame += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn is_globalmv_better(
    this_mode: PREDICTION_MODE,
    ref_frame: MV_REFERENCE_FRAME,
    rate_mv: i32,
    mode_costs: *const ModeCosts,
    single_inter_mode_costs: *const [i32; 8],
    mbmi_ext: *const MB_MODE_INFO_EXT,
) -> bool {
    let globalmv_mode_cost: i32 = (*single_inter_mode_costs
        .offset((GLOBALMV as i32 - NEARESTMV as i32) as isize))[ref_frame as usize];
    let mut this_mode_cost: i32 = rate_mv
        + (*single_inter_mode_costs.offset((this_mode as i32 - NEARESTMV as i32) as isize))
            [ref_frame as usize];
    if this_mode as i32 == NEWMV as i32 || this_mode as i32 == NEARMV as i32 {
        let rf: [MV_REFERENCE_FRAME; 2] = [ref_frame, NONE_FRAME as i32 as MV_REFERENCE_FRAME];
        this_mode_cost += get_drl_cost(
            NEWMV as i32 as PREDICTION_MODE,
            0,
            mbmi_ext,
            ((*mode_costs).drl_mode_cost0).as_ptr() as *const [i32; 2],
            av1_ref_frame_type(rf.as_ptr()),
        );
    }
    return this_mode_cost > globalmv_mode_cost;
}
#[inline]
unsafe extern "C-unwind" fn setup_compound_params_from_comp_idx(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    yv12_mb: *mut [buf_2d; 3],
    this_mode: *mut PREDICTION_MODE,
    ref_frame: *mut MV_REFERENCE_FRAME,
    ref_frame2: *mut MV_REFERENCE_FRAME,
    frame_mv: *mut [int_mv; 8],
    use_ref_frame_mask: *const i32,
    comp_index: i32,
    comp_use_zero_zeromv_only: bool,
    last_comp_ref_frame: *mut MV_REFERENCE_FRAME,
    bsize: BLOCK_SIZE,
) -> i32 {
    let rf: *const MV_REFERENCE_FRAME = if is_one_pass_rt_lag_params(cpi) != 0 {
        (comp_ref_mode_set_full[comp_index as usize].ref_frame).as_ptr()
    } else {
        (comp_ref_mode_set[comp_index as usize].ref_frame).as_ptr()
    };
    let mut skip_gf: i32 = 0;
    let mut skip_alt: i32 = 0;
    if (*x).source_variance < 50 as u32 && bsize as i32 > BLOCK_16X16 as i32 {
        if (*x).color_sensitivity_sb_g[(1 - 1) as usize] as i32 == 1
            || (*x).color_sensitivity_sb_g[(2 - 1) as usize] as i32 == 1
        {
            skip_gf = 1;
        }
        if (*x).color_sensitivity_sb_alt[(1 - 1) as usize] as i32 == 1
            || (*x).color_sensitivity_sb_alt[(2 - 1) as usize] as i32 == 1
        {
            skip_alt = 1;
        }
    }
    if comp_use_zero_zeromv_only as i32 != 0 && *this_mode as i32 != GLOBAL_GLOBALMV as i32 {
        return 0;
    }
    if *ref_frame2 as i32 == GOLDEN_FRAME as i32
        && ((*cpi).sf.rt_sf.ref_frame_comp_nonrd[0] == 0
            || skip_gf != 0
            || (*cpi).ref_frame_flags & AOM_GOLD_FLAG as i32 == 0)
    {
        return 0;
    } else if *ref_frame2 as i32 == LAST2_FRAME as i32
        && ((*cpi).sf.rt_sf.ref_frame_comp_nonrd[1] == 0
            || (*cpi).ref_frame_flags & AOM_LAST2_FLAG as i32 == 0)
    {
        return 0;
    } else if *ref_frame2 as i32 == ALTREF_FRAME as i32
        && ((*cpi).sf.rt_sf.ref_frame_comp_nonrd[2] == 0
            || skip_alt != 0
            || (*cpi).ref_frame_flags & AOM_ALT_FLAG as i32 == 0)
    {
        return 0;
    }
    let mut ref_mv_idx: i32 = 0;
    if *last_comp_ref_frame as i32 != *rf.offset(1) as i32 {
        setup_compound_prediction(
            &(*cpi).common,
            x,
            yv12_mb,
            use_ref_frame_mask,
            rf,
            &raw mut ref_mv_idx,
        );
        *last_comp_ref_frame = *rf.offset(1);
    }
    set_compound_mode(x, *ref_frame, *ref_frame2, ref_mv_idx, frame_mv, *this_mode);
    if *this_mode as i32 != GLOBAL_GLOBALMV as i32
        && (*frame_mv.offset(*this_mode as isize))[*ref_frame as usize].as_int == 0 as u32
        && (*frame_mv.offset(*this_mode as isize))[*ref_frame2 as usize].as_int == 0 as u32
    {
        return 0;
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn previous_mode_performed_poorly(
    mode: PREDICTION_MODE,
    ref_frame: MV_REFERENCE_FRAME,
    vars: *const [u32; 8],
    uv_dist: *const [i64; 8],
) -> bool {
    let mut best_var: u32 = u32::MAX;
    let mut best_uv_dist: i64 = i64::MAX as i64;
    let mut midx: i32 = 0;
    while midx < RTC_INTER_MODES {
        best_var = if best_var < (*vars.offset(midx as isize))[ref_frame as usize] {
            best_var
        } else {
            (*vars.offset(midx as isize))[ref_frame as usize]
        };
        best_uv_dist = if best_uv_dist < (*uv_dist.offset(midx as isize))[ref_frame as usize] {
            best_uv_dist
        } else {
            (*uv_dist.offset(midx as isize))[ref_frame as usize]
        };
        midx += 1;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(best_var
            != (2147483647 as u32)
                .wrapping_mul(2 as u32)
                .wrapping_add(1 as u32))
    {
        crate::platform::ferrisma_assert_fail(
            b"best_var != UINT_MAX && \"Invalid variance data.\"\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8 as *const core::ffi::c_char,
            2521 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"previous_mode_performed_poorly\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mult: f32 = 1.125f32;
    let mut var_bad: bool = (mult * best_var as f32)
        < (*vars.offset((mode as i32 - NEARESTMV as i32) as isize))[ref_frame as usize] as f32;
    if (*uv_dist.offset((mode as i32 - NEARESTMV as i32) as isize))[ref_frame as usize]
        < i64::MAX as i64
        && best_uv_dist
            != (*uv_dist.offset((mode as i32 - NEARESTMV as i32) as isize))[ref_frame as usize]
    {
        var_bad = (var_bad as i32
            & ((mult * best_uv_dist as f32)
                < (*uv_dist.offset((mode as i32 - NEARESTMV as i32) as isize))[ref_frame as usize]
                    as f32) as i32)
            != 0;
    }
    return var_bad;
}
#[inline]
unsafe extern "C-unwind" fn prune_compoundmode_with_singlemode_var(
    compound_mode: PREDICTION_MODE,
    ref_frame: MV_REFERENCE_FRAME,
    ref_frame2: MV_REFERENCE_FRAME,
    frame_mv: *const [int_mv; 8],
    mode_checked: *const [u8; 8],
    vars: *const [u32; 8],
    uv_dist: *const [i64; 8],
) -> bool {
    let single_mode0: PREDICTION_MODE = compound_ref0_mode(compound_mode) as PREDICTION_MODE;
    let single_mode1: PREDICTION_MODE = compound_ref1_mode(compound_mode) as PREDICTION_MODE;
    let mut first_ref_valid: bool = 0 != 0;
    let mut second_ref_valid: bool = 0 != 0;
    let mut first_ref_bad: bool = 0 != 0;
    let mut second_ref_bad: bool = 0 != 0;
    if (*mode_checked.offset(single_mode0 as isize))[ref_frame as usize] as i32 != 0
        && (*frame_mv.offset(single_mode0 as isize))[ref_frame as usize].as_int
            == (*frame_mv.offset(compound_mode as isize))[ref_frame as usize].as_int
        && (*vars.offset((single_mode0 as i32 - NEARESTMV as i32) as isize))[ref_frame as usize]
            < u32::MAX
    {
        first_ref_valid = 1 != 0;
        first_ref_bad = previous_mode_performed_poorly(single_mode0, ref_frame, vars, uv_dist);
    }
    if (*mode_checked.offset(single_mode1 as isize))[ref_frame2 as usize] as i32 != 0
        && (*frame_mv.offset(single_mode1 as isize))[ref_frame2 as usize].as_int
            == (*frame_mv.offset(compound_mode as isize))[ref_frame2 as usize].as_int
        && (*vars.offset((single_mode1 as i32 - NEARESTMV as i32) as isize))[ref_frame2 as usize]
            < u32::MAX
    {
        second_ref_valid = 1 != 0;
        second_ref_bad = previous_mode_performed_poorly(single_mode1, ref_frame2, vars, uv_dist);
    }
    if first_ref_valid as i32 != 0 && second_ref_valid as i32 != 0 {
        return first_ref_bad as i32 != 0 && second_ref_bad as i32 != 0;
    } else if first_ref_valid as i32 != 0 || second_ref_valid as i32 != 0 {
        return first_ref_bad as i32 != 0 || second_ref_bad as i32 != 0;
    }
    return 0 != 0;
}
#[inline(always)]
unsafe extern "C-unwind" fn set_params_nonrd_pick_inter_mode(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    search_state: *mut InterModeSearchStateNonrd,
    rd_cost: *mut RD_STATS,
    force_skip_low_temp_var: *mut i32,
    mi_row: i32,
    mi_col: i32,
    gf_temporal_ref: i32,
    segment_id: u8,
    bsize: BLOCK_SIZE,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let txfm_info: *mut TxfmSearchInfo = &raw mut (*x).txfm_search_info;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let mut skip_pred_mv: i32 = 0;
    let mut idx: i32 = 0;
    while idx < RTC_INTER_MODES {
        let mut ref_0: i32 = 0;
        while ref_0 < REF_FRAMES as i32 {
            (*search_state).vars[idx as usize][ref_0 as usize] = u32::MAX;
            (*search_state).uv_dist[idx as usize][ref_0 as usize] = i64::MAX as i64;
            ref_0 += 1;
        }
        idx += 1;
    }
    memcpy(
        ((*x).color_sensitivity).as_mut_ptr() as *mut core::ffi::c_void,
        ((*x).color_sensitivity_sb).as_mut_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[u8; 2]>() as usize,
    );
    init_best_pickmode(&raw mut (*search_state).best_pickmode);
    estimate_single_ref_frame_costs(
        cm,
        xd,
        mode_costs,
        segment_id as i32,
        bsize,
        ((*search_state).ref_costs_single).as_mut_ptr(),
        is_one_pass_rt_lag_params(cpi),
    );
    memset(
        &raw mut (*search_state).mode_checked as *mut [[u8; 8]; 25] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[u8; 8]; 25]>() as usize,
    );
    (*txfm_info).skip_txfm = 0 as u8;
    av1_invalid_rd_stats(&raw mut (*search_state).best_rdc);
    av1_invalid_rd_stats(&raw mut (*search_state).this_rdc);
    av1_invalid_rd_stats(rd_cost);
    let mut ref_idx: i32 = 0;
    while ref_idx < REF_FRAMES as i32 {
        (*x).warp_sample_info[ref_idx as usize].num = -1;
        ref_idx += 1;
    }
    (*mi).bsize = bsize;
    (*mi).ref_frame[0] = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
    (*mi).ref_frame[1] = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
    if (*cpi).ref_frame_flags & AOM_LAST_FLAG as i32 != 0 {
        find_predictors(
            cpi,
            x,
            LAST_FRAME as i32 as MV_REFERENCE_FRAME,
            ((*search_state).frame_mv).as_mut_ptr(),
            ((*search_state).yv12_mb).as_mut_ptr(),
            bsize,
            *force_skip_low_temp_var,
            (*x).force_zeromv_skip_for_blk,
            &raw mut *((*search_state).use_scaled_ref_frame)
                .as_mut_ptr()
                .offset(LAST_FRAME as i32 as isize),
        );
    }
    if is_one_pass_rt_lag_params(cpi) == 0 {
        get_ref_frame_use_mask(
            cpi,
            x,
            mi,
            mi_row,
            mi_col,
            bsize,
            gf_temporal_ref,
            ((*search_state).use_ref_frame_mask).as_mut_ptr(),
            force_skip_low_temp_var,
        );
    } else {
        let mut ref_frame_iter: MV_REFERENCE_FRAME = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
        while ref_frame_iter as i32 <= ALTREF_FRAME as i32 {
            (*search_state).use_ref_frame_mask[ref_frame_iter as usize] =
                (*cpi).ref_frame_flags & 1 << ref_frame_iter as i32 - 1;
            ref_frame_iter += 1;
        }
    }
    skip_pred_mv = ((*x).force_zeromv_skip_for_blk != 0
        || (*x).nonrd_prune_ref_frame_search > 2
            && (*x).color_sensitivity[(1 - 1) as usize] as i32 != 2
            && (*x).color_sensitivity[(2 - 1) as usize] as i32 != 2) as i32;
    let mut ref_frame_iter_0: MV_REFERENCE_FRAME = (LAST_FRAME as i32 + 1) as MV_REFERENCE_FRAME;
    while ref_frame_iter_0 as i32 <= ALTREF_FRAME as i32 {
        if (*search_state).use_ref_frame_mask[ref_frame_iter_0 as usize] != 0 {
            find_predictors(
                cpi,
                x,
                ref_frame_iter_0,
                ((*search_state).frame_mv).as_mut_ptr(),
                ((*search_state).yv12_mb).as_mut_ptr(),
                bsize,
                *force_skip_low_temp_var,
                skip_pred_mv,
                &raw mut *((*search_state).use_scaled_ref_frame)
                    .as_mut_ptr()
                    .offset(ref_frame_iter_0 as isize),
            );
        }
        ref_frame_iter_0 += 1;
    }
}
#[inline(always)]
unsafe extern "C-unwind" fn skip_inter_mode_nonrd(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    search_state: *mut InterModeSearchStateNonrd,
    thresh_sad_pred: *mut i64,
    force_mv_inter_layer: *mut i32,
    is_single_pred: *mut i32,
    this_mode: *mut PREDICTION_MODE,
    last_comp_ref_frame: *mut MV_REFERENCE_FRAME,
    ref_frame: *mut MV_REFERENCE_FRAME,
    ref_frame2: *mut MV_REFERENCE_FRAME,
    idx: i32,
    svc_mv: int_mv,
    force_skip_low_temp_var: i32,
    sse_zeromv_norm: u32,
    num_inter_modes: i32,
    segment_id: u8,
    bsize: BLOCK_SIZE,
    comp_use_zero_zeromv_only: bool,
    check_globalmv: bool,
) -> bool {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let seg: *const segmentation = &raw mut (*cm).seg;
    let svc: *const SVC = &raw mut (*cpi).svc;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let rt_sf: *const REAL_TIME_SPEED_FEATURES = &raw mut (*cpi).sf.rt_sf;
    if idx >= num_inter_modes {
        let comp_index: i32 = idx - num_inter_modes;
        let comp_modes: *const COMP_REF_MODE = if is_one_pass_rt_lag_params(cpi) != 0 {
            core::ptr::addr_of!(comp_ref_mode_set_full).cast::<COMP_REF_MODE>()
        } else {
            core::ptr::addr_of!(comp_ref_mode_set).cast::<COMP_REF_MODE>()
        };
        let rf: *const MV_REFERENCE_FRAME =
            ((*comp_modes.offset(comp_index as isize)).ref_frame).as_ptr();
        *this_mode = (*comp_modes.offset(comp_index as isize)).pred_mode;
        *ref_frame = *rf.offset(0);
        *ref_frame2 = *rf.offset(1);
        if cfg!(debug_assertions) as i32 != 0 && !(*ref_frame as i32 == LAST_FRAME as i32) {
            crate::platform::ferrisma_assert_fail(
                b"*ref_frame == LAST_FRAME\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8
                    as *const core::ffi::c_char,
                2695 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"skip_inter_mode_nonrd\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !(*this_mode as i32 == GLOBAL_GLOBALMV as i32
                || *this_mode as i32 == NEAREST_NEARESTMV as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"*this_mode == GLOBAL_GLOBALMV || *this_mode == NEAREST_NEARESTMV\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/nonrd_pickmode.c\0" as *const u8
                    as *const core::ffi::c_char,
                2696 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"skip_inter_mode_nonrd\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if setup_compound_params_from_comp_idx(
            cpi,
            x,
            ((*search_state).yv12_mb).as_mut_ptr(),
            this_mode,
            ref_frame,
            ref_frame2,
            ((*search_state).frame_mv).as_mut_ptr(),
            ((*search_state).use_ref_frame_mask).as_mut_ptr(),
            comp_index,
            comp_use_zero_zeromv_only,
            last_comp_ref_frame,
            bsize,
        ) == 0
        {
            return 1 != 0;
        }
        *is_single_pred = 0;
    } else {
        *ref_frame2 = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
        let single_modes: *const REF_MODE = if is_one_pass_rt_lag_params(cpi) != 0 {
            core::ptr::addr_of!(ref_mode_set_full).cast::<REF_MODE>()
        } else {
            core::ptr::addr_of!(ref_mode_set).cast::<REF_MODE>()
        };
        *this_mode = (*single_modes.offset(idx as isize)).pred_mode;
        *ref_frame = (*single_modes.offset(idx as isize)).ref_frame;
    }
    if is_one_pass_rt_lag_params(cpi) != 0 && (*cpi).rc.is_src_frame_alt_ref != 0 {
        if *this_mode as i32 != GLOBALMV as i32 || *ref_frame as i32 != ALTREF_FRAME as i32 {
            return 1 != 0;
        }
    }
    if (*cpi).sf.rt_sf.skip_newmv_mode_sad_screen != 0
        && (*cpi).rc.high_source_sad != 0
        && (*x).content_state_sb.source_sad_nonrd as u32 >= kMedSad as i32 as u32
        && bsize as i32 <= BLOCK_16X16 as i32
        && (*x).sb_me_block == 0
        && (*ref_frame as i32 != LAST_FRAME as i32 || *this_mode as i32 == NEWMV as i32)
    {
        return 1 != 0;
    }
    if segfeature_active(
        &raw mut (*cm).seg,
        segment_id as u8,
        SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
    ) != 0
        && (*this_mode as i32 != GLOBALMV as i32 || *ref_frame as i32 != LAST_FRAME as i32)
    {
        return 1 != 0;
    }
    if (*search_state).use_ref_frame_mask[*ref_frame as usize] == 0 {
        return 1 != 0;
    }
    *force_mv_inter_layer = 0;
    if (*(*cpi).ppi).use_svc != 0
        && (*svc).spatial_layer_id > 0
        && (*ref_frame as i32 == LAST_FRAME as i32 && (*svc).skip_mvsearch_last != 0
            || *ref_frame as i32 == GOLDEN_FRAME as i32 && (*svc).skip_mvsearch_gf != 0
            || *ref_frame as i32 == ALTREF_FRAME as i32 && (*svc).skip_mvsearch_altref != 0)
    {
        *force_mv_inter_layer = 1;
        if *this_mode as i32 == NEWMV as i32 {
            (*search_state).frame_mv[*this_mode as usize][*ref_frame as usize] = svc_mv;
        } else if (*search_state).frame_mv[*this_mode as usize][*ref_frame as usize].as_int
            != svc_mv.as_int
        {
            return 1 != 0;
        }
    }
    if segfeature_active(
        seg,
        segment_id as u8,
        SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
    ) != 0
    {
        if get_segdata(
            seg,
            segment_id as i32,
            SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
        ) != *ref_frame as i32
        {
            return 1 != 0;
        }
        return 0 != 0;
    }
    if (*cpi).ref_frame_flags & AOM_LAST_FLAG as i32 == 0
        && (*ref_frame as i32 == GOLDEN_FRAME as i32 || *ref_frame as i32 == ALTREF_FRAME as i32)
    {
        return 0 != 0;
    }
    if (*x).force_zeromv_skip_for_blk != 0
        && (!(*this_mode as i32 == NEARESTMV as i32
            && (*search_state).frame_mv[*this_mode as usize][*ref_frame as usize].as_int
                == 0 as u32)
            && *this_mode as i32 != GLOBALMV as i32
            || *ref_frame as i32 != LAST_FRAME as i32)
    {
        return 1 != 0;
    }
    if (*x).sb_me_block != 0 && *ref_frame as i32 == LAST_FRAME as i32 {
        if *this_mode as i32 == NEARESTMV as i32
            && (*search_state).frame_mv[NEARESTMV as i32 as usize][LAST_FRAME as i32 as usize]
                .as_int
                == (*x).sb_me_mv.as_int
        {
            return 0 != 0;
        }
        if *this_mode as i32 == NEARMV as i32
            && (*search_state).frame_mv[NEARMV as i32 as usize][LAST_FRAME as i32 as usize].as_int
                == (*x).sb_me_mv.as_int
        {
            return 0 != 0;
        }
        if *this_mode as i32 == NEWMV as i32 {
            return 0 != 0;
        }
    }
    if *is_single_pred != 0
        && (*search_state).mode_checked[*this_mode as usize][*ref_frame as usize] as i32 != 0
    {
        return 1 != 0;
    }
    if !check_globalmv && *this_mode as i32 == GLOBALMV as i32 {
        return 1 != 0;
    }
    (*mi).mode = *this_mode;
    (*mi).ref_frame[0] = *ref_frame;
    (*mi).ref_frame[1] = *ref_frame2;
    if (*rt_sf).prune_compoundmode_with_singlemode_var as i32 != 0
        && *is_single_pred == 0
        && is_one_pass_rt_lag_params(cpi) == 0
        && prune_compoundmode_with_singlemode_var(
            *this_mode,
            *ref_frame,
            *ref_frame2,
            ((*search_state).frame_mv).as_mut_ptr() as *const [int_mv; 8],
            ((*search_state).mode_checked).as_mut_ptr() as *const [u8; 8],
            ((*search_state).vars).as_mut_ptr() as *const [u32; 8],
            ((*search_state).uv_dist).as_mut_ptr() as *const [i64; 8],
        ) as i32
            != 0
    {
        return 1 != 0;
    }
    if (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32
        && (*x).force_zeromv_skip_for_blk == 0
    {
        if (*rt_sf).source_metrics_sb_nonrd != 0 {
            if (*search_state).frame_mv[*this_mode as usize][*ref_frame as usize].as_int != 0 as u32
                && (*x).content_state_sb.source_sad_nonrd as u32 == kZeroSad as i32 as u32
                || (*search_state).frame_mv[*this_mode as usize][*ref_frame as usize].as_int
                    == 0 as u32
                    && (*x).block_is_zero_sad == 0
                    && *ref_frame as i32 == LAST_FRAME as i32
                    && ((*x).color_sensitivity_sb[(1 - 1) as usize] as i32 == 0
                        && (*x).color_sensitivity_sb[(2 - 1) as usize] as i32 == 0
                        || (*cpi).rc.high_source_sad != 0)
                    && (*x).source_variance == 0 as u32
            {
                return 1 != 0;
            }
        }
        if (*rt_sf).skip_newmv_flat_blocks_screen != 0
            && *this_mode as i32 == NEWMV as i32
            && (*x).source_variance < 100 as u32
        {
            return 1 != 0;
        }
        if *ref_frame as i32 > LAST_FRAME as i32
            && (*x).source_variance == 0 as u32
            && ((*x).color_sensitivity[(1 - 1) as usize] as i32 == 1
                || (*x).color_sensitivity[(2 - 1) as usize] as i32 == 1)
        {
            return 1 != 0;
        }
    }
    if is_one_pass_rt_lag_params(cpi) != 0 {
        return 0 != 0;
    }
    if skip_mode_by_bsize_and_ref_frame(
        *this_mode,
        *ref_frame,
        bsize,
        (*x).nonrd_prune_ref_frame_search,
        sse_zeromv_norm,
        (*rt_sf).nonrd_aggressive_skip,
        (*rt_sf).increase_source_sad_thresh,
    ) != 0
    {
        return 1 != 0;
    }
    if skip_mode_by_low_temp(
        *this_mode,
        *ref_frame,
        bsize,
        (*x).content_state_sb,
        (*search_state).frame_mv[*this_mode as usize][*ref_frame as usize],
        force_skip_low_temp_var,
    ) != 0
    {
        return 1 != 0;
    }
    if segfeature_active(
        seg,
        segment_id as u8,
        SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
    ) == 0
    {
        if (*rt_sf).nonrd_prune_ref_frame_search > 0
            && (*x).pred_mv_sad[*ref_frame as usize] != i32::MAX
            && *ref_frame as i32 != LAST_FRAME as i32
        {
            if (*x).pred_mv_sad[*ref_frame as usize] as i64 > *thresh_sad_pred {
                return 1 != 0;
            }
        }
    }
    if *this_mode as i32 == NEARMV as i32
        && (*x).pred_mv1_sad[*ref_frame as usize] != i32::MAX
        && (*x).pred_mv1_sad[*ref_frame as usize] > (*x).pred_mv0_sad[*ref_frame as usize] << 1
    {
        return 1 != 0;
    }
    if *is_single_pred != 0 {
        if skip_mode_by_threshold(
            *this_mode,
            *ref_frame,
            (*search_state).frame_mv[*this_mode as usize][*ref_frame as usize],
            (*cpi).rc.frames_since_golden,
            ((*cpi).rd.threshes[segment_id as usize][bsize as usize]).as_mut_ptr(),
            ((*x).thresh_freq_fact[bsize as usize]).as_mut_ptr(),
            (*search_state).best_rdc.rdcost,
            (*search_state).best_pickmode.best_mode_skip_txfm as i32,
            if (*rt_sf).nonrd_aggressive_skip != 0 {
                1
            } else {
                0
            },
        ) != 0
        {
            return 1 != 0;
        }
    }
    return 0 != 0;
}
#[inline(always)]
unsafe extern "C-unwind" fn handle_inter_mode_nonrd(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    search_state: *mut InterModeSearchStateNonrd,
    ctx: *mut PICK_MODE_CONTEXT,
    this_mode_pred: *mut *mut PRED_BUFFER,
    tmp_buffer: *mut PRED_BUFFER,
    mut inter_pred_params_sr: InterPredParams,
    best_early_term: *mut i32,
    sse_zeromv_norm: *mut u32,
    check_globalmv: *mut bool,
    idx: i32,
    force_mv_inter_layer: i32,
    is_single_pred: i32,
    gf_temporal_ref: i32,
    use_model_yrd_large: i32,
    filter_search_enabled_blk: i32,
    bsize: BLOCK_SIZE,
    this_mode: PREDICTION_MODE,
    filt_select: InterpFilter,
    cb_pred_filter_search: i32,
    reuse_inter_pred: i32,
    sb_me_has_been_tested: *mut i32,
) -> bool {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mbmi_ext: *const MB_MODE_INFO_EXT = &raw mut (*x).mbmi_ext;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblockd_plane;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let filter_ref: InterpFilter = (*cm).features.interp_filter;
    let default_interp_filter: InterpFilter = EIGHTTAP_REGULAR;
    let txfm_info: *mut TxfmSearchInfo = &raw mut (*x).txfm_search_info;
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let rt_sf: *const REAL_TIME_SPEED_FEATURES = &raw mut (*cpi).sf.rt_sf;
    let best_pickmode: *mut BEST_PICKMODE = &raw mut (*search_state).best_pickmode;
    let ref_frame: MV_REFERENCE_FRAME = (*mi).ref_frame[0];
    let ref_frame2: MV_REFERENCE_FRAME = (*mi).ref_frame[1];
    let this_mv: *mut int_mv = &raw mut *(*((*search_state).frame_mv)
        .as_mut_ptr()
        .offset(this_mode as isize))
    .as_mut_ptr()
    .offset(ref_frame as isize) as *mut int_mv;
    let mut var: u32 = u32::MAX;
    let mut this_early_term: i32 = 0;
    let mut rate_mv: i32 = 0;
    let mut is_skippable: i32 = 0;
    let mut skip_this_mv: i32 = 0;
    let mut var_threshold: u32 = u32::MAX;
    let mut this_best_mode: PREDICTION_MODE = 0;
    let mut nonskip_rdc: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_invalid_rd_stats(&raw mut nonskip_rdc);
    if (*x).sb_me_block != 0
        && this_mode as i32 == NEWMV as i32
        && ref_frame as i32 == LAST_FRAME as i32
    {
        (*search_state).frame_mv[NEWMV as i32 as usize][LAST_FRAME as i32 as usize].as_int =
            (*x).sb_me_mv.as_int;
    } else if this_mode as i32 == NEWMV as i32 && force_mv_inter_layer == 0 {
        let skip_newmv: bool = search_new_mv(
            cpi,
            x,
            ((*search_state).frame_mv).as_mut_ptr(),
            ref_frame,
            gf_temporal_ref,
            bsize,
            mi_row,
            mi_col,
            &raw mut rate_mv,
            &raw mut (*search_state).best_rdc,
        ) != 0;
        if skip_newmv {
            return 1 != 0;
        }
    }
    let mut inter_mv_mode: PREDICTION_MODE = NEARESTMV as i32 as PREDICTION_MODE;
    while inter_mv_mode as i32 <= NEWMV as i32 {
        if !(inter_mv_mode as i32 == this_mode as i32) {
            if is_single_pred != 0
                && (*search_state).mode_checked[inter_mv_mode as usize][ref_frame as usize] as i32
                    != 0
                && (*this_mv).as_int
                    == (*search_state).frame_mv[inter_mv_mode as usize][ref_frame as usize].as_int
            {
                skip_this_mv = 1;
                break;
            }
        }
        inter_mv_mode = inter_mv_mode.wrapping_add(1);
    }
    if skip_this_mv != 0 && is_single_pred != 0 {
        return 1 != 0;
    }
    if this_mode as i32 == NEWMV as i32
        && (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32
        && (*cpi).svc.spatial_layer_id == 0
        && (*rt_sf).source_metrics_sb_nonrd != 0
    {
        if (*this_mv).as_int == 0 as u32
            && ref_frame as i32 == LAST_FRAME as i32
            && (*x).block_is_zero_sad == 0
            && ((*x).color_sensitivity_sb[(1 - 1) as usize] as i32 == 0
                && (*x).color_sensitivity_sb[(2 - 1) as usize] as i32 == 0
                || (*cpi).rc.high_source_sad != 0)
            && (*x).source_variance == 0 as u32
        {
            return 1 != 0;
        }
    }
    (*mi).mode = this_mode;
    (*mi).mv[0].as_int = (*this_mv).as_int;
    (*mi).mv[1].as_int = 0 as u32;
    if is_single_pred == 0 {
        (*mi).mv[1].as_int =
            (*search_state).frame_mv[this_mode as usize][ref_frame2 as usize].as_int;
    }
    if reuse_inter_pred != 0 {
        if (*this_mode_pred).is_null() {
            *this_mode_pred = &raw mut *tmp_buffer.offset(3) as *mut PRED_BUFFER;
        } else {
            *this_mode_pred = &raw mut *tmp_buffer.offset((get_pred_buffer
                as unsafe extern "C-unwind" fn(*mut PRED_BUFFER, i32) -> i32)(
                tmp_buffer, 3
            ) as isize) as *mut PRED_BUFFER;
            (*pd).dst.buf = (**this_mode_pred).data;
            (*pd).dst.stride = bw;
        }
    }
    (*mi).motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    if (*cpi).oxcf.motion_mode_cfg.allow_warped_motion {
        calc_num_proj_ref(cpi, x, mi);
    }
    if (*rt_sf).prune_compoundmode_with_singlecompound_var as i32 != 0
        && is_single_pred == 0
        && use_model_yrd_large != 0
    {
        let single_mode0: PREDICTION_MODE = compound_ref0_mode(this_mode) as PREDICTION_MODE;
        let single_mode1: PREDICTION_MODE = compound_ref1_mode(this_mode) as PREDICTION_MODE;
        var_threshold = if var_threshold
            < (*search_state).vars[(single_mode0 as i32 - NEARESTMV as i32) as usize]
                [ref_frame as usize]
        {
            var_threshold
        } else {
            (*search_state).vars[(single_mode0 as i32 - NEARESTMV as i32) as usize]
                [ref_frame as usize]
        };
        var_threshold = if var_threshold
            < (*search_state).vars[(single_mode1 as i32 - NEARESTMV as i32) as usize]
                [ref_frame2 as usize]
        {
            var_threshold
        } else {
            (*search_state).vars[(single_mode1 as i32 - NEARESTMV as i32) as usize]
                [ref_frame2 as usize]
        };
    }
    let is_mv_subpel: bool =
        (*mi).mv[0].as_mv.row as i32 & 0x7 != 0 || (*mi).mv[0].as_mv.col as i32 & 0x7 != 0;
    let enable_filt_search_this_mode: bool = if filter_search_enabled_blk == 2 {
        1
    } else {
        (filter_search_enabled_blk != 0
            && force_mv_inter_layer == 0
            && is_single_pred != 0
            && (ref_frame as i32 == LAST_FRAME as i32 || (*x).nonrd_prune_ref_frame_search == 0))
            as i32
    } != 0;
    if is_mv_subpel as i32 != 0 && enable_filt_search_this_mode as i32 != 0 {
        search_filter_ref(
            cpi,
            x,
            &raw mut (*search_state).this_rdc,
            &raw mut inter_pred_params_sr,
            mi_row,
            mi_col,
            tmp_buffer,
            bsize,
            reuse_inter_pred,
            this_mode_pred,
            &raw mut this_early_term,
            &raw mut var,
            use_model_yrd_large,
            (*best_pickmode).best_sse,
            is_single_pred,
        );
    } else if (*cpi).oxcf.motion_mode_cfg.allow_warped_motion as i32 != 0
        && this_mode as i32 == NEWMV as i32
    {
        search_motion_mode(
            cpi,
            x,
            &raw mut (*search_state).this_rdc,
            mi_row,
            mi_col,
            bsize,
            &raw mut this_early_term,
            use_model_yrd_large,
            &raw mut rate_mv,
            (*best_pickmode).best_sse,
        );
        if this_mode as i32 == NEWMV as i32 {
            *this_mv.offset(0) = (*mi).mv[0];
        }
    } else {
        (*mi).interp_filters = if filter_ref as i32 == SWITCHABLE as i32 {
            av1_broadcast_interp_filter(default_interp_filter)
        } else {
            av1_broadcast_interp_filter(filter_ref)
        };
        if force_mv_inter_layer != 0 {
            (*mi).interp_filters = av1_broadcast_interp_filter(EIGHTTAP_REGULAR);
        }
        if is_mv_subpel as i32 != 0 && cb_pred_filter_search != 0 {
            (*mi).interp_filters = av1_broadcast_interp_filter(filt_select);
        }
        if is_single_pred != 0 {
            let mut subpel_params: SubpelParams = SubpelParams {
                xs: 0,
                ys: 0,
                subpel_x: 0,
                subpel_y: 0,
                pos_x: 0,
                pos_y: 0,
            };
            init_inter_mode_params(
                &raw mut (*((*mi).mv).as_mut_ptr().offset(0)).as_mv,
                &raw mut inter_pred_params_sr,
                &raw mut subpel_params,
                (*xd).block_ref_scale_factors[0],
                (*((*pd).pre).as_mut_ptr()).width,
                (*((*pd).pre).as_mut_ptr()).height,
            );
            av1_enc_build_inter_predictor_y_nonrd(
                xd,
                &raw mut inter_pred_params_sr,
                &raw mut subpel_params,
            );
        } else {
            av1_enc_build_inter_predictor(
                cm,
                xd,
                mi_row,
                mi_col,
                0 as *const BUFFER_SET,
                bsize,
                AOM_PLANE_Y,
                AOM_PLANE_Y,
            );
        }
        if use_model_yrd_large != 0 {
            model_skip_for_sb_y_large(
                cpi,
                bsize,
                mi_row,
                mi_col,
                x,
                xd,
                &raw mut (*search_state).this_rdc,
                &raw mut this_early_term,
                0,
                (*best_pickmode).best_sse,
                &raw mut var,
                var_threshold,
            );
        } else {
            model_rd_for_sb_y(
                cpi,
                bsize,
                x,
                xd,
                &raw mut (*search_state).this_rdc,
                &raw mut var,
                0,
                &raw mut this_early_term,
            );
        }
    }
    if is_single_pred != 0 {
        (*search_state).vars[(this_mode as i32 - NEARESTMV as i32) as usize][ref_frame as usize] =
            var;
        if (*this_mv).as_int == 0 as u32 {
            (*search_state).vars[(GLOBALMV as i32 - NEARESTMV as i32) as usize]
                [ref_frame as usize] = var;
        }
    }
    if is_single_pred == 0 && var > var_threshold {
        if reuse_inter_pred != 0 {
            free_pred_buffer(*this_mode_pred);
        }
        return 1 != 0;
    }
    if ref_frame as i32 == LAST_FRAME as i32 && (*this_mv).as_int == 0 as u32 {
        *sse_zeromv_norm = ((*search_state).this_rdc.sse
            >> b_width_log2_lookup[bsize as usize] as i32
                + b_height_log2_lookup[bsize as usize] as i32) as u32;
    }
    if (*rt_sf).sse_early_term_inter_search as u32 != 0
        && early_term_inter_search_with_sse(
            (*rt_sf).sse_early_term_inter_search as i32,
            bsize,
            (*search_state).this_rdc.sse,
            (*best_pickmode).best_sse,
            this_mode,
        ) != 0
    {
        if reuse_inter_pred != 0 {
            free_pred_buffer(*this_mode_pred);
        }
        return 1 != 0;
    }
    let skip_ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
    let skip_txfm_cost: i32 = (*mode_costs).skip_txfm_cost[skip_ctx as usize][1];
    let no_skip_txfm_cost: i32 = (*mode_costs).skip_txfm_cost[skip_ctx as usize][0];
    let sse_y: i64 = (*search_state).this_rdc.sse;
    if this_early_term != 0 {
        (*search_state).this_rdc.skip_txfm = 1 as u8;
        (*search_state).this_rdc.rate = skip_txfm_cost;
        (*search_state).this_rdc.dist = (*search_state).this_rdc.sse << 4;
    } else {
        av1_block_yrd(
            x,
            &raw mut (*search_state).this_rdc,
            &raw mut is_skippable,
            bsize,
            (*mi).tx_size,
        );
        if (*search_state).this_rdc.skip_txfm as i32 != 0
            || ((*search_state).this_rdc.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
                >> 9)
                + (*search_state).this_rdc.dist * (1 << RDDIV_BITS) as i64
                >= (0 as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                    + (*search_state).this_rdc.sse * (1 << RDDIV_BITS) as i64
        {
            if (*search_state).this_rdc.skip_txfm == 0 {
                nonskip_rdc = (*search_state).this_rdc;
                nonskip_rdc.rate += no_skip_txfm_cost;
            }
            (*search_state).this_rdc.rate = skip_txfm_cost;
            (*search_state).this_rdc.skip_txfm = 1 as u8;
            (*search_state).this_rdc.dist = (*search_state).this_rdc.sse;
        } else {
            (*search_state).this_rdc.rate += no_skip_txfm_cost;
        }
        if (*x).color_sensitivity[(1 - 1) as usize] as i32 != 0
            || (*x).color_sensitivity[(2 - 1) as usize] as i32 != 0
        {
            let mut rdc_uv: RD_STATS = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            let uv_bsize: BLOCK_SIZE = get_plane_block_size(
                bsize,
                (*xd).plane[AOM_PLANE_U as usize].subsampling_x,
                (*xd).plane[AOM_PLANE_U as usize].subsampling_y,
            ) as BLOCK_SIZE;
            if (*x).color_sensitivity[(1 - 1) as usize] != 0 {
                av1_enc_build_inter_predictor(
                    cm,
                    xd,
                    mi_row,
                    mi_col,
                    0 as *const BUFFER_SET,
                    bsize,
                    AOM_PLANE_U,
                    AOM_PLANE_U,
                );
            }
            if (*x).color_sensitivity[(2 - 1) as usize] != 0 {
                av1_enc_build_inter_predictor(
                    cm,
                    xd,
                    mi_row,
                    mi_col,
                    0 as *const BUFFER_SET,
                    bsize,
                    AOM_PLANE_V,
                    AOM_PLANE_V,
                );
            }
            let sse_uv: i64 = av1_model_rd_for_sb_uv(
                cpi,
                uv_bsize,
                x,
                xd,
                &raw mut rdc_uv,
                AOM_PLANE_U,
                AOM_PLANE_V,
            ) as i64;
            if rdc_uv.dist < (*x).min_dist_inter_uv {
                (*x).min_dist_inter_uv = rdc_uv.dist;
            }
            (*search_state).this_rdc.sse += sse_uv;
            if (*search_state).this_rdc.skip_txfm as i32 != 0
                && rdc_uv.skip_txfm == 0
                && nonskip_rdc.rate != i32::MAX
            {
                (*search_state).this_rdc = nonskip_rdc;
            }
            if is_single_pred != 0 {
                (*search_state).uv_dist[(this_mode as i32 - NEARESTMV as i32) as usize]
                    [ref_frame as usize] = rdc_uv.dist;
            }
            (*search_state).this_rdc.rate += rdc_uv.rate;
            (*search_state).this_rdc.dist += rdc_uv.dist;
            (*search_state).this_rdc.skip_txfm = ((*search_state).this_rdc.skip_txfm as i32 != 0
                && rdc_uv.skip_txfm as i32 != 0)
                as i32 as u8;
        }
    }
    this_best_mode = this_mode;
    (*search_state).this_rdc.rate += rate_mv;
    if is_single_pred == 0 {
        let mode_ctx: i16 = av1_mode_context_analyzer(
            ((*mbmi_ext).mode_context).as_ptr(),
            ((*mi).ref_frame).as_mut_ptr(),
        ) as i16;
        (*search_state).this_rdc.rate += cost_mv_ref(mode_costs, this_mode, mode_ctx);
    } else {
        if this_mode as i32 != GLOBALMV as i32
            && (*this_mv).as_int
                == (*search_state).frame_mv[GLOBALMV as i32 as usize][ref_frame as usize].as_int
        {
            if is_globalmv_better(
                this_mode,
                ref_frame,
                rate_mv,
                mode_costs,
                ((*search_state).single_inter_mode_costs).as_mut_ptr() as *const [i32; 8],
                mbmi_ext,
            ) {
                this_best_mode = GLOBALMV as i32 as PREDICTION_MODE;
            }
        }
        (*search_state).this_rdc.rate += (*search_state).single_inter_mode_costs
            [(this_best_mode as i32 - NEARESTMV as i32) as usize][ref_frame as usize];
    }
    if is_single_pred != 0 && (*this_mv).as_int == 0 as u32 && var < u32::MAX {
        (*search_state).vars[(GLOBALMV as i32 - NEARESTMV as i32) as usize][ref_frame as usize] =
            var;
    }
    (*search_state).this_rdc.rate = ((*search_state).this_rdc.rate as u32)
        .wrapping_add((*search_state).ref_costs_single[ref_frame as usize])
        as i32 as i32;
    (*search_state).this_rdc.rdcost =
        ((*search_state).this_rdc.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + (*search_state).this_rdc.dist * (1 << RDDIV_BITS) as i64;
    if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CBR as i32 as u32 && is_single_pred != 0 {
        newmv_diff_bias(
            xd,
            this_best_mode,
            &raw mut (*search_state).this_rdc,
            bsize,
            (*search_state).frame_mv[this_best_mode as usize][ref_frame as usize]
                .as_mv
                .row as i32,
            (*search_state).frame_mv[this_best_mode as usize][ref_frame as usize]
                .as_mv
                .col as i32,
            (*cpi).speed,
            (*x).source_variance as u32,
            (*x).content_state_sb,
        );
    }
    (*search_state).mode_checked[this_mode as usize][ref_frame as usize] = 1 as u8;
    (*search_state).mode_checked[this_best_mode as usize][ref_frame as usize] = 1 as u8;
    if *check_globalmv {
        let abs_mv: i32 = abs(
            (*search_state).frame_mv[this_best_mode as usize][ref_frame as usize]
                .as_mv
                .row as i32,
        ) as i32
            + abs(
                (*search_state).frame_mv[this_best_mode as usize][ref_frame as usize]
                    .as_mv
                    .col as i32,
            ) as i32;
        if abs_mv < 2 {
            *check_globalmv = 0 != 0;
        }
    }
    if (*x).sb_me_block != 0
        && ref_frame as i32 == LAST_FRAME as i32
        && (*search_state).frame_mv[this_best_mode as usize][ref_frame as usize].as_int
            == (*x).sb_me_mv.as_int
    {
        *sb_me_has_been_tested = 1;
    }
    if (*search_state).this_rdc.rdcost < (*search_state).best_rdc.rdcost {
        (*search_state).best_rdc = (*search_state).this_rdc;
        *best_early_term = this_early_term;
        update_search_state_nonrd(
            search_state,
            mi,
            txfm_info,
            &raw mut nonskip_rdc,
            this_best_mode,
            sse_y,
        );
        (*search_state).frame_mv_best[this_best_mode as usize][ref_frame as usize].as_int =
            (*search_state).frame_mv[this_best_mode as usize][ref_frame as usize].as_int;
        if ref_frame2 as i32 > NONE_FRAME as i32 {
            (*search_state).frame_mv_best[this_best_mode as usize][ref_frame2 as usize].as_int =
                (*search_state).frame_mv[this_best_mode as usize][ref_frame2 as usize].as_int;
        }
        if reuse_inter_pred != 0 {
            free_pred_buffer((*best_pickmode).best_pred);
            (*best_pickmode).best_pred = *this_mode_pred;
        }
    } else if reuse_inter_pred != 0 {
        free_pred_buffer(*this_mode_pred);
    }
    if *best_early_term != 0 && (idx > 0 || (*rt_sf).nonrd_aggressive_skip != 0) {
        (*txfm_info).skip_txfm = 1 as u8;
        if (*x).sb_me_block == 0 || *sb_me_has_been_tested != 0 {
            return 0 != 0;
        }
    }
    return 1 != 0;
}
#[inline(always)]
unsafe extern "C-unwind" fn handle_screen_content_mode_nonrd(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    search_state: *mut InterModeSearchStateNonrd,
    mut this_mode_pred: *mut PRED_BUFFER,
    ctx: *mut PICK_MODE_CONTEXT,
    tmp_buffer: *mut PRED_BUFFER,
    orig_dst: *mut buf_2d,
    skip_idtx_palette: i32,
    try_palette: i32,
    bsize: BLOCK_SIZE,
    reuse_inter_pred: i32,
    mi_col: i32,
    mi_row: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let rt_sf: *const REAL_TIME_SPEED_FEATURES = &raw mut (*cpi).sf.rt_sf;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(0) as *mut macroblockd_plane;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let bh: i32 = block_size_high[bsize as usize] as i32;
    let best_pickmode: *mut BEST_PICKMODE = &raw mut (*search_state).best_pickmode;
    if (*(*cm).seq_params).bit_depth as u32 == 8 as u32
        && (*rt_sf).use_idtx_nonrd != 0
        && skip_idtx_palette == 0
        && !(*cpi).oxcf.txfm_cfg.use_inter_dct_only
        && (*x).force_zeromv_skip_for_blk == 0
        && is_inter_mode((*best_pickmode).best_mode) != 0
        && !((*best_pickmode).best_pred).is_null()
        && ((*rt_sf).prune_idtx_nonrd == 0
            || (*rt_sf).prune_idtx_nonrd != 0
                && bsize as i32 <= BLOCK_32X32 as i32
                && (*best_pickmode).best_mode_skip_txfm as i32 != 1
                && (*x).source_variance > 200 as u32)
    {
        let mut idtx_rdc: RD_STATS = RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        };
        av1_init_rd_stats(&raw mut idtx_rdc);
        let mut is_skippable: i32 = 0;
        this_mode_pred = &raw mut *tmp_buffer.offset((get_pred_buffer
            as unsafe extern "C-unwind" fn(*mut PRED_BUFFER, i32) -> i32)(
            tmp_buffer, 3
        ) as isize) as *mut PRED_BUFFER;
        (*pd).dst.buf = (*this_mode_pred).data;
        (*pd).dst.stride = bw;
        let best_pred: *const PRED_BUFFER = (*best_pickmode).best_pred;
        av1_block_yrd_idtx(
            x,
            (*best_pred).data,
            (*best_pred).stride,
            &raw mut idtx_rdc,
            &raw mut is_skippable,
            bsize,
            (*mi).tx_size,
        );
        let idx_rdcost_y: i64 = (idtx_rdc.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
            >> 9)
            + idtx_rdc.dist * (1 << RDDIV_BITS) as i64;
        let mut allow_idtx: i32 = 1;
        if (*x).color_sensitivity[(1 - 1) as usize] as i32 != 0
            || (*x).color_sensitivity[(2 - 1) as usize] as i32 != 0
        {
            let mut rdc_uv: RD_STATS = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            let uv_bsize: BLOCK_SIZE = get_plane_block_size(
                bsize,
                (*xd).plane[AOM_PLANE_U as usize].subsampling_x,
                (*xd).plane[AOM_PLANE_U as usize].subsampling_y,
            ) as BLOCK_SIZE;
            if (*x).color_sensitivity[(1 - 1) as usize] != 0 {
                av1_enc_build_inter_predictor(
                    cm,
                    xd,
                    mi_row,
                    mi_col,
                    0 as *const BUFFER_SET,
                    bsize,
                    AOM_PLANE_U,
                    AOM_PLANE_U,
                );
            }
            if (*x).color_sensitivity[(2 - 1) as usize] != 0 {
                av1_enc_build_inter_predictor(
                    cm,
                    xd,
                    mi_row,
                    mi_col,
                    0 as *const BUFFER_SET,
                    bsize,
                    AOM_PLANE_V,
                    AOM_PLANE_V,
                );
            }
            av1_model_rd_for_sb_uv(
                cpi,
                uv_bsize,
                x,
                xd,
                &raw mut rdc_uv,
                AOM_PLANE_U,
                AOM_PLANE_V,
            );
            if rdc_uv.dist < (*x).min_dist_inter_uv {
                (*x).min_dist_inter_uv = rdc_uv.dist;
            }
            idtx_rdc.rate += rdc_uv.rate;
            idtx_rdc.dist += rdc_uv.dist;
            idtx_rdc.skip_txfm =
                (idtx_rdc.skip_txfm as i32 != 0 && rdc_uv.skip_txfm as i32 != 0) as i32 as u8;
            if idx_rdcost_y == 0 as i64
                && rdc_uv.dist > 0 as i64
                && (*x).source_variance < 3000 as u32
                && (*x).content_state_sb.source_sad_nonrd as u32 > kMedSad as i32 as u32
            {
                allow_idtx = 0;
            }
        }
        let idx_rdcost: i64 = (idtx_rdc.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
            >> 9)
            + idtx_rdc.dist * (1 << RDDIV_BITS) as i64;
        if allow_idtx != 0 && idx_rdcost < (*search_state).best_rdc.rdcost {
            (*best_pickmode).tx_type = IDTX as i32 as TX_TYPE;
            (*search_state).best_rdc.rdcost = idx_rdcost;
            (*best_pickmode).best_mode_skip_txfm = idtx_rdc.skip_txfm;
            *((*xd).tx_type_map).offset(0) = (*best_pickmode).tx_type as u8;
            memset(
                (*ctx).tx_type_map as *mut core::ffi::c_void,
                (*best_pickmode).tx_type as i32,
                (*ctx).num_4x4_blk as usize,
            );
            memset(
                (*xd).tx_type_map as *mut core::ffi::c_void,
                (*best_pickmode).tx_type as i32,
                (*ctx).num_4x4_blk as usize,
            );
        }
        (*pd).dst = *orig_dst;
    }
    if try_palette == 0 {
        return;
    }
    let intra_ref_frame_cost: u32 = (*search_state).ref_costs_single[INTRA_FRAME as i32 as usize];
    if is_mode_intra((*best_pickmode).best_mode) == 0 {
        let best_pred_0: *mut PRED_BUFFER = (*best_pickmode).best_pred;
        if reuse_inter_pred != 0 && !best_pred_0.is_null() {
            if (*best_pred_0).data == (*orig_dst).buf {
                this_mode_pred = &raw mut *tmp_buffer.offset((get_pred_buffer
                    as unsafe extern "C-unwind" fn(*mut PRED_BUFFER, i32) -> i32)(
                    tmp_buffer, 3
                ) as isize) as *mut PRED_BUFFER;
                aom_convolve_copy_c(
                    (*best_pred_0).data,
                    (*best_pred_0).stride as isize,
                    (*this_mode_pred).data,
                    (*this_mode_pred).stride as isize,
                    bw,
                    bh,
                );
                (*best_pickmode).best_pred = this_mode_pred;
            }
        }
        (*pd).dst = *orig_dst;
    }
    av1_search_palette_mode_luma(
        cpi,
        x,
        bsize,
        intra_ref_frame_cost,
        ctx,
        &raw mut (*search_state).this_rdc,
        (*search_state).best_rdc.rdcost,
    );
    if (*search_state).this_rdc.rdcost < (*search_state).best_rdc.rdcost {
        (*best_pickmode).pmi = (*mi).palette_mode_info;
        (*best_pickmode).best_mode = DC_PRED as i32 as PREDICTION_MODE;
        (*mi).mv[0].as_int = INVALID_MV as u32;
        (*mi).mv[1].as_int = INVALID_MV as u32;
        (*best_pickmode).best_ref_frame = INTRA_FRAME as i32 as MV_REFERENCE_FRAME;
        (*best_pickmode).best_second_ref_frame = NONE as i32 as MV_REFERENCE_FRAME;
        (*search_state).best_rdc.rate = (*search_state).this_rdc.rate;
        (*search_state).best_rdc.dist = (*search_state).this_rdc.dist;
        (*search_state).best_rdc.rdcost = (*search_state).this_rdc.rdcost;
        (*best_pickmode).best_mode_skip_txfm = (*search_state).this_rdc.skip_txfm;
        if (*x).color_sensitivity[(1 - 1) as usize] as i32 != 0
            || (*x).color_sensitivity[(2 - 1) as usize] as i32 != 0
        {
            (*search_state).this_rdc.skip_txfm = 0 as u8;
        }
        if *((*xd).tx_type_map).offset(0) as i32 != DCT_DCT as i32 {
            memcpy(
                (*ctx).tx_type_map as *mut core::ffi::c_void,
                (*xd).tx_type_map as *const core::ffi::c_void,
                ((*ctx).num_4x4_blk as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
            );
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn enable_palette(
    cpi: *mut AV1_COMP,
    is_mode_intra_0: bool,
    bsize: BLOCK_SIZE,
    source_variance: u32,
    force_zeromv_skip: i32,
    skip_idtx_palette: i32,
    force_palette_test: i32,
    best_intra_sad_norm: u32,
) -> bool {
    let sad_thresh: u32 = (if (*cpi).sf.rt_sf.prune_palette_search_nonrd > 2 {
        if (*cpi).oxcf.frm_dim_cfg.width * (*cpi).oxcf.frm_dim_cfg.height <= 1280 * 720 {
            6
        } else {
            12
        }
    } else {
        10
    }) as u32;
    if !(*cpi).oxcf.tool_cfg.enable_palette {
        return 0 != 0;
    }
    if av1_allow_palette(
        (*cpi).common.features.allow_screen_content_tools as i32,
        bsize,
    ) == 0
    {
        return 0 != 0;
    }
    if skip_idtx_palette != 0 {
        return 0 != 0;
    }
    if (*cpi).sf.rt_sf.prune_palette_search_nonrd > 1
        && ((*cpi).rc.high_source_sad != 0 && (*(*cpi).ppi).rtc_ref.non_reference_frame != 0
            || bsize as i32 > BLOCK_16X16 as i32)
    {
        return 0 != 0;
    }
    if prune_palette_testing_inter(cpi, source_variance) as i32 != 0
        && best_intra_sad_norm < sad_thresh
    {
        return 0 != 0;
    }
    if (is_mode_intra_0 as i32 != 0 || force_palette_test != 0)
        && source_variance > 0 as u32
        && force_zeromv_skip == 0
        && ((*cpi).rc.high_source_sad != 0 || source_variance > 300 as u32)
    {
        return 1 != 0;
    } else {
        return 0 != 0;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_nonrd_pick_inter_mode_sb"
)]
pub unsafe extern "C-unwind" fn av1_nonrd_pick_inter_mode_sb(
    cpi: *mut AV1_COMP,
    tile_data: *mut TileDataEnc,
    x: *mut MACROBLOCK,
    rd_cost: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let svc: *mut SVC = &raw mut (*cpi).svc;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let seg: *const segmentation = &raw mut (*cm).seg;
    let pd: *mut macroblockd_plane =
        &raw mut *((*xd).plane).as_mut_ptr().offset(AOM_PLANE_Y as isize) as *mut macroblockd_plane;
    let mbmi_ext: *const MB_MODE_INFO_EXT = &raw mut (*x).mbmi_ext;
    let mut ref_frame: MV_REFERENCE_FRAME = 0;
    let mut ref_frame2: MV_REFERENCE_FRAME = 0;
    let segment_id: u8 = (*mi).segment_id() as u8;
    let mut best_early_term: i32 = 0;
    let mut force_skip_low_temp_var: i32 = 0;
    let mut sse_zeromv_norm: u32 = u32::MAX;
    let num_inter_modes: i32 = if is_one_pass_rt_lag_params(cpi) != 0 {
        NUM_INTER_MODES_FULL
    } else {
        NUM_INTER_MODES
    };
    let rt_sf: *const REAL_TIME_SPEED_FEATURES = &raw mut (*cpi).sf.rt_sf;
    let mut check_globalmv: bool = (*rt_sf).check_globalmv_on_single_ref;
    let mut tmp_buffer: [PRED_BUFFER; 4] = [PRED_BUFFER {
        data: 0 as *mut u8,
        stride: 0,
        in_use: 0,
    }; 4];
    let mut pred_buf: crate::platform::Aligned16<[u8; 49152]> =
        crate::platform::Aligned16([0; 49152]);
    let mut this_mode_pred: *mut PRED_BUFFER = 0 as *mut PRED_BUFFER;
    let reuse_inter_pred: i32 = ((*rt_sf).reuse_inter_pred_nonrd != 0
        && (*(*cm).seq_params).bit_depth as u32 == AOM_BITS_8 as i32 as u32)
        as i32;
    let mut search_state: InterModeSearchStateNonrd = InterModeSearchStateNonrd {
        best_pickmode: BEST_PICKMODE {
            best_pred: 0 as *mut PRED_BUFFER,
            best_mode: 0,
            best_tx_size: 0,
            tx_type: 0,
            best_ref_frame: 0,
            best_second_ref_frame: 0,
            best_mode_skip_txfm: 0,
            best_mode_initial_skip_flag: 0,
            best_pred_filter: int_interpfilters { as_int: 0 },
            best_motion_mode: 0,
            wm_params: WarpedMotionParams {
                wmmat: [0; 6],
                alpha: 0,
                beta: 0,
                gamma: 0,
                delta: 0,
                wmtype: 0,
                invalid: 0,
            },
            num_proj_ref: 0,
            pmi: PALETTE_MODE_INFO {
                palette_colors: [0; 24],
                palette_size: [0; 2],
            },
            best_sse: 0,
        },
        this_rdc: RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        },
        best_rdc: RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        },
        uv_dist: [[0; 8]; 4],
        yv12_mb: [[buf_2d {
            buf: 0 as *mut u8,
            buf0: 0 as *mut u8,
            width: 0,
            height: 0,
            stride: 0,
        }; 3]; 8],
        vars: [[0; 8]; 4],
        ref_costs_single: [0; 8],
        frame_mv: [[int_mv { as_int: 0 }; 8]; 25],
        frame_mv_best: [[int_mv { as_int: 0 }; 8]; 25],
        single_inter_mode_costs: [[0; 8]; 4],
        use_ref_frame_mask: [0; 8],
        mode_checked: [[0; 8]; 25],
        use_scaled_ref_frame: [false; 8],
    };
    memset(
        &raw mut search_state.use_ref_frame_mask as *mut [i32; 8] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 8]>() as usize,
    );
    memset(
        &raw mut search_state.use_scaled_ref_frame as *mut [bool; 8] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[bool; 8]>() as usize,
    );
    let best_pickmode: *mut BEST_PICKMODE = &raw mut search_state.best_pickmode;
    let bh: i32 = block_size_high[bsize as usize] as i32;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let pixels_in_block: i32 = bh * bw;
    let mut orig_dst: buf_2d = (*pd).dst;
    let txfm_params: *const TxfmSearchParams = &raw mut (*x).txfm_search_params;
    let txfm_info: *mut TxfmSearchInfo = &raw mut (*x).txfm_search_info;
    let mut thresh_sad_pred: i64 = i64::MAX as i64;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mut svc_mv: int_mv = int_mv { as_int: 0 as u32 };
    let mut force_mv_inter_layer: i32 = 0;
    let mut comp_use_zero_zeromv_only: bool = 0 != 0;
    let mut tot_num_comp_modes: i32 = if is_one_pass_rt_lag_params(cpi) != 0 {
        NUM_COMP_INTER_MODES_RT_FULL
    } else {
        NUM_COMP_INTER_MODES_RT
    };
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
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
    if reuse_inter_pred != 0 {
        let mut buf_idx: i32 = 0;
        while buf_idx < 3 {
            tmp_buffer[buf_idx as usize].data = &raw mut *pred_buf
                .0
                .as_mut_ptr()
                .offset((pixels_in_block * buf_idx) as isize)
                as *mut u8;
            tmp_buffer[buf_idx as usize].stride = bw;
            tmp_buffer[buf_idx as usize].in_use = 0;
            buf_idx += 1;
        }
        tmp_buffer[3].data = (*pd).dst.buf;
        tmp_buffer[3].stride = (*pd).dst.stride;
        tmp_buffer[3].in_use = 0;
    }
    let gf_temporal_ref: i32 = is_same_gf_and_last_scale(cm) as i32;
    if (*(*cpi).ppi).use_svc != 0
        && (*svc).spatial_layer_id > 0
        && (*svc).has_lower_quality_layer == 0
        && (*svc).downsample_filter_phase[((*svc).spatial_layer_id - 1) as usize] == 8
        && (*cm).width * (*cm).height > 640 * 480
    {
        svc_mv.as_mv.row = -4 as i16;
        svc_mv.as_mv.col = -4 as i16;
    }
    set_params_nonrd_pick_inter_mode(
        cpi,
        x,
        &raw mut search_state,
        rd_cost,
        &raw mut force_skip_low_temp_var,
        mi_row,
        mi_col,
        gf_temporal_ref,
        segment_id,
        bsize,
    );
    if (*rt_sf).use_comp_ref_nonrd != 0 && is_comp_ref_allowed(bsize) != 0 {
        if bsize as i32 > BLOCK_16X16 as i32 {
            comp_use_zero_zeromv_only = (*rt_sf).check_only_zero_zeromv_on_large_blocks;
        } else {
            tot_num_comp_modes = 0;
        }
    } else {
        tot_num_comp_modes = 0;
    }
    if segfeature_active(
        seg,
        segment_id as u8,
        SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
    ) != 0
    {
        tot_num_comp_modes = 0;
    }
    if (*x).pred_mv_sad[LAST_FRAME as i32 as usize] != i32::MAX {
        thresh_sad_pred = ((*x).pred_mv_sad[LAST_FRAME as i32 as usize] as i64) << 1;
        if (*rt_sf).nonrd_prune_ref_frame_search == 1 {
            thresh_sad_pred += ((*x).pred_mv_sad[LAST_FRAME as i32 as usize] >> 2) as i64;
        }
    }
    let use_model_yrd_large: i32 = get_model_rd_flag(cpi, xd, bsize) as i32;
    let mut filt_select: InterpFilter = EIGHTTAP_REGULAR;
    let cb_pred_filter_search: i32 =
        if (*x).content_state_sb.source_sad_nonrd as u32 > kVeryLowSad as i32 as u32 {
            (*cpi).sf.interp_sf.cb_pred_filter_search
        } else {
            0
        };
    let filter_search_enabled_blk: i32 = is_filter_search_enabled_blk(
        cpi,
        x,
        mi_row,
        mi_col,
        bsize,
        segment_id as i32,
        cb_pred_filter_search,
        &raw mut filt_select,
    ) as i32;
    init_mbmi_nonrd(
        mi,
        DC_PRED as i32 as PREDICTION_MODE,
        NONE_FRAME as i32 as MV_REFERENCE_FRAME,
        NONE_FRAME as i32 as MV_REFERENCE_FRAME,
        cm,
    );
    (*mi).tx_size = (if (if (max_txsize_lookup[bsize as usize] as i32)
        < tx_mode_to_biggest_tx_size[(*txfm_params).tx_mode_search_type as usize] as i32
    {
        max_txsize_lookup[bsize as usize] as i32
    } else {
        tx_mode_to_biggest_tx_size[(*txfm_params).tx_mode_search_type as usize] as i32
    }) < TX_16X16 as i32
    {
        if (max_txsize_lookup[bsize as usize] as i32)
            < tx_mode_to_biggest_tx_size[(*txfm_params).tx_mode_search_type as usize] as i32
        {
            max_txsize_lookup[bsize as usize] as i32
        } else {
            tx_mode_to_biggest_tx_size[(*txfm_params).tx_mode_search_type as usize] as i32
        }
    } else {
        TX_16X16 as i32
    }) as TX_SIZE;
    if is_one_pass_rt_lag_params(cpi) == 0 {
        fill_single_inter_mode_costs(
            (search_state.single_inter_mode_costs).as_mut_ptr() as *mut [i32; 8],
            num_inter_modes,
            core::ptr::addr_of!(ref_mode_set).cast::<REF_MODE>(),
            mode_costs,
            ((*mbmi_ext).mode_context).as_ptr(),
        );
    } else {
        fill_single_inter_mode_costs(
            (search_state.single_inter_mode_costs).as_mut_ptr() as *mut [i32; 8],
            num_inter_modes,
            core::ptr::addr_of!(ref_mode_set_full).cast::<REF_MODE>(),
            mode_costs,
            ((*mbmi_ext).mode_context).as_ptr(),
        );
    }
    let mut last_comp_ref_frame: MV_REFERENCE_FRAME = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
    let mut inter_pred_params_sr: InterPredParams = InterPredParams {
        mode: TRANSLATION_PRED,
        comp_mode: UNIFORM_SINGLE,
        warp_params: WarpedMotionParams {
            wmmat: [0; 6],
            alpha: 0,
            beta: 0,
            gamma: 0,
            delta: 0,
            wmtype: 0,
            invalid: 0,
        },
        conv_params: ConvolveParams {
            do_average: 0,
            dst: 0 as *mut CONV_BUF_TYPE,
            dst_stride: 0,
            round_0: 0,
            round_1: 0,
            plane: 0,
            is_compound: 0,
            use_dist_wtd_comp_avg: 0,
            fwd_offset: 0,
            bck_offset: 0,
        },
        interp_filter_params: [0 as *const InterpFilterParams; 2],
        block_width: 0,
        block_height: 0,
        pix_row: 0,
        pix_col: 0,
        ref_frame_buf: buf_2d {
            buf: 0 as *mut u8,
            buf0: 0 as *mut u8,
            width: 0,
            height: 0,
            stride: 0,
        },
        subsampling_x: 0,
        subsampling_y: 0,
        scale_factors: 0 as *const scale_factors,
        bit_depth: 0,
        use_hbd_buf: 0,
        mask_comp: INTERINTER_COMPOUND_DATA {
            seg_mask: 0 as *mut u8,
            wedge_index: 0,
            wedge_sign: 0,
            mask_type: 0,
            type_0: 0,
        },
        sb_type: BLOCK_4X4,
        is_intrabc: 0,
        top: 0,
        left: 0,
    };
    init_inter_block_params(
        &raw mut inter_pred_params_sr,
        (*pd).width as i32,
        (*pd).height as i32,
        mi_row * MI_SIZE,
        mi_col * MI_SIZE,
        (*pd).subsampling_x,
        (*pd).subsampling_y,
        (*xd).bd,
        is_cur_buf_hbd(xd),
        0,
    );
    inter_pred_params_sr.conv_params = get_conv_params(0, AOM_PLANE_Y, (*xd).bd);
    (*x).block_is_zero_sad = ((*x).content_state_sb.source_sad_nonrd as u32
        == kZeroSad as i32 as u32
        || segfeature_active(
            &raw mut (*cm).seg,
            segment_id as u8,
            SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
        ) != 0) as i32;
    if (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32
        && (*x).force_zeromv_skip_for_blk == 0
        && (*x).content_state_sb.source_sad_nonrd as u32 != kZeroSad as i32 as u32
        && (*x).source_variance == 0 as u32
        && (bsize as i32) < (*(*cm).seq_params).sb_size as i32
        && search_state.use_ref_frame_mask[LAST_FRAME as i32 as usize] != 0
        && search_state.yv12_mb[LAST_FRAME as i32 as usize][0].width == (*cm).width
        && search_state.yv12_mb[LAST_FRAME as i32 as usize][0].height == (*cm).height
    {
        set_block_source_sad(
            cpi,
            x,
            bsize,
            &raw mut *(*(search_state.yv12_mb)
                .as_mut_ptr()
                .offset(LAST_FRAME as i32 as isize))
            .as_mut_ptr()
            .offset(0),
        );
    }
    let mut sb_me_has_been_tested: i32 = 0;
    (*x).sb_me_block = (*x).sb_me_partition;
    if (*x).sb_me_block != 0 {
        if (*(*cm).seq_params).sb_size as i32 == BLOCK_128X128 as i32
            && (bsize as i32) < BLOCK_64X64 as i32
        {
            (*x).sb_me_block = 0;
        } else if (*(*cm).seq_params).sb_size as i32 == BLOCK_64X64 as i32
            && (bsize as i32) < BLOCK_32X32 as i32
        {
            (*x).sb_me_block = 0;
        }
    }
    (*x).min_dist_inter_uv = i64::MAX as i64;
    let mut idx: i32 = 0;
    while idx < num_inter_modes + tot_num_comp_modes {
        if (*rt_sf).skip_compound_based_on_var as i32 != 0
            && idx == num_inter_modes
            && skip_comp_based_on_var((search_state.vars).as_mut_ptr() as *const [u32; 8], bsize)
                as i32
                != 0
        {
            break;
        }
        let mut is_single_pred: i32 = 1;
        let mut this_mode: PREDICTION_MODE = 0;
        if idx == 0 && (*x).force_zeromv_skip_for_blk == 0 {
            if (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32
                && search_state.use_ref_frame_mask[GOLDEN_FRAME as i32 as usize] != 0
            {
                if (*x).color_sensitivity_sb_g[(1 - 1) as usize] as i32 == 1 {
                    (*x).color_sensitivity[(1 - 1) as usize] = 1 as u8;
                }
                if (*x).color_sensitivity_sb_g[(2 - 1) as usize] as i32 == 1 {
                    (*x).color_sensitivity[(2 - 1) as usize] = 1 as u8;
                }
            }
            if search_state.use_ref_frame_mask[LAST_FRAME as i32 as usize] != 0
                && (*x).pred_mv0_sad[LAST_FRAME as i32 as usize] != i32::MAX
            {
                let mut y_sad: i32 = (*x).pred_mv0_sad[LAST_FRAME as i32 as usize];
                if (*x).pred_mv1_sad[LAST_FRAME as i32 as usize] != i32::MAX
                    && abs(
                        search_state.frame_mv[NEARMV as i32 as usize][LAST_FRAME as i32 as usize]
                            .as_mv
                            .col as i32,
                    ) + abs(search_state.frame_mv[NEARMV as i32 as usize]
                        [LAST_FRAME as i32 as usize]
                        .as_mv
                        .row as i32)
                        < abs(search_state.frame_mv[NEARESTMV as i32 as usize]
                            [LAST_FRAME as i32 as usize]
                            .as_mv
                            .col as i32)
                            + abs(search_state.frame_mv[NEARESTMV as i32 as usize]
                                [LAST_FRAME as i32 as usize]
                                .as_mv
                                .row as i32)
                {
                    y_sad = (*x).pred_mv1_sad[LAST_FRAME as i32 as usize];
                }
                set_color_sensitivity(
                    cpi,
                    x,
                    bsize,
                    y_sad,
                    (*x).source_variance,
                    (search_state.yv12_mb[LAST_FRAME as i32 as usize]).as_mut_ptr(),
                );
            }
        }
        if !skip_inter_mode_nonrd(
            cpi,
            x,
            &raw mut search_state,
            &raw mut thresh_sad_pred,
            &raw mut force_mv_inter_layer,
            &raw mut is_single_pred,
            &raw mut this_mode,
            &raw mut last_comp_ref_frame,
            &raw mut ref_frame,
            &raw mut ref_frame2,
            idx,
            svc_mv,
            force_skip_low_temp_var,
            sse_zeromv_norm,
            num_inter_modes,
            segment_id,
            bsize,
            comp_use_zero_zeromv_only,
            check_globalmv,
        ) {
            let mut plane: i32 = 0;
            while plane < MAX_MB_PLANE {
                (*xd).plane[plane as usize].pre[0] =
                    search_state.yv12_mb[ref_frame as usize][plane as usize];
                if is_single_pred == 0 {
                    (*xd).plane[plane as usize].pre[1] =
                        search_state.yv12_mb[ref_frame2 as usize][plane as usize];
                }
                plane += 1;
            }
            (*mi).ref_frame[0] = ref_frame;
            (*mi).ref_frame[1] = ref_frame2;
            set_ref_ptrs(cm, xd, ref_frame, ref_frame2);
            if search_state.use_scaled_ref_frame[ref_frame as usize] {
                (*xd).block_ref_scale_factors[0] = &raw mut sf_no_scale;
            }
            if is_single_pred == 0
                && search_state.use_scaled_ref_frame[ref_frame2 as usize] as i32 != 0
            {
                (*xd).block_ref_scale_factors[1] = &raw mut sf_no_scale;
            }
            if !handle_inter_mode_nonrd(
                cpi,
                x,
                &raw mut search_state,
                ctx,
                &raw mut this_mode_pred,
                tmp_buffer.as_mut_ptr(),
                inter_pred_params_sr,
                &raw mut best_early_term,
                &raw mut sse_zeromv_norm,
                &raw mut check_globalmv,
                idx,
                force_mv_inter_layer,
                is_single_pred,
                gf_temporal_ref,
                use_model_yrd_large,
                filter_search_enabled_blk,
                bsize,
                this_mode,
                filt_select,
                cb_pred_filter_search,
                reuse_inter_pred,
                &raw mut sb_me_has_been_tested,
            ) {
                break;
            }
        }
        idx += 1;
    }
    (*mi).mode = (*best_pickmode).best_mode;
    (*mi).motion_mode = (*best_pickmode).best_motion_mode;
    (*mi).wm_params = (*best_pickmode).wm_params;
    (*mi).num_proj_ref = (*best_pickmode).num_proj_ref as u8;
    (*mi).interp_filters = (*best_pickmode).best_pred_filter;
    (*mi).tx_size = (*best_pickmode).best_tx_size;
    memset(
        ((*mi).inter_tx_size).as_mut_ptr() as *mut core::ffi::c_void,
        (*mi).tx_size as i32,
        ::core::mem::size_of::<[TX_SIZE; 16]>() as usize,
    );
    (*mi).ref_frame[0] = (*best_pickmode).best_ref_frame;
    (*mi).mv[0].as_int = search_state.frame_mv_best[(*best_pickmode).best_mode as usize]
        [(*best_pickmode).best_ref_frame as usize]
        .as_int;
    (*mi).mv[1].as_int = 0 as u32;
    if (*best_pickmode).best_second_ref_frame as i32 > INTRA_FRAME as i32 {
        (*mi).ref_frame[1] = (*best_pickmode).best_second_ref_frame;
        (*mi).mv[1].as_int = search_state.frame_mv_best[(*best_pickmode).best_mode as usize]
            [(*best_pickmode).best_second_ref_frame as usize]
            .as_int;
    }
    (*mi).angle_delta[PLANE_TYPE_Y as i32 as usize] = 0 as i8;
    (*mi).angle_delta[PLANE_TYPE_UV as i32 as usize] = 0 as i8;
    (*mi).filter_intra_mode_info.use_filter_intra = 0 as u8;
    let mut force_palette_test: i32 = 0;
    if (*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32
        && (*x).content_state_sb.source_sad_nonrd as u32 != kZeroSad as i32 as u32
        && bsize as i32 <= BLOCK_16X16 as i32
    {
        let thresh_sse: u32 = (if (*cpi).rc.high_source_sad != 0 {
            15000
        } else {
            100000
        }) as u32;
        let thresh_source_var: u32 = (if (*cpi).rc.high_source_sad != 0 {
            50
        } else {
            200
        }) as u32;
        let best_sse_inter_motion: u32 = (search_state.best_rdc.sse
            >> b_width_log2_lookup[bsize as usize] as i32
                + b_height_log2_lookup[bsize as usize] as i32)
            as u32;
        if best_sse_inter_motion > thresh_sse && (*x).source_variance > thresh_source_var {
            force_palette_test = 1;
        }
    }
    let inter_forced_on_segment: i32 = (segfeature_active(
        seg,
        segment_id as u8,
        SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
    ) != 0
        && get_segdata(
            seg,
            segment_id as i32,
            SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
        ) != INTRA_FRAME as i32) as i32;
    let mut best_intra_sad_norm: u32 = u32::MAX;
    if (*x).force_zeromv_skip_for_blk == 0 && inter_forced_on_segment == 0 {
        av1_estimate_intra_mode(
            cpi,
            x,
            bsize,
            best_early_term,
            search_state.ref_costs_single[INTRA_FRAME as i32 as usize],
            reuse_inter_pred,
            &raw mut orig_dst,
            tmp_buffer.as_mut_ptr(),
            &raw mut this_mode_pred,
            &raw mut search_state.best_rdc,
            best_pickmode,
            &raw mut best_intra_sad_norm,
        );
    }
    let skip_idtx_palette: i32 = (((*x).color_sensitivity[(1 - 1) as usize] as i32 != 0
        || (*x).color_sensitivity[(2 - 1) as usize] as i32 != 0)
        && (*x).content_state_sb.source_sad_nonrd as u32 != kZeroSad as i32 as u32
        && (*cpi).rc.high_source_sad == 0
        && ((*cpi).rc.high_motion_content_screen_rtc != 0
            || (*cpi).rc.frame_source_sad < 1000 as u64)) as i32;
    let try_palette: bool = enable_palette(
        cpi,
        is_mode_intra((*best_pickmode).best_mode) != 0,
        bsize,
        (*x).source_variance,
        (*x).force_zeromv_skip_for_blk,
        skip_idtx_palette,
        force_palette_test,
        best_intra_sad_norm,
    );
    if try_palette as i32 != 0 && prune_palette_testing_inter(cpi, (*x).source_variance) as i32 != 0
    {
        (*x).color_palette_thresh = if (*cpi).sf.rt_sf.prune_palette_search_nonrd > 2 {
            20
        } else {
            32
        };
    }
    if inter_forced_on_segment == 0 {
        handle_screen_content_mode_nonrd(
            cpi,
            x,
            &raw mut search_state,
            this_mode_pred,
            ctx,
            tmp_buffer.as_mut_ptr(),
            &raw mut orig_dst,
            skip_idtx_palette,
            try_palette as i32,
            bsize,
            reuse_inter_pred,
            mi_col,
            mi_row,
        );
    }
    (*pd).dst = orig_dst;
    if try_palette {
        (*mi).palette_mode_info = (*best_pickmode).pmi;
    }
    (*mi).mode = (*best_pickmode).best_mode;
    (*mi).ref_frame[0] = (*best_pickmode).best_ref_frame;
    (*mi).ref_frame[1] = (*best_pickmode).best_second_ref_frame;
    if is_lossless_requested(&raw mut (*cpi).oxcf.rc_cfg) != 0 {
        (*txfm_info).skip_txfm = 0 as u8;
    } else {
        (*txfm_info).skip_txfm = (*best_pickmode).best_mode_skip_txfm;
    }
    if has_second_ref(mi) != 0 {
        (*mi).set_comp_group_idx(0 as u8 as u8);
        (*mi).set_compound_idx(1 as u8 as u8);
        (*mi).interinter_comp.type_0 = COMPOUND_AVERAGE as i32 as COMPOUND_TYPE;
    }
    if is_inter_block(mi) == 0 {
        (*mi).interp_filters = av1_broadcast_interp_filter(SWITCHABLE_FILTERS);
    } else if search_state.use_scaled_ref_frame[(*best_pickmode).best_ref_frame as usize] as i32
        != 0
        || has_second_ref(mi) != 0
            && search_state.use_scaled_ref_frame[(*best_pickmode).best_second_ref_frame as usize]
                as i32
                != 0
    {
        (*x).reuse_inter_pred = 0 != 0;
    }
    if reuse_inter_pred != 0 && !((*best_pickmode).best_pred).is_null() {
        let best_pred: *mut PRED_BUFFER = (*best_pickmode).best_pred;
        if (*best_pred).data != orig_dst.buf && is_inter_mode((*mi).mode) != 0 {
            aom_convolve_copy_c(
                (*best_pred).data,
                (*best_pred).stride as isize,
                (*pd).dst.buf,
                (*pd).dst.stride as isize,
                bw,
                bh,
            );
        }
    }
    if (*cpi).sf.inter_sf.adaptive_rd_thresh != 0 && has_second_ref(mi) == 0 {
        let best_mode_idx: THR_MODES =
            mode_idx[(*best_pickmode).best_ref_frame as usize][mode_offset((*mi).mode) as usize];
        if (*best_pickmode).best_ref_frame as i32 == INTRA_FRAME as i32 {
            let intra_modes: i32 = (::core::mem::size_of::<[PREDICTION_MODE; 4]>() as usize)
                .wrapping_div(::core::mem::size_of::<PREDICTION_MODE>() as usize)
                as i32;
            let mut mode_index: i32 = 0;
            while mode_index < intra_modes {
                update_thresh_freq_fact(
                    cpi,
                    x,
                    bsize,
                    INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                    best_mode_idx,
                    intra_mode_list[mode_index as usize],
                );
                mode_index += 1;
            }
        } else {
            let mut this_mode_0: PREDICTION_MODE = 0;
            this_mode_0 = NEARESTMV as i32 as PREDICTION_MODE;
            while this_mode_0 as i32 <= NEWMV as i32 {
                update_thresh_freq_fact(
                    cpi,
                    x,
                    bsize,
                    (*best_pickmode).best_ref_frame,
                    best_mode_idx,
                    this_mode_0,
                );
                this_mode_0 = this_mode_0.wrapping_add(1);
            }
        }
    }
    store_coding_context_nonrd(x, ctx);
    *rd_cost = search_state.best_rdc;
    (*mi).num_proj_ref = 0 as u8;
    if warped_motion_update_num_proj_ref(cpi, mi) != 0 {
        let mut pts: [i32; 16] = [0; 16];
        let mut pts_inref: [i32; 16] = [0; 16];
        (*mi).num_proj_ref = av1_findSamples(cm, xd, pts.as_mut_ptr(), pts_inref.as_mut_ptr());
    }
    set_ref_ptrs(cm, xd, (*mi).ref_frame[0], (*mi).ref_frame[1]);
}
