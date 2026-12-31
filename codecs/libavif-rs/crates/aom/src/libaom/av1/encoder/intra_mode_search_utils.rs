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
use crate::av1::common::blockd::{av1_allow_palette, get_uv_mode};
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
use crate::platform::c_assert;
use crate::types::*;

#[forbid(unsafe_code)]
pub(crate) mod core_impl {
    use super::*;

    const HIST_THRESHOLDS: [i32; 32] = [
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

    #[inline]
    pub(crate) fn get_hist_bin_idx(dx: i32, dy: i32) -> i32 {
        let ratio = (dy * (1 << FIX_PREC_BITS)) / dx;
        let (lo_idx, hi_idx) = if ratio <= HIST_THRESHOLDS[7] {
            (0, 7)
        } else if ratio <= HIST_THRESHOLDS[15] {
            (8, 15)
        } else if ratio <= HIST_THRESHOLDS[23] {
            (16, 23)
        } else {
            (24, 31)
        };
        let mut idx = lo_idx;
        while idx <= hi_idx {
            if ratio <= HIST_THRESHOLDS[idx as usize] {
                return idx;
            }
            idx += 1;
        }
        c_assert!(
            false,
            c"0 && \"No valid histogram bin found!\"",
            c"upstream/aom/av1/encoder/intra_mode_search_utils.h",
            139,
            c"get_hist_bin_idx"
        );
        BINS - 1
    }

    #[inline]
    pub(crate) fn write_uniform_cost(n: i32, v: i32) -> i32 {
        let l = get_unsigned_bits(n as u32) as i32;
        let m = (1 << l) - n;
        if l == 0 {
            return 0;
        }
        if v < m {
            (l - 1) * (1 << AV1_PROB_COST_SHIFT)
        } else {
            l * (1 << AV1_PROB_COST_SHIFT)
        }
    }

    #[inline]
    pub(crate) fn is_gradient_caching_for_hog_enabled(
        is_intra_only: bool,
        use_nonrd_pick_mode: i32,
        partition_search_type: PARTITION_SEARCH_TYPE,
        intra_pruning_with_hog: i32,
        chroma_intra_pruning_with_hog: i32,
    ) -> bool {
        is_intra_only
            && use_nonrd_pick_mode == 0
            && partition_search_type as i32 == SEARCH_PARTITION as i32
            && (intra_pruning_with_hog != 0 || chroma_intra_pruning_with_hog != 0)
    }

    #[inline]
    pub(crate) fn is_src_var_for_4x4_sub_blocks_caching_enabled(
        mode: MODE,
        speed: i32,
        partition_search_type: PARTITION_SEARCH_TYPE,
        use_nonrd_pick_mode: i32,
        hybrid_intra_pickmode: i32,
    ) -> bool {
        if mode as i32 != ALLINTRA as i32 {
            return false;
        }
        if partition_search_type as i32 == SEARCH_PARTITION as i32 {
            return true;
        }
        if 1.0f64 - 0.25f64 * speed as f64 <= 0.0f64
            || (use_nonrd_pick_mode != 0 && hybrid_intra_pickmode == 0)
        {
            return false;
        }
        true
    }

    pub(crate) struct IntraModeInfoCostUvInput {
        pub allow_screen_content_tools: i32,
        pub mbmi_bsize: BLOCK_SIZE,
        pub bsize: BLOCK_SIZE,
        pub uv_mode: UV_PREDICTION_MODE,
        pub use_intrabc: i32,
        pub palette_size_y: i32,
        pub palette_size_uv: i32,
        pub angle_delta_uv: i32,
        pub mode_cost: i32,
    }

    #[inline]
    pub(crate) fn intra_mode_info_cost_uv(
        input: &IntraModeInfoCostUvInput,
        palette_uv_mode_cost: &[[i32; 2]; 2],
        palette_uv_size_cost: &[[i32; 7]; 7],
        angle_delta_cost: &[[i32; 7]; 8],
        mut palette_uv_extra_cost: impl FnMut(i32) -> i32,
    ) -> i32 {
        let mut total_rate = input.mode_cost;
        let use_palette = i32::from(input.palette_size_uv > 0);
        c_assert!(
            i32::from(input.uv_mode as i32 != UV_DC_PRED as i32) + use_palette + input.use_intrabc
                <= 1,
            c"((uv_mode != UV_DC_PRED) + use_palette + mbmi->use_intrabc) <= 1",
            c"upstream/aom/av1/encoder/intra_mode_search_utils.h",
            581,
            c"intra_mode_info_cost_uv"
        );
        let try_palette =
            av1_allow_palette(input.allow_screen_content_tools, input.mbmi_bsize) as i32;
        if try_palette != 0 && input.uv_mode as i32 == UV_DC_PRED as i32 {
            total_rate +=
                palette_uv_mode_cost[usize::from(input.palette_size_y > 0)][use_palette as usize];
            if use_palette != 0 {
                let bsize_ctx = av1_get_palette_bsize_ctx(input.bsize) as usize;
                let plt_size = input.palette_size_uv;
                let size_cost =
                    palette_uv_size_cost[bsize_ctx][(plt_size - PALETTE_MIN_SIZE) as usize];
                total_rate += size_cost + palette_uv_extra_cost(plt_size);
            }
        }
        let intra_mode: PREDICTION_MODE = get_uv_mode(input.uv_mode);
        if av1_is_directional_mode(intra_mode) != 0 && av1_use_angle_delta(input.bsize) != 0 {
            total_rate += angle_delta_cost[(intra_mode as i32 - V_PRED as i32) as usize]
                [(input.angle_delta_uv + MAX_ANGLE_DELTA) as usize];
        }
        total_rate
    }

    pub(crate) struct IntraModeInfoCostYInput {
        pub allow_screen_content_tools: i32,
        pub mbmi_bsize: BLOCK_SIZE,
        pub bsize: BLOCK_SIZE,
        pub mode: PREDICTION_MODE,
        pub palette_size_y: i32,
        pub use_filter_intra: i32,
        pub filter_intra_mode: FILTER_INTRA_MODE,
        pub use_intrabc: i32,
        pub angle_delta_y: i32,
        pub mode_cost: i32,
        pub filter_intra_allowed: bool,
        pub allow_intrabc: bool,
    }

    #[inline]
    pub(crate) fn intra_mode_info_cost_y(
        input: &IntraModeInfoCostYInput,
        palette_y_mode_cost: &[[[i32; 2]; 3]; 7],
        palette_y_size_cost: &[[i32; 7]; 7],
        filter_intra_cost: &[[i32; 2]; 22],
        filter_intra_mode_cost: &[i32; 5],
        angle_delta_cost: &[[i32; 7]; 8],
        intrabc_cost: &[i32; 2],
        mut get_palette_mode_ctx: impl FnMut() -> usize,
        mut palette_y_extra_cost: impl FnMut(i32) -> i32,
    ) -> i32 {
        let mut total_rate = input.mode_cost;
        let use_palette = i32::from(input.palette_size_y > 0);
        c_assert!(
            i32::from(input.mode as i32 != DC_PRED as i32)
                + use_palette
                + input.use_intrabc
                + input.use_filter_intra
                <= 1,
            c"((mbmi->mode != DC_PRED) + use_palette + use_intrabc + use_filter_intra) <= 1",
            c"upstream/aom/av1/encoder/intra_mode_search_utils.h",
            516,
            c"intra_mode_info_cost_y"
        );
        let try_palette =
            av1_allow_palette(input.allow_screen_content_tools, input.mbmi_bsize) as i32;
        if try_palette != 0 && input.mode as i32 == DC_PRED as i32 {
            let bsize_ctx = av1_get_palette_bsize_ctx(input.bsize) as usize;
            let mode_ctx = get_palette_mode_ctx();
            total_rate += palette_y_mode_cost[bsize_ctx][mode_ctx][use_palette as usize];
            if use_palette != 0 {
                let plt_size = input.palette_size_y;
                let size_cost =
                    palette_y_size_cost[bsize_ctx][(plt_size - PALETTE_MIN_SIZE) as usize];
                total_rate += size_cost + palette_y_extra_cost(plt_size);
            }
        }
        if input.filter_intra_allowed {
            total_rate +=
                filter_intra_cost[input.mbmi_bsize as usize][input.use_filter_intra as usize];
            if input.use_filter_intra != 0 {
                total_rate += filter_intra_mode_cost[input.filter_intra_mode as usize];
            }
        }
        if av1_is_directional_mode(input.mode) != 0 && av1_use_angle_delta(input.bsize) != 0 {
            total_rate += angle_delta_cost[(input.mode as i32 - V_PRED as i32) as usize]
                [(MAX_ANGLE_DELTA + input.angle_delta_y) as usize];
        }
        if input.allow_intrabc {
            total_rate += intrabc_cost[input.use_intrabc as usize];
        }
        total_rate
    }

    #[inline]
    pub(crate) fn intra_mode_info_cost_uv_base(
        allow_screen_content_tools: i32,
        mbmi: &MB_MODE_INFO,
        bsize: BLOCK_SIZE,
        mode_cost: i32,
        mc: &ModeCosts,
    ) -> (i32, Option<i32>) {
        let input = IntraModeInfoCostUvInput {
            allow_screen_content_tools,
            mbmi_bsize: mbmi.bsize,
            bsize,
            uv_mode: mbmi.uv_mode,
            use_intrabc: mbmi.use_intrabc() as i32,
            palette_size_y: mbmi.palette_mode_info.palette_size[0] as i32,
            palette_size_uv: mbmi.palette_mode_info.palette_size[1] as i32,
            angle_delta_uv: mbmi.angle_delta[PLANE_TYPE_UV as usize] as i32,
            mode_cost,
        };
        let mut need_plt = None;
        let cost = intra_mode_info_cost_uv(
            &input,
            &mc.palette_uv_mode_cost,
            &mc.palette_uv_size_cost,
            &mc.angle_delta_cost,
            |plt| {
                need_plt = Some(plt);
                0
            },
        );
        (cost, need_plt)
    }

    #[inline]
    pub(crate) fn needs_y_palette_ctx(
        allow_screen_content_tools: i32,
        mbmi: &MB_MODE_INFO,
    ) -> bool {
        av1_allow_palette(allow_screen_content_tools, mbmi.bsize) != 0
            && mbmi.mode as i32 == DC_PRED as i32
    }

    #[inline]
    pub(crate) fn intra_mode_info_cost_y_base(
        allow_screen_content_tools: i32,
        mbmi: &MB_MODE_INFO,
        bsize: BLOCK_SIZE,
        mode_cost: i32,
        filter_intra_allowed: bool,
        allow_intrabc: bool,
        palette_mode_ctx: usize,
        mc: &ModeCosts,
    ) -> (i32, Option<i32>) {
        let input = IntraModeInfoCostYInput {
            allow_screen_content_tools,
            mbmi_bsize: mbmi.bsize,
            bsize,
            mode: mbmi.mode,
            palette_size_y: mbmi.palette_mode_info.palette_size[0] as i32,
            use_filter_intra: mbmi.filter_intra_mode_info.use_filter_intra as i32,
            filter_intra_mode: mbmi.filter_intra_mode_info.filter_intra_mode,
            use_intrabc: mbmi.use_intrabc() as i32,
            angle_delta_y: mbmi.angle_delta[PLANE_TYPE_Y as usize] as i32,
            mode_cost,
            filter_intra_allowed,
            allow_intrabc,
        };
        let mut need_plt = None;
        let cost = intra_mode_info_cost_y(
            &input,
            &mc.palette_y_mode_cost,
            &mc.palette_y_size_cost,
            &mc.filter_intra_cost,
            &mc.filter_intra_mode_cost,
            &mc.angle_delta_cost,
            &mc.intrabc_cost,
            || palette_mode_ctx,
            |plt| {
                need_plt = Some(plt);
                0
            },
        );
        (cost, need_plt)
    }

    #[inline]
    pub(crate) fn assert_y_plane_unsampled(sx: i32, sy: i32) {
        c_assert!(
            sx == 0,
            c"IMPLIES(plane == PLANE_TYPE_Y, pd->subsampling_x == 0)",
            c"upstream/aom/av1/common/blockd.h",
            1531,
            c"av1_get_block_dimensions"
        );
        c_assert!(
            sy == 0,
            c"IMPLIES(plane == PLANE_TYPE_Y, pd->subsampling_y == 0)",
            c"upstream/aom/av1/common/blockd.h",
            1532,
            c"av1_get_block_dimensions"
        );
    }

    #[inline]
    pub(crate) fn hog_caching_from_sf(is_intra_only: bool, sf: &SPEED_FEATURES) -> bool {
        is_gradient_caching_for_hog_enabled(
            is_intra_only,
            sf.rt_sf.use_nonrd_pick_mode,
            sf.part_sf.partition_search_type,
            sf.intra_sf.intra_pruning_with_hog,
            sf.intra_sf.chroma_intra_pruning_with_hog,
        )
    }

    #[inline]
    pub(crate) fn src_var_4x4_caching_from_cfg(ox: &AV1EncoderConfig, sf: &SPEED_FEATURES) -> bool {
        is_src_var_for_4x4_sub_blocks_caching_enabled(
            ox.mode,
            ox.speed,
            sf.part_sf.partition_search_type,
            sf.rt_sf.use_nonrd_pick_mode,
            sf.rt_sf.hybrid_intra_pickmode,
        )
    }
}

#[inline]
pub(crate) extern "C-unwind" fn get_hist_bin_idx(dx: i32, dy: i32) -> i32 {
    core_impl::get_hist_bin_idx(dx, dy)
}

// SAFETY: caller guarantees `cpi`, `x`, and `mbmi` point to initialized encoder,
// macroblock, and mode-info structs, and that when UV palette mode is active,
// `(*x).e_mbd.plane[1].color_index_map` and `(*cpi).common.seq_params` are valid
// for reads.
#[inline]
pub(crate) unsafe extern "C-unwind" fn intra_mode_info_cost_uv(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    mbmi: *const MB_MODE_INFO,
    bsize: BLOCK_SIZE,
    mode_cost: i32,
) -> i32 {
    let sct = *(&raw const (*cpi).common.features.allow_screen_content_tools) as i32;
    let mc = &*(&raw const (*x).mode_costs);
    let (mut c, plt) = core_impl::intra_mode_info_cost_uv_base(sct, &*mbmi, bsize, mode_cost, mc);
    if let Some(sz) = plt {
        let (xd, mut cache) = (&raw const (*x).e_mbd, [0u16; 16]);
        let nc = av1_get_palette_cache(xd, 1, cache.as_mut_ptr()) as i32;
        let bd = *(&raw const (**(&raw const (*cpi).common.seq_params)).bit_depth) as i32;
        let c0 = *(*(&raw const (*xd).plane[1].color_index_map)) as i32;
        let (pmi, tx) = (
            &raw const (*mbmi).palette_mode_info,
            *(&raw const (*mbmi).tx_size),
        );
        c += core_impl::write_uniform_cost(sz, c0);
        c += av1_palette_color_cost_uv(pmi, cache.as_mut_ptr(), nc, bd);
        c += av1_cost_color_map(x, 1, bsize, tx, PALETTE_MAP as COLOR_MAP_TYPE);
    }
    c
}

// SAFETY: caller guarantees `cpi`, `x`, and `mbmi` point to initialized encoder,
// macroblock, and mode-info structs, and that when Y palette mode is active,
// `(*x).e_mbd.plane[0].color_index_map` and `(*cpi).common.seq_params` are valid
// for reads.
#[inline]
pub(crate) unsafe extern "C-unwind" fn intra_mode_info_cost_y(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    mbmi: *const MB_MODE_INFO,
    bsize: BLOCK_SIZE,
    mode_cost: i32,
    discount_color_cost: i32,
) -> i32 {
    let (cm, xd) = (&raw const (*cpi).common, &raw const (*x).e_mbd);
    let sct = *(&raw const (*cm).features.allow_screen_content_tools) as i32;
    let pc = if core_impl::needs_y_palette_ctx(sct, &*mbmi) {
        av1_get_palette_mode_ctx(xd) as usize
    } else {
        0
    };
    let (fi, ibc) = (
        av1_filter_intra_allowed(cm, mbmi) != 0,
        av1_allow_intrabc(cm) != 0,
    );
    let mc = &*(&raw const (*x).mode_costs);
    let (mut c, plt) =
        core_impl::intra_mode_info_cost_y_base(sct, &*mbmi, bsize, mode_cost, fi, ibc, pc, mc);
    if let Some(sz) = plt {
        core_impl::assert_y_plane_unsampled(
            *(&raw const (*xd).plane[0].subsampling_x),
            *(&raw const (*xd).plane[0].subsampling_y),
        );
        let mut cache = [0u16; 16];
        let nc = av1_get_palette_cache(xd, 0, cache.as_mut_ptr()) as i32;
        let bd = *(&raw const (**(&raw const (*cm).seq_params)).bit_depth) as i32;
        let c0 = *(*(&raw const (*xd).plane[0].color_index_map)) as i32;
        let (pmi, tx) = (
            &raw const (*mbmi).palette_mode_info,
            *(&raw const (*mbmi).tx_size),
        );
        c += core_impl::write_uniform_cost(sz, c0);
        c += av1_palette_color_cost_y(pmi, cache.as_mut_ptr(), nc, bd);
        if discount_color_cost == 0 {
            c += av1_cost_color_map(x, 0, bsize, tx, PALETTE_MAP as COLOR_MAP_TYPE);
        }
    }
    c
}

// SAFETY: caller guarantees `cpi` points to an initialized `AV1_COMP` whose
// `common` frame type and `sf` speed features are valid for reads.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_gradient_caching_for_hog_enabled(
    cpi: *const AV1_COMP,
) -> bool {
    let io = frame_is_intra_only(&raw const (*cpi).common) != 0;
    core_impl::hog_caching_from_sf(io, &*(&raw const (*cpi).sf))
}

