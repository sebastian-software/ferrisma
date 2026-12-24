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

// Ported from upstream/aom/av1/encoder/encodeframe.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc, aom_memalign};
use crate::av1::common::blockd::{av1_reset_loop_filter_delta, av1_setup_block_planes};
use crate::av1::common::cfl::cfl_init;
use crate::av1::common::common_data::av1_ss_size_lookup;
use crate::av1::common::entropymode::{av1_set_default_mode_deltas, av1_set_default_ref_deltas};
use crate::av1::common::mvref_common::{
    av1_calculate_ref_frame_side, av1_get_mv_projection, av1_setup_frame_buf_refs,
    av1_setup_frame_sign_bias, av1_setup_motion_field, av1_setup_skip_mode_allowed,
};
use crate::av1::common::quant_common::av1_get_qindex;
use crate::av1::common::tile_common::{
    av1_get_sb_cols_in_tile, av1_get_sb_rows_in_tile, av1_tile_init,
};
use crate::av1::encoder::allintra_vis::{
    av1_get_sbq_perceptual_ai, av1_get_sbq_user_rating_based, av1_get_sbq_variance_boost,
};
use crate::av1::encoder::aq_cyclicrefresh::{
    av1_accumulate_cyclic_refresh_counters, av1_init_cyclic_refresh_counters,
};
use crate::av1::encoder::aq_variance::{
    av1_block_wavelet_energy_level, av1_compute_q_from_energy_level_deltaq_mode, av1_log_block_var,
};
use crate::av1::encoder::av1_quantize::{av1_frame_init_quantizer, av1_init_plane_quantizers};
use crate::av1::encoder::context_tree::{av1_alloc_pc_tree_node, av1_free_pc_tree_recursive};
use crate::av1::encoder::encodeframe_utils::{
    av1_alloc_src_diff_buf, av1_avg_cdf_symbols, av1_backup_sb_state, av1_dealloc_src_diff_buf,
    av1_get_q_for_deltaq_objective, av1_get_q_for_hdr, av1_get_rdmult_delta, av1_get_tpl_stats_sb,
    av1_reset_mbmi, av1_reset_simple_motion_tree_partition, av1_restore_sb_state,
    av1_set_cost_upd_freq, av1_set_fixed_partitioning, av1_source_content_sb,
};
use crate::av1::encoder::encodetxb::av1_get_cb_coeff_buffer;
use crate::av1::encoder::ethread::{
    av1_encode_tiles_mt, av1_encode_tiles_row_mt, av1_row_mt_mem_dealloc, av1_row_mt_sync_read,
    av1_row_mt_sync_read_dummy, av1_row_mt_sync_write, av1_row_mt_sync_write_dummy,
};
use crate::av1::encoder::global_motion_facade::av1_compute_global_motion_facade;
use crate::av1::encoder::hash::av1_crc32c_calculator_init;
use crate::av1::encoder::hash_motion::{
    av1_add_to_hash_map_by_row_with_precal_data, av1_generate_block_2x2_hash_value,
    av1_generate_block_hash_value, av1_hash_table_create, av1_hash_table_destroy,
    av1_hash_table_init,
};
use crate::av1::encoder::partition_search::{
    av1_nonrd_use_partition, av1_rd_pick_partition, av1_rd_use_partition, av1_set_offsets,
};
use crate::av1::encoder::partition_strategy::{
    av1_get_max_min_partition_features, av1_init_simple_motion_search_mvs_for_sb,
    av1_predict_max_partition,
};
use crate::av1::encoder::rd::{
    av1_adjust_q_from_delta_q_res, av1_initialize_rd_consts, av1_set_sad_per_bit,
};
use crate::av1::encoder::rdopt::{av1_inter_mode_data_fit, av1_inter_mode_data_init};
use crate::av1::encoder::tpl_model::{
    av1_tpl_ptr_pos, av1_tpl_rdmult_setup_sb, av1_tpl_stats_ready,
};
use crate::av1::encoder::types::*;
use crate::av1::encoder::var_based_part::av1_choose_var_based_partitioning;
use crate::platform::libm::{llabs, qsort, sqrt};
use crate::types::*;
use libc::{abs, memcpy, memset};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct RefScoreData {
    pub score: i32,
    pub index: i32,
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
static tx_size_wide: [i32; 19] = [
    4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64,
];
static tx_size_high: [i32; 19] = [
    4, 8, 16, 32, 64, 8, 4, 16, 8, 32, 16, 64, 32, 16, 4, 32, 8, 64, 16,
];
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
static kZeroMv: MV = {
    let init = mv { row: 0, col: 0 };
    init
};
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
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
unsafe extern "C-unwind" fn av1_init_above_context(
    above_contexts: *mut CommonContexts,
    num_planes: i32,
    tile_row: i32,
    xd: *mut MACROBLOCKD,
) {
    let mut i: i32 = 0;
    while i < num_planes {
        (*xd).above_entropy_context[i as usize] =
            *((*above_contexts).entropy[i as usize]).offset(tile_row as isize);
        i += 1;
    }
    (*xd).above_partition_context = *((*above_contexts).partition).offset(tile_row as isize);
    (*xd).above_txfm_context = *((*above_contexts).txfm).offset(tile_row as isize);
}
#[inline]
unsafe extern "C-unwind" fn av1_zero_above_context(
    cm: *mut AV1_COMMON,
    xd: *const MACROBLOCKD,
    mi_col_start: i32,
    mi_col_end: i32,
    tile_row: i32,
) {
    let seq_params: *const SequenceHeader = (*cm).seq_params;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let width: i32 = mi_col_end - mi_col_start;
    let aligned_width: i32 = width + ((1 << (*seq_params).mib_size_log2) - 1)
        & !((1 << (*seq_params).mib_size_log2) - 1);
    let offset_y: i32 = mi_col_start;
    let width_y: i32 = aligned_width;
    let offset_uv: i32 = offset_y >> (*seq_params).subsampling_x;
    let width_uv: i32 = width_y >> (*seq_params).subsampling_x;
    let above_contexts: *mut CommonContexts = &raw mut (*cm).above_contexts;
    memset(
        (*((*above_contexts).entropy[0]).offset(tile_row as isize)).offset(offset_y as isize)
            as *mut core::ffi::c_void,
        0,
        (width_y as usize).wrapping_mul(::core::mem::size_of::<ENTROPY_CONTEXT>() as usize),
    );
    if num_planes > 1 {
        if !(*((*above_contexts).entropy[1]).offset(tile_row as isize)).is_null()
            && !(*((*above_contexts).entropy[2]).offset(tile_row as isize)).is_null()
        {
            memset(
                (*((*above_contexts).entropy[1]).offset(tile_row as isize))
                    .offset(offset_uv as isize) as *mut core::ffi::c_void,
                0,
                (width_uv as usize)
                    .wrapping_mul(::core::mem::size_of::<ENTROPY_CONTEXT>() as usize),
            );
            memset(
                (*((*above_contexts).entropy[2]).offset(tile_row as isize))
                    .offset(offset_uv as isize) as *mut core::ffi::c_void,
                0,
                (width_uv as usize)
                    .wrapping_mul(::core::mem::size_of::<ENTROPY_CONTEXT>() as usize),
            );
        } else {
            aom_internal_error(
                (*xd).error_info as *mut aom_internal_error_info,
                AOM_CODEC_CORRUPT_FRAME,
                b"Invalid value of planes\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    memset(
        (*((*above_contexts).partition).offset(tile_row as isize)).offset(mi_col_start as isize)
            as *mut core::ffi::c_void,
        0,
        (aligned_width as usize).wrapping_mul(::core::mem::size_of::<PARTITION_CONTEXT>() as usize),
    );
    memset(
        (*((*above_contexts).txfm).offset(tile_row as isize)).offset(mi_col_start as isize)
            as *mut core::ffi::c_void,
        tx_size_wide[TX_SIZES_LARGEST as i32 as usize],
        (aligned_width as usize).wrapping_mul(::core::mem::size_of::<TXFM_CONTEXT>() as usize),
    );
}
#[inline]
unsafe extern "C-unwind" fn av1_zero_left_context(xd: *mut MACROBLOCKD) {
    memset(
        &raw mut (*xd).left_entropy_context as *mut [[ENTROPY_CONTEXT; 32]; 3]
            as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[ENTROPY_CONTEXT; 32]; 3]>() as usize,
    );
    memset(
        &raw mut (*xd).left_partition_context as *mut [PARTITION_CONTEXT; 32]
            as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[PARTITION_CONTEXT; 32]>() as usize,
    );
    memset(
        ((*xd).left_txfm_context_buffer).as_mut_ptr() as *mut core::ffi::c_void,
        tx_size_high[TX_SIZES_LARGEST as i32 as usize],
        ::core::mem::size_of::<[TXFM_CONTEXT; 32]>() as usize,
    );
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
unsafe extern "C-unwind" fn set_mi_offsets(
    mi_params: *const CommonModeInfoParams,
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    mi_col: i32,
) {
    let mi_grid_idx: i32 = get_mi_grid_idx(mi_params, mi_row, mi_col) as i32;
    let mi_alloc_idx: i32 = get_alloc_mi_idx(mi_params, mi_row, mi_col) as i32;
    let fresh0 = &raw mut *((*mi_params).mi_grid_base).offset(mi_grid_idx as isize);
    *fresh0 = &raw mut *((*mi_params).mi_alloc).offset(mi_alloc_idx as isize) as *mut MB_MODE_INFO;
    (*xd).mi = ((*mi_params).mi_grid_base).offset(mi_grid_idx as isize);
    (*xd).tx_type_map = ((*mi_params).tx_type_map).offset(mi_grid_idx as isize) as *mut u8;
    (*xd).tx_type_map_stride = (*mi_params).mi_stride;
}
#[inline]
unsafe extern "C-unwind" fn is_coded_lossless(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
) -> i32 {
    let mut coded_lossless: i32 = 1;
    if (*cm).seg.enabled != 0 {
        let mut i: i32 = 0;
        while i < MAX_SEGMENTS {
            if (*xd).lossless[i as usize] == 0 {
                coded_lossless = 0;
                break;
            } else {
                i += 1;
            }
        }
    } else {
        coded_lossless = (*xd).lossless[0];
    }
    return coded_lossless;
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
unsafe extern "C-unwind" fn av1_superres_scaled(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).width != (*cm).superres_upscaled_width) as i32;
}
#[inline]
extern "C-unwind" fn get_token_alloc(
    mb_rows: i32,
    mb_cols: i32,
    sb_size_log2: i32,
    num_planes: i32,
) -> u32 {
    let shift: i32 = sb_size_log2 - 4;
    let sb_size: i32 = 1 << sb_size_log2;
    let sb_size_square: i32 = sb_size * sb_size;
    let sb_rows: i32 = mb_rows + (1 << shift) - 1 >> shift;
    let sb_cols: i32 = mb_cols + (1 << shift) - 1 >> shift;
    let sb_palette_toks: i32 = (if 2 < num_planes { 2 } else { num_planes }) * sb_size_square;
    return (sb_rows * sb_cols * sb_palette_toks) as u32;
}
#[inline]
unsafe extern "C-unwind" fn alloc_token_info(
    cm: *mut AV1_COMMON,
    token_info: *mut TokenInfo,
    tokens_required: u32,
) {
    let sb_rows: i32 = (*cm).mi_params.mi_rows + (1 << (*(*cm).seq_params).mib_size_log2) - 1
        >> (*(*cm).seq_params).mib_size_log2;
    (*token_info).tokens_allocated = tokens_required;
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tokenize.h\0" as *const u8 as *const core::ffi::c_char,
            130 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"alloc_token_info\0"))
                .as_ptr(),
        );
    } else {
    };
    (*token_info).tile_tok[0][0] = aom_calloc(
        tokens_required as usize,
        ::core::mem::size_of::<TokenExtra>() as usize,
    ) as *mut TokenExtra;
    if ((*token_info).tile_tok[0][0]).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate token_info->tile_tok[0][0] at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tokenize.h\0" as *const u8 as *const core::ffi::c_char,
                130,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate token_info->tile_tok[0][0]\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/tokenize.h\0" as *const u8 as *const core::ffi::c_char,
            135 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"alloc_token_info\0"))
                .as_ptr(),
        );
    } else {
    };
    (*token_info).tplist[0][0] = aom_calloc(
        (sb_rows * 64 * 64) as usize,
        ::core::mem::size_of::<TokenList>() as usize,
    ) as *mut TokenList;
    if ((*token_info).tplist[0][0]).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate token_info->tplist[0][0] at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/tokenize.h\0" as *const u8 as *const core::ffi::c_char,
                135,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate token_info->tplist[0][0]\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn is_token_info_allocated(token_info: *const TokenInfo) -> bool {
    return !((*token_info).tile_tok[0][0]).is_null() && !((*token_info).tplist[0][0]).is_null();
}
#[inline]
unsafe extern "C-unwind" fn free_token_info(token_info: *mut TokenInfo) {
    aom_free((*token_info).tile_tok[0][0] as *mut core::ffi::c_void);
    (*token_info).tile_tok[0][0] = 0 as *mut TokenExtra;
    aom_free((*token_info).tplist[0][0] as *mut core::ffi::c_void);
    (*token_info).tplist[0][0] = 0 as *mut TokenList;
    (*token_info).tokens_allocated = 0 as u32;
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
unsafe extern "C-unwind" fn reset_thresh_freq_fact(x: *mut MACROBLOCK) {
    let mut i: i32 = 0;
    while i < BLOCK_SIZES_ALL as i32 {
        let mut j: i32 = 0;
        while j < MAX_MODES as i32 {
            (*x).thresh_freq_fact[i as usize][j as usize] = RD_THRESH_FAC_FRAC_VAL;
            j += 1;
        }
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn reset_mb_rd_record(mb_rd_record: *mut MB_RD_RECORD) {
    if mb_rd_record.is_null() {
        return;
    }
    (*mb_rd_record).index_start = 0;
    (*mb_rd_record).num = (*mb_rd_record).index_start;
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
unsafe extern "C-unwind" fn av1_use_hash_me(cpi: *const AV1_COMP) -> i32 {
    return ((*cpi).common.features.allow_screen_content_tools as i32 != 0
        && (*cpi).common.features.allow_intrabc as i32 != 0
        && frame_is_intra_only(&(*cpi).common) != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn allocated_tokens(
    tile: *const TileInfo,
    sb_size_log2: i32,
    num_planes: i32,
) -> u32 {
    let tile_mb_rows: i32 = (*tile).mi_row_end - (*tile).mi_row_start + (1 << 2 >> 1) >> 2;
    let tile_mb_cols: i32 = (*tile).mi_col_end - (*tile).mi_col_start + (1 << 2 >> 1) >> 2;
    return get_token_alloc(tile_mb_rows, tile_mb_cols, sb_size_log2, num_planes);
}
#[inline]
unsafe extern "C-unwind" fn get_start_tok(
    cpi: *mut AV1_COMP,
    tile_row: i32,
    tile_col: i32,
    mi_row: i32,
    tok: *mut *mut TokenExtra,
    sb_size_log2: i32,
    num_planes: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let tile_cols: i32 = (*cm).tiles.cols;
    let this_tile: *mut TileDataEnc = &raw mut *((*cpi).tile_data)
        .offset((tile_row * tile_cols + tile_col) as isize)
        as *mut TileDataEnc;
    let tile_info: *const TileInfo = &raw mut (*this_tile).tile_info;
    let tile_mb_cols: i32 = (*tile_info).mi_col_end - (*tile_info).mi_col_start + 2 >> 2;
    let tile_mb_row: i32 = mi_row - (*tile_info).mi_row_start + 2 >> 2;
    *tok = ((*cpi).token_info.tile_tok[tile_row as usize][tile_col as usize])
        .offset(get_token_alloc(tile_mb_row, tile_mb_cols, sb_size_log2, num_planes) as isize);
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
unsafe extern "C-unwind" fn has_no_stats_stage(cpi: *const AV1_COMP) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !((*(*cpi).ppi).lap_enabled != 0
            || (*cpi).compressor_stage as i32 == ENCODE_STAGE as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(!cpi->ppi->lap_enabled, cpi->compressor_stage == ENCODE_STAGE)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8 as *const core::ffi::c_char,
            4176 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"has_no_stats_stage\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32
        && ((*(*cpi).ppi).lap_enabled == 0 || (*cpi).oxcf.mode as i32 == REALTIME as i32))
        as i32;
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
static disable_order: [MV_REFERENCE_FRAME; 4] = [
    LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
    LAST2_FRAME as i32 as MV_REFERENCE_FRAME,
    ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
    BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
];
#[inline]
unsafe extern "C-unwind" fn is_frame_tpl_eligible(gf_group: *const GF_GROUP, index: u8) -> i32 {
    let update_type: FRAME_UPDATE_TYPE = (*gf_group).update_type[index as usize];
    return (update_type as i32 == ARF_UPDATE as i32
        || update_type as i32 == GF_UPDATE as i32
        || update_type as i32 == KF_UPDATE as i32) as i32;
}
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
#[inline]
extern "C-unwind" fn is_switchable_motion_mode_allowed(
    allow_warped_motion: bool,
    enable_obmc: bool,
) -> bool {
    return allow_warped_motion as i32 != 0 || enable_obmc as i32 != 0;
}
static winner_mode_count_allowed: [i32; 3] = [1, 2, 3];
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
unsafe extern "C-unwind" fn read_one_frame_stats(
    p: *const TWO_PASS,
    frm: i32,
) -> *const FIRSTPASS_STATS {
    if cfg!(debug_assertions) as i32 != 0 && !(frm >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"frm >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            331 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"read_one_frame_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if frm < 0
        || ((*(*p).stats_buf_ctx).stats_in_start).offset(frm as isize)
            > (*(*p).stats_buf_ctx).stats_in_end
    {
        return 0 as *const FIRSTPASS_STATS;
    }
    return &raw mut *((*(*p).stats_buf_ctx).stats_in_start).offset(frm as isize)
        as *mut FIRSTPASS_STATS;
}
#[inline]
unsafe extern "C-unwind" fn av1_dealloc_mb_data(mb: *mut macroblock, num_planes: i32) {
    aom_free((*mb).txfm_search_info.mb_rd_record as *mut core::ffi::c_void);
    (*mb).txfm_search_info.mb_rd_record = 0 as *mut MB_RD_RECORD;
    aom_free((*mb).inter_modes_info as *mut core::ffi::c_void);
    (*mb).inter_modes_info = 0 as *mut inter_modes_info;
    av1_dealloc_src_diff_buf(mb, num_planes);
    aom_free((*mb).e_mbd.seg_mask as *mut core::ffi::c_void);
    (*mb).e_mbd.seg_mask = 0 as *mut u8;
    aom_free((*mb).winner_mode_stats as *mut core::ffi::c_void);
    (*mb).winner_mode_stats = 0 as *mut WinnerModeStats;
    aom_free((*mb).dqcoeff_buf as *mut core::ffi::c_void);
    (*mb).dqcoeff_buf = 0 as *mut tran_low_t;
}
#[inline]
unsafe extern "C-unwind" fn allocate_winner_mode_stats(cpi: *const AV1_COMP, mb: *mut macroblock) {
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    if is_stat_generation_stage(cpi) != 0
        || (*sf).rt_sf.use_nonrd_pick_mode != 0 && (*sf).rt_sf.hybrid_intra_pickmode == 0
        || (*sf).winner_mode_sf.multi_winner_mode_type as i32 == MULTI_WINNER_MODE_OFF as i32
    {
        return;
    }
    let cm: *const AV1_COMMON = &(*cpi).common;
    let winner_mode_count: i32 =
        winner_mode_count_allowed[(*sf).winner_mode_sf.multi_winner_mode_type as usize];
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            463 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"allocate_winner_mode_stats\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*mb).winner_mode_stats = aom_malloc(
        (winner_mode_count as usize)
            .wrapping_mul(::core::mem::size_of::<WinnerModeStats>() as usize),
    ) as *mut WinnerModeStats;
    if ((*mb).winner_mode_stats).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate mb->winner_mode_stats at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                    as *const core::ffi::c_char,
                463,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate mb->winner_mode_stats\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn av1_alloc_mb_data(cpi: *const AV1_COMP, mb: *mut macroblock) {
    let cm: *const AV1_COMMON = &(*cpi).common;
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    if (*sf).rt_sf.use_nonrd_pick_mode == 0 {
        if (*sf).rd_sf.use_mb_rd_hash != 0 {
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                        as *const core::ffi::c_char,
                    477 as u32,
                    (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                        *b"av1_alloc_mb_data\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*mb).txfm_search_info.mb_rd_record =
                aom_malloc(::core::mem::size_of::<MB_RD_RECORD>() as usize) as *mut MB_RD_RECORD;
            if ((*mb).txfm_search_info.mb_rd_record).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate mb->txfm_search_info.mb_rd_record at %s:%d\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                            as *const core::ffi::c_char,
                        477,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate mb->txfm_search_info.mb_rd_record\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
        }
        if frame_is_intra_only(cm) == 0 {
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                        as *const core::ffi::c_char,
                    481 as u32,
                    (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                        *b"av1_alloc_mb_data\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*mb).inter_modes_info = aom_malloc(::core::mem::size_of::<inter_modes_info>() as usize)
                as *mut InterModesInfo
                as *mut inter_modes_info;
            if ((*mb).inter_modes_info).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate mb->inter_modes_info at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                            as *const core::ffi::c_char,
                        481,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate mb->inter_modes_info\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
        }
    }
    av1_alloc_src_diff_buf(cm as *const AV1Common, mb);
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            488 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_alloc_mb_data\0"))
                .as_ptr(),
        );
    } else {
    };
    (*mb).e_mbd.seg_mask = aom_memalign(
        16 as usize,
        ((2 * ((1 << 7) * (1 << 7))) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    if ((*mb).e_mbd.seg_mask).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate mb->e_mbd.seg_mask at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                    as *const core::ffi::c_char,
                488,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate mb->e_mbd.seg_mask\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    allocate_winner_mode_stats(cpi, mb);
    let max_sb_square_y: i32 =
        1 << num_pels_log2_lookup[(*(*cm).seq_params).sb_size as usize] as i32;
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            496 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_alloc_mb_data\0"))
                .as_ptr(),
        );
    } else {
    };
    (*mb).dqcoeff_buf = aom_memalign(
        32 as usize,
        (max_sb_square_y as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
    ) as *mut tran_low_t;
    if ((*mb).dqcoeff_buf).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate mb->dqcoeff_buf at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                    as *const core::ffi::c_char,
                496,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate mb->dqcoeff_buf\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn get_num_refs_to_disable(
    cpi: *const AV1_COMP,
    ref_frame_flags: *const i32,
    ref_display_order_hint: *const u32,
    cur_frame_display_index: u32,
) -> u32 {
    let mut num_refs_to_disable: u32 = 0 as u32;
    if (*cpi).sf.inter_sf.selective_ref_frame >= 3 {
        num_refs_to_disable = num_refs_to_disable.wrapping_add(1);
        if (*cpi).sf.inter_sf.selective_ref_frame >= 6 {
            num_refs_to_disable = num_refs_to_disable.wrapping_add(2 as u32);
        } else if (*cpi).sf.inter_sf.selective_ref_frame == 5
            && *ref_frame_flags & av1_ref_frame_flag_list[LAST2_FRAME as i32 as usize] as i32 != 0
        {
            let last2_frame_dist: i32 = av1_encoder_get_relative_dist(
                *ref_display_order_hint.offset((LAST2_FRAME as i32 - LAST_FRAME as i32) as isize)
                    as i32,
                cur_frame_display_index as i32,
            ) as i32;
            if abs(last2_frame_dist) > 2 {
                num_refs_to_disable = num_refs_to_disable.wrapping_add(1);
            } else if is_stat_consumption_stage_twopass(cpi) != 0 {
                let this_frame_stats: *const FIRSTPASS_STATS = read_one_frame_stats(
                    &raw mut (*(*cpi).ppi).twopass,
                    cur_frame_display_index as i32,
                )
                    as *const FIRSTPASS_STATS;
                let coded_error_per_mb: f64 = (*this_frame_stats).coded_error;
                if coded_error_per_mb < 100.0f64 {
                    num_refs_to_disable = num_refs_to_disable.wrapping_add(1);
                }
            }
        }
    }
    return num_refs_to_disable;
}
#[inline]
unsafe extern "C-unwind" fn get_max_allowed_ref_frames(
    cpi: *const AV1_COMP,
    ref_frame_flags: *const i32,
    ref_display_order_hint: *const u32,
    cur_frame_display_index: u32,
) -> i32 {
    let max_reference_frames: u32 = (*cpi).oxcf.ref_frm_cfg.max_reference_frames;
    let num_refs_to_disable: u32 = get_num_refs_to_disable(
        cpi,
        ref_frame_flags,
        ref_display_order_hint,
        cur_frame_display_index,
    ) as u32;
    let max_allowed_refs_for_given_speed: u32 =
        (INTER_REFS_PER_FRAME as i32 as u32).wrapping_sub(num_refs_to_disable);
    return (if max_allowed_refs_for_given_speed < max_reference_frames {
        max_allowed_refs_for_given_speed
    } else {
        max_reference_frames
    }) as i32;
}
#[inline]
unsafe extern "C-unwind" fn enforce_max_ref_frames(
    cpi: *mut AV1_COMP,
    ref_frame_flags: *mut i32,
    ref_display_order_hint: *const u32,
    cur_frame_display_index: u32,
) {
    let mut ref_frame: MV_REFERENCE_FRAME = 0;
    let mut total_valid_refs: i32 = 0;
    ref_frame = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
    while ref_frame as i32 <= ALTREF_FRAME as i32 {
        if *ref_frame_flags & av1_ref_frame_flag_list[ref_frame as usize] as i32 != 0 {
            total_valid_refs += 1;
        }
        ref_frame += 1;
    }
    let max_allowed_refs: i32 = get_max_allowed_ref_frames(
        cpi,
        ref_frame_flags,
        ref_display_order_hint,
        cur_frame_display_index,
    ) as i32;
    let mut i: i32 = 0;
    while i < 4 && total_valid_refs > max_allowed_refs {
        let ref_frame_to_disable: MV_REFERENCE_FRAME = disable_order[i as usize];
        if !(*ref_frame_flags & av1_ref_frame_flag_list[ref_frame_to_disable as usize] as i32 == 0)
        {
            match ref_frame_to_disable as i32 {
                3 => {
                    *ref_frame_flags &= !(AOM_LAST3_FLAG as i32);
                }
                2 => {
                    *ref_frame_flags &= !(AOM_LAST2_FLAG as i32);
                }
                6 => {
                    *ref_frame_flags &= !(AOM_ALT2_FLAG as i32);
                }
                5 => {
                    *ref_frame_flags &= !(AOM_GOLD_FLAG as i32);
                }
                _ => {
                    if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"0\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                                as *const core::ffi::c_char,
                            578 as u32,
                            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                                *b"enforce_max_ref_frames\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                }
            }
            total_valid_refs -= 1;
        }
        i += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(total_valid_refs <= max_allowed_refs) {
        crate::platform::ferrisma_assert_fail(
            b"total_valid_refs <= max_allowed_refs\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe_utils.h\0" as *const u8
                as *const core::ffi::c_char,
            582 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"enforce_max_ref_frames\0",
            ))
            .as_ptr(),
        );
    } else {
    };
}
#[inline]
unsafe extern "C-unwind" fn get_hist_bin_idx(dx: i32, dy: i32) -> i32 {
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
unsafe extern "C-unwind" fn lowbd_compute_gradient_info_sb(
    x: *mut MACROBLOCK,
    sb_size: BLOCK_SIZE,
    plane: PLANE_TYPE,
) {
    let grad_info_sb: *mut PixelLevelGradientInfo =
        ((*x).pixel_gradient_info).offset((plane as i32 * MAX_SB_SQUARE) as isize);
    let mut src: *const u8 = (*x).plane[plane as usize].src.buf;
    let stride: i32 = (*x).plane[plane as usize].src.stride;
    let ss_x: i32 = (*x).e_mbd.plane[plane as usize].subsampling_x;
    let ss_y: i32 = (*x).e_mbd.plane[plane as usize].subsampling_y;
    let sb_height: i32 = block_size_high[sb_size as usize] as i32 >> ss_y;
    let sb_width: i32 = block_size_wide[sb_size as usize] as i32 >> ss_x;
    if sb_width >= 3 && sb_height >= 3 && stride >= sb_width {
        let sw = sb_width as usize;
        let sh = sb_height as usize;
        let st = stride as usize;
        let src_slice = core::slice::from_raw_parts(src, (sh - 1) * st + sw);
        let grad_slice = core::slice::from_raw_parts_mut(grad_info_sb.cast(), sh * sw);
        #[cfg(target_arch = "x86_64")]
        if crate::fast_paths::avx2_enabled() {
            crate::fast_paths::compute_gradient_info_sb_u8_avx2(src_slice, st, sw, sh, grad_slice);
        } else {
            crate::fast_paths::compute_gradient_info_sb_u8(src_slice, st, sw, sh, grad_slice);
        }
        #[cfg(not(target_arch = "x86_64"))]
        crate::fast_paths::compute_gradient_info_sb_u8(src_slice, st, sw, sh, grad_slice);
        return;
    }
    src = src.offset(stride as isize);
    let mut r: i32 = 1;
    while r < sb_height - 1 {
        let mut c: i32 = 1;
        while c < sb_width - 1 {
            let above: *const u8 = &*src.offset((c - stride) as isize) as *const u8;
            let below: *const u8 = &*src.offset((c + stride) as isize) as *const u8;
            let left: *const u8 = &*src.offset((c - 1) as isize) as *const u8;
            let right: *const u8 = &*src.offset((c + 1) as isize) as *const u8;
            let dx: i32 = *right.offset(-stride as isize) as i32
                + 2 * *right.offset(0) as i32
                + *right.offset(stride as isize) as i32
                - (*left.offset(-stride as isize) as i32
                    + 2 * *left.offset(0) as i32
                    + *left.offset(stride as isize) as i32);
            let dy: i32 = *below.offset(-1 as isize) as i32
                + 2 * *below.offset(0) as i32
                + *below.offset(1) as i32
                - (*above.offset(-1 as isize) as i32
                    + 2 * *above.offset(0) as i32
                    + *above.offset(1) as i32);
            (*grad_info_sb.offset((r * sb_width + c) as isize)).is_dx_zero = dx == 0;
            (*grad_info_sb.offset((r * sb_width + c) as isize)).abs_dx_abs_dy_sum =
                (abs(dx) + abs(dy)) as u16;
            (*grad_info_sb.offset((r * sb_width + c) as isize)).hist_bin_idx = (if dx != 0 {
                get_hist_bin_idx(dx, dy)
            } else {
                -1
            }) as i8;
            c += 1;
        }
        src = src.offset(stride as isize);
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn highbd_compute_gradient_info_sb(
    x: *mut MACROBLOCK,
    sb_size: BLOCK_SIZE,
    plane: PLANE_TYPE,
) {
    let grad_info_sb: *mut PixelLevelGradientInfo =
        ((*x).pixel_gradient_info).offset((plane as i32 * MAX_SB_SQUARE) as isize);
    let mut src: *const u16 = (((*x).plane[plane as usize].src.buf as usize) << 1) as *mut u16;
    let stride: i32 = (*x).plane[plane as usize].src.stride;
    let ss_x: i32 = (*x).e_mbd.plane[plane as usize].subsampling_x;
    let ss_y: i32 = (*x).e_mbd.plane[plane as usize].subsampling_y;
    let sb_height: i32 = block_size_high[sb_size as usize] as i32 >> ss_y;
    let sb_width: i32 = block_size_wide[sb_size as usize] as i32 >> ss_x;
    if sb_width >= 3 && sb_height >= 3 && stride >= sb_width {
        let sw = sb_width as usize;
        let sh = sb_height as usize;
        let st = stride as usize;
        let src_slice = core::slice::from_raw_parts(src, (sh - 1) * st + sw);
        let grad_slice = core::slice::from_raw_parts_mut(grad_info_sb.cast(), sh * sw);
        #[cfg(target_arch = "x86_64")]
        if crate::fast_paths::avx2_enabled() {
            crate::fast_paths::compute_gradient_info_sb_u16_avx2(src_slice, st, sw, sh, grad_slice);
        } else {
            crate::fast_paths::compute_gradient_info_sb_u16(src_slice, st, sw, sh, grad_slice);
        }
        #[cfg(not(target_arch = "x86_64"))]
        crate::fast_paths::compute_gradient_info_sb_u16(src_slice, st, sw, sh, grad_slice);
        return;
    }
    src = src.offset(stride as isize);
    let mut r: i32 = 1;
    while r < sb_height - 1 {
        let mut c: i32 = 1;
        while c < sb_width - 1 {
            let above: *const u16 = &*src.offset((c - stride) as isize) as *const u16;
            let below: *const u16 = &*src.offset((c + stride) as isize) as *const u16;
            let left: *const u16 = &*src.offset((c - 1) as isize) as *const u16;
            let right: *const u16 = &*src.offset((c + 1) as isize) as *const u16;
            let dx: i32 = *right.offset(-stride as isize) as i32
                + 2 * *right.offset(0) as i32
                + *right.offset(stride as isize) as i32
                - (*left.offset(-stride as isize) as i32
                    + 2 * *left.offset(0) as i32
                    + *left.offset(stride as isize) as i32);
            let dy: i32 = *below.offset(-1 as isize) as i32
                + 2 * *below.offset(0) as i32
                + *below.offset(1) as i32
                - (*above.offset(-1 as isize) as i32
                    + 2 * *above.offset(0) as i32
                    + *above.offset(1) as i32);
            (*grad_info_sb.offset((r * sb_width + c) as isize)).is_dx_zero = dx == 0;
            (*grad_info_sb.offset((r * sb_width + c) as isize)).abs_dx_abs_dy_sum =
                (abs(dx) + abs(dy)) as u16;
            (*grad_info_sb.offset((r * sb_width + c) as isize)).hist_bin_idx = (if dx != 0 {
                get_hist_bin_idx(dx, dy)
            } else {
                -1
            }) as i8;
            c += 1;
        }
        src = src.offset(stride as isize);
        r += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn compute_gradient_info_sb(
    x: *mut MACROBLOCK,
    sb_size: BLOCK_SIZE,
    plane: PLANE_TYPE,
) {
    if is_cur_buf_hbd(&raw mut (*x).e_mbd) != 0 {
        highbd_compute_gradient_info_sb(x, sb_size, plane);
        return;
    }
    lowbd_compute_gradient_info_sb(x, sb_size, plane);
}
#[inline]
unsafe extern "C-unwind" fn is_gradient_caching_for_hog_enabled(cpi: *const AV1_COMP) -> bool {
    let sf: *const SPEED_FEATURES = &(*cpi).sf;
    return frame_is_intra_only(&(*cpi).common) != 0
        && (*sf).rt_sf.use_nonrd_pick_mode == 0
        && (*sf).part_sf.partition_search_type as i32 == SEARCH_PARTITION as i32
        && ((*sf).intra_sf.intra_pruning_with_hog != 0
            || (*sf).intra_sf.chroma_intra_pruning_with_hog != 0);
}
#[inline]
unsafe extern "C-unwind" fn produce_gradients_for_sb(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    sb_size: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) {
    (*x).is_sb_gradient_cached[PLANE_TYPE_Y as i32 as usize] = 0 != 0;
    (*x).is_sb_gradient_cached[PLANE_TYPE_UV as i32 as usize] = 0 != 0;
    if !is_gradient_caching_for_hog_enabled(cpi) {
        return;
    }
    let sf: *const SPEED_FEATURES = &raw mut (*cpi).sf;
    let num_planes: i32 = av1_num_planes(&raw mut (*cpi).common) as i32;
    av1_setup_src_planes(x, (*cpi).source, mi_row, mi_col, num_planes, sb_size);
    if (*sf).intra_sf.intra_pruning_with_hog != 0 {
        compute_gradient_info_sb(x, sb_size, PLANE_TYPE_Y as i32 as PLANE_TYPE);
        (*x).is_sb_gradient_cached[PLANE_TYPE_Y as i32 as usize] = 1 != 0;
    }
    if (*sf).intra_sf.chroma_intra_pruning_with_hog != 0 && num_planes > 1 {
        compute_gradient_info_sb(x, sb_size, PLANE_TYPE_UV as i32 as PLANE_TYPE);
        (*x).is_sb_gradient_cached[PLANE_TYPE_UV as i32 as usize] = 1 != 0;
    }
}
#[inline]
unsafe extern "C-unwind" fn is_src_var_for_4x4_sub_blocks_caching_enabled(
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
unsafe extern "C-unwind" fn init_src_var_info_of_4x4_sub_blocks(
    cpi: *const AV1_COMP,
    src_var_info_of_4x4_sub_blocks: *mut Block4x4VarInfo,
    sb_size: BLOCK_SIZE,
) {
    if !is_src_var_for_4x4_sub_blocks_caching_enabled(cpi) {
        return;
    }
    let mi_count_in_sb: i32 =
        mi_size_wide[sb_size as usize] as i32 * mi_size_high[sb_size as usize] as i32;
    let mut i: i32 = 0;
    while i < mi_count_in_sb {
        (*src_var_info_of_4x4_sub_blocks.offset(i as isize)).var = -1;
        (*src_var_info_of_4x4_sub_blocks.offset(i as isize)).log_var = -1.0f64;
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn is_full_sb(
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
    sb_size: BLOCK_SIZE,
) -> i32 {
    let sb_mi_wide: i32 = mi_size_wide[sb_size as usize] as i32;
    let sb_mi_high: i32 = mi_size_high[sb_size as usize] as i32;
    return (mi_row + sb_mi_high <= (*mi_params).mi_rows
        && mi_col + sb_mi_wide <= (*mi_params).mi_cols) as i32;
}
#[inline]
unsafe extern "C-unwind" fn use_auto_max_partition(
    cpi: *const AV1_COMP,
    sb_size: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*(*cpi).ppi).gf_group.size > 0)
            || ((*cpi).gf_frame_index as i32) < (*(*cpi).ppi).gf_group.size)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/partition_strategy.h\0" as *const u8
                as *const core::ffi::c_char,
            189 as u32,
            (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                *b"use_auto_max_partition\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let cm: *const AV1_COMMON = &(*cpi).common;
    return (frame_is_intra_only(cm) == 0
        && (*cpi).use_screen_content_tools == 0
        && (*cpi).sf.part_sf.auto_max_partition_based_on_simple_motion as i32 != NOT_IN_USE as i32
        && sb_size as i32 == BLOCK_128X128 as i32
        && is_full_sb(&(*cm).mi_params, mi_row, mi_col, sb_size) != 0
        && (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize] as i32
            != OVERLAY_UPDATE as i32
        && (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize] as i32
            != INTNL_OVERLAY_UPDATE as i32) as i32;
}
unsafe extern "C-unwind" fn dim_to_size(dim: i32) -> BLOCK_SIZE {
    match dim {
        4 => return BLOCK_4X4,
        8 => return BLOCK_8X8,
        16 => return BLOCK_16X16,
        32 => return BLOCK_32X32,
        64 => return BLOCK_64X64,
        128 => return BLOCK_128X128,
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/partition_strategy.h\0" as *const u8
                        as *const core::ffi::c_char,
                    210 as u32,
                    (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(
                        *b"dim_to_size\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            return BLOCK_4X4;
        }
    };
}
#[inline]
unsafe extern "C-unwind" fn set_max_min_partition_size(
    sb_enc: *mut SuperBlockEnc,
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    sf: *const SPEED_FEATURES,
    sb_size: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    (*sb_enc).max_partition_size = (if ((*sf).part_sf.default_max_partition_size as i32)
        < dim_to_size((*cpi).oxcf.part_cfg.max_partition_size as i32) as i32
    {
        (*sf).part_sf.default_max_partition_size as i32
    } else {
        dim_to_size((*cpi).oxcf.part_cfg.max_partition_size as i32) as i32
    }) as BLOCK_SIZE;
    (*sb_enc).min_partition_size = (if (*sf).part_sf.default_min_partition_size as i32
        > dim_to_size((*cpi).oxcf.part_cfg.min_partition_size as i32) as i32
    {
        (*sf).part_sf.default_min_partition_size as i32
    } else {
        dim_to_size((*cpi).oxcf.part_cfg.min_partition_size as i32) as i32
    }) as BLOCK_SIZE;
    (*sb_enc).max_partition_size =
        (if ((*sb_enc).max_partition_size as i32) < (*(*cm).seq_params).sb_size as i32 {
            (*sb_enc).max_partition_size as i32
        } else {
            (*(*cm).seq_params).sb_size as i32
        }) as BLOCK_SIZE;
    (*sb_enc).min_partition_size =
        (if ((*sb_enc).min_partition_size as i32) < (*(*cm).seq_params).sb_size as i32 {
            (*sb_enc).min_partition_size as i32
        } else {
            (*(*cm).seq_params).sb_size as i32
        }) as BLOCK_SIZE;
    if use_auto_max_partition(cpi, sb_size, mi_row, mi_col) != 0 {
        let mut features: [f32; 13] = [0.0f32, 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0.];
        av1_get_max_min_partition_features(cpi, x, mi_row, mi_col, features.as_mut_ptr());
        (*sb_enc).max_partition_size =
            (if (if (av1_predict_max_partition(cpi, x, features.as_mut_ptr()) as i32)
                < (*sb_enc).max_partition_size as i32
            {
                av1_predict_max_partition(cpi, x, features.as_mut_ptr()) as i32
            } else {
                (*sb_enc).max_partition_size as i32
            }) > (*sb_enc).min_partition_size as i32
            {
                if (av1_predict_max_partition(cpi, x, features.as_mut_ptr()) as i32)
                    < (*sb_enc).max_partition_size as i32
                {
                    av1_predict_max_partition(cpi, x, features.as_mut_ptr()) as i32
                } else {
                    (*sb_enc).max_partition_size as i32
                }
            } else {
                (*sb_enc).min_partition_size as i32
            }) as BLOCK_SIZE;
    }
}
#[inline]
unsafe extern "C-unwind" fn set_cb_offsets(
    cb_offset: *mut u16,
    cb_offset_y: u16,
    cb_offset_uv: u16,
) {
    *cb_offset.offset(PLANE_TYPE_Y as i32 as isize) = cb_offset_y;
    *cb_offset.offset(PLANE_TYPE_UV as i32 as isize) = cb_offset_uv;
}
static AV1_VAR_OFFS: [u8; 128] = [
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
];
static AV1_HIGH_VAR_OFFS_8: [u16; 128] = [
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
    128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128, 128,
];
static AV1_HIGH_VAR_OFFS_10: [u16; 128] = [
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
    (128 * 4) as u16,
];
static AV1_HIGH_VAR_OFFS_12: [u16; 128] = [
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
    (128 * 16) as u16,
];
unsafe extern "C-unwind" fn get_var_offs(use_hbd: i32, bd: i32) -> *const u8 {
    if use_hbd != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !(bd == 8 || bd == 10 || bd == 12) {
            crate::platform::ferrisma_assert_fail(
                b"bd == 8 || bd == 10 || bd == 12\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                159 as u32,
                (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"get_var_offs\0"))
                    .as_ptr(),
            );
        } else {
        };
        let off_index: i32 = bd - 8 >> 1;
        static mut high_var_offs: [*const u16; 3] = [
            core::ptr::addr_of!(AV1_HIGH_VAR_OFFS_8).cast::<u16>(),
            core::ptr::addr_of!(AV1_HIGH_VAR_OFFS_10).cast::<u16>(),
            core::ptr::addr_of!(AV1_HIGH_VAR_OFFS_12).cast::<u16>(),
        ];
        return (high_var_offs[off_index as usize] as usize >> 1) as *mut u8;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(bd == 8) {
        crate::platform::ferrisma_assert_fail(
            b"bd == 8\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            171 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"get_var_offs\0"))
                .as_ptr(),
        );
    } else {
    };
    return core::ptr::addr_of!(AV1_VAR_OFFS).cast::<u8>();
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_init_rtc_counters")]
pub unsafe extern "C-unwind" fn av1_init_rtc_counters(x: *mut MACROBLOCK) {
    av1_init_cyclic_refresh_counters(x);
    (*x).cnt_zeromv = 0;
    (*x).sb_col_scroll = 0;
    (*x).sb_row_scroll = 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_accumulate_rtc_counters"
)]
pub unsafe extern "C-unwind" fn av1_accumulate_rtc_counters(
    cpi: *mut AV1_COMP,
    x: *const MACROBLOCK,
) {
    if (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 {
        av1_accumulate_cyclic_refresh_counters((*cpi).cyclic_refresh, x);
    }
    (*cpi).rc.cnt_zeromv += (*x).cnt_zeromv;
    (*cpi).rc.num_col_blscroll_last_tl0 += (*x).sb_col_scroll;
    (*cpi).rc.num_row_blscroll_last_tl0 += (*x).sb_row_scroll;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_perpixel_variance"
)]
pub unsafe extern "C-unwind" fn av1_get_perpixel_variance(
    cpi: *const AV1_COMP,
    xd: *const MACROBLOCKD,
    ref_0: *const buf_2d,
    bsize: BLOCK_SIZE,
    plane: i32,
    use_hbd: i32,
) -> u32 {
    let subsampling_x: i32 = (*xd).plane[plane as usize].subsampling_x;
    let subsampling_y: i32 = (*xd).plane[plane as usize].subsampling_y;
    let plane_bsize: BLOCK_SIZE =
        get_plane_block_size(bsize, subsampling_x, subsampling_y) as BLOCK_SIZE;
    let mut sse: u32 = 0;
    let var: u32 = ((*(*cpi).ppi).fn_ptr[plane_bsize as usize].vf)
        .expect("non-null function pointer")(
        (*ref_0).buf,
        (*ref_0).stride,
        get_var_offs(use_hbd, (*xd).bd),
        0,
        &raw mut sse,
    ) as u32;
    return var.wrapping_add((1 << num_pels_log2_lookup[plane_bsize as usize] as i32 >> 1) as u32)
        >> num_pels_log2_lookup[plane_bsize as usize] as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_perpixel_variance_facade"
)]
pub unsafe extern "C-unwind" fn av1_get_perpixel_variance_facade(
    cpi: *const AV1_COMP,
    xd: *const MACROBLOCKD,
    ref_0: *const buf_2d,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> u32 {
    let use_hbd: i32 = is_cur_buf_hbd(xd) as i32;
    return av1_get_perpixel_variance(cpi, xd, ref_0, bsize, plane, use_hbd);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_setup_src_planes")]
pub unsafe extern "C-unwind" fn av1_setup_src_planes(
    x: *mut MACROBLOCK,
    src: *const YV12_BUFFER_CONFIG,
    mi_row: i32,
    mi_col: i32,
    num_planes: i32,
    bsize: BLOCK_SIZE,
) {
    (*x).e_mbd.cur_buf = src;
    let mut i: i32 = 0;
    while i < (if num_planes < 3 { num_planes } else { 3 }) {
        let is_uv: i32 = (i > 0) as i32;
        setup_pred_plane(
            &raw mut (*((*x).plane).as_mut_ptr().offset(i as isize)).src,
            bsize,
            (*src).c2rust_unnamed_4.buffers[i as usize],
            (*src).c2rust_unnamed_1.crop_widths[is_uv as usize],
            (*src).c2rust_unnamed_2.crop_heights[is_uv as usize],
            (*src).c2rust_unnamed_3.strides[is_uv as usize],
            mi_row,
            mi_col,
            0 as *const scale_factors,
            (*x).e_mbd.plane[i as usize].subsampling_x,
            (*x).e_mbd.plane[i as usize].subsampling_y,
        );
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn setup_delta_q_nonrd(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    x: *mut MACROBLOCK,
    tile_info: *const TileInfo,
    mi_row: i32,
    mi_col: i32,
    num_planes: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let delta_q_info: *const DeltaQInfo = &raw mut (*cm).delta_q_info;
    if cfg!(debug_assertions) as i32 != 0 && (*delta_q_info).delta_q_present_flag == 0 {
        crate::platform::ferrisma_assert_fail(
            b"delta_q_info->delta_q_present_flag\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            252 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"setup_delta_q_nonrd\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let sb_size: BLOCK_SIZE = (*(*cm).seq_params).sb_size;
    av1_setup_src_planes(x, (*cpi).source, mi_row, mi_col, num_planes, sb_size);
    let delta_q_res: i32 = (*delta_q_info).delta_q_res;
    let mut current_qindex: i32 = (*cm).quant_params.base_qindex;
    if (*cpi).oxcf.q_cfg.deltaq_mode as i32 == DELTA_Q_VARIANCE_BOOST as i32 {
        current_qindex = av1_get_sbq_variance_boost(cpi, x);
    }
    (*x).rdmult_cur_qindex = current_qindex;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    current_qindex =
        av1_adjust_q_from_delta_q_res(delta_q_res, (*xd).current_base_qindex, current_qindex);
    (*x).delta_qindex = current_qindex - (*cm).quant_params.base_qindex;
    (*x).rdmult_delta_qindex = (*x).delta_qindex;
    av1_set_offsets(cpi, tile_info, x, mi_row, mi_col, sb_size);
    (**((*xd).mi).offset(0)).current_qindex = current_qindex;
    av1_init_plane_quantizers(cpi, x, (**((*xd).mi).offset(0)).segment_id() as i32, 0);
    (*td).deltaq_used |= ((*x).delta_qindex != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn setup_delta_q(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    x: *mut MACROBLOCK,
    tile_info: *const TileInfo,
    mi_row: i32,
    mi_col: i32,
    num_planes: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let delta_q_info: *const DeltaQInfo = &raw mut (*cm).delta_q_info;
    let sb_size: BLOCK_SIZE = (*(*cm).seq_params).sb_size;
    av1_setup_src_planes(x, (*cpi).source, mi_row, mi_col, num_planes, sb_size);
    let delta_q_res: i32 = (*delta_q_info).delta_q_res;
    let mut current_qindex: i32 = (*cm).quant_params.base_qindex;
    let sb_row: i32 = mi_row >> (*(*cm).seq_params).mib_size_log2;
    let sb_col: i32 = mi_col >> (*(*cm).seq_params).mib_size_log2;
    let sb_cols: i32 = (*cm).mi_params.mi_cols + (1 << (*(*cm).seq_params).mib_size_log2) - 1
        >> (*(*cm).seq_params).mib_size_log2;
    let sb_index: i32 = sb_row * sb_cols + sb_col;
    if (*cpi).use_ducky_encode != 0
        && (*cpi).ducky_encode_info.frame_info.qp_mode as i32
            == DUCKY_ENCODE_FRAME_MODE_QINDEX as i32
    {
        current_qindex = *((*cpi).ducky_encode_info.frame_info.superblock_encode_qindex)
            .offset(sb_index as isize);
    } else if (*cpi).ext_ratectrl.ready != 0
        && (*cpi).ext_ratectrl.funcs.rc_type as u32 & AOM_RC_QP as i32 as u32 != 0 as u32
        && ((*cpi).ext_ratectrl.funcs.get_encodeframe_decision).is_some()
        && !((*cpi).ext_ratectrl.sb_params_list).is_null()
    {
        if (*cpi).ext_ratectrl.use_delta_q != 0 {
            current_qindex =
                av1_get_q_for_deltaq_objective(cpi, td, 0 as *mut i64, sb_size, mi_row, mi_col);
            let q_index: i32 =
                (*((*cpi).ext_ratectrl.sb_params_list).offset(sb_index as isize)).q_index;
            if q_index != AOM_DEFAULT_Q {
                current_qindex = q_index;
            }
        }
    } else if (*cpi).oxcf.q_cfg.deltaq_mode as i32 == DELTA_Q_PERCEPTUAL as i32 {
        if DELTA_Q_PERCEPTUAL_MODULATION == 1 {
            let block_wavelet_energy_level: i32 =
                av1_block_wavelet_energy_level(cpi, x, sb_size) as i32;
            (*x).sb_energy_level = block_wavelet_energy_level;
            current_qindex =
                av1_compute_q_from_energy_level_deltaq_mode(cpi, block_wavelet_energy_level);
        } else {
            let block_var_level: i32 = av1_log_block_var(cpi, x, sb_size) as i32;
            (*x).sb_energy_level = block_var_level;
            current_qindex = av1_compute_q_from_energy_level_deltaq_mode(cpi, block_var_level);
        }
    } else if (*cpi).oxcf.q_cfg.deltaq_mode as i32 == DELTA_Q_OBJECTIVE as i32
        && (*cpi).oxcf.algo_cfg.enable_tpl_model as i32 != 0
    {
        current_qindex =
            av1_get_q_for_deltaq_objective(cpi, td, 0 as *mut i64, sb_size, mi_row, mi_col);
    } else if (*cpi).oxcf.q_cfg.deltaq_mode as i32 == DELTA_Q_PERCEPTUAL_AI as i32 {
        current_qindex = av1_get_sbq_perceptual_ai(cpi, sb_size, mi_row, mi_col);
    } else if (*cpi).oxcf.q_cfg.deltaq_mode as i32 == DELTA_Q_USER_RATING_BASED as i32 {
        current_qindex = av1_get_sbq_user_rating_based(cpi, mi_row, mi_col);
    } else if (*cpi).oxcf.q_cfg.enable_hdr_deltaq {
        current_qindex = av1_get_q_for_hdr(cpi, x, sb_size, mi_row, mi_col);
    } else if (*cpi).oxcf.q_cfg.deltaq_mode as i32 == DELTA_Q_VARIANCE_BOOST as i32 {
        current_qindex = av1_get_sbq_variance_boost(cpi, x);
    }
    (*x).rdmult_cur_qindex = current_qindex;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let adjusted_qindex: i32 =
        av1_adjust_q_from_delta_q_res(delta_q_res, (*xd).current_base_qindex, current_qindex)
            as i32;
    if (*cpi).use_ducky_encode != 0 {
        if cfg!(debug_assertions) as i32 != 0 && !(adjusted_qindex == current_qindex) {
            crate::platform::ferrisma_assert_fail(
                b"adjusted_qindex == current_qindex\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                366 as u32,
                (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"setup_delta_q\0"))
                    .as_ptr(),
            );
        } else {
        };
    }
    current_qindex = adjusted_qindex;
    (*x).delta_qindex = if (*cm).delta_q_info.delta_q_present_flag != 0 {
        current_qindex - (*cm).quant_params.base_qindex
    } else {
        0
    };
    (*x).rdmult_delta_qindex = current_qindex - (*cm).quant_params.base_qindex;
    av1_set_offsets(cpi, tile_info, x, mi_row, mi_col, sb_size);
    (**((*xd).mi).offset(0)).current_qindex = if (*cm).delta_q_info.delta_q_present_flag != 0 {
        current_qindex
    } else {
        (*cm).quant_params.base_qindex
    };
    av1_init_plane_quantizers(cpi, x, (**((*xd).mi).offset(0)).segment_id() as i32, 0);
    (*td).deltaq_used |= ((*x).delta_qindex != 0) as i32;
    if (*cpi).oxcf.tool_cfg.enable_deltalf_mode as i32 != 0
        && (*cm).delta_q_info.delta_q_present_flag != 0
    {
        let delta_lf_res: i32 = (*delta_q_info).delta_lf_res;
        let lfmask: i32 = !(delta_lf_res - 1);
        let delta_lf_from_base: i32 = (*x).delta_qindex / 4 + delta_lf_res / 2 & lfmask;
        let delta_lf: i8 = clamp(delta_lf_from_base, -MAX_LOOP_FILTER, MAX_LOOP_FILTER) as i8;
        let frame_lf_count: i32 = if av1_num_planes(cm) > 1 {
            FRAME_LF_COUNT
        } else {
            FRAME_LF_COUNT - 2
        };
        let mib_size: i32 = (*(*cm).seq_params).mib_size;
        let mut j: i32 = 0;
        while j
            < (if mib_size < (*mi_params).mi_rows - mi_row {
                mib_size
            } else {
                (*mi_params).mi_rows - mi_row
            })
        {
            let mut k: i32 = 0;
            while k
                < (if mib_size < (*mi_params).mi_cols - mi_col {
                    mib_size
                } else {
                    (*mi_params).mi_cols - mi_col
                })
            {
                let grid_idx: i32 = get_mi_grid_idx(mi_params, mi_row + j, mi_col + k) as i32;
                (*((*mi_params).mi_alloc).offset(grid_idx as isize)).delta_lf_from_base = delta_lf;
                let mut lf_id: i32 = 0;
                while lf_id < frame_lf_count {
                    (*((*mi_params).mi_alloc).offset(grid_idx as isize)).delta_lf[lf_id as usize] =
                        delta_lf;
                    lf_id += 1;
                }
                k += 1;
            }
            j += 1;
        }
    }
}
unsafe extern "C-unwind" fn init_ref_frame_space(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    mi_row: i32,
    mi_col: i32,
) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let mi_params: *const CommonModeInfoParams = &(*cm).mi_params;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let frame_idx: i32 = (*cpi).gf_frame_index as i32;
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let block_mis_log2: u8 = (*tpl_data).tpl_stats_block_mis_log2;
    memset(
        &raw mut (*x).tpl_keep_ref_frame as *mut [u8; 8] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[u8; 8]>() as usize,
    );
    if av1_tpl_stats_ready(tpl_data, frame_idx) == 0 {
        return;
    }
    if is_frame_tpl_eligible(gf_group, (*cpi).gf_frame_index as u8) == 0 {
        return;
    }
    if (*cpi).oxcf.q_cfg.aq_mode as i32 != NO_AQ as i32 {
        return;
    }
    let is_overlay: i32 = ((*(*cpi).ppi).gf_group.update_type[frame_idx as usize] as i32
        == OVERLAY_UPDATE as i32) as i32;
    if is_overlay != 0 {
        memset(
            ((*x).tpl_keep_ref_frame).as_mut_ptr() as *mut core::ffi::c_void,
            1,
            ::core::mem::size_of::<[u8; 8]>() as usize,
        );
        return;
    }
    let tpl_frame: *mut TplDepFrame =
        &raw mut *((*tpl_data).tpl_frame).offset(frame_idx as isize) as *mut TplDepFrame;
    let tpl_stats: *mut TplDepStats = (*tpl_frame).tpl_stats_ptr;
    let tpl_stride: i32 = (*tpl_frame).stride;
    let mut inter_cost: [i64; 7] = [0 as i64, 0, 0, 0, 0, 0, 0];
    let step: i32 = 1 << block_mis_log2 as i32;
    let sb_size: BLOCK_SIZE = (*(*cm).seq_params).sb_size;
    let mi_row_end: i32 = if mi_size_high[sb_size as usize] as i32 + mi_row < (*mi_params).mi_rows {
        mi_size_high[sb_size as usize] as i32 + mi_row
    } else {
        (*mi_params).mi_rows
    };
    let mi_cols_sr: i32 = av1_pixels_to_mi((*cm).superres_upscaled_width) as i32;
    let mi_col_sr: i32 =
        coded_to_superres_mi(mi_col, (*cm).superres_scale_denominator as i32) as i32;
    let mi_col_end_sr: i32 = if coded_to_superres_mi(
        mi_col + mi_size_wide[sb_size as usize] as i32,
        (*cm).superres_scale_denominator as i32,
    ) < mi_cols_sr
    {
        coded_to_superres_mi(
            mi_col + mi_size_wide[sb_size as usize] as i32,
            (*cm).superres_scale_denominator as i32,
        ) as i32
    } else {
        mi_cols_sr
    };
    let row_step: i32 = step;
    let col_step_sr: i32 =
        coded_to_superres_mi(step, (*cm).superres_scale_denominator as i32) as i32;
    let mut row: i32 = mi_row;
    while row < mi_row_end {
        let mut col: i32 = mi_col_sr;
        while col < mi_col_end_sr {
            let this_stats: *const TplDepStats = &raw mut *tpl_stats.offset((av1_tpl_ptr_pos
                as unsafe extern "C-unwind" fn(i32, i32, i32, u8) -> i32)(
                row,
                col,
                tpl_stride,
                block_mis_log2,
            ) as isize) as *mut TplDepStats;
            let mut tpl_pred_error: [i64; 7] = [0 as i64, 0, 0, 0, 0, 0, 0];
            let mut best_inter_cost: i64 = (*this_stats).pred_error[0];
            let mut best_rf_idx: i32 = 0;
            let mut idx: i32 = 1;
            while idx < INTER_REFS_PER_FRAME as i32 {
                if (*this_stats).pred_error[idx as usize] < best_inter_cost
                    && (*this_stats).pred_error[idx as usize] != 0 as i64
                {
                    best_inter_cost = (*this_stats).pred_error[idx as usize];
                    best_rf_idx = idx;
                }
                idx += 1;
            }
            tpl_pred_error[best_rf_idx as usize] = (*this_stats).pred_error[best_rf_idx as usize]
                - (*this_stats).pred_error[(LAST_FRAME as i32 - 1) as usize];
            let mut rf_idx: i32 = 1;
            while rf_idx < INTER_REFS_PER_FRAME as i32 {
                inter_cost[rf_idx as usize] += tpl_pred_error[rf_idx as usize];
                rf_idx += 1;
            }
            col += col_step_sr;
        }
        row += row_step;
    }
    let mut rank_index: [i32; 6] = [0; 6];
    let mut idx_0: i32 = 0;
    while idx_0 < INTER_REFS_PER_FRAME as i32 - 1 {
        rank_index[idx_0 as usize] = idx_0 + 1;
        let mut i: i32 = idx_0;
        while i > 0 {
            if inter_cost[rank_index[(i - 1) as usize] as usize]
                > inter_cost[rank_index[i as usize] as usize]
            {
                let tmp: i32 = rank_index[(i - 1) as usize];
                rank_index[(i - 1) as usize] = rank_index[i as usize];
                rank_index[i as usize] = tmp;
            }
            i -= 1;
        }
        idx_0 += 1;
    }
    (*x).tpl_keep_ref_frame[INTRA_FRAME as i32 as usize] = 1 as u8;
    (*x).tpl_keep_ref_frame[LAST_FRAME as i32 as usize] = 1 as u8;
    let mut cutoff_ref: i32 = 0;
    let mut idx_1: i32 = 0;
    while idx_1 < INTER_REFS_PER_FRAME as i32 - 1 {
        (*x).tpl_keep_ref_frame[(rank_index[idx_1 as usize] + LAST_FRAME as i32) as usize] =
            1 as u8;
        if idx_1 > 2 {
            if cutoff_ref == 0 {
                if llabs(inter_cost[rank_index[idx_1 as usize] as usize])
                    < llabs(inter_cost[rank_index[(idx_1 - 1) as usize] as usize]) / 8 as i64
                    || inter_cost[rank_index[idx_1 as usize] as usize] == 0 as i64
                {
                    cutoff_ref = 1;
                }
            }
            if cutoff_ref != 0 {
                (*x).tpl_keep_ref_frame
                    [(rank_index[idx_1 as usize] + LAST_FRAME as i32) as usize] = 0 as u8;
            }
        }
        idx_1 += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn adjust_rdmult_tpl_model(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
) {
    let sb_size: BLOCK_SIZE = (*(*cpi).common.seq_params).sb_size;
    let orig_rdmult: i32 = (*cpi).rd.RDMULT;
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*(*cpi).ppi).gf_group.size > 0)
            || ((*cpi).gf_frame_index as i32) < (*(*cpi).ppi).gf_group.size)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            517 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"adjust_rdmult_tpl_model\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let gf_group_index: i32 = (*cpi).gf_frame_index as i32;
    if (*cpi).oxcf.algo_cfg.enable_tpl_model as i32 != 0
        && (*cpi).oxcf.q_cfg.aq_mode as i32 == NO_AQ as i32
        && (*cpi).oxcf.q_cfg.deltaq_mode as i32 == NO_DELTA_Q as i32
        && gf_group_index > 0
        && (*(*cpi).ppi).gf_group.update_type[gf_group_index as usize] as i32 == ARF_UPDATE as i32
    {
        let dr: i32 = av1_get_rdmult_delta(cpi, sb_size, mi_row, mi_col, orig_rdmult) as i32;
        (*x).rdmult = dr;
    }
}
pub const AVG_CDF_WEIGHT_LEFT: i32 = 3;
pub const AVG_CDF_WEIGHT_TOP_RIGHT: i32 = 1;
#[inline]
unsafe extern "C-unwind" fn encode_nonrd_sb(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    seg_skip: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let sf: *const SPEED_FEATURES = &raw mut (*cpi).sf;
    let tile_info: *const TileInfo = &raw mut (*tile_data).tile_info;
    let mi: *mut *mut MB_MODE_INFO = ((*cm).mi_params.mi_grid_base).offset(get_mi_grid_idx(
        &raw mut (*cm).mi_params,
        mi_row,
        mi_col,
    ) as isize);
    let sb_size: BLOCK_SIZE = (*(*cm).seq_params).sb_size;
    let pc_root: *mut PC_TREE = (*td).pc_root;
    if (*cm).delta_q_info.delta_q_present_flag != 0 {
        let num_planes: i32 = av1_num_planes(cm) as i32;
        setup_delta_q_nonrd(cpi, td, x, tile_info, mi_row, mi_col, num_planes);
    }
    if (*sf).part_sf.partition_search_type as i32 == FIXED_PARTITION as i32
        || seg_skip != 0
        || (*sf).rt_sf.use_fast_fixed_part != 0
            && (*x).sb_force_fixed_part == 1
            && (frame_is_intra_only(cm) == 0
                && ((*(*cpi).ppi).use_svc == 0
                    || (*((*cpi).svc.layer_context).offset((*cpi).svc.temporal_layer_id as isize))
                        .is_key_frame
                        == 0))
    {
        av1_set_offsets(cpi, tile_info, x, mi_row, mi_col, sb_size);
        let mut bsize_select: BLOCK_SIZE = (*sf).part_sf.fixed_partition_size;
        if (*sf).rt_sf.use_fast_fixed_part != 0
            && ((*x).content_state_sb.source_sad_nonrd as u32) < kLowSad as i32 as u32
        {
            bsize_select = (*(*cm).seq_params).sb_size;
        }
        if (*cpi).sf.rt_sf.skip_encoding_non_reference_slide_change != 0
            && (*cpi).rc.high_source_sad != 0
            && (*(*cpi).ppi).rtc_ref.non_reference_frame != 0
        {
            bsize_select = (*(*cm).seq_params).sb_size;
            (*x).force_zeromv_skip_for_sb = 1;
        }
        let bsize: BLOCK_SIZE = (if seg_skip != 0 {
            sb_size as i32
        } else {
            bsize_select as i32
        }) as BLOCK_SIZE;
        if (*x).content_state_sb.source_sad_nonrd as u32 > kZeroSad as i32 as u32 {
            (*x).force_color_check_block_level = 1;
        }
        av1_set_fixed_partitioning(cpi, tile_info, mi, mi_row, mi_col, bsize);
    } else if (*sf).part_sf.partition_search_type as i32 == VAR_BASED_PARTITION as i32 {
        av1_set_offsets(cpi, tile_info, x, mi_row, mi_col, sb_size);
        av1_choose_var_based_partitioning(cpi, tile_info, td, x, mi_row, mi_col);
    }
    if cfg!(debug_assertions) as i32 != 0
        && !((*sf).part_sf.partition_search_type as i32 == FIXED_PARTITION as i32
            || seg_skip != 0
            || (*sf).part_sf.partition_search_type as i32 == VAR_BASED_PARTITION as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"sf->part_sf.partition_search_type == FIXED_PARTITION || seg_skip || sf->part_sf.partition_search_type == VAR_BASED_PARTITION\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8
                as *const core::ffi::c_char,
            646 as u32,
            (::core::mem::transmute::<
                [u8; 16],
                [core::ffi::c_char; 16],
            >(*b"encode_nonrd_sb\0"))
                .as_ptr(),
        );
    } else {
    };
    set_cb_offsets(((*td).mb.cb_offset).as_mut_ptr(), 0 as u16, 0 as u16);
    if (*sf).rt_sf.skip_cdef_sb != 0 {
        let block64_in_sb: i32 = if sb_size as i32 == BLOCK_128X128 as i32 {
            2
        } else {
            1
        };
        let mut r: i32 = 0;
        while r < block64_in_sb {
            let mut c: i32 = 0;
            while c < block64_in_sb {
                let idx_in_sb: i32 =
                    r * MI_SIZE_64X64 * (*cm).mi_params.mi_stride + c * MI_SIZE_64X64;
                if !(*mi.offset(idx_in_sb as isize)).is_null() {
                    let fresh1 = &raw mut **mi.offset(idx_in_sb as isize);
                    (*fresh1).set_cdef_strength(1 as i8 as i8);
                }
                c += 1;
            }
            r += 1;
        }
    }
    av1_nonrd_use_partition(cpi, td, tile_data, mi, tp, mi_row, mi_col, sb_size, pc_root);
}
#[inline]
unsafe extern "C-unwind" fn init_encode_rd_sb(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *const TileDataEnc,
    sms_root: *mut SIMPLE_MOTION_DATA_TREE,
    rd_cost: *mut RD_STATS,
    mi_row: i32,
    mi_col: i32,
    gather_tpl_data: i32,
) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let tile_info: *const TileInfo = &(*tile_data).tile_info;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let sf: *const SPEED_FEATURES = &raw mut (*cpi).sf;
    let use_simple_motion_search: i32 = (((*sf).part_sf.simple_motion_search_split != 0
        || (*sf).part_sf.simple_motion_search_prune_rect != 0
        || (*sf).part_sf.simple_motion_search_early_term_none != 0
        || (*sf).part_sf.ml_early_term_after_part_split_level != 0)
        && frame_is_intra_only(cm) == 0) as i32;
    if use_simple_motion_search != 0 {
        av1_init_simple_motion_search_mvs_for_sb(cpi, tile_info, x, sms_root, mi_row, mi_col);
    }
    if !(has_no_stats_stage(cpi) != 0
        && (*cpi).oxcf.mode as i32 == REALTIME as i32
        && (*cpi).oxcf.gf_cfg.lag_in_frames == 0)
    {
        init_ref_frame_space(cpi, td, mi_row, mi_col);
        (*x).sb_energy_level = 0;
        (*x).part_search_info.cnn_output_valid = 0;
        if gather_tpl_data != 0 {
            if (*cpi).cb_delta_rdmult_enabled != 0 {
                let num_planes: i32 = av1_num_planes(cm) as i32;
                let sb_size: BLOCK_SIZE = (*(*cm).seq_params).sb_size;
                setup_delta_q(cpi, td, x, tile_info, mi_row, mi_col, num_planes);
                av1_tpl_rdmult_setup_sb(cpi as *mut AV1_COMP, x, sb_size, mi_row, mi_col);
            }
            if (*cpi).oxcf.algo_cfg.enable_tpl_model as i32 != 0 && 0 != 0 {
                adjust_rdmult_tpl_model(cpi, x, mi_row, mi_col);
            }
        }
    }
    (*x).reuse_inter_pred = 0 != 0;
    (*x).txfm_search_params.mode_eval_type = DEFAULT_EVAL as i32;
    reset_mb_rd_record((*x).txfm_search_info.mb_rd_record);
    memset(
        &raw mut (*x).picked_ref_frames_mask as *mut [i32; 1024] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 1024]>() as usize,
    );
    av1_invalid_rd_stats(rd_cost);
}
unsafe extern "C-unwind" fn sb_qp_sweep_init_quantizers(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *const TileDataEnc,
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    rd_cost: *mut RD_STATS,
    mi_row: i32,
    mi_col: i32,
    delta_qp_ofs: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let sb_size: BLOCK_SIZE = (*(*cm).seq_params).sb_size;
    let tile_info: *const TileInfo = &(*tile_data).tile_info;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    let delta_q_info: *const DeltaQInfo = &raw mut (*cm).delta_q_info;
    if cfg!(debug_assertions) as i32 != 0 && (*delta_q_info).delta_q_present_flag == 0 {
        crate::platform::ferrisma_assert_fail(
            b"delta_q_info->delta_q_present_flag\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            741 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"sb_qp_sweep_init_quantizers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let delta_q_res: i32 = (*delta_q_info).delta_q_res;
    let sf: *const SPEED_FEATURES = &raw mut (*cpi).sf;
    let use_simple_motion_search: i32 = (((*sf).part_sf.simple_motion_search_split != 0
        || (*sf).part_sf.simple_motion_search_prune_rect != 0
        || (*sf).part_sf.simple_motion_search_early_term_none != 0
        || (*sf).part_sf.ml_early_term_after_part_split_level != 0)
        && frame_is_intra_only(cm) == 0) as i32;
    if use_simple_motion_search != 0 {
        av1_init_simple_motion_search_mvs_for_sb(cpi, tile_info, x, sms_tree, mi_row, mi_col);
    }
    let mut current_qindex: i32 = (*x).rdmult_cur_qindex + delta_qp_ofs;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    current_qindex =
        av1_adjust_q_from_delta_q_res(delta_q_res, (*xd).current_base_qindex, current_qindex);
    (*x).delta_qindex = current_qindex - (*cm).quant_params.base_qindex;
    av1_set_offsets(cpi, tile_info, x, mi_row, mi_col, sb_size);
    (**((*xd).mi).offset(0)).current_qindex = current_qindex;
    av1_init_plane_quantizers(cpi, x, (**((*xd).mi).offset(0)).segment_id() as i32, 0);
    (*td).deltaq_used |= ((*x).delta_qindex != 0) as i32;
    if (*cpi).oxcf.tool_cfg.enable_deltalf_mode {
        let delta_lf_res: i32 = (*delta_q_info).delta_lf_res;
        let lfmask: i32 = !(delta_lf_res - 1);
        let delta_lf_from_base: i32 = (*x).delta_qindex / 4 + delta_lf_res / 2 & lfmask;
        let delta_lf: i8 = clamp(delta_lf_from_base, -MAX_LOOP_FILTER, MAX_LOOP_FILTER) as i8;
        let frame_lf_count: i32 = if av1_num_planes(cm) > 1 {
            FRAME_LF_COUNT
        } else {
            FRAME_LF_COUNT - 2
        };
        let mib_size: i32 = (*(*cm).seq_params).mib_size;
        let mut j: i32 = 0;
        while j
            < (if mib_size < (*mi_params).mi_rows - mi_row {
                mib_size
            } else {
                (*mi_params).mi_rows - mi_row
            })
        {
            let mut k: i32 = 0;
            while k
                < (if mib_size < (*mi_params).mi_cols - mi_col {
                    mib_size
                } else {
                    (*mi_params).mi_cols - mi_col
                })
            {
                let grid_idx: i32 = get_mi_grid_idx(mi_params, mi_row + j, mi_col + k) as i32;
                (*((*mi_params).mi_alloc).offset(grid_idx as isize)).delta_lf_from_base = delta_lf;
                let mut lf_id: i32 = 0;
                while lf_id < frame_lf_count {
                    (*((*mi_params).mi_alloc).offset(grid_idx as isize)).delta_lf[lf_id as usize] =
                        delta_lf;
                    lf_id += 1;
                }
                k += 1;
            }
            j += 1;
        }
    }
    (*x).reuse_inter_pred = 0 != 0;
    (*x).txfm_search_params.mode_eval_type = DEFAULT_EVAL as i32;
    reset_mb_rd_record((*x).txfm_search_info.mb_rd_record);
    memset(
        &raw mut (*x).picked_ref_frames_mask as *mut [i32; 1024] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 1024]>() as usize,
    );
    av1_invalid_rd_stats(rd_cost);
}
unsafe extern "C-unwind" fn sb_qp_sweep(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    sb_org_stats: *mut SB_FIRST_PASS_STATS,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let mut rdc_winner: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut cur_rdc: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    av1_invalid_rd_stats(&raw mut rdc_winner);
    let mut best_qindex: i32 = (*td).mb.rdmult_delta_qindex;
    let start: i32 = if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32 {
        -20
    } else {
        -12
    };
    let end: i32 = if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32 {
        20
    } else {
        12
    };
    let step: i32 = (*cm).delta_q_info.delta_q_res;
    let mut sweep_qp_delta: i32 = start;
    while sweep_qp_delta <= end {
        sb_qp_sweep_init_quantizers(
            cpi,
            td,
            tile_data,
            sms_tree,
            &raw mut cur_rdc,
            mi_row,
            mi_col,
            sweep_qp_delta,
        );
        let alloc_mi_idx: i32 = get_alloc_mi_idx(&raw mut (*cm).mi_params, mi_row, mi_col) as i32;
        let backup_current_qindex: i32 =
            (*((*cm).mi_params.mi_alloc).offset(alloc_mi_idx as isize)).current_qindex;
        av1_reset_mbmi(&raw mut (*cm).mi_params, bsize, mi_row, mi_col);
        av1_restore_sb_state(sb_org_stats, cpi, td, tile_data, mi_row, mi_col);
        (*((*cm).mi_params.mi_alloc).offset(alloc_mi_idx as isize)).current_qindex =
            backup_current_qindex;
        (*td).pc_root = av1_alloc_pc_tree_node(bsize);
        if ((*td).pc_root).is_null() {
            aom_internal_error(
                (*x).e_mbd.error_info as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate PC_TREE\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        av1_rd_pick_partition(
            cpi,
            td,
            tile_data,
            tp,
            mi_row,
            mi_col,
            bsize,
            &raw mut cur_rdc,
            cur_rdc,
            (*td).pc_root,
            sms_tree,
            0 as *mut i64,
            SB_DRY_PASS as i32 as SB_MULTI_PASS_MODE,
            0 as *mut RD_RECT_PART_WIN_INFO,
        );
        if rdc_winner.rdcost > cur_rdc.rdcost
            || abs(sweep_qp_delta) < abs(best_qindex - (*x).rdmult_delta_qindex)
                && rdc_winner.rdcost == cur_rdc.rdcost
        {
            rdc_winner = cur_rdc;
            best_qindex = (*x).rdmult_delta_qindex + sweep_qp_delta;
        }
        sweep_qp_delta += step;
    }
    return best_qindex;
}
#[inline]
unsafe extern "C-unwind" fn encode_rd_sb(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    seg_skip: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let sf: *const SPEED_FEATURES = &raw mut (*cpi).sf;
    let tile_info: *const TileInfo = &raw mut (*tile_data).tile_info;
    let mi: *mut *mut MB_MODE_INFO = ((*cm).mi_params.mi_grid_base).offset(get_mi_grid_idx(
        &raw mut (*cm).mi_params,
        mi_row,
        mi_col,
    ) as isize);
    let sb_size: BLOCK_SIZE = (*(*cm).seq_params).sb_size;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut dummy_rate: i32 = 0;
    let mut dummy_dist: i64 = 0;
    let mut dummy_rdc: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let sms_root: *mut SIMPLE_MOTION_DATA_TREE = (*td).sms_root;
    init_encode_rd_sb(
        cpi,
        td,
        tile_data,
        sms_root,
        &raw mut dummy_rdc,
        mi_row,
        mi_col,
        1,
    );
    if (*sf).part_sf.partition_search_type as i32 == VAR_BASED_PARTITION as i32 {
        av1_set_offsets(cpi, tile_info, x, mi_row, mi_col, sb_size);
        av1_choose_var_based_partitioning(cpi, tile_info, td, x, mi_row, mi_col);
        (*td).pc_root = av1_alloc_pc_tree_node(sb_size);
        if ((*td).pc_root).is_null() {
            aom_internal_error(
                (*xd).error_info as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate PC_TREE\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        av1_rd_use_partition(
            cpi,
            td,
            tile_data,
            mi,
            tp,
            mi_row,
            mi_col,
            sb_size,
            &raw mut dummy_rate,
            &raw mut dummy_dist,
            1,
            (*td).pc_root,
        );
        av1_free_pc_tree_recursive(
            (*td).pc_root,
            num_planes,
            0,
            0,
            (*sf).part_sf.partition_search_type,
        );
        (*td).pc_root = 0 as *mut PC_TREE;
    } else if (*sf).part_sf.partition_search_type as i32 == FIXED_PARTITION as i32 || seg_skip != 0
    {
        av1_set_offsets(cpi, tile_info, x, mi_row, mi_col, sb_size);
        let bsize: BLOCK_SIZE = (if seg_skip != 0 {
            sb_size as i32
        } else {
            (*sf).part_sf.fixed_partition_size as i32
        }) as BLOCK_SIZE;
        av1_set_fixed_partitioning(cpi, tile_info, mi, mi_row, mi_col, bsize);
        (*td).pc_root = av1_alloc_pc_tree_node(sb_size);
        if ((*td).pc_root).is_null() {
            aom_internal_error(
                (*xd).error_info as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate PC_TREE\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        av1_rd_use_partition(
            cpi,
            td,
            tile_data,
            mi,
            tp,
            mi_row,
            mi_col,
            sb_size,
            &raw mut dummy_rate,
            &raw mut dummy_dist,
            1,
            (*td).pc_root,
        );
        av1_free_pc_tree_recursive(
            (*td).pc_root,
            num_planes,
            0,
            0,
            (*sf).part_sf.partition_search_type,
        );
        (*td).pc_root = 0 as *mut PC_TREE;
    } else {
        let sb_enc: *mut SuperBlockEnc = &raw mut (*x).sb_enc;
        av1_get_tpl_stats_sb(cpi, sb_size, mi_row, mi_col, sb_enc);
        av1_reset_simple_motion_tree_partition(sms_root, sb_size);
        set_max_min_partition_size(sb_enc, cpi, x, sf, sb_size, mi_row, mi_col);
        let num_passes: i32 = if (*cpi).oxcf.unit_test_cfg.sb_multipass_unit_test != 0 {
            2
        } else {
            1
        };
        if (*cpi).oxcf.sb_qp_sweep != 0
            && !(has_no_stats_stage(cpi) != 0
                && (*cpi).oxcf.mode as i32 == REALTIME as i32
                && (*cpi).oxcf.gf_cfg.lag_in_frames == 0)
            && (*cm).delta_q_info.delta_q_present_flag != 0
        {
            if cfg!(debug_assertions) as i32 != 0 && (*(*x).e_mbd.error_info).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"(x->e_mbd.error_info)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    948 as u32,
                    (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                        *b"encode_rd_sb\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*td).mb.sb_stats_cache =
                aom_malloc(::core::mem::size_of::<SB_FIRST_PASS_STATS>() as usize)
                    as *mut SB_FIRST_PASS_STATS as *mut SB_FIRST_PASS_STATS;
            if ((*td).mb.sb_stats_cache).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*x).e_mbd.error_info as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate td->mb.sb_stats_cache at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8
                            as *const core::ffi::c_char,
                        948,
                    );
                } else {
                    aom_internal_error(
                        (*x).e_mbd.error_info as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate td->mb.sb_stats_cache\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            av1_backup_sb_state(
                (*td).mb.sb_stats_cache as *mut SB_FIRST_PASS_STATS,
                cpi,
                td,
                tile_data,
                mi_row,
                mi_col,
            );
            if cfg!(debug_assertions) as i32 != 0
                && !((*x).rdmult_delta_qindex == (*x).delta_qindex)
            {
                crate::platform::ferrisma_assert_fail(
                    b"x->rdmult_delta_qindex == x->delta_qindex\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    951 as u32,
                    (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                        *b"encode_rd_sb\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let best_qp_diff: i32 = sb_qp_sweep(
                cpi,
                td,
                tile_data,
                tp,
                mi_row,
                mi_col,
                sb_size,
                sms_root,
                (*td).mb.sb_stats_cache as *mut SB_FIRST_PASS_STATS,
            ) as i32
                - (*x).rdmult_delta_qindex;
            sb_qp_sweep_init_quantizers(
                cpi,
                td,
                tile_data,
                sms_root,
                &raw mut dummy_rdc,
                mi_row,
                mi_col,
                best_qp_diff,
            );
            let alloc_mi_idx: i32 =
                get_alloc_mi_idx(&raw mut (*cm).mi_params, mi_row, mi_col) as i32;
            let backup_current_qindex: i32 =
                (*((*cm).mi_params.mi_alloc).offset(alloc_mi_idx as isize)).current_qindex;
            av1_reset_mbmi(&raw mut (*cm).mi_params, sb_size, mi_row, mi_col);
            av1_restore_sb_state((*td).mb.sb_stats_cache, cpi, td, tile_data, mi_row, mi_col);
            (*((*cm).mi_params.mi_alloc).offset(alloc_mi_idx as isize)).current_qindex =
                backup_current_qindex;
            aom_free((*td).mb.sb_stats_cache as *mut core::ffi::c_void);
            (*td).mb.sb_stats_cache = 0 as *mut SB_FIRST_PASS_STATS;
        }
        if num_passes == 1 {
            (*td).pc_root = av1_alloc_pc_tree_node(sb_size);
            if ((*td).pc_root).is_null() {
                aom_internal_error(
                    (*xd).error_info as *mut aom_internal_error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate PC_TREE\0" as *const u8 as *const core::ffi::c_char,
                );
            }
            av1_rd_pick_partition(
                cpi,
                td,
                tile_data,
                tp,
                mi_row,
                mi_col,
                sb_size,
                &raw mut dummy_rdc,
                dummy_rdc,
                (*td).pc_root,
                sms_root,
                0 as *mut i64,
                SB_SINGLE_PASS as i32 as SB_MULTI_PASS_MODE,
                0 as *mut RD_RECT_PART_WIN_INFO,
            );
        } else {
            if cfg!(debug_assertions) as i32 != 0 && (*(*x).e_mbd.error_info).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"(x->e_mbd.error_info)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1004 as u32,
                    (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                        *b"encode_rd_sb\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*td).mb.sb_fp_stats = aom_malloc(::core::mem::size_of::<SB_FIRST_PASS_STATS>() as usize)
                as *mut SB_FIRST_PASS_STATS
                as *mut SB_FIRST_PASS_STATS;
            if ((*td).mb.sb_fp_stats).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*x).e_mbd.error_info as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate td->mb.sb_fp_stats at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1004,
                    );
                } else {
                    aom_internal_error(
                        (*x).e_mbd.error_info as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate td->mb.sb_fp_stats\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            av1_backup_sb_state(
                (*td).mb.sb_fp_stats as *mut SB_FIRST_PASS_STATS,
                cpi,
                td,
                tile_data,
                mi_row,
                mi_col,
            );
            (*td).pc_root = av1_alloc_pc_tree_node(sb_size);
            if ((*td).pc_root).is_null() {
                aom_internal_error(
                    (*xd).error_info as *mut aom_internal_error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate PC_TREE\0" as *const u8 as *const core::ffi::c_char,
                );
            }
            av1_rd_pick_partition(
                cpi,
                td,
                tile_data,
                tp,
                mi_row,
                mi_col,
                sb_size,
                &raw mut dummy_rdc,
                dummy_rdc,
                (*td).pc_root,
                sms_root,
                0 as *mut i64,
                SB_DRY_PASS as i32 as SB_MULTI_PASS_MODE,
                0 as *mut RD_RECT_PART_WIN_INFO,
            );
            init_encode_rd_sb(
                cpi,
                td,
                tile_data,
                sms_root,
                &raw mut dummy_rdc,
                mi_row,
                mi_col,
                0,
            );
            av1_reset_mbmi(&raw mut (*cm).mi_params, sb_size, mi_row, mi_col);
            av1_reset_simple_motion_tree_partition(sms_root, sb_size);
            av1_restore_sb_state((*td).mb.sb_fp_stats, cpi, td, tile_data, mi_row, mi_col);
            (*td).pc_root = av1_alloc_pc_tree_node(sb_size);
            if ((*td).pc_root).is_null() {
                aom_internal_error(
                    (*xd).error_info as *mut aom_internal_error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate PC_TREE\0" as *const u8 as *const core::ffi::c_char,
                );
            }
            av1_rd_pick_partition(
                cpi,
                td,
                tile_data,
                tp,
                mi_row,
                mi_col,
                sb_size,
                &raw mut dummy_rdc,
                dummy_rdc,
                (*td).pc_root,
                sms_root,
                0 as *mut i64,
                SB_WET_PASS as i32 as SB_MULTI_PASS_MODE,
                0 as *mut RD_RECT_PART_WIN_INFO,
            );
            aom_free((*td).mb.sb_fp_stats as *mut core::ffi::c_void);
            (*td).mb.sb_fp_stats = 0 as *mut SB_FIRST_PASS_STATS;
        }
        (*sb_enc).tpl_data_count = 0;
    }
    if (*cpi).sf.inter_sf.inter_mode_rd_model_estimation == 1
        && (*cm).tiles.cols == 1
        && (*cm).tiles.rows == 1
    {
        av1_inter_mode_data_fit(tile_data, (*x).rdmult);
    }
}
#[inline]
unsafe extern "C-unwind" fn is_mode_coeff_dv_upd_freq_tile_or_off(cpi: *const AV1_COMP) -> i32 {
    let inter_sf: *const INTER_MODE_SPEED_FEATURES = &(*cpi).sf.inter_sf;
    return ((*inter_sf).coeff_cost_upd_level as u32 <= INTERNAL_COST_UPD_TILE as i32 as u32
        && (*inter_sf).mode_cost_upd_level as u32 <= INTERNAL_COST_UPD_TILE as i32 as u32
        && (*cpi).sf.intra_sf.dv_cost_upd_level as u32 <= INTERNAL_COST_UPD_TILE as i32 as u32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn delay_wait_for_top_right_sb(cpi: *const AV1_COMP) -> i32 {
    let mode: MODE = (*cpi).oxcf.mode;
    if mode as i32 == GOOD as i32 {
        return 0;
    }
    if mode as i32 == ALLINTRA as i32 {
        return is_mode_coeff_dv_upd_freq_tile_or_off(cpi);
    } else if mode as i32 == REALTIME as i32 {
        return (is_mode_coeff_dv_upd_freq_tile_or_off(cpi) != 0
            && (*cpi).sf.inter_sf.mv_cost_upd_level as u32 <= INTERNAL_COST_UPD_TILE as i32 as u32)
            as i32;
    } else {
        return 0;
    };
}
#[inline]
unsafe extern "C-unwind" fn get_sb_source_sad(
    cpi: *const AV1_COMP,
    mi_row: i32,
    mi_col: i32,
) -> u64 {
    if ((*cpi).src_sad_blk_64x64).is_null() {
        return u64::MAX as u64;
    }
    let cm: *const AV1_COMMON = &(*cpi).common;
    let blk_64x64_in_mis: i32 = if (*(*cm).seq_params).sb_size as i32 == BLOCK_128X128 as i32 {
        (*(*cm).seq_params).mib_size >> 1
    } else {
        (*(*cm).seq_params).mib_size
    };
    let num_blk_64x64_cols: i32 =
        ((*cm).mi_params.mi_cols + blk_64x64_in_mis - 1) / blk_64x64_in_mis;
    let num_blk_64x64_rows: i32 =
        ((*cm).mi_params.mi_rows + blk_64x64_in_mis - 1) / blk_64x64_in_mis;
    let blk_64x64_col_index: i32 = mi_col / blk_64x64_in_mis;
    let blk_64x64_row_index: i32 = mi_row / blk_64x64_in_mis;
    let mut curr_sb_sad: u64 = u64::MAX as u64;
    if blk_64x64_row_index >= num_blk_64x64_rows - 1
        || blk_64x64_col_index >= num_blk_64x64_cols - 1
    {
        return curr_sb_sad;
    }
    let src_sad_blk_64x64_data: *const u64 = &raw mut *((*cpi).src_sad_blk_64x64)
        .offset((blk_64x64_col_index + blk_64x64_row_index * num_blk_64x64_cols) as isize)
        as *mut u64;
    if (*(*cm).seq_params).sb_size as i32 == BLOCK_128X128 as i32 {
        curr_sb_sad = (*src_sad_blk_64x64_data.offset(0))
            .wrapping_add(*src_sad_blk_64x64_data.offset(1))
            .wrapping_add(*src_sad_blk_64x64_data.offset(num_blk_64x64_cols as isize))
            .wrapping_add(*src_sad_blk_64x64_data.offset((num_blk_64x64_cols + 1) as isize));
    } else if (*(*cm).seq_params).sb_size as i32 == BLOCK_64X64 as i32 {
        curr_sb_sad = *src_sad_blk_64x64_data.offset(0);
    }
    return curr_sb_sad;
}
#[inline]
unsafe extern "C-unwind" fn is_calc_src_content_needed(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
) -> bool {
    if (*cpi).svc.spatial_layer_id < (*cpi).svc.number_spatial_layers - 1 {
        return 1 != 0;
    }
    let curr_sb_sad: u64 = get_sb_source_sad(cpi, mi_row, mi_col) as u64;
    if curr_sb_sad == u64::MAX as u64 {
        return 1 != 0;
    }
    if curr_sb_sad == 0 as u64 {
        (*x).content_state_sb.source_sad_nonrd = kZeroSad;
        return 0 != 0;
    }
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mut do_calc_src_content: bool = 1 != 0;
    if (*cpi).oxcf.speed < 9 {
        return do_calc_src_content;
    }
    if (if (*cm).width < (*cm).height {
        (*cm).width
    } else {
        (*cm).height
    }) < 360
    {
        let avg_64x64_blk_sad: u64 = if (*(*cm).seq_params).sb_size as i32 == BLOCK_128X128 as i32 {
            curr_sb_sad.wrapping_add(2 as u64) >> 2
        } else {
            curr_sb_sad
        };
        let mut thresh_low: u64 = 15000 as u64;
        let mut thresh_high: u64 = 40000 as u64;
        if (*cpi).sf.rt_sf.increase_source_sad_thresh != 0 {
            thresh_low = thresh_low << 1;
            thresh_high = thresh_high << 1;
        }
        if avg_64x64_blk_sad > thresh_low && avg_64x64_blk_sad < thresh_high {
            do_calc_src_content = 0 != 0;
            (*x).content_state_sb.source_sad_nonrd = kMedSad;
        }
    }
    return do_calc_src_content;
}
#[inline]
unsafe extern "C-unwind" fn grade_source_content_sb(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    tile_data: *mut TileDataEnc,
    mi_row: i32,
    mi_col: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*(*cpi).ppi).use_svc != 0
            && (*((*cpi).svc.layer_context).offset((*cpi).svc.temporal_layer_id as isize))
                .is_key_frame
                != 0
    {
        if cfg!(debug_assertions) as i32 != 0
            && !((*x).content_state_sb.source_sad_nonrd as u32 == kMedSad as i32 as u32)
        {
            crate::platform::ferrisma_assert_fail(
                b"x->content_state_sb.source_sad_nonrd == kMedSad\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                1184 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"grade_source_content_sb\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !((*x).content_state_sb.source_sad_rd as u32 == kMedSad as i32 as u32)
        {
            crate::platform::ferrisma_assert_fail(
                b"x->content_state_sb.source_sad_rd == kMedSad\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                1185 as u32,
                (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                    *b"grade_source_content_sb\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        return;
    }
    let mut calc_src_content: bool = 0 != 0;
    if (*cpi).sf.rt_sf.source_metrics_sb_nonrd != 0 {
        if (*cpi).sf.rt_sf.check_scene_detection == 0 || (*cpi).rc.frame_source_sad > 0 as u64 {
            calc_src_content = is_calc_src_content_needed(cpi, x, mi_row, mi_col);
        } else {
            (*x).content_state_sb.source_sad_nonrd = kZeroSad;
        }
    } else if (*cpi).sf.rt_sf.var_part_based_on_qidx >= 1 && (*cm).width * (*cm).height <= 352 * 288
    {
        if (*cpi).rc.frame_source_sad > 0 as u64 {
            calc_src_content = 1 != 0;
        } else {
            (*x).content_state_sb.source_sad_rd = kZeroSad;
        }
    }
    if calc_src_content {
        av1_source_content_sb(cpi, x, tile_data, mi_row, mi_col);
    }
}
#[inline]
unsafe extern "C-unwind" fn encode_sb_row(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    mi_row: i32,
    tp: *mut *mut TokenExtra,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let tile_info: *const TileInfo = &raw mut (*tile_data).tile_info;
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let enc_row_mt: *mut AV1EncRowMultiThreadInfo = &raw mut (*mt_info).enc_row_mt;
    let row_mt_sync: *mut AV1EncRowMultiThreadSync = &raw mut (*tile_data).row_mt_sync;
    let row_mt_enabled: bool = (*mt_info).row_mt_enabled;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let sb_cols_in_tile: i32 = av1_get_sb_cols_in_tile(cm, tile_info) as i32;
    let sb_size: BLOCK_SIZE = (*(*cm).seq_params).sb_size;
    let mib_size: i32 = (*(*cm).seq_params).mib_size;
    let mib_size_log2: i32 = (*(*cm).seq_params).mib_size_log2;
    let sb_row: i32 = mi_row - (*tile_info).mi_row_start >> mib_size_log2;
    let use_nonrd_mode: i32 = (*cpi).sf.rt_sf.use_nonrd_pick_mode;
    av1_zero_left_context(xd);
    if mi_row == (*tile_info).mi_row_start || row_mt_enabled as i32 != 0 {
        if (*cpi).cb_delta_rdmult_enabled != 0 {
            (*xd).current_base_qindex = (*cm).quant_params.base_qindex;
        }
        if (*cm).delta_q_info.delta_lf_present_flag != 0 {
            av1_reset_loop_filter_delta(xd, av1_num_planes(cm));
        }
    }
    reset_thresh_freq_fact(x);
    let mut mi_col: i32 = (*tile_info).mi_col_start;
    let mut sb_col_in_tile: i32 = 0;
    while mi_col < (*tile_info).mi_col_end {
        ((*enc_row_mt).sync_read_ptr).expect("non-null function pointer")(
            row_mt_sync,
            sb_row,
            sb_col_in_tile - delay_wait_for_top_right_sb(cpi),
        );
        if row_mt_enabled {
            crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*enc_row_mt).mutex_));
            let row_mt_exit: bool = (*enc_row_mt).row_mt_exit;
            crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*enc_row_mt).mutex_));
            if row_mt_exit {
                return;
            }
        }
        let update_cdf: i32 =
            ((*tile_data).allow_update_cdf as i32 != 0 && row_mt_enabled as i32 != 0) as i32;
        if update_cdf != 0 && (*tile_info).mi_row_start != mi_row {
            if (*tile_info).mi_col_start == mi_col {
                *(*xd).tile_ctx = *(*x).row_ctx;
            } else {
                let wt_left: i32 = AVG_CDF_WEIGHT_LEFT;
                let wt_tr: i32 = AVG_CDF_WEIGHT_TOP_RIGHT;
                if (*tile_info).mi_col_end > mi_col + mib_size {
                    av1_avg_cdf_symbols(
                        (*xd).tile_ctx,
                        ((*x).row_ctx).offset(sb_col_in_tile as isize),
                        wt_left,
                        wt_tr,
                    );
                } else {
                    av1_avg_cdf_symbols(
                        (*xd).tile_ctx,
                        ((*x).row_ctx)
                            .offset(sb_col_in_tile as isize)
                            .offset(-(1 as isize)),
                        wt_left,
                        wt_tr,
                    );
                }
            }
        }
        av1_set_cost_upd_freq(cpi, td, tile_info, mi_row, mi_col);
        memset(
            &raw mut (*x).color_sensitivity_sb as *mut [u8; 2] as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<[u8; 2]>() as usize,
        );
        memset(
            &raw mut (*x).color_sensitivity_sb_g as *mut [u8; 2] as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<[u8; 2]>() as usize,
        );
        memset(
            &raw mut (*x).color_sensitivity_sb_alt as *mut [u8; 2] as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<[u8; 2]>() as usize,
        );
        memset(
            &raw mut (*x).color_sensitivity as *mut [u8; 2] as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<[u8; 2]>() as usize,
        );
        (*x).content_state_sb.source_sad_nonrd = kMedSad;
        (*x).content_state_sb.source_sad_rd = kMedSad;
        (*x).content_state_sb.lighting_change = 0;
        (*x).content_state_sb.low_sumdiff = 0;
        (*x).force_zeromv_skip_for_sb = 0;
        (*x).sb_me_block = 0;
        (*x).sb_me_partition = 0;
        (*x).sb_me_mv.as_int = 0 as u32;
        (*x).sb_force_fixed_part = 1;
        (*x).color_palette_thresh = 64;
        (*x).force_color_check_block_level = 0;
        (*x).nonrd_prune_ref_frame_search = (*cpi).sf.rt_sf.nonrd_prune_ref_frame_search;
        if (*cpi).oxcf.mode as i32 == ALLINTRA as i32 {
            (*x).intra_sb_rdmult_modifier = 128;
        }
        (*xd).cur_frame_force_integer_mv = (*cm).features.cur_frame_force_integer_mv as i32;
        (*x).source_variance = u32::MAX;
        (*td).mb.cb_coef_buff = av1_get_cb_coeff_buffer(cpi, mi_row, mi_col);
        let seg: *const segmentation = &raw mut (*cm).seg;
        let mut seg_skip: i32 = 0;
        if (*seg).enabled != 0 {
            let map: *const u8 = if (*seg).update_map as i32 != 0 {
                (*cpi).enc_seg.map
            } else {
                (*cm).last_frame_seg_map
            };
            let segment_id: u8 = (if !map.is_null() {
                get_segment_id(&raw mut (*cm).mi_params, map, sb_size, mi_row, mi_col) as i32
            } else {
                0
            }) as u8;
            seg_skip = segfeature_active(seg, segment_id, SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES);
        }
        produce_gradients_for_sb(cpi, x, sb_size, mi_row, mi_col);
        init_src_var_info_of_4x4_sub_blocks(cpi, (*x).src_var_info_of_4x4_sub_blocks, sb_size);
        if seg_skip == 0 {
            grade_source_content_sb(cpi, x, tile_data, mi_row, mi_col);
        }
        if use_nonrd_mode != 0 {
            encode_nonrd_sb(cpi, td, tile_data, tp, mi_row, mi_col, seg_skip);
        } else {
            encode_rd_sb(cpi, td, tile_data, tp, mi_row, mi_col, seg_skip);
        }
        if update_cdf != 0 && (*tile_info).mi_row_end > mi_row + mib_size {
            if sb_cols_in_tile == 1 {
                *((*x).row_ctx).offset(0) = *(*xd).tile_ctx;
            } else if sb_col_in_tile >= 1 {
                *((*x).row_ctx).offset((sb_col_in_tile - 1) as isize) = *(*xd).tile_ctx;
            }
        }
        ((*enc_row_mt).sync_write_ptr).expect("non-null function pointer")(
            row_mt_sync,
            sb_row,
            sb_col_in_tile,
            sb_cols_in_tile,
        );
        mi_col += mib_size;
        sb_col_in_tile += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn init_encode_frame_mb_context(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let x: *mut MACROBLOCK = &raw mut (*cpi).td.mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    av1_setup_src_planes(
        x,
        (*cpi).source,
        0,
        0,
        num_planes,
        (*(*cm).seq_params).sb_size,
    );
    av1_setup_block_planes(
        xd,
        (*(*cm).seq_params).subsampling_x,
        (*(*cm).seq_params).subsampling_y,
        num_planes,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_alloc_tile_data")]
pub unsafe extern "C-unwind" fn av1_alloc_tile_data(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    av1_row_mt_mem_dealloc(cpi);
    aom_free((*cpi).tile_data as *mut core::ffi::c_void);
    (*cpi).allocated_tiles = 0;
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            1388 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"av1_alloc_tile_data\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*cpi).tile_data = aom_memalign(
        32 as usize,
        ((tile_cols * tile_rows) as usize)
            .wrapping_mul(::core::mem::size_of::<TileDataEnc>() as usize),
    ) as *mut TileDataEnc;
    if ((*cpi).tile_data).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cpi->tile_data at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8
                    as *const core::ffi::c_char,
                1388,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cpi->tile_data\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    (*cpi).allocated_tiles = tile_cols * tile_rows;
    let mut tile_row: i32 = 0;
    while tile_row < tile_rows {
        let mut tile_col: i32 = 0;
        while tile_col < tile_cols {
            let tile_index: i32 = tile_row * tile_cols + tile_col;
            let this_tile: *mut TileDataEnc =
                &raw mut *((*cpi).tile_data).offset(tile_index as isize) as *mut TileDataEnc;
            memset(
                &raw mut (*this_tile).row_mt_sync as *mut AV1EncRowMultiThreadSync
                    as *mut core::ffi::c_void,
                0,
                ::core::mem::size_of::<AV1EncRowMultiThreadSync>() as usize,
            );
            (*this_tile).row_ctx = 0 as *mut FRAME_CONTEXT;
            tile_col += 1;
        }
        tile_row += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_init_tile_data")]
pub unsafe extern "C-unwind" fn av1_init_tile_data(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    let mut tile_col: i32 = 0;
    let mut tile_row: i32 = 0;
    let token_info: *mut TokenInfo = &raw mut (*cpi).token_info;
    let mut pre_tok: *mut TokenExtra = (*token_info).tile_tok[0][0];
    let mut tplist: *mut TokenList = (*token_info).tplist[0][0];
    let mut tile_tok: u32 = 0 as u32;
    let mut tplist_count: i32 = 0;
    if is_stat_generation_stage(cpi) == 0 && (*cm).features.allow_screen_content_tools as i32 != 0 {
        let tokens_required: u32 = get_token_alloc(
            (*cm).mi_params.mb_rows,
            (*cm).mi_params.mb_cols,
            MAX_SB_SIZE_LOG2,
            num_planes,
        );
        let realloc_tokens: bool = tokens_required > (*token_info).tokens_allocated;
        if realloc_tokens {
            free_token_info(token_info);
            alloc_token_info(cm, token_info, tokens_required);
            pre_tok = (*token_info).tile_tok[0][0];
            tplist = (*token_info).tplist[0][0];
        }
    }
    tile_row = 0;
    while tile_row < tile_rows {
        tile_col = 0;
        while tile_col < tile_cols {
            let tile_data: *mut TileDataEnc = &raw mut *((*cpi).tile_data)
                .offset((tile_row * tile_cols + tile_col) as isize)
                as *mut TileDataEnc;
            let tile_info: *mut TileInfo = &raw mut (*tile_data).tile_info;
            av1_tile_init(tile_info, cm, tile_row, tile_col);
            (*tile_data).firstpass_top_mv = kZeroMv;
            (*tile_data).abs_sum_level = 0 as u64;
            if is_token_info_allocated(token_info) {
                (*token_info).tile_tok[tile_row as usize][tile_col as usize] =
                    pre_tok.offset(tile_tok as isize);
                pre_tok = (*token_info).tile_tok[tile_row as usize][tile_col as usize];
                tile_tok = allocated_tokens(
                    tile_info,
                    (*(*cm).seq_params).mib_size_log2 + MI_SIZE_LOG2,
                    num_planes,
                );
                (*token_info).tplist[tile_row as usize][tile_col as usize] =
                    tplist.offset(tplist_count as isize);
                tplist = (*token_info).tplist[tile_row as usize][tile_col as usize];
                tplist_count = av1_get_sb_rows_in_tile(cm, tile_info);
            }
            (*tile_data).allow_update_cdf = ((*cm).tiles.large_scale == 0) as i32 as u8;
            (*tile_data).allow_update_cdf = ((*tile_data).allow_update_cdf as i32 != 0
                && !(*cm).features.disable_cdf_update
                && delay_wait_for_top_right_sb(cpi) == 0)
                as i32 as u8;
            (*tile_data).tctx = *(*cm).fc;
            tile_col += 1;
        }
        tile_row += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn get_token_start(
    cpi: *mut AV1_COMP,
    tile_info: *const TileInfo,
    tile_row: i32,
    tile_col: i32,
    mi_row: i32,
    tp: *mut *mut TokenExtra,
) {
    let token_info: *const TokenInfo = &raw mut (*cpi).token_info;
    if !is_token_info_allocated(token_info) {
        return;
    }
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let tplist: *mut TokenList = (*cpi).token_info.tplist[tile_row as usize][tile_col as usize];
    let sb_row_in_tile: i32 =
        mi_row - (*tile_info).mi_row_start >> (*(*cm).seq_params).mib_size_log2;
    get_start_tok(
        cpi,
        tile_row,
        tile_col,
        mi_row,
        tp,
        (*(*cm).seq_params).mib_size_log2 + MI_SIZE_LOG2,
        num_planes,
    );
    if cfg!(debug_assertions) as i32 != 0 && tplist.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"tplist != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            1476 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"get_token_start\0"))
                .as_ptr(),
        );
    } else {
    };
    let fresh2 = &raw mut (*tplist.offset(sb_row_in_tile as isize)).start;
    *fresh2 = *tp;
}
#[inline]
unsafe extern "C-unwind" fn populate_token_count(
    cpi: *mut AV1_COMP,
    tile_info: *const TileInfo,
    tile_row: i32,
    tile_col: i32,
    mi_row: i32,
    tok: *mut TokenExtra,
) {
    let token_info: *const TokenInfo = &raw mut (*cpi).token_info;
    if !is_token_info_allocated(token_info) {
        return;
    }
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let tplist: *mut TokenList = (*token_info).tplist[tile_row as usize][tile_col as usize];
    let sb_row_in_tile: i32 =
        mi_row - (*tile_info).mi_row_start >> (*(*cm).seq_params).mib_size_log2;
    let tile_mb_cols: i32 = (*tile_info).mi_col_end - (*tile_info).mi_col_start + 2 >> 2;
    let num_mb_rows_in_sb: i32 = (1 << (*(*cm).seq_params).mib_size_log2 + MI_SIZE_LOG2) + 8 >> 4;
    (*tplist.offset(sb_row_in_tile as isize)).count = tok
        .offset_from((*tplist.offset(sb_row_in_tile as isize)).start)
        as core::ffi::c_long as u32;
    if cfg!(debug_assertions) as i32 != 0
        && !(tok.offset_from((*tplist.offset(sb_row_in_tile as isize)).start) as core::ffi::c_long
            as u32
            <= get_token_alloc(
                num_mb_rows_in_sb,
                tile_mb_cols,
                (*(*cm).seq_params).mib_size_log2 + 2,
                num_planes,
            ))
    {
        crate::platform::ferrisma_assert_fail(
            b"(unsigned int)(tok - tplist[sb_row_in_tile].start) <= get_token_alloc(num_mb_rows_in_sb, tile_mb_cols, cm->seq_params->mib_size_log2 + MI_SIZE_LOG2, num_planes)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8
                as *const core::ffi::c_char,
            1503 as u32,
            (::core::mem::transmute::<
                [u8; 21],
                [core::ffi::c_char; 21],
            >(*b"populate_token_count\0"))
                .as_ptr(),
        );
    } else {
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_encode_sb_row")]
pub unsafe extern "C-unwind" fn av1_encode_sb_row(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_row: i32,
    tile_col: i32,
    mi_row: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let tile_cols: i32 = (*cm).tiles.cols;
    let this_tile: *mut TileDataEnc = &raw mut *((*cpi).tile_data)
        .offset((tile_row * tile_cols + tile_col) as isize)
        as *mut TileDataEnc;
    let tile_info: *const TileInfo = &raw mut (*this_tile).tile_info;
    let mut tok: *mut TokenExtra = 0 as *mut TokenExtra;
    get_token_start(cpi, tile_info, tile_row, tile_col, mi_row, &raw mut tok);
    encode_sb_row(cpi, td, this_tile, mi_row, &raw mut tok);
    populate_token_count(cpi, tile_info, tile_row, tile_col, mi_row, tok);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_encode_tile")]
pub unsafe extern "C-unwind" fn av1_encode_tile(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_row: i32,
    tile_col: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let this_tile: *mut TileDataEnc = &raw mut *((*cpi).tile_data)
        .offset((tile_row * (*cm).tiles.cols + tile_col) as isize)
        as *mut TileDataEnc;
    let tile_info: *const TileInfo = &raw mut (*this_tile).tile_info;
    if (*cpi).sf.rt_sf.use_nonrd_pick_mode == 0 {
        av1_inter_mode_data_init(this_tile as *mut TileDataEnc);
    }
    av1_zero_above_context(
        cm,
        &raw mut (*td).mb.e_mbd,
        (*tile_info).mi_col_start,
        (*tile_info).mi_col_end,
        tile_row,
    );
    av1_init_above_context(
        &raw mut (*cm).above_contexts,
        av1_num_planes(cm),
        tile_row,
        &raw mut (*td).mb.e_mbd,
    );
    if (*cpi).oxcf.intra_mode_cfg.enable_cfl_intra {
        cfl_init(&raw mut (*td).mb.e_mbd.cfl, (*cm).seq_params);
    }
    if !((*td).mb.txfm_search_info.mb_rd_record).is_null() {
        av1_crc32c_calculator_init(
            &raw mut (*(*td).mb.txfm_search_info.mb_rd_record).crc_calculator,
        );
    }
    let mut mi_row: i32 = (*tile_info).mi_row_start;
    while mi_row < (*tile_info).mi_row_end {
        av1_encode_sb_row(cpi, td, tile_row, tile_col, mi_row);
        mi_row += (*(*cm).seq_params).mib_size;
    }
    (*this_tile).abs_sum_level = (*td).abs_sum_level;
}
#[inline]
unsafe extern "C-unwind" fn encode_tiles(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    let mut tile_col: i32 = 0;
    let mut tile_row: i32 = 0;
    let mb: *mut MACROBLOCK = &raw mut (*cpi).td.mb;
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*cpi).tile_data).is_null() || (*cpi).allocated_tiles == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->tile_data == NULL, cpi->allocated_tiles == 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            1577 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"encode_tiles\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*cpi).allocated_tiles != tile_cols * tile_rows {
        av1_alloc_tile_data(cpi);
    }
    av1_init_tile_data(cpi);
    av1_alloc_mb_data(cpi, mb as *mut macroblock);
    tile_row = 0;
    while tile_row < tile_rows {
        tile_col = 0;
        while tile_col < tile_cols {
            let this_tile: *mut TileDataEnc = &raw mut *((*cpi).tile_data)
                .offset((tile_row * (*cm).tiles.cols + tile_col) as isize)
                as *mut TileDataEnc;
            (*cpi).td.intrabc_used = 0;
            (*cpi).td.deltaq_used = 0;
            (*cpi).td.abs_sum_level = 0 as u64;
            (*cpi).td.rd_counts.seg_tmp_pred_cost[0] = 0 as u64;
            (*cpi).td.rd_counts.seg_tmp_pred_cost[1] = 0 as u64;
            (*cpi).td.mb.e_mbd.tile_ctx = &raw mut (*this_tile).tctx;
            (*cpi).td.mb.tile_pb_ctx = &raw mut (*this_tile).tctx;
            av1_init_rtc_counters(&raw mut (*cpi).td.mb);
            (*cpi).td.mb.palette_pixels = 0;
            av1_encode_tile(cpi, &raw mut (*cpi).td, tile_row, tile_col);
            if frame_is_intra_only(&raw mut (*cpi).common) == 0 {
                av1_accumulate_rtc_counters(cpi, &raw mut (*cpi).td.mb);
            }
            (*cpi).palette_pixel_num += (*cpi).td.mb.palette_pixels;
            (*cpi).intrabc_used |= (*cpi).td.intrabc_used;
            (*cpi).deltaq_used |= (*cpi).td.deltaq_used;
            tile_col += 1;
        }
        tile_row += 1;
    }
    av1_dealloc_mb_data(mb as *mut macroblock, av1_num_planes(cm));
}
#[inline]
unsafe extern "C-unwind" fn set_rel_frame_dist(
    cm: *const AV1_COMMON,
    ref_frame_dist_info: *mut RefFrameDistanceInfo,
    ref_frame_flags: i32,
) {
    let mut ref_frame: MV_REFERENCE_FRAME = 0;
    let mut min_past_dist: i32 = i32::MAX;
    let mut min_future_dist: i32 = i32::MAX;
    (*ref_frame_dist_info).nearest_past_ref = NONE_FRAME as i32 as i8;
    (*ref_frame_dist_info).nearest_future_ref = NONE_FRAME as i32 as i8;
    ref_frame = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
    while ref_frame as i32 <= ALTREF_FRAME as i32 {
        (*ref_frame_dist_info).ref_relative_dist[(ref_frame as i32 - LAST_FRAME as i32) as usize] =
            0;
        if ref_frame_flags & av1_ref_frame_flag_list[ref_frame as usize] as i32 != 0 {
            let dist: i32 = av1_encoder_get_relative_dist(
                (*(*cm).cur_frame).ref_display_order_hint
                    [(ref_frame as i32 - LAST_FRAME as i32) as usize] as i32,
                (*cm).current_frame.display_order_hint as i32,
            );
            (*ref_frame_dist_info).ref_relative_dist
                [(ref_frame as i32 - LAST_FRAME as i32) as usize] = dist;
            if abs(dist) < min_past_dist && dist < 0 {
                (*ref_frame_dist_info).nearest_past_ref = ref_frame as i8;
                min_past_dist = abs(dist);
            }
            if dist < min_future_dist && dist > 0 {
                (*ref_frame_dist_info).nearest_future_ref = ref_frame as i8;
                min_future_dist = dist;
            }
        }
        ref_frame += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn refs_are_one_sided(cm: *const AV1_COMMON) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && frame_is_intra_only(cm) != 0 {
        crate::platform::ferrisma_assert_fail(
            b"!frame_is_intra_only(cm)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            1638 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"refs_are_one_sided\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut one_sided_refs: i32 = 1;
    let cur_display_order_hint: i32 = (*cm).current_frame.display_order_hint as i32;
    let mut ref_0: i32 = LAST_FRAME as i32;
    while ref_0 <= ALTREF_FRAME as i32 {
        let buf: *const RefCntBuffer = get_ref_frame_buf(cm, ref_0 as MV_REFERENCE_FRAME);
        if !buf.is_null() {
            if av1_encoder_get_relative_dist(
                (*buf).display_order_hint as i32,
                cur_display_order_hint,
            ) > 0
            {
                one_sided_refs = 0;
                break;
            }
        }
        ref_0 += 1;
    }
    return one_sided_refs;
}
#[inline]
unsafe extern "C-unwind" fn get_skip_mode_ref_offsets(
    cm: *const AV1_COMMON,
    ref_order_hint: *mut i32,
) {
    let skip_mode_info: *const SkipModeInfo = &(*cm).current_frame.skip_mode_info;
    let fresh3 = &raw mut *ref_order_hint.offset(1);
    *fresh3 = 0;
    *ref_order_hint.offset(0) = *fresh3;
    if (*skip_mode_info).skip_mode_allowed == 0 {
        return;
    }
    let buf_0: *const RefCntBuffer = get_ref_frame_buf(
        cm,
        (LAST_FRAME as i32 + (*skip_mode_info).ref_frame_idx_0) as MV_REFERENCE_FRAME,
    );
    let buf_1: *const RefCntBuffer = get_ref_frame_buf(
        cm,
        (LAST_FRAME as i32 + (*skip_mode_info).ref_frame_idx_1) as MV_REFERENCE_FRAME,
    );
    if cfg!(debug_assertions) as i32 != 0 && !(!buf_0.is_null() && !buf_1.is_null()) {
        crate::platform::ferrisma_assert_fail(
            b"buf_0 != NULL && buf_1 != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            1664 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"get_skip_mode_ref_offsets\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    *ref_order_hint.offset(0) = (*buf_0).order_hint as i32;
    *ref_order_hint.offset(1) = (*buf_1).order_hint as i32;
}
unsafe extern "C-unwind" fn check_skip_mode_enabled(cpi: *mut AV1_COMP) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    av1_setup_skip_mode_allowed(cm);
    if (*cm).current_frame.skip_mode_info.skip_mode_allowed == 0 {
        return 0;
    }
    let cur_offset: i32 = (*cm).current_frame.order_hint as i32;
    let mut ref_offset: [i32; 2] = [0; 2];
    get_skip_mode_ref_offsets(cm, ref_offset.as_mut_ptr());
    let cur_to_ref0: i32 = get_relative_dist(
        &raw mut (*(*cm).seq_params).order_hint_info,
        cur_offset,
        ref_offset[0],
    ) as i32;
    let cur_to_ref1: i32 = abs(get_relative_dist(
        &raw mut (*(*cm).seq_params).order_hint_info,
        cur_offset,
        ref_offset[1],
    )) as i32;
    if abs(cur_to_ref0 - cur_to_ref1) > 1 {
        return 0;
    }
    if (*cpi).all_one_sided_refs != 0 && (*cpi).oxcf.gf_cfg.lag_in_frames > 0 {
        return 0;
    }
    let ref_frame: [i32; 2] = [
        (*cm).current_frame.skip_mode_info.ref_frame_idx_0 + LAST_FRAME as i32,
        (*cm).current_frame.skip_mode_info.ref_frame_idx_1 + LAST_FRAME as i32,
    ];
    if (*cpi).ref_frame_flags & av1_ref_frame_flag_list[ref_frame[0] as usize] as i32 == 0
        || (*cpi).ref_frame_flags & av1_ref_frame_flag_list[ref_frame[1] as usize] as i32 == 0
    {
        return 0;
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn set_default_interp_skip_flags(
    cm: *const AV1_COMMON,
    interp_search_flags: *mut InterpSearchFlags,
) {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    (*interp_search_flags).default_interp_skip_flags = if num_planes == 1 {
        INTERP_SKIP_LUMA_EVAL_CHROMA as i32
    } else {
        INTERP_SKIP_LUMA_SKIP_CHROMA as i32
    };
}
unsafe extern "C-unwind" fn compare_score_data_asc(
    a: *const core::ffi::c_void,
    b: *const core::ffi::c_void,
) -> i32 {
    let ra: *const RefScoreData = a as *const RefScoreData;
    let rb: *const RefScoreData = b as *const RefScoreData;
    let score_diff: i32 = (*ra).score - (*rb).score;
    if score_diff != 0 {
        return score_diff;
    }
    return (*ra).index - (*rb).index;
}
#[inline]
unsafe extern "C-unwind" fn setup_keep_ref_frame_mask(cpi: *mut AV1_COMP) {
    let prune_single_ref: i32 = (*cpi).sf.inter_sf.prune_single_ref;
    let prune_comp_ref_frames: i32 = (*cpi).sf.inter_sf.prune_comp_ref_frames;
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    (*cpi).keep_single_ref_frame_mask = 0;
    (*cpi).keep_comp_ref_frame_mask = 0;
    if frame_is_intra_only(cm) != 0 {
        return;
    }
    let mut ref_score_data: [RefScoreData; 7] = [RefScoreData { score: 0, index: 0 }; 7];
    let mut i: i32 = 0;
    while i < INTER_REFS_PER_FRAME as i32 {
        ref_score_data[i as usize].score = i32::MAX;
        ref_score_data[i as usize].index = i;
        i += 1;
    }
    let mut ref_frame: MV_REFERENCE_FRAME = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
    while ref_frame as i32 <= ALTREF_FRAME as i32 {
        if (*cpi).ref_frame_flags & av1_ref_frame_flag_list[ref_frame as usize] as i32 != 0 {
            let ref_frame_dist_info: *const RefFrameDistanceInfo =
                &raw mut (*cpi).ref_frame_dist_info;
            let buf: *const RefCntBuffer = get_ref_frame_buf(cm, ref_frame);
            ref_score_data[(ref_frame as i32 - LAST_FRAME as i32) as usize].score =
                abs((*ref_frame_dist_info).ref_relative_dist
                    [(ref_frame as i32 - LAST_FRAME as i32) as usize])
                    + (*buf).base_qindex;
        }
        ref_frame += 1;
    }
    qsort(
        ref_score_data.as_mut_ptr() as *mut core::ffi::c_void,
        INTER_REFS_PER_FRAME as i32 as usize,
        ::core::mem::size_of::<RefScoreData>() as usize,
        Some(compare_score_data_asc),
    );
    static num_single_ref_to_keep_lookup: [i32; 5] = [INTER_REFS_PER_FRAME as i32, 5, 3, 0, 0];
    if cfg!(debug_assertions) as i32 != 0 && !(prune_single_ref >= 0 && prune_single_ref <= 4) {
        crate::platform::ferrisma_assert_fail(
            b"prune_single_ref >= 0 && prune_single_ref <= 4\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            1774 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"setup_keep_ref_frame_mask\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let num_single_ref_to_keep: i32 = num_single_ref_to_keep_lookup[prune_single_ref as usize];
    let mut i_0: i32 = 0;
    while i_0 < num_single_ref_to_keep {
        let idx: i32 = ref_score_data[i_0 as usize].index;
        (*cpi).keep_single_ref_frame_mask |= 1 << idx;
        i_0 += 1;
    }
    static num_comp_ref_to_keep_lookup: [i32; 4] = [INTER_REFS_PER_FRAME as i32, 3, 0, 0];
    if cfg!(debug_assertions) as i32 != 0
        && !(prune_comp_ref_frames >= 0 && prune_comp_ref_frames <= 3)
    {
        crate::platform::ferrisma_assert_fail(
            b"prune_comp_ref_frames >= 0 && prune_comp_ref_frames <= 3\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            1794 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"setup_keep_ref_frame_mask\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let num_comp_ref_to_keep: i32 = num_comp_ref_to_keep_lookup[prune_comp_ref_frames as usize];
    let mut i_1: i32 = 0;
    while i_1 < num_comp_ref_to_keep {
        let idx_0: i32 = ref_score_data[i_1 as usize].index;
        (*cpi).keep_comp_ref_frame_mask |= 1 << idx_0;
        i_1 += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn setup_prune_ref_frame_mask(cpi: *mut AV1_COMP) {
    if (!(*cpi).oxcf.ref_frm_cfg.enable_onesided_comp
        || (*cpi).sf.inter_sf.disable_onesided_comp != 0)
        && (*cpi).all_one_sided_refs != 0
    {
        (*cpi).prune_ref_frame_mask = (1
            << REF_FRAMES as i32
                + (FWD_REFS as i32 * BWD_REFS as i32 + TOTAL_UNIDIR_COMP_REFS as i32))
            - (1 << REF_FRAMES as i32);
    } else if (*cpi).sf.rt_sf.use_nonrd_pick_mode == 0
        && (*cpi).sf.inter_sf.selective_ref_frame >= 1
    {
        let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
        let cur_frame_display_order_hint: i32 = (*cm).current_frame.display_order_hint as i32;
        let ref_display_order_hint: *mut u32 =
            ((*(*cm).cur_frame).ref_display_order_hint).as_mut_ptr();
        let arf2_dist: i32 = av1_encoder_get_relative_dist(
            *ref_display_order_hint.offset((ALTREF2_FRAME as i32 - LAST_FRAME as i32) as isize)
                as i32,
            cur_frame_display_order_hint,
        ) as i32;
        let bwd_dist: i32 = av1_encoder_get_relative_dist(
            *ref_display_order_hint.offset((BWDREF_FRAME as i32 - LAST_FRAME as i32) as isize)
                as i32,
            cur_frame_display_order_hint,
        ) as i32;
        let mut ref_idx: i32 = REF_FRAMES as i32;
        while ref_idx
            < REF_FRAMES as i32
                + (FWD_REFS as i32 * BWD_REFS as i32 + TOTAL_UNIDIR_COMP_REFS as i32)
        {
            let mut rf: [MV_REFERENCE_FRAME; 2] = [0; 2];
            av1_set_ref_frame(rf.as_mut_ptr(), ref_idx as MV_REFERENCE_FRAME);
            if !((*cpi).ref_frame_flags & av1_ref_frame_flag_list[rf[0] as usize] as i32 == 0
                || (*cpi).ref_frame_flags & av1_ref_frame_flag_list[rf[1] as usize] as i32 == 0)
            {
                if (*cpi).all_one_sided_refs == 0 {
                    let mut ref_dist: [i32; 2] = [0; 2];
                    let mut i: i32 = 0;
                    while i < 2 {
                        ref_dist[i as usize] = av1_encoder_get_relative_dist(
                            *ref_display_order_hint
                                .offset((rf[i as usize] as i32 - LAST_FRAME as i32) as isize)
                                as i32,
                            cur_frame_display_order_hint,
                        );
                        i += 1;
                    }
                    if (ref_dist[0] > 0) as i32 == (ref_dist[1] > 0) as i32 {
                        (*cpi).prune_ref_frame_mask |= 1 << ref_idx;
                    }
                }
                if (*cpi).sf.inter_sf.selective_ref_frame >= 4
                    && (rf[0] as i32 == ALTREF2_FRAME as i32
                        || rf[1] as i32 == ALTREF2_FRAME as i32)
                    && (*cpi).ref_frame_flags
                        & av1_ref_frame_flag_list[BWDREF_FRAME as i32 as usize] as i32
                        != 0
                {
                    if arf2_dist > 0 && bwd_dist > 0 && bwd_dist <= arf2_dist {
                        (*cpi).prune_ref_frame_mask |= 1 << ref_idx;
                    }
                }
            }
            ref_idx += 1;
        }
    }
}
unsafe extern "C-unwind" fn allow_deltaq_mode(cpi: *mut AV1_COMP) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let sb_size: BLOCK_SIZE = (*(*cm).seq_params).sb_size;
    let sbs_wide: i32 = mi_size_wide[sb_size as usize] as i32;
    let sbs_high: i32 = mi_size_high[sb_size as usize] as i32;
    let mut delta_rdcost: i64 = 0 as i64;
    let mut mi_row: i32 = 0;
    while mi_row < (*cm).mi_params.mi_rows {
        let mut mi_col: i32 = 0;
        while mi_col < (*cm).mi_params.mi_cols {
            let mut this_delta_rdcost: i64 = 0 as i64;
            av1_get_q_for_deltaq_objective(
                cpi,
                &raw mut (*cpi).td,
                &raw mut this_delta_rdcost,
                sb_size,
                mi_row,
                mi_col,
            );
            delta_rdcost += this_delta_rdcost;
            mi_col += sbs_wide;
        }
        mi_row += sbs_high;
    }
    return (delta_rdcost < 0 as i64) as i32;
}
#[inline]
unsafe extern "C-unwind" fn disable_deltaq_for_intl_arfs(cpi: *const AV1_COMP) -> i32 {
    if (*cpi).oxcf.mode as i32 == GOOD as i32
        && is_stat_consumption_stage_twopass(cpi) != 0
        && (*cpi).oxcf.q_cfg.deltaq_mode as i32 == DELTA_Q_OBJECTIVE as i32
        && (*cpi).oxcf.algo_cfg.enable_tpl_model as i32 != 0
        && (*cpi).oxcf.q_cfg.aq_mode as i32 == NO_AQ as i32
        && (*cpi).common.seg.enabled == 0
        && (*cpi).roi.enabled == 0
        && (*cpi).oxcf.sb_qp_sweep == 0
        && (*cpi).use_ducky_encode == 0
    {
        return 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn enable_delta_rdmult(cpi: *const AV1_COMP) -> i32 {
    if disable_deltaq_for_intl_arfs(cpi) == 0 {
        return (*cpi).common.delta_q_info.delta_q_present_flag;
    }
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    return ((*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32 != LF_UPDATE as i32)
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn enable_delta_q(cpi: *const AV1_COMP) -> i32 {
    let gf_group: *const GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    if disable_deltaq_for_intl_arfs(cpi) == 0 {
        return ((*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32 != LF_UPDATE as i32)
            as i32;
    }
    return ((*cpi).common.current_frame.pyramid_level <= 1 as u32) as i32;
}
pub const FORCE_ZMV_SKIP_128X128_BLK_DIFF: i32 = 10000;
unsafe extern "C-unwind" fn populate_thresh_to_force_zeromv_skip(cpi: *mut AV1_COMP) {
    if (*cpi).sf.rt_sf.part_early_exit_zeromv == 0 {
        return;
    }
    let thresh_exit_128x128_part: u32 = FORCE_ZMV_SKIP_128X128_BLK_DIFF as u32;
    let num_128x128_pix: i32 = block_size_wide[BLOCK_128X128 as i32 as usize] as i32
        * block_size_high[BLOCK_128X128 as i32 as usize] as i32;
    let mut bsize: BLOCK_SIZE = BLOCK_4X4;
    while (bsize as i32) < BLOCK_SIZES_ALL as i32 {
        let num_block_pix: i32 =
            block_size_wide[bsize as usize] as i32 * block_size_high[bsize as usize] as i32;
        let mut thresh_exit_part_blk: u32 = (thresh_exit_128x128_part as f64
            * sqrt(num_block_pix as f64 / num_128x128_pix as f64)
            + 0.5f64) as u32;
        thresh_exit_part_blk = if thresh_exit_part_blk < (4 * num_block_pix) as u32 {
            thresh_exit_part_blk
        } else {
            (4 * num_block_pix) as u32
        };
        (*cpi).zeromv_skip_thresh_exit_part[bsize as usize] = thresh_exit_part_blk;
        bsize += 1;
    }
}
unsafe extern "C-unwind" fn free_block_hash_buffers(block_hash_values: *mut *mut u32) {
    let mut j: i32 = 0;
    while j < 2 {
        aom_free(*block_hash_values.offset(j as isize) as *mut core::ffi::c_void);
        j += 1;
    }
}
extern "C-unwind" fn aom_get_variance_boost_delta_q_res(qindex: i32) -> i32 {
    let mut delta_q_res: i32 = 1;
    if qindex >= 160 {
        delta_q_res = 8;
    } else if qindex >= 120 {
        delta_q_res = 4;
    } else if qindex >= 80 {
        delta_q_res = 2;
    } else {
        delta_q_res = 1;
    }
    return delta_q_res;
}
extern "C-unwind" fn get_thresh_based_on_q(qindex: i32, speed: i32) -> f32 {
    let min_threshold_arr: [f32; 3] = [0.084f32, 0.087f32, 0.126f32];
    let max_threshold_arr: [f32; 3] = [0.140f32, 0.150f32, 0.182f32];
    let idx: i32 = if speed >= 3 { 2 } else { speed - 1 };
    let min_thresh: f32 = min_threshold_arr[idx as usize];
    let max_thresh: f32 = max_threshold_arr[idx as usize];
    let thresh: f32 = min_thresh
        + (max_thresh - min_thresh) * (MAXQ as f32 - qindex as f32) / (MAXQ - MINQ) as f32;
    return thresh;
}
unsafe extern "C-unwind" fn get_mv_err(cur_mv: MV, ref_mv: MV) -> i32 {
    let diff: MV = {
        let init = mv {
            row: (cur_mv.row as i32 - ref_mv.row as i32) as i16,
            col: (cur_mv.col as i32 - ref_mv.col as i32) as i16,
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
    let mv_err: i32 = abs_diff.row as i32 + abs_diff.col as i32;
    return mv_err;
}
unsafe extern "C-unwind" fn check_mv_err_and_update(cur_mv: MV, ref_mv: MV, best_mv_err: *mut i32) {
    let mv_err: i32 = get_mv_err(cur_mv, ref_mv) as i32;
    *best_mv_err = if mv_err < *best_mv_err {
        mv_err
    } else {
        *best_mv_err
    };
}
extern "C-unwind" fn is_inside_frame_border(
    mi_row: i32,
    mi_col: i32,
    row_offset: i32,
    col_offset: i32,
    num_mi_rows: i32,
    num_mi_cols: i32,
) -> i32 {
    if mi_row + row_offset < 0
        || mi_row + row_offset >= num_mi_rows
        || mi_col + col_offset < 0
        || mi_col + col_offset >= num_mi_cols
    {
        return 0;
    }
    return 1;
}
unsafe extern "C-unwind" fn get_spatial_mvpred_err(
    cm: *mut AV1_COMMON,
    tpl_data: *mut TplParams,
    tpl_idx: i32,
    mi_row: i32,
    mi_col: i32,
    ref_idx: i32,
    cur_mv: int_mv,
    allow_hp: i32,
    is_integer: i32,
) -> i32 {
    let tpl_frame: *const TplDepFrame =
        &raw mut *((*tpl_data).tpl_frame).offset(tpl_idx as isize) as *mut TplDepFrame;
    let tpl_ptr: *mut TplDepStats = (*tpl_frame).tpl_stats_ptr;
    let block_mis_log2: u8 = (*tpl_data).tpl_stats_block_mis_log2;
    let mut mv_err: i32 = i32::MAX;
    let step: i32 = 1 << block_mis_log2 as i32;
    let mv_pred_pos_in_mis: [[i32; 2]; 8] = [
        [-step, 0],
        [0, -step],
        [-step, step],
        [-step, -step],
        [-2 * step, 0],
        [0, -2 * step],
        [-3 * step, 0],
        [0, -3 * step],
    ];
    let mut i: i32 = 0;
    while i < 8 {
        let row_offset: i32 = mv_pred_pos_in_mis[i as usize][0];
        let col_offset: i32 = mv_pred_pos_in_mis[i as usize][1];
        if !(is_inside_frame_border(
            mi_row,
            mi_col,
            row_offset,
            col_offset,
            (*tpl_frame).mi_rows,
            (*tpl_frame).mi_cols,
        ) == 0)
        {
            let tpl_stats: *const TplDepStats = &raw mut *tpl_ptr.offset((av1_tpl_ptr_pos
                as unsafe extern "C-unwind" fn(i32, i32, i32, u8) -> i32)(
                mi_row + row_offset,
                mi_col + col_offset,
                (*tpl_frame).stride,
                block_mis_log2,
            ) as isize) as *mut TplDepStats;
            let mut this_refmv: int_mv = (*tpl_stats).mv[ref_idx as usize];
            lower_mv_precision(&raw mut this_refmv.as_mv, allow_hp, is_integer);
            check_mv_err_and_update(cur_mv.as_mv, this_refmv.as_mv, &raw mut mv_err);
        }
        i += 1;
    }
    let mut gm_mv: int_mv = int_mv { as_int: 0 as u32 };
    if (*cm).global_motion[(ref_idx + LAST_FRAME as i32) as usize].wmtype as i32
        > TRANSLATION as i32
    {
        let bsize: BLOCK_SIZE =
            convert_length_to_bsize((*tpl_data).tpl_bsize_1d as i32) as BLOCK_SIZE;
        gm_mv = gm_get_motion_vector(
            &raw mut *((*cm).global_motion)
                .as_mut_ptr()
                .offset((ref_idx + LAST_FRAME as i32) as isize),
            allow_hp,
            bsize,
            mi_col,
            mi_row,
            is_integer,
        );
    }
    check_mv_err_and_update(cur_mv.as_mv, gm_mv.as_mv, &raw mut mv_err);
    return mv_err;
}
unsafe extern "C-unwind" fn get_temporal_mvpred_err(
    cm: *mut AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    num_mi_rows: i32,
    num_mi_cols: i32,
    ref_idx: i32,
    cur_mv: int_mv,
    allow_hp: i32,
    is_integer: i32,
) -> i32 {
    let ref_buf: *const RefCntBuffer =
        get_ref_frame_buf(cm, (ref_idx + LAST_FRAME as i32) as MV_REFERENCE_FRAME);
    if ref_buf.is_null() {
        return i32::MAX;
    }
    let cur_to_ref_dist: i32 = get_relative_dist(
        &raw mut (*(*cm).seq_params).order_hint_info,
        (*(*cm).cur_frame).order_hint as i32,
        (*ref_buf).order_hint as i32,
    );
    let mut mv_err: i32 = i32::MAX;
    let mv_pred_pos_in_mis: [[i32; 2]; 7] =
        [[0, 0], [0, 2], [2, 0], [2, 2], [4, -2], [4, 4], [2, 4]];
    let mut i: i32 = 0;
    while i < 7 {
        let row_offset: i32 = mv_pred_pos_in_mis[i as usize][0];
        let col_offset: i32 = mv_pred_pos_in_mis[i as usize][1];
        if !(is_inside_frame_border(
            mi_row,
            mi_col,
            row_offset,
            col_offset,
            num_mi_rows,
            num_mi_cols,
        ) == 0)
        {
            let ref_mvs: *const TPL_MV_REF = ((*cm).tpl_mvs)
                .offset(((mi_row + row_offset >> 1) * ((*cm).mi_params.mi_stride >> 1)) as isize)
                .offset((mi_col + col_offset >> 1) as isize);
            if !((*ref_mvs).mfmv0.as_int == INVALID_MV as u32) {
                let mut this_refmv: int_mv = int_mv { as_int: 0 };
                av1_get_mv_projection(
                    &raw mut this_refmv.as_mv,
                    (*ref_mvs).mfmv0.as_mv,
                    cur_to_ref_dist,
                    (*ref_mvs).ref_frame_offset as i32,
                );
                lower_mv_precision(&raw mut this_refmv.as_mv, allow_hp, is_integer);
                check_mv_err_and_update(cur_mv.as_mv, this_refmv.as_mv, &raw mut mv_err);
            }
        }
        i += 1;
    }
    return mv_err;
}
unsafe extern "C-unwind" fn check_to_disable_ref_frame_mvs(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if !(*cm).features.allow_ref_frame_mvs || (*cpi).sf.hl_sf.ref_frame_mvs_lvl != 1 {
        return;
    }
    let tpl_idx: i32 = (*cpi).gf_frame_index as i32;
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    if av1_tpl_stats_ready(tpl_data, tpl_idx) == 0 {
        return;
    }
    let tpl_subpel_precision: SUBPEL_FORCE_STOP = (*cpi).sf.tpl_sf.subpel_force_stop;
    let allow_high_precision_mv: i32 = (tpl_subpel_precision as i32 == EIGHTH_PEL as i32
        && (*cm).features.allow_high_precision_mv as i32 != 0)
        as i32;
    let force_integer_mv: i32 = (tpl_subpel_precision as i32 == FULL_PEL as i32
        || (*cm).features.cur_frame_force_integer_mv as i32 != 0)
        as i32;
    let tpl_frame: *const TplDepFrame =
        &raw mut *((*tpl_data).tpl_frame).offset(tpl_idx as isize) as *mut TplDepFrame;
    let tpl_ptr: *mut TplDepStats = (*tpl_frame).tpl_stats_ptr;
    let block_mis_log2: u8 = (*tpl_data).tpl_stats_block_mis_log2;
    let step: i32 = 1 << block_mis_log2 as i32;
    let mut accum_spatial_mvpred_err: u64 = 0 as u64;
    let mut accum_best_err: u64 = 0 as u64;
    let mut mi_row: i32 = 0;
    while mi_row < (*tpl_frame).mi_rows {
        let mut mi_col: i32 = 0;
        while mi_col < (*tpl_frame).mi_cols {
            let tpl_stats_ptr: *mut TplDepStats = &raw mut *tpl_ptr.offset((av1_tpl_ptr_pos
                as unsafe extern "C-unwind" fn(i32, i32, i32, u8) -> i32)(
                mi_row,
                mi_col,
                (*tpl_frame).stride,
                block_mis_log2,
            ) as isize) as *mut TplDepStats;
            let cur_best_ref_idx: i32 = (*tpl_stats_ptr).ref_frame_index[0] as i32;
            if !(cur_best_ref_idx == NONE_FRAME as i32) {
                let mut cur_mv: int_mv = (*tpl_stats_ptr).mv[cur_best_ref_idx as usize];
                lower_mv_precision(
                    &raw mut cur_mv.as_mv,
                    allow_high_precision_mv,
                    force_integer_mv,
                );
                let cur_spatial_mvpred_err: i32 = get_spatial_mvpred_err(
                    cm,
                    tpl_data,
                    tpl_idx,
                    mi_row,
                    mi_col,
                    cur_best_ref_idx,
                    cur_mv,
                    allow_high_precision_mv,
                    force_integer_mv,
                ) as i32;
                let cur_temporal_mvpred_err: i32 = get_temporal_mvpred_err(
                    cm,
                    mi_row,
                    mi_col,
                    (*tpl_frame).mi_rows,
                    (*tpl_frame).mi_cols,
                    cur_best_ref_idx,
                    cur_mv,
                    allow_high_precision_mv,
                    force_integer_mv,
                ) as i32;
                let cur_best_err: i32 = if cur_spatial_mvpred_err < cur_temporal_mvpred_err {
                    cur_spatial_mvpred_err
                } else {
                    cur_temporal_mvpred_err
                };
                accum_spatial_mvpred_err =
                    accum_spatial_mvpred_err.wrapping_add(cur_spatial_mvpred_err as u64);
                accum_best_err = accum_best_err.wrapping_add(cur_best_err as u64);
            }
            mi_col += step;
        }
        mi_row += step;
    }
    let threshold: f32 =
        get_thresh_based_on_q((*cm).quant_params.base_qindex, (*cpi).oxcf.speed) as f32;
    let mv_err_reduction: f32 = accum_spatial_mvpred_err.wrapping_sub(accum_best_err) as f32;
    if mv_err_reduction <= threshold * accum_spatial_mvpred_err as f32 {
        (*cm).features.allow_ref_frame_mvs = 0 != 0;
    }
}
#[inline]
unsafe extern "C-unwind" fn encode_frame_internal(cpi: *mut AV1_COMP) {
    let td: *mut ThreadData = &raw mut (*cpi).td;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *mut CommonModeInfoParams = &raw mut (*cm).mi_params;
    let features: *mut FeatureFlags = &raw mut (*cm).features;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let rdc: *mut RD_COUNTS = &raw mut (*cpi).td.rd_counts;
    let frame_probs: *mut FrameProbInfo = &raw mut (*(*cpi).ppi).frame_probs;
    let intrabc_hash_info: *mut IntraBCHashInfo = &raw mut (*x).intrabc_hash_info;
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let enc_row_mt: *mut AV1EncRowMultiThreadInfo = &raw mut (*mt_info).enc_row_mt;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let deltaq_mode: DELTAQ_MODE = (*oxcf).q_cfg.deltaq_mode;
    let mut i: i32 = 0;
    if (*cpi).sf.rt_sf.use_nonrd_pick_mode == 0 {
        ((*mi_params).setup_mi).expect("non-null function pointer")(
            mi_params as *mut CommonModeInfoParams,
        );
    }
    set_mi_offsets(mi_params, xd, 0, 0);
    memset(
        (*td).counts as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<FRAME_COUNTS>() as usize,
    );
    memset(
        &raw mut (*rdc).tx_type_used as *mut [[i32; 16]; 19] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[i32; 16]; 19]>() as usize,
    );
    memset(
        &raw mut (*rdc).obmc_used as *mut [[i32; 2]; 22] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[i32; 2]; 22]>() as usize,
    );
    memset(
        &raw mut (*rdc).warped_used as *mut [i32; 2] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 2]>() as usize,
    );
    memset(
        &raw mut (*rdc).seg_tmp_pred_cost as *mut [u64; 2] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[u64; 2]>() as usize,
    );
    (*cpi).intrabc_used = 0;
    if av1_superres_scaled(cm) != 0 {
        (*features).allow_intrabc = 0 != 0;
    }
    (*features).allow_intrabc =
        ((*features).allow_intrabc as i32 & (*oxcf).kf_cfg.enable_intrabc as i32) != 0;
    if (*features).allow_warped_motion as i32 != 0
        && (*cpi).sf.inter_sf.prune_warped_prob_thresh > 0
    {
        let update_type: FRAME_UPDATE_TYPE = get_frame_update_type(
            &raw mut (*(*cpi).ppi).gf_group,
            (*cpi).gf_frame_index as i32,
        ) as FRAME_UPDATE_TYPE;
        let warped_probability: i32 = (*frame_probs).warped_probs[update_type as usize];
        if warped_probability < (*cpi).sf.inter_sf.prune_warped_prob_thresh {
            (*features).allow_warped_motion = 0 != 0;
        }
    }
    let mut hash_table_created: i32 = 0;
    if is_stat_generation_stage(cpi) == 0
        && av1_use_hash_me(cpi) != 0
        && ((*cpi).sf.rt_sf.use_nonrd_pick_mode == 0 || (*cpi).sf.rt_sf.rt_use_intrabc != 0)
    {
        let pic_width: i32 = (*(*cpi).source)
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width;
        let pic_height: i32 = (*(*cpi).source)
            .c2rust_unnamed_2
            .c2rust_unnamed
            .y_crop_height;
        let mut block_hash_values: [*mut u32; 2] = [0 as *mut u32, 0 as *mut u32];
        let mut error: bool = 0 != 0;
        let mut j: i32 = 0;
        while j < 2 {
            block_hash_values[j as usize] = aom_malloc(
                (::core::mem::size_of::<u32>() as usize)
                    .wrapping_mul(pic_width as usize)
                    .wrapping_mul(pic_height as usize),
            ) as *mut u32;
            if (block_hash_values[j as usize]).is_null() {
                error = 1 != 0;
                break;
            } else {
                j += 1;
            }
        }
        av1_hash_table_init(intrabc_hash_info);
        if error as i32 != 0
            || !av1_hash_table_create(&raw mut (*intrabc_hash_info).intrabc_hash_table)
        {
            free_block_hash_buffers(block_hash_values.as_mut_ptr());
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Error allocating intrabc_hash_table and buffers\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        hash_table_created = 1;
        av1_generate_block_2x2_hash_value((*cpi).source, block_hash_values[0]);
        let min_alloc_size: i32 = block_size_wide[(*mi_params).mi_alloc_bsize as usize] as i32;
        let mut max_sb_size: i32 = 1 << (*(*cm).seq_params).mib_size_log2 + MI_SIZE_LOG2;
        if (*cpi).sf.mv_sf.hash_max_8x8_intrabc_blocks != 0 {
            max_sb_size = if 8 < max_sb_size { 8 } else { max_sb_size };
        }
        let mut src_idx: i32 = 0;
        let mut size: i32 = 4;
        while size <= max_sb_size {
            let dst_idx: i32 = (src_idx == 0) as i32;
            av1_generate_block_hash_value(
                intrabc_hash_info,
                (*cpi).source,
                size,
                block_hash_values[src_idx as usize],
                block_hash_values[dst_idx as usize],
            );
            if size >= min_alloc_size
                && !av1_add_to_hash_map_by_row_with_precal_data(
                    &raw mut (*intrabc_hash_info).intrabc_hash_table,
                    block_hash_values[dst_idx as usize],
                    pic_width,
                    pic_height,
                    size,
                )
            {
                error = 1 != 0;
                break;
            } else {
                size *= 2;
                src_idx = (src_idx == 0) as i32;
            }
        }
        free_block_hash_buffers(block_hash_values.as_mut_ptr());
        if error {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Error adding data to intrabc_hash_table\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    let quant_params: *const CommonQuantParams = &raw mut (*cm).quant_params;
    i = 0;
    while i < MAX_SEGMENTS {
        let qindex: i32 = if (*cm).seg.enabled as i32 != 0 {
            av1_get_qindex(&raw mut (*cm).seg, i, (*quant_params).base_qindex) as i32
        } else {
            (*quant_params).base_qindex
        };
        (*xd).lossless[i as usize] = (qindex == 0
            && (*quant_params).y_dc_delta_q == 0
            && (*quant_params).u_dc_delta_q == 0
            && (*quant_params).u_ac_delta_q == 0
            && (*quant_params).v_dc_delta_q == 0
            && (*quant_params).v_ac_delta_q == 0) as i32;
        if (*xd).lossless[i as usize] != 0 {
            (*cpi).enc_seg.has_lossless_segment = 1 != 0;
        }
        (*xd).qindex[i as usize] = qindex;
        if (*xd).lossless[i as usize] != 0 {
            (*cpi).optimize_seg_arr[i as usize] = NO_TRELLIS_OPT as i32 as TRELLIS_OPT_TYPE;
        } else {
            (*cpi).optimize_seg_arr[i as usize] = (*cpi).sf.rd_sf.optimize_coefficients;
        }
        i += 1;
    }
    (*features).coded_lossless = is_coded_lossless(cm, xd) != 0;
    (*features).all_lossless =
        (*features).coded_lossless as i32 != 0 && av1_superres_scaled(cm) == 0;
    (*cm).delta_q_info.delta_q_res = 0;
    if (*cpi).use_ducky_encode != 0 {
        (*cm).delta_q_info.delta_q_res = DEFAULT_DELTA_Q_RES_DUCKY_ENCODE;
    } else if (*cpi).oxcf.q_cfg.aq_mode as i32 != CYCLIC_REFRESH_AQ as i32
        && (*cpi).roi.enabled == 0
    {
        if deltaq_mode as i32 == DELTA_Q_OBJECTIVE as i32 {
            (*cm).delta_q_info.delta_q_res = DEFAULT_DELTA_Q_RES_OBJECTIVE;
        } else if deltaq_mode as i32 == DELTA_Q_PERCEPTUAL as i32 {
            (*cm).delta_q_info.delta_q_res = DEFAULT_DELTA_Q_RES_PERCEPTUAL;
        } else if deltaq_mode as i32 == DELTA_Q_PERCEPTUAL_AI as i32 {
            (*cm).delta_q_info.delta_q_res = DEFAULT_DELTA_Q_RES_PERCEPTUAL;
        } else if deltaq_mode as i32 == DELTA_Q_USER_RATING_BASED as i32 {
            (*cm).delta_q_info.delta_q_res = DEFAULT_DELTA_Q_RES_PERCEPTUAL;
        } else if deltaq_mode as i32 == DELTA_Q_HDR as i32 {
            (*cm).delta_q_info.delta_q_res = DEFAULT_DELTA_Q_RES_PERCEPTUAL;
        } else if deltaq_mode as i32 == DELTA_Q_VARIANCE_BOOST as i32 {
            (*cm).delta_q_info.delta_q_res =
                aom_get_variance_boost_delta_q_res((*quant_params).base_qindex);
        }
        (*cm).delta_q_info.delta_lf_res = DEFAULT_DELTA_LF_RES;
        (*cm).delta_q_info.delta_q_present_flag = (deltaq_mode as i32 != NO_DELTA_Q as i32) as i32;
        if (*cm).delta_q_info.delta_q_present_flag != 0 {
            if deltaq_mode as i32 == DELTA_Q_OBJECTIVE as i32 && enable_delta_q(cpi) == 0 {
                (*cm).delta_q_info.delta_q_present_flag = 0;
            }
            if deltaq_mode as i32 == DELTA_Q_OBJECTIVE as i32
                && (*cm).delta_q_info.delta_q_present_flag != 0
            {
                (*cm).delta_q_info.delta_q_present_flag &= allow_deltaq_mode(cpi);
            }
        }
        (*cpi).deltaq_used = 0;
        (*cm).delta_q_info.delta_lf_present_flag = ((*cm).delta_q_info.delta_q_present_flag != 0
            && (*oxcf).tool_cfg.enable_deltalf_mode as i32 != 0)
            as i32;
        (*cm).delta_q_info.delta_lf_multi = DEFAULT_DELTA_LF_MULTI;
        (*cm).delta_q_info.delta_q_present_flag &= ((*quant_params).base_qindex > 0) as i32;
        (*cm).delta_q_info.delta_lf_present_flag &= ((*quant_params).base_qindex > 0) as i32;
    } else if (*(*cpi).cyclic_refresh).apply_cyclic_refresh != 0
        || (*cpi).svc.number_temporal_layers == 1
    {
        (*(*cpi).cyclic_refresh).actual_num_seg1_blocks = 0;
        (*(*cpi).cyclic_refresh).actual_num_seg2_blocks = 0;
    }
    (*cpi).rc.cnt_zeromv = 0;
    (*cpi).cb_delta_rdmult_enabled = enable_delta_rdmult(cpi);
    av1_frame_init_quantizer(cpi as *mut AV1_COMP);
    init_encode_frame_mb_context(cpi);
    set_default_interp_skip_flags(cm, &raw mut (*cpi).interp_search_flags);
    if !((*cm).prev_frame).is_null()
        && (*(*cm).prev_frame).seg.enabled as i32 != 0
        && (*cpi).svc.number_spatial_layers == 1
    {
        (*cm).last_frame_seg_map = (*(*cm).prev_frame).seg_map;
    } else {
        (*cm).last_frame_seg_map = 0 as *mut u8;
    }
    if (*features).allow_intrabc as i32 != 0 || (*features).coded_lossless as i32 != 0 {
        av1_set_default_ref_deltas(((*cm).lf.ref_deltas).as_mut_ptr());
        av1_set_default_mode_deltas(((*cm).lf.mode_deltas).as_mut_ptr());
    } else if !((*cm).prev_frame).is_null() {
        memcpy(
            ((*cm).lf.ref_deltas).as_mut_ptr() as *mut core::ffi::c_void,
            ((*(*cm).prev_frame).ref_deltas).as_mut_ptr() as *const core::ffi::c_void,
            REF_FRAMES as i32 as usize,
        );
        memcpy(
            ((*cm).lf.mode_deltas).as_mut_ptr() as *mut core::ffi::c_void,
            ((*(*cm).prev_frame).mode_deltas).as_mut_ptr() as *const core::ffi::c_void,
            MAX_MODE_LF_DELTAS as usize,
        );
    }
    (*cm).lf.mode_ref_delta_enabled = (*oxcf).algo_cfg.mode_ref_delta_enabled as u8;
    memcpy(
        ((*(*cm).cur_frame).ref_deltas).as_mut_ptr() as *mut core::ffi::c_void,
        ((*cm).lf.ref_deltas).as_mut_ptr() as *const core::ffi::c_void,
        REF_FRAMES as i32 as usize,
    );
    memcpy(
        ((*(*cm).cur_frame).mode_deltas).as_mut_ptr() as *mut core::ffi::c_void,
        ((*cm).lf.mode_deltas).as_mut_ptr() as *const core::ffi::c_void,
        MAX_MODE_LF_DELTAS as usize,
    );
    (*cpi).all_one_sided_refs = if frame_is_intra_only(cm) != 0 {
        0
    } else {
        refs_are_one_sided(cm)
    };
    (*cpi).prune_ref_frame_mask = 0;
    setup_prune_ref_frame_mask(cpi);
    setup_keep_ref_frame_mask(cpi);
    (*x).txfm_search_info.txb_split_count = 0 as u32;
    av1_compute_global_motion_facade(cpi as *mut AV1_COMP);
    av1_calculate_ref_frame_side(cm);
    (*features).allow_ref_frame_mvs = ((*features).allow_ref_frame_mvs as i32
        & !((*cpi).sf.hl_sf.ref_frame_mvs_lvl == 2) as i32)
        != 0;
    if (*features).allow_ref_frame_mvs {
        av1_setup_motion_field(cm);
    }
    check_to_disable_ref_frame_mvs(cpi);
    (*cm).current_frame.skip_mode_info.skip_mode_flag = check_skip_mode_enabled(cpi);
    av1_initialize_rd_consts(cpi as *mut AV1_COMP);
    av1_set_sad_per_bit(cpi, &raw mut (*x).sadperbit, (*quant_params).base_qindex);
    populate_thresh_to_force_zeromv_skip(cpi);
    (*enc_row_mt).sync_read_ptr = Some(av1_row_mt_sync_read_dummy);
    (*enc_row_mt).sync_write_ptr = Some(av1_row_mt_sync_write_dummy);
    (*mt_info).row_mt_enabled = 0 != 0;
    (*mt_info).pack_bs_mt_enabled = (if (*mt_info).num_mod_workers[MOD_PACK_BS as i32 as usize]
        < (*cm).tiles.cols * (*cm).tiles.rows
    {
        (*mt_info).num_mod_workers[MOD_PACK_BS as i32 as usize]
    } else {
        (*cm).tiles.cols * (*cm).tiles.rows
    }) > 1;
    if (*oxcf).row_mt as i32 != 0 && (*mt_info).num_workers > 1 {
        (*mt_info).row_mt_enabled = 1 != 0;
        (*enc_row_mt).sync_read_ptr = Some(av1_row_mt_sync_read);
        (*enc_row_mt).sync_write_ptr = Some(av1_row_mt_sync_write);
        av1_encode_tiles_row_mt(cpi as *mut AV1_COMP);
    } else if (if (*mt_info).num_workers < (*cm).tiles.cols * (*cm).tiles.rows {
        (*mt_info).num_workers
    } else {
        (*cm).tiles.cols * (*cm).tiles.rows
    }) > 1
    {
        av1_encode_tiles_mt(cpi as *mut AV1_COMP);
    } else {
        let use_nonrd_mode: i32 = (*cpi).sf.rt_sf.use_nonrd_pick_mode;
        if use_nonrd_mode != 0 {
            (*td).pc_root = av1_alloc_pc_tree_node((*(*cm).seq_params).sb_size);
            if ((*td).pc_root).is_null() {
                aom_internal_error(
                    (*xd).error_info as *mut aom_internal_error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate PC_TREE\0" as *const u8 as *const core::ffi::c_char,
                );
            }
        } else {
            (*td).pc_root = 0 as *mut PC_TREE;
        }
        encode_tiles(cpi);
        av1_free_pc_tree_recursive(
            (*td).pc_root,
            av1_num_planes(cm),
            0,
            0,
            (*cpi).sf.part_sf.partition_search_type,
        );
        (*td).pc_root = 0 as *mut PC_TREE;
    }
    if (*features).allow_intrabc as i32 != 0 && (*cpi).intrabc_used == 0 {
        (*features).allow_intrabc = 0 != 0;
    }
    if (*features).allow_intrabc {
        (*cm).delta_q_info.delta_lf_present_flag = 0;
    }
    if (*cm).delta_q_info.delta_q_present_flag != 0 && (*cpi).deltaq_used == 0 {
        (*cm).delta_q_info.delta_q_present_flag = 0;
    }
    let eval_type: MODE_EVAL_TYPE =
        (if (*cpi).sf.winner_mode_sf.enable_winner_mode_for_tx_size_srch != 0 {
            WINNER_MODE_EVAL as i32
        } else {
            DEFAULT_EVAL as i32
        }) as MODE_EVAL_TYPE;
    let tx_search_type: TX_SIZE_SEARCH_METHOD =
        (*cpi).winner_mode_params.tx_size_search_methods[eval_type as usize];
    if cfg!(debug_assertions) as i32 != 0
        && !((*oxcf).txfm_cfg.enable_tx64 as i32 != 0
            || tx_search_type as i32 != USE_LARGESTALL as i32)
    {
        crate::platform::ferrisma_assert_fail(
            b"oxcf->txfm_cfg.enable_tx64 || tx_search_type != USE_LARGESTALL\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8 as *const core::ffi::c_char,
            2496 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"encode_frame_internal\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*features).tx_mode = select_tx_mode(cm, tx_search_type);
    if (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0 {
        (*cpi).do_update_frame_probs_txtype[(*cpi).num_frame_recode as usize] =
            (*cpi).sf.tx_sf.tx_type_search.prune_tx_type_using_stats;
        (*cpi).do_update_frame_probs_obmc[(*cpi).num_frame_recode as usize] =
            ((*cpi).sf.inter_sf.prune_obmc_prob_thresh > 0
                && (*cpi).sf.inter_sf.prune_obmc_prob_thresh < i32::MAX) as i32;
        (*cpi).do_update_frame_probs_warp[(*cpi).num_frame_recode as usize] =
            ((*features).allow_warped_motion as i32 != 0
                && (*cpi).sf.inter_sf.prune_warped_prob_thresh > 0) as i32;
        (*cpi).do_update_frame_probs_interpfilter[(*cpi).num_frame_recode as usize] =
            ((*cm).current_frame.frame_type as i32 != KEY_FRAME as i32
                && (*cpi).sf.interp_sf.adaptive_interp_filter_search == 2
                && (*features).interp_filter as i32 == SWITCHABLE as i32) as i32;
    }
    if (*cpi).sf.tx_sf.tx_type_search.prune_tx_type_using_stats != 0
        || (*cpi)
            .sf
            .tx_sf
            .tx_type_search
            .fast_inter_tx_type_prob_thresh
            != i32::MAX
            && (*cpi)
                .sf
                .tx_sf
                .tx_type_search
                .fast_inter_tx_type_prob_thresh
                != 0
    {
        let update_type_0: FRAME_UPDATE_TYPE = get_frame_update_type(
            &raw mut (*(*cpi).ppi).gf_group,
            (*cpi).gf_frame_index as i32,
        ) as FRAME_UPDATE_TYPE;
        i = 0;
        while i < TX_SIZES_ALL as i32 {
            let mut sum: i32 = 0;
            let mut j_0: i32 = 0;
            let mut left: i32 = MAX_TX_TYPE_PROB;
            j_0 = 0;
            while j_0 < TX_TYPES as i32 {
                sum += (*cpi).td.rd_counts.tx_type_used[i as usize][j_0 as usize];
                j_0 += 1;
            }
            j_0 = TX_TYPES as i32 - 1;
            while j_0 >= 0 {
                let mut update_txtype_frameprobs: i32 = 1;
                let new_prob: i32 = if sum != 0 {
                    (MAX_TX_TYPE_PROB as i64
                        * (*cpi).td.rd_counts.tx_type_used[i as usize][j_0 as usize] as i64
                        / sum as i64) as i32
                } else if j_0 != 0 {
                    0
                } else {
                    MAX_TX_TYPE_PROB
                };
                if (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0 {
                    update_txtype_frameprobs = 0;
                    (*cpi).frame_new_probs[(*cpi).num_frame_recode as usize].tx_type_probs
                        [update_type_0 as usize][i as usize][j_0 as usize] = new_prob;
                }
                if update_txtype_frameprobs != 0 {
                    let mut prob: i32 = (*frame_probs).tx_type_probs[update_type_0 as usize]
                        [i as usize][j_0 as usize]
                        + new_prob
                        >> 1;
                    left -= prob;
                    if j_0 == 0 {
                        prob += left;
                    }
                    (*frame_probs).tx_type_probs[update_type_0 as usize][i as usize]
                        [j_0 as usize] = prob;
                }
                j_0 -= 1;
            }
            i += 1;
        }
    }
    if (*cm).seg.enabled != 0 {
        (*cm).seg.temporal_update = 1 as u8;
        if (*rdc).seg_tmp_pred_cost[0] < (*rdc).seg_tmp_pred_cost[1] {
            (*cm).seg.temporal_update = 0 as u8;
        }
    }
    if (*cpi).sf.inter_sf.prune_obmc_prob_thresh > 0
        && (*cpi).sf.inter_sf.prune_obmc_prob_thresh < i32::MAX
    {
        let update_type_1: FRAME_UPDATE_TYPE = get_frame_update_type(
            &raw mut (*(*cpi).ppi).gf_group,
            (*cpi).gf_frame_index as i32,
        ) as FRAME_UPDATE_TYPE;
        i = 0;
        while i < BLOCK_SIZES_ALL as i32 {
            let mut sum_0: i32 = 0;
            let mut update_obmc_frameprobs: i32 = 1;
            let mut j_1: i32 = 0;
            while j_1 < 2 {
                sum_0 += (*cpi).td.rd_counts.obmc_used[i as usize][j_1 as usize];
                j_1 += 1;
            }
            let new_prob_0: i32 = if sum_0 != 0 {
                128 * (*cpi).td.rd_counts.obmc_used[i as usize][1] / sum_0
            } else {
                0
            };
            if (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0 {
                update_obmc_frameprobs = 0;
                (*cpi).frame_new_probs[(*cpi).num_frame_recode as usize].obmc_probs
                    [update_type_1 as usize][i as usize] = new_prob_0;
            }
            if update_obmc_frameprobs != 0 {
                (*frame_probs).obmc_probs[update_type_1 as usize][i as usize] =
                    (*frame_probs).obmc_probs[update_type_1 as usize][i as usize] + new_prob_0 >> 1;
            }
            i += 1;
        }
    }
    if (*features).allow_warped_motion as i32 != 0
        && (*cpi).sf.inter_sf.prune_warped_prob_thresh > 0
    {
        let update_type_2: FRAME_UPDATE_TYPE = get_frame_update_type(
            &raw mut (*(*cpi).ppi).gf_group,
            (*cpi).gf_frame_index as i32,
        ) as FRAME_UPDATE_TYPE;
        let mut update_warp_frameprobs: i32 = 1;
        let mut sum_1: i32 = 0;
        i = 0;
        while i < 2 {
            sum_1 += (*cpi).td.rd_counts.warped_used[i as usize];
            i += 1;
        }
        let new_prob_1: i32 = if sum_1 != 0 {
            128 * (*cpi).td.rd_counts.warped_used[1] / sum_1
        } else {
            0
        };
        if (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0 {
            update_warp_frameprobs = 0;
            (*cpi).frame_new_probs[(*cpi).num_frame_recode as usize].warped_probs
                [update_type_2 as usize] = new_prob_1;
        }
        if update_warp_frameprobs != 0 {
            (*frame_probs).warped_probs[update_type_2 as usize] =
                (*frame_probs).warped_probs[update_type_2 as usize] + new_prob_1 >> 1;
        }
    }
    if (*cm).current_frame.frame_type as i32 != KEY_FRAME as i32
        && (*cpi).sf.interp_sf.adaptive_interp_filter_search == 2
        && (*features).interp_filter as i32 == SWITCHABLE as i32
    {
        let update_type_3: FRAME_UPDATE_TYPE = get_frame_update_type(
            &raw mut (*(*cpi).ppi).gf_group,
            (*cpi).gf_frame_index as i32,
        ) as FRAME_UPDATE_TYPE;
        i = 0;
        while i < (SWITCHABLE_FILTERS as i32 + 1) * 4 {
            let mut sum_2: i32 = 0;
            let mut j_2: i32 = 0;
            let mut left_0: i32 = 1536;
            j_2 = 0;
            while j_2 < SWITCHABLE_FILTERS as i32 {
                sum_2 = (sum_2 as u32)
                    .wrapping_add((*(*cpi).td.counts).switchable_interp[i as usize][j_2 as usize])
                    as i32 as i32;
                j_2 += 1;
            }
            j_2 = SWITCHABLE_FILTERS as i32 - 1;
            while j_2 >= 0 {
                let mut update_interpfilter_frameprobs: i32 = 1;
                let new_prob_2: i32 = (if sum_2 != 0 {
                    (1536 as u32)
                        .wrapping_mul(
                            (*(*cpi).td.counts).switchable_interp[i as usize][j_2 as usize],
                        )
                        .wrapping_div(sum_2 as u32)
                } else {
                    (if j_2 != 0 { 0 } else { 1536 }) as u32
                }) as i32;
                if (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0 {
                    update_interpfilter_frameprobs = 0;
                    (*cpi).frame_new_probs[(*cpi).num_frame_recode as usize]
                        .switchable_interp_probs[update_type_3 as usize][i as usize]
                        [j_2 as usize] = new_prob_2;
                }
                if update_interpfilter_frameprobs != 0 {
                    let mut prob_0: i32 = (*frame_probs).switchable_interp_probs
                        [update_type_3 as usize][i as usize][j_2 as usize]
                        + new_prob_2
                        >> 1;
                    left_0 -= prob_0;
                    if j_2 == 0 {
                        prob_0 += left_0;
                    }
                    (*frame_probs).switchable_interp_probs[update_type_3 as usize][i as usize]
                        [j_2 as usize] = prob_0;
                }
                j_2 -= 1;
            }
            i += 1;
        }
    }
    if hash_table_created != 0 {
        av1_hash_table_destroy(&raw mut (*intrabc_hash_info).intrabc_hash_table);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_encode_frame")]
pub unsafe extern "C-unwind" fn av1_encode_frame(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let current_frame: *mut CurrentFrame = &raw mut (*cm).current_frame;
    let features: *mut FeatureFlags = &raw mut (*cm).features;
    let rdc: *mut RD_COUNTS = &raw mut (*cpi).td.rd_counts;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    (*features).reduced_tx_set_used = (*oxcf).txfm_cfg.reduced_tx_type_set;
    if (*cm).seg.enabled as i32 != 0 && (*cm).seg.update_map as i32 != 0 {
        let mi_rows: i32 = (*cm).mi_params.mi_rows;
        let mi_cols: i32 = (*cm).mi_params.mi_cols;
        let last_active_segid: i32 = (*cm).seg.last_active_segid;
        let mut map: *mut u8 = (*cpi).enc_seg.map;
        let mut mi_row: i32 = 0;
        while mi_row < mi_rows {
            let mut mi_col: i32 = 0;
            while mi_col < mi_cols {
                *map.offset(mi_col as isize) =
                    (if (*map.offset(mi_col as isize) as i32) < last_active_segid {
                        *map.offset(mi_col as isize) as i32
                    } else {
                        last_active_segid
                    }) as u8;
                mi_col += 1;
            }
            map = map.offset(mi_cols as isize);
            mi_row += 1;
        }
    }
    av1_setup_frame_buf_refs(cm);
    enforce_max_ref_frames(
        cpi,
        &raw mut (*cpi).ref_frame_flags,
        ((*(*cm).cur_frame).ref_display_order_hint).as_mut_ptr(),
        (*cm).current_frame.display_order_hint,
    );
    set_rel_frame_dist(
        &raw mut (*cpi).common,
        &raw mut (*cpi).ref_frame_dist_info,
        (*cpi).ref_frame_flags,
    );
    av1_setup_frame_sign_bias(cm);
    #[cfg(debug_assertions)]
    {
        if (*cpi).alloc_pyramid {
            if cfg!(debug_assertions) as i32 != 0 && ((*(*cpi).source).y_pyramid).is_null() {
                crate::platform::ferrisma_assert_fail(
                    b"cpi->source->y_pyramid\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2776 as u32,
                    (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                        *b"av1_encode_frame\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let mut ref_frame: i32 = LAST_FRAME as i32;
            while ref_frame <= ALTREF_FRAME as i32 {
                let buf: *const RefCntBuffer =
                    get_ref_frame_buf(cm, ref_frame as MV_REFERENCE_FRAME);
                if !buf.is_null() {
                    if cfg!(debug_assertions) as i32 != 0 && ((*buf).buf.y_pyramid).is_null() {
                        crate::platform::ferrisma_assert_fail(
                            b"buf->buf.y_pyramid\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8
                                as *const core::ffi::c_char,
                            2780 as u32,
                            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                                *b"av1_encode_frame\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                }
                ref_frame += 1;
            }
        }
    }
    (*rdc).newmv_or_intra_blocks = 0;
    (*cpi).palette_pixel_num = 0;
    if (*cpi).sf.hl_sf.frame_parameter_update != 0 || (*cpi).sf.rt_sf.use_comp_ref_nonrd != 0 {
        if frame_is_intra_only(cm) != 0 {
            (*current_frame).reference_mode = SINGLE_REFERENCE as i32 as REFERENCE_MODE;
        } else {
            (*current_frame).reference_mode = REFERENCE_MODE_SELECT as i32 as REFERENCE_MODE;
        }
        (*features).interp_filter = SWITCHABLE;
        if (*cm).tiles.large_scale != 0 {
            (*features).interp_filter = EIGHTTAP_REGULAR;
        }
        (*features).switchable_motion_mode = is_switchable_motion_mode_allowed(
            (*features).allow_warped_motion,
            (*oxcf).motion_mode_cfg.enable_obmc,
        );
        (*rdc).compound_ref_used_flag = 0;
        (*rdc).skip_mode_used_flag = 0;
        encode_frame_internal(cpi);
        if (*current_frame).reference_mode as i32 == REFERENCE_MODE_SELECT as i32 {
            if (*rdc).compound_ref_used_flag == 0 {
                (*current_frame).reference_mode = SINGLE_REFERENCE as i32 as REFERENCE_MODE;
            }
        }
        let skip_mode_info: *mut SkipModeInfo = &raw mut (*current_frame).skip_mode_info;
        if frame_is_intra_only(cm) != 0
            || (*current_frame).reference_mode as i32 == SINGLE_REFERENCE as i32
        {
            (*skip_mode_info).skip_mode_allowed = 0;
            (*skip_mode_info).skip_mode_flag = 0;
        }
        if (*skip_mode_info).skip_mode_flag != 0 && (*rdc).skip_mode_used_flag == 0 {
            (*skip_mode_info).skip_mode_flag = 0;
        }
        if (*cm).tiles.large_scale == 0 {
            if (*features).tx_mode as i32 == TX_MODE_SELECT as i32
                && (*cpi).td.mb.txfm_search_info.txb_split_count == 0 as u32
            {
                (*features).tx_mode = TX_MODE_LARGEST as i32 as TX_MODE;
            }
        }
    } else {
        if (*current_frame).reference_mode as i32 == REFERENCE_MODE_SELECT as i32 {
            (*current_frame).reference_mode = SINGLE_REFERENCE as i32 as REFERENCE_MODE;
        }
        encode_frame_internal(cpi);
    };
}
