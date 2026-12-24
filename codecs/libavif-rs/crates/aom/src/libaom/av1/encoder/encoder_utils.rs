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

// Ported from upstream/aom/av1/encoder/encoder_utils.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::grain_table::{aom_film_grain_table_free, aom_film_grain_table_read};
use crate::aom_dsp::psnr::aom_calc_highbd_psnr;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::aom_scale::generic::yv12config::aom_realloc_frame_buffer;
use crate::aom_scale::generic::yv12extend::aom_yv12_realloc_with_new_border_c;
use crate::av1::common::entropymode::av1_setup_past_independence;
use crate::av1::common::resize::{
    av1_realloc_and_scale_if_required, av1_resize_and_extend_frame_c,
    av1_resize_and_extend_frame_nonnormative,
};
use crate::av1::common::seg_common::{
    av1_calculate_segdata, av1_clearall_segfeatures, av1_enable_segfeature, av1_set_segdata,
};
use crate::av1::encoder::av1_quantize::{
    av1_init_quantizer, av1_quantizer_to_qindex, av1_set_quantizer,
};
use crate::av1::encoder::encodeframe::{av1_encode_frame, av1_get_perpixel_variance_facade};
use crate::av1::encoder::hash_motion::{
    av1_hash_is_horizontal_perfect, av1_hash_is_vertical_perfect,
};
use crate::av1::encoder::pass2_strategy::{av1_gop_bit_allocation, av1_setup_target_rate};
use crate::av1::encoder::ratectrl::{av1_compute_qdelta, av1_rc_pick_q_and_bounds};
use crate::av1::encoder::rd::av1_compute_rd_mult;
use crate::av1::encoder::segmentation::{
    av1_clear_segdata, av1_disable_segfeature, av1_disable_segmentation, av1_enable_segmentation,
};
use crate::av1::encoder::speed_features::{
    av1_set_speed_features_framesize_dependent, av1_set_speed_features_qindex_dependent,
};
use crate::av1::encoder::tpl_model::{
    av1_get_q_index_from_qstep_ratio, av1_tpl_get_q_index, av1_tpl_ptr_pos, av1_tpl_rdmult_setup,
    av1_tpl_stats_ready,
};
use crate::av1::encoder::types::*;
use crate::av1::encoder::var_based_part::av1_set_variance_partition_thresholds;
use crate::platform::libm::{exp, log, rint, sqrt};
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
static mi_size_wide: [u8; 22] = [
    1, 1, 2, 2, 2, 4, 4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 1, 4, 2, 8, 4, 16,
];
static mi_size_high: [u8; 22] = [
    1, 2, 1, 2, 4, 2, 4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 4, 1, 8, 2, 16, 4,
];
#[inline]
unsafe extern "C-unwind" fn segfeatures_copy(dst: *mut segmentation, src: *const segmentation) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    i = 0;
    while i < MAX_SEGMENTS {
        (*dst).feature_mask[i as usize] = (*src).feature_mask[i as usize];
        j = 0;
        while j < SEG_LVL_MAX as i32 {
            (*dst).feature_data[i as usize][j as usize] =
                (*src).feature_data[i as usize][j as usize];
            j += 1;
        }
        i += 1;
    }
    (*dst).segid_preskip = (*src).segid_preskip;
    (*dst).last_active_segid = (*src).last_active_segid;
}
#[inline]
unsafe extern "C-unwind" fn reset_interp_filter_allowed_mask(
    allow_interp_mask: *mut u16,
    filt_type: DUAL_FILTER_TYPE,
) {
    let tmp: u16 = (!(1 << filt_type as i32) & 0xffff) as u16;
    *allow_interp_mask =
        (*allow_interp_mask as i32 & (tmp as i32 & ALLOW_ALL_INTERP_FILT_MASK)) as u16;
}
unsafe extern "C-unwind" fn lock_buffer_pool(pool: *mut BufferPool) {
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
        &raw mut (*pool).pool_mutex,
    ));
}
unsafe extern "C-unwind" fn unlock_buffer_pool(pool: *mut BufferPool) {
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
        &raw mut (*pool).pool_mutex,
    ));
}
#[inline]
unsafe extern "C-unwind" fn get_free_fb(cm: *mut AV1_COMMON) -> i32 {
    let frame_bufs: *mut RefCntBuffer = (*(*cm).buffer_pool).frame_bufs;
    let mut i: i32 = 0;
    lock_buffer_pool((*cm).buffer_pool);
    let num_frame_bufs: i32 = (*(*cm).buffer_pool).num_frame_bufs as i32;
    i = 0;
    while i < num_frame_bufs {
        if (*frame_bufs.offset(i as isize)).ref_count == 0 {
            break;
        }
        i += 1;
    }
    if i != num_frame_bufs {
        if (*frame_bufs.offset(i as isize))
            .buf
            .use_external_reference_buffers
            != 0
        {
            let ybf: *mut YV12_BUFFER_CONFIG = &raw mut (*frame_bufs.offset(i as isize)).buf;
            (*ybf).c2rust_unnamed_4.c2rust_unnamed.y_buffer = (*ybf).store_buf_adr[0];
            (*ybf).c2rust_unnamed_4.c2rust_unnamed.u_buffer = (*ybf).store_buf_adr[1];
            (*ybf).c2rust_unnamed_4.c2rust_unnamed.v_buffer = (*ybf).store_buf_adr[2];
            (*ybf).use_external_reference_buffers = 0;
        }
        (*frame_bufs.offset(i as isize)).ref_count = 1;
    } else {
        if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
            crate::platform::ferrisma_assert_fail(
                b"0 && \"Ran out of free frame buffers. Likely a reference leak.\"\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1131 as u32,
                (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"get_free_fb\0"))
                    .as_ptr(),
            );
        } else {
        };
        i = INVALID_IDX;
    }
    unlock_buffer_pool((*cm).buffer_pool);
    return i;
}
#[inline]
unsafe extern "C-unwind" fn assign_frame_buffer_p(
    lhs_ptr: *mut *mut RefCntBuffer,
    rhs_ptr: *mut RefCntBuffer,
) {
    let old_ptr: *mut RefCntBuffer = *lhs_ptr;
    if !old_ptr.is_null() {
        if cfg!(debug_assertions) as i32 != 0 && !((*old_ptr).ref_count > 0) {
            crate::platform::ferrisma_assert_fail(
                b"old_ptr->ref_count > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1166 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"assign_frame_buffer_p\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*old_ptr).ref_count -= 1;
    }
    *lhs_ptr = rhs_ptr;
    (*rhs_ptr).ref_count += 1;
}
#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn frame_is_sframe(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == S_FRAME as i32) as i32;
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
unsafe extern "C-unwind" fn get_primary_ref_frame_buf(cm: *const AV1_COMMON) -> *mut RefCntBuffer {
    let primary_ref_frame: i32 = (*cm).features.primary_ref_frame;
    if primary_ref_frame == PRIMARY_REF_NONE {
        return 0 as *mut RefCntBuffer;
    }
    let map_idx: i32 =
        get_ref_frame_map_idx(cm, (primary_ref_frame + 1) as MV_REFERENCE_FRAME) as i32;
    return if map_idx != INVALID_IDX {
        (*cm).ref_frame_map[map_idx as usize]
    } else {
        0 as *mut RefCntBuffer
    };
}
#[inline]
unsafe extern "C-unwind" fn ensure_mv_buffer(buf: *mut RefCntBuffer, cm: *mut AV1_COMMON) {
    let buf_rows: i32 = (*buf).mi_rows;
    let buf_cols: i32 = (*buf).mi_cols;
    let mi_params: *const CommonModeInfoParams = &raw mut (*cm).mi_params;
    if ((*buf).mvs).is_null()
        || buf_rows != (*mi_params).mi_rows
        || buf_cols != (*mi_params).mi_cols
    {
        aom_free((*buf).mvs as *mut core::ffi::c_void);
        (*buf).mi_rows = (*mi_params).mi_rows;
        (*buf).mi_cols = (*mi_params).mi_cols;
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1250 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"ensure_mv_buffer\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*buf).mvs = aom_calloc(
            (((*mi_params).mi_rows + 1 >> 1) * ((*mi_params).mi_cols + 1 >> 1)) as usize,
            ::core::mem::size_of::<MV_REF>() as usize,
        ) as *mut MV_REF;
        if ((*buf).mvs).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->mvs at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1250,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->mvs\0" as *const u8 as *const core::ffi::c_char,
                );
            }
        }
        aom_free((*buf).seg_map as *mut core::ffi::c_void);
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1255 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"ensure_mv_buffer\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*buf).seg_map = aom_calloc(
            ((*mi_params).mi_rows * (*mi_params).mi_cols) as usize,
            ::core::mem::size_of::<u8>() as usize,
        ) as *mut u8;
        if ((*buf).seg_map).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->seg_map at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1255,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate buf->seg_map\0" as *const u8 as *const core::ffi::c_char,
                );
            }
        }
    }
    let mem_size: i32 = ((*mi_params).mi_rows + MAX_MIB_SIZE >> 1) * ((*mi_params).mi_stride >> 1);
    if ((*cm).tpl_mvs).is_null() || (*cm).tpl_mvs_mem_size < mem_size {
        aom_free((*cm).tpl_mvs as *mut core::ffi::c_void);
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                    as *const core::ffi::c_char,
                1264 as u32,
                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                    *b"ensure_mv_buffer\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*cm).tpl_mvs = aom_calloc(
            mem_size as usize,
            ::core::mem::size_of::<TPL_MV_REF>() as usize,
        ) as *mut TPL_MV_REF;
        if ((*cm).tpl_mvs).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cm->tpl_mvs at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/av1_common_int.h\0" as *const u8
                        as *const core::ffi::c_char,
                    1264,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cm->tpl_mvs\0" as *const u8 as *const core::ffi::c_char,
                );
            }
        }
        (*cm).tpl_mvs_mem_size = mem_size;
    }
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
unsafe extern "C-unwind" fn set_sb_size(seq_params: *mut SequenceHeader, sb_size: BLOCK_SIZE) {
    (*seq_params).sb_size = sb_size;
    (*seq_params).mib_size = mi_size_wide[(*seq_params).sb_size as usize] as i32;
    (*seq_params).mib_size_log2 = mi_size_wide_log2[(*seq_params).sb_size as usize] as i32;
}
#[inline]
extern "C-unwind" fn av1_has_optimized_scaler(
    src_width: i32,
    src_height: i32,
    dst_width: i32,
    dst_height: i32,
) -> bool {
    let has_optimized_scaler: bool = dst_width * 4 >= src_width
        && dst_height * 4 >= src_height
        && (dst_width <= src_width * 16 && dst_height <= src_height * 16)
        && 16 * dst_width % src_width == 0
        && 16 * src_width % dst_width == 0
        && 16 * dst_height % src_height == 0
        && 16 * src_height % dst_height == 0;
    return has_optimized_scaler;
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
unsafe extern "C-unwind" fn alloc_frame_mvs(cm: *mut AV1_COMMON, buf: *mut RefCntBuffer) {
    if cfg!(debug_assertions) as i32 != 0 && buf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"buf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8 as *const core::ffi::c_char,
            4088 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"alloc_frame_mvs\0"))
                .as_ptr(),
        );
    } else {
    };
    ensure_mv_buffer(buf, cm);
    (*buf).width = (*cm).width;
    (*buf).height = (*cm).height;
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
#[inline]
unsafe extern "C-unwind" fn is_one_pass_rt_params(cpi: *const AV1_COMP) -> i32 {
    return (has_no_stats_stage(cpi) != 0
        && (*cpi).oxcf.gf_cfg.lag_in_frames == 0
        && ((*cpi).oxcf.mode as i32 == REALTIME as i32 || (*cpi).svc.number_spatial_layers > 1))
        as i32;
}
#[inline]
unsafe extern "C-unwind" fn encode_show_existing_frame(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).show_existing_frame != 0
        && (!(*cm).features.error_resilient_mode
            || (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32)) as i32;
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
unsafe extern "C-unwind" fn is_frame_tpl_eligible(gf_group: *const GF_GROUP, index: u8) -> i32 {
    let update_type: FRAME_UPDATE_TYPE = (*gf_group).update_type[index as usize];
    return (update_type as i32 == ARF_UPDATE as i32
        || update_type as i32 == GF_UPDATE as i32
        || update_type as i32 == KF_UPDATE as i32) as i32;
}
#[inline]
extern "C-unwind" fn av1_pixels_to_mi(pixels: i32) -> i32 {
    return (pixels + ((1 << 3) - 1) & !((1 << 3) - 1)) >> MI_SIZE_LOG2;
}
#[inline]
extern "C-unwind" fn coded_to_superres_mi(mi_col: i32, denom: i32) -> i32 {
    return (mi_col * denom + SCALE_NUMERATOR / 2) / SCALE_NUMERATOR;
}
#[inline]
unsafe extern "C-unwind" fn combine_prior_with_tpl_boost(
    min_factor: f64,
    max_factor: f64,
    prior_boost: i32,
    tpl_boost: i32,
    frames_to_key: i32,
) -> i32 {
    let mut factor: f64 = sqrt(frames_to_key as f64);
    let range: f64 = max_factor - min_factor;
    factor = if factor < max_factor {
        factor
    } else {
        max_factor
    };
    factor = if factor > min_factor {
        factor
    } else {
        min_factor
    };
    factor -= min_factor;
    let boost: i32 =
        ((factor * prior_boost as f64 + (range - factor) * tpl_boost as f64) / range) as i32;
    return boost;
}
#[inline]
unsafe extern "C-unwind" fn release_scaled_references(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let refresh_golden: bool = if (*cpi).refresh_frame.golden_frame as i32 != 0 {
        1
    } else {
        0
    } != 0;
    let mut release_golden: bool = 1 != 0;
    let mut i: i32 = 0;
    while i < INTER_REFS_PER_FRAME as i32 {
        let buf: *mut RefCntBuffer = (*cpi).scaled_ref_buf[i as usize];
        let golden_ref: i32 = (i == GOLDEN_FRAME as i32 - 1) as i32;
        if golden_ref != 0
            && is_one_pass_rt_params(cpi) != 0
            && (*(*cpi).ppi).use_svc == 0
            && !buf.is_null()
        {
            let ref_0: *const RefCntBuffer =
                get_ref_frame_buf(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME);
            let same_resoln: bool = (*buf).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                == (*ref_0).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                && (*buf).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height
                    == (*ref_0).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
            release_golden = refresh_golden as i32 != 0 || same_resoln as i32 != 0;
        }
        if !buf.is_null() && (golden_ref == 0 || golden_ref != 0 && release_golden as i32 != 0) {
            (*buf).ref_count -= 1;
            (*cpi).scaled_ref_buf[i as usize] = 0 as *mut RefCntBuffer;
        }
        i += 1;
    }
}
static film_grain_test_vectors: [aom_film_grain_t; 16] = [
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [16, 0],
                [25, 136],
                [33, 144],
                [41, 160],
                [48, 168],
                [56, 136],
                [67, 128],
                [82, 144],
                [97, 152],
                [113, 144],
                [128, 176],
                [143, 168],
                [158, 176],
                [178, 184],
            ],
            num_y_points: 14,
            scaling_points_cb: [
                [16, 0],
                [20, 64],
                [28, 88],
                [60, 104],
                [90, 136],
                [105, 160],
                [134, 168],
                [168, 208],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 8,
            scaling_points_cr: [
                [16, 0],
                [28, 96],
                [56, 80],
                [66, 96],
                [80, 104],
                [108, 96],
                [122, 112],
                [137, 112],
                [169, 176],
                [0; 2],
            ],
            num_cr_points: 9,
            scaling_shift: 11,
            ar_coeff_lag: 2,
            ar_coeffs_y: [
                0, 0, -58, 0, 0, 0, -76, 100, -43, 0, -51, 82, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeffs_cb: [
                0, 0, -49, 0, 0, 0, -36, 22, -30, 0, -38, 7, 39, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeffs_cr: [
                0, 0, -47, 0, 0, 0, -31, 31, -25, 0, -32, 13, -100, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0,
            ],
            ar_coeff_shift: 8,
            cb_mult: 247,
            cb_luma_mult: 192,
            cb_offset: 18,
            cr_mult: 229,
            cr_luma_mult: 192,
            cr_offset: 54,
            overlap_flag: 0,
            clip_to_restricted_range: 1,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [0, 96],
                [255, 96],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2,
            scaling_points_cb: [
                [0, 64],
                [255, 64],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 2,
            scaling_points_cr: [
                [0, 64],
                [255, 64],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 2,
            scaling_shift: 11,
            ar_coeff_lag: 3,
            ar_coeffs_y: [
                4, 1, 3, 0, 1, -3, 8, -3, 7, -23, 1, -25, 0, -10, 6, -17, -4, 53, 36, 5, -5, -17,
                8, 66,
            ],
            ar_coeffs_cb: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 127,
            ],
            ar_coeffs_cr: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 127,
            ],
            ar_coeff_shift: 7,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 0,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [0, 192],
                [255, 192],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2,
            scaling_points_cb: [
                [0, 128],
                [255, 128],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 2,
            scaling_points_cr: [
                [0, 128],
                [255, 128],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 2,
            scaling_shift: 11,
            ar_coeff_lag: 3,
            ar_coeffs_y: [
                4, 1, 3, 0, 1, -3, 8, -3, 7, -23, 1, -25, 0, -10, 6, -17, -4, 53, 36, 5, -5, -17,
                8, 66,
            ],
            ar_coeffs_cb: [
                4, -7, 2, 4, 12, -12, 5, -8, 6, 8, -19, -16, 19, -10, -2, 17, -42, 58, -2, -13, 9,
                14, -36, 67, 0,
            ],
            ar_coeffs_cr: [
                4, -7, 2, 4, 12, -12, 5, -8, 6, 8, -19, -16, 19, -10, -2, 17, -42, 58, -2, -13, 9,
                14, -36, 67, 0,
            ],
            ar_coeff_shift: 7,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 1,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 1,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [16, 0],
                [24, 137],
                [53, 146],
                [63, 155],
                [78, 155],
                [107, 150],
                [122, 147],
                [136, 147],
                [166, 153],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 9,
            scaling_points_cb: [
                [16, 0],
                [20, 72],
                [27, 82],
                [33, 91],
                [69, 121],
                [95, 143],
                [108, 154],
                [134, 169],
                [147, 177],
                [0; 2],
            ],
            num_cb_points: 9,
            scaling_points_cr: [
                [16, 0],
                [24, 95],
                [54, 93],
                [65, 94],
                [79, 98],
                [109, 107],
                [124, 119],
                [139, 136],
                [169, 170],
                [0; 2],
            ],
            num_cr_points: 9,
            scaling_shift: 11,
            ar_coeff_lag: 3,
            ar_coeffs_y: [
                7, -9, 2, 4, 7, -12, 7, -18, 18, -30, -27, -42, 13, -20, 7, -18, 6, 107, 55, -2,
                -4, -9, -22, 113,
            ],
            ar_coeffs_cb: [
                -3, -1, -4, 3, -6, -2, 3, 1, -4, -10, -10, -5, -5, -3, -1, -13, -28, -25, -31, -6,
                -4, 14, -64, 66, 0,
            ],
            ar_coeffs_cr: [
                0, 4, -3, 13, 0, 1, -3, 0, -3, -10, -68, -4, -2, -5, 2, -3, -20, 62, -31, 0, -4,
                -1, -8, -29, 0,
            ],
            ar_coeff_shift: 8,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 0,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 0,
            scaling_points_y: [
                [0, 64],
                [255, 64],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2,
            scaling_points_cb: [
                [0, 96],
                [32, 90],
                [64, 83],
                [96, 76],
                [128, 68],
                [159, 59],
                [191, 48],
                [223, 34],
                [255, 0],
                [0; 2],
            ],
            num_cb_points: 9,
            scaling_points_cr: [
                [0, 0],
                [32, 34],
                [64, 48],
                [96, 59],
                [128, 68],
                [159, 76],
                [191, 83],
                [223, 90],
                [255, 96],
                [0; 2],
            ],
            num_cr_points: 9,
            scaling_shift: 11,
            ar_coeff_lag: 3,
            ar_coeffs_y: [
                4, 1, 3, 0, 1, -3, 8, -3, 7, -23, 1, -25, 0, -10, 6, -17, -4, 53, 36, 5, -5, -17,
                8, 66,
            ],
            ar_coeffs_cb: [
                -2, 2, -5, 7, -6, 4, -2, -1, 1, -2, 0, -2, 2, -3, -5, 13, -13, 6, -14, 8, -1, 18,
                -36, 58, 0,
            ],
            ar_coeffs_cr: [
                -2, -1, -3, 14, -4, -1, -3, 0, -1, 7, -31, 7, 2, 0, 1, 0, -7, 50, -8, -2, 2, 2, 2,
                -4, 0,
            ],
            ar_coeff_shift: 7,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 1,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 1063,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [0, 96],
                [20, 92],
                [39, 88],
                [59, 84],
                [78, 80],
                [98, 75],
                [118, 70],
                [137, 65],
                [157, 60],
                [177, 53],
                [196, 46],
                [216, 38],
                [235, 27],
                [255, 0],
            ],
            num_y_points: 14,
            scaling_points_cb: [
                [0, 0],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 0,
            scaling_points_cr: [
                [0, 0],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 0,
            scaling_shift: 11,
            ar_coeff_lag: 3,
            ar_coeffs_y: [
                4, 1, 3, 0, 1, -3, 8, -3, 7, -23, 1, -25, 0, -10, 6, -17, -4, 53, 36, 5, -5, -17,
                8, 66,
            ],
            ar_coeffs_cb: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeffs_cr: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeff_shift: 7,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 1,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 2754,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [0, 0],
                [20, 27],
                [39, 38],
                [59, 46],
                [78, 53],
                [98, 60],
                [118, 65],
                [137, 70],
                [157, 75],
                [177, 80],
                [196, 84],
                [216, 88],
                [235, 92],
                [255, 96],
            ],
            num_y_points: 14,
            scaling_points_cb: [
                [0, 0],
                [255, 0],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 2,
            scaling_points_cr: [
                [0, 0],
                [255, 0],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 2,
            scaling_shift: 11,
            ar_coeff_lag: 3,
            ar_coeffs_y: [
                4, 1, 3, 0, 1, -3, 8, -3, 7, -23, 1, -25, 0, -10, 6, -17, -4, 53, 36, 5, -5, -17,
                8, 66,
            ],
            ar_coeffs_cb: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeffs_cr: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeff_shift: 7,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 1,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [0, 96],
                [255, 96],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2,
            scaling_points_cb: [
                [0, 62],
                [255, 62],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 2,
            scaling_points_cr: [
                [0, 62],
                [255, 62],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 2,
            scaling_shift: 11,
            ar_coeff_lag: 3,
            ar_coeffs_y: [
                4, 1, 3, 0, 1, -3, 8, -3, 7, -23, 1, -25, 0, -10, 6, -17, -4, 53, 36, 5, -5, -17,
                8, 66,
            ],
            ar_coeffs_cb: [
                0, -2, -2, 8, 5, -1, 1, -1, 5, 16, -33, -9, 6, -1, -3, 10, -47, 63, 0, -15, 3, 11,
                -42, 75, -69,
            ],
            ar_coeffs_cr: [
                1, -1, -1, 9, 5, 0, 1, -1, 5, 15, -32, -10, 8, -2, -4, 11, -46, 62, 1, -16, 3, 13,
                -43, 75, -55,
            ],
            ar_coeff_shift: 7,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 0,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 0,
            scaling_points_y: [
                [0, 48],
                [255, 48],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2,
            scaling_points_cb: [
                [0, 32],
                [255, 32],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 2,
            scaling_points_cr: [
                [0, 32],
                [255, 32],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 2,
            scaling_shift: 10,
            ar_coeff_lag: 2,
            ar_coeffs_y: [
                10, -30, -20, -39, 1, -24, 12, 103, 60, -9, -24, 113, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0,
            ],
            ar_coeffs_cb: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 127, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeffs_cr: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 127, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeff_shift: 8,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 0,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [0, 48],
                [255, 48],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2,
            scaling_points_cb: [
                [0, 32],
                [255, 32],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 2,
            scaling_points_cr: [
                [0, 32],
                [255, 32],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 2,
            scaling_shift: 10,
            ar_coeff_lag: 2,
            ar_coeffs_y: [
                10, -30, -20, -39, 1, -24, 12, 103, 60, -9, -24, 113, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0,
            ],
            ar_coeffs_cb: [
                -7, -6, -48, -22, 2, -3, -45, 73, -11, -26, -52, 76, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0,
            ],
            ar_coeffs_cr: [
                -7, -6, -48, -22, 2, -3, -45, 73, -11, -26, -52, 76, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0,
            ],
            ar_coeff_shift: 8,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 0,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 0,
            scaling_points_y: [
                [0, 32],
                [255, 32],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2,
            scaling_points_cb: [
                [0, 48],
                [32, 45],
                [64, 42],
                [96, 38],
                [128, 34],
                [159, 29],
                [191, 24],
                [223, 17],
                [255, 0],
                [0; 2],
            ],
            num_cb_points: 9,
            scaling_points_cr: [
                [0, 0],
                [32, 17],
                [64, 24],
                [96, 29],
                [128, 34],
                [159, 38],
                [191, 42],
                [223, 45],
                [255, 48],
                [0; 2],
            ],
            num_cr_points: 9,
            scaling_shift: 10,
            ar_coeff_lag: 3,
            ar_coeffs_y: [
                7, -9, 2, 4, 7, -12, 7, -18, 18, -30, -27, -42, 13, -20, 7, -18, 6, 107, 55, -2,
                -4, -9, -22, 113,
            ],
            ar_coeffs_cb: [
                -3, -1, -4, 3, -6, -2, 3, 1, -4, -10, -10, -5, -5, -3, -1, -13, -28, -25, -31, -6,
                -4, 14, -64, 66, 0,
            ],
            ar_coeffs_cr: [
                0, 4, -3, 13, 0, 1, -3, 0, -3, -10, -68, -4, -2, -5, 2, -3, -20, 62, -31, 0, -4,
                -1, -8, -29, 0,
            ],
            ar_coeff_shift: 8,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 1,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 1357,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [16, 0],
                [24, 49],
                [39, 69],
                [46, 84],
                [53, 91],
                [63, 100],
                [78, 114],
                [92, 134],
                [164, 139],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 9,
            scaling_points_cb: [
                [16, 0],
                [20, 31],
                [26, 42],
                [33, 54],
                [40, 65],
                [47, 72],
                [56, 85],
                [84, 123],
                [152, 157],
                [0; 2],
            ],
            num_cb_points: 9,
            scaling_points_cr: [
                [16, 0],
                [25, 14],
                [39, 33],
                [47, 40],
                [54, 47],
                [64, 62],
                [79, 76],
                [94, 83],
                [167, 101],
                [0; 2],
            ],
            num_cr_points: 9,
            scaling_shift: 10,
            ar_coeff_lag: 2,
            ar_coeffs_y: [
                0, 0, -58, 0, 0, 0, -76, 100, -43, 0, -51, 82, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeffs_cb: [
                0, 0, -49, 0, 0, 0, -36, 22, -30, 0, -38, 7, 39, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeffs_cr: [
                0, 0, -47, 0, 0, 0, -31, 31, -25, 0, -32, 13, -100, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0,
            ],
            ar_coeff_shift: 8,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 0,
            clip_to_restricted_range: 0,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [0, 48],
                [20, 46],
                [39, 44],
                [59, 42],
                [78, 40],
                [98, 38],
                [118, 35],
                [137, 33],
                [157, 30],
                [177, 27],
                [196, 23],
                [216, 19],
                [235, 13],
                [255, 0],
            ],
            num_y_points: 14,
            scaling_points_cb: [
                [0, 0],
                [255, 0],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 0,
            scaling_points_cr: [
                [0, 0],
                [255, 0],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 0,
            scaling_shift: 10,
            ar_coeff_lag: 2,
            ar_coeffs_y: [
                10, -30, -20, -39, 1, -24, 12, 103, 60, -9, -24, 113, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0,
            ],
            ar_coeffs_cb: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeffs_cr: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeff_shift: 8,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 0,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [0, 0],
                [20, 13],
                [39, 19],
                [59, 23],
                [78, 27],
                [98, 30],
                [118, 33],
                [137, 35],
                [157, 38],
                [177, 40],
                [196, 42],
                [216, 44],
                [235, 46],
                [255, 48],
            ],
            num_y_points: 14,
            scaling_points_cb: [
                [0, 0],
                [255, 0],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 0,
            scaling_points_cr: [
                [0, 0],
                [255, 0],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 0,
            scaling_shift: 10,
            ar_coeff_lag: 2,
            ar_coeffs_y: [
                10, -30, -20, -39, 1, -24, 12, 103, 60, -9, -24, 113, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0,
            ],
            ar_coeffs_cb: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeffs_cr: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeff_shift: 8,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 1,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [0, 96],
                [255, 96],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 1,
            scaling_points_cb: [
                [0, 96],
                [255, 96],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 0,
            scaling_points_cr: [
                [0, 96],
                [255, 96],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 0,
            scaling_shift: 11,
            ar_coeff_lag: 2,
            ar_coeffs_y: [
                5, -15, -10, -19, 0, -12, 6, 51, 30, -5, -12, 56, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0,
            ],
            ar_coeffs_cb: [
                2, 2, -24, -5, 1, 1, -18, 37, -2, 0, -15, 39, -70, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0,
            ],
            ar_coeffs_cr: [
                2, 3, -24, -5, -1, 0, -18, 38, -2, 0, -15, 39, -55, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0,
            ],
            ar_coeff_shift: 7,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 0,
            bit_depth: 8,
            chroma_scaling_from_luma: 1,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [16, 0],
                [58, 126],
                [87, 120],
                [97, 122],
                [112, 125],
                [126, 131],
                [141, 139],
                [199, 153],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 8,
            scaling_points_cb: [
                [16, 0],
                [59, 68],
                [66, 76],
                [73, 82],
                [79, 85],
                [86, 86],
                [151, 95],
                [192, 101],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 8,
            scaling_points_cr: [
                [16, 0],
                [59, 64],
                [89, 80],
                [99, 86],
                [114, 90],
                [129, 93],
                [144, 97],
                [203, 85],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 8,
            scaling_shift: 10,
            ar_coeff_lag: 3,
            ar_coeffs_y: [
                4, 1, 3, 0, 1, -3, 8, -3, 7, -23, 1, -25, 0, -10, 6, -17, -4, 53, 36, 5, -5, -17,
                8, 66,
            ],
            ar_coeffs_cb: [
                0, -2, -2, 8, 5, -1, 1, -1, 5, 16, -33, -9, 6, -1, -3, 10, -47, 63, 0, -15, 3, 11,
                -42, 75, -69,
            ],
            ar_coeffs_cr: [
                1, -1, -1, 9, 5, 0, 1, -1, 5, 15, -32, -10, 8, -2, -4, 11, -46, 62, 1, -16, 3, 13,
                -43, 75, -55,
            ],
            ar_coeff_shift: 7,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 0,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 2,
            random_seed: 45231,
        };
        init
    },
];
#[inline]
unsafe extern "C-unwind" fn av1_get_gfu_boost_projection_factor(
    min_factor: f64,
    max_factor: f64,
    frame_count: i32,
) -> f64 {
    let mut factor: f64 = sqrt(frame_count as f64);
    factor = if factor < max_factor {
        factor
    } else {
        max_factor
    };
    factor = if factor > min_factor {
        factor
    } else {
        min_factor
    };
    factor = 200.0f64 + 10.0f64 * factor;
    return factor;
}
#[inline]
unsafe extern "C-unwind" fn get_gfu_boost_from_r0_lap(
    min_factor: f64,
    max_factor: f64,
    r0: f64,
    frames_to_key: i32,
) -> i32 {
    let factor: f64 = av1_get_gfu_boost_projection_factor(min_factor, max_factor, frames_to_key);
    let boost: i32 = rint(factor / r0) as i32;
    return boost;
}
pub const MIN_BOOST_COMBINE_FACTOR: f64 = 4.0f64;
pub const MAX_BOOST_COMBINE_FACTOR: f64 = 12.0f64;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_default_tx_type_probs")]
pub static default_tx_type_probs: [[[i32; 16]; 19]; 7] = [
    [
        [221, 189, 214, 292, 0, 0, 0, 0, 0, 2, 38, 68, 0, 0, 0, 0],
        [262, 203, 216, 239, 0, 0, 0, 0, 0, 1, 37, 66, 0, 0, 0, 0],
        [315, 231, 239, 226, 0, 0, 0, 0, 0, 13, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [222, 188, 214, 287, 0, 0, 0, 0, 0, 2, 50, 61, 0, 0, 0, 0],
        [256, 182, 205, 282, 0, 0, 0, 0, 0, 2, 21, 76, 0, 0, 0, 0],
        [281, 214, 217, 222, 0, 0, 0, 0, 0, 1, 48, 41, 0, 0, 0, 0],
        [263, 194, 225, 225, 0, 0, 0, 0, 0, 2, 15, 100, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [170, 192, 242, 293, 0, 0, 0, 0, 0, 1, 68, 58, 0, 0, 0, 0],
        [199, 210, 213, 291, 0, 0, 0, 0, 0, 1, 14, 96, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    ],
    [
        [
            106, 69, 107, 278, 9, 15, 20, 45, 49, 23, 23, 88, 36, 74, 25, 57,
        ],
        [
            105, 72, 81, 98, 45, 49, 47, 50, 56, 72, 30, 81, 33, 95, 27, 83,
        ],
        [
            211, 105, 109, 120, 57, 62, 43, 49, 52, 58, 42, 116, 0, 0, 0, 0,
        ],
        [1008, 0, 0, 0, 0, 0, 0, 0, 0, 16, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [
            131, 57, 98, 172, 19, 40, 37, 64, 69, 22, 41, 52, 51, 77, 35, 59,
        ],
        [
            176, 83, 93, 202, 22, 24, 28, 47, 50, 16, 12, 93, 26, 76, 17, 59,
        ],
        [
            136, 72, 89, 95, 46, 59, 47, 56, 61, 68, 35, 51, 32, 82, 26, 69,
        ],
        [
            122, 80, 87, 105, 49, 47, 46, 46, 57, 52, 13, 90, 19, 103, 15, 93,
        ],
        [1009, 0, 0, 0, 0, 0, 0, 0, 0, 15, 0, 0, 0, 0, 0, 0],
        [1011, 0, 0, 0, 0, 0, 0, 0, 0, 13, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [
            202, 20, 84, 114, 14, 60, 41, 79, 99, 21, 41, 15, 50, 84, 34, 66,
        ],
        [
            196, 44, 23, 72, 30, 22, 28, 57, 67, 13, 4, 165, 15, 148, 9, 131,
        ],
        [882, 0, 0, 0, 0, 0, 0, 0, 0, 142, 0, 0, 0, 0, 0, 0],
        [840, 0, 0, 0, 0, 0, 0, 0, 0, 184, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    ],
    [
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
    ],
    [
        [
            213, 110, 141, 269, 12, 16, 15, 19, 21, 11, 38, 68, 22, 29, 16, 24,
        ],
        [
            216, 119, 128, 143, 38, 41, 26, 30, 31, 30, 42, 70, 23, 36, 19, 32,
        ],
        [
            367, 149, 154, 154, 38, 35, 17, 21, 21, 10, 22, 36, 0, 0, 0, 0,
        ],
        [1022, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [
            219, 96, 127, 191, 21, 40, 25, 32, 34, 18, 45, 45, 33, 39, 26, 33,
        ],
        [
            296, 99, 122, 198, 23, 21, 19, 24, 25, 13, 20, 64, 23, 32, 18, 27,
        ],
        [
            275, 128, 142, 143, 35, 48, 23, 30, 29, 18, 42, 36, 18, 23, 14, 20,
        ],
        [
            239, 132, 166, 175, 36, 27, 19, 21, 24, 14, 13, 85, 9, 31, 8, 25,
        ],
        [1022, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0],
        [1022, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [
            309, 25, 79, 59, 25, 80, 34, 53, 61, 25, 49, 23, 43, 64, 36, 59,
        ],
        [
            270, 57, 40, 54, 50, 42, 41, 53, 56, 28, 17, 81, 45, 86, 34, 70,
        ],
        [1005, 0, 0, 0, 0, 0, 0, 0, 0, 19, 0, 0, 0, 0, 0, 0],
        [992, 0, 0, 0, 0, 0, 0, 0, 0, 32, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    ],
    [
        [
            133, 63, 55, 83, 57, 87, 58, 72, 68, 16, 24, 35, 29, 105, 25, 114,
        ],
        [
            131, 75, 74, 60, 71, 77, 65, 66, 73, 33, 21, 79, 20, 83, 18, 78,
        ],
        [276, 95, 82, 58, 86, 93, 63, 60, 64, 17, 38, 92, 0, 0, 0, 0],
        [1006, 0, 0, 0, 0, 0, 0, 0, 0, 18, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [
            147, 49, 75, 78, 50, 97, 60, 67, 76, 17, 42, 35, 31, 93, 27, 80,
        ],
        [
            157, 49, 58, 75, 61, 52, 56, 67, 69, 12, 15, 79, 24, 119, 11, 120,
        ],
        [
            178, 69, 83, 77, 69, 85, 72, 77, 77, 20, 35, 40, 25, 48, 23, 46,
        ],
        [
            174, 55, 64, 57, 73, 68, 62, 61, 75, 15, 12, 90, 17, 99, 16, 86,
        ],
        [1008, 0, 0, 0, 0, 0, 0, 0, 0, 16, 0, 0, 0, 0, 0, 0],
        [1018, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [
            266, 31, 63, 64, 21, 52, 39, 54, 63, 30, 52, 31, 48, 89, 46, 75,
        ],
        [
            272, 26, 32, 44, 29, 31, 32, 53, 51, 13, 13, 88, 22, 153, 16, 149,
        ],
        [923, 0, 0, 0, 0, 0, 0, 0, 0, 101, 0, 0, 0, 0, 0, 0],
        [969, 0, 0, 0, 0, 0, 0, 0, 0, 55, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    ],
    [
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
    ],
    [
        [
            158, 92, 125, 298, 12, 15, 20, 29, 31, 12, 29, 67, 34, 44, 23, 35,
        ],
        [
            147, 94, 103, 123, 45, 48, 38, 41, 46, 48, 37, 78, 33, 63, 27, 53,
        ],
        [
            268, 126, 125, 136, 54, 53, 31, 38, 38, 33, 35, 87, 0, 0, 0, 0,
        ],
        [1018, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [
            159, 72, 103, 194, 20, 35, 37, 50, 56, 21, 39, 40, 51, 61, 38, 48,
        ],
        [
            259, 86, 95, 188, 32, 20, 25, 34, 37, 13, 12, 85, 25, 53, 17, 43,
        ],
        [
            189, 99, 113, 123, 45, 59, 37, 46, 48, 44, 39, 41, 31, 47, 26, 37,
        ],
        [
            175, 110, 113, 128, 58, 38, 33, 33, 43, 29, 13, 100, 14, 68, 12, 57,
        ],
        [1017, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0],
        [1019, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [
            208, 22, 84, 101, 21, 59, 44, 70, 90, 25, 59, 13, 64, 67, 49, 48,
        ],
        [
            277, 52, 32, 63, 43, 26, 33, 48, 54, 11, 6, 130, 18, 119, 11, 101,
        ],
        [963, 0, 0, 0, 0, 0, 0, 0, 0, 61, 0, 0, 0, 0, 0, 0],
        [979, 0, 0, 0, 0, 0, 0, 0, 0, 45, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    ],
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_default_obmc_probs")]
pub static default_obmc_probs: [[i32; 22]; 7] = [
    [
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0, 0, 0, 106, 90, 90, 97, 67, 59, 70, 28, 30, 38, 16, 16, 16, 0, 0, 44, 50, 26, 25,
    ],
    [
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0, 0, 0, 98, 93, 97, 68, 82, 85, 33, 30, 33, 16, 16, 16, 16, 0, 0, 43, 37, 26, 16,
    ],
    [
        0, 0, 0, 91, 80, 76, 78, 55, 49, 24, 16, 16, 16, 16, 16, 16, 0, 0, 29, 45, 16, 38,
    ],
    [
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0, 0, 0, 103, 89, 89, 89, 62, 63, 76, 34, 35, 32, 19, 16, 16, 0, 0, 49, 55, 29, 19,
    ],
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_default_warped_probs")]
pub static default_warped_probs: [i32; 7] = [64, 64, 64, 64, 64, 64, 64];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_default_switchable_interp_probs"
)]
pub static default_switchable_interp_probs: [[[i32; 3]; 16]; 7] = [
    [
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
    ],
    [
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
    ],
    [
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
    ],
    [
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
    ],
    [
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
    ],
    [
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
    ],
    [
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
    ],
];
unsafe extern "C-unwind" fn configure_static_seg_features(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let rc: *const RATE_CONTROL = &raw mut (*cpi).rc;
    let seg: *mut segmentation = &raw mut (*cm).seg;
    let mut avg_q: f64 = 0.;
    avg_q = (*(*cpi).ppi).p_rc.avg_q;
    let high_q: i32 = (avg_q > 48.0f64) as i32;
    let mut qi_delta: i32 = 0;
    if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32 {
        memset(
            (*cpi).enc_seg.map as *mut core::ffi::c_void,
            0,
            ((*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols) as usize,
        );
        (*seg).update_map = 0 as u8;
        (*seg).update_data = 0 as u8;
        av1_disable_segmentation(seg);
        av1_clearall_segfeatures(seg);
    } else if (*cpi).refresh_frame.alt_ref_frame {
        memset(
            (*cpi).enc_seg.map as *mut core::ffi::c_void,
            0,
            ((*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols) as usize,
        );
        (*seg).update_map = 0 as u8;
        (*seg).update_data = 0 as u8;
        av1_disable_segmentation(seg);
        av1_clearall_segfeatures(seg);
        if (*seg).enabled != 0 {
            (*seg).update_map = 1 as u8;
            (*seg).update_data = 1 as u8;
            qi_delta =
                av1_compute_qdelta(rc, avg_q, avg_q * 0.875f64, (*(*cm).seq_params).bit_depth);
            av1_set_segdata(
                seg,
                1,
                SEG_LVL_ALT_Q as i32 as SEG_LVL_FEATURES,
                qi_delta - 2,
            );
            av1_set_segdata(seg, 1, SEG_LVL_ALT_LF_Y_H as i32 as SEG_LVL_FEATURES, -2);
            av1_set_segdata(seg, 1, SEG_LVL_ALT_LF_Y_V as i32 as SEG_LVL_FEATURES, -2);
            av1_set_segdata(seg, 1, SEG_LVL_ALT_LF_U as i32 as SEG_LVL_FEATURES, -2);
            av1_set_segdata(seg, 1, SEG_LVL_ALT_LF_V as i32 as SEG_LVL_FEATURES, -2);
            av1_enable_segfeature(seg, 1, SEG_LVL_ALT_LF_Y_H as i32 as SEG_LVL_FEATURES);
            av1_enable_segfeature(seg, 1, SEG_LVL_ALT_LF_Y_V as i32 as SEG_LVL_FEATURES);
            av1_enable_segfeature(seg, 1, SEG_LVL_ALT_LF_U as i32 as SEG_LVL_FEATURES);
            av1_enable_segfeature(seg, 1, SEG_LVL_ALT_LF_V as i32 as SEG_LVL_FEATURES);
            av1_enable_segfeature(seg, 1, SEG_LVL_ALT_Q as i32 as SEG_LVL_FEATURES);
        }
    } else if (*seg).enabled != 0 {
        if (*rc).frames_since_golden == 0 {
            av1_disable_segmentation(seg);
            memset(
                (*cpi).enc_seg.map as *mut core::ffi::c_void,
                0,
                ((*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols) as usize,
            );
            (*seg).update_map = 0 as u8;
            (*seg).update_data = 0 as u8;
            av1_clearall_segfeatures(seg);
        } else if (*rc).is_src_frame_alt_ref != 0 {
            av1_enable_segfeature(seg, 0, SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES);
            av1_enable_segfeature(seg, 1, SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES);
            av1_clear_segdata(seg, 0, SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES);
            av1_set_segdata(
                seg,
                0,
                SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
                ALTREF_FRAME as i32,
            );
            av1_clear_segdata(seg, 1, SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES);
            av1_set_segdata(
                seg,
                1,
                SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
                ALTREF_FRAME as i32,
            );
            if high_q != 0 {
                av1_enable_segfeature(seg, 0, SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES);
                av1_enable_segfeature(seg, 1, SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES);
            }
            (*seg).update_data = 1 as u8;
        } else {
            (*seg).update_map = 0 as u8;
            (*seg).update_data = 0 as u8;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_apply_roi_map")]
pub unsafe extern "C-unwind" fn av1_apply_roi_map(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let seg: *mut segmentation = &raw mut (*cm).seg;
    let seg_map: *mut u8 = (*cpi).enc_seg.map as *mut u8;
    let roi: *mut aom_roi_map_t = &raw mut (*cpi).roi;
    let delta_q: *const i32 = ((*roi).delta_q).as_mut_ptr();
    let delta_lf: *const i32 = ((*roi).delta_lf).as_mut_ptr();
    let skip: *const i32 = ((*roi).skip).as_mut_ptr();
    let mut ref_frame: [i32; 8] = [0; 8];
    let mut internal_delta_q: [i32; 8] = [0; 8];
    let mut skip_enabled: i32 = 0;
    let mut qindex: i32 = (*cm).quant_params.base_qindex;
    if (*roi).enabled == 0
        || (*cpi).active_map.enabled != 0
        || (*cpi).oxcf.speed < 7
        || (*cpi).oxcf.mode as i32 != REALTIME as i32
    {
        (*roi).enabled = 0 as u8;
        (*roi).delta_qp_enabled = 0;
        (*roi).reference_enabled = 0;
        return;
    }
    memcpy(
        &raw mut ref_frame as *mut [i32; 8] as *mut core::ffi::c_void,
        ((*roi).ref_frame).as_mut_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[i32; 8]>() as usize,
    );
    (*roi).reference_enabled = 0;
    (*roi).delta_qp_enabled = 0;
    av1_enable_segmentation(seg);
    av1_clearall_segfeatures(seg);
    memcpy(
        seg_map as *mut core::ffi::c_void,
        (*roi).roi_map as *const core::ffi::c_void,
        ((*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols) as usize,
    );
    let mut i: i32 = 0;
    while i < MAX_SEGMENTS {
        av1_disable_segfeature(seg, i, SEG_LVL_ALT_Q as i32 as SEG_LVL_FEATURES);
        av1_disable_segfeature(seg, i, SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES);
        av1_disable_segfeature(seg, i, SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES);
        av1_disable_segfeature(seg, i, SEG_LVL_ALT_LF_Y_H as i32 as SEG_LVL_FEATURES);
        av1_disable_segfeature(seg, i, SEG_LVL_ALT_LF_Y_V as i32 as SEG_LVL_FEATURES);
        av1_disable_segfeature(seg, i, SEG_LVL_ALT_LF_U as i32 as SEG_LVL_FEATURES);
        av1_disable_segfeature(seg, i, SEG_LVL_ALT_LF_V as i32 as SEG_LVL_FEATURES);
        internal_delta_q[i as usize] = av1_quantizer_to_qindex(abs(*delta_q.offset(i as isize)));
        if *delta_q.offset(i as isize) < 0 {
            internal_delta_q[i as usize] = -internal_delta_q[i as usize];
        }
        if qindex + internal_delta_q[i as usize] <= (*cpi).rc.best_quality {
            internal_delta_q[i as usize] = (if 1 > (*cpi).rc.best_quality {
                1
            } else {
                (*cpi).rc.best_quality
            }) - qindex;
        }
        if qindex + internal_delta_q[i as usize] > (*cpi).rc.worst_quality {
            internal_delta_q[i as usize] = (*cpi).rc.worst_quality - (*cm).quant_params.base_qindex;
        }
        if internal_delta_q[i as usize] != 0 {
            av1_enable_segfeature(seg, i, SEG_LVL_ALT_Q as i32 as SEG_LVL_FEATURES);
            av1_set_segdata(
                seg,
                i,
                SEG_LVL_ALT_Q as i32 as SEG_LVL_FEATURES,
                internal_delta_q[i as usize],
            );
            (*roi).delta_qp_enabled = 1;
            qindex = (*cm).quant_params.base_qindex + internal_delta_q[i as usize];
        }
        if *delta_lf.offset(i as isize) != 0 {
            return;
        }
        if *skip.offset(i as isize) != 0 && frame_is_intra_only(cm) == 0 {
            av1_enable_segfeature(seg, i, SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES);
            av1_enable_segfeature(seg, i, SEG_LVL_ALT_LF_Y_H as i32 as SEG_LVL_FEATURES);
            av1_enable_segfeature(seg, i, SEG_LVL_ALT_LF_Y_V as i32 as SEG_LVL_FEATURES);
            av1_enable_segfeature(seg, i, SEG_LVL_ALT_LF_U as i32 as SEG_LVL_FEATURES);
            av1_enable_segfeature(seg, i, SEG_LVL_ALT_LF_V as i32 as SEG_LVL_FEATURES);
            av1_set_segdata(
                seg,
                i,
                SEG_LVL_ALT_LF_Y_H as i32 as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            av1_set_segdata(
                seg,
                i,
                SEG_LVL_ALT_LF_Y_V as i32 as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            av1_set_segdata(
                seg,
                i,
                SEG_LVL_ALT_LF_U as i32 as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            av1_set_segdata(
                seg,
                i,
                SEG_LVL_ALT_LF_V as i32 as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            skip_enabled = 1;
        }
        if ref_frame[i as usize] >= 0 && frame_is_intra_only(cm) == 0 {
            if ref_frame[i as usize] == LAST_FRAME as i32
                && (*cpi).ref_frame_flags & AOM_LAST_FLAG as i32 != 0
                || ref_frame[i as usize] == GOLDEN_FRAME as i32
                    && (*cpi).ref_frame_flags & AOM_GOLD_FLAG as i32 != 0
                || ref_frame[i as usize] == ALTREF_FRAME as i32
                    && (*cpi).ref_frame_flags & AOM_ALT_FLAG as i32 != 0
            {
                av1_enable_segfeature(seg, i, SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES);
                av1_set_segdata(
                    seg,
                    i,
                    SEG_LVL_REF_FRAME as i32 as SEG_LVL_FEATURES,
                    ref_frame[i as usize],
                );
                (*roi).reference_enabled = 1;
            }
        }
        i += 1;
    }
    if (*roi).delta_qp_enabled != 0 || skip_enabled != 0 || (*roi).reference_enabled != 0 {
        (*roi).enabled = 1 as u8;
        if (*roi).delta_qp_enabled != 0 {
            (*roi).rdmult_delta_qp = av1_compute_rd_mult(
                qindex,
                (*(*cm).seq_params).bit_depth,
                (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize],
                0,
                15,
                INTER_FRAME as i32 as FRAME_TYPE,
                (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
                is_stat_consumption_stage(cpi),
                (*cpi).oxcf.tune_cfg.tuning,
                (*cpi).oxcf.mode,
            );
        }
    } else {
        av1_disable_segmentation(seg);
        (*roi).enabled = 0 as u8;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_apply_active_map")]
pub unsafe extern "C-unwind" fn av1_apply_active_map(cpi: *mut AV1_COMP) {
    let seg: *mut segmentation = &raw mut (*cpi).common.seg;
    let seg_map: *mut u8 = (*cpi).enc_seg.map as *mut u8;
    let active_map: *const u8 = (*cpi).active_map.map;
    if cfg!(debug_assertions) as i32 != 0 && !(0 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"AM_SEGMENT_ID_ACTIVE == CR_SEGMENT_ID_BASE\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8 as *const core::ffi::c_char,
            543 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_apply_active_map\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if frame_is_intra_only(&raw mut (*cpi).common) != 0 || (*cpi).rc.percent_blocks_inactive == 0 {
        (*cpi).active_map.enabled = 0;
        (*cpi).active_map.update = 1;
    }
    if (*cpi).active_map.update != 0 {
        if (*cpi).active_map.enabled != 0 {
            let num_mis: i32 = (*cpi).common.mi_params.mi_rows * (*cpi).common.mi_params.mi_cols;
            memcpy(
                seg_map as *mut core::ffi::c_void,
                active_map as *const core::ffi::c_void,
                (::core::mem::size_of::<u8>() as usize).wrapping_mul(num_mis as usize),
            );
            av1_enable_segmentation(seg);
            av1_enable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_Y_H as i32 as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_Y_V as i32 as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_U as i32 as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_V as i32 as SEG_LVL_FEATURES,
            );
            av1_set_segdata(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_Y_H as i32 as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            av1_set_segdata(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_Y_V as i32 as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            av1_set_segdata(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_U as i32 as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            av1_set_segdata(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_V as i32 as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
        } else {
            av1_disable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_SKIP as i32 as SEG_LVL_FEATURES,
            );
            av1_disable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_Y_H as i32 as SEG_LVL_FEATURES,
            );
            av1_disable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_Y_V as i32 as SEG_LVL_FEATURES,
            );
            av1_disable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_U as i32 as SEG_LVL_FEATURES,
            );
            av1_disable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_V as i32 as SEG_LVL_FEATURES,
            );
            if (*seg).enabled != 0 {
                (*seg).update_data = 1 as u8;
                (*seg).update_map = 1 as u8;
            }
        }
        (*cpi).active_map.update = 0;
    }
}
unsafe extern "C-unwind" fn process_tpl_stats_frame(cpi: *mut AV1_COMP) {
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*gf_group).size > 0) || ((*cpi).gf_frame_index as i32) < (*gf_group).size)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(gf_group->size > 0, cpi->gf_frame_index < gf_group->size)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8 as *const core::ffi::c_char,
            593 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"process_tpl_stats_frame\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let tpl_idx: i32 = (*cpi).gf_frame_index as i32;
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let tpl_frame: *mut TplDepFrame =
        &raw mut *((*tpl_data).tpl_frame).offset(tpl_idx as isize) as *mut TplDepFrame;
    let tpl_stats: *mut TplDepStats = (*tpl_frame).tpl_stats_ptr;
    if (*tpl_frame).is_valid != 0 {
        let tpl_stride: i32 = (*tpl_frame).stride;
        let mut intra_cost_base: f64 = 0 as f64;
        let mut mc_dep_cost_base: f64 = 0 as f64;
        let mut cbcmp_base: f64 = 1 as f64;
        let step: i32 = 1 << (*tpl_data).tpl_stats_block_mis_log2 as i32;
        let row_step: i32 = step;
        let col_step_sr: i32 =
            coded_to_superres_mi(step, (*cm).superres_scale_denominator as i32) as i32;
        let mi_cols_sr: i32 = av1_pixels_to_mi((*cm).superres_upscaled_width) as i32;
        let mut row: i32 = 0;
        while row < (*cm).mi_params.mi_rows {
            let mut col: i32 = 0;
            while col < mi_cols_sr {
                let this_stats: *mut TplDepStats =
                    &raw mut *tpl_stats.offset((av1_tpl_ptr_pos
                        as unsafe extern "C-unwind" fn(i32, i32, i32, u8) -> i32)(
                        row,
                        col,
                        tpl_stride,
                        (*tpl_data).tpl_stats_block_mis_log2,
                    ) as isize) as *mut TplDepStats;
                let cbcmp: f64 = (*this_stats).srcrf_dist as f64;
                let mc_dep_delta: i64 = ((*this_stats).mc_dep_rate
                    * (*tpl_frame).base_rdmult as i64
                    + (1 << 9 >> 1) as i64
                    >> 9)
                    + (*this_stats).mc_dep_dist * (1 << RDDIV_BITS) as i64;
                let dist_scaled: f64 = ((*this_stats).recrf_dist << RDDIV_BITS) as f64;
                intra_cost_base += log(dist_scaled) * cbcmp;
                mc_dep_cost_base += log(dist_scaled + mc_dep_delta as f64) * cbcmp;
                cbcmp_base += cbcmp;
                col += col_step_sr;
            }
            row += row_step;
        }
        if mc_dep_cost_base == 0 as f64 {
            (*tpl_frame).is_valid = 0 as u8;
        } else {
            (*cpi).rd.r0 = exp((intra_cost_base - mc_dep_cost_base) / cbcmp_base);
            if is_frame_tpl_eligible(gf_group, (*cpi).gf_frame_index as u8) != 0 {
                if (*(*cpi).ppi).lap_enabled != 0 {
                    let min_boost_factor: f64 =
                        sqrt((*(*cpi).ppi).p_rc.baseline_gf_interval as f64);
                    let gfu_boost: i32 = get_gfu_boost_from_r0_lap(
                        min_boost_factor,
                        MAX_GFUBOOST_FACTOR,
                        (*cpi).rd.r0,
                        (*(*cpi).ppi).p_rc.num_stats_required_for_gfu_boost,
                    ) as i32;
                    (*(*cpi).ppi).p_rc.gfu_boost = combine_prior_with_tpl_boost(
                        min_boost_factor,
                        MAX_BOOST_COMBINE_FACTOR,
                        (*(*cpi).ppi).p_rc.gfu_boost,
                        gfu_boost,
                        (*(*cpi).ppi).p_rc.num_stats_used_for_gfu_boost,
                    );
                } else {
                    let gfu_boost_0: i32 =
                        (200.0f64 * (*(*cpi).ppi).tpl_data.r0_adjust_factor / (*cpi).rd.r0) as i32;
                    if (*cpi).oxcf.algo_cfg.sharpness == 3
                        && (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32
                            != KF_UPDATE as i32
                    {
                        (*(*cpi).ppi).p_rc.gfu_boost = gfu_boost_0;
                        let rc: *mut RATE_CONTROL = &raw mut (*cpi).rc;
                        let p_rc: *mut PRIMARY_RATE_CONTROL = &raw mut (*(*cpi).ppi).p_rc;
                        av1_gop_bit_allocation(
                            cpi,
                            rc,
                            gf_group,
                            ((*rc).frames_since_key == 0) as i32,
                            ((*gf_group).arf_index != -1) as i32,
                            (*p_rc).gf_group_bits,
                        );
                        av1_setup_target_rate(cpi);
                    } else {
                        (*(*cpi).ppi).p_rc.gfu_boost = combine_prior_with_tpl_boost(
                            MIN_BOOST_COMBINE_FACTOR,
                            MAX_BOOST_COMBINE_FACTOR,
                            (*(*cpi).ppi).p_rc.gfu_boost,
                            gfu_boost_0,
                            (*cpi).rc.frames_to_key,
                        );
                    }
                }
            }
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_size_dependent_vars"
)]
pub unsafe extern "C-unwind" fn av1_set_size_dependent_vars(
    cpi: *mut AV1_COMP,
    q: *mut i32,
    bottom_index: *mut i32,
    top_index: *mut i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    av1_set_speed_features_framesize_dependent(cpi as *mut AV1_COMP, (*cpi).speed);
    let gf_group: *mut GF_GROUP = &raw mut (*(*cpi).ppi).gf_group;
    if (*cpi).oxcf.algo_cfg.enable_tpl_model as i32 != 0
        && av1_tpl_stats_ready(
            &raw mut (*(*cpi).ppi).tpl_data,
            (*cpi).gf_frame_index as i32,
        ) != 0
    {
        process_tpl_stats_frame(cpi);
        av1_tpl_rdmult_setup(cpi as *mut AV1_COMP);
    }
    if (*cpi).oxcf.q_cfg.use_fixed_qp_offsets == 2
        && (*cpi).oxcf.rc_cfg.mode as u32 == AOM_Q as i32 as u32
    {
        *q = (*cpi).oxcf.rc_cfg.cq_level;
        *bottom_index = *q;
        *top_index = *bottom_index;
        (*(*cpi).ppi).p_rc.arf_q = *q;
    } else {
        *q = av1_rc_pick_q_and_bounds(
            cpi as *mut AV1_COMP,
            (*cm).width,
            (*cm).height,
            (*cpi).gf_frame_index as i32,
            bottom_index,
            top_index,
        );
        if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CBR as i32 as u32 && (*cpi).rc.force_max_q != 0 {
            *q = (*cpi).rc.worst_quality;
            (*cpi).rc.force_max_q = 0;
        }
        if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_Q as i32 as u32
            && (*((*(*cpi).ppi).tpl_data.tpl_frame).offset((*cpi).gf_frame_index as isize)).is_valid
                as i32
                != 0
            && is_lossless_requested(&raw mut (*cpi).oxcf.rc_cfg) == 0
        {
            let rc_cfg: *const RateControlCfg = &raw mut (*cpi).oxcf.rc_cfg;
            let tpl_q: i32 = av1_tpl_get_q_index(
                &raw mut (*(*cpi).ppi).tpl_data,
                (*cpi).gf_frame_index as i32,
                (*cpi).rc.active_worst_quality,
                (*(*cm).seq_params).bit_depth,
            ) as i32;
            *q = clamp(tpl_q, (*rc_cfg).best_allowed_q, (*rc_cfg).worst_allowed_q);
            *bottom_index = *q;
            *top_index = *bottom_index;
            if (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32 == ARF_UPDATE as i32 {
                (*(*cpi).ppi).p_rc.arf_q = *q;
            }
        }
        if (*cpi).oxcf.q_cfg.use_fixed_qp_offsets == 1
            && (*cpi).oxcf.rc_cfg.mode as u32 == AOM_Q as i32 as u32
        {
            if is_frame_tpl_eligible(gf_group, (*cpi).gf_frame_index as u8) != 0 {
                let qratio_grad: f64 = if (*(*cpi).ppi).p_rc.baseline_gf_interval > 20 {
                    0.2f64
                } else {
                    0.3f64
                };
                let qstep_ratio: f64 = 0.2f64
                    + (1.0f64 - (*cpi).rc.active_worst_quality as f64 / MAXQ as f64) * qratio_grad;
                *q = av1_get_q_index_from_qstep_ratio(
                    (*cpi).rc.active_worst_quality,
                    qstep_ratio,
                    (*(*cm).seq_params).bit_depth,
                );
                *bottom_index = *q;
                *top_index = *bottom_index;
                if (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32
                    == ARF_UPDATE as i32
                    || (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32
                        == KF_UPDATE as i32
                    || (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32
                        == GF_UPDATE as i32
                {
                    (*(*cpi).ppi).p_rc.arf_q = *q;
                }
            } else if (*gf_group).layer_depth[(*cpi).gf_frame_index as usize]
                < (*gf_group).max_layer_depth
            {
                let mut this_height: i32 = (*gf_group).layer_depth[(*cpi).gf_frame_index as usize];
                let mut arf_q: i32 = (*(*cpi).ppi).p_rc.arf_q;
                while this_height > 1 {
                    arf_q = (arf_q + (*cpi).oxcf.rc_cfg.cq_level + 1) / 2;
                    this_height -= 1;
                }
                *q = arf_q;
                *bottom_index = *q;
                *top_index = *bottom_index;
            }
        }
    }
    if is_stat_consumption_stage_twopass(cpi) != 0 && (*cpi).sf.hl_sf.static_segmentation != 0 {
        configure_static_seg_features(cpi);
    }
    if (*cpi).oxcf.rc_cfg.force_max_q != 0 || (*cpi).oxcf.rc_cfg.over_shoot_pct == 0 {
        *top_index = MAXQ;
    }
    if (*cpi).oxcf.rc_cfg.under_shoot_pct == 0 {
        *bottom_index = MINQ;
    }
}
unsafe extern "C-unwind" fn reset_film_grain_chroma_params(pars: *mut aom_film_grain_t) {
    (*pars).num_cr_points = 0;
    (*pars).cr_mult = 0;
    (*pars).cr_luma_mult = 0;
    memset(
        ((*pars).scaling_points_cr).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[i32; 2]; 10]>() as usize,
    );
    memset(
        ((*pars).ar_coeffs_cr).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 25]>() as usize,
    );
    (*pars).num_cb_points = 0;
    (*pars).cb_mult = 0;
    (*pars).cb_luma_mult = 0;
    (*pars).chroma_scaling_from_luma = 0;
    memset(
        ((*pars).scaling_points_cb).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[i32; 2]; 10]>() as usize,
    );
    memset(
        ((*pars).ar_coeffs_cb).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 25]>() as usize,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_update_film_grain_parameters_seq"
)]
pub unsafe extern "C-unwind" fn av1_update_film_grain_parameters_seq(
    ppi: *mut AV1_PRIMARY,
    oxcf: *const AV1EncoderConfig,
) {
    let seq_params: *mut SequenceHeader = &raw mut (*ppi).seq_params;
    let tune_cfg: *const TuneCfg = &(*oxcf).tune_cfg;
    if (*tune_cfg).film_grain_test_vector != 0
        || !((*tune_cfg).film_grain_table_filename).is_null()
        || (*tune_cfg).content as u32 == AOM_CONTENT_FILM as i32 as u32
    {
        (*seq_params).film_grain_params_present = 1 as u8;
    } else {
        (*seq_params).film_grain_params_present = ((*oxcf).noise_level > 0 as f32) as i32 as u8;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_update_film_grain_parameters"
)]
pub unsafe extern "C-unwind" fn av1_update_film_grain_parameters(
    cpi: *mut AV1_COMP,
    oxcf: *const AV1EncoderConfig,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let tune_cfg: *const TuneCfg = &(*oxcf).tune_cfg;
    if !((*cpi).film_grain_table).is_null() {
        aom_film_grain_table_free((*cpi).film_grain_table);
        aom_free((*cpi).film_grain_table as *mut core::ffi::c_void);
        (*cpi).film_grain_table = 0 as *mut aom_film_grain_table_t;
    }
    if (*tune_cfg).film_grain_test_vector != 0 {
        if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32 {
            (*cm).film_grain_params =
                film_grain_test_vectors[((*tune_cfg).film_grain_test_vector - 1) as usize];
            if (*oxcf).tool_cfg.enable_monochrome {
                reset_film_grain_chroma_params(&raw mut (*cm).film_grain_params);
            }
            (*cm).film_grain_params.bit_depth = (*(*cm).seq_params).bit_depth as u32;
            if (*(*cm).seq_params).color_range == AOM_CR_FULL_RANGE as i32 {
                (*cm).film_grain_params.clip_to_restricted_range = 0;
            }
        }
    } else if !((*tune_cfg).film_grain_table_filename).is_null() {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8
                    as *const core::ffi::c_char,
                816 as u32,
                (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                    *b"av1_update_film_grain_parameters\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*cpi).film_grain_table = aom_calloc(
            1 as usize,
            ::core::mem::size_of::<aom_film_grain_table_t>() as usize,
        ) as *mut aom_film_grain_table_t;
        if ((*cpi).film_grain_table).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->film_grain_table at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8
                        as *const core::ffi::c_char,
                    816,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->film_grain_table\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        aom_film_grain_table_read(
            (*cpi).film_grain_table,
            (*tune_cfg).film_grain_table_filename,
            (*cm).error,
        );
    } else if (*tune_cfg).content as u32 == AOM_CONTENT_FILM as i32 as u32 {
        (*cm).film_grain_params.bit_depth = (*(*cm).seq_params).bit_depth as u32;
        if (*oxcf).tool_cfg.enable_monochrome {
            reset_film_grain_chroma_params(&raw mut (*cm).film_grain_params);
        }
        if (*(*cm).seq_params).color_range == AOM_CR_FULL_RANGE as i32 {
            (*cm).film_grain_params.clip_to_restricted_range = 0;
        }
    } else {
        memset(
            &raw mut (*cm).film_grain_params as *mut aom_film_grain_t as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<aom_film_grain_t>() as usize,
        );
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_scale_references")]
pub unsafe extern "C-unwind" fn av1_scale_references(
    cpi: *mut AV1_COMP,
    filter: InterpFilter,
    phase: i32,
    use_optimized_scaler: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut ref_frame: MV_REFERENCE_FRAME = 0;
    let mut current_block_42: u64;
    ref_frame = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
    while ref_frame as i32 <= ALTREF_FRAME as i32 {
        if (*cpi).ref_frame_flags & av1_ref_frame_flag_list[ref_frame as usize] as i32 != 0 {
            let pool: *mut BufferPool = (*cm).buffer_pool;
            let ref_0: *const YV12_BUFFER_CONFIG =
                get_ref_frame_yv12_buf(cm, ref_frame) as *const YV12_BUFFER_CONFIG;
            if ref_0.is_null() {
                (*cpi).scaled_ref_buf[(ref_frame as i32 - 1) as usize] = 0 as *mut RefCntBuffer;
            } else {
                if (*(*cpi).ppi).use_svc != 0
                    && (*cpi).svc.force_zero_mode_spatial_ref != 0
                    && (*(*cpi).ppi).rtc_ref.set_ref_frame_config != 0
                {
                    if ref_frame as i32 == LAST_FRAME as i32 && (*cpi).svc.skip_mvsearch_last != 0 {
                        current_block_42 = 0;
                    } else if ref_frame as i32 == GOLDEN_FRAME as i32
                        && (*cpi).svc.skip_mvsearch_gf != 0
                    {
                        current_block_42 = 0;
                    } else if ref_frame as i32 == ALTREF_FRAME as i32
                        && (*cpi).svc.skip_mvsearch_altref != 0
                    {
                        current_block_42 = 0;
                    } else {
                        current_block_42 = 1;
                    }
                } else {
                    current_block_42 = 1;
                }
                match current_block_42 {
                    0 => {}
                    _ => {
                        if !(is_one_pass_rt_params(cpi) != 0
                            && (*cpi).oxcf.superres_cfg.enable_superres as i32 != 0
                            && ref_frame as i32 == GOLDEN_FRAME as i32
                            && (*cpi).rc.frame_num_last_gf_refresh
                                < (*cm).current_frame.frame_number as i32 - 1)
                        {
                            if (*ref_0).c2rust_unnamed_1.c2rust_unnamed.y_crop_width != (*cm).width
                                || (*ref_0).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
                                    != (*cm).height
                            {
                                if ((*ref_0).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                                    > (*cm).width
                                    || (*ref_0).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
                                        > (*cm).height)
                                    && (*ref_0).border < AOM_BORDER_IN_PIXELS
                                {
                                    let ref_fb: *mut RefCntBuffer =
                                        get_ref_frame_buf(cm, ref_frame);
                                    if aom_yv12_realloc_with_new_border_c(
                                        &raw mut (*ref_fb).buf,
                                        AOM_BORDER_IN_PIXELS,
                                        (*cm).features.byte_alignment,
                                        (*cpi).alloc_pyramid,
                                        num_planes,
                                    ) != 0
                                    {
                                        aom_internal_error(
                                            (*cm).error,
                                            AOM_CODEC_MEM_ERROR,
                                            b"Failed to allocate frame buffer\0" as *const u8
                                                as *const core::ffi::c_char,
                                        );
                                    }
                                }
                                let mut force_scaling: i32 = 0;
                                let mut new_fb: *mut RefCntBuffer =
                                    (*cpi).scaled_ref_buf[(ref_frame as i32 - 1) as usize];
                                if new_fb.is_null() {
                                    let new_fb_idx: i32 = get_free_fb(cm) as i32;
                                    if new_fb_idx == INVALID_IDX {
                                        aom_internal_error(
                                            (*cm).error,
                                            AOM_CODEC_MEM_ERROR,
                                            b"Unable to find free frame buffer\0" as *const u8
                                                as *const core::ffi::c_char,
                                        );
                                    }
                                    force_scaling = 1;
                                    new_fb = &raw mut *((*pool).frame_bufs)
                                        .offset(new_fb_idx as isize)
                                        as *mut RefCntBuffer;
                                }
                                if force_scaling != 0
                                    || (*new_fb).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                                        != (*cm).width
                                    || (*new_fb).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height
                                        != (*cm).height
                                {
                                    if aom_realloc_frame_buffer(
                                        &raw mut (*new_fb).buf,
                                        (*cm).width,
                                        (*cm).height,
                                        (*(*cm).seq_params).subsampling_x,
                                        (*(*cm).seq_params).subsampling_y,
                                        (*(*cm).seq_params).use_highbitdepth as i32,
                                        AOM_BORDER_IN_PIXELS,
                                        (*cm).features.byte_alignment,
                                        0 as *mut aom_codec_frame_buffer_t,
                                        None,
                                        core::ptr::null_mut::<core::ffi::c_void>(),
                                        0 != 0,
                                        0,
                                    ) != 0
                                    {
                                        if force_scaling != 0 {
                                            (*new_fb).ref_count -= 1;
                                        }
                                        aom_internal_error(
                                            (*cm).error,
                                            AOM_CODEC_MEM_ERROR,
                                            b"Failed to allocate frame buffer\0" as *const u8
                                                as *const core::ffi::c_char,
                                        );
                                    }
                                    let mut has_optimized_scaler: bool = av1_has_optimized_scaler(
                                        (*ref_0).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                                        (*ref_0).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                                        (*new_fb).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                                        (*new_fb).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                                    );
                                    if num_planes > 1 {
                                        has_optimized_scaler = has_optimized_scaler as i32 != 0
                                            && av1_has_optimized_scaler(
                                                (*ref_0)
                                                    .c2rust_unnamed_1
                                                    .c2rust_unnamed
                                                    .uv_crop_width,
                                                (*ref_0)
                                                    .c2rust_unnamed_2
                                                    .c2rust_unnamed
                                                    .uv_crop_height,
                                                (*new_fb)
                                                    .buf
                                                    .c2rust_unnamed_1
                                                    .c2rust_unnamed
                                                    .uv_crop_width,
                                                (*new_fb)
                                                    .buf
                                                    .c2rust_unnamed_2
                                                    .c2rust_unnamed
                                                    .uv_crop_height,
                                            ) as i32
                                                != 0;
                                    }
                                    if use_optimized_scaler != 0
                                        && has_optimized_scaler as i32 != 0
                                        && (*(*cm).seq_params).bit_depth as u32
                                            == AOM_BITS_8 as i32 as u32
                                    {
                                        av1_resize_and_extend_frame_c(
                                            ref_0,
                                            &raw mut (*new_fb).buf,
                                            filter,
                                            phase,
                                            num_planes,
                                        );
                                    } else if !av1_resize_and_extend_frame_nonnormative(
                                        ref_0,
                                        &raw mut (*new_fb).buf,
                                        (*(*cm).seq_params).bit_depth as i32,
                                        num_planes,
                                    ) {
                                        aom_internal_error(
                                            (*cm).error,
                                            AOM_CODEC_MEM_ERROR,
                                            b"Failed to allocate buffer during resize\0"
                                                as *const u8
                                                as *const core::ffi::c_char,
                                        );
                                    }
                                    (*cpi).scaled_ref_buf[(ref_frame as i32 - 1) as usize] = new_fb;
                                    alloc_frame_mvs(cm, new_fb);
                                }
                            } else {
                                let buf: *mut RefCntBuffer = get_ref_frame_buf(cm, ref_frame);
                                (*buf).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width =
                                    (*ref_0).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
                                (*buf).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height =
                                    (*ref_0).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
                                (*cpi).scaled_ref_buf[(ref_frame as i32 - 1) as usize] = buf;
                                (*buf).ref_count += 1;
                            }
                        }
                    }
                }
            }
        } else if has_no_stats_stage(cpi) == 0 {
            (*cpi).scaled_ref_buf[(ref_frame as i32 - 1) as usize] = 0 as *mut RefCntBuffer;
        }
        ref_frame += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_select_sb_size")]
pub unsafe extern "C-unwind" fn av1_select_sb_size(
    oxcf: *const AV1EncoderConfig,
    width: i32,
    height: i32,
    number_spatial_layers: i32,
) -> BLOCK_SIZE {
    if (*oxcf).tool_cfg.superblock_size as u32 == AOM_SUPERBLOCK_SIZE_64X64 as i32 as u32 {
        return BLOCK_64X64;
    }
    if (*oxcf).tool_cfg.superblock_size as u32 == AOM_SUPERBLOCK_SIZE_128X128 as i32 as u32 {
        return BLOCK_128X128;
    }
    if (*oxcf).mode as i32 == ALLINTRA as i32
        && ((*oxcf).q_cfg.deltaq_mode as i32 == DELTA_Q_PERCEPTUAL_AI as i32
            || (*oxcf).q_cfg.deltaq_mode as i32 == DELTA_Q_USER_RATING_BASED as i32)
    {
        return BLOCK_64X64;
    }
    if (*oxcf).q_cfg.deltaq_mode as i32 == DELTA_Q_VARIANCE_BOOST as i32 {
        return BLOCK_64X64;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !((*oxcf).tool_cfg.superblock_size as u32 == AOM_SUPERBLOCK_SIZE_DYNAMIC as i32 as u32)
    {
        crate::platform::ferrisma_assert_fail(
            b"oxcf->tool_cfg.superblock_size == AOM_SUPERBLOCK_SIZE_DYNAMIC\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8 as *const core::ffi::c_char,
            982 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_select_sb_size\0"))
                .as_ptr(),
        );
    } else {
    };
    if number_spatial_layers > 1 {
        return BLOCK_64X64;
    } else if (*oxcf).resize_cfg.resize_mode as i32 != RESIZE_NONE as i32 {
        return (if (if (*oxcf).frm_dim_cfg.width < (*oxcf).frm_dim_cfg.height {
            (*oxcf).frm_dim_cfg.width
        } else {
            (*oxcf).frm_dim_cfg.height
        }) > 720
        {
            BLOCK_128X128 as i32
        } else {
            BLOCK_64X64 as i32
        }) as BLOCK_SIZE;
    } else if (*oxcf).mode as i32 == REALTIME as i32 {
        if (*oxcf).tune_cfg.content as u32 == AOM_CONTENT_SCREEN as i32 as u32 {
            let tile_cfg: *const TileConfig = &(*oxcf).tile_cfg;
            let num_tiles: i32 = (1 << (*tile_cfg).tile_columns) * (1 << (*tile_cfg).tile_rows);
            if (*oxcf).row_mt as i32 == 1
                && (*oxcf).max_threads >= 4
                && (*oxcf).max_threads >= num_tiles
                && (if width < height { width } else { height }) >= 720
                && width * height / (128 * 128 * num_tiles) < 40
            {
                return BLOCK_64X64;
            } else {
                return (if (if width < height { width } else { height }) >= 720 {
                    BLOCK_128X128 as i32
                } else {
                    BLOCK_64X64 as i32
                }) as BLOCK_SIZE;
            }
        } else {
            return (if (if width < height { width } else { height }) > 720 {
                BLOCK_128X128 as i32
            } else {
                BLOCK_64X64 as i32
            }) as BLOCK_SIZE;
        }
    }
    if (*oxcf).superres_cfg.superres_mode as u32 == AOM_SUPERRES_NONE as i32 as u32
        && (*oxcf).resize_cfg.resize_mode as i32 == RESIZE_NONE as i32
    {
        let is_480p_or_lesser: i32 = ((if width < height { width } else { height }) <= 480) as i32;
        if (*oxcf).speed >= 1 && is_480p_or_lesser != 0 {
            return BLOCK_64X64;
        }
        let is_1080p_or_lesser: i32 =
            ((if width < height { width } else { height }) <= 1080) as i32;
        if is_480p_or_lesser == 0
            && is_1080p_or_lesser != 0
            && (*oxcf).mode as i32 == GOOD as i32
            && (*oxcf).row_mt as i32 == 1
            && (*oxcf).max_threads > 1
            && (*oxcf).speed >= 5
        {
            return BLOCK_64X64;
        }
        let is_4k_or_larger: i32 = ((if width < height { width } else { height }) >= 2160) as i32;
        if (*oxcf).mode as i32 == ALLINTRA as i32 && (*oxcf).speed >= 9 && is_4k_or_larger == 0 {
            return BLOCK_64X64;
        }
    }
    return BLOCK_128X128;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_setup_frame")]
pub unsafe extern "C-unwind" fn av1_setup_frame(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if frame_is_intra_only(cm) != 0
        || (*cm).features.error_resilient_mode as i32 != 0
        || (*cpi).ext_flags.use_primary_ref_none as i32 != 0
    {
        av1_setup_past_independence(cm as *mut AV1Common);
    }
    if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32 && (*cm).show_frame != 0
        || frame_is_sframe(cm) != 0
    {
        if (*(*cpi).ppi).seq_params_locked == 0 {
            set_sb_size(
                (*cm).seq_params,
                av1_select_sb_size(
                    &raw mut (*cpi).oxcf,
                    (*cm).width,
                    (*cm).height,
                    (*(*cpi).ppi).number_spatial_layers as i32,
                ),
            );
        }
    } else {
        let primary_ref_buf: *const RefCntBuffer = get_primary_ref_frame_buf(cm);
        if primary_ref_buf.is_null() {
            av1_setup_past_independence(cm as *mut AV1Common);
            (*cm).seg.update_map = 1 as u8;
            (*cm).seg.update_data = 1 as u8;
        } else {
            *(*cm).fc = (*primary_ref_buf).frame_context;
        }
    }
    memset(
        &raw mut (*(*cm).cur_frame).interp_filter_selected as *mut [i32; 4]
            as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[i32; 4]>() as usize,
    );
    (*cm).prev_frame = get_primary_ref_frame_buf(cm);
    (*cpi).vaq_refresh = 0;
}
unsafe extern "C-unwind" fn get_interp_filter_selected(
    cm: *const AV1_COMMON,
    ref_0: MV_REFERENCE_FRAME,
    ifilter: InterpFilter,
) -> i32 {
    let buf: *const RefCntBuffer = get_ref_frame_buf(cm, ref_0);
    if buf.is_null() {
        return 0;
    }
    return (*buf).interp_filter_selected[ifilter as usize];
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_setup_interp_filter_search_mask"
)]
pub unsafe extern "C-unwind" fn av1_setup_interp_filter_search_mask(cpi: *mut AV1_COMP) -> u16 {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let mut ref_total: [i32; 8] = [0; 8];
    let mut mask: u16 = ALLOW_ALL_INTERP_FILT_MASK as u16;
    if (*cpi).last_frame_type as i32 == KEY_FRAME as i32
        || (*cpi).refresh_frame.alt_ref_frame as i32 != 0
    {
        return mask;
    }
    let mut ref_0: MV_REFERENCE_FRAME = LAST_FRAME as i32 as MV_REFERENCE_FRAME;
    while ref_0 as i32 <= ALTREF_FRAME as i32 {
        let mut ifilter: InterpFilter = EIGHTTAP_REGULAR;
        while ifilter as i32 <= MULTITAP_SHARP as i32 {
            ref_total[ref_0 as usize] += get_interp_filter_selected(cm, ref_0, ifilter);
            ifilter += 1;
        }
        ref_0 += 1;
    }
    let ref_total_total: i32 = ref_total[LAST2_FRAME as i32 as usize]
        + ref_total[LAST3_FRAME as i32 as usize]
        + ref_total[GOLDEN_FRAME as i32 as usize]
        + ref_total[BWDREF_FRAME as i32 as usize]
        + ref_total[ALTREF2_FRAME as i32 as usize]
        + ref_total[ALTREF_FRAME as i32 as usize];
    let mut ifilter_0: InterpFilter = EIGHTTAP_REGULAR;
    while ifilter_0 as i32 <= MULTITAP_SHARP as i32 {
        let last_score: i32 =
            get_interp_filter_selected(cm, LAST_FRAME as i32 as MV_REFERENCE_FRAME, ifilter_0) * 30;
        if ref_total[LAST_FRAME as i32 as usize] != 0
            && last_score <= ref_total[LAST_FRAME as i32 as usize]
        {
            let filter_score: i32 =
                get_interp_filter_selected(cm, LAST2_FRAME as i32 as MV_REFERENCE_FRAME, ifilter_0)
                    * 20
                    + get_interp_filter_selected(
                        cm,
                        LAST3_FRAME as i32 as MV_REFERENCE_FRAME,
                        ifilter_0,
                    ) * 20
                    + get_interp_filter_selected(
                        cm,
                        GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME,
                        ifilter_0,
                    ) * 20
                    + get_interp_filter_selected(
                        cm,
                        BWDREF_FRAME as i32 as MV_REFERENCE_FRAME,
                        ifilter_0,
                    ) * 10
                    + get_interp_filter_selected(
                        cm,
                        ALTREF2_FRAME as i32 as MV_REFERENCE_FRAME,
                        ifilter_0,
                    ) * 10
                    + get_interp_filter_selected(
                        cm,
                        ALTREF_FRAME as i32 as MV_REFERENCE_FRAME,
                        ifilter_0,
                    ) * 10;
            if filter_score < ref_total_total {
                let filt_type: DUAL_FILTER_TYPE = (ifilter_0 as i32
                    + SWITCHABLE_FILTERS as i32 * ifilter_0 as i32)
                    as DUAL_FILTER_TYPE;
                reset_interp_filter_allowed_mask(&raw mut mask, filt_type);
            }
        }
        ifilter_0 += 1;
    }
    return mask;
}
pub const STRICT_PSNR_DIFF_THRESH: f64 = 0.9f64;
unsafe extern "C-unwind" fn screen_content_tools_determination(
    cpi: *mut AV1_COMP,
    allow_screen_content_tools_orig_decision: i32,
    allow_intrabc_orig_decision: i32,
    use_screen_content_tools_orig_decision: i32,
    is_screen_content_type_orig_decision: i32,
    pass: i32,
    psnr: *mut PSNR_STATS,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let features: *mut FeatureFlags = &raw mut (*cm).features;
    let bit_depth: u32 = (*cpi).td.mb.e_mbd.bd as u32;
    aom_calc_highbd_psnr(
        (*cpi).source,
        &raw mut (*(*cpi).common.cur_frame).buf,
        &raw mut *psnr.offset(pass as isize),
        bit_depth as u32,
        bit_depth as u32,
    );
    if pass != 1 {
        return;
    }
    let psnr_diff: f64 = (*psnr.offset(1)).psnr[0] - (*psnr.offset(0)).psnr[0];
    let palette_ratio: f64 = (*cpi).palette_pixel_num as f64 / ((*cm).height * (*cm).width) as f64;
    let psnr_diff_is_large: i32 = (psnr_diff > STRICT_PSNR_DIFF_THRESH) as i32;
    let ratio_is_large: i32 =
        (palette_ratio >= 0.0001f64 && psnr_diff / palette_ratio > 4 as f64) as i32;
    let ratio_is_large_2: i32 = (psnr_diff > 0.1f64
        && palette_ratio >= 0.05f64
        && psnr_diff / palette_ratio > 2 as f64) as i32;
    let is_sc_encoding_much_better: i32 =
        (psnr_diff_is_large != 0 || ratio_is_large != 0 || ratio_is_large_2 != 0) as i32;
    if is_sc_encoding_much_better != 0 {
        (*features).allow_screen_content_tools = 1 != 0;
        (*features).allow_intrabc = allow_intrabc_orig_decision != 0 || (*cpi).intrabc_used != 0;
        (*cpi).use_screen_content_tools = 1;
        (*cpi).is_screen_content_type = 1;
    } else {
        (*features).allow_screen_content_tools = allow_screen_content_tools_orig_decision != 0;
        (*features).allow_intrabc = allow_intrabc_orig_decision != 0;
        (*cpi).use_screen_content_tools = use_screen_content_tools_orig_decision;
        (*cpi).is_screen_content_type = is_screen_content_type_orig_decision;
    };
}
unsafe extern "C-unwind" fn set_encoding_params_for_screen_content(cpi: *mut AV1_COMP, pass: i32) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if pass == 0 {
        (*cm).features.allow_screen_content_tools = 0 != 0;
        (*cm).features.allow_intrabc = 0 != 0;
        (*cpi).use_screen_content_tools = 0;
        (*cpi).sf.part_sf.partition_search_type = FIXED_PARTITION as i32 as PARTITION_SEARCH_TYPE;
        (*cpi).sf.part_sf.fixed_partition_size = BLOCK_32X32;
        return;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(pass == 1) {
        crate::platform::ferrisma_assert_fail(
            b"pass == 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8 as *const core::ffi::c_char,
            1197 as u32,
            (::core::mem::transmute::<[u8; 39], [core::ffi::c_char; 39]>(
                *b"set_encoding_params_for_screen_content\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*cm).features.allow_screen_content_tools = 1 != 0;
    (*cpi).use_screen_content_tools = 1;
    (*cpi).sf.part_sf.partition_search_type = FIXED_PARTITION as i32 as PARTITION_SEARCH_TYPE;
    (*cpi).sf.part_sf.fixed_partition_size = BLOCK_32X32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_determine_sc_tools_with_encoding"
)]
pub unsafe extern "C-unwind" fn av1_determine_sc_tools_with_encoding(
    cpi: *mut AV1_COMP,
    q_orig: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let oxcf: *const AV1EncoderConfig = &raw mut (*cpi).oxcf;
    let q_cfg: *const QuantizationCfg = &(*oxcf).q_cfg;
    let mut psnr: [PSNR_STATS; 2] = [PSNR_STATS {
        psnr: [0.; 4],
        sse: [0; 4],
        samples: [0; 4],
        psnr_hbd: [0.; 4],
        sse_hbd: [0; 4],
        samples_hbd: [0; 4],
    }; 2];
    let is_key_frame: i32 = ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32) as i32;
    let allow_screen_content_tools_orig_decision: i32 =
        (*cm).features.allow_screen_content_tools as i32;
    let allow_intrabc_orig_decision: i32 = (*cm).features.allow_intrabc as i32;
    let use_screen_content_tools_orig_decision: i32 = (*cpi).use_screen_content_tools;
    let is_screen_content_type_orig_decision: i32 = (*cpi).is_screen_content_type;
    if (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0
        || (*oxcf).kf_cfg.fwd_kf_enabled as i32 != 0
        || (*cpi).superres_mode as u32 != AOM_SUPERRES_NONE as i32 as u32
        || (*oxcf).mode as i32 == REALTIME as i32
        || use_screen_content_tools_orig_decision != 0
        || is_key_frame == 0
    {
        return;
    }
    let q_for_screen_content_quick_run: i32 = if is_lossless_requested(&(*oxcf).rc_cfg) != 0 {
        q_orig
    } else if q_orig > 244 {
        q_orig
    } else {
        244
    };
    let partition_search_type_orig: i32 = (*cpi).sf.part_sf.partition_search_type as i32;
    let fixed_partition_block_size_orig: BLOCK_SIZE = (*cpi).sf.part_sf.fixed_partition_size;
    (*cpi).source = av1_realloc_and_scale_if_required(
        cm,
        (*cpi).unscaled_source,
        &raw mut (*cpi).scaled_source,
        (*cm).features.interp_filter,
        0,
        0 != 0,
        0 != 0,
        (*cpi).oxcf.border_in_pixels,
        (*cpi).alloc_pyramid,
    );
    if !((*cpi).unscaled_last_source).is_null() {
        (*cpi).last_source = av1_realloc_and_scale_if_required(
            cm,
            (*cpi).unscaled_last_source,
            &raw mut (*cpi).scaled_last_source,
            (*cm).features.interp_filter,
            0,
            0 != 0,
            0 != 0,
            (*cpi).oxcf.border_in_pixels,
            (*cpi).alloc_pyramid,
        );
    }
    av1_setup_frame(cpi);
    if (*cm).seg.enabled != 0 {
        if (*cm).seg.update_data == 0 && !((*cm).prev_frame).is_null() {
            segfeatures_copy(&raw mut (*cm).seg, &raw mut (*(*cm).prev_frame).seg);
            (*cm).seg.enabled = (*(*cm).prev_frame).seg.enabled;
        } else {
            av1_calculate_segdata(&raw mut (*cm).seg);
        }
    } else {
        memset(
            &raw mut (*cm).seg as *mut segmentation as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<segmentation>() as usize,
        );
    }
    segfeatures_copy(&raw mut (*(*cm).cur_frame).seg, &raw mut (*cm).seg);
    (*(*cm).cur_frame).seg.enabled = (*cm).seg.enabled;
    let mut pass: i32 = 0;
    while pass < 2 {
        set_encoding_params_for_screen_content(cpi, pass);
        av1_set_quantizer(
            cm as *mut AV1Common,
            (*q_cfg).qm_minlevel,
            (*q_cfg).qm_maxlevel,
            q_for_screen_content_quick_run,
            (*q_cfg).enable_chroma_deltaq as i32,
            (*q_cfg).enable_hdr_deltaq as i32,
            (*oxcf).mode as i32 == ALLINTRA as i32,
            (*oxcf).tune_cfg.tuning,
        );
        av1_set_speed_features_qindex_dependent(cpi as *mut AV1_COMP, (*oxcf).speed);
        av1_init_quantizer(
            &raw mut (*cpi).enc_quant_dequant_params,
            &raw mut (*cm).quant_params,
            (*(*cm).seq_params).bit_depth,
            (*oxcf).algo_cfg.sharpness,
        );
        av1_set_variance_partition_thresholds(cpi, q_for_screen_content_quick_run, 0);
        av1_encode_frame(cpi as *mut AV1_COMP);
        screen_content_tools_determination(
            cpi,
            allow_screen_content_tools_orig_decision,
            allow_intrabc_orig_decision,
            use_screen_content_tools_orig_decision,
            is_screen_content_type_orig_decision,
            pass,
            psnr.as_mut_ptr(),
        );
        pass += 1;
    }
    (*cpi).sf.part_sf.partition_search_type = partition_search_type_orig as PARTITION_SEARCH_TYPE;
    (*cpi).sf.part_sf.fixed_partition_size = fixed_partition_block_size_orig;
    if !(*cm).features.allow_screen_content_tools {
        free_token_info(&raw mut (*cpi).token_info);
    }
}
unsafe extern "C-unwind" fn fix_interp_filter(
    interp_filter: *mut InterpFilter,
    counts: *const FRAME_COUNTS,
) {
    if *interp_filter as i32 == SWITCHABLE as i32 {
        let mut count: [i32; 3] = [0; 3];
        let mut num_filters_used: i32 = 0;
        let mut i: i32 = 0;
        while i < SWITCHABLE_FILTERS as i32 {
            let mut j: i32 = 0;
            while j < (SWITCHABLE_FILTERS as i32 + 1) * 4 {
                count[i as usize] = (count[i as usize] as u32)
                    .wrapping_add((*counts).switchable_interp[j as usize][i as usize])
                    as i32 as i32;
                j += 1;
            }
            num_filters_used += (count[i as usize] > 0) as i32;
            i += 1;
        }
        if num_filters_used == 1 {
            let mut i_0: i32 = 0;
            while i_0 < SWITCHABLE_FILTERS as i32 {
                if count[i_0 as usize] != 0 {
                    *interp_filter = i_0 as InterpFilter;
                    break;
                } else {
                    i_0 += 1;
                }
            }
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_finalize_encoded_frame"
)]
pub unsafe extern "C-unwind" fn av1_finalize_encoded_frame(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let current_frame: *mut CurrentFrame = &raw mut (*cm).current_frame;
    if (*(*cm).seq_params).reduced_still_picture_hdr == 0 && encode_show_existing_frame(cm) != 0 {
        if cfg!(debug_assertions) as i32 != 0
            && !((*cpi).existing_fb_idx_to_show >= 0
                && (*cpi).existing_fb_idx_to_show < REF_FRAMES as i32)
        {
            crate::platform::ferrisma_assert_fail(
                b"cpi->existing_fb_idx_to_show >= 0 && cpi->existing_fb_idx_to_show < REF_FRAMES\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8
                    as *const core::ffi::c_char,
                1332 as u32,
                (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                    *b"av1_finalize_encoded_frame\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let frame_to_show: *mut RefCntBuffer =
            (*cm).ref_frame_map[(*cpi).existing_fb_idx_to_show as usize];
        if frame_to_show.is_null() {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_UNSUP_BITSTREAM,
                b"Buffer does not contain a reconstructed frame\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        if cfg!(debug_assertions) as i32 != 0 && !((*frame_to_show).ref_count > 0) {
            crate::platform::ferrisma_assert_fail(
                b"frame_to_show->ref_count > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8
                    as *const core::ffi::c_char,
                1340 as u32,
                (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                    *b"av1_finalize_encoded_frame\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        assign_frame_buffer_p(&raw mut (*cm).cur_frame, frame_to_show);
    }
    if encode_show_existing_frame(cm) == 0
        && (*(*cm).seq_params).film_grain_params_present as i32 != 0
        && ((*cm).show_frame != 0 || (*cm).showable_frame != 0)
    {
        (*(*cm).cur_frame).film_grain_params = (*cm).film_grain_params;
        if (*current_frame).frame_type as i32 != INTER_FRAME as i32 {
            (*(*cm).cur_frame).film_grain_params.update_parameters = 1;
        }
        (*cm).film_grain_params.random_seed =
            ((*cm).film_grain_params.random_seed as i32 + 3381) as u16;
        if (*cm).film_grain_params.random_seed as i32 == 0 {
            (*cm).film_grain_params.random_seed = 7391 as u16;
        }
    }
    let mut tile_col: i32 = 0;
    while tile_col < (*cm).tiles.cols {
        let mut tile_row: i32 = 0;
        while tile_row < (*cm).tiles.rows {
            let tile_idx: i32 = tile_row * (*cm).tiles.cols + tile_col;
            (*((*cpi).tile_data).offset(tile_idx as isize)).tctx = *(*cm).fc;
            tile_row += 1;
        }
        tile_col += 1;
    }
    if frame_is_intra_only(cm) == 0 {
        fix_interp_filter(&raw mut (*cm).features.interp_filter, (*cpi).td.counts);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_is_integer_mv")]
pub unsafe extern "C-unwind" fn av1_is_integer_mv(
    cur_picture: *const YV12_BUFFER_CONFIG,
    last_picture: *const YV12_BUFFER_CONFIG,
    force_intpel_info: *mut ForceIntegerMVInfo,
) -> i32 {
    let mut k: i32 = 0;
    let block_size: i32 = FORCE_INT_MV_DECISION_BLOCK_SIZE;
    let threshold_current: f64 = 0.8f64;
    let threshold_average: f64 = 0.95f64;
    let max_history_size: i32 = 32;
    let mut T: i32 = 0;
    let mut C: i32 = 0;
    let mut S: i32 = 0;
    let pic_width: i32 = (*cur_picture).c2rust_unnamed.c2rust_unnamed.y_width;
    let pic_height: i32 = (*cur_picture).c2rust_unnamed_0.c2rust_unnamed.y_height;
    let mut i: i32 = 0;
    while i + block_size <= pic_height {
        let mut j: i32 = 0;
        while j + block_size <= pic_width {
            let x_pos: i32 = j;
            let y_pos: i32 = i;
            let mut match_0: i32 = 1;
            T += 1;
            let mut p_cur: *mut u8 = (*cur_picture).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
            let mut p_ref: *mut u8 = (*last_picture).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
            let stride_cur: i32 = (*cur_picture).c2rust_unnamed_3.c2rust_unnamed.y_stride;
            let stride_ref: i32 = (*last_picture).c2rust_unnamed_3.c2rust_unnamed.y_stride;
            p_cur = p_cur.offset((y_pos * stride_cur + x_pos) as isize);
            p_ref = p_ref.offset((y_pos * stride_ref + x_pos) as isize);
            if (*cur_picture).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
                let mut p16_cur: *mut u16 = ((p_cur as usize) << 1) as *mut u16;
                let mut p16_ref: *mut u16 = ((p_ref as usize) << 1) as *mut u16;
                let mut tmpY: i32 = 0;
                while tmpY < block_size && match_0 != 0 {
                    let mut tmpX: i32 = 0;
                    while tmpX < block_size && match_0 != 0 {
                        if *p16_cur.offset(tmpX as isize) as i32
                            != *p16_ref.offset(tmpX as isize) as i32
                        {
                            match_0 = 0;
                        }
                        tmpX += 1;
                    }
                    p16_cur = p16_cur.offset(stride_cur as isize);
                    p16_ref = p16_ref.offset(stride_ref as isize);
                    tmpY += 1;
                }
            } else {
                let mut tmpY_0: i32 = 0;
                while tmpY_0 < block_size && match_0 != 0 {
                    let mut tmpX_0: i32 = 0;
                    while tmpX_0 < block_size && match_0 != 0 {
                        if *p_cur.offset(tmpX_0 as isize) as i32
                            != *p_ref.offset(tmpX_0 as isize) as i32
                        {
                            match_0 = 0;
                        }
                        tmpX_0 += 1;
                    }
                    p_cur = p_cur.offset(stride_cur as isize);
                    p_ref = p_ref.offset(stride_ref as isize);
                    tmpY_0 += 1;
                }
            }
            if match_0 != 0 {
                C += 1;
            } else if av1_hash_is_horizontal_perfect(cur_picture, block_size, x_pos, y_pos) != 0
                || av1_hash_is_vertical_perfect(cur_picture, block_size, x_pos, y_pos) != 0
            {
                S += 1;
            }
            j += block_size;
        }
        i += block_size;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(T > 0) {
        crate::platform::ferrisma_assert_fail(
            b"T > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8 as *const core::ffi::c_char,
            1442 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_is_integer_mv\0"))
                .as_ptr(),
        );
    } else {
    };
    let cs_rate: f64 = (C + S) as f64 / T as f64;
    (*force_intpel_info).cs_rate_array[(*force_intpel_info).rate_index as usize] = cs_rate;
    (*force_intpel_info).rate_index = ((*force_intpel_info).rate_index + 1) % max_history_size;
    (*force_intpel_info).rate_size += 1;
    (*force_intpel_info).rate_size = if (*force_intpel_info).rate_size < max_history_size {
        (*force_intpel_info).rate_size
    } else {
        max_history_size
    };
    if cs_rate < threshold_current {
        return 0;
    }
    if C == T {
        return 1;
    }
    let mut cs_average: f64 = 0.0f64;
    k = 0;
    while k < (*force_intpel_info).rate_size {
        cs_average += (*force_intpel_info).cs_rate_array[k as usize];
        k += 1;
    }
    cs_average /= (*force_intpel_info).rate_size as f64;
    if cs_average < threshold_average {
        return 0;
    }
    if T - C - S < 0 {
        return 1;
    }
    if cs_average > 1.01f64 {
        return 1;
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_mb_ssim_rdmult_scaling"
)]
pub unsafe extern "C-unwind" fn av1_set_mb_ssim_rdmult_scaling(cpi: *mut AV1_COMP) {
    let mi_params: *const CommonModeInfoParams = &raw mut (*cpi).common.mi_params;
    let xd: *const MACROBLOCKD = &raw mut (*cpi).td.mb.e_mbd;
    let y_buffer: *mut u8 = (*(*cpi).source).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let y_stride: i32 = (*(*cpi).source).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let block_size: i32 = BLOCK_16X16 as i32 as i32;
    let num_mi_w: i32 = mi_size_wide[block_size as usize] as i32;
    let num_mi_h: i32 = mi_size_high[block_size as usize] as i32;
    let num_cols: i32 = ((*mi_params).mi_cols + num_mi_w - 1) / num_mi_w;
    let num_rows: i32 = ((*mi_params).mi_rows + num_mi_h - 1) / num_mi_h;
    let mut log_sum: f64 = 0.0f64;
    let mut row: i32 = 0;
    while row < num_rows {
        let mut col: i32 = 0;
        while col < num_cols {
            let mut var: f64 = 0.0f64;
            let mut num_of_var: f64 = 0.0f64;
            let index: i32 = row * num_cols + col;
            let mut mi_row: i32 = row * num_mi_h;
            while mi_row < (*mi_params).mi_rows && mi_row < (row + 1) * num_mi_h {
                let mut mi_col: i32 = col * num_mi_w;
                while mi_col < (*mi_params).mi_cols && mi_col < (col + 1) * num_mi_w {
                    let mut buf: buf_2d = buf_2d {
                        buf: 0 as *mut u8,
                        buf0: 0 as *mut u8,
                        width: 0,
                        height: 0,
                        stride: 0,
                    };
                    let row_offset_y: i32 = mi_row << 2;
                    let col_offset_y: i32 = mi_col << 2;
                    buf.buf = y_buffer
                        .offset((row_offset_y * y_stride) as isize)
                        .offset(col_offset_y as isize);
                    buf.stride = y_stride;
                    var += av1_get_perpixel_variance_facade(
                        cpi,
                        xd,
                        &raw mut buf,
                        BLOCK_8X8,
                        AOM_PLANE_Y,
                    ) as f64;
                    num_of_var += 1.0f64;
                    mi_col += 2;
                }
                mi_row += 2;
            }
            var = var / num_of_var;
            var = 67.035434f64 * (1 as f64 - exp(-0.0021489f64 * var)) + 17.492222f64;
            if cfg!(debug_assertions) as i32 != 0 && !(var > 17.0f64 && var < 85.0f64) {
                crate::platform::ferrisma_assert_fail(
                    b"var > 17.0 && var < 85.0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1532 as u32,
                    (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                        *b"av1_set_mb_ssim_rdmult_scaling\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            *((*cpi).ssim_rdmult_scaling_factors).offset(index as isize) = var;
            log_sum += log(var);
            col += 1;
        }
        row += 1;
    }
    log_sum = exp(log_sum / (num_rows * num_cols) as f64);
    let mut row_0: i32 = 0;
    while row_0 < num_rows {
        let mut col_0: i32 = 0;
        while col_0 < num_cols {
            let index_0: i32 = row_0 * num_cols + col_0;
            *((*cpi).ssim_rdmult_scaling_factors).offset(index_0 as isize) /= log_sum;
            col_0 += 1;
        }
        row_0 += 1;
    }
}
unsafe extern "C-unwind" fn save_extra_coding_context(cpi: *mut AV1_COMP) {
    let cc: *mut CODING_CONTEXT = &raw mut (*cpi).coding_context;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    (*cc).lf = (*cm).lf;
    (*cc).cdef_info = (*cm).cdef_info;
    (*cc).rc = (*cpi).rc;
    (*cc).mv_stats = (*(*cpi).ppi).mv_stats;
    (*cc).frame_number = (*cpi).common.current_frame.frame_number;
    (*cc).frame_index_set = (*cpi).frame_index_set;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_save_all_coding_context"
)]
pub unsafe extern "C-unwind" fn av1_save_all_coding_context(cpi: *mut AV1_COMP) {
    save_extra_coding_context(cpi);
    if frame_is_intra_only(&raw mut (*cpi).common) == 0 {
        release_scaled_references(cpi);
    }
}