// SAFETY: caller guarantees `cpi` points to an initialized `AV1_COMP` whose
// `oxcf` and `sf` fields are valid for reads.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_src_var_for_4x4_sub_blocks_caching_enabled(
    cpi: *const AV1_COMP,
) -> bool {
    core_impl::src_var_4x4_caching_from_cfg(&*(&raw const (*cpi).oxcf), &*(&raw const (*cpi).sf))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hist_bin_idx_covers_axes_and_quadrants() {
        assert_eq!(core_impl::get_hist_bin_idx(10, 0), 16);
        assert_eq!(core_impl::get_hist_bin_idx(-10, 0), 16);

        for dx in [-100, -17, -4, -1, 1, 4, 17, 100] {
            for dy in [-100, -17, -4, -1, 0, 1, 4, 17, 100] {
                let idx = core_impl::get_hist_bin_idx(dx, dy);
                assert!((0..32).contains(&idx), "dx={dx} dy={dy} -> {idx}");
            }
        }
        assert_eq!(
            core_impl::get_hist_bin_idx(7, 3),
            core_impl::get_hist_bin_idx(-7, -3)
        );
        assert_eq!(
            core_impl::get_hist_bin_idx(3, -9),
            core_impl::get_hist_bin_idx(-3, 9)
        );
    }

    #[test]
    fn uniform_cost_matches_bit_widths() {
        assert_eq!(core_impl::write_uniform_cost(1, 0), 0);
        for v in 0..4 {
            assert_eq!(
                core_impl::write_uniform_cost(4, v),
                2 << AV1_PROB_COST_SHIFT
            );
        }
        assert_eq!(
            core_impl::write_uniform_cost(3, 0),
            1 << AV1_PROB_COST_SHIFT
        );
        assert_eq!(
            core_impl::write_uniform_cost(3, 1),
            2 << AV1_PROB_COST_SHIFT
        );
        assert_eq!(
            core_impl::write_uniform_cost(3, 2),
            2 << AV1_PROB_COST_SHIFT
        );
    }

    #[test]
    fn caching_predicates_follow_speed_and_mode() {
        assert!(!core_impl::is_gradient_caching_for_hog_enabled(
            true,
            0,
            SEARCH_PARTITION as PARTITION_SEARCH_TYPE,
            0,
            0,
        ));
        assert!(core_impl::is_gradient_caching_for_hog_enabled(
            true,
            0,
            SEARCH_PARTITION as PARTITION_SEARCH_TYPE,
            1,
            0,
        ));
        assert!(!core_impl::is_gradient_caching_for_hog_enabled(
            false,
            0,
            SEARCH_PARTITION as PARTITION_SEARCH_TYPE,
            0,
            2,
        ));

        assert!(core_impl::is_src_var_for_4x4_sub_blocks_caching_enabled(
            ALLINTRA as MODE,
            6,
            SEARCH_PARTITION as PARTITION_SEARCH_TYPE,
            0,
            0,
        ));
        assert!(!core_impl::is_src_var_for_4x4_sub_blocks_caching_enabled(
            GOOD as MODE,
            6,
            SEARCH_PARTITION as PARTITION_SEARCH_TYPE,
            0,
            0,
        ));
        assert!(core_impl::is_src_var_for_4x4_sub_blocks_caching_enabled(
            ALLINTRA as MODE,
            2,
            VAR_BASED_PARTITION as PARTITION_SEARCH_TYPE,
            0,
            0,
        ));
        assert!(!core_impl::is_src_var_for_4x4_sub_blocks_caching_enabled(
            ALLINTRA as MODE,
            6,
            VAR_BASED_PARTITION as PARTITION_SEARCH_TYPE,
            0,
            0,
        ));
    }

    #[test]
    fn intra_mode_info_cost_y_and_uv_accumulate_flags() {
        let mut angle_costs = [[0i32; 7]; 8];
        angle_costs[0][(2 + MAX_ANGLE_DELTA) as usize] = 55;
        let y_in = core_impl::IntraModeInfoCostYInput {
            allow_screen_content_tools: 0,
            mbmi_bsize: BLOCK_8X8 as BLOCK_SIZE,
            bsize: BLOCK_8X8 as BLOCK_SIZE,
            mode: V_PRED as PREDICTION_MODE,
            palette_size_y: 0,
            use_filter_intra: 0,
            filter_intra_mode: 0,
            use_intrabc: 0,
            angle_delta_y: 2,
            mode_cost: 100,
            filter_intra_allowed: false,
            allow_intrabc: false,
        };
        assert_eq!(
            core_impl::intra_mode_info_cost_y(
                &y_in,
                &[[[0; 2]; 3]; 7],
                &[[0; 7]; 7],
                &[[0; 2]; 22],
                &[0; 5],
                &angle_costs,
                &[0; 2],
                || 0,
                |_| 0,
            ),
            155
        );

        let uv_in = core_impl::IntraModeInfoCostUvInput {
            allow_screen_content_tools: 1,
            mbmi_bsize: BLOCK_8X8 as BLOCK_SIZE,
            bsize: BLOCK_8X8 as BLOCK_SIZE,
            uv_mode: UV_DC_PRED as UV_PREDICTION_MODE,
            use_intrabc: 0,
            palette_size_y: 0,
            palette_size_uv: 3,
            angle_delta_uv: 0,
            mode_cost: 80,
        };
        let pal_mode_cost = [[10, 25], [12, 30]];
        let mut pal_size_cost = [[0i32; 7]; 7];
        let bsize_ctx = av1_get_palette_bsize_ctx(BLOCK_8X8 as BLOCK_SIZE) as usize;
        pal_size_cost[bsize_ctx][(3 - PALETTE_MIN_SIZE) as usize] = 40;
        assert_eq!(
            core_impl::intra_mode_info_cost_uv(
                &uv_in,
                &pal_mode_cost,
                &pal_size_cost,
                &angle_costs,
                |sz| sz * 10,
            ),
            80 + 25 + 40 + 30
        );
    }
}
