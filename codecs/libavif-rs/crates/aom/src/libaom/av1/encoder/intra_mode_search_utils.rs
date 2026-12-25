/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/intra_mode_search_utils.h: the functions and tables that more than one module uses.

use crate::av1::common::av1_common_int::frame_is_intra_only;
use crate::av1::common::blockd::{av1_allow_palette, av1_get_block_dimensions, get_uv_mode};
use crate::av1::common::common::get_unsigned_bits;
use crate::av1::common::pred_common::{
    av1_get_palette_bsize_ctx, av1_get_palette_cache, av1_get_palette_mode_ctx,
};
use crate::av1::common::reconintra::{
    av1_allow_intrabc, av1_filter_intra_allowed, av1_is_directional_mode, av1_use_angle_delta,
};
use crate::av1::encoder::palette::{av1_palette_color_cost_uv, av1_palette_color_cost_y};
use crate::av1::encoder::tokenize::av1_cost_color_map;
use crate::av1::encoder::types::*;
use crate::types::*;

#[inline]
pub(crate) unsafe extern "C-unwind" fn get_hist_bin_idx(dx: i32, dy: i32) -> i32 {
    let ratio: i32 = dy as i32 * (1 << FIX_PREC_BITS) / dx as i32;
    static thresholds: [i32; 32] = [
        -1334015,
        -441798,
        -261605,
        -183158,
        -138560,
        -109331,
        -88359,
        -72303,
        -59392,
        -48579,
        -39272,
        -30982,
        -23445,
        -16400,
        -9715,
        -3194,
        3227,
        9748,
        16433,
        23478,
        31015,
        39305,
        48611,
        59425,
        72336,
        88392,
        109364,
        138593,
        183191,
        261638,
        441831,
        i32::MAX,
    ];
    let mut lo_idx: i32 = 0;
    let mut hi_idx: i32 = BINS - 1;
    if ratio <= thresholds[7] {
        lo_idx = 0;
        hi_idx = 7;
    } else if ratio <= thresholds[15] {
        lo_idx = 8;
        hi_idx = 15;
    } else if ratio <= thresholds[23] {
        lo_idx = 16;
        hi_idx = 23;
    } else {
        lo_idx = 24;
        hi_idx = 31;
    }
    let mut idx: i32 = lo_idx;
    while idx <= hi_idx {
        if ratio <= thresholds[idx as usize] {
            return idx;
        }
        idx += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
        crate::platform::ferrisma_assert_fail(
            b"0 && \"No valid histogram bin found!\"\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            139 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"get_hist_bin_idx\0"))
                .as_ptr(),
        );
    } else {
    };
    return BINS - 1;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn intra_mode_info_cost_uv(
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

#[inline]
pub(crate) unsafe extern "C-unwind" fn intra_mode_info_cost_y(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    mbmi: *const MB_MODE_INFO,
    bsize: BLOCK_SIZE,
    mode_cost: i32,
    discount_color_cost: i32,
) -> i32 {
    let mut total_rate: i32 = mode_cost;
    let mode_costs: *const ModeCosts = &(*x).mode_costs;
    let use_palette: i32 = ((*mbmi).palette_mode_info.palette_size[0] as i32 > 0) as i32;
    let use_filter_intra: i32 = (*mbmi).filter_intra_mode_info.use_filter_intra as i32;
    let use_intrabc: i32 = (*mbmi).use_intrabc() as i32;
    if cfg!(debug_assertions) as i32 != 0
        && !(((*mbmi).mode as i32 != DC_PRED as i32) as i32
            + use_palette
            + use_intrabc
            + use_filter_intra
            <= 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"((mbmi->mode != DC_PRED) + use_palette + use_intrabc + use_filter_intra) <= 1\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/intra_mode_search_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            516 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"intra_mode_info_cost_y\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let try_palette: i32 = av1_allow_palette(
        (*cpi).common.features.allow_screen_content_tools as i32,
        (*mbmi).bsize,
    ) as i32;
    if try_palette != 0 && (*mbmi).mode as i32 == DC_PRED as i32 {
        let xd: *const MACROBLOCKD = &(*x).e_mbd;
        let bsize_ctx: i32 = av1_get_palette_bsize_ctx(bsize) as i32;
        let mode_ctx: i32 = av1_get_palette_mode_ctx(xd) as i32;
        total_rate += (*mode_costs).palette_y_mode_cost[bsize_ctx as usize][mode_ctx as usize]
            [use_palette as usize];
        if use_palette != 0 {
            let color_map: *const u8 = (*xd).plane[0].color_index_map;
            let mut block_width: i32 = 0;
            let mut block_height: i32 = 0;
            let mut rows: i32 = 0;
            let mut cols: i32 = 0;
            av1_get_block_dimensions(
                bsize,
                0,
                xd,
                &raw mut block_width,
                &raw mut block_height,
                &raw mut rows,
                &raw mut cols,
            );
            let plt_size: i32 = (*mbmi).palette_mode_info.palette_size[0] as i32;
            let mut palette_mode_cost: i32 = (*mode_costs).palette_y_size_cost[bsize_ctx as usize]
                [(plt_size - PALETTE_MIN_SIZE) as usize]
                + write_uniform_cost(plt_size, *color_map.offset(0) as i32);
            let mut color_cache: [u16; 16] = [0; 16];
            let n_cache: i32 = av1_get_palette_cache(xd, 0, color_cache.as_mut_ptr()) as i32;
            palette_mode_cost += av1_palette_color_cost_y(
                &(*mbmi).palette_mode_info,
                color_cache.as_mut_ptr(),
                n_cache,
                (*(*cpi).common.seq_params).bit_depth as i32,
            );
            if discount_color_cost == 0 {
                palette_mode_cost += av1_cost_color_map(
                    x,
                    0,
                    bsize,
                    (*mbmi).tx_size,
                    PALETTE_MAP as i32 as COLOR_MAP_TYPE,
                );
            }
            total_rate += palette_mode_cost;
        }
    }
    if av1_filter_intra_allowed(&(*cpi).common, mbmi) != 0 {
        total_rate +=
            (*mode_costs).filter_intra_cost[(*mbmi).bsize as usize][use_filter_intra as usize];
        if use_filter_intra != 0 {
            total_rate += (*mode_costs).filter_intra_mode_cost
                [(*mbmi).filter_intra_mode_info.filter_intra_mode as usize];
        }
    }
    if av1_is_directional_mode((*mbmi).mode) != 0 {
        if av1_use_angle_delta(bsize) != 0 {
            total_rate += (*mode_costs).angle_delta_cost
                [((*mbmi).mode as i32 - V_PRED as i32) as usize][(MAX_ANGLE_DELTA
                + (*mbmi).angle_delta[PLANE_TYPE_Y as i32 as usize] as i32)
                as usize];
        }
    }
    if av1_allow_intrabc(&(*cpi).common) != 0 {
        total_rate += (*mode_costs).intrabc_cost[use_intrabc as usize];
    }
    return total_rate;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn is_gradient_caching_for_hog_enabled(
    cpi: *const AV1_COMP,
) -> bool {
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    return frame_is_intra_only(&(*cpi).common) != 0
        && (*sf).rt_sf.use_nonrd_pick_mode == 0
        && (*sf).part_sf.partition_search_type as i32 == SEARCH_PARTITION as i32
        && ((*sf).intra_sf.intra_pruning_with_hog != 0
            || (*sf).intra_sf.chroma_intra_pruning_with_hog != 0);
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn is_src_var_for_4x4_sub_blocks_caching_enabled(
    cpi: *const AV1_COMP,
) -> bool {
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    if (*cpi).oxcf.mode as i32 != ALLINTRA as i32 {
        return 0 != 0;
    }
    if (*sf).part_sf.partition_search_type as i32 == SEARCH_PARTITION as i32 {
        return 1 != 0;
    }
    if 1.0f64 - 0.25f64 * (*cpi).oxcf.speed as f64 <= 0 as f64
        || (*sf).rt_sf.use_nonrd_pick_mode != 0 && (*sf).rt_sf.hybrid_intra_pickmode == 0
    {
        return 0 != 0;
    }
    return 1 != 0;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn write_uniform_cost(n: i32, v: i32) -> i32 {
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
