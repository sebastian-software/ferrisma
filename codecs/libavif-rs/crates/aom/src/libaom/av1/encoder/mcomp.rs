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

// Ported from upstream/aom/av1/encoder/mcomp.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::avg::{aom_int_pro_col_c, aom_int_pro_row_c, aom_vector_var_c};
use crate::aom_dsp::variance::{
    aom_comp_avg_pred_c, aom_comp_mask_pred_c, aom_highbd_comp_avg_pred_c,
    aom_highbd_comp_mask_pred_c,
};
use crate::aom_mem::aom_mem::{aom_free, aom_malloc};
use crate::av1::common::mvref_common::av1_selectSamples;
use crate::av1::common::reconinter::av1_setup_pre_planes;
use crate::av1::common::warped_motion::av1_find_projection;
use crate::av1::encoder::hash_motion::{
    av1_get_block_hash_value, av1_hash_get_first_iterator, av1_hash_table_count,
};
use crate::av1::encoder::rd::av1_get_scaled_ref_frame;
use crate::av1::encoder::reconinter_enc::{
    aom_comp_avg_upsampled_pred_c, aom_comp_mask_upsampled_pred,
    aom_highbd_comp_avg_upsampled_pred_c, aom_highbd_comp_mask_upsampled_pred,
    aom_highbd_upsampled_pred_c, aom_upsampled_pred_c, av1_enc_build_inter_predictor,
};
use crate::av1::encoder::types::*;
use crate::third_party::vector::vector::{aom_iterator_get, aom_iterator_increment};
use crate::types::*;
use libc::{abs, memcpy};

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
unsafe extern "C-unwind" fn convert_fullmv_to_mv(mv: *mut int_mv) {
    (*mv).as_mv = get_mv_from_fullmv(&raw mut (*mv).as_fullmv);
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
unsafe extern "C-unwind" fn clamp_fullmv(mv: *mut FULLPEL_MV, mv_limits: *const FullMvLimits) {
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
unsafe extern "C-unwind" fn is_intrabc_block(mbmi: *const MB_MODE_INFO) -> i32 {
    return (*mbmi).use_intrabc() as i32;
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
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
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
unsafe extern "C-unwind" fn av1_set_ms_compound_refs(
    ms_buffers: *mut MSBuffers,
    second_pred: *const u8,
    mask: *const u8,
    mask_stride: i32,
    invert_mask: i32,
) {
    (*ms_buffers).second_pred = second_pred;
    (*ms_buffers).mask = mask;
    (*ms_buffers).mask_stride = mask_stride;
    (*ms_buffers).inv_mask = invert_mask;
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
unsafe extern "C-unwind" fn av1_set_mv_search_method(
    ms_params: *mut FULLPEL_MOTION_SEARCH_PARAMS,
    search_sites: *const search_site_config,
    search_method: SEARCH_METHODS,
) {
    (*ms_params).search_method = search_method;
    (*ms_params).search_sites = &*search_sites.offset(
        *core::ptr::addr_of!(search_method_lookup)
            .cast::<SEARCH_METHODS>()
            .offset((*ms_params).search_method as isize) as isize,
    ) as *const search_site_config;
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
unsafe extern "C-unwind" fn av1_use_hash_me(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).common.features.allow_screen_content_tools as i32 != 0
        && (*cpi).common.features.allow_intrabc as i32 != 0
        && frame_is_intra_only(&(*cpi).common) != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn cond_cost_list_const(
    cpi: *const AV1_COMP,
    cost_list: *const i32,
) -> *const i32 {
    let use_cost_list: i32 = ((*cpi).sf.mv_sf.subpel_search_method as i32 != SUBPEL_TREE as i32
        && (*cpi).sf.mv_sf.use_fullpel_costlist != 0) as i32;
    return if use_cost_list != 0 {
        cost_list
    } else {
        0 as *const i32
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_get_mv_joint(mv: *const MV) -> MV_JOINT_TYPE {
    return (((*mv).col != 0) as i32 | (((*mv).row != 0) as i32) << 1) as MV_JOINT_TYPE;
}
#[inline]
unsafe extern "C-unwind" fn init_mv_cost_params(
    mv_cost_params: *mut MV_COST_PARAMS,
    mv_costs: *const MvCosts,
    ref_mv: *const MV,
    errorperbit: i32,
    sadperbit: i32,
) {
    (*mv_cost_params).ref_mv = ref_mv;
    (*mv_cost_params).full_ref_mv = get_fullmv_from_mv(ref_mv);
    (*mv_cost_params).mv_cost_type = MV_COST_ENTROPY as i32 as MV_COST_TYPE;
    (*mv_cost_params).error_per_bit = errorperbit;
    (*mv_cost_params).sad_per_bit = sadperbit;
    if !mv_costs.is_null() {
        (*mv_cost_params).mvjcost = ((*mv_costs).nmv_joint_cost).as_ptr();
        (*mv_cost_params).mvcost[0] = *((*mv_costs).mv_cost_stack).offset(0);
        (*mv_cost_params).mvcost[1] = *((*mv_costs).mv_cost_stack).offset(1);
    }
}
#[inline]
unsafe extern "C-unwind" fn init_ms_buffers(ms_buffers: *mut MSBuffers, x: *const MACROBLOCK) {
    (*ms_buffers).ref_0 = &*((*((*x).e_mbd.plane).as_ptr().offset(0)).pre)
        .as_ptr()
        .offset(0) as *const buf_2d;
    (*ms_buffers).src = &(*((*x).plane).as_ptr().offset(0)).src;
    av1_set_ms_compound_refs(ms_buffers, 0 as *const u8, 0 as *const u8, 0, 0);
    (*ms_buffers).wsrc = (*x).obmc_buffer.wsrc;
    (*ms_buffers).obmc_mask = (*x).obmc_buffer.mask;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_init_obmc_buffer")]
pub unsafe extern "C-unwind" fn av1_init_obmc_buffer(obmc_buffer: *mut OBMCBuffer) {
    (*obmc_buffer).wsrc = 0 as *mut i32;
    (*obmc_buffer).mask = 0 as *mut i32;
    (*obmc_buffer).above_pred = 0 as *mut u8;
    (*obmc_buffer).left_pred = 0 as *mut u8;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_make_default_fullpel_ms_params"
)]
pub unsafe extern "C-unwind" fn av1_make_default_fullpel_ms_params(
    ms_params: *mut FULLPEL_MOTION_SEARCH_PARAMS,
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    ref_mv: *const MV,
    start_mv: FULLPEL_MV,
    search_sites: *const search_site_config,
    search_method: SEARCH_METHODS,
    fine_search_interval: i32,
) {
    let mv_sf: *const MV_SPEED_FEATURES = &(*cpi).sf.mv_sf;
    let is_key_frame: i32 = ((*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize]
        as i32
        == KF_UPDATE as i32) as i32;
    (*ms_params).bsize = bsize;
    (*ms_params).vfp = &raw mut *((*(*cpi).ppi).fn_ptr).as_mut_ptr().offset(bsize as isize)
        as *mut aom_variance_fn_ptr_t;
    init_ms_buffers(&raw mut (*ms_params).ms_buffers, x);
    av1_set_mv_search_method(ms_params, search_sites, search_method);
    (*ms_params).mesh_patterns[0] = ((*mv_sf).mesh_patterns).as_ptr() as *const MESH_PATTERN;
    (*ms_params).mesh_patterns[1] =
        ((*mv_sf).intrabc_mesh_patterns).as_ptr() as *const MESH_PATTERN;
    (*ms_params).force_mesh_thresh = (*mv_sf).exhaustive_searches_thresh;
    (*ms_params).prune_mesh_search =
        if (*cpi).sf.mv_sf.prune_mesh_search as u32 == PRUNE_MESH_SEARCH_LVL_2 as i32 as u32 {
            1
        } else {
            0
        };
    (*ms_params).mesh_search_mv_diff_threshold = 4;
    (*ms_params).run_mesh_search = 0;
    (*ms_params).fine_search_interval = fine_search_interval;
    (*ms_params).is_intra_mode = 0;
    (*ms_params).fast_obmc_search = (*mv_sf).obmc_full_pixel_search_level;
    (*ms_params).mv_limits = (*x).mv_limits;
    av1_set_mv_search_range(&raw mut (*ms_params).mv_limits, ref_mv);
    if (*cpi).oxcf.algo_cfg.sharpness == 3 {
        let top_margin: i32 = (*x).e_mbd.mi_row * MI_SIZE + 8;
        let left_margin: i32 = (*x).e_mbd.mi_col * MI_SIZE + 8;
        let mut bottom_margin: i32 =
            (*cpi).common.height - mi_size_high[bsize as usize] as i32 * MI_SIZE - top_margin + 16;
        let mut right_margin: i32 =
            (*cpi).common.width - mi_size_wide[bsize as usize] as i32 * MI_SIZE - left_margin + 16;
        bottom_margin = if bottom_margin > -top_margin {
            bottom_margin
        } else {
            -top_margin
        };
        right_margin = if right_margin > -left_margin {
            right_margin
        } else {
            -left_margin
        };
        let mv_limits: *mut FullMvLimits = &raw mut (*ms_params).mv_limits;
        (*mv_limits).row_min = if (*mv_limits).row_min > -top_margin {
            (*mv_limits).row_min
        } else {
            -top_margin
        };
        (*mv_limits).row_max = if (*mv_limits).row_max < bottom_margin {
            (*mv_limits).row_max
        } else {
            bottom_margin
        };
        (*mv_limits).col_min = if (*mv_limits).col_min > -left_margin {
            (*mv_limits).col_min
        } else {
            -left_margin
        };
        (*mv_limits).col_max = if (*mv_limits).col_max < right_margin {
            (*mv_limits).col_max
        } else {
            right_margin
        };
    }
    init_mv_cost_params(
        &raw mut (*ms_params).mv_cost_params,
        (*x).mv_costs,
        ref_mv,
        (*x).errorperbit,
        (*x).sadperbit,
    );
    (*ms_params).sdf = (*(*ms_params).vfp).sdf;
    (*ms_params).sdx4df = (*(*ms_params).vfp).sdx4df;
    (*ms_params).sdx3df = (*(*ms_params).vfp).sdx3df;
    if (*mv_sf).use_downsampled_sad == 2 && block_size_high[bsize as usize] as i32 >= 16 {
        if cfg!(debug_assertions) as i32 != 0 && ((*(*ms_params).vfp).sdsf).is_none() {
            crate::platform::ferrisma_assert_fail(
                b"ms_params->vfp->sdsf != NULL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
                132 as u32,
                (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                    *b"av1_make_default_fullpel_ms_params\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*ms_params).sdf = (*(*ms_params).vfp).sdsf;
        if cfg!(debug_assertions) as i32 != 0 && ((*(*ms_params).vfp).sdsx4df).is_none() {
            crate::platform::ferrisma_assert_fail(
                b"ms_params->vfp->sdsx4df != NULL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
                134 as u32,
                (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                    *b"av1_make_default_fullpel_ms_params\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*ms_params).sdx4df = (*(*ms_params).vfp).sdsx4df;
        (*ms_params).sdx3df = (*(*ms_params).vfp).sdsx4df;
    } else if (*mv_sf).use_downsampled_sad == 1
        && block_size_high[bsize as usize] as i32 >= 16
        && is_key_frame == 0
    {
        let mut start_mv_clamped: FULLPEL_MV = start_mv;
        clamp_fullmv(&raw mut start_mv_clamped, &raw mut (*ms_params).mv_limits);
        let ref_0: *const buf_2d = (*ms_params).ms_buffers.ref_0;
        let ref_stride: i32 = (*ref_0).stride;
        let best_address: *const u8 = get_buf_from_fullmv(ref_0, &raw mut start_mv_clamped);
        let src: *const buf_2d = (*ms_params).ms_buffers.src;
        let src_buf: *const u8 = (*src).buf;
        let src_stride: i32 = (*src).stride;
        let mut start_mv_sad_even_rows: u32 = 0;
        let mut start_mv_sad_odd_rows: u32 = 0;
        if cfg!(debug_assertions) as i32 != 0 && ((*(*ms_params).vfp).sdsf).is_none() {
            crate::platform::ferrisma_assert_fail(
                b"ms_params->vfp->sdsf != NULL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
                152 as u32,
                (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                    *b"av1_make_default_fullpel_ms_params\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        start_mv_sad_even_rows = ((*(*ms_params).vfp).sdsf).expect("non-null function pointer")(
            src_buf,
            src_stride,
            best_address,
            ref_stride,
        );
        start_mv_sad_odd_rows = ((*(*ms_params).vfp).sdsf).expect("non-null function pointer")(
            src_buf.offset(src_stride as isize),
            src_stride,
            best_address.offset(ref_stride as isize),
            ref_stride,
        );
        let odd_to_even_diff_sad: i32 =
            abs(start_mv_sad_even_rows as i32 - start_mv_sad_odd_rows as i32) as i32;
        let mult_thresh: i32 = 4;
        if odd_to_even_diff_sad * mult_thresh < start_mv_sad_even_rows as i32 {
            (*ms_params).sdf = (*(*ms_params).vfp).sdsf;
            if cfg!(debug_assertions) as i32 != 0 && ((*(*ms_params).vfp).sdsx4df).is_none() {
                crate::platform::ferrisma_assert_fail(
                    b"ms_params->vfp->sdsx4df != NULL\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
                    166 as u32,
                    (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                        *b"av1_make_default_fullpel_ms_params\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*ms_params).sdx4df = (*(*ms_params).vfp).sdsx4df;
            (*ms_params).sdx3df = (*(*ms_params).vfp).sdsx4df;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_ms_to_intra_mode"
)]
pub unsafe extern "C-unwind" fn av1_set_ms_to_intra_mode(
    ms_params: *mut FULLPEL_MOTION_SEARCH_PARAMS,
    dv_costs: *const IntraBCMVCosts,
) {
    (*ms_params).is_intra_mode = 1;
    let mv_cost_params: *mut MV_COST_PARAMS = &raw mut (*ms_params).mv_cost_params;
    (*mv_cost_params).mvjcost = ((*dv_costs).joint_mv).as_ptr();
    (*mv_cost_params).mvcost[0] = (*dv_costs).dv_costs[0];
    (*mv_cost_params).mvcost[1] = (*dv_costs).dv_costs[1];
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_make_default_subpel_ms_params"
)]
pub unsafe extern "C-unwind" fn av1_make_default_subpel_ms_params(
    ms_params: *mut SUBPEL_MOTION_SEARCH_PARAMS,
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
    ref_mv: *const MV,
    cost_list: *const i32,
) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    (*ms_params).allow_hp = (*cm).features.allow_high_precision_mv as i32;
    (*ms_params).forced_stop = (*cpi).sf.mv_sf.subpel_force_stop;
    (*ms_params).iters_per_step = (*cpi).sf.mv_sf.subpel_iters_per_step;
    (*ms_params).cost_list = cond_cost_list_const(cpi, cost_list);
    av1_set_subpel_mv_search_range(&raw mut (*ms_params).mv_limits, &(*x).mv_limits, ref_mv);
    if (*cpi).oxcf.algo_cfg.sharpness == 3 {
        let top_margin: i32 = ((*x).e_mbd.mi_row * (1 << 2) + 8) * 8;
        let left_margin: i32 = ((*x).e_mbd.mi_col * (1 << 2) + 8) * 8;
        let mut bottom_margin: i32 = ((*cpi).common.height
            - mi_size_high[bsize as usize] as i32 * (1 << 2)
            - (*x).e_mbd.mi_row * (1 << 2)
            + 8)
            * 8;
        let mut right_margin: i32 = ((*cpi).common.width
            - mi_size_wide[bsize as usize] as i32 * (1 << 2)
            - (*x).e_mbd.mi_col * (1 << 2)
            + 8)
            * 8;
        bottom_margin = if bottom_margin > -top_margin {
            bottom_margin
        } else {
            -top_margin
        };
        right_margin = if right_margin > -left_margin {
            right_margin
        } else {
            -left_margin
        };
        let mv_limits: *mut SubpelMvLimits = &raw mut (*ms_params).mv_limits;
        (*mv_limits).row_min = if (*mv_limits).row_min > -top_margin {
            (*mv_limits).row_min
        } else {
            -top_margin
        };
        (*mv_limits).row_max = if (*mv_limits).row_max < bottom_margin {
            (*mv_limits).row_max
        } else {
            bottom_margin
        };
        (*mv_limits).col_min = if (*mv_limits).col_min > -left_margin {
            (*mv_limits).col_min
        } else {
            -left_margin
        };
        (*mv_limits).col_max = if (*mv_limits).col_max < right_margin {
            (*mv_limits).col_max
        } else {
            right_margin
        };
    }
    init_mv_cost_params(
        &raw mut (*ms_params).mv_cost_params,
        (*x).mv_costs,
        ref_mv,
        (*x).errorperbit,
        (*x).sadperbit,
    );
    (*ms_params).var_params.vfp = &raw mut *((*(*cpi).ppi).fn_ptr)
        .as_mut_ptr()
        .offset(bsize as isize) as *mut aom_variance_fn_ptr_t;
    (*ms_params).var_params.subpel_search_type = (*cpi).sf.mv_sf.use_accurate_subpel_search;
    (*ms_params).var_params.w = block_size_wide[bsize as usize] as i32;
    (*ms_params).var_params.h = block_size_high[bsize as usize] as i32;
    let ms_buffers: *mut MSBuffers = &raw mut (*ms_params).var_params.ms_buffers;
    init_ms_buffers(ms_buffers, x);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_mv_search_range"
)]
pub unsafe extern "C-unwind" fn av1_set_mv_search_range(
    mv_limits: *mut FullMvLimits,
    mv: *const MV,
) {
    let mut col_min: i32 = ((*mv).col as i32 + 7 >> 3) - MAX_FULL_PEL_VAL;
    let mut row_min: i32 = ((*mv).row as i32 + 7 >> 3) - MAX_FULL_PEL_VAL;
    let mut col_max: i32 = ((*mv).col as i32 >> 3) + MAX_FULL_PEL_VAL;
    let mut row_max: i32 = ((*mv).row as i32 >> 3) + MAX_FULL_PEL_VAL;
    col_min = if col_min > (-(1 << 14) >> 3) + 1 {
        col_min
    } else {
        (-(1 << 14) >> 3) + 1
    };
    row_min = if row_min > (-(1 << 14) >> 3) + 1 {
        row_min
    } else {
        (-(1 << 14) >> 3) + 1
    };
    col_max = if col_max < (1 << 14 >> 3) - 1 {
        col_max
    } else {
        (1 << 14 >> 3) - 1
    };
    row_max = if row_max < (1 << 14 >> 3) - 1 {
        row_max
    } else {
        (1 << 14 >> 3) - 1
    };
    (*mv_limits).col_min = if (*mv_limits).col_min > col_min {
        (*mv_limits).col_min
    } else {
        col_min
    };
    (*mv_limits).col_max = if (*mv_limits).col_max < col_max {
        (*mv_limits).col_max
    } else {
        col_max
    };
    (*mv_limits).row_min = if (*mv_limits).row_min > row_min {
        (*mv_limits).row_min
    } else {
        row_min
    };
    (*mv_limits).row_max = if (*mv_limits).row_max < row_max {
        (*mv_limits).row_max
    } else {
        row_max
    };
    (*mv_limits).col_max = if (*mv_limits).col_min > (*mv_limits).col_max {
        (*mv_limits).col_min
    } else {
        (*mv_limits).col_max
    };
    (*mv_limits).row_max = if (*mv_limits).row_min > (*mv_limits).row_max {
        (*mv_limits).row_min
    } else {
        (*mv_limits).row_max
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_init_search_range")]
pub extern "C-unwind" fn av1_init_search_range(mut size: i32) -> i32 {
    let mut sr: i32 = 0;
    size = if 16 > size { 16 } else { size };
    while size << sr < MAX_FULL_PEL_VAL {
        sr += 1;
    }
    sr = if sr < 11 - 2 { sr } else { 11 - 2 };
    return sr;
}
pub const SSE_LAMBDA_LOWRES: i32 = 2;
pub const SAD_LAMBDA_LOWRES: i32 = 32;
pub const SSE_LAMBDA_MIDRES: i32 = 0;
pub const SAD_LAMBDA_MIDRES: i32 = 15;
pub const SSE_LAMBDA_HDRES: i32 = 1;
pub const SAD_LAMBDA_HDRES: i32 = 8;
#[inline]
unsafe extern "C-unwind" fn mv_cost(
    mv: *const MV,
    joint_cost: *const i32,
    comp_cost: *const *const i32,
) -> i32 {
    return *joint_cost.offset(av1_get_mv_joint(mv) as isize)
        + *(*comp_cost.offset(0)).offset((*mv).row as isize)
        + *(*comp_cost.offset(1)).offset((*mv).col as isize);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_mv_bit_cost")]
pub unsafe extern "C-unwind" fn av1_mv_bit_cost(
    mv: *const MV,
    ref_mv: *const MV,
    mvjcost: *const i32,
    mvcost: *const *mut i32,
    weight: i32,
) -> i32 {
    let diff: MV = {
        let init = mv {
            row: ((*mv).row as i32 - (*ref_mv).row as i32) as i16,
            col: ((*mv).col as i32 - (*ref_mv).col as i32) as i16,
        };
        init
    };
    return mv_cost(&diff, mvjcost, mvcost as *const *const i32) * weight + (1 << 7 >> 1) >> 7;
}
#[inline]
unsafe extern "C-unwind" fn mv_err_cost(
    mv: *const MV,
    ref_mv: *const MV,
    mvjcost: *const i32,
    mvcost: *const *const i32,
    error_per_bit: i32,
    mv_cost_type: MV_COST_TYPE,
) -> i32 {
    let diff: MV = {
        let init = mv {
            row: ((*mv).row as i32 - (*ref_mv).row as i32) as i16,
            col: ((*mv).col as i32 - (*ref_mv).col as i32) as i16,
        };
        init
    };
    let abs_diff: MV = {
        let init = mv {
            row: abs(diff.row as i32) as i16,
            col: abs(diff.col as i32) as i16,
        };
        init
    };
    match mv_cost_type as i32 {
        0 => {
            if !mvcost.is_null() {
                return (mv_cost(&diff, mvjcost, mvcost) as i64 * error_per_bit as i64
                    + ((1 as i64) << 7 + 9 - 6 + 4 >> 1)
                    >> 7 + 9 - 6 + 4) as i32;
            }
            return 0;
        }
        1 => {
            return SSE_LAMBDA_LOWRES * (abs_diff.row as i32 + abs_diff.col as i32) >> 3;
        }
        2 => {
            return SSE_LAMBDA_MIDRES * (abs_diff.row as i32 + abs_diff.col as i32) >> 3;
        }
        3 => {
            return SSE_LAMBDA_HDRES * (abs_diff.row as i32 + abs_diff.col as i32) >> 3;
        }
        4 => return 0,
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid rd_cost_type\"\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
                    339 as u32,
                    (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(
                        *b"mv_err_cost\0",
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
unsafe extern "C-unwind" fn mv_err_cost_(
    mv: *const MV,
    mv_cost_params: *const MV_COST_PARAMS,
) -> i32 {
    if (*mv_cost_params).mv_cost_type as i32 == MV_COST_NONE as i32 {
        return 0;
    }
    return mv_err_cost(
        mv,
        (*mv_cost_params).ref_mv,
        (*mv_cost_params).mvjcost,
        ((*mv_cost_params).mvcost).as_ptr(),
        (*mv_cost_params).error_per_bit,
        (*mv_cost_params).mv_cost_type,
    );
}
#[inline]
unsafe extern "C-unwind" fn mvsad_err_cost(
    mv: *const FULLPEL_MV,
    ref_mv: *const FULLPEL_MV,
    mvjcost: *const i32,
    mvcost: *const *const i32,
    sad_per_bit: i32,
    mv_cost_type: MV_COST_TYPE,
) -> i32 {
    let diff: MV = {
        let init = mv {
            row: (((*mv).row as i32 - (*ref_mv).row as i32) * 8) as i16,
            col: (((*mv).col as i32 - (*ref_mv).col as i32) * 8) as i16,
        };
        init
    };
    match mv_cost_type as i32 {
        0 => {
            return ((mv_cost(&diff, mvjcost, mvcost) as u32)
                .wrapping_mul(sad_per_bit as u32)
                .wrapping_add((1 << 9 >> 1) as u32)
                >> 9) as i32;
        }
        1 => {
            return SAD_LAMBDA_LOWRES * (abs(diff.row as i32) + abs(diff.col as i32)) >> 3;
        }
        2 => {
            return SAD_LAMBDA_MIDRES * (abs(diff.row as i32) + abs(diff.col as i32)) >> 3;
        }
        3 => {
            return SAD_LAMBDA_HDRES * (abs(diff.row as i32) + abs(diff.col as i32)) >> 3;
        }
        4 => return 0,
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid rd_cost_type\"\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
                    375 as u32,
                    (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                        *b"mvsad_err_cost\0",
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
unsafe extern "C-unwind" fn mvsad_err_cost_(
    mv: *const FULLPEL_MV,
    mv_cost_params: *const MV_COST_PARAMS,
) -> i32 {
    return mvsad_err_cost(
        mv,
        &(*mv_cost_params).full_ref_mv,
        (*mv_cost_params).mvjcost,
        ((*mv_cost_params).mvcost).as_ptr(),
        (*mv_cost_params).sad_per_bit,
        (*mv_cost_params).mv_cost_type,
    );
}
pub const MAX_PATTERN_SCALES: i32 = 11;
pub const MAX_PATTERN_CANDIDATES: i32 = 8;
pub const PATTERN_CANDIDATES_REF: i32 = 3;
unsafe extern "C-unwind" fn init_dsmotion_compensation(
    cfg: *mut search_site_config,
    stride: i32,
    level: i32,
) {
    let mut num_search_steps: i32 = 0;
    let mut stage_index: i32 = MAX_MVSEARCH_STEPS - 1;
    (*cfg).site[stage_index as usize][0].mv.row = 0 as i16;
    (*cfg).site[stage_index as usize][0].mv.col = (*cfg).site[stage_index as usize][0].mv.row;
    (*cfg).site[stage_index as usize][0].offset = 0;
    (*cfg).stride = stride;
    let first_step: i32 = if level > 0 {
        MAX_FIRST_STEP / 4
    } else {
        MAX_FIRST_STEP
    };
    let mut radius: i32 = first_step;
    while radius > 0 {
        let num_search_pts: i32 = 8;
        let search_site_mvs: [FULLPEL_MV; 13] = [
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -radius as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: radius as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: -radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -radius as i16,
                    col: -radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: radius as i16,
                    col: radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -radius as i16,
                    col: radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: radius as i16,
                    col: -radius as i16,
                };
                init
            },
            fullpel_mv { row: 0, col: 0 },
            fullpel_mv { row: 0, col: 0 },
            fullpel_mv { row: 0, col: 0 },
            fullpel_mv { row: 0, col: 0 },
        ];
        let mut i: i32 = 0;
        i = 0;
        while i <= num_search_pts {
            let site: *mut search_site =
                &raw mut *(*((*cfg).site).as_mut_ptr().offset(stage_index as isize))
                    .as_mut_ptr()
                    .offset(i as isize) as *mut search_site;
            (*site).mv = search_site_mvs[i as usize];
            (*site).offset = get_offset_from_fullmv(&raw mut (*site).mv, stride);
            i += 1;
        }
        (*cfg).searches_per_step[stage_index as usize] = num_search_pts;
        (*cfg).radius[stage_index as usize] = radius;
        if level == 0 || stage_index < 9 && level != 0 {
            radius /= 2;
        }
        stage_index -= 1;
        num_search_steps += 1;
    }
    (*cfg).num_search_steps = num_search_steps;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_init_motion_fpf")]
pub unsafe extern "C-unwind" fn av1_init_motion_fpf(cfg: *mut search_site_config, stride: i32) {
    let mut num_search_steps: i32 = 0;
    let mut stage_index: i32 = MAX_MVSEARCH_STEPS - 1;
    (*cfg).site[stage_index as usize][0].mv.row = 0 as i16;
    (*cfg).site[stage_index as usize][0].mv.col = (*cfg).site[stage_index as usize][0].mv.row;
    (*cfg).site[stage_index as usize][0].offset = 0;
    (*cfg).stride = stride;
    let mut radius: i32 = MAX_FIRST_STEP;
    while radius > 0 {
        let tan_radius: i32 = if (0.41f64 * radius as f64) as i32 > 1 {
            (0.41f64 * radius as f64) as i32
        } else {
            1
        };
        let mut num_search_pts: i32 = 12;
        if radius == 1 {
            num_search_pts = 8;
        }
        let search_site_mvs: [FULLPEL_MV; 13] = [
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -radius as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: radius as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: -radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -radius as i16,
                    col: -tan_radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: radius as i16,
                    col: tan_radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -tan_radius as i16,
                    col: radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: tan_radius as i16,
                    col: -radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -radius as i16,
                    col: tan_radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: radius as i16,
                    col: -tan_radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: tan_radius as i16,
                    col: radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -tan_radius as i16,
                    col: -radius as i16,
                };
                init
            },
        ];
        let mut i: i32 = 0;
        i = 0;
        while i <= num_search_pts {
            let site: *mut search_site =
                &raw mut *(*((*cfg).site).as_mut_ptr().offset(stage_index as isize))
                    .as_mut_ptr()
                    .offset(i as isize) as *mut search_site;
            (*site).mv = search_site_mvs[i as usize];
            (*site).offset = get_offset_from_fullmv(&raw mut (*site).mv, stride);
            i += 1;
        }
        (*cfg).searches_per_step[stage_index as usize] = num_search_pts;
        (*cfg).radius[stage_index as usize] = radius;
        stage_index -= 1;
        num_search_steps += 1;
        radius /= 2;
    }
    (*cfg).num_search_steps = num_search_steps;
}
unsafe extern "C-unwind" fn init_motion_compensation_nstep(
    cfg: *mut search_site_config,
    stride: i32,
    level: i32,
) {
    let mut num_search_steps: i32 = 0;
    let mut stage_index: i32 = 0;
    (*cfg).stride = stride;
    let mut radius: i32 = 1;
    let num_stages: i32 = if level > 0 { 16 } else { 15 };
    stage_index = 0;
    while stage_index < num_stages {
        let mut tan_radius: i32 = if (0.41f64 * radius as f64) as i32 > 1 {
            (0.41f64 * radius as f64) as i32
        } else {
            1
        };
        let mut num_search_pts: i32 = 12;
        if radius <= 5 || level > 0 {
            tan_radius = radius;
            num_search_pts = 8;
        }
        let search_site_mvs: [FULLPEL_MV; 13] = [
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -radius as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: radius as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: -radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -radius as i16,
                    col: -tan_radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: radius as i16,
                    col: tan_radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -tan_radius as i16,
                    col: radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: tan_radius as i16,
                    col: -radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -radius as i16,
                    col: tan_radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: radius as i16,
                    col: -tan_radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: tan_radius as i16,
                    col: radius as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -tan_radius as i16,
                    col: -radius as i16,
                };
                init
            },
        ];
        let mut i: i32 = 0;
        while i <= num_search_pts {
            let site: *mut search_site =
                &raw mut *(*((*cfg).site).as_mut_ptr().offset(stage_index as isize))
                    .as_mut_ptr()
                    .offset(i as isize) as *mut search_site;
            (*site).mv = search_site_mvs[i as usize];
            (*site).offset = get_offset_from_fullmv(&raw mut (*site).mv, stride);
            i += 1;
        }
        (*cfg).searches_per_step[stage_index as usize] = num_search_pts;
        (*cfg).radius[stage_index as usize] = radius;
        num_search_steps += 1;
        if stage_index < 12 {
            radius = (if radius as f64 * 1.5f64 + 0.5f64 > (radius + 1) as f64 {
                radius as f64 * 1.5f64 + 0.5f64
            } else {
                (radius + 1) as f64
            }) as i32;
        }
        stage_index += 1;
    }
    (*cfg).num_search_steps = num_search_steps;
}
unsafe extern "C-unwind" fn init_motion_compensation_bigdia(
    cfg: *mut search_site_config,
    stride: i32,
    level: i32,
) {
    (*cfg).stride = stride;
    static bigdia_num_candidates: [i32; 11] = [4, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8];
    static site_candidates: [[FULLPEL_MV; 8]; 11] = [
        [
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: -1 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 1 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 1 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -1 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 0 as i16,
                };
                init
            },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -1 as i16,
                    col: -1 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: -2 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 1 as i16,
                    col: -1 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 2 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 1 as i16,
                    col: 1 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 2 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -1 as i16,
                    col: 1 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -2 as i16,
                    col: 0 as i16,
                };
                init
            },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -2 as i16,
                    col: -2 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: -4 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 2 as i16,
                    col: -2 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 4 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 2 as i16,
                    col: 2 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 4 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -2 as i16,
                    col: 2 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -4 as i16,
                    col: 0 as i16,
                };
                init
            },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -4 as i16,
                    col: -4 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: -8 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 4 as i16,
                    col: -4 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 8 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 4 as i16,
                    col: 4 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 8 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -4 as i16,
                    col: 4 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -8 as i16,
                    col: 0 as i16,
                };
                init
            },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -8 as i16,
                    col: -8 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: -16 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 8 as i16,
                    col: -8 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 16 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 8 as i16,
                    col: 8 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 16 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -8 as i16,
                    col: 8 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -16 as i16,
                    col: 0 as i16,
                };
                init
            },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -16 as i16,
                    col: -16 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: -32 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 16 as i16,
                    col: -16 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 32 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 16 as i16,
                    col: 16 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 32 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -16 as i16,
                    col: 16 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -32 as i16,
                    col: 0 as i16,
                };
                init
            },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -32 as i16,
                    col: -32 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: -64 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 32 as i16,
                    col: -32 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 64 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 32 as i16,
                    col: 32 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 64 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -32 as i16,
                    col: 32 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -64 as i16,
                    col: 0 as i16,
                };
                init
            },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -64 as i16,
                    col: -64 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: -128 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 64 as i16,
                    col: -64 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 128 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 64 as i16,
                    col: 64 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 128 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -64 as i16,
                    col: 64 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -128 as i16,
                    col: 0 as i16,
                };
                init
            },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -128 as i16,
                    col: -128 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: -256 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 128 as i16,
                    col: -128 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 256 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 128 as i16,
                    col: 128 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 256 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -128 as i16,
                    col: 128 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -256 as i16,
                    col: 0 as i16,
                };
                init
            },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -256 as i16,
                    col: -256 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: -512 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 256 as i16,
                    col: -256 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 512 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 256 as i16,
                    col: 256 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 512 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -256 as i16,
                    col: 256 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -512 as i16,
                    col: 0 as i16,
                };
                init
            },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -512 as i16,
                    col: -512 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: -1024 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 512 as i16,
                    col: -512 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 1024 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 512 as i16,
                    col: 512 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 1024 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -512 as i16,
                    col: 512 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -1024 as i16,
                    col: 0 as i16,
                };
                init
            },
        ],
    ];
    let mut radius: i32 = 1;
    let mut i: i32 = 0;
    while i < MAX_PATTERN_SCALES {
        (*cfg).searches_per_step[i as usize] = bigdia_num_candidates[i as usize];
        (*cfg).radius[i as usize] = radius;
        let mut j: i32 = 0;
        while j < MAX_PATTERN_CANDIDATES {
            let site: *mut search_site = &raw mut *(*((*cfg).site).as_mut_ptr().offset(i as isize))
                .as_mut_ptr()
                .offset(j as isize) as *mut search_site;
            (*site).mv = site_candidates[i as usize][j as usize];
            (*site).offset = get_offset_from_fullmv(&raw mut (*site).mv, stride);
            j += 1;
        }
        radius *= 2;
        i += 1;
    }
    (*cfg).num_search_steps = MAX_PATTERN_SCALES;
}
unsafe extern "C-unwind" fn init_motion_compensation_hex(
    cfg: *mut search_site_config,
    stride: i32,
    level: i32,
) {
    (*cfg).stride = stride;
    static hex_num_candidates: [i32; 11] = [8, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6];
    static hex_candidates: [[FULLPEL_MV; 8]; 11] = [
        [
            {
                let init = fullpel_mv {
                    row: -1 as i16,
                    col: -1 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: -1 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 1 as i16,
                    col: -1 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 1 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 1 as i16,
                    col: 1 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 0 as i16,
                    col: 1 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -1 as i16,
                    col: 1 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -1 as i16,
                    col: 0 as i16,
                };
                init
            },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -1 as i16,
                    col: -2 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 1 as i16,
                    col: -2 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 2 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 1 as i16,
                    col: 2 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -1 as i16,
                    col: 2 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -2 as i16,
                    col: 0 as i16,
                };
                init
            },
            fullpel_mv { row: 0, col: 0 },
            fullpel_mv { row: 0, col: 0 },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -2 as i16,
                    col: -4 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 2 as i16,
                    col: -4 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 4 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 2 as i16,
                    col: 4 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -2 as i16,
                    col: 4 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -4 as i16,
                    col: 0 as i16,
                };
                init
            },
            fullpel_mv { row: 0, col: 0 },
            fullpel_mv { row: 0, col: 0 },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -4 as i16,
                    col: -8 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 4 as i16,
                    col: -8 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 8 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 4 as i16,
                    col: 8 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -4 as i16,
                    col: 8 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -8 as i16,
                    col: 0 as i16,
                };
                init
            },
            fullpel_mv { row: 0, col: 0 },
            fullpel_mv { row: 0, col: 0 },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -8 as i16,
                    col: -16 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 8 as i16,
                    col: -16 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 16 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 8 as i16,
                    col: 16 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -8 as i16,
                    col: 16 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -16 as i16,
                    col: 0 as i16,
                };
                init
            },
            fullpel_mv { row: 0, col: 0 },
            fullpel_mv { row: 0, col: 0 },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -16 as i16,
                    col: -32 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 16 as i16,
                    col: -32 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 32 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 16 as i16,
                    col: 32 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -16 as i16,
                    col: 32 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -32 as i16,
                    col: 0 as i16,
                };
                init
            },
            fullpel_mv { row: 0, col: 0 },
            fullpel_mv { row: 0, col: 0 },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -32 as i16,
                    col: -64 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 32 as i16,
                    col: -64 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 64 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 32 as i16,
                    col: 64 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -32 as i16,
                    col: 64 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -64 as i16,
                    col: 0 as i16,
                };
                init
            },
            fullpel_mv { row: 0, col: 0 },
            fullpel_mv { row: 0, col: 0 },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -64 as i16,
                    col: -128 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 64 as i16,
                    col: -128 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 128 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 64 as i16,
                    col: 128 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -64 as i16,
                    col: 128 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -128 as i16,
                    col: 0 as i16,
                };
                init
            },
            fullpel_mv { row: 0, col: 0 },
            fullpel_mv { row: 0, col: 0 },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -128 as i16,
                    col: -256 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 128 as i16,
                    col: -256 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 256 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 128 as i16,
                    col: 256 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -128 as i16,
                    col: 256 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -256 as i16,
                    col: 0 as i16,
                };
                init
            },
            fullpel_mv { row: 0, col: 0 },
            fullpel_mv { row: 0, col: 0 },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -256 as i16,
                    col: -512 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 256 as i16,
                    col: -512 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 512 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 256 as i16,
                    col: 512 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -256 as i16,
                    col: 512 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -512 as i16,
                    col: 0 as i16,
                };
                init
            },
            fullpel_mv { row: 0, col: 0 },
            fullpel_mv { row: 0, col: 0 },
        ],
        [
            {
                let init = fullpel_mv {
                    row: -512 as i16,
                    col: -1024 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 512 as i16,
                    col: -1024 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 1024 as i16,
                    col: 0 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: 512 as i16,
                    col: 1024 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -512 as i16,
                    col: 1024 as i16,
                };
                init
            },
            {
                let init = fullpel_mv {
                    row: -1024 as i16,
                    col: 0 as i16,
                };
                init
            },
            fullpel_mv { row: 0, col: 0 },
            fullpel_mv { row: 0, col: 0 },
        ],
    ];
    let mut radius: i32 = 1;
    let mut i: i32 = 0;
    while i < MAX_PATTERN_SCALES {
        (*cfg).searches_per_step[i as usize] = hex_num_candidates[i as usize];
        (*cfg).radius[i as usize] = radius;
        let mut j: i32 = 0;
        while j < hex_num_candidates[i as usize] {
            let site: *mut search_site = &raw mut *(*((*cfg).site).as_mut_ptr().offset(i as isize))
                .as_mut_ptr()
                .offset(j as isize) as *mut search_site;
            (*site).mv = hex_candidates[i as usize][j as usize];
            (*site).offset = get_offset_from_fullmv(&raw mut (*site).mv, stride);
            j += 1;
        }
        radius *= 2;
        i += 1;
    }
    (*cfg).num_search_steps = MAX_PATTERN_SCALES;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_init_motion_compensation"
)]
pub static av1_init_motion_compensation: [av1_init_search_site_config; 6] = [
    Some(init_dsmotion_compensation),
    Some(init_motion_compensation_nstep),
    Some(init_motion_compensation_nstep),
    Some(init_dsmotion_compensation),
    Some(init_motion_compensation_hex),
    Some(init_motion_compensation_bigdia),
];
#[inline]
unsafe extern "C-unwind" fn check_bounds(
    mv_limits: *const FullMvLimits,
    row: i32,
    col: i32,
    range: i32,
) -> i32 {
    return (row - range >= (*mv_limits).row_min) as i32
        & (row + range <= (*mv_limits).row_max) as i32
        & (col - range >= (*mv_limits).col_min) as i32
        & (col + range <= (*mv_limits).col_max) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_mvpred_var_cost(
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    this_mv: *const FULLPEL_MV,
    mv_stats: *mut FULLPEL_MV_STATS,
) -> i32 {
    let vfp: *const aom_variance_fn_ptr_t = (*ms_params).vfp;
    let sub_this_mv: MV = get_mv_from_fullmv(this_mv) as MV;
    let src: *const buf_2d = (*ms_params).ms_buffers.src;
    let ref_0: *const buf_2d = (*ms_params).ms_buffers.ref_0;
    let src_buf: *const u8 = (*src).buf;
    let src_stride: i32 = (*src).stride;
    let ref_stride: i32 = (*ref_0).stride;
    let mut bestsme: i32 = 0;
    bestsme = ((*vfp).vf).expect("non-null function pointer")(
        src_buf,
        src_stride,
        get_buf_from_fullmv(ref_0, this_mv),
        ref_stride,
        &raw mut (*mv_stats).sse,
    ) as i32;
    (*mv_stats).distortion = bestsme as u32;
    (*mv_stats).err_cost = mv_err_cost_(&sub_this_mv, &(*ms_params).mv_cost_params);
    bestsme += (*mv_stats).err_cost;
    return bestsme;
}
#[inline]
unsafe extern "C-unwind" fn get_mvpred_sad(
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    src: *const buf_2d,
    ref_address: *const u8,
    ref_stride: i32,
) -> i32 {
    let src_buf: *const u8 = (*src).buf;
    let src_stride: i32 = (*src).stride;
    return ((*ms_params).sdf).expect("non-null function pointer")(
        src_buf,
        src_stride,
        ref_address,
        ref_stride,
    ) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_mvpred_compound_var_cost(
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    this_mv: *const FULLPEL_MV,
    mv_stats: *mut FULLPEL_MV_STATS,
) -> i32 {
    let vfp: *const aom_variance_fn_ptr_t = (*ms_params).vfp;
    let src: *const buf_2d = (*ms_params).ms_buffers.src;
    let ref_0: *const buf_2d = (*ms_params).ms_buffers.ref_0;
    let src_buf: *const u8 = (*src).buf;
    let src_stride: i32 = (*src).stride;
    let ref_stride: i32 = (*ref_0).stride;
    let mask: *const u8 = (*ms_params).ms_buffers.mask;
    let second_pred: *const u8 = (*ms_params).ms_buffers.second_pred;
    let mask_stride: i32 = (*ms_params).ms_buffers.mask_stride;
    let invert_mask: i32 = (*ms_params).ms_buffers.inv_mask;
    let mut bestsme: i32 = 0;
    if !mask.is_null() {
        bestsme = ((*vfp).msvf).expect("non-null function pointer")(
            get_buf_from_fullmv(ref_0, this_mv),
            ref_stride,
            0,
            0,
            src_buf,
            src_stride,
            second_pred,
            mask,
            mask_stride,
            invert_mask,
            &raw mut (*mv_stats).sse,
        ) as i32;
    } else if !second_pred.is_null() {
        bestsme = ((*vfp).svaf).expect("non-null function pointer")(
            get_buf_from_fullmv(ref_0, this_mv),
            ref_stride,
            0,
            0,
            src_buf,
            src_stride,
            &raw mut (*mv_stats).sse,
            second_pred,
        ) as i32;
    } else {
        bestsme = ((*vfp).vf).expect("non-null function pointer")(
            src_buf,
            src_stride,
            get_buf_from_fullmv(ref_0, this_mv),
            ref_stride,
            &raw mut (*mv_stats).sse,
        ) as i32;
    }
    (*mv_stats).distortion = bestsme as u32;
    let sub_this_mv: MV = get_mv_from_fullmv(this_mv) as MV;
    (*mv_stats).err_cost = mv_err_cost_(&sub_this_mv, &(*ms_params).mv_cost_params);
    bestsme += (*mv_stats).err_cost;
    return bestsme;
}
#[inline]
unsafe extern "C-unwind" fn get_mvpred_compound_sad(
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    src: *const buf_2d,
    ref_address: *const u8,
    ref_stride: i32,
) -> i32 {
    let vfp: *const aom_variance_fn_ptr_t = (*ms_params).vfp;
    let src_buf: *const u8 = (*src).buf;
    let src_stride: i32 = (*src).stride;
    let mask: *const u8 = (*ms_params).ms_buffers.mask;
    let second_pred: *const u8 = (*ms_params).ms_buffers.second_pred;
    let mask_stride: i32 = (*ms_params).ms_buffers.mask_stride;
    let invert_mask: i32 = (*ms_params).ms_buffers.inv_mask;
    if !mask.is_null() {
        return ((*vfp).msdf).expect("non-null function pointer")(
            src_buf,
            src_stride,
            ref_address,
            ref_stride,
            second_pred,
            mask,
            mask_stride,
            invert_mask,
        ) as i32;
    } else if !second_pred.is_null() {
        if cfg!(debug_assertions) as i32 != 0 && ((*vfp).sdaf).is_none() {
            crate::platform::ferrisma_assert_fail(
                b"vfp->sdaf != NULL\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
                730 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"get_mvpred_compound_sad\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return ((*vfp).sdaf).expect("non-null function pointer")(
            src_buf,
            src_stride,
            ref_address,
            ref_stride,
            second_pred,
        ) as i32;
    } else {
        return ((*ms_params).sdf).expect("non-null function pointer")(
            src_buf,
            src_stride,
            ref_address,
            ref_stride,
        ) as i32;
    };
}
pub const USE_SAD_COSTLIST: i32 = 1;
#[inline(always)]
unsafe extern "C-unwind" fn calc_int_sad_list(
    best_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    cost_list: *mut i32,
    costlist_has_sad: i32,
) {
    static neighbors: [FULLPEL_MV; 4] = [
        {
            let init = fullpel_mv {
                row: 0 as i16,
                col: -1 as i16,
            };
            init
        },
        {
            let init = fullpel_mv {
                row: 1 as i16,
                col: 0 as i16,
            };
            init
        },
        {
            let init = fullpel_mv {
                row: 0 as i16,
                col: 1 as i16,
            };
            init
        },
        {
            let init = fullpel_mv {
                row: -1 as i16,
                col: 0 as i16,
            };
            init
        },
    ];
    let src: *const buf_2d = (*ms_params).ms_buffers.src;
    let ref_0: *const buf_2d = (*ms_params).ms_buffers.ref_0;
    let ref_stride: i32 = (*ref_0).stride;
    let br: i32 = best_mv.row as i32;
    let bc: i32 = best_mv.col as i32;
    if cfg!(debug_assertions) as i32 != 0
        && av1_is_fullmv_in_range(&(*ms_params).mv_limits, best_mv) == 0
    {
        crate::platform::ferrisma_assert_fail(
            b"av1_is_fullmv_in_range(&ms_params->mv_limits, best_mv)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
            791 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"calc_int_sad_list\0"))
                .as_ptr(),
        );
    } else {
    };
    if costlist_has_sad == 0 {
        *cost_list.offset(0) = get_mvpred_sad(
            ms_params,
            src,
            get_buf_from_fullmv(ref_0, &best_mv),
            ref_stride,
        );
        if check_bounds(&(*ms_params).mv_limits, br, bc, 1) != 0 {
            let mut i: i32 = 0;
            while i < 4 {
                let this_mv: FULLPEL_MV = {
                    let init = fullpel_mv {
                        row: (br + neighbors[i as usize].row as i32) as i16,
                        col: (bc + neighbors[i as usize].col as i32) as i16,
                    };
                    init
                };
                *cost_list.offset((i + 1) as isize) = get_mvpred_sad(
                    ms_params,
                    src,
                    get_buf_from_fullmv(ref_0, &this_mv),
                    ref_stride,
                );
                i += 1;
            }
        } else {
            let mut i_0: i32 = 0;
            while i_0 < 4 {
                let this_mv_0: FULLPEL_MV = {
                    let init = fullpel_mv {
                        row: (br + neighbors[i_0 as usize].row as i32) as i16,
                        col: (bc + neighbors[i_0 as usize].col as i32) as i16,
                    };
                    init
                };
                if av1_is_fullmv_in_range(&(*ms_params).mv_limits, this_mv_0) == 0 {
                    *cost_list.offset((i_0 + 1) as isize) = i32::MAX;
                } else {
                    *cost_list.offset((i_0 + 1) as isize) = get_mvpred_sad(
                        ms_params,
                        src,
                        get_buf_from_fullmv(ref_0, &this_mv_0),
                        ref_stride,
                    );
                }
                i_0 += 1;
            }
        }
    }
    let mv_cost_params: *const MV_COST_PARAMS = &(*ms_params).mv_cost_params;
    *cost_list.offset(0) += mvsad_err_cost_(&best_mv, mv_cost_params);
    let mut idx: i32 = 0;
    while idx < 4 {
        if *cost_list.offset((idx + 1) as isize) != i32::MAX {
            let this_mv_1: FULLPEL_MV = {
                let init = fullpel_mv {
                    row: (br + neighbors[idx as usize].row as i32) as i16,
                    col: (bc + neighbors[idx as usize].col as i32) as i16,
                };
                init
            };
            *cost_list.offset((idx + 1) as isize) += mvsad_err_cost_(&this_mv_1, mv_cost_params);
        }
        idx += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn update_mvs_and_sad(
    this_sad: u32,
    mv: *const FULLPEL_MV,
    mv_cost_params: *const MV_COST_PARAMS,
    best_sad: *mut u32,
    raw_best_sad: *mut u32,
    best_mv: *mut FULLPEL_MV,
    second_best_mv: *mut FULLPEL_MV,
) -> i32 {
    if this_sad >= *best_sad {
        return 0;
    }
    let sad: u32 = this_sad.wrapping_add(mvsad_err_cost_(mv, mv_cost_params) as u32);
    if sad < *best_sad {
        if !raw_best_sad.is_null() {
            *raw_best_sad = this_sad;
        }
        *best_sad = sad;
        if !second_best_mv.is_null() {
            *second_best_mv = *best_mv;
        }
        *best_mv = *mv;
        return 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn calc_sad4_update_bestmv(
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    best_mv: *mut FULLPEL_MV,
    center_mv: FULLPEL_MV,
    center_address: *const u8,
    bestsad: *mut u32,
    raw_bestsad: *mut u32,
    search_step: i32,
    best_site: *mut i32,
    cand_start: i32,
    cost_list: *mut i32,
) {
    let src: *const buf_2d = (*ms_params).ms_buffers.src;
    let ref_0: *const buf_2d = (*ms_params).ms_buffers.ref_0;
    let site: *const search_site =
        ((*(*ms_params).search_sites).site[search_step as usize]).as_ptr();
    let mut block_offset: [*const u8; 4] = [0 as *const u8; 4];
    let mut sads_buf: [u32; 4] = [0; 4];
    let mut sads: *mut u32 = 0 as *mut u32;
    let src_buf: *const u8 = (*src).buf;
    let src_stride: i32 = (*src).stride;
    if !cost_list.is_null() {
        sads = cost_list.offset(1) as *mut u32;
    } else {
        sads = sads_buf.as_mut_ptr();
    }
    let mut j: i32 = 0;
    while j < 4 {
        block_offset[j as usize] = center_address
            .offset((*site.offset((cand_start + j) as isize)).offset as isize)
            as *const u8;
        j += 1;
    }
    ((*ms_params).sdx4df).expect("non-null function pointer")(
        src_buf,
        src_stride,
        block_offset.as_mut_ptr() as *const *const u8,
        (*ref_0).stride,
        sads,
    );
    let mut j_0: i32 = 0;
    while j_0 < 4 {
        let this_mv: FULLPEL_MV = {
            let init = fullpel_mv {
                row: (center_mv.row as i32
                    + (*site.offset((cand_start + j_0) as isize)).mv.row as i32)
                    as i16,
                col: (center_mv.col as i32
                    + (*site.offset((cand_start + j_0) as isize)).mv.col as i32)
                    as i16,
            };
            init
        };
        let found_better_mv: i32 = update_mvs_and_sad(
            *sads.offset(j_0 as isize),
            &this_mv,
            mv_cost_params,
            bestsad,
            raw_bestsad,
            best_mv,
            0 as *mut FULLPEL_MV,
        ) as i32;
        if found_better_mv != 0 {
            *best_site = cand_start + j_0;
        }
        j_0 += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn calc_sad3_update_bestmv(
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    best_mv: *mut FULLPEL_MV,
    center_mv: FULLPEL_MV,
    center_address: *const u8,
    bestsad: *mut u32,
    raw_bestsad: *mut u32,
    search_step: i32,
    best_site: *mut i32,
    chkpts_indices: *const i32,
    cost_list: *mut i32,
) {
    let src: *const buf_2d = (*ms_params).ms_buffers.src;
    let ref_0: *const buf_2d = (*ms_params).ms_buffers.ref_0;
    let site: *const search_site =
        ((*(*ms_params).search_sites).site[search_step as usize]).as_ptr();
    let mut block_offset: [*const u8; 4] = [
        center_address.offset((*site.offset(*chkpts_indices.offset(0) as isize)).offset as isize),
        center_address.offset((*site.offset(*chkpts_indices.offset(1) as isize)).offset as isize),
        center_address.offset((*site.offset(*chkpts_indices.offset(2) as isize)).offset as isize),
        center_address,
    ];
    let mut sads: [u32; 4] = [0; 4];
    ((*ms_params).sdx3df).expect("non-null function pointer")(
        (*src).buf,
        (*src).stride,
        block_offset.as_mut_ptr() as *const *const u8,
        (*ref_0).stride,
        sads.as_mut_ptr(),
    );
    let mut j: i32 = 0;
    while j < 3 {
        let index: i32 = *chkpts_indices.offset(j as isize);
        let this_mv: FULLPEL_MV = {
            let init = fullpel_mv {
                row: (center_mv.row as i32 + (*site.offset(index as isize)).mv.row as i32) as i16,
                col: (center_mv.col as i32 + (*site.offset(index as isize)).mv.col as i32) as i16,
            };
            init
        };
        let found_better_mv: i32 = update_mvs_and_sad(
            sads[j as usize],
            &this_mv,
            mv_cost_params,
            bestsad,
            raw_bestsad,
            best_mv,
            0 as *mut FULLPEL_MV,
        ) as i32;
        if found_better_mv != 0 {
            *best_site = j;
        }
        j += 1;
    }
    if !cost_list.is_null() {
        let mut j_0: i32 = 0;
        while j_0 < 3 {
            let index_0: i32 = *chkpts_indices.offset(j_0 as isize);
            *cost_list.offset((index_0 + 1) as isize) = sads[j_0 as usize] as i32;
            j_0 += 1;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn calc_sad_update_bestmv(
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    best_mv: *mut FULLPEL_MV,
    center_mv: FULLPEL_MV,
    center_address: *const u8,
    bestsad: *mut u32,
    raw_bestsad: *mut u32,
    search_step: i32,
    best_site: *mut i32,
    num_candidates: i32,
    cand_start: i32,
    cost_list: *mut i32,
) {
    let src: *const buf_2d = (*ms_params).ms_buffers.src;
    let ref_0: *const buf_2d = (*ms_params).ms_buffers.ref_0;
    let site: *const search_site =
        ((*(*ms_params).search_sites).site[search_step as usize]).as_ptr();
    let mut i: i32 = cand_start;
    while i < num_candidates {
        let this_mv: FULLPEL_MV = {
            let init = fullpel_mv {
                row: (center_mv.row as i32 + (*site.offset(i as isize)).mv.row as i32) as i16,
                col: (center_mv.col as i32 + (*site.offset(i as isize)).mv.col as i32) as i16,
            };
            init
        };
        if !(av1_is_fullmv_in_range(&(*ms_params).mv_limits, this_mv) == 0) {
            let thissad: i32 = get_mvpred_sad(
                ms_params,
                src,
                center_address.offset((*site.offset(i as isize)).offset as isize),
                (*ref_0).stride,
            );
            if !cost_list.is_null() {
                *cost_list.offset((i + 1) as isize) = thissad;
            }
            let found_better_mv: i32 = update_mvs_and_sad(
                thissad as u32,
                &this_mv,
                mv_cost_params,
                bestsad,
                raw_bestsad,
                best_mv,
                0 as *mut FULLPEL_MV,
            ) as i32;
            if found_better_mv != 0 {
                *best_site = i;
            }
        }
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn calc_sad_update_bestmv_with_indices(
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    best_mv: *mut FULLPEL_MV,
    center_mv: FULLPEL_MV,
    center_address: *const u8,
    bestsad: *mut u32,
    raw_bestsad: *mut u32,
    search_step: i32,
    best_site: *mut i32,
    num_candidates: i32,
    chkpts_indices: *const i32,
    cost_list: *mut i32,
) {
    let src: *const buf_2d = (*ms_params).ms_buffers.src;
    let ref_0: *const buf_2d = (*ms_params).ms_buffers.ref_0;
    let site: *const search_site =
        ((*(*ms_params).search_sites).site[search_step as usize]).as_ptr();
    let mut i: i32 = 0;
    while i < num_candidates {
        let index: i32 = *chkpts_indices.offset(i as isize);
        let this_mv: FULLPEL_MV = {
            let init = fullpel_mv {
                row: (center_mv.row as i32 + (*site.offset(index as isize)).mv.row as i32) as i16,
                col: (center_mv.col as i32 + (*site.offset(index as isize)).mv.col as i32) as i16,
            };
            init
        };
        if av1_is_fullmv_in_range(&(*ms_params).mv_limits, this_mv) == 0 {
            if !cost_list.is_null() {
                *cost_list.offset((index + 1) as isize) = i32::MAX;
            }
        } else {
            let thissad: i32 = get_mvpred_sad(
                ms_params,
                src,
                center_address.offset((*site.offset(index as isize)).offset as isize),
                (*ref_0).stride,
            ) as i32;
            if !cost_list.is_null() {
                *cost_list.offset((index + 1) as isize) = thissad;
            }
            let found_better_mv: i32 = update_mvs_and_sad(
                thissad as u32,
                &this_mv,
                mv_cost_params,
                bestsad,
                raw_bestsad,
                best_mv,
                0 as *mut FULLPEL_MV,
            ) as i32;
            if found_better_mv != 0 {
                *best_site = i;
            }
        }
        i += 1;
    }
}
unsafe extern "C-unwind" fn pattern_search(
    mut start_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    mut search_step: i32,
    do_init_search: i32,
    cost_list: *mut i32,
    best_mv: *mut FULLPEL_MV,
    best_mv_stats: *mut FULLPEL_MV_STATS,
) -> i32 {
    static search_steps: [i32; 11] = [10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0];
    let mut i: i32 = 0;
    let mut s: i32 = 0;
    let mut t: i32 = 0;
    let src: *const buf_2d = (*ms_params).ms_buffers.src;
    let ref_0: *const buf_2d = (*ms_params).ms_buffers.ref_0;
    let search_sites: *const search_site_config = (*ms_params).search_sites;
    let num_candidates: *const i32 = ((*search_sites).searches_per_step).as_ptr();
    let ref_stride: i32 = (*ref_0).stride;
    let last_is_4: i32 = (*num_candidates.offset(0) == 4) as i32;
    let mut br: i32 = 0;
    let mut bc: i32 = 0;
    let mut bestsad: u32 = u32::MAX;
    let mut raw_bestsad: u32 = u32::MAX;
    let mut k: i32 = -1;
    let mv_cost_params: *const MV_COST_PARAMS = &(*ms_params).mv_cost_params;
    search_step = if search_step < 11 - 1 {
        search_step
    } else {
        11 - 1
    };
    if cfg!(debug_assertions) as i32 != 0 && !(search_step >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"search_step >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
            1026 as u32,
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"pattern_search\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut best_init_s: i32 = search_steps[search_step as usize];
    clamp_fullmv(&raw mut start_mv, &(*ms_params).mv_limits);
    br = start_mv.row as i32;
    bc = start_mv.col as i32;
    if !cost_list.is_null() {
        let fresh0 = &raw mut *cost_list.offset(4);
        *fresh0 = i32::MAX;
        let fresh1 = &raw mut *cost_list.offset(3);
        *fresh1 = *fresh0;
        let fresh2 = &raw mut *cost_list.offset(2);
        *fresh2 = *fresh1;
        let fresh3 = &raw mut *cost_list.offset(1);
        *fresh3 = *fresh2;
        *cost_list.offset(0) = *fresh3;
    }
    let mut costlist_has_sad: i32 = 0;
    raw_bestsad = get_mvpred_sad(
        ms_params,
        src,
        get_buf_from_fullmv(ref_0, &raw mut start_mv),
        ref_stride,
    ) as u32;
    bestsad = raw_bestsad.wrapping_add(mvsad_err_cost_(&raw mut start_mv, mv_cost_params) as u32);
    let mut center_address: *const u8 = get_buf_from_fullmv(ref_0, &raw mut start_mv);
    if do_init_search != 0 {
        s = best_init_s;
        best_init_s = -1;
        t = 0;
        while t <= s {
            let mut best_site: i32 = -1;
            let center_mv: FULLPEL_MV = {
                let init = fullpel_mv {
                    row: br as i16,
                    col: bc as i16,
                };
                init
            };
            if check_bounds(&(*ms_params).mv_limits, br, bc, 1 << t) != 0 {
                let no_of_4_cand_loops: i32 = *num_candidates.offset(t as isize) >> 2;
                i = 0;
                while i < no_of_4_cand_loops {
                    calc_sad4_update_bestmv(
                        ms_params,
                        mv_cost_params,
                        best_mv,
                        center_mv,
                        center_address,
                        &raw mut bestsad,
                        &raw mut raw_bestsad,
                        t,
                        &raw mut best_site,
                        i * 4,
                        0 as *mut i32,
                    );
                    i += 1;
                }
                let remaining_cand: i32 = *num_candidates.offset(t as isize) % 4;
                calc_sad_update_bestmv(
                    ms_params,
                    mv_cost_params,
                    best_mv,
                    center_mv,
                    center_address,
                    &raw mut bestsad,
                    &raw mut raw_bestsad,
                    t,
                    &raw mut best_site,
                    remaining_cand,
                    no_of_4_cand_loops * 4,
                    0 as *mut i32,
                );
            } else {
                calc_sad_update_bestmv(
                    ms_params,
                    mv_cost_params,
                    best_mv,
                    center_mv,
                    center_address,
                    &raw mut bestsad,
                    &raw mut raw_bestsad,
                    t,
                    &raw mut best_site,
                    *num_candidates.offset(t as isize),
                    0,
                    0 as *mut i32,
                );
            }
            if !(best_site == -1) {
                best_init_s = t;
                k = best_site;
            }
            t += 1;
        }
        if best_init_s != -1 {
            br += (*search_sites).site[best_init_s as usize][k as usize]
                .mv
                .row as i32;
            bc += (*search_sites).site[best_init_s as usize][k as usize]
                .mv
                .col as i32;
            center_address = center_address
                .offset((*search_sites).site[best_init_s as usize][k as usize].offset as isize);
        }
    }
    if best_init_s != -1 {
        let last_s: i32 = (last_is_4 != 0 && !cost_list.is_null()) as i32;
        let mut best_site_0: i32 = -1;
        s = best_init_s;
        let mut current_block_64: u64;
        while s >= last_s {
            if do_init_search == 0 || s != best_init_s {
                let center_mv_0: FULLPEL_MV = {
                    let init = fullpel_mv {
                        row: br as i16,
                        col: bc as i16,
                    };
                    init
                };
                if check_bounds(&(*ms_params).mv_limits, br, bc, 1 << s) != 0 {
                    let no_of_4_cand_loops_0: i32 = *num_candidates.offset(s as isize) >> 2;
                    i = 0;
                    while i < no_of_4_cand_loops_0 {
                        calc_sad4_update_bestmv(
                            ms_params,
                            mv_cost_params,
                            best_mv,
                            center_mv_0,
                            center_address,
                            &raw mut bestsad,
                            &raw mut raw_bestsad,
                            s,
                            &raw mut best_site_0,
                            i * 4,
                            0 as *mut i32,
                        );
                        i += 1;
                    }
                    let remaining_cand_0: i32 = *num_candidates.offset(s as isize) % 4;
                    calc_sad_update_bestmv(
                        ms_params,
                        mv_cost_params,
                        best_mv,
                        center_mv_0,
                        center_address,
                        &raw mut bestsad,
                        &raw mut raw_bestsad,
                        s,
                        &raw mut best_site_0,
                        remaining_cand_0,
                        no_of_4_cand_loops_0 * 4,
                        0 as *mut i32,
                    );
                } else {
                    calc_sad_update_bestmv(
                        ms_params,
                        mv_cost_params,
                        best_mv,
                        center_mv_0,
                        center_address,
                        &raw mut bestsad,
                        &raw mut raw_bestsad,
                        s,
                        &raw mut best_site_0,
                        *num_candidates.offset(s as isize),
                        0,
                        0 as *mut i32,
                    );
                }
                if best_site_0 == -1 {
                    current_block_64 = 0;
                } else {
                    br += (*search_sites).site[s as usize][best_site_0 as usize]
                        .mv
                        .row as i32;
                    bc += (*search_sites).site[s as usize][best_site_0 as usize]
                        .mv
                        .col as i32;
                    center_address = center_address.offset(
                        (*search_sites).site[s as usize][best_site_0 as usize].offset as isize,
                    );
                    k = best_site_0;
                    current_block_64 = 1;
                }
            } else {
                current_block_64 = 1;
            }
            match current_block_64 {
                1 => loop {
                    let mut next_chkpts_indices: [i32; 3] = [0; 3];
                    best_site_0 = -1;
                    next_chkpts_indices[0] = if k == 0 {
                        *num_candidates.offset(s as isize) - 1
                    } else {
                        k - 1
                    };
                    next_chkpts_indices[1] = k;
                    next_chkpts_indices[2] = if k == *num_candidates.offset(s as isize) - 1 {
                        0
                    } else {
                        k + 1
                    };
                    let center_mv_1: FULLPEL_MV = {
                        let init = fullpel_mv {
                            row: br as i16,
                            col: bc as i16,
                        };
                        init
                    };
                    if check_bounds(&(*ms_params).mv_limits, br, bc, 1 << s) != 0 {
                        calc_sad3_update_bestmv(
                            ms_params,
                            mv_cost_params,
                            best_mv,
                            center_mv_1,
                            center_address,
                            &raw mut bestsad,
                            &raw mut raw_bestsad,
                            s,
                            &raw mut best_site_0,
                            next_chkpts_indices.as_mut_ptr(),
                            0 as *mut i32,
                        );
                    } else {
                        calc_sad_update_bestmv_with_indices(
                            ms_params,
                            mv_cost_params,
                            best_mv,
                            center_mv_1,
                            center_address,
                            &raw mut bestsad,
                            &raw mut raw_bestsad,
                            s,
                            &raw mut best_site_0,
                            PATTERN_CANDIDATES_REF,
                            next_chkpts_indices.as_mut_ptr(),
                            0 as *mut i32,
                        );
                    }
                    if best_site_0 != -1 {
                        k = next_chkpts_indices[best_site_0 as usize];
                        br += (*search_sites).site[s as usize][k as usize].mv.row as i32;
                        bc += (*search_sites).site[s as usize][k as usize].mv.col as i32;
                        center_address = center_address
                            .offset((*search_sites).site[s as usize][k as usize].offset as isize);
                    }
                    if !(best_site_0 != -1) {
                        break;
                    }
                },
                _ => {}
            }
            s -= 1;
        }
        if s == 0 {
            *cost_list.offset(0) = raw_bestsad as i32;
            costlist_has_sad = 1;
            if cfg!(debug_assertions) as i32 != 0 && !(*num_candidates.offset(s as isize) == 4) {
                crate::platform::ferrisma_assert_fail(
                    b"num_candidates[s] == 4\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
                    1159 as u32,
                    (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                        *b"pattern_search\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if do_init_search == 0 || s != best_init_s {
                let center_mv_2: FULLPEL_MV = {
                    let init = fullpel_mv {
                        row: br as i16,
                        col: bc as i16,
                    };
                    init
                };
                if check_bounds(&(*ms_params).mv_limits, br, bc, 1 << s) != 0 {
                    calc_sad4_update_bestmv(
                        ms_params,
                        mv_cost_params,
                        best_mv,
                        center_mv_2,
                        center_address,
                        &raw mut bestsad,
                        &raw mut raw_bestsad,
                        s,
                        &raw mut best_site_0,
                        0,
                        cost_list,
                    );
                } else {
                    calc_sad_update_bestmv(
                        ms_params,
                        mv_cost_params,
                        best_mv,
                        center_mv_2,
                        center_address,
                        &raw mut bestsad,
                        &raw mut raw_bestsad,
                        s,
                        &raw mut best_site_0,
                        4,
                        0,
                        cost_list,
                    );
                }
                if best_site_0 != -1 {
                    br += (*search_sites).site[s as usize][best_site_0 as usize]
                        .mv
                        .row as i32;
                    bc += (*search_sites).site[s as usize][best_site_0 as usize]
                        .mv
                        .col as i32;
                    center_address = center_address.offset(
                        (*search_sites).site[s as usize][best_site_0 as usize].offset as isize,
                    );
                    k = best_site_0;
                }
            }
            while best_site_0 != -1 {
                let mut next_chkpts_indices_0: [i32; 3] = [0; 3];
                best_site_0 = -1;
                next_chkpts_indices_0[0] = if k == 0 {
                    *num_candidates.offset(s as isize) - 1
                } else {
                    k - 1
                };
                next_chkpts_indices_0[1] = k;
                next_chkpts_indices_0[2] = if k == *num_candidates.offset(s as isize) - 1 {
                    0
                } else {
                    k + 1
                };
                let fresh4 = &raw mut *cost_list.offset(4);
                *fresh4 = i32::MAX;
                let fresh5 = &raw mut *cost_list.offset(3);
                *fresh5 = *fresh4;
                let fresh6 = &raw mut *cost_list.offset(2);
                *fresh6 = *fresh5;
                *cost_list.offset(1) = *fresh6;
                *cost_list.offset(((k + 2) % 4 + 1) as isize) = *cost_list.offset(0);
                *cost_list.offset(0) = raw_bestsad as i32;
                let center_mv_3: FULLPEL_MV = {
                    let init = fullpel_mv {
                        row: br as i16,
                        col: bc as i16,
                    };
                    init
                };
                if check_bounds(&(*ms_params).mv_limits, br, bc, 1 << s) != 0 {
                    if cfg!(debug_assertions) as i32 != 0 && !(3 == 3) {
                        crate::platform::ferrisma_assert_fail(
                            b"PATTERN_CANDIDATES_REF == 3\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1192 as u32,
                            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                                *b"pattern_search\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    calc_sad3_update_bestmv(
                        ms_params,
                        mv_cost_params,
                        best_mv,
                        center_mv_3,
                        center_address,
                        &raw mut bestsad,
                        &raw mut raw_bestsad,
                        s,
                        &raw mut best_site_0,
                        next_chkpts_indices_0.as_mut_ptr(),
                        cost_list,
                    );
                } else {
                    calc_sad_update_bestmv_with_indices(
                        ms_params,
                        mv_cost_params,
                        best_mv,
                        center_mv_3,
                        center_address,
                        &raw mut bestsad,
                        &raw mut raw_bestsad,
                        s,
                        &raw mut best_site_0,
                        PATTERN_CANDIDATES_REF,
                        next_chkpts_indices_0.as_mut_ptr(),
                        cost_list,
                    );
                }
                if best_site_0 != -1 {
                    k = next_chkpts_indices_0[best_site_0 as usize];
                    br += (*search_sites).site[s as usize][k as usize].mv.row as i32;
                    bc += (*search_sites).site[s as usize][k as usize].mv.col as i32;
                    center_address = center_address
                        .offset((*search_sites).site[s as usize][k as usize].offset as isize);
                }
            }
        }
    }
    (*best_mv).row = br as i16;
    (*best_mv).col = bc as i16;
    if cfg!(debug_assertions) as i32 != 0
        && !(center_address == get_buf_from_fullmv(ref_0, best_mv))
    {
        crate::platform::ferrisma_assert_fail(
            b"center_address == get_buf_from_fullmv(ref, best_mv) && \"center address is out of sync with best_mv!\\n\"\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8
                as *const core::ffi::c_char,
            1216 as u32,
            (::core::mem::transmute::<
                [u8; 15],
                [core::ffi::c_char; 15],
            >(*b"pattern_search\0"))
                .as_ptr(),
        );
    } else {
    };
    if !cost_list.is_null() {
        calc_int_sad_list(*best_mv, ms_params, cost_list, costlist_has_sad);
    }
    let var_cost: i32 = get_mvpred_var_cost(ms_params, best_mv, best_mv_stats) as i32;
    return var_cost;
}
unsafe extern "C-unwind" fn hex_search(
    start_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    search_step: i32,
    do_init_search: i32,
    cost_list: *mut i32,
    best_mv: *mut FULLPEL_MV,
    best_mv_stats: *mut FULLPEL_MV_STATS,
) -> i32 {
    return pattern_search(
        start_mv,
        ms_params,
        search_step,
        do_init_search,
        cost_list,
        best_mv,
        best_mv_stats,
    );
}
unsafe extern "C-unwind" fn bigdia_search(
    start_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    search_step: i32,
    do_init_search: i32,
    cost_list: *mut i32,
    best_mv: *mut FULLPEL_MV,
    best_mv_stats: *mut FULLPEL_MV_STATS,
) -> i32 {
    return pattern_search(
        start_mv,
        ms_params,
        search_step,
        do_init_search,
        cost_list,
        best_mv,
        best_mv_stats,
    );
}
unsafe extern "C-unwind" fn vfast_dia_search(
    start_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    search_step: i32,
    do_init_search: i32,
    cost_list: *mut i32,
    best_mv: *mut FULLPEL_MV,
    best_mv_stats: *mut FULLPEL_MV_STATS,
) -> i32 {
    return bigdia_search(
        start_mv,
        ms_params,
        if 11 - 1 > search_step {
            11 - 1
        } else {
            search_step
        },
        do_init_search,
        cost_list,
        best_mv,
        best_mv_stats,
    );
}
unsafe extern "C-unwind" fn fast_dia_search(
    start_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    search_step: i32,
    do_init_search: i32,
    cost_list: *mut i32,
    best_mv: *mut FULLPEL_MV,
    best_mv_stats: *mut FULLPEL_MV_STATS,
) -> i32 {
    return bigdia_search(
        start_mv,
        ms_params,
        if 11 - 2 > search_step {
            11 - 2
        } else {
            search_step
        },
        do_init_search,
        cost_list,
        best_mv,
        best_mv_stats,
    );
}
unsafe extern "C-unwind" fn fast_bigdia_search(
    start_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    search_step: i32,
    do_init_search: i32,
    cost_list: *mut i32,
    best_mv: *mut FULLPEL_MV,
    best_mv_stats: *mut FULLPEL_MV_STATS,
) -> i32 {
    return bigdia_search(
        start_mv,
        ms_params,
        if 11 - 3 > search_step {
            11 - 3
        } else {
            search_step
        },
        do_init_search,
        cost_list,
        best_mv,
        best_mv_stats,
    );
}
#[inline]
unsafe extern "C-unwind" fn update_best_site(
    sad: u32,
    best_mv: *const FULLPEL_MV,
    site: *const search_site,
    idx: i32,
    mv_cost_params: *const MV_COST_PARAMS,
    bestsad: *mut u32,
    best_site: *mut i32,
) {
    if sad < *bestsad {
        let this_mv: FULLPEL_MV = {
            let init = fullpel_mv {
                row: ((*best_mv).row as i32 + (*site.offset(idx as isize)).mv.row as i32) as i16,
                col: ((*best_mv).col as i32 + (*site.offset(idx as isize)).mv.col as i32) as i16,
            };
            init
        };
        let thissad: u32 = sad.wrapping_add(mvsad_err_cost_(&this_mv, mv_cost_params) as u32);
        if thissad < *bestsad {
            *bestsad = thissad;
            *best_site = idx;
        }
    }
}
unsafe extern "C-unwind" fn diamond_search_sad(
    mut start_mv: FULLPEL_MV,
    start_mv_sad: u32,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    search_step: i32,
    num00: *mut i32,
    best_mv: *mut FULLPEL_MV,
    second_best_mv: *mut FULLPEL_MV,
) -> i32 {
    let src: *const buf_2d = (*ms_params).ms_buffers.src;
    let ref_0: *const buf_2d = (*ms_params).ms_buffers.ref_0;
    let src_buf: *const u8 = (*src).buf;
    let src_stride: i32 = (*src).stride;
    let ref_stride: i32 = (*ref_0).stride;
    let mv_cost_params: *const MV_COST_PARAMS = &(*ms_params).mv_cost_params;
    let cfg: *const search_site_config = (*ms_params).search_sites;
    let mut is_off_center: i32 = 0;
    let mut num_center_steps: i32 = 0;
    let tot_steps: i32 = (*cfg).num_search_steps - search_step;
    let mut tmp_second_best_mv: FULLPEL_MV = fullpel_mv { row: 0, col: 0 };
    if !second_best_mv.is_null() {
        tmp_second_best_mv = *second_best_mv;
    }
    *best_mv = start_mv;
    let mut best_address: *const u8 = get_buf_from_fullmv(ref_0, &raw mut start_mv);
    let mut bestsad: u32 = start_mv_sad;
    if !((*ms_params).ms_buffers.second_pred).is_null() {
        let mut step: i32 = tot_steps - 1;
        while step >= 0 {
            let site: *const search_site = ((*cfg).site[step as usize]).as_ptr();
            let num_searches: i32 = (*cfg).searches_per_step[step as usize];
            let mut best_site: i32 = 0;
            let mut idx: i32 = 1;
            while idx <= num_searches {
                let this_mv: FULLPEL_MV = {
                    let init = fullpel_mv {
                        row: ((*best_mv).row as i32 + (*site.offset(idx as isize)).mv.row as i32)
                            as i16,
                        col: ((*best_mv).col as i32 + (*site.offset(idx as isize)).mv.col as i32)
                            as i16,
                    };
                    init
                };
                if av1_is_fullmv_in_range(&(*ms_params).mv_limits, this_mv) != 0 {
                    let check_here: *const u8 =
                        best_address.offset((*site.offset(idx as isize)).offset as isize);
                    let mut thissad: u32 =
                        get_mvpred_compound_sad(ms_params, src, check_here, ref_stride) as u32;
                    if thissad < bestsad {
                        thissad =
                            thissad.wrapping_add(mvsad_err_cost_(&this_mv, mv_cost_params) as u32);
                        if thissad < bestsad {
                            bestsad = thissad;
                            best_site = idx;
                        }
                    }
                }
                idx += 1;
            }
            if best_site != 0 {
                tmp_second_best_mv = *best_mv;
                (*best_mv).row = ((*best_mv).row as i32
                    + (*site.offset(best_site as isize)).mv.row as i32)
                    as i16;
                (*best_mv).col = ((*best_mv).col as i32
                    + (*site.offset(best_site as isize)).mv.col as i32)
                    as i16;
                best_address =
                    best_address.offset((*site.offset(best_site as isize)).offset as isize);
                is_off_center = 1;
            }
            if is_off_center == 0 {
                num_center_steps += 1;
            }
            if best_site == 0 && step > 2 {
                let mut next_step_size: i32 = (*cfg).radius[(step - 1) as usize];
                while next_step_size == (*cfg).radius[step as usize] && step > 2 {
                    num_center_steps += 1;
                    step -= 1;
                    next_step_size = (*cfg).radius[(step - 1) as usize];
                }
            }
            step -= 1;
        }
    } else {
        let mut step_0: i32 = tot_steps - 1;
        while step_0 >= 0 {
            let site_0: *const search_site = ((*cfg).site[step_0 as usize]).as_ptr();
            let num_searches_0: i32 = (*cfg).searches_per_step[step_0 as usize];
            let mut best_site_0: i32 = 0;
            let mut all_in: i32 = 1;
            all_in &= ((*best_mv).row as i32 + (*site_0.offset(1)).mv.row as i32
                >= (*ms_params).mv_limits.row_min) as i32;
            all_in &= ((*best_mv).row as i32 + (*site_0.offset(2)).mv.row as i32
                <= (*ms_params).mv_limits.row_max) as i32;
            all_in &= ((*best_mv).col as i32 + (*site_0.offset(3)).mv.col as i32
                >= (*ms_params).mv_limits.col_min) as i32;
            all_in &= ((*best_mv).col as i32 + (*site_0.offset(4)).mv.col as i32
                <= (*ms_params).mv_limits.col_max) as i32;
            if all_in != 0 {
                let mut idx_0: i32 = 1;
                while idx_0 <= num_searches_0 {
                    let mut block_offset: [*const u8; 4] = [0 as *const u8; 4];
                    let mut sads: [u32; 4] = [0; 4];
                    block_offset[0] = best_address
                        .offset((*site_0.offset((idx_0 + 0) as isize)).offset as isize)
                        as *const u8;
                    block_offset[1] = best_address
                        .offset((*site_0.offset((idx_0 + 1) as isize)).offset as isize)
                        as *const u8;
                    block_offset[2] = best_address
                        .offset((*site_0.offset((idx_0 + 2) as isize)).offset as isize)
                        as *const u8;
                    block_offset[3] = best_address
                        .offset((*site_0.offset((idx_0 + 3) as isize)).offset as isize)
                        as *const u8;
                    ((*ms_params).sdx4df).expect("non-null function pointer")(
                        src_buf,
                        src_stride,
                        block_offset.as_mut_ptr() as *const *const u8,
                        ref_stride,
                        sads.as_mut_ptr(),
                    );
                    update_best_site(
                        sads[0],
                        best_mv,
                        site_0,
                        idx_0 + 0,
                        mv_cost_params,
                        &raw mut bestsad,
                        &raw mut best_site_0,
                    );
                    update_best_site(
                        sads[1],
                        best_mv,
                        site_0,
                        idx_0 + 1,
                        mv_cost_params,
                        &raw mut bestsad,
                        &raw mut best_site_0,
                    );
                    update_best_site(
                        sads[2],
                        best_mv,
                        site_0,
                        idx_0 + 2,
                        mv_cost_params,
                        &raw mut bestsad,
                        &raw mut best_site_0,
                    );
                    update_best_site(
                        sads[3],
                        best_mv,
                        site_0,
                        idx_0 + 3,
                        mv_cost_params,
                        &raw mut bestsad,
                        &raw mut best_site_0,
                    );
                    idx_0 += 4;
                }
            } else {
                let mut idx_1: i32 = 1;
                while idx_1 <= num_searches_0 {
                    let this_mv_0: FULLPEL_MV = {
                        let init = fullpel_mv {
                            row: ((*best_mv).row as i32
                                + (*site_0.offset(idx_1 as isize)).mv.row as i32)
                                as i16,
                            col: ((*best_mv).col as i32
                                + (*site_0.offset(idx_1 as isize)).mv.col as i32)
                                as i16,
                        };
                        init
                    };
                    if av1_is_fullmv_in_range(&(*ms_params).mv_limits, this_mv_0) != 0 {
                        let check_here_0: *const u8 =
                            best_address.offset((*site_0.offset(idx_1 as isize)).offset as isize);
                        let mut thissad_0: u32 =
                            get_mvpred_sad(ms_params, src, check_here_0, ref_stride) as u32;
                        if thissad_0 < bestsad {
                            thissad_0 =
                                thissad_0.wrapping_add(
                                    mvsad_err_cost_(&this_mv_0, mv_cost_params) as u32
                                );
                            if thissad_0 < bestsad {
                                bestsad = thissad_0;
                                best_site_0 = idx_1;
                            }
                        }
                    }
                    idx_1 += 1;
                }
            }
            if best_site_0 != 0 {
                tmp_second_best_mv = *best_mv;
                (*best_mv).row = ((*best_mv).row as i32
                    + (*site_0.offset(best_site_0 as isize)).mv.row as i32)
                    as i16;
                (*best_mv).col = ((*best_mv).col as i32
                    + (*site_0.offset(best_site_0 as isize)).mv.col as i32)
                    as i16;
                best_address =
                    best_address.offset((*site_0.offset(best_site_0 as isize)).offset as isize);
                is_off_center = 1;
            }
            if is_off_center == 0 {
                num_center_steps += 1;
            }
            if best_site_0 == 0 && step_0 > 2 {
                let mut next_step_size_0: i32 = (*cfg).radius[(step_0 - 1) as usize];
                while next_step_size_0 == (*cfg).radius[step_0 as usize] && step_0 > 2 {
                    num_center_steps += 1;
                    step_0 -= 1;
                    next_step_size_0 = (*cfg).radius[(step_0 - 1) as usize];
                }
            }
            step_0 -= 1;
        }
    }
    *num00 = num_center_steps;
    if !second_best_mv.is_null() {
        *second_best_mv = tmp_second_best_mv;
    }
    return bestsad as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_start_mvpred_sad_cost(
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    mut start_mv: FULLPEL_MV,
) -> u32 {
    let src: *const buf_2d = (*ms_params).ms_buffers.src;
    let ref_0: *const buf_2d = (*ms_params).ms_buffers.ref_0;
    let best_address: *const u8 = get_buf_from_fullmv(ref_0, &raw mut start_mv);
    let mut start_mv_sad: u32 =
        mvsad_err_cost_(&raw mut start_mv, &(*ms_params).mv_cost_params) as u32;
    if !((*ms_params).ms_buffers.second_pred).is_null() {
        start_mv_sad = start_mv_sad.wrapping_add(get_mvpred_compound_sad(
            ms_params,
            src,
            best_address,
            (*ref_0).stride,
        ) as u32);
    } else {
        start_mv_sad =
            start_mv_sad
                .wrapping_add(get_mvpred_sad(ms_params, src, best_address, (*ref_0).stride) as u32);
    }
    return start_mv_sad;
}
unsafe extern "C-unwind" fn full_pixel_diamond(
    mut start_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    step_param: i32,
    cost_list: *mut i32,
    best_mv: *mut FULLPEL_MV,
    best_mv_stats: *mut FULLPEL_MV_STATS,
    second_best_mv: *mut FULLPEL_MV,
) -> i32 {
    let cfg: *const search_site_config = (*ms_params).search_sites;
    let mut thissme: i32 = 0;
    let mut n: i32 = 0;
    let mut num00: i32 = 0;
    clamp_fullmv(&raw mut start_mv, &(*ms_params).mv_limits);
    let start_mv_sad: u32 = get_start_mvpred_sad_cost(ms_params, start_mv);
    diamond_search_sad(
        start_mv,
        start_mv_sad,
        ms_params,
        step_param,
        &raw mut n,
        best_mv,
        second_best_mv,
    );
    let mut bestsme: i32 = get_mvpred_compound_var_cost(ms_params, best_mv, best_mv_stats);
    let further_steps: i32 = (*cfg).num_search_steps - 1 - step_param;
    while n < further_steps {
        n += 1;
        let mut tmp_best_mv: FULLPEL_MV = fullpel_mv { row: 0, col: 0 };
        let mut tmp_best_mv_stats: FULLPEL_MV_STATS = FULLPEL_MV_STATS {
            err_cost: 0,
            distortion: 0,
            sse: 0,
        };
        diamond_search_sad(
            start_mv,
            start_mv_sad,
            ms_params,
            step_param + n,
            &raw mut num00,
            &raw mut tmp_best_mv,
            second_best_mv,
        );
        thissme = get_mvpred_compound_var_cost(
            ms_params,
            &raw mut tmp_best_mv,
            &raw mut tmp_best_mv_stats,
        );
        if thissme < bestsme {
            bestsme = thissme;
            *best_mv = tmp_best_mv;
            *best_mv_stats = tmp_best_mv_stats;
        }
        if num00 != 0 {
            n += num00;
            num00 = 0;
        }
    }
    if !cost_list.is_null() {
        let costlist_has_sad: i32 = 0;
        calc_int_sad_list(*best_mv, ms_params, cost_list, costlist_has_sad);
    }
    return bestsme;
}
unsafe extern "C-unwind" fn exhaustive_mesh_search(
    mut start_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    range: i32,
    step: i32,
    best_mv: *mut FULLPEL_MV,
    second_best_mv: *mut FULLPEL_MV,
) -> i32 {
    let mv_cost_params: *const MV_COST_PARAMS = &(*ms_params).mv_cost_params;
    let src: *const buf_2d = (*ms_params).ms_buffers.src;
    let ref_0: *const buf_2d = (*ms_params).ms_buffers.ref_0;
    let ref_stride: i32 = (*ref_0).stride;
    let mut best_sad: u32 = i32::MAX as u32;
    let mut r: i32 = 0;
    let mut c: i32 = 0;
    let mut i: i32 = 0;
    let mut start_col: i32 = 0;
    let mut end_col: i32 = 0;
    let mut start_row: i32 = 0;
    let mut end_row: i32 = 0;
    let col_step: i32 = if step > 1 { step } else { 4 };
    if cfg!(debug_assertions) as i32 != 0 && !(step >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"step >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
            1556 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"exhaustive_mesh_search\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    clamp_fullmv(&raw mut start_mv, &(*ms_params).mv_limits);
    *best_mv = start_mv;
    best_sad = get_mvpred_sad(
        ms_params,
        src,
        get_buf_from_fullmv(ref_0, &raw mut start_mv),
        ref_stride,
    ) as u32;
    best_sad = best_sad.wrapping_add(mvsad_err_cost_(&raw mut start_mv, mv_cost_params) as u32);
    start_row = if -range > (*ms_params).mv_limits.row_min - start_mv.row as i32 {
        -range
    } else {
        (*ms_params).mv_limits.row_min - start_mv.row as i32
    };
    start_col = if -range > (*ms_params).mv_limits.col_min - start_mv.col as i32 {
        -range
    } else {
        (*ms_params).mv_limits.col_min - start_mv.col as i32
    };
    end_row = if range < (*ms_params).mv_limits.row_max - start_mv.row as i32 {
        range
    } else {
        (*ms_params).mv_limits.row_max - start_mv.row as i32
    };
    end_col = if range < (*ms_params).mv_limits.col_max - start_mv.col as i32 {
        range
    } else {
        (*ms_params).mv_limits.col_max - start_mv.col as i32
    };
    r = start_row;
    while r <= end_row {
        c = start_col;
        while c <= end_col {
            if step > 1 {
                let mv: FULLPEL_MV = {
                    let init = fullpel_mv {
                        row: (start_mv.row as i32 + r) as i16,
                        col: (start_mv.col as i32 + c) as i16,
                    };
                    init
                };
                let sad: u32 =
                    get_mvpred_sad(ms_params, src, get_buf_from_fullmv(ref_0, &mv), ref_stride)
                        as u32;
                update_mvs_and_sad(
                    sad,
                    &mv,
                    mv_cost_params,
                    &raw mut best_sad,
                    0 as *mut u32,
                    best_mv,
                    second_best_mv,
                );
            } else if c + 3 <= end_col {
                let mut sads: [u32; 4] = [0; 4];
                let mut addrs: [*const u8; 4] = [0 as *const u8; 4];
                i = 0;
                while i < 4 {
                    let mv_0: FULLPEL_MV = {
                        let init = fullpel_mv {
                            row: (start_mv.row as i32 + r) as i16,
                            col: (start_mv.col as i32 + c + i) as i16,
                        };
                        init
                    };
                    addrs[i as usize] = get_buf_from_fullmv(ref_0, &mv_0);
                    i += 1;
                }
                ((*ms_params).sdx4df).expect("non-null function pointer")(
                    (*src).buf,
                    (*src).stride,
                    addrs.as_mut_ptr() as *const *const u8,
                    ref_stride,
                    sads.as_mut_ptr(),
                );
                i = 0;
                while i < 4 {
                    if sads[i as usize] < best_sad {
                        let mv_1: FULLPEL_MV = {
                            let init = fullpel_mv {
                                row: (start_mv.row as i32 + r) as i16,
                                col: (start_mv.col as i32 + c + i) as i16,
                            };
                            init
                        };
                        update_mvs_and_sad(
                            sads[i as usize],
                            &mv_1,
                            mv_cost_params,
                            &raw mut best_sad,
                            0 as *mut u32,
                            best_mv,
                            second_best_mv,
                        );
                    }
                    i += 1;
                }
            } else {
                i = 0;
                while i < end_col - c {
                    let mv_2: FULLPEL_MV = {
                        let init = fullpel_mv {
                            row: (start_mv.row as i32 + r) as i16,
                            col: (start_mv.col as i32 + c + i) as i16,
                        };
                        init
                    };
                    let sad_0: u32 = get_mvpred_sad(
                        ms_params,
                        src,
                        get_buf_from_fullmv(ref_0, &mv_2),
                        ref_stride,
                    ) as u32;
                    update_mvs_and_sad(
                        sad_0,
                        &mv_2,
                        mv_cost_params,
                        &raw mut best_sad,
                        0 as *mut u32,
                        best_mv,
                        second_best_mv,
                    );
                    i += 1;
                }
            }
            c += col_step;
        }
        r += step;
    }
    return best_sad as i32;
}
unsafe extern "C-unwind" fn full_pixel_exhaustive(
    start_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    mesh_patterns: *const MESH_PATTERN,
    cost_list: *mut i32,
    best_mv: *mut FULLPEL_MV,
    mv_stats: *mut FULLPEL_MV_STATS,
    second_best_mv: *mut FULLPEL_MV,
) -> i32 {
    let kMinRange: i32 = 7;
    let kMaxRange: i32 = 256;
    let kMinInterval: i32 = 1;
    let mut bestsme: i32 = 0;
    let mut i: i32 = 0;
    let mut interval: i32 = (*mesh_patterns.offset(0)).interval;
    let mut range: i32 = (*mesh_patterns.offset(0)).range;
    let mut baseline_interval_divisor: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && !(((*ms_params).ms_buffers.second_pred).is_null()) {
        crate::platform::ferrisma_assert_fail(
            b"!ms_params->ms_buffers.second_pred && \"Mesh search does not support compound mode!\"\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8
                as *const core::ffi::c_char,
            1635 as u32,
            (::core::mem::transmute::<
                [u8; 22],
                [core::ffi::c_char; 22],
            >(*b"full_pixel_exhaustive\0"))
                .as_ptr(),
        );
    } else {
    };
    *best_mv = start_mv;
    if range < kMinRange || range > kMaxRange || interval < kMinInterval || interval > range {
        return i32::MAX;
    }
    baseline_interval_divisor = range / interval;
    range = if range
        > 5 * (if abs((*best_mv).row as i32) > abs((*best_mv).col as i32) {
            abs((*best_mv).row as i32)
        } else {
            abs((*best_mv).col as i32)
        }) / 4
    {
        range
    } else {
        5 * (if abs((*best_mv).row as i32) > abs((*best_mv).col as i32) {
            abs((*best_mv).row as i32)
        } else {
            abs((*best_mv).col as i32)
        }) / 4
    };
    range = if range < kMaxRange { range } else { kMaxRange };
    interval = if interval > range / baseline_interval_divisor {
        interval
    } else {
        range / baseline_interval_divisor
    };
    if (*ms_params).fine_search_interval != 0 {
        interval = if interval < 4 { interval } else { 4 };
    }
    bestsme = exhaustive_mesh_search(
        *best_mv,
        ms_params,
        range,
        interval,
        best_mv,
        second_best_mv,
    );
    if interval > kMinInterval && range > kMinRange {
        i = 1;
        while i < MAX_MESH_STEP {
            bestsme = exhaustive_mesh_search(
                *best_mv,
                ms_params,
                (*mesh_patterns.offset(i as isize)).range,
                (*mesh_patterns.offset(i as isize)).interval,
                best_mv,
                second_best_mv,
            );
            if (*mesh_patterns.offset(i as isize)).interval == 1 {
                break;
            }
            i += 1;
        }
    }
    if bestsme < i32::MAX {
        bestsme = get_mvpred_var_cost(ms_params, best_mv, mv_stats);
    }
    if !cost_list.is_null() {
        let costlist_has_sad: i32 = 0;
        calc_int_sad_list(*best_mv, ms_params, cost_list, costlist_has_sad);
    }
    return bestsme;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_refining_search_8p_c"
)]
pub unsafe extern "C-unwind" fn av1_refining_search_8p_c(
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    start_mv: FULLPEL_MV,
    best_mv: *mut FULLPEL_MV,
) -> i32 {
    static neighbors: [search_neighbors; 8] = [
        {
            let init = search_neighbors {
                coord: {
                    let init = fullpel_mv {
                        row: -1 as i16,
                        col: 0 as i16,
                    };
                    init
                },
                coord_offset: -1 * SEARCH_GRID_STRIDE_8P + 0,
            };
            init
        },
        {
            let init = search_neighbors {
                coord: {
                    let init = fullpel_mv {
                        row: 0 as i16,
                        col: -1 as i16,
                    };
                    init
                },
                coord_offset: 0 * SEARCH_GRID_STRIDE_8P - 1,
            };
            init
        },
        {
            let init = search_neighbors {
                coord: {
                    let init = fullpel_mv {
                        row: 0 as i16,
                        col: 1 as i16,
                    };
                    init
                },
                coord_offset: 0 * SEARCH_GRID_STRIDE_8P + 1,
            };
            init
        },
        {
            let init = search_neighbors {
                coord: {
                    let init = fullpel_mv {
                        row: 1 as i16,
                        col: 0 as i16,
                    };
                    init
                },
                coord_offset: 1 * SEARCH_GRID_STRIDE_8P + 0,
            };
            init
        },
        {
            let init = search_neighbors {
                coord: {
                    let init = fullpel_mv {
                        row: -1 as i16,
                        col: -1 as i16,
                    };
                    init
                },
                coord_offset: -1 * SEARCH_GRID_STRIDE_8P - 1,
            };
            init
        },
        {
            let init = search_neighbors {
                coord: {
                    let init = fullpel_mv {
                        row: 1 as i16,
                        col: -1 as i16,
                    };
                    init
                },
                coord_offset: 1 * SEARCH_GRID_STRIDE_8P - 1,
            };
            init
        },
        {
            let init = search_neighbors {
                coord: {
                    let init = fullpel_mv {
                        row: -1 as i16,
                        col: 1 as i16,
                    };
                    init
                },
                coord_offset: -1 * SEARCH_GRID_STRIDE_8P + 1,
            };
            init
        },
        {
            let init = search_neighbors {
                coord: {
                    let init = fullpel_mv {
                        row: 1 as i16,
                        col: 1 as i16,
                    };
                    init
                },
                coord_offset: 1 * SEARCH_GRID_STRIDE_8P + 1,
            };
            init
        },
    ];
    let mut do_refine_search_grid: [u8; 49] = [
        0 as u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let mut grid_center: i32 = SEARCH_GRID_CENTER_8P;
    let mut grid_coord: i32 = grid_center;
    let mv_cost_params: *const MV_COST_PARAMS = &(*ms_params).mv_cost_params;
    let mv_limits: *const FullMvLimits = &(*ms_params).mv_limits;
    let ms_buffers: *const MSBuffers = &(*ms_params).ms_buffers;
    let src: *const buf_2d = (*ms_buffers).src;
    let ref_0: *const buf_2d = (*ms_buffers).ref_0;
    let ref_stride: i32 = (*ref_0).stride;
    *best_mv = start_mv;
    clamp_fullmv(best_mv, mv_limits);
    let mut best_sad: u32 = get_mvpred_compound_sad(
        ms_params,
        src,
        get_buf_from_fullmv(ref_0, best_mv),
        ref_stride,
    ) as u32;
    best_sad = best_sad.wrapping_add(mvsad_err_cost_(best_mv, mv_cost_params) as u32);
    do_refine_search_grid[grid_coord as usize] = 1 as u8;
    let mut i: i32 = 0;
    while i < SEARCH_RANGE_8P {
        let mut best_site: i32 = -1;
        let mut j: i32 = 0;
        while j < 8 {
            grid_coord = grid_center + neighbors[j as usize].coord_offset;
            if !(do_refine_search_grid[grid_coord as usize] as i32 == 1) {
                let mv: FULLPEL_MV = {
                    let init = fullpel_mv {
                        row: ((*best_mv).row as i32 + neighbors[j as usize].coord.row as i32)
                            as i16,
                        col: ((*best_mv).col as i32 + neighbors[j as usize].coord.col as i32)
                            as i16,
                    };
                    init
                };
                do_refine_search_grid[grid_coord as usize] = 1 as u8;
                if av1_is_fullmv_in_range(mv_limits, mv) != 0 {
                    let mut sad: u32 = 0;
                    sad = get_mvpred_compound_sad(
                        ms_params,
                        src,
                        get_buf_from_fullmv(ref_0, &mv),
                        ref_stride,
                    ) as u32;
                    if sad < best_sad {
                        sad = sad.wrapping_add(mvsad_err_cost_(&mv, mv_cost_params) as u32);
                        if sad < best_sad {
                            best_sad = sad;
                            best_site = j;
                        }
                    }
                }
            }
            j += 1;
        }
        if best_site == -1 {
            break;
        }
        (*best_mv).row =
            ((*best_mv).row as i32 + neighbors[best_site as usize].coord.row as i32) as i16;
        (*best_mv).col =
            ((*best_mv).col as i32 + neighbors[best_site as usize].coord.col as i32) as i16;
        grid_center += neighbors[best_site as usize].coord_offset;
        i += 1;
    }
    return best_sad as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_full_pixel_search")]
pub unsafe extern "C-unwind" fn av1_full_pixel_search(
    start_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    step_param: i32,
    cost_list: *mut i32,
    best_mv: *mut FULLPEL_MV,
    best_mv_stats: *mut FULLPEL_MV_STATS,
    second_best_mv: *mut FULLPEL_MV,
) -> i32 {
    let bsize: BLOCK_SIZE = (*ms_params).bsize;
    let search_method: SEARCH_METHODS = (*ms_params).search_method;
    let is_intra_mode: i32 = (*ms_params).is_intra_mode;
    let mut run_mesh_search: i32 = (*ms_params).run_mesh_search;
    let mut var: i32 = 0;
    (*(best_mv as *mut int_mv)).as_int = INVALID_MV as u32;
    if !second_best_mv.is_null() {
        (*(second_best_mv as *mut int_mv)).as_int = INVALID_MV as u32;
    }
    if !cost_list.is_null() {
        *cost_list.offset(0) = i32::MAX;
        *cost_list.offset(1) = i32::MAX;
        *cost_list.offset(2) = i32::MAX;
        *cost_list.offset(3) = i32::MAX;
        *cost_list.offset(4) = i32::MAX;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !((*(*ms_params).ms_buffers.ref_0).stride == (*(*ms_params).search_sites).stride)
    {
        crate::platform::ferrisma_assert_fail(
            b"ms_params->ms_buffers.ref->stride == ms_params->search_sites->stride\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
            1793 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_full_pixel_search\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    match search_method as i32 {
        7 => {
            var = fast_bigdia_search(
                start_mv,
                ms_params,
                step_param,
                0,
                cost_list,
                best_mv,
                best_mv_stats,
            );
        }
        8 => {
            var = vfast_dia_search(
                start_mv,
                ms_params,
                step_param,
                0,
                cost_list,
                best_mv,
                best_mv_stats,
            );
        }
        6 => {
            var = fast_dia_search(
                start_mv,
                ms_params,
                step_param,
                0,
                cost_list,
                best_mv,
                best_mv_stats,
            );
        }
        4 => {
            var = hex_search(
                start_mv,
                ms_params,
                step_param,
                1,
                cost_list,
                best_mv,
                best_mv_stats,
            );
        }
        5 => {
            var = bigdia_search(
                start_mv,
                ms_params,
                step_param,
                1,
                cost_list,
                best_mv,
                best_mv_stats,
            );
        }
        1 | 2 | 0 | 3 => {
            var = full_pixel_diamond(
                start_mv,
                ms_params,
                step_param,
                cost_list,
                best_mv,
                best_mv_stats,
                second_best_mv,
            );
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Invalid search method.\"\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
                    1823 as u32,
                    (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                        *b"av1_full_pixel_search\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    if run_mesh_search == 0
        && (search_method as i32 == NSTEP as i32 || search_method as i32 == NSTEP_8PT as i32)
        && ((*ms_params).ms_buffers.second_pred).is_null()
    {
        let mut exhaustive_thr: i32 = (*ms_params).force_mesh_thresh;
        exhaustive_thr >>= 10
            - (mi_size_wide_log2[bsize as usize] as i32 + mi_size_high_log2[bsize as usize] as i32);
        if var > exhaustive_thr {
            run_mesh_search = 1;
        }
    }
    if is_intra_mode == 0 && (*ms_params).prune_mesh_search != 0 {
        let full_pel_mv_diff: i32 = if abs(start_mv.row as i32 - (*best_mv).row as i32)
            > abs(start_mv.col as i32 - (*best_mv).col as i32)
        {
            abs(start_mv.row as i32 - (*best_mv).row as i32) as i32
        } else {
            abs(start_mv.col as i32 - (*best_mv).col as i32) as i32
        };
        if full_pel_mv_diff <= (*ms_params).mesh_search_mv_diff_threshold {
            run_mesh_search = 0;
        }
    }
    if (*ms_params).sdf != (*(*ms_params).vfp).sdf {
        let src: *const buf_2d = (*ms_params).ms_buffers.src;
        let ref_0: *const buf_2d = (*ms_params).ms_buffers.ref_0;
        let src_stride: i32 = (*src).stride;
        let ref_stride: i32 = (*ref_0).stride;
        let src_address: *const u8 = (*src).buf;
        let best_address: *const u8 = get_buf_from_fullmv(ref_0, best_mv);
        let sad: i32 = ((*(*ms_params).vfp).sdf).expect("non-null function pointer")(
            src_address,
            src_stride,
            best_address,
            ref_stride,
        ) as i32;
        let skip_sad: i32 = ((*(*ms_params).vfp).sdsf).expect("non-null function pointer")(
            src_address,
            src_stride,
            best_address,
            ref_stride,
        ) as i32;
        let kSADThresh: i32 = 1
            << mi_size_wide_log2[bsize as usize] as i32 + mi_size_high_log2[bsize as usize] as i32;
        if sad > kSADThresh && abs(skip_sad - sad) * 10 >= (if sad > 1 { sad } else { 1 }) * 9 {
            let mut new_ms_params: FULLPEL_MOTION_SEARCH_PARAMS = *ms_params;
            new_ms_params.sdf = (*new_ms_params.vfp).sdf;
            new_ms_params.sdx4df = (*new_ms_params.vfp).sdx4df;
            new_ms_params.sdx3df = (*new_ms_params.vfp).sdx3df;
            return av1_full_pixel_search(
                start_mv,
                &raw mut new_ms_params,
                step_param,
                cost_list,
                best_mv,
                best_mv_stats,
                second_best_mv,
            );
        }
    }
    if run_mesh_search != 0 {
        let mut var_ex: i32 = 0;
        let mut tmp_mv_ex: FULLPEL_MV = fullpel_mv { row: 0, col: 0 };
        let mut tmp_mv_stats: FULLPEL_MV_STATS = FULLPEL_MV_STATS {
            err_cost: 0,
            distortion: 0,
            sse: 0,
        };
        let mesh_patterns: *const MESH_PATTERN = (*ms_params).mesh_patterns[is_intra_mode as usize];
        var_ex = full_pixel_exhaustive(
            *best_mv,
            ms_params,
            mesh_patterns as *const MESH_PATTERN,
            cost_list,
            &raw mut tmp_mv_ex,
            &raw mut tmp_mv_stats,
            second_best_mv,
        );
        if var_ex < var {
            var = var_ex;
            *best_mv_stats = tmp_mv_stats;
            *best_mv = tmp_mv_ex;
        }
    }
    return var;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_intrabc_hash_search"
)]
pub unsafe extern "C-unwind" fn av1_intrabc_hash_search(
    cpi: *const AV1_COMP,
    xd: *const MACROBLOCKD,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    intrabc_hash_info: *mut IntraBCHashInfo,
    best_mv: *mut FULLPEL_MV,
) -> i32 {
    if av1_use_hash_me(cpi) == 0 {
        return i32::MAX;
    }
    let bsize: BLOCK_SIZE = (*ms_params).bsize;
    let block_width: i32 = block_size_wide[bsize as usize] as i32;
    let block_height: i32 = block_size_high[bsize as usize] as i32;
    if block_width != block_height {
        return i32::MAX;
    }
    let mv_limits: *const FullMvLimits = &(*ms_params).mv_limits;
    let ms_buffer: *const MSBuffers = &(*ms_params).ms_buffers;
    let src: *const u8 = (*(*ms_buffer).src).buf;
    let src_stride: i32 = (*(*ms_buffer).src).stride;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let x_pos: i32 = mi_col * MI_SIZE;
    let y_pos: i32 = mi_row * MI_SIZE;
    let mut hash_value1: u32 = 0;
    let mut hash_value2: u32 = 0;
    let mut best_hash_cost: i32 = i32::MAX;
    let ref_frame_hash: *mut hash_table = &raw mut (*intrabc_hash_info).intrabc_hash_table;
    av1_get_block_hash_value(
        intrabc_hash_info,
        src,
        src_stride,
        block_width,
        &raw mut hash_value1,
        &raw mut hash_value2,
        is_cur_buf_hbd(xd),
    );
    let mut count: i32 = av1_hash_table_count(ref_frame_hash, hash_value1) as i32;
    if count <= 1 {
        return i32::MAX;
    }
    if (*cpi).sf.mv_sf.prune_intrabc_candidate_block_hash_search != 0 {
        count = if 64 < count { 64 } else { count };
    }
    let mut iterator: VectorIterator = av1_hash_get_first_iterator(ref_frame_hash, hash_value1);
    let mut i: i32 = 0;
    while i < count {
        let ref_block_hash: block_hash = *(aom_iterator_get(&raw mut iterator) as *mut block_hash);
        if hash_value2 == ref_block_hash.hash_value2 {
            let dv: MV = {
                let init = mv {
                    row: ((ref_block_hash.y as i32 - y_pos) * 8) as i16,
                    col: ((ref_block_hash.x as i32 - x_pos) * 8) as i16,
                };
                init
            };
            if !(av1_is_dv_valid(
                dv,
                &(*cpi).common,
                xd,
                mi_row,
                mi_col,
                bsize,
                (*(*cpi).common.seq_params).mib_size_log2,
            ) == 0)
            {
                let mut hash_mv: FULLPEL_MV = fullpel_mv { row: 0, col: 0 };
                hash_mv.col = (ref_block_hash.x as i32 - x_pos) as i16;
                hash_mv.row = (ref_block_hash.y as i32 - y_pos) as i16;
                if !(av1_is_fullmv_in_range(mv_limits, hash_mv) == 0) {
                    let mut mv_stats: FULLPEL_MV_STATS = FULLPEL_MV_STATS {
                        err_cost: 0,
                        distortion: 0,
                        sse: 0,
                    };
                    let refCost: i32 =
                        get_mvpred_var_cost(ms_params, &raw mut hash_mv, &raw mut mv_stats) as i32;
                    if refCost < best_hash_cost {
                        best_hash_cost = refCost;
                        *best_mv = hash_mv;
                    }
                }
            }
        }
        i += 1;
        aom_iterator_increment(&raw mut iterator);
    }
    return best_hash_cost;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_vector_match")]
pub unsafe extern "C-unwind" fn av1_vector_match(
    ref_0: *const i16,
    src: *const i16,
    bwl: i32,
    search_size_top: i32,
    search_size_bottom: i32,
    full_search: i32,
    sad: *mut i32,
) -> i32 {
    let mut best_sad: i32 = i32::MAX;
    let mut this_sad: i32 = 0;
    let mut d: i32 = 0;
    let mut center: i32 = 0;
    let mut offset: i32 = 0;
    let bw: i32 = search_size_top + search_size_bottom;
    if full_search != 0 {
        d = 0;
        while d <= bw {
            this_sad = aom_vector_var_c(&*ref_0.offset(d as isize), src, bwl);
            if this_sad < best_sad {
                best_sad = this_sad;
                offset = d;
            }
            d += 1;
        }
        center = offset;
        *sad = best_sad;
        return center - search_size_top;
    }
    d = 0;
    while d <= bw {
        this_sad = aom_vector_var_c(&*ref_0.offset(d as isize), src, bwl);
        if this_sad < best_sad {
            best_sad = this_sad;
            offset = d;
        }
        d += 16;
    }
    center = offset;
    d = -8;
    while d <= 8 {
        let this_pos: i32 = offset + d;
        if !(this_pos < 0 || this_pos > bw) {
            this_sad = aom_vector_var_c(&*ref_0.offset(this_pos as isize), src, bwl);
            if this_sad < best_sad {
                best_sad = this_sad;
                center = this_pos;
            }
        }
        d += 16;
    }
    offset = center;
    d = -4;
    while d <= 4 {
        let this_pos_0: i32 = offset + d;
        if !(this_pos_0 < 0 || this_pos_0 > bw) {
            this_sad = aom_vector_var_c(&*ref_0.offset(this_pos_0 as isize), src, bwl);
            if this_sad < best_sad {
                best_sad = this_sad;
                center = this_pos_0;
            }
        }
        d += 8;
    }
    offset = center;
    d = -2;
    while d <= 2 {
        let this_pos_1: i32 = offset + d;
        if !(this_pos_1 < 0 || this_pos_1 > bw) {
            this_sad = aom_vector_var_c(&*ref_0.offset(this_pos_1 as isize), src, bwl);
            if this_sad < best_sad {
                best_sad = this_sad;
                center = this_pos_1;
            }
        }
        d += 4;
    }
    offset = center;
    d = -1;
    while d <= 1 {
        let this_pos_2: i32 = offset + d;
        if !(this_pos_2 < 0 || this_pos_2 > bw) {
            this_sad = aom_vector_var_c(&*ref_0.offset(this_pos_2 as isize), src, bwl);
            if this_sad < best_sad {
                best_sad = this_sad;
                center = this_pos_2;
            }
        }
        d += 2;
    }
    *sad = best_sad;
    return center - search_size_top;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_int_pro_motion_estimation"
)]
pub unsafe extern "C-unwind" fn av1_int_pro_motion_estimation(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    ref_mv: *const MV,
    y_sad_zero: *mut u32,
    me_search_size_col: i32,
    me_search_size_row: i32,
    is_var_part: i32,
    use_larger_search: i32,
) -> u32 {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let mut backup_yv12: [buf_2d; 3] = [
        {
            let init = buf_2d {
                buf: 0 as *mut u8,
                buf0: 0 as *mut u8,
                width: 0,
                height: 0,
                stride: 0,
            };
            init
        },
        buf_2d {
            buf: 0 as *mut u8,
            buf0: 0 as *mut u8,
            width: 0,
            height: 0,
            stride: 0,
        },
        buf_2d {
            buf: 0 as *mut u8,
            buf0: 0 as *mut u8,
            width: 0,
            height: 0,
            stride: 0,
        },
    ];
    let mut idx: i32 = 0;
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let bh: i32 = block_size_high[bsize as usize] as i32;
    let is_screen: i32 =
        ((*cpi).oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32) as i32;
    let full_search: i32 = is_screen;
    let scroll_superblock: bool =
        use_larger_search != 0 && bsize as i32 == (*(*cm).seq_params).sb_size as i32;
    let border: i32 = ((*cpi).oxcf.border_in_pixels >> 4) << 4;
    let mut search_size_width_left: i32 = me_search_size_col;
    let mut search_size_width_right: i32 = me_search_size_col;
    let mut search_size_height_top: i32 = me_search_size_row;
    let mut search_size_height_bottom: i32 = me_search_size_row;
    if scroll_superblock as i32 != 0 && is_var_part != 0 {
        if (mi_col << 2) - search_size_width_left < -border {
            search_size_width_left = (mi_col << 2) + border;
        }
        if (mi_col << 2) + search_size_width_right + bw > (*cm).width + border {
            search_size_width_right = (*cm).width + border - (mi_col << 2) - bw;
        }
    } else if (mi_col << 2) - search_size_width_left < -border
        || (mi_col << 2) + search_size_width_right + bw > (*cm).width + border
    {
        search_size_width_left = if border < (mi_col << 2) + border {
            border
        } else {
            (mi_col << 2) + border
        };
        search_size_width_right = if border < (*cm).width + border - (mi_col << 2) - bw {
            border
        } else {
            (*cm).width + border - (mi_col << 2) - bw
        };
    }
    if scroll_superblock as i32 != 0 && is_var_part != 0 {
        if (mi_row << 2) - search_size_height_top < -border {
            search_size_height_top = (mi_row << 2) + border;
        }
        if (mi_row << 2) + search_size_height_bottom + bh > (*cm).height + border {
            search_size_height_bottom = (*cm).height + border - (mi_row << 2) - bh;
        }
    } else if (mi_row << 2) - search_size_height_top < -border
        || (mi_row << 2) + search_size_height_bottom + bh > (*cm).height + border
    {
        search_size_height_top = if border < (mi_row << 2) + border {
            border
        } else {
            (mi_row << 2) + border
        };
        search_size_height_bottom = if border < (*cm).height + border - (mi_row << 2) - bh {
            border
        } else {
            (*cm).height + border - (mi_row << 2) - bh
        };
    }
    search_size_width_left &= !(15);
    search_size_width_right &= !(15);
    search_size_height_top &= !(15);
    search_size_height_bottom &= !(15);
    let src_stride: i32 = (*x).plane[0].src.stride;
    let mut ref_buf: *const u8 = 0 as *const u8;
    let mut src_buf: *const u8 = 0 as *const u8;
    let best_int_mv: *mut int_mv =
        &raw mut *((**((*xd).mi).offset(0)).mv).as_mut_ptr().offset(0) as *mut int_mv;
    let mut best_sad: u32 = 0;
    let mut tmp_sad: u32 = 0;
    let mut this_sad: [u32; 4] = [0; 4];
    let mut best_sad_col: i32 = 0;
    let mut best_sad_row: i32 = 0;
    let row_norm_factor: i32 = mi_size_high_log2[bsize as usize] as i32 + 1;
    let col_norm_factor: i32 = 3 + (bw >> 5);
    let scaled_ref_frame: *const YV12_BUFFER_CONFIG =
        av1_get_scaled_ref_frame(cpi as *const AV1_COMP, (*mi).ref_frame[0] as i32);
    static search_pos: [MV; 4] = [
        {
            let init = mv {
                row: -1 as i16,
                col: 0 as i16,
            };
            init
        },
        {
            let init = mv {
                row: 0 as i16,
                col: -1 as i16,
            };
            init
        },
        {
            let init = mv {
                row: 0 as i16,
                col: 1 as i16,
            };
            init
        },
        {
            let init = mv {
                row: 1 as i16,
                col: 0 as i16,
            };
            init
        },
    ];
    if !scaled_ref_frame.is_null() {
        let mut i: i32 = 0;
        i = 0;
        while i < MAX_MB_PLANE {
            backup_yv12[i as usize] = (*xd).plane[i as usize].pre[0];
            i += 1;
        }
        av1_setup_pre_planes(
            xd,
            0,
            scaled_ref_frame,
            mi_row,
            mi_col,
            0 as *const scale_factors,
            MAX_MB_PLANE,
        );
    }
    let ref_stride: i32 = (*xd).plane[0].pre[0].stride;
    if (*xd).bd != 8 {
        (*best_int_mv).as_fullmv = kZeroFullMv;
        best_sad = ((*(*cpi).ppi).fn_ptr[bsize as usize].sdf).expect("non-null function pointer")(
            (*x).plane[0].src.buf,
            src_stride,
            (*xd).plane[0].pre[0].buf,
            ref_stride,
        );
        if !scaled_ref_frame.is_null() {
            let mut i_0: i32 = 0;
            i_0 = 0;
            while i_0 < MAX_MB_PLANE {
                (*xd).plane[i_0 as usize].pre[0] = backup_yv12[i_0 as usize];
                i_0 += 1;
            }
        }
        return best_sad;
    }
    let width_ref_buf: i32 = search_size_width_left + search_size_width_right + bw;
    let height_ref_buf: i32 = search_size_height_top + search_size_height_bottom + bh;
    let hbuf: *mut i16 =
        aom_malloc((width_ref_buf as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize))
            as *mut i16;
    let vbuf: *mut i16 =
        aom_malloc((height_ref_buf as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize))
            as *mut i16;
    let src_hbuf: *mut i16 =
        aom_malloc((bw as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize)) as *mut i16;
    let src_vbuf: *mut i16 =
        aom_malloc((bh as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize)) as *mut i16;
    if hbuf.is_null() || vbuf.is_null() || src_hbuf.is_null() || src_vbuf.is_null() {
        aom_free(hbuf as *mut core::ffi::c_void);
        aom_free(vbuf as *mut core::ffi::c_void);
        aom_free(src_hbuf as *mut core::ffi::c_void);
        aom_free(src_vbuf as *mut core::ffi::c_void);
        aom_internal_error(
            (*xd).error_info as *mut aom_internal_error_info,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate hbuf, vbuf, src_hbuf, or src_vbuf\0" as *const u8
                as *const core::ffi::c_char,
        );
    }
    ref_buf = ((*xd).plane[0].pre[0].buf).offset(-(search_size_width_left as isize));
    aom_int_pro_row_c(
        hbuf,
        ref_buf,
        ref_stride,
        width_ref_buf,
        bh,
        row_norm_factor,
    );
    ref_buf = ((*xd).plane[0].pre[0].buf).offset(-((search_size_height_top * ref_stride) as isize));
    aom_int_pro_col_c(
        vbuf,
        ref_buf,
        ref_stride,
        bw,
        height_ref_buf,
        col_norm_factor,
    );
    src_buf = (*x).plane[0].src.buf;
    aom_int_pro_row_c(src_hbuf, src_buf, src_stride, bw, bh, row_norm_factor);
    aom_int_pro_col_c(src_vbuf, src_buf, src_stride, bw, bh, col_norm_factor);
    (*best_int_mv).as_fullmv.col = av1_vector_match(
        hbuf,
        src_hbuf,
        mi_size_wide_log2[bsize as usize] as i32,
        search_size_width_left,
        search_size_width_right,
        full_search,
        &raw mut best_sad_col,
    ) as i16;
    (*best_int_mv).as_fullmv.row = av1_vector_match(
        vbuf,
        src_vbuf,
        mi_size_high_log2[bsize as usize] as i32,
        search_size_height_top,
        search_size_height_bottom,
        full_search,
        &raw mut best_sad_row,
    ) as i16;
    if is_screen != 0 {
        if best_sad_col < best_sad_row {
            (*best_int_mv).as_fullmv.row = 0 as i16;
        } else {
            (*best_int_mv).as_fullmv.col = 0 as i16;
        }
    }
    let mut this_mv: FULLPEL_MV = (*best_int_mv).as_fullmv;
    src_buf = (*x).plane[0].src.buf;
    ref_buf = get_buf_from_fullmv(
        &raw mut *((*((*xd).plane).as_mut_ptr().offset(0)).pre)
            .as_mut_ptr()
            .offset(0),
        &raw mut this_mv,
    );
    best_sad = ((*(*cpi).ppi).fn_ptr[bsize as usize].sdf).expect("non-null function pointer")(
        src_buf, src_stride, ref_buf, ref_stride,
    );
    if is_screen == 0 && scroll_superblock as i32 != 0 {
        if best_sad_col < best_sad_row && best_sad_col < best_sad as i32 {
            (*best_int_mv).as_fullmv.row = 0 as i16;
            best_sad = best_sad_col as u32;
        } else if best_sad_row < best_sad_col && best_sad_row < best_sad as i32 {
            (*best_int_mv).as_fullmv.col = 0 as i16;
            best_sad = best_sad_row as u32;
        }
    }
    if (*best_int_mv).as_int != 0 as u32 {
        tmp_sad = ((*(*cpi).ppi).fn_ptr[bsize as usize].sdf).expect("non-null function pointer")(
            (*x).plane[0].src.buf,
            src_stride,
            (*xd).plane[0].pre[0].buf,
            ref_stride,
        );
        *y_sad_zero = tmp_sad;
        if tmp_sad < best_sad {
            (*best_int_mv).as_fullmv = kZeroFullMv;
            this_mv = (*best_int_mv).as_fullmv;
            ref_buf = (*xd).plane[0].pre[0].buf;
            best_sad = tmp_sad;
        }
    } else {
        *y_sad_zero = best_sad;
    }
    if !scroll_superblock {
        let pos: [*const u8; 4] = [
            ref_buf.offset(-(ref_stride as isize)),
            ref_buf.offset(-(1 as isize)),
            ref_buf.offset(1),
            ref_buf.offset(ref_stride as isize),
        ];
        ((*(*cpi).ppi).fn_ptr[bsize as usize].sdx4df).expect("non-null function pointer")(
            src_buf,
            src_stride,
            pos.as_ptr(),
            ref_stride,
            this_sad.as_mut_ptr(),
        );
        idx = 0;
        while idx < 4 {
            if this_sad[idx as usize] < best_sad {
                best_sad = this_sad[idx as usize];
                (*best_int_mv).as_fullmv.row =
                    (search_pos[idx as usize].row as i32 + this_mv.row as i32) as i16;
                (*best_int_mv).as_fullmv.col =
                    (search_pos[idx as usize].col as i32 + this_mv.col as i32) as i16;
            }
            idx += 1;
        }
        if this_sad[0] < this_sad[3] {
            this_mv.row = (this_mv.row as i32 - 1) as i16;
        } else {
            this_mv.row = (this_mv.row as i32 + 1) as i16;
        }
        if this_sad[1] < this_sad[2] {
            this_mv.col = (this_mv.col as i32 - 1) as i16;
        } else {
            this_mv.col = (this_mv.col as i32 + 1) as i16;
        }
        ref_buf = get_buf_from_fullmv(
            &raw mut *((*((*xd).plane).as_mut_ptr().offset(0)).pre)
                .as_mut_ptr()
                .offset(0),
            &raw mut this_mv,
        );
        tmp_sad = ((*(*cpi).ppi).fn_ptr[bsize as usize].sdf).expect("non-null function pointer")(
            src_buf, src_stride, ref_buf, ref_stride,
        );
        if best_sad > tmp_sad {
            (*best_int_mv).as_fullmv = this_mv;
            best_sad = tmp_sad;
        }
    }
    let mut mv_limits: FullMvLimits = (*x).mv_limits;
    av1_set_mv_search_range(&raw mut mv_limits, ref_mv);
    clamp_fullmv(&raw mut (*best_int_mv).as_fullmv, &raw mut mv_limits);
    convert_fullmv_to_mv(best_int_mv);
    if !scaled_ref_frame.is_null() {
        let mut i_1: i32 = 0;
        i_1 = 0;
        while i_1 < MAX_MB_PLANE {
            (*xd).plane[i_1 as usize].pre[0] = backup_yv12[i_1 as usize];
            i_1 += 1;
        }
    }
    aom_free(hbuf as *mut core::ffi::c_void);
    aom_free(vbuf as *mut core::ffi::c_void);
    aom_free(src_hbuf as *mut core::ffi::c_void);
    aom_free(src_vbuf as *mut core::ffi::c_void);
    return best_sad;
}
#[inline]
unsafe extern "C-unwind" fn get_obmc_mvpred_var(
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    this_mv: *const FULLPEL_MV,
) -> i32 {
    let vfp: *const aom_variance_fn_ptr_t = (*ms_params).vfp;
    let mv_cost_params: *const MV_COST_PARAMS = &(*ms_params).mv_cost_params;
    let ms_buffers: *const MSBuffers = &(*ms_params).ms_buffers;
    let wsrc: *const i32 = (*ms_buffers).wsrc;
    let mask: *const i32 = (*ms_buffers).obmc_mask;
    let ref_buf: *const buf_2d = (*ms_buffers).ref_0;
    let mv: MV = get_mv_from_fullmv(this_mv) as MV;
    let mut unused: u32 = 0;
    return (((*vfp).ovf).expect("non-null function pointer")(
        get_buf_from_fullmv(ref_buf, this_mv),
        (*ref_buf).stride,
        wsrc,
        mask,
        &raw mut unused,
    ))
    .wrapping_add(mv_err_cost_(&mv, mv_cost_params) as u32) as i32;
}
unsafe extern "C-unwind" fn obmc_refining_search_sad(
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    best_mv: *mut FULLPEL_MV,
) -> i32 {
    let fn_ptr: *const aom_variance_fn_ptr_t = (*ms_params).vfp;
    let mv_cost_params: *const MV_COST_PARAMS = &(*ms_params).mv_cost_params;
    let ms_buffers: *const MSBuffers = &(*ms_params).ms_buffers;
    let wsrc: *const i32 = (*ms_buffers).wsrc;
    let mask: *const i32 = (*ms_buffers).obmc_mask;
    let ref_buf: *const buf_2d = (*ms_buffers).ref_0;
    let neighbors: [FULLPEL_MV; 4] = [
        {
            let init = fullpel_mv {
                row: -1 as i16,
                col: 0 as i16,
            };
            init
        },
        {
            let init = fullpel_mv {
                row: 0 as i16,
                col: -1 as i16,
            };
            init
        },
        {
            let init = fullpel_mv {
                row: 0 as i16,
                col: 1 as i16,
            };
            init
        },
        {
            let init = fullpel_mv {
                row: 1 as i16,
                col: 0 as i16,
            };
            init
        },
    ];
    let kSearchRange: i32 = 8;
    let mut best_sad: u32 = (((*fn_ptr).osdf).expect("non-null function pointer")(
        get_buf_from_fullmv(ref_buf, best_mv),
        (*ref_buf).stride,
        wsrc,
        mask,
    ))
    .wrapping_add(mvsad_err_cost_(best_mv, mv_cost_params) as u32);
    let mut i: i32 = 0;
    while i < kSearchRange {
        let mut best_site: i32 = -1;
        let mut j: i32 = 0;
        while j < 4 {
            let mv: FULLPEL_MV = {
                let init = fullpel_mv {
                    row: ((*best_mv).row as i32 + neighbors[j as usize].row as i32) as i16,
                    col: ((*best_mv).col as i32 + neighbors[j as usize].col as i32) as i16,
                };
                init
            };
            if av1_is_fullmv_in_range(&(*ms_params).mv_limits, mv) != 0 {
                let mut sad: u32 = ((*fn_ptr).osdf).expect("non-null function pointer")(
                    get_buf_from_fullmv(ref_buf, &mv),
                    (*ref_buf).stride,
                    wsrc,
                    mask,
                );
                if sad < best_sad {
                    sad = sad.wrapping_add(mvsad_err_cost_(&mv, mv_cost_params) as u32);
                    if sad < best_sad {
                        best_sad = sad;
                        best_site = j;
                    }
                }
            }
            j += 1;
        }
        if best_site == -1 {
            break;
        }
        (*best_mv).row = ((*best_mv).row as i32 + neighbors[best_site as usize].row as i32) as i16;
        (*best_mv).col = ((*best_mv).col as i32 + neighbors[best_site as usize].col as i32) as i16;
        i += 1;
    }
    return best_sad as i32;
}
unsafe extern "C-unwind" fn obmc_diamond_search_sad(
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    mut start_mv: FULLPEL_MV,
    best_mv: *mut FULLPEL_MV,
    search_step: i32,
    num00: *mut i32,
) -> i32 {
    let fn_ptr: *const aom_variance_fn_ptr_t = (*ms_params).vfp;
    let cfg: *const search_site_config = (*ms_params).search_sites;
    let mv_cost_params: *const MV_COST_PARAMS = &(*ms_params).mv_cost_params;
    let ms_buffers: *const MSBuffers = &(*ms_params).ms_buffers;
    let wsrc: *const i32 = (*ms_buffers).wsrc;
    let mask: *const i32 = (*ms_buffers).obmc_mask;
    let ref_buf: *const buf_2d = (*ms_buffers).ref_0;
    let tot_steps: i32 = (*cfg).num_search_steps - search_step;
    let mut best_address: *const u8 = 0 as *const u8;
    let mut init_ref: *const u8 = 0 as *const u8;
    let mut best_sad: i32 = i32::MAX;
    let mut best_site: i32 = 0;
    clamp_fullmv(&raw mut start_mv, &(*ms_params).mv_limits);
    init_ref = get_buf_from_fullmv(ref_buf, &raw mut start_mv);
    best_address = init_ref;
    *num00 = 0;
    *best_mv = start_mv;
    best_sad = (((*fn_ptr).osdf).expect("non-null function pointer")(
        best_address,
        (*ref_buf).stride,
        wsrc,
        mask,
    ))
    .wrapping_add(mvsad_err_cost_(best_mv, mv_cost_params) as u32) as i32;
    let mut step: i32 = tot_steps - 1;
    while step >= 0 {
        let site: *const search_site = ((*cfg).site[step as usize]).as_ptr();
        best_site = 0;
        let mut idx: i32 = 1;
        while idx <= (*cfg).searches_per_step[step as usize] {
            let mv: FULLPEL_MV = {
                let init = fullpel_mv {
                    row: ((*best_mv).row as i32 + (*site.offset(idx as isize)).mv.row as i32)
                        as i16,
                    col: ((*best_mv).col as i32 + (*site.offset(idx as isize)).mv.col as i32)
                        as i16,
                };
                init
            };
            if av1_is_fullmv_in_range(&(*ms_params).mv_limits, mv) != 0 {
                let mut sad: i32 = ((*fn_ptr).osdf).expect("non-null function pointer")(
                    best_address.offset((*site.offset(idx as isize)).offset as isize),
                    (*ref_buf).stride,
                    wsrc,
                    mask,
                ) as i32;
                if sad < best_sad {
                    sad += mvsad_err_cost_(&mv, mv_cost_params);
                    if sad < best_sad {
                        best_sad = sad;
                        best_site = idx;
                    }
                }
            }
            idx += 1;
        }
        if best_site != 0 {
            (*best_mv).row =
                ((*best_mv).row as i32 + (*site.offset(best_site as isize)).mv.row as i32) as i16;
            (*best_mv).col =
                ((*best_mv).col as i32 + (*site.offset(best_site as isize)).mv.col as i32) as i16;
            best_address = best_address.offset((*site.offset(best_site as isize)).offset as isize);
        } else if best_address == init_ref {
            *num00 += 1;
        }
        step -= 1;
    }
    return best_sad;
}
unsafe extern "C-unwind" fn obmc_full_pixel_diamond(
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    start_mv: FULLPEL_MV,
    step_param: i32,
    best_mv: *mut FULLPEL_MV,
) -> i32 {
    let cfg: *const search_site_config = (*ms_params).search_sites;
    let mut tmp_mv: FULLPEL_MV = fullpel_mv { row: 0, col: 0 };
    let mut thissme: i32 = 0;
    let mut n: i32 = 0;
    let mut num00: i32 = 0;
    let mut bestsme: i32 =
        obmc_diamond_search_sad(ms_params, start_mv, &raw mut tmp_mv, step_param, &raw mut n);
    if bestsme < i32::MAX {
        bestsme = get_obmc_mvpred_var(ms_params, &raw mut tmp_mv);
    }
    *best_mv = tmp_mv;
    let further_steps: i32 = (*cfg).num_search_steps - 1 - step_param;
    while n < further_steps {
        n += 1;
        if num00 != 0 {
            num00 -= 1;
        } else {
            thissme = obmc_diamond_search_sad(
                ms_params,
                start_mv,
                &raw mut tmp_mv,
                step_param + n,
                &raw mut num00,
            );
            if thissme < i32::MAX {
                thissme = get_obmc_mvpred_var(ms_params, &raw mut tmp_mv);
            }
            if thissme < bestsme {
                bestsme = thissme;
                *best_mv = tmp_mv;
            }
        }
    }
    return bestsme;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_obmc_full_pixel_search"
)]
pub unsafe extern "C-unwind" fn av1_obmc_full_pixel_search(
    start_mv: FULLPEL_MV,
    ms_params: *const FULLPEL_MOTION_SEARCH_PARAMS,
    step_param: i32,
    best_mv: *mut FULLPEL_MV,
) -> i32 {
    if (*ms_params).fast_obmc_search == 0 {
        let bestsme: i32 = obmc_full_pixel_diamond(ms_params, start_mv, step_param, best_mv) as i32;
        return bestsme;
    } else {
        *best_mv = start_mv;
        clamp_fullmv(best_mv, &(*ms_params).mv_limits);
        let mut thissme: i32 = obmc_refining_search_sad(ms_params, best_mv);
        if thissme < i32::MAX {
            thissme = get_obmc_mvpred_var(ms_params, best_mv);
        }
        return thissme;
    };
}
pub const INIT_SUBPEL_STEP_SIZE: i32 = 4;
#[inline]
extern "C-unwind" fn get_subpel_part(x: i32) -> i32 {
    return x & 7;
}
#[inline]
unsafe extern "C-unwind" fn get_buf_from_mv(buf: *const buf_2d, mv: MV) -> *const u8 {
    let offset: i32 = (mv.row as i32 >> 3) * (*buf).stride + (mv.col as i32 >> 3);
    return &raw mut *((*buf).buf).offset(offset as isize) as *mut u8;
}
#[inline]
unsafe extern "C-unwind" fn estimated_pref_error(
    this_mv: *const MV,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    sse: *mut u32,
) -> i32 {
    let vfp: *const aom_variance_fn_ptr_t = (*var_params).vfp;
    let ms_buffers: *const MSBuffers = &(*var_params).ms_buffers;
    let src: *const u8 = (*(*ms_buffers).src).buf;
    let ref_0: *const u8 = get_buf_from_mv((*ms_buffers).ref_0, *this_mv);
    let src_stride: i32 = (*(*ms_buffers).src).stride;
    let ref_stride: i32 = (*(*ms_buffers).ref_0).stride;
    let second_pred: *const u8 = (*ms_buffers).second_pred;
    let mask: *const u8 = (*ms_buffers).mask;
    let mask_stride: i32 = (*ms_buffers).mask_stride;
    let invert_mask: i32 = (*ms_buffers).inv_mask;
    let subpel_x_q3: i32 = get_subpel_part((*this_mv).col as i32) as i32;
    let subpel_y_q3: i32 = get_subpel_part((*this_mv).row as i32) as i32;
    if second_pred.is_null() {
        return ((*vfp).svf).expect("non-null function pointer")(
            ref_0,
            ref_stride,
            subpel_x_q3,
            subpel_y_q3,
            src,
            src_stride,
            sse,
        ) as i32;
    } else if !mask.is_null() {
        return ((*vfp).msvf).expect("non-null function pointer")(
            ref_0,
            ref_stride,
            subpel_x_q3,
            subpel_y_q3,
            src,
            src_stride,
            second_pred,
            mask,
            mask_stride,
            invert_mask,
            sse,
        ) as i32;
    } else {
        return ((*vfp).svaf).expect("non-null function pointer")(
            ref_0,
            ref_stride,
            subpel_x_q3,
            subpel_y_q3,
            src,
            src_stride,
            sse,
            second_pred,
        ) as i32;
    };
}
unsafe extern "C-unwind" fn upsampled_pref_error(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    this_mv: *const MV,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    sse: *mut u32,
) -> i32 {
    let vfp: *const aom_variance_fn_ptr_t = (*var_params).vfp;
    let subpel_search_type: SUBPEL_SEARCH_TYPE = (*var_params).subpel_search_type;
    let ms_buffers: *const MSBuffers = &(*var_params).ms_buffers;
    let src: *const u8 = (*(*ms_buffers).src).buf;
    let ref_0: *const u8 = get_buf_from_mv((*ms_buffers).ref_0, *this_mv);
    let src_stride: i32 = (*(*ms_buffers).src).stride;
    let ref_stride: i32 = (*(*ms_buffers).ref_0).stride;
    let second_pred: *const u8 = (*ms_buffers).second_pred;
    let mask: *const u8 = (*ms_buffers).mask;
    let mask_stride: i32 = (*ms_buffers).mask_stride;
    let invert_mask: i32 = (*ms_buffers).inv_mask;
    let w: i32 = (*var_params).w;
    let h: i32 = (*var_params).h;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let subpel_x_q3: i32 = get_subpel_part((*this_mv).col as i32) as i32;
    let subpel_y_q3: i32 = get_subpel_part((*this_mv).row as i32) as i32;
    let mut besterr: u32 = 0;
    if is_cur_buf_hbd(xd) != 0 {
        let pred16: *mut u16 = (*xd).tmp_upsample_pred as *mut u16;
        let pred8: *mut u8 = (pred16 as usize >> 1) as *mut u8;
        if !second_pred.is_null() {
            if !mask.is_null() {
                aom_highbd_comp_mask_upsampled_pred(
                    xd,
                    cm as *const AV1Common,
                    mi_row,
                    mi_col,
                    this_mv,
                    pred8,
                    second_pred,
                    w,
                    h,
                    subpel_x_q3,
                    subpel_y_q3,
                    ref_0,
                    ref_stride,
                    mask,
                    mask_stride,
                    invert_mask,
                    (*xd).bd,
                    subpel_search_type as i32,
                );
            } else {
                aom_highbd_comp_avg_upsampled_pred_c(
                    xd,
                    cm as *const AV1Common,
                    mi_row,
                    mi_col,
                    this_mv,
                    pred8,
                    second_pred,
                    w,
                    h,
                    subpel_x_q3,
                    subpel_y_q3,
                    ref_0,
                    ref_stride,
                    (*xd).bd,
                    subpel_search_type as i32,
                );
            }
        } else {
            aom_highbd_upsampled_pred_c(
                xd,
                cm as *const AV1Common,
                mi_row,
                mi_col,
                this_mv,
                pred8,
                w,
                h,
                subpel_x_q3,
                subpel_y_q3,
                ref_0,
                ref_stride,
                (*xd).bd,
                subpel_search_type as i32,
            );
        }
        besterr = ((*vfp).vf).expect("non-null function pointer")(pred8, w, src, src_stride, sse);
    } else {
        let pred: *mut u8 = (*xd).tmp_upsample_pred;
        if !second_pred.is_null() {
            if !mask.is_null() {
                aom_comp_mask_upsampled_pred(
                    xd,
                    cm,
                    mi_row,
                    mi_col,
                    this_mv,
                    pred,
                    second_pred,
                    w,
                    h,
                    subpel_x_q3,
                    subpel_y_q3,
                    ref_0,
                    ref_stride,
                    mask,
                    mask_stride,
                    invert_mask,
                    subpel_search_type as i32,
                );
            } else {
                aom_comp_avg_upsampled_pred_c(
                    xd,
                    cm as *const AV1Common,
                    mi_row,
                    mi_col,
                    this_mv,
                    pred,
                    second_pred,
                    w,
                    h,
                    subpel_x_q3,
                    subpel_y_q3,
                    ref_0,
                    ref_stride,
                    subpel_search_type as i32,
                );
            }
        } else {
            aom_upsampled_pred_c(
                xd,
                cm as *const AV1Common,
                mi_row,
                mi_col,
                this_mv,
                pred,
                w,
                h,
                subpel_x_q3,
                subpel_y_q3,
                ref_0,
                ref_stride,
                subpel_search_type as i32,
            );
        }
        besterr = ((*vfp).vf).expect("non-null function pointer")(pred, w, src, src_stride, sse);
    }
    return besterr as i32;
}
#[inline]
unsafe extern "C-unwind" fn check_better_fast(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    this_mv: *const MV,
    best_mv: *mut MV,
    mv_limits: *const SubpelMvLimits,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    besterr: *mut u32,
    sse1: *mut u32,
    distortion: *mut i32,
    has_better_mv: *mut i32,
    is_scaled: i32,
) -> u32 {
    let mut cost: u32 = 0;
    if av1_is_subpelmv_in_range(mv_limits, *this_mv) != 0 {
        let mut sse: u32 = 0;
        let mut thismse: i32 = 0;
        if is_scaled != 0 {
            thismse = upsampled_pref_error(xd, cm, this_mv, var_params, &raw mut sse);
        } else {
            thismse = estimated_pref_error(this_mv, var_params, &raw mut sse);
        }
        cost = mv_err_cost_(this_mv, mv_cost_params) as u32;
        cost = cost.wrapping_add(thismse as u32);
        if cost < *besterr {
            *besterr = cost;
            *best_mv = *this_mv;
            *distortion = thismse;
            *sse1 = sse;
            *has_better_mv |= 1;
        }
    } else {
        cost = i32::MAX as u32;
    }
    return cost;
}
#[inline(always)]
unsafe extern "C-unwind" fn check_better(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    this_mv: *const MV,
    best_mv: *mut MV,
    mv_limits: *const SubpelMvLimits,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    besterr: *mut u32,
    sse1: *mut u32,
    distortion: *mut i32,
    is_better: *mut i32,
) -> u32 {
    let mut cost: u32 = 0;
    if av1_is_subpelmv_in_range(mv_limits, *this_mv) != 0 {
        let mut sse: u32 = 0;
        let mut thismse: i32 = 0;
        thismse = upsampled_pref_error(xd, cm, this_mv, var_params, &raw mut sse);
        cost = mv_err_cost_(this_mv, mv_cost_params) as u32;
        cost = cost.wrapping_add(thismse as u32);
        if cost < *besterr {
            *besterr = cost;
            *best_mv = *this_mv;
            *distortion = thismse;
            *sse1 = sse;
            *is_better |= 1;
        }
    } else {
        cost = i32::MAX as u32;
    }
    return cost;
}
#[inline]
extern "C-unwind" fn get_best_diag_step(
    step_size: i32,
    left_cost: u32,
    right_cost: u32,
    up_cost: u32,
    down_cost: u32,
) -> MV {
    let diag_step: MV = {
        let init = mv {
            row: (if up_cost <= down_cost {
                -step_size
            } else {
                step_size
            }) as i16,
            col: (if left_cost <= right_cost {
                -step_size
            } else {
                step_size
            }) as i16,
        };
        init
    };
    return diag_step;
}
#[inline(always)]
unsafe extern "C-unwind" fn first_level_check_fast(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    this_mv: MV,
    best_mv: *mut MV,
    hstep: i32,
    mv_limits: *const SubpelMvLimits,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    besterr: *mut u32,
    sse1: *mut u32,
    distortion: *mut i32,
    is_scaled: i32,
) -> MV {
    let left_mv: MV = {
        let init = mv {
            row: this_mv.row,
            col: (this_mv.col as i32 - hstep) as i16,
        };
        init
    };
    let mut dummy: i32 = 0;
    let left: u32 = check_better_fast(
        xd,
        cm,
        &left_mv,
        best_mv,
        mv_limits,
        var_params,
        mv_cost_params,
        besterr,
        sse1,
        distortion,
        &raw mut dummy,
        is_scaled,
    ) as u32;
    let right_mv: MV = {
        let init = mv {
            row: this_mv.row,
            col: (this_mv.col as i32 + hstep) as i16,
        };
        init
    };
    let right: u32 = check_better_fast(
        xd,
        cm,
        &right_mv,
        best_mv,
        mv_limits,
        var_params,
        mv_cost_params,
        besterr,
        sse1,
        distortion,
        &raw mut dummy,
        is_scaled,
    ) as u32;
    let top_mv: MV = {
        let init = mv {
            row: (this_mv.row as i32 - hstep) as i16,
            col: this_mv.col,
        };
        init
    };
    let up: u32 = check_better_fast(
        xd,
        cm,
        &top_mv,
        best_mv,
        mv_limits,
        var_params,
        mv_cost_params,
        besterr,
        sse1,
        distortion,
        &raw mut dummy,
        is_scaled,
    ) as u32;
    let bottom_mv: MV = {
        let init = mv {
            row: (this_mv.row as i32 + hstep) as i16,
            col: this_mv.col,
        };
        init
    };
    let down: u32 = check_better_fast(
        xd,
        cm,
        &bottom_mv,
        best_mv,
        mv_limits,
        var_params,
        mv_cost_params,
        besterr,
        sse1,
        distortion,
        &raw mut dummy,
        is_scaled,
    ) as u32;
    let diag_step: MV = get_best_diag_step(hstep, left, right, up, down) as MV;
    let diag_mv: MV = {
        let init = mv {
            row: (this_mv.row as i32 + diag_step.row as i32) as i16,
            col: (this_mv.col as i32 + diag_step.col as i32) as i16,
        };
        init
    };
    check_better_fast(
        xd,
        cm,
        &diag_mv,
        best_mv,
        mv_limits,
        var_params,
        mv_cost_params,
        besterr,
        sse1,
        distortion,
        &raw mut dummy,
        is_scaled,
    );
    return diag_step;
}
#[inline(always)]
unsafe extern "C-unwind" fn second_level_check_fast(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    this_mv: MV,
    diag_step: MV,
    best_mv: *mut MV,
    hstep: i32,
    mv_limits: *const SubpelMvLimits,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    besterr: *mut u32,
    sse1: *mut u32,
    distortion: *mut i32,
    is_scaled: i32,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !(diag_step.row as i32 == hstep || diag_step.row as i32 == -hstep)
    {
        crate::platform::ferrisma_assert_fail(
            b"diag_step.row == hstep || diag_step.row == -hstep\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
            2733 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"second_level_check_fast\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(diag_step.col as i32 == hstep || diag_step.col as i32 == -hstep)
    {
        crate::platform::ferrisma_assert_fail(
            b"diag_step.col == hstep || diag_step.col == -hstep\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
            2734 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"second_level_check_fast\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let tr: i32 = this_mv.row as i32;
    let tc: i32 = this_mv.col as i32;
    let br: i32 = (*best_mv).row as i32;
    let bc: i32 = (*best_mv).col as i32;
    let mut dummy: i32 = 0;
    if tr != br && tc != bc {
        if cfg!(debug_assertions) as i32 != 0 && !(diag_step.col as i32 == bc - tc) {
            crate::platform::ferrisma_assert_fail(
                b"diag_step.col == bc - tc\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
                2741 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"second_level_check_fast\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0 && !(diag_step.row as i32 == br - tr) {
            crate::platform::ferrisma_assert_fail(
                b"diag_step.row == br - tr\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
                2742 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"second_level_check_fast\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let chess_mv_1: MV = {
            let init = mv {
                row: br as i16,
                col: (bc + diag_step.col as i32) as i16,
            };
            init
        };
        let chess_mv_2: MV = {
            let init = mv {
                row: (br + diag_step.row as i32) as i16,
                col: bc as i16,
            };
            init
        };
        check_better_fast(
            xd,
            cm,
            &chess_mv_1,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut dummy,
            is_scaled,
        );
        check_better_fast(
            xd,
            cm,
            &chess_mv_2,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut dummy,
            is_scaled,
        );
    } else if tr == br && tc != bc {
        if cfg!(debug_assertions) as i32 != 0 && !(diag_step.col as i32 == bc - tc) {
            crate::platform::ferrisma_assert_fail(
                b"diag_step.col == bc - tc\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
                2753 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"second_level_check_fast\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let bottom_long_mv: MV = {
            let init = mv {
                row: (br + hstep) as i16,
                col: (bc + diag_step.col as i32) as i16,
            };
            init
        };
        let top_long_mv: MV = {
            let init = mv {
                row: (br - hstep) as i16,
                col: (bc + diag_step.col as i32) as i16,
            };
            init
        };
        check_better_fast(
            xd,
            cm,
            &bottom_long_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut dummy,
            is_scaled,
        );
        check_better_fast(
            xd,
            cm,
            &top_long_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut dummy,
            is_scaled,
        );
        let rev_mv: MV = {
            let init = mv {
                row: (br - diag_step.row as i32) as i16,
                col: bc as i16,
            };
            init
        };
        check_better_fast(
            xd,
            cm,
            &rev_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut dummy,
            is_scaled,
        );
    } else if tr != br && tc == bc {
        if cfg!(debug_assertions) as i32 != 0 && !(diag_step.row as i32 == br - tr) {
            crate::platform::ferrisma_assert_fail(
                b"diag_step.row == br - tr\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
                2770 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"second_level_check_fast\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let right_long_mv: MV = {
            let init = mv {
                row: (br + diag_step.row as i32) as i16,
                col: (bc + hstep) as i16,
            };
            init
        };
        let left_long_mv: MV = {
            let init = mv {
                row: (br + diag_step.row as i32) as i16,
                col: (bc - hstep) as i16,
            };
            init
        };
        check_better_fast(
            xd,
            cm,
            &right_long_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut dummy,
            is_scaled,
        );
        check_better_fast(
            xd,
            cm,
            &left_long_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut dummy,
            is_scaled,
        );
        let rev_mv_0: MV = {
            let init = mv {
                row: br as i16,
                col: (bc - diag_step.col as i32) as i16,
            };
            init
        };
        check_better_fast(
            xd,
            cm,
            &rev_mv_0,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut dummy,
            is_scaled,
        );
    }
}
#[inline(always)]
unsafe extern "C-unwind" fn two_level_checks_fast(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    this_mv: MV,
    best_mv: *mut MV,
    hstep: i32,
    mv_limits: *const SubpelMvLimits,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    besterr: *mut u32,
    sse1: *mut u32,
    distortion: *mut i32,
    iters: i32,
    is_scaled: i32,
) {
    let diag_step: MV = first_level_check_fast(
        xd,
        cm,
        this_mv,
        best_mv,
        hstep,
        mv_limits,
        var_params,
        mv_cost_params,
        besterr,
        sse1,
        distortion,
        is_scaled,
    ) as MV;
    if iters > 1 {
        second_level_check_fast(
            xd,
            cm,
            this_mv,
            diag_step,
            best_mv,
            hstep,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            is_scaled,
        );
    }
}
#[inline(always)]
unsafe extern "C-unwind" fn first_level_check(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    this_mv: MV,
    best_mv: *mut MV,
    hstep: i32,
    mv_limits: *const SubpelMvLimits,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    besterr: *mut u32,
    sse1: *mut u32,
    distortion: *mut i32,
) -> MV {
    let mut dummy: i32 = 0;
    let left_mv: MV = {
        let init = mv {
            row: this_mv.row,
            col: (this_mv.col as i32 - hstep) as i16,
        };
        init
    };
    let right_mv: MV = {
        let init = mv {
            row: this_mv.row,
            col: (this_mv.col as i32 + hstep) as i16,
        };
        init
    };
    let top_mv: MV = {
        let init = mv {
            row: (this_mv.row as i32 - hstep) as i16,
            col: this_mv.col,
        };
        init
    };
    let bottom_mv: MV = {
        let init = mv {
            row: (this_mv.row as i32 + hstep) as i16,
            col: this_mv.col,
        };
        init
    };
    let left: u32 = check_better(
        xd,
        cm,
        &left_mv,
        best_mv,
        mv_limits,
        var_params,
        mv_cost_params,
        besterr,
        sse1,
        distortion,
        &raw mut dummy,
    ) as u32;
    let right: u32 = check_better(
        xd,
        cm,
        &right_mv,
        best_mv,
        mv_limits,
        var_params,
        mv_cost_params,
        besterr,
        sse1,
        distortion,
        &raw mut dummy,
    ) as u32;
    let up: u32 = check_better(
        xd,
        cm,
        &top_mv,
        best_mv,
        mv_limits,
        var_params,
        mv_cost_params,
        besterr,
        sse1,
        distortion,
        &raw mut dummy,
    ) as u32;
    let down: u32 = check_better(
        xd,
        cm,
        &bottom_mv,
        best_mv,
        mv_limits,
        var_params,
        mv_cost_params,
        besterr,
        sse1,
        distortion,
        &raw mut dummy,
    ) as u32;
    let diag_step: MV = get_best_diag_step(hstep, left, right, up, down) as MV;
    let diag_mv: MV = {
        let init = mv {
            row: (this_mv.row as i32 + diag_step.row as i32) as i16,
            col: (this_mv.col as i32 + diag_step.col as i32) as i16,
        };
        init
    };
    check_better(
        xd,
        cm,
        &diag_mv,
        best_mv,
        mv_limits,
        var_params,
        mv_cost_params,
        besterr,
        sse1,
        distortion,
        &raw mut dummy,
    );
    return diag_step;
}
#[inline(always)]
unsafe extern "C-unwind" fn second_level_check_v2(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    this_mv: MV,
    mut diag_step: MV,
    best_mv: *mut MV,
    mv_limits: *const SubpelMvLimits,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    besterr: *mut u32,
    sse1: *mut u32,
    distortion: *mut i32,
    is_scaled: i32,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !((*best_mv).row as i32 == this_mv.row as i32 + diag_step.row as i32
            || (*best_mv).col as i32 == this_mv.col as i32 + diag_step.col as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"best_mv->row == this_mv.row + diag_step.row || best_mv->col == this_mv.col + diag_step.col\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8
                as *const core::ffi::c_char,
            2854 as u32,
            (::core::mem::transmute::<
                [u8; 22],
                [core::ffi::c_char; 22],
            >(*b"second_level_check_v2\0"))
                .as_ptr(),
        );
    } else {
    };
    if this_mv.row as i32 == (*best_mv).row as i32 && this_mv.col as i32 == (*best_mv).col as i32 {
        return;
    } else if this_mv.row as i32 == (*best_mv).row as i32 {
        diag_step.row = (diag_step.row as i32 * -1) as i16;
    } else if this_mv.col as i32 == (*best_mv).col as i32 {
        diag_step.col = (diag_step.col as i32 * -1) as i16;
    }
    let row_bias_mv: MV = {
        let init = mv {
            row: ((*best_mv).row as i32 + diag_step.row as i32) as i16,
            col: (*best_mv).col,
        };
        init
    };
    let col_bias_mv: MV = {
        let init = mv {
            row: (*best_mv).row,
            col: ((*best_mv).col as i32 + diag_step.col as i32) as i16,
        };
        init
    };
    let diag_bias_mv: MV = {
        let init = mv {
            row: ((*best_mv).row as i32 + diag_step.row as i32) as i16,
            col: ((*best_mv).col as i32 + diag_step.col as i32) as i16,
        };
        init
    };
    let mut has_better_mv: i32 = 0;
    if (*var_params).subpel_search_type as i32 > USE_2_TAPS as i32 {
        check_better(
            xd,
            cm,
            &row_bias_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut has_better_mv,
        );
        check_better(
            xd,
            cm,
            &col_bias_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut has_better_mv,
        );
        if has_better_mv != 0 {
            check_better(
                xd,
                cm,
                &diag_bias_mv,
                best_mv,
                mv_limits,
                var_params,
                mv_cost_params,
                besterr,
                sse1,
                distortion,
                &raw mut has_better_mv,
            );
        }
    } else {
        check_better_fast(
            xd,
            cm,
            &row_bias_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut has_better_mv,
            is_scaled,
        );
        check_better_fast(
            xd,
            cm,
            &col_bias_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut has_better_mv,
            is_scaled,
        );
        if has_better_mv != 0 {
            check_better_fast(
                xd,
                cm,
                &diag_bias_mv,
                best_mv,
                mv_limits,
                var_params,
                mv_cost_params,
                besterr,
                sse1,
                distortion,
                &raw mut has_better_mv,
                is_scaled,
            );
        }
    };
}
unsafe extern "C-unwind" fn setup_center_error(
    xd: *const MACROBLOCKD,
    bestmv: *const MV,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    sse1: *mut u32,
    distortion: *mut i32,
) -> u32 {
    let vfp: *const aom_variance_fn_ptr_t = (*var_params).vfp;
    let w: i32 = (*var_params).w;
    let h: i32 = (*var_params).h;
    let ms_buffers: *const MSBuffers = &(*var_params).ms_buffers;
    let src: *const u8 = (*(*ms_buffers).src).buf;
    let y: *const u8 = get_buf_from_mv((*ms_buffers).ref_0, *bestmv);
    let src_stride: i32 = (*(*ms_buffers).src).stride;
    let y_stride: i32 = (*(*ms_buffers).ref_0).stride;
    let second_pred: *const u8 = (*ms_buffers).second_pred;
    let mask: *const u8 = (*ms_buffers).mask;
    let mask_stride: i32 = (*ms_buffers).mask_stride;
    let invert_mask: i32 = (*ms_buffers).inv_mask;
    let mut besterr: u32 = 0;
    if !second_pred.is_null() {
        if is_cur_buf_hbd(xd) != 0 {
            let mut comp_pred16: crate::platform::Aligned16<[u16; 16384]> =
                crate::platform::Aligned16([0; 16384]);
            let comp_pred: *mut u8 = (comp_pred16.0.as_mut_ptr() as usize >> 1) as *mut u8;
            if !mask.is_null() {
                aom_highbd_comp_mask_pred_c(
                    comp_pred,
                    second_pred,
                    w,
                    h,
                    y,
                    y_stride,
                    mask,
                    mask_stride,
                    invert_mask,
                );
            } else {
                aom_highbd_comp_avg_pred_c(comp_pred, second_pred, w, h, y, y_stride);
            }
            besterr = ((*vfp).vf).expect("non-null function pointer")(
                comp_pred, w, src, src_stride, sse1,
            );
        } else {
            let mut comp_pred_0: crate::platform::Aligned16<[u8; 16384]> =
                crate::platform::Aligned16([0; 16384]);
            if !mask.is_null() {
                aom_comp_mask_pred_c(
                    comp_pred_0.0.as_mut_ptr(),
                    second_pred,
                    w,
                    h,
                    y,
                    y_stride,
                    mask,
                    mask_stride,
                    invert_mask,
                );
            } else {
                aom_comp_avg_pred_c(comp_pred_0.0.as_mut_ptr(), second_pred, w, h, y, y_stride);
            }
            besterr = ((*vfp).vf).expect("non-null function pointer")(
                comp_pred_0.0.as_mut_ptr(),
                w,
                src,
                src_stride,
                sse1,
            );
        }
    } else {
        besterr =
            ((*vfp).vf).expect("non-null function pointer")(y, y_stride, src, src_stride, sse1);
    }
    *distortion = besterr as i32;
    besterr = besterr.wrapping_add(mv_err_cost_(bestmv, mv_cost_params) as u32);
    return besterr;
}
unsafe extern "C-unwind" fn upsampled_setup_center_error(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    bestmv: *const MV,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    sse1: *mut u32,
    distortion: *mut i32,
) -> u32 {
    let mut besterr: u32 = upsampled_pref_error(xd, cm, bestmv, var_params, sse1) as u32;
    *distortion = besterr as i32;
    besterr = besterr.wrapping_add(mv_err_cost_(bestmv, mv_cost_params) as u32);
    return besterr;
}
#[inline]
extern "C-unwind" fn divide_and_round(n: i32, d: i32) -> i32 {
    return if (n < 0) as i32 ^ (d < 0) as i32 != 0 {
        (n - d / 2) / d
    } else {
        (n + d / 2) / d
    };
}
#[inline]
unsafe extern "C-unwind" fn is_cost_list_wellbehaved(cost_list: *const i32) -> i32 {
    return (*cost_list.offset(0) < *cost_list.offset(1)
        && *cost_list.offset(0) < *cost_list.offset(2)
        && *cost_list.offset(0) < *cost_list.offset(3)
        && *cost_list.offset(0) < *cost_list.offset(4)) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_cost_surf_min(
    cost_list: *const i32,
    ir: *mut i32,
    ic: *mut i32,
    bits: i32,
) {
    *ic = divide_and_round(
        (*cost_list.offset(1) - *cost_list.offset(3)) * (1 << bits - 1),
        *cost_list.offset(1) - 2 * *cost_list.offset(0) + *cost_list.offset(3),
    );
    *ir = divide_and_round(
        (*cost_list.offset(4) - *cost_list.offset(2)) * (1 << bits - 1),
        *cost_list.offset(4) - 2 * *cost_list.offset(0) + *cost_list.offset(2),
    );
}
#[inline]
unsafe extern "C-unwind" fn check_repeated_mv_and_update(
    last_mv_search_list: *mut int_mv,
    current_mv: MV,
    iter: i32,
) -> i32 {
    if !last_mv_search_list.is_null() {
        if (*last_mv_search_list.offset(iter as isize)).as_mv.row as i32 == current_mv.row as i32
            && (*last_mv_search_list.offset(iter as isize)).as_mv.col as i32
                == current_mv.col as i32
        {
            return 1;
        }
        (*last_mv_search_list.offset(iter as isize)).as_mv = current_mv;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn setup_center_error_facade(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    bestmv: *const MV,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    sse1: *mut u32,
    distortion: *mut i32,
    is_scaled: i32,
) -> i32 {
    if is_scaled != 0 {
        return upsampled_setup_center_error(
            xd,
            cm,
            bestmv,
            var_params,
            mv_cost_params,
            sse1,
            distortion,
        ) as i32;
    } else {
        return setup_center_error(xd, bestmv, var_params, mv_cost_params, sse1, distortion) as i32;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_find_best_sub_pixel_tree_pruned_more"
)]
pub unsafe extern "C-unwind" fn av1_find_best_sub_pixel_tree_pruned_more(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    ms_params: *const SUBPEL_MOTION_SEARCH_PARAMS,
    mut start_mv: MV,
    start_mv_stats: *const FULLPEL_MV_STATS,
    bestmv: *mut MV,
    distortion: *mut i32,
    sse1: *mut u32,
    last_mv_search_list: *mut int_mv,
) -> i32 {
    let allow_hp: i32 = (*ms_params).allow_hp;
    let forced_stop: i32 = (*ms_params).forced_stop as i32;
    let iters_per_step: i32 = (*ms_params).iters_per_step;
    let cost_list: *const i32 = (*ms_params).cost_list;
    let mv_limits: *const SubpelMvLimits = &(*ms_params).mv_limits;
    let mv_cost_params: *const MV_COST_PARAMS = &(*ms_params).mv_cost_params;
    let var_params: *const SUBPEL_SEARCH_VAR_PARAMS = &(*ms_params).var_params;
    let mut iter: i32 = 0;
    let mut hstep: i32 = INIT_SUBPEL_STEP_SIZE;
    let mut besterr: u32 = i32::MAX as u32;
    *bestmv = start_mv;
    let sf: *const scale_factors = if is_intrabc_block(*((*xd).mi).offset(0)) != 0 {
        &(*cm).sf_identity
    } else {
        (*xd).block_ref_scale_factors[0]
    };
    let is_scaled: i32 = av1_is_scaled(sf) as i32;
    if !start_mv_stats.is_null() && is_scaled == 0 {
        besterr = ((*start_mv_stats).distortion).wrapping_add((*start_mv_stats).err_cost as u32);
        *distortion = (*start_mv_stats).distortion as i32;
        *sse1 = (*start_mv_stats).sse;
    } else {
        besterr = setup_center_error_facade(
            xd,
            cm,
            bestmv,
            var_params,
            mv_cost_params,
            sse1,
            distortion,
            is_scaled,
        ) as u32;
    }
    if forced_stop == FULL_PEL as i32 {
        return besterr as i32;
    }
    if check_repeated_mv_and_update(last_mv_search_list, *bestmv, iter) != 0 {
        return i32::MAX;
    }
    iter += 1;
    if !cost_list.is_null()
        && *cost_list.offset(0) != i32::MAX
        && *cost_list.offset(1) != i32::MAX
        && *cost_list.offset(2) != i32::MAX
        && *cost_list.offset(3) != i32::MAX
        && *cost_list.offset(4) != i32::MAX
        && is_cost_list_wellbehaved(cost_list) != 0
    {
        let mut ir: i32 = 0;
        let mut ic: i32 = 0;
        get_cost_surf_min(cost_list, &raw mut ir, &raw mut ic, 1);
        if ir != 0 || ic != 0 {
            let this_mv: MV = {
                let init = mv {
                    row: (start_mv.row as i32 + ir * hstep) as i16,
                    col: (start_mv.col as i32 + ic * hstep) as i16,
                };
                init
            };
            let mut dummy: i32 = 0;
            check_better_fast(
                xd,
                cm,
                &this_mv,
                bestmv,
                mv_limits,
                var_params,
                mv_cost_params,
                &raw mut besterr,
                sse1,
                distortion,
                &raw mut dummy,
                is_scaled,
            );
        }
    } else {
        two_level_checks_fast(
            xd,
            cm,
            start_mv,
            bestmv,
            hstep,
            mv_limits,
            var_params,
            mv_cost_params,
            &raw mut besterr,
            sse1,
            distortion,
            iters_per_step,
            is_scaled,
        );
    }
    if forced_stop < HALF_PEL as i32 {
        if check_repeated_mv_and_update(last_mv_search_list, *bestmv, iter) != 0 {
            return i32::MAX;
        }
        iter += 1;
        hstep >>= 1;
        start_mv = *bestmv;
        two_level_checks_fast(
            xd,
            cm,
            start_mv,
            bestmv,
            hstep,
            mv_limits,
            var_params,
            mv_cost_params,
            &raw mut besterr,
            sse1,
            distortion,
            iters_per_step,
            is_scaled,
        );
    }
    if allow_hp != 0 && forced_stop == EIGHTH_PEL as i32 {
        if check_repeated_mv_and_update(last_mv_search_list, *bestmv, iter) != 0 {
            return i32::MAX;
        }
        iter += 1;
        hstep >>= 1;
        start_mv = *bestmv;
        two_level_checks_fast(
            xd,
            cm,
            start_mv,
            bestmv,
            hstep,
            mv_limits,
            var_params,
            mv_cost_params,
            &raw mut besterr,
            sse1,
            distortion,
            iters_per_step,
            is_scaled,
        );
    }
    return besterr as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_find_best_sub_pixel_tree_pruned"
)]
pub unsafe extern "C-unwind" fn av1_find_best_sub_pixel_tree_pruned(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    ms_params: *const SUBPEL_MOTION_SEARCH_PARAMS,
    mut start_mv: MV,
    start_mv_stats: *const FULLPEL_MV_STATS,
    bestmv: *mut MV,
    distortion: *mut i32,
    sse1: *mut u32,
    last_mv_search_list: *mut int_mv,
) -> i32 {
    let allow_hp: i32 = (*ms_params).allow_hp;
    let forced_stop: i32 = (*ms_params).forced_stop as i32;
    let iters_per_step: i32 = (*ms_params).iters_per_step;
    let cost_list: *const i32 = (*ms_params).cost_list;
    let mv_limits: *const SubpelMvLimits = &(*ms_params).mv_limits;
    let mv_cost_params: *const MV_COST_PARAMS = &(*ms_params).mv_cost_params;
    let var_params: *const SUBPEL_SEARCH_VAR_PARAMS = &(*ms_params).var_params;
    let mut iter: i32 = 0;
    let mut hstep: i32 = INIT_SUBPEL_STEP_SIZE;
    let mut besterr: u32 = i32::MAX as u32;
    *bestmv = start_mv;
    let sf: *const scale_factors = if is_intrabc_block(*((*xd).mi).offset(0)) != 0 {
        &(*cm).sf_identity
    } else {
        (*xd).block_ref_scale_factors[0]
    };
    let is_scaled: i32 = av1_is_scaled(sf) as i32;
    if !start_mv_stats.is_null() && is_scaled == 0 {
        besterr = ((*start_mv_stats).distortion).wrapping_add((*start_mv_stats).err_cost as u32);
        *distortion = (*start_mv_stats).distortion as i32;
        *sse1 = (*start_mv_stats).sse;
    } else {
        besterr = setup_center_error_facade(
            xd,
            cm,
            bestmv,
            var_params,
            mv_cost_params,
            sse1,
            distortion,
            is_scaled,
        ) as u32;
    }
    if forced_stop == FULL_PEL as i32 {
        return besterr as i32;
    }
    if check_repeated_mv_and_update(last_mv_search_list, *bestmv, iter) != 0 {
        return i32::MAX;
    }
    iter += 1;
    if !cost_list.is_null()
        && *cost_list.offset(0) != i32::MAX
        && *cost_list.offset(1) != i32::MAX
        && *cost_list.offset(2) != i32::MAX
        && *cost_list.offset(3) != i32::MAX
        && *cost_list.offset(4) != i32::MAX
    {
        let whichdir: u32 = ((if *cost_list.offset(1) < *cost_list.offset(3) {
            0
        } else {
            1
        }) + (if *cost_list.offset(2) < *cost_list.offset(4) {
            0
        } else {
            2
        })) as u32;
        let left_mv: MV = {
            let init = mv {
                row: start_mv.row,
                col: (start_mv.col as i32 - hstep) as i16,
            };
            init
        };
        let right_mv: MV = {
            let init = mv {
                row: start_mv.row,
                col: (start_mv.col as i32 + hstep) as i16,
            };
            init
        };
        let bottom_mv: MV = {
            let init = mv {
                row: (start_mv.row as i32 + hstep) as i16,
                col: start_mv.col,
            };
            init
        };
        let top_mv: MV = {
            let init = mv {
                row: (start_mv.row as i32 - hstep) as i16,
                col: start_mv.col,
            };
            init
        };
        let bottom_left_mv: MV = {
            let init = mv {
                row: (start_mv.row as i32 + hstep) as i16,
                col: (start_mv.col as i32 - hstep) as i16,
            };
            init
        };
        let bottom_right_mv: MV = {
            let init = mv {
                row: (start_mv.row as i32 + hstep) as i16,
                col: (start_mv.col as i32 + hstep) as i16,
            };
            init
        };
        let top_left_mv: MV = {
            let init = mv {
                row: (start_mv.row as i32 - hstep) as i16,
                col: (start_mv.col as i32 - hstep) as i16,
            };
            init
        };
        let top_right_mv: MV = {
            let init = mv {
                row: (start_mv.row as i32 - hstep) as i16,
                col: (start_mv.col as i32 + hstep) as i16,
            };
            init
        };
        let mut dummy: i32 = 0;
        match whichdir {
            0 => {
                check_better_fast(
                    xd,
                    cm,
                    &left_mv,
                    bestmv,
                    mv_limits,
                    var_params,
                    mv_cost_params,
                    &raw mut besterr,
                    sse1,
                    distortion,
                    &raw mut dummy,
                    is_scaled,
                );
                check_better_fast(
                    xd,
                    cm,
                    &bottom_mv,
                    bestmv,
                    mv_limits,
                    var_params,
                    mv_cost_params,
                    &raw mut besterr,
                    sse1,
                    distortion,
                    &raw mut dummy,
                    is_scaled,
                );
                check_better_fast(
                    xd,
                    cm,
                    &bottom_left_mv,
                    bestmv,
                    mv_limits,
                    var_params,
                    mv_cost_params,
                    &raw mut besterr,
                    sse1,
                    distortion,
                    &raw mut dummy,
                    is_scaled,
                );
            }
            1 => {
                check_better_fast(
                    xd,
                    cm,
                    &right_mv,
                    bestmv,
                    mv_limits,
                    var_params,
                    mv_cost_params,
                    &raw mut besterr,
                    sse1,
                    distortion,
                    &raw mut dummy,
                    is_scaled,
                );
                check_better_fast(
                    xd,
                    cm,
                    &bottom_mv,
                    bestmv,
                    mv_limits,
                    var_params,
                    mv_cost_params,
                    &raw mut besterr,
                    sse1,
                    distortion,
                    &raw mut dummy,
                    is_scaled,
                );
                check_better_fast(
                    xd,
                    cm,
                    &bottom_right_mv,
                    bestmv,
                    mv_limits,
                    var_params,
                    mv_cost_params,
                    &raw mut besterr,
                    sse1,
                    distortion,
                    &raw mut dummy,
                    is_scaled,
                );
            }
            2 => {
                check_better_fast(
                    xd,
                    cm,
                    &left_mv,
                    bestmv,
                    mv_limits,
                    var_params,
                    mv_cost_params,
                    &raw mut besterr,
                    sse1,
                    distortion,
                    &raw mut dummy,
                    is_scaled,
                );
                check_better_fast(
                    xd,
                    cm,
                    &top_mv,
                    bestmv,
                    mv_limits,
                    var_params,
                    mv_cost_params,
                    &raw mut besterr,
                    sse1,
                    distortion,
                    &raw mut dummy,
                    is_scaled,
                );
                check_better_fast(
                    xd,
                    cm,
                    &top_left_mv,
                    bestmv,
                    mv_limits,
                    var_params,
                    mv_cost_params,
                    &raw mut besterr,
                    sse1,
                    distortion,
                    &raw mut dummy,
                    is_scaled,
                );
            }
            3 => {
                check_better_fast(
                    xd,
                    cm,
                    &right_mv,
                    bestmv,
                    mv_limits,
                    var_params,
                    mv_cost_params,
                    &raw mut besterr,
                    sse1,
                    distortion,
                    &raw mut dummy,
                    is_scaled,
                );
                check_better_fast(
                    xd,
                    cm,
                    &top_mv,
                    bestmv,
                    mv_limits,
                    var_params,
                    mv_cost_params,
                    &raw mut besterr,
                    sse1,
                    distortion,
                    &raw mut dummy,
                    is_scaled,
                );
                check_better_fast(
                    xd,
                    cm,
                    &top_right_mv,
                    bestmv,
                    mv_limits,
                    var_params,
                    mv_cost_params,
                    &raw mut besterr,
                    sse1,
                    distortion,
                    &raw mut dummy,
                    is_scaled,
                );
            }
            _ => {}
        }
    } else {
        two_level_checks_fast(
            xd,
            cm,
            start_mv,
            bestmv,
            hstep,
            mv_limits,
            var_params,
            mv_cost_params,
            &raw mut besterr,
            sse1,
            distortion,
            iters_per_step,
            is_scaled,
        );
    }
    if forced_stop < HALF_PEL as i32 {
        if check_repeated_mv_and_update(last_mv_search_list, *bestmv, iter) != 0 {
            return i32::MAX;
        }
        iter += 1;
        hstep >>= 1;
        start_mv = *bestmv;
        two_level_checks_fast(
            xd,
            cm,
            start_mv,
            bestmv,
            hstep,
            mv_limits,
            var_params,
            mv_cost_params,
            &raw mut besterr,
            sse1,
            distortion,
            iters_per_step,
            is_scaled,
        );
    }
    if allow_hp != 0 && forced_stop == EIGHTH_PEL as i32 {
        if check_repeated_mv_and_update(last_mv_search_list, *bestmv, iter) != 0 {
            return i32::MAX;
        }
        iter += 1;
        hstep >>= 1;
        start_mv = *bestmv;
        two_level_checks_fast(
            xd,
            cm,
            start_mv,
            bestmv,
            hstep,
            mv_limits,
            var_params,
            mv_cost_params,
            &raw mut besterr,
            sse1,
            distortion,
            iters_per_step,
            is_scaled,
        );
    }
    return besterr as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_find_best_sub_pixel_tree"
)]
pub unsafe extern "C-unwind" fn av1_find_best_sub_pixel_tree(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    ms_params: *const SUBPEL_MOTION_SEARCH_PARAMS,
    start_mv: MV,
    start_mv_stats: *const FULLPEL_MV_STATS,
    bestmv: *mut MV,
    distortion: *mut i32,
    sse1: *mut u32,
    last_mv_search_list: *mut int_mv,
) -> i32 {
    let allow_hp: i32 = (*ms_params).allow_hp;
    let forced_stop: i32 = (*ms_params).forced_stop as i32;
    let iters_per_step: i32 = (*ms_params).iters_per_step;
    let mv_cost_params: *const MV_COST_PARAMS = &(*ms_params).mv_cost_params;
    let var_params: *const SUBPEL_SEARCH_VAR_PARAMS = &(*ms_params).var_params;
    let subpel_search_type: SUBPEL_SEARCH_TYPE = (*ms_params).var_params.subpel_search_type;
    let mv_limits: *const SubpelMvLimits = &(*ms_params).mv_limits;
    let round: i32 = if FULL_PEL as i32 - forced_stop < 3 - (allow_hp == 0) as i32 {
        FULL_PEL as i32 as i32 - forced_stop
    } else {
        3 - (allow_hp == 0) as i32
    };
    let mut hstep: i32 = INIT_SUBPEL_STEP_SIZE;
    let mut besterr: u32 = i32::MAX as u32;
    *bestmv = start_mv;
    let sf: *const scale_factors = if is_intrabc_block(*((*xd).mi).offset(0)) != 0 {
        &(*cm).sf_identity
    } else {
        (*xd).block_ref_scale_factors[0]
    };
    let is_scaled: i32 = av1_is_scaled(sf) as i32;
    if !start_mv_stats.is_null() && is_scaled == 0 {
        besterr = ((*start_mv_stats).distortion).wrapping_add((*start_mv_stats).err_cost as u32);
        *distortion = (*start_mv_stats).distortion as i32;
        *sse1 = (*start_mv_stats).sse;
    } else if subpel_search_type as i32 > USE_2_TAPS as i32 {
        besterr = upsampled_setup_center_error(
            xd,
            cm,
            bestmv,
            var_params,
            mv_cost_params,
            sse1,
            distortion,
        );
    } else {
        besterr = setup_center_error(xd, bestmv, var_params, mv_cost_params, sse1, distortion);
    }
    if round == 0 {
        return besterr as i32;
    }
    let mut iter: i32 = 0;
    while iter < round {
        let iter_center_mv: MV = *bestmv;
        if check_repeated_mv_and_update(last_mv_search_list, iter_center_mv, iter) != 0 {
            return i32::MAX;
        }
        let mut diag_step: MV = mv { row: 0, col: 0 };
        if subpel_search_type as i32 > USE_2_TAPS as i32 {
            diag_step = first_level_check(
                xd,
                cm,
                iter_center_mv,
                bestmv,
                hstep,
                mv_limits,
                var_params,
                mv_cost_params,
                &raw mut besterr,
                sse1,
                distortion,
            );
        } else {
            diag_step = first_level_check_fast(
                xd,
                cm,
                iter_center_mv,
                bestmv,
                hstep,
                mv_limits,
                var_params,
                mv_cost_params,
                &raw mut besterr,
                sse1,
                distortion,
                is_scaled,
            );
        }
        if !(iter_center_mv.row as i32 == (*bestmv).row as i32
            && iter_center_mv.col as i32 == (*bestmv).col as i32)
            && iters_per_step > 1
        {
            second_level_check_v2(
                xd,
                cm,
                iter_center_mv,
                diag_step,
                bestmv,
                mv_limits,
                var_params,
                mv_cost_params,
                &raw mut besterr,
                sse1,
                distortion,
                is_scaled,
            );
        }
        hstep >>= 1;
        iter += 1;
    }
    return besterr as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_return_max_sub_pixel_mv"
)]
pub unsafe extern "C-unwind" fn av1_return_max_sub_pixel_mv(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    ms_params: *const SUBPEL_MOTION_SEARCH_PARAMS,
    start_mv: MV,
    start_mv_stats: *const FULLPEL_MV_STATS,
    bestmv: *mut MV,
    distortion: *mut i32,
    sse1: *mut u32,
    last_mv_search_list: *mut int_mv,
) -> i32 {
    let allow_hp: i32 = (*ms_params).allow_hp;
    let mv_limits: *const SubpelMvLimits = &(*ms_params).mv_limits;
    (*bestmv).row = (*mv_limits).row_max as i16;
    (*bestmv).col = (*mv_limits).col_max as i16;
    let besterr: u32 = 0 as u32;
    lower_mv_precision(bestmv, allow_hp, 0);
    *distortion = besterr as i32;
    *sse1 = besterr;
    return besterr as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_return_min_sub_pixel_mv"
)]
pub unsafe extern "C-unwind" fn av1_return_min_sub_pixel_mv(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    ms_params: *const SUBPEL_MOTION_SEARCH_PARAMS,
    start_mv: MV,
    start_mv_stats: *const FULLPEL_MV_STATS,
    bestmv: *mut MV,
    distortion: *mut i32,
    sse1: *mut u32,
    last_mv_search_list: *mut int_mv,
) -> i32 {
    let allow_hp: i32 = (*ms_params).allow_hp;
    let mv_limits: *const SubpelMvLimits = &(*ms_params).mv_limits;
    (*bestmv).row = (*mv_limits).row_min as i16;
    (*bestmv).col = (*mv_limits).col_min as i16;
    let besterr: u32 = 0 as u32;
    lower_mv_precision(bestmv, allow_hp, 0);
    *distortion = besterr as i32;
    *sse1 = besterr;
    return besterr as i32;
}
#[inline]
unsafe extern "C-unwind" fn compute_motion_cost(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    ms_params: *const SUBPEL_MOTION_SEARCH_PARAMS,
    bsize: BLOCK_SIZE,
    this_mv: *const MV,
) -> u32 {
    let mut mse: u32 = 0;
    let mut sse: u32 = 0;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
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
    let var_params: *const SUBPEL_SEARCH_VAR_PARAMS = &(*ms_params).var_params;
    let ms_buffers: *const MSBuffers = &(*var_params).ms_buffers;
    let src: *const u8 = (*(*ms_buffers).src).buf;
    let src_stride: i32 = (*(*ms_buffers).src).stride;
    let dst: *const u8 = (*xd).plane[0].dst.buf;
    let dst_stride: i32 = (*xd).plane[0].dst.stride;
    let vfp: *const aom_variance_fn_ptr_t = (*ms_params).var_params.vfp;
    mse = ((*vfp).vf).expect("non-null function pointer")(
        dst,
        dst_stride,
        src,
        src_stride,
        &raw mut sse,
    );
    mse = mse.wrapping_add(mv_err_cost_(this_mv, &(*ms_params).mv_cost_params) as u32);
    return mse;
}
static warp_search_info: [warp_search_config; 2] = [
    {
        let init = warp_search_config {
            num_neighbors: 4,
            neighbors: [
                {
                    let init = mv { row: 0, col: -1 };
                    init
                },
                {
                    let init = mv { row: 1, col: 0 };
                    init
                },
                {
                    let init = mv { row: 0, col: 1 };
                    init
                },
                {
                    let init = mv { row: -1, col: 0 };
                    init
                },
                mv { row: 0, col: 0 },
                mv { row: 0, col: 0 },
                mv { row: 0, col: 0 },
                mv { row: 0, col: 0 },
            ],
            neighbor_mask: [
                (1 | 1 << 1 | 0 << 2 | 1 << 3) as u8,
                (1 | 1 << 1 | 1 << 2 | 0 << 3) as u8,
                (0 | 1 << 1 | 1 << 2 | 1 << 3) as u8,
                (1 | 0 << 1 | 1 << 2 | 1 << 3) as u8,
                0,
                0,
                0,
                0,
            ],
        };
        init
    },
    {
        let init = warp_search_config {
            num_neighbors: 8,
            neighbors: [
                {
                    let init = mv { row: 0, col: -1 };
                    init
                },
                {
                    let init = mv { row: 1, col: 0 };
                    init
                },
                {
                    let init = mv { row: 0, col: 1 };
                    init
                },
                {
                    let init = mv { row: -1, col: 0 };
                    init
                },
                {
                    let init = mv { row: 1, col: -1 };
                    init
                },
                {
                    let init = mv { row: 1, col: 1 };
                    init
                },
                {
                    let init = mv { row: -1, col: -1 };
                    init
                },
                {
                    let init = mv { row: -1, col: 1 };
                    init
                },
            ],
            neighbor_mask: [
                (1 | 0 << 1 | 0 << 2 | 0 << 3 | 1 << 4 | 0 << 5 | 1 << 6 | 0 << 7) as u8,
                (0 | 1 << 1 | 0 << 2 | 0 << 3 | 1 << 4 | 1 << 5 | 0 << 6 | 0 << 7) as u8,
                (0 | 0 << 1 | 1 << 2 | 0 << 3 | 0 << 4 | 1 << 5 | 0 << 6 | 1 << 7) as u8,
                (0 | 0 << 1 | 0 << 2 | 1 << 3 | 0 << 4 | 0 << 5 | 1 << 6 | 1 << 7) as u8,
                (1 | 1 << 1 | 0 << 2 | 0 << 3 | 1 << 4 | 1 << 5 | 1 << 6 | 0 << 7) as u8,
                (0 | 1 << 1 | 1 << 2 | 0 << 3 | 1 << 4 | 1 << 5 | 0 << 6 | 1 << 7) as u8,
                (1 | 0 << 1 | 0 << 2 | 1 << 3 | 1 << 4 | 0 << 5 | 1 << 6 | 1 << 7) as u8,
                (0 | 0 << 1 | 1 << 2 | 1 << 3 | 0 << 4 | 1 << 5 | 1 << 6 | 1 << 7) as u8,
            ],
        };
        init
    },
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_refine_warped_mv")]
pub unsafe extern "C-unwind" fn av1_refine_warped_mv(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    ms_params: *const SUBPEL_MOTION_SEARCH_PARAMS,
    bsize: BLOCK_SIZE,
    pts0: *const i32,
    pts_inref0: *const i32,
    total_samples: i32,
    search_method: WARP_SEARCH_METHOD,
    num_iterations: i32,
) -> u32 {
    let mbmi: *mut MB_MODE_INFO = *((*xd).mi).offset(0);
    let neighbors: *const MV = (warp_search_info[search_method as usize].neighbors).as_ptr();
    let num_neighbors: i32 = warp_search_info[search_method as usize].num_neighbors;
    let neighbor_mask: *const u8 =
        (warp_search_info[search_method as usize].neighbor_mask).as_ptr();
    let best_mv: *mut MV = &raw mut (*((*mbmi).mv).as_mut_ptr().offset(0)).as_mv;
    let mut best_wm_params: WarpedMotionParams = (*mbmi).wm_params;
    let mut best_num_proj_ref: i32 = (*mbmi).num_proj_ref as i32;
    let mut bestmse: u32 = 0;
    let mv_limits: *const SubpelMvLimits = &(*ms_params).mv_limits;
    let mv_shift: i32 = if (*ms_params).allow_hp != 0 { 0 } else { 1 };
    if cfg!(debug_assertions) as i32 != 0 && av1_is_subpelmv_in_range(mv_limits, *best_mv) == 0 {
        crate::platform::ferrisma_assert_fail(
            b"av1_is_subpelmv_in_range(mv_limits, *best_mv)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
            3553 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_refine_warped_mv\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    bestmse = compute_motion_cost(xd, cm, ms_params, bsize, best_mv);
    let mut pts: [i32; 16] = [0; 16];
    let mut pts_inref: [i32; 16] = [0; 16];
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mut valid_neighbors: u8 = (u8::MAX as i32) as u8;
    let mut ite: i32 = 0;
    while ite < num_iterations {
        let mut best_idx: i32 = -1;
        let mut idx: i32 = 0;
        while idx < num_neighbors {
            if !(valid_neighbors as i32 & 1 << idx == 0) {
                let mut thismse: u32 = 0;
                let mut this_mv: MV = {
                    let init = mv {
                        row: ((*best_mv).row as i32
                            + (*neighbors.offset(idx as isize)).row as i32 * (1 << mv_shift))
                            as i16,
                        col: ((*best_mv).col as i32
                            + (*neighbors.offset(idx as isize)).col as i32 * (1 << mv_shift))
                            as i16,
                    };
                    init
                };
                if av1_is_subpelmv_in_range(mv_limits, this_mv) != 0 {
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
                    if total_samples > 1 {
                        (*mbmi).num_proj_ref = av1_selectSamples(
                            &raw mut this_mv,
                            pts.as_mut_ptr(),
                            pts_inref.as_mut_ptr(),
                            total_samples,
                            bsize,
                        );
                    }
                    if av1_find_projection(
                        (*mbmi).num_proj_ref as i32,
                        pts.as_mut_ptr(),
                        pts_inref.as_mut_ptr(),
                        bsize,
                        this_mv.row as i32,
                        this_mv.col as i32,
                        &raw mut (*mbmi).wm_params,
                        mi_row,
                        mi_col,
                    ) == 0
                    {
                        thismse = compute_motion_cost(xd, cm, ms_params, bsize, &raw mut this_mv);
                        if thismse < bestmse {
                            best_idx = idx;
                            best_wm_params = (*mbmi).wm_params;
                            best_num_proj_ref = (*mbmi).num_proj_ref as i32;
                            bestmse = thismse;
                        }
                    }
                }
            }
            idx += 1;
        }
        if best_idx == -1 {
            break;
        }
        if best_idx >= 0 {
            (*best_mv).row = ((*best_mv).row as i32
                + (*neighbors.offset(best_idx as isize)).row as i32 * (1 << mv_shift))
                as i16;
            (*best_mv).col = ((*best_mv).col as i32
                + (*neighbors.offset(best_idx as isize)).col as i32 * (1 << mv_shift))
                as i16;
            valid_neighbors = *neighbor_mask.offset(best_idx as isize);
        }
        ite += 1;
    }
    (*mbmi).wm_params = best_wm_params;
    (*mbmi).num_proj_ref = best_num_proj_ref as u8;
    return bestmse;
}
#[inline]
unsafe extern "C-unwind" fn estimate_obmc_pref_error(
    this_mv: *const MV,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    sse: *mut u32,
) -> i32 {
    let vfp: *const aom_variance_fn_ptr_t = (*var_params).vfp;
    let ms_buffers: *const MSBuffers = &(*var_params).ms_buffers;
    let src: *const i32 = (*ms_buffers).wsrc;
    let mask: *const i32 = (*ms_buffers).obmc_mask;
    let ref_0: *const u8 = get_buf_from_mv((*ms_buffers).ref_0, *this_mv);
    let ref_stride: i32 = (*(*ms_buffers).ref_0).stride;
    let subpel_x_q3: i32 = get_subpel_part((*this_mv).col as i32) as i32;
    let subpel_y_q3: i32 = get_subpel_part((*this_mv).row as i32) as i32;
    return ((*vfp).osvf).expect("non-null function pointer")(
        ref_0,
        ref_stride,
        subpel_x_q3,
        subpel_y_q3,
        src,
        mask,
        sse,
    ) as i32;
}
unsafe extern "C-unwind" fn upsampled_obmc_pref_error(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    this_mv: *const MV,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    sse: *mut u32,
) -> i32 {
    let vfp: *const aom_variance_fn_ptr_t = (*var_params).vfp;
    let subpel_search_type: SUBPEL_SEARCH_TYPE = (*var_params).subpel_search_type;
    let w: i32 = (*var_params).w;
    let h: i32 = (*var_params).h;
    let ms_buffers: *const MSBuffers = &(*var_params).ms_buffers;
    let wsrc: *const i32 = (*ms_buffers).wsrc;
    let mask: *const i32 = (*ms_buffers).obmc_mask;
    let ref_0: *const u8 = get_buf_from_mv((*ms_buffers).ref_0, *this_mv);
    let ref_stride: i32 = (*(*ms_buffers).ref_0).stride;
    let subpel_x_q3: i32 = get_subpel_part((*this_mv).col as i32) as i32;
    let subpel_y_q3: i32 = get_subpel_part((*this_mv).row as i32) as i32;
    let mi_row: i32 = (*xd).mi_row;
    let mi_col: i32 = (*xd).mi_col;
    let mut besterr: u32 = 0;
    if is_cur_buf_hbd(xd) != 0 {
        let pred16: *mut u16 = (*xd).tmp_upsample_pred as *mut u16;
        let pred8: *mut u8 = (pred16 as usize >> 1) as *mut u8;
        aom_highbd_upsampled_pred_c(
            xd,
            cm as *const AV1Common,
            mi_row,
            mi_col,
            this_mv,
            pred8,
            w,
            h,
            subpel_x_q3,
            subpel_y_q3,
            ref_0,
            ref_stride,
            (*xd).bd,
            subpel_search_type as i32,
        );
        besterr = ((*vfp).ovf).expect("non-null function pointer")(pred8, w, wsrc, mask, sse);
    } else {
        let pred: *mut u8 = (*xd).tmp_upsample_pred;
        aom_upsampled_pred_c(
            xd,
            cm as *const AV1Common,
            mi_row,
            mi_col,
            this_mv,
            pred,
            w,
            h,
            subpel_x_q3,
            subpel_y_q3,
            ref_0,
            ref_stride,
            subpel_search_type as i32,
        );
        besterr = ((*vfp).ovf).expect("non-null function pointer")(pred, w, wsrc, mask, sse);
    }
    return besterr as i32;
}
unsafe extern "C-unwind" fn setup_obmc_center_error(
    this_mv: *const MV,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    sse1: *mut u32,
    distortion: *mut i32,
) -> u32 {
    let ms_buffers: *const MSBuffers = &(*var_params).ms_buffers;
    let wsrc: *const i32 = (*ms_buffers).wsrc;
    let mask: *const i32 = (*ms_buffers).obmc_mask;
    let ref_0: *const u8 = (*(*ms_buffers).ref_0).buf;
    let ref_stride: i32 = (*(*ms_buffers).ref_0).stride;
    let mut besterr: u32 = ((*(*var_params).vfp).ovf).expect("non-null function pointer")(
        ref_0, ref_stride, wsrc, mask, sse1,
    );
    *distortion = besterr as i32;
    besterr = besterr.wrapping_add(mv_err_cost_(this_mv, mv_cost_params) as u32);
    return besterr;
}
unsafe extern "C-unwind" fn upsampled_setup_obmc_center_error(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    this_mv: *const MV,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    sse1: *mut u32,
    distortion: *mut i32,
) -> u32 {
    let mut besterr: u32 = upsampled_obmc_pref_error(xd, cm, this_mv, var_params, sse1) as u32;
    *distortion = besterr as i32;
    besterr = besterr.wrapping_add(mv_err_cost_(this_mv, mv_cost_params) as u32);
    return besterr;
}
#[inline]
unsafe extern "C-unwind" fn estimate_obmc_mvcost(
    this_mv: *const MV,
    mv_cost_params: *const MV_COST_PARAMS,
) -> i32 {
    let ref_mv: *const MV = (*mv_cost_params).ref_mv;
    let mvjcost: *const i32 = (*mv_cost_params).mvjcost;
    let mvcost: *const *const i32 = ((*mv_cost_params).mvcost).as_ptr();
    let error_per_bit: i32 = (*mv_cost_params).error_per_bit;
    let mv_cost_type: MV_COST_TYPE = (*mv_cost_params).mv_cost_type;
    let diff_mv: MV = {
        let init = mv {
            row: (((*this_mv).row as i32 - (*ref_mv).row as i32) * 8) as i16,
            col: (((*this_mv).col as i32 - (*ref_mv).col as i32) * 8) as i16,
        };
        init
    };
    match mv_cost_type as i32 {
        0 => {
            return (mv_cost(&diff_mv, mvjcost, mvcost) * error_per_bit + 4096 >> 13) as u32 as i32;
        }
        4 => return 0,
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"L1 norm is not tuned for estimated obmc mvcost\"\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8 as *const core::ffi::c_char,
                    3733 as u32,
                    (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                        *b"estimate_obmc_mvcost\0",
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
unsafe extern "C-unwind" fn obmc_check_better_fast(
    this_mv: *const MV,
    best_mv: *mut MV,
    mv_limits: *const SubpelMvLimits,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    besterr: *mut u32,
    sse1: *mut u32,
    distortion: *mut i32,
    has_better_mv: *mut i32,
) -> u32 {
    let mut cost: u32 = 0;
    if av1_is_subpelmv_in_range(mv_limits, *this_mv) != 0 {
        let mut sse: u32 = 0;
        let thismse: i32 = estimate_obmc_pref_error(this_mv, var_params, &raw mut sse) as i32;
        cost = estimate_obmc_mvcost(this_mv, mv_cost_params) as u32;
        cost = cost.wrapping_add(thismse as u32);
        if cost < *besterr {
            *besterr = cost;
            *best_mv = *this_mv;
            *distortion = thismse;
            *sse1 = sse;
            *has_better_mv |= 1;
        }
    } else {
        cost = i32::MAX as u32;
    }
    return cost;
}
#[inline]
unsafe extern "C-unwind" fn obmc_check_better(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    this_mv: *const MV,
    best_mv: *mut MV,
    mv_limits: *const SubpelMvLimits,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    besterr: *mut u32,
    sse1: *mut u32,
    distortion: *mut i32,
    has_better_mv: *mut i32,
) -> u32 {
    let mut cost: u32 = 0;
    if av1_is_subpelmv_in_range(mv_limits, *this_mv) != 0 {
        let mut sse: u32 = 0;
        let thismse: i32 =
            upsampled_obmc_pref_error(xd, cm, this_mv, var_params, &raw mut sse) as i32;
        cost = mv_err_cost_(this_mv, mv_cost_params) as u32;
        cost = cost.wrapping_add(thismse as u32);
        if cost < *besterr {
            *besterr = cost;
            *best_mv = *this_mv;
            *distortion = thismse;
            *sse1 = sse;
            *has_better_mv |= 1;
        }
    } else {
        cost = i32::MAX as u32;
    }
    return cost;
}
#[inline(always)]
unsafe extern "C-unwind" fn obmc_first_level_check(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    this_mv: MV,
    best_mv: *mut MV,
    hstep: i32,
    mv_limits: *const SubpelMvLimits,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    besterr: *mut u32,
    sse1: *mut u32,
    distortion: *mut i32,
) -> MV {
    let mut dummy: i32 = 0;
    let left_mv: MV = {
        let init = mv {
            row: this_mv.row,
            col: (this_mv.col as i32 - hstep) as i16,
        };
        init
    };
    let right_mv: MV = {
        let init = mv {
            row: this_mv.row,
            col: (this_mv.col as i32 + hstep) as i16,
        };
        init
    };
    let top_mv: MV = {
        let init = mv {
            row: (this_mv.row as i32 - hstep) as i16,
            col: this_mv.col,
        };
        init
    };
    let bottom_mv: MV = {
        let init = mv {
            row: (this_mv.row as i32 + hstep) as i16,
            col: this_mv.col,
        };
        init
    };
    if (*var_params).subpel_search_type as i32 != USE_2_TAPS_ORIG as i32 {
        let left: u32 = obmc_check_better(
            xd,
            cm,
            &left_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut dummy,
        ) as u32;
        let right: u32 = obmc_check_better(
            xd,
            cm,
            &right_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut dummy,
        ) as u32;
        let up: u32 = obmc_check_better(
            xd,
            cm,
            &top_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut dummy,
        ) as u32;
        let down: u32 = obmc_check_better(
            xd,
            cm,
            &bottom_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut dummy,
        ) as u32;
        let diag_step: MV = get_best_diag_step(hstep, left, right, up, down) as MV;
        let diag_mv: MV = {
            let init = mv {
                row: (this_mv.row as i32 + diag_step.row as i32) as i16,
                col: (this_mv.col as i32 + diag_step.col as i32) as i16,
            };
            init
        };
        obmc_check_better(
            xd,
            cm,
            &diag_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut dummy,
        );
        return diag_step;
    } else {
        let left_0: u32 = obmc_check_better_fast(
            &left_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut dummy,
        ) as u32;
        let right_0: u32 = obmc_check_better_fast(
            &right_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut dummy,
        ) as u32;
        let up_0: u32 = obmc_check_better_fast(
            &top_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut dummy,
        ) as u32;
        let down_0: u32 = obmc_check_better_fast(
            &bottom_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut dummy,
        ) as u32;
        let diag_step_0: MV = get_best_diag_step(hstep, left_0, right_0, up_0, down_0) as MV;
        let diag_mv_0: MV = {
            let init = mv {
                row: (this_mv.row as i32 + diag_step_0.row as i32) as i16,
                col: (this_mv.col as i32 + diag_step_0.col as i32) as i16,
            };
            init
        };
        obmc_check_better_fast(
            &diag_mv_0,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut dummy,
        );
        return diag_step_0;
    };
}
#[inline(always)]
unsafe extern "C-unwind" fn obmc_second_level_check_v2(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    this_mv: MV,
    mut diag_step: MV,
    best_mv: *mut MV,
    mv_limits: *const SubpelMvLimits,
    var_params: *const SUBPEL_SEARCH_VAR_PARAMS,
    mv_cost_params: *const MV_COST_PARAMS,
    besterr: *mut u32,
    sse1: *mut u32,
    distortion: *mut i32,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !((*best_mv).row as i32 == this_mv.row as i32 + diag_step.row as i32
            || (*best_mv).col as i32 == this_mv.col as i32 + diag_step.col as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"best_mv->row == this_mv.row + diag_step.row || best_mv->col == this_mv.col + diag_step.col\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/mcomp.c\0" as *const u8
                as *const core::ffi::c_char,
            3866 as u32,
            (::core::mem::transmute::<
                [u8; 27],
                [core::ffi::c_char; 27],
            >(*b"obmc_second_level_check_v2\0"))
                .as_ptr(),
        );
    } else {
    };
    if this_mv.row as i32 == (*best_mv).row as i32 && this_mv.col as i32 == (*best_mv).col as i32 {
        return;
    } else if this_mv.row as i32 == (*best_mv).row as i32 {
        diag_step.row = (diag_step.row as i32 * -1) as i16;
    } else if this_mv.col as i32 == (*best_mv).col as i32 {
        diag_step.col = (diag_step.col as i32 * -1) as i16;
    }
    let row_bias_mv: MV = {
        let init = mv {
            row: ((*best_mv).row as i32 + diag_step.row as i32) as i16,
            col: (*best_mv).col,
        };
        init
    };
    let col_bias_mv: MV = {
        let init = mv {
            row: (*best_mv).row,
            col: ((*best_mv).col as i32 + diag_step.col as i32) as i16,
        };
        init
    };
    let diag_bias_mv: MV = {
        let init = mv {
            row: ((*best_mv).row as i32 + diag_step.row as i32) as i16,
            col: ((*best_mv).col as i32 + diag_step.col as i32) as i16,
        };
        init
    };
    let mut has_better_mv: i32 = 0;
    if (*var_params).subpel_search_type as i32 != USE_2_TAPS_ORIG as i32 {
        obmc_check_better(
            xd,
            cm,
            &row_bias_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut has_better_mv,
        );
        obmc_check_better(
            xd,
            cm,
            &col_bias_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut has_better_mv,
        );
        if has_better_mv != 0 {
            obmc_check_better(
                xd,
                cm,
                &diag_bias_mv,
                best_mv,
                mv_limits,
                var_params,
                mv_cost_params,
                besterr,
                sse1,
                distortion,
                &raw mut has_better_mv,
            );
        }
    } else {
        obmc_check_better_fast(
            &row_bias_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut has_better_mv,
        );
        obmc_check_better_fast(
            &col_bias_mv,
            best_mv,
            mv_limits,
            var_params,
            mv_cost_params,
            besterr,
            sse1,
            distortion,
            &raw mut has_better_mv,
        );
        if has_better_mv != 0 {
            obmc_check_better_fast(
                &diag_bias_mv,
                best_mv,
                mv_limits,
                var_params,
                mv_cost_params,
                besterr,
                sse1,
                distortion,
                &raw mut has_better_mv,
            );
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_find_best_obmc_sub_pixel_tree_up"
)]
pub unsafe extern "C-unwind" fn av1_find_best_obmc_sub_pixel_tree_up(
    xd: *mut MACROBLOCKD,
    cm: *const AV1_COMMON,
    ms_params: *const SUBPEL_MOTION_SEARCH_PARAMS,
    start_mv: MV,
    start_mv_stats: *const FULLPEL_MV_STATS,
    bestmv: *mut MV,
    distortion: *mut i32,
    sse1: *mut u32,
    last_mv_search_list: *mut int_mv,
) -> i32 {
    let allow_hp: i32 = (*ms_params).allow_hp;
    let forced_stop: i32 = (*ms_params).forced_stop as i32;
    let iters_per_step: i32 = (*ms_params).iters_per_step;
    let mv_cost_params: *const MV_COST_PARAMS = &(*ms_params).mv_cost_params;
    let var_params: *const SUBPEL_SEARCH_VAR_PARAMS = &(*ms_params).var_params;
    let subpel_search_type: SUBPEL_SEARCH_TYPE = (*ms_params).var_params.subpel_search_type;
    let mv_limits: *const SubpelMvLimits = &(*ms_params).mv_limits;
    let mut hstep: i32 = INIT_SUBPEL_STEP_SIZE;
    let round: i32 = if FULL_PEL as i32 - forced_stop < 3 - (allow_hp == 0) as i32 {
        FULL_PEL as i32 as i32 - forced_stop
    } else {
        3 - (allow_hp == 0) as i32
    };
    let mut besterr: u32 = i32::MAX as u32;
    *bestmv = start_mv;
    if subpel_search_type as i32 != USE_2_TAPS_ORIG as i32 {
        besterr = upsampled_setup_obmc_center_error(
            xd,
            cm,
            bestmv,
            var_params,
            mv_cost_params,
            sse1,
            distortion,
        );
    } else {
        besterr = setup_obmc_center_error(bestmv, var_params, mv_cost_params, sse1, distortion);
    }
    let mut iter: i32 = 0;
    while iter < round {
        let iter_center_mv: MV = *bestmv;
        let diag_step: MV = obmc_first_level_check(
            xd,
            cm,
            iter_center_mv,
            bestmv,
            hstep,
            mv_limits,
            var_params,
            mv_cost_params,
            &raw mut besterr,
            sse1,
            distortion,
        );
        if !(iter_center_mv.row as i32 == (*bestmv).row as i32
            && iter_center_mv.col as i32 == (*bestmv).col as i32)
            && iters_per_step > 1
        {
            obmc_second_level_check_v2(
                xd,
                cm,
                iter_center_mv,
                diag_step,
                bestmv,
                mv_limits,
                var_params,
                mv_cost_params,
                &raw mut besterr,
                sse1,
                distortion,
            );
        }
        hstep >>= 1;
        iter += 1;
    }
    return besterr as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_mvpred_sse")]
pub unsafe extern "C-unwind" fn av1_get_mvpred_sse(
    mv_cost_params: *const MV_COST_PARAMS,
    best_mv: FULLPEL_MV,
    vfp: *const aom_variance_fn_ptr_t,
    src: *const buf_2d,
    pre: *const buf_2d,
) -> i32 {
    let mv: MV = get_mv_from_fullmv(&best_mv) as MV;
    let mut sse: u32 = 0;
    let mut var: u32 = 0;
    var = ((*vfp).vf).expect("non-null function pointer")(
        (*src).buf,
        (*src).stride,
        get_buf_from_fullmv(pre, &best_mv),
        (*pre).stride,
        &raw mut sse,
    );
    return sse.wrapping_add(mv_err_cost_(&mv, mv_cost_params) as u32) as i32;
}
