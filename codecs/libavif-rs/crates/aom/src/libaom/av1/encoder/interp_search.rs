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

use crate::av1::common::av1_common_int::{av1_num_planes, get_ref_scale_factors_const};
use crate::av1::common::blockd::{
    compound_ref0_mode, compound_ref1_mode, has_second_ref, have_newmv_in_inter_mode,
    is_inter_block, is_intrabc_block,
};
use crate::av1::common::common_data::{block_size_high, block_size_wide, mi_size_wide_log2};
use crate::av1::common::filter::{av1_broadcast_interp_filter, reset_interp_filter_allowed_mask};
use crate::av1::common::pred_common::av1_get_pred_context_switchable_interp;
use crate::av1::common::reconinter::{
    av1_is_interp_needed, clamp_mv_to_umv_border_sb, set_default_interp_filters,
};
use crate::av1::common::scale::av1_is_scaled;
use crate::av1::encoder::encoder::{get_chessboard_index, get_frame_update_type};
use crate::av1::encoder::model_rd::model_rd_sb_fn;
use crate::av1::encoder::rd::{av1_init_rd_stats, av1_merge_rd_stats};
use crate::av1::encoder::rdopt_utils::{restore_dst_buf, swap_dst_buf};
use crate::av1::encoder::reconinter_enc::av1_enc_build_inter_predictor;
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::abs;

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
