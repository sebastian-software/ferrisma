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

// Ported from upstream/aom/av1/encoder/rdopt.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::aom_convolve::{aom_convolve_copy_c, aom_highbd_convolve_copy_c};
use crate::aom_dsp::aom_dsp_rtcd::{aom_highbd_sse, aom_sse};
use crate::aom_dsp::variance::{
    aom_calc_variance_stat_c, aom_highbd_calc_variance_stat_c, aom_highbd_sse_odd_size,
    aom_sse_odd_size,
};
use crate::av1::common::av1_rtcd::av1_nn_predict;
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::mvref_common::{av1_findSamples, av1_find_mv_refs, av1_selectSamples};
use crate::av1::common::pred_common::{
    av1_get_comp_reference_type_context, av1_get_intra_inter_context, av1_get_palette_cache,
    av1_get_pred_context_comp_bwdref_p, av1_get_pred_context_comp_bwdref_p1,
    av1_get_pred_context_comp_ref_p, av1_get_pred_context_comp_ref_p1,
    av1_get_pred_context_comp_ref_p2, av1_get_pred_context_single_ref_p1,
    av1_get_pred_context_single_ref_p2, av1_get_pred_context_single_ref_p3,
    av1_get_pred_context_single_ref_p4, av1_get_pred_context_single_ref_p5,
    av1_get_pred_context_single_ref_p6, av1_get_pred_context_uni_comp_ref_p,
    av1_get_pred_context_uni_comp_ref_p1, av1_get_pred_context_uni_comp_ref_p2,
    av1_get_reference_mode_context,
};
use crate::av1::common::quant_common::av1_ac_quant_QTX;
use crate::av1::common::reconinter::{
    av1_build_obmc_inter_prediction, av1_count_overlappable_neighbors, av1_get_obmc_mask,
    av1_setup_dst_planes, av1_wedge_params_lookup,
};
use crate::av1::common::warped_motion::av1_find_projection;
use crate::av1::encoder::compound_type::{av1_compound_type_rd, av1_handle_inter_intra_mode};
use crate::av1::encoder::encodemb::av1_subtract_plane;
use crate::av1::encoder::encodemv::{
    av1_find_best_ref_mvs_from_stack, av1_get_ref_mv, av1_get_ref_mv_from_stack,
};
use crate::av1::encoder::interp_search::av1_interpolation_filter_search;
use crate::av1::encoder::intra_mode_search::{
    av1_handle_intra_y_mode, av1_rd_pick_intra_sbuv_mode, av1_rd_pick_intra_sby_mode,
    av1_search_intra_uv_modes_in_interframe, av1_search_palette_mode, set_y_mode_and_delta_angle,
};
use crate::av1::encoder::mcomp::{
    av1_full_pixel_search, av1_init_motion_compensation, av1_intrabc_hash_search,
    av1_make_default_fullpel_ms_params, av1_make_default_subpel_ms_params, av1_mv_bit_cost,
    av1_refine_warped_mv, av1_set_ms_to_intra_mode, av1_set_mv_search_range,
};
use crate::av1::encoder::motion_search_facade::av1_single_motion_search;
use crate::av1::encoder::palette::{av1_palette_color_cost_uv, av1_restore_uv_color_map};
use crate::av1::encoder::rd::{
    av1_get_scaled_ref_frame, av1_get_switchable_rate, av1_model_rd_curvfit,
    av1_model_rd_from_var_lapndz, av1_mv_pred, av1_setup_pred_block, av1_update_rd_thresh_fact,
};
use crate::av1::encoder::reconinter_enc::{
    av1_build_obmc_inter_predictors_sb, av1_build_prediction_by_above_preds,
    av1_build_prediction_by_left_preds, av1_enc_build_inter_predictor,
    av1_enc_build_inter_predictor_y,
};
use crate::av1::encoder::tokenize::av1_cost_color_map;
use crate::av1::encoder::tpl_model::{av1_tpl_ptr_pos, av1_tpl_stats_ready};
use crate::av1::encoder::tx_search::{
    av1_pick_recursive_tx_size_type_yrd, av1_pick_uniform_tx_size_type_yrd, av1_pixel_diff_dist,
    av1_txfm_search, av1_txfm_uvrd,
};
use crate::av1::encoder::types::*;
use crate::av1::encoder::var_based_part::{
    av1_get_force_skip_low_temp_var, av1_get_force_skip_low_temp_var_small_sb,
};
use crate::platform::libm::{fabs, log2, qsort, round, sqrt, sqrtf};
use crate::types::*;
use libc::{abs, memcpy, memmove, memset};

pub const INTER_SINGLE_ALL: u32 = 122880;
pub const INTER_NEAREST_NEAR_ZERO: u32 = 16703488;
pub const IBC_MOTION_LEFT: IntrabcMotionDirection = 1;
pub const IBC_MOTION_ABOVE: IntrabcMotionDirection = 0;
pub type IntrabcMotionDirection = u32;
pub const IBC_MOTION_DIRECTIONS: IntrabcMotionDirection = 2;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct InterModeSearchState {
    pub best_rd: i64,
    pub best_skip_rd: [i64; 2],
    pub best_mbmode: MB_MODE_INFO,
    pub best_rate_y: i32,
    pub best_rate_uv: i32,
    pub best_mode_skippable: i32,
    pub best_skip2: i32,
    pub best_mode_index: THR_MODES,
    pub num_available_refs: i32,
    pub dist_refs: [i64; 8],
    pub dist_order_refs: [i32; 8],
    pub mode_threshold: [i64; 169],
    pub best_intra_rd: i64,
    pub best_pred_sse: u32,
    pub best_pred_rd: [i64; 3],
    pub single_newmv: [[int_mv; 8]; 3],
    pub single_newmv_rate: [[i32; 8]; 3],
    pub single_newmv_valid: [[i32; 8]; 3],
    pub modelled_rd: [[[i64; 8]; 3]; 25],
    pub simple_rd: [[[i64; 8]; 3]; 25],
    pub best_single_rd: [i64; 8],
    pub best_single_mode: [PREDICTION_MODE; 8],
    pub single_state: [[[SingleInterModeState; 4]; 4]; 2],
    pub single_state_cnt: [[i32; 4]; 2],
    pub single_state_modelled: [[[SingleInterModeState; 4]; 4]; 2],
    pub single_state_modelled_cnt: [[i32; 4]; 2],
    pub single_rd_order: [[[MV_REFERENCE_FRAME; 4]; 4]; 2],
    pub intra_search_state: IntraModeSearchState,
    pub best_y_rdcost: RD_STATS,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SingleInterModeState {
    pub rd: i64,
    pub ref_frame: MV_REFERENCE_FRAME,
    pub valid: i32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct InterModeSFArgs {
    pub skip_motion_mode: *mut i32,
    pub mode_skip_mask: *mut mode_skip_mask_t,
    pub search_state: *mut InterModeSearchState,
    pub skip_ref_frame_mask: i32,
    pub reach_first_comp_mode: i32,
    pub mode_thresh_mul_fact: i32,
    pub num_single_modes_processed: i32,
    pub prune_cpd_using_sr_stats_ready: i32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct mode_skip_mask_t {
    pub pred_modes: [u32; 8],
    pub ref_combo: [[bool; 9]; 8],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct motion_mode_best_st_candidate {
    pub motion_mode_cand: [motion_mode_candidate; 10],
    pub num_motion_mode_cand: i32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct motion_mode_candidate {
    pub mbmi: MB_MODE_INFO,
    pub rate_mv: i32,
    pub rate2_nocoeff: i32,
    pub skip_motion_mode: i32,
    pub rd_cost: i64,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct PruneInfoFromTpl {
    pub best_inter_cost: i64,
    pub ref_inter_cost: [i64; 7],
}
pub const REF_SET_REALTIME: REF_SET = 2;
pub type REF_SET = u32;
pub const REF_SET_REDUCED: REF_SET = 1;
pub const REF_SET_FULL: REF_SET = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct calc_target_weighted_pred_ctxt {
    pub obmc_buffer: *const OBMCBuffer,
    pub tmp: *const u8,
    pub tmp_stride: i32,
    pub overlap: i32,
}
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
static mi_size_high_log2: [u8; 22] = [
    0, 1, 0, 1, 2, 1, 2, 3, 2, 3, 4, 3, 4, 5, 4, 5, 2, 0, 3, 1, 4, 2,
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
static size_group_lookup: [u8; 22] = [
    0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 0, 0, 1, 1, 2, 2,
];
static num_pels_log2_lookup: [u8; 22] = [
    4, 5, 5, 6, 7, 7, 8, 9, 9, 10, 11, 11, 12, 13, 13, 14, 6, 6, 8, 8, 10, 10,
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
static sub_tx_size_map: [TX_SIZE; 19] = [
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_4X4 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_8X8 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_16X16 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_32X32 as i32 as TX_SIZE,
    TX_4X8 as i32 as TX_SIZE,
    TX_8X4 as i32 as TX_SIZE,
    TX_8X16 as i32 as TX_SIZE,
    TX_16X8 as i32 as TX_SIZE,
    TX_16X32 as i32 as TX_SIZE,
    TX_32X16 as i32 as TX_SIZE,
];
static tx_size_wide: [i32; 19] = [
    4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64,
];
static tx_size_high: [i32; 19] = [
    4, 8, 16, 32, 64, 8, 4, 16, 8, 32, 16, 64, 32, 16, 4, 32, 8, 64, 16,
];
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
unsafe extern "C-unwind" fn get_unsigned_bits(num_values: u32) -> i32 {
    return if num_values > 0 as u32 {
        get_msb(num_values) + 1
    } else {
        0
    };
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
extern "C-unwind" fn av1_unswitchable_filter(filter: InterpFilter) -> InterpFilter {
    return (if filter as i32 == SWITCHABLE as i32 {
        EIGHTTAP_REGULAR as i32
    } else {
        filter as i32
    }) as InterpFilter;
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
extern "C-unwind" fn have_newmv_in_inter_mode(mode: PREDICTION_MODE) -> i32 {
    return (mode as i32 == NEWMV as i32
        || mode as i32 == NEW_NEWMV as i32
        || mode as i32 == NEAREST_NEWMV as i32
        || mode as i32 == NEW_NEARESTMV as i32
        || mode as i32 == NEAR_NEWMV as i32
        || mode as i32 == NEW_NEARMV as i32) as i32;
}
#[inline]
extern "C-unwind" fn is_masked_compound_type(type_0: COMPOUND_TYPE) -> i32 {
    return (type_0 as i32 == COMPOUND_WEDGE as i32 || type_0 as i32 == COMPOUND_DIFFWTD as i32)
        as i32;
}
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
#[inline]
unsafe extern "C-unwind" fn is_cur_buf_hbd(xd: *const MACROBLOCKD) -> i32 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        1
    } else {
        0
    };
}
#[inline]
unsafe extern "C-unwind" fn get_buf_by_bd(xd: *const MACROBLOCKD, buf16: *mut u8) -> *mut u8 {
    return if (*(*xd).cur_buf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        (buf16 as usize >> 1) as *mut u8
    } else {
        buf16
    };
}
#[inline]
extern "C-unwind" fn block_signals_txsize(bsize: BLOCK_SIZE) -> i32 {
    return (bsize as i32 > BLOCK_4X4 as i32) as i32;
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
unsafe extern "C-unwind" fn bsize_to_tx_size_cat(bsize: BLOCK_SIZE) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1350 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"bsize_to_tx_size_cat\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    static bsize_to_tx_size_depth_table: [u8; 22] = [
        0 as u8, 1 as u8, 1 as u8, 1 as u8, 2 as u8, 2 as u8, 2 as u8, 3 as u8, 3 as u8, 3 as u8,
        4 as u8, 4 as u8, 4 as u8, 4 as u8, 4 as u8, 4 as u8, 2 as u8, 2 as u8, 3 as u8, 3 as u8,
        4 as u8, 4 as u8,
    ];
    let depth: i32 = bsize_to_tx_size_depth_table[bsize as usize] as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(depth <= TX_SIZES as i32 - (TX_4X4 as i32 + 1)) {
        crate::platform::ferrisma_assert_fail(
            b"depth <= MAX_TX_CATS\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1355 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"bsize_to_tx_size_cat\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return depth - 1;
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
#[inline]
unsafe extern "C-unwind" fn av1_get_tx_size(plane: i32, xd: *const MACROBLOCKD) -> TX_SIZE {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    if (*xd).lossless[(*mbmi).segment_id() as usize] != 0 {
        return TX_4X4 as i32 as TX_SIZE;
    }
    if plane == 0 {
        return (*mbmi).tx_size;
    }
    let pd: *const MACROBLOCKD_PLANE =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const MACROBLOCKD_PLANE;
    return av1_get_max_uv_txsize((*mbmi).bsize, (*pd).subsampling_x, (*pd).subsampling_y);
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
static max_neighbor_obmc: [i32; 6] = [0, 1, 2, 3, 4, 4];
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
unsafe extern "C-unwind" fn is_neighbor_overlappable(mbmi: *const MB_MODE_INFO) -> i32 {
    return is_inter_block(mbmi);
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
unsafe extern "C-unwind" fn av1_get_block_dimensions(
    bsize: BLOCK_SIZE,
    plane: i32,
    xd: *const MACROBLOCKD,
    width: *mut i32,
    height: *mut i32,
    rows_within_bounds: *mut i32,
    cols_within_bounds: *mut i32,
) {
    let block_height: i32 = block_size_high[bsize as usize] as i32;
    let block_width: i32 = block_size_wide[bsize as usize] as i32;
    let block_rows: i32 = if (*xd).mb_to_bottom_edge >= 0 {
        block_height
    } else {
        ((*xd).mb_to_bottom_edge >> 3) + block_height
    };
    let block_cols: i32 = if (*xd).mb_to_right_edge >= 0 {
        block_width
    } else {
        ((*xd).mb_to_right_edge >> 3) + block_width
    };
    let pd: *const macroblockd_plane =
        &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
    if cfg!(debug_assertions) as i32 != 0
        && !(!(plane == PLANE_TYPE_Y as i32) || (*pd).subsampling_x == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(plane == PLANE_TYPE_Y, pd->subsampling_x == 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1531 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(!(plane == PLANE_TYPE_Y as i32) || (*pd).subsampling_y == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(plane == PLANE_TYPE_Y, pd->subsampling_y == 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1532 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(block_width >= block_cols) {
        crate::platform::ferrisma_assert_fail(
            b"block_width >= block_cols\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1533 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(block_height >= block_rows) {
        crate::platform::ferrisma_assert_fail(
            b"block_height >= block_rows\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
            1534 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_get_block_dimensions\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let plane_block_width: i32 = block_width >> (*pd).subsampling_x;
    let plane_block_height: i32 = block_height >> (*pd).subsampling_y;
    let is_chroma_sub8_x: i32 = (plane > 0 && plane_block_width < 4) as i32;
    let is_chroma_sub8_y: i32 = (plane > 0 && plane_block_height < 4) as i32;
    if !width.is_null() {
        *width = plane_block_width + 2 * is_chroma_sub8_x;
        if cfg!(debug_assertions) as i32 != 0 && !(*width >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*width >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1542 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if !height.is_null() {
        *height = plane_block_height + 2 * is_chroma_sub8_y;
        if cfg!(debug_assertions) as i32 != 0 && !(*height >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*height >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1546 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if !rows_within_bounds.is_null() {
        *rows_within_bounds = (block_rows >> (*pd).subsampling_y) + 2 * is_chroma_sub8_y;
        if cfg!(debug_assertions) as i32 != 0 && !(*rows_within_bounds >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*rows_within_bounds >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1551 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if !cols_within_bounds.is_null() {
        *cols_within_bounds = (block_cols >> (*pd).subsampling_x) + 2 * is_chroma_sub8_x;
        if cfg!(debug_assertions) as i32 != 0 && !(*cols_within_bounds >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"*cols_within_bounds >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/blockd.h\0" as *const u8 as *const core::ffi::c_char,
                1556 as u32,
                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                    *b"av1_get_block_dimensions\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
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
unsafe extern "C-unwind" fn set_txfm_ctx(txfm_ctx: *mut TXFM_CONTEXT, txs: u8, len: i32) {
    let mut i: i32 = 0;
    i = 0;
    while i < len {
        *txfm_ctx.offset(i as isize) = txs as TXFM_CONTEXT;
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn set_txfm_ctxs(
    tx_size: TX_SIZE,
    n4_w: i32,
    n4_h: i32,
    skip: i32,
    xd: *const MACROBLOCKD,
) {
    let mut bw: u8 = tx_size_wide[tx_size as usize] as u8;
    let mut bh: u8 = tx_size_high[tx_size as usize] as u8;
    if skip != 0 {
        bw = (n4_w * MI_SIZE) as u8;
        bh = (n4_h * MI_SIZE) as u8;
    }
    set_txfm_ctx((*xd).above_txfm_context, bw, n4_w);
    set_txfm_ctx((*xd).left_txfm_context, bh, n4_h);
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
static mut ref_frame_map: [[MV_REFERENCE_FRAME; 2]; 21] = [
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
];
#[inline]
unsafe extern "C-unwind" fn av1_set_ref_frame(
    rf: *mut MV_REFERENCE_FRAME,
    ref_frame_type: MV_REFERENCE_FRAME,
) {
    if ref_frame_type as i32 >= REF_FRAMES as i32 {
        *rf.offset(0) = ref_frame_map[(ref_frame_type as i32 - REF_FRAMES as i32) as usize][0];
        *rf.offset(1) = ref_frame_map[(ref_frame_type as i32 - REF_FRAMES as i32) as usize][1];
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(ref_frame_type as i32 > NONE_FRAME as i32) {
            crate::platform::ferrisma_assert_fail(
                b"ref_frame_type > NONE_FRAME\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/mvref_common.h\0" as *const u8
                    as *const core::ffi::c_char,
                158 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"av1_set_ref_frame\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        *rf.offset(0) = ref_frame_type;
        *rf.offset(1) = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
    };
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
        let fresh0 = &raw mut *ref_counts.offset((*above_mbmi).ref_frame[0] as isize);
        *fresh0 = (*fresh0).wrapping_add(1);
        if has_second_ref(above_mbmi) != 0 {
            let fresh1 = &raw mut *ref_counts.offset((*above_mbmi).ref_frame[1] as isize);
            *fresh1 = (*fresh1).wrapping_add(1);
        }
    }
    if left_in_image != 0 && is_inter_block(left_mbmi) != 0 {
        let fresh2 = &raw mut *ref_counts.offset((*left_mbmi).ref_frame[0] as isize);
        *fresh2 = (*fresh2).wrapping_add(1);
        if has_second_ref(left_mbmi) != 0 {
            let fresh3 = &raw mut *ref_counts.offset((*left_mbmi).ref_frame[1] as isize);
            *fresh3 = (*fresh3).wrapping_add(1);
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
unsafe extern "C-unwind" fn foreach_overlappable_nb_above(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    nb_max: i32,
    fun: overlappable_nb_visitor_t,
    fun_ctxt: *mut core::ffi::c_void,
) {
    if !(*xd).up_available {
        return;
    }
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut nb_count: i32 = 0;
    let mi_col: i32 = (*xd).mi_col;
    let prev_row_mi: *mut *mut MB_MODE_INFO = ((*xd).mi)
        .offset(-(mi_col as isize))
        .offset(-((1 * (*xd).mi_stride) as isize));
    let end_col: i32 = if (mi_col + (*xd).width as i32) < (*cm).mi_params.mi_cols {
        mi_col + (*xd).width as i32
    } else {
        (*cm).mi_params.mi_cols
    };
    let mut mi_step: u8 = 0;
    let mut above_mi_col: i32 = mi_col;
    while above_mi_col < end_col && nb_count < nb_max {
        let mut above_mi: *mut *mut MB_MODE_INFO = prev_row_mi.offset(above_mi_col as isize);
        mi_step = (if (mi_size_wide[(**above_mi.offset(0)).bsize as usize] as i32)
            < mi_size_wide[BLOCK_64X64 as i32 as usize] as i32
        {
            mi_size_wide[(**above_mi.offset(0)).bsize as usize] as i32
        } else {
            mi_size_wide[BLOCK_64X64 as i32 as usize] as i32
        }) as u8;
        if mi_step as i32 == 1 {
            above_mi_col &= !(1);
            above_mi = prev_row_mi.offset(above_mi_col as isize).offset(1);
            mi_step = 2 as u8;
        }
        if is_neighbor_overlappable(*above_mi) != 0 {
            nb_count += 1;
            fun.expect("non-null function pointer")(
                xd,
                0,
                above_mi_col - mi_col,
                (if ((*xd).width as i32) < mi_step as i32 {
                    (*xd).width as i32
                } else {
                    mi_step as i32
                }) as u8,
                0,
                *above_mi,
                fun_ctxt,
                num_planes,
            );
        }
        above_mi_col += mi_step as i32;
    }
}
#[inline]
unsafe extern "C-unwind" fn foreach_overlappable_nb_left(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    nb_max: i32,
    fun: overlappable_nb_visitor_t,
    fun_ctxt: *mut core::ffi::c_void,
) {
    if !(*xd).left_available {
        return;
    }
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut nb_count: i32 = 0;
    let mi_row: i32 = (*xd).mi_row;
    let prev_col_mi: *mut *mut MB_MODE_INFO = ((*xd).mi)
        .offset(-(1 as isize))
        .offset(-((mi_row * (*xd).mi_stride) as isize));
    let end_row: i32 = if (mi_row + (*xd).height as i32) < (*cm).mi_params.mi_rows {
        mi_row + (*xd).height as i32
    } else {
        (*cm).mi_params.mi_rows
    };
    let mut mi_step: u8 = 0;
    let mut left_mi_row: i32 = mi_row;
    while left_mi_row < end_row && nb_count < nb_max {
        let mut left_mi: *mut *mut MB_MODE_INFO =
            prev_col_mi.offset((left_mi_row * (*xd).mi_stride) as isize);
        mi_step = (if (mi_size_high[(**left_mi.offset(0)).bsize as usize] as i32)
            < mi_size_high[BLOCK_64X64 as i32 as usize] as i32
        {
            mi_size_high[(**left_mi.offset(0)).bsize as usize] as i32
        } else {
            mi_size_high[BLOCK_64X64 as i32 as usize] as i32
        }) as u8;
        if mi_step as i32 == 1 {
            left_mi_row &= !(1);
            left_mi = prev_col_mi.offset(((left_mi_row + 1) * (*xd).mi_stride) as isize);
            mi_step = 2 as u8;
        }
        if is_neighbor_overlappable(*left_mi) != 0 {
            nb_count += 1;
            fun.expect("non-null function pointer")(
                xd,
                left_mi_row - mi_row,
                0,
                (if ((*xd).height as i32) < mi_step as i32 {
                    (*xd).height as i32
                } else {
                    mi_step as i32
                }) as u8,
                1,
                *left_mi,
                fun_ctxt,
                num_planes,
            );
        }
        left_mi_row += mi_step as i32;
    }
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
unsafe extern "C-unwind" fn get_tx_size_context(xd: *const MACROBLOCKD) -> i32 {
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let above_mbmi: *const MB_MODE_INFO = (*xd).above_mbmi;
    let left_mbmi: *const MB_MODE_INFO = (*xd).left_mbmi;
    let max_tx_size: TX_SIZE = max_txsize_rect_lookup[(*mbmi).bsize as usize];
    let max_tx_wide: i32 = tx_size_wide[max_tx_size as usize];
    let max_tx_high: i32 = tx_size_high[max_tx_size as usize];
    let has_above: i32 = (*xd).up_available as i32;
    let has_left: i32 = (*xd).left_available as i32;
    let mut above: i32 = (*((*xd).above_txfm_context).offset(0) as i32 >= max_tx_wide) as i32;
    let mut left: i32 = (*((*xd).left_txfm_context).offset(0) as i32 >= max_tx_high) as i32;
    if has_above != 0 {
        if is_inter_block(above_mbmi) != 0 {
            above = (block_size_wide[(*above_mbmi).bsize as usize] as i32 >= max_tx_wide) as i32;
        }
    }
    if has_left != 0 {
        if is_inter_block(left_mbmi) != 0 {
            left = (block_size_high[(*left_mbmi).bsize as usize] as i32 >= max_tx_high) as i32;
        }
    }
    if has_above != 0 && has_left != 0 {
        return above + left;
    } else if has_above != 0 {
        return above;
    } else if has_left != 0 {
        return left;
    } else {
        return 0;
    };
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
unsafe extern "C-unwind" fn zero_winner_mode_stats(
    bsize: BLOCK_SIZE,
    n_stats: i32,
    stats: *mut WinnerModeStats,
) {
    if stats.is_null() {
        return;
    }
    let block_height: i32 = block_size_high[bsize as usize] as i32;
    let block_width: i32 = block_size_wide[bsize as usize] as i32;
    let mut i: i32 = 0;
    while i < n_stats {
        let stat: *mut WinnerModeStats = &raw mut *stats.offset(i as isize) as *mut WinnerModeStats;
        memset(
            &raw mut (*stat).mbmi as *mut MB_MODE_INFO as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<MB_MODE_INFO>() as usize,
        );
        memset(
            &raw mut (*stat).rd_cost as *mut RD_STATS as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<RD_STATS>() as usize,
        );
        memset(
            &raw mut (*stat).rd as *mut i64 as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<i64>() as usize,
        );
        memset(
            &raw mut (*stat).rate_y as *mut i32 as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<i32>() as usize,
        );
        memset(
            &raw mut (*stat).rate_uv as *mut i32 as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<i32>() as usize,
        );
        memset(
            &raw mut (*stat).color_index_map as *mut [u8; 16384] as *mut core::ffi::c_void,
            0,
            ((block_width * block_height) as usize)
                .wrapping_mul(::core::mem::size_of::<u8>() as usize),
        );
        memset(
            &raw mut (*stat).mode_index as *mut THR_MODES as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<THR_MODES>() as usize,
        );
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn tx_size_to_depth(tx_size: TX_SIZE, bsize: BLOCK_SIZE) -> i32 {
    let mut ctx_size: TX_SIZE = max_txsize_rect_lookup[bsize as usize];
    let mut depth: i32 = 0;
    while tx_size as i32 != ctx_size as i32 {
        depth += 1;
        ctx_size = sub_tx_size_map[ctx_size as usize];
        if cfg!(debug_assertions) as i32 != 0 && !(depth <= 2) {
            crate::platform::ferrisma_assert_fail(
                b"depth <= MAX_TX_DEPTH\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/block.h\0" as *const u8 as *const core::ffi::c_char,
                1527 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"tx_size_to_depth\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    return depth;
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
unsafe extern "C-unwind" fn av1_calculate_rd_cost(mult: i32, rate: i32, dist: i64) -> i64 {
    if cfg!(debug_assertions) as i32 != 0 && !(mult >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"mult >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rd.h\0" as *const u8 as *const core::ffi::c_char,
            220 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_calculate_rd_cost\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if rate >= 0 {
        return (rate as i64 * mult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + dist * (1 << RDDIV_BITS) as i64;
    }
    return dist * (1 << RDDIV_BITS) as i64
        - (-rate as i64 * mult as i64 + (1 << 9 >> 1) as i64 >> 9);
}
#[inline]
unsafe extern "C-unwind" fn av1_rd_cost_update(mult: i32, rd_cost: *mut RD_STATS) {
    if (*rd_cost).rate < i32::MAX
        && (*rd_cost).dist < i64::MAX as i64
        && (*rd_cost).rdcost < i64::MAX as i64
    {
        (*rd_cost).rdcost = av1_calculate_rd_cost(mult, (*rd_cost).rate, (*rd_cost).dist);
    } else {
        av1_invalid_rd_stats(rd_cost);
    };
}
#[inline]
unsafe extern "C-unwind" fn get_rd_opt_coeff_thresh(
    coeff_opt_threshold: *const [u32; 2],
    txfm_params: *mut TxfmSearchParams,
    enable_winner_mode_for_coeff_opt: i32,
    is_winner_mode: i32,
) {
    if enable_winner_mode_for_coeff_opt == 0 {
        (*txfm_params).coeff_opt_thresholds[0] =
            (*coeff_opt_threshold.offset(DEFAULT_EVAL as i32 as isize))[0] as u32;
        (*txfm_params).coeff_opt_thresholds[1] =
            (*coeff_opt_threshold.offset(DEFAULT_EVAL as i32 as isize))[1] as u32;
        return;
    }
    if is_winner_mode != 0 {
        (*txfm_params).coeff_opt_thresholds[0] =
            (*coeff_opt_threshold.offset(WINNER_MODE_EVAL as i32 as isize))[0] as u32;
        (*txfm_params).coeff_opt_thresholds[1] =
            (*coeff_opt_threshold.offset(WINNER_MODE_EVAL as i32 as isize))[1] as u32;
    } else {
        (*txfm_params).coeff_opt_thresholds[0] =
            (*coeff_opt_threshold.offset(MODE_EVAL as i32 as isize))[0] as u32;
        (*txfm_params).coeff_opt_thresholds[1] =
            (*coeff_opt_threshold.offset(MODE_EVAL as i32 as isize))[1] as u32;
    };
}
#[inline]
unsafe extern "C-unwind" fn reset_mb_rd_record(mb_rd_record: *mut MB_RD_RECORD) {
    if mb_rd_record.is_null() {
        return;
    }
    (*mb_rd_record).index_start = 0;
    (*mb_rd_record).num = (*mb_rd_record).index_start;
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
unsafe extern "C-unwind" fn av1_is_fullmv_in_range(
    mv_limits: *const FullMvLimits,
    mv: FULLPEL_MV,
) -> i32 {
    return (mv.col as i32 >= (*mv_limits).col_min
        && mv.col as i32 <= (*mv_limits).col_max
        && mv.row as i32 >= (*mv_limits).row_min
        && mv.row as i32 <= (*mv_limits).row_max) as i32;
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
unsafe extern "C-unwind" fn convert_length_to_bsize(length: i32) -> BLOCK_SIZE {
    match length {
        64 => return BLOCK_64X64,
        32 => return BLOCK_32X32,
        16 => return BLOCK_16X16,
        8 => return BLOCK_8X8,
        4 => return BLOCK_4X4,
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid block size for tpl model\"\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/tpl_model.h\0" as *const u8
                        as *const core::ffi::c_char,
                    51 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"convert_length_to_bsize\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return BLOCK_16X16;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn frame_is_kf_gf_arf(cpi: *const AV1_COMP) -> i32 {
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let update_type: FRAME_UPDATE_TYPE = (*gf_group).update_type[(*cpi).gf_frame_index as usize];
    return (frame_is_intra_only(&(*cpi).common) != 0
        || update_type as i32 == ARF_UPDATE as i32
        || update_type as i32 == GF_UPDATE as i32) as i32;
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
static av1_ref_frame_flag_list: [u8; 8] = [
    0,
    AOM_LAST_FLAG as i32 as u8,
    AOM_LAST2_FLAG as i32 as u8,
    AOM_LAST3_FLAG as i32 as u8,
    AOM_GOLD_FLAG as i32 as u8,
    AOM_BWD_FLAG as i32 as u8,
    AOM_ALT2_FLAG as i32 as u8,
    AOM_ALT_FLAG as i32 as u8,
];
#[inline]
unsafe extern "C-unwind" fn get_frame_update_type(
    gf_group: *const GF_GROUP,
    gf_frame_index: i32,
) -> FRAME_UPDATE_TYPE {
    return (*gf_group).update_type[gf_frame_index as usize];
}
#[inline]
extern "C-unwind" fn av1_pixels_to_mi(pixels: i32) -> i32 {
    return (pixels + ((1 << 3) - 1) & !((1 << 3) - 1)) >> MI_SIZE_LOG2;
}
static intra_to_mode_idx: [THR_MODES; 13] = [
    THR_DC as i32 as THR_MODES,
    THR_V_PRED as i32 as THR_MODES,
    THR_H_PRED as i32 as THR_MODES,
    THR_D45_PRED as i32 as THR_MODES,
    THR_D135_PRED as i32 as THR_MODES,
    THR_D113_PRED as i32 as THR_MODES,
    THR_D157_PRED as i32 as THR_MODES,
    THR_D203_PRED as i32 as THR_MODES,
    THR_D67_PRED as i32 as THR_MODES,
    THR_SMOOTH as i32 as THR_MODES,
    THR_SMOOTH_V as i32 as THR_MODES,
    THR_SMOOTH_H as i32 as THR_MODES,
    THR_PAETH as i32 as THR_MODES,
];
static single_inter_to_mode_idx: [[THR_MODES; 8]; 4] = [
    [
        THR_INVALID as i32 as THR_MODES,
        THR_NEARESTMV as i32 as THR_MODES,
        THR_NEARESTL2 as i32 as THR_MODES,
        THR_NEARESTL3 as i32 as THR_MODES,
        THR_NEARESTG as i32 as THR_MODES,
        THR_NEARESTB as i32 as THR_MODES,
        THR_NEARESTA2 as i32 as THR_MODES,
        THR_NEARESTA as i32 as THR_MODES,
    ],
    [
        THR_INVALID as i32 as THR_MODES,
        THR_NEARMV as i32 as THR_MODES,
        THR_NEARL2 as i32 as THR_MODES,
        THR_NEARL3 as i32 as THR_MODES,
        THR_NEARG as i32 as THR_MODES,
        THR_NEARB as i32 as THR_MODES,
        THR_NEARA2 as i32 as THR_MODES,
        THR_NEARA as i32 as THR_MODES,
    ],
    [
        THR_INVALID as i32 as THR_MODES,
        THR_GLOBALMV as i32 as THR_MODES,
        THR_GLOBALL2 as i32 as THR_MODES,
        THR_GLOBALL3 as i32 as THR_MODES,
        THR_GLOBALG as i32 as THR_MODES,
        THR_GLOBALB as i32 as THR_MODES,
        THR_GLOBALA2 as i32 as THR_MODES,
        THR_GLOBALA as i32 as THR_MODES,
    ],
    [
        THR_INVALID as i32 as THR_MODES,
        THR_NEWMV as i32 as THR_MODES,
        THR_NEWL2 as i32 as THR_MODES,
        THR_NEWL3 as i32 as THR_MODES,
        THR_NEWG as i32 as THR_MODES,
        THR_NEWB as i32 as THR_MODES,
        THR_NEWA2 as i32 as THR_MODES,
        THR_NEWA as i32 as THR_MODES,
    ],
];
static comp_inter_to_mode_idx: [[[THR_MODES; 8]; 8]; 8] = [
    [
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAREST_NEARESTLL2 as i32 as THR_MODES,
            THR_COMP_NEAREST_NEARESTLL3 as i32 as THR_MODES,
            THR_COMP_NEAREST_NEARESTLG as i32 as THR_MODES,
            THR_COMP_NEAREST_NEARESTLB as i32 as THR_MODES,
            THR_COMP_NEAREST_NEARESTLA2 as i32 as THR_MODES,
            THR_COMP_NEAREST_NEARESTLA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAREST_NEARESTL2B as i32 as THR_MODES,
            THR_COMP_NEAREST_NEARESTL2A2 as i32 as THR_MODES,
            THR_COMP_NEAREST_NEARESTL2A as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAREST_NEARESTL3B as i32 as THR_MODES,
            THR_COMP_NEAREST_NEARESTL3A2 as i32 as THR_MODES,
            THR_COMP_NEAREST_NEARESTL3A as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAREST_NEARESTGB as i32 as THR_MODES,
            THR_COMP_NEAREST_NEARESTGA2 as i32 as THR_MODES,
            THR_COMP_NEAREST_NEARESTGA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAREST_NEARESTBA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
    ],
    [
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAR_NEARLL2 as i32 as THR_MODES,
            THR_COMP_NEAR_NEARLL3 as i32 as THR_MODES,
            THR_COMP_NEAR_NEARLG as i32 as THR_MODES,
            THR_COMP_NEAR_NEARLB as i32 as THR_MODES,
            THR_COMP_NEAR_NEARLA2 as i32 as THR_MODES,
            THR_COMP_NEAR_NEARLA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAR_NEARL2B as i32 as THR_MODES,
            THR_COMP_NEAR_NEARL2A2 as i32 as THR_MODES,
            THR_COMP_NEAR_NEARL2A as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAR_NEARL3B as i32 as THR_MODES,
            THR_COMP_NEAR_NEARL3A2 as i32 as THR_MODES,
            THR_COMP_NEAR_NEARL3A as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAR_NEARGB as i32 as THR_MODES,
            THR_COMP_NEAR_NEARGA2 as i32 as THR_MODES,
            THR_COMP_NEAR_NEARGA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAR_NEARBA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
    ],
    [
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAREST_NEWLL2 as i32 as THR_MODES,
            THR_COMP_NEAREST_NEWLL3 as i32 as THR_MODES,
            THR_COMP_NEAREST_NEWLG as i32 as THR_MODES,
            THR_COMP_NEAREST_NEWLB as i32 as THR_MODES,
            THR_COMP_NEAREST_NEWLA2 as i32 as THR_MODES,
            THR_COMP_NEAREST_NEWLA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAREST_NEWL2B as i32 as THR_MODES,
            THR_COMP_NEAREST_NEWL2A2 as i32 as THR_MODES,
            THR_COMP_NEAREST_NEWL2A as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAREST_NEWL3B as i32 as THR_MODES,
            THR_COMP_NEAREST_NEWL3A2 as i32 as THR_MODES,
            THR_COMP_NEAREST_NEWL3A as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAREST_NEWGB as i32 as THR_MODES,
            THR_COMP_NEAREST_NEWGA2 as i32 as THR_MODES,
            THR_COMP_NEAREST_NEWGA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAREST_NEWBA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
    ],
    [
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEW_NEARESTLL2 as i32 as THR_MODES,
            THR_COMP_NEW_NEARESTLL3 as i32 as THR_MODES,
            THR_COMP_NEW_NEARESTLG as i32 as THR_MODES,
            THR_COMP_NEW_NEARESTLB as i32 as THR_MODES,
            THR_COMP_NEW_NEARESTLA2 as i32 as THR_MODES,
            THR_COMP_NEW_NEARESTLA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEW_NEARESTL2B as i32 as THR_MODES,
            THR_COMP_NEW_NEARESTL2A2 as i32 as THR_MODES,
            THR_COMP_NEW_NEARESTL2A as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEW_NEARESTL3B as i32 as THR_MODES,
            THR_COMP_NEW_NEARESTL3A2 as i32 as THR_MODES,
            THR_COMP_NEW_NEARESTL3A as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEW_NEARESTGB as i32 as THR_MODES,
            THR_COMP_NEW_NEARESTGA2 as i32 as THR_MODES,
            THR_COMP_NEW_NEARESTGA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEW_NEARESTBA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
    ],
    [
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAR_NEWLL2 as i32 as THR_MODES,
            THR_COMP_NEAR_NEWLL3 as i32 as THR_MODES,
            THR_COMP_NEAR_NEWLG as i32 as THR_MODES,
            THR_COMP_NEAR_NEWLB as i32 as THR_MODES,
            THR_COMP_NEAR_NEWLA2 as i32 as THR_MODES,
            THR_COMP_NEAR_NEWLA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAR_NEWL2B as i32 as THR_MODES,
            THR_COMP_NEAR_NEWL2A2 as i32 as THR_MODES,
            THR_COMP_NEAR_NEWL2A as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAR_NEWL3B as i32 as THR_MODES,
            THR_COMP_NEAR_NEWL3A2 as i32 as THR_MODES,
            THR_COMP_NEAR_NEWL3A as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAR_NEWGB as i32 as THR_MODES,
            THR_COMP_NEAR_NEWGA2 as i32 as THR_MODES,
            THR_COMP_NEAR_NEWGA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEAR_NEWBA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
    ],
    [
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEW_NEARLL2 as i32 as THR_MODES,
            THR_COMP_NEW_NEARLL3 as i32 as THR_MODES,
            THR_COMP_NEW_NEARLG as i32 as THR_MODES,
            THR_COMP_NEW_NEARLB as i32 as THR_MODES,
            THR_COMP_NEW_NEARLA2 as i32 as THR_MODES,
            THR_COMP_NEW_NEARLA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEW_NEARL2B as i32 as THR_MODES,
            THR_COMP_NEW_NEARL2A2 as i32 as THR_MODES,
            THR_COMP_NEW_NEARL2A as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEW_NEARL3B as i32 as THR_MODES,
            THR_COMP_NEW_NEARL3A2 as i32 as THR_MODES,
            THR_COMP_NEW_NEARL3A as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEW_NEARGB as i32 as THR_MODES,
            THR_COMP_NEW_NEARGA2 as i32 as THR_MODES,
            THR_COMP_NEW_NEARGA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEW_NEARBA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
    ],
    [
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_GLOBAL_GLOBALLL2 as i32 as THR_MODES,
            THR_COMP_GLOBAL_GLOBALLL3 as i32 as THR_MODES,
            THR_COMP_GLOBAL_GLOBALLG as i32 as THR_MODES,
            THR_COMP_GLOBAL_GLOBALLB as i32 as THR_MODES,
            THR_COMP_GLOBAL_GLOBALLA2 as i32 as THR_MODES,
            THR_COMP_GLOBAL_GLOBALLA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_GLOBAL_GLOBALL2B as i32 as THR_MODES,
            THR_COMP_GLOBAL_GLOBALL2A2 as i32 as THR_MODES,
            THR_COMP_GLOBAL_GLOBALL2A as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_GLOBAL_GLOBALL3B as i32 as THR_MODES,
            THR_COMP_GLOBAL_GLOBALL3A2 as i32 as THR_MODES,
            THR_COMP_GLOBAL_GLOBALL3A as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_GLOBAL_GLOBALGB as i32 as THR_MODES,
            THR_COMP_GLOBAL_GLOBALGA2 as i32 as THR_MODES,
            THR_COMP_GLOBAL_GLOBALGA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_GLOBAL_GLOBALBA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
    ],
    [
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEW_NEWLL2 as i32 as THR_MODES,
            THR_COMP_NEW_NEWLL3 as i32 as THR_MODES,
            THR_COMP_NEW_NEWLG as i32 as THR_MODES,
            THR_COMP_NEW_NEWLB as i32 as THR_MODES,
            THR_COMP_NEW_NEWLA2 as i32 as THR_MODES,
            THR_COMP_NEW_NEWLA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEW_NEWL2B as i32 as THR_MODES,
            THR_COMP_NEW_NEWL2A2 as i32 as THR_MODES,
            THR_COMP_NEW_NEWL2A as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEW_NEWL3B as i32 as THR_MODES,
            THR_COMP_NEW_NEWL3A2 as i32 as THR_MODES,
            THR_COMP_NEW_NEWL3A as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEW_NEWGB as i32 as THR_MODES,
            THR_COMP_NEW_NEWGA2 as i32 as THR_MODES,
            THR_COMP_NEW_NEWGA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_COMP_NEW_NEWBA as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
        [
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
            THR_INVALID as i32 as THR_MODES,
        ],
    ],
];
static av1_mode_defs: [MODE_DEFINITION; 169] = [
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                LAST_FRAME as i32 as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARESTMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAREST_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEW_NEARMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: NEAR_NEWMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: GLOBAL_GLOBALMV as i32 as PREDICTION_MODE,
            ref_frame: [
                BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: DC_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: PAETH_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: SMOOTH_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: SMOOTH_V_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: SMOOTH_H_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: H_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: V_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: D135_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: D203_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: D157_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: D67_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: D113_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
    {
        let init = MODE_DEFINITION {
            mode: D45_PRED as i32 as PREDICTION_MODE,
            ref_frame: [
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ],
        };
        init
    },
];
static winner_mode_count_allowed: [i32; 3] = [1, 2, 3];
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
    let fresh4 = &raw mut *dst_bufs.offset(0);
    *fresh4 = *dst_bufs.offset(1);
    let fresh5 = &raw mut *dst_bufs.offset(1);
    *fresh5 = buf0;
    restore_dst_buf(xd, **dst_bufs.offset(0), num_planes);
}
#[inline]
extern "C-unwind" fn get_rd_thresh_from_best_rd(
    ref_best_rd: i64,
    mul_factor: i32,
    div_factor: i32,
) -> i64 {
    let mut rd_thresh: i64 = ref_best_rd;
    if div_factor != 0 {
        rd_thresh = if ref_best_rd < div_factor as i64 * (i64::MAX as i64 / mul_factor as i64) {
            ref_best_rd / div_factor as i64 * mul_factor as i64
        } else {
            i64::MAX as i64
        };
    }
    return rd_thresh;
}
#[inline]
unsafe extern "C-unwind" fn get_prediction_mode_idx(
    this_mode: PREDICTION_MODE,
    ref_frame: MV_REFERENCE_FRAME,
    second_ref_frame: MV_REFERENCE_FRAME,
) -> THR_MODES {
    if (this_mode as i32) < INTRA_MODE_END as i32 {
        if cfg!(debug_assertions) as i32 != 0 && !(ref_frame as i32 == INTRA_FRAME as i32) {
            crate::platform::ferrisma_assert_fail(
                b"ref_frame == INTRA_FRAME\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8
                    as *const core::ffi::c_char,
                276 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"get_prediction_mode_idx\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !(second_ref_frame as i32 == NONE_FRAME as i32) {
            crate::platform::ferrisma_assert_fail(
                b"second_ref_frame == NONE_FRAME\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8
                    as *const core::ffi::c_char,
                277 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"get_prediction_mode_idx\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return intra_to_mode_idx[(this_mode as i32 - INTRA_MODE_START as i32) as usize];
    }
    if this_mode as i32 >= SINGLE_INTER_MODE_START as i32
        && (this_mode as i32) < SINGLE_INTER_MODE_END as i32
    {
        if cfg!(debug_assertions) as i32 != 0
            && !(ref_frame as i32 > INTRA_FRAME as i32 && ref_frame as i32 <= ALTREF_FRAME as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"(ref_frame > INTRA_FRAME) && (ref_frame <= ALTREF_FRAME)\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8
                    as *const core::ffi::c_char,
                282 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"get_prediction_mode_idx\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return single_inter_to_mode_idx
            [(this_mode as i32 - SINGLE_INTER_MODE_START as i32) as usize][ref_frame as usize];
    }
    if this_mode as i32 >= COMP_INTER_MODE_START as i32
        && (this_mode as i32) < COMP_INTER_MODE_END as i32
        && second_ref_frame as i32 != NONE_FRAME as i32
    {
        if cfg!(debug_assertions) as i32 != 0
            && !(ref_frame as i32 > INTRA_FRAME as i32 && ref_frame as i32 <= ALTREF_FRAME as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"(ref_frame > INTRA_FRAME) && (ref_frame <= ALTREF_FRAME)\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8
                    as *const core::ffi::c_char,
                288 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"get_prediction_mode_idx\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !(second_ref_frame as i32 > INTRA_FRAME as i32
                && second_ref_frame as i32 <= ALTREF_FRAME as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"(second_ref_frame > INTRA_FRAME) && (second_ref_frame <= ALTREF_FRAME)\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8
                    as *const core::ffi::c_char,
                290 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"get_prediction_mode_idx\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return comp_inter_to_mode_idx[(this_mode as i32 - COMP_INTER_MODE_START as i32) as usize]
            [ref_frame as usize][second_ref_frame as usize];
    }
    if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
        crate::platform::ferrisma_assert_fail(
            b"0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8 as *const core::ffi::c_char,
            294 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"get_prediction_mode_idx\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return THR_INVALID as i32 as THR_MODES;
}
#[inline]
extern "C-unwind" fn inter_mode_data_block_idx(bsize: BLOCK_SIZE) -> i32 {
    if bsize as i32 == BLOCK_4X4 as i32
        || bsize as i32 == BLOCK_4X8 as i32
        || bsize as i32 == BLOCK_8X4 as i32
        || bsize as i32 == BLOCK_4X16 as i32
        || bsize as i32 == BLOCK_16X4 as i32
    {
        return -1;
    }
    return 1;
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
#[inline]
extern "C-unwind" fn bsize_to_num_blk(bsize: BLOCK_SIZE) -> i32 {
    let num_blk: i32 = 1 << num_pels_log2_lookup[bsize as usize] as i32 - 2 * MI_SIZE_LOG2;
    return num_blk;
}
#[inline]
unsafe extern "C-unwind" fn check_txfm_eval(
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    best_skip_rd: i64,
    skip_rd: i64,
    level: i32,
    is_luma_only: i32,
) -> i32 {
    let mut eval_txfm: i32 = 1;
    let scale: [i32; 6] = [i32::MAX, 4, 3, 2, 2, 1];
    let qslope: i32 = 2 * (is_luma_only == 0) as i32;
    let level_to_qindex_map: [i32; 6] = [0, 0, 0, 80, 100, 140];
    let mut aggr_factor: i32 = 4;
    if cfg!(debug_assertions) as i32 != 0 && !(level <= 5) {
        crate::platform::ferrisma_assert_fail(
            b"level <= MAX_TX_RD_GATE_LEVEL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8 as *const core::ffi::c_char,
            420 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"check_txfm_eval\0"))
                .as_ptr(),
        );
    } else {
    };
    let pred_qindex_thresh: i32 = level_to_qindex_map[level as usize];
    if is_luma_only == 0 && level <= 2 {
        aggr_factor = 4
            * (if 1 > (255 - (*x).qindex) * qslope + (1 << 8 >> 1) >> 8 {
                1
            } else {
                (255 - (*x).qindex) * qslope + (1 << 8 >> 1) >> 8
            });
    }
    if best_skip_rd
        > ((*x).source_variance << num_pels_log2_lookup[bsize as usize] as i32 + RDDIV_BITS) as i64
        && (*x).qindex >= pred_qindex_thresh
    {
        aggr_factor *= scale[level as usize];
    } else if level <= 1 && is_luma_only == 0 {
        aggr_factor = (aggr_factor >> 2) * 6;
    }
    let luma_mul: [i32; 6] = [i32::MAX, 32, 29, 17, 17, 17];
    let mul_factor: i32 = if is_luma_only != 0 {
        luma_mul[level as usize]
    } else {
        16
    };
    let rd_thresh: i64 = if best_skip_rd == i64::MAX as i64 {
        best_skip_rd
    } else {
        best_skip_rd * aggr_factor as i64 * mul_factor as i64 >> 6
    };
    if skip_rd > rd_thresh {
        eval_txfm = 0;
    }
    return eval_txfm;
}
unsafe extern "C-unwind" fn select_tx_mode(
    cm: *const AV1_COMMON,
    tx_size_search_method: TX_SIZE_SEARCH_METHOD,
) -> TX_MODE {
    if (*cm).features.coded_lossless {
        return ONLY_4X4 as i32 as TX_MODE;
    }
    if tx_size_search_method as i32 == USE_LARGESTALL as i32 {
        return TX_MODE_LARGEST as i32 as TX_MODE;
    } else {
        if cfg!(debug_assertions) as i32 != 0
            && !(tx_size_search_method as i32 == USE_FULL_RD as i32
                || tx_size_search_method as i32 == USE_FAST_RD as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"tx_size_search_method == USE_FULL_RD || tx_size_search_method == USE_FAST_RD\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8
                    as *const core::ffi::c_char,
                458 as u32,
                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"select_tx_mode\0"))
                    .as_ptr(),
            );
        } else {
        };
        return TX_MODE_SELECT as i32 as TX_MODE;
    };
}
#[inline]
unsafe extern "C-unwind" fn bypass_winner_mode_processing(
    x: *const MACROBLOCK,
    sf: *const SPEED_FEATURES,
    use_txfm_skip: i32,
    actual_txfm_skip: i32,
    best_mode: PREDICTION_MODE,
) -> i32 {
    let prune_winner_mode_eval_level: i32 = (*sf).winner_mode_sf.prune_winner_mode_eval_level;
    if prune_winner_mode_eval_level == 1 {
        let src_var_thresh: u32 = (64 - 48 * (*x).qindex / (MAXQ + 1)) as u32;
        if (*x).source_variance < src_var_thresh {
            return 1;
        }
    } else if prune_winner_mode_eval_level == 2 {
        if have_newmv_in_inter_mode(best_mode) == 0 && actual_txfm_skip != 0 {
            return 1;
        }
    } else if prune_winner_mode_eval_level == 3 {
        let is_txfm_skip: i32 = if (*x).qindex > 127 {
            actual_txfm_skip
        } else {
            (actual_txfm_skip != 0 || use_txfm_skip != 0) as i32
        };
        if have_newmv_in_inter_mode(best_mode) == 0 && is_txfm_skip != 0 {
            return 1;
        }
    } else if prune_winner_mode_eval_level >= 4 {
        if (*sf).rd_sf.perform_coeff_opt >= 5 && (*x).qindex <= 70 {
            return 0;
        }
        if use_txfm_skip != 0 || actual_txfm_skip != 0 {
            return 1;
        }
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn is_winner_mode_processing_enabled(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    mbmi: *mut MB_MODE_INFO,
    actual_txfm_skip: i32,
) -> i32 {
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    let best_mode: PREDICTION_MODE = (*mbmi).mode;
    if bypass_winner_mode_processing(x, sf, (*mbmi).skip_txfm as i32, actual_txfm_skip, best_mode)
        != 0
    {
        return 0;
    }
    if is_inter_block(mbmi) != 0 {
        if is_inter_mode(best_mode) != 0
            && (*sf).tx_sf.tx_type_search.fast_inter_tx_type_prob_thresh != i32::MAX
            && !(*cpi).oxcf.txfm_cfg.use_inter_dct_only
        {
            return 1;
        }
    } else if (*sf).tx_sf.tx_type_search.fast_intra_tx_type_search != 0
        && !(*cpi).oxcf.txfm_cfg.use_intra_default_tx_only
        && !(*cpi).oxcf.txfm_cfg.use_intra_dct_only
    {
        return 1;
    }
    if (*sf).winner_mode_sf.enable_winner_mode_for_coeff_opt != 0
        && (*cpi).optimize_seg_arr[(*mbmi).segment_id() as usize] as i32 != NO_TRELLIS_OPT as i32
        && (*cpi).optimize_seg_arr[(*mbmi).segment_id() as usize] as i32
            != FINAL_PASS_TRELLIS_OPT as i32
    {
        return 1;
    }
    if (*sf).winner_mode_sf.enable_winner_mode_for_tx_size_srch != 0 {
        return 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn set_tx_size_search_method(
    cm: *const AV1_COMMON,
    winner_mode_params: *const WinnerModeParams,
    txfm_params: *mut TxfmSearchParams,
    enable_winner_mode_for_tx_size_srch: i32,
    is_winner_mode: i32,
) {
    (*txfm_params).tx_size_search_method =
        (*winner_mode_params).tx_size_search_methods[DEFAULT_EVAL as i32 as usize];
    if enable_winner_mode_for_tx_size_srch != 0 {
        if is_winner_mode != 0 {
            (*txfm_params).tx_size_search_method =
                (*winner_mode_params).tx_size_search_methods[WINNER_MODE_EVAL as i32 as usize];
        } else {
            (*txfm_params).tx_size_search_method =
                (*winner_mode_params).tx_size_search_methods[MODE_EVAL as i32 as usize];
        }
    }
    (*txfm_params).tx_mode_search_type = select_tx_mode(cm, (*txfm_params).tx_size_search_method);
}
#[inline]
unsafe extern "C-unwind" fn set_tx_type_prune(
    sf: *const SPEED_FEATURES,
    txfm_params: *mut TxfmSearchParams,
    winner_mode_tx_type_pruning: i32,
    is_winner_mode: i32,
) {
    (*txfm_params).prune_2d_txfm_mode = (*sf).tx_sf.tx_type_search.prune_2d_txfm_mode as i32;
    if winner_mode_tx_type_pruning == 0 {
        return;
    }
    let prune_mode: [[i32; 2]; 4] = [
        [TX_TYPE_PRUNE_3 as i32, TX_TYPE_PRUNE_0 as i32],
        [TX_TYPE_PRUNE_4 as i32, TX_TYPE_PRUNE_0 as i32],
        [TX_TYPE_PRUNE_5 as i32, TX_TYPE_PRUNE_2 as i32],
        [TX_TYPE_PRUNE_5 as i32, TX_TYPE_PRUNE_3 as i32],
    ];
    (*txfm_params).prune_2d_txfm_mode =
        prune_mode[(winner_mode_tx_type_pruning - 1) as usize][is_winner_mode as usize];
}
#[inline]
unsafe extern "C-unwind" fn set_tx_domain_dist_params(
    winner_mode_params: *const WinnerModeParams,
    txfm_params: *mut TxfmSearchParams,
    enable_winner_mode_for_tx_domain_dist: i32,
    is_winner_mode: i32,
) {
    if (*txfm_params).use_qm_dist_metric != 0 {
        (*txfm_params).use_transform_domain_distortion = 1 as u32;
        (*txfm_params).tx_domain_dist_threshold = 0 as u32;
        return;
    }
    if enable_winner_mode_for_tx_domain_dist == 0 {
        (*txfm_params).use_transform_domain_distortion =
            (*winner_mode_params).use_transform_domain_distortion[DEFAULT_EVAL as i32 as usize];
        (*txfm_params).tx_domain_dist_threshold =
            (*winner_mode_params).tx_domain_dist_threshold[DEFAULT_EVAL as i32 as usize];
        return;
    }
    if is_winner_mode != 0 {
        (*txfm_params).use_transform_domain_distortion =
            (*winner_mode_params).use_transform_domain_distortion[WINNER_MODE_EVAL as i32 as usize];
        (*txfm_params).tx_domain_dist_threshold =
            (*winner_mode_params).tx_domain_dist_threshold[WINNER_MODE_EVAL as i32 as usize];
    } else {
        (*txfm_params).use_transform_domain_distortion =
            (*winner_mode_params).use_transform_domain_distortion[MODE_EVAL as i32 as usize];
        (*txfm_params).tx_domain_dist_threshold =
            (*winner_mode_params).tx_domain_dist_threshold[MODE_EVAL as i32 as usize];
    };
}
#[inline]
unsafe extern "C-unwind" fn set_mode_eval_params(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mode_eval_type: MODE_EVAL_TYPE,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    let winner_mode_params: *const WinnerModeParams = &(*cpi).winner_mode_params;
    let txfm_params: *mut TxfmSearchParams = &raw mut (*x).txfm_search_params;
    (*txfm_params).use_qm_dist_metric =
        ((*cpi).oxcf.tune_cfg.dist_metric as u32 == AOM_DIST_METRIC_QM_PSNR as i32 as u32) as i32;
    match mode_eval_type as i32 {
        0 => {
            (*txfm_params).default_inter_tx_type_prob_thresh = i32::MAX;
            (*txfm_params).use_default_intra_tx_type = 0;
            (*txfm_params).use_derived_intra_tx_type_set = 0;
            (*txfm_params).skip_txfm_level =
                (*winner_mode_params).skip_txfm_level[DEFAULT_EVAL as i32 as usize];
            (*txfm_params).predict_dc_level =
                (*winner_mode_params).predict_dc_level[DEFAULT_EVAL as i32 as usize];
            set_tx_domain_dist_params(winner_mode_params, txfm_params, 0, 0);
            get_rd_opt_coeff_thresh(
                ((*winner_mode_params).coeff_opt_thresholds).as_ptr() as *const [u32; 2],
                txfm_params,
                0,
                0,
            );
            set_tx_size_search_method(cm, winner_mode_params, txfm_params, 0, 0);
            set_tx_type_prune(sf, txfm_params, 0, 0);
        }
        1 => {
            (*txfm_params).use_default_intra_tx_type =
                ((*cpi).sf.tx_sf.tx_type_search.fast_intra_tx_type_search == 2
                    || (*cpi).oxcf.txfm_cfg.use_intra_default_tx_only as i32 != 0)
                    as i32;
            (*txfm_params).use_derived_intra_tx_type_set =
                ((*cpi).sf.tx_sf.tx_type_search.fast_intra_tx_type_search == 1) as i32;
            (*txfm_params).default_inter_tx_type_prob_thresh = (*cpi)
                .sf
                .tx_sf
                .tx_type_search
                .fast_inter_tx_type_prob_thresh;
            (*txfm_params).skip_txfm_level =
                (*winner_mode_params).skip_txfm_level[MODE_EVAL as i32 as usize];
            (*txfm_params).predict_dc_level =
                (*winner_mode_params).predict_dc_level[MODE_EVAL as i32 as usize];
            set_tx_domain_dist_params(
                winner_mode_params,
                txfm_params,
                (*sf)
                    .winner_mode_sf
                    .enable_winner_mode_for_use_tx_domain_dist,
                0,
            );
            get_rd_opt_coeff_thresh(
                ((*winner_mode_params).coeff_opt_thresholds).as_ptr() as *const [u32; 2],
                txfm_params,
                (*sf).winner_mode_sf.enable_winner_mode_for_coeff_opt,
                0,
            );
            set_tx_size_search_method(
                cm,
                winner_mode_params,
                txfm_params,
                (*sf).winner_mode_sf.enable_winner_mode_for_tx_size_srch,
                0,
            );
            set_tx_type_prune(
                sf,
                txfm_params,
                (*sf).tx_sf.tx_type_search.winner_mode_tx_type_pruning,
                0,
            );
        }
        2 => {
            (*txfm_params).default_inter_tx_type_prob_thresh = i32::MAX;
            (*txfm_params).use_default_intra_tx_type = 0;
            (*txfm_params).use_derived_intra_tx_type_set = 0;
            (*txfm_params).skip_txfm_level =
                (*winner_mode_params).skip_txfm_level[WINNER_MODE_EVAL as i32 as usize];
            (*txfm_params).predict_dc_level =
                (*winner_mode_params).predict_dc_level[WINNER_MODE_EVAL as i32 as usize];
            set_tx_domain_dist_params(
                winner_mode_params,
                txfm_params,
                (*sf)
                    .winner_mode_sf
                    .enable_winner_mode_for_use_tx_domain_dist,
                1,
            );
            get_rd_opt_coeff_thresh(
                ((*winner_mode_params).coeff_opt_thresholds).as_ptr() as *const [u32; 2],
                txfm_params,
                (*sf).winner_mode_sf.enable_winner_mode_for_coeff_opt,
                1,
            );
            set_tx_size_search_method(
                cm,
                winner_mode_params,
                txfm_params,
                (*sf).winner_mode_sf.enable_winner_mode_for_tx_size_srch,
                1,
            );
            set_tx_type_prune(
                sf,
                txfm_params,
                (*sf).tx_sf.tx_type_search.winner_mode_tx_type_pruning,
                1,
            );
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8
                        as *const core::ffi::c_char,
                    700 as u32,
                    (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                        *b"set_mode_eval_params\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    if (*txfm_params).mode_eval_type != mode_eval_type as i32 {
        reset_mb_rd_record((*x).txfm_search_info.mb_rd_record);
    }
    (*txfm_params).mode_eval_type = mode_eval_type as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_global_mv_mode_bias(
    cpi: *const AV1_COMP,
    mbmi: *const MB_MODE_INFO,
) -> f32 {
    if (*cpi).sf.inter_sf.bias_gm_mode_rd_scale_pct <= 0.0f32 {
        return 0.0f32;
    }
    if (*cpi).common.features.cur_frame_force_integer_mv {
        return 0.0f32;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !((*mbmi).mode as i32 == GLOBALMV as i32
            || (*mbmi).mode as i32 == GLOBAL_GLOBALMV as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mbmi->mode == GLOBALMV || mbmi->mode == GLOBAL_GLOBALMV\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8 as *const core::ffi::c_char,
            719 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"get_global_mv_mode_bias\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut ref_trans_type: TransformationType =
        (*cpi).common.global_motion[(*mbmi).ref_frame[0] as usize].wmtype;
    if is_global_mv_block(mbmi, ref_trans_type) != 0 {
        return (*cpi).sf.inter_sf.bias_gm_mode_rd_scale_pct / 100.0f32;
    }
    if has_second_ref(mbmi) != 0 {
        ref_trans_type = (*cpi).common.global_motion[(*mbmi).ref_frame[1] as usize].wmtype;
        if is_global_mv_block(mbmi, ref_trans_type) != 0 {
            return (*cpi).sf.inter_sf.bias_gm_mode_rd_scale_pct / 100.0f32;
        }
    }
    return 0.0f32;
}
#[inline]
unsafe extern "C-unwind" fn increase_motion_mode_rate(
    cpi: *const AV1_COMP,
    this_mbmi: *const MB_MODE_INFO,
    rate: i32,
) -> i32 {
    let inter_sf: *const INTER_MODE_SPEED_FEATURES = &(*cpi).sf.inter_sf;
    let mut rd_bias_scale: f64 = 0.0f64;
    if (*this_mbmi).motion_mode as i32 == WARPED_CAUSAL as i32 {
        rd_bias_scale = (*inter_sf).bias_warp_mode_rd_scale_pct as f64 / 100.0f64;
    } else if (*this_mbmi).motion_mode as i32 == OBMC_CAUSAL as i32 {
        rd_bias_scale = (*inter_sf).bias_obmc_mode_rd_scale_pct as f64 / 100.0f64;
    } else if (*this_mbmi).mode as i32 == GLOBALMV as i32
        || (*this_mbmi).mode as i32 == GLOBAL_GLOBALMV as i32
    {
        rd_bias_scale = get_global_mv_mode_bias(cpi, this_mbmi) as f64;
    }
    if rd_bias_scale <= 0.0f64 {
        return rate;
    }
    let mut scaled_rate: i32 = rate;
    scaled_rate += (rd_bias_scale * rate as f64 + 0.5f64) as i32;
    return scaled_rate;
}
#[inline]
unsafe extern "C-unwind" fn store_cfl_required_rdo(
    cm: *const AV1_COMMON,
    x: *const MACROBLOCK,
) -> CFL_ALLOWED_TYPE {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    if (*(*cm).seq_params).monochrome as i32 != 0 || !(*xd).is_chroma_ref {
        return CFL_DISALLOWED as i32 as CFL_ALLOWED_TYPE;
    }
    if !(*xd).is_chroma_ref {
        return CFL_ALLOWED as i32 as CFL_ALLOWED_TYPE;
    }
    return is_cfl_allowed(xd);
}
#[inline]
unsafe extern "C-unwind" fn store_winner_mode_stats(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mbmi: *const MB_MODE_INFO,
    rd_cost: *mut RD_STATS,
    rd_cost_y: *mut RD_STATS,
    rd_cost_uv: *mut RD_STATS,
    mode_index: THR_MODES,
    color_map: *mut u8,
    bsize: BLOCK_SIZE,
    this_rd: i64,
    multi_winner_mode_type: i32,
    txfm_search_done: i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let winner_mode_stats: *mut WinnerModeStats = (*x).winner_mode_stats;
    let mut mode_idx: i32 = 0;
    let is_palette_mode: i32 =
        ((*mbmi).palette_mode_info.palette_size[PLANE_TYPE_Y as i32 as usize] as i32 > 0) as i32;
    if multi_winner_mode_type == MULTI_WINNER_MODE_OFF as i32 {
        return;
    }
    if this_rd == i64::MAX as i64 {
        return;
    }
    if frame_is_intra_only(cm) == 0 && is_palette_mode != 0 {
        return;
    }
    let max_winner_mode_count: i32 = winner_mode_count_allowed[multi_winner_mode_type as usize];
    if cfg!(debug_assertions) as i32 != 0
        && !((*x).winner_mode_count >= 0 && (*x).winner_mode_count <= max_winner_mode_count)
    {
        crate::platform::ferrisma_assert_fail(
            b"x->winner_mode_count >= 0 && x->winner_mode_count <= max_winner_mode_count\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8 as *const core::ffi::c_char,
            804 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"store_winner_mode_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*x).winner_mode_count != 0 {
        mode_idx = 0;
        while mode_idx < (*x).winner_mode_count {
            if (*winner_mode_stats.offset(mode_idx as isize)).rd > this_rd {
                break;
            }
            mode_idx += 1;
        }
        if mode_idx == max_winner_mode_count {
            return;
        } else if mode_idx < max_winner_mode_count - 1 {
            memmove(
                &raw mut *winner_mode_stats.offset((mode_idx + 1) as isize) as *mut WinnerModeStats
                    as *mut core::ffi::c_void,
                &raw mut *winner_mode_stats.offset(mode_idx as isize) as *mut WinnerModeStats
                    as *const core::ffi::c_void,
                ((max_winner_mode_count - mode_idx - 1) as usize)
                    .wrapping_mul(::core::mem::size_of::<WinnerModeStats>() as usize),
            );
        }
    }
    (*winner_mode_stats.offset(mode_idx as isize)).mbmi = *mbmi;
    (*winner_mode_stats.offset(mode_idx as isize)).rd = this_rd;
    (*winner_mode_stats.offset(mode_idx as isize)).mode_index = mode_index;
    if frame_is_intra_only(cm) == 0
        && !rd_cost.is_null()
        && !rd_cost_y.is_null()
        && !rd_cost_uv.is_null()
    {
        let xd: *const MACROBLOCKD = &raw mut (*x).e_mbd;
        let skip_ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
        let is_intra_mode: i32 =
            ((av1_mode_defs[mode_index as usize].mode as i32) < INTRA_MODE_END as i32) as i32;
        let skip_txfm: i32 = ((*mbmi).skip_txfm as i32 != 0 && is_intra_mode == 0) as i32;
        (*winner_mode_stats.offset(mode_idx as isize)).rd_cost = *rd_cost;
        if txfm_search_done != 0 {
            let skip_rate: i32 = (*x).mode_costs.skip_txfm_cost[skip_ctx as usize]
                [((*rd_cost).skip_txfm as i32 != 0 || skip_txfm != 0) as i32 as usize];
            let scaled_skip_rate: i32 = increase_motion_mode_rate(cpi, mbmi, skip_rate) as i32;
            (*winner_mode_stats.offset(mode_idx as isize)).rate_y =
                (*rd_cost_y).rate + scaled_skip_rate;
            (*winner_mode_stats.offset(mode_idx as isize)).rate_uv = (*rd_cost_uv).rate;
        }
    }
    if !color_map.is_null() {
        let xd_0: *const MACROBLOCKD = &raw mut (*x).e_mbd;
        let mut block_width: i32 = 0;
        let mut block_height: i32 = 0;
        av1_get_block_dimensions(
            bsize,
            AOM_PLANE_Y,
            xd_0,
            &raw mut block_width,
            &raw mut block_height,
            0 as *mut i32,
            0 as *mut i32,
        );
        memcpy(
            ((*winner_mode_stats.offset(mode_idx as isize)).color_index_map).as_mut_ptr()
                as *mut core::ffi::c_void,
            color_map as *const core::ffi::c_void,
            ((block_width * block_height) as usize)
                .wrapping_mul(::core::mem::size_of::<u8>() as usize),
        );
    }
    (*x).winner_mode_count = if ((*x).winner_mode_count + 1) < max_winner_mode_count {
        (*x).winner_mode_count + 1
    } else {
        max_winner_mode_count
    };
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
unsafe extern "C-unwind" fn get_txfm_rd_gate_level(
    is_masked_compound_enabled: i32,
    txfm_rd_gate_level: *const i32,
    bsize: BLOCK_SIZE,
    tx_search_case: TX_SEARCH_CASE,
    eval_motion_mode: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((tx_search_case as i32) < TX_SEARCH_CASES as i32) {
        crate::platform::ferrisma_assert_fail(
            b"tx_search_case < TX_SEARCH_CASES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt_utils.h\0" as *const u8 as *const core::ffi::c_char,
            891 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"get_txfm_rd_gate_level\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if tx_search_case as i32 == TX_SEARCH_MOTION_MODE as i32
        && eval_motion_mode == 0
        && num_pels_log2_lookup[bsize as usize] as i32 > 8
    {
        return *txfm_rd_gate_level.offset(TX_SEARCH_MOTION_MODE as i32 as isize);
    } else if tx_search_case as i32 == TX_SEARCH_COMP_TYPE_MODE as i32
        && is_masked_compound_enabled != 0
    {
        return *txfm_rd_gate_level.offset(TX_SEARCH_COMP_TYPE_MODE as i32 as isize);
    }
    return *txfm_rd_gate_level.offset(TX_SEARCH_DEFAULT as i32 as isize);
}
#[inline]
unsafe extern "C-unwind" fn av1_check_newmv_joint_nonzero(
    cm: *const AV1_COMMON,
    x: *mut MACROBLOCK,
) -> i32 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let this_mode: PREDICTION_MODE = (*mbmi).mode;
    if this_mode as i32 == NEW_NEWMV as i32 {
        let ref_mv_0: int_mv = av1_get_ref_mv(x, 0) as int_mv;
        let ref_mv_1: int_mv = av1_get_ref_mv(x, 1) as int_mv;
        if (*mbmi).mv[0].as_int == ref_mv_0.as_int || (*mbmi).mv[1].as_int == ref_mv_1.as_int {
            return 0;
        }
    } else if this_mode as i32 == NEAREST_NEWMV as i32 || this_mode as i32 == NEAR_NEWMV as i32 {
        let ref_mv_1_0: int_mv = av1_get_ref_mv(x, 1) as int_mv;
        if (*mbmi).mv[1].as_int == ref_mv_1_0.as_int {
            return 0;
        }
    } else if this_mode as i32 == NEW_NEARESTMV as i32 || this_mode as i32 == NEW_NEARMV as i32 {
        let ref_mv_0_0: int_mv = av1_get_ref_mv(x, 0) as int_mv;
        if (*mbmi).mv[0].as_int == ref_mv_0_0.as_int {
            return 0;
        }
    } else if this_mode as i32 == NEWMV as i32 {
        let ref_mv_0_1: int_mv = av1_get_ref_mv(x, 0) as int_mv;
        if (*mbmi).mv[0].as_int == ref_mv_0_1.as_int {
            return 0;
        }
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn init_intra_mode_search_state(
    intra_search_state: *mut IntraModeSearchState,
) {
    memset(
        intra_search_state as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<IntraModeSearchState>() as usize,
    );
    (*intra_search_state).rate_uv_intra = i32::MAX;
}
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
unsafe extern "C-unwind" fn write_uniform_cost(n: i32, v: i32) -> i32 {
    let l: i32 = get_unsigned_bits(n as u32) as i32;
    let m: i32 = (1 << l) - n;
    if l == 0 {
        return 0;
    }
    if v < m {
        return (l - 1) * (1 << AV1_PROB_COST_SHIFT);
    } else {
        return l * (1 << AV1_PROB_COST_SHIFT);
    };
}
#[inline]
unsafe extern "C-unwind" fn intra_mode_info_cost_uv(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    mbmi: *const MB_MODE_INFO,
    bsize: BLOCK_SIZE,
    mode_cost: i32,
) -> i32 {
    let mut total_rate: i32 = mode_cost;
    let mode_costs: *const ModeCosts = &(*x).mode_costs;
    let use_palette: i32 = ((*mbmi).palette_mode_info.palette_size[1] as i32 > 0) as i32;
    let uv_mode: UV_PREDICTION_MODE = (*mbmi).uv_mode;
    if cfg!(debug_assertions) as i32 != 0
        && !((uv_mode as i32 != UV_DC_PRED as i32) as i32
            + use_palette
            + (*mbmi).use_intrabc() as i32
            <= 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"((uv_mode != UV_DC_PRED) + use_palette + mbmi->use_intrabc) <= 1\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            581 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"intra_mode_info_cost_uv\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let try_palette: i32 = av1_allow_palette(
        (*cpi).common.features.allow_screen_content_tools as i32,
        (*mbmi).bsize,
    ) as i32;
    if try_palette != 0 && uv_mode as i32 == UV_DC_PRED as i32 {
        let pmi: *const PALETTE_MODE_INFO = &(*mbmi).palette_mode_info;
        total_rate += (*mode_costs).palette_uv_mode_cost
            [((*pmi).palette_size[0] as i32 > 0) as i32 as usize][use_palette as usize];
        if use_palette != 0 {
            let bsize_ctx: i32 = av1_get_palette_bsize_ctx(bsize) as i32;
            let plt_size: i32 = (*pmi).palette_size[1] as i32;
            let xd: *const MACROBLOCKD = &(*x).e_mbd;
            let color_map: *const u8 = (*xd).plane[1].color_index_map;
            let mut palette_mode_cost: i32 = (*mode_costs).palette_uv_size_cost[bsize_ctx as usize]
                [(plt_size - PALETTE_MIN_SIZE) as usize]
                + write_uniform_cost(plt_size, *color_map.offset(0) as i32);
            let mut color_cache: [u16; 16] = [0; 16];
            let n_cache: i32 = av1_get_palette_cache(xd, 1, color_cache.as_mut_ptr()) as i32;
            palette_mode_cost += av1_palette_color_cost_uv(
                pmi,
                color_cache.as_mut_ptr(),
                n_cache,
                (*(*cpi).common.seq_params).bit_depth as i32,
            );
            palette_mode_cost += av1_cost_color_map(
                x,
                1,
                bsize,
                (*mbmi).tx_size,
                PALETTE_MAP as i32 as COLOR_MAP_TYPE,
            );
            total_rate += palette_mode_cost;
        }
    }
    let intra_mode: PREDICTION_MODE = get_uv_mode(uv_mode) as PREDICTION_MODE;
    if av1_is_directional_mode(intra_mode) != 0 {
        if av1_use_angle_delta(bsize) != 0 {
            total_rate +=
                (*mode_costs).angle_delta_cost[(intra_mode as i32 - V_PRED as i32) as usize]
                    [((*mbmi).angle_delta[PLANE_TYPE_UV as i32 as usize] as i32 + MAX_ANGLE_DELTA)
                        as usize];
        }
    }
    return total_rate;
}
static av1_intrap_hiddenlayer_0_kernel_12: [f32; 144] = [
    7.28372f32,
    -1.3333898f32,
    -1.3180022f32,
    -0.007156151f32,
    -0.40799126f32,
    -0.57538104f32,
    -31.81647f32,
    6.7057495f32,
    6.351472f32,
    -0.029544508f32,
    0.026801195f32,
    1.12863f32,
    -0.70769817f32,
    -0.24183524f32,
    0.0649113f32,
    -0.7189517f32,
    0.21791299f32,
    0.12840256f32,
    -0.56424767f32,
    0.16924907f32,
    0.4605501f32,
    -0.170895f32,
    -0.60358995f32,
    -0.15383226f32,
    -4.0523643f32,
    0.6961917f32,
    1.3100256f32,
    -0.4189354f32,
    0.37264112f32,
    -0.14555685f32,
    10.628014f32,
    8.184437f32,
    8.941916f32,
    -0.011731001f32,
    -0.45127156f32,
    0.42704004f32,
    36.84277f32,
    8.988796f32,
    8.844238f32,
    0.00030091056f32,
    -0.022038324f32,
    1.3566176f32,
    -8.863219f32,
    -0.84811693f32,
    -1.0908632f32,
    0.00023130262f32,
    -1.0698471f32,
    -6.755927f32,
    7.1711984f32,
    4.7216063f32,
    3.5099216f32,
    -0.6650184f32,
    0.5935173f32,
    -0.6696286f32,
    11.8595295f32,
    0.3001874f32,
    0.29822728f32,
    0.04319222f32,
    -1.203178f32,
    1.1210147f32,
    0.035045594f32,
    -0.20559944f32,
    -0.015388541f32,
    -0.7857941f32,
    -0.94100875f32,
    -0.1278549f32,
    -19.22603f32,
    7.9466896f32,
    6.5048656f32,
    -0.22195444f32,
    0.19061874f32,
    1.3927288f32,
    -8.896529f32,
    -0.48146892f32,
    -1.6098932f32,
    -0.0030235797f32,
    -0.6533787f32,
    -2.1333003f32,
    -22.256454f32,
    -4.934058f32,
    -4.4707212f32,
    -0.015831878f32,
    -0.4243649f32,
    -2.776269f32,
    -0.23762038f32,
    0.1820098f32,
    -0.51865315f32,
    -1.1893421f32,
    0.34969202f32,
    0.10636194f32,
    14.545696f32,
    1.3849198f32,
    2.6815193f32,
    -0.5145498f32,
    0.45948258f32,
    -0.8842355f32,
    -0.9111363f32,
    -0.39652422f32,
    0.077266276f32,
    -0.68084997f32,
    0.4593515f32,
    -0.28872707f32,
    -6.936231f32,
    1.12253f32,
    1.7616503f32,
    -0.014069137f32,
    -0.0052156276f32,
    -4.5095444f32,
    6.2076726f32,
    -0.058755957f32,
    -0.4675936f32,
    -0.13039507f32,
    0.12094394f32,
    -0.07285393f32,
    68.26125f32,
    7.4893136f32,
    8.770954f32,
    0.020274093f32,
    -0.027877754f32,
    1.6579602f32,
    -0.1825479f32,
    0.34832543f32,
    0.07472531f32,
    -0.44812247f32,
    -1.0941806f32,
    -0.16749863f32,
    1.1394324f32,
    0.47983396f32,
    -0.99983627f32,
    -0.00064249727f32,
    -1.3345739f32,
    -0.057157427f32,
    -18.14875f32,
    16.506035f32,
    15.539248f32,
    0.013191509f32,
    -0.021674965f32,
    -25.006235f32,
    0.51220596f32,
    0.7334426f32,
    0.81836903f32,
    -1.0443225f32,
    0.4459505f32,
    -1.2045046f32,
];
static av1_intrap_hiddenlayer_0_bias_12: [f32; 24] = [
    -4.154915f32,
    14.33833f32,
    0.0f32,
    0.0f32,
    2.0440118f32,
    12.40922f32,
    -16.77514f32,
    0.5879813f32,
    3.2305415f32,
    0.8303539f32,
    0.0f32,
    14.488708f32,
    2.94393f32,
    1.874383f32,
    0.0f32,
    -0.53140444f32,
    0.0f32,
    1.8456234f32,
    -0.55427986f32,
    -19.856262f32,
    0.0f32,
    0.17281002f32,
    48.31631f32,
    0.0f32,
];
static av1_intrap_logits_kernel_12: [f32; 48] = [
    0.26843873f32,
    -0.09576241f32,
    0.34427166f32,
    0.09914787f32,
    -0.10275399f32,
    0.02999484f32,
    -0.1467772f32,
    0.11594324f32,
    0.29200763f32,
    0.0067976206f32,
    0.050393578f32,
    -0.018694371f32,
    0.3333476f32,
    0.2127221f32,
    0.35128218f32,
    0.19968672f32,
    0.08099991f32,
    0.084850654f32,
    -0.16045967f32,
    0.30286232f32,
    0.6164765f32,
    -0.27140254f32,
    0.08210814f32,
    0.34852806f32,
    0.25028184f32,
    -0.12188078f32,
    0.16310331f32,
    0.31253803f32,
    -0.10792341f32,
    0.065858394f32,
    -0.1349708f32,
    0.08948815f32,
    0.31905392f32,
    0.03680656f32,
    -0.05040944f32,
    -0.051539157f32,
    0.3211852f32,
    0.2137136f32,
    0.45037416f32,
    0.22748767f32,
    -0.10978614f32,
    0.06475646f32,
    -0.16954158f32,
    0.32831904f32,
    0.16479677f32,
    -0.30020145f32,
    0.066221856f32,
    0.37213042f32,
];
static av1_intrap_logits_bias_12: [f32; 2] = [0.95783f32, -0.95823103f32];
static mut av1_intrap_nn_config: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: NUM_FEATURES_12,
        num_outputs: NUM_LOGITS_12,
        num_hidden_layers: NUM_HIDDEN_LAYERS_12,
        num_hidden_nodes: [NUM_LAYER_0_UNITS_12, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_intrap_hiddenlayer_0_kernel_12).cast::<f32>(),
            core::ptr::addr_of!(av1_intrap_logits_kernel_12).cast::<f32>(),
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
        ],
        bias: [
            core::ptr::addr_of!(av1_intrap_hiddenlayer_0_bias_12).cast::<f32>(),
            core::ptr::addr_of!(av1_intrap_logits_bias_12).cast::<f32>(),
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
        ],
    };
    init
};
static av1_intraph_hiddenlayer_0_kernel_15: [f32; 144] = [
    -0.77480125f32,
    0.3219551f32,
    -0.015702145f32,
    -0.5310235f32,
    0.5254026f32,
    -1.1522819f32,
    2.682016f32,
    0.08001052f32,
    -0.2539285f32,
    0.04711023f32,
    -0.81296307f32,
    0.2675382f32,
    0.1952474f32,
    -0.0664705f32,
    1.2989824f32,
    -0.3150117f32,
    -0.8022715f32,
    0.045423955f32,
    -27.584324f32,
    -2.5608704f32,
    -3.2280366f32,
    0.05272543f32,
    -0.47141576f32,
    -0.07644298f32,
    -53.77942f32,
    -22.393923f32,
    -23.027853f32,
    -0.00015186476f32,
    -0.010696465f32,
    2.7064638f32,
    -22.776028f32,
    11.514891f32,
    11.138167f32,
    -0.001243723f32,
    -0.4802433f32,
    -8.758646f32,
    0.26398206f32,
    -0.23485385f32,
    0.27586034f32,
    -0.004954741f32,
    -0.4935232f32,
    -0.017607696f32,
    69.56049f32,
    -1.1756641f32,
    -0.052366666f32,
    -0.38052833f32,
    0.32474658f32,
    0.04634263f32,
    0.8583235f32,
    -0.528438f32,
    -0.7868907f32,
    -0.4757781f32,
    0.4620985f32,
    -0.70621157f32,
    231.40195f32,
    6.805205f32,
    9.420295f32,
    0.02585775f32,
    -0.03480937f32,
    1.3577378f32,
    0.1758226f32,
    15.056758f32,
    14.437874f32,
    -0.1305005f32,
    0.115103304f32,
    0.21297209f32,
    55.821743f32,
    -6.611156f32,
    -6.8552365f32,
    -0.011928095f32,
    -0.2042175f32,
    1.2557873f32,
    -1.0722278f32,
    -0.2683614f32,
    0.48318478f32,
    -0.73739994f32,
    0.54055226f32,
    -0.03224738f32,
    -0.06767959f32,
    -0.21015017f32,
    0.29171246f32,
    -0.6937296f32,
    -1.2342545f32,
    -0.41278538f32,
    -37.9365f32,
    17.68424f32,
    16.263042f32,
    -0.074828684f32,
    0.06607806f32,
    -0.16763286f32,
    13.594707f32,
    0.6152676f32,
    -0.4371223f32,
    -0.8365592f32,
    0.8273623f32,
    -1.2126317f32,
    0.1216157f32,
    -1.3002136f32,
    -0.18856938f32,
    -0.2589358f32,
    -0.76897144f32,
    0.21777137f32,
    -122.25033f32,
    -0.23490006f32,
    -3.1238277f32,
    -0.13916978f32,
    0.08576391f32,
    -1.7391548f32,
    -116.24812f32,
    14.906071f32,
    13.468357f32,
    0.02332889f32,
    -0.034617376f32,
    -18.506111f32,
    0.7500542f32,
    -1.1882535f32,
    0.40848416f32,
    -0.28434393f32,
    -0.71471655f32,
    -0.29188696f32,
    -0.46588746f32,
    -0.17324813f32,
    -0.62460244f32,
    -1.1801276f32,
    0.28993344f32,
    -0.22072886f32,
    129.2688f32,
    -0.33782578f32,
    -0.34836572f32,
    -0.034112718f32,
    -0.023666814f32,
    -0.5865087f32,
    -33.484146f32,
    1.1431375f32,
    0.56056374f32,
    -0.0049730353f32,
    -0.24347587f32,
    -1.3003352f32,
    0.88973033f32,
    0.8499571f32,
    -0.5678484f32,
    -0.39009875f32,
    -0.062105156f32,
    -0.13965102f32,
];
static av1_intraph_hiddenlayer_0_bias_15: [f32; 24] = [
    0.0f32,
    -0.2926711f32,
    0.0f32,
    -1.0303509f32,
    -27.459345f32,
    12.412848f32,
    0.0f32,
    -2.5971522f32,
    -0.02733541f32,
    -19.881912f32,
    14.391992f32,
    -8.249469f32,
    0.0f32,
    0.0f32,
    13.676118f32,
    -0.6472994f32,
    -0.07189449f32,
    1.1986839f32,
    52.479107f32,
    0.0f32,
    0.0f32,
    -3.0187025f32,
    1.4435643f32,
    0.0f32,
];
static av1_intraph_logits_kernel_15: [f32; 48] = [
    0.05390722f32,
    -0.06859513f32,
    0.036842898f32,
    0.190772f32,
    0.13623567f32,
    0.09321194f32,
    0.2314745f32,
    -0.13958375f32,
    -0.3058229f32,
    -0.0104543045f32,
    0.11336068f32,
    -0.276115f32,
    0.00470723f32,
    -0.49123898f32,
    -0.15988174f32,
    0.087681435f32,
    0.022517204f32,
    0.073877744f32,
    0.2968856f32,
    -0.1401399f32,
    -0.38788354f32,
    -0.26005393f32,
    -0.39564916f32,
    -0.16195515f32,
    0.2680102f32,
    -0.032179773f32,
    -0.35758728f32,
    0.25819537f32,
    0.11468631f32,
    0.13573235f32,
    -0.2672175f32,
    0.016490124f32,
    0.048118807f32,
    0.020319486f32,
    0.07892215f32,
    -0.21821865f32,
    0.08434734f32,
    0.3129456f32,
    -0.18215221f32,
    0.08884877f32,
    -0.35621428f32,
    0.11405768f32,
    0.27370325f32,
    0.14956686f32,
    0.01604587f32,
    -0.18334487f32,
    -0.42385718f32,
    -0.08033409f32,
];
static av1_intraph_logits_bias_15: [f32; 2] = [0.83619016f32, -0.8340626f32];
static mut av1_intrap_hd_nn_config: NN_CONFIG = {
    let init = NN_CONFIG {
        num_inputs: NUM_FEATURES_15,
        num_outputs: NUM_LOGITS_15,
        num_hidden_layers: NUM_HIDDEN_LAYERS_15,
        num_hidden_nodes: [NUM_LAYER_0_UNITS_15, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        weights: [
            core::ptr::addr_of!(av1_intraph_hiddenlayer_0_kernel_15).cast::<f32>(),
            core::ptr::addr_of!(av1_intraph_logits_kernel_15).cast::<f32>(),
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
        ],
        bias: [
            core::ptr::addr_of!(av1_intraph_hiddenlayer_0_bias_15).cast::<f32>(),
            core::ptr::addr_of!(av1_intraph_logits_bias_15).cast::<f32>(),
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
            0 as *const f32,
        ],
    };
    init
};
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
extern "C-unwind" fn coded_to_superres_mi(mi_col: i32, denom: i32) -> i32 {
    return (mi_col * denom + SCALE_NUMERATOR / 2) / SCALE_NUMERATOR;
}
#[inline]
unsafe extern "C-unwind" fn av1_encoder_get_relative_dist(a: i32, b: i32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(a >= 0 && b >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"a >= 0 && b >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.h\0" as *const u8 as *const core::ffi::c_char,
            174 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"av1_encoder_get_relative_dist\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return a - b;
}
#[inline]
unsafe extern "C-unwind" fn prune_ref(
    ref_frame: *const MV_REFERENCE_FRAME,
    ref_display_order_hint: *const u32,
    frame_display_order_hint: u32,
    ref_frame_list: *const i32,
) -> i32 {
    let mut i: i32 = 0;
    while i < 2 {
        if !(*ref_frame_list.offset(i as isize) == NONE_FRAME as i32) {
            if *ref_frame.offset(0) as i32 == *ref_frame_list.offset(i as isize)
                || *ref_frame.offset(1) as i32 == *ref_frame_list.offset(i as isize)
            {
                if av1_encoder_get_relative_dist(
                    *ref_display_order_hint
                        .offset((*ref_frame_list.offset(i as isize) - LAST_FRAME as i32) as isize)
                        as i32,
                    frame_display_order_hint as i32,
                ) < 0
                {
                    return 1;
                }
            }
        }
        i += 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn has_closest_ref_frames(
    ref_frame: *const MV_REFERENCE_FRAME,
    closest_past_ref: i8,
    closest_future_ref: i8,
) -> i32 {
    let has_closest_past_ref: i32 = (*ref_frame.offset(0) as i32 == closest_past_ref as i32
        || *ref_frame.offset(1) as i32 == closest_past_ref as i32)
        as i32;
    let has_closest_future_ref: i32 = (*ref_frame.offset(0) as i32 == closest_future_ref as i32
        || *ref_frame.offset(1) as i32 == closest_future_ref as i32)
        as i32;
    return (has_closest_past_ref != 0 && has_closest_future_ref != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn has_best_pred_mv_sad(
    ref_frame: *const MV_REFERENCE_FRAME,
    x: *const MACROBLOCK,
) -> i32 {
    let mut has_best_past_pred_mv_sad: i32 = 0;
    let mut has_best_future_pred_mv_sad: i32 = 0;
    if (*x).best_pred_mv_sad[0] < i32::MAX && (*x).best_pred_mv_sad[1] < i32::MAX {
        has_best_past_pred_mv_sad = ((*x).pred_mv_sad[*ref_frame.offset(0) as usize]
            == (*x).best_pred_mv_sad[0]
            || (*x).pred_mv_sad[*ref_frame.offset(1) as usize] == (*x).best_pred_mv_sad[0])
            as i32;
        has_best_future_pred_mv_sad = ((*x).pred_mv_sad[*ref_frame.offset(0) as usize]
            == (*x).best_pred_mv_sad[1]
            || (*x).pred_mv_sad[*ref_frame.offset(1) as usize] == (*x).best_pred_mv_sad[1])
            as i32;
    }
    return (has_best_past_pred_mv_sad != 0 && has_best_future_pred_mv_sad != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn prune_ref_by_selective_ref_frame(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    ref_frame: *const MV_REFERENCE_FRAME,
    ref_display_order_hint: *const u32,
) -> i32 {
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    if (*sf).inter_sf.selective_ref_frame == 0 {
        return 0;
    }
    let comp_pred: i32 = (*ref_frame.offset(1) as i32 > INTRA_FRAME as i32) as i32;
    if (*sf).inter_sf.selective_ref_frame >= 2
        || (*sf).inter_sf.selective_ref_frame == 1 && comp_pred != 0
    {
        let mut ref_frame_list: [i32; 2] = [LAST3_FRAME as i32, LAST2_FRAME as i32];
        if !x.is_null() {
            if (*x).tpl_keep_ref_frame[LAST3_FRAME as i32 as usize] as i32 != 0
                || (*x).pred_mv_sad[LAST3_FRAME as i32 as usize] == (*x).best_pred_mv_sad[0]
            {
                ref_frame_list[0] = NONE_FRAME as i32;
            }
            if (*x).tpl_keep_ref_frame[LAST2_FRAME as i32 as usize] as i32 != 0
                || (*x).pred_mv_sad[LAST2_FRAME as i32 as usize] == (*x).best_pred_mv_sad[0]
            {
                ref_frame_list[1] = NONE_FRAME as i32;
            }
        }
        if prune_ref(
            ref_frame,
            ref_display_order_hint,
            *ref_display_order_hint.offset((GOLDEN_FRAME as i32 - LAST_FRAME as i32) as isize),
            ref_frame_list.as_mut_ptr(),
        ) != 0
        {
            return 1;
        }
    }
    if (*sf).inter_sf.selective_ref_frame >= 3 {
        let mut ref_frame_list_0: [i32; 2] = [ALTREF2_FRAME as i32, BWDREF_FRAME as i32];
        if !x.is_null() {
            if (*x).tpl_keep_ref_frame[ALTREF2_FRAME as i32 as usize] as i32 != 0
                || (*x).pred_mv_sad[ALTREF2_FRAME as i32 as usize] == (*x).best_pred_mv_sad[0]
            {
                ref_frame_list_0[0] = NONE_FRAME as i32;
            }
            if (*x).tpl_keep_ref_frame[BWDREF_FRAME as i32 as usize] as i32 != 0
                || (*x).pred_mv_sad[BWDREF_FRAME as i32 as usize] == (*x).best_pred_mv_sad[0]
            {
                ref_frame_list_0[1] = NONE_FRAME as i32;
            }
        }
        if prune_ref(
            ref_frame,
            ref_display_order_hint,
            *ref_display_order_hint.offset((LAST_FRAME as i32 - LAST_FRAME as i32) as isize),
            ref_frame_list_0.as_mut_ptr(),
        ) != 0
        {
            return 1;
        }
    }
    if !x.is_null() && (*sf).inter_sf.prune_comp_ref_frames != 0 && comp_pred != 0 {
        let closest_ref_frames: i32 = has_closest_ref_frames(
            ref_frame,
            (*cpi).ref_frame_dist_info.nearest_past_ref,
            (*cpi).ref_frame_dist_info.nearest_future_ref,
        );
        let ref_idx0: i32 = *ref_frame.offset(0) as i32 - LAST_FRAME as i32 as i32;
        let ref_idx1: i32 = *ref_frame.offset(1) as i32 - LAST_FRAME as i32 as i32;
        let keep_comp_ref_pair_mask: i32 = ((*cpi).keep_comp_ref_frame_mask & 1 << ref_idx0 != 0
            && (*cpi).keep_comp_ref_frame_mask & 1 << ref_idx1 != 0)
            as i32;
        if !(keep_comp_ref_pair_mask != 0 || closest_ref_frames != 0) {
            if (*sf).inter_sf.prune_comp_ref_frames >= 3 {
                return 1;
            } else if (*sf).inter_sf.prune_comp_ref_frames >= 1 {
                if has_best_pred_mv_sad(ref_frame, x) == 0 {
                    return 1;
                }
            }
        }
    }
    return 0;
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
#[inline]
unsafe extern "C-unwind" fn tx_size_cost(
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !(bsize as i32 == (**((*x).e_mbd.mi).offset(0)).bsize as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"bsize == x->e_mbd.mi[0]->bsize\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tx_search.h\0" as *const u8 as *const core::ffi::c_char,
            38 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"tx_size_cost\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*x).txfm_search_params.tx_mode_search_type as i32 != TX_MODE_SELECT as i32
        || block_signals_txsize(bsize) == 0
    {
        return 0;
    }
    let tx_size_cat: i32 = bsize_to_tx_size_cat(bsize) as i32;
    let depth: i32 = tx_size_to_depth(tx_size, bsize) as i32;
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let tx_size_ctx: i32 = get_tx_size_context(xd) as i32;
    return (*x).mode_costs.tx_size_cost[tx_size_cat as usize][tx_size_ctx as usize]
        [depth as usize];
}
pub const LAST_NEW_MV_INDEX: i32 = 6;
pub const MODE_THRESH_QBITS: i32 = 12;
static mode_threshold_mul_factor: [i32; 256] = [
    10240, 10216, 10192, 10168, 10144, 10120, 10095, 10071, 10047, 10023, 9999, 9975, 9951, 9927,
    9903, 9879, 9854, 9830, 9806, 9782, 9758, 9734, 9710, 9686, 9662, 9638, 9614, 9589, 9565, 9541,
    9517, 9493, 9469, 9445, 9421, 9397, 9373, 9349, 9324, 9300, 9276, 9252, 9228, 9204, 9180, 9156,
    9132, 9108, 9083, 9059, 9035, 9011, 8987, 8963, 8939, 8915, 8891, 8867, 8843, 8818, 8794, 8770,
    8746, 8722, 8698, 8674, 8650, 8626, 8602, 8578, 8553, 8529, 8505, 8481, 8457, 8433, 8409, 8385,
    8361, 8337, 8312, 8288, 8264, 8240, 8216, 8192, 8168, 8144, 8120, 8096, 8072, 8047, 8023, 7999,
    7975, 7951, 7927, 7903, 7879, 7855, 7831, 7806, 7782, 7758, 7734, 7710, 7686, 7662, 7638, 7614,
    7590, 7566, 7541, 7517, 7493, 7469, 7445, 7421, 7397, 7373, 7349, 7325, 7301, 7276, 7252, 7228,
    7204, 7180, 7156, 7132, 7108, 7084, 7060, 7035, 7011, 6987, 6963, 6939, 6915, 6891, 6867, 6843,
    6819, 6795, 6770, 6746, 6722, 6698, 6674, 6650, 6626, 6602, 6578, 6554, 6530, 6505, 6481, 6457,
    6433, 6409, 6385, 6361, 6337, 6313, 6289, 6264, 6240, 6216, 6192, 6168, 6144, 6120, 6096, 6072,
    6048, 6024, 5999, 5975, 5951, 5927, 5903, 5879, 5855, 5831, 5807, 5783, 5758, 5734, 5710, 5686,
    5662, 5638, 5614, 5590, 5566, 5542, 5518, 5493, 5469, 5445, 5421, 5397, 5373, 5349, 5325, 5301,
    5277, 5253, 5228, 5204, 5180, 5156, 5132, 5108, 5084, 5060, 5036, 5012, 4987, 4963, 4939, 4915,
    4891, 4867, 4843, 4819, 4795, 4771, 4747, 4722, 4698, 4674, 4650, 4626, 4602, 4578, 4554, 4530,
    4506, 4482, 4457, 4433, 4409, 4385, 4361, 4337, 4313, 4289, 4265, 4241, 4216, 4192, 4168, 4144,
    4120, 4096,
];
static av1_default_mode_order: [THR_MODES; 169] = [
    THR_NEARESTMV as i32 as THR_MODES,
    THR_NEARESTL2 as i32 as THR_MODES,
    THR_NEARESTL3 as i32 as THR_MODES,
    THR_NEARESTB as i32 as THR_MODES,
    THR_NEARESTA2 as i32 as THR_MODES,
    THR_NEARESTA as i32 as THR_MODES,
    THR_NEARESTG as i32 as THR_MODES,
    THR_NEWMV as i32 as THR_MODES,
    THR_NEWL2 as i32 as THR_MODES,
    THR_NEWL3 as i32 as THR_MODES,
    THR_NEWB as i32 as THR_MODES,
    THR_NEWA2 as i32 as THR_MODES,
    THR_NEWA as i32 as THR_MODES,
    THR_NEWG as i32 as THR_MODES,
    THR_NEARMV as i32 as THR_MODES,
    THR_NEARL2 as i32 as THR_MODES,
    THR_NEARL3 as i32 as THR_MODES,
    THR_NEARB as i32 as THR_MODES,
    THR_NEARA2 as i32 as THR_MODES,
    THR_NEARA as i32 as THR_MODES,
    THR_NEARG as i32 as THR_MODES,
    THR_GLOBALMV as i32 as THR_MODES,
    THR_GLOBALL2 as i32 as THR_MODES,
    THR_GLOBALL3 as i32 as THR_MODES,
    THR_GLOBALB as i32 as THR_MODES,
    THR_GLOBALA2 as i32 as THR_MODES,
    THR_GLOBALA as i32 as THR_MODES,
    THR_GLOBALG as i32 as THR_MODES,
    THR_COMP_NEAREST_NEARESTLA as i32 as THR_MODES,
    THR_COMP_NEAREST_NEARESTL2A as i32 as THR_MODES,
    THR_COMP_NEAREST_NEARESTL3A as i32 as THR_MODES,
    THR_COMP_NEAREST_NEARESTGA as i32 as THR_MODES,
    THR_COMP_NEAREST_NEARESTLB as i32 as THR_MODES,
    THR_COMP_NEAREST_NEARESTL2B as i32 as THR_MODES,
    THR_COMP_NEAREST_NEARESTL3B as i32 as THR_MODES,
    THR_COMP_NEAREST_NEARESTGB as i32 as THR_MODES,
    THR_COMP_NEAREST_NEARESTLA2 as i32 as THR_MODES,
    THR_COMP_NEAREST_NEARESTL2A2 as i32 as THR_MODES,
    THR_COMP_NEAREST_NEARESTL3A2 as i32 as THR_MODES,
    THR_COMP_NEAREST_NEARESTGA2 as i32 as THR_MODES,
    THR_COMP_NEAREST_NEARESTLL2 as i32 as THR_MODES,
    THR_COMP_NEAREST_NEARESTLL3 as i32 as THR_MODES,
    THR_COMP_NEAREST_NEARESTLG as i32 as THR_MODES,
    THR_COMP_NEAREST_NEARESTBA as i32 as THR_MODES,
    THR_COMP_NEAR_NEARLB as i32 as THR_MODES,
    THR_COMP_NEW_NEWLB as i32 as THR_MODES,
    THR_COMP_NEW_NEARESTLB as i32 as THR_MODES,
    THR_COMP_NEAREST_NEWLB as i32 as THR_MODES,
    THR_COMP_NEW_NEARLB as i32 as THR_MODES,
    THR_COMP_NEAR_NEWLB as i32 as THR_MODES,
    THR_COMP_GLOBAL_GLOBALLB as i32 as THR_MODES,
    THR_COMP_NEAR_NEARLA as i32 as THR_MODES,
    THR_COMP_NEW_NEWLA as i32 as THR_MODES,
    THR_COMP_NEW_NEARESTLA as i32 as THR_MODES,
    THR_COMP_NEAREST_NEWLA as i32 as THR_MODES,
    THR_COMP_NEW_NEARLA as i32 as THR_MODES,
    THR_COMP_NEAR_NEWLA as i32 as THR_MODES,
    THR_COMP_GLOBAL_GLOBALLA as i32 as THR_MODES,
    THR_COMP_NEAR_NEARL2A as i32 as THR_MODES,
    THR_COMP_NEW_NEWL2A as i32 as THR_MODES,
    THR_COMP_NEW_NEARESTL2A as i32 as THR_MODES,
    THR_COMP_NEAREST_NEWL2A as i32 as THR_MODES,
    THR_COMP_NEW_NEARL2A as i32 as THR_MODES,
    THR_COMP_NEAR_NEWL2A as i32 as THR_MODES,
    THR_COMP_GLOBAL_GLOBALL2A as i32 as THR_MODES,
    THR_COMP_NEAR_NEARL3A as i32 as THR_MODES,
    THR_COMP_NEW_NEWL3A as i32 as THR_MODES,
    THR_COMP_NEW_NEARESTL3A as i32 as THR_MODES,
    THR_COMP_NEAREST_NEWL3A as i32 as THR_MODES,
    THR_COMP_NEW_NEARL3A as i32 as THR_MODES,
    THR_COMP_NEAR_NEWL3A as i32 as THR_MODES,
    THR_COMP_GLOBAL_GLOBALL3A as i32 as THR_MODES,
    THR_COMP_NEAR_NEARGA as i32 as THR_MODES,
    THR_COMP_NEW_NEWGA as i32 as THR_MODES,
    THR_COMP_NEW_NEARESTGA as i32 as THR_MODES,
    THR_COMP_NEAREST_NEWGA as i32 as THR_MODES,
    THR_COMP_NEW_NEARGA as i32 as THR_MODES,
    THR_COMP_NEAR_NEWGA as i32 as THR_MODES,
    THR_COMP_GLOBAL_GLOBALGA as i32 as THR_MODES,
    THR_COMP_NEAR_NEARL2B as i32 as THR_MODES,
    THR_COMP_NEW_NEWL2B as i32 as THR_MODES,
    THR_COMP_NEW_NEARESTL2B as i32 as THR_MODES,
    THR_COMP_NEAREST_NEWL2B as i32 as THR_MODES,
    THR_COMP_NEW_NEARL2B as i32 as THR_MODES,
    THR_COMP_NEAR_NEWL2B as i32 as THR_MODES,
    THR_COMP_GLOBAL_GLOBALL2B as i32 as THR_MODES,
    THR_COMP_NEAR_NEARL3B as i32 as THR_MODES,
    THR_COMP_NEW_NEWL3B as i32 as THR_MODES,
    THR_COMP_NEW_NEARESTL3B as i32 as THR_MODES,
    THR_COMP_NEAREST_NEWL3B as i32 as THR_MODES,
    THR_COMP_NEW_NEARL3B as i32 as THR_MODES,
    THR_COMP_NEAR_NEWL3B as i32 as THR_MODES,
    THR_COMP_GLOBAL_GLOBALL3B as i32 as THR_MODES,
    THR_COMP_NEAR_NEARGB as i32 as THR_MODES,
    THR_COMP_NEW_NEWGB as i32 as THR_MODES,
    THR_COMP_NEW_NEARESTGB as i32 as THR_MODES,
    THR_COMP_NEAREST_NEWGB as i32 as THR_MODES,
    THR_COMP_NEW_NEARGB as i32 as THR_MODES,
    THR_COMP_NEAR_NEWGB as i32 as THR_MODES,
    THR_COMP_GLOBAL_GLOBALGB as i32 as THR_MODES,
    THR_COMP_NEAR_NEARLA2 as i32 as THR_MODES,
    THR_COMP_NEW_NEWLA2 as i32 as THR_MODES,
    THR_COMP_NEW_NEARESTLA2 as i32 as THR_MODES,
    THR_COMP_NEAREST_NEWLA2 as i32 as THR_MODES,
    THR_COMP_NEW_NEARLA2 as i32 as THR_MODES,
    THR_COMP_NEAR_NEWLA2 as i32 as THR_MODES,
    THR_COMP_GLOBAL_GLOBALLA2 as i32 as THR_MODES,
    THR_COMP_NEAR_NEARL2A2 as i32 as THR_MODES,
    THR_COMP_NEW_NEWL2A2 as i32 as THR_MODES,
    THR_COMP_NEW_NEARESTL2A2 as i32 as THR_MODES,
    THR_COMP_NEAREST_NEWL2A2 as i32 as THR_MODES,
    THR_COMP_NEW_NEARL2A2 as i32 as THR_MODES,
    THR_COMP_NEAR_NEWL2A2 as i32 as THR_MODES,
    THR_COMP_GLOBAL_GLOBALL2A2 as i32 as THR_MODES,
    THR_COMP_NEAR_NEARL3A2 as i32 as THR_MODES,
    THR_COMP_NEW_NEWL3A2 as i32 as THR_MODES,
    THR_COMP_NEW_NEARESTL3A2 as i32 as THR_MODES,
    THR_COMP_NEAREST_NEWL3A2 as i32 as THR_MODES,
    THR_COMP_NEW_NEARL3A2 as i32 as THR_MODES,
    THR_COMP_NEAR_NEWL3A2 as i32 as THR_MODES,
    THR_COMP_GLOBAL_GLOBALL3A2 as i32 as THR_MODES,
    THR_COMP_NEAR_NEARGA2 as i32 as THR_MODES,
    THR_COMP_NEW_NEWGA2 as i32 as THR_MODES,
    THR_COMP_NEW_NEARESTGA2 as i32 as THR_MODES,
    THR_COMP_NEAREST_NEWGA2 as i32 as THR_MODES,
    THR_COMP_NEW_NEARGA2 as i32 as THR_MODES,
    THR_COMP_NEAR_NEWGA2 as i32 as THR_MODES,
    THR_COMP_GLOBAL_GLOBALGA2 as i32 as THR_MODES,
    THR_COMP_NEAR_NEARLL2 as i32 as THR_MODES,
    THR_COMP_NEW_NEWLL2 as i32 as THR_MODES,
    THR_COMP_NEW_NEARESTLL2 as i32 as THR_MODES,
    THR_COMP_NEAREST_NEWLL2 as i32 as THR_MODES,
    THR_COMP_NEW_NEARLL2 as i32 as THR_MODES,
    THR_COMP_NEAR_NEWLL2 as i32 as THR_MODES,
    THR_COMP_GLOBAL_GLOBALLL2 as i32 as THR_MODES,
    THR_COMP_NEAR_NEARLL3 as i32 as THR_MODES,
    THR_COMP_NEW_NEWLL3 as i32 as THR_MODES,
    THR_COMP_NEW_NEARESTLL3 as i32 as THR_MODES,
    THR_COMP_NEAREST_NEWLL3 as i32 as THR_MODES,
    THR_COMP_NEW_NEARLL3 as i32 as THR_MODES,
    THR_COMP_NEAR_NEWLL3 as i32 as THR_MODES,
    THR_COMP_GLOBAL_GLOBALLL3 as i32 as THR_MODES,
    THR_COMP_NEAR_NEARLG as i32 as THR_MODES,
    THR_COMP_NEW_NEWLG as i32 as THR_MODES,
    THR_COMP_NEW_NEARESTLG as i32 as THR_MODES,
    THR_COMP_NEAREST_NEWLG as i32 as THR_MODES,
    THR_COMP_NEW_NEARLG as i32 as THR_MODES,
    THR_COMP_NEAR_NEWLG as i32 as THR_MODES,
    THR_COMP_GLOBAL_GLOBALLG as i32 as THR_MODES,
    THR_COMP_NEAR_NEARBA as i32 as THR_MODES,
    THR_COMP_NEW_NEWBA as i32 as THR_MODES,
    THR_COMP_NEW_NEARESTBA as i32 as THR_MODES,
    THR_COMP_NEAREST_NEWBA as i32 as THR_MODES,
    THR_COMP_NEW_NEARBA as i32 as THR_MODES,
    THR_COMP_NEAR_NEWBA as i32 as THR_MODES,
    THR_COMP_GLOBAL_GLOBALBA as i32 as THR_MODES,
    THR_DC as i32 as THR_MODES,
    THR_PAETH as i32 as THR_MODES,
    THR_SMOOTH as i32 as THR_MODES,
    THR_SMOOTH_V as i32 as THR_MODES,
    THR_SMOOTH_H as i32 as THR_MODES,
    THR_H_PRED as i32 as THR_MODES,
    THR_V_PRED as i32 as THR_MODES,
    THR_D135_PRED as i32 as THR_MODES,
    THR_D203_PRED as i32 as THR_MODES,
    THR_D157_PRED as i32 as THR_MODES,
    THR_D67_PRED as i32 as THR_MODES,
    THR_D113_PRED as i32 as THR_MODES,
    THR_D45_PRED as i32 as THR_MODES,
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inter_mode_data_init"
)]
pub unsafe extern "C-unwind" fn av1_inter_mode_data_init(tile_data: *mut TileDataEnc) {
    let mut i: i32 = 0;
    while i < BLOCK_SIZES_ALL as i32 {
        let md: *mut InterModeRdModel = &raw mut *((*tile_data).inter_mode_rd_models)
            .as_mut_ptr()
            .offset(i as isize) as *mut InterModeRdModel;
        (*md).ready = 0;
        (*md).num = 0;
        (*md).dist_sum = 0 as f64;
        (*md).ld_sum = 0 as f64;
        (*md).sse_sum = 0 as f64;
        (*md).sse_sse_sum = 0 as f64;
        (*md).sse_ld_sum = 0 as f64;
        i += 1;
    }
}
unsafe extern "C-unwind" fn get_est_rate_dist(
    tile_data: *const TileDataEnc,
    bsize: BLOCK_SIZE,
    sse: i64,
    est_residue_cost: *mut i32,
    est_dist: *mut i64,
) -> i32 {
    let md: *const InterModeRdModel = &*((*tile_data).inter_mode_rd_models)
        .as_ptr()
        .offset(bsize as isize) as *const InterModeRdModel;
    if (*md).ready != 0 {
        if (sse as f64) < (*md).dist_mean {
            *est_residue_cost = 0;
            *est_dist = sse;
        } else {
            *est_dist = round((*md).dist_mean) as i64;
            let est_ld: f64 = (*md).a * sse as f64 + (*md).b;
            if fabs(est_ld) < 1e-2f64 {
                *est_residue_cost = i32::MAX / 2;
            } else {
                let est_residue_cost_dbl: f64 = (sse as f64 - (*md).dist_mean) / est_ld;
                if est_residue_cost_dbl < 0 as f64 {
                    *est_residue_cost = 0;
                } else {
                    *est_residue_cost =
                        (if (round(est_residue_cost_dbl) as i64) < (2147483647 / 2) as i64 {
                            round(est_residue_cost_dbl) as i64
                        } else {
                            (2147483647 / 2) as i64
                        }) as i32;
                }
            }
            if *est_residue_cost <= 0 {
                *est_residue_cost = 0;
                *est_dist = sse;
            }
        }
        return 1;
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_inter_mode_data_fit"
)]
pub unsafe extern "C-unwind" fn av1_inter_mode_data_fit(tile_data: *mut TileDataEnc, rdmult: i32) {
    let mut bsize: i32 = 0;
    while bsize < BLOCK_SIZES_ALL as i32 {
        let block_idx: i32 = inter_mode_data_block_idx(bsize as BLOCK_SIZE) as i32;
        let md: *mut InterModeRdModel = &raw mut *((*tile_data).inter_mode_rd_models)
            .as_mut_ptr()
            .offset(bsize as isize)
            as *mut InterModeRdModel;
        if !(block_idx == -1) {
            if !((*md).ready == 0 && (*md).num < 200 || (*md).ready == 1 && (*md).num < 64) {
                if (*md).ready == 0 {
                    (*md).dist_mean = (*md).dist_sum / (*md).num as f64;
                    (*md).ld_mean = (*md).ld_sum / (*md).num as f64;
                    (*md).sse_mean = (*md).sse_sum / (*md).num as f64;
                    (*md).sse_sse_mean = (*md).sse_sse_sum / (*md).num as f64;
                    (*md).sse_ld_mean = (*md).sse_ld_sum / (*md).num as f64;
                } else {
                    let factor: f64 = 3 as f64;
                    (*md).dist_mean = ((*md).dist_mean * factor
                        + (*md).dist_sum / (*md).num as f64)
                        / (factor + 1 as f64);
                    (*md).ld_mean = ((*md).ld_mean * factor + (*md).ld_sum / (*md).num as f64)
                        / (factor + 1 as f64);
                    (*md).sse_mean = ((*md).sse_mean * factor + (*md).sse_sum / (*md).num as f64)
                        / (factor + 1 as f64);
                    (*md).sse_sse_mean = ((*md).sse_sse_mean * factor
                        + (*md).sse_sse_sum / (*md).num as f64)
                        / (factor + 1 as f64);
                    (*md).sse_ld_mean = ((*md).sse_ld_mean * factor
                        + (*md).sse_ld_sum / (*md).num as f64)
                        / (factor + 1 as f64);
                }
                let my: f64 = (*md).ld_mean;
                let mx: f64 = (*md).sse_mean;
                let dx: f64 = sqrt((*md).sse_sse_mean) as f64;
                let dxy: f64 = (*md).sse_ld_mean;
                (*md).a = (dxy - mx * my) / (dx * dx - mx * mx);
                (*md).b = my - (*md).a * mx;
                (*md).ready = 1;
                (*md).num = 0;
                (*md).dist_sum = 0 as f64;
                (*md).ld_sum = 0 as f64;
                (*md).sse_sum = 0 as f64;
                (*md).sse_sse_sum = 0 as f64;
                (*md).sse_ld_sum = 0 as f64;
            }
        }
        bsize += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn inter_mode_data_push(
    tile_data: *mut TileDataEnc,
    bsize: BLOCK_SIZE,
    sse: i64,
    dist: i64,
    residue_cost: i32,
) {
    if residue_cost == 0 || sse == dist {
        return;
    }
    let block_idx: i32 = inter_mode_data_block_idx(bsize) as i32;
    if block_idx == -1 {
        return;
    }
    let rd_model: *mut InterModeRdModel = &raw mut *((*tile_data).inter_mode_rd_models)
        .as_mut_ptr()
        .offset(bsize as isize) as *mut InterModeRdModel;
    if (*rd_model).num < INTER_MODE_RD_DATA_OVERALL_SIZE {
        let ld: f64 = (sse - dist) as f64 * 1.0f64 / residue_cost as f64;
        (*rd_model).num += 1;
        (*rd_model).dist_sum += dist as f64;
        (*rd_model).ld_sum += ld;
        (*rd_model).sse_sum += sse as f64;
        (*rd_model).sse_sse_sum += sse as f64 * sse as f64;
        (*rd_model).sse_ld_sum += sse as f64 * ld;
    }
}
#[inline]
unsafe extern "C-unwind" fn inter_modes_info_push(
    inter_modes_info: *mut InterModesInfo,
    mode_rate: i32,
    sse: i64,
    rd: i64,
    rd_cost: *mut RD_STATS,
    rd_cost_y: *mut RD_STATS,
    rd_cost_uv: *mut RD_STATS,
    mbmi: *const MB_MODE_INFO,
) {
    let num: i32 = (*inter_modes_info).num;
    if cfg!(debug_assertions) as i32 != 0 && !(num < 1024) {
        crate::platform::ferrisma_assert_fail(
            b"num < MAX_INTER_MODES\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            474 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"inter_modes_info_push\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*inter_modes_info).mbmi_arr[num as usize] = *mbmi;
    (*inter_modes_info).mode_rate_arr[num as usize] = mode_rate;
    (*inter_modes_info).sse_arr[num as usize] = sse;
    (*inter_modes_info).est_rd_arr[num as usize] = rd;
    (*inter_modes_info).rd_cost_arr[num as usize] = *rd_cost;
    (*inter_modes_info).rd_cost_y_arr[num as usize] = *rd_cost_y;
    (*inter_modes_info).rd_cost_uv_arr[num as usize] = *rd_cost_uv;
    (*inter_modes_info).num += 1;
}
unsafe extern "C-unwind" fn compare_rd_idx_pair(
    a: *const core::ffi::c_void,
    b: *const core::ffi::c_void,
) -> i32 {
    if (*(a as *mut RdIdxPair)).rd == (*(b as *mut RdIdxPair)).rd {
        if (*(a as *mut RdIdxPair)).idx == (*(b as *mut RdIdxPair)).idx {
            return 0;
        } else if (*(a as *mut RdIdxPair)).idx > (*(b as *mut RdIdxPair)).idx {
            return 1;
        } else {
            return -1;
        }
    } else if (*(a as *const RdIdxPair)).rd > (*(b as *const RdIdxPair)).rd {
        return 1;
    } else {
        return -1;
    };
}
#[inline]
unsafe extern "C-unwind" fn inter_modes_info_sort(
    inter_modes_info: *const InterModesInfo,
    rd_idx_pair_arr: *mut RdIdxPair,
) {
    if (*inter_modes_info).num == 0 {
        return;
    }
    let mut i: i32 = 0;
    while i < (*inter_modes_info).num {
        (*rd_idx_pair_arr.offset(i as isize)).idx = i;
        (*rd_idx_pair_arr.offset(i as isize)).rd = (*inter_modes_info).est_rd_arr[i as usize];
        i += 1;
    }
    qsort(
        rd_idx_pair_arr as *mut core::ffi::c_void,
        (*inter_modes_info).num as usize,
        ::core::mem::size_of::<RdIdxPair>() as usize,
        Some(compare_rd_idx_pair),
    );
}
#[inline]
unsafe extern "C-unwind" fn init_comp_avg_est_rd(
    x: *mut macroblock,
    skip_cmp_using_top_cmp_avg_est_rd_lvl: i32,
) {
    if skip_cmp_using_top_cmp_avg_est_rd_lvl == 0 {
        return;
    }
    let mut j: i32 = 0;
    while j < TOP_COMP_AVG_EST_RD_COUNT {
        (*x).top_comp_avg_est_rd[j as usize] = i64::MAX as i64;
        j += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_horver_correlation_full_c"
)]
pub unsafe extern "C-unwind" fn av1_get_horver_correlation_full_c(
    diff: *const i16,
    stride: i32,
    width: i32,
    height: i32,
    hcorr: *mut f32,
    vcorr: *mut f32,
) {
    let mut x_sum: i64 = 0 as i64;
    let mut x2_sum: i64 = 0 as i64;
    let mut xy_sum: i64 = 0 as i64;
    let mut xz_sum: i64 = 0 as i64;
    let mut x_firstrow: i64 = 0 as i64;
    let mut x_finalrow: i64 = 0 as i64;
    let mut x_firstcol: i64 = 0 as i64;
    let mut x_finalcol: i64 = 0 as i64;
    let mut x2_firstrow: i64 = 0 as i64;
    let mut x2_finalrow: i64 = 0 as i64;
    let mut x2_firstcol: i64 = 0 as i64;
    let mut x2_finalcol: i64 = 0 as i64;
    x_sum += *diff.offset(0) as i64;
    x2_sum += (*diff.offset(0) as i32 * *diff.offset(0) as i32) as i64;
    x_firstrow += *diff.offset(0) as i64;
    x2_firstrow += (*diff.offset(0) as i32 * *diff.offset(0) as i32) as i64;
    let mut j: i32 = 1;
    while j < width {
        let x: i16 = *diff.offset(j as isize);
        let y: i16 = *diff.offset((j - 1) as isize);
        x_sum += x as i64;
        x_firstrow += x as i64;
        x2_sum += (x as i32 * x as i32) as i64;
        x2_firstrow += (x as i32 * x as i32) as i64;
        xy_sum += (x as i32 * y as i32) as i64;
        j += 1;
    }
    x_firstcol += *diff.offset(0) as i64;
    x2_firstcol += (*diff.offset(0) as i32 * *diff.offset(0) as i32) as i64;
    let mut i: i32 = 1;
    while i < height {
        let x_0: i16 = *diff.offset((i * stride) as isize);
        let z: i16 = *diff.offset(((i - 1) * stride) as isize);
        x_sum += x_0 as i64;
        x_firstcol += x_0 as i64;
        x2_sum += (x_0 as i32 * x_0 as i32) as i64;
        x2_firstcol += (x_0 as i32 * x_0 as i32) as i64;
        xz_sum += (x_0 as i32 * z as i32) as i64;
        i += 1;
    }
    let mut i_0: i32 = 1;
    while i_0 < height {
        let mut j_0: i32 = 1;
        while j_0 < width {
            let x_1: i16 = *diff.offset((i_0 * stride + j_0) as isize);
            let y_0: i16 = *diff.offset((i_0 * stride + j_0 - 1) as isize);
            let z_0: i16 = *diff.offset(((i_0 - 1) * stride + j_0) as isize);
            x_sum += x_1 as i64;
            x2_sum += (x_1 as i32 * x_1 as i32) as i64;
            xy_sum += (x_1 as i32 * y_0 as i32) as i64;
            xz_sum += (x_1 as i32 * z_0 as i32) as i64;
            j_0 += 1;
        }
        i_0 += 1;
    }
    let mut j_1: i32 = 0;
    while j_1 < width {
        x_finalrow += *diff.offset(((height - 1) * stride + j_1) as isize) as i64;
        x2_finalrow += (*diff.offset(((height - 1) * stride + j_1) as isize) as i32
            * *diff.offset(((height - 1) * stride + j_1) as isize) as i32)
            as i64;
        j_1 += 1;
    }
    let mut i_1: i32 = 0;
    while i_1 < height {
        x_finalcol += *diff.offset((i_1 * stride + width - 1) as isize) as i64;
        x2_finalcol += (*diff.offset((i_1 * stride + width - 1) as isize) as i32
            * *diff.offset((i_1 * stride + width - 1) as isize) as i32)
            as i64;
        i_1 += 1;
    }
    let xhor_sum: i64 = x_sum - x_finalcol;
    let xver_sum: i64 = x_sum - x_finalrow;
    let y_sum: i64 = x_sum - x_firstcol;
    let z_sum: i64 = x_sum - x_firstrow;
    let x2hor_sum: i64 = x2_sum - x2_finalcol;
    let x2ver_sum: i64 = x2_sum - x2_finalrow;
    let y2_sum: i64 = x2_sum - x2_firstcol;
    let z2_sum: i64 = x2_sum - x2_firstrow;
    let num_hor: f32 = (height * (width - 1)) as f32;
    let num_ver: f32 = ((height - 1) * width) as f32;
    let xhor_var_n: f32 = x2hor_sum as f32 - (xhor_sum * xhor_sum) as f32 / num_hor;
    let xver_var_n: f32 = x2ver_sum as f32 - (xver_sum * xver_sum) as f32 / num_ver;
    let y_var_n: f32 = y2_sum as f32 - (y_sum * y_sum) as f32 / num_hor;
    let z_var_n: f32 = z2_sum as f32 - (z_sum * z_sum) as f32 / num_ver;
    let xy_var_n: f32 = xy_sum as f32 - (xhor_sum * y_sum) as f32 / num_hor;
    let xz_var_n: f32 = xz_sum as f32 - (xver_sum * z_sum) as f32 / num_ver;
    if xhor_var_n > 0 as f32 && y_var_n > 0 as f32 {
        *hcorr = xy_var_n / sqrtf(xhor_var_n * y_var_n);
        *hcorr = if *hcorr < 0 as f32 { 0 as f32 } else { *hcorr };
    } else {
        *hcorr = 1.0f32;
    }
    if xver_var_n > 0 as f32 && z_var_n > 0 as f32 {
        *vcorr = xz_var_n / sqrtf(xver_var_n * z_var_n);
        *vcorr = if *vcorr < 0 as f32 { 0 as f32 } else { *vcorr };
    } else {
        *vcorr = 1.0f32;
    };
}
unsafe extern "C-unwind" fn get_variance_stats_hbd(
    x: *const MACROBLOCK,
    src_var: *mut i64,
    rec_var: *mut i64,
) {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let pd: *const macroblockd_plane =
        &*((*xd).plane).as_ptr().offset(AOM_PLANE_Y as isize) as *const macroblockd_plane;
    let p: *const macroblock_plane =
        &*((*x).plane).as_ptr().offset(AOM_PLANE_Y as isize) as *const macroblock_plane;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let bh: i32 = block_size_high[bsize as usize] as i32;
    let shift: i32 = 2 * ((*xd).bd - 8);
    *rec_var = aom_highbd_calc_variance_stat_c(
        (((*pd).dst.buf as usize) << 1) as *mut u16,
        (*pd).dst.stride,
        bw,
        bh,
    );
    *src_var = aom_highbd_calc_variance_stat_c(
        (((*p).src.buf as usize) << 1) as *mut u16,
        (*p).src.stride,
        bw,
        bh,
    );
    *rec_var = *rec_var + (1 << shift >> 1) as i64 >> shift;
    *src_var = *src_var + (1 << shift >> 1) as i64 >> shift;
}
unsafe extern "C-unwind" fn get_variance_stats(
    x: *const MACROBLOCK,
    src_var: *mut i64,
    rec_var: *mut i64,
) {
    if is_cur_buf_hbd(&(*x).e_mbd) != 0 {
        get_variance_stats_hbd(x, src_var, rec_var);
        return;
    }
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let pd: *const macroblockd_plane =
        &*((*xd).plane).as_ptr().offset(AOM_PLANE_Y as isize) as *const macroblockd_plane;
    let p: *const macroblock_plane =
        &*((*x).plane).as_ptr().offset(AOM_PLANE_Y as isize) as *const macroblock_plane;
    let bsize: BLOCK_SIZE = (*mbmi).bsize;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let bh: i32 = block_size_high[bsize as usize] as i32;
    *rec_var = aom_calc_variance_stat_c((*pd).dst.buf, (*pd).dst.stride, bw, bh);
    *src_var = aom_calc_variance_stat_c((*p).src.buf, (*p).src.stride, bw, bh);
}
unsafe extern "C-unwind" fn adjust_rdcost(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    rd_cost: *mut RD_STATS,
    is_inter_pred: bool,
) {
    if ((*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_IQ as i32 as u32
        || (*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_SSIMULACRA2 as i32 as u32)
        && is_inter_pred as i32 != 0
    {
        (*rd_cost).dist += (*rd_cost).dist >> 3;
        (*rd_cost).rdcost += (*rd_cost).rdcost >> 3;
        return;
    }
    if (*cpi).oxcf.algo_cfg.sharpness != 3 {
        return;
    }
    if frame_is_kf_gf_arf(cpi) != 0 {
        return;
    }
    let mut src_var: i64 = 0;
    let mut rec_var: i64 = 0;
    get_variance_stats(x, &raw mut src_var, &raw mut rec_var);
    if src_var <= rec_var {
        return;
    }
    let var_offset: i64 = src_var - rec_var;
    (*rd_cost).dist += var_offset;
    (*rd_cost).rdcost = ((*rd_cost).rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + (*rd_cost).dist * (1 << RDDIV_BITS) as i64;
}
unsafe extern "C-unwind" fn adjust_cost(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    rd_cost: *mut i64,
    is_inter_pred: bool,
) {
    if ((*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_IQ as i32 as u32
        || (*cpi).oxcf.tune_cfg.tuning as u32 == AOM_TUNE_SSIMULACRA2 as i32 as u32)
        && is_inter_pred as i32 != 0
    {
        *rd_cost += *rd_cost >> 3;
        return;
    }
    if (*cpi).oxcf.algo_cfg.sharpness != 3 {
        return;
    }
    if frame_is_kf_gf_arf(cpi) != 0 {
        return;
    }
    let mut src_var: i64 = 0;
    let mut rec_var: i64 = 0;
    get_variance_stats(x, &raw mut src_var, &raw mut rec_var);
    if src_var <= rec_var {
        return;
    }
    let var_offset: i64 = src_var - rec_var;
    *rd_cost += (0 as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + var_offset * (1 << RDDIV_BITS) as i64;
}
unsafe extern "C-unwind" fn get_sse(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    sse_y: *mut i64,
) -> i64 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let mut total_sse: i64 = 0 as i64;
    let mut plane: i32 = 0;
    while plane < num_planes {
        if plane != 0 && !(*xd).is_chroma_ref {
            break;
        }
        let p: *const macroblock_plane =
            &*((*x).plane).as_ptr().offset(plane as isize) as *const macroblock_plane;
        let pd: *const macroblockd_plane =
            &*((*xd).plane).as_ptr().offset(plane as isize) as *const macroblockd_plane;
        let bs: BLOCK_SIZE =
            get_plane_block_size((*mbmi).bsize, (*pd).subsampling_x, (*pd).subsampling_y)
                as BLOCK_SIZE;
        let mut sse: u32 = 0;
        let mut bw: i32 = 0;
        let mut bh: i32 = 0;
        let block_width: i32 = block_size_wide[bs as usize] as i32;
        let block_height: i32 = block_size_high[bs as usize] as i32;
        get_visible_dimensions(
            x,
            plane,
            bs,
            0,
            0,
            block_width,
            block_height,
            (*cpi).do_border_pad,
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
            bs,
            block_height,
            block_width,
            bh,
            bw,
        );
        total_sse += sse as i64;
        if plane == 0 && !sse_y.is_null() {
            *sse_y = sse as i64;
        }
        plane += 1;
    }
    total_sse <<= 4;
    return total_sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_block_error_c")]
pub unsafe extern "C-unwind" fn av1_block_error_c(
    coeff: *const tran_low_t,
    dqcoeff: *const tran_low_t,
    block_size: isize,
    ssz: *mut i64,
) -> i64 {
    let mut i: i32 = 0;
    let mut error: i64 = 0 as i64;
    let mut sqcoeff: i64 = 0 as i64;
    i = 0;
    while (i as isize) < block_size {
        let diff: i32 = *coeff.offset(i as isize) - *dqcoeff.offset(i as isize);
        error += (diff * diff) as i64;
        sqcoeff += (*coeff.offset(i as isize) * *coeff.offset(i as isize)) as i64;
        i += 1;
    }
    *ssz = sqcoeff;
    return error;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_block_error_lp_c")]
pub unsafe extern "C-unwind" fn av1_block_error_lp_c(
    coeff: *const i16,
    dqcoeff: *const i16,
    block_size: isize,
) -> i64 {
    let mut error: i64 = 0 as i64;
    let mut i: i32 = 0;
    while (i as isize) < block_size {
        let diff: i32 = *coeff.offset(i as isize) as i32 - *dqcoeff.offset(i as isize) as i32;
        error += (diff * diff) as i64;
        i += 1;
    }
    return error;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_block_error_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_block_error_c(
    coeff: *const tran_low_t,
    dqcoeff: *const tran_low_t,
    block_size: isize,
    ssz: *mut i64,
    bd: i32,
) -> i64 {
    let mut i: i32 = 0;
    let mut error: i64 = 0 as i64;
    let mut sqcoeff: i64 = 0 as i64;
    let shift: i32 = 2 * (bd - 8);
    let rounding: i32 = 1 << shift >> 1;
    i = 0;
    while (i as isize) < block_size {
        let diff: i64 = (*coeff.offset(i as isize) - *dqcoeff.offset(i as isize)) as i64;
        error += diff * diff;
        sqcoeff += *coeff.offset(i as isize) as i64 * *coeff.offset(i as isize) as i64;
        i += 1;
    }
    error = error + rounding as i64 >> shift;
    sqcoeff = sqcoeff + rounding as i64 >> shift;
    *ssz = sqcoeff;
    return error;
}
extern "C-unwind" fn conditional_skipintra(
    mode: PREDICTION_MODE,
    best_intra_mode: PREDICTION_MODE,
) -> i32 {
    if mode as i32 == D113_PRED as i32
        && best_intra_mode as i32 != V_PRED as i32
        && best_intra_mode as i32 != D135_PRED as i32
    {
        return 1;
    }
    if mode as i32 == D67_PRED as i32
        && best_intra_mode as i32 != V_PRED as i32
        && best_intra_mode as i32 != D45_PRED as i32
    {
        return 1;
    }
    if mode as i32 == D203_PRED as i32
        && best_intra_mode as i32 != H_PRED as i32
        && best_intra_mode as i32 != D45_PRED as i32
    {
        return 1;
    }
    if mode as i32 == D157_PRED as i32
        && best_intra_mode as i32 != H_PRED as i32
        && best_intra_mode as i32 != D135_PRED as i32
    {
        return 1;
    }
    return 0;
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
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            837 as u32,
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
#[inline]
unsafe extern "C-unwind" fn get_single_mode(
    this_mode: PREDICTION_MODE,
    ref_idx: i32,
) -> PREDICTION_MODE {
    return (if ref_idx != 0 {
        compound_ref1_mode(this_mode) as i32
    } else {
        compound_ref0_mode(this_mode) as i32
    }) as PREDICTION_MODE;
}
#[inline]
unsafe extern "C-unwind" fn estimate_ref_frame_costs(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    mode_costs: *const ModeCosts,
    segment_id: i32,
    ref_costs_single: *mut u32,
    ref_costs_comp: *mut [u32; 8],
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
        let mut ref_frame: i32 = 0;
        ref_frame = 0;
        while ref_frame < REF_FRAMES as i32 {
            memset(
                (*ref_costs_comp.offset(ref_frame as isize)).as_mut_ptr() as *mut core::ffi::c_void,
                0,
                (REF_FRAMES as i32 as usize).wrapping_mul(::core::mem::size_of::<u32>() as usize),
            );
            ref_frame += 1;
        }
    } else {
        let intra_inter_ctx: i32 = av1_get_intra_inter_context(xd);
        *ref_costs_single.offset(INTRA_FRAME as i32 as isize) =
            (*mode_costs).intra_inter_cost[intra_inter_ctx as usize][0] as u32;
        let base_cost: u32 = (*mode_costs).intra_inter_cost[intra_inter_ctx as usize][1] as u32;
        let mut i: i32 = LAST_FRAME as i32;
        while i <= ALTREF_FRAME as i32 {
            *ref_costs_single.offset(i as isize) = base_cost;
            i += 1;
        }
        let ctx_p1: i32 = av1_get_pred_context_single_ref_p1(xd) as i32;
        let ctx_p2: i32 = av1_get_pred_context_single_ref_p2(xd) as i32;
        let ctx_p3: i32 = av1_get_pred_context_single_ref_p3(xd) as i32;
        let ctx_p4: i32 = av1_get_pred_context_single_ref_p4(xd) as i32;
        let ctx_p5: i32 = av1_get_pred_context_single_ref_p5(xd) as i32;
        let ctx_p6: i32 = av1_get_pred_context_single_ref_p6(xd) as i32;
        let fresh10 = &raw mut *ref_costs_single.offset(LAST_FRAME as i32 as isize);
        *fresh10 =
            (*fresh10).wrapping_add((*mode_costs).single_ref_cost[ctx_p1 as usize][0][0] as u32);
        let fresh11 = &raw mut *ref_costs_single.offset(LAST2_FRAME as i32 as isize);
        *fresh11 =
            (*fresh11).wrapping_add((*mode_costs).single_ref_cost[ctx_p1 as usize][0][0] as u32);
        let fresh12 = &raw mut *ref_costs_single.offset(LAST3_FRAME as i32 as isize);
        *fresh12 =
            (*fresh12).wrapping_add((*mode_costs).single_ref_cost[ctx_p1 as usize][0][0] as u32);
        let fresh13 = &raw mut *ref_costs_single.offset(GOLDEN_FRAME as i32 as isize);
        *fresh13 =
            (*fresh13).wrapping_add((*mode_costs).single_ref_cost[ctx_p1 as usize][0][0] as u32);
        let fresh14 = &raw mut *ref_costs_single.offset(BWDREF_FRAME as i32 as isize);
        *fresh14 =
            (*fresh14).wrapping_add((*mode_costs).single_ref_cost[ctx_p1 as usize][0][1] as u32);
        let fresh15 = &raw mut *ref_costs_single.offset(ALTREF2_FRAME as i32 as isize);
        *fresh15 =
            (*fresh15).wrapping_add((*mode_costs).single_ref_cost[ctx_p1 as usize][0][1] as u32);
        let fresh16 = &raw mut *ref_costs_single.offset(ALTREF_FRAME as i32 as isize);
        *fresh16 =
            (*fresh16).wrapping_add((*mode_costs).single_ref_cost[ctx_p1 as usize][0][1] as u32);
        let fresh17 = &raw mut *ref_costs_single.offset(LAST_FRAME as i32 as isize);
        *fresh17 =
            (*fresh17).wrapping_add((*mode_costs).single_ref_cost[ctx_p3 as usize][2][0] as u32);
        let fresh18 = &raw mut *ref_costs_single.offset(LAST2_FRAME as i32 as isize);
        *fresh18 =
            (*fresh18).wrapping_add((*mode_costs).single_ref_cost[ctx_p3 as usize][2][0] as u32);
        let fresh19 = &raw mut *ref_costs_single.offset(LAST3_FRAME as i32 as isize);
        *fresh19 =
            (*fresh19).wrapping_add((*mode_costs).single_ref_cost[ctx_p3 as usize][2][1] as u32);
        let fresh20 = &raw mut *ref_costs_single.offset(GOLDEN_FRAME as i32 as isize);
        *fresh20 =
            (*fresh20).wrapping_add((*mode_costs).single_ref_cost[ctx_p3 as usize][2][1] as u32);
        let fresh21 = &raw mut *ref_costs_single.offset(BWDREF_FRAME as i32 as isize);
        *fresh21 =
            (*fresh21).wrapping_add((*mode_costs).single_ref_cost[ctx_p2 as usize][1][0] as u32);
        let fresh22 = &raw mut *ref_costs_single.offset(ALTREF2_FRAME as i32 as isize);
        *fresh22 =
            (*fresh22).wrapping_add((*mode_costs).single_ref_cost[ctx_p2 as usize][1][0] as u32);
        let fresh23 = &raw mut *ref_costs_single.offset(ALTREF_FRAME as i32 as isize);
        *fresh23 =
            (*fresh23).wrapping_add((*mode_costs).single_ref_cost[ctx_p2 as usize][1][1] as u32);
        let fresh24 = &raw mut *ref_costs_single.offset(LAST_FRAME as i32 as isize);
        *fresh24 =
            (*fresh24).wrapping_add((*mode_costs).single_ref_cost[ctx_p4 as usize][3][0] as u32);
        let fresh25 = &raw mut *ref_costs_single.offset(LAST2_FRAME as i32 as isize);
        *fresh25 =
            (*fresh25).wrapping_add((*mode_costs).single_ref_cost[ctx_p4 as usize][3][1] as u32);
        let fresh26 = &raw mut *ref_costs_single.offset(LAST3_FRAME as i32 as isize);
        *fresh26 =
            (*fresh26).wrapping_add((*mode_costs).single_ref_cost[ctx_p5 as usize][4][0] as u32);
        let fresh27 = &raw mut *ref_costs_single.offset(GOLDEN_FRAME as i32 as isize);
        *fresh27 =
            (*fresh27).wrapping_add((*mode_costs).single_ref_cost[ctx_p5 as usize][4][1] as u32);
        let fresh28 = &raw mut *ref_costs_single.offset(BWDREF_FRAME as i32 as isize);
        *fresh28 =
            (*fresh28).wrapping_add((*mode_costs).single_ref_cost[ctx_p6 as usize][5][0] as u32);
        let fresh29 = &raw mut *ref_costs_single.offset(ALTREF2_FRAME as i32 as isize);
        *fresh29 =
            (*fresh29).wrapping_add((*mode_costs).single_ref_cost[ctx_p6 as usize][5][1] as u32);
        if (*cm).current_frame.reference_mode as i32 != SINGLE_REFERENCE as i32 {
            let bwdref_comp_ctx_p: i32 = av1_get_pred_context_comp_bwdref_p(xd) as i32;
            let bwdref_comp_ctx_p1: i32 = av1_get_pred_context_comp_bwdref_p1(xd) as i32;
            let ref_comp_ctx_p: i32 = av1_get_pred_context_comp_ref_p(xd) as i32;
            let ref_comp_ctx_p1: i32 = av1_get_pred_context_comp_ref_p1(xd) as i32;
            let ref_comp_ctx_p2: i32 = av1_get_pred_context_comp_ref_p2(xd) as i32;
            let comp_ref_type_ctx: i32 = av1_get_comp_reference_type_context(xd) as i32;
            let mut ref_bicomp_costs: [u32; 8] = [0 as u32, 0, 0, 0, 0, 0, 0, 0];
            ref_bicomp_costs[GOLDEN_FRAME as i32 as usize] = base_cost.wrapping_add(
                (*mode_costs).comp_ref_type_cost[comp_ref_type_ctx as usize][1] as u32,
            );
            ref_bicomp_costs[LAST3_FRAME as i32 as usize] =
                ref_bicomp_costs[GOLDEN_FRAME as i32 as usize];
            ref_bicomp_costs[LAST2_FRAME as i32 as usize] =
                ref_bicomp_costs[LAST3_FRAME as i32 as usize];
            ref_bicomp_costs[LAST_FRAME as i32 as usize] =
                ref_bicomp_costs[LAST2_FRAME as i32 as usize];
            ref_bicomp_costs[ALTREF2_FRAME as i32 as usize] = 0 as u32;
            ref_bicomp_costs[BWDREF_FRAME as i32 as usize] =
                ref_bicomp_costs[ALTREF2_FRAME as i32 as usize];
            ref_bicomp_costs[ALTREF_FRAME as i32 as usize] = 0 as u32;
            ref_bicomp_costs[LAST_FRAME as i32 as usize] = (ref_bicomp_costs
                [LAST_FRAME as i32 as usize])
                .wrapping_add((*mode_costs).comp_ref_cost[ref_comp_ctx_p as usize][0][0] as u32);
            ref_bicomp_costs[LAST2_FRAME as i32 as usize] = (ref_bicomp_costs
                [LAST2_FRAME as i32 as usize])
                .wrapping_add((*mode_costs).comp_ref_cost[ref_comp_ctx_p as usize][0][0] as u32);
            ref_bicomp_costs[LAST3_FRAME as i32 as usize] = (ref_bicomp_costs
                [LAST3_FRAME as i32 as usize])
                .wrapping_add((*mode_costs).comp_ref_cost[ref_comp_ctx_p as usize][0][1] as u32);
            ref_bicomp_costs[GOLDEN_FRAME as i32 as usize] = (ref_bicomp_costs
                [GOLDEN_FRAME as i32 as usize])
                .wrapping_add((*mode_costs).comp_ref_cost[ref_comp_ctx_p as usize][0][1] as u32);
            ref_bicomp_costs[LAST_FRAME as i32 as usize] = (ref_bicomp_costs
                [LAST_FRAME as i32 as usize])
                .wrapping_add((*mode_costs).comp_ref_cost[ref_comp_ctx_p1 as usize][1][0] as u32);
            ref_bicomp_costs[LAST2_FRAME as i32 as usize] = (ref_bicomp_costs
                [LAST2_FRAME as i32 as usize])
                .wrapping_add((*mode_costs).comp_ref_cost[ref_comp_ctx_p1 as usize][1][1] as u32);
            ref_bicomp_costs[LAST3_FRAME as i32 as usize] = (ref_bicomp_costs
                [LAST3_FRAME as i32 as usize])
                .wrapping_add((*mode_costs).comp_ref_cost[ref_comp_ctx_p2 as usize][2][0] as u32);
            ref_bicomp_costs[GOLDEN_FRAME as i32 as usize] = (ref_bicomp_costs
                [GOLDEN_FRAME as i32 as usize])
                .wrapping_add((*mode_costs).comp_ref_cost[ref_comp_ctx_p2 as usize][2][1] as u32);
            ref_bicomp_costs[BWDREF_FRAME as i32 as usize] =
                (ref_bicomp_costs[BWDREF_FRAME as i32 as usize]).wrapping_add(
                    (*mode_costs).comp_bwdref_cost[bwdref_comp_ctx_p as usize][0][0] as u32,
                );
            ref_bicomp_costs[ALTREF2_FRAME as i32 as usize] =
                (ref_bicomp_costs[ALTREF2_FRAME as i32 as usize]).wrapping_add(
                    (*mode_costs).comp_bwdref_cost[bwdref_comp_ctx_p as usize][0][0] as u32,
                );
            ref_bicomp_costs[ALTREF_FRAME as i32 as usize] =
                (ref_bicomp_costs[ALTREF_FRAME as i32 as usize]).wrapping_add(
                    (*mode_costs).comp_bwdref_cost[bwdref_comp_ctx_p as usize][0][1] as u32,
                );
            ref_bicomp_costs[BWDREF_FRAME as i32 as usize] =
                (ref_bicomp_costs[BWDREF_FRAME as i32 as usize]).wrapping_add(
                    (*mode_costs).comp_bwdref_cost[bwdref_comp_ctx_p1 as usize][1][0] as u32,
                );
            ref_bicomp_costs[ALTREF2_FRAME as i32 as usize] =
                (ref_bicomp_costs[ALTREF2_FRAME as i32 as usize]).wrapping_add(
                    (*mode_costs).comp_bwdref_cost[bwdref_comp_ctx_p1 as usize][1][1] as u32,
                );
            let mut ref0: i32 = 0;
            let mut ref1: i32 = 0;
            ref0 = LAST_FRAME as i32;
            while ref0 <= GOLDEN_FRAME as i32 {
                ref1 = BWDREF_FRAME as i32;
                while ref1 <= ALTREF_FRAME as i32 {
                    (*ref_costs_comp.offset(ref0 as isize))[ref1 as usize] = (ref_bicomp_costs
                        [ref0 as usize])
                        .wrapping_add(ref_bicomp_costs[ref1 as usize]);
                    ref1 += 1;
                }
                ref0 += 1;
            }
            let uni_comp_ref_ctx_p: i32 = av1_get_pred_context_uni_comp_ref_p(xd) as i32;
            let uni_comp_ref_ctx_p1: i32 = av1_get_pred_context_uni_comp_ref_p1(xd) as i32;
            let uni_comp_ref_ctx_p2: i32 = av1_get_pred_context_uni_comp_ref_p2(xd) as i32;
            (*ref_costs_comp.offset(LAST_FRAME as i32 as isize))[LAST2_FRAME as i32 as usize] =
                base_cost
                    .wrapping_add(
                        (*mode_costs).comp_ref_type_cost[comp_ref_type_ctx as usize][0] as u32,
                    )
                    .wrapping_add(
                        (*mode_costs).uni_comp_ref_cost[uni_comp_ref_ctx_p as usize][0][0] as u32,
                    )
                    .wrapping_add(
                        (*mode_costs).uni_comp_ref_cost[uni_comp_ref_ctx_p1 as usize][1][0] as u32,
                    );
            (*ref_costs_comp.offset(LAST_FRAME as i32 as isize))[LAST3_FRAME as i32 as usize] =
                base_cost
                    .wrapping_add(
                        (*mode_costs).comp_ref_type_cost[comp_ref_type_ctx as usize][0] as u32,
                    )
                    .wrapping_add(
                        (*mode_costs).uni_comp_ref_cost[uni_comp_ref_ctx_p as usize][0][0] as u32,
                    )
                    .wrapping_add(
                        (*mode_costs).uni_comp_ref_cost[uni_comp_ref_ctx_p1 as usize][1][1] as u32,
                    )
                    .wrapping_add(
                        (*mode_costs).uni_comp_ref_cost[uni_comp_ref_ctx_p2 as usize][2][0] as u32,
                    );
            (*ref_costs_comp.offset(LAST_FRAME as i32 as isize))[GOLDEN_FRAME as i32 as usize] =
                base_cost
                    .wrapping_add(
                        (*mode_costs).comp_ref_type_cost[comp_ref_type_ctx as usize][0] as u32,
                    )
                    .wrapping_add(
                        (*mode_costs).uni_comp_ref_cost[uni_comp_ref_ctx_p as usize][0][0] as u32,
                    )
                    .wrapping_add(
                        (*mode_costs).uni_comp_ref_cost[uni_comp_ref_ctx_p1 as usize][1][1] as u32,
                    )
                    .wrapping_add(
                        (*mode_costs).uni_comp_ref_cost[uni_comp_ref_ctx_p2 as usize][2][1] as u32,
                    );
            (*ref_costs_comp.offset(BWDREF_FRAME as i32 as isize))[ALTREF_FRAME as i32 as usize] =
                base_cost
                    .wrapping_add(
                        (*mode_costs).comp_ref_type_cost[comp_ref_type_ctx as usize][0] as u32,
                    )
                    .wrapping_add(
                        (*mode_costs).uni_comp_ref_cost[uni_comp_ref_ctx_p as usize][0][1] as u32,
                    );
        } else {
            let mut ref0_0: i32 = 0;
            let mut ref1_0: i32 = 0;
            ref0_0 = LAST_FRAME as i32;
            while ref0_0 <= GOLDEN_FRAME as i32 {
                ref1_0 = BWDREF_FRAME as i32;
                while ref1_0 <= ALTREF_FRAME as i32 {
                    (*ref_costs_comp.offset(ref0_0 as isize))[ref1_0 as usize] = 512 as u32;
                    ref1_0 += 1;
                }
                ref0_0 += 1;
            }
            (*ref_costs_comp.offset(LAST_FRAME as i32 as isize))[LAST2_FRAME as i32 as usize] =
                512 as u32;
            (*ref_costs_comp.offset(LAST_FRAME as i32 as isize))[LAST3_FRAME as i32 as usize] =
                512 as u32;
            (*ref_costs_comp.offset(LAST_FRAME as i32 as isize))[GOLDEN_FRAME as i32 as usize] =
                512 as u32;
            (*ref_costs_comp.offset(BWDREF_FRAME as i32 as isize))[ALTREF_FRAME as i32 as usize] =
                512 as u32;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn store_coding_context(
    x: *mut MACROBLOCK,
    ctx: *mut PICK_MODE_CONTEXT,
    skippable: i32,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    (*ctx).rd_stats.skip_txfm = (*x).txfm_search_info.skip_txfm;
    (*ctx).skippable = skippable;
    (*ctx).mic = **((*xd).mi).offset(0);
    av1_copy_mbmi_ext_to_mbmi_ext_frame(
        &raw mut (*ctx).mbmi_ext_best,
        &raw mut (*x).mbmi_ext,
        av1_ref_frame_type(((**((*xd).mi).offset(0)).ref_frame).as_mut_ptr()) as u8,
    );
}
#[inline]
unsafe extern "C-unwind" fn setup_buffer_ref_mvs_inter(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    ref_frame: MV_REFERENCE_FRAME,
    block_size: BLOCK_SIZE,
    yv12_mb: *mut [buf_2d; 3],
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let scaled_ref_frame: *const YV12_BUFFER_CONFIG =
        av1_get_scaled_ref_frame(cpi as *const AV1_COMP, ref_frame as i32);
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mbmi_ext: *mut MB_MODE_INFO_EXT = &raw mut (*x).mbmi_ext;
    let sf: *const scale_factors =
        get_ref_scale_factors_const(cm, ref_frame) as *const scale_factors;
    let yv12: *const YV12_BUFFER_CONFIG = get_ref_frame_yv12_buf(cm, ref_frame);
    if cfg!(debug_assertions) as i32 != 0 && yv12.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"yv12 != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            1060 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"setup_buffer_ref_mvs_inter\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if !scaled_ref_frame.is_null() {
        av1_setup_pred_block(
            xd,
            (*yv12_mb.offset(ref_frame as isize)).as_mut_ptr(),
            scaled_ref_frame,
            0 as *const scale_factors,
            0 as *const scale_factors,
            num_planes,
        );
    } else {
        av1_setup_pred_block(
            xd,
            (*yv12_mb.offset(ref_frame as isize)).as_mut_ptr(),
            yv12,
            sf,
            sf,
            num_planes,
        );
    }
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
    av1_mv_pred(
        cpi as *const AV1_COMP,
        x,
        (*yv12_mb.offset(ref_frame as isize))[0].buf,
        (*yv12_mb.offset(ref_frame as isize))[0].stride,
        ref_frame as i32,
        block_size,
    );
    if !scaled_ref_frame.is_null() {
        av1_setup_pred_block(
            xd,
            (*yv12_mb.offset(ref_frame as isize)).as_mut_ptr(),
            yv12,
            sf,
            sf,
            num_planes,
        );
    }
}
pub const LEFT_TOP_MARGIN: i32 = AOM_BORDER_IN_PIXELS - AOM_INTERP_EXTEND << 3;
pub const RIGHT_BOTTOM_MARGIN: i32 = AOM_BORDER_IN_PIXELS - AOM_INTERP_EXTEND << 3;
#[inline]
unsafe extern "C-unwind" fn clamp_mv2(mv: *mut MV, xd: *const MACROBLOCKD) {
    let mv_limits: SubpelMvLimits = {
        let init = SubpelMvLimits {
            col_min: (*xd).mb_to_left_edge - LEFT_TOP_MARGIN,
            col_max: (*xd).mb_to_right_edge + RIGHT_BOTTOM_MARGIN,
            row_min: (*xd).mb_to_top_edge - LEFT_TOP_MARGIN,
            row_max: (*xd).mb_to_bottom_edge + RIGHT_BOTTOM_MARGIN,
        };
        init
    };
    clamp_mv(mv, &mv_limits);
}
#[inline(always)]
unsafe extern "C-unwind" fn skip_repeated_mv(
    cm: *const AV1_COMMON,
    x: *const MACROBLOCK,
    this_mode: PREDICTION_MODE,
    ref_frames: *const MV_REFERENCE_FRAME,
    search_state: *mut InterModeSearchState,
) -> i32 {
    let is_comp_pred: i32 = (*ref_frames.offset(1) as i32 > INTRA_FRAME as i32) as i32;
    let ref_frame_type: u8 = av1_ref_frame_type(ref_frames as *const MV_REFERENCE_FRAME) as u8;
    let mbmi_ext: *const MB_MODE_INFO_EXT = &(*x).mbmi_ext;
    let ref_mv_count: i32 = (*mbmi_ext).ref_mv_count[ref_frame_type as usize] as i32;
    let mut compare_mode: PREDICTION_MODE = MB_MODE_COUNT as i32 as PREDICTION_MODE;
    if is_comp_pred == 0 {
        if this_mode as i32 == NEARMV as i32 {
            if ref_mv_count == 0 {
                compare_mode = NEARESTMV as i32 as PREDICTION_MODE;
            }
            if ref_mv_count == 1
                && (*cm).global_motion[*ref_frames.offset(0) as usize].wmtype as i32
                    <= TRANSLATION as i32
            {
                compare_mode = GLOBALMV as i32 as PREDICTION_MODE;
            }
        }
        if this_mode as i32 == GLOBALMV as i32 {
            if ref_mv_count == 0
                && (*cm).global_motion[*ref_frames.offset(0) as usize].wmtype as i32
                    <= TRANSLATION as i32
            {
                compare_mode = NEARESTMV as i32 as PREDICTION_MODE;
            }
            if ref_mv_count == 1 {
                compare_mode = NEARMV as i32 as PREDICTION_MODE;
            }
        }
        if compare_mode as i32 != MB_MODE_COUNT as i32 {
            if (*search_state).modelled_rd[compare_mode as usize][0][*ref_frames.offset(0) as usize]
                != i64::MAX as i64
            {
                let mode_ctx: i16 = av1_mode_context_analyzer(
                    ((*mbmi_ext).mode_context).as_ptr(),
                    ref_frames as *const MV_REFERENCE_FRAME,
                ) as i16;
                let compare_cost: i32 =
                    cost_mv_ref(&(*x).mode_costs, compare_mode, mode_ctx) as i32;
                let this_cost: i32 = cost_mv_ref(&(*x).mode_costs, this_mode, mode_ctx) as i32;
                if this_cost > compare_cost {
                    (*search_state).modelled_rd[this_mode as usize][0]
                        [*ref_frames.offset(0) as usize] = (*search_state).modelled_rd
                        [compare_mode as usize][0][*ref_frames.offset(0) as usize];
                    return 1;
                }
            }
        }
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn clamp_and_check_mv(
    out_mv: *mut int_mv,
    in_mv: int_mv,
    cm: *const AV1_COMMON,
    x: *const MACROBLOCK,
) -> i32 {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    *out_mv = in_mv;
    lower_mv_precision(
        &raw mut (*out_mv).as_mv,
        (*cm).features.allow_high_precision_mv as i32,
        (*cm).features.cur_frame_force_integer_mv as i32,
    );
    clamp_mv2(&raw mut (*out_mv).as_mv, xd);
    return av1_is_fullmv_in_range(
        &(*x).mv_limits,
        get_fullmv_from_mv(&raw mut (*out_mv).as_mv),
    );
}
#[inline]
unsafe extern "C-unwind" fn clamp_mv_in_range(x: *mut MACROBLOCK, mv: *mut int_mv, ref_idx: i32) {
    let ref_mv: int_mv = av1_get_ref_mv(x, ref_idx) as int_mv;
    let mut mv_limits: SubpelMvLimits = SubpelMvLimits {
        col_min: 0,
        col_max: 0,
        row_min: 0,
        row_max: 0,
    };
    av1_set_subpel_mv_search_range(&raw mut mv_limits, &raw mut (*x).mv_limits, &ref_mv.as_mv);
    clamp_mv(&raw mut (*mv).as_mv, &raw mut mv_limits);
}
unsafe extern "C-unwind" fn handle_newmv(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    cur_mv: *mut int_mv,
    rate_mv: *mut i32,
    args: *mut HandleInterModeArgs,
    mode_info: *mut inter_mode_info,
) -> i64 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let is_comp_pred: i32 = has_second_ref(mbmi) as i32;
    let this_mode: PREDICTION_MODE = (*mbmi).mode;
    let refs: [i32; 2] = [
        (*mbmi).ref_frame[0] as i32,
        if ((*mbmi).ref_frame[1] as i32) < 0 {
            0
        } else {
            (*mbmi).ref_frame[1] as i32
        },
    ];
    let ref_mv_idx: i32 = (*mbmi).ref_mv_idx() as i32;
    if is_comp_pred != 0 {
        let valid_mv0: i32 =
            (*((*args).single_newmv_valid).offset(ref_mv_idx as isize))[refs[0] as usize];
        let valid_mv1: i32 =
            (*((*args).single_newmv_valid).offset(ref_mv_idx as isize))[refs[1] as usize];
        if this_mode as i32 == NEW_NEWMV as i32 {
            if valid_mv0 != 0 {
                (*cur_mv.offset(0)).as_int =
                    (*((*args).single_newmv).offset(ref_mv_idx as isize))[refs[0] as usize].as_int;
                clamp_mv_in_range(x, &raw mut *cur_mv.offset(0), 0);
            }
            if valid_mv1 != 0 {
                (*cur_mv.offset(1)).as_int =
                    (*((*args).single_newmv).offset(ref_mv_idx as isize))[refs[1] as usize].as_int;
                clamp_mv_in_range(x, &raw mut *cur_mv.offset(1), 1);
            }
            *rate_mv = 0;
            let mut i: i32 = 0;
            while i < 2 {
                let ref_mv: int_mv = av1_get_ref_mv(x, i) as int_mv;
                *rate_mv += av1_mv_bit_cost(
                    &raw mut (*cur_mv.offset(i as isize)).as_mv,
                    &ref_mv.as_mv,
                    ((*(*x).mv_costs).nmv_joint_cost).as_mut_ptr(),
                    (*(*x).mv_costs).mv_cost_stack as *const *mut i32,
                    MV_COST_WEIGHT,
                );
                i += 1;
            }
        } else if this_mode as i32 == NEAREST_NEWMV as i32 || this_mode as i32 == NEAR_NEWMV as i32
        {
            if valid_mv1 != 0 {
                (*cur_mv.offset(1)).as_int =
                    (*((*args).single_newmv).offset(ref_mv_idx as isize))[refs[1] as usize].as_int;
                clamp_mv_in_range(x, &raw mut *cur_mv.offset(1), 1);
            }
            let ref_mv_0: int_mv = av1_get_ref_mv(x, 1) as int_mv;
            *rate_mv = av1_mv_bit_cost(
                &raw mut (*cur_mv.offset(1)).as_mv,
                &ref_mv_0.as_mv,
                ((*(*x).mv_costs).nmv_joint_cost).as_mut_ptr(),
                (*(*x).mv_costs).mv_cost_stack as *const *mut i32,
                MV_COST_WEIGHT,
            );
        } else {
            if cfg!(debug_assertions) as i32 != 0
                && !(this_mode as i32 == NEW_NEARESTMV as i32
                    || this_mode as i32 == NEW_NEARMV as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"this_mode == NEW_NEARESTMV || this_mode == NEW_NEARMV\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                    1227 as u32,
                    (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                        *b"handle_newmv\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if valid_mv0 != 0 {
                (*cur_mv.offset(0)).as_int =
                    (*((*args).single_newmv).offset(ref_mv_idx as isize))[refs[0] as usize].as_int;
                clamp_mv_in_range(x, &raw mut *cur_mv.offset(0), 0);
            }
            let ref_mv_1: int_mv = av1_get_ref_mv(x, 0) as int_mv;
            *rate_mv = av1_mv_bit_cost(
                &raw mut (*cur_mv.offset(0)).as_mv,
                &ref_mv_1.as_mv,
                ((*(*x).mv_costs).nmv_joint_cost).as_mut_ptr(),
                (*(*x).mv_costs).mv_cost_stack as *const *mut i32,
                MV_COST_WEIGHT,
            );
        }
    } else {
        let ref_idx: i32 = 0;
        let mut search_range: i32 = i32::MAX;
        if (*cpi).sf.mv_sf.reduce_search_range != 0 && (*mbmi).ref_mv_idx() as i32 > 0 {
            let ref_mv_2: MV = (av1_get_ref_mv(x, ref_idx)).as_mv as MV;
            let mut min_mv_diff: i32 = i32::MAX;
            let mut best_match: i32 = -1;
            let mut prev_ref_mv: [MV; 2] = [
                {
                    let init = mv {
                        row: 0 as i16,
                        col: 0,
                    };
                    init
                },
                mv { row: 0, col: 0 },
            ];
            let mut idx: i32 = 0;
            while idx < (*mbmi).ref_mv_idx() as i32 {
                prev_ref_mv[idx as usize] = (av1_get_ref_mv_from_stack(
                    ref_idx,
                    ((*mbmi).ref_frame).as_mut_ptr(),
                    idx,
                    &raw mut (*x).mbmi_ext,
                ))
                .as_mv;
                let ref_mv_diff: i32 =
                    if abs(ref_mv_2.row as i32 - prev_ref_mv[idx as usize].row as i32)
                        > abs(ref_mv_2.col as i32 - prev_ref_mv[idx as usize].col as i32)
                    {
                        abs(ref_mv_2.row as i32 - prev_ref_mv[idx as usize].row as i32) as i32
                    } else {
                        abs(ref_mv_2.col as i32 - prev_ref_mv[idx as usize].col as i32) as i32
                    };
                if min_mv_diff > ref_mv_diff {
                    min_mv_diff = ref_mv_diff;
                    best_match = idx;
                }
                idx += 1;
            }
            if min_mv_diff < 16 << 3 {
                if (*((*args).single_newmv_valid).offset(best_match as isize))[refs[0] as usize]
                    != 0
                {
                    search_range = min_mv_diff;
                    search_range +=
                        if abs((*((*args).single_newmv).offset(best_match as isize))
                            [refs[0] as usize]
                            .as_mv
                            .row as i32
                            - prev_ref_mv[best_match as usize].row as i32)
                            > abs((*((*args).single_newmv).offset(best_match as isize))
                                [refs[0] as usize]
                                .as_mv
                                .col as i32
                                - prev_ref_mv[best_match as usize].col as i32)
                        {
                            abs((*((*args).single_newmv).offset(best_match as isize))
                                [refs[0] as usize]
                                .as_mv
                                .row as i32
                                - prev_ref_mv[best_match as usize].row as i32)
                        } else {
                            abs((*((*args).single_newmv).offset(best_match as isize))
                                [refs[0] as usize]
                                .as_mv
                                .col as i32
                                - prev_ref_mv[best_match as usize].col as i32)
                        };
                    search_range = search_range + 4 >> 3;
                }
            }
        }
        let mut best_mv: int_mv = int_mv { as_int: 0 };
        av1_single_motion_search(
            cpi,
            x,
            bsize,
            ref_idx,
            rate_mv,
            search_range,
            mode_info,
            &raw mut best_mv,
            args as *mut HandleInterModeArgs,
        );
        if best_mv.as_int == INVALID_MV as u32 {
            return i64::MAX as i64;
        }
        (*((*args).single_newmv).offset(ref_mv_idx as isize))[refs[0] as usize] = best_mv;
        (*((*args).single_newmv_rate).offset(ref_mv_idx as isize))[refs[0] as usize] = *rate_mv;
        (*((*args).single_newmv_valid).offset(ref_mv_idx as isize))[refs[0] as usize] = 1;
        (*cur_mv.offset(0)).as_int = best_mv.as_int;
        if (*mode_info.offset((*mbmi).ref_mv_idx() as isize)).skip != 0 {
            return i64::MAX as i64;
        }
    }
    return 0 as i64;
}
#[inline]
unsafe extern "C-unwind" fn update_mode_start_end_index(
    cpi: *const AV1_COMP,
    mbmi: *const MB_MODE_INFO,
    mode_index_start: *mut i32,
    mode_index_end: *mut i32,
    last_motion_mode_allowed: i32,
    interintra_allowed: i32,
    eval_motion_mode: i32,
) {
    *mode_index_start = SIMPLE_TRANSLATION as i32;
    *mode_index_end = last_motion_mode_allowed + interintra_allowed;
    if (*cpi).sf.winner_mode_sf.motion_mode_for_winner_cand != 0 {
        if eval_motion_mode == 0 {
            *mode_index_end = SIMPLE_TRANSLATION as i32;
        } else {
            *mode_index_start = 1;
        }
    }
    if (*cpi).sf.inter_sf.extra_prune_warped != 0 && (*mbmi).bsize as i32 > BLOCK_16X16 as i32 {
        *mode_index_end = SIMPLE_TRANSLATION as i32;
    }
}
#[inline]
unsafe extern "C-unwind" fn scale_rdstats(rd_stats: *mut RD_STATS, rd_scale_pct: f64) {
    if rd_stats.is_null() {
        return;
    }
    (*rd_stats).rate += (rd_scale_pct * (*rd_stats).rate as f64 + 0.5f64) as i32;
    (*rd_stats).dist += (rd_scale_pct * (*rd_stats).dist as f64 + 0.5f64) as i64;
    (*rd_stats).sse += (rd_scale_pct * (*rd_stats).sse as f64 + 0.5f64) as i64;
    (*rd_stats).zero_rate += (rd_scale_pct * (*rd_stats).zero_rate as f64 + 0.5f64) as i32;
}
#[inline]
unsafe extern "C-unwind" fn increase_motion_mode_rdstats(
    cpi: *const AV1_COMP,
    this_mbmi: *const MB_MODE_INFO,
    rd_stats: *mut RD_STATS,
    rd_stats_y: *mut RD_STATS,
    rd_stats_uv: *mut RD_STATS,
) {
    if (*rd_stats).rate == i32::MAX
        || !rd_stats_y.is_null() && (*rd_stats_y).rate == i32::MAX
        || !rd_stats_uv.is_null() && (*rd_stats_uv).rate == i32::MAX
    {
        return;
    }
    let inter_sf: *const INTER_MODE_SPEED_FEATURES = &(*cpi).sf.inter_sf;
    let mut rd_bias_scale: f64 = 0.0f64;
    if (*this_mbmi).motion_mode as i32 == WARPED_CAUSAL as i32 {
        rd_bias_scale = (*inter_sf).bias_warp_mode_rd_scale_pct as f64 / 100.0f64;
    } else if (*this_mbmi).motion_mode as i32 == OBMC_CAUSAL as i32 {
        rd_bias_scale = (*inter_sf).bias_obmc_mode_rd_scale_pct as f64 / 100.0f64;
    } else if (*this_mbmi).mode as i32 == GLOBALMV as i32
        || (*this_mbmi).mode as i32 == GLOBAL_GLOBALMV as i32
    {
        rd_bias_scale = get_global_mv_mode_bias(cpi, this_mbmi) as f64;
    }
    if rd_bias_scale <= 0.0f64 {
        return;
    }
    scale_rdstats(rd_stats, rd_bias_scale);
    scale_rdstats(rd_stats_y, rd_bias_scale);
    scale_rdstats(rd_stats_uv, rd_bias_scale);
}
unsafe extern "C-unwind" fn motion_mode_rd(
    cpi: *const AV1_COMP,
    tile_data: *mut TileDataEnc,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    rd_stats: *mut RD_STATS,
    rd_stats_y: *mut RD_STATS,
    rd_stats_uv: *mut RD_STATS,
    args: *mut HandleInterModeArgs,
    mut ref_best_rd: i64,
    ref_skip_rd: *mut i64,
    rate_mv: *mut i32,
    orig_dst: *const BUFFER_SET,
    best_est_rd: *mut i64,
    do_tx_search: i32,
    inter_modes_info: *mut InterModesInfo,
    eval_motion_mode: i32,
    yrd: *mut i64,
) -> i64 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let features: *const FeatureFlags = &(*cm).features;
    let txfm_info: *mut TxfmSearchInfo = &raw mut (*x).txfm_search_info;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let is_comp_pred: i32 = has_second_ref(mbmi) as i32;
    let this_mode: PREDICTION_MODE = (*mbmi).mode;
    let rate2_nocoeff: i32 = (*rd_stats).rate;
    let mut best_xskip_txfm: i32 = 0;
    let mut best_rd_stats: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut best_rd_stats_y: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut best_rd_stats_uv: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut best_tx_type_map: [u8; 1024] = [0; 1024];
    let rate_mv0: i32 = *rate_mv;
    let interintra_allowed: i32 = ((*(*cm).seq_params).enable_interintra_compound as i32 != 0
        && is_interintra_allowed(mbmi) != 0
        && (*mbmi).compound_idx() as i32 != 0) as i32;
    let warp_sample_info: *mut WARP_SAMPLE_INFO = &raw mut *((*x).warp_sample_info)
        .as_mut_ptr()
        .offset(*((*mbmi).ref_frame).as_mut_ptr().offset(0) as isize)
        as *mut WARP_SAMPLE_INFO;
    let pts0: *mut i32 = ((*warp_sample_info).pts).as_mut_ptr();
    let pts_inref0: *mut i32 = ((*warp_sample_info).pts_inref).as_mut_ptr();
    if cfg!(debug_assertions) as i32 != 0 && !((*mbmi).ref_frame[1] as i32 != INTRA_FRAME as i32) {
        crate::platform::ferrisma_assert_fail(
            b"mbmi->ref_frame[1] != INTRA_FRAME\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            1443 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"motion_mode_rd\0"))
                .as_ptr(),
        );
    } else {
    };
    let ref_frame_1: MV_REFERENCE_FRAME = (*mbmi).ref_frame[1];
    av1_invalid_rd_stats(&raw mut best_rd_stats);
    (*mbmi).num_proj_ref = 1 as u8;
    let mut last_motion_mode_allowed: MOTION_MODE = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    *yrd = i64::MAX as i64;
    if (*features).switchable_motion_mode {
        last_motion_mode_allowed = motion_mode_allowed(
            (*xd).global_motion,
            xd,
            mbmi,
            (*features).allow_warped_motion as i32,
        );
    }
    if last_motion_mode_allowed as i32 == WARPED_CAUSAL as i32 {
        if (*warp_sample_info).num < 0 {
            (*warp_sample_info).num = av1_findSamples(cm, xd, pts0, pts_inref0) as i32;
        }
        (*mbmi).num_proj_ref = (*warp_sample_info).num as u8;
    }
    let total_samples: i32 = (*mbmi).num_proj_ref as i32;
    if total_samples == 0 {
        last_motion_mode_allowed = OBMC_CAUSAL as i32 as MOTION_MODE;
    }
    let base_mbmi: MB_MODE_INFO = *mbmi;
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
    let interp_filter: i32 = (*features).interp_filter as i32;
    let switchable_rate: i32 = if av1_is_interp_needed(xd) != 0 {
        av1_get_switchable_rate(
            x,
            xd,
            interp_filter as InterpFilter,
            (*(*cm).seq_params).enable_dual_filter as i32,
        ) as i32
    } else {
        0
    };
    let mut best_rd: i64 = i64::MAX as i64;
    let mut best_rate_mv: i32 = rate_mv0;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mut mode_index_start: i32 = 0;
    let mut mode_index_end: i32 = 0;
    let txfm_rd_gate_level: i32 = get_txfm_rd_gate_level(
        (*(*cm).seq_params).enable_masked_compound as i32,
        ((*cpi).sf.inter_sf.txfm_rd_gate_level).as_ptr(),
        bsize,
        TX_SEARCH_MOTION_MODE as i32 as TX_SEARCH_CASE,
        eval_motion_mode,
    ) as i32;
    update_mode_start_end_index(
        cpi,
        mbmi,
        &raw mut mode_index_start,
        &raw mut mode_index_end,
        last_motion_mode_allowed as i32,
        interintra_allowed,
        eval_motion_mode,
    );
    let mut current_block_151: u64;
    let mut mode_index: i32 = mode_index_start;
    while mode_index <= mode_index_end {
        if !((*args).skip_motion_mode != 0 && mode_index != 0) {
            let mut tmp_rate2: i32 = rate2_nocoeff;
            let is_interintra_mode: i32 = (mode_index > last_motion_mode_allowed as i32) as i32;
            let mut tmp_rate_mv: i32 = rate_mv0;
            *mbmi = base_mbmi;
            if is_interintra_mode != 0 {
                (*mbmi).motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
            } else {
                (*mbmi).motion_mode = mode_index as MOTION_MODE;
                if cfg!(debug_assertions) as i32 != 0
                    && !((*mbmi).ref_frame[1] as i32 != INTRA_FRAME as i32)
                {
                    crate::platform::ferrisma_assert_fail(
                        b"mbmi->ref_frame[1] != INTRA_FRAME\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1513 as u32,
                        (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                            *b"motion_mode_rd\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
            if !((*cpi).oxcf.algo_cfg.sharpness == 3
                && ((*mbmi).motion_mode as i32 == OBMC_CAUSAL as i32
                    || (*mbmi).motion_mode as i32 == WARPED_CAUSAL as i32))
            {
                let update_type: FRAME_UPDATE_TYPE = get_frame_update_type(
                    &raw mut (*(*cpi).ppi).gf_group,
                    (*cpi).gf_frame_index as i32,
                ) as FRAME_UPDATE_TYPE;
                let use_actual_frame_probs: i32 = 1;
                let mut prune_obmc: i32 = 0;
                if use_actual_frame_probs != 0 {
                    prune_obmc = ((*(*cpi).ppi).frame_probs.obmc_probs[update_type as usize]
                        [bsize as usize]
                        < (*cpi).sf.inter_sf.prune_obmc_prob_thresh)
                        as i32;
                }
                if !((!(*cpi).oxcf.motion_mode_cfg.enable_obmc || prune_obmc != 0)
                    && (*mbmi).motion_mode as i32 == OBMC_CAUSAL as i32)
                {
                    if (*mbmi).motion_mode as i32 == SIMPLE_TRANSLATION as i32
                        && is_interintra_mode == 0
                    {
                        current_block_151 = 0;
                    } else if (*mbmi).motion_mode as i32 == OBMC_CAUSAL as i32 {
                        let cur_mv: u32 = (*mbmi).mv[0].as_int;
                        if cfg!(debug_assertions) as i32 != 0 && is_comp_pred != 0 {
                            crate::platform::ferrisma_assert_fail(
                                b"!is_comp_pred\0" as *const u8 as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                1550 as u32,
                                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                                    *b"motion_mode_rd\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        if have_newmv_in_inter_mode(this_mode) != 0 {
                            av1_single_motion_search(
                                cpi,
                                x,
                                bsize,
                                0,
                                &raw mut tmp_rate_mv,
                                i32::MAX,
                                0 as *mut inter_mode_info,
                                &raw mut *((*mbmi).mv).as_mut_ptr().offset(0),
                                0 as *mut HandleInterModeArgs,
                            );
                            tmp_rate2 = rate2_nocoeff - rate_mv0 + tmp_rate_mv;
                        }
                        if (*mbmi).mv[0].as_int != cur_mv || eval_motion_mode != 0 {
                            av1_enc_build_inter_predictor(
                                cm,
                                xd,
                                mi_row,
                                mi_col,
                                orig_dst,
                                bsize,
                                0,
                                av1_num_planes(cm) - 1,
                            );
                        }
                        av1_build_obmc_inter_prediction(
                            cm,
                            xd,
                            ((*args).above_pred_buf).as_mut_ptr(),
                            ((*args).above_pred_stride).as_mut_ptr(),
                            ((*args).left_pred_buf).as_mut_ptr(),
                            ((*args).left_pred_stride).as_mut_ptr(),
                        );
                        current_block_151 = 0;
                    } else if (*mbmi).motion_mode as i32 == WARPED_CAUSAL as i32 {
                        let mut pts: [i32; 16] = [0; 16];
                        let mut pts_inref: [i32; 16] = [0; 16];
                        (*mbmi).motion_mode = WARPED_CAUSAL as i32 as MOTION_MODE;
                        (*mbmi).wm_params.wmtype = AFFINE as i32 as TransformationType;
                        (*mbmi).interp_filters = av1_broadcast_interp_filter(
                            av1_unswitchable_filter(interp_filter as InterpFilter),
                        );
                        memcpy(
                            pts.as_mut_ptr() as *mut core::ffi::c_void,
                            pts0 as *const core::ffi::c_void,
                            ((total_samples * 2) as usize)
                                .wrapping_mul(::core::mem::size_of::<i32>() as usize),
                        );
                        memcpy(
                            pts_inref.as_mut_ptr() as *mut core::ffi::c_void,
                            pts_inref0 as *const core::ffi::c_void,
                            ((total_samples * 2) as usize)
                                .wrapping_mul(::core::mem::size_of::<i32>() as usize),
                        );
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
                        ) == 0
                        {
                            if cfg!(debug_assertions) as i32 != 0 && is_comp_pred != 0 {
                                crate::platform::ferrisma_assert_fail(
                                    b"!is_comp_pred\0" as *const u8 as *const core::ffi::c_char,
                                    b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                                        as *const core::ffi::c_char,
                                    1588 as u32,
                                    (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                                        *b"motion_mode_rd\0",
                                    ))
                                    .as_ptr(),
                                );
                            } else {
                            };
                            if have_newmv_in_inter_mode(this_mode) != 0 {
                                let mv0: int_mv = (*mbmi).mv[0];
                                let wm_params0: WarpedMotionParams = (*mbmi).wm_params;
                                let num_proj_ref0: i32 = (*mbmi).num_proj_ref as i32;
                                let ref_mv: int_mv = av1_get_ref_mv(x, 0) as int_mv;
                                let mut ms_params: SUBPEL_MOTION_SEARCH_PARAMS =
                                    SUBPEL_MOTION_SEARCH_PARAMS {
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
                                    cpi as *const AV1_COMP,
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
                                if mv0.as_int != (*mbmi).mv[0].as_int {
                                    tmp_rate_mv = av1_mv_bit_cost(
                                        &raw mut (*((*mbmi).mv).as_mut_ptr().offset(0)).as_mv,
                                        &ref_mv.as_mv,
                                        ((*(*x).mv_costs).nmv_joint_cost).as_mut_ptr(),
                                        (*(*x).mv_costs).mv_cost_stack as *const *mut i32,
                                        MV_COST_WEIGHT,
                                    );
                                    tmp_rate2 = rate2_nocoeff - rate_mv0 + tmp_rate_mv;
                                } else {
                                    (*mbmi).mv[0] = mv0;
                                    (*mbmi).wm_params = wm_params0;
                                    (*mbmi).num_proj_ref = num_proj_ref0 as u8;
                                }
                            }
                            av1_enc_build_inter_predictor(
                                cm,
                                xd,
                                mi_row,
                                mi_col,
                                0 as *const BUFFER_SET,
                                bsize,
                                0,
                                av1_num_planes(cm) - 1,
                            );
                            current_block_151 = 0;
                        } else {
                            current_block_151 = 1;
                        }
                    } else if is_interintra_mode != 0 {
                        let ret: i32 = av1_handle_inter_intra_mode(
                            cpi,
                            x,
                            bsize,
                            mbmi,
                            args,
                            ref_best_rd,
                            &raw mut tmp_rate_mv,
                            &raw mut tmp_rate2,
                            orig_dst,
                        ) as i32;
                        if ret < 0 {
                            current_block_151 = 1;
                        } else {
                            current_block_151 = 0;
                        }
                    } else {
                        current_block_151 = 0;
                    }
                    match current_block_151 {
                        1 => {}
                        _ => {
                            if !(av1_check_newmv_joint_nonzero(cm, x) == 0) {
                                (*txfm_info).skip_txfm = 0 as u8;
                                (*rd_stats).dist = 0 as i64;
                                (*rd_stats).sse = 0 as i64;
                                (*rd_stats).skip_txfm = 1 as u8;
                                (*rd_stats).rate = tmp_rate2;
                                let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
                                if (*mbmi).motion_mode as i32 != WARPED_CAUSAL as i32 {
                                    (*rd_stats).rate += switchable_rate;
                                }
                                if interintra_allowed != 0 {
                                    (*rd_stats).rate += (*mode_costs).interintra_cost
                                        [size_group_lookup[bsize as usize] as usize]
                                        [((*mbmi).ref_frame[1] as i32 == INTRA_FRAME as i32) as i32
                                            as usize];
                                }
                                if last_motion_mode_allowed as i32 > SIMPLE_TRANSLATION as i32
                                    && (*mbmi).ref_frame[1] as i32 != INTRA_FRAME as i32
                                {
                                    if last_motion_mode_allowed as i32 == WARPED_CAUSAL as i32 {
                                        (*rd_stats).rate += (*mode_costs).motion_mode_cost
                                            [bsize as usize]
                                            [(*mbmi).motion_mode as usize];
                                    } else {
                                        (*rd_stats).rate += (*mode_costs).motion_mode_cost1
                                            [bsize as usize]
                                            [(*mbmi).motion_mode as usize];
                                    }
                                }
                                let mut this_yrd: i64 = i64::MAX as i64;
                                if do_tx_search == 0 {
                                    let mut curr_sse: i64 = -1 as i64;
                                    let mut sse_y: i64 = -1 as i64;
                                    let mut est_residue_cost: i32 = 0;
                                    let mut est_dist: i64 = 0 as i64;
                                    let mut est_rd: i64 = 0 as i64;
                                    if (*cpi).sf.inter_sf.inter_mode_rd_model_estimation == 1 {
                                        curr_sse = get_sse(cpi, x, &raw mut sse_y);
                                        let has_est_rd: i32 = get_est_rate_dist(
                                            tile_data,
                                            bsize,
                                            curr_sse,
                                            &raw mut est_residue_cost,
                                            &raw mut est_dist,
                                        )
                                            as i32;
                                        if cfg!(debug_assertions) as i32 != 0 && has_est_rd == 0 {
                                            crate::platform::ferrisma_assert_fail(
                                                b"has_est_rd\0" as *const u8
                                                    as *const core::ffi::c_char,
                                                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                                                    as *const core::ffi::c_char,
                                                1677 as u32,
                                                (::core::mem::transmute::<
                                                    [u8; 15],
                                                    [core::ffi::c_char; 15],
                                                >(
                                                    *b"motion_mode_rd\0"
                                                ))
                                                .as_ptr(),
                                            );
                                        } else {
                                        };
                                    } else if (*cpi).sf.inter_sf.inter_mode_rd_model_estimation == 2
                                        || (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0
                                    {
                                        (model_rd_sb_fn[MODELRD_TYPE_MOTION_MODE_RD as usize])
                                            .expect("non-null function pointer")(
                                            cpi,
                                            bsize,
                                            x,
                                            xd,
                                            0,
                                            num_planes - 1,
                                            &raw mut est_residue_cost,
                                            &raw mut est_dist,
                                            0 as *mut u8,
                                            &raw mut curr_sse,
                                            0 as *mut i32,
                                            0 as *mut i64,
                                            0 as *mut i64,
                                        );
                                        sse_y = (*x).pred_sse
                                            [(**((*xd).mi).offset(0)).ref_frame[0] as usize]
                                            as i64;
                                    }
                                    est_rd = (((*rd_stats).rate + est_residue_cost) as i64
                                        * (*x).rdmult as i64
                                        + (1 << 9 >> 1) as i64
                                        >> 9)
                                        + est_dist * (1 << RDDIV_BITS) as i64;
                                    if est_rd as f64 * 0.80f64 > *best_est_rd as f64 {
                                        (*mbmi).ref_frame[1] = ref_frame_1;
                                        current_block_151 = 1;
                                    } else {
                                        let mode_rate: i32 = (*rd_stats).rate;
                                        (*rd_stats).rate += est_residue_cost;
                                        (*rd_stats).dist = est_dist;
                                        (*rd_stats).rdcost = est_rd;
                                        if (*rd_stats).rdcost < *best_est_rd {
                                            *best_est_rd = (*rd_stats).rdcost;
                                            if cfg!(debug_assertions) as i32 != 0
                                                && !(sse_y >= 0 as i64)
                                            {
                                                crate::platform::ferrisma_assert_fail(
                                                    b"sse_y >= 0\0" as *const u8
                                                        as *const core::ffi::c_char,
                                                    b"upstream/aom/av1/encoder/rdopt.c\0"
                                                        as *const u8
                                                        as *const core::ffi::c_char,
                                                    1696 as u32,
                                                    (::core::mem::transmute::<
                                                        [u8; 15],
                                                        [core::ffi::c_char; 15],
                                                    >(
                                                        *b"motion_mode_rd\0"
                                                    ))
                                                    .as_ptr(),
                                                );
                                            } else {
                                            };
                                            *ref_skip_rd.offset(1) = if txfm_rd_gate_level != 0 {
                                                (mode_rate as i64 * (*x).rdmult as i64
                                                    + (1 << 9 >> 1) as i64
                                                    >> 9)
                                                    + (sse_y << 4) * (1 << RDDIV_BITS) as i64
                                            } else {
                                                i64::MAX as i64
                                            };
                                        }
                                        if (*cm).current_frame.reference_mode as i32
                                            == SINGLE_REFERENCE as i32
                                        {
                                            if is_comp_pred == 0 {
                                                if cfg!(debug_assertions) as i32 != 0
                                                    && !(curr_sse >= 0 as i64)
                                                {
                                                    crate::platform::ferrisma_assert_fail(
                                                        b"curr_sse >= 0\0" as *const u8
                                                            as *const core::ffi::c_char,
                                                        b"upstream/aom/av1/encoder/rdopt.c\0"
                                                            as *const u8
                                                            as *const core::ffi::c_char,
                                                        1703 as u32,
                                                        (::core::mem::transmute::<
                                                            [u8; 15],
                                                            [core::ffi::c_char; 15],
                                                        >(
                                                            *b"motion_mode_rd\0"
                                                        ))
                                                        .as_ptr(),
                                                    );
                                                } else {
                                                };
                                                inter_modes_info_push(
                                                    inter_modes_info,
                                                    mode_rate,
                                                    curr_sse,
                                                    (*rd_stats).rdcost,
                                                    rd_stats,
                                                    rd_stats_y,
                                                    rd_stats_uv,
                                                    mbmi,
                                                );
                                            }
                                        } else {
                                            if cfg!(debug_assertions) as i32 != 0
                                                && !(curr_sse >= 0 as i64)
                                            {
                                                crate::platform::ferrisma_assert_fail(
                                                    b"curr_sse >= 0\0" as *const u8
                                                        as *const core::ffi::c_char,
                                                    b"upstream/aom/av1/encoder/rdopt.c\0"
                                                        as *const u8
                                                        as *const core::ffi::c_char,
                                                    1709 as u32,
                                                    (::core::mem::transmute::<
                                                        [u8; 15],
                                                        [core::ffi::c_char; 15],
                                                    >(
                                                        *b"motion_mode_rd\0"
                                                    ))
                                                    .as_ptr(),
                                                );
                                            } else {
                                            };
                                            inter_modes_info_push(
                                                inter_modes_info,
                                                mode_rate,
                                                curr_sse,
                                                (*rd_stats).rdcost,
                                                rd_stats,
                                                rd_stats_y,
                                                rd_stats_uv,
                                                mbmi,
                                            );
                                        }
                                        (*mbmi).skip_txfm = 0 as u8;
                                        increase_motion_mode_rdstats(
                                            cpi,
                                            mbmi,
                                            rd_stats,
                                            0 as *mut RD_STATS,
                                            0 as *mut RD_STATS,
                                        );
                                        current_block_151 = 2;
                                    }
                                } else {
                                    let mut skip_rd: i64 = i64::MAX as i64;
                                    let mut skip_rdy: i64 = i64::MAX as i64;
                                    if txfm_rd_gate_level != 0 {
                                        let mut sse_y_0: i64 = i64::MAX as i64;
                                        let curr_sse_0: i64 = get_sse(cpi, x, &raw mut sse_y_0);
                                        skip_rd = ((*rd_stats).rate as i64 * (*x).rdmult as i64
                                            + (1 << 9 >> 1) as i64
                                            >> 9)
                                            + curr_sse_0 * (1 << RDDIV_BITS) as i64;
                                        skip_rdy = ((*rd_stats).rate as i64 * (*x).rdmult as i64
                                            + (1 << 9 >> 1) as i64
                                            >> 9)
                                            + (sse_y_0 << 4) * (1 << RDDIV_BITS) as i64;
                                        let eval_txfm: i32 = check_txfm_eval(
                                            x,
                                            bsize,
                                            *ref_skip_rd.offset(0),
                                            skip_rd,
                                            txfm_rd_gate_level,
                                            0,
                                        );
                                        if eval_txfm == 0 {
                                            current_block_151 = 1;
                                        } else {
                                            current_block_151 = 3;
                                        }
                                    } else {
                                        current_block_151 = 3;
                                    }
                                    match current_block_151 {
                                        1 => {}
                                        _ => {
                                            let mode_rate_0: i32 = (*rd_stats).rate;
                                            if av1_txfm_search(
                                                cpi,
                                                x,
                                                bsize,
                                                rd_stats,
                                                rd_stats_y,
                                                rd_stats_uv,
                                                (*rd_stats).rate,
                                                ref_best_rd,
                                            ) == 0
                                            {
                                                if (*rd_stats_y).rate == i32::MAX && mode_index == 0
                                                {
                                                    return i64::MAX as i64;
                                                }
                                                current_block_151 = 1;
                                            } else {
                                                let skip_ctx: i32 =
                                                    av1_get_skip_txfm_context(xd) as i32;
                                                let skip_txfm_cost_ptr: *const i32 =
                                                    ((*mode_costs).skip_txfm_cost
                                                        [skip_ctx as usize])
                                                        .as_ptr();
                                                if (*cpi).sf.inter_sf.inter_mode_rd_model_estimation
                                                    == 1
                                                {
                                                    inter_mode_data_push(
                                                        tile_data,
                                                        (*mbmi).bsize,
                                                        (*rd_stats).sse,
                                                        (*rd_stats).dist,
                                                        (*rd_stats_y).rate
                                                            + (*rd_stats_uv).rate
                                                            + *skip_txfm_cost_ptr
                                                                .offset((*mbmi).skip_txfm as isize),
                                                    );
                                                }
                                                increase_motion_mode_rdstats(
                                                    cpi,
                                                    mbmi,
                                                    rd_stats,
                                                    rd_stats_y,
                                                    rd_stats_uv,
                                                );
                                                let skip_rate: i32 =
                                                    if (*rd_stats).skip_txfm as i32 != 0 {
                                                        *skip_txfm_cost_ptr.offset(1)
                                                    } else {
                                                        *skip_txfm_cost_ptr.offset(0)
                                                    };
                                                let scaled_skip_rate: i32 =
                                                    increase_motion_mode_rate(cpi, mbmi, skip_rate)
                                                        as i32;
                                                let y_rate: i32 = scaled_skip_rate as i32
                                                    + (if (*rd_stats).skip_txfm as i32 != 0 {
                                                        0
                                                    } else {
                                                        (*rd_stats_y).rate
                                                    });
                                                this_yrd = ((y_rate + mode_rate_0) as i64
                                                    * (*x).rdmult as i64
                                                    + (1 << 9 >> 1) as i64
                                                    >> 9)
                                                    + (*rd_stats_y).dist * (1 << RDDIV_BITS) as i64;
                                                let curr_rd: i64 = ((*rd_stats).rate as i64
                                                    * (*x).rdmult as i64
                                                    + (1 << 9 >> 1) as i64
                                                    >> 9)
                                                    + (*rd_stats).dist * (1 << RDDIV_BITS) as i64;
                                                if curr_rd < ref_best_rd {
                                                    ref_best_rd = curr_rd;
                                                    *ref_skip_rd.offset(0) = skip_rd;
                                                    *ref_skip_rd.offset(1) = skip_rdy;
                                                }
                                                current_block_151 = 2;
                                            }
                                        }
                                    }
                                }
                                match current_block_151 {
                                    1 => {}
                                    _ => {
                                        if this_mode as i32 == GLOBALMV as i32
                                            || this_mode as i32 == GLOBAL_GLOBALMV as i32
                                        {
                                            if is_nontrans_global_motion(xd, *((*xd).mi).offset(0))
                                                != 0
                                            {
                                                (*mbmi).interp_filters =
                                                    av1_broadcast_interp_filter(
                                                        av1_unswitchable_filter(
                                                            interp_filter as InterpFilter,
                                                        ),
                                                    );
                                            }
                                        }
                                        if this_yrd < i64::MAX as i64 {
                                            adjust_cost(cpi, x, &raw mut this_yrd, 1 != 0);
                                        }
                                        adjust_rdcost(cpi, x, rd_stats, 1 != 0);
                                        if do_tx_search == 0
                                            || (*rd_stats_y).rdcost < i64::MAX as i64
                                        {
                                            adjust_rdcost(cpi, x, rd_stats_y, 1 != 0);
                                        }
                                        let tmp_rd: i64 = ((*rd_stats).rate as i64
                                            * (*x).rdmult as i64
                                            + (1 << 9 >> 1) as i64
                                            >> 9)
                                            + (*rd_stats).dist * (1 << RDDIV_BITS) as i64;
                                        if mode_index == 0 {
                                            (*((*args).simple_rd).offset(this_mode as isize))
                                                [(*mbmi).ref_mv_idx() as usize]
                                                [(*mbmi).ref_frame[0] as usize] = tmp_rd;
                                        }
                                        if mode_index == 0 || tmp_rd < best_rd {
                                            best_mbmi = *mbmi;
                                            best_rd = tmp_rd;
                                            best_rd_stats = *rd_stats;
                                            best_rd_stats_y = *rd_stats_y;
                                            best_rate_mv = tmp_rate_mv;
                                            *yrd = this_yrd;
                                            if num_planes > 1 {
                                                best_rd_stats_uv = *rd_stats_uv;
                                            }
                                            memcpy(
                                                best_tx_type_map.as_mut_ptr()
                                                    as *mut core::ffi::c_void,
                                                (*xd).tx_type_map as *const core::ffi::c_void,
                                                (((*xd).height as i32 * (*xd).width as i32)
                                                    as usize)
                                                    .wrapping_mul(
                                                        ::core::mem::size_of::<u8>() as usize
                                                    ),
                                            );
                                            best_xskip_txfm = (*mbmi).skip_txfm as i32;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        mode_index += 1;
    }
    (*mbmi).ref_frame[1] = ref_frame_1;
    *rate_mv = best_rate_mv;
    if best_rd == i64::MAX as i64 || av1_check_newmv_joint_nonzero(cm, x) == 0 {
        av1_invalid_rd_stats(rd_stats);
        restore_dst_buf(xd, *orig_dst, num_planes);
        return i64::MAX as i64;
    }
    *mbmi = best_mbmi;
    *rd_stats = best_rd_stats;
    *rd_stats_y = best_rd_stats_y;
    if num_planes > 1 {
        *rd_stats_uv = best_rd_stats_uv;
    }
    memcpy(
        (*xd).tx_type_map as *mut core::ffi::c_void,
        best_tx_type_map.as_mut_ptr() as *const core::ffi::c_void,
        (((*xd).height as i32 * (*xd).width as i32) as usize)
            .wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
    (*txfm_info).skip_txfm = best_xskip_txfm as u8;
    restore_dst_buf(xd, *orig_dst, num_planes);
    return 0 as i64;
}
unsafe extern "C-unwind" fn skip_mode_rd(
    rd_stats: *mut RD_STATS,
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    orig_dst: *const BUFFER_SET,
    best_rd: i64,
) -> i64 {
    if cfg!(debug_assertions) as i32 != 0 && !((bsize as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"bsize < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            1827 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"skip_mode_rd\0"))
                .as_ptr(),
        );
    } else {
    };
    let cm: *const AV1_COMMON = &(*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mut total_sse: i64 = 0 as i64;
    let mut this_rd: i64 = i64::MAX as i64;
    let skip_mode_ctx: i32 = av1_get_skip_mode_context(xd) as i32;
    (*rd_stats).rate = (*x).mode_costs.skip_mode_cost[skip_mode_ctx as usize][1];
    let mut plane: i32 = 0;
    while plane < num_planes {
        av1_enc_build_inter_predictor(cm, xd, mi_row, mi_col, orig_dst, bsize, plane, plane);
        let pd: *const macroblockd_plane =
            &raw mut *((*xd).plane).as_mut_ptr().offset(plane as isize) as *mut macroblockd_plane;
        let plane_bsize: BLOCK_SIZE =
            get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y) as BLOCK_SIZE;
        av1_subtract_plane(x, plane_bsize, plane, (*cpi).do_border_pad);
        let mut sse: i64 =
            av1_pixel_diff_dist(x, plane, 0, 0, plane_bsize, plane_bsize, 0 as *mut u32);
        if is_cur_buf_hbd(xd) != 0 {
            sse = sse + (1 << ((*xd).bd - 8) * 2 >> 1) as i64 >> ((*xd).bd - 8) * 2;
        }
        sse <<= 4;
        total_sse += sse;
        this_rd = ((*rd_stats).rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
            + total_sse * (1 << RDDIV_BITS) as i64;
        if this_rd > best_rd {
            break;
        }
        plane += 1;
    }
    (*rd_stats).sse = total_sse;
    (*rd_stats).dist = (*rd_stats).sse;
    (*rd_stats).rdcost = this_rd;
    restore_dst_buf(xd, *orig_dst, num_planes);
    return 0 as i64;
}
#[inline]
unsafe extern "C-unwind" fn check_repeat_ref_mv(
    mbmi_ext: *const MB_MODE_INFO_EXT,
    ref_idx: i32,
    ref_frame: *const MV_REFERENCE_FRAME,
    single_mode: PREDICTION_MODE,
) -> i32 {
    let ref_frame_type: u8 = av1_ref_frame_type(ref_frame) as u8;
    let ref_mv_count: i32 = (*mbmi_ext).ref_mv_count[ref_frame_type as usize] as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(single_mode as i32 != NEWMV as i32) {
        crate::platform::ferrisma_assert_fail(
            b"single_mode != NEWMV\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            1878 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"check_repeat_ref_mv\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if single_mode as i32 == NEARESTMV as i32 {
        return 0;
    } else if single_mode as i32 == NEARMV as i32 {
        if ref_mv_count < 2 {
            return 1;
        }
    } else if single_mode as i32 == GLOBALMV as i32 {
        if ref_mv_count == 0 {
            return 1;
        } else if ref_mv_count == 1 {
            return 0;
        }
        let stack_size: i32 = if 4 < ref_mv_count { 4 } else { ref_mv_count };
        let mut ref_mv_idx: i32 = 0;
        while ref_mv_idx < stack_size {
            let mut this_mv: int_mv = int_mv { as_int: 0 };
            if ref_idx == 0 {
                this_mv =
                    (*mbmi_ext).ref_mv_stack[ref_frame_type as usize][ref_mv_idx as usize].this_mv;
            } else {
                this_mv =
                    (*mbmi_ext).ref_mv_stack[ref_frame_type as usize][ref_mv_idx as usize].comp_mv;
            }
            if this_mv.as_int
                == (*mbmi_ext).global_mvs[*ref_frame.offset(ref_idx as isize) as usize].as_int
            {
                return 1;
            }
            ref_mv_idx += 1;
        }
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn get_this_mv(
    this_mv: *mut int_mv,
    this_mode: PREDICTION_MODE,
    ref_idx: i32,
    ref_mv_idx: i32,
    skip_repeated_ref_mv: i32,
    ref_frame: *const MV_REFERENCE_FRAME,
    mbmi_ext: *const MB_MODE_INFO_EXT,
) -> i32 {
    let single_mode: PREDICTION_MODE = get_single_mode(this_mode, ref_idx) as PREDICTION_MODE;
    if cfg!(debug_assertions) as i32 != 0 && is_inter_singleref_mode(single_mode) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"is_inter_singleref_mode(single_mode)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            1915 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"get_this_mv\0"))
                .as_ptr(),
        );
    } else {
    };
    if single_mode as i32 == NEWMV as i32 {
        (*this_mv).as_int = INVALID_MV as u32;
    } else if single_mode as i32 == GLOBALMV as i32 {
        if skip_repeated_ref_mv != 0
            && check_repeat_ref_mv(mbmi_ext, ref_idx, ref_frame, single_mode) != 0
        {
            return 0;
        }
        *this_mv = (*mbmi_ext).global_mvs[*ref_frame.offset(ref_idx as isize) as usize];
    } else {
        if cfg!(debug_assertions) as i32 != 0
            && !(single_mode as i32 == NEARMV as i32 || single_mode as i32 == NEARESTMV as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"single_mode == NEARMV || single_mode == NEARESTMV\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                1924 as u32,
                (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"get_this_mv\0"))
                    .as_ptr(),
            );
        } else {
        };
        let ref_frame_type: u8 = av1_ref_frame_type(ref_frame) as u8;
        let ref_mv_offset: i32 = if single_mode as i32 == NEARESTMV as i32 {
            0
        } else {
            ref_mv_idx + 1
        };
        if ref_mv_offset < (*mbmi_ext).ref_mv_count[ref_frame_type as usize] as i32 {
            if cfg!(debug_assertions) as i32 != 0 && !(ref_mv_offset >= 0) {
                crate::platform::ferrisma_assert_fail(
                    b"ref_mv_offset >= 0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                    1928 as u32,
                    (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(
                        *b"get_this_mv\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if ref_idx == 0 {
                *this_mv = (*mbmi_ext).ref_mv_stack[ref_frame_type as usize]
                    [ref_mv_offset as usize]
                    .this_mv;
            } else {
                *this_mv = (*mbmi_ext).ref_mv_stack[ref_frame_type as usize]
                    [ref_mv_offset as usize]
                    .comp_mv;
            }
        } else {
            if skip_repeated_ref_mv != 0
                && check_repeat_ref_mv(mbmi_ext, ref_idx, ref_frame, single_mode) != 0
            {
                return 0;
            }
            *this_mv = (*mbmi_ext).global_mvs[*ref_frame.offset(ref_idx as isize) as usize];
        }
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn skip_nearest_near_mv_using_refmv_weight(
    x: *const MACROBLOCK,
    this_mode: PREDICTION_MODE,
    ref_frame_type: i8,
    best_mode: PREDICTION_MODE,
) -> i32 {
    if this_mode as i32 != NEARESTMV as i32 && this_mode as i32 != NEARMV as i32 {
        return 0;
    }
    if is_inter_mode(best_mode) == 0 {
        return 0;
    }
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    if !(*xd).left_available || !(*xd).up_available {
        return 0;
    }
    let mbmi_ext: *const MB_MODE_INFO_EXT = &(*x).mbmi_ext;
    let ref_mv_weight: *const u16 = ((*mbmi_ext).weight[ref_frame_type as usize]).as_ptr();
    let ref_mv_count: i32 = if 3 < (*mbmi_ext).ref_mv_count[ref_frame_type as usize] as i32 {
        3
    } else {
        (*mbmi_ext).ref_mv_count[ref_frame_type as usize] as i32
    };
    if ref_mv_count == 0 {
        return 0;
    }
    if this_mode as i32 == NEARESTMV as i32 && *ref_mv_weight.offset(0) as i32 >= REF_CAT_LEVEL {
        return 0;
    }
    let mut nearest_refmv_count: i32 = 0;
    let mut ref_mv_idx: i32 = 0;
    while ref_mv_idx < ref_mv_count {
        if *ref_mv_weight.offset(ref_mv_idx as isize) as i32 >= REF_CAT_LEVEL {
            nearest_refmv_count += 1;
        }
        ref_mv_idx += 1;
    }
    let prune_thresh: i32 = 1 + (ref_mv_count >= 2) as i32;
    if nearest_refmv_count < prune_thresh {
        return 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn build_cur_mv(
    cur_mv: *mut int_mv,
    this_mode: PREDICTION_MODE,
    cm: *const AV1_COMMON,
    x: *const MACROBLOCK,
    skip_repeated_ref_mv: i32,
) -> i32 {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let is_comp_pred: i32 = has_second_ref(mbmi) as i32;
    let mut ret: i32 = 1;
    let mut i: i32 = 0;
    while i < is_comp_pred + 1 {
        let mut this_mv: int_mv = int_mv { as_int: 0 };
        this_mv.as_int = INVALID_MV as u32;
        ret = get_this_mv(
            &raw mut this_mv,
            this_mode,
            i,
            (*mbmi).ref_mv_idx() as i32,
            skip_repeated_ref_mv,
            ((*mbmi).ref_frame).as_ptr(),
            &(*x).mbmi_ext,
        );
        if ret == 0 {
            return 0;
        }
        let single_mode: PREDICTION_MODE = get_single_mode(this_mode, i) as PREDICTION_MODE;
        if single_mode as i32 == NEWMV as i32 {
            let ref_frame_type: u8 = av1_ref_frame_type(((*mbmi).ref_frame).as_ptr()) as u8;
            *cur_mv.offset(i as isize) = if i == 0 {
                (*x).mbmi_ext.ref_mv_stack[ref_frame_type as usize][(*mbmi).ref_mv_idx() as usize]
                    .this_mv
            } else {
                (*x).mbmi_ext.ref_mv_stack[ref_frame_type as usize][(*mbmi).ref_mv_idx() as usize]
                    .comp_mv
            };
        } else {
            ret &= clamp_and_check_mv(cur_mv.offset(i as isize), this_mv, cm, x);
        }
        i += 1;
    }
    return ret;
}
#[inline]
unsafe extern "C-unwind" fn get_drl_cost(
    mbmi: *const MB_MODE_INFO,
    mbmi_ext: *const MB_MODE_INFO_EXT,
    drl_mode_cost0: *const [i32; 2],
    ref_frame_type: i8,
) -> i32 {
    let mut cost: i32 = 0;
    if (*mbmi).mode as i32 == NEWMV as i32 || (*mbmi).mode as i32 == NEW_NEWMV as i32 {
        let mut idx: i32 = 0;
        while idx < 2 {
            if (*mbmi_ext).ref_mv_count[ref_frame_type as usize] as i32 > idx + 1 {
                let drl_ctx: u8 =
                    av1_drl_ctx(((*mbmi_ext).weight[ref_frame_type as usize]).as_ptr(), idx);
                cost += (*drl_mode_cost0.offset(drl_ctx as isize))
                    [((*mbmi).ref_mv_idx() as i32 != idx) as i32 as usize];
                if (*mbmi).ref_mv_idx() as i32 == idx {
                    return cost;
                }
            }
            idx += 1;
        }
        return cost;
    }
    if have_nearmv_in_inter_mode((*mbmi).mode) != 0 {
        let mut idx_0: i32 = 1;
        while idx_0 < 3 {
            if (*mbmi_ext).ref_mv_count[ref_frame_type as usize] as i32 > idx_0 + 1 {
                let drl_ctx_0: u8 = av1_drl_ctx(
                    ((*mbmi_ext).weight[ref_frame_type as usize]).as_ptr(),
                    idx_0,
                );
                cost += (*drl_mode_cost0.offset(drl_ctx_0 as isize))
                    [((*mbmi).ref_mv_idx() as i32 != idx_0 - 1) as i32 as usize];
                if (*mbmi).ref_mv_idx() as i32 == idx_0 - 1 {
                    return cost;
                }
            }
            idx_0 += 1;
        }
        return cost;
    }
    return cost;
}
#[inline]
unsafe extern "C-unwind" fn is_single_newmv_valid(
    args: *const HandleInterModeArgs,
    mbmi: *const MB_MODE_INFO,
    this_mode: PREDICTION_MODE,
) -> i32 {
    let mut ref_idx: i32 = 0;
    while ref_idx < 2 {
        let single_mode: PREDICTION_MODE = get_single_mode(this_mode, ref_idx) as PREDICTION_MODE;
        let ref_0: MV_REFERENCE_FRAME = (*mbmi).ref_frame[ref_idx as usize];
        if single_mode as i32 == NEWMV as i32
            && (*((*args).single_newmv_valid).offset((*mbmi).ref_mv_idx() as isize))[ref_0 as usize]
                == 0
        {
            return 0;
        }
        ref_idx += 1;
    }
    return 1;
}
unsafe extern "C-unwind" fn get_drl_refmv_count(
    x: *const MACROBLOCK,
    ref_frame: *const MV_REFERENCE_FRAME,
    mode: PREDICTION_MODE,
) -> i32 {
    let mbmi_ext: *const MB_MODE_INFO_EXT = &(*x).mbmi_ext;
    let ref_frame_type: i8 = av1_ref_frame_type(ref_frame) as i8;
    let has_nearmv: i32 = if have_nearmv_in_inter_mode(mode) != 0 {
        1
    } else {
        0
    };
    let ref_mv_count: i32 = (*mbmi_ext).ref_mv_count[ref_frame_type as usize] as i32;
    let only_newmv: i32 = (mode as i32 == NEWMV as i32 || mode as i32 == NEW_NEWMV as i32) as i32;
    let has_drl: i32 =
        (has_nearmv != 0 && ref_mv_count > 2 || only_newmv != 0 && ref_mv_count > 1) as i32;
    let ref_set: i32 = if has_drl != 0 {
        if 3 < ref_mv_count - has_nearmv {
            3
        } else {
            ref_mv_count - has_nearmv
        }
    } else {
        1
    };
    return ref_set;
}
unsafe extern "C-unwind" fn prune_ref_mv_idx_using_qindex(
    reduce_inter_modes: i32,
    qindex: i32,
    ref_mv_idx: i32,
) -> i32 {
    if reduce_inter_modes >= 3 {
        return 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(reduce_inter_modes == 2) {
        crate::platform::ferrisma_assert_fail(
            b"reduce_inter_modes == 2\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            2084 as u32,
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"prune_ref_mv_idx_using_qindex\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let min_prune_ref_mv_idx: i32 = qindex * 3 / QINDEX_RANGE + 1;
    return (ref_mv_idx >= min_prune_ref_mv_idx) as i32;
}
unsafe extern "C-unwind" fn ref_mv_idx_early_breakout(
    sf: *const SPEED_FEATURES,
    ref_frame_dist_info: *const RefFrameDistanceInfo,
    x: *mut MACROBLOCK,
    args: *const HandleInterModeArgs,
    ref_best_rd: i64,
    ref_mv_idx: i32,
) -> bool {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mbmi_ext: *const MB_MODE_INFO_EXT = &raw mut (*x).mbmi_ext;
    let ref_frame_type: i8 = av1_ref_frame_type(((*mbmi).ref_frame).as_mut_ptr()) as i8;
    let is_comp_pred: i32 = has_second_ref(mbmi) as i32;
    if (*sf).inter_sf.reduce_inter_modes != 0 && ref_mv_idx > 0 {
        if (*mbmi).ref_frame[0] as i32 == LAST2_FRAME as i32
            || (*mbmi).ref_frame[0] as i32 == LAST3_FRAME as i32
            || (*mbmi).ref_frame[1] as i32 == LAST2_FRAME as i32
            || (*mbmi).ref_frame[1] as i32 == LAST3_FRAME as i32
        {
            let has_nearmv: i32 = if have_nearmv_in_inter_mode((*mbmi).mode) != 0 {
                1
            } else {
                0
            };
            if ((*mbmi_ext).weight[ref_frame_type as usize][(ref_mv_idx + has_nearmv) as usize]
                as i32)
                < REF_CAT_LEVEL
            {
                return 1 != 0;
            }
        }
        if (*sf).inter_sf.reduce_inter_modes >= 2
            && is_comp_pred == 0
            && have_newmv_in_inter_mode((*mbmi).mode) != 0
        {
            if (*mbmi).ref_frame[0] as i32 != (*ref_frame_dist_info).nearest_past_ref as i32
                && (*mbmi).ref_frame[0] as i32 != (*ref_frame_dist_info).nearest_future_ref as i32
            {
                let has_nearmv_0: i32 = if have_nearmv_in_inter_mode((*mbmi).mode) != 0 {
                    1
                } else {
                    0
                };
                let do_prune: i32 = prune_ref_mv_idx_using_qindex(
                    (*sf).inter_sf.reduce_inter_modes,
                    (*x).qindex,
                    ref_mv_idx,
                ) as i32;
                if do_prune != 0
                    && ((*mbmi_ext).weight[ref_frame_type as usize]
                        [(ref_mv_idx + has_nearmv_0) as usize] as i32)
                        < REF_CAT_LEVEL
                {
                    return 1 != 0;
                }
            }
        }
    }
    (*mbmi).set_ref_mv_idx(ref_mv_idx as u8 as u8);
    if is_comp_pred != 0 && is_single_newmv_valid(args, mbmi, (*mbmi).mode) == 0 {
        return 1 != 0;
    }
    let mut est_rd_rate: usize = ((*args).ref_frame_cost + (*args).single_comp_cost) as usize;
    let drl_cost: i32 = get_drl_cost(
        mbmi,
        mbmi_ext,
        ((*x).mode_costs.drl_mode_cost0).as_mut_ptr() as *const [i32; 2],
        ref_frame_type,
    ) as i32;
    est_rd_rate = est_rd_rate.wrapping_add(drl_cost as usize);
    if (est_rd_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + (0 * (1 << RDDIV_BITS)) as i64
        > ref_best_rd
        && (*mbmi).mode as i32 != NEARESTMV as i32
        && (*mbmi).mode as i32 != NEAREST_NEARESTMV as i32
    {
        return 1 != 0;
    }
    return 0 != 0;
}
unsafe extern "C-unwind" fn simple_translation_pred_rd(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    args: *mut HandleInterModeArgs,
    ref_mv_idx: i32,
    ref_best_rd: i64,
    bsize: BLOCK_SIZE,
) -> i64 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mbmi_ext: *mut MB_MODE_INFO_EXT = &raw mut (*x).mbmi_ext;
    let ref_frame_type: i8 = av1_ref_frame_type(((*mbmi).ref_frame).as_mut_ptr()) as i8;
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let is_comp_pred: i32 = has_second_ref(mbmi) as i32;
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let p: *mut macroblockd_plane = ((*xd).plane).as_mut_ptr();
    let orig_dst: BUFFER_SET = {
        let init = BUFFER_SET {
            plane: [
                (*p.offset(0)).dst.buf,
                (*p.offset(1)).dst.buf,
                (*p.offset(2)).dst.buf,
            ],
            stride: [
                (*p.offset(0)).dst.stride,
                (*p.offset(1)).dst.stride,
                (*p.offset(2)).dst.stride,
            ],
        };
        init
    };
    let mut rd_stats: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_init_rd_stats(&raw mut rd_stats);
    (*mbmi).interinter_comp.type_0 = COMPOUND_AVERAGE as i32 as COMPOUND_TYPE;
    (*mbmi).set_comp_group_idx(0 as u8 as u8);
    (*mbmi).set_compound_idx(1 as u8 as u8);
    if (*mbmi).ref_frame[1] as i32 == INTRA_FRAME as i32 {
        (*mbmi).ref_frame[1] = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
    }
    let mode_ctx: i16 = av1_mode_context_analyzer(
        ((*mbmi_ext).mode_context).as_mut_ptr(),
        ((*mbmi).ref_frame).as_mut_ptr(),
    );
    (*mbmi).num_proj_ref = 0 as u8;
    (*mbmi).motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    (*mbmi).set_ref_mv_idx(ref_mv_idx as u8 as u8);
    rd_stats.rate += (*args).ref_frame_cost + (*args).single_comp_cost;
    let drl_cost: i32 = get_drl_cost(
        mbmi,
        mbmi_ext,
        ((*mode_costs).drl_mode_cost0).as_ptr() as *const [i32; 2],
        ref_frame_type,
    ) as i32;
    rd_stats.rate += drl_cost;
    let mut cur_mv: [int_mv; 2] = [int_mv { as_int: 0 }; 2];
    if build_cur_mv(cur_mv.as_mut_ptr(), (*mbmi).mode, cm, x, 0) == 0 {
        return i64::MAX as i64;
    }
    if cfg!(debug_assertions) as i32 != 0 && have_nearmv_in_inter_mode((*mbmi).mode) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"have_nearmv_in_inter_mode(mbmi->mode)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            2191 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"simple_translation_pred_rd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut i: i32 = 0;
    while i < is_comp_pred + 1 {
        (*mbmi).mv[i as usize].as_int = cur_mv[i as usize].as_int;
        i += 1;
    }
    let ref_mv_cost: i32 = cost_mv_ref(mode_costs, (*mbmi).mode, mode_ctx) as i32;
    rd_stats.rate += ref_mv_cost;
    if (rd_stats.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + (0 * (1 << RDDIV_BITS)) as i64
        > ref_best_rd
    {
        return i64::MAX as i64;
    }
    (*mbmi).motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    (*mbmi).num_proj_ref = 0 as u8;
    if is_comp_pred != 0 {
        (*mbmi).interinter_comp.type_0 = COMPOUND_AVERAGE as i32 as COMPOUND_TYPE;
        (*mbmi).set_comp_group_idx(0 as u8 as u8);
        (*mbmi).set_compound_idx(1 as u8 as u8);
    }
    set_default_interp_filters(mbmi, (*cm).features.interp_filter);
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    av1_enc_build_inter_predictor(
        cm,
        xd,
        mi_row,
        mi_col,
        &orig_dst,
        bsize,
        AOM_PLANE_Y,
        AOM_PLANE_Y,
    );
    let mut est_rate: i32 = 0;
    let mut est_dist: i64 = 0;
    (model_rd_sb_fn[MODELRD_CURVFIT as i32 as usize]).expect("non-null function pointer")(
        cpi,
        bsize,
        x,
        xd,
        0,
        0,
        &raw mut est_rate,
        &raw mut est_dist,
        0 as *mut u8,
        0 as *mut i64,
        0 as *mut i32,
        0 as *mut i64,
        0 as *mut i64,
    );
    return ((rd_stats.rate + est_rate) as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + est_dist * (1 << RDDIV_BITS) as i64;
}
#[inline]
unsafe extern "C-unwind" fn mask_set_bit(mask: *mut i32, index: i32) {
    *mask |= 1 << index;
}
#[inline]
extern "C-unwind" fn mask_check_bit(mask: i32, index: i32) -> bool {
    return mask >> index & 0x1 != 0;
}
unsafe extern "C-unwind" fn ref_mv_idx_to_search(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    args: *mut HandleInterModeArgs,
    ref_best_rd: i64,
    bsize: BLOCK_SIZE,
    ref_set: i32,
) -> i32 {
    if ref_set == 1 {
        return 1;
    }
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *const MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let this_mode: PREDICTION_MODE = (*mbmi).mode;
    let mut good_indices: i32 = 0;
    let mut i: i32 = 0;
    while i < ref_set {
        if !ref_mv_idx_early_breakout(
            &raw mut (*cpi).sf,
            &raw mut (*cpi).ref_frame_dist_info,
            x,
            args,
            ref_best_rd,
            i,
        ) {
            mask_set_bit(&raw mut good_indices, i);
        }
        i += 1;
    }
    if (*cpi).sf.inter_sf.prune_mode_search_simple_translation == 0 {
        return good_indices;
    }
    if have_nearmv_in_inter_mode(this_mode) == 0 {
        return good_indices;
    }
    if num_pels_log2_lookup[bsize as usize] as i32 <= 6 {
        return good_indices;
    }
    if av1_is_scaled(get_ref_scale_factors(cm, (*mbmi).ref_frame[0])) != 0
        || (*mbmi).ref_frame[1] as i32 > 0
            && av1_is_scaled(get_ref_scale_factors(cm, (*mbmi).ref_frame[1])) != 0
    {
        return good_indices;
    }
    let mut idx_rdcost: [i64; 3] = [i64::MAX, i64::MAX, i64::MAX];
    let mut ref_mv_idx: i32 = 0;
    while ref_mv_idx < ref_set {
        if mask_check_bit(good_indices, ref_mv_idx) {
            idx_rdcost[ref_mv_idx as usize] =
                simple_translation_pred_rd(cpi, x, args, ref_mv_idx, ref_best_rd, bsize);
        }
        ref_mv_idx += 1;
    }
    let mut best_idx: i32 = 0;
    let mut i_0: i32 = 1;
    while i_0 < MAX_REF_MV_SEARCH {
        if idx_rdcost[i_0 as usize] < idx_rdcost[best_idx as usize] {
            best_idx = i_0;
        }
        i_0 += 1;
    }
    let dth: f64 = if has_second_ref(mbmi) != 0 {
        1.05f64
    } else {
        1.001f64
    };
    let ref_dth: f64 = 5 as f64;
    let mut result: i32 = 0;
    let mut i_1: i32 = 0;
    while i_1 < ref_set {
        if mask_check_bit(good_indices, i_1) as i32 != 0
            && (1.0f64 * idx_rdcost[i_1 as usize] as f64 / idx_rdcost[best_idx as usize] as f64)
                < dth
            && (1.0f64 * idx_rdcost[i_1 as usize] as f64 / ref_best_rd as f64) < ref_dth
        {
            mask_set_bit(&raw mut result, i_1);
        }
        i_1 += 1;
    }
    return result;
}
#[inline]
unsafe extern "C-unwind" fn ref_match_found_in_nb_blocks(
    cur_mbmi: *mut MB_MODE_INFO,
    nb_mbmi: *mut MB_MODE_INFO,
) -> i32 {
    let nb_ref_frames: [MV_REFERENCE_FRAME; 2] = [(*nb_mbmi).ref_frame[0], (*nb_mbmi).ref_frame[1]];
    let cur_ref_frames: [MV_REFERENCE_FRAME; 2] =
        [(*cur_mbmi).ref_frame[0], (*cur_mbmi).ref_frame[1]];
    let is_cur_comp_pred: i32 = has_second_ref(cur_mbmi) as i32;
    let mut match_found: i32 = 0;
    let mut i: i32 = 0;
    while i < is_cur_comp_pred + 1 {
        if cur_ref_frames[i as usize] as i32 == nb_ref_frames[0] as i32
            || cur_ref_frames[i as usize] as i32 == nb_ref_frames[1] as i32
        {
            match_found = 1;
        }
        i += 1;
    }
    return match_found;
}
#[inline]
unsafe extern "C-unwind" fn find_ref_match_in_above_nbs(
    total_mi_cols: i32,
    xd: *mut MACROBLOCKD,
) -> i32 {
    if !(*xd).up_available {
        return 1;
    }
    let mi_col: i32 = (*xd).mi_col;
    let cur_mbmi: *mut *mut MB_MODE_INFO = (*xd).mi;
    let prev_row_mi: *mut *mut MB_MODE_INFO = ((*xd).mi)
        .offset(-(mi_col as isize))
        .offset(-((1 * (*xd).mi_stride) as isize));
    let end_col: i32 = if (mi_col + (*xd).width as i32) < total_mi_cols {
        mi_col + (*xd).width as i32
    } else {
        total_mi_cols
    };
    let mut mi_step: u8 = 0;
    let mut above_mi_col: i32 = mi_col;
    while above_mi_col < end_col {
        let above_mi: *mut *mut MB_MODE_INFO = prev_row_mi.offset(above_mi_col as isize);
        mi_step = mi_size_wide[(**above_mi.offset(0)).bsize as usize];
        let mut match_found: i32 = 0;
        if is_inter_block(*above_mi) != 0 {
            match_found = ref_match_found_in_nb_blocks(*cur_mbmi, *above_mi);
        }
        if match_found != 0 {
            return 1;
        }
        above_mi_col += mi_step as i32;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn find_ref_match_in_left_nbs(
    total_mi_rows: i32,
    xd: *mut MACROBLOCKD,
) -> i32 {
    if !(*xd).left_available {
        return 1;
    }
    let mi_row: i32 = (*xd).mi_row;
    let cur_mbmi: *mut *mut MB_MODE_INFO = (*xd).mi;
    let prev_col_mi: *mut *mut MB_MODE_INFO = ((*xd).mi)
        .offset(-(1 as isize))
        .offset(-((mi_row * (*xd).mi_stride) as isize));
    let end_row: i32 = if (mi_row + (*xd).height as i32) < total_mi_rows {
        mi_row + (*xd).height as i32
    } else {
        total_mi_rows
    };
    let mut mi_step: u8 = 0;
    let mut left_mi_row: i32 = mi_row;
    while left_mi_row < end_row {
        let left_mi: *mut *mut MB_MODE_INFO =
            prev_col_mi.offset((left_mi_row * (*xd).mi_stride) as isize);
        mi_step = mi_size_high[(**left_mi.offset(0)).bsize as usize];
        let mut match_found: i32 = 0;
        if is_inter_block(*left_mi) != 0 {
            match_found = ref_match_found_in_nb_blocks(*cur_mbmi, *left_mi);
        }
        if match_found != 0 {
            return 1;
        }
        left_mi_row += mi_step as i32;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn get_block_level_tpl_stats(
    cpi: *mut AV1_COMP,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    valid_refs: *mut i32,
    inter_cost_info_from_tpl: *mut PruneInfoFromTpl,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*(*cpi).ppi).gf_group.size > 0)
            || ((*cpi).gf_frame_index as i32) < (*(*cpi).ppi).gf_group.size)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            2428 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"get_block_level_tpl_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let tpl_idx: i32 = (*cpi).gf_frame_index as i32;
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    if av1_tpl_stats_ready(tpl_data, tpl_idx) == 0 {
        return;
    }
    let tpl_frame: *const TplDepFrame =
        &raw mut *((*tpl_data).tpl_frame).offset(tpl_idx as isize) as *mut TplDepFrame;
    let tpl_stats: *const TplDepStats = (*tpl_frame).tpl_stats_ptr;
    let mi_wide: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_high: i32 = mi_size_high[bsize as usize] as i32;
    let tpl_stride: i32 = (*tpl_frame).stride;
    let step: i32 = 1 << (*tpl_data).tpl_stats_block_mis_log2 as i32;
    let mi_col_sr: i32 =
        coded_to_superres_mi(mi_col, (*cm).superres_scale_denominator as i32) as i32;
    let mi_col_end_sr: i32 =
        coded_to_superres_mi(mi_col + mi_wide, (*cm).superres_scale_denominator as i32) as i32;
    let mi_cols_sr: i32 = av1_pixels_to_mi((*cm).superres_upscaled_width) as i32;
    let row_step: i32 = step;
    let col_step_sr: i32 =
        coded_to_superres_mi(step, (*cm).superres_scale_denominator as i32) as i32;
    let mut row: i32 = mi_row;
    while row
        < (if mi_row + mi_high < (*cm).mi_params.mi_rows {
            mi_row + mi_high
        } else {
            (*cm).mi_params.mi_rows
        })
    {
        let mut col: i32 = mi_col_sr;
        while col
            < (if mi_col_end_sr < mi_cols_sr {
                mi_col_end_sr
            } else {
                mi_cols_sr
            })
        {
            let this_stats: *const TplDepStats = &*tpl_stats.offset((av1_tpl_ptr_pos
                as unsafe extern "C-unwind" fn(i32, i32, i32, u8) -> i32)(
                row,
                col,
                tpl_stride,
                (*tpl_data).tpl_stats_block_mis_log2,
            ) as isize) as *const TplDepStats;
            let mut ref_idx: i32 = 0;
            while ref_idx < INTER_REFS_PER_FRAME as i32 {
                (*inter_cost_info_from_tpl).ref_inter_cost[ref_idx as usize] +=
                    (*this_stats).pred_error[ref_idx as usize];
                ref_idx += 1;
            }
            col += col_step_sr;
        }
        row += row_step;
    }
    let mut best_inter_cost: i64 = i64::MAX as i64;
    let mut ref_idx_0: i32 = 0;
    while ref_idx_0 < INTER_REFS_PER_FRAME as i32 {
        let cur_inter_cost: i64 = (*inter_cost_info_from_tpl).ref_inter_cost[ref_idx_0 as usize];
        if cur_inter_cost != 0 as i64
            && cur_inter_cost < best_inter_cost
            && *valid_refs.offset(ref_idx_0 as isize) != 0
        {
            best_inter_cost = cur_inter_cost;
        }
        ref_idx_0 += 1;
    }
    (*inter_cost_info_from_tpl).best_inter_cost = best_inter_cost;
}
#[inline]
unsafe extern "C-unwind" fn prune_modes_based_on_tpl_stats(
    inter_cost_info_from_tpl: *mut PruneInfoFromTpl,
    refs: *const i32,
    ref_mv_idx: i32,
    this_mode: PREDICTION_MODE,
    prune_mode_level: i32,
) -> i32 {
    let is_ref_last2: i32 =
        (*refs.offset(0) == LAST2_FRAME as i32 || *refs.offset(1) == LAST2_FRAME as i32) as i32;
    if prune_mode_level == 1 && is_ref_last2 == 0 {
        return 0;
    }
    let have_newmv: i32 = have_newmv_in_inter_mode(this_mode) as i32;
    if prune_mode_level == 2 && have_newmv != 0 {
        return 0;
    }
    let best_inter_cost: i64 = (*inter_cost_info_from_tpl).best_inter_cost;
    if best_inter_cost == i64::MAX as i64 {
        return 0;
    }
    let mut cur_inter_cost: i64 = 0;
    let is_comp_pred: i32 = (*refs.offset(1) > INTRA_FRAME as i32) as i32;
    if is_comp_pred == 0 {
        cur_inter_cost = (*inter_cost_info_from_tpl).ref_inter_cost[(*refs.offset(0) - 1) as usize];
    } else {
        let inter_cost_ref0: i64 =
            (*inter_cost_info_from_tpl).ref_inter_cost[(*refs.offset(0) - 1) as usize];
        let inter_cost_ref1: i64 =
            (*inter_cost_info_from_tpl).ref_inter_cost[(*refs.offset(1) - 1) as usize];
        cur_inter_cost = if inter_cost_ref0 > inter_cost_ref1 {
            inter_cost_ref0
        } else {
            inter_cost_ref1
        };
    }
    if is_ref_last2 != 0 {
        return (cur_inter_cost > best_inter_cost) as i32;
    }
    let is_globalmv: i32 =
        (this_mode as i32 == GLOBALMV as i32 || this_mode as i32 == GLOBAL_GLOBALMV as i32) as i32;
    let prune_index: i32 = if is_globalmv != 0 {
        MAX_REF_MV_SEARCH
    } else {
        ref_mv_idx
    };
    let prune_level: i32 = prune_mode_level - 2;
    static tpl_inter_mode_prune_mul_factor: [[i32; 4]; 3] =
        [[6, 6, 6, 4], [6, 4, 4, 4], [5, 4, 4, 4]];
    if cur_inter_cost
        > tpl_inter_mode_prune_mul_factor[prune_level as usize][prune_index as usize] as i64
            * best_inter_cost
            >> 2
    {
        return 1;
    }
    return 0;
}
unsafe extern "C-unwind" fn process_compound_inter_mode(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    args: *mut HandleInterModeArgs,
    ref_best_rd: i64,
    cur_mv: *mut int_mv,
    bsize: BLOCK_SIZE,
    compmode_interinter_cost: *mut i32,
    rd_buffers: *const CompoundTypeRdBuffers,
    orig_dst: *const BUFFER_SET,
    tmp_dst: *const BUFFER_SET,
    rate_mv: *mut i32,
    rd_stats: *mut RD_STATS,
    skip_rd: *mut i64,
    skip_build_pred: *mut i32,
) -> i32 {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let masked_compound_used: i32 = (is_any_masked_compound_used(bsize) != 0
        && (*(*cm).seq_params).enable_masked_compound as i32 != 0)
        as i32;
    let mode_search_mask: i32 = 1 << COMPOUND_AVERAGE as i32
        | 1 << COMPOUND_DISTWTD as i32
        | 1 << COMPOUND_WEDGE as i32
        | 1 << COMPOUND_DIFFWTD as i32;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mut is_luma_interp_done: i32 = 0;
    set_default_interp_filters(mbmi, (*cm).features.interp_filter);
    let mut best_rd_compound: i64 = 0;
    let mut rd_thresh: i64 = 0;
    let comp_type_rd_shift: i32 = COMP_TYPE_RD_THRESH_SHIFT;
    let comp_type_rd_scale: i32 = COMP_TYPE_RD_THRESH_SCALE;
    rd_thresh =
        get_rd_thresh_from_best_rd(ref_best_rd, 1 << comp_type_rd_shift, comp_type_rd_scale);
    *compmode_interinter_cost = av1_compound_type_rd(
        cpi,
        x,
        args,
        bsize,
        cur_mv,
        mode_search_mask,
        masked_compound_used,
        orig_dst,
        tmp_dst,
        rd_buffers,
        rate_mv,
        &raw mut best_rd_compound,
        rd_stats,
        ref_best_rd,
        *skip_rd.offset(1),
        &raw mut is_luma_interp_done,
        rd_thresh,
    );
    if ref_best_rd < i64::MAX as i64
        && (best_rd_compound >> comp_type_rd_shift) * comp_type_rd_scale as i64 > ref_best_rd
    {
        restore_dst_buf(xd, *orig_dst, num_planes);
        return 1;
    }
    if (*mbmi).interinter_comp.type_0 as i32 == COMPOUND_AVERAGE as i32 && is_luma_interp_done != 0
    {
        if num_planes > 1 {
            av1_enc_build_inter_predictor(
                cm,
                xd,
                mi_row,
                mi_col,
                orig_dst,
                bsize,
                AOM_PLANE_U,
                num_planes - 1,
            );
        }
        *skip_build_pred = INTERP_SKIP_LUMA_SKIP_CHROMA as i32;
    }
    return 0;
}
unsafe extern "C-unwind" fn prune_ref_mv_idx_search(
    ref_mv_idx: i32,
    best_ref_mv_idx: i32,
    save_mv: *mut [int_mv; 2],
    mbmi: *mut MB_MODE_INFO,
    pruning_factor: i32,
) -> i32 {
    let mut i: i32 = 0;
    let is_comp_pred: i32 = has_second_ref(mbmi) as i32;
    let thr: i32 = 1 + is_comp_pred << pruning_factor + 1;
    if ref_mv_idx > 0 {
        let mut idx: i32 = 0;
        while idx < ref_mv_idx {
            if !((*save_mv.offset(idx as isize))[0].as_int == INVALID_MV as u32) {
                let mut mv_diff: i32 = 0;
                i = 0;
                while i < 1 + is_comp_pred {
                    mv_diff += abs((*save_mv.offset(idx as isize))[i as usize].as_mv.row as i32
                        - (*mbmi).mv[i as usize].as_mv.row as i32)
                        + abs((*save_mv.offset(idx as isize))[i as usize].as_mv.col as i32
                            - (*mbmi).mv[i as usize].as_mv.col as i32);
                    i += 1;
                }
                if best_ref_mv_idx == -1 && mv_diff <= thr {
                    return 1;
                }
            }
            idx += 1;
        }
    }
    if ref_mv_idx < MAX_REF_MV_SEARCH - 1 {
        i = 0;
        while i < is_comp_pred + 1 {
            (*save_mv.offset(ref_mv_idx as isize))[i as usize].as_int =
                (*mbmi).mv[i as usize].as_int;
            i += 1;
        }
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn prune_zero_mv_with_sse(
    fn_ptr: *const aom_variance_fn_ptr_t,
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    args: *const HandleInterModeArgs,
    prune_zero_mv_with_sse_0: i32,
) -> i32 {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let is_comp_pred: i32 = has_second_ref(mbmi) as i32;
    let refs: *const MV_REFERENCE_FRAME = ((*mbmi).ref_frame).as_ptr();
    let mut idx: i32 = 0;
    while idx < 1 + is_comp_pred {
        if (*((*xd).global_motion).offset(*refs.offset(idx as isize) as isize)).wmtype as i32
            != IDENTITY as i32
        {
            if cfg!(debug_assertions) as i32 != 0
                && !((*((*xd).global_motion).offset(*refs.offset(idx as isize) as isize)).wmtype
                    as i32
                    != TRANSLATION as i32)
            {
                crate::platform::ferrisma_assert_fail(
                    b"xd->global_motion[refs[idx]].wmtype != TRANSLATION\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                    2704 as u32,
                    (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                        *b"prune_zero_mv_with_sse\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return 0;
        }
        if cfg!(debug_assertions) as i32 != 0 && !((*mbmi).mv[idx as usize].as_int == 0 as u32) {
            crate::platform::ferrisma_assert_fail(
                b"mbmi->mv[idx].as_int == 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                2709 as u32,
                (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                    *b"prune_zero_mv_with_sse\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if (*args).best_single_sse_in_refs[*refs.offset(idx as isize) as usize] == i32::MAX as u32 {
            return 0;
        }
        idx += 1;
    }
    let mut this_sse_sum: u32 = 0 as u32;
    let mut best_sse_sum: u32 = 0 as u32;
    let mut idx_0: i32 = 0;
    while idx_0 < 1 + is_comp_pred {
        let p: *const macroblock_plane =
            &*((*x).plane).as_ptr().offset(AOM_PLANE_Y as isize) as *const macroblock_plane;
        let pd: *const macroblockd_plane = ((*xd).plane).as_ptr();
        let src_buf: *const buf_2d = &(*p).src;
        let ref_buf: *const buf_2d = &*((*pd).pre).as_ptr().offset(idx_0 as isize) as *const buf_2d;
        let src: *const u8 = (*src_buf).buf;
        let ref_0: *const u8 = (*ref_buf).buf;
        let src_stride: i32 = (*src_buf).stride;
        let ref_stride: i32 = (*ref_buf).stride;
        let mut this_sse: u32 = 0;
        ((*fn_ptr.offset(bsize as isize)).vf).expect("non-null function pointer")(
            ref_0,
            ref_stride,
            src,
            src_stride,
            &raw mut this_sse,
        );
        this_sse_sum = this_sse_sum.wrapping_add(this_sse);
        let best_sse: u32 = (*args).best_single_sse_in_refs[*refs.offset(idx_0 as isize) as usize];
        best_sse_sum = best_sse_sum.wrapping_add(best_sse);
        idx_0 += 1;
    }
    let mul: f64 = if prune_zero_mv_with_sse_0 > 1 {
        1.00f64
    } else {
        1.25f64
    };
    if this_sse_sum as f64 > mul * best_sse_sum as f64 {
        return 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn fast_interp_search(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) -> bool {
    static filters_ref_set: [InterpFilters; 3] = [
        {
            let init = InterpFilters {
                y_filter: EIGHTTAP_REGULAR as i32 as u16,
                x_filter: EIGHTTAP_REGULAR as i32 as u16,
            };
            init
        },
        {
            let init = InterpFilters {
                y_filter: EIGHTTAP_SMOOTH as i32 as u16,
                x_filter: EIGHTTAP_SMOOTH as i32 as u16,
            };
            init
        },
        {
            let init = InterpFilters {
                y_filter: MULTITAP_SHARP as i32 as u16,
                x_filter: MULTITAP_SHARP as i32 as u16,
            };
            init
        },
    ];
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mut best_cost: i64 = i64::MAX as i64;
    let mut best_filter_index: i32 = -1;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let is_240p_or_lesser: i32 = ((if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) <= 240) as i32;
    if cfg!(debug_assertions) as i32 != 0 && is_inter_mode((*mi).mode) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"is_inter_mode(mi->mode)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            2782 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"fast_interp_search\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*mi).motion_mode as i32 == SIMPLE_TRANSLATION as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"mi->motion_mode == SIMPLE_TRANSLATION\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            2783 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"fast_interp_search\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && is_inter_compound_mode((*mi).mode) != 0 {
        crate::platform::ferrisma_assert_fail(
            b"!is_inter_compound_mode(mi->mode)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            2784 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"fast_interp_search\0"))
                .as_ptr(),
        );
    } else {
    };
    if av1_is_interp_needed(xd) == 0 {
        return 0 != 0;
    }
    let pd: *mut macroblockd_plane = ((*xd).plane).as_mut_ptr();
    let orig_dst: BUFFER_SET = {
        let init = BUFFER_SET {
            plane: [
                (*pd.offset(0)).dst.buf,
                (*pd.offset(1)).dst.buf,
                (*pd.offset(2)).dst.buf,
            ],
            stride: [
                (*pd.offset(0)).dst.stride,
                (*pd.offset(1)).dst.stride,
                (*pd.offset(2)).dst.stride,
            ],
        };
        init
    };
    let tmp_buf: *mut u8 = get_buf_by_bd(xd, (*x).tmp_pred_bufs[0]) as *mut u8;
    let tmp_dst: BUFFER_SET = {
        let init = BUFFER_SET {
            plane: [
                tmp_buf,
                tmp_buf.offset((1 * MAX_SB_SQUARE) as isize),
                tmp_buf.offset((2 * MAX_SB_SQUARE) as isize),
            ],
            stride: [MAX_SB_SIZE, MAX_SB_SIZE, MAX_SB_SIZE],
        };
        init
    };
    let mut dst_bufs: [*const BUFFER_SET; 2] = [&orig_dst, &tmp_dst];
    let mut current_block_15: u64;
    let mut i: i32 = 0;
    while i < 3 {
        if is_240p_or_lesser != 0 {
            if filters_ref_set[i as usize].x_filter as i32 == EIGHTTAP_SMOOTH as i32 {
                current_block_15 = 4;
            } else {
                current_block_15 = 5;
            }
        } else if filters_ref_set[i as usize].x_filter as i32 == MULTITAP_SHARP as i32 {
            current_block_15 = 4;
        } else {
            current_block_15 = 5;
        }
        match current_block_15 {
            5 => {
                let mut cost: i64 = 0;
                let mut tmp_rd: RD_STATS = {
                    let init = RD_STATS {
                        rate: 0,
                        zero_rate: 0,
                        dist: 0,
                        rdcost: 0,
                        sse: 0,
                        skip_txfm: 0,
                    };
                    init
                };
                (*mi).interp_filters.as_filters = filters_ref_set[i as usize];
                av1_enc_build_inter_predictor_y(xd, mi_row, mi_col);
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
                    AOM_PLANE_Y,
                    AOM_PLANE_Y,
                    &raw mut tmp_rd.rate,
                    &raw mut tmp_rd.dist,
                    &raw mut tmp_rd.skip_txfm,
                    &raw mut tmp_rd.sse,
                    0 as *mut i32,
                    0 as *mut i64,
                    0 as *mut i64,
                );
                tmp_rd.rate += av1_get_switchable_rate(
                    x,
                    xd,
                    (*cm).features.interp_filter,
                    (*(*cm).seq_params).enable_dual_filter as i32,
                );
                cost = (tmp_rd.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                    + tmp_rd.dist * (1 << RDDIV_BITS) as i64;
                if cost < best_cost {
                    best_filter_index = i;
                    best_cost = cost;
                    swap_dst_buf(xd, dst_bufs.as_mut_ptr(), num_planes);
                }
            }
            _ => {}
        }
        i += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(best_filter_index >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"best_filter_index >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            2832 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"fast_interp_search\0"))
                .as_ptr(),
        );
    } else {
    };
    (*mi).interp_filters.as_filters = filters_ref_set[best_filter_index as usize];
    let is_best_pred_in_orig: bool = &orig_dst as *const BUFFER_SET == dst_bufs[1];
    if is_best_pred_in_orig {
        swap_dst_buf(xd, dst_bufs.as_mut_ptr(), num_planes);
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(&orig_dst as *const BUFFER_SET == dst_bufs[0]) {
            crate::platform::ferrisma_assert_fail(
                b"&orig_dst == dst_bufs[0]\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                2844 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"fast_interp_search\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !((*xd).plane[0].dst.buf == orig_dst.plane[0]) {
            crate::platform::ferrisma_assert_fail(
                b"xd->plane[AOM_PLANE_Y].dst.buf == orig_dst.plane[AOM_PLANE_Y]\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                2845 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"fast_interp_search\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let width: i32 = block_size_wide[bsize as usize] as i32;
        let height: i32 = block_size_high[bsize as usize] as i32;
        let is_hbd: bool = is_cur_buf_hbd(xd) != 0;
        if is_hbd {
            aom_highbd_convolve_copy_c(
                ((tmp_dst.plane[0] as usize) << 1) as *mut u16,
                tmp_dst.stride[AOM_PLANE_Y as usize] as isize,
                ((orig_dst.plane[0] as usize) << 1) as *mut u16,
                orig_dst.stride[AOM_PLANE_Y as usize] as isize,
                width,
                height,
            );
        } else {
            aom_convolve_copy_c(
                tmp_dst.plane[AOM_PLANE_Y as usize],
                tmp_dst.stride[AOM_PLANE_Y as usize] as isize,
                orig_dst.plane[AOM_PLANE_Y as usize],
                orig_dst.stride[AOM_PLANE_Y as usize] as isize,
                width,
                height,
            );
        }
    }
    if num_planes > 1 {
        av1_enc_build_inter_predictor(
            cm,
            xd,
            mi_row,
            mi_col,
            0 as *const BUFFER_SET,
            bsize,
            AOM_PLANE_U,
            AOM_PLANE_V,
        );
    }
    return 1 != 0;
}
unsafe extern "C-unwind" fn handle_inter_mode(
    cpi: *mut AV1_COMP,
    tile_data: *mut TileDataEnc,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    rd_stats: *mut RD_STATS,
    rd_stats_y: *mut RD_STATS,
    rd_stats_uv: *mut RD_STATS,
    args: *mut HandleInterModeArgs,
    mut ref_best_rd: i64,
    tmp_buf: *mut u8,
    rd_buffers: *const CompoundTypeRdBuffers,
    best_est_rd: *mut i64,
    do_tx_search: i32,
    inter_modes_info: *mut InterModesInfo,
    motion_mode_cand: *mut motion_mode_candidate,
    skip_rd: *mut i64,
    inter_cost_info_from_tpl: *mut PruneInfoFromTpl,
    yrd: *mut i64,
) -> i64 {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mbmi_ext: *mut MB_MODE_INFO_EXT = &raw mut (*x).mbmi_ext;
    let txfm_info: *mut TxfmSearchInfo = &raw mut (*x).txfm_search_info;
    let is_comp_pred: i32 = has_second_ref(mbmi) as i32;
    let this_mode: PREDICTION_MODE = (*mbmi).mode;
    let tpl_data: *const TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let prune_modes_based_on_tpl: i32 = ((*cpi).sf.inter_sf.prune_inter_modes_based_on_tpl != 0
        && av1_tpl_stats_ready(tpl_data, (*cpi).gf_frame_index as i32) != 0)
        as i32;
    let mut i: i32 = 0;
    let refs: [i32; 2] = [
        (*mbmi).ref_frame[0] as i32,
        if ((*mbmi).ref_frame[1] as i32) < 0 {
            0
        } else {
            (*mbmi).ref_frame[1] as i32
        },
    ];
    let mut rate_mv: i32 = 0;
    let mut rd: i64 = i64::MAX as i64;
    let pd: *mut macroblockd_plane = ((*xd).plane).as_mut_ptr();
    let orig_dst: BUFFER_SET = {
        let init = BUFFER_SET {
            plane: [
                (*pd.offset(0)).dst.buf,
                (*pd.offset(1)).dst.buf,
                (*pd.offset(2)).dst.buf,
            ],
            stride: [
                (*pd.offset(0)).dst.stride,
                (*pd.offset(1)).dst.stride,
                (*pd.offset(2)).dst.stride,
            ],
        };
        init
    };
    let tmp_dst: BUFFER_SET = {
        let init = BUFFER_SET {
            plane: [
                tmp_buf,
                tmp_buf.offset((1 * MAX_SB_SQUARE) as isize),
                tmp_buf.offset((2 * MAX_SB_SQUARE) as isize),
            ],
            stride: [MAX_SB_SIZE, MAX_SB_SIZE, MAX_SB_SIZE],
        };
        init
    };
    let mut ret_val: i64 = i64::MAX as i64;
    let ref_frame_type: i8 = av1_ref_frame_type(((*mbmi).ref_frame).as_mut_ptr()) as i8;
    let mut best_rd_stats: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut best_rd_stats_y: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut best_rd_stats_uv: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut best_rd: i64 = i64::MAX as i64;
    let mut best_tx_type_map: [u8; 1024] = [0; 1024];
    let mut best_yrd: i64 = i64::MAX as i64;
    let mut best_mbmi: MB_MODE_INFO = *mbmi;
    let mut best_xskip_txfm: i32 = 0;
    let mut newmv_ret_val: i64 = i64::MAX as i64;
    let mut mode_info: [inter_mode_info; 3] = [inter_mode_info {
        drl_cost: 0,
        full_search_mv: int_mv { as_int: 0 },
        full_mv_rate: 0,
        full_mv_bestsme: 0,
        skip: 0,
    }; 3];
    let mut ref_match_found_in_above_nb: i32 = 0;
    let mut ref_match_found_in_left_nb: i32 = 0;
    if prune_modes_based_on_tpl != 0 {
        ref_match_found_in_above_nb = find_ref_match_in_above_nbs((*cm).mi_params.mi_cols, xd);
        ref_match_found_in_left_nb = find_ref_match_in_left_nbs((*cm).mi_params.mi_rows, xd);
    }
    let ref_set: i32 = get_drl_refmv_count(x, ((*mbmi).ref_frame).as_mut_ptr(), this_mode) as i32;
    let mut save_mv: [[int_mv; 2]; 2] = [[int_mv { as_int: 0 }; 2]; 2];
    let mut best_ref_mv_idx: i32 = -1;
    let idx_mask: i32 = ref_mv_idx_to_search(cpi, x, args, ref_best_rd, bsize, ref_set) as i32;
    let mode_ctx: i16 = av1_mode_context_analyzer(
        ((*mbmi_ext).mode_context).as_mut_ptr(),
        ((*mbmi).ref_frame).as_mut_ptr(),
    ) as i16;
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let ref_mv_cost: i32 = cost_mv_ref(mode_costs, this_mode, mode_ctx) as i32;
    let base_rate: i32 = (*args).ref_frame_cost + (*args).single_comp_cost + ref_mv_cost;
    i = 0;
    while i < MAX_REF_MV_SEARCH - 1 {
        save_mv[i as usize][0].as_int = INVALID_MV as u32;
        save_mv[i as usize][1].as_int = INVALID_MV as u32;
        i += 1;
    }
    (*args).start_mv_cnt = 0;
    let mut current_block_70: u64;
    let mut ref_mv_idx: i32 = 0;
    while ref_mv_idx < ref_set {
        (*mbmi).set_ref_mv_idx(ref_mv_idx as u8 as u8);
        mode_info[ref_mv_idx as usize].full_search_mv.as_int = INVALID_MV as u32;
        mode_info[ref_mv_idx as usize].full_mv_bestsme = i32::MAX;
        let drl_cost: i32 = get_drl_cost(
            mbmi,
            mbmi_ext,
            ((*mode_costs).drl_mode_cost0).as_ptr() as *const [i32; 2],
            ref_frame_type,
        ) as i32;
        mode_info[ref_mv_idx as usize].drl_cost = drl_cost;
        mode_info[ref_mv_idx as usize].skip = 0;
        if mask_check_bit(idx_mask, ref_mv_idx) {
            if prune_modes_based_on_tpl != 0
                && ref_match_found_in_above_nb == 0
                && ref_match_found_in_left_nb == 0
                && ref_best_rd != i64::MAX as i64
            {
                if prune_modes_based_on_tpl_stats(
                    inter_cost_info_from_tpl,
                    refs.as_ptr(),
                    ref_mv_idx,
                    this_mode,
                    (*cpi).sf.inter_sf.prune_inter_modes_based_on_tpl,
                ) != 0
                {
                    current_block_70 = 6;
                } else {
                    current_block_70 = 7;
                }
            } else {
                current_block_70 = 7;
            }
            match current_block_70 {
                6 => {}
                _ => {
                    av1_init_rd_stats(rd_stats);
                    (*mbmi).interinter_comp.type_0 = COMPOUND_AVERAGE as i32 as COMPOUND_TYPE;
                    (*mbmi).set_comp_group_idx(0 as u8 as u8);
                    (*mbmi).set_compound_idx(1 as u8 as u8);
                    if (*mbmi).ref_frame[1] as i32 == INTRA_FRAME as i32 {
                        (*mbmi).ref_frame[1] = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
                    }
                    (*mbmi).num_proj_ref = 0 as u8;
                    (*mbmi).motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
                    (*rd_stats).rate = base_rate;
                    (*rd_stats).rate += drl_cost;
                    let mut rs: i32 = 0;
                    let mut compmode_interinter_cost: i32 = 0;
                    let mut cur_mv: [int_mv; 2] = [int_mv { as_int: 0 }; 2];
                    let skip_repeated_ref_mv: i32 = if is_comp_pred != 0 {
                        0
                    } else {
                        (*cpi).sf.inter_sf.skip_repeated_ref_mv
                    };
                    if !(build_cur_mv(cur_mv.as_mut_ptr(), this_mode, cm, x, skip_repeated_ref_mv)
                        == 0)
                    {
                        if have_newmv_in_inter_mode(this_mode) != 0 {
                            newmv_ret_val = handle_newmv(
                                cpi,
                                x,
                                bsize,
                                cur_mv.as_mut_ptr(),
                                &raw mut rate_mv,
                                args,
                                mode_info.as_mut_ptr(),
                            );
                            if newmv_ret_val != 0 as i64 {
                                current_block_70 = 6;
                            } else {
                                if is_inter_singleref_mode(this_mode) != 0
                                    && cur_mv[0].as_int != INVALID_MV as u32
                                {
                                    let ref_0: MV_REFERENCE_FRAME = refs[0] as MV_REFERENCE_FRAME;
                                    let this_sse: u32 = (*x).pred_sse[ref_0 as usize];
                                    if this_sse < (*args).best_single_sse_in_refs[ref_0 as usize] {
                                        (*args).best_single_sse_in_refs[ref_0 as usize] = this_sse;
                                    }
                                    if (*cpi).sf.rt_sf.skip_newmv_mode_based_on_sse != 0 {
                                        let th_idx: i32 =
                                            (*cpi).sf.rt_sf.skip_newmv_mode_based_on_sse - 1;
                                        let pix_idx: i32 =
                                            num_pels_log2_lookup[bsize as usize] as i32 - 4;
                                        let scale_factor: [[f64; 11]; 3] = [
                                            [
                                                0.7f64, 0.7f64, 0.7f64, 0.7f64, 0.7f64, 0.8f64,
                                                0.8f64, 0.9f64, 0.9f64, 0.9f64, 0.9f64,
                                            ],
                                            [
                                                0.7f64, 0.7f64, 0.7f64, 0.7f64, 0.8f64, 0.8f64,
                                                1 as f64, 1 as f64, 1 as f64, 1 as f64, 1 as f64,
                                            ],
                                            [
                                                0.7f64, 0.7f64, 0.7f64, 0.7f64, 1 as f64, 1 as f64,
                                                1 as f64, 1 as f64, 1 as f64, 1 as f64, 1 as f64,
                                            ],
                                        ];
                                        if cfg!(debug_assertions) as i32 != 0 && !(pix_idx >= 0) {
                                            crate::platform::ferrisma_assert_fail(
                                                b"pix_idx >= 0\0" as *const u8
                                                    as *const core::ffi::c_char,
                                                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                                                    as *const core::ffi::c_char,
                                                3121 as u32,
                                                (::core::mem::transmute::<
                                                    [u8; 18],
                                                    [core::ffi::c_char; 18],
                                                >(
                                                    *b"handle_inter_mode\0"
                                                ))
                                                .as_ptr(),
                                            );
                                        } else {
                                        };
                                        if cfg!(debug_assertions) as i32 != 0 && !(th_idx <= 2) {
                                            crate::platform::ferrisma_assert_fail(
                                                b"th_idx <= 2\0" as *const u8
                                                    as *const core::ffi::c_char,
                                                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                                                    as *const core::ffi::c_char,
                                                3122 as u32,
                                                (::core::mem::transmute::<
                                                    [u8; 18],
                                                    [core::ffi::c_char; 18],
                                                >(
                                                    *b"handle_inter_mode\0"
                                                ))
                                                .as_ptr(),
                                            );
                                        } else {
                                        };
                                        if ((*args).best_pred_sse as f64)
                                            < scale_factor[th_idx as usize][pix_idx as usize]
                                                * this_sse as f64
                                        {
                                            current_block_70 = 6;
                                        } else {
                                            current_block_70 = 8;
                                        }
                                    } else {
                                        current_block_70 = 8;
                                    }
                                } else {
                                    current_block_70 = 8;
                                }
                                match current_block_70 {
                                    6 => {}
                                    _ => {
                                        (*rd_stats).rate += rate_mv;
                                        current_block_70 = 9;
                                    }
                                }
                            }
                        } else {
                            current_block_70 = 9;
                        }
                        match current_block_70 {
                            6 => {}
                            _ => {
                                i = 0;
                                while i < is_comp_pred + 1 {
                                    (*mbmi).mv[i as usize].as_int = cur_mv[i as usize].as_int;
                                    i += 1;
                                }
                                if !(((*rd_stats).rate as i64 * (*x).rdmult as i64
                                    + (1 << 9 >> 1) as i64
                                    >> 9)
                                    + (0 * (1 << RDDIV_BITS)) as i64
                                    > ref_best_rd
                                    && (*mbmi).mode as i32 != NEARESTMV as i32
                                    && (*mbmi).mode as i32 != NEAREST_NEARESTMV as i32)
                                {
                                    if !((*cpi).sf.inter_sf.prune_ref_mv_idx_search != 0
                                        && is_comp_pred != 0
                                        && prune_ref_mv_idx_search(
                                            ref_mv_idx,
                                            best_ref_mv_idx,
                                            save_mv.as_mut_ptr(),
                                            mbmi,
                                            (*cpi).sf.inter_sf.prune_ref_mv_idx_search,
                                        ) != 0)
                                    {
                                        if (*cpi).sf.gm_sf.prune_zero_mv_with_sse != 0
                                            && (this_mode as i32 == GLOBALMV as i32
                                                || this_mode as i32 == GLOBAL_GLOBALMV as i32)
                                        {
                                            if prune_zero_mv_with_sse(
                                                ((*(*cpi).ppi).fn_ptr).as_mut_ptr(),
                                                x,
                                                bsize,
                                                args,
                                                (*cpi).sf.gm_sf.prune_zero_mv_with_sse,
                                            ) != 0
                                            {
                                                current_block_70 = 6;
                                            } else {
                                                current_block_70 = 10;
                                            }
                                        } else {
                                            current_block_70 = 10;
                                        }
                                        match current_block_70 {
                                            6 => {}
                                            _ => {
                                                let mut skip_build_pred: i32 =
                                                    INTERP_EVAL_LUMA_EVAL_CHROMA as i32;
                                                let mi_row: i32 = (*xd).mi_row;
                                                let mi_col: i32 = (*xd).mi_col;
                                                if is_comp_pred != 0 {
                                                    let not_best_mode: i32 =
                                                        process_compound_inter_mode(
                                                            cpi,
                                                            x,
                                                            args,
                                                            ref_best_rd,
                                                            cur_mv.as_mut_ptr(),
                                                            bsize,
                                                            &raw mut compmode_interinter_cost,
                                                            rd_buffers,
                                                            &orig_dst,
                                                            &tmp_dst,
                                                            &raw mut rate_mv,
                                                            rd_stats,
                                                            skip_rd,
                                                            &raw mut skip_build_pred,
                                                        )
                                                            as i32;
                                                    if not_best_mode != 0 {
                                                        current_block_70 = 6;
                                                    } else {
                                                        current_block_70 = 11;
                                                    }
                                                } else {
                                                    current_block_70 = 11;
                                                }
                                                match current_block_70 {
                                                    6 => {}
                                                    _ => {
                                                        if !(*args).skip_ifs {
                                                            ret_val =
                                                                av1_interpolation_filter_search(
                                                                    x,
                                                                    cpi,
                                                                    tile_data,
                                                                    bsize,
                                                                    &tmp_dst,
                                                                    &orig_dst,
                                                                    &raw mut rd,
                                                                    &raw mut rs,
                                                                    &raw mut skip_build_pred,
                                                                    args,
                                                                    ref_best_rd,
                                                                );
                                                            if !((*args).modelled_rd).is_null()
                                                                && is_comp_pred == 0
                                                            {
                                                                (*((*args).modelled_rd)
                                                                    .offset(this_mode as isize))
                                                                    [ref_mv_idx as usize]
                                                                    [refs[0] as usize] = rd;
                                                            }
                                                            if ret_val != 0 as i64 {
                                                                restore_dst_buf(xd, orig_dst, num_planes);
                                                                current_block_70 = 6;
                                                            } else if (*cpi)
                                                                .sf
                                                                .inter_sf
                                                                .model_based_post_interp_filter_breakout != 0
                                                                && ref_best_rd != i64::MAX as i64
                                                                && (rd >> 3) * 3 as i64
                                                                    > ref_best_rd
                                                            {
                                                                restore_dst_buf(xd, orig_dst, num_planes);
                                                                current_block_70 = 6;
                                                            } else if !((*args).modelled_rd).is_null() {
                                                                if is_comp_pred != 0 {
                                                                    let mode0: i32 = compound_ref0_mode(this_mode)
                                                                        as i32;
                                                                    let mode1: i32 = compound_ref1_mode(this_mode)
                                                                        as i32;
                                                                    let mrd: i64 = if (*((*args).modelled_rd)
                                                                        .offset(
                                                                            mode0 as isize,
                                                                        ))[ref_mv_idx
                                                                        as usize][refs[0] as usize]
                                                                        < (*((*args).modelled_rd)
                                                                            .offset(
                                                                                mode1 as isize,
                                                                            ))[ref_mv_idx
                                                                            as usize][refs[1] as usize]
                                                                    {
                                                                        (*((*args).modelled_rd)
                                                                            .offset(
                                                                                mode0 as isize,
                                                                            ))[ref_mv_idx
                                                                            as usize][refs[0] as usize]
                                                                    } else {
                                                                        (*((*args).modelled_rd)
                                                                            .offset(
                                                                                mode1 as isize,
                                                                            ))[ref_mv_idx
                                                                            as usize][refs[1] as usize]
                                                                    };
                                                                    if (rd >> 3) * 6 as i64 > mrd
                                                                        && ref_best_rd < i64::MAX as i64
                                                                    {
                                                                        restore_dst_buf(xd, orig_dst, num_planes);
                                                                        current_block_70 = 6;
                                                                    } else {
                                                                        current_block_70 = 12;
                                                                    }
                                                                } else {
                                                                    current_block_70 = 12;
                                                                }
                                                            } else {
                                                                current_block_70 = 12;
                                                            }
                                                        } else {
                                                            current_block_70 = 12;
                                                        }
                                                        match current_block_70 {
                                                            6 => {}
                                                            _ => {
                                                                (*rd_stats).rate +=
                                                                    compmode_interinter_cost;
                                                                if skip_build_pred
                                                                    != INTERP_SKIP_LUMA_SKIP_CHROMA
                                                                        as i32
                                                                {
                                                                    let skip_luma_plane: i32 = (skip_build_pred
                                                                        == INTERP_SKIP_LUMA_EVAL_CHROMA as i32
                                                                        && (*mbmi).interinter_comp.type_0 as i32
                                                                            != COMPOUND_DIFFWTD as i32)
                                                                        as i32;
                                                                    let start_plane: i32 =
                                                                        if skip_luma_plane != 0 {
                                                                            AOM_PLANE_U
                                                                        } else {
                                                                            AOM_PLANE_Y
                                                                        };
                                                                    av1_enc_build_inter_predictor(
                                                                        cm,
                                                                        xd,
                                                                        mi_row,
                                                                        mi_col,
                                                                        &orig_dst,
                                                                        bsize,
                                                                        start_plane,
                                                                        num_planes - 1,
                                                                    );
                                                                }
                                                                let rate2_nocoeff: i32 =
                                                                    (*rd_stats).rate;
                                                                let mut this_yrd: i64 = 0;
                                                                ret_val = motion_mode_rd(
                                                                    cpi,
                                                                    tile_data,
                                                                    x,
                                                                    bsize,
                                                                    rd_stats,
                                                                    rd_stats_y,
                                                                    rd_stats_uv,
                                                                    args,
                                                                    ref_best_rd,
                                                                    skip_rd,
                                                                    &raw mut rate_mv,
                                                                    &orig_dst,
                                                                    best_est_rd,
                                                                    do_tx_search,
                                                                    inter_modes_info,
                                                                    0,
                                                                    &raw mut this_yrd,
                                                                );
                                                                if cfg!(debug_assertions) as i32 != 0
                                                                    && !(av1_check_newmv_joint_nonzero(cm, x) != 0
                                                                        || ret_val == 9223372036854775807 as i64)
                                                                {
                                                                    crate::platform::ferrisma_assert_fail(
                                                                        b"IMPLIES(!av1_check_newmv_joint_nonzero(cm, x), ret_val == INT64_MAX)\0"
                                                                            as *const u8 as *const core::ffi::c_char,
                                                                        b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                                                                            as *const core::ffi::c_char,
                                                                        3245 as u32,
                                                                        (::core::mem::transmute::<
                                                                            [u8; 18],
                                                                            [core::ffi::c_char; 18],
                                                                        >(*b"handle_inter_mode\0"))
                                                                            .as_ptr(),
                                                                    );
                                                                } else {};
                                                                if ret_val != i64::MAX as i64 {
                                                                    let tmp_rd: i64 =
                                                                        ((*rd_stats).rate as i64
                                                                            * (*x).rdmult as i64
                                                                            + (1 << 9 >> 1) as i64
                                                                            >> 9)
                                                                            + (*rd_stats).dist
                                                                                * (1 << RDDIV_BITS)
                                                                                    as i64;
                                                                    let mode_enum: THR_MODES =
                                                                        get_prediction_mode_idx(
                                                                            (*mbmi).mode,
                                                                            (*mbmi).ref_frame[0],
                                                                            (*mbmi).ref_frame[1],
                                                                        )
                                                                            as THR_MODES;
                                                                    store_winner_mode_stats(
                                                                        cpi,
                                                                        x,
                                                                        mbmi,
                                                                        rd_stats,
                                                                        rd_stats_y,
                                                                        rd_stats_uv,
                                                                        mode_enum,
                                                                        0 as *mut u8,
                                                                        bsize,
                                                                        tmp_rd,
                                                                        (*cpi)
                                                                            .sf
                                                                            .winner_mode_sf
                                                                            .multi_winner_mode_type
                                                                            as i32,
                                                                        do_tx_search,
                                                                    );
                                                                    if tmp_rd < best_rd {
                                                                        best_yrd = this_yrd;
                                                                        best_rd_stats = *rd_stats;
                                                                        best_rd_stats_y =
                                                                            *rd_stats_y;
                                                                        best_rd_stats_uv =
                                                                            *rd_stats_uv;
                                                                        best_rd = tmp_rd;
                                                                        best_mbmi = *mbmi;
                                                                        best_xskip_txfm =
                                                                            (*txfm_info).skip_txfm
                                                                                as i32;
                                                                        memcpy(
                                                                            best_tx_type_map.as_mut_ptr() as *mut core::ffi::c_void,
                                                                            (*xd).tx_type_map as *const core::ffi::c_void,
                                                                            (((*xd).height as i32
                                                                                * (*xd).width as i32) as usize)
                                                                                .wrapping_mul(::core::mem::size_of::<u8>() as usize),
                                                                        );
                                                                        (*motion_mode_cand)
                                                                            .rate_mv = rate_mv;
                                                                        (*motion_mode_cand)
                                                                            .rate2_nocoeff =
                                                                            rate2_nocoeff;
                                                                    }
                                                                    if tmp_rd < ref_best_rd {
                                                                        ref_best_rd = tmp_rd;
                                                                        best_ref_mv_idx =
                                                                            ref_mv_idx;
                                                                    }
                                                                }
                                                                restore_dst_buf(
                                                                    xd, orig_dst, num_planes,
                                                                );
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        ref_mv_idx += 1;
    }
    if best_rd == i64::MAX as i64 {
        return i64::MAX as i64;
    }
    *rd_stats = best_rd_stats;
    *rd_stats_y = best_rd_stats_y;
    *rd_stats_uv = best_rd_stats_uv;
    *yrd = best_yrd;
    *mbmi = best_mbmi;
    (*txfm_info).skip_txfm = best_xskip_txfm as u8;
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*mbmi).comp_group_idx() as i32 == 1)
            || (*mbmi).interinter_comp.type_0 as i32 != COMPOUND_AVERAGE as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(mbmi->comp_group_idx == 1, mbmi->interinter_comp.type != COMPOUND_AVERAGE)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            3289 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"handle_inter_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    memcpy(
        (*xd).tx_type_map as *mut core::ffi::c_void,
        best_tx_type_map.as_mut_ptr() as *const core::ffi::c_void,
        (((*xd).height as i32 * (*xd).width as i32) as usize)
            .wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
    (*rd_stats).rdcost = ((*rd_stats).rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + (*rd_stats).dist * (1 << RDDIV_BITS) as i64;
    return (*rd_stats).rdcost;
}
unsafe extern "C-unwind" fn rd_pick_intrabc_mode_sb(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    ctx: *mut PICK_MODE_CONTEXT,
    rd_stats: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    mut best_rd: i64,
) -> i64 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    if av1_allow_intrabc(cm) == 0
        || !(*cpi).oxcf.kf_cfg.enable_intrabc
        || (*cpi).sf.mv_sf.use_intrabc == 0
        || (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0 && (*cpi).sf.rt_sf.rt_use_intrabc == 0
    {
        return i64::MAX as i64;
    }
    if (*cpi).sf.mv_sf.intrabc_search_level >= 1
        && bsize as i32 != BLOCK_4X4 as i32
        && bsize as i32 != BLOCK_8X8 as i32
        && bsize as i32 != BLOCK_16X16 as i32
    {
        return i64::MAX as i64;
    }
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let tile: *const TileInfo = &raw mut (*xd).tile;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let w: i32 = block_size_wide[bsize as usize] as i32;
    let h: i32 = block_size_high[bsize as usize] as i32;
    let sb_row: i32 = mi_row >> (*(*cm).seq_params).mib_size_log2;
    let sb_col: i32 = mi_col >> (*(*cm).seq_params).mib_size_log2;
    let mbmi_ext: *mut MB_MODE_INFO_EXT = &raw mut (*x).mbmi_ext;
    let ref_frame: MV_REFERENCE_FRAME = INTRA_FRAME as i32 as MV_REFERENCE_FRAME;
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
        av1_find_ref_dv(&raw mut dv_ref, tile, (*(*cm).seq_params).mib_size, mi_row);
    }
    if cfg!(debug_assertions) as i32 != 0 && !(dv_ref.as_mv.col as i32 & 7 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"(dv_ref.as_mv.col & 7) == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            3356 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"rd_pick_intrabc_mode_sb\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(dv_ref.as_mv.row as i32 & 7 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"(dv_ref.as_mv.row & 7) == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            3357 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"rd_pick_intrabc_mode_sb\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*mbmi_ext).ref_mv_stack[INTRA_FRAME as i32 as usize][0].this_mv = dv_ref;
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
    let mut i: i32 = 0;
    while i < num_planes {
        (*xd).plane[i as usize].pre[0] = yv12_mb[i as usize];
        i += 1;
    }
    let mut best_mbmi: MB_MODE_INFO = *mbmi;
    let mut best_rdstats: RD_STATS = *rd_stats;
    let mut best_tx_type_map: [u8; 1024] = [0; 1024];
    memcpy(
        best_tx_type_map.as_mut_ptr() as *mut core::ffi::c_void,
        (*xd).tx_type_map as *const core::ffi::c_void,
        ((*ctx).num_4x4_blk as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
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
        av1_get_default_mv_search_method(x, &(*cpi).sf.mv_sf, bsize) as SEARCH_METHODS;
    let src_search_sites: *const search_site_config =
        av1_get_search_site_config(cpi, x, search_method);
    let start_mv: FULLPEL_MV = get_fullmv_from_mv(&raw mut dv_ref.as_mv) as FULLPEL_MV;
    av1_make_default_fullpel_ms_params(
        &raw mut fullms_params,
        cpi as *const AV1_COMP,
        x,
        bsize,
        &raw mut dv_ref.as_mv,
        start_mv,
        src_search_sites as *const search_site_config,
        search_method,
        0,
    );
    let dv_costs: *const IntraBCMVCosts = (*x).dv_costs;
    av1_set_ms_to_intra_mode(&raw mut fullms_params, dv_costs);
    let max_dir: IntrabcMotionDirection = (if (*cpi).sf.mv_sf.intrabc_search_level != 0 {
        IBC_MOTION_LEFT as i32
    } else {
        IBC_MOTION_DIRECTIONS as i32
    }) as IntrabcMotionDirection;
    let mut dir: IntrabcMotionDirection = IBC_MOTION_ABOVE;
    while (dir as u32) < max_dir as u32 {
        let mut bottom_coded_mi_edge: i32 = 0;
        match dir as u32 {
            0 => {
                fullms_params.mv_limits.col_min = ((*tile).mi_col_start - mi_col) * MI_SIZE;
                fullms_params.mv_limits.col_max = ((*tile).mi_col_end - mi_col) * MI_SIZE - w;
                fullms_params.mv_limits.row_min = ((*tile).mi_row_start - mi_row) * MI_SIZE;
                fullms_params.mv_limits.row_max =
                    (sb_row * (*(*cm).seq_params).mib_size - mi_row) * MI_SIZE - h;
            }
            1 => {
                fullms_params.mv_limits.col_min = ((*tile).mi_col_start - mi_col) * MI_SIZE;
                fullms_params.mv_limits.col_max =
                    (sb_col * (*(*cm).seq_params).mib_size - mi_col) * MI_SIZE - w;
                fullms_params.mv_limits.row_min = ((*tile).mi_row_start - mi_row) * MI_SIZE;
                bottom_coded_mi_edge =
                    if (sb_row + 1) * (*(*cm).seq_params).mib_size < (*tile).mi_row_end {
                        (sb_row + 1) * (*(*cm).seq_params).mib_size
                    } else {
                        (*tile).mi_row_end
                    };
                fullms_params.mv_limits.row_max = (bottom_coded_mi_edge - mi_row) * MI_SIZE - h;
            }
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                            as *const core::ffi::c_char,
                        3421 as u32,
                        (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                            *b"rd_pick_intrabc_mode_sb\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
            }
        }
        if cfg!(debug_assertions) as i32 != 0
            && !(fullms_params.mv_limits.col_min >= fullms_params.mv_limits.col_min)
        {
            crate::platform::ferrisma_assert_fail(
                b"fullms_params.mv_limits.col_min >= fullms_params.mv_limits.col_min\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                3423 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"rd_pick_intrabc_mode_sb\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !(fullms_params.mv_limits.col_max <= fullms_params.mv_limits.col_max)
        {
            crate::platform::ferrisma_assert_fail(
                b"fullms_params.mv_limits.col_max <= fullms_params.mv_limits.col_max\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                3424 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"rd_pick_intrabc_mode_sb\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !(fullms_params.mv_limits.row_min >= fullms_params.mv_limits.row_min)
        {
            crate::platform::ferrisma_assert_fail(
                b"fullms_params.mv_limits.row_min >= fullms_params.mv_limits.row_min\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                3425 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"rd_pick_intrabc_mode_sb\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !(fullms_params.mv_limits.row_max <= fullms_params.mv_limits.row_max)
        {
            crate::platform::ferrisma_assert_fail(
                b"fullms_params.mv_limits.row_max <= fullms_params.mv_limits.row_max\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                3426 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"rd_pick_intrabc_mode_sb\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        av1_set_mv_search_range(&raw mut fullms_params.mv_limits, &raw mut dv_ref.as_mv);
        if !(fullms_params.mv_limits.col_max < fullms_params.mv_limits.col_min
            || fullms_params.mv_limits.row_max < fullms_params.mv_limits.row_min)
        {
            let step_param: i32 = (*cpi).mv_search_params.mv_step_param;
            let intrabc_hash_info: *mut IntraBCHashInfo = &raw mut (*x).intrabc_hash_info;
            let mut best_mv: int_mv = int_mv { as_int: 0 };
            let mut best_mv_stats: FULLPEL_MV_STATS = FULLPEL_MV_STATS {
                err_cost: 0,
                distortion: 0,
                sse: 0,
            };
            let mut bestsme: i32 = i32::MAX;
            if (*cpi).sf.mv_sf.hash_max_8x8_intrabc_blocks == 0 || bsize as i32 <= BLOCK_8X8 as i32
            {
                bestsme = av1_intrabc_hash_search(
                    cpi as *const AV1_COMP,
                    xd,
                    &raw mut fullms_params,
                    intrabc_hash_info,
                    &raw mut best_mv.as_fullmv,
                );
            }
            if bestsme == i32::MAX || (*cpi).sf.mv_sf.intrabc_search_level == 0 {
                let mut best_pixel_mv: int_mv = int_mv { as_int: 0 };
                let pixelsme: i32 = av1_full_pixel_search(
                    start_mv,
                    &raw mut fullms_params,
                    step_param,
                    0 as *mut i32,
                    &raw mut best_pixel_mv.as_fullmv,
                    &raw mut best_mv_stats,
                    0 as *mut FULLPEL_MV,
                ) as i32;
                if pixelsme < bestsme {
                    bestsme = pixelsme;
                    best_mv = best_pixel_mv;
                }
            }
            if !(bestsme == i32::MAX) {
                let dv: MV = get_mv_from_fullmv(&raw mut best_mv.as_fullmv) as MV;
                if !(av1_is_fullmv_in_range(
                    &raw mut fullms_params.mv_limits,
                    get_fullmv_from_mv(&dv),
                ) == 0)
                {
                    if !(av1_is_dv_valid(
                        dv,
                        cm,
                        xd,
                        mi_row,
                        mi_col,
                        bsize,
                        (*(*cm).seq_params).mib_size_log2,
                    ) == 0)
                    {
                        if cfg!(debug_assertions) as i32 != 0 && !(dv.col as i32 & 7 == 0) {
                            crate::platform::ferrisma_assert_fail(
                                b"(dv.col & 7) == 0\0" as *const u8 as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                3470 as u32,
                                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                                    *b"rd_pick_intrabc_mode_sb\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        if cfg!(debug_assertions) as i32 != 0 && !(dv.row as i32 & 7 == 0) {
                            crate::platform::ferrisma_assert_fail(
                                b"(dv.row & 7) == 0\0" as *const u8 as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                3471 as u32,
                                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                                    *b"rd_pick_intrabc_mode_sb\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        memset(
                            &raw mut (*mbmi).palette_mode_info as *mut PALETTE_MODE_INFO
                                as *mut core::ffi::c_void,
                            0,
                            ::core::mem::size_of::<PALETTE_MODE_INFO>() as usize,
                        );
                        (*mbmi).filter_intra_mode_info.use_filter_intra = 0 as u8;
                        (*mbmi).set_use_intrabc(1 as u8 as u8);
                        (*mbmi).mode = DC_PRED as i32 as PREDICTION_MODE;
                        (*mbmi).uv_mode = UV_DC_PRED as i32 as UV_PREDICTION_MODE;
                        (*mbmi).motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
                        (*mbmi).mv[0].as_mv = dv;
                        (*mbmi).interp_filters = av1_broadcast_interp_filter(BILINEAR);
                        (*mbmi).skip_txfm = 0 as u8;
                        av1_enc_build_inter_predictor(
                            cm,
                            xd,
                            mi_row,
                            mi_col,
                            0 as *const BUFFER_SET,
                            bsize,
                            0,
                            av1_num_planes(cm) - 1,
                        );
                        let rate_mv: i32 = av1_mv_bit_cost(
                            &dv,
                            &raw mut dv_ref.as_mv,
                            ((*dv_costs).joint_mv).as_ptr(),
                            ((*dv_costs).dv_costs).as_ptr(),
                            MV_COST_WEIGHT_SUB,
                        ) as i32;
                        let rate_mode: i32 = (*x).mode_costs.intrabc_cost[1];
                        let mut rd_stats_yuv: RD_STATS = RD_STATS {
                            rate: 0,
                            zero_rate: 0,
                            dist: 0,
                            rdcost: 0,
                            sse: 0,
                            skip_txfm: 0,
                        };
                        let mut rd_stats_y: RD_STATS = RD_STATS {
                            rate: 0,
                            zero_rate: 0,
                            dist: 0,
                            rdcost: 0,
                            sse: 0,
                            skip_txfm: 0,
                        };
                        let mut rd_stats_uv: RD_STATS = RD_STATS {
                            rate: 0,
                            zero_rate: 0,
                            dist: 0,
                            rdcost: 0,
                            sse: 0,
                            skip_txfm: 0,
                        };
                        if !(av1_txfm_search(
                            cpi,
                            x,
                            bsize,
                            &raw mut rd_stats_yuv,
                            &raw mut rd_stats_y,
                            &raw mut rd_stats_uv,
                            rate_mode + rate_mv,
                            i64::MAX as i64,
                        ) == 0)
                        {
                            rd_stats_yuv.rdcost = (rd_stats_yuv.rate as i64 * (*x).rdmult as i64
                                + (1 << 9 >> 1) as i64
                                >> 9)
                                + rd_stats_yuv.dist * (1 << RDDIV_BITS) as i64;
                            if rd_stats_yuv.rdcost < best_rd {
                                best_rd = rd_stats_yuv.rdcost;
                                best_mbmi = *mbmi;
                                best_rdstats = rd_stats_yuv;
                                memcpy(
                                    best_tx_type_map.as_mut_ptr() as *mut core::ffi::c_void,
                                    (*xd).tx_type_map as *const core::ffi::c_void,
                                    (((*xd).height as i32 * (*xd).width as i32) as usize)
                                        .wrapping_mul(::core::mem::size_of::<u8>() as usize),
                                );
                            }
                        }
                    }
                }
            }
        }
        dir += 1;
    }
    *mbmi = best_mbmi;
    *rd_stats = best_rdstats;
    memcpy(
        (*xd).tx_type_map as *mut core::ffi::c_void,
        best_tx_type_map.as_mut_ptr() as *const core::ffi::c_void,
        ((*ctx).num_4x4_blk as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
    return best_rd;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_rd_pick_intra_mode_sb"
)]
pub unsafe extern "C-unwind" fn av1_rd_pick_intra_mode_sb(
    cpi: *const AV1_COMP,
    x: *mut macroblock,
    rd_cost: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
    mut best_rd: i64,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut rate_y: i32 = 0;
    let mut rate_uv: i32 = 0;
    let mut rate_y_tokenonly: i32 = 0;
    let mut rate_uv_tokenonly: i32 = 0;
    let mut y_skip_txfm: u8 = 0 as u8;
    let mut uv_skip_txfm: u8 = 0 as u8;
    let mut dist_y: i64 = 0 as i64;
    let mut dist_uv: i64 = 0 as i64;
    (*ctx).rd_stats.skip_txfm = 0 as u8;
    (*mbmi).ref_frame[0] = INTRA_FRAME as i32 as MV_REFERENCE_FRAME;
    (*mbmi).ref_frame[1] = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
    (*mbmi).set_use_intrabc(0 as u8 as u8);
    (*mbmi).mv[0].as_int = 0 as u32;
    (*mbmi).set_skip_mode(0 as u8 as u8);
    let intra_yrd: i64 = av1_rd_pick_intra_sby_mode(
        cpi as *const AV1_COMP,
        x as *mut MACROBLOCK,
        &raw mut rate_y,
        &raw mut rate_y_tokenonly,
        &raw mut dist_y,
        &raw mut y_skip_txfm,
        bsize,
        best_rd,
        ctx,
    ) as i64;
    set_mode_eval_params(
        cpi,
        x as *mut MACROBLOCK,
        DEFAULT_EVAL as i32 as MODE_EVAL_TYPE,
    );
    if intra_yrd < best_rd {
        if num_planes > 1 {
            if (*xd).is_chroma_ref as i32 != 0 && store_cfl_required_rdo(cm, x) as i32 != 0 {
                memcpy(
                    (*xd).tx_type_map as *mut core::ffi::c_void,
                    (*ctx).tx_type_map as *const core::ffi::c_void,
                    ((*ctx).num_4x4_blk as usize)
                        .wrapping_mul(::core::mem::size_of::<u8>() as usize),
                );
            }
            let max_uv_tx_size: TX_SIZE = av1_get_tx_size(AOM_PLANE_U, xd) as TX_SIZE;
            av1_rd_pick_intra_sbuv_mode(
                cpi as *const AV1_COMP,
                x as *mut MACROBLOCK,
                &raw mut rate_uv,
                &raw mut rate_uv_tokenonly,
                &raw mut dist_uv,
                &raw mut uv_skip_txfm,
                bsize,
                max_uv_tx_size,
            );
        }
        (*rd_cost).rate = rate_y
            + rate_uv
            + (*x).mode_costs.skip_txfm_cost[av1_get_skip_txfm_context(xd) as usize][0];
        (*rd_cost).dist = dist_y + dist_uv;
        (*rd_cost).rdcost = ((*rd_cost).rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
            >> 9)
            + (*rd_cost).dist * (1 << RDDIV_BITS) as i64;
        (*rd_cost).skip_txfm = 0 as u8;
    } else {
        (*rd_cost).rate = i32::MAX;
    }
    if (*rd_cost).rate != i32::MAX && (*rd_cost).rdcost < best_rd {
        best_rd = (*rd_cost).rdcost;
    }
    if rd_pick_intrabc_mode_sb(
        cpi as *const AV1_COMP,
        x as *mut MACROBLOCK,
        ctx,
        rd_cost as *mut RD_STATS,
        bsize,
        best_rd,
    ) < best_rd
    {
        (*ctx).rd_stats.skip_txfm = (*mbmi).skip_txfm;
        if cfg!(debug_assertions) as i32 != 0 && !((*rd_cost).rate != 2147483647) {
            crate::platform::ferrisma_assert_fail(
                b"rd_cost->rate != INT_MAX\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                3570 as u32,
                (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                    *b"av1_rd_pick_intra_mode_sb\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if (*rd_cost).rate == i32::MAX {
        return;
    }
    (*ctx).mic = *mbmi;
    av1_copy_mbmi_ext_to_mbmi_ext_frame(
        &raw mut (*ctx).mbmi_ext_best,
        &raw mut (*x).mbmi_ext,
        av1_ref_frame_type(((**((*xd).mi).offset(0)).ref_frame).as_mut_ptr()) as u8,
    );
    memcpy(
        (*ctx).tx_type_map as *mut core::ffi::c_void,
        (*xd).tx_type_map as *const core::ffi::c_void,
        ((*ctx).num_4x4_blk as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
}
#[inline]
unsafe extern "C-unwind" fn rd_pick_skip_mode(
    rd_cost: *mut RD_STATS,
    search_state: *mut InterModeSearchState,
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    yv12_mb: *mut [buf_2d; 3],
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let skip_mode_info: *const SkipModeInfo = &(*cm).current_frame.skip_mode_info;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    (*x).compound_idx = 1 as u8;
    let mut skip_mode_rd_stats: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_invalid_rd_stats(&raw mut skip_mode_rd_stats);
    if (*skip_mode_info).ref_frame_idx_0 == INVALID_IDX
        || (*skip_mode_info).ref_frame_idx_1 == INVALID_IDX
    {
        return;
    }
    let ref_frame: MV_REFERENCE_FRAME =
        (LAST_FRAME as i32 + (*skip_mode_info).ref_frame_idx_0) as MV_REFERENCE_FRAME;
    let second_ref_frame: MV_REFERENCE_FRAME =
        (LAST_FRAME as i32 + (*skip_mode_info).ref_frame_idx_1) as MV_REFERENCE_FRAME;
    let this_mode: PREDICTION_MODE = NEAREST_NEARESTMV as i32 as PREDICTION_MODE;
    let mode_index: THR_MODES =
        get_prediction_mode_idx(this_mode, ref_frame, second_ref_frame) as THR_MODES;
    if mode_index as i32 == THR_INVALID as i32 {
        return;
    }
    if (!(*cpi).oxcf.ref_frm_cfg.enable_onesided_comp
        || (*cpi).sf.inter_sf.disable_onesided_comp != 0)
        && (*cpi).all_one_sided_refs != 0
    {
        return;
    }
    (*mbmi).mode = this_mode;
    (*mbmi).uv_mode = UV_DC_PRED as i32 as UV_PREDICTION_MODE;
    (*mbmi).ref_frame[0] = ref_frame;
    (*mbmi).ref_frame[1] = second_ref_frame;
    let ref_frame_type: u8 = av1_ref_frame_type(((*mbmi).ref_frame).as_mut_ptr()) as u8;
    if (*x).mbmi_ext.ref_mv_count[ref_frame_type as usize] as i32 == (u8::MAX as i32) {
        let mbmi_ext: *mut MB_MODE_INFO_EXT = &raw mut (*x).mbmi_ext;
        if (*mbmi_ext).ref_mv_count[ref_frame as usize] as i32 == (u8::MAX as i32)
            || (*mbmi_ext).ref_mv_count[second_ref_frame as usize] as i32 == (u8::MAX as i32)
        {
            return;
        }
        av1_find_mv_refs(
            cm,
            xd,
            mbmi,
            ref_frame_type as MV_REFERENCE_FRAME,
            ((*mbmi_ext).ref_mv_count).as_mut_ptr(),
            ((*xd).ref_mv_stack).as_mut_ptr(),
            ((*xd).weight).as_mut_ptr(),
            0 as *mut [int_mv; 2],
            ((*mbmi_ext).global_mvs).as_mut_ptr(),
            ((*mbmi_ext).mode_context).as_mut_ptr(),
        );
        av1_copy_usable_ref_mv_stack_and_weight(xd, mbmi_ext, ref_frame_type as MV_REFERENCE_FRAME);
    }
    if cfg!(debug_assertions) as i32 != 0 && !(this_mode as i32 == NEAREST_NEARESTMV as i32) {
        crate::platform::ferrisma_assert_fail(
            b"this_mode == NEAREST_NEARESTMV\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            3641 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"rd_pick_skip_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    if build_cur_mv(((*mbmi).mv).as_mut_ptr(), this_mode, cm, x, 0) == 0 {
        return;
    }
    (*mbmi).filter_intra_mode_info.use_filter_intra = 0 as u8;
    (*mbmi).interintra_mode = (II_DC_PRED as i32 - 1) as INTERINTRA_MODE;
    (*mbmi).set_comp_group_idx(0 as u8 as u8);
    (*mbmi).set_compound_idx((*x).compound_idx as u8);
    (*mbmi).interinter_comp.type_0 = COMPOUND_AVERAGE as i32 as COMPOUND_TYPE;
    (*mbmi).motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    (*mbmi).set_ref_mv_idx(0 as u8 as u8);
    let rhs = {
        (*mbmi).skip_txfm = 1 as u8;
        (*mbmi).skip_txfm
    } as u8;
    (*mbmi).set_skip_mode(rhs);
    (*mbmi).palette_mode_info.palette_size[0] = 0 as u8;
    (*mbmi).palette_mode_info.palette_size[1] = 0 as u8;
    set_default_interp_filters(mbmi, (*cm).features.interp_filter);
    set_ref_ptrs(cm, xd, (*mbmi).ref_frame[0], (*mbmi).ref_frame[1]);
    let mut i: i32 = 0;
    while i < num_planes {
        (*xd).plane[i as usize].pre[0] =
            (*yv12_mb.offset((*mbmi).ref_frame[0] as isize))[i as usize];
        (*xd).plane[i as usize].pre[1] =
            (*yv12_mb.offset((*mbmi).ref_frame[1] as isize))[i as usize];
        i += 1;
    }
    let mut orig_dst: BUFFER_SET = BUFFER_SET {
        plane: [0 as *mut u8; 3],
        stride: [0; 3],
    };
    let mut i_0: i32 = 0;
    while i_0 < num_planes {
        orig_dst.plane[i_0 as usize] = (*xd).plane[i_0 as usize].dst.buf;
        orig_dst.stride[i_0 as usize] = (*xd).plane[i_0 as usize].dst.stride;
        i_0 += 1;
    }
    let skip_mode_ctx: i32 = av1_get_skip_mode_context(xd) as i32;
    let mut best_intra_inter_mode_cost: i64 = i64::MAX as i64;
    if (*rd_cost).dist < i64::MAX as i64 && (*rd_cost).rate < i32::MAX {
        let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
        best_intra_inter_mode_cost =
            (((*rd_cost).rate + (*mode_costs).skip_mode_cost[skip_mode_ctx as usize][0]) as i64
                * (*x).rdmult as i64
                + (1 << 9 >> 1) as i64
                >> 9)
                + (*rd_cost).dist * (1 << RDDIV_BITS) as i64;
        (*rd_cost).rate += (*mode_costs).skip_mode_cost[skip_mode_ctx as usize][0];
        av1_rd_cost_update((*x).rdmult, rd_cost);
    }
    skip_mode_rd(
        &raw mut skip_mode_rd_stats,
        cpi,
        x,
        bsize,
        &raw mut orig_dst,
        best_intra_inter_mode_cost,
    );
    if skip_mode_rd_stats.rdcost <= best_intra_inter_mode_cost
        && ((*xd).lossless[(*mbmi).segment_id() as usize] == 0
            || skip_mode_rd_stats.dist == 0 as i64)
    {
        if cfg!(debug_assertions) as i32 != 0 && !(mode_index as i32 != THR_INVALID as i32) {
            crate::platform::ferrisma_assert_fail(
                b"mode_index != THR_INVALID\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                3690 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"rd_pick_skip_mode\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        ((*search_state).best_mbmode).set_skip_mode(1 as u8 as u8);
        (*search_state).best_mbmode = *mbmi;
        memset(
            ((*search_state).best_mbmode.inter_tx_size).as_mut_ptr() as *mut core::ffi::c_void,
            (*search_state).best_mbmode.tx_size as i32,
            ::core::mem::size_of::<[TX_SIZE; 16]>() as usize,
        );
        set_txfm_ctxs(
            (*search_state).best_mbmode.tx_size,
            (*xd).width as i32,
            (*xd).height as i32,
            ((*search_state).best_mbmode.skip_txfm as i32 != 0 && is_inter_block(mbmi) != 0) as i32,
            xd,
        );
        (*search_state).best_mode_index = mode_index;
        (*rd_cost).rate = skip_mode_rd_stats.rate;
        (*rd_cost).sse = skip_mode_rd_stats.dist;
        (*rd_cost).dist = (*rd_cost).sse;
        (*rd_cost).rdcost = skip_mode_rd_stats.rdcost;
        (*search_state).best_rd = (*rd_cost).rdcost;
        (*search_state).best_skip2 = 1;
        (*search_state).best_mode_skippable = 1;
        (*x).txfm_search_info.skip_txfm = 1 as u8;
    }
}
#[inline]
unsafe extern "C-unwind" fn get_winner_mode_stats(
    x: *mut MACROBLOCK,
    best_mbmode: *mut MB_MODE_INFO,
    best_rd_cost: *mut RD_STATS,
    best_rate_y: i32,
    best_rate_uv: i32,
    best_mode_index: *mut THR_MODES,
    winner_rd_cost: *mut *mut RD_STATS,
    winner_rate_y: *mut i32,
    winner_rate_uv: *mut i32,
    winner_mode_index: *mut THR_MODES,
    multi_winner_mode_type: MULTI_WINNER_MODE_TYPE,
    mode_idx: i32,
) -> *mut MB_MODE_INFO {
    let mut winner_mbmi: *mut MB_MODE_INFO = 0 as *mut MB_MODE_INFO;
    if multi_winner_mode_type != 0 {
        if cfg!(debug_assertions) as i32 != 0
            && !(mode_idx >= 0 && mode_idx < (*x).winner_mode_count)
        {
            crate::platform::ferrisma_assert_fail(
                b"mode_idx >= 0 && mode_idx < x->winner_mode_count\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                3723 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"get_winner_mode_stats\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let winner_mode_stat: *mut WinnerModeStats =
            &raw mut *((*x).winner_mode_stats).offset(mode_idx as isize) as *mut WinnerModeStats;
        winner_mbmi = &raw mut (*winner_mode_stat).mbmi;
        *winner_rd_cost = &raw mut (*winner_mode_stat).rd_cost;
        *winner_rate_y = (*winner_mode_stat).rate_y;
        *winner_rate_uv = (*winner_mode_stat).rate_uv;
        *winner_mode_index = (*winner_mode_stat).mode_index;
    } else {
        winner_mbmi = best_mbmode;
        *winner_rd_cost = best_rd_cost;
        *winner_rate_y = best_rate_y;
        *winner_rate_uv = best_rate_uv;
        *winner_mode_index = *best_mode_index;
    }
    return winner_mbmi;
}
#[inline]
unsafe extern "C-unwind" fn refine_winner_mode_tx(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rd_cost: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
    best_mode_index: *mut THR_MODES,
    best_mbmode: *mut MB_MODE_INFO,
    yv12_mb: *mut [buf_2d; 3],
    best_rate_y: i32,
    best_rate_uv: i32,
    best_skip2: *mut i32,
    winner_mode_count: i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let txfm_params: *mut TxfmSearchParams = &raw mut (*x).txfm_search_params;
    let mut best_rd: i64 = 0;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    if is_winner_mode_processing_enabled(
        cpi as *const AV1_COMP,
        x,
        best_mbmode,
        (*rd_cost).skip_txfm as i32,
    ) == 0
    {
        return;
    }
    set_mode_eval_params(
        cpi as *const AV1_COMP,
        x,
        WINNER_MODE_EVAL as i32 as MODE_EVAL_TYPE,
    );
    if *best_mode_index as i32 == THR_INVALID as i32 {
        return;
    }
    best_rd = ((*rd_cost).rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + (*rd_cost).dist * (1 << RDDIV_BITS) as i64;
    let mut mode_idx: i32 = 0;
    while mode_idx < winner_mode_count {
        let mut winner_rd_stats: *mut RD_STATS = 0 as *mut RD_STATS;
        let mut winner_rate_y: i32 = 0;
        let mut winner_rate_uv: i32 = 0;
        let mut winner_mode_index: THR_MODES = 0 as THR_MODES;
        let winner_mbmi: *mut MB_MODE_INFO = get_winner_mode_stats(
            x,
            best_mbmode,
            rd_cost,
            best_rate_y,
            best_rate_uv,
            best_mode_index,
            &raw mut winner_rd_stats,
            &raw mut winner_rate_y,
            &raw mut winner_rate_uv,
            &raw mut winner_mode_index,
            (*cpi).sf.winner_mode_sf.multi_winner_mode_type,
            mode_idx,
        );
        if (*xd).lossless[(*winner_mbmi).segment_id() as usize] == 0
            && winner_mode_index as i32 != THR_INVALID as i32
            && is_winner_mode_processing_enabled(
                cpi as *const AV1_COMP,
                x,
                winner_mbmi,
                (*rd_cost).skip_txfm as i32,
            ) != 0
        {
            let mut rd_stats: RD_STATS = *winner_rd_stats;
            let mut skip_blk: i32 = 0;
            let mut rd_stats_y: RD_STATS = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            let mut rd_stats_uv: RD_STATS = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            let skip_ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
            *mbmi = *winner_mbmi;
            set_ref_ptrs(cm, xd, (*mbmi).ref_frame[0], (*mbmi).ref_frame[1]);
            let mut i: i32 = 0;
            while i < num_planes {
                (*xd).plane[i as usize].pre[0] =
                    (*yv12_mb.offset((*mbmi).ref_frame[0] as isize))[i as usize];
                if has_second_ref(mbmi) != 0 {
                    (*xd).plane[i as usize].pre[1] =
                        (*yv12_mb.offset((*mbmi).ref_frame[1] as isize))[i as usize];
                }
                i += 1;
            }
            if is_inter_mode((*mbmi).mode) != 0 {
                let mi_row: i32 = (*xd).mi_row;
                let mi_col: i32 = (*xd).mi_col;
                let mut is_predictor_built: bool = 0 != 0;
                let prediction_mode: PREDICTION_MODE = (*mbmi).mode;
                if (*cpi).sf.winner_mode_sf.winner_mode_ifs != 0
                    && (*cpi).oxcf.mode as i32 == REALTIME as i32
                    && (*cm).current_frame.reference_mode as i32 == SINGLE_REFERENCE as i32
                    && is_inter_mode(prediction_mode) != 0
                    && (*mbmi).motion_mode as i32 == SIMPLE_TRANSLATION as i32
                    && is_inter_compound_mode(prediction_mode) == 0
                {
                    is_predictor_built = fast_interp_search(cpi, x, mi_row, mi_col, bsize);
                }
                if !is_predictor_built {
                    av1_enc_build_inter_predictor(
                        cm,
                        xd,
                        mi_row,
                        mi_col,
                        0 as *const BUFFER_SET,
                        bsize,
                        0,
                        av1_num_planes(cm) - 1,
                    );
                }
                if (*mbmi).motion_mode as i32 == OBMC_CAUSAL as i32 {
                    av1_build_obmc_inter_predictors_sb(cm, xd);
                }
                av1_subtract_plane(x, bsize, PLANE_TYPE_Y as i32, (*cpi).do_border_pad);
                if (*txfm_params).tx_mode_search_type as i32 == TX_MODE_SELECT as i32
                    && (*xd).lossless[(*mbmi).segment_id() as usize] == 0
                {
                    av1_pick_recursive_tx_size_type_yrd(
                        cpi,
                        x,
                        &raw mut rd_stats_y,
                        bsize,
                        i64::MAX as i64,
                    );
                    if cfg!(debug_assertions) as i32 != 0 && !(rd_stats_y.rate != 2147483647) {
                        crate::platform::ferrisma_assert_fail(
                            b"rd_stats_y.rate != INT_MAX\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                                as *const core::ffi::c_char,
                            3828 as u32,
                            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                                *b"refine_winner_mode_tx\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                } else {
                    av1_pick_uniform_tx_size_type_yrd(
                        cpi,
                        x,
                        &raw mut rd_stats_y,
                        bsize,
                        i64::MAX as i64,
                    );
                    memset(
                        ((*mbmi).inter_tx_size).as_mut_ptr() as *mut core::ffi::c_void,
                        (*mbmi).tx_size as i32,
                        ::core::mem::size_of::<[TX_SIZE; 16]>() as usize,
                    );
                }
            } else {
                av1_pick_uniform_tx_size_type_yrd(
                    cpi,
                    x,
                    &raw mut rd_stats_y,
                    bsize,
                    i64::MAX as i64,
                );
            }
            if num_planes > 1 {
                av1_txfm_uvrd(cpi, x, &raw mut rd_stats_uv, bsize, i64::MAX as i64);
            } else {
                av1_init_rd_stats(&raw mut rd_stats_uv);
            }
            let comp_pred: i32 = ((*mbmi).ref_frame[1] as i32 > INTRA_FRAME as i32) as i32;
            let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
            let mut this_dist: i64 = rd_stats_y.dist + rd_stats_uv.dist;
            let mut this_sse: i64 = rd_stats_y.sse + rd_stats_uv.sse;
            if (*cpi).sf.hl_sf.weighted_chroma_distortion != 0 {
                this_dist = rd_stats_y.dist + rd_stats_uv.dist * 15 as i64 / 16 as i64;
                this_sse = rd_stats_y.sse + rd_stats_uv.sse * 15 as i64 / 16 as i64;
            }
            if is_inter_mode((*mbmi).mode) != 0
                && ((*cpi).oxcf.algo_cfg.sharpness == 0 || comp_pred == 0)
                && (((*mode_costs).skip_txfm_cost[skip_ctx as usize][0]
                    + rd_stats_y.rate
                    + rd_stats_uv.rate) as i64
                    * (*x).rdmult as i64
                    + (1 << 9 >> 1) as i64
                    >> 9)
                    + this_dist * (1 << RDDIV_BITS) as i64
                    > ((*mode_costs).skip_txfm_cost[skip_ctx as usize][1] as i64
                        * (*x).rdmult as i64
                        + (1 << 9 >> 1) as i64
                        >> 9)
                        + this_sse * (1 << RDDIV_BITS) as i64
            {
                skip_blk = 1;
                rd_stats_y.rate = (*mode_costs).skip_txfm_cost[skip_ctx as usize][1];
                rd_stats_uv.rate = 0;
                rd_stats_y.dist = rd_stats_y.sse;
                rd_stats_uv.dist = rd_stats_uv.sse;
                this_dist = this_sse;
            } else {
                skip_blk = 0;
                rd_stats_y.rate += (*mode_costs).skip_txfm_cost[skip_ctx as usize][0];
            }
            increase_motion_mode_rdstats(
                cpi,
                mbmi,
                &raw mut rd_stats,
                &raw mut rd_stats_y,
                &raw mut rd_stats_uv,
            );
            let this_rate: i32 =
                rd_stats.rate + rd_stats_y.rate + rd_stats_uv.rate - winner_rate_y - winner_rate_uv;
            let this_rd: i64 = (this_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                + this_dist * (1 << RDDIV_BITS) as i64;
            if best_rd > this_rd {
                *best_mbmode = *mbmi;
                *best_mode_index = winner_mode_index;
                memcpy(
                    (*ctx).tx_type_map as *mut core::ffi::c_void,
                    (*xd).tx_type_map as *const core::ffi::c_void,
                    ((*ctx).num_4x4_blk as usize)
                        .wrapping_mul(::core::mem::size_of::<u8>() as usize),
                );
                (*rd_cost).rate = this_rate;
                (*rd_cost).dist = this_dist;
                (*rd_cost).sse = this_sse;
                (*rd_cost).rdcost = this_rd;
                best_rd = this_rd;
                *best_skip2 = skip_blk;
            }
        }
        mode_idx += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn disable_reference(
    ref_0: MV_REFERENCE_FRAME,
    ref_combo: *mut [bool; 9],
) {
    let mut ref2: MV_REFERENCE_FRAME = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
    while (ref2 as i32) < REF_FRAMES as i32 {
        (*ref_combo.offset(ref_0 as isize))[(ref2 as i32 + 1) as usize] = 1 != 0;
        ref2 += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn disable_inter_references_except_altref(ref_combo: *mut [bool; 9]) {
    disable_reference(LAST_FRAME as i32 as MV_REFERENCE_FRAME, ref_combo);
    disable_reference(LAST2_FRAME as i32 as MV_REFERENCE_FRAME, ref_combo);
    disable_reference(LAST3_FRAME as i32 as MV_REFERENCE_FRAME, ref_combo);
    disable_reference(GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME, ref_combo);
    disable_reference(BWDREF_FRAME as i32 as MV_REFERENCE_FRAME, ref_combo);
    disable_reference(ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME, ref_combo);
}
static reduced_ref_combos: [[MV_REFERENCE_FRAME; 2]; 16] = [
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        NONE_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
        NONE_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        NONE_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
        NONE_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        LAST_FRAME as i32 as MV_REFERENCE_FRAME,
        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
        INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        NONE_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
        INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
    [
        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
        INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
    ],
];
#[inline]
unsafe extern "C-unwind" fn default_skip_mask(mask: *mut mode_skip_mask_t, ref_set: REF_SET) {
    if ref_set as u32 == REF_SET_FULL as i32 as u32 {
        memset(
            mask as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<mode_skip_mask_t>() as usize,
        );
    } else {
        memset(
            ((*mask).pred_modes).as_mut_ptr() as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<[u32; 8]>() as usize,
        );
        let mut ref1: MV_REFERENCE_FRAME = INTRA_FRAME as i32 as MV_REFERENCE_FRAME;
        while (ref1 as i32) < REF_FRAMES as i32 {
            let mut ref2: MV_REFERENCE_FRAME = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
            while (ref2 as i32) < REF_FRAMES as i32 {
                (*mask).ref_combo[ref1 as usize][(ref2 as i32 + 1) as usize] = 1 != 0;
                ref2 += 1;
            }
            ref1 += 1;
        }
        let mut ref_set_combos: *const [MV_REFERENCE_FRAME; 2] =
            0 as *const [MV_REFERENCE_FRAME; 2];
        let mut num_ref_combos: i32 = 0;
        match ref_set as u32 {
            1 => {
                ref_set_combos = core::ptr::addr_of!(reduced_ref_combos)
                    .cast::<[MV_REFERENCE_FRAME; 2]>()
                    as *const [MV_REFERENCE_FRAME; 2];
                num_ref_combos = (::core::mem::size_of::<[[MV_REFERENCE_FRAME; 2]; 16]>() as i32
                    as usize)
                    .wrapping_div(::core::mem::size_of::<[MV_REFERENCE_FRAME; 2]>() as usize)
                    as i32;
            }
            2 => {
                ref_set_combos = core::ptr::addr_of!(real_time_ref_combos)
                    .cast::<[MV_REFERENCE_FRAME; 2]>()
                    as *const [MV_REFERENCE_FRAME; 2];
                num_ref_combos = (::core::mem::size_of::<[[MV_REFERENCE_FRAME; 2]; 4]>() as i32
                    as usize)
                    .wrapping_div(::core::mem::size_of::<[MV_REFERENCE_FRAME; 2]>() as usize)
                    as i32;
            }
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                            as *const core::ffi::c_char,
                        3967 as u32,
                        (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                            *b"default_skip_mask\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                num_ref_combos = 0;
            }
        }
        let mut i: i32 = 0;
        while i < num_ref_combos {
            let this_combo: *const MV_REFERENCE_FRAME =
                (*ref_set_combos.offset(i as isize)).as_ptr();
            (*mask).ref_combo[*this_combo.offset(0) as usize]
                [(*this_combo.offset(1) as i32 + 1) as usize] = 0 != 0;
            i += 1;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn init_mode_skip_mask(
    mask: *mut mode_skip_mask_t,
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let seg: *const segmentation = &(*cm).seg;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let segment_id: u8 = (*mbmi).segment_id() as u8;
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    let inter_sf: *const INTER_MODE_SPEED_FEATURES = &(*sf).inter_sf;
    let mut ref_set: REF_SET = REF_SET_FULL;
    if (*sf).rt_sf.use_real_time_ref_set != 0 {
        ref_set = REF_SET_REALTIME;
    } else if (*cpi).oxcf.ref_frm_cfg.enable_reduced_reference_set {
        ref_set = REF_SET_REDUCED;
    }
    default_skip_mask(mask, ref_set);
    let mut min_pred_mv_sad: i32 = i32::MAX;
    let mut ref_frame: MV_REFERENCE_FRAME = 0;
    if ref_set as u32 == REF_SET_REALTIME as i32 as u32 {
        let num_rt_refs: i32 = (::core::mem::size_of::<[[MV_REFERENCE_FRAME; 2]; 4]>() as usize)
            .wrapping_div(::core::mem::size_of::<[MV_REFERENCE_FRAME; 2]>() as usize)
            as i32;
        let mut r_idx: i32 = 0;
        while r_idx < num_rt_refs {
            let ref_0: MV_REFERENCE_FRAME = real_time_ref_combos[r_idx as usize][0];
            if ref_0 as i32 != INTRA_FRAME as i32 {
                let ref_frames: [MV_REFERENCE_FRAME; 2] =
                    [ref_0, NONE_FRAME as i32 as MV_REFERENCE_FRAME];
                let ref_mv: int_mv =
                    av1_get_ref_mv_from_stack(0, ref_frames.as_ptr(), 0, &raw mut (*x).mbmi_ext)
                        as int_mv;
                let full_mv: FULLPEL_MV = get_fullmv_from_mv(&ref_mv.as_mv) as FULLPEL_MV;
                if av1_is_fullmv_in_range(&raw mut (*x).mv_limits, full_mv) != 0 {
                    min_pred_mv_sad = if min_pred_mv_sad < (*x).pred_mv_sad[ref_0 as usize] {
                        min_pred_mv_sad
                    } else {
                        (*x).pred_mv_sad[ref_0 as usize]
                    };
                }
            }
            r_idx += 1;
        }
    } else {
        ref_frame = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
        while ref_frame as i32 <= ALTREF_FRAME as i32 {
            min_pred_mv_sad = if min_pred_mv_sad < (*x).pred_mv_sad[ref_frame as usize] {
                min_pred_mv_sad
            } else {
                (*x).pred_mv_sad[ref_frame as usize]
            };
            ref_frame += 1;
        }
    }
    ref_frame = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
    while ref_frame as i32 <= ALTREF_FRAME as i32 {
        if (*cpi).ref_frame_flags & av1_ref_frame_flag_list[ref_frame as usize] as i32 == 0 {
            disable_reference(ref_frame, ((*mask).ref_combo).as_mut_ptr());
        } else if (*x).pred_mv_sad[ref_frame as usize] >> 2 > min_pred_mv_sad {
            (*mask).pred_modes[ref_frame as usize] |= INTER_NEAREST_NEAR_ZERO as i32 as u32;
        }
        if segfeature_active(
            seg,
            segment_id as u8,
            SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
        ) != 0
            && get_segdata(
                seg,
                segment_id as i32,
                SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
            ) != ref_frame as i32
        {
            disable_reference(ref_frame, ((*mask).ref_combo).as_mut_ptr());
        }
        ref_frame += 1;
    }
    if segfeature_active(
        seg,
        segment_id as u8,
        SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
    ) == 0
    {
        if (*cpi).rc.is_src_frame_alt_ref != 0 && (*cpi).oxcf.algo_cfg.arnr_max_frames == 0 {
            disable_inter_references_except_altref(((*mask).ref_combo).as_mut_ptr());
            (*mask).pred_modes[ALTREF_FRAME as i32 as usize] =
                !(INTER_NEAREST_NEAR_ZERO as i32) as u32;
            let tmp_ref_frames: [MV_REFERENCE_FRAME; 2] = [
                ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ];
            let mut near_mv: int_mv = int_mv { as_int: 0 };
            let mut nearest_mv: int_mv = int_mv { as_int: 0 };
            let mut global_mv: int_mv = int_mv { as_int: 0 };
            get_this_mv(
                &raw mut nearest_mv,
                NEARESTMV as i32 as PREDICTION_MODE,
                0,
                0,
                0,
                tmp_ref_frames.as_ptr(),
                &raw mut (*x).mbmi_ext,
            );
            get_this_mv(
                &raw mut near_mv,
                NEARMV as i32 as PREDICTION_MODE,
                0,
                0,
                0,
                tmp_ref_frames.as_ptr(),
                &raw mut (*x).mbmi_ext,
            );
            get_this_mv(
                &raw mut global_mv,
                GLOBALMV as i32 as PREDICTION_MODE,
                0,
                0,
                0,
                tmp_ref_frames.as_ptr(),
                &raw mut (*x).mbmi_ext,
            );
            if near_mv.as_int != global_mv.as_int {
                (*mask).pred_modes[ALTREF_FRAME as i32 as usize] |= (1 << NEARMV as i32) as u32;
            }
            if nearest_mv.as_int != global_mv.as_int {
                (*mask).pred_modes[ALTREF_FRAME as i32 as usize] |= (1 << NEARESTMV as i32) as u32;
            }
        }
    }
    if (*cpi).rc.is_src_frame_alt_ref != 0 {
        if (*inter_sf).alt_ref_search_fp != 0
            && (*cpi).ref_frame_flags & av1_ref_frame_flag_list[ALTREF_FRAME as i32 as usize] as i32
                != 0
        {
            (*mask).pred_modes[ALTREF_FRAME as i32 as usize] = 0 as u32;
            disable_inter_references_except_altref(((*mask).ref_combo).as_mut_ptr());
            disable_reference(
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                ((*mask).ref_combo).as_mut_ptr(),
            );
        }
    }
    if (*inter_sf).alt_ref_search_fp != 0 {
        if (*cm).show_frame == 0 && (*x).best_pred_mv_sad[0] < i32::MAX {
            let sad_thresh: i32 = (*x).best_pred_mv_sad[0] + ((*x).best_pred_mv_sad[0] >> 3);
            let start_frame: MV_REFERENCE_FRAME = (if (*inter_sf).alt_ref_search_fp == 1 {
                ALTREF2_FRAME as i32
            } else {
                BWDREF_FRAME as i32
            }) as MV_REFERENCE_FRAME;
            ref_frame = start_frame;
            while ref_frame as i32 <= ALTREF_FRAME as i32 {
                if (*cpi).ref_frame_dist_info.ref_relative_dist
                    [(ref_frame as i32 - LAST_FRAME as i32) as usize]
                    < 0
                {
                    if !(abs((*cpi).ref_frame_dist_info.ref_relative_dist
                        [(ref_frame as i32 - LAST_FRAME as i32) as usize]
                        - (*cpi).ref_frame_dist_info.ref_relative_dist
                            [(LAST_FRAME as i32 - LAST_FRAME as i32) as usize])
                        > 4)
                    {
                        if (*x).pred_mv_sad[ref_frame as usize] > sad_thresh {
                            (*mask).pred_modes[ref_frame as usize] |= INTER_ALL as i32 as u32;
                        }
                    }
                }
                ref_frame += 1;
            }
        }
    }
    if (*sf).rt_sf.prune_inter_modes_wrt_gf_arf_based_on_sad != 0 {
        if (*x).best_pred_mv_sad[0] < i32::MAX {
            let sad_thresh_0: i32 = (*x).best_pred_mv_sad[0] + ((*x).best_pred_mv_sad[0] >> 1);
            let prune_ref_list: [i32; 2] = [GOLDEN_FRAME as i32, ALTREF_FRAME as i32];
            let mut ref_idx: i32 = 0;
            while ref_idx < 2 {
                ref_frame = prune_ref_list[ref_idx as usize] as MV_REFERENCE_FRAME;
                if (*x).pred_mv_sad[ref_frame as usize] > sad_thresh_0 {
                    (*mask).pred_modes[ref_frame as usize] |= INTER_NEAREST_NEAR_ZERO as i32 as u32;
                }
                ref_idx += 1;
            }
        }
    }
    if bsize as i32 > (*sf).part_sf.max_intra_bsize as i32 {
        disable_reference(
            INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
            ((*mask).ref_combo).as_mut_ptr(),
        );
    }
    if !(*cpi).oxcf.tool_cfg.enable_global_motion {
        ref_frame = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
        while ref_frame as i32 <= ALTREF_FRAME as i32 {
            (*mask).pred_modes[ref_frame as usize] |= (1 << GLOBALMV as i32) as u32;
            (*mask).pred_modes[ref_frame as usize] |= (1 << GLOBAL_GLOBALMV as i32) as u32;
            ref_frame += 1;
        }
    }
    (*mask).pred_modes[INTRA_FRAME as i32 as usize] |=
        !((*sf).intra_sf.intra_y_mode_mask[max_txsize_lookup[bsize as usize] as usize] as u32);
    if (*inter_sf).prune_single_ref != 0 {
        if cfg!(debug_assertions) as i32 != 0
            && !((*inter_sf).prune_single_ref > 0 && (*inter_sf).prune_single_ref < 5)
        {
            crate::platform::ferrisma_assert_fail(
                b"inter_sf->prune_single_ref > 0 && inter_sf->prune_single_ref < 5\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                4129 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"init_mode_skip_mask\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let prune_thresh: f64 = if (*inter_sf).prune_single_ref <= 3 {
            1.20f64
        } else {
            1.05f64
        };
        ref_frame = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
        while ref_frame as i32 <= ALTREF_FRAME as i32 {
            let ref_frame_dist_info: *const RefFrameDistanceInfo = &(*cpi).ref_frame_dist_info;
            let is_closest_ref: i32 = (ref_frame as i32
                == (*ref_frame_dist_info).nearest_past_ref as i32
                || ref_frame as i32 == (*ref_frame_dist_info).nearest_future_ref as i32)
                as i32;
            let ref_idx_0: i32 = ref_frame as i32 - LAST_FRAME as i32 as i32;
            if !((*cpi).keep_single_ref_frame_mask & 1 << ref_idx_0 != 0 || is_closest_ref != 0) {
                let dir: i32 = if (*ref_frame_dist_info).ref_relative_dist
                    [(ref_frame as i32 - LAST_FRAME as i32) as usize]
                    < 0
                {
                    0
                } else {
                    1
                };
                if (*x).best_pred_mv_sad[dir as usize] < i32::MAX
                    && (*x).pred_mv_sad[ref_frame as usize] as f64
                        > prune_thresh * (*x).best_pred_mv_sad[dir as usize] as f64
                {
                    (*mask).pred_modes[ref_frame as usize] |= INTER_SINGLE_ALL as i32 as u32;
                }
            }
            ref_frame += 1;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn init_neighbor_pred_buf(
    obmc_buffer: *const OBMCBuffer,
    args: *mut HandleInterModeArgs,
    is_hbd: i32,
) {
    if is_hbd != 0 {
        let len: i32 = ::core::mem::size_of::<u16>() as i32;
        (*args).above_pred_buf[0] = ((*obmc_buffer).above_pred as usize >> 1) as *mut u8;
        (*args).above_pred_buf[1] = (((*obmc_buffer).above_pred)
            .offset((((1 << 7) * (1 << 7) >> 1) * len) as isize)
            as usize
            >> 1) as *mut u8;
        (*args).above_pred_buf[2] = (((*obmc_buffer).above_pred)
            .offset(((1 << 7) * (1 << 7) * len) as isize)
            as usize
            >> 1) as *mut u8;
        (*args).left_pred_buf[0] = ((*obmc_buffer).left_pred as usize >> 1) as *mut u8;
        (*args).left_pred_buf[1] = (((*obmc_buffer).left_pred)
            .offset((((1 << 7) * (1 << 7) >> 1) * len) as isize)
            as usize
            >> 1) as *mut u8;
        (*args).left_pred_buf[2] =
            (((*obmc_buffer).left_pred).offset(((1 << 7) * (1 << 7) * len) as isize) as usize >> 1)
                as *mut u8;
    } else {
        (*args).above_pred_buf[0] = (*obmc_buffer).above_pred;
        (*args).above_pred_buf[1] =
            ((*obmc_buffer).above_pred).offset((MAX_SB_SQUARE >> 1) as isize);
        (*args).above_pred_buf[2] = ((*obmc_buffer).above_pred).offset(MAX_SB_SQUARE as isize);
        (*args).left_pred_buf[0] = (*obmc_buffer).left_pred;
        (*args).left_pred_buf[1] = ((*obmc_buffer).left_pred).offset((MAX_SB_SQUARE >> 1) as isize);
        (*args).left_pred_buf[2] = ((*obmc_buffer).left_pred).offset(MAX_SB_SQUARE as isize);
    };
}
#[inline]
unsafe extern "C-unwind" fn prune_ref_frame(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    ref_frame: MV_REFERENCE_FRAME,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let mut rf: [MV_REFERENCE_FRAME; 2] = [0; 2];
    av1_set_ref_frame(rf.as_mut_ptr(), ref_frame);
    if (*cpi).prune_ref_frame_mask >> ref_frame as i32 & 1 != 0 {
        return 1;
    }
    if prune_ref_by_selective_ref_frame(
        cpi,
        x,
        rf.as_mut_ptr(),
        ((*(*cm).cur_frame).ref_display_order_hint).as_mut_ptr(),
    ) != 0
    {
        return 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn is_ref_frame_used_by_compound_ref(
    ref_frame: i32,
    skip_ref_frame_mask: i32,
) -> i32 {
    let mut r: i32 = ALTREF_FRAME as i32 + 1;
    while r < REF_FRAMES as i32
        + (FWD_REFS as i32 * BWD_REFS as i32 + TOTAL_UNIDIR_COMP_REFS as i32)
    {
        if skip_ref_frame_mask & 1 << r == 0 {
            let rf: *const MV_REFERENCE_FRAME =
                (ref_frame_map[(r - REF_FRAMES as i32) as usize]).as_mut_ptr();
            if *rf.offset(0) as i32 == ref_frame || *rf.offset(1) as i32 == ref_frame {
                return 1;
            }
        }
        r += 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn is_ref_frame_used_in_cache(
    ref_frame: MV_REFERENCE_FRAME,
    mi_cache: *const MB_MODE_INFO,
) -> i32 {
    if mi_cache.is_null() {
        return 0;
    }
    if (ref_frame as i32) < REF_FRAMES as i32 {
        return (ref_frame as i32 == (*mi_cache).ref_frame[0] as i32
            || ref_frame as i32 == (*mi_cache).ref_frame[1] as i32) as i32;
    }
    let cached_ref_type: MV_REFERENCE_FRAME =
        av1_ref_frame_type(((*mi_cache).ref_frame).as_ptr()) as MV_REFERENCE_FRAME;
    return (ref_frame as i32 == cached_ref_type as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn set_params_rd_pick_inter_mode(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    args: *mut HandleInterModeArgs,
    bsize: BLOCK_SIZE,
    mode_skip_mask: *mut mode_skip_mask_t,
    skip_ref_frame_mask: i32,
    ref_costs_single: *mut u32,
    ref_costs_comp: *mut [u32; 8],
    yv12_mb: *mut [buf_2d; 3],
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mbmi_ext: *mut MB_MODE_INFO_EXT = &raw mut (*x).mbmi_ext;
    let segment_id: u8 = (*mbmi).segment_id() as u8;
    init_neighbor_pred_buf(
        &raw mut (*x).obmc_buffer,
        args,
        is_cur_buf_hbd(&raw mut (*x).e_mbd),
    );
    av1_collect_neighbors_ref_counts(xd);
    estimate_ref_frame_costs(
        cm,
        xd,
        &raw mut (*x).mode_costs,
        segment_id as i32,
        ref_costs_single,
        ref_costs_comp,
    );
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    (*x).best_pred_mv_sad[0] = i32::MAX;
    (*x).best_pred_mv_sad[1] = i32::MAX;
    let mut current_block_14: u64;
    let mut ref_frame: MV_REFERENCE_FRAME = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
    while ref_frame as i32 <= ALTREF_FRAME as i32 {
        (*x).pred_mv_sad[ref_frame as usize] = i32::MAX;
        (*mbmi_ext).mode_context[ref_frame as usize] = 0 as i16;
        (*mbmi_ext).ref_mv_count[ref_frame as usize] = (u8::MAX as i32) as u8;
        if (*cpi).ref_frame_flags & av1_ref_frame_flag_list[ref_frame as usize] as i32 != 0 {
            if skip_ref_frame_mask & 1 << ref_frame as i32 != 0
                && is_ref_frame_used_by_compound_ref(ref_frame as i32, skip_ref_frame_mask) == 0
                && is_ref_frame_used_in_cache(ref_frame, (*x).mb_mode_cache) == 0
            {
                current_block_14 = 13;
            } else {
                if cfg!(debug_assertions) as i32 != 0
                    && (get_ref_frame_yv12_buf(cm, ref_frame)).is_null()
                {
                    crate::platform::ferrisma_assert_fail(
                        b"get_ref_frame_yv12_buf(cm, ref_frame) != NULL\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                            as *const core::ffi::c_char,
                        4260 as u32,
                        (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                            *b"set_params_rd_pick_inter_mode\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                setup_buffer_ref_mvs_inter(cpi, x, ref_frame, bsize, yv12_mb as *mut [buf_2d; 3]);
                current_block_14 = 14;
            }
        } else {
            current_block_14 = 14;
        }
        match current_block_14 {
            14 => {
                if (*cpi).sf.inter_sf.alt_ref_search_fp != 0
                    || (*cpi).sf.inter_sf.prune_single_ref != 0
                    || (*cpi).sf.rt_sf.prune_inter_modes_wrt_gf_arf_based_on_sad != 0
                {
                    if (*cpi).ref_frame_dist_info.ref_relative_dist
                        [(ref_frame as i32 - LAST_FRAME as i32) as usize]
                        < 0
                    {
                        (*x).best_pred_mv_sad[0] =
                            if (*x).best_pred_mv_sad[0] < (*x).pred_mv_sad[ref_frame as usize] {
                                (*x).best_pred_mv_sad[0]
                            } else {
                                (*x).pred_mv_sad[ref_frame as usize]
                            };
                    } else {
                        (*x).best_pred_mv_sad[1] =
                            if (*x).best_pred_mv_sad[1] < (*x).pred_mv_sad[ref_frame as usize] {
                                (*x).best_pred_mv_sad[1]
                            } else {
                                (*x).pred_mv_sad[ref_frame as usize]
                            };
                    }
                }
            }
            _ => {}
        }
        ref_frame += 1;
    }
    if (*cpi).sf.rt_sf.use_real_time_ref_set == 0 && is_comp_ref_allowed(bsize) != 0 {
        let mut ref_frame_0: MV_REFERENCE_FRAME = EXTREF_FRAME as i32 as MV_REFERENCE_FRAME;
        while (ref_frame_0 as i32)
            < REF_FRAMES as i32
                + (FWD_REFS as i32 * BWD_REFS as i32 + TOTAL_UNIDIR_COMP_REFS as i32)
        {
            (*mbmi_ext).mode_context[ref_frame_0 as usize] = 0 as i16;
            (*mbmi_ext).ref_mv_count[ref_frame_0 as usize] = (u8::MAX as i32) as u8;
            let rf: *const MV_REFERENCE_FRAME =
                (ref_frame_map[(ref_frame_0 as i32 - REF_FRAMES as i32) as usize]).as_mut_ptr();
            if (*cpi).ref_frame_flags & av1_ref_frame_flag_list[*rf.offset(0) as usize] as i32 != 0
                && (*cpi).ref_frame_flags & av1_ref_frame_flag_list[*rf.offset(1) as usize] as i32
                    != 0
            {
                if !(skip_ref_frame_mask & 1 << ref_frame_0 as i32 != 0
                    && is_ref_frame_used_in_cache(ref_frame_0, (*x).mb_mode_cache) == 0)
                {
                    if !(prune_ref_frame(cpi, x, ref_frame_0) != 0) {
                        av1_find_mv_refs(
                            cm,
                            xd,
                            mbmi,
                            ref_frame_0,
                            ((*mbmi_ext).ref_mv_count).as_mut_ptr(),
                            ((*xd).ref_mv_stack).as_mut_ptr(),
                            ((*xd).weight).as_mut_ptr(),
                            0 as *mut [int_mv; 2],
                            ((*mbmi_ext).global_mvs).as_mut_ptr(),
                            ((*mbmi_ext).mode_context).as_mut_ptr(),
                        );
                        av1_copy_usable_ref_mv_stack_and_weight(xd, mbmi_ext, ref_frame_0);
                    }
                }
            }
            ref_frame_0 += 1;
        }
    }
    av1_count_overlappable_neighbors(cm, xd);
    let update_type: FRAME_UPDATE_TYPE = get_frame_update_type(
        &raw mut (*(*cpi).ppi).gf_group,
        (*cpi).gf_frame_index as i32,
    ) as FRAME_UPDATE_TYPE;
    let use_actual_frame_probs: i32 = 1;
    let mut prune_obmc: i32 = 0;
    if use_actual_frame_probs != 0 {
        prune_obmc = ((*(*cpi).ppi).frame_probs.obmc_probs[update_type as usize][bsize as usize]
            < (*cpi).sf.inter_sf.prune_obmc_prob_thresh) as i32;
    }
    if (*cpi).oxcf.motion_mode_cfg.enable_obmc as i32 != 0 && prune_obmc == 0 {
        if check_num_overlappable_neighbors(mbmi) != 0
            && is_motion_variation_allowed_bsize(bsize) != 0
        {
            let mut dst_width1: [i32; 3] = [MAX_SB_SIZE, MAX_SB_SIZE, MAX_SB_SIZE];
            let mut dst_width2: [i32; 3] = [MAX_SB_SIZE >> 1, MAX_SB_SIZE >> 1, MAX_SB_SIZE >> 1];
            let mut dst_height1: [i32; 3] = [MAX_SB_SIZE >> 1, MAX_SB_SIZE >> 1, MAX_SB_SIZE >> 1];
            let mut dst_height2: [i32; 3] = [MAX_SB_SIZE, MAX_SB_SIZE, MAX_SB_SIZE];
            av1_build_prediction_by_above_preds(
                cm,
                xd,
                ((*args).above_pred_buf).as_mut_ptr(),
                dst_width1.as_mut_ptr(),
                dst_height1.as_mut_ptr(),
                ((*args).above_pred_stride).as_mut_ptr(),
            );
            av1_build_prediction_by_left_preds(
                cm,
                xd,
                ((*args).left_pred_buf).as_mut_ptr(),
                dst_width2.as_mut_ptr(),
                dst_height2.as_mut_ptr(),
                ((*args).left_pred_stride).as_mut_ptr(),
            );
            let num_planes: i32 = av1_num_planes(cm) as i32;
            av1_setup_dst_planes(
                ((*xd).plane).as_mut_ptr(),
                bsize,
                &raw mut (*(*cm).cur_frame).buf,
                mi_row,
                mi_col,
                0,
                num_planes,
            );
            calc_target_weighted_pred(
                cm,
                x,
                xd,
                (*args).above_pred_buf[0],
                (*args).above_pred_stride[0],
                (*args).left_pred_buf[0],
                (*args).left_pred_stride[0],
            );
        }
    }
    init_mode_skip_mask(mode_skip_mask, cpi, x, bsize);
    set_mode_eval_params(
        cpi as *const AV1_COMP,
        x,
        MODE_EVAL as i32 as MODE_EVAL_TYPE,
    );
    (*x).comp_rd_stats_idx = 0;
    let mut idx: i32 = 0;
    while idx < REF_FRAMES as i32 {
        (*args).best_single_sse_in_refs[idx as usize] = i32::MAX as u32;
        idx += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn init_single_inter_mode_search_state(
    search_state: *mut InterModeSearchState,
) {
    let mut dir: i32 = 0;
    while dir < 2 {
        let mut mode: i32 = 0;
        while mode < SINGLE_INTER_MODE_NUM as i32 {
            let mut ref_frame: i32 = 0;
            while ref_frame < FWD_REFS as i32 {
                let mut state: *mut SingleInterModeState = 0 as *mut SingleInterModeState;
                state = &raw mut *(*(*((*search_state).single_state)
                    .as_mut_ptr()
                    .offset(dir as isize))
                .as_mut_ptr()
                .offset(mode as isize))
                .as_mut_ptr()
                .offset(ref_frame as isize) as *mut SingleInterModeState;
                (*state).ref_frame = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
                (*state).rd = i64::MAX as i64;
                state = &raw mut *(*(*((*search_state).single_state_modelled)
                    .as_mut_ptr()
                    .offset(dir as isize))
                .as_mut_ptr()
                .offset(mode as isize))
                .as_mut_ptr()
                .offset(ref_frame as isize) as *mut SingleInterModeState;
                (*state).ref_frame = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
                (*state).rd = i64::MAX as i64;
                (*search_state).single_rd_order[dir as usize][mode as usize][ref_frame as usize] =
                    NONE_FRAME as i32 as MV_REFERENCE_FRAME;
                ref_frame += 1;
            }
            mode += 1;
        }
        dir += 1;
    }
    let mut ref_frame_0: i32 = 0;
    while ref_frame_0 < REF_FRAMES as i32 {
        (*search_state).best_single_rd[ref_frame_0 as usize] = i64::MAX as i64;
        (*search_state).best_single_mode[ref_frame_0 as usize] =
            PRED_MODE_INVALID as i32 as PREDICTION_MODE;
        ref_frame_0 += 1;
    }
    memset(
        &raw mut (*search_state).single_state_cnt as *mut [[i32; 4]; 2] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[i32; 4]; 2]>() as usize,
    );
    memset(
        &raw mut (*search_state).single_state_modelled_cnt as *mut [[i32; 4]; 2]
            as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[i32; 4]; 2]>() as usize,
    );
}
#[inline]
unsafe extern "C-unwind" fn init_inter_mode_search_state(
    search_state: *mut InterModeSearchState,
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    best_rd_so_far: i64,
) {
    init_intra_mode_search_state(&raw mut (*search_state).intra_search_state);
    av1_invalid_rd_stats(&raw mut (*search_state).best_y_rdcost);
    (*search_state).best_rd = best_rd_so_far;
    (*search_state).best_skip_rd[0] = i64::MAX as i64;
    (*search_state).best_skip_rd[1] = i64::MAX as i64;
    memset(
        &raw mut (*search_state).best_mbmode as *mut MB_MODE_INFO as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<MB_MODE_INFO>() as usize,
    );
    (*search_state).best_rate_y = i32::MAX;
    (*search_state).best_rate_uv = i32::MAX;
    (*search_state).best_mode_skippable = 0;
    (*search_state).best_skip2 = 0;
    (*search_state).best_mode_index = THR_INVALID as i32 as THR_MODES;
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let segment_id: u8 = (*mbmi).segment_id() as u8;
    (*search_state).num_available_refs = 0;
    memset(
        ((*search_state).dist_refs).as_mut_ptr() as *mut core::ffi::c_void,
        -1,
        ::core::mem::size_of::<[i64; 8]>() as usize,
    );
    memset(
        ((*search_state).dist_order_refs).as_mut_ptr() as *mut core::ffi::c_void,
        -1,
        ::core::mem::size_of::<[i32; 8]>() as usize,
    );
    let mut i: i32 = 0;
    while i <= LAST_NEW_MV_INDEX {
        (*search_state).mode_threshold[i as usize] = 0 as i64;
        i += 1;
    }
    let rd_threshes: *const i32 =
        ((*cpi).rd.threshes[segment_id as usize][bsize as usize]).as_ptr();
    let mut i_0: i32 = LAST_NEW_MV_INDEX + 1;
    while i_0 < SINGLE_REF_MODE_END as i32 {
        (*search_state).mode_threshold[i_0 as usize] = *rd_threshes.offset(i_0 as isize) as i64
            * (*x).thresh_freq_fact[bsize as usize][i_0 as usize] as i64
            >> RD_THRESH_FAC_FRAC_BITS;
        i_0 += 1;
    }
    (*search_state).best_intra_rd = i64::MAX as i64;
    (*search_state).best_pred_sse = u32::MAX;
    memset(
        &raw mut (*search_state).single_newmv as *mut [[int_mv; 8]; 3] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[int_mv; 8]; 3]>() as usize,
    );
    memset(
        &raw mut (*search_state).single_newmv_rate as *mut [[i32; 8]; 3] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[i32; 8]; 3]>() as usize,
    );
    memset(
        &raw mut (*search_state).single_newmv_valid as *mut [[i32; 8]; 3] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[i32; 8]; 3]>() as usize,
    );
    let mut i_1: i32 = SINGLE_INTER_MODE_START as i32;
    while i_1 < SINGLE_INTER_MODE_END as i32 {
        let mut j: i32 = 0;
        while j < MAX_REF_MV_SEARCH {
            let mut ref_frame: i32 = 0;
            while ref_frame < REF_FRAMES as i32 {
                (*search_state).modelled_rd[i_1 as usize][j as usize][ref_frame as usize] =
                    i64::MAX as i64;
                (*search_state).simple_rd[i_1 as usize][j as usize][ref_frame as usize] =
                    i64::MAX as i64;
                ref_frame += 1;
            }
            j += 1;
        }
        i_1 += 1;
    }
    let mut i_2: i32 = 0;
    while i_2 < REFERENCE_MODES as i32 {
        (*search_state).best_pred_rd[i_2 as usize] = i64::MAX as i64;
        i_2 += 1;
    }
    if (*cpi).common.current_frame.reference_mode as i32 != SINGLE_REFERENCE as i32 {
        let mut i_3: i32 = SINGLE_REF_MODE_END as i32;
        while i_3 < THR_INTER_MODE_END as i32 {
            (*search_state).mode_threshold[i_3 as usize] = *rd_threshes.offset(i_3 as isize) as i64
                * (*x).thresh_freq_fact[bsize as usize][i_3 as usize] as i64
                >> RD_THRESH_FAC_FRAC_BITS;
            i_3 += 1;
        }
        let mut i_4: i32 = COMP_INTER_MODE_START as i32;
        while i_4 < COMP_INTER_MODE_END as i32 {
            let mut j_0: i32 = 0;
            while j_0 < MAX_REF_MV_SEARCH {
                let mut ref_frame_0: i32 = 0;
                while ref_frame_0 < REF_FRAMES as i32 {
                    (*search_state).modelled_rd[i_4 as usize][j_0 as usize][ref_frame_0 as usize] =
                        i64::MAX as i64;
                    (*search_state).simple_rd[i_4 as usize][j_0 as usize][ref_frame_0 as usize] =
                        i64::MAX as i64;
                    ref_frame_0 += 1;
                }
                j_0 += 1;
            }
            i_4 += 1;
        }
        init_single_inter_mode_search_state(search_state);
    }
}
unsafe extern "C-unwind" fn mask_says_skip(
    mode_skip_mask: *const mode_skip_mask_t,
    ref_frame: *const MV_REFERENCE_FRAME,
    this_mode: PREDICTION_MODE,
) -> bool {
    if (*mode_skip_mask).pred_modes[*ref_frame.offset(0) as usize] & (1 << this_mode as i32) as u32
        != 0
    {
        return 1 != 0;
    }
    return (*mode_skip_mask).ref_combo[*ref_frame.offset(0) as usize]
        [(*ref_frame.offset(1) as i32 + 1) as usize];
}
#[inline(always)]
unsafe extern "C-unwind" fn inter_mode_compatible_skip(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    curr_mode: PREDICTION_MODE,
    ref_frames: *const MV_REFERENCE_FRAME,
) -> i32 {
    let comp_pred: i32 = (*ref_frames.offset(1) as i32 > INTRA_FRAME as i32) as i32;
    if comp_pred != 0 {
        if is_comp_ref_allowed(bsize) == 0 {
            return 1;
        }
        if (*cpi).ref_frame_flags & av1_ref_frame_flag_list[*ref_frames.offset(1) as usize] as i32
            == 0
        {
            return 1;
        }
        let cm: *const AV1_COMMON = &(*cpi).common;
        if frame_is_intra_only(cm) != 0 {
            return 1;
        }
        let current_frame: *const CurrentFrame = &(*cm).current_frame;
        if (*current_frame).reference_mode as i32 == SINGLE_REFERENCE as i32 {
            return 1;
        }
        let seg: *const segmentation = &(*cm).seg;
        let segment_id: u8 = (**((*x).e_mbd.mi).offset(0)).segment_id() as u8;
        if segfeature_active(
            seg,
            segment_id as u8,
            SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
        ) != 0
        {
            return 1;
        }
    }
    if *ref_frames.offset(0) as i32 > INTRA_FRAME as i32
        && *ref_frames.offset(1) as i32 == INTRA_FRAME as i32
    {
        if is_interintra_allowed_bsize(bsize) == 0 {
            return 1;
        }
        if is_interintra_allowed_mode(curr_mode) == 0 {
            return 1;
        }
    }
    return 0;
}
unsafe extern "C-unwind" fn fetch_picked_ref_frames_mask(
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    mib_size: i32,
) -> i32 {
    let sb_size_mask: i32 = mib_size - 1;
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mi_row_in_sb: i32 = mi_row & sb_size_mask;
    let mi_col_in_sb: i32 = mi_col & sb_size_mask;
    let mi_w: i32 = mi_size_wide[bsize as usize] as i32;
    let mi_h: i32 = mi_size_high[bsize as usize] as i32;
    let mut picked_ref_frames_mask: i32 = 0;
    let mut i: i32 = mi_row_in_sb;
    while i < mi_row_in_sb + mi_h {
        let mut j: i32 = mi_col_in_sb;
        while j < mi_col_in_sb + mi_w {
            picked_ref_frames_mask |= (*x).picked_ref_frames_mask[(i * 32 + j) as usize];
            j += 1;
        }
        i += 1;
    }
    return picked_ref_frames_mask;
}
#[inline]
unsafe extern "C-unwind" fn match_ref_frame_pair(
    mbmi: *const MB_MODE_INFO,
    ref_frames: *const MV_REFERENCE_FRAME,
) -> i32 {
    return (*ref_frames.offset(0) as i32 == (*mbmi).ref_frame[0] as i32
        && *ref_frames.offset(1) as i32 == (*mbmi).ref_frame[1] as i32) as i32;
}
#[inline(always)]
unsafe extern "C-unwind" fn inter_mode_search_order_independent_skip(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    mode_skip_mask: *mut mode_skip_mask_t,
    search_state: *mut InterModeSearchState,
    skip_ref_frame_mask: i32,
    mode: PREDICTION_MODE,
    ref_frame: *const MV_REFERENCE_FRAME,
) -> i32 {
    if mask_says_skip(mode_skip_mask, ref_frame, mode) {
        return 1;
    }
    let ref_type: i32 = av1_ref_frame_type(ref_frame) as i32;
    if (*cpi).sf.rt_sf.use_real_time_ref_set == 0 {
        if prune_ref_frame(cpi, x, ref_type as MV_REFERENCE_FRAME) != 0 {
            return 1;
        }
    }
    if (*cpi).oxcf.unit_test_cfg.motion_vector_unit_test != 0
        && *ref_frame.offset(0) as i32 == INTRA_FRAME as i32
    {
        return 1;
    }
    let cm: *const AV1_COMMON = &(*cpi).common;
    if skip_repeated_mv(
        cm,
        x,
        mode,
        ref_frame as *const MV_REFERENCE_FRAME,
        search_state,
    ) != 0
    {
        return 1;
    }
    if (*x).use_mb_mode_cache != 0 {
        let cached_mi: *const MB_MODE_INFO = (*x).mb_mode_cache;
        let cached_mode: PREDICTION_MODE = (*cached_mi).mode;
        let cached_frame: *const MV_REFERENCE_FRAME = ((*cached_mi).ref_frame).as_ptr();
        let cached_mode_is_single: i32 =
            (*cached_frame.offset(1) as i32 <= INTRA_FRAME as i32) as i32;
        if is_mode_intra(cached_mode) != 0 && mode as i32 != cached_mode as i32 {
            return 1;
        }
        if cached_mode_is_single != 0 {
            if mode as i32 != cached_mode as i32
                || *ref_frame.offset(0) as i32 != *cached_frame.offset(0) as i32
            {
                return 1;
            }
        } else {
            let mode_is_single: i32 = (*ref_frame.offset(1) as i32 <= INTRA_FRAME as i32) as i32;
            if mode_is_single != 0 {
                let mut skip_motion_mode_only: i32 = 0;
                if cached_mode as i32 == NEW_NEARMV as i32
                    || cached_mode as i32 == NEW_NEARESTMV as i32
                {
                    skip_motion_mode_only =
                        (*ref_frame.offset(0) as i32 == *cached_frame.offset(0) as i32) as i32;
                } else if cached_mode as i32 == NEAR_NEWMV as i32
                    || cached_mode as i32 == NEAREST_NEWMV as i32
                {
                    skip_motion_mode_only =
                        (*ref_frame.offset(0) as i32 == *cached_frame.offset(1) as i32) as i32;
                } else if cached_mode as i32 == NEW_NEWMV as i32 {
                    skip_motion_mode_only = (*ref_frame.offset(0) as i32
                        == *cached_frame.offset(0) as i32
                        || *ref_frame.offset(0) as i32 == *cached_frame.offset(1) as i32)
                        as i32;
                }
                return 1 + skip_motion_mode_only;
            } else if mode as i32 != cached_mode as i32
                || *ref_frame.offset(0) as i32 != *cached_frame.offset(0) as i32
                || *ref_frame.offset(1) as i32 != *cached_frame.offset(1) as i32
            {
                return 1;
            }
        }
    }
    let mbmi: *const MB_MODE_INFO = *((*x).e_mbd.mi).offset(0);
    if (*search_state).best_rd == i64::MAX as i64
        && (*mbmi).partition as i32 == PARTITION_NONE as i32
        && (*x).must_find_valid_partition != 0
    {
        return 0;
    }
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    if (*sf).inter_sf.prune_nearmv_using_neighbors as i32 != 0
        && (mode as i32 == NEAR_NEARMV as i32 || mode as i32 == NEARMV as i32)
    {
        let xd: *const MACROBLOCKD = &(*x).e_mbd;
        if (*search_state).best_rd != i64::MAX as i64
            && (*xd).left_available as i32 != 0
            && (*xd).up_available as i32 != 0
        {
            let thresholds: [[i32; 3]; 3] = [[1, 0, 0], [1, 1, 0], [2, 1, 0]];
            let qindex_sub_range: i32 = (*x).qindex * 3 / QINDEX_RANGE;
            if cfg!(debug_assertions) as i32 != 0
                && !((*sf).inter_sf.prune_nearmv_using_neighbors as i32 <= PRUNE_NEARMV_MAX as i32
                    && qindex_sub_range < 3)
            {
                crate::platform::ferrisma_assert_fail(
                    b"sf->inter_sf.prune_nearmv_using_neighbors <= PRUNE_NEARMV_MAX && qindex_sub_range < 3\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                        as *const core::ffi::c_char,
                    4626 as u32,
                    (::core::mem::transmute::<
                        [u8; 41],
                        [core::ffi::c_char; 41],
                    >(*b"inter_mode_search_order_independent_skip\0"))
                        .as_ptr(),
                );
            } else {
            };
            let num_ref_frame_pair_match_thresh: i32 = thresholds
                [((*sf).inter_sf.prune_nearmv_using_neighbors as i32 - 1) as usize]
                [qindex_sub_range as usize];
            if cfg!(debug_assertions) as i32 != 0
                && !(num_ref_frame_pair_match_thresh <= 2 && num_ref_frame_pair_match_thresh >= 0)
            {
                crate::platform::ferrisma_assert_fail(
                    b"num_ref_frame_pair_match_thresh <= 2 && num_ref_frame_pair_match_thresh >= 0\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                        as *const core::ffi::c_char,
                    4632 as u32,
                    (::core::mem::transmute::<
                        [u8; 41],
                        [core::ffi::c_char; 41],
                    >(*b"inter_mode_search_order_independent_skip\0"))
                        .as_ptr(),
                );
            } else {
            };
            let mut num_ref_frame_pair_match: i32 = 0;
            num_ref_frame_pair_match = match_ref_frame_pair((*xd).left_mbmi, ref_frame);
            num_ref_frame_pair_match += match_ref_frame_pair((*xd).above_mbmi, ref_frame);
            if num_ref_frame_pair_match < num_ref_frame_pair_match_thresh {
                return 1;
            }
        }
    }
    let mut skip_motion_mode: i32 = 0;
    if (*mbmi).partition as i32 != PARTITION_NONE as i32 {
        if cfg!(debug_assertions) as i32 != 0 && !(ref_type > NONE_FRAME as i32) {
            crate::platform::ferrisma_assert_fail(
                b"ref_type > NONE_FRAME\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                4646 as u32,
                (::core::mem::transmute::<[u8; 41], [core::ffi::c_char; 41]>(
                    *b"inter_mode_search_order_independent_skip\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let mut skip_ref: i32 = skip_ref_frame_mask & 1 << ref_type;
        if ref_type <= ALTREF_FRAME as i32 && skip_ref != 0 {
            if is_ref_frame_used_by_compound_ref(ref_type, skip_ref_frame_mask) != 0 {
                skip_motion_mode = 1;
                skip_ref = 0;
            }
        }
        if is_ref_frame_used_in_cache(ref_type as MV_REFERENCE_FRAME, (*x).mb_mode_cache) != 0 {
            skip_ref = 0;
            skip_motion_mode = (ref_type <= ALTREF_FRAME as i32
                && (*(*x).mb_mode_cache).ref_frame[1] as i32 > INTRA_FRAME as i32)
                as i32;
        }
        if skip_ref != 0 {
            return 1;
        }
    }
    if *ref_frame.offset(0) as i32 == INTRA_FRAME as i32 {
        if mode as i32 != DC_PRED as i32 {
            let skip_intra_var_thresh: u32 = 64 as u32;
            if (*sf).rt_sf.mode_search_skip_flags & FLAG_SKIP_INTRA_LOWVAR as i32 as u32 != 0
                && (*x).source_variance < skip_intra_var_thresh
            {
                return 1;
            }
        }
    }
    if skip_motion_mode != 0 {
        return 2;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn init_mbmi(
    mbmi: *mut MB_MODE_INFO,
    curr_mode: PREDICTION_MODE,
    ref_frames: *const MV_REFERENCE_FRAME,
    cm: *const AV1_COMMON,
) {
    let pmi: *mut PALETTE_MODE_INFO = &raw mut (*mbmi).palette_mode_info;
    (*mbmi).set_ref_mv_idx(0 as u8 as u8);
    (*mbmi).mode = curr_mode;
    (*mbmi).uv_mode = UV_DC_PRED as i32 as UV_PREDICTION_MODE;
    (*mbmi).ref_frame[0] = *ref_frames.offset(0);
    (*mbmi).ref_frame[1] = *ref_frames.offset(1);
    (*pmi).palette_size[0] = 0 as u8;
    (*pmi).palette_size[1] = 0 as u8;
    (*mbmi).filter_intra_mode_info.use_filter_intra = 0 as u8;
    (*mbmi).mv[1].as_int = 0 as u32;
    (*mbmi).mv[0].as_int = (*mbmi).mv[1].as_int;
    (*mbmi).motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    (*mbmi).interintra_mode = (II_DC_PRED as i32 - 1) as INTERINTRA_MODE;
    set_default_interp_filters(mbmi, (*cm).features.interp_filter);
}
#[inline]
unsafe extern "C-unwind" fn collect_single_states(
    x: *mut MACROBLOCK,
    search_state: *mut InterModeSearchState,
    mbmi: *const MB_MODE_INFO,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let ref_frame: MV_REFERENCE_FRAME = (*mbmi).ref_frame[0];
    let this_mode: PREDICTION_MODE = (*mbmi).mode;
    let dir: i32 = if ref_frame as i32 <= GOLDEN_FRAME as i32 {
        0
    } else {
        1
    };
    let mode_offset: i32 = this_mode as i32 - NEARESTMV as i32 as i32;
    let ref_set: i32 = get_drl_refmv_count(x, ((*mbmi).ref_frame).as_ptr(), this_mode) as i32;
    let mut simple_rd: i64 = (*search_state).simple_rd[this_mode as usize][0][ref_frame as usize];
    let mut ref_mv_idx: i32 = 1;
    while ref_mv_idx < ref_set {
        let rd: i64 =
            (*search_state).simple_rd[this_mode as usize][ref_mv_idx as usize][ref_frame as usize];
        if rd < simple_rd {
            simple_rd = rd;
        }
        ref_mv_idx += 1;
    }
    let this_state_s: SingleInterModeState = {
        let init = SingleInterModeState {
            rd: simple_rd,
            ref_frame: ref_frame,
            valid: 1,
        };
        init
    };
    let state_s: *mut SingleInterModeState =
        ((*search_state).single_state[dir as usize][mode_offset as usize]).as_mut_ptr();
    i = (*search_state).single_state_cnt[dir as usize][mode_offset as usize];
    j = i;
    while j > 0 && (*state_s.offset((j - 1) as isize)).rd > this_state_s.rd {
        *state_s.offset(j as isize) = *state_s.offset((j - 1) as isize);
        j -= 1;
    }
    *state_s.offset(j as isize) = this_state_s;
    (*search_state).single_state_cnt[dir as usize][mode_offset as usize] += 1;
    let mut modelled_rd: i64 =
        (*search_state).modelled_rd[this_mode as usize][0][ref_frame as usize];
    let mut ref_mv_idx_0: i32 = 1;
    while ref_mv_idx_0 < ref_set {
        let rd_0: i64 = (*search_state).modelled_rd[this_mode as usize][ref_mv_idx_0 as usize]
            [ref_frame as usize];
        if rd_0 < modelled_rd {
            modelled_rd = rd_0;
        }
        ref_mv_idx_0 += 1;
    }
    let this_state_m: SingleInterModeState = {
        let init = SingleInterModeState {
            rd: modelled_rd,
            ref_frame: ref_frame,
            valid: 1,
        };
        init
    };
    let state_m: *mut SingleInterModeState =
        ((*search_state).single_state_modelled[dir as usize][mode_offset as usize]).as_mut_ptr();
    i = (*search_state).single_state_modelled_cnt[dir as usize][mode_offset as usize];
    j = i;
    while j > 0 && (*state_m.offset((j - 1) as isize)).rd > this_state_m.rd {
        *state_m.offset(j as isize) = *state_m.offset((j - 1) as isize);
        j -= 1;
    }
    *state_m.offset(j as isize) = this_state_m;
    (*search_state).single_state_modelled_cnt[dir as usize][mode_offset as usize] += 1;
}
#[inline]
unsafe extern "C-unwind" fn analyze_single_states(
    cpi: *const AV1_COMP,
    search_state: *mut InterModeSearchState,
) {
    let prune_level: i32 = (*cpi).sf.inter_sf.prune_comp_search_by_single_result;
    if cfg!(debug_assertions) as i32 != 0 && !(prune_level >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"prune_level >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            4758 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"analyze_single_states\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut dir: i32 = 0;
    let mut mode: i32 = 0;
    dir = 0;
    while dir < 2 {
        let mut best_rd: i64 = 0;
        let mut state: *mut [SingleInterModeState; 4] = 0 as *mut [SingleInterModeState; 4];
        let prune_factor: i32 = if prune_level >= 2 { 6 } else { 5 };
        state = ((*search_state).single_state[dir as usize]).as_mut_ptr()
            as *mut [SingleInterModeState; 4];
        best_rd = if (*state.offset((NEWMV as i32 - NEARESTMV as i32) as isize))[0].rd
            < (*state.offset((GLOBALMV as i32 - NEARESTMV as i32) as isize))[0].rd
        {
            (*state.offset((NEWMV as i32 - NEARESTMV as i32) as isize))[0].rd
        } else {
            (*state.offset((GLOBALMV as i32 - NEARESTMV as i32) as isize))[0].rd
        };
        mode = 0;
        while mode < SINGLE_INTER_MODE_NUM as i32 {
            i = 1;
            while i < (*search_state).single_state_cnt[dir as usize][mode as usize] {
                if (*state.offset(mode as isize))[i as usize].rd != i64::MAX as i64
                    && ((*state.offset(mode as isize))[i as usize].rd >> 3) * prune_factor as i64
                        > best_rd
                {
                    (*state.offset(mode as isize))[i as usize].valid = 0;
                }
                i += 1;
            }
            mode += 1;
        }
        state = ((*search_state).single_state_modelled[dir as usize]).as_mut_ptr()
            as *mut [SingleInterModeState; 4];
        best_rd = if (*state.offset((NEWMV as i32 - NEARESTMV as i32) as isize))[0].rd
            < (*state.offset((GLOBALMV as i32 - NEARESTMV as i32) as isize))[0].rd
        {
            (*state.offset((NEWMV as i32 - NEARESTMV as i32) as isize))[0].rd
        } else {
            (*state.offset((GLOBALMV as i32 - NEARESTMV as i32) as isize))[0].rd
        };
        mode = 0;
        while mode < SINGLE_INTER_MODE_NUM as i32 {
            i = 1;
            while i < (*search_state).single_state_modelled_cnt[dir as usize][mode as usize] {
                if (*state.offset(mode as isize))[i as usize].rd != i64::MAX as i64
                    && ((*state.offset(mode as isize))[i as usize].rd >> 3) * prune_factor as i64
                        > best_rd
                {
                    (*state.offset(mode as isize))[i as usize].valid = 0;
                }
                i += 1;
            }
            mode += 1;
        }
        dir += 1;
    }
    dir = 0;
    while dir < 2 {
        mode = 0;
        while mode < SINGLE_INTER_MODE_NUM as i32 {
            let state_cnt_s: i32 = (*search_state).single_state_cnt[dir as usize][mode as usize];
            let state_cnt_m: i32 =
                (*search_state).single_state_modelled_cnt[dir as usize][mode as usize];
            let state_s: *mut SingleInterModeState =
                ((*search_state).single_state[dir as usize][mode as usize]).as_mut_ptr();
            let state_m: *mut SingleInterModeState =
                ((*search_state).single_state_modelled[dir as usize][mode as usize]).as_mut_ptr();
            let mut count: i32 = 0;
            let max_candidates: i32 = if state_cnt_s > state_cnt_m {
                state_cnt_s
            } else {
                state_cnt_m
            };
            i = 0;
            while i < state_cnt_s {
                if (*state_s.offset(i as isize)).rd == i64::MAX as i64 {
                    break;
                }
                if (*state_s.offset(i as isize)).valid != 0 {
                    let fresh6 = count;
                    count = count + 1;
                    (*search_state).single_rd_order[dir as usize][mode as usize][fresh6 as usize] =
                        (*state_s.offset(i as isize)).ref_frame;
                }
                i += 1;
            }
            if !(count >= max_candidates) {
                i = 0;
                while i < state_cnt_m && count < max_candidates {
                    if (*state_m.offset(i as isize)).rd == i64::MAX as i64 {
                        break;
                    }
                    if !((*state_m.offset(i as isize)).valid == 0) {
                        let ref_frame: i32 = (*state_m.offset(i as isize)).ref_frame as i32;
                        let mut match_0: i32 = 0;
                        j = 0;
                        while j < count {
                            if (*search_state).single_rd_order[dir as usize][mode as usize]
                                [j as usize] as i32
                                == ref_frame
                            {
                                match_0 = 1;
                                break;
                            } else {
                                j += 1;
                            }
                        }
                        if !(match_0 != 0) {
                            let mut valid: i32 = 1;
                            j = 0;
                            while j < state_cnt_s {
                                if ref_frame == (*state_s.offset(j as isize)).ref_frame as i32 {
                                    valid = (*state_s.offset(j as isize)).valid;
                                    break;
                                } else {
                                    j += 1;
                                }
                            }
                            if valid != 0 {
                                let fresh7 = count;
                                count = count + 1;
                                (*search_state).single_rd_order[dir as usize][mode as usize]
                                    [fresh7 as usize] = ref_frame as MV_REFERENCE_FRAME;
                            }
                        }
                    }
                    i += 1;
                }
            }
            mode += 1;
        }
        dir += 1;
    }
}
unsafe extern "C-unwind" fn compound_skip_get_candidates(
    cpi: *const AV1_COMP,
    search_state: *const InterModeSearchState,
    dir: i32,
    mode: PREDICTION_MODE,
) -> i32 {
    let mode_offset: i32 = mode as i32 - NEARESTMV as i32 as i32;
    let state: *const SingleInterModeState =
        ((*search_state).single_state[dir as usize][mode_offset as usize]).as_ptr();
    let state_modelled: *const SingleInterModeState =
        ((*search_state).single_state_modelled[dir as usize][mode_offset as usize]).as_ptr();
    let mut max_candidates: i32 = 0;
    let mut i: i32 = 0;
    while i < FWD_REFS as i32 {
        if (*search_state).single_rd_order[dir as usize][mode_offset as usize][i as usize] as i32
            == NONE_FRAME as i32
        {
            break;
        }
        max_candidates += 1;
        i += 1;
    }
    let mut candidates: i32 = max_candidates;
    if (*cpi).sf.inter_sf.prune_comp_search_by_single_result >= 2 {
        candidates = if 2 < max_candidates {
            2
        } else {
            max_candidates
        };
    }
    if (*cpi).sf.inter_sf.prune_comp_search_by_single_result >= 3 {
        if (*state.offset(0)).rd != i64::MAX as i64
            && (*state_modelled.offset(0)).rd != i64::MAX as i64
            && (*state.offset(0)).ref_frame as i32 == (*state_modelled.offset(0)).ref_frame as i32
        {
            candidates = 1;
        }
        if mode as i32 == NEARMV as i32 || mode as i32 == GLOBALMV as i32 {
            candidates = 1;
        }
    }
    if (*cpi).sf.inter_sf.prune_comp_search_by_single_result >= 4 {
        candidates = if 1 < candidates { 1 } else { candidates };
    }
    return candidates;
}
#[inline(always)]
unsafe extern "C-unwind" fn compound_skip_by_single_states(
    cpi: *const AV1_COMP,
    search_state: *const InterModeSearchState,
    this_mode: PREDICTION_MODE,
    ref_frame: MV_REFERENCE_FRAME,
    second_ref_frame: MV_REFERENCE_FRAME,
    x: *const MACROBLOCK,
) -> i32 {
    let refs: [MV_REFERENCE_FRAME; 2] = [ref_frame, second_ref_frame];
    let mode: [i32; 2] = [
        compound_ref0_mode(this_mode) as i32,
        compound_ref1_mode(this_mode) as i32,
    ];
    let mode_offset: [i32; 2] = [mode[0] - NEARESTMV as i32, mode[1] - NEARESTMV as i32];
    let mode_dir: [i32; 2] = [
        if refs[0] as i32 <= GOLDEN_FRAME as i32 {
            0
        } else {
            1
        },
        if refs[1] as i32 <= GOLDEN_FRAME as i32 {
            0
        } else {
            1
        },
    ];
    let mut ref_searched: [i32; 2] = [0, 0];
    let mut ref_mv_match: [i32; 2] = [1, 1];
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    i = 0;
    while i < 2 {
        let state: *const SingleInterModeState = ((*search_state).single_state
            [mode_dir[i as usize] as usize][mode_offset[i as usize] as usize])
            .as_ptr();
        let state_cnt: i32 = (*search_state).single_state_cnt[mode_dir[i as usize] as usize]
            [mode_offset[i as usize] as usize];
        j = 0;
        while j < state_cnt {
            if (*state.offset(j as isize)).ref_frame as i32 == refs[i as usize] as i32 {
                ref_searched[i as usize] = 1;
                break;
            } else {
                j += 1;
            }
        }
        i += 1;
    }
    let ref_set: i32 = get_drl_refmv_count(x, refs.as_ptr(), this_mode) as i32;
    i = 0;
    while i < 2 {
        if !(ref_searched[i as usize] == 0
            || mode[i as usize] != NEARESTMV as i32 && mode[i as usize] != NEARMV as i32)
        {
            let single_refs: [MV_REFERENCE_FRAME; 2] =
                [refs[i as usize], NONE_FRAME as i32 as MV_REFERENCE_FRAME];
            let mut ref_mv_idx: i32 = 0;
            while ref_mv_idx < ref_set {
                let mut single_mv: int_mv = int_mv { as_int: 0 };
                let mut comp_mv: int_mv = int_mv { as_int: 0 };
                get_this_mv(
                    &raw mut single_mv,
                    mode[i as usize] as PREDICTION_MODE,
                    0,
                    ref_mv_idx,
                    0,
                    single_refs.as_ptr(),
                    &(*x).mbmi_ext,
                );
                get_this_mv(
                    &raw mut comp_mv,
                    this_mode,
                    i,
                    ref_mv_idx,
                    0,
                    refs.as_ptr(),
                    &(*x).mbmi_ext,
                );
                if single_mv.as_int != comp_mv.as_int {
                    ref_mv_match[i as usize] = 0;
                    break;
                } else {
                    ref_mv_idx += 1;
                }
            }
        }
        i += 1;
    }
    i = 0;
    while i < 2 {
        if !(ref_searched[i as usize] == 0 || ref_mv_match[i as usize] == 0) {
            let candidates: i32 = compound_skip_get_candidates(
                cpi,
                search_state,
                mode_dir[i as usize],
                mode[i as usize] as PREDICTION_MODE,
            ) as i32;
            let ref_order: *const MV_REFERENCE_FRAME = ((*search_state).single_rd_order
                [mode_dir[i as usize] as usize][mode_offset[i as usize] as usize])
                .as_ptr();
            let mut match_0: i32 = 0;
            j = 0;
            while j < candidates {
                if refs[i as usize] as i32 == *ref_order.offset(j as isize) as i32 {
                    match_0 = 1;
                    break;
                } else {
                    j += 1;
                }
            }
            if match_0 == 0 {
                return 1;
            }
        }
        i += 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn match_ref_frame(
    mbmi: *const MB_MODE_INFO,
    ref_frames: *const MV_REFERENCE_FRAME,
    is_ref_match: *mut i32,
) {
    if is_inter_block(mbmi) != 0 {
        *is_ref_match.offset(0) |=
            (*ref_frames.offset(0) as i32 == (*mbmi).ref_frame[0] as i32) as i32;
        *is_ref_match.offset(1) |=
            (*ref_frames.offset(1) as i32 == (*mbmi).ref_frame[0] as i32) as i32;
        if has_second_ref(mbmi) != 0 {
            *is_ref_match.offset(0) |=
                (*ref_frames.offset(0) as i32 == (*mbmi).ref_frame[1] as i32) as i32;
            *is_ref_match.offset(1) |=
                (*ref_frames.offset(1) as i32 == (*mbmi).ref_frame[1] as i32) as i32;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn compound_skip_using_neighbor_refs(
    xd: *mut MACROBLOCKD,
    this_mode: PREDICTION_MODE,
    ref_frames: *const MV_REFERENCE_FRAME,
    prune_ext_comp_using_neighbors: i32,
) -> i32 {
    if this_mode as i32 == NEAREST_NEARESTMV as i32
        || this_mode as i32 == NEAR_NEARMV as i32
        || this_mode as i32 == NEW_NEWMV as i32
        || this_mode as i32 == GLOBAL_GLOBALMV as i32
    {
        return 0;
    }
    if prune_ext_comp_using_neighbors >= 3 {
        return 1;
    }
    let mut is_ref_match: [i32; 2] = [0; 2];
    if (*xd).left_available {
        match_ref_frame((*xd).left_mbmi, ref_frames, is_ref_match.as_mut_ptr());
    }
    if (*xd).up_available {
        match_ref_frame((*xd).above_mbmi, ref_frames, is_ref_match.as_mut_ptr());
    }
    let track_ref_match: i32 = is_ref_match[0] + is_ref_match[1];
    if track_ref_match >= prune_ext_comp_using_neighbors {
        return 0;
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn update_best_single_mode(
    search_state: *mut InterModeSearchState,
    this_mode: PREDICTION_MODE,
    ref_frame: MV_REFERENCE_FRAME,
    this_rd: i64,
) {
    if this_rd < (*search_state).best_single_rd[ref_frame as usize] {
        (*search_state).best_single_rd[ref_frame as usize] = this_rd;
        (*search_state).best_single_mode[ref_frame as usize] = this_mode;
    }
}
#[inline]
unsafe extern "C-unwind" fn skip_compound_using_best_single_mode_ref(
    this_mode: PREDICTION_MODE,
    ref_frames: *const MV_REFERENCE_FRAME,
    best_single_mode: *const PREDICTION_MODE,
    prune_comp_using_best_single_mode_ref: i32,
) -> i32 {
    if this_mode as i32 == NEAREST_NEARESTMV as i32
        || this_mode as i32 == NEAR_NEARMV as i32
        || this_mode as i32 == NEW_NEWMV as i32
        || this_mode as i32 == GLOBAL_GLOBALMV as i32
    {
        return 0;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(this_mode as i32 >= NEAREST_NEWMV as i32 && this_mode as i32 <= NEW_NEARMV as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"this_mode >= NEAREST_NEWMV && this_mode <= NEW_NEARMV\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            5007 as u32,
            (::core::mem::transmute::<[u8; 41], [core::ffi::c_char; 41]>(
                *b"skip_compound_using_best_single_mode_ref\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let comp_mode_ref0: PREDICTION_MODE = compound_ref0_mode(this_mode) as PREDICTION_MODE;
    let newmv_dir: i32 = (comp_mode_ref0 as i32 != NEWMV as i32) as i32;
    let single_mode: PREDICTION_MODE =
        *best_single_mode.offset(*ref_frames.offset(newmv_dir as isize) as isize);
    if single_mode as i32 == NEWMV as i32 {
        return 0;
    }
    if prune_comp_using_best_single_mode_ref == 1 {
        if single_mode as i32 == MB_MODE_COUNT as i32 {
            return 0;
        }
    }
    return 1;
}
unsafe extern "C-unwind" fn compare_int64(
    a: *const core::ffi::c_void,
    b: *const core::ffi::c_void,
) -> i32 {
    let a64: i64 = *(a as *mut i64);
    let b64: i64 = *(b as *mut i64);
    if a64 < b64 {
        return -1;
    } else if a64 == b64 {
        return 0;
    } else {
        return 1;
    };
}
#[inline]
unsafe extern "C-unwind" fn update_search_state(
    cpi: *const AV1_COMP,
    search_state: *mut InterModeSearchState,
    best_rd_stats_dst: *mut RD_STATS,
    ctx: *mut PICK_MODE_CONTEXT,
    new_best_rd_stats: *const RD_STATS,
    new_best_rd_stats_y: *const RD_STATS,
    new_best_rd_stats_uv: *const RD_STATS,
    new_best_mode: THR_MODES,
    x: *const MACROBLOCK,
    txfm_search_done: i32,
) {
    let xd: *const MACROBLOCKD = &(*x).e_mbd;
    let mbmi: *const MB_MODE_INFO = *((*xd).mi).offset(0);
    let skip_ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
    let skip_txfm: i32 = ((*mbmi).skip_txfm as i32 != 0
        && is_mode_intra(av1_mode_defs[new_best_mode as usize].mode) == 0)
        as i32;
    (*search_state).best_rd = (*new_best_rd_stats).rdcost;
    (*search_state).best_mode_index = new_best_mode;
    *best_rd_stats_dst = *new_best_rd_stats;
    (*search_state).best_mbmode = *mbmi;
    (*search_state).best_skip2 = skip_txfm;
    (*search_state).best_mode_skippable = (*new_best_rd_stats).skip_txfm as i32;
    if txfm_search_done != 0 {
        let skip_rate: i32 = (*x).mode_costs.skip_txfm_cost[skip_ctx as usize]
            [((*new_best_rd_stats).skip_txfm as i32 != 0 || skip_txfm != 0) as i32 as usize];
        let scaled_skip_rate: i32 = increase_motion_mode_rate(cpi, mbmi, skip_rate as i32) as i32;
        (*search_state).best_rate_y =
            ((*new_best_rd_stats_y).rate as i32 + scaled_skip_rate) as i32;
        (*search_state).best_rate_uv = (*new_best_rd_stats_uv).rate;
    }
    (*search_state).best_y_rdcost = *new_best_rd_stats_y;
    memcpy(
        (*ctx).tx_type_map as *mut core::ffi::c_void,
        (*xd).tx_type_map as *const core::ffi::c_void,
        ((*ctx).num_4x4_blk as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
}
#[inline]
unsafe extern "C-unwind" fn find_top_ref(ref_frame_rd: *mut i64) {
    if cfg!(debug_assertions) as i32 != 0
        && !(*ref_frame_rd.offset(0) == 9223372036854775807 as i64)
    {
        crate::platform::ferrisma_assert_fail(
            b"ref_frame_rd[0] == INT64_MAX\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            5080 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"find_top_ref\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut ref_copy: [i64; 7] = [0; 7];
    memcpy(
        ref_copy.as_mut_ptr() as *mut core::ffi::c_void,
        ref_frame_rd.offset(1) as *const core::ffi::c_void,
        (::core::mem::size_of::<i64>() as usize).wrapping_mul((REF_FRAMES as i32 - 1) as usize),
    );
    qsort(
        ref_copy.as_mut_ptr() as *mut core::ffi::c_void,
        (REF_FRAMES as i32 - 1) as usize,
        ::core::mem::size_of::<i64>() as usize,
        Some(compare_int64),
    );
    let mut cutoff: i64 = ref_copy[0];
    if cutoff != i64::MAX as i64 {
        if cfg!(debug_assertions) as i32 != 0 && !(cutoff < 9223372036854775807 as i64 / 200 as i64)
        {
            crate::platform::ferrisma_assert_fail(
                b"cutoff < INT64_MAX / 200\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                5089 as u32,
                (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"find_top_ref\0"))
                    .as_ptr(),
            );
        } else {
        };
        cutoff = 110 as i64 * cutoff / 100 as i64;
    }
    *ref_frame_rd.offset(0) = cutoff;
}
#[inline]
unsafe extern "C-unwind" fn in_single_ref_cutoff(
    ref_frame_rd: *mut i64,
    frame1: MV_REFERENCE_FRAME,
    frame2: MV_REFERENCE_FRAME,
) -> bool {
    if cfg!(debug_assertions) as i32 != 0 && !(frame2 as i32 > 0) {
        crate::platform::ferrisma_assert_fail(
            b"frame2 > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            5099 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"in_single_ref_cutoff\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return *ref_frame_rd.offset(frame1 as isize) <= *ref_frame_rd.offset(0)
        || *ref_frame_rd.offset(frame2 as isize) <= *ref_frame_rd.offset(0);
}
#[inline]
unsafe extern "C-unwind" fn evaluate_motion_mode_for_winner_candidates(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rd_cost: *mut RD_STATS,
    args: *mut HandleInterModeArgs,
    tile_data: *mut TileDataEnc,
    ctx: *mut PICK_MODE_CONTEXT,
    yv12_mb: *mut [buf_2d; 3],
    best_motion_mode_cands: *const motion_mode_best_st_candidate,
    do_tx_search: i32,
    bsize: BLOCK_SIZE,
    best_est_rd: *mut i64,
    search_state: *mut InterModeSearchState,
    yrd: *mut i64,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let inter_modes_info: *mut InterModesInfo = (*x).inter_modes_info as *mut InterModesInfo;
    let num_best_cand: i32 = (*best_motion_mode_cands).num_motion_mode_cand;
    let mut cand: i32 = 0;
    while cand < num_best_cand {
        let mut rd_stats: RD_STATS = RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        };
        let mut rd_stats_y: RD_STATS = RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        };
        let mut rd_stats_uv: RD_STATS = RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        };
        av1_init_rd_stats(&raw mut rd_stats);
        av1_init_rd_stats(&raw mut rd_stats_y);
        av1_init_rd_stats(&raw mut rd_stats_uv);
        let mut rate_mv: i32 = 0;
        rate_mv = (*best_motion_mode_cands).motion_mode_cand[cand as usize].rate_mv;
        (*args).skip_motion_mode =
            (*best_motion_mode_cands).motion_mode_cand[cand as usize].skip_motion_mode;
        *mbmi = (*best_motion_mode_cands).motion_mode_cand[cand as usize].mbmi;
        rd_stats.rate = (*best_motion_mode_cands).motion_mode_cand[cand as usize].rate2_nocoeff;
        if !(is_inter_singleref_mode((*mbmi).mode) == 0) {
            (*x).txfm_search_info.skip_txfm = 0 as u8;
            let pd: *mut macroblockd_plane = ((*xd).plane).as_mut_ptr();
            let orig_dst: BUFFER_SET = {
                let init = BUFFER_SET {
                    plane: [
                        (*pd.offset(0)).dst.buf,
                        (*pd.offset(1)).dst.buf,
                        (*pd.offset(2)).dst.buf,
                    ],
                    stride: [
                        (*pd.offset(0)).dst.stride,
                        (*pd.offset(1)).dst.stride,
                        (*pd.offset(2)).dst.stride,
                    ],
                };
                init
            };
            set_ref_ptrs(cm, xd, (*mbmi).ref_frame[0], (*mbmi).ref_frame[1]);
            (*mbmi).motion_mode = 0 as MOTION_MODE;
            let is_comp_pred: i32 = ((*mbmi).ref_frame[1] as i32 > INTRA_FRAME as i32) as i32;
            let mut i: i32 = 0;
            while i < num_planes {
                (*xd).plane[i as usize].pre[0] =
                    (*yv12_mb.offset((*mbmi).ref_frame[0] as isize))[i as usize];
                if is_comp_pred != 0 {
                    (*xd).plane[i as usize].pre[1] =
                        (*yv12_mb.offset((*mbmi).ref_frame[1] as isize))[i as usize];
                }
                i += 1;
            }
            let mut skip_rd: [i64; 2] = [
                (*search_state).best_skip_rd[0],
                (*search_state).best_skip_rd[1],
            ];
            let mut this_yrd: i64 = i64::MAX as i64;
            let ret_value: i64 = motion_mode_rd(
                cpi,
                tile_data,
                x,
                bsize,
                &raw mut rd_stats,
                &raw mut rd_stats_y,
                &raw mut rd_stats_uv,
                args,
                (*search_state).best_rd,
                skip_rd.as_mut_ptr(),
                &raw mut rate_mv,
                &orig_dst,
                best_est_rd,
                do_tx_search,
                inter_modes_info,
                1,
                &raw mut this_yrd,
            );
            if ret_value != i64::MAX as i64 {
                rd_stats.rdcost =
                    (rd_stats.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                        + rd_stats.dist * (1 << RDDIV_BITS) as i64;
                let mode_enum: THR_MODES = get_prediction_mode_idx(
                    (*mbmi).mode,
                    (*mbmi).ref_frame[0],
                    (*mbmi).ref_frame[1],
                ) as THR_MODES;
                store_winner_mode_stats(
                    cpi,
                    x,
                    mbmi,
                    &raw mut rd_stats,
                    &raw mut rd_stats_y,
                    &raw mut rd_stats_uv,
                    mode_enum,
                    0 as *mut u8,
                    bsize,
                    rd_stats.rdcost,
                    (*cpi).sf.winner_mode_sf.multi_winner_mode_type as i32,
                    do_tx_search,
                );
                if rd_stats.rdcost < (*search_state).best_rd {
                    *yrd = this_yrd;
                    update_search_state(
                        cpi,
                        search_state,
                        rd_cost,
                        ctx,
                        &raw mut rd_stats,
                        &raw mut rd_stats_y,
                        &raw mut rd_stats_uv,
                        mode_enum,
                        x,
                        do_tx_search,
                    );
                    if do_tx_search != 0 {
                        (*search_state).best_skip_rd[0] = skip_rd[0];
                    }
                }
            }
        }
        cand += 1;
    }
}
#[inline(always)]
unsafe extern "C-unwind" fn skip_inter_mode(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    ref_frame_rd: *mut i64,
    midx: i32,
    args: *mut InterModeSFArgs,
    is_low_temp_var: i32,
) -> i32 {
    let sf: *const SPEED_FEATURES = &raw mut (*cpi).sf;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mode_enum: THR_MODES = av1_default_mode_order[midx as usize];
    let mode_def: *const MODE_DEFINITION = &*core::ptr::addr_of!(av1_mode_defs)
        .cast::<MODE_DEFINITION>()
        .offset(mode_enum as isize)
        as *const MODE_DEFINITION;
    let this_mode: PREDICTION_MODE = (*mode_def).mode;
    let ref_frames: *const MV_REFERENCE_FRAME = ((*mode_def).ref_frame).as_ptr();
    let ref_frame: MV_REFERENCE_FRAME = *ref_frames.offset(0);
    let second_ref_frame: MV_REFERENCE_FRAME = *ref_frames.offset(1);
    let comp_pred: i32 = (second_ref_frame as i32 > INTRA_FRAME as i32) as i32;
    if ref_frame as i32 == INTRA_FRAME as i32 {
        return 1;
    }
    let update_type: FRAME_UPDATE_TYPE = get_frame_update_type(
        &raw mut (*(*cpi).ppi).gf_group,
        (*cpi).gf_frame_index as i32,
    ) as FRAME_UPDATE_TYPE;
    if (*sf).inter_sf.skip_arf_compound != 0
        && update_type as i32 == ARF_UPDATE as i32
        && comp_pred != 0
    {
        return 1;
    }
    if is_low_temp_var != 0
        && comp_pred == 0
        && ref_frame as i32 != LAST_FRAME as i32
        && this_mode as i32 != NEARESTMV as i32
    {
        return 1;
    }
    if inter_mode_compatible_skip(cpi, x, bsize, this_mode, ref_frames) != 0 {
        return 1;
    }
    let ret: i32 = inter_mode_search_order_independent_skip(
        cpi,
        x,
        (*args).mode_skip_mask,
        (*args).search_state,
        (*args).skip_ref_frame_mask,
        this_mode,
        ((*mode_def).ref_frame).as_ptr(),
    ) as i32;
    if ret == 1 {
        return 1;
    }
    *(*args).skip_motion_mode = (ret == 2) as i32;
    if (*sf).interp_sf.skip_interp_filter_search == 0
        && (*sf).inter_sf.prune_comp_search_by_single_result > 0
        && comp_pred != 0
        && (*args).reach_first_comp_mode == 0
    {
        analyze_single_states(cpi, (*args).search_state);
        (*args).reach_first_comp_mode = 1;
    }
    let mul_fact: i32 = if (*(*args).search_state).best_mode_skippable != 0 {
        (*args).mode_thresh_mul_fact
    } else {
        1 << MODE_THRESH_QBITS
    };
    let mode_threshold: i64 = (*(*args).search_state).mode_threshold[mode_enum as usize]
        * mul_fact as i64
        >> MODE_THRESH_QBITS;
    if (*(*args).search_state).best_rd < mode_threshold {
        return 1;
    }
    if (*sf).interp_sf.skip_interp_filter_search == 0
        && (*sf).inter_sf.prune_comp_search_by_single_result > 0
        && comp_pred != 0
    {
        if compound_skip_by_single_states(
            cpi,
            (*args).search_state,
            this_mode,
            ref_frame,
            second_ref_frame,
            x,
        ) != 0
        {
            return 1;
        }
    }
    if (*sf).inter_sf.prune_compound_using_single_ref != 0 && comp_pred != 0 {
        if (*args).prune_cpd_using_sr_stats_ready == 0
            && (*args).num_single_modes_processed == NUM_SINGLE_REF_MODES as i32
        {
            find_top_ref(ref_frame_rd as *mut i64);
            (*args).prune_cpd_using_sr_stats_ready = 1;
        }
        if (*args).prune_cpd_using_sr_stats_ready != 0
            && !in_single_ref_cutoff(ref_frame_rd as *mut i64, ref_frame, second_ref_frame)
        {
            return 1;
        }
    }
    if (*sf).inter_sf.skip_ext_comp_nearmv_mode != 0
        && (this_mode as i32 == NEW_NEARMV as i32 || this_mode as i32 == NEAR_NEWMV as i32)
    {
        return 1;
    }
    if (*sf).inter_sf.prune_ext_comp_using_neighbors != 0 && comp_pred != 0 {
        if compound_skip_using_neighbor_refs(
            xd,
            this_mode,
            ref_frames,
            (*sf).inter_sf.prune_ext_comp_using_neighbors,
        ) != 0
        {
            return 1;
        }
    }
    if (*sf).inter_sf.prune_comp_using_best_single_mode_ref != 0 && comp_pred != 0 {
        if skip_compound_using_best_single_mode_ref(
            this_mode,
            ref_frames,
            ((*(*args).search_state).best_single_mode).as_mut_ptr(),
            (*sf).inter_sf.prune_comp_using_best_single_mode_ref,
        ) != 0
        {
            return 1;
        }
    }
    if (*sf).inter_sf.prune_nearest_near_mv_using_refmv_weight != 0 && comp_pred == 0 {
        let ref_frame_type: i8 = av1_ref_frame_type(ref_frames) as i8;
        if skip_nearest_near_mv_using_refmv_weight(
            x,
            this_mode,
            ref_frame_type,
            (*(*args).search_state).best_mbmode.mode,
        ) != 0
        {
            if cfg!(debug_assertions) as i32 != 0
                && is_inter_mode((*(*args).search_state).best_mbmode.mode) == 0
            {
                crate::platform::ferrisma_assert_fail(
                    b"is_inter_mode(args->search_state->best_mbmode.mode)\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                    5314 as u32,
                    (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                        *b"skip_inter_mode\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return 1;
        }
    }
    if (*sf).rt_sf.prune_inter_modes_with_golden_ref != 0
        && ref_frame as i32 == GOLDEN_FRAME as i32
        && comp_pred == 0
    {
        let subgop_size: i32 = if (*(*cpi).ppi).gf_group.size < 16 {
            (*(*cpi).ppi).gf_group.size
        } else {
            16
        };
        if (*cpi).rc.frames_since_golden > subgop_size >> 2
            && (*(*args).search_state).best_mbmode.ref_frame[0] as i32 != GOLDEN_FRAME as i32
        {
            if bsize as i32 > BLOCK_16X16 as i32 && this_mode as i32 == NEWMV as i32
                || this_mode as i32 == NEARMV as i32
            {
                return 1;
            }
        }
    }
    return 0;
}
unsafe extern "C-unwind" fn record_best_compound(
    reference_mode: REFERENCE_MODE,
    rd_stats: *mut RD_STATS,
    comp_pred: i32,
    rdmult: i32,
    search_state: *mut InterModeSearchState,
    compmode_cost: i32,
) {
    let mut single_rd: i64 = 0;
    let mut hybrid_rd: i64 = 0;
    let mut single_rate: i64 = 0;
    let mut hybrid_rate: i64 = 0;
    if reference_mode as i32 == REFERENCE_MODE_SELECT as i32 {
        single_rate = ((*rd_stats).rate - compmode_cost) as i64;
        hybrid_rate = (*rd_stats).rate as i64;
    } else {
        single_rate = (*rd_stats).rate as i64;
        hybrid_rate = ((*rd_stats).rate + compmode_cost) as i64;
    }
    single_rd = (single_rate * rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + (*rd_stats).dist * (1 << RDDIV_BITS) as i64;
    hybrid_rd = (hybrid_rate * rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + (*rd_stats).dist * (1 << RDDIV_BITS) as i64;
    if comp_pred == 0 {
        if single_rd < (*search_state).best_pred_rd[SINGLE_REFERENCE as i32 as usize] {
            (*search_state).best_pred_rd[SINGLE_REFERENCE as i32 as usize] = single_rd;
        }
    } else if single_rd < (*search_state).best_pred_rd[COMPOUND_REFERENCE as i32 as usize] {
        (*search_state).best_pred_rd[COMPOUND_REFERENCE as i32 as usize] = single_rd;
    }
    if hybrid_rd < (*search_state).best_pred_rd[REFERENCE_MODE_SELECT as i32 as usize] {
        (*search_state).best_pred_rd[REFERENCE_MODE_SELECT as i32 as usize] = hybrid_rd;
    }
}
unsafe extern "C-unwind" fn tx_search_best_inter_candidates(
    cpi: *mut AV1_COMP,
    tile_data: *mut TileDataEnc,
    x: *mut MACROBLOCK,
    best_rd_so_far: i64,
    bsize: BLOCK_SIZE,
    yv12_mb: *mut [buf_2d; 3],
    mi_row: i32,
    mi_col: i32,
    search_state: *mut InterModeSearchState,
    rd_cost: *mut RD_STATS,
    ctx: *mut PICK_MODE_CONTEXT,
    yrd: *mut i64,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let txfm_info: *mut TxfmSearchInfo = &raw mut (*x).txfm_search_info;
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let skip_ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let inter_modes_info: *mut InterModesInfo = (*x).inter_modes_info as *mut InterModesInfo;
    inter_modes_info_sort(
        inter_modes_info,
        ((*inter_modes_info).rd_idx_pair_arr).as_mut_ptr(),
    );
    (*search_state).best_rd = best_rd_so_far;
    (*search_state).best_mode_index = THR_INVALID as i32 as THR_MODES;
    (*x).winner_mode_count = 0;
    store_winner_mode_stats(
        cpi,
        x,
        mbmi,
        0 as *mut RD_STATS,
        0 as *mut RD_STATS,
        0 as *mut RD_STATS,
        THR_INVALID as i32 as THR_MODES,
        0 as *mut u8,
        bsize,
        best_rd_so_far,
        (*cpi).sf.winner_mode_sf.multi_winner_mode_type as i32,
        0,
    );
    (*inter_modes_info).num =
        if (*inter_modes_info).num < (*cpi).sf.rt_sf.num_inter_modes_for_tx_search {
            (*inter_modes_info).num
        } else {
            (*cpi).sf.rt_sf.num_inter_modes_for_tx_search
        };
    let top_est_rd: i64 = if (*inter_modes_info).num > 0 {
        (*inter_modes_info).est_rd_arr[(*inter_modes_info).rd_idx_pair_arr[0].idx as usize]
    } else {
        i64::MAX as i64
    };
    *yrd = i64::MAX as i64;
    let mut best_rd_in_this_partition: i64 = i64::MAX as i64;
    let mut num_inter_mode_cands: i32 = (*inter_modes_info).num;
    let mut newmv_mode_evaled: i32 = 0;
    let mut max_allowed_cands: i32 = i32::MAX;
    if (*cpi).sf.inter_sf.limit_inter_mode_cands != 0 {
        let num_allowed_cands: [i32; 5] = [i32::MAX, 10, 9, 6, 2];
        if cfg!(debug_assertions) as i32 != 0 && !((*cpi).sf.inter_sf.limit_inter_mode_cands <= 4) {
            crate::platform::ferrisma_assert_fail(
                b"cpi->sf.inter_sf.limit_inter_mode_cands <= 4\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                5404 as u32,
                (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                    *b"tx_search_best_inter_candidates\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        max_allowed_cands = num_allowed_cands[(*cpi).sf.inter_sf.limit_inter_mode_cands as usize];
    }
    let mut num_mode_thresh: i32 = i32::MAX;
    if (*cpi).sf.inter_sf.limit_txfm_eval_per_mode != 0 {
        let num_mode_thresh_ary: [i32; 4] = [i32::MAX, 4, 3, 0];
        if cfg!(debug_assertions) as i32 != 0 && !((*cpi).sf.inter_sf.limit_txfm_eval_per_mode <= 3)
        {
            crate::platform::ferrisma_assert_fail(
                b"cpi->sf.inter_sf.limit_txfm_eval_per_mode <= 3\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                5414 as u32,
                (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                    *b"tx_search_best_inter_candidates\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        num_mode_thresh = num_mode_thresh_ary[(*cpi).sf.inter_sf.limit_txfm_eval_per_mode as usize];
    }
    let mut num_tx_cands: i32 = 0;
    let mut num_tx_search_modes: [i32; 12] = [0; 12];
    let mut current_block_57: u64;
    let mut j: i32 = 0;
    while j < num_inter_mode_cands {
        let data_idx: i32 = (*inter_modes_info).rd_idx_pair_arr[j as usize].idx;
        *mbmi = (*inter_modes_info).mbmi_arr[data_idx as usize];
        let prediction_mode: PREDICTION_MODE = (*mbmi).mode;
        let curr_est_rd: i64 = (*inter_modes_info).est_rd_arr[data_idx as usize];
        if curr_est_rd as f64 * 0.80f64 > top_est_rd as f64 {
            break;
        }
        if num_tx_cands > num_mode_thresh {
            if prediction_mode as i32 != NEARESTMV as i32
                && num_tx_search_modes[(prediction_mode as i32 - INTER_MODE_START as i32) as usize]
                    >= 1
                || prediction_mode as i32 == NEARESTMV as i32
                    && num_tx_search_modes
                        [(prediction_mode as i32 - INTER_MODE_START as i32) as usize]
                        >= 2
            {
                current_block_57 = 15;
            } else {
                current_block_57 = 16;
            }
        } else {
            current_block_57 = 16;
        }
        match current_block_57 {
            16 => {
                (*txfm_info).skip_txfm = 0 as u8;
                set_ref_ptrs(cm, xd, (*mbmi).ref_frame[0], (*mbmi).ref_frame[1]);
                let is_comp_pred: i32 = ((*mbmi).ref_frame[1] as i32 > INTRA_FRAME as i32) as i32;
                let mut i: i32 = 0;
                while i < num_planes {
                    (*xd).plane[i as usize].pre[0] =
                        (*yv12_mb.offset((*mbmi).ref_frame[0] as isize))[i as usize];
                    if is_comp_pred != 0 {
                        (*xd).plane[i as usize].pre[1] =
                            (*yv12_mb.offset((*mbmi).ref_frame[1] as isize))[i as usize];
                    }
                    i += 1;
                }
                let is_predictor_built: bool = 0 != 0;
                let mut rd_stats: RD_STATS = RD_STATS {
                    rate: 0,
                    zero_rate: 0,
                    dist: 0,
                    rdcost: 0,
                    sse: 0,
                    skip_txfm: 0,
                };
                let mut rd_stats_y: RD_STATS = RD_STATS {
                    rate: 0,
                    zero_rate: 0,
                    dist: 0,
                    rdcost: 0,
                    sse: 0,
                    skip_txfm: 0,
                };
                let mut rd_stats_uv: RD_STATS = RD_STATS {
                    rate: 0,
                    zero_rate: 0,
                    dist: 0,
                    rdcost: 0,
                    sse: 0,
                    skip_txfm: 0,
                };
                let mode_rate: i32 = (*inter_modes_info).mode_rate_arr[data_idx as usize];
                let mut skip_rd: i64 = i64::MAX as i64;
                let txfm_rd_gate_level: i32 = get_txfm_rd_gate_level(
                    (*(*cm).seq_params).enable_masked_compound as i32,
                    ((*cpi).sf.inter_sf.txfm_rd_gate_level).as_mut_ptr() as *const i32,
                    bsize,
                    TX_SEARCH_DEFAULT as i32 as TX_SEARCH_CASE,
                    0,
                ) as i32;
                if txfm_rd_gate_level != 0 {
                    let curr_sse: i64 = (*inter_modes_info).sse_arr[data_idx as usize];
                    skip_rd = (mode_rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
                        + curr_sse * (1 << RDDIV_BITS) as i64;
                    let eval_txfm: i32 = check_txfm_eval(
                        x,
                        bsize,
                        (*search_state).best_skip_rd[0],
                        skip_rd,
                        txfm_rd_gate_level,
                        0,
                    );
                    if eval_txfm == 0 {
                        current_block_57 = 15;
                    } else {
                        current_block_57 = 17;
                    }
                } else {
                    current_block_57 = 17;
                }
                match current_block_57 {
                    15 => {}
                    _ => {
                        if !is_predictor_built {
                            av1_enc_build_inter_predictor(
                                cm,
                                xd,
                                mi_row,
                                mi_col,
                                0 as *const BUFFER_SET,
                                bsize,
                                0,
                                av1_num_planes(cm) - 1,
                            );
                        }
                        if (*mbmi).motion_mode as i32 == OBMC_CAUSAL as i32 {
                            av1_build_obmc_inter_predictors_sb(cm, xd);
                        }
                        num_tx_cands += 1;
                        if have_newmv_in_inter_mode(prediction_mode) != 0 {
                            newmv_mode_evaled = 1;
                        }
                        num_tx_search_modes
                            [(prediction_mode as i32 - INTER_MODE_START as i32) as usize] += 1;
                        let mut this_yrd: i64 = i64::MAX as i64;
                        if !(av1_txfm_search(
                            cpi,
                            x,
                            bsize,
                            &raw mut rd_stats,
                            &raw mut rd_stats_y,
                            &raw mut rd_stats_uv,
                            mode_rate,
                            (*search_state).best_rd,
                        ) == 0)
                        {
                            if (*cpi).sf.inter_sf.inter_mode_rd_model_estimation == 1 {
                                inter_mode_data_push(
                                    tile_data,
                                    (*mbmi).bsize,
                                    rd_stats.sse,
                                    rd_stats.dist,
                                    rd_stats_y.rate
                                        + rd_stats_uv.rate
                                        + (*mode_costs).skip_txfm_cost[skip_ctx as usize]
                                            [(*mbmi).skip_txfm as usize],
                                );
                            }
                            increase_motion_mode_rdstats(
                                cpi,
                                mbmi,
                                &raw mut rd_stats,
                                &raw mut rd_stats_y,
                                &raw mut rd_stats_uv,
                            );
                            let skip_txfm_cost_ptr: *const i32 =
                                ((*mode_costs).skip_txfm_cost[skip_ctx as usize]).as_ptr();
                            let skip_rate: i32 = if rd_stats.skip_txfm as i32 != 0 {
                                *skip_txfm_cost_ptr.offset(1)
                            } else {
                                *skip_txfm_cost_ptr.offset(0)
                            };
                            let scaled_skip_rate: i32 =
                                increase_motion_mode_rate(cpi, mbmi, skip_rate) as i32;
                            let y_rate: i32 = scaled_skip_rate as i32
                                + (if rd_stats.skip_txfm as i32 != 0 {
                                    0
                                } else {
                                    rd_stats_y.rate
                                });
                            this_yrd = ((y_rate + mode_rate) as i64 * (*x).rdmult as i64
                                + (1 << 9 >> 1) as i64
                                >> 9)
                                + rd_stats_y.dist * (1 << RDDIV_BITS) as i64;
                            rd_stats.rdcost = (rd_stats.rate as i64 * (*x).rdmult as i64
                                + (1 << 9 >> 1) as i64
                                >> 9)
                                + rd_stats.dist * (1 << RDDIV_BITS) as i64;
                            let mode_enum: THR_MODES = get_prediction_mode_idx(
                                prediction_mode,
                                (*mbmi).ref_frame[0],
                                (*mbmi).ref_frame[1],
                            ) as THR_MODES;
                            let txfm_search_done: i32 = 1;
                            store_winner_mode_stats(
                                cpi,
                                x,
                                mbmi,
                                &raw mut rd_stats,
                                &raw mut rd_stats_y,
                                &raw mut rd_stats_uv,
                                mode_enum,
                                0 as *mut u8,
                                bsize,
                                rd_stats.rdcost,
                                (*cpi).sf.winner_mode_sf.multi_winner_mode_type as i32,
                                txfm_search_done,
                            );
                            if rd_stats.rdcost < best_rd_in_this_partition {
                                best_rd_in_this_partition = rd_stats.rdcost;
                                *yrd = this_yrd;
                            }
                            if rd_stats.rdcost < (*search_state).best_rd {
                                update_search_state(
                                    cpi,
                                    search_state,
                                    rd_cost,
                                    ctx,
                                    &raw mut rd_stats,
                                    &raw mut rd_stats_y,
                                    &raw mut rd_stats_uv,
                                    mode_enum,
                                    x,
                                    txfm_search_done,
                                );
                                (*search_state).best_skip_rd[0] = skip_rd;
                                if (*cpi).sf.inter_sf.inter_mode_txfm_breakout != 0 {
                                    if j == 0
                                        && ((*search_state).best_mbmode.skip_txfm as i32 != 0
                                            || rd_stats.skip_txfm as i32 != 0)
                                    {
                                        let max_cands_cap: [i32; 5] = [2, 3, 5, 7, 9];
                                        let qindex_band: i32 = 5 * (*x).qindex >> QINDEX_BITS;
                                        num_inter_mode_cands = if max_cands_cap
                                            [qindex_band as usize]
                                            < (*inter_modes_info).num
                                        {
                                            max_cands_cap[qindex_band as usize]
                                        } else {
                                            (*inter_modes_info).num
                                        };
                                    } else if j == 0
                                        && has_second_ref(&raw mut (*search_state).best_mbmode) != 0
                                    {
                                        let aggr: i32 =
                                            (*cpi).sf.inter_sf.inter_mode_txfm_breakout - 1;
                                        let max_cands_cap_cmp: [[i32; 4]; 2] =
                                            [[10, 7, 5, 4], [10, 7, 5, 3]];
                                        let qindex_band_cmp: i32 = 4 * (*x).qindex >> QINDEX_BITS;
                                        num_inter_mode_cands = if max_cands_cap_cmp[aggr as usize]
                                            [qindex_band_cmp as usize]
                                            < (*inter_modes_info).num
                                        {
                                            max_cands_cap_cmp[aggr as usize]
                                                [qindex_band_cmp as usize]
                                        } else {
                                            (*inter_modes_info).num
                                        };
                                    }
                                }
                            }
                            if num_tx_cands > max_allowed_cands && newmv_mode_evaled != 0 {
                                break;
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        j += 1;
    }
}
static num_winner_motion_modes: [u32; 3] = [0, 10, 3];
unsafe extern "C-unwind" fn handle_winner_cand(
    mbmi: *mut MB_MODE_INFO,
    best_motion_mode_cands: *mut motion_mode_best_st_candidate,
    max_winner_motion_mode_cand: i32,
    this_rd: i64,
    motion_mode_cand: *mut motion_mode_candidate,
    skip_motion_mode: i32,
) {
    let num_motion_mode_cand: i32 = (*best_motion_mode_cands).num_motion_mode_cand;
    let mut valid_motion_mode_cand_loc: i32 = num_motion_mode_cand;
    let mut j: i32 = 0;
    while j < num_motion_mode_cand {
        if this_rd < (*best_motion_mode_cands).motion_mode_cand[j as usize].rd_cost {
            valid_motion_mode_cand_loc = j;
            break;
        } else {
            j += 1;
        }
    }
    if valid_motion_mode_cand_loc < max_winner_motion_mode_cand {
        if num_motion_mode_cand > 0 && valid_motion_mode_cand_loc < max_winner_motion_mode_cand - 1
        {
            memmove(
                &raw mut *((*best_motion_mode_cands).motion_mode_cand)
                    .as_mut_ptr()
                    .offset((valid_motion_mode_cand_loc + 1) as isize)
                    as *mut motion_mode_candidate as *mut core::ffi::c_void,
                &raw mut *((*best_motion_mode_cands).motion_mode_cand)
                    .as_mut_ptr()
                    .offset(valid_motion_mode_cand_loc as isize)
                    as *mut motion_mode_candidate as *const core::ffi::c_void,
                (((if num_motion_mode_cand < max_winner_motion_mode_cand - 1 {
                    num_motion_mode_cand
                } else {
                    max_winner_motion_mode_cand - 1
                }) - valid_motion_mode_cand_loc) as usize)
                    .wrapping_mul(::core::mem::size_of::<motion_mode_candidate>() as usize),
            );
        }
        (*motion_mode_cand).mbmi = *mbmi;
        (*motion_mode_cand).rd_cost = this_rd;
        (*motion_mode_cand).skip_motion_mode = skip_motion_mode;
        (*best_motion_mode_cands).motion_mode_cand[valid_motion_mode_cand_loc as usize] =
            *motion_mode_cand;
        (*best_motion_mode_cands).num_motion_mode_cand =
            if max_winner_motion_mode_cand < (*best_motion_mode_cands).num_motion_mode_cand + 1 {
                max_winner_motion_mode_cand
            } else {
                (*best_motion_mode_cands).num_motion_mode_cand + 1
            };
    }
}
#[inline]
unsafe extern "C-unwind" fn search_intra_modes_in_interframe(
    search_state: *mut InterModeSearchState,
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    rd_cost: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
    sf_args: *const InterModeSFArgs,
    intra_ref_frame_cost: u32,
    yrd_threshold: i64,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    let intra_mode_cfg: *const IntraModeCfg = &(*cpi).oxcf.intra_mode_cfg;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let intra_search_state: *mut IntraModeSearchState = &raw mut (*search_state).intra_search_state;
    let mut is_best_y_mode_intra: i32 = 0;
    let mut best_intra_rd_stats_y: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut best_rd_y: i64 = i64::MAX as i64;
    let mut best_mode_cost_y: i32 = -1;
    let mut best_mbmi: MB_MODE_INFO = **((*xd).mi).offset(0);
    let mut best_mode_enum: THR_MODES = THR_INVALID as i32 as THR_MODES;
    let mut best_tx_type_map: [u8; 1024] = [0; 1024];
    let num_4x4: i32 = bsize_to_num_blk(bsize) as i32;
    let mut best_model_rd: i64 = i64::MAX as i64;
    let mut top_intra_model_rd: [i64; 4] = [0; 4];
    let mut i: i32 = 0;
    while i < TOP_INTRA_MODEL_COUNT {
        top_intra_model_rd[i as usize] = i64::MAX as i64;
        i += 1;
    }
    if (*cpi).oxcf.algo_cfg.sharpness != 0 {
        let bh: i32 = mi_size_high[bsize as usize] as i32;
        let bw: i32 = mi_size_wide[bsize as usize] as i32;
        if bh > 4 || bw > 4 {
            return;
        }
    }
    (*mbmi).skip_txfm = 0 as u8;
    let mut current_block_29: u64;
    let mut mode_idx: i32 = 0;
    while mode_idx < PAETH_PRED as i32 - DC_PRED as i32 + 1 + 6 * 8 {
        if (*sf).intra_sf.skip_intra_in_interframe != 0
            && (*search_state).intra_search_state.skip_intra_modes != 0
        {
            break;
        }
        set_y_mode_and_delta_angle(
            mode_idx,
            mbmi,
            (*sf).intra_sf.prune_luma_odd_delta_angles_in_intra,
        );
        if cfg!(debug_assertions) as i32 != 0 && !(((*mbmi).mode as i32) < INTRA_MODE_END as i32) {
            crate::platform::ferrisma_assert_fail(
                b"mbmi->mode < INTRA_MODE_END\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                5680 as u32,
                (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                    *b"search_intra_modes_in_interframe\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if !((*(*sf_args).mode_skip_mask).pred_modes[INTRA_FRAME as i32 as usize]
            & (1 << (*mbmi).mode as i32) as u32
            != 0)
        {
            let mode_enum: THR_MODES = get_prediction_mode_idx(
                (*mbmi).mode,
                INTRA_FRAME as i32 as MV_REFERENCE_FRAME,
                NONE_FRAME as i32 as MV_REFERENCE_FRAME,
            ) as THR_MODES;
            if !((!(*intra_mode_cfg).enable_smooth_intra
                || (*cpi).sf.intra_sf.disable_smooth_intra != 0)
                && ((*mbmi).mode as i32 == SMOOTH_PRED as i32
                    || (*mbmi).mode as i32 == SMOOTH_H_PRED as i32
                    || (*mbmi).mode as i32 == SMOOTH_V_PRED as i32))
            {
                if !(!(*intra_mode_cfg).enable_paeth_intra
                    && (*mbmi).mode as i32 == PAETH_PRED as i32)
                {
                    if !(av1_is_directional_mode((*mbmi).mode) != 0
                        && !(av1_use_angle_delta(bsize) != 0
                            && (*intra_mode_cfg).enable_angle_delta as i32 != 0)
                        && (*mbmi).angle_delta[PLANE_TYPE_Y as i32 as usize] as i32 != 0)
                    {
                        let this_mode: PREDICTION_MODE = (*mbmi).mode;
                        if cfg!(debug_assertions) as i32 != 0
                            && !(av1_mode_defs[mode_enum as usize].ref_frame[0] as i32
                                == INTRA_FRAME as i32)
                        {
                            crate::platform::ferrisma_assert_fail(
                                b"av1_mode_defs[mode_enum].ref_frame[0] == INTRA_FRAME\0"
                                    as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                5701 as u32,
                                (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                                    *b"search_intra_modes_in_interframe\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        if cfg!(debug_assertions) as i32 != 0
                            && !(av1_mode_defs[mode_enum as usize].ref_frame[1] as i32
                                == NONE_FRAME as i32)
                        {
                            crate::platform::ferrisma_assert_fail(
                                b"av1_mode_defs[mode_enum].ref_frame[1] == NONE_FRAME\0"
                                    as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                5702 as u32,
                                (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                                    *b"search_intra_modes_in_interframe\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        init_mbmi(
                            mbmi,
                            this_mode,
                            (av1_mode_defs[mode_enum as usize].ref_frame).as_ptr(),
                            cm,
                        );
                        (*x).txfm_search_info.skip_txfm = 0 as u8;
                        if this_mode as i32 != DC_PRED as i32 {
                            if (*sf).rt_sf.mode_search_skip_flags
                                & FLAG_SKIP_INTRA_BESTINTER as i32 as u32
                                != 0
                                && (this_mode as i32 >= D45_PRED as i32
                                    && this_mode as i32 <= PAETH_PRED as i32)
                            {
                                if (*search_state).best_mode_index as i32 != THR_INVALID as i32
                                    && (*search_state).best_mbmode.ref_frame[0] as i32
                                        > INTRA_FRAME as i32
                                {
                                    current_block_29 = 18;
                                } else {
                                    current_block_29 = 19;
                                }
                            } else {
                                current_block_29 = 19;
                            }
                            match current_block_29 {
                                18 => {}
                                _ => {
                                    if (*sf).rt_sf.mode_search_skip_flags
                                        & FLAG_SKIP_INTRA_DIRMISMATCH as i32 as u32
                                        != 0
                                    {
                                        if conditional_skipintra(
                                            this_mode,
                                            (*search_state).intra_search_state.best_intra_mode,
                                        ) != 0
                                        {
                                            current_block_29 = 18;
                                        } else {
                                            current_block_29 = 20;
                                        }
                                    } else {
                                        current_block_29 = 20;
                                    }
                                }
                            }
                        } else {
                            current_block_29 = 20;
                        }
                        match current_block_29 {
                            18 => {}
                            _ => {
                                let mut intra_rd_stats_y: RD_STATS = RD_STATS {
                                    rate: 0,
                                    zero_rate: 0,
                                    dist: 0,
                                    rdcost: 0,
                                    sse: 0,
                                    skip_txfm: 0,
                                };
                                let mut mode_cost_y: i32 = 0;
                                let mut intra_rd_y: i64 = i64::MAX as i64;
                                let is_luma_result_valid: i32 = av1_handle_intra_y_mode(
                                    intra_search_state,
                                    cpi,
                                    x,
                                    bsize,
                                    intra_ref_frame_cost,
                                    ctx,
                                    &raw mut intra_rd_stats_y,
                                    (*search_state).best_rd,
                                    &raw mut mode_cost_y,
                                    &raw mut intra_rd_y,
                                    &raw mut best_model_rd,
                                    top_intra_model_rd.as_mut_ptr(),
                                )
                                    as i32;
                                if intra_rd_y < i64::MAX as i64 {
                                    adjust_cost(cpi, x, &raw mut intra_rd_y, 0 != 0);
                                }
                                if is_luma_result_valid != 0 && intra_rd_y < yrd_threshold {
                                    is_best_y_mode_intra = 1;
                                    if intra_rd_y < best_rd_y {
                                        best_intra_rd_stats_y = intra_rd_stats_y;
                                        best_mode_cost_y = mode_cost_y;
                                        best_rd_y = intra_rd_y;
                                        best_mbmi = *mbmi;
                                        best_mode_enum = mode_enum;
                                        memcpy(
                                            best_tx_type_map.as_mut_ptr() as *mut core::ffi::c_void,
                                            (*xd).tx_type_map as *const core::ffi::c_void,
                                            (num_4x4 as usize)
                                                .wrapping_mul(::core::mem::size_of::<u8>() as usize),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        mode_idx += 1;
    }
    if is_best_y_mode_intra == 0 {
        return;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(best_rd_y < 9223372036854775807 as i64) {
        crate::platform::ferrisma_assert_fail(
            b"best_rd_y < INT64_MAX\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            5751 as u32,
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"search_intra_modes_in_interframe\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    *mbmi = best_mbmi;
    memcpy(
        (*xd).tx_type_map as *mut core::ffi::c_void,
        best_tx_type_map.as_mut_ptr() as *const core::ffi::c_void,
        (num_4x4 as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    );
    let mut intra_rd_stats: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut intra_rd_stats_uv: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_init_rd_stats(&raw mut intra_rd_stats);
    av1_init_rd_stats(&raw mut intra_rd_stats_uv);
    let num_planes: i32 = av1_num_planes(cm) as i32;
    if num_planes > 1 {
        let intra_uv_mode_valid: i32 = av1_search_intra_uv_modes_in_interframe(
            intra_search_state,
            cpi,
            x,
            bsize,
            &raw mut intra_rd_stats,
            &raw mut best_intra_rd_stats_y,
            &raw mut intra_rd_stats_uv,
            (*search_state).best_rd,
        ) as i32;
        if intra_uv_mode_valid == 0 {
            return;
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && !(best_mode_cost_y >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"best_mode_cost_y >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            5773 as u32,
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"search_intra_modes_in_interframe\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    intra_rd_stats.rate = best_intra_rd_stats_y.rate + best_mode_cost_y;
    if (*xd).lossless[(*mbmi).segment_id() as usize] == 0 && block_signals_txsize(bsize) != 0 {
        best_intra_rd_stats_y.rate -= tx_size_cost(x, bsize, (*mbmi).tx_size);
    }
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let mode: PREDICTION_MODE = (*mbmi).mode;
    if num_planes > 1 && (*xd).is_chroma_ref as i32 != 0 {
        let uv_mode_cost: i32 = (*mode_costs).intra_uv_mode_cost[is_cfl_allowed(xd) as usize]
            [mode as usize][(*mbmi).uv_mode as usize];
        intra_rd_stats.rate +=
            intra_rd_stats_uv.rate + intra_mode_info_cost_uv(cpi, x, mbmi, bsize, uv_mode_cost);
    }
    intra_rd_stats.skip_txfm = 0 as u8;
    intra_rd_stats.dist = best_intra_rd_stats_y.dist + intra_rd_stats_uv.dist;
    let skip_ctx: i32 = av1_get_skip_txfm_context(xd) as i32;
    intra_rd_stats.rate += (*mode_costs).skip_txfm_cost[skip_ctx as usize][0];
    let this_rd: i64 = (intra_rd_stats.rate as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64
        >> 9)
        + intra_rd_stats.dist * (1 << RDDIV_BITS) as i64;
    if this_rd < (*search_state).best_intra_rd {
        (*search_state).best_intra_rd = this_rd;
        (*intra_search_state).best_intra_mode = mode;
    }
    let mut i_0: i32 = 0;
    while i_0 < REFERENCE_MODES as i32 {
        (*search_state).best_pred_rd[i_0 as usize] =
            if (*search_state).best_pred_rd[i_0 as usize] < this_rd {
                (*search_state).best_pred_rd[i_0 as usize]
            } else {
                this_rd
            };
        i_0 += 1;
    }
    intra_rd_stats.rdcost = this_rd;
    adjust_rdcost(cpi, x, &raw mut intra_rd_stats, 0 != 0);
    let txfm_search_done: i32 = 1;
    store_winner_mode_stats(
        cpi,
        x,
        mbmi,
        &raw mut intra_rd_stats,
        &raw mut best_intra_rd_stats_y,
        &raw mut intra_rd_stats_uv,
        best_mode_enum,
        0 as *mut u8,
        bsize,
        intra_rd_stats.rdcost,
        (*cpi).sf.winner_mode_sf.multi_winner_mode_type as i32,
        txfm_search_done,
    );
    if intra_rd_stats.rdcost < (*search_state).best_rd {
        update_search_state(
            cpi,
            search_state,
            rd_cost,
            ctx,
            &raw mut intra_rd_stats,
            &raw mut best_intra_rd_stats_y,
            &raw mut intra_rd_stats_uv,
            best_mode_enum,
            x,
            txfm_search_done,
        );
    }
}
#[inline]
unsafe extern "C-unwind" fn init_top_tx_no_split_rd_for_inter_modes(
    x: *mut MACROBLOCK,
    prune_inter_tx_split_rd_eval_lvl: i32,
) {
    if prune_inter_tx_split_rd_eval_lvl == 0 {
        return;
    }
    let mut i: i32 = 0;
    while i < MAX_TX_BLOCKS_IN_MAX_SB {
        let mut j: i32 = 0;
        while j < TOP_INTER_TX_NO_SPLIT_COUNT {
            (*x).top_inter_tx_no_split_rd[i as usize][j as usize] = i64::MAX as i64;
            j += 1;
        }
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn calculate_cost_from_tpl_data(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    inter_cost: *mut i64,
    intra_cost: *mut i64,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let sb_size: BLOCK_SIZE = (*(*cm).seq_params).sb_size;
    let tpl_bsize_1d: i32 = (*(*cpi).ppi).tpl_data.tpl_bsize_1d as i32;
    let len: i32 = block_size_wide[sb_size as usize] as i32 / tpl_bsize_1d
        * (block_size_high[sb_size as usize] as i32 / tpl_bsize_1d);
    let sb_enc: *mut SuperBlockEnc = &raw mut (*x).sb_enc;
    if (*sb_enc).tpl_data_count == len {
        let tpl_bsize: BLOCK_SIZE = convert_length_to_bsize(tpl_bsize_1d) as BLOCK_SIZE;
        let tpl_stride: i32 = (*sb_enc).tpl_stride;
        let tplw: i32 = mi_size_wide[tpl_bsize as usize] as i32;
        let tplh: i32 = mi_size_high[tpl_bsize as usize] as i32;
        let nw: i32 = mi_size_wide[bsize as usize] as i32 / tplw;
        let nh: i32 = mi_size_high[bsize as usize] as i32 / tplh;
        if nw >= 1 && nh >= 1 {
            let of_h: i32 = mi_row % mi_size_high[sb_size as usize] as i32;
            let of_w: i32 = mi_col % mi_size_wide[sb_size as usize] as i32;
            let start: i32 = of_h / tplh * tpl_stride + of_w / tplw;
            let mut k: i32 = 0;
            while k < nh {
                let mut l: i32 = 0;
                while l < nw {
                    *inter_cost += (*sb_enc).tpl_inter_cost[(start + k * tpl_stride + l) as usize];
                    *intra_cost += (*sb_enc).tpl_intra_cost[(start + k * tpl_stride + l) as usize];
                    l += 1;
                }
                k += 1;
            }
            *inter_cost /= (nw * nh) as i64;
            *intra_cost /= (nw * nh) as i64;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn skip_intra_modes_in_interframe(
    cm: *mut AV1_COMMON,
    x: *mut macroblock,
    bsize: BLOCK_SIZE,
    search_state: *mut InterModeSearchState,
    sf: *const SPEED_FEATURES,
    inter_cost: i64,
    intra_cost: i64,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let comp_pred: i32 =
        ((*search_state).best_mbmode.ref_frame[1] as i32 > INTRA_FRAME as i32) as i32;
    if (*sf).rt_sf.prune_intra_mode_based_on_mv_range as i32 != 0
        && bsize as i32 > (*sf).part_sf.max_intra_bsize as i32
        && comp_pred == 0
    {
        let best_mv: MV = (*search_state).best_mbmode.mv[0].as_mv;
        let mv_thresh: i32 = 16 << (*sf).rt_sf.prune_intra_mode_based_on_mv_range as i32;
        if abs(best_mv.row as i32) < mv_thresh
            && abs(best_mv.col as i32) < mv_thresh
            && (*x).source_variance > 128 as u32
        {
            (*search_state).intra_search_state.skip_intra_modes = 1;
            return;
        }
    }
    let src_var_thresh_intra_skip: u32 = 1 as u32;
    let skip_intra_in_interframe: i32 = (*sf).intra_sf.skip_intra_in_interframe;
    if !(skip_intra_in_interframe != 0 && (*x).source_variance > src_var_thresh_intra_skip) {
        return;
    }
    if skip_intra_in_interframe >= 2 && (*search_state).best_mbmode.skip_txfm as i32 != 0 {
        let qindex_thresh: [i32; 2] = [200, MAXQ];
        let ind: i32 = if skip_intra_in_interframe >= 3 { 1 } else { 0 };
        if have_newmv_in_inter_mode((*search_state).best_mbmode.mode) == 0
            && (*x).qindex <= qindex_thresh[ind as usize]
        {
            (*search_state).intra_search_state.skip_intra_modes = 1;
            return;
        } else if skip_intra_in_interframe >= 4 && (inter_cost < 0 as i64 || intra_cost < 0 as i64)
        {
            (*search_state).intra_search_state.skip_intra_modes = 1;
            return;
        }
    }
    if inter_cost >= 0 as i64 && intra_cost >= 0 as i64 {
        let nn_config: *const NN_CONFIG = if (if (*cm).width < (*cm).height {
            (*cm).width
        } else {
            (*cm).height
        }) <= 480
        {
            &raw const av1_intrap_nn_config
        } else {
            &raw const av1_intrap_hd_nn_config
        };
        let mut nn_features: [f32; 6] = [0.; 6];
        let mut scores: [f32; 2] = [0.0f32, 0.];
        nn_features[0] = (*search_state).best_mbmode.skip_txfm as f32;
        nn_features[1] = mi_size_wide_log2[bsize as usize] as f32;
        nn_features[2] = mi_size_high_log2[bsize as usize] as f32;
        nn_features[3] = intra_cost as f32;
        nn_features[4] = inter_cost as f32;
        let ac_q: i32 = av1_ac_quant_QTX((*x).qindex, 0, (*xd).bd as aom_bit_depth_t) as i32;
        let ac_q_max: i32 = av1_ac_quant_QTX(255, 0, (*xd).bd as aom_bit_depth_t) as i32;
        nn_features[5] = (ac_q_max / ac_q) as f32;
        av1_nn_predict.expect("non-null function pointer")(
            nn_features.as_mut_ptr(),
            nn_config,
            1,
            scores.as_mut_ptr(),
        );
        let thresh: [f32; 5] = [1.4f32, 1.4f32, 1.4f32, 1.4f32, 1.4f32];
        if cfg!(debug_assertions) as i32 != 0 && !(skip_intra_in_interframe <= 5) {
            crate::platform::ferrisma_assert_fail(
                b"skip_intra_in_interframe <= 5\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                5944 as u32,
                (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                    *b"skip_intra_modes_in_interframe\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if scores[1] > scores[0] + thresh[(skip_intra_in_interframe - 1) as usize] {
            (*search_state).intra_search_state.skip_intra_modes = 1;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn skip_interp_filter_search(
    cpi: *const AV1_COMP,
    is_single_pred: i32,
) -> bool {
    let encoding_mode: MODE = (*cpi).oxcf.mode;
    if encoding_mode as i32 == REALTIME as i32 {
        return (*cpi).common.current_frame.reference_mode as i32 == SINGLE_REFERENCE as i32
            && ((*cpi).sf.interp_sf.skip_interp_filter_search != 0
                || (*cpi).sf.winner_mode_sf.winner_mode_ifs != 0);
    } else if encoding_mode as i32 == GOOD as i32 {
        return (*cpi).sf.interp_sf.skip_interp_filter_search != 0 && is_single_pred != 0;
    }
    return 0 != 0;
}
#[inline]
unsafe extern "C-unwind" fn get_block_temp_var(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
) -> i32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    if (*sf).part_sf.partition_search_type as i32 != VAR_BASED_PARTITION as i32
        || (*sf).rt_sf.short_circuit_low_temp_var == 0
        || (*sf).rt_sf.prune_inter_modes_using_temp_var == 0
    {
        return 0;
    }
    let mi_row: i32 = (*x).e_mbd.mi_row;
    let mi_col: i32 = (*x).e_mbd.mi_col;
    let mut is_low_temp_var: i32 = 0;
    if (*(*cm).seq_params).sb_size as i32 == BLOCK_64X64 as i32 {
        is_low_temp_var = av1_get_force_skip_low_temp_var_small_sb(
            &*((*x).part_search_info.variance_low).as_ptr().offset(0),
            mi_row,
            mi_col,
            bsize,
        );
    } else {
        is_low_temp_var = av1_get_force_skip_low_temp_var(
            &*((*x).part_search_info.variance_low).as_ptr().offset(0),
            mi_row,
            mi_col,
            bsize,
        );
    }
    return is_low_temp_var;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_rd_pick_inter_mode"
)]
pub unsafe extern "C-unwind" fn av1_rd_pick_inter_mode(
    cpi: *mut AV1_COMP,
    tile_data: *mut TileDataEnc,
    x: *mut macroblock,
    rd_cost: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
    best_rd_so_far: i64,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let features: *const FeatureFlags = &raw mut (*cm).features;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let sf: *const SPEED_FEATURES = &raw mut (*cpi).sf;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let txfm_info: *mut TxfmSearchInfo = &raw mut (*x).txfm_search_info;
    let mut i: i32 = 0;
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let comp_inter_cost: *const i32 =
        ((*mode_costs).comp_inter_cost[av1_get_reference_mode_context(xd) as usize]).as_ptr();
    let mut search_state: InterModeSearchState = InterModeSearchState {
        best_rd: 0,
        best_skip_rd: [0; 2],
        best_mbmode: MB_MODE_INFO {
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
        },
        best_rate_y: 0,
        best_rate_uv: 0,
        best_mode_skippable: 0,
        best_skip2: 0,
        best_mode_index: 0,
        num_available_refs: 0,
        dist_refs: [0; 8],
        dist_order_refs: [0; 8],
        mode_threshold: [0; 169],
        best_intra_rd: 0,
        best_pred_sse: 0,
        best_pred_rd: [0; 3],
        single_newmv: [[int_mv { as_int: 0 }; 8]; 3],
        single_newmv_rate: [[0; 8]; 3],
        single_newmv_valid: [[0; 8]; 3],
        modelled_rd: [[[0; 8]; 3]; 25],
        simple_rd: [[[0; 8]; 3]; 25],
        best_single_rd: [0; 8],
        best_single_mode: [0; 8],
        single_state: [[[SingleInterModeState {
            rd: 0,
            ref_frame: 0,
            valid: 0,
        }; 4]; 4]; 2],
        single_state_cnt: [[0; 4]; 2],
        single_state_modelled: [[[SingleInterModeState {
            rd: 0,
            ref_frame: 0,
            valid: 0,
        }; 4]; 4]; 2],
        single_state_modelled_cnt: [[0; 4]; 2],
        single_rd_order: [[[0; 4]; 4]; 2],
        intra_search_state: IntraModeSearchState {
            best_intra_mode: 0,
            skip_intra_modes: 0,
            directional_mode_skip_mask: [0; 13],
            dir_mode_skip_mask_ready: 0,
            rate_uv_intra: 0,
            rate_uv_tokenonly: 0,
            dist_uvs: 0,
            skip_uvs: 0,
            mode_uv: 0,
            pmi_uv: PALETTE_MODE_INFO {
                palette_colors: [0; 24],
                palette_size: [0; 2],
            },
            uv_angle_delta: 0,
        },
        best_y_rdcost: RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        },
    };
    init_inter_mode_search_state(&raw mut search_state, cpi, x, bsize, best_rd_so_far);
    let mut interintra_modes: [INTERINTRA_MODE; 8] = [
        INTERINTRA_MODES as i32 as INTERINTRA_MODE,
        INTERINTRA_MODES as i32 as INTERINTRA_MODE,
        INTERINTRA_MODES as i32 as INTERINTRA_MODE,
        INTERINTRA_MODES as i32 as INTERINTRA_MODE,
        INTERINTRA_MODES as i32 as INTERINTRA_MODE,
        INTERINTRA_MODES as i32 as INTERINTRA_MODE,
        INTERINTRA_MODES as i32 as INTERINTRA_MODE,
        INTERINTRA_MODES as i32 as INTERINTRA_MODE,
    ];
    init_top_tx_no_split_rd_for_inter_modes(
        x as *mut MACROBLOCK,
        (*sf).tx_sf.prune_inter_tx_split_rd_eval_lvl,
    );
    let mut args: HandleInterModeArgs = {
        let init = HandleInterModeArgs {
            above_pred_buf: [0 as *mut u8, 0 as *mut u8, 0 as *mut u8],
            above_pred_stride: [MAX_SB_SIZE, MAX_SB_SIZE, MAX_SB_SIZE],
            left_pred_buf: [0 as *mut u8, 0 as *mut u8, 0 as *mut u8],
            left_pred_stride: [MAX_SB_SIZE >> 1, MAX_SB_SIZE >> 1, MAX_SB_SIZE >> 1],
            single_newmv: 0 as *mut [int_mv; 8],
            single_newmv_rate: 0 as *mut [i32; 8],
            single_newmv_valid: 0 as *mut [i32; 8],
            modelled_rd: (search_state.modelled_rd).as_mut_ptr() as *mut [[i64; 8]; 3],
            ref_frame_cost: i32::MAX,
            single_comp_cost: i32::MAX,
            simple_rd: (search_state.simple_rd).as_mut_ptr() as *mut [[i64; 8]; 3],
            skip_motion_mode: 0,
            skip_ifs: 0 != 0,
            inter_intra_mode: interintra_modes.as_mut_ptr(),
            interp_filter_stats: [
                {
                    let init = INTERPOLATION_FILTER_STATS {
                        filters: int_interpfilters { as_int: 0 as u32 },
                        mv: [int_mv { as_int: 0 as u32 }, int_mv { as_int: 0 }],
                        ref_frames: [0 as i8, 0],
                        comp_type: 0 as COMPOUND_TYPE,
                        compound_idx: 0,
                        rd: 0 as i64,
                        pred_sse: 0 as u32,
                    };
                    init
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
                INTERPOLATION_FILTER_STATS {
                    filters: int_interpfilters { as_int: 0 },
                    mv: [int_mv { as_int: 0 }; 2],
                    ref_frames: [0; 2],
                    comp_type: 0,
                    compound_idx: 0,
                    rd: 0,
                    pred_sse: 0,
                },
            ],
            start_mv_stack: [
                {
                    let init = fullpel_mv {
                        row: 0 as i16,
                        col: 0 as i16,
                    };
                    init
                },
                fullpel_mv { row: 0, col: 0 },
                fullpel_mv { row: 0, col: 0 },
                fullpel_mv { row: 0, col: 0 },
                fullpel_mv { row: 0, col: 0 },
                fullpel_mv { row: 0, col: 0 },
            ],
            ref_mv_idx_stack: [0 as u8, 0, 0, 0, 0, 0],
            start_mv_cnt: 0,
            interp_filter_stats_idx: 0,
            wedge_index: -1,
            wedge_sign: -1,
            diffwtd_index: -1,
            cmp_mode: [0; 29],
            best_single_sse_in_refs: [0 as u32, 0, 0, 0, 0, 0, 0, 0],
            best_pred_sse: u32::MAX,
        };
        init
    };
    let is_low_temp_var: i32 = get_block_temp_var(cpi, x, bsize) as i32;
    i = 0;
    while i < REF_FRAMES as i32
        + (FWD_REFS as i32 * BWD_REFS as i32 + TOTAL_UNIDIR_COMP_REFS as i32)
    {
        args.cmp_mode[i as usize] = -1;
        i += 1;
    }
    let max_winner_motion_mode_cand: i32 =
        num_winner_motion_modes[(*sf).winner_mode_sf.motion_mode_for_winner_cand as usize] as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(max_winner_motion_mode_cand <= 10) {
        crate::platform::ferrisma_assert_fail(
            b"max_winner_motion_mode_cand <= MAX_WINNER_MOTION_MODES\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            6051 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_rd_pick_inter_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut motion_mode_cand: motion_mode_candidate = motion_mode_candidate {
        mbmi: MB_MODE_INFO {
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
        },
        rate_mv: 0,
        rate2_nocoeff: 0,
        skip_motion_mode: 0,
        rd_cost: 0,
    };
    let mut best_motion_mode_cands: motion_mode_best_st_candidate = motion_mode_best_st_candidate {
        motion_mode_cand: [motion_mode_candidate {
            mbmi: MB_MODE_INFO {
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
            },
            rate_mv: 0,
            rate2_nocoeff: 0,
            skip_motion_mode: 0,
            rd_cost: 0,
        }; 10],
        num_motion_mode_cand: 0,
    };
    best_motion_mode_cands.num_motion_mode_cand = 0;
    i = 0;
    while i < MAX_WINNER_MOTION_MODES {
        best_motion_mode_cands.motion_mode_cand[i as usize].rd_cost = i64::MAX as i64;
        i += 1;
    }
    i = 0;
    while i < REF_FRAMES as i32 {
        (*x).pred_sse[i as usize] = i32::MAX as u32;
        i += 1;
    }
    av1_invalid_rd_stats(rd_cost as *mut RD_STATS);
    i = 0;
    while i < REF_FRAMES as i32 {
        (*x).warp_sample_info[i as usize].num = -1;
        i += 1;
    }
    let mut picked_ref_frames_mask: i32 = 0;
    if (*sf).inter_sf.prune_ref_frame_for_rect_partitions != 0
        && (*mbmi).partition as i32 != PARTITION_NONE as i32
    {
        if (*mbmi).partition as i32 != PARTITION_VERT as i32
            && (*mbmi).partition as i32 != PARTITION_HORZ as i32
            || (*sf).inter_sf.prune_ref_frame_for_rect_partitions >= 2
        {
            picked_ref_frames_mask =
                fetch_picked_ref_frames_mask(x, bsize, (*(*cm).seq_params).mib_size);
        }
    }
    let skip_ref_frame_mask: i32 = if picked_ref_frames_mask != 0 {
        !picked_ref_frames_mask
    } else {
        0
    };
    let mut mode_skip_mask: mode_skip_mask_t = mode_skip_mask_t {
        pred_modes: [0; 8],
        ref_combo: [[false; 9]; 8],
    };
    let mut ref_costs_single: [u32; 8] = [0; 8];
    let mut ref_costs_comp: [[u32; 8]; 8] = [[0; 8]; 8];
    let mut yv12_mb: [[buf_2d; 3]; 8] = [[buf_2d {
        buf: 0 as *mut u8,
        buf0: 0 as *mut u8,
        width: 0,
        height: 0,
        stride: 0,
    }; 3]; 8];
    set_params_rd_pick_inter_mode(
        cpi,
        x as *mut MACROBLOCK,
        &raw mut args,
        bsize,
        &raw mut mode_skip_mask,
        skip_ref_frame_mask,
        ref_costs_single.as_mut_ptr(),
        ref_costs_comp.as_mut_ptr() as *mut [u32; 8],
        yv12_mb.as_mut_ptr() as *mut [buf_2d; 3],
    );
    let mut best_est_rd: i64 = i64::MAX as i64;
    let md: *const InterModeRdModel = &raw mut *((*tile_data).inter_mode_rd_models)
        .as_mut_ptr()
        .offset(bsize as isize) as *mut InterModeRdModel;
    let do_tx_search: i32 = !((*sf).inter_sf.inter_mode_rd_model_estimation == 1
        && (*md).ready != 0
        || (*sf).inter_sf.inter_mode_rd_model_estimation == 2
            && num_pels_log2_lookup[bsize as usize] as i32 > 8) as i32;
    let inter_modes_info: *mut InterModesInfo = (*x).inter_modes_info as *mut InterModesInfo;
    (*inter_modes_info).num = 0;
    let tmp_buf: *mut u8 = get_buf_by_bd(xd, (*x).tmp_pred_bufs[0]) as *mut u8;
    let mut ref_frame_rd: [i64; 8] = [
        i64::MAX,
        i64::MAX,
        i64::MAX,
        i64::MAX,
        i64::MAX,
        i64::MAX,
        i64::MAX,
        i64::MAX,
    ];
    let mut inter_cost: i64 = -1 as i64;
    let mut intra_cost: i64 = -1 as i64;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mut inter_cost_info_from_tpl: PruneInfoFromTpl = PruneInfoFromTpl {
        best_inter_cost: 0,
        ref_inter_cost: [0; 7],
    };
    if (*sf).inter_sf.prune_inter_modes_based_on_tpl != 0 {
        let mut valid_refs: [i32; 7] = [0; 7];
        let mut frame: MV_REFERENCE_FRAME = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
        while (frame as i32) < REF_FRAMES as i32 {
            let refs: [MV_REFERENCE_FRAME; 2] = [frame, NONE_FRAME as i32 as MV_REFERENCE_FRAME];
            valid_refs[(frame as i32 - 1) as usize] =
                ((*x).tpl_keep_ref_frame[frame as usize] as i32 != 0
                    || prune_ref_by_selective_ref_frame(
                        cpi,
                        x,
                        refs.as_ptr(),
                        ((*(*cm).cur_frame).ref_display_order_hint).as_mut_ptr(),
                    ) == 0) as i32;
            frame += 1;
        }
        memset(
            &raw mut inter_cost_info_from_tpl as *mut PruneInfoFromTpl as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<PruneInfoFromTpl>() as usize,
        );
        get_block_level_tpl_stats(
            cpi as *mut AV1_COMP,
            bsize,
            mi_row,
            mi_col,
            valid_refs.as_mut_ptr(),
            &raw mut inter_cost_info_from_tpl,
        );
    }
    let do_pruning: i32 = if (if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) > 480
        && (*cpi).speed <= 1
    {
        0
    } else {
        1
    };
    if do_pruning != 0
        && (*sf).intra_sf.skip_intra_in_interframe != 0
        && (*cpi).oxcf.algo_cfg.enable_tpl_model as i32 != 0
    {
        calculate_cost_from_tpl_data(
            cpi,
            x as *mut MACROBLOCK,
            bsize,
            mi_row,
            mi_col,
            &raw mut inter_cost,
            &raw mut intra_cost,
        );
    }
    let max_winner_mode_count: i32 =
        winner_mode_count_allowed[(*sf).winner_mode_sf.multi_winner_mode_type as usize];
    zero_winner_mode_stats(bsize, max_winner_mode_count, (*x).winner_mode_stats);
    (*x).winner_mode_count = 0;
    store_winner_mode_stats(
        cpi,
        x as *mut MACROBLOCK,
        mbmi,
        0 as *mut RD_STATS,
        0 as *mut RD_STATS,
        0 as *mut RD_STATS,
        THR_INVALID as i32 as THR_MODES,
        0 as *mut u8,
        bsize,
        best_rd_so_far,
        (*sf).winner_mode_sf.multi_winner_mode_type as i32,
        0,
    );
    let mut mode_thresh_mul_fact: i32 = 1 << MODE_THRESH_QBITS;
    if (*sf).inter_sf.prune_inter_modes_if_skippable != 0 {
        mode_thresh_mul_fact = mode_threshold_mul_factor[(*x).qindex as usize];
    }
    let mut sf_args: InterModeSFArgs = {
        let init = InterModeSFArgs {
            skip_motion_mode: &raw mut args.skip_motion_mode,
            mode_skip_mask: &raw mut mode_skip_mask,
            search_state: &raw mut search_state,
            skip_ref_frame_mask: skip_ref_frame_mask,
            reach_first_comp_mode: 0,
            mode_thresh_mul_fact: mode_thresh_mul_fact,
            num_single_modes_processed: 0,
            prune_cpd_using_sr_stats_ready: 0,
        };
        init
    };
    let mut best_inter_yrd: i64 = i64::MAX as i64;
    let mut mode_start: THR_MODES = THR_INTER_MODE_START as i32 as THR_MODES;
    let mut mode_end: THR_MODES = THR_INTER_MODE_END as i32 as THR_MODES;
    let current_frame: *const CurrentFrame = &raw mut (*cm).current_frame;
    if (*current_frame).reference_mode as i32 == SINGLE_REFERENCE as i32 {
        mode_start = SINGLE_REF_MODE_START as i32 as THR_MODES;
        mode_end = SINGLE_REF_MODE_END as i32 as THR_MODES;
    }
    init_comp_avg_est_rd(x, (*sf).inter_sf.skip_cmp_using_top_cmp_avg_est_rd_lvl);
    let mut midx: THR_MODES = mode_start;
    while (midx as i32) < mode_end as i32 {
        let mode_enum: THR_MODES = av1_default_mode_order[midx as usize];
        let mode_def: *const MODE_DEFINITION = &*core::ptr::addr_of!(av1_mode_defs)
            .cast::<MODE_DEFINITION>()
            .offset(mode_enum as isize)
            as *const MODE_DEFINITION;
        let this_mode: PREDICTION_MODE = (*mode_def).mode;
        let ref_frames: *const MV_REFERENCE_FRAME = ((*mode_def).ref_frame).as_ptr();
        let ref_frame: MV_REFERENCE_FRAME = *ref_frames.offset(0);
        let second_ref_frame: MV_REFERENCE_FRAME = *ref_frames.offset(1);
        let is_single_pred: i32 = (ref_frame as i32 > INTRA_FRAME as i32
            && second_ref_frame as i32 == NONE_FRAME as i32)
            as i32;
        let comp_pred: i32 = (second_ref_frame as i32 > INTRA_FRAME as i32) as i32;
        (*txfm_info).skip_txfm = 0 as u8;
        sf_args.num_single_modes_processed += is_single_pred;
        let is_skip_inter_mode: i32 = skip_inter_mode(
            cpi as *mut AV1_COMP,
            x as *mut MACROBLOCK,
            bsize,
            ref_frame_rd.as_mut_ptr(),
            midx as i32,
            &raw mut sf_args,
            is_low_temp_var,
        ) as i32;
        if !(is_skip_inter_mode != 0) {
            init_mbmi(mbmi, this_mode, ref_frames, cm);
            set_ref_ptrs(cm, xd, ref_frame, second_ref_frame);
            i = 0;
            while i < num_planes {
                (*xd).plane[i as usize].pre[0] = yv12_mb[ref_frame as usize][i as usize];
                if comp_pred != 0 {
                    (*xd).plane[i as usize].pre[1] = yv12_mb[second_ref_frame as usize][i as usize];
                }
                i += 1;
            }
            (*mbmi).angle_delta[PLANE_TYPE_Y as i32 as usize] = 0 as i8;
            (*mbmi).angle_delta[PLANE_TYPE_UV as i32 as usize] = 0 as i8;
            (*mbmi).filter_intra_mode_info.use_filter_intra = 0 as u8;
            (*mbmi).set_ref_mv_idx(0 as u8 as u8);
            let ref_best_rd: i64 = search_state.best_rd;
            let mut rd_stats: RD_STATS = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            let mut rd_stats_y: RD_STATS = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            let mut rd_stats_uv: RD_STATS = RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            };
            av1_init_rd_stats(&raw mut rd_stats);
            let ref_frame_cost: i32 = (if comp_pred != 0 {
                ref_costs_comp[ref_frame as usize][second_ref_frame as usize]
            } else {
                ref_costs_single[ref_frame as usize]
            }) as i32;
            let compmode_cost: i32 = if is_comp_ref_allowed((*mbmi).bsize) != 0 {
                *comp_inter_cost.offset(comp_pred as isize)
            } else {
                0
            };
            let real_compmode_cost: i32 =
                if (*cm).current_frame.reference_mode as i32 == REFERENCE_MODE_SELECT as i32 {
                    compmode_cost
                } else {
                    0
                };
            args.single_newmv = (search_state.single_newmv).as_mut_ptr() as *mut [int_mv; 8];
            args.single_newmv_rate = (search_state.single_newmv_rate).as_mut_ptr() as *mut [i32; 8];
            args.single_newmv_valid =
                (search_state.single_newmv_valid).as_mut_ptr() as *mut [i32; 8];
            args.single_comp_cost = real_compmode_cost;
            args.ref_frame_cost = ref_frame_cost;
            args.best_pred_sse = search_state.best_pred_sse;
            args.skip_ifs = skip_interp_filter_search(cpi, is_single_pred);
            let mut skip_rd: [i64; 2] =
                [search_state.best_skip_rd[0], search_state.best_skip_rd[1]];
            let mut this_yrd: i64 = i64::MAX as i64;
            let mut this_rd: i64 = handle_inter_mode(
                cpi as *mut AV1_COMP,
                tile_data as *mut TileDataEnc,
                x as *mut MACROBLOCK,
                bsize,
                &raw mut rd_stats,
                &raw mut rd_stats_y,
                &raw mut rd_stats_uv,
                &raw mut args,
                ref_best_rd,
                tmp_buf,
                &raw mut (*x).comp_rd_buffer,
                &raw mut best_est_rd,
                do_tx_search,
                inter_modes_info,
                &raw mut motion_mode_cand,
                skip_rd.as_mut_ptr(),
                &raw mut inter_cost_info_from_tpl,
                &raw mut this_yrd,
            );
            if (*current_frame).reference_mode as i32 != SINGLE_REFERENCE as i32 {
                if !args.skip_ifs
                    && (*sf).inter_sf.prune_comp_search_by_single_result > 0
                    && is_inter_singleref_mode(this_mode) != 0
                {
                    collect_single_states(x as *mut MACROBLOCK, &raw mut search_state, mbmi);
                }
                if (*sf).inter_sf.prune_comp_using_best_single_mode_ref > 0
                    && is_inter_singleref_mode(this_mode) != 0
                {
                    update_best_single_mode(&raw mut search_state, this_mode, ref_frame, this_rd);
                }
            }
            if !(this_rd == i64::MAX as i64) {
                if (*mbmi).skip_txfm != 0 {
                    rd_stats_y.rate = 0;
                    rd_stats_uv.rate = 0;
                }
                if (*sf).inter_sf.prune_compound_using_single_ref != 0
                    && is_single_pred != 0
                    && this_rd < ref_frame_rd[ref_frame as usize]
                {
                    ref_frame_rd[ref_frame as usize] = this_rd;
                }
                adjust_cost(cpi, x, &raw mut this_rd, 1 != 0);
                adjust_rdcost(cpi, x, &raw mut rd_stats, 1 != 0);
                if this_rd < search_state.best_rd {
                    if cfg!(debug_assertions) as i32 != 0
                        && !(comp_pred == 0
                            || (*cm).current_frame.reference_mode as i32 != SINGLE_REFERENCE as i32)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"IMPLIES(comp_pred, cm->current_frame.reference_mode != SINGLE_REFERENCE)\0"
                                as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                                as *const core::ffi::c_char,
                            6309 as u32,
                            (::core::mem::transmute::<
                                [u8; 23],
                                [core::ffi::c_char; 23],
                            >(*b"av1_rd_pick_inter_mode\0"))
                                .as_ptr(),
                        );
                    } else {
                    };
                    search_state.best_pred_sse = (*x).pred_sse[ref_frame as usize];
                    best_inter_yrd = this_yrd;
                    update_search_state(
                        cpi,
                        &raw mut search_state,
                        rd_cost as *mut RD_STATS,
                        ctx,
                        &raw mut rd_stats,
                        &raw mut rd_stats_y,
                        &raw mut rd_stats_uv,
                        mode_enum,
                        x,
                        do_tx_search,
                    );
                    if do_tx_search != 0 {
                        search_state.best_skip_rd[0] = skip_rd[0];
                    }
                    search_state.best_skip_rd[1] = skip_rd[1];
                }
                if (*sf).winner_mode_sf.motion_mode_for_winner_cand != 0 {
                    handle_winner_cand(
                        mbmi,
                        &raw mut best_motion_mode_cands,
                        max_winner_motion_mode_cand,
                        this_rd,
                        &raw mut motion_mode_cand,
                        args.skip_motion_mode,
                    );
                }
                record_best_compound(
                    (*cm).current_frame.reference_mode,
                    &raw mut rd_stats,
                    comp_pred,
                    (*x).rdmult,
                    &raw mut search_state,
                    compmode_cost,
                );
            }
        }
        midx = midx.wrapping_add(1);
    }
    if (*sf).winner_mode_sf.motion_mode_for_winner_cand != 0 {
        evaluate_motion_mode_for_winner_candidates(
            cpi,
            x as *mut MACROBLOCK,
            rd_cost as *mut RD_STATS,
            &raw mut args,
            tile_data as *mut TileDataEnc,
            ctx,
            yv12_mb.as_mut_ptr(),
            &raw mut best_motion_mode_cands,
            do_tx_search,
            bsize,
            &raw mut best_est_rd,
            &raw mut search_state,
            &raw mut best_inter_yrd,
        );
    }
    if do_tx_search != 1 {
        tx_search_best_inter_candidates(
            cpi as *mut AV1_COMP,
            tile_data as *mut TileDataEnc,
            x as *mut MACROBLOCK,
            best_rd_so_far,
            bsize,
            yv12_mb.as_mut_ptr(),
            mi_row,
            mi_col,
            &raw mut search_state,
            rd_cost as *mut RD_STATS,
            ctx,
            &raw mut best_inter_yrd,
        );
    }
    skip_intra_modes_in_interframe(
        cm,
        x,
        bsize,
        &raw mut search_state,
        sf,
        inter_cost,
        intra_cost,
    );
    let intra_ref_frame_cost: u32 = ref_costs_single[INTRA_FRAME as i32 as usize];
    search_intra_modes_in_interframe(
        &raw mut search_state,
        cpi,
        x as *mut MACROBLOCK,
        rd_cost as *mut RD_STATS,
        bsize,
        ctx,
        &raw mut sf_args,
        intra_ref_frame_cost,
        best_inter_yrd,
    );
    let winner_mode_count: i32 = if (*sf).winner_mode_sf.multi_winner_mode_type as i32 != 0 {
        (*x).winner_mode_count
    } else {
        1
    };
    refine_winner_mode_tx(
        cpi,
        x as *mut MACROBLOCK,
        rd_cost as *mut RD_STATS,
        bsize,
        ctx,
        &raw mut search_state.best_mode_index,
        &raw mut search_state.best_mbmode,
        yv12_mb.as_mut_ptr(),
        search_state.best_rate_y,
        search_state.best_rate_uv,
        &raw mut search_state.best_skip2,
        winner_mode_count,
    );
    set_mode_eval_params(
        cpi,
        x as *mut MACROBLOCK,
        DEFAULT_EVAL as i32 as MODE_EVAL_TYPE,
    );
    let try_palette: i32 = ((*cpi).oxcf.tool_cfg.enable_palette as i32 != 0
        && av1_allow_palette((*features).allow_screen_content_tools as i32, (*mbmi).bsize) != 0
        && is_inter_mode(search_state.best_mbmode.mode) == 0
        && (*rd_cost).rate != i32::MAX) as i32;
    let mut this_rd_cost: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut this_skippable: i32 = 0;
    if try_palette != 0 {
        this_skippable = av1_search_palette_mode(
            &raw mut search_state.intra_search_state,
            cpi,
            x as *mut MACROBLOCK,
            bsize,
            intra_ref_frame_cost,
            ctx,
            &raw mut this_rd_cost,
            search_state.best_rd,
        );
        if this_rd_cost.rdcost < search_state.best_rd {
            search_state.best_mode_index = THR_DC as i32 as THR_MODES;
            (*mbmi).mv[0].as_int = 0 as u32;
            (*rd_cost).rate = this_rd_cost.rate;
            (*rd_cost).dist = this_rd_cost.dist;
            (*rd_cost).rdcost = this_rd_cost.rdcost;
            search_state.best_rd = (*rd_cost).rdcost;
            search_state.best_mbmode = *mbmi;
            search_state.best_skip2 = 0;
            search_state.best_mode_skippable = this_skippable;
            memcpy(
                (*ctx).tx_type_map as *mut core::ffi::c_void,
                (*xd).tx_type_map as *const core::ffi::c_void,
                ((*ctx).num_4x4_blk as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
            );
        }
    }
    (search_state.best_mbmode).set_skip_mode(0 as u8 as u8);
    if (*cm).current_frame.skip_mode_info.skip_mode_flag != 0
        && (*cpi).oxcf.algo_cfg.sharpness != 3
        && is_comp_ref_allowed(bsize) != 0
    {
        let seg: *const segmentation = &raw mut (*cm).seg;
        let segment_id: u8 = (*mbmi).segment_id() as u8;
        if segfeature_active(
            seg,
            segment_id as u8,
            SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
        ) == 0
        {
            rd_pick_skip_mode(
                rd_cost as *mut RD_STATS,
                &raw mut search_state,
                cpi,
                x as *mut MACROBLOCK,
                bsize,
                yv12_mb.as_mut_ptr(),
            );
        }
    }
    if (search_state.best_mbmode).ref_mv_idx() as i32 != 0
        && !(search_state.best_mbmode.mode as i32 == NEWMV as i32
            || search_state.best_mbmode.mode as i32 == NEW_NEWMV as i32
            || have_nearmv_in_inter_mode(search_state.best_mbmode.mode) != 0)
    {
        (search_state.best_mbmode).set_ref_mv_idx(0 as u8 as u8);
    }
    if search_state.best_mode_index as i32 == THR_INVALID as i32
        || search_state.best_rd >= best_rd_so_far
    {
        (*rd_cost).rate = i32::MAX;
        (*rd_cost).rdcost = i64::MAX as i64;
        return;
    }
    let interp_filter: InterpFilter = (*features).interp_filter;
    if cfg!(debug_assertions) as i32 != 0
        && !(interp_filter as i32 == SWITCHABLE as i32
            || interp_filter as i32
                == search_state.best_mbmode.interp_filters.as_filters.y_filter as i32
            || is_inter_block(&raw mut search_state.best_mbmode) == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"(interp_filter == SWITCHABLE) || (interp_filter == search_state.best_mbmode.interp_filters.as_filters.y_filter) || !is_inter_block(&search_state.best_mbmode)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                as *const core::ffi::c_char,
            6458 as u32,
            (::core::mem::transmute::<
                [u8; 23],
                [core::ffi::c_char; 23],
            >(*b"av1_rd_pick_inter_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(interp_filter as i32 == SWITCHABLE as i32
            || interp_filter as i32
                == search_state.best_mbmode.interp_filters.as_filters.x_filter as i32
            || is_inter_block(&raw mut search_state.best_mbmode) == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"(interp_filter == SWITCHABLE) || (interp_filter == search_state.best_mbmode.interp_filters.as_filters.x_filter) || !is_inter_block(&search_state.best_mbmode)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                as *const core::ffi::c_char,
            6462 as u32,
            (::core::mem::transmute::<
                [u8; 23],
                [core::ffi::c_char; 23],
            >(*b"av1_rd_pick_inter_mode\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*cpi).rc.is_src_frame_alt_ref == 0 && (*sf).inter_sf.adaptive_rd_thresh != 0 {
        av1_update_rd_thresh_fact(
            cm,
            ((*x).thresh_freq_fact).as_mut_ptr() as *mut [i32; 169],
            (*sf).inter_sf.adaptive_rd_thresh,
            bsize,
            search_state.best_mode_index,
            mode_start,
            mode_end,
            THR_DC as i32 as THR_MODES,
            MAX_MODES as i32 as THR_MODES,
        );
    }
    *mbmi = search_state.best_mbmode;
    (*txfm_info).skip_txfm = ((*txfm_info).skip_txfm as i32 | search_state.best_skip2) as u8;
    if (*mbmi).mode as i32 == GLOBALMV as i32 || (*mbmi).mode as i32 == GLOBAL_GLOBALMV as i32 {
        if is_nontrans_global_motion(xd, *((*xd).mi).offset(0)) != 0 {
            let filters: int_interpfilters =
                av1_broadcast_interp_filter(av1_unswitchable_filter(interp_filter));
            if cfg!(debug_assertions) as i32 != 0
                && !((*mbmi).interp_filters.as_int == filters.as_int)
            {
                crate::platform::ferrisma_assert_fail(
                    b"mbmi->interp_filters.as_int == filters.as_int\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                    6481 as u32,
                    (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                        *b"av1_rd_pick_inter_mode\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    (*txfm_info).skip_txfm =
        ((*txfm_info).skip_txfm as i32 | search_state.best_mode_skippable) as u8;
    if cfg!(debug_assertions) as i32 != 0
        && !(search_state.best_mode_index as i32 != THR_INVALID as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"search_state.best_mode_index != THR_INVALID\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            6488 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"av1_rd_pick_inter_mode\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    store_coding_context(x as *mut MACROBLOCK, ctx, search_state.best_mode_skippable);
    if (*mbmi).palette_mode_info.palette_size[1] as i32 > 0 {
        if cfg!(debug_assertions) as i32 != 0 && try_palette == 0 {
            crate::platform::ferrisma_assert_fail(
                b"try_palette\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
                6498 as u32,
                (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                    *b"av1_rd_pick_inter_mode\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        av1_restore_uv_color_map(cpi, x);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_rd_pick_inter_mode_sb_seg_skip"
)]
pub unsafe extern "C-unwind" fn av1_rd_pick_inter_mode_sb_seg_skip(
    cpi: *const AV1_COMP,
    tile_data: *mut TileDataEnc,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    rd_cost: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
    best_rd_so_far: i64,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let features: *const FeatureFlags = &(*cm).features;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let segment_id: u8 = (*mbmi).segment_id() as u8;
    let comp_pred: i32 = 0;
    let mut i: i32 = 0;
    let mut ref_costs_single: [u32; 8] = [0; 8];
    let mut ref_costs_comp: [[u32; 8]; 8] = [[0; 8]; 8];
    let mode_costs: *const ModeCosts = &raw mut (*x).mode_costs;
    let comp_inter_cost: *const i32 =
        ((*mode_costs).comp_inter_cost[av1_get_reference_mode_context(xd) as usize]).as_ptr();
    let mut best_filter: InterpFilter = SWITCHABLE;
    let mut this_rd: i64 = i64::MAX as i64;
    let mut rate2: i32 = 0;
    let distortion2: i64 = 0 as i64;
    av1_collect_neighbors_ref_counts(xd);
    estimate_ref_frame_costs(
        cm,
        xd,
        mode_costs,
        segment_id as i32,
        ref_costs_single.as_mut_ptr(),
        ref_costs_comp.as_mut_ptr() as *mut [u32; 8],
    );
    i = 0;
    while i < REF_FRAMES as i32 {
        (*x).pred_sse[i as usize] = i32::MAX as u32;
        i += 1;
    }
    i = LAST_FRAME as i32;
    while i < REF_FRAMES as i32 {
        (*x).pred_mv_sad[i as usize] = i32::MAX;
        i += 1;
    }
    (*rd_cost).rate = i32::MAX;
    if cfg!(debug_assertions) as i32 != 0
        && segfeature_active(
            &(*cm).seg,
            segment_id as u8,
            SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
        ) == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"segfeature_active(&cm->seg, segment_id, SEG_LVL_SKIP)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            6539 as u32,
            (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                *b"av1_rd_pick_inter_mode_sb_seg_skip\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*mbmi).palette_mode_info.palette_size[0] = 0 as u8;
    (*mbmi).palette_mode_info.palette_size[1] = 0 as u8;
    (*mbmi).filter_intra_mode_info.use_filter_intra = 0 as u8;
    (*mbmi).mode = GLOBALMV as i32 as PREDICTION_MODE;
    (*mbmi).motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    (*mbmi).uv_mode = UV_DC_PRED as i32 as UV_PREDICTION_MODE;
    if segfeature_active(
        &(*cm).seg,
        segment_id as u8,
        SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
    ) != 0
    {
        (*mbmi).ref_frame[0] = get_segdata(
            &(*cm).seg,
            segment_id as i32,
            SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
        ) as MV_REFERENCE_FRAME;
    } else {
        (*mbmi).ref_frame[0] = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
    }
    (*mbmi).ref_frame[1] = NONE_FRAME as i32 as MV_REFERENCE_FRAME;
    (*mbmi).mv[0].as_int = (gm_get_motion_vector(
        &*((*cm).global_motion)
            .as_ptr()
            .offset(*((*mbmi).ref_frame).as_mut_ptr().offset(0) as isize),
        (*features).allow_high_precision_mv as i32,
        bsize,
        mi_col,
        mi_row,
        (*features).cur_frame_force_integer_mv as i32,
    ))
    .as_int;
    (*mbmi).tx_size = max_txsize_lookup[bsize as usize];
    (*x).txfm_search_info.skip_txfm = 1 as u8;
    (*mbmi).set_ref_mv_idx(0 as u8 as u8);
    (*mbmi).motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
    av1_count_overlappable_neighbors(cm, xd);
    if is_motion_variation_allowed_bsize(bsize) != 0 && has_second_ref(mbmi) == 0 {
        let mut pts: [i32; 16] = [0; 16];
        let mut pts_inref: [i32; 16] = [0; 16];
        (*mbmi).num_proj_ref = av1_findSamples(cm, xd, pts.as_mut_ptr(), pts_inref.as_mut_ptr());
        if (*mbmi).num_proj_ref as i32 > 1 {
            (*mbmi).num_proj_ref = av1_selectSamples(
                &raw mut (*((*mbmi).mv).as_mut_ptr().offset(0)).as_mv,
                pts.as_mut_ptr(),
                pts_inref.as_mut_ptr(),
                (*mbmi).num_proj_ref as i32,
                bsize,
            );
        }
    }
    let interp_filter: InterpFilter = (*features).interp_filter;
    set_default_interp_filters(mbmi, interp_filter);
    if interp_filter as i32 != SWITCHABLE as i32 {
        best_filter = interp_filter;
    } else {
        best_filter = EIGHTTAP_REGULAR;
        if av1_is_interp_needed(xd) != 0 {
            let mut rs: i32 = 0;
            let mut best_rs: i32 = i32::MAX;
            i = 0;
            while i < SWITCHABLE_FILTERS as i32 {
                (*mbmi).interp_filters = av1_broadcast_interp_filter(i as InterpFilter);
                rs = av1_get_switchable_rate(
                    x,
                    xd,
                    interp_filter,
                    (*(*cm).seq_params).enable_dual_filter as i32,
                );
                if rs < best_rs {
                    best_rs = rs;
                    best_filter = (*mbmi).interp_filters.as_filters.y_filter as InterpFilter;
                }
                i += 1;
            }
        }
    }
    (*mbmi).interp_filters = av1_broadcast_interp_filter(best_filter);
    rate2 += av1_get_switchable_rate(
        x,
        xd,
        interp_filter,
        (*(*cm).seq_params).enable_dual_filter as i32,
    );
    if (*cm).current_frame.reference_mode as i32 == REFERENCE_MODE_SELECT as i32 {
        rate2 += *comp_inter_cost.offset(comp_pred as isize);
    }
    rate2 = (rate2 as u32).wrapping_add(ref_costs_single[LAST_FRAME as i32 as usize]) as i32 as i32;
    this_rd = (rate2 as i64 * (*x).rdmult as i64 + (1 << 9 >> 1) as i64 >> 9)
        + distortion2 * (1 << RDDIV_BITS) as i64;
    (*rd_cost).rate = rate2;
    (*rd_cost).dist = distortion2;
    (*rd_cost).rdcost = this_rd;
    if this_rd >= best_rd_so_far {
        (*rd_cost).rate = i32::MAX;
        (*rd_cost).rdcost = i64::MAX as i64;
        return;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(interp_filter as i32 == SWITCHABLE as i32
            || interp_filter as i32 == (*mbmi).interp_filters.as_filters.y_filter as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"(interp_filter == SWITCHABLE) || (interp_filter == mbmi->interp_filters.as_filters.y_filter)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8
                as *const core::ffi::c_char,
            6619 as u32,
            (::core::mem::transmute::<
                [u8; 35],
                [core::ffi::c_char; 35],
            >(*b"av1_rd_pick_inter_mode_sb_seg_skip\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*cpi).sf.inter_sf.adaptive_rd_thresh != 0 {
        av1_update_rd_thresh_fact(
            cm,
            ((*x).thresh_freq_fact).as_mut_ptr() as *mut [i32; 169],
            (*cpi).sf.inter_sf.adaptive_rd_thresh,
            bsize,
            THR_GLOBALMV as i32 as THR_MODES,
            THR_INTER_MODE_START as i32 as THR_MODES,
            THR_INTER_MODE_END as i32 as THR_MODES,
            THR_DC as i32 as THR_MODES,
            MAX_MODES as i32 as THR_MODES,
        );
    }
    store_coding_context(x, ctx, 0);
}
#[inline]
unsafe extern "C-unwind" fn calc_target_weighted_pred_above(
    xd: *mut MACROBLOCKD,
    rel_mi_row: i32,
    rel_mi_col: i32,
    op_mi_size: u8,
    dir: i32,
    nb_mi: *mut MB_MODE_INFO,
    fun_ctxt: *mut core::ffi::c_void,
    num_planes: i32,
) {
    let ctxt: *mut calc_target_weighted_pred_ctxt = fun_ctxt as *mut calc_target_weighted_pred_ctxt;
    let bw: i32 = ((*xd).width as i32) << MI_SIZE_LOG2;
    let mask1d: *const u8 = av1_get_obmc_mask((*ctxt).overlap) as *const u8;
    let mut wsrc: *mut i32 = ((*(*ctxt).obmc_buffer).wsrc).offset((rel_mi_col * MI_SIZE) as isize);
    let mut mask: *mut i32 = ((*(*ctxt).obmc_buffer).mask).offset((rel_mi_col * MI_SIZE) as isize);
    let mut tmp: *const u8 = ((*ctxt).tmp).offset((rel_mi_col * MI_SIZE) as isize);
    let is_hbd: i32 = is_cur_buf_hbd(xd) as i32;
    if is_hbd == 0 {
        let mut row: i32 = 0;
        while row < (*ctxt).overlap {
            let m0: u8 = *mask1d.offset(row as isize);
            let m1: u8 = (AOM_BLEND_A64_MAX_ALPHA - m0 as i32) as u8;
            let mut col: i32 = 0;
            while col < op_mi_size as i32 * MI_SIZE {
                *wsrc.offset(col as isize) = (m1 as i32 * *tmp.offset(col as isize) as i32) as i32;
                *mask.offset(col as isize) = m0 as i32;
                col += 1;
            }
            wsrc = wsrc.offset(bw as isize);
            mask = mask.offset(bw as isize);
            tmp = tmp.offset((*ctxt).tmp_stride as isize);
            row += 1;
        }
    } else {
        let mut tmp16: *const u16 = ((tmp as usize) << 1) as *mut u16;
        let mut row_0: i32 = 0;
        while row_0 < (*ctxt).overlap {
            let m0_0: u8 = *mask1d.offset(row_0 as isize);
            let m1_0: u8 = (AOM_BLEND_A64_MAX_ALPHA - m0_0 as i32) as u8;
            let mut col_0: i32 = 0;
            while col_0 < op_mi_size as i32 * MI_SIZE {
                *wsrc.offset(col_0 as isize) =
                    (m1_0 as i32 * *tmp16.offset(col_0 as isize) as i32) as i32;
                *mask.offset(col_0 as isize) = m0_0 as i32;
                col_0 += 1;
            }
            wsrc = wsrc.offset(bw as isize);
            mask = mask.offset(bw as isize);
            tmp16 = tmp16.offset((*ctxt).tmp_stride as isize);
            row_0 += 1;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn calc_target_weighted_pred_left(
    xd: *mut MACROBLOCKD,
    rel_mi_row: i32,
    rel_mi_col: i32,
    op_mi_size: u8,
    dir: i32,
    nb_mi: *mut MB_MODE_INFO,
    fun_ctxt: *mut core::ffi::c_void,
    num_planes: i32,
) {
    let ctxt: *mut calc_target_weighted_pred_ctxt = fun_ctxt as *mut calc_target_weighted_pred_ctxt;
    let bw: i32 = ((*xd).width as i32) << MI_SIZE_LOG2;
    let mask1d: *const u8 = av1_get_obmc_mask((*ctxt).overlap) as *const u8;
    let mut wsrc: *mut i32 =
        ((*(*ctxt).obmc_buffer).wsrc).offset((rel_mi_row * MI_SIZE * bw) as isize);
    let mut mask: *mut i32 =
        ((*(*ctxt).obmc_buffer).mask).offset((rel_mi_row * MI_SIZE * bw) as isize);
    let mut tmp: *const u8 =
        ((*ctxt).tmp).offset((rel_mi_row * MI_SIZE * (*ctxt).tmp_stride) as isize);
    let is_hbd: i32 = is_cur_buf_hbd(xd) as i32;
    if is_hbd == 0 {
        let mut row: i32 = 0;
        while row < op_mi_size as i32 * MI_SIZE {
            let mut col: i32 = 0;
            while col < (*ctxt).overlap {
                let m0: u8 = *mask1d.offset(col as isize);
                let m1: u8 = (AOM_BLEND_A64_MAX_ALPHA - m0 as i32) as u8;
                *wsrc.offset(col as isize) = (*wsrc.offset(col as isize)
                    >> AOM_BLEND_A64_ROUND_BITS)
                    * m0 as i32
                    + ((*tmp.offset(col as isize) as i32) << AOM_BLEND_A64_ROUND_BITS) * m1 as i32;
                *mask.offset(col as isize) =
                    (*mask.offset(col as isize) >> AOM_BLEND_A64_ROUND_BITS) * m0 as i32;
                col += 1;
            }
            wsrc = wsrc.offset(bw as isize);
            mask = mask.offset(bw as isize);
            tmp = tmp.offset((*ctxt).tmp_stride as isize);
            row += 1;
        }
    } else {
        let mut tmp16: *const u16 = ((tmp as usize) << 1) as *mut u16;
        let mut row_0: i32 = 0;
        while row_0 < op_mi_size as i32 * MI_SIZE {
            let mut col_0: i32 = 0;
            while col_0 < (*ctxt).overlap {
                let m0_0: u8 = *mask1d.offset(col_0 as isize);
                let m1_0: u8 = (AOM_BLEND_A64_MAX_ALPHA - m0_0 as i32) as u8;
                *wsrc.offset(col_0 as isize) =
                    (*wsrc.offset(col_0 as isize) >> AOM_BLEND_A64_ROUND_BITS) * m0_0 as i32
                        + ((*tmp16.offset(col_0 as isize) as i32) << AOM_BLEND_A64_ROUND_BITS)
                            * m1_0 as i32;
                *mask.offset(col_0 as isize) =
                    (*mask.offset(col_0 as isize) >> AOM_BLEND_A64_ROUND_BITS) * m0_0 as i32;
                col_0 += 1;
            }
            wsrc = wsrc.offset(bw as isize);
            mask = mask.offset(bw as isize);
            tmp16 = tmp16.offset((*ctxt).tmp_stride as isize);
            row_0 += 1;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn calc_target_weighted_pred(
    cm: *const AV1_COMMON,
    x: *const MACROBLOCK,
    xd: *const MACROBLOCKD,
    above: *const u8,
    above_stride: i32,
    left: *const u8,
    left_stride: i32,
) {
    let bsize: BLOCK_SIZE = (**((*xd).mi).offset(0)).bsize;
    let bw: i32 = ((*xd).width as i32) << MI_SIZE_LOG2;
    let bh: i32 = ((*xd).height as i32) << MI_SIZE_LOG2;
    let obmc_buffer: *const OBMCBuffer = &(*x).obmc_buffer;
    let mask_buf: *mut i32 = (*obmc_buffer).mask;
    let mut wsrc_buf: *mut i32 = (*obmc_buffer).wsrc;
    let is_hbd: i32 = is_cur_buf_hbd(xd) as i32;
    let src_scale: i32 = AOM_BLEND_A64_MAX_ALPHA * AOM_BLEND_A64_MAX_ALPHA;
    if cfg!(debug_assertions) as i32 != 0 && !((*xd).plane[0].subsampling_x == 0) {
        crate::platform::ferrisma_assert_fail(
            b"xd->plane[0].subsampling_x == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            6795 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"calc_target_weighted_pred\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*xd).plane[0].subsampling_y == 0) {
        crate::platform::ferrisma_assert_fail(
            b"xd->plane[0].subsampling_y == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/rdopt.c\0" as *const u8 as *const core::ffi::c_char,
            6796 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"calc_target_weighted_pred\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    memset(
        wsrc_buf as *mut core::ffi::c_void,
        0,
        ((bw * bh) as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    );
    let mut i: i32 = 0;
    while i < bw * bh {
        *mask_buf.offset(i as isize) = AOM_BLEND_A64_MAX_ALPHA as i32;
        i += 1;
    }
    if (*xd).up_available {
        let overlap: i32 = (if (block_size_high[bsize as usize] as i32)
            < block_size_high[BLOCK_64X64 as i32 as usize] as i32
        {
            block_size_high[bsize as usize] as i32
        } else {
            block_size_high[BLOCK_64X64 as i32 as usize] as i32
        }) >> 1;
        let mut ctxt: calc_target_weighted_pred_ctxt = {
            let init = calc_target_weighted_pred_ctxt {
                obmc_buffer: obmc_buffer,
                tmp: above,
                tmp_stride: above_stride,
                overlap: overlap,
            };
            init
        };
        foreach_overlappable_nb_above(
            cm,
            xd as *mut MACROBLOCKD,
            max_neighbor_obmc[mi_size_wide_log2[bsize as usize] as usize],
            Some(calc_target_weighted_pred_above),
            &raw mut ctxt as *mut calc_target_weighted_pred_ctxt as *mut core::ffi::c_void,
        );
    }
    let mut i_0: i32 = 0;
    while i_0 < bw * bh {
        let fresh8 = &raw mut *wsrc_buf.offset(i_0 as isize);
        *fresh8 = (*fresh8 as i32 * AOM_BLEND_A64_MAX_ALPHA) as i32;
        let fresh9 = &raw mut *mask_buf.offset(i_0 as isize);
        *fresh9 = (*fresh9 as i32 * AOM_BLEND_A64_MAX_ALPHA) as i32;
        i_0 += 1;
    }
    if (*xd).left_available {
        let overlap_0: i32 = (if (block_size_wide[bsize as usize] as i32)
            < block_size_wide[BLOCK_64X64 as i32 as usize] as i32
        {
            block_size_wide[bsize as usize] as i32
        } else {
            block_size_wide[BLOCK_64X64 as i32 as usize] as i32
        }) >> 1;
        let mut ctxt_0: calc_target_weighted_pred_ctxt = {
            let init = calc_target_weighted_pred_ctxt {
                obmc_buffer: obmc_buffer,
                tmp: left,
                tmp_stride: left_stride,
                overlap: overlap_0,
            };
            init
        };
        foreach_overlappable_nb_left(
            cm,
            xd as *mut MACROBLOCKD,
            max_neighbor_obmc[mi_size_high_log2[bsize as usize] as usize],
            Some(calc_target_weighted_pred_left),
            &raw mut ctxt_0 as *mut calc_target_weighted_pred_ctxt as *mut core::ffi::c_void,
        );
    }
    if is_hbd == 0 {
        let mut src: *const u8 = (*x).plane[0].src.buf;
        let mut row: i32 = 0;
        while row < bh {
            let mut col: i32 = 0;
            while col < bw {
                *wsrc_buf.offset(col as isize) = *src.offset(col as isize) as i32
                    * src_scale as i32
                    - *wsrc_buf.offset(col as isize);
                col += 1;
            }
            wsrc_buf = wsrc_buf.offset(bw as isize);
            src = src.offset((*x).plane[0].src.stride as isize);
            row += 1;
        }
    } else {
        let mut src_0: *const u16 = (((*x).plane[0].src.buf as usize) << 1) as *mut u16;
        let mut row_0: i32 = 0;
        while row_0 < bh {
            let mut col_0: i32 = 0;
            while col_0 < bw {
                *wsrc_buf.offset(col_0 as isize) = *src_0.offset(col_0 as isize) as i32
                    * src_scale as i32
                    - *wsrc_buf.offset(col_0 as isize);
                col_0 += 1;
            }
            wsrc_buf = wsrc_buf.offset(bw as isize);
            src_0 = src_0.offset((*x).plane[0].src.stride as isize);
            row_0 += 1;
        }
    };
}
